//! Ortak animasyon eğrileri. Daha önce `cubic_out`/`back_out`/yay kopyaları beş ayrı dosyada
//! yaşıyordu; tek yerde dursun. `ds::anim` çıktısını `cubic_out` ile şekillendirir (bkz. ds.rs):
//! egui'nin `animate_bool` değeri doğrusaldır ve mekanik hissettiriyordu.

/// Hızlı başlar, yumuşak oturur (çoğu geçiş için doğru his).
pub(crate) fn cubic_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Hafif taşıp geri oturur (dikkat çekmesi istenen küçük öğeler: tost, kalp).
pub(crate) fn back_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

/// Yavaş girip yavaş çıkar (uzun kaydırmalar, sayfa içi büyük hareket).
pub(crate) fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Kritik sönümlü yay adımı: `pos`/`vel` hedefe doğru ilerletilir. Kare hızından bağımsız;
/// `stiffness` tipik 150–300 (büyük = hızlı).
pub(crate) fn spring(pos: &mut f32, vel: &mut f32, target: f32, stiffness: f32, dt: f32) {
    let dt = dt.min(1.0 / 20.0);
    let damping = 2.0 * stiffness.sqrt();
    *vel += (-stiffness * (*pos - target) - damping * *vel) * dt;
    *pos += *vel * dt;
}

/// Üstel yaklaşma: her saniyede aradaki farkın `(1 - e^-k)`'sı kapanır (kare hızından bağımsız).
pub(crate) fn approach(cur: f32, target: f32, k: f32, dt: f32) -> f32 {
    cur + (target - cur) * (1.0 - (-k * dt).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_hit_endpoints() {
        for f in [cubic_out, back_out, smooth] {
            assert!(f(0.0).abs() < 1e-5);
            assert!((f(1.0) - 1.0).abs() < 1e-4);
        }
        // back_out ortada 1'i aşar (taşma karakteri).
        assert!(back_out(0.8) > 1.0);
        // cubic_out hızlı başlar.
        assert!(cubic_out(0.3) > 0.3);
    }

    #[test]
    fn spring_settles_without_ringing_forever() {
        let (mut p, mut v) = (0.0f32, 0.0f32);
        for _ in 0..240 {
            spring(&mut p, &mut v, 1.0, 230.0, 1.0 / 60.0);
        }
        assert!((p - 1.0).abs() < 0.01 && v.abs() < 0.05);
    }
}
