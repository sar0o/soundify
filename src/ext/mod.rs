//! Eklentiler: Soundify'ın içinde gelen, Ayarlar → Eklentiler'den tek tek açılıp kapanan
//! modüller. Dışarıdan kod yüklenmez.
//!
//! Arayüz her karede çalanın özetini (`Snapshot`) `Hub::update`'e verir; değişiklik olunca
//! olay arka plandaki tek eklenti iş parçacığına gider (ağ işleri arayüzü bekletmez). Kapalı
//! eklenti hiç kurulmaz: bağlantı, iş parçacığı, bellek yok.
//!
//! Arayüz tarafındaki eklentiler (komut paleti, masaüstü söz penceresi, genel kısayollar) `ui`
//! içinde; burada yalnız açık/kapalı durumları okunur.

pub mod discord;
pub mod lastfm;
pub mod md5;
pub mod notify;
pub mod obs;

use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use crate::db::Db;

/// Eklenti kimlikleri (kv `eklenti:<id>` = "1" açık).
pub const DISCORD: &str = "discord";
pub const LASTFM: &str = "lastfm";
pub const NOTIFY: &str = "bildirim";
pub const OBS: &str = "yayinci";
pub const LYRICS_WINDOW: &str = "soz_penceresi";
pub const PALETTE: &str = "komut_paleti";
pub const HOTKEYS: &str = "genel_kisayol";

/// Ayarlar'daki sıra.
pub const ALL: [&str; 7] = [DISCORD, LASTFM, NOTIFY, LYRICS_WINDOW, PALETTE, HOTKEYS, OBS];

/// Varsayılanı açık olanlar (yan etkisi olmayan arayüz eklentileri).
pub fn default_on(id: &str) -> bool {
    id == PALETTE
}

pub fn enabled(db: &Db, id: &str) -> bool {
    match db.get(&format!("eklenti:{id}")).ok().flatten().as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => default_on(id),
    }
}

/// Çalanın özeti (eklentilerin ihtiyacı kadar).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TrackInfo {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art: Option<String>,
    /// Parçanın servisteki sayfası (Discord düğmesi).
    pub url: Option<String>,
    pub source: &'static str,
    pub duration_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Snapshot {
    pub track: Option<TrackInfo>,
    pub playing: bool,
    pub pos_ms: u64,
    /// Özel oturum: hiçbir yere bildirilmez (Discord gizlenir, scrobble yok).
    pub private: bool,
    /// Pencere odakta (bildirim yalnız arkadayken).
    pub focused: bool,
}

#[derive(Debug)]
pub enum Event {
    /// Çalan değişti, duraklatıldı/sürdü ya da atlandı.
    Now(Snapshot, Instant),
    /// Eklentilerin açık/kapalı durumu ya da ayarları değişti.
    Reconfigure,
    Quit,
}

/// Bir eklentinin durumu (Ayarlar'da gösterilir).
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Status {
    #[default]
    Off,
    Working,
    Ok(String),
    Error(String),
}

pub type Statuses = Arc<Mutex<std::collections::HashMap<&'static str, Status>>>;

/// Arayüz tarafı: son özet ve olay kanalı.
pub struct Hub {
    tx: mpsc::Sender<Event>,
    last: Snapshot,
    pub statuses: Statuses,
    /// Yayıncı kartının okuduğu son özet.
    pub shared: Arc<Mutex<Snapshot>>,
}

impl Hub {
    pub fn start(db: Arc<Db>, rt: tokio::runtime::Handle) -> Self {
        let (tx, rx) = mpsc::channel();
        let statuses: Statuses = Arc::default();
        let shared: Arc<Mutex<Snapshot>> = Arc::default();
        let (st, sh) = (statuses.clone(), shared.clone());
        std::thread::Builder::new()
            .name("eklentiler".into())
            .spawn(move || run(rx, db, rt, st, sh))
            .expect("eklenti iş parçacığı");
        let _ = tx.send(Event::Reconfigure);
        Self { tx, last: Snapshot::default(), statuses, shared }
    }

    /// Her kare: özet değiştiyse (parça, çalma durumu, 2 sn'den büyük atlama) olay gönder.
    pub fn update(&mut self, s: Snapshot) {
        let same_track = self.last.track.as_ref().map(|t| &t.key) == s.track.as_ref().map(|t| &t.key);
        let jumped = same_track && s.playing && (s.pos_ms as i64 - self.last.pos_ms as i64).abs() > 2500;
        let changed = !same_track || self.last.playing != s.playing || self.last.private != s.private || jumped;
        // Konum her karede değişir; atlama algısı için son konum tutulur.
        let mut s = s;
        if !changed {
            self.last.pos_ms = s.pos_ms;
            self.last.focused = s.focused;
            *self.shared.lock().unwrap() = self.last.clone();
            return;
        }
        std::mem::swap(&mut self.last, &mut s);
        *self.shared.lock().unwrap() = self.last.clone();
        let _ = self.tx.send(Event::Now(self.last.clone(), Instant::now()));
    }

    /// Başka iş parçacığından "ayarlar değişti" demek için (Last.fm onayı bitince).
    pub fn reconfigure_handle(&self) -> impl Fn() + Send + 'static {
        let tx = self.tx.clone();
        move || {
            let _ = tx.send(Event::Reconfigure);
        }
    }

    pub fn reconfigure(&self) {
        let _ = self.tx.send(Event::Reconfigure);
    }

    pub fn status(&self, id: &str) -> Status {
        self.statuses.lock().unwrap().get(id).cloned().unwrap_or_default()
    }
}

impl Drop for Hub {
    fn drop(&mut self) {
        let _ = self.tx.send(Event::Quit);
    }
}

fn set_status(st: &Statuses, id: &'static str, s: Status) {
    st.lock().unwrap().insert(id, s);
}

/// Eklenti iş parçacığı: açık olanları kurar, olayları dağıtır, zamanlı işleri (scrobble,
/// yeniden bağlanma) yürütür.
fn run(rx: mpsc::Receiver<Event>, db: Arc<Db>, rt: tokio::runtime::Handle, st: Statuses, shared: Arc<Mutex<Snapshot>>) {
    let mut discord: Option<discord::Presence> = None;
    let mut lastfm: Option<lastfm::Scrobbler> = None;
    let mut notifier: Option<notify::Notifier> = None;
    let mut obs: Option<obs::Server> = None;
    let mut now = Snapshot::default();
    loop {
        let ev = rx.recv_timeout(Duration::from_secs(5));
        match ev {
            Ok(Event::Quit) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                if let Some(d) = &mut discord {
                    d.clear();
                }
                if let Some(l) = &mut lastfm {
                    l.flush(&now, Instant::now());
                }
                return;
            }
            Ok(Event::Reconfigure) => {
                let on = |id| enabled(&db, id);
                discord = if on(DISCORD) {
                    discord.or_else(|| Some(discord::Presence::new(db.clone(), st.clone())))
                } else {
                    if let Some(mut d) = discord.take() {
                        d.clear();
                    }
                    set_status(&st, DISCORD, Status::Off);
                    None
                };
                if let Some(d) = &mut discord {
                    d.reload();
                }
                lastfm = if on(LASTFM) {
                    lastfm.or_else(|| Some(lastfm::Scrobbler::new(db.clone(), rt.clone(), st.clone())))
                } else {
                    set_status(&st, LASTFM, Status::Off);
                    None
                };
                if let Some(l) = &mut lastfm {
                    l.reload();
                }
                notifier = if on(NOTIFY) {
                    set_status(&st, NOTIFY, Status::Ok(String::new()));
                    Some(notifier.unwrap_or_else(|| notify::Notifier::new(db.clone())))
                } else {
                    set_status(&st, NOTIFY, Status::Off);
                    None
                };
                if let Some(n) = &mut notifier {
                    n.reload();
                }
                obs = if on(OBS) {
                    obs.or_else(|| obs::Server::start(shared.clone(), st.clone()))
                } else {
                    set_status(&st, OBS, Status::Off);
                    None
                };
                if let Some(d) = &mut discord {
                    d.show(&now);
                }
            }
            Ok(Event::Now(s, at)) => {
                if let Some(l) = &mut lastfm {
                    l.on_now(&now, &s, at);
                }
                let changed_track = now.track.as_ref().map(|t| &t.key) != s.track.as_ref().map(|t| &t.key);
                now = s;
                if let Some(d) = &mut discord {
                    d.show(&now);
                }
                if changed_track && let Some(n) = &mut notifier {
                    n.show(&now);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        // Zamanlı işler: Discord kopmuşsa yeniden bağlan, Last.fm kuyruğunu gönder.
        if let Some(d) = &mut discord {
            d.tick(&now);
        }
        if let Some(l) = &mut lastfm {
            l.tick(&now, Instant::now());
        }
    }
}
