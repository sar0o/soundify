//! SoundCloud'u indirme bitmeden çalmak. Parça HLS (parçalı MP4/AAC) olarak gelir; eskiden
//! bütün parçalar inmeden ses başlamıyordu (2–3 sn). Şimdi:
//!
//! 1. İndirici HLS parçalarını `Download`'a koyar (altısı birden iner). Çalmanın ihtiyaç
//!    duyduğu parça (`want`) önce iner: atlamada indirme o noktadan sürer.
//! 2. İstenen parça gelince ayrı bir çözücü iş parçacığı "başlangıç (init) + o parça + sonrası"
//!    akışını okuyarak çözer (symphonia parçalı MP4'ü atlamasız akıştan okuyabiliyor). Veri
//!    henüz gelmediyse bu iş parçacığı bekler.
//! 3. Ses çıkışı (`Streamed`) çözülen örnekleri sınırlı bir kuyruktan alır; kuyruk boşsa sessizlik
//!    verir, hiç beklemez: ağ yavaşlasa da ses kartının geri çağrısı tıkanmaz.
//!
//! Atlama indirme bitmeden de olur: istenen anın düştüğü parçadan yeni bir akış kurulur, parçanın
//! içindeki fark çözücüde atılır. İndirme bitince bütün veri motora verilir; sonraki atlamalar o
//! veriden kurulur.

use std::{
    collections::HashSet,
    io::{Read, Seek, SeekFrom},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{Receiver, SyncSender, TryRecvError, sync_channel},
    },
    time::Duration,
};

use rodio::Source;

/// İnmekte olan parçanın verisi (paylaşımlı, büyüyen).
#[derive(Default)]
pub struct Download {
    parts: Mutex<Parts>,
    grew: Condvar,
    /// İndirme bitti (başarılı ya da değil): okuyucu artık beklemez.
    done: AtomicBool,
    /// Dinleyen kalmadı (parça değişti): indirme ve çözme durur.
    cancelled: AtomicBool,
    /// Çalmanın beklediği an (ms): indirici önce o anın düştüğü parçayı ve sonrasını indirir.
    want_ms: AtomicU64,
}

#[derive(Default)]
struct Parts {
    init: Vec<u8>,
    /// Başlangıç parçası geldi (ya da hiç yok): okuyucu ses parçalarına geçebilir.
    init_set: bool,
    /// Ses parçaları sırayla; `None` = henüz inmedi.
    segs: Vec<Option<Vec<u8>>>,
    /// Her ses parçasının başladığı an (ms, listedeki sürelerden); planlı indirmede dolu.
    starts: Vec<u64>,
    /// Parça listesi baştan biliniyor (`plan`); bilinmiyorsa parçalar sırayla eklenir (`push`).
    planned: bool,
}

impl Parts {
    /// `ms` anının düştüğü parça ve parçanın içindeki fark (planlı indirmede).
    fn seg_at(&self, ms: u64) -> Option<(usize, u64)> {
        if !self.planned || self.starts.is_empty() {
            return None;
        }
        let i = self.starts.partition_point(|s| *s <= ms).saturating_sub(1);
        Some((i, ms - self.starts[i]))
    }
}

impl Download {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Sıradaki parçayı ekle (parça listesi bilinmeden). `media`: başlangıç (init) değil, ses
    /// taşıyan parça.
    pub fn push(&self, bytes: &[u8], media: bool) {
        let mut p = self.parts.lock().unwrap();
        if media {
            p.init_set = true;
            p.segs.push(Some(bytes.to_vec()));
        } else {
            p.init.extend_from_slice(bytes);
            p.init_set = true;
        }
        drop(p);
        self.grew.notify_all();
    }

    /// Parça listesi: her ses parçasının süresi (ms). Parçalar sonra `put` ile, herhangi bir
    /// sırayla gelir.
    pub fn plan(&self, durations: &[u64]) {
        let mut p = self.parts.lock().unwrap();
        let mut at = 0;
        p.starts = durations
            .iter()
            .map(|d| {
                let s = at;
                at += d;
                s
            })
            .collect();
        p.segs = vec![None; durations.len()];
        p.planned = true;
        drop(p);
        self.grew.notify_all();
    }

    pub fn set_init(&self, bytes: Vec<u8>) {
        let mut p = self.parts.lock().unwrap();
        p.init = bytes;
        p.init_set = true;
        drop(p);
        self.grew.notify_all();
    }

    pub fn put(&self, i: usize, bytes: Vec<u8>) {
        let mut p = self.parts.lock().unwrap();
        if let Some(slot) = p.segs.get_mut(i) {
            *slot = Some(bytes);
        }
        drop(p);
        self.grew.notify_all();
    }

    /// Çalma `ms`'ten sürecek: indirici önce oradan indirsin.
    pub fn want(&self, ms: u64) {
        self.want_ms.store(ms, Ordering::Release);
    }

    /// İndirilecek sıradaki parça: çalmanın beklediği yerden ileriye, sonra baştan eksikler.
    pub fn next_missing(&self, busy: &HashSet<usize>) -> Option<usize> {
        let p = self.parts.lock().unwrap();
        let from = p.seg_at(self.want_ms.load(Ordering::Acquire)).map_or(0, |s| s.0);
        let free = |i: &usize| p.segs[*i].is_none() && !busy.contains(i);
        (from..p.segs.len()).find(free).or_else(|| (0..from).find(free))
    }

    pub fn finish(&self) {
        self.done.store(true, Ordering::Release);
        self.grew.notify_all();
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.grew.notify_all();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    /// Çalmaya başlanabilir: beklenen anın parçası (planlı değilse herhangi bir ses parçası) geldi.
    pub fn started(&self) -> bool {
        let p = self.parts.lock().unwrap();
        if !p.init_set {
            return false;
        }
        match p.seg_at(self.want_ms.load(Ordering::Acquire)) {
            Some((i, _)) => p.segs[i].is_some(),
            None => !p.planned && !p.segs.is_empty(),
        }
    }

    /// Bütün veri (indirme bitince motor atlamalar için saklar): başlangıç + inen ses parçaları
    /// sırayla. Eksik parça varsa ondan öncesi.
    pub fn snapshot(&self) -> Vec<u8> {
        let p = self.parts.lock().unwrap();
        // Kapasite önceden: extend büyüdükçe iki katına çıkıp boyun iki katına yakın yer tutabiliyordu.
        let n = p.init.len() + p.segs.iter().map_while(|s| s.as_ref().map(|b| b.len())).sum::<usize>();
        let mut out = Vec::with_capacity(n);
        out.extend_from_slice(&p.init);
        for s in &p.segs {
            match s {
                Some(b) => out.extend_from_slice(b),
                None => break,
            }
        }
        out
    }

    /// İnen verinin toplam boyu (kopyalamadan).
    pub fn size(&self) -> usize {
        let p = self.parts.lock().unwrap();
        p.init.len() + p.segs.iter().map_while(|s| s.as_ref().map(|b| b.len())).sum::<usize>()
    }
}

/// MP4 kutuları: (tür, içerik). Bozuk/eksik kutuda durur.
fn boxes(mut b: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    std::iter::from_fn(move || {
        if b.len() < 8 {
            return None;
        }
        let size = u32::from_be_bytes(b[..4].try_into().ok()?) as usize;
        let kind: [u8; 4] = b[4..8].try_into().ok()?;
        let (head, size) = if size == 1 && b.len() >= 16 { (16, u64::from_be_bytes(b[8..16].try_into().ok()?) as usize) } else { (8, size) };
        if size < head || size > b.len() {
            return None;
        }
        let body = &b[head..size];
        b = &b[size..];
        Some((kind, body))
    })
}

fn child<'a>(b: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(b).find(|(k, _)| k == kind).map(|(_, v)| v)
}

/// Parçalı MP4 ses parçasının gerçek başlangıç anı (sn): `moof/traf/tfdt` ÷ `mdhd` zaman ölçeği.
fn fragment_start(init: &[u8], seg: &[u8]) -> Option<f64> {
    let mdhd = child(child(child(child(init, b"moov")?, b"trak")?, b"mdia")?, b"mdhd")?;
    let scale = match mdhd.first()? {
        1 => u32::from_be_bytes(mdhd.get(20..24)?.try_into().ok()?),
        _ => u32::from_be_bytes(mdhd.get(12..16)?.try_into().ok()?),
    };
    let tfdt = child(child(child(seg, b"moof")?, b"traf")?, b"tfdt")?;
    let t = match tfdt.first()? {
        1 => u64::from_be_bytes(tfdt.get(4..12)?.try_into().ok()?),
        _ => u32::from_be_bytes(tfdt.get(4..8)?.try_into().ok()?) as u64,
    };
    (scale > 0).then(|| t as f64 / scale as f64)
}

/// "Başlangıç + `from`. ses parçası + sonrası" akışını okuyan, veri yoksa bekleyen okuyucu (yalnız
/// çözücü iş parçacığında). Konum bu sanal akışta.
struct Reader {
    dl: Arc<Download>,
    from: usize,
    /// Okunan dilim (0 = başlangıç, k = `from + k − 1`. ses parçası) ve dilimdeki konum.
    piece: usize,
    off: usize,
    pos: u64,
    /// Bu okuyucunun akışı kapandı (atlamada yenisi kuruldu): indirme sürse de dur.
    stop: Arc<AtomicBool>,
}

impl Reader {
    fn new(dl: Arc<Download>, from: usize, stop: Arc<AtomicBool>) -> Self {
        Self { dl, from, piece: 0, off: 0, pos: 0, stop }
    }

    fn halted(&self) -> bool {
        self.dl.is_cancelled() || self.stop.load(Ordering::Acquire)
    }
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut p = self.dl.parts.lock().unwrap();
        loop {
            if self.halted() {
                return Ok(0);
            }
            let done = self.dl.done.load(Ordering::Acquire);
            let bytes: Option<&[u8]> = if self.piece == 0 {
                if p.init_set { Some(&p.init) } else { None }
            } else {
                let i = self.from + self.piece - 1;
                match p.segs.get(i) {
                    Some(Some(b)) => Some(b),
                    // Planlı listenin sonu: akış bitti.
                    None if p.planned => return Ok(0),
                    _ => None,
                }
            };
            match bytes {
                Some(b) if self.off < b.len() => {
                    let n = buf.len().min(b.len() - self.off);
                    buf[..n].copy_from_slice(&b[self.off..self.off + n]);
                    self.off += n;
                    self.pos += n as u64;
                    return Ok(n);
                }
                Some(_) => {
                    self.piece += 1;
                    self.off = 0;
                    continue;
                }
                None if done => return Ok(0),
                None => {}
            }
            p = self.dl.grew.wait_timeout(p, Duration::from_millis(500)).unwrap().0;
        }
    }
}

impl Seek for Reader {
    // Çözücü atlamasız kipte yalnız konumunu sorar; ileri atlamayı okuyup atarak yapar.
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let target = match to {
            SeekFrom::Start(p) => p as i64,
            SeekFrom::Current(d) => self.pos as i64 + d,
            SeekFrom::End(_) => return Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "akışın sonu henüz bilinmiyor")),
        };
        if target < self.pos as i64 {
            // Geri: inmiş dilimlerde baştan say.
            let (piece, off) = {
                let p = self.dl.parts.lock().unwrap();
                let mut left = target.max(0) as usize;
                let mut piece = 0;
                loop {
                    let len = if piece == 0 { p.init.len() } else { p.segs.get(self.from + piece - 1).and_then(|s| s.as_ref()).map_or(0, |b| b.len()) };
                    // Henüz inmemiş dilimde dur (boş başlangıç atlanır).
                    if left < len || (len == 0 && piece > 0) {
                        break (piece, left);
                    }
                    left -= len;
                    piece += 1;
                }
            };
            if target < 0 {
                return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "negatif konum"));
            }
            (self.piece, self.off, self.pos) = (piece, off, target as u64);
            return Ok(self.pos);
        }
        let mut skip = (target as u64 - self.pos) as usize;
        let mut sink = [0u8; 4096];
        while skip > 0 {
            let n = self.read(&mut sink[..skip.min(4096)])?;
            if n == 0 {
                break;
            }
            skip -= n;
        }
        Ok(self.pos)
    }
}

/// Çözülmüş örnek parçası: kuyruk ~1,5 sn ses tutar.
const CHUNK: usize = 2048;
const QUEUE: usize = 72;

/// Ses çıkışına giden kaynak: çözücü iş parçacığının örneklerini çalar.
pub struct Streamed {
    rx: Receiver<Vec<f32>>,
    cur: Vec<f32>,
    at: usize,
    channels: u16,
    rate: u32,
    /// Çözücüsünü durdurur (indirmeyi değil: atlamada aynı indirmeden yeni akış kurulur).
    stop: Arc<AtomicBool>,
    ended: bool,
}

impl Streamed {
    /// Baştan çal (başlık okunana dek bekler; ilk ses parçası gelmiş olmalı).
    pub fn start(dl: Arc<Download>) -> Result<Self, String> {
        Self::start_at(dl, 0)
    }

    /// `ms`'ten çal: o anın düştüğü HLS parçasından okunur, parçanın içindeki fark çözücüde
    /// atılır. Parça listesi bilinmiyorsa baştan.
    pub fn start_at(dl: Arc<Download>, ms: u64) -> Result<Self, String> {
        dl.want(ms);
        let (from, skip_ms) = dl.parts.lock().unwrap().seg_at(ms).unwrap_or((0, 0));
        let (info_tx, info_rx) = sync_channel::<Result<(u16, u32), String>>(1);
        let (tx, rx): (SyncSender<Vec<f32>>, Receiver<Vec<f32>>) = sync_channel(QUEUE);
        let stop = Arc::new(AtomicBool::new(false));
        let reader = Reader::new(dl.clone(), from, stop.clone());
        let dl = dl.clone();
        std::thread::Builder::new()
            .name("sc-cozucu".into())
            .spawn(move || {
                let dec = match rodio::Decoder::builder().with_data(reader).with_hint("mp4").with_seekable(false).build() {
                    Ok(d) => d,
                    Err(e) => {
                        let _ = info_tx.send(Err(e.to_string()));
                        return;
                    }
                };
                let (channels, rate) = (dec.channels(), dec.sample_rate());
                let _ = info_tx.send(Ok((channels, rate)));
                // Parçanın başından istenen ana kadarki örnekler atılır. Parçanın gerçek başı
                // MP4 başlığından (tfdt); listedeki süreler yuvarlanmış, uzun miksde kayar.
                let exact = {
                    let p = dl.parts.lock().unwrap();
                    p.segs.get(from).and_then(|s| s.as_deref()).and_then(|seg| fragment_start(&p.init, seg))
                };
                let skip_s = match exact {
                    Some(start) if from > 0 => (ms as f64 / 1000.0 - start).max(0.0),
                    _ => skip_ms as f64 / 1000.0,
                };
                let mut skip = (skip_s * rate as f64).round() as usize * channels as usize;
                let mut chunk = Vec::with_capacity(CHUNK);
                for s in dec {
                    if skip > 0 {
                        skip -= 1;
                        continue;
                    }
                    chunk.push(s);
                    if chunk.len() == CHUNK && tx.send(std::mem::replace(&mut chunk, Vec::with_capacity(CHUNK))).is_err() {
                        return;
                    }
                }
                if !chunk.is_empty() {
                    let _ = tx.send(chunk);
                }
            })
            .map_err(|e| e.to_string())?;
        let (channels, rate) = info_rx.recv_timeout(Duration::from_secs(20)).map_err(|_| "çözücü yanıt vermedi".to_string())??;
        Ok(Self { rx, cur: Vec::new(), at: 0, channels, rate, stop, ended: false })
    }
}

impl Drop for Streamed {
    fn drop(&mut self) {
        // Akış kapandı (parça değişti ya da atlandı): çözücü dursun. İndirmeyi motor durdurur.
        self.stop.store(true, Ordering::Release);
    }
}

impl Iterator for Streamed {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.at >= self.cur.len() {
            if self.ended {
                return None;
            }
            match self.rx.try_recv() {
                Ok(c) => {
                    self.cur = c;
                    self.at = 0;
                }
                // Ağ yetişemedi: beklemek yerine kısa sessizlik (ses kartı tıkanmaz).
                Err(TryRecvError::Empty) => return Some(0.0),
                Err(TryRecvError::Disconnected) => {
                    self.ended = true;
                    return None;
                }
            }
        }
        let s = self.cur.get(self.at).copied();
        self.at += 1;
        s
    }
}

impl Source for Streamed {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> rodio::ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        self.rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reader_waits_for_data_and_stops_at_finish() {
        let dl = Download::new();
        let mut r = Reader::new(dl.clone(), 0, Arc::default());
        let feeder = {
            let dl = dl.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(30));
                dl.push(b"abc", true);
                std::thread::sleep(Duration::from_millis(30));
                dl.push(b"de", true);
                dl.finish();
            })
        };
        let mut out = Vec::new();
        r.read_to_end(&mut out).unwrap();
        feeder.join().unwrap();
        assert_eq!(out, b"abcde");
    }

    /// Planlı indirme: parçalar herhangi bir sırayla gelir; okuyucu istenen parçadan başlar,
    /// eksik parçayı bekler; indirici önce çalmanın beklediği yeri indirir.
    #[test]
    fn planned_download_streams_from_any_segment() {
        let dl = Download::new();
        dl.plan(&[4_000, 4_000, 4_000, 4_000]);
        dl.set_init(b"I".to_vec());
        dl.want(9_500);
        assert!(!dl.started());
        assert_eq!(dl.next_missing(&HashSet::new()), Some(2), "önce atlanılan parça");
        assert_eq!(dl.next_missing(&HashSet::from([2, 3])), Some(0), "sonra baştaki eksikler");
        dl.put(2, b"cc".to_vec());
        assert!(dl.started());
        let (from, skip) = dl.parts.lock().unwrap().seg_at(9_500).unwrap();
        assert_eq!((from, skip), (2, 1_500));
        let mut r = Reader::new(dl.clone(), from, Arc::default());
        let feeder = {
            let dl = dl.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(30));
                dl.put(3, b"dd".to_vec());
                dl.put(0, b"aa".to_vec());
                dl.put(1, b"bb".to_vec());
                dl.finish();
            })
        };
        let mut out = Vec::new();
        r.read_to_end(&mut out).unwrap();
        feeder.join().unwrap();
        assert_eq!(out, b"Iccdd", "başlangıç + atlanılan parçadan sonrası");
        assert_eq!(dl.snapshot(), b"Iaabbccdd", "bütün veri sırayla");
        // Geri atlama inmiş dilimlerde.
        assert_eq!(r.seek(SeekFrom::Start(1)).unwrap(), 1);
        let mut b = [0u8; 2];
        r.read_exact(&mut b).unwrap();
        assert_eq!(&b, b"cc");
    }

    #[test]
    fn stopped_reader_returns_eof() {
        let dl = Download::new();
        dl.push(b"x", false);
        let stop = Arc::new(AtomicBool::new(true));
        let mut r = Reader::new(dl, 0, stop);
        let mut b = [0u8; 4];
        assert_eq!(r.read(&mut b).unwrap(), 0);
    }

    #[test]
    fn cancelled_reader_returns_eof() {
        let dl = Download::new();
        dl.push(b"x", false);
        dl.cancel();
        let mut r = Reader::new(dl, 0, Arc::default());
        let mut b = [0u8; 4];
        assert_eq!(r.read(&mut b).unwrap(), 0);
    }

    /// Gerçek SoundCloud parçasıyla: ortadaki bir HLS parçasından kurulan akış (atlama) bütün
    /// dosyanın çözümüyle aynı anı aynı örneklerle çalmalı.
    /// `SOUNDIFY_SC_PARCA=<kimlik> cargo test --lib segment_start_matches_full_decode -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn segment_start_matches_full_decode() {
        let id = std::env::var("SOUNDIFY_SC_PARCA").unwrap_or_else(|_| "1043011249".into());
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let dl = Download::new();
        rt.block_on(async {
            let sc = crate::soundcloud::SoundCloud::connect().await.unwrap();
            sc.stream_audio(&id, dl.clone()).await.unwrap();
        });
        let data = dl.snapshot();
        let full: Vec<f32> = rodio::Decoder::builder().with_data(std::io::Cursor::new(data.clone())).with_byte_len(data.len() as u64).with_hint("mp4").with_seekable(true).build().unwrap().collect();
        let (n_seg, starts) = {
            let p = dl.parts.lock().unwrap();
            (p.segs.len(), p.starts.clone())
        };
        let (rate, ch) = {
            let d = rodio::Decoder::builder().with_data(std::io::Cursor::new(data.clone())).with_byte_len(data.len() as u64).with_hint("mp4").build().unwrap();
            (d.sample_rate() as usize, d.channels() as usize)
        };
        println!("{n_seg} parça, {} sn, {rate} Hz {ch} kanal", full.len() / ch / rate);
        let p = dl.parts.lock().unwrap();
        let exact: Vec<f64> = p.segs.iter().map(|s| fragment_start(&p.init, s.as_deref().unwrap()).unwrap()).collect();
        drop(p);
        println!("liste başları {:?}\ngerçek başlar {:?}", &starts[..4], &exact[..4]);
        for k in [1, n_seg / 2, n_seg - 2] {
            let at = starts[k] + 1_234;
            let src = Streamed::start_at(dl.clone(), at).unwrap();
            let got: Vec<f32> = src.rx.iter().flatten().collect();
            let want_from = (at as usize * rate / 1000) * ch;
            // Parça başları listedeki (ms'ye yuvarlanmış) sürelerden: birkaç örneklik kayma olur.
            // Kayma bulunup ölçülür; kaydırınca ses birebir aynı olmalı (ilk AAC çerçevesi önceki
            // çerçeveyle örtüşmeden çözülür: o kısa geçiş sayılmaz).
            let lag = {
                let w0 = 8192 * ch;
                let win = &got[w0..w0 + 4096 * ch];
                (-3000i64..=3000)
                    .min_by(|a, b| {
                        let err = |l: i64| -> f32 {
                            let st = (want_from as i64 + w0 as i64 + l * ch as i64) as usize;
                            win.iter().zip(&full[st..st + win.len()]).map(|(x, y)| (x - y).abs()).sum()
                        };
                        err(*a).total_cmp(&err(*b))
                    })
                    .unwrap()
            };
            let want = &full[(want_from as i64 + lag * ch as i64) as usize..];
            let skip = 4096 * ch;
            let len = 200_000.min(got.len().saturating_sub(skip)).min(want.len().saturating_sub(skip));
            let diff: f32 = (0..len).map(|i| (got[skip + i] - want[skip + i]).abs()).fold(0.0, f32::max);
            println!("parça {k} ({at} ms): akış {} örnek, beklenen {}, kayma {lag} çerçeve ({:.2} ms), kaydırınca en büyük fark {diff:.5}", got.len(), want.len(), lag as f64 * 1000.0 / rate as f64);
            assert!(lag.abs() <= 2, "parçanın gerçek başından atlanmalı (en çok 2 örnek)");
            assert!(got.len().abs_diff(want.len()) <= 2 * 1024 * ch, "örnek sayısı tutmalı");
            assert!(diff < 0.02, "aynı an aynı ses olmalı");
        }
    }

    /// Gerçek SoundCloud verisiyle: akıştan (parça parça beslenerek) çözülen örnek sayısı
    /// bütün dosyadan çözülenle aynı olmalı.
    /// `SOUNDIFY_SC_DOKUM=<dosya> cargo test --lib stream_decodes_like_full_file -- --ignored`
    #[test]
    #[ignore]
    fn stream_decodes_like_full_file() {
        let path = std::env::var("SOUNDIFY_SC_DOKUM").expect("SOUNDIFY_SC_DOKUM");
        let data = std::fs::read(path).unwrap();
        let full: usize = rodio::Decoder::builder().with_data(std::io::Cursor::new(data.clone())).with_byte_len(data.len() as u64).with_hint("mp4").with_seekable(true).build().unwrap().count();
        let dl = Download::new();
        let feed = {
            let (dl, data) = (dl.clone(), data.clone());
            std::thread::spawn(move || {
                for (i, c) in data.chunks(64 * 1024).enumerate() {
                    dl.push(c, i > 0);
                    std::thread::sleep(Duration::from_millis(2));
                }
                dl.finish();
            })
        };
        while !dl.started() {
            std::thread::sleep(Duration::from_millis(1));
        }
        let src = Streamed::start(dl).unwrap();
        // Çözücü kuyruğunu doğrudan boşalt (ses kartı yerine): bekleme sessizliği sayılmaz.
        let n: usize = src.rx.iter().map(|c| c.len()).sum();
        feed.join().unwrap();
        println!("tam {full} örnek, akış {n} örnek");
        assert_eq!(full, n);
    }
}
