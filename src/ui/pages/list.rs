//! Liste sayfası: beğeniler (iki servis birleşik, kaynak çipleriyle), playlist'ler (Spotify,
//! SoundCloud, Soundify), son çalınanlar, en çok dinlenenler, radyo ve SoundCloud listeleri.
//! Başlık bloğu, eylem çubuğu, süzgeç, kolonlardan sıralama ve sanal kaydırmalı parça tablosu.

use eframe::egui::{self, Align2, pos2, vec2};

use super::{Cover, Header};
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
                pl.as_ref().and_then(|p| self.owner_name(p.source, &p.owner)),
            ),
            ListId::Recent => ("Geçmiş", "Soundify'da son dinlediğin parçalar".into(), None),
            ListId::Top => ("İstatistik", "En az 30 saniye dinlediğin parçalar, en çok çalınan önce".into(), None),
            ListId::Radio => ("Radyo", "Benzer parçalardan oluşan istasyon".into(), None),
            ListId::Chart(..) => ("SoundCloud listesi", "SoundCloud'un tür listesi, şu anki sırasıyla".into(), None),
            ListId::Search => ("Arama", String::new(), None),
            ListId::ArtistTracks(_) => ("SoundCloud sanatçısı", "Bütün yüklemeleri, en yeni önce".into(), None),
            ListId::ArtistReposts(_) => ("SoundCloud sanatçısı", "Repostladığı parçalar".into(), None),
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
            spotify_edit: pl.as_ref().is_some_and(|p| p.editable && p.source == Source::Spotify),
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
            let header = Header {
                kind,
                title: &title,
                desc: &desc,
                cover,
                links: Vec::new(),
                avatar: None,
                meta: match &owner {
                    Some(o) => format!("{o}  •  {meta}"),
                    None => meta.clone(),
                },
            };
            if let Some(r) = self.detail_header(ui, header) {
                self.go(r);
            }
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
                if sortable_list(id) {
                    self.sort_menu(ui, rest.right_center() - vec2(ds::S2 + 220.0 + ds::S3, 0.0));
                }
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
                    if let ListId::Local(pid) = id {
                        states::empty(ui, "liste-bos", icon, t, "Aşağıdan arayıp ekleyebilir ya da bir parçaya sağ tıklayıp “Playlist'e ekle”yi seçebilirsin.", None);
                        self.playlist_finder(ui, *pid, &tracks);
                    } else if states::empty(ui, "liste-bos", icon, t, hint, action) {
                        self.search_focus = true;
                        self.go(crate::ui::Route::Search);
                    }
                }
                return;
            }
            let sortable = sortable_list(id);
            self.track_header(ui, &tl, sortable);
            if rows.is_empty() {
                let w = ui.available_width();
                let r = kit::space(ui, vec2(w, 60.0));
                kit::text(ui, r.left_center() + vec2(ds::S4, 0.0), Align2::LEFT_CENTER, &format!("“{}” ile eşleşen parça yok", self.filter), ds::body(), ds::TEXT2, w);
                return;
            }
            self.track_rows(ui, &tl, &tracks, &rows, Some(viewport));
            if let ListId::Local(pid) = id {
                self.playlist_finder(ui, *pid, &tracks);
            }
            ui.add_space(ds::S8);
        });
    }

    /// Soundify playlist'inin altında: iki serviste ara, tek tıkla ekle (Spotify'ın "listen için
    /// bir şeyler bulalım" bölümü gibi). Yazmayı bırakınca aranır; listede olanlar işaretli.
    fn playlist_finder(&mut self, ui: &mut egui::Ui, pid: i64, have: &[Track]) {
        kit::section(ui, "parca-bul", "Bu listeye parça bul", None);
        let w = ui.available_width();
        let row = kit::space(ui, vec2(w.min(520.0), 42.0));
        ui.painter().rect_filled(row, ds::R_S, ds::ITEM);
        crate::icons::paint_at(ui.painter(), pos2(row.left() + 20.0, row.center().y), 17.0, Icon::Search, ds::TEXT2);
        let edit = egui::TextEdit::singleline(&mut self.find)
            .frame(egui::Frame::NONE)
            .font(ds::body())
            .align(Align2::LEFT_CENTER)
            .hint_text(egui::RichText::new("Parça ya da sanatçı ara").color(ds::TEXT3));
        let r = ui.put(egui::Rect::from_min_max(pos2(row.left() + 40.0, row.top()), pos2(row.right() - 10.0, row.bottom())), edit);
        kit::label(&r, egui::Role::TextInput, "Bu listeye parça bul");
        let now = ui.input(|i| i.time);
        if r.changed() {
            self.find_edit_at = Some(now);
        }
        if let Some(at) = self.find_edit_at {
            if now - at >= 0.35 {
                self.find_edit_at = None;
                let q = self.find.trim().to_string();
                if !q.is_empty() && q != self.find_sent {
                    self.find_sent = q.clone();
                    self.engine.send(crate::engine::Cmd::Search(q));
                }
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(0.36 - (now - at)));
            }
        }
        let q = self.find.trim().to_string();
        if q.is_empty() {
            return;
        }
        ui.add_space(ds::S3);
        let (results, loading, _) = self.tracks_of(&ListId::Search);
        let fresh = self.engine.state.lock().unwrap().search.query == q;
        if !fresh || (loading && results.is_empty()) {
            states::skeleton_rows(ui, 3);
            return;
        }
        if results.is_empty() {
            let r = kit::space(ui, vec2(w, 40.0));
            kit::text(ui, r.left_center(), Align2::LEFT_CENTER, &format!("“{q}” için sonuç yok"), ds::body(), ds::TEXT2, w);
            return;
        }
        let inside: std::collections::HashSet<(Source, &str)> = have.iter().map(|t| (t.source, t.id.as_str())).collect();
        for (n, t) in results.iter().filter(|t| t.is_loaded()).take(10).enumerate() {
            let (rect, resp) = kit::alloc(ui, vec2(w, ds::ROW_H));
            if resp.hovered() {
                ui.painter().rect_filled(rect, 6.0, ds::ITEM);
            }
            let cy = rect.center().y;
            let c = egui::Rect::from_min_size(pos2(rect.left() + 12.0, cy - 20.0), egui::Vec2::splat(40.0));
            self.image(ui, t.artwork.as_deref(), c, 4.0, ds::BOX);
            let tx = c.right() + 12.0;
            let tw = rect.right() - tx - 140.0;
            kit::text(ui, pos2(tx, cy - 1.0), Align2::LEFT_BOTTOM, &t.title, ds::title(), ds::TEXT, tw);
            ui.painter().circle_filled(pos2(tx + 3.5, cy + 10.0), 3.0, ds::source(t.source));
            kit::text(ui, pos2(tx + 12.0, cy + 2.0), Align2::LEFT_TOP, &t.artist, ds::small(), ds::TEXT2, tw - 12.0);
            let added = inside.contains(&(t.source, t.id.as_str()));
            if added {
                crate::icons::paint_at(ui.painter(), pos2(rect.right() - 40.0, cy), 20.0, Icon::CheckCircle, ds::GREEN);
            } else {
                let (_, b) = button::pill(ui, pos2(rect.right() - 12.0, cy), Align2::RIGHT_CENTER, ("parca-ekle", n), "Ekle", Some(Icon::Plus));
                if b.clicked() {
                    self.engine.send(crate::engine::Cmd::AddToLocal(pid, vec![t.clone()]));
                }
            }
            kit::label(&resp, egui::Role::Button, &format!("{} — {}", t.title, t.artist));
            if resp.double_clicked() {
                self.play_tracks(vec![t.clone()], 0, crate::model::PlayContext::new(Context::Tracks, t.title.clone()));
            }
        }
    }

    /// Playlist sahibinin görünen adı. Spotify'da kimlik (çoğu zaman rastgele harfler) yerine
    /// profil adı; bilinmiyorsa bir kez istenir, gelene dek boş.
    pub(crate) fn owner_name(&mut self, source: Source, owner: &str) -> Option<String> {
        if owner.is_empty() {
            return None;
        }
        if source != Source::Spotify {
            return Some(owner.to_string());
        }
        if owner == "spotify" {
            return Some("Spotify".into());
        }
        if let Some(n) = self.engine.state.lock().unwrap().user_names.get(owner) {
            return Some(n.clone());
        }
        if self.requested_pages.insert(format!("kullanici:{owner}")) {
            self.engine.send(crate::engine::Cmd::ResolveUser(owner.to_string()));
        }
        None
    }

    /// Sıralama menüsü ("Sırala: Özel sıra ▾"): sağ kenarı `right_center`'a yaslı.
    fn sort_menu(&mut self, ui: &mut egui::Ui, right_center: egui::Pos2) {
        const OPTIONS: [(Option<SortCol>, &str); 6] = [
            (None, "Özel sıra"),
            (Some(SortCol::Title), "Başlık"),
            (Some(SortCol::Artist), "Sanatçı"),
            (Some(SortCol::Album), "Albüm"),
            (Some(SortCol::Added), "Eklenme tarihi"),
            (Some(SortCol::Duration), "Süre"),
        ];
        let cur = OPTIONS.iter().find(|(c, _)| *c == self.sort.map(|s| s.0)).map_or("Özel sıra", |o| o.1);
        let asc = self.sort.is_none_or(|s| s.1);
        let icon = if self.sort.is_none() { Icon::List } else if asc { Icon::SortUp } else { Icon::SortDown };
        let (_, resp) = button::pill(ui, right_center, Align2::RIGHT_CENTER, "siralama", cur, Some(icon));
        egui::Popup::menu(&resp).align(egui::RectAlign::BOTTOM_END).show(|ui| {
            for (col, label) in OPTIONS {
                let on = self.sort.map(|s| s.0) == col;
                if kit::menu::item(ui, if on { Icon::Check } else { Icon::Rows }, label).clicked() {
                    // Aynı kolon ikinci kez seçilince yön değişir.
                    self.sort = match (col, self.sort) {
                        (None, _) => None,
                        (Some(c), Some((p, a))) if p == c => Some((c, !a)),
                        (Some(c), _) => Some((c, !matches!(c, SortCol::Added | SortCol::Duration))),
                    };
                    ui.close();
                }
            }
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
                    SortCol::Artist => x.artist.to_lowercase().cmp(&y.artist.to_lowercase()),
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

/// Kullanıcının sıralayabileceği listeler (geçmiş ve radyo kendi sırasıyla anlamlı).
fn sortable_list(id: &ListId) -> bool {
    !matches!(id, ListId::Recent | ListId::Radio | ListId::Top)
}
