//! Sanatçı sahneleri: en çok dinlenen iki sanatçıya özel, büyük oynatıcının zemininde süren
//! ayrıntılı canlandırmalar (Ayarlar → Sanatçı sürprizleri ile kapanır).
//!
//! - **Playboi Carti** ("vamp"): sahne kızıla döner, kenarlar kararır (vuruşla nefes alır), film
//!   greni ve tarama çizgileri; derinlikleri farklı yarasa sürüleri kanat çırparak geçer; arkada
//!   büyük "SLATT" yazısı ara ara RGB kayarak bozulur.
//! - **Young Thug** ("slime"): sahnenin üst kenarında parlak yeşil bir sümük tabakası; damlalar
//!   uzar, ucunda damla toplanır, kopup düşer. Altta pullu bir yılan süzülür, ara ara dilini
//!   çıkarır, vuruşta başını kaldırır; arkada sahne genişliğinde "SLIME SEASON".
//!
//! Her şey zamanın saf fonksiyonu (durum yok): hareketi azalt açıkken çizilmez. Dokular yalnız
//! gren için (160×162 px, bir kez).

use std::f32::consts::PI;

use eframe::egui::{self, Align2, Color32, Mesh, Pos2, Rect, Stroke, Vec2, epaint::Vertex, pos2, vec2};

/// Sahnesi olan sanatçılar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scene {
    Vamp,
    Slime,
}

/// Parçanın ilk sanatçısına göre sahne.
pub(crate) fn scene_for(artist: &str) -> Option<Scene> {
    let n: String = artist.split(", ").next().unwrap_or(artist).chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    match n.as_str() {
        "playboicarti" | "carti" => Some(Scene::Vamp),
        "youngthug" | "thugger" | "slimeshady" => Some(Scene::Slime),
        _ => None,
    }
}

/// Sahnelerin tek seferlik dokuları.
#[derive(Default)]
pub(crate) struct Scenes {
    grain: Option<egui::TextureHandle>,
}

/// Bir karede sahnenin girdileri.
pub(crate) struct Frame {
    pub stage: Rect,
    /// İçeriğin bittiği alt çizgi (oynatıcı çubuğunun üstü).
    pub floor: f32,
    pub t: f64,
    /// Müziğin gücü (0..1) ve vuruş etkisi (0..1).
    pub energy: f32,
    pub punch: f32,
}

impl Scenes {
    pub(crate) fn draw(&mut self, ctx: &egui::Context, p: &egui::Painter, scene: Scene, f: &Frame) {
        match scene {
            Scene::Vamp => self.vamp(ctx, p, f),
            Scene::Slime => slime(p, f),
        }
    }

    // ------------------------------------------------------------------ vamp

    fn vamp(&mut self, ctx: &egui::Context, p: &egui::Painter, f: &Frame) {
        let s = f.stage;
        let t = f.t as f32;
        let beat = f.punch.max(f.energy * 0.5);
        // Kızıl renk ve vuruşla nefes alan kararan kenarlar.
        p.rect_filled(s, crate::ui::ds::R_XL, Color32::from_rgba_unmultiplied(110, 0, 14, 80));
        vignette(p, s, Color32::from_rgba_unmultiplied(8, 0, 2, (170.0 - 50.0 * beat) as u8), 0.42 + 0.06 * beat);
        // Arkada büyük "SLATT": sahne genişliğinde, alt kenarda yarı kesik (afiş gibi); koyu kırmızı.
        // Ara ara (≈ 4 sn'de bir, 0,25 sn) ve vuruşta RGB kayması ve yatay dilim bozulması.
        let (g, r) = poster(p, "SLATT", s, f.floor, Color32::from_rgba_unmultiplied(150, 10, 26, 40));
        let cycle = (t / 4.3).fract();
        let glitch = if cycle > 0.94 { ((cycle - 0.94) / 0.06 * PI).sin() } else { 0.0 } + 0.6 * f.punch * f.punch;
        if glitch > 0.02 {
            let d = 7.0 * glitch;
            p.galley(r.min + vec2(-d, 0.0), g.clone(), Color32::from_rgba_unmultiplied(255, 0, 40, (60.0 * glitch) as u8));
            p.galley(r.min + vec2(d, 0.0), g.clone(), Color32::from_rgba_unmultiplied(0, 220, 255, (36.0 * glitch) as u8));
            for k in 0..4 {
                let y0 = r.top() + r.height() * (0.15 + 0.2 * k as f32);
                let band = Rect::from_min_max(pos2(r.left() - 40.0, y0), pos2(r.right() + 40.0, y0 + r.height() * 0.07));
                let dx = (hash(k as f32 + (t * 12.0).floor()) - 0.5) * 40.0 * glitch;
                p.with_clip_rect(band.intersect(p.clip_rect())).galley(r.min + vec2(dx, 0.0), g.clone(), Color32::from_rgba_unmultiplied(200, 20, 40, 70));
            }
        }
        // Yarasalar: üç derinlik; uzaktakiler küçük, soluk ve yavaş.
        for i in 0..12 {
            let fi = i as f32;
            let depth = [0.45, 0.7, 1.0][i % 3];
            let speed = 26.0 + 30.0 * depth + 12.0 * hash(fi * 3.1);
            let span = s.width() + 240.0;
            let x = s.right() + 120.0 - ((t * speed + hash(fi) * span) % span);
            let y = s.top() + s.height() * (0.12 + 0.55 * hash(fi * 7.7)) + (t * (0.7 + 0.3 * depth) + fi).sin() * 22.0 * depth;
            let size = 34.0 * depth;
            let flap = t * (7.0 + 3.0 * depth + 6.0 * f.punch) + fi * 1.3;
            let alpha = 0.35 + 0.65 * depth;
            bat(p, pos2(x, y), size, flap, alpha);
        }
        // Gren ve tarama çizgileri (24 kare/sn'de atlayan, tekrar eden doku).
        let tex = self.grain.get_or_insert_with(|| ctx.load_texture("sahne-gren", grain_image(), egui::TextureOptions::NEAREST_REPEAT)).id();
        let frame = (f.t * 24.0).floor() as f32;
        let (ox, oy) = (hash(frame), hash(frame + 0.5));
        let uv = Rect::from_min_size(pos2(ox, oy), vec2(s.width() / 160.0, s.height() / 162.0));
        p.add(egui::epaint::RectShape::filled(s, crate::ui::ds::R_XL, Color32::from_white_alpha(46)).with_texture(tex, uv));
        // Vuruşta kızıl çakma.
        if f.punch > 0.05 {
            p.rect_filled(s, crate::ui::ds::R_XL, Color32::from_rgba_unmultiplied(200, 0, 30, (36.0 * f.punch) as u8));
        }
    }
}

/// Kenarlardan içe doğru kararma (dikdörtgen halka degradesi; tek ağ).
fn vignette(p: &egui::Painter, s: Rect, edge: Color32, inner: f32) {
    let mut m = Mesh::default();
    let c = s.center();
    let ring = |m: &mut Mesh, k: f32, col: Color32| {
        for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let corner = pos2(egui::lerp(s.left()..=s.right(), x), egui::lerp(s.top()..=s.bottom(), y));
            m.vertices.push(Vertex { pos: c + (corner - c) * k, uv: egui::epaint::WHITE_UV, color: col });
        }
    };
    ring(&mut m, 1.0, edge);
    ring(&mut m, 1.0 - inner * 0.5, Color32::TRANSPARENT);
    for i in 0..4u32 {
        let j = (i + 1) % 4;
        m.add_triangle(i, j, i + 4);
        m.add_triangle(j, j + 4, i + 4);
    }
    p.add(egui::Shape::mesh(m));
}

/// Kanat çırpan yarasa: gövde, kulaklı baş ve tarak kenarlı iki kanat (omuzdan yelpaze). `flap`
/// kanat evresi; kanatlar yukarıdayken açık, aşağıdayken kapanık.
fn bat(p: &egui::Painter, c: Pos2, size: f32, flap: f32, alpha: f32) {
    let body = Color32::from_rgba_unmultiplied(14, 4, 7, (240.0 * alpha) as u8);
    let rim = Color32::from_rgba_unmultiplied(220, 30, 50, (90.0 * alpha) as u8);
    let up = flap.sin();
    let open = 0.55 + 0.45 * flap.cos().abs();
    for side in [-1.0f32, 1.0] {
        // Kanadın dış çizgisi: omuzdan uca, sonra üç parmak arası tarak.
        let shoulder = c + vec2(side * size * 0.12, -size * 0.05);
        let tip = shoulder + vec2(side * size * 1.15 * open, -size * 0.55 * up);
        let mut outline = vec![shoulder, shoulder.lerp(tip, 0.5) + vec2(0.0, -size * 0.18 * up.max(0.0) - size * 0.05), tip];
        for k in 1..=3 {
            let f = 1.0 - k as f32 / 3.5;
            let finger = shoulder.lerp(tip, f) + vec2(0.0, size * (0.32 + 0.1 * k as f32) * (1.0 - 0.4 * up));
            let scallop = shoulder.lerp(tip, f + 0.12) + vec2(0.0, size * 0.18);
            outline.push(scallop);
            outline.push(finger);
        }
        outline.push(c + vec2(side * size * 0.08, size * 0.18));
        for (col, off) in [(rim, vec2(0.0, -1.2)), (body, Vec2::ZERO)] {
            let mut m = Mesh::default();
            m.vertices.push(Vertex { pos: shoulder + off, uv: egui::epaint::WHITE_UV, color: col });
            for q in &outline {
                m.vertices.push(Vertex { pos: *q + off, uv: egui::epaint::WHITE_UV, color: col });
            }
            for i in 1..outline.len() as u32 {
                m.add_triangle(0, i, i + 1);
            }
            p.add(egui::Shape::mesh(m));
        }
    }
    // Gövde ve kulaklı baş.
    p.circle_filled(c + vec2(0.0, size * 0.05), size * 0.16, body);
    let head = c + vec2(0.0, -size * 0.14);
    p.circle_filled(head, size * 0.11, body);
    for side in [-1.0f32, 1.0] {
        let ear = vec![head + vec2(side * size * 0.04, -size * 0.06), head + vec2(side * size * 0.11, -size * 0.24), head + vec2(side * size * 0.12, -size * 0.02)];
        p.add(egui::Shape::convex_polygon(ear, body, Stroke::NONE));
    }
    // Kırmızı gözler.
    for side in [-1.0f32, 1.0] {
        p.circle_filled(head + vec2(side * size * 0.04, -size * 0.01), (size * 0.022).max(0.8), Color32::from_rgba_unmultiplied(255, 40, 60, (230.0 * alpha) as u8));
    }
}

/// Film greni: rastgele gri noktalar; her üçüncü satır biraz koyu (tarama çizgisi).
fn grain_image() -> egui::ColorImage {
    let (w, h) = (160usize, 162usize);
    let mut rng = 0x2545_F491_4F6C_DD1Du64;
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        for _ in 0..w {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            let n = (rng % 1000) as f32 / 1000.0;
            let scan = if y % 3 == 0 { 0.5 } else { 0.0 };
            // Beyaz kum ve siyah tarama çizgisi; ikisi de az örtücü.
            px.push(if n > 0.93 { Color32::from_white_alpha(((n - 0.93) * 2000.0) as u8) } else { Color32::from_black_alpha((70.0 * scan + 40.0 * n * n) as u8) });
        }
    }
    egui::ColorImage { size: [w, h], pixels: px, source_size: Vec2::new(w as f32, h as f32) }
}

/// Sahne genişliğinde büyük yazı, alt kenarda üçte biri kesik; galley ve yeri döner.
fn poster(p: &egui::Painter, text: &str, s: Rect, floor: f32, color: Color32) -> (std::sync::Arc<egui::Galley>, Rect) {
    let probe = p.layout_no_wrap(text.into(), crate::fonts::bold(100.0), color);
    // 8 noktalık adımlarla: pencere boyu değişirken yazı atlasına sürekli yeni boy eklenmesin.
    let size = ((100.0 * s.width() * 0.92 / probe.size().x.max(1.0)).clamp(60.0, 360.0) / 8.0).floor() * 8.0;
    let g = p.layout_no_wrap(text.into(), crate::fonts::bold(size), color);
    let r = Align2::CENTER_TOP.anchor_size(pos2(s.center().x, floor - g.size().y * 0.62), g.size());
    p.with_clip_rect(Rect::from_min_max(s.min, pos2(s.right(), floor)).intersect(p.clip_rect())).galley(r.min, g.clone(), color);
    (g, r)
}

/// 0..1 arası tekrar edilebilir sözde rastgele.
fn hash(x: f32) -> f32 {
    ((x * 12.9898).sin() * 43758.547).fract().abs()
}

// ------------------------------------------------------------------ slime

const SLIME: Color32 = Color32::from_rgb(111, 220, 60);
const SLIME_DARK: Color32 = Color32::from_rgb(38, 120, 22);

fn slime(p: &egui::Painter, f: &Frame) {
    let s = f.stage;
    let t = f.t as f32;
    // Üstten yeşil ışık.
    let glow = Rect::from_min_max(s.min, pos2(s.right(), s.top() + s.height() * 0.45));
    let mut m = Mesh::default();
    m.colored_vertex(glow.left_top(), Color32::from_rgba_unmultiplied(80, 200, 40, 46));
    m.colored_vertex(glow.right_top(), Color32::from_rgba_unmultiplied(80, 200, 40, 46));
    m.colored_vertex(glow.right_bottom(), Color32::TRANSPARENT);
    m.colored_vertex(glow.left_bottom(), Color32::TRANSPARENT);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
    // Arkada "SLIME SEASON": sahne genişliğinde, alt kenarda kesik.
    poster(p, "SLIME SEASON", s, f.floor, Color32::from_rgba_unmultiplied(70, 200, 40, 48));
    snake(p, f);
    // Üst kenarda sümük tabakası ve damlalar (köşe yuvarlaklığından içeride).
    let inset = crate::ui::ds::R_XL + 6.0;
    let (x0, x1) = (s.left() + inset, s.right() - inset);
    let top = s.top();
    let wobble = 1.0 + 0.25 * f.punch;
    let edge = |x: f32| top + 20.0 + 5.0 * ((x * 0.025 + t * 0.7).sin() + 0.6 * (x * 0.061 - t * 0.9).sin()) * wobble;
    let n = 64;
    let mut band = Mesh::default();
    for i in 0..=n {
        let x = egui::lerp(x0..=x1, i as f32 / n as f32);
        // Uçlara doğru incelir (köşelerde kesik durmasın).
        let taper = ((i.min(n - i) as f32) / 6.0).min(1.0);
        let y = top + (edge(x) - top) * taper;
        band.colored_vertex(pos2(x, top), SLIME_DARK);
        band.colored_vertex(pos2(x, y), SLIME);
        if i > 0 {
            let b = (i as u32 - 1) * 2;
            band.add_triangle(b, b + 2, b + 1);
            band.add_triangle(b + 2, b + 3, b + 1);
        }
    }
    p.add(egui::Shape::mesh(band));
    // Parlak çizgi (ıslak görünüm).
    let shine: Vec<Pos2> = (0..=n).map(|i| egui::lerp(x0 + 120.0..=x1 - 120.0, i as f32 / n as f32)).map(|x| pos2(x, edge(x) - 6.0)).collect();
    p.add(egui::Shape::line(shine, Stroke::new(1.5, Color32::from_white_alpha(70))));
    // Damlalar: uzar, ucunda damla toplanır, kopar ve düşer.
    for i in 0..9 {
        let fi = i as f32;
        let x = egui::lerp(x0 + 40.0..=x1 - 40.0, (fi + 0.5 * hash(fi * 5.1)) / 9.0);
        let period = 5.5 + 3.0 * hash(fi * 2.3);
        let ph = ((t + hash(fi) * period) / period).fract();
        let root = edge(x) - 2.0;
        let grow = (ph / 0.7).min(1.0);
        let len = (18.0 + 60.0 * hash(fi * 9.9)) * grow * grow * wobble;
        let blob = 6.0 + 5.0 * grow;
        let w0 = 14.0;
        if ph < 0.7 {
            drip(p, x, root, len, w0, blob);
        } else {
            // Koptu: damla düşer ve söner; iz kısalır.
            let k = (ph - 0.7) / 0.3;
            let fall = 0.5 * 1400.0 * (k * period * 0.3).powi(2);
            let stump = (18.0 + 60.0 * hash(fi * 9.9)) * (1.0 - k) * 0.4;
            drip(p, x, root, stump, w0, 3.0 + 2.0 * (1.0 - k));
            let y = root + (18.0 + 60.0 * hash(fi * 9.9)) + fall;
            if y < f.floor {
                let a = 1.0 - k * 0.6;
                p.circle_filled(pos2(x, y), blob * 0.9, SLIME.gamma_multiply(a));
                p.circle_filled(pos2(x - blob * 0.3, y - blob * 0.3), blob * 0.25, Color32::from_white_alpha((150.0 * a) as u8));
            }
        }
    }
}

/// Yol boyunca kalınlığı değişen tüp: kenarlar `edge`, orta çizgi `mid` renginde (yuvarlak
/// görünüm). `off` bütün tüpü kaydırır (gölge için).
fn tube(p: &egui::Painter, pts: &[Pos2], radius: &dyn Fn(usize) -> f32, off: Vec2, edge: Color32, mid: Color32) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    let mut m = Mesh::default();
    for i in 0..n {
        let dir = if i == 0 { pts[0] - pts[1] } else if i == n - 1 { pts[n - 2] - pts[n - 1] } else { pts[i - 1] - pts[i + 1] };
        let dir = if dir.length() > 1e-3 { dir.normalized() } else { vec2(1.0, 0.0) };
        let side = vec2(-dir.y, dir.x);
        let r = radius(i);
        let c = pts[i] + off;
        m.colored_vertex(c + side * r, edge);
        m.colored_vertex(c - vec2(0.0, r * 0.25), mid);
        m.colored_vertex(c - side * r, edge);
        if i > 0 {
            let (a, b) = ((i as u32 - 1) * 3, i as u32 * 3);
            for k in 0..2 {
                m.add_triangle(a + k, b + k, a + k + 1);
                m.add_triangle(b + k, b + k + 1, a + k + 1);
            }
        }
    }
    // Kuyruk ucu ve baş arkası yuvarlak.
    p.add(egui::Shape::mesh(m));
    p.circle_filled(pts[n - 1] + off, radius(n - 1), edge);
}

/// Tek damla: kökte geniş, aşağı inceliyor; ucunda yuvarlak damla ve parlak nokta.
fn drip(p: &egui::Painter, x: f32, root: f32, len: f32, w0: f32, blob: f32) {
    let end = root + len;
    let w1 = (blob * 0.9).min(w0);
    let body = vec![pos2(x - w0 / 2.0, root), pos2(x + w0 / 2.0, root), pos2(x + w1 / 2.0, end), pos2(x - w1 / 2.0, end)];
    p.add(egui::Shape::convex_polygon(body, SLIME, Stroke::NONE));
    p.circle_filled(pos2(x, end), blob, SLIME);
    p.circle_stroke(pos2(x, end), blob, Stroke::new(1.0, SLIME_DARK.gamma_multiply(0.6)));
    p.circle_filled(pos2(x - blob * 0.35, end - blob * 0.35), blob * 0.28, Color32::from_white_alpha(170));
}

/// Pullu yılan: başın yolu zamana bağlı; gövde aynı yolu geriden izler (dönüşlerde doğal
/// olarak toplanır). Ara ara dil çıkarır; vuruşta başı kalkar.
fn snake(p: &egui::Painter, f: &Frame) {
    let s = f.stage;
    let t = f.t as f32;
    let (left, right) = (s.left() + s.width() * 0.06, s.right() - s.width() * 0.06);
    let base = f.floor - 30.0;
    let head_at = |tt: f32| -> Pos2 {
        let x = egui::lerp(left..=right, 0.5 + 0.5 * (tt * 0.11).sin());
        let y = base + 9.0 * (tt * 2.6).sin();
        pos2(x, y)
    };
    const N: usize = 40;
    let lift = 10.0 * f.punch;
    let pts: Vec<Pos2> = (0..N).map(|i| head_at(t - i as f32 * 0.13) - vec2(0.0, if i < 4 { lift * (1.0 - i as f32 / 4.0) } else { 0.0 })).collect();
    // Kalınlık: baştan sonra hafifçe kalınlaşır, kuyruğa doğru incelir.
    let radius = |i: usize| {
        let u = i as f32 / (N - 1) as f32;
        (3.0 + 10.0 * (u * PI).sin().powf(0.6) * (1.0 - 0.75 * u)).max(1.5)
    };
    // Gölge, kenar çizgisi, gövde (kenarı koyu, sırtı parlak: tüp gibi).
    tube(p, &pts, &|i| radius(i) + 1.0, vec2(0.0, 7.0), Color32::from_black_alpha(55), Color32::from_black_alpha(55));
    tube(p, &pts, &|i| radius(i) + 1.4, Vec2::ZERO, SLIME_DARK, SLIME_DARK);
    tube(p, &pts, &radius, Vec2::ZERO, Color32::from_rgb(52, 150, 34), SLIME);
    // Pullar: sırt boyunca koyu baklavalar ve ince sırt parıltısı.
    for i in (3..N - 4).step_by(2) {
        let c = pts[i];
        let dir = (pts[i - 1] - pts[i + 1]).normalized();
        let side = vec2(-dir.y, dir.x);
        let d = radius(i) * 0.42;
        p.add(egui::Shape::convex_polygon(vec![c + dir * d * 1.3, c + side * d, c - dir * d * 1.3, c - side * d], Color32::from_rgba_unmultiplied(30, 100, 20, 150), Stroke::NONE));
    }
    let ridge: Vec<Pos2> = (1..N - 3).map(|i| pts[i] - vec2(0.0, radius(i) * 0.5)).collect();
    p.add(egui::Shape::line(ridge, Stroke::new(1.2, Color32::from_white_alpha(70))));
    // Baş: gövdenin yönüne bakan iri oval, gözler, dil.
    let head = pts[0];
    let dir = (pts[0] - pts[2]).normalized();
    let dir = if dir.is_finite() && dir.length() > 0.1 { dir } else { vec2(1.0, 0.0) };
    let side = vec2(-dir.y, dir.x);
    let snout = head + dir * 12.0;
    // Baş: yöne dönük damla biçimi (geniş arka, sivri burun).
    let shape: Vec<Pos2> = (0..24)
        .map(|k| {
            let a = k as f32 / 24.0 * std::f32::consts::TAU;
            let (sa, ca) = a.sin_cos();
            let fwd = if ca > 0.0 { 15.0 } else { 9.0 };
            head + dir * (ca * fwd) + side * (sa * (10.5 - 2.5 * ca.max(0.0)))
        })
        .collect();
    p.add(egui::Shape::convex_polygon(shape.iter().map(|q| *q + vec2(0.0, 1.2)).collect(), SLIME_DARK, Stroke::NONE));
    p.add(egui::Shape::convex_polygon(shape, SLIME, Stroke::NONE));
    p.circle_filled(head - dir * 2.0 - vec2(0.0, 4.0), 3.5, Color32::from_white_alpha(70));
    for k in [-1.0f32, 1.0] {
        let eye = head + dir * 4.0 + side * k * 6.0 - vec2(0.0, 2.0);
        p.circle_filled(eye, 3.2, Color32::from_rgb(250, 220, 60));
        p.line_segment([eye - vec2(0.0, 2.2), eye + vec2(0.0, 2.2)], Stroke::new(1.3, Color32::BLACK));
    }
    // Dil: her ~2,4 sn'de bir, 0,35 sn titrek ve çatallı.
    let cyc = (t / 2.4).fract();
    if cyc < 0.15 {
        let out = (cyc / 0.15 * PI).sin() * 16.0;
        let tip = snout + dir * (6.0 + out) + side * (t * 40.0).sin() * 1.5;
        let red = Color32::from_rgb(220, 40, 60);
        p.line_segment([snout + dir * 5.0, tip], Stroke::new(1.6, red));
        for k in [-1.0f32, 1.0] {
            p.line_segment([tip, tip + dir * 4.0 + side * k * 3.0], Stroke::new(1.3, red));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_first_artist_only() {
        assert_eq!(scene_for("Playboi Carti, Pi’erre Bourne"), Some(Scene::Vamp));
        assert_eq!(scene_for("Young Thug"), Some(Scene::Slime));
        assert_eq!(scene_for("Yeat, Young Thug"), None);
        assert_eq!(scene_for("Drake"), None);
    }

    #[test]
    fn hash_is_unit_range() {
        for i in 0..1000 {
            let h = hash(i as f32 * 0.37);
            assert!((0.0..1.0).contains(&h));
        }
    }
}
