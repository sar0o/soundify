//! Discord durumu: "Dinliyor: şarkı — sanatçı", kapak, geçen süre ve "Spotify'da aç" düğmesi.
//!
//! Discord istemcisinin yerel IPC'si (macOS/Linux'ta `$TMPDIR/discord-ipc-N` Unix soketi,
//! Windows'ta `\\.\pipe\discord-ipc-N` adlandırılmış borusu) üzerinden; çerçeve: 4 bayt işlem
//! kodu + 4 bayt uzunluk (küçük sonlu) + JSON. Önce el sıkışma (kod 0, uygulama kimliğiyle),
//! sonra `SET_ACTIVITY` komutları (kod 1). Discord kapalıysa 15 sn'de bir yeniden denenir.
//!
//! Uygulama kimliği Discord Developer Portal'daki "Soundify" uygulamasınınki: derlemede
//! `SOUNDIFY_DISCORD_ID` ya da Ayarlar → Eklentiler'den (kv `eklenti:discord:kimlik`).

use std::io::{Read, Write};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{DISCORD, Snapshot, Status, Statuses, set_status};
use crate::db::Db;

const BUILTIN_ID: Option<&str> = option_env!("SOUNDIFY_DISCORD_ID");
const RETRY: Duration = Duration::from_secs(15);

#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Stream = std::fs::File;

pub fn client_id(db: &Db) -> Option<String> {
    db.get("eklenti:discord:kimlik").ok().flatten().filter(|s| !s.trim().is_empty()).map(|s| s.trim().to_string()).or_else(|| BUILTIN_ID.map(str::to_string))
}

pub struct Presence {
    db: Arc<Db>,
    st: Statuses,
    id: Option<String>,
    conn: Option<Stream>,
    last_try: Option<Instant>,
    /// Gösterilen: (parça anahtarı, çalıyor mu, başlangıç sn) — aynıysa yeniden gönderilmez.
    shown: Option<(String, bool, i64)>,
    nonce: u64,
}

fn frame(op: u32, body: &serde_json::Value) -> Vec<u8> {
    let json = body.to_string();
    let mut out = Vec::with_capacity(8 + json.len());
    out.extend_from_slice(&op.to_le_bytes());
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(json.as_bytes());
    out
}

fn read_frame(s: &mut Stream) -> std::io::Result<(u32, serde_json::Value)> {
    let mut head = [0u8; 8];
    s.read_exact(&mut head)?;
    let op = u32::from_le_bytes(head[..4].try_into().unwrap());
    let len = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
    if len > 1 << 20 {
        return Err(std::io::Error::other("çok büyük çerçeve"));
    }
    let mut body = vec![0u8; len];
    s.read_exact(&mut body)?;
    Ok((op, serde_json::from_slice(&body).unwrap_or_default()))
}

/// Olası IPC adresleri.
fn candidates() -> Vec<std::path::PathBuf> {
    #[cfg(unix)]
    {
        let mut dirs: Vec<std::path::PathBuf> = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].iter().filter_map(|v| std::env::var_os(v)).map(Into::into).collect();
        dirs.push("/tmp".into());
        dirs.iter().flat_map(|d| (0..10).map(move |i| d.join(format!("discord-ipc-{i}")))).collect()
    }
    #[cfg(windows)]
    {
        (0..10).map(|i| std::path::PathBuf::from(format!(r"\\.\pipe\discord-ipc-{i}"))).collect()
    }
}

fn open(path: &std::path::Path) -> std::io::Result<Stream> {
    #[cfg(unix)]
    {
        let s = Stream::connect(path)?;
        s.set_read_timeout(Some(Duration::from_secs(3)))?;
        s.set_write_timeout(Some(Duration::from_secs(3)))?;
        Ok(s)
    }
    #[cfg(windows)]
    {
        std::fs::OpenOptions::new().read(true).write(true).open(path)
    }
}

/// El sıkış: kod 0 ve kimlik; Discord "READY" ile yanıtlar. Dönen: bağlı kullanıcının adı.
pub(crate) fn handshake(s: &mut Stream, id: &str) -> std::io::Result<String> {
    s.write_all(&frame(0, &serde_json::json!({ "v": 1, "client_id": id })))?;
    let (op, v) = read_frame(s)?;
    if op == 2 || v.get("evt").and_then(|e| e.as_str()) == Some("ERROR") {
        let msg = v.get("message").or_else(|| v.pointer("/data/message")).and_then(|m| m.as_str()).unwrap_or("reddedildi");
        return Err(std::io::Error::other(msg.to_string()));
    }
    Ok(v.pointer("/data/user/global_name").or_else(|| v.pointer("/data/user/username")).and_then(|u| u.as_str()).unwrap_or("").to_string())
}

/// Etkinlik gövdesi (None: temizle).
pub(crate) fn activity(s: &Snapshot, start_s: i64) -> serde_json::Value {
    let Some(t) = s.track.as_ref().filter(|_| s.playing && !s.private) else { return serde_json::Value::Null };
    let clip = |x: &str| -> String {
        let x = if x.chars().count() < 2 { format!("{x}  ") } else { x.to_string() };
        x.chars().take(127).collect()
    };
    let mut a = serde_json::json!({
        "type": 2,
        "details": clip(&t.title),
        "state": clip(&t.artist),
        "assets": {
            "large_image": t.art.clone().filter(|u| u.starts_with("https://")).unwrap_or_else(|| "soundify".into()),
            "large_text": clip(if t.album.is_empty() { &t.title } else { &t.album }),
            "small_image": "soundify",
            "small_text": "Soundify",
        },
        "timestamps": { "start": start_s * 1000 },
    });
    if t.duration_ms > 0 {
        a["timestamps"]["end"] = serde_json::json!(start_s * 1000 + t.duration_ms as i64);
    }
    if let Some(u) = t.url.as_ref().filter(|u| u.starts_with("https://")) {
        let label = match t.source {
            "spotify" => "Spotify'da aç",
            "soundcloud" => "SoundCloud'da aç",
            _ => "Aç",
        };
        a["buttons"] = serde_json::json!([{ "label": label, "url": u }]);
    }
    a
}

impl Presence {
    pub fn new(db: Arc<Db>, st: Statuses) -> Self {
        let mut p = Self { db, st, id: None, conn: None, last_try: None, shown: None, nonce: 0 };
        p.reload();
        p
    }

    pub fn reload(&mut self) {
        let id = client_id(&self.db);
        if id != self.id {
            self.id = id;
            self.conn = None;
            self.last_try = None;
            self.shown = None;
        }
        if self.id.is_none() {
            set_status(&self.st, DISCORD, Status::Error(t!("eklenti.discord_kimlik_yok").into()));
        }
    }

    fn connect(&mut self) -> bool {
        if self.conn.is_some() {
            return true;
        }
        let Some(id) = self.id.clone() else { return false };
        if self.last_try.is_some_and(|t| t.elapsed() < RETRY) {
            return false;
        }
        self.last_try = Some(Instant::now());
        set_status(&self.st, DISCORD, Status::Working);
        for p in candidates() {
            let Ok(mut s) = open(&p) else { continue };
            match handshake(&mut s, &id) {
                Ok(user) => {
                    log::info!("Discord bağlandı ({})", p.display());
                    set_status(&self.st, DISCORD, Status::Ok(user));
                    self.conn = Some(s);
                    self.shown = None;
                    return true;
                }
                Err(e) => {
                    log::warn!("Discord el sıkışma: {e}");
                    set_status(&self.st, DISCORD, Status::Error(e.to_string()));
                    return false;
                }
            }
        }
        set_status(&self.st, DISCORD, Status::Error(t!("eklenti.discord_kapali").into()));
        false
    }

    fn send(&mut self, act: serde_json::Value) {
        self.nonce += 1;
        let body = serde_json::json!({ "cmd": "SET_ACTIVITY", "args": { "pid": std::process::id(), "activity": act }, "nonce": self.nonce.to_string() });
        let ok = self.conn.as_mut().is_some_and(|c| c.write_all(&frame(1, &body)).is_ok() && read_frame(c).is_ok());
        if !ok {
            self.conn = None;
            self.shown = None;
        }
    }

    /// Çalan değişti: Discord'a bildir (aynıysa gönderilmez).
    pub fn show(&mut self, s: &Snapshot) {
        let now_s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let start = now_s - (s.pos_ms / 1000) as i64;
        let key = s.track.as_ref().filter(|_| !s.private).map(|t| t.key.clone()).unwrap_or_default();
        let want = (key, s.playing && !s.private, start);
        // Aynı parça, aynı durum ve başlangıç 3 sn'den az kaymışsa dokunma.
        if let Some((k, p, st)) = &self.shown
            && *k == want.0
            && *p == want.1
            && (st - want.2).abs() < 3
        {
            return;
        }
        if !self.connect() {
            return;
        }
        self.send(activity(s, start));
        if self.conn.is_some() {
            self.shown = Some(want);
        }
    }

    pub fn tick(&mut self, s: &Snapshot) {
        if self.conn.is_none() && self.id.is_some() {
            self.show(s);
        }
    }

    pub fn clear(&mut self) {
        if self.conn.is_some() {
            self.send(serde_json::Value::Null);
        }
        self.conn = None;
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::ext::TrackInfo;

    #[test]
    fn handshake_and_activity_over_a_fake_socket() {
        let dir = std::env::temp_dir().join(format!("sfy-dc-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("discord-ipc-0");
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (mut c, _) = listener.accept().unwrap();
            let (op, hello) = read_frame(&mut c).unwrap();
            assert_eq!((op, hello["client_id"].as_str()), (0, Some("123")));
            c.write_all(&frame(1, &serde_json::json!({ "evt": "READY", "data": { "user": { "username": "sarp" } } }))).unwrap();
            let (op, cmd) = read_frame(&mut c).unwrap();
            c.write_all(&frame(1, &serde_json::json!({ "cmd": "SET_ACTIVITY", "nonce": cmd["nonce"] }))).unwrap();
            (op, cmd)
        });
        let mut s = open(&path).unwrap();
        assert_eq!(handshake(&mut s, "123").unwrap(), "sarp");
        let snap = Snapshot { track: Some(TrackInfo { key: "k".into(), title: "Şarkı".into(), artist: "Sanatçı".into(), duration_ms: 180_000, url: Some("https://open.spotify.com/track/x".into()), source: "spotify", ..Default::default() }), playing: true, ..Default::default() };
        let act = activity(&snap, 1000);
        s.write_all(&frame(1, &serde_json::json!({ "cmd": "SET_ACTIVITY", "args": { "pid": 1, "activity": act }, "nonce": "1" }))).unwrap();
        read_frame(&mut s).unwrap();
        let (op, cmd) = server.join().unwrap();
        assert_eq!(op, 1);
        let a = &cmd["args"]["activity"];
        assert_eq!(a["details"], "Şarkı");
        assert_eq!(a["timestamps"]["end"], 1_000_000 + 180_000);
        assert_eq!(a["buttons"][0]["label"], "Spotify'da aç");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn paused_or_private_clears() {
        let t = Some(TrackInfo { key: "k".into(), title: "A".into(), ..Default::default() });
        assert!(activity(&Snapshot { track: t.clone(), playing: false, ..Default::default() }, 0).is_null());
        assert!(activity(&Snapshot { track: t.clone(), playing: true, private: true, ..Default::default() }, 0).is_null());
        assert_eq!(activity(&Snapshot { track: t, playing: true, ..Default::default() }, 0)["details"], "A  ", "tek harfli ad Discord'un 2 karakter sınırına uzatılır");
    }
}
