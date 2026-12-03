//! Çalma listesi (referansın kendisi): kartın üstünde kenardan kenara afiş, altında sütun
//! başlıkları ("# Başlık Albüm Eklenme tarihi Süre") ve gri tablo. Tablo kaydırıldıkça afiş
//! ince bir şeride daralır, sütun başlıkları onun altına yapışır. Afişte yalnız ⋯ ve iğne
//! (karıştır, kapak, listede ara ⋯ menüsünde); listede arama (⌘F) ve sıralama sütun
//! başlıklarının sağında, üzerine gelince ya da etkinken belirir. Tablonun altında Soundify
//! listelerinde parça bulucu ve önerilen parçalar.

use eframe::egui::{self, Align2, Color32, Rect, Stroke, pos2, vec2};

use super::spec::{BANNER_MINI, HEAD_H};
use crate::{
    icons::{self, Icon},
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
        let salt = format!("{id:?}");
        let full_h = super::kit::banner_h(card);
        // Tablonun grisi bütün kartta (afiş üstüne çizilir).
        ui.painter().rect_filled(card, super::prefs::card_r(), super::spec::GRAY);
        let mut off = 0.0f32;
        if v.tracks.is_empty() {
            let banner = Rect::from_min_size(card.min, vec2(card.width(), full_h));
            self.chill_list_banner(ui, banner, id, &v, &salt, 0.0);
            let body = Rect::from_min_max(pos2(card.left(), banner.bottom()), card.max).shrink2(vec2(PAD, ds::S5));
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
            c.set_clip_rect(body.intersect(ui.clip_rect()));
            self.list_empty(&mut c, id, &v);
            return;
        }
        // Satırlar: kaydırma alanı en daralmış afişin altından başlar; içeriğin başındaki boşluk
        // afişin daralabilen kısmı kadar. Böylece içerik afişle birlikte 1:1 kayar.
        let collapsible = full_h - BANNER_MINI;
        let rows_rect = Rect::from_min_max(pos2(card.left(), card.top() + BANNER_MINI + HEAD_H), card.max);
        let mut rows_ui = ui.new_child(egui::UiBuilder::new().id_salt(("chill-liste", &salt)).max_rect(rows_rect).layout(egui::Layout::top_down(egui::Align::Min)));
        rows_ui.set_clip_rect(rows_rect.intersect(ui.clip_rect()));
        // Tablo afişten az sonra solarak gelir.
        let since = (ui.input(|i| i.time) - self.route_changed_at) as f32;
        if !ds::reduced(ui.ctx()) && since < 0.4 {
            rows_ui.set_opacity(super::cover_fx::ease_out((since - 0.06) / 0.3).max(0.0));
            crate::ui::ds::tick(ui.ctx());
        }
        let outer_clip = ui.clip_rect();
        // Süzgeç (listede ara) değişince satırlar tablonun başından başlar: aşağıdayken yazılan
        // aramada eski kaydırma süzülmüş listenin boyunu aşıyordu. Afiş daralmışsa daralmış kalır
        // (arama kutusu yerinden oynamaz), yalnız satırlar başa gelir.
        let filter_key = ui.make_persistent_id(("chill-liste-suzgec", &salt));
        let last: Option<(String, f32)> = ui.data(|d| d.get_temp(filter_key));
        let mut area = crate::ui::pages::dev_scroll(egui::ScrollArea::vertical()).id_salt(("chill-liste-satir", &salt)).auto_shrink(false);
        if let Some(y) = last.and_then(|(f, at)| filter_reset_offset(&f, &self.filter, at, collapsible)) {
            area = area.vertical_scroll_offset(y);
        }
        area.show_viewport(&mut rows_ui, |ui, viewport| {
            crate::ui::pages::note_scroll(ui.ctx(), viewport.top());
            off = viewport.top().max(0.0);
            // Görünen kısım: daralan afişin ve sütun başlıklarının altı.
            let bh = (full_h - off).max(BANNER_MINI);
            let top = card.top() + bh + HEAD_H;
            ui.set_clip_rect(Rect::from_min_max(pos2(rows_rect.left(), top.max(rows_rect.top())), rows_rect.max).intersect(outer_clip));
            ui.add_space(collapsible);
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
        ui.data_mut(|d| d.insert_temp(filter_key, (self.filter.clone(), off)));
        let c = if collapsible > 1.0 { (off / collapsible).clamp(0.0, 1.0) } else { 0.0 };
        let bh = (full_h - off).max(BANNER_MINI);
        // Sütun başlıkları: afişin hemen altında (daralınca onunla birlikte yukarı çıkar).
        let head = Rect::from_min_size(pos2(card.left(), card.top() + bh), vec2(card.width(), HEAD_H));
        ui.painter().rect_filled(head, 0.0, super::spec::GRAY);
        if c > 0.02 {
            // Daralınca başlığın altında ince ayraç (satırlar altından kayıyor).
            ui.painter().hline(head.x_range().shrink(PAD - 8.0), head.bottom() - 0.5, Stroke::new(1.0, kit::with_alpha(ds::divider(), (255.0 * c.min(1.0)) as u8)));
        }
        let mut hu = ui.new_child(egui::UiBuilder::new().id_salt(("chill-liste-bas", &salt)).max_rect(head).layout(egui::Layout::top_down(egui::Align::Min)));
        hu.set_clip_rect(head.intersect(ui.clip_rect()));
        hu.add_space(HEAD_H - 52.0);
        self.track_header(&mut hu, &v.tl, v.sortable);
        self.chill_list_tools(ui, head, id, &v);
        self.chill_list_banner(ui, Rect::from_min_size(card.min, vec2(card.width(), full_h)), id, &v, &salt, c);
    }

    fn chill_list_banner(&mut self, ui: &mut egui::Ui, banner: Rect, id: &ListId, v: &crate::ui::pages::list::ListView, salt: &str, collapse: f32) {
        let mut h = v.hero(self, id, salt);
        h.collapse = collapse;
        let out = self.chill_banner(ui, banner, h, false);
        self.apply_list_hero(id, v, &out);
        if !matches!(id, ListId::Search) {
            kit::menu::animated(egui::Popup::menu(&out.menu), &out.menu, |ui| self.list_menu_body(ui, id));
        }
    }

    /// Sütun başlıklarının sağı: listede ara (açılır kutu) ve sıralama. Üzerine gelince ya da
    /// etkinken (arama yazılı, sıralama seçili, ⌘F) belirir; yoksa başlık referanstaki gibi yalın.
    fn chill_list_tools(&mut self, ui: &mut egui::Ui, head: Rect, id: &ListId, v: &crate::ui::pages::list::ListView) {
        if matches!(id, ListId::Search) {
            return;
        }
        let cy = head.top() + HEAD_H - 26.0;
        let hovered = ui.rect_contains_pointer(head);
        let focus_id = ui.make_persistent_id("chill-suzgec-odak");
        let focused = ui.memory(|m| m.has_focus(focus_id));
        let open = !self.filter.is_empty() || focused || self.find_focus;
        let show = ds::anim(ui.ctx(), egui::Id::NULL.with("chill-baslik-arac"), hovered || open || self.sort.is_some(), ds::FAST);
        if show <= 0.01 {
            return;
        }
        let mut x = head.right() - 22.0;
        let mut tools = ui.new_child(egui::UiBuilder::new().max_rect(head));
        tools.set_opacity(show);
        if v.sortable {
            self.sort_button(&mut tools, pos2(x, cy), true, &v.sort_cx);
            x -= 46.0;
        }
        let w = ds::anim(ui.ctx(), egui::Id::NULL.with("chill-arama-gen"), open, 0.22);
        let fw = 36.0 + 224.0 * w;
        let rect = Align2::RIGHT_CENTER.anchor_size(pos2(x, cy), vec2(fw, 36.0));
        if w < 0.05 {
            let resp = kit::click(&tools, rect, "chill-ara-ac", t!("sahne.listede_ara")).on_hover_text(t!("sahne.listede_ara"));
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            tools.painter().rect_filled(rect, 18.0, kit::with_alpha(super::spec::ROW_ON, (255.0 * hv) as u8));
            icons::paint_at(tools.painter(), rect.center(), 18.0, Icon::Search, ds::text2());
            if resp.clicked() {
                self.find_focus = true;
            }
            return;
        }
        tools.painter().rect_filled(rect, 18.0, Color32::from_white_alpha(if focused { 235 } else { 190 }));
        icons::paint_at(tools.painter(), pos2(rect.left() + 18.0, cy), 16.0, Icon::Search, ds::text2());
        if w > 0.6 {
            let edit = egui::TextEdit::singleline(&mut self.filter).id(focus_id).frame(egui::Frame::NONE).font(ds::body()).text_color(ds::text()).align(Align2::LEFT_CENTER).hint_text(egui::RichText::new(t!("sahne.listede_ara")).color(ds::text3()));
            let r = kit::put(&mut tools, "chill-suzgec", Rect::from_min_max(pos2(rect.left() + 36.0, rect.top()), pos2(rect.right() - 12.0, rect.bottom())), edit);
            kit::label(&r, egui::Role::TextInput, t!("sahne.listede_ara"));
            if std::mem::take(&mut self.find_focus) {
                r.request_focus();
            }
            if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.filter.clear();
                r.surrender_focus();
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !self.filter.trim().is_empty() {
                self.filter_play = true;
            }
        }
    }
}

/// Süzgeç değiştiyse ve tablo afişin altından daha aşağı kaydırılmışsa satırların başına dönülecek
/// kaydırma (afişin daralabilen kısmı); yoksa `None` (kaydırmaya dokunulmaz).
pub(crate) fn filter_reset_offset(last_filter: &str, filter: &str, last_off: f32, collapsible: f32) -> Option<f32> {
    (last_filter.trim() != filter.trim() && last_off > collapsible).then_some(collapsible.max(0.0))
}

#[cfg(test)]
mod tests {
    use super::filter_reset_offset;

    #[test]
    fn filter_change_scrolls_rows_back_to_table_top() {
        assert_eq!(filter_reset_offset("", "dra", 4_000.0, 189.0), Some(189.0), "aşağıdayken aranınca satırlar başa");
        assert_eq!(filter_reset_offset("dra", "drak", 900.0, 189.0), Some(189.0));
        assert_eq!(filter_reset_offset("dra", "dra", 4_000.0, 189.0), None, "süzgeç aynıyken kaydırmaya dokunulmaz");
        assert_eq!(filter_reset_offset("dra ", "dra", 4_000.0, 189.0), None, "boşluk süzgeci değiştirmez");
        assert_eq!(filter_reset_offset("", "dra", 120.0, 189.0), None, "afiş daralırken (tablo başı görünürken) dokunulmaz");
    }
}
