//! "Cam" — design/refs/3-visionos-cam.webp'nin birebir karşılığı (visionOS tarzı).
//! Arka planda çalan parçanın keskin kapağı; üstünde buzlu cam paneller (aynı görüntünün
//! bulanık kopyası panelin konumundan örneklenir). Solda yüzen ikon hapı, ortada büyük cam
//! pencere (gezinme + koleksiyonlar, karşılama + arama, trend kartları, sanatçı daireleri,
//! son çalınanlar, sağda Now Playing + Queue), altta yüzen hap oynatıcı.

use eframe::egui::{self, Align2, Color32, FontId, Mesh, Pos2, Rect, Stroke, Vec2, pos2, vec2};

use crate::{
    engine::Cmd,
    fonts::bold,
    icons::{self, Icon},
    model::{ListId, Source, fmt_duration},
    queue::Repeat,
    ui::{
        App, Route,
        widgets::{self, click, text},
    },
};

const WHITE: Color32 = Color32::WHITE;
const SUB: Color32 = Color32::from_rgb(214, 214, 222);

impl App {
    pub(crate) fn layout_glass(&mut self, ui: &mut egui::Ui, screen: Rect) {
        let now = self.now();
        // Arka plan: keskin kapak (yoksa sıcak gri tonlar), hafif karartma.
        widgets::vgradient(ui, screen, Color32::from_rgb(96, 90, 86), Color32::from_rgb(52, 48, 46));
        if now.art.is_some() {
            let url = now.art.clone();
            self.image(ui, url.as_deref(), screen, 0.0, Color32::from_rgb(70, 66, 62));
        }
        ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(46));

        let rail = Rect::from_center_size(pos2(screen.left() + 52.0, screen.center().y - 40.0), vec2(64.0, 360.0));
        let player = Rect::from_min_max(pos2(screen.left() + 150.0, screen.bottom() - 108.0), pos2(screen.right() - 90.0, screen.bottom() - 16.0));
        let win = Rect::from_min_max(pos2(screen.left() + 100.0, screen.top() + 30.0), pos2(screen.right() - 24.0, player.top() - 16.0));

        self.drag_strip(ui, Rect::from_min_max(screen.min, pos2(screen.right(), win.top() + 6.0)));
        self.glass_panel(ui, rail, 32.0, 0.20, screen);
        self.glass_rail(ui, rail);
        self.glass_panel(ui, win, 40.0, 0.16, screen);
        self.glass_window(ui, win, screen);
        self.glass_panel(ui, player, 49.0, 0.20, screen);
        self.glass_player(ui, player, screen);
        self.window_buttons(ui, screen.right_top(), WHITE);
    }

    /// Buzlu cam yüzey: arka planın bulanık hali bu dikdörtgenden örneklenir, üstüne beyaz
    /// tül ve ince parlak kenar. `light`: tülün yoğunluğu (0..1).
    fn glass_panel(&self, ui: &egui::Ui, rect: Rect, radius: f32, light: f32, screen: Rect) {
        widgets::shadow(ui, rect, radius, 40, [0, 18], Color32::from_black_alpha(60));
        if let Some(tex) = self.backdrop() {
            let full = Self::cover_uv(screen);
            let uv = |p: Pos2| {
                let t = (p - screen.min) / screen.size();
                full.lerp_inside(t)
            };
            textured_round_rect(ui.painter(), rect, radius, tex.id(), uv, Color32::WHITE);
            ui.painter().rect_filled(rect, radius, Color32::from_black_alpha(30));
        } else {
            ui.painter().rect_filled(rect, radius, Color32::from_rgba_unmultiplied(120, 116, 112, 150));
        }
        ui.painter().rect_filled(rect, radius, Color32::from_white_alpha((light * 255.0 * 0.42) as u8));
        ui.painter().rect_stroke(rect, radius, Stroke::new(1.2, Color32::from_white_alpha(46)), egui::StrokeKind::Inside);
    }

    /// Daha açık iç yüzey (seçili satır, Now Playing paneli, mini kart).
    fn glass_inner(&self, ui: &egui::Ui, rect: Rect, radius: f32, alpha: u8) {
        ui.painter().rect_filled(rect, radius, Color32::from_white_alpha(alpha));
    }

    fn glass_rail(&mut self, ui: &mut egui::Ui, rail: Rect) {
        let cur = self.nav.cur.clone();
        let items = [
            (Icon::Grid, Route::Home, "Ana sayfa"),
            (Icon::Search, Route::Search, "Ara"),
            (Icon::Bell, Route::Queue, "Kuyruk"),
            (Icon::Settings, Route::Settings, "Ayarlar"),
            (Icon::User, Route::Stats, "İstatistikler"),
        ];
        for (i, (icon, route, tip)) in items.iter().enumerate() {
            let c = pos2(rail.center().x, rail.top() + 44.0 + i as f32 * 68.0);
            let r = Rect::from_center_size(c, Vec2::splat(48.0));
            let resp = click(ui, r, ("cam-ray", i)).on_hover_text(*tip);
            if cur == *route || resp.hovered() {
                ui.painter().circle_filled(c, 24.0, Color32::from_white_alpha(if cur == *route { 60 } else { 30 }));
            }
            icons::paint(ui.painter(), Rect::from_center_size(c, Vec2::splat(26.0)), *icon, WHITE);
            if resp.clicked() {
                if *route == Route::Search {
                    self.search_focus = true;
                }
                self.go(route.clone());
            }
        }
    }

    fn glass_window(&mut self, ui: &mut egui::Ui, win: Rect, _screen: Rect) {
        let nav_w = (win.width() * 0.18).clamp(210.0, 260.0);
        let panel_w = (win.width() * 0.27).clamp(300.0, 380.0);
        let nav = Rect::from_min_max(win.min + vec2(20.0, 30.0), pos2(win.left() + nav_w, win.bottom() - 20.0));
        let right = Rect::from_min_max(pos2(win.right() - panel_w - 30.0, win.top() + 150.0), win.max - vec2(30.0, 30.0));
        let center = Rect::from_min_max(pos2(nav.right() + 36.0, win.top() + 30.0), pos2(right.left() - 30.0, win.bottom() - 20.0));

        self.glass_nav(ui, nav);
        // Üst: karşılama, arama, cast, avatar (merkez + sağ panelin üstü boyunca).
        let (name, img) = self.profile();
        text(ui, pos2(center.left(), win.top() + 50.0), Align2::LEFT_CENTER, &format!("Tekrar hoş geldin, {}!", name.split(' ').next().unwrap_or(&name)), bold(28.0), WHITE, center.width() * 0.5);
        let mfy = self.made_for_you().len();
        text(ui, pos2(center.left(), win.top() + 86.0), Align2::LEFT_CENTER, &format!("Senin için {mfy} liste hazır"), FontId::proportional(17.0), SUB, center.width() * 0.5);
        let avatar = pos2(win.right() - 62.0, win.top() + 62.0);
        ui.painter().circle_filled(avatar, 28.0, Color32::from_white_alpha(40));
        self.avatar(ui, img.as_deref(), avatar, 27.0, Color32::from_white_alpha(40));
        if click(ui, Rect::from_center_size(avatar, Vec2::splat(56.0)), "cam-avatar").on_hover_text("Ayarlar").clicked() {
            self.go(Route::Settings);
        }
        let cast = Rect::from_center_size(avatar - vec2(76.0, 0.0), Vec2::splat(56.0));
        let c = widgets::circle_button(ui, cast, "cam-cast", Icon::Cast, Color32::from_white_alpha(36), WHITE).on_hover_text("Şimdi çalıyor");
        if c.clicked() {
            self.go(Route::NowPlaying);
        }
        let sx = center.left() + center.width() * 0.52;
        let search = Rect::from_min_max(pos2(sx, win.top() + 40.0), pos2(cast.left() - 30.0, win.top() + 92.0));
        self.search_field(ui, search, "Başlık, sanatçı ya da albüm ara…", Color32::from_white_alpha(22), WHITE, SUB, 26.0, FontId::proportional(16.5));
        ui.painter().rect_stroke(search, 26.0, Stroke::new(1.0, Color32::from_white_alpha(40)), egui::StrokeKind::Inside);

        let body = Rect::from_min_max(pos2(center.left(), win.top() + 130.0), center.max);
        if self.nav.cur == Route::Home {
            self.glass_home(ui, body);
        } else {
            self.content(ui, body);
        }
        self.glass_now(ui, right);
    }

    fn glass_nav(&mut self, ui: &mut egui::Ui, nav: Rect) {
        let cur = self.nav.cur.clone();
        let mut y = nav.top();
        let mut go = None;
        for (route, icon, label) in [
            (Route::Home, Icon::Home, "Ana sayfa"),
            (Route::List(ListId::Liked(Source::Spotify)), Icon::Note, "Şarkılar"),
            (Route::Artists, Icon::Artist, "Sanatçılar"),
            (Route::Albums, Icon::Disc, "Albümler"),
            (Route::List(ListId::Liked(Source::SoundCloud)), Icon::Podcast, "SoundCloud"),
        ] {
            let row = Rect::from_min_size(pos2(nav.left(), y), vec2(nav.width(), 50.0));
            let resp = click(ui, row, ("cam-nav", label));
            if cur == route {
                self.glass_inner(ui, row, 14.0, 46);
            } else if resp.hovered() {
                self.glass_inner(ui, row, 14.0, 22);
            }
            icons::paint(ui.painter(), Rect::from_center_size(pos2(row.left() + 30.0, row.center().y), Vec2::splat(22.0)), icon, WHITE);
            text(ui, pos2(row.left() + 58.0, row.center().y), Align2::LEFT_CENTER, label, FontId::proportional(17.5), WHITE, row.width() - 60.0);
            if resp.clicked() {
                go = Some(route);
            }
            y += 58.0;
        }
        y += 14.0;
        ui.painter().line_segment([pos2(nav.left(), y), pos2(nav.right(), y)], Stroke::new(1.0, Color32::from_white_alpha(46)));
        y += 26.0;
        icons::paint(ui.painter(), Rect::from_center_size(pos2(nav.left() + 16.0, y + 10.0), Vec2::splat(20.0)), Icon::Layers, WHITE);
        text(ui, pos2(nav.left() + 40.0, y + 10.0), Align2::LEFT_CENTER, "Koleksiyonların", FontId::proportional(17.5), WHITE, nav.width());
        let plus = Rect::from_center_size(pos2(nav.right() - 14.0, y + 10.0), Vec2::splat(22.0));
        if icons::button_at(ui, plus, "cam-yeni", Icon::Plus, WHITE, None).on_hover_text("Yeni karışık playlist").clicked() {
            let n = self.locals().len() + 1;
            self.engine.send(Cmd::CreateLocal { name: format!("Karışık playlist {n}"), add: vec![] });
        }
        y += 34.0;
        // Koleksiyonlar: sık sanatçılar + karışık listeler + playlist'ler, görselli.
        let mut items: Vec<(Route, String, &'static str, Option<String>, bool)> = Vec::new();
        for a in self.top_artists().into_iter().take(3) {
            items.push((Route::Artist(a.key.clone()), a.name.clone(), "Sanatçı", a.image.clone(), true));
        }
        for p in self.locals() {
            items.push((Route::List(ListId::Local(p.id)), p.name.clone(), "Karışık playlist", None, false));
        }
        for p in self.playlists() {
            if p.image.is_none() && p.source == Source::Spotify {
                self.request_art(&p.id);
            }
            items.push((Route::List(ListId::Playlist(p.source, p.id.clone())), p.name.clone(), "Playlist", p.image.clone(), false));
        }
        let list = Rect::from_min_max(pos2(nav.left(), y), nav.max);
        let accent = self.accent();
        let clicked = widgets::vscroll(ui, list, "cam-koleksiyon", |ui| {
            let mut clicked = None;
            for (i, (_, name, kind, img, _)) in items.iter().enumerate() {
                let (r, resp) = widgets::alloc(ui, vec2(list.width() - 8.0, 70.0));
                if resp.hovered() {
                    ui.painter().rect_filled(r, 12.0, Color32::from_white_alpha(20));
                }
                let im = Rect::from_min_size(pos2(r.left() + 6.0, r.center().y - 24.0), Vec2::splat(48.0));
                self.image(ui, img.as_deref(), im, 8.0, accent.gamma_multiply(0.6));
                text(ui, pos2(im.right() + 16.0, r.center().y - 1.0), Align2::LEFT_BOTTOM, name, FontId::proportional(17.0), WHITE, r.width() - 76.0);
                text(ui, pos2(im.right() + 16.0, r.center().y + 3.0), Align2::LEFT_TOP, kind, FontId::proportional(14.5), SUB, r.width() - 76.0);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clicked = Some(i);
                }
            }
            clicked
        });
        if let Some(i) = clicked {
            go = Some(items[i].0.clone());
        }
        if let Some(r) = go {
            self.go(r);
        }
    }

    fn glass_home(&mut self, ui: &mut egui::Ui, body: Rect) {
        let mfy = self.made_for_you();
        let artists = self.top_artists();
        let (recent, _, _) = self.tracks_of(&ListId::Recent);
        let (liked, _, _) = self.tracks_of(&ListId::Liked(Source::Spotify));
        // "Bu hafta öne çıkanlar": son beğenilerin (yüklüyse) ya da senin için listeleri.
        let trending: Vec<crate::model::Track> = liked.iter().filter(|t| t.is_loaded()).take(10).cloned().collect();
        widgets::vscroll(ui, body, "cam-ana", |ui| {
            let w = body.width() - 6.0;
            let (h, _) = widgets::alloc(ui, vec2(w, 40.0));
            if widgets::section_header(ui, h, "cam-tumu-1", "Son beğendiklerin", FontId::proportional(21.0), WHITE, Some(("Tümünü gör", FontId::proportional(16.0), WHITE))) {
                self.go(Route::List(ListId::Liked(Source::Spotify)));
            }
            ui.add_space(10.0);
            let card = ((w - 2.0 * 18.0) / 3.0).clamp(160.0, 240.0);
            let (row, _) = widgets::alloc(ui, vec2(w, card * 1.06 + 4.0));
            let mut play = None;
            widgets::hscroll(ui, row, "cam-trend", |ui| {
                for (i, t) in trending.iter().enumerate() {
                    let (r, resp) = widgets::alloc(ui, vec2(card, card * 1.06));
                    ui.add_space(18.0);
                    widgets::shadow(ui, r, 14.0, 18, [0, 6], Color32::from_black_alpha(50));
                    self.image(ui, t.artwork.as_deref(), r, 14.0, Color32::from_white_alpha(40));
                    // Alt şerit: buzlu, üstünde başlık/sanatçı/süre.
                    let strip = Rect::from_min_max(pos2(r.left(), r.bottom() - 62.0), r.max);
                    widgets::vgradient(ui, strip, Color32::from_black_alpha(10), Color32::from_black_alpha(150));
                    text(ui, pos2(r.left() + 14.0, strip.top() + 22.0), Align2::LEFT_CENTER, &t.title, FontId::proportional(15.5), WHITE, r.width() - 70.0);
                    text(ui, pos2(r.left() + 14.0, strip.top() + 44.0), Align2::LEFT_CENTER, &t.artist, FontId::proportional(14.5), SUB, r.width() - 70.0);
                    text(ui, pos2(r.right() - 14.0, strip.top() + 44.0), Align2::RIGHT_CENTER, &fmt_duration(t.duration_ms), FontId::proportional(14.5), SUB, 60.0);
                    if resp.hovered() {
                        ui.painter().rect_stroke(r, 14.0, Stroke::new(2.0, Color32::from_white_alpha(120)), egui::StrokeKind::Inside);
                    }
                    self.track_menu(&resp, t);
                    if resp.clicked() {
                        play = Some(i);
                    }
                }
                if trending.is_empty() {
                    for (i, p) in mfy.iter().take(6).enumerate() {
                        let (r, resp) = widgets::alloc(ui, vec2(card, card * 1.06));
                        ui.add_space(18.0);
                        self.image(ui, p.image.as_deref(), r, 14.0, Color32::from_white_alpha(40));
                        text(ui, pos2(r.left() + 14.0, r.bottom() - 30.0), Align2::LEFT_CENTER, &p.name, FontId::proportional(15.5), WHITE, r.width() - 28.0);
                        if resp.clicked() {
                            self.go(Route::List(ListId::Playlist(mfy[i].source, mfy[i].id.clone())));
                        }
                    }
                }
            });
            if let Some(i) = play {
                self.play_tracks(trending.clone(), i);
            }

            ui.add_space(24.0);
            let (h, _) = widgets::alloc(ui, vec2(w, 40.0));
            if widgets::section_header(ui, h, "cam-tumu-2", "Sık dinlediğin sanatçılar", FontId::proportional(21.0), WHITE, Some(("Tümünü gör", FontId::proportional(16.0), WHITE))) {
                self.go(Route::Artists);
            }
            ui.add_space(12.0);
            let d = ((w - 4.0 * 20.0) / 5.0).clamp(96.0, 130.0);
            let (row, _) = widgets::alloc(ui, vec2(w, d + 40.0));
            let mut open = None;
            widgets::hscroll(ui, row, "cam-sanatci", |ui| {
                for (i, a) in artists.iter().enumerate() {
                    let (r, resp) = widgets::alloc(ui, vec2(d, d + 36.0));
                    ui.add_space(20.0);
                    let c = pos2(r.center().x, r.top() + d / 2.0);
                    self.avatar(ui, a.image.as_deref(), c, d / 2.0, Color32::from_white_alpha(40));
                    if resp.hovered() {
                        ui.painter().circle_stroke(c, d / 2.0, Stroke::new(2.0, Color32::from_white_alpha(140)));
                    }
                    text(ui, pos2(c.x, r.bottom() - 10.0), Align2::CENTER_CENTER, &a.name, FontId::proportional(16.0), WHITE, d + 10.0);
                    if resp.clicked() {
                        open = Some(i);
                    }
                }
            });
            if let Some(i) = open {
                self.go(Route::Artist(artists[i].key.clone()));
            }

            ui.add_space(24.0);
            let (h, _) = widgets::alloc(ui, vec2(w, 40.0));
            if widgets::section_header(ui, h, "cam-tumu-3", "Son çalınanlar", FontId::proportional(21.0), WHITE, Some(("Tümünü gör", FontId::proportional(16.0), WHITE))) {
                self.go(Route::List(ListId::Recent));
            }
            let mut play = None;
            for (i, t) in recent.iter().take(8).enumerate() {
                let (r, resp) = widgets::alloc(ui, vec2(w, 74.0));
                if resp.hovered() {
                    ui.painter().rect_filled(r, 10.0, Color32::from_white_alpha(16));
                }
                let im = Rect::from_min_size(pos2(r.left(), r.center().y - 24.0), Vec2::splat(48.0));
                self.image(ui, t.artwork.as_deref(), im, 4.0, Color32::from_white_alpha(40));
                text(ui, pos2(im.right() + 30.0, r.center().y - 1.0), Align2::LEFT_BOTTOM, if t.is_loaded() { &t.title } else { "…" }, FontId::proportional(17.0), WHITE, w * 0.5);
                text(ui, pos2(im.right() + 30.0, r.center().y + 3.0), Align2::LEFT_TOP, &t.artist, FontId::proportional(15.0), SUB, w * 0.5);
                text(ui, pos2(r.left() + w * 0.72, r.center().y), Align2::LEFT_CENTER, &fmt_duration(t.duration_ms), FontId::proportional(16.0), SUB, 60.0);
                let pc = pos2(r.right() - 22.0, r.center().y);
                ui.painter().circle_filled(pc, 15.0, Color32::from_white_alpha(if resp.hovered() { 230 } else { 200 }));
                icons::paint(ui.painter(), Rect::from_center_size(pc + vec2(1.0, 0.0), Vec2::splat(11.0)), Icon::Play, Color32::from_rgb(70, 70, 76));
                if i + 1 < recent.len().min(8) {
                    ui.painter().line_segment([pos2(r.left(), r.bottom()), pos2(r.right(), r.bottom())], Stroke::new(1.0, Color32::from_white_alpha(30)));
                }
                self.track_menu(&resp, t);
                if resp.clicked() {
                    play = Some(i);
                }
            }
            if recent.is_empty() {
                let (r, _) = widgets::alloc(ui, vec2(w, 40.0));
                text(ui, r.left_center(), Align2::LEFT_CENTER, "Henüz bir şey çalmadın.", FontId::proportional(15.0), SUB, w);
            }
            if let Some(i) = play {
                self.play_tracks(recent.clone(), i);
            }
            ui.add_space(16.0);
        });
    }

    fn glass_now(&mut self, ui: &mut egui::Ui, panel: Rect) {
        self.glass_inner(ui, panel, 26.0, 26);
        let now = self.now();
        let x = panel.left() + 24.0;
        let w = panel.width() - 48.0;
        icons::paint(ui.painter(), Rect::from_center_size(pos2(x + 12.0, panel.top() + 42.0), Vec2::splat(22.0)), Icon::Waveform, WHITE);
        text(ui, pos2(x + 40.0, panel.top() + 42.0), Align2::LEFT_CENTER, "Şimdi çalıyor", FontId::proportional(20.0), WHITE, w);
        let cover = Rect::from_min_size(pos2(x, panel.top() + 80.0), vec2(w, (w * 0.82).min(panel.height() * 0.38)));
        self.image(ui, now.art.as_deref(), cover, 16.0, Color32::from_white_alpha(30));
        if click(ui, cover, "cam-np-kapak").clicked() {
            self.go(Route::NowPlaying);
        }
        let mut y = cover.bottom() + 34.0;
        match &now.track {
            Some(t) => {
                text(ui, pos2(x, y), Align2::LEFT_CENTER, if t.is_loaded() { &t.title } else { "…" }, FontId::proportional(20.0), WHITE, w - 40.0);
                text(ui, pos2(x, y + 34.0), Align2::LEFT_CENTER, &t.artist, FontId::proportional(17.0), SUB, w - 40.0);
                let q = Rect::from_center_size(pos2(panel.right() - 40.0, y + 6.0), Vec2::splat(26.0));
                if icons::button_at(ui, q, "cam-np-kuyruk", Icon::Playlist, WHITE, None).on_hover_text("Kuyruk").clicked() {
                    self.go(Route::Queue);
                }
            }
            None => {
                text(ui, pos2(x, y), Align2::LEFT_CENTER, "Bir şey çalmıyor", FontId::proportional(20.0), SUB, w);
            }
        }
        y += 70.0;
        ui.painter().line_segment([pos2(x, y), pos2(x + w, y)], Stroke::new(1.0, Color32::from_white_alpha(40)));
        y += 34.0;
        text(ui, pos2(x, y), Align2::LEFT_CENTER, "Sıradakiler", FontId::proportional(20.0), WHITE, w);
        let upcoming: Vec<(usize, crate::model::Track)> = {
            let st = self.engine.state.lock().unwrap();
            st.queue.upcoming(30).map(|(p, t)| (p, t.clone())).collect()
        };
        let list = Rect::from_min_max(pos2(x, y + 24.0), panel.max - vec2(14.0, 14.0));
        let jump = widgets::vscroll(ui, list, "cam-sira", |ui| {
            let mut jump = None;
            for (pos, t) in &upcoming {
                let (r, resp) = widgets::alloc(ui, vec2(list.width() - 10.0, 72.0));
                let im = Rect::from_min_size(pos2(r.left(), r.center().y - 25.0), Vec2::splat(50.0));
                self.image(ui, t.artwork.as_deref(), im, 6.0, Color32::from_black_alpha(140));
                text(ui, pos2(im.right() + 26.0, r.center().y - 1.0), Align2::LEFT_BOTTOM, if t.is_loaded() { &t.title } else { "…" }, FontId::proportional(17.0), WHITE, r.width() - 130.0);
                text(ui, pos2(im.right() + 26.0, r.center().y + 3.0), Align2::LEFT_TOP, &t.artist, FontId::proportional(15.0), SUB, r.width() - 130.0);
                let pc = pos2(r.right() - 18.0, r.center().y);
                ui.painter().circle_filled(pc, 14.0, Color32::from_white_alpha(if resp.hovered() { 90 } else { 50 }));
                icons::paint(ui.painter(), Rect::from_center_size(pc + vec2(1.0, 0.0), Vec2::splat(10.0)), Icon::Play, WHITE);
                if resp.clicked() {
                    jump = Some(*pos);
                }
            }
            if upcoming.is_empty() {
                let (r, _) = widgets::alloc(ui, vec2(list.width() - 10.0, 40.0));
                text(ui, r.left_center(), Align2::LEFT_CENTER, "Kuyruk boş.", FontId::proportional(15.0), SUB, r.width());
            }
            jump
        });
        if let Some(p) = jump {
            self.engine.send(Cmd::JumpQueue(p));
        }
    }

    fn glass_player(&mut self, ui: &mut egui::Ui, bar: Rect, _screen: Rect) {
        let now = self.now();
        let cy = bar.center().y;
        // Sol: mini kart
        let mini = Rect::from_min_size(pos2(bar.left() + 22.0, cy - 30.0), vec2(220.0, 60.0));
        self.glass_inner(ui, mini, 14.0, 34);
        if let Some(t) = &now.track {
            let im = Rect::from_min_size(mini.min + vec2(10.0, 9.0), Vec2::splat(42.0));
            self.image(ui, now.art.as_deref(), im, 6.0, Color32::from_black_alpha(120));
            text(ui, pos2(im.right() + 14.0, cy - 1.0), Align2::LEFT_BOTTOM, if t.is_loaded() { &t.title } else { "…" }, FontId::proportional(17.0), WHITE, mini.width() - 76.0);
            text(ui, pos2(im.right() + 14.0, cy + 3.0), Align2::LEFT_TOP, &t.artist, FontId::proportional(14.5), SUB, mini.width() - 76.0);
        }
        // Orta: kontroller üstte, ilerleme altta.
        let c = bar.center().x - 30.0;
        let ky = cy - 14.0;
        let items = [(Icon::Shuffle, -110.0, 22.0, 0), (Icon::Prev, -58.0, 22.0, 1), (Icon::Next, 58.0, 22.0, 3), (if now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat }, 110.0, 22.0, 4)];
        for (icon, dx, size, id) in items {
            let on = (id == 0 && now.shuffle) || (id == 4 && now.repeat != Repeat::Off);
            let r = Rect::from_center_size(pos2(c + dx, ky), Vec2::splat(size));
            if icons::button_at(ui, r, ("cam-kontrol", id), icon, if on { self.accent() } else { WHITE }, None).clicked() {
                self.engine.send(match id {
                    0 => Cmd::ToggleShuffle,
                    1 => Cmd::Prev,
                    3 => Cmd::Next,
                    _ => Cmd::CycleRepeat,
                });
            }
        }
        let pr = Rect::from_center_size(pos2(c, ky), Vec2::splat(44.0));
        if icons::button_at(ui, pr, "cam-oynat", if now.playing { Icon::Pause } else { Icon::Play }, Color32::from_rgb(40, 40, 44), Some(WHITE)).clicked() {
            self.engine.send(Cmd::TogglePlay);
        }
        let py = cy + 26.0;
        let line = Rect::from_min_max(pos2(c - 270.0, py - 5.0), pos2(c + 270.0, py + 5.0));
        text(ui, pos2(line.left() - 14.0, py), Align2::RIGHT_CENTER, &fmt_duration(now.pos), FontId::proportional(15.0), WHITE, 60.0);
        text(ui, pos2(line.right() + 14.0, py), Align2::LEFT_CENTER, &fmt_duration(now.dur), FontId::proportional(15.0), WHITE, 60.0);
        if let Some(f) = widgets::slider(ui, line, "cam-ilerleme", now.frac(), Color32::from_white_alpha(60), WHITE, None, 3.0) {
            self.engine.send(Cmd::Seek((f as f64 * now.dur as f64) as u64));
        }
        // Sağ: hoparlör, ses, çizgi
        let vs = Rect::from_min_size(pos2(bar.right() - 92.0, cy - 6.0), vec2(56.0, 12.0));
        if let Some(v) = widgets::slider(ui, vs, "cam-ses-cizgi", now.volume, Color32::from_white_alpha(60), WHITE, None, 3.0) {
            self.muted_from = None;
            self.engine.send(Cmd::SetVolume(v));
        }
        let vol = Rect::from_center_size(pos2(vs.left() - 26.0, cy), Vec2::splat(24.0));
        if icons::button_at(ui, vol, "cam-ses", if now.volume == 0.0 { Icon::Mute } else { Icon::Volume }, WHITE, None).clicked() {
            self.toggle_mute(now.volume);
        }
        let sp = Rect::from_center_size(pos2(vol.left() - 30.0, cy), Vec2::splat(24.0));
        if icons::button_at(ui, sp, "cam-cihaz", Icon::Speaker, WHITE, None).on_hover_text("Kuyruk").clicked() {
            self.go(Route::Queue);
        }
        if let Some(t) = &now.track {
            let heart = Rect::from_center_size(pos2(sp.left() - 34.0, cy), Vec2::splat(24.0));
            if icons::button_at(ui, heart, "cam-kalp", if now.liked { Icon::HeartFill } else { Icon::Heart }, WHITE, None).clicked() {
                self.engine.send(Cmd::ToggleLike(t.clone()));
            }
        }
    }
}

/// Dokulu yuvarlak dikdörtgen: egui'nin doku dikdörtgenleri köşesiz; cam paneller için
/// köşe yaylarıyla bir yelpaze ağı kurup her köşeye kendi UV'sini veriyoruz.
fn textured_round_rect(p: &egui::Painter, rect: Rect, radius: f32, tex: egui::TextureId, uv: impl Fn(Pos2) -> Pos2, tint: Color32) {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let mut pts = Vec::new();
    let corners = [
        (pos2(rect.right() - r, rect.top() + r), -90.0f32),
        (pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (pos2(rect.left() + r, rect.bottom() - r), 90.0),
        (pos2(rect.left() + r, rect.top() + r), 180.0),
    ];
    for (c, start) in corners {
        for i in 0..=8 {
            let a = (start + 90.0 * i as f32 / 8.0).to_radians();
            pts.push(c + vec2(a.cos(), a.sin()) * r);
        }
    }
    let mut mesh = Mesh::with_texture(tex);
    let center = rect.center();
    mesh.vertices.push(egui::epaint::Vertex { pos: center, uv: uv(center), color: tint });
    for q in &pts {
        mesh.vertices.push(egui::epaint::Vertex { pos: *q, uv: uv(*q), color: tint });
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(egui::Shape::mesh(mesh));
}
