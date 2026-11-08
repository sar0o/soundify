//! Coşku modu (büyük oynatıcı, açılıp kapatılabilir): ses iş parçacığının yakaladığı vuruşlara
//! (`audio::Meter::beats`) sahne ışıkla tepki verir; oyun efekti değil, sahne ışığı gibi:
//!
//! - Vuruşta kapağın arkasındaki kendi renginde ışık kabarır ve yavaşça söner (hızlı yükseliş,
//!   yumuşak sönüş); kapak çok hafif öne gelir.
//! - Işığın içinde projektör hüzmesindeki gibi toz zerreleri süzülür; vuruşta parlarlar.
//! - Patlamada (sessiz girişten nakarata) geniş, sıcak bir ışık kapaktan sahneye yayılır.
//! - Söz satırının parıltısı vuruşla güçlenir (`punch`).
//!
//! Vuruş sesin kendisinden yakalanır: yalnız bu cihazda çalan ses için çalışır.

use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Vec2, vec2};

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
    /// Işığın ekrandaki hâli: vuruşa hızlı yükselir, `punch` ile söner.
    glow: f32,
    /// Son patlamanın anı (geniş ışık dalgası).
    drop_at: f64,
    /// Sesin anlık düzeyi ve bas enerjisi (yumuşatılmış): vuruş aralarında da sahne nefes alır.
    level: f32,
    bass: f32,
    /// Vuruşlarda kapaktan açılan halkalar (döngüsel tampon): (an, güç).
    rings: [(f64, f32); 6],
    next_ring: usize,
    /// Hüzmelerin dönüşü (bas güçlüyken hızlanır).
    spin: f32,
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

    /// Her kare sesin düzeyi (0..1) ve bas enerjisi (0..1): vuruş aralarında da sahne sese
    /// göre nefes alır. Yükselirken hızlı, inerken yumuşak (ışık birden kesilmesin).
    pub(crate) fn feed(&mut self, level: f32, bass: f32, dt: f32) {
        let follow = |cur: f32, target: f32, up: f32, down: f32| {
            let k = if target > cur { up } else { down };
            cur + (target - cur) * (1.0 - (-dt / k).exp())
        };
        self.level = follow(self.level, level.clamp(0.0, 1.0), 0.05, 0.25);
        self.bass = follow(self.bass, bass.clamp(0.0, 1.0), 0.04, 0.18);
        self.spin += dt * (0.05 + 0.22 * self.bass);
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

    /// Kapağın sese göre öne gelmesi (çarpan): güçlü vuruşlarda sıçrar, aralarda bas enerjisiyle
    /// hafifçe nefes alır (şarkı sürdükçe durmaz).
    pub(crate) fn pump(&self) -> f32 {
        let k = (self.punch - 0.4).max(0.0) / 0.6;
        1.0 + 0.018 * k * k + 0.012 * self.drop + 0.010 * self.bass
    }

    /// Eski sarsıntı kaldırıldı (oyun hissi veriyordu): her zaman sıfır.
    pub(crate) fn shake(&mut self) -> Vec2 {
        Vec2::ZERO
    }

    /// Vuruş geldi: kapaktan bir halka açılır, patlamaysa ayrıca geniş ışık dalgası.
    pub(crate) fn burst(&mut self, _from: Rect, beat: Beat, now: f64) {
        if beat.drop {
            self.drop_at = now;
        }
        // Zayıf vuruşlar halka açmaz (sahne kalabalıklaşmasın).
        if beat.strength > 0.25 {
            self.rings[self.next_ring] = (now, beat.strength.max(if beat.drop { 1.0 } else { 0.0 }));
            self.next_ring = (self.next_ring + 1) % self.rings.len();
        }
    }

    /// Sahne ışığı ve toz zerreleri. `cover`: kapak (ışık onun arkasından), `tint`: kapağın rengi.
    /// `rich`: hüzmeler ve toz zerreleri (bellek profili "Hafif" iken kapalı; ışık ve halkalar
    /// her profilde çizilir).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw(&mut self, p: &egui::Painter, stage: Rect, cover: Rect, tint: Color32, now: f64, dt: f32, rich: bool) {
        // Hızlı yükseliş (~60 ms), sönüş `punch` ile.
        let target = self.punch();
        self.glow = if target > self.glow { self.glow + (target - self.glow) * (1.0 - (-dt / 0.06).exp()) } else { target };
        let focus = if cover.is_positive() { cover.center() } else { stage.center() };
        let base = if cover.is_positive() { cover.width() * 0.5 } else { stage.height() * 0.3 };
        let warm = crate::ui::ds::mix(tint, Color32::from_rgb(255, 236, 210), 0.35);
        // Sesin kendisi: vuruş aralarında da ışık bas enerjisiyle nefes alır.
        let live = (self.glow + 0.55 * self.bass + 0.25 * self.level).min(1.4);
        // Sahne hüzmeleri: kapağın arkasından çıkan geniş ışık kolları, yavaşça döner; bas
        // güçlendikçe açılır ve parlar. (Işığın altında, kapağın arkasında kalır.)
        if rich && live > 0.05 {
            beams(p, stage, focus, base, self.spin, live, warm);
        }
        // Kapağın arkasında kabaran ışık.
        if live > 0.01 {
            light(p, focus, base * (1.35 + 0.45 * live), alpha(warm, 0.26 * live));
            light(p, focus, base * (2.2 + 0.8 * live), alpha(tint, 0.13 * live));
        }
        // Vuruş dalgaları: kapağın kendi biçiminde (yuvarlatılmış kare) dışa açılıp sönen
        // çerçeveler — kapak sesi itiyormuş gibi. Daire yerine kapağın biçimi: sahneye oturur.
        if cover.is_positive() {
            for (at, strength) in self.rings {
                let k = ((now - at) / (0.55 + 0.35 * strength as f64)) as f32;
                if !(0.0..1.0).contains(&k) {
                    continue;
                }
                let e = 1.0 - (1.0 - k).powi(3);
                let grow = base * (0.10 + 0.55 * strength) * e;
                let a = (1.0 - k).powi(2) * (0.40 + 0.45 * strength);
                let w = 1.5 + 2.5 * strength * (1.0 - k);
                p.rect_stroke(cover.expand(grow), crate::ui::ds::R_L + grow * 0.5, egui::Stroke::new(w, alpha(warm, a)), egui::StrokeKind::Outside);
            }
        }
        // Patlama: kapaktan sahneye açılan geniş ışık (1,6 sn).
        let k = ((now - self.drop_at) / 1.6) as f32;
        if (0.0..1.0).contains(&k) {
            let e = 1.0 - (1.0 - k).powi(3);
            light(p, focus, base * (1.5 + 4.0 * e), alpha(warm, 0.18 * (1.0 - k)));
        }
        // Toz zerreleri: ışığın çevresinde yavaşça süzülür; vuruşta parlar.
        if !rich {
            return;
        }
        let t = now as f32;
        for i in 0..36 {
            let fi = i as f32;
            let h = |x: f32| ((x * 12.9898).sin() * 43_758.547).fract().abs();
            let ang = h(fi * 1.3) * std::f32::consts::TAU + t * (0.02 + 0.03 * h(fi * 2.1));
            let dist = base * (0.7 + 1.6 * h(fi * 3.7));
            let drift = vec2((t * 0.17 + fi).sin(), (t * 0.11 + fi * 1.7).cos()) * 10.0;
            let at = focus + vec2(ang.cos(), ang.sin() * 0.8) * dist + drift;
            if !stage.contains(at) {
                continue;
            }
            let twinkle = 0.5 + 0.5 * (t * (0.6 + h(fi * 5.3)) + fi).sin();
            let a = (0.08 + 0.5 * self.glow + 0.25 * self.bass) * twinkle * (1.0 - (dist / (base * 2.4)).min(1.0) * 0.6);
            if a < 0.02 {
                continue;
            }
            p.circle_filled(at, 0.7 + 1.1 * h(fi * 7.7), alpha(warm, a));
        }
    }

    pub(crate) fn busy(&self) -> bool {
        self.glow > 0.01 || self.punch > 0.01 || self.drop > 0.01 || self.bass > 0.01 || self.level > 0.01
    }
}

fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

/// Sahne hüzmeleri: merkezden dışa açılan, uçta sönen geniş ışık kolları (projektör gibi).
/// `spin` döndürür, `k` (0..1,4) parlaklık ve açıklık.
fn beams(p: &egui::Painter, stage: Rect, c: Pos2, base: f32, spin: f32, k: f32, color: Color32) {
    const N: usize = 5;
    let len = (stage.width().max(stage.height())) * 0.75;
    let mut m = Mesh::default();
    for i in 0..N {
        let a0 = spin * std::f32::consts::TAU + i as f32 / N as f32 * std::f32::consts::TAU;
        // Kol genişliği bas ile açılır.
        let half = (0.05 + 0.055 * k.min(1.0)) * std::f32::consts::TAU / 2.0;
        let tip = alpha(color, 0.0);
        let root = alpha(color, (0.10 * k).min(0.22));
        let at = |ang: f32, r: f32| c + vec2(ang.cos(), ang.sin() * 0.78) * r;
        let i0 = m.vertices.len() as u32;
        m.colored_vertex(at(a0, base * 0.6), root);
        m.colored_vertex(at(a0 - half, len), tip);
        m.colored_vertex(at(a0 + half, len), tip);
        m.add_triangle(i0, i0 + 1, i0 + 2);
    }
    p.add(m);
}

/// Merkezden dışa sönen yumuşak ışık (tek ağ).
fn light(p: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    const N: u32 = 64;
    let mut m = Mesh::default();
    m.colored_vertex(c, color);
    for (k, f) in [(0.45f32, 0.55f32), (1.0, 0.0)] {
        for i in 0..N {
            let a = i as f32 / N as f32 * std::f32::consts::TAU;
            m.colored_vertex(c + vec2(a.cos(), a.sin()) * r * k, color.gamma_multiply(f));
        }
    }
    for i in 0..N {
        let j = (i + 1) % N;
        m.add_triangle(0, 1 + i, 1 + j);
        m.add_triangle(1 + i, 1 + N + i, 1 + j);
        m.add_triangle(1 + j, 1 + N + i, 1 + N + j);
    }
    p.add(m);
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
        assert!(h.pump() > 1.003, "güçlü vuruşta kapak hafifçe öne gelir");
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
