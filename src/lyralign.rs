//! Sözleri sesin kendisine eşleme (SoundCloud).
//!
//! SoundCloud yüklemeleri çoğu zaman sözlerin zamanlandığı sürümden farklıdır: hızlandırılmış
//! ("sped up", %3–8), başı kırpılmış ya da uzatılmış. LRCLIB zamanları olduğu gibi kullanılınca
//! sözler baştan kayar ve parça ilerledikçe kayma büyür. Burada parçanın sesinden bir "vokal
//! var" eğrisi çıkarılır ve sözlerin satır aralıklarıyla en iyi örtüşen doğrusal eşleme aranır:
//! söz zamanı = (konum + kayma) × hız (arayüzdeki `LyricSync` ile aynı model).
//!
//! Vokal eğrisi eğitimsiz bir yöntemle (REPET) çıkarılır: altyapı ölçü uzunluğunda kendini
//! tekrar eder; her karenin komşu ölçülerdeki karşılıklarının medyanı altyapıyı verir, üstünde
//! kalan kısım çoğunlukla vokaldir. Önce yan kanal (L−R) çıkarılır: vokal ortadadır, geniş
//! stereo öğeler (pad, efekt, yankı) böylece baştan elenir.

use std::{f64::consts::PI, io::Cursor, sync::Arc};

/// Analiz örnekleme hızı hedefi (Hz): vokal bandı (≈4 kHz'e kadar) için yeter.
const TARGET_RATE: f64 = 11_025.0;
/// FFT boyu ve kare adımı (≈46 ms pencere, ≈23 ms adım).
const N: usize = 512;
const HOP: usize = 256;
/// Vokal bandı (Hz): bas ve 808'in altı, zil ve hi-hat'in üstü dışarıda.
const BAND: (f64, f64) = (180.0, 4_000.0);
/// Sesin dışına düşen satır anlarının değeri (z puanı cinsinden): eşleme parçanın dışına kaçmasın.
const OUTSIDE: f64 = -1.5;

/// Sesin vokal eğrisi: kare başına sağlam z puanı (medyan 0, ölçek ~1).
#[derive(Clone, Debug)]
pub struct Envelope {
    /// Kare adımı (sn).
    pub hop: f64,
    pub v: Vec<f32>,
}

/// Bulunan eşleme: söz zamanı = (konum + `offset_ms`) × `rate`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub rate: f32,
    pub offset_ms: i64,
    /// En iyi adayın aday dağılımındaki z puanı (ne kadar belirgin).
    pub z: f32,
    /// En iyi ile ondan belirgin biçimde farklı en iyi ikinci aday arası fark (aynı ölçekte):
    /// küçükse eşleme belirsizdir (tekrar eden nakaratlar).
    pub margin: f32,
}

impl Fit {
    /// Kullanıcıya sormadan uygulanacak kadar güvenilir mi.
    pub fn reliable(&self) -> bool {
        self.z >= 6.0 && self.margin >= 1.0
    }

    /// Eşleme fark edilir bir değişiklik mi (değilse sözler zaten yerinde).
    pub fn is_identity(&self) -> bool {
        (self.rate - 1.0).abs() < 0.002 && self.offset_ms.abs() < 120
    }
}

/// Sözlerin parmak izi: aynı parçanın başka kaynaktan sözleri için kayıtlı eşleme kullanılmasın.
pub fn fingerprint(lines: &[(u64, String)]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (at, text) in lines {
        for b in at.to_le_bytes().into_iter().chain((text.len() as u32).to_le_bytes()) {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

/// İndirilmiş SoundCloud verisini (HLS fMP4/AAC) çözüp vokal eğrisini çıkar.
pub fn analyze(data: Arc<Vec<u8>>) -> Option<Envelope> {
    use rodio::Source;
    let len = data.len() as u64;
    let dec = rodio::Decoder::builder().with_data(Cursor::new(Bytes(data))).with_byte_len(len).with_hint("mp4").with_seekable(false).build().ok()?;
    let (rate, channels) = (dec.sample_rate(), dec.channels());
    envelope_from_pcm(dec, rate, channels)
}

struct Bytes(Arc<Vec<u8>>);

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// Ham örneklerden (iç içe kanallar) vokal eğrisi. 20 saniyeden kısa seste `None`.
pub fn envelope_from_pcm(samples: impl Iterator<Item = f32>, rate: u32, channels: u16) -> Option<Envelope> {
    let ch = channels.max(1) as usize;
    let dec = ((rate as f64 / TARGET_RATE).round() as usize).max(1);
    let fs = rate as f64 / dec as f64;
    // Seyreltmeden önce 4. dereceden Butterworth alçak geçiren (iki biquad).
    let fc = (0.42 * fs).min(0.45 * rate as f64);
    let lp = || [Lowpass::new(fc, 0.541, rate as f64), Lowpass::new(fc, 1.307, rate as f64)];
    let (mut lp_m, mut lp_s) = (lp(), lp());
    let mut stft = Stft::new(fs);
    let (mut lr, mut i, mut n) = ([0f32; 2], 0usize, 0usize);
    for x in samples {
        if i < 2 {
            lr[i] = x;
        }
        i += 1;
        if i < ch {
            continue;
        }
        i = 0;
        let (l, r) = (lr[0], if ch > 1 { lr[1] } else { lr[0] });
        let (mut m, mut s) = ((l + r) * 0.5, (l - r) * 0.5);
        for f in &mut lp_m {
            m = f.run(m);
        }
        for f in &mut lp_s {
            s = f.run(s);
        }
        if n % dec == 0 {
            stft.push(m, s);
        }
        n += 1;
    }
    let hop = HOP as f64 / fs;
    let frames = stft.frames;
    if (frames as f64) * hop < 20.0 {
        return None;
    }
    let fg = foreground(&stft.spec, frames, stft.bins(), hop);
    Some(Envelope { hop, v: normalize(&fg) })
}

/// Basit karmaşık FFT (radix-2, yerinde).
struct Fft {
    rev: Vec<usize>,
    tw: Vec<(f32, f32)>,
}

impl Fft {
    fn new(n: usize) -> Self {
        let bits = n.trailing_zeros();
        let rev = (0..n).map(|i| i.reverse_bits() >> (usize::BITS - bits)).collect();
        let tw = (0..n / 2)
            .map(|k| {
                let a = -2.0 * PI * k as f64 / n as f64;
                (a.cos() as f32, a.sin() as f32)
            })
            .collect();
        Self { rev, tw }
    }

    fn run(&self, re: &mut [f32], im: &mut [f32]) {
        let n = re.len();
        for i in 0..n {
            let j = self.rev[i];
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let step = n / len;
            for start in (0..n).step_by(len) {
                for k in 0..len / 2 {
                    let (wr, wi) = self.tw[k * step];
                    let (a, b) = (start + k, start + k + len / 2);
                    let (xr, xi) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                    re[b] = re[a] - xr;
                    im[b] = im[a] - xi;
                    re[a] += xr;
                    im[a] += xi;
                }
            }
            len <<= 1;
        }
    }
}

/// RBJ alçak geçiren biquad.
#[derive(Clone, Copy)]
struct Lowpass {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Lowpass {
    fn new(fc: f64, q: f64, fs: f64) -> Self {
        let w0 = 2.0 * PI * fc / fs;
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0 * q);
        let a0 = 1.0 + alpha;
        let b0 = (1.0 - cos) / 2.0 / a0;
        Self { b0: b0 as f32, b1: (2.0 * b0) as f32, b2: b0 as f32, a1: (-2.0 * cos / a0) as f32, a2: ((1.0 - alpha) / a0) as f32, z1: 0.0, z2: 0.0 }
    }

    fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// Akan kısa zamanlı Fourier dönüşümü: orta ve yan kanal tek FFT'de (biri gerçel, biri sanal
/// kısım), kare başına vokal bandının "orta eksi yan" büyüklükleri saklanır.
struct Stft {
    fft: Fft,
    win: Vec<f32>,
    mid: Vec<f32>,
    side: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    lo: usize,
    hi: usize,
    spec: Vec<f32>,
    frames: usize,
}

impl Stft {
    fn new(fs: f64) -> Self {
        let bin = fs / N as f64;
        let lo = (BAND.0 / bin).ceil() as usize;
        let hi = ((BAND.1 / bin).floor() as usize).min(N / 2 - 1).max(lo + 1);
        let win = (0..N).map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / N as f64).cos()) as f32).collect();
        Self { fft: Fft::new(N), win, mid: Vec::with_capacity(N), side: Vec::with_capacity(N), re: vec![0.0; N], im: vec![0.0; N], lo, hi, spec: Vec::new(), frames: 0 }
    }

    fn bins(&self) -> usize {
        self.hi - self.lo
    }

    fn push(&mut self, m: f32, s: f32) {
        self.mid.push(m);
        self.side.push(s);
        if self.mid.len() == N {
            self.frame();
            self.mid.drain(..HOP);
            self.side.drain(..HOP);
        }
    }

    fn frame(&mut self) {
        for i in 0..N {
            self.re[i] = self.mid[i] * self.win[i];
            self.im[i] = self.side[i] * self.win[i];
        }
        self.fft.run(&mut self.re, &mut self.im);
        for k in self.lo..self.hi {
            let (zr, zi) = (self.re[k], self.im[k]);
            // conj(Z[N−k])
            let (cr, ci) = (self.re[N - k], -self.im[N - k]);
            // Orta = (Z + conj(Z[N−k])) / 2, yan = (Z − conj(Z[N−k])) / 2i.
            let (mr, mi) = ((zr + cr) * 0.5, (zi + ci) * 0.5);
            let (sr, si) = ((zi - ci) * 0.5, -(zr - cr) * 0.5);
            let m = (mr * mr + mi * mi).sqrt();
            let s = (sr * sr + si * si).sqrt();
            self.spec.push((m - s).max(0.0));
        }
        self.frames += 1;
    }
}

/// Tekrar eden altyapının üstünde kalan enerji (kare başına). Altyapının tekrar boyu
/// (ölçü) başlangıç eğrisinin özilintisinden bulunur.
fn foreground(spec: &[f32], frames: usize, bins: usize, hop: f64) -> Vec<f32> {
    let at = |t: usize, f: usize| spec[t * bins + f];
    let period = repeat_period(spec, frames, bins, hop);
    let mut out = vec![0f32; frames];
    let mut vals: Vec<f32> = Vec::with_capacity(16);
    let mut idx: Vec<usize> = Vec::with_capacity(16);
    for (t, o) in out.iter_mut().enumerate() {
        let Some(p) = period else {
            *o = (0..bins).map(|f| at(t, f)).sum();
            continue;
        };
        idx.clear();
        for k in -5i64..=5 {
            let j = t as f64 + k as f64 * p;
            if j >= 0.0 && (j.round() as usize) < frames {
                idx.push(j.round() as usize);
            }
        }
        let mut sum = 0.0;
        for f in 0..bins {
            vals.clear();
            vals.extend(idx.iter().map(|&j| at(j, f)));
            let mid = vals.len() / 2;
            let (_, med, _) = vals.select_nth_unstable_by(mid, f32::total_cmp);
            sum += (at(t, f) - *med).max(0.0);
        }
        *o = sum;
    }
    out
}

/// Altyapının tekrar boyu (kare, kesirli): 1,4–10 sn arasında başlangıç eğrisi özilintisinin
/// en yüksek tepesi. Belirgin tekrar yoksa `None`.
fn repeat_period(spec: &[f32], frames: usize, bins: usize, hop: f64) -> Option<f64> {
    let mut nov = vec![0f64; frames];
    for t in 1..frames {
        nov[t] = (0..bins).map(|f| (spec[t * bins + f] - spec[(t - 1) * bins + f]).max(0.0) as f64).sum();
    }
    let mean = nov.iter().sum::<f64>() / frames as f64;
    nov.iter_mut().for_each(|x| *x -= mean);
    let energy: f64 = nov.iter().map(|x| x * x).sum::<f64>() / frames as f64;
    if energy <= 0.0 {
        return None;
    }
    let (lo, hi) = ((1.4 / hop) as usize, ((10.0 / hop) as usize).min(frames / 3));
    if hi <= lo + 2 {
        return None;
    }
    let ac: Vec<f64> = (lo - 1..=hi + 1).map(|l| nov.iter().zip(&nov[l..]).map(|(a, b)| a * b).sum::<f64>() / ((frames - l) as f64 * energy)).collect();
    let (i, &best) = ac[1..ac.len() - 1].iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    if best < 0.15 {
        return None;
    }
    // Parabolik ara değer: tekrar boyu kare adımına denk gelmez.
    let (a, b, c) = (ac[i], ac[i + 1], ac[i + 2]);
    let d = a - 2.0 * b + c;
    let shift = if d.abs() > 1e-12 { (0.5 * (a - c) / d).clamp(-0.5, 0.5) } else { 0.0 };
    Some((lo + i) as f64 + shift)
}

/// Ön plan enerjisini logaritmik, yumuşatılmış ve sağlam z puanlı eğriye çevir.
fn normalize(fg: &[f32]) -> Vec<f32> {
    let med = median(fg).max(1e-9);
    let v: Vec<f32> = fg.iter().map(|x| (1.0 + x / med).ln()).collect();
    // ~160 ms hareketli ortalama: hece aralarını doldur.
    let w = 3usize;
    let smooth: Vec<f32> = (0..v.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(w), (i + w + 1).min(v.len()));
            v[a..b].iter().sum::<f32>() / (b - a) as f32
        })
        .collect();
    let m = median(&smooth);
    let dev: Vec<f32> = smooth.iter().map(|x| (x - m).abs()).collect();
    let mad = (median(&dev) * 1.4826).max(1e-6);
    smooth.iter().map(|x| ((x - m) / mad).clamp(-2.5, 3.0)).collect()
}

fn median(v: &[f32]) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let mut c = v.to_vec();
    let mid = c.len() / 2;
    *c.select_nth_unstable_by(mid, f32::total_cmp).1
}

/// Sözlerde bir satırın söylendiği aralık (söz zamanı, sn).
#[derive(Clone, Copy, Debug)]
struct Span {
    start: f64,
    end: f64,
    /// Önünde duraklama var (vokal girişi): başlangıçta enerji artışı beklenir.
    entry: bool,
}

/// Satırlardan söylenme aralıkları. Boş satırlar ("", "♪", "[Nakarat]") ara işaretidir.
fn spans(lines: &[(u64, String)]) -> Vec<Span> {
    let sung = |s: &str| {
        let s = s.trim();
        !s.is_empty() && !s.chars().all(|c| !c.is_alphanumeric()) && !(s.starts_with('[') && s.ends_with(']'))
    };
    let mut out: Vec<Span> = Vec::new();
    for (i, (at, text)) in lines.iter().enumerate() {
        if !sung(text) {
            continue;
        }
        let start = *at as f64 / 1000.0;
        // Satır uzunluğundan söylenme süresi tahmini; sonraki satıra taşmaz.
        let est = (0.075 * text.chars().count() as f64).clamp(0.8, 7.0);
        let next = lines.get(i + 1).map(|(n, _)| *n as f64 / 1000.0);
        let end = next.map_or(start + est, |n| (start + est).min(n - 0.05)).max(start + 0.2);
        let entry = out.last().is_none_or(|p| start - p.end >= 1.0);
        out.push(Span { start, end, entry });
    }
    out
}

/// Bir eşlemenin puanı için önceden toplanmış eğri.
struct Scorer<'a> {
    v: &'a [f32],
    /// Önek toplamları (p[i] = v[0..i] toplamı).
    p: Vec<f64>,
    hop: f64,
    spans: &'a [Span],
}

impl Scorer<'_> {
    /// [0, x) aralığının toplamı (x kare cinsinden, kesirli); sesin dışı `OUTSIDE` sayılır.
    fn c(&self, x: f64) -> f64 {
        let t = self.v.len() as f64;
        if x <= 0.0 {
            x * OUTSIDE
        } else if x >= t {
            self.p[self.v.len()] + (x - t) * OUTSIDE
        } else {
            let i = x as usize;
            self.p[i] + (x - i as f64) * self.v[i] as f64
        }
    }

    /// Yalnız sesin içindeki kısım.
    fn c_in(&self, x: f64) -> f64 {
        self.c(x.clamp(0.0, self.v.len() as f64))
    }

    /// Satırların içindeki ortalama ile dışındaki ortalamanın farkı, vokal girişlerinde artış
    /// ve hızın 1'den uzaklaşmasına küçük bir ceza.
    fn score(&self, rate: f64, off: f64) -> f64 {
        let t = self.v.len() as f64;
        let w = 0.5 / self.hop;
        let (mut sum_in, mut n_in, mut sum_rng, mut n_rng, mut onset, mut n_on) = (0.0, 0.0, 0.0, 0.0, 0.0, 0usize);
        for sp in self.spans {
            let s = (sp.start / rate - off) / self.hop;
            let e = (sp.end / rate - off) / self.hop;
            let (cs, ce) = (self.c(s), self.c(e));
            sum_in += ce - cs;
            n_in += e - s;
            sum_rng += self.c_in(e) - self.c_in(s);
            n_rng += e.clamp(0.0, t) - s.clamp(0.0, t);
            if sp.entry {
                onset += (self.c(s + w) - cs) - (cs - self.c(s - w));
                n_on += 1;
            }
        }
        let mean_in = sum_in / n_in.max(1.0);
        let mean_out = (self.p[self.v.len()] - sum_rng) / (t - n_rng).max(1.0);
        let on = if n_on > 0 { onset / (n_on as f64 * w) } else { 0.0 };
        mean_in - mean_out + 0.35 * on - 0.5 * rate.ln().abs()
    }
}

/// Sözleri vokal eğrisine eşle. Zamanlı satır azsa `None`; güvenilirlik `Fit::reliable`.
pub fn fit(env: &Envelope, lines: &[(u64, String)]) -> Option<Fit> {
    let spans = spans(lines);
    if spans.len() < 6 || env.v.len() < 100 {
        return None;
    }
    let mut p = Vec::with_capacity(env.v.len() + 1);
    p.push(0.0);
    for x in &env.v {
        p.push(p.last().unwrap() + *x as f64);
    }
    let sc = Scorer { v: &env.v, p, hop: env.hop, spans: &spans };

    // Kaba ızgara: hız %80–125, kayma ±40 sn.
    let rates: Vec<f64> = (0..=90).map(|i| 0.80 + i as f64 * 0.005).collect();
    let off_step = 2.0 * env.hop;
    let offs: Vec<f64> = (-((40.0 / off_step) as i64)..=(40.0 / off_step) as i64).map(|i| i as f64 * off_step).collect();
    let mut grid: Vec<(f64, f64, f64)> = Vec::with_capacity(rates.len() * offs.len());
    for &r in &rates {
        for &o in &offs {
            grid.push((sc.score(r, o), r, o));
        }
    }
    let scores: Vec<f32> = grid.iter().map(|g| g.0 as f32).collect();
    let med = median(&scores) as f64;
    let dev: Vec<f32> = scores.iter().map(|s| (*s as f64 - med).abs() as f32).collect();
    let sigma = (median(&dev) as f64 * 1.4826).max(1e-6);

    // En iyi adaylar; birbirinden belirgin farklı olanlar (satırların konumu 1 sn'den fazla
    // değişiyor) ayrı tepe sayılır.
    grid.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (first, last) = (spans[0].start, spans[spans.len() - 1].end);
    let mid = (first + last) / 2.0;
    let differs = |a: (f64, f64), b: (f64, f64)| [first, mid, last].iter().any(|l| ((l / a.0 - a.1) - (l / b.0 - b.1)).abs() > 1.0);
    let mut peaks: Vec<(f64, f64, f64)> = Vec::new();
    for g in &grid {
        if peaks.iter().all(|p| differs((p.1, p.2), (g.1, g.2))) {
            peaks.push(*g);
            if peaks.len() == 4 {
                break;
            }
        }
    }
    // İnce arama: hız 0,0005, kayma bir kare adımı.
    let refine = |(_, r0, o0): (f64, f64, f64)| {
        let mut best = (f64::MIN, r0, o0);
        for i in -12..=12 {
            let r = r0 + i as f64 * 0.0005;
            for j in -4..=4 {
                let o = o0 + j as f64 * env.hop;
                let s = sc.score(r, o);
                if s > best.0 {
                    best = (s, r, o);
                }
            }
        }
        best
    };
    let mut refined: Vec<(f64, f64, f64)> = peaks.into_iter().map(refine).collect();
    refined.sort_by(|a, b| b.0.total_cmp(&a.0));
    let best = refined[0];
    let second = refined.iter().skip(1).find(|g| differs((g.1, g.2), (best.1, best.2))).map_or(med, |g| g.0);
    Some(Fit {
        rate: ((best.1 * 10_000.0).round() / 10_000.0) as f32,
        // Arayüz modeli: söz = (konum + kayma) × hız; burada konum = söz / hız − o, yani kayma = o.
        offset_ms: (best.2 * 1000.0).round() as i64,
        z: ((best.0 - med) / sigma) as f32,
        margin: ((best.0 - second) / sigma) as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Basit tekrarlanabilir rastgele sayı (testler bağımlılıksız).
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
        fn gauss(&mut self) -> f64 {
            let (a, b) = (self.next().max(1e-12), self.next());
            (-2.0 * a.ln()).sqrt() * (2.0 * PI * b).cos()
        }
    }

    /// Rap'e benzer söz: girişte boşluk, iki nakarat, arada enstrümantal ara.
    fn song(rng: &mut Rng) -> Vec<(u64, String)> {
        let mut out = Vec::new();
        let mut t = 14.0;
        for section in 0..5 {
            let lines = if section % 2 == 0 { 12 } else { 6 };
            for _ in 0..lines {
                let len = 18 + (rng.next() * 30.0) as usize;
                out.push(((t * 1000.0) as u64, "x".repeat(len)));
                t += 2.0 + rng.next() * 1.6;
            }
            out.push(((t * 1000.0) as u64, String::new()));
            t += 4.0 + rng.next() * 8.0;
        }
        out
    }

    /// Söz aralıkları (gerçek eşleme ile) + gürültü + altyapı vuruşları.
    fn synth_envelope(lines: &[(u64, String)], rate: f64, off: f64, noise: f64, rng: &mut Rng) -> Envelope {
        let hop = HOP as f64 / TARGET_RATE;
        let dur = lines.last().unwrap().0 as f64 / 1000.0 / rate + 20.0;
        let frames = (dur / hop) as usize;
        let mut v = vec![0f32; frames];
        for sp in spans(lines) {
            let (s, e) = ((sp.start / rate - off) / hop, (sp.end / rate - off) / hop);
            for i in s.max(0.0) as usize..(e.max(0.0) as usize).min(frames) {
                v[i] += 1.2;
            }
        }
        for (i, x) in v.iter_mut().enumerate() {
            let beat = if (i as f64 * hop * 2.0).fract() < 0.1 { 0.8 } else { 0.0 };
            *x += (noise * rng.gauss() + beat) as f32;
        }
        Envelope { hop, v: normalize_plain(&v) }
    }

    fn normalize_plain(v: &[f32]) -> Vec<f32> {
        let m = median(v);
        let dev: Vec<f32> = v.iter().map(|x| (x - m).abs()).collect();
        let mad = median(&dev) * 1.4826;
        v.iter().map(|x| ((x - m) / mad).clamp(-2.5, 3.0)).collect()
    }

    #[test]
    fn fft_finds_sine_bin() {
        let fft = Fft::new(64);
        let mut re: Vec<f32> = (0..64).map(|i| (2.0 * PI * 5.0 * i as f64 / 64.0).sin() as f32).collect();
        let mut im = vec![0.0; 64];
        fft.run(&mut re, &mut im);
        let mag: Vec<f32> = (0..32).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()).collect();
        let peak = (0..32).max_by(|a, b| mag[*a].total_cmp(&mag[*b])).unwrap();
        assert_eq!(peak, 5);
        assert!((mag[5] - 32.0).abs() < 0.01, "genlik N/2: {}", mag[5]);
    }

    #[test]
    fn recovers_sped_up_rate_and_offset() {
        let mut rng = Rng(7);
        let lines = song(&mut rng);
        for (rate, off) in [(1.06, -2.4), (0.95, 3.1), (1.0, 0.0), (1.08, 6.0)] {
            let env = synth_envelope(&lines, rate, off, 0.9, &mut rng);
            let f = fit(&env, &lines).unwrap();
            assert!((f.rate as f64 - rate).abs() < 0.004, "hız {rate}: bulunan {f:?}");
            assert!((f.offset_ms as f64 / 1000.0 - off).abs() < 0.2, "kayma {off}: bulunan {f:?}");
            assert!(f.reliable(), "belirgin eşleme güvenilir sayılmalı: {f:?}");
        }
    }

    #[test]
    fn noise_is_not_reliable() {
        let mut rng = Rng(11);
        let lines = song(&mut rng);
        for seed in 0..3 {
            let mut r = Rng(100 + seed);
            let hop = HOP as f64 / TARGET_RATE;
            let v: Vec<f32> = (0..(200.0 / hop) as usize).map(|_| r.gauss() as f32).collect();
            let env = Envelope { hop, v: normalize_plain(&v) };
            let f = fit(&env, &lines).unwrap();
            assert!(!f.reliable(), "gürültüde eşleme uydurulmamalı: {f:?}");
        }
    }

    #[test]
    fn short_or_unsynced_lyrics_are_skipped() {
        let env = Envelope { hop: 0.023, v: vec![0.0; 5000] };
        let lines: Vec<(u64, String)> = (0..4).map(|i| (i * 3000, "satır".to_string())).collect();
        assert!(fit(&env, &lines).is_none());
    }

    /// Tekrarlayan altyapı (2 sn'lik döngü) silinir; tekrarlamayan "vokal" (değişen perdeli
    /// tonlar) yalnız 30–60 sn arasında: eğri orada belirgin yüksek olmalı.
    #[test]
    fn repeating_background_is_removed() {
        let sr = 22_050u32;
        let mut rng = Rng(5);
        let secs = 90.0;
        let n = (secs * sr as f64) as usize;
        let mut pcm = Vec::with_capacity(n * 2);
        let mut vocal_f = 300.0;
        let mut phase = 0.0f64;
        for i in 0..n {
            let t = i as f64 / sr as f64;
            let loop_t = t % 2.0;
            // Döngü: vuruşlar (0, 0,5, 1, 1,5 sn) ve bir akor; ortada ve geniş stereo.
            let hit = (-((loop_t % 0.5) * 40.0)).exp() * (2.0 * PI * 1800.0 * t).sin() * if (loop_t / 0.5) as i32 % 2 == 0 { 1.0 } else { 0.6 };
            let chord = 0.25 * ((2.0 * PI * 440.0 * t).sin() + (2.0 * PI * 660.0 * t).sin()) * if loop_t < 1.0 { 1.0 } else { 0.5 };
            let mut c = hit + 0.2 * rng.gauss() * 0.05;
            let wide = chord;
            if (30.0..60.0).contains(&t) {
                if i % (sr as usize / 5) == 0 {
                    vocal_f = 220.0 + rng.next() * 500.0;
                }
                phase += 2.0 * PI * vocal_f / sr as f64;
                let syll = ((t * 5.0).fract() * PI).sin();
                c += 0.5 * syll * (phase.sin() + 0.5 * (2.0 * phase).sin() + 0.3 * (3.0 * phase).sin());
            }
            pcm.push((c + wide) as f32 * 0.5);
            pcm.push((c - wide) as f32 * 0.5);
        }
        let env = envelope_from_pcm(pcm.into_iter(), sr, 2).unwrap();
        let mean = |a: f64, b: f64| {
            let (i, j) = ((a / env.hop) as usize, ((b / env.hop) as usize).min(env.v.len()));
            env.v[i..j].iter().map(|x| *x as f64).sum::<f64>() / (j - i) as f64
        };
        let (inside, before, after) = (mean(32.0, 58.0), mean(4.0, 28.0), mean(62.0, 88.0));
        assert!(inside > before + 1.0 && inside > after + 1.0, "vokal bölümü belirgin olmalı: içeride {inside:.2}, önce {before:.2}, sonra {after:.2}");
    }
}
