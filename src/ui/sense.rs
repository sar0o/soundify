//! Müzik algısı: coşku modu ve sanatçı sahneleri için sesten türetilmiş sinyaller.
//!
//! Coşkunun eski girdisi yalnız `level/bass/vuruş` idi; her şarkıda aynı görünüyordu. Burada
//! ekolayzer için yazılmış 30 bantlık spektrum (`audio::Meter::spectrum`, ~86 Hz) her karede
//! okunup şunlara ayrıştırılır:
//!
//! - **Bant zarfları:** sub/kick (25–120 Hz), gövde (120–500 Hz), vokal/presence (0,8–4 kHz),
//!   hi-hat/air (6–20 kHz). Yükselirken hızlı, inerken yumuşak izlenir.
//! - **Parlaklık** (spektral merkez): karanlık/bas ağırlıklı şarkı 0'a, tiz/parlak şarkı 1'e.
//! - **Akı** (spektral onset): bantların toplam pozitif sıçraması; trampet/efekt girişlerini
//!   vuruş yakalayıcıdan daha erken sezer.
//! - **Tempo ve vuruş fazı:** vuruş aralıklarının medyanından BPM; efektler vuruşa kilitlenir.
//! - **Söz akışı** (`lyric_flow`): zamanlı sözlerden o anda vokal var mı, satır yeni mi başladı,
//!   enstrümantal boşlukta mıyız.
//!
//! Spektrum yalnız coşku modu (ya da ekolayzer) açıkken hesaplanır; `Meter::spectrum` çağrısı
//! ses iş parçacığını ~yarım saniyeliğine yetkilendirir, kimse bakmayınca FFT durur.

use crate::audio::{SPECTRUM, spectrum_freq};

/// Bir karelik algı özeti (coşku ve sahnelere kopyayla geçer).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Pulse {
    /// Sub + kick bandı zarfı (0..1).
    pub kick: f32,
    /// Gövde (bas üstü, 120–500 Hz).
    pub body: f32,
    /// Vokal/presence bandı.
    pub vocal: f32,
    /// Hi-hat/air bandı.
    pub hats: f32,
    /// Spektral merkez: 0 karanlık, 1 parlak.
    pub bright: f32,
    /// Spektral akı (onset): kısa, keskin yükselişlerde 1'e yaklaşır.
    pub onset: f32,
    /// Tahmini tempo (BPM); henüz oturmadıysa 0.
    pub bpm: f32,
    /// Sözlerden: şu an vokal satırı içinde miyiz (0..1, yumuşak).
    pub vocal_now: f32,
    /// Satır başlangıcı etkisi (satır başında 1, ~0,8 sn'de söner).
    pub line_pulse: f32,
    /// Enstrümantal boşluk (uzun süredir satır yok): 0..1.
    pub instrumental: f32,
    /// Vuruş ızgarasındaki konum: 0 = tahmini vuruş anı, 1 = bir sonraki vuruşun hemen öncesi.
    /// Tempo oturmadıysa 0.
    pub grid: f32,
    /// Izgaraya kilitli nabız: tahmini vuruşta 1, vuruş arasında 0'a iner. Yakalayıcının
    /// gecikmesinden ve atladığı vuruşlardan etkilenmez (şarkıyla birlikte gider).
    pub beat_pulse: f32,
    /// Ölçünün ilk vuruşu (4'te bir): 1'den söner. Tempo oturmadıysa 0.
    pub downbeat: f32,
    /// Banda göre ayrı vuruşlar (hepsi 1'den söner): davul/808, trampet/alkış, hi-hat/tiz.
    pub kick_hit: f32,
    pub snare_hit: f32,
    pub hat_hit: f32,
    /// Baskın notanın ne kadar belirgin olduğu (0..1): perküsyon/gürültüde 0'a iner.
    pub tonal: f32,
    /// Notanın beşliler çemberindeki yeri 0..1 (komşu tonlar komşu değerler): ışığın rengi
    /// şarkının tonuna göre kayar, akor değişince yumuşakça döner.
    pub pitch_hue: f32,
    /// Parçanın o anki karakteri (türü metadata'dan gelmiyor; sesten çıkarılır):
    /// `drive` vurmalı/yoğun–sakin, `warmth` karanlık/sıcak–parlak/serin.
    pub drive: f32,
    pub warmth: f32,
    /// Söylenen kelime değişti: kelime zamanlı sözlerde her kelimede kısa vuruş.
    pub word_pulse: f32,
    /// Şarkının sonu: son ~12 saniyede 0'dan 1'e çıkar (oynatıcı doldurur, algı değil).
    pub outro: f32,
}

/// Spektrum ve vuruş zamanlarından sinyal türeten durum. Her kare `feed` + `beat` (vuruş
/// geldiyse) çağrılır; `pulse()` o karenin özetini verir.
pub(crate) struct Sense {
    bands: [f32; 4],
    prev_amp: [f32; SPECTRUM],
    bright: f32,
    onset: f32,
    /// Son vuruş anları (sn): tempo medyanı için küçük halka.
    beats: [f64; 10],
    nbeats: usize,
    bpm: f32,
    last_beat: f64,
    /// Söz akışı zarfları.
    vocal_now: f32,
    line_pulse: f32,
    last_line: Option<usize>,
    instrumental: f32,
    /// Vuruş ızgarası (faz kilidi): bir vuruşun süresi ve bir sonraki vuruşun tahmini anı.
    period: f64,
    next_beat: f64,
    bar_beat: u8,
    beat_pulse: f32,
    downbeat: f32,
    /// Bant onset'leri: her bandın akısı, ortalaması, sapması ve son vuruştan geçen süre.
    band_flux: [f32; 3],
    band_avg: [f32; 3],
    band_var: [f32; 3],
    band_since: [f32; 3],
    hits: [f32; 3],
    prev_band: [f32; 3],
    /// Kroma (yumuşatılmış), baskın nota ve ton rengi.
    chroma: [f32; 12],
    pitch: u8,
    tonal: f32,
    pitch_hue: f32,
    /// Karakter: uzun pencerede oturan vurmalılık ve sıcaklık.
    drive: f32,
    warmth: f32,
    /// Kelime vuruşu.
    last_word: Option<(usize, usize)>,
    word_pulse: f32,
}

impl Default for Sense {
    fn default() -> Self {
        Self {
            bands: [0.0; 4],
            prev_amp: [0.0; SPECTRUM],
            bright: 0.5,
            onset: 0.0,
            beats: [f64::NEG_INFINITY; 10],
            nbeats: 0,
            bpm: 0.0,
            last_beat: f64::NEG_INFINITY,
            vocal_now: 0.0,
            line_pulse: 0.0,
            last_line: None,
            instrumental: 0.0,
            period: 0.0,
            next_beat: f64::NEG_INFINITY,
            bar_beat: 0,
            beat_pulse: 0.0,
            downbeat: 0.0,
            band_flux: [0.0; 3],
            band_avg: [0.0; 3],
            band_var: [0.0; 3],
            band_since: [9.0; 3],
            hits: [0.0; 3],
            prev_band: [0.0; 3],
            chroma: [0.0; 12],
            pitch: 0,
            tonal: 0.0,
            pitch_hue: 0.0,
            drive: 0.0,
            warmth: 0.5,
            last_word: None,
            word_pulse: 0.0,
        }
    }
}

/// dBFS → 0..1 genlik (−60 dB tabanı; algı için yeterli aralık).
fn amp(db: f32) -> f32 {
    ((db + 60.0) / 54.0).clamp(0.0, 1.0)
}

/// Bant sınırları (Hz): kick, gövde, vokal, hats.
const EDGES: [(f32, f32); 4] = [(25.0, 120.0), (120.0, 500.0), (800.0, 4000.0), (6000.0, 20000.0)];

impl Sense {
    /// Her kare: spektrum (dBFS) ve kare süresi. Sayaçlar `Meter::spectrum`'dan.
    pub(crate) fn feed(&mut self, db: &[f32; SPECTRUM], dt: f32) {
        let mut sums = [0.0f32; 4];
        let mut counts = [0u8; 4];
        let (mut wsum, mut asum, mut flux) = (0.0f32, 0.0f32, 0.0f32);
        for i in 0..SPECTRUM {
            let f = spectrum_freq(i);
            let a = amp(db[i]);
            for (b, (lo, hi)) in EDGES.iter().enumerate() {
                if f >= *lo && f < *hi {
                    sums[b] += a;
                    counts[b] += 1;
                }
            }
            // Parlaklık: genlik ağırlıklı log-frekans ortalaması.
            let w = (f / 25.0).log2() / (20_000.0f32 / 25.0).log2();
            wsum += w * a;
            asum += a;
            // Akı: yalnız yükselen bantlar.
            flux += (a - self.prev_amp[i]).max(0.0);
            self.prev_amp[i] = a;
        }
        let follow = |cur: &mut f32, target: f32, up: f32, down: f32| {
            let k = if target > *cur { up } else { down };
            *cur += (target - *cur) * (1.0 - (-dt / k).exp());
        };
        for b in 0..4 {
            let t = if counts[b] > 0 { sums[b] / counts[b] as f32 } else { 0.0 };
            follow(&mut self.bands[b], t, 0.04, 0.20);
        }
        if asum > 0.02 {
            follow(&mut self.bright, (wsum / asum).clamp(0.0, 1.0), 0.4, 0.4);
        }
        // Akı: 30 bant toplamı tipik şarkıda ~0..2; 0,9'la doyur, hızlı in.
        follow(&mut self.onset, (flux / 0.9).min(1.0), 0.02, 0.10);
        self.band_onsets(dt);
        // Karakter (tür metadata'sı yok; sesten çıkarılır): vurmalılık ve sıcaklık uzun
        // pencerede oturur, bölümden bölüme değişir ama kareden kareye zıplamaz.
        let dense = (self.hits[0] + self.hits[1] + 0.6 * self.hits[2]).min(1.0);
        let fast = if self.bpm > 1.0 { ((self.bpm - 85.0) / 70.0).clamp(0.0, 1.0) } else { 0.35 };
        follow(&mut self.drive, (0.45 * dense + 0.30 * fast + 0.25 * self.bands[0]).min(1.0), 3.5, 5.0);
        follow(&mut self.warmth, 1.0 - self.bright, 3.0, 3.0);
    }

    /// Bantların kendi onset'leri: davul, trampet/alkış ve hi-hat ayrı ayrı yakalanır — tek bir
    /// "vuruş"ta her şey aynı görünmesin. Her bandın akısı kendi ortalamasını ve sapmasını
    /// belirgin aşınca vuruş sayılır (bant başına kısa bir bekleme ile).
    fn band_onsets(&mut self, dt: f32) {
        // Davul 0, trampet/gövde+presence 1, hi-hat 2 (EDGES sırası: kick, body, vocal, hats).
        let cur = [self.bands[0], (self.bands[1] + self.bands[2]) * 0.5, self.bands[3]];
        // Bekleme süreleri: davul seyrek, hi-hat sık vurabilir.
        const GAP: [f32; 3] = [0.14, 0.11, 0.055];
        for b in 0..3 {
            let rise = (cur[b] - self.prev_band[b]).max(0.0) / dt.max(1e-3) * 0.02;
            self.prev_band[b] = cur[b];
            self.band_flux[b] = rise;
            self.band_since[b] += dt;
            let sd = self.band_var[b].max(0.0).sqrt();
            let hit = rise > self.band_avg[b] * 1.6 + 1.5 * sd + 0.004 && self.band_since[b] >= GAP[b];
            if hit {
                self.band_since[b] = 0.0;
                // Güç: eşiği ne kadar aştığı (çok hafif dokunuşlar sahneyi doldurmasın).
                self.hits[b] = ((rise - self.band_avg[b]) / (3.0 * sd + 0.02)).clamp(0.3, 1.0);
            } else {
                // Davul geniş, hi-hat kısa söner.
                self.hits[b] *= (-dt / [0.16, 0.13, 0.07][b]).exp();
            }
            let d = rise - self.band_avg[b];
            let a = 1.0 - (-dt / 0.45).exp();
            self.band_avg[b] += a * d;
            self.band_var[b] += a * (d * d - self.band_var[b]);
        }
    }

    /// Kroma (`audio::Meter::chroma`): baskın nota, ne kadar tonal olduğu ve beşliler
    /// çemberindeki rengi. Akor değişimi ışığın rengini yumuşakça döndürür.
    pub(crate) fn feed_chroma(&mut self, ch: &[f32; 12], dt: f32) {
        let a = 1.0 - (-dt / 0.35).exp();
        for (cur, want) in self.chroma.iter_mut().zip(ch) {
            *cur += a * (want - *cur);
        }
        let (mut best, mut max, mut sum) = (0usize, 0.0f32, 0.0f32);
        for (i, v) in self.chroma.iter().enumerate() {
            sum += *v;
            if *v > max {
                max = *v;
                best = i;
            }
        }
        // Tonallik: baskın nota ortalamanın ne kadar üstünde (düz/gürültülü spektrumda 0).
        let mean = sum / 12.0;
        let tonal = if max > 1e-4 { ((max - mean) / max).clamp(0.0, 1.0) } else { 0.0 };
        self.tonal += (1.0 - (-dt / 0.4).exp()) * (tonal - self.tonal);
        if tonal > 0.35 {
            self.pitch = best as u8;
        }
        // Beşliler çemberi: Do→Sol→Re… komşu tonlar komşu renk olsun.
        let target = (self.pitch as f32 * 7.0 % 12.0) / 12.0;
        // Renk çemberinde en kısa yoldan dön (0,9 → 0,05 geriye değil ileri).
        let mut d = target - self.pitch_hue;
        if d > 0.5 {
            d -= 1.0;
        } else if d < -0.5 {
            d += 1.0;
        }
        self.pitch_hue = (self.pitch_hue + d * (1.0 - (-dt / 1.2).exp())).rem_euclid(1.0);
    }

    /// Kelime zamanlı sözlerde o an söylenen kelime: değiştiyse kısa bir vuruş.
    pub(crate) fn word(&mut self, at: Option<(usize, usize)>, dt: f32) {
        if at.is_some() && at != self.last_word {
            self.last_word = at;
            self.word_pulse = 1.0;
        }
        if at.is_none() {
            self.last_word = None;
        }
        self.word_pulse *= (-dt / 0.16).exp();
    }

    /// Vuruş ızgarasını ilerlet (her kare). Yakalayıcı bir vuruşu kaçırsa ya da geç bildirse de
    /// ızgara kendi temposuyla yürür: efektler şarkının nabzına kilitli kalır, seğirmez.
    pub(crate) fn tick(&mut self, now: f64, dt: f32) {
        self.beat_pulse *= (-dt / 0.22).exp();
        self.downbeat *= (-dt / 0.5).exp();
        if self.period <= 0.0 || !self.next_beat.is_finite() {
            return;
        }
        // Çok geride kaldıysak (duraklama, atlama) ızgarayı şimdiye taşı.
        if now - self.next_beat > 4.0 * self.period {
            self.next_beat = now + self.period;
            return;
        }
        while now >= self.next_beat {
            self.next_beat += self.period;
            self.bar_beat = (self.bar_beat + 1) % 4;
            self.beat_pulse = 1.0;
            if self.bar_beat == 0 {
                self.downbeat = 1.0;
            }
        }
    }

    /// Ses iş parçacığının yakaladığı yeni vuruş: tempo tahmini ve ızgaranın faz düzeltmesi.
    pub(crate) fn beat(&mut self, now: f64) {
        let prev = self.last_beat;
        self.last_beat = now;
        let gap = now - prev;
        // Mantıklı vuruş arası: 0,24–2 sn (30–250 BPM; yarım/çift vuruşlar medyanda elenir).
        if (0.24..2.0).contains(&gap) {
            self.beats[self.nbeats % self.beats.len()] = gap;
            self.nbeats += 1;
            if self.nbeats >= 4 {
                let n = self.beats.len().min(self.nbeats);
                let mut g: Vec<f64> = self.beats[..n].to_vec();
                g.sort_by(|a, b| a.total_cmp(b));
                let med = g[n / 2];
                self.bpm = (60.0 / med) as f32;
                self.period = med;
            }
        }
        // Faz kilidi: ızgarayı yakalanan vuruşa doğru azar azar çek (bir vuruşla zıplatma;
        // yakalayıcı geç ya da erken olabilir, ortalaması doğrudur).
        if self.period > 0.0 {
            if !self.next_beat.is_finite() || (now - self.next_beat).abs() > 8.0 * self.period {
                self.next_beat = now + self.period;
                self.bar_beat = 0;
                return;
            }
            // Bu vuruşun ızgaradaki en yakın karşılığına olan hata (−yarım … +yarım vuruş).
            let mut err = (now - self.next_beat) % self.period;
            if err > self.period * 0.5 {
                err -= self.period;
            } else if err < -self.period * 0.5 {
                err += self.period;
            }
            self.next_beat += err * 0.18;
        }
    }

    /// Parça değişti: tempo ve söz durumu sıfırlanır (bantlar kendiliğinden oturur).
    pub(crate) fn reset(&mut self) {
        self.nbeats = 0;
        self.bpm = 0.0;
        self.period = 0.0;
        self.next_beat = f64::NEG_INFINITY;
        self.bar_beat = 0;
        self.beat_pulse = 0.0;
        self.downbeat = 0.0;
        self.last_word = None;
        self.word_pulse = 0.0;
        self.last_beat = f64::NEG_INFINITY;
        self.last_line = None;
        self.vocal_now = 0.0;
        self.line_pulse = 0.0;
        self.instrumental = 0.0;
    }

    /// Zamanlı sözlerden akış: `line` o anki satır (varsa) ve satırın başından geçen süre (ms),
    /// `gap_ms` bir sonraki satıra kalan boşluk. Her kare çağrılır.
    pub(crate) fn lyric_flow(&mut self, line: Option<(usize, u64)>, gap_ms: Option<u64>, dt: f32) {
        let follow = |cur: &mut f32, target: f32, k: f32| {
            *cur += (target - *cur) * (1.0 - (-dt / k).exp());
        };
        match line {
            Some((i, since)) => {
                if self.last_line != Some(i) {
                    self.last_line = Some(i);
                    self.line_pulse = 1.0;
                }
                // Satırın ilk ~4 sn'si vokal sayılır (uzun enstrümantal satır arası sönsün).
                follow(&mut self.vocal_now, if since < 4_000 { 1.0 } else { 0.3 }, 0.25);
                follow(&mut self.instrumental, 0.0, 0.4);
            }
            None => {
                follow(&mut self.vocal_now, 0.0, 0.5);
                // Satırlar arasında 6 sn'den uzun boşluk: enstrümantal köprü/intro.
                let long_gap = gap_ms.is_none_or(|g| g > 6_000);
                follow(&mut self.instrumental, if long_gap { 1.0 } else { 0.0 }, 1.2);
            }
        }
        self.line_pulse *= (-dt * 2.4).exp();
    }

    /// Bu karenin özeti.
    pub(crate) fn pulse(&self, now: f64) -> Pulse {
        Pulse {
            kick: self.bands[0],
            body: self.bands[1],
            vocal: self.bands[2],
            hats: self.bands[3],
            bright: self.bright,
            onset: self.onset,
            bpm: self.bpm,
            vocal_now: self.vocal_now,
            line_pulse: self.line_pulse,
            instrumental: self.instrumental,
            // Izgaradaki konum: tahmini vuruş anında 0, bir sonrakinin hemen öncesinde 1'e yakın.
            // Tur sayısından bağımsız (ızgara ileride ya da geride olsa da doğru).
            grid: if self.period > 0.0 && self.next_beat.is_finite() { (((now - self.next_beat) / self.period) as f32).rem_euclid(1.0) } else { 0.0 },
            beat_pulse: self.beat_pulse,
            downbeat: self.downbeat,
            kick_hit: self.hits[0],
            snare_hit: self.hits[1],
            hat_hit: self.hits[2],
            tonal: self.tonal,
            pitch_hue: self.pitch_hue,
            drive: self.drive,
            warmth: self.warmth,
            word_pulse: self.word_pulse,
            outro: 0.0,
        }
    }
}

/// Ses ölçümünün bir karelik görüntüsü (sayaçlar dâhil).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Heard {
    pub level: f32,
    pub bass: f32,
    pub beats: u32,
    pub strength: f32,
    pub drops: u32,
    pub beat_band: u8,
    pub db: [f32; SPECTRUM],
    pub chroma: [f32; 12],
}

impl Default for Heard {
    fn default() -> Self {
        Self { level: 0.0, bass: 0.0, beats: 0, strength: 0.0, drops: 0, beat_band: 0, db: [-120.0; SPECTRUM], chroma: [0.0; 12] }
    }
}

/// Ses kartının kuyruğu kadar geciktirilmiş ölçüm hattı.
///
/// Musluk mikserin çıkışında durur: oradan okunan ses aygıtın tamponu boşalana dek
/// duyulmaz (`audio::Meter::lead`). Efektleri aynı kadar geciktirmezsek sesin önünde
/// giderler — ve tampon derinliği cihazdan cihaza değiştiği için gecikme de değişir, yani
/// "bazen tutuyor, bazen tutmuyor" olur. Burada her karenin ölçümü "duyulacağı an" ile
/// kuyruğa konur, o an gelince çıkarılır.
///
/// Vuruş ve patlama sayaç olduğu için ara kareler kaybolsa da vuruş kaybolmaz: sırası gelen
/// en yeni görüntünün sayacı, o ana dek olan bütün vuruşları zaten içerir.
#[derive(Default)]
pub(crate) struct Delay {
    q: std::collections::VecDeque<(f64, Heard)>,
    last: Heard,
}

/// Çizimden ekrana geçen süre (sn, 60 Hz'de ~1,5 kare).
const DISPLAY_LAG: f32 = 0.025;

/// Kuyrukta en çok bu kadar kare tutulur (0,5 sn gecikme × 240 Hz'den bol).
const DELAY_MAX: usize = 160;

impl Delay {
    /// `lead`: ölçülen sesin duyulmasına kalan süre (sn).
    pub(crate) fn push(&mut self, now: f64, lead: f32, m: Heard) {
        if self.q.len() >= DELAY_MAX {
            self.q.pop_front();
        }
        // Çizilen kare ekrana ~1,5 kare sonra çıkar (çift tampon + pencere birleştirici):
        // o kadar erken çıkarılır, yoksa efektler bu kadar geç kalıyordu.
        self.q.push_back((now + (lead - DISPLAY_LAG).clamp(0.0, 0.8) as f64, m));
    }

    /// Sırası gelen en yeni görüntü. Hiçbiri gelmediyse en son verilen (ilk `lead` saniyede
    /// sessizlik yerine dondurulmuş son kare: açılışta efektler sıfırdan değil kaldığı yerden).
    pub(crate) fn take(&mut self, now: f64) -> Heard {
        while self.q.front().is_some_and(|(at, _)| *at <= now) {
            self.last = self.q.pop_front().expect("ön").1;
        }
        self.last
    }

    /// Bekleyenleri at (parça değişti). Son görüntü kalır: sayaçlar sıfıra düşüp yeniden
    /// yükselince sahte bir vuruş sayılıyordu.
    pub(crate) fn clear(&mut self) {
        self.q.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(f: impl Fn(f32) -> f32) -> [f32; SPECTRUM] {
        std::array::from_fn(|i| f(spectrum_freq(i)))
    }

    /// Ölçüm, sesin duyulacağı ana dek bekler; vuruş sayacı olduğu için arada atlanan kareler
    /// vuruş kaybettirmez.
    #[test]
    fn the_measurement_waits_until_the_sound_is_heard() {
        let mut d = Delay::default();
        let at = |n: u32| Heard { beats: n, level: n as f32, ..Heard::default() };
        // 120 ms gecikmeyle beslenen kareler, 120 ms sonra çıkmalı.
        for i in 0..6u32 {
            d.push(i as f64 * 0.02, 0.12, at(i));
        }
        // Ekran gecikmesi (`DISPLAY_LAG`) kadar erken çıkar: 0,12 − 0,025 = 0,095.
        assert_eq!(d.take(0.05).beats, 0, "daha duyulmadı: ilk kare bile erken");
        assert_eq!(d.take(0.10).beats, 0, "t=0'daki kare tam şimdi ekranda");
        assert_eq!(d.take(0.165).beats, 3, "t=0,06'ya kadarki kareler duyuldu");
        // Birkaç kare atlansa da sayaç o ana dek olan bütün vuruşları taşır.
        assert_eq!(d.take(0.30).beats, 5);
        d.push(0.31, 0.12, at(9));
        d.clear();
        assert_eq!(d.take(10.0).beats, 5, "parça değişti: bekleyenler atıldı, son görüntü kaldı (sayaç sıfırlanıp sahte vuruş saymasın)");
    }

    #[test]
    fn bands_follow_their_frequencies() {
        let mut s = Sense::default();
        // Yalnız bas dolu bir spektrum.
        for _ in 0..60 {
            s.feed(&spec(|f| if f < 120.0 { -12.0 } else { -70.0 }), 1.0 / 60.0);
        }
        let p = s.pulse(1.0);
        assert!(p.kick > 0.7, "kick dolmalı: {}", p.kick);
        assert!(p.hats < 0.1, "hats boş kalmalı: {}", p.hats);
        assert!(p.bright < 0.35, "bas ağırlıklı spektrum karanlık: {}", p.bright);
        // Şimdi tiz dolu.
        for _ in 0..120 {
            s.feed(&spec(|f| if f > 6000.0 { -12.0 } else { -70.0 }), 1.0 / 60.0);
        }
        let p = s.pulse(2.0);
        assert!(p.hats > 0.7 && p.kick < 0.3, "hats {} kick {}", p.hats, p.kick);
        assert!(p.bright > 0.65, "tiz spektrum parlak: {}", p.bright);
    }

    #[test]
    fn flux_spikes_on_change_then_decays() {
        let mut s = Sense::default();
        let quiet = spec(|_| -70.0);
        for _ in 0..30 {
            s.feed(&quiet, 1.0 / 60.0);
        }
        assert!(s.pulse(0.0).onset < 0.05);
        s.feed(&spec(|_| -15.0), 1.0 / 60.0);
        let hit = s.pulse(0.1).onset;
        assert!(hit > 0.5, "ani dolum akıyı sıçratır: {hit}");
        for _ in 0..60 {
            s.feed(&spec(|_| -15.0), 1.0 / 60.0);
        }
        assert!(s.pulse(1.0).onset < 0.2, "sabit spektrumda akı söner");
    }

    #[test]
    fn tempo_from_beat_gaps_and_phase_wraps() {
        let mut s = Sense::default();
        // 120 BPM: 0,5 sn arayla vuruşlar.
        for i in 0..8 {
            s.beat(i as f64 * 0.5);
        }
        let p = s.pulse(3.75);
        assert!((p.bpm - 120.0).abs() < 2.0, "bpm {}", p.bpm);
        assert!((p.grid - 0.5).abs() < 0.06, "3,75 sn vuruş arasının ortası: {}", p.grid);
        // Aykırı tek boşluk medyanı bozmaz.
        s.beat(13.5);
        s.beat(14.0);
        assert!((s.pulse(14.0).bpm - 120.0).abs() < 2.0);
    }

    /// Izgara faz kilidi: yakalayıcı vuruşları kaçırsa da nabız tempoda devam eder ve
    /// tahmini vuruş anlarında vurur (efektler seğirmez).
    #[test]
    fn beat_grid_keeps_time_when_the_detector_misses() {
        let mut s = Sense::default();
        // 120 BPM: 0,5 sn arayla sekiz vuruş yakalandı.
        for i in 0..8 {
            s.beat(i as f64 * 0.5);
        }
        assert!((s.pulse(4.0).bpm - 120.0).abs() < 2.0);
        // Yakalayıcı sussa bile ızgara yürür: 4,0–6,0 sn arasında tam 4 vuruş olmalı.
        let (dt, mut t, mut hits) = (1.0 / 120.0, 3.5_f64, Vec::new());
        while t < 6.0 {
            t += dt;
            s.tick(t, dt as f32);
            if s.pulse(t).beat_pulse > 0.99 && t >= 4.0 {
                hits.push(t);
            }
        }
        assert_eq!(hits.len(), 5, "4,0–6,0 sn arası beş vuruş: {hits:?}");
        for (i, at) in hits.iter().enumerate() {
            let want = 4.0 + i as f64 * 0.5;
            assert!((at - want).abs() < 0.03, "{i}. vuruş {at:.3}, beklenen {want:.1}");
        }
        // Ölçü sayılır: dört vuruşta bir ölçü başı vurur.
        let (mut t, mut downs) = (6.0_f64, 0);
        while t < 10.0 {
            t += dt;
            s.tick(t, dt as f32);
            if s.pulse(t).downbeat > 0.99 {
                downs += 1;
            }
        }
        assert_eq!(downs, 2, "4 sn / (4 vuruş × 0,5 sn) = 2 ölçü başı");
    }

    /// Bantların kendi vuruşları: yalnız bas vuran parçada davul vurur, hi-hat sessiz kalır.
    #[test]
    fn band_onsets_tell_the_drum_from_the_hats() {
        let mut s = Sense::default();
        let quiet = spec(|_| -70.0);
        let dt = 1.0 / 60.0;
        for _ in 0..60 {
            s.feed(&quiet, dt);
        }
        // Bas bandında ani vuruş.
        for _ in 0..4 {
            s.feed(&spec(|f| if f < 120.0 { -8.0 } else { -70.0 }), dt);
        }
        let p = s.pulse(1.0);
        assert!(p.kick_hit > 0.3, "davul vurmalı: {}", p.kick_hit);
        assert!(p.hat_hit < 0.05, "hi-hat sessiz kalmalı: {}", p.hat_hit);
        // Şimdi yalnız tiz.
        let mut s = Sense::default();
        for _ in 0..60 {
            s.feed(&quiet, dt);
        }
        for _ in 0..4 {
            s.feed(&spec(|f| if f > 6000.0 { -8.0 } else { -70.0 }), dt);
        }
        let p = s.pulse(1.0);
        assert!(p.hat_hit > 0.3, "hi-hat vurmalı: {}", p.hat_hit);
        assert!(p.kick_hit < 0.05, "davul sessiz kalmalı: {}", p.kick_hit);
    }

    /// Kroma: baskın nota ve ton rengi; tonal olmayan (düz) kroma rengi oynatmaz.
    #[test]
    fn chroma_picks_the_note_and_turns_the_colour() {
        let mut s = Sense::default();
        let dt = 1.0 / 60.0;
        // Sol (pc 7) baskın.
        let mut ch = [0.1f32; 12];
        ch[7] = 1.0;
        for _ in 0..120 {
            s.feed_chroma(&ch, dt);
        }
        let p = s.pulse(0.0);
        assert!(p.tonal > 0.6, "belirgin nota tonal sayılır: {}", p.tonal);
        // Beşliler çemberi: Sol → 7·7 mod 12 = 1 → 1/12.
        assert!((p.pitch_hue - 1.0 / 12.0).abs() < 0.02, "ton rengi: {}", p.pitch_hue);
        // Düz kroma (perküsyon/gürültü): nota değişmez, tonallik düşer.
        for _ in 0..240 {
            s.feed_chroma(&[0.9; 12], dt);
        }
        let p = s.pulse(0.0);
        assert!(p.tonal < 0.15, "düz kroma tonal değil: {}", p.tonal);
        assert!((p.pitch_hue - 1.0 / 12.0).abs() < 0.02, "ton belirsizken renk yerinde kalır: {}", p.pitch_hue);
    }

    /// Kelime zamanlı sözlerde her yeni kelime kısa bir vuruş verir.
    #[test]
    fn each_sung_word_pulses() {
        let mut s = Sense::default();
        let dt = 1.0 / 60.0;
        s.word(Some((2, 0)), dt);
        assert!(s.pulse(0.0).word_pulse > 0.9, "ilk kelime vurur");
        for _ in 0..30 {
            s.word(Some((2, 0)), dt);
        }
        assert!(s.pulse(0.0).word_pulse < 0.1, "aynı kelimede söner");
        s.word(Some((2, 1)), dt);
        assert!(s.pulse(0.0).word_pulse > 0.9, "sonraki kelime yeniden vurur");
    }

    #[test]
    fn lyric_flow_tracks_lines_and_gaps() {
        let mut s = Sense::default();
        for _ in 0..30 {
            s.lyric_flow(Some((3, 500)), None, 1.0 / 30.0);
        }
        let p = s.pulse(0.0);
        assert!(p.vocal_now > 0.8, "satır içinde vokal: {}", p.vocal_now);
        assert!(p.line_pulse < 0.2, "satır başı etkisi söner");
        s.lyric_flow(Some((4, 0)), None, 1.0 / 30.0);
        assert!(s.pulse(0.0).line_pulse > 0.9, "yeni satır vurur");
        for _ in 0..240 {
            s.lyric_flow(None, Some(9_000), 1.0 / 30.0);
        }
        let p = s.pulse(0.0);
        assert!(p.instrumental > 0.7, "uzun boşluk enstrümantal: {}", p.instrumental);
        assert!(p.vocal_now < 0.1);
    }
}
