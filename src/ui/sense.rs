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
    /// Vuruş fazı 0..1 (0 = vuruş anı); tempo yoksa 0.
    pub phase: f32,
    /// Sözlerden: şu an vokal satırı içinde miyiz (0..1, yumuşak).
    pub vocal_now: f32,
    /// Satır başlangıcı etkisi (satır başında 1, ~0,8 sn'de söner).
    pub line_pulse: f32,
    /// Enstrümantal boşluk (uzun süredir satır yok): 0..1.
    pub instrumental: f32,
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
    }

    /// Ses iş parçacığının yakaladığı yeni vuruş: tempo tahmini için anı kaydet.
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
            }
        }
    }

    /// Parça değişti: tempo ve söz durumu sıfırlanır (bantlar kendiliğinden oturur).
    pub(crate) fn reset(&mut self) {
        self.nbeats = 0;
        self.bpm = 0.0;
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
        let phase = if self.bpm > 1.0 && self.last_beat.is_finite() {
            let period = 60.0 / self.bpm as f64;
            (((now - self.last_beat) / period) % 1.0) as f32
        } else {
            0.0
        };
        Pulse {
            kick: self.bands[0],
            body: self.bands[1],
            vocal: self.bands[2],
            hats: self.bands[3],
            bright: self.bright,
            onset: self.onset,
            bpm: self.bpm,
            phase,
            vocal_now: self.vocal_now,
            line_pulse: self.line_pulse,
            instrumental: self.instrumental,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(f: impl Fn(f32) -> f32) -> [f32; SPECTRUM] {
        std::array::from_fn(|i| f(spectrum_freq(i)))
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
        assert!((p.phase - 0.5).abs() < 0.05, "3,75 sn vuruş arasının ortası: {}", p.phase);
        // Aykırı tek boşluk medyanı bozmaz.
        s.beat(13.5);
        s.beat(14.0);
        assert!((s.pulse(14.0).bpm - 120.0).abs() < 2.0);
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
