//! Albüm: kapağın bulanığından afiş, solda kare kapak, dev başlık, sanatçı bağlantısı ve
//! avatarı; altta kaydet / radyo / karıştır / ⋯. Altında buzlu tablo (kapaksız), çıkış tarihi ve
//! telif, "Sanatçının diğerleri" kart şeridi.

use eframe::egui::{self, Align2, Rect, pos2, vec2};

use super::list::PAD;
use crate::ui::{App, Route, ds, kit, pages::artist::album_cards};

impl App {
    pub(crate) fn chill_album(&mut self, ui: &mut egui::Ui, card: Rect, key: &str) {
        let mut v = self.album_view(key);
        if v.missing() {
            let inner = card.shrink(PAD);
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
            self.album_missing(&mut c, &v);
            return;
        }
        v.tl.chill = true;
        v.tl.pad = PAD;
        let banner = Rect::from_min_size(card.min, vec2(card.width(), super::kit::banner_h(card)));
        let mut hero = v.hero();
        hero.tools = v.tracks.len() > 8;
        let out = self.chill_banner(ui, banner, hero, true);
        self.apply_album_hero(&v, &out);
        if let Some(tr) = out.tools {
            self.chill_filter(ui, tr.right_center(), tr.width().min(240.0));
        }
        let body = Rect::from_min_max(pos2(card.left(), banner.bottom()), card.max);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("chill-album", key)).max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(body.intersect(ui.clip_rect()));
        child.add_space(ds::S3);
        self.track_header(&mut child, &v.tl, false);
        let rows_rect = Rect::from_min_max(pos2(body.left(), child.cursor().top()), body.max);
        let mut rows_ui = child.new_child(egui::UiBuilder::new().max_rect(rows_rect).layout(egui::Layout::top_down(egui::Align::Min)));
        rows_ui.set_clip_rect(rows_rect.intersect(ui.clip_rect()));
        crate::ui::pages::dev_scroll(egui::ScrollArea::vertical()).id_salt(("chill-album-satir", key)).auto_shrink(false).show_viewport(&mut rows_ui, |ui, viewport| {
            crate::ui::pages::note_scroll(ui.ctx(), viewport.top());
            if v.page.is_none() {
                let w = ui.available_width();
                let r = kit::space(ui, vec2(w, 30.0));
                let note = if v.loading { t!("album.yukleniyor_not") } else { t!("album.kutuphane_not") };
                kit::text(ui, r.left_center() + vec2(PAD, 0.0), Align2::LEFT_CENTER, note, ds::small(), ds::text2(), w);
            }
            if v.rows.is_empty() && !v.tracks.is_empty() {
                let w = ui.available_width();
                let r = kit::space(ui, vec2(w, 50.0));
                kit::text(ui, r.left_center() + vec2(PAD, 0.0), Align2::LEFT_CENTER, &t!("liste.eslesme_yok", q = self.filter.trim()), ds::body(), ds::text2(), w);
            }
            let tracks = v.tracks.clone();
            self.track_rows(ui, &v.tl, &tracks, &v.rows, Some(viewport));
            egui::Frame::NONE.inner_margin(egui::Margin::symmetric(PAD as i8, 0)).show(ui, |ui| {
                let credits = v.credits();
                if !credits.is_empty() {
                    ui.add_space(ds::S5);
                    let w = ui.available_width();
                    for (i, line) in credits.iter().enumerate() {
                        let r = kit::space(ui, vec2(w, 22.0));
                        kit::text(ui, r.left_center(), Align2::LEFT_CENTER, line, if i == 0 { ds::body() } else { ds::small() }, ds::text2(), w);
                    }
                }
                if !v.more.is_empty() {
                    let first = v.artist.split(", ").next().unwrap_or(&v.artist).to_string();
                    if super::kit::section(ui, "chill-album-diger", &t!("album.diskografi", ad = first), Some(t!("album.sanatci_sayfasi"))) {
                        self.go(Route::Artist(v.artist_key.clone()));
                    }
                    let cards = album_cards(&v.more);
                    if let Some((i, o)) = self.chill_card_row(ui, "chill-album-diger", &cards, 172.0)
                        && (o.open || o.play)
                    {
                        self.open_more(&v, i, o.play);
                    }
                }
                ui.add_space(ds::S8);
            });
        });
    }
}
