//! Bilgisayar açılınca Soundify: her sistemde "oturum açılınca şunu çalıştır" kaydı tek bir
//! kayıttır, yalnız yeri değişir. macOS'ta `~/Library/LaunchAgents` altındaki bir launchd
//! dosyası, Windows'ta kullanıcının `Run` kayıt defteri anahtarı, Linux'ta `~/.config/autostart`
//! altındaki bir `.desktop`. Üçü de kullanıcının kendi hesabında: yönetici izni istemez.
//!
//! `sessiz` açıkken çalıştırma satırına `--gizli` eklenir: uygulama pencereyi açmadan başlar
//! (Windows'ta bildirim alanında, macOS'ta Dock'ta durur), müzik oracıkta hazırdır.

/// Çalıştırma satırına eklenen bayrak: pencereyi açmadan başla.
pub const HIDDEN_FLAG: &str = "--gizli";

/// Bu sistemde kurulabiliyor mu? (Taşınabilir kopyada da çalışır; kayıt uygulamanın bulunduğu
/// yeri gösterir, uygulama taşınırsa kayıt yenilenmeli.)
pub fn supported() -> bool {
    cfg!(any(target_os = "macos", windows, target_os = "linux")) && exe().is_some()
}

/// Kayıt var mı, varsa sessiz mi başlıyor: `(açık, sessiz)`.
pub fn state() -> (bool, bool) {
    match read() {
        Some(line) => (true, line.contains(HIDDEN_FLAG)),
        None => (false, false),
    }
}

/// Kaydı yaz ya da sil. Hata (izin yok, disk dolu) kullanıcıya gösterilsin diye döner.
pub fn set(on: bool, hidden: bool) -> anyhow::Result<()> {
    if on { write(hidden) } else { clear() }
}

/// Uygulamanın kendi yolu. macOS'ta paket içindeki program (`…/Soundify.app/Contents/MacOS/
/// Soundify`): doğrudan çalıştırılınca da paketin kimliğiyle açılır.
/// Linux'ta AppImage olarak çalışırken program her açılışta geçici bir bağlama noktasından
/// (`/tmp/.mount_…`) çalışır; kalıcı yol AppImage dosyasının kendisidir (`APPIMAGE`).
fn exe() -> Option<std::path::PathBuf> {
    crate::update::appimage_path().or_else(|| std::env::current_exe().ok())
}

// ───────────────────────────── macOS: launchd ─────────────────────────────

#[cfg(target_os = "macos")]
fn plist_path() -> Option<std::path::PathBuf> {
    Some(dirs::home_dir()?.join("Library/LaunchAgents/org.soundify.baslangic.plist"))
}

#[cfg(target_os = "macos")]
fn read() -> Option<String> {
    std::fs::read_to_string(plist_path()?).ok()
}

#[cfg(target_os = "macos")]
fn write(hidden: bool) -> anyhow::Result<()> {
    let (path, exe) = (plist_path().ok_or_else(|| anyhow::anyhow!("ev dizini yok"))?, exe().ok_or_else(|| anyhow::anyhow!("uygulama yolu yok"))?);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // XML'de kaçırılması gereken tek karakter `&` ve `<`; yol kullanıcının kendi dizini.
    let esc = |s: String| s.replace('&', "&amp;").replace('<', "&lt;");
    let mut args = format!("\t\t<string>{}</string>\n", esc(exe.display().to_string()));
    if hidden {
        args.push_str(&format!("\t\t<string>{HIDDEN_FLAG}</string>\n"));
    }
    let plist = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n\
         \t<key>Label</key>\n\t<string>org.soundify.baslangic</string>\n\
         \t<key>ProgramArguments</key>\n\t<array>\n{args}\t</array>\n\
         \t<key>RunAtLoad</key>\n\t<true/>\n\
         \t<key>ProcessType</key>\n\t<string>Interactive</string>\n\
         </dict>\n</plist>\n"
    );
    // launchd bu dizini her oturum açılışında okur: `launchctl bootstrap` ile şimdi yüklemiyoruz,
    // çünkü `RunAtLoad` yüzünden ikinci bir Soundify hemen açılırdı (tek örnek koruması onu
    // kapatır ama kullanıcı pencerenin bir an parlamasını görür).
    std::fs::write(&path, plist)?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn clear() -> anyhow::Result<()> {
    let path = plist_path().ok_or_else(|| anyhow::anyhow!("ev dizini yok"))?;
    let domain = format!("gui/{}/org.soundify.baslangic", unsafe { libc::getuid() });
    let _ = std::process::Command::new("launchctl").args(["bootout", &domain]).output();
    match std::fs::remove_file(&path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

// ──────────────────────────── Windows: Run anahtarı ────────────────────────────

#[cfg(windows)]
mod win {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW};

    pub(super) const PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    pub(super) const NAME: &str = "Soundify";

    pub(super) fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub(super) fn get() -> Option<String> {
        let (path, name) = (wide(PATH), wide(NAME));
        let mut len: u32 = 0;
        // SAFETY: iki ad da sıfırla biten UTF-16; ilk çağrı yalnız uzunluğu sorar (arabellek yok).
        let rc = unsafe { RegGetValueW(HKEY_CURRENT_USER, path.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), &mut len) };
        if rc != ERROR_SUCCESS || len < 2 {
            return None;
        }
        let mut buf = vec![0u16; len as usize / 2 + 1];
        let mut len = (buf.len() * 2) as u32;
        // SAFETY: arabellek `len` bayt; Windows sonuna sıfır yazar.
        let rc = unsafe { RegGetValueW(HKEY_CURRENT_USER, path.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len) };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..end]))
    }

    pub(super) fn put(value: &str) -> anyhow::Result<()> {
        let (path, name, val) = (wide(PATH), wide(NAME), wide(value));
        // SAFETY: üç dizi de sıfırla biten UTF-16; uzunluk bayt cinsinden, sonlandırıcı dâhil.
        let rc = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, path.as_ptr(), name.as_ptr(), windows_sys::Win32::System::Registry::REG_SZ, val.as_ptr().cast(), (val.len() * 2) as u32) };
        if rc == ERROR_SUCCESS { Ok(()) } else { Err(anyhow::anyhow!("kayıt defteri yazılamadı ({rc})")) }
    }

    pub(super) fn remove() -> anyhow::Result<()> {
        let (path, name) = (wide(PATH), wide(NAME));
        // SAFETY: iki ad da sıfırla biten UTF-16.
        let rc = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, path.as_ptr(), name.as_ptr()) };
        // Yoksa (ERROR_FILE_NOT_FOUND = 2) zaten istediğimiz durum.
        if rc == ERROR_SUCCESS || rc == 2 { Ok(()) } else { Err(anyhow::anyhow!("kayıt defteri silinemedi ({rc})")) }
    }
}

#[cfg(windows)]
fn read() -> Option<String> {
    win::get()
}

#[cfg(windows)]
fn write(hidden: bool) -> anyhow::Result<()> {
    let exe = exe().ok_or_else(|| anyhow::anyhow!("uygulama yolu yok"))?;
    // Yolda boşluk olabiliyor (`C:\Program Files\…`): tırnak içinde.
    let line = match hidden {
        true => format!("\"{}\" {HIDDEN_FLAG}", exe.display()),
        false => format!("\"{}\"", exe.display()),
    };
    win::put(&line)
}

#[cfg(windows)]
fn clear() -> anyhow::Result<()> {
    win::remove()
}

// ───────────────────────── Linux: XDG autostart ─────────────────────────

#[cfg(target_os = "linux")]
fn desktop_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("autostart/soundify.desktop"))
}

#[cfg(target_os = "linux")]
fn read() -> Option<String> {
    std::fs::read_to_string(desktop_path()?).ok()
}

#[cfg(target_os = "linux")]
fn write(hidden: bool) -> anyhow::Result<()> {
    let (path, exe) = (desktop_path().ok_or_else(|| anyhow::anyhow!("ayar dizini yok"))?, exe().ok_or_else(|| anyhow::anyhow!("uygulama yolu yok"))?);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let flag = if hidden { format!(" {HIDDEN_FLAG}") } else { String::new() };
    let body = format!(
        "[Desktop Entry]\nType=Application\nName=Soundify\nExec=\"{}\"{flag}\nX-GNOME-Autostart-enabled=true\nTerminal=false\n",
        exe.display()
    );
    std::fs::write(&path, body)?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn clear() -> anyhow::Result<()> {
    let path = desktop_path().ok_or_else(|| anyhow::anyhow!("ayar dizini yok"))?;
    match std::fs::remove_file(&path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

// ───────────────────── Öbür sistemler (iOS): kaydı yok ─────────────────────

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
fn read() -> Option<String> {
    None
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
fn write(_hidden: bool) -> anyhow::Result<()> {
    Err(anyhow::anyhow!("bu sistemde yok"))
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
fn clear() -> anyhow::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kurulup kaldırılabiliyor ve `--gizli` kaydın içine geçiyor. Testin bıraktığı kayıt
    /// temizlenir; makinede açılışta Soundify kalmaz.
    #[test]
    #[cfg_attr(not(any(target_os = "macos", windows, target_os = "linux")), ignore = "kaydı olmayan sistem")]
    fn kayit_kurulur_ve_kalkar() {
        // Önce bütün adımlar koşar, sonra kullanıcının kendi ayarı geri konur: bir doğrulama
        // patlasa da makinede testin kaydı kalmaz.
        let (vardi, sessizdi) = state();
        let sessiz = set(true, true).map(|()| state());
        let acik = set(true, false).map(|()| state());
        let kapali = set(false, false).map(|()| state());
        if vardi {
            let _ = set(true, sessizdi);
        }
        assert_eq!(sessiz.expect("kurulmalı"), (true, true), "sessiz kayıt okunmalı");
        assert_eq!(acik.expect("yenilenmeli"), (true, false), "bayrak kalkmalı");
        assert_eq!(kapali.expect("kalkmalı"), (false, false), "kayıt silinmeli");
    }
}
