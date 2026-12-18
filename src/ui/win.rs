//! Windows'a özel pencere bilgileri: oyun açıkken Soundify ekran kartını ve işlemciyi rahat bıraksın.
//!
//! winit, Windows'ta pencerenin örtüldüğünü bildirmiyor (`occluded` hep boş): tam ekran oyunun
//! arkasında kalan Soundify "arkada ama görünür" sayılıp çizmeye devam ediyordu. Burada öndeki
//! pencerenin bir ekranı tamamen kapladığına bakılır.

use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromWindow},
    System::Threading::{
        BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess, GetCurrentThread, NORMAL_PRIORITY_CLASS, SetPriorityClass, SetThreadPriority,
        THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_NORMAL,
    },
    UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowRect},
};

use super::ds::{Cover, Foreground, classify};

/// Bilinen oyun motoru pencere sınıfları (pencereli oyunlar ekranı kaplamaz; bunlar öndeyken de
/// oyun var sayılır): Unity, Unreal, SDL (Source/CS2 dahil), CryEngine, Valve (Source 1),
/// GLFW (Minecraft ve çoğu bağımsız oyun), Riot (League), GameMaker. Bilinmeyenler için
/// "Oyunlarım" listesi var.
const GAME_CLASSES: [&str; 8] = ["UnityWndClass", "UnrealWindow", "SDL_app", "CRYENGINE", "Valve001", "GLFW30", "RiotWindowClass", "YYGameMakerYY"];

/// Kullanıcının "Oyunlarım" listesi (küçük harf exe adları).
static GAME_LIST: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn set_game_list(s: &str) {
    let list = s.split([',', ';', '\n']).map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()).collect();
    *GAME_LIST.lock().unwrap() = list;
}

/// Windows'un kendi "tam ekran Direct3D uygulaması / sunum kipi" bilgisi (sınıftan bağımsız; özel
/// tam ekran oyunları da yakalar). Kabuk çağrısı: saniyede bir sorulur.
fn d3d_fullscreen() -> bool {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::UI::Shell::{QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
    static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if let Some((at, v)) = *last
        && at.elapsed() < Duration::from_secs(1)
    {
        return v;
    }
    let mut st = 0;
    // SAFETY: çıkış işaretçisi yığındaki geçerli bir değişken.
    let ok = unsafe { SHQueryUserNotificationState(&mut st) } >= 0;
    let v = ok && matches!(st, QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_BUSY | QUNS_PRESENTATION_MODE);
    *last = Some((Instant::now(), v));
    v
}

/// Öndeki pencerenin sürecinin exe adı kullanıcının listesinde mi. Liste boşsa sorulmaz.
unsafe fn in_game_list(fg: HWND) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    let list = GAME_LIST.lock().unwrap();
    if list.is_empty() {
        return false;
    }
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, &mut pid);
        if pid == 0 {
            return false;
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut buf = [0u16; 520];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut n) != 0;
        CloseHandle(h);
        if !ok {
            return false;
        }
        let path = String::from_utf16_lossy(&buf[..n as usize]).to_lowercase();
        let exe = path.rsplit(['\\', '/']).next().unwrap_or("");
        list.iter().any(|g| g == exe)
    }
}

pub(crate) fn foreground(ours: isize) -> Foreground {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() || fg as isize == ours {
            return Foreground::Normal;
        }
        // Masaüstünün kendisi (duvar kâğıdı) ve görev çubuğu da ekranı "kaplar".
        // (Karşılaştırma tahsissiz: bu her karede çağrılıyor.)
        let mut cls = [0u16; 64];
        let n = GetClassNameW(fg, cls.as_mut_ptr(), cls.len() as i32).max(0) as usize;
        let cls = &cls[..n];
        let is = |s: &str| cls.len() == s.len() && cls.iter().copied().eq(s.encode_utf16());
        if is("Progman") || is("WorkerW") || is("Shell_TrayWnd") || is("Shell_SecondaryTrayWnd") {
            return Foreground::Normal;
        }
        let ours_mon = monitor_rect(ours as HWND);
        let fg_mon = monitor_rect(fg);
        let same_monitor = |a: Option<RECT>, b: Option<RECT>| matches!((a, b), (Some(a), Some(b)) if a.left == b.left && a.top == b.top && a.right == b.right && a.bottom == b.bottom);
        // Önce kaplama: tam ekran oyun Soundify'ın ekranını kaplıyorsa sınıfı ne olursa olsun
        // Soundify görünmüyor (önceden bilinen motor sınıfları bu testten önce dönüyordu ve
        // Soundify'ı örten Unity oyunu saniyede 15 kare yerine 1 kare almıyordu).
        let mut r: RECT = std::mem::zeroed();
        let cover = match fg_mon {
            Some(mon) if GetWindowRect(fg, &mut r) != 0 => {
                // Büyütülmüş pencere görev çubuğunu açıkta bırakır; tam ekran uygulama ekranın tamamını kaplar.
                let full = r.left <= mon.left && r.top <= mon.top && r.right >= mon.right && r.bottom >= mon.bottom;
                if !full {
                    Cover::None
                } else if same_monitor(ours_mon, fg_mon) {
                    Cover::Same
                } else {
                    Cover::Other
                }
            }
            _ => Cover::None,
        };
        let game = GAME_CLASSES.iter().any(|c| is(c)) || in_game_list(fg);
        classify(cover, game, cover == Cover::None && d3d_fullscreen(), same_monitor(ours_mon, fg_mon))
    }
}

unsafe fn monitor_rect(w: HWND) -> Option<RECT> {
    unsafe {
        let mon = MonitorFromWindow(w, MONITOR_DEFAULTTONULL);
        if mon.is_null() {
            return None;
        }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        (GetMonitorInfoW(mon, &mut mi) != 0).then_some(mi.rcMonitor)
    }
}

/// Soundify arkadayken bütün süreç EcoQoS'a (verimlilik çekirdekleri, düşük saat): oyun performans
/// çekirdeklerini paylaşmaz. Öne gelince kaldırılır. Ses iş parçacıkları da etkilenir ama ses
/// hattının işi küçük; 10 ms'lik tamponla Windows 11'de kesinti ölçülmedi.
pub(crate) fn set_efficiency(on: bool) {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE, ProcessPowerThrottling, SetProcessInformation};
    let st = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
    };
    // SAFETY: kendi sürecimiz; yapı doğru boyutta; başarısız olursa (eski Windows) zararsız.
    unsafe { SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, &st as *const _ as *const _, std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32) };
}

/// Arayüz iş parçacığının önceliği: pencere arkadayken normalin altı (oyunun iş parçacıkları önce
/// çalışır). Ses ayrı iş parçacıklarında, etkilenmez.
pub(crate) fn set_ui_priority(background: bool) {
    unsafe {
        SetThreadPriority(GetCurrentThread(), if background { THREAD_PRIORITY_BELOW_NORMAL } else { THREAD_PRIORITY_NORMAL });
    }
}

/// Bellek bekçisi: karelerden bağımsız ayrı bir iş parçacığı. Pencere arkadayken ya da tam ekran
/// oyunun altındayken özel çalışma kümesi (Görev Yöneticisi'nin "Bellek"i) `LIMIT`'i aşarsa
/// boşaltır: oyunun altında 2 sn'de, arkadayken 6 sn'de bir en çok. Arayüzün bellek bekçisi
/// yalnız kare çizilirken çalışıyor; oyun sürerken kare seyrek, aradaki büyüme Görev
/// Yöneticisi'nde ~100 MB olarak görünüyordu. Boşaltılan sayfalar silinmez, gerekince
/// (ses çözme, pencere geri gelince) sistemin bekleme listesinden anında geri gelir.
pub(crate) fn spawn_memory_guard() {
    const LIMIT: u64 = 34 << 20;
    let _ = std::thread::Builder::new().name("bellek-bekcisi".into()).spawn(|| {
        use std::time::{Duration, Instant};
        let mut last = Instant::now();
        let mut over_logged = Instant::now() - Duration::from_secs(600);
        let mut low = false;
        loop {
            std::thread::sleep(Duration::from_millis(1000));
            let level = super::ds::background();
            // Oyun (ya da gizli pencere) varken bütün işlem "normalin altı" önceliğe iner:
            // şarkı başlarken çözme/söz eşleme/kapak işleri oyunun karelerinden çalmasın.
            // Ses çıkışı iş parçacığı (cpal, TIME_CRITICAL) bu sınıfta da en üstte kalır.
            let want_low = level >= 2;
            if want_low != low {
                low = want_low;
                unsafe { SetPriorityClass(GetCurrentProcess(), if low { BELOW_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS }) };
                log::info!("işlem önceliği: {}", if low { "normalin altı (oyun/gizli)" } else { "normal" });
            }
            if level == 0 {
                continue;
            }
            // Sık boşaltma, müzik çalarken sayfaları sürekli geri yükletip oyunda takılma yapar:
            // oyunda 5 sn'de bir yeter (sınır aşılırsa).
            let every = Duration::from_secs(if level >= 2 { 5 } else { 6 });
            if last.elapsed() < every {
                continue;
            }
            let Some(ws) = crate::memory_footprint() else { continue };
            if ws <= LIMIT {
                continue;
            }
            last = Instant::now();
            crate::trim_working_set();
            // Boşaltmaya rağmen sınırın üstünde kalan bellek kilitli (sürücü) demektir: kanıt için
            // günlüğe (en çok 5 dk'da bir).
            if let Some(after) = crate::memory_footprint()
                && after > LIMIT + (6 << 20)
                && over_logged.elapsed() > Duration::from_secs(300)
            {
                over_logged = Instant::now();
                log::warn!("bellek boşaltıldı ama yüksek: {} → {} MB (pencere durumu {level}) {}", ws >> 20, after >> 20, crate::memory_detail());
            }
        }
    });
}
