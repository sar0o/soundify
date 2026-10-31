//! Coşku modu (büyük oynatıcı, açılıp kapatılabilir): çalan sesin anlık gücünden vuruş
//! yakalanır; vuruşlarda zemin nabız gibi parlar, kapaktan dışa kıvılcımlar saçılır, sahne çok
//! hafif sarsılır ve söz satırının parıltısı güçlenir. Patlamalarda (ani güç artışı) etki büyür.
//!
//! Ses gücü `audio::Meter`'dan gelir (çıkışa giden örneklerin kısa pencereli RMS'i).

use eframe::egui::{self, Color32, Pos2, Rect, Vec2, vec2};

struct Spark {
    pos: Pos2,
    vel: Vec2,
    born: f64,
    life: f32,
    size: f32,
}

#[derive(Default)]
pub(crate) struct Hype {
    /// Yumuşatılmış güç ve uzun ortalaması (vuruş eşiği için).
    level: f32,
    avg: f32,
    /// Son vuruşun etkisi (1'den sıfıra söner) ve anı.
    punch: f32,
    last_beat: f64,
    /// Patlama: ortalamanın çok üstüne çıkan güç (nakarat girişi gibi).
    drop: f32,
    sparks: Vec<Spark>,
    rng: u64,
}

impl Hype {
    /// Her kare: yeni güç (0..1), zaman. Vuruş olduysa true.
    pub(crate) fn update(&mut self, raw: f32, now: f64, dt: f32) -> bool {
        let raw = raw.clamp(0.0, 1.0);
        self.level += (raw - self.level) * (1.0 - (-dt * 30.0).exp());
        self.avg += (raw - self.avg) * (1.0 - (-dt * 1.2).exp());
        self.punch *= (-dt * 5.5).exp();
        self.drop *= (-dt * 1.6).exp();
        let beat = self.level > 0.08 && self.level > self.avg * 1.35 && now - self.last_beat > 0.22;
        if beat {
            self.last_beat = now;
            let strength = ((self.level / self.avg.max(0.02)) - 1.0).clamp(0.3, 1.6);
            self.punch = self.punch.max(strength / 1.6);
            if self.level > self.avg * 2.0 && self.level > 0.35 {
                self.drop = 1.0;
            }
        }
        beat
    }

    /// Vuruş etkisi (0..1): söz parıltısı ve zemin için.
    pub(crate) fn punch(&self) -> f32 {
        self.punch.max(self.drop * 0.6)
    }

    /// Sahne sarsıntısı (piksel).
    pub(crate) fn shake(&mut self) -> Vec2 {
        let k = self.punch * self.punch * 3.0 + self.drop * 2.0;
        if k < 0.05 {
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

    /// Vuruşta kapağın kenarından dışa kıvılcım saç.
    pub(crate) fn burst(&mut self, from: Rect, now: f64) {
        let n = (8.0 + 18.0 * self.punch + 20.0 * self.drop) as usize;
        for _ in 0..n {
            let a = self.rand() * std::f32::consts::TAU;
            let dir = vec2(a.cos(), a.sin());
            let start = from.center() + dir * from.width().min(from.height()) * 0.5;
            let speed = 120.0 + 260.0 * self.rand() * (0.6 + self.punch);
            let life = 0.6 + 0.6 * self.rand();
            let size = 1.5 + 2.5 * self.rand();
            self.sparks.push(Spark { pos: start, vel: dir * speed, born: now, life, size });
        }
        if self.sparks.len() > 400 {
            let extra = self.sparks.len() - 400;
            self.sparks.drain(..extra);
        }
    }

    /// Zemin nabzı ve kıvılcımlar. `tint`: kapağın rengi.
    pub(crate) fn draw(&mut self, p: &egui::Painter, stage: Rect, focus: Pos2, tint: Color32, now: f64, dt: f32) {
        let k = self.punch();
        if k > 0.02 {
            let r = stage.width().max(stage.height()) * (0.35 + 0.15 * k);
            for i in 0..10 {
                let f = 1.0 - i as f32 / 10.0;
                p.circle_filled(focus, r * f, Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), (k * 16.0 * (1.0 - f) + 1.0) as u8));
            }
        }
        // Kıvılcımlar: sürtünmeyle yavaşlar, söner.
        let drag = (-dt * 2.2).exp();
        self.sparks.retain_mut(|s| {
            let age = (now - s.born) as f32;
            if age > s.life {
                return false;
            }
            s.vel *= drag;
            s.pos += s.vel * dt;
            let f = 1.0 - age / s.life;
            let c = crate::ui::ds::mix(Color32::WHITE, tint, 0.4);
            p.circle_filled(s.pos, s.size * (0.6 + 0.4 * f), Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (230.0 * f) as u8));
            true
        });
    }

    pub(crate) fn busy(&self) -> bool {
        !self.sparks.is_empty() || self.punch > 0.01 || self.drop > 0.01
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_beats_on_jumps_not_on_steady_sound() {
        let mut h = Hype::default();
        let dt = 1.0 / 60.0;
        let mut t = 0.0;
        // Sabit ses: vuruş yok (ilk ısınma dışında).
        for _ in 0..240 {
            h.update(0.3, t, dt);
            t += dt as f64;
        }
        let mut beats = 0;
        for _ in 0..120 {
            beats += h.update(0.3, t, dt) as u32;
            t += dt as f64;
        }
        assert_eq!(beats, 0, "sabit seste vuruş olmamalı");
        // Ani yükseliş: vuruş.
        let mut hit = false;
        for _ in 0..6 {
            hit |= h.update(0.9, t, dt);
            t += dt as f64;
        }
        assert!(hit, "ani yükselişte vuruş yakalanmalı");

    }
}
