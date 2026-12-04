//! Ana sayfa: tek düze bir raf listesi değil, farklı biçimlerde bölümler.
//!
//! - Selamlama: günün saatine göre ("İyi akşamlar, Sarp"), bugünkü dinleme süren ve kaç gündür
//!   üst üste dinlediğin; arkasında çalan kapağın (yoksa günün saatinin) rengi.
//! - "Kaldığın yerden": son çaldığın bağlamın büyük kartı (bulanık kapak zemini) ve yanında son
//!   çalınanların küçük karoları.
//! - "Senin için" (servislerin kişisel listeleri) büyük kartlar; günlük karışımlar (öneri
//!   motorunun kütüphane kümelerinden); renkli tür hapları; sık dinlediğin sanatçılar; "Yeniden
//!   keşfet" (uzun süredir çalmadığın beğenilerin); son beğendiklerin; albümler; SoundCloud rafı.
//!
//! Hepsi gerçek veriden; boş bölüm gösterilmez.

use eframe::egui::{self, Align2, Color32, Rect, Vec2, pos2, vec2};

use super::scroll;
use crate::{
    engine::{Cmd, Conn},
    icons::{self, Icon},
    model::{Context, ListId, PlayContext, Source, Track},
    ui::{
        App, Route,
        data::{context_route, fmt_long},
        ds,
        kit::{
            self, button,
            card::{Art, Card},
            states,
        },
    },
};

const HERO: f32 = 300.0;

/// Ana sayfanın rafları (sıra ve görünürlük kv `ana_raflar`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum HomeShelf {
    Resume,
    ForYou,
    Mixes,
    Genres,
    Artists,
    Rediscover,
    RecentLikes,
    Albums,
    SoundCloud,
}

impl HomeShelf {
    pub(crate) const ALL: [HomeShelf; 9] = [HomeShelf::Resume, HomeShelf::ForYou, HomeShelf::Mixes, HomeShelf::Genres, HomeShelf::Artists, HomeShelf::Rediscover, HomeShelf::RecentLikes, HomeShelf::Albums, HomeShelf::SoundCloud];

    pub(crate) fn key(self) -> &'static str {
        match self {
            HomeShelf::Resume => "devam",
            HomeShelf::ForYou => "senin_icin",
            HomeShelf::Mixes => "karisimlar",
            HomeShelf::Genres => "turler",
            HomeShelf::Artists => "sanatcilar",
            HomeShelf::Rediscover => "yeniden",
            HomeShelf::RecentLikes => "begeniler",
            HomeShelf::Albums => "albumler",
            HomeShelf::SoundCloud => "soundcloud",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            HomeShelf::Resume => t!("ana.raf_devam"),
            HomeShelf::ForYou => t!("sayfalar.senin_icin"),
            HomeShelf::Mixes => t!("ana.karisimlar"),
            HomeShelf::Genres => t!("ana.turler"),
            HomeShelf::Artists => t!("ana.sanatcilar"),
            HomeShelf::Rediscover => t!("ana.yeniden_kesfet"),
            HomeShelf::RecentLikes => t!("ana.son_begeniler"),
            HomeShelf::Albums => t!("ana.albumler"),
            HomeShelf::SoundCloud => t!("ana.raf_soundcloud"),
        }
    }
}

/// kv `ana_raflar` → (raf, görünür) sırası. Kayıtta olmayan (yeni) raflar sona, görünür eklenir;
/// "-" önekli anahtar gizli.
pub(crate) fn shelf_order(kv: Option<&str>) -> Vec<(HomeShelf, bool)> {
    let saved: Vec<String> = kv.and_then(|v| serde_json::from_str(v).ok()).unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<(HomeShelf, bool)> = saved
        .iter()
        .filter_map(|k| {
            let (key, on) = match k.strip_prefix('-') {
                Some(k) => (k, false),
                None => (k.as_str(), true),
            };
            HomeShelf::ALL.iter().find(|s| s.key() == key).map(|s| (*s, on))
        })
        .filter(|(s, _)| seen.insert(*s))
        .collect();
    for s in HomeShelf::ALL {
        if !out.iter().any(|(o, _)| *o == s) {
            out.push((s, true));
        }
    }
    out
}

pub(crate) fn shelf_kv(order: &[(HomeShelf, bool)]) -> String {
    let v: Vec<String> = order.iter().map(|(s, on)| if *on { s.key().to_string() } else { format!("-{}", s.key()) }).collect();
    serde_json::to_string(&v).unwrap_or_default()
}

impl App {
    /// Görünür raflar, kullanıcının sırasıyla.
    fn home_shelves(&self) -> Vec<HomeShelf> {
        shelf_order(self.engine.db.get("ana_raflar").ok().flatten().as_deref()).into_iter().filter(|(_, on)| *on).map(|(s, _)| s).collect()
    }

    pub(crate) fn home_page(&mut self, ui: &mut egui::Ui) {
        scroll(ui, "ana-sayfa", |ui| {
            self.home_greeting(ui);
            self.home_body(ui);
        });
    }

    /// Ana sayfanın selam altı (iki tema): kadran, kullanıcının sırasıyla raflar, boş durumlar.
    pub(crate) fn home_body(&mut self, ui: &mut egui::Ui) {
        let mfy = self.made_for_you();
        let (connecting, offline, logged_out, mixes, mixes_loading, browse) = {
            let st = self.engine.state.lock().unwrap();
            let c = |x: &Conn| matches!(x, Conn::Connecting);
            let f = |x: &Conn| matches!(x, Conn::Failed(_) | Conn::LoggedOut);
            let o = |x: &Conn| matches!(x, Conn::LoggedOut);
            (c(&st.spotify) || c(&st.soundcloud), f(&st.spotify) && f(&st.soundcloud), o(&st.spotify) && o(&st.soundcloud), st.mixes.clone(), st.mixes_loading, st.browse.clone())
        };
        let recent_ctx = self.engine.state.lock().unwrap().recent_contexts.clone();
        let artists = self.top_artists();
        let (liked, liked_loading, _) = self.tracks_of(&ListId::LikedAll);
        // Karışımlar ve tür hapları bir kez istenir (motor günde bir hazırlar / önbellekte tutar).
        if mixes.is_empty() && !mixes_loading && liked.iter().filter(|t| t.is_loaded()).count() >= 12 && self.requested_pages.insert("karisimlar".into()) {
            self.engine.send(Cmd::BuildMixes(false));
        }
        if browse.is_empty() && self.requested_pages.insert("ana-gozat".into()) {
            self.engine.send(Cmd::LoadBrowse);
        }
        // Kadran yerel veriden kurulur: ağ beklemez, servise bağlı olmayı da beklemez.
        if self.requested_pages.insert("kadran".into()) {
            self.engine.send(Cmd::BuildStations);
        }
        // Yenilikler bir kez arka planda: kenar çubuğundaki "yeni" noktası için.
        if self.requested_pages.insert("yenilikler".into()) {
            self.engine.send(Cmd::LoadNewReleases);
        }
        let albums = self.albums();
        let sc_shelf = self.engine.state.lock().unwrap().sc_shelves.first().cloned();
        let now = self.now();
        let ctx_now = now.context.clone();

        // Kadran en üstte: yerel geçmişten kurulur, raf ayarlarından bağımsız.
        self.home_dial(ui, &now);
        // Raflar: kullanıcının sırasıyla, gizledikleri atlanır (Ayarlar → Görünüm → Ana sayfa).
        for shelf in self.home_shelves() {
            match shelf {
                HomeShelf::Resume => self.home_resume(ui, &now, &recent_ctx),
                // ---- Senin için ----
                HomeShelf::ForYou => {
                if !mfy.is_empty() || connecting {
                    let cards: Vec<Card> = mfy
                        .iter()
                        .map(|p| {
                            let desc = if p.description.is_empty() { t!("ana.hazirlandi", servis = p.source.label()) } else { p.description.clone() };
                            let (links, after) = crate::ui::data::description_artists(&desc);
                            Card::new(&p.name, desc, p.image.clone()).source(p.source).playing(ctx_is(&ctx_now, &Context::List(ListId::Playlist(p.source, p.id.clone())))).artists(links, after)
                        })
                        .collect();
                    let ids: Vec<ListId> = mfy.iter().map(|p| ListId::Playlist(p.source, p.id.clone())).collect();
                    kit::section(ui, "senin-icin", t!("sayfalar.senin_icin"), None);
                    let w = ui.available_width();
                    let hero = (w * 0.30).clamp(220.0, HERO);
                    let hero = if ds::phone() { 176.0 } else { hero };
                    let size = vec2(hero + 16.0, hero + 76.0);
                    let row = kit::space(ui, vec2(w, size.y));
                    if cards.is_empty() {
                        for i in 0..4 {
                            let r = Rect::from_min_size(row.min + vec2(i as f32 * (size.x + ds::S5), 0.0), size);
                            if r.right() <= row.right() {
                                states::skeleton(ui, r, ds::r_xl());
                            }
                        }
                    } else {
                        let mut act = None;
                        kit::hscroll(ui, row, "senin-icin", |ui| {
                            for (i, c) in cards.iter().enumerate() {
                                let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                                ui.add_space(if ds::phone() { ds::S3 } else { ds::S5 });
                                let o = self.hero_card(ui, r, ("senin-icin", i), c);
                                self.list_menu(&o.resp, &ids[i]);
                                if o.open || o.play {
                                    act = Some((i, o.play));
                                }
                            }
                        });
                        if let Some((i, play)) = act {
                            if play { self.play_list(&ids[i]) } else { self.go(Route::List(ids[i].clone())) }
                        }
                    }
                }
                }
                // ---- Günlük karışımlar ----
                HomeShelf::Mixes => {
                if !mixes.is_empty() || mixes_loading {
                    kit::section(ui, "karisimlar", t!("ana.karisimlar"), None);
                    let w = ui.available_width();
                    let cw = ((w - 3.0 * ds::S4) / 4.0).clamp(270.0, 330.0);
                    let row = kit::space(ui, vec2(w, 168.0));
                    if mixes.is_empty() {
                        for i in 0..4 {
                            let r = Rect::from_min_size(row.min + vec2(i as f32 * (cw + ds::S4), 0.0), vec2(cw, 168.0));
                            if r.right() <= row.right() {
                                states::skeleton(ui, r, ds::r_xl());
                            }
                        }
                    } else {
                        let mut act = None;
                        kit::hscroll(ui, row, "karisim-serit", |ui| {
                            for (i, m) in mixes.iter().enumerate() {
                                let (r, _) = ui.allocate_exact_size(vec2(cw, 168.0), egui::Sense::hover());
                                ui.add_space(ds::S4);
                                let playing = ctx_is(&ctx_now, &Context::List(ListId::Mix(i)));
                                let (open, play) = self.mix_card(ui, r, i, m, playing);
                                if open || play {
                                    act = Some((i, play));
                                }
                            }
                        });
                        if let Some((i, play)) = act {
                            if play { self.play_list(&ListId::Mix(i)) } else { self.go(Route::List(ListId::Mix(i))) }
                        }
                    }
                }
                }
                // ---- Tür keşfi: renkli haplar ----
                HomeShelf::Genres => {
                if !browse.is_empty() {
                    if kit::section(ui, "turler", t!("ana.turler"), Some(t!("sayfalar.tumu"))) {
                        self.go(Route::Browse);
                    }
                    let w = ui.available_width();
                    let mut x = 0.0;
                    let mut y = 0.0;
                    let origin = ui.cursor().min;
                    let mut go = None;
                    for (i, c) in browse.iter().take(14).enumerate() {
                        let g = kit::galley(ui, &c.title, ds::title_bold(), Color32::WHITE, 260.0);
                        let pw = g.size().x + 40.0;
                        if x + pw > w {
                            if y > 0.0 {
                                break;
                            }
                            x = 0.0;
                            y += 52.0;
                        }
                        let r = Rect::from_min_size(origin + vec2(x, y), vec2(pw, 42.0));
                        let resp = kit::click(ui, r, ("tur-hap", i), &c.title);
                        let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
                        let col = Color32::from_rgb(c.color[0], c.color[1], c.color[2]);
                        let base = ds::mix(col, Color32::BLACK, 0.18);
                        let r2 = r.expand(1.5 * hv);
                        kit::round_gradient(ui, r2, 21.0, ds::mix(base, Color32::WHITE, 0.08 * hv), ds::mix(base, Color32::BLACK, 0.25), false);
                        ui.painter().galley_with_override_text_color(pos2(r.left() + 20.0, r.center().y - g.size().y / 2.0), g, Color32::WHITE);
                        if resp.clicked() {
                            go = Some(c.uri.clone());
                        }
                        x += pw + ds::S2;
                    }
                    kit::space(ui, vec2(w, y + 42.0));
                    if let Some(uri) = go {
                        self.go(Route::Category(uri));
                    }
                }
                }
                // ---- Sık dinlediğin sanatçılar ----
                HomeShelf::Artists => {
                if !artists.is_empty() {
                    if kit::section(ui, "sanatcilar", t!("ana.sanatcilar"), Some(t!("sayfalar.tumunu_goster"))) {
                        self.go(Route::Artists);
                    }
                    let cards: Vec<Card> = artists.iter().take(12).map(|a| Card::new(&a.name, super::n_tracks(a.tracks as usize), a.image.clone()).art(Art::Round)).collect();
                    if let Some((i, o)) = self.card_row(ui, "sanatci", &cards, 150.0) {
                        let key = artists[i].key.clone();
                        if o.play {
                            let tracks = self.artist_tracks(&key);
                            self.play_tracks(tracks, 0, PlayContext::new(Context::Artist(key), artists[i].name.clone()));
                        } else if o.open {
                            self.go(Route::Artist(key));
                        }
                    }
                }
                }
                // ---- Yeniden keşfet: uzun süredir çalmadığın beğeniler ----
                HomeShelf::Rediscover => {
                let rediscover = self.rediscover(&liked);
                if rediscover.len() >= 4 {
                    kit::section(ui, "yeniden", t!("ana.yeniden_kesfet"), None);
                    let cards: Vec<Card> = rediscover.iter().map(|t| Card::new(&t.title, t.artist.clone(), t.artwork.clone()).source(t.source)).collect();
                    if let Some((i, o)) = self.card_row(ui, "yeniden", &cards, 150.0)
                        && (o.open || o.play)
                    {
                        self.play_tracks(rediscover.clone(), i, PlayContext::new(Context::Tracks, t!("ana.yeniden_kesfet")));
                    }
                }
                }
                // ---- Son beğendiklerin ----
                HomeShelf::RecentLikes => {
                if !liked.is_empty() {
                    if kit::section(ui, "begeni", t!("ana.son_begeniler"), Some(t!("sayfalar.tumunu_goster"))) {
                        self.go(Route::List(ListId::LikedAll));
                    }
                    let top: Vec<_> = liked.iter().take(12).cloned().collect();
                    self.want_meta(top.iter());
                    let cards: Vec<Card> = top.iter().map(|t| Card::new(if t.is_loaded() { t.title.as_str() } else { "…" }, t.artist.clone(), t.artwork.clone()).source(t.source)).collect();
                    if let Some((i, o)) = self.card_row(ui, "son-begeni", &cards, 150.0)
                        && (o.open || o.play)
                    {
                        self.engine.send(Cmd::PlayFrom(ListId::LikedAll, i));
                    }
                } else if liked_loading {
                    kit::section(ui, "begeni-y", t!("ana.son_begeniler"), None);
                    let w = ui.available_width();
                    let r = kit::space(ui, vec2(w, 220.0));
                    for i in 0..6 {
                        let c = Rect::from_min_size(r.min + vec2(i as f32 * 190.0, 0.0), Vec2::splat(174.0));
                        if c.right() < r.right() {
                            states::skeleton(ui, c, ds::r_m());
                        }
                    }
                }
                }
                // ---- Albümler ----
                HomeShelf::Albums => {
                if !albums.is_empty() {
                    if kit::section(ui, "albumler", t!("ana.albumler"), Some(t!("sayfalar.tumunu_goster"))) {
                        self.go(Route::Albums);
                    }
                    let cards: Vec<Card> = albums.iter().take(12).map(|a| Card::new(&a.name, &a.artist, a.cover.clone()).artists(a.artist_links(), "")).collect();
                    if let Some((i, o)) = self.card_row(ui, "album", &cards, 150.0) {
                        let a = albums[i].clone();
                        if o.play {
                            self.play_tracks(a.tracks(), 0, PlayContext::new(Context::Album(a.key.clone()), a.name.clone()));
                        } else if o.open {
                            self.go(Route::Album(a.key));
                        }
                    }
                }
                }
                // ---- SoundCloud keşif ----
                HomeShelf::SoundCloud => {
                if let Some(shelf) = &sc_shelf {
                    kit::section(ui, "sc-raf", &format!("SoundCloud · {}", shelf.title), None);
                    let cards: Vec<Card> = shelf.playlists.iter().map(|p| Card::new(&p.name, if p.owner.is_empty() { "SoundCloud".into() } else { p.owner.clone() }, p.image.clone()).source(Source::SoundCloud)).collect();
                    if let Some((i, o)) = self.card_row(ui, "sc-raf", &cards, 150.0) {
                        let id = ListId::Playlist(Source::SoundCloud, shelf.playlists[i].id.clone());
                        if o.play { self.play_list(&id) } else if o.open { self.go(Route::List(id)) }
                    }
                }
                }
            }
        }

        if logged_out
            && liked.is_empty()
            && kit::states::empty(ui, "ana-giris", Icon::User, t!("ana.hesap_yok"), t!("ana.hesap_yok_ipucu"), Some(t!("ana.hesaplari_bagla")))
        {
            self.setup = Some(crate::ui::pages::setup::Setup::new());
        } else if offline
            && !logged_out
            && liked.is_empty()
            && mfy.is_empty()
            && kit::states::empty(ui, "ana-bos", Icon::Cloud, t!("ana.baglanamadi"), t!("ana.baglanamadi_ipucu"), Some(t!("ana.ayarlari_ac")))
        {
            self.go(Route::Settings);
        }
    }

    /// Bugün dinlenen süre (ms) ve kaç gündür üst üste dinlendiği (yerel geçmişten; 10 sn'de bir
    /// tazelenir).
    pub(crate) fn today_summary(&self, ctx: &egui::Context) -> (u64, u32) {
        let id = egui::Id::NULL.with("bugun-ozet");
        let t = ctx.input(|i| i.time);
        let cached: Option<(f64, u64, u32)> = ctx.data(|d| d.get_temp(id));
        match cached {
            Some((at, ms, s)) if t - at < 10.0 => (ms, s),
            _ => {
                let days = self.engine.db.daily_listening(60).unwrap_or_default();
                let today = chrono::Local::now().format("%Y-%m-%d").to_string();
                let ms = days.iter().find(|d| d.0 == today).map_or(0, |d| d.1);
                let s = streak_days(&days, chrono::Local::now().date_naive());
                ctx.data_mut(|d| d.insert_temp(id, (t, ms, s)));
                (ms, s)
            }
        }
    }

    /// Selam ("Günaydın, Sarp"): günün saatine göre; profil adı yoksa yalnız selam.
    pub(crate) fn greeting_text(&self) -> String {
        use chrono::Timelike;
        let hello = match chrono::Local::now().hour() {
            5..=11 => t!("ana.gunaydin"),
            12..=17 => t!("ana.iyi_gunler"),
            18..=22 => t!("ana.iyi_aksamlar"),
            _ => t!("ana.iyi_geceler"),
        };
        let name = self.engine.state.lock().unwrap().profile.as_ref().map(|p| p.0.clone()).unwrap_or_default();
        let first = name.split_whitespace().next().unwrap_or("").to_string();
        if first.is_empty() { hello.to_string() } else { format!("{hello}, {first}") }
    }

    /// Selamlama: günün saatine göre, bugünkü dinleme ve seri. Arkasında çalan kapağın ya da
    /// günün saatinin renginde yumuşak bir ışık.
    fn home_greeting(&mut self, ui: &mut egui::Ui) {
        use chrono::Timelike;
        let w = ui.available_width();
        let hour = chrono::Local::now().hour();
        let hello = match hour {
            5..=11 => t!("ana.gunaydin"),
            12..=17 => t!("ana.iyi_gunler"),
            18..=22 => t!("ana.iyi_aksamlar"),
            _ => t!("ana.iyi_geceler"),
        };
        // Profil yoksa (varsayılan ad) yalnız selam.
        let name = self.engine.state.lock().unwrap().profile.as_ref().map(|p| p.0.clone()).unwrap_or_default();
        let first = name.split_whitespace().next().unwrap_or("").to_string();
        let title = if first.is_empty() { hello.to_string() } else { format!("{hello}, {first}") };
        // Telefonda selam üst çubukta: burada yalnız bugünkü dinleme satırı.
        let phone = ds::phone();
        let r = kit::space(ui, vec2(w, if phone { 40.0 } else { 92.0 }));
        self.home_wash(ui, r, hour);
        if !phone {
            kit::text(ui, r.left_top() + vec2(0.0, 14.0), Align2::LEFT_TOP, &title, crate::fonts::bold(32.0), ds::text(), w);
        }
        // Bugün ve seri (yerel geçmişten; birkaç saniyede bir tazelenir).
        let (today_ms, streak) = self.today_summary(ui.ctx());
        let mut parts = Vec::new();
        if today_ms > 0 {
            parts.push(t!("ana.bugun", sure = fmt_long(today_ms)));
        } else {
            parts.push(t!("ana.bugun_yok").to_string());
        }
        if streak >= 2 {
            parts.push(t!("ana.seri", n = streak));
        }
        let mut x = r.left();
        let y = if phone { r.top() + 14.0 } else { r.top() + 70.0 };
        for (i, p) in parts.iter().enumerate() {
            let icon = if i == 0 { Icon::Headphones } else { Icon::Fire };
            let col = if i == 0 { ds::text2() } else { ds::warn() };
            icons::paint_at(ui.painter(), pos2(x + 8.0, y), 15.0, icon, col);
            x += 24.0 + kit::text(ui, pos2(x + 22.0, y), Align2::LEFT_CENTER, p, ds::body(), ds::text2(), w);
            x += ds::S4;
        }
        let stats = Rect::from_min_size(pos2(x, y - 13.0), vec2(170.0, 26.0));
        if button::link(ui, stats.left_center(), Align2::LEFT_CENTER, "ana-istatistik", t!("ana.istatistikler"), ds::body(), ds::green(), 200.0).1 {
            self.go(Route::Stats);
        }
    }

    /// Kadran: kendi geçmişinden kurulmuş istasyonlar yan yana. Seçili olan genişler, ötekiler
    /// kenarda durur — plakaya basmak istasyonu hem seçer hem çalar (radyo kadranı gibi: kadranda
    /// bir yere gelirsin ve orası zaten çalıyordur).
    ///
    /// Genişlikler her karede yeniden paylaştırılır ve toplamları hep alana eşittir; geçiş
    /// sırasında iki plaka birden açıkken de taşma olmaz, kadran akar.
    fn home_dial(&mut self, ui: &mut egui::Ui, now: &crate::ui::data::Now) {
        let stations = self.engine.state.lock().unwrap().stations.clone();
        if stations.is_empty() {
            return;
        }
        let phone = ds::phone();
        let w = ui.available_width();
        let fit = if w < 520.0 { 3 } else if w < 760.0 { 4 } else { 5 };
        let st: Vec<&crate::stations::Station> = stations.iter().take(fit).collect();
        let h = if phone { 150.0 } else { 186.0 };
        let gap = ds::S3;
        // Çalan istasyon kadranda seçili olandır; hiçbiri çalmıyorsa en baştaki.
        let playing_name = now.context.as_ref().map(|c| c.name.clone());
        let id = ui.make_persistent_id("kadran-secili");
        let mut sel: usize = ui.data(|d| d.get_temp(id)).unwrap_or(0);
        if let Some(n) = &playing_name
            && let Some(i) = st.iter().position(|s| &s.name == n)
        {
            sel = i;
        }
        sel = sel.min(st.len() - 1);

        kit::section(ui, "kadran", t!("kadran.ac"), None);
        let row = kit::space(ui, vec2(w, h));
        // Plaka genişlikleri: seçiliye doğru yumuşak geçen ağırlıklar, alana normalize.
        let anims: Vec<f32> = (0..st.len()).map(|i| ds::anim(ui.ctx(), id.with(i), i == sel, 0.32)).collect();
        let weights: Vec<f32> = anims.iter().map(|a| 1.0 + 3.6 * a).collect();
        let total: f32 = weights.iter().sum();
        let space = w - gap * (st.len() - 1) as f32;
        let dark = ds::dark_scope();
        let mut tune = None;
        let mut x = row.left();
        for (i, s) in st.iter().enumerate() {
            let pw = space * weights[i] / total;
            let r = Rect::from_min_size(pos2(x, row.top()), vec2(pw, h));
            x += pw + gap;
            let open = anims[i];
            let resp = kit::click(ui, r, ("kadran-plaka", i), &s.name);
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            ui.painter().rect_filled(r, ds::r_xl(), ds::surface());
            let art = s.tracks.first().and_then(|t| t.artwork.clone());
            if self.backdrop(ui, art.as_deref(), r, ds::r_xl(), None) {
                ui.painter().rect_filled(r, ds::r_xl(), Color32::from_black_alpha((146.0 - 30.0 * hv - 6.0 * open) as u8));
            }
            // Dar plakada istasyonun ilk kapakları altta üst üste: bulanık zemin koyu kapakta
            // simsiyah kalıyordu, plakanın neyle dolu olduğu görünmüyordu.
            if open < 0.5 && !phone {
                let side = ((r.width() - 2.0 * ds::S3) * 0.62).clamp(28.0, 56.0);
                let mut seen: Vec<&str> = Vec::new();
                for t in &s.tracks {
                    if let Some(a) = t.artwork.as_deref().filter(|a| !a.is_empty() && !seen.contains(a)) {
                        seen.push(a);
                        if seen.len() == 3 {
                            break;
                        }
                    }
                }
                let step = side * 0.42;
                for (k, a) in seen.iter().enumerate().rev() {
                    let at = pos2(r.left() + ds::S3 + step * k as f32, r.bottom() - ds::S3 - side);
                    let c = Rect::from_min_size(at, vec2(side, side));
                    if c.right() > r.right() - ds::S2 {
                        continue;
                    }
                    ui.painter().rect_filled(c.expand(1.5), 9.5, Color32::from_black_alpha(120));
                    self.image(ui, Some(a), c, 8.0, ds::surface());
                }
            }
            let edge = if i == sel { Color32::from_white_alpha(34) } else { Color32::from_white_alpha(12) };
            ui.painter().rect_stroke(r, ds::r_xl(), egui::Stroke::new(1.0, edge), egui::StrokeKind::Inside);
            // Kapalı plaka dar: kenar boşluğu da yazı da küçülür, ad üç satıra kadar sarılır.
            let pad = ds::S3 + open * (if phone { 0.0 } else { ds::S4 - ds::S3 });
            let tw = (r.width() - 2.0 * pad).max(8.0);
            // Dar plakada yalnız ad (iki satır); açılan plakada tanım, parça sayısı ve oynat.
            let name_size = 13.0 + 11.0 * open;
            let lines = if open > 0.5 { 2 } else { 3 };
            kit::text_wrapped(ui, pos2(r.left() + pad, r.top() + pad + 4.0), &s.name, crate::fonts::bold(name_size), ds::text(), tw, lines);
            if open > 0.25 {
                let a = ((open - 0.25) / 0.75).clamp(0.0, 1.0);
                let fade = |c: Color32| c.gamma_multiply(a);
                kit::text(ui, pos2(r.left() + pad, r.bottom() - pad - 34.0), Align2::LEFT_CENTER, &s.line, ds::body(), fade(Color32::from_white_alpha(205)), tw);
                kit::text(ui, pos2(r.left() + pad, r.bottom() - pad - 12.0), Align2::LEFT_CENTER, &t!("kadran.parca", n = s.tracks.len()), ds::small(), fade(ds::text2()), tw);
                let here = playing_name.as_deref() == Some(s.name.as_str());
                let fab = pos2(r.right() - pad - 22.0, r.bottom() - pad - 22.0);
                if a > 0.6 && button::play_fab(ui, fab, 44.0, ("kadran-oynat", i), here && now.playing, s.name.as_str()).clicked() {
                    tune = Some((i, true));
                }
            }
            if resp.clicked() {
                tune = Some((i, false));
            }
        }
        drop(dark);
        // DJ: çalan parça hakkında kendi verinden doğru bir cümle (söyleyecek bir şey varsa).
        let dj = now.track.as_ref().and_then(|t| {
            let g = self.engine.state.lock().unwrap();
            g.listened.get(&t.like_key()).and_then(|l| crate::stations::dj_line(chrono::Local::now().timestamp_millis(), l)).map(|line| (t.title.clone(), line))
        });
        let line = kit::space(ui, vec2(w, if dj.is_some() { 26.0 } else { ds::S2 }));
        if let Some((title, say)) = dj {
            icons::paint_at(ui.painter(), pos2(line.left() + 8.0, line.center().y), 14.0, Icon::Radio, ds::green());
            let x = line.left() + 24.0;
            let tw = kit::text(ui, pos2(x, line.center().y), Align2::LEFT_CENTER, &title, ds::body(), ds::text(), w * 0.5);
            kit::text(ui, pos2(x + tw + 10.0, line.center().y), Align2::LEFT_CENTER, &say, ds::body(), ds::text2(), w - tw - 40.0);
        }
        if let Some((i, _)) = tune {
            ui.data_mut(|d| d.insert_temp(id, i));
            let s = &st[i];
            let here = playing_name.as_deref() == Some(s.name.as_str());
            if here && now.track.is_some() {
                self.engine.send(Cmd::TogglePlay);
            } else {
                self.engine.send(Cmd::PlayTracks { tracks: s.tracks.clone(), start: 0, ctx: PlayContext::new(Context::Tracks, s.name.clone()) });
            }
        }
    }

    /// Selamlamanın arkasında sayfanın tepesinden aşağı sönen renk: çalan kapağın rengi; bir şey
    /// çalmıyorsa günün saatinin rengi (sabah turuncu, gündüz mavi, akşam mor, gece lacivert).
    /// Renk değişince yumuşakça geçer; çok yavaş "nefes alır".
    fn home_wash(&mut self, ui: &egui::Ui, greet: Rect, hour: u32) {
        let now = self.now();
        let cover = now.art.as_deref().filter(|_| now.track.is_some()).and_then(crate::ui::images::cover_color).map(ds::ambient);
        let hour_col = match hour {
            5..=11 => Color32::from_rgb(196, 120, 64),
            12..=17 => Color32::from_rgb(64, 120, 196),
            18..=22 => Color32::from_rgb(132, 82, 196),
            _ => Color32::from_rgb(44, 64, 140),
        };
        let target = cover.unwrap_or(hour_col);
        // Kendi degrade zemini olan koyu temada (Lime) ışık temanın rengine çekilir: kapağın rengi
        // her temada aynı olduğundan sayfanın en büyük rengi Lime'ı Gece'den ayırmıyordu.
        let target = match ds::look().backdrop {
            crate::ui::theme::Backdrop::Gradient { .. } if !ds::is_light() => ds::mix(target, ds::accent2(), 0.7),
            _ => target,
        };
        // Renk geçişi: kanal kanal yumuşatılır.
        let id = egui::Id::NULL.with("ana-renk");
        let ch = |k: &str, v: u8| ui.ctx().animate_value_with_time(id.with(k), v as f32, 0.8) as u8;
        let col = Color32::from_rgb(ch("r", target.r()), ch("g", target.g()), ch("b", target.b()));
        let t = ui.input(|i| i.time) as f32;
        let breathe = if ds::reduced(ui.ctx()) { 1.0 } else { 0.92 + 0.08 * (t * 0.5).sin() };
        // Kabuğun üst çubuktan önce ayırdığı yere: renk üst çubuğun arkasından başlar, içerikle kayar.
        let Some((layer, idx, area)) = self.wash_slot else { return };
        let bottom = greet.top() + 420.0;
        if bottom <= area.top() {
            return;
        }
        let band = Rect::from_min_max(area.min, pos2(area.right(), bottom));
        let a = if ds::is_light() { 0.22 } else { 0.42 } * breathe;
        let mut mesh = egui::Mesh::default();
        let c0 = col.gamma_multiply(a);
        let c1 = col.gamma_multiply(a * 0.35);
        let mid = greet.top() + 140.0;
        for (y, c) in [(band.top(), c0), (mid.max(band.top()), c1), (band.bottom(), Color32::TRANSPARENT)] {
            mesh.colored_vertex(pos2(band.left(), y), c);
            mesh.colored_vertex(pos2(band.right(), y), c);
        }
        for k in 0..2u32 {
            let i = k * 2;
            mesh.add_triangle(i, i + 1, i + 3);
            mesh.add_triangle(i, i + 3, i + 2);
        }
        // Nefes çok yavaş: çalarken zaten 250 ms'de bir yenilenen kare yeter (ek çizim yok).
        let mut p = ui.ctx().layer_painter(layer);
        p.set_clip_rect(area);
        p.set(idx, mesh);
    }

    /// "Kaldığın yerden": çalan ya da en son çalınan bağlam büyük kartta; yanında son
    /// çalınanların küçük karoları (2 × 3).
    fn home_resume(&mut self, ui: &mut egui::Ui, now: &crate::ui::data::Now, recent: &[(PlayContext, Track)]) {
        // Kart kapağın koyu bulanık zemininde: açık temada da koyu palet (beyaz yazı); karolar
        // sayfanın kendi temasında.
        let dark = ds::dark_scope();
        let main = match (&now.track, recent.first()) {
            (Some(t), _) => Some((now.context.clone().unwrap_or_else(|| PlayContext::new(Context::Tracks, t.title.clone())), t.clone())),
            (None, Some((c, t))) => Some((c.clone(), t.clone())),
            (None, None) => None,
        };
        let Some((ctx, track)) = main else { return };
        let w = ui.available_width();
        let h = 176.0;
        let tiles: Vec<&(PlayContext, Track)> = recent.iter().filter(|(c, _)| c.ctx != ctx.ctx).take(6).collect();
        let wide = w > 900.0 && !tiles.is_empty();
        // Dar alanda (etkinlik paneli açıkken) karolar kartın altında ızgara olur, kaybolmaz.
        let cols = if wide { 2 } else if w > 620.0 { 3 } else { 2 };
        let tile_h = 56.0;
        let below_rows = if wide || tiles.is_empty() { 0 } else { tiles.len().div_ceil(cols) };
        let total_h = h + below_rows as f32 * (tile_h + ds::S3) + if below_rows > 0 { ds::S1 } else { 0.0 };
        let all = kit::space(ui, vec2(w, total_h));
        let r = Rect::from_min_size(all.min, vec2(w, h));
        let card = if wide { Rect::from_min_size(r.min, vec2((w * 0.42).max(360.0), h)) } else { r };
        // Büyük kart: bulanık kapak zemini, kapak, "Kaldığın yerden", bağlam ve parça.
        let resp = kit::click(ui, card, "kaldigin-yer", t!("ana.kaldigin_yerden"));
        let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
        ui.painter().rect_filled(card, ds::r_xl(), ds::surface());
        let art = now.art.clone().filter(|_| now.track.is_some()).or_else(|| track.artwork.clone());
        if self.backdrop(ui, art.as_deref(), card, ds::r_xl(), None) {
            ui.painter().rect_filled(card, ds::r_xl(), Color32::from_black_alpha((150.0 - 30.0 * hv) as u8));
        }
        ui.painter().rect_stroke(card, ds::r_xl(), egui::Stroke::new(1.0, Color32::from_white_alpha(14)), egui::StrokeKind::Inside);
        let cover = Rect::from_min_size(card.min + Vec2::splat(ds::S5), Vec2::splat(h - 2.0 * ds::S5));
        kit::shadow(ui, cover, ds::r_m(), 24, [0, 10], Color32::from_black_alpha(140));
        self.image(ui, art.as_deref(), cover, ds::r_m(), ds::well());
        let x = cover.right() + ds::S5;
        let tw = card.right() - x - ds::S5;
        let playing_here = now.track.is_some() && now.playing;
        let label = crate::i18n::upper(if playing_here { t!("ana.su_an_caliyor") } else { t!("ana.kaldigin_yerden") });
        kit::text_spaced(ui, pos2(x, cover.top() + 10.0), Align2::LEFT_CENTER, &label, ds::green());
        kit::text_wrapped(ui, pos2(x, cover.top() + 26.0), &ctx.name, crate::fonts::bold(24.0), ds::text(), tw, 2);
        kit::text(ui, pos2(x, cover.bottom() - 46.0), Align2::LEFT_CENTER, &format!("{} · {}", track.title, track.artist), ds::small(), Color32::from_white_alpha(210), tw);
        // İlerleme (çalan/duraklatılmış parça için).
        if now.track.is_some() && now.dur > 0 {
            let bar = Rect::from_min_size(pos2(x, cover.bottom() - 26.0), vec2(tw - 64.0, 4.0));
            ui.painter().rect_filled(bar, 2.0, Color32::from_white_alpha(40));
            ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * now.frac(), 4.0)), 2.0, ds::green());
        }
        let fab = pos2(card.right() - ds::S5 - 24.0, cover.bottom() - 24.0);
        let play = button::play_fab(ui, fab, 48.0, "kaldigin-oynat", playing_here, if playing_here { t!("sayfalar.duraklat") } else { t!("ana.devam_et") }).clicked();
        if play {
            if now.track.is_some() {
                self.engine.send(Cmd::TogglePlay);
            } else {
                self.play_context(&ctx, track.clone());
            }
        } else if resp.clicked() {
            match context_route(&ctx.ctx) {
                Some(rt) => self.go(rt),
                None => self.open_now_playing(),
            }
        }
        drop(dark);
        if tiles.is_empty() {
            return;
        }
        // Küçük karolar: genişte kartın yanında 2 × 3, darda altında.
        let (gx, gy) = if wide { (card.right() + ds::S4, r.top()) } else { (r.left(), card.bottom() + ds::S3 + ds::S1) };
        let tw = (r.right() - gx - ds::S3 * (cols - 1) as f32) / cols as f32;
        let th = if wide { (h - 2.0 * ds::S3) / 3.0 } else { tile_h };
        let mut act = None;
        for (i, (c, t)) in tiles.iter().enumerate() {
            let tr = Rect::from_min_size(pos2(gx + (i % cols) as f32 * (tw + ds::S3), gy + (i / cols) as f32 * (th + ds::S3)), vec2(tw, th));
            let resp = kit::click(ui, tr, ("son-karo", i), &c.name);
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            ui.painter().rect_filled(tr, ds::r_m(), ds::mix(ds::surface(), ds::hover(), hv));
            let img = Rect::from_min_size(tr.min, Vec2::splat(th));
            let (art, image, _) = self.context_card_art(c, t.artwork.clone());
            match art {
                Art::Liked => kit::liked_tile(ui, img, ds::r_m()),
                _ => self.image(ui, image.as_deref(), img, ds::r_m(), ds::well()),
            }
            let playing = ctx_is(&now.context, &c.ctx);
            // Çal düğmesinin yeri yalnız düğme görünürken ayrılır (telefonda üzerine gelme yok:
            // ad 5 harfe kısalıyordu); telefonda ad iki satıra sarılır.
            let reserve = if hv > 0.01 || playing { 60.0 } else { ds::S3 };
            let tw_text = (tr.right() - img.right() - ds::S3 - reserve).max(20.0);
            let color = if playing { ds::green() } else { ds::text() };
            if ds::phone() {
                let font = crate::fonts::bold(14.0);
                let h = kit::galley_wrapped(ui, &c.name, font.clone(), color, tw_text, 2).size().y;
                kit::text_wrapped(ui, pos2(img.right() + ds::S3, tr.center().y - h / 2.0), &c.name, font, color, tw_text, 2);
            } else {
                kit::text(ui, pos2(img.right() + ds::S3, tr.center().y), Align2::LEFT_CENTER, &c.name, ds::title_bold(), color, tw_text);
            }
            if hv > 0.01 || playing {
                let d = 34.0;
                let k = if playing { 1.0 } else { 1.0 - (1.0 - hv).powi(3) };
                if button::play_fab_in(ui, pos2(tr.right() - 26.0 + (1.0 - k) * 8.0, tr.center().y), d, ("son-karo-oynat", i), playing && now.playing, t!("sayfalar.cal"), k).clicked() {
                    act = Some((i, true));
                    continue;
                }
            }
            if resp.clicked() {
                act = Some((i, false));
            }
        }
        if let Some((i, play)) = act {
            let (c, t) = tiles[i].clone();
            if play {
                self.play_context(&c, t);
            } else {
                match context_route(&c.ctx) {
                    Some(rt) => self.go(rt),
                    None => self.play_context(&c, t),
                }
            }
        }
    }

    /// Günlük karışım kartı: karışımın renginde degrade, üst üste binen sanatçı fotoğrafları,
    /// ad ve sanatçılar. (açıldı, çal) döner.
    fn mix_card(&mut self, ui: &egui::Ui, r: Rect, i: usize, m: &crate::model::Mix, playing: bool) -> (bool, bool) {
        // Karışım kartı kendi renkli degradesinde: açık temada da koyu palet.
        let _dark = ds::dark_scope();
        let resp = kit::click(ui, r, ("karisim", i), &m.title);
        let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.has_focus(), ds::FAST);
        let col = Color32::from_rgb(m.color[0], m.color[1], m.color[2]);
        let lift = -3.0 * hv;
        let card = r.translate(vec2(0.0, lift));
        kit::shadow(ui, card, ds::r_xl(), 24, [0, 10], Color32::from_black_alpha((60.0 + 70.0 * hv) as u8));
        kit::round_gradient(ui, card, ds::r_xl(), ds::mix(col, ds::bg(), 0.45), ds::mix(col, ds::bg(), 0.86), false);
        ui.painter().rect_stroke(card, ds::r_xl(), egui::Stroke::new(1.0, Color32::from_white_alpha(16)), egui::StrokeKind::Inside);
        // Sanatçılar: sağ üstte üst üste binen daireler.
        let d = 58.0;
        for (k, a) in m.artists.iter().take(3).enumerate().rev() {
            let c = pos2(card.right() - 42.0 - k as f32 * 36.0, card.top() + 44.0);
            ui.painter().circle_filled(c, d / 2.0 + 3.0, ds::mix(col, ds::bg(), 0.7));
            if a.image.is_some() {
                self.avatar(ui, a.image.as_deref(), c, d / 2.0);
            } else {
                super::initial_tile(ui, Rect::from_center_size(c, Vec2::splat(d)), &a.name);
            }
        }
        icons::paint_at(ui.painter(), pos2(card.left() + ds::S5 + 9.0, card.top() + 26.0), 18.0, Icon::Sparkle, Color32::from_white_alpha(220));
        kit::text(ui, pos2(card.left() + ds::S5 + 24.0, card.top() + 26.0), Align2::LEFT_CENTER, &super::n_tracks(m.tracks.len()), ds::small(), Color32::from_white_alpha(200), 80.0);
        let tw = card.width() - 2.0 * ds::S5 - 54.0 * hv.max(playing as u8 as f32);
        kit::text(ui, pos2(card.left() + ds::S5, card.bottom() - 52.0), Align2::LEFT_CENTER, &m.title, crate::fonts::bold(20.0), if playing { ds::green() } else { ds::text() }, tw);
        // "A, B, C ve dahası": adlar sanatçı sayfasına gider (çevirideki yerleriyle).
        let tpl = t!("ana.ve_dahasi", adlar = "\u{1}");
        let (before, after) = tpl.split_once('\u{1}').unwrap_or(("", ""));
        let pos = pos2(card.left() + ds::S5, card.bottom() - 36.0);
        let color = Color32::from_white_alpha(200);
        let bw = if before.is_empty() { 0.0 } else { kit::text(ui, pos, Align2::LEFT_TOP, before, ds::small(), color, tw) };
        let links: Vec<(&str, &str)> = m.artists.iter().map(|a| (a.name.as_str(), a.key.as_str())).collect();
        let after_w = kit::galley(ui, after, ds::small(), color, tw).size().x;
        let (w, open) = button::name_links(ui, pos + vec2(bw, 0.0), Align2::LEFT_TOP, ("karisim-sanatci", i), &links, ds::small(), color, tw - bw - after_w);
        kit::text(ui, pos + vec2(bw + w, 0.0), Align2::LEFT_TOP, after, ds::small(), color, tw - bw - w);
        if let Some(key) = open {
            self.go(Route::Artist(key));
            return (false, false);
        }
        kit::focus_ring(ui, &resp, card, ds::r_xl());
        let mut play = false;
        if hv > 0.01 || playing {
            let k = if playing { 1.0 } else { hv };
            let c = pos2(card.right() - 38.0, card.bottom() - 38.0 + (1.0 - k) * 8.0);
            play = button::play_fab(ui, c, 46.0, ("karisim-oynat", i), playing && self.now().playing, if playing { t!("sayfalar.duraklat") } else { t!("sayfalar.cal") }).clicked();
        }
        (resp.clicked() && !play, play)
    }

    /// Uzun süredir çalmadığın beğeniler: en az 60 gün önce beğenilmiş, son 30 günde
    /// dinlenmemiş; her gün başka bir seçki (12 parça).
    fn rediscover(&mut self, liked: &[Track]) -> Vec<Track> {
        let day = chrono::Datelike::ordinal(&chrono::Local::now()) as usize;
        let key = (liked.len(), day);
        if let Some((k, v)) = self.rediscover_cache.as_ref()
            && *k == key
        {
            return v.clone();
        }
        let recent: std::collections::HashSet<String> = self.engine.db.recent_tracks(500).unwrap_or_default().into_iter().map(|t| t.like_key()).collect();
        let cutoff = chrono::Utc::now().timestamp_millis() - 60 * 86_400_000;
        let pool: Vec<&Track> = liked.iter().filter(|t| t.is_loaded() && t.added_at.is_some_and(|a| a < cutoff) && !recent.contains(&t.like_key())).collect();
        let mut out = Vec::new();
        if !pool.is_empty() {
            // Güne göre dönen, aralıklı seçki: aynı gün aynı, ertesi gün başka.
            let step = (pool.len() / 12).max(1);
            let start = (day * 7919) % pool.len();
            let mut seen = std::collections::HashSet::new();
            for k in 0..pool.len() {
                let t = pool[(start + k * step) % pool.len()];
                if seen.insert(t.artist_key()) {
                    out.push(t.clone());
                }
                if out.len() == 12 {
                    break;
                }
            }
        }
        self.rediscover_cache = Some((key, out.clone()));
        out
    }

    /// Kısayol kartının görseli ve alt yazısı (bağlamın türüne göre).
    fn context_card_art(&self, c: &PlayContext, sample: Option<String>) -> (Art, Option<String>, String) {
        match &c.ctx {
            Context::List(ListId::LikedAll | ListId::Liked(_)) => (Art::Liked, None, t!("sayfalar.playlist").into()),
            Context::List(ListId::Local(id)) => {
                let p = self.locals().into_iter().find(|p| p.id == *id);
                let cover = p.as_ref().and_then(|p| p.covers.first().cloned()).or(sample);
                (Art::Square, cover, t!("sayfalar.soundify_playlisti").into())
            }
            Context::List(ListId::Playlist(_, pid)) => {
                let img = self.playlists().into_iter().find(|p| &p.id == pid).and_then(|p| p.image).or(sample);
                (Art::Square, img, t!("sayfalar.playlist").into())
            }
            Context::List(ListId::Chart(..)) => (Art::Square, sample, t!("sayfalar.soundcloud_listesi").into()),
            Context::Album(_) => (Art::Square, sample, t!("sayfalar.album").into()),
            Context::Artist(k) => {
                let img = self.top_artists().into_iter().find(|a| &a.key == k).and_then(|a| a.image).or(sample);
                (Art::Round, img, t!("sayfalar.sanatci").into())
            }
            Context::Radio(..) => (Art::Square, sample, t!("sayfalar.radyo").into()),
            _ => (Art::Square, sample, String::new()),
        }
    }

    /// Kısayolu çal: liste ise listeyi, radyo ise radyoyu, albüm/sanatçıyı sayfası yüklenince.
    pub(crate) fn play_context(&mut self, c: &PlayContext, sample: Track) {
        if self.is_context(&c.ctx) {
            self.engine.send(Cmd::TogglePlay);
            return;
        }
        match &c.ctx {
            Context::List(id) => self.play_list(id),
            Context::Radio(..) => self.engine.send(Cmd::StartRadio(sample)),
            Context::Album(k) => {
                self.autoplay = Some(k.clone());
                self.go(Route::Album(k.clone()));
            }
            Context::Artist(k) => {
                self.autoplay = Some(k.clone());
                self.go(Route::Artist(k.clone()));
            }
            Context::Tracks => self.play_tracks(vec![sample], 0, c.clone()),
        }
    }
}

fn ctx_is(now: &Option<PlayContext>, c: &Context) -> bool {
    now.as_ref().is_some_and(|n| &n.ctx == c)
}

/// Kaç gündür üst üste dinleniyor (bugün henüz dinlenmediyse dünden geriye sayılır).
pub(crate) fn streak_days(days: &[(String, u64, u32)], today: chrono::NaiveDate) -> u32 {
    let set: std::collections::HashSet<&str> = days.iter().map(|d| d.0.as_str()).collect();
    let mut d = today;
    if !set.contains(d.format("%Y-%m-%d").to_string().as_str()) {
        d = d.pred_opt().unwrap_or(d);
    }
    let mut n = 0;
    while set.contains(d.format("%Y-%m-%d").to_string().as_str()) {
        n += 1;
        d = match d.pred_opt() {
            Some(p) => p,
            None => break,
        };
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streak_counts_consecutive_days() {
        let d = |s: &str| (s.to_string(), 60_000u64, 1u32);
        let today = chrono::NaiveDate::from_ymd_opt(2026, 10, 26).unwrap();
        assert_eq!(streak_days(&[d("2026-10-26"), d("2026-10-25"), d("2026-10-24"), d("2026-10-20")], today), 3);
        assert_eq!(streak_days(&[d("2026-10-25"), d("2026-10-24")], today), 2, "bugün henüz dinlenmediyse dünden say");
        assert_eq!(streak_days(&[d("2026-10-23")], today), 0);
    }
}

#[cfg(test)]
mod shelf_tests {
    use super::*;

    #[test]
    fn shelf_order_keeps_new_shelves_and_hidden_ones() {
        let all = shelf_order(None);
        assert_eq!(all.len(), HomeShelf::ALL.len());
        assert!(all.iter().all(|(_, on)| *on));
        let o = shelf_order(Some(r#"["albumler","-turler","bilinmeyen","albumler"]"#));
        assert_eq!(o[0], (HomeShelf::Albums, true));
        assert_eq!(o[1], (HomeShelf::Genres, false));
        assert_eq!(o.len(), HomeShelf::ALL.len(), "eksikler sona eklenir, tekrar ve bilinmeyen atılır");
        assert_eq!(shelf_order(Some(&shelf_kv(&o))), o);
    }
}
