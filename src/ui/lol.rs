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

/// Fiziksel piksele oturan kalınlık (nokta cinsinden döner): `px` fiziksel piksel, tam sayıya
/// yuvarlanır, en az 1.
pub(crate) fn hair(p: &Painter, px: f32) -> f32 {
    px.round().max(1.0) / p.pixels_per_point()
}

/// `w` kalınlıktaki yatay/dikey çizginin ortasını piksel ızgarasına oturt: çizgi tam piksel
/// kaplar, yarım piksele düşüp bulanık ya da tırtıklı görünmez.
pub(crate) fn crisp(p: &Painter, v: f32, w: f32) -> f32 {
    let ppp = p.pixels_per_point();
    let n = (w * ppp).round().max(1.0);
    ((v * ppp - n / 2.0).round() + n / 2.0) / ppp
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

/// Kasa: alttan üste koyudan açığa altın kenar (her ölçekte tam 1 nokta, piksele oturmuş), 3
/// nokta içeride soluk ikinci çizgi; sol üstte içbükey çeyrek daire çentik; `knob` (sağ üst köşe
/// düğmesi) varsa kenar onun halkasında biter.
pub(crate) fn casing(p: &Painter, r: Rect, knob: Option<(Pos2, f32)>) {
    let w = hair(p, p.pixels_per_point());
    let (l, rt) = (crisp(p, r.left() + w / 2.0, w), crisp(p, r.right() - w / 2.0, w));
    let (t, b) = (crisp(p, r.top() + w / 2.0, w), crisp(p, r.bottom() - w / 2.0, w));
    let n = 9.0;
    let stop_x = knob.map_or(rt, |(c, rad)| c.x - rad - 1.5);
    let stop_y = knob.map_or(t, |(c, rad)| c.y + rad + 1.5);
    let h = (b - t).max(1.0);
    let at = |y: f32| gold((b - y) / h);
    let seg = |a: Pos2, z: Pos2| {
        let mut m = Mesh::default();
        let d = (z - a).normalized();
        let s = vec2(-d.y, d.x) * w / 2.0;
        // Uçlar yarım kalınlık uzar: köşelerde boşluk kalmaz.
        let (a, z) = (a - d * w / 2.0, z + d * w / 2.0);
        m.colored_vertex(a - s, at(a.y));
        m.colored_vertex(a + s, at(a.y));
        m.colored_vertex(z + s, at(z.y));
        m.colored_vertex(z - s, at(z.y));
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        p.add(m);
    };
    seg(pos2(l, t + n), pos2(l, b));
    seg(pos2(l, b), pos2(rt, b));
    seg(pos2(rt, b), pos2(rt, stop_y));
    seg(pos2(stop_x, t), pos2(l + n, t));
    arc(p, pos2(l, t), n, 0.0, PI / 2.0, Stroke::new(w, at(t)));
    // İç çizgi: tek fiziksel piksel, soluk altın (kasanın derinliği).
    let w1 = hair(p, 1.0);
    let ir = Rect::from_min_max(pos2(crisp(p, l + 3.0, w1), crisp(p, t + 3.0, w1)), pos2(crisp(p, rt - 3.0, w1), crisp(p, b - 3.0, w1)));
    let c = alpha(GOLD1, 0.38);
    p.line_segment([pos2(ir.left(), ir.top() + n), ir.left_bottom()], Stroke::new(w1, c));
    p.line_segment([ir.left_bottom(), ir.right_bottom()], Stroke::new(w1, c));
    p.line_segment([ir.right_bottom(), pos2(ir.right(), stop_y + 3.0)], Stroke::new(w1, c));
    p.line_segment([pos2(stop_x - 3.0, ir.top()), pos2(ir.left() + n, ir.top())], Stroke::new(w1, c));
}

/// İnce ayırıcı: iki ucu sönen altın çizgi (tek piksel), ortasında küçük elmas.
pub(crate) fn rule(p: &Painter, x0: f32, x1: f32, y: f32, diamond: bool) {
    let w = hair(p, 1.0);
    let y = crisp(p, y, w);
    let mut m = Mesh::default();
    let stops = [(0.0, 0.0), (0.22, 0.75), (0.78, 0.75), (1.0, 0.0)];
    for (k, (f, a)) in stops.iter().enumerate() {
        let x = x0 + (x1 - x0) * f;
        let c = alpha(GOLD1, *a);
        m.colored_vertex(pos2(x, y - w / 2.0), c);
        m.colored_vertex(pos2(x, y + w / 2.0), c);
        if k > 0 {
            let b = (k as u32 - 1) * 2;
            m.add_triangle(b, b + 2, b + 1);
            m.add_triangle(b + 2, b + 3, b + 1);
        }
    }
    p.add(m);
    if diamond {
        let c = pos2((x0 + x1) / 2.0, y);
        let s = 3.5;
        p.add(Shape::convex_polygon(vec![c + vec2(0.0, -s - 1.5), c + vec2(s + 1.5, 0.0), c + vec2(0.0, s + 1.5), c + vec2(-s - 1.5, 0.0)], BG0, Stroke::NONE));
        p.add(Shape::convex_polygon(vec![c + vec2(0.0, -s), c + vec2(s, 0.0), c + vec2(0.0, s), c + vec2(-s, 0.0)], GOLD2, Stroke::new(hair(p, 1.0), GOLD1)));
    }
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

/// Portre halkasının kalınlığı (kapak yarıçapına göre).
pub(crate) fn ring_w(r: f32) -> f32 {
    (r * 0.055).clamp(2.0, 3.5)
}

/// Kapak yarıçapından portrenin dış yarıçapına (altın halka + iz + ince dış halka).
pub(crate) fn portrait_extra(r: f32) -> f32 {
    1.0 + ring_w(r) + 5.0
}

/// Portre çerçevesi ("Match Found" halkası): kapağın çevresinde koyu ayırıcı, altın gradyan halka,
/// dışında ilerlemenin aktığı iz ve tek piksel ince dış halka. İlerleme izde parıldayan bir
/// büyü yayı (geniş soluk + orta + parlak çekirdek), ucunda ışık; üstte altın elmas.
pub(crate) fn portrait_frame(p: &Painter, c: Pos2, r: f32, progress: f32, playing: bool, t: f32) {
    let w = ring_w(r);
    p.circle_stroke(c, r + 0.5, Stroke::new(1.5, BG0));
    gold_ring(p, c, r + 1.0 + w / 2.0, w);
    let track = r + 1.0 + w + 2.5;
    let outer = r + portrait_extra(r);
    p.circle_stroke(c, track, Stroke::new(3.0, alpha(BG0, 0.7)));
    p.circle_stroke(c, outer, Stroke::new(hair(p, 1.0), alpha(GOLD2, 0.75)));
    let pr = progress.clamp(0.0, 1.0);
    if pr > 0.002 {
        let (a0, a1) = (-PI / 2.0, -PI / 2.0 + TAU * pr);
        let breathe = if playing { 0.85 + 0.15 * (t * 2.2).sin() } else { 0.7 };
        arc(p, c, track, a0, a1, Stroke::new(7.0, alpha(MAGIC, 0.07 * breathe)));
        arc(p, c, track, a0, a1, Stroke::new(3.5, alpha(TEAL, 0.35 * breathe)));
        arc(p, c, track, a0, a1, Stroke::new(1.6, mix(TEAL, MAGIC, 0.6)));
        let head = c + vec2(a1.cos(), a1.sin()) * track;
        glow(p, head, 9.0, alpha(MAGIC, 0.5 * breathe));
        p.circle_filled(head, 1.7, GOLD_TEXT);
    }
    // Üstte altın elmas (koyu boşlukla dış halkayı keser).
    let top = c - vec2(0.0, outer);
    let d = |s: f32| vec![top + vec2(-s, 0.0), top + vec2(0.0, -s), top + vec2(s, 0.0), top + vec2(0.0, s)];
    p.add(Shape::convex_polygon(d(6.0), BG0, Stroke::NONE));
    p.add(Shape::convex_polygon(d(4.2), GOLD3, Stroke::new(hair(p, 1.0), GOLD1)));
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
pub(crate) fn confirm_button(ui: &egui::Ui, r: Rect, id: &str, icon: Icon, label: Option<&str>, name: &str, enabled: bool, font: f32) -> bool {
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
    p.add(Shape::closed_line(outer, Stroke::new(hair(p, 1.5 * p.pixels_per_point()), mix(BLUE, TEAL, 0.5 + 0.5 * hv))));
    let fg = if enabled { mix(GOLD3, GOLD_TEXT, 0.5 + 0.5 * hv) } else { alpha(GOLD3, 0.4) };
    let body = Rect::from_min_max(r.min, pos2(r.right() - r.height() * 0.42, r.bottom()));
    match label {
        Some(text) => {
            let mut fmt = egui::TextFormat::simple(crate::fonts::hex(font), fg);
            fmt.extra_letter_spacing = font * 0.1;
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
pub(crate) fn confirm_width(ui: &egui::Ui, h: f32, label: &str, font: f32) -> f32 {
    let mut fmt = egui::TextFormat::simple(crate::fonts::hex(font), GOLD_TEXT);
    fmt.extra_letter_spacing = font * 0.1;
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
    let th = hair(p, 2.0 * p.pixels_per_point().min(1.5));
    let cy = crisp(p, r.center().y, th);
    let track = Rect::from_min_max(pos2(r.left(), cy - th / 2.0), pos2(r.right(), cy + th / 2.0));
    p.rect_filled(track, 0.0, LINE);
    let w1 = hair(p, 1.0);
    let ly = crisp(p, track.bottom() + w1 / 2.0, w1);
    p.line_segment([pos2(track.left(), ly), pos2(track.right(), ly)], Stroke::new(w1, alpha(GOLD1, 0.8)));
    let frac = resp.interact_pointer_pos().filter(|_| resp.dragged()).map_or(frac, |q| ((q.x - r.left()) / r.width().max(1.0)).clamp(0.0, 1.0));
    let x = track.left() + track.width() * frac.clamp(0.0, 1.0);
    vgradient(p, Rect::from_min_max(track.min, pos2(x, track.bottom())), MAGIC, TEAL);
    let c = pos2(x, track.center().y);
    let s = 4.5 + 1.5 * hv;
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
pub(crate) fn label(ui: &egui::Ui, pos: Pos2, align: egui::Align2, text: &str, size: f32, max_w: f32) -> Rect {
    let mut fmt = egui::TextFormat::simple(crate::fonts::bold(size), alpha(GOLD3, 0.9));
    fmt.extra_letter_spacing = size * 0.14;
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
