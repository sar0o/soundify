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
/// Bant profilindeki bant sayısı.
const BANDS: usize = 20;
/// Sesin dışına düşen satır anlarının değeri (z puanı cinsinden): eşleme parçanın dışına kaçmasın.
const OUTSIDE: f64 = -1.5;

/// Sesin vokal eğrisi: kare başına sağlam z puanı (medyan 0, ölçek ~1).
#[derive(Clone, Debug)]
pub struct Envelope {
    /// Kare adımı (sn).
    pub hop: f64,
    pub v: Vec<f32>,
    /// Kare başına ön plan bant profili (`BANDS` değer, ortalaması çıkarılmış, birim uzunlukta):
    /// aynı sözlü satırların (nakarat) sesi birbirine benzemeli.
    pub feat: Vec<f32>,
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
    /// Kendiliğinden (sormadan) uygulanacak kadar güvenilir mi. Eşikler gerçek SoundCloud
    /// kayıtlarında (özgün, %7 hızlı + boşluklu, %5 yavaş + kırpık sürümler) ölçüldü: bu eşiğin
    /// üstünde yanlış eşleme çıkmadı; kayma belirsiz kaldığında eşik altı kalır.
    pub fn reliable(&self) -> bool {
        self.z >= 4.0 && self.margin >= 1.4
    }

    /// Dokunuşlu eşleme (kayma kullanıcıdan) güvenilir mi: yalnız hız aranır, eşik daha düşük.
    pub fn reliable_anchored(&self) -> bool {
        self.z >= 3.0 && self.margin >= 0.75
    }

    /// Eşleme fark edilir bir değişiklik mi (değilse sözler zaten yerinde).
    pub fn is_identity(&self) -> bool {
        (self.rate - 1.0).abs() < 0.002 && self.offset_ms.abs() < 120
    }
}

/// Otomatik eşlemenin durumu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AutoState {
    Working,
    /// Güvenilir: uygulanır.
    Done(Fit),
    /// Bir eşleme bulundu ama emin değil: yalnız kullanıcı isterse.
    Unsure(Fit),
    /// Ses çözülemedi ya da zamanlı satır az.
    Failed,
}

/// Bir parçanın sözleri için eşleme sonucu: hangi sözlere (parmak izi), hangi dokunuşla.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Auto {
    pub fp: u64,
    /// Dokunuşlu istek: (çalma konumu, söz zamanı) ms.
    pub anchor: Option<(u64, u64)>,
    pub state: AutoState,
}

impl Auto {
    /// kv kaydı (yalnız dokunuşsuz, biten sonuçlar): "<fp>;<durum>;<hız>;<kayma>;<z>;<fark>".
    pub fn encode(&self) -> Option<String> {
        if self.anchor.is_some() {
            return None;
        }
        let (kind, f) = match self.state {
            AutoState::Done(f) => ("ok", Some(f)),
            AutoState::Unsure(f) => ("belirsiz", Some(f)),
            AutoState::Failed => ("yok", None),
            AutoState::Working => return None,
        };
        let f = f.unwrap_or(Fit { rate: 1.0, offset_ms: 0, z: 0.0, margin: 0.0 });
        Some(format!("{:x};{kind};{};{};{:.2};{:.2}", self.fp, f.rate, f.offset_ms, f.z, f.margin))
    }

    pub fn decode(s: &str) -> Option<Self> {
        let p: Vec<&str> = s.split(';').collect();
        let [fp, kind, rate, off, z, margin] = p[..] else { return None };
        let f = Fit { rate: rate.parse().ok()?, offset_ms: off.parse().ok()?, z: z.parse().ok()?, margin: margin.parse().ok()? };
        let state = match kind {
            "ok" => AutoState::Done(f),
            "belirsiz" => AutoState::Unsure(f),
            "yok" => AutoState::Failed,
            _ => return None,
        };
        Some(Self { fp: u64::from_str_radix(fp, 16).ok()?, anchor: None, state })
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
    let (fg, total, feat) = foreground(&stft.spec, frames, stft.bins(), hop);
    // Ses yüksekliğinden bağımsız: tekrar etmeyen kısmın payı (yumuşak sözlü giriş de vokal
    // sayılsın, davulun girişi sayılmasın). Sessizlikte pay anlamsız: taban eklenir.
    let floor = 0.1 * median(&total).max(1e-9);
    let share: Vec<f32> = fg.iter().zip(&total).map(|(f, t)| f / (t + floor)).collect();
    Some(Envelope { hop, v: normalize(&share, false), feat })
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
fn foreground(spec: &[f32], frames: usize, bins: usize, hop: f64) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let at = |t: usize, f: usize| spec[t * bins + f];
    let period = repeat_period(spec, frames, bins, hop);
    let total: Vec<f32> = (0..frames).map(|t| (0..bins).map(|f| at(t, f)).sum()).collect();
    // Bantlar: logaritmik aralıklı (insan kulağı gibi), her bant en az bir kutu.
    let band_of: Vec<usize> = (0..bins).map(|f| ((((f + 1) as f64).ln() / (bins as f64).ln()) * BANDS as f64).min(BANDS as f64 - 1.0) as usize).collect();
    let mut out = vec![0f32; frames];
    let mut feat = vec![0f32; frames * BANDS];
    let mut vals: Vec<f32> = Vec::with_capacity(16);
    let mut idx: Vec<usize> = Vec::with_capacity(16);
    for (t, o) in out.iter_mut().enumerate() {
        idx.clear();
        if let Some(p) = period {
            for k in -5i64..=5 {
                let j = t as f64 + k as f64 * p;
                if j >= 0.0 && (j.round() as usize) < frames {
                    idx.push(j.round() as usize);
                }
            }
        }
        let mut sum = 0.0;
        for f in 0..bins {
            let x = if idx.is_empty() {
                at(t, f)
            } else {
                vals.clear();
                vals.extend(idx.iter().map(|&j| at(j, f)));
                let mid = vals.len() / 2;
                let (_, med, _) = vals.select_nth_unstable_by(mid, f32::total_cmp);
                (at(t, f) - *med).max(0.0)
            };
            sum += x;
            feat[t * BANDS + band_of[f]] += x;
        }
        *o = sum;
    }
    (out, total, band_profiles(feat, frames))
}

/// Bant enerjilerini karşılaştırılabilir profillere çevir: zamanda yumuşat (küçük zamanlama
/// sapmaları benzerliği bozmasın), logaritmik sıkıştır, kare başına ortalamayı çıkar ve birim
/// uzunluğa getir. Sessiz kareler sıfır kalır.
fn band_profiles(raw: Vec<f32>, frames: usize) -> Vec<f32> {
    let nz: Vec<f32> = raw.iter().copied().filter(|x| *x > 0.0).collect();
    let scale = median(&nz).max(1e-9);
    let mut out = vec![0f32; raw.len()];
    let loud: Vec<f32> = (0..frames).map(|t| raw[t * BANDS..(t + 1) * BANDS].iter().sum()).collect();
    let quiet = 0.05 * median(&loud);
    for t in 0..frames {
        let (a, b) = (t.saturating_sub(2), (t + 3).min(frames));
        let mut v = [0f32; BANDS];
        for (k, x) in v.iter_mut().enumerate() {
            let m = (a..b).map(|j| raw[j * BANDS + k]).sum::<f32>() / (b - a) as f32;
            *x = (1.0 + m / scale).ln();
        }
        if loud[t] <= quiet {
            continue;
        }
        let mean = v.iter().sum::<f32>() / BANDS as f32;
        v.iter_mut().for_each(|x| *x -= mean);
        let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm > 1e-6 {
            for (k, x) in v.iter().enumerate() {
                out[t * BANDS + k] = x / norm;
            }
        }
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

/// Eğriyi (istenirse logaritmik) yumuşatılmış ve sağlam z puanlı hâle getir.
fn normalize(fg: &[f32], log: bool) -> Vec<f32> {
    let med = median(fg).max(1e-9);
    let v: Vec<f32> = if log { fg.iter().map(|x| (1.0 + x / med).ln()).collect() } else { fg.to_vec() };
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
    /// Satırın sözlerdeki sırası.
    line: usize,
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
        out.push(Span { line: i, start, end, entry });
    }
    out
}

/// Aynı sözlü satır çifti (nakarat tekrarı).
#[derive(Clone, Copy, Debug)]
struct Pair {
    a: Span,
    b: Span,
    /// Karşılaştırma süresi (sn).
    len: f64,
    /// Önceki / sonraki satırlar farklı: tekrarın sınırı; sınırın öte yanındaki ses benzememeli.
    pre: bool,
    post: bool,
}

/// Aynı sözlü satır çiftleri. Kısa ünlemler ("Yeah", "Oh-oh") atlanır: her seferinde başka
/// söylenir. Hızı aralarında çok zaman olan çiftler, kaymayı sınır çiftleri belirler; en fazla 32.
fn repeat_pairs(lines: &[(u64, String)], spans: &[Span]) -> Vec<Pair> {
    let key = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let keys: Vec<String> = spans.iter().map(|s| key(&lines[s.line].1)).collect();
    let mut out = Vec::new();
    for i in 0..spans.len() {
        if keys[i].chars().count() < 12 {
            continue;
        }
        for j in i + 1..spans.len() {
            let (a, b) = (spans[i], spans[j]);
            if keys[j] != keys[i] || b.start - a.start < 8.0 {
                continue;
            }
            let pre = i == 0 || keys[i - 1] != keys[j - 1];
            let post = j + 1 == spans.len() || keys[i + 1] != keys[j + 1];
            out.push(Pair { a, b, len: (a.end - a.start).min(b.end - b.start).min(3.5), pre, post });
        }
    }
    // Sınır çiftleri önce, sonra en uzak çiftler.
    out.sort_by(|x, y| (y.pre || y.post).cmp(&(x.pre || x.post)).then((y.b.start - y.a.start).total_cmp(&(x.b.start - x.a.start))));
    out.truncate(32);
    out
}

/// Bir eşlemenin puanı için önceden toplanmış eğri.
struct Scorer<'a> {
    v: &'a [f32],
    feat: &'a [f32],
    pairs: Vec<Pair>,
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

    /// İki konumdan başlayan `w` karelik pencerelerin ortalama benzerliği (kosinüs).
    fn sim(&self, ia: i64, ib: i64, w: i64) -> Option<f32> {
        let t = self.v.len() as i64;
        if ia < 0 || ib < 0 || ia + w >= t || ib + w >= t || w <= 0 {
            return None;
        }
        let (mut dot, mut n) = (0.0f32, 0);
        for k in (0..w).step_by(3) {
            let (fa, fb) = (((ia + k) as usize) * BANDS, ((ib + k) as usize) * BANDS);
            dot += self.feat[fa..fa + BANDS].iter().zip(&self.feat[fb..fb + BANDS]).map(|(x, y)| x * y).sum::<f32>();
            n += 1;
        }
        Some(dot / n.max(1) as f32)
    }

    /// Nakarat tekrarlarının sesi benzer olmalı; tekrarın sınırının öte yanı benzememeli
    /// (kayma yanlışsa pencere sınırı aşar).
    fn repeat(&self, rate: f64, off: f64) -> f64 {
        if self.pairs.is_empty() {
            return 0.0;
        }
        let frame = |x: f64| ((x / rate - off) / self.hop).round() as i64;
        let edge = (1.5 / self.hop) as i64;
        let mut sum = 0.0;
        for p in &self.pairs {
            let (ia, ib) = (frame(p.a.start), frame(p.b.start));
            let w = (p.len / self.hop) as i64;
            let Some(inside) = self.sim(ia, ib, w) else { continue };
            let mut v = inside as f64;
            if p.pre {
                v -= 0.5 * self.sim(ia - edge, ib - edge, edge).unwrap_or(0.0) as f64;
            }
            if p.post {
                let (ea, eb) = (frame(p.a.end), frame(p.b.end));
                v -= 0.5 * self.sim(ea, eb, edge).unwrap_or(0.0) as f64;
            }
            sum += v;
        }
        sum / self.pairs.len() as f64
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

/// Verilen eşlemenin puanı (`fit` ile aynı ölçek, z'siz): mevcut eşlemeyi en iyiyle kıyaslamak için.
pub fn score(env: &Envelope, lines: &[(u64, String)], rate: f32, offset_ms: i64) -> Option<f64> {
    let spans = spans(lines);
    if spans.is_empty() || env.v.is_empty() {
        return None;
    }
    let mut p = Vec::with_capacity(env.v.len() + 1);
    p.push(0.0);
    for x in &env.v {
        p.push(p.last().unwrap() + *x as f64);
    }
    let sc = Scorer { v: &env.v, feat: &env.feat, pairs: Vec::new(), p, hop: env.hop, spans: &spans };
    Some(sc.score(rate as f64, offset_ms as f64 / 1000.0))
}

/// Kullanıcı bir satırın ne zaman söylendiğini gösterdi (`anchor` = (çalma konumu, söz zamanı),
/// ms): kayma o noktadan geçmeli, yalnız hız (ve dokunuş gecikmesi kadar kayma) aranır. Tek
/// dokunuşla bütün parçanın kayması düzelsin diye.
pub fn fit_anchored(env: &Envelope, lines: &[(u64, String)], span_ms: u64, anchor: (u64, u64)) -> Option<Fit> {
    let spans = spans(lines);
    if spans.len() < 6 || env.v.len() < 100 {
        return None;
    }
    let mut p = Vec::with_capacity(env.v.len() + 1);
    p.push(0.0);
    for x in &env.v {
        p.push(p.last().unwrap() + *x as f64);
    }
    let pairs = if env.feat.len() == env.v.len() * BANDS { repeat_pairs(lines, &spans) } else { Vec::new() };
    let sc = Scorer { v: &env.v, feat: &env.feat, pairs, p, hop: env.hop, spans: &spans };
    let audio = env.v.len() as f64 * env.hop;
    let span = span_ms as f64 / 1000.0;
    let (pa, la) = (anchor.0 as f64 / 1000.0, anchor.1 as f64 / 1000.0);
    // Geniş hız aralığı (dokunuş kaymayı sabitlediği için yanlış tepe az): %80–125, süre oranı
    // biliniyorsa onun çevresi sık.
    let mut rates: Vec<f64> = (0..=450).map(|i| 0.80 + i as f64 * 0.001).collect();
    if let Some(r) = (span > 30.0).then(|| span / audio).filter(|r| (0.62..1.6).contains(r) && !(0.80..=1.25).contains(r)) {
        rates.extend((-25..=25).map(|i| r + i as f64 * 0.001));
    }
    let mut grid: Vec<(f64, f64, f64, f64)> = Vec::new();
    for &r in &rates {
        for j in -6..=6 {
            // söz = (konum + kayma) × hız → kayma = söz / hız − konum (± dokunuş belirsizliği).
            let o = la / r - pa + j as f64 * 0.05;
            grid.push((sc.score(r, o), sc.repeat(r, o), r, o));
        }
    }
    let robust = |v: Vec<f32>| {
        let m = median(&v) as f64;
        let dev: Vec<f32> = v.iter().map(|x| (*x as f64 - m).abs() as f32).collect();
        (m, (median(&dev) as f64 * 1.4826).max(1e-6))
    };
    let (ma, sa) = robust(grid.iter().map(|g| g.0 as f32).collect());
    let (mr, sr) = robust(grid.iter().map(|g| g.1 as f32).collect());
    let use_rep = sc.pairs.len() >= 2;
    let total = |act: f64, rep: f64| (act - ma) / sa + if use_rep { (rep - mr) / sr } else { 0.0 };
    let cand: Vec<(f64, f64, f64)> = grid.iter().map(|g| (total(g.0, g.1), g.2, g.3)).collect();
    let (med, sigma) = robust(cand.iter().map(|c| c.0 as f32).collect());
    let best = *cand.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    // Belirgin farklı (hızı %1'den fazla ayrı) en iyi ikinci.
    let second = cand.iter().filter(|c| (c.1 - best.1).abs() > 0.01).map(|c| c.0).fold(med, f64::max);
    Some(Fit {
        rate: ((best.1 * 10_000.0).round() / 10_000.0) as f32,
        offset_ms: (best.2 * 1000.0).round() as i64,
        z: ((best.0 - med) / sigma) as f32,
        margin: ((best.0 - second) / sigma) as f32,
    })
}

/// Sözleri vokal eğrisine eşle. `span_ms` sözlerin ait olduğu kaydın süresi (0: bilinmiyor):
/// biliniyorsa hız iki varsayımla sınırlanır: aynı hız (giriş/bitiş farklı) ya da süreler oranı
/// (hızlandırılmış/yavaşlatılmış yükleme). Zamanlı satır azsa `None`; güvenilirlik `Fit::reliable`.
pub fn fit(env: &Envelope, lines: &[(u64, String)], span_ms: u64) -> Option<Fit> {
    let spans = spans(lines);
    if spans.len() < 6 || env.v.len() < 100 {
        return None;
    }
    let mut p = Vec::with_capacity(env.v.len() + 1);
    p.push(0.0);
    for x in &env.v {
        p.push(p.last().unwrap() + *x as f64);
    }
    let pairs = if env.feat.len() == env.v.len() * BANDS { repeat_pairs(lines, &spans) } else { Vec::new() };
    let sc = Scorer { v: &env.v, feat: &env.feat, pairs, p, hop: env.hop, spans: &spans };

    let audio = env.v.len() as f64 * env.hop;
    let span = span_ms as f64 / 1000.0;
    let by_len = (span > 30.0).then(|| span / audio).filter(|r| (0.62..1.6).contains(r));
    let (rates, off_lim): (Vec<f64>, f64) = match by_len {
        Some(r) => {
            // Aynı hız: ±%1,2. Süre oranı: ±%2,5 (baştaki/sondaki birkaç saniyelik fark oranı kaydırır).
            let mut rates: Vec<f64> = (-12..=12).map(|i| 1.0 + i as f64 * 0.001).collect();
            if (r - 1.0).abs() > 0.012 {
                rates.extend((-25..=25).map(|i| r + i as f64 * 0.001).filter(|x| (x - 1.0).abs() > 0.0125));
            }
            (rates, (8.0 + (span - audio).abs()).min(40.0))
        }
        // Süre bilinmiyor: geniş arama (hız %80–125, kayma ±40 sn).
        None => ((0..=90).map(|i| 0.80 + i as f64 * 0.005).collect(), 40.0),
    };
    let off_step = 4.0 * env.hop;
    let offs: Vec<f64> = (-((off_lim / off_step) as i64)..=(off_lim / off_step) as i64).map(|i| i as f64 * off_step).collect();
    // (etkinlik, tekrar, hız, kayma)
    let mut grid: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(rates.len() * offs.len());
    for &r in &rates {
        for &o in &offs {
            grid.push((sc.score(r, o), sc.repeat(r, o), r, o));
        }
    }
    // İki ölçü kendi dağılımlarına göre ölçeklenip toplanır.
    let robust = |v: Vec<f32>| {
        let m = median(&v) as f64;
        let dev: Vec<f32> = v.iter().map(|x| (*x as f64 - m).abs() as f32).collect();
        (m, (median(&dev) as f64 * 1.4826).max(1e-6))
    };
    let (ma, sa) = robust(grid.iter().map(|g| g.0 as f32).collect());
    let (mr, sr) = robust(grid.iter().map(|g| g.1 as f32).collect());
    let use_rep = sc.pairs.len() >= 2;
    let total = |act: f64, rep: f64| (act - ma) / sa + if use_rep { (rep - mr) / sr } else { 0.0 };
    let mut cand: Vec<(f64, f64, f64)> = grid.iter().map(|g| (total(g.0, g.1), g.2, g.3)).collect();
    let (med, sigma) = robust(cand.iter().map(|c| c.0 as f32).collect());

    // En iyi adaylar; birbirinden belirgin farklı olanlar (satırların konumu 1 sn'den fazla
    // değişiyor) ayrı tepe sayılır.
    cand.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (first, last) = (spans[0].start, spans[spans.len() - 1].end);
    let mid = (first + last) / 2.0;
    let differs = |a: (f64, f64), b: (f64, f64)| [first, mid, last].iter().any(|l| ((l / a.0 - a.1) - (l / b.0 - b.1)).abs() > 1.0);
    let mut peaks: Vec<(f64, f64, f64)> = Vec::new();
    for g in &cand {
        if peaks.iter().all(|p| differs((p.1, p.2), (g.1, g.2))) {
            peaks.push(*g);
            if peaks.len() == 4 {
                break;
            }
        }
    }
    // İnce arama: hız 0,0002, kayma bir kare adımı.
    let refine = |(_, r0, o0): (f64, f64, f64)| {
        let mut best = (f64::MIN, r0, o0);
        for i in -6..=6 {
            let r = r0 + i as f64 * 0.0002;
            for j in -3..=3 {
                let o = o0 + j as f64 * env.hop;
                let s = total(sc.score(r, o), sc.repeat(r, o));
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

/// Zamansız sözleri sese yay (elle eşleme yokken "sesten zamanla"): vokalin duyulduğu bölgeler
/// bulunur, satırlar uzunluklarıyla orantılı olarak bu bölgelere dağıtılır ve satır başı
/// yakındaki bir vokal başlangıcına oturur. Yaklaşık: satırın uzunluğu söylenişiyle orantılı
/// varsayılır; kullanıcı sonra satıra tıklayarak düzeltebilir. Vokal çok azsa `None`.
pub fn spread(env: &Envelope, lines: &[String]) -> Option<Vec<u64>> {
    let n = env.v.len();
    if n == 0 || lines.is_empty() || env.hop <= 0.0 {
        return None;
    }
    let frames = |sec: f64| ((sec / env.hop).round() as usize).max(1);
    // ~0,4 sn hareketli ortalama: hece aralarındaki çukurlar bölgeyi bölmesin.
    let w = frames(0.4);
    let mut acc = vec![0f64; n + 1];
    for (i, x) in env.v.iter().enumerate() {
        acc[i + 1] = acc[i] + *x as f64;
    }
    let sm: Vec<f64> = (0..n).map(|i| {
        let (a, b) = (i.saturating_sub(w / 2), (i + w / 2 + 1).min(n));
        (acc[b] - acc[a]) / (b - a) as f64
    }).collect();
    let mut sorted = sm.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let (lo, hi) = (sorted[n * 35 / 100], sorted[(n * 90 / 100).min(n - 1)]);
    if hi - lo <= 1e-9 {
        return None;
    }
    let th = lo + 0.35 * (hi - lo);
    let mut active: Vec<bool> = sm.iter().map(|x| *x > th).collect();
    // Kısa boşluklar (nefes) doldurulur, kısa parlamalar (davul, efekt) atılır.
    let runs = |a: &[bool], want: bool| -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < a.len() {
            if a[i] == want {
                let s = i;
                while i < a.len() && a[i] == want {
                    i += 1;
                }
                out.push((s, i));
            } else {
                i += 1;
            }
        }
        out
    };
    for (s, e) in runs(&active, false) {
        if s > 0 && e < n && e - s < frames(0.6) {
            active[s..e].fill(true);
        }
    }
    for (s, e) in runs(&active, true) {
        if e - s < frames(0.8) {
            active[s..e].fill(false);
        }
    }
    let starts: Vec<usize> = runs(&active, true).into_iter().map(|(s, _)| s).collect();
    let act: Vec<usize> = (0..n).filter(|&i| active[i]).collect();
    if (act.len() as f64) * env.hop < 15.0 {
        return None;
    }
    let weights: Vec<f64> = lines
        .iter()
        .map(|l| match l.chars().filter(|c| c.is_alphanumeric()).count() {
            0 => 0.0,
            c => (c as f64).max(8.0),
        })
        .collect();
    let total: f64 = weights.iter().sum();
    if total <= 0.0 {
        return None;
    }
    let snap = frames(1.5);
    let (mut done, mut last, mut out) = (0.0, 0u64, Vec::with_capacity(lines.len()));
    for wt in weights {
        let k = ((done / total) * act.len() as f64).floor() as usize;
        let mut f = act[k.min(act.len() - 1)];
        if let Some(&s) = starts.iter().filter(|&&s| s.abs_diff(f) <= snap).min_by_key(|&&s| s.abs_diff(f)) {
            f = s;
        }
        let ms = ((f as f64 * env.hop * 1000.0) as u64).max(last);
        out.push(ms);
        last = ms;
        done += wt;
    }
    Some(out)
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
            for x in v.iter_mut().take((e.max(0.0) as usize).min(frames)).skip(s.max(0.0) as usize) {
                *x += 1.2;
            }
        }
        for (i, x) in v.iter_mut().enumerate() {
            let beat = if (i as f64 * hop * 2.0).fract() < 0.1 { 0.8 } else { 0.0 };
            *x += (noise * rng.gauss() + beat) as f32;
        }
        Envelope { hop, v: normalize_plain(&v), feat: Vec::new() }
    }

    fn normalize_plain(v: &[f32]) -> Vec<f32> {
        let m = median(v);
        let dev: Vec<f32> = v.iter().map(|x| (x - m).abs()).collect();
        let mad = median(&dev) * 1.4826;
        v.iter().map(|x| ((x - m) / mad).clamp(-2.5, 3.0)).collect()
    }

    #[test]
    fn spread_places_lines_at_vocal_phrases() {
        // 0,05 sn kareler: 10 sn sessiz giriş, sonra 8 sn'lik dört vokal öbeği (2 sn ara).
        let hop = 0.05;
        let mut v = vec![0.0f32; (10.0 / hop) as usize];
        for _ in 0..4 {
            v.extend(std::iter::repeat_n(1.0, (8.0 / hop) as usize));
            v.extend(std::iter::repeat_n(0.0, (2.0 / hop) as usize));
        }
        let env = Envelope { hop, v, feat: Vec::new() };
        let lines: Vec<String> = ["birinci satır burada söyleniyor", "ikinci satır da aynı uzunlukta", "", "üçüncü satır gelir ve devam eder", "dördüncü satır en sonda biter"].iter().map(|s| s.to_string()).collect();
        let t = spread(&env, &lines).expect("vokal var");
        assert_eq!(t.len(), lines.len());
        // Her satır kendi öbeğinin başına (10, 20, 30, 40 sn) yakın oturur; boş satır sonrakiyle.
        for (got, want) in [(t[0], 10_000), (t[1], 20_000), (t[3], 30_000), (t[4], 40_000)] {
            assert!(got.abs_diff(want) <= 1_500, "{got} ≈ {want}: {t:?}");
        }
        assert!(t.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn spread_gives_up_without_vocals() {
        let env = Envelope { hop: 0.05, v: vec![0.0; 2000], feat: Vec::new() };
        assert!(spread(&env, &["bir".into(), "iki".into()]).is_none());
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
            let f = fit(&env, &lines, 0).unwrap();
            assert!((f.rate as f64 - rate).abs() < 0.004, "hız {rate}: bulunan {f:?}");
            assert!((f.offset_ms as f64 / 1000.0 - off).abs() < 0.2, "kayma {off}: bulunan {f:?}");
            assert!(f.reliable(), "belirgin eşleme güvenilir sayılmalı: {f:?}");
        }
    }

    #[test]
    fn one_tap_finds_rate() {
        let mut rng = Rng(21);
        let lines = song(&mut rng);
        let (rate, off) = (1.065, -1.8);
        let env = synth_envelope(&lines, rate, off, 1.1, &mut rng);
        // 6. satırın gerçek anında (220 ms gecikmeyle) dokunuldu.
        let la = lines[5].0;
        let pa = ((la as f64 / 1000.0 / rate - off) * 1000.0) as u64 + 220;
        let f = fit_anchored(&env, &lines, 0, (pa, la)).unwrap();
        assert!((f.rate as f64 - rate).abs() < 0.004, "{f:?}");
        assert!((f.offset_ms as f64 / 1000.0 - off).abs() < 0.35, "{f:?}");
        assert!(f.reliable_anchored(), "{f:?}");
    }

    #[test]
    fn auto_result_roundtrips() {
        let f = Fit { rate: 1.062, offset_ms: -2410, z: 5.5, margin: 2.25 };
        for state in [AutoState::Done(f), AutoState::Unsure(f), AutoState::Failed] {
            let a = Auto { fp: 0xdead_beef_1234, anchor: None, state };
            let back = Auto::decode(&a.encode().unwrap()).unwrap();
            assert_eq!(back.fp, a.fp);
            match (back.state, state) {
                (AutoState::Done(b), AutoState::Done(f)) | (AutoState::Unsure(b), AutoState::Unsure(f)) => {
                    assert_eq!((b.rate, b.offset_ms), (f.rate, f.offset_ms));
                }
                (AutoState::Failed, AutoState::Failed) => {}
                other => panic!("{other:?}"),
            }
        }
        assert!(Auto { fp: 1, anchor: Some((1, 2)), state: AutoState::Done(f) }.encode().is_none(), "dokunuşlu sonuç kaydedilmez");
        assert!(Auto::decode("bozuk").is_none());
    }

    #[test]
    fn noise_is_not_reliable() {
        let mut rng = Rng(11);
        let lines = song(&mut rng);
        for seed in 0..3 {
            let mut r = Rng(100 + seed);
            let hop = HOP as f64 / TARGET_RATE;
            let v: Vec<f32> = (0..(200.0 / hop) as usize).map(|_| r.gauss() as f32).collect();
            let env = Envelope { hop, v: normalize_plain(&v), feat: Vec::new() };
            let f = fit(&env, &lines, 0).unwrap();
            assert!(!f.reliable(), "gürültüde eşleme uydurulmamalı: {f:?}");
        }
    }

    #[test]
    fn short_or_unsynced_lyrics_are_skipped() {
        let env = Envelope { hop: 0.023, v: vec![0.0; 5000], feat: Vec::new() };
        let lines: Vec<(u64, String)> = (0..4).map(|i| (i * 3000, "satır".to_string())).collect();
        assert!(fit(&env, &lines, 0).is_none());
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
