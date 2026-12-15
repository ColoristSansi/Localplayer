use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{FileType, TaggedFile};
use lofty::prelude::*;
use lofty::tag::{ItemKey, Tag, TagType};
use serde::{Deserialize, Serialize};

/// 支持写入属性标签的扩展名（与内嵌歌词写入支持集一致：MPEG / FLAC / Vorbis / MP4）。
pub const EDITABLE_EXTS: &[&str] = &["mp3", "flac", "m4a", "mp4", "ogg", "oga"];

/// 要修改的字段；`None` 表示保持该曲目原值，不做改动。
#[derive(Debug, Clone, Default, Deserialize)]
pub struct TagPatch {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
}

impl TagPatch {
    pub fn is_empty(&self) -> bool {
        self.title.is_none()
            && self.artist.is_none()
            && self.album.is_none()
            && self.album_artist.is_none()
            && self.genre.is_none()
    }

    /// 去首尾空白并校验非空、无换行。
    pub fn normalize(self) -> Result<Self, String> {
        Ok(Self {
            title: clean_opt("标题", self.title)?,
            artist: clean_opt("艺术家", self.artist)?,
            album: clean_opt("专辑", self.album)?,
            album_artist: clean_opt("专辑艺术家", self.album_artist)?,
            genre: clean_opt("流派", self.genre)?,
        })
    }
}

fn clean_opt(label: &str, value: Option<String>) -> Result<Option<String>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(format!("{label}不能为空"));
    }
    if trimmed.contains('\n') || trimmed.contains('\r') {
        return Err(format!("{label}不能包含换行"));
    }
    Ok(Some(trimmed.to_string()))
}

#[derive(Debug, Clone, Deserialize)]
pub struct TrackTagEdit {
    pub id: i64,
    #[serde(flatten)]
    pub patch: TagPatch,
}

#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum TagEditOutcome {
    Written,
    Unsupported,
    Failed { message: String },
}

#[derive(Debug, Serialize)]
pub struct TagEditItem {
    pub id: i64,
    pub file_name: String,
    #[serde(flatten)]
    pub outcome: TagEditOutcome,
}

#[derive(Debug, Serialize)]
pub struct TagEditResult {
    pub succeeded: usize,
    pub failed: usize,
    pub items: Vec<TagEditItem>,
}

pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

pub fn is_editable_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .is_some_and(|e| EDITABLE_EXTS.contains(&e.as_str()))
}

/// 探测文件实际格式是否可写标签。无法打开/解析的文件返回 true，交给逐首写入时报告失败，
/// 不影响同一批里其他曲目；能解析但不是可写格式（如改名为 .mp3 的 WAV）返回 false。
pub fn probe_editable(path: &Path) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return true;
    };
    match TaggedFile::read_from(&mut file, ParseOptions::new()) {
        Ok(tagged) => tag_kind(tagged.file_type()).is_some(),
        Err(_) => true,
    }
}

pub fn file_meta(path: &Path) -> Result<(i64, i64), String> {
    let md = fs::metadata(path).map_err(|e| format!("无法读取文件信息：{e}"))?;
    let mtime = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Ok((mtime, md.len() as i64))
}

enum TagError {
    Unsupported,
    Failed(String),
}

fn tag_kind(file_type: FileType) -> Option<TagType> {
    match file_type {
        FileType::Mpeg => Some(TagType::Id3v2),
        FileType::Flac | FileType::Vorbis => Some(TagType::VorbisComments),
        FileType::Mp4 => Some(TagType::Mp4Ilst),
        _ => None,
    }
}

/// 把属性标签写入音频文件。先写入同目录临时副本并读回校验，成功后才替换原文件；
/// 其他标签项（内嵌歌词、封面、音轨号、碟号、年份等）随原标签保留。
pub fn write_tags(audio_path: &Path, patch: &TagPatch) -> TagEditOutcome {
    if patch.is_empty() {
        return TagEditOutcome::Failed {
            message: "没有可保存的改动".into(),
        };
    }
    match write_tags_inner(audio_path, patch) {
        Ok(()) => TagEditOutcome::Written,
        Err(TagError::Unsupported) => TagEditOutcome::Unsupported,
        Err(TagError::Failed(message)) => TagEditOutcome::Failed { message },
    }
}

fn write_tags_inner(audio_path: &Path, patch: &TagPatch) -> Result<(), TagError> {
    let tag_type = {
        let mut file = fs::File::open(audio_path)
            .map_err(|e| TagError::Failed(format!("无法打开音频文件：{e}")))?;
        let tagged = TaggedFile::read_from(&mut file, ParseOptions::new())
            .map_err(|e| TagError::Failed(format!("无法解析音频标签：{e}")))?;
        tag_kind(tagged.file_type()).ok_or(TagError::Unsupported)?
    };

    let name = audio_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| TagError::Failed("音频文件名无效".into()))?;
    let tmp = audio_path.with_file_name(format!(".{name}.localplayer-tag.tmp"));

    let result = (|| {
        fs::copy(audio_path, &tmp)
            .map_err(|e| TagError::Failed(format!("无法创建临时副本：{e}")))?;
        make_writable(&tmp);

        {
            let mut file = fs::File::open(&tmp)
                .map_err(|e| TagError::Failed(format!("无法打开临时副本：{e}")))?;
            let mut tagged = TaggedFile::read_from(&mut file, ParseOptions::new())
                .map_err(|e| TagError::Failed(format!("无法解析临时副本：{e}")))?;
            if tagged.tag(tag_type).is_none() {
                tagged.insert_tag(Tag::new(tag_type));
            }
            let tag = tagged
                .tag_mut(tag_type)
                .ok_or_else(|| TagError::Failed("无法创建标签".into()))?;
            if let Some(v) = &patch.title {
                tag.set_title(v.clone());
            }
            if let Some(v) = &patch.artist {
                tag.set_artist(v.clone());
            }
            if let Some(v) = &patch.album {
                tag.set_album(v.clone());
            }
            if let Some(v) = &patch.album_artist {
                tag.insert_text(ItemKey::AlbumArtist, v.clone());
            }
            if let Some(v) = &patch.genre {
                tag.set_genre(v.clone());
            }
            tagged
                .save_to_path(&tmp, WriteOptions::default())
                .map_err(|e| TagError::Failed(format!("写入标签失败：{e}")))?;
        }

        // 读回校验通过后才替换原文件
        let mut check = fs::File::open(&tmp)
            .map_err(|e| TagError::Failed(format!("无法校验临时副本：{e}")))?;
        let checked = TaggedFile::read_from(&mut check, ParseOptions::new())
            .map_err(|e| TagError::Failed(format!("无法校验临时副本：{e}")))?;
        let tag = checked
            .tag(tag_type)
            .or_else(|| checked.primary_tag())
            .or_else(|| checked.first_tag())
            .ok_or_else(|| TagError::Failed("读回校验失败：没有标签".into()))?;
        let mismatch = |label: &str| TagError::Failed(format!("标签读回不一致：{label}"));
        if let Some(v) = &patch.title {
            if !cow_eq(tag.title(), v) {
                return Err(mismatch("标题"));
            }
        }
        if let Some(v) = &patch.artist {
            if !cow_eq(tag.artist(), v) {
                return Err(mismatch("艺术家"));
            }
        }
        if let Some(v) = &patch.album {
            if !cow_eq(tag.album(), v) {
                return Err(mismatch("专辑"));
            }
        }
        if let Some(v) = &patch.album_artist {
            if tag.get_string(ItemKey::AlbumArtist) != Some(v.as_str()) {
                return Err(mismatch("专辑艺术家"));
            }
        }
        if let Some(v) = &patch.genre {
            if !cow_eq(tag.genre(), v) {
                return Err(mismatch("流派"));
            }
        }
        Ok(())
    })();

    match result {
        Ok(()) => {
            if let Err(e) = fs::rename(&tmp, audio_path) {
                cleanup_tmp(&tmp);
                return Err(TagError::Failed(format!("替换原文件失败：{e}")));
            }
            Ok(())
        }
        Err(e) => {
            cleanup_tmp(&tmp);
            Err(e)
        }
    }
}

/// 复制只读文件时临时副本会继承只读属性；清掉它，保证后续可写与失败时能删除。
fn make_writable(path: &Path) {
    if let Ok(md) = fs::metadata(path) {
        let mut perms = md.permissions();
        if perms.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
            let _ = fs::set_permissions(path, perms);
        }
    }
}

fn cleanup_tmp(path: &Path) {
    make_writable(path);
    let _ = fs::remove_file(path);
}

fn cow_eq(actual: Option<std::borrow::Cow<'_, str>>, expected: &str) -> bool {
    actual.is_some_and(|v| v == expected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lofty::picture::{MimeType, Picture, PictureType};
    use std::path::PathBuf;

    fn temp_audio(ext: &str, bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("Song One.{ext}"));
        fs::write(&path, bytes).unwrap();
        (dir, path)
    }

    fn fixture(name: &str) -> &'static [u8] {
        match name {
            "mp3" => include_bytes!("../tests/fixtures/tiny.mp3"),
            "flac" => include_bytes!("../tests/fixtures/tiny.flac"),
            "m4a" => include_bytes!("../tests/fixtures/tiny.m4a"),
            _ => include_bytes!("../tests/fixtures/tiny.ogg"),
        }
    }

    const BASELINE_LYRICS: &str = "[00:01.00]保留的歌词\n";

    /// 给测试音频写入一套基线标签：五个可编辑字段、歌词、封面、音轨号/碟号/年份/注释。
    fn write_baseline(path: &Path) {
        let mut file = fs::File::open(path).unwrap();
        let mut tagged = TaggedFile::read_from(&mut file, ParseOptions::new()).unwrap();
        let tag_type = tag_kind(tagged.file_type()).unwrap();
        if tagged.tag(tag_type).is_none() {
            tagged.insert_tag(Tag::new(tag_type));
        }
        let is_id3 = tag_type == TagType::Id3v2;
        let tag = tagged.tag_mut(tag_type).unwrap();
        tag.set_title("Original Title".into());
        tag.set_artist("Original Artist".into());
        tag.set_album("Original Album".into());
        tag.set_genre("Original Genre".into());
        tag.insert_text(ItemKey::AlbumArtist, "Original AA".into());
        tag.set_track(3);
        tag.set_disk(1);
        tag.insert_text(ItemKey::RecordingDate, "2020".into());
        tag.insert_text(ItemKey::Comment, "keep comment".into());
        let lyrics_key = if is_id3 {
            ItemKey::UnsyncLyrics
        } else {
            ItemKey::Lyrics
        };
        tag.insert_text(lyrics_key, BASELINE_LYRICS.into());
        tag.push_picture(
            Picture::unchecked(b"cover-bytes".to_vec())
                .pic_type(PictureType::CoverFront)
                .mime_type(MimeType::Png)
                .build(),
        );
        tagged.save_to_path(path, WriteOptions::default()).unwrap();
    }

    fn full_patch() -> TagPatch {
        TagPatch {
            title: Some("新标题".into()),
            artist: Some("甲/乙".into()),
            album: Some("新专辑".into()),
            album_artist: Some("新专辑艺术家".into()),
            genre: Some("流行/摇滚".into()),
        }
    }

    fn read_tag(path: &Path) -> lofty::tag::Tag {
        let mut file = fs::File::open(path).unwrap();
        let tagged = TaggedFile::read_from(&mut file, ParseOptions::new()).unwrap();
        tagged.primary_tag().or_else(|| tagged.first_tag()).unwrap().clone()
    }

    #[test]
    fn tag_roundtrip_keeps_other_tags_for_all_formats() {
        for ext in ["mp3", "flac", "m4a", "ogg"] {
            let (dir, audio) = temp_audio(ext, fixture(ext));
            write_baseline(&audio);
            let before = read_tag(&audio);
            assert_eq!(before.track(), Some(3), "{ext} 基线音轨号");
            assert_eq!(before.disk(), Some(1), "{ext} 基线碟号");
            assert_eq!(
                before.get_string(ItemKey::RecordingDate),
                Some("2020"),
                "{ext} 基线年份"
            );
            assert_eq!(before.pictures().len(), 1, "{ext} 基线封面");

            assert!(
                matches!(write_tags(&audio, &full_patch()), TagEditOutcome::Written),
                "{ext} 应写入成功"
            );
            let after = read_tag(&audio);
            assert_eq!(after.title().as_deref(), Some("新标题"), "{ext} 标题");
            assert_eq!(after.artist().as_deref(), Some("甲/乙"), "{ext} 艺术家");
            assert_eq!(after.album().as_deref(), Some("新专辑"), "{ext} 专辑");
            assert_eq!(
                after.get_string(ItemKey::AlbumArtist),
                Some("新专辑艺术家"),
                "{ext} 专辑艺术家"
            );
            assert_eq!(after.genre().as_deref(), Some("流行/摇滚"), "{ext} 流派");

            // 其他标签原样保留
            assert_eq!(after.track(), Some(3), "{ext} 音轨号保留");
            assert_eq!(after.disk(), Some(1), "{ext} 碟号保留");
            assert_eq!(
                after.get_string(ItemKey::RecordingDate),
                Some("2020"),
                "{ext} 年份保留"
            );
            assert_eq!(
                after.get_string(ItemKey::Comment),
                Some("keep comment"),
                "{ext} 注释保留"
            );
            assert_eq!(after.pictures().len(), 1, "{ext} 封面保留");
            assert_eq!(after.pictures()[0].data(), b"cover-bytes", "{ext} 封面内容保留");
            assert_eq!(
                crate::lyrics::read_embedded(&audio).as_deref(),
                Some(BASELINE_LYRICS),
                "{ext} 内嵌歌词保留"
            );
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "{ext} 不应留下临时文件");
        }
    }

    #[test]
    fn only_patched_fields_change() {
        let (_dir, audio) = temp_audio("mp3", fixture("mp3"));
        write_baseline(&audio);
        let patch = TagPatch {
            album: Some("Only Album".into()),
            ..Default::default()
        };
        assert!(matches!(write_tags(&audio, &patch), TagEditOutcome::Written));
        let tag = read_tag(&audio);
        assert_eq!(tag.title().as_deref(), Some("Original Title"));
        assert_eq!(tag.artist().as_deref(), Some("Original Artist"));
        assert_eq!(tag.genre().as_deref(), Some("Original Genre"));
        assert_eq!(
            tag.get_string(ItemKey::AlbumArtist),
            Some("Original AA")
        );
        assert_eq!(tag.album().as_deref(), Some("Only Album"));
    }

    #[test]
    fn unsupported_format_is_rejected_and_untouched() {
        let (dir, audio) = temp_audio("wav", include_bytes!("../tests/fixtures/tiny.wav"));
        let before = fs::read(&audio).unwrap();
        assert!(matches!(
            write_tags(&audio, &full_patch()),
            TagEditOutcome::Unsupported
        ));
        assert_eq!(fs::read(&audio).unwrap(), before);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "不应留下临时文件");
        assert!(!is_editable_path(&audio));
        assert!(is_editable_path(Path::new("a.MP3")));
    }

    #[test]
    fn failed_write_keeps_original_file() {
        let (dir, audio) = temp_audio("mp3", b"not really an mp3");
        let before = fs::read(&audio).unwrap();
        match write_tags(&audio, &full_patch()) {
            TagEditOutcome::Failed { message } => assert!(message.contains("无法解析")),
            _ => panic!("应返回写入失败"),
        }
        assert_eq!(fs::read(&audio).unwrap(), before);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "不应留下临时文件");
    }

    #[test]
    fn normalize_validates_fields() {
        let p = TagPatch {
            title: Some("  新标题  ".into()),
            artist: Some("  甲 / 乙  ".into()),
            ..Default::default()
        };
        let p = p.normalize().unwrap();
        assert_eq!(p.title.as_deref(), Some("新标题"));
        assert_eq!(p.artist.as_deref(), Some("甲 / 乙"));
        assert!(TagPatch {
            title: Some("   ".into()),
            ..Default::default()
        }
        .normalize()
        .is_err());
        assert!(TagPatch {
            genre: Some("a\nb".into()),
            ..Default::default()
        }
        .normalize()
        .is_err());
    }
}
