//! Tema derisi: dinamik vurgu rengi ve bulanık kapak dokusu. Yüzeyleri her yerleşim
//! kendisi çizer (layouts/); burası onların ortak kullandığı kapak verisini hazırlar.

use eframe::egui::{self, Color32, Rect, TextureHandle, TextureOptions, pos2};

use super::App;
use crate::theme::hex;

impl App {
    /// Geçerli vurgu: tema dinamikse ve kapak paleti varsa kapağın canlı rengi.
    pub(crate) fn accent(&self) -> Color32 {
        if self.t().dynamic_accent
            && let Some(b) = &self.engine.state.lock().unwrap().backdrop
        {
            let [r, g, bl] = b.vibrant;
            return Color32::from_rgb(r, g, bl);
        }
        hex(&self.t().accent)
    }

    /// Her karenin başında: kapak dokusunu tazele, vurgu değiştiyse egui görünümünü yeniden uygula.
    pub(crate) fn sync_skin(&mut self, ctx: &egui::Context) {
        let backdrop = self.engine.state.lock().unwrap().backdrop.clone();
        if let Some(b) = backdrop
            && self.backdrop_tex.as_ref().is_none_or(|(g, _)| *g != b.generation)
        {
            let img = egui::ColorImage::from_rgba_unmultiplied(b.size, &b.rgba);
            let tex = ctx.load_texture("kapak-arka-plan", img, TextureOptions::LINEAR);
            self.backdrop_tex = Some((b.generation, tex));
        }
        let accent = self.accent();
        if self.applied_accent != Some(accent) {
            self.t().apply(ctx, Some(accent));
            self.applied_accent = Some(accent);
        }
    }

    pub(crate) fn backdrop(&self) -> Option<&TextureHandle> {
        self.backdrop_tex.as_ref().map(|(_, t)| t)
    }

    /// Kare dokuyu ekranı dolduracak şekilde (taşanı kırparak) eşleyen UV dikdörtgeni.
    pub(crate) fn cover_uv(screen: Rect) -> Rect {
        let aspect = screen.width() / screen.height().max(1.0);
        if aspect >= 1.0 {
            let h = 1.0 / aspect;
            Rect::from_min_max(pos2(0.0, 0.5 - h / 2.0), pos2(1.0, 0.5 + h / 2.0))
        } else {
            let w = aspect;
            Rect::from_min_max(pos2(0.5 - w / 2.0, 0.0), pos2(0.5 + w / 2.0, 1.0))
        }
    }
}
