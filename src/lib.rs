//! Soundify — Spotify (Premium) ve SoundCloud'u tek pencerede çalan hafif, native istemci.

pub mod attribution;
pub mod connect;
pub mod audio;
pub mod db;
pub mod dsp;
pub mod engine;
pub mod fonts;
pub mod history;
pub mod icons;
pub mod lyrics;
pub mod model;
pub mod pathfinder;
pub mod queue;
pub mod recommend;
pub mod soundcloud;
pub mod spotify;
pub mod ui;

use std::path::{Path, PathBuf};

/// Ayar dizini: macOS'ta `~/Library/Application Support/soundify`, Windows'ta `%APPDATA%\soundify`.
/// `SOUNDIFY_CONFIG_DIR` verilirse o kullanılır (testler gerçek ayarlara dokunmasın diye).
pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("SOUNDIFY_CONFIG_DIR") {
        let dir = PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        return dir;
    }
    let base = dirs::config_dir().expect("config dizini yok");
    let dir = base.join("soundify");
    // Uygulamanın eski adı "ikiz"di; token ve önbellek kaybolmasın diye bir kez taşı.
    let old = base.join("ikiz");
    if !dir.exists() && old.exists() {
        let _ = std::fs::rename(&old, &dir);
    }
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Token gibi gizli dosyaları sadece kullanıcının okuyabileceği izinle yazar.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

/// Sürecin fiziksel bellek ayak izi (bayt): macOS'ta Etkinlik Monitörü'nün "Bellek" sütunu
/// (`phys_footprint`), diğer sistemlerde yerleşik bellek. Okunamazsa None.
pub fn memory_footprint() -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        let mut info: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
        // SAFETY: `info` doğru türde ve boyutta; çekirdek yalnız onu doldurur.
        let r = unsafe { libc::proc_pid_rusage(std::process::id() as i32, libc::RUSAGE_INFO_V2, &mut info as *mut _ as *mut libc::rusage_info_t) };
        (r == 0).then_some(info.ri_phys_footprint)
    }
    #[cfg(target_os = "linux")]
    {
        let s = std::fs::read_to_string("/proc/self/statm").ok()?;
        let pages: u64 = s.split_whitespace().nth(1)?.parse().ok()?;
        Some(pages * 4096)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        None
    }
}

/// Boşalan bellek sayfalarını işletim sistemine geri ver. macOS'un malloc'u bunları kendiliğinden
/// geri vermiyor ve süreç ayak izinde (Etkinlik Monitörü) kalıyor; geçici büyük işlerden sonra
/// (sayfa yükleme, görsel çözme) çağrılır. Dönen: geri verilen bayt.
pub fn release_free_memory() -> usize {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
        }
        // SAFETY: boş bölge işaretçisi "bütün bölgeler" demek; hedef 0 = olabildiğince.
        unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) }
    }
    #[cfg(not(target_os = "macos"))]
    {
        0
    }
}
