//! Hextech (League of Legends istemcisi) görünümü: renkler ve çizim parçaları. Sözleşme
//! `design/lol/STIL.md`; referanslar `design/refs/lol/` ve `~/Downloads/soundify referanslar/`.
//! Riot'un varlıkları gömülmez; tarz, rehberdeki kurallarla yeniden üretilir:
//!
//! - **Az, daha çok:** tek malzeme altın (ince, alttan üste koyudan açığa gradyan), tek zemin
//!   koyu teal. Büyü (teal) yalnız işlev bildirirken: birincil düğmenin kenarı, ilerleme.
//! - **Kasa:** ince altın kenar, sol üstte içbükey çentik, sağ üst köşeye oturan daire düğme.
//! - **Portre:** daima daire; kalın altın halka, altında iki küçük yuva.
//! - **Düğmeler:** birincil "CONFIRM" (koyu, teal kenar, sağ ucu ok gibi sivri), daire düğme
//!   (altın halka, koyu teal iç), kare ikon karosu (altın gradyan çerçeve, açıkken teal iç ışık).
//! - **Yazı:** başlıklar Marcellus BÜYÜK HARF, aralıklı; gövde Inter.

use std::f32::consts::{PI, TAU};

use eframe::egui::{self, Color32, Mesh, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Vec2, pos2, vec2};

use crate::icons::{self, Icon};

pub const BG0: Color32 = Color32::from_rgb(0x01, 0x0a, 0x13);
pub const BG1: Color32 = Color32::from_rgb(0x09, 0x14, 0x28);
pub const BG2: Color32 = Color32::from_rgb(0x0a, 0x32, 0x3c);
pub const LINE: Color32 = Color32::from_rgb(0x1e, 0x23, 0x28);
pub const GOLD1: Color32 = Color32::from_rgb(0x78, 0x5a, 0x28);
pub const GOLD2: Color32 = Color32::from_rgb(0xc8, 0x9b, 0x3c);
pub const GOLD3: Color32 = Color32::from_rgb(0xc8, 0xaa, 0x6e);
pub const GOLD4: Color32 = Color32::from_rgb(0xde, 0xca, 0x7b);
pub const GOLD_TEXT: Color32 = Color32::from_rgb(0xf0, 0xe6, 0xd2);
pub const TEXT: Color32 = Color32::from_rgb(0xa0, 0x9b, 0x8c);
pub const TEAL: Color32 = Color32::from_rgb(0x0a, 0xc8, 0xb9);
pub const BLUE: Color32 = Color32::from_rgb(0x03, 0x97, 0xab);
pub const MAGIC: Color32 = Color32::from_rgb(0x3e, 0xf5, 0xf4);

pub(crate) fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    crate::ui::ds::mix(a, b, t)
}

/// Altın gradyanı: `k` 0 = alt (koyu), 1 = üst (açık).
fn gold(k: f32) -> Color32 {
    let k = k.clamp(0.0, 1.0);
    if k < 0.35 {
        mix(GOLD1, GOLD2, k / 0.35)
    } else if k < 0.7 {
        mix(GOLD2, GOLD3, (k - 0.35) / 0.35)
    } else {
        mix(GOLD3, GOLD4, (k - 0.7) / 0.3)
    }
}

/// `center` çevresinde `from`→`to` (radyan, 0 = sağ, saat yönü) yay.
pub(crate) fn arc(p: &Painter, center: Pos2, r: f32, from: f32, to: f32, stroke: Stroke) {
    let n = ((to - from).abs() * r / 3.0).clamp(6.0, 240.0) as usize;
    let pts: Vec<Pos2> = (0..=n).map(|i| center + vec2((from + (to - from) * i as f32 / n as f32).cos(), (from + (to - from) * i as f32 / n as f32).sin()) * r).collect();
    p.add(Shape::line(pts, stroke));
}

/// Çember üzerindeki nokta (açı radyan, 0 = sağ, saat yönü).
pub(crate) fn arc_point(c: Pos2, r: f32, angle: f32) -> Pos2 {
    c + vec2(angle.cos(), angle.sin()) * r
}

/// Altın gradyanlı halka (üstü açık, altı koyu): `w` kalınlık.
fn gold_ring(p: &Painter, c: Pos2, r: f32, w: f32) {
    const N: usize = 96;
    let mut m = Mesh::default();
    for i in 0..=N {
        let a = i as f32 / N as f32 * TAU;
        let dir = vec2(a.cos(), a.sin());
        let col = gold(0.5 - 0.5 * dir.y);
        m.colored_vertex(c + dir * (r - w / 2.0), col);
        m.colored_vertex(c + dir * (r + w / 2.0), col);
        if i > 0 {
            let b = (i as u32 - 1) * 2;
            m.add_triangle(b, b + 2, b + 1);
            m.add_triangle(b + 2, b + 3, b + 1);
        }
    }
    p.add(m);
}

/// Merkezden dışa sönen yumuşak ışık (tek ağ).
pub(crate) fn glow(p: &Painter, c: Pos2, r: f32, color: Color32) {
    const N: u32 = 48;
    let mut m = Mesh::default();
    m.colored_vertex(c, color);
    for i in 0..N {
        let a = i as f32 / N as f32 * TAU;
        m.colored_vertex(c + vec2(a.cos(), a.sin()) * r, Color32::TRANSPARENT);
    }
    for i in 0..N {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % N);
    }
    p.add(m);
}

fn vgradient(p: &Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(r.left_top(), top);
    m.colored_vertex(r.right_top(), top);
    m.colored_vertex(r.right_bottom(), bottom);
    m.colored_vertex(r.left_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(m);
}

// ------------------------------------------------------------------ zemin ve kasa

/// Zeminin örtüsü: kapağın bulanık "splash"ının üstünde (istemcideki gibi) üstten koyu teal'e,
/// alta neredeyse siyaha inen degrade. `has_art`: arkada görsel var mı (yoksa düz zemin).
pub(crate) fn shade(p: &Painter, r: Rect, has_art: bool) {
    if !has_art {
        vgradient(p, r, BG1, BG0);
        return;
    }
    vgradient(p, r, alpha(BG1, 0.78), alpha(BG0, 0.93));
}

/// Kasa: alttan üste koyudan açığa altın kenar (1,5 px), içte koyu ince çizgi; sol üstte
/// içbükey çeyrek daire çentik; `knob` (sağ üst köşe düğmesi) varsa kenar onun halkasında biter.
pub(crate) fn casing(p: &Painter, r: Rect, knob: Option<(Pos2, f32)>) {
    let r = r.shrink(0.75);
    let n = 10.0;
    let stop_x = knob.map_or(r.right(), |(c, rad)| c.x - rad - 1.0);
    let stop_y = knob.map_or(r.top(), |(c, rad)| c.y + rad + 1.0);
    let h = r.height().max(1.0);
    let at = |y: f32| gold((r.bottom() - y) / h);
    let w = 1.5;
    let seg = |p: &Painter, a: Pos2, b: Pos2| {
        let mut m = Mesh::default();
        let d = (b - a).normalized();
        let s = vec2(-d.y, d.x) * w / 2.0;
        m.colored_vertex(a - s, at(a.y));
        m.colored_vertex(a + s, at(a.y));
        m.colored_vertex(b + s, at(b.y));
        m.colored_vertex(b - s, at(b.y));
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        p.add(m);
    };
    seg(p, pos2(r.left(), r.top() + n), r.left_bottom());
    seg(p, r.left_bottom(), r.right_bottom());
    seg(p, r.right_bottom(), pos2(r.right(), stop_y));
    seg(p, pos2(stop_x, r.top()), pos2(r.left() + n, r.top()));
    arc(p, r.left_top(), n, 0.0, PI / 2.0, Stroke::new(w, at(r.top())));
    // İç koyu çizgi (altın ile içerik arasında boşluk).
    p.rect_stroke(r.shrink(2.5), 0.0, Stroke::new(1.0, alpha(LINE, 0.9)), egui::StrokeKind::Middle);
}

/// Kasa köşesine oturan daire düğme: koyu iç, altın gradyan halka; üzerine gelince parlar.
pub(crate) fn corner_button(ui: &egui::Ui, c: Pos2, rad: f32, id: &str, icon: Icon, name: &str) -> Response {
    let rect = Rect::from_center_size(c, Vec2::splat(rad * 2.0 + 6.0));
    let resp = ui.interact(rect, ui.make_persistent_id(("hextech-kose", id)), Sense::click());
    crate::ui::kit::label(&resp, egui::Role::Button, name);
    let hv = crate::ui::ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
    let p = ui.painter();
    p.circle_filled(c, rad + 1.0, BG0);
    p.circle_filled(c, rad - 1.0, mix(BG1, LINE, hv));
    gold_ring(p, c, rad, 1.6);
    icons::paint_at(p, c, rad * 1.0, icon, mix(GOLD3, GOLD_TEXT, hv));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(name)
}

// ------------------------------------------------------------------ portre

/// Portre çerçevesi (kapak dairesinin çevresi): kalın altın halka, içinde koyu boşluk, dışında
/// ince ikinci halka; halkanın hemen içinde ilerleme kadar ince teal yay (ucunda küçük ışık).
pub(crate) fn portrait_frame(p: &Painter, c: Pos2, r: f32, progress: f32, playing: bool, t: f32) {
    let w = (r * 0.07).clamp(3.0, 6.0);
    p.circle_stroke(c, r + w * 0.5 + 0.5, Stroke::new(1.5, BG0));
    gold_ring(p, c, r + w * 0.5 + 2.0, w);
    p.circle_stroke(c, r + w + 5.5, Stroke::new(1.0, alpha(GOLD1, 0.85)));
    // Üstte küçük altın çentik (portre çerçevelerindeki gibi).
    let top = c - vec2(0.0, r + w + 5.5);
    p.add(Shape::convex_polygon(vec![top + vec2(-5.0, 0.0), top + vec2(0.0, -4.5), top + vec2(5.0, 0.0), top + vec2(0.0, 4.5)], GOLD3, Stroke::new(1.0, GOLD1)));
    // İlerleme: halkanın içinde ince teal yay.
    let pr = progress.clamp(0.0, 1.0);
    if pr > 0.002 {
        let rr = r - 1.5;
        let (a0, a1) = (-PI / 2.0, -PI / 2.0 + TAU * pr);
        arc(p, c, rr, a0, a1, Stroke::new(4.0, alpha(TEAL, 0.25)));
        arc(p, c, rr, a0, a1, Stroke::new(1.8, TEAL));
        let head = c + vec2(a1.cos(), a1.sin()) * rr;
        let pulse = if playing { 0.75 + 0.25 * (t * 3.0).sin() } else { 0.6 };
        glow(p, head, 7.0, alpha(MAGIC, 0.45 * pulse));
        p.circle_filled(head, 1.8, GOLD_TEXT);
    }
}

/// Portrenin altındaki küçük yuva (beğen, kaynak): koyu iç, altın halka; `on` iken içi teal.
#[allow(clippy::too_many_arguments)]
pub(crate) fn socket(ui: &egui::Ui, c: Pos2, rad: f32, id: &str, icon: Icon, name: &str, on: bool, enabled: bool) -> bool {
    let rect = Rect::from_center_size(c, Vec2::splat(rad * 2.0 + 4.0));
    let resp = ui.interact(rect, ui.make_persistent_id(("hextech-yuva", id)), if enabled { Sense::click() } else { Sense::hover() });
    crate::ui::kit::label(&resp, egui::Role::Button, name);
    let hv = crate::ui::ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() && enabled, 0.12);
    let lit = crate::ui::ds::anim(ui.ctx(), resp.id.with("on"), on, 0.25);
    let p = ui.painter();
    p.circle_filled(c, rad + 1.5, BG0);
    p.circle_filled(c, rad - 0.5, mix(mix(BG1, LINE, hv), BG2, lit));
    gold_ring(p, c, rad, 1.5);
    icons::paint_at(p, c, rad * 1.0, icon, if !enabled { alpha(GOLD3, 0.4) } else { mix(mix(GOLD3, GOLD_TEXT, hv), MAGIC, 0.6 * lit) });
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(name).clicked() && enabled
}

// ------------------------------------------------------------------ düğmeler

/// "CONFIRM" biçimi: sol ucu düz, sağ ucu ok gibi sivri dikdörtgen.
fn confirm_shape(r: Rect, inset: f32) -> Vec<Pos2> {
    let r = r.shrink(inset);
    let tip = r.height() * 0.42;
    vec![r.left_top(), pos2(r.right() - tip, r.top()), pos2(r.right(), r.center().y), pos2(r.right() - tip, r.bottom()), r.left_bottom()]
}

/// Birincil düğme ("CONFIRM"): koyu gradyan dolgu, teal kenar, sağ ucu sivri; içinde simge ve
/// (yer varsa) BÜYÜK HARF etiket. Üzerine gelince kenar parlar ve iç ışık belirir.
#[allow(clippy::too_many_arguments)]
pub(crate) fn confirm_button(ui: &egui::Ui, r: Rect, id: &str, icon: Icon, label: Option<&str>, name: &str, enabled: bool) -> bool {
    let resp = ui.interact(r, ui.make_persistent_id(("hextech-onay", id)), if enabled { Sense::click() } else { Sense::hover() });
    crate::ui::kit::label(&resp, egui::Role::Button, name);
    let hv = crate::ui::ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() && enabled, 0.15);
    let r = if resp.is_pointer_button_down_on() { r.shrink(1.0) } else { r };
    let p = ui.painter();
    let outer = confirm_shape(r, 0.0);
    p.add(Shape::convex_polygon(outer.clone(), BG0, Stroke::NONE));
    let inner = confirm_shape(r, 2.0);
    let mut m = Mesh::default();
    for q in &inner {
        let k = ((q.y - r.top()) / r.height()).clamp(0.0, 1.0);
        m.colored_vertex(*q, mix(mix(LINE, BG2, 0.35 + 0.4 * hv), BG1, k));
    }
    for i in 1..inner.len() as u32 - 1 {
        m.add_triangle(0, i, i + 1);
    }
    p.add(m);
    if hv > 0.01 {
        glow(p, r.center(), r.width() * 0.45, alpha(TEAL, 0.12 * hv));
    }
    p.add(Shape::closed_line(outer, Stroke::new(1.6, mix(BLUE, TEAL, 0.5 + 0.5 * hv))));
    let fg = if enabled { mix(GOLD3, GOLD_TEXT, 0.5 + 0.5 * hv) } else { alpha(GOLD3, 0.4) };
    let body = Rect::from_min_max(r.min, pos2(r.right() - r.height() * 0.42, r.bottom()));
    match label {
        Some(text) => {
            let mut fmt = egui::TextFormat::simple(crate::fonts::hex(13.0), fg);
            fmt.extra_letter_spacing = 1.2;
            let g = ui.fonts_mut(|f| f.layout_job(egui::text::LayoutJob::single_section(crate::i18n::upper_content(text), fmt)));
            let iw = r.height() * 0.42;
            let w = iw + 8.0 + g.size().x;
            let x0 = body.center().x - w / 2.0;
            icons::paint_at(p, pos2(x0 + iw / 2.0, r.center().y), iw, icon, fg);
            p.galley(pos2(x0 + iw + 8.0, r.center().y - g.size().y / 2.0 + 1.0), g, fg);
        }
        None => icons::paint_at(p, body.center(), r.height() * 0.5, icon, fg),
    }
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(name).clicked() && enabled
}

/// Etiketli birincil düğmenin genişliği (yazı sığıyorsa).
pub(crate) fn confirm_width(ui: &egui::Ui, h: f32, label: &str) -> f32 {
    let mut fmt = egui::TextFormat::simple(crate::fonts::hex(13.0), GOLD_TEXT);
    fmt.extra_letter_spacing = 1.2;
    let g = ui.fonts_mut(|f| f.layout_job(egui::text::LayoutJob::single_section(crate::i18n::upper_content(label), fmt)));
    h * 0.42 + 8.0 + g.size().x + 30.0 + h * 0.42
}

/// Daire düğme: altın gradyan halka, koyu teal iç; basınca hafifçe çöker.
pub(crate) fn circle_button(ui: &egui::Ui, c: Pos2, d: f32, id: &str, icon: Icon, name: &str, enabled: bool) -> bool {
    let rect = Rect::from_center_size(c, Vec2::splat(d));
    let resp = ui.interact(rect, ui.make_persistent_id(("hextech-daire", id)), if enabled { Sense::click() } else { Sense::hover() });
    crate::ui::kit::label(&resp, egui::Role::Button, name);
    let hv = crate::ui::ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() && enabled, 0.12);
    let r = d / 2.0 * if resp.is_pointer_button_down_on() { 0.94 } else { 1.0 };
    let p = ui.painter();
    p.circle_filled(c, r, BG0);
    p.circle_filled(c, r - 2.0, mix(BG1, BG2, 0.35 + 0.35 * hv));
    gold_ring(p, c, r - 1.0, 1.6);
    icons::paint_at(p, c, d * 0.42, icon, if enabled { mix(GOLD3, GOLD_TEXT, hv) } else { alpha(GOLD3, 0.35) });
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(name).clicked() && enabled
}

/// Kare ikon karosu (karıştır, tekrar): altın gradyan çerçeve, 1 px koyu boşluk, iç; açıkken
/// içte teal ışık ve açık glif.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tile(ui: &egui::Ui, c: Pos2, d: f32, id: &str, icon: Icon, name: &str, on: bool, enabled: bool) -> bool {
    let rect = Rect::from_center_size(c, Vec2::splat(d));
    let resp = ui.interact(rect, ui.make_persistent_id(("hextech-karo", id)), if enabled { Sense::click() } else { Sense::hover() });
    crate::ui::kit::label(&resp, egui::Role::Button, name);
    let hv = crate::ui::ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() && enabled, 0.12);
    let lit = crate::ui::ds::anim(ui.ctx(), resp.id.with("on"), on, 0.25);
    let p = ui.painter();
    // Çerçeve: altın gradyan (dört kenar, alttan üste).
    let mut m = Mesh::default();
    m.colored_vertex(rect.left_top(), gold(1.0));
    m.colored_vertex(rect.right_top(), gold(1.0));
    m.colored_vertex(rect.right_bottom(), gold(0.0));
    m.colored_vertex(rect.left_bottom(), gold(0.0));
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(m);
    p.rect_filled(rect.shrink(1.5), 0.0, BG0);
    vgradient(p, rect.shrink(2.5), mix(BG2, mix(BG2, TEAL, 0.25), lit + 0.3 * hv), BG1);
    if lit > 0.01 {
        glow(p, c, d * 0.55, alpha(MAGIC, 0.25 * lit));
    }
    icons::paint_at(p, c, d * 0.56, icon, if !enabled { alpha(GOLD3, 0.35) } else { mix(mix(GOLD3, GOLD4, hv), GOLD_TEXT, lit) });
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(name).clicked() && enabled
}

/// İnce ilerleme/ses çubuğu: koyu iz + ince altın, çalınan kısım teal; tutamak küçük altın elmas
/// (istemcinin kaydırıcıları gibi). Sürüklenen/tıklanan konumu (0..1) döner.
pub(crate) fn progress(ui: &egui::Ui, r: Rect, id: &str, frac: f32) -> Option<f32> {
    let resp = ui.interact(r.expand2(vec2(6.0, 9.0)), ui.make_persistent_id(("hextech-ilerleme", id)), Sense::click_and_drag());
    let hv = crate::ui::ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.dragged(), 0.12);
    let p = ui.painter();
    let track = Rect::from_center_size(r.center(), vec2(r.width(), 3.0));
    p.rect_filled(track, 0.0, LINE);
    p.line_segment([track.left_bottom(), track.right_bottom()], Stroke::new(1.0, alpha(GOLD1, 0.8)));
    let frac = resp.interact_pointer_pos().filter(|_| resp.dragged()).map_or(frac, |q| ((q.x - r.left()) / r.width().max(1.0)).clamp(0.0, 1.0));
    let x = track.left() + track.width() * frac.clamp(0.0, 1.0);
    vgradient(p, Rect::from_min_max(track.min, pos2(x, track.bottom() - 1.0)), MAGIC, TEAL);
    let c = pos2(x, track.center().y);
    let s = 5.0 + 1.5 * hv;
    p.add(Shape::convex_polygon(vec![c + vec2(0.0, -s), c + vec2(s, 0.0), c + vec2(0.0, s), c + vec2(-s, 0.0)], mix(GOLD3, GOLD4, hv), Stroke::new(1.0, GOLD1)));
    if (resp.drag_stopped() || resp.clicked())
        && let Some(pos) = resp.interact_pointer_pos()
    {
        return Some(((pos.x - r.left()) / r.width().max(1.0)).clamp(0.0, 1.0));
    }
    None
}

/// Başlık: Marcellus BÜYÜK HARF, aralıklı, `GOLD_TEXT`, hafif koyu gölge; tek satıra sığmazsa
/// "…". Kapladığı dikdörtgeni döner.
pub(crate) fn title(ui: &egui::Ui, pos: Pos2, align: egui::Align2, text: &str, size: f32, max_w: f32) -> Rect {
    let mut fmt = egui::TextFormat::simple(crate::fonts::hex(size), GOLD_TEXT);
    fmt.extra_letter_spacing = size * 0.06;
    let mut job = egui::text::LayoutJob::single_section(crate::i18n::upper_content(text), fmt);
    job.wrap = egui::text::TextWrapping { max_width: max_w.max(1.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let r = align.anchor_size(pos, g.size());
    ui.painter().galley_with_override_text_color(r.min + vec2(0.0, 1.5), g.clone(), Color32::from_black_alpha(170));
    ui.painter().galley_with_override_text_color(r.min, g, GOLD_TEXT);
    r
}

/// Küçük bölüm etiketi: BÜYÜK HARF, aralıklı, soluk altın ("SIRADAKİ").
pub(crate) fn label(ui: &egui::Ui, pos: Pos2, align: egui::Align2, text: &str, max_w: f32) -> Rect {
    let mut fmt = egui::TextFormat::simple(crate::fonts::bold(10.0), alpha(GOLD3, 0.9));
    fmt.extra_letter_spacing = 1.4;
    let mut job = egui::text::LayoutJob::single_section(crate::i18n::upper_content(text), fmt);
    job.wrap = egui::text::TextWrapping { max_width: max_w.max(1.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let r = align.anchor_size(pos, g.size());
    ui.painter().galley(r.min, g, GOLD3);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirm_shape_is_convex_and_inside() {
        let r = Rect::from_min_size(pos2(10.0, 10.0), vec2(120.0, 34.0));
        let s = confirm_shape(r, 0.0);
        assert!(s.iter().all(|q| r.expand(0.01).contains(*q)));
        let n = s.len();
        let signs: Vec<bool> = (0..n)
            .map(|i| {
                let (a, b, c) = (s[i], s[(i + 1) % n], s[(i + 2) % n]);
                (b - a).x * (c - b).y - (b - a).y * (c - b).x > 0.0
            })
            .collect();
        assert!(signs.iter().all(|x| *x == signs[0]));
    }

    #[test]
    fn gold_goes_dark_to_light() {
        assert_eq!(gold(0.0), GOLD1);
        assert_eq!(gold(1.0), GOLD4);
    }
}
