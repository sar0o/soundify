//! Şarkı sözü yedekleri: Spotify'ın kendi sözleri (Musixmatch) yoksa ya da parça
//! SoundCloud'daysa sırayla bakılır (yalnız parça çalınınca, adıyla ve sanatçısıyla):
//!
//! 1. LRCLIB (lrclib.net; açık, anahtarsız): zamanlı sözler LRC biçiminde ("[01:23.45] satır");
//!    bazı kayıtlarda kelime zamanları ("<01:23.80> kelime") da var.
//! 2. NetEase Cloud Music: büyük katalog, çoğu parçada zamanlı LRC.
//! 3. Genius: zamansız ama çok geniş (sızıntılar, SoundCloud'a özgü parçalar dahil).
//!
//! Zamanlı söz yalnız süre tutuyorsa (±4 sn) zamanlı kullanılır; süresi tutmayan (hızlandırılmış,
//! kesilmiş yükleme) kayıtlar zamansız gösterilir ki satırlar kaymasın.

use std::time::Duration;

use anyhow::Result;
use serde_json::Value;

use crate::model::Lyrics;

const API: &str = "https://lrclib.net/api";

/// LRCLIB'de ara: önce tam eşleşme (ad + sanatçı + süre), yoksa aramada süresi en yakın kayıt.
pub async fn lrclib(http: &reqwest::Client, artist: &str, title: &str, album: &str, duration_ms: u64) -> Result<Option<Lyrics>> {
    let title_raw = title;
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
    // Ad ve (verildiyse) sanatçı tutmalı: alakasız bir parçanın sözü gösterilmesin.
    let artist_n = norm(&artist);
    let same: Vec<&Value> = list
        .iter()
        .filter(|v| same_song(&title, v["trackName"].as_str().unwrap_or("")))
        .filter(|v| {
            let a = norm(v["artistName"].as_str().unwrap_or(""));
            artist_n.is_empty() || (!a.is_empty() && (a.contains(&artist_n) || artist_n.contains(&a)))
        })
        .collect();
    let close = |v: &&Value| duration_ms == 0 || (v["duration"].as_f64().unwrap_or(0.0) - target).abs() <= 4.0;
    let best = same.iter().filter(|v| close(v)).max_by_key(|v| (v["syncedLyrics"].is_string(), -((v["duration"].as_f64().unwrap_or(0.0) - target).abs() * 10.0) as i64));
    if let Some(l) = best.and_then(|v| from_record(v)) {
        return Ok(Some(l));
    }
    // Süresi tutmayan zamanlı kayıt: hızlandırılmış/yavaşlatılmış sürümse zaman damgaları süre
    // oranıyla ölçeklenir; birkaç saniye kesik/uzun yüklemeyse olduğu gibi (kullanıcı kaydırır).
    let tempo = tempo_hint(title_raw);
    let synced_near = same
        .iter()
        .filter(|v| v["syncedLyrics"].is_string())
        .filter_map(|v| {
            let d = v["duration"].as_f64().unwrap_or(0.0);
            (d > 0.0 && duration_ms > 0).then(|| (v, target / d))
        })
        .find(|(_, ratio)| match tempo {
            Some(Tempo::Up) => (0.62..0.97).contains(ratio),
            Some(Tempo::Down) => (1.03..1.6).contains(ratio),
            None => ((ratio - 1.0) * target).abs() <= 20.0,
        });
    if let Some((v, ratio)) = synced_near
        && let Some(mut l) = from_record(v)
    {
        if tempo.is_some() {
            l.lines.iter_mut().for_each(|(t, _)| *t = (*t as f64 * ratio) as u64);
            l.words.iter_mut().flatten().for_each(|(t, _)| *t = (*t as f64 * ratio) as u64);
        }
        l.approx = true;
        return Ok(Some(l));
    }
    Ok(same.first().and_then(|v| from_record(v)).map(|mut l| {
        l.synced = false;
        l.words.clear();
        l.lines.iter_mut().for_each(|(t, _)| *t = 0);
        l
    }))
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tempo {
    Up,
    Down,
}

/// Başlıktan hız değişikliği ipucu ("sped up", "nightcore", "slowed").
fn tempo_hint(title: &str) -> Option<Tempo> {
    let t = title.to_lowercase();
    if t.contains("sped") || t.contains("speed up") || t.contains("nightcore") {
        Some(Tempo::Up)
    } else if t.contains("slowed") {
        Some(Tempo::Down)
    } else {
        None
    }
}

/// Bütün kaynaklarda sırayla ara; zamanlı söz zamansıza tercih edilir.
pub async fn find(http: &reqwest::Client, artist: &str, title: &str, album: &str, duration_ms: u64) -> Result<Option<Lyrics>> {
    find_except(http, artist, title, album, duration_ms, &[]).await
}

/// `find` gibi, ama adı `skip`'te olan sağlayıcılara bakmadan ("Başka kaynak dene").
pub async fn find_except(http: &reqwest::Client, artist: &str, title: &str, album: &str, duration_ms: u64, skip: &[String]) -> Result<Option<Lyrics>> {
    let skipped = |p: &str| skip.iter().any(|s| s == p);
    let mut plain: Option<Lyrics> = None;
    let keep = |l: Lyrics, plain: &mut Option<Lyrics>| -> Option<Lyrics> {
        if l.synced {
            Some(l)
        } else {
            plain.get_or_insert(l);
            None
        }
    };
    match if skipped("LRCLIB") { Ok(None) } else { lrclib(http, artist, title, album, duration_ms).await } {
        Ok(Some(l)) => {
            if let Some(l) = keep(l, &mut plain) {
                return Ok(Some(l));
            }
        }
        Ok(None) => {}
        Err(e) => log::debug!("LRCLIB: {e:#}"),
    }
    match if skipped("NetEase") { Ok(None) } else { netease(http, artist, title, duration_ms).await } {
        Ok(Some(l)) => {
            if let Some(l) = keep(l, &mut plain) {
                return Ok(Some(l));
            }
        }
        Ok(None) => {}
        Err(e) => log::debug!("NetEase: {e:#}"),
    }
    if plain.is_none() && !skipped("Genius") {
        match genius(http, artist, title).await {
            Ok(Some(l)) => plain = Some(l),
            Ok(None) => {}
            Err(e) => log::debug!("Genius: {e:#}"),
        }
    }
    Ok(plain)
}

/// Tarayıcı gibi görünen istemci adı (bazı söz siteleri bilinmeyen istemcileri reddediyor).
const UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36";

/// NetEase Cloud Music: aramada adı tutan, süresi en yakın parçanın LRC'si.
pub async fn netease(http: &reqwest::Client, artist: &str, title: &str, duration_ms: u64) -> Result<Option<Lyrics>> {
    let tempo = tempo_hint(title);
    let (artist, title) = clean(artist, title);
    if title.is_empty() {
        return Ok(None);
    }
    let url = reqwest::Url::parse_with_params("https://music.163.com/api/search/get", &[("s", format!("{artist} {title}")), ("type", "1".into()), ("limit", "8".into())])?;
    let v: Value = http.get(url).header("User-Agent", UA).header("Referer", "https://music.163.com/").timeout(Duration::from_secs(8)).send().await?.json().await?;
    let songs = v["result"]["songs"].as_array().cloned().unwrap_or_default();
    let target = duration_ms as f64;
    let artist_n = norm(&artist);
    let best = songs
        .iter()
        .filter(|s| same_song(&title, s["name"].as_str().unwrap_or("")))
        .filter(|s| artist_n.is_empty() || s["artists"].as_array().is_some_and(|a| a.iter().any(|x| { let n = norm(x["name"].as_str().unwrap_or("")); !n.is_empty() && (n.contains(&artist_n) || artist_n.contains(&n)) })))
        .min_by_key(|s| (s["duration"].as_f64().unwrap_or(0.0) - target).abs() as i64);
    let Some(song) = best else { return Ok(None) };
    let id = song["id"].as_u64().unwrap_or(0);
    let close = duration_ms == 0 || (song["duration"].as_f64().unwrap_or(0.0) - target).abs() <= 4000.0;
    // yv=1: kelime eşitlemeli "yrc" (varsa satır LRC'sinden önce kullanılır).
    let url = format!("https://music.163.com/api/song/lyric?id={id}&lv=1&kv=1&tv=-1&yv=1");
    let v: Value = http.get(url).header("User-Agent", UA).header("Referer", "https://music.163.com/").timeout(Duration::from_secs(8)).send().await?.json().await?;
    let yrc = v["yrc"]["lyric"].as_str().map(parse_yrc).filter(|(l, _)| l.iter().filter(|(_, s)| !s.is_empty()).count() >= 3);
    let Some(lrc) = v["lrc"]["lyric"].as_str().filter(|s| !s.trim().is_empty()) else { return Ok(None) };
    let (lines, words) = yrc.unwrap_or_else(|| parse_lrc(lrc));
    // Satırlar arasında yapımcı/künye satırları ("作词 : X") atılır.
    let lines: Vec<(u64, String)> = lines.into_iter().filter(|(_, l)| !l.contains(" : ") || !l.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))).collect();
    if lines.iter().filter(|(_, l)| !l.is_empty()).count() < 3 {
        return Ok(None);
    }
    // Süre tutmuyorsa: hız değişmiş sürümde oranla ölçeklenir, birkaç saniyelik farkta yaklaşık
    // kullanılır (kullanıcı kaydırabilir), daha büyük farkta zamansız.
    let rec = song["duration"].as_f64().unwrap_or(0.0);
    let ratio = if rec > 0.0 { target / rec } else { 1.0 };
    let scale = match tempo {
        Some(Tempo::Up) if (0.62..0.97).contains(&ratio) => Some(ratio),
        Some(Tempo::Down) if (1.03..1.6).contains(&ratio) => Some(ratio),
        _ => None,
    };
    let near = duration_ms > 0 && (target - rec).abs() <= 20_000.0;
    let synced = (close || scale.is_some() || near) && lines.iter().any(|(t, _)| *t > 0);
    let (mut lines, mut words) = (lines, words);
    if let Some(k) = scale.filter(|_| synced) {
        lines.iter_mut().for_each(|(t, _)| *t = (*t as f64 * k) as u64);
        words.iter_mut().flatten().for_each(|(t, _)| *t = (*t as f64 * k) as u64);
    }
    let lines = if synced { lines } else { lines.into_iter().map(|(_, l)| (0, l)).collect() };
    Ok(Some(Lyrics { synced, lines, words: if synced { words } else { Vec::new() }, provider: "NetEase".into(), color: None, approx: synced && !close }))
}

/// Genius: arama ve şarkı sayfasındaki söz bölümleri (zamansız).
pub async fn genius(http: &reqwest::Client, artist: &str, title: &str) -> Result<Option<Lyrics>> {
    let (artist, title) = clean(artist, title);
    if title.is_empty() {
        return Ok(None);
    }
    let url = reqwest::Url::parse_with_params("https://genius.com/api/search/multi", &[("per_page", "5".to_string()), ("q", format!("{artist} {title}"))])?;
    let v: Value = http.get(url).header("User-Agent", UA).timeout(Duration::from_secs(8)).send().await?.json().await?;
    let artist_n = norm(&artist);
    let hits: Vec<Value> = v["response"]["sections"].as_array().cloned().unwrap_or_default().iter().flat_map(|s| s["hits"].as_array().cloned().unwrap_or_default()).filter(|h| h["type"] == "song").collect();
    let best = hits.iter().map(|h| &h["result"]).find(|r| {
        let a = norm(r["primary_artist"]["name"].as_str().unwrap_or("")) + &norm(r["artist_names"].as_str().unwrap_or(""));
        same_song(&title, r["title"].as_str().unwrap_or("")) && (artist_n.is_empty() || a.contains(&artist_n))
    });
    let Some(page) = best.and_then(|r| r["url"].as_str()) else { return Ok(None) };
    let html = http.get(page).header("User-Agent", UA).timeout(Duration::from_secs(10)).send().await?.text().await?;
    let lines = genius_lines(&html);
    if lines.iter().filter(|l| !l.is_empty()).count() < 3 {
        return Ok(None);
    }
    Ok(Some(Lyrics { synced: false, lines: lines.into_iter().map(|l| (0, l)).collect(), words: Vec::new(), provider: "Genius".into(), color: None, approx: false }))
}

/// Genius sayfasındaki `data-lyrics-container` bölümlerinin metni: satır sonları korunur,
/// etiketler ve "katkıda bulunanlar" gibi seçim dışı parçalar atılır.
fn genius_lines(html: &str) -> Vec<String> {
    let mut text = String::new();
    let mut rest = html;
    while let Some(i) = rest.find("data-lyrics-container=\"true\"") {
        let after = &rest[i..];
        let Some(open_end) = after.find('>') else { break };
        let mut body = &after[open_end + 1..];
        // İç içe <div>'leri sayarak kapsayan bölümün sonuna kadar.
        let mut depth = 1usize;
        let mut out = String::new();
        let mut skip_depth: Option<usize> = None;
        while depth > 0 && !body.is_empty() {
            let Some(lt) = body.find('<') else { break };
            if skip_depth.is_none() {
                out.push_str(&body[..lt]);
            }
            let tag_end = body[lt..].find('>').map(|e| lt + e + 1).unwrap_or(body.len());
            let tag = &body[lt..tag_end];
            if tag.starts_with("<div") {
                depth += 1;
                if tag.contains("data-exclude-from-selection") && skip_depth.is_none() {
                    skip_depth = Some(depth);
                }
            } else if tag.starts_with("</div") {
                if skip_depth == Some(depth) {
                    skip_depth = None;
                }
                depth -= 1;
            } else if tag.starts_with("<br") && skip_depth.is_none() {
                out.push('\n');
            }
            body = &body[tag_end..];
        }
        text.push_str(&out);
        text.push('\n');
        rest = body;
    }
    let text = text.replace("&amp;", "&").replace("&#x27;", "'").replace("&#39;", "'").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ");
    let mut lines: Vec<String> = text.lines().map(|l| l.trim().to_string()).collect();
    while lines.first().is_some_and(|l| l.is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines.dedup_by(|a, b| a.is_empty() && b.is_empty());
    lines
}

fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

fn from_record(v: &Value) -> Option<Lyrics> {
    if v["instrumental"].as_bool() == Some(true) {
        return None;
    }
    if let Some(s) = v["syncedLyrics"].as_str().filter(|s| !s.trim().is_empty()) {
        let (lines, words) = parse_lrc(s);
        if !lines.is_empty() {
            return Some(Lyrics { synced: true, lines, words, provider: "LRCLIB".into(), color: None, approx: false });
        }
    }
    let plain = v["plainLyrics"].as_str().filter(|s| !s.trim().is_empty())?;
    let lines = plain.lines().map(|l| (0, l.trim().to_string())).collect();
    Some(Lyrics { synced: false, lines, words: Vec::new(), provider: "LRCLIB".into(), color: None, approx: false })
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

/// NetEase'in kelime eşitlemeli biçimi: `[başlangıç,süre](kelime_başı,süre,0)Kelime(…)…`.
/// JSON künye satırları (`{"t":…}`) atılır. Dönüş `parse_lrc` ile aynı biçimde.
pub fn parse_yrc(text: &str) -> (Vec<(u64, String)>, Vec<Words>) {
    let mut lines = Vec::new();
    let mut words = Vec::new();
    for raw in text.lines() {
        let raw = raw.trim();
        let Some(r) = raw.strip_prefix('[') else { continue };
        let Some(end) = r.find(']') else { continue };
        let Some(start) = r[..end].split(',').next().and_then(|v| v.trim().parse::<u64>().ok()) else { continue };
        let mut s = &r[end + 1..];
        let mut line = String::new();
        let mut w = Vec::new();
        while let Some(r) = s.strip_prefix('(') {
            let Some(close) = r.find(')') else { break };
            let at = r[..close].split(',').next().and_then(|v| v.trim().parse::<u64>().ok());
            let rest = &r[close + 1..];
            let next = rest.find('(').unwrap_or(rest.len());
            if let Some(at) = at {
                w.push((at, line.chars().count() as u16));
            }
            line.push_str(&rest[..next]);
            s = &rest[next..];
        }
        let trimmed = line.trim_end().to_string();
        lines.push((start, trimmed));
        words.push(w);
    }
    (lines, words)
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

    #[test]
    fn yrc_words_carry_char_offsets() {
        let (lines, words) = parse_yrc("{\"t\":0,\"c\":[{\"tx\":\"作词\"}]}\n[1200,2000](1200,400,0)Hold (1600,500,0)on (2100,600,0)tight\n");
        assert_eq!(lines, vec![(1200, "Hold on tight".to_string())]);
        assert_eq!(words[0], vec![(1200, 0), (1600, 5), (2100, 8)]);
    }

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
    fn genius_page_sections_become_lines() {
        let html = r#"<html><div data-lyrics-container="true" class="x"><div data-exclude-from-selection="true">12 Contributors</div>[Intro]<br/>Hey, it&#x27;s <a href="/a"><span>me</span></a><br/><br/><i>yeah</i></div><p>reklam</p><div data-lyrics-container="true">[Verse 1]<br>Second &amp; last</div></html>"#;
        assert_eq!(genius_lines(html), vec!["[Intro]", "Hey, it's me", "", "yeah", "[Verse 1]", "Second & last"]);
    }

    #[test]
    fn soundcloud_titles_are_cleaned() {
        assert_eq!(clean("uploader", "Young Thug - Stunna (prod. Isaac Flame) [Official Video]"), ("Young Thug".into(), "Stunna".into()));
        assert_eq!(clean("Drake, Future", "Life Is Good (feat. Future)"), ("Drake".into(), "Life Is Good".into()));
        assert_eq!(clean("A", "Song - Remastered 2011"), ("A".into(), "Song".into()));
        assert!(same_song("Stunna", "Stunna [Prod. By Isaac Flame]"));
        assert!(!same_song("Stunna", "Lifestyle"));
    }

    /// Gerçek ağ: `cargo test --lib lyrics_live -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn lyrics_live_sources() {
        let http = reqwest::Client::new();
        for (a, t, d) in [("Young Thug", "Stunna", 226_000u64), ("Lil Baby", "Freestyle", 165_000), ("Young Thug", "Digits", 176_000), ("Rich Homie Quan", "Type of Way", 248_000)] {
            let lr = lrclib(&http, a, t, "", d).await.ok().flatten();
            let ne = netease(&http, a, t, d).await.map_err(|e| e.to_string());
            let ge = genius(&http, a, t).await.map_err(|e| e.to_string());
            let desc = |l: &Option<Lyrics>| l.as_ref().map(|l| format!("{} satır, zamanlı={}", l.lines.len(), l.synced)).unwrap_or("yok".into());
            println!("{a} — {t}: LRCLIB {} | NetEase {} | Genius {}", desc(&lr), ne.as_ref().map(desc).unwrap_or_else(|e| e.clone()), ge.as_ref().map(desc).unwrap_or_else(|e| e.clone()));
        }
    }
}
