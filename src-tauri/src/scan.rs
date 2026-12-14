use crate::db::{self, UNKNOWN_ALBUM, UNKNOWN_ARTIST, UNKNOWN_GENRE};
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::Accessor;
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use symphonia::core::codecs::CODEC_TYPE_OPUS;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use walkdir::WalkDir;

pub const SUPPORTED_EXTS: &[&str] = &[
    "mp3", "flac", "m4a", "mp4", "aac", "alac", "wav", "ogg", "oga", "aif", "aiff", "caf",
];

/// 可能承载 Opus 的容器；其余格式不探测，避免每次扫描都多开文件。
const CODEC_PROBE_EXTS: &[&str] = &["ogg", "oga", "m4a", "mp4", "caf"];

#[derive(Debug, Clone, Serialize, Default)]
pub struct ScanSummary {
    pub added: i64,
    pub updated: i64,
    pub removed: i64,
    pub total: u64,
    pub skipped: u64,
    pub errors: Vec<String>,
}

pub fn scan(
    db_path: &Path,
    covers_dir: &Path,
    mut on_progress: impl FnMut(u64, u64),
) -> anyhow::Result<ScanSummary> {
    fs::create_dir_all(covers_dir)?;
    let conn = db::connect(db_path)?;
    let folders = db::list_folders(&conn)?;
    let existing = db::existing_meta(&conn)?;
    let mut seen: HashSet<String> = HashSet::new();
    let mut summary = ScanSummary::default();

    let total_files = count_files(&folders);
    for folder in &folders {
        let root = Path::new(folder);
        // 文件夹不存在（例如移动硬盘离线）时保持其曲目不动
        if !root.exists() {
            continue;
        }
        for entry in WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .unwrap_or_default();
            if !SUPPORTED_EXTS.contains(&ext.as_str()) {
                continue;
            }
            let p = path.to_string_lossy().to_string();
            let md = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let mtime = md
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let size = md.len() as i64;
            summary.total += 1;
            let unchanged = matches!(existing.get(&p), Some((em, es)) if *em == mtime && *es == size);
            // 未变化的 ogg 也要探测，确保旧版本误入库的 Opus 条目在重扫时被清理
            let probe = !unchanged || matches!(ext.as_str(), "ogg" | "oga");
            if probe && is_opus(path, &ext) {
                // 不加入 seen：重扫时旧的 Opus 曲目会按清理逻辑移除
                summary.skipped += 1;
                continue;
            }
            seen.insert(p.clone());
            if !unchanged {
                match parse_and_store(&conn, covers_dir, &p, mtime, size) {
                    Ok(is_new) => {
                        if is_new {
                            summary.added += 1
                        } else {
                            summary.updated += 1
                        }
                    }
                    Err(e) => {
                        if summary.errors.len() < 50 {
                            summary.errors.push(format!("{p}: {e}"));
                        }
                    }
                }
            }
            if summary.total % 50 == 0 {
                on_progress(summary.total, total_files);
            }
        }
    }

    // 删除已不存在的曲目：仅清理仍存在的音乐文件夹下的记录
    let mut stale: Vec<i64> = Vec::new();
    for (id, p) in db::all_track_paths(&conn)? {
        if seen.contains(&p) {
            continue;
        }
        let under_existing_folder = folders
            .iter()
            .any(|f| Path::new(f).exists() && p.starts_with(f.as_str()));
        if under_existing_folder {
            stale.push(id);
        }
    }
    db::delete_tracks(&conn, &stale)?;
    summary.removed = stale.len() as i64;

    on_progress(summary.total, total_files);
    Ok(summary)
}

/// 用 Symphonia 探测容器里的实际编解码器：Ogg 里套 Opus 的文件不会被入库
/// （rodio/symphonia 能识别但解不了 Opus，入库后只会播放失败）。
fn is_opus(path: &Path, ext: &str) -> bool {
    if !CODEC_PROBE_EXTS.contains(&ext) {
        return false;
    }
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    hint.with_extension(ext);
    let Ok(probed) = symphonia::default::get_probe().format(
        &hint,
        mss,
        &FormatOptions::default(),
        &MetadataOptions::default(),
    ) else {
        return false;
    };
    probed
        .format
        .default_track()
        .is_some_and(|track| track.codec_params.codec == CODEC_TYPE_OPUS)
}

fn count_files(folders: &[String]) -> u64 {
    let mut n = 0u64;
    for folder in folders {
        let root = Path::new(folder);
        if !root.exists() {
            continue;
        }
        for entry in WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let ext = entry
                .path()
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .unwrap_or_default();
            if SUPPORTED_EXTS.contains(&ext.as_str()) {
                n += 1;
            }
        }
    }
    n
}

fn parse_and_store(
    conn: &rusqlite::Connection,
    covers_dir: &Path,
    path: &str,
    mtime: i64,
    size: i64,
) -> anyhow::Result<bool> {
    let is_new = !db::track_exists(conn, path)?;
    let p = Path::new(path);
    let fallback_title = p
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "未知曲目".to_string());

    let mut title = fallback_title;
    let mut artist = UNKNOWN_ARTIST.to_string();
    let mut album = UNKNOWN_ALBUM.to_string();
    let mut album_artist = UNKNOWN_ARTIST.to_string();
    let mut genre = UNKNOWN_GENRE.to_string();
    let mut track_no: Option<i64> = None;
    let mut disc_no: Option<i64> = None;
    let mut duration_ms = 0i64;
    let mut cover: Option<String> = None;
    let mut readable = false;

    if let Ok(tagged) = lofty::read_from_path(p) {
        readable = true;
        let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
        if let Some(tag) = tag {
            if let Some(v) = tag.title() {
                let v = fix_text(&v);
                if !v.trim().is_empty() {
                    title = v;
                }
            }
            if let Some(v) = tag.artist() {
                let v = fix_text(&v);
                if !v.trim().is_empty() {
                    artist = v.clone();
                    album_artist = v;
                }
            }
            if let Some(v) = tag.album() {
                let v = fix_text(&v);
                if !v.trim().is_empty() {
                    album = v;
                }
            }
            if let Some(v) = tag.genre() {
                let v = fix_text(&v);
                if !v.trim().is_empty() {
                    genre = v;
                }
            }
            track_no = tag.track().map(|v| v as i64);
            disc_no = tag.disk().map(|v| v as i64);
            cover = extract_cover(covers_dir, tag);
        }
        let d = tagged.properties().duration();
        duration_ms = d.as_millis() as i64;
    }

    if duration_ms == 0 {
        if let Some(d) = probe_duration_ms(p) {
            duration_ms = d;
            readable = true;
        }
    }

    // 标签与解码都读不出内容的文件（损坏/伪装扩展名）不入库
    if !readable {
        return Err(anyhow::anyhow!("不是可解析的音频文件"));
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    db::upsert_track(
        conn,
        path,
        &title,
        &artist,
        &album,
        &album_artist,
        &genre,
        track_no,
        disc_no,
        duration_ms,
        cover.as_deref(),
        mtime,
        size,
        now,
    )?;
    Ok(is_new)
}

fn extract_cover(covers_dir: &Path, tag: &lofty::tag::Tag) -> Option<String> {
    let pic = tag.pictures().first()?;
    let data = pic.data();
    if data.is_empty() {
        return None;
    }
    let ext = pic
        .mime_type()
        .and_then(|m| m.ext())
        .unwrap_or("img");
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    data.hash(&mut hasher);
    let name = format!("{:016x}.{}", hasher.finish(), ext);
    let target = covers_dir.join(&name);
    if !target.exists() {
        fs::write(&target, data).ok()?;
    }
    Some(name)
}

fn probe_duration_ms(path: &Path) -> Option<i64> {
    use rodio::Source;
    let file = fs::File::open(path).ok()?;
    let decoder = rodio::Decoder::try_from(file).ok()?;
    decoder.total_duration().map(|d| d.as_millis() as i64)
}

/// 修复 GBK 老标签：某些 ID3 帧按 ISO-8859-1 解码出 Latin-1 乱码字节，
/// 若整串都能映射回单字节且 GBK 解码后含中文，则采用 GBK 结果。
fn fix_text(s: &str) -> String {
    let suspicious = s
        .chars()
        .any(|c| ('\u{80}'..='\u{FF}').contains(&c) || c == '\u{FFFD}');
    if !suspicious {
        return s.to_string();
    }
    if s.chars().all(|c| (c as u32) <= 0xFF) {
        let bytes: Vec<u8> = s.chars().map(|c| c as u32 as u8).collect();
        let (decoded, _, had_errors) = encoding_rs::GBK.decode(&bytes);
        if !had_errors && decoded.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c)) {
            return decoded.into_owned();
        }
    }
    s.replace('\u{FFFD}', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_wav(path: &Path) {
        // 最小可用 PCM WAV：44 字节头 + 1 秒静音（8kHz 单声道 16bit）
        let data_len: u32 = 8000 * 2;
        let mut buf = Vec::with_capacity(44 + data_len as usize);
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&(36 + data_len).to_le_bytes());
        buf.extend_from_slice(b"WAVEfmt ");
        buf.extend_from_slice(&16u32.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
        buf.extend_from_slice(&1u16.to_le_bytes()); // mono
        buf.extend_from_slice(&8000u32.to_le_bytes());
        buf.extend_from_slice(&16000u32.to_le_bytes());
        buf.extend_from_slice(&2u16.to_le_bytes());
        buf.extend_from_slice(&16u16.to_le_bytes());
        buf.extend_from_slice(b"data");
        buf.extend_from_slice(&data_len.to_le_bytes());
        buf.extend(std::iter::repeat_n(0u8, data_len as usize));
        fs::write(path, buf).unwrap();
    }

    #[test]
    fn gbk_mojibake_is_repaired() {
        // "阿兰" 的 GBK 字节 B0 A2 C0 BC 被按 Latin-1 解码后的结果
        let mojibake = String::from_utf8(vec![0xC2, 0xB0, 0xC2, 0xA2, 0xC3, 0x80, 0xC2, 0xBC]).unwrap();
        assert_eq!(fix_text(&mojibake), "阿兰");
        assert_eq!(fix_text("普通标题"), "普通标题");
    }

    #[test]
    fn incremental_scan_add_update_delete() {
        let tmp = tempfile::tempdir().unwrap();
        let music = tmp.path().join("music");
        let covers = tmp.path().join("covers");
        std::fs::create_dir_all(&music).unwrap();
        let db_path = tmp.path().join("test.db");

        let song = music.join("song one.wav");
        write_wav(&song);
        std::fs::write(music.join("notes.txt"), b"not audio").unwrap();
        std::fs::write(music.join("broken.mp3"), [0u8; 64]).unwrap();

        db::init(&db_path).unwrap();
        {
            let conn = db::connect(&db_path).unwrap();
            db::add_folder(&conn, music.to_str().unwrap()).unwrap();
        }

        let s1 = scan(&db_path, &covers, |_, _| {}).unwrap();
        assert_eq!(s1.added, 1);
        assert_eq!(s1.errors.len(), 1, "损坏文件应计入错误而不是入库");
        let conn = db::connect(&db_path).unwrap();
        let tracks = db::list_tracks(&conn).unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].title, "song one"); // 无标签时回退到文件名
        assert!(tracks[0].duration_ms >= 900);
        drop(conn);

        // 无变化的二次扫描不产生更新
        let s2 = scan(&db_path, &covers, |_, _| {}).unwrap();
        assert_eq!((s2.added, s2.updated, s2.removed), (0, 0, 0));

        // 修改文件后应计为更新
        write_wav(&song);
        filetime_bump(&song);
        let s3 = scan(&db_path, &covers, |_, _| {}).unwrap();
        assert_eq!(s3.updated, 1);

        // 删除文件后应清理记录
        std::fs::remove_file(&song).unwrap();
        let s4 = scan(&db_path, &covers, |_, _| {}).unwrap();
        assert_eq!(s4.removed, 1);
        let conn = db::connect(&db_path).unwrap();
        assert!(db::list_tracks(&conn).unwrap().is_empty());
    }

    fn ogg_crc(buf: &[u8]) -> u32 {
        let mut crc = 0u32;
        for &b in buf {
            crc ^= u32::from(b) << 24;
            for _ in 0..8 {
                crc = if crc & 0x8000_0000 != 0 {
                    (crc << 1) ^ 0x04c1_1db7
                } else {
                    crc << 1
                };
            }
        }
        crc
    }

    fn ogg_page(header_type: u8, seq: u32, packet: &[u8]) -> Vec<u8> {
        let mut page = Vec::new();
        page.extend_from_slice(b"OggS");
        page.push(0); // 版本
        page.push(header_type);
        page.extend_from_slice(&0u64.to_le_bytes()); // granule
        page.extend_from_slice(&1u32.to_le_bytes()); // serial
        page.extend_from_slice(&seq.to_le_bytes());
        page.extend_from_slice(&[0; 4]); // crc 占位
        if packet.is_empty() {
            page.push(0);
        } else {
            page.push(1); // page_segments
            page.push(packet.len() as u8);
            page.extend_from_slice(packet);
        }
        let crc = ogg_crc(&page);
        page[22..26].copy_from_slice(&crc.to_le_bytes());
        page
    }

    /// 最小可被 Symphonia 探测的 Ogg Opus 文件
    fn opus_sample() -> Vec<u8> {
        // OpusHead：标识 + 版本 + 声道 + preskip + 采样率 + 增益 + 声道映射
        let mut head = b"OpusHead".to_vec();
        head.extend_from_slice(&[1, 2, 0x38, 0x01, 0x80, 0xbb, 0, 0, 0, 0, 0]);
        // OpusTags：标识 + 空 vendor + 0 条注释
        let mut tags = b"OpusTags".to_vec();
        tags.extend_from_slice(&[0; 8]);
        let mut bytes = ogg_page(0x02, 0, &head);
        bytes.extend(ogg_page(0, 1, &tags));
        bytes.extend(ogg_page(0, 2, &[0x00])); // 一个最小音频包，探测需要
        bytes.extend(ogg_page(0x04, 3, &[]));
        bytes
    }

    #[test]
    fn opus_codec_is_detected() {
        let tmp = tempfile::tempdir().unwrap();
        let opus = tmp.path().join("song.ogg");
        fs::write(&opus, opus_sample()).unwrap();
        assert!(is_opus(&opus, "ogg"));

        let garbage = tmp.path().join("garbage.ogg");
        fs::write(&garbage, b"OggS not really audio").unwrap();
        assert!(!is_opus(&garbage, "ogg"));
        // 不在探测范围内的容器不打开文件
        assert!(!is_opus(&garbage, "mp3"));
    }

    #[test]
    fn scan_skips_opus_and_removes_stale_entry() {
        let tmp = tempfile::tempdir().unwrap();
        let music = tmp.path().join("music");
        let covers = tmp.path().join("covers");
        std::fs::create_dir_all(&music).unwrap();
        let song = music.join("song.ogg");
        fs::write(&song, opus_sample()).unwrap();
        let db_path = tmp.path().join("test.db");

        db::init(&db_path).unwrap();
        {
            let conn = db::connect(&db_path).unwrap();
            db::add_folder(&conn, music.to_str().unwrap()).unwrap();
            // 模拟旧版本误入库的 Opus 条目：mtime/size 与文件一致，属于「未变化」
            let md = fs::metadata(&song).unwrap();
            let mtime = md
                .modified()
                .unwrap()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs() as i64;
            db::upsert_track(
                &conn,
                song.to_str().unwrap(),
                "song",
                "artist",
                "album",
                "artist",
                "genre",
                None,
                None,
                1000,
                None,
                mtime,
                md.len() as i64,
                0,
            )
            .unwrap();
        }

        let summary = scan(&db_path, &covers, |_, _| {}).unwrap();
        assert_eq!(summary.skipped, 1);
        assert_eq!(summary.added, 0);
        assert_eq!(summary.removed, 1);
        let conn = db::connect(&db_path).unwrap();
        assert!(db::list_tracks(&conn).unwrap().is_empty());
    }

    fn filetime_bump(path: &Path) {
        // 文件系统时间戳粒度可能为 1 秒，强制把 mtime 前进 2 秒
        let f = fs::File::options().write(true).open(path).unwrap();
        let t = fs::metadata(path).unwrap().modified().unwrap() + std::time::Duration::from_secs(2);
        f.set_modified(t).unwrap();
    }
}
