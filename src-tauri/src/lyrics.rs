use std::fs;
use std::path::Path;

/// 读取与音频同目录同名的 `.lrc`（扩展名与文件名不区分大小写），没有则返回 None。
/// 编码先按 UTF-8（自动去 BOM），失败回退 GBK。
pub fn read_for_audio(audio_path: &Path) -> Option<String> {
    let stem = audio_path.file_stem()?.to_str()?;
    let dir = audio_path.parent()?;
    let lrc = fs::read_dir(dir).ok()?.flatten().find_map(|entry| {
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
    })?;
    let bytes = fs::read(lrc).ok()?;
    Some(decode(&bytes))
}

fn decode(bytes: &[u8]) -> String {
    let (text, _, had_errors) = encoding_rs::UTF_8.decode(bytes);
    if had_errors {
        encoding_rs::GBK.decode(bytes).0.into_owned()
    } else {
        text.into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn missing_lrc_returns_none() {
        let tmp = tempfile::tempdir().unwrap();
        let audio = tmp.path().join("Song.flac");
        fs::write(&audio, b"").unwrap();
        assert!(read_for_audio(&audio).is_none());
    }
}
