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
                "INSERT INTO tracks (source, id, title, artist, duration_ms, artwork, updated_at, album, artist_id, artists)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT(source, id) DO UPDATE SET title=?3, artist=?4, duration_ms=?5, artwork=?6, updated_at=?7,
                     album = CASE WHEN ?8 = '' THEN album ELSE ?8 END,
                     artist_id = CASE WHEN ?9 = '' THEN artist_id ELSE ?9 END,
                     artists = CASE WHEN ?10 = '' AND ?9 = '' THEN artists ELSE ?10 END",
            )?;
            let now = now_ms();
            for t in tracks.iter().filter(|t| t.is_loaded()) {
                st.execute(params![src_str(t.source), t.id, t.title, t.artist, t.duration_ms as i64, t.artwork, now, t.album, t.artist_id, t.artists])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Bir kaynağın önbellekteki tüm parçaları (Spotify meta verisini açılışta belleğe almak için).
    pub fn tracks_of(&self, source: Source) -> Result<HashMap<String, Track>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare("SELECT id, title, artist, duration_ms, artwork, album, artist_id, artists FROM tracks WHERE source = ?1")?;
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
            "SELECT i.source, i.track_id, t.title, t.artist, t.duration_ms, t.artwork, t.album, t.artist_id, t.artists, i.added_at
             FROM playlist_items i LEFT JOIN tracks t ON t.source = i.source AND t.id = i.track_id
             WHERE i.playlist_id = ?1 ORDER BY i.pos",
        )?;
        let rows = st.query_map([id], |r| {
            let mut t = joined_track(r, src_parse(&r.get::<_, String>(0)?), r.get(1)?, 2)?;
            t.added_at = r.get(9)?;
            Ok(t)
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    // ---------- çalma geçmişi ----------

    /// Çalma başladı; dönen kimlikle bitince süre güncellenir. `context`: çalınan bağlamın
    /// JSON'u (ana sayfadaki "son çalınan listeler" için; bağlamsızsa boş).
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
            "SELECT p.context, p.source, p.track_id, MAX(p.started_at) AS m, t.title, t.artist, t.duration_ms, t.artwork, t.album, t.artist_id, t.artists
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
            "SELECT p.source, p.track_id, COUNT(*) AS n, t.title, t.artist, t.duration_ms, t.artwork, t.album, t.artist_id, t.artists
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
            "SELECT p.source, p.track_id, MAX(p.started_at) AS m, t.title, t.artist, t.duration_ms, t.artwork, t.album, t.artist_id, t.artists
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

    /// En çok dinlenen sanatçılar: (ad, sanatçı anahtarı, çalma sayısı, örnek kapak).
    pub fn top_artists_by_plays(&self, limit: usize) -> Result<Vec<(String, String, u32, Option<String>)>> {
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
    fn kv_roundtrip() {
        let db = Db::in_memory().unwrap();
        assert_eq!(db.get("x").unwrap(), None);
        db.set("x", "1").unwrap();
        db.set("x", "2").unwrap();
        assert_eq!(db.get("x").unwrap().as_deref(), Some("2"));
    }
}
