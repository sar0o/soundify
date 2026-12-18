//! Arayüzün okuduğu veri: motor durumunun anlık kopyaları ve kütüphaneden türetilenler
//! (albümler, "senin için"). Kilit kısa tutulur; kopyalar kare başına alınır.

use std::{rc::Rc, sync::{Arc, Weak}};

use super::{App, Route};
use crate::{
    db::LocalPlaylist,
    engine::Cmd,
    model::{ArtistInfo, Context, Friend, ListId, PlayContext, PlaylistInfo, Source, Track},
    queue::Repeat,
};

pub(super) struct ArtistTracksCache {
    source: Weak<Vec<Track>>,
    key: String,
    name: Option<String>,
    tracks: Arc<Vec<Track>>,
}

fn match_artist_tracks(source: &[Track], key: &str, name: Option<&str>) -> Vec<Track> {
    let name = name.map(crate::attribution::norm).filter(|n| !n.is_empty());
    let alias = key.strip_prefix("ad:");
    source.iter().filter(|t| {
        t.is_loaded() && (
            (!t.artist_id.is_empty() && t.artist_id == key)
            || (t.artist_id.is_empty() && alias == Some(t.artist.as_str()))
            || t.uploader().is_some_and(|(_, id)| id == key)
            || t.artist_links().iter().any(|(n, id)| *id == key || (id.is_empty() && name.as_deref() == Some(crate::attribution::norm(n).as_str())))
        )
    }).cloned().collect()
}

/// Çalan parçanın anlık durumu.
pub(crate) struct Now {
    pub track: Option<Track>,
    pub playing: bool,
    pub buffering: bool,
    pub pos: u64,
    pub dur: u64,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub liked: bool,
    /// Büyük kapak (yoksa listedeki küçük kapak).
    pub art: Option<String>,
    pub context: Option<PlayContext>,
}

impl Now {
    pub fn frac(&self) -> f32 {
        (self.pos as f32 / self.dur.max(1) as f32).clamp(0.0, 1.0)
    }
}

#[derive(Clone)]
pub(crate) struct AlbumInfo {
    pub key: String,
    pub name: String,
    pub artist: String,
    pub cover: Option<String>,
    /// Beğeniler listesindeki konumlar (parçalar kopyalanmaz; liste paylaşımlı).
    idx: Vec<u32>,
    list: std::sync::Arc<Vec<Track>>,
}

impl AlbumInfo {
    pub fn len(&self) -> usize {
        self.idx.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Track> {
        self.idx.iter().filter_map(|&i| self.list.get(i as usize))
    }

    /// Çalmak için kopyası.
    pub fn tracks(&self) -> Vec<Track> {
        self.iter().cloned().collect()
    }

    /// Albüm sanatçıları (ilk parçanın sanatçıları; kartta tıklanabilir).
    pub fn artist_links(&self) -> Vec<(String, String)> {
        self.iter().next().map(|t| t.artist_links().into_iter().map(|(n, k)| (n.to_string(), k.to_string())).collect()).unwrap_or_default()
    }
}

/// Spotify karışım açıklamasındaki sanatçılar ("Young Thug, Gunna ve Future" / "… and more"):
/// bütün adlar bilinen sanatçıysa (ad, anahtar) ve geri kalan ek; değilse boş (açıklama düz
/// yazı olarak kalır).
pub(crate) fn description_artists(desc: &str) -> (Vec<(String, String)>, String) {
    let lower = desc.to_lowercase();
    let mut body = desc.trim().trim_end_matches('.');
    let mut after = String::new();
    for tail in [" and more", " ve daha fazlası", " ve dahası", " y más", " et plus"] {
        if lower.trim_end_matches('.').ends_with(tail) {
            after = body[body.len() - tail.len()..].to_string();
            body = &body[..body.len() - tail.len()];
            break;
        }
    }
    let names: Vec<&str> = body.split([',', '&']).flat_map(|p| p.split(" and ")).flat_map(|p| p.split(" ve ")).map(str::trim).filter(|p| !p.is_empty()).collect();
    if names.is_empty() || names.len() > 6 {
        return (Vec::new(), String::new());
    }
    let mut out = Vec::new();
    for n in names {
        match crate::attribution::known(n) {
            Some((name, key)) if !key.is_empty() => out.push((name, key)),
            _ => return (Vec::new(), String::new()),
        }
    }
    (out, after)
}

/// Kapak adresini istenen boyuta çevirir. Spotify görsel kimliğinde boyut kodu var
/// (`…00004851…` 64 px, `…00001e02…` 300 px, `…0000b273…` 640 px), gerisi aynı;
/// SoundCloud adreste yazıyor (`-large` 100 px, `-t500x500`).
pub(crate) fn art(url: &str, px: f32) -> String {
    if url.contains("i.scdn.co/image/ab67616d0000") {
        let code = if px <= 64.0 { "4851" } else if px <= 300.0 { "1e02" } else { "b273" };
        let prefix = "ab67616d0000";
        if let Some(i) = url.find(prefix) {
            let at = i + prefix.len();
            if url.len() >= at + 4 {
                return format!("{}{}{}", &url[..at], code, &url[at + 4..]);
            }
        }
    }
    if url.contains("sndcdn.com") {
        let want = if px <= 100.0 { "-large." } else if px <= 300.0 { "-t300x300." } else { "-t500x500." };
        for have in ["-large.", "-t300x300.", "-t500x500.", "-t200x200."] {
            if url.contains(have) {
                return url.replace(have, want);
            }
        }
    }
    url.to_string()
}

/// Türkçe büyük harf: "i" → "İ", "ı" → "I" (Rust'ın `to_uppercase`'i "playlist'i"yi
/// "PLAYLIST'I" yapıyordu).
pub(crate) fn tr_upper(s: &str) -> String {
    crate::i18n::upper(s)
}

pub(crate) fn fmt_long(ms: u64) -> String {
    let m = ms / 60_000;
    if m >= 60 { t!("bicim.sa_dk", sa = m / 60, dk = m % 60) } else { t!("bicim.dk", n = m) }
}

/// Tarih (dilin biçimiyle: "5.3.2026" / "Mar 5, 2026").
pub(crate) fn fmt_date(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|d| d.with_timezone(&chrono::Local).format(t!("bicim.tarih")).to_string()).unwrap_or_default()
}

/// Gün.ay.yıl ("22.6.2024"; Chill tablosunun eklenme sütunu).
pub(crate) fn fmt_day(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|d| d.with_timezone(&chrono::Local).format("%-d.%-m.%Y").to_string()).unwrap_or_default()
}

pub(crate) fn fmt_ago(ms: i64) -> String {
    let secs = (chrono::Utc::now().timestamp_millis() - ms).max(0) / 1000;
    match secs {
        0..60 => t!("bicim.simdi").into(),
        60..3600 => t!("bicim.dk_once", n = secs / 60),
        3600..86_400 => t!("bicim.sa_once", n = secs / 3600),
        _ => match secs / 86_400 {
            1 => t!("bicim.gun_once_tek", n = 1),
            d => t!("bicim.gun_once", n = d),
        },
    }
}

/// Parça sayısı: "12 parça" ("1 track", "12 tracks").
pub(crate) fn fmt_tracks(n: u64) -> String {
    if n == 1 { t!("bicim.parca_tek", n = n) } else { t!("bicim.parca", n = n) }
}

/// Eklenme tarihi: son 30 gün göreli ("3 gün önce"), daha eskisi tarih.
pub(crate) fn fmt_added(ms: i64) -> String {
    let days = (chrono::Utc::now().timestamp_millis() - ms) / 86_400_000;
    if days < 30 { fmt_ago(ms) } else { fmt_date(ms) }
}

/// "1 234 567" → "1,2 Mn"; 12 345 → "12,3 B" (İngilizcede "1.2M", "12.3K").
pub(crate) fn compact(n: u64) -> String {
    let dec = |x: f64| format!("{x:.1}").replace('.', t!("bicim.ondalik"));
    match n {
        0..=9_999 => n.to_string(),
        10_000..=999_999 => t!("bicim.bin", n = dec(n as f64 / 1e3)),
        _ => t!("bicim.milyon", n = dec(n as f64 / 1e6)),
    }
}

/// Binlik ayraçlı sayı: 1190611441 → "1.190.611.441" (İngilizcede "1,190,611,441").
pub(crate) fn grouped(n: u64) -> String {
    let s = n.to_string();
    let sep = t!("bicim.binlik");
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push_str(sep);
        }
        out.push(c);
    }
    out
}

/// Çalınan bağlamın açılabilir sayfası (oynatıcıdaki başlık bağlantısı, kısayollar).
pub(crate) fn context_route(c: &Context) -> Option<Route> {
    match c {
        Context::List(id) => Some(Route::List(id.clone())),
        Context::Album(k) => Some(Route::Album(k.clone())),
        Context::Artist(k) => Some(Route::Artist(k.clone())),
        Context::Radio(..) => Some(Route::Queue),
        Context::Tracks => None,
    }
}

impl App {
    pub(crate) fn now(&self) -> Now {
        let st = self.engine.state.lock().unwrap();
        let track = st.now_track().cloned();
        Now {
            playing: st.playing,
            buffering: st.buffering,
            pos: st.position_ms(),
            dur: track.as_ref().map_or(0, |t| t.duration_ms),
            // Başka cihazda (ya da telefonun başlattığı bağlamda) ses, karıştırma ve tekrar
            // o çalmanınki; kuyruğun bağlamı burada çalarken kuyruğunki.
            volume: st.connect.remote.as_ref().filter(|r| !r.here).map_or(st.volume, |r| r.volume),
            muted: st.muted && st.connect.remote.as_ref().is_none_or(|r| r.here),
            shuffle: st.connect.remote.as_ref().filter(|r| !r.here || r.foreign).map_or(st.queue.shuffle, |r| r.shuffle),
            repeat: st.connect.remote.as_ref().filter(|r| !r.here || r.foreign).map_or(st.queue.repeat, |r| r.repeat),
            liked: track.as_ref().is_some_and(|t| st.liked.contains(&t.like_key())),
            art: st.now_art.clone().or_else(|| track.as_ref().and_then(|t| t.artwork.clone())),
            context: st.context.clone(),
            track,
        }
    }

    /// Listenin parçaları (paylaşımlı: kopyalamaz), yükleniyor mu, hata.
    pub(crate) fn tracks_of(&self, id: &ListId) -> (std::sync::Arc<Vec<Track>>, bool, Option<String>) {
        let st = self.engine.state.lock().unwrap();
        let l = st.lists.get(id);
        (l.map(|l| l.tracks.clone()).unwrap_or_default(), l.is_some_and(|l| l.loading), l.and_then(|l| l.error.clone()))
    }

    pub(crate) fn playlists(&self) -> Vec<PlaylistInfo> {
        let mut v = self.engine.state.lock().unwrap().playlists.clone();
        for p in &mut v {
            if let Some(c) = self.custom_covers.get(&p.id) {
                p.image = Some(c.clone());
            }
        }
        v
    }

    /// Soundify playlist'leri; kullanıcı kapak seçtiyse mozaik yerine o.
    pub(crate) fn locals(&self) -> Vec<LocalPlaylist> {
        let mut v = self.engine.state.lock().unwrap().local_playlists.clone();
        for p in &mut v {
            if let Some(c) = self.custom_covers.get(&format!("yerel:{}", p.id)) {
                p.covers = vec![c.clone()];
            }
        }
        v
    }

    /// Kullanıcının seçtiği kapağın anahtarı (Soundify playlist'i "yerel:<n>", servis listesi kimliği).
    pub(crate) fn cover_key(id: &ListId) -> Option<String> {
        match id {
            ListId::Local(n) => Some(format!("yerel:{n}")),
            ListId::Playlist(_, pid) => Some(pid.clone()),
            _ => None,
        }
    }

    /// Playlist kapağını değiştir: dosya seçilir, kare kırpılıp 640 px'e küçültülerek ayar
    /// klasörüne yazılır (arka planda; büyük fotoğraf arayüzü bekletmesin).
    pub(crate) fn pick_cover(&mut self, id: &ListId) {
        let Some(key) = Self::cover_key(id) else { return };
        // Arayüz testleri dosya penceresi açamaz (macOS'ta ana thread ister).
        if cfg!(test) {
            return;
        }
        let Some(path) = crate::dialogs::pick_image(t!("uygulama.kapak_sec"), t!("uygulama.gorsel")) else { return };
        let jobs = self.cover_jobs.clone();
        let ctx_dir = crate::config_dir().join("kapaklar");
        std::thread::spawn(move || {
            let r = (|| -> anyhow::Result<String> {
                let img = image::open(&path)?;
                let s = img.width().min(img.height());
                let sq = img.crop_imm((img.width() - s) / 2, (img.height() - s) / 2, s, s).resize_exact(640, 640, image::imageops::FilterType::Lanczos3);
                std::fs::create_dir_all(&ctx_dir)?;
                let safe: String = key.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
                let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                let out = ctx_dir.join(format!("{safe}-{stamp}.jpg"));
                let mut f = std::io::BufWriter::new(std::fs::File::create(&out)?);
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, 90).encode_image(&sq.to_rgb8())?;
                Ok(format!("file://{}", out.display()))
            })();
            jobs.lock().unwrap().push((key, r.map_err(|e| format!("{e:#}"))));
        });
    }

    /// Kapak değişikliğini kaldır (servisin ya da parçaların mozaiği geri gelir).
    pub(crate) fn reset_cover(&mut self, id: &ListId) {
        let Some(key) = Self::cover_key(id) else { return };
        if let Some(old) = self.custom_covers.remove(&key) {
            let _ = std::fs::remove_file(old.trim_start_matches("file://"));
        }
        let _ = self.engine.db.delete(&format!("kapak-ozel:{key}"));
        self.engine.notify(crate::engine::ToastKind::Info, t!("uygulama.kapak_sifirlandi"));
    }

    /// Arka planda hazırlanan kapakları uygula (her karede).
    pub(crate) fn apply_cover_jobs(&mut self) {
        let done: Vec<(String, Result<String, String>)> = std::mem::take(&mut *self.cover_jobs.lock().unwrap());
        for (key, r) in done {
            match r {
                Ok(url) => {
                    if let Some(old) = self.custom_covers.insert(key.clone(), url.clone()) {
                        let _ = std::fs::remove_file(old.trim_start_matches("file://"));
                    }
                    let _ = self.engine.db.set(&format!("kapak-ozel:{key}"), &url);
                    self.engine.notify(crate::engine::ToastKind::Success, t!("uygulama.kapak_degisti"));
                }
                Err(e) => self.engine.notify(crate::engine::ToastKind::Error, t!("uygulama.kapak_kaydedilemedi", hata = e)),
            }
        }
    }

    pub(crate) fn friends(&self) -> Vec<Friend> {
        self.engine.state.lock().unwrap().friends.clone()
    }

    pub(crate) fn top_artists(&self) -> Vec<ArtistInfo> {
        self.engine.state.lock().unwrap().top_artists.clone()
    }

    pub(crate) fn profile(&self) -> (String, Option<String>) {
        self.engine.state.lock().unwrap().profile.clone().unwrap_or_else(|| (t!("uygulama.sen").into(), None))
    }

    pub(crate) fn is_liked(&self, t: &Track) -> bool {
        self.engine.state.lock().unwrap().liked.contains(&t.like_key())
    }

    pub(crate) fn list_name(&self, id: &ListId) -> String {
        self.engine.state.lock().unwrap().list_name(id)
    }

    /// Bu bağlam çalıyor mu (çalma duraklatılmış olsa da bağlam o).
    pub(crate) fn is_context(&self, c: &Context) -> bool {
        self.engine.state.lock().unwrap().is_playing_context(c)
    }

    /// "Senin için": servislerin ürettiği listeler.
    pub(crate) fn made_for_you(&self) -> Vec<PlaylistInfo> {
        self.playlists().into_iter().filter(|p| p.made_for_you).collect()
    }

    /// Beğenilerden albümler (iki servis), en çok parçası olan önce. Kare başına yeniden
    /// hesaplanmasın diye yüklü parça sayısı değişene kadar önbellekte.
    pub(crate) fn albums(&mut self) -> Rc<Vec<AlbumInfo>> {
        let (all, _, _) = self.tracks_of(&ListId::LikedAll);
        let loaded = all.iter().filter(|t| t.is_loaded()).count();
        if let Some((n, cached)) = &self.albums_cache
            && *n == loaded
        {
            return cached.clone();
        }
        let mut map: Vec<AlbumInfo> = Vec::new();
        let mut index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for (pos, t) in all.iter().enumerate().filter(|(_, t)| t.is_loaded() && !t.album.is_empty()) {
            let artist = t.artist.split(", ").next().unwrap_or(&t.artist).to_string();
            let key = format!("{}|{}", t.album, artist);
            let i = *index.entry(key.clone()).or_insert_with(|| {
                map.push(AlbumInfo { key, name: t.album.clone(), artist, cover: t.artwork.clone(), idx: Vec::new(), list: all.clone() });
                map.len() - 1
            });
            map[i].idx.push(pos as u32);
        }
        map.sort_by(|a, b| b.len().cmp(&a.len()).then(a.name.cmp(&b.name)));
        let rc = Rc::new(map);
        self.albums_cache = Some((loaded, rc.clone()));
        rc
    }

    fn artist_track_source(&self, key: &str) -> Option<(Arc<Vec<Track>>, Option<String>)> {
        let st = self.engine.state.lock().unwrap();
        let source = st.lists.get(&ListId::LikedAll)?.tracks.clone();
        let name = key.strip_prefix("ad:").map(str::to_string)
            .or_else(|| st.artist_pages.get(key).map(|p| p.name.clone()));
        Some((source, name))
    }

    /// Bir sanatçının kütüphanedeki parçaları (iki servis).
    pub(crate) fn artist_tracks(&self, key: &str) -> Vec<Track> {
        let Some((source, name)) = self.artist_track_source(key) else { return Vec::new() };
        match_artist_tracks(&source, key, name.as_deref())
    }

    pub(crate) fn artist_tracks_shared(&self, key: &str) -> Arc<Vec<Track>> {
        let Some((source, name)) = self.artist_track_source(key) else {
            self.artist_tracks_cache.replace(None);
            return Arc::default();
        };
        let identity = Arc::downgrade(&source);
        if let Some(hit) = self.artist_tracks_cache.borrow().as_ref()
            && hit.key == key && hit.name == name && Weak::ptr_eq(&hit.source, &identity)
        {
            return hit.tracks.clone();
        }
        // The cache holds a Weak source identity, not a second whole library snapshot.
        let tracks = Arc::new(match_artist_tracks(&source, key, name.as_deref()));
        self.artist_tracks_cache.replace(Some(ArtistTracksCache {
            source: identity, key: key.into(), name, tracks: tracks.clone(),
        }));
        tracks
    }

    /// Liste dışı parçaları bağlamıyla çal (albüm, sanatçı, kısayollar).
    pub(crate) fn play_tracks(&self, tracks: Vec<Track>, start: usize, ctx: PlayContext) {
        if start < tracks.len() {
            self.engine.send(Cmd::PlayTracks { tracks, start, ctx });
        }
    }

    /// Arkadaş etkinliğindeki parçayı çal (meta yüklenene dek arkadaş akışındaki adlar).
    pub(crate) fn play_friend(&self, f: &Friend) {
        let t = Track { title: f.track.clone(), artist: f.artist.clone(), artwork: f.cover.clone(), ..Track::stub(Source::Spotify, f.track_id.clone()) };
        let name = if f.context.is_empty() { f.name.clone() } else { f.context.clone() };
        self.play_tracks(vec![t], 0, PlayContext::new(Context::Tracks, name));
    }

    /// Listeyi baştan çal (yüklü değilse motor yükleyip çalar). Bu liste çalıyorsa duraklat/devam.
    pub(crate) fn play_list(&mut self, id: &ListId) {
        if self.is_context(&Context::List(id.clone())) {
            self.engine.send(Cmd::TogglePlay);
            return;
        }
        self.ensure_list(id);
        self.engine.send(Cmd::PlayFrom(id.clone(), 0));
    }

    /// Ekrandaki parçalar (süzgeç, sıralama ya da özel sıra uygulanmış). Satırlar listenin kendi
    /// sırasıyla aynıysa `None`: o zaman listenin tamamı kendi bağlamıyla çalar.
    pub(crate) fn shown_tracks(tracks: &[Track], rows: &[usize]) -> Option<Vec<Track>> {
        let same = rows.len() == tracks.len() && rows.iter().enumerate().all(|(k, &i)| k == i);
        (!same).then(|| rows.iter().filter_map(|&i| tracks.get(i).cloned()).collect())
    }

    /// Başlıktaki oynat / karıştır: listede arama ya da sıralama varsa ekrandaki parçalar çalar
    /// (satıra tıklamakla aynı), yoksa liste baştan. Çalarken oynat düğmesi duraklatır.
    pub(crate) fn play_shown(&mut self, ctx: crate::model::PlayContext, tracks: &[Track], rows: &[usize], playing: bool, shuffle: bool) -> bool {
        let Some(shown) = Self::shown_tracks(tracks, rows) else { return false };
        if playing && !shuffle {
            self.engine.send(Cmd::TogglePlay);
        } else if !shown.is_empty() {
            if shuffle {
                self.engine.send(Cmd::SetShuffle(true));
            }
            let start = if shuffle { rand::random_range(0..shown.len()) } else { 0 };
            self.engine.send(Cmd::PlayTracks { tracks: shown, start, ctx });
        }
        true
    }

    /// Karıştırma açık değilse aç, sonra listeyi çal (karıştırma ilk parçayı da karıştırır).
    pub(crate) fn play_list_shuffled(&mut self, id: &ListId) {
        let (tracks, _, _) = self.tracks_of(id);
        self.engine.send(Cmd::SetShuffle(true));
        self.ensure_list(id);
        let start = if tracks.is_empty() { 0 } else { rand::random_range(0..tracks.len()) };
        self.engine.send(Cmd::PlayFrom(id.clone(), start));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_descriptions_become_artist_links() {
        crate::attribution::learn([("Testçi Bir", "spotify:artist:t1"), ("Testçi İki", "spotify:artist:t2")]);
        let (links, after) = description_artists("Testçi Bir, Testçi İki and more");
        assert_eq!(links, vec![("Testçi Bir".to_string(), "spotify:artist:t1".to_string()), ("Testçi İki".to_string(), "spotify:artist:t2".to_string())]);
        assert_eq!(after, " and more");
        assert!(description_artists("Testçi Bir ve bilinmeyen biri").0.is_empty(), "bilinmeyen ad varsa düz yazı");
        assert!(description_artists("Your daily mix of chill tracks").0.is_empty());
    }

    #[test]
    fn compact_counts_use_turkish_units() {
        crate::i18n::set_thread_lang(Some("tr"));
        assert_eq!(compact(950), "950");
        assert_eq!(compact(12_345), "12,3 B");
        assert_eq!(compact(1_234_567), "1,2 Mn");
        assert_eq!(grouped(1_190_611_441), "1.190.611.441");
        assert_eq!(fmt_long(63 * 60_000), "1 sa 3 dk");
        assert_eq!(fmt_tracks(4), "4 parça");
        crate::i18n::set_thread_lang(None);
    }

    #[test]
    fn formats_follow_language() {
        crate::i18n::set_thread_lang(Some("en"));
        assert_eq!(compact(12_345), "12.3K");
        assert_eq!(compact(1_234_567), "1.2M");
        assert_eq!(grouped(1_190_611_441), "1,190,611,441");
        assert_eq!(fmt_long(63 * 60_000), "1 hr 3 min");
        assert_eq!(fmt_long(5 * 60_000), "5 min");
        let now = chrono::Utc::now().timestamp_millis();
        assert_eq!(fmt_ago(now - 3 * 86_400_000), "3 days ago");
        assert_eq!(fmt_ago(now - 86_400_000), "1 day ago");
        assert_eq!(fmt_tracks(1), "1 track");
        assert_eq!(fmt_tracks(12), "12 tracks");
        crate::i18n::set_thread_lang(Some("tr"));
        assert_eq!(fmt_ago(now - 3 * 86_400_000), "3 gün önce");
        assert_eq!(fmt_ago(now - 5 * 60_000), "5 dk önce");
        crate::i18n::set_thread_lang(None);
    }

    #[test]
    fn art_urls_resize() {
        let sp = "https://i.scdn.co/image/ab67616d00001e02aaaa";
        assert_eq!(art(sp, 64.0), "https://i.scdn.co/image/ab67616d00004851aaaa");
        assert_eq!(art(sp, 600.0), "https://i.scdn.co/image/ab67616d0000b273aaaa");
        assert_eq!(art("https://i1.sndcdn.com/x-large.jpg", 400.0), "https://i1.sndcdn.com/x-t500x500.jpg");
    }

    #[test]
    fn contexts_map_to_pages() {
        assert_eq!(context_route(&Context::List(ListId::LikedAll)), Some(Route::List(ListId::LikedAll)));
        assert_eq!(context_route(&Context::Tracks), None);
    }
}
