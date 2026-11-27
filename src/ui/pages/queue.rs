//! Kuyruk: şimdi çalan, elle eklenenler ("Sırada": sürükleyip sırala, çıkar, temizle) ve
//! bağlamdan sıradakiler ("Sonraki: ‹liste›"); ikinci sekmede son çalınanlar. Çift tık ya da
//! Enter o parçaya atlar.

use eframe::egui::{self, Align2, pos2, vec2};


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
        let tab_id = ui.make_persistent_id("kuyruk-sekme");
        let mut tab: u8 = ui.data(|d| d.get_temp(tab_id)).unwrap_or(0);
        // Görünen alan: sıradaki 300 parça ve geçmiş yalnız ekrandaki satırlarla çizilir.
        super::scroll_vp(ui, "kuyruk", |ui, vp| {
            self.page_title(ui, t!("kuyruk.baslik"), None);
            let w = ui.available_width();
            let row = kit::space(ui, vec2(w, 40.0));
            let items: [(u8, &str, Option<Icon>); 2] = [(0, t!("kuyruk.siradakiler"), Some(Icon::Queue)), (1, t!("kuyruk.son_calinanlar"), Some(Icon::History))];
            if let Some(i) = button::segmented(ui, pos2(row.left(), row.center().y), "kuyruk-sekme", &items, tab) {
                tab = i;
                ui.data_mut(|d| d.insert_temp(tab_id, i));
                if i == 1 {
                    self.ensure_list(&crate::model::ListId::Recent);
                }
            }
            ui.add_space(ds::S3);
            if tab == 1 {
                let (recent, loading, _) = self.tracks_of(&crate::model::ListId::Recent);
                if recent.is_empty() {
                    if loading {
                        states::skeleton_rows(ui, 6);
                    } else {
                        states::empty(ui, "kuyruk-gecmis-bos", Icon::History, t!("sayfalar.gecmis_bos"), t!("sayfalar.gecmis_bos_ipucu"), None);
                    }
                    return;
                }
                let tl = TrackList::new("kuyruk-gecmis", PlayAs::List(crate::model::ListId::Recent));
                let rows: Vec<usize> = (0..recent.len()).collect();
                self.track_rows(ui, &tl, &recent, &rows, Some(vp));
                return;
            }
            let Some(cur) = current else {
                states::empty(ui, "kuyruk-bos", Icon::Queue, t!("kuyruk.bos"), t!("kuyruk.bos_ipucu"), None);
                return;
            };
            heading(ui, w, t!("kuyruk.simdi_caliyor"));
            let tl = TrackList { numbers: false, ..TrackList::new("kuyruk-simdi", PlayAs::Queue(vec![])) };
            self.track_rows(ui, &tl, std::slice::from_ref(&cur), &[0], None);

            if !manual.is_empty() {
                ui.add_space(ds::S4);
                let r = kit::space(ui, vec2(w, 34.0));
                kit::text(ui, r.left_center(), Align2::LEFT_CENTER, t!("kuyruk.sirada"), ds::h3(), ds::text(), w - 120.0);
                let (_, resp) = button::pill(ui, r.right_center(), Align2::RIGHT_CENTER, "kuyruk-temizle", t!("sayfalar.temizle"), None);
                if resp.on_hover_text(t!("kuyruk.temizle_ipucu")).clicked() {
                    self.engine.send(Cmd::QueueClear);
                }
                let items: Vec<QueueItem> = (0..manual.len()).map(QueueItem::Manual).collect();
                let tl = TrackList { queue_manual: manual.len(), ..TrackList::new("kuyruk-elle", PlayAs::Queue(items)) };
                let rows: Vec<usize> = (0..manual.len()).collect();
                self.track_rows(ui, &tl, &manual, &rows, Some(vp));
            }
            ui.add_space(ds::S4);
            heading(ui, w, &t!("kuyruk.sonraki", ad = ctx_name.unwrap_or_else(|| t!("kuyruk.kuyruk").into())));
            if upcoming.is_empty() {
                let r = kit::space(ui, vec2(w, 40.0));
                kit::text(ui, r.left_center() + vec2(ds::S4, 0.0), Align2::LEFT_CENTER, t!("kuyruk.liste_sonu"), ds::small(), ds::text2(), w);
            } else {
                let items: Vec<QueueItem> = upcoming.iter().map(|(p, _)| QueueItem::Context(*p)).collect();
                let tracks: Vec<Track> = upcoming.into_iter().map(|(_, t)| t).collect();
                let tl = TrackList::new("kuyruk-baglam", PlayAs::Queue(items));
                let rows: Vec<usize> = (0..tracks.len()).collect();
                self.track_rows(ui, &tl, &tracks, &rows, Some(vp));
            }
        });
    }
}

fn heading(ui: &mut egui::Ui, w: f32, s: &str) {
    let r = kit::space(ui, vec2(w, 34.0));
    kit::text(ui, r.left_center(), Align2::LEFT_CENTER, s, ds::h3(), ds::text2(), w);
}
