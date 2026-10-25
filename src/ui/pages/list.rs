//! Liste sayfası: beğeniler (iki servis birleşik, kaynak çipleriyle), playlist'ler (Spotify,
//! SoundCloud, Soundify), son çalınanlar, en çok dinlenenler, radyo ve SoundCloud listeleri.
//! Başlık bloğu, eylem çubuğu, süzgeç, kolonlardan sıralama ve sanal kaydırmalı parça tablosu.

use eframe::egui::{self, Align2, pos2, vec2};

use super::{Cover, Meta};
use crate::{
    icons::Icon,
    model::{Context, ListId, Source, Track},
    ui::{
        App,
        data::fmt_long,
        ds,
        kit::{
            self, button, states,
            track::{PlayAs, SortCol, TrackList},
        },
    },
};

impl App {
    pub(crate) fn list_page(&mut self, ui: &mut egui::Ui, id: &ListId) {
        // Beğenilenler: kaynak çipi seçiliyse o servisin listesi.
        let shown = match (id, self.liked_source) {
            (ListId::LikedAll, Some(s)) => ListId::Liked(s),
            _ => id.clone(),
        };
        let (tracks, loading, error) = self.tracks_of(&shown);
        let pl = match id {
            ListId::Playlist(_, pid) => self.engine.state.lock().unwrap().playlist_info(pid),
            _ => None,
        };
        let local = match id {
            ListId::Local(pid) => self.locals().into_iter().find(|p| p.id == *pid),
            _ => None,
        };
        if let Some(p) = &pl
            && p.image.is_none()
            && p.source == Source::Spotify
        {
            self.request_art(&p.id);
        }
        let title = self.list_name(id);
        let total: u64 = tracks.iter().map(|t| t.duration_ms).sum();
        let mut meta = format!("{} parça", tracks.len());
        if total > 0 {
            meta.push_str(&format!(", {}", fmt_long(total)));
        }
        let (kind, desc, owner) = match id {
            ListId::LikedAll | ListId::Liked(_) => ("Playlist", "Spotify ve SoundCloud'da beğendiklerin bir arada".to_string(), None),
            ListId::Local(_) => ("Soundify playlist'i", local.as_ref().map(|p| p.description.clone()).unwrap_or_default(), Some("Soundify".to_string())),
            ListId::Playlist(s, _) => (
                if s == &Source::Spotify { "Spotify playlist'i" } else { "SoundCloud playlist'i" },
                pl.as_ref().map(|p| p.description.clone()).unwrap_or_default(),
                pl.as_ref().map(|p| if p.owner == "spotify" { "Spotify".to_string() } else { p.owner.clone() }).filter(|o| !o.is_empty()),
            ),
            ListId::Recent => ("Geçmiş", "Soundify'da son dinlediğin parçalar".into(), None),
            ListId::Top => ("İstatistik", "En az 30 saniye dinlediğin parçalar, en çok çalınan önce".into(), None),
            ListId::Radio => ("Radyo", "Benzer parçalardan oluşan istasyon".into(), None),
            ListId::Chart(..) => ("SoundCloud listesi", "SoundCloud'un tür listesi, şu anki sırasıyla".into(), None),
            ListId::Search => ("Arama", String::new(), None),
        };
        let cover_url = pl.as_ref().and_then(|p| p.image.clone());
        let covers = local.as_ref().map(|p| p.covers.clone()).unwrap_or_default();
        let playing_ctx = self.is_context(&Context::List(shown.clone())) || self.is_context(&Context::List(id.clone()));
        let playing = playing_ctx && self.now().playing;

        // Süz + sırala: gösterilecek satırlar.
        let rows = self.visible_rows(&tracks);
        let tl = TrackList {
            added: matches!(id, ListId::LikedAll | ListId::Liked(_) | ListId::Local(_) | ListId::Playlist(..)),
            local: match id {
                ListId::Local(pid) => Some(*pid),
                _ => None,
            },
            source_dot: !matches!(id, ListId::Playlist(..) | ListId::Liked(_) | ListId::Chart(..)),
            ..TrackList::new(format!("liste-{id:?}"), PlayAs::List(shown.clone()))
        };

        egui::ScrollArea::vertical().id_salt(("liste", format!("{id:?}"))).auto_shrink(false).show_viewport(ui, |ui, viewport| {
            let cover = match id {
                ListId::LikedAll | ListId::Liked(_) => Cover::Liked,
                ListId::Local(_) => Cover::Mosaic(&covers, Icon::Playlist),
                ListId::Recent => Cover::Icon(Icon::History),
                ListId::Top => Cover::Icon(Icon::Stats),
                ListId::Radio => Cover::Icon(Icon::Radio),
                ListId::Chart(..) => Cover::Icon(Icon::Fire),
                _ => Cover::Image(cover_url.as_deref()),
            };
            self.detail_header(ui, kind, &title, &desc, cover, Meta { link: None, text: match &owner {
                Some(o) => format!("{o}  •  {meta}"),
                None => meta.clone(),
            } });
            let (play, shuffle, rest) = self.action_bar(ui, &format!("{id:?}"), playing, !tracks.is_empty() || loading);
            if play {
                self.play_list(&shown);
            }
            if shuffle {
                self.play_list_shuffled(&shown);
            }
            if !matches!(id, ListId::Search) {
                self.list_menu_button(ui, egui::Rect::from_center_size(pos2(rest.left() + 18.0, rest.center().y), egui::Vec2::splat(40.0)), id);
            }
            // Beğenilenler: hangi servis.
            if matches!(id, ListId::LikedAll) {
                let mut x = rest.left() + 56.0;
                for (val, label) in [(None, "Tümü"), (Some(Source::Spotify), "Spotify"), (Some(Source::SoundCloud), "SoundCloud")] {
                    let (r, clicked) = button::chip(ui, pos2(x, rest.center().y - 16.0), ("begeni-cip", label), label, self.liked_source == val);
                    if clicked {
                        self.liked_source = val;
                        self.sort = None;
                    }
                    x = r.right() + ds::S2;
                }
            }
            if rest.width() > 520.0 && !tracks.is_empty() {
                self.filter_box(ui, rest.right_center() - vec2(ds::S2, 0.0));
            }

            if let Some(e) = &error
                && tracks.is_empty()
                && kit::states::error(ui, "liste-hata", &format!("Liste yüklenemedi: {e}"), true)
            {
                self.engine.send(crate::engine::Cmd::LoadList(shown.clone()));
            }
            if tracks.is_empty() {
                if loading {
                    states::skeleton_rows(ui, 8);
                } else if error.is_none() {
                    let (icon, t, hint, action) = match id {
                        ListId::Local(_) => (Icon::Playlist, "Bu playlist boş", "Bir parçaya sağ tıklayıp “Playlist'e ekle”yi seç; Spotify ve SoundCloud parçaları yan yana durabilir.", Some("Parça ara")),
                        ListId::LikedAll | ListId::Liked(_) => (Icon::Heart, "Henüz beğeni yok", "Bir parçadaki kalbe dokununca burada ve servisinde beğenilmiş olur.", Some("Parça ara")),
                        ListId::Recent => (Icon::History, "Henüz bir şey dinlemedin", "Çaldığın parçalar burada birikir.", None),
                        _ => (Icon::Note, "Bu listede parça yok", "", None),
                    };
                    if states::empty(ui, "liste-bos", icon, t, hint, action) {
                        self.search_focus = true;
                        self.go(crate::ui::Route::Search);
                    }
                }
                return;
            }
            let sortable = !matches!(id, ListId::Recent | ListId::Radio | ListId::Top);
            self.track_header(ui, &tl, sortable);
            if rows.is_empty() {
                let w = ui.available_width();
                let r = kit::space(ui, vec2(w, 60.0));
                kit::text(ui, r.left_center() + vec2(ds::S4, 0.0), Align2::LEFT_CENTER, &format!("“{}” ile eşleşen parça yok", self.filter), ds::body(), ds::TEXT2, w);
                return;
            }
            self.track_rows(ui, &tl, &tracks, &rows, Some(viewport));
            ui.add_space(ds::S8);
        });
    }

    /// Süzgeç ve sıralamaya göre gösterilecek satırlar (`tracks` içine indeksler).
    pub(crate) fn visible_rows(&self, tracks: &[Track]) -> Vec<usize> {
        let f = self.filter.trim().to_lowercase();
        let mut rows: Vec<usize> = (0..tracks.len())
            .filter(|&i| {
                f.is_empty() || {
                    let t = &tracks[i];
                    t.title.to_lowercase().contains(&f) || t.artist.to_lowercase().contains(&f) || t.album.to_lowercase().contains(&f)
                }
            })
            .collect();
        if let Some((col, asc)) = self.sort {
            rows.sort_by(|&a, &b| {
                let (x, y) = (&tracks[a], &tracks[b]);
                let o = match col {
                    SortCol::Title => x.title.to_lowercase().cmp(&y.title.to_lowercase()),
                    SortCol::Album => x.album.to_lowercase().cmp(&y.album.to_lowercase()),
                    SortCol::Added => x.added_at.cmp(&y.added_at),
                    SortCol::Duration => x.duration_ms.cmp(&y.duration_ms),
                };
                if asc { o } else { o.reverse() }
            });
        }
        rows
    }
}
