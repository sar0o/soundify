//! Yerleşimler: her tema bir referans tasarımın (design/refs/) birebir karşılığı olan tam
//! bir istemci. Ana sayfa ve çerçeve (kenar çubuğu, üst çubuk, oynatıcı) yerleşime özgü;
//! diğer sayfalar `pages`'ten, yerleşimin içerik alanına yerleşir.

mod chill;
pub(crate) mod focus;
mod gece;
mod glass;
mod muzes;
mod radio;

use eframe::egui::{self, Align2, Color32, FontId, Key, Rect, Vec2, pos2, vec2};

use super::{
    App, Route,
    data::{Now, fmt_ago},
    widgets,
};
use crate::{engine::Cmd, fonts::bold, icons, icons::Icon, theme::LayoutKind};

/// Arkadaş etkinliği penceresinin renkleri (her tema kendi paletini verir).
pub(crate) struct PopStyle {
    pub bg: Color32,
    pub fg: Color32,
    pub sub: Color32,
    pub accent: Color32,
    pub hover: Color32,
}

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

    /// Zil/arkadaş düğmesinin altında açılan "Arkadaş etkinliği" penceresi. Ön katmanda
    /// çizilir; dışarı tıklayınca ya da Esc ile kapanır (açan düğme kendisi kapatır).
    pub(crate) fn friends_popover(&mut self, ui: &mut egui::Ui, anchor: Rect, s: PopStyle) {
        if !self.friends_pop {
            return;
        }
        let screen = ui.max_rect();
        let friends = self.friends();
        let w = 340.0;
        let h = (friends.len().max(1) as f32 * 64.0 + 62.0).min(screen.bottom() - anchor.bottom() - 24.0);
        let x = (anchor.right() - w).clamp(screen.left() + 12.0, screen.right() - w - 12.0);
        let pop = Rect::from_min_size(pos2(x, anchor.bottom() + 10.0), vec2(w, h));
        let layer = egui::LayerId::new(egui::Order::Foreground, ui.scope_id().with("arkadas-pop"));
        let mut fg = ui.new_child(egui::UiBuilder::new().max_rect(pop).layer_id(layer));
        widgets::shadow(&fg, pop, 16.0, 28, [0, 12], Color32::from_black_alpha(80));
        fg.painter().rect_filled(pop, 16.0, s.bg);
        widgets::text(&fg, pop.min + vec2(18.0, 26.0), Align2::LEFT_CENTER, "Arkadaş etkinliği", bold(16.0), s.fg, w - 36.0);
        let inner = Rect::from_min_max(pop.min + vec2(8.0, 48.0), pop.max - vec2(8.0, 8.0));
        let now_ms = chrono::Utc::now().timestamp_millis();
        let mut play = None;
        widgets::vscroll(&mut fg, inner, "arkadas-pop-liste", |ui| {
            let rw = inner.width() - 4.0;
            if friends.is_empty() {
                let (r, _) = widgets::alloc(ui, vec2(rw, 56.0));
                widgets::text_wrapped(ui, r.min + vec2(10.0, 6.0), "Arkadaşların bir şey dinlediğinde burada görünür.", FontId::proportional(13.5), s.sub, rw - 20.0, 2);
            }
            for (i, f) in friends.iter().enumerate() {
                let (r, resp) = widgets::alloc(ui, vec2(rw, 60.0));
                if resp.hovered() {
                    ui.painter().rect_filled(r, 10.0, s.hover);
                }
                let c = pos2(r.left() + 30.0, r.center().y);
                self.avatar(ui, f.image.as_deref().or(f.cover.as_deref()), c, 20.0, s.hover);
                let tw = r.width() - 110.0;
                widgets::text(ui, pos2(c.x + 32.0, r.center().y - 1.0), Align2::LEFT_BOTTOM, &f.track, bold(14.0), s.fg, tw);
                widgets::text(ui, pos2(c.x + 32.0, r.center().y + 2.0), Align2::LEFT_TOP, &format!("{} · {}", f.artist, f.name), FontId::proportional(12.5), s.sub, tw);
                if now_ms - f.at < 10 * 60 * 1000 {
                    widgets::eq_bars(ui, Rect::from_center_size(pos2(r.right() - 22.0, r.center().y), Vec2::splat(13.0)), s.accent, true);
                } else {
                    widgets::text(ui, pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, &fmt_ago(f.at), FontId::proportional(11.5), s.sub, 70.0);
                }
                if resp.on_hover_text("Bu parçayı çal").clicked() {
                    play = Some(i);
                }
            }
        });
        if let Some(i) = play {
            self.play_friend(&friends[i]);
        }
        let outside = ui.input(|i| i.pointer.any_click() && i.pointer.interact_pos().is_some_and(|p| !pop.contains(p) && !anchor.contains(p)));
        if outside || ui.input(|i| i.key_pressed(Key::Escape)) {
            self.friends_pop = false;
        }
    }

    /// İlerleme çubuğu: sürüklerken yalnız konumu gösterir (`seek_drag`), bırakınca ya da
    /// tıklayınca bir kez atlar. Her karede Seek göndermek motorda desteyi baştan açtırıyordu.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn seek_bar(&mut self, ui: &egui::Ui, rect: Rect, id: &str, now: &Now, track: Color32, fill: Color32, knob: Option<(Color32, f32)>, thickness: f32) {
        let frac = self.seek_drag.unwrap_or(now.frac());
        let v = widgets::slider(ui, rect, id, frac, track, fill, knob, thickness);
        self.seek_input(ui, v, now);
    }

    /// Özel çizilen çubuklar (dalga formu) için: `v` bu karede tıklanan/sürüklenen konum.
    pub(crate) fn seek_input(&mut self, ui: &egui::Ui, v: Option<f32>, now: &Now) {
        let down = ui.input(|i| i.pointer.primary_down());
        let target = match (v, self.seek_drag) {
            (Some(f), _) if down => {
                self.seek_drag = Some(f);
                None
            }
            (Some(f), _) => Some(f),
            (None, Some(f)) if !down => Some(f),
            _ => None,
        };
        if let Some(f) = target {
            self.seek_drag = None;
            if now.dur > 0 {
                self.engine.send(Cmd::Seek((f as f64 * now.dur as f64) as u64));
            }
        }
    }

    /// Yeni karışık playlist için boş bir ad ("Karışık playlist N"; silinenlerle çakışmaz).
    pub(crate) fn new_local_name(&self) -> String {
        let taken: std::collections::HashSet<String> = self.locals().into_iter().map(|p| p.name).collect();
        (1..).map(|n| format!("Karışık playlist {n}")).find(|n| !taken.contains(n)).unwrap()
    }

    /// Ses simgesine tıklama: sessize al / eski seviyeye dön.
    pub(crate) fn toggle_mute(&mut self, volume: f32) {
        match self.muted_from.take() {
            Some(v) => self.engine.send(Cmd::SetVolume(v)),
            // Kaydırıcıyla sıfıra indirilmiş: tıklama sesi geri açsın.
            None if volume <= 0.0 => self.engine.send(Cmd::SetVolume(0.5)),
            None => {
                self.muted_from = Some(volume.max(0.05));
                self.engine.send(Cmd::SetVolume(0.0));
            }
        }
    }
}
