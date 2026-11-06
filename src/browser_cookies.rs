//! SoundCloud'a tek tıkla bağlanmak: kullanıcının kendi tarayıcısında zaten açık olan SoundCloud
//! oturumunun `oauth_token` çerezini (yalnız soundcloud.com'un bu tek çerezini) bu bilgisayardan
//! okur. SoundCloud yeni uygulamalara giriş (OAuth) vermiyor; yt-dlp'nin "--cookies-from-browser"
//! yolunun aynısı. Kullanıcı düğmeye basınca çalışır; hiçbir şey ağa gönderilmez.
//!
//! - **Firefox** (macOS, Windows, Linux): `cookies.sqlite` şifresiz; doğrudan okunur.
//! - **Chromium ailesi** (macOS: Chrome, Brave, Edge, Arc, Vivaldi, Opera): çerez değeri
//!   tarayıcının Anahtar Zinciri'ndeki parolasıyla şifreli (AES-128-CBC). Parolayı macOS sorar;
//!   kullanıcı izin verirse çözülür. Çerez yoksa hiç sorulmaz.
//! - **Safari** (macOS): `Cookies.binarycookies`; okumak için Soundify'a Tam Disk Erişimi
//!   gerekir (yoksa sessizce geçilir).
//!
//! Windows'ta Chromium çerezleri uygulamaya bağlı şifreleme kullanıyor (okunamaz): Firefox ya da
//! elle yapıştırma kalır.
// Tarayıcı çerezi okuma yalnız masaüstünde kullanılır (telefonda giriş uygulama içinde).
#![cfg_attr(any(target_os = "ios", target_os = "android"), allow(dead_code))]

use std::path::{Path, PathBuf};

/// Bulunan token ve hangi tarayıcıdan geldiği.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub token: String,
    pub browser: &'static str,
}

/// Bütün tarayıcılara sırayla bak; ilk bulunanı döndür. Hiçbirinde yoksa hangi tarayıcılara
/// bakıldığını söyleyen hata.
pub fn soundcloud_token() -> Result<Found, String> {
    let mut looked = Vec::new();
    for (name, dir) in firefox_profile_dirs() {
        looked.push(name);
        if let Some(t) = firefox(&dir) {
            return Ok(Found { token: t, browser: name });
        }
    }
    #[cfg(target_os = "macos")]
    {
        for (name, base, service) in CHROMIUM {
            let Some(home) = dirs::home_dir() else { break };
            let root = home.join("Library/Application Support").join(base);
            if !root.exists() {
                continue;
            }
            looked.push(name);
            for db in chromium_cookie_dbs(&root) {
                match chromium(&db, service) {
                    Ok(Some(t)) => return Ok(Found { token: t, browser: name }),
                    Ok(None) => {}
                    Err(e) => log::info!("{name}: {e}"),
                }
            }
        }
        if let Some(home) = dirs::home_dir() {
            let p = home.join("Library/Containers/com.apple.Safari/Data/Library/Cookies/Cookies.binarycookies");
            looked.push("Safari");
            if let Ok(bytes) = std::fs::read(&p)
                && let Some(t) = safari(&bytes)
            {
                return Ok(Found { token: t, browser: "Safari" });
            }
        }
    }
    looked.dedup();
    Err(if looked.is_empty() { t!("kurulum.tarayici_yok").to_string() } else { t!("kurulum.tarayicida_yok", liste = looked.join(", ")).to_string() })
}

fn looks_like_token(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 4 && parts[..3].iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) && parts[3].len() >= 6
}

/// Kilitli veritabanını okumak için geçici kopya (WAL dosyasıyla).
fn copy_db(src: &Path) -> Option<tempfile_like::TempDb> {
    tempfile_like::TempDb::copy(src)
}

mod tempfile_like {
    use std::path::{Path, PathBuf};

    /// Silinince kendini temizleyen geçici veritabanı kopyası.
    pub struct TempDb(pub PathBuf);

    impl TempDb {
        pub fn copy(src: &Path) -> Option<Self> {
            let dir = std::env::temp_dir().join(format!("soundify-cerez-{}-{}", std::process::id(), rand_suffix()));
            std::fs::create_dir_all(&dir).ok()?;
            let dst = dir.join("db.sqlite");
            std::fs::copy(src, &dst).ok()?;
            for ext in ["-wal", "-shm"] {
                let s = PathBuf::from(format!("{}{ext}", src.display()));
                if s.exists() {
                    let _ = std::fs::copy(&s, PathBuf::from(format!("{}{ext}", dst.display())));
                }
            }
            Some(Self(dst))
        }
    }

    impl Drop for TempDb {
        fn drop(&mut self) {
            if let Some(dir) = self.0.parent() {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }

    fn rand_suffix() -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64)
    }
}

// ------------------------------------------------------------------ Firefox

fn firefox_profile_dirs() -> Vec<(&'static str, PathBuf)> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if cfg!(target_os = "macos") {
        if let Some(h) = dirs::home_dir() {
            roots.push(h.join("Library/Application Support/Firefox/Profiles"));
        }
    } else if cfg!(windows) {
        if let Some(d) = dirs::config_dir() {
            roots.push(d.join("Mozilla/Firefox/Profiles"));
        }
    } else if let Some(h) = dirs::home_dir() {
        roots.push(h.join(".mozilla/firefox"));
        roots.push(h.join("snap/firefox/common/.mozilla/firefox"));
    }
    let mut out = Vec::new();
    for root in roots {
        if let Ok(rd) = std::fs::read_dir(&root) {
            for e in rd.flatten() {
                if e.path().join("cookies.sqlite").exists() {
                    out.push(("Firefox", e.path()));
                }
            }
        }
    }
    out
}

/// Çerez SoundCloud'un kendisinin mi: `evilsoundcloud.com` gibi benzer adlar sayılmaz.
fn is_soundcloud_host(domain: &str) -> bool {
    let d = domain.trim_start_matches('.');
    d == "soundcloud.com" || d.ends_with(".soundcloud.com")
}

fn firefox(profile: &Path) -> Option<String> {
    let tmp = copy_db(&profile.join("cookies.sqlite"))?;
    let db = rusqlite::Connection::open_with_flags(&tmp.0, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let v: String = db
        .query_row("SELECT value FROM moz_cookies WHERE host IN ('soundcloud.com', '.soundcloud.com') AND name = 'oauth_token' ORDER BY lastAccessed DESC LIMIT 1", [], |r| r.get(0))
        .ok()?;
    looks_like_token(&v).then_some(v)
}

// ------------------------------------------------------------------ Chromium (macOS)

#[cfg(target_os = "macos")]
const CHROMIUM: &[(&str, &str, &str)] = &[
    ("Chrome", "Google/Chrome", "Chrome Safe Storage"),
    ("Brave", "BraveSoftware/Brave-Browser", "Brave Safe Storage"),
    ("Edge", "Microsoft Edge", "Microsoft Edge Safe Storage"),
    ("Arc", "Arc/User Data", "Arc Safe Storage"),
    ("Vivaldi", "Vivaldi", "Vivaldi Safe Storage"),
    ("Opera", "com.operasoftware.Opera", "Opera Safe Storage"),
];

#[cfg(target_os = "macos")]
fn chromium_cookie_dbs(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut dirs_ = vec![root.to_path_buf()];
    if let Ok(rd) = std::fs::read_dir(root) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n == "Default" || n.starts_with("Profile ") {
                dirs_.push(e.path());
            }
        }
    }
    for d in dirs_ {
        for p in [d.join("Cookies"), d.join("Network/Cookies")] {
            if p.exists() {
                out.push(p);
            }
        }
    }
    out
}

/// Chromium çerez veritabanından SoundCloud token'ı. Şifreliyse Anahtar Zinciri parolası istenir
/// (macOS kullanıcıya sorar); çerez satırı yoksa sorulmaz.
#[cfg(target_os = "macos")]
fn chromium(db_path: &Path, service: &str) -> Result<Option<String>, String> {
    let Some(tmp) = copy_db(db_path) else { return Ok(None) };
    let db = rusqlite::Connection::open_with_flags(&tmp.0, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
    let row: Option<(Vec<u8>, String)> = db
        .query_row("SELECT encrypted_value, value FROM cookies WHERE host_key IN ('soundcloud.com', '.soundcloud.com') AND name = 'oauth_token' ORDER BY last_access_utc DESC LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .ok();
    let Some((enc, plain)) = row else { return Ok(None) };
    if looks_like_token(&plain) {
        return Ok(Some(plain));
    }
    let version: i64 = db.query_row("SELECT value FROM meta WHERE key = 'version'", [], |r| r.get::<_, String>(0)).ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let out = std::process::Command::new("security").args(["find-generic-password", "-w", "-s", service]).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("Anahtar Zinciri parolası verilmedi".into());
    }
    let password = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let v = decrypt_chromium(&enc, password.as_bytes(), version >= 24).ok_or("çözülemedi")?;
    Ok(looks_like_token(&v).then_some(v))
}

/// "v10" önekli Chromium çerezi: anahtar = PBKDF2-HMAC-SHA1(parola, "saltysalt", 1003, 16),
/// AES-128-CBC, IV 16 boşluk, PKCS#7. Veritabanı sürümü 24+ ise düz metnin başında alan adının
/// 32 baytlık SHA-256'sı var.
fn decrypt_chromium(enc: &[u8], password: &[u8], domain_hash: bool) -> Option<String> {
    use aes::cipher::{BlockDecrypt, KeyInit, generic_array::GenericArray};
    let data = enc.strip_prefix(b"v10")?;
    if data.is_empty() || data.len() % 16 != 0 {
        return None;
    }
    let mut key = [0u8; 16];
    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password, b"saltysalt", 1003, &mut key);
    let cipher = aes::Aes128::new(GenericArray::from_slice(&key));
    let mut prev = [b' '; 16];
    let mut out = Vec::with_capacity(data.len());
    for chunk in data.chunks(16) {
        let mut block = GenericArray::clone_from_slice(chunk);
        cipher.decrypt_block(&mut block);
        out.extend(block.iter().zip(prev.iter()).map(|(a, b)| a ^ b));
        prev.copy_from_slice(chunk);
    }
    let pad = *out.last()? as usize;
    if pad == 0 || pad > 16 || out.len() < pad {
        return None;
    }
    out.truncate(out.len() - pad);
    let body = if domain_hash && out.len() > 32 { &out[32..] } else { &out[..] };
    String::from_utf8(body.to_vec()).ok()
}

// ------------------------------------------------------------------ Safari

/// `Cookies.binarycookies` biçimi: "cook", sayfa sayısı (BE), sayfa boyları (BE), sayfalar;
/// her sayfada çerez kayıtları (LE): kayıt içinde ad/değer/alan adı dizgelerinin konumları.
fn safari(b: &[u8]) -> Option<String> {
    if b.get(..4)? != b"cook" {
        return None;
    }
    let be = |o: usize| -> Option<usize> { Some(u32::from_be_bytes(b.get(o..o + 4)?.try_into().ok()?) as usize) };
    let pages = be(4)?;
    let mut sizes = Vec::new();
    for i in 0..pages {
        sizes.push(be(8 + i * 4)?);
    }
    let mut off = 8 + pages * 4;
    let mut best: Option<String> = None;
    for size in sizes {
        let page = b.get(off..off + size)?;
        off += size;
        let le = |o: usize| -> Option<usize> { Some(u32::from_le_bytes(page.get(o..o + 4)?.try_into().ok()?) as usize) };
        let n = le(4)?;
        for i in 0..n {
            let start = le(8 + i * 4)?;
            let rec = page.get(start..)?;
            let rle = |o: usize| -> Option<usize> { Some(u32::from_le_bytes(rec.get(o..o + 4)?.try_into().ok()?) as usize) };
            let cstr = |o: usize| -> Option<String> {
                let s = rec.get(o..)?;
                let end = s.iter().position(|c| *c == 0)?;
                String::from_utf8(s[..end].to_vec()).ok()
            };
            let (domain, name, value) = (cstr(rle(16)?)?, cstr(rle(20)?)?, cstr(rle(28)?)?);
            if is_soundcloud_host(&domain) && name == "oauth_token" && looks_like_token(&value) {
                best = Some(value);
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    #[test]
    fn soundcloud_cookie_host_is_exact() {
        for ok in ["soundcloud.com", ".soundcloud.com", "api-v2.soundcloud.com"] {
            assert!(is_soundcloud_host(ok), "{ok}");
        }
        for bad in ["evilsoundcloud.com", ".evilsoundcloud.com", "soundcloud.com.evil.net", ""] {
            assert!(!is_soundcloud_host(bad), "{bad}");
        }
    }

    use super::*;

    #[test]
    fn recognises_tokens() {
        assert!(looks_like_token("2-123456-1234567-AbCdEfGh12"));
        assert!(!looks_like_token("abc"));
    }

    #[test]
    fn decrypts_chromium_v10_round_trip() {
        use aes::cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray};
        let password = b"peanuts";
        let mut key = [0u8; 16];
        pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password, b"saltysalt", 1003, &mut key);
        let cipher = aes::Aes128::new(GenericArray::from_slice(&key));
        let plain = b"2-123456-1234567-AbCdEfGh12";
        let mut data = plain.to_vec();
        let pad = 16 - data.len() % 16;
        data.extend(std::iter::repeat_n(pad as u8, pad));
        let mut prev = [b' '; 16];
        let mut enc = b"v10".to_vec();
        for chunk in data.chunks(16) {
            let mut block = GenericArray::clone_from_slice(chunk);
            for (b, p) in block.iter_mut().zip(prev.iter()) {
                *b ^= p;
            }
            cipher.encrypt_block(&mut block);
            prev.copy_from_slice(&block);
            enc.extend_from_slice(&block);
        }
        assert_eq!(decrypt_chromium(&enc, password, false).as_deref(), Some("2-123456-1234567-AbCdEfGh12"));
    }

    #[test]
    fn reads_safari_binarycookies() {
        // Tek sayfa, tek çerez: alan .soundcloud.com, ad oauth_token.
        let strings = [".soundcloud.com\0", "oauth_token\0", "/\0", "2-123456-1234567-AbCdEfGh12\0"];
        let header = 56usize;
        let mut rec = vec![0u8; header];
        let mut offs = Vec::new();
        let mut pos = header;
        for s in strings {
            offs.push(pos);
            rec.extend_from_slice(s.as_bytes());
            pos += s.len();
        }
        let len = rec.len() as u32;
        rec[0..4].copy_from_slice(&len.to_le_bytes());
        for (k, at) in [(16usize, 0usize), (20, 1), (24, 2), (28, 3)] {
            rec[k..k + 4].copy_from_slice(&(offs[at] as u32).to_le_bytes());
        }
        let mut page = vec![0, 0, 1, 0];
        page.extend_from_slice(&1u32.to_le_bytes());
        page.extend_from_slice(&16u32.to_le_bytes());
        page.extend_from_slice(&[0, 0, 0, 0]);
        page.extend_from_slice(&rec);
        let mut file = b"cook".to_vec();
        file.extend_from_slice(&1u32.to_be_bytes());
        file.extend_from_slice(&(page.len() as u32).to_be_bytes());
        file.extend_from_slice(&page);
        assert_eq!(safari(&file).as_deref(), Some("2-123456-1234567-AbCdEfGh12"));
    }
}
