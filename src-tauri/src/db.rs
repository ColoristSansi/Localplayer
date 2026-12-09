use anyhow::Result;
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

pub const UNKNOWN_ARTIST: &str = "未知艺术家";
pub const UNKNOWN_ALBUM: &str = "未知专辑";
pub const UNKNOWN_GENRE: &str = "未知流派";

#[derive(Debug, Clone, Serialize)]
pub struct Track {
    pub id: i64,
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub track_no: Option<i64>,
    pub disc_no: Option<i64>,
    pub duration_ms: i64,
    pub cover: Option<String>,
    pub added_at: i64,
}

const TRACK_COLS: &str =
    "id, path, title, artist, album, album_artist, genre, track_no, disc_no, duration_ms, cover, added_at";

fn row_to_track(row: &rusqlite::Row) -> rusqlite::Result<Track> {
    Ok(Track {
        id: row.get(0)?,
        path: row.get(1)?,
        title: row.get(2)?,
        artist: row.get(3)?,
        album: row.get(4)?,
        album_artist: row.get(5)?,
        genre: row.get(6)?,
        track_no: row.get(7)?,
        disc_no: row.get(8)?,
        duration_ms: row.get(9)?,
        cover: row.get(10)?,
        added_at: row.get(11)?,
    })
}

pub fn connect(db_path: &Path) -> Result<Connection> {
    let conn = Connection::open(db_path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(conn)
}

pub fn init(db_path: &Path) -> Result<()> {
    let conn = connect(db_path)?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS tracks (
            id INTEGER PRIMARY KEY,
            path TEXT NOT NULL UNIQUE,
            title TEXT NOT NULL,
            artist TEXT NOT NULL,
            album TEXT NOT NULL,
            album_artist TEXT NOT NULL,
            genre TEXT NOT NULL,
            track_no INTEGER,
            disc_no INTEGER,
            duration_ms INTEGER NOT NULL DEFAULT 0,
            cover TEXT,
            mtime INTEGER NOT NULL DEFAULT 0,
            size INTEGER NOT NULL DEFAULT 0,
            added_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_tracks_path ON tracks(path);
        CREATE TABLE IF NOT EXISTS folders (
            id INTEGER PRIMARY KEY,
            path TEXT NOT NULL UNIQUE
        );
        CREATE TABLE IF NOT EXISTS kv (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );",
    )?;
    Ok(())
}

pub fn list_tracks(conn: &Connection) -> Result<Vec<Track>> {
    let sql = format!(
        "SELECT {TRACK_COLS} FROM tracks ORDER BY artist COLLATE NOCASE, album COLLATE NOCASE, COALESCE(disc_no,0), COALESCE(track_no,0), title COLLATE NOCASE"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], row_to_track)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn tracks_by_ids(conn: &Connection, ids: &[i64]) -> Result<Vec<Track>> {
    let mut by_id: HashMap<i64, Track> = HashMap::new();
    let sql = format!("SELECT {TRACK_COLS} FROM tracks WHERE id = ?1");
    let mut stmt = conn.prepare(&sql)?;
    for id in ids {
        if let Ok(t) = stmt.query_row([id], row_to_track) {
            by_id.insert(*id, t);
        }
    }
    Ok(ids.iter().filter_map(|id| by_id.remove(id)).collect())
}

pub fn track_exists(conn: &Connection, path: &str) -> Result<bool> {
    let mut stmt = conn.prepare("SELECT 1 FROM tracks WHERE path = ?1")?;
    Ok(stmt.exists([path])?)
}

pub fn existing_meta(conn: &Connection) -> Result<HashMap<String, (i64, i64)>> {
    let mut stmt = conn.prepare("SELECT path, mtime, size FROM tracks")?;
    let rows = stmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, (r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))
    })?;
    let mut map = HashMap::new();
    for row in rows {
        let (path, meta) = row?;
        map.insert(path, meta);
    }
    Ok(map)
}

#[allow(clippy::too_many_arguments)]
pub fn upsert_track(
    conn: &Connection,
    path: &str,
    title: &str,
    artist: &str,
    album: &str,
    album_artist: &str,
    genre: &str,
    track_no: Option<i64>,
    disc_no: Option<i64>,
    duration_ms: i64,
    cover: Option<&str>,
    mtime: i64,
    size: i64,
    added_at: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO tracks (path, title, artist, album, album_artist, genre, track_no, disc_no, duration_ms, cover, mtime, size, added_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
         ON CONFLICT(path) DO UPDATE SET
           title=excluded.title, artist=excluded.artist, album=excluded.album,
           album_artist=excluded.album_artist, genre=excluded.genre,
           track_no=excluded.track_no, disc_no=excluded.disc_no,
           duration_ms=excluded.duration_ms, cover=excluded.cover,
           mtime=excluded.mtime, size=excluded.size",
        params![
            path, title, artist, album, album_artist, genre, track_no, disc_no, duration_ms,
            cover, mtime, size, added_at
        ],
    )?;
    Ok(())
}

pub fn delete_tracks(conn: &Connection, ids: &[i64]) -> Result<()> {
    let mut stmt = conn.prepare("DELETE FROM tracks WHERE id = ?1")?;
    for id in ids {
        stmt.execute([id])?;
    }
    Ok(())
}

pub fn all_track_paths(conn: &Connection) -> Result<Vec<(i64, String)>> {
    let mut stmt = conn.prepare("SELECT id, path FROM tracks")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn list_folders(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT path FROM folders ORDER BY path")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn add_folder(conn: &Connection, path: &str) -> Result<()> {
    conn.execute("INSERT OR IGNORE INTO folders (path) VALUES (?1)", [path])?;
    Ok(())
}

pub fn remove_folder(conn: &Connection, path: &str) -> Result<()> {
    conn.execute("DELETE FROM folders WHERE path = ?1", [path])?;
    Ok(())
}

pub fn delete_tracks_under(conn: &Connection, prefix: &str) -> Result<usize> {
    let like = format!("{}%", prefix);
    Ok(conn.execute("DELETE FROM tracks WHERE path LIKE ?1", [like])?)
}

pub fn kv_get(conn: &Connection, key: &str) -> Result<Option<String>> {
    let mut stmt = conn.prepare("SELECT value FROM kv WHERE key = ?1")?;
    let mut rows = stmt.query([key])?;
    Ok(rows.next()?.map(|r| r.get::<_, String>(0)).transpose()?)
}

pub fn kv_set(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO kv (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [key, value],
    )?;
    Ok(())
}
