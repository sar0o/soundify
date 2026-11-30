//! Çalma listesi (referansın kendisi): kartın üstünde kenardan kenara afiş, altında sabit sütun
//! başlıkları ("# Başlık Albüm Eklenme tarihi Süre") ve kayan buzlu tablo. Afişin alt satırında
//! karıştır, iğne, kapak, takip; sağında listede ara ve sıralama. Tablonun altında Soundify
//! listelerinde parça bulucu ve önerilen parçalar.

use eframe::egui::{self, Align2, Rect, pos2, vec2};

use crate::{
    model::ListId,
    ui::{App, ds, kit},
};

/// Tablonun yatay iç boşluğu (afişle aynı hizada).
pub(crate) const PAD: f32 = 32.0;

impl App {
    pub(crate) fn chill_list(&mut self, ui: &mut egui::Ui, card: Rect, id: &ListId) {
        let mut v = self.list_view(id);
        v.tl.chill = true;
        v.tl.pad = PAD;
        let banner = Rect::from_min_size(card.min, vec2(card.width(), super::kit::banner_h(card)));
        let salt = format!("{id:?}");
        let out = self.chill_banner(ui, banner, v.hero(self, id, &salt), false);
        self.apply_list_hero(id, &v, &out);
        if !matches!(id, ListId::Search) {
            kit::menu::animated(egui::Popup::menu(&out.menu), &out.menu, |ui| self.list_menu_body(ui, id));
        }
        if let Some(tr) = out.tools {
            // Afişin üstünde: koyu kipte (beyaz yazılı) süzgeç ve sıralama.
            let _dark = ds::dark_scope();
            let mut right = tr.right();
            if v.sortable {
                let w = self.sort_button_width(ui);
                let compact = tr.width() < w + 200.0;
                self.sort_button(ui, pos2(right, tr.center().y), compact, &v.sort_cx);
                right -= if compact { 40.0 } else { w } + ds::S3;
            }
            let fw = (right - tr.left()).min(220.0);
            if fw >= 140.0 {
                self.chill_filter(ui, pos2(right, tr.center().y), fw);
                right -= fw + ds::S3;
            }
            if matches!(id, ListId::LikedAll) && right - tr.left() >= 320.0 {
                self.liked_source_picker(ui, pos2(right - 320.0, tr.center().y));
            }
        }
        let body = Rect::from_min_max(pos2(card.left(), banner.bottom()), card.max);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("chill-liste", &salt)).max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(body.intersect(ui.clip_rect()));
        if v.tracks.is_empty() {
            let inner = body.shrink2(vec2(PAD, ds::S5));
            let mut c = child.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
            self.list_empty(&mut c, id, &v);
            return;
        }
        child.add_space(ds::S3);
        self.track_header(&mut child, &v.tl, v.sortable);
        let rows_top = child.cursor().top();
        let rows_rect = Rect::from_min_max(pos2(body.left(), rows_top), body.max);
        let mut rows_ui = child.new_child(egui::UiBuilder::new().max_rect(rows_rect).layout(egui::Layout::top_down(egui::Align::Min)));
        rows_ui.set_clip_rect(rows_rect.intersect(ui.clip_rect()));
        crate::ui::pages::dev_scroll(egui::ScrollArea::vertical()).id_salt(("chill-liste-satir", &salt)).auto_shrink(false).show_viewport(&mut rows_ui, |ui, viewport| {
            crate::ui::pages::note_scroll(ui.ctx(), viewport.top());
            if v.rows.is_empty() {
                let w = ui.available_width();
                let r = kit::space(ui, vec2(w, 60.0));
                kit::text(ui, r.left_center() + vec2(PAD, 0.0), Align2::LEFT_CENTER, &t!("liste.eslesme_yok", q = self.filter), ds::body(), ds::text2(), w);
                return;
            }
            let tracks = v.tracks.clone();
            self.track_rows(ui, &v.tl, &tracks, &v.rows, Some(viewport));
            egui::Frame::NONE.inner_margin(egui::Margin::symmetric(PAD as i8, 0)).show(ui, |ui| {
                ui.add_space(ds::S5);
                self.list_after_rows(ui, id, &v);
                ui.add_space(ds::S8);
            });
        });
    }
}
