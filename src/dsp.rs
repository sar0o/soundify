//! Ses işleme: ana çıkışın son durağı (iki servisin sesine birden uygulanır).
//!
//! - **Ekolayzer:** 10 bant (32 Hz – 16 kHz), ±12 dB. Uçlarda raf (shelf), aradakiler tepe
//!   (peaking) süzgeci; RBJ "Audio EQ Cookbook" katsayıları. Sıfırdaki bant hiç hesaplanmaz.
//! - **Ön kazanç**, **denge** (sol/sağ), **mono**, **stereo genişliği** (orta/yan), **crossfeed**
//!   (kulaklıkta sert stereo ayrımını yumuşatır: her kanala diğerinin alçak frekanslı, gecikmeli
//!   bir kopyası karışır, hoparlörden dinler gibi).
//! - **Sınırlayıcı:** −1 dBFS'nin üstünü yumuşakça bastırır (EQ yükseltince cızırtı olmasın).
//!
//! Ayarlar arayüzden atomik değerlerle değişir; ses iş parçacığı sürüm numarası değişince
//! katsayıları yeniden hesaplar (kilitsiz). Kapalıyken ses bit bit aynen geçer.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

use serde::{Deserialize, Serialize};

/// Bant merkez frekansları (Hz).
pub const BANDS: [f32; 10] = [32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
pub const MAX_DB: f32 = 12.0;

/// Kalıcı ayarlar (kv "ses_isleme").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub eq: bool,
    pub gains: [f32; 10],
    pub preamp: f32,
    /// −1 (yalnız sol) … 1 (yalnız sağ).
    pub balance: f32,
    pub mono: bool,
    pub limiter: bool,
    /// Seçili hazır ayarın adı (elle değişince "Özel").
    pub preset: String,
    /// Stereo genişliği: 0 tek kanal, 1 özgün, 2 iki kat geniş.
    pub width: f32,
    pub crossfeed: bool,
    /// Kullanıcının kaydettiği hazır ayarlar: (ad, bant kazançları).
    pub custom: Vec<(String, [f32; 10])>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { eq: false, gains: [0.0; 10], preamp: 0.0, balance: 0.0, mono: false, limiter: true, preset: "Düz".into(), width: 1.0, crossfeed: false, custom: Vec::new() }
    }
}

/// Hazır ayarlar: (ad, bant kazançları dB).
pub const PRESETS: [(&str, [f32; 10]); 12] = [
    ("Düz", [0.0; 10]),
    ("Bas güçlendir", [6.0, 5.0, 4.0, 2.5, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Bas azalt", [-6.0, -5.0, -4.0, -2.5, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Tiz güçlendir", [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.5, 4.0, 5.0, 6.0]),
    ("Vokal", [-2.0, -2.0, -1.0, 1.0, 3.0, 4.0, 3.5, 2.0, 0.5, 0.0]),
    ("Hip-hop", [5.0, 4.5, 2.0, 3.0, -1.0, -1.0, 1.0, -0.5, 2.0, 3.0]),
    ("Elektronik", [4.5, 4.0, 1.0, 0.0, -2.0, 2.0, 1.0, 1.5, 4.0, 5.0]),
    ("Rock", [5.0, 4.0, 3.0, 1.0, -0.5, -1.0, 0.5, 2.5, 3.5, 4.5]),
    ("Pop", [-1.5, -1.0, 0.0, 2.0, 4.0, 4.0, 2.0, 0.0, -1.0, -1.5]),
    ("Akustik", [4.5, 4.5, 3.5, 1.0, 2.0, 1.5, 3.5, 4.0, 3.5, 2.0]),
    ("Gece (kısık seste net)", [3.0, 2.5, 1.0, 0.0, -1.0, 0.0, 1.5, 2.5, 3.0, 2.5]),
    ("Kulaklık yükü", [3.5, 3.0, 1.5, 0.0, -0.5, -0.5, 0.0, 1.0, 2.0, 2.5]),
];

/// Hazır ayarın seçili dildeki adı. `PRESETS` ve kayıtlı `Settings::preset` Türkçe adı kimlik
/// olarak tutar (ayar dosyası dil değişince bozulmasın); ekranda bu gösterilir.
pub fn preset_label(name: &str) -> &str {
    match name {
        "Düz" => t!("eq.duz"),
        "Bas güçlendir" => t!("eq.bas_guclendir"),
        "Bas azalt" => t!("eq.bas_azalt"),
        "Tiz güçlendir" => t!("eq.tiz_guclendir"),
        "Vokal" => t!("eq.vokal"),
        "Elektronik" => t!("eq.elektronik"),
        "Akustik" => t!("eq.akustik"),
        "Gece (kısık seste net)" => t!("eq.gece"),
        "Kulaklık yükü" => t!("eq.kulaklik"),
        "Özel" => t!("eq.ozel"),
        other => other,
    }
}

/// Paylaşılan denetim: arayüz yazar, ses iş parçacığı okur.
pub struct Dsp {
    on: AtomicBool,
    gains: [AtomicU32; 10],
    preamp: AtomicU32,
    balance: AtomicU32,
    mono: AtomicBool,
    limiter: AtomicBool,
    width: AtomicU32,
    crossfeed: AtomicBool,
    version: AtomicU64,
}

impl Default for Dsp {
    fn default() -> Self {
        Self {
            on: AtomicBool::new(false),
            gains: std::array::from_fn(|_| AtomicU32::new(0f32.to_bits())),
            preamp: AtomicU32::new(0f32.to_bits()),
            balance: AtomicU32::new(0f32.to_bits()),
            mono: AtomicBool::new(false),
            limiter: AtomicBool::new(true),
            width: AtomicU32::new(1f32.to_bits()),
            crossfeed: AtomicBool::new(false),
            version: AtomicU64::new(1),
        }
    }
}

impl Dsp {
    pub fn apply(&self, s: &Settings) {
        self.on.store(s.eq, Relaxed);
        for (a, g) in self.gains.iter().zip(s.gains) {
            a.store(g.clamp(-MAX_DB, MAX_DB).to_bits(), Relaxed);
        }
        self.preamp.store(s.preamp.clamp(-MAX_DB, MAX_DB).to_bits(), Relaxed);
        self.balance.store(s.balance.clamp(-1.0, 1.0).to_bits(), Relaxed);
        self.mono.store(s.mono, Relaxed);
        self.limiter.store(s.limiter, Relaxed);
        self.width.store(s.width.clamp(0.0, 2.0).to_bits(), Relaxed);
        self.crossfeed.store(s.crossfeed, Relaxed);
        self.version.fetch_add(1, Relaxed);
    }

    fn f(a: &AtomicU32) -> f32 {
        f32::from_bits(a.load(Relaxed))
    }
}

/// İkinci dereceden süzgeç (doğrudan biçim I), kanal başına durum.
#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z: [[f32; 4]; 2],
}

impl Biquad {
    /// RBJ katsayıları: `kind` 0 alçak raf, 1 tepe, 2 yüksek raf.
    fn new(kind: u8, f0: f32, db: f32, q: f32, rate: f32) -> Self {
        let a = 10f32.powf(db / 40.0);
        let w0 = std::f32::consts::TAU * f0 / rate;
        let (sn, cs) = (w0.sin(), w0.cos());
        let alpha = sn / (2.0 * q);
        let (b0, b1, b2, a0, a1, a2) = match kind {
            0 => {
                let sq = 2.0 * a.sqrt() * alpha;
                (a * ((a + 1.0) - (a - 1.0) * cs + sq), 2.0 * a * ((a - 1.0) - (a + 1.0) * cs), a * ((a + 1.0) - (a - 1.0) * cs - sq), (a + 1.0) + (a - 1.0) * cs + sq, -2.0 * ((a - 1.0) + (a + 1.0) * cs), (a + 1.0) + (a - 1.0) * cs - sq)
            }
            2 => {
                let sq = 2.0 * a.sqrt() * alpha;
                (a * ((a + 1.0) + (a - 1.0) * cs + sq), -2.0 * a * ((a - 1.0) + (a + 1.0) * cs), a * ((a + 1.0) + (a - 1.0) * cs - sq), (a + 1.0) - (a - 1.0) * cs + sq, 2.0 * ((a - 1.0) - (a + 1.0) * cs), (a + 1.0) - (a - 1.0) * cs - sq)
            }
            _ => (1.0 + alpha * a, -2.0 * cs, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cs, 1.0 - alpha / a),
        };
        Self { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0, z: [[0.0; 4]; 2] }
    }

    #[inline]
    fn run(&mut self, ch: usize, x: f32) -> f32 {
        let [x1, x2, y1, y2] = self.z[ch];
        let y = self.b0 * x + self.b1 * x1 + self.b2 * x2 - self.a1 * y1 - self.a2 * y2;
        self.z[ch] = [x, x1, y, y1];
        y
    }

    /// Frekans yanıtının genliği (dB), `f` Hz'de (arayüzdeki eğri için).
    fn response_db(&self, f: f32, rate: f32) -> f32 {
        let w = std::f32::consts::TAU * f / rate;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let num_re = self.b0 + self.b1 * c1 + self.b2 * c2;
        let num_im = -(self.b1 * s1 + self.b2 * s2);
        let den_re = 1.0 + self.a1 * c1 + self.a2 * c2;
        let den_im = -(self.a1 * s1 + self.a2 * s2);
        let mag = ((num_re * num_re + num_im * num_im) / (den_re * den_re + den_im * den_im).max(1e-12)).sqrt();
        20.0 * mag.max(1e-9).log10()
    }
}

/// Bandın süzgeci (kazanç sıfırsa yok).
fn band(i: usize, db: f32, rate: f32) -> Option<Biquad> {
    if db.abs() < 0.05 {
        return None;
    }
    let kind = match i {
        0 => 0,
        9 => 2,
        _ => 1,
    };
    Some(Biquad::new(kind, BANDS[i], db, if kind == 1 { 1.41 } else { 0.71 }, rate))
}

/// Ses iş parçacığının durumu (çıkış musluğunda yaşar).
pub struct State {
    rate: f32,
    seen: u64,
    on: bool,
    filters: Vec<Biquad>,
    pre: f32,
    left: f32,
    right: f32,
    mono: bool,
    limiter: bool,
    width: f32,
    crossfeed: bool,
    /// Crossfeed: karşı kanalın alçak geçiren durumu ve kısa gecikme halkası (~0,3 ms).
    cf_lp: [f32; 2],
    cf_delay: [[f32; 16]; 2],
    cf_pos: usize,
    cf_len: usize,
    cf_alpha: f32,
}

impl State {
    pub fn new(rate: u32) -> Self {
        let r = rate as f32;
        // ~700 Hz tek kutuplu alçak geçiren, ~0,3 ms gecikme (kafanın genişliği).
        let cf_alpha = 1.0 - (-std::f32::consts::TAU * 700.0 / r).exp();
        let cf_len = ((0.0003 * r).round() as usize).clamp(1, 15);
        Self { rate: r, seen: 0, on: false, filters: Vec::new(), pre: 1.0, left: 1.0, right: 1.0, mono: false, limiter: true, width: 1.0, crossfeed: false, cf_lp: [0.0; 2], cf_delay: [[0.0; 16]; 2], cf_pos: 0, cf_len, cf_alpha }
    }

    fn sync(&mut self, d: &Dsp) {
        let v = d.version.load(Relaxed);
        if v == self.seen {
            return;
        }
        self.seen = v;
        self.on = d.on.load(Relaxed);
        let old = std::mem::take(&mut self.filters);
        self.filters = (0..10).filter_map(|i| band(i, Dsp::f(&d.gains[i]), self.rate)).collect();
        // Aynı sayıda süzgeç kaldıysa geçmişi taşı (kaydırıcı sürüklerken tık olmasın).
        if old.len() == self.filters.len() {
            for (n, o) in self.filters.iter_mut().zip(old) {
                n.z = o.z;
            }
        }
        self.pre = 10f32.powf(Dsp::f(&d.preamp) / 20.0);
        let b = Dsp::f(&d.balance);
        self.left = if b > 0.0 { 1.0 - b } else { 1.0 };
        self.right = if b < 0.0 { 1.0 + b } else { 1.0 };
        self.mono = d.mono.load(Relaxed);
        self.limiter = d.limiter.load(Relaxed);
        self.width = Dsp::f(&d.width);
        self.crossfeed = d.crossfeed.load(Relaxed);
    }

    /// Bir tampon stereo örneği (L,R,L,R…) yerinde işle.
    pub fn process(&mut self, d: &Dsp, buf: &mut [f32]) {
        self.sync(d);
        let neutral = !self.on && !self.mono && self.left == 1.0 && self.right == 1.0 && self.width == 1.0 && !self.crossfeed;
        if neutral {
            // Çoğu tamponda eşiği aşan örnek yok: tek geçişte tepeye bak (vektörleşir).
            if self.limiter && buf.iter().fold(0.0f32, |m, x| m.max(x.abs())) > 0.891 {
                buf.iter_mut().for_each(|x| *x = soft_clip(*x));
            }
            return;
        }
        for fr in buf.as_chunks_mut::<2>().0 {
            let (mut l, mut r) = (fr[0], fr[1]);
            if self.mono {
                let m = 0.5 * (l + r);
                (l, r) = (m, m);
            } else if self.width != 1.0 {
                let (m, sd) = (0.5 * (l + r), 0.5 * (l - r) * self.width);
                (l, r) = (m + sd, m - sd);
            }
            if self.crossfeed && !self.mono {
                // Karşı kanalın alçak frekansları gecikmeyle −6 dB karışır; toplam ses yükselmesin
                // diye ikisi birlikte biraz kısılır.
                self.cf_lp[0] += self.cf_alpha * (l - self.cf_lp[0]);
                self.cf_lp[1] += self.cf_alpha * (r - self.cf_lp[1]);
                let k = self.cf_pos;
                let (dl, dr) = (self.cf_delay[0][k], self.cf_delay[1][k]);
                self.cf_delay[0][k] = self.cf_lp[0];
                self.cf_delay[1][k] = self.cf_lp[1];
                self.cf_pos = (k + 1) % self.cf_len;
                (l, r) = ((l + 0.5 * dr) * 0.75, (r + 0.5 * dl) * 0.75);
            }
            if self.on {
                l *= self.pre;
                r *= self.pre;
                for f in &mut self.filters {
                    l = f.run(0, l);
                    r = f.run(1, r);
                }
            }
            l *= self.left;
            r *= self.right;
            if self.limiter {
                l = soft_clip(l);
                r = soft_clip(r);
            }
            fr[0] = l;
            fr[1] = r;
        }
    }
}

/// −1 dBFS'nin altı aynen; üstü tanh ile 1'e yaklaşır.
#[inline]
fn soft_clip(x: f32) -> f32 {
    const T: f32 = 0.891;
    let a = x.abs();
    if a <= T { x } else { x.signum() * (T + (1.0 - T) * ((a - T) / (1.0 - T)).tanh()) }
}

/// Ayarların toplam frekans yanıtı (dB), log aralıklı `n` noktada: arayüzdeki eğri.
pub fn response(s: &Settings, n: usize, rate: f32) -> Vec<(f32, f32)> {
    let filters: Vec<Biquad> = (0..10).filter_map(|i| band(i, s.gains[i], rate)).collect();
    (0..n)
        .map(|k| {
            let f = 20.0 * (20_000.0f32 / 20.0).powf(k as f32 / (n - 1).max(1) as f32);
            let db: f32 = s.preamp + filters.iter().map(|b| b.response_db(f, rate)).sum::<f32>();
            (f, db)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(f: f32, n: usize) -> Vec<f32> {
        (0..n).flat_map(|i| {
            let v = 0.25 * (std::f32::consts::TAU * f * i as f32 / 44_100.0).sin();
            [v, v]
        }).collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn off_is_bit_exact() {
        let d = Dsp::default();
        let mut st = State::new(44_100);
        let src = sine(440.0, 4096);
        let mut buf = src.clone();
        st.process(&d, &mut buf);
        assert_eq!(buf, src, "kapalıyken (ve sınır altında) ses aynen geçmeli");
    }

    #[test]
    fn band_boosts_its_frequency_only() {
        let d = Dsp::default();
        let mut s = Settings { eq: true, ..Default::default() };
        s.gains[5] = 6.0; // 1 kHz
        d.apply(&s);
        let mut st = State::new(44_100);
        let measure = |st: &mut State, f: f32| {
            let src = sine(f, 44_100);
            let mut buf = src.clone();
            st.process(&d, &mut buf);
            20.0 * (rms(&buf[20_000..]) / rms(&src[20_000..])).log10()
        };
        let at = measure(&mut st, 1000.0);
        let far = measure(&mut st, 100.0);
        assert!((at - 6.0).abs() < 0.6, "1 kHz ~+6 dB olmalı: {at}");
        assert!(far.abs() < 0.8, "100 Hz neredeyse etkilenmemeli: {far}");
        let curve = response(&s, 64, 44_100.0);
        let peak = curve.iter().cloned().fold((0.0, f32::MIN), |a, b| if b.1 > a.1 { b } else { a });
        assert!((600.0..1600.0).contains(&peak.0) && (peak.1 - 6.0).abs() < 0.5, "eğrinin tepesi 1 kHz'de: {peak:?}");
    }

    #[test]
    fn balance_mono_and_limiter() {
        let d = Dsp::default();
        d.apply(&Settings { balance: 1.0, ..Default::default() });
        let mut st = State::new(44_100);
        let mut buf = vec![0.5, 0.5, 0.5, 0.5];
        st.process(&d, &mut buf);
        assert_eq!(buf, [0.0, 0.5, 0.0, 0.5], "tam sağa denge solu susturur");
        d.apply(&Settings { mono: true, ..Default::default() });
        let mut buf = vec![1.0, 0.0];
        st.process(&d, &mut buf);
        assert_eq!(buf, [0.5, 0.5]);
        // Genişlik 0 tek kanala indirir; 2 yan bileşeni ikiye katlar.
        d.apply(&Settings { width: 0.0, ..Default::default() });
        let mut buf = vec![1.0, 0.0];
        st.process(&d, &mut buf);
        assert_eq!(buf, [0.5, 0.5]);
        d.apply(&Settings { width: 2.0, limiter: false, ..Default::default() });
        let mut buf = vec![0.5, 0.1];
        st.process(&d, &mut buf);
        assert!((buf[0] - 0.7).abs() < 1e-6 && (buf[1] + 0.1).abs() < 1e-6, "{buf:?}");
        // Crossfeed: yalnız solda çalan bas, biraz sonra sağda da duyulur.
        d.apply(&Settings { crossfeed: true, ..Default::default() });
        let mut buf: Vec<f32> = (0..2000).flat_map(|_| [0.5, 0.0]).collect();
        st.process(&d, &mut buf);
        assert!(buf[1999 * 2 + 1] > 0.1, "sağ kanala karışmalı: {}", buf[1999 * 2 + 1]);
        assert!(soft_clip(1.8) <= 1.0 && soft_clip(1.8) > 0.95 && soft_clip(0.95) < 0.95 && soft_clip(0.5) == 0.5);
    }
}
