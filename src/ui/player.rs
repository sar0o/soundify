//! Alt oynatıcı çubuğu: çalan parça, kontroller, ilerleme, ses, kuyruk ve tam ekran düğmeleri.

use eframe::egui::{self, Align, Color32, Layout, RichText, Sense, Vec2};

use super::{App, Route};
use crate::{
    engine::Cmd,
    icons::{self, Icon},
    model::fmt_duration,
    queue::Repeat,
    theme::hex,
};

impl App {
    pub(crate) fn player_bar(&mut self, ui: &mut egui::Ui) {
        let (track, playing, buffering, pos, volume, shuffle, repeat, toast) = {
            let st = self.engine.state.lock().unwrap();
            (
                st.queue.current().cloned(),
                st.playing,
                st.buffering,
                st.position_ms(),
                st.volume,
                st.queue.shuffle,
                st.queue.repeat,
                st.toast.as_ref().map(|(m, _)| m.clone()),
            )
        };
        let accent = hex(&self.t().accent);
        let subtext = self.subtext();
        let text = hex(&self.t().text);

        ui.columns(3, |cols| {
            // Sol: çalan parça (kapağa tıklayınca tam ekran)
            cols[0].horizontal(|ui| {
                if let Some(t) = &track {
                    if self.cover(ui, t.artwork.as_deref(), 56.0).on_hover_text("Şimdi çalıyor").clicked() {
                        self.go(Route::NowPlaying);
                    }
                    ui.vertical(|ui| {
                        ui.add_space(8.0);
                        ui.add(egui::Label::new(RichText::new(if t.is_loaded() { &t.title } else { "…" }).strong()).truncate());
                        ui.horizontal(|ui| {
                            icons::dot(ui, self.source_color(t.source));
                            ui.add(egui::Label::new(RichText::new(&t.artist).small().color(subtext)).truncate());
                        });
                    });
                }
            });

            // Orta: kontroller + ilerleme
            let ui = &mut cols[1];
            ui.vertical_centered(|ui| {
                ui.horizontal(|ui| {
                    let w = 26.0 * 2.0 + 28.0 * 2.0 + 38.0 + 4.0 * 8.0;
                    ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                    self.transport(ui, playing, buffering, shuffle, repeat, accent, subtext, text);
                });
                let dur = track.as_ref().map(|t| t.duration_ms).unwrap_or(0).max(1);
                ui.horizontal(|ui| self.seek_bar(ui, pos, dur, subtext));
            });

            // Sağ: ses, kuyruk, tam ekran
            cols[2].with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icons::button(ui, Icon::Expand, 24.0, subtext, None).on_hover_text("Şimdi çalıyor").clicked() {
                    self.go(Route::NowPlaying);
                }
                if ui.selectable_label(self.show_queue, "Kuyruk").clicked() {
                    self.show_queue = !self.show_queue;
                }
                let mut v = volume;
                ui.spacing_mut().slider_width = 100.0;
                if ui.add(egui::Slider::new(&mut v, 0.0..=1.0).show_value(false)).changed() {
                    self.engine.send(Cmd::SetVolume(v));
                }
                let (vr, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                icons::paint(ui.painter(), vr, Icon::Volume, subtext);
                if let Some(msg) = &toast {
                    ui.add(egui::Label::new(RichText::new(msg).small().color(Color32::from_rgb(240, 160, 80))).truncate());
                }
            });
        });
    }

    /// Karıştır / önceki / oynat / sonraki / tekrar. Tam ekran sayfası da kullanıyor.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn transport(
        &mut self,
        ui: &mut egui::Ui,
        playing: bool,
        buffering: bool,
        shuffle: bool,
        repeat: Repeat,
        accent: Color32,
        subtext: Color32,
        text: Color32,
    ) {
        let tint = |on: bool| if on { accent } else { subtext };
        if icons::button(ui, Icon::Shuffle, 26.0, tint(shuffle), None).on_hover_text("Karıştır").clicked() {
            self.engine.send(Cmd::ToggleShuffle);
        }
        if icons::button(ui, Icon::Prev, 28.0, text, None).clicked() {
            self.engine.send(Cmd::Prev);
        }
        let icon = if buffering { Icon::Wait } else if playing { Icon::Pause } else { Icon::Play };
        if icons::button(ui, icon, 38.0, hex(&self.t().bg), Some(text)).clicked() {
            self.engine.send(Cmd::TogglePlay);
        }
        if icons::button(ui, Icon::Next, 28.0, text, None).clicked() {
            self.engine.send(Cmd::Next);
        }
        let (ri, rh) = match repeat {
            Repeat::Off => (Icon::Repeat, "Tekrar: kapalı"),
            Repeat::All => (Icon::Repeat, "Tekrar: liste"),
            Repeat::One => (Icon::RepeatOne, "Tekrar: tek parça"),
        };
        if icons::button(ui, ri, 26.0, tint(repeat != Repeat::Off), None).on_hover_text(rh).clicked() {
            self.engine.send(Cmd::CycleRepeat);
        }
    }

    pub(crate) fn seek_bar(&mut self, ui: &mut egui::Ui, pos: u64, dur: u64, subtext: Color32) {
        let shown = self.seek_drag.map(|f| (f as f64 * dur as f64) as u64).unwrap_or(pos.min(dur));
        ui.label(RichText::new(fmt_duration(shown)).small().color(subtext));
        let mut frac = self.seek_drag.unwrap_or((pos as f32 / dur as f32).min(1.0));
        ui.spacing_mut().slider_width = (ui.available_width() - 44.0).max(60.0);
        let r = ui.add(egui::Slider::new(&mut frac, 0.0..=1.0).show_value(false));
        if r.dragged() {
            self.seek_drag = Some(frac);
        }
        if r.drag_stopped() || (r.clicked() && self.seek_drag.is_none()) {
            self.engine.send(Cmd::Seek((frac as f64 * dur as f64) as u64));
            self.seek_drag = None;
        }
        ui.label(RichText::new(fmt_duration(dur)).small().color(subtext));
    }
}
