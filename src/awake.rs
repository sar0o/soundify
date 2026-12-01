//! Çalarken bilgisayar uyumasın: müzik sürerken sistemin boşta uyku sayacı durdurulur, ekran
//! yine kararır. Kayıt sistemin kendi kilidi; uygulama kapanınca ya da müzik durunca bırakılır.
//!
//! macOS'ta IOKit güç kaydı (`pmset -g assertions` ile görülür), Windows'ta
//! `SetThreadExecutionState`. Öbür sistemlerde boş geçer.

/// Uykuyu tutan kilit. `set` ile açılıp kapanır; düşerken kendiliğinden bırakılır.
#[derive(Default)]
pub struct Awake {
    on: bool,
    #[cfg(target_os = "macos")]
    id: u32,
}

impl Awake {
    /// İstenen duruma getir (aynıysa sisteme dokunmaz).
    pub fn set(&mut self, on: bool) {
        if on == self.on {
            return;
        }
        self.on = on;
        self.apply(on);
    }

    #[cfg(target_os = "macos")]
    fn apply(&mut self, on: bool) {
        match on {
            true => self.id = mac::acquire().unwrap_or(0),
            false => {
                if self.id != 0 {
                    mac::release(std::mem::take(&mut self.id));
                }
            }
        }
    }

    #[cfg(windows)]
    fn apply(&mut self, on: bool) {
        use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
        let flags = if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS };
        // SAFETY: yalnız bayrak alır; çağıran iş parçacığının durumunu değiştirir.
        unsafe { SetThreadExecutionState(flags) };
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    fn apply(&mut self, _on: bool) {}
}

impl Drop for Awake {
    fn drop(&mut self) {
        if self.on {
            self.apply(false);
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use objc2_foundation::NSString;

    /// `CFStringRef` ile `NSString` birbirinin yerine geçiyor (toll-free bridging): IOKit'e
    /// NSString'in işaretçisi verilir.
    type CFStringRef = *const std::ffi::c_void;

    /// Boştayken sistem uykusunu durdurur; ekranın kararmasına karışmaz.
    const TYPE: &str = "PreventUserIdleSystemSleep";
    /// `kIOPMAssertionLevelOn`.
    const ON: u32 = 255;

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOPMAssertionCreateWithName(assertion_type: CFStringRef, level: u32, name: CFStringRef, id: *mut u32) -> i32;
        fn IOPMAssertionRelease(id: u32) -> i32;
    }

    pub(super) fn acquire() -> Option<u32> {
        let (kind, name) = (NSString::from_str(TYPE), NSString::from_str("Soundify müzik çalıyor"));
        let mut id = 0u32;
        // SAFETY: iki dize de bu çağrı boyunca yaşıyor; `id` geçerli bir yazma yeri.
        let rc = unsafe { IOPMAssertionCreateWithName(objc2::rc::Retained::as_ptr(&kind).cast(), ON, objc2::rc::Retained::as_ptr(&name).cast(), &mut id) };
        if rc == 0 {
            Some(id)
        } else {
            log::warn!("uyku kilidi alınamadı ({rc})");
            None
        }
    }

    pub(super) fn release(id: u32) {
        // SAFETY: `acquire`den gelen kimlik; iki kez bırakılmaz (çağıran sıfırlıyor).
        unsafe { IOPMAssertionRelease(id) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kilit alınıp bırakılabiliyor (macOS'ta IOKit kaydı gerçekten kuruluyor: kimlik sıfır
    /// değil). Kilidi olmayan sistemlerde yalnız bayrağın tutarlılığı.
    #[test]
    fn kilit_alinir_ve_birakilir() {
        let mut a = Awake::default();
        a.set(true);
        assert!(a.on, "açık kalmalı");
        #[cfg(target_os = "macos")]
        assert_ne!(a.id, 0, "IOKit kaydı kurulmalı");
        a.set(false);
        assert!(!a.on, "kapanmalı");
        #[cfg(target_os = "macos")]
        assert_eq!(a.id, 0, "kayıt bırakılmalı");
    }
}
