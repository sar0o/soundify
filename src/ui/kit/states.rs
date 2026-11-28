//! Yükleniyor (iskelet), boş ve hata durumları: her sayfada aynı görünüm.

use eframe::egui::{self, Align2, Color32, Rect, Vec2, vec2};

use super::{button, space, text};
use crate::{
    icons::{self, Icon},
    ui::ds,
};

/// İskelet kutusu: içerik gelene kadar yerini tutar (sayfa sonradan kaymaz). Hafifçe nabız
/// atar; hareket azaltıldıysa durağan.
pub(crate) fn skeleton(ui: &egui::Ui, rect: Rect, radius: f32) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    // Parıltı dalgası: soldan sağa (biraz da yukarıdan aşağı) ekran boyunca akar; her iskelet
    // dalga üstünden geçerken parlar (hepsinin birden yanıp sönmesi yerine).
    let col = if ds::reduced(ui.ctx()) {
        ds::item()
    } else {
        let t = ui.input(|i| i.time) as f32;
        crate::ui::ds::tick(ui.ctx());
        let screen = ui.ctx().content_rect();
        let phase = (rect.center().x - screen.left()) / screen.width().max(1.0) * 0.8 + (rect.center().y - screen.top()) / screen.height().max(1.0) * 0.35;
        let d = (t * 0.7 - phase).rem_euclid(1.5);
        let glow = if d < 0.5 { (d / 0.5 * std::f32::consts::PI).sin() } else { 0.0 };
        ds::mix(ds::item(), ds::hover(), 0.25 + 0.75 * glow)
    };
    ui.painter().rect_filled(rect, radius, col);
}

/// İskelet parça satırları.
pub(crate) fn skeleton_rows(ui: &mut egui::Ui, n: usize) {
    let w = ui.available_width();
    for i in 0..n {
        let r = space(ui, vec2(w, ds::row_h()));
        let cover = Rect::from_center_size(egui::pos2(r.left() + 76.0, r.center().y), Vec2::splat(40.0));
        skeleton(ui, cover, 4.0);
        let tw = (w * 0.35).min(320.0) * (1.0 - (i % 3) as f32 * 0.15);
        skeleton(ui, Rect::from_min_size(egui::pos2(cover.right() + 14.0, r.center().y - 12.0), vec2(tw, 10.0)), 5.0);
        skeleton(ui, Rect::from_min_size(egui::pos2(cover.right() + 14.0, r.center().y + 4.0), vec2(tw * 0.6, 9.0)), 5.0);
    }
}

/// Boş durum: ikon, başlık, açıklama ve isteğe bağlı eylem düğmesi. Eylem tıklandıysa true.
pub(crate) fn empty(ui: &mut egui::Ui, id: &str, icon: Icon, title: &str, hint: &str, action: Option<&str>) -> bool {
    let w = ui.available_width();
    let h = if action.is_some() { 230.0 } else { 180.0 };
    let r = space(ui, vec2(w, h));
    let c = r.center_top() + vec2(0.0, 52.0);
    ui.painter().circle_filled(c, 34.0, ds::item());
    icons::paint_at(ui.painter(), c, 30.0, icon, ds::text2());
    text(ui, c + vec2(0.0, 56.0), Align2::CENTER_TOP, title, ds::h3(), ds::text(), w - 40.0);
    let tw = (w - 40.0).min(440.0);
    super::text_wrapped_centered(ui, egui::pos2(c.x, c.y + 86.0), hint, ds::body(), ds::text2(), tw, 2);
    if let Some(a) = action {
        let (_, resp) = button::pill(ui, c + vec2(0.0, 150.0), Align2::CENTER_TOP, ("bos", id), a, None);
        return resp.clicked();
    }
    false
}

/// Hata: kısa açıklama + "Tekrar dene". Tıklandıysa true.
pub(crate) fn error(ui: &mut egui::Ui, id: &str, msg: &str, retry: bool) -> bool {
    let w = ui.available_width();
    let r = space(ui, vec2(w, if retry { 64.0 } else { 44.0 }));
    let row = Rect::from_min_size(r.min, vec2(w.min(720.0), 44.0));
    ui.painter().rect_filled(row, ds::r_s(), ds::mix(ds::bg(), ds::danger(), 0.16));
    icons::paint_at(ui.painter(), egui::pos2(row.left() + 22.0, row.center().y), 18.0, Icon::Warning, ds::danger());
    // Düğme önce yerleşir; yazı onun soluna sığacak kadar kısalır.
    let mut tw = row.width() - 56.0;
    let mut clicked = false;
    if retry {
        let (pr, resp) = button::pill(ui, row.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, ("hata", id), t!("ortak.tekrar_dene"), Some(Icon::Refresh));
        tw = pr.left() - ds::S3 - (row.left() + 42.0);
        clicked = resp.clicked();
    }
    text(ui, egui::pos2(row.left() + 42.0, row.center().y), Align2::LEFT_CENTER, msg, ds::body(), ds::text(), tw);
    clicked
}

/// Dönen yay (yükleniyor; oynat düğmesinin çevresinde arabellek göstergesi).
pub(crate) fn arc_spinner(ui: &egui::Ui, center: egui::Pos2, r: f32, color: Color32) {
    let t = if ds::reduced(ui.ctx()) { 0.0 } else { ui.input(|i| i.time) as f32 };
    let start = t * 5.0;
    let n = 24;
    let pts: Vec<egui::Pos2> = (0..=n)
        .map(|i| {
            let a = start + i as f32 / n as f32 * 4.4;
            center + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    ui.painter().add(egui::Shape::line(pts, egui::Stroke::new(2.0, color)));
    if !ds::reduced(ui.ctx()) {
        crate::ui::ds::tick(ui.ctx());
    }
}
