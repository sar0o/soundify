//! Uygulama kabuğu: kenar çubuğu (tam boy), üst çubuk, içerik, Etkinlik paneli ve alttaki
//! oynatıcı. Yerleşim `Shell::compute` ile tek yerde hesaplanır (saf fonksiyon, test edilir):
//! içerik hiçbir zaman oynatıcının ya da panelin altına girmez.
//!
//! Kırılımlar: geniş pencerede panel sağda sabit sütun; içerik için yer kalmazsa panel
//! çekmeceye döner (üstte, karartmalı); dar pencerede kenar çubuğu ikon rayına iner; telefon
//! genişliğinde (`COMPACT_BELOW`) kenar çubuğu kalkar: altta sekme çubuğu ve üstünde kart
//! biçimli mini oynatıcı (`mobile.rs`).

mod activity;
pub(crate) mod mini;
mod mini_hex;
mod mobile;
pub(crate) use mini::Mini;
pub(crate) mod player;
pub(crate) use player::PlayerFx;
mod sidebar;
pub(crate) use sidebar::Row as SidebarRow;
mod topbar;

use eframe::egui::{self, Rect, pos2, vec2};

use super::{App, Route, ds};

/// İçerik alanı bu genişliğin altına düşecekse panel sütun olmaz, çekmece olur.
const MIN_CONTENT: f32 = 600.0;
/// Telefon düzenine bu genişliğin altında GEÇİLMEZ: masaüstünde pencere ne kadar daraltılırsa
/// daraltılsın masaüstü arayüzü kalır (kenar çubuğu raya iner, panel çekmece olur). Bu eşik
/// yalnız testlerin ve geliştirme ekran görüntülerinin telefon düzenini seçmesi için.
#[allow(dead_code)]
pub(crate) const COMPACT_BELOW: f32 = 600.0;
/// Telefon düzeninde alt sekme çubuğu ve kart oynatıcının yüksekliği.
const TABS_H: f32 = 54.0;
const MOBILE_PLAYER_H: f32 = 64.0;
/// Telefon düzeninde üst çubuk (geri ve profil düğmeleri).
const PHONE_TOPBAR_H: f32 = 52.0;
/// Bu pencere genişliğinin altında kenar çubuğu ray olur.
const RAIL_BELOW: f32 = 1000.0;
/// Kenar çubuğu sürüklenerek bu aralıkta genişler; bu genişliğin altına itilince raya iner.
pub(crate) const SIDE_MIN: f32 = 230.0;
pub(crate) const SIDE_MAX: f32 = 440.0;
const SIDE_SNAP: f32 = 170.0;
/// Bu genişliğin altında kenar çubuğu ray düzeniyle çizilir (genişlik geçişinin ortası).
const RAIL_DRAW: f32 = 180.0;

thread_local! {
    /// Telefon düzeni masaüstünde de çizilsin (testler ve ekran görüntüleri; `SOUNDIFY_TELEFON=1`).
    static FORCE_COMPACT: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Telefon düzenini masaüstünde zorla (testler, geliştirme). Gerçek kullanımda çağrılmaz.
#[allow(dead_code)]
pub(crate) fn force_compact(on: bool) {
    FORCE_COMPACT.with(|c| c.set(Some(on)));
}

fn compact_wanted() -> bool {
    if ds::TOUCH {
        return true;
    }
    if let Some(v) = FORCE_COMPACT.with(|c| c.get()) {
        return v;
    }
    let v = std::env::var_os("SOUNDIFY_TELEFON").is_some_and(|v| v != "0");
    FORCE_COMPACT.with(|c| c.set(Some(v)));
    v
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Prefs {
    /// Kullanıcı kenar çubuğunu daralttı.
    pub rail: bool,
    /// Kenar çubuğunun genişliği (sürüklenerek ayarlanır; geçiş sırasında ara değerler).
    /// 0 = varsayılan.
    pub side_w: f32,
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
    /// Telefon düzeni: alt sekme çubuğu (yoksa `None`; kenar çubuğu çizilir).
    pub tabs: Option<Rect>,
    /// İçeriğin altında oynatıcının kapladığı pay: kaydırılan
    /// sayfalar sona bu kadar boşluk ekler ki son satır çubuğun altında kalmasın.
    pub inset: f32,
}

impl Shell {
    pub fn compute(screen: Rect, p: Prefs) -> Shell {
        if compact_wanted() {
            return Self::compact(screen);
        }
        let side_w = if p.rail || screen.width() < RAIL_BELOW {
            ds::RAIL_W
        } else if p.side_w > 0.0 {
            p.side_w.clamp(ds::RAIL_W, SIDE_MAX.min(screen.width() * 0.36))
        } else {
            ds::SIDEBAR_W
        };
        // Pencere en küçük boyundan da dar kalırsa (mini oynatıcı penceresi, testler) içerik
        // eksiye düşmesin: kenar çubuğu pencerenin yarısını geçmez.
        let side_w = side_w.min(screen.width() * 0.5);
        let rail = side_w < RAIL_DRAW;
        let side = Rect::from_min_max(screen.min, pos2(screen.left() + side_w, screen.bottom()));
        let player = Rect::from_min_max(pos2(side.right(), screen.bottom() - ds::PLAYER_H), screen.max);
        // İçerik her durumda çubuğun arkasına uzanır (camda bulanık görünür, düzde çubuğa doğru söner).
        let bottom = screen.bottom();
        let main = Rect::from_min_max(pos2(side.right(), screen.top()), pos2(screen.right(), bottom));
        let topbar = Rect::from_min_size(main.min, vec2(main.width(), ds::TOPBAR_H));
        let body = Rect::from_min_max(pos2(main.left(), topbar.bottom()), main.max);
        // Panel her durumda çubuğun üstünde biter.
        let panel = |right: f32| Rect::from_min_max(pos2(right - ds::ACTIVITY_W, body.top() + ds::S1), pos2(right, player.top() - ds::S4));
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
        let inset = bottom - player.top();
        Shell { side, rail, main, topbar, content, activity, drawer, dockable, player, inset, tabs: None }
    }

    /// Telefon düzeni: ince üst çubuk (geri, profil), tam genişlik içerik, altta sekmeler ve
    /// üstünde kart oynatıcı. İçerik ikisinin arkasına uzanır (sekmelerin zemini degrade).
    fn compact(screen: Rect) -> Shell {
        let side = Rect::from_min_max(screen.min, pos2(screen.left(), screen.bottom()));
        let tabs = Rect::from_min_max(pos2(screen.left(), screen.bottom() - TABS_H), screen.max);
        let player = Rect::from_min_max(pos2(screen.left(), tabs.top() - MOBILE_PLAYER_H), pos2(screen.right(), tabs.top()));
        let main = Rect::from_min_max(screen.min, screen.max);
        let topbar = Rect::from_min_size(main.min, vec2(main.width(), PHONE_TOPBAR_H));
        let content = Rect::from_min_max(pos2(main.left() + ds::S4, topbar.bottom()), pos2(main.right() - ds::S4, main.bottom()));
        Shell { side, rail: false, main, topbar, content, activity: None, drawer: None, dockable: false, player, inset: screen.bottom() - player.top(), tabs: Some(tabs) }
    }
}

/// Bir değeri hedefe yumuşakça yaklaştır (kenar çubuğu genişliği): üstel yaklaşma, ~0.25 sn.
fn ease_to(ctx: &egui::Context, id: &str, target: f32) -> f32 {
    let id = egui::Id::NULL.with(id);
    let cur: f32 = ctx.data(|d| d.get_temp(id)).unwrap_or(target);
    let v = if ds::reduced(ctx) {
        target
    } else {
        let dt = ctx.input(|i| i.unstable_dt).min(1.0 / 30.0);
        let v = cur + (target - cur) * (1.0 - (-14.0 * dt).exp());
        if (target - v).abs() < 0.5 {
            target
        } else {
            crate::ui::ds::tick(ctx);
            v
        }
    };
    ctx.data_mut(|d| d.insert_temp(id, v));
    v
}

impl App {
    /// Kenar çubuğunun sağ kenarı: çekerek genişlet, iterek daralt (eşiğin altında ikon rayına
    /// iner, raydayken çekince açılır); çift tık daralt/genişlet. Genişlik kalıcı.
    fn side_handle(&mut self, ui: &mut egui::Ui, side: Rect, screen: Rect) {
        let zone = Rect::from_min_max(pos2(side.right() - 4.0, side.top() + super::chrome::lights().y), pos2(side.right() + 4.0, side.bottom()));
        let resp = ui.interact(zone, egui::Id::NULL.with("kenar-tutamak"), egui::Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        let active = resp.hovered() || resp.dragged();
        let a = ds::anim(ui.ctx(), resp.id.with("h"), active, ds::FAST);
        if a > 0.01 {
            // Tutulabildiğini gösteren ince çizgi.
            let x = side.right();
            ui.painter().line_segment([pos2(x, side.top() + 60.0), pos2(x, side.bottom() - 20.0)], egui::Stroke::new(2.0, kit_alpha(ds::text3(), a)));
        }
        if resp.drag_started() {
            self.side_drag = Some(side.width());
        }
        if resp.dragged()
            && let Some(p) = ui.ctx().pointer_interact_pos()
        {
            let w = p.x - screen.left();
            if w < SIDE_SNAP {
                if !self.rail {
                    self.rail = true;
                }
            } else {
                self.rail = false;
                self.side_w = w.clamp(SIDE_MIN, SIDE_MAX.min(screen.width() * 0.36));
            }
        }
        if resp.drag_stopped() {
            self.side_drag = None;
            self.set_rail(self.rail);
            let _ = self.engine.db.set("kenar_genislik", &format!("{:.0}", self.side_w));
        }
        if resp.double_clicked() {
            self.set_rail(!self.rail);
        }
        resp.on_hover_text(t!("kenar.tutamak_ipucu"));
    }
}

fn kit_alpha(c: egui::Color32, a: f32) -> egui::Color32 {
    c.gamma_multiply(a)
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
            crate::ui::ds::tick(ctx);
            v
        }
    };
    ctx.data_mut(|d| d.insert_temp(id, v));
    v
}

impl App {
    /// Tüm pencere: kabuk + geçerli sayfa + bildirimler + diyalog.
    pub(crate) fn frame(&mut self, ui: &mut egui::Ui) {
        // Telefonda çentik/Dynamic Island ve ana ekran çubuğunun payı: yerleşim bu alanın içinde
        // kalır (zemin tüm ekranı kaplar). Masaüstünde paylar sıfır.
        // egui kök alanı güvenli alanın içi (`content_rect`); zemin ve sekmelerin altı ekranın
        // tamamına (`viewport_rect`) uzanır.
        let full = ui.ctx().viewport_rect();
        let screen = ui.ctx().content_rect();
        ui.set_clip_rect(full);
        // Windows/Linux: en üstte kendi başlık şeridimiz; uygulamanın geri kalanı altından başlar.
        let band_h = super::chrome::band();
        let band = Rect::from_min_max(screen.min, pos2(screen.right(), screen.top() + band_h));
        let screen = if band_h > 0.0 { Rect::from_min_max(pos2(screen.left(), band.bottom()), screen.max) } else { screen };
        // Kenar çubuğu genişliği: sürüklerken elle aynı anda, daralt/genişlet düğmesinde yumuşak.
        let target = if self.rail || screen.width() < RAIL_BELOW { ds::RAIL_W } else { self.side_w.clamp(SIDE_MIN, SIDE_MAX.min(screen.width() * 0.36)) };
        let side_w = if self.side_drag.is_some() { target } else { ease_to(ui.ctx(), "kenar-genislik", target) };
        let prefs = Prefs { rail: false, side_w, activity: self.show_activity, drawer: self.drawer_open };
        let mut shell = Shell::compute(screen, prefs);
        ds::set_phone(shell.tabs.is_some());
        if shell.tabs.is_some() {
            return self.phone_frame(ui, shell, screen, full);
        }
        // Üst sekmeli tema (Chill Vibes): kendi kabuğu.
        if ds::look().nav == crate::ui::theme::Nav::TopTabs {
            return self.frame_tabs(ui, screen, full, band);
        }
        // Panel açılıp kapanırken içerik genişliği panelle aynı eğride yumuşakça değişir (sayfa
        // her karede yeniden akar; kartlar ve sütunlar kayarak yerine oturur), panel sağdan kayar.
        let open = Shell::compute(screen, Prefs { activity: true, drawer: true, ..prefs });
        let want_col = shell.dockable && self.show_activity;
        let t_col = slide(ui.ctx(), "panel-sutun", want_col);
        let t_drawer = slide(ui.ctx(), "panel-cekmece", !shell.dockable && self.drawer_open);
        if shell.dockable {
            let closed_right = Shell::compute(screen, Prefs { activity: false, drawer: false, ..prefs }).content.right();
            shell.content.max.x = closed_right + (open.content.right() - closed_right) * t_col;
            shell.activity = open.activity.filter(|_| t_col > 0.0).map(|a| a.translate(vec2((1.0 - t_col) * (a.width() + ds::S8), 0.0)));
        }
        shell.drawer = open.drawer.filter(|_| t_drawer > 0.0).map(|d| d.translate(vec2((1.0 - t_drawer) * (d.width() + ds::S8), 0.0)));
        self.content_w = shell.content.width();
        ds::set_bottom_inset(ui.ctx(), shell.inset);
        self.last_screen = screen;
        self.shell = shell;
        paint_backdrop(ui.painter(), full);
        // Pencereyi üst şeritten sürükle (düğmeler bu şeridin üstüne çizildiği için tıklamayı alır).
        self.drag_strip(ui, Rect::from_min_max(screen.min, pos2(shell.side.right(), screen.top() + super::chrome::lights().y.max(ds::S5))), "kenar");
        self.drag_strip(ui, shell.topbar, "ust");

        let now = self.now();
        self.player_track_change(&now, ui.input(|i| i.time));
        if shell.tabs.is_none() {
            let _s = super::frame::span(super::frame::Part::Sidebar);
            self.sidebar(ui, shell.side, shell.rail);
        }
        if shell.tabs.is_none() && screen.width() >= RAIL_BELOW {
            self.side_handle(ui, shell.side, screen);
        }
        // Sayfa zemini için yer (ana sayfanın renk yıkaması üst çubuğun da arkasına uzansın diye
        // üst çubuktan önce ayrılır; sayfa çizilirken doldurulur, doldurulmazsa boş kalır).
        // Windows/Linux: başlık şeridinin arkasına da (şeridin zemini yok, bkz. `title_band`).
        let wash_area = Rect::from_min_max(pos2(shell.topbar.left(), shell.topbar.top() - band.height()), pos2(shell.topbar.right().max(shell.content.right()), shell.content.bottom()));
        self.wash_slot = Some((ui.layer_id(), ui.painter().add(egui::Shape::Noop), wash_area));
        {
            let _s = super::frame::span(super::frame::Part::Topbar);
            self.topbar(ui, shell.topbar);
        }
        {
            let _s = super::frame::span(super::frame::Part::Page);
            self.page_area(ui, shell.content);
        }
        {
            let _s = super::frame::span(super::frame::Part::Activity);
            if let Some(a) = shell.activity {
                self.activity(ui, a, false, t_col);
            }
            if let Some(d) = shell.drawer {
                self.activity(ui, d, true, t_drawer);
            }
        }
        {
            let _s = super::frame::span(super::frame::Part::Player);
            self.player(ui, shell.player);
        }
        let _s = super::frame::span(super::frame::Part::Overlay);
        self.toasts(ui, Rect::from_min_max(shell.main.min, shell.player.right_top()));
        self.title_band(ui, band, Some(shell.side));
        self.dialog(ui);
    }

    /// Sayfanın çizileceği alt arayüz: kırpılmış; sayfa yeni açıldıysa giriş geçişiyle
    /// (masaüstünde solarak 10 pt aşağıdan yükselir, telefonda yana kayar).
    pub(crate) fn page_child(&mut self, ui: &mut egui::Ui, rect: Rect) -> egui::Ui {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        let now = ui.input(|i| i.time);
        // Sayfa değiştiği karede an henüz yazılmamış olabilir (sonsuz): geçiş o kare çizilmez.
        let since = (now - self.route_changed_at).max(0.0);
        if ds::phone() && !ds::reduced(ui.ctx()) && since < 0.34 {
            // Telefonda iOS gibi: ileri gidince yeni sayfa sağdan, geri gelince soldan kayar;
            // sekme değişince hafifçe büyüyerek belirir.
            let k = (since / 0.34) as f32;
            let e = 1.0 - (1.0 - k).powi(3);
            let dx = self.nav_dir as f32 * (1.0 - e) * rect.width() * 0.35;
            let mut moved = ui.new_child(egui::UiBuilder::new().max_rect(rect.translate(vec2(dx, if self.nav_dir == 0 { (1.0 - e) * 10.0 } else { 0.0 }))).layout(egui::Layout::top_down(egui::Align::Min)));
            moved.set_clip_rect(rect.intersect(ui.clip_rect()));
            moved.set_opacity(e.max(0.02));
            child = moved;
            crate::ui::ds::tick(ui.ctx());
        } else if !ds::reduced(ui.ctx()) && since < 0.24 {
            // Masaüstünde yeni sayfa solarak ve 10 pt aşağıdan yükselerek gelir.
            let k = (since / 0.24) as f32;
            let e = 1.0 - (1.0 - k).powi(3);
            let mut moved = ui.new_child(egui::UiBuilder::new().max_rect(rect.translate(vec2(0.0, (1.0 - e) * 10.0))).layout(egui::Layout::top_down(egui::Align::Min)));
            moved.set_clip_rect(rect.intersect(ui.clip_rect()));
            moved.set_opacity(e.max(0.02));
            child = moved;
            crate::ui::ds::tick(ui.ctx());
        }
        child
    }

    /// Geçerli sayfa (kırpılmış). Sayfa değişince içerik kısa bir solmayla gelir.
    pub(crate) fn page_area(&mut self, ui: &mut egui::Ui, rect: Rect) {
        // Kaydırma ve başlık işaretleri her karede sayfadan yeniden gelir.
        super::pages::clear_page_marks(ui.ctx());
        let mut child = self.page_child(ui, rect);
        match self.nav.cur.clone() {
            Route::Home => self.home_page(&mut child),
            Route::Search => self.search_page(&mut child),
            Route::Browse => self.browse_page(&mut child),
            Route::Category(uri) => self.category_page(&mut child, &uri),
            Route::Radio => self.radio_page(&mut child),
            Route::Podcasts => self.podcasts_page(&mut child),
            Route::Library => self.library_page(&mut child),
            Route::List(id) => self.list_page(&mut child, &id),
            Route::MadeForYou => self.made_for_you_page(&mut child),
            Route::NewReleases => self.new_releases_page(&mut child),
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

/// Pencere zemini: temanın düz rengi ya da degradesi.
pub(crate) fn paint_backdrop(p: &egui::Painter, rect: Rect) {
    match ds::look().backdrop {
        crate::ui::theme::Backdrop::Solid => {
            p.rect_filled(rect, 0.0, ds::bg());
        }
        crate::ui::theme::Backdrop::Gradient { stops, angle } => crate::ui::kit::gradient3(p, rect, stops, angle),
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
        assert!(s.content.bottom() - s.inset <= s.player.top() + 0.5, "içerik (cam payı dışında) oynatıcının altına girmemeli");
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
        let s = Shell::compute(scr, Prefs { side_w: 0.0, rail: false, activity: true, drawer: true });
        assert!(!s.rail && s.activity.is_some() && s.drawer.is_none());
        sane(&s, scr);
    }

    #[test]
    fn medium_window_turns_panel_into_drawer_only_on_request() {
        let scr = screen(1180.0, 760.0);
        let s = Shell::compute(scr, Prefs { side_w: 0.0, rail: false, activity: true, drawer: false });
        assert!(s.activity.is_none() && s.drawer.is_none() && !s.dockable, "dar pencerede panel kendiliğinden içeriği örtmez");
        let s = Shell::compute(scr, Prefs { side_w: 0.0, rail: false, activity: true, drawer: true });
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
    fn content_runs_under_the_player() {
        let scr = screen(1440.0, 900.0);
        let s = Shell::compute(scr, Prefs { side_w: 0.0, rail: false, activity: true, drawer: false });
        assert!(s.content.bottom() > s.player.top() && s.inset > 0.0, "içerik çubuğun altına uzanmalı");
        sane(&s, scr);
    }

    #[test]
    fn closed_panel_gives_space_to_content() {
        let scr = screen(1440.0, 900.0);
        let open = Shell::compute(scr, Prefs { side_w: 0.0, rail: false, activity: true, drawer: false });
        let closed = Shell::compute(scr, Prefs { side_w: 0.0, rail: false, activity: false, drawer: false });
        assert!(closed.content.width() > open.content.width());
        sane(&open, scr);
        sane(&closed, scr);
    }
}
