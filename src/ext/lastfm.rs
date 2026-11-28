//! Last.fm scrobble: dinlenen parçalar (Spotify, SoundCloud, yerel) Last.fm hesabına işlenir.
//!
//! Kural Last.fm'inki: 30 sn'den uzun parça, yarısı ya da 4 dakikası (hangisi önce) çalınınca
//! scrobble. Çalarken "şimdi dinliyor" bildirilir. Ağ yoksa scrobble'lar kuyrukta bekler
//! (kv `eklenti:lastfm:kuyruk`), bağlantı gelince 50'şer gönderilir. Özel oturumda hiçbir şey
//! gönderilmez.
//!
//! Yetkilendirme masaüstü akışı: `auth.getToken` → tarayıcıda onay sayfası → `auth.getSession`
//! → oturum anahtarı (kv `eklenti:lastfm:oturum`). API anahtarı ve gizli anahtar Soundify'ın
//! Last.fm API hesabınınki: derlemede `SOUNDIFY_LASTFM_KEY`/`SOUNDIFY_LASTFM_SECRET` ya da
//! Ayarlar → Eklentiler (kv `eklenti:lastfm:anahtar`, `eklenti:lastfm:gizli`).

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{LASTFM, Snapshot, Status, Statuses, TrackInfo, set_status};
use crate::db::Db;

const API: &str = "https://ws.audioscrobbler.com/2.0/";
const BUILTIN_KEY: Option<&str> = option_env!("SOUNDIFY_LASTFM_KEY");
const BUILTIN_SECRET: Option<&str> = option_env!("SOUNDIFY_LASTFM_SECRET");
const QUEUE_KEY: &str = "eklenti:lastfm:kuyruk";
const SESSION_KEY: &str = "eklenti:lastfm:oturum";
const USER_KEY: &str = "eklenti:lastfm:kullanici";
const TOKEN_KEY: &str = "eklenti:lastfm:token";

pub fn credentials(db: &Db) -> Option<(String, String)> {
    let kv = |k: &str| db.get(k).ok().flatten().filter(|s| !s.trim().is_empty()).map(|s| s.trim().to_string());
    let key = kv("eklenti:lastfm:anahtar").or_else(|| BUILTIN_KEY.map(str::to_string))?;
    let secret = kv("eklenti:lastfm:gizli").or_else(|| BUILTIN_SECRET.map(str::to_string))?;
    Some((key, secret))
}

/// İmza: parametreler ada göre sıralı "adbeğer" dizisi + gizli anahtar, MD5 (format hariç).
pub(crate) fn sign(params: &[(String, String)], secret: &str) -> String {
    let mut p: Vec<&(String, String)> = params.iter().filter(|(k, _)| k != "format" && k != "callback").collect();
    p.sort_by(|a, b| a.0.cmp(&b.0));
    let mut s = String::new();
    for (k, v) in p {
        s.push_str(k);
        s.push_str(v);
    }
    s.push_str(secret);
    super::md5::hex(s.as_bytes())
}

/// application/x-www-form-urlencoded gövde.
pub(crate) fn form(params: &[(String, String)]) -> String {
    let enc = |s: &str| -> String {
        s.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
                b' ' => "+".to_string(),
                _ => format!("%{b:02X}"),
            })
            .collect()
    };
    params.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect::<Vec<_>>().join("&")
}

/// Scrobble'lanacak bir dinleme.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Play {
    pub artist: String,
    pub track: String,
    pub album: String,
    pub ts: i64,
    pub dur: u64,
}

/// Çalan parçanın dinleme sayacı.
#[derive(Debug)]
struct Current {
    track: TrackInfo,
    started: i64,
    played: Duration,
    resumed: Option<Instant>,
    private: bool,
    done: bool,
}

impl Current {
    fn played(&self, now: Instant) -> Duration {
        self.played + self.resumed.map_or(Duration::ZERO, |r| now.saturating_duration_since(r))
    }
}

/// Last.fm'in eşiği: parça 30 sn'den uzun ve yarısı ya da 4 dakikası çalındı.
pub(crate) fn due(dur_ms: u64, played: Duration) -> bool {
    let dur = Duration::from_millis(dur_ms);
    dur > Duration::from_secs(30) && played >= (dur / 2).min(Duration::from_secs(240))
}

fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Yalnız parça değişimi ve duraklatma/sürdürmeden sayaç: ağsız, testlenir.
#[derive(Default, Debug)]
pub(crate) struct Counter {
    cur: Option<Current>,
}

impl Counter {
    /// Yeni özet: bitirilen dinleme scrobble eşiğini geçtiyse döner. İkinci dönen: "şimdi
    /// dinliyor" bildirilecek parça.
    pub(crate) fn on_now(&mut self, s: &Snapshot, at: Instant) -> (Option<Play>, Option<TrackInfo>) {
        let key = s.track.as_ref().map(|t| t.key.clone());
        let same = self.cur.as_ref().map(|c| c.track.key.clone()) == key;
        let mut finished = None;
        if !same {
            if let Some(c) = self.cur.take() {
                finished = self.finish(c, at);
            }
            if let Some(t) = &s.track {
                self.cur = Some(Current { track: t.clone(), started: unix_now() - (s.pos_ms / 1000) as i64, played: Duration::ZERO, resumed: s.playing.then_some(at), private: s.private, done: false });
                return (finished, (s.playing && !s.private).then(|| t.clone()));
            }
            return (finished, None);
        }
        let Some(c) = self.cur.as_mut() else { return (None, None) };
        c.private |= s.private;
        let mut np = None;
        match (c.resumed, s.playing) {
            (Some(r), false) => {
                c.played += at.saturating_duration_since(r);
                c.resumed = None;
            }
            (None, true) => {
                c.resumed = Some(at);
                np = (!c.private).then(|| c.track.clone());
            }
            _ => {}
        }
        (None, np)
    }

    /// Çalarken eşik geçildiyse (bir kez) scrobble.
    pub(crate) fn tick(&mut self, at: Instant) -> Option<Play> {
        let c = self.cur.as_mut()?;
        if c.done || c.private || !due(c.track.duration_ms, c.played(at)) {
            return None;
        }
        c.done = true;
        Some(Play { artist: c.track.artist.clone(), track: c.track.title.clone(), album: c.track.album.clone(), ts: c.started, dur: c.track.duration_ms / 1000 })
    }

    fn finish(&mut self, c: Current, at: Instant) -> Option<Play> {
        (!c.done && !c.private && due(c.track.duration_ms, c.played(at))).then(|| Play { artist: c.track.artist.clone(), track: c.track.title.clone(), album: c.track.album.clone(), ts: c.started, dur: c.track.duration_ms / 1000 })
    }
}

pub struct Scrobbler {
    db: Arc<Db>,
    rt: tokio::runtime::Handle,
    st: Statuses,
    http: reqwest::Client,
    counter: Counter,
    last_flush: Option<Instant>,
}

impl Scrobbler {
    pub fn new(db: Arc<Db>, rt: tokio::runtime::Handle, st: Statuses) -> Self {
        let mut s = Self { db, rt, st, http: reqwest::Client::new(), counter: Counter::default(), last_flush: None };
        s.reload();
        s
    }

    pub fn reload(&mut self) {
        let status = match (credentials(&self.db), self.session()) {
            (None, _) => Status::Error(t!("eklenti.lastfm_anahtar_yok").into()),
            (Some(_), None) => Status::Error(t!("eklenti.lastfm_bagli_degil").into()),
            (Some(_), Some(_)) => Status::Ok(self.db.get(USER_KEY).ok().flatten().unwrap_or_default()),
        };
        set_status(&self.st, LASTFM, status);
    }

    fn session(&self) -> Option<String> {
        self.db.get(SESSION_KEY).ok().flatten().filter(|s| !s.is_empty())
    }

    fn queue(&self) -> Vec<Play> {
        self.db.get(QUEUE_KEY).ok().flatten().and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default()
    }

    fn save_queue(&self, q: &[Play]) {
        // Uzun süre ağsız kalınırsa en eski 2000'den fazlası bırakılır.
        let q = &q[q.len().saturating_sub(2000)..];
        let _ = self.db.set(QUEUE_KEY, &serde_json::to_string(q).unwrap_or_default());
    }

    fn enqueue(&self, p: Play) {
        let mut q = self.queue();
        q.push(p);
        self.save_queue(&q);
    }

    /// İmzalı POST (oturumlu).
    fn call(&self, method: &str, mut params: Vec<(String, String)>) -> Result<serde_json::Value, String> {
        let (key, secret) = credentials(&self.db).ok_or("anahtar yok")?;
        params.push(("method".into(), method.into()));
        params.push(("api_key".into(), key));
        if let Some(sk) = self.session() {
            params.push(("sk".into(), sk));
        }
        let sig = sign(&params, &secret);
        params.push(("api_sig".into(), sig));
        params.push(("format".into(), "json".into()));
        let http = self.http.clone();
        self.rt.block_on(async move {
            let r = http.post(API).header("Content-Type", "application/x-www-form-urlencoded").body(form(&params)).timeout(Duration::from_secs(15)).send().await.map_err(|e| e.to_string())?;
            let v: serde_json::Value = r.json().await.map_err(|e| e.to_string())?;
            if let Some(e) = v.get("message").and_then(|m| m.as_str()) {
                return Err(e.to_string());
            }
            Ok(v)
        })
    }

    pub fn on_now(&mut self, _prev: &Snapshot, s: &Snapshot, at: Instant) {
        let (done, np) = self.counter.on_now(s, at);
        if let Some(p) = done {
            self.enqueue(p);
        }
        if let (Some(t), Some(_)) = (np, self.session()) {
            let mut params = vec![("artist".into(), t.artist.clone()), ("track".into(), t.title.clone())];
            if !t.album.is_empty() {
                params.push(("album".into(), t.album.clone()));
            }
            if t.duration_ms > 0 {
                params.push(("duration".into(), (t.duration_ms / 1000).to_string()));
            }
            if let Err(e) = self.call("track.updateNowPlaying", params) {
                log::debug!("Last.fm şimdi dinliyor: {e}");
            }
        }
    }

    pub fn tick(&mut self, _s: &Snapshot, at: Instant) {
        if let Some(p) = self.counter.tick(at) {
            self.enqueue(p);
        }
        if self.last_flush.is_some_and(|t| t.elapsed() < Duration::from_secs(30)) && self.queue().len() < 50 {
            return;
        }
        self.send_queue();
    }

    pub fn flush(&mut self, s: &Snapshot, at: Instant) {
        let (done, _) = self.counter.on_now(&Snapshot { track: None, ..s.clone() }, at);
        if let Some(p) = done {
            self.enqueue(p);
        }
        self.send_queue();
    }

    fn send_queue(&mut self) {
        self.last_flush = Some(Instant::now());
        if self.session().is_none() {
            return;
        }
        let mut q = self.queue();
        while !q.is_empty() {
            let batch: Vec<Play> = q.iter().take(50).cloned().collect();
            let mut params = Vec::new();
            for (i, p) in batch.iter().enumerate() {
                params.push((format!("artist[{i}]"), p.artist.clone()));
                params.push((format!("track[{i}]"), p.track.clone()));
                params.push((format!("timestamp[{i}]"), p.ts.to_string()));
                if !p.album.is_empty() {
                    params.push((format!("album[{i}]"), p.album.clone()));
                }
                if p.dur > 0 {
                    params.push((format!("duration[{i}]"), p.dur.to_string()));
                }
            }
            match self.call("track.scrobble", params) {
                Ok(_) => {
                    q.drain(..batch.len());
                    self.save_queue(&q);
                    log::info!("Last.fm: {} dinleme gönderildi", batch.len());
                }
                Err(e) => {
                    log::warn!("Last.fm scrobble: {e}");
                    break;
                }
            }
        }
    }
}

/// Yetkilendirmenin ilk adımı: jeton al, onay sayfasının adresini döndür (arayüz tarayıcıda açar).
pub async fn begin_auth(db: Arc<Db>) -> Result<String, String> {
    let (key, secret) = credentials(&db).ok_or_else(|| t!("eklenti.lastfm_anahtar_yok").to_string())?;
    let params = vec![("method".to_string(), "auth.getToken".to_string()), ("api_key".to_string(), key.clone())];
    let sig = sign(&params, &secret);
    let url = format!("{API}?method=auth.getToken&api_key={key}&api_sig={sig}&format=json");
    let v: serde_json::Value = reqwest::get(&url).await.map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
    let token = v.get("token").and_then(|t| t.as_str()).ok_or_else(|| v.get("message").and_then(|m| m.as_str()).unwrap_or("jeton yok").to_string())?;
    let _ = db.set(TOKEN_KEY, token);
    Ok(format!("https://www.last.fm/api/auth/?api_key={key}&token={token}"))
}

/// İkinci adım (kullanıcı tarayıcıda onayladıktan sonra): oturum anahtarını al ve sakla.
pub async fn finish_auth(db: Arc<Db>) -> Result<String, String> {
    let (key, secret) = credentials(&db).ok_or_else(|| t!("eklenti.lastfm_anahtar_yok").to_string())?;
    let token = db.get(TOKEN_KEY).ok().flatten().ok_or("önce bağlan")?;
    let params = vec![("method".to_string(), "auth.getSession".to_string()), ("api_key".to_string(), key.clone()), ("token".to_string(), token.clone())];
    let sig = sign(&params, &secret);
    let url = format!("{API}?method=auth.getSession&api_key={key}&token={token}&api_sig={sig}&format=json");
    let v: serde_json::Value = reqwest::get(&url).await.map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
    let sk = v.pointer("/session/key").and_then(|k| k.as_str()).ok_or_else(|| v.get("message").and_then(|m| m.as_str()).unwrap_or("onay bulunamadı").to_string())?;
    let user = v.pointer("/session/name").and_then(|n| n.as_str()).unwrap_or("").to_string();
    let _ = db.set(SESSION_KEY, sk);
    let _ = db.set(USER_KEY, &user);
    let _ = db.delete(TOKEN_KEY);
    Ok(user)
}

pub fn sign_out(db: &Db) {
    for k in [SESSION_KEY, USER_KEY, TOKEN_KEY] {
        let _ = db.delete(k);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(key: &str, dur: u64) -> TrackInfo {
        TrackInfo { key: key.into(), title: key.into(), artist: "A".into(), duration_ms: dur, ..Default::default() }
    }

    #[test]
    fn signature_matches_lastfm_rule() {
        // "api_keyxxxmethodauth.getTokensecret" → md5
        let p = vec![("method".to_string(), "auth.getToken".to_string()), ("api_key".to_string(), "xxx".to_string()), ("format".to_string(), "json".to_string())];
        assert_eq!(sign(&p, "secret"), super::super::md5::hex(b"api_keyxxxmethodauth.getTokensecret"));
    }

    #[test]
    fn form_encodes_unicode_and_brackets() {
        let f = form(&[("artist[0]".into(), "Şebnem Ferah & Co".into())]);
        assert_eq!(f, "artist%5B0%5D=%C5%9Eebnem+Ferah+%26+Co");
    }

    #[test]
    fn scrobbles_after_half_or_four_minutes() {
        assert!(!due(25_000, Duration::from_secs(25)), "30 sn'den kısa");
        assert!(due(180_000, Duration::from_secs(90)));
        assert!(!due(180_000, Duration::from_secs(89)));
        assert!(due(1_200_000, Duration::from_secs(240)), "uzun parçada 4 dk yeter");
    }

    #[test]
    fn counter_counts_only_played_time() {
        let mut c = Counter::default();
        let t0 = Instant::now();
        let (done, np) = c.on_now(&Snapshot { track: Some(t("a", 120_000)), playing: true, ..Default::default() }, t0);
        assert!(done.is_none() && np.is_some());
        // 30 sn çal, duraklat, 5 dk bekle, 31 sn daha çal: toplam 61 sn ≥ 60 sn.
        c.on_now(&Snapshot { track: Some(t("a", 120_000)), playing: false, ..Default::default() }, t0 + Duration::from_secs(30));
        assert!(c.tick(t0 + Duration::from_secs(330)).is_none(), "duraklatılmış süre sayılmaz");
        c.on_now(&Snapshot { track: Some(t("a", 120_000)), playing: true, ..Default::default() }, t0 + Duration::from_secs(330));
        let p = c.tick(t0 + Duration::from_secs(361)).expect("eşik geçildi");
        assert_eq!(p.track, "a");
        assert!(c.tick(t0 + Duration::from_secs(400)).is_none(), "bir kez");
        let (done, _) = c.on_now(&Snapshot { track: Some(t("b", 200_000)), playing: true, ..Default::default() }, t0 + Duration::from_secs(401));
        assert!(done.is_none(), "zaten gönderilen tekrar gitmez");
    }

    #[test]
    fn private_session_never_scrobbles() {
        let mut c = Counter::default();
        let t0 = Instant::now();
        let (_, np) = c.on_now(&Snapshot { track: Some(t("a", 100_000)), playing: true, private: true, ..Default::default() }, t0);
        assert!(np.is_none());
        assert!(c.tick(t0 + Duration::from_secs(100)).is_none());
    }
}
