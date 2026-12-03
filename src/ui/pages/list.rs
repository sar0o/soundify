//! Liste sayfası: beğeniler (iki servis birleşik, kaynak çipleriyle), playlist'ler (Spotify,
//! SoundCloud, Soundify), son çalınanlar, en çok dinlenenler, radyo ve SoundCloud listeleri.
//! Başlık bloğu, eylem çubuğu, süzgeç, kolonlardan sıralama ve sanal kaydırmalı parça tablosu.

use eframe::egui::{self, Align2, pos2, vec2};

use super::{Cover, Hero};
use crate::{
    icons::Icon,
    model::{Context, ListId, Source, Track},
    ui::{
        App,
        data::fmt_long,
        ds,
        kit::{
            self, button, states,
            track::{PlayAs, TrackList},
        },
    },
};

/// Liste sayfasının kapağı (sahibi `ListView`; çizerken `Cover`'a döner).
pub(crate) enum ListCover {
    Liked,
    Mosaic(Vec<String>, Icon),
    Icon(Icon),
    Image(Option<String>),
}

impl ListCover {
    pub(crate) fn cover(&self) -> Cover<'_> {
        match self {
            ListCover::Liked => Cover::Liked,
            ListCover::Mosaic(c, i) => Cover::Mosaic(c, *i),
            ListCover::Icon(i) => Cover::Icon(*i),
            ListCover::Image(u) => Cover::Image(u.as_deref()),
        }
    }
}

/// Liste sayfasının verisi: iki tema (varsayılan ve Chill) aynı paketi çizer. Veri isteği,
/// süzme, sıralama ve satır ayarları burada; çizim yok.
pub(crate) struct ListView {
    /// Gösterilen liste (Beğenilenler'de kaynak çipi seçiliyse o servisinki).
    pub shown: ListId,
    pub tracks: std::sync::Arc<Vec<Track>>,
    pub loading: bool,
    pub error: Option<String>,
    pub title: String,
    pub kind: &'static str,
    pub desc: String,
    pub owner: Option<String>,
    pub source: Option<Source>,
    pub cover: ListCover,
    /// Toplam süre (ms).
    pub total: u64,
    pub podcast: bool,
    pub playing: bool,
    pub following_show: bool,
    /// Bu listeye parça eklenebilir (öneriler).
    pub editable: bool,
    pub sortable: bool,
    pub rows: Vec<usize>,
    pub sort_cx: super::sort::SortCtx,
    pub tl: TrackList,
}

impl ListView {
    /// Bilgi hapları: (sahip,) parça/bölüm sayısı, toplam süre.
    pub(crate) fn chips(&self) -> Vec<(Icon, String)> {
        let mut chips = vec![(if self.podcast { Icon::Microphone } else { Icon::Note }, if self.podcast { super::n_episodes(self.tracks.len()) } else { super::n_tracks(self.tracks.len()) })];
        if self.total > 0 {
            chips.push((Icon::Clock, fmt_long(self.total)));
        }
        if let Some(o) = &self.owner {
            chips.insert(0, (Icon::User, o.clone()));
        }
        chips
    }

    /// Başlık sahnesi (iki tema da bu alanlarla çizer).
    pub(crate) fn hero<'a>(&'a self, app: &App, id: &ListId, salt: &'a str) -> Hero<'a> {
        Hero {
            source: self.source,
            desc: &self.desc,
            chips: self.chips(),
            playing: self.playing,
            playable: !self.tracks.is_empty() || self.loading,
            tools: !self.tracks.is_empty() && !matches!(id, ListId::Search),
            cover_edit: App::cover_key(id).is_some(),
            pinned: App::cover_key(id).map(|k| app.pinned.contains(&k)),
            pill: match id {
                ListId::Show(_) if self.following_show => Some((t!("sayfalar.takip_ediliyor"), Icon::UserCheck, t!("sayfalar.takibi_birak"))),
                ListId::Show(_) => Some((t!("sayfalar.takip_et"), Icon::UserPlus, t!("liste.podcast_ekle"))),
                ListId::LocalFiles if !crate::ui::ds::TOUCH => Some((t!("yerel.klasor_ekle"), Icon::Folder, t!("yerel.surukle_ipucu"))),
                _ => None,
            },
            photo: self.photo(),
            ..Hero::new(salt, self.kind, &self.title, self.cover.cover())
        }
    }

    /// Afiş fotoğrafı: listenin kendi tek kapağı; kapak yoksa, mozaikse (Spotify'ın 2×2
    /// kapağı, yerel listeler) ya da Beğenilenler'se ilk parçanın kapağı.
    pub(crate) fn photo(&self) -> Option<&str> {
        let first = || self.tracks.iter().find_map(|t| t.artwork.as_deref());
        match self.cover.cover() {
            super::Cover::Image(Some(u)) if !u.contains("mosaic.scdn.co") => Some(u),
            _ => first(),
        }
    }
}

impl App {
    /// Liste sayfasının verisi (bkz. `ListView`).
    pub(crate) fn list_view(&mut self, id: &ListId) -> ListView {
        // Beğenilenler: kaynak çipi seçiliyse o servisin listesi.
        let shown = match (id, self.liked_source) {
            (ListId::LikedAll, Some(s)) => ListId::Liked(s),
            _ => id.clone(),
        };
        let (tracks, loading, error) = self.tracks_of(&shown);
        let pl = match id {
            ListId::Playlist(_, pid) => self.engine.state.lock().unwrap().playlist_info(pid).map(|mut p| {
                if let Some(c) = self.custom_covers.get(pid) {
                    p.image = Some(c.clone());
                }
                p
            }),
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
        let (show, following_show) = match id {
            ListId::Show(uri) => {
                let st = self.engine.state.lock().unwrap();
                (st.show_pages.get(uri).map(|p| p.show.clone()), matches!(&st.podcasts, Some(Ok(l)) if l.iter().any(|s| &s.uri == uri)))
            }
            _ => (None, false),
        };
        let title = self.list_name(id);
        let total: u64 = tracks.iter().map(|t| t.duration_ms).sum();
        let (kind, desc, owner) = match id {
            ListId::LikedAll | ListId::Liked(_) => (t!("sayfalar.playlist"), t!("liste.begeniler_alt").to_string(), None),
            ListId::Local(_) => (t!("sayfalar.soundify_playlisti"), local.as_ref().map(|p| p.description.clone()).unwrap_or_default(), Some("Soundify".to_string())),
            ListId::Playlist(s, _) => (
                if s == &Source::Spotify { t!("liste.spotify_playlisti") } else { t!("liste.soundcloud_playlisti") },
                pl.as_ref().map(|p| p.description.clone()).unwrap_or_default(),
                pl.as_ref().and_then(|p| self.owner_name(p.source, &p.owner)),
            ),
            ListId::Recent => (t!("liste.gecmis"), t!("liste.gecmis_alt").into(), None),
            ListId::Top => (t!("liste.istatistik"), t!("liste.top_alt").into(), None),
            ListId::Radio => (t!("sayfalar.radyo"), t!("liste.radyo_alt").into(), None),
            ListId::LocalFiles => (t!("yerel.tur"), t!("yerel.alt").into(), None),
            ListId::Station => (
                t!("sayfalar.radyo"),
                self.engine.state.lock().unwrap().station.as_ref().map(|(_, s)| t!("radyo.ve_benzerleri", ad = format!("{} · {}", s.title, s.artist))).unwrap_or_default(),
                Some("Soundify".to_string()),
            ),
            ListId::Chart(..) => (t!("sayfalar.soundcloud_listesi"), t!("liste.chart_alt").into(), None),
            ListId::Search | ListId::Find(_) => (t!("liste.arama"), String::new(), None),
            ListId::Show(_) => (t!("liste.podcast"), show.as_ref().map(|s| s.description.clone()).unwrap_or_default(), show.as_ref().map(|s| s.publisher.clone()).filter(|p| !p.is_empty())),
            ListId::Episodes => (t!("liste.podcast"), t!("liste.bolumler_alt").into(), None),
            ListId::ArtistTracks(_) => (t!("liste.sc_sanatci"), t!("liste.yuklemeler_alt").into(), None),
            ListId::ArtistReposts(_) => (t!("liste.sc_sanatci"), t!("liste.repostlar_alt").into(), None),
            ListId::Mix(i) => (
                t!("liste.karisim"),
                self.engine.state.lock().unwrap().mixes.get(*i).map(|m| t!("liste.karisim_alt", adlar = m.artists.iter().take(3).map(|a| a.name.as_str()).collect::<Vec<_>>().join(", "))).unwrap_or_default(),
                Some("Soundify".to_string()),
            ),
        };
        let cover_url = pl.as_ref().and_then(|p| p.image.clone()).or_else(|| show.as_ref().and_then(|s| s.image.clone()));
        let covers: Vec<String> = match id {
            // Karışım: sanatçı fotoğraflarından mozaik.
            ListId::Mix(i) => self.engine.state.lock().unwrap().mixes.get(*i).map(|m| m.artists.iter().filter_map(|a| a.image.clone()).take(4).collect()).unwrap_or_default(),
            // İstasyon: ilk parçaların farklı kapaklarından mozaik.
            ListId::Station => {
                let mut seen = std::collections::HashSet::new();
                tracks.iter().filter_map(|t| t.artwork.clone()).filter(|a| seen.insert(a.clone())).take(4).collect()
            }
            _ => local.as_ref().map(|p| p.covers.clone()).unwrap_or_default(),
        };
        let cover = match id {
            ListId::LikedAll | ListId::Liked(_) => ListCover::Liked,
            ListId::Local(_) => ListCover::Mosaic(covers, Icon::Playlist),
            ListId::Mix(_) => ListCover::Mosaic(covers, Icon::Sparkle),
            ListId::Station => ListCover::Mosaic(covers, Icon::Radio),
            ListId::Recent => ListCover::Icon(Icon::History),
            ListId::Top => ListCover::Icon(Icon::Stats),
            ListId::Radio => ListCover::Icon(Icon::Radio),
            ListId::LocalFiles => ListCover::Icon(Icon::Folder),
            ListId::Chart(..) => ListCover::Icon(Icon::Fire),
            ListId::Episodes => ListCover::Icon(Icon::Microphone),
            _ => ListCover::Image(cover_url),
        };
        let playing_ctx = self.is_context(&Context::List(shown.clone())) || self.is_context(&Context::List(id.clone()));
        let playing = playing_ctx && self.now().playing;

        // Süz + sırala: gösterilecek satırlar. Sıralama seçimi listeye kayıtlı (bir kez yüklenir);
        // sıralama/süzgeç kapalıyken salt okunur listelerde kayıtlı özel sıra uygulanır.
        let skey = format!("{id:?}");
        if sortable_list(id) {
            self.load_sort(&skey);
        }
        let sp_edit = pl.as_ref().is_some_and(|p| p.editable && p.source == Source::Spotify);
        // Özel yerel sıra: gerçek sırası servise yazılamayan listeler (kendi Spotify listen gerçek
        // taşımayla, Soundify listesi kendi sırasıyla zaten sürükleniyor).
        let custom_ok = matches!(id, ListId::LikedAll | ListId::Liked(_) | ListId::LocalFiles) || (matches!(id, ListId::Playlist(..)) && !sp_edit);
        self.ensure_listen_stats();
        let rows = self.visible_rows_in(&tracks, custom_ok.then_some(skey.as_str()));
        // Sıralama paneli: hangi ölçütler anlamlı, liste nasıl sürüklenir.
        let sort_cx = super::sort::SortCtx {
            added: matches!(id, ListId::LikedAll | ListId::Liked(_) | ListId::Local(_) | ListId::Playlist(..)),
            album: !matches!(id, ListId::Show(_) | ListId::Episodes),
            drag: match id {
                ListId::Local(_) => super::sort::Drag::Soundify,
                _ if sp_edit => super::sort::Drag::Spotify,
                _ if custom_ok => super::sort::Drag::Custom {
                    // Yüklü özel sıra varsa ondan (her karede veritabanına gitmesin; sıra listesi
                    // önbelleğe sığmayacak kadar büyük olabilir).
                    saved: match &self.custom_order {
                        Some((k, rank)) if *k == skey => !rank.is_empty(),
                        _ => self.engine.db.get(&format!("ozel_sira:{skey}")).ok().flatten().is_some(),
                    },
                },
                _ => super::sort::Drag::No,
            },
        };
        let unsorted = self.sort.is_none() && self.filter.trim().is_empty();
        let tl = TrackList {
            added: matches!(id, ListId::LikedAll | ListId::Liked(_) | ListId::Local(_) | ListId::Playlist(..)),
            local: match id {
                ListId::Local(pid) => Some(*pid),
                _ => None,
            },
            source_dot: !matches!(id, ListId::Playlist(..) | ListId::Liked(_) | ListId::Chart(..)),
            spotify_edit: sp_edit,
            spotify_list: (sp_edit && unsorted)
                .then(|| match id {
                    ListId::Playlist(_, pid) => pid.clone(),
                    _ => String::new(),
                })
                .filter(|s| !s.is_empty()),
            custom: (custom_ok && unsorted).then(|| skey.clone()),
            album_head: if matches!(id, ListId::Show(_) | ListId::Episodes) { t!("liste.yayin_tarihi") } else { t!("sayfalar.album") },
            ..TrackList::new(format!("liste-{id:?}"), PlayAs::List(shown.clone()))
        };
        let editable = matches!(id, ListId::Local(_) | ListId::LikedAll) || pl.as_ref().is_some_and(|p| p.editable && p.source == Source::Spotify);
        ListView {
            source: match id {
                ListId::Playlist(s, _) | ListId::Liked(s) => Some(*s),
                ListId::Chart(..) | ListId::ArtistTracks(_) | ListId::ArtistReposts(_) => Some(Source::SoundCloud),
                _ => None,
            },
            podcast: matches!(id, ListId::Show(_) | ListId::Episodes),
            shown,
            tracks,
            loading,
            error,
            title,
            kind,
            desc,
            owner,
            cover,
            total,
            playing,
            following_show,
            editable,
            sortable: sortable_list(id),
            rows,
            sort_cx,
            tl,
        }
    }

    /// Başlık sahnesinden gelen eylemler (iki tema da aynı yoldan uygular).
    pub(crate) fn apply_list_hero(&mut self, id: &ListId, v: &ListView, out: &super::HeroOut) {
        if out.cover_edit {
            self.pick_cover(id);
        }
        if out.pill
            && let ListId::Show(uri) = id
        {
            self.engine.send(crate::engine::Cmd::FollowShow(uri.clone(), !v.following_show));
        }
        if out.pill && matches!(id, ListId::LocalFiles) {
            self.pick_local_folder();
        }
        if let Some(r) = &out.route {
            self.go(r.clone());
        }
        if std::mem::take(&mut self.filter_play) {
            let ctx = crate::model::PlayContext::new(crate::model::Context::List(v.shown.clone()), self.engine.state.lock().unwrap().list_name(&v.shown));
            self.play_shown(ctx, &v.tracks, &v.rows, false, false);
        }
        if out.play || out.shuffle {
            let ctx = crate::model::PlayContext::new(crate::model::Context::List(v.shown.clone()), self.engine.state.lock().unwrap().list_name(&v.shown));
            if !self.play_shown(ctx, &v.tracks, &v.rows, v.playing, out.shuffle) {
                if out.shuffle { self.play_list_shuffled(&v.shown) } else { self.play_list(&v.shown) }
            }
        }
        if out.pin {
            self.toggle_pin(id);
        }
    }

    /// Listeyi sabitle / sabitlemeyi kaldır (kv `sabitli`).
    pub(crate) fn toggle_pin(&mut self, id: &ListId) {
        let Some(key) = Self::cover_key(id) else { return };
        if self.pinned.contains(&key) {
            self.pinned.retain(|k| *k != key);
        } else {
            self.pinned.push(key);
        }
        let _ = self.engine.db.set("sabitli", &serde_json::to_string(&self.pinned).unwrap_or_default());
    }

    /// Beğenilenler'in kaynak seçicisi (Tümü / Spotify / SoundCloud); `at` sol orta.
    pub(crate) fn liked_source_picker(&mut self, ui: &mut egui::Ui, at: egui::Pos2) {
        let items: [(u8, &str, Option<Icon>); 3] = [(0, t!("sayfalar.tumu"), None), (1, "Spotify", Some(Icon::SpotifyLogo)), (2, "SoundCloud", Some(Icon::SoundCloudLogo))];
        let cur = match self.liked_source {
            None => 0,
            Some(Source::Spotify) => 1,
            Some(Source::SoundCloud) => 2,
            Some(Source::Local) => 0,
        };
        if let Some(i) = button::segmented(ui, at, "begeni-kaynak", &items, cur) {
            self.liked_source = match i {
                1 => Some(Source::Spotify),
                2 => Some(Source::SoundCloud),
                _ => None,
            };
            self.sort = None;
        }
    }

    /// Boş liste: tür bazında boş durum (Soundify listesinde parça bulucu, yerel dosyalarda
    /// klasör ekleme). Dönen: çizildi.
    pub(crate) fn list_empty(&mut self, ui: &mut egui::Ui, id: &ListId, v: &ListView) {
        if let Some(e) = &v.error
            && kit::states::error(ui, "liste-hata", &t!("liste.yuklenemedi", hata = e), true)
        {
            self.engine.send(crate::engine::Cmd::LoadList(v.shown.clone()));
        }
        if v.loading {
            states::skeleton_rows(ui, 8);
        } else if v.error.is_none() {
            let (icon, t, hint, action) = match id {
                ListId::Local(_) => (Icon::Playlist, t!("liste.bos_playlist"), t!("liste.bos_playlist_ipucu"), Some(t!("liste.parca_ara"))),
                ListId::LikedAll | ListId::Liked(_) => (Icon::Heart, t!("liste.begeni_yok"), t!("liste.begeni_yok_ipucu"), Some(t!("liste.parca_ara"))),
                ListId::Recent => (Icon::History, t!("sayfalar.gecmis_bos"), t!("sayfalar.gecmis_bos_ipucu"), None),
                _ => (Icon::Note, t!("liste.parca_yok"), "", None),
            };
            if let ListId::Local(pid) = id {
                // Boş durum, arama kutusu ve sonuçlar tek ortalı sütunda.
                states::empty(ui, "liste-bos", icon, t, t!("liste.bos_playlist_ara"), None);
                self.playlist_finder(ui, *pid, &v.tracks, true);
            } else if matches!(id, ListId::LocalFiles) {
                // Klasör yok: kayıpsız dinleme için ayarlara (klasör ekle).
                if states::empty(ui, "yerel-bos", Icon::Folder, t!("yerel.bos"), t!("yerel.bos_ipucu"), Some(t!("yerel.klasor_ekle"))) {
                    self.pick_local_folder();
                }
            } else if states::empty(ui, "liste-bos", icon, t, hint, action) {
                self.search_focus = true;
                self.go(crate::ui::Route::Search);
            }
        }
    }

    /// Tablonun altı: Soundify listesinde parça bulucu, eklenebilir listelerde öneriler.
    pub(crate) fn list_after_rows(&mut self, ui: &mut egui::Ui, id: &ListId, v: &ListView) {
        if let ListId::Local(pid) = id {
            self.playlist_finder(ui, *pid, &v.tracks, false);
        }
        // Eklenebilir listelerde: öneri motorundan bu listeye benzeyen parçalar.
        if v.editable && self.filter.is_empty() {
            self.suggestions(ui, id, &v.tracks);
        }
    }

    pub(crate) fn list_page(&mut self, ui: &mut egui::Ui, id: &ListId) {
        let v = self.list_view(id);
        let ListView { tracks, rows, tl, sort_cx, .. } = &v;
        let (tracks, rows, tl, sort_cx) = (tracks.clone(), rows.clone(), tl, sort_cx);

        super::dev_scroll(egui::ScrollArea::vertical()).id_salt(("liste", format!("{id:?}"))).auto_shrink(false).show_viewport(ui, |ui, viewport| {
            super::note_scroll(ui.ctx(), viewport.top());
            let salt = format!("{id:?}");
            let out = self.hero(ui, v.hero(self, id, &salt));
            self.apply_list_hero(id, &v, &out);
            if !matches!(id, ListId::Search) {
                crate::ui::kit::menu::animated(egui::Popup::menu(&out.menu), &out.menu, |ui| self.list_menu_body(ui, id));
            }
            if let Some(tr) = out.tools {
                // Beğenilenler: hangi servis (solda, kayan vurgulu).
                let mut left = tr.left();
                if matches!(id, ListId::LikedAll) {
                    self.liked_source_picker(ui, pos2(tr.left(), tr.center().y));
                    left += 330.0;
                }
                // Önce listede arama kutusu (140–220), yanına sıralama: yer darsa sıralama yalnız
                // simge olur. (Eskiden önce sıralama yer alıyordu; Beğenilenler'de kaynak seçicisiyle
                // birlikte arama kutusu çoğu pencere boyunda hiç çıkmıyordu.)
                let room = tr.right() - left;
                let sortable = v.sortable;
                let full_sort = if sortable { self.sort_button_width(ui) + ds::S3 } else { 0.0 };
                let icon_sort = if sortable { 40.0 + ds::S3 } else { 0.0 };
                let compact = room - 140.0 < full_sort;
                let sort_w = if compact { icon_sort } else { full_sort };
                let fw = (room - sort_w).min(220.0);
                if fw >= 140.0 {
                    self.filter_box(ui, tr.right_center(), fw);
                }
                if sortable && room >= sort_w {
                    self.sort_button(ui, tr.right_center() - vec2(if fw >= 140.0 { fw + ds::S3 } else { 0.0 }, 0.0), compact, sort_cx);
                }
            } else if ds::phone() && v.sortable && !tracks.is_empty() {
                // Telefonda araç çubuğu yok: sıralama başlığın altında.
                self.sort_bar_phone(ui, sort_cx);
            }
            if tracks.is_empty() {
                self.list_empty(ui, id, &v);
                return;
            }
            self.track_header(ui, tl, v.sortable);
            if rows.is_empty() {
                let w = ui.available_width();
                let r = kit::space(ui, vec2(w, 60.0));
                kit::text(ui, r.left_center() + vec2(ds::S4, 0.0), Align2::LEFT_CENTER, &t!("liste.eslesme_yok", q = self.filter), ds::body(), ds::text2(), w);
                return;
            }
            self.track_rows(ui, tl, &tracks, &rows, Some(viewport));
            self.list_after_rows(ui, id, &v);
            ui.add_space(ds::S8 + ds::bottom_inset(ui.ctx()));
        });
    }

    /// Soundify playlist'inin altında: iki serviste ara, tek tıkla ekle (Spotify'ın "listen için
    /// bir şeyler bulalım" bölümü gibi). Yazmayı bırakınca aranır; listede olanlar işaretli.
    /// `centered`: boş listede, boş durumun altında ortalı sütun (başlıksız).
    fn playlist_finder(&mut self, ui: &mut egui::Ui, pid: i64, have: &[Track], centered: bool) {
        if !centered {
            kit::section(ui, "parca-bul", t!("liste.parca_bul"), None);
        }
        let full = ui.available_width();
        let w = if centered { full.min(600.0) } else { full };
        let off = (full - w) / 2.0;
        let col = |r: egui::Rect| egui::Rect::from_min_size(pos2(r.left() + off, r.top()), vec2(w, r.height()));
        let row = kit::space(ui, vec2(full, 44.0));
        let row = egui::Rect::from_min_size(row.min + vec2(off, 0.0), vec2(w.min(if centered { 600.0 } else { 520.0 }), 44.0));
        ui.painter().rect_filled(row, row.height() / 2.0, ds::item());
        crate::icons::paint_at(ui.painter(), pos2(row.left() + 22.0, row.center().y), 17.0, Icon::Search, ds::text2());
        let edit = egui::TextEdit::singleline(&mut self.find)
            .frame(egui::Frame::NONE)
            .font(ds::body())
            .align(Align2::LEFT_CENTER)
            .hint_text(egui::RichText::new(t!("liste.parca_bul_ipucu")).color(ds::text3()));
        let r = kit::put(ui, "liste-parca-bul", egui::Rect::from_min_max(pos2(row.left() + 44.0, row.top()), pos2(row.right() - 16.0, row.bottom())), edit);
        kit::label(&r, egui::Role::TextInput, t!("liste.parca_bul"));
        if r.has_focus() {
            ui.painter().rect_stroke(row, row.height() / 2.0, egui::Stroke::new(1.0, ds::text3()), egui::StrokeKind::Inside);
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.find.clear();
                r.surrender_focus();
            }
        }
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
                    self.engine.send(crate::engine::Cmd::FindTracks(q));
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
        let (results, loading, _) = self.tracks_of(&ListId::Find(q.clone()));
        let fresh = self.engine.state.lock().unwrap().lists.contains_key(&ListId::Find(q.clone()));
        if !fresh || (loading && results.is_empty()) {
            states::skeleton_rows(ui, 3);
            return;
        }
        if results.is_empty() {
            let r = col(kit::space(ui, vec2(full, 40.0)));
            let (p, a) = if centered { (r.center(), Align2::CENTER_CENTER) } else { (r.left_center(), Align2::LEFT_CENTER) };
            kit::text(ui, p, a, &t!("sayfalar.sonuc_yok", q = q), ds::body(), ds::text2(), w);
            return;
        }
        let inside: std::collections::HashSet<(Source, &str)> = have.iter().map(|t| (t.source, t.id.as_str())).collect();
        for (n, t) in results.iter().filter(|t| t.is_loaded()).take(10).enumerate() {
            let (rect, resp) = kit::alloc(ui, vec2(full, ds::row_h()));
            let rect = col(rect);
            if resp.hovered() {
                ui.painter().rect_filled(rect, 6.0, ds::item());
            }
            let cy = rect.center().y;
            let c = egui::Rect::from_min_size(pos2(rect.left() + 12.0, cy - 20.0), egui::Vec2::splat(40.0));
            self.image(ui, t.artwork.as_deref(), c, 4.0, ds::well());
            let tx = c.right() + 12.0;
            let tw = rect.right() - tx - 140.0;
            kit::text(ui, pos2(tx, cy - 1.0), Align2::LEFT_BOTTOM, &t.title, ds::title(), ds::text(), tw);
            ui.painter().circle_filled(pos2(tx + 3.5, cy + 10.0), 3.0, ds::source(t.source));
            kit::text(ui, pos2(tx + 12.0, cy + 2.0), Align2::LEFT_TOP, &t.artist, ds::small(), ds::text2(), tw - 12.0);
            let added = inside.contains(&(t.source, t.id.as_str()));
            if added {
                crate::icons::paint_at(ui.painter(), pos2(rect.right() - 40.0, cy), 20.0, Icon::CheckCircle, ds::green());
            } else {
                let (_, b) = button::pill(ui, pos2(rect.right() - 12.0, cy), Align2::RIGHT_CENTER, ("parca-ekle", n), t!("sayfalar.ekle"), Some(Icon::Plus));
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

    /// "Önerilen parçalar": listenin parçalarından seçilen tohumlarla öneri motoru (keşif kipi:
    /// listede ve kütüphanende olanlar geri düşer). Tek tıkla eklenir; "Yenile" başka tohumlar.
    fn suggestions(&mut self, ui: &mut egui::Ui, id: &ListId, tracks: &[Track]) {
        let loaded: Vec<&Track> = tracks.iter().filter(|t| t.is_loaded()).collect();
        if loaded.len() < 2 {
            return;
        }
        let round_id = ui.make_persistent_id(("oneri-tur", format!("{id:?}")));
        let round: usize = ui.data(|d| d.get_temp(round_id)).unwrap_or(0);
        let (list, loading) = {
            let st = self.engine.state.lock().unwrap();
            (st.suggestions.get(id).cloned(), st.suggesting.contains(id))
        };
        let key = format!("oneri:{id:?}:{round}");
        if list.is_none() && !loading && self.requested_pages.insert(key) {
            // Tohumlar: listeye yayılmış 5 parça (her turda başka bir dilim).
            let n = loaded.len();
            let seeds: Vec<Track> = (0..5).map(|k| loaded[(round * 3 + k * n / 5) % n].clone()).collect();
            self.engine.send(crate::engine::Cmd::Recommend { seeds, purpose: crate::engine::RecPurpose::Suggest(id.clone()) });
        }
        if kit::section(ui, &format!("oneri-{id:?}"), t!("liste.onerilen"), Some(t!("liste.yenile"))) {
            ui.data_mut(|d| d.insert_temp(round_id, round + 1));
            self.engine.state.lock().unwrap().suggestions.remove(id);
        }
        let w = ui.available_width();
        let r = kit::space(ui, vec2(w, 22.0));
        kit::text(ui, r.left_center(), Align2::LEFT_CENTER, t!("liste.onerilen_alt"), ds::small(), ds::text2(), w);
        ui.add_space(ds::S2);
        let Some(list) = list else {
            states::skeleton_rows(ui, 4);
            return;
        };
        if list.is_empty() {
            let r = kit::space(ui, vec2(w, 40.0));
            kit::text(ui, r.left_center(), Align2::LEFT_CENTER, t!("liste.oneri_yok"), ds::body(), ds::text2(), w);
            return;
        }
        let inside: std::collections::HashSet<(Source, &str)> = tracks.iter().map(|t| (t.source, t.id.as_str())).collect();
        let liked_list = matches!(id, ListId::LikedAll);
        for (n, t) in list.iter().take(10).enumerate() {
            let (rect, resp) = kit::alloc(ui, vec2(w, ds::row_h()));
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            if hv > 0.0 {
                ui.painter().rect_filled(rect, 8.0, kit::with_alpha(ds::item(), (255.0 * hv) as u8));
            }
            let cy = rect.center().y;
            let c = egui::Rect::from_min_size(pos2(rect.left() + 12.0, cy - 20.0), egui::Vec2::splat(40.0));
            self.image(ui, t.artwork.as_deref(), c, 4.0, ds::well());
            let tx = c.right() + 12.0;
            let tw = (rect.width() * 0.5 - 60.0).max(120.0);
            kit::text(ui, pos2(tx, cy - 1.0), Align2::LEFT_BOTTOM, &t.title, ds::title(), ds::text(), tw);
            ui.painter().circle_filled(pos2(tx + 3.5, cy + 10.0), 3.0, ds::source(t.source));
            if let (_, Some(k)) = button::artist_links(ui, pos2(tx + 12.0, cy + 2.0), Align2::LEFT_TOP, ("oneri-sanatci", n), t, ds::small(), ds::text2(), tw - 12.0) {
                self.go(crate::ui::Route::Artist(k));
            }
            if rect.width() > 700.0 && !t.album.is_empty() {
                kit::text(ui, pos2(rect.left() + rect.width() * 0.55, cy), Align2::LEFT_CENTER, &t.album, ds::small(), ds::text2(), rect.width() * 0.25);
            }
            let added = inside.contains(&(t.source, t.id.as_str())) || (liked_list && self.is_liked(t));
            if added {
                crate::icons::paint_at(ui.painter(), pos2(rect.right() - 40.0, cy), 20.0, Icon::CheckCircle, ds::green());
            } else {
                let (_, b) = button::pill(ui, pos2(rect.right() - 12.0, cy), Align2::RIGHT_CENTER, ("oneri-ekle", n), t!("sayfalar.ekle"), Some(Icon::Plus));
                if b.clicked() {
                    match id {
                        ListId::Local(pid) => self.engine.send(crate::engine::Cmd::AddToLocal(*pid, vec![t.clone()])),
                        ListId::Playlist(Source::Spotify, uri) => self.engine.send(crate::engine::Cmd::AddToSpotify(uri.clone(), vec![t.clone()])),
                        ListId::LikedAll => self.engine.send(crate::engine::Cmd::ToggleLike(t.clone())),
                        _ => {}
                    }
                }
            }
            kit::label(&resp, egui::Role::Button, &format!("{} — {}", t.title, t.artist));
            let pick = self.track_menu(&resp, t, &[crate::ui::kit::menu::Extra::Hide]);
            if resp.double_clicked() || pick == Some(crate::ui::kit::menu::Pick::PlayNow) {
                self.play_tracks(list.clone(), n, crate::model::PlayContext::new(Context::Tracks, t!("liste.onerilen")));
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

    /// Kayıtlı sıralamayı bu liste için bir kez yükle (kv `liste_sira:<anahtar>`; eskiden
    /// sıralama seçimi sayfadan çıkınca unutuluyordu).
    pub(crate) fn load_sort(&mut self, key: &str) {
        if self.sort_loaded.as_deref() == Some(key) {
            return;
        }
        self.sort_loaded = Some(key.to_string());
        // Başka listenin dinleme özeti (bu arada yeni dinlemeler de olmuş olabilir) tazelenir.
        self.listen_stats = None;
        self.sort = self.engine.db.get(&format!("liste_sira:{key}")).ok().flatten().and_then(|v| {
            let (c, a) = v.split_once(':')?;
            Some((super::sort::col_from_key(c)?, a == "a"))
        });
    }

    /// Sıralama seçimini kaydet (sayfaya dönünce aynı sıra).
    pub(crate) fn save_sort(&self) {
        let Some(k) = self.sort_loaded.as_deref() else { return };
        match self.sort {
            Some((c, a)) => {
                let cs = super::sort::col_key(c);
                let _ = self.engine.db.set(&format!("liste_sira:{k}"), &format!("{cs}:{}", if a { "a" } else { "d" }));
            }
            None => {
                let _ = self.engine.db.delete(&format!("liste_sira:{k}"));
            }
        }
    }

    /// Süz + sırala + (sıralama kapalıyken) kayıtlı yerel özel sıra (kv `ozel_sira:<anahtar>`):
    /// gerçek sırası servise yazılamayan listelerde (beğeniler, SoundCloud/başkasının listesi,
    /// albümler) sürükleyerek verilen sıra burada uygulanır. Listeye sonradan gelen parçalar
    /// kendi sırasıyla sona eklenir.
    pub(crate) fn visible_rows_in(&mut self, tracks: &[Track], key: Option<&str>) -> Vec<usize> {
        // Süzme ve sıralama her karede yeniden yapılıyordu (binlerce parçada her karede birkaç ms);
        // liste, süzgeç, sıralama ve özel sıra değişmedikçe sonuç önbellekten gelir.
        let ck = RowsKey::new(tracks, &self.filter, self.sort, key, self.custom_ver, self.listen_stats.as_ref());
        if let Some((k, rows)) = &self.rows_cache
            && *k == ck
        {
            return rows.clone();
        }
        let rows = self.visible_rows_uncached(tracks, key);
        // Özel sıra bu çağrıda yüklenmiş olabilir: anahtar yüklemeden sonraki sürümle.
        let ck = RowsKey { custom_ver: self.custom_ver, ..ck };
        self.rows_cache = Some((ck, rows.clone()));
        rows
    }

    fn visible_rows_uncached(&mut self, tracks: &[Track], key: Option<&str>) -> Vec<usize> {
        let rows = self.visible_rows(tracks);
        if self.sort.is_some() {
            return rows;
        }
        let Some(key) = key else { return rows };
        if self.custom_order.as_ref().is_none_or(|(k, _)| k != key) {
            let map = self
                .engine
                .db
                .get(&format!("ozel_sira:{key}"))
                .ok()
                .flatten()
                .and_then(|v| serde_json::from_str::<Vec<String>>(&v).ok())
                .map(|ids| ids.into_iter().enumerate().map(|(n, id)| (id, n)).collect())
                .unwrap_or_default();
            self.custom_order = Some((key.to_string(), map));
            self.custom_ver += 1;
        }
        let (_, rank) = self.custom_order.as_ref().unwrap();
        if rank.is_empty() {
            return rows;
        }
        let mut rows = rows;
        rows.sort_by_key(|&i| (rank.get(&tracks[i].id).copied().unwrap_or(usize::MAX), i));
        rows
    }

    /// Özel sırada taşı ve kaydet (`rows` ekrandaki sıra; sürükleme buraya düşer).
    pub(crate) fn custom_move(&mut self, key: &str, tracks: &[Track], rows: &[usize], from: usize, to: usize) {
        let mut order: Vec<usize> = rows.to_vec();
        if from >= order.len() {
            return;
        }
        let m = order.remove(from);
        order.insert(to.min(order.len()), m);
        let ids: Vec<&str> = order.iter().filter_map(|&i| tracks.get(i).map(|t| t.id.as_str())).collect();
        if let Ok(j) = serde_json::to_string(&ids) {
            let _ = self.engine.db.set(&format!("ozel_sira:{key}"), &j);
        }
        self.custom_order = Some((key.to_string(), ids.into_iter().enumerate().map(|(n, id)| (id.to_string(), n)).collect()));
        self.custom_ver += 1;
    }

    /// Süzgeç ve sıralamaya göre gösterilecek satırlar (`tracks` içine indeksler).
    pub(crate) fn visible_rows(&self, tracks: &[Track]) -> Vec<usize> {
        let f = search_fold(self.filter.trim());
        let mut rows: Vec<usize> = (0..tracks.len())
            .filter(|&i| {
                f.is_empty() || {
                    let t = &tracks[i];
                    search_fold(&t.title).contains(&f) || search_fold(&t.artist).contains(&f) || search_fold(&t.album).contains(&f)
                }
            })
            .collect();
        if let Some((col, asc)) = self.sort {
            super::sort::sort_rows(&mut rows, tracks, col, asc, self.listen_stats.as_deref());
        }
        rows
    }
}

/// Arama için sadeleştirilmiş metin: küçük harf, aksansız, Türkçe harfler Latin karşılığıyla
/// ("Işık" → "isik", "Beyoncé" → "beyonce"); yazarken ikisi de bulunsun.
pub(crate) fn search_fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| {
            Some(match c {
                'ı' | 'í' | 'ì' | 'î' | 'ï' => 'i',
                '\u{307}' => return None, // "İ".to_lowercase() → i + birleşik nokta
                'ş' | 'ś' | 'š' => 's',
                'ç' | 'ć' | 'č' => 'c',
                'ğ' => 'g',
                'ö' | 'ó' | 'ò' | 'ô' | 'õ' | 'ø' => 'o',
                'ü' | 'ú' | 'ù' | 'û' => 'u',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
                'ñ' => 'n',
                'ý' | 'ÿ' => 'y',
                'ž' | 'ź' | 'ż' => 'z',
                c => c,
            })
        })
        .collect()
}

/// `visible_rows_in` önbelleğinin anahtarı. Parça listesi paylaşımlı ve değişmez (`Arc<Vec<_>>`):
/// adresi, uzunluğu ve birkaç parçanın kimliği listeyi tanır.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct RowsKey {
    ptr: usize,
    len: usize,
    probe: u64,
    filter: String,
    sort: Option<(crate::ui::kit::track::SortCol, bool)>,
    custom: Option<String>,
    custom_ver: u64,
    stats: usize,
}

impl RowsKey {
    fn new(tracks: &[Track], filter: &str, sort: Option<(crate::ui::kit::track::SortCol, bool)>, custom: Option<&str>, custom_ver: u64, stats: Option<&super::sort::ListenStats>) -> Self {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        if let (Some(a), Some(b)) = (tracks.first(), tracks.last()) {
            a.id.hash(&mut h);
            tracks[tracks.len() / 2].id.hash(&mut h);
            b.id.hash(&mut h);
            (a.title.len() + b.title.len()).hash(&mut h);
        }
        Self {
            ptr: tracks.as_ptr() as usize,
            len: tracks.len(),
            probe: h.finish(),
            filter: filter.trim().to_string(),
            sort,
            custom: custom.map(str::to_string),
            custom_ver,
            stats: stats.map_or(0, |s| std::sync::Arc::as_ptr(s) as usize),
        }
    }
}

/// Kullanıcının sıralayabileceği listeler (geçmiş ve radyo kendi sırasıyla anlamlı).
fn sortable_list(id: &ListId) -> bool {
    !matches!(id, ListId::Recent | ListId::Radio | ListId::Station | ListId::Top)
}
