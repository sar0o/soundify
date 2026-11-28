//! Podcast'ler: "Bölümlerin" (daha sonra dinle), takip ettiğin podcast'ler ve podcast araması.
//! Şov sayfası ve bölüm listeleri liste sayfasıyla aynı (`ListId::Show`, `ListId::Episodes`):
//! bölümler orada çalınır, kuyruğa eklenir, Spotify Connect'e gider.

use eframe::egui::{self, Align2, Rect, pos2, vec2};

use super::scroll;
use crate::{
    engine::Cmd,
    icons::{self, Icon},
    model::{ListId, Show},
    ui::{
        App, Route, ds,
        kit::{
            self,
            card::{Art, Card},
            states,
        },
    },
};

impl App {
    pub(crate) fn podcasts_page(&mut self, ui: &mut egui::Ui) {
        let (followed, search) = {
            let st = self.engine.state.lock().unwrap();
            (st.podcasts.clone(), st.podcast_search.clone())
        };
        if followed.is_none() && self.requested_pages.insert("podcastler".into()) {
            self.engine.send(Cmd::LoadPodcasts);
        }
        let (saved, saved_loading, saved_err) = self.tracks_of(&ListId::Episodes);
        // Spotify bağlanmadan istendiyse bağlanınca motor yeniden dener: o arada "yükleniyor".
        let connecting = matches!(self.engine.state.lock().unwrap().spotify, crate::engine::Conn::Connecting);
        let saved_loading = saved_loading || (connecting && saved_err.is_some_and(|e| e == t!("motor.servis_henuz_baglanmadi")));
        if saved.is_empty() && !saved_loading && self.requested_pages.insert("bolumlerin".into()) {
            self.engine.send(Cmd::LoadList(ListId::Episodes));
        }
        scroll(ui, "podcastler", |ui| {
            self.page_title(ui, t!("podcast.baslik"), None);
            let w = ui.available_width();

            // Arama: yazmayı bırakınca Spotify'da podcast arar.
            let row = kit::space(ui, vec2(w.min(560.0), 44.0));
            ui.painter().rect_filled(row, row.height() / 2.0, ds::item());
            icons::paint_at(ui.painter(), pos2(row.left() + 22.0, row.center().y), 17.0, Icon::Search, ds::text2());
            let edit = egui::TextEdit::singleline(&mut self.podcast_query)
                .frame(egui::Frame::NONE)
                .font(ds::body())
                .align(Align2::LEFT_CENTER)
                .hint_text(egui::RichText::new(t!("podcast.ara")).color(ds::text3()));
            let r = kit::put(ui, "podcast-ara", Rect::from_min_max(pos2(row.left() + 44.0, row.top()), pos2(row.right() - 16.0, row.bottom())), edit);
            kit::label(&r, egui::Role::TextInput, t!("podcast.ara"));
            if r.has_focus() {
                ui.painter().rect_stroke(row, row.height() / 2.0, egui::Stroke::new(1.0, ds::text3()), egui::StrokeKind::Inside);
            }
            let now = ui.input(|i| i.time);
            if r.changed() {
                self.podcast_edit_at = Some(now);
            }
            if let Some(at) = self.podcast_edit_at {
                if now - at >= 0.4 {
                    self.podcast_edit_at = None;
                    let q = self.podcast_query.trim().to_string();
                    if !q.is_empty() && q != search.0 {
                        self.engine.send(Cmd::SearchPodcasts(q));
                    }
                } else {
                    ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(0.41 - (now - at)));
                }
            }
            let q = self.podcast_query.trim().to_string();
            if !q.is_empty() {
                kit::section(ui, "podcast-sonuc", &t!("podcast.sonuclar", q = q), None);
                if search.0 != q || search.1.is_empty() {
                    if search.0 == q {
                        let r = kit::space(ui, vec2(w, 40.0));
                        kit::text(ui, r.left_center(), Align2::LEFT_CENTER, t!("podcast.sonuc_yok"), ds::body(), ds::text2(), w);
                    } else {
                        states::skeleton_rows(ui, 2);
                    }
                } else {
                    self.show_cards(ui, "podcast-sonuc-kart", &search.1);
                }
            }

            // Bölümlerin: kartı bölüm listesine götürür.
            kit::section(ui, "bolumlerin", t!("podcast.bolumlerin"), None);
            let card = kit::space(ui, vec2(w, 96.0));
            let resp = kit::click(ui, card, "bolumlerin-kart", t!("podcast.bolumlerin"));
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            let r = ds::r_xl() as u8;
            kit::round_gradient(ui, card, egui::CornerRadius::same(r), ds::mix(ds::green(), ds::surface(), 0.55 - 0.1 * hv), ds::surface(), false);
            let ic = pos2(card.left() + 48.0, card.center().y);
            ui.painter().circle_filled(ic, 28.0, ds::green());
            icons::paint_at(ui.painter(), ic, 26.0, Icon::Microphone, ds::on_accent());
            kit::text(ui, pos2(card.left() + 92.0, card.center().y - 2.0), Align2::LEFT_BOTTOM, t!("podcast.bolumlerin"), ds::h3(), ds::text(), w - 200.0);
            let sub = if saved_loading && saved.is_empty() { t!("podcast.yukleniyor").to_string() } else if saved.is_empty() { t!("podcast.kayitli_yok").to_string() } else { super::n_episodes(saved.len()) };
            kit::text(ui, pos2(card.left() + 92.0, card.center().y + 4.0), Align2::LEFT_TOP, &sub, ds::body(), ds::text2(), w - 200.0);
            icons::paint_at(ui.painter(), pos2(card.right() - 32.0, card.center().y), 18.0, Icon::ChevronRight, ds::text2());
            if resp.clicked() {
                self.go(Route::List(ListId::Episodes));
            }

            // Takip ettiklerin.
            kit::section(ui, "takip-podcast", t!("podcast.takip"), None);
            match &followed {
                None => states::skeleton_rows(ui, 2),
                Some(Err(e)) => {
                    if states::error(ui, "podcast-hata", &t!("podcast.yuklenemedi", hata = e), true) {
                        self.engine.send(Cmd::LoadPodcasts);
                    }
                }
                Some(Ok(list)) if list.is_empty() => {
                    let r = kit::space(ui, vec2(w, 40.0));
                    kit::text(ui, r.left_center(), Align2::LEFT_CENTER, t!("podcast.takip_yok"), ds::body(), ds::text2(), w);
                }
                Some(Ok(list)) => self.show_cards(ui, "takip-podcast-kart", list),
            }
        });
    }

    /// Podcast kartları (ızgara): tıklanınca şov sayfası.
    fn show_cards(&mut self, ui: &mut egui::Ui, salt: &str, shows: &[Show]) {
        let cards: Vec<Card> = shows.iter().map(|s| Card::new(s.name.clone(), s.publisher.clone(), s.image.clone()).art(Art::Square)).collect();
        if let Some((i, o)) = self.card_grid(ui, salt, &cards, 160.0) {
            let id = ListId::Show(shows[i].uri.clone());
            if o.play {
                self.engine.send(Cmd::PlayFrom(id.clone(), 0));
            }
            if o.open || o.play {
                self.go(Route::List(id));
            }
        }
    }
}
