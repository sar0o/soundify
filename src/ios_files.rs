//! iPhone'da dosya seçici (UIDocumentPickerViewController): Spotify geçmişi gibi dosyaları
//! "Dosyalar"dan seçip içe aktarmak için. Seçilen dosyalar iOS tarafından uygulamanın geçici
//! klasörüne kopyalanır (içe aktarma kipi); yollar `take_picked` ile alınır.
//!
//! UIKit yalnız ana iş parçacığından: `pick_history` arayüz karesinden çağrılır.

use std::path::PathBuf;
use std::sync::Mutex;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{AllocAnyThread, class, define_class, msg_send};
use objc2_foundation::NSString;

/// Seçilip henüz alınmamış dosyalar.
static PICKED: Mutex<Option<Vec<PathBuf>>> = Mutex::new(None);
/// Seçici açıkken temsilcisi (UIKit temsilciyi zayıf tutar; burada yaşatılır).
static DELEGATE: Mutex<Option<SendPtr>> = Mutex::new(None);

#[allow(dead_code)] // yalnız temsilciyi yaşatmak için tutulur
struct SendPtr(Retained<PickerDelegate>);
// SAFETY: yalnız ana iş parçacığında kullanılır; burada yalnız yaşatmak için tutulur.
unsafe impl Send for SendPtr {}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "SoundifyDosyaSecici"]
    struct PickerDelegate;

    unsafe impl NSObjectProtocol for PickerDelegate {}

    impl PickerDelegate {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn did_pick(&self, _picker: &AnyObject, urls: &AnyObject) {
            let mut out = Vec::new();
            unsafe {
                let n: usize = msg_send![urls, count];
                for i in 0..n {
                    let url: Option<Retained<AnyObject>> = msg_send![urls, objectAtIndex: i];
                    let Some(url) = url else { continue };
                    let path: Option<Retained<NSString>> = msg_send![&*url, path];
                    if let Some(p) = path {
                        out.push(PathBuf::from(p.to_string()));
                    }
                }
            }
            *PICKED.lock().unwrap() = Some(out);
            DELEGATE.lock().unwrap().take();
        }

        #[unsafe(method(documentPickerWasCancelled:))]
        fn cancelled(&self, _picker: &AnyObject) {
            DELEGATE.lock().unwrap().take();
        }
    }
);

/// En üstte gösterilen görünüm denetleyicisi (seçici onun üstünde açılır).
///
/// SAFETY: ana iş parçacığından çağrılmalı.
unsafe fn top_controller() -> Option<Retained<AnyObject>> {
    unsafe {
        let app: Option<Retained<AnyObject>> = msg_send![class!(UIApplication), sharedApplication];
        let app = app?;
        let windows: Option<Retained<AnyObject>> = msg_send![&*app, windows];
        let window: Option<Retained<AnyObject>> = msg_send![&*windows?, firstObject];
        let mut vc: Retained<AnyObject> = msg_send![&*window?, rootViewController];
        loop {
            let next: Option<Retained<AnyObject>> = msg_send![&*vc, presentedViewController];
            match next {
                Some(n) => vc = n,
                None => return Some(vc),
            }
        }
    }
}

/// Spotify geçmişi seçicisini aç: JSON dosyaları ya da indirilen zip, birden çok seçilebilir.
pub fn pick_history() {
    if DELEGATE.lock().unwrap().is_some() {
        return;
    }
    unsafe {
        let Some(top) = top_controller() else { return };
        let types: Vec<Retained<NSString>> = ["public.json", "public.zip-archive", "public.text", "public.data"].iter().map(|t| NSString::from_str(t)).collect();
        let refs: Vec<&NSString> = types.iter().map(|t| &**t).collect();
        let arr = objc2_foundation::NSArray::from_slice(&refs);
        let alloc: objc2::rc::Allocated<AnyObject> = msg_send![class!(UIDocumentPickerViewController), alloc];
        // UIDocumentPickerModeImport = 0: dosyalar uygulamanın klasörüne kopyalanır.
        let picker: Option<Retained<AnyObject>> = msg_send![alloc, initWithDocumentTypes: &*arr, inMode: 0isize];
        let Some(picker) = picker else { return };
        let _: () = msg_send![&*picker, setAllowsMultipleSelection: true];
        let delegate: Retained<PickerDelegate> = msg_send![PickerDelegate::alloc(), init];
        let _: () = msg_send![&*picker, setDelegate: &*delegate];
        *DELEGATE.lock().unwrap() = Some(SendPtr(delegate));
        let _: () = msg_send![&*top, presentViewController: &*picker, animated: true, completion: None::<&block2::Block<dyn Fn()>>];
    }
}

/// Seçici kapandıysa seçilen dosyalar (bir kez döner).
pub fn take_picked() -> Option<Vec<PathBuf>> {
    PICKED.lock().unwrap().take()
}
