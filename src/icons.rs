//! Simgeler fonta bağlı değil, şekil olarak çiziliyor: egui'nin fontlarında bu glifler yok,
//! sistem emoji fontları da renkli bitmap. Her simge `rect` içine, verilen renkle çizilir.

use eframe::egui::{self, Color32, Pos2, Rect, Response, Sense, Shape, Stroke, Vec2, pos2, vec2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
    Play,
    Pause,
    Prev,
    Next,
    Rewind,
    FastForward,
    Shuffle,
    Repeat,
    RepeatOne,
    Volume,
    Mute,
    Wait,
    Home,
    Search,
    Library,
    Stats,
    Settings,
    Back,
    Forward,
    ArrowLeft,
    ChevronDown,
    Plus,
    Expand,
    Close,
    Minimize,
    Maximize,
    Heart,
    HeartFill,
    Devices,
    Lock,
    Unlock,
    Friends,
    Bell,
    Mail,
    Dots,
    Pin,
    List,
    Collapse,
    Cast,
    Rocket,
    Compass,
    Clock,
    User,
    Grid,
    Note,
    Playlist,
    Logout,
    Broadcast,
    Mic,
    Sliders,
    Info,
    Layers,
    Disc,
    Waveform,
    Star,
    Speaker,
    Browse,
    Radio,
    Album,
    Artist,
    Podcast,
}

fn tri(p: &egui::Painter, a: Pos2, b: Pos2, c: Pos2, col: Color32) {
    p.add(Shape::convex_polygon(vec![a, b, c], col, Stroke::NONE));
}

fn arrow_head(p: &egui::Painter, tip: Pos2, dir: Vec2, s: f32, col: Color32) {
    let d = dir.normalized();
    let n = vec2(-d.y, d.x);
    tri(p, tip, tip - d * s + n * s * 0.6, tip - d * s - n * s * 0.6, col);
}

fn arc(p: &egui::Painter, c: Pos2, r: f32, from: f32, to: f32, st: Stroke) {
    let n = 24;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a = from + (to - from) * i as f32 / n as f32;
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    p.add(Shape::line(pts, st));
}

fn heart_path(c: Pos2, r: f32) -> Vec<Pos2> {
    // Klasik kalp eğrisi, r yarıçapında.
    (0..48)
        .map(|i| {
            let t = i as f32 / 48.0 * std::f32::consts::TAU;
            let x = 16.0 * t.sin().powi(3);
            let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
            c + vec2(x, -y - 1.5) * (r / 17.0)
        })
        .collect()
}

pub fn paint(p: &egui::Painter, rect: Rect, icon: Icon, col: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) / 2.0;
    let st = Stroke::new((r * 0.15).max(1.3), col);
    let pi = std::f32::consts::PI;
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
        Icon::Rewind | Icon::FastForward => {
            let s = if matches!(icon, Icon::FastForward) { 1.0 } else { -1.0 };
            for off in [-0.42, 0.28] {
                let o = c + vec2(r * off * s, 0.0);
                tri(p, o + vec2(-r * 0.35 * s, -r * 0.45), o + vec2(-r * 0.35 * s, r * 0.45), o + vec2(r * 0.35 * s, 0.0), col);
            }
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
        Icon::Volume | Icon::Mute => {
            p.rect_filled(Rect::from_center_size(c + vec2(-r * 0.55, 0.0), vec2(r * 0.3, r * 0.5)), 0.0, col);
            tri(p, c + vec2(-r * 0.45, -r * 0.05), c + vec2(0.0, -r * 0.55), c + vec2(0.0, r * 0.55), col);
            tri(p, c + vec2(-r * 0.45, r * 0.05), c + vec2(0.0, r * 0.55), c + vec2(-r * 0.45, -r * 0.05), col);
            if matches!(icon, Icon::Mute) {
                p.line_segment([c + vec2(r * 0.25, -r * 0.3), c + vec2(r * 0.75, r * 0.3)], st);
                p.line_segment([c + vec2(r * 0.75, -r * 0.3), c + vec2(r * 0.25, r * 0.3)], st);
            } else {
                for k in [0.35, 0.65] {
                    arc(p, c + vec2(r * 0.1, 0.0), r * k, -0.7, 0.7, st);
                }
            }
        }
        Icon::Wait => {
            for (i, x) in [-0.45, 0.0, 0.45].iter().enumerate() {
                p.circle_filled(c + vec2(r * x, 0.0), r * 0.13, col.gamma_multiply(0.5 + 0.25 * i as f32));
            }
        }
        Icon::Home => {
            let roof = [c + vec2(-r * 0.75, -r * 0.05), c + vec2(0.0, -r * 0.75), c + vec2(r * 0.75, -r * 0.05)];
            p.add(Shape::line(roof.to_vec(), st));
            let body = Rect::from_min_max(c + vec2(-r * 0.55, -r * 0.2), c + vec2(r * 0.55, r * 0.7));
            p.rect_stroke(body, 1.0, st, egui::StrokeKind::Middle);
            p.rect_filled(Rect::from_min_max(c + vec2(-r * 0.15, r * 0.25), c + vec2(r * 0.15, r * 0.7)), 1.0, col);
        }
        Icon::Search => {
            p.circle_stroke(c + vec2(-r * 0.15, -r * 0.15), r * 0.48, st);
            p.line_segment([c + vec2(r * 0.2, r * 0.2), c + vec2(r * 0.7, r * 0.7)], st);
        }
        Icon::Library => {
            for x in [-0.55, -0.2] {
                p.line_segment([c + vec2(r * x, -r * 0.65), c + vec2(r * x, r * 0.65)], st);
            }
            p.line_segment([c + vec2(r * 0.15, -r * 0.6), c + vec2(r * 0.6, r * 0.65)], st);
        }
        Icon::Stats => {
            for (x, h) in [(-0.5, 0.45), (0.0, 0.9), (0.5, 0.65)] {
                p.line_segment([c + vec2(r * x, r * 0.7), c + vec2(r * x, r * (0.7 - h * 1.3))], Stroke::new(st.width * 1.6, col));
            }
        }
        Icon::Settings => {
            p.circle_stroke(c, r * 0.42, st);
            p.circle_stroke(c, r * 0.15, st);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([c + d * r * 0.5, c + d * r * 0.78], Stroke::new(st.width * 1.5, col));
            }
        }
        Icon::Back | Icon::Forward => {
            let s = if matches!(icon, Icon::Forward) { 1.0 } else { -1.0 };
            p.add(Shape::line(
                vec![c + vec2(-r * 0.2 * s, -r * 0.55), c + vec2(r * 0.3 * s, 0.0), c + vec2(-r * 0.2 * s, r * 0.55)],
                st,
            ));
        }
        Icon::ArrowLeft => {
            p.line_segment([c + vec2(-r * 0.7, 0.0), c + vec2(r * 0.7, 0.0)], st);
            p.add(Shape::line(vec![c + vec2(-r * 0.2, -r * 0.5), c + vec2(-r * 0.7, 0.0), c + vec2(-r * 0.2, r * 0.5)], st));
        }
        Icon::ChevronDown => {
            p.add(Shape::line(vec![c + vec2(-r * 0.5, -r * 0.2), c + vec2(0.0, r * 0.3), c + vec2(r * 0.5, -r * 0.2)], st));
        }
        Icon::Plus => {
            p.line_segment([c + vec2(0.0, -r * 0.6), c + vec2(0.0, r * 0.6)], st);
            p.line_segment([c + vec2(-r * 0.6, 0.0), c + vec2(r * 0.6, 0.0)], st);
        }
        Icon::Close => {
            p.line_segment([c + vec2(-r * 0.5, -r * 0.5), c + vec2(r * 0.5, r * 0.5)], st);
            p.line_segment([c + vec2(r * 0.5, -r * 0.5), c + vec2(-r * 0.5, r * 0.5)], st);
        }
        Icon::Minimize => {
            p.line_segment([c + vec2(-r * 0.55, 0.0), c + vec2(r * 0.55, 0.0)], st);
        }
        Icon::Maximize => {
            p.rect_stroke(Rect::from_center_size(c, Vec2::splat(r * 1.1)), 1.0, st, egui::StrokeKind::Middle);
        }
        Icon::Expand => {
            p.line_segment([c + vec2(-r * 0.6, r * 0.6), c + vec2(r * 0.6, -r * 0.6)], st);
            p.add(Shape::line(vec![c + vec2(r * 0.05, -r * 0.6), c + vec2(r * 0.6, -r * 0.6), c + vec2(r * 0.6, -r * 0.05)], st));
            p.add(Shape::line(vec![c + vec2(-r * 0.05, r * 0.6), c + vec2(-r * 0.6, r * 0.6), c + vec2(-r * 0.6, r * 0.05)], st));
        }
        Icon::Heart => {
            p.add(Shape::closed_line(heart_path(c, r * 0.85), st));
        }
        Icon::HeartFill => {
            // Kalp içbükey: merkezin biraz altından yelpaze üçgenlerle doldur.
            let pts = heart_path(c, r * 0.85);
            let o = c + vec2(0.0, r * 0.1);
            for i in 0..pts.len() {
                tri(p, o, pts[i], pts[(i + 1) % pts.len()], col);
            }
        }
        Icon::Devices => {
            p.rect_stroke(Rect::from_min_max(c + vec2(-r * 0.75, -r * 0.55), c + vec2(r * 0.15, r * 0.35)), 2.0, st, egui::StrokeKind::Middle);
            p.rect_filled(Rect::from_min_max(c + vec2(r * 0.3, -r * 0.35), c + vec2(r * 0.75, r * 0.6)), 2.0, col);
            p.line_segment([c + vec2(-r * 0.5, r * 0.6), c + vec2(-r * 0.1, r * 0.6)], st);
        }
        Icon::Lock | Icon::Unlock => {
            p.rect_filled(Rect::from_min_max(c + vec2(-r * 0.55, -r * 0.1), c + vec2(r * 0.55, r * 0.7)), 3.0, col);
            let (from, to) = if matches!(icon, Icon::Lock) { (pi, 2.0 * pi) } else { (pi, 1.75 * pi) };
            arc(p, c + vec2(0.0, -r * 0.15), r * 0.38, from, to, st);
            if matches!(icon, Icon::Lock) {
                p.line_segment([c + vec2(-r * 0.38, -r * 0.15), c + vec2(-r * 0.38, -r * 0.05)], st);
                p.line_segment([c + vec2(r * 0.38, -r * 0.15), c + vec2(r * 0.38, -r * 0.05)], st);
            }
        }
        Icon::Friends | Icon::User | Icon::Artist => {
            p.circle_stroke(c + vec2(0.0, -r * 0.3), r * 0.3, st);
            arc(p, c + vec2(0.0, r * 0.75), r * 0.62, pi * 1.08, pi * 1.92, st);
            if matches!(icon, Icon::Friends) {
                p.circle_filled(c + vec2(r * 0.55, -r * 0.55), r * 0.18, col);
            }
        }
        Icon::Bell => {
            arc(p, c + vec2(0.0, -r * 0.1), r * 0.45, pi, 2.0 * pi, st);
            p.line_segment([c + vec2(-r * 0.45, -r * 0.1), c + vec2(-r * 0.5, r * 0.4)], st);
            p.line_segment([c + vec2(r * 0.45, -r * 0.1), c + vec2(r * 0.5, r * 0.4)], st);
            p.line_segment([c + vec2(-r * 0.65, r * 0.4), c + vec2(r * 0.65, r * 0.4)], st);
            p.circle_filled(c + vec2(0.0, r * 0.62), r * 0.12, col);
        }
        Icon::Mail => {
            let b = Rect::from_center_size(c, vec2(r * 1.5, r * 1.05));
            p.rect_filled(b, 3.0, col);
            p.add(Shape::line(vec![b.left_top() + vec2(2.0, 2.0), b.center() + vec2(0.0, r * 0.05), b.right_top() + vec2(-2.0, 2.0)], Stroke::new(st.width, Color32::from_black_alpha(160))));
        }
        Icon::Dots => {
            for x in [-0.55, 0.0, 0.55] {
                p.circle_filled(c + vec2(r * x, 0.0), r * 0.12, col);
            }
        }
        Icon::Pin => {
            p.add(Shape::line(vec![c + vec2(-r * 0.15, -r * 0.7), c + vec2(r * 0.7, r * 0.15)], st));
            p.add(Shape::closed_line(
                vec![c + vec2(0.05, -r * 0.45), c + vec2(r * 0.45, -r * 0.05), c + vec2(r * 0.05, r * 0.3), c + vec2(-r * 0.3, -r * 0.05)],
                st,
            ));
            p.line_segment([c + vec2(-r * 0.12, r * 0.12), c + vec2(-r * 0.65, r * 0.65)], st);
        }
        Icon::List => {
            for (y, w) in [(-0.45, 1.0), (0.0, 1.0), (0.45, 0.6)] {
                p.line_segment([c + vec2(-r * 0.7, r * y), c + vec2(r * (-0.7 + 1.4 * w), r * y)], st);
            }
        }
        Icon::Collapse => {
            p.line_segment([c + vec2(-r * 0.65, -r * 0.6), c + vec2(-r * 0.65, r * 0.6)], st);
            p.line_segment([c + vec2(-r * 0.35, 0.0), c + vec2(r * 0.65, 0.0)], st);
            p.add(Shape::line(vec![c + vec2(0.0, -r * 0.35), c + vec2(-r * 0.35, 0.0), c + vec2(0.0, r * 0.35)], st));
        }
        Icon::Cast => {
            p.rect_stroke(Rect::from_min_max(c + vec2(-r * 0.7, -r * 0.55), c + vec2(r * 0.7, r * 0.45)), 3.0, st, egui::StrokeKind::Middle);
            arc(p, c + vec2(-r * 0.7, r * 0.6), r * 0.45, -pi / 2.0, 0.0, st);
            p.circle_filled(c + vec2(-r * 0.6, r * 0.5), r * 0.1, col);
        }
        Icon::Rocket => {
            p.add(Shape::closed_line(vec![c + vec2(r * 0.6, -r * 0.6), c + vec2(-r * 0.05, r * 0.25), c + vec2(-r * 0.25, r * 0.05)], st));
            p.line_segment([c + vec2(-r * 0.35, r * 0.35), c + vec2(-r * 0.7, r * 0.7)], st);
            p.line_segment([c + vec2(-r * 0.15, -r * 0.05), c + vec2(-r * 0.55, -r * 0.05)], st);
            p.line_segment([c + vec2(r * 0.05, r * 0.15), c + vec2(r * 0.05, r * 0.55)], st);
        }
        Icon::Compass => {
            p.circle_stroke(c, r * 0.75, st);
            p.add(Shape::convex_polygon(vec![c + vec2(r * 0.35, -r * 0.35), c + vec2(r * 0.1, r * 0.1), c + vec2(-r * 0.1, -r * 0.1)], col, Stroke::NONE));
            p.add(Shape::convex_polygon(vec![c + vec2(-r * 0.35, r * 0.35), c + vec2(-r * 0.1, -r * 0.1), c + vec2(r * 0.1, r * 0.1)], col.gamma_multiply(0.5), Stroke::NONE));
        }
        Icon::Clock => {
            p.circle_stroke(c, r * 0.75, st);
            p.add(Shape::line(vec![c + vec2(0.0, -r * 0.45), c, c + vec2(r * 0.3, r * 0.2)], st));
        }
        Icon::Grid => {
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                p.rect_stroke(Rect::from_center_size(c + vec2(r * 0.32 * x, r * 0.32 * y), Vec2::splat(r * 0.5)), 2.0, st, egui::StrokeKind::Middle);
            }
        }
        Icon::Note => {
            p.line_segment([c + vec2(r * 0.15, r * 0.4), c + vec2(r * 0.15, -r * 0.65)], st);
            p.add(Shape::line(vec![c + vec2(r * 0.15, -r * 0.65), c + vec2(r * 0.6, -r * 0.4)], st));
            p.circle_filled(c + vec2(-r * 0.15, r * 0.45), r * 0.3, col);
        }
        Icon::Playlist => {
            for (y, w) in [(-0.5, 1.0), (-0.1, 1.0), (0.3, 0.55)] {
                p.line_segment([c + vec2(-r * 0.75, r * y), c + vec2(r * (-0.75 + 1.1 * w), r * y)], st);
            }
            p.line_segment([c + vec2(r * 0.55, r * 0.55), c + vec2(r * 0.55, -r * 0.1)], st);
            p.circle_filled(c + vec2(r * 0.35, r * 0.58), r * 0.2, col);
        }
        Icon::Logout => {
            p.add(Shape::line(vec![c + vec2(-r * 0.05, -r * 0.7), c + vec2(-r * 0.7, -r * 0.7), c + vec2(-r * 0.7, r * 0.7), c + vec2(-r * 0.05, r * 0.7)], st));
            p.line_segment([c + vec2(-r * 0.25, 0.0), c + vec2(r * 0.7, 0.0)], st);
            arrow_head(p, c + vec2(r * 0.75, 0.0), vec2(1.0, 0.0), r * 0.35, col);
        }
        Icon::Broadcast | Icon::Radio | Icon::Podcast => {
            p.circle_filled(c, r * 0.16, col);
            for k in [0.45, 0.78] {
                arc(p, c, r * k, -0.7, 0.7, st);
                arc(p, c, r * k, pi - 0.7, pi + 0.7, st);
            }
        }
        Icon::Mic => {
            p.rect_stroke(Rect::from_center_size(c + vec2(0.0, -r * 0.2), vec2(r * 0.55, r * 0.95)), r * 0.28, st, egui::StrokeKind::Middle);
            arc(p, c + vec2(0.0, -r * 0.05), r * 0.5, 0.0, pi, st);
            p.line_segment([c + vec2(0.0, r * 0.45), c + vec2(0.0, r * 0.75)], st);
        }
        Icon::Sliders => {
            for (y, k) in [(-0.45, -0.25), (0.0, 0.3), (0.45, -0.1)] {
                p.line_segment([c + vec2(-r * 0.7, r * y), c + vec2(r * 0.7, r * y)], st);
                p.circle_filled(c + vec2(r * k, r * y), r * 0.15, col);
            }
        }
        Icon::Info => {
            p.circle_filled(c, r * 0.75, col);
            let bg = Color32::from_black_alpha(200);
            p.rect_filled(Rect::from_center_size(c + vec2(0.0, -r * 0.1), vec2(r * 0.14, r * 0.6)), 1.0, bg);
            p.circle_filled(c + vec2(0.0, r * 0.38), r * 0.09, bg);
        }
        Icon::Layers => {
            for y in [-0.3, 0.05, 0.4] {
                p.add(Shape::closed_line(
                    vec![c + vec2(-r * 0.7, r * y), c + vec2(0.0, r * (y - 0.3)), c + vec2(r * 0.7, r * y), c + vec2(0.0, r * (y + 0.3))],
                    Stroke::new(st.width * 0.8, col),
                ));
            }
        }
        Icon::Disc | Icon::Album => {
            p.circle_stroke(c, r * 0.72, st);
            p.circle_filled(c, r * 0.18, col);
        }
        Icon::Waveform => {
            for (i, h) in [0.35, 0.7, 1.0, 0.55, 0.8, 0.4].iter().enumerate() {
                let x = c.x - r * 0.75 + i as f32 * r * 0.3;
                p.line_segment([pos2(x, c.y - r * 0.6 * h), pos2(x, c.y + r * 0.6 * h)], st);
            }
        }
        Icon::Star => {
            let pts: Vec<Pos2> = (0..10)
                .map(|i| {
                    let a = -pi / 2.0 + i as f32 * pi / 5.0;
                    let rr = if i % 2 == 0 { r * 0.8 } else { r * 0.35 };
                    c + vec2(a.cos(), a.sin()) * rr
                })
                .collect();
            // Yıldız içbükey: merkezden üçgenlerle doldur.
            for i in 0..10 {
                tri(p, c, pts[i], pts[(i + 1) % 10], col);
            }
        }
        Icon::Speaker => {
            p.rect_stroke(Rect::from_center_size(c, vec2(r * 1.0, r * 1.45)), 3.0, st, egui::StrokeKind::Middle);
            p.circle_stroke(c + vec2(0.0, r * 0.2), r * 0.25, st);
            p.circle_filled(c + vec2(0.0, -r * 0.4), r * 0.08, col);
        }
        Icon::Browse => {
            p.rect_filled(Rect::from_center_size(c, Vec2::splat(r * 1.3)), 3.0, col.gamma_multiply(0.25));
            tri(p, c + vec2(-r * 0.22, -r * 0.32), c + vec2(-r * 0.22, r * 0.32), c + vec2(r * 0.32, 0.0), col);
        }
    }
}

/// Çerçevesiz simge düğmesi. `filled` verilirse yuvarlak dolgu (oynat/duraklat için).
pub fn button(ui: &mut egui::Ui, icon: Icon, size: f32, col: Color32, filled: Option<Color32>) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    paint_button(ui, rect, &resp, icon, col, filled);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Verilen dikdörtgende düğme (yerleşimler serbest konumlandırıyor).
pub fn button_at(ui: &mut egui::Ui, rect: Rect, id: impl std::hash::Hash + std::fmt::Debug, icon: Icon, col: Color32, filled: Option<Color32>) -> Response {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    paint_button(ui, rect, &resp, icon, col, filled);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn paint_button(ui: &egui::Ui, rect: Rect, resp: &Response, icon: Icon, col: Color32, filled: Option<Color32>) {
    let col = if resp.hovered() { col.gamma_multiply(1.25) } else { col };
    let size = rect.width().min(rect.height());
    if let Some(bg) = filled {
        ui.painter().circle_filled(rect.center(), size / 2.0, bg);
    }
    let inner = Rect::from_center_size(rect.center(), Vec2::splat(size * if filled.is_some() { 0.44 } else { 0.64 }));
    paint(ui.painter(), inner, icon, col);
}

/// Kaynak rozeti: küçük renkli nokta.
pub fn dot(ui: &mut egui::Ui, col: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.5, col);
}
