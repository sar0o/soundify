//! SoundCloud parçalarında gerçek sanatçıyı bulma.
//!
//! SoundCloud'da parçayı çoğu zaman sanatçının kendisi değil bir hayran hesabı yükler
//! ("THUGGERSHARDDRIVE"); asıl sanatçı başlıktadır: "Young Thug - Stunna (prod. X) [Unreleased]",
//! bazen ters: "Beast - Young Thug", konuklar "ft TI & Jeremih", "(feat. Lil Duke, Gunna)".
//! Burada başlık ayrıştırılır: sanatçılar ve konuklar ayrılır, yapımcı ve gürültü ekleri
//! ("Official Video", "Leak", "(DigitalDripped.com)", ".mp3") atılır, sürüm bilgisi ("Remix",
//! "Sped Up", "V2") kalır. Hangi tarafın sanatçı olduğu kütüphanedeki bilinen sanatçı adlarıyla
//! (Spotify kayıtlarından öğrenilir) çözülür; bilinen ad Spotify sanatçısına bağlanır, böylece
//! hayran yüklemeleri de doğru sanatçının altında toplanır.

use std::{
    collections::HashMap,
    sync::{LazyLock, RwLock},
};

/// Bilinen sanatçılar: sadeleştirilmiş ad → (asıl yazılışı, Spotify kimliği).
static KNOWN: LazyLock<RwLock<HashMap<String, (String, String)>>> = LazyLock::new(Default::default);

/// Hayran hesaplarının asıl sanatçısı (kütüphaneden öğrenilir, bkz. `uploader_artists`):
/// yükleyen kimliği → (ad, kimlik).
static UPLOADERS: LazyLock<RwLock<HashMap<String, (String, String)>>> = LazyLock::new(Default::default);

/// Kütüphanedeki SoundCloud parçalarından hayran hesaplarının sanatçılarını öğren; sonradan
/// gelen yüklemeleri de `apply` bununla düzeltir.
pub fn learn_uploaders(tracks: &[crate::model::Track]) {
    *UPLOADERS.write().unwrap() = uploader_artists(tracks);
}

/// Öğrenilmiş hayran hesaplarına göre düzeltme (bkz. `by_uploader`).
pub fn fix_by_uploader(t: &crate::model::Track) -> Option<crate::model::Track> {
    by_uploader(t, &UPLOADERS.read().unwrap())
}

/// Adı karşılaştırma için sadeleştir: küçük harf, yalnız harf ve rakam ("Young Thug" ve
/// "YOUNGTHUG" aynı).
pub fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Sanatçı adlarını öğren: (ad, kimlik). Kimliği olmayanlar (yalnız adı bilinen) da tutulur.
pub fn learn<'a>(artists: impl IntoIterator<Item = (&'a str, &'a str)>) {
    let mut k = KNOWN.write().unwrap();
    for (name, id) in artists {
        let n = norm(name);
        if n.len() < 2 {
            continue;
        }
        match k.get(&n) {
            Some((_, old)) if !old.is_empty() || id.is_empty() => {}
            _ => {
                k.insert(n, (name.to_string(), id.to_string()));
            }
        }
    }
}

/// Ad bilinen bir sanatçı mı: (asıl yazılış, kimlik).
pub fn known(name: &str) -> Option<(String, String)> {
    let n = norm(name);
    if n.len() < 2 {
        return None;
    }
    KNOWN.read().unwrap().get(&n).cloned()
}

/// Çözümlemeyi parçaya uygula: sade başlık, sanatçılar ve (asıl sanatçı yükleyen değilse)
/// yükleyen hesap.
pub fn apply(t: &mut crate::model::Track, raw: &str, uploader: (&str, &str), publisher: Option<&str>) {
    let c = attribute(raw, uploader, publisher);
    fill(t, c.title, &c.artists, c.detected.then_some(uploader));
    // Başlıkta sanatçı yok ama yükleyen bilinen bir hayran hesabı ("THUGGERSHARDDRIVE").
    if let Some(n) = fix_by_uploader(t) {
        *t = n;
    }
}

/// Sanatçısı başlıktan bulunamamış (yükleyende kalmış) kaydı yeniden çözümle. Eski sürüm
/// SoundCloud'un yükleyen adıyla doldurduğu dağıtımcı bilgisine güvenip başlığa hiç
/// bakmıyordu ("ThuggerVault" · "Young Thug - Closing Arguments"). Konuklar başlıktan önceden
/// ayrıldığı için kayıttaki listeden geri eklenir. Değişiklik yoksa `None`.
pub fn reparse(t: &crate::model::Track) -> Option<crate::model::Track> {
    if !t.uploader.is_empty() || t.title.is_empty() {
        return None;
    }
    let links = t.artist_links();
    let (name, id) = *links.first()?;
    let c = attribute(&t.title, (name, id), None);
    if !c.detected {
        return None;
    }
    let mut artists = c.artists;
    for (n, i) in links.iter().skip(1) {
        if !artists.iter().any(|(a, _)| norm(a) == norm(n)) {
            artists.push((n.to_string(), i.to_string()));
        }
    }
    let mut out = t.clone();
    fill(&mut out, c.title, &artists, Some((name, id)));
    (out.title != t.title || out.artist != t.artist || out.artists != t.artists).then_some(out)
}

/// Yükleyen hesabın asıl sanatçısı: hayran hesapları ("THUGGERSHARDDRIVE", "ThuggerVault") hep
/// aynı sanatçıyı yükler. Hesabın sanatçısı bulunmuş yüklemelerinin en az 3'ü ve %70'i aynı
/// sanatçıysa o sanatçı. Kimlik → (ad, kimlik).
pub fn uploader_artists(tracks: &[crate::model::Track]) -> HashMap<String, (String, String)> {
    // Yükleyen → sanatçı (sade ad) → (kaç kez, (ad, kimlik)).
    type Counts = HashMap<String, (usize, (String, String))>;
    let mut by: HashMap<&str, Counts> = HashMap::new();
    for t in tracks {
        let Some((_, up_id)) = t.uploader() else { continue };
        let Some((name, id)) = t.artist_links().first().copied() else { continue };
        let e = by.entry(up_id).or_default().entry(norm(name)).or_insert((0, (name.to_string(), id.to_string())));
        e.0 += 1;
        // Spotify'a bağlı yazılışı tercih et.
        if !e.1.1.starts_with("spotify:") && id.starts_with("spotify:") {
            e.1 = (name.to_string(), id.to_string());
        }
    }
    by.into_iter()
        .filter_map(|(up, counts)| {
            let total: usize = counts.values().map(|c| c.0).sum();
            let (n, best) = counts.into_values().max_by_key(|c| c.0)?;
            (n >= 3 && n * 10 >= total * 7).then(|| (up.to_string(), best))
        })
        .collect()
}

/// Yükleyen hesabın asıl sanatçısına göre düzelt: sanatçısı yükleyende kalmış parça ya da
/// başlıktan bozuk okunmuş sanatçı ("THUG" → Young Thug: bilinmeyen ad, asıl sanatçının adında
/// geçiyor). Değişiklik yoksa `None`.
pub fn by_uploader(t: &crate::model::Track, profiles: &HashMap<String, (String, String)>) -> Option<crate::model::Track> {
    match t.uploader() {
        // Sanatçı yükleyende kalmış: kimliği yükleyenin kimliği.
        None => {
            let (name, id) = profiles.get(&t.artist_id)?;
            if !t.artist_id.starts_with("sc-user:") || norm(name) == norm(&t.artist) {
                return None;
            }
            // Konuklar (başlıktan) korunur; yalnız ana sanatçı değişir.
            let links = t.artist_links();
            let (up_name, up_id) = (links[0].0.to_string(), t.artist_id.clone());
            let mut artists: Vec<(String, String)> = links.iter().map(|(a, i)| (a.to_string(), i.to_string())).collect();
            artists[0] = (name.clone(), id.clone());
            artists.dedup_by(|a, b| norm(&a.0) == norm(&b.0));
            let mut n = t.clone();
            n.artist = artists.iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>().join(", ");
            n.artist_id = id.clone();
            n.artists = crate::model::encode_artists(artists.iter().map(|(a, i)| (a.as_str(), i.as_str())));
            n.set_uploader(&up_name, &up_id);
            Some(n)
        }
        Some((_, up_id)) => {
            let (name, id) = profiles.get(up_id)?;
            let links = t.artist_links();
            let (first, _) = *links.first()?;
            let (f, full) = (norm(first), norm(name));
            if f == full || f.len() < 4 || !full.contains(&f) || known(first).is_some() {
                return None;
            }
            let mut artists: Vec<(String, String)> = links.iter().map(|(a, i)| (a.to_string(), i.to_string())).collect();
            artists[0] = (name.clone(), id.clone());
            let mut n = t.clone();
            n.artist = artists.iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>().join(", ");
            n.artist_id = id.clone();
            n.artists = crate::model::encode_artists(artists.iter().map(|(a, i)| (a.as_str(), i.as_str())));
            Some(n)
        }
    }
}

/// Başlık, sanatçılar ve yükleyen (sanatçılardan biri değilse) alanlarını yaz.
fn fill(t: &mut crate::model::Track, title: String, artists: &[(String, String)], uploader: Option<(&str, &str)>) {
    t.title = title;
    t.artist = artists.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ");
    t.artist_id = artists.first().map(|(_, id)| id.clone()).unwrap_or_default();
    t.artists = crate::model::encode_artists(artists.iter().map(|(n, id)| (n.as_str(), id.as_str())));
    t.uploader.clear();
    if let Some((name, id)) = uploader.filter(|(n, _)| !artists.iter().any(|(a, _)| norm(a) == norm(n))) {
        t.set_uploader(name, id);
    }
}

/// Ayrıştırma sonucu.
#[derive(Debug, Clone, PartialEq)]
pub struct Credit {
    /// Sade başlık.
    pub title: String,
    /// Sanatçılar sırasıyla (ana sanatçılar, sonra konuklar): (ad, kimlik; bilinmiyorsa boş).
    pub artists: Vec<(String, String)>,
    /// Sanatçı başlıktan çıkarıldı (yükleyen değil).
    pub detected: bool,
}

/// Başlıktan sanatçıyı çıkar. `uploader` (ad, `sc-user:…`) başlıkta sanatçı yoksa kullanılır;
/// `publisher` SoundCloud'un dağıtımcı bilgisindeki sanatçı (varsa en güvenilir kaynak).
pub fn attribute(raw: &str, uploader: (&str, &str), publisher: Option<&str>) -> Credit {
    let mut feats: Vec<String> = Vec::new();
    // Parantez içinde tek başına bilinen sanatçı: "Yessirski (Young Thug Only)".
    let mut bracketed: Vec<String> = Vec::new();
    let mut t = clean_raw(raw);
    t = strip_brackets(&t, &mut feats, &mut bracketed);
    t = strip_tails(&t, &mut feats);
    // SoundCloud dağıtımcı sanatçısını boş bırakılınca yükleyenin adıyla doldurur; o zaman bilgi
    // taşımaz, başlık çözümlenmeli.
    let publisher = publisher.map(str::trim).filter(|p| norm(p).len() >= 2 && norm(p) != norm(uploader.0));
    let names_publisher = |s: &str| publisher.is_some_and(|p| norm(s) == norm(p) || split_artists(s).iter().any(|a| norm(a) == norm(p)));

    let (artist_part, title_part, detected) = match split_once_dash(&t) {
        // "Parça - feat. X" ve "ft X & Y - Parça": ana sanatçı başlıkta yazılmamış.
        Some((l, r)) if starts_feat(&l) || starts_feat(&r) => {
            let (guests, title) = if starts_feat(&r) { (r, l) } else { (l, r) };
            feats.extend(split_artists(&strip_feat_word(&guests)));
            match publisher {
                Some(p) => (p.to_string(), title, true),
                None => (uploader.0.to_string(), title, false),
            }
        }
        Some((l, r)) => {
            let (left_known, right_known) = (all_known(&l), all_known(&r));
            if names_publisher(&l) || (left_known && !names_publisher(&r)) {
                (l, r, true)
            } else if names_publisher(&r) || right_known {
                (r, l, true)
            } else if let Some(p) = publisher {
                // İki taraf da tanınmıyor: dağıtımcı bilgisi daha güvenilir.
                (p.to_string(), t.clone(), true)
            } else if is_version_tag(&r) {
                // "Parça - Sped Up": tire sürüm ayracı, sanatçı yükleyen.
                (uploader.0.to_string(), t.clone(), false)
            } else {
                (l, r, true)
            }
        }
        None => match (publisher, known_prefix(&t), known_suffix(&t)) {
            (Some(p), _, _) => (p.to_string(), t.clone(), true),
            // "Young Thug There It Go": başta bilinen sanatçı, tire yok.
            (None, Some((artist, rest)), _) => (artist, rest, true),
            // "BE WITH YOU YOUNG THUG": sonda.
            (None, None, Some((rest, artist))) => (artist, rest, true),
            (None, None, None) if !bracketed.is_empty() => (std::mem::take(&mut bracketed).join(", "), t.clone(), true),
            (None, None, None) => (uploader.0.to_string(), t.clone(), false),
        },
    };
    feats.append(&mut bracketed);

    // Sanatçı kısmındaki "ft./x/&" ayrımları ve "(üyeler)" açıklaması.
    let mut artist_part = artist_part;
    if let Some(i) = artist_part.find('(') {
        artist_part.truncate(i);
    }
    let mut names = split_artists(&artist_part);
    names.extend(feats);
    let mut title = strip_track_number(title_part.trim()).trim().to_string();
    title = unquote(&title);
    if title.is_empty() {
        title = clean_raw(raw);
    }

    let mut out: Vec<(String, String)> = Vec::new();
    for n in names {
        // "Young Thug (Rich Gang Tour)" → "Young Thug".
        let n = match n.find('(') {
            Some(i) => n[..i].to_string(),
            None => n,
        };
        let n = n.trim().trim_matches(|c: char| c == ',' || c == '.' || c == '-').trim().to_string();
        if n.is_empty() || out.iter().any(|(o, _)| norm(o) == norm(&n)) {
            continue;
        }
        let (name, id) = match resolve(&n) {
            Some(k) => k,
            // Yükleyenin kendisi: kendi yazılışıyla.
            None if norm(&n) == norm(uploader.0) => (uploader.0.to_string(), String::new()),
            None => (fix_case(&n), String::new()),
        };
        out.push((name, id));
    }
    // Sanatçı yükleyenin kendisiyse SoundCloud sayfası (Spotify'da bilinmiyorsa).
    for (name, id) in out.iter_mut() {
        if id.is_empty() && norm(name) == norm(uploader.0) {
            *id = uploader.1.to_string();
        }
    }
    if out.is_empty() {
        out.push((uploader.0.to_string(), uploader.1.to_string()));
    }
    let detected = detected && !(out.len() == 1 && norm(&out[0].0) == norm(uploader.0));
    Credit { title, artists: out, detected }
}

/// Dosya uzantısı, başta/sonda boşluk ve ayraç artıkları; çift boşluklar.
fn clean_raw(raw: &str) -> String {
    let mut t = raw.trim().to_string();
    for ext in [".mp3", ".wav", ".m4a", ".flac", ".aac"] {
        if t.to_lowercase().ends_with(ext) {
            t.truncate(t.len() - ext.len());
        }
    }
    // Albüm sırası bitişik: "03-Rich Homie Quan-Pass Around" ("2-Chainz" gibi tek haneli kalır).
    let b = t.as_bytes();
    if b.len() > 3 && b[0].is_ascii_digit() && b[1].is_ascii_digit() && (b[2] == b'-' || b[2] == b'.') && b[3].is_ascii_alphabetic() {
        t.drain(..3);
    }
    // Dosya adı gibi yüklenenler: "LIL_BABY_-_WHAT_SHE_LIKE".
    if !t.contains(' ') && t.contains('_') {
        t = t.replace('_', " ");
    }
    let t = t.trim_matches(|c: char| c == '|' || c == '*' || c.is_whitespace());
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Parantez/köşeli parantez içleri: konuk → `feats`, yapımcı ve gürültü atılır, sürüm bilgisi
/// ve tanınmayanlar kalır (parantez biçimi düzeltilir). Kapanmamış parantez sonuna kadar sayılır.
fn strip_brackets(t: &str, feats: &mut Vec<String>, artists: &mut Vec<String>) -> String {
    let mut out = String::new();
    let mut rest = t;
    while let Some(i) = rest.find(['(', '[', '{']) {
        out.push_str(&rest[..i]);
        let open = rest[i..].chars().next().unwrap();
        let close = match open {
            '(' => ')',
            '[' => ']',
            _ => '}',
        };
        let after = &rest[i + open.len_utf8()..];
        let (inner, next) = match after.find(close) {
            Some(j) => (&after[..j], &after[j + close.len_utf8()..]),
            None => (after, ""),
        };
        let low = inner.trim().to_ascii_lowercase();
        if starts_feat(inner.trim()) {
            feats.extend(split_artists(&strip_feat_word(inner.trim())));
        } else if is_noise(&low) || low.starts_with("prod") {
            // at
        } else if let Some(a) = bracket_artist(inner) {
            artists.push(a);
        } else if !inner.trim().is_empty() {
            out.push_str(&format!(" ({})", inner.trim()));
        }
        rest = next;
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Parantez içi bilinen sanatçı(lar) ve "only/solo/verse" ise ("Young Thug Only", "Gunna
/// Verse"). Yalnız ad yetmez: "(UNFOONK)" gibi sürüm adları sanatçı adıyla çakışabiliyor.
fn bracket_artist(inner: &str) -> Option<String> {
    let mut words: Vec<&str> = inner.split_whitespace().collect();
    let len = words.len();
    while words.last().is_some_and(|w| ["only", "solo", "verse", "version", "part"].contains(&w.to_ascii_lowercase().as_str())) {
        words.pop();
    }
    let name = words.join(" ");
    (words.len() < len && all_known(&name)).then_some(name)
}

/// Sürüm ayracı mı ("Sped Up", "Remix", "Live", "Instrumental"): tirenin sağında sanatçı yok.
fn is_version_tag(s: &str) -> bool {
    const TAGS: [&str; 16] = ["remix", "sped", "slowed", "reverb", "nightcore", "live", "instrumental", "acoustic", "version", "edit", "mix", "remaster", "remastered", "demo", "extended", "intro"];
    let words: Vec<String> = s.split_whitespace().map(|w| w.to_ascii_lowercase().trim_matches(|c: char| !c.is_alphanumeric()).to_string()).collect();
    words.len() <= 3 && words.iter().any(|w| TAGS.contains(&w.as_str()))
}

/// Parantezsiz kuyruklar: "… ft TI & Jeremih", "… Prod By X", "#HASHTAG", sonda "Unreleased".
fn strip_tails(t: &str, feats: &mut Vec<String>) -> String {
    let mut t = t.to_string();
    // Etiketler.
    if let Some(i) = t.find(" #") {
        t.truncate(i);
    }
    // "@YoungThugWorld" gibi hesap adları.
    if t.split_whitespace().count() > 1 {
        t = t.split_whitespace().filter(|w| !(w.starts_with('@') && w.len() > 1)).collect::<Vec<_>>().join(" ");
    }
    loop {
        // Yalnız ASCII küçültme: bayt konumları özgün metinle aynı kalsın (kesme güvenli).
        let low = t.to_ascii_lowercase();
        let words: Vec<&str> = t.split_whitespace().collect();
        let Some(last) = words.last() else { break };
        let last_low = last.to_ascii_lowercase();
        let last_word = last_low.trim_matches(|c: char| !c.is_alphanumeric());
        let year = last_word.len() == 4 && (last_word.starts_with("19") || last_word.starts_with("20")) && last_word.chars().all(|c| c.is_ascii_digit());
        if words.len() > 1 && (NOISE_WORDS.contains(&last_word) || year) {
            t = words[..words.len() - 1].join(" ");
            continue;
        }
        // "prod by X" / "prod. X" sonda (tirenin sağında kalsın diye son tireden sonra arar).
        if let Some(i) = find_word(&low, &["prod. by", "prod by", "prod.", "produced by", "prod"]).filter(|&i| i > 0) {
            t.truncate(i);
            t = t.trim().to_string();
            continue;
        }
        // "NENE PEARLS on IG": yükleyenin sosyal medya notu.
        if let Some(i) = find_word(&low, &["on ig", "on instagram", "link in bio"]).filter(|&i| i > 0) {
            t.truncate(i);
            t = t.trim().to_string();
            continue;
        }
        break;
    }
    // Konuklar: tirenin sağ tarafında ya da başlığın sonunda "ft/feat/featuring".
    let low = t.to_ascii_lowercase();
    let dash = dash_pos(&t).map(|(i, len)| i + len).unwrap_or(0);
    if let Some(i) = find_word(&low[dash..], &["featuring", "feat.", "feat", "ft.", "ft", "w/"]).map(|i| i + dash) {
        let tail = t[i..].to_string();
        feats.extend(split_artists(&strip_feat_word(&tail)));
        t.truncate(i);
    }
    t.trim().trim_end_matches(['-', '–', '—', ',']).trim().to_string()
}

const NOISE_WORDS: [&str; 11] = ["unrealeased", "unreleased", "leak", "leaked", "snippet", "cdq", "hq", "fast", "exclusive", "official", "audio"];

/// Gürültü eki mi (parantez içi).
fn is_noise(low: &str) -> bool {
    const NOISE: [&str; 23] = [
        "official", "audio", "video", "visualizer", "lyric", "unreleased", "unrealeased", "leak", "snippet", "cdq", "hq", "explicit", "clean", "free download", "free dl", "exclusive",
        "www", ".com", "download", "mastered", "out now", "music video", "ripped",
    ];
    // "@hesap on IG": yükleyenin sosyal medya notu.
    NOISE.iter().any(|n| low.contains(n)) || low.contains('@') || (low.len() == 4 && low.chars().all(|c| c.is_ascii_digit()))
}

/// Konuk sözcüğüyle mi başlıyor ("feat. X", "ft X", "featuring X", "with X", "w/ X").
fn starts_feat(s: &str) -> bool {
    let l = s.trim().to_ascii_lowercase();
    ["feat.", "feat ", "ft.", "ft ", "featuring ", "with ", "w/"].iter().any(|p| l.starts_with(p))
}

fn strip_feat_word(s: &str) -> String {
    let l = s.trim();
    for p in ["featuring", "feat.", "feat", "ft.", "ft", "with", "w/"] {
        if l.to_ascii_lowercase().starts_with(p) {
            return l[p.len()..].trim().to_string();
        }
    }
    l.to_string()
}

/// `low` içinde sözcük sınırında başlayan ilk eşleşmenin yeri.
fn find_word(low: &str, words: &[&str]) -> Option<usize> {
    let mut best: Option<usize> = None;
    for w in words {
        let mut from = 0;
        while let Some(i) = low[from..].find(w).map(|i| i + from) {
            let before_ok = i == 0 || low[..i].ends_with(' ');
            let end = i + w.len();
            let after_ok = w.ends_with('.') || w.ends_with('/') || end >= low.len() || low[end..].starts_with(' ');
            if before_ok && after_ok {
                best = Some(best.map_or(i, |b: usize| b.min(i)));
                break;
            }
            from = i + w.len();
        }
    }
    best
}

/// İlk tire ayracının yeri ve uzunluğu (" - ", " – ", " — ", "- ", " -", " | ", " ~ ").
fn dash_pos(t: &str) -> Option<(usize, usize)> {
    [" - ", " – ", " — ", "- ", " -", " | ", " ~ "].iter().filter_map(|d| t.find(d).map(|i| (i, d.len()))).min_by_key(|(i, _)| *i)
}

fn split_once_dash(t: &str) -> Option<(String, String)> {
    if let Some((i, len)) = dash_pos(t) {
        let (l, r) = (t[..i].trim(), t[i + len..].trim());
        if !l.is_empty() && !r.is_empty() {
            return Some((l.to_string(), r.to_string()));
        }
    }
    // Boşluksuz tire ("Rich Homie Quan-Choices", "No Stoppin-lil baby", "Young Thug~Cry"): yalnız bir taraf
    // bilinen sanatçıysa; adın kendi tiresiyle ("Jay-Z", "Ty Dolla $ign") karışmasın.
    t.match_indices(['-', '~']).find_map(|(i, _)| {
        let (l, r) = (t[..i].trim(), t[i + 1..].trim());
        let bare = |s: &str| s.split('(').next().unwrap_or(s).trim().to_string();
        (!l.is_empty() && !r.is_empty() && (all_known(&bare(l)) || all_known(&bare(r)))).then(|| (l.to_string(), r.to_string()))
    })
}

/// "A x B & C, D ft. E" → [A, B, C, D, E]. Bütünü bilinen bir sanatçıysa ("Tyler, The Creator")
/// bölünmez.
fn split_artists(s: &str) -> Vec<String> {
    let s = s.trim();
    if s.is_empty() {
        return Vec::new();
    }
    if known(s).is_some() {
        return vec![s.to_string()];
    }
    let mut parts = vec![s.to_string()];
    // " and ", " + " gibi ayraçlar ad içinde de geçtiği için kullanılmaz ("Florence + The Machine").
    for sep in [" featuring ", " feat. ", " feat ", " ft. ", " ft ", " x ", " & ", ", ", " vs "] {
        parts = parts
            .into_iter()
            .flat_map(|p| {
                if known(&p).is_some() {
                    return vec![p];
                }
                let low = p.to_ascii_lowercase();
                let sep_low = sep.to_ascii_lowercase();
                let mut out = Vec::new();
                let mut start = 0;
                let mut from = 0;
                while let Some(i) = low[from..].find(&sep_low).map(|i| i + from) {
                    out.push(p[start..i].to_string());
                    start = i + sep.len();
                    from = start;
                }
                out.push(p[start..].to_string());
                out
            })
            .map(|p| p.trim().trim_start_matches("& ").to_string())
            .filter(|p| !p.is_empty())
            .collect();
    }
    parts
}

/// Bütün parçaları bilinen sanatçı mı.
fn all_known(s: &str) -> bool {
    let parts = split_artists(s);
    !parts.is_empty() && parts.iter().all(|p| resolve(p).is_some())
}

/// Bilinen sanatçı; birebir yoksa birkaç harf ön/son ekle yazılmışı ("Nba Youngboy Never Broke
/// Again" → "YoungBoy Never Broke Again") ya da tek adaylı kısaltması ("Lil Uzi" → "Lil Uzi
/// Vert"). Kısa adlar birebir eşleşmeli ("Future" ≠ "Futurex").
fn resolve(name: &str) -> Option<(String, String)> {
    known(name).or_else(|| {
        let n = norm(name);
        let k = KNOWN.read().unwrap();
        let longer = k
            .iter()
            .filter(|(kn, _)| kn.len() >= 8 && n.len() > kn.len() && n.len() - kn.len() <= 3 && (n.starts_with(kn.as_str()) || n.ends_with(kn.as_str())))
            .max_by_key(|(kn, _)| kn.len())
            .map(|(_, v)| v.clone());
        longer.or_else(|| {
            let mut shorter = k.iter().filter(|(kn, _)| n.len() >= 6 && kn.len() > n.len() && kn.len() - n.len() <= 4 && kn.starts_with(n.as_str()));
            match (shorter.next(), shorter.next()) {
                (Some((_, v)), None) => Some(v.clone()),
                _ => None,
            }
        })
    })
}

/// Başta tire olmadan bilinen bir sanatçı: "Young Thug There It Go" → ("Young Thug", "There It Go").
fn known_prefix(t: &str) -> Option<(String, String)> {
    let words: Vec<&str> = t.split_whitespace().collect();
    (1..words.len().min(5)).rev().find_map(|n| {
        let head = words[..n].join(" ");
        known(&head).map(|_| (head, words[n..].join(" ")))
    })
}

/// Sonda tire olmadan bilinen, en az iki sözcüklü sanatçı: "BE WITH YOU YOUNG THUG" →
/// ("BE WITH YOU", "YOUNG THUG"). Tek sözcüklü adlar ("Bright Future") ve sanatçıya seslenen
/// başlıklar ("keep it goin at Young Thug") bölünmez; "… by Young Thug" bölünür.
fn known_suffix(t: &str) -> Option<(String, String)> {
    const LINK: [&str; 16] = ["at", "to", "for", "on", "about", "like", "vs", "and", "with", "of", "the", "my", "a", "your", "is", "from"];
    // Parantez içine bakılmaz ("Basically Fr (ad-libs by Young Thug)"); sürüm eki başlıkta kalır.
    let base_len = t.find(['(', '[']).unwrap_or(t.len());
    let (base, version) = (&t[..base_len], t[base_len..].trim());
    let words: Vec<&str> = base.split_whitespace().collect();
    (2..words.len().min(5)).rev().find_map(|n| {
        let cut = words.len() - n;
        let tail = words[cut..].join(" ");
        known(&tail)?;
        let mut head = &words[..cut];
        if head.last().is_some_and(|w| w.eq_ignore_ascii_case("by")) {
            head = &head[..head.len() - 1];
        }
        let before = head.last()?.to_ascii_lowercase();
        let title = if version.is_empty() { head.join(" ") } else { format!("{} {version}", head.join(" ")) };
        (!LINK.contains(&before.as_str())).then_some((title, tail))
    })
}

/// Başlığın başındaki parça numarası: "13 - Now I Know" → "Now I Know".
fn strip_track_number(t: &str) -> &str {
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if (1..=3).contains(&digits) {
        let rest = t[digits..].trim_start();
        for sep in ["- ", ". ", ") "] {
            if let Some(r) = rest.strip_prefix(sep) {
                return r;
            }
        }
    }
    t
}

/// Bütünüyle tırnak içindeyse tırnakları at.
fn unquote(t: &str) -> String {
    let q = ['"', '“', '”', '\'', '‘', '’'];
    let s = t.trim();
    if s.chars().count() > 2 && s.starts_with(q) && s.ends_with(q) {
        s.trim_matches(q).trim().to_string()
    } else {
        s.to_string()
    }
}

/// Hayran başlıklarındaki "YOUNG THUG" / "young thug" yazımlarını düzelt (bilinmeyen adlar için).
fn fix_case(n: &str) -> String {
    let letters: Vec<char> = n.chars().filter(|c| c.is_alphabetic()).collect();
    let upper = letters.iter().all(|c| c.is_uppercase());
    let lower = letters.iter().all(|c| c.is_lowercase());
    if (upper && letters.len() > 4) || (lower && n.contains(' ')) {
        n.split(' ')
            .map(|w| {
                let mut c = w.chars();
                match c.next() {
                    Some(f) => f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase(),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        n.to_string()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn fan_account_uploads_get_the_accounts_artist() {
        use crate::model::{Source, Track};
        let mk = |title: &str, artist: Option<(&str, &str)>| {
            let mut t = Track::stub(Source::SoundCloud, title.into());
            t.title = title.into();
            match artist {
                Some((a, id)) => {
                    t.artist = a.into();
                    t.artist_id = id.into();
                    t.set_uploader("THUGGERSHARDDRIVE", "sc-user:7");
                }
                None => {
                    t.artist = "THUGGERSHARDDRIVE".into();
                    t.artist_id = "sc-user:7".into();
                }
            }
            t
        };
        let yt = Some(("Young Thug", "spotify:artist:yt"));
        let lib = vec![mk("A", yt), mk("B", yt), mk("C", yt), mk("D", Some(("THUG", ""))), mk("WONDER SPEAR", None)];
        let p = uploader_artists(&lib);
        assert_eq!(p.get("sc-user:7").map(|a| a.0.as_str()), Some("Young Thug"));
        let fixed = by_uploader(&lib[4], &p).unwrap();
        assert_eq!((fixed.artist.as_str(), fixed.artist_id.as_str()), ("Young Thug", "spotify:artist:yt"));
        assert_eq!(fixed.uploader().map(|u| u.0), Some("THUGGERSHARDDRIVE"));
        assert_eq!(by_uploader(&lib[3], &p).map(|t| t.artist), Some("Young Thug".into()), "bozuk okunmuş ad");
        assert!(by_uploader(&lib[0], &p).is_none());
        // Karışık hesap: baskın sanatçı yok.
        let mixed = vec![mk("A", yt), mk("B", yt), mk("C", Some(("Future", "spotify:artist:f"))), mk("D", Some(("Gunna", ""))), mk("E", None)];
        assert!(uploader_artists(&mixed).is_empty());
    }

    use super::*;

    fn setup() {
        learn([
            ("Young Thug", "spotify:artist:thug"),
            ("Future", "spotify:artist:future"),
            ("Migos", "spotify:artist:migos"),
            ("Lil Baby", "spotify:artist:baby"),
            ("Lil Durk", "spotify:artist:durk"),
            ("Rich Homie Quan", "spotify:artist:rhq"),
            ("Tyler, The Creator", "spotify:artist:tyler"),
            ("Gunna", "spotify:artist:gunna"),
            ("YoungBoy Never Broke Again", "spotify:artist:nba"),
            ("Lil Uzi Vert", "spotify:artist:uzi"),
        ]);
    }

    fn names(c: &Credit) -> Vec<&str> {
        c.artists.iter().map(|(n, _)| n.as_str()).collect()
    }

    const UP: (&str, &str) = ("THUGGERSHARDDRIVE", "sc-user:1");

    #[test]
    fn artist_dash_title_with_tags() {
        setup();
        let c = attribute("Young Thug - Stunna (prod. Isaac Flame) [Official Video]", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("Stunna", vec!["Young Thug"]));
        assert_eq!(c.artists[0].1, "spotify:artist:thug", "bilinen sanatçı Spotify'a bağlanır");
        assert!(c.detected);
        let c = attribute("Young Thug - Natural (Love Me Back) [Unreleased] 2021", UP, None);
        assert_eq!(c.title, "Natural (Love Me Back)");
        let c = attribute("young thug - maserati (leak)", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("maserati", vec!["Young Thug"]));
    }

    #[test]
    fn reversed_order_uses_known_artists() {
        setup();
        let c = attribute("Beast - Young Thug", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("Beast", vec!["Young Thug"]));
        let c = attribute("CANT KEEP IT UP - YOUNG THUG", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("CANT KEEP IT UP", vec!["Young Thug"]));
        let c = attribute("My Bitches Love Me -  Young Thug ft. Migos", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("My Bitches Love Me", vec!["Young Thug", "Migos"]));
        let c = attribute("One Of One - Lil Baby Unreleased", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("One Of One", vec!["Lil Baby"]));
    }

    #[test]
    fn features_and_collaborations() {
        setup();
        let c = attribute("Young Thug - Up In Here ft TI & Jeremih", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("Up In Here", vec!["Young Thug", "TI", "Jeremih"]));
        let c = attribute("Lil Durk & Lil Baby - For The Stars (Feat. Young Thug)[REMIX]", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("For The Stars (REMIX)", vec!["Lil Durk", "Lil Baby", "Young Thug"]));
        let c = attribute("Young Thug - Elbow (feat. Lil Duke, Losie, Cheat Code, Wicced, & Gunna)", UP, None);
        assert_eq!(names(&c), vec!["Young Thug", "Lil Duke", "Losie", "Cheat Code", "Wicced", "Gunna"]);
        let c = attribute("Future X Young Thug - All My Voodoo (Prod. Richie Souf) OG Version", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("All My Voodoo OG Version", vec!["Future", "Young Thug"]));
        let c = attribute("Young Thug Ft. Offset X Lucci - Muddy (Unreleased)", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("Muddy", vec!["Young Thug", "Offset", "Lucci"]));
        let c = attribute("Jim Jones - Finesse (feat. Rich Homie Quan, ASAP Ferg & Desiigner", UP, None);
        assert_eq!(names(&c), vec!["Jim Jones", "Rich Homie Quan", "ASAP Ferg", "Desiigner"], "kapanmamış parantez");
        let c = attribute("Tyler, The Creator - Earfquake", UP, None);
        assert_eq!(names(&c), vec!["Tyler, The Creator"], "virgüllü bilinen ad bölünmez");
    }

    #[test]
    fn noise_numbers_and_files() {
        setup();
        let c = attribute("RICH HOMIE QUAN - 13 - Now I Know [Prod By Yung Lan]", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("Now I Know", vec!["Rich Homie Quan"]));
        let c = attribute("Young Thug feat. Future - Snort You A Line (Version 1).mp3", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("Snort You A Line (Version 1)", vec!["Young Thug", "Future"]));
        let c = attribute("Rich Homie Quan - Freestyle ft. Young Thug (Rich Gang The Tour Part 1) (DigitalDripped.com)", UP, None);
        assert_eq!(names(&c), vec!["Rich Homie Quan", "Young Thug"]);
        let c = attribute("Metro Thuggin - \"The Blanguage\"", UP, None);
        assert_eq!(c.title, "The Blanguage");
        let c = attribute("Future & Young Thug - Never Sober (Unreleased) #FREETHUGGER YSL", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("Never Sober", vec!["Future", "Young Thug"]));
        let c = attribute("LIL_BABY_-_WHAT_SHE_LIKE.mp3", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("WHAT SHE LIKE", vec!["Lil Baby"]), "alt çizgili dosya adı");
        let c = attribute("THUG - BATMAN ROBIN (@bustedfaucet on IG)", UP, None);
        assert_eq!(c.title, "BATMAN ROBIN", "sosyal medya notu atılır");
        let c = attribute("Young Thug - Geek'd Up @YoungThugWorld Prod. Ferrari Smash", UP, None);
        assert_eq!(c.title, "Geek'd Up");
    }

    #[test]
    fn near_spellings_of_known_artists() {
        setup();
        let c = attribute("All Y'all- Nba Youngboy Never Broke Again", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("All Y'all", vec!["YoungBoy Never Broke Again"]));
        assert_eq!(c.artists[0].1, "spotify:artist:nba");
        let c = attribute("03-Rich Homie Quan-Pass Around Prod By The Yardeez", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("Pass Around", vec!["Rich Homie Quan"]), "boşluksuz tire");
        let c = attribute("No Stoppin-lil baby (unrealeased)", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("No Stoppin", vec!["Lil Baby"]));
        let c = attribute("LIL DURK-LET'S THROW A PARTY FT. YOUNG THUG", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("LET'S THROW A PARTY", vec!["Lil Durk", "Young Thug"]));
        let c = attribute("Jay-Z Tribute", ("Fan", "sc-user:2"), None);
        assert_eq!((c.title.as_str(), names(&c)), ("Jay-Z Tribute", vec!["Fan"]), "bilinmeyen taraflı tire bölünmez");
        // Kısa adlar birebir eşleşmeli.
        let c = attribute("Futurex - Song", UP, None);
        assert_eq!(names(&c), vec!["Futurex"]);
    }

    #[test]
    fn no_artist_in_title_falls_back_to_uploader() {
        setup();
        let c = attribute("Ride With The Cash", ("SLATT", "sc-user:9"), None);
        assert_eq!((c.title.as_str(), names(&c), c.detected), ("Ride With The Cash", vec!["SLATT"], false));
        assert_eq!(c.artists[0].1, "sc-user:9");
        let c = attribute("Young Thug There It Go Feat SVUCEGXD", ("SVUCEGXD", "sc-user:5"), None);
        assert_eq!((c.title.as_str(), names(&c)), ("There It Go", vec!["Young Thug", "SVUCEGXD"]));
        let c = attribute("Tyh - feat. Young Thug", ("Nipsey Hussle", "sc-user:3"), None);
        assert_eq!((c.title.as_str(), names(&c)), ("Tyh", vec!["Nipsey Hussle", "Young Thug"]));
        let c = attribute("Bagets", ("Faisal", "sc-user:4"), Some("Gunna"));
        assert_eq!(names(&c), vec!["Gunna"], "dağıtımcı bilgisi en güvenilir");
    }
    #[test]
    fn uploader_named_as_publisher_does_not_hide_title_artist() {
        setup();
        // SoundCloud dağıtımcı sanatçısını yükleyenin adıyla doldurmuş: başlık çözümlenmeli.
        let up = ("ThuggerVault ひ", "sc-user:11");
        let c = attribute("Young Thug - Closing Arguments", up, Some("ThuggerVault ひ"));
        assert_eq!((c.title.as_str(), names(&c), c.detected), ("Closing Arguments", vec!["Young Thug"], true));
        let c = attribute("LIL DURK-LET'S THROW A PARTY FT. YOUNG THUG", ("Young Chop", "sc-user:12"), Some("Young Chop"));
        assert_eq!((c.title.as_str(), names(&c)), ("LET'S THROW A PARTY", vec!["Lil Durk", "Young Thug"]));
        // Farklı dağıtımcı ama başlıkta bilinen sanatçı: başlık kazanır.
        let c = attribute("Young Thug - Money Shot", UP, Some("Super Slimey : Future, Young Thug"));
        assert_eq!((c.title.as_str(), names(&c)), ("Money Shot", vec!["Young Thug"]));
        let c = attribute("Lil Durk featuring Meek Mill - Young Niggas", ("Lil Durk", "sc-user:13"), Some("Lil Durk"));
        assert_eq!((c.title.as_str(), names(&c)), ("Young Niggas", vec!["Lil Durk", "Meek Mill"]));
        let c = attribute("ft Rich Homie Quan & Lloyd - Feel It", ("Jacquees", "sc-user:14"), Some("Jacquees"));
        assert_eq!((c.title.as_str(), names(&c)), ("Feel It", vec!["Jacquees", "Rich Homie Quan", "Lloyd"]));
    }

    #[test]
    fn separators_suffixes_and_bracketed_artists() {
        setup();
        let c = attribute("Young Thug~Cry Like This", ("J.G.S.", "sc-user:15"), None);
        assert_eq!((c.title.as_str(), names(&c)), ("Cry Like This", vec!["Young Thug"]));
        let c = attribute("BE WITH YOU YOUNG THUG PROD LONDON", ("1111111", "sc-user:16"), None);
        assert_eq!((c.title.as_str(), names(&c)), ("BE WITH YOU", vec!["Young Thug"]), "sonda sanatçı, tiresiz yapımcı");
        let c = attribute("Hold Me Down by Lil Durk", ("Fan", "sc-user:2"), None);
        assert_eq!((c.title.as_str(), names(&c)), ("Hold Me Down", vec!["Lil Durk"]));
        let c = attribute("keep it goin at Young Thug", ("Reece Lane", "sc-user:17"), None);
        assert_eq!((c.title.as_str(), names(&c)), ("keep it goin at Young Thug", vec!["Reece Lane"]), "sanatçıya seslenen başlık");
        let c = attribute("Bright Future", ("Band", "sc-user:20"), None);
        assert_eq!(names(&c), vec!["Band"], "tek sözcüklü ad sonda bölünmez");
        let c = attribute("Yessirski (Young Thug Only)", ("pierre", "sc-user:18"), None);
        assert_eq!((c.title.as_str(), names(&c)), ("Yessirski", vec!["Young Thug"]));
        let c = attribute("Basically Fr (ad-libs by Young Thug)", ("Lil Durk", "sc-user:21"), None);
        assert_eq!(names(&c), vec!["Lil Durk"], "parantez içi sonek sayılmaz");
        let c = attribute("2 DOOR (UNFOONK)", UP, None);
        assert_eq!(c.title, "2 DOOR (UNFOONK)", "yalnız ad içeren parantez sürüm adı olabilir");
        let c = attribute("NENE PEARLS on IG", UP, None);
        assert_eq!(c.title, "NENE PEARLS");
        let c = attribute("At The Gates - Lil Uzi", UP, None);
        assert_eq!((c.title.as_str(), names(&c)), ("At The Gates", vec!["Lil Uzi Vert"]), "kısaltılmış ad");
        let c = attribute("Toosie Slide - Sped Up", ("Fan", "sc-user:19"), None);
        assert_eq!((c.title.as_str(), names(&c), c.detected), ("Toosie Slide - Sped Up", vec!["Fan"], false), "sürüm ayracı");
    }

    #[test]
    fn reparse_fixes_rows_stuck_on_uploader() {
        use crate::model::{Source, Track};
        setup();
        let mut t = Track::stub(Source::SoundCloud, "1".into());
        fill(&mut t, "Young Thug - Birthday Boy".into(), &[("ThuggerVault ひ".into(), "sc-user:11".into()), ("Mariah the Scientist".into(), String::new())], None);
        let n = reparse(&t).unwrap();
        assert_eq!(n.title, "Birthday Boy");
        assert_eq!(n.artist_links().iter().map(|(a, _)| *a).collect::<Vec<_>>(), ["Young Thug", "Mariah the Scientist"], "konuk korunur");
        assert_eq!(n.uploader(), Some(("ThuggerVault ひ", "sc-user:11")));
        assert!(reparse(&n).is_none(), "çözülmüş kayıt yeniden ayrıştırılmaz");
        let mut own = Track::stub(Source::SoundCloud, "2".into());
        fill(&mut own, "Kendi Parçam".into(), &[("Sanatçı".into(), "sc-user:8".into())], None);
        assert!(reparse(&own).is_none());
    }
}
