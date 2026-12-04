//! Ortak ses hattı: librespot'un ürettiği PCM'i kendi rodio mixer'ımıza taşıyan "şerit".
//!
//! librespot normalde sesi kendi açtığı çıkışa yazar. Biz ona kendi `Sink`'imizi veriyoruz:
//! paketler bir halka tampona düşer, mixer'a eklenmiş `LaneSource` oradan çeker. Böylece
//! Spotify ve SoundCloud aynı mixer'da buluşur; ses seviyesi, crossfade ve ileride EQ/analiz
//! iki kaynak için tek yerden yapılır.
//!
//! İki tuzak var, ikisi de aşağıda ele alınıyor:
//! - **Kilitlenme:** librespot komutları (duraklat/atla/durdur) yazmalar arasında işliyor. Tampon
//!   doluyken `write` sonsuza dek beklerse komut kuyruğu da durur. Duraklatılmış ya da
//!   boşaltılmış şeritte `write` beklemez; artanı `pending`'e koyup döner.
//! - **Kanal kayması:** stereo örnekler L,R,L,R akar. Okuyucu tek örnek ortasında boş kalırsa
//!   sağ/sol yer değiştirir. Hem yazma hem okuma her zaman çift (tam kare) yapılır.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use librespot::playback::{
    SAMPLE_RATE,
    audio_backend::{Sink, SinkResult},
    convert::Converter,
    decoder::AudioPacket,
};
use ringbuf::{
    HeapCons, HeapProd, HeapRb,
    traits::{Consumer, Observer, Producer, Split},
};

/// Tampon boyu: ~200 ms. Küçük tutuyoruz ki duraklat/atla gecikmesi ve parça sonundaki
/// "kuyrukta kalan ses" kısa olsun.
const BUFFER_SAMPLES: usize = (SAMPLE_RATE as usize * 2) / 5;
/// Okunmayan tampona yazarken en fazla bu kadar bekle; çıkış cihazı yoksa da kilitlenme olmasın.
const MAX_BLOCK: Duration = Duration::from_millis(1500);

/// Motorla şerit arasındaki paylaşılan kontrol.
pub struct Bus {
    gain: AtomicU32,
    paused: AtomicBool,
    flush_gen: AtomicU64,
    /// Mikserin bu şeritten çektiği gerçek ses karesi sayısı (sessizlik dolgusu sayılmaz):
    /// motor "çalıyor ama ses akmıyor" takılmasını buna bakarak yakalar.
    fed: AtomicU64,
}

impl Bus {
    fn new() -> Self {
        Self { gain: AtomicU32::new(1f32.to_bits()), paused: AtomicBool::new(false), flush_gen: AtomicU64::new(0), fed: AtomicU64::new(0) }
    }

    /// Şimdiye dek çalınan gerçek ses karesi (bkz. `fed`).
    pub fn fed(&self) -> u64 {
        self.fed.load(Relaxed)
    }

    pub fn set_gain(&self, g: f32) {
        self.gain.store(g.clamp(0.0, 1.0).to_bits(), Relaxed);
    }

    /// Anında sessizlik; tampondaki ses korunur, devam edince kaldığı yerden çalar.
    pub fn set_paused(&self, p: bool) {
        self.paused.store(p, Relaxed);
    }

    /// Tamponda bekleyen eski sesi at (yeni parça yüklenirken ya da seek'te).
    pub fn flush(&self) {
        self.flush_gen.fetch_add(1, Relaxed);
    }

    fn gain(&self) -> f32 {
        f32::from_bits(self.gain.load(Relaxed))
    }
}

/// librespot'un yazdığı uç.
struct LaneSink {
    prod: HeapProd<f32>,
    bus: Arc<Bus>,
    pending: Vec<f32>,
    seen_gen: u64,
}

impl Sink for LaneSink {
    fn write(&mut self, packet: AudioPacket, converter: &mut Converter) -> SinkResult<()> {
        let AudioPacket::Samples(samples) = packet else { return Ok(()) };
        let gen_now = self.bus.flush_gen.load(Relaxed);
        if gen_now != self.seen_gen {
            self.seen_gen = gen_now;
            self.pending.clear();
        }
        let mut data = std::mem::take(&mut self.pending);
        data.extend(converter.f64_to_f32(&samples));

        let started = Instant::now();
        let mut off = 0;
        while off < data.len() {
            // Sadece tam kareler (çift sayı) it: tampon içeriği hep kare hizalı kalsın.
            let room = self.prod.vacant_len() & !1;
            let n = room.min(data.len() - off);
            if n > 0 {
                off += self.prod.push_slice(&data[off..off + n]);
                continue;
            }
            let stale = self.bus.flush_gen.load(Relaxed) != self.seen_gen;
            if stale {
                return Ok(());
            }
            if self.bus.paused.load(Relaxed) || started.elapsed() > MAX_BLOCK {
                self.pending.extend_from_slice(&data[off..]);
                // Duraklatmada en fazla ~5 sn biriktir; fazlası (olmamalı) atılır.
                let cap = SAMPLE_RATE as usize * 2 * 5;
                if self.pending.len() > cap {
                    let extra = self.pending.len() - cap;
                    self.pending.drain(..extra);
                }
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        Ok(())
    }
}

/// Mixer'ın çektiği uç. Hiç bitmez: boşken sessizlik üretir.
pub struct LaneSource {
    cons: HeapCons<f32>,
    bus: Arc<Bus>,
    seen_gen: u64,
    frame: [f32; 2],
    pos: usize,
    gain: f32,
}

impl Iterator for LaneSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.pos == 0 {
            let gen_now = self.bus.flush_gen.load(Relaxed);
            if gen_now != self.seen_gen {
                self.seen_gen = gen_now;
                self.cons.clear();
            }
            // Kazanç değişimini örnek örnek yumuşat (~20 ms): adım adım fade'de çıtırtı olmasın.
            self.gain += (self.bus.gain() - self.gain) * 0.0012;
            self.frame = if self.bus.paused.load(Relaxed) || self.cons.occupied_len() < 2 {
                [0.0, 0.0]
            } else {
                let l = self.cons.try_pop().unwrap_or(0.0);
                let r = self.cons.try_pop().unwrap_or(0.0);
                self.bus.fed.fetch_add(1, Relaxed);
                [l * self.gain, r * self.gain]
            };
        }
        let s = self.frame[self.pos];
        self.pos ^= 1;
        Some(s)
    }
}

impl rodio::Source for LaneSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        2
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        SAMPLE_RATE
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

/// Bir şerit kurar: kaynak mixer'a eklenir, dönen kapanış librespot `Player::new`'a verilir.
pub fn lane(mixer: &rodio::mixer::Mixer) -> (Arc<Bus>, impl FnOnce() -> Box<dyn Sink> + Send + 'static) {
    let bus = Arc::new(Bus::new());
    let (prod, cons) = HeapRb::<f32>::new(BUFFER_SAMPLES).split();
    mixer.add(LaneSource { cons, bus: bus.clone(), seen_gen: 0, frame: [0.0; 2], pos: 0, gain: 1.0 });
    let sink_bus = bus.clone();
    let builder = move || -> Box<dyn Sink> { Box::new(LaneSink { prod, bus: sink_bus, pending: Vec::new(), seen_gen: 0 }) };
    (bus, builder)
}

// ---------- ana mikser ve çıkış aygıtı ----------

/// Ana mikserin örnek hızı; çıkış aygıtı farklıysa rodio dönüştürür.
pub const MASTER_RATE: u32 = 44_100;
/// Musluğun tek kilitte çektiği örnek sayısı (~12 ms): her örnekte kilit almamak için.
const TAP_CHUNK: usize = 1024;
/// Bir dilimin süresi (ms; stereo, iç içe örnekler).
const CHUNK_MS: f32 = (TAP_CHUNK / 2) as f32 * 1000.0 / MASTER_RATE as f32;

/// Uygulamanın ana mikseri ile çıkış aygıtı arasındaki "musluk".
///
/// Motor (Spotify şeritleri, SoundCloud sesleri) yalnız ana miksere bağlanır. Çıkış aygıtı
/// değişince sadece musluk yeni aygıtın mikserine taşınır; çalan ses kesilmeden devam eder.
/// Eski musluk, nesli eskidiği için `None` dönüp eski mikserden kendiliğinden düşer.
pub struct Output {
    slot: Arc<std::sync::Mutex<rodio::mixer::MixerSource>>,
    generation: Arc<AtomicU64>,
    /// Ekolayzer ve ses işleme (arayüz ayarlar; musluk uygular).
    pub dsp: Arc<crate::dsp::Dsp>,
    /// Bir şey çalıyor mu (motor yazar). Değilse musluk mikseri hiç çekmez, sessizlik verir:
    /// boştayken ses iş parçacığı neredeyse hiç CPU harcamaz.
    pub active: Arc<AtomicBool>,
    /// Çıkan sesin anlık gücü (coşku modu, sözlerin parıltısı).
    pub meter: Arc<Meter>,
    /// Aygıtın musluktan çektiği kare sayısı (boştayken de artar). Durursa çıkış akışı ölmüştür
    /// (aygıt uykudan uyanmadı, sürücü akışı düşürdü): motor bunu görüp akışı yeniden açtırır.
    pub pulled: Arc<AtomicU64>,
}

/// Çıkışa giden sesin kısa pencereli gücü: genel RMS ve bas bandının RMS'i (0..1, f32 bitleri),
/// ayrıca ses iş parçacığında yakalanan vuruşlar (sayaç + güç) ve patlamalar (nakarat girişi).
/// Musluk her ~12 ms'lik dilimde yazar, arayüz her karede okur; kilit yok.
#[derive(Default)]
pub struct Meter {
    level: std::sync::atomic::AtomicU32,
    bass: std::sync::atomic::AtomicU32,
    beats: std::sync::atomic::AtomicU32,
    strength: std::sync::atomic::AtomicU32,
    drops: std::sync::atomic::AtomicU32,
    /// Spektrum (ekolayzer ekranı açıkken): `SPECTRUM` bandın gücü (dBFS, f32 bitleri).
    spectrum: [std::sync::atomic::AtomicU32; SPECTRUM],
    /// Spektrumu isteyen kalan dilim sayısı: arayüz her karede yeniler, kimse bakmıyorsa
    /// hesaplanmaz.
    spectrum_want: std::sync::atomic::AtomicU32,
    /// Kroma: 12 nota sınıfının (Do, Do#, … Si) gücü 0..1, en güçlüsü 1. Spektrumla birlikte
    /// hesaplanır; akorun/ezginin rengi buradan çıkar.
    chroma: [std::sync::atomic::AtomicU32; 12],
    /// Son vuruşun bandı: 0 = bas (davul/808), 1 = bas üstü (trampet, hi-hat). Kapağı yalnız
    /// davul itsin diye ayrılır.
    beat_band: std::sync::atomic::AtomicU32,
    /// Musluktan geçen sesin kulağa varmasına kalan süre (sn, f32 bitleri): çıkış kuyruğunda
    /// bekleyen ses. Coşku efektleri bu kadar geciktirilir, yoksa sesin önünde giderler.
    lead: std::sync::atomic::AtomicU32,
}

/// Spektrum bandı sayısı (25 Hz – 20 kHz, log aralıklı).
pub const SPECTRUM: usize = 30;
const FFT_N: usize = 2048;

/// Spektrum bandının merkez frekansı (Hz).
pub fn spectrum_freq(i: usize) -> f32 {
    25.0 * (20_000.0f32 / 25.0).powf((i as f32 + 0.5) / SPECTRUM as f32)
}

impl Meter {
    /// Spektrumu iste (yaklaşık yarım saniye geçerli); son hesaplanan bant güçleri (dBFS).
    pub fn spectrum(&self) -> [f32; SPECTRUM] {
        self.spectrum_want.store(40, Relaxed);
        // 0 bit: henüz hesaplanmadı (sessiz say; ilk karede çubuklar dolu görünmesin).
        std::array::from_fn(|i| match self.spectrum[i].load(Relaxed) {
            0 => -120.0,
            b => f32::from_bits(b),
        })
    }

    /// Nota sınıflarının gücü (Do=0 … Si=11), en güçlüsü 1'e ölçekli. Hepsi 0 ise ses tonal
    /// değil (perküsyon/gürültü) ya da spektrum henüz hesaplanmadı.
    /// Son vuruşun bandı: 0 bas (davul), 1 bas üstü (trampet/hi-hat).
    pub fn beat_band(&self) -> u8 {
        self.beat_band.load(Relaxed) as u8
    }

    pub fn chroma(&self) -> [f32; 12] {
        std::array::from_fn(|i| f32::from_bits(self.chroma[i].load(Relaxed)))
    }

    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Relaxed))
    }

    pub fn bass(&self) -> f32 {
        f32::from_bits(self.bass.load(Relaxed))
    }

    /// Şimdiye dek yakalanan vuruş sayısı ve sonuncusunun gücü (0..1): sayaç değiştiyse vuruş.
    pub fn beats(&self) -> (u32, f32) {
        (self.beats.load(Relaxed), f32::from_bits(self.strength.load(Relaxed)))
    }

    /// Patlama sayacı: bas enerjisi birkaç saniyelik ortalamasının çok üstüne çıktı.
    pub fn drops(&self) -> u32 {
        self.drops.load(Relaxed)
    }

    /// Şu an ölçülen sesin duyulmasına kalan süre (sn): ses kartının kuyruğunda bekleyen ses.
    /// Musluk mikserin çıkışında durur, ama yazdığı ses aygıtın tamponu boşalana dek
    /// duyulmaz; tampon derinliği cihazdan cihaza (ve Windows/macOS arasında) değişir.
    pub fn lead(&self) -> f32 {
        f32::from_bits(self.lead.load(Relaxed))
    }

    fn store(&self, level: f32, bass: f32) {
        self.level.store(level.to_bits(), Relaxed);
        self.bass.store(bass.to_bits(), Relaxed);
    }
}

/// Vuruş yakalayıcı (ses iş parçacığında, her dilimde): bas bandının ham enerjisi son ~1 sn'nin
/// ortalamasını ve dalgalanmasını belirgin aşıp yükselirken vuruş sayılır. Ham enerjiyle çalışır
/// (yüksek sesli, sıkıştırılmış kayıtlarda da doymaz) ve kare hızından bağımsızdır.
pub(crate) struct BeatDetector {
    /// ~1 sn ve ~4 sn'lik ortalamalar, ~1 sn'lik varyans.
    avg: f32,
    slow: f32,
    var: f32,
    prev: f32,
    /// Görülen dilim (ilk yarım saniye ortalamalar oturana dek vuruş yok).
    seen: u32,
    warmup: u32,
    /// Son vuruştan ve son patlamadan bu yana geçen dilim.
    since: u32,
    since_drop: u32,
    /// Vuruşlar arası en az dilim (~250 ms) ve patlamalar arası (~8 sn).
    gap: u32,
    drop_gap: u32,
    alpha: f32,
    alpha_slow: f32,
    /// Eşik: ortalamanın kaç katı ve kaç standart sapma üstü.
    ratio: f32,
    sds: f32,
}

impl BeatDetector {
    /// Bas bandı için (davul, 808): duyarlı.
    pub(crate) fn new(chunk_ms: f32) -> Self {
        Self::with(chunk_ms, 1.18, 1.1)
    }

    /// Bas üstü bant için (trampet, hi-hat): vokal ve sürekli sesler yüzünden daha seçici.
    pub(crate) fn high(chunk_ms: f32) -> Self {
        Self::with(chunk_ms, 1.6, 2.0)
    }

    fn with(chunk_ms: f32, ratio: f32, sds: f32) -> Self {
        let per_s = 1000.0 / chunk_ms;
        Self {
            avg: 0.0,
            slow: 0.0,
            var: 0.0,
            prev: 0.0,
            seen: 0,
            warmup: (per_s / 2.0) as u32,
            since: u32::MAX / 2,
            since_drop: 0,
            gap: (250.0 / chunk_ms) as u32,
            drop_gap: (8.0 * per_s) as u32,
            alpha: 1.0 / per_s,
            alpha_slow: 1.0 / (4.0 * per_s),
            ratio,
            sds,
        }
    }

    /// Bir dilimin bas enerjisi (ortalama kare). Vuruşsa gücü (0..1) ve patlama olup olmadığı.
    pub(crate) fn push(&mut self, e: f32) -> Option<(f32, bool)> {
        self.since = self.since.saturating_add(1);
        self.since_drop = self.since_drop.saturating_add(1);
        let sd = self.var.max(0.0).sqrt();
        self.seen = self.seen.saturating_add(1);
        let warm = self.seen > self.warmup;
        let beat = warm && e > 1e-6 && e > self.prev && e > self.avg * self.ratio && e > self.avg + self.sds * sd && self.since >= self.gap;
        let mut out = None;
        if beat {
            self.since = 0;
            let strength = ((e - self.avg) / (2.5 * sd + 0.6 * self.avg).max(1e-9)).clamp(0.25, 1.0);
            // Patlama: son bir saniye, son dört saniyenin çok üstünde (sessiz girişten nakarata).
            let drop = self.avg > self.slow * 1.8 && self.since_drop >= self.drop_gap;
            if drop {
                self.since_drop = 0;
            }
            out = Some((strength, drop));
        }
        let d = e - self.avg;
        self.avg += self.alpha * d;
        self.var += self.alpha * (d * d - self.var);
        // Isınırken ortalamalar hızla otursun (sıfırdan yavaşça tırmanmasın).
        if !warm {
            let k = 1.0 / self.seen as f32;
            self.avg += (e - self.avg) * k;
            self.slow += (e - self.slow) * k;
        } else {
            self.slow += self.alpha_slow * (e - self.slow);
        }
        self.prev = e;
        out
    }
}

/// Ana mikseri kurar: motora `Mixer`, çıkışa bağlamak için `Output`.
pub fn master() -> (rodio::mixer::Mixer, Output) {
    let (mixer, source) = rodio::mixer::mixer(2, MASTER_RATE);
    (mixer, Output { slot: Arc::new(std::sync::Mutex::new(source)), generation: Arc::new(AtomicU64::new(0)), dsp: Arc::new(crate::dsp::Dsp::default()), active: Arc::new(AtomicBool::new(true)), meter: Arc::default(), pulled: Arc::default() })
}

impl Output {
    /// Ana mikseri bu aygıtın mikserine bağla (öncekinden ayrılır).
    pub fn attach(&self, device_mixer: &rodio::mixer::Mixer) {
        let id = self.generation.fetch_add(1, Relaxed) + 1;
        device_mixer.add(Tap {
            slot: self.slot.clone(),
            generation: self.generation.clone(),
            id,
            buf: Vec::with_capacity(TAP_CHUNK),
            pos: 0,
            dsp: self.dsp.clone(),
            state: crate::dsp::State::new(MASTER_RATE),
            active: self.active.clone(),
            meter: self.meter.clone(),
            pulled: self.pulled.clone(),
            low: 0.0,
            beat: BeatDetector::new(CHUNK_MS),
            beat_hi: BeatDetector::high(CHUNK_MS),
            since_beat: 0,
            frames: 0,
            started: None,
            lead: 0.0,
            drift: Drift::default(),
            ring: vec![0.0; FFT_N],
            ring_pos: 0,
            fft_re: vec![0.0; FFT_N],
            fft_im: vec![0.0; FFT_N],
        });
    }
}

struct Tap {
    slot: Arc<std::sync::Mutex<rodio::mixer::MixerSource>>,
    generation: Arc<AtomicU64>,
    id: u64,
    buf: Vec<f32>,
    pos: usize,
    dsp: Arc<crate::dsp::Dsp>,
    state: crate::dsp::State,
    active: Arc<AtomicBool>,
    meter: Arc<Meter>,
    pulled: Arc<AtomicU64>,
    /// Bas bandı için tek kutuplu alçak geçiren süzgecin durumu.
    low: f32,
    /// Vuruş yakalayıcılar: bas (güçlü vuruş, patlama) ve bas üstü (trampet, hi-hat: hafif vuruş).
    beat: BeatDetector,
    beat_hi: BeatDetector,
    /// Son yayımlanan vuruştan bu yana dilim (iki bant aynı vuruşu iki kez saymasın).
    since_beat: u32,
    /// Çıkış gecikmesinin ölçümü: üretilen kare sayısı ve ilk dilimin duvar saati. Üretilen
    /// ses süresi ile geçen gerçek süre arasındaki fark, aygıtın kuyruğunda bekleyen sestir.
    frames: u64,
    started: Option<Instant>,
    /// Yumuşatılmış gecikme (sn): tek tek dilimler işletim sisteminin zamanlamasıyla titrer.
    lead: f32,
    /// Saat kayması düzeltmesi: ses kartının saati ile sistem saati arasındaki fark (onlarca
    /// ppm) ham ölçümü saatte yüzlerce ms kaydırıyor, uyku/takılma onu kalıcı bozuyordu.
    /// Her pencerenin en küçük ham değeri ilk pencereninkiyle karşılaştırılır; fark kaymadır.
    drift: Drift,
    /// Spektrum için son `FFT_N` tek kanal örnek (halka).
    ring: Vec<f32>,
    ring_pos: usize,
    /// FFT çalışma tamponları: coşku modu spektrumu sürekli isteyebilir, ses iş parçacığında
    /// her dilimde tahsis olmasın.
    fft_re: Vec<f32>,
    fft_im: Vec<f32>,
}

/// Aygıtın kuyruğunda bekleyen ses (sn): üretilen sesin süresi eksi çalma başladığından beri
/// geçen gerçek süre. Çalma gerçek zamanda aktığı için ikisi aynı hızda artar; aradaki fark
/// ilk doldurmadan kalan, yani tampon derinliğidir.
fn queued_secs(frames: u64, since_start: Duration) -> f64 {
    frames as f64 / MASTER_RATE as f64 - since_start.as_secs_f64()
}

/// Ham kuyruk ölçümünün kayması (bkz. `Tap::drift`). Çekme düzeninde (CoreAudio, WASAPI)
/// ham değer bir tampon boyunca testere dişi çizer; dişin dibi gerçekte sabittir, yalnız saat
/// farkıyla yavaşça kayar. İlk pencerenin dibi referans: sonrakilerin dibi ondan ne kadar
/// uzaklaştıysa o kadar düzeltilir (mutlak tampon derinliği korunur).
#[derive(Default)]
struct Drift {
    window_start: Option<Instant>,
    window_min: f64,
    reference: Option<f64>,
    offset: f64,
}

/// Kayma penceresi.
const DRIFT_WINDOW: Duration = Duration::from_secs(6);

impl Drift {
    fn correct(&mut self, raw: f64, now: Instant) -> f64 {
        let start = *self.window_start.get_or_insert(now);
        if self.window_min.is_nan() || raw < self.window_min || now == start {
            self.window_min = raw;
        }
        if now.duration_since(start) >= DRIFT_WINDOW {
            match self.reference {
                None => self.reference = Some(self.window_min),
                Some(r) => self.offset = self.window_min - r,
            }
            self.window_start = Some(now);
            self.window_min = raw;
        }
        raw - self.offset
    }
}

impl Tap {
    /// Çıkış gecikmesi: şimdi ölçtüğümüz sesin duyulmasına ne kadar var?
    ///
    /// Musluk mikserin çıkışındadır, ama rodio aygıtın tamponunu önceden doldurur: yazdığımız
    /// ses, o tampon boşalana dek duyulmaz. Tampon derinliği doğrudan okunamıyor, ama şöyle
    /// ölçülebilir: üretilen sesin süresi (`frames/rate`) ile çalma başladığından beri geçen
    /// gerçek süre arasındaki fark, tam da kuyrukta bekleyen sestir — çalma gerçek zamanda
    /// aktığı için ikisi aynı hızda artar, aradaki sabit fark ilk doldurmadan kalandır.
    ///
    /// Coşku efektleri bu kadar geciktirilince sesle aynı anda olur. Ölçmeden önce efektler
    /// aygıta göre 10 ms ile 300 ms arası öndeydi: "bazen tutuyor, bazen tutmuyor"un sebebi.
    fn measure_lead(&mut self) {
        let now = Instant::now();
        let started = *self.started.get_or_insert(now);
        self.frames += (TAP_CHUNK / 2) as u64;
        let queued = self.drift.correct(queued_secs(self.frames, now.duration_since(started)), now);
        // Tek dilimler işletim sisteminin zamanlamasıyla titrer; ~2 sn'lik yumuşatma ve
        // makul bir sınır (çok uzun bir sapma = aygıt uyudu/geri geldi, ölçüm bozuk).
        let want = (queued as f32).clamp(0.0, 0.5);
        let a = CHUNK_MS / 1000.0 / 2.0;
        self.lead += a * (want - self.lead);
        self.meter.lead.store(self.lead.to_bits(), Relaxed);
    }

    /// Halkadaki son `FFT_N` örneğin spektrumu (Hann pencereli), bantlara toplanır.
    fn spectrum(&mut self) {
        let n = FFT_N;
        let (re, im) = (&mut self.fft_re, &mut self.fft_im);
        for k in 0..n {
            let w = 0.5 - 0.5 * (std::f32::consts::TAU * k as f32 / (n - 1) as f32).cos();
            re[k] = self.ring[(self.ring_pos + k) % n] * w;
            im[k] = 0.0;
        }
        fft(re, im);
        let hz = MASTER_RATE as f32 / n as f32;
        let edge = |i: usize| 25.0 * (20_000.0f32 / 25.0).powf(i as f32 / SPECTRUM as f32);
        for b in 0..SPECTRUM {
            let (lo, hi) = (((edge(b) / hz) as usize).max(1), ((edge(b + 1) / hz) as usize).max(1));
            let bins = lo..=hi.max(lo).min(n / 2 - 1);
            let count = bins.clone().count().max(1) as f32;
            // Hann penceresinin genlik kaybı (×2) ve tek yanlı spektrum (×2) düzeltilir.
            let p: f32 = bins.map(|k| re[k] * re[k] + im[k] * im[k]).sum::<f32>() / count;
            let amp = 4.0 * p.sqrt() / n as f32;
            let db = 20.0 * amp.max(1e-7).log10();
            self.meter.spectrum[b].store(db.to_bits(), Relaxed);
        }
        self.chroma(n, hz);
    }

    /// Kroma: ezginin/akorun hangi notalarda olduğu. Bas gürültüsü ve tiz tıslama ayıklansın diye
    /// yalnız 110 Hz – 2 kHz arası ve yalnız yerel tepe olan bölmeler sayılır (bir notanın
    /// yayılan eteği komşu nota sınıflarını doldurmasın).
    fn chroma(&mut self, n: usize, hz: f32) {
        let c = chroma_from_fft(&self.fft_re, &self.fft_im, n, hz);
        for (i, v) in c.iter().enumerate() {
            self.meter.chroma[i].store(v.to_bits(), Relaxed);
        }
    }
}

/// FFT'den 12 nota sınıfı (Do=0 … Si=11), en güçlüsü 1'e ölçekli. Bas gürültüsü ve tiz tıslama
/// ayıklansın diye yalnız 110 Hz – 2 kHz arası ve yalnız yerel tepe olan bölmeler sayılır (bir
/// notanın yayılan eteği komşu nota sınıflarını doldurmasın).
pub(crate) fn chroma_from_fft(re: &[f32], im: &[f32], n: usize, hz: f32) -> [f32; 12] {
    let mag = |k: usize| (re[k] * re[k] + im[k] * im[k]).sqrt();
    let (lo, hi) = (((110.0 / hz) as usize).max(2), ((2093.0 / hz) as usize).min(n / 2 - 2));
    let mut acc = [0.0f32; 12];
    for k in lo..=hi {
        let m = mag(k);
        // Yalnız tepe bölmeler: komşularından büyük olanlar gerçek bir nota başıdır.
        if m <= mag(k - 1) || m < mag(k + 1) {
            continue;
        }
        // Tepe etrafında paraboliyle incelt: bölme genişliği (~21 Hz) bir yarım sesten geniş
        // olduğu için notayı bölme merkezine yuvarlamak kromayı bulandırıyordu.
        let (a, b, c) = (mag(k - 1), m, mag(k + 1));
        let d = a - 2.0 * b + c;
        let off = if d.abs() > 1e-9 { (0.5 * (a - c) / d).clamp(-0.5, 0.5) } else { 0.0 };
        let f = (k as f32 + off) * hz;
        if f <= 0.0 {
            continue;
        }
        // 12·log2(f/440) → A4'ten yarım ses uzaklık; Do = 0 olacak biçimde kaydır.
        let semis = 12.0 * (f / 440.0).log2() + 9.0;
        let pc = (semis.round() as i32).rem_euclid(12) as usize;
        acc[pc] += m;
    }
    let max = acc.iter().copied().fold(0.0f32, f32::max);
    acc.map(|v| if max > 1e-6 { v / max } else { 0.0 })
}

/// Yerinde radix-2 FFT (uzunluk 2'nin kuvveti).
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -std::f32::consts::TAU / len as f32;
        let (wr, wi) = (ang.cos(), ang.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                (cr, ci) = (cr * wr - ci * wi, cr * wi + ci * wr);
            }
        }
        len <<= 1;
    }
}

impl Iterator for Tap {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.pos == self.buf.len() {
            if self.generation.load(Relaxed) != self.id {
                return None;
            }
            self.buf.clear();
            self.pos = 0;
            self.pulled.fetch_add((TAP_CHUNK / 2) as u64, Relaxed);
            self.measure_lead();
            if !self.active.load(Relaxed) {
                self.buf.resize(TAP_CHUNK, 0.0);
                self.meter.store(0.0, 0.0);
            } else {
                {
                    let mut src = self.slot.lock().unwrap();
                    // Ana mikser hiç bitmez (şeritler sessizlik üretir); yine de bittiyse sessizlik.
                    self.buf.extend((0..TAP_CHUNK).map(|_| src.next().unwrap_or(0.0)));
                }
                self.state.process(&self.dsp, &mut self.buf);
                // Güç ölçümü: dilimin RMS'i ve ~150 Hz altının RMS'i (vuruşu bas daha iyi taşır).
                let (mut sum, mut low_sum, mut hi_sum) = (0.0f32, 0.0f32, 0.0f32);
                let want = self.meter.spectrum_want.load(Relaxed) > 0;
                for [l, r] in self.buf.as_chunks::<2>().0 {
                    let m = (l + r) * 0.5;
                    if want {
                        self.ring[self.ring_pos] = m;
                        self.ring_pos = (self.ring_pos + 1) % FFT_N;
                    }
                    sum += m * m;
                    self.low += 0.02 * (m - self.low);
                    low_sum += self.low * self.low;
                    hi_sum += (m - self.low) * (m - self.low);
                }
                if want {
                    self.meter.spectrum_want.fetch_sub(1, Relaxed);
                    self.spectrum();
                }
                let n = (self.buf.len() / 2).max(1) as f32;
                self.meter.store(((sum / n).sqrt() * 2.2).min(1.0), ((low_sum / n).sqrt() * 3.0).min(1.0));
                // Bas vuruşu tam güçle; yalnız bas üstünde yakalanan (trampet, hi-hat) yarı güçle.
                let lo = self.beat.push(low_sum / n);
                let hi = self.beat_hi.push(hi_sum / n).map(|(s, _)| (s * 0.5, false));
                self.since_beat = self.since_beat.saturating_add(1);
                if let Some((strength, drop)) = lo.or(hi)
                    && (self.since_beat as f32 * CHUNK_MS >= 180.0 || lo.is_some())
                {
                    self.since_beat = 0;
                    self.meter.beat_band.store(u32::from(lo.is_none()), Relaxed);
                    self.meter.strength.store(strength.to_bits(), Relaxed);
                    self.meter.beats.fetch_add(1, Relaxed);
                    if drop {
                        self.meter.drops.fetch_add(1, Relaxed);
                    }
                }
            }
        }
        let s = self.buf[self.pos];
        self.pos += 1;
        Some(if demo_silent() { 0.0 } else { s })
    }
}

/// Geliştirme (`SOUNDIFY_DEMO_SESSIZ`): ölçer sesi duyar, hoparlöre sessizlik gider. Tanıtım
/// kaydında coşku modu gerçek şarkıya tepki verir ama makinede ses çalmaz.
fn demo_silent() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("SOUNDIFY_DEMO_SESSIZ").is_some())
}

impl rodio::Source for Tap {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        2
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        MASTER_RATE
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

/// Sistemdeki çıkış aygıtları. `rev` her değişimde artar (arayüz yalnız değişince bakar).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Devices {
    pub rev: u64,
    /// Sistemin o anki varsayılan çıkışı (AirPods bağlanınca macOS buna geçer).
    pub default: Option<String>,
    /// Varsayılan önce.
    pub list: Vec<String>,
}

/// Aygıtları arka planda yokla: kulaklık takılınca, Bluetooth/AirPlay hoparlör bağlanınca ya
/// da ayrılınca `on_change` çağrılır. CoreAudio sorgusu ana iş parçacığını bekletmesin ve
/// boştaki uygulama her karede aygıt saymasın diye ayrı iş parçacığında, 1,5 sn arayla.
pub fn watch_devices(on_change: impl Fn() + Send + 'static) -> Arc<std::sync::Mutex<Devices>> {
    let scan = || {
        let list = output_devices();
        Devices { rev: 0, default: list.first().cloned(), list }
    };
    let shared = Arc::new(std::sync::Mutex::new(Devices { rev: 1, ..scan() }));
    let s = shared.clone();
    let _ = std::thread::Builder::new().name("ses-aygitlari".into()).spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(1500));
            let now = scan();
            let mut cur = s.lock().unwrap();
            if cur.default != now.default || cur.list != now.list {
                let rev = cur.rev + 1;
                *cur = Devices { rev, ..now };
                drop(cur);
                on_change();
            }
        }
    });
    shared
}

/// Aygıt adından türü (simge için): kulaklık, ekran, TV/AirPlay, telefon, Bluetooth, hoparlör.
pub fn device_icon(name: &str) -> crate::icons::Icon {
    use crate::icons::Icon;
    let n = name.to_lowercase();
    let has = |ws: &[&str]| ws.iter().any(|w| n.contains(w));
    if has(&["airpods", "headphone", "kulaklık", "beats", "buds", "headset", "earphone", "wh-1000", "qc35", "qc45"]) {
        Icon::Headphones
    } else if has(&["iphone", "ipad", "phone", "telefon"]) {
        Icon::Phone
    } else if has(&["airplay", "apple tv", " tv", "tv ", "television"]) {
        Icon::Television
    } else if has(&["display", "hdmi", "monitor", "displayport", "ekran"]) {
        Icon::Monitor
    } else if has(&["bluetooth", "jbl", "bose", "sonos", "marshall", "ue boom"]) {
        Icon::Bluetooth
    } else {
        Icon::Speaker
    }
}

/// Çıkış aygıtlarının adları (varsayılan önce).
pub fn output_devices() -> Vec<String> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    let host = rodio::cpal::default_host();
    let default = host.default_output_device().and_then(|d| d.name().ok());
    let mut names: Vec<String> = host.output_devices().map(|it| it.filter_map(|d| d.name().ok()).collect()).unwrap_or_default();
    names.dedup();
    if let Some(d) = default
        && let Some(i) = names.iter().position(|n| *n == d)
    {
        let x = names.remove(i);
        names.insert(0, x);
    }
    names
}

/// Sistemin şu anki varsayılan çıkışının adı.
pub fn default_output() -> Option<String> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    rodio::cpal::default_host().default_output_device().and_then(|d| d.name().ok())
}

/// Açık akışın aygıtı (adıyla; `None` varsayılan) ve son okunan çıkış gecikmesi.
static OPEN_DEVICE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
static LATENCY: std::sync::Mutex<(f32, Option<Instant>)> = std::sync::Mutex::new((0.0, None));

/// Aygıtın kendi çıkış gecikmesi (sn): sesin aygıta verilmesinden duyulmasına kadar geçen süre
/// (sürücü, güvenlik payı, G/Ç tamponu, Bluetooth kodlaması). Musluğun kuyruk ölçümü
/// (`Meter::lead`) bunu göremez; coşku efektleri bu kadar erken kalıyordu (yerleşik
/// hoparlörde ~10 ms, HDMI'da ~50 ms, Bluetooth kulaklıkta 150–250 ms). Arayüz her karede
/// sorar; aygıttan en çok iki saniyede bir okunur (aygıt değişince kendiliğinden güncellenir).
pub fn device_latency() -> f32 {
    let mut l = LATENCY.lock().unwrap();
    let now = Instant::now();
    if l.1.is_none_or(|at| now.duration_since(at) > Duration::from_secs(2)) {
        let dev = OPEN_DEVICE.lock().unwrap().clone();
        l.0 = output_latency(dev.as_deref()).unwrap_or(0.0).clamp(0.0, 0.6);
        l.1 = Some(now);
    }
    l.0
}

#[cfg(target_os = "macos")]
fn output_latency(device: Option<&str>) -> Option<f32> {
    coreaudio::latency(device)
}

#[cfg(not(target_os = "macos"))]
fn output_latency(_device: Option<&str>) -> Option<f32> {
    None
}

/// CoreAudio özellik sorguları (çerçeve cpal ile zaten bağlı; ek bağımlılık yok).
#[cfg(target_os = "macos")]
mod coreaudio {
    use std::ffi::c_void;

    #[repr(C)]
    struct Address {
        selector: u32,
        scope: u32,
        element: u32,
    }

    const fn cc(s: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*s)
    }

    const SYSTEM: u32 = 1;
    const GLOBAL: u32 = cc(b"glob");
    const OUTPUT: u32 = cc(b"outp");
    const DEFAULT_OUT: u32 = cc(b"dOut");
    const DEVICES: u32 = cc(b"dev#");
    const NAME: u32 = cc(b"lnam");
    const LATENCY: u32 = cc(b"ltnc");
    const SAFETY: u32 = cc(b"saft");
    const BUFFER: u32 = cc(b"fsiz");
    const STREAMS: u32 = cc(b"stm#");
    const RATE: u32 = cc(b"nsrt");
    const UTF8: u32 = 0x0800_0100;

    #[link(name = "CoreAudio", kind = "framework")]
    unsafe extern "C" {
        fn AudioObjectGetPropertyDataSize(id: u32, addr: *const Address, qs: u32, q: *const c_void, size: *mut u32) -> i32;
        fn AudioObjectGetPropertyData(id: u32, addr: *const Address, qs: u32, q: *const c_void, size: *mut u32, data: *mut c_void) -> i32;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringGetCString(s: *const c_void, buf: *mut u8, len: isize, enc: u32) -> u8;
        fn CFRelease(s: *const c_void);
    }

    fn get<T: Copy + Default>(id: u32, selector: u32, scope: u32) -> Option<T> {
        let addr = Address { selector, scope, element: 0 };
        let mut v = T::default();
        let mut size = std::mem::size_of::<T>() as u32;
        // SAFETY: `v` T boyunda; CoreAudio en çok `size` bayt yazar.
        let st = unsafe { AudioObjectGetPropertyData(id, &addr, 0, std::ptr::null(), &mut size, &mut v as *mut T as *mut c_void) };
        (st == 0).then_some(v)
    }

    fn list(id: u32, selector: u32, scope: u32) -> Vec<u32> {
        let addr = Address { selector, scope, element: 0 };
        let mut size = 0u32;
        // SAFETY: yalnız boyut sorulur.
        if unsafe { AudioObjectGetPropertyDataSize(id, &addr, 0, std::ptr::null(), &mut size) } != 0 {
            return Vec::new();
        }
        let mut v = vec![0u32; size as usize / 4];
        // SAFETY: tampon `size` bayt.
        let st = unsafe { AudioObjectGetPropertyData(id, &addr, 0, std::ptr::null(), &mut size, v.as_mut_ptr() as *mut c_void) };
        if st != 0 {
            return Vec::new();
        }
        v.truncate(size as usize / 4);
        v
    }

    fn name(id: u32) -> Option<String> {
        let s: usize = get::<usize>(id, NAME, GLOBAL)?;
        if s == 0 {
            return None;
        }
        let mut buf = [0u8; 256];
        // SAFETY: `s` CoreAudio'nun verdiği (sahibi bizde) CFString; kopyalanıp bırakılır.
        let ok = unsafe { CFStringGetCString(s as *const c_void, buf.as_mut_ptr(), buf.len() as isize, UTF8) };
        unsafe { CFRelease(s as *const c_void) };
        if ok == 0 {
            return None;
        }
        let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
        Some(String::from_utf8_lossy(&buf[..end]).into_owned())
    }

    pub(super) fn latency(device: Option<&str>) -> Option<f32> {
        let id = match device {
            Some(n) => list(SYSTEM, DEVICES, GLOBAL).into_iter().find(|d| name(*d).as_deref() == Some(n)),
            None => None,
        }
        .or_else(|| get::<u32>(SYSTEM, DEFAULT_OUT, GLOBAL))?;
        let rate = get::<f64>(id, RATE, GLOBAL).filter(|r| *r > 1000.0)?;
        let frames = get::<u32>(id, LATENCY, OUTPUT).unwrap_or(0) as f64
            + get::<u32>(id, SAFETY, OUTPUT).unwrap_or(0) as f64
            + get::<u32>(id, BUFFER, GLOBAL).unwrap_or(0) as f64
            + list(id, STREAMS, OUTPUT).first().and_then(|s| get::<u32>(*s, LATENCY, GLOBAL)).unwrap_or(0) as f64;
        Some((frames / rate) as f32)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn reads_a_sane_latency_when_an_output_exists() {
            // CI'da çıkış aygıtı olmayabilir: yalnız okunduysa makul aralıkta olsun.
            if let Some(l) = super::latency(None) {
                assert!((0.0..1.0).contains(&l), "gecikme {l}");
            }
        }
    }
}

/// Adı verilen aygıtta (yoksa varsayılanda) çıkış akışı aç.
pub fn open_stream(device: Option<&str>) -> Result<rodio::OutputStream, String> {
    *OPEN_DEVICE.lock().unwrap() = device.map(str::to_string);
    LATENCY.lock().unwrap().1 = None;
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    let host = rodio::cpal::default_host();
    let dev = device.and_then(|name| host.output_devices().ok()?.find(|d| d.name().ok().as_deref() == Some(name)));
    let mut stream = match dev {
        Some(d) => rodio::OutputStreamBuilder::from_device(d).and_then(|b| b.open_stream_or_fallback()),
        None => rodio::OutputStreamBuilder::open_default_stream(),
    }
    .map_err(|e| e.to_string())?;
    stream.log_on_drop(false);
    Ok(stream)
}

/// Ses çubuğu konumu (0..1) → kazanç. Kulak sesi logaritmik duyar: doğrusal kazançta çubuğun
/// alt yarısı zaten yüksek, üst yarısı neredeyse fark etmiyordu. Kare eğri her adımı eşit duyurur
/// (yarıda ≈ −12 dB, %70'te ≈ −6 dB).
pub fn perceptual(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    v * v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Çıkış gecikmesi ölçümü: aygıt önce tamponunu doldurur (musluk art arda çağrılır, gerçek
    /// zaman neredeyse hiç geçmez), sonra gerçek zamanda tüketir. Ölçülen değer tampon
    /// derinliğinde durmalı — efektleri bu kadar geciktiriyoruz.
    #[test]
    fn the_output_queue_is_measured_from_production_against_the_clock() {
        let chunk = (TAP_CHUNK / 2) as u64;
        // Ön doldurma: 8 dilim (~93 ms) neredeyse anında üretilir.
        let prefill = 8 * chunk;
        let depth = prefill as f64 / MASTER_RATE as f64;
        assert!((queued_secs(prefill, Duration::ZERO) - depth).abs() < 1e-9, "ön doldurma tampon derinliğidir");
        // Sonra gerçek zamanda akar: her dilim kendi süresi kadar sonra üretilir, fark sabit kalır.
        for i in 1..200u64 {
            let frames = prefill + i * chunk;
            let elapsed = Duration::from_secs_f64(i as f64 * chunk as f64 / MASTER_RATE as f64);
            assert!((queued_secs(frames, elapsed) - depth).abs() < 1e-6, "dilim {i}: gecikme sabit kalmalı");
        }
        // Aygıt daha derin tamponluysa ölçüm de büyür (bu yüzden sabit bir sayı yazamıyoruz).
        assert!(queued_secs(32 * chunk, Duration::ZERO) > queued_secs(prefill, Duration::ZERO));
    }

    /// Do majör akoru (Do–Mi–Sol) kromada o üç notayı yakar, ötekileri değil.
    #[test]
    fn chroma_finds_the_notes_of_a_chord() {
        let n = FFT_N;
        let hz = MASTER_RATE as f32 / n as f32;
        // Do4 261,63 / Mi4 329,63 / Sol4 392,00.
        let mut re: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / MASTER_RATE as f32;
                let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (n - 1) as f32).cos();
                w * [261.63f32, 329.63, 392.00].iter().map(|f| (std::f32::consts::TAU * f * t).sin()).sum::<f32>()
            })
            .collect();
        let mut im = vec![0.0; n];
        fft(&mut re, &mut im);
        let c = chroma_from_fft(&re, &im, n, hz);
        // Do = 0, Mi = 4, Sol = 7.
        for pc in [0usize, 4, 7] {
            assert!(c[pc] > 0.4, "akorun notası yanmalı: {pc} = {}", c[pc]);
        }
        for pc in [1usize, 3, 6, 10] {
            assert!(c[pc] < 0.2, "akorda olmayan nota sönük kalmalı: {pc} = {}", c[pc]);
        }
    }

    #[test]
    fn fft_finds_a_tone() {
        let n = 2048;
        let f = 1000.0;
        let mut re: Vec<f32> = (0..n).map(|i| (std::f32::consts::TAU * f * i as f32 / MASTER_RATE as f32).sin()).collect();
        let mut im = vec![0.0; n];
        fft(&mut re, &mut im);
        let peak = (1..n / 2).max_by(|a, b| (re[*a].hypot(im[*a])).total_cmp(&re[*b].hypot(im[*b]))).unwrap();
        let hz = peak as f32 * MASTER_RATE as f32 / n as f32;
        assert!((hz - f).abs() < 25.0, "tepe 1 kHz'de olmalı: {hz}");
        assert!(spectrum_freq(0) > 25.0 && spectrum_freq(SPECTRUM - 1) < 20_000.0);
    }

    #[test]
    fn tap_moves_between_mixers_without_double_pull() {
        let (master, out) = master();
        master.add(rodio::source::SineWave::new(440.0));
        let (a, mut a_src) = rodio::mixer::mixer(2, MASTER_RATE);
        let (b, mut b_src) = rodio::mixer::mixer(2, MASTER_RATE);
        out.attach(&a);
        let first: Vec<f32> = (0..64).map(|_| a_src.next().unwrap()).collect();
        assert!(first.iter().any(|s| s.abs() > 0.01), "ilk aygıttan ses gelmeli");
        out.attach(&b);
        // Eski musluk tamponundakini bitirip düşer; yeni aygıt sesi alır.
        let late: Vec<f32> = (0..4096).map(|_| a_src.next().unwrap_or(0.0)).collect();
        assert!(late[3000..].iter().all(|s| *s == 0.0), "eski aygıt susmalı");
        let second: Vec<f32> = (0..64).map(|_| b_src.next().unwrap()).collect();
        assert!(second.iter().any(|s| s.abs() > 0.01), "yeni aygıttan ses gelmeli");
    }

    fn pair() -> (LaneSink, LaneSource) {
        let bus = Arc::new(Bus::new());
        let (prod, cons) = HeapRb::<f32>::new(8).split();
        (
            LaneSink { prod, bus: bus.clone(), pending: Vec::new(), seen_gen: 0 },
            LaneSource { cons, bus, seen_gen: 0, frame: [0.0; 2], pos: 0, gain: 1.0 },
        )
    }

    fn conv() -> Converter {
        Converter::new(None)
    }

    #[test]
    fn frames_stay_aligned_and_underrun_is_silence() {
        let (mut sink, mut src) = pair();
        sink.write(AudioPacket::Samples(vec![0.5, -0.5, 0.25, -0.25]), &mut conv()).unwrap();
        let out: Vec<f32> = (0..6).map(|_| src.next().unwrap()).collect();
        // Kazanç 1'den başlıyor; ilk karede yumuşatma yok denecek kadar küçük.
        assert!(out[0] > 0.0 && out[1] < 0.0, "L,R sırası korunmalı: {out:?}");
        assert!(out[2] > 0.0 && out[3] < 0.0);
        assert_eq!(&out[4..], &[0.0, 0.0], "boş tampon sessizlik vermeli");
    }

    #[test]
    fn paused_write_does_not_block_and_resumes_in_order() {
        let (mut sink, mut src) = pair();
        sink.bus.set_paused(true);
        // Tampon 8 örnek; 12 örnek yazınca 4'ü pending'e kalmalı ve write hemen dönmeli.
        let t = Instant::now();
        sink.write(AudioPacket::Samples((0..12).map(|i| i as f64 / 100.0).collect()), &mut conv()).unwrap();
        assert!(t.elapsed() < Duration::from_millis(200), "duraklatılmışken write beklememeli");
        assert_eq!(sink.pending.len(), 4);
        sink.bus.set_paused(false);
        let first: Vec<f32> = (0..8).map(|_| src.next().unwrap()).collect();
        sink.write(AudioPacket::Samples(vec![]), &mut conv()).unwrap();
        let rest: Vec<f32> = (0..4).map(|_| src.next().unwrap()).collect();
        assert!(first[0] < first[2] && rest[0] > first[7], "sıra korunmalı: {first:?} {rest:?}");
    }

    #[test]
    fn flush_drops_buffered_and_pending_audio() {
        let (mut sink, mut src) = pair();
        sink.write(AudioPacket::Samples(vec![0.9; 8]), &mut conv()).unwrap();
        sink.bus.flush();
        assert_eq!(src.next(), Some(0.0), "flush sonrası eski ses çalmamalı");
    }
}

#[cfg(test)]
mod beat_tests {
    use super::BeatDetector;

    /// 120 BPM davul: her 0,5 sn'de ~80 ms'lik güçlü bas vuruşu, altında sürekli yüksek bas
    /// (sıkıştırılmış, yüksek sesli kayıt gibi). Dilim ~11,6 ms.
    fn kick_pattern(secs: f32, kick: f32, floor: f32) -> Vec<f32> {
        let chunk = 11.6;
        (0..(secs * 1000.0 / chunk) as usize)
            .map(|i| {
                let t = i as f32 * chunk % 500.0;
                let wobble = 1.0 + 0.08 * ((i as f32) * 0.37).sin();
                floor * wobble + if t < 80.0 { kick * (1.0 - t / 80.0) } else { 0.0 }
            })
            .collect()
    }

    #[test]
    fn finds_kicks_on_loud_dense_mix() {
        let mut d = BeatDetector::new(11.6);
        let beats = kick_pattern(10.0, 0.5, 0.35).into_iter().filter(|e| d.push(*e).is_some()).count();
        // 10 sn × 2 vuruş; ısınma için birkaç tanesi kaçabilir.
        assert!((16..=21).contains(&beats), "120 BPM'de ~20 vuruş beklenir: {beats}");
    }

    #[test]
    fn steady_bass_has_no_beats() {
        let mut d = BeatDetector::new(11.6);
        let beats = kick_pattern(10.0, 0.0, 0.4).into_iter().filter(|e| d.push(*e).is_some()).count();
        assert_eq!(beats, 0);
    }

    #[test]
    fn quiet_intro_then_chorus_is_a_drop() {
        let mut d = BeatDetector::new(11.6);
        let mut drops = 0;
        for e in kick_pattern(6.0, 0.02, 0.01).into_iter().chain(kick_pattern(4.0, 0.6, 0.3)) {
            if let Some((_, true)) = d.push(e) {
                drops += 1;
            }
        }
        assert_eq!(drops, 1, "sessiz girişten nakarata bir patlama");
    }

    /// Gerçek bir kayıtta dene: `SOUNDIFY_TEST_AUDIO=<dosya>`; vuruş sayısını ve dakikadaki
    /// vuruşu yazar (gerçek çalmadaki gibi: aynı süzgeç, aynı dilim).
    #[test]
    #[ignore]
    fn real_recording() {
        use rodio::Source;
        let Some(path) = std::env::var_os("SOUNDIFY_TEST_AUDIO") else {
            return;
        };
        let f = std::fs::File::open(path).unwrap();
        let dec = rodio::Decoder::new(std::io::BufReader::new(f)).unwrap();
        let (ch, rate) = (dec.channels() as usize, dec.sample_rate() as f32);
        let samples: Vec<f32> = dec.collect();
        let frames = 512;
        let mut d = BeatDetector::new(frames as f32 * 1000.0 / rate);
        let mut dh = BeatDetector::high(frames as f32 * 1000.0 / rate);
        let mut soft = 0;
        let mut low = 0.0f32;
        let coef = 0.02 * 44_100.0 / rate;
        let (mut beats, mut drops) = (0, 0);
        let mut times = Vec::new();
        for (ci, chunk) in samples.chunks(frames * ch).enumerate() {
            let (mut e, mut hi) = (0.0, 0.0);
            for fr in chunk.chunks(ch) {
                let m = fr.iter().sum::<f32>() / ch as f32;
                low += coef * (m - low);
                e += low * low;
                hi += (m - low) * (m - low);
            }
            let e = e / (chunk.len() / ch).max(1) as f32;
            let hi = hi / (chunk.len() / ch).max(1) as f32;
            if let Some(out) = std::env::var_os("SOUNDIFY_TEST_AUDIO_DUMP") {
                use std::io::Write;
                let mut f = std::fs::OpenOptions::new().create(true).append(true).open(out).unwrap();
                let _ = writeln!(f, "{e} {hi}");
            }
            if dh.push(hi).is_some() {
                soft += 1;
            }
            if let Some((_, drop)) = d.push(e) {
                beats += 1;
                drops += drop as u32;
                times.push(ci as f32 * frames as f32 / rate);
            }
        }
        let secs = samples.len() as f32 / ch as f32 / rate;
        let gaps: Vec<f32> = times.windows(2).map(|w| w[1] - w[0]).collect();
        let mut sorted = gaps.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
        println!("{secs:.0} sn, {beats} bas vuruşu ({:.0}/dk), ortanca aralık {median:.3} sn, {soft} hafif vuruş ({:.0}/dk), {drops} patlama", beats as f32 / secs * 60.0, soft as f32 / secs * 60.0);
        assert!(beats as f32 / secs > 0.5, "müzikte vuruş yakalanmalı");
    }
}
