//! iPhone: GPU efektleri (glow/OpenGL) yok; iOS'ta eframe Metal (wgpu) ile çalışır. Her efekt
//! "kullanılamıyor" döner, çağıranlar düz boyama yedeğine düşer (masaüstündeki `Failed` yolu).

use eframe::egui::{self, Color32, Rect};

#[derive(Clone, Default)]
pub(crate) struct Gfx;

/// Akışkan zeminin paleti: [zemin, renk 1, renk 2, vurgu], 0..1.
pub(crate) type Palette4 = [[f32; 3]; 4];

impl Gfx {
    pub(crate) fn fluid(&self, _ui: &egui::Ui, _rect: Rect, _radius: f32, _t: f32, _pal: Palette4) -> bool {
        false
    }

    pub(crate) fn glass(&self, _ui: &egui::Ui, _rect: Rect, _radius: f32, _tint: Color32, _blur: f32) -> bool {
        false
    }

    pub(crate) fn glass_failed(&self) -> bool {
        true
    }
}
