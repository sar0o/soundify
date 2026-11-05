//! Hextech (League of Legends istemcisi) görünümü: renkler ve çizim parçaları. Mini oynatıcının
//! Hextech teması bunlarla kurulur. Riot'un varlıkları gömülmez; tarz çizimle üretilir ve
//! referanslardaki parçalar birebir izlenir:
//!
//! - **Kasa** ("Casing"): ince cilalı altın kenar, sol üstte içbükey çentik, sağ üst köşeye
//!   oturan altın halkalı daire düğme.
//! - **Halka** ("Match Found"): dairesel portre; çevresinde parlayan teal ilerleme yayı, dışında
//!   altından ince çember (altında birincil düğme için açıklık) ve çember üstünde küçük altın
//!   yuvalar (portre çerçevelerindeki gibi).
//! - **Düğmeler**: birincil "ACCEPT!" (kenarları eğik, altın + teal çift kenarlı), ikincil
//!   "DECLINE" levhası (koyu, ince altın kenar), açılıp kapanan küçük elmas taşlar.
//! - **Büyü**: seyrek ve düşük opaklıkta teal ışık; yalnız işlev için (ilerleme, etkin durum).

use std::f32::consts::{PI, TAU};

use eframe::egui::{self, Color32, Mesh, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Vec2, pos2, vec2};

use crate::icons::{self, Icon};

pub const BG0: Color32 = Color32::from_rgb(0x01, 0x0a, 0x13);
pub const BG1: Color32 = Color32::from_rgb(0x09, 0x14, 0x28);
pub const BG2: Color32 = Color32::from_rgb(0x0a, 0x32, 0x3c);
pub const BG3: Color32 = Color32::from_rgb(0x1e, 0x28, 0x2d);
pub const GOLD1: Color32 = Color32::from_rgb(0x78, 0x5a, 0x28);
pub const GOLD2: Color32 = Color32::from_rgb(0xc8, 0x9b, 0x3c);
pub const GOLD3: Color32 = Color32::from_rgb(0xc8, 0xaa, 0x6e);
pub const GOLD4: Color32 = Color32::from_rgb(0xde, 0xca, 0x7b);
pub const GOLD_TEXT: Color32 = Color32::from_rgb(0xf0, 0xe6, 0xd2);
pub const TEXT: Color32 = Color32::from_rgb(0xa0, 0x9b, 0x8c);
pub const TEAL: Color32 = Color32::from_rgb(0x0a, 0xc8, 0xb9);
pub const TEAL_DEEP: Color32 = Color32::from_rgb(0x03, 0x97, 0xab);
pub const MAGIC: Color32 = Color32::from_rgb(0x3e, 0xf5, 0xf4);

pub(crate) fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    crate::ui::ds::mix(a, b, t)
}

/// `center` çevresinde `from`→`to` (radyan, 0 = sağ, saat yönü) yay.
pub(crate) fn arc(p: &Painter, center: Pos2, r: f32, from: f32, to: f32, stroke: Stroke) {
    let n = ((to - from).abs() * r / 3.0).clamp(6.0, 240.0) as usize;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a = from + (to - from) * i as f32 / n as f32;
            center + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    p.add(Shape::line(pts, stroke));
}

/// Merkezden dışa sönen yumuşak ışık (tek ağ).
pub(crate) fn glow(p: &Painter, c: Pos2, r: f32, color: Color32) {
    const N: u32 = 64;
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

// ------------------------------------------------------------------ zemin ve kasa

/// Zemin: koyu teal dikey degrade, kapağın arkasında yavaş dolaşan büyü sisi (müziğin gücüyle
/// hafifçe parlar) ve sağ üstten soluk çapraz ışık.
pub(crate) fn backdrop(p: &Painter, r: Rect, focus: Pos2, focus_r: f32, t: f32, energy: f32) {
    let mut m = Mesh::default();
    m.colored_vertex(r.left_top(), BG1);
    m.colored_vertex(r.right_top(), mix(BG1, BG0, 0.4));
    m.colored_vertex(r.right_bottom(), BG0);
    m.colored_vertex(r.left_bottom(), mix(BG1, BG0, 0.6));
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(m);
    // Sis: kapağın çevresinde dolaşan üç soluk teal bulut.
    for k in 0..3 {
        let a = t * (0.13 + 0.05 * k as f32) + k as f32 * 2.1;
        let at = focus + vec2(a.cos(), a.sin() * 0.7) * focus_r * (0.35 + 0.15 * k as f32);
        glow(p, at, focus_r * (0.9 + 0.2 * k as f32), alpha(TEAL_DEEP, 0.10 + 0.08 * energy));
    }
    glow(p, focus, focus_r * 1.25, alpha(TEAL, 0.06 + 0.06 * energy));
}

/// Kasa: ince cilalı altın kenar, içte soluk ikinci çizgi; sol üstte içbükey çentik, köşe
/// düğmesinin olduğu sağ üstte kenar düğmenin halkasında biter. `knob`: köşe düğmesinin merkezi
/// ve yarıçapı.
pub(crate) fn casing(p: &Painter, r: Rect, knob: Option<(Pos2, f32)>) {
    let r = r.shrink(1.0);
    let n = 12.0;
    let gold = Stroke::new(1.5, GOLD1);
    // Çentikli dış çizgi: (sol, üst+n) → sol alt → sağ alt → sağ üst → (sol+n, üst), sonra içbükey yay.
    let top_right_stop = knob.map_or(r.right(), |(c, rad)| c.x - rad);
    let right_top_stop = knob.map_or(r.top(), |(c, rad)| c.y + rad);
    p.line_segment([pos2(r.left(), r.top() + n), r.left_bottom()], gold);
    p.line_segment([r.left_bottom(), r.right_bottom()], gold);
    p.line_segment([r.right_bottom(), pos2(r.right(), right_top_stop)], gold);
    p.line_segment([pos2(top_right_stop, r.top()), pos2(r.left() + n, r.top())], gold);
    arc(p, r.left_top(), n, 0.0, PI / 2.0, gold);
    // Cilalı ışık: üst kenarda çentiğe yakın kısa parlak çizgi.
    let mut sheen = Mesh::default();
    let (x0, x1) = (r.left() + n, r.left() + n + (r.width() * 0.35).min(140.0));
    sheen.colored_vertex(pos2(x0, r.top() - 0.75), alpha(GOLD4, 0.9));
    sheen.colored_vertex(pos2(x1, r.top() - 0.75), alpha(GOLD4, 0.0));
    sheen.colored_vertex(pos2(x1, r.top() + 0.75), alpha(GOLD4, 0.0));
    sheen.colored_vertex(pos2(x0, r.top() + 0.75), alpha(GOLD4, 0.9));
    sheen.add_triangle(0, 1, 2);
    sheen.add_triangle(0, 2, 3);
    p.add(sheen);
    // İç çizgi: kasanın içinde 3 px, çok soluk.
    let i = r.shrink(3.5);
    p.rect_stroke(i, 0.0, Stroke::new(1.0, alpha(GOLD3, 0.16)), egui::StrokeKind::Middle);
}

/// Kasa köşesine oturan daire düğme (koyu iç, altın halka; üzerine gelince parlar).
pub(crate) fn corner_button(ui: &egui::Ui, c: Pos2, rad: f32, id: &str, icon: Icon, name: &str) -> Response {
    let rect = Rect::from_center_size(c, Vec2::splat(rad * 2.0 + 6.0));
    let resp = ui.interact(rect, ui.make_persistent_id(("hextech-kose", id)), Sense::click());
    crate::ui::kit::label(&resp, egui::Role::Button, name);
    let hv = crate::ui::ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
    let p = ui.painter();
    p.circle_filled(c, rad, mix(BG1, BG3, hv));
    p.circle_stroke(c, rad, Stroke::new(1.5, mix(GOLD2, GOLD4, hv)));
    p.circle_stroke(c, rad - 3.0, Stroke::new(1.0, alpha(GOLD1, 0.7)));
    icons::paint_at(p, c, rad * 1.05, icon, mix(GOLD3, GOLD_TEXT, hv));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(name)
}

// ------------------------------------------------------------------ halka

/// "Match Found" halkası. `r`: ilerleme yayının yarıçapı (kapak bunun içinde). Dışta ince altın
/// çember (altta `gap` yarı açısı kadar açık: birincil düğme oraya oturur), içte koyu iz,
/// üstünde ilerleme kadar parlayan teal yay ve ucunda kıvılcım. `energy` parıltıyı büyütür.
#[allow(clippy::too_many_arguments)]
pub(crate) fn ring(p: &Painter, c: Pos2, r: f32, progress: f32, t: f32, energy: f32, playing: bool, gap: f32) {
    let outer = r + r * 0.09 + 3.0;
    let bottom = PI / 2.0;
    let (g0, g1) = (bottom - gap, bottom + gap);
    // Dış altın çember (altta açıklık) ve ikinci, daha ince çember.
    if gap > 0.0 {
        arc(p, c, outer, g1, g0 + TAU, Stroke::new(1.6, GOLD2));
        arc(p, c, outer + 3.5, g1 + 0.06, g0 + TAU - 0.06, Stroke::new(1.0, alpha(GOLD1, 0.9)));
    } else {
        p.circle_stroke(c, outer, Stroke::new(1.6, GOLD2));
        p.circle_stroke(c, outer + 3.5, Stroke::new(1.0, alpha(GOLD1, 0.9)));
    }
    // Kapağın kenarı: ince altın.
    p.circle_stroke(c, r - r * 0.07, Stroke::new(1.2, alpha(GOLD1, 0.9)));
    // İz.
    p.circle_stroke(c, r, Stroke::new(r * 0.075, alpha(BG2, 0.95)));
    let start = -PI / 2.0;
    let end = start + TAU * progress.clamp(0.0, 1.0);
    if progress > 0.002 {
        let w = r * 0.075;
        let boost = 0.75 + 0.5 * energy;
        for (k, a) in [(3.4, 0.05), (2.4, 0.09), (1.6, 0.2)] {
            arc(p, c, r, start, end, Stroke::new(w * k, alpha(TEAL, a * boost)));
        }
        arc(p, c, r, start, end, Stroke::new(w, TEAL));
        arc(p, c, r, start, end, Stroke::new(w * 0.35, alpha(MAGIC, 0.85)));
        // Uçta kıvılcım ve çevresinde dönen küçük büyü parçacıkları.
        let head = c + vec2(end.cos(), end.sin()) * r;
        let pulse = if playing { 0.6 + 0.4 * (t * 5.0).sin() } else { 0.35 };
        glow(p, head, w * 4.5, alpha(MAGIC, 0.55 * pulse));
        p.circle_filled(head, w * 0.55, Color32::WHITE);
        if playing {
            for k in 0..3 {
                let a = t * 3.2 + k as f32 * TAU / 3.0;
                let q = head + vec2(a.cos(), a.sin()) * w * 1.8;
                p.circle_filled(q, w * 0.18, alpha(MAGIC, 0.8));
            }
        }
    }
}

/// Halkanın üzerindeki küçük altın yuva (portre çerçevesindeki gibi): koyu iç, altın kenar;
/// `on`: içi teal parlar. Tıklanırsa true.
#[allow(clippy::too_many_arguments)]
pub(crate) fn socket(ui: &egui::Ui, c: Pos2, rad: f32, id: &str, icon: Icon, name: &str, on: bool, enabled: bool) -> bool {
    let rect = Rect::from_center_size(c, Vec2::splat(rad * 2.0 + 4.0));
    let resp = ui.interact(rect, ui.make_persistent_id(("hextech-yuva", id)), if enabled { Sense::click() } else { Sense::hover() });
    crate::ui::kit::label(&resp, egui::Role::Button, name);
    let hv = crate::ui::ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() && enabled, 0.12);
    let lit = crate::ui::ds::anim(ui.ctx(), resp.id.with("on"), on, 0.25);
    let p = ui.painter();
    p.circle_filled(c, rad + 2.0, BG0);
    p.circle_filled(c, rad, mix(BG1, BG2, 0.4 * hv + 0.6 * lit));
    if lit > 0.01 {
        glow(p, c, rad * 2.2, alpha(TEAL, 0.25 * lit));
    }
    p.circle_stroke(c, rad, Stroke::new(1.5, mix(GOLD2, GOLD4, hv)));
    icons::paint_at(p, c, rad * 1.05, icon, if !enabled { alpha(GOLD3, 0.4) } else { mix(mix(GOLD3, GOLD_TEXT, hv), MAGIC, lit * 0.7) });
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(name).clicked() && enabled
}

/// Halka üzerindeki bir noktanın yeri (açı radyan, 0 = sağ, saat yönü).
pub(crate) fn on_ring(c: Pos2, r: f32, angle: f32) -> Pos2 {
    c + vec2(angle.cos(), angle.sin()) * r
}

// ------------------------------------------------------------------ düğmeler

/// "ACCEPT!" biçimi: üst kenar geniş, yanlar içe eğik, köşeler pahlı.
fn accept_shape(r: Rect, inset: f32) -> Vec<Pos2> {
    let r = r.shrink(inset);
    let s = r.height() * 0.42;
    let b = r.height() * 0.18;
    vec![
        pos2(r.left() + b, r.top()),
        pos2(r.right() - b, r.top()),
        pos2(r.right(), r.top() + b),
        pos2(r.right() - s, r.bottom()),
        pos2(r.left() + s, r.bottom()),
        pos2(r.left(), r.top() + b),
    ]
}

/// Birincil düğme ("ACCEPT!"): koyu teal dolgu, altın dış ve teal iç kenar, üzerine gelince iç
/// parıltı; basınca hafifçe çöker. `label` verilirse simgenin yanında büyük harfle yazar.
#[allow(clippy::too_many_arguments)]
pub(crate) fn accept_button(ui: &egui::Ui, r: Rect, id: &str, icon: Icon, label: Option<&str>, name: &str, enabled: bool, energy: f32) -> bool {
    let resp = ui.interact(r, ui.make_persistent_id(("hextech-kabul", id)), if enabled { Sense::click() } else { Sense::hover() });
    crate::ui::kit::label(&resp, egui::Role::Button, name);
    let hv = crate::ui::ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() && enabled, 0.15);
    let down = resp.is_pointer_button_down_on();
    let r = if down { r.shrink(1.5) } else { r };
    let p = ui.painter();
    // Arkasında soluk büyü ışığı (müzikle hafifçe nabız).
    glow(p, r.center(), r.width() * 0.75, alpha(TEAL, 0.08 + 0.12 * hv + 0.06 * energy));
    let outer = accept_shape(r, 0.0);
    p.add(Shape::convex_polygon(outer.clone(), BG0, Stroke::new(1.6, mix(GOLD2, GOLD4, hv))));
    // Dolgu: üstten alta teal → koyu (ağ ile degrade).
    let inner = accept_shape(r, 3.5);
    let mut m = Mesh::default();
    let top_c = mix(mix(BG2, TEAL_DEEP, 0.25), TEAL_DEEP, 0.45 * hv);
    for q in &inner {
        let k = ((q.y - r.top()) / r.height()).clamp(0.0, 1.0);
        m.colored_vertex(*q, mix(top_c, BG1, k));
    }
    for i in 1..inner.len() as u32 - 1 {
        m.add_triangle(0, i, i + 1);
    }
    p.add(m);
    p.add(Shape::closed_line(inner, Stroke::new(1.3, alpha(TEAL, 0.65 + 0.35 * hv))));
    let fg = if enabled { GOLD_TEXT } else { alpha(GOLD3, 0.4) };
    match label {
        Some(text) => {
            let g = ui.painter().layout_no_wrap(crate::i18n::upper_content(text), crate::fonts::bold(13.0), fg);
            let w = r.height() * 0.5 + 6.0 + g.size().x;
            let x0 = r.center().x - w / 2.0;
            icons::paint_at(p, pos2(x0 + r.height() * 0.25, r.center().y), r.height() * 0.5, icon, fg);
            p.galley(pos2(x0 + r.height() * 0.5 + 6.0, r.center().y - g.size().y / 2.0), g, fg);
        }
        None => icons::paint_at(p, r.center(), r.height() * 0.56, icon, fg),
    }
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(name).clicked() && enabled
}

/// İkincil düğme ("DECLINE" levhası): koyu dolgu, ince altın kenar, üst kenarda ince ışık.
pub(crate) fn plate_button(ui: &egui::Ui, r: Rect, id: &str, icon: Icon, name: &str, enabled: bool) -> bool {
    let resp = ui.interact(r, ui.make_persistent_id(("hextech-levha", id)), if enabled { Sense::click() } else { Sense::hover() });
    crate::ui::kit::label(&resp, egui::Role::Button, name);
    let hv = crate::ui::ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() && enabled, 0.12);
    let down = resp.is_pointer_button_down_on();
    let r = if down { r.shrink(1.0) } else { r };
    let p = ui.painter();
    p.rect_filled(r, 1.0, mix(BG3, mix(BG3, BG2, 0.8), hv));
    p.rect_stroke(r, 1.0, Stroke::new(1.3, mix(GOLD1, GOLD3, 0.4 + 0.6 * hv)), egui::StrokeKind::Inside);
    p.line_segment([pos2(r.left() + 3.0, r.top() + 2.0), pos2(r.right() - 3.0, r.top() + 2.0)], Stroke::new(1.0, alpha(GOLD4, 0.12 + 0.2 * hv)));
    icons::paint_at(p, r.center(), r.height() * 0.5, icon, if enabled { mix(GOLD3, GOLD_TEXT, hv) } else { alpha(GOLD3, 0.35) });
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(name).clicked() && enabled
}

/// Açılıp kapanan küçük elmas taş (karıştır, tekrar): kapalıyken altın kenarlı koyu, açıkken
/// teal parlar. Simge elmasın içinde.
#[allow(clippy::too_many_arguments)]
pub(crate) fn gem(ui: &egui::Ui, c: Pos2, rad: f32, id: &str, icon: Icon, name: &str, on: bool, enabled: bool) -> bool {
    let rect = Rect::from_center_size(c, Vec2::splat(rad * 2.0 + 4.0));
    let resp = ui.interact(rect, ui.make_persistent_id(("hextech-tas", id)), if enabled { Sense::click() } else { Sense::hover() });
    crate::ui::kit::label(&resp, egui::Role::Button, name);
    let hv = crate::ui::ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() && enabled, 0.12);
    let lit = crate::ui::ds::anim(ui.ctx(), resp.id.with("on"), on, 0.25);
    let p = ui.painter();
    let d = |k: f32| vec![c + vec2(0.0, -rad * k), c + vec2(rad * k, 0.0), c + vec2(0.0, rad * k), c + vec2(-rad * k, 0.0)];
    if lit > 0.01 {
        glow(p, c, rad * 2.0, alpha(TEAL, 0.3 * lit));
    }
    p.add(Shape::convex_polygon(d(1.0), mix(BG1, BG2, 0.3 * hv + 0.7 * lit), Stroke::new(1.4, mix(mix(GOLD2, GOLD4, hv), TEAL, lit))));
    icons::paint_at(p, c, rad * 0.95, icon, if !enabled { alpha(GOLD3, 0.35) } else { mix(mix(GOLD3, GOLD_TEXT, hv), MAGIC, lit) });
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(name).clicked() && enabled
}

/// İnce ilerleme çubuğu: altın iz, çalınan kısım teal degrade, ucunda kıvılcım; üzerine gelince
/// kalınlaşır. Sürüklenen/tıklanan konumu (0..1) döner.
pub(crate) fn progress(ui: &egui::Ui, r: Rect, id: &str, frac: f32) -> Option<f32> {
    let resp = ui.interact(r.expand2(vec2(4.0, 8.0)), ui.make_persistent_id(("hextech-ilerleme", id)), Sense::click_and_drag());
    let hv = crate::ui::ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.dragged(), 0.12);
    let r = r.expand2(vec2(0.0, hv));
    let p = ui.painter();
    p.rect_filled(r, 0.0, alpha(GOLD1, 0.5));
    // Uçlarda küçük altın elmaslar.
    for x in [r.left() - 4.0, r.right() + 4.0] {
        let c = pos2(x, r.center().y);
        p.add(Shape::convex_polygon(vec![c + vec2(0.0, -3.0), c + vec2(3.0, 0.0), c + vec2(0.0, 3.0), c + vec2(-3.0, 0.0)], GOLD2, Stroke::NONE));
    }
    let frac = resp.interact_pointer_pos().filter(|_| resp.dragged()).map_or(frac, |q| ((q.x - r.left()) / r.width().max(1.0)).clamp(0.0, 1.0));
    let x = r.left() + r.width() * frac.clamp(0.0, 1.0);
    let mut m = Mesh::default();
    let done = Rect::from_min_max(r.min, pos2(x, r.bottom()));
    m.colored_vertex(done.left_top(), TEAL_DEEP);
    m.colored_vertex(done.right_top(), MAGIC);
    m.colored_vertex(done.right_bottom(), MAGIC);
    m.colored_vertex(done.left_bottom(), TEAL_DEEP);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(m);
    glow(p, pos2(x, r.center().y), 9.0 + 3.0 * hv, alpha(MAGIC, 0.5));
    p.circle_filled(pos2(x, r.center().y), 2.4 + hv, Color32::WHITE);
    if (resp.drag_stopped() || resp.clicked())
        && let Some(pos) = resp.interact_pointer_pos()
    {
        return Some(((pos.x - r.left()) / r.width().max(1.0)).clamp(0.0, 1.0));
    }
    None
}

/// Başlık: BÜYÜK HARF, harf aralıklı, altın metin, hafif koyu gölge. Kaplanan dikdörtgeni döner.
pub(crate) fn title(ui: &egui::Ui, pos: Pos2, align: egui::Align2, text: &str, size: f32, max_w: f32) -> Rect {
    let up = crate::i18n::upper_content(text);
    let mut fmt = egui::TextFormat::simple(crate::fonts::bold(size), GOLD_TEXT);
    fmt.extra_letter_spacing = size * 0.08;
    let mut job = egui::text::LayoutJob::single_section(up, fmt);
    job.wrap = egui::text::TextWrapping { max_width: max_w.max(1.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let r = align.anchor_size(pos, g.size());
    ui.painter().galley_with_override_text_color(r.min + vec2(0.0, 1.5), g.clone(), Color32::from_black_alpha(170));
    ui.painter().galley_with_override_text_color(r.min, g, GOLD_TEXT);
    r
}

/// Parça değişince kapaktan yayılan "Match Found" dalgası (`k` 0..1).
pub(crate) fn found_wave(p: &Painter, c: Pos2, r: f32, k: f32) {
    if !(0.0..1.0).contains(&k) {
        return;
    }
    let e = 1.0 - (1.0 - k).powi(3);
    let rr = r * (1.0 + 0.6 * e);
    let a = (1.0 - k).powi(2);
    p.circle_stroke(c, rr, Stroke::new(2.0 * (1.0 - e) + 0.6, alpha(MAGIC, 0.7 * a)));
    p.circle_stroke(c, rr + 6.0, Stroke::new(6.0, alpha(TEAL, 0.12 * a)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_shape_is_convex_and_inside() {
        let r = Rect::from_min_size(pos2(10.0, 10.0), vec2(120.0, 34.0));
        let s = accept_shape(r, 0.0);
        assert!(s.iter().all(|q| r.expand(0.01).contains(*q)));
        // Dışbükey: ardışık kenarların çapraz çarpımı hep aynı işaretli.
        let n = s.len();
        let signs: Vec<bool> = (0..n)
            .map(|i| {
                let (a, b, c) = (s[i], s[(i + 1) % n], s[(i + 2) % n]);
                (b - a).x * (c - b).y - (b - a).y * (c - b).x > 0.0
            })
            .collect();
        assert!(signs.iter().all(|x| *x == signs[0]));
    }
}
