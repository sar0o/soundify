//! Açılış ekranı: uygulama açılırken kısa süre ortada Soundify logosu (masaüstü ve telefon).
//! Logo hafifçe belirip büyür, kısa durur, sonra ekranın tamamı söner. Testlerde ve ekran
//! görüntüsü kipinde yok. Açıkken arkası girdi almaz (`App::update`).

use eframe::egui::{self, Color32, Rect, Vec2};

use crate::ui::{App, ds};

/// Logo belirir (0–IN), durur (–HOLD), ekran söner (–END). Saniye.
const IN: f32 = 0.18;
const HOLD: f32 = 0.55;
const END: f32 = 0.85;

fn start(ctx: &egui::Context) -> Option<f64> {
    let forced = std::env::var_os("SOUNDIFY_ACILIS").is_some();
    if !forced && (cfg!(test) || std::env::var_os("SOUNDIFY_SHOT").is_some()) {
        return None;
    }
    let id = egui::Id::NULL.with("acilis-ekrani");
    let now = ctx.input(|i| i.time);
    Some(ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || now)))
}

/// Logo dokusu: bir kez çözülür (görsel yükleyicisine bağlı kalmadan, ilk karede hazır).
fn logo(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::NULL.with("acilis-logo");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let img = image::load_from_memory(include_bytes!("../../assets/icon-256.png")).map(|i| i.to_rgba8()).unwrap_or_default();
    let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
    let t = ctx.load_texture("acilis-logo", ci, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

impl App {
    /// Açılış ekranı hâlâ görünüyor mu?
    pub(crate) fn splash_on(&self, ctx: &egui::Context) -> bool {
        start(ctx).is_some_and(|t0| ((ctx.input(|i| i.time) - t0) as f32) < END || std::env::var("SOUNDIFY_ACILIS").as_deref() == Ok("dur"))
    }

    pub(crate) fn splash(&mut self, ctx: &egui::Context) {
        let Some(t0) = start(ctx) else { return };
        let mut t = (ctx.input(|i| i.time) - t0) as f32;
        // Ekran görüntüsü testleri için: SOUNDIFY_ACILIS=dur logoyu tam görünür tutar.
        if std::env::var("SOUNDIFY_ACILIS").as_deref() == Ok("dur") {
            t = IN + 0.01;
        }
        if t >= END {
            return;
        }
        let reduced = ds::reduced(ctx);
        let fade = if t < HOLD { 1.0 } else { 1.0 - ((t - HOLD) / (END - HOLD)).clamp(0.0, 1.0) };
        let k_in = if reduced { 1.0 } else { (t / IN).clamp(0.0, 1.0) };
        let e = 1.0 - (1.0 - k_in).powi(3);
        let screen = ctx.viewport_rect();
        let size = 88.0 * (0.94 + 0.06 * e);
        let rect = Rect::from_center_size(screen.center(), Vec2::splat(size));
        let alpha = (e * fade).clamp(0.0, 1.0);
        // Kayıtlı bir alan: egui yalnız alanı olan katmanları ekrana basar; tıklamaları da yutar.
        egui::Area::new(egui::Id::NULL.with("acilis-katman"))
            .order(egui::Order::Tooltip)
            .fixed_pos(screen.min)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_clip_rect(screen);
                let _ = ui.allocate_rect(screen, egui::Sense::click());
                let bg = ds::bg();
                ui.painter().rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), (255.0 * fade) as u8));
                let tex = logo(ui.ctx());
                egui::Image::new((tex.id(), tex.size_vec2()))
                    .corner_radius(size * 0.22)
                    .tint(Color32::from_white_alpha((255.0 * alpha) as u8))
                    .paint_at(ui, rect);
            });
        crate::ui::ds::tick(ctx);
    }
}
