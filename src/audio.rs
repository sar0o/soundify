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
}

impl Bus {
    fn new() -> Self {
        Self { gain: AtomicU32::new(1f32.to_bits()), paused: AtomicBool::new(false), flush_gen: AtomicU64::new(0) }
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
}

/// Çıkışa giden sesin kısa pencereli gücü: genel RMS ve bas bandının RMS'i (0..1, f32 bitleri).
/// Musluk her ~10 ms'lik dilimde yazar, arayüz her karede okur; kilit yok.
#[derive(Default)]
pub struct Meter {
    level: std::sync::atomic::AtomicU32,
    bass: std::sync::atomic::AtomicU32,
}

impl Meter {
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Relaxed))
    }

    pub fn bass(&self) -> f32 {
        f32::from_bits(self.bass.load(Relaxed))
    }

    fn store(&self, level: f32, bass: f32) {
        self.level.store(level.to_bits(), Relaxed);
        self.bass.store(bass.to_bits(), Relaxed);
    }
}

/// Ana mikseri kurar: motora `Mixer`, çıkışa bağlamak için `Output`.
pub fn master() -> (rodio::mixer::Mixer, Output) {
    let (mixer, source) = rodio::mixer::mixer(2, MASTER_RATE);
    (mixer, Output { slot: Arc::new(std::sync::Mutex::new(source)), generation: Arc::new(AtomicU64::new(0)), dsp: Arc::new(crate::dsp::Dsp::default()), active: Arc::new(AtomicBool::new(true)), meter: Arc::default() })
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
            low: 0.0,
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
    /// Bas bandı için tek kutuplu alçak geçiren süzgecin durumu.
    low: f32,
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
                let (mut sum, mut low_sum) = (0.0f32, 0.0f32);
                for [l, r] in self.buf.as_chunks::<2>().0 {
                    let m = (l + r) * 0.5;
                    sum += m * m;
                    self.low += 0.02 * (m - self.low);
                    low_sum += self.low * self.low;
                }
                let n = (self.buf.len() / 2).max(1) as f32;
                self.meter.store(((sum / n).sqrt() * 2.2).min(1.0), ((low_sum / n).sqrt() * 3.0).min(1.0));
            }
        }
        let s = self.buf[self.pos];
        self.pos += 1;
        Some(s)
    }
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

/// Adı verilen aygıtta (yoksa varsayılanda) çıkış akışı aç.
pub fn open_stream(device: Option<&str>) -> Result<rodio::OutputStream, String> {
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

