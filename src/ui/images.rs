//! Kapak/fotoğraf indirici ve çözücü.
//!
//! - `CachedHttpLoader` (bayt): egui_extras'ın ehttp yükleyicisi her görsel için ayrı bir OS
//!   thread'i açıyordu; yüzlerce kapak isteyen sayfada thread sınırına çarpıp uygulamayı
//!   düşürüyordu. Bu yükleyici indirmeleri tokio'da en fazla `PARALLEL` eşzamanlı istekle yapar
//!   ve diske önbellekler: ikinci açılıştan itibaren kapaklar diskten gelir.
//! - `ScaledImageLoader` (görsel): adresin sonundaki `#<piksel>` boyutuna, arka plan thread'inde
//!   yumuşak bir filtreyle küçültür. GPU büyük görseli mipmap'siz küçültünce kenarlar
//!   tırtıklanıyordu (2660 px'lik sanatçı başlığı); küçük doku hem net hem az bellek.
//!   Doku yüklenince çözülmüş kopya bırakılır (`reduce_texture_memory`).

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use eframe::egui::{
    self, ColorImage,
    load::{Bytes, BytesLoadResult, BytesLoader, BytesPoll, ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint},
};

const PARALLEL: usize = 12;
/// Önden indirme (yalnız diske): ekrandakilerle yarışmasın diye az eşzamanlı.
const PREFETCH_PARALLEL: usize = 4;

pub(crate) enum Entry {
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

/// Önbelleği `limit` bayta indir: en uzun süredir dokunulmayan kapaklar silinir.
pub fn prune_cache(limit: u64) {
    let Ok(dir) = std::fs::read_dir(cache_dir()) else { return };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = dir
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.accessed().or_else(|_| m.modified()).ok()?, m.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= limit {
        return;
    }
    files.sort_by_key(|f| f.0);
    for (_, len, path) in files {
        if total <= limit {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

/// Dizindeki dosyaların toplam boyutu (bayt).
pub fn cache_size() -> u64 {
    std::fs::read_dir(cache_dir()).map(|d| d.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()).unwrap_or(0)
}

/// Önden indirici: görünmeden önce gerekecek görselleri yalnız diske indirir (bellekte
/// tutmaz). Ekrana girince disk önbelleğinden anında gelir.
struct Prefetch {
    rt: tokio::runtime::Handle,
    http: reqwest::Client,
    permits: Arc<tokio::sync::Semaphore>,
    seen: Mutex<std::collections::HashSet<u64>>,
}

static PREFETCH: std::sync::OnceLock<Prefetch> = std::sync::OnceLock::new();

/// Görselin disk önbelleğindeki dosyası (inmişse; iPhone'da kilit ekranı kapağı).
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub fn cached_file(url: &str) -> Option<PathBuf> {
    let path = cache_dir().join(file_name(url));
    path.is_file().then_some(path)
}

/// Bu görselleri (zaten diskte değilse) arka planda diske indir. Aynı adres oturumda bir kez.
pub fn prefetch<'a>(urls: impl IntoIterator<Item = &'a str>) {
    let Some(p) = PREFETCH.get() else { return };
    let dir = cache_dir();
    for url in urls {
        let url = net_url(url);
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            continue;
        }
        let mut h = DefaultHasher::new();
        url.hash(&mut h);
        let mut seen = p.seen.lock().unwrap();
        if !seen.insert(h.finish()) {
            continue;
        }
        // Uzun oturumda `seen` sınırsız büyümesin: tekrarları önlemek için yeterli bir üst sınır;
        // aşınca sıfırlanır (disk önbelleği zaten gereksiz indirmeyi önler).
        if seen.len() > 4096 {
            seen.clear();
        }
        drop(seen);
        let path = dir.join(file_name(url));
        let (http, permits, url) = (p.http.clone(), p.permits.clone(), url.to_string());
        p.rt.spawn(async move {
            if tokio::fs::metadata(&path).await.is_ok() {
                return;
            }
            let _permit = permits.acquire().await;
            if let Ok(resp) = http.get(&url).send().await.and_then(|r| r.error_for_status())
                && let Ok(b) = resp.bytes().await
            {
                let _ = tokio::fs::write(&path, &b).await;
            }
        });
    }
}

impl CachedHttpLoader {
    /// Ham bayt önbelleği (görsel yükleyicisi çözdüğünün baytını buradan bırakır).
    pub(crate) fn bytes_cache(&self) -> BytesCache {
        self.entries.clone()
    }

    pub fn new(rt: tokio::runtime::Handle) -> Self {
        let _ = PREFETCH.set(Prefetch {
            rt: rt.clone(),
            http: reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build().unwrap_or_default(),
            permits: Arc::new(tokio::sync::Semaphore::new(PREFETCH_PARALLEL)),
            seen: Mutex::default(),
        });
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
    net_url(uri).hash(&mut h);
    format!("{:016x}", h.finish())
}

/// Boyut eki olmadan ağ adresi (aynı görselin farklı boyları tek indirme, tek disk kaydı).
fn net_url(uri: &str) -> &str {
    uri.split_once('#').map_or(uri, |(u, _)| u)
}

/// Görselin hangi boyda çözüleceğini adrese ekler: en uzun kenar `px`, 128'in katına yuvarlanır
/// (pencere boyu değişirken sonsuz çeşit oluşmasın).
pub fn sized_uri(url: &str, px: f32) -> String {
    let bucket = if px <= 64.0 { 64 } else { ((px / 128.0).ceil() as u32 * 128).min(2048) };
    format!("{url}#{bucket}")
}

fn target_px(uri: &str) -> Option<u32> {
    let tag = uri.rsplit_once('#')?.1;
    tag.trim_start_matches(['b', 's']).parse().ok()
}

/// Bulanıklık (Gauss sigması, boyun oranı): `#b64` güçlü (yumuşak renk alanı; bulanık küçük
/// görsel büyütülünce pürüzsüz kalır, bulanıklaştırılmamış 20 px'lik doku ise kareli
/// görünüyordu), `#s512` hafif (sanatçı fotoğrafı: yüzler seçilir ama keskin değil).
fn blur_of(uri: &str) -> Option<f32> {
    let tag = uri.rsplit_once('#')?.1;
    match tag.chars().next()? {
        'b' => Some(13.0),
        's' => Some(110.0),
        _ => None,
    }
}

/// Bulanık zemin adresi.
pub fn blurred_uri(url: &str) -> String {
    format!("{url}#b64")
}

/// Hafif bulanık büyük görsel adresi.
pub fn soft_uri(url: &str) -> String {
    format!("{url}#s512")
}

/// Çöz ve en uzun kenarı `max_px`'i belirgin biçimde aşıyorsa küçült. Baskın rengi de
/// çıkarır (sayfa başlıklarının degradesi için).
fn decode_scaled(bytes: &[u8], max_px: u32, blur: Option<f32>) -> Result<(ColorImage, [u8; 3], [[u8; 3]; 3]), String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let img = if img.width().max(img.height()) > max_px + max_px / 8 { img.resize(max_px, max_px, image::imageops::FilterType::Triangle) } else { img };
    let img = match blur {
        Some(div) => image::DynamicImage::ImageRgba8(image::imageops::blur(&img.to_rgba8(), max_px as f32 / div)),
        None => img,
    };
    let color = dominant(&img);
    let pal = palette(&img, color);
    let rgba = img.to_rgba8();
    Ok((ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()), color, pal))
}

/// Baskın renk: küçük örnekte doygun piksellere ağırlık veren ortalama; çok açık ya da çok
/// koyu sonuç, koyu temada okunur bir aralığa çekilir.
fn dominant(img: &image::DynamicImage) -> [u8; 3] {
    let small = img.thumbnail(24, 24).to_rgb8();
    let (mut sum, mut wsum) = ([0.0f32; 3], 0.0f32);
    for p in small.pixels() {
        let [r, g, b] = p.0.map(|c| c as f32 / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let sat = if max > 0.0 { (max - min) / max } else { 0.0 };
        let w = 0.05 + sat * sat * max;
        for (s, c) in sum.iter_mut().zip([r, g, b]) {
            *s += c * w;
        }
        wsum += w;
    }
    let avg = sum.map(|s| s / wsum.max(1e-6));
    let lum = 0.2126 * avg[0] + 0.7152 * avg[1] + 0.0722 * avg[2];
    let k = if lum > 0.55 { 0.55 / lum } else if lum < 0.12 && lum > 0.0 { 0.12 / lum } else { 1.0 };
    avg.map(|c| ((c * k).clamp(0.0, 1.0) * 255.0) as u8)
}

/// Kapağın üç ayrı rengi (akışkan zemin için): küçük örnek 12 ton dilimine ayrılır, doygunluk ×
/// parlaklıkla ağırlıklanır; en ağır üç dilimin ortalaması. Tek renkli kapakta baskın rengin
/// açık/koyu tonlarıyla tamamlanır.
fn palette(img: &image::DynamicImage, dom: [u8; 3]) -> [[u8; 3]; 3] {
    let small = img.thumbnail(24, 24).to_rgb8();
    let mut bins = [([0.0f32; 3], 0.0f32); 12];
    for p in small.pixels() {
        let [r, g, b] = p.0.map(|c| c as f32 / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let d = max - min;
        if max < 0.08 || d < 0.06 {
            continue;
        }
        let h = if max == r { ((g - b) / d).rem_euclid(6.0) } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
        let i = ((h / 6.0 * 12.0) as usize).min(11);
        let w = (d / max) * max;
        for (s, c) in bins[i].0.iter_mut().zip([r, g, b]) {
            *s += c * w;
        }
        bins[i].1 += w;
    }
    let mut order: Vec<usize> = (0..12).filter(|&i| bins[i].1 > 0.4).collect();
    order.sort_by(|a, b| bins[*b].1.total_cmp(&bins[*a].1));
    let shade = |k: f32| dom.map(|c| (c as f32 * k).clamp(0.0, 255.0) as u8);
    let mut out = [dom, shade(1.45), shade(0.55)];
    for (slot, i) in order.iter().take(3).enumerate() {
        let (sum, w) = bins[*i];
        out[slot] = sum.map(|s| ((s / w).clamp(0.0, 1.0) * 255.0) as u8);
    }
    out
}

/// Kapakların üç rengi (`palette`; anahtar `color_key`).
static PALETTES: std::sync::LazyLock<Mutex<HashMap<String, [[u8; 3]; 3]>>> = std::sync::LazyLock::new(Default::default);

/// Görsel daha önce çözüldüyse üç rengi.
pub fn cover_palette(url: &str) -> Option<[egui::Color32; 3]> {
    PALETTES.lock().unwrap().get(&color_key(url)).map(|p| p.map(|[r, g, b]| egui::Color32::from_rgb(r, g, b)))
}

/// Görsellerin baskın renkleri (görselin adresiyle; boyut kodundan bağımsız).
static COLORS: std::sync::LazyLock<Mutex<HashMap<String, [u8; 3]>>> = std::sync::LazyLock::new(Default::default);

fn color_key(url: &str) -> String {
    super::data::art(net_url(url), 640.0)
}

/// Görsel daha önce çözüldüyse baskın rengi.
pub fn cover_color(url: &str) -> Option<egui::Color32> {
    COLORS.lock().unwrap().get(&color_key(url)).map(|[r, g, b]| egui::Color32::from_rgb(*r, *g, *b))
}

/// Bir karede GPU'ya verilecek en çok doku ve piksel (ilki her zaman geçer).
const UPLOADS_PER_FRAME: u32 = 4;
const UPLOAD_PX_PER_FRAME: usize = 2_000_000;

/// Bu karede bir doku daha yüklenebilir mi (sayaç kare numarasıyla sıfırlanır).
fn upload_budget(ctx: &egui::Context, px: usize) -> bool {
    static BUDGET: Mutex<(u64, u32, usize)> = Mutex::new((u64::MAX, 0, 0));
    let frame = ctx.cumulative_frame_nr();
    let mut b = BUDGET.lock().unwrap();
    if b.0 != frame {
        *b = (frame, 0, 0);
    }
    if b.1 > 0 && (b.1 >= UPLOADS_PER_FRAME || b.2 + px > UPLOAD_PX_PER_FRAME) {
        return false;
    }
    b.1 += 1;
    b.2 += px;
    true
}

enum Decoded {
    Pending,
    Ready(Arc<ColorImage>),
    /// Doku yapılsın diye bir kez verildi; çözülmüş pikseller bellekte tutulmaz (doku GPU'da).
    /// Yeniden istenirse (başka doku ayarıyla) diskteki baytlardan yeniden çözülür.
    Handed,
    Failed(String),
}

/// Ham bayt önbelleği (adres → bayt): iki yükleyici paylaşır; çözülen görselin baytları atılır.
pub(crate) type BytesCache = Arc<Mutex<HashMap<String, Entry>>>;

pub struct ScaledImageLoader {
    rt: tokio::runtime::Handle,
    entries: Arc<Mutex<HashMap<String, Decoded>>>,
    bytes: BytesCache,
}

impl ScaledImageLoader {
    /// `bytes`: `CachedHttpLoader::bytes_cache()` (çözülen görselin ham baytını bırakmak için).
    pub(crate) fn new(rt: tokio::runtime::Handle, bytes: BytesCache) -> Self {
        Self { rt, entries: Arc::default(), bytes }
    }
}

impl ImageLoader for ScaledImageLoader {
    fn id(&self) -> &str {
        "soundify::ScaledImageLoader"
    }

    fn load(&self, ctx: &egui::Context, uri: &str, _hint: SizeHint) -> ImageLoadResult {
        let Some(max_px) = target_px(uri) else { return Err(LoadError::NotSupported) };
        {
            let mut entries = self.entries.lock().unwrap();
            match entries.get(uri) {
                // Doku yükleyicisi bunu bir kez alıp dokuya çevirir; pikselleri ikinci kez tutmayız.
                Some(Decoded::Ready(img)) => {
                    // Karede en çok birkaç doku: hızlı kaydırmada onlarca kapak aynı karede GPU'ya
                    // yükleniyor, o kare takılıyordu. Kalanlar sonraki karelere.
                    if !upload_budget(ctx, img.width() * img.height()) {
                        ctx.request_repaint();
                        return Ok(ImagePoll::Pending { size: None });
                    }
                    let Some(Decoded::Ready(img)) = entries.insert(uri.to_string(), Decoded::Handed) else { unreachable!() };
                    return Ok(ImagePoll::Ready { image: img });
                }
                Some(Decoded::Pending) => return Ok(ImagePoll::Pending { size: None }),
                Some(Decoded::Failed(e)) => return Err(LoadError::Loading(e.clone())),
                Some(Decoded::Handed) => {
                    entries.remove(uri);
                }
                None => {}
            }
        }
        match ctx.try_load_bytes(uri)? {
            BytesPoll::Pending { size } => Ok(ImagePoll::Pending { size }),
            BytesPoll::Ready { bytes, .. } => {
                let data: Arc<[u8]> = match bytes {
                    Bytes::Shared(b) => b,
                    Bytes::Static(b) => b.into(),
                };
                self.entries.lock().unwrap().insert(uri.to_string(), Decoded::Pending);
                let (entries, uri, ctx, bytes_cache) = (self.entries.clone(), uri.to_string(), ctx.clone(), self.bytes.clone());
                // Çözmek ve küçültmek birkaç ms sürüyor: arayüz thread'inde değil.
                let blur = blur_of(&uri);
                self.rt.spawn_blocking(move || {
                    let out = match decode_scaled(&data, max_px, blur) {
                        Ok((img, color, pal)) => {
                            let mut colors = COLORS.lock().unwrap();
                            if colors.len() > 4000 {
                                colors.clear();
                            }
                            colors.insert(color_key(&uri), color);
                            drop(colors);
                            let mut pals = PALETTES.lock().unwrap();
                            if pals.len() > 4000 {
                                pals.clear();
                            }
                            pals.insert(color_key(&uri), pal);
                            Decoded::Ready(Arc::new(img))
                        }
                        Err(e) => Decoded::Failed(e),
                    };
                    // Çözüldü: ham bayt bellekte kalmasın (gerekirse diskten yeniden okunur).
                    if matches!(out, Decoded::Ready(_)) {
                        bytes_cache.lock().unwrap().remove(&uri);
                    }
                    let mut map = entries.lock().unwrap();
                    // Bu arada unutulduysa (ekrandan çıktı) sonucu yazma.
                    if map.contains_key(&uri) {
                        map.insert(uri, out);
                    }
                    drop(map);
                    // Çözme ve küçültme bu iş parçacığında onlarca MB geçici bellek açar; mimalloc
                    // boşalanları iş parçacığının kendi yığınında tutar (arayüzün toplaması buraya
                    // ulaşmaz). Burada bırak ki ayak izi şişmesin.
                    crate::heap_collect(false);
                    crate::ui::ds::tick(&ctx);
                });
                Ok(ImagePoll::Pending { size: None })
            }
        }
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
                Decoded::Ready(img) => img.pixels.len() * 4,
                _ => 0,
            })
            .sum()
    }

    fn has_pending(&self) -> bool {
        self.entries.lock().unwrap().values().any(|e| matches!(e, Decoded::Pending))
    }
}

impl BytesLoader for CachedHttpLoader {
    fn id(&self) -> &str {
        "soundify::CachedHttpLoader"
    }

    fn load(&self, ctx: &egui::Context, uri: &str) -> BytesLoadResult {
        // Yerel dosya (kullanıcının seçtiği playlist kapağı): diskten okunur, önbelleğe girmez.
        // Boyut eki (`#512`) dosya adının parçası değil.
        if let Some(path) = net_url(uri).strip_prefix("file://") {
            let mut entries = self.entries.lock().unwrap();
            if let Some(Entry::Ready(bytes, mime)) = entries.get(uri) {
                return Ok(BytesPoll::Ready { size: None, bytes: Bytes::Shared(bytes.clone()), mime: Some((*mime).to_string()) });
            }
            // Yalnız görsel dosyası (sunucudan gelen `file:///dev/zero` gibi bir adres uygulamayı
            // kilitlemesin, başka dosyalar okunmasın) ve makul boyutta.
            let lower = path.to_ascii_lowercase();
            let image_file = [".jpg", ".jpeg", ".png"].iter().any(|e| lower.ends_with(e));
            let small = std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= 25 * 1024 * 1024);
            if !image_file || !small {
                return Err(LoadError::NotSupported);
            }
            return match std::fs::read(path) {
                Ok(data) => {
                    let bytes: Arc<[u8]> = data.into();
                    entries.insert(uri.to_string(), Entry::Ready(bytes.clone(), "image/jpeg"));
                    Ok(BytesPoll::Ready { size: None, bytes: Bytes::Shared(bytes), mime: Some("image/jpeg".into()) })
                }
                Err(e) => Err(LoadError::Loading(e.to_string())),
            };
        }
        // Düz http görseli ağdaki biri görebilir ya da değiştirebilir: https'e çevrilir.
        if let Some(rest) = uri.strip_prefix("http://") {
            return self.load(ctx, &format!("https://{rest}"));
        }
        if !uri.starts_with("https://") {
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
                    match http.get(net_url(&uri)).send().await.and_then(|r| r.error_for_status()) {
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
            crate::ui::ds::tick(&ctx);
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
    fn size_buckets_share_one_download() {
        let a = sized_uri("https://i.scdn.co/image/x", 300.0);
        let b = sized_uri("https://i.scdn.co/image/x", 600.0);
        assert_eq!((a.as_str(), b.as_str()), ("https://i.scdn.co/image/x#384", "https://i.scdn.co/image/x#640"));
        assert_eq!(file_name(&a), file_name(&b), "aynı görselin boyları tek disk kaydı");
        assert_eq!(target_px(&b), Some(640));
        assert_eq!(target_px("https://i.scdn.co/image/x"), None);
    }

    #[test]
    fn decode_shrinks_large_images_only() {
        let png = |w: u32, h: u32| {
            let mut out = std::io::Cursor::new(Vec::new());
            image::RgbaImage::from_pixel(w, h, image::Rgba([10, 20, 30, 255])).write_to(&mut out, image::ImageFormat::Png).unwrap();
            out.into_inner()
        };
        assert_eq!(decode_scaled(&png(2660, 1140), 640, None).unwrap().0.size, [640, 274], "en uzun kenar sığdırılır, oran korunur");
        assert_eq!(decode_scaled(&png(300, 300), 640, None).unwrap().0.size, [300, 300], "küçük görsel büyütülmez");
    }

    #[test]
    fn file_name_is_stable() {
        assert_eq!(file_name("https://i.scdn.co/image/x"), file_name("https://i.scdn.co/image/x"));
        assert_ne!(file_name("https://a"), file_name("https://b"));
    }
}
