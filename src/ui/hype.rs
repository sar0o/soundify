//! Coşku modu (büyük oynatıcı, açılıp kapatılabilir): ses iş parçacığının yakaladığı vuruşlara
//! (`audio::Meter::beats`) sahne tepki verir.
//!
//! - Bas vuruşu (davul, 808): kapak hoparlör zarı gibi bir an büyür, kenarından ışık halkası
//!   yayılır, kıvılcımlar saçılır, zemin nabız gibi parlar.
//! - Hafif vuruş (trampet, hi-hat): yalnız küçük nabız ve birkaç kıvılcım.
//! - Patlama (sessiz girişten nakarata): büyük halka, kıvılcım yağmuru, çok kısa sarsıntı.
//! - Söz satırının parıltısı vuruşla güçlenir (`punch`).
//!
//! Vuruş sesin kendisinden yakalanır: yalnız bu cihazda çalan ses için çalışır.

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2, vec2};

struct Spark {
    pos: Pos2,
    vel: Vec2,
    born: f64,
    life: f32,
    size: f32,
}

/// Kapaktan yayılan ışık halkası.
struct Ring {
    born: f64,
    strength: f32,
}

#[derive(Default)]
pub(crate) struct Hype {
    /// Son vuruşun etkisi (1'den sıfıra söner).
    punch: f32,
    /// Patlamanın etkisi (daha yavaş söner).
    drop: f32,
    /// Meter sayaçlarının son görülen değerleri.
    seen_beats: u32,
    seen_drops: u32,
    /// Sayaçlar ilk kez okundu mu (açılışta eski vuruşlar patlamasın).
    primed: bool,
    sparks: Vec<Spark>,
    rings: Vec<Ring>,
    rng: u64,
}

/// Bir karede gelen vuruş: gücü (0..1) ve patlama mı.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Beat {
    pub strength: f32,
    pub drop: bool,
}

impl Hype {
    /// Her kare: Meter sayaçları (vuruş sayısı, son gücü, patlama sayısı). Yeni vuruş varsa döner.
    pub(crate) fn update(&mut self, beats: (u32, f32), drops: u32, dt: f32) -> Option<Beat> {
        self.punch *= (-dt * 6.0).exp();
        self.drop *= (-dt * 1.4).exp();
        if !self.primed {
            self.primed = true;
            self.seen_beats = beats.0;
            self.seen_drops = drops;
            return None;
        }
        if beats.0 == self.seen_beats {
            return None;
        }
        self.seen_beats = beats.0;
        let drop = drops != self.seen_drops;
        self.seen_drops = drops;
        let strength = beats.1.clamp(0.0, 1.0);
        self.punch = self.punch.max(strength);
        if drop {
            self.drop = 1.0;
        }
        Some(Beat { strength, drop })
    }

    /// Duraklayınca ya da coşku kapanınca: sayaçları izlemeye devam et ama etki üretme.
    pub(crate) fn idle(&mut self, beats: (u32, f32), drops: u32, dt: f32) {
        self.seen_beats = beats.0;
        self.seen_drops = drops;
        self.primed = true;
        self.punch *= (-dt * 6.0).exp();
        self.drop *= (-dt * 1.4).exp();
    }

    /// Vuruş etkisi (0..1): söz parıltısı ve zemin için.
    pub(crate) fn punch(&self) -> f32 {
        self.punch.max(self.drop * 0.6)
    }

    /// Kapağın vuruşla büyümesi (çarpan): yalnız güçlü vuruşlarda belirgin.
    pub(crate) fn pump(&self) -> f32 {
        let k = (self.punch - 0.35).max(0.0) / 0.65;
        1.0 + 0.028 * k * k + 0.02 * self.drop
    }

    /// Sahne sarsıntısı (piksel): yalnız patlamada, çok kısa.
    pub(crate) fn shake(&mut self) -> Vec2 {
        let k = self.drop * self.drop * 3.0;
        if k < 0.1 {
            return Vec2::ZERO;
        }
        vec2(self.rand() - 0.5, self.rand() - 0.5) * k
    }

    fn rand(&mut self) -> f32 {
        if self.rng == 0 {
            self.rng = 0x9E37_79B9_7F4A_7C15;
        }
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng % 10_000) as f32 / 10_000.0
    }

    /// Vuruşta kapağın kenarından dışa kıvılcım saç; güçlüyse halka da yay.
    pub(crate) fn burst(&mut self, from: Rect, beat: Beat, now: f64) {
        let n = if beat.drop { 60 } else { (2.0 + 22.0 * beat.strength * beat.strength) as usize };
        for _ in 0..n {
            let a = self.rand() * std::f32::consts::TAU;
            let dir = vec2(a.cos(), a.sin());
            // Kare kapağın kenarına: yöne göre en yakın kenar noktası.
            let half = from.size() / 2.0;
            let t = (half.x / dir.x.abs().max(1e-3)).min(half.y / dir.y.abs().max(1e-3));
            let start = from.center() + dir * t;
            let speed = 110.0 + 280.0 * self.rand() * (0.5 + beat.strength) * if beat.drop { 1.5 } else { 1.0 };
            let life = 0.55 + 0.6 * self.rand();
            let size = 1.2 + 2.4 * self.rand();
            self.sparks.push(Spark { pos: start, vel: dir * speed, born: now, life, size });
        }
        if self.sparks.len() > 360 {
            let extra = self.sparks.len() - 360;
            self.sparks.drain(..extra);
        }
        if beat.strength > 0.45 || beat.drop {
            self.rings.push(Ring { born: now, strength: if beat.drop { 1.6 } else { beat.strength } });
            if self.rings.len() > 6 {
                self.rings.remove(0);
            }
        }
    }

    /// Zemin nabzı, halkalar ve kıvılcımlar. `cover`: kapak (halkalar onun kenarından), `tint`:
    /// kapağın rengi.
    pub(crate) fn draw(&mut self, p: &egui::Painter, stage: Rect, cover: Rect, tint: Color32, now: f64, dt: f32) {
        let focus = if cover.is_positive() { cover.center() } else { stage.center() };
        let k = self.punch();
        if k > 0.02 {
            let r = stage.width().max(stage.height()) * (0.35 + 0.15 * k);
            for i in 0..10 {
                let f = 1.0 - i as f32 / 10.0;
                p.circle_filled(focus, r * f, Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), (k * 16.0 * (1.0 - f) + 1.0) as u8));
            }
        }
        // Halkalar: kapağın kenarından dışa yayılan ışık; ince parlak çizgi ve çevresinde yumuşak
        // hale. Kapağa yakın kalır (yandaki yazılara binmez), büyüdükçe incelir ve söner.
        let light = crate::ui::ds::mix(Color32::WHITE, tint, 0.3);
        let rgba = |a: f32| Color32::from_rgba_unmultiplied(light.r(), light.g(), light.b(), (255.0 * a.clamp(0.0, 1.0)) as u8);
        self.rings.retain(|ring| {
            let age = (now - ring.born) as f32;
            let life = 0.6 + 0.25 * ring.strength;
            if age > life || !cover.is_positive() {
                return false;
            }
            let e = 1.0 - (1.0 - age / life).powi(3);
            let grow = 4.0 + 46.0 * e * ring.strength.min(1.3);
            let rect = cover.expand(grow);
            let fade = (1.0 - age / life).powi(2) * ring.strength.min(1.0);
            let r = crate::ui::ds::R_L + grow * 0.5;
            for (w, a) in [(14.0, 0.035), (7.0, 0.06), (1.4, 0.42)] {
                p.rect_stroke(rect, r, Stroke::new(w * (1.0 - 0.5 * e), rgba(a * fade)), egui::StrokeKind::Middle);
            }
            true
        });
        // Kıvılcımlar: hızları yönünde kısa çizgi (ışık izi); sürtünmeyle yavaşlar, söner.
        let drag = (-dt * 2.2).exp();
        let c = crate::ui::ds::mix(Color32::WHITE, tint, 0.35);
        self.sparks.retain_mut(|s| {
            let age = (now - s.born) as f32;
            if age > s.life {
                return false;
            }
            s.vel *= drag;
            s.pos += s.vel * dt;
            let f = 1.0 - age / s.life;
            let col = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (235.0 * f) as u8);
            let tail = s.pos - s.vel * 0.035;
            p.line_segment([tail, s.pos], Stroke::new(s.size * (0.5 + 0.5 * f), col.gamma_multiply(0.55)));
            p.circle_filled(s.pos, s.size * (0.45 + 0.35 * f), col);
            true
        });
    }

    pub(crate) fn busy(&self) -> bool {
        !self.sparks.is_empty() || !self.rings.is_empty() || self.punch > 0.01 || self.drop > 0.01
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_counter_values_are_beats_old_ones_are_not() {
        let mut h = Hype::default();
        let dt = 1.0 / 60.0;
        // Açılışta sayaç zaten 40: geçmiş vuruşlar patlamaz.
        assert_eq!(h.update((40, 0.9), 2, dt), None);
        assert_eq!(h.update((40, 0.9), 2, dt), None);
        let b = h.update((41, 0.8), 2, dt).expect("yeni vuruş");
        assert!(!b.drop && (b.strength - 0.8).abs() < 1e-6);
        assert!(h.pump() > 1.01, "güçlü vuruşta kapak büyür");
        let b = h.update((42, 1.0), 3, dt).expect("patlama");
        assert!(b.drop);
        // Söner.
        for _ in 0..240 {
            h.update((42, 1.0), 3, dt);
        }
        assert!(h.punch() < 0.05 && h.pump() < 1.001);
    }

    #[test]
    fn soft_beats_do_not_pump_the_cover() {
        let mut h = Hype::default();
        h.update((0, 0.0), 0, 0.016);
        h.update((1, 0.2), 0, 0.016);
        assert!(h.pump() < 1.001);
        assert!(h.punch() > 0.15, "hafif vuruş nabzı yine de yakar");
    }
}
