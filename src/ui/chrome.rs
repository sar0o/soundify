//! Pencere çerçevesi uygulamanın içinde: ayrı bir sistem başlık çubuğu yok.
//!
//! macOS'ta sistemin trafik ışıkları içeriğin üstünde, sol üstte durur (tam boy içerik görünümü);
//! yerleşimler o köşeyi boş bırakır. Windows/Linux'ta çerçeve tamamen kapalı, küçült/büyüt/kapat
//! düğmelerini biz çiziyoruz. Her iki durumda pencere, yerleşimin üst şeridinden sürüklenir.

use eframe::egui::{self, Color32, Rect, Sense, Vec2, ViewportCommand, pos2, vec2};

use super::App;
use crate::icons::{self, Icon};

/// Trafik ışıklarının kapladığı alan (macOS): yerleşimler sol üstte bu kadar yer bırakır.
pub const LIGHTS: Vec2 = if cfg!(target_os = "macos") { vec2(78.0, 34.0) } else { vec2(0.0, 0.0) };

impl App {
    /// Üst şeridi sürüklenebilir yap: sürükle = pencereyi taşı, çift tık = büyüt/eski boyut.
    /// Etkileşimli öğeler (düğmeler) bu şeridin üstünde çizildikleri için tıklamaları onlara gider.
    pub(crate) fn drag_strip(&self, ui: &mut egui::Ui, rect: Rect) {
        let resp = ui.interact(rect, ui.scope_id().with("pencere-surukle"), Sense::click_and_drag());
        if resp.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if resp.double_clicked() {
            let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!max));
        }
    }

    /// Windows/Linux: sağ üstte küçült / büyüt / kapat. macOS'ta sistem düğmeleri kullanılır.
    pub(crate) fn window_buttons(&self, ui: &mut egui::Ui, top_right: egui::Pos2, fg: Color32) {
        if cfg!(target_os = "macos") {
            return;
        }
        let size = vec2(44.0, 32.0);
        for (i, (icon, cmd)) in [
            (Icon::Close, ViewportCommand::Close),
            (Icon::Maximize, ViewportCommand::Maximized(!ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false)))),
            (Icon::Minimize, ViewportCommand::Minimized(true)),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::from_min_size(pos2(top_right.x - size.x * (i as f32 + 1.0), top_right.y), size);
            let resp = ui.interact(r, ui.scope_id().with(("pencere-dugme", i)), Sense::click());
            if resp.hovered() {
                let bg = if icon == Icon::Close { Color32::from_rgb(232, 17, 35) } else { fg.gamma_multiply(0.12) };
                ui.painter().rect_filled(r, 0, bg);
            }
            let col = if resp.hovered() && icon == Icon::Close { Color32::WHITE } else { fg };
            icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(14.0)), icon, col);
            if resp.clicked() {
                ui.ctx().send_viewport_cmd(cmd);
            }
        }
    }
}
