//! Plak kapak stili (büyük oynatıcı): kapak, dönen bir plağın ortasındaki etiket olur.
//!
//! - Plak 33⅓ devirle döner; duraklayınca ataletle yavaşlar, çalınca hızlanır.
//! - Oluklar ince halkalar; ışık yansıması sabit kalır (ışık plakla dönmez), o yüzden dönüş
//!   etiketten ve oluklardaki küçük düzensizliklerden okunur.
//! - Pikap kolu sağ üstte: çalarken iğne plağın dış oluğuna iner, duraklayınca kalkar.
//!
//! Hepsi tek karede birkaç ağ (mesh); doku yalnız kapak.

use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Stroke, TextureId, epaint::Vertex, pos2, vec2};
use std::f32::consts::{PI, TAU};

/// Dönüş ve kol durumu (parça değişse de sürer: plak dönmeye devam eder).
#[derive(Default)]
pub(crate) struct Vinyl {
    angle: f32,
    speed: f32,
    /// Kol: 0 = kalkık (dinlenmede), 1 = iğne plakta.
    arm: f32,
    arm_v: f32,
}

/// 33⅓ devir/dk (rad/sn).
const RPM33: f32 = 33.333 / 60.0 * TAU;

impl Vinyl {
    /// Her kare. Hâlâ hareket varsa true (yeniden çizim gerekir).
    pub(crate) fn update(&mut self, playing: bool, dt: f32, reduced: bool) -> bool {
        // Kol önce iner, plak sonra hızlanır; duraklayınca kol kalkar, plak yavaşlar.
        let arm_target = if playing { 1.0 } else { 0.0 };
        if reduced {
            self.arm = arm_target;
            self.arm_v = 0.0;
        } else {
            let (w, d) = (9.0, self.arm - arm_target);
            let e = (-w * dt).exp();
            let c = self.arm_v + w * d;
            self.arm = arm_target + (d + c * dt) * e;
            self.arm_v = (c - w * (d + c * dt)) * e;
        }
        let want = if playing && self.arm > 0.85 && !reduced { RPM33 } else { 0.0 };
        let k = if want > self.speed { 1.8 } else { 1.1 };
        self.speed += (want - self.speed) * (1.0 - (-k * dt).exp());
        if self.speed < 0.01 && want == 0.0 {
            self.speed = 0.0;
        }
        self.angle = (self.angle + self.speed * dt) % TAU;
        self.speed > 0.0 || (self.arm - arm_target).abs() > 0.002
    }
}

/// Plağı `rect`'in (kare) içine çiz. `label`: kapağın dokusu (yoksa kapak rengi), `tint`: kapağın
/// ortam rengi (ışık yansımasına hafifçe karışır).
pub(crate) fn paint(p: &egui::Painter, rect: Rect, label: Option<TextureId>, tint: Color32, v: &Vinyl) {
    let w = rect.width();
    let c = rect.center();
    let r = w * 0.47;
    // Gölge: plağın altında yumuşak, hafifçe aşağıda.
    for i in 0..8 {
        let k = i as f32 / 8.0;
        p.circle_filled(c + vec2(0.0, r * 0.05), r * (1.0 + 0.05 * k), Color32::from_black_alpha((26.0 * (1.0 - k)) as u8));
    }
    // Gövde: kenarı biraz açık (kenar pahı), içi derin siyah.
    p.circle_filled(c, r, Color32::from_rgb(22, 22, 25));
    p.circle_filled(c, r * 0.985, Color32::from_rgb(10, 10, 12));
    // Oluklar: ince halkalar; aralarda parça boşlukları (biraz daha koyu, daha geniş).
    let mut rr = r * 0.95;
    let mut n = 0;
    while rr > r * 0.40 {
        let gap = n % 23 == 22;
        let a = if gap { 4 } else { 9 + (n * 7 % 5) as u8 };
        p.circle_stroke(c, rr, Stroke::new(if gap { 1.6 } else { 0.6 }, Color32::from_white_alpha(a)));
        rr -= if gap { 4.0 } else { (w / 210.0).max(1.6) };
        n += 1;
    }
    // Dönen düzensizlik: oluklarda iki hafif parıltı lekesi plakla döner (dönüş gözle görülür).
    for k in 0..2 {
        let a = v.angle + k as f32 * PI;
        let at = c + vec2(a.cos(), a.sin()) * r * 0.72;
        p.circle_filled(at, r * 0.035, Color32::from_white_alpha(5));
    }
    // Işık yansıması: sabit iki karşılıklı yelpaze (ışık plakla dönmez).
    sheen(p, c, r * 0.42, r * 0.97, tint);
    // Etiket: kapak, plakla döner.
    let lr = r * 0.37;
    match label {
        Some(tex) => disc_texture(p, c, lr, tex, v.angle),
        None => {
            p.circle_filled(c, lr, tint);
        }
    }
    // Etiket kenarı ve iğne deliği (mil).
    p.circle_stroke(c, lr, Stroke::new(1.5, Color32::from_black_alpha(120)));
    p.circle_filled(c, r * 0.035, Color32::from_rgb(200, 200, 205));
    p.circle_filled(c - vec2(r * 0.008, r * 0.008), r * 0.018, Color32::from_rgb(245, 245, 250));
    p.circle_stroke(c, r * 0.035, Stroke::new(1.0, Color32::from_black_alpha(140)));
    tonearm(p, rect, c, r, v.arm);
}

/// Plağın arkasında kendi renginde yumuşak ışık: merkezden dışa sönen dairesel degrade (tek ağ).
pub(crate) fn halo(p: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    const N: usize = 96;
    let mut m = Mesh::default();
    let ring = |m: &mut Mesh, rr: f32, col: Color32| {
        for i in 0..N {
            let a = i as f32 / N as f32 * TAU;
            m.vertices.push(Vertex { pos: c + vec2(a.cos(), a.sin()) * rr, uv: egui::epaint::WHITE_UV, color: col });
        }
    };
    ring(&mut m, r * 0.9, color);
    ring(&mut m, r * 1.12, color.gamma_multiply(0.45));
    ring(&mut m, r * 1.45, Color32::TRANSPARENT);
    for band in 0..2u32 {
        for i in 0..N as u32 {
            let (a, b) = (band * N as u32 + i, band * N as u32 + (i + 1) % N as u32);
            m.add_triangle(a, b, a + N as u32);
            m.add_triangle(b, b + N as u32, a + N as u32);
        }
    }
    p.add(egui::Shape::mesh(m));
}

/// Dokuyu dönen bir daire olarak çiz (üçgen yelpazesi, doku koordinatları döner).
fn disc_texture(p: &egui::Painter, c: Pos2, r: f32, tex: TextureId, angle: f32) {
    const N: usize = 96;
    let mut m = Mesh::with_texture(tex);
    m.vertices.push(Vertex { pos: c, uv: pos2(0.5, 0.5), color: Color32::WHITE });
    for i in 0..=N {
        let a = i as f32 / N as f32 * TAU;
        let (s, co) = a.sin_cos();
        let ua = a - angle;
        m.vertices.push(Vertex { pos: c + vec2(co, s) * r, uv: pos2(0.5 + 0.5 * ua.cos(), 0.5 + 0.5 * ua.sin()), color: Color32::WHITE });
    }
    for i in 1..=N as u32 {
        m.add_triangle(0, i, i + 1);
    }
    p.add(egui::Shape::mesh(m));
}

/// Plağın üstünde sabit ışık: iki karşılıklı yelpaze, ortası parlak, kenarlara sönen.
fn sheen(p: &egui::Painter, c: Pos2, r0: f32, r1: f32, tint: Color32) {
    const N: usize = 180;
    let light = crate::ui::ds::mix(Color32::WHITE, tint, 0.25);
    let mut m = Mesh::default();
    let peak = |a: f32| {
        let g = |x: f32| (-(x * x) / (2.0 * 0.22 * 0.22)).exp();
        let d1 = ((a - (-0.75)).rem_euclid(TAU) + PI).rem_euclid(TAU) - PI;
        let d2 = ((a - (PI - 0.75)).rem_euclid(TAU) + PI).rem_euclid(TAU) - PI;
        g(d1) + 0.7 * g(d2)
    };
    for i in 0..=N {
        let a = i as f32 / N as f32 * TAU;
        let dir = vec2(a.cos(), a.sin());
        let k = peak(a);
        let inner = Color32::from_rgba_unmultiplied(light.r(), light.g(), light.b(), (10.0 * k) as u8);
        let mid = Color32::from_rgba_unmultiplied(light.r(), light.g(), light.b(), (34.0 * k) as u8);
        m.vertices.push(Vertex { pos: c + dir * r0, uv: egui::epaint::WHITE_UV, color: inner });
        m.vertices.push(Vertex { pos: c + dir * ((r0 + r1) * 0.5), uv: egui::epaint::WHITE_UV, color: mid });
        m.vertices.push(Vertex { pos: c + dir * r1, uv: egui::epaint::WHITE_UV, color: Color32::TRANSPARENT });
        if i > 0 {
            let b = (i as u32 - 1) * 3;
            let n = i as u32 * 3;
            m.add_triangle(b, n, b + 1);
            m.add_triangle(n, n + 1, b + 1);
            m.add_triangle(b + 1, n + 1, b + 2);
            m.add_triangle(n + 1, n + 2, b + 2);
        }
    }
    p.add(egui::Shape::mesh(m));
}

/// Pikap kolu: sağ üstte döner tabla (pivot), metal kol, ucunda başlık. `arm`: 0 kalkık, 1 plakta.
fn tonearm(p: &egui::Painter, rect: Rect, c: Pos2, r: f32, arm: f32) {
    let w = rect.width();
    let pivot = rect.right_top() + vec2(-w * 0.075, w * 0.09);
    let len = w * 0.66;
    // İğnenin plağın dış oluğuna (≈ 0.86 r) indiği açı; kalkıkken 20° dışarıda.
    let at = |a: f32| pivot + vec2(a.cos(), a.sin()) * len;
    // Aşağıdan (90°) plağa doğru dönerken iğnenin dış oluğa ilk değdiği açı (kol sağ kenardan
    // iner; ikinci çözüm kolu plağın üstünden geçirirdi).
    let mut play = PI * 0.5;
    for i in 0..=180 {
        let a = PI * 0.5 + i as f32 / 180.0 * PI * 0.5;
        if (at(a) - c).length() <= r * 0.86 {
            play = a;
            break;
        }
    }
    let rest = play - 0.36;
    let a = egui::lerp(rest..=play, arm.clamp(-0.1, 1.1));
    let tip = at(a);
    let dir = vec2(a.cos(), a.sin());
    let side = vec2(-dir.y, dir.x);
    let shadow_off = vec2(w * 0.012, w * 0.02) * (1.0 + 0.5 * (1.0 - arm.clamp(0.0, 1.0)));
    let thick = (w * 0.016).max(3.0);
    // Gölge, sonra kol (ışıklı kenarla), sonra başlık ve pivot.
    p.line_segment([pivot + shadow_off, tip + shadow_off], Stroke::new(thick * 1.2, Color32::from_black_alpha(70)));
    p.line_segment([pivot, tip], Stroke::new(thick, Color32::from_rgb(170, 172, 178)));
    p.line_segment([pivot + side * thick * 0.25, tip + side * thick * 0.25], Stroke::new(thick * 0.35, Color32::from_rgb(232, 234, 240)));
    // Başlık (iğne kafası): kola dik küçük dikdörtgen.
    let head = tip + dir * thick * 1.2;
    let hl = thick * 2.6;
    let hw = thick * 1.5;
    let quad = [head - side * hw - dir * hl * 0.5, head + side * hw - dir * hl * 0.5, head + side * hw + dir * hl * 0.5, head - side * hw + dir * hl * 0.5];
    p.add(egui::Shape::convex_polygon(quad.iter().map(|q| *q + shadow_off).collect(), Color32::from_black_alpha(60), Stroke::NONE));
    p.add(egui::Shape::convex_polygon(quad.to_vec(), Color32::from_rgb(58, 58, 64), Stroke::new(1.0, Color32::from_rgb(120, 120, 128))));
    // Pivot: iki katlı metal göbek ve karşı ağırlık.
    let back = pivot - dir * w * 0.07;
    p.line_segment([pivot, back], Stroke::new(thick * 1.1, Color32::from_rgb(120, 122, 128)));
    p.circle_filled(back, w * 0.03, Color32::from_rgb(70, 70, 76));
    p.circle_filled(pivot + shadow_off * 0.5, w * 0.05, Color32::from_black_alpha(80));
    p.circle_filled(pivot, w * 0.048, Color32::from_rgb(52, 52, 58));
    p.circle_filled(pivot, w * 0.032, Color32::from_rgb(150, 152, 160));
    p.circle_filled(pivot - vec2(w * 0.006, w * 0.006), w * 0.014, Color32::from_rgb(230, 232, 238));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spins_up_after_arm_lands_and_coasts_down() {
        let mut v = Vinyl::default();
        let dt = 1.0 / 60.0;
        for _ in 0..240 {
            v.update(true, dt, false);
        }
        assert!(v.arm > 0.98 && (v.speed - RPM33).abs() < 0.05, "kol iner, plak 33⅓'e çıkar: {} {}", v.arm, v.speed);
        v.update(false, dt, false);
        assert!(v.speed > RPM33 * 0.9, "duraklayınca hemen durmaz (atalet)");
        for _ in 0..600 {
            v.update(false, dt, false);
        }
        assert_eq!(v.speed, 0.0);
        assert!(v.arm < 0.02);
        assert!(!v.update(false, dt, false), "durunca çizim gerekmez");
    }

    #[test]
    fn reduced_motion_never_spins() {
        let mut v = Vinyl::default();
        for _ in 0..120 {
            v.update(true, 1.0 / 60.0, true);
        }
        assert_eq!(v.speed, 0.0);
        assert_eq!(v.arm, 1.0);
    }
}
