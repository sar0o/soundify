//! iPhone'a özgü sistem işleri (UIKit / AVFoundation), Objective-C çağrılarıyla:
//! - Ses oturumu: "çalma" kipi. Varsayılan kip sessiz anahtarında susuyor, ekran kilitlenince
//!   duruyordu.
//! - Pano: UIPasteboard (masaüstündeki `arboard`'un yerine).
//! - Spotify girişi uygulama içi tarayıcıda (SFSafariViewController): Safari'ye geçilince iOS
//!   uygulamayı askıya alıyor ve girişin döndüğü yerel sunucu yanıt veremiyordu.
//!
//! - SoundCloud girişi uygulama içi web görünümünde (WKWebView): kullanıcı soundcloud.com'da
//!   girer, oturum çerezi (`oauth_token`) okunur. Telefonda geliştirici konsolu yok.
//!
//! UIKit yalnız ana iş parçacığından çağrılabilir: motor giriş adresini buraya bırakır, arayüz her
//! karede `pump` ile (ana iş parçacığında) tarayıcıyı açar ya da kapatır.

use std::sync::{Mutex, OnceLock};

use eframe::egui;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::NSString;

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVAudioSessionCategoryPlayback: &'static NSString;
}

#[link(name = "SafariServices", kind = "framework")]
unsafe extern "C" {}

#[link(name = "WebKit", kind = "framework")]
unsafe extern "C" {}

/// Ses oturumunu müzik çalar kipine al: sessiz anahtarında da çalar, ekran kilitliyken ve
/// uygulama arka plandayken sürer (Info.plist'te `UIBackgroundModes: audio`).
pub fn setup_audio_session() {
    // SAFETY: AVAudioSession sınıf yöntemleri her iş parçacığından çağrılabilir; hata çıktısı
    // istenmiyor (NULL).
    unsafe {
        let Some(session): Option<Retained<AnyObject>> = msg_send![class!(AVAudioSession), sharedInstance] else { return };
        let no_error = std::ptr::null_mut::<*mut AnyObject>();
        let category: bool = msg_send![&*session, setCategory: AVAudioSessionCategoryPlayback, error: no_error];
        let active: bool = msg_send![&*session, setActive: true, error: no_error];
        if !(category && active) {
            log::warn!("ses oturumu ayarlanamadı (kip {category}, etkin {active})");
        }
    }
}

/// Panodaki metin. iOS her okumada "yapıştırıldı" bildirimi gösterir: yalnız kullanıcı istediğinde
/// (Yapıştır düğmesi) çağrılmalı, sürekli yoklanmamalı.
pub fn clipboard_text() -> Option<String> {
    // SAFETY: UIPasteboard ana iş parçacığı dışında da güvenli; dönen dize kopyalanır.
    unsafe {
        let pb: Option<Retained<AnyObject>> = msg_send![class!(UIPasteboard), generalPasteboard];
        let s: Option<Retained<NSString>> = msg_send![&*pb?, string];
        s.map(|s| s.to_string())
    }
}

/// Panoya yaz (egui'nin "kopyala" komutları buradan geçer).
pub fn set_clipboard(text: &str) {
    // SAFETY: bkz. `clipboard_text`.
    unsafe {
        let pb: Option<Retained<AnyObject>> = msg_send![class!(UIPasteboard), generalPasteboard];
        if let Some(pb) = pb {
            let _: () = msg_send![&*pb, setString: &*NSString::from_str(text)];
        }
    }
}

#[derive(Default)]
struct Login {
    /// Açılması bekleyen giriş adresi.
    open: Option<String>,
    /// Giriş bitti: tarayıcı kapanmalı.
    close: bool,
    /// Kullanıcı tarayıcıyı "Bitti" ile kapattı.
    cancelled: bool,
    /// Ekrandaki tarayıcı açık mı (ana iş parçacığında tutulur).
    shown: bool,
}

static LOGIN: Mutex<Login> = Mutex::new(Login { open: None, close: false, cancelled: false, shown: false });
static WAKE: OnceLock<egui::Context> = OnceLock::new();

/// Arayüz ilk karede kendini kaydeder: motor tarayıcı isteyince bir kare çizilsin.
pub fn set_waker(ctx: &egui::Context) {
    let _ = WAKE.set(ctx.clone());
}

fn wake() {
    if let Some(c) = WAKE.get() {
        c.request_repaint();
    }
}

/// Motor: giriş adresini uygulama içi tarayıcıda aç.
pub fn open_login(url: &str) {
    let mut l = LOGIN.lock().unwrap();
    *l = Login { open: Some(url.to_string()), shown: l.shown, ..Login::default() };
    drop(l);
    wake();
}

/// Motor: giriş bitti (ya da vazgeçildi), tarayıcıyı kapat.
pub fn close_login() {
    LOGIN.lock().unwrap().close = true;
    wake();
}

/// Kullanıcı tarayıcıyı kendisi kapattı mı (girişten vazgeçti).
pub fn login_cancelled() -> bool {
    LOGIN.lock().unwrap().cancelled
}

/// Giriş tarayıcısı açık ya da açılmak üzere mi (arayüz bu sürede yoklamaya devam eder).
pub fn login_active() -> bool {
    let l = LOGIN.lock().unwrap();
    l.open.is_some() || l.shown
}

/// En üstteki görünüm denetleyicisi (pencerenin kökü).
///
/// SAFETY: ana iş parçacığından çağrılmalı.
unsafe fn root_controller() -> Option<Retained<AnyObject>> {
    unsafe {
        let app: Option<Retained<AnyObject>> = msg_send![class!(UIApplication), sharedApplication];
        let app = app?;
        let key: Option<Retained<AnyObject>> = msg_send![&*app, keyWindow];
        let window: Retained<AnyObject> = match key {
            Some(w) => w,
            None => {
                let windows: Option<Retained<AnyObject>> = msg_send![&*app, windows];
                let first: Option<Retained<AnyObject>> = msg_send![&*windows?, firstObject];
                first?
            }
        };
        msg_send![&*window, rootViewController]
    }
}

/// SoundCloud giriş görünümünün durumu (motor/arayüz ile paylaşılan kısmı).
#[derive(Default)]
struct ScLogin {
    want_open: bool,
    shown: bool,
    token: Option<String>,
}

static SC: Mutex<ScLogin> = Mutex::new(ScLogin { want_open: false, shown: false, token: None });

thread_local! {
    /// Ekrandaki SoundCloud web görünümü (yalnız ana iş parçacığında yaşar) ve son çerez yoklaması.
    static SC_VIEW: std::cell::RefCell<Option<(Retained<AnyObject>, std::time::Instant)>> = const { std::cell::RefCell::new(None) };
}

/// Arayüz: SoundCloud girişini uygulama içinde aç.
pub fn open_soundcloud_login() {
    SC.lock().unwrap().want_open = true;
    wake();
}

/// Girişten sonra bulunan SoundCloud token'ı (bir kez döner).
pub fn take_soundcloud_token() -> Option<String> {
    SC.lock().unwrap().token.take()
}

/// SoundCloud giriş görünümü açık mı.
pub fn soundcloud_login_active() -> bool {
    let l = SC.lock().unwrap();
    l.want_open || l.shown
}

fn is_soundcloud_domain(d: &str) -> bool {
    let d = d.trim_start_matches('.');
    d == "soundcloud.com" || d.ends_with(".soundcloud.com")
}

/// SoundCloud web görünümünü aç, açıkken saniyede bir çerezlere bak, token bulununca kapat.
///
/// SAFETY: ana iş parçacığından çağrılmalı.
unsafe fn pump_soundcloud(root: &AnyObject, presented: Option<&AnyObject>) {
    let mut l = SC.lock().unwrap();
    unsafe {
        if l.shown && presented.is_none() {
            l.shown = false;
            SC_VIEW.with(|v| v.borrow_mut().take());
        }
        if l.shown && l.token.is_some() {
            let _: () = msg_send![root, dismissViewControllerAnimated: true, completion: None::<&block2::Block<dyn Fn()>>];
            l.shown = false;
            SC_VIEW.with(|v| v.borrow_mut().take());
            return;
        }
        if l.want_open {
            l.want_open = false;
            if presented.is_some() {
                return;
            }
            let web: Retained<AnyObject> = msg_send![class!(WKWebView), new];
            let ns = NSString::from_str("https://soundcloud.com/signin");
            let url: Option<Retained<AnyObject>> = msg_send![class!(NSURL), URLWithString: &*ns];
            let Some(url) = url else { return };
            let req: Retained<AnyObject> = msg_send![class!(NSURLRequest), requestWithURL: &*url];
            let _: Option<Retained<AnyObject>> = msg_send![&*web, loadRequest: &*req];
            let vc: Retained<AnyObject> = msg_send![class!(UIViewController), new];
            let _: () = msg_send![&*vc, setView: &*web];
            let _: () = msg_send![root, presentViewController: &*vc, animated: true, completion: None::<&block2::Block<dyn Fn()>>];
            l.shown = true;
            SC_VIEW.with(|v| *v.borrow_mut() = Some((web, std::time::Instant::now())));
            return;
        }
        if !l.shown {
            return;
        }
    }
    drop(l);
    SC_VIEW.with(|v| {
        let mut v = v.borrow_mut();
        let Some((web, at)) = v.as_mut() else { return };
        if at.elapsed() < std::time::Duration::from_secs(1) {
            return;
        }
        *at = std::time::Instant::now();
        // SAFETY: WebKit nesneleri ana iş parçacığında; tamamlama bloğu da ana iş parçacığında çağrılır.
        unsafe {
            let config: Retained<AnyObject> = msg_send![&**web, configuration];
            let store: Retained<AnyObject> = msg_send![&*config, websiteDataStore];
            let cookies: Retained<AnyObject> = msg_send![&*store, httpCookieStore];
            let done = block2::RcBlock::new(|list: *mut AnyObject| {
                let Some(list) = list.as_ref() else { return };
                let n: usize = msg_send![list, count];
                for i in 0..n {
                    let c: Retained<AnyObject> = msg_send![list, objectAtIndex: i];
                    let name: Retained<NSString> = msg_send![&*c, name];
                    let domain: Retained<NSString> = msg_send![&*c, domain];
                    if name.to_string() == "oauth_token" && is_soundcloud_domain(&domain.to_string()) {
                        let value: Retained<NSString> = msg_send![&*c, value];
                        let value = value.to_string();
                        if !value.is_empty() {
                            SC.lock().unwrap().token = Some(value);
                            wake();
                        }
                    }
                }
            });
            let _: () = msg_send![&*cookies, getAllCookies: &*done];
        }
    });
}

/// Her karede (ana iş parçacığında): bekleyen tarayıcıyı aç, biten girişi kapat, kullanıcının
/// kapattığını fark et.
pub fn pump() {
    let mut l = LOGIN.lock().unwrap();
    // SAFETY: egui çizimi iOS'ta ana iş parçacığında (UIKit olay döngüsü) çalışır.
    unsafe {
        let Some(root) = root_controller() else { return };
        let presented: Option<Retained<AnyObject>> = msg_send![&*root, presentedViewController];
        if !l.shown && l.open.is_none() {
            drop(l);
            pump_soundcloud(&root, presented.as_deref());
            return;
        }
        if l.shown && presented.is_none() {
            // "Bitti"ye basıldı ya da kaydırılarak kapatıldı.
            l.shown = false;
            if !l.close {
                l.cancelled = true;
            }
        }
        if l.close {
            if l.shown {
                let _: () = msg_send![&*root, dismissViewControllerAnimated: true, completion: None::<&block2::Block<dyn Fn()>>];
                l.shown = false;
            }
            l.close = false;
            l.open = None;
            return;
        }
        if let Some(url) = l.open.take() {
            let ns = NSString::from_str(&url);
            let nsurl: Option<Retained<AnyObject>> = msg_send![class!(NSURL), URLWithString: &*ns];
            let Some(nsurl) = nsurl else {
                l.cancelled = true;
                return;
            };
            let alloc: Allocated<AnyObject> = msg_send![class!(SFSafariViewController), alloc];
            let vc: Retained<AnyObject> = msg_send![alloc, initWithURL: &*nsurl];
            if presented.is_some() {
                let _: () = msg_send![&*root, dismissViewControllerAnimated: false, completion: None::<&block2::Block<dyn Fn()>>];
            }
            let _: () = msg_send![&*root, presentViewController: &*vc, animated: true, completion: None::<&block2::Block<dyn Fn()>>];
            l.shown = true;
        }
    }
}
