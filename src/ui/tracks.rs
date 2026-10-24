//! Parça tablosu: sanal kaydırma (sadece görünen satırlar çizilir), süzgeç, sağ tık menüsü.

use eframe::egui::{self, Align, Color32, Layout, RichText, Sense, Vec2};

use super::App;
use crate::{
    engine::Cmd,
    icons,
    model::{ListId, Source, Track, fmt_duration},
    theme::hex,
};

const ROW_H: f32 = 40.0;

impl App {
    /// Liste sayfası: başlık + süzgeç + tablo.
    pub(crate) fn list_page(&mut self, ui: &mut egui::Ui, id: &ListId) {
        let (tracks, loading, error) = self.list_snapshot(id);
        ui.horizontal(|ui| {
            ui.heading(self.list_title(id));
            ui.label(RichText::new(format!("{} parça", tracks.len())).color(self.subtext()));
            if loading {
                ui.spinner();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Listede süz…").desired_width(180.0));
            });
        });
        if let Some(e) = error {
            ui.colored_label(Color32::from_rgb(230, 90, 90), e);
        }
        ui.add_space(4.0);
        let f = self.filter.to_lowercase();
        let rows: Vec<usize> = (0..tracks.len())
            .filter(|&i| {
                f.is_empty() || {
                    let t = &tracks[i];
                    t.title.to_lowercase().contains(&f) || t.artist.to_lowercase().contains(&f)
                }
            })
            .collect();
        self.track_table(ui, id, &tracks, &rows);
    }

    pub(crate) fn list_snapshot(&self, id: &ListId) -> (Vec<Track>, bool, Option<String>) {
        let st = self.engine.state.lock().unwrap();
        let l = st.lists.get(id);
        (
            l.map(|l| l.tracks.clone()).unwrap_or_default(),
            l.is_some_and(|l| l.loading),
            l.and_then(|l| l.error.clone()),
        )
    }

    /// `rows`: gösterilecek satırların `tracks` içindeki indeksleri (süzgeç sonrası).
    /// Çift tık listeyi kuyruğa alıp o parçadan çalar.
    pub(crate) fn track_table(&mut self, ui: &mut egui::Ui, id: &ListId, tracks: &[Track], rows: &[usize]) {
        let now = self.engine.state.lock().unwrap().queue.current().map(|t| (t.source, t.id.clone()));
        let mut missing: Vec<String> = Vec::new();
        let subtext = self.subtext();
        let accent = hex(&self.t().accent);
        let surface = hex(&self.t().surface);
        egui::ScrollArea::vertical().id_salt(("tablo", id)).auto_shrink(false).show_rows(ui, ROW_H, rows.len(), |ui, range| {
            for &i in &rows[range] {
                let t = &tracks[i];
                if !t.is_loaded() && t.source == Source::Spotify {
                    missing.push(t.id.clone());
                }
                let playing_this = now.as_ref().is_some_and(|(s, tid)| *s == t.source && *tid == t.id);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(rect, 6, surface);
                }
                let mut row = ui.new_child(
                    egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(8.0, 4.0))).layout(Layout::left_to_right(Align::Center)),
                );
                row.label(RichText::new(format!("{:>4}", i + 1)).monospace().color(subtext));
                icons::dot(&mut row, self.source_color(t.source));
                self.cover(&mut row, t.artwork.as_deref(), 32.0);
                let title = if t.is_loaded() { t.title.clone() } else { "…".into() };
                row.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let mut rt = RichText::new(title);
                    if playing_this {
                        rt = rt.color(accent).strong();
                    }
                    ui.add(egui::Label::new(rt).truncate());
                    ui.add(egui::Label::new(RichText::new(&t.artist).small().color(subtext)).truncate());
                });
                row.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if t.duration_ms > 0 {
                        ui.label(RichText::new(fmt_duration(t.duration_ms)).color(subtext));
                    }
                });

                if resp.double_clicked() {
                    self.engine.send(Cmd::PlayFrom(id.clone(), i));
                }
                let t2 = t.clone();
                resp.context_menu(|ui| {
                    if ui.button("Çal").clicked() {
                        self.engine.send(Cmd::PlayFrom(id.clone(), i));
                        ui.close();
                    }
                    self.track_menu(ui, &t2);
                    if let ListId::Local(pid) = id {
                        ui.separator();
                        if ui.button("Bu listeden çıkar").clicked() {
                            self.engine.send(Cmd::RemoveFromLocal(*pid, i));
                            ui.close();
                        }
                    }
                });
            }
        });
        self.request_meta(missing);
    }
}
