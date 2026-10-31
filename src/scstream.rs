//! SoundCloud'u indirme bitmeden çalmak. Parça HLS (parçalı MP4/AAC) olarak gelir; eskiden
//! bütün parçalar inmeden ses başlamıyordu (2–3 sn). Şimdi:
//!
//! 1. İndirici parçaları sırayla `Download` tamponuna ekler (sıra korunur, eşzamanlı indirilir).
//! 2. İlk parça gelince ayrı bir çözücü iş parçacığı tampondan okuyarak çözmeye başlar
//!    (symphonia parçalı MP4'ü atlamasız akıştan okuyabiliyor). Veri henüz gelmediyse bu iş
//!    parçacığı bekler.
//! 3. Ses çıkışı (`Streamed`) çözülen örnekleri sınırlı bir kuyruktan alır; kuyruk boşsa sessizlik
//!    verir, hiç beklemez: ağ yavaşlasa da ses kartının geri çağrısı tıkanmaz.
//!
//! İndirme bitince bütün veri motora verilir; atlama (seek) eskisi gibi o veriden kurulur.

use std::{
    io::{Read, Seek, SeekFrom},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, SyncSender, TryRecvError, sync_channel},
    },
    time::Duration,
};

use rodio::Source;

/// İnmekte olan parçanın verisi (paylaşımlı, büyüyen).
#[derive(Default)]
pub struct Download {
    data: Mutex<Vec<u8>>,
    grew: Condvar,
    /// İndirme bitti (başarılı ya da değil): okuyucu artık beklemez.
    done: AtomicBool,
    /// Dinleyen kalmadı (parça değişti): indirme ve çözme durur.
    cancelled: AtomicBool,
    /// Tamponda en az bir medya parçası var (çözmeye başlanabilir).
    started: AtomicBool,
}

impl Download {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Sıradaki parçayı ekle. `media`: başlangıç (init) değil, ses taşıyan parça.
    pub fn push(&self, bytes: &[u8], media: bool) {
        self.data.lock().unwrap().extend_from_slice(bytes);
        if media {
            self.started.store(true, Ordering::Release);
        }
        self.grew.notify_all();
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

    pub fn started(&self) -> bool {
        self.started.load(Ordering::Acquire)
    }

    /// Bütün veri (indirme bitince motor atlamalar için saklar).
    pub fn snapshot(&self) -> Vec<u8> {
        self.data.lock().unwrap().clone()
    }
}

/// Tampondan sırayla okuyan, veri yoksa bekleyen okuyucu (yalnız çözücü iş parçacığında).
struct Reader {
    dl: Arc<Download>,
    pos: usize,
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut data = self.dl.data.lock().unwrap();
        loop {
            if self.dl.is_cancelled() {
                return Ok(0);
            }
            if self.pos < data.len() {
                let n = buf.len().min(data.len() - self.pos);
                buf[..n].copy_from_slice(&data[self.pos..self.pos + n]);
                self.pos += n;
                return Ok(n);
            }
            if self.dl.done.load(Ordering::Acquire) {
                return Ok(0);
            }
            data = self.dl.grew.wait_timeout(data, Duration::from_millis(500)).unwrap().0;
        }
    }
}

impl Seek for Reader {
    // Çözücü atlamasız kipte yalnız konumunu sorar; ileri atlamayı okuyarak yapar.
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let target = match to {
            SeekFrom::Start(p) => p as i64,
            SeekFrom::Current(d) => self.pos as i64 + d,
            SeekFrom::End(_) => return Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "akışın sonu henüz bilinmiyor")),
        };
        if target < 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "negatif konum"));
        }
        self.pos = target as usize;
        Ok(self.pos as u64)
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
    dl: Arc<Download>,
    ended: bool,
}

impl Streamed {
    /// Çözücüyü başlat (başlık okunana dek bekler; ilk medya parçası gelmiş olmalı).
    pub fn start(dl: Arc<Download>) -> Result<Self, String> {
        let (info_tx, info_rx) = sync_channel::<Result<(u16, u32), String>>(1);
        let (tx, rx): (SyncSender<Vec<f32>>, Receiver<Vec<f32>>) = sync_channel(QUEUE);
        let reader = Reader { dl: dl.clone(), pos: 0 };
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
                let _ = info_tx.send(Ok((dec.channels(), dec.sample_rate())));
                let mut chunk = Vec::with_capacity(CHUNK);
                for s in dec {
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
        Ok(Self { rx, cur: Vec::new(), at: 0, channels, rate, dl, ended: false })
    }
}

impl Drop for Streamed {
    fn drop(&mut self) {
        // Çalma bitti ya da parça değişti: indirme ve çözücü dursun.
        self.dl.cancel();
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
        let mut r = Reader { dl: dl.clone(), pos: 0 };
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

    #[test]
    fn cancelled_reader_returns_eof() {
        let dl = Download::new();
        dl.push(b"x", false);
        dl.cancel();
        let mut r = Reader { dl, pos: 1 };
        let mut b = [0u8; 4];
        assert_eq!(r.read(&mut b).unwrap(), 0);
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
