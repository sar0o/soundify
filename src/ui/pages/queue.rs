//! Kuyruk: şimdi çalan, elle eklenenler ("Sırada": sürükleyip sırala, çıkar, temizle) ve
//! bağlamdan sıradakiler ("Sonraki: ‹liste›"). Çift tık ya da Enter o parçaya atlar.

use eframe::egui::{self, Align2, vec2};

use super::scroll;
use crate::{
    engine::Cmd,
    icons::Icon,
    model::Track,
    queue::QueueItem,
    ui::{
        App, ds,
        kit::{
            self, button, states,
            track::{PlayAs, TrackList},
        },
    },
};

impl App {
    pub(crate) fn queue_page(&mut self, ui: &mut egui::Ui) {
        let (current, manual, upcoming, ctx_name) = {
            let st = self.engine.state.lock().unwrap();
            (
                st.queue.current().cloned(),
                st.queue.manual().cloned().collect::<Vec<Track>>(),
                st.queue.upcoming(300).map(|(p, t)| (p, t.clone())).collect::<Vec<(usize, Track)>>(),
                st.context.as_ref().map(|c| c.name.clone()),
            )
        };
        scroll(ui, "kuyruk", |ui| {
            self.page_title(ui, "Kuyruk", None);
            let Some(cur) = current else {
                states::empty(ui, "kuyruk-bos", Icon::Queue, "Kuyruk boş", "Bir liste çal ya da parçaya sağ tıklayıp “Kuyruğa ekle”yi seç.", None);
                return;
            };
            let w = ui.available_width();
            heading(ui, w, "Şimdi çalıyor");
            let tl = TrackList { numbers: false, ..TrackList::new("kuyruk-simdi", PlayAs::Queue(vec![])) };
            self.track_rows(ui, &tl, std::slice::from_ref(&cur), &[0], None);

            if !manual.is_empty() {
                ui.add_space(ds::S4);
                let r = kit::space(ui, vec2(w, 34.0));
                kit::text(ui, r.left_center(), Align2::LEFT_CENTER, "Sırada", ds::h3(), ds::TEXT, w - 120.0);
                let (_, resp) = button::pill(ui, r.right_center(), Align2::RIGHT_CENTER, "kuyruk-temizle", "Temizle", None);
                if resp.on_hover_text("Elle eklediğin parçaları kuyruktan çıkar").clicked() {
                    self.engine.send(Cmd::QueueClear);
                }
                let items: Vec<QueueItem> = (0..manual.len()).map(QueueItem::Manual).collect();
                let tl = TrackList { queue_manual: manual.len(), ..TrackList::new("kuyruk-elle", PlayAs::Queue(items)) };
                let rows: Vec<usize> = (0..manual.len()).collect();
                self.track_rows(ui, &tl, &manual, &rows, None);
            }
            ui.add_space(ds::S4);
            heading(ui, w, &format!("Sonraki: {}", ctx_name.unwrap_or_else(|| "kuyruk".into())));
            if upcoming.is_empty() {
                let r = kit::space(ui, vec2(w, 40.0));
                kit::text(ui, r.left_center() + vec2(ds::S4, 0.0), Align2::LEFT_CENTER, "Bu listenin sonuna gelindi. Otomatik oynatma açıksa benzer parçalarla devam eder.", ds::small(), ds::TEXT2, w);
            } else {
                let items: Vec<QueueItem> = upcoming.iter().map(|(p, _)| QueueItem::Context(*p)).collect();
                let tracks: Vec<Track> = upcoming.into_iter().map(|(_, t)| t).collect();
                let tl = TrackList::new("kuyruk-baglam", PlayAs::Queue(items));
                let rows: Vec<usize> = (0..tracks.len()).collect();
                self.track_rows(ui, &tl, &tracks, &rows, None);
            }
        });
    }
}

fn heading(ui: &mut egui::Ui, w: f32, s: &str) {
    let r = kit::space(ui, vec2(w, 34.0));
    kit::text(ui, r.left_center(), Align2::LEFT_CENTER, s, ds::h3(), ds::TEXT2, w);
}
