//! Profil ve istatistikler: Soundify'da (yerel geçmişten) toplam dinleme, en çok dinlenen
//! sanatçılar ve parçalar. Gizli oturumdaki dinlemeler sayılmaz.

use eframe::egui::{self, Align2, pos2, vec2};

use super::scroll;
use crate::{
    icons::Icon,
    model::ListId,
    ui::{
        App, Route,
        data::fmt_long,
        ds,
        kit::{
            self,
            card::{Art, Card},
            states,
            track::{PlayAs, TrackList},
        },
    },
};

impl App {
    pub(crate) fn stats_page(&mut self, ui: &mut egui::Ui) {
        let (name, img) = self.profile();
        // Sayılar diskten: birkaç saniyede bir tazelenir.
        let id = ui.make_persistent_id("istatistik-onbellek");
        let t = ui.input(|i| i.time);
        type Cached = (f64, (u32, u64, u32), Vec<(String, String, u32, Option<String>)>);
        let cached: Option<Cached> = ui.data(|d| d.get_temp(id));
        let ((plays, ms, distinct), artists) = match cached {
            Some((at, s, a)) if t - at < 5.0 => (s, a),
            _ => {
                let s = self.engine.db.listen_stats().unwrap_or_default();
                let a = self.engine.db.top_artists_by_plays(12).unwrap_or_default();
                ui.data_mut(|d| d.insert_temp(id, (t, s, a.clone())));
                (s, a)
            }
        };
        let (top, loading, _) = self.tracks_of(&ListId::Top);
        scroll(ui, "istatistik", |ui| {
            let w = ui.available_width();
            let head = kit::space(ui, vec2(w, 196.0));
            kit::round_gradient(ui, head, ds::R_L, egui::Color32::from_rgb(34, 34, 36), egui::Color32::from_rgba_unmultiplied(22, 22, 22, 0), true);
            let c = pos2(head.left() + ds::S6 + 74.0, head.center().y);
            ui.painter().circle_filled(c, 74.0, ds::BOX);
            if img.is_some() {
                self.avatar(ui, img.as_deref(), c, 74.0);
            } else {
                crate::icons::paint_at(ui.painter(), c, 56.0, Icon::User, ds::TEXT2);
            }
            let x = c.x + 100.0;
            kit::text(ui, pos2(x, head.center().y - 40.0), Align2::LEFT_CENTER, "Profil", ds::small(), ds::TEXT, w);
            kit::text(ui, pos2(x, head.center().y), Align2::LEFT_CENTER, &name, crate::fonts::bold(44.0), ds::TEXT, w - x + head.left() - 24.0);
            let line = format!("Soundify'da {} dinleme  •  {} farklı parça  •  toplam {}", plays, distinct, fmt_long(ms));
            kit::text(ui, pos2(x, head.center().y + 40.0), Align2::LEFT_CENTER, &line, ds::body(), ds::TEXT2, w - x + head.left() - 24.0);

            if plays == 0 && top.is_empty() {
                states::empty(ui, "ist-bos", Icon::Stats, "Henüz istatistik yok", "En az 30 saniye dinlediğin parçalar sayılır. Gizli oturumdaki dinlemeler yazılmaz.", None);
                return;
            }
            if !artists.is_empty() {
                kit::section(ui, "ist-sanatci", "En çok dinlediğin sanatçılar", None);
                let images = self.top_artists();
                let cards: Vec<Card> = artists
                    .iter()
                    .map(|(n, k, p, art)| {
                        let image = images.iter().find(|a| &a.key == k).and_then(|a| a.image.clone()).or_else(|| art.clone());
                        Card::new(n, format!("{p} dinleme"), image).art(Art::Round)
                    })
                    .collect();
                if let Some((i, o)) = self.card_row(ui, "ist-sanatci", &cards, 150.0)
                    && (o.open || o.play)
                {
                    if o.play {
                        self.autoplay = Some(artists[i].1.clone());
                    }
                    self.go(Route::Artist(artists[i].1.clone()));
                }
            }
            kit::section(ui, "ist-parca", "En çok dinlediğin parçalar", None);
            if top.is_empty() && loading {
                states::skeleton_rows(ui, 5);
            }
            let tl = TrackList { added: false, ..TrackList::new("ist-parca", PlayAs::List(ListId::Top)) };
            let rows: Vec<usize> = (0..top.len().min(50)).collect();
            self.track_rows(ui, &tl, &top, &rows, None);
        });
    }
}
