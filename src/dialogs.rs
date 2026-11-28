//! Sisteme bağlı pencereler: dosya/klasör seçici ve pano. Masaüstünde `rfd`/`arboard`,
//! iPhone'da (henüz) yok: çağrılar `None` döner, arayüz bunu "iptal" gibi karşılar.

use std::path::PathBuf;

#[cfg(not(target_os = "ios"))]
pub fn save_csv(title: impl Into<String>, file: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).set_file_name(file).add_filter("CSV", &["csv"]).save_file()
}

#[cfg(not(target_os = "ios"))]
pub fn pick_image(title: impl Into<String>, filter_name: impl Into<String>) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).add_filter(filter_name, &["jpg", "jpeg", "png"]).pick_file()
}

/// Spotify geçmişi dosyaları (JSON ya da indirilen zip), birden çok.
#[cfg(not(target_os = "ios"))]
pub fn pick_history(title: impl Into<String>) -> Option<Vec<PathBuf>> {
    rfd::FileDialog::new().set_title(title).add_filter("Spotify", &["json", "zip"]).pick_files()
}

#[cfg(not(target_os = "ios"))]
pub fn save_json(title: impl Into<String>, file: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).set_file_name(file).add_filter("JSON", &["json"]).save_file()
}

#[cfg(not(target_os = "ios"))]
pub fn pick_json(title: impl Into<String>) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).add_filter("JSON", &["json"]).pick_file()
}

#[cfg(not(target_os = "ios"))]
pub fn pick_folder(title: impl Into<String>) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).pick_folder()
}

#[cfg(not(target_os = "ios"))]
pub fn clipboard_text() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

#[cfg(target_os = "ios")]
pub fn save_csv(_title: impl Into<String>, _file: &str) -> Option<PathBuf> {
    None
}

#[cfg(target_os = "ios")]
pub fn pick_image(_title: impl Into<String>, _filter_name: impl Into<String>) -> Option<PathBuf> {
    None
}

#[cfg(target_os = "ios")]
pub fn save_json(_title: impl Into<String>, _file: &str) -> Option<PathBuf> {
    None
}

#[cfg(target_os = "ios")]
pub fn pick_json(_title: impl Into<String>) -> Option<PathBuf> {
    None
}

#[cfg(target_os = "ios")]
pub fn pick_folder(_title: impl Into<String>) -> Option<PathBuf> {
    None
}

#[cfg(target_os = "ios")]
pub fn clipboard_text() -> Option<String> {
    crate::ios::clipboard_text()
}
