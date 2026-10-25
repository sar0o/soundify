//! Varsayılan "Gece" — design/refs/0-varsayilan.md'nin birebir karşılığı.
//! Kenar çubuğu (arama, ikon kutulu gezinme, LIBRARY, PLAYLISTS), dairesel geri/ileri,
//! sağ üstte kilit/arkadaş/profil, "Senin için" büyük kartları, "Kısayollar", yüzen
//! "Etkinlik" paneli (arkadaşlar + geçmiş), üst kenarı ilerleme çizgisi olan alt oynatıcı.

use eframe::egui::{self, Align2, Color32, FontId, Rect, Vec2, pos2, vec2};

use super::PopStyle;

use crate::{
    engine::Cmd,
    fonts::bold,
    icons::{self, Icon},
    model::{ListId, Source},
    ui::{
        App, Route,
        chrome::LIGHTS,
        data::{fmt_ago, greeting},
        widgets::{self, circle_button, click, icon_box, text, text_spaced},
    },
};

const SIDEBAR_W: f32 = 290.0;
const PLAYER_H: f32 = 96.0;
const ACTIVITY_W: f32 = 340.0;
/// Etkinlik paneli bu genişlikten dar içerik alanında gösterilmez (açılır pencereye düşer).
const PANEL_MIN_MAIN: f32 = 960.0;

const BG: Color32 = Color32::from_rgb(11, 11, 12);
const SIDEBAR: Color32 = Color32::from_rgb(18, 18, 18);
const CARD: Color32 = Color32::from_rgb(22, 22, 22);
const ITEM: Color32 = Color32::from_rgb(28, 28, 28);
const BOX: Color32 = Color32::from_rgb(38, 38, 38);
const SEL: Color32 = Color32::from_rgb(31, 31, 31);
const CIRCLE: Color32 = Color32::from_rgb(26, 26, 26);
const WHITE: Color32 = Color32::WHITE;
const GRAY: Color32 = Color32::from_rgb(154, 154, 154);
const LABEL: Color32 = Color32::from_rgb(139, 139, 139);

impl App {
    pub(crate) fn layout_gece(&mut self, ui: &mut egui::Ui, screen: Rect) {
        let green = self.accent();
        ui.painter().rect_filled(screen, 0.0, BG);
        let side = Rect::from_min_max(screen.min, pos2(screen.left() + SIDEBAR_W, screen.bottom()));
        let main = Rect::from_min_max(pos2(side.right(), screen.top()), pos2(screen.right(), screen.bottom() - PLAYER_H));
        let player = Rect::from_min_max(pos2(side.right(), main.bottom()), screen.max);

        // Pencereyi üst şeritten sürükle (düğmeler bu şeridin üstüne çizildiği için tıklamayı alır).
        self.drag_strip(ui, Rect::from_min_max(screen.min, pos2(screen.right(), screen.top() + 22.0)));
        self.drag_strip(ui, Rect::from_min_max(main.min, pos2(main.right() - 220.0, main.top() + 72.0)));

        self.gece_sidebar(ui, side);
        self.gece_topbar(ui, main);
        let show_panel = self.show_activity && main.width() > PANEL_MIN_MAIN;
        let content = Rect::from_min_max(main.min + vec2(28.0, 92.0), pos2(main.right(), main.bottom()));
        if self.nav.cur == Route::Home {
            self.gece_home(ui, content, show_panel);
        } else {
            let right = if show_panel { main.right() - ACTIVITY_W - 24.0 } else { main.right() - 28.0 };
            self.content(ui, Rect::from_min_max(content.min, pos2(right, content.bottom())));
        }
        if show_panel {
            let panel = Rect::from_min_max(pos2(main.right() - ACTIVITY_W - 12.0, main.top() + 96.0), pos2(main.right() - 12.0, main.bottom() - 14.0));
            self.gece_activity(ui, panel, green);
        }
        self.gece_player(ui, player, green);
        self.window_buttons(ui, screen.right_top(), GRAY);
    }

    fn gece_sidebar(&mut self, ui: &mut egui::Ui, side: Rect) {
        ui.painter().rect_filled(side, 0.0, SIDEBAR);
        let x = side.left() + 28.0;
        let w = side.width() - 56.0;
        let mut y = side.top() + LIGHTS.y.max(14.0) + 16.0;
        // 680 px'te sıkı, 900 px ve üstünde spec'teki boşluklar.
        let k = ((side.height() - 680.0) / 220.0).clamp(0.0, 1.0);
        let lerp = |a: f32, b: f32| a + (b - a) * k;

        let search = Rect::from_min_size(pos2(x, y), vec2(w, 44.0));
        self.search_field(ui, search, "Ara", Color32::from_rgb(23, 23, 23), WHITE, GRAY, 12.0, FontId::proportional(15.5));
        y = search.bottom() + lerp(12.0, 22.0);

        let cur = self.nav.cur.clone();
        let mut go = None;
        for (route, icon, label) in [
            (Route::Home, Icon::Home, "Ana sayfa"),
            (Route::Library, Icon::Browse, "Göz at"),
            (Route::List(ListId::Radio), Icon::Radio, "Radyo"),
        ] {
            let row = Rect::from_min_size(pos2(side.left() + 16.0, y), vec2(side.width() - 32.0, lerp(44.0, 54.0)));
            let sel = cur == route;
            if self.gece_nav_row(ui, row, icon, label, sel) {
                go = Some(route);
            }
            y += lerp(46.0, 58.0);
        }
        y += lerp(8.0, 18.0);
        text_spaced(ui, pos2(x, y), Align2::LEFT_TOP, "KÜTÜPHANE", FontId::proportional(12.0), LABEL, 2.2);
        y += lerp(22.0, 28.0);
        for (route, icon, label) in [
            (Route::MadeForYou, Icon::Waveform, "Senin için"),
            (Route::List(ListId::Recent), Icon::Clock, "Son çalınanlar"),
            (Route::List(ListId::Liked(Source::Spotify)), Icon::HeartFill, "Beğenilen şarkılar"),
            (Route::List(ListId::Liked(Source::SoundCloud)), Icon::HeartFill, "SoundCloud beğenileri"),
            (Route::Albums, Icon::Disc, "Albümler"),
        ] {
            let row = Rect::from_min_size(pos2(side.left() + 16.0, y), vec2(side.width() - 32.0, lerp(42.0, 52.0)));
            if self.gece_nav_row(ui, row, icon, label, cur == route) {
                go = Some(route);
            }
            y += lerp(44.0, 56.0);
        }
        y += lerp(8.0, 16.0);
        text_spaced(ui, pos2(x, y), Align2::LEFT_TOP, "PLAYLISTS", FontId::proportional(12.0), LABEL, 2.2);
        y += lerp(20.0, 24.0);

        // Playlist'ler: nota ikonlu satırlar, kendi içinde kayar.
        let list_rect = Rect::from_min_max(pos2(side.left() + 16.0, y), pos2(side.right() - 8.0, side.bottom() - 12.0));
        let locals = self.locals();
        let playlists = self.playlists();
        let rows: Vec<(ListId, String, Icon)> = locals
            .iter()
            .map(|p| (ListId::Local(p.id), p.name.clone(), Icon::Layers))
            .chain(playlists.iter().map(|p| (ListId::Playlist(p.source, p.id.clone()), p.name.clone(), Icon::Note)))
            .collect();
        let clicked = widgets::vscroll(ui, list_rect, "gece-playlistler", |ui| {
            let mut clicked = None;
            for (i, (id, name, icon)) in rows.iter().enumerate() {
                let (r, resp) = widgets::alloc(ui, vec2(list_rect.width() - 8.0, 46.0));
                let sel = cur == Route::List(id.clone());
                if sel || resp.hovered() {
                    ui.painter().rect_filled(r, 12.0, if sel { SEL } else { widgets::with_alpha(SEL, 160) });
                }
                icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 24.0, r.center().y), Vec2::splat(20.0)), *icon, GRAY);
                text(ui, pos2(r.left() + 52.0, r.center().y), Align2::LEFT_CENTER, name, FontId::proportional(16.0), WHITE, r.width() - 60.0);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clicked = Some(i);
                }
            }
            clicked
        });
        if let Some(i) = clicked {
            go = Some(Route::List(rows[i].0.clone()));
        }
        if let Some(r) = go {
            self.go(r);
        }
    }

    /// Kenar çubuğu satırı: seçiliyken koyu zemin ve kutusuz beyaz ikon, değilken kutulu ikon.
    fn gece_nav_row(&self, ui: &egui::Ui, row: Rect, icon: Icon, label: &str, selected: bool) -> bool {
        let resp = click(ui, row, ("gece-nav", label));
        if selected {
            ui.painter().rect_filled(row, 14.0, SEL);
        } else if resp.hovered() {
            ui.painter().rect_filled(row, 14.0, widgets::with_alpha(SEL, 140));
        }
        let ib = Rect::from_center_size(pos2(row.left() + 32.0, row.center().y), Vec2::splat(38.0));
        if selected {
            icons::paint(ui.painter(), Rect::from_center_size(ib.center(), Vec2::splat(26.0)), icon, WHITE);
        } else {
            icon_box(ui, ib, icon, BOX, Color32::from_rgb(200, 200, 200), 10.0);
        }
        let font = if selected { bold(16.5) } else { FontId::proportional(16.5) };
        text(ui, pos2(row.left() + 66.0, row.center().y), Align2::LEFT_CENTER, label, font, WHITE, row.width() - 72.0);
        resp.clicked()
    }

    fn gece_topbar(&mut self, ui: &mut egui::Ui, main: Rect) {
        let y = main.top() + 24.0;
        let back = Rect::from_min_size(pos2(main.left() + 28.0, y), Vec2::splat(48.0));
        let fwd = Rect::from_min_size(pos2(back.right() + 12.0, y), Vec2::splat(48.0));
        let fg = |on: bool| if on { Color32::from_rgb(200, 200, 200) } else { Color32::from_rgb(90, 90, 90) };
        if circle_button(ui, back, "gece-geri", Icon::Back, CIRCLE, fg(self.nav.can_back())).clicked() {
            self.nav.back();
        }
        if circle_button(ui, fwd, "gece-ileri", Icon::Forward, CIRCLE, fg(self.nav.can_forward())).clicked() {
            self.nav.forward();
        }
        let right = main.right() - (if cfg!(target_os = "macos") { 28.0 } else { 150.0 });
        let avatar = Rect::from_min_size(pos2(right - 48.0, y), Vec2::splat(48.0));
        let gear = Rect::from_min_size(pos2(avatar.left() - 62.0, y), Vec2::splat(48.0));
        let on_settings = self.nav.cur == Route::Settings;
        if circle_button(ui, gear, "gece-ayar", Icon::Settings, CIRCLE, if on_settings { WHITE } else { Color32::from_rgb(220, 220, 220) }).on_hover_text("Ayarlar").clicked() {
            self.go(Route::Settings);
        }
        let friends = Rect::from_min_size(pos2(gear.left() - 62.0, y), Vec2::splat(48.0));
        let lock = Rect::from_min_size(pos2(friends.left() - 62.0, y), Vec2::splat(48.0));
        let private = self.engine.state.lock().unwrap().private_session;
        let l = circle_button(ui, lock, "gece-kilit", if private { Icon::Lock } else { Icon::Unlock }, CIRCLE, if private { self.accent() } else { Color32::from_rgb(220, 220, 220) })
            .on_hover_text(if private { "Gizli oturum açık: dinlediklerin geçmişe yazılmıyor" } else { "Gizli oturum" });
        if l.clicked() {
            self.engine.send(Cmd::SetPrivate(!private));
        }
        // Panel yalnız geniş pencerede sığıyor; darken düğme açılır pencereyi açar.
        let wide = main.width() > PANEL_MIN_MAIN;
        let on = if wide { self.show_activity } else { self.friends_pop };
        let f = circle_button(ui, friends, "gece-arkadas", Icon::Friends, CIRCLE, if on { WHITE } else { GRAY }).on_hover_text("Arkadaş etkinliği");
        if f.clicked() {
            if wide {
                self.show_activity = !self.show_activity;
            } else {
                self.friends_pop = !self.friends_pop;
            }
        }
        if !wide {
            self.friends_popover(ui, friends, PopStyle { bg: Color32::from_rgb(24, 24, 24), fg: WHITE, sub: GRAY, accent: self.accent(), hover: ITEM });
        }
        let (_, img) = self.profile();
        ui.painter().circle_filled(avatar.center(), 24.0, CIRCLE);
        self.avatar(ui, img.as_deref(), avatar.center(), 19.0, BOX);
        if img.is_none() {
            icons::paint(ui.painter(), Rect::from_center_size(avatar.center(), Vec2::splat(22.0)), Icon::User, GRAY);
        }
        if click(ui, avatar, "gece-profil").on_hover_text("Profil ve istatistikler").clicked() {
            self.go(Route::Stats);
        }
    }

    fn gece_home(&mut self, ui: &mut egui::Ui, content: Rect, panel: bool) {
        let width = content.width();
        let right_pad = if panel { 0.0 } else { 28.0 };
        let mfy = self.made_for_you();
        let (recent, _, _) = self.tracks_of(&ListId::Recent);
        let (top, _, _) = self.tracks_of(&ListId::Top);
        widgets::vscroll(ui, content, "gece-ana", |ui| {
            let w = width - right_pad;
            let (h, _) = widgets::alloc(ui, vec2(w, 44.0));
            text(ui, h.left_center(), Align2::LEFT_CENTER, "Senin için", bold(27.0), WHITE, w);

            // Büyük kartlar: kapak üstünde iki satırlık dev başlık, altında ad + açıklama.
            let (row, _) = widgets::alloc(ui, vec2(w, 430.0));
            let mut open = None;
            widgets::hscroll(ui, row, "gece-kartlar", |ui| {
                for (i, p) in mfy.iter().enumerate() {
                    let (r, resp) = widgets::alloc(ui, vec2(340.0, 420.0));
                    ui.add_space(24.0);
                    ui.painter().rect_filled(r, 22.0, if resp.hovered() { widgets::lighten(CARD, 0.04) } else { CARD });
                    let cover = Rect::from_min_size(r.min + vec2(8.0, 8.0), Vec2::splat(324.0));
                    if p.image.is_none() && p.source == Source::Spotify {
                        self.request_art(&p.id);
                    }
                    self.image(ui, p.image.as_deref(), cover, 16.0, self.source_color(p.source).gamma_multiply(0.6));
                    // Başlık okunsun diye kapağın alt yarısı karartılır.
                    let shade = Rect::from_min_max(pos2(cover.left(), cover.center().y), cover.max);
                    widgets::vgradient(ui, shade.shrink2(vec2(0.0, 0.0)), Color32::TRANSPARENT, Color32::from_black_alpha(150));
                    ui.painter().rect_stroke(cover, 16.0, egui::Stroke::new(3.0, CARD), egui::StrokeKind::Outside);
                    // Kaynak rozeti
                    let badge = cover.min + vec2(24.0, 24.0);
                    ui.painter().circle_filled(badge, 13.0, WHITE);
                    ui.painter().circle_filled(badge, 6.0, self.source_color(p.source));
                    widgets::text_wrapped(ui, pos2(cover.left() + 30.0, cover.bottom() - 110.0), &p.name, bold(34.0), WHITE, cover.width() - 60.0, 2);
                    text(ui, pos2(r.left() + 22.0, cover.bottom() + 22.0), Align2::LEFT_TOP, &p.name, FontId::proportional(17.0), WHITE, r.width() - 40.0);
                    let desc = if p.description.is_empty() { format!("{} · {} parça", p.source.label(), p.len) } else { p.description.clone() };
                    text(ui, pos2(r.left() + 22.0, cover.bottom() + 46.0), Align2::LEFT_TOP, &desc, FontId::proportional(16.0), GRAY, r.width() - 40.0);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        open = Some(i);
                    }
                }
            });
            if let Some(i) = open {
                self.go(Route::List(ListId::Playlist(mfy[i].source, mfy[i].id.clone())));
            }

            ui.add_space(26.0);
            let (h, _) = widgets::alloc(ui, vec2(w, 44.0));
            text(ui, h.left_center(), Align2::LEFT_CENTER, "Kısayollar", bold(27.0), WHITE, w);
            // Son çalınan/en çok dinlenen parçaların kapakları (farklı albümler).
            let mut seen = std::collections::HashSet::new();
            let shortcuts: Vec<crate::model::Track> =
                recent.iter().chain(top.iter()).filter(|t| t.artwork.is_some() && seen.insert(t.album.clone() + &t.artist)).take(12).cloned().collect();
            let (row, _) = widgets::alloc(ui, vec2(w, 270.0));
            if shortcuts.is_empty() {
                text(ui, row.left_top() + vec2(0.0, 10.0), Align2::LEFT_TOP, "Dinledikçe sık açtıkların burada birikecek.", FontId::proportional(15.0), GRAY, w);
            }
            let mut play = None;
            widgets::hscroll(ui, row, "gece-kisayol", |ui| {
                for (i, t) in shortcuts.iter().enumerate() {
                    let (r, resp) = widgets::alloc(ui, vec2(250.0, 250.0));
                    ui.add_space(22.0);
                    ui.painter().rect_filled(r, 20.0, CARD);
                    self.image(ui, t.artwork.as_deref(), r.shrink(8.0), 14.0, BOX);
                    if resp.hovered() {
                        let p = Rect::from_min_size(r.right_bottom() - vec2(64.0, 64.0), Vec2::splat(48.0));
                        ui.painter().circle_filled(p.center(), 24.0, self.accent());
                        icons::paint(ui.painter(), Rect::from_center_size(p.center() + vec2(2.0, 0.0), Vec2::splat(18.0)), Icon::Play, Color32::BLACK);
                    }
                    let resp = resp.on_hover_text(format!("{} — {}", t.title, t.artist));
                    self.track_menu(&resp, t);
                    if resp.clicked() {
                        play = Some(i);
                    }
                }
            });
            if let Some(i) = play {
                self.play_tracks(shortcuts.clone(), i);
            }
            ui.add_space(30.0);
        });
    }

    fn gece_activity(&mut self, ui: &mut egui::Ui, panel: Rect, green: Color32) {
        // Panel içeriğin üstünde yüzüyor: zemini tıklamayı yutsun ki alttaki kart açılmasın.
        ui.interact(panel, ui.scope_id().with("gece-etkinlik-zemin"), egui::Sense::click());
        widgets::shadow(ui, panel, 24.0, 36, [0, 12], Color32::from_black_alpha(160));
        ui.painter().rect_filled(panel, 24.0, Color32::from_rgb(20, 20, 20));
        text(ui, panel.min + vec2(26.0, 36.0), Align2::LEFT_CENTER, "Etkinlik", bold(25.0), WHITE, panel.width());
        let friends = self.friends();
        let (recent, _, _) = self.tracks_of(&ListId::Recent);
        self.want_meta(recent.iter().take(20));
        let now_ms = chrono::Utc::now().timestamp_millis();
        let inner = Rect::from_min_max(panel.min + vec2(16.0, 76.0), panel.max - vec2(16.0, 16.0));
        let mut play_friend = None;
        let mut play_hist = None;
        widgets::vscroll(ui, inner, "gece-etkinlik", |ui| {
            let w = inner.width() - 4.0;
            if friends.is_empty() {
                let (r, _) = widgets::alloc(ui, vec2(w, 60.0));
                widgets::text_wrapped(ui, r.min + vec2(10.0, 6.0), "Arkadaşların bir şey dinlediğinde burada görünür.", FontId::proportional(14.0), GRAY, w - 20.0, 2);
            }
            for (i, f) in friends.iter().take(8).enumerate() {
                let (r, resp) = widgets::alloc(ui, vec2(w, 104.0));
                ui.add_space(14.0);
                ui.painter().rect_filled(r, 18.0, if resp.hovered() { widgets::lighten(ITEM, 0.04) } else { ITEM });
                let c = pos2(r.left() + 52.0, r.center().y);
                let live = now_ms - f.at < 10 * 60 * 1000;
                ui.painter().circle_stroke(c, 35.0, egui::Stroke::new(2.5, widgets::with_alpha(green, 50)));
                widgets::ring(ui, c, 35.0, if live { 0.72 } else { 0.25 }, green, 2.5);
                self.avatar(ui, f.image.as_deref().or(f.cover.as_deref()), c, 30.0, BOX);
                let tx = r.left() + 100.0;
                let tw = r.width() - 100.0 - if live { 52.0 } else { 86.0 };
                text(ui, pos2(tx, r.top() + 22.0), Align2::LEFT_TOP, &f.track, bold(16.5), WHITE, tw);
                text(ui, pos2(tx, r.top() + 44.0), Align2::LEFT_TOP, &f.artist, FontId::proportional(15.5), GRAY, tw);
                icons::paint(ui.painter(), Rect::from_center_size(pos2(tx + 8.0, r.top() + 77.0), Vec2::splat(14.0)), Icon::Disc, GRAY);
                text(ui, pos2(tx + 22.0, r.top() + 77.0), Align2::LEFT_CENTER, &format!("{} · {}", f.name, f.context), FontId::proportional(13.5), GRAY, tw - 22.0);
                let eq = Rect::from_center_size(pos2(r.right() - 28.0, r.center().y), vec2(14.0, 14.0));
                if live {
                    widgets::eq_bars(ui, eq, green, true);
                } else {
                    text(ui, pos2(r.right() - 16.0, r.top() + 22.0), Align2::RIGHT_TOP, &fmt_ago(f.at), FontId::proportional(12.0), GRAY, 80.0);
                }
                if resp.on_hover_text("Bu parçayı çal").clicked() {
                    play_friend = Some(i);
                }
            }
            ui.add_space(10.0);
            let (h, _) = widgets::alloc(ui, vec2(w, 40.0));
            text(ui, h.left_center(), Align2::LEFT_CENTER, "Geçmiş", bold(20.0), WHITE, w);
            if recent.is_empty() {
                let (r, _) = widgets::alloc(ui, vec2(w, 40.0));
                text(ui, r.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, "Henüz bir şey çalmadın.", FontId::proportional(14.0), GRAY, w);
            }
            for (i, t) in recent.iter().take(20).enumerate() {
                let (r, resp) = widgets::alloc(ui, vec2(w, 104.0));
                ui.add_space(14.0);
                ui.painter().rect_filled(r, 18.0, if resp.hovered() { widgets::lighten(ITEM, 0.04) } else { ITEM });
                let c = pos2(r.left() + 52.0, r.center().y);
                ui.painter().circle_filled(c, 33.0, BOX);
                self.avatar(ui, t.artwork.as_deref(), c, 30.0, BOX);
                let tx = r.left() + 100.0;
                let tw = r.width() - 116.0;
                text(ui, pos2(tx, r.top() + 22.0), Align2::LEFT_TOP, if t.is_loaded() { &t.title } else { "…" }, bold(16.5), WHITE, tw);
                text(ui, pos2(tx, r.top() + 44.0), Align2::LEFT_TOP, &t.artist, FontId::proportional(15.5), GRAY, tw);
                icons::paint(ui.painter(), Rect::from_center_size(pos2(tx + 8.0, r.top() + 77.0), Vec2::splat(14.0)), Icon::Note, GRAY);
                let ctx = if t.album.is_empty() { t.source.label().to_string() } else { t.album.clone() };
                text(ui, pos2(tx + 22.0, r.top() + 77.0), Align2::LEFT_CENTER, &ctx, FontId::proportional(13.5), GRAY, tw - 22.0);
                self.track_menu(&resp, t);
                if resp.clicked() {
                    play_hist = Some(i);
                }
            }
        });
        if let Some(i) = play_friend {
            self.play_friend(&friends[i]);
        }
        if let Some(i) = play_hist {
            self.play_tracks(recent.clone(), i);
        }
    }

    fn gece_player(&mut self, ui: &mut egui::Ui, bar: Rect, green: Color32) {
        widgets::vgradient(ui, bar, Color32::from_rgb(22, 22, 22), Color32::from_rgb(28, 28, 28));
        let now = self.now();
        // Üst kenar: ilerleme çizgisi (tıkla/sürükle = atla).
        let line = Rect::from_min_size(bar.min, vec2(bar.width(), 4.0));
        self.seek_bar(ui, line, "gece-ilerleme", &now, Color32::from_rgb(48, 48, 48), green, None, 4.0);
        let cy = bar.center().y + 2.0;
        let c = bar.center().x;
        let gap = (bar.width() * 0.1).clamp(62.0, 78.0);
        let rew = Rect::from_center_size(pos2(c - gap, cy), Vec2::splat(34.0));
        if let Some(t) = &now.track {
            let cover = Rect::from_center_size(pos2(bar.left() + 24.0 + 34.0, cy), Vec2::splat(64.0));
            self.image(ui, now.art.as_deref(), cover, 8.0, BOX);
            if click(ui, cover, "gece-kapak").on_hover_text("Şimdi çalıyor").clicked() {
                self.go(Route::NowPlaying);
            }
            let tx = cover.right() + 14.0;
            // Kalp için 60 px bırak; dar pencerede başlık kısalır.
            let tw = (rew.left() - tx - 72.0).clamp(60.0, 200.0);
            let tw1 = text(ui, pos2(tx, cy - 2.0), Align2::LEFT_BOTTOM, if t.is_loaded() { &t.title } else { "…" }, FontId::proportional(17.0), WHITE, tw);
            let tw2 = text(ui, pos2(tx, cy + 2.0), Align2::LEFT_TOP, &t.artist, FontId::proportional(16.0), Color32::from_rgb(200, 200, 200), tw);
            let ar = Rect::from_min_size(pos2(tx, cy + 2.0), vec2(tw2, 20.0));
            let a = click(ui, ar, "gece-sanatci").on_hover_text("Sanatçı sayfası");
            if a.hovered() {
                ui.painter().line_segment([ar.left_bottom(), ar.right_bottom()], egui::Stroke::new(1.0, Color32::from_rgb(200, 200, 200)));
            }
            if a.clicked() {
                self.go(Route::Artist(t.artist_key()));
            }
            let heart = Rect::from_center_size(pos2(tx + tw1.max(tw2) + 30.0, cy), Vec2::splat(26.0));
            let h = icons::button_at(ui, heart, "gece-kalp", if now.liked { Icon::HeartFill } else { Icon::Heart }, if now.liked { green } else { Color32::from_rgb(110, 110, 110) }, None);
            if h.clicked() {
                self.engine.send(Cmd::ToggleLike(t.clone()));
            }
        }
        let play = Rect::from_center_size(pos2(c, cy), Vec2::splat(42.0));
        let ff = Rect::from_center_size(pos2(c + gap, cy), Vec2::splat(34.0));
        if icons::button_at(ui, rew, "gece-onceki", Icon::Rewind, Color32::from_rgb(220, 220, 220), None).clicked() {
            self.engine.send(Cmd::Prev);
        }
        let pi = if now.buffering { Icon::Wait } else if now.playing { Icon::Pause } else { Icon::Play };
        if icons::button_at(ui, play, "gece-oynat", pi, WHITE, None).clicked() {
            self.engine.send(Cmd::TogglePlay);
        }
        if icons::button_at(ui, ff, "gece-sonraki", Icon::FastForward, Color32::from_rgb(220, 220, 220), None).clicked() {
            self.engine.send(Cmd::Next);
        }
        // Sağ: cihazlar (kuyruk), ses, yeşil hap kaydırıcı.
        let pill = Rect::from_min_size(pos2(bar.right() - 64.0 - 132.0, cy - 17.0), vec2(132.0, 34.0));
        if let Some(v) = widgets::pill_slider(ui, pill, "gece-ses", now.volume, Color32::from_rgb(52, 52, 52), green, WHITE) {
            self.muted_from = None;
            self.engine.send(Cmd::SetVolume(v));
        }
        let vol = Rect::from_center_size(pos2(pill.left() - 34.0, cy), Vec2::splat(28.0));
        if icons::button_at(ui, vol, "gece-sessiz", if now.volume == 0.0 { Icon::Mute } else { Icon::Volume }, Color32::from_rgb(210, 210, 210), None).clicked() {
            self.toggle_mute(now.volume);
        }
        let dev = Rect::from_center_size(pos2(vol.left() - 38.0, cy), Vec2::splat(28.0));
        let qd = icons::button_at(ui, dev, "gece-cihaz", Icon::Devices, if self.nav.cur == Route::Queue { green } else { Color32::from_rgb(210, 210, 210) }, None)
            .on_hover_text("Kuyruk");
        if qd.clicked() {
            if self.nav.cur == Route::Queue { self.nav.back(); } else { self.go(Route::Queue); }
        }
        let _ = greeting;
    }
}
