use anyhow::Result;
use rusqlite::{params, Connection, TransactionBehavior};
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

fn row_to_track_at(row: &rusqlite::Row, base: usize) -> rusqlite::Result<Track> {
    Ok(Track {
        id: row.get(base)?,
        path: row.get(base + 1)?,
        title: row.get(base + 2)?,
        artist: row.get(base + 3)?,
        album: row.get(base + 4)?,
        album_artist: row.get(base + 5)?,
        genre: row.get(base + 6)?,
        track_no: row.get(base + 7)?,
        disc_no: row.get(base + 8)?,
        duration_ms: row.get(base + 9)?,
        cover: row.get(base + 10)?,
        added_at: row.get(base + 11)?,
    })
}

fn row_to_track(row: &rusqlite::Row) -> rusqlite::Result<Track> {
    row_to_track_at(row, 0)
}

#[derive(Debug, Clone, Serialize)]
pub struct PlaylistSummary {
    pub id: i64,
    pub name: String,
    pub count: i64,
    pub cover: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlaylistEntry {
    pub entry_id: i64,
    #[serde(flatten)]
    pub track: Track,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlaylistSnapshot {
    pub name: String,
    pub paths: Vec<String>,
}

pub fn connect(db_path: &Path) -> Result<Connection> {
    let conn = Connection::open(db_path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(conn)
}

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS tracks (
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
        );
        CREATE TABLE IF NOT EXISTS playlists (
            id INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            created_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS playlist_entries (
            id INTEGER PRIMARY KEY,
            playlist_id INTEGER NOT NULL,
            path TEXT NOT NULL,
            position INTEGER NOT NULL,
            UNIQUE(playlist_id, path)
        );
        CREATE INDEX IF NOT EXISTS idx_playlist_entries ON playlist_entries(playlist_id, position);";

pub fn init(db_path: &Path) -> Result<()> {
    let conn = connect(db_path)?;
    conn.execute_batch(SCHEMA)?;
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

/// 更新标签编辑改动过的字段与其后的 mtime/size；传 `None` 的字段保持原值。
#[allow(clippy::too_many_arguments)]
pub fn update_track_tags(
    conn: &Connection,
    id: i64,
    title: Option<&str>,
    artist: Option<&str>,
    album: Option<&str>,
    album_artist: Option<&str>,
    genre: Option<&str>,
    mtime: i64,
    size: i64,
) -> Result<()> {
    conn.execute(
        "UPDATE tracks SET
           title = COALESCE(?2, title),
           artist = COALESCE(?3, artist),
           album = COALESCE(?4, album),
           album_artist = COALESCE(?5, album_artist),
           genre = COALESCE(?6, genre),
           mtime = ?7, size = ?8
         WHERE id = ?1",
        params![id, title, artist, album, album_artist, genre, mtime, size],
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

// ---------- 播放列表 ----------

pub fn list_playlists(conn: &Connection) -> Result<Vec<PlaylistSummary>> {
    let mut stmt = conn.prepare(
        "SELECT p.id, p.name, COUNT(t.id),
            (SELECT t2.cover FROM playlist_entries e2 JOIN tracks t2 ON t2.path = e2.path
             WHERE e2.playlist_id = p.id ORDER BY e2.position, e2.id LIMIT 1)
         FROM playlists p
         LEFT JOIN playlist_entries e ON e.playlist_id = p.id
         LEFT JOIN tracks t ON t.path = e.path
         GROUP BY p.id
         ORDER BY p.created_at DESC, p.id DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(PlaylistSummary {
            id: r.get(0)?,
            name: r.get(1)?,
            count: r.get(2)?,
            cover: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn create_playlist(conn: &Connection, name: &str) -> Result<i64> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    conn.execute(
        "INSERT INTO playlists (name, created_at) VALUES (?1, ?2)",
        params![name, now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn rename_playlist(conn: &Connection, id: i64, name: &str) -> Result<()> {
    conn.execute("UPDATE playlists SET name = ?2 WHERE id = ?1", params![id, name])?;
    Ok(())
}

/// 删除播放列表并返回快照（名称 + 按顺序的全部路径），供撤销恢复
pub fn delete_playlist(conn: &mut Connection, id: i64) -> Result<PlaylistSnapshot> {
    // 先读后写：用 IMMEDIATE 直接拿写锁，避免 WAL 下读快照升级写事务时 SQLITE_BUSY_SNAPSHOT
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let name: String =
        tx.query_row("SELECT name FROM playlists WHERE id = ?1", [id], |r| r.get(0))?;
    let paths = {
        let mut stmt = tx.prepare(
            "SELECT path FROM playlist_entries WHERE playlist_id = ?1 ORDER BY position, id",
        )?;
        let rows = stmt.query_map([id], |r| r.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    tx.execute("DELETE FROM playlist_entries WHERE playlist_id = ?1", [id])?;
    tx.execute("DELETE FROM playlists WHERE id = ?1", [id])?;
    tx.commit()?;
    Ok(PlaylistSnapshot { name, paths })
}

/// 按快照恢复播放列表（条目顺序与暂时缺失文件的条目一并恢复）
pub fn restore_playlist(conn: &mut Connection, name: &str, paths: &[String]) -> Result<i64> {
    let tx = conn.transaction()?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    tx.execute(
        "INSERT INTO playlists (name, created_at) VALUES (?1, ?2)",
        params![name, now],
    )?;
    let id = tx.last_insert_rowid();
    let mut stmt = tx.prepare(
        "INSERT INTO playlist_entries (playlist_id, path, position) VALUES (?1, ?2, ?3)",
    )?;
    for (i, path) in paths.iter().enumerate() {
        stmt.execute(params![id, path, i as i64])?;
    }
    drop(stmt);
    tx.commit()?;
    Ok(id)
}

pub fn playlist_tracks(conn: &Connection, playlist_id: i64) -> Result<Vec<PlaylistEntry>> {
    let sql = "SELECT e.id, t.id, t.path, t.title, t.artist, t.album, t.album_artist, t.genre,
                      t.track_no, t.disc_no, t.duration_ms, t.cover, t.added_at
               FROM playlist_entries e JOIN tracks t ON t.path = e.path
               WHERE e.playlist_id = ?1 ORDER BY e.position, e.id";
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([playlist_id], |r| {
        Ok(PlaylistEntry {
            entry_id: r.get(0)?,
            track: row_to_track_at(r, 1)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn playlist_add(conn: &Connection, playlist_id: i64, paths: &[String]) -> Result<(i64, i64)> {
    let mut next: i64 = conn.query_row(
        "SELECT COALESCE(MAX(position), -1) + 1 FROM playlist_entries WHERE playlist_id = ?1",
        [playlist_id],
        |r| r.get(0),
    )?;
    let mut stmt = conn.prepare(
        "INSERT OR IGNORE INTO playlist_entries (playlist_id, path, position) VALUES (?1, ?2, ?3)",
    )?;
    let (mut added, mut skipped) = (0, 0);
    for path in paths {
        if stmt.execute(params![playlist_id, path, next])? > 0 {
            added += 1;
            next += 1;
        } else {
            skipped += 1;
        }
    }
    Ok((added, skipped))
}

pub fn playlist_remove_entries(
    conn: &Connection,
    playlist_id: i64,
    entry_ids: &[i64],
) -> Result<()> {
    let mut stmt =
        conn.prepare("DELETE FROM playlist_entries WHERE id = ?1 AND playlist_id = ?2")?;
    for id in entry_ids {
        stmt.execute(params![id, playlist_id])?;
    }
    Ok(())
}

pub fn playlist_reorder(conn: &Connection, playlist_id: i64, entry_ids: &[i64]) -> Result<()> {
    let mut stmt = conn.prepare(
        "UPDATE playlist_entries SET position = ?1 WHERE id = ?2 AND playlist_id = ?3",
    )?;
    for (i, id) in entry_ids.iter().enumerate() {
        stmt.execute(params![i as i64, id, playlist_id])?;
    }
    Ok(())
}

/// 移动到其他播放列表：同一事务内先把条目路径加入目标（按路径去重），
/// 再从源列表按条目 id 移除；任一步失败整体回滚。
pub fn playlist_move(
    conn: &mut Connection,
    source_id: i64,
    target_id: i64,
    entry_ids: &[i64],
) -> Result<(i64, i64)> {
    // 先读后写：用 IMMEDIATE 直接拿写锁，避免 WAL 下读快照升级写事务时 SQLITE_BUSY_SNAPSHOT
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if tx
        .query_row("SELECT 1 FROM playlists WHERE id = ?1", [target_id], |_| Ok(()))
        .is_err()
    {
        anyhow::bail!("目标播放列表不存在");
    }
    let paths = {
        let mut stmt = tx.prepare(
            "SELECT path FROM playlist_entries WHERE id = ?1 AND playlist_id = ?2",
        )?;
        let mut paths = Vec::new();
        for id in entry_ids {
            if let Ok(path) = stmt.query_row(params![id, source_id], |r| r.get::<_, String>(0)) {
                paths.push(path);
            }
        }
        paths
    };
    let (added, skipped) = playlist_add(&tx, target_id, &paths)?;
    {
        let mut stmt =
            tx.prepare("DELETE FROM playlist_entries WHERE id = ?1 AND playlist_id = ?2")?;
        for id in entry_ids {
            stmt.execute(params![id, source_id])?;
        }
    }
    tx.commit()?;
    Ok((added, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn
    }

    fn entry_paths(conn: &Connection, playlist_id: i64) -> Vec<String> {
        let mut stmt = conn
            .prepare("SELECT path FROM playlist_entries WHERE playlist_id = ?1 ORDER BY position, id")
            .unwrap();
        stmt.query_map([playlist_id], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
    }

    fn entry_ids(conn: &Connection, playlist_id: i64) -> Vec<i64> {
        let mut stmt = conn
            .prepare("SELECT id FROM playlist_entries WHERE playlist_id = ?1 ORDER BY position, id")
            .unwrap();
        stmt.query_map([playlist_id], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
    }

    #[test]
    fn update_track_tags_only_changes_given_fields() {
        let conn = test_conn();
        conn.execute(
            "INSERT INTO tracks (path, title, artist, album, album_artist, genre, mtime, size, added_at)
             VALUES ('a.mp3', '旧标题', '旧艺术家', '旧专辑', '旧专辑艺术家', '旧流派', 10, 20, 0)",
            [],
        )
        .unwrap();
        let id: i64 = conn
            .query_row("SELECT id FROM tracks WHERE path = 'a.mp3'", [], |r| r.get(0))
            .unwrap();
        update_track_tags(&conn, id, Some("新标题"), None, Some("新专辑"), None, None, 30, 40)
            .unwrap();
        let tracks = list_tracks(&conn).unwrap();
        let t = &tracks[0];
        assert_eq!(t.title, "新标题");
        assert_eq!(t.artist, "旧艺术家");
        assert_eq!(t.album, "新专辑");
        assert_eq!(t.album_artist, "旧专辑艺术家");
        assert_eq!(t.genre, "旧流派");
    }

    #[test]
    fn playlist_add_dedupes_reorders_and_hides_missing() {
        let mut conn = test_conn();
        let id = create_playlist(&conn, "测试").unwrap();
        let paths = ["a.flac", "b.flac", "c.flac"].map(String::from);

        assert_eq!(playlist_add(&conn, id, &paths).unwrap(), (3, 0));
        assert_eq!(
            playlist_add(&conn, id, &["b.flac".to_string()]).unwrap(),
            (0, 1),
            "重复曲目应被跳过"
        );
        assert_eq!(entry_paths(&conn, id), ["a.flac", "b.flac", "c.flac"]);

        // 曲库中存在 a.flac：只有它能联表返回，缺失的条目保留但不显示
        conn.execute(
            "INSERT INTO tracks (path, title, artist, album, album_artist, genre, duration_ms, added_at)
             VALUES ('a.flac', 'A', 'X', 'Y', 'X', 'G', 1000, 0)",
            [],
        )
        .unwrap();
        assert_eq!(list_playlists(&conn).unwrap()[0].count, 1);
        let visible = playlist_tracks(&conn, id).unwrap();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].track.path, "a.flac");

        let ids = entry_ids(&conn, id);
        playlist_reorder(&conn, id, &[ids[2], ids[0], ids[1]]).unwrap();
        assert_eq!(entry_paths(&conn, id), ["c.flac", "a.flac", "b.flac"]);

        playlist_remove_entries(&conn, id, &[ids[0]]).unwrap();
        assert_eq!(entry_paths(&conn, id), ["c.flac", "b.flac"]);

        let snapshot = delete_playlist(&mut conn, id).unwrap();
        assert_eq!(snapshot.name, "测试");
        assert_eq!(snapshot.paths, ["c.flac", "b.flac"]);
        assert!(list_playlists(&conn).unwrap().is_empty());

        let restored = restore_playlist(&mut conn, &snapshot.name, &snapshot.paths).unwrap();
        assert_eq!(entry_paths(&conn, restored), ["c.flac", "b.flac"]);
    }

    #[test]
    fn playlist_move_adds_to_target_then_removes_from_source() {
        let mut conn = test_conn();
        let a = create_playlist(&conn, "A").unwrap();
        let b = create_playlist(&conn, "B").unwrap();
        playlist_add(&conn, a, &["x.flac".to_string(), "y.flac".to_string()]).unwrap();
        playlist_add(&conn, b, &["y.flac".to_string()]).unwrap();

        let ids = entry_ids(&conn, a);
        assert_eq!(playlist_move(&mut conn, a, b, &ids).unwrap(), (1, 1));
        assert!(entry_paths(&conn, a).is_empty());
        assert_eq!(entry_paths(&conn, b), ["y.flac", "x.flac"]);
    }
}
