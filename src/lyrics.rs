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

/// LRCLIB'de ara: önce tam eşleşme (ad + sanatçı + süre), sonra sanatçı + ad araması, en son
/// yalnız adla arama (SoundCloud'da yükleyen çoğu zaman sanatçı değil: "yt1s.com", hayran
/// hesapları; sanatçı adı başlığın başında olabilir).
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
    // Tam eşleşme isteği bazen yavaş: zaman aşımı aramaya geçmeyi engellemesin.
    if let Ok(r) = http.get(url).timeout(Duration::from_secs(8)).send().await
        && r.status().is_success()
        && let Ok(v) = r.json::<Value>().await
        && let Some(l) = from_record(&v)
    {
        return Ok(Some(l));
    }
    let want = Want { artist: &artist, title: &title, raw: title_raw, duration_ms };
    let core = core_title(&title);
    let found = lrclib_choose(&lrclib_search(http, &format!("{artist} {core}")).await?, &want, false);
    if found.as_ref().is_some_and(|l| l.synced) {
        return Ok(found);
    }
    let loose = lrclib_choose(&lrclib_search(http, core).await.unwrap_or_default(), &want, true);
    Ok(better(found, loose))
}

async fn lrclib_search(http: &reqwest::Client, q: &str) -> Result<Vec<Value>> {
    let url = reqwest::Url::parse_with_params(&format!("{API}/search"), &[("q", q)])?;
    // Bir kez yeniden dene (LRCLIB yoğunken ilk istek zaman aşımına uğrayabiliyor).
    let r = match http.get(url.clone()).timeout(Duration::from_secs(10)).send().await {
        Ok(r) => r,
        Err(_) => http.get(url).timeout(Duration::from_secs(12)).send().await?,
    };
    if !r.status().is_success() {
        return Ok(Vec::new());
    }
    Ok(r.json().await.unwrap_or_default())
}

/// Zamanlı olan zamansıza tercih edilir.
fn better(a: Option<Lyrics>, b: Option<Lyrics>) -> Option<Lyrics> {
    match (a, b) {
        (Some(a), Some(b)) if b.synced && !a.synced => Some(b),
        (a, b) => a.or(b),
    }
}

/// Aranan parça: arama sonuçlarındaki adayın bizim parçamız olup olmadığına karar verir.
struct Want<'a> {
    artist: &'a str,
    title: &'a str,
    /// Ham başlık (sanatçı adı içinde geçebilir).
    raw: &'a str,
    duration_ms: u64,
}

impl Want<'_> {
    /// `loose`: sanatçı tutmasa da kabul yolları açık (başlıkta sanatçı adı, ya da süre birebir
    /// tutuyor ve ad neredeyse aynı).
    fn matches(&self, got_title: &str, got_artists: &[&str], got_ms: f64, loose: bool) -> bool {
        let artist_n = norm(self.artist);
        // "Thug + Carti", "Future x Young Thug": parçalardan biri adayın sanatçısında geçerse yeter.
        let parts: Vec<String> = self.artist.split(['+', '&', ',', '/']).flat_map(|p| p.split(" x ")).map(norm).filter(|p| p.len() >= 4).collect();
        let artist_ok = artist_n.is_empty()
            || got_artists.iter().any(|a| {
                let a = norm(a);
                !a.is_empty() && (a.contains(&artist_n) || artist_n.contains(&a) || parts.iter().any(|p| a.contains(p.as_str())))
            });
        if !loose {
            return artist_ok && same_song(self.title, got_title);
        }
        // "Young Thug I Wanna Love You More" (yükleyen "yt1s.com"): baştaki sanatçı adı atılır.
        let mut mine = self.title.to_string();
        let mut credited = artist_ok;
        let raw_n = norm(self.raw);
        for a in got_artists {
            let an = norm(a);
            if an.len() < 3 {
                continue;
            }
            if let Some(rest) = strip_words(&mine, a) {
                mine = rest;
                credited = true;
            } else if raw_n.contains(&an) {
                credited = true;
            }
        }
        let dur_ok = self.duration_ms > 0 && got_ms > 0.0 && (got_ms - self.duration_ms as f64).abs() <= 2500.0;
        let sim = similarity(&mine, got_title);
        (credited && (sim >= 0.75 || same_song(&mine, got_title))) || (dur_ok && sim >= 0.9 && tokens(&mine).len() >= 2)
    }
}

/// `s` `prefix` sözcükleriyle başlıyorsa geri kalanı ("Young Thug Digits" − "Young Thug").
fn strip_words(s: &str, prefix: &str) -> Option<String> {
    let (ws, wp) = (tokens(s), tokens(prefix));
    (!wp.is_empty() && ws.len() > wp.len() && ws[..wp.len()] == wp[..]).then(|| {
        // Özgün yazımı koru: önekin sözcük sayısı kadar sözcüğü at.
        let mut rest = s.trim_start();
        for _ in 0..prefix.split_whitespace().count() {
            rest = rest.split_once(char::is_whitespace).map_or("", |(_, r)| r).trim_start();
        }
        rest.trim_start_matches(|c: char| !c.is_alphanumeric()).to_string()
    })
}

/// LRCLIB arama sonuçlarından en iyisi: süresi ±4 sn tutan zamanlı kayıt; yoksa hız değişmiş
/// ya da biraz kesik sürüme göre ölçeklenmiş zamanlı kayıt; o da yoksa zamansız.
fn lrclib_choose(list: &[Value], want: &Want, loose: bool) -> Option<Lyrics> {
    let duration_ms = want.duration_ms;
    let target = duration_ms as f64 / 1000.0;
    let same: Vec<&Value> = list
        .iter()
        .filter(|v| want.matches(v["trackName"].as_str().unwrap_or(""), &[v["artistName"].as_str().unwrap_or("")], v["duration"].as_f64().unwrap_or(0.0) * 1000.0, loose))
        .collect();
    let close = |v: &&Value| duration_ms == 0 || (v["duration"].as_f64().unwrap_or(0.0) - target).abs() <= 4.0;
    let best = same.iter().filter(|v| close(v)).max_by_key(|v| (v["syncedLyrics"].is_string(), -((v["duration"].as_f64().unwrap_or(0.0) - target).abs() * 10.0) as i64));
    if let Some(l) = best.and_then(|v| from_record(v)) {
        return Some(l);
    }
    // Süresi tutmayan zamanlı kayıt: hızlandırılmış/yavaşlatılmış sürümse zaman damgaları süre
    // oranıyla ölçeklenir; birkaç saniye kesik/uzun yüklemeyse olduğu gibi (kullanıcı kaydırır).
    let tempo = tempo_hint(want.raw);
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
            l.span_ms = (l.span_ms as f64 * ratio) as u64;
        }
        l.approx = true;
        return Some(l);
    }
    same.first().and_then(|v| from_record(v)).map(|mut l| {
        l.synced = false;
        l.words.clear();
        l.lines.iter_mut().for_each(|(t, _)| *t = 0);
        l
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Tempo {
    Up,
    Down,
}

/// Başlıktan hız değişikliği ipucu ("sped up", "nightcore", "slowed").
pub(crate) fn tempo_hint(title: &str) -> Option<Tempo> {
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

/// Bütün yedek kaynaklara aynı anda bak; bulunanların hepsi (listeden seçilsin diye): zamanlılar
/// önce.
pub async fn all(http: &reqwest::Client, artist: &str, title: &str, album: &str, duration_ms: u64) -> Vec<Lyrics> {
    let (a, b, c) = tokio::join!(lrclib(http, artist, title, album, duration_ms), netease(http, artist, title, duration_ms), genius(http, artist, title));
    let mut out: Vec<Lyrics> = [a, b, c].into_iter().filter_map(|r| r.ok().flatten()).collect();
    out.sort_by_key(|l| (!l.synced, l.words.is_empty()));
    out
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
    let title_raw = title;
    let (artist, title) = clean(artist, title);
    if title.is_empty() {
        return Ok(None);
    }
    let target = duration_ms as f64;
    let want = Want { artist: &artist, title: &title, raw: title_raw, duration_ms };
    // Önce sanatçı + ad, bulunamazsa yalnız adla (gevşek eşleşme; bkz. `Want::matches`).
    let mut found = None;
    let core = core_title(&title);
    for (q, loose) in [(format!("{artist} {core}"), false), (core.to_string(), true)] {
        let url = reqwest::Url::parse_with_params("https://music.163.com/api/search/get", &[("s", q), ("type", "1".into()), ("limit", "10".into())])?;
        let v: Value = http.get(url).header("User-Agent", UA).header("Referer", "https://music.163.com/").timeout(Duration::from_secs(8)).send().await?.json().await?;
        let songs = v["result"]["songs"].as_array().cloned().unwrap_or_default();
        found = songs
            .into_iter()
            .filter(|s| {
                let names: Vec<&str> = s["artists"].as_array().map(|a| a.iter().filter_map(|x| x["name"].as_str()).collect()).unwrap_or_default();
                want.matches(s["name"].as_str().unwrap_or(""), &names, s["duration"].as_f64().unwrap_or(0.0), loose)
            })
            .min_by_key(|s| (s["duration"].as_f64().unwrap_or(0.0) - target).abs() as i64);
        if found.is_some() {
            break;
        }
    }
    let Some(song) = found else { return Ok(None) };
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
    Ok(Some(Lyrics { synced, lines, words: if synced { words } else { Vec::new() }, provider: "NetEase".into(), color: None, approx: synced && !close, span_ms: (rec * scale.unwrap_or(1.0)) as u64, heard: false }))
}

/// Genius: arama ve şarkı sayfasındaki söz bölümleri (zamansız).
pub async fn genius(http: &reqwest::Client, artist: &str, title: &str) -> Result<Option<Lyrics>> {
    let title_raw = title;
    let (artist, title) = clean(artist, title);
    if title.is_empty() {
        return Ok(None);
    }
    let want = Want { artist: &artist, title: &title, raw: title_raw, duration_ms: 0 };
    let mut page: Option<String> = None;
    let core = core_title(&title);
    for (q, loose) in [(format!("{artist} {core}"), false), (core.to_string(), true)] {
        let url = reqwest::Url::parse_with_params("https://genius.com/api/search/multi", &[("per_page", "5".to_string()), ("q", q)])?;
        let v: Value = http.get(url).header("User-Agent", UA).timeout(Duration::from_secs(8)).send().await?.json().await?;
        let hits: Vec<Value> = v["response"]["sections"].as_array().cloned().unwrap_or_default().iter().flat_map(|s| s["hits"].as_array().cloned().unwrap_or_default()).filter(|h| h["type"] == "song").collect();
        page = hits
            .iter()
            .map(|h| &h["result"])
            .find(|r| want.matches(r["title"].as_str().unwrap_or(""), &[r["primary_artist"]["name"].as_str().unwrap_or(""), r["artist_names"].as_str().unwrap_or("")], 0.0, loose))
            .and_then(|r| r["url"].as_str().map(String::from));
        if page.is_some() {
            break;
        }
    }
    let Some(page) = page else { return Ok(None) };
    let html = http.get(&page).header("User-Agent", UA).timeout(Duration::from_secs(10)).send().await?.text().await?;
    let lines = genius_lines(&html);
    if lines.iter().filter(|l| !l.is_empty()).count() < 3 {
        return Ok(None);
    }
    Ok(Some(Lyrics { synced: false, lines: lines.into_iter().map(|l| (0, l)).collect(), words: Vec::new(), provider: "Genius".into(), color: None, approx: false, span_ms: 0, heard: false }))
}

/// Söz parçasıyla şarkı bul (Genius'un "lyric" bölümü sözlerin içinde arar):
/// en fazla `n` adet (başlık, sanatçı), önce söz eşleşmeleri sonra başlık eşleşmeleri.
pub async fn search_by_lyrics(http: &reqwest::Client, q: &str, n: usize) -> Vec<(String, String)> {
    let Ok(url) = reqwest::Url::parse_with_params("https://genius.com/api/search/multi", &[("per_page", "5"), ("q", q)]) else {
        return Vec::new();
    };
    let Ok(resp) = http.get(url).header("User-Agent", UA).timeout(Duration::from_secs(8)).send().await else { return Vec::new() };
    let Ok(v) = resp.json::<Value>().await else { return Vec::new() };
    let sections = v["response"]["sections"].as_array().cloned().unwrap_or_default();
    let mut out: Vec<(String, String)> = Vec::new();
    for kind in ["lyric", "song"] {
        for h in sections.iter().filter(|s| s["type"] == kind).flat_map(|s| s["hits"].as_array().cloned().unwrap_or_default()) {
            let r = &h["result"];
            let (Some(title), Some(artist)) = (r["title"].as_str(), r["primary_artist"]["name"].as_str()) else { continue };
            let pair = (title.trim().to_string(), artist.trim().to_string());
            if !out.contains(&pair) {
                out.push(pair);
            }
        }
    }
    out.truncate(n);
    out
}

/// Elle yapıştırılan düz metinden sözler ("elle" sağlayıcısı; zamansız, boş satırlar atlanır).
pub fn from_text(text: &str) -> Lyrics {
    let lines: Vec<(u64, String)> = text.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| (0, l.to_string())).collect();
    Lyrics { synced: false, lines, words: Vec::new(), provider: "elle".into(), color: None, approx: false, span_ms: 0, heard: false }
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

pub(crate) fn norm(s: &str) -> String {
    tokens(s).concat()
}

fn from_record(v: &Value) -> Option<Lyrics> {
    if v["instrumental"].as_bool() == Some(true) {
        return None;
    }
    if let Some(s) = v["syncedLyrics"].as_str().filter(|s| !s.trim().is_empty()) {
        let (lines, words) = parse_lrc(s);
        if !lines.is_empty() {
            let span_ms = (v["duration"].as_f64().unwrap_or(0.0) * 1000.0) as u64;
            return Some(Lyrics { synced: true, lines, words, provider: "LRCLIB".into(), color: None, approx: false, span_ms, heard: false });
        }
    }
    let plain = v["plainLyrics"].as_str().filter(|s| !s.trim().is_empty())?;
    let lines = plain.lines().map(|l| (0, l.trim().to_string())).collect();
    Some(Lyrics { synced: false, lines, words: Vec::new(), provider: "LRCLIB".into(), color: None, approx: false, span_ms: 0, heard: false })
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
/// Süslü yazımlar ("ᴀɪɴᴛ ʀᴏᴄᴋɪɴ", "𝐒𝐭𝐮𝐧𝐧𝐚") düz harfe çevrilir, emojiler ve süs işaretleri atılır.
pub fn clean(artist: &str, title: &str) -> (String, String) {
    let tidy = |s: &str| -> String {
        let s: String = fold_fancy(s).chars().filter(|c| c.is_alphanumeric() || c.is_whitespace() || c.is_ascii_punctuation() || "’‘“”–—".contains(*c)).collect();
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let mut artist = tidy(artist.split(", ").next().unwrap_or(artist));
    let mut title = tidy(title);
    // Tire türleri aynı ayraç.
    for d in [" – ", " — "] {
        title = title.replace(d, " - ");
    }
    if let Some((a, t)) = title.split_once(" - ").map(|(a, t)| (a.trim().to_string(), t.trim().to_string()))
        && !a.is_empty()
        && !t.is_empty()
        && !t.to_lowercase().contains("remaster")
    {
        artist = a;
        title = t;
    }
    // "Parça | prod. X", "Parça ~ slowed", "Parça // 2019": sağ taraf ek bilgi.
    for d in [" | ", " ~ ", " // "] {
        if let Some((l, _)) = title.split_once(d)
            && !l.trim().is_empty()
        {
            title = l.trim().to_string();
        }
    }
    // Parantez içi ekler: feat., prod., official, lyric, video, audio, remaster, sped up…
    let noise = ["feat", "ft.", "prod", "official", "lyric", "video", "audio", "remaster", "explicit", "clean", "sped", "slowed", "free dl", "unreleased", "leak", "snippet", "visualizer", "hq", "cdq"];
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
    let edge = |c: char| !c.is_alphanumeric() && !")]!?'\"".contains(c);
    (artist.trim_matches(edge).to_string(), title.trim_matches(edge).trim().to_string())
}

/// Süslü Unicode harfleri düz harfe: küçük büyük harfler (ᴀʙᴄ), matematiksel kalın/italik
/// (𝐀𝐁𝐂, 𝘢𝘣𝘤), tam genişlik (ＡＢＣ), daire içi (Ⓐⓑⓒ).
fn fold_fancy(s: &str) -> String {
    const SMALL: &[(char, char)] = &[
        ('ᴀ', 'a'), ('ʙ', 'b'), ('ᴄ', 'c'), ('ᴅ', 'd'), ('ᴇ', 'e'), ('ꜰ', 'f'), ('ɢ', 'g'), ('ʜ', 'h'), ('ɪ', 'i'), ('ᴊ', 'j'), ('ᴋ', 'k'), ('ʟ', 'l'), ('ᴍ', 'm'),
        ('ɴ', 'n'), ('ᴏ', 'o'), ('ᴘ', 'p'), ('ǫ', 'q'), ('ʀ', 'r'), ('ꜱ', 's'), ('ᴛ', 't'), ('ᴜ', 'u'), ('ᴠ', 'v'), ('ᴡ', 'w'), ('ʏ', 'y'), ('ᴢ', 'z'),
    ];
    s.chars()
        .map(|c| {
            let u = c as u32;
            let letter = |k: u32| if k < 26 { char::from(b'A' + k as u8) } else { char::from(b'a' + (k - 26) as u8) };
            match u {
                0xFF01..=0xFF5E => char::from_u32(u - 0xFEE0).unwrap_or(c),
                0x1D400..=0x1D6A3 => letter((u - 0x1D400) % 52),
                0x1D7CE..=0x1D7FF => char::from(b'0' + ((u - 0x1D7CE) % 10) as u8),
                0x24B6..=0x24CF => char::from(b'A' + (u - 0x24B6) as u8),
                0x24D0..=0x24E9 => char::from(b'a' + (u - 0x24D0) as u8),
                _ => SMALL.iter().find(|(f, _)| *f == c).map_or(c, |(_, t)| *t),
            }
        })
        .collect()
}

/// Karşılaştırma için sözcükler: süs harfleri düz, aksanlar atılmış, kesme işareti yok
/// ("Don't" = "Dont").
pub(crate) fn tokens(s: &str) -> Vec<String> {
    let s: String = fold_fancy(s)
        .to_lowercase()
        .chars()
        .filter(|c| !"'’‘".contains(*c))
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' | 'ı' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ş' => 's',
            'ğ' => 'g',
            'ñ' => 'n',
            c => c,
        })
        .collect();
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// İki sözcük aynı mı (bir harflik yazım farkına toleranslı: "Hoe" ~ "Ho"; uzunlarda iki).
pub(crate) fn word_like(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let (la, lb) = (a.chars().count(), b.chars().count());
    if la.min(lb) < 2 || la.max(lb) < 3 {
        return false;
    }
    edits(a, b) <= if la.min(lb) >= 7 { 2 } else { 1 }
}

/// Levenshtein uzaklığı.
fn edits(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(ca != *cb)).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// İki adın benzerliği 0..1 (iki yönlü sözcük örtüşmesi). Adların parantezsiz/tiresiz
/// çekirdekleri de karşılaştırılır: "Ho Tendencies (I Got)" ~ "Hoe Tendencies".
pub(crate) fn similarity(a: &str, b: &str) -> f32 {
    let core = core_title;
    let score = |a: &str, b: &str| -> f32 {
        let (ta, tb) = (tokens(a), tokens(b));
        if ta.is_empty() || tb.is_empty() {
            return 0.0;
        }
        let hit_a = ta.iter().filter(|w| tb.iter().any(|v| word_like(w, v))).count();
        let hit_b = tb.iter().filter(|w| ta.iter().any(|v| word_like(w, v))).count();
        (hit_a + hit_b) as f32 / (ta.len() + tb.len()) as f32
    };
    score(a, b).max(score(core(a), core(b)))
}

/// Adın parantezsiz/tiresiz çekirdeği: "War Ready (Rich Gang Tour)" → "War Ready".
pub(crate) fn core_title(s: &str) -> &str {
    let cut = s.find(['(', '[']).unwrap_or(s.len()).min(s.find(" - ").unwrap_or(s.len()));
    let c = s[..cut].trim();
    if c.is_empty() { s } else { c }
}

/// Arama sonucundaki ad bizim parçamız mı (büyük/küçük harf, ekler ve küçük yazım
/// farklarından bağımsız).
pub(crate) fn same_song(want: &str, got: &str) -> bool {
    let got = clean("", got).1;
    let (a, b) = (tokens(want).concat(), tokens(&got).concat());
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let (short, long) = if a.len() <= b.len() { (&a, &b) } else { (&b, &a) };
    (short.len() >= 4 && long.contains(short.as_str()) && short.len() * 4 >= long.len() * 3) || a == b || similarity(want, &got) >= 0.75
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

    #[test]
    fn fuzzy_titles_and_fancy_letters_match() {
        assert!(same_song("Hoe Tendencies", "Ho Tendencies (I Got)"));
        assert!(same_song("Dont Know", "Don't Know"));
        assert_eq!(clean("x", "ᴀɪɴᴛ ʀᴏᴄᴋɪɴ ɢᴏʟᴅ ~").1, "aint rockin gold");
        assert_eq!(clean("x", "𝐒𝐭𝐮𝐧𝐧𝐚 🔥 | prod. Flame").1, "Stunna");
        assert!(!same_song("Go", "Good Life"));
        assert!(!same_song("Love", "Love Me Like You Do"));
        assert!(!same_song("Friend", "Best Friend"));
        let w = Want { artist: "yt1s.com", title: "Young Thug I Wanna Love You More", raw: "Young Thug I Wanna Love You More", duration_ms: 200_000 };
        assert!(!w.matches("I Wanna Love You More", &["Young Thug"], 0.0, false));
        assert!(w.matches("I Wanna Love You More", &["Young Thug"], 0.0, true));
        assert!(!w.matches("I Wanna Love You More", &["Someone Else"], 150_000.0, true), "sanatçı da süre de tutmuyor");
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
