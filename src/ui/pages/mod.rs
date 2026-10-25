//! Sayfalar: içerik alanına çizilir (kabuk `shell`'de). Ortak parçalar burada: sayfa başlığı,
//! liste/albüm/sanatçı başlık bloğu, eylem çubuğu ve süzgeç kutusu.

mod album;
mod artist;
mod browse;
mod home;
mod library;
mod list;
mod now;
mod queue;
mod radio;
pub(crate) mod search;
mod settings;
mod stats;

use eframe::egui::{self, Align2, Color32, Rect, Vec2, pos2, vec2};

use super::{
    App, ds,
    kit::{self, button, button::IconButton},
};
use crate::icons::{self, Icon};

/// Başlık bloğunun kapağı.
pub(crate) enum Cover<'a> {
    Image(Option<&'a str>),
    Mosaic(&'a [String], Icon),
    Liked,
    Icon(Icon),
}

/// Başlık bloğundaki bilgi satırı: isteğe bağlı bağlantılı ad + düz metin.
pub(crate) struct Meta<'a> {
    pub link: Option<&'a str>,
    pub text: String,
}

impl App {
    /// Sayfa başlığı (h1) ve isteğe bağlı alt yazı.
    pub(crate) fn page_title(&self, ui: &mut egui::Ui, title: &str, sub: Option<&str>) {
        let w = ui.available_width();
        ui.add_space(ds::S2);
        let r = kit::space(ui, vec2(w, 36.0));
        kit::text(ui, r.left_center(), Align2::LEFT_CENTER, title, ds::h1(), ds::TEXT, w);
        if let Some(s) = sub {
            let r = kit::space(ui, vec2(w, 22.0));
            kit::text(ui, r.left_center(), Align2::LEFT_CENTER, s, ds::body(), ds::TEXT2, w);
        }
        ui.add_space(ds::S3);
    }

    /// Liste, albüm ve sanatçı sayfalarının başlık bloğu: kapak, tür, büyük başlık, açıklama,
    /// bilgi satırı. Kapak renginin yerine nötr bir degrade (tek tema). Bağlantı tıklandıysa true.
    pub(crate) fn detail_header(&mut self, ui: &mut egui::Ui, kind: &str, title: &str, desc: &str, cover: Cover, meta: Meta) -> bool {
        let w = ui.available_width();
        let compact = w < 620.0;
        let size = if compact { 140.0 } else { 196.0 };
        let r = kit::space(ui, vec2(w, size + 2.0 * ds::S6));
        kit::round_gradient(ui, r, ds::R_L, Color32::from_rgb(34, 34, 36), Color32::from_rgba_unmultiplied(22, 22, 22, 0), true);
        let c = Rect::from_min_size(r.min + Vec2::splat(ds::S6), Vec2::splat(size));
        kit::shadow(ui, c, ds::R_S, 30, [0, 10], Color32::from_black_alpha(120));
        match cover {
            Cover::Image(u) => self.image(ui, u, c, ds::R_S, ds::BOX),
            Cover::Mosaic(covers, ic) => self.mosaic(ui, covers, c, ds::R_S, ic),
            Cover::Liked => kit::liked_tile(ui, c, ds::R_S),
            Cover::Icon(ic) => kit::icon_tile(ui, c, ic, ds::R_S),
        }
        let x = c.right() + ds::S6;
        let tw = r.right() - x - ds::S6;
        kit::text(ui, pos2(x, c.top() + 18.0), Align2::LEFT_CENTER, kind, ds::small(), ds::TEXT, tw);
        let max = if compact { 30.0 } else { 52.0 };
        let fits = |px: f32| kit::galley(ui, title, crate::fonts::bold(px), ds::TEXT, f32::INFINITY).size().x <= tw;
        let px = [max, max * 0.75, max * 0.58].into_iter().find(|p| fits(*p)).unwrap_or(max * 0.58);
        let rows = if fits(px) { 1 } else { 2 };
        let ty = c.top() + 36.0;
        let th = kit::text_wrapped(ui, pos2(x, ty), title, crate::fonts::bold(px), ds::TEXT, tw, rows);
        let y = ty + th + ds::S2;
        if !desc.is_empty() && y + 20.0 < c.bottom() - 26.0 {
            kit::text(ui, pos2(x, y), Align2::LEFT_TOP, desc, ds::small(), ds::TEXT2, tw);
        }
        let my = c.bottom() - 10.0;
        let mut lx = x;
        let mut clicked = false;
        if let Some(name) = meta.link {
            let (lw, cl) = button::link(ui, pos2(lx, my), Align2::LEFT_CENTER, ("baslik-bag", name), name, ds::title_bold(), ds::TEXT, tw * 0.6);
            clicked = cl;
            lx += lw;
        }
        let rest = if meta.link.is_some() && !meta.text.is_empty() { format!("  •  {}", meta.text) } else { meta.text };
        kit::text(ui, pos2(lx, my), Align2::LEFT_CENTER, &rest, ds::small(), ds::TEXT2, (x + tw - lx).max(40.0));
        clicked
    }

    /// Eylem çubuğu: büyük yeşil oynat/duraklat, karıştırarak çal ve sağa yaslı ekler.
    /// Dönüş: (oynat, karıştır) tıklandı mı ve eklerin başlayacağı x.
    pub(crate) fn action_bar(&mut self, ui: &mut egui::Ui, salt: &str, playing: bool, enabled: bool) -> (bool, bool, Rect) {
        let w = ui.available_width();
        let r = kit::space(ui, vec2(w, 72.0));
        let center = pos2(r.left() + ds::S6 + 28.0, r.center().y);
        let mut play = false;
        let mut shuffle = false;
        if enabled {
            play = button::play_fab(ui, center, 56.0, ("eylem", salt), playing, if playing { "Duraklat" } else { "Çal" }).clicked();
            let sh = Rect::from_center_size(pos2(center.x + 62.0, center.y), Vec2::splat(40.0));
            shuffle = IconButton::new(Icon::Shuffle, "Karıştırarak çal").glyph(26.0).id(("eylem-karistir", salt)).show(ui, sh).clicked();
        } else {
            ui.painter().circle_filled(center, 28.0, kit::with_alpha(ds::GREEN, 70));
            icons::paint_at(ui.painter(), center + vec2(2.0, 0.0), 26.0, Icon::Play, Color32::from_black_alpha(160));
        }
        let rest = Rect::from_min_max(pos2(center.x + 96.0, r.top()), r.max);
        (play, shuffle, rest)
    }

    /// Liste içi süzgeç kutusu (sağa yaslı). Metin `self.filter`'da.
    pub(crate) fn filter_box(&mut self, ui: &mut egui::Ui, right_center: egui::Pos2) {
        let rect = Align2::RIGHT_CENTER.anchor_size(right_center, vec2(220.0, 36.0));
        ui.painter().rect_filled(rect, ds::R_S, ds::ITEM);
        icons::paint_at(ui.painter(), pos2(rect.left() + 18.0, rect.center().y), 16.0, Icon::Search, ds::TEXT2);
        let edit = egui::TextEdit::singleline(&mut self.filter)
            .frame(egui::Frame::NONE)
            .font(ds::body())
            .align(egui::Align2::LEFT_CENTER)
            .hint_text(egui::RichText::new("Listede ara").color(ds::TEXT2));
        let r = ui.put(Rect::from_min_max(pos2(rect.left() + 34.0, rect.top()), pos2(rect.right() - 8.0, rect.bottom())), edit);
        kit::label(&r, egui::Role::TextInput, "Listede ara");
        if r.has_focus() {
            ui.painter().rect_stroke(rect, ds::R_S, egui::Stroke::new(1.0, ds::TEXT3), egui::StrokeKind::Inside);
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.filter.clear();
                r.surrender_focus();
            }
        }
    }
}

/// Sayfa gövdesi: dikey kaydırma, altta nefes payı.
pub(crate) fn scroll<R>(ui: &mut egui::Ui, id: impl egui::AsIdSalt, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink(false)
        .show(ui, |ui| {
            let r = add(ui);
            ui.add_space(ds::S8);
            r
        })
        .inner
}
