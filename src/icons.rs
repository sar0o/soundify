//! Simgeler fonta bağlı değil, şekil olarak çiziliyor: varsayılan egui fontunda
//! ⏯🔀🔁 gibi glifler yok ve sistem emoji fontları renkli bitmap olduğu için kullanılamıyor.

use eframe::egui::{self, Color32, Pos2, Rect, Response, Sense, Shape, Stroke, Vec2, pos2, vec2};

#[derive(Clone, Copy)]
pub enum Icon {
    Play,
    Pause,
    Prev,
    Next,
    Shuffle,
    Repeat,
    RepeatOne,
    Volume,
    Wait,
}

fn tri(p: &egui::Painter, a: Pos2, b: Pos2, c: Pos2, col: Color32) {
    p.add(Shape::convex_polygon(vec![a, b, c], col, Stroke::NONE));
}

fn arrow_head(p: &egui::Painter, tip: Pos2, dir: Vec2, s: f32, col: Color32) {
    let d = dir.normalized();
    let n = vec2(-d.y, d.x);
    tri(p, tip, tip - d * s + n * s * 0.6, tip - d * s - n * s * 0.6, col);
}

pub fn paint(p: &egui::Painter, rect: Rect, icon: Icon, col: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) / 2.0;
    let st = Stroke::new((r * 0.16).max(1.4), col);
    match icon {
        Icon::Play => tri(p, c + vec2(-r * 0.45, -r * 0.6), c + vec2(-r * 0.45, r * 0.6), c + vec2(r * 0.6, 0.0), col),
        Icon::Pause => {
            for x in [-0.4, 0.15] {
                p.rect_filled(Rect::from_min_size(c + vec2(r * x, -r * 0.55), vec2(r * 0.25, r * 1.1)), 1.0, col);
            }
        }
        Icon::Prev | Icon::Next => {
            let s = if matches!(icon, Icon::Next) { 1.0 } else { -1.0 };
            tri(p, c + vec2(-r * 0.45 * s, -r * 0.5), c + vec2(-r * 0.45 * s, r * 0.5), c + vec2(r * 0.35 * s, 0.0), col);
            p.rect_filled(Rect::from_center_size(c + vec2(r * 0.45 * s, 0.0), vec2(r * 0.16, r)), 0.0, col);
        }
        Icon::Shuffle => {
            let (l, rr, t, b) = (c.x - r * 0.7, c.x + r * 0.55, c.y - r * 0.4, c.y + r * 0.4);
            p.line_segment([pos2(l, b), pos2(rr, t)], st);
            p.line_segment([pos2(l, t), pos2(rr, b)], st);
            arrow_head(p, pos2(rr + r * 0.2, t), vec2(1.0, -0.6), r * 0.35, col);
            arrow_head(p, pos2(rr + r * 0.2, b), vec2(1.0, 0.6), r * 0.35, col);
        }
        Icon::Repeat | Icon::RepeatOne => {
            let rect = Rect::from_center_size(c, vec2(r * 1.4, r * 0.9));
            p.rect_stroke(rect, r * 0.3, st, egui::StrokeKind::Middle);
            arrow_head(p, pos2(rect.right() - r * 0.15, rect.top()), vec2(1.0, 0.0), r * 0.35, col);
            if matches!(icon, Icon::RepeatOne) {
                p.text(c, egui::Align2::CENTER_CENTER, "1", egui::FontId::proportional(r * 0.8), col);
            }
        }
        Icon::Volume => {
            p.rect_filled(Rect::from_center_size(c + vec2(-r * 0.55, 0.0), vec2(r * 0.3, r * 0.5)), 0.0, col);
            tri(p, c + vec2(-r * 0.45, -r * 0.05), c + vec2(0.0, -r * 0.55), c + vec2(0.0, r * 0.55), col);
            tri(p, c + vec2(-r * 0.45, r * 0.05), c + vec2(0.0, r * 0.55), c + vec2(-r * 0.45, -r * 0.05), col);
            for k in [0.35, 0.65] {
                let pts: Vec<Pos2> = (-4..=4)
                    .map(|i| {
                        let a = i as f32 * 0.17;
                        c + vec2(r * 0.1 + r * k * a.cos(), r * k * a.sin())
                    })
                    .collect();
                p.add(Shape::line(pts, st));
            }
        }
        Icon::Wait => {
            for (i, x) in [-0.45, 0.0, 0.45].iter().enumerate() {
                p.circle_filled(c + vec2(r * x, 0.0), r * 0.13, col.gamma_multiply(0.5 + 0.25 * i as f32));
            }
        }
    }
}

/// Çerçevesiz simge düğmesi. `filled` true ise yuvarlak dolgu (oynat/duraklat için).
pub fn button(ui: &mut egui::Ui, icon: Icon, size: f32, col: Color32, filled: Option<Color32>) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let col = if resp.hovered() { col.gamma_multiply(1.25) } else { col };
    if let Some(bg) = filled {
        ui.painter().circle_filled(rect.center(), size / 2.0, bg);
    }
    let inner = rect.shrink(size * if filled.is_some() { 0.28 } else { 0.18 });
    paint(ui.painter(), inner, icon, col);
    resp
}

/// Kaynak rozeti: küçük renkli nokta.
pub fn dot(ui: &mut egui::Ui, col: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.5, col);
}
