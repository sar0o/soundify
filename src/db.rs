//! Yerel veritabanı (SQLite): parça önbelleği, karışık playlist'ler, çalma geçmişi, ayarlar.
//!
//! Karışık playlist'ler sadece burada yaşar: Spotify playlist'ine SoundCloud parçası konamaz,
//! tersi de. Parça satırları iki servisin meta verisini tek tabloda tutar; karışık listeler
//! ve istatistikler meta veriyi buradan birleştirir.

use std::{collections::HashMap, path::Path, sync::Mutex, time::SystemTime};

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

use crate::model::{Source, Track};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS tracks (
    source      TEXT NOT NULL,
    id          TEXT NOT NULL,
    title       TEXT NOT NULL,
    artist      TEXT NOT NULL,
    duration_ms INTEGER NOT NULL,
    artwork     TEXT,
    updated_at  INTEGER NOT NULL,
    album       TEXT NOT NULL DEFAULT '',
    artist_id   TEXT NOT NULL DEFAULT '',
    artists     TEXT NOT NULL DEFAULT '',
    uploader    TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (source, id)
);
CREATE TABLE IF NOT EXISTS playlists (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    name       TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS playlist_items (
    playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    pos         INTEGER NOT NULL,
    source      TEXT NOT NULL,
    track_id    TEXT NOT NULL,
    added_at    INTEGER NOT NULL,
    PRIMARY KEY (playlist_id, pos)
);
CREATE TABLE IF NOT EXISTS plays (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    source      TEXT NOT NULL,
    track_id    TEXT NOT NULL,
    started_at  INTEGER NOT NULL,
    listened_ms INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS plays_by_track ON plays (source, track_id);
CREATE TABLE IF NOT EXISTS kv (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS history (
    ts     INTEGER NOT NULL,
    ms     INTEGER NOT NULL,
    title  TEXT NOT NULL,
    artist TEXT NOT NULL,
    album  TEXT NOT NULL DEFAULT '',
    uri    TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (ts, title, artist)
);
CREATE INDEX IF NOT EXISTS history_ts ON history (ts);
CREATE INDEX IF NOT EXISTS plays_ts ON plays (started_at);
";

fn now_ms() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn src_str(s: Source) -> &'static str {
    match s {
        Source::Spotify => "spotify",
        Source::SoundCloud => "soundcloud",
        Source::Local => "yerel",
    }
}

fn src_parse(s: &str) -> Source {
    match s {
        "soundcloud" => Source::SoundCloud,
        "yerel" => Source::Local,
        _ => Source::Spotify,
    }
}

/// Birleşik dinleme görünümü (istatistikler): Soundify'ın kendi kaydı ve içe aktarılan Spotify
/// geçmişi. Göç sonrası kurulur (eski şemada sütunlar henüz yok).
const VIEWS: &str = "
DROP VIEW IF EXISTS listens;
CREATE VIEW listens AS
    SELECT p.started_at AS ts, p.listened_ms AS ms, p.source AS src, p.source || ':' || p.track_id AS tkey,
           COALESCE(t.title, '') AS title, COALESCE(t.artist, '') AS artist, COALESCE(t.album, '') AS album,
           CASE WHEN COALESCE(t.artist_id, '') != '' THEN t.artist_id ELSE 'ad:' || COALESCE(t.artist, '') END AS akey,
           t.artwork AS art, 'soundify' AS origin,
           lower(CASE WHEN instr(COALESCE(t.artist, ''), ', ') > 0 THEN substr(t.artist, 1, instr(t.artist, ', ') - 1) ELSE COALESCE(t.artist, '') END) AS aname
    FROM plays p LEFT JOIN tracks t ON t.source = p.source AND t.id = p.track_id
    UNION ALL
    SELECT h.ts, h.ms, 'spotify', CASE WHEN h.uri != '' THEN 'spotify:' || h.uri ELSE 'ad:' || h.artist || '|' || h.title END,
           h.title, h.artist, h.album,
           CASE WHEN COALESCE(t2.artist_id, '') != '' THEN t2.artist_id ELSE 'ad:' || h.artist END,
           t2.artwork, 'spotify-gecmis', lower(h.artist)
    FROM history h LEFT JOIN tracks t2 ON t2.source = 'spotify' AND t2.id = h.uri;
";

/// Sanatçı dinleme özeti: (ad, sanatçı anahtarı, çalma sayısı, örnek kapak).
pub type ArtistPlays = (String, String, u32, Option<String>);

/// Tek bir dinleme (istatistiklerin "Bütün dinlemeler" tablosu).
#[derive(Debug, Clone, Default)]
pub struct PlayRow {
    pub ts: i64,
    pub ms: u64,
    pub src: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art: Option<String>,
    pub key: String,
}

/// Dinleme alışkanlıkları (bir dönem için).
#[derive(Debug, Clone, Default)]
pub struct Habits {
    /// Bütün başlatılan dinlemeler ve 30 sn'den kısa sürenler (atlananlar).
    pub attempts: u32,
    pub skipped: u32,
    /// Farklı albüm sayısı.
    pub albums: u32,
    /// Oturum sayısı, toplam süre ve en uzun oturum (başladığı an ms, süre ms).
    pub sessions: u32,
    pub session_ms: u64,
    pub longest: (i64, u64),
    /// Gün × saat dinleme süresi (Pzt = 0).
    pub rhythm: [[u64; 24]; 7],
    /// Bir günde en çok dinlenen parça: (ad, sanatçı, kaç kez, gün "YYYY-AA-GG").
    pub repeat: Option<(String, String, u32, String)>,
}

/// Sanatçı yarışı: aylar ("YYYY-AA") ve sanatçı başına ay ay sıra.
pub type Sprint = (Vec<String>, Vec<(String, Vec<Option<u32>>)>);

/// Dönemin öne çıkanları (`stats_highlights`).
#[derive(Debug, Clone, Default)]
pub struct Highlights {
    /// Uzun aradan sonra dönen sanatçı: (ad, ara gün).
    pub comeback: Option<(String, u32)>,
    /// Tek şarkılık tutku: (sanatçı, parça, parçanın dinlemesi, sanatçının dinlemesi).
    pub crush: Option<(String, String, u32, u32)>,
    /// Bütün zamanların toplamının dönemde geçtiği saat eşiği.
    pub hours_milestone: Option<u32>,
    /// Dönemde dinleme sayısı eşiğini geçen parça: (ad, sanatçı, eşik).
    pub track_milestone: Option<(String, String, u32)>,
    /// En çok dinlenen 10 sanatçının dinlemelerdeki payı (0..1).
    pub top10_share: f32,
}

/// İstatistik satırı: ad, alt yazı (sanatçı), gruplama anahtarı, dinleme sayısı, süre, kapak.
#[derive(Debug, Clone, Default)]
pub struct StatRow {
    pub name: String,
    pub sub: String,
    pub key: String,
    pub plays: u32,
    pub ms: u64,
    pub art: Option<String>,
}

/// Şema sürümleri (PRAGMA user_version). İlk sürümde `tracks.album` yoktu.
fn migrate(conn: &Connection) -> Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version < 1 {
        let has_album = conn
            .prepare("PRAGMA table_info(tracks)")?
            .query_map([], |r| r.get::<_, String>(1))?
            .filter_map(|c| c.ok())
            .any(|c| c == "album");
        if !has_album {
            conn.execute_batch("ALTER TABLE tracks ADD COLUMN album TEXT NOT NULL DEFAULT ''")?;
        }
        conn.execute_batch("PRAGMA user_version = 1")?;
    }
    if version < 2 {
        let has = conn
            .prepare("PRAGMA table_info(tracks)")?
            .query_map([], |r| r.get::<_, String>(1))?
            .filter_map(|c| c.ok())
            .any(|c| c == "artist_id");
        if !has {
            conn.execute_batch("ALTER TABLE tracks ADD COLUMN artist_id TEXT NOT NULL DEFAULT ''")?;
        }
        conn.execute_batch("PRAGMA user_version = 2")?;
    }
    if version < 3 {
        let has = conn
            .prepare("PRAGMA table_info(playlists)")?
            .query_map([], |r| r.get::<_, String>(1))?
            .filter_map(|c| c.ok())
            .any(|c| c == "description");
        if !has {
            conn.execute_batch("ALTER TABLE playlists ADD COLUMN description TEXT NOT NULL DEFAULT ''")?;
        }
        let has_ctx = conn
            .prepare("PRAGMA table_info(plays)")?
            .query_map([], |r| r.get::<_, String>(1))?
            .filter_map(|c| c.ok())
            .any(|c| c == "context");
        if !has_ctx {
            conn.execute_batch("ALTER TABLE plays ADD COLUMN context TEXT NOT NULL DEFAULT ''")?;
        }
        conn.execute_batch("PRAGMA user_version = 3")?;
    }
    if version < 4 {
        let has = conn
            .prepare("PRAGMA table_info(tracks)")?
            .query_map([], |r| r.get::<_, String>(1))?
            .filter_map(|c| c.ok())
            .any(|c| c == "artists");
        if !has {
            conn.execute_batch("ALTER TABLE tracks ADD COLUMN artists TEXT NOT NULL DEFAULT ''")?;
        }
        // Çok sanatçılı Spotify parçalarının sanatçı listesi yok: meta verisi yenilensin diye
        // kimliklerini boşalt (motor açılışta kimliksiz parçaları yeniden çeker).
        conn.execute_batch("UPDATE tracks SET artist_id = '' WHERE source = 'spotify' AND artist LIKE '%, %'; PRAGMA user_version = 4")?;
    }
    if version < 5 {
        let has = conn
            .prepare("PRAGMA table_info(tracks)")?
            .query_map([], |r| r.get::<_, String>(1))?
            .filter_map(|c| c.ok())
            .any(|c| c == "uploader");
        if !has {
            conn.execute_batch("ALTER TABLE tracks ADD COLUMN uploader TEXT NOT NULL DEFAULT ''")?;
        }
        conn.execute_batch("PRAGMA user_version = 5")?;
    }
    Ok(())
}

/// `LEFT JOIN tracks` sonucundan parça: meta verisi yoksa boş satır (stub).
fn joined_track(r: &rusqlite::Row, source: Source, id: String, first: usize) -> rusqlite::Result<Track> {
    Ok(match r.get::<_, Option<String>>(first)? {
        Some(title) => Track {
            source,
            id,
            title,
            artist: r.get(first + 1)?,
            duration_ms: r.get::<_, i64>(first + 2)? as u64,
            artwork: r.get(first + 3)?,
            album: r.get::<_, Option<String>>(first + 4)?.unwrap_or_default(),
            added_at: None,
            artist_id: r.get::<_, Option<String>>(first + 5)?.unwrap_or_default(),
            artists: r.get::<_, Option<String>>(first + 6)?.unwrap_or_default(),
            uploader: r.get::<_, Option<String>>(first + 7)?.unwrap_or_default(),
        },
        None => Track::stub(source, id),
    })
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct LocalPlaylist {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub len: usize,
    /// İlk dört farklı kapak (kart ve kenar çubuğunda mozaik).
    pub covers: Vec<String>,
}

/// Bağlantı tek; motor thread'inden kısa işlemlerle kullanılıyor.
pub struct Db {
    conn: Mutex<Connection>,
    /// Anahtar/değer önbelleği (yazınca güncellenir; yokluk da saklanır). Arayüz her karede birkaç
    /// ayar okuyor; her okuma SQLite bağlantısının kilidini bekliyordu ve motor ya da istatistik
    /// iş parçacığı uzun bir işlem yaparken kare takılıyordu. Büyük değerler (liste önbellekleri,
    /// kuyruk) saklanmaz.
    kv_cache: Mutex<std::collections::HashMap<String, Option<String>>>,
}

/// Önbellekte tutulacak en büyük değer (bayt) ve en çok anahtar.
const KV_CACHE_MAX_VALUE: usize = 1024;
const KV_CACHE_MAX_KEYS: usize = 4096;

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        // WAL: arayüz okurken motor yazabilsin; foreign_keys: playlist silinince öğeleri de gitsin.
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        conn.execute_batch(SCHEMA)?;
        migrate(&conn)?;
        conn.execute_batch(VIEWS)?;
        Ok(Self { conn: Mutex::new(conn), kv_cache: Mutex::new(Default::default()) })
    }

    // ---------- parçalar ----------

    pub fn upsert_tracks(&self, tracks: &[Track]) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        {
            let mut st = tx.prepare_cached(
                "INSERT INTO tracks (source, id, title, artist, duration_ms, artwork, updated_at, album, artist_id, artists, uploader)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(source, id) DO UPDATE SET title=?3, artist=?4, duration_ms=?5, artwork=?6, updated_at=?7, uploader=?11,
                     album = CASE WHEN ?8 = '' THEN album ELSE ?8 END,
                     artist_id = CASE WHEN ?9 = '' THEN artist_id ELSE ?9 END,
                     artists = CASE WHEN ?10 = '' AND ?9 = '' THEN artists ELSE ?10 END",
            )?;
            let now = now_ms();
            for t in tracks.iter().filter(|t| t.is_loaded()) {
                st.execute(params![src_str(t.source), t.id, t.title, t.artist, t.duration_ms as i64, t.artwork, now, t.album, t.artist_id, t.artists, t.uploader])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Bir kaynağın önbellekteki tüm parçaları (Spotify meta verisini açılışta belleğe almak için).
    pub fn tracks_of(&self, source: Source) -> Result<HashMap<String, Track>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare("SELECT id, title, artist, duration_ms, artwork, album, artist_id, artists, uploader FROM tracks WHERE source = ?1")?;
        let rows = st.query_map([src_str(source)], |r| joined_track(r, source, r.get(0)?, 1))?;
        Ok(rows.filter_map(|r| r.ok()).map(|t| (t.id.clone(), t)).collect())
    }

    // ---------- karışık playlist'ler ----------

    pub fn create_playlist(&self, name: &str, description: &str) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        let now = now_ms();
        conn.execute(
            "INSERT INTO playlists (name, description, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
            params![name, description, now],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn update_playlist(&self, id: i64, name: &str, description: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE playlists SET name = ?2, description = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, name, description, now_ms()],
        )?;
        Ok(())
    }

    /// Aynı parçalarla (eklenme tarihleri korunarak) yeni bir kopya; yeni kimliği döner.
    pub fn duplicate_playlist(&self, id: i64, name: &str) -> Result<i64> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let now = now_ms();
        tx.execute(
            "INSERT INTO playlists (name, description, created_at, updated_at)
             SELECT ?2, description, ?3, ?3 FROM playlists WHERE id = ?1",
            params![id, name, now],
        )?;
        let new = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO playlist_items (playlist_id, pos, source, track_id, added_at)
             SELECT ?2, pos, source, track_id, added_at FROM playlist_items WHERE playlist_id = ?1",
            params![id, new],
        )?;
        tx.commit()?;
        Ok(new)
    }

    pub fn delete_playlist(&self, id: i64) -> Result<()> {
        self.conn.lock().unwrap().execute("DELETE FROM playlists WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn playlists(&self) -> Result<Vec<LocalPlaylist>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(
            "SELECT p.id, p.name, p.description, (SELECT COUNT(*) FROM playlist_items i WHERE i.playlist_id = p.id)
             FROM playlists p ORDER BY p.updated_at DESC",
        )?;
        let rows = st.query_map([], |r| {
            Ok(LocalPlaylist { id: r.get(0)?, name: r.get(1)?, description: r.get(2)?, len: r.get::<_, i64>(3)? as usize, covers: Vec::new() })
        })?;
        let mut out: Vec<LocalPlaylist> = rows.filter_map(|r| r.ok()).collect();
        let mut covers = conn.prepare(
            "SELECT t.artwork FROM playlist_items i JOIN tracks t ON t.source = i.source AND t.id = i.track_id
             WHERE i.playlist_id = ?1 AND t.artwork IS NOT NULL ORDER BY i.pos LIMIT 40",
        )?;
        for p in &mut out {
            let arts = covers.query_map([p.id], |r| r.get::<_, String>(0))?;
            for a in arts.filter_map(|a| a.ok()) {
                if !p.covers.contains(&a) {
                    p.covers.push(a);
                }
                if p.covers.len() == 4 {
                    break;
                }
            }
        }
        Ok(out)
    }

    /// Parçaları sona ekler; meta verileri de önbelleğe yazılır ki liste tek başına gösterilebilsin.
    pub fn add_to_playlist(&self, id: i64, tracks: &[Track]) -> Result<()> {
        self.upsert_tracks(tracks)?;
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let start: i64 =
            tx.query_row("SELECT COALESCE(MAX(pos) + 1, 0) FROM playlist_items WHERE playlist_id = ?1", [id], |r| r.get(0))?;
        let now = now_ms();
        for (pos, t) in (start..).zip(tracks) {
            tx.execute(
                "INSERT INTO playlist_items (playlist_id, pos, source, track_id, added_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, pos, src_str(t.source), t.id, now],
            )?;
        }
        tx.execute("UPDATE playlists SET updated_at = ?2 WHERE id = ?1", params![id, now])?;
        tx.commit()?;
        Ok(())
    }

    /// Parçayı `index` konumuna koyar (sonrakiler bir kayar); eklenme tarihi parçanın
    /// `added_at`'i (geri alınan çıkarmada eski tarih korunur), yoksa şimdi.
    pub fn insert_at(&self, id: i64, index: usize, t: &Track) -> Result<()> {
        self.upsert_tracks(std::slice::from_ref(t))?;
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let len: i64 = tx.query_row("SELECT COUNT(*) FROM playlist_items WHERE playlist_id = ?1", [id], |r| r.get(0))?;
        let at = (index as i64).min(len);
        // Birincil anahtar (liste, konum) çakışmasın: önce kaydırılacakları uzağa taşı.
        tx.execute("UPDATE playlist_items SET pos = pos + 1000000 WHERE playlist_id = ?1 AND pos >= ?2", params![id, at])?;
        tx.execute("UPDATE playlist_items SET pos = pos - 999999 WHERE playlist_id = ?1 AND pos >= 1000000", [id])?;
        let now = now_ms();
        tx.execute(
            "INSERT INTO playlist_items (playlist_id, pos, source, track_id, added_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, at, src_str(t.source), t.id, t.added_at.unwrap_or(now)],
        )?;
        tx.execute("UPDATE playlists SET updated_at = ?2 WHERE id = ?1", params![id, now])?;
        tx.commit()?;
        Ok(())
    }

    /// Mevcut öğeleri yeni sırayla yazar: `order[i]` yeni konum i'ye gelecek eski konum.
    /// Silme (eksik konum) ve taşıma aynı yoldan geçer; eklenme tarihleri korunur.
    pub fn reorder_playlist(&self, id: i64, order: &[usize]) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let items: Vec<(String, String, i64)> = {
            let mut st = tx.prepare("SELECT source, track_id, added_at FROM playlist_items WHERE playlist_id = ?1 ORDER BY pos")?;
            st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.filter_map(|r| r.ok()).collect()
        };
        tx.execute("DELETE FROM playlist_items WHERE playlist_id = ?1", [id])?;
        for (pos, &old) in order.iter().filter(|&&o| o < items.len()).enumerate() {
            let (src, tid, added) = &items[old];
            tx.execute(
                "INSERT INTO playlist_items (playlist_id, pos, source, track_id, added_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, pos as i64, src, tid, added],
            )?;
        }
        let now = now_ms();
        tx.execute("UPDATE playlists SET updated_at = ?2 WHERE id = ?1", params![id, now])?;
        tx.commit()?;
        Ok(())
    }

    /// Sıralı parçalar; önbellekte meta verisi olmayanlar boş satır (stub) olarak döner.
    pub fn playlist_tracks(&self, id: i64) -> Result<Vec<Track>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(
            "SELECT i.source, i.track_id, t.title, t.artist, t.duration_ms, t.artwork, t.album, t.artist_id, t.artists, t.uploader, i.added_at
             FROM playlist_items i LEFT JOIN tracks t ON t.source = i.source AND t.id = i.track_id
             WHERE i.playlist_id = ?1 ORDER BY i.pos",
        )?;
        let rows = st.query_map([id], |r| {
            let mut t = joined_track(r, src_parse(&r.get::<_, String>(0)?), r.get(1)?, 2)?;
            t.added_at = r.get(10)?;
            Ok(t)
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    // ---------- çalma geçmişi ----------

    /// Çalma başladı; dönen kimlikle bitince süre güncellenir. `context`: çalınan bağlamın
    /// JSON'u (ana sayfadaki "son çalınan listeler" için; bağlamsızsa boş).
    /// Parça kaç kez dinlendi (en az 30 sn; Soundify kaydı + içe aktarılan Spotify geçmişi).
    pub fn play_count(&self, t: &Track) -> Result<u64> {
        let conn = self.conn.lock().unwrap();
        let n: i64 = conn.query_row(
            "SELECT (SELECT COUNT(*) FROM plays WHERE source = ?1 AND track_id = ?2 AND listened_ms >= 30000)
                  + (SELECT COUNT(*) FROM history WHERE uri = ?2 AND ms >= 30000)",
            params![src_str(t.source), t.id],
            |r| r.get(0),
        )?;
        Ok(n.max(0) as u64)
    }

    /// Bütün parçaların dinleme özeti: kimlik → (kaç kez, en az 30 sn; en son ne zaman, ms).
    /// Soundify kaydı ve içe aktarılan Spotify geçmişi birlikte (liste sıralaması için).
    pub fn track_listen_stats(&self) -> Result<std::collections::HashMap<String, (u64, i64)>> {
        let conn = self.conn.lock().unwrap();
        let mut out: std::collections::HashMap<String, (u64, i64)> = std::collections::HashMap::new();
        let mut st = conn.prepare(
            "SELECT track_id, SUM(listened_ms >= 30000), MAX(started_at) FROM plays GROUP BY track_id
             UNION ALL
             SELECT uri, SUM(ms >= 30000), MAX(ts + ms) FROM history WHERE uri != '' GROUP BY uri",
        )?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))?;
        for (id, n, last) in rows.filter_map(|r| r.ok()) {
            let e = out.entry(id).or_default();
            e.0 += n.max(0) as u64;
            e.1 = e.1.max(last);
        }
        Ok(out)
    }

    pub fn play_started(&self, t: &Track, context: &str) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO plays (source, track_id, started_at, context) VALUES (?1, ?2, ?3, ?4)",
            params![src_str(t.source), t.id, now_ms(), context],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Son çalınan bağlamlar (liste, albüm, sanatçı, radyo), en yeni önce; her biri için
    /// en son çalan parça (kapak için) ve zamanı.
    pub fn recent_contexts(&self, limit: usize) -> Result<Vec<(String, Track, i64)>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(
            "SELECT p.context, p.source, p.track_id, MAX(p.started_at) AS m, t.title, t.artist, t.duration_ms, t.artwork, t.album, t.artist_id, t.artists, t.uploader
             FROM plays p LEFT JOIN tracks t ON t.source = p.source AND t.id = p.track_id
             WHERE p.context != '' GROUP BY p.context ORDER BY m DESC LIMIT ?1",
        )?;
        let rows = st.query_map([limit as i64], |r| {
            let t = joined_track(r, src_parse(&r.get::<_, String>(1)?), r.get(2)?, 4)?;
            Ok((r.get::<_, String>(0)?, t, r.get::<_, i64>(3)?))
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Bütün dinleme geçmişini sil (son çalınanlar, istatistikler, kısayollar).
    pub fn clear_plays(&self) -> Result<()> {
        self.conn.lock().unwrap().execute_batch("DELETE FROM plays")?;
        Ok(())
    }

    pub fn play_finished(&self, play_id: i64, listened_ms: u64) -> Result<()> {
        self.conn
            .lock()
            .unwrap()
            .execute("UPDATE plays SET listened_ms = ?2 WHERE id = ?1", params![play_id, listened_ms as i64])?;
        Ok(())
    }

    /// En çok dinlenenler (en az 30 sn dinlenmiş çalmalar sayılır).
    pub fn top_tracks(&self, limit: usize) -> Result<Vec<(Track, u32)>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(
            "SELECT p.source, p.track_id, COUNT(*) AS n, t.title, t.artist, t.duration_ms, t.artwork, t.album, t.artist_id, t.artists, t.uploader
             FROM plays p LEFT JOIN tracks t ON t.source = p.source AND t.id = p.track_id
             WHERE p.listened_ms >= 30000
             GROUP BY p.source, p.track_id ORDER BY n DESC LIMIT ?1",
        )?;
        let rows = st.query_map([limit as i64], |r| {
            let n: u32 = r.get(2)?;
            Ok((joined_track(r, src_parse(&r.get::<_, String>(0)?), r.get(1)?, 3)?, n))
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Yalnız testler: belirli bir anda olmuş gibi bir dinleme yaz (dönem istasyonları zamanla
    /// çalışıyor; "üç yıl önce" bir testte ancak böyle kurulur).
    #[cfg(test)]
    pub fn seed_play(&self, t: &Track, at: i64, ms: u64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("INSERT INTO plays (source, track_id, started_at, listened_ms) VALUES (?1, ?2, ?3, ?4)", params![src_str(t.source), t.id, at, ms as i64])?;
        Ok(())
    }

    /// Kadranın havuzu: dinlediğin, hâlâ çalınabilir parçalar — kaç kez, ilk ve son ne zaman.
    ///
    /// `listens` görünümü üzerinden gider, yani Spotify'dan içe aktarılan geçmiş de sayılır
    /// (dönem istasyonları yıllar öncesine ancak böyle ulaşıyor). `tracks` ile iç birleşim:
    /// kimliği çözülemeyen eski geçmiş satırları çalınamaz, kadrana da girmez.
    pub fn station_pool(&self, limit: usize) -> Result<Vec<crate::stations::Listened>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(
            "SELECT t.source, t.id, COUNT(*) AS n, MIN(l.ts), MAX(l.ts), t.title, t.artist, t.duration_ms, t.artwork, t.album, t.artist_id, t.artists, t.uploader
             FROM listens l JOIN tracks t ON l.tkey = t.source || ':' || t.id
             WHERE l.ms >= 30000
             GROUP BY t.source, t.id ORDER BY n DESC, MAX(l.ts) DESC LIMIT ?1",
        )?;
        let rows = st.query_map([limit as i64], |r| {
            Ok(crate::stations::Listened {
                plays: r.get::<_, i64>(2)? as u32,
                first: r.get(3)?,
                last: r.get(4)?,
                track: joined_track(r, src_parse(&r.get::<_, String>(0)?), r.get(1)?, 5)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Son çalınan farklı parçalar, en yeni önce.
    pub fn recent_tracks(&self, limit: usize) -> Result<Vec<Track>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(
            "SELECT p.source, p.track_id, MAX(p.started_at) AS m, t.title, t.artist, t.duration_ms, t.artwork, t.album, t.artist_id, t.artists, t.uploader
             FROM plays p LEFT JOIN tracks t ON t.source = p.source AND t.id = p.track_id
             WHERE p.listened_ms >= 5000 OR p.listened_ms = 0
             GROUP BY p.source, p.track_id ORDER BY m DESC LIMIT ?1",
        )?;
        let rows = st.query_map([limit as i64], |r| {
            let mut t = joined_track(r, src_parse(&r.get::<_, String>(0)?), r.get(1)?, 3)?;
            t.added_at = r.get(2)?; // son çalınma
            Ok(t)
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Toplam: (30 sn'den uzun çalma sayısı, dinlenen süre ms, farklı parça sayısı).
    pub fn listen_stats(&self) -> Result<(u32, u64, u32)> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(listened_ms), 0), COUNT(DISTINCT source || track_id) FROM plays WHERE listened_ms >= 30000",
            [],
            |r| Ok((r.get::<_, i64>(0)? as u32, r.get::<_, i64>(1)? as u64, r.get::<_, i64>(2)? as u32)),
        )?)
    }

    // ---------- istatistikler (Soundify kaydı + içe aktarılan Spotify geçmişi) ----------

    /// İstatistik özeti: (dinleme, toplam ms, farklı parça, farklı sanatçı). `since`: ms (0 =
    /// hepsi); `origin`: "soundify" / "spotify-gecmis" / "" (hepsi). En az 30 sn dinlenenler.
    pub fn stats_totals(&self, since: i64, origin: &str) -> Result<(u32, u64, u32, u32)> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(ms), 0), COUNT(DISTINCT tkey), COUNT(DISTINCT aname) FROM listens
             WHERE ms >= 30000 AND ts >= ?1 AND (?2 = '' OR origin = ?2)",
            params![since, origin],
            |r| Ok((r.get::<_, i64>(0)? as u32, r.get::<_, i64>(1)? as u64, r.get::<_, i64>(2)? as u32, r.get::<_, i64>(3)? as u32)),
        )?)
    }

    /// Gün gün dinlenen süre (yerel tarih, eskiden yeniye).
    pub fn stats_days(&self, since: i64, origin: &str) -> Result<Vec<(String, u64)>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(
            "SELECT date(ts / 1000, 'unixepoch', 'localtime') AS d, SUM(ms) FROM listens
             WHERE ms >= 30000 AND ts >= ?1 AND (?2 = '' OR origin = ?2) GROUP BY d ORDER BY d",
        )?;
        let rows = st.query_map(params![since, origin], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64)))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Günün saatlerine (0–23) ve haftanın günlerine (Pzt = 0) göre dinlenen süre.
    pub fn stats_clock(&self, since: i64, origin: &str) -> Result<([u64; 24], [u64; 7])> {
        let conn = self.conn.lock().unwrap();
        let mut hours = [0u64; 24];
        let mut days = [0u64; 7];
        let mut st = conn.prepare(
            "SELECT CAST(strftime('%H', ts / 1000, 'unixepoch', 'localtime') AS INTEGER) AS h,
                    CAST(strftime('%w', ts / 1000, 'unixepoch', 'localtime') AS INTEGER) AS w, SUM(ms)
             FROM listens WHERE ms >= 30000 AND ts >= ?1 AND (?2 = '' OR origin = ?2) GROUP BY h, w",
        )?;
        let rows = st.query_map(params![since, origin], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)? as u64)))?;
        for (h, w, ms) in rows.filter_map(|r| r.ok()) {
            hours[(h as usize).min(23)] += ms;
            days[((w + 6) % 7) as usize] += ms;
        }
        Ok((hours, days))
    }

    /// En çok dinlenenler. `kind`: 0 sanatçı, 1 parça, 2 albüm. Satır: (ad, alt yazı, anahtar,
    /// dinleme, süre ms, örnek kapak).
    pub fn stats_top(&self, kind: u8, since: i64, origin: &str, limit: usize) -> Result<Vec<StatRow>> {
        let conn = self.conn.lock().unwrap();
        // Sanatçı ve albüm ilk sanatçının adıyla gruplanır: Soundify kaydı (kimlikli) ile içe
        // aktarılan geçmiş (yalnız ad) aynı sanatçıda buluşsun. Anahtar varsa gerçek kimlik.
        let (group, name, sub) = match kind {
            0 => ("aname", "MAX(CASE WHEN instr(artist, ', ') > 0 THEN substr(artist, 1, instr(artist, ', ') - 1) ELSE artist END)", "''"),
            1 => ("tkey", "MAX(title)", "MAX(artist)"),
            _ => ("lower(album) || '|' || aname", "MAX(album)", "MAX(artist)"),
        };
        let filter = if kind == 2 { "AND album != ''" } else { "" };
        let sql = format!(
            "SELECT {name}, {sub}, COALESCE(MAX(CASE WHEN akey LIKE 'ad:%' THEN NULL ELSE akey END), 'ad:' || MAX(artist)), COUNT(*), SUM(ms), MAX(art), {group} AS g FROM listens
             WHERE ms >= 30000 AND ts >= ?1 AND (?2 = '' OR origin = ?2) AND artist != '' {filter}
             GROUP BY g ORDER BY SUM(ms) DESC LIMIT ?3"
        );
        let mut st = conn.prepare(&sql)?;
        let rows = st.query_map(params![since, origin, limit as i64], |r| {
            // Parçada anahtar parçanın kendisi (çalmak için), diğerlerinde sanatçı.
            let key: String = if kind == 1 { r.get(6)? } else { r.get(2)? };
            Ok(StatRow { name: r.get(0)?, sub: r.get(1)?, key, plays: r.get::<_, i64>(3)? as u32, ms: r.get::<_, i64>(4)? as u64, art: r.get(5)? })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Kaynağa göre dinlenen süre: ("spotify" | "soundcloud", ms).
    pub fn stats_sources(&self, since: i64, origin: &str) -> Result<Vec<(String, u64)>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare("SELECT src, SUM(ms) FROM listens WHERE ms >= 30000 AND ts >= ?1 AND (?2 = '' OR origin = ?2) GROUP BY src")?;
        let rows = st.query_map(params![since, origin], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64)))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// İlk dinlemenin zamanı (ms) ve içe aktarılmış Spotify geçmişi satır sayısı.
    pub fn stats_span(&self) -> Result<(Option<i64>, u64)> {
        let conn = self.conn.lock().unwrap();
        let first: Option<i64> = conn.query_row("SELECT MIN(ts) FROM listens WHERE ms >= 30000", [], |r| r.get(0))?;
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM history", [], |r| r.get(0))?;
        Ok((first, n as u64))
    }

    /// İçe aktarılan Spotify geçmişinin kapsadığı aralık: (ilk, son) ms. Geçmiş yoksa None.
    pub fn history_span(&self) -> Result<Option<(i64, i64)>> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.query_row("SELECT MIN(ts), MAX(ts) FROM history", [], |r| Ok(r.get::<_, Option<i64>>(0)?.zip(r.get::<_, Option<i64>>(1)?)))?)
    }

    // ---------- dönemli istatistikler (başlangıç..bitiş, servis süzgeci) ----------
    //
    // Hepsinde `since..until` ms cinsinden yarı açık aralık; `src`: "spotify" / "soundcloud" /
    // "" (hepsi). En az 30 sn dinlenenler sayılır.

    /// Dönem özeti: (dinleme, toplam ms, farklı parça, farklı sanatçı).
    pub fn stats_range_totals(&self, since: i64, until: i64, src: &str) -> Result<(u32, u64, u32, u32)> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(ms), 0), COUNT(DISTINCT tkey), COUNT(DISTINCT aname) FROM listens
             WHERE ms >= 30000 AND ts >= ?1 AND ts < ?2 AND (?3 = '' OR ?3 = src OR ?3 = '|' || aname OR ?3 = src || '|' || aname)",
            params![since, until, src],
            |r| Ok((r.get::<_, i64>(0)? as u32, r.get::<_, i64>(1)? as u64, r.get::<_, i64>(2)? as u32, r.get::<_, i64>(3)? as u32)),
        )?)
    }

    /// Dönemde gün gün dinlenen süre (yerel tarih "YYYY-MM-DD", eskiden yeniye).
    pub fn stats_range_days(&self, since: i64, until: i64, src: &str) -> Result<Vec<(String, u64)>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(
            "SELECT date(ts / 1000, 'unixepoch', 'localtime') AS d, SUM(ms) FROM listens
             WHERE ms >= 30000 AND ts >= ?1 AND ts < ?2 AND (?3 = '' OR ?3 = src OR ?3 = '|' || aname OR ?3 = src || '|' || aname) GROUP BY d ORDER BY d",
        )?;
        let rows = st.query_map(params![since, until, src], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64)))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Dönemde günün saatlerine (0–23) ve haftanın günlerine (Pzt = 0) göre dinlenen süre.
    pub fn stats_range_clock(&self, since: i64, until: i64, src: &str) -> Result<([u64; 24], [u64; 7])> {
        let conn = self.conn.lock().unwrap();
        let mut hours = [0u64; 24];
        let mut days = [0u64; 7];
        let mut st = conn.prepare(
            "SELECT CAST(strftime('%H', ts / 1000, 'unixepoch', 'localtime') AS INTEGER) AS h,
                    CAST(strftime('%w', ts / 1000, 'unixepoch', 'localtime') AS INTEGER) AS w, SUM(ms)
             FROM listens WHERE ms >= 30000 AND ts >= ?1 AND ts < ?2 AND (?3 = '' OR ?3 = src OR ?3 = '|' || aname OR ?3 = src || '|' || aname) GROUP BY h, w",
        )?;
        let rows = st.query_map(params![since, until, src], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)? as u64)))?;
        for (h, w, ms) in rows.filter_map(|r| r.ok()) {
            hours[(h as usize).min(23)] += ms;
            days[((w + 6) % 7) as usize] += ms;
        }
        Ok((hours, days))
    }

    /// Dönemde en çok dinlenenler (`stats_top` gibi). `kind`: 0 sanatçı, 1 parça, 2 albüm.
    pub fn stats_range_top(&self, kind: u8, since: i64, until: i64, src: &str, limit: usize) -> Result<Vec<StatRow>> {
        let conn = self.conn.lock().unwrap();
        let (group, name, sub) = match kind {
            0 => ("aname", "MAX(CASE WHEN instr(artist, ', ') > 0 THEN substr(artist, 1, instr(artist, ', ') - 1) ELSE artist END)", "''"),
            1 => ("tkey", "MAX(title)", "MAX(artist)"),
            _ => ("lower(album) || '|' || aname", "MAX(album)", "MAX(artist)"),
        };
        let filter = if kind == 2 { "AND album != ''" } else { "" };
        let sql = format!(
            "SELECT {name}, {sub}, COALESCE(MAX(CASE WHEN akey LIKE 'ad:%' THEN NULL ELSE akey END), 'ad:' || MAX(artist)), COUNT(*), SUM(ms), MAX(art), {group} AS g FROM listens
             WHERE ms >= 30000 AND ts >= ?1 AND ts < ?2 AND (?3 = '' OR ?3 = src OR ?3 = '|' || aname OR ?3 = src || '|' || aname) AND artist != '' {filter}
             GROUP BY g ORDER BY SUM(ms) DESC LIMIT ?4"
        );
        let mut st = conn.prepare(&sql)?;
        let rows = st.query_map(params![since, until, src, limit as i64], |r| {
            let key: String = if kind == 1 { r.get(6)? } else { r.get(2)? };
            Ok(StatRow { name: r.get(0)?, sub: r.get(1)?, key, plays: r.get::<_, i64>(3)? as u32, ms: r.get::<_, i64>(4)? as u64, art: r.get(5)? })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Dönemde servislere göre dinlenen süre: ("spotify" | "soundcloud", ms).
    pub fn stats_range_sources(&self, since: i64, until: i64, src: &str) -> Result<Vec<(String, u64)>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(
            "SELECT src, SUM(ms) FROM listens WHERE ms >= 30000 AND ts >= ?1 AND ts < ?2 AND (?3 = '' OR ?3 = src OR ?3 = '|' || aname OR ?3 = src || '|' || aname) GROUP BY src ORDER BY SUM(ms) DESC",
        )?;
        let rows = st.query_map(params![since, until, src], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64)))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Tek tek dinlemeler (istatistiklerin "Bütün dinlemeler" tablosu), sayfa sayfa. `scope`
    /// diğer istatistik sorgularındaki gibi ("" hepsi, "spotify", "|sanatçı", "spotify|sanatçı").
    /// `query` başlık/sanatçı/albümde arar; `skipped`: yalnız 30 sn dolmadan geçilenler;
    /// `longest`: uzun dinlenenler önce (yoksa yeniler önce).
    #[allow(clippy::too_many_arguments)]
    pub fn stats_plays(&self, since: i64, until: i64, scope: &str, query: &str, skipped: bool, longest: bool, offset: usize, limit: usize) -> Result<Vec<PlayRow>> {
        let conn = self.conn.lock().unwrap();
        let order = if longest { "ms DESC, ts DESC" } else { "ts DESC" };
        let ms_cond = if skipped { "ms > 0 AND ms < 30000" } else { "ms > 0" };
        let sql = format!(
            "SELECT ts, ms, src, title, artist, album, art, tkey FROM listens
             WHERE {ms_cond} AND ts >= ?1 AND ts < ?2 AND (?3 = '' OR ?3 = src OR ?3 = '|' || aname OR ?3 = src || '|' || aname)
               AND (?4 = '' OR lower(title) LIKE ?4 OR lower(artist) LIKE ?4 OR lower(album) LIKE ?4)
             ORDER BY {order} LIMIT ?5 OFFSET ?6"
        );
        let q = if query.trim().is_empty() { String::new() } else { format!("%{}%", query.trim().to_lowercase()) };
        let mut st = conn.prepare(&sql)?;
        let rows = st.query_map(params![since, until, scope, q, limit as i64, offset as i64], |r| {
            Ok(PlayRow { ts: r.get(0)?, ms: r.get::<_, i64>(1)? as u64, src: r.get(2)?, title: r.get(3)?, artist: r.get(4)?, album: r.get(5)?, art: r.get(6)?, key: r.get(7)? })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Bütün sıralama (parça 1, sanatçı 0, albüm 2), sayfa sayfa; `by_plays`: dinleme sayısına göre
    /// (yoksa süreye göre). `query` adda arar.
    #[allow(clippy::too_many_arguments)]
    pub fn stats_rank(&self, kind: u8, since: i64, until: i64, scope: &str, query: &str, by_plays: bool, offset: usize, limit: usize) -> Result<Vec<StatRow>> {
        let conn = self.conn.lock().unwrap();
        let (group, name, sub) = match kind {
            0 => ("aname", "MAX(CASE WHEN instr(artist, ', ') > 0 THEN substr(artist, 1, instr(artist, ', ') - 1) ELSE artist END)", "''"),
            1 => ("tkey", "MAX(title)", "MAX(artist)"),
            _ => ("lower(album) || '|' || aname", "MAX(album)", "MAX(artist)"),
        };
        let filter = if kind == 2 { "AND album != ''" } else { "" };
        let search = match kind {
            0 => "aname LIKE ?4",
            1 => "(lower(title) LIKE ?4 OR lower(artist) LIKE ?4)",
            _ => "(lower(album) LIKE ?4 OR lower(artist) LIKE ?4)",
        };
        let order = if by_plays { "COUNT(*) DESC, SUM(ms) DESC" } else { "SUM(ms) DESC" };
        let sql = format!(
            "SELECT {name}, {sub}, COALESCE(MAX(CASE WHEN akey LIKE 'ad:%' THEN NULL ELSE akey END), 'ad:' || MAX(artist)), COUNT(*), SUM(ms), MAX(art), {group} AS g FROM listens
             WHERE ms >= 30000 AND ts >= ?1 AND ts < ?2 AND (?3 = '' OR ?3 = src OR ?3 = '|' || aname OR ?3 = src || '|' || aname) AND artist != '' {filter}
               AND (?4 = '' OR {search})
             GROUP BY g ORDER BY {order} LIMIT ?5 OFFSET ?6"
        );
        let q = if query.trim().is_empty() { String::new() } else { format!("%{}%", query.trim().to_lowercase()) };
        let mut st = conn.prepare(&sql)?;
        let rows = st.query_map(params![since, until, scope, q, limit as i64, offset as i64], |r| {
            let key: String = if kind == 1 { r.get(6)? } else { r.get(2)? };
            Ok(StatRow { name: r.get(0)?, sub: r.get(1)?, key, plays: r.get::<_, i64>(3)? as u32, ms: r.get::<_, i64>(4)? as u64, art: r.get(5)? })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Süzgeç için sanatçılar: adı `query`'i içerenler, en çok dinlenen önce (küçük harfli anahtar,
    /// görünen ad).
    pub fn stats_artist_names(&self, query: &str, limit: usize) -> Result<Vec<(String, String)>> {
        let conn = self.conn.lock().unwrap();
        let q = format!("%{}%", query.trim().to_lowercase());
        let mut st = conn.prepare(
            "SELECT aname, MAX(CASE WHEN instr(artist, ', ') > 0 THEN substr(artist, 1, instr(artist, ', ') - 1) ELSE artist END) FROM listens
             WHERE ms >= 30000 AND aname != '' AND aname LIKE ?1 GROUP BY aname ORDER BY SUM(ms) DESC LIMIT ?2",
        )?;
        let rows = st.query_map(params![q, limit as i64], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Dinleme alışkanlıkları (istatistiklerin "Alışkanlıkların" ve "Haftalık ritim" kartları):
    /// atlananlar (30 sn'den kısa), oturumlar (aralarında 10 dk'dan fazla boşluk yoksa aynı
    /// oturum), farklı albüm sayısı, gün × saat süreleri ve bir günde en çok tekrarlanan parça.
    pub fn stats_range_habits(&self, since: i64, until: i64, src: &str) -> Result<Habits> {
        let conn = self.conn.lock().unwrap();
        let mut h = Habits::default();
        let (all, skipped): (i64, i64) = conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(ms < 30000), 0) FROM listens WHERE ms > 0 AND ts >= ?1 AND ts < ?2 AND (?3 = '' OR ?3 = src OR ?3 = '|' || aname OR ?3 = src || '|' || aname)",
            params![since, until, src],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        h.attempts = all as u32;
        h.skipped = skipped as u32;
        h.albums = conn.query_row(
            "SELECT COUNT(DISTINCT lower(album) || '|' || aname) FROM listens WHERE ms >= 30000 AND album != '' AND ts >= ?1 AND ts < ?2 AND (?3 = '' OR ?3 = src OR ?3 = '|' || aname OR ?3 = src || '|' || aname)",
            params![since, until, src],
            |r| r.get::<_, i64>(0),
        )? as u32;
        // Oturumlar: sıralı dinlemeler, bir öncekinin bitişinden 10 dk içinde başlayan aynı oturum.
        let mut st = conn.prepare("SELECT ts, ms FROM listens WHERE ms >= 30000 AND ts >= ?1 AND ts < ?2 AND (?3 = '' OR ?3 = src OR ?3 = '|' || aname OR ?3 = src || '|' || aname) ORDER BY ts")?;
        let rows = st.query_map(params![since, until, src], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
        let (mut start, mut end, mut sum) = (i64::MIN, i64::MIN, 0u64);
        let close = |h: &mut Habits, start: i64, sum: u64| {
            if start == i64::MIN {
                return;
            }
            h.sessions += 1;
            h.session_ms += sum;
            if sum > h.longest.1 {
                h.longest = (start, sum);
            }
        };
        for (ts, ms) in rows.filter_map(|r| r.ok()) {
            if start == i64::MIN || ts - end > 10 * 60_000 {
                close(&mut h, start, sum);
                start = ts;
                sum = 0;
            }
            sum += ms as u64;
            end = end.max(ts + ms);
        }
        close(&mut h, start, sum);
        // Gün × saat (Pzt = 0).
        let mut st = conn.prepare(
            "SELECT CAST(strftime('%w', ts / 1000, 'unixepoch', 'localtime') AS INTEGER) AS w,
                    CAST(strftime('%H', ts / 1000, 'unixepoch', 'localtime') AS INTEGER) AS hr, SUM(ms)
             FROM listens WHERE ms >= 30000 AND ts >= ?1 AND ts < ?2 AND (?3 = '' OR ?3 = src OR ?3 = '|' || aname OR ?3 = src || '|' || aname) GROUP BY w, hr",
        )?;
        let rows = st.query_map(params![since, until, src], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)? as u64)))?;
        for (w, hr, ms) in rows.filter_map(|r| r.ok()) {
            h.rhythm[((w + 6) % 7) as usize][(hr as usize).min(23)] += ms;
        }
        // Tekrar şampiyonu: bir günde en çok dinlenen parça.
        h.repeat = conn
            .query_row(
                "SELECT MAX(title), MAX(artist), COUNT(*) AS c, date(ts / 1000, 'unixepoch', 'localtime') AS d FROM listens
                 WHERE ms >= 30000 AND title != '' AND ts >= ?1 AND ts < ?2 AND (?3 = '' OR ?3 = src OR ?3 = '|' || aname OR ?3 = src || '|' || aname)
                 GROUP BY d, tkey ORDER BY c DESC, d DESC LIMIT 1",
                params![since, until, src],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)? as u32, r.get::<_, String>(3)?)),
            )
            .ok()
            .filter(|r| r.2 >= 2);
        Ok(h)
    }

    /// Keşifler: ilk kez bu dönemde dinlenen sanatçılar. Dönüş: (yeni sanatçı sayısı, yeni parça
    /// sayısı, sanatçılar). Sanatçılar dönemdeki süreye göre; `oldest_first` ise ilk dinleme
    /// sırasıyla (bütün zamanlar: "ilk dinlediklerin").
    pub fn stats_discoveries(&self, since: i64, until: i64, src: &str, limit: usize, oldest_first: bool) -> Result<(u32, u32, Vec<StatRow>)> {
        let conn = self.conn.lock().unwrap();
        let artists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM (SELECT MIN(ts) AS f FROM listens WHERE ms >= 30000 AND (?3 = '' OR ?3 = src OR ?3 = '|' || aname OR ?3 = src || '|' || aname) AND artist != '' GROUP BY aname)
             WHERE f >= ?1 AND f < ?2",
            params![since, until, src],
            |r| r.get(0),
        )?;
        let tracks: i64 = conn.query_row(
            "SELECT COUNT(*) FROM (SELECT MIN(ts) AS f FROM listens WHERE ms >= 30000 AND (?3 = '' OR ?3 = src OR ?3 = '|' || aname OR ?3 = src || '|' || aname) GROUP BY tkey)
             WHERE f >= ?1 AND f < ?2",
            params![since, until, src],
            |r| r.get(0),
        )?;
        let order = if oldest_first { "MIN(f.f) ASC" } else { "SUM(l.ms) DESC" };
        let sql = format!(
            "WITH firsts AS (SELECT aname, MIN(ts) AS f FROM listens WHERE ms >= 30000 AND (?3 = '' OR ?3 = src OR ?3 = '|' || aname OR ?3 = src || '|' || aname) AND artist != '' GROUP BY aname)
             SELECT MAX(CASE WHEN instr(l.artist, ', ') > 0 THEN substr(l.artist, 1, instr(l.artist, ', ') - 1) ELSE l.artist END),
                    COALESCE(MAX(CASE WHEN l.akey LIKE 'ad:%' THEN NULL ELSE l.akey END), 'ad:' || MAX(l.artist)),
                    COUNT(*), SUM(l.ms), MAX(l.art)
             FROM listens l JOIN firsts f ON f.aname = l.aname
             WHERE l.ms >= 30000 AND l.ts >= ?1 AND l.ts < ?2 AND (?3 = '' OR ?3 = l.src OR ?3 = '|' || l.aname OR ?3 = l.src || '|' || l.aname) AND l.artist != ''
                   AND f.f >= ?1 AND f.f < ?2
             GROUP BY l.aname ORDER BY {order} LIMIT ?4"
        );
        let mut st = conn.prepare(&sql)?;
        let rows = st.query_map(params![since, until, src, limit as i64], |r| {
            Ok(StatRow { name: r.get(0)?, sub: String::new(), key: r.get(1)?, plays: r.get::<_, i64>(2)? as u32, ms: r.get::<_, i64>(3)? as u64, art: r.get(4)? })
        })?;
        Ok((artists as u32, tracks as u32, rows.filter_map(|r| r.ok()).collect()))
    }

    /// Dönemin öne çıkanları: geri dönen sanatçı, tek şarkılık tutku, aşılan saat eşiği ve
    /// sayısı eşiği geçen parça.
    #[allow(clippy::field_reassign_with_default)]
    pub fn stats_highlights(&self, since: i64, until: i64, src: &str) -> Result<Highlights> {
        const F: &str = "(?3 = '' OR ?3 = src OR ?3 = '|' || aname OR ?3 = src || '|' || aname)";
        const DISP: &str = "MAX(CASE WHEN instr(artist, ', ') > 0 THEN substr(artist, 1, instr(artist, ', ') - 1) ELSE artist END)";
        let conn = self.conn.lock().unwrap();
        let mut h = Highlights::default();
        // Geri dönüş: dönemde dinlenen ve ondan önceki son dinlemesi en az 90 gün önce olan
        // sanatçılardan dönemde en çok dinleneni (ara gün olarak).
        h.comeback = conn
            .query_row(
                &format!(
                    "WITH cur AS (SELECT aname, {DISP} AS name, MIN(ts) AS f, SUM(ms) AS m FROM listens WHERE ms >= 30000 AND artist != '' AND ts >= ?1 AND ts < ?2 AND {F} GROUP BY aname),
                          bef AS (SELECT aname, MAX(ts) AS l FROM listens WHERE ms >= 30000 AND ts < ?1 AND {F} GROUP BY aname)
                     SELECT cur.name, (cur.f - bef.l) / 86400000 AS gap FROM cur JOIN bef ON bef.aname = cur.aname
                     WHERE cur.f - bef.l >= 90 * 86400000 ORDER BY cur.m DESC LIMIT 1"
                ),
                params![since, until, src],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u32)),
            )
            .ok();
        // Tek şarkılık tutku: en az 5 dinlemenin %80'i ve fazlası tek parçadan.
        h.crush = conn
            .query_row(
                &format!(
                    "WITH t AS (SELECT aname, tkey, {DISP} AS name, MAX(title) AS title, COUNT(*) AS c FROM listens WHERE ms >= 30000 AND artist != '' AND title != '' AND ts >= ?1 AND ts < ?2 AND {F} GROUP BY aname, tkey),
                          a AS (SELECT aname, SUM(c) AS total, MAX(c) AS top FROM t GROUP BY aname)
                     SELECT t.name, t.title, t.c, a.total FROM t JOIN a ON a.aname = t.aname AND t.c = a.top
                     WHERE a.total >= 5 AND t.c * 5 >= a.total * 4 ORDER BY t.c DESC LIMIT 1"
                ),
                params![since, until, src],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)? as u32, r.get::<_, i64>(3)? as u32)),
            )
            .ok();
        // Saat eşiği: bütün zamanların toplamı dönemde hangi eşiği geçti.
        let before: i64 = conn.query_row(&format!("SELECT COALESCE(SUM(ms), 0) FROM listens WHERE ms >= 30000 AND ts < ?1 AND {F}"), params![since, until, src], |r| r.get(0))?;
        let after: i64 = conn.query_row(&format!("SELECT COALESCE(SUM(ms), 0) FROM listens WHERE ms >= 30000 AND ts < ?2 AND {F}"), params![since, until, src], |r| r.get(0))?;
        let hours = |ms: i64| (ms / 3_600_000) as u32;
        h.hours_milestone = [10u32, 25, 50, 100, 250, 500, 1000, 2500, 5000, 10000].into_iter().rev().find(|m| hours(before) < *m && hours(after) >= *m);
        // Dinleme sayısı eşiği geçen parça (25, 50, 100, 250, 500): en büyük eşik.
        let mut st = conn.prepare(&format!(
            "SELECT MAX(title), MAX(artist), SUM(ts < ?1) AS b, COUNT(*) AS a FROM listens WHERE ms >= 30000 AND title != '' AND ts < ?2 AND {F} GROUP BY tkey HAVING a >= 25 ORDER BY a DESC LIMIT 200"
        ))?;
        let rows = st.query_map(params![since, until, src], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)? as u32, r.get::<_, i64>(3)? as u32)))?;
        for (title, artist, b, a) in rows.filter_map(|r| r.ok()) {
            if let Some(m) = [500u32, 250, 100, 50, 25].into_iter().find(|m| b < *m && a >= *m)
                && h.track_milestone.as_ref().is_none_or(|x| x.2 < m)
            {
                h.track_milestone = Some((title, artist, m));
            }
        }
        // Yoğunlaşma: en çok dinlenen 10 sanatçının dinlemelerdeki payı.
        let (top10, all): (i64, i64) = conn.query_row(
            &format!("WITH a AS (SELECT COUNT(*) AS c FROM listens WHERE ms >= 30000 AND artist != '' AND ts >= ?1 AND ts < ?2 AND {F} GROUP BY aname ORDER BY c DESC) SELECT COALESCE((SELECT SUM(c) FROM (SELECT c FROM a LIMIT 10)), 0), COALESCE(SUM(c), 0) FROM a"),
            params![since, until, src],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        h.top10_share = if all > 0 { top10 as f32 / all as f32 } else { 0.0 };
        Ok(h)
    }

    /// Sanatçı yarışı: dönemin en çok dinlenen `n` sanatçısının ay ay sırası (o aydaki bütün
    /// sanatçılar arasında, süreye göre; dinlenmediği ayda `None`). Aylar "YYYY-MM".
    pub fn stats_sprint(&self, since: i64, until: i64, src: &str, n: usize) -> Result<Sprint> {
        const F: &str = "(?3 = '' OR ?3 = src OR ?3 = '|' || aname OR ?3 = src || '|' || aname)";
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(&format!(
            "SELECT strftime('%Y-%m', ts / 1000, 'unixepoch', 'localtime') AS m, aname,
                    MAX(CASE WHEN instr(artist, ', ') > 0 THEN substr(artist, 1, instr(artist, ', ') - 1) ELSE artist END), SUM(ms) AS s
             FROM listens WHERE ms >= 30000 AND artist != '' AND ts >= ?1 AND ts < ?2 AND {F} GROUP BY m, aname ORDER BY m, s DESC"
        ))?;
        let rows: Vec<(String, String, String, i64)> = st.query_map(params![since, until, src], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.filter_map(|r| r.ok()).collect();
        let mut months: Vec<String> = Vec::new();
        let mut totals: HashMap<String, (String, i64)> = HashMap::new();
        for (m, a, name, ms) in &rows {
            if months.last() != Some(m) {
                months.push(m.clone());
            }
            let e = totals.entry(a.clone()).or_insert_with(|| (name.clone(), 0));
            e.1 += ms;
        }
        let mut top: Vec<(String, String, i64)> = totals.into_iter().map(|(a, (name, ms))| (a, name, ms)).collect();
        top.sort_by(|x, y| y.2.cmp(&x.2).then(x.0.cmp(&y.0)));
        top.truncate(n);
        let mut out: Vec<(String, Vec<Option<u32>>)> = top.iter().map(|(_, name, _)| (name.clone(), vec![None; months.len()])).collect();
        let (mut mi, mut rank) = (usize::MAX, 0u32);
        let mut cur_month = String::new();
        for (m, a, _, _) in &rows {
            if *m != cur_month {
                cur_month = m.clone();
                mi = months.iter().position(|x| x == m).unwrap_or(0);
                rank = 0;
            }
            rank += 1;
            if let Some(k) = top.iter().position(|t| t.0 == *a) {
                out[k].1[mi] = Some(rank);
            }
        }
        Ok((months, out))
    }

    /// Servis süzgeciyle ilk dinlemenin zamanı (ms).
    pub fn stats_first(&self, src: &str) -> Result<Option<i64>> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.query_row("SELECT MIN(ts) FROM listens WHERE ms >= 30000 AND (?1 = '' OR ?1 = src OR ?1 = '|' || aname OR ?1 = src || '|' || aname)", params![src], |r| r.get(0))?)
    }

    /// Spotify geçmişini içe aktar; aynı satırlar (zaman + ad + sanatçı) tekrar yazılmaz.
    /// Yeni eklenen satır sayısı döner.
    pub fn import_history(&self, rows: &[crate::history::HistoryRow]) -> Result<usize> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let mut n = 0;
        {
            let mut st = tx.prepare("INSERT OR IGNORE INTO history (ts, ms, title, artist, album, uri) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
            for r in rows {
                n += st.execute(params![r.ts, r.ms as i64, r.title, r.artist, r.album, r.uri])?;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    pub fn clear_history_import(&self) -> Result<()> {
        self.conn.lock().unwrap().execute("DELETE FROM history", [])?;
        Ok(())
    }

    /// Gün gün dinleme (yerel saatle): (gün "YYYY-MM-DD", dinlenen ms, dinleme sayısı), en yeni
    /// önce. Yalnız en az 30 sn dinlenenler.
    pub fn daily_listening(&self, days: u32) -> Result<Vec<(String, u64, u32)>> {
        let conn = self.conn.lock().unwrap();
        let since = now_ms() - days as i64 * 86_400_000;
        let mut st = conn.prepare(
            "SELECT date(started_at / 1000, 'unixepoch', 'localtime') AS d, SUM(listened_ms), COUNT(*)
             FROM plays WHERE listened_ms >= 30000 AND started_at >= ?1 GROUP BY d ORDER BY d DESC",
        )?;
        let rows = st.query_map([since], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64, r.get::<_, i64>(2)? as u32)))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Sanatçı başına dinleme profili: (sanatçı anahtarı, tam dinleme, atlama). Atlama: bir
    /// dakikadan uzun parçanın 30 sn'den kısa dinlenmesi.
    pub fn artist_listening(&self) -> Result<Vec<(String, u32, u32)>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(
            "SELECT CASE WHEN t.artist_id != '' THEN t.artist_id ELSE 'ad:' || t.artist END AS k,
                    SUM(p.listened_ms >= 30000), SUM(p.listened_ms < 30000 AND t.duration_ms > 60000)
             FROM plays p JOIN tracks t ON t.source = p.source AND t.id = p.track_id
             WHERE t.artist != '' GROUP BY k",
        )?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u32, r.get::<_, i64>(2)? as u32)))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// En az iki kez 30 sn dolmadan geçilen parçalar (`Track::like_key` biçiminde).
    pub fn skipped_tracks(&self) -> Result<Vec<String>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(
            "SELECT p.source, p.track_id FROM plays p JOIN tracks t ON t.source = p.source AND t.id = p.track_id
             WHERE p.listened_ms < 30000 AND t.duration_ms > 60000
             GROUP BY p.source, p.track_id HAVING COUNT(*) >= 2",
        )?;
        let rows = st.query_map([], |r| Ok(format!("{}:{}", src_parse(&r.get::<_, String>(0)?).label(), r.get::<_, String>(1)?)))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Dinleme oturumlarındaki geçişler: 15 dakikadan kısa arayla art arda tam dinlenen iki
    /// parça → kaç kez. Anahtarlar `Track::like_key` biçiminde.
    pub fn transitions(&self) -> Result<Vec<(String, String, u32)>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(
            "SELECT prev_src, prev_id, source, track_id, COUNT(*) FROM (
                 SELECT source, track_id, listened_ms, started_at,
                        LAG(source) OVER w AS prev_src, LAG(track_id) OVER w AS prev_id, LAG(started_at) OVER w AS prev_at,
                        LAG(listened_ms) OVER w AS prev_ms
                 FROM plays WINDOW w AS (ORDER BY started_at))
             WHERE prev_id IS NOT NULL AND started_at - prev_at < 900000 AND listened_ms >= 30000 AND prev_ms >= 30000
               AND NOT (prev_src = source AND prev_id = track_id)
             GROUP BY 1, 2, 3, 4",
        )?;
        let key = |s: String, id: String| format!("{}:{id}", src_parse(&s).label());
        let rows = st.query_map([], |r| Ok((key(r.get(0)?, r.get(1)?), key(r.get(2)?, r.get(3)?), r.get::<_, i64>(4)? as u32)))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// En çok dinlenen sanatçılar: (ad, sanatçı anahtarı, çalma sayısı, örnek kapak).
    pub fn top_artists_by_plays(&self, limit: usize) -> Result<Vec<ArtistPlays>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(
            "SELECT t.artist, t.artist_id, COUNT(*) AS n, MAX(t.artwork)
             FROM plays p JOIN tracks t ON t.source = p.source AND t.id = p.track_id
             WHERE p.listened_ms >= 30000 AND t.artist != ''
             GROUP BY CASE WHEN t.artist_id != '' THEN t.artist_id ELSE t.artist END ORDER BY n DESC LIMIT ?1",
        )?;
        let rows = st.query_map([limit as i64], |r| {
            let artist: String = r.get(0)?;
            let id: String = r.get(1)?;
            let first = artist.split(", ").next().unwrap_or(&artist).to_string();
            let key = if id.is_empty() { format!("ad:{artist}") } else { id };
            Ok((first, key, r.get::<_, i64>(2)? as u32, r.get(3)?))
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    // ---------- anahtar/değer ----------

    /// Kayıtlı sözlerde geçen ifade: (parça kimliği, söz JSON'u) adayları. `like` küçük harfli,
    /// ASCII bir kelimedir (SQLite LIKE yalnız ASCII'de büyük/küçük ayırmaz); kesin eşleşme çağıranda.
    pub fn lyric_candidates(&self, like: &str, limit: usize) -> Result<Vec<(String, String)>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare("SELECT key, value FROM kv WHERE key LIKE 'soz_onbellek:%' AND value LIKE ?1 LIMIT ?2")?;
        let rows = st.query_map(params![format!("%{like}%"), limit as i64], |r| {
            let k: String = r.get(0)?;
            Ok((k.trim_start_matches("soz_onbellek:").to_string(), r.get::<_, String>(1)?))
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn get(&self, key: &str) -> Result<Option<String>> {
        if let Some(v) = self.kv_cache.lock().unwrap().get(key) {
            return Ok(v.clone());
        }
        let v: Option<String> = self.conn.lock().unwrap().query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0)).optional()?;
        self.remember(key, v.as_deref());
        Ok(v)
    }

    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "INSERT INTO kv (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
            params![key, value],
        )?;
        self.remember(key, Some(value));
        Ok(())
    }

    fn remember(&self, key: &str, value: Option<&str>) {
        let mut c = self.kv_cache.lock().unwrap();
        if value.is_some_and(|v| v.len() > KV_CACHE_MAX_VALUE) {
            c.remove(key);
            return;
        }
        if c.len() >= KV_CACHE_MAX_KEYS && !c.contains_key(key) {
            c.clear();
        }
        c.insert(key.to_string(), value.map(str::to_string));
    }

    /// Önekle başlayan bütün anahtarlar: (anahtar, değer).
    pub fn kv_prefix(&self, prefix: &str) -> Result<Vec<(String, String)>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare("SELECT key, value FROM kv WHERE key >= ?1 AND key < ?2")?;
        let end = format!("{prefix}\u{10ffff}");
        let rows = st.query_map(params![prefix, end], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn delete(&self, key: &str) -> Result<()> {
        self.conn.lock().unwrap().execute("DELETE FROM kv WHERE key = ?1", [key])?;
        self.remember(key, None);
        Ok(())
    }

    // ---------- parça girişleri ----------

    /// Bu parçanın atlanacak girişi (ms). Bazı yüklemelerin ilk dakikası telif yemesin diye
    /// boş bırakılır; işaretlenen parça her çalışında oradan başlar.
    pub fn intro_skip(&self, t: &Track) -> u64 {
        self.get(&intro_key(t)).ok().flatten().and_then(|v| v.split('\u{1f}').next()?.parse().ok()).unwrap_or(0)
    }

    /// `ms` 0 ise işaret kaldırılır. Etiket yalnız ayarlardaki listede görünür.
    pub fn set_intro_skip(&self, t: &Track, ms: u64) -> Result<()> {
        let key = intro_key(t);
        match ms {
            0 => self.delete(&key),
            ms => self.set(&key, &format!("{ms}\u{1f}{}\u{1f}{}", t.title, t.artist)),
        }
    }

    /// İşaretli bütün girişler: (anahtar, ms, başlık, sanatçı). Ayarlardaki liste için.
    pub fn intro_skips(&self) -> Vec<(String, u64, String, String)> {
        let mut out: Vec<(String, u64, String, String)> = self
            .kv_prefix("giris:")
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(k, v)| {
                let mut p = v.split('\u{1f}');
                let ms: u64 = p.next()?.parse().ok()?;
                Some((k, ms, p.next().unwrap_or_default().to_string(), p.next().unwrap_or_default().to_string()))
            })
            .collect();
        out.sort_by(|a, b| a.2.cmp(&b.2));
        out
    }
}

fn intro_key(t: &Track) -> String {
    format!("giris:{}", t.like_key())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(source: Source, id: &str, title: &str) -> Track {
        Track { title: title.into(), artist: "a".into(), duration_ms: 1000, album: "alb".into(), ..Track::stub(source, id.into()) }
    }

    /// Girişi atlanan parçalar: işaret parçaya bağlı, 0 vermek işareti kaldırır, listede
    /// başlık ve sanatçı da durur (ayarlardaki satır parça kütüphanede olmasa da dolu çıksın).
    #[test]
    fn marked_intros_are_per_track_and_listed() {
        let db = Db::in_memory().unwrap();
        let a = t(Source::SoundCloud, "c1", "At The Gates");
        let b = t(Source::Spotify, "s1", "Başka");
        assert_eq!(db.intro_skip(&a), 0, "işaretlenmemiş parçada atlama yok");
        db.set_intro_skip(&a, 60_000).unwrap();
        assert_eq!(db.intro_skip(&a), 60_000);
        assert_eq!(db.intro_skip(&b), 0, "işaret yalnız o parçaya");
        let list = db.intro_skips();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].1, list[0].2.as_str(), list[0].3.as_str()), (60_000, "At The Gates", "a"));
        db.set_intro_skip(&a, 0).unwrap();
        assert_eq!(db.intro_skip(&a), 0);
        assert!(db.intro_skips().is_empty());
    }

    #[test]
    fn tracks_upsert_and_reload_per_source() {
        let db = Db::in_memory().unwrap();
        db.upsert_tracks(&[t(Source::Spotify, "s1", "eski"), t(Source::SoundCloud, "c1", "sc")]).unwrap();
        db.upsert_tracks(&[t(Source::Spotify, "s1", "yeni"), Track::stub(Source::Spotify, "boş".into())]).unwrap();
        let sp = db.tracks_of(Source::Spotify).unwrap();
        assert_eq!(sp.len(), 1, "meta verisi olmayan stub yazılmamalı");
        assert_eq!(sp["s1"].title, "yeni");
        assert_eq!(sp["s1"].album, "alb");
        assert_eq!(db.tracks_of(Source::SoundCloud).unwrap().len(), 1);
    }

    #[test]
    fn listening_profile_transitions_and_skips() {
        let db = Db::in_memory().unwrap();
        let long = |id: &str| Track { duration_ms: 200_000, ..t(Source::Spotify, id, id) };
        db.upsert_tracks(&[long("a"), long("b"), long("c")]).unwrap();
        // a (tam) → b (tam) → c (atlandı) → c (atlandı); yarım saat sonra a → b yeniden.
        let plays = [("a", 0, 120_000), ("b", 200_000, 150_000), ("c", 400_000, 5_000), ("c", 410_000, 3_000), ("a", 2_400_000, 90_000), ("b", 2_600_000, 90_000)];
        for (id, at, ms) in plays {
            let pid = db.play_started(&long(id), "").unwrap();
            db.play_finished(pid, ms).unwrap();
            db.conn.lock().unwrap().execute("UPDATE plays SET started_at = ?2 WHERE id = ?1", params![pid, at]).unwrap();
        }
        let tr = db.transitions().unwrap();
        assert!(tr.contains(&("Spotify:a".into(), "Spotify:b".into(), 2)), "a→b iki kez: {tr:?}");
        assert!(!tr.iter().any(|(_, to, _)| to == "Spotify:c"), "atlanan parça geçiş sayılmaz");
        assert_eq!(db.skipped_tracks().unwrap(), ["Spotify:c"]);
        let artists = db.artist_listening().unwrap();
        assert_eq!(artists, [("ad:a".to_string(), 4, 2)]);
    }

    #[test]
    fn stats_merge_soundify_and_imported_history() {
        let db = Db::in_memory().unwrap();
        let mut tr = Track { duration_ms: 200_000, artist: "Young Thug, Gunna".into(), artist_id: "spotify:artist:thug".into(), ..t(Source::Spotify, "spotify:track:abc", "Stunna") };
        tr.album = "Album".into();
        db.upsert_tracks(std::slice::from_ref(&tr)).unwrap();
        let pid = db.play_started(&tr, "").unwrap();
        db.play_finished(pid, 120_000).unwrap();
        let rows = crate::history::parse(r#"[{"ts":"2024-03-14T12:34:56Z","ms_played":180000,"master_metadata_track_name":"Stunna","master_metadata_album_artist_name":"Young Thug","master_metadata_album_album_name":"Album","spotify_track_uri":"spotify:track:abc"},
                                            {"ts":"2024-03-15T12:34:56Z","ms_played":90000,"master_metadata_track_name":"Other","master_metadata_album_artist_name":"Future","master_metadata_album_album_name":"X","spotify_track_uri":"spotify:track:x"}]"#);
        assert_eq!(db.import_history(&rows).unwrap(), 2);
        assert_eq!(db.import_history(&rows).unwrap(), 0, "aynı geçmiş ikinci kez yazılmaz");
        let (plays, ms, tracks, artists) = db.stats_totals(0, "").unwrap();
        assert_eq!((plays, ms, tracks, artists), (3, 390_000, 2, 2), "aynı parça ve sanatçı iki kaynakta tek sayılır");
        let top = db.stats_top(0, 0, "", 5).unwrap();
        assert_eq!((top[0].name.as_str(), top[0].plays, top[0].key.as_str()), ("Young Thug", 2, "spotify:artist:thug"));
        let albums = db.stats_top(2, 0, "", 5).unwrap();
        assert_eq!(albums[0].plays, 2, "albüm de iki kaynakta birleşir");
        assert_eq!(db.stats_totals(0, "spotify-gecmis").unwrap().0, 2);
        let (hours, days) = db.stats_clock(0, "").unwrap();
        assert_eq!(hours.iter().sum::<u64>(), 390_000);
        assert_eq!(days.iter().sum::<u64>(), 390_000);
    }

    #[test]
    fn mixed_playlist_keeps_order_and_sources() {
        let db = Db::in_memory().unwrap();
        let id = db.create_playlist("Karışık", "").unwrap();
        db.add_to_playlist(id, &[t(Source::Spotify, "s1", "A"), t(Source::SoundCloud, "c1", "B")]).unwrap();
        db.add_to_playlist(id, &[t(Source::Spotify, "s2", "C")]).unwrap();
        let tracks = db.playlist_tracks(id).unwrap();
        let got: Vec<(Source, &str)> = tracks.iter().map(|t| (t.source, t.title.as_str())).collect();
        assert_eq!(got, vec![(Source::Spotify, "A"), (Source::SoundCloud, "B"), (Source::Spotify, "C")]);
        let added_a = tracks[0].added_at;

        // C'yi başa al, B'yi çıkar: eklenme tarihleri değişmemeli.
        db.reorder_playlist(id, &[2, 0]).unwrap();
        let after = db.playlist_tracks(id).unwrap();
        let titles: Vec<&str> = after.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, vec!["C", "A"]);
        assert_eq!(after[1].added_at, added_a, "sıralama eklenme tarihini korumalı");
        let p = &db.playlists().unwrap()[0];
        assert_eq!((p.id, p.name.as_str(), p.len), (id, "Karışık", 2));

        db.delete_playlist(id).unwrap();
        assert!(db.playlists().unwrap().is_empty());
        assert!(db.playlist_tracks(id).unwrap().is_empty(), "öğeler de silinmeli");
    }

    #[test]
    fn playlist_description_and_duplicate() {
        let db = Db::in_memory().unwrap();
        let id = db.create_playlist("Yol", "uzun yol").unwrap();
        db.add_to_playlist(id, &[t(Source::Spotify, "s1", "A"), t(Source::SoundCloud, "c1", "B")]).unwrap();
        db.update_playlist(id, "Yol 2", "gece sürüşü").unwrap();
        let copy = db.duplicate_playlist(id, "Yol 2 (kopya)").unwrap();
        let pls = db.playlists().unwrap();
        let c = pls.iter().find(|p| p.id == copy).unwrap();
        assert_eq!((c.name.as_str(), c.description.as_str(), c.len), ("Yol 2 (kopya)", "gece sürüşü", 2));
        let a: Vec<(String, Option<i64>)> = db.playlist_tracks(id).unwrap().into_iter().map(|t| (t.id, t.added_at)).collect();
        let b: Vec<(String, Option<i64>)> = db.playlist_tracks(copy).unwrap().into_iter().map(|t| (t.id, t.added_at)).collect();
        assert_eq!(a, b);
        db.delete_playlist(id).unwrap();
        assert_eq!(db.playlist_tracks(copy).unwrap().len(), 2, "kopya bağımsız");
    }

    #[test]
    fn plays_count_only_after_30_seconds() {
        let db = Db::in_memory().unwrap();
        let a = t(Source::Spotify, "s1", "A");
        let b = t(Source::SoundCloud, "c1", "B");
        db.upsert_tracks(&[a.clone(), b.clone()]).unwrap();
        for listened in [40_000, 90_000, 5_000] {
            let p = db.play_started(&a, r#"{"ctx":"Tracks","name":"x"}"#).unwrap();
            db.play_finished(p, listened).unwrap();
        }
        let p = db.play_started(&b, "").unwrap();
        db.play_finished(p, 31_000).unwrap();
        let top = db.top_tracks(10).unwrap();
        assert_eq!(top.iter().map(|(t, n)| (t.title.as_str(), *n)).collect::<Vec<_>>(), vec![("A", 2), ("B", 1)]);
        let recent: Vec<String> = db.recent_tracks(10).unwrap().into_iter().map(|t| t.title).collect();
        assert_eq!(recent.len(), 2, "aynı parça bir kez listelenmeli");
        // 2 sn dinlenip atlanan parça geçmişe düşmez (süresi yazılmamış, yani hâlâ çalan ya da
        // uygulama kapanırken çalan parça düşer).
        let c = t(Source::Spotify, "s9", "Atlanan");
        db.upsert_tracks(std::slice::from_ref(&c)).unwrap();
        let p = db.play_started(&c, "").unwrap();
        db.play_finished(p, 2_000).unwrap();
        let p = db.play_started(&a, "").unwrap();
        db.play_finished(p, 40_000).unwrap();
        let recent: Vec<String> = db.recent_tracks(10).unwrap().into_iter().map(|t| t.title).collect();
        assert!(!recent.contains(&"Atlanan".to_string()), "{recent:?}");
        let ctx = db.recent_contexts(10).unwrap();
        assert_eq!(ctx.len(), 1);
        assert_eq!(ctx[0].1.title, "A");
        let (plays, ms, distinct) = db.listen_stats().unwrap();
        assert_eq!((plays, distinct), (4, 2));
        assert_eq!(ms, 40_000 + 90_000 + 31_000 + 40_000);
        let arts = db.top_artists_by_plays(5).unwrap();
        assert_eq!(arts[0].0, "a");
        assert_eq!(arts[0].2, 4);
    }

    #[test]
    fn migrates_v0_database_without_album_column() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE tracks (source TEXT NOT NULL, id TEXT NOT NULL, title TEXT NOT NULL, artist TEXT NOT NULL,
             duration_ms INTEGER NOT NULL, artwork TEXT, updated_at INTEGER NOT NULL, PRIMARY KEY (source, id));
             INSERT INTO tracks VALUES ('spotify', 'x', 'eski', 'a', 1, NULL, 0);",
        )
        .unwrap();
        let db = Db::init(conn).unwrap();
        let tr = db.tracks_of(Source::Spotify).unwrap();
        assert_eq!(tr["x"].title, "eski");
        assert_eq!(tr["x"].album, "");
    }

    #[test]
    fn kv_cache_follows_writes() {
        let db = Db::in_memory().unwrap();
        assert_eq!(db.get("a").unwrap(), None, "yokluk da önbelleğe girer");
        db.set("a", "1").unwrap();
        assert_eq!(db.get("a").unwrap().as_deref(), Some("1"));
        db.delete("a").unwrap();
        assert_eq!(db.get("a").unwrap(), None);
        let big = "x".repeat(KV_CACHE_MAX_VALUE + 1);
        db.set("b", &big).unwrap();
        assert!(!db.kv_cache.lock().unwrap().contains_key("b"), "büyük değer saklanmaz");
        assert_eq!(db.get("b").unwrap().as_deref(), Some(big.as_str()));
    }

    #[test]
    fn kv_roundtrip() {
        let db = Db::in_memory().unwrap();
        assert_eq!(db.get("x").unwrap(), None);
        db.set("x", "1").unwrap();
        db.set("x", "2").unwrap();
        assert_eq!(db.get("x").unwrap().as_deref(), Some("2"));
    }
}
