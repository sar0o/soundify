//! Soundify — Spotify (Premium) ve SoundCloud'u tek pencerede çalan hafif, native istemci.

// Çeviri makrosu (`t!`) bütün modüllerde görünsün diye en başta.
#[macro_use]
pub mod i18n;
pub mod attribution;
pub mod autostart;
pub mod awake;
pub mod dialogs;
#[cfg(target_os = "ios")]
pub mod ios;
pub mod browser_cookies;
pub mod catalog;
pub mod connect;
pub mod audio;
pub mod db;
pub mod dsp;
pub mod engine;
pub mod ext;
pub mod fonts;
pub mod history;
#[cfg(target_os = "ios")]
pub mod ios_files;
pub mod icons;
pub mod local;
pub mod lyralign;
pub mod lyric_tap;
pub mod lyrics;
pub mod model;
pub mod pathfinder;
pub mod photos;
pub mod queue;
pub mod recommend;
pub mod scstream;
mod search;
pub mod soundcloud;
pub mod spotify;
pub mod stations;
pub mod transcribe;
pub mod ui;
pub mod update;

use std::path::{Path, PathBuf};

/// Ayar dizini: macOS'ta `~/Library/Application Support/soundify`, Windows'ta `%APPDATA%\soundify`.
/// `SOUNDIFY_CONFIG_DIR` verilirse o kullanılır (testler gerçek ayarlara dokunmasın diye).
pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("SOUNDIFY_CONFIG_DIR") {
        let dir = PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        return dir;
    }
    // iOS'ta `dirs` ayar dizinini bilmez: uygulamanın kendi kum havuzundaki Library/Application Support.
    #[cfg(target_os = "ios")]
    let base = PathBuf::from(std::env::var_os("HOME").expect("HOME yok")).join("Library").join("Application Support");
    #[cfg(not(target_os = "ios"))]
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
    use std::io::Write;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    // Dosya oluşturulduğu anda yalnız kullanıcıya açık (önce 0644 yazıp sonra kısmak arada açık bırakıyordu).
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(path)?.write_all(bytes)?;
    // Önceden geniş izinle oluşmuş dosya da daraltılır.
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
        // Sistem izleyicisinin "Bellek"i gibi: sürecin kendi (anonim) sayfaları. Yerleşik bellek
        // (RSS) paylaşılan kitaplıkları ve ekran sürücüsünün eşlenmiş dosyalarını da sayıyordu.
        let s = std::fs::read_to_string("/proc/self/status").ok()?;
        let kb: u64 = s.lines().find_map(|l| l.strip_prefix("RssAnon:"))?.trim().trim_end_matches("kB").trim().parse().ok()?;
        Some(kb * 1024)
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::{
            ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2},
            Threading::GetCurrentProcess,
        };
        // Görev Yöneticisi'nin "Bellek" sütunu: özel çalışma kümesi (Windows 10 1709+). Eski
        // sistemlerde alan sıfır gelir; o zaman bütün çalışma kümesi.
        let mut c: PROCESS_MEMORY_COUNTERS_EX2 = unsafe { std::mem::zeroed() };
        c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
        // SAFETY: `c` doğru boyutta; EX2 yapısı PROCESS_MEMORY_COUNTERS ile başlar.
        let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS, c.cb) };
        (ok != 0).then_some(if c.PrivateWorkingSetSize > 0 { c.PrivateWorkingSetSize } else { c.WorkingSetSize } as u64)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    {
        None
    }
}

/// Windows: bellek ayrıntısı (MB) günlük için: özel çalışma kümesi (Görev Yöneticisi'nin "Bellek"i),
/// bütün çalışma kümesi, ayrılmış özel bellek (commit). Neyin RAM'de durduğunu ayırmak için.
pub fn memory_detail() -> String {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::{
            ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2},
            Threading::GetCurrentProcess,
        };
        let mut c: PROCESS_MEMORY_COUNTERS_EX2 = unsafe { std::mem::zeroed() };
        c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
        // SAFETY: `c` doğru boyutta; EX2 yapısı PROCESS_MEMORY_COUNTERS ile başlar.
        let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS, c.cb) };
        if ok != 0 {
            return format!("özel çalışma {} MB, çalışma {} MB, ayrılmış {} MB", c.PrivateWorkingSetSize >> 20, c.WorkingSetSize >> 20, c.PrivateUsage >> 20);
        }
    }
    String::new()
}

/// Bu iş parçacığının ayırıcısındaki boş sayfaları sisteme geri ver (`force`: bütün süreç).
/// mimalloc yalnız Apple/Linux'ta; Windows'ta sistem yığını (`compact_heap` birleştirir).
pub fn heap_collect(force: bool) {
    #[cfg(not(windows))]
    // SAFETY: mimalloc'un kendi toplayıcısı; her iş parçacığından çağrılabilir.
    unsafe {
        libmimalloc_sys::mi_collect(force)
    };
    #[cfg(windows)]
    let _ = force;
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
    // Windows'ta burada bir şey yapılmaz: yığın birleştirme (`compact_heap`) kilit tuttuğu için
    // yalnız pencere arkadayken çağrılır; bu fonksiyon öndeyken de çağrılıyor.
    #[cfg(not(target_os = "macos"))]
    {
        0
    }
}

/// Windows: süreç yığınındaki boş blokları birleştirip sisteme geri ver (C tarafı: SQLite, ekran
/// sürücüsü; Rust da Windows'ta sistem yığınını kullanıyor). Birleştirme boyunca yığın kilitli
/// kaldığı için yalnız pencere arkadayken ya da gizliyken çağrılır. Diğer sistemlerde bir şey yapmaz.
pub fn compact_heap() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Memory::{GetProcessHeap, HeapCompact};
        // SAFETY: sürecin kendi varsayılan yığını; HeapCompact yalnız boş blokları birleştirir.
        unsafe { HeapCompact(GetProcessHeap(), 0) };
    }
}

/// Windows: pencere görünmezken (bildirim alanında, tam ekran oyunun altında) çalışma kümesini
/// boşalt. Sayfalar silinmez, yalnız fiziksel bellekten çekilir; gerekince (ses çözme, pencere
/// geri gelince) kendiliğinden geri yüklenir. Görev Yöneticisi'nin "Bellek" sütunu bunu gösterir ve
/// boşalan RAM öndeki oyuna kalır. Diğer sistemlerde bir şey yapmaz.
pub fn trim_working_set() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
        // SAFETY: (usize::MAX, usize::MAX) belgelenmiş "çalışma kümesini boşalt" çağrısı.
        unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
    }
}
