//! Pencere çerçevesi uygulamanın içinde: ayrı bir sistem başlık çubuğu yok.
//!
//! macOS'ta sistemin trafik ışıkları içeriğin üstünde durur (tam boy içerik görünümü); köşeye
//! yapışık değil, üst çubuktaki geri/ileri düğmeleriyle aynı satırda (bkz. `macos.rs`).
//! Kenar çubuğu o satırı boş bırakır. Windows/Linux'ta çerçeve tamamen kapalı, küçült/büyüt/kapat
//! düğmelerini biz çiziyoruz. Her iki durumda pencere, yerleşimin üst şeridinden sürüklenir.

use eframe::egui::{self, Color32, Rect, Sense, Vec2, ViewportCommand, pos2, vec2};

use super::{App, ds};
use crate::icons::{self, Icon};

/// Trafik ışıkları (macOS): ilk düğmenin sol kenarı ve düğmelerin dikey ortası (üst çubuğun
/// düğme satırıyla aynı).
pub const LIGHTS_X: f32 = 22.0;
pub const LIGHTS_CY: f32 = ds::TOPBAR_H / 2.0 - 2.0;
/// Kenar çubuğunun üstünde trafik ışıklarına bırakılan alan.
pub const LIGHTS: Vec2 = if cfg!(target_os = "macos") { vec2(LIGHTS_X + 60.0, LIGHTS_CY + 12.0) } else { vec2(0.0, 0.0) };

impl App {
    /// Üst şeridi sürüklenebilir yap: sürükle = pencereyi taşı, çift tık = sistemin tercihi
    /// (macOS'ta "başlık çubuğuna çift tıklayınca": büyüt, küçült ya da hiçbir şey).
    /// Etkileşimli öğeler (düğmeler) bu şeridin üstünde çizildikleri için tıklamaları onlara gider.
    pub(crate) fn drag_strip(&self, ui: &mut egui::Ui, rect: Rect, salt: &str) {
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
