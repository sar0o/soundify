//! Coşku modu (büyük oynatıcı, açılıp kapatılabilir): ses iş parçacığının yakaladığı vuruşlara
//! (`audio::Meter::beats`) sahne, konser ışığı gibi tepki verir; oyun efekti değil:
//!
//! - Kapağın renginde yumuşak ışık alanları sahnede yavaşça dolaşır; bas güçlendikçe büyüyüp
//!   parlar (dönen hüzme, düzgün çizgi yok: ışık sisin içinden geliyormuş gibi).
//! - Vuruşta kapak yaylı bir esnemeyle öne gelip yerine oturur (anlık sıçrama değil) ve kapaktan
//!   çizgi değil, havayı iten yumuşak bir ışık dalgası yayılır.
//! - Bas kenarları hafifçe karartır: ışık ortada toplanır, sahne derinleşir.
//! - Toz zerreleri sıcak havada yükselir gibi süzülür; bas güçlüyken hızlanır, vuruşta parlar.
//! - Patlamada (sessiz girişten nakarata) geniş, sıcak bir ışık sahneye yayılır.
//! - Söz satırının parıltısı vuruşla güçlenir (`punch`).
//!
//! Vuruş sesin kendisinden yakalanır: yalnız bu cihazda çalan ses için çalışır.

use crate::ui::sense::Pulse;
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
    /// Kapağın yaylı esnemesi: konum ve hız (vuruş hıza itki verir).
    kick: f32,
    kick_v: f32,
    /// Toz zerrelerinin yükselişi (bas güçlüyken hızlanır).
    rise: f32,
    /// Son karede algıdan gelen hi-hat zarfı (tozun hızına karışır).
    hats: f32,
    /// Dolaşan ışık alanlarının kendi saati: tempoyla hızlanır (120 BPM = gerçek zaman).
    drift: f32,
    /// Bant vuruşlarının bir önceki karedeki değeri (yeni vuruşu yükselen kenardan anlamak için).
    prev_hits: [f32; 3],
    /// Trampet/alkış: sahneyi yanlamasına yalayan kısa ışık (an, yön, güç).
    slaps: [(f64, f32, f32); 3],
    next_slap: usize,
    /// Hi-hat kıvılcımları: son vuruşun anı ve gücü.
    spark_at: f64,
    spark: f32,
    /// Vuruş ızgarasına kilitli nefes (kapağın ölçeğine eklenir).
    breath: f32,
    /// Son algılanan ölçü başı (0..1): davul dalgasını büyütür.
    downbeat: f32,
    /// Hi-hat parıltıları: kapağın çevresinde kısa, dört kollu yıldız ışıkları (an, açı, uzaklık
    /// oranı, güç).
    glints: [(f64, f32, f32, f32); 10],
    next_glint: usize,
    /// Gövde (bas gitar/808 uzaması) için yavaş ortalama: zemin ışığı ortalamanın üstünü izler.
    body_avg: f32,
    /// Şarkı sonu kapanış ışığının bir kez yakıldığı an.
    closing_at: f64,
    /// Kullanıcının seçtiği yoğunluk (Sakin 0,6 · Normal 1 · Yoğun 1,4); 0 = varsayılan (1).
    pub(crate) gain: f32,
}

thread_local! {
    /// `draw` boyunca geçerli yoğunluk çarpanı: tüm ışıkların saydamlığı `alpha` içinde ölçeklenir.
    static GAIN: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

impl Hype {
    pub(crate) fn with_gain(gain: f32) -> Self {
        Self { gain, ..Self::default() }
    }

    /// Kapak yayı: hafif yaylı (sönüm ~0,55), vuruştan sonra bir kez taşıp oturur.
    fn spring(&mut self, dt: f32) {
        // Sert yay (tepe ~45 ms): yumuşak yay vuruştan ~80 ms sonra tepe yapıyordu, kapak
        // sesin gerisinde kalıyordu. Sabit küçük adımlarla çözülür: tek adımda (dt ≳ 45 ms,
        // 30 kare/sn'de yavaş bir kare) yay sayısal olarak patlıyor, kapak sahneyi kaplıyordu.
        let (k, c) = (900.0, 36.0);
        let mut left = dt.clamp(0.0, 0.25);
        while left > 0.0 {
            let h = left.min(1.0 / 240.0);
            self.kick_v += (-k * self.kick - c * self.kick_v) * h;
            self.kick += self.kick_v * h;
            left -= h;
        }
        self.kick = self.kick.clamp(-0.04, 0.08);
    }
}

/// Bir karede gelen vuruş: gücü (0..1) ve patlama mı.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Beat {
    pub strength: f32,
    pub drop: bool,
    /// 0 = bas bandı (davul/808), 1 = bas üstü (trampet, hi-hat). Kapağı yalnız davul iter.
    pub band: u8,
}

impl Hype {
    /// Her kare: Meter sayaçları (vuruş sayısı, son gücü, patlama sayısı). Yeni vuruş varsa döner.
    pub(crate) fn update(&mut self, beats: (u32, f32), drops: u32, band: u8, dt: f32) -> Option<Beat> {
        self.punch *= (-dt * 6.0).exp();
        self.drop *= (-dt * 1.4).exp();
        self.spring(dt);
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
        // Güçlü vuruş kapağı belirgin, hafif vuruş neredeyse hiç itmez (karesel). Hi-hat/trampet
        // bandından gelen vuruş kapağı neredeyse hiç itmez: kapağı davul oynatır.
        let push = if band == 0 { 1.0 } else { 0.22 };
        self.kick_v += push * (0.9 * strength * strength + if drop { 0.5 } else { 0.0 });
        self.kick = (self.kick + self.kick_v * dt.min(1.0 / 60.0)).clamp(-0.04, 0.08);
        if drop {
            self.drop = 1.0;
        }
        Some(Beat { strength, drop, band })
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
        // Hi-hat'ler tozu kaldırır: tiz vuruşlu şarkıda zerreler telaşlı, sakin şarkıda süzülür.
        self.rise += dt * (6.0 + 16.0 * self.bass + 26.0 * self.hats + 24.0 * self.punch);
    }

    /// Duraklayınca ya da coşku kapanınca: sayaçları izlemeye devam et ama etki üretme.
    pub(crate) fn idle(&mut self, beats: (u32, f32), drops: u32, dt: f32) {
        self.seen_beats = beats.0;
        self.seen_drops = drops;
        self.primed = true;
        self.spring(dt);
        self.punch *= (-dt * 6.0).exp();
        self.drop *= (-dt * 1.4).exp();
    }

    /// Bantların kendi vuruşları (`ui::sense`): yükselen kenarda davul dalgası, trampet yalaması
    /// ve hi-hat kıvılcımı. Tek bir "vuruş"ta her şeyin aynı görünmesinin önüne geçer.
    fn band_events(&mut self, pulse: &Pulse, now: f64, _dt: f32) {
        let hits = [pulse.kick_hit, pulse.snare_hit, pulse.hat_hit];
        let edges: [f32; 3] = std::array::from_fn(|i| (hits[i] - self.prev_hits[i]).max(0.0));
        self.prev_hits = hits;
        // Davul dalgasını yakalayıcının vuruşu açar (`burst`): spektrum bandı FFT penceresi ve
        // zarf yüzünden ~30 ms geç kalıyordu. Ölçü başı burada yalnız dalgayı büyütür.
        self.downbeat = pulse.downbeat;
        let _ = edges[0];
        // Trampet/alkış: sırayla bir sağa bir sola yalayan ışık.
        if edges[1] > 0.20 {
            let dir = if self.next_slap.is_multiple_of(2) { 1.0 } else { -1.0 };
            self.slaps[self.next_slap % self.slaps.len()] = (now, dir, hits[1]);
            self.next_slap = self.next_slap.wrapping_add(1);
        }
        // Hi-hat: toz kıvılcımlanır, kapağın çevresinde birkaç parıltı yanar.
        if edges[2] > 0.16 {
            self.spark_at = now;
            self.spark = hits[2];
            let h = |x: f64| ((x * 12.9898).sin() * 43_758.547).fract().abs() as f32;
            let n = if hits[2] > 0.6 { 2 } else { 1 };
            for k in 0..n {
                let seed = now * 7.31 + k as f64 * 3.17;
                self.glints[self.next_glint % self.glints.len()] = (now, h(seed) * std::f32::consts::TAU, 1.15 + 0.9 * h(seed + 1.7), hits[2]);
                self.next_glint = self.next_glint.wrapping_add(1);
            }
        }
    }

    /// Vuruş etkisi (0..1): söz parıltısı ve zemin için.
    pub(crate) fn punch(&self) -> f32 {
        self.punch.max(self.drop * 0.6)
    }

    /// Kapağın sese göre öne gelmesi (çarpan): vuruşta yayla öne gelip oturur, aralarda bas
    /// enerjisiyle hafifçe nefes alır (şarkı sürdükçe durmaz).
    pub(crate) fn pump(&self) -> f32 {
        1.0 + self.kick.max(-0.006) + self.breath + 0.010 * self.drop + 0.008 * self.bass
    }

    /// Eski sarsıntı kaldırıldı (oyun hissi veriyordu): her zaman sıfır.
    pub(crate) fn shake(&mut self) -> Vec2 {
        Vec2::ZERO
    }

    /// Vuruş geldi: kapaktan bir halka açılır, patlamaysa ayrıca geniş ışık dalgası.
    pub(crate) fn burst(&mut self, _from: Rect, beat: Beat, now: f64, spectrum: bool) {
        if beat.drop {
            self.drop_at = now;
        }
        // Spektrum varken dalgaları bant vuruşları açar (davul davul gibi, hi-hat hi-hat gibi).
        // Spektrum yoksa (uzak cihazda çalıyor, ilk kareler) yakalayıcının vuruşu dalgayı açar;
        // zayıf vuruşlar ve tiz bant sahneyi doldurmasın.
        let _ = spectrum;
        if beat.band == 0 && beat.strength > 0.25 {
            let s = (beat.strength * (1.0 + 0.6 * self.downbeat)).min(1.0);
            self.rings[self.next_ring] = (now, s.max(if beat.drop { 1.0 } else { 0.0 }));
            self.next_ring = (self.next_ring + 1) % self.rings.len();
        }
    }

    /// Sahne ışığı ve toz zerreleri. `cover`: kapak (ışık onun arkasından), `tint`: kapağın rengi.
    /// `rich`: dolaşan ışık alanları ve toz zerreleri. Her enstrümanın kendi efekti var: davul
    /// dalga, trampet yanlamasına ışık, hi-hat parıltı ve toz kıvılcımı, gövde (bas) zeminden ışık,
    /// vokal kapak halesi, melodi tonun renginde hüzme; şarkının sonunda kapanış ışığı. `pulse`: müzik algısı (`ui::sense`) —
    /// ışığın sıcaklığı parlaklığa ve vokale, dolaşma hızı tempoya, karartma kick'e, tozun telaşı
    /// hi-hat'lere bağlanır; sözsüz köprülerde sahne toparlanır, satır başında ışık vurur.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw(&mut self, p: &egui::Painter, stage: Rect, cover: Rect, tint: Color32, now: f64, dt: f32, rich: bool, pulse: &Pulse) {
        GAIN.with(|g| g.set(if self.gain > 0.0 { self.gain } else { 1.0 }));
        self.hats = pulse.hats;
        self.band_events(pulse, now, dt);
        // Anında yükseliş, sönüş `punch` ile.
        let target = self.punch();
        // Işık vuruşla aynı karede tepe yapar (eski ~60 ms yükseliş tepeyi ~95 ms geciktiriyordu).
        self.glow = target;
        let focus = if cover.is_positive() { cover.center() } else { stage.center() };
        let base = if cover.is_positive() { cover.width() * 0.5 } else { stage.height() * 0.3 };
        // Spektrum yoksa (uzak cihaz, ilk kareler) kick yerine ölçülen bas kullanılır.
        let kick = pulse.kick.max(self.bass * 0.85).min(1.0);
        // Işığın sıcaklığı şarkıya göre: karanlık/bas ağırlıklı parça sıcak, tiz/parlak parça
        // serin; vokal girince sahne bir tık daha ısınır.
        // Sıcaklık parçanın oturmuş karakterinden gelir (kareden kareye değil, bölümden bölüme):
        // karanlık/bas ağırlıklı parça sıcak, tiz/parlak parça serin; vokal girince bir tık ısınır.
        let warm = crate::ui::ds::mix(tint, Color32::from_rgb(255, 236, 210), (0.22 + 0.26 * pulse.warmth + 0.14 * pulse.vocal_now).min(0.60));
        // Kapağın renginden biraz kaymış ikinci ton: tek renk ışık düz görünür, sahnede ışıklar
        // hiçbir zaman tam aynı renkte değildir. İkinci ışığın rengi parçanın tonuna (baskın
        // notanın beşliler çemberindeki yerine) göre kayar: akor değişince sahne de döner,
        // her şarkı kendi renginde olur. Ton belirsizse (perküsyon, gürültü) kayma yok.
        let keyed = crate::ui::ds::spin_hue(tint, pulse.pitch_hue * 0.5 - 0.25, 0.35 + 0.45 * pulse.tonal);
        let cool = crate::ui::ds::mix(keyed, Color32::from_rgb(150, 170, 255), 0.16 + 0.30 * pulse.bright);
        // Sözsüz köprü/intro: sahne toparlanır (ışık ve toz çekilir), nakaratta geri açılır.
        let calm = 1.0 - 0.35 * pulse.instrumental;
        // Sesin kendisi: vuruş aralarında da ışık bas enerjisiyle nefes alır; spektral akı
        // (trampet/efekt girişleri) kısa parlamalar ekler.
        let live = ((self.glow + 0.50 * kick + 0.30 * pulse.kick_hit + 0.22 * self.level + 0.20 * pulse.onset) * calm).min(1.4);
        // Vuruş ızgarası: kapak tahmini vuruşta tepe yapan yumuşak bir eğriyle nefes alır.
        // Yakalayıcı bir vuruşu kaçırsa da sahne şarkının nabzında kalır; vurmalı parçada
        // nefes derin, sakin parçada neredeyse yok.
        self.breath = if pulse.beat_pulse > 0.0 || pulse.grid > 0.0 {
            (0.0035 + 0.0055 * pulse.drive) * (std::f32::consts::TAU * pulse.grid).cos()
        } else {
            0.0
        };
        let t = now as f32;
        // Dolaşan ışıkların kendi saati: tempo hızlandıkça ışıklar da hızlanır (120 BPM = 1×).
        // Tempo + karakter: vurmalı/yoğun parçada ışıklar telaşlı, sakin parçada ağır akar.
        let tempo = if pulse.bpm > 1.0 { (pulse.bpm / 120.0).clamp(0.6, 1.6) } else { 1.0 };
        self.drift += dt * tempo * (0.7 + 0.6 * pulse.drive);
        // Bas (kick) kenarları karartır: ışık ortada toplanır.
        let dark = 0.08 + 0.24 * kick + 0.08 * self.glow;
        if live > 0.02 {
            let half = stage.size() * 0.5;
            let inner = vec2(half.x * 0.55, half.y * 0.6);
            let outer = vec2(half.length(), half.length()) * 1.05;
            ring(p, stage.center(), inner, outer, Color32::TRANSPARENT, Color32::from_black_alpha(((dark * GAIN.with(|g| g.get())).min(1.0) * 255.0) as u8));
        }
        // Trampet/alkış: sahneyi yanlamasına yalayan kısa ışık (kapağı itmez, sahneyi açar).
        for (at, dir, strength) in self.slaps {
            let k = ((now - at) / 0.30) as f32;
            if !(0.0..1.0).contains(&k) {
                continue;
            }
            let e = k * k;
            let x = focus.x + dir * (base * (0.5 + 3.0 * e));
            let a = (1.0 - k) * (1.0 - k) * (0.20 + 0.30 * strength);
            light(p, egui::pos2(x, focus.y + base * 0.1), base * (1.3 + 0.9 * e), alpha(cool, a));
        }
        // Sonun yaklaşması: son saniyelerde sahne toparlanır, ışık sıcak ve yumuşak kalır.
        let outro = pulse.outro;
        let calm = calm * (1.0 - 0.45 * outro);
        // Melodi: notanın belirgin olduğu yerde (akor, synth, piyano) yukarıdan kapağa inen iki
        // yumuşak hüzme; rengi parçanın tonundan (akor değişince döner). Perküsyonda söner.
        let melody = (pulse.tonal * (0.35 + 0.65 * self.level) * calm).min(1.0);
        if melody > 0.05 {
            let tone = crate::ui::ds::spin_hue(crate::ui::ds::mix(tint, Color32::WHITE, 0.15), pulse.pitch_hue - 0.5, 0.85);
            for (i, side) in [-1.0f32, 1.0].into_iter().enumerate() {
                let sway = (self.drift * (0.11 + 0.03 * i as f32) + i as f32 * 2.1).sin() * 0.07;
                let top = egui::pos2(stage.center().x + side * stage.width() * (0.30 + sway), stage.top());
                beam(p, top, focus, base * 0.22, base * 1.5, alpha(tone, 0.085 * melody));
            }
        }
        // Gövde (bas gitar, 808'in uzaması): sahnenin dibinden yükselen derin, geniş ışık.
        self.body_avg += (pulse.body - self.body_avg) * (1.0 - (-dt / 2.5).exp());
        let body = ((pulse.body - self.body_avg * 0.92).max(0.0) * 4.0 + 0.25 * pulse.body).min(1.0) * calm;
        if body > 0.03 {
            let deep = crate::ui::ds::spin_hue(crate::ui::ds::mix(tint, Color32::BLACK, 0.15), -0.06, 0.6);
            let c = egui::pos2(stage.center().x, stage.bottom() + stage.height() * 0.05);
            ring(p, c, Vec2::ZERO, vec2(stage.width() * 0.55, stage.height() * (0.30 + 0.12 * body)), alpha(deep, 0.10 + 0.20 * body), Color32::TRANSPARENT);
        }
        // Vokal: kapağın çevresinde ince, yumuşak bir hale (vokal bandı ve söz satırıyla).
        let voice = (pulse.vocal * (0.4 + 0.6 * pulse.vocal_now)).min(1.0) * calm;
        if voice > 0.05 && cover.is_positive() {
            let rose = crate::ui::ds::mix(warm, Color32::from_rgb(255, 190, 200), 0.35);
            let rv = |r: f32| vec2(r, r);
            let r0 = base * 1.04;
            let w = base * (0.10 + 0.10 * voice + 0.06 * pulse.word_pulse);
            ring(p, focus, rv(r0), rv(r0 + w), alpha(rose, 0.16 * voice), Color32::TRANSPARENT);
        }
        // Hi-hat parıltıları: kapağın çevresinde dört kollu küçük yıldızlar, çok kısa.
        for (at, ang, dist, strength) in self.glints {
            let k = ((now - at) / 0.38) as f32;
            if strength <= 0.0 || !(0.0..1.0).contains(&k) {
                continue;
            }
            let c = focus + vec2(ang.cos(), ang.sin() * 0.8) * base * dist;
            if !stage.contains(c) {
                continue;
            }
            let a = (1.0 - k) * (1.0 - k) * (0.35 + 0.5 * strength) * calm;
            let len = base * (0.06 + 0.07 * strength) * (0.6 + 0.4 * (1.0 - k));
            let col = crate::ui::ds::mix(warm, Color32::WHITE, 0.6);
            glint(p, c, len, alpha(col, a));
        }
        // Dolaşan ışık alanları: düşük frekanslı, birbirinden bağımsız salınımlar (hiçbir şey
        // dönmüyor, tekrar ediyor gibi görünmesin diye oranlar ölçüşmez).
        if rich && live > 0.03 {
            let d = self.drift;
            for (i, col) in [tint, warm, cool].into_iter().enumerate() {
                let fi = i as f32;
                let ang = fi * 2.094 + 0.9 * (d * (0.061 + 0.017 * fi) + fi * 1.3).sin() + 0.4 * (d * 0.023 + fi).cos();
                let dist = base * (1.15 + 0.45 * (d * (0.043 + 0.011 * fi) + fi * 2.7).sin());
                let at = focus + vec2(ang.cos(), ang.sin() * 0.72) * dist;
                let r = base * (1.5 + 0.35 * (d * 0.09 + fi).sin() + 0.55 * live);
                light(p, at, r, alpha(col, (0.04 + 0.10 * live + 0.05 * pulse.onset) * calm * if i == 2 { 0.7 } else { 1.0 }));
            }
        }
        // Kapağın arkasında kabaran ışık.
        if live > 0.01 {
            light(p, focus, base * (1.3 + 0.45 * live), alpha(warm, 0.24 * live));
            light(p, focus, base * (2.1 + 0.8 * live), alpha(tint, 0.12 * live));
        }
        // Vokal: söz satırı başlarken sahneye sıcak bir vuruş, satır sürerken hafif sıcak dolgu,
        // söylenen her kelimede küçük bir dokunuş (kelime zamanlı sözlerde sahne şarkıyla konuşur).
        let sing = 0.12 * pulse.line_pulse + 0.07 * pulse.vocal_now + 0.05 * pulse.word_pulse;
        if sing > 0.01 {
            light(p, focus, base * 1.6, alpha(warm, sing * calm));
        }
        // Vuruş dalgaları: kapaktan havayı iten yumuşak ışık halkası (çizgi değil, sis gibi);
        // genişledikçe incelir ve söner.
        for (at, strength) in self.rings {
            let k = ((now - at) / (0.85 + 0.5 * strength as f64)) as f32;
            if !(0.0..1.0).contains(&k) {
                continue;
            }
            let e = 1.0 - (1.0 - k).powi(3);
            let r = base * (0.85 + (0.8 + 1.0 * strength) * e);
            let w = base * (0.30 - 0.16 * e);
            let a = (1.0 - k).powi(2) * (0.17 + 0.28 * strength);
            let c = alpha(warm, a);
            let rv = |r: f32| vec2(r, r * 0.92);
            ring(p, focus, rv((r - w).max(0.0)), rv(r), Color32::TRANSPARENT, c);
            ring(p, focus, rv(r), rv(r + w), c, Color32::TRANSPARENT);
        }
        // Kapanış: son saniyelerde kapağın arkasında sıcak bir ışık kalır ve büyür; son bir
        // saniyede bir kez yumuşak bir dalga sahneye açılır (şarkı "bitti" der).
        if outro > 0.01 {
            light(p, focus, base * (1.6 + 1.8 * outro), alpha(warm, 0.10 * outro));
            if outro > 0.92 && (self.closing_at <= 0.0 || now - self.closing_at > 6.0) {
                self.closing_at = now;
            }
        }
        let k = ((now - self.closing_at) / 2.2) as f32;
        if self.closing_at > 0.0 && (0.0..1.0).contains(&k) {
            let e = 1.0 - (1.0 - k).powi(3);
            let rv = |r: f32| vec2(r, r * 0.92);
            let r = base * (1.0 + 3.2 * e);
            let w = base * (0.6 - 0.3 * e);
            let c = alpha(warm, 0.16 * (1.0 - k));
            ring(p, focus, rv((r - w).max(0.0)), rv(r), Color32::TRANSPARENT, c);
            ring(p, focus, rv(r), rv(r + w), c, Color32::TRANSPARENT);
        }
        // Patlama: kapaktan sahneye açılan geniş ışık (1,6 sn).
        let k = ((now - self.drop_at) / 1.6) as f32;
        if (0.0..1.0).contains(&k) {
            let e = 1.0 - (1.0 - k).powi(3);
            light(p, focus, base * (1.5 + 4.0 * e), alpha(warm, 0.20 * (1.0 - k)));
        }
        // Toz zerreleri: ışıkta sıcak hava gibi yükselir, yanlara hafifçe salınır; vuruşta parlar.
        if !rich {
            return;
        }
        let h = |x: f32| ((x * 12.9898).sin() * 43_758.547).fract().abs();
        let span = base * 3.4;
        for i in 0..40 {
            let fi = i as f32;
            let speed = 0.5 + h(fi * 2.1);
            let climb = (self.rise * speed + h(fi * 3.7) * span) % span;
            let sway = (t * (0.3 + 0.4 * h(fi * 1.9)) + fi).sin() * base * 0.08;
            let at = focus + vec2((h(fi * 1.3) - 0.5) * base * 3.6 + sway, span * 0.5 - climb);
            if !stage.contains(at) {
                continue;
            }
            // Alt ve üst uçta belirip söner; ışığın merkezine yakın olanlar daha parlak.
            let life = (climb / span * std::f32::consts::PI).sin();
            let near = 1.0 - ((at - focus).length() / (base * 2.4)).min(1.0) * 0.7;
            // Hi-hat vuruşunda zerrelerin bir kısmı kısa süre kıvılcım gibi parlar.
            let spark = self.spark * (1.0 - ((now - self.spark_at) / 0.26).clamp(0.0, 1.0) as f32) * if h(fi * 9.1) > 0.4 { 1.0 } else { 0.0 };
            let a = (0.06 + 0.45 * self.glow + 0.16 * self.bass + 0.22 * self.hats + 0.95 * spark) * calm * life * near * (0.6 + 0.4 * h(fi * 5.3));
            if a < 0.02 {
                continue;
            }
            p.circle_filled(at, 0.6 + 1.2 * h(fi * 7.7) + 1.8 * spark, alpha(warm, a));
        }
    }

    pub(crate) fn busy(&self) -> bool {
        self.glow > 0.01 || self.kick.abs() > 0.0005 || self.kick_v.abs() > 0.002 || self.punch > 0.01 || self.drop > 0.01 || self.bass > 0.01 || self.level > 0.01
    }
}

fn alpha(c: Color32, a: f32) -> Color32 {
    let a = a * GAIN.with(|g| g.get());
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

/// Elips halka: içte `ci`, dışta `co` renginde (ara renkler yumuşak geçer). Karartma ve vuruş
/// dalgası için.
fn ring(p: &egui::Painter, c: Pos2, inner: Vec2, outer: Vec2, ci: Color32, co: Color32) {
    const N: u32 = 72;
    let mut m = Mesh::default();
    for i in 0..N {
        let a = i as f32 / N as f32 * std::f32::consts::TAU;
        let d = vec2(a.cos(), a.sin());
        m.colored_vertex(c + d * inner, ci);
        m.colored_vertex(c + d * outer, co);
    }
    for i in 0..N {
        let j = (i + 1) % N;
        let (a0, b0, a1, b1) = (2 * i, 2 * i + 1, 2 * j, 2 * j + 1);
        m.add_triangle(a0, b0, a1);
        m.add_triangle(a1, b0, b1);
    }
    p.add(m);
}

/// Yukarıdan inen yumuşak hüzme: tepede `w0`, `to`'ya doğru genişleyip (`w1`) sönen ağ.
fn beam(p: &egui::Painter, from: Pos2, to: Pos2, w0: f32, w1: f32, color: Color32) {
    let d = (to - from).normalized();
    let n = vec2(-d.y, d.x);
    let len = (to - from).length();
    let mut m = Mesh::default();
    // Orta çizgi parlak, kenarlar saydam: üç şerit.
    let steps = [(0.0f32, 1.0f32), (0.55, 0.65), (1.0, 0.0)];
    for (f, a) in steps {
        let at = from + d * len * f;
        let w = w0 + (w1 - w0) * f;
        let c = color.gamma_multiply(a);
        m.colored_vertex(at - n * w, Color32::TRANSPARENT);
        m.colored_vertex(at, c);
        m.colored_vertex(at + n * w, Color32::TRANSPARENT);
    }
    for row in 0..2u32 {
        let b = row * 3;
        for col in 0..2u32 {
            let (a0, a1, b0, b1) = (b + col, b + col + 1, b + 3 + col, b + 3 + col + 1);
            m.add_triangle(a0, a1, b0);
            m.add_triangle(a1, b1, b0);
        }
    }
    p.add(m);
}

/// Dört kollu küçük yıldız ışığı (hi-hat parıltısı): ince kollar ortada parlak, uçlarda söner.
fn glint(p: &egui::Painter, c: Pos2, len: f32, color: Color32) {
    let mut m = Mesh::default();
    let w = (len * 0.09).max(0.7);
    for (dx, dy) in [(1.0f32, 0.0f32), (0.0, 1.0)] {
        let d = vec2(dx, dy);
        let n = vec2(-dy, dx);
        let b = m.vertices.len() as u32;
        m.colored_vertex(c - d * len, Color32::TRANSPARENT);
        m.colored_vertex(c + n * w, color);
        m.colored_vertex(c + d * len, Color32::TRANSPARENT);
        m.colored_vertex(c - n * w, color);
        m.add_triangle(b, b + 1, b + 3);
        m.add_triangle(b + 1, b + 2, b + 3);
    }
    p.add(m);
    light(p, c, len * 0.55, color.gamma_multiply(0.6));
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

    /// 30 kare/sn'de yavaş kareler (60 ms) ve sık güçlü vuruşlar: kapak yayı patlamamalı,
    /// kapak hep kendi boyutunun birkaç yüzdesi içinde kalmalı.
    #[test]
    fn cover_spring_stays_bounded_on_slow_frames() {
        let mut h = Hype::default();
        let mut n = 0u32;
        for i in 0..400 {
            if i % 4 == 0 {
                n += 1;
            }
            let _ = h.update((n, 1.0), u32::from(i % 40 == 0), 0, 0.06);
            assert!(h.pump() < 1.12 && h.pump() > 0.95, "kare {i}: pompa {}", h.pump());
        }
    }

    #[test]
    fn new_counter_values_are_beats_old_ones_are_not() {
        let mut h = Hype::default();
        let dt = 1.0 / 60.0;
        // Açılışta sayaç zaten 40: geçmiş vuruşlar patlamaz.
        assert_eq!(h.update((40, 0.9), 2, 0, dt), None);
        assert_eq!(h.update((40, 0.9), 2, 0, dt), None);
        let b = h.update((41, 0.8), 2, 0, dt).expect("yeni vuruş");
        assert!(!b.drop && (b.strength - 0.8).abs() < 1e-6);
        assert!(h.pump() > 1.003, "güçlü vuruşta kapak hafifçe öne gelir");
        let b = h.update((42, 1.0), 3, 0, dt).expect("patlama");
        assert!(b.drop);
        // Söner.
        for _ in 0..240 {
            h.update((42, 1.0), 3, 0, dt);
        }
        assert!(h.punch() < 0.05 && h.pump() < 1.001);
    }

    /// Kapağı davul oynatır: aynı güçteki hi-hat/trampet vuruşu kapağı neredeyse hiç itmez.
    #[test]
    fn only_the_drum_moves_the_cover() {
        let push = |band: u8| {
            let mut h = Hype::default();
            let dt = 1.0 / 60.0;
            h.update((0, 0.0), 0, band, dt);
            h.update((1, 1.0), 0, band, dt);
            let mut peak = 0.0f32;
            for _ in 0..30 {
                h.update((1, 1.0), 0, band, dt);
                peak = peak.max(h.pump() - 1.0);
            }
            peak
        };
        let (drum, hat) = (push(0), push(1));
        assert!(drum > 0.01, "davul kapağı belirgin iter: {drum}");
        assert!(hat < drum * 0.35, "tiz vuruş kapağı neredeyse itmez: {hat} / {drum}");
    }

    #[test]
    fn soft_beats_do_not_pump_the_cover() {
        let mut h = Hype::default();
        h.update((0, 0.0), 0, 0, 0.016);
        h.update((1, 0.2), 0, 0, 0.016);
        assert!(h.pump() < 1.001);
        assert!(h.punch() > 0.15, "hafif vuruş nabzı yine de yakar");
    }
}
