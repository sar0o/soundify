//! Soundify — Spotify (Premium) ve SoundCloud'u tek pencerede çalan hafif, native istemci.

pub mod audio;
pub mod backdrop;
pub mod db;
pub mod engine;
pub mod fonts;
pub mod icons;
pub mod model;
pub mod queue;
pub mod soundcloud;
pub mod spotify;
pub mod theme;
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
