//! Bildirimler: oynatıcının hemen üstünde, içerik alanının ortasında yığılır. Motorun ve
//! arayüzün bildirimleri aynı kuyruktan (`State::toasts`) gelir; süreleri motorda dolar.

use eframe::egui::{self, Align2, Color32, Rect, Vec2, pos2, vec2};

use super::galley;
use crate::{
    engine::ToastKind,
    icons::{self, Icon},
    ui::{App, ds},
};

impl App {
    /// `area`: içerik alanı (bildirimler alt kenarının ortasına yerleşir).
    pub(crate) fn toasts(&mut self, ui: &egui::Ui, area: Rect) {
        let toasts = self.engine.state.lock().unwrap().toasts.clone();
        if toasts.is_empty() {
            return;
        }
        let layer = egui::LayerId::new(egui::Order::Tooltip, ui.scope_id().with("bildirimler"));
        let painter = ui.ctx().layer_painter(layer);
        let mut y = area.bottom() - ds::S4;
        for t in toasts.iter().rev() {
            let (icon, col) = match t.kind {
                ToastKind::Success => (Icon::CheckCircle, ds::GREEN),
                ToastKind::Error => (Icon::Warning, ds::DANGER),
                ToastKind::Info => (Icon::Info, ds::TEXT2),
            };
            let max_w = (area.width() - 64.0).min(520.0);
            let g = galley(ui, &t.text, ds::body(), ds::TEXT, max_w - 52.0);
            let size = vec2(g.size().x + 56.0, 44.0);
            // Belirirken aşağıdan kayarak gelir (hareket azaltıldıysa doğrudan).
            let age = t.at.elapsed().as_secs_f32();
            let k = if ds::reduced(ui.ctx()) { 1.0 } else { (age / ds::MED).min(1.0) };
            if k < 1.0 {
                ui.ctx().request_repaint();
            }
            let rect = Align2::CENTER_BOTTOM.anchor_size(pos2(area.center().x, y + (1.0 - k) * 12.0), size);
            let alpha = (k * 255.0) as u8;
            let bg = Color32::from_rgba_unmultiplied(40, 40, 42, alpha);
            let sh = egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha((0.5 * alpha as f32) as u8) };
            painter.add(sh.as_shape(rect, egui::CornerRadius::same(22)));
            painter.rect_filled(rect, 22.0, bg);
            icons::paint(&painter, Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), Vec2::splat(20.0)), icon, col.gamma_multiply(k));
            painter.galley(pos2(rect.left() + 42.0, rect.center().y - g.size().y / 2.0), g, ds::TEXT);
            y = rect.top() - ds::S2;
            // Süresi dolunca yeniden çizim gerekli (motor kaldırınca zaten çizer).
            ui.ctx().request_repaint_after(t.ttl().saturating_sub(t.at.elapsed()));
        }
    }
}
