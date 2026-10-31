//! Diller ve çeviriler.
//!
//! Her dil `locales/<kod>/` klasöründe, bir ya da birden çok TOML dosyasında durur
//! (`[bolum]` başlıkları anahtarlara önek olur: `[ayarlar] baslik = "…"` → `ayarlar.baslik`).
//! `build.rs` klasörleri derleme anında birleştirip gömer. **Yeni dil eklemek için yalnız yeni bir
//! klasör açılır** (`locales/de/`, içinde `[dil] ad = "Deutsch"` ve çeviriler); kod değişmez.
//! Eksik anahtar Türkçesine, o da yoksa anahtarın kendisine düşer. Testler bütün dillerin
//! Türkçeyle aynı anahtarlara sahip olduğunu denetler.
//!
//! Kullanım: `t!("ayarlar.baslik")` → `&'static str`; değişkenli: `t!("liste.parca", n = 4)`
//! (metinde `{n}`).

use std::{
    cell::Cell,
    collections::HashMap,
    sync::{
        LazyLock,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
};

include!(concat!(env!("OUT_DIR"), "/diller.rs"));

/// Çevrilmiş metin (değişkenler `{ad}` biçiminde yerine konur).
#[macro_export]
macro_rules! t {
    ($k:literal) => {
        $crate::i18n::tr($k)
    };
    ($k:literal, $($n:ident = $v:expr),+ $(,)?) => {{
        let mut s = $crate::i18n::tr($k).to_string();
        $( s = s.replace(concat!("{", stringify!($n), "}"), &$v.to_string()); )+
        s
    }};
}

static TABLES: LazyLock<Vec<HashMap<&'static str, &'static str>>> = LazyLock::new(|| SOURCES.iter().map(|(_, text)| parse(text)).collect());

/// Seçili dil (SOURCES sırası); başta Türkçe.
static CURRENT: AtomicUsize = AtomicUsize::new(usize::MAX);

thread_local! {
    /// Yalnız bu thread için dil (testler: biri İngilizce çizerken öbürleri etkilenmesin).
    static OVERRIDE: Cell<Option<usize>> = const { Cell::new(None) };
}

fn index_of(code: &str) -> Option<usize> {
    SOURCES.iter().position(|(c, _)| *c == code)
}

fn turkish() -> usize {
    index_of("tr").unwrap_or(0)
}

fn current() -> usize {
    OVERRIDE.with(|o| o.get()).unwrap_or_else(|| match CURRENT.load(Relaxed) {
        usize::MAX => turkish(),
        i => i,
    })
}

/// Dili seç (bilinmeyen kod Türkçe olur).
pub fn set_lang(code: &str) {
    CURRENT.store(index_of(code).unwrap_or_else(turkish), Relaxed);
}

/// Yalnız bu thread'in dilini seç (None: genel seçim).
pub fn set_thread_lang(code: Option<&str>) {
    OVERRIDE.with(|o| o.set(code.and_then(index_of)));
}

/// Seçili dilin kodu ("tr", "en").
pub fn lang() -> &'static str {
    SOURCES[current()].0
}

/// Dil listesi: (kod, kendi dilindeki adı).
pub fn langs() -> Vec<(&'static str, &'static str)> {
    SOURCES.iter().enumerate().map(|(i, (c, _))| (*c, TABLES[i].get("dil.ad").copied().unwrap_or(c))).collect()
}

/// Sistemin dili (destekleniyorsa), yoksa Türkçe.
pub fn system_lang() -> &'static str {
    let code = sys_locale::get_locale().unwrap_or_default().to_lowercase();
    let short = code.split(['-', '_']).next().unwrap_or("");
    SOURCES.iter().map(|(c, _)| *c).find(|c| *c == short).unwrap_or("tr")
}

pub fn tr(key: &'static str) -> &'static str {
    let i = current();
    TABLES[i].get(key).or_else(|| TABLES[turkish()].get(key)).copied().unwrap_or(key)
}

/// Dile göre büyük harf: Türkçede "i" → "İ", "ı" → "I"; marka adları ("Spotify") hep İngilizce.
pub fn upper(s: &str) -> String {
    if lang() != "tr" {
        return s.to_uppercase();
    }
    let up: String = s
        .chars()
        .flat_map(|c| match c {
            'i' => vec!['İ'],
            'ı' => vec!['I'],
            c => c.to_uppercase().collect(),
        })
        .collect();
    up.replace("SPOTİFY", "SPOTIFY").replace("SOUNDİFY", "SOUNDIFY")
}

/// İçerik (şarkı, sanatçı, liste adı) büyük harfe: dilin kuralı yerine metnin kendisine bakılır.
/// Türkçeye özgü harf (ı ğ ş İ) geçiyorsa Türkçe kural ("Gülşen" → "GÜLŞEN", "kır" → "KIR"),
/// yoksa evrensel ("Right Now" Türkçe arayüzde de "RIGHT NOW", "RİGHT" değil).
pub fn upper_content(s: &str) -> String {
    if s.chars().any(|c| matches!(c, 'ı' | 'ğ' | 'ş' | 'İ' | 'Ğ' | 'Ş')) {
        s.chars()
            .flat_map(|c| match c {
                'i' => vec!['İ'],
                'ı' => vec!['I'],
                c => c.to_uppercase().collect(),
            })
            .collect()
    } else {
        s.to_uppercase()
    }
}

/// TOML alt kümesi: `[bölüm]`, `anahtar = "değer"` (\" \\ \n \t kaçışlarıyla), `#` yorumlar.
fn parse(text: &'static str) -> HashMap<&'static str, &'static str> {
    let mut out = HashMap::new();
    let mut section = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(s) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = s.trim().to_string();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        let Some(v) = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')) else { continue };
        let key: &'static str = if section.is_empty() { leak(k) } else { leak(&format!("{section}.{k}")) };
        let value: &'static str = if v.contains('\\') { leak(&unescape(v)) } else { leak(v) };
        out.insert(key, value);
    }
    out
}

fn leak(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(o) => out.push(o),
            None => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_every_key() {
        let tr: std::collections::BTreeSet<&str> = TABLES[turkish()].keys().copied().collect();
        for (i, (code, _)) in SOURCES.iter().enumerate() {
            let have: std::collections::BTreeSet<&str> = TABLES[i].keys().copied().collect();
            let missing: Vec<_> = tr.difference(&have).collect();
            let extra: Vec<_> = have.difference(&tr).collect();
            assert!(missing.is_empty() && extra.is_empty(), "{code}: eksik {missing:?}, fazla {extra:?}");
        }
    }

    #[test]
    fn placeholders_match_across_languages() {
        let holes = |s: &str| {
            let mut v: Vec<String> = s.split('{').skip(1).filter_map(|p| p.split_once('}').map(|(n, _)| n.to_string())).collect();
            v.sort();
            v
        };
        for (i, (code, _)) in SOURCES.iter().enumerate() {
            for (k, v) in &TABLES[i] {
                let base = TABLES[turkish()].get(k).copied().unwrap_or("");
                assert_eq!(holes(v), holes(base), "{code}: {k} değişkenleri Türkçeyle aynı olmalı");
            }
        }
    }

    #[test]
    fn falls_back_and_formats() {
        set_thread_lang(Some("en"));
        assert_eq!(tr("yok.boyle.bir.anahtar"), "yok.boyle.bir.anahtar");
        set_thread_lang(None);
        assert_eq!(unescape(r#"a\"b\nc"#), "a\"b\nc");
    }

    #[test]
    fn turkish_upper_keeps_brand_names() {
        set_thread_lang(Some("tr"));
        assert_eq!(upper("Spotify playlist'i"), "SPOTIFY PLAYLİST'İ");
        set_thread_lang(Some("en"));
        assert_eq!(upper("Spotify playlist"), "SPOTIFY PLAYLIST");
        set_thread_lang(None);
    }
}
