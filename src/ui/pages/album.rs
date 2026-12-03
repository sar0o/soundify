//! Albüm sayfası: servisteki albümün tamamı (yoksa kütüphanendeki parçaları), sanatçıya
//! bağlantı, çıkış tarihi ve plak şirketi, sanatçının diğer yayınları.

use eframe::egui::{self, Align2, Rect, Vec2, vec2};

use super::{Cover, Hero, artist::album_cards, scroll};
use crate::{
    engine::{Cmd, ToastKind},
    icons::Icon,
    model::{AlbumCard, Context, PlayContext, Source},
    ui::{
        App, Route,
        data::fmt_long,
        ds,
        kit::{
            self, menu, states,
            track::{PlayAs, TrackList},
        },
    },
};

/// Albüm sayfasının verisi (iki tema da çizer; bkz. `ListView`).
pub(crate) struct AlbumView {
    pub key: String,
    pub page: Option<crate::model::AlbumPage>,
    pub loading: bool,
    pub failed: Option<String>,
    pub name: String,
    pub artist: String,
    pub artist_key: String,
    pub image: Option<String>,
    pub tracks: Vec<crate::model::Track>,
    pub kind: &'static str,
    pub ctx: PlayContext,
    pub this_ctx: bool,
    pub playing: bool,
    pub chips: Vec<(Icon, String)>,
    pub links: Vec<(String, Route)>,
    pub avatar: Option<String>,
    pub saved: Option<bool>,
    pub source: Option<Source>,
    /// Sanatçının diğer yayınları (sanatçı sayfası önbellekteyse).
    pub more: Vec<AlbumCard>,
    pub rows: Vec<usize>,
    pub tl: TrackList,
}

impl AlbumView {
    /// Ne servisteki sayfa ne kütüphanedeki parçalar var (yükleniyor ya da hata).
    pub(crate) fn missing(&self) -> bool {
        self.page.is_none() && self.tracks.is_empty() && self.name.is_empty()
    }

    pub(crate) fn hero(&self) -> Hero<'_> {
        Hero {
            source: self.source,
            links: self.links.clone(),
            avatar: self.avatar.clone(),
            chips: self.chips.clone(),
            playing: self.playing,
            playable: !self.tracks.is_empty(),
            saved: self.saved,
            radio: !self.tracks.is_empty(),
            ..Hero::new(&self.key, super::artist::kind_label(self.kind), &self.name, Cover::Image(self.image.as_deref()))
        }
    }

    /// Çıkış tarihi ve telif satırları.
    pub(crate) fn credits(&self) -> Vec<String> {
        let Some(p) = &self.page else { return Vec::new() };
        let mut out = Vec::new();
        if !p.date.is_empty() {
            out.push(p.date.clone());
        }
        if p.copyright.is_empty() && !p.label.is_empty() {
            out.push(format!("℗ {}", p.label));
        } else {
            out.extend(p.copyright.iter().cloned());
        }
        out
    }
}

impl App {
    /// Albüm sayfasının verisi: sayfayı ister, kendiliğinden çalmayı uygular, sanatçının diğer
    /// yayınları yoksa sanatçı sayfasını bir kez ister.
    pub(crate) fn album_view(&mut self, key: &str) -> AlbumView {
        self.request_album(key);
        let (page, loading, failed) = {
            let st = self.engine.state.lock().unwrap();
            (st.album_pages.get(key).cloned(), st.pages_loading.contains(key), st.pages_failed.get(key).cloned())
        };
        let lib = self.albums().iter().find(|a| a.key == key).cloned();
        let (name, artist, artist_key, image, tracks, kind) = match (&page, &lib) {
            (Some(p), _) => (p.name.clone(), p.artist.clone(), p.artist_key.clone(), p.image.clone(), p.tracks.clone(), p.kind),
            (None, Some(a)) => (a.name.clone(), a.artist.clone(), a.iter().next().map(|t| t.artist_key()).unwrap_or_default(), a.cover.clone(), a.tracks(), "Albüm"),
            (None, None) => (String::new(), String::new(), String::new(), None, Vec::new(), "Albüm"),
        };
        let ctx = PlayContext::new(Context::Album(key.to_string()), name.clone());
        let this_ctx = self.is_context(&ctx.ctx) || page.as_ref().is_some_and(|p| self.is_context(&Context::Album(p.id.clone())));
        let playing = this_ctx && self.now().playing;
        if self.autoplay.as_deref().is_some_and(|k| k == key || page.as_ref().is_some_and(|p| p.id == k)) && !tracks.is_empty() {
            self.autoplay = None;
            self.play_tracks(tracks.clone(), 0, ctx.clone());
        }
        let total: u64 = tracks.iter().map(|t| t.duration_ms).sum();
        let mut chips = Vec::new();
        if let Some(y) = page.as_ref().and_then(|p| p.year).filter(|y| *y > 0) {
            chips.push((Icon::Calendar, y.to_string()));
        }
        chips.push((Icon::Note, if tracks.len() == 1 { t!("album.sarki_bir").to_string() } else { t!("album.sarki", n = tracks.len()) }));
        if total > 0 {
            chips.push((Icon::Clock, fmt_long(total)));
        }
        // Sanatçılar ayrı bağlantı; ilk sanatçının portresi (sayfası yüklüyse) önde.
        let links: Vec<(String, Route)> = match page.as_ref().map(|p| p.artists.clone()).filter(|a| !a.is_empty()) {
            Some(a) => a.into_iter().map(|(n, k)| (n, Route::Artist(k))).collect(),
            None if !artist.is_empty() => vec![(artist.clone(), Route::Artist(artist_key.clone()))],
            None => Vec::new(),
        };
        let (avatar, saved, more) = {
            let st = self.engine.state.lock().unwrap();
            let saved = match (&page, &st.saved_albums) {
                (Some(p), Some(list)) if p.id.starts_with("spotify:album:") => Some(list.iter().any(|a| a.id == p.id)),
                _ => None,
            };
            let ap = st.artist_pages.get(&artist_key);
            let more: Vec<AlbumCard> = ap.map(|a| a.albums.iter().chain(a.singles.iter()).filter(|c| page.as_ref().is_none_or(|p| p.id != c.id)).take(12).cloned().collect()).unwrap_or_default();
            (ap.and_then(|a| a.image.clone()), saved, more)
        };
        if more.is_empty() && !artist_key.is_empty() && !artist_key.starts_with("ad:") && (page.is_some() || lib.is_some()) && self.requested_pages.insert(artist_key.clone()) {
            self.engine.send(Cmd::LoadArtist(artist_key.clone()));
        }
        let source = page.as_ref().map(|p| if p.id.starts_with("spotify:") { Source::Spotify } else { Source::SoundCloud });
        // Albümde de sürükleyerek özel sıra (yalnız bu uygulamada; kv `ozel_sira:album:<k>`).
        let skey = format!("album:{key}");
        let unsorted = self.filter.trim().is_empty();
        let tl = TrackList { cover: false, album: false, source_dot: false, custom: unsorted.then(|| skey.clone()), ..TrackList::new(format!("album-{key}"), PlayAs::Tracks(ctx.clone())) };
        let rows: Vec<usize> = self.visible_rows_in(&tracks, Some(&skey));
        AlbumView { key: key.to_string(), page, loading, failed, name, artist, artist_key, image, tracks, kind, ctx, this_ctx, playing, chips, links, avatar, saved, source, more, rows, tl }
    }

    /// Sahne eylemleri (iki tema).
    pub(crate) fn apply_album_hero(&mut self, v: &AlbumView, out: &super::HeroOut) {
        if let Some(r) = &out.route {
            self.go(r.clone());
        }
        if let (true, Some(s), Some(p)) = (out.save, v.saved, &v.page) {
            self.engine.send(Cmd::SaveAlbum { key: v.key.clone(), uri: p.id.clone(), save: !s });
        }
        if out.radio
            && let Some(t) = v.tracks.first()
        {
            self.engine.send(Cmd::StartRadio(t.clone()));
        }
        if std::mem::take(&mut self.filter_play) {
            self.play_shown(v.ctx.clone(), &v.tracks, &v.rows, false, false);
        }
        // Albümde arama ya da sıralama varsa ekrandaki parçalar çalar.
        let shown = (out.play || out.shuffle) && self.play_shown(v.ctx.clone(), &v.tracks, &v.rows, v.playing, out.shuffle);
        if out.play && !shown {
            if v.this_ctx { self.engine.send(Cmd::TogglePlay) } else { self.play_tracks(v.tracks.clone(), 0, v.ctx.clone()) }
        }
        if out.shuffle && !shown && !v.tracks.is_empty() {
            self.engine.send(Cmd::SetShuffle(true));
            let start = rand::random_range(0..v.tracks.len());
            self.play_tracks(v.tracks.clone(), start, v.ctx.clone());
        }
        crate::ui::kit::menu::animated(egui::Popup::menu(&out.menu), &out.menu, |ui| self.album_menu_body(ui, v));
    }

    /// "⋯": kuyruğa ekle, listeye ekle, sanatçıya git, bağlantıyı kopyala.
    pub(crate) fn album_menu_body(&mut self, ui: &mut egui::Ui, v: &AlbumView) {
        let album_url = v.page.as_ref().and_then(|p| p.id.strip_prefix("spotify:album:").map(|id| format!("https://open.spotify.com/album/{id}")));
        if !v.tracks.is_empty() && menu::item(ui, Icon::List, t!("album.kuyruga_ekle")).clicked() {
            for t in &v.tracks {
                self.engine.send(Cmd::Enqueue(t.clone()));
            }
            ui.close();
        }
        if !v.tracks.is_empty() && menu::item(ui, Icon::ListPlus, t!("album.playliste_ekle")).clicked() {
            self.dialog = Some(kit::dialog::Dialog::new_playlist(v.name.clone(), v.tracks.clone()));
            ui.close();
        }
        if !v.artist_key.is_empty() && menu::item(ui, Icon::User, t!("album.sanatciya_git")).clicked() {
            self.go(Route::Artist(v.artist_key.clone()));
            ui.close();
        }
        if let Some(url) = &album_url
            && menu::item(ui, Icon::Link, t!("sayfalar.baglanti_kopyala")).clicked()
        {
            ui.ctx().copy_text(url.clone());
            self.engine.notify(ToastKind::Success, t!("sayfalar.baglanti_kopyalandi"));
            ui.close();
        }
    }

    /// Sayfa yok: iskelet ya da hata (yeniden dene).
    pub(crate) fn album_missing(&mut self, ui: &mut egui::Ui, v: &AlbumView) {
        if v.loading || v.failed.is_none() {
            let w = ui.available_width();
            let r = kit::space(ui, vec2(w, 244.0));
            states::skeleton(ui, Rect::from_min_size(r.min + Vec2::splat(ds::S6), Vec2::splat(196.0)), ds::r_s());
            states::skeleton(ui, Rect::from_min_size(r.min + vec2(244.0, 90.0), vec2((w - 300.0).min(420.0), 40.0)), ds::r_s());
            states::skeleton_rows(ui, 6);
        } else if let Some(e) = &v.failed
            && kit::states::error(ui, "album-hata", &t!("album.alinamadi", hata = e), true)
        {
            self.requested_pages.remove(&v.key);
            self.retry_page(&v.key.clone());
        }
    }

    /// "Sanatçının diğerleri" şeridine tıklandı.
    pub(crate) fn open_more(&mut self, v: &AlbumView, i: usize, play: bool) {
        let a = v.more[i].clone();
        if play {
            self.autoplay = Some(a.id.clone());
        }
        self.open_album_card(&a);
    }

    pub(crate) fn album_page(&mut self, ui: &mut egui::Ui, key: &str) {
        let v = self.album_view(key);
        if v.missing() {
            scroll(ui, ("album-y", key), |ui| self.album_missing(ui, &v));
            return;
        }
        scroll(ui, ("album", key), |ui| {
            let out = self.hero(ui, v.hero());
            self.apply_album_hero(&v, &out);
            if v.page.is_none() {
                let w = ui.available_width();
                let r = kit::space(ui, vec2(w, 28.0));
                let note = if v.loading { t!("album.yukleniyor_not") } else { t!("album.kutuphane_not") };
                kit::text(ui, r.left_center() + vec2(ds::S4, 0.0), Align2::LEFT_CENTER, note, ds::small(), ds::text2(), w);
            }
            // Uzun albümde (derleme, deluxe) albüm içinde arama.
            if v.tracks.len() > 8 {
                let w = ui.available_width();
                let r = kit::space(ui, vec2(w, 40.0));
                self.filter_box(ui, r.right_center(), (w * 0.4).clamp(160.0, 240.0));
            }
            self.track_header(ui, &v.tl, false);
            if v.rows.is_empty() && !v.tracks.is_empty() {
                let w = ui.available_width();
                let r = kit::space(ui, vec2(w, 40.0));
                kit::text(ui, r.left_center() + vec2(ds::S4, 0.0), Align2::LEFT_CENTER, &t!("liste.eslesme_yok", q = self.filter.trim()), ds::body(), ds::text2(), w);
            }
            self.track_rows(ui, &v.tl, &v.tracks, &v.rows, None);
            let credits = v.credits();
            if !credits.is_empty() {
                ui.add_space(ds::S4);
                let w = ui.available_width();
                for (i, line) in credits.iter().enumerate() {
                    let r = kit::space(ui, vec2(w, if i == 0 { 22.0 } else { 20.0 }));
                    kit::text(ui, r.left_center() + vec2(ds::S4, 0.0), Align2::LEFT_CENTER, line, if i == 0 && v.page.as_ref().is_some_and(|p| !p.date.is_empty()) { ds::small() } else { ds::tiny() }, ds::text2(), w);
                }
            }
            if !v.more.is_empty() {
                let first = v.artist.split(", ").next().unwrap_or(&v.artist).to_string();
                if kit::section(ui, "diger", &t!("album.diskografi", ad = first), Some(t!("album.sanatci_sayfasi"))) {
                    self.go(Route::Artist(v.artist_key.clone()));
                }
                let cards = album_cards(&v.more);
                if let Some((i, o)) = self.card_row(ui, "album-diger", &cards, 160.0)
                    && (o.open || o.play)
                {
                    self.open_more(&v, i, o.play);
                }
            }
        });
    }
}
