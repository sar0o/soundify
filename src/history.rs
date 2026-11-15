//! Spotify geçmişini içe aktarma: Spotify'ın "Hesap verilerini indir" ile verdiği JSON'lar.
//!
//! İki biçim var:
//! - **Genişletilmiş geçmiş** (`Streaming_History_Audio_*.json`): hesabın bütün geçmişi; her
//!   satırda `ts` (bitiş, UTC), `ms_played`, parça/sanatçı/albüm adı ve `spotify_track_uri`.
//! - **Hesap verisi** (`StreamingHistory_music_*.json`): son bir yıl; `endTime`, `artistName`,
//!   `trackName`, `msPlayed`.
//!
//! Podcast bölümleri ve videolar atlanır. Zaman, dinlemenin başladığı an olarak tutulur.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryRow {
    /// Dinlemenin başladığı an (ms, Unix).
    pub ts: i64,
    pub ms: u64,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// "spotify:track:…" (biliniyorsa).
    pub uri: String,
    /// Genişletilmiş geçmişten mi geldi (hesap verisi yalnız son 1 yıldır).
    pub extended: bool,
}

/// Bir JSON dosyasının satırları (tanınmayan biçimde boş).
pub fn parse(json: &str) -> Vec<HistoryRow> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else { return Vec::new() };
    items.iter().filter_map(row).collect()
}

fn row(v: &Value) -> Option<HistoryRow> {
    let s = |k: &str| v[k].as_str().unwrap_or("").trim().to_string();
    if let Some(ts) = v["ts"].as_str() {
        // Genişletilmiş biçim.
        let title = s("master_metadata_track_name");
        let artist = s("master_metadata_album_artist_name");
        if title.is_empty() || artist.is_empty() {
            return None; // podcast, video ya da bilinmeyen
        }
        let end = chrono::DateTime::parse_from_rfc3339(ts).ok()?.timestamp_millis();
        let ms = v["ms_played"].as_u64()?;
        return Some(HistoryRow { ts: end - ms as i64, ms, title, artist, album: s("master_metadata_album_album_name"), uri: s("spotify_track_uri"), extended: true });
    }
    let end = v["endTime"].as_str()?;
    let title = s("trackName");
    let artist = s("artistName");
    if title.is_empty() || artist.is_empty() || artist == "Unknown Artist" {
        return None;
    }
    let end = chrono::NaiveDateTime::parse_from_str(end, "%Y-%m-%d %H:%M").ok()?.and_utc().timestamp_millis();
    let ms = v["msPlayed"].as_u64()?;
    Some(HistoryRow { ts: end - ms as i64, ms, title, artist, album: String::new(), uri: String::new(), extended: false })
}

/// Bırakılan yoldaki (dosya ya da klasör, klasörde alt klasörler de) geçmiş dosyaları.
/// Bırakılan ya da seçilen yol: klasör, JSON ya da Spotify'ın indirdiği zip. Zip'teki geçmiş
/// dosyaları geçici klasöre açılır. İçe aktarılacak JSON dosyaları döner.
pub fn expand(path: &std::path::Path) -> Vec<std::path::PathBuf> {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        return unzip(path).unwrap_or_default();
    }
    files_in(path)
}

fn unzip(path: &std::path::Path) -> anyhow::Result<Vec<std::path::PathBuf>> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path)?)?;
    let dir = std::env::temp_dir().join(format!("soundify-gecmis-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        // Yalnız dosya adı kullanılır (zip içindeki yol klasör dışına taşmasın).
        let Some(name) = f.enclosed_name().and_then(|p| p.file_name().map(|n| n.to_owned())) else { continue };
        let target = dir.join(format!("{i}-{}", name.to_string_lossy()));
        if files_in_name(&target) {
            let mut w = std::fs::File::create(&target)?;
            std::io::copy(&mut f, &mut w)?;
            out.push(target);
        }
    }
    Ok(out)
}

/// Spotify geçmişi dosyası adı mı (JSON, "Streaming_History…" / "endsong…").
fn files_in_name(path: &std::path::Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
    name.ends_with(".json") && (name.contains("streaming_history") || name.contains("streaminghistory") || name.contains("endsong"))
}

pub fn files_in(path: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if path.is_dir() {
        if let Ok(rd) = std::fs::read_dir(path) {
            for e in rd.flatten() {
                out.extend(files_in(&e.path()));
            }
        }
    } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
        if name.contains("streaming_history") || name.contains("streaminghistory") || name.contains("endsong") {
            out.push(path.to_path_buf());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_format() {
        let j = r#"[{"ts":"2024-03-14T12:34:56Z","ms_played":200000,"master_metadata_track_name":"Stunna","master_metadata_album_artist_name":"Young Thug","master_metadata_album_album_name":"1017 Thug","spotify_track_uri":"spotify:track:abc"},
                    {"ts":"2024-03-14T13:00:00Z","ms_played":1000,"master_metadata_track_name":null,"episode_name":"Podcast"}]"#;
        let rows = parse(j);
        assert_eq!(rows.len(), 1, "podcast atlanmalı");
        assert_eq!(rows[0].title, "Stunna");
        assert_eq!(rows[0].uri, "spotify:track:abc");
        assert!(rows[0].extended);
        assert_eq!(rows[0].ts, chrono::DateTime::parse_from_rfc3339("2024-03-14T12:34:56Z").unwrap().timestamp_millis() - 200000);
    }

    #[test]
    fn account_format() {
        let rows = parse(r#"[{"endTime":"2023-01-01 12:34","artistName":"Gunna","trackName":"Drip Too Hard","msPlayed":145000}]"#);
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].artist.as_str(), rows[0].ms), ("Gunna", 145000));
        assert!(!rows[0].extended, "hesap verisi: yalnız son 1 yıl");
        assert!(parse("{}").is_empty() && parse("çöp").is_empty());
    }
}
