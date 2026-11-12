//! iPhone'a özgü sistem işleri (UIKit / AVFoundation), Objective-C çağrılarıyla:
//! - Ses oturumu: "çalma" kipi. Varsayılan kip sessiz anahtarında susuyor, ekran kilitlenince
//!   duruyordu.
//! - Pano: UIPasteboard (masaüstündeki `arboard`'un yerine).
//! - Spotify girişi Apple'ın giriş oturumunda (ASWebAuthenticationSession): Safari'ye geçilince iOS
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

#[link(name = "AuthenticationServices", kind = "framework")]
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

/// Ses kesintisi (arama, Siri, başka uygulamanın sesi) bitti ya da ses hizmeti yeniden başladı:
/// arayüz bir sonraki karede ses oturumunu yeniden etkinleştirip çıkışı yeniden açar (yoksa
/// uygulama "çalıyor" görünür ama hiç ses gelmez).
static AUDIO_RESUME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Ses kesintilerini dinle (bir kez, açılışta).
pub fn watch_audio_interruptions() {
    // SAFETY: NSNotificationCenter'a ana kuyrukta çalışan bir blok eklenir; blok yalnız
    // bildirimin userInfo'sunu okur ve bir bayrak kurar. Gözlemci uygulama ömrünce yaşar.
    unsafe {
        let Some(center): Option<Retained<AnyObject>> = msg_send![class!(NSNotificationCenter), defaultCenter] else { return };
        let Some(queue): Option<Retained<AnyObject>> = msg_send![class!(NSOperationQueue), mainQueue] else { return };
        let interruption = block2::RcBlock::new(|note: *mut AnyObject| {
            let Some(note) = note.as_ref() else { return };
            let info: Option<Retained<AnyObject>> = msg_send![note, userInfo];
            let key = NSString::from_str("AVAudioSessionInterruptionTypeKey");
            let kind: usize = match info {
                Some(i) => {
                    let v: Option<Retained<AnyObject>> = msg_send![&*i, objectForKey: &*key];
                    v.map(|n| msg_send![&*n, unsignedIntegerValue]).unwrap_or(0)
                }
                None => 0,
            };
            // 1 = başladı, 0 = bitti.
            log::info!("ses kesintisi {}", if kind == 1 { "başladı" } else { "bitti" });
            if kind == 0 {
                AUDIO_RESUME.store(true, std::sync::atomic::Ordering::Release);
                wake();
            }
        });
        let reset = block2::RcBlock::new(|_note: *mut AnyObject| {
            log::info!("ses hizmeti yeniden başladı");
            AUDIO_RESUME.store(true, std::sync::atomic::Ordering::Release);
            wake();
        });
        for (name, block) in [("AVAudioSessionInterruptionNotification", &interruption), ("AVAudioSessionMediaServicesWereResetNotification", &reset)] {
            let name = NSString::from_str(name);
            let obs: Option<Retained<AnyObject>> = msg_send![&*center, addObserverForName: &*name, object: std::ptr::null::<AnyObject>(), queue: &*queue, usingBlock: &**block];
            std::mem::forget(obs);
        }
        std::mem::forget(interruption);
        std::mem::forget(reset);
    }
}

/// Kesinti bittiyse (bir kez) true: ses oturumu yeniden etkinleştirildi, çıkış yeniden açılmalı.
pub fn take_audio_resume() -> bool {
    if AUDIO_RESUME.swap(false, std::sync::atomic::Ordering::AcqRel) {
        setup_audio_session();
        true
    } else {
        false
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
    log::info!("Spotify girişi uygulama içi tarayıcıda açılıyor");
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
    /// Ekrandaki SoundCloud web görünümü (yalnız ana iş parçacığında yaşar) ve çerez yoklama zamanlayıcısı.
    static SC_VIEW: std::cell::RefCell<Option<(Retained<AnyObject>, Retained<AnyObject>, Retained<AnyObject>, std::time::Instant)>> = const { std::cell::RefCell::new(None) };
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
        let gone = SC_VIEW.with(|v| v.borrow().as_ref().is_some_and(|(_, vc, _, at)| dismissed(vc, *at)));
        if l.shown && gone {
            // Kullanıcı kaydırarak kapattı.
            log::info!("SoundCloud giriş sayfası kapatıldı");
            l.shown = false;
            stop_sc_timer();
        }
        if l.shown && l.token.is_some() {
            let _: () = msg_send![root, dismissViewControllerAnimated: true, completion: None::<&block2::Block<dyn Fn()>>];
            l.shown = false;
            stop_sc_timer();
            return;
        }
        if l.want_open {
            l.want_open = false;
            if presented.is_some() {
                return;
            }
            let web: Retained<AnyObject> = msg_send![class!(WKWebView), new];
            // Gömülü web görünümü kendini Safari olarak tanıtmazsa giriş sayfaları "desteklenmeyen
            // tarayıcı" diye takılıyor.
            let ua = NSString::from_str("Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1");
            let _: () = msg_send![&*web, setCustomUserAgent: &*ua];
            let ns = NSString::from_str("https://soundcloud.com/signin");
            let url: Option<Retained<AnyObject>> = msg_send![class!(NSURL), URLWithString: &*ns];
            let Some(url) = url else { return };
            let req: Retained<AnyObject> = msg_send![class!(NSURLRequest), requestWithURL: &*url];
            let _: Option<Retained<AnyObject>> = msg_send![&*web, loadRequest: &*req];
            let vc: Retained<AnyObject> = msg_send![class!(UIViewController), new];
            let _: () = msg_send![&*vc, setView: &*web];
            let vc2 = vc.clone();
            let _: () = msg_send![root, presentViewController: &*vc, animated: true, completion: None::<&block2::Block<dyn Fn()>>];
            log::info!("SoundCloud giriş sayfası gösterildi");
            l.shown = true;
            // Çerez yoklaması sistem zamanlayıcısında: giriş sayfası açıkken arkadaki egui
            // çizilmeyebiliyor (her karede yoklama hiç çalışmıyordu).
            let poll_web = web.clone();
            let tick = block2::RcBlock::new(move |_timer: *mut AnyObject| {
                poll_sc_cookies(&poll_web);
            });
            let timer: Retained<AnyObject> = msg_send![class!(NSTimer), scheduledTimerWithTimeInterval: 1.0f64, repeats: true, block: &*tick];
            SC_VIEW.with(|v| *v.borrow_mut() = Some((web, vc2, timer, std::time::Instant::now())));
        }
    }
}

/// SoundCloud giriş zamanlayıcısını durdur, web görünümünü bırak.
fn stop_sc_timer() {
    SC_VIEW.with(|v| {
        if let Some((_, _, timer, _)) = v.borrow_mut().take() {
            // SAFETY: ana iş parçacığı.
            unsafe {
                let _: () = msg_send![&*timer, invalidate];
            }
        }
    });
}

/// Web görünümünün çerezlerinde SoundCloud oturum token'ı (`oauth_token`) var mı.
fn poll_sc_cookies(web: &AnyObject) {
    // SAFETY: WebKit nesneleri ana iş parçacığında; tamamlama bloğu da ana iş parçacığında çağrılır.
    unsafe {
        let config: Retained<AnyObject> = msg_send![web, configuration];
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
                        let mut sc = SC.lock().unwrap();
                        let first = sc.token.is_none() && sc.shown;
                        if first {
                            log::info!("SoundCloud oturum çerezi alındı");
                            sc.token = Some(value);
                            sc.shown = false;
                        }
                        drop(sc);
                        if first {
                            // Sayfa burada kapanır (arkadaki egui o sırada çizilmiyor olabilir).
                            stop_sc_timer();
                            if let Some(root) = root_controller() {
                                let _: () = msg_send![&*root, dismissViewControllerAnimated: true, completion: None::<&block2::Block<dyn Fn()>>];
                            }
                        }
                        wake();
                        return;
                    }
                }
            }
        });
        let _: () = msg_send![&*cookies, getAllCookies: &*done];
    }
}



/// Sunulan sayfa kullanıcı tarafından kapatıldı mı. Sunuştan hemen sonra iOS sayfayı henüz
/// pencereye koymamış olabilir (eskiden ilk karede "kapatıldı" sanılıp giriş iptal ediliyordu):
/// ilk 1,5 sn kapatılmış sayılmaz.
unsafe fn dismissed(vc: &AnyObject, since: std::time::Instant) -> bool {
    if since.elapsed() < std::time::Duration::from_millis(1500) {
        return false;
    }
    unsafe {
        let presenting: Option<Retained<AnyObject>> = msg_send![vc, presentingViewController];
        let view: Retained<AnyObject> = msg_send![vc, view];
        let window: Option<Retained<AnyObject>> = msg_send![&*view, window];
        presenting.is_none() && window.is_none()
    }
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
        if l.close {
            let was_shown = l.shown;
            l.shown = false;
            l.close = false;
            l.open = None;
            drop(l);
            if was_shown {
                // Kod alındı: giriş sayfası (kendisi yönlenip kapanmadıysa) kapatılır. Kilit
                // bırakıldı: iptal tamamlama bloğunu hemen çağırabilir.
                if let Some(s) = AUTH.with(|a| a.borrow_mut().take()) {
                    let _: () = msg_send![&*s, cancel];
                }
            }
            return;
        }
        if let Some(url) = l.open.take() {
            drop(l);
            if !start_auth_session(&url) {
                let mut l = LOGIN.lock().unwrap();
                l.cancelled = true;
                return;
            }
            LOGIN.lock().unwrap().shown = true;
        }
    }
}

/// Spotify girişinin dönüşü: yerel sunucu kodu alınca bu adrese yönlendirir, Apple'ın giriş
/// oturumu (ASWebAuthenticationSession) bu şemayı görünce kendiliğinden kapanır.
pub const AUTH_SCHEME: &str = "soundify-giris";

thread_local! {
    /// Süren giriş oturumu (biter ya da iptal edilene dek tutulmalı).
    static AUTH: std::cell::RefCell<Option<Retained<AnyObject>>> = const { std::cell::RefCell::new(None) };
    /// Giriş sayfasının hangi pencerede açılacağını söyleyen nesne.
    static ANCHOR: std::cell::RefCell<Option<Retained<AnyObject>>> = const { std::cell::RefCell::new(None) };
}

/// `ASWebAuthenticationPresentationContextProviding`: giriş sayfası uygulamanın penceresinde.
fn anchor_object() -> Option<Retained<AnyObject>> {
    use objc2::runtime::{AnyClass, AnyProtocol, ClassBuilder, NSObject, Sel};
    use objc2::{ClassType, sel};
    extern "C-unwind" fn anchor(_this: &AnyObject, _cmd: Sel, _session: *mut AnyObject) -> *mut AnyObject {
        // SAFETY: UIKit bu yöntemi ana iş parçacığında çağırır.
        unsafe {
            let app: Option<Retained<AnyObject>> = msg_send![class!(UIApplication), sharedApplication];
            let Some(app) = app else { return std::ptr::null_mut() };
            let key: Option<Retained<AnyObject>> = msg_send![&*app, keyWindow];
            let w = match key {
                Some(w) => Some(w),
                None => {
                    let windows: Option<Retained<AnyObject>> = msg_send![&*app, windows];
                    windows.and_then(|ws| msg_send![&*ws, firstObject])
                }
            };
            w.map(Retained::autorelease_return).unwrap_or(std::ptr::null_mut())
        }
    }
    let cls: &'static AnyClass = match AnyClass::get(c"SoundifyGirisCapasi") {
        Some(c) => c,
        None => {
            let mut b = ClassBuilder::new(c"SoundifyGirisCapasi", NSObject::class())?;
            if let Some(p) = AnyProtocol::get(c"ASWebAuthenticationPresentationContextProviding") {
                b.add_protocol(p);
            }
            // SAFETY: imza Objective-C yöntemiyle aynı (nesne, seçici, oturum) -> pencere.
            unsafe {
                b.add_method(sel!(presentationAnchorForWebAuthenticationSession:), anchor as extern "C-unwind" fn(_, _, _) -> _);
            }
            b.register()
        }
    };
    // SAFETY: NSObject alt sınıfı, argümansız new.
    unsafe { msg_send![cls, new] }
}

/// Giriş oturumunu başlat (ana iş parçacığında). Kullanıcı vazgeçerse ya da oturum açılamazsa
/// motordaki bekleyiş iptal edilir.
unsafe fn start_auth_session(url: &str) -> bool {
    unsafe {
        let ns = NSString::from_str(url);
        let nsurl: Option<Retained<AnyObject>> = msg_send![class!(NSURL), URLWithString: &*ns];
        let Some(nsurl) = nsurl else { return false };
        let Some(anchor) = anchor_object() else {
            log::warn!("giriş penceresi sınıfı kurulamadı");
            return false;
        };
        let done = block2::RcBlock::new(|callback: *mut AnyObject, error: *mut AnyObject| {
            AUTH.with(|a| a.borrow_mut().take());
            let mut l = LOGIN.lock().unwrap();
            l.shown = false;
            if let Some(err) = error.as_ref() {
                let code: isize = msg_send![err, code];
                let desc: Retained<NSString> = msg_send![err, localizedDescription];
                log::info!("Spotify giriş oturumu kapandı (kod {code}: {desc})");
                // Kod alınmadan kapandı (vazgeçildi): motordaki bekleyiş biter.
                if !l.close {
                    l.cancelled = true;
                }
            } else if !callback.is_null() {
                log::info!("Spotify giriş oturumu tamamlandı");
            }
            drop(l);
            wake();
        });
        let scheme = NSString::from_str(AUTH_SCHEME);
        let alloc: Allocated<AnyObject> = msg_send![class!(ASWebAuthenticationSession), alloc];
        let session: Retained<AnyObject> = msg_send![alloc, initWithURL: &*nsurl, callbackURLScheme: &*scheme, completionHandler: &*done];
        let _: () = msg_send![&*session, setPresentationContextProvider: &*anchor];
        // Safari'deki Spotify oturumu kullanılsın (açıksa tek dokunuşla izin).
        let _: () = msg_send![&*session, setPrefersEphemeralWebBrowserSession: false];
        let ok: bool = msg_send![&*session, start];
        log::info!("Spotify giriş oturumu {}", if ok { "başladı" } else { "başlatılamadı" });
        if ok {
            AUTH.with(|a| *a.borrow_mut() = Some(session));
            ANCHOR.with(|a| *a.borrow_mut() = Some(anchor));
        }
        ok
    }
}

// ---------------------------------------------------------------- tanı

/// Tanı kipi (`SOUNDIFY_TANI=1` ile açılınca): açılıştan 4 sn sonra ve her dokunuştan sonra
/// ekran görüntüsü (`Documents/tani.png`) ve ölçüler (`Documents/tani.txt`: UIKit ekranı,
/// pencere, görünüm ve Metal katmanı; egui'nin alanı ve ölçeği; son dokunuşlar) yazılır.
/// Cihazdan `xcrun devicectl device copy from --domain-type appDataContainer` ile alınır.
pub fn diag(ctx: &egui::Context) {
    use std::cell::RefCell;
    use std::fmt::Write;
    if std::env::var_os("SOUNDIFY_TANI").is_none() {
        return;
    }
    thread_local! {
        static ST: RefCell<(Vec<String>, f64, bool)> = const { RefCell::new((Vec::new(), 4.0, false)) };
    }
    let now = ctx.input(|i| i.time);
    let (events, safe, vp) = ctx.input(|i| {
        let ev: Vec<String> = i
            .events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Touch { phase, pos, .. } => Some(format!("{now:.2} touch {phase:?} {:.1},{:.1}", pos.x, pos.y)),
                egui::Event::PointerButton { pos, pressed, button, .. } => Some(format!("{now:.2} pointer {button:?} {} {:.1},{:.1}", if *pressed { "down" } else { "up" }, pos.x, pos.y)),
                _ => None,
            })
            .collect();
        (ev, i.safe_area_insets().0, format!("{:?}", i.viewport()))
    });
    let shoot = ST.with(|s| {
        let mut s = s.borrow_mut();
        let released = events.iter().any(|e| e.contains("up") || e.contains("End"));
        s.0.extend(events);
        let n = s.0.len();
        if n > 40 {
            s.0.drain(..n - 40);
        }
        if released {
            s.1 = now + 0.8;
        }
        if now >= s.1 && !s.2 {
            s.2 = true;
            true
        } else {
            false
        }
    });
    ctx.request_repaint_after(std::time::Duration::from_millis(300));
    if !shoot {
        return;
    }
    let mut txt = String::new();
    let _ = writeln!(txt, "egui content_rect {:?}", ctx.content_rect());
    let _ = writeln!(txt, "egui ppp {} native {:?} zoom {}", ctx.pixels_per_point(), ctx.native_pixels_per_point(), ctx.zoom_factor());
    let _ = writeln!(txt, "safe {safe:?}");
    let _ = writeln!(txt, "viewport {vp}");
    // SAFETY: ana iş parçacığı (egui çizimi UIKit döngüsünde).
    unsafe {
        use objc2_foundation::{NSRect, NSSize};
        let screen: Retained<AnyObject> = msg_send![class!(UIScreen), mainScreen];
        let b: NSRect = msg_send![&*screen, bounds];
        let nb: NSRect = msg_send![&*screen, nativeBounds];
        let sc: f64 = msg_send![&*screen, scale];
        let ns: f64 = msg_send![&*screen, nativeScale];
        let _ = writeln!(txt, "UIScreen bounds {b:?} native {nb:?} scale {sc} nativeScale {ns}");
        if let Some(root) = root_controller() {
            let view: Retained<AnyObject> = msg_send![&*root, view];
            let vb: NSRect = msg_send![&*view, bounds];
            let vf: NSRect = msg_send![&*view, frame];
            let csf: f64 = msg_send![&*view, contentScaleFactor];
            let _ = writeln!(txt, "root view frame {vf:?} bounds {vb:?} contentScale {csf}");
            let presented: Option<Retained<AnyObject>> = msg_send![&*root, presentedViewController];
            if let Some(p) = presented {
                let pc: Retained<AnyObject> = msg_send![&*p, class];
                let pn: Retained<NSString> = msg_send![&*pc, description];
                let _ = writeln!(txt, "presented {pn}");
            }
            let cls: Retained<AnyObject> = msg_send![&*view, class];
            let cname: Retained<NSString> = msg_send![&*cls, description];
            let _ = writeln!(txt, "root view class {cname}");
            let subviews: Retained<AnyObject> = msg_send![&*view, subviews];
            let n: usize = msg_send![&*subviews, count];
            for k in 0..n {
                let sv: Retained<AnyObject> = msg_send![&*subviews, objectAtIndex: k];
                let f: NSRect = msg_send![&*sv, frame];
                let c: f64 = msg_send![&*sv, contentScaleFactor];
                let _ = writeln!(txt, "  subview {k} frame {f:?} contentScale {c}");
            }
            let layer: Retained<AnyObject> = msg_send![&*view, layer];
            let lf: NSRect = msg_send![&*layer, frame];
            let lcs: f64 = msg_send![&*layer, contentsScale];
            let _ = writeln!(txt, "layer frame {lf:?} contentsScale {lcs}");
            let subs: Option<Retained<AnyObject>> = msg_send![&*layer, sublayers];
            if let Some(subs) = subs {
                let n: usize = msg_send![&*subs, count];
                for k in 0..n {
                    let l: Retained<AnyObject> = msg_send![&*subs, objectAtIndex: k];
                    let f: NSRect = msg_send![&*l, frame];
                    let c: f64 = msg_send![&*l, contentsScale];
                    let is_metal: bool = msg_send![&*l, isKindOfClass: class!(CAMetalLayer)];
                    let ds = if is_metal {
                        let d: NSSize = msg_send![&*l, drawableSize];
                        format!(" drawable {d:?}")
                    } else {
                        String::new()
                    };
                    let _ = writeln!(txt, "  sublayer {k} metal={is_metal} frame {f:?} contentsScale {c}{ds}");
                }
            }
        }
    }
    ST.with(|s| {
        txt.push_str("events:\n");
        for e in &s.borrow().0 {
            txt.push_str(e);
            txt.push('\n');
        }
    });
    let dir = std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Documents");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("tani.txt"), &txt);
    let d2 = dir.clone();
    ctx.request_screenshot(move |img| {
        let [w, h] = img.size;
        let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
        let _ = image::save_buffer(d2.join("tani.png"), &bytes, w as u32, h as u32, image::ExtendedColorType::Rgba8);
    });
    ST.with(|s| s.borrow_mut().2 = false);
    ST.with(|s| s.borrow_mut().1 = f64::INFINITY);
}

/// Dokunsal geri bildirim (Taptic Engine): 0 hafif (sekme), 1 orta (çal/duraklat, beğen),
/// 2 seçim değişimi. Ana iş parçacığından çağrılır (egui çizimi orada).
pub fn haptic(kind: u8) {
    // SAFETY: UIKit ana iş parçacığında; üreteç kısa ömürlü.
    unsafe {
        if kind == 2 {
            let g: Retained<AnyObject> = msg_send![class!(UISelectionFeedbackGenerator), new];
            let _: () = msg_send![&*g, selectionChanged];
            return;
        }
        let alloc: Allocated<AnyObject> = msg_send![class!(UIImpactFeedbackGenerator), alloc];
        let g: Retained<AnyObject> = msg_send![alloc, initWithStyle: if kind == 0 { 0isize } else { 1isize }];
        let _: () = msg_send![&*g, impactOccurred];
    }
}
