//! Şarkı sözü yedeği: LRCLIB (lrclib.net; açık, anahtarsız topluluk veritabanı).
//!
//! Spotify'ın kendi sözleri (Musixmatch) yoksa ya da parça SoundCloud'daysa buraya bakılır.
//! LRCLIB zamanlı sözleri LRC biçiminde verir: "[01:23.45] satır". Bazı kayıtlarda kelime
//! zamanları da var ("<01:23.80> kelime"): o zaman çalan satır kelime kelime dolar.

use std::time::Duration;

use anyhow::Result;
use serde_json::Value;

use crate::model::Lyrics;

const API: &str = "https://lrclib.net/api";

/// LRCLIB'de ara: önce tam eşleşme (ad + sanatçı + süre), yoksa aramada süresi en yakın kayıt.
pub async fn lrclib(http: &reqwest::Client, artist: &str, title: &str, album: &str, duration_ms: u64) -> Result<Option<Lyrics>> {
    let (artist, title) = clean(artist, title);
    if title.is_empty() {
        return Ok(None);
    }
    let secs = (duration_ms / 1000).to_string();
    let mut q: Vec<(&str, &str)> = vec![("artist_name", &artist), ("track_name", &title)];
    if !album.is_empty() {
        q.push(("album_name", album));
    }
    if duration_ms > 0 {
        q.push(("duration", &secs));
    }
    let url = reqwest::Url::parse_with_params(&format!("{API}/get"), &q)?;
    let r = http.get(url).timeout(Duration::from_secs(10)).send().await?;
    if r.status().is_success() {
        let v: Value = r.json().await?;
        if let Some(l) = from_record(&v) {
            return Ok(Some(l));
        }
    }
    // Arama: aynı parçanın farklı yazılışları; süresi ±4 sn içinde olan, zamanlısı önce.
    let url = reqwest::Url::parse_with_params(&format!("{API}/search"), &[("q", format!("{artist} {title}"))])?;
    let r = http.get(url).timeout(Duration::from_secs(10)).send().await?;
    if !r.status().is_success() {
        return Ok(None);
    }
    let list: Vec<Value> = r.json().await.unwrap_or_default();
    let target = duration_ms as f64 / 1000.0;
    let best = list
        .iter()
        .filter(|v| duration_ms == 0 || (v["duration"].as_f64().unwrap_or(0.0) - target).abs() <= 4.0)
        .filter(|v| same_song(&title, v["trackName"].as_str().unwrap_or("")))
        .max_by_key(|v| (v["syncedLyrics"].is_string(), -((v["duration"].as_f64().unwrap_or(0.0) - target).abs() * 10.0) as i64));
    Ok(best.and_then(from_record))
}

fn from_record(v: &Value) -> Option<Lyrics> {
    if v["instrumental"].as_bool() == Some(true) {
        return None;
    }
    if let Some(s) = v["syncedLyrics"].as_str().filter(|s| !s.trim().is_empty()) {
        let (lines, words) = parse_lrc(s);
        if !lines.is_empty() {
            return Some(Lyrics { synced: true, lines, words, provider: "LRCLIB".into(), color: None });
        }
    }
    let plain = v["plainLyrics"].as_str().filter(|s| !s.trim().is_empty())?;
    let lines = plain.lines().map(|l| (0, l.trim().to_string())).collect();
    Some(Lyrics { synced: false, lines, words: Vec::new(), provider: "LRCLIB".into(), color: None })
}

/// Bir satırın kelime zamanları: (kelimenin başladığı an, satırdaki karakter konumu).
type Words = Vec<(u64, u16)>;

/// "[mm:ss.xx]" ya da "<mm:ss.xx>" zamanını milisaniyeye çevirir.
fn stamp(s: &str) -> Option<u64> {
    let (m, rest) = s.split_once(':')?;
    let secs: f64 = rest.trim().parse().ok()?;
    let m: u64 = m.trim().parse().ok()?;
    Some(m * 60_000 + (secs * 1000.0).round() as u64)
}

/// LRC metni: (satır başlangıcı, satır) ve satır başına kelime zamanları (kelimenin satırdaki
/// karakter konumuyla). Kelime zamanı yoksa o satırın listesi boş. Satırlar zamana göre sıralı.
pub fn parse_lrc(text: &str) -> (Vec<(u64, String)>, Vec<Words>) {
    let mut out: Vec<(u64, String, Words)> = Vec::new();
    for raw in text.lines() {
        let mut rest = raw.trim();
        // Bir satırda birden çok zaman olabilir ("[00:12.00][01:30.00] nakarat").
        let mut times = Vec::new();
        while let Some(r) = rest.strip_prefix('[') {
            let Some(end) = r.find(']') else { break };
            match stamp(&r[..end]) {
                Some(t) => times.push(t),
                None => break, // [ar:…] gibi etiketler
            }
            rest = r[end + 1..].trim_start();
        }
        if times.is_empty() {
            continue;
        }
        // Kelime zamanları: "<00:12.40> kelime <00:12.90> kelime"
        let mut words = Vec::new();
        let mut line = String::new();
        let mut s = rest;
        while !s.is_empty() {
            if let Some(r) = s.strip_prefix('<')
                && let Some(end) = r.find('>')
                && let Some(t) = stamp(&r[..end])
            {
                words.push((t, line.chars().count() as u16));
                s = r[end + 1..].trim_start_matches(' ');
                if !line.is_empty() && !line.ends_with(' ') && !s.is_empty() {
                    line.push(' ');
                    let last = words.last_mut().unwrap();
                    last.1 += 1;
                }
                continue;
            }
            let next = s.char_indices().skip(1).find(|(_, c)| *c == '<').map_or(s.len(), |(i, _)| i);
            line.push_str(s[..next].trim_end_matches(' '));
            s = &s[next..];
        }
        let line = line.trim().to_string();
        for t in times {
            out.push((t, line.clone(), words.clone()));
        }
    }
    out.sort_by_key(|(t, _, _)| *t);
    let words = if out.iter().any(|(_, _, w)| !w.is_empty()) { out.iter().map(|(_, _, w)| w.clone()).collect() } else { Vec::new() };
    (out.into_iter().map(|(t, l, _)| (t, l)).collect(), words)
}

/// SoundCloud başlıklarını sadeleştir: "Sanatçı - Parça (prod. X) [Official Video]" → sanatçı
/// "Sanatçı", parça "Parça". Spotify adlarında "(feat. …)" ve " - Remastered" ekleri atılır.
pub fn clean(artist: &str, title: &str) -> (String, String) {
    let mut artist = artist.split(", ").next().unwrap_or(artist).trim().to_string();
    let mut title = title.trim().to_string();
    if let Some((a, t)) = title.split_once(" - ").map(|(a, t)| (a.trim().to_string(), t.trim().to_string()))
        && !a.is_empty()
        && !t.is_empty()
        && !t.to_lowercase().contains("remaster")
    {
        artist = a;
        title = t;
    }
    // Parantez içi ekler: feat., prod., official, lyric, video, audio, remaster, sped up…
    let noise = ["feat", "ft.", "prod", "official", "lyric", "video", "audio", "remaster", "explicit", "clean", "sped", "slowed", "free dl"];
    loop {
        let open = title.rfind(['(', '[']);
        let Some(i) = open else { break };
        let inner = title[i + 1..].trim_end_matches([')', ']']).to_lowercase();
        if title.ends_with([')', ']']) && noise.iter().any(|n| inner.contains(n)) {
            title = title[..i].trim().to_string();
        } else {
            break;
        }
    }
    if let Some(i) = title.to_lowercase().find(" - remaster") {
        title.truncate(i);
    }
    (artist, title.trim().to_string())
}

/// Arama sonucundaki ad bizim parçamız mı (büyük/küçük harf ve eklerden bağımsız).
fn same_song(want: &str, got: &str) -> bool {
    let norm = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let (a, b) = (norm(want), norm(&clean("", got).1));
    !a.is_empty() && (b.contains(&a) || a.contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lrc_lines_sorted_with_repeats() {
        let (lines, words) = parse_lrc("[ar:Biri]\n[00:12.50]ilk\n[00:05.00][00:20.00]nakarat\n\n[00:30.00]");
        assert_eq!(lines, vec![(5000, "nakarat".into()), (12500, "ilk".into()), (20000, "nakarat".into()), (30000, String::new())]);
        assert!(words.is_empty(), "kelime zamanı yoksa liste boş");
    }

    #[test]
    fn lrc_word_timings() {
        let (lines, words) = parse_lrc("[00:01.00] <00:01.00> Bir <00:01.50> iki <00:02.25> üç <00:03.00>");
        assert_eq!(lines[0].1, "Bir iki üç");
        assert_eq!(words[0][..3], [(1000, 0), (1500, 4), (2250, 8)]);
        assert_eq!(words[0][3], (3000, 10), "satır sonu zamanı");
    }

    #[test]
    fn soundcloud_titles_are_cleaned() {
        assert_eq!(clean("uploader", "Young Thug - Stunna (prod. Isaac Flame) [Official Video]"), ("Young Thug".into(), "Stunna".into()));
        assert_eq!(clean("Drake, Future", "Life Is Good (feat. Future)"), ("Drake".into(), "Life Is Good".into()));
        assert_eq!(clean("A", "Song - Remastered 2011"), ("A".into(), "Song".into()));
        assert!(same_song("Stunna", "Stunna [Prod. By Isaac Flame]"));
        assert!(!same_song("Stunna", "Lifestyle"));
    }
}
