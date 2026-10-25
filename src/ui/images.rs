//! Kapak/fotoğraf indirici. egui_extras'ın ehttp yükleyicisi her görsel için ayrı bir OS
//! thread'i açıyordu; yüzlerce kapak isteyen sayfada (Albümler) thread sınırına çarpıp
//! uygulamayı düşürüyordu. Bu yükleyici indirmeleri tokio'da en fazla `PARALLEL` eşzamanlı
//! istekle yapar ve diske önbellekler: ikinci açılıştan itibaren kapaklar ağdan değil diskten
//! gelir.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use eframe::egui::{
    self,
    load::{Bytes, BytesLoadResult, BytesLoader, BytesPoll, LoadError},
};

const PARALLEL: usize = 8;

enum Entry {
    Pending,
    Ready(Arc<[u8]>, &'static str),
    Failed(String),
}

pub struct CachedHttpLoader {
    rt: tokio::runtime::Handle,
    http: reqwest::Client,
    dir: PathBuf,
    permits: Arc<tokio::sync::Semaphore>,
    entries: Arc<Mutex<HashMap<String, Entry>>>,
}

/// Görsel önbelleğinin klasörü (Ayarlar'da boyutu gösterilir, temizlenebilir).
pub fn cache_dir() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("soundify").join("img")
}

/// Dizindeki dosyaların toplam boyutu (bayt).
pub fn cache_size() -> u64 {
    std::fs::read_dir(cache_dir()).map(|d| d.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()).unwrap_or(0)
}

impl CachedHttpLoader {
    pub fn new(rt: tokio::runtime::Handle) -> Self {
        let dir = cache_dir();
        let _ = std::fs::create_dir_all(&dir);
        Self {
            rt,
            http: reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build().unwrap_or_default(),
            dir,
            permits: Arc::new(tokio::sync::Semaphore::new(PARALLEL)),
            entries: Arc::default(),
        }
    }
}

/// Spotify/SoundCloud görsel adreslerinde uzantı yok; biçimi ilk baytlardan anlarız.
fn sniff(b: &[u8]) -> &'static str {
    match b {
        [0xFF, 0xD8, ..] => "image/jpeg",
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        [b'G', b'I', b'F', ..] => "image/gif",
        _ => "image/jpeg",
    }
}

fn file_name(uri: &str) -> String {
    let mut h = DefaultHasher::new();
    uri.hash(&mut h);
    format!("{:016x}", h.finish())
}

impl BytesLoader for CachedHttpLoader {
    fn id(&self) -> &str {
        "soundify::CachedHttpLoader"
    }

    fn load(&self, ctx: &egui::Context, uri: &str) -> BytesLoadResult {
        if !(uri.starts_with("https://") || uri.starts_with("http://")) {
            return Err(LoadError::NotSupported);
        }
        let mut entries = self.entries.lock().unwrap();
        match entries.get(uri) {
            Some(Entry::Ready(bytes, mime)) => {
                return Ok(BytesPoll::Ready { size: None, bytes: Bytes::Shared(bytes.clone()), mime: Some((*mime).to_string()) });
            }
            Some(Entry::Pending) => return Ok(BytesPoll::Pending { size: None }),
            Some(Entry::Failed(e)) => return Err(LoadError::Loading(e.clone())),
            None => {}
        }
        entries.insert(uri.to_string(), Entry::Pending);
        drop(entries);

        let (uri, ctx) = (uri.to_string(), ctx.clone());
        let path = self.dir.join(file_name(&uri));
        let (http, permits, entries) = (self.http.clone(), self.permits.clone(), self.entries.clone());
        self.rt.spawn(async move {
            let result: Result<Vec<u8>, String> = match tokio::fs::read(&path).await {
                Ok(data) if !data.is_empty() => Ok(data),
                _ => {
                    let _permit = permits.acquire().await;
                    match http.get(&uri).send().await.and_then(|r| r.error_for_status()) {
                        Ok(resp) => match resp.bytes().await {
                            Ok(b) => {
                                let _ = tokio::fs::write(&path, &b).await;
                                Ok(b.to_vec())
                            }
                            Err(e) => Err(e.to_string()),
                        },
                        Err(e) => Err(e.to_string()),
                    }
                }
            };
            log::debug!("görsel {} ({:?})", if result.is_ok() { "hazır" } else { "başarısız" }, path.file_name());
            let entry = match result {
                Ok(data) => {
                    let mime = sniff(&data);
                    Entry::Ready(data.into(), mime)
                }
                Err(e) => Entry::Failed(e),
            };
            // Bu arada `forget` çağrıldıysa (görsel ekrandan çıktı) sonucu yazma.
            let mut entries = entries.lock().unwrap();
            if entries.contains_key(&uri) {
                entries.insert(uri, entry);
            }
            drop(entries);
            ctx.request_repaint();
        });
        Ok(BytesPoll::Pending { size: None })
    }

    fn forget(&self, uri: &str) {
        self.entries.lock().unwrap().remove(uri);
    }

    fn forget_all(&self) {
        self.entries.lock().unwrap().clear();
    }

    fn byte_size(&self) -> usize {
        self.entries
            .lock()
            .unwrap()
            .values()
            .map(|e| match e {
                Entry::Ready(b, _) => b.len(),
                _ => 0,
            })
            .sum()
    }

    fn has_pending(&self) -> bool {
        self.entries.lock().unwrap().values().any(|e| matches!(e, Entry::Pending))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniffs_common_formats() {
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF]), "image/jpeg");
        assert_eq!(sniff(b"\x89PNG\r\n"), "image/png");
        assert_eq!(sniff(b"RIFF\0\0\0\0WEBPVP8 "), "image/webp");
    }

    #[test]
    fn file_name_is_stable() {
        assert_eq!(file_name("https://i.scdn.co/image/x"), file_name("https://i.scdn.co/image/x"));
        assert_ne!(file_name("https://a"), file_name("https://b"));
    }
}
