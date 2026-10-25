//! Yerleşimler: her tema bir referans tasarımın (design/refs/) birebir karşılığı olan tam
//! bir istemci. Ana sayfa ve çerçeve (kenar çubuğu, üst çubuk, oynatıcı) yerleşime özgü;
//! diğer sayfalar `pages`'ten, yerleşimin içerik alanına yerleşir.

mod chill;
pub(crate) mod focus;
mod gece;
mod glass;
mod muzes;
mod radio;

use eframe::egui::{self, Color32, FontId, Key, Rect, Vec2};

use super::{App, Route};
use crate::{engine::Cmd, icons, icons::Icon, theme::LayoutKind};

impl App {
    pub(crate) fn render_layout(&mut self, ui: &mut egui::Ui) {
        let screen = ui.max_rect();
        match self.t().layout {
            LayoutKind::Gece => self.layout_gece(ui, screen),
            LayoutKind::Chill => self.layout_chill(ui, screen),
            LayoutKind::Glass => self.layout_glass(ui, screen),
            LayoutKind::Muzes => self.layout_muzes(ui, screen),
            LayoutKind::Radio => self.layout_radio(ui, screen),
            LayoutKind::Focus => self.layout_focus(ui, screen),
        }
    }

    /// Ana sayfa dışındaki sayfaları verilen alanda çiz (kırpılmış).
    pub(crate) fn content(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        self.page(&mut child);
    }

    /// Yerleşimlerin arama kutusu: çerçeveyi yerleşim çizer, burası metin alanı ve davranış.
    /// Enter → iki serviste ara ve arama sayfasına git.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn search_field(&mut self, ui: &mut egui::Ui, rect: Rect, hint: &str, bg: Color32, fg: Color32, hint_col: Color32, radius: f32, font: FontId) {
        ui.painter().rect_filled(rect, radius, bg);
        let icon = Rect::from_center_size(rect.left_center() + egui::vec2(rect.height() * 0.55, 0.0), Vec2::splat(rect.height() * 0.42));
        icons::paint(ui.painter(), icon, Icon::Search, hint_col);
        let text_rect = Rect::from_min_max(egui::pos2(icon.right() + 10.0, rect.top()), egui::pos2(rect.right() - 12.0, rect.bottom()));
        let edit = egui::TextEdit::singleline(&mut self.search)
            .frame(egui::Frame::NONE)
            .font(font)
            .text_color(fg)
            .align(egui::Align2::LEFT_CENTER)
            .hint_text(egui::RichText::new(hint).color(hint_col));
        let r = ui.put(text_rect, edit);
        if self.search_focus {
            r.request_focus();
            self.search_focus = false;
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !self.search.trim().is_empty() {
            self.engine.send(Cmd::Search(self.search.clone()));
            self.go(Route::Search);
        }
    }

    /// Ses simgesine tıklama: sessize al / eski seviyeye dön.
    pub(crate) fn toggle_mute(&mut self, volume: f32) {
        match self.muted_from.take() {
            Some(v) => self.engine.send(Cmd::SetVolume(v)),
            None => {
                self.muted_from = Some(volume.max(0.05));
                self.engine.send(Cmd::SetVolume(0.0));
            }
        }
    }
}
