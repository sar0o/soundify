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
";

fn now_ms() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn src_str(s: Source) -> &'static str {
    match s {
        Source::Spotify => "spotify",
        Source::SoundCloud => "soundcloud",
    }
}

fn src_parse(s: &str) -> Source {
    if s == "soundcloud" { Source::SoundCloud } else { Source::Spotify }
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
        },
        None => Track::stub(source, id),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct LocalPlaylist {
    pub id: i64,
    pub name: String,
    pub len: usize,
}

/// Bağlantı tek; motor thread'inden kısa işlemlerle kullanılıyor.
pub struct Db {
    conn: Mutex<Connection>,
}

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
        Ok(Self { conn: Mutex::new(conn) })
    }

    // ---------- parçalar ----------

    pub fn upsert_tracks(&self, tracks: &[Track]) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        {
            let mut st = tx.prepare_cached(
                "INSERT INTO tracks (source, id, title, artist, duration_ms, artwork, updated_at, album, artist_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(source, id) DO UPDATE SET title=?3, artist=?4, duration_ms=?5, artwork=?6, updated_at=?7,
                     album = CASE WHEN ?8 = '' THEN album ELSE ?8 END,
                     artist_id = CASE WHEN ?9 = '' THEN artist_id ELSE ?9 END",
            )?;
            let now = now_ms();
            for t in tracks.iter().filter(|t| t.is_loaded()) {
                st.execute(params![src_str(t.source), t.id, t.title, t.artist, t.duration_ms as i64, t.artwork, now, t.album, t.artist_id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Bir kaynağın önbellekteki tüm parçaları (Spotify meta verisini açılışta belleğe almak için).
    pub fn tracks_of(&self, source: Source) -> Result<HashMap<String, Track>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare("SELECT id, title, artist, duration_ms, artwork, album, artist_id FROM tracks WHERE source = ?1")?;
        let rows = st.query_map([src_str(source)], |r| joined_track(r, source, r.get(0)?, 1))?;
        Ok(rows.filter_map(|r| r.ok()).map(|t| (t.id.clone(), t)).collect())
    }

    // ---------- karışık playlist'ler ----------

    pub fn create_playlist(&self, name: &str) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        let now = now_ms();
        conn.execute("INSERT INTO playlists (name, created_at, updated_at) VALUES (?1, ?2, ?2)", params![name, now])?;
        Ok(conn.last_insert_rowid())
    }

    pub fn rename_playlist(&self, id: i64, name: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE playlists SET name = ?2, updated_at = ?3 WHERE id = ?1", params![id, name, now_ms()])?;
        Ok(())
    }

    pub fn delete_playlist(&self, id: i64) -> Result<()> {
        self.conn.lock().unwrap().execute("DELETE FROM playlists WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn playlists(&self) -> Result<Vec<LocalPlaylist>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(
            "SELECT p.id, p.name, (SELECT COUNT(*) FROM playlist_items i WHERE i.playlist_id = p.id)
             FROM playlists p ORDER BY p.updated_at DESC",
        )?;
        let rows = st.query_map([], |r| Ok(LocalPlaylist { id: r.get(0)?, name: r.get(1)?, len: r.get::<_, i64>(2)? as usize }))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Parçaları sona ekler; meta verileri de önbelleğe yazılır ki liste tek başına gösterilebilsin.
    pub fn add_to_playlist(&self, id: i64, tracks: &[Track]) -> Result<()> {
        self.upsert_tracks(tracks)?;
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let mut pos: i64 =
            tx.query_row("SELECT COALESCE(MAX(pos) + 1, 0) FROM playlist_items WHERE playlist_id = ?1", [id], |r| r.get(0))?;
        let now = now_ms();
        for t in tracks {
            tx.execute(
                "INSERT INTO playlist_items (playlist_id, pos, source, track_id, added_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, pos, src_str(t.source), t.id, now],
            )?;
            pos += 1;
        }
        tx.execute("UPDATE playlists SET updated_at = ?2 WHERE id = ?1", params![id, now])?;
        tx.commit()?;
        Ok(())
    }

    /// Listeyi verilen sırayla baştan yazar: silme, taşıma ve yeniden sıralama aynı yoldan geçer.
    pub fn set_playlist_order(&self, id: i64, items: &[(Source, String)]) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM playlist_items WHERE playlist_id = ?1", [id])?;
        let now = now_ms();
        for (pos, (src, tid)) in items.iter().enumerate() {
            tx.execute(
                "INSERT INTO playlist_items (playlist_id, pos, source, track_id, added_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, pos as i64, src_str(*src), tid, now],
            )?;
        }
        tx.execute("UPDATE playlists SET updated_at = ?2 WHERE id = ?1", params![id, now])?;
        tx.commit()?;
        Ok(())
    }

    /// Sıralı parçalar; önbellekte meta verisi olmayanlar boş satır (stub) olarak döner.
    pub fn playlist_tracks(&self, id: i64) -> Result<Vec<Track>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(
            "SELECT i.source, i.track_id, t.title, t.artist, t.duration_ms, t.artwork, t.album, t.artist_id, i.added_at
             FROM playlist_items i LEFT JOIN tracks t ON t.source = i.source AND t.id = i.track_id
             WHERE i.playlist_id = ?1 ORDER BY i.pos",
        )?;
        let rows = st.query_map([id], |r| {
            let mut t = joined_track(r, src_parse(&r.get::<_, String>(0)?), r.get(1)?, 2)?;
            t.added_at = r.get(8)?;
            Ok(t)
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    // ---------- çalma geçmişi ----------

    /// Çalma başladı; dönen kimlikle bitince süre güncellenir.
    pub fn play_started(&self, t: &Track) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO plays (source, track_id, started_at) VALUES (?1, ?2, ?3)",
            params![src_str(t.source), t.id, now_ms()],
        )?;
        Ok(conn.last_insert_rowid())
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
            "SELECT p.source, p.track_id, COUNT(*) AS n, t.title, t.artist, t.duration_ms, t.artwork, t.album, t.artist_id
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

    /// Son çalınan farklı parçalar, en yeni önce.
    pub fn recent_tracks(&self, limit: usize) -> Result<Vec<Track>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(
            "SELECT p.source, p.track_id, MAX(p.started_at) AS m, t.title, t.artist, t.duration_ms, t.artwork, t.album, t.artist_id
             FROM plays p LEFT JOIN tracks t ON t.source = p.source AND t.id = p.track_id
             GROUP BY p.source, p.track_id ORDER BY m DESC LIMIT ?1",
        )?;
        let rows = st.query_map([limit as i64], |r| {
            let mut t = joined_track(r, src_parse(&r.get::<_, String>(0)?), r.get(1)?, 3)?;
            t.added_at = r.get(2)?; // son çalınma
            Ok(t)
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    // ---------- anahtar/değer ----------

    pub fn get(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        self.conn.lock().unwrap().execute(
            "INSERT INTO kv (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
            params![key, value],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(source: Source, id: &str, title: &str) -> Track {
        Track { title: title.into(), artist: "a".into(), duration_ms: 1000, album: "alb".into(), ..Track::stub(source, id.into()) }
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
    fn mixed_playlist_keeps_order_and_sources() {
        let db = Db::in_memory().unwrap();
        let id = db.create_playlist("Karışık").unwrap();
        db.add_to_playlist(id, &[t(Source::Spotify, "s1", "A"), t(Source::SoundCloud, "c1", "B")]).unwrap();
        db.add_to_playlist(id, &[t(Source::Spotify, "s2", "C")]).unwrap();
        let tracks = db.playlist_tracks(id).unwrap();
        let got: Vec<(Source, &str)> = tracks.iter().map(|t| (t.source, t.title.as_str())).collect();
        assert_eq!(got, vec![(Source::Spotify, "A"), (Source::SoundCloud, "B"), (Source::Spotify, "C")]);

        db.set_playlist_order(id, &[(Source::Spotify, "s2".into()), (Source::Spotify, "s1".into())]).unwrap();
        let titles: Vec<String> = db.playlist_tracks(id).unwrap().into_iter().map(|t| t.title).collect();
        assert_eq!(titles, vec!["C", "A"]);
        assert_eq!(db.playlists().unwrap()[0], LocalPlaylist { id, name: "Karışık".into(), len: 2 });

        db.delete_playlist(id).unwrap();
        assert!(db.playlists().unwrap().is_empty());
        assert!(db.playlist_tracks(id).unwrap().is_empty(), "öğeler de silinmeli");
    }

    #[test]
    fn plays_count_only_after_30_seconds() {
        let db = Db::in_memory().unwrap();
        let a = t(Source::Spotify, "s1", "A");
        let b = t(Source::SoundCloud, "c1", "B");
        db.upsert_tracks(&[a.clone(), b.clone()]).unwrap();
        for listened in [40_000, 90_000, 5_000] {
            let p = db.play_started(&a).unwrap();
            db.play_finished(p, listened).unwrap();
        }
        let p = db.play_started(&b).unwrap();
        db.play_finished(p, 31_000).unwrap();
        let top = db.top_tracks(10).unwrap();
        assert_eq!(top.iter().map(|(t, n)| (t.title.as_str(), *n)).collect::<Vec<_>>(), vec![("A", 2), ("B", 1)]);
        let recent: Vec<String> = db.recent_tracks(10).unwrap().into_iter().map(|t| t.title).collect();
        assert_eq!(recent.len(), 2, "aynı parça bir kez listelenmeli");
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
    fn kv_roundtrip() {
        let db = Db::in_memory().unwrap();
        assert_eq!(db.get("x").unwrap(), None);
        db.set("x", "1").unwrap();
        db.set("x", "2").unwrap();
        assert_eq!(db.get("x").unwrap().as_deref(), Some("2"));
    }
}
