//! Otomatik güncelleme: yeni sürümler herkese açık `sar0o/soundify-releases` deposunun
//! GitHub Release'lerinde yayınlanır (kodun durduğu depo gizli; uygulamaya token gömülmez).
//!
//! 1. Açılışta ve altı saatte bir son Release'in etiketi (`v0.2.0`) bu sürümle karşılaştırılır.
//! 2. Kullanıcı "Güncelle" deyince bu platformun dosyası indirilir ve Release'teki
//!    `SHA256SUMS.txt` ile doğrulanır (bozuk ya da değiştirilmiş dosya kurulmaz).
//! 3. Kurulum:
//!    - Windows: NSIS kurulum programı sessiz (`/S`) çalışır, bitince Soundify yeniden açılır.
//!    - macOS: zip açılır, küçük bir betik uygulama kapanınca eski `.app`'in yerine yenisini
//!      koyar ve açar.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::Value;

/// Sürümlerin yayınlandığı herkese açık depo.
pub const REPO: &str = "sar0o/soundify-releases";

/// Bulunan yeni sürüm.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    /// "0.2.0"
    pub version: String,
    /// Sürüm notları (Release açıklaması).
    pub notes: String,
    /// Bu platformun dosyası: (ad, indirme adresi).
    pub asset: (String, String),
    /// `SHA256SUMS.txt` adresi.
    pub sums: Option<String>,
}

/// "v0.10.2" → (0, 10, 2); sayı olmayan ekler ("-beta") yok sayılır.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim().trim_start_matches('v');
    let core = s.split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u64>());
    Some((it.next()?.ok()?, it.next().unwrap_or(Ok(0)).ok()?, it.next().unwrap_or(Ok(0)).ok()?))
}

/// `latest` bu sürümden yeni mi.
pub fn is_newer(latest: &str, current: &str) -> bool {
    matches!((parse_version(latest), parse_version(current)), (Some(a), Some(b)) if a > b)
}

/// Çalışan sürüm. Geliştirme: `SOUNDIFY_SURUM=0.1.0` eski bir sürüm gibi davranır (güncellemeyi
/// uçtan uca denemek için).
pub fn current_version() -> String {
    std::env::var("SOUNDIFY_SURUM").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_string())
}

/// Bu platformun dosyasının adı mı.
fn asset_matches(name: &str) -> bool {
    let n = name.to_lowercase();
    if cfg!(windows) {
        n.ends_with(".exe") && (n.contains("kurulum") || n.contains("setup"))
    } else if cfg!(target_os = "macos") {
        n.contains("macos") && n.ends_with(".zip")
    } else {
        false
    }
}

/// Son Release'i denetle: bu sürümden yeniyse ve bu platform için dosyası varsa döner.
pub async fn check(http: &reqwest::Client) -> Result<Option<Release>> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let r = http.get(&url).header("accept", "application/vnd.github+json").send().await?;
    if r.status().as_u16() == 404 {
        return Ok(None);
    }
    let v: Value = r.error_for_status()?.json().await?;
    let tag = v["tag_name"].as_str().unwrap_or_default();
    if !is_newer(tag, &current_version()) {
        return Ok(None);
    }
    let assets = v["assets"].as_array().cloned().unwrap_or_default();
    let find = |pred: &dyn Fn(&str) -> bool| {
        assets.iter().find_map(|a| {
            let name = a["name"].as_str()?;
            pred(name).then(|| (name.to_string(), a["browser_download_url"].as_str().unwrap_or_default().to_string()))
        })
    };
    let Some(asset) = find(&asset_matches) else { return Ok(None) };
    let sums = find(&|n: &str| n == "SHA256SUMS.txt").map(|(_, u)| u);
    Ok(Some(Release { version: tag.trim_start_matches('v').to_string(), notes: v["body"].as_str().unwrap_or_default().to_string(), asset, sums }))
}

/// İndir ve doğrula; indirilen dosyanın yolu. `progress`: 0..1.
pub async fn download(http: &reqwest::Client, rel: &Release, progress: impl Fn(f32)) -> Result<PathBuf> {
    let dir = dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("soundify").join("guncelleme");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(&rel.asset.0);
    let mut r = http.get(&rel.asset.1).timeout(std::time::Duration::from_secs(600)).send().await?.error_for_status()?;
    let total = r.content_length().unwrap_or(0).max(1);
    let mut data = Vec::with_capacity(total as usize);
    while let Some(chunk) = r.chunk().await? {
        data.extend_from_slice(&chunk);
        progress((data.len() as f32 / total as f32).min(1.0));
    }
    // Doğrulama: Release'teki özet listesinde bu dosyanın satırı olmalı ve tutmalı.
    let Some(sums) = &rel.sums else { bail!(t!("guncelleme.ozet_dosyasi_yok")) };
    let text = http.get(sums).send().await?.error_for_status()?.text().await?;
    let want = text
        .lines()
        .find_map(|l| {
            let (hash, name) = l.split_once(char::is_whitespace)?;
            (name.trim().trim_start_matches('*') == rel.asset.0).then(|| hash.trim().to_lowercase())
        })
        .context(t!("guncelleme.ozette_dosya_yok"))?;
    let got = sha256_hex(&data);
    if got != want {
        bail!(t!("guncelleme.dogrulanamadi"));
    }
    std::fs::write(&path, &data)?;
    Ok(path)
}

pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// İndirilen güncellemeyi kur ve uygulamayı yeniden açacak süreci başlat. Dönünce uygulama
/// kapanmalı (kurulum eski dosyaların yerine yazar).
pub fn install(file: &Path) -> Result<()> {
    let exe = std::env::current_exe()?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Sessiz kurulum (eski Soundify'ı kendisi kapatır), bitince yeniden aç.
        let installed = exe.clone();
        let script = format!("\"{}\" /S & start \"\" \"{}\"", file.display(), installed.display());
        const DETACHED: u32 = 0x0000_0008 | 0x0800_0000; // DETACHED_PROCESS | CREATE_NO_WINDOW
        std::process::Command::new("cmd").args(["/C", &script]).creation_flags(DETACHED).spawn()?;
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        // Çalışan .app: …/Soundify.app/Contents/MacOS/Soundify
        let app = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).context(t!("guncelleme.app_paketi_yok"))?.to_path_buf();
        let stage = file.with_extension("acik");
        let _ = std::fs::remove_dir_all(&stage);
        std::fs::create_dir_all(&stage)?;
        let ok = std::process::Command::new("ditto").args(["-x", "-k"]).arg(file).arg(&stage).status()?.success();
        if !ok {
            bail!(t!("guncelleme.paket_acilamadi"));
        }
        let new_app = std::fs::read_dir(&stage)?.filter_map(|e| e.ok()).map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "app")).context(t!("guncelleme.pakette_uygulama_yok"))?;
        let pid = std::process::id();
        // Ayrı bir ayar klasörüyle açıldıysa yeni sürüm de onunla açılsın.
        let env = std::env::var_os("SOUNDIFY_CONFIG_DIR").map(|d| format!("--env SOUNDIFY_CONFIG_DIR={} ", shell_quote(Path::new(&d)))).unwrap_or_default();
        let script = format!(
            "while kill -0 {pid} 2>/dev/null; do sleep 0.3; done; rm -rf {app}; mv {new} {app} && xattr -dr com.apple.quarantine {app} 2>/dev/null; open {env}{app}",
            app = shell_quote(&app),
            new = shell_quote(&new_app),
        );
        std::process::Command::new("/bin/sh").args(["-c", &script]).spawn()?;
        return Ok(());
    }
    #[allow(unreachable_code)]
    {
        let _ = (exe, file);
        bail!(t!("guncelleme.otomatik_kurulum_yok"))
    }
}

#[cfg(target_os = "macos")]
fn shell_quote(p: &Path) -> String {
    format!("'{}'", p.display().to_string().replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0-beta", "0.1.0"));
        assert_eq!(parse_version("v1.2"), Some((1, 2, 0)));
        assert_eq!(parse_version("x"), None);
    }

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
