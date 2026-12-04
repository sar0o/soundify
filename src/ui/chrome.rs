//! Pencere çerçevesi uygulamanın içinde: ayrı bir sistem başlık çubuğu yok.
//!
//! macOS'ta sistemin trafik ışıkları içeriğin üstünde durur (tam boy içerik görünümü); köşeye
//! yapışık değil, üst çubuktaki geri/ileri düğmeleriyle aynı satırda (bkz. `macos.rs`).
//! Kenar çubuğu o satırı boş bırakır. Windows/Linux'ta çerçeve tamamen kapalı; küçült / büyüt /
//! kapat düğmelerini Windows 11'deki gibi biz çiziyoruz (sağ üst köşeye yapışık, 46 pt geniş,
//! kapat üzerine gelince kırmızı). Her iki durumda pencere, yerleşimin üst şeridinden sürüklenir.

use std::cell::Cell;

use eframe::egui::{self, Color32, Rect, Sense, Stroke, Vec2, ViewportCommand, pos2, vec2};

use super::{App, ds};

/// Pencere düğmelerinin biçimi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Frame {
    /// macOS: sistemin trafik ışıkları solda.
    Mac,
    /// Windows/Linux: uygulamanın çizdiği düğmeler sağ üstte.
    Own,
    /// Telefon: pencere yok.
    Touch,
}

thread_local! {
    /// Testler başka bir sistemin çerçevesini çizebilsin (Mac'te Windows görünümü).
    static FORCE: Cell<Option<Frame>> = const { Cell::new(None) };
}

pub(crate) fn frame() -> Frame {
    FORCE.get().unwrap_or(if ds::TOUCH {
        Frame::Touch
    } else if cfg!(target_os = "macos") {
        Frame::Mac
    } else {
        Frame::Own
    })
}

#[cfg(test)]
pub(crate) fn force(f: Option<Frame>) {
    FORCE.set(f);
}

/// Trafik ışıkları (macOS): ilk düğmenin sol kenarı ve düğmelerin dikey ortası (üst çubuğun
/// düğme satırıyla aynı).
pub const LIGHTS_X: f32 = 22.0;
pub const LIGHTS_CY: f32 = ds::TOPBAR_H / 2.0 - 12.0;

/// Kenar çubuğunun üstünde trafik ışıklarına bırakılan alan (macOS dışında yok: kenar çubuğu
/// en üstten başlar).
pub fn lights() -> Vec2 {
    if frame() == Frame::Mac { vec2(LIGHTS_X + 60.0, LIGHTS_CY + 12.0) } else { Vec2::ZERO }
}

/// Trafik ışıklarının son düğmesinin sağ kenarı (pencere noktası), yerleştirildikten sonra;
/// daraltılmış kenar çubuğunda üçlü ortalandığında üst çubuktaki öğeler buna göre kayar.
static LIGHTS_RIGHT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub(crate) fn set_lights_right(x: f32) {
    LIGHTS_RIGHT.store(x.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// Bilinmiyorsa (ilk kare, macOS dışı) `None`.
pub(crate) fn lights_right() -> Option<f32> {
    if frame() != Frame::Mac {
        return None;
    }
    let x = f32::from_bits(LIGHTS_RIGHT.load(std::sync::atomic::Ordering::Relaxed));
    (x > 0.0).then_some(x)
}

/// Windows/Linux'ta pencerenin en üstündeki kendi başlık şeridimizin yüksekliği: solda logo ve
/// uygulama adı, sağda küçült/büyüt/kapat. Windows'ta başlık çubuğu 32–40 pt'dir; uygulamanın
/// geri kalanı (kenar çubuğu, üst çubuk) bunun altından başlar — sistem penceresi gibi durur.
pub const BAND_H: f32 = 38.0;

/// Başlık şeridinin yüksekliği (macOS ve telefonda yok).
pub fn band() -> f32 {
    if frame() == Frame::Own { BAND_H } else { 0.0 }
}

/// Windows 11 pencere düğmesi: 46 geniş, başlık şeridi kadar yüksek.
pub const CAPTION: Vec2 = vec2(46.0, BAND_H);

/// Üst çubuktaki düğme satırının dikey ortası. Pencere düğmeleri artık başlık şeridinde:
/// üst çubuk her sistemde kendi içinde ortalanır.
pub fn topbar_row_y(bar: Rect) -> f32 {
    bar.center().y - 2.0
}

/// Sağ üstte pencere düğmelerinin kapladığı genişlik. Düğmeler başlık şeridinde olduğundan
/// üst çubuk tüm genişliği kullanır.
pub fn caption_width() -> f32 {
    0.0
}

impl App {
    /// Üst şeridi sürüklenebilir yap: sürükle = pencereyi taşı, çift tık = sistemin tercihi
    /// (macOS'ta "başlık çubuğuna çift tıklayınca": büyüt, küçült ya da hiçbir şey).
    /// Etkileşimli öğeler (düğmeler) bu şeridin üstünde çizildikleri için tıklamaları onlara gider.
    pub(crate) fn drag_strip(&self, ui: &mut egui::Ui, rect: Rect, salt: &str) {
        // Telefonda pencere taşınmaz; şerit dokunuşları yutmasın.
        if frame() == Frame::Touch {
            return;
        }
        let resp = ui.interact(rect, ui.scope_id().with(("pencere-surukle", salt)), Sense::click_and_drag());
        if resp.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if resp.double_clicked() {
            #[cfg(target_os = "macos")]
            let minimize = match self.double_click {
                super::macos::DoubleClick::Nothing => return,
                super::macos::DoubleClick::Minimize => true,
                super::macos::DoubleClick::Zoom => false,
            };
            #[cfg(not(target_os = "macos"))]
            let minimize = false;
            if minimize {
                ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
            } else {
                let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
                ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!max));
            }
        }
    }

    /// Windows/Linux: sağ üstte küçült / büyüt (ya da geri al) / kapat. macOS'ta sistem
    /// düğmeleri kullanılır. Düğmeler köşeye yapışıktır: büyütülmüş pencerede fare köşeye
    /// itilince kapat yakalanır.
    pub(crate) fn window_buttons(&self, ui: &mut egui::Ui, top_right: egui::Pos2, fg: Color32) {
        if frame() != Frame::Own {
            return;
        }
        let (maximized, focused) = ui.ctx().input(|i| (i.viewport().maximized.unwrap_or(false), i.viewport().focused.unwrap_or(true)));
        // Pencere arkadayken simgeler sönük (Windows'taki gibi).
        let fg = if focused { fg } else { fg.gamma_multiply(0.55) };
        let buttons = [(Caption::Close, t!("pencere.kapat")), (if maximized { Caption::Restore } else { Caption::Maximize }, if maximized { t!("pencere.geri_al") } else { t!("pencere.buyut") }), (Caption::Minimize, t!("pencere.kucult"))];
        for (i, (kind, name)) in buttons.into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(top_right.x - CAPTION.x * (i as f32 + 1.0), top_right.y), CAPTION);
            let resp = ui.interact(r, ui.scope_id().with(("pencere-dugme", i)), Sense::click());
            super::kit::label(&resp, egui::Role::Button, name);
            let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            let pressed = resp.is_pointer_button_down_on();
            let close = kind == Caption::Close;
            if hover > 0.0 {
                let bg = if close {
                    // Windows 11 kapat: #C42B1C, basılıyken biraz açık.
                    if pressed { Color32::from_rgb(200, 60, 49) } else { Color32::from_rgb(196, 43, 28) }
                } else {
                    ds::veil(if pressed { 10 } else { 16 })
                };
                ui.painter().rect_filled(r, 0, bg.gamma_multiply(hover));
            }
            let col = if close { ds::mix(fg, Color32::WHITE, hover) } else { fg };
            paint_caption(ui.painter(), r.center(), kind, col);
            if resp.on_hover_text(name).clicked() {
                ui.ctx().send_viewport_cmd(match kind {
                    Caption::Close => ViewportCommand::Close,
                    Caption::Minimize => ViewportCommand::Minimized(true),
                    Caption::Maximize | Caption::Restore => ViewportCommand::Maximized(!maximized),
                });
            }
        }
    }
}

impl App {
    /// Windows/Linux başlık şeridi: solda logo + "SOUNDIFY", sağda pencere düğmeleri; şeritten
    /// pencere sürüklenir, çift tıkla büyür. macOS ve telefonda çizilmez (yükseklik 0).
    ///
    /// Şeridin kendi zemini yok: pencere zemini ve sayfanın renk yıkaması arkasına uzanır, başlık
    /// ayrı bir sistem çubuğu gibi değil uygulamanın parçası gibi durur (Windows 11'deki Mica
    /// pencereleri gibi). Ad, uygulamanın bölüm etiketleriyle aynı dilde: Inter SemiBold, büyük
    /// harf, geniş aralık.
    pub(crate) fn title_band(&self, ui: &mut egui::Ui, band: Rect, column: Option<Rect>) {
        if frame() != Frame::Own || band.height() <= 0.0 {
            return;
        }
        self.drag_strip(ui, band, "baslik-seridi");
        let focused = ui.ctx().input(|i| i.viewport().focused.unwrap_or(true));
        let k = ds::anim(ui.ctx(), egui::Id::NULL.with("baslik-odak"), focused, 0.25);
        let col = ds::mix(ds::text3(), ds::text2(), k);
        let name = egui::text::LayoutJob::single_section("SOUNDIFY".into(), egui::TextFormat { extra_letter_spacing: 2.4, ..egui::TextFormat::simple(crate::fonts::bold(10.5), col) });
        let g = ui.fonts_mut(|f| f.layout_job(name));
        let side = 16.0;
        // Ad kenar çubuğunun sütununa sığmıyorsa (daraltılmış kenar çubuğu) yazı söner, logo
        // sütunun tam ortasına kayar: yazı iki zeminin (kenar çubuğu ve sayfa) sınırına binmesin.
        let full_w = 14.0 + side + 10.0 + g.size().x + 14.0;
        let fits = column.is_none_or(|c| c.right() - band.left() >= full_w);
        let t = ds::anim(ui.ctx(), egui::Id::NULL.with("baslik-ad"), fits, 0.18);
        let left_x = band.left() + 14.0 + side / 2.0;
        let mid_x = column.map_or(left_x, |c| c.center().x);
        let cx = egui::lerp(mid_x..=left_x, t);
        let logo = Rect::from_center_size(pos2(cx, band.center().y), Vec2::splat(side));
        ui.painter().image(mark_texture(ui.ctx()).id(), logo, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(0.55 + 0.45 * k));
        if t > 0.01 {
            let ppp = ui.ctx().pixels_per_point();
            let y = ((band.center().y - g.size().y / 2.0) * ppp).round() / ppp;
            let p = match column {
                Some(c) => ui.painter().with_clip_rect(Rect::from_min_max(band.min, pos2(c.right(), band.bottom()))),
                None => ui.painter().clone(),
            };
            p.galley_with_override_text_color(pos2(logo.right() + 10.0, y), g, col.gamma_multiply(t));
        }
        self.window_buttons(ui, band.right_top(), ds::text2());
    }
}

/// Logonun dokusu: temaya göre açık ya da koyu işaret, bir kez çözülür; 96 px'lik görsel küçük
/// boyda keskin kalsın diye mipmap'li.
fn mark_texture(ctx: &egui::Context) -> egui::TextureHandle {
    mark_texture_for(ctx, ds::is_light())
}

/// `light`: açık zemin için koyu işaret; değilse koyu zemin için açık işaret (uygulama simgesi).
pub(crate) fn mark_texture_for(ctx: &egui::Context, light: bool) -> egui::TextureHandle {
    let id = egui::Id::NULL.with(("baslik-logo", light));
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let bytes: &[u8] = if light { include_bytes!("../../assets/mark-dark-96.png") } else { include_bytes!("../../assets/mark-96.png") };
    let img = image::load_from_memory(bytes).map(|i| i.to_rgba8()).unwrap_or_default();
    let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
    let opts = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
    let t = ctx.load_texture("baslik-logo", ci, opts);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Caption {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// Windows 11'in ince (1 px) pencere simgeleri, 10 pt'lik kutuda; çizgiler piksel ızgarasına
/// oturtulur ki yüksek DPI'da da keskin kalsın.
fn paint_caption(p: &egui::Painter, c: egui::Pos2, kind: Caption, col: Color32) {
    let ppp = p.pixels_per_point();
    let snap = |v: f32| ((v * ppp).round() + 0.5) / ppp;
    let c = pos2(snap(c.x), snap(c.y));
    let st = Stroke::new(1.0 / ppp * ppp.max(1.0).round(), col);
    let h = 5.0;
    match kind {
        Caption::Minimize => {
            p.line_segment([pos2(c.x - h, c.y), pos2(c.x + h, c.y)], st);
        }
        Caption::Maximize => {
            p.rect_stroke(Rect::from_center_size(c, Vec2::splat(2.0 * h)), 1.5, st, egui::StrokeKind::Middle);
        }
        Caption::Restore => {
            // Önde küçük kare, arkasında sağ üstten taşan ikinci karenin kenarı.
            let front = Rect::from_min_max(pos2(c.x - h, c.y - h + 2.0), pos2(c.x + h - 2.0, c.y + h));
            p.rect_stroke(front, 1.5, st, egui::StrokeKind::Middle);
            p.add(egui::Shape::line(vec![pos2(c.x - h + 2.0, front.top()), pos2(c.x - h + 2.0, c.y - h), pos2(c.x + h, c.y - h), pos2(c.x + h, c.y + h - 2.0), pos2(front.right(), c.y + h - 2.0)], st));
        }
        Caption::Close => {
            p.line_segment([pos2(c.x - h, c.y - h), pos2(c.x + h, c.y + h)], st);
            p.line_segment([pos2(c.x + h, c.y - h), pos2(c.x - h, c.y + h)], st);
        }
    }
}

/// Windows/Linux: çerçevesiz pencere kenarlardan ve köşelerden boyutlandırılır (sistem çerçevesi
/// yok; macOS'ta sistem halleder). Ekranın en üstünde, içerikten sonra eklenir ki tıklama ona gitsin.
pub(crate) fn resize_edges(ui: &egui::Ui) {
    // Telefonda pencere boyutlanmaz; ekran kenarlarındaki kaydırmalar içeriğe gitsin.
    if frame() != Frame::Own {
        return;
    }
    let (max, full) = ui.ctx().input(|i| (i.viewport().maximized.unwrap_or(false), i.viewport().fullscreen.unwrap_or(false)));
    if max || full {
        return;
    }
    use egui::{CursorIcon as C, ResizeDirection as D};
    let r = ui.ctx().content_rect();
    let (e, k) = (5.0, 12.0);
    let zones = [
        (Rect::from_min_max(r.left_top(), r.left_top() + vec2(k, k)), D::NorthWest, C::ResizeNwSe),
        (Rect::from_min_max(r.right_bottom() - vec2(k, k), r.right_bottom()), D::SouthEast, C::ResizeNwSe),
        (Rect::from_min_max(pos2(r.right() - k, r.top()), pos2(r.right(), r.top() + k)), D::NorthEast, C::ResizeNeSw),
        (Rect::from_min_max(pos2(r.left(), r.bottom() - k), pos2(r.left() + k, r.bottom())), D::SouthWest, C::ResizeNeSw),
        (Rect::from_min_max(r.left_top(), pos2(r.right(), r.top() + e)), D::North, C::ResizeVertical),
        (Rect::from_min_max(pos2(r.left(), r.bottom() - e), r.right_bottom()), D::South, C::ResizeVertical),
        (Rect::from_min_max(r.left_top(), pos2(r.left() + e, r.bottom())), D::West, C::ResizeHorizontal),
        (Rect::from_min_max(pos2(r.right() - e, r.top()), r.right_bottom()), D::East, C::ResizeHorizontal),
    ];
    for (i, (zone, dir, cursor)) in zones.into_iter().enumerate() {
        let resp = ui.interact(zone, egui::Id::NULL.with(("pencere-boyut", i)), Sense::drag()).on_hover_cursor(cursor);
        if resp.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::shots::smooth_app;

    /// Windows görünümü (Mac'te de çizilir): en üstte başlık şeridi (logo + ad solda, pencere
    /// düğmeleri sağda), uygulamanın geri kalanı şeridin altından başlar.
    /// `SOUNDIFY_TEST_SHOTS=<klasör> cargo test --lib chrome::tests -- --ignored`
    #[test]
    #[ignore]
    fn windows_frame() {
        let Some(dir) = std::env::var_os("SOUNDIFY_TEST_SHOTS").map(std::path::PathBuf::from) else { return };
        force(Some(Frame::Own));
        for (size, ppp, name, rail) in [(vec2(1280.0, 800.0), 1.25, "windows-1280", false), (vec2(900.0, 640.0), 1.0, "windows-900", false), (vec2(1280.0, 800.0), 1.25, "windows-dar", true)] {
            let mut h = smooth_app(size, ppp);
            h.state_mut().rail = rail;
            h.state().engine.state.lock().unwrap().update.available = Some(crate::update::Release {
                version: "9.9.9".into(),
                notes: String::new(),
                asset: ("Soundify-Kurulum-9.9.9.exe".into(), String::new()),
                sums: None,
                sig: None,
            });
            h.run_steps(30);
            let _ = std::fs::create_dir_all(&dir);
            h.render().expect("çizim").save(dir.join(format!("{name}.png"))).expect("kaydet");
        }
        force(None);
    }

    /// Windows'ta başlık şeridi var ve trafik ışıklarına yer ayrılmaz; macOS'ta tam tersi.
    #[test]
    fn band_on_windows_lights_on_mac() {
        force(Some(Frame::Own));
        assert_eq!(lights(), Vec2::ZERO);
        assert_eq!(band(), BAND_H);
        force(Some(Frame::Mac));
        assert!(lights().y > 0.0 && band() == 0.0);
        force(Some(Frame::Touch));
        assert_eq!(band(), 0.0, "telefonda pencere yok");
        force(None);
    }
}
