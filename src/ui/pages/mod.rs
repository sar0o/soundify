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
pub(crate) mod profile;
mod settings;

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

/// Liste ve albüm başlığı.
pub(crate) struct Header<'a> {
    /// "Playlist", "Albüm · 2020"…
    pub kind: &'a str,
    pub title: &'a str,
    pub desc: &'a str,
    pub cover: Cover<'a>,
    /// Sahip ya da sanatçılar: her biri ayrı bağlantı.
    pub links: Vec<(String, super::Route)>,
    /// Bağlantıların önünde küçük yuvarlak fotoğraf (sanatçı portresi).
    pub avatar: Option<String>,
    /// "2020 • 24 şarkı, 1 sa 3 dk"
    pub meta: String,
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

    /// Liste ve albüm başlığı: kapağın baskın renginden zemine inen degrade (eylem çubuğunun
    /// arkasına da uzanır), gölgeli büyük kapak, tür, sığdırılan büyük başlık, açıklama,
    /// bağlantılı sahip/sanatçılar ve bilgi satırı. Tıklanan bağlantının rotası döner.
    pub(crate) fn detail_header(&mut self, ui: &mut egui::Ui, h: Header) -> Option<super::Route> {
        let w = ui.available_width();
        let compact = w < 620.0;
        let size = if compact { 148.0 } else { 224.0 };
        let neutral = Color32::from_rgb(70, 70, 78);
        let found = match &h.cover {
            Cover::Image(Some(u)) => super::images::cover_color(u),
            Cover::Mosaic(c, _) => c.first().and_then(|u| super::images::cover_color(u)),
            Cover::Liked => Some(Color32::from_rgb(30, 128, 76)),
            _ => None,
        };
        // Renk geldiğinde (kapak çözülünce) yumuşakça geçsin.
        let id = ui.make_persistent_id(("baslik-renk", h.title));
        let t = ds::anim(ui.ctx(), id, found.is_some(), ds::MED * 2.0);
        let base = ds::mix(neutral, found.unwrap_or(neutral), t);
        let r = kit::space(ui, vec2(w, size + 2.0 * ds::S6));
        // Degrade başlığın altına, eylem çubuğunun arkasına uzanır.
        let mid = ds::mix(base, ds::BG, 0.74);
        kit::round_gradient(ui, r, ds::R_XL, ds::mix(base, ds::BG, 0.38), mid, true);
        kit::round_gradient(ui, Rect::from_min_max(r.left_bottom(), pos2(r.right(), r.bottom() + 140.0)), 0.0, mid.gamma_multiply(0.6), Color32::TRANSPARENT, true);
        let c = Rect::from_min_size(r.min + Vec2::splat(ds::S6), Vec2::splat(size));
        kit::shadow(ui, c, ds::R_M, 40, [0, 16], Color32::from_black_alpha(150));
        match h.cover {
            Cover::Image(u) => self.image(ui, u, c, ds::R_M, ds::BOX),
            Cover::Mosaic(covers, ic) => self.mosaic(ui, covers, c, ds::R_M, ic),
            Cover::Liked => kit::liked_tile(ui, c, ds::R_M),
            Cover::Icon(ic) => kit::icon_tile(ui, c, ic, ds::R_M),
        }
        let x = c.right() + ds::S6;
        let tw = r.right() - x - ds::S6;
        // Alttan yukarı: bilgi satırı, açıklama, başlık, tür.
        let my = c.bottom() - 12.0;
        let mut lx = x;
        let mut clicked = None;
        if let Some(a) = &h.avatar {
            self.avatar(ui, Some(a), pos2(lx + 12.0, my), 12.0);
            lx += 32.0;
        }
        for (i, (name, route)) in h.links.iter().enumerate() {
            if i > 0 {
                lx += kit::text(ui, pos2(lx, my), Align2::LEFT_CENTER, ", ", ds::title_bold(), ds::TEXT, 20.0);
            }
            let (lw, cl) = button::link(ui, pos2(lx, my), Align2::LEFT_CENTER, ("baslik-bag", i), name, ds::title_bold(), ds::TEXT, (x + tw - lx).max(40.0));
            if cl {
                clicked = Some(route.clone());
            }
            lx += lw;
        }
        let rest = if h.links.is_empty() { h.meta.clone() } else if h.meta.is_empty() { String::new() } else { format!("  •  {}", h.meta) };
        kit::text(ui, pos2(lx, my), Align2::LEFT_CENTER, &rest, ds::body(), Color32::from_white_alpha(215), (x + tw - lx).max(40.0));
        let mut y = my - 18.0;
        if !h.desc.is_empty() {
            let g = kit::galley_wrapped(ui, h.desc, ds::body(), ds::TEXT2, tw, 2);
            y -= g.size().y + 2.0;
            ui.painter().galley(pos2(x, y), g, ds::TEXT2);
            y -= 8.0;
        }
        let max = if compact { 34.0 } else { 76.0 };
        let fits = |px: f32| kit::galley(ui, h.title, crate::fonts::bold(px), ds::TEXT, f32::INFINITY).size().x <= tw;
        let px = [max, max * 0.78, max * 0.6, max * 0.46].into_iter().find(|p| fits(*p)).unwrap_or(max * 0.46);
        let rows = if fits(px) { 1 } else { 2 };
        let g = kit::galley_wrapped(ui, h.title, crate::fonts::bold(px), ds::TEXT, tw, rows);
        y = (y - g.size().y).max(c.top() + 26.0);
        ui.painter().galley(pos2(x, y), g, ds::TEXT);
        kit::text(ui, pos2(x, y - 4.0), Align2::LEFT_BOTTOM, h.kind, ds::small(), ds::TEXT, tw);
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

/// Geliştirme: `SOUNDIFY_SCROLL=<nokta>` sayfayı o konuma kaydırır (ekran görüntüsünde
/// sayfanın altını görmek için).
pub(crate) fn dev_scroll(area: egui::ScrollArea) -> egui::ScrollArea {
    match std::env::var("SOUNDIFY_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
        Some(y) => area.vertical_scroll_offset(y),
        None => area,
    }
}

/// Sayfa gövdesi: dikey kaydırma, altta nefes payı.
pub(crate) fn scroll<R>(ui: &mut egui::Ui, id: impl egui::AsIdSalt, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    dev_scroll(egui::ScrollArea::vertical())
        .id_salt(id)
        .auto_shrink(false)
        .show(ui, |ui| {
            let r = add(ui);
            ui.add_space(ds::S8);
            r
        })
        .inner
}
