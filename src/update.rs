//! Otomatik güncelleme: yeni sürümler herkese açık `sar0o/soundify-releases` deposunun
//! GitHub Release'lerinde yayınlanır (kodun durduğu depo gizli; uygulamaya token gömülmez).
//!
//! 1. Açılışta ve altı saatte bir son Release'in etiketi (`v0.2.0`) bu sürümle karşılaştırılır.
//! 2. Kullanıcı "Güncelle" deyince bu platformun dosyası indirilir ve Release'teki
//!    `SHA256SUMS.txt` ile doğrulanır. Özet listesinin kendisi de `SHA256SUMS.txt.sig` ile
//!    imzalıdır (Ed25519, `UPDATE_KEY`): GitHub hesabı ele geçirilse bile bizim gizli
//!    anahtarımızla imzalanmamış dosya kurulmaz (`src/bin/imzala.rs`).
//! 3. Kurulum:
//!    - Windows: NSIS kurulum programı doğrudan (kabuk yok) sessiz başlatılır. Bu sürecin
//!      kapanmasını bekler, çalışan exe'yi kenara alıp yenisini yazar ve kurulu Soundify'ı
//!      kendisi açar (`installer/soundify.nsi`). Sonucu `kurulum.log`'a yazar; kurulum olmadıysa
//!      sonraki açılışta uygulama bunu söyler (`take_outcome`).
//!    - macOS: zip açılır, küçük bir betik uygulama kapanınca eski `.app`'in yerine yenisini
//!      koyar ve açar.
//!    - Linux: AppImage'ın yerine yenisi taşınıp açılır; .deb kurulumu sistemin paket
//!      kurucusunda açılır (yönetici iznini kullanıcı verir).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::Value;

/// Sürümlerin yayınlandığı herkese açık depo.
pub const REPO: &str = "sar0o/soundify-releases";

/// Sürüm imzasının açık anahtarı (Ed25519). Gizli eşi yalnız yayın yapan Mac'te
/// (`~/.config/soundify-release/imza.key`).
const UPDATE_KEY: [u8; 32] = hex32("149cb3e23a99e865a54ec43c803da03d2935ab39272abfba4003dc0bc37a2ca2");

/// İndirilecek güncellemenin üst sınırı (sunucunun bildirdiği boya güvenilmez).
const MAX_UPDATE_BYTES: usize = 400 * 1024 * 1024;

const fn hex32(s: &str) -> [u8; 32] {
    const fn nib(c: u8) -> u8 {
        match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            _ => panic!("onaltılık değil"),
        }
    }
    let b = s.as_bytes();
    assert!(b.len() == 64);
    let mut out = [0u8; 32];
    let mut i = 0;
    while i < 32 {
        out[i] = nib(b[2 * i]) << 4 | nib(b[2 * i + 1]);
        i += 1;
    }
    out
}

/// Özet listesi bizim anahtarımızla mı imzalanmış (`sig`: 64 baytın onaltılığı).
pub fn signature_ok(sums: &[u8], sig: &str, key: &[u8; 32]) -> bool {
    let sig = sig.trim();
    if sig.len() != 128 {
        return false;
    }
    let Some(bytes) = (0..64).map(|i| u8::from_str_radix(&sig[2 * i..2 * i + 2], 16).ok()).collect::<Option<Vec<u8>>>() else { return false };
    let Ok(sig) = ed25519_dalek::Signature::from_slice(&bytes) else { return false };
    let Ok(key) = ed25519_dalek::VerifyingKey::from_bytes(key) else { return false };
    key.verify_strict(sums, &sig).is_ok()
}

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
    /// `SHA256SUMS.txt.sig` adresi.
    pub sig: Option<String>,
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

/// Bu platformun ve bu sürümün (sade ya da sesten sözlü) dosyasının adı mı.
///
/// Sade: `Soundify-Kurulum-<sürüm>.exe`, `Soundify-macos.zip`. Sesten sözlü:
/// `Soundify-SestenSoz-Windows-<sürüm>.exe`, `Soundify-SestenSoz-Mac.zip`; adlarında "kurulum" ve
/// "macos" bilerek yok: 0.3.2 ve öncesi (yalnız bunlara bakan) sade sürüme güncellenir.
fn asset_matches(name: &str) -> bool {
    let n = name.to_lowercase();
    let sesten = n.contains("sestensoz");
    if sesten != cfg!(feature = "sesten") {
        return false;
    }
    if cfg!(windows) {
        n.ends_with(".exe") && (n.contains("kurulum") || n.contains("setup") || (sesten && n.contains("windows")))
    } else if cfg!(target_os = "macos") {
        n.ends_with(".zip") && (n.contains("macos") || (sesten && n.contains("mac")))
    } else if cfg!(target_os = "linux") {
        // AppImage kendi dosyasının yerine yenisini yazar; .deb kurulumu paket yöneticisine bırakılır.
        let ext = if appimage_path().is_some() { ".appimage" } else { ".deb" };
        n.ends_with(ext) && n.contains("linux")
    } else {
        false
    }
}

/// AppImage olarak çalışıyorsa AppImage dosyasının kalıcı yolu (çalışan program geçici bir
/// bağlama noktasında durur; AppImage çalıştırıcısı asıl dosyayı `APPIMAGE` ile bildirir).
pub fn appimage_path() -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let p = PathBuf::from(std::env::var_os("APPIMAGE")?);
    p.is_absolute().then_some(p)
}

/// İndirilen dosyanın yerel adı: sunucudan gelen ad kullanılmaz (mutlak yol ya da "../"
/// olamasın), yalnız bilinen uzantı korunur.
fn local_name(asset: &str) -> &'static str {
    let n = asset.to_lowercase();
    if n.ends_with(".exe") {
        "guncelleme.exe"
    } else if n.ends_with(".appimage") {
        "guncelleme.AppImage"
    } else if n.ends_with(".deb") {
        "guncelleme.deb"
    } else {
        "guncelleme.zip"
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
    let sig = find(&|n: &str| n == "SHA256SUMS.txt.sig").map(|(_, u)| u);
    Ok(Some(Release { version: tag.trim_start_matches('v').to_string(), notes: v["body"].as_str().unwrap_or_default().to_string(), asset, sums, sig }))
}

/// İndir ve doğrula; indirilen dosyanın yolu. `progress`: 0..1.
pub async fn download(http: &reqwest::Client, rel: &Release, progress: impl Fn(f32)) -> Result<PathBuf> {
    let dir = update_dir();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(local_name(&rel.asset.0));
    // Önce imzalı özet listesi: imza tutmazsa büyük dosya hiç indirilmez.
    let (Some(sums), Some(sig)) = (&rel.sums, &rel.sig) else { bail!(t!("guncelleme.ozet_dosyasi_yok")) };
    let text = http.get(sums).send().await?.error_for_status()?.text().await?;
    let sig = http.get(sig).send().await?.error_for_status()?.text().await?;
    if !signature_ok(text.as_bytes(), &sig, &UPDATE_KEY) {
        bail!(t!("guncelleme.dogrulanamadi"));
    }
    let mut r = http.get(&rel.asset.1).timeout(std::time::Duration::from_secs(600)).send().await?.error_for_status()?;
    let total = r.content_length().unwrap_or(0).max(1);
    if total as usize > MAX_UPDATE_BYTES {
        bail!(t!("guncelleme.dogrulanamadi"));
    }
    let mut data = Vec::new();
    while let Some(chunk) = r.chunk().await? {
        data.extend_from_slice(&chunk);
        if data.len() > MAX_UPDATE_BYTES {
            bail!(t!("guncelleme.dogrulanamadi"));
        }
        progress((data.len() as f32 / total as f32).min(1.0));
    }
    // Doğrulama: imzalı özet listesinde bu dosyanın satırı olmalı ve tutmalı.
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

/// Son sürümün imzalı özet listesindeki bir dosyayı indir ve doğrula (eklentiler için). Sürümde
/// yoksa `Ok(None)`.
pub async fn fetch_signed(http: &reqwest::Client, name: &str, max_bytes: usize) -> Result<Option<Vec<u8>>> {
    let base = format!("https://github.com/{REPO}/releases/latest/download");
    let text = http.get(format!("{base}/SHA256SUMS.txt")).send().await?.error_for_status()?.text().await?;
    let sig = http.get(format!("{base}/SHA256SUMS.txt.sig")).send().await?.error_for_status()?.text().await?;
    if !signature_ok(text.as_bytes(), &sig, &UPDATE_KEY) {
        bail!(t!("guncelleme.dogrulanamadi"));
    }
    let Some(want) = text.lines().find_map(|l| {
        let (hash, n) = l.split_once(char::is_whitespace)?;
        (n.trim().trim_start_matches('*') == name).then(|| hash.trim().to_lowercase())
    }) else {
        return Ok(None);
    };
    let mut r = http.get(format!("{base}/{name}")).timeout(std::time::Duration::from_secs(600)).send().await?.error_for_status()?;
    let mut data = Vec::new();
    while let Some(chunk) = r.chunk().await? {
        data.extend_from_slice(&chunk);
        if data.len() > max_bytes {
            bail!(t!("guncelleme.dogrulanamadi"));
        }
    }
    if sha256_hex(&data) != want {
        bail!(t!("guncelleme.dogrulanamadi"));
    }
    Ok(Some(data))
}

/// İndirilen kurulum dosyası, bekleyen sürüm işareti ve kurulum günlüğünün klasörü.
fn update_dir() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("soundify").join("guncelleme")
}

/// Bir önceki çalışmada başlatılan kurulumun sonucu.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// İstenen sürüm (ya da daha yenisi) çalışıyor.
    Installed(String),
    /// Kurulum olmadı: istenen sürüm ve kurulum günlüğünün son satırları.
    Failed { version: String, log: String },
}

/// Bekleyen bir kurulum varsa sonucu (bir kez döner; işaret silinir). Açılışta çağrılır.
pub fn take_outcome() -> Option<Outcome> {
    let dir = update_dir();
    let want = std::fs::read_to_string(dir.join("bekleyen")).ok()?;
    let _ = std::fs::remove_file(dir.join("bekleyen"));
    let log = std::fs::read_to_string(dir.join("kurulum.log")).unwrap_or_default();
    let out = outcome(want.trim(), &current_version(), &log);
    if matches!(out, Outcome::Installed(_)) {
        // Kurulum dosyası artık gereksiz (onlarca MB).
        for f in ["guncelleme.exe", "guncelleme.zip", "guncelleme.AppImage", "guncelleme.deb"] {
            let _ = std::fs::remove_file(dir.join(f));
        }
    }
    Some(out)
}

fn outcome(want: &str, current: &str, log: &str) -> Outcome {
    if is_newer(want, current) {
        let tail: Vec<&str> = log.lines().filter(|l| !l.trim().is_empty()).collect();
        let log = tail[tail.len().saturating_sub(3)..].join(" · ");
        Outcome::Failed { version: want.to_string(), log }
    } else {
        Outcome::Installed(current.to_string())
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// İndirilen güncellemeyi kur ve uygulamayı yeniden açacak süreci başlat. Dönünce uygulama
/// kapanmalı (kurulum eski dosyaların yerine yazar).
pub fn install(file: &Path, version: &str) -> Result<()> {
    let exe = std::env::current_exe()?;
    #[cfg(windows)]
    {
        // Kurulum programı doğrudan başlatılır (cmd üzerinden değil: 0.2.3'te Rust'ın `\"`
        // kaçışını cmd anlamadığı için komut hiç çalışmıyor, uygulama kapanıp öyle kalıyordu).
        // Kurulum bu sürecin kapanmasını bekler (`/BEKLE`), exe'yi yazar ve Soundify'ı kendisi
        // açar (`/AC`): eski süreç hâlâ açıkken yeni sürüm açılıp tek örnek kilidine takılmaz.
        let _ = exe;
        let dir = file.parent().map(Path::to_path_buf).unwrap_or_else(update_dir);
        let _ = std::fs::remove_file(dir.join("kurulum.log"));
        std::process::Command::new(file)
            .arg("/S")
            .arg(format!("/BEKLE={}", std::process::id()))
            .arg("/AC")
            .current_dir(&dir)
            .spawn()
            .with_context(|| t!("guncelleme.baslatilamadi"))?;
        std::fs::write(dir.join("bekleyen"), version)?;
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
        // Paketin imzası bütün mü (içine sonradan dosya eklenmemiş, ikili değişmemiş).
        let sealed = std::process::Command::new("codesign").args(["--verify", "--deep", "--strict"]).arg(&new_app).status()?.success();
        if !sealed {
            bail!(t!("guncelleme.dogrulanamadi"));
        }
        let pid = std::process::id();
        // Ayrı bir ayar klasörüyle açıldıysa yeni sürüm de onunla açılsın.
        let env = std::env::var_os("SOUNDIFY_CONFIG_DIR").map(|d| format!("--env SOUNDIFY_CONFIG_DIR={} ", shell_quote(Path::new(&d)))).unwrap_or_default();
        let script = format!(
            "while kill -0 {pid} 2>/dev/null; do sleep 0.3; done; rm -rf {app}; mv {new} {app} && xattr -dr com.apple.quarantine {app} 2>/dev/null; open {env}{app}",
            app = shell_quote(&app),
            new = shell_quote(&new_app),
        );
        std::process::Command::new("/bin/sh").args(["-c", &script]).spawn()?;
        let _ = std::fs::write(update_dir().join("bekleyen"), version);
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    {
        let _ = exe;
        match appimage_path() {
            // AppImage: uygulama kapanınca yeni dosya eskisinin yerine taşınır ve açılır. Klasöre
            // yazılamıyorsa (ör. /opt) önceden söylenir: uygulama kapanıp eski hâliyle kalmasın.
            Some(target) => {
                let dir = target.parent().context(t!("guncelleme.otomatik_kurulum_yok"))?;
                let probe = dir.join(".soundify-yazma-denemesi");
                std::fs::write(&probe, b"").with_context(|| t!("guncelleme.otomatik_kurulum_yok"))?;
                let _ = std::fs::remove_file(&probe);
                let pid = std::process::id();
                let script = format!(
                    "while kill -0 {pid} 2>/dev/null; do sleep 0.3; done; chmod +x {new} && mv -f {new} {app} && exec {app}",
                    app = shell_quote(&target),
                    new = shell_quote(file),
                );
                std::process::Command::new("/bin/sh").args(["-c", &script]).spawn()?;
            }
            // .deb: sistemin paket kurucusu açılır (GNOME Yazılım, App Center, GDebi…); kurulum
            // yönetici izni ister, onu kullanıcı verir.
            None => {
                std::process::Command::new("xdg-open").arg(file).spawn().with_context(|| t!("guncelleme.otomatik_kurulum_yok"))?;
            }
        }
        let _ = std::fs::write(update_dir().join("bekleyen"), version);
        return Ok(());
    }
    #[allow(unreachable_code)]
    {
        let _ = (exe, file, version);
        bail!(t!("guncelleme.otomatik_kurulum_yok"))
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn shell_quote(p: &Path) -> String {
    format!("'{}'", p.display().to_string().replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_build_picks_its_own_asset() {
        let names = [
            "Soundify-Kurulum-0.3.3.exe",
            "Soundify-macos.zip",
            "Soundify-SestenSoz-Windows-0.3.3.exe",
            "Soundify-SestenSoz-Mac.zip",
            "soundify-sesten-windows.exe",
            "soundify-sesten-macos",
            "Soundify-linux-x86_64.AppImage",
            "soundify-linux-amd64.deb",
            "SHA256SUMS.txt",
        ];
        let picked: Vec<&str> = names.iter().copied().filter(|n| asset_matches(n)).collect();
        let linux_pick = if appimage_path().is_some() { "Soundify-linux-x86_64.AppImage" } else { "soundify-linux-amd64.deb" };
        let want: Vec<&str> = match (cfg!(windows), cfg!(target_os = "macos"), cfg!(target_os = "linux"), cfg!(feature = "sesten")) {
            (true, _, _, false) => vec!["Soundify-Kurulum-0.3.3.exe"],
            (true, _, _, true) => vec!["Soundify-SestenSoz-Windows-0.3.3.exe"],
            (_, true, _, false) => vec!["Soundify-macos.zip"],
            (_, true, _, true) => vec!["Soundify-SestenSoz-Mac.zip"],
            (_, _, true, false) => vec![linux_pick],
            _ => vec![],
        };
        assert_eq!(picked, want);
    }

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
    fn update_signature_rejects_tampering() {
        use ed25519_dalek::Signer;
        let key = ed25519_dalek::SigningKey::from_bytes(&[7u8; 32]);
        let public = key.verifying_key().to_bytes();
        let sums = b"abc  Soundify-macos.zip\n";
        let sig: String = key.sign(sums).to_bytes().iter().map(|b| format!("{b:02x}")).collect();
        assert!(signature_ok(sums, &sig, &public));
        assert!(signature_ok(sums, &format!("{sig}\n"), &public));
        assert!(!signature_ok(b"abd  Soundify-macos.zip\n", &sig, &public), "değişen liste");
        assert!(!signature_ok(sums, &sig, &UPDATE_KEY), "başka anahtar");
        assert!(!signature_ok(sums, "zz", &public));
        assert!(!signature_ok(sums, &"g".repeat(128), &public));
    }

    #[test]
    fn failed_install_is_reported_on_next_start() {
        assert_eq!(outcome("0.2.4", "0.2.4", ""), Outcome::Installed("0.2.4".into()));
        assert_eq!(outcome("0.2.4", "0.2.5", ""), Outcome::Installed("0.2.5".into()));
        let log = "bekleniyor\n\nexe yazılamadı\neski sürüm geri kondu\n";
        assert_eq!(outcome("0.2.4", "0.2.3", log), Outcome::Failed { version: "0.2.4".into(), log: "bekleniyor · exe yazılamadı · eski sürüm geri kondu".into() });
    }

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
