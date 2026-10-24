//! Sağdaki kuyruk paneli: şimdi çalan ve sıradakiler (çift tıkla oraya atla).

use eframe::egui::{self, RichText, Sense};

use super::App;
use crate::{engine::Cmd, icons, model::Track};

impl App {
    pub(crate) fn queue_panel(&mut self, ui: &mut egui::Ui) {
        let (current, upcoming): (Option<Track>, Vec<(usize, Track)>) = {
            let st = self.engine.state.lock().unwrap();
            (st.queue.current().cloned(), st.queue.upcoming(200).map(|(p, t)| (p, t.clone())).collect())
        };
        ui.add_space(8.0);
        ui.heading("Kuyruk");
        if let Some(t) = current {
            ui.label(RichText::new("Şimdi çalıyor").small().color(self.subtext()));
            ui.horizontal(|ui| {
                icons::dot(ui, self.source_color(t.source));
                ui.add(egui::Label::new(RichText::new(&t.title).strong()).truncate());
            });
        }
        ui.separator();
        ui.label(RichText::new("Sıradakiler").small().color(self.subtext()));
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (pos, t) in upcoming {
                let label = if t.is_loaded() { format!("{} — {}", t.title, t.artist) } else { "…".into() };
                let r = ui.horizontal(|ui| {
                    icons::dot(ui, self.source_color(t.source));
                    ui.add(egui::Label::new(label).truncate().sense(Sense::click()))
                });
                if r.inner.double_clicked() {
                    self.engine.send(Cmd::JumpQueue(pos));
                }
            }
        });
    }
}
