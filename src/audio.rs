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

#[cfg(test)]
mod tests {
    use super::*;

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
