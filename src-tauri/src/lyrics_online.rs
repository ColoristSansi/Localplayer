use std::time::Duration;

use reqwest::header::REFERER;
use reqwest::Client;
use serde::{Deserialize, Serialize};

const LRCLIB_SEARCH: &str = "https://lrclib.net/api/search";
const NETEASE_SEARCH: &str = "https://music.163.com/api/search/get/web";
const NETEASE_LYRIC: &str = "https://music.163.com/api/song/lyric";
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LyricsCandidate {
    /// `lrclib` 或 `netease`
    pub source: String,
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: i64,
    /// 已知是否含时间戳；网易云要载入歌词后才知道，为 None
    pub synced: Option<bool>,
    /// LRCLIB 直接随搜索结果返回歌词；网易云需再调用 `netease_lyric`
    pub lyrics: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrclibRecord {
    id: i64,
    track_name: String,
    artist_name: String,
    #[serde(default)]
    album_name: String,
    #[serde(default)]
    duration: f64,
    #[serde(default)]
    instrumental: bool,
    #[serde(default)]
    synced_lyrics: Option<String>,
}

#[derive(Debug, Deserialize)]
struct NeteaseSearch {
    #[serde(default)]
    result: Option<NeteaseResult>,
    #[serde(default)]
    code: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct NeteaseResult {
    #[serde(default)]
    songs: Vec<NeteaseSong>,
}

#[derive(Debug, Deserialize)]
struct NeteaseSong {
    id: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    duration: i64,
    #[serde(default, alias = "ar")]
    artists: Vec<NeteaseArtist>,
    #[serde(default, alias = "al")]
    album: Option<NeteaseAlbum>,
}

#[derive(Debug, Deserialize)]
struct NeteaseArtist {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct NeteaseAlbum {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct NeteaseLyricBody {
    #[serde(default)]
    lrc: Option<NeteaseLrc>,
    #[serde(default)]
    nolyric: bool,
    #[serde(default)]
    uncollected: bool,
    #[serde(default)]
    code: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct NeteaseLrc {
    #[serde(default)]
    lyric: String,
}

fn client() -> Result<Client, String> {
    Client::builder()
        .timeout(TIMEOUT)
        .user_agent(concat!("Localplayer/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("无法初始化网络请求：{e}"))
}

fn net_error(context: &str, e: reqwest::Error) -> String {
    if e.is_timeout() {
        format!("{context}请求超时")
    } else if e.is_connect() {
        format!("{context}无法连接网络")
    } else {
        format!("{context}请求失败：{e}")
    }
}

/// 先查 LRCLIB；没有同步歌词再查网易云。只请求固定端点，只发送用户在对话框里确认的字段。
pub async fn search(
    title: &str,
    artist: &str,
    album: &str,
    duration_ms: i64,
) -> Result<Vec<LyricsCandidate>, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("请至少填写歌曲标题".into());
    }
    let client = client()?;
    let lrclib_error = match search_lrclib(&client, title, artist, album, duration_ms).await {
        Ok(found) if !found.is_empty() => return Ok(found),
        Ok(_) => None,
        Err(e) => Some(e),
    };
    match search_netease(&client, title, artist).await {
        Ok(found) if !found.is_empty() => Ok(found),
        // 网易云也没搜到：如果 LRCLIB 其实是请求失败，把失败原因告诉用户，而不是误报“未找到”
        Ok(_) => match lrclib_error {
            Some(lrclib_error) => Err(lrclib_error),
            None => Ok(Vec::new()),
        },
        Err(netease_error) => Err(match lrclib_error {
            Some(lrclib_error) => format!("{lrclib_error}；{netease_error}"),
            None => netease_error,
        }),
    }
}

async fn search_lrclib(
    client: &Client,
    title: &str,
    artist: &str,
    album: &str,
    duration_ms: i64,
) -> Result<Vec<LyricsCandidate>, String> {
    let mut params = vec![("track_name", title.to_string())];
    if !artist.trim().is_empty() {
        params.push(("artist_name", artist.trim().to_string()));
    }
    if !album.trim().is_empty() {
        params.push(("album_name", album.trim().to_string()));
    }
    let resp = client
        .get(LRCLIB_SEARCH)
        .query(&params)
        .send()
        .await
        .map_err(|e| net_error("LRCLIB ", e))?;
    if !resp.status().is_success() {
        return Err(format!("LRCLIB 返回 HTTP {}", resp.status()));
    }
    let records: Vec<LrclibRecord> = resp
        .json()
        .await
        .map_err(|e| format!("LRCLIB 响应解析失败：{e}"))?;
    Ok(lrclib_candidates(records, duration_ms))
}

fn lrclib_candidates(records: Vec<LrclibRecord>, wanted_ms: i64) -> Vec<LyricsCandidate> {
    let mut found: Vec<LyricsCandidate> = records
        .into_iter()
        .filter_map(|record| {
            if record.instrumental {
                return None;
            }
            let lyrics = record.synced_lyrics.filter(|s| !s.trim().is_empty())?;
            Some(LyricsCandidate {
                source: "lrclib".into(),
                id: record.id,
                title: record.track_name,
                artist: record.artist_name,
                album: record.album_name,
                duration_ms: (record.duration * 1000.0).round() as i64,
                synced: Some(true),
                lyrics: Some(lyrics),
            })
        })
        .collect();
    if wanted_ms > 0 {
        found.sort_by_key(|c| (c.duration_ms - wanted_ms).abs());
    }
    found
}

async fn search_netease(
    client: &Client,
    title: &str,
    artist: &str,
) -> Result<Vec<LyricsCandidate>, String> {
    let mut query = title.to_string();
    if !artist.trim().is_empty() {
        query.push(' ');
        query.push_str(artist.trim());
    }
    let params = [
        ("s", query.as_str()),
        ("type", "1"),
        ("offset", "0"),
        ("limit", "10"),
    ];
    let resp = client
        .get(NETEASE_SEARCH)
        .query(&params)
        .header(REFERER, "https://music.163.com/")
        .send()
        .await
        .map_err(|e| net_error("网易云", e))?;
    if !resp.status().is_success() {
        return Err(format!("网易云返回 HTTP {}", resp.status()));
    }
    let body: NeteaseSearch = resp
        .json()
        .await
        .map_err(|e| format!("网易云响应解析失败：{e}"))?;
    netease_search_candidates(body)
}

fn netease_search_candidates(body: NeteaseSearch) -> Result<Vec<LyricsCandidate>, String> {
    if body.result.is_none() {
        // 网易云错误/风控常以 HTTP 200 + {"code":400} 返回，不能让这类响应伪装成“没有结果”
        if let Some(code) = body.code.filter(|code| *code != 200) {
            return Err(format!("网易云搜索失败（code {code}）"));
        }
    }
    Ok(netease_candidates(
        body.result.map(|r| r.songs).unwrap_or_default(),
    ))
}

fn netease_candidates(songs: Vec<NeteaseSong>) -> Vec<LyricsCandidate> {
    songs
        .into_iter()
        .map(|song| LyricsCandidate {
            source: "netease".into(),
            id: song.id,
            title: song.name,
            artist: song
                .artists
                .into_iter()
                .map(|a| a.name)
                .filter(|n| !n.is_empty())
                .collect::<Vec<_>>()
                .join(" / "),
            album: song.album.map(|a| a.name).unwrap_or_default(),
            duration_ms: song.duration,
            synced: None,
            lyrics: None,
        })
        .collect()
}

/// 按网易云歌曲 id 取 LRC 文本。
pub async fn netease_lyric(id: i64) -> Result<String, String> {
    let client = client()?;
    let params = [
        ("id", id.to_string()),
        ("lv", "1".into()),
        ("kv", "1".into()),
        ("tv", "-1".into()),
    ];
    let resp = client
        .get(NETEASE_LYRIC)
        .query(&params)
        .header(REFERER, "https://music.163.com/")
        .send()
        .await
        .map_err(|e| net_error("网易云", e))?;
    if !resp.status().is_success() {
        return Err(format!("网易云返回 HTTP {}", resp.status()));
    }
    let body: NeteaseLyricBody = resp
        .json()
        .await
        .map_err(|e| format!("网易云歌词解析失败：{e}"))?;
    netease_lyric_text(body)
}

fn netease_lyric_text(body: NeteaseLyricBody) -> Result<String, String> {
    if body.uncollected {
        return Err("网易云未提供该歌曲的歌词（可能已下架或需要登录）".into());
    }
    if let Some(code) = body.code.filter(|code| *code != 200) {
        return Err(format!("网易云歌词请求失败（code {code}）"));
    }
    if body.nolyric {
        return Err("该歌曲没有歌词".into());
    }
    let text = body.lrc.map(|l| l.lyric).unwrap_or_default();
    if text.trim().is_empty() {
        return Err("该歌曲没有歌词".into());
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LRCLIB_JSON: &str = r#"[
      {"id": 3, "trackName": "晴天", "artistName": "周杰伦", "albumName": "叶惠美",
       "duration": 300.0, "instrumental": false,
       "syncedLyrics": "[00:30.00]远处的结果\n", "plainLyrics": "远处的结果"},
      {"id": 1, "trackName": "晴天", "artistName": "周杰伦", "albumName": "叶惠美",
       "duration": 270.4, "instrumental": false,
       "syncedLyrics": "[00:28.95]故事的小黄花\n", "plainLyrics": "故事的小黄花"},
      {"id": 2, "trackName": "晴天（伴奏）", "artistName": "周杰伦", "albumName": "叶惠美",
       "duration": 270.0, "instrumental": true,
       "syncedLyrics": "[00:01.00]伴奏\n", "plainLyrics": null},
      {"id": 4, "trackName": "晴天", "artistName": "周杰伦", "albumName": "叶惠美",
       "duration": 270.0, "instrumental": false,
       "syncedLyrics": null, "plainLyrics": "只有纯文本"}
    ]"#;

    #[test]
    fn parses_lrclib_and_keeps_only_synced_lyrics() {
        let records: Vec<LrclibRecord> = serde_json::from_str(LRCLIB_JSON).unwrap();
        let found = lrclib_candidates(records, 270_000);
        assert_eq!(found.len(), 2, "伴奏与纯文本结果应被过滤");
        assert_eq!(found[0].id, 1, "时长最接近的排最前");
        assert_eq!(found[0].source, "lrclib");
        assert_eq!(found[0].synced, Some(true));
        assert_eq!(found[0].duration_ms, 270_400);
        assert_eq!(
            found[0].lyrics.as_deref(),
            Some("[00:28.95]故事的小黄花\n")
        );
        assert_eq!(found[1].id, 3);
    }

    #[test]
    fn parses_netease_search_result() {
        let body: NeteaseSearch = serde_json::from_str(
            r#"{"result":{"songs":[
              {"id": 186016, "name": "晴天", "duration": 269000,
               "artists":[{"name":"周杰伦"},{"name":"合作者"}],
               "album":{"name":"叶惠美"}}
            ]}}"#,
        )
        .unwrap();
        let found = netease_candidates(body.result.unwrap().songs);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].source, "netease");
        assert_eq!(found[0].id, 186016);
        assert_eq!(found[0].artist, "周杰伦 / 合作者");
        assert_eq!(found[0].album, "叶惠美");
        assert_eq!(found[0].duration_ms, 269_000);
        assert_eq!(found[0].synced, None);
        assert!(found[0].lyrics.is_none());
    }

    #[test]
    fn netease_error_responses_are_not_empty_results() {
        let blocked: NeteaseSearch = serde_json::from_str(r#"{"code":400}"#).unwrap();
        assert!(netease_search_candidates(blocked).is_err());

        let empty: NeteaseSearch =
            serde_json::from_str(r#"{"code":200,"result":{"songs":[]}}"#).unwrap();
        assert_eq!(netease_search_candidates(empty).unwrap().len(), 0);
    }

    #[test]
    fn parses_netease_lyric_body() {
        let body: NeteaseLyricBody = serde_json::from_str(
            r#"{"lrc":{"lyric":"[00:01.00]第一行\n[00:02.00]第二行\n"}}"#,
        )
        .unwrap();
        assert_eq!(
            netease_lyric_text(body).unwrap(),
            "[00:01.00]第一行\n[00:02.00]第二行\n"
        );

        let empty: NeteaseLyricBody = serde_json::from_str(r#"{"nolyric":true}"#).unwrap();
        assert!(netease_lyric_text(empty).is_err());
        let blank: NeteaseLyricBody =
            serde_json::from_str(r#"{"lrc":{"lyric":"   "}}"#).unwrap();
        assert!(netease_lyric_text(blank).is_err());
        let uncollected: NeteaseLyricBody =
            serde_json::from_str(r#"{"uncollected":true,"code":200}"#).unwrap();
        let message = netease_lyric_text(uncollected).unwrap_err();
        assert!(message.contains("未提供"), "{message}");
        let blocked: NeteaseLyricBody = serde_json::from_str(r#"{"code":400}"#).unwrap();
        assert!(netease_lyric_text(blocked).is_err());
    }

    /// 需联网手动运行：`cargo test --lib live_search -- --ignored`
    #[test]
    #[ignore]
    fn live_search_reaches_sources() {
        let found =
            tauri::async_runtime::block_on(search("晴天", "周杰伦", "", 270_000)).unwrap();
        assert!(
            found.iter().any(|c| c.source == "lrclib" && c.lyrics.is_some()),
            "LRCLIB 应返回同步歌词"
        );
        let lyric =
            tauri::async_runtime::block_on(netease_lyric(186_016)).expect("网易云歌词接口");
        assert!(lyric.contains('['), "网易云歌词应含时间戳");
    }
}
