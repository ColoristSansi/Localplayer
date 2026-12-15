use std::fs;
use std::path::{Path, PathBuf};

use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{FileType, TaggedFile};
use lofty::prelude::*;
use lofty::tag::{ItemKey, Tag, TagType};
use serde::{Deserialize, Serialize};

/// 读取与音频同目录同名的 `.lrc`（扩展名与文件名不区分大小写），没有则回退音频标签内嵌歌词。
/// `.lrc` 编码先按 UTF-8（自动去 BOM），失败回退 GBK。
pub fn read_for_audio(audio_path: &Path) -> Option<String> {
    read_sidecar(audio_path).or_else(|| read_embedded(audio_path))
}

fn read_sidecar(audio_path: &Path) -> Option<String> {
    let path = find_sidecar(audio_path)?;
    let bytes = fs::read(path).ok()?;
    Some(decode(&bytes))
}

/// 读音频标签里的内嵌歌词；ID3v2 用 USLT（lofty 的 `UnsyncLyrics`），其余格式用 `Lyrics`。
pub fn read_embedded(audio_path: &Path) -> Option<String> {
    let mut file = fs::File::open(audio_path).ok()?;
    let tagged = TaggedFile::read_from(&mut file, ParseOptions::new()).ok()?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
    tag.get_string(ItemKey::Lyrics)
        .or_else(|| tag.get_string(ItemKey::UnsyncLyrics))
        .map(str::to_owned)
}

fn find_sidecar(audio_path: &Path) -> Option<PathBuf> {
    let stem = audio_path.file_stem()?.to_str()?;
    let dir = audio_path.parent()?;
    fs::read_dir(dir).ok()?.flatten().find_map(|entry| {
        let path = entry.path();
        let is_lrc = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lrc"));
        let same_stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case(stem));
        (is_lrc && same_stem && path.is_file()).then_some(path)
    })
}

fn decode(bytes: &[u8]) -> String {
    let (text, _, had_errors) = encoding_rs::UTF_8.decode(bytes);
    if had_errors {
        encoding_rs::GBK.decode(bytes).0.into_owned()
    } else {
        text.into_owned()
    }
}

// ---------- 保存 ----------

/// 编辑器提交的一行：`time` 为毫秒；`time < 0` 表示无时间戳（纯文本保存）。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LyricLine {
    pub time: i64,
    pub text: String,
}

/// 序列化为 LRC（支持混合格式）：带时间戳的行输出 `[mm:ss.xx]文本`，毫秒截断到 10ms，
/// 且这些行之间时间必须严格递增（无时间戳行不参与递增校验）；无时间戳的行（`time < 0`）
/// 输出纯 `文本`；全部行都无时间戳时即为纯文本。空行与换行会被拒绝。
/// 最前面保留原 `.lrc` 的元数据行（`[ti:]`、`[offset:]` 等）。
pub fn serialize_lrc_with_header(lines: &[LyricLine], header: &[String]) -> Result<String, String> {
    if lines.is_empty() {
        return Err("没有可保存的歌词".into());
    }
    let mut out = String::with_capacity(header.len() * 24 + lines.len() * 32);
    for line in header {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let inner = line
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'));
        // 只允许 [字母键:值] 形式，避免通过 header 注入时间戳行或换行
        let valid = inner.is_some_and(|s| {
            s.split_once(':').is_some_and(|(key, _)| {
                !key.is_empty() && key.chars().all(|c| c.is_ascii_alphabetic())
            })
        });
        if line.contains('\n') || line.contains('\r') || !valid {
            return Err("歌词元数据行无效".into());
        }
        out.push_str(line);
        out.push('\n');
    }
    let mut last = -1i64;
    for (i, line) in lines.iter().enumerate() {
        let text = line.text.trim();
        if text.is_empty() {
            return Err(format!("第 {} 行歌词为空", i + 1));
        }
        if text.contains('\n') || text.contains('\r') {
            return Err(format!("第 {} 行包含换行", i + 1));
        }
        if line.time < 0 {
            out.push_str(text);
            out.push('\n');
        } else {
            if line.time <= last {
                return Err("时间戳必须逐行递增".into());
            }
            last = line.time;
            let cs = line.time / 10;
            out.push_str(&format!(
                "[{:02}:{:02}.{:02}]{}\n",
                cs / 6000,
                (cs / 100) % 60,
                cs % 100,
                text
            ));
        }
    }
    Ok(out)
}

/// 写同目录同名 `.lrc`（UTF-8）；已有大小写不同但同名的 `.lrc` 时覆盖它，避免出现两份。
/// 先写临时文件再替换，失败时不截断原有歌词。
pub fn write_sidecar(audio_path: &Path, text: &str) -> Result<PathBuf, String> {
    let path = find_sidecar(audio_path).unwrap_or_else(|| audio_path.with_extension("lrc"));
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("歌词文件名无效")?;
    let tmp = path.with_file_name(format!(".{name}.localplayer-lrc.tmp"));
    fs::write(&tmp, text.as_bytes()).map_err(|e| format!("无法写入歌词文件：{e}"))?;
    if let Err(e) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("无法替换歌词文件：{e}"));
    }
    Ok(path)
}

#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum TagWriteResult {
    Written,
    Unsupported,
    Failed { message: String },
}

#[derive(Debug, Serialize)]
pub struct SaveLyricsResult {
    pub lrc_path: String,
    pub tag: Option<TagWriteResult>,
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

/// 把歌词写入音频标签。先写入同目录临时副本并读回校验，成功后才替换原文件，
/// 任何一步失败都只留下原文件不变。
pub fn write_embedded(audio_path: &Path, text: &str) -> TagWriteResult {
    match write_embedded_inner(audio_path, text) {
        Ok(()) => TagWriteResult::Written,
        Err(TagError::Unsupported) => TagWriteResult::Unsupported,
        Err(TagError::Failed(message)) => TagWriteResult::Failed { message },
    }
}

fn write_embedded_inner(audio_path: &Path, text: &str) -> Result<(), TagError> {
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
        // 先清掉两种歌词键，避免旧格式残留一份与 .lrc 不一致的歌词
        tag.remove_key(ItemKey::Lyrics);
        tag.remove_key(ItemKey::UnsyncLyrics);
        let key = if tag_type == TagType::Id3v2 {
            ItemKey::UnsyncLyrics
        } else {
            ItemKey::Lyrics
        };
        tag.insert_text(key, text.to_string());
        tagged
            .save_to_path(&tmp, WriteOptions::default())
            .map_err(|e| TagError::Failed(format!("写入标签失败：{e}")))?;

        // 读回校验通过后才替换原文件
        let mut check =
            fs::File::open(&tmp).map_err(|e| TagError::Failed(format!("无法校验临时副本：{e}")))?;
        let checked = TaggedFile::read_from(&mut check, ParseOptions::new())
            .map_err(|e| TagError::Failed(format!("无法校验临时副本：{e}")))?;
        let read_back = checked
            .primary_tag()
            .or_else(|| checked.first_tag())
            .and_then(|t| {
                t.get_string(ItemKey::Lyrics)
                    .or_else(|| t.get_string(ItemKey::UnsyncLyrics))
            });
        if read_back != Some(text) {
            return Err(TagError::Failed("内嵌歌词读回不一致".into()));
        }
        Ok(())
    })();

    match result {
        Ok(()) => {
            if let Err(e) = fs::rename(&tmp, audio_path) {
                let _ = fs::remove_file(&tmp);
                return Err(TagError::Failed(format!("替换原文件失败：{e}")));
            }
            Ok(())
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_audio(ext: &str, bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("Song One.{ext}"));
        fs::write(&path, bytes).unwrap();
        (dir, path)
    }

    #[test]
    fn reads_utf8_and_gbk_lrc_case_insensitively() {
        let tmp = tempfile::tempdir().unwrap();
        let audio = tmp.path().join("Song One.flac");
        fs::write(&audio, b"").unwrap();

        fs::write(tmp.path().join("song one.LRC"), "[00:01.00]你好\n").unwrap();
        assert_eq!(read_for_audio(&audio).as_deref(), Some("[00:01.00]你好\n"));

        let (gbk, _, _) = encoding_rs::GBK.encode("[00:02.00]再见");
        fs::write(tmp.path().join("Song One.lrc"), gbk.as_ref()).unwrap();
        assert_eq!(read_for_audio(&audio).as_deref(), Some("[00:02.00]再见"));
    }

    #[test]
    fn missing_lrc_and_tags_return_none() {
        let tmp = tempfile::tempdir().unwrap();
        let audio = tmp.path().join("Song.flac");
        fs::write(&audio, b"").unwrap();
        assert!(read_for_audio(&audio).is_none());
    }

    #[test]
    fn serializes_lrc_as_centiseconds() {
        let lines = vec![
            LyricLine { time: 0, text: "第一行".into() },
            LyricLine { time: 61_234, text: " 第二行 ".into() },
            LyricLine { time: 3_599_999, text: "第三行".into() },
        ];
        assert_eq!(
            serialize_lrc_with_header(&lines, &[]).unwrap(),
            "[00:00.00]第一行\n[01:01.23]第二行\n[59:59.99]第三行\n"
        );
    }

    #[test]
    fn rejects_invalid_lyric_lines() {
        assert!(serialize_lrc_with_header(&[], &[]).is_err());
        let repeated = vec![
            LyricLine { time: 10, text: "a".into() },
            LyricLine { time: 10, text: "b".into() },
        ];
        assert!(serialize_lrc_with_header(&repeated, &[]).is_err());
        let out_of_order_mixed = vec![
            LyricLine { time: 5_000, text: "a".into() },
            LyricLine { time: -1, text: "无时间".into() },
            LyricLine { time: 1_000, text: "b".into() },
        ];
        assert!(serialize_lrc_with_header(&out_of_order_mixed, &[]).is_err());
        let empty = vec![LyricLine { time: 10, text: "  ".into() }];
        assert!(serialize_lrc_with_header(&empty, &[]).is_err());
        let empty_untimed = vec![
            LyricLine { time: 1_000, text: "a".into() },
            LyricLine { time: -1, text: " ".into() },
        ];
        assert!(serialize_lrc_with_header(&empty_untimed, &[]).is_err());
    }

    #[test]
    fn serializes_mixed_lyrics() {
        let lines = vec![
            LyricLine { time: 0, text: "第一行".into() },
            LyricLine { time: -1, text: "无时间行".into() },
            LyricLine { time: 5_000, text: " 第二行 ".into() },
            LyricLine { time: -1, text: "结尾无时间".into() },
        ];
        let header = vec!["[ti:歌名]".to_string()];
        assert_eq!(
            serialize_lrc_with_header(&lines, &header).unwrap(),
            "[ti:歌名]\n[00:00.00]第一行\n无时间行\n[00:05.00]第二行\n结尾无时间\n"
        );
        // 无时间行插在带时间行之间不影响递增校验
        assert_eq!(
            serialize_lrc_with_header(&lines, &[]).unwrap(),
            "[00:00.00]第一行\n无时间行\n[00:05.00]第二行\n结尾无时间\n"
        );
    }

    #[test]
    fn mixed_sidecar_reads_back() {
        let (_dir, audio) = temp_audio("flac", b"");
        let lines = vec![
            LyricLine { time: 1_000, text: "有时间".into() },
            LyricLine { time: -1, text: "无时间".into() },
            LyricLine { time: 3_250, text: "又一行".into() },
        ];
        let text = serialize_lrc_with_header(&lines, &[]).unwrap();
        write_sidecar(&audio, &text).unwrap();
        assert_eq!(
            fs::read_to_string(audio.with_extension("lrc")).unwrap(),
            "[00:01.00]有时间\n无时间\n[00:03.25]又一行\n"
        );
        assert_eq!(
            read_for_audio(&audio).as_deref(),
            Some("[00:01.00]有时间\n无时间\n[00:03.25]又一行\n")
        );
    }

    #[test]
    fn serializes_untimed_lyrics_as_plain_text() {
        let lines = vec![
            LyricLine { time: -1, text: "第一行".into() },
            LyricLine { time: -1, text: " 第二行 ".into() },
        ];
        assert_eq!(
            serialize_lrc_with_header(&lines, &[]).unwrap(),
            "第一行\n第二行\n"
        );
        let header = vec!["[ti:歌名]".to_string(), "[offset:500]".to_string()];
        assert_eq!(
            serialize_lrc_with_header(&lines, &header).unwrap(),
            "[ti:歌名]\n[offset:500]\n第一行\n第二行\n"
        );
        let empty = vec![LyricLine { time: -1, text: "  ".into() }];
        assert!(serialize_lrc_with_header(&empty, &[]).is_err());
        let multiline = vec![LyricLine { time: -1, text: "a\nb".into() }];
        assert!(serialize_lrc_with_header(&multiline, &[]).is_err());
    }

    #[test]
    fn plain_text_sidecar_reads_back() {
        let (_dir, audio) = temp_audio("flac", b"");
        let lines = vec![
            LyricLine { time: -1, text: "没有时间戳".into() },
            LyricLine { time: -1, text: "第二行".into() },
        ];
        let text = serialize_lrc_with_header(&lines, &[]).unwrap();
        write_sidecar(&audio, &text).unwrap();
        assert_eq!(
            fs::read_to_string(audio.with_extension("lrc")).unwrap(),
            "没有时间戳\n第二行\n"
        );
        assert_eq!(read_for_audio(&audio).as_deref(), Some("没有时间戳\n第二行\n"));
    }

    #[test]
    fn preserves_metadata_header_and_rejects_injection() {
        let lines = vec![LyricLine { time: 1_000, text: "第一行".into() }];
        let header = vec!["[ti:歌名]".to_string(), "[offset:500]".to_string()];
        assert_eq!(
            serialize_lrc_with_header(&lines, &header).unwrap(),
            "[ti:歌名]\n[offset:500]\n[00:01.00]第一行\n"
        );
        assert!(serialize_lrc_with_header(&lines, &["[00:01.00]注入".into()]).is_err());
        assert!(serialize_lrc_with_header(&lines, &["[00:01.00]".into()]).is_err());
        assert!(serialize_lrc_with_header(&lines, &["[ti:坏\n行]".into()]).is_err());
    }

    #[test]
    fn writes_sidecar_beside_audio() {
        let (dir, audio) = temp_audio("flac", b"");
        let path = write_sidecar(&audio, "[00:01.00]hi\n").unwrap();
        assert_eq!(path, dir.path().join("Song One.lrc"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "[00:01.00]hi\n");
        assert_eq!(
            fs::read_dir(dir.path()).unwrap().count(),
            2,
            "不应留下临时歌词文件"
        );
    }

    fn tag_duration(path: &Path) -> std::time::Duration {
        let mut file = fs::File::open(path).unwrap();
        TaggedFile::read_from(&mut file, ParseOptions::new())
            .unwrap()
            .properties()
            .duration()
    }

    fn tag_title(path: &Path) -> Option<String> {
        let mut file = fs::File::open(path).ok()?;
        let tagged = TaggedFile::read_from(&mut file, ParseOptions::new()).ok()?;
        tagged
            .primary_tag()
            .and_then(|t| t.get_string(ItemKey::TrackTitle))
            .map(str::to_owned)
    }

    #[test]
    fn embedded_lyrics_roundtrip_for_supported_formats() {
        let text = "[00:01.00]测试歌词\n[00:02.00]Second line\n";
        for (name, ext) in [
            ("mp3", "mp3"),
            ("flac", "flac"),
            ("m4a", "m4a"),
            ("ogg", "ogg"),
        ] {
            let bytes: &[u8] = match name {
                "mp3" => include_bytes!("../tests/fixtures/tiny.mp3"),
                "flac" => include_bytes!("../tests/fixtures/tiny.flac"),
                "m4a" => include_bytes!("../tests/fixtures/tiny.m4a"),
                _ => include_bytes!("../tests/fixtures/tiny.ogg"),
            };
            let (_dir, audio) = temp_audio(ext, bytes);
            assert!(read_embedded(&audio).is_none(), "{ext} 起始不应有歌词");
            assert_eq!(tag_title(&audio).as_deref(), Some("Fixture"));
            let before_duration = tag_duration(&audio);
            assert!(
                matches!(write_embedded(&audio, text), TagWriteResult::Written),
                "{ext} 应写入成功"
            );
            assert_eq!(read_embedded(&audio).as_deref(), Some(text), "{ext} 读回");
            assert_eq!(
                tag_title(&audio).as_deref(),
                Some("Fixture"),
                "{ext} 原有标题标签应保留"
            );
            assert_eq!(tag_duration(&audio), before_duration, "{ext} 音频时长不应变化");
            // 没有 .lrc 时 read_for_audio 回退到内嵌歌词
            assert_eq!(read_for_audio(&audio).as_deref(), Some(text), "{ext} 回退读取");
        }
    }

    #[test]
    fn unsupported_format_only_reads_untouched() {
        let (dir, audio) = temp_audio("wav", include_bytes!("../tests/fixtures/tiny.wav"));
        let before = fs::read(&audio).unwrap();
        assert!(matches!(
            write_embedded(&audio, "[00:01.00]x\n"),
            TagWriteResult::Unsupported
        ));
        assert_eq!(fs::read(&audio).unwrap(), before);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "不应留下临时文件");
    }

    #[test]
    fn sidecar_takes_priority_over_embedded() {
        let (_dir, audio) = temp_audio("mp3", include_bytes!("../tests/fixtures/tiny.mp3"));
        assert!(matches!(
            write_embedded(&audio, "[00:09.00]embedded\n"),
            TagWriteResult::Written
        ));
        fs::write(audio.with_extension("lrc"), "[00:01.00]sidecar\n").unwrap();
        assert_eq!(read_for_audio(&audio).as_deref(), Some("[00:01.00]sidecar\n"));
    }
}
