//! Yerleşimlerin ortak sayfaları: liste (başlık bloğu + kolonlu tablo), arama, kütüphane,
//! senin için, albümler, sanatçılar, istatistik, ayarlar, kuyruk, şimdi çalıyor.
//! Renkler ve köşe yarıçapı temadan; böylece her yerleşimin içinde kendi görünümüyle durur.

use eframe::egui::{self, Align2, Color32, Key, Rect, RichText, Sense, Vec2, pos2, vec2};

use super::{
    App, Route,
    data::{fmt_date, fmt_long},
    widgets::{self, click, lighten, text},
};
use crate::{
    engine::Cmd,
    fonts::bold,
    icons::{self, Icon},
    model::{ListId, Source, Track, fmt_duration},
    theme::{LayoutKind, hex},
};

const ROW_H: f32 = 56.0;

/// Izgara kartı.
pub(crate) struct Card {
    pub title: String,
    pub subtitle: String,
    pub image: Option<String>,
    pub round: bool,
    /// Görsel yoksa kartın rengi (kaynak rengi vb.).
    pub tint: Color32,
    pub icon: Option<Icon>,
}

impl App {
    /// Yerleşimin içerik alanında, geçerli sayfayı çizer (ana sayfa hariç; o yerleşime özgü).
    pub(crate) fn page(&mut self, ui: &mut egui::Ui) {
        match self.nav.cur.clone() {
            Route::Home => {}
            Route::Search => self.search_page(ui),
            Route::Library => self.library_page(ui),
            Route::List(id) => self.list_page(ui, &id),
            Route::MadeForYou => self.made_for_you_page(ui),
            Route::Albums => self.albums_page(ui),
            Route::Album(key) => self.album_page(ui, &key),
            Route::Artists => self.artists_page(ui),
            Route::Artist(key) => self.artist_page(ui, &key),
            Route::NowPlaying => self.now_playing_page(ui),
            Route::Queue => self.queue_page(ui),
            Route::Stats => self.stats_page(ui),
            Route::Settings => self.settings_page(ui),
        }
    }

    fn card_bg(&self) -> Color32 {
        hex(&self.t().surface)
    }

    fn accent_now(&self) -> Color32 {
        self.accent()
    }

    // ---------- başlık bloğu + tablo ----------

    /// Liste başlığı: kapak, tür etiketi, dev başlık, meta, oynat/karıştır/menü.
    /// Oynat'a basılırsa `on_play` çağrılır.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn hero(
        &mut self,
        ui: &mut egui::Ui,
        kind: &str,
        title: &str,
        meta: &str,
        image: Option<&str>,
        tint: Color32,
        icon: Option<Icon>,
        round: bool,
    ) -> (bool, bool) {
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(w, 250.0), Sense::hover());
        // Kapak renginden üste doğru solan zemin (Spotify'ın başlık bloğu gibi).
        widgets::vgradient(ui, rect, widgets::with_alpha(tint, 70), Color32::TRANSPARENT);
        let cover = Rect::from_min_size(rect.min + vec2(24.0, 24.0), Vec2::splat(190.0));
        widgets::shadow(ui, cover, 8.0, 24, [0, 8], Color32::from_black_alpha(90));
        let radius = if round { 95.0 } else { 8.0 };
        match (image, icon) {
            (None, Some(ic)) => {
                widgets::vgradient(ui, cover, lighten(tint, 0.25), tint);
                icons::paint(ui.painter(), Rect::from_center_size(cover.center(), Vec2::splat(70.0)), ic, Color32::WHITE);
            }
            _ => self.image(ui, image, cover, radius, self.card_bg()),
        }
        let x = cover.right() + 28.0;
        let tw = rect.right() - x - 24.0;
        let fg = self.text_color();
        text(ui, pos2(x, cover.top() + 52.0), Align2::LEFT_BOTTOM, kind, egui::FontId::proportional(13.0), fg, tw);
        let size = if title.chars().count() > 22 { 40.0 } else { 58.0 };
        widgets::text_wrapped(ui, pos2(x, cover.top() + 58.0), title, bold(size), fg, tw, 2);
        text(ui, pos2(x, cover.bottom() - 4.0), Align2::LEFT_BOTTOM, meta, egui::FontId::proportional(14.0), self.subtext(), tw);
        // Düğmeler başlığın altında.
        let (bar, _) = ui.allocate_exact_size(vec2(w, 76.0), Sense::hover());
        let play = Rect::from_min_size(bar.min + vec2(24.0, 10.0), Vec2::splat(56.0));
        let accent = self.accent_now();
        let p = click(ui, play, ("hero-oynat", title));
        widgets::shadow(ui, play, 28.0, 16, [0, 4], Color32::from_black_alpha(80));
        ui.painter().circle_filled(play.center(), 28.0, if p.hovered() { lighten(accent, 0.12) } else { accent });
        icons::paint(ui.painter(), Rect::from_center_size(play.center() + vec2(2.0, 0.0), Vec2::splat(22.0)), Icon::Play, Color32::BLACK);
        let shuffle_on = self.now().shuffle;
        let sh = Rect::from_min_size(play.right_top() + vec2(18.0, 12.0), Vec2::splat(32.0));
        let s = icons::button_at(ui, sh, ("hero-karistir", title), Icon::Shuffle, if shuffle_on { accent } else { self.subtext() }, None)
            .on_hover_text("Karıştır");
        if s.clicked() {
            self.engine.send(Cmd::ToggleShuffle);
        }
        let more = Rect::from_min_size(sh.right_top() + vec2(14.0, 0.0), Vec2::splat(32.0));
        let m = icons::button_at(ui, more, ("hero-menu", title), Icon::Dots, self.subtext(), None);
        // Süzgeç sağda.
        let filter = Rect::from_min_size(pos2(bar.right() - 244.0, play.top() + 10.0), vec2(220.0, 34.0));
        ui.put(filter, egui::TextEdit::singleline(&mut self.filter).hint_text("Listede ara"));
        (p.clicked(), m.clicked())
    }

    /// Kolonlu parça tablosu; sadece görünen satırlar çizilir.
    /// Çift tık listeyi kuyruğa alıp o parçadan çalar (`id` yoksa `tracks` kuyruğa alınır).
    pub(crate) fn track_table(&mut self, ui: &mut egui::Ui, id: Option<&ListId>, tracks: &[Track], rows: &[usize], show_added: bool) {
        let now = self.now();
        let playing_key = now.track.as_ref().map(|t| (t.source, t.id.clone()));
        let (fg, sub, accent) = (self.text_color(), self.subtext(), self.accent_now());
        let hover = widgets::with_alpha(fg, 16);
        let w = ui.available_width();
        // Kolonlar: # | başlık | albüm | eklenme | süre
        let col_album = (w * 0.42).max(260.0);
        let col_added = w - 210.0;
        let col_time = w - 64.0;
        let (head, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
        let hf = egui::FontId::proportional(12.5);
        text(ui, head.left_center() + vec2(26.0, 0.0), Align2::CENTER_CENTER, "#", hf.clone(), sub, 30.0);
        text(ui, head.left_center() + vec2(56.0, 0.0), Align2::LEFT_CENTER, "Başlık", hf.clone(), sub, 200.0);
        if w > 640.0 {
            text(ui, pos2(head.left() + col_album, head.center().y), Align2::LEFT_CENTER, "Albüm", hf.clone(), sub, 200.0);
        }
        if show_added && w > 820.0 {
            text(ui, pos2(head.left() + col_added, head.center().y), Align2::LEFT_CENTER, "Eklenme", hf.clone(), sub, 120.0);
        }
        icons::paint(ui.painter(), Rect::from_center_size(pos2(head.left() + col_time + 16.0, head.center().y), Vec2::splat(15.0)), Icon::Clock, sub);
        ui.painter().line_segment([head.left_bottom(), head.right_bottom()], egui::Stroke::new(1.0, widgets::with_alpha(sub, 40)));

        let mut missing: Vec<String> = Vec::new();
        let salt = format!("{id:?}{}", tracks.len());
        egui::ScrollArea::vertical().id_salt(("tablo", salt)).auto_shrink(false).show_rows(ui, ROW_H, rows.len(), |ui, range| {
            for (n, &i) in rows[range.clone()].iter().enumerate() {
                let t = &tracks[i];
                if !t.is_loaded() && t.source == Source::Spotify {
                    missing.push(t.id.clone());
                }
                let (rect, resp) = ui.allocate_exact_size(vec2(w, ROW_H), Sense::click());
                let this = playing_key.as_ref().is_some_and(|(s, tid)| *s == t.source && *tid == t.id);
                if resp.hovered() {
                    ui.painter().rect_filled(rect, 6.0, hover);
                }
                let cy = rect.center().y;
                // # ya da çalıyor/oynat simgesi
                let num = Rect::from_center_size(pos2(rect.left() + 26.0, cy), Vec2::splat(16.0));
                if resp.hovered() {
                    icons::paint(ui.painter(), num, Icon::Play, fg);
                } else if this && now.playing {
                    widgets::eq_bars(ui, num, accent, true);
                } else {
                    text(ui, num.center(), Align2::CENTER_CENTER, &(i + 1).to_string(), egui::FontId::proportional(14.0), if this { accent } else { sub }, 40.0);
                }
                let cover = Rect::from_center_size(pos2(rect.left() + 76.0, cy), Vec2::splat(40.0));
                self.image(ui, t.artwork.as_deref(), cover, 4.0, self.card_bg());
                let tx = cover.right() + 12.0;
                let tw = (rect.left() + col_album - tx - 16.0).max(80.0);
                let title = if t.is_loaded() { t.title.as_str() } else { "…" };
                text(ui, pos2(tx, cy - 1.0), Align2::LEFT_BOTTOM, title, egui::FontId::proportional(15.0), if this { accent } else { fg }, tw);
                // Kaynak rozeti + sanatçı
                ui.painter().circle_filled(pos2(tx + 4.0, cy + 10.0), 3.5, self.source_color(t.source));
                text(ui, pos2(tx + 12.0, cy + 1.0), Align2::LEFT_TOP, &t.artist, egui::FontId::proportional(13.0), sub, tw - 12.0);
                if w > 640.0 {
                    text(ui, pos2(rect.left() + col_album, cy), Align2::LEFT_CENTER, &t.album, egui::FontId::proportional(13.5), sub, col_added - col_album - 16.0);
                }
                if show_added && w > 820.0
                    && let Some(a) = t.added_at
                {
                    text(ui, pos2(rect.left() + col_added, cy), Align2::LEFT_CENTER, &fmt_date(a), egui::FontId::proportional(13.5), sub, 120.0);
                }
                // Kalp (beğenildiyse hep, değilse üzerine gelince) + süre + menü
                let liked = self.is_liked(t);
                let heart = Rect::from_center_size(pos2(rect.left() + col_time - 26.0, cy), Vec2::splat(18.0));
                if liked || resp.hovered() {
                    let h = icons::button_at(ui, heart, ("kalp", i, n), if liked { Icon::HeartFill } else { Icon::Heart }, if liked { accent } else { sub }, None);
                    if h.clicked() {
                        self.engine.send(Cmd::ToggleLike(t.clone()));
                    }
                }
                if t.duration_ms > 0 {
                    text(ui, pos2(rect.left() + col_time + 16.0, cy), Align2::CENTER_CENTER, &fmt_duration(t.duration_ms), egui::FontId::proportional(13.5), sub, 60.0);
                }
                if resp.double_clicked() {
                    match id {
                        Some(id) => self.engine.send(Cmd::PlayFrom(id.clone(), i)),
                        None => self.play_tracks(tracks.to_vec(), i),
                    }
                }
                let t2 = t.clone();
                let list = id.cloned();
                resp.context_menu(|ui| {
                    if ui.button("Çal").clicked() {
                        match &list {
                            Some(id) => self.engine.send(Cmd::PlayFrom(id.clone(), i)),
                            None => self.play_tracks(tracks.to_vec(), i),
                        }
                        ui.close();
                    }
                    self.track_menu_items(ui, &t2);
                    if let Some(ListId::Local(pid)) = &list {
                        ui.separator();
                        if ui.button("Bu listeden çıkar").clicked() {
                            self.engine.send(Cmd::RemoveFromLocal(*pid, i));
                            ui.close();
                        }
                    }
                });
            }
        });
        self.request_meta(missing);
    }

    fn filtered(&self, tracks: &[Track]) -> Vec<usize> {
        let f = self.filter.to_lowercase();
        (0..tracks.len())
            .filter(|&i| {
                f.is_empty() || {
                    let t = &tracks[i];
                    t.title.to_lowercase().contains(&f) || t.artist.to_lowercase().contains(&f) || t.album.to_lowercase().contains(&f)
                }
            })
            .collect()
    }

    pub(crate) fn list_page(&mut self, ui: &mut egui::Ui, id: &ListId) {
        let (tracks, loading, error) = self.tracks_of(id);
        let total: u64 = tracks.iter().map(|t| t.duration_ms).sum();
        let pl = match id {
            ListId::Playlist(_, pid) => self.playlists().into_iter().find(|p| &p.id == pid),
            _ => None,
        };
        if let Some(p) = &pl
            && p.image.is_none() && p.source == Source::Spotify
        {
            self.request_art(&p.id);
        }
        let (kind, tint, icon, image) = match id {
            ListId::Liked(s) => ("BEĞENİLER", self.source_color(*s), Some(Icon::HeartFill), None),
            ListId::Local(_) => ("KARIŞIK PLAYLIST · SPOTIFY + SOUNDCLOUD", self.accent_now(), Some(Icon::Layers), None),
            ListId::Recent => ("GEÇMİŞ", self.accent_now(), Some(Icon::Clock), None),
            ListId::Top => ("İSTATİSTİK", self.accent_now(), Some(Icon::Stats), None),
            ListId::Radio => ("RADYO", self.accent_now(), Some(Icon::Radio), None),
            ListId::Search => ("ARAMA", self.accent_now(), Some(Icon::Search), None),
            ListId::Playlist(s, _) => ("PLAYLIST", self.source_color(*s), None, pl.as_ref().and_then(|p| p.image.clone())),
        };
        let mut meta = format!("{} parça", tracks.len());
        if total > 0 {
            meta.push_str(&format!(" · {}", fmt_long(total)));
        }
        if let Some(p) = &pl
            && !p.owner.is_empty()
        {
            meta = format!("{} · {meta}", if p.owner == "spotify" { "Spotify" } else { &p.owner });
        }
        if loading {
            meta.push_str(" · yükleniyor…");
        }
        let title = self.list_title(id);
        let (play, menu) = self.hero(ui, kind, &title, &meta, image.as_deref(), tint, icon, false);
        if play {
            self.engine.send(Cmd::PlayFrom(id.clone(), 0));
        }
        if menu
            && let Some(first) = tracks.first()
        {
            self.engine.send(Cmd::StartRadio(first.clone()));
        }
        if let Some(e) = error {
            ui.colored_label(Color32::from_rgb(230, 90, 90), e);
        }
        let rows = self.filtered(&tracks);
        self.track_table(ui, Some(id), &tracks, &rows, true);
    }

    // ---------- kart ızgarası ----------

    /// Kartları sarmalayarak dizer; tıklanan kartın indeksini döner.
    pub(crate) fn card_grid(&mut self, ui: &mut egui::Ui, id: &str, cards: &[Card], size: f32) -> Option<usize> {
        let mut clicked = None;
        let w = ui.available_width();
        let gap = 20.0;
        let per_row = ((w + gap) / (size + gap)).floor().max(1.0) as usize;
        let card_h = size + 24.0 + 56.0;
        for row in cards.chunks(per_row).enumerate() {
            let (rect, _) = ui.allocate_exact_size(vec2(w, card_h + gap), Sense::hover());
            for (j, c) in row.1.iter().enumerate() {
                let i = row.0 * per_row + j;
                let r = Rect::from_min_size(rect.min + vec2(j as f32 * (size + gap), 0.0), vec2(size + 24.0, card_h));
                if self.card(ui, r, (id, i), c) {
                    clicked = Some(i);
                }
            }
        }
        clicked
    }

    /// Tek kart (Spotify'ın kart düzeni: zemin, kapak, başlık, alt başlık).
    pub(crate) fn card(&mut self, ui: &egui::Ui, r: Rect, id: impl std::hash::Hash + std::fmt::Debug, c: &Card) -> bool {
        let resp = click(ui, r, id);
        let bg = if resp.hovered() { lighten(self.card_bg(), 0.05) } else { widgets::with_alpha(self.card_bg(), 150) };
        ui.painter().rect_filled(r, 10.0, bg);
        let size = r.width() - 24.0;
        let img = Rect::from_min_size(r.min + vec2(12.0, 12.0), Vec2::splat(size));
        match (&c.image, c.icon) {
            (None, Some(ic)) => {
                widgets::vgradient(ui, img, lighten(c.tint, 0.3), c.tint);
                icons::paint(ui.painter(), Rect::from_center_size(img.center(), Vec2::splat(size * 0.36)), ic, Color32::WHITE);
            }
            _ => self.image(ui, c.image.as_deref(), img, if c.round { size / 2.0 } else { 8.0 }, c.tint),
        }
        if resp.hovered() && !c.round {
            let p = Rect::from_min_size(img.right_bottom() - vec2(56.0, 56.0), Vec2::splat(44.0));
            widgets::shadow(ui, p, 22.0, 12, [0, 4], Color32::from_black_alpha(90));
            ui.painter().circle_filled(p.center(), 22.0, self.accent_now());
            icons::paint(ui.painter(), Rect::from_center_size(p.center() + vec2(1.5, 0.0), Vec2::splat(17.0)), Icon::Play, Color32::BLACK);
        }
        let tx = r.left() + 12.0;
        let align = if c.round { Align2::CENTER_TOP } else { Align2::LEFT_TOP };
        let x = if c.round { r.center().x } else { tx };
        text(ui, pos2(x, img.bottom() + 12.0), align, &c.title, bold(15.0), self.text_color(), size);
        text(ui, pos2(x, img.bottom() + 34.0), align, &c.subtitle, egui::FontId::proportional(13.0), self.subtext(), size);
        resp.clicked()
    }

    fn page_title(&self, ui: &mut egui::Ui, title: &str) {
        ui.add_space(14.0);
        ui.label(RichText::new(title).font(bold(30.0)).color(self.text_color()));
        ui.add_space(10.0);
    }

    // ---------- sayfalar ----------

    pub(crate) fn search_page(&mut self, ui: &mut egui::Ui) {
        let (tracks, loading, error) = self.tracks_of(&ListId::Search);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let title = if self.search.is_empty() { "Ara".to_string() } else { format!("“{}”", self.search) };
            ui.label(RichText::new(title).font(bold(30.0)).color(self.text_color()));
            if loading {
                ui.spinner();
            }
        });
        if self.search.is_empty() {
            ui.label(RichText::new("Arama kutusuna yaz, Enter'a bas: Spotify ve SoundCloud'da birlikte aranır.").color(self.subtext()));
            return;
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            for (val, label) in [(None, "Hepsi"), (Some(Source::Spotify), "Spotify"), (Some(Source::SoundCloud), "SoundCloud")] {
                let sel = self.search_source == val;
                let b = egui::Button::new(RichText::new(label).color(if sel { Color32::BLACK } else { self.text_color() }))
                    .fill(if sel { self.text_color() } else { widgets::with_alpha(self.text_color(), 22) })
                    .corner_radius(16);
                if ui.add(b).clicked() {
                    self.search_source = val;
                }
            }
        });
        if let Some(e) = error {
            ui.colored_label(Color32::from_rgb(230, 90, 90), e);
        }
        ui.add_space(8.0);
        let rows: Vec<usize> = (0..tracks.len()).filter(|&i| self.search_source.is_none_or(|s| tracks[i].source == s)).collect();
        self.track_table(ui, Some(&ListId::Search), &tracks, &rows, false);
    }

    pub(crate) fn library_page(&mut self, ui: &mut egui::Ui) {
        let locals = self.locals();
        let playlists = self.playlists();
        let accent = self.accent_now();
        egui::ScrollArea::vertical().id_salt("kutuphane").auto_shrink(false).show(ui, |ui| {
            self.page_title(ui, "Kütüphane");
            ui.horizontal(|ui| {
                ui.label(RichText::new("Karışık playlist'ler").font(bold(20.0)).color(self.text_color()));
                ui.label(RichText::new("Spotify + SoundCloud aynı listede").color(self.subtext()));
                if ui.button("+ Yeni").clicked() {
                    let name = format!("Karışık playlist {}", locals.len() + 1);
                    self.engine.send(Cmd::CreateLocal { name, add: vec![] });
                }
            });
            ui.add_space(8.0);
            if locals.is_empty() {
                ui.label(RichText::new("Henüz yok. Bir parçaya sağ tıklayıp “Karışık playlist'e ekle” de.").color(self.subtext()));
            }
            // Yeniden adlandırma satırı
            if let Some((rid, name)) = &mut self.renaming {
                let rid = *rid;
                let mut done = None;
                ui.horizontal(|ui| {
                    ui.label("Yeni ad:");
                    let r = ui.add(egui::TextEdit::singleline(name).desired_width(280.0));
                    r.request_focus();
                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                        done = Some(name.trim().to_string());
                    }
                    if ui.input(|i| i.key_pressed(Key::Escape)) {
                        done = Some(String::new());
                    }
                });
                if let Some(n) = done {
                    if !n.is_empty() {
                        self.engine.send(Cmd::RenameLocal(rid, n));
                    }
                    self.renaming = None;
                }
            }
            let cards: Vec<Card> = locals
                .iter()
                .map(|p| Card {
                    title: p.name.clone(),
                    subtitle: format!("{} parça", p.len),
                    image: None,
                    round: false,
                    tint: accent,
                    icon: Some(Icon::Layers),
                })
                .collect();
            if let Some(i) = self.card_grid(ui, "yerel", &cards, 150.0) {
                self.go(Route::List(ListId::Local(locals[i].id)));
            }
            // Yerel listeler için sağ tık işlemleri: ad ve silme, satır listesi olarak.
            for p in &locals {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&p.name).color(self.subtext()));
                    if ui.small_button("Yeniden adlandır").clicked() {
                        self.renaming = Some((p.id, p.name.clone()));
                    }
                    if ui.small_button("Sil").clicked() {
                        self.engine.send(Cmd::DeleteLocal(p.id));
                    }
                });
            }
            for src in [Source::Spotify, Source::SoundCloud] {
                ui.add_space(18.0);
                ui.label(RichText::new(src.label()).font(bold(20.0)).color(self.text_color()));
                ui.add_space(8.0);
                let mine: Vec<&crate::model::PlaylistInfo> = playlists.iter().filter(|p| p.source == src).collect();
                let mut cards = vec![Card {
                    title: if src == Source::Spotify { "Beğenilen Şarkılar".into() } else { "Beğeniler".into() },
                    subtitle: src.label().into(),
                    image: None,
                    round: false,
                    tint: self.source_color(src),
                    icon: Some(Icon::HeartFill),
                }];
                for p in &mine {
                    if p.image.is_none() && src == Source::Spotify {
                        self.request_art(&p.id);
                    }
                    cards.push(Card {
                        title: p.name.clone(),
                        subtitle: if p.len > 0 { format!("{} parça", p.len) } else { "Playlist".into() },
                        image: p.image.clone(),
                        round: false,
                        tint: self.card_bg(),
                        icon: None,
                    });
                }
                if let Some(i) = self.card_grid(ui, src.label(), &cards, 150.0) {
                    let r = if i == 0 { ListId::Liked(src) } else { ListId::Playlist(src, mine[i - 1].id.clone()) };
                    self.go(Route::List(r));
                }
            }
        });
    }

    pub(crate) fn made_for_you_page(&mut self, ui: &mut egui::Ui) {
        let list = self.made_for_you();
        egui::ScrollArea::vertical().id_salt("senin-icin").auto_shrink(false).show(ui, |ui| {
            self.page_title(ui, "Senin için");
            let cards: Vec<Card> = list
                .iter()
                .map(|p| Card {
                    title: p.name.clone(),
                    subtitle: if p.description.is_empty() { p.source.label().into() } else { p.description.clone() },
                    image: p.image.clone(),
                    round: false,
                    tint: self.source_color(p.source),
                    icon: Some(Icon::Waveform),
                })
                .collect();
            if let Some(i) = self.card_grid(ui, "senin-icin", &cards, 180.0) {
                self.go(Route::List(ListId::Playlist(list[i].source, list[i].id.clone())));
            }
        });
    }

    pub(crate) fn albums_page(&mut self, ui: &mut egui::Ui) {
        let albums = self.albums();
        egui::ScrollArea::vertical().id_salt("albumler").auto_shrink(false).show(ui, |ui| {
            self.page_title(ui, "Albümler");
            if albums.is_empty() {
                ui.label(RichText::new("Beğenilerin yüklendikçe albümler burada toplanır.").color(self.subtext()));
            }
            let cards: Vec<Card> = albums
                .iter()
                .take(240)
                .map(|a| Card {
                    title: a.name.clone(),
                    subtitle: format!("{} · {} parça", a.artist, a.tracks.len()),
                    image: a.cover.clone(),
                    round: false,
                    tint: self.card_bg(),
                    icon: None,
                })
                .collect();
            if let Some(i) = self.card_grid(ui, "albumler", &cards, 160.0) {
                self.go(Route::Album(albums[i].key.clone()));
            }
        });
    }

    pub(crate) fn album_page(&mut self, ui: &mut egui::Ui, key: &str) {
        let albums = self.albums();
        let Some(a) = albums.iter().find(|a| a.key == key).cloned() else {
            ui.label("Albüm bulunamadı.");
            return;
        };
        let total: u64 = a.tracks.iter().map(|t| t.duration_ms).sum();
        let meta = format!("{} · {} parça · {}", a.artist, a.tracks.len(), fmt_long(total));
        let (play, _) = self.hero(ui, "ALBÜM", &a.name, &meta, a.cover.as_deref(), self.card_bg(), None, false);
        if play {
            self.play_tracks(a.tracks.clone(), 0);
        }
        let rows: Vec<usize> = (0..a.tracks.len()).collect();
        self.track_table(ui, None, &a.tracks, &rows, true);
    }

    pub(crate) fn artists_page(&mut self, ui: &mut egui::Ui) {
        let artists = self.top_artists();
        egui::ScrollArea::vertical().id_salt("sanatcilar").auto_shrink(false).show(ui, |ui| {
            self.page_title(ui, "Sanatçılar");
            let cards: Vec<Card> = artists
                .iter()
                .map(|a| Card {
                    title: a.name.clone(),
                    subtitle: format!("{} parça · {} albüm", a.tracks, a.albums),
                    image: a.image.clone(),
                    round: true,
                    tint: self.source_color(a.source),
                    icon: None,
                })
                .collect();
            if let Some(i) = self.card_grid(ui, "sanatcilar", &cards, 160.0) {
                self.go(Route::Artist(artists[i].key.clone()));
            }
        });
    }

    pub(crate) fn artist_page(&mut self, ui: &mut egui::Ui, key: &str) {
        let info = self.top_artists().into_iter().find(|a| a.key == key);
        let tracks = self.artist_tracks(key);
        let name = info.as_ref().map(|a| a.name.clone()).or_else(|| tracks.first().map(|t| t.artist.clone())).unwrap_or_default();
        let meta = format!("Kütüphanende {} parça", tracks.len());
        let tint = info.as_ref().map_or(self.card_bg(), |a| self.source_color(a.source));
        let image = info.and_then(|a| a.image);
        let (play, _) = self.hero(ui, "SANATÇI", &name, &meta, image.as_deref(), tint, None, true);
        if play {
            self.play_tracks(tracks.clone(), 0);
        }
        let rows: Vec<usize> = (0..tracks.len()).collect();
        self.track_table(ui, None, &tracks, &rows, true);
    }

    pub(crate) fn stats_page(&mut self, ui: &mut egui::Ui) {
        self.page_title(ui, "İstatistikler");
        ui.label(RichText::new("Soundify'da en az 30 saniye dinlediğin parçalar, en çok çalınan önce.").color(self.subtext()));
        ui.add_space(8.0);
        let (tracks, _, _) = self.tracks_of(&ListId::Top);
        let rows: Vec<usize> = (0..tracks.len()).collect();
        self.track_table(ui, Some(&ListId::Top), &tracks, &rows, false);
    }

    pub(crate) fn queue_page(&mut self, ui: &mut egui::Ui) {
        let (current, upcoming): (Option<Track>, Vec<(usize, Track)>) = {
            let st = self.engine.state.lock().unwrap();
            (st.queue.current().cloned(), st.queue.upcoming(300).map(|(p, t)| (p, t.clone())).collect())
        };
        self.page_title(ui, "Kuyruk");
        if let Some(t) = current {
            ui.label(RichText::new("Şimdi çalıyor").font(bold(16.0)).color(self.subtext()));
            let rows = vec![0];
            self.track_table_mini(ui, &[t], &rows, None);
        }
        ui.add_space(10.0);
        ui.label(RichText::new("Sıradakiler").font(bold(16.0)).color(self.subtext()));
        let tracks: Vec<Track> = upcoming.iter().map(|(_, t)| t.clone()).collect();
        let positions: Vec<usize> = upcoming.iter().map(|(p, _)| *p).collect();
        let rows: Vec<usize> = (0..tracks.len()).collect();
        self.track_table_mini(ui, &tracks, &rows, Some(&positions));
    }

    /// Kuyruk listesi: çift tıkla o konuma atla.
    fn track_table_mini(&mut self, ui: &mut egui::Ui, tracks: &[Track], rows: &[usize], positions: Option<&[usize]>) {
        let w = ui.available_width();
        for &i in rows {
            let t = &tracks[i];
            let (rect, resp) = ui.allocate_exact_size(vec2(w, 52.0), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(rect, 6.0, widgets::with_alpha(self.text_color(), 14));
            }
            let cover = Rect::from_min_size(rect.min + vec2(8.0, 6.0), Vec2::splat(40.0));
            self.image(ui, t.artwork.as_deref(), cover, 4.0, self.card_bg());
            text(ui, pos2(cover.right() + 12.0, rect.center().y - 1.0), Align2::LEFT_BOTTOM, if t.is_loaded() { &t.title } else { "…" }, egui::FontId::proportional(15.0), self.text_color(), w - 200.0);
            text(ui, pos2(cover.right() + 12.0, rect.center().y + 1.0), Align2::LEFT_TOP, &t.artist, egui::FontId::proportional(13.0), self.subtext(), w - 200.0);
            ui.painter().circle_filled(pos2(rect.right() - 80.0, rect.center().y), 4.0, self.source_color(t.source));
            if t.duration_ms > 0 {
                text(ui, pos2(rect.right() - 20.0, rect.center().y), Align2::RIGHT_CENTER, &fmt_duration(t.duration_ms), egui::FontId::proportional(13.0), self.subtext(), 60.0);
            }
            if let (true, Some(pos)) = (resp.double_clicked(), positions) {
                self.engine.send(Cmd::JumpQueue(pos[i]));
            }
            self.track_menu(&resp, t);
        }
    }

    pub(crate) fn now_playing_page(&mut self, ui: &mut egui::Ui) {
        let now = self.now();
        let Some(t) = now.track.clone() else {
            ui.centered_and_justified(|ui| ui.label(RichText::new("Şu an bir şey çalmıyor.").color(self.subtext())));
            return;
        };
        let area = ui.available_rect_before_wrap();
        let size = (area.height() - 230.0).min(area.width() * 0.55).clamp(160.0, 560.0);
        let cover = Rect::from_center_size(pos2(area.center().x, area.top() + 24.0 + size / 2.0), Vec2::splat(size));
        widgets::shadow(ui, cover, 12.0, 40, [0, 16], Color32::from_black_alpha(120));
        self.image(ui, now.art.as_deref(), cover, 12.0, self.card_bg());
        let y = cover.bottom() + 26.0;
        text(ui, pos2(area.center().x, y), Align2::CENTER_TOP, if t.is_loaded() { &t.title } else { "…" }, bold(28.0), self.text_color(), area.width() - 80.0);
        text(ui, pos2(area.center().x, y + 40.0), Align2::CENTER_TOP, &format!("{} · {}", t.artist, t.source.label()), egui::FontId::proportional(16.0), self.subtext(), area.width() - 80.0);
        let bar = Rect::from_center_size(pos2(area.center().x, y + 92.0), vec2(area.width().min(560.0), 8.0));
        if let Some(f) = widgets::slider(ui, bar, "simdi-ilerleme", now.frac(), widgets::with_alpha(self.text_color(), 40), self.text_color(), Some((self.text_color(), 0.0)), 4.0) {
            self.engine.send(Cmd::Seek((f as f64 * now.dur as f64) as u64));
        }
        text(ui, bar.left_bottom() + vec2(0.0, 8.0), Align2::LEFT_TOP, &fmt_duration(now.pos), egui::FontId::proportional(12.0), self.subtext(), 60.0);
        text(ui, bar.right_bottom() + vec2(0.0, 8.0), Align2::RIGHT_TOP, &fmt_duration(now.dur), egui::FontId::proportional(12.0), self.subtext(), 60.0);
        let cy = y + 148.0;
        let c = area.center().x;
        let fg = self.text_color();
        let accent = self.accent_now();
        for (dx, icon, size, id) in [(-120.0, Icon::Shuffle, 26.0, 0), (-62.0, Icon::Prev, 30.0, 1), (62.0, Icon::Next, 30.0, 3), (120.0, Icon::Repeat, 26.0, 4)] {
            let on = (id == 0 && now.shuffle) || (id == 4 && now.repeat != crate::queue::Repeat::Off);
            let r = Rect::from_center_size(pos2(c + dx, cy), Vec2::splat(size));
            if icons::button_at(ui, r, ("np", id), icon, if on { accent } else { fg }, None).clicked() {
                self.engine.send(match id {
                    0 => Cmd::ToggleShuffle,
                    1 => Cmd::Prev,
                    3 => Cmd::Next,
                    _ => Cmd::CycleRepeat,
                });
            }
        }
        let pr = Rect::from_center_size(pos2(c, cy), Vec2::splat(64.0));
        if icons::button_at(ui, pr, "np-oynat", if now.playing { Icon::Pause } else { Icon::Play }, Color32::BLACK, Some(fg)).clicked() {
            self.engine.send(Cmd::TogglePlay);
        }
    }

    pub(crate) fn settings_page(&mut self, ui: &mut egui::Ui) {
        let (crossfade, volume, private) = {
            let st = self.engine.state.lock().unwrap();
            (st.crossfade_secs, st.volume, st.private_session)
        };
        egui::ScrollArea::vertical().id_salt("ayarlar").auto_shrink(false).show(ui, |ui| {
            self.page_title(ui, "Ayarlar");
            ui.label(RichText::new("Tema").font(bold(18.0)).color(self.text_color()));
            ui.add_space(8.0);
            // Temalar önizleme kartları olarak: zemin, panel ve vurgu renkleri.
            let names: Vec<(String, Color32, Color32, Color32, LayoutKind)> = self
                .themes
                .iter()
                .map(|t| (t.name.clone(), hex(&t.bg), hex(&t.panel), hex(&t.accent), t.layout))
                .collect();
            ui.horizontal_wrapped(|ui| {
                for (i, (name, bg, panel, accent, _)) in names.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(168.0, 118.0), Sense::click());
                    let sel = i == self.theme;
                    ui.painter().rect_filled(r, 12.0, *bg);
                    ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(10.0, 10.0), vec2(40.0, 72.0)), 6.0, *panel);
                    ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(58.0, 10.0), vec2(100.0, 34.0)), 6.0, widgets::with_alpha(*accent, 200));
                    ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(58.0, 50.0), vec2(100.0, 32.0)), 6.0, *panel);
                    text(ui, pos2(r.left() + 12.0, r.bottom() - 12.0), Align2::LEFT_BOTTOM, name, bold(14.0), if widgets::is_dark(*bg) { Color32::WHITE } else { Color32::BLACK }, 150.0);
                    let stroke = if sel { egui::Stroke::new(2.5, self.accent_now()) } else { egui::Stroke::new(1.0, widgets::with_alpha(self.text_color(), 40)) };
                    ui.painter().rect_stroke(r, 12.0, stroke, egui::StrokeKind::Outside);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.set_theme(i);
                    }
                }
            });
            ui.add_space(18.0);
            ui.label(RichText::new("Çalma").font(bold(18.0)).color(self.text_color()));
            let mut xf = crossfade;
            ui.horizontal(|ui| {
                ui.label("Crossfade");
                if ui.add(egui::Slider::new(&mut xf, 0..=12).suffix(" sn")).changed() {
                    self.engine.send(Cmd::SetCrossfade(xf));
                }
            });
            ui.label(RichText::new("Parça biterken sıradaki üstüne açılır; Spotify ve SoundCloud arasında da. 0 = kapalı.").small().color(self.subtext()));
            let mut v = volume;
            ui.horizontal(|ui| {
                ui.label("Ses");
                if ui.add(egui::Slider::new(&mut v, 0.0..=1.0).show_value(false)).changed() {
                    self.engine.send(Cmd::SetVolume(v));
                }
            });
            let mut p = private;
            if ui.checkbox(&mut p, "Gizli oturum (dinleme geçmişine yazılmaz)").changed() {
                self.engine.send(Cmd::SetPrivate(p));
            }
            ui.add_space(18.0);
            ui.label(RichText::new("Hakkında").font(bold(18.0)).color(self.text_color()));
            ui.label(format!("Soundify {}", env!("CARGO_PKG_VERSION")));
            let dir = crate::config_dir();
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Ayarlar ve veritabanı: {}", dir.display())).small().color(self.subtext()));
                if ui.small_button("Klasörü aç").clicked() {
                    open_folder(&dir);
                }
            });
        });
    }

    pub(crate) fn set_theme(&mut self, i: usize) {
        if i < self.themes.len() && i != self.theme {
            self.theme = i;
            self.applied_accent = None; // sync_skin bir sonraki karede yeni temayı uygular
            let _ = std::fs::write(crate::config_dir().join("theme"), &self.themes[i].name);
        }
    }
}

fn open_folder(dir: &std::path::Path) {
    let cmd = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(cmd).arg(dir).spawn();
}
