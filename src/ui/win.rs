//! Windows'a özel pencere bilgileri: oyun açıkken Soundify ekran kartını ve işlemciyi rahat bıraksın.
//!
//! winit, Windows'ta pencerenin örtüldüğünü bildirmiyor (`occluded` hep boş): tam ekran oyunun
//! arkasında kalan Soundify "arkada ama görünür" sayılıp çizmeye devam ediyordu. Burada öndeki
//! pencerenin bir ekranı tamamen kapladığına bakılır.

use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromWindow},
    System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_NORMAL},
    UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowRect},
};

/// Öndeki pencerenin durumu (Soundify'a göre).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Foreground {
    /// Önde tam ekran bir uygulama yok (ya da önde Soundify var).
    Normal,
    /// Başka bir ekranda tam ekran uygulama (oyun) var.
    FullscreenElsewhere,
    /// Soundify'ın bulunduğu ekranı tam ekran bir uygulama kaplıyor: Soundify görünmüyor.
    FullscreenOver,
}

pub(crate) fn foreground(ours: isize) -> Foreground {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() || fg as isize == ours {
            return Foreground::Normal;
        }
        // Masaüstünün kendisi (duvar kâğıdı) ve görev çubuğu da ekranı "kaplar".
        let mut cls = [0u16; 64];
        let n = GetClassNameW(fg, cls.as_mut_ptr(), cls.len() as i32).max(0) as usize;
        let class = String::from_utf16_lossy(&cls[..n]);
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
            return Foreground::Normal;
        }
        let Some(mon) = monitor_rect(fg) else { return Foreground::Normal };
        let mut r: RECT = std::mem::zeroed();
        if GetWindowRect(fg, &mut r) == 0 {
            return Foreground::Normal;
        }
        // Büyütülmüş pencere görev çubuğunu açıkta bırakır; tam ekran uygulama ekranın tamamını kaplar.
        let full = r.left <= mon.left && r.top <= mon.top && r.right >= mon.right && r.bottom >= mon.bottom;
        if !full {
            return Foreground::Normal;
        }
        let same = monitor_rect(ours as HWND).is_some_and(|m| m.left == mon.left && m.top == mon.top && m.right == mon.right && m.bottom == mon.bottom);
        if same { Foreground::FullscreenOver } else { Foreground::FullscreenElsewhere }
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

/// Arayüz iş parçacığının önceliği: pencere arkadayken normalin altı (oyunun iş parçacıkları önce
/// çalışır). Ses ayrı iş parçacıklarında, etkilenmez.
pub(crate) fn set_ui_priority(background: bool) {
    unsafe {
        SetThreadPriority(GetCurrentThread(), if background { THREAD_PRIORITY_BELOW_NORMAL } else { THREAD_PRIORITY_NORMAL });
    }
}
