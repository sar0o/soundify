//! Uygulama kabuğu: kenar çubuğu (tam boy), üst çubuk, içerik, Etkinlik paneli ve alttaki
//! oynatıcı. Yerleşim `Shell::compute` ile tek yerde hesaplanır (saf fonksiyon, test edilir):
//! içerik hiçbir zaman oynatıcının ya da panelin altına girmez.
//!
//! Kırılımlar: geniş pencerede panel sağda sabit sütun; içerik için yer kalmazsa panel
//! çekmeceye döner (üstte, karartmalı); çok dar pencerede kenar çubuğu ikon rayına iner.

mod activity;
mod mini;
pub(crate) use mini::Mini;
mod player;
pub(crate) use player::PlayerFx;
mod sidebar;
mod topbar;

use eframe::egui::{self, Rect, pos2, vec2};

use super::{App, Route, ds};

/// İçerik alanı bu genişliğin altına düşecekse panel sütun olmaz, çekmece olur.
const MIN_CONTENT: f32 = 600.0;
/// Bu pencere genişliğinin altında kenar çubuğu ray olur.
const RAIL_BELOW: f32 = 1000.0;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Prefs {
    /// Kullanıcı kenar çubuğunu daralttı.
    pub rail: bool,
    /// Etkinlik paneli açık (sığıyorsa sütun olarak).
    pub activity: bool,
    /// Panel sığmadığında kullanıcı çekmeceyi açtı.
    pub drawer: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Shell {
    pub side: Rect,
    pub rail: bool,
    pub main: Rect,
    pub topbar: Rect,
    /// Sayfaların çizildiği alan (kenar boşlukları dahil edilmiş).
    pub content: Rect,
    /// Sütun olarak yerleşen panel.
    pub activity: Option<Rect>,
    /// Çekmece olarak (içeriğin üstünde) açılan panel.
    pub drawer: Option<Rect>,
    /// Bu pencerede panel sütun olarak sığar mı (üst çubuktaki düğme neyi açacağını bilsin).
    pub dockable: bool,
    pub player: Rect,
}

impl Shell {
    pub fn compute(screen: Rect, p: Prefs) -> Shell {
        let rail = p.rail || screen.width() < RAIL_BELOW;
        let side_w = if rail { ds::RAIL_W } else { ds::SIDEBAR_W };
        let side = Rect::from_min_max(screen.min, pos2(screen.left() + side_w, screen.bottom()));
        let player = Rect::from_min_max(pos2(side.right(), screen.bottom() - ds::PLAYER_H), screen.max);
        let main = Rect::from_min_max(pos2(side.right(), screen.top()), pos2(screen.right(), player.top()));
        let topbar = Rect::from_min_size(main.min, vec2(main.width(), ds::TOPBAR_H));
        let body = Rect::from_min_max(pos2(main.left(), topbar.bottom()), main.max);
        let panel = |right: f32| Rect::from_min_max(pos2(right - ds::ACTIVITY_W, body.top() + ds::S1), pos2(right, body.bottom() - ds::S4));
        let dockable = body.width() - ds::GUTTER - ds::ACTIVITY_W - ds::S4 - ds::S5 >= MIN_CONTENT;
        let (content_right, activity, drawer) = if p.activity && dockable {
            let a = panel(main.right() - ds::S4);
            (a.left() - ds::S5, Some(a), None)
        } else if p.drawer && !dockable {
            // Dar pencerede panel yalnız istenince, içeriğin üstünde açılır.
            (body.right() - ds::GUTTER, None, Some(panel(main.right() - ds::S3)))
        } else {
            (body.right() - ds::GUTTER, None, None)
        };
        let content = Rect::from_min_max(pos2(body.left() + ds::GUTTER, body.top()), pos2(content_right, body.bottom()));
        Shell { side, rail, main, topbar, content, activity, drawer, dockable, player }
    }
}

/// Panelin kayma oranı (0 kapalı, 1 açık): hedefe üstel yaklaşır. Hareket tıklandığı an
/// başlar ve yavaşlayarak biter; yön yarıda değişirse kaldığı yerden döner (sıçramaz).
/// Açılış ~0.23, kapanış ~0.19 sn'de %95'e varır.
fn slide(ctx: &egui::Context, id: &str, open: bool) -> f32 {
    let id = egui::Id::NULL.with(id);
    let target = if open { 1.0 } else { 0.0 };
    let cur: f32 = ctx.data(|d| d.get_temp(id)).unwrap_or(target);
    let v = if ds::reduced(ctx) {
        target
    } else {
        let dt = ctx.input(|i| i.unstable_dt).min(1.0 / 30.0);
        let rate = if open { 13.0 } else { 16.0 };
        let v = cur + (target - cur) * (1.0 - (-rate * dt).exp());
        if (target - v).abs() < 0.003 {
            target
        } else {
            ctx.request_repaint();
            v
        }
    };
    ctx.data_mut(|d| d.insert_temp(id, v));
    v
}

impl App {
    /// Tüm pencere: kabuk + geçerli sayfa + bildirimler + diyalog.
    pub(crate) fn frame(&mut self, ui: &mut egui::Ui) {
        let screen = ui.max_rect();
        let prefs = Prefs { rail: self.rail, activity: self.show_activity, drawer: self.drawer_open };
        let mut shell = Shell::compute(screen, prefs);
        // Panel açılıp kapanırken: içerik genişliği tek seferde değişir (her karede yeniden
        // akmasın, kartlar zıplamasın), panel sağdan kayarak girer/çıkar. Açılırken içerik hemen
        // daralır ve panel boşluğa yerleşir; kapanırken panel önce çıkar, sonra içerik genişler.
                let open = Shell::compute(screen, Prefs { activity: true, drawer: true, ..prefs });
        let want_col = shell.dockable && self.show_activity;
        let t_col = slide(ui.ctx(), "panel-sutun", want_col);
        let t_drawer = slide(ui.ctx(), "panel-cekmece", !shell.dockable && self.drawer_open);
        if shell.dockable {
            // Panel görünür olduğu sürece içerik dar kalır.
            if want_col || t_col > 0.0 {
                shell.content.max.x = open.content.right();
            }
            shell.activity = open.activity.filter(|_| t_col > 0.0).map(|a| a.translate(vec2((1.0 - t_col) * (a.width() + ds::S8), 0.0)));
        }
        shell.drawer = open.drawer.filter(|_| t_drawer > 0.0).map(|d| d.translate(vec2((1.0 - t_drawer) * (d.width() + ds::S8), 0.0)));
        // Pencere aynıyken içerik genişliği değiştiyse (panel) kısa bir solma: yeniden akış
        // göze sıçrama gibi gelmesin.
        let w = shell.content.width();
        if (w - self.content_w).abs() > 1.0 && self.content_w > 0.0 && screen == self.last_screen {
            self.reflow_at = ui.input(|i| i.time);
        }
        self.content_w = w;
        self.last_screen = screen;
        self.shell = shell;
        ui.painter().rect_filled(screen, 0.0, ds::BG);
        // Pencereyi üst şeritten sürükle (düğmeler bu şeridin üstüne çizildiği için tıklamayı alır).
        self.drag_strip(ui, Rect::from_min_max(screen.min, pos2(shell.side.right(), screen.top() + super::chrome::LIGHTS.y)), "kenar");
        self.drag_strip(ui, shell.topbar, "ust");

        let now = self.now();
        self.player_track_change(&now, ui.input(|i| i.time));
        self.sidebar(ui, shell.side, shell.rail);
        self.topbar(ui, shell.topbar);
        self.page_area(ui, shell.content);
        if let Some(a) = shell.activity {
            self.activity(ui, a, false, t_col);
        }
        if let Some(d) = shell.drawer {
            self.activity(ui, d, true, t_drawer);
        }
        self.player(ui, shell.player);
        self.toasts(ui, Rect::from_min_max(shell.main.min, shell.player.right_top()));
        self.window_buttons(ui, screen.right_top(), ds::TEXT2);
        self.dialog(ui);
    }

    /// Geçerli sayfa (kırpılmış). Sayfa değişince içerik kısa bir solmayla gelir.
    fn page_area(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        let now = ui.input(|i| i.time);
        let since = now - self.route_changed_at;
        if !ds::reduced(ui.ctx()) && since < ds::FAST as f64 {
            child.set_opacity((since / ds::FAST as f64) as f32);
            ui.ctx().request_repaint();
        }
        let reflow = now - self.reflow_at;
        if !ds::reduced(ui.ctx()) && (0.0..0.22).contains(&reflow) {
            child.multiply_opacity(0.55 + 0.45 * (reflow / 0.22) as f32);
            ui.ctx().request_repaint();
        }
        match self.nav.cur.clone() {
            Route::Home => self.home_page(&mut child),
            Route::Search => self.search_page(&mut child),
            Route::Browse => self.browse_page(&mut child),
            Route::Category(uri) => self.category_page(&mut child, &uri),
            Route::Radio => self.radio_page(&mut child),
            Route::Library => self.library_page(&mut child),
            Route::List(id) => self.list_page(&mut child, &id),
            Route::MadeForYou => self.made_for_you_page(&mut child),
            Route::Albums => self.albums_page(&mut child),
            Route::Album(key) => self.album_page(&mut child, &key),
            Route::Artists => self.artists_page(&mut child),
            Route::Artist(key) => self.artist_page(&mut child, &key),
            Route::Discography(key) => self.discography_page(&mut child, &key),
            Route::NowPlaying => self.now_playing_page(&mut child),
            Route::Queue => self.queue_page(&mut child),
            Route::Profile => self.profile_page(&mut child),
            Route::Stats => self.stats_page(&mut child),
            Route::Settings => self.settings_page(&mut child),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h))
    }

    fn sane(s: &Shell, scr: Rect) {
        assert!(s.content.width() > 300.0, "içerik çok dar: {:?}", s.content);
        assert!(s.content.bottom() <= s.player.top(), "içerik oynatıcının altına girmemeli");
        assert!(s.content.left() >= s.side.right(), "içerik kenar çubuğuyla çakışmamalı");
        assert!(s.player.left() >= s.side.right() && s.player.right() <= scr.right());
        if let Some(a) = s.activity {
            assert!(!a.intersects(s.content), "sütun panel içerikle çakışmamalı");
            assert!(a.bottom() <= s.player.top() && a.right() <= scr.right());
        }
    }

    #[test]
    fn wide_window_docks_panel() {
        let scr = screen(1711.0, 1210.0);
        let s = Shell::compute(scr, Prefs { rail: false, activity: true, drawer: true });
        assert!(!s.rail && s.activity.is_some() && s.drawer.is_none());
        sane(&s, scr);
    }

    #[test]
    fn medium_window_turns_panel_into_drawer_only_on_request() {
        let scr = screen(1180.0, 760.0);
        let s = Shell::compute(scr, Prefs { rail: false, activity: true, drawer: false });
        assert!(s.activity.is_none() && s.drawer.is_none() && !s.dockable, "dar pencerede panel kendiliğinden içeriği örtmez");
        let s = Shell::compute(scr, Prefs { rail: false, activity: true, drawer: true });
        assert!(s.drawer.is_some());
        sane(&s, scr);
    }

    #[test]
    fn narrow_window_uses_rail() {
        let scr = screen(900.0, 640.0);
        let s = Shell::compute(scr, Prefs::default());
        assert!(s.rail && s.side.width() == ds::RAIL_W);
        sane(&s, scr);
    }

    #[test]
    fn closed_panel_gives_space_to_content() {
        let scr = screen(1440.0, 900.0);
        let open = Shell::compute(scr, Prefs { rail: false, activity: true, drawer: false });
        let closed = Shell::compute(scr, Prefs { rail: false, activity: false, drawer: false });
        assert!(closed.content.width() > open.content.width());
        sane(&open, scr);
        sane(&closed, scr);
    }
}
