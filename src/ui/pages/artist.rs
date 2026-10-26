//! Sanatçı sayfaları; servise göre iki ayrı düzen:
//!
//! - Spotify: geniş başlık görseli (yoksa portre ve sayfa rengi), doğrulanmış rozeti, aylık
//!   dinleyici; popüler parçalar (dinlenme sayılarıyla) ve son yayın yan yana; sekmeli
//!   diskografi ve tam diskografi sayfası; "şurada da var"; playlist'ler; benzer sanatçılar;
//!   Hakkında (istatistikler, şehirler, bağlantılar).
//! - SoundCloud: ince kapak bandı ve üstüne binen yuvarlak avatar, konum ve sayılar; sekmeler
//!   (Tümü, Popüler, Parçalar, Albümler, Playlist'ler, Repostlar, Hakkında).
//!
//! Servis sayfası yoksa (yalnız kütüphanede bilinen sanatçı) ya da gelmediyse kütüphanedekiler.

use eframe::egui::{self, Align2, Color32, Rect, Vec2, pos2, vec2};

use super::scroll;
use crate::{
    engine::{Cmd, ToastKind},
    fonts::bold,
    icons::{self, Icon},
    model::{AlbumCard, ArtistPage, Context, ListId, PlayContext, Source, Track},
    ui::{
        App, Route,
        data::{compact, grouped},
        ds,
        kit::{
            self, button,
            card::{Art, Card},
            menu, states,
            track::{PlayAs, TrackList},
        },
    },
};

/// Doğrulanmış rozeti mavisi.
const VERIFIED: Color32 = Color32::from_rgb(61, 145, 244);
/// Spotify düzeninde "Son yayın" sütununun genişliği.
const SIDE_W: f32 = 320.0;

/// Sayfanın iki düzende de kullanılan verisi.
struct ArtistCtx {
    key: String,
    name: String,
    page: Option<ArtistPage>,
    portrait: Option<String>,
    liked: Vec<Track>,
    playable: Vec<Track>,
    play: PlayContext,
    this_ctx: bool,
    playing: bool,
    loading: bool,
    failed: Option<String>,
}

/// SoundCloud sanatçı sayfası sekmeleri.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum ScTab {
    #[default]
    All,
    Popular,
    Tracks,
    Albums,
    Playlists,
    Reposts,
    About,
}

impl App {
    pub(crate) fn artist_page(&mut self, ui: &mut egui::Ui, key: &str) {
        let c = self.artist_ctx(key);
        // Başka sayfadan "çal" ile gelindi: parçalar hazır olunca çal.
        if self.autoplay.as_deref() == Some(key) && !c.playable.is_empty() {
            self.autoplay = None;
            self.play_tracks(c.playable.clone(), 0, c.play.clone());
        }
        if key.starts_with("sc-user:") { self.sc_artist(ui, &c) } else { self.sp_artist(ui, &c) }
    }

    fn artist_ctx(&self, key: &str) -> ArtistCtx {
        let (page, loading, failed) = {
            let st = self.engine.state.lock().unwrap();
            (st.artist_pages.get(key).cloned(), st.pages_loading.contains(key), st.pages_failed.get(key).cloned())
        };
        let info = self.top_artists().into_iter().find(|a| a.key == key);
        let liked = self.artist_tracks(key);
        let name = page
            .as_ref()
            .map(|p| p.name.clone())
            .or_else(|| info.as_ref().map(|a| a.name.clone()))
            .or_else(|| key.strip_prefix("ad:").map(String::from))
            .or_else(|| liked.first().and_then(|t| t.artist_links().into_iter().find(|(_, id)| *id == key).map(|(n, _)| n.to_string())))
            .unwrap_or_default();
        let portrait = page.as_ref().and_then(|p| p.image.clone()).or_else(|| info.as_ref().and_then(|a| a.image.clone()));
        let top = page.as_ref().map(|p| p.top.clone()).unwrap_or_default();
        let playable = if top.is_empty() { liked.clone() } else { top };
        let play = PlayContext::new(Context::Artist(key.to_string()), name.clone());
        let this_ctx = self.is_context(&play.ctx);
        ArtistCtx { key: key.to_string(), name, page, portrait, liked, playable, playing: this_ctx && self.now().playing, this_ctx, play, loading, failed }
    }

    // ---------------------------------------------------------------- Spotify düzeni

    fn sp_artist(&mut self, ui: &mut egui::Ui, c: &ArtistCtx) {
        scroll(ui, ("sanatci", c.key.as_str()), |ui| {
            let w = ui.available_width();
            self.sp_hero(ui, c, w);
            self.artist_actions(ui, c);
            self.artist_states(ui, c);
            self.sp_popular(ui, c, w);
            self.liked_section(ui, c);
            let Some(p) = &c.page else { return };
            self.sp_discography(ui, c, p);
            if !p.appears_on.is_empty() {
                kit::section(ui, "sanatci-gorunur", "Şurada da var", None);
                let cards: Vec<Card> = p.appears_on.iter().map(|a| Card::new(&a.name, if a.artist.is_empty() { release_sub(a) } else { a.artist.clone() }, a.image.clone()).art(Art::Square)).collect();
                if let Some((i, o)) = self.card_row(ui, "sanatci-gorunur", &cards, 160.0)
                    && (o.open || o.play)
                {
                    self.open_release(&p.appears_on[i], o.play);
                }
            }
            self.artist_playlists(ui, p);
            if !p.related.is_empty() {
                kit::section(ui, "benzer", "Hayranlar bunları da dinliyor", None);
                self.artist_cards(ui, "benzer", &p.related, true);
            }
            self.artist_about(ui, c, p, w);
        });
    }

    /// Başlık: geniş görsel varsa o (üst kısma yaslı kırpma), yoksa sayfa renginde degrade ve
    /// büyük yuvarlak portre. Kare portre hiçbir zaman geniş banda gerilmez (bulanık olur).
    fn sp_hero(&mut self, ui: &mut egui::Ui, c: &ArtistCtx, w: f32) {
        let p = c.page.as_ref();
        let base = p.and_then(|p| p.color).map(|[r, g, b]| Color32::from_rgb(r, g, b)).unwrap_or(Color32::from_rgb(58, 58, 68));
        match p.and_then(|p| p.banner.clone()) {
            Some(banner) => {
                let h = (w / 2.6).clamp(220.0, 380.0);
                let r = kit::space(ui, vec2(w, h));
                kit::round_gradient(ui, r, ds::R_XL, ds::mix(base, ds::BG, 0.4), ds::SURFACE, true);
                self.image_at(ui, Some(&banner), r, ds::R_XL, Color32::TRANSPARENT, vec2(0.5, 0.25));
                kit::round_gradient(ui, r, ds::R_XL, Color32::from_black_alpha(0), Color32::from_black_alpha(200), true);
                hero_text(ui, c, pos2(r.left() + ds::S6, r.bottom() - ds::S5), r.width() - 2.0 * ds::S6, true);
            }
            None => {
                let h = if w < 620.0 { 200.0 } else { 260.0 };
                let r = kit::space(ui, vec2(w, h));
                kit::round_gradient(ui, r, ds::R_XL, ds::mix(base, ds::BG, 0.3), ds::mix(base, ds::SURFACE, 0.88), true);
                let d = h - 2.0 * ds::S6;
                let center = pos2(r.left() + ds::S6 + d / 2.0, r.center().y);
                kit::shadow(ui, Rect::from_center_size(center, Vec2::splat(d)), d / 2.0, 32, [0, 12], Color32::from_black_alpha(130));
                if c.portrait.is_some() {
                    self.avatar(ui, c.portrait.as_deref(), center, d / 2.0);
                } else {
                    initial_avatar(ui, center, d / 2.0, &c.name);
                }
                let x = center.x + d / 2.0 + ds::S6;
                hero_text(ui, c, pos2(x, r.bottom() - ds::S5), r.right() - x - ds::S6, false);
            }
        }
    }

    /// Popüler parçalar ve (genişse) yanında son yayın kartı.
    fn sp_popular(&mut self, ui: &mut egui::Ui, c: &ArtistCtx, w: f32) {
        let Some(p) = &c.page else { return };
        if p.top.is_empty() {
            return;
        }
        let more_id = ui.make_persistent_id(("populer-daha", c.key.as_str()));
        let more = ui.data(|d| d.get_temp::<bool>(more_id).unwrap_or(false));
        let n = if more { p.top.len() } else { p.top.len().min(5) };
        let side = p.latest_release.clone().filter(|_| w >= 900.0);
        let left_w = if side.is_some() { w - SIDE_W - ds::S8 } else { w };
        let origin = ui.cursor().min;
        let mut left = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(origin, vec2(left_w, f32::INFINITY))).layout(egui::Layout::top_down(egui::Align::Min)));
        kit::section(&mut left, "populer", "Popüler", None);
        let tl = TrackList { album: false, source_dot: false, plays: p.top_plays.clone(), ..TrackList::new(format!("populer-{}", c.key), PlayAs::Tracks(c.play.clone())) };
        let rows: Vec<usize> = (0..n).collect();
        self.track_rows(&mut left, &tl, &p.top, &rows, None);
        if p.top.len() > 5 {
            let r = kit::space(&mut left, vec2(left_w, 36.0));
            let label = if more { "Daha az göster" } else { "Daha fazla göster" };
            if button::link(&left, r.left_center() + vec2(ds::S4, 0.0), Align2::LEFT_CENTER, ("populer-daha", c.key.as_str()), label, ds::title_bold(), ds::TEXT2, 200.0).1 {
                ui.data_mut(|d| d.insert_temp(more_id, !more));
            }
        }
        let mut used = left.min_rect().height();
        // Dar alanda son yayın popülerlerin altında.
        let below = p.latest_release.clone().filter(|_| w < 900.0);
        if let Some(a) = below {
            let title = pos2(origin.x, origin.y + used + ds::S6 + 16.0);
            kit::text(ui, title, Align2::LEFT_CENTER, "Son yayın", ds::h2(), ds::TEXT, w);
            let card = Rect::from_min_size(pos2(origin.x, title.y + 16.0 + ds::S3), vec2(w.min(520.0), 120.0));
            if self.release_tile(ui, card, &a) {
                self.open_release(&a, false);
            }
            used = card.bottom() - origin.y;
        }
        if let Some(a) = side {
            let x = origin.x + left_w + ds::S8;
            let title = pos2(x, origin.y + ds::S6 + 16.0);
            kit::text(ui, title, Align2::LEFT_CENTER, "Son yayın", ds::h2(), ds::TEXT, SIDE_W);
            let card = Rect::from_min_size(pos2(x, title.y + 16.0 + ds::S3), vec2(SIDE_W, 132.0));
            if self.release_tile(ui, card, &a) {
                self.open_release(&a, false);
            }
            used = used.max(card.bottom() - origin.y);
        }
        kit::space(ui, vec2(w, used));
    }

    /// Son yayın kartı: kapak, ad, tarih, tür ve parça sayısı. Tıklandıysa true.
    fn release_tile(&mut self, ui: &egui::Ui, rect: Rect, a: &AlbumCard) -> bool {
        let resp = kit::click(ui, rect, ("son-yayin", a.id.as_str()), &a.name);
        let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
        ui.painter().rect_filled(rect, ds::R_M, ds::mix(ds::SURFACE, ds::ITEM, hover));
        let cover = Rect::from_min_size(rect.min + Vec2::splat(ds::S3), Vec2::splat(rect.height() - 2.0 * ds::S3));
        self.image(ui, a.image.as_deref(), cover, ds::R_S, ds::BOX);
        let x = cover.right() + ds::S4;
        let tw = rect.right() - x - ds::S3;
        let mut y = cover.top() + 6.0;
        if !a.date.is_empty() {
            kit::text(ui, pos2(x, y), Align2::LEFT_TOP, &a.date, ds::small(), ds::TEXT2, tw);
            y += 22.0;
        }
        let h = kit::text_wrapped(ui, pos2(x, y), &a.name, ds::title_bold(), ds::TEXT, tw, 2);
        y += h + 6.0;
        let mut sub = a.kind.to_string();
        if let Some(n) = a.tracks {
            sub.push_str(&format!(" · {n} parça"));
        }
        kit::text(ui, pos2(x, y), Align2::LEFT_TOP, &sub, ds::small(), ds::TEXT2, tw);
        kit::focus_ring(ui, &resp, rect, ds::R_M);
        resp.clicked()
    }

    /// Diskografi: sekmeler (popüler yayınlar, albümler, single'lar, derlemeler) ve "Tümünü göster".
    fn sp_discography(&mut self, ui: &mut egui::Ui, c: &ArtistCtx, p: &ArtistPage) {
        let tabs: Vec<(String, &Vec<AlbumCard>)> = [
            ("Popüler yayınlar".to_string(), &p.popular),
            (count_label("Albümler", p.totals[0], p.albums.len()), &p.albums),
            (count_label("Single'lar ve EP'ler", p.totals[1], p.singles.len()), &p.singles),
            (count_label("Derlemeler", p.totals[2], p.compilations.len()), &p.compilations),
        ]
        .into_iter()
        .filter(|(_, v)| !v.is_empty())
        .collect();
        if tabs.is_empty() {
            return;
        }
        if kit::section(ui, "diskografi", "Diskografi", Some("Tümünü göster")) {
            self.go(Route::Discography(c.key.clone()));
        }
        let tab_id = ui.make_persistent_id(("disko-sekme", c.key.as_str()));
        let mut tab = ui.data(|d| d.get_temp::<usize>(tab_id).unwrap_or(0)).min(tabs.len() - 1);
        let w = ui.available_width();
        let row = kit::space(ui, vec2(w, 36.0));
        let mut x = row.left();
        for (i, (label, _)) in tabs.iter().enumerate() {
            let (r, clicked) = button::chip(ui, pos2(x, row.top()), ("disko", c.key.as_str(), i), label, tab == i);
            if clicked {
                tab = i;
                ui.data_mut(|d| d.insert_temp(tab_id, i));
            }
            x = r.right() + ds::S2;
        }
        ui.add_space(ds::S3);
        let list = tabs[tab].1;
        let cards = album_cards(list);
        if let Some((i, o)) = self.card_row(ui, &format!("disko{tab}-{}", c.key), &cards, 160.0)
            && (o.open || o.play)
        {
            self.open_release(&list[i], o.play);
        }
    }

    // ---------------------------------------------------------------- SoundCloud düzeni

    fn sc_artist(&mut self, ui: &mut egui::Ui, c: &ArtistCtx) {
        let tab_id = ui.make_persistent_id(("sc-sekme", c.key.as_str()));
        let mut tab: ScTab = ui.data(|d| d.get_temp(tab_id)).unwrap_or_default();
        // Uzun sekmelerde (bütün parçalar, repostlar) yalnız görünen satırlar çizilir.
        super::dev_scroll(egui::ScrollArea::vertical()).id_salt(("sc-sanatci", c.key.as_str())).auto_shrink(false).show_viewport(ui, |ui, viewport| {
            let w = ui.available_width();
            self.sc_header(ui, c, w);
            self.artist_actions(ui, c);
            self.artist_states(ui, c);
            let Some(p) = c.page.clone() else {
                self.liked_section(ui, c);
                return;
            };
            // Sekmeler: içeriği olanlar.
            let tabs: Vec<(ScTab, String)> = [
                (ScTab::All, "Tümü".to_string()),
                (ScTab::Popular, "Popüler".to_string()),
                (ScTab::Tracks, match p.track_count {
                    Some(n) if n > 0 => format!("Parçalar {}", grouped(n)),
                    _ => "Parçalar".into(),
                }),
                (ScTab::Albums, "Albümler".into()),
                (ScTab::Playlists, "Playlist'ler".into()),
                (ScTab::Reposts, "Repostlar".into()),
                (ScTab::About, "Hakkında".into()),
            ]
            .into_iter()
            .filter(|(t, _)| match t {
                ScTab::Popular => !p.top.is_empty(),
                ScTab::Albums => !p.albums.is_empty(),
                ScTab::Playlists => !p.singles.is_empty(),
                _ => true,
            })
            .collect();
            if !tabs.iter().any(|(t, _)| *t == tab) {
                tab = ScTab::All;
            }
            ui.add_space(ds::S2);
            let row = kit::space(ui, vec2(w, 36.0));
            let mut x = row.left();
            for (t, label) in &tabs {
                let (r, clicked) = button::chip(ui, pos2(x, row.top()), ("sc-sekme", c.key.as_str(), *t as u8), label, tab == *t);
                if clicked {
                    tab = *t;
                    ui.data_mut(|d| d.insert_temp(tab_id, tab));
                    if let Some(id) = sc_tab_list(&c.key, tab) {
                        self.ensure_list(&id);
                    }
                }
                x = r.right() + ds::S2;
            }
            ui.add_space(ds::S2);
            match tab {
                ScTab::All => self.sc_overview(ui, c, &p, tab_id),
                ScTab::Popular => {
                    let tl = TrackList { album: false, source_dot: false, ..TrackList::new(format!("sc-populer-{}", c.key), PlayAs::Tracks(c.play.clone())) };
                    let rows: Vec<usize> = (0..p.top.len()).collect();
                    ui.add_space(ds::S3);
                    self.track_rows(ui, &tl, &p.top, &rows, Some(viewport));
                }
                ScTab::Tracks | ScTab::Reposts => {
                    let id = sc_tab_list(&c.key, tab).expect("liste sekmesi");
                    self.ensure_list(&id);
                    let (tracks, loading, error) = self.tracks_of(&id);
                    ui.add_space(ds::S3);
                    if tracks.is_empty() {
                        if loading || error.is_none() {
                            states::skeleton_rows(ui, 6);
                        }
                        if let Some(e) = error
                            && kit::states::error(ui, "sc-liste-hata", &format!("Liste alınamadı: {e}"), true)
                        {
                            self.engine.send(Cmd::LoadList(id.clone()));
                        }
                        if !loading && tracks.is_empty() && self.tracks_of(&id).2.is_none() && tab == ScTab::Reposts {
                            states::empty(ui, "repost-yok", Icon::Repeat, "Repost yok", "Bu sanatçı henüz bir parça repostlamamış.", None);
                        }
                    } else {
                        let tl = TrackList { album: false, source_dot: false, ..TrackList::new(format!("sc-liste-{}-{:?}", c.key, tab), PlayAs::List(id.clone())) };
                        let rows: Vec<usize> = (0..tracks.len()).collect();
                        self.track_rows(ui, &tl, &tracks, &rows, Some(viewport));
                    }
                }
                ScTab::Albums | ScTab::Playlists => {
                    let list = if tab == ScTab::Albums { &p.albums } else { &p.singles };
                    ui.add_space(ds::S3);
                    let cards = album_cards(list);
                    if let Some((i, o)) = self.card_grid(ui, &format!("sc-izgara-{:?}", tab), &cards, 160.0)
                        && (o.open || o.play)
                    {
                        self.open_release(&list[i], o.play);
                    }
                    if (tab == ScTab::Albums && p.albums.len() >= 24) || (tab == ScTab::Playlists && p.singles.len() >= 24) {
                        let r = kit::space(ui, vec2(w, 40.0));
                        if button::link(ui, r.left_center(), Align2::LEFT_CENTER, "sc-tum-yayin", "Bütün albüm ve playlist'ler", ds::title_bold(), ds::TEXT2, 300.0).1 {
                            self.go(Route::Discography(c.key.clone()));
                        }
                    }
                }
                ScTab::About => self.artist_about(ui, c, &p, w),
            }
            ui.add_space(ds::S8);
        });
    }

    /// SoundCloud başlığı: ince geniş bant, üstüne binen yuvarlak avatar; adın yanında rozet,
    /// altında konum ve sayılar.
    fn sc_header(&mut self, ui: &mut egui::Ui, c: &ArtistCtx, w: f32) {
        let p = c.page.as_ref();
        let narrow = w < 620.0;
        let band_h = (w / 4.77).clamp(110.0, 200.0);
        let d = if narrow { 104.0 } else { 148.0 };
        let has_loc = p.is_some_and(|p| !p.location.is_empty());
        let text_h = ds::S3 + (if narrow { 24.0 } else { 32.0 }) * 1.25 + 6.0 + if has_loc { 24.0 } else { 0.0 } + 20.0;
        let r = kit::space(ui, vec2(w, band_h + (d * 0.5 + ds::S3).max(text_h) + ds::S2));
        let band = Rect::from_min_size(r.min, vec2(w, band_h));
        match p.and_then(|p| p.banner.clone()) {
            Some(b) => {
                kit::round_gradient(ui, band, ds::R_XL, ds::mix(ds::SOUNDCLOUD, ds::BG, 0.6), ds::SURFACE, false);
                self.image_at(ui, Some(&b), band, ds::R_XL, Color32::TRANSPARENT, vec2(0.5, 0.5));
            }
            None => kit::round_gradient(ui, band, ds::R_XL, ds::mix(ds::SOUNDCLOUD, ds::BG, 0.45), ds::mix(ds::SOUNDCLOUD, ds::BG, 0.88), false),
        }
        let center = pos2(band.left() + ds::S6 + d / 2.0, band.bottom());
        ui.painter().circle_filled(center, d / 2.0 + 5.0, ds::BG);
        if c.portrait.is_some() {
            self.avatar(ui, c.portrait.as_deref(), center, d / 2.0);
        } else {
            initial_avatar(ui, center, d / 2.0, &c.name);
        }
        let x = center.x + d / 2.0 + ds::S5;
        let tw = r.right() - x - ds::S3;
        let name_font = bold(if narrow { 24.0 } else { 32.0 });
        let y = band.bottom() + ds::S3;
        let nw = kit::text(ui, pos2(x, y), Align2::LEFT_TOP, &c.name, name_font.clone(), ds::TEXT, tw - 30.0);
        if p.is_some_and(|p| p.verified) {
            let h = name_font.size * 1.2;
            icons::paint_at(ui.painter(), pos2(x + nw + 18.0, y + h / 2.0), 22.0, Icon::Verified, VERIFIED);
        }
        let mut y = y + name_font.size * 1.25 + 6.0;
        if let Some(loc) = p.map(|p| p.location.as_str()).filter(|l| !l.is_empty()) {
            icons::paint_at(ui.painter(), pos2(x + 8.0, y + 9.0), 16.0, Icon::MapPin, ds::TEXT2);
            kit::text(ui, pos2(x + 22.0, y), Align2::LEFT_TOP, loc, ds::body(), ds::TEXT2, tw - 22.0);
            y += 24.0;
        }
        let mut stats = Vec::new();
        if let Some(n) = p.and_then(|p| p.followers) {
            stats.push(format!("{} takipçi", compact(n)));
        }
        if let Some(n) = p.and_then(|p| p.followings) {
            stats.push(format!("{} takip", compact(n)));
        }
        if let Some(n) = p.and_then(|p| p.track_count) {
            stats.push(format!("{} parça", grouped(n)));
        }
        if !c.liked.is_empty() {
            stats.push(format!("kütüphanende {}", c.liked.len()));
        }
        kit::text(ui, pos2(x, y), Align2::LEFT_TOP, &stats.join("  ·  "), ds::small(), ds::TEXT2, tw);
    }

    /// "Tümü" sekmesi: popüler ve son yüklenenlerden beşer, albümler, playlist'ler, benzerler.
    fn sc_overview(&mut self, ui: &mut egui::Ui, c: &ArtistCtx, p: &ArtistPage, tab_id: egui::Id) {
        let w = ui.available_width();
        let mut jump = None;
        for (tab, title, list) in [(ScTab::Popular, "Popüler", &p.top), (ScTab::Tracks, "Son yüklenenler", &p.latest)] {
            if list.is_empty() {
                continue;
            }
            let more = (list.len() > 5).then_some("Tümünü göster");
            if kit::section(ui, &format!("sc-{title}"), title, more) {
                jump = Some(tab);
            }
            let tl = TrackList { album: false, source_dot: false, ..TrackList::new(format!("sc-{title}-{}", c.key), PlayAs::Tracks(c.play.clone())) };
            let rows: Vec<usize> = (0..list.len().min(5)).collect();
            self.track_rows(ui, &tl, list, &rows, None);
        }
        if let Some(t) = jump {
            ui.data_mut(|d| d.insert_temp(tab_id, t));
            if let Some(id) = sc_tab_list(&c.key, t) {
                self.ensure_list(&id);
            }
        }
        for (title, list) in [("Albümler", &p.albums), ("Playlist'ler", &p.singles)] {
            if list.is_empty() {
                continue;
            }
            kit::section(ui, &format!("sc-{title}"), title, None);
            let cards = album_cards(list);
            if let Some((i, o)) = self.card_row(ui, &format!("sc-satir-{title}"), &cards, 160.0)
                && (o.open || o.play)
            {
                self.open_release(&list[i], o.play);
            }
        }
        self.liked_section(ui, c);
        if !p.related.is_empty() {
            kit::section(ui, "sc-benzer", "Benzer sanatçılar", None);
            self.artist_cards(ui, "sc-benzer", &p.related, true);
        }
        if !p.bio.is_empty() {
            self.artist_about(ui, c, p, w);
        }
    }

    // ---------------------------------------------------------------- ortak parçalar

    /// Eylemler: çal, karıştır, takip et (Spotify) / SoundCloud'da aç, radyo, diğer.
    fn artist_actions(&mut self, ui: &mut egui::Ui, c: &ArtistCtx) {
        let (play, shuffle, rest) = self.action_bar(ui, &c.key, c.playing, !c.playable.is_empty());
        if play {
            if c.this_ctx { self.engine.send(Cmd::TogglePlay) } else { self.play_tracks(c.playable.clone(), 0, c.play.clone()) }
        }
        if shuffle && !c.playable.is_empty() {
            if !self.now().shuffle {
                self.engine.send(Cmd::ToggleShuffle);
            }
            let start = rand::random_range(0..c.playable.len());
            self.play_tracks(c.playable.clone(), start, c.play.clone());
        }
        let y = rest.center().y;
        let mut x = rest.left();
        if let Some(p) = &c.page {
            match (p.source, p.following) {
                (Source::Spotify, Some(f)) => {
                    let (r, resp) = button::pill(ui, pos2(x, y), Align2::LEFT_CENTER, ("takip", c.key.as_str()), if f { "Takip ediliyor" } else { "Takip et" }, Some(if f { Icon::UserCheck } else { Icon::UserPlus }));
                    if resp.on_hover_text(if f { "Takibi bırak" } else { "Yeni yayınları kütüphanende gör" }).clicked() {
                        self.engine.send(Cmd::FollowArtist(c.key.clone(), !f));
                    }
                    x = r.right() + ds::S3;
                }
                (Source::SoundCloud, _) => {
                    if let Some(url) = &p.url {
                        let (r, resp) = button::pill(ui, pos2(x, y), Align2::LEFT_CENTER, ("sc-profil", c.key.as_str()), "SoundCloud'da aç", Some(Icon::External));
                        if resp.on_hover_text("Takip ve mesaj SoundCloud'da").clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                        }
                        x = r.right() + ds::S3;
                    }
                }
                _ => {}
            }
        }
        if let Some(seed) = c.playable.first() {
            let (r, resp) = button::pill(ui, pos2(x, y), Align2::LEFT_CENTER, ("radyo", c.key.as_str()), "Radyo", Some(Icon::Radio));
            if resp.on_hover_text("Bu sanatçıya benzer parçalarla istasyon").clicked() {
                self.engine.send(Cmd::StartRadio(seed.clone()));
            }
            x = r.right() + ds::S2;
        }
        let Some(p) = &c.page else { return };
        let m = Rect::from_center_size(pos2(x + 20.0, y), Vec2::splat(36.0));
        let resp = button::IconButton::new(Icon::Dots, "Diğer seçenekler").id(("sanatci-menu", c.key.as_str())).glyph(24.0).show(ui, m);
        egui::Popup::menu(&resp).show(|ui| {
            if menu::item(ui, Icon::Disc, "Bütün yayınlar").clicked() {
                self.go(Route::Discography(c.key.clone()));
                ui.close();
            }
            if !c.playable.is_empty() && menu::item(ui, Icon::Queue, "Popülerleri kuyruğa ekle").clicked() {
                for t in c.playable.iter().take(10) {
                    self.engine.send(Cmd::Enqueue(t.clone()));
                }
                ui.close();
            }
            if let Some(url) = &p.url {
                if menu::item(ui, Icon::Link, "Bağlantıyı kopyala").clicked() {
                    ui.ctx().copy_text(url.clone());
                    self.engine.notify(ToastKind::Success, "Bağlantı panoya kopyalandı");
                    ui.close();
                }
                if menu::item(ui, Icon::External, if p.source == Source::Spotify { "Spotify'da aç" } else { "SoundCloud'da aç" }).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                    ui.close();
                }
            }
        });
    }

    /// Yükleniyor / hata / bulunamadı durumları.
    fn artist_states(&mut self, ui: &mut egui::Ui, c: &ArtistCtx) {
        if c.page.is_some() {
            return;
        }
        if c.loading {
            states::skeleton_rows(ui, 5);
        } else if let Some(e) = &c.failed {
            if !c.key.starts_with("ad:") && kit::states::error(ui, "sanatci-hata", &format!("Sanatçı sayfası alınamadı: {e}"), true) {
                self.retry_page(&c.key);
            }
        } else if c.key.starts_with("ad:") && c.liked.is_empty() {
            states::empty(ui, "sanatci-yok", Icon::User, "Sanatçı bulunamadı", "Bu sanatçının servis sayfası yok.", None);
        }
    }

    /// Kütüphanedeki parçaları (iki servis; konuk olduğu parçalar dahil).
    fn liked_section(&mut self, ui: &mut egui::Ui, c: &ArtistCtx) {
        if c.liked.is_empty() {
            return;
        }
        let all_id = ui.make_persistent_id(("begeni-tum", c.key.as_str()));
        let all = ui.data(|d| d.get_temp::<bool>(all_id).unwrap_or(false));
        let label = (c.liked.len() > 5).then_some(if all { "Daha az göster" } else { "Tümünü göster" });
        if kit::section(ui, "begenilen", &format!("Beğendiğin {} parça", c.liked.len()), label) {
            ui.data_mut(|d| d.insert_temp(all_id, !all));
        }
        let n = if all { c.liked.len() } else { c.liked.len().min(5) };
        let tl = TrackList::new(format!("begeni-{}", c.key), PlayAs::Tracks(c.play.clone()));
        let rows: Vec<usize> = (0..n).collect();
        self.track_rows(ui, &tl, &c.liked, &rows, None);
    }

    fn artist_playlists(&mut self, ui: &mut egui::Ui, p: &ArtistPage) {
        if p.playlists.is_empty() {
            return;
        }
        kit::section(ui, "sanatci-liste", &format!("{} ile ilgili playlist'ler", p.name), None);
        let cards: Vec<Card> = p.playlists.iter().map(|x| Card::new(&x.name, if x.owner.is_empty() { "Spotify".into() } else { x.owner.clone() }, x.image.clone())).collect();
        if let Some((i, o)) = self.card_row(ui, "sanatci-liste", &cards, 160.0) {
            let id = ListId::Playlist(p.playlists[i].source, p.playlists[i].id.clone());
            self.list_menu(&o.resp, &id);
            if o.play {
                self.play_list(&id);
            } else if o.open {
                self.go(Route::List(id));
            }
        }
    }

    /// Hakkında: portre, sayılar, biyografi (açılır), bağlantılar; genişse yanında şehirler.
    fn artist_about(&mut self, ui: &mut egui::Ui, c: &ArtistCtx, p: &ArtistPage, w: f32) {
        if p.bio.trim().is_empty() && p.followers.is_none() && p.links.is_empty() {
            return;
        }
        kit::section(ui, "hakkinda", "Hakkında", None);
        let card_w = w.min(1100.0);
        let pad = ds::S6;
        let img = if w >= 720.0 { 200.0 } else { 0.0 };
        let cities = !p.top_cities.is_empty() && w >= 1000.0;
        let right_w = if cities { 280.0 } else { 0.0 };
        let x0 = ui.cursor().left();
        let top = ui.cursor().top();
        let tx = x0 + pad + if img > 0.0 { img + pad } else { 0.0 };
        let tw = card_w - (tx - x0) - pad - if cities { right_w + pad } else { 0.0 };
        let bg = ui.painter().add(egui::Shape::Noop);
        let mut y = top + pad;
        // Sayılar
        let stat = |ui: &egui::Ui, big: String, small: &str, y: &mut f32, icon: Option<Icon>| {
            let mut x = tx;
            if let Some(ic) = icon {
                icons::paint_at(ui.painter(), pos2(x + 11.0, *y + 16.0), 20.0, ic, ds::TEXT2);
                x += 30.0;
            }
            let bw = kit::text(ui, pos2(x, *y), Align2::LEFT_TOP, &big, bold(26.0), ds::TEXT, tw);
            kit::text(ui, pos2(x + bw + 10.0, *y + 30.0), Align2::LEFT_BOTTOM, small, ds::body(), ds::TEXT2, tw - bw - 10.0);
            *y += 40.0;
        };
        if let Some(m) = p.monthly {
            stat(ui, grouped(m), "aylık dinleyici", &mut y, None);
        }
        if let Some(f) = p.followers {
            stat(ui, grouped(f), "takipçi", &mut y, None);
        }
        if let Some(r) = p.world_rank {
            stat(ui, format!("#{r}"), "dünya sıralaması", &mut y, Some(Icon::Trophy));
        }
        if p.verified {
            icons::paint_at(ui.painter(), pos2(tx + 10.0, y + 11.0), 20.0, Icon::Verified, VERIFIED);
            kit::text(ui, pos2(tx + 28.0, y + 11.0), Align2::LEFT_CENTER, &format!("Doğrulanmış {} sanatçısı", p.source.label()), ds::body(), ds::TEXT, tw - 28.0);
            y += 32.0;
        }
        // Biyografi: kapalıyken 5 satır, "Devamını oku" ile tamamı.
        let bio = p.bio.trim();
        if !bio.is_empty() {
            y += ds::S2;
            let open_id = ui.make_persistent_id(("bio-acik", c.key.as_str()));
            let open = ui.data(|d| d.get_temp::<bool>(open_id).unwrap_or(false));
            let full = kit::galley_wrapped(ui, bio, ds::body(), ds::TEXT2, tw, usize::MAX);
            let rows = if open { usize::MAX } else { 5 };
            let h = kit::text_wrapped(ui, pos2(tx, y), bio, ds::body(), ds::TEXT2, tw, rows);
            y += h + ds::S2;
            if full.rows.len() > 5 {
                let label = if open { "Daha az" } else { "Devamını oku" };
                let (_, clicked) = button::link(ui, pos2(tx, y), Align2::LEFT_TOP, ("bio-daha", c.key.as_str()), label, ds::title_bold(), ds::TEXT, 200.0);
                if clicked {
                    ui.data_mut(|d| d.insert_temp(open_id, !open));
                }
                y += 28.0;
            }
        }
        // Bağlantılar
        if !p.links.is_empty() {
            y += ds::S2;
            let mut lx = tx;
            for (i, (name, url)) in p.links.iter().enumerate() {
                let est = kit::galley(ui, name, ds::title_bold(), ds::TEXT, 260.0).size().x + 54.0;
                if lx + est > tx + tw && lx > tx {
                    lx = tx;
                    y += 42.0;
                }
                let (r, resp) = button::pill(ui, pos2(lx, y + 17.0), Align2::LEFT_CENTER, ("baglanti", c.key.as_str(), i), name, Some(link_icon(name, url)));
                if resp.on_hover_text(url).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                }
                lx = r.right() + ds::S2;
            }
            y += 42.0;
        }
        let mut bottom = y + pad - ds::S2;
        // Portre
        if img > 0.0 {
            let ir = Rect::from_min_size(pos2(x0 + pad, top + pad), Vec2::splat(img));
            self.image(ui, c.portrait.as_deref(), ir, ds::R_M, ds::BOX);
            bottom = bottom.max(ir.bottom() + pad);
        }
        // Şehirler
        if cities {
            let cx = x0 + card_w - pad - right_w;
            let mut cy = top + pad;
            kit::text(ui, pos2(cx, cy), Align2::LEFT_TOP, "Dinleyicilerin olduğu yerler", ds::title_bold(), ds::TEXT, right_w);
            cy += 34.0;
            let max = p.top_cities.iter().map(|c| c.2).max().unwrap_or(1).max(1) as f32;
            for (i, (city, country, n)) in p.top_cities.iter().enumerate() {
                kit::text(ui, pos2(cx, cy), Align2::LEFT_TOP, &format!("{}. {city}{}", i + 1, if country.is_empty() { String::new() } else { format!(", {country}") }), ds::body(), ds::TEXT, right_w - 90.0);
                kit::text(ui, pos2(cx + right_w, cy), Align2::RIGHT_TOP, &compact(*n), ds::small(), ds::TEXT2, 90.0);
                let bar = Rect::from_min_size(pos2(cx, cy + 24.0), vec2(right_w, 4.0));
                ui.painter().rect_filled(bar, 2.0, ds::TRACK);
                ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(right_w * (*n as f32 / max), 4.0)), 2.0, ds::GREEN);
                cy += 42.0;
            }
            bottom = bottom.max(cy + pad - 10.0);
        }
        let card = Rect::from_min_max(pos2(x0, top), pos2(x0 + card_w, bottom));
        ui.painter().set(bg, egui::Shape::rect_filled(card, ds::R_L, ds::SURFACE));
        kit::space(ui, vec2(w, card.height()));
    }

    /// Yayın kartı açılınca: Spotify albüm sayfası, SoundCloud playlist (albüm) listesi.
    /// `play`: açılır açılmaz çal.
    pub(crate) fn open_release(&mut self, a: &AlbumCard, play: bool) {
        if play {
            self.autoplay = Some(a.id.clone());
        }
        self.open_album_card(a);
    }

    /// Yayın kartı açılınca: Spotify albüm sayfası, SoundCloud playlist (albüm) listesi.
    pub(crate) fn open_album_card(&mut self, a: &AlbumCard) {
        match a.source {
            Source::Spotify => self.go(Route::Album(a.id.clone())),
            Source::SoundCloud => {
                let id = ListId::Playlist(Source::SoundCloud, a.id.clone());
                if self.autoplay.as_deref() == Some(a.id.as_str()) {
                    self.autoplay = None;
                    self.play_list(&id);
                }
                self.go(Route::List(id));
            }
        }
    }

    // ---------------------------------------------------------------- diskografi sayfası

    /// Sanatçının bütün yayınları: türe göre süz, tarihe göre sırala.
    pub(crate) fn discography_page(&mut self, ui: &mut egui::Ui, key: &str) {
        let (disc, name, totals) = {
            let st = self.engine.state.lock().unwrap();
            let page = st.artist_pages.get(key);
            (st.discographies.get(key).cloned().unwrap_or_default(), page.map(|p| p.name.clone()).unwrap_or_default(), page.map(|p| p.totals).unwrap_or_default())
        };
        let sc = key.starts_with("sc-user:");
        let filter_id = ui.make_persistent_id(("disko-suz", key));
        let order_id = ui.make_persistent_id(("disko-sira", key));
        let mut filter: u8 = ui.data(|d| d.get_temp(filter_id)).unwrap_or(0);
        let mut oldest: bool = ui.data(|d| d.get_temp(order_id)).unwrap_or(false);
        scroll(ui, ("diskografi", key), |ui| {
            let w = ui.available_width();
            ui.add_space(ds::S2);
            let r = kit::space(ui, vec2(w, 40.0));
            if !name.is_empty() && button::link(ui, r.left_center(), Align2::LEFT_CENTER, ("disko-ad", key), &name, ds::h1(), ds::TEXT, w * 0.6).1 {
                self.go(Route::Artist(key.to_string()));
            }
            let sub = if disc.items.is_empty() { String::new() } else { format!("{} yayın", disc.items.len()) };
            kit::text(ui, r.right_center(), Align2::RIGHT_CENTER, &sub, ds::body(), ds::TEXT2, 200.0);
            ui.add_space(ds::S2);
            let row = kit::space(ui, vec2(w, 36.0));
            let labels: Vec<String> = if sc {
                vec!["Tümü".into(), "Albümler".into(), "Playlist'ler".into()]
            } else {
                vec!["Tümü".into(), count_label("Albümler", totals[0], 0), count_label("Single'lar ve EP'ler", totals[1], 0), count_label("Derlemeler", totals[2], 0)]
            };
            let mut x = row.left();
            for (i, label) in labels.iter().enumerate() {
                let (cr, clicked) = button::chip(ui, pos2(x, row.top()), ("disko-suz", key, i), label, filter == i as u8);
                if clicked {
                    filter = i as u8;
                    ui.data_mut(|d| d.insert_temp(filter_id, filter));
                }
                x = cr.right() + ds::S2;
            }
            let (_, resp) = button::pill(ui, row.right_center(), Align2::RIGHT_CENTER, ("disko-sira", key), if oldest { "En eski" } else { "En yeni" }, Some(if oldest { Icon::SortUp } else { Icon::SortDown }));
            if resp.on_hover_text("Sıralamayı değiştir").clicked() {
                oldest = !oldest;
                ui.data_mut(|d| d.insert_temp(order_id, oldest));
            }
            ui.add_space(ds::S4);
            if disc.items.is_empty() {
                if let Some(e) = &disc.error {
                    if kit::states::error(ui, "disko-hata", &format!("Yayınlar alınamadı: {e}"), true) {
                        self.engine.send(Cmd::LoadDiscography(key.to_string()));
                    }
                } else {
                    let rr = kit::space(ui, vec2(w, 240.0));
                    for i in 0..((w / 196.0) as usize).max(1) {
                        states::skeleton(ui, Rect::from_min_size(rr.min + vec2(i as f32 * 196.0, 0.0), Vec2::splat(180.0)), ds::R_M);
                    }
                }
                return;
            }
            let mut items: Vec<&AlbumCard> = disc
                .items
                .iter()
                .filter(|a| match (sc, filter) {
                    (_, 0) => true,
                    (true, 1) => a.kind == "Albüm",
                    (true, _) => a.kind == "Playlist",
                    (false, 1) => a.kind == "Albüm",
                    (false, 2) => matches!(a.kind, "Single" | "EP"),
                    (false, _) => a.kind == "Derleme",
                })
                .collect();
            // Servis en yeniyi önce verir; SoundCloud'da albüm ve playlist'ler karışık gelir.
            items.sort_by_key(|a| std::cmp::Reverse(a.year.unwrap_or(0)));
            if oldest {
                items.reverse();
            }
            if items.is_empty() {
                states::empty(ui, "disko-bos", Icon::Disc, "Bu türde yayın yok", "Başka bir süzgeç dene.", None);
                return;
            }
            let owned: Vec<AlbumCard> = items.into_iter().cloned().collect();
            let cards = album_cards(&owned);
            if let Some((i, o)) = self.card_grid(ui, &format!("disko-izgara-{filter}-{oldest}"), &cards, 160.0)
                && (o.open || o.play)
            {
                self.open_release(&owned[i], o.play);
            }
        });
    }
}

/// Spotify başlık metni, alttan yukarı: bilgi satırı, büyük ad, rozet.
fn hero_text(ui: &egui::Ui, c: &ArtistCtx, bottom_left: egui::Pos2, max_w: f32, on_image: bool) {
    let p = c.page.as_ref();
    let mut meta = Vec::new();
    if let Some(m) = p.and_then(|p| p.monthly) {
        meta.push(format!("{} aylık dinleyici", grouped(m)));
    } else if let Some(f) = p.and_then(|p| p.followers) {
        meta.push(format!("{} takipçi", grouped(f)));
    }
    if !c.liked.is_empty() {
        meta.push(format!("Kütüphanende {} parça", c.liked.len()));
    }
    let meta_y = bottom_left.y - 10.0;
    kit::text(ui, pos2(bottom_left.x, meta_y), Align2::LEFT_CENTER, &meta.join("  •  "), ds::body(), Color32::from_white_alpha(232), max_w);
    let px = [84.0, 68.0, 52.0, 40.0].into_iter().find(|s| kit::galley(ui, &c.name, bold(*s), Color32::WHITE, f32::INFINITY).size().x <= max_w).unwrap_or(34.0);
    let g = kit::galley(ui, &c.name, bold(px), Color32::WHITE, max_w);
    let top = meta_y - 16.0 - g.size().y;
    if on_image {
        // Açık görsel üstünde de okunsun: hafif gölge.
        let shadow = kit::galley(ui, &c.name, bold(px), Color32::from_black_alpha(110), max_w);
        ui.painter().galley(pos2(bottom_left.x + 1.0, top + 2.0), shadow, Color32::from_black_alpha(110));
    }
    ui.painter().galley(pos2(bottom_left.x, top), g, Color32::WHITE);
    let by = top - 4.0;
    if p.is_some_and(|p| p.verified) {
        ui.painter().circle_filled(pos2(bottom_left.x + 11.0, by), 9.0, Color32::WHITE);
        icons::paint_at(ui.painter(), pos2(bottom_left.x + 11.0, by), 22.0, Icon::Verified, VERIFIED);
        kit::text(ui, pos2(bottom_left.x + 28.0, by), Align2::LEFT_CENTER, "Doğrulanmış sanatçı", ds::body(), Color32::WHITE, max_w);
    } else if p.is_some() {
        ui.painter().circle_filled(pos2(bottom_left.x + 6.0, by), 5.0, ds::SPOTIFY);
        kit::text(ui, pos2(bottom_left.x + 18.0, by), Align2::LEFT_CENTER, "Spotify sanatçısı", ds::body(), Color32::WHITE, max_w);
    }
}

/// Fotoğraf yokken: adın ilk harfi, koyu dairede.
fn initial_avatar(ui: &egui::Ui, center: egui::Pos2, r: f32, name: &str) {
    ui.painter().circle_filled(center, r, ds::BOX);
    let ch: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into());
    kit::text(ui, center, Align2::CENTER_CENTER, &ch, bold(r * 0.9), ds::TEXT2, r * 2.0);
}

/// "Albümler 33" (toplam biliniyorsa), yoksa yalnız ad.
fn count_label(label: &str, total: u32, have: usize) -> String {
    let n = (total as usize).max(have);
    if n > 0 { format!("{label} {n}") } else { label.to_string() }
}

/// Kartın alt yazısı: "2026 · Albüm".
fn release_sub(a: &AlbumCard) -> String {
    match a.year {
        Some(y) if y > 0 => format!("{y} · {}", a.kind),
        _ => a.kind.to_string(),
    }
}

/// SoundCloud sekmesinin listesi (servisten bütünü çekilen sekmeler).
fn sc_tab_list(key: &str, tab: ScTab) -> Option<ListId> {
    match tab {
        ScTab::Tracks => Some(ListId::ArtistTracks(key.to_string())),
        ScTab::Reposts => Some(ListId::ArtistReposts(key.to_string())),
        _ => None,
    }
}

/// Bağlantının simgesi (ad ya da adresten).
fn link_icon(name: &str, url: &str) -> Icon {
    let s = format!("{name} {url}").to_lowercase();
    if s.contains("instagram") {
        Icon::Instagram
    } else if s.contains("twitter") || s.contains("x.com") {
        Icon::XLogo
    } else if s.contains("facebook") {
        Icon::Facebook
    } else if s.contains("youtube") {
        Icon::Youtube
    } else if s.contains("tiktok") {
        Icon::Tiktok
    } else if s.contains("spotify") {
        Icon::SpotifyLogo
    } else if s.contains("soundcloud") {
        Icon::SoundCloudLogo
    } else {
        Icon::Globe
    }
}

/// Sanatçı adlı kartlar (kütüphane: farklı sanatçıların albümleri yan yana).
pub(crate) fn album_cards_with_artist(cards: &[AlbumCard]) -> Vec<Card> {
    cards.iter().map(|a| Card::new(&a.name, if a.artist.is_empty() { release_sub(a) } else { a.artist.clone() }, a.image.clone()).art(Art::Square)).collect()
}

pub(crate) fn album_cards(cards: &[AlbumCard]) -> Vec<Card> {
    cards.iter().map(|a| Card::new(&a.name, release_sub(a), a.image.clone()).art(Art::Square)).collect()
}
