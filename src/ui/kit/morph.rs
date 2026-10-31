//! Oynat ↔ duraklat dönüşümü: iki simgenin solup büyümesi yerine üçgen ikiye ayrılıp iki
//! çubuğa akar (Apple'ın oynatıcılarındaki gibi). Her yarı dört köşeli bir şekil; köşeler
//! üçgen hâliyle çubuk hâli arasında yumuşak eğriyle (yay) geçer.

use eframe::egui::{Color32, Painter, Pos2, Shape, Stroke, pos2};

/// `t`: 0 = oynat (üçgen), 1 = duraklat (iki çubuk). `size`: simgenin kutusu (kenar).
pub(crate) fn play_pause(p: &Painter, center: Pos2, size: f32, t: f32, color: Color32) {
    let t = t.clamp(0.0, 1.0);
    // Üçgen: sol kenar dikey, uç sağda; gözle ortalanması için ağırlık merkezi biraz sola.
    let h = size * 0.86;
    let w = h * 0.88;
    let x0 = center.x - w * 0.42;
    let (top, bottom) = (center.y - h / 2.0, center.y + h / 2.0);
    let tip = pos2(x0 + w, center.y);
    // Üçgenin iki yarısı (orta dikeyden bölünmüş): sol yamuk + sağ küçük üçgen (dörtgen gibi).
    let mid = x0 + w * 0.5;
    let mid_top = center.y - h * 0.25;
    let mid_bot = center.y + h * 0.25;
    let tri_left = [pos2(x0, top), pos2(mid, mid_top), pos2(mid, mid_bot), pos2(x0, bottom)];
    let tri_right = [pos2(mid, mid_top), tip, tip, pos2(mid, mid_bot)];
    // Duraklat: iki çubuk.
    let bw = size * 0.26;
    let gap = size * 0.2;
    let bh = size * 0.8;
    let (bt, bb) = (center.y - bh / 2.0, center.y + bh / 2.0);
    let l0 = center.x - gap / 2.0 - bw;
    let r0 = center.x + gap / 2.0;
    let bar_left = [pos2(l0, bt), pos2(l0 + bw, bt), pos2(l0 + bw, bb), pos2(l0, bb)];
    let bar_right = [pos2(r0, bt), pos2(r0 + bw, bt), pos2(r0 + bw, bb), pos2(r0, bb)];
    // Geçiş eğrisi: hafif aşan yay (çubuklar yerine oturur).
    let e = spring(t);
    let lerp = |a: [Pos2; 4], b: [Pos2; 4]| -> Vec<Pos2> { a.iter().zip(b.iter()).map(|(p, q)| pos2(p.x + (q.x - p.x) * e, p.y + (q.y - p.y) * e)).collect() };
    for pts in [lerp(tri_left, bar_left), lerp(tri_right, bar_right)] {
        // Köşeleri yumuşatmak için ince aynı renkli kontur (dolgu ile birlikte).
        p.add(Shape::convex_polygon(pts, color, Stroke::new(size * 0.06, color)));
    }
}

/// 0..1 → 0..1, sonunda ~%4 taşıp oturan yay.
fn spring(t: f32) -> f32 {
    let c = 1.2;
    let x = t - 1.0;
    1.0 + (c + 1.0) * x * x * x + c * x * x
}

#[cfg(test)]
mod tests {
    use super::spring;

    #[test]
    fn spring_starts_and_ends_in_place() {
        assert!(spring(0.0).abs() < 1e-5);
        assert!((spring(1.0) - 1.0).abs() < 1e-5);
        assert!((0..=20).map(|i| spring(i as f32 / 20.0)).fold(0.0f32, f32::max) < 1.06);
    }
}
