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

use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, Rect, Vec2, pos2, vec2};

use super::{Cover, Hero, scroll};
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

/// Sayfanın iki düzende (ve Chill'de) kullanılan verisi.
pub(crate) struct ArtistCtx {
    pub key: String,
    pub name: String,
    pub page: Option<ArtistPage>,
    pub portrait: Option<String>,
    pub liked: Arc<Vec<Track>>,
    pub play: PlayContext,
    pub this_ctx: bool,
    pub playing: bool,
    pub loading: bool,
    pub failed: Option<String>,
}

impl ArtistCtx {
    fn playable(&self) -> &[Track] {
        self.page.as_ref().map(|p| p.top.as_slice()).filter(|tracks| !tracks.is_empty())
            .unwrap_or(self.liked.as_slice())
    }
}

/// SoundCloud sanatçı sayfası sekmeleri.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum ScTab {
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
        let c = self.artist_view(key);
        if key.starts_with("sc-user:") { self.sc_artist(ui, &c) } else { self.sp_artist(ui, &c) }
    }

    /// Sanatçı sayfasının verisi; başka sayfadan "çal" ile gelindiyse parçalar hazır olunca çalar.
    pub(crate) fn artist_view(&mut self, key: &str) -> ArtistCtx {
        let c = self.artist_ctx(key);
        if self.autoplay.as_deref() == Some(key) && !c.playable().is_empty() {
            self.autoplay = None;
            self.play_tracks(c.playable().to_vec(), 0, c.play.clone());
        }
        c
    }

    fn artist_ctx(&self, key: &str) -> ArtistCtx {
        let (page, loading, failed) = {
            let st = self.engine.state.lock().unwrap();
            (st.artist_pages.get(key).cloned(), st.pages_loading.contains(key), st.pages_failed.get(key).cloned())
        };
        let info = self.top_artists().into_iter().find(|a| a.key == key);
        let liked = self.artist_tracks_shared(key);
        let name = page
            .as_ref()
            .map(|p| p.name.clone())
            .or_else(|| info.as_ref().map(|a| a.name.clone()))
            .or_else(|| key.strip_prefix("ad:").map(String::from))
            .or_else(|| liked.first().and_then(|t| t.artist_links().into_iter().find(|(_, id)| *id == key).map(|(n, _)| n.to_string())))
            .unwrap_or_default();
        let portrait = page.as_ref().and_then(|p| p.image.clone()).or_else(|| info.as_ref().and_then(|a| a.image.clone()));
        let play = PlayContext::new(Context::Artist(key.to_string()), name.clone());
        let this_ctx = self.is_context(&play.ctx);
        ArtistCtx { key: key.to_string(), name, page, portrait, liked, playing: this_ctx && self.now().playing, this_ctx, play, loading, failed }
    }

    // ---------------------------------------------------------------- Spotify düzeni

    pub(crate) fn sp_artist(&mut self, ui: &mut egui::Ui, c: &ArtistCtx) {
        scroll(ui, ("sanatci", c.key.as_str()), |ui| {
            self.artist_hero(ui, c);
            self.sp_artist_body(ui, c);
        });
    }

    /// Spotify sanatçı sayfasının sahne altı: popüler + son yayın, beğendiklerin, diskografi,
    /// "şurada da var", listeler, benzerler, hakkında.
    pub(crate) fn sp_artist_body(&mut self, ui: &mut egui::Ui, c: &ArtistCtx) {
        {
            let w = ui.available_width();
            self.artist_states(ui, c);
            self.sp_popular(ui, c, w);
            self.liked_section(ui, c);
            let Some(p) = &c.page else { return };
            self.sp_discography(ui, c, p);
            if !p.appears_on.is_empty() {
                kit::section(ui, "sanatci-gorunur", t!("sanatci.gorunur"), None);
                let cards: Vec<Card> = p.appears_on.iter().map(|a| Card::new(&a.name, if a.artist.is_empty() { release_sub(a) } else { a.artist.clone() }, a.image.clone()).art(Art::Square).artists(if a.artist.is_empty() { Vec::new() } else { a.artists.clone() }, "")).collect();
                if let Some((i, o)) = self.card_row(ui, "sanatci-gorunur", &cards, 160.0)
                    && (o.open || o.play)
                {
                    self.open_release(&p.appears_on[i], o.play);
                }
            }
            self.artist_playlists(ui, p);
            if !p.related.is_empty() {
                kit::section(ui, "benzer", t!("sanatci.hayranlar"), None);
                self.artist_cards(ui, "benzer", &p.related, true);
            }
            self.artist_about(ui, c, p, w);
        }
    }

    /// Popüler parçalar ve (genişse) yanında son yayın kartı.
    pub(crate) fn sp_popular(&mut self, ui: &mut egui::Ui, c: &ArtistCtx, w: f32) {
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
        kit::section(&mut left, "populer", t!("sanatci.populer"), None);
        let tl = TrackList { album: false, source_dot: false, plays: p.top_plays.clone(), ..TrackList::new(format!("populer-{}", c.key), PlayAs::Tracks(c.play.clone())) };
        let rows: Vec<usize> = (0..n).collect();
        self.track_rows(&mut left, &tl, &p.top, &rows, None);
        if p.top.len() > 5 {
            let r = kit::space(&mut left, vec2(left_w, 36.0));
            let label = if more { t!("sayfalar.daha_az_goster") } else { t!("sayfalar.daha_fazla_goster") };
            if button::link(&left, r.left_center() + vec2(ds::S4, 0.0), Align2::LEFT_CENTER, ("populer-daha", c.key.as_str()), label, ds::title_bold(), ds::text2(), 200.0).1 {
                ui.data_mut(|d| d.insert_temp(more_id, !more));
            }
        }
        let mut used = left.min_rect().height();
        // Dar alanda son yayın popülerlerin altında.
        let below = p.latest_release.clone().filter(|_| w < 900.0);
        if let Some(a) = below {
            let title = pos2(origin.x, origin.y + used + ds::S6 + 16.0);
            kit::text(ui, title, Align2::LEFT_CENTER, t!("sanatci.son_yayin"), ds::h2(), ds::text(), w);
            let card = Rect::from_min_size(pos2(origin.x, title.y + 16.0 + ds::S3), vec2(w.min(520.0), 120.0));
            if self.release_tile(ui, card, &a) {
                self.open_release(&a, false);
            }
            used = card.bottom() - origin.y;
        }
        if let Some(a) = side {
            let x = origin.x + left_w + ds::S8;
            let title = pos2(x, origin.y + ds::S6 + 16.0);
            kit::text(ui, title, Align2::LEFT_CENTER, t!("sanatci.son_yayin"), ds::h2(), ds::text(), SIDE_W);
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
        ui.painter().rect_filled(rect, ds::r_m(), ds::mix(ds::surface(), ds::item(), hover));
        let cover = Rect::from_min_size(rect.min + Vec2::splat(ds::S3), Vec2::splat(rect.height() - 2.0 * ds::S3));
        self.image(ui, a.image.as_deref(), cover, ds::r_s(), ds::well());
        let x = cover.right() + ds::S4;
        let tw = rect.right() - x - ds::S3;
        let mut y = cover.top() + 6.0;
        if !a.date.is_empty() {
            kit::text(ui, pos2(x, y), Align2::LEFT_TOP, &a.date, ds::small(), ds::text2(), tw);
            y += 22.0;
        }
        let h = kit::text_wrapped(ui, pos2(x, y), &a.name, ds::title_bold(), ds::text(), tw, 2);
        y += h + 6.0;
        let mut sub = kind_label(a.kind).to_string();
        if let Some(n) = a.tracks {
            sub.push_str(&format!(" · {}", super::n_tracks(n as usize)));
        }
        kit::text(ui, pos2(x, y), Align2::LEFT_TOP, &sub, ds::small(), ds::text2(), tw);
        kit::focus_ring(ui, &resp, rect, ds::r_m());
        resp.clicked()
    }

    /// Diskografi: sekmeler (popüler yayınlar, albümler, single'lar, derlemeler) ve "Tümünü göster".
    pub(crate) fn sp_discography(&mut self, ui: &mut egui::Ui, c: &ArtistCtx, p: &ArtistPage) {
        let tabs: Vec<(String, &Vec<AlbumCard>)> = [
            (t!("sanatci.populer_yayinlar").to_string(), &p.popular),
            (count_label(t!("sayfalar.albumler"), p.totals[0], p.albums.len()), &p.albums),
            (count_label(t!("sanatci.single_ep"), p.totals[1], p.singles.len()), &p.singles),
            (count_label(t!("sanatci.derlemeler"), p.totals[2], p.compilations.len()), &p.compilations),
        ]
        .into_iter()
        .filter(|(_, v)| !v.is_empty())
        .collect();
        if tabs.is_empty() {
            return;
        }
        if kit::section(ui, "diskografi", t!("sanatci.diskografi"), Some(t!("sayfalar.tumunu_goster"))) {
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

    pub(crate) fn sc_artist(&mut self, ui: &mut egui::Ui, c: &ArtistCtx) {
        let tab_id = ui.make_persistent_id(("sc-sekme", c.key.as_str()));
        let mut tab: ScTab = ui.data(|d| d.get_temp(tab_id)).unwrap_or_default();
        // Uzun sekmelerde (bütün parçalar, repostlar) yalnız görünen satırlar çizilir.
        super::dev_scroll(egui::ScrollArea::vertical()).id_salt(("sc-sanatci", c.key.as_str())).auto_shrink(false).show_viewport(ui, |ui, viewport| {
            super::note_scroll(ui.ctx(), viewport.top());
            self.artist_hero(ui, c);
            self.sc_artist_body(ui, c, viewport, tab_id, &mut tab);
        });
    }

    /// SoundCloud sanatçı sayfasının sahne altı: sekmeler ve içerikleri (`viewport`: uzun
    /// listelerde yalnız görünen satırlar).
    pub(crate) fn sc_artist_body(&mut self, ui: &mut egui::Ui, c: &ArtistCtx, viewport: Rect, tab_id: egui::Id, tab: &mut ScTab) {
        {
            let w = ui.available_width();
            self.artist_states(ui, c);
            let Some(p) = c.page.clone() else {
                self.liked_section(ui, c);
                return;
            };
            // Sekmeler: içeriği olanlar.
            let tabs: Vec<(ScTab, String)> = [
                (ScTab::All, t!("sayfalar.tumu").to_string()),
                (ScTab::Popular, t!("sanatci.populer").to_string()),
                (ScTab::Tracks, match p.track_count {
                    Some(n) if n > 0 => t!("sanatci.parcalar_n", n = grouped(n)),
                    _ => t!("sanatci.parcalar").into(),
                }),
                (ScTab::Albums, t!("sayfalar.albumler").into()),
                (ScTab::Playlists, t!("sayfalar.playlistler").into()),
                (ScTab::Reposts, t!("sanatci.repostlar").into()),
                (ScTab::About, t!("sanatci.hakkinda").into()),
            ]
            .into_iter()
            .filter(|(t, _)| match t {
                ScTab::Popular => !p.top.is_empty(),
                ScTab::Albums => !p.albums.is_empty(),
                ScTab::Playlists => !p.singles.is_empty(),
                _ => true,
            })
            .collect();
            if !tabs.iter().any(|(t, _)| *t == *tab) {
                *tab = ScTab::All;
            }
            ui.add_space(ds::S2);
            let row = kit::space(ui, vec2(w, 36.0));
            let mut x = row.left();
            for (t, label) in &tabs {
                let (r, clicked) = button::chip(ui, pos2(x, row.top()), ("sc-sekme", c.key.as_str(), *t as u8), label, *tab == *t);
                if clicked {
                    *tab = *t;
                    ui.data_mut(|d| d.insert_temp(tab_id, *tab));
                    if let Some(id) = sc_tab_list(&c.key, *tab) {
                        self.ensure_list(&id);
                    }
                }
                x = r.right() + ds::S2;
            }
            ui.add_space(ds::S2);
            match *tab {
                ScTab::All => self.sc_overview(ui, c, &p, tab_id),
                ScTab::Popular => {
                    let tl = TrackList { album: false, source_dot: false, ..TrackList::new(format!("sc-populer-{}", c.key), PlayAs::Tracks(c.play.clone())) };
                    let rows: Vec<usize> = (0..p.top.len()).collect();
                    ui.add_space(ds::S3);
                    self.track_rows(ui, &tl, &p.top, &rows, Some(viewport));
                }
                ScTab::Tracks | ScTab::Reposts => {
                    let id = sc_tab_list(&c.key, *tab).expect("liste sekmesi");
                    // Bir kez istenir (eskiden her karede: boş ya da hatalı liste sürekli yeniden
                    // indiriliyor, hata kutusu titriyordu). Yeniden deneme düğmesi ayrıca ister.
                    if self.requested_pages.insert(format!("sc-sekme:{id:?}")) {
                        self.ensure_list(&id);
                    }
                    let (tracks, loading, error) = self.tracks_of(&id);
                    ui.add_space(ds::S3);
                    if tracks.is_empty() {
                        if loading {
                            states::skeleton_rows(ui, 6);
                        } else if let Some(e) = error {
                            if kit::states::error(ui, "sc-liste-hata", &t!("sanatci.liste_alinamadi", hata = e), true) {
                                self.engine.send(Cmd::LoadList(id.clone()));
                            }
                        } else if *tab == ScTab::Reposts {
                            states::empty(ui, "repost-yok", Icon::Repeat, t!("sanatci.repost_yok"), t!("sanatci.repost_yok_ipucu"), None);
                        } else {
                            states::empty(ui, "parca-yok", Icon::Note, t!("liste.parca_yok"), "", None);
                        }
                    } else {
                        let tl = TrackList { album: false, source_dot: false, ..TrackList::new(format!("sc-liste-{}-{:?}", c.key, *tab), PlayAs::List(id.clone())) };
                        let rows: Vec<usize> = (0..tracks.len()).collect();
                        self.track_rows(ui, &tl, &tracks, &rows, Some(viewport));
                    }
                }
                ScTab::Albums | ScTab::Playlists => {
                    let list = if *tab == ScTab::Albums { &p.albums } else { &p.singles };
                    ui.add_space(ds::S3);
                    let cards = album_cards(list);
                    if let Some((i, o)) = self.card_grid(ui, &format!("sc-izgara-{:?}", *tab), &cards, 160.0)
                        && (o.open || o.play)
                    {
                        self.open_release(&list[i], o.play);
                    }
                    if (*tab == ScTab::Albums && p.albums.len() >= 24) || (*tab == ScTab::Playlists && p.singles.len() >= 24) {
                        let r = kit::space(ui, vec2(w, 40.0));
                        if button::link(ui, r.left_center(), Align2::LEFT_CENTER, "sc-tum-yayin", t!("sanatci.tum_albumler"), ds::title_bold(), ds::text2(), 300.0).1 {
                            self.go(Route::Discography(c.key.clone()));
                        }
                    }
                }
                ScTab::About => self.artist_about(ui, c, &p, w),
            }
            ui.add_space(ds::S8 + ds::bottom_inset(ui.ctx()));
        }
    }

    /// "Tümü" sekmesi: popüler ve son yüklenenlerden beşer, albümler, playlist'ler, benzerler.
    fn sc_overview(&mut self, ui: &mut egui::Ui, c: &ArtistCtx, p: &ArtistPage, tab_id: egui::Id) {
        let w = ui.available_width();
        let mut jump = None;
        for (tab, title, list) in [(ScTab::Popular, t!("sanatci.populer"), &p.top), (ScTab::Tracks, t!("sanatci.son_yuklenenler"), &p.latest)] {
            if list.is_empty() {
                continue;
            }
            let more = (list.len() > 5).then_some(t!("sayfalar.tumunu_goster"));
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
        for (title, list) in [(t!("sayfalar.albumler"), &p.albums), (t!("sayfalar.playlistler"), &p.singles)] {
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
            kit::section(ui, "sc-benzer", t!("sanatci.benzer"), None);
            self.artist_cards(ui, "sc-benzer", &p.related, true);
        }
        if !p.bio.is_empty() {
            self.artist_about(ui, c, p, w);
        }
    }

    // ---------------------------------------------------------------- ortak parçalar

    /// Sahne: Spotify'da sağda bant görseli (sola doğru sayfa rengine söner), SoundCloud'da
    /// kapak bandı; solda yuvarlak portre, ad, rozet, sayılar; çal, karıştır, takip et /
    /// SoundCloud'da aç, radyo ve diğer seçenekler.
    fn artist_hero(&mut self, ui: &mut egui::Ui, c: &ArtistCtx) {
        let out = self.hero(ui, artist_hero_spec(c));
        self.apply_artist_hero(ui.ctx(), c, &out);
    }

    /// Sahne eylemleri ve "⋯" menüsü (iki tema).
    pub(crate) fn apply_artist_hero(&mut self, ctx: &egui::Context, c: &ArtistCtx, out: &super::HeroOut) {
        let p = c.page.as_ref();
        let source = if c.key.starts_with("sc-user:") { Source::SoundCloud } else { Source::Spotify };
        if out.play {
            if c.this_ctx { self.engine.send(Cmd::TogglePlay) } else { self.play_tracks(c.playable().to_vec(), 0, c.play.clone()) }
        }
        if out.shuffle && !c.playable().is_empty() {
            self.engine.send(Cmd::SetShuffle(true));
            let start = rand::random_range(0..c.playable().len());
            self.play_tracks(c.playable().to_vec(), start, c.play.clone());
        }
        if out.radio
            && let Some(seed) = c.playable().first()
        {
            self.engine.send(Cmd::StartRadio(seed.clone()));
        }
        if out.pill
            && let Some(p) = p
        {
            match (source, p.following, &p.url) {
                (Source::Spotify, Some(f), _) => self.engine.send(Cmd::FollowArtist(c.key.clone(), !f)),
                (Source::SoundCloud, _, Some(url)) => ctx.open_url(egui::OpenUrl::new_tab(url)),
                _ => {}
            }
        }
        if let Some(r) = &out.route {
            self.go(r.clone());
        }
        crate::ui::kit::menu::animated(egui::Popup::menu(&out.menu), &out.menu, |ui| {
            if menu::item(ui, Icon::Disc, t!("sanatci.butun_yayinlar")).clicked() {
                self.go(Route::Discography(c.key.clone()));
                ui.close();
            }
            if !c.playable().is_empty() && menu::item(ui, Icon::List, t!("sanatci.populerleri_kuyruga")).clicked() {
                for t in c.playable().iter().take(10) {
                    self.engine.send(Cmd::Enqueue(t.clone()));
                }
                ui.close();
            }
            if let Some(url) = p.and_then(|p| p.url.as_ref()) {
                if menu::item(ui, Icon::Link, t!("sayfalar.baglanti_kopyala")).clicked() {
                    ui.ctx().copy_text(url.clone());
                    self.engine.notify(ToastKind::Success, t!("sayfalar.baglanti_kopyalandi"));
                    ui.close();
                }
                if menu::item(ui, Icon::External, if source == Source::Spotify { t!("sanatci.spotify_da_ac") } else { t!("sayfalar.soundcloud_da_ac") }).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                    ui.close();
                }
            }
        });
    }

    /// Yükleniyor / hata / bulunamadı durumları.
    pub(crate) fn artist_states(&mut self, ui: &mut egui::Ui, c: &ArtistCtx) {
        if c.page.is_some() {
            return;
        }
        if c.loading {
            states::skeleton_rows(ui, 5);
        } else if let Some(e) = &c.failed {
            if !c.key.starts_with("ad:") && kit::states::error(ui, "sanatci-hata", &t!("sanatci.sayfa_alinamadi", hata = e), true) {
                self.retry_page(&c.key);
            }
        } else if c.key.starts_with("ad:") && c.liked.is_empty() {
            states::empty(ui, "sanatci-yok", Icon::User, t!("sanatci.bulunamadi"), t!("sanatci.bulunamadi_ipucu"), None);
        }
    }

    /// Kütüphanedeki parçaları (iki servis; konuk olduğu parçalar dahil).
    pub(crate) fn liked_section(&mut self, ui: &mut egui::Ui, c: &ArtistCtx) {
        if c.liked.is_empty() {
            return;
        }
        let all_id = ui.make_persistent_id(("begeni-tum", c.key.as_str()));
        let all = ui.data(|d| d.get_temp::<bool>(all_id).unwrap_or(false));
        let label = (c.liked.len() > 5).then_some(if all { t!("sayfalar.daha_az_goster") } else { t!("sayfalar.tumunu_goster") });
        if kit::section(ui, "begenilen", &if c.liked.len() == 1 { t!("sanatci.begendigin_bir").to_string() } else { t!("sanatci.begendigin_n", n = c.liked.len()) }, label) {
            ui.data_mut(|d| d.insert_temp(all_id, !all));
        }
        let n = if all { c.liked.len() } else { c.liked.len().min(5) };
        let tl = TrackList::new(format!("begeni-{}", c.key), PlayAs::Tracks(c.play.clone()));
        let rows: Vec<usize> = (0..n).collect();
        self.track_rows(ui, &tl, &c.liked, &rows, None);
    }

    pub(crate) fn artist_playlists(&mut self, ui: &mut egui::Ui, p: &ArtistPage) {
        if p.playlists.is_empty() {
            return;
        }
        kit::section(ui, "sanatci-liste", &t!("sanatci.ilgili_playlistler", ad = p.name), None);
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
    pub(crate) fn artist_about(&mut self, ui: &mut egui::Ui, c: &ArtistCtx, p: &ArtistPage, w: f32) {
        if p.bio.trim().is_empty() && p.followers.is_none() && p.links.is_empty() {
            return;
        }
        kit::section(ui, "hakkinda", t!("sanatci.hakkinda"), None);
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
                icons::paint_at(ui.painter(), pos2(x + 11.0, *y + 16.0), 20.0, ic, ds::text2());
                x += 30.0;
            }
            let bw = kit::text(ui, pos2(x, *y), Align2::LEFT_TOP, &big, bold(26.0), ds::text(), tw);
            kit::text(ui, pos2(x + bw + 10.0, *y + 30.0), Align2::LEFT_BOTTOM, small, ds::body(), ds::text2(), tw - bw - 10.0);
            *y += 40.0;
        };
        if let Some(m) = p.monthly {
            stat(ui, grouped(m), t!("sanatci.aylik"), &mut y, None);
        }
        if let Some(f) = p.followers {
            stat(ui, grouped(f), t!("sanatci.takipci"), &mut y, None);
        }
        if let Some(r) = p.world_rank {
            stat(ui, format!("#{r}"), t!("sanatci.dunya_sirasi"), &mut y, Some(Icon::Trophy));
        }
        if p.verified {
            icons::paint_at(ui.painter(), pos2(tx + 10.0, y + 11.0), 20.0, Icon::Verified, VERIFIED);
            kit::text(ui, pos2(tx + 28.0, y + 11.0), Align2::LEFT_CENTER, &t!("sanatci.dogrulanmis", servis = p.source.label()), ds::body(), ds::text(), tw - 28.0);
            y += 32.0;
        }
        // Biyografi: kapalıyken 5 satır, "Devamını oku" ile tamamı.
        let bio = p.bio.trim();
        if !bio.is_empty() {
            y += ds::S2;
            let open_id = ui.make_persistent_id(("bio-acik", c.key.as_str()));
            let open = ui.data(|d| d.get_temp::<bool>(open_id).unwrap_or(false));
            let full = kit::galley_wrapped(ui, bio, ds::body(), ds::text2(), tw, usize::MAX);
            let rows = if open { usize::MAX } else { 5 };
            let h = kit::text_wrapped(ui, pos2(tx, y), bio, ds::body(), ds::text2(), tw, rows);
            y += h + ds::S2;
            if full.rows.len() > 5 {
                let label = if open { t!("sanatci.daha_az") } else { t!("sanatci.devamini_oku") };
                let (_, clicked) = button::link(ui, pos2(tx, y), Align2::LEFT_TOP, ("bio-daha", c.key.as_str()), label, ds::title_bold(), ds::text(), 200.0);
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
                let est = kit::galley(ui, name, ds::title_bold(), ds::text(), 260.0).size().x + 54.0;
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
            self.image(ui, c.portrait.as_deref(), ir, ds::r_m(), ds::well());
            bottom = bottom.max(ir.bottom() + pad);
        }
        // Şehirler
        if cities {
            let cx = x0 + card_w - pad - right_w;
            let mut cy = top + pad;
            kit::text(ui, pos2(cx, cy), Align2::LEFT_TOP, t!("sanatci.sehirler"), ds::title_bold(), ds::text(), right_w);
            cy += 34.0;
            let max = p.top_cities.iter().map(|c| c.2).max().unwrap_or(1).max(1) as f32;
            for (i, (city, country, n)) in p.top_cities.iter().enumerate() {
                kit::text(ui, pos2(cx, cy), Align2::LEFT_TOP, &format!("{}. {city}{}", i + 1, if country.is_empty() { String::new() } else { format!(", {country}") }), ds::body(), ds::text(), right_w - 90.0);
                kit::text(ui, pos2(cx + right_w, cy), Align2::RIGHT_TOP, &compact(*n), ds::small(), ds::text2(), 90.0);
                let bar = Rect::from_min_size(pos2(cx, cy + 24.0), vec2(right_w, 4.0));
                ui.painter().rect_filled(bar, 2.0, ds::track());
                ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(right_w * (*n as f32 / max), 4.0)), 2.0, ds::green());
                cy += 42.0;
            }
            bottom = bottom.max(cy + pad - 10.0);
        }
        let card = Rect::from_min_max(pos2(x0, top), pos2(x0 + card_w, bottom));
        ui.painter().set(bg, egui::Shape::rect_filled(card, ds::r_l(), ds::surface()));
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
            Source::Local => {}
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
            if !name.is_empty() && button::link(ui, r.left_center(), Align2::LEFT_CENTER, ("disko-ad", key), &name, ds::h1(), ds::text(), w * 0.6).1 {
                self.go(Route::Artist(key.to_string()));
            }
            let sub = match disc.items.len() {
                0 => String::new(),
                1 => t!("sanatci.yayin_bir").to_string(),
                n => t!("sanatci.yayin_n", n = n),
            };
            kit::text(ui, r.right_center(), Align2::RIGHT_CENTER, &sub, ds::body(), ds::text2(), 200.0);
            ui.add_space(ds::S2);
            let row = kit::space(ui, vec2(w, 36.0));
            let labels = disco_labels(sc, totals);
            let mut x = row.left();
            for (i, label) in labels.iter().enumerate() {
                let (cr, clicked) = button::chip(ui, pos2(x, row.top()), ("disko-suz", key, i), label, filter == i as u8);
                if clicked {
                    filter = i as u8;
                    ui.data_mut(|d| d.insert_temp(filter_id, filter));
                }
                x = cr.right() + ds::S2;
            }
            let (_, resp) = button::pill(ui, row.right_center(), Align2::RIGHT_CENTER, ("disko-sira", key), if oldest { t!("sanatci.en_eski") } else { t!("sanatci.en_yeni") }, Some(if oldest { Icon::SortUp } else { Icon::SortDown }));
            if resp.on_hover_text(t!("sanatci.sirala_ipucu")).clicked() {
                oldest = !oldest;
                ui.data_mut(|d| d.insert_temp(order_id, oldest));
            }
            ui.add_space(ds::S4);
            if disc.items.is_empty() {
                if let Some(e) = &disc.error {
                    if kit::states::error(ui, "disko-hata", &t!("sanatci.yayinlar_alinamadi", hata = e), true) {
                        self.engine.send(Cmd::LoadDiscography(key.to_string()));
                    }
                } else {
                    let rr = kit::space(ui, vec2(w, 240.0));
                    for i in 0..((w / 196.0) as usize).max(1) {
                        states::skeleton(ui, Rect::from_min_size(rr.min + vec2(i as f32 * 196.0, 0.0), Vec2::splat(180.0)), ds::r_m());
                    }
                }
                return;
            }
            let owned = disco_items(&disc.items, sc, filter, oldest);
            if owned.is_empty() {
                states::empty(ui, "disko-bos", Icon::Disc, t!("sanatci.tur_yok"), t!("sanatci.tur_yok_ipucu"), None);
                return;
            }
            let cards = album_cards(&owned);
            if let Some((i, o)) = self.card_grid(ui, &format!("disko-izgara-{filter}-{oldest}"), &cards, 160.0)
                && (o.open || o.play)
            {
                self.open_release(&owned[i], o.play);
            }
        });
    }
}

/// Diskografi süzgeç adları (SoundCloud: tümü / albümler / listeler; Spotify: + single, derleme).
pub(crate) fn disco_labels(sc: bool, totals: [u32; 3]) -> Vec<String> {
    if sc {
        vec![t!("sayfalar.tumu").into(), t!("sayfalar.albumler").into(), t!("sayfalar.playlistler").into()]
    } else {
        vec![t!("sayfalar.tumu").into(), count_label(t!("sayfalar.albumler"), totals[0], 0), count_label(t!("sanatci.single_ep"), totals[1], 0), count_label(t!("sanatci.derlemeler"), totals[2], 0)]
    }
}

/// Süzülmüş ve sıralanmış yayınlar (servis en yeniyi önce verir; SoundCloud'da karışık).
pub(crate) fn disco_items(items: &[AlbumCard], sc: bool, filter: u8, oldest: bool) -> Vec<AlbumCard> {
    let mut v: Vec<AlbumCard> = items
        .iter()
        .filter(|a| match (sc, filter) {
            (_, 0) => true,
            (true, 1) => a.kind == "Albüm",
            (true, _) => a.kind == "Playlist",
            (false, 1) => a.kind == "Albüm",
            (false, 2) => matches!(a.kind, "Single" | "EP"),
            (false, _) => a.kind == "Derleme",
        })
        .cloned()
        .collect();
    v.sort_by_key(|a| std::cmp::Reverse(a.year.unwrap_or(0)));
    if oldest {
        v.reverse();
    }
    v
}

/// "Albümler 33" (toplam biliniyorsa), yoksa yalnız ad.
fn count_label(label: &str, total: u32, have: usize) -> String {
    let n = (total as usize).max(have);
    if n > 0 { format!("{label} {n}") } else { label.to_string() }
}

/// Kartın alt yazısı: "2026 · Albüm".
fn release_sub(a: &AlbumCard) -> String {
    match a.year {
        Some(y) if y > 0 => format!("{y} · {}", kind_label(a.kind)),
        _ => kind_label(a.kind).to_string(),
    }
}

/// Yayın türünün görünen adı. Türler servis katmanından veri olarak gelir ("Albüm", "Derleme",
/// "Single", "EP", "Playlist") ve süzgeçlerde karşılaştırılır; yalnız gösterirken çevrilir.
pub(crate) fn kind_label(kind: &str) -> &str {
    match kind {
        "Albüm" => t!("sayfalar.album"),
        "Derleme" => t!("sanatci.derleme"),
        "Playlist" => t!("sayfalar.playlist"),
        k => k,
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
    cards.iter().map(|a| Card::new(&a.name, if a.artist.is_empty() { release_sub(a) } else { a.artist.clone() }, a.image.clone()).art(Art::Square).artists(if a.artist.is_empty() { Vec::new() } else { a.artists.clone() }, "")).collect()
}

pub(crate) fn album_cards(cards: &[AlbumCard]) -> Vec<Card> {
    cards.iter().map(|a| Card::new(&a.name, release_sub(a), a.image.clone()).art(Art::Square)).collect()
}

/// Sanatçı sahnesi: portre, bant, rozet, sayılar, çal / karıştır / takip / radyo.
pub(crate) fn artist_hero_spec(c: &ArtistCtx) -> Hero<'_> {
    let p = c.page.as_ref();
    let source = if c.key.starts_with("sc-user:") { Source::SoundCloud } else { Source::Spotify };
    let mut chips = Vec::new();
    if let Some(p) = p {
        if let Some(m) = p.monthly {
            chips.push((Icon::Headphones, t!("sanatci.aylik_n", n = compact(m))));
        }
        if let Some(f) = p.followers {
            chips.push((Icon::Users, super::n_followers(f)));
        }
        if let Some(r) = p.world_rank {
            chips.push((Icon::Trophy, t!("sanatci.dunyada", n = r)));
        }
        if !p.location.is_empty() {
            chips.push((Icon::MapPin, p.location.clone()));
        }
        if let Some(n) = p.track_count.filter(|n| *n > 0) {
            chips.push((Icon::Note, if n == 1 { t!("sayfalar.parca_bir").to_string() } else { t!("sayfalar.parca", n = grouped(n)) }));
        }
    }
    if !c.liked.is_empty() {
        chips.push((Icon::Heart, t!("sanatci.kutuphanende", n = c.liked.len())));
    }
    let pill = match (p, source) {
        (Some(p), Source::Spotify) => p.following.map(|f| if f { (t!("sayfalar.takip_ediliyor"), Icon::UserCheck, t!("sayfalar.takibi_birak")) } else { (t!("sayfalar.takip_et"), Icon::UserPlus, t!("sanatci.takip_ipucu")) }),
        (Some(p), Source::SoundCloud) => p.url.as_ref().map(|_| (t!("sayfalar.soundcloud_da_ac"), Icon::External, t!("sanatci.sc_ipucu"))),
        _ => None,
    };
    Hero {
        source: Some(source),
        banner: p.and_then(|p| p.banner.as_deref()),
        color: p.and_then(|p| p.color).map(|[r, g, b]| Color32::from_rgb(r, g, b)),
        verified: p.is_some_and(|p| p.verified),
        chips,
        playing: c.playing,
        playable: !c.playable().is_empty(),
        pill,
        radio: !c.playable().is_empty(),
        ..Hero::new(&c.key, t!("sayfalar.sanatci"), &c.name, Cover::Round(c.portrait.as_deref()))
    }
}
