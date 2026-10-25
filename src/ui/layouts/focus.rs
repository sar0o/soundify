//! "Odak" — design/refs/5-odak.webp'nin masaüstü ekranı.
//! Tam ekran akışkan (mermerli) GL shader arka plan; solda geri oku + AKTİVİTE seçici;
//! sağ üstte keşfet / müzik / süre / profil; ortada "ODAKTA" ve dev sayaç; altta tekrar,
//! önceki / duraklat / sonraki; sağ altta haftalık seri ve pembe ses kaydırıcısı.
//!
//! Sayaç müziğe bağlı: müzik çalınca oturum başlar ve akar, duraklayınca durur; süre
//! dolunca müzik duraklar ve hafta seriye işlenir. Süre 0 = sonsuz (ileri sayar).

use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use chrono::Datelike;
use eframe::{
    egui::{self, Align2, Color32, FontId, Rect, Stroke, Vec2, pos2, vec2},
    egui_glow,
    glow::{self, HasContext},
};

use crate::{
    engine::Cmd,
    fonts::bold,
    icons::{self, Icon},
    model::{ListId, Source},
    queue::Repeat,
    ui::{
        App, Route,
        chrome::LIGHTS,
        widgets::{self, click, text, text_spaced},
    },
};

const PINK: Color32 = Color32::from_rgb(240, 82, 124);
const SOFT: Color32 = Color32::from_rgb(214, 206, 222);
const PANEL: Color32 = Color32::from_rgba_premultiplied(44, 34, 52, 200);

/// Aktivite: ad, varsayılan süre (dk), shader paleti [zemin, c1, c2, vurgu].
struct Activity {
    name: &'static str,
    minutes: u32,
    palette: [[f32; 3]; 4],
}

const ACTIVITIES: [Activity; 6] = [
    Activity { name: "Derin çalışma", minutes: 50, palette: [[0.07, 0.03, 0.10], [0.13, 0.50, 0.58], [0.52, 0.12, 0.40], [0.40, 0.34, 0.80]] },
    Activity { name: "Yaratıcı akış", minutes: 60, palette: [[0.09, 0.03, 0.06], [0.86, 0.36, 0.30], [0.50, 0.12, 0.42], [0.95, 0.70, 0.36]] },
    Activity { name: "Öğrenme", minutes: 25, palette: [[0.03, 0.06, 0.11], [0.16, 0.46, 0.70], [0.12, 0.20, 0.52], [0.30, 0.78, 0.66]] },
    Activity { name: "Rahatla", minutes: 15, palette: [[0.03, 0.08, 0.07], [0.22, 0.58, 0.44], [0.10, 0.36, 0.44], [0.70, 0.62, 0.40]] },
    Activity { name: "Uyku", minutes: 45, palette: [[0.02, 0.03, 0.08], [0.12, 0.18, 0.46], [0.24, 0.14, 0.48], [0.50, 0.58, 0.76]] },
    Activity { name: "Meditasyon", minutes: 10, palette: [[0.06, 0.03, 0.09], [0.50, 0.40, 0.76], [0.70, 0.34, 0.56], [0.24, 0.56, 0.56]] },
];

/// Süre menüsü (dk); 0 = sonsuz.
const DURATIONS: [u32; 8] = [10, 15, 25, 45, 50, 60, 90, 0];

/// Sonsuz oturum bu kadar sürünce haftaya sayılır.
const COUNTS_AFTER: Duration = Duration::from_secs(25 * 60);

#[derive(Clone, Copy, PartialEq)]
enum Menu {
    None,
    Activity,
    Timer,
    Music,
}

pub(crate) struct FocusState {
    activity: usize,
    minutes: u32,
    session: bool,
    /// Önceki çalma dilimlerinde biriken süre; `run_since` şu anki dilimin başı.
    elapsed: Duration,
    run_since: Option<Instant>,
    done_at: Option<Instant>,
    counted: bool,
    menu: Menu,
    streak: Option<u32>,
    loaded: bool,
    gl: Arc<Mutex<FluidGl>>,
}

impl Default for FocusState {
    fn default() -> Self {
        Self {
            activity: 0,
            minutes: ACTIVITIES[0].minutes,
            session: false,
            elapsed: Duration::ZERO,
            run_since: None,
            done_at: None,
            counted: false,
            menu: Menu::None,
            streak: None,
            loaded: false,
            gl: Arc::new(Mutex::new(FluidGl::Pending)),
        }
    }
}

impl FocusState {
    fn elapsed(&self) -> Duration {
        self.elapsed + self.run_since.map_or(Duration::ZERO, |s| s.elapsed())
    }

    fn total(&self) -> Duration {
        Duration::from_secs(self.minutes as u64 * 60)
    }

    fn reset(&mut self) {
        self.session = false;
        self.elapsed = Duration::ZERO;
        self.run_since = None;
        self.done_at = None;
        self.counted = false;
    }
}

impl App {
    pub(crate) fn layout_focus(&mut self, ui: &mut egui::Ui, screen: Rect) {
        self.focus_load();
        let now = self.now();
        self.focus_tick(now.playing);
        self.fluid(ui, screen);
        // Yazılar okunsun diye üst ve alt kenarda hafif karartma.
        widgets::vgradient(ui, Rect::from_min_size(screen.min, vec2(screen.width(), 150.0)), Color32::from_black_alpha(110), Color32::TRANSPARENT);
        widgets::vgradient(ui, Rect::from_min_max(pos2(screen.left(), screen.bottom() - 240.0), screen.max), Color32::TRANSPARENT, Color32::from_black_alpha(130));
        self.drag_strip(ui, Rect::from_min_size(screen.min, vec2(screen.width(), 32.0)));

        let w = screen.width();
        let h = screen.height();
        let top_y = screen.top() + (h * 0.075).max(LIGHTS.y + 30.0);

        // Geri oku + aktivite seçici
        let back = Rect::from_center_size(pos2(screen.left() + (w * 0.04).max(46.0), top_y), Vec2::splat(36.0));
        let can_back = self.nav.cur != Route::Home || self.nav.can_back();
        let back_col = if can_back { Color32::WHITE } else { Color32::from_white_alpha(70) };
        if icons::button_at(ui, back, "odak-geri", Icon::ArrowLeft, back_col, None).on_hover_text("Geri").clicked() && can_back && !self.nav.back() {
            self.go(Route::Home);
        }
        let act = Rect::from_min_size(pos2(back.right() + 22.0, top_y - 30.0), vec2((w * 0.165).clamp(220.0, 290.0), 60.0));
        let act_resp = click(ui, act, "odak-aktivite");
        ui.painter().rect_filled(act, 8.0, if act_resp.hovered() { Color32::from_rgba_premultiplied(64, 52, 72, 210) } else { PANEL });
        ui.painter().rect_stroke(act, 8.0, Stroke::new(1.0, Color32::from_white_alpha(16)), egui::StrokeKind::Inside);
        text_spaced(ui, pos2(act.left() + 16.0, act.top() + 18.0), Align2::LEFT_CENTER, "AKTİVİTE", bold(10.0), Color32::from_white_alpha(170), 1.0);
        text(ui, pos2(act.left() + 16.0, act.top() + 39.0), Align2::LEFT_CENTER, ACTIVITIES[self.focus.activity].name, FontId::proportional(16.0), Color32::WHITE, act.width() - 60.0);
        icons::paint(ui.painter(), Rect::from_center_size(pos2(act.right() - 28.0, act.center().y), Vec2::splat(16.0)), Icon::ChevronDown, Color32::WHITE);
        if act_resp.clicked() {
            self.focus.menu = if self.focus.menu == Menu::Activity { Menu::None } else { Menu::Activity };
        }

        // Sağ üst: keşfet, müzik, süre, profil
        let step = (w * 0.04).clamp(48.0, 64.0);
        let right_x = screen.right() - (w * 0.04).max(46.0);
        let mut tops = [Rect::NOTHING; 4];
        let tools = [(Icon::Compass, "Keşfet"), (Icon::Note, "Odak müziği"), (Icon::Clock, "Süre"), (Icon::User, "Profil ve ayarlar")];
        for (i, (icon, tip)) in tools.iter().enumerate() {
            let c = pos2(right_x - step * (3 - i) as f32, top_y);
            let r = Rect::from_center_size(c, Vec2::splat(42.0));
            tops[i] = r;
            let resp = click(ui, r, ("odak-arac", i)).on_hover_text(*tip);
            if resp.hovered() {
                ui.painter().circle_filled(c, 21.0, Color32::from_white_alpha(18));
            }
            let ir = Rect::from_center_size(c, Vec2::splat(28.0));
            if i == 1 {
                // Nota + küçük çark: "müzik ayarı"
                icons::paint(ui.painter(), ir.translate(vec2(-3.0, 2.0)).shrink(2.0), Icon::Note, Color32::WHITE);
                icons::paint(ui.painter(), Rect::from_center_size(ir.right_top() + vec2(-6.0, 7.0), Vec2::splat(12.0)), Icon::Settings, Color32::WHITE);
            } else {
                icons::paint(ui.painter(), ir, *icon, Color32::WHITE);
            }
            if resp.clicked() {
                match i {
                    0 => self.go(Route::Library),
                    1 => self.focus.menu = if self.focus.menu == Menu::Music { Menu::None } else { Menu::Music },
                    2 => self.focus.menu = if self.focus.menu == Menu::Timer { Menu::None } else { Menu::Timer },
                    _ => self.go(Route::Settings),
                }
            }
        }

        let transport_y = screen.top() + h * 0.895;
        if self.nav.cur == Route::Home {
            self.focus_clock(ui, screen);
        } else {
            let panel = Rect::from_min_max(pos2(screen.left() + w * 0.04, top_y + 50.0), pos2(screen.right() - w * 0.04, transport_y - 110.0));
            widgets::shadow(ui, panel, 22.0, 30, [0, 10], Color32::from_black_alpha(90));
            ui.painter().rect_filled(panel, 22.0, Color32::from_rgba_premultiplied(16, 10, 22, 214));
            ui.painter().rect_stroke(panel, 22.0, Stroke::new(1.0, Color32::from_white_alpha(18)), egui::StrokeKind::Inside);
            let mut inner = panel.shrink(22.0);
            if self.nav.cur == Route::Search {
                // Bu yerleşimde üst çubukta arama yok; arama sayfası kendi kutusunu panelin başında alır.
                let field = Rect::from_min_size(inner.min, vec2(inner.width().min(420.0), 42.0));
                self.search_field(ui, field, "Şarkı, sanatçı, playlist ara", Color32::from_white_alpha(16), Color32::WHITE, SOFT, 21.0, FontId::proportional(15.0));
                inner.min.y = field.bottom() + 16.0;
            }
            self.content(ui, inner);
        }

        self.focus_transport(ui, screen, transport_y);
        self.focus_corner(ui, screen, transport_y);
        self.window_buttons(ui, screen.right_top(), Color32::WHITE);
        self.focus_menus(ui, act, &tops);

        // Sayaç ve akışkan için sürekli yeniden çizim; shader yoksa saniyede birkaç kare yeter.
        let fps = if matches!(*self.focus.gl.lock().unwrap(), FluidGl::Failed) { 250 } else { 33 };
        ui.ctx().request_repaint_after(Duration::from_millis(fps));
    }

    fn focus_load(&mut self) {
        if self.focus.loaded {
            return;
        }
        self.focus.loaded = true;
        let get = |k: &str| self.engine.db.get(k).ok().flatten().and_then(|v| v.parse::<u32>().ok());
        if let Some(a) = get("odak_aktivite").filter(|a| (*a as usize) < ACTIVITIES.len()) {
            self.focus.activity = a as usize;
            self.focus.minutes = ACTIVITIES[a as usize].minutes;
        }
        if let Some(m) = get("odak_dk") {
            self.focus.minutes = m;
        }
    }

    /// Oturumu müziğin durumuna göre ilerletir; süre dolunca müziği duraklatır ve haftayı işler.
    fn focus_tick(&mut self, playing: bool) {
        let now = Instant::now();
        let f = &mut self.focus;
        if !f.session {
            // Bitişten hemen sonra duraklatma komutu motora ulaşana dek yeni oturum açma.
            let grace = f.done_at.is_some_and(|d| now.duration_since(d) < Duration::from_secs(2));
            if playing && !grace {
                f.reset();
                f.session = true;
                f.run_since = Some(now);
            }
            return;
        }
        match (playing, f.run_since) {
            (true, None) => f.run_since = Some(now),
            (false, Some(s)) => {
                f.elapsed += now.duration_since(s);
                f.run_since = None;
            }
            _ => {}
        }
        let elapsed = f.elapsed();
        let total = f.total();
        let finished = !total.is_zero() && elapsed >= total;
        let count = !f.counted && (finished || (total.is_zero() && elapsed >= COUNTS_AFTER));
        if count {
            f.counted = true;
        }
        if finished {
            f.reset();
            f.done_at = Some(now);
        }
        if count {
            self.mark_focus_week();
        }
        if finished && playing {
            self.engine.send(Cmd::TogglePlay);
        }
    }

    fn focus_weeks(&self) -> HashSet<String> {
        let raw = self.engine.db.get("odak_haftalar").ok().flatten().unwrap_or_default();
        raw.split(',').filter(|s| !s.is_empty()).map(str::to_string).collect()
    }

    fn mark_focus_week(&mut self) {
        let mut weeks = self.focus_weeks();
        weeks.insert(week_key(chrono::Local::now().date_naive()));
        let mut v: Vec<_> = weeks.into_iter().collect();
        v.sort();
        let _ = self.engine.db.set("odak_haftalar", &v.join(","));
        self.focus.streak = None;
    }

    fn focus_clock(&mut self, ui: &mut egui::Ui, screen: Rect) {
        let h = screen.height();
        let f = &self.focus;
        let (label, shown) = if f.session {
            let e = f.elapsed();
            let shown = if f.total().is_zero() { e } else { f.total().saturating_sub(e) };
            (if f.run_since.is_some() { "ODAKTA" } else { "DURAKLATILDI" }, shown)
        } else if f.done_at.is_some() {
            ("TAMAMLANDI", Duration::ZERO)
        } else {
            ("HAZIR", f.total())
        };
        let cx = screen.center().x;
        text_spaced(ui, pos2(cx, screen.top() + h * 0.357), Align2::CENTER_CENTER, label, bold(15.0), Color32::from_white_alpha(200), 2.0);
        let secs = shown.as_secs();
        let clock = if self.focus.minutes == 0 && !self.focus.session {
            "∞".to_string()
        } else if secs >= 3600 {
            format!("{}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60)
        } else {
            format!("{:02}:{:02}", secs / 60, secs % 60)
        };
        let size = (h * 0.14).clamp(96.0, 170.0);
        let g = widgets::galley(ui, &clock, bold(size), Color32::WHITE, screen.width());
        let r = Align2::CENTER_CENTER.anchor_size(pos2(cx, screen.top() + h * 0.44), g.size());
        ui.painter().galley(r.min + vec2(0.0, 3.0), widgets::galley(ui, &clock, bold(size), Color32::from_black_alpha(60), screen.width()), Color32::BLACK);
        ui.painter().galley(r.min, g, Color32::WHITE);
        let tip = if self.focus.session && self.focus.run_since.is_some() { "Duraklat" } else { "Odaklanmaya başla" };
        if click(ui, r, "odak-sayac").on_hover_text(tip).clicked() {
            self.focus_play_pause();
        }
    }

    /// Ortadaki düğme: çalan bir şey yoksa son bağlamı ya da beğenileri başlatır.
    fn focus_play_pause(&mut self) {
        self.focus.done_at = None;
        if self.now().track.is_some() {
            self.engine.send(Cmd::TogglePlay);
        } else {
            let ctx = self.engine.state.lock().unwrap().context.clone();
            self.play_list(&ctx.unwrap_or(ListId::Liked(Source::Spotify)));
        }
    }

    fn focus_transport(&mut self, ui: &mut egui::Ui, screen: Rect, y: f32) {
        let now = self.now();
        let cx = screen.center().x;
        let h = screen.height();
        let rep = Rect::from_center_size(pos2(cx, screen.top() + h * 0.81), Vec2::splat(32.0));
        let ri = if now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
        let rc = if now.repeat == Repeat::Off { SOFT } else { PINK };
        if icons::button_at(ui, rep, "odak-tekrar", ri, rc, None).on_hover_text("Tekrar").clicked() {
            self.engine.send(Cmd::CycleRepeat);
        }
        let gap = (screen.width() * 0.063).clamp(80.0, 110.0);
        let prev = Rect::from_center_size(pos2(cx - gap, y), Vec2::splat(36.0));
        if icons::button_at(ui, prev, "odak-onceki", Icon::Prev, Color32::WHITE, None).on_hover_text("Önceki").clicked() {
            self.engine.send(Cmd::Prev);
        }
        let next = Rect::from_center_size(pos2(cx + gap, y), Vec2::splat(36.0));
        if icons::button_at(ui, next, "odak-sonraki", Icon::Next, Color32::WHITE, None).on_hover_text("Sonraki").clicked() {
            self.engine.send(Cmd::Next);
        }
        let d = (h * 0.072).clamp(58.0, 76.0);
        let pr = Rect::from_center_size(pos2(cx, y), Vec2::splat(d));
        let resp = click(ui, pr, "odak-oynat").on_hover_text(if now.playing { "Duraklat" } else { "Çal" });
        widgets::shadow(ui, pr, d / 2.0, 18, [0, 6], Color32::from_black_alpha(80));
        ui.painter().circle_filled(pr.center(), d / 2.0, if resp.hovered() { Color32::WHITE } else { Color32::from_rgb(226, 222, 230) });
        let icon = if now.buffering { Icon::Wait } else if now.playing { Icon::Pause } else { Icon::Play };
        icons::paint(ui.painter(), Rect::from_center_size(pr.center(), Vec2::splat(d * 0.36)), icon, Color32::from_rgb(40, 34, 46));
        if resp.clicked() {
            self.focus_play_pause();
        }

        // Sol alt: çalan parça (referansta telefonun altında kalan köşe).
        if let Some(t) = &now.track {
            let cover = Rect::from_min_size(pos2(screen.left() + screen.width() * 0.04, y - 24.0), Vec2::splat(48.0));
            self.image(ui, now.art.as_deref(), cover, 8.0, Color32::from_rgb(60, 40, 70));
            let tw = (screen.width() * 0.22).min(cx - gap - cover.right() - 60.0);
            text(ui, pos2(cover.right() + 14.0, cover.center().y - 2.0), Align2::LEFT_BOTTOM, if t.is_loaded() { &t.title } else { "…" }, bold(14.5), Color32::WHITE, tw);
            text(ui, pos2(cover.right() + 14.0, cover.center().y + 2.0), Align2::LEFT_TOP, &t.artist, FontId::proportional(12.5), SOFT, tw);
            let hit = Rect::from_min_max(cover.min, pos2(cover.right() + 14.0 + tw, cover.bottom()));
            let r = click(ui, hit, "odak-calan").on_hover_text("Şimdi çalıyor");
            self.track_menu(&r, t);
            if r.clicked() {
                self.go(Route::NowPlaying);
            }
        }
    }

    fn focus_corner(&mut self, ui: &mut egui::Ui, screen: Rect, y: f32) {
        let now = self.now();
        let right = screen.right() - (screen.width() * 0.025).max(36.0);
        let streak = match self.focus.streak {
            Some(s) => s,
            None => {
                let s = week_streak(&self.focus_weeks(), chrono::Local::now().date_naive());
                self.focus.streak = Some(s);
                s
            }
        };
        let label = if streak == 0 { "Seriye başla".to_string() } else { format!("{streak} haftalık seri") };
        let sy = y - 30.0;
        let tw = text(ui, pos2(right, sy), Align2::RIGHT_CENTER, &label, FontId::proportional(15.0), Color32::WHITE, 200.0);
        icons::paint(ui.painter(), Rect::from_center_size(pos2(right - tw - 18.0, sy), Vec2::splat(19.0)), Icon::Rocket, Color32::WHITE);
        let hit = Rect::from_min_max(pos2(right - tw - 30.0, sy - 12.0), pos2(right, sy + 12.0));
        click(ui, hit, "odak-seri").on_hover_text("Her hafta en az bir odak oturumu tamamla");

        let vy = y + 20.0;
        let slider = Rect::from_min_max(pos2(right - (screen.width() * 0.1).clamp(120.0, 170.0), vy - 8.0), pos2(right, vy + 8.0));
        if let Some(v) = widgets::slider(ui, slider, "odak-ses", now.volume, Color32::from_white_alpha(60), PINK, Some((Color32::WHITE, 9.0)), 5.0) {
            self.muted_from = None;
            self.engine.send(Cmd::SetVolume(v));
        }
        let vol = Rect::from_center_size(pos2(slider.left() - 26.0, vy), Vec2::splat(26.0));
        if icons::button_at(ui, vol, "odak-sessiz", if now.volume == 0.0 { Icon::Mute } else { Icon::Volume }, Color32::WHITE, None).clicked() {
            self.toggle_mute(now.volume);
        }
    }

    /// Açık menüyü çizer; dışarı tıklanınca kapatır.
    fn focus_menus(&mut self, ui: &mut egui::Ui, act: Rect, tops: &[Rect; 4]) {
        let (anchor, items): (Rect, Vec<(String, bool)>) = match self.focus.menu {
            Menu::None => return,
            Menu::Activity => (act, ACTIVITIES.iter().enumerate().map(|(i, a)| (a.name.to_string(), i == self.focus.activity)).collect()),
            Menu::Timer => (
                tops[2],
                DURATIONS.iter().map(|&m| (if m == 0 { "Sonsuz".to_string() } else { format!("{m} dakika") }, m == self.focus.minutes)).collect(),
            ),
            Menu::Music => {
                let ctx = self.engine.state.lock().unwrap().context.clone();
                let lists = self.focus_sources();
                (tops[1], lists.iter().map(|(n, id)| (n.clone(), ctx.as_ref() == Some(id))).collect())
            }
        };
        let width = if self.focus.menu == Menu::Activity { anchor.width() } else { 250.0 };
        let row = 38.0;
        let x = if self.focus.menu == Menu::Activity { anchor.left() } else { (anchor.right() - width).min(ui.max_rect().right() - width - 12.0) };
        let max_h = ui.max_rect().bottom() - anchor.bottom() - 30.0;
        let menu = Rect::from_min_size(pos2(x, anchor.bottom() + 8.0), vec2(width, (items.len() as f32 * row + 12.0).min(max_h)));
        let mut picked = None;
        let inner = menu.shrink2(vec2(6.0, 6.0));
        // Ön katmanda: altındaki düğmeler tıklamayı almasın.
        let mut menu_ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layer_id(egui::LayerId::new(egui::Order::Foreground, ui.scope_id().with("odak-menu"))));
        widgets::shadow(&menu_ui, menu, 10.0, 24, [0, 10], Color32::from_black_alpha(120));
        menu_ui.painter().rect_filled(menu, 10.0, Color32::from_rgba_premultiplied(30, 22, 38, 240));
        menu_ui.painter().rect_stroke(menu, 10.0, Stroke::new(1.0, Color32::from_white_alpha(18)), egui::StrokeKind::Inside);
        widgets::vscroll(&mut menu_ui, inner, "odak-menu-kaydir", |ui| {
            for (i, (name, sel)) in items.iter().enumerate() {
                let (r, resp) = widgets::alloc(ui, vec2(inner.width(), row));
                if resp.hovered() {
                    ui.painter().rect_filled(r, 6.0, Color32::from_white_alpha(14));
                }
                if *sel {
                    ui.painter().circle_filled(pos2(r.left() + 14.0, r.center().y), 4.0, PINK);
                }
                text(ui, pos2(r.left() + 28.0, r.center().y), Align2::LEFT_CENTER, name, FontId::proportional(14.5), if *sel { Color32::WHITE } else { SOFT }, r.width() - 40.0);
                if resp.clicked() {
                    picked = Some(i);
                }
            }
        });
        if let Some(i) = picked {
            match self.focus.menu {
                Menu::Activity => {
                    self.focus.activity = i;
                    self.focus.minutes = ACTIVITIES[i].minutes;
                    self.focus.reset();
                    let _ = self.engine.db.set("odak_aktivite", &i.to_string());
                    let _ = self.engine.db.set("odak_dk", &self.focus.minutes.to_string());
                }
                Menu::Timer => {
                    self.focus.minutes = DURATIONS[i];
                    self.focus.reset();
                    let _ = self.engine.db.set("odak_dk", &self.focus.minutes.to_string());
                }
                Menu::Music => {
                    if let Some((_, id)) = self.focus_sources().into_iter().nth(i) {
                        self.focus.done_at = None;
                        self.play_list(&id);
                    }
                }
                Menu::None => {}
            }
            self.focus.menu = Menu::None;
            return;
        }
        let opener = match self.focus.menu {
            Menu::Activity => act,
            Menu::Timer => tops[2],
            _ => tops[1],
        };
        let outside = ui.input(|i| i.pointer.any_click() && i.pointer.interact_pos().is_some_and(|p| !menu.contains(p) && !opener.contains(p)));
        if outside || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.focus.menu = Menu::None;
        }
    }

    /// Odak müziği menüsünün kaynakları.
    fn focus_sources(&self) -> Vec<(String, ListId)> {
        let mut v = vec![
            ("Beğenilen şarkılar".to_string(), ListId::Liked(Source::Spotify)),
            ("SoundCloud beğenileri".to_string(), ListId::Liked(Source::SoundCloud)),
            ("En çok çalınanlar".to_string(), ListId::Top),
            ("Son çalınanlar".to_string(), ListId::Recent),
        ];
        v.extend(self.locals().into_iter().map(|p| (p.name, ListId::Local(p.id))));
        v.extend(self.playlists().into_iter().take(10).map(|p| (p.name, ListId::Playlist(p.source, p.id))));
        v
    }

    /// Akışkan arka plan: GL shader, derlenemezse boyanmış yumuşak lekeler.
    fn fluid(&mut self, ui: &mut egui::Ui, screen: Rect) {
        let pal = ACTIVITIES[self.focus.activity].palette;
        let t = ui.input(|i| i.time) as f32;
        if matches!(*self.focus.gl.lock().unwrap(), FluidGl::Failed) {
            let col = |c: [f32; 3], a: u8| Color32::from_rgba_unmultiplied((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, a);
            ui.painter().rect_filled(screen, 0.0, col(pal[0], 255));
            for (i, c) in pal[1..].iter().enumerate() {
                let a = t * 0.05 + i as f32 * 2.1;
                let center = screen.center() + vec2(a.cos() * screen.width() * 0.25, (a * 1.3).sin() * screen.height() * 0.2);
                let r = screen.height() * 0.5;
                for k in 0..14 {
                    ui.painter().circle_filled(center, r * (1.0 - k as f32 / 14.0), col(*c, 9));
                }
            }
            return;
        }
        let slot = self.focus.gl.clone();
        let cb = egui_glow::CallbackFn::new(move |info, painter| {
            let gl = painter.gl();
            let mut s = slot.lock().unwrap();
            if matches!(*s, FluidGl::Pending) {
                *s = match unsafe { Fluid::new(gl) } {
                    Ok(f) => FluidGl::Ready(f),
                    Err(e) => {
                        log::warn!("odak shader'ı derlenemedi, boyamaya düşülüyor: {e}");
                        FluidGl::Failed
                    }
                };
            }
            if let FluidGl::Ready(f) = &*s {
                let vp = info.viewport_in_pixels();
                unsafe { f.paint(gl, [vp.width_px as f32, vp.height_px as f32], t, &pal) };
            }
        });
        ui.painter().add(egui::PaintCallback { rect: screen, callback: Arc::new(cb) });
    }
}

pub(crate) enum FluidGl {
    Pending,
    Ready(Fluid),
    Failed,
}

pub(crate) struct Fluid {
    program: glow::Program,
    vao: glow::VertexArray,
    u_res: Option<glow::UniformLocation>,
    u_time: Option<glow::UniformLocation>,
    u_cols: [Option<glow::UniformLocation>; 4],
}

const VERTEX: &str = r#"
out vec2 v_uv;
void main() {
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    v_uv = p;
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
"#;

/// Inigo Quilez'in alan bükme (domain warping) tekniği: fbm'i kendi çıktısıyla iki kez
/// bükmek mermer/yağ boyası görünümü verir; renkler bükme vektörlerinden karıştırılır.
const FRAGMENT: &str = r#"
in vec2 v_uv;
out vec4 frag;
uniform vec2 u_res;
uniform float u_time;
uniform vec3 u_base;
uniform vec3 u_c1;
uniform vec3 u_c2;
uniform vec3 u_c3;

float hash(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}
float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x),
               mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}
float fbm(vec2 p) {
    float v = 0.0;
    float a = 0.5;
    mat2 m = mat2(1.6, 1.2, -1.2, 1.6);
    for (int i = 0; i < 6; i++) {
        v += a * noise(p);
        p = m * p;
        a *= 0.5;
    }
    return v;
}
void main() {
    vec2 p = (v_uv - 0.5) * vec2(u_res.x / u_res.y, 1.0) * 3.2;
    float t = u_time * 0.035;
    vec2 q = vec2(fbm(p + vec2(0.0, t)), fbm(p + vec2(5.2, 1.3) - t));
    vec2 r = vec2(fbm(p + 4.0 * q + vec2(1.7, 9.2) + 0.15 * t),
                  fbm(p + 4.0 * q + vec2(8.3, 2.8) - 0.126 * t));
    float f = fbm(p + 4.0 * r);
    vec3 col = mix(u_c1, u_c2, clamp(f * f * 4.0, 0.0, 1.0));
    col = mix(col, u_base, clamp(length(q), 0.0, 1.0));
    col = mix(col, u_c3, clamp(abs(r.x) * 0.55, 0.0, 1.0));
    col *= (f * f * f + 0.6 * f * f + 0.5 * f) * 1.9;
    col = max(col, u_base);
    // Hücre kenarlarında ince parlama (referanstaki kabarcık sınırları).
    float edge = 1.0 - smoothstep(0.0, 0.035, abs(fract(f * 7.0) - 0.5) - 0.44);
    col += edge * 0.035 * u_c3;
    vec2 c = v_uv - 0.5;
    col *= 1.0 - dot(c, c) * 0.85;
    col += (hash(gl_FragCoord.xy) - 0.5) / 128.0;
    frag = vec4(col, 1.0);
}
"#;

impl Fluid {
    unsafe fn new(gl: &glow::Context) -> Result<Self, String> {
        let version = egui_glow::ShaderVersion::get(gl);
        if !version.is_new_shader_interface() {
            return Err(format!("eski GLSL ({version:?})"));
        }
        let header = format!("{}{}", version.version_declaration(), if version.is_embedded() { "precision highp float;\n" } else { "" });
        unsafe {
            let program = gl.create_program()?;
            let mut shaders = Vec::new();
            for (kind, src) in [(glow::VERTEX_SHADER, VERTEX), (glow::FRAGMENT_SHADER, FRAGMENT)] {
                let s = gl.create_shader(kind)?;
                gl.shader_source(s, &format!("{header}{src}"));
                gl.compile_shader(s);
                if !gl.get_shader_compile_status(s) {
                    return Err(gl.get_shader_info_log(s));
                }
                gl.attach_shader(program, s);
                shaders.push(s);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            for s in shaders {
                gl.detach_shader(program, s);
                gl.delete_shader(s);
            }
            let u = |n: &str| gl.get_uniform_location(program, n);
            Ok(Self {
                program,
                vao: gl.create_vertex_array()?,
                u_res: u("u_res"),
                u_time: u("u_time"),
                u_cols: [u("u_base"), u("u_c1"), u("u_c2"), u("u_c3")],
            })
        }
    }

    unsafe fn paint(&self, gl: &glow::Context, res: [f32; 2], t: f32, pal: &[[f32; 3]; 4]) {
        unsafe {
            gl.use_program(Some(self.program));
            gl.uniform_2_f32(self.u_res.as_ref(), res[0], res[1]);
            gl.uniform_1_f32(self.u_time.as_ref(), t);
            for (u, c) in self.u_cols.iter().zip(pal) {
                gl.uniform_3_f32(u.as_ref(), c[0], c[1], c[2]);
            }
            gl.bind_vertex_array(Some(self.vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }
}

fn week_key(d: chrono::NaiveDate) -> String {
    let w = d.iso_week();
    format!("{}-W{:02}", w.year(), w.week())
}

/// Bugünden geriye kesintisiz işaretli hafta sayısı. Bu hafta henüz oturum yoksa seri
/// bozulmuş sayılmaz; geçen haftadan saymaya başlanır.
fn week_streak(marked: &HashSet<String>, today: chrono::NaiveDate) -> u32 {
    let week = chrono::Duration::days(7);
    let mut d = today;
    if !marked.contains(&week_key(d)) {
        d -= week;
    }
    let mut n = 0;
    while marked.contains(&week_key(d)) {
        n += 1;
        d -= week;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn set(days: &[NaiveDate]) -> HashSet<String> {
        days.iter().map(|d| week_key(*d)).collect()
    }

    #[test]
    fn streak_counts_back_from_this_or_last_week() {
        let today = NaiveDate::from_ymd_opt(2026, 10, 25).unwrap();
        let d = |m, day| NaiveDate::from_ymd_opt(2026, m, day).unwrap();
        assert_eq!(week_streak(&HashSet::new(), today), 0);
        assert_eq!(week_streak(&set(&[today, d(10, 15), d(10, 8)]), today), 3);
        // Bu hafta yok ama geçen iki hafta var: seri sürüyor.
        assert_eq!(week_streak(&set(&[d(10, 15), d(10, 8)]), today), 2);
        // Arada boş hafta: seri kırılır.
        assert_eq!(week_streak(&set(&[today, d(10, 8)]), today), 1);
    }

    #[test]
    fn week_key_uses_iso_year() {
        assert_eq!(week_key(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()), "2026-W53");
    }
}
