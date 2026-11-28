//! Sistem bildirimi: parça değişince (varsayılan: yalnız Soundify arkadayken) "Şarkı — sanatçı".
//! macOS'ta Bildirim Merkezi, Windows'ta bildirim (toast). Özel oturumda da gösterilir: yalnız
//! bu bilgisayarda kalır.

use std::sync::Arc;

use super::Snapshot;
use crate::db::Db;

pub struct Notifier {
    db: Arc<Db>,
    always: bool,
}

impl Notifier {
    pub fn new(db: Arc<Db>) -> Self {
        #[cfg(target_os = "macos")]
        {
            // Paketli uygulamanın kimliği: bildirim Soundify simgesiyle gelir.
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| {
                let _ = notify_rust::set_application("com.sar0o.soundify");
            });
        }
        let mut n = Self { db, always: false };
        n.reload();
        n
    }

    pub fn reload(&mut self) {
        self.always = self.db.get("eklenti:bildirim:her_zaman").ok().flatten().as_deref() == Some("1");
    }

    pub fn show(&mut self, s: &Snapshot) {
        let Some(t) = &s.track else { return };
        if !s.playing || (s.focused && !self.always) {
            return;
        }
        #[cfg(any(target_os = "macos", windows))]
        {
            let body = if t.album.is_empty() { t.artist.clone() } else { format!("{} · {}", t.artist, t.album) };
            if let Err(e) = notify_rust::Notification::new().appname("Soundify").summary(&t.title).body(&body).show() {
                log::warn!("bildirim gösterilemedi: {e}");
            }
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        let _ = t;
    }
}
