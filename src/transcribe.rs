//! Sesten söz: whisper.cpp ile şarkının sesinden kelime zamanlı yazı.
//!
//! İki iş için:
//!
//! 1. Sözü hiçbir kaynakta olmayan parçalar (SoundCloud'daki sızıntıların çoğu): sözler sesten
//!    yazılır, kelime kelime zamanlı (`transcript_lyrics`). Yaklaşık: rap ve efektli vokalde
//!    hatalar olur, arayüz bunu söyler.
//! 2. Sözleri sese eşleme: bulunan sözlerin kelimeleri duyulan kelimelerle hizalanır (`align`).
//!    Ses yüksekliği desenine bakan eşlemeden (`lyralign`) çok daha güvenilir; zamansız sözler
//!    de zamanlanır.
//!
//! İsteğe bağlı eklenti: whisper.cpp ana uygulamada yok (boyut, bellek). Kullanıcı isterse
//! yardımcı program (`soundify-sesten`, imzalı özet listesiyle doğrulanır) ve model
//! (`large-v3-turbo`, 5 bit, 574 MB, SHA-256 denetlenir) iner. Dinlerken yazıya dökme yardımcı
//! programda yapılır: modelin ~1 GB'ı uygulamanın değil onun belleğinde, iş bitince bırakılır.
//! macOS'ta Metal ile (ekran kartında), Windows'ta işlemcide (düşük öncelikle: oyun gibi önde
//! çalışanı yavaşlatmasın); diğer sistemlerde `available()` yanlış.

use std::{
    io::Cursor,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::{Result, anyhow, bail};

use crate::lyrics::tokens;

/// Kullanılan model: whisper.cpp'nin Hugging Face deposundaki dosya, boyu ve SHA-256 özeti.
pub struct Model {
    pub file: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// Büyük model: sözü hiçbir yerde olmayan parçaları yazmak için (isteğe bağlı, ~1 GB bellek).
pub const MODEL: Model = Model { file: "ggml-large-v3-turbo-q5_0.bin", size: 574_041_195, sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2" };

/// Hafif model: bilinen sözleri sese eşlemek (pencere pencere sözlerle yönlendirilir), yanlış sözü
/// yakalamak, gerekirse yaklaşık yazmak. Ölçüm (3 şarkı, yönlendirmeli): satırların büyük modelle
/// aynı oranda 0,7 sn içinde oturuyor (85/114, 77/89), ~400 MB bellek, 190 MB.
pub const LIGHT: Model = Model { file: "ggml-small-q5_1.bin", size: 190_085_487, sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb" };

const MODEL_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/";

/// Bu derlemede sesten söz var mı: yalnız "SestenSoz" sürümünde (`sesten` özelliği). Varsayılan
/// sürümde ayarı, düğmeleri ve eklentisi yok; arka planda da hiçbir şey çalışmaz.
pub const fn available() -> bool {
    cfg!(all(feature = "sesten", any(target_os = "macos", windows, all(target_os = "ios", feature = "sesten-soz"))))
}

fn dir() -> PathBuf {
    std::env::var_os("SOUNDIFY_WHISPER_DIR").map(PathBuf::from).or_else(|| dirs::cache_dir().map(|d| d.join("soundify").join("whisper"))).unwrap_or_else(|| crate::config_dir().join("whisper"))
}

/// Modelin dosyası.
pub fn file_of(m: &Model) -> PathBuf {
    dir().join(m.file)
}

/// Büyük modelin dosyası.
pub fn model_path() -> PathBuf {
    file_of(&MODEL)
}

/// Model inmiş mi (boyu tutuyor mu; özet indirmede denetlendi).
pub fn has(m: &Model) -> bool {
    std::fs::metadata(file_of(m)).is_ok_and(|f| f.len() == m.size)
}

pub fn model_ready() -> bool {
    has(&MODEL)
}

/// Modeli indir: `.part` dosyasına, sonunda özet tutarsa yerine taşınır. `progress(inen, toplam)`.
pub async fn download_model(http: &reqwest::Client, m: &Model, mut progress: impl FnMut(u64, u64) + Send, cancel: Arc<AtomicBool>) -> Result<()> {
    use sha2::Digest;
    use std::io::Write;
    let path = file_of(m);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = path.with_extension("bin.part");
    let mut resp = http.get(format!("{MODEL_URL}{}", m.file)).timeout(std::time::Duration::from_secs(3600)).send().await?.error_for_status()?;
    let mut file = std::fs::File::create(&part)?;
    let mut hash = sha2::Sha256::new();
    let mut got = 0u64;
    while let Some(chunk) = resp.chunk().await? {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = std::fs::remove_file(&part);
            bail!("iptal");
        }
        file.write_all(&chunk)?;
        hash.update(&chunk);
        got += chunk.len() as u64;
        progress(got, m.size);
    }
    file.flush()?;
    drop(file);
    let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if digest != m.sha256 || got != m.size {
        let _ = std::fs::remove_file(&part);
        bail!("model dosyası bozuk indi (özet tutmuyor)");
    }
    std::fs::rename(&part, &path)?;
    Ok(())
}

/// Whisper'ın istediği ses: 16 kHz tek kanal.
pub const RATE: u32 = 16_000;

/// SoundCloud verisini (HLS parçalı MP4/AAC) çözüp 16 kHz tek kanala indir.
pub fn pcm16k(data: &[u8]) -> Option<Vec<f32>> {
    use rodio::Source;
    let dec = rodio::Decoder::builder().with_data(Cursor::new(data.to_vec())).with_byte_len(data.len() as u64).with_hint("mp4").with_seekable(false).build().ok()?;
    let (rate, ch) = (dec.sample_rate(), dec.channels().max(1) as usize);
    let mut mono = Vec::new();
    let mut acc = 0f32;
    for (i, s) in dec.enumerate() {
        acc += s;
        if i % ch == ch - 1 {
            mono.push(acc / ch as f32);
            acc = 0.0;
        }
    }
    (!mono.is_empty()).then(|| resample(&mono, rate, RATE))
}

/// Pencereli sinc ile örnek hızı dönüştürme (aşağı örneklemede kesim yeni hızın yarısının biraz
/// altında: katlanma olmasın).
pub fn resample(x: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to {
        return x.to_vec();
    }
    const TAPS: i64 = 24;
    let step = from as f64 / to as f64;
    let fc = 0.92 * (to as f64 / from as f64).min(1.0);
    let n = (x.len() as f64 / step) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 * step;
        let c = t.floor() as i64;
        let mut acc = 0f64;
        let mut wsum = 0f64;
        for k in (c - TAPS + 1)..=(c + TAPS) {
            let Some(&v) = usize::try_from(k).ok().and_then(|k| x.get(k)) else { continue };
            let d = t - k as f64;
            let sinc = if d.abs() < 1e-9 { 1.0 } else { (std::f64::consts::PI * fc * d).sin() / (std::f64::consts::PI * fc * d) };
            let w = 0.5 + 0.5 * (std::f64::consts::PI * d / TAPS as f64).cos();
            let h = fc * sinc * w;
            acc += v as f64 * h;
            wsum += h;
        }
        out.push(if wsum.abs() > 1e-9 { (acc / wsum) as f32 } else { 0.0 });
    }
    out
}

/// Duyulan bir kelime.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Word {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    /// Modelin kelimeden emin olma ortalaması (0..1).
    pub p: f32,
}

/// Bir parçanın yazıya dökümü.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Transcript {
    pub lang: String,
    pub words: Vec<Word>,
    /// Bilinen sözlerle yönlendirilerek dinlendi (eşleme için; sözleri yazmaya büyük modelin
    /// yönlendirmesiz dökümü daha iyi).
    #[serde(default)]
    pub guided: bool,
}

#[cfg(all(any(target_os = "macos", target_os = "ios", windows), feature = "sesten-soz"))]
/// Whisper'ın şarkı arasında uydurduğu bilinen kalıplar (altyazı imzaları, "izlediğiniz için").
const HALLUCINATIONS: &[&str] = &["thank you for watching", "thanks for watching", "subtitles by", "altyazı", "abone ol", "amara.org", "please subscribe", "transcribed by", "copyright", "www."];

/// Dinlemeye yol gösteren bilinen sözler: her pencereye o anda beklenen satırlar ipucu olarak
/// verilir (küçük modeller sözü bilince çok daha iyi duyuyor; ölçüldü).
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Guide {
    pub lines: Vec<(u64, String)>,
    /// Satır zamanları var (yoksa satırlar şarkıya eşit yayılmış sayılır).
    pub synced: bool,
}

/// İkinci derece Butterworth yüksek geçiren (16 kHz).
#[cfg_attr(not(feature = "sesten-soz"), allow(dead_code))]
fn highpass(x: &[f32], fc: f32) -> Vec<f32> {
    let w = 2.0 * std::f32::consts::PI * fc / RATE as f32;
    let (cw, sw) = (w.cos(), w.sin());
    let alpha = sw / std::f32::consts::SQRT_2;
    let a0 = 1.0 + alpha;
    let (b0, b1, b2) = ((1.0 + cw) / 2.0 / a0, -(1.0 + cw) / a0, (1.0 + cw) / 2.0 / a0);
    let (a1, a2) = (-2.0 * cw / a0, (1.0 - alpha) / a0);
    let (mut x1, mut x2, mut y1, mut y2) = (0f32, 0f32, 0f32, 0f32);
    x.iter()
        .map(|&v| {
            let y = b0 * v + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
            (x2, x1, y2, y1) = (x1, v, y1, y);
            y
        })
        .collect()
}

/// Pencere boyu: whisper'ın kendi çözüm penceresi.
#[cfg_attr(not(feature = "sesten-soz"), allow(dead_code))]
const WINDOW_MS: u64 = 30_000;
/// Yönlendirmeli eşlemede pencerelerin örtüşmesi: sınırda kesilen sözcük öbür pencerenin
/// ortasında duyulur; her sözcük kendi penceresinin orta bölgesinden alınır.
#[cfg_attr(not(feature = "sesten-soz"), allow(dead_code))]
const OVERLAP_MS: u64 = 10_000;

impl Guide {
    /// `[from, to)` aralığında beklenen satırların sözcükleri (en çok ~70 sözcük; ipucu sınırı).
    /// Zamanlar kayık olabilir: pencerenin biraz öncesi ve sonrası da alınır.
    #[cfg_attr(not(feature = "sesten-soz"), allow(dead_code))]
    fn hint(&self, from: u64, to: u64, total: u64) -> String {
        let n = self.lines.len().max(1) as u64;
        let at = |i: usize, t: u64| if self.synced { t } else { total / 20 + (i as u64) * (total * 9 / 10) / n };
        let (lo, hi) = (from.saturating_sub(12_000), to + 4_000);
        let words: Vec<&str> = self.lines.iter().enumerate().filter(|(i, (t, _))| (lo..hi).contains(&at(*i, *t))).flat_map(|(_, (_, l))| l.split_whitespace()).collect();
        words[words.len().saturating_sub(70)..].join(" ")
    }
}

/// Çağıran iş parçacığını "yardımcı iş" (utility QoS) önceliğine indir: macOS ve iOS işlemci ve
/// GPU'da önce arayüzü çalıştırır, söz yazımı biraz uzar ama kare hızı düşmez.
pub fn lower_priority() {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    // SAFETY: yalnız çağıran iş parçacığının önceliği değişir.
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0);
    }
}

/// Sesi yazıya dök (uzun sürer; yalnız yardımcı programda derlenir). `progress` 0..100.
/// `guide` verilirse şarkı 30 sn'lik pencerelerle, her pencereye beklenen sözler ipucu verilerek
/// dinlenir (bilinen sözleri sese eşlemek için; küçük modellerle).
#[cfg(all(any(target_os = "macos", target_os = "ios", windows), feature = "sesten-soz"))]
pub fn transcribe(path: &std::path::Path, pcm: &[f32], guide: Option<&Guide>, mut progress: impl FnMut(i32) + 'static, cancel: Arc<AtomicBool>) -> Result<Transcript> {
    use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};
    if !path.is_file() {
        bail!("model inmemiş");
    }
    // Arayüz önce gelsin: bu iş parçacığı (ve whisper'ın açtığı, önceliği ondan alan işçi
    // iş parçacıkları) "yardımcı iş" önceliğinde. Aynı öncelikte koşunca GPU'yu ve çekirdekleri
    // arayüzle paylaşıyor, söz yazılırken kare hızı çöküyordu.
    lower_priority();
    // whisper.cpp'nin kendi günlüğü uygulamanın günlüğüne düşmesin.
    whisper_rs::install_logging_hooks();
    // Yönlendirmeli eşlemede (ölçüldü, small: 0,7 sn içinde oturan satır 181→210/250; büyük model
    // 194): kelime zamanları çapraz dikkatten (DTW), pencereler 10 sn örtüşür, 150 Hz altı (808,
    // davul) kesilir. Yönlendirmesiz yazımda (büyük model) eskisi gibi.
    let guided = guide.is_some();
    let mut cparams = WhisperContextParameters::default();
    if guided {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let preset = if name.contains("turbo") {
            whisper_rs::DtwModelPreset::LargeV3Turbo
        } else if name.contains("small") {
            whisper_rs::DtwModelPreset::Small
        } else if name.contains("base") {
            whisper_rs::DtwModelPreset::Base
        } else {
            whisper_rs::DtwModelPreset::Tiny
        };
        cparams.dtw_parameters(whisper_rs::DtwParameters { mode: whisper_rs::DtwMode::ModelPreset { model_preset: preset }, ..Default::default() });
    } else {
        // Yönlendirmesiz yazımda kelime zamanları DTW'siz: hızlı dikkat (flash attention) açılabilir.
        cparams.flash_attn(true);
    }
    let ctx = WhisperContext::new_with_params(path.to_str().ok_or_else(|| anyhow!("model yolu"))?, cparams).map_err(|e| anyhow!("model açılamadı: {e}"))?;
    let mut state = ctx.create_state().map_err(|e| anyhow!("{e}"))?;
    let total = pcm.len() as u64 * 1000 / RATE as u64;
    let filtered;
    let pcm = if guided {
        filtered = highpass(pcm, 150.0);
        &filtered[..]
    } else {
        pcm
    };
    let overlap = if guided { OVERLAP_MS } else { 0 };
    let step = WINDOW_MS - overlap;
    // Pencereler: ipucusuz tek geçiş (whisper kendisi pencereler), ipucuyla 30 sn'lik dilimler.
    let windows: Vec<(u64, u64)> = match guide {
        None => vec![(0, total)],
        Some(_) => (0..total.div_ceil(step)).map(|i| (i * step, total.saturating_sub(i * step).min(WINDOW_MS))).filter(|w| w.1 >= 1_000).collect(),
    };
    let n = windows.len().max(1) as i32;
    let progress = std::rc::Rc::new(std::cell::RefCell::new(move |p: i32| progress(p)));
    let mut lang = String::new();
    let mut words: Vec<Word> = Vec::new();
    let eot = ctx.token_eot();
    for (wi, &(start, dur)) in windows.iter().enumerate() {
        // Açgözlü kod çözme: ışın aramasıyla (5) aynı isabet (ölçüldü), yarı sürede.
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        // Dil ilk pencereden; sonrakiler aynı dilde (pencere pencere atlamasın).
        params.set_language(Some(if lang.is_empty() { "auto" } else { lang.as_str() }));
        params.set_token_timestamps(true);
        params.set_split_on_word(true);
        params.set_suppress_blank(true);
        params.set_suppress_nst(true);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        // Apple'da hesabın çoğu GPU'da; işlemcide 4 iş parçacığı (verimlilik çekirdekleri
        // yavaşlatıyor). Windows'ta hepsi işlemcide: çekirdeklerin yarısı (en çok 8), süreç de
        // düşük öncelikte (önde oyun açıksa ona yer açılır).
        params.set_n_threads(threads());
        let hint = guide.map(|g| g.hint(start, start + dur, total)).unwrap_or_default();
        if guide.is_some() {
            params.set_offset_ms(start as i32);
            params.set_duration_ms(dur as i32);
            params.set_no_context(true);
            if !hint.is_empty() {
                params.set_initial_prompt(&hint);
            }
        }
        let p2 = progress.clone();
        params.set_progress_callback_safe(move |p| (p2.borrow_mut())((wi as i32 * 100 + p) / n));
        // İptal: whisper-rs 0.16'nın `set_abort_callback_safe`'i kapamayı yanlış türle çağırıyor
        // (her seferinde rastgele "iptal" → "failed to encode"); bayrağı doğrudan okuyan geri çağrı.
        unsafe extern "C" fn aborted(flag: *mut std::ffi::c_void) -> bool {
            // SAFETY: `flag`, `state.full` sürdükçe yaşayan `cancel`'ın AtomicBool'u.
            unsafe { (*(flag as *const AtomicBool)).load(Ordering::Relaxed) }
        }
        // SAFETY: işaretçi `cancel` (Arc) bu işlevin sonuna dek yaşar; geri çağrı yalnız okur.
        unsafe {
            params.set_abort_callback(Some(aborted));
            params.set_abort_callback_user_data(Arc::as_ptr(&cancel) as *mut std::ffi::c_void);
        }
        let r = state.full(params, pcm);
        // İptal edilen çözümleme whisper.cpp'de "kod çözülemedi" (-9) hatası olarak döner.
        if cancel.load(Ordering::Relaxed) {
            bail!("iptal");
        }
        r.map_err(|e| anyhow!("çözümlenemedi: {e}"))?;
        if lang.is_empty() {
            lang = whisper_rs::get_lang_str(state.full_lang_id_from_state()).unwrap_or("").to_string();
        }
        let mut win_words: Vec<Word> = Vec::new();
        let mut ps: Vec<f32> = Vec::new();
        for seg in state.as_iter() {
            let text = seg.to_str_lossy().map(|s| s.to_lowercase()).unwrap_or_default();
            if HALLUCINATIONS.iter().any(|h| text.contains(h)) {
                continue;
            }
            for k in 0..seg.n_tokens() {
                let Some(tok) = seg.get_token(k) else { continue };
                if tok.token_id() >= eot {
                    continue;
                }
                let d = tok.token_data();
                let piece = tok.to_str_lossy().map(|s| s.into_owned()).unwrap_or_default();
                if piece.is_empty() {
                    continue;
                }
                let (mut t0, t1) = ((d.t0.max(0) as u64) * 10, (d.t1.max(0) as u64) * 10);
                // DTW zamanı (yönlendirmeli eşlemede; çok kısa bölümde yok: -1).
                if guided && d.t_dtw >= 0 {
                    t0 = d.t_dtw as u64 * 10;
                }
                // Boşlukla başlayan parça yeni kelime; değilse öncekinin devamı.
                match win_words.last_mut().filter(|_| !piece.starts_with(' ')) {
                    Some(w) => {
                        w.text.push_str(&piece);
                        w.end_ms = w.end_ms.max(t1);
                        ps.push(d.p);
                    }
                    None => {
                        if let Some(w) = win_words.last_mut()
                            && !ps.is_empty()
                        {
                            w.p = ps.iter().sum::<f32>() / ps.len() as f32;
                        }
                        ps = vec![d.p];
                        win_words.push(Word { start_ms: t0, end_ms: t1.max(t0), text: piece.trim_start().to_string(), p: d.p });
                    }
                }
            }
        }
        if let Some(w) = win_words.last_mut()
            && !ps.is_empty()
        {
            w.p = ps.iter().sum::<f32>() / ps.len() as f32;
        }
        // Pencerenin zamanları whisper.cpp sürümüne göre pencereye göreli olabilir: mutlak yap.
        if start > 0 && win_words.first().is_some_and(|w| w.start_ms + 1_000 < start) {
            for w in &mut win_words {
                w.start_ms += start;
                w.end_ms += start;
            }
        }
        // Örtüşen pencerelerde her kelime bir kez: pencerenin kendi orta bölgesinden.
        if overlap > 0 && windows.len() > 1 {
            let lo = if wi == 0 { 0 } else { start + overlap / 2 };
            let hi = if wi + 1 == windows.len() { u64::MAX } else { start + WINDOW_MS - overlap / 2 };
            win_words.retain(|w| (lo..hi).contains(&w.start_ms));
        }
        words.extend(win_words);
    }
    words.retain(|w| !tokens(&w.text).is_empty());
    Ok(Transcript { lang, words, guided: guide.is_some() })
}

#[cfg(not(all(any(target_os = "macos", target_os = "ios", windows), feature = "sesten-soz")))]
pub fn transcribe(_path: &std::path::Path, _pcm: &[f32], _guide: Option<&Guide>, _progress: impl FnMut(i32) + 'static, _cancel: Arc<AtomicBool>) -> Result<Transcript> {
    bail!("sesten söz bu derlemede yok (eklentide)")
}

#[cfg(all(any(target_os = "macos", target_os = "ios", windows), feature = "sesten-soz"))]
fn threads() -> i32 {
    if cfg!(windows) {
        std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).clamp(2, 8) as i32)
    } else {
        4
    }
}

/// Eklentinin yardımcı programının sürümdeki dosya adı.
#[cfg(windows)]
pub const HELPER_ASSET: &str = "soundify-sesten-windows.exe";
#[cfg(not(windows))]
pub const HELPER_ASSET: &str = "soundify-sesten-macos";
#[cfg(windows)]
const HELPER_FILE: &str = "soundify-sesten.exe";
#[cfg(not(windows))]
const HELPER_FILE: &str = "soundify-sesten";

/// Yardımcı program: geliştirmede uygulamanın yanında derlenen, yoksa indirilen.
pub fn helper_path() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok()?.with_file_name(HELPER_FILE);
    if beside.is_file() {
        return Some(beside);
    }
    let downloaded = dir().join(HELPER_FILE);
    downloaded.is_file().then_some(downloaded)
}

/// Eklenti kurulu mu (yardımcı program ve en az bir model).
pub fn addon_ready() -> bool {
    // iPhone'da ayrı program yok: dinleme uygulamanın içinde (bkz. `listen`).
    available() && (cfg!(target_os = "ios") || helper_path().is_some()) && (has(&LIGHT) || has(&MODEL))
}

/// Dinlemede kullanılacak model: bilinen sözler varsa hafif (yönlendirmeli eşleme yeter), yoksa
/// (sözler yazılacak) büyük; hangisi kuruluysa.
pub fn pick(lyrics_known: bool) -> Option<PathBuf> {
    let order: [&Model; 2] = if lyrics_known { [&LIGHT, &MODEL] } else { [&MODEL, &LIGHT] };
    order.into_iter().find(|m| has(m)).map(file_of)
}

/// Eklentiyi kur: yardımcı program (son sürümden, imzalı) ve model (`full`: büyük, yoksa hafif).
/// `progress` 0..1.
pub async fn install(http: &reqwest::Client, full: bool, mut progress: impl FnMut(f32) + Send, cancel: Arc<AtomicBool>) -> Result<()> {
    if !cfg!(target_os = "ios") && helper_path().is_none() {
        let bin = crate::update::fetch_signed(http, HELPER_ASSET, 64 << 20).await?.ok_or_else(|| anyhow!("eklenti henüz yayınlanmadı (bir sonraki sürümle gelecek)"))?;
        let dest = dir().join(HELPER_FILE);
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&dest, bin)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755))?;
        }
    }
    let m = if full { &MODEL } else { &LIGHT };
    if !has(m) {
        download_model(http, m, |got, total| progress(got as f32 / total.max(1) as f32), cancel).await?;
    }
    Ok(())
}

/// Diskte önceki bir kurulumdan kalan eklenti dosyası var mı.
pub fn leftover() -> bool {
    [&MODEL, &LIGHT].into_iter().any(|m| file_of(m).exists() || file_of(m).with_extension("bin.part").exists()) || dir().join(HELPER_FILE).exists()
}

/// Eklentiyi kaldır: indirilen yardımcı program ve model silinir (kayıtlı dökümler kalır).
pub fn remove() {
    for m in [&MODEL, &LIGHT] {
        let _ = std::fs::remove_file(file_of(m));
        let _ = std::fs::remove_file(file_of(m).with_extension("bin.part"));
    }
    let _ = std::fs::remove_file(dir().join(HELPER_FILE));
}

/// Eklentiyle dinle: ses (SoundCloud verisi) yardımcı programa dosyayla verilir, ilerlemesi
/// okunur; iptalde süreç sonlandırılır. Ayrı iş parçacığında çağır.
/// Dinle: masaüstünde eklentinin yardımcı programında (modelin belleği orada, bitince bırakılır),
/// iPhone'da (ayrı program çalıştırılamaz) uygulamanın içinde. Ayrı iş parçacığında çağır.
pub fn listen(data: &[u8], model: &std::path::Path, guide: Option<&Guide>, progress: impl FnMut(i32) + 'static, cancel: Arc<AtomicBool>) -> Result<Transcript> {
    if cfg!(target_os = "ios") {
        lower_priority();
        let pcm = pcm16k(data).ok_or_else(|| anyhow!("ses çözülemedi"))?;
        return transcribe(model, &pcm, guide, progress, cancel);
    }
    listen_with_helper(data, model, guide, progress, cancel)
}

pub fn listen_with_helper(data: &[u8], model: &std::path::Path, guide: Option<&Guide>, mut progress: impl FnMut(i32), cancel: Arc<AtomicBool>) -> Result<Transcript> {
    use std::io::{BufRead, Read};
    let helper = helper_path().ok_or_else(|| anyhow!("eklenti kurulu değil"))?;
    let tmp = dir().join(format!("dinlenen-{}.m4a", std::process::id()));
    let guide_file = dir().join(format!("sozler-{}.json", std::process::id()));
    std::fs::write(&tmp, data)?;
    let result = (|| {
        // macOS'ta yardımcı program bütünüyle "yardımcı iş" önceliğinde (işlemci, GPU ve disk):
        // arayüz kare hızını korur.
        let mut cmd = if cfg!(target_os = "macos") && std::path::Path::new("/usr/sbin/taskpolicy").exists() {
            let mut c = std::process::Command::new("/usr/sbin/taskpolicy");
            c.arg("-c").arg("utility").arg(&helper);
            c
        } else {
            std::process::Command::new(&helper)
        };
        cmd.arg(&tmp).arg("--model").arg(model);
        if let Some(g) = guide {
            std::fs::write(&guide_file, serde_json::to_vec(g)?)?;
            cmd.arg("--sozler").arg(&guide_file);
        }
        // Windows'ta konsol penceresi açılmasın ve süreç düşük öncelikte çalışsın (oyun ya da
        // başka önde iş varken işlemciyi ona bırakır, müzik çalmayı da takıltmaz).
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
            cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
        }
        let mut child = cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn()?;
        // Windows: EcoQoS — süreç verimlilik çekirdeklerine ve düşük güce itilir; oyun performans
        // çekirdeklerinde kalır. (BELOW_NORMAL tek başına bellek bandını ve turboyu korumuyordu.)
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::System::Threading::{PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE, ProcessPowerThrottling, SetProcessInformation};
            let st = PROCESS_POWER_THROTTLING_STATE {
                Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
                ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
                StateMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            };
            // SAFETY: tanıtıcı bu kapsamda canlı, yapı doğru boyutta; çağrı başarısız olursa zararsız.
            unsafe { SetProcessInformation(child.as_raw_handle(), ProcessPowerThrottling, &st as *const _ as *const _, std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32) };
        }
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let err = child.stderr.take().map(|e| std::thread::spawn(move || std::io::BufReader::new(e).lines().map_while(Result::ok).for_each(|l| drop(tx.send(l)))));
        let out = child.stdout.take().map(|mut o| {
            std::thread::spawn(move || {
                let mut s = String::new();
                let _ = o.read_to_string(&mut s);
                s
            })
        });
        let mut last = String::new();
        let mut take = |rx: &std::sync::mpsc::Receiver<String>, last: &mut String| {
            while let Ok(l) = rx.try_recv() {
                match l.strip_prefix('%').and_then(|p| p.trim().parse().ok()) {
                    Some(p) => progress(p),
                    None => *last = l,
                }
            }
        };
        let status = loop {
            take(&rx, &mut last);
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                bail!("iptal");
            }
            match child.try_wait()? {
                Some(st) => break st,
                None => std::thread::sleep(std::time::Duration::from_millis(150)),
            }
        };
        if let Some(h) = err {
            let _ = h.join();
        }
        take(&rx, &mut last);
        let json = out.and_then(|h| h.join().ok()).unwrap_or_default();
        if !status.success() {
            bail!("{}", last.trim_start_matches("hata: "));
        }
        Ok(serde_json::from_str::<Transcript>(json.trim())?)
    })();
    let _ = std::fs::remove_file(&tmp);
    let _ = std::fs::remove_file(&guide_file);
    result
}

/// Dökümden söz: kelimeler duraklarda, cümle sonlarında ve yeni cümleye başlayan büyük harfte
/// satıra bölünür (en çok ~60 harf); satır zamanı ilk kelimenin, kelime zamanları dolum için.
pub fn transcript_lyrics(t: &Transcript) -> Option<crate::model::Lyrics> {
    const GAP_MS: u64 = 600;
    const MAX_CHARS: usize = 60;
    let capital = |w: &str| {
        let core = w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'');
        // Tek harf ("G", "A") cümle başı sayılmaz.
        core.chars().count() >= 2 && core.chars().next().is_some_and(char::is_uppercase) && !matches!(core, "I'm" | "I'ma" | "I'll" | "I've" | "I'd")
    };
    let mut lines: Vec<(u64, String)> = Vec::new();
    let mut words: Vec<Vec<(u64, u16)>> = Vec::new();
    let (mut prev_end, mut prev_text, mut in_line) = (0u64, String::new(), 0usize);
    for w in &t.words {
        let text = w.text.trim();
        let gap = w.start_ms.saturating_sub(prev_end);
        let new_line = match lines.last() {
            None => true,
            Some((start, l)) => {
                // Rap dökümünde noktalama az: satır bir ölçü kadar (~3,5 sn) sürünce ilk küçük
                // duraksamada, en çok 5 sn'de bölünür.
                let long = w.start_ms.saturating_sub(*start);
                gap > GAP_MS
                    || prev_text.ends_with(['.', '?', '!'])
                    // Virgülde yalnız duraksama varsa ("bless me, shawty" bir arada kalsın).
                    || (prev_text.ends_with([',', ';', ':']) && in_line >= 4 && gap > 150)
                    || (capital(text) && in_line >= 3)
                    // Dizeler çoğu zaman "I" ile başlar ("I put a… / I put a…").
                    || (matches!(text, "I" | "I'm" | "I'ma") && in_line >= 5 && long > 1_200)
                    || (long > 3_500 && gap > 120 && in_line >= 4)
                    || long > 5_000
                    || l.chars().count() + 1 + text.chars().count() > MAX_CHARS
            }
        };
        if new_line {
            // Uzun sessizlik: arada boş satır (bölüm arası gibi görünsün).
            if !lines.is_empty() && gap > 6_000 {
                lines.push((prev_end + 500, String::new()));
                words.push(Vec::new());
            }
            lines.push((w.start_ms, text.to_string()));
            words.push(vec![(w.start_ms, 0)]);
            in_line = 1;
        } else if let (Some((_, l)), Some(ws)) = (lines.last_mut(), words.last_mut()) {
            l.push(' ');
            ws.push((w.start_ms, l.chars().count() as u16));
            l.push_str(text);
            in_line += 1;
        }
        prev_end = w.end_ms;
        prev_text = text.to_string();
    }
    if lines.iter().filter(|l| !l.1.is_empty()).count() < 3 {
        return None;
    }
    for (_, l) in &mut lines {
        // Söz satırları noktasız biter; baş harf büyük.
        let trimmed = l.trim_end_matches([',', '.', ';', ':']).to_string();
        let mut c = trimmed.chars();
        *l = match c.next() {
            Some(f) => f.to_uppercase().chain(c).collect(),
            None => trimmed,
        };
    }
    Some(crate::model::Lyrics { synced: true, lines, words, provider: PROVIDER.into(), color: None, approx: true, span_ms: 0, heard: true })
}

/// Modelin durumu.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum ModelState {
    #[default]
    Missing,
    /// İniyor (0..1).
    Downloading(f32),
    Ready,
    Failed(String),
}

/// Bir parçanın dinlenmesi.
#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    /// Sesin inmesi bekleniyor.
    Waiting,
    /// Dinleniyor (0..100).
    Working(i32),
    Done(Effect),
    Failed(String),
}

/// Sesten söz: model, çalan parçanın dinlenmesi ve kendiliğinden dinleme ayarı.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listen {
    pub model: ModelState,
    /// Hafif model kurulu (sözleri sese eşler).
    pub light: bool,
    /// Büyük model kurulu (sözü olmayanları daha iyi yazar).
    pub full: bool,
    pub job: Option<(String, Job)>,
    /// SoundCloud parçaları kendiliğinden dinlensin (kv `sesten_soz`, varsayılan açık).
    pub auto: bool,
}

/// Dökümün sözlere etkisi.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    /// Sözler kısmen tutuyor: dokunulmadı.
    Kept,
    /// Sözler duyulan kelimelerle eşlendi (zamanlar sesten).
    Synced,
    /// Sözler bu şarkının değildi: sesten yazılanla değişti.
    Replaced,
    /// Söz yoktu: sesten yazıldı.
    Written,
    /// Seste söz duyulmadı (enstrümantal).
    Silent,
}

/// Dökümü mevcut sözlere uygula. `user_chose`: kullanıcı bu kaynağı kendisi seçti (yanlış
/// sanılsa da değiştirilmez). Değişen sözler (varsa) ikinci değer.
pub fn merge(current: Option<&crate::model::Lyrics>, t: &Transcript, user_chose: bool) -> (Effect, Option<crate::model::Lyrics>) {
    let Some(l) = current.filter(|l| !l.lines.is_empty()) else {
        return match transcript_lyrics(t) {
            Some(n) => (Effect::Written, Some(n)),
            None => (Effect::Silent, None),
        };
    };
    if l.heard {
        return (Effect::Kept, None);
    }
    let (hits, ratio) = align(&l.lines, t);
    if ratio >= 0.35
        && let Some(times) = retime(&l.lines, &hits, l.synced)
    {
        let mut n = l.clone();
        // Kelime zamanları satırla birlikte kayar; satırın süresi değiştiyse orantılı.
        if l.synced && !l.words.is_empty() {
            for (i, ws) in n.words.iter_mut().enumerate() {
                let (old0, new0) = (l.lines[i].0, times[i]);
                let old_span = l.lines.get(i + 1).map_or(0, |x| x.0.saturating_sub(old0));
                let new_span = times.get(i + 1).map_or(0, |x| x.saturating_sub(new0));
                let k = if old_span > 0 && new_span > 0 { (new_span as f64 / old_span as f64).clamp(0.6, 1.6) } else { 1.0 };
                for (at, _) in ws.iter_mut() {
                    *at = new0 + ((at.saturating_sub(old0)) as f64 * k) as u64;
                }
            }
        } else {
            n.words.clear();
        }
        for (line, at) in n.lines.iter_mut().zip(times) {
            line.0 = at;
        }
        (n.synced, n.approx, n.heard, n.span_ms) = (true, false, true, 0);
        return (Effect::Synced, Some(n));
    }
    // Duyulanla neredeyse hiç örtüşmüyor: başka şarkının sözleri (ölçüldü: doğru sözler %70–85,
    // yanlış eşleşmiş kayıtlar %8–11 örtüşüyor).
    if ratio < 0.2
        && t.words.len() >= 60
        && !user_chose
        && let Some(n) = transcript_lyrics(t)
    {
        return (Effect::Replaced, Some(n));
    }
    (Effect::Kept, None)
}

/// Sesten yazılan sözlerin kaynak adı.
pub const PROVIDER: &str = "Sesten (Whisper)";

/// Sözleri dökümle hizala: her söz satırının duyulduğu an (bulunamayan satır `None`) ve sözlerin
/// duyulan kelimelerle örtüşme oranı (0..1). Sözcükler sırayla, yazım farklarına toleranslı
/// eşlenir (iki dizinin en iyi hizalanması).
pub fn align(lines: &[(u64, String)], t: &Transcript) -> (Vec<Option<u64>>, f32) {
    // Söz sözcükleri: (satır, sözcük).
    let lw: Vec<(usize, String)> = lines.iter().enumerate().flat_map(|(i, (_, l))| tokens(l).into_iter().map(move |w| (i, w))).collect();
    // Döküm sözcükleri: (an, sözcük). Bir döküm kelimesi birden çok sözcük olabilir ("don't" → "dont").
    let tw: Vec<(u64, String)> = t.words.iter().flat_map(|w| tokens(&w.text).into_iter().map(move |x| (w.start_ms, x))).collect();
    let (n, m) = (lw.len(), tw.len());
    let mut out = vec![None; lines.len()];
    if n == 0 || m == 0 {
        return (out, 0.0);
    }
    // Uzun parçalarda bellek: n×m bayt (≈ 600×700 = 0,4 MB) sorun değil.
    let sim = |a: &str, b: &str| -> i32 {
        if a == b {
            3
        } else if crate::lyrics::word_like(a, b) {
            2
        } else {
            -1
        }
    };
    const GAP: i32 = -1;
    let mut score = vec![0i32; (n + 1) * (m + 1)];
    let mut from = vec![0u8; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in 1..=n {
        score[at(i, 0)] = score[at(i - 1, 0)] + GAP;
        from[at(i, 0)] = 1;
    }
    // Döküm başındaki/sonundaki fazlalık (giriş konuşması, ad-lib) cezasız atlanır.
    for j in 1..=m {
        from[at(0, j)] = 2;
    }
    for i in 1..=n {
        for j in 1..=m {
            let diag = score[at(i - 1, j - 1)] + sim(&lw[i - 1].1, &tw[j - 1].1);
            let up = score[at(i - 1, j)] + GAP;
            let left = score[at(i, j - 1)] + if i == n { 0 } else { GAP };
            let (s, f) = if diag >= up && diag >= left { (diag, 0) } else if up >= left { (up, 1) } else { (left, 2) };
            score[at(i, j)] = s;
            from[at(i, j)] = f;
        }
    }
    let (mut i, mut j) = (n, m);
    let mut matched = 0usize;
    while i > 0 && j > 0 {
        match from[at(i, j)] {
            0 => {
                if sim(&lw[i - 1].1, &tw[j - 1].1) > 0 {
                    matched += 1;
                    let line = lw[i - 1].0;
                    // Geriye yürünüyor: satırın en erken eşlenen sözcüğü kalır.
                    out[line] = Some(tw[j - 1].0);
                }
                i -= 1;
                j -= 1;
            }
            1 => i -= 1,
            _ => j -= 1,
        }
    }
    (out, matched as f32 / n as f32)
}

/// Hizalamadan sözlerin yeni satır zamanları: eşlenmeyen satırlar komşularının arasına (zamanlı
/// sözlerde özgün aralık oranıyla, zamansızda eşit aralıkla) yerleşir. Satırların yarısından azı
/// eşlendiyse `None`.
pub fn retime(lines: &[(u64, String)], hits: &[Option<u64>], synced: bool) -> Option<Vec<u64>> {
    let text_lines: Vec<usize> = (0..lines.len()).filter(|&i| !lines[i].1.trim().is_empty()).collect();
    let found = text_lines.iter().filter(|&&i| hits[i].is_some()).count();
    if text_lines.is_empty() || found * 2 < text_lines.len() {
        return None;
    }
    // Sıra bozan (geri giden) eşlemeler atılır: en uzun artan dizi.
    let pts: Vec<(usize, u64)> = (0..lines.len()).filter_map(|i| hits[i].map(|t| (i, t))).collect();
    let keep = increasing(&pts);
    let anchors: Vec<(usize, u64)> = keep.iter().map(|&k| pts[k]).collect();
    if anchors.len() * 2 < text_lines.len() {
        return None;
    }
    let mut out = vec![0u64; lines.len()];
    for (i, slot) in out.iter_mut().enumerate() {
        let after = anchors.partition_point(|a| a.0 < i);
        *slot = match (after.checked_sub(1).map(|k| anchors[k]), anchors.get(after).copied()) {
            (_, Some((ai, at))) if ai == i => at,
            (Some((pi, pt)), Some((ni, nt))) => {
                let f = if synced && lines[ni].0 > lines[pi].0 { (lines[i].0.saturating_sub(lines[pi].0)) as f64 / (lines[ni].0 - lines[pi].0) as f64 } else { (i - pi) as f64 / (ni - pi) as f64 };
                pt + ((nt - pt) as f64 * f.clamp(0.0, 1.0)) as u64
            }
            (Some((pi, pt)), None) => pt + if synced { lines[i].0.saturating_sub(lines[pi].0) } else { (i - pi) as u64 * 3_000 },
            (None, Some((ni, nt))) => nt.saturating_sub(if synced { lines[ni].0.saturating_sub(lines[i].0) } else { (ni - i) as u64 * 3_000 }),
            (None, None) => 0,
        };
    }
    Some(out)
}

/// En uzun artan (zamanı ileri giden) alt dizinin sıraları.
fn increasing(pts: &[(usize, u64)]) -> Vec<usize> {
    let n = pts.len();
    let mut len = vec![1usize; n];
    let mut prev = vec![usize::MAX; n];
    for i in 0..n {
        for j in 0..i {
            if pts[j].1 < pts[i].1 && len[j] + 1 > len[i] {
                len[i] = len[j] + 1;
                prev[i] = j;
            }
        }
    }
    let Some(mut k) = (0..n).max_by_key(|&i| len[i]) else { return Vec::new() };
    let mut out = vec![k];
    while prev[k] != usize::MAX {
        k = prev[k];
        out.push(k);
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(ms: u64, text: &str) -> Word {
        Word { start_ms: ms, end_ms: ms + 300, text: text.into(), p: 0.9 }
    }

    #[test]
    fn resample_keeps_a_low_tone() {
        let x: Vec<f32> = (0..44_100).map(|i| (i as f32 * 2.0 * std::f32::consts::PI * 440.0 / 44_100.0).sin()).collect();
        let y = resample(&x, 44_100, 16_000);
        assert!((y.len() as i64 - 16_000).abs() <= 1);
        // 440 Hz: genlik korunmalı.
        let peak = y[1000..15_000].iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!((peak - 1.0).abs() < 0.05, "{peak}");
    }

    #[test]
    fn transcript_becomes_lines_at_pauses() {
        let t = Transcript { lang: "en".into(), words: vec![w(1000, "i"), w(1300, "got"), w(1600, "money"), w(4000, "on"), w(4300, "my"), w(4600, "mind"), w(4900, "today")], guided: false };
        let l = transcript_lyrics(&t).map(|l| l.lines);
        assert!(l.is_none(), "üç satırdan az");
        let mut words = t.words.clone();
        words.extend([w(8000, "all"), w(8300, "night")]);
        let l = transcript_lyrics(&Transcript { lang: "en".into(), words, guided: false }).unwrap();
        assert_eq!(l.lines.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["I got money", "On my mind today", "All night"]);
        assert_eq!(l.lines[1].0, 4000);
        assert_eq!(l.words[1], vec![(4000, 0), (4300, 3), (4600, 6), (4900, 11)]);
        assert!(l.heard && l.approx);
    }

    #[test]
    fn transcript_lines_break_at_sentences_not_mid_phrase() {
        // Gerçek döküm parçası: "You know I'm livin' like a G These little Niggas ain't…"
        let text = "You know I'm livin' like a G These little niggas ain't gonna take nothing from me, You know we do it like a G";
        let words: Vec<Word> = text.split(' ').enumerate().map(|(i, x)| w(1000 + i as u64 * 250, x)).collect();
        let l = transcript_lyrics(&Transcript { lang: "en".into(), words, guided: false }).unwrap();
        assert_eq!(l.lines.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["You know I'm livin' like a G", "These little niggas ain't gonna take nothing from me", "You know we do it like a G"]);
    }

    #[test]
    fn merge_syncs_good_lyrics_and_replaces_wrong_ones() {
        let lyr = |lines: &[&str]| crate::model::Lyrics { synced: true, lines: lines.iter().enumerate().map(|(i, l)| (i as u64 * 4000, l.to_string())).collect(), provider: "LRCLIB".into(), ..Default::default() };
        let heard: Vec<Word> = "baby girl you know i want you now tonight we ride till the morning light"
            .split(' ')
            .enumerate()
            .map(|(i, x)| w(30_000 + i as u64 * 400, x))
            .chain((0..60).map(|i| w(40_000 + i * 300, "yeah")))
            .collect();
        let t = Transcript { lang: "en".into(), words: heard, guided: false };
        let good = lyr(&["Baby girl you know", "I want you now", "Tonight we ride", "Till the morning light"]);
        let (e, n) = merge(Some(&good), &t, false);
        assert_eq!(e, Effect::Synced);
        let n = n.unwrap();
        assert_eq!(n.lines[0].0, 30_000);
        assert!(n.heard && n.synced && !n.approx);
        assert_eq!(n.provider, "LRCLIB");
        let wrong = lyr(&["Side by side we start to think", "Streets are clear what do you see", "Left or right we have no clue", "Futurist what do you do"]);
        assert_eq!(merge(Some(&wrong), &t, false).0, Effect::Replaced);
        assert_eq!(merge(Some(&wrong), &t, true).0, Effect::Kept, "kullanıcının seçtiği kaynak");
        assert_eq!(merge(None, &t, false).0, Effect::Written);
        assert_eq!(merge(Some(&n), &t, false).0, Effect::Kept, "zaten sesten");
    }

    #[test]
    fn lyrics_align_to_heard_words_despite_mistakes() {
        let lines = vec![(0, "Gece yarısı sokaklar ıssız".to_string()), (0, String::new()), (0, "Işıklar söner birer birer".into()), (0, "Bir şarkı gibi tekrar tekrar".into())];
        // Ad-lib ("yeah"), bir yanlış duyulan kelime ("sokağa"), eksik satır başı.
        let t = Transcript {
            lang: "tr".into(),
            words: vec![w(500, "yeah"), w(2000, "gece"), w(2300, "yarısı"), w(2600, "sokağa"), w(2900, "ıssız"), w(9000, "ışıklar"), w(9300, "söner"), w(9600, "birer"), w(9900, "birer"), w(15_200, "şarkı"), w(15_500, "gibi"), w(15_800, "tekrar"), w(16_100, "tekrar")],
            guided: false,
        };
        let (hits, ratio) = align(&lines, &t);
        assert_eq!(hits, vec![Some(2000), None, Some(9000), Some(15_200)]);
        assert!(ratio > 0.8, "{ratio}");
        let times = retime(&lines, &hits, false).unwrap();
        assert_eq!(times[0], 2000);
        assert_eq!(times[2], 9000);
        assert!(times[1] > 2000 && times[1] < 9000);
    }

    #[test]
    fn each_window_is_hinted_with_the_lyrics_expected_there() {
        let lines: Vec<(u64, String)> = (0..20).map(|i| (i * 10_000, format!("satır{i}"))).collect();
        let g = Guide { lines: lines.clone(), synced: true };
        // 30–60 sn penceresi: 12 sn öncesi ve 4 sn sonrası dahil (18–64 sn).
        assert_eq!(g.hint(30_000, 60_000, 200_000), "satır2 satır3 satır4 satır5 satır6");
        // Zamansız: satırlar şarkının %5–%95'ine eşit yayılır.
        let u = Guide { lines, synced: false };
        assert!(u.hint(0, 30_000, 200_000).starts_with("satır0"));
        assert!(u.hint(170_000, 200_000, 200_000).ends_with("satır19"));
    }

    #[test]
    fn highpass_removes_bass_keeps_voice() {
        let tone = |hz: f32| -> Vec<f32> { (0..16_000).map(|i| (i as f32 * 2.0 * std::f32::consts::PI * hz / RATE as f32).sin()).collect() };
        let peak = |x: &[f32]| x[4000..].iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!(peak(&highpass(&tone(50.0), 150.0)) < 0.15, "808 kesilmeli");
        assert!(peak(&highpass(&tone(1000.0), 150.0)) > 0.95, "ses kalmalı");
    }

    #[test]
    fn unrelated_transcript_does_not_retime() {
        let lines: Vec<(u64, String)> = ["one two three", "four five six", "seven eight nine", "ten eleven twelve"].iter().enumerate().map(|(i, l)| (i as u64 * 4000, l.to_string())).collect();
        let t = Transcript { lang: "en".into(), words: ["baby", "girl", "money", "cars", "night", "drive"].iter().enumerate().map(|(i, x)| w(i as u64 * 1000, x)).collect(), guided: false };
        let (hits, ratio) = align(&lines, &t);
        assert!(ratio < 0.2);
        assert!(retime(&lines, &hits, true).is_none());
    }
}
