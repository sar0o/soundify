//! SoundCloud parçasını Spotify kataloğunda bulmak.
//!
//! SoundCloud'daki parçaların çoğu resmi şarkıların hayran yüklemeleri: sanatçı yükleyen hesap
//! sanılır ("THUGGERSHARDDRIVE"), sözler bulunamaz ya da başka bir şarkınınki gelir. Parça Spotify
//! kataloğunda bulunursa:
//!
//! - Spotify'ın kendi (Musixmatch) zamanlı sözleri gelir: LRCLIB/NetEase'ten çok daha geniş.
//! - Asıl sanatçı (Spotify sanatçısına bağlı) yazılır.
//! - Asıl kaydın süresi bilinir: hızlandırılmış/yavaşlatılmış yüklemede sözlerin hızı oradan.
//!
//! Yanlış eşleme yanlış söz demek; bu yüzden kurallar sıkı: ad aynı şarkı olmalı, sürüm ekleri
//! (remix, live, demo…) iki tarafta aynı olmalı, sanatçı tutmalı, süre 5 sn içinde (hız
//! değişikliğinde süre oranı ekle — "sped up", "slowed" — uyumlu). Sanatçı tutmadan eşleme yok:
//! Spotify'da sızıntıların başka adlarla (aynı ad, saniyesi saniyesine aynı süre) yüklenmiş
//! kopyaları var ("Young Thug — Tom Ford Again" → "Cnyon"); süreye güvenmek sanatçıyı bozuyordu.

use crate::{
    lyrics::{Tempo, clean, norm, same_song, similarity, tempo_hint, tokens},
    model::Track,
};

/// Bulunan Spotify parçası ve güven puanı.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Match {
    pub uri: String,
    pub title: String,
    /// Sanatçılar `Track::artists` biçiminde (adlar ve Spotify kimlikleri).
    pub artist: String,
    pub artists: String,
    pub artist_id: String,
    pub duration_ms: u64,
    pub score: f32,
}

impl Match {
    pub fn from_track(t: &Track, score: f32) -> Self {
        Self { uri: t.id.clone(), title: t.title.clone(), artist: t.artist.clone(), artists: t.artists.clone(), artist_id: t.artist_id.clone(), duration_ms: t.duration_ms, score }
    }

    /// Söz zamanı = SoundCloud zamanı × bu (hızlandırılmış yüklemede > 1).
    pub fn rate(&self, sc_duration_ms: u64) -> f64 {
        if sc_duration_ms == 0 { 1.0 } else { self.duration_ms as f64 / sc_duration_ms as f64 }
    }
}

/// Sözleri ya da sesi değiştiren sürüm ekleri: iki tarafta aynı olmalı.
const VERSIONS: &[&str] = &["remix", "rmx", "live", "acoustic", "instrumental", "acapella", "cappella", "karaoke", "demo", "v1", "v2", "v3", "snippet", "reprise", "interlude", "mashup", "cover", "bootleg"];

fn versions(title: &str) -> Vec<&'static str> {
    let t = tokens(title);
    let mut v: Vec<&str> = VERSIONS.iter().copied().filter(|w| t.iter().any(|x| x == w)).collect();
    // "rmx" = "remix", "acapella" = "a cappella".
    for (a, b) in [("rmx", "remix"), ("acapella", "cappella")] {
        if let Some(i) = v.iter().position(|x| *x == a) {
            v[i] = b;
        }
    }
    v.sort();
    v.dedup();
    v
}

/// Karşılaştırılacak ad: Spotify'ın " - Remix"/" - Remastered 2011" ekinden önceki kısım,
/// "(feat. …)", "(prod. …)" ekleri atılmış. (Sürüm ekleri `versions` ile ayrıca bakılır.)
fn name(title: &str) -> String {
    let mut t = title.replace('\u{a0}', " ");
    for d in [" – ", " — "] {
        t = t.replace(d, " - ");
    }
    let head = t.split(" - ").next().unwrap_or(&t).trim().to_string();
    // `clean` yalnız ad olarak çağrılır: içinde tire kalmadı, sanatçı ayırmaya kalkmaz.
    clean("", &head).1
}

/// SoundCloud parçasının bilinen sanatçı adları: başlıktan bulunan sanatçılar ve yükleyen.
fn our_artists(t: &Track) -> Vec<String> {
    let mut names: Vec<String> = t.artist_links().iter().map(|(n, _)| norm(n)).collect();
    if let Some((n, _)) = t.uploader() {
        names.push(norm(n));
    }
    names.retain(|n| n.len() >= 3);
    names
}

/// Spotify'da aranacak sorgular (önce sanatçılı).
pub fn queries(t: &Track) -> Vec<String> {
    let title = name(&t.title);
    let core = crate::lyrics::core_title(&title).to_string();
    let mut out = Vec::new();
    // Sanatçı yükleyen hesapta kaldıysa (başlıktan bulunamadı) adı aramada işe yaramaz.
    if !t.uploader.is_empty()
        && let Some((a, _)) = t.artist_links().first()
    {
        out.push(format!("{a} {core}"));
    }
    out.push(core);
    out.dedup();
    out
}

/// Adaylardan bizim parçamız olanı (en iyisi): sıra ve puan. Hiçbiri yeterince emin değilse yok.
pub fn best(t: &Track, cands: &[Track]) -> Option<(usize, f32)> {
    let ours = name(&t.title);
    if ours.is_empty() || t.duration_ms == 0 {
        return None;
    }
    let our_v = versions(&t.title);
    let tempo = tempo_hint(&t.title);
    let names = our_artists(t);
    cands
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            if c.duration_ms == 0 || versions(&c.title) != our_v {
                return None;
            }
            let theirs = name(&c.title);
            if !same_song(&ours, &theirs) {
                return None;
            }
            let sim = similarity(&ours, &theirs);
            let artist_ok = c.artist.split(", ").map(norm).any(|a| a.len() >= 3 && names.iter().any(|n| *n == a || (n.len() >= 5 && a.contains(n.as_str())) || (a.len() >= 5 && n.contains(a.as_str()))));
            let ratio = c.duration_ms as f64 / t.duration_ms as f64;
            let diff = c.duration_ms.abs_diff(t.duration_ms);
            let dur = match tempo {
                Some(Tempo::Up) => (1.06..1.5).contains(&ratio),
                Some(Tempo::Down) => (0.62..0.95).contains(&ratio),
                None => diff <= 5_000,
            };
            (dur && artist_ok).then(|| {
                let closeness = if tempo.is_some() { 0.5 } else { 1.0 - (diff as f32 / 5_000.0).min(1.0) };
                (i, sim + closeness)
            })
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Spotify sözlerini SoundCloud yüklemesine uydur: hızlandırılmış/yavaşlatılmış yüklemede zamanlar
/// süre oranıyla ölçeklenir (kabaca; ses dinlenince tam eşlenir). Sesle eşlemeye süre ipucu.
pub fn fit_lyrics(mut l: crate::model::Lyrics, m: &Match, sc_duration_ms: u64) -> crate::model::Lyrics {
    let rate = m.rate(sc_duration_ms);
    if (rate - 1.0).abs() > 0.03 {
        let k = 1.0 / rate;
        l.lines.iter_mut().for_each(|(t, _)| *t = (*t as f64 * k) as u64);
        l.words.iter_mut().flatten().for_each(|(t, _)| *t = (*t as f64 * k) as u64);
        l.approx = true;
        l.span_ms = sc_duration_ms;
    } else {
        l.span_ms = m.duration_ms;
    }
    l
}

/// Kayıtlı arama sonucu: bulunan parça ya da hiç (yeniden aramaya değmez).
#[derive(serde::Serialize, serde::Deserialize)]
struct Saved {
    found: Option<Match>,
    /// Ne zaman arandı (sn): bulunamayan bir hafta sonra yeniden aranır.
    at: i64,
}

fn now_s() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Kayıtlı sonuç: `Some(None)` = arandı, yok (taze).
pub fn cached(db: &crate::db::Db, sc_id: &str) -> Option<Option<Match>> {
    let v = db.get(&format!("katalog:{sc_id}")).ok().flatten()?;
    let s: Saved = serde_json::from_str(&v).ok()?;
    (s.found.is_some() || now_s() - s.at < 7 * 86_400).then_some(s.found)
}

pub fn save(db: &crate::db::Db, sc_id: &str, found: Option<&Match>) {
    if let Ok(v) = serde_json::to_string(&Saved { found: found.cloned(), at: now_s() }) {
        let _ = db.set(&format!("katalog:{sc_id}"), &v);
    }
}

/// SoundCloud parçasını Spotify'da ara (kayıtlıysa kayıttan).
pub async fn lookup(sp: &crate::spotify::Spotify, db: &crate::db::Db, t: &Track) -> Option<Match> {
    if let Some(c) = cached(db, &t.id) {
        return c;
    }
    let mut found = None;
    for q in queries(t) {
        match sp.search_all(&q).await {
            Ok((cands, ..)) => {
                if let Some((i, score)) = best(t, &cands) {
                    found = Some(Match::from_track(&cands[i], score));
                    break;
                }
            }
            Err(e) => {
                // Ağ hatası: kaydetme, sonra yeniden denensin.
                log::debug!("katalog araması ({q}): {e:#}");
                return None;
            }
        }
    }
    log::info!("katalog: {} — {} → {}", t.artist, t.title, found.as_ref().map_or("yok".to_string(), |m| format!("{} — {} ({:.2})", m.artist, m.title, m.score)));
    save(db, &t.id, found.as_ref());
    found
}

/// Eşlemeye göre SoundCloud parçasının sanatçısını düzelt: sanatçı yükleyende kalmışsa ya da
/// başlıktan bulunan ad Spotify sanatçısının bozuk yazımıysa ("THUG"). Değişiklik yoksa `None`.
pub fn corrected(t: &Track, m: &Match) -> Option<Track> {
    let theirs: Vec<String> = m.artist.split(", ").map(norm).collect();
    let first = t.artist_links().first().map(|(n, _)| norm(n)).unwrap_or_default();
    let already = theirs.contains(&first);
    if already && t.artist_id.starts_with("spotify:") {
        return None;
    }
    let mut n = t.clone();
    // Yükleyen hesap ayrıca tutulur (hayran hesabının sayfasına gidilebilsin).
    if t.uploader.is_empty() {
        n.set_uploader(&t.artist, &t.artist_id);
    }
    n.artist = m.artist.clone();
    n.artists = m.artists.clone();
    n.artist_id = m.artist_id.clone();
    (n.artist != t.artist || n.artist_id != t.artist_id).then_some(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Source;

    fn sc(artist: &str, title: &str, ms: u64, uploader: Option<&str>) -> Track {
        let mut t = Track::stub(Source::SoundCloud, "1".into());
        t.title = title.into();
        t.duration_ms = ms;
        match uploader {
            Some(u) => {
                t.artist = artist.into();
                t.artist_id = "spotify:artist:yt".into();
                t.uploader = crate::model::encode_artists([(u, "sc-user:9")]);
            }
            None => {
                t.artist = artist.into();
                t.artist_id = "sc-user:9".into();
            }
        }
        t
    }

    fn sp(artist: &str, title: &str, ms: u64) -> Track {
        let mut t = Track::stub(Source::Spotify, format!("spotify:track:{}", title.len()));
        t.title = title.into();
        t.artist = artist.into();
        t.artist_id = "spotify:artist:x".into();
        t.duration_ms = ms;
        t
    }

    #[test]
    fn fan_upload_matches_official_track() {
        let t = sc("Young Thug", "Best Friend (prod. Ricky Racks) [Official Audio]", 214_500, Some("ThuggerVault"));
        let cands = [sp("Young Thug", "Best Friend", 215_200), sp("Some Band", "Best Friend", 214_600)];
        assert_eq!(best(&t, &cands).map(|b| b.0), Some(0));
    }

    #[test]
    fn same_title_and_duration_without_artist_is_not_a_match() {
        // Gerçek örnek: sızıntının Spotify'a başka adla yüklenmiş kopyası.
        let t = sc("Young Thug, Gunna", "Tom Ford Again", 213_000, Some("fan"));
        assert!(best(&t, &[sp("Cnyon", "Tom Ford Again", 213_000)]).is_none());
        // Aynı sanatçının aynı adlı ama 8 sn farklı başka şarkısı.
        let t = sc("Young Thug, PARTYNEXTDOOR", "Tonight", 136_000, Some("fan"));
        assert!(best(&t, &[sp("Young Stoner Life, Young Thug", "Tonight", 128_000)]).is_none());
    }

    #[test]
    fn versions_must_agree() {
        let t = sc("Young Thug", "Digits (Remix)", 200_000, Some("fan"));
        assert!(best(&t, &[sp("Young Thug", "Digits", 200_000)]).is_none());
        assert!(best(&t, &[sp("Young Thug", "Digits - Remix", 200_500)]).is_some());
        let leak = sc("Young Thug", "River V1 Demo", 215_000, Some("fan"));
        assert!(best(&leak, &[sp("Young Thug", "River", 215_000)]).is_none(), "demo başka söz olabilir");
    }

    #[test]
    fn sped_up_upload_matches_by_ratio() {
        let t = sc("Young Thug", "Hot (sped up)", 160_000, Some("fan"));
        assert!(best(&t, &[sp("Young Thug", "Hot", 193_000)]).is_some());
        assert!(best(&t, &[sp("Young Thug", "Hot", 160_500)]).is_none(), "hızlandırılmış değil");
        assert!((Match::from_track(&sp("a", "Hot", 192_000), 1.0).rate(160_000) - 1.2).abs() < 1e-9);
    }

    #[test]
    fn sped_up_upload_gets_scaled_lyrics() {
        let m = Match::from_track(&sp("Young Thug", "Hot", 192_000), 3.0);
        let l = crate::model::Lyrics { synced: true, lines: vec![(12_000, "a".into()), (24_000, "b".into())], ..Default::default() };
        let f = fit_lyrics(l.clone(), &m, 160_000);
        assert_eq!(f.lines[1].0, 20_000);
        assert!(f.approx);
        let same = fit_lyrics(l, &m, 191_000);
        assert_eq!((same.lines[1].0, same.span_ms), (24_000, 192_000));
    }

    #[test]
    fn wrong_artist_is_corrected_from_match() {
        let t = sc("THUGGERSHARDDRIVE", "Closing Arguments", 200_000, None);
        // (Sanatçısı yükleyende kalmış parça yalnız yükleyenin adıyla eşleşebilir; burada eşleme
        // elle verildi: düzeltme kuralı sınanıyor.)
        let mut m = Match::from_track(&sp("Young Thug", "Closing Arguments", 200_000), 2.0);
        m.artist_id = "spotify:artist:50co4Is1HCEo8bhOyUWKpn".into();
        let n = corrected(&t, &m).unwrap();
        assert_eq!(n.artist, "Young Thug");
        assert_eq!(n.uploader().map(|u| u.0), Some("THUGGERSHARDDRIVE"));
        assert!(corrected(&n, &m).is_none(), "ikinci kez değişmez");
    }
}
