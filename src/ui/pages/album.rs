//! Albüm sayfası: servisteki albümün tamamı (yoksa kütüphanendeki parçaları), sanatçıya
//! bağlantı, çıkış tarihi ve plak şirketi, sanatçının diğer yayınları.

use eframe::egui::{self, Align2, Rect, Vec2, pos2, vec2};

use super::{Cover, Header, artist::album_cards, scroll};
use crate::{
    engine::{Cmd, ToastKind},
    icons::Icon,
    model::{AlbumCard, Context, PlayContext},
    ui::{
        App, Route,
        data::fmt_long,
        ds,
        kit::{
            self,
            button::IconButton,
            menu, states,
            track::{PlayAs, TrackList},
        },
    },
};

impl App {
    pub(crate) fn album_page(&mut self, ui: &mut egui::Ui, key: &str) {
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
        if page.is_none() && lib.is_none() {
            if loading || failed.is_none() {
                scroll(ui, ("album-y", key), |ui| {
                    let w = ui.available_width();
                    let r = kit::space(ui, vec2(w, 244.0));
                    states::skeleton(ui, Rect::from_min_size(r.min + Vec2::splat(ds::S6), Vec2::splat(196.0)), ds::R_S);
                    states::skeleton(ui, Rect::from_min_size(r.min + vec2(244.0, 90.0), vec2((w - 300.0).min(420.0), 40.0)), ds::R_S);
                    states::skeleton_rows(ui, 6);
                });
            } else if let Some(e) = failed
                && kit::states::error(ui, "album-hata", &format!("Albüm alınamadı: {e}"), true)
            {
                self.requested_pages.remove(key);
                self.retry_page(key);
            }
            return;
        }
        let ctx = PlayContext::new(Context::Album(key.to_string()), name.clone());
        let this_ctx = self.is_context(&ctx.ctx) || page.as_ref().is_some_and(|p| self.is_context(&Context::Album(p.id.clone())));
        let playing = this_ctx && self.now().playing;
        if self.autoplay.as_deref().is_some_and(|k| k == key || page.as_ref().is_some_and(|p| p.id == k)) && !tracks.is_empty() {
            self.autoplay = None;
            self.play_tracks(tracks.clone(), 0, ctx.clone());
        }
        let total: u64 = tracks.iter().map(|t| t.duration_ms).sum();
        let mut meta = Vec::new();
        if let Some(y) = page.as_ref().and_then(|p| p.year).filter(|y| *y > 0) {
            meta.push(y.to_string());
        }
        meta.push(format!("{} şarkı{}", tracks.len(), if total > 0 { format!(", {}", fmt_long(total)) } else { String::new() }));

        // Sanatçılar ayrı bağlantı; ilk sanatçının portresi (sayfası yüklüyse) önde.
        let links: Vec<(String, Route)> = match page.as_ref().map(|p| p.artists.clone()).filter(|a| !a.is_empty()) {
            Some(a) => a.into_iter().map(|(n, k)| (n, Route::Artist(k))).collect(),
            None if !artist.is_empty() => vec![(artist.clone(), Route::Artist(artist_key.clone()))],
            None => Vec::new(),
        };
        let avatar = self.engine.state.lock().unwrap().artist_pages.get(&artist_key).and_then(|a| a.image.clone());
        let saved = {
            let st = self.engine.state.lock().unwrap();
            match (&page, &st.saved_albums) {
                (Some(p), Some(list)) if p.id.starts_with("spotify:album:") => Some(list.iter().any(|a| a.id == p.id)),
                _ => None,
            }
        };
        scroll(ui, ("album", key), |ui| {
            let header = Header { kind, title: &name, desc: "", cover: Cover::Image(image.as_deref()), links, avatar, meta: meta.join("  •  ") };
            if let Some(r) = self.detail_header(ui, header) {
                self.go(r);
            }
            let (play, shuffle, mut rest) = self.action_bar(ui, key, playing, !tracks.is_empty());
            // Kütüphaneye kaydet (Spotify albümü).
            if let (Some(s), Some(p)) = (saved, &page) {
                let hr = Rect::from_center_size(pos2(rest.left() + 18.0, rest.center().y), Vec2::splat(40.0));
                if kit::button::heart(ui, hr, ("album-kaydet", key), s).on_hover_text(if s { "Kütüphaneden çıkar" } else { "Kütüphaneye kaydet" }).clicked() {
                    self.engine.send(Cmd::SaveAlbum { key: key.to_string(), uri: p.id.clone(), save: !s });
                }
                rest.min.x += 48.0;
            }
            if play {
                if this_ctx { self.engine.send(Cmd::TogglePlay) } else { self.play_tracks(tracks.clone(), 0, ctx.clone()) }
            }
            if shuffle && !tracks.is_empty() {
                if !self.now().shuffle {
                    self.engine.send(Cmd::ToggleShuffle);
                }
                let start = rand::random_range(0..tracks.len());
                self.play_tracks(tracks.clone(), start, ctx.clone());
            }
            let m = Rect::from_center_size(pos2(rest.left() + 18.0, rest.center().y), Vec2::splat(40.0));
            let resp = IconButton::new(Icon::Dots, "Diğer seçenekler").id(("album-menu", key)).glyph(26.0).show(ui, m);
            let album_url = page.as_ref().and_then(|p| p.id.strip_prefix("spotify:album:").map(|id| format!("https://open.spotify.com/album/{id}")));
            egui::Popup::menu(&resp).show(|ui| {
                if !tracks.is_empty() && menu::item(ui, Icon::List, "Tümünü kuyruğa ekle").clicked() {
                    for t in &tracks {
                        self.engine.send(Cmd::Enqueue(t.clone()));
                    }
                    ui.close();
                }
                if !tracks.is_empty() && menu::item(ui, Icon::Plus, "Playlist'e ekle…").clicked() {
                    self.dialog = Some(kit::dialog::Dialog::new_playlist(name.clone(), tracks.clone()));
                    ui.close();
                }
                if !artist_key.is_empty() && menu::item(ui, Icon::User, "Sanatçıya git").clicked() {
                    self.go(Route::Artist(artist_key.clone()));
                    ui.close();
                }
                if let Some(url) = &album_url
                    && menu::item(ui, Icon::Link, "Bağlantıyı kopyala").clicked()
                {
                    ui.ctx().copy_text(url.clone());
                    self.engine.notify(ToastKind::Success, "Bağlantı panoya kopyalandı");
                    ui.close();
                }
            });
            if page.is_none() {
                let w = ui.available_width();
                let r = kit::space(ui, vec2(w, 28.0));
                let note = if loading { "Albümün tamamı yükleniyor; şimdilik kütüphanendeki parçalar." } else { "Kütüphanendeki parçalar gösteriliyor." };
                kit::text(ui, r.left_center() + vec2(ds::S4, 0.0), Align2::LEFT_CENTER, note, ds::small(), ds::TEXT2, w);
            }
            let tl = TrackList { cover: false, album: false, source_dot: false, ..TrackList::new(format!("album-{key}"), PlayAs::Tracks(ctx.clone())) };
            self.track_header(ui, &tl, false);
            let rows: Vec<usize> = (0..tracks.len()).collect();
            self.track_rows(ui, &tl, &tracks, &rows, None);
            if let Some(p) = &page {
                ui.add_space(ds::S4);
                let w = ui.available_width();
                if !p.date.is_empty() {
                    let r = kit::space(ui, vec2(w, 22.0));
                    kit::text(ui, r.left_center() + vec2(ds::S4, 0.0), Align2::LEFT_CENTER, &p.date, ds::small(), ds::TEXT2, w);
                }
                let lines: Vec<String> = if p.copyright.is_empty() && !p.label.is_empty() { vec![format!("℗ {}", p.label)] } else { p.copyright.clone() };
                for line in lines {
                    let r = kit::space(ui, vec2(w, 20.0));
                    kit::text(ui, r.left_center() + vec2(ds::S4, 0.0), Align2::LEFT_CENTER, &line, ds::tiny(), ds::TEXT2, w);
                }
            }
            // Sanatçının diğer yayınları (sanatçı sayfası önbellekteyse; değilse bir kez iste).
            let more: Vec<AlbumCard> = {
                let st = self.engine.state.lock().unwrap();
                st.artist_pages
                    .get(&artist_key)
                    .map(|a| a.albums.iter().chain(a.singles.iter()).filter(|c| page.as_ref().is_none_or(|p| p.id != c.id)).take(12).cloned().collect())
                    .unwrap_or_default()
            };
            if !more.is_empty() {
                let first = artist.split(", ").next().unwrap_or(&artist).to_string();
                if kit::section(ui, "diger", &format!("{first} diskografisi"), Some("Sanatçı sayfası")) {
                    self.go(Route::Artist(artist_key.clone()));
                }
                let cards = album_cards(&more);
                if let Some((i, o)) = self.card_row(ui, "album-diger", &cards, 160.0)
                    && (o.open || o.play)
                {
                    let a = more[i].clone();
                    if o.play {
                        self.autoplay = Some(a.id.clone());
                    }
                    self.open_album_card(&a);
                }
            } else if !artist_key.is_empty() && !artist_key.starts_with("ad:") && self.requested_pages.insert(artist_key.clone()) {
                self.engine.send(Cmd::LoadArtist(artist_key.clone()));
            }
        });
    }
}
