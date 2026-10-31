//! Hextech (League of Legends) görünümü: renkler ve çizim parçaları (`design/lol/STIL.md`).
//! İlk olarak mini oynatıcıda kullanılır. Riot'un varlıkları gömülmez; tarz çizimle üretilir:
//! ince cilalı altın çerçeveler, koyu teal zemin, "Match Found" halkasındaki gibi parlayan
//! teal ilerleme yayı ve altın halkalı daire düğmeler.

use std::f32::consts::{PI, TAU};

use eframe::egui::{self, Color32, CornerRadius, Painter, Pos2, Rect, Sense, Shape, Stroke, Vec2, pos2, vec2};

use crate::icons::{self, Icon};

pub const BG0: Color32 = Color32::from_rgb(0x01, 0x0a, 0x13);
pub const BG1: Color32 = Color32::from_rgb(0x09, 0x14, 0x28);
pub const BG2: Color32 = Color32::from_rgb(0x0a, 0x32, 0x3c);
pub const GOLD1: Color32 = Color32::from_rgb(0x78, 0x5a, 0x28);
pub const GOLD2: Color32 = Color32::from_rgb(0xc8, 0x9b, 0x3c);
pub const GOLD3: Color32 = Color32::from_rgb(0xc8, 0xaa, 0x6e);
pub const GOLD4: Color32 = Color32::from_rgb(0xde, 0xca, 0x7b);
pub const GOLD_TEXT: Color32 = Color32::from_rgb(0xf0, 0xe6, 0xd2);
pub const TEXT: Color32 = Color32::from_rgb(0xa0, 0x9b, 0x8c);
pub const TEAL: Color32 = Color32::from_rgb(0x0a, 0xc8, 0xb9);
pub const MAGIC: Color32 = Color32::from_rgb(0x3e, 0xf5, 0xf4);
pub const BLUE: Color32 = Color32::from_rgb(0x03, 0x97, 0xab);

fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

/// Zemin: koyu teal dikey degrade, merkezde (kapak arkası) soluk büyü ışığı.
pub(crate) fn backdrop(p: &Painter, r: Rect, glow_at: Pos2, glow_r: f32, pulse: f32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(r.left_top(), BG1);
    mesh.colored_vertex(r.right_top(), BG1);
    mesh.colored_vertex(r.right_bottom(), BG0);
    mesh.colored_vertex(r.left_bottom(), BG0);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(mesh);
    // Katmanlı yumuşak ışık (büyü: seyrek, düşük opaklık).
    for k in 0..14 {
        let f = 1.0 - k as f32 / 14.0;
        p.circle_filled(glow_at, glow_r * (0.5 + 0.9 * f), alpha(TEAL, (0.012 + 0.01 * pulse) * (1.0 - f) * 2.2));
    }
}

/// İnce cilalı altın çerçeve; sol üst köşede içbükey çeyrek daire çentik.
pub(crate) fn frame(p: &Painter, r: Rect) {
    let r = r.shrink(1.0);
    p.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.5, GOLD1), egui::StrokeKind::Inside);
    p.rect_stroke(r.shrink(2.5), CornerRadius::ZERO, Stroke::new(1.0, alpha(GOLD3, 0.35)), egui::StrokeKind::Inside);
    // Çentik: köşeye zemin rengi çeyrek daire + altın yay.
    let n = 14.0;
    p.circle_filled(r.left_top(), n, BG1);
    arc(p, r.left_top(), n, 0.0, PI / 2.0, Stroke::new(1.5, GOLD3));
}

/// `center` çevresinde `from`→`to` (radyan, 0 = sağ, saat yönü) yay.
pub(crate) fn arc(p: &Painter, center: Pos2, r: f32, from: f32, to: f32, stroke: Stroke) {
    let n = ((to - from).abs() * r / 3.0).clamp(6.0, 220.0) as usize;
    let pts: Vec<Pos2> = (0..=n).map(|i| {
        let a = from + (to - from) * i as f32 / n as f32;
        center + vec2(a.cos(), a.sin()) * r
    }).collect();
    p.add(Shape::line(pts, stroke));
}

/// "Match Found" halkası: dışta ince altın çember, içte ilerleme kadar parlayan teal yay
/// (katmanlı parıltı + uçta büyü kıvılcımı). `progress` 0..1, `t` zaman (kıvılcım nabzı).
pub(crate) fn ring(p: &Painter, center: Pos2, r: f32, progress: f32, t: f32, playing: bool) {
    p.circle_stroke(center, r + 6.0, Stroke::new(1.5, GOLD2));
    p.circle_stroke(center, r + 9.0, Stroke::new(1.0, alpha(GOLD1, 0.8)));
    p.circle_stroke(center, r, Stroke::new(3.0, alpha(BG2, 0.9)));
    let start = -PI / 2.0;
    let end = start + TAU * progress.clamp(0.0, 1.0);
    if progress > 0.002 {
        for (w, a) in [(12.0, 0.08), (8.0, 0.16), (5.0, 0.35), (2.6, 1.0)] {
            arc(p, center, r, start, end, Stroke::new(w, alpha(TEAL, a)));
        }
        arc(p, center, r, start, end, Stroke::new(1.2, alpha(MAGIC, 0.9)));
        let head = center + vec2(end.cos(), end.sin()) * r;
        let pulse = if playing { 0.5 + 0.5 * (t * 4.0).sin() } else { 0.3 };
        for k in 0..5 {
            p.circle_filled(head, 3.0 + k as f32 * 2.2, alpha(MAGIC, (0.5 - k as f32 * 0.1) * (0.6 + 0.4 * pulse)));
        }
        p.circle_filled(head, 2.4, Color32::WHITE);
    }
}

/// Altın halkalı daire düğme (koyu teal iç). `primary`: teal halka ve iç parıltı (çal).
pub(crate) fn round_button(ui: &egui::Ui, center: Pos2, d: f32, id: &str, icon: Icon, name: &str, primary: bool, enabled: bool) -> bool {
    let rect = Rect::from_center_size(center, Vec2::splat(d));
    let resp = ui.interact(rect, ui.make_persistent_id(("hextech", id)), if enabled { Sense::click() } else { Sense::hover() });
    crate::ui::kit::label(&resp, egui::Role::Button, name);
    let hv = crate::ui::ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() && enabled, 0.12);
    let press = resp.is_pointer_button_down_on();
    let r = d / 2.0 * if press { 0.94 } else { 1.0 };
    let p = ui.painter();
    p.circle_filled(center, r, BG1);
    // İç degrade: üstte koyu teal.
    p.circle_filled(center - vec2(0.0, r * 0.15), r * 0.82, alpha(BG2, 0.55 + 0.25 * hv));
    let ring_c = if primary { TEAL } else { GOLD2 };
    p.circle_stroke(center, r - 1.0, Stroke::new(if primary { 2.0 } else { 1.5 }, ds_mix(ring_c, GOLD4, 0.3 * hv)));
    if primary {
        for k in 1..4 {
            p.circle_stroke(center, r - 1.0 + k as f32 * 2.0, Stroke::new(1.5, alpha(TEAL, (0.22 - k as f32 * 0.06) * (0.6 + 0.4 * hv))));
        }
    }
    let fg = if !enabled { alpha(GOLD3, 0.35) } else if primary { GOLD_TEXT } else { ds_mix(GOLD3, GOLD4, hv) };
    icons::paint_at(p, center, d * 0.42, icon, fg);
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(name).clicked() && enabled
}

/// İnce teal ilerleme çubuğu, çalınan kısım büyü parıltılı. Sürüklenen konumu (0..1) döner.
pub(crate) fn progress(ui: &egui::Ui, r: Rect, id: &str, frac: f32) -> Option<f32> {
    let resp = ui.interact(r.expand2(vec2(0.0, 6.0)), ui.make_persistent_id(("hextech-ilerleme", id)), Sense::click_and_drag());
    let p = ui.painter();
    p.rect_filled(r, 1.0, alpha(GOLD1, 0.45));
    let x = r.left() + r.width() * frac.clamp(0.0, 1.0);
    let done = Rect::from_min_max(r.min, pos2(x, r.bottom()));
    p.rect_filled(done.expand2(vec2(0.0, 2.0)), 2.0, alpha(TEAL, 0.25));
    p.rect_filled(done, 1.0, TEAL);
    p.circle_filled(pos2(x, r.center().y), 3.5, MAGIC);
    if (resp.dragged() || resp.clicked())
        && let Some(pos) = resp.interact_pointer_pos()
    {
        return Some(((pos.x - r.left()) / r.width().max(1.0)).clamp(0.0, 1.0));
    }
    None
}

/// Başlık: BÜYÜK HARF, harf aralıklı, altın metin, hafif koyu gölge. Genişliği döner.
pub(crate) fn title(ui: &egui::Ui, pos: Pos2, align: egui::Align2, text: &str, size: f32, max_w: f32) -> f32 {
    let up = crate::i18n::upper(text);
    let mut fmt = egui::TextFormat::simple(crate::fonts::bold(size), GOLD_TEXT);
    fmt.extra_letter_spacing = size * 0.08;
    let mut job = egui::text::LayoutJob::single_section(up, fmt);
    job.wrap = egui::text::TextWrapping { max_width: max_w.max(1.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let r = align.anchor_size(pos, g.size());
    let w = g.size().x;
    ui.painter().galley_with_override_text_color(r.min + vec2(0.0, 1.5), g.clone(), Color32::from_black_alpha(160));
    ui.painter().galley_with_override_text_color(r.min, g, GOLD_TEXT);
    w
}

fn ds_mix(a: Color32, b: Color32, t: f32) -> Color32 {
    crate::ui::ds::mix(a, b, t)
}
