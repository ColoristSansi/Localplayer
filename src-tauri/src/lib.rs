mod db;
mod lyrics;
mod lyrics_online;
mod player;
mod scan;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use player::{PlayerEngine, PlayerSnapshot, QueueTrack, Repeat};

pub struct AppState {
    pub db_path: PathBuf,
    pub covers_dir: PathBuf,
    pub engine: Arc<PlayerEngine>,
    pub scanning: Arc<AtomicBool>,
}

#[derive(Serialize)]
struct AppInfo {
    version: String,
    data_dir: String,
    covers_dir: String,
}

fn ok<T>(r: anyhow::Result<T>) -> Result<T, String> {
    r.map_err(|e| e.to_string())
}

// ---------- 曲库 ----------

#[tauri::command]
fn list_tracks(state: State<'_, AppState>) -> Result<Vec<db::Track>, String> {
    let conn = ok(db::connect(&state.db_path))?;
    ok(db::list_tracks(&conn))
}

#[tauri::command]
fn get_app_info(state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        data_dir: state.db_path.parent().unwrap_or(&state.db_path).display().to_string(),
        covers_dir: state.covers_dir.display().to_string(),
    }
}

#[tauri::command]
fn list_folders(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let conn = ok(db::connect(&state.db_path))?;
    ok(db::list_folders(&conn))
}

#[tauri::command]
fn add_folder(app: AppHandle, state: State<'_, AppState>, path: String) -> Result<(), String> {
    if !std::path::Path::new(&path).is_dir() {
        return Err("不是有效的文件夹".into());
    }
    let conn = ok(db::connect(&state.db_path))?;
    ok(db::add_folder(&conn, &path))?;
    spawn_scan(&app, &state);
    Ok(())
}

#[tauri::command]
fn remove_folder(app: AppHandle, state: State<'_, AppState>, path: String) -> Result<(), String> {
    let conn = ok(db::connect(&state.db_path))?;
    ok(db::remove_folder(&conn, &path))?;
    ok(db::delete_tracks_under(&conn, &path))?;
    let _ = app.emit("library:changed", ());
    Ok(())
}

#[tauri::command]
fn rescan(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    spawn_scan(&app, &state);
    Ok(())
}

#[tauri::command]
fn is_scanning(state: State<'_, AppState>) -> bool {
    state.scanning.load(Ordering::SeqCst)
}

#[tauri::command]
fn reveal_in_explorer(path: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(format!("/select,{path}"))
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
    }
    Ok(())
}

// ---------- 歌词 ----------

/// 只接受曲库中的曲目 id，路径由数据库给出，不接受前端传任意路径。
#[tauri::command]
fn track_lyrics(state: State<'_, AppState>, id: i64) -> Result<Option<String>, String> {
    let conn = ok(db::connect(&state.db_path))?;
    let tracks = ok(db::tracks_by_ids(&conn, &[id]))?;
    let Some(track) = tracks.first() else {
        return Ok(None);
    };
    Ok(lyrics::read_for_audio(Path::new(&track.path)))
}

/// 保存歌词：先写同目录 `.lrc`，再按用户选择写音频标签（失败只影响标签，`.lrc` 已保存）。
#[tauri::command]
fn save_lyrics(
    state: State<'_, AppState>,
    id: i64,
    lines: Vec<lyrics::LyricLine>,
    write_tag: bool,
    header: Vec<String>,
) -> Result<lyrics::SaveLyricsResult, String> {
    let conn = ok(db::connect(&state.db_path))?;
    let tracks = ok(db::tracks_by_ids(&conn, &[id]))?;
    let Some(track) = tracks.first() else {
        return Err("曲目不存在".into());
    };
    let text = lyrics::serialize_lrc_with_header(&lines, &header)?;
    let audio = Path::new(&track.path);
    let lrc_path = lyrics::write_sidecar(audio, &text)?;
    let tag = write_tag.then(|| lyrics::write_embedded(audio, &text));
    Ok(lyrics::SaveLyricsResult {
        lrc_path: lrc_path.display().to_string(),
        tag,
    })
}

/// 在线搜索歌词：先 LRCLIB，未命中再网易云。只有用户点击才发起请求。
#[tauri::command]
async fn search_lyrics(
    title: String,
    artist: String,
    album: String,
    duration_ms: i64,
) -> Result<Vec<lyrics_online::LyricsCandidate>, String> {
    lyrics_online::search(&title, &artist, &album, duration_ms).await
}

/// 按网易云歌曲 id 取 LRC（只用于用户选中的单条结果）。
#[tauri::command]
async fn netease_lyrics(id: i64) -> Result<String, String> {
    lyrics_online::netease_lyric(id).await
}

fn spawn_scan(app: &AppHandle, state: &AppState) {
    if state.scanning.swap(true, Ordering::SeqCst) {
        return;
    }
    let db_path = state.db_path.clone();
    let covers_dir = state.covers_dir.clone();
    let scanning = state.scanning.clone();
    let app = app.clone();
    std::thread::spawn(move || run_scan(app, db_path, covers_dir, scanning));
}

fn run_scan(
    app: AppHandle,
    db_path: PathBuf,
    covers_dir: PathBuf,
    scanning: Arc<AtomicBool>,
) {
    let has_folders = db::connect(&db_path)
        .and_then(|c| db::list_folders(&c))
        .map(|f| !f.is_empty())
        .unwrap_or(false);
    if !has_folders {
        scanning.store(false, Ordering::SeqCst);
        return;
    }
    let app2 = app.clone();
    let result = scan::scan(&db_path, &covers_dir, move |scanned, total| {
        let _ = app2.emit(
            "scan:progress",
            serde_json::json!({ "scanned": scanned, "total": total }),
        );
    });
    scanning.store(false, Ordering::SeqCst);
    match result {
        Ok(summary) => {
            let _ = app.emit("scan:done", summary);
        }
        Err(e) => {
            let _ = app.emit("scan:done", serde_json::json!({ "error": e.to_string() }));
        }
    }
}

// ---------- 播放 ----------

fn resolve_queue(state: &AppState, ids: &[i64]) -> Result<Vec<QueueTrack>, String> {
    let conn = ok(db::connect(&state.db_path))?;
    let tracks = ok(db::tracks_by_ids(&conn, ids))?;
    Ok(tracks.iter().map(QueueTrack::from_track).collect())
}

#[tauri::command]
fn player_state(state: State<'_, AppState>) -> PlayerSnapshot {
    state.engine.snapshot()
}

#[tauri::command]
fn play_queue(state: State<'_, AppState>, ids: Vec<i64>, start: usize) -> Result<(), String> {
    let queue = resolve_queue(&state, &ids)?;
    ok(state.engine.play_queue(queue, start))
}

#[tauri::command]
fn play_shuffled(state: State<'_, AppState>, ids: Vec<i64>) -> Result<(), String> {
    let queue = resolve_queue(&state, &ids)?;
    ok(state.engine.play_shuffled(queue))
}

#[tauri::command]
fn enqueue(state: State<'_, AppState>, ids: Vec<i64>) -> Result<(), String> {
    let queue = resolve_queue(&state, &ids)?;
    ok(state.engine.enqueue(queue))
}

#[tauri::command]
fn toggle_play(state: State<'_, AppState>) -> Result<(), String> {
    ok(state.engine.toggle())
}

#[tauri::command]
fn next_track(state: State<'_, AppState>) -> Result<(), String> {
    ok(state.engine.next())
}

#[tauri::command]
fn prev_track(state: State<'_, AppState>) -> Result<(), String> {
    ok(state.engine.prev())
}

#[tauri::command]
fn seek(state: State<'_, AppState>, ms: u64) -> Result<(), String> {
    ok(state.engine.seek_ms(ms))
}

#[tauri::command]
fn set_volume(state: State<'_, AppState>, volume: f32) -> Result<(), String> {
    ok(state.engine.set_volume(volume))
}

#[tauri::command]
fn set_repeat(state: State<'_, AppState>, mode: String) -> Result<(), String> {
    let r = match mode.as_str() {
        "off" => Repeat::Off,
        "all" => Repeat::All,
        "one" => Repeat::One,
        _ => return Err("无效的循环模式".into()),
    };
    state.engine.set_repeat(r);
    Ok(())
}

#[tauri::command]
fn set_shuffle(state: State<'_, AppState>, on: bool) -> Result<(), String> {
    state.engine.set_shuffle(on);
    Ok(())
}

#[tauri::command]
fn set_gapless(state: State<'_, AppState>, on: bool) {
    state.engine.set_gapless(on);
}

#[tauri::command]
fn set_crossfade(state: State<'_, AppState>, on: bool, seconds: u64) {
    state.engine.set_crossfade(on, seconds);
}

#[tauri::command]
fn queue_remove(state: State<'_, AppState>, index: usize) -> Result<(), String> {
    ok(state.engine.remove_index(index))
}

#[tauri::command]
fn queue_jump(state: State<'_, AppState>, index: usize) -> Result<(), String> {
    ok(state.engine.jump_to(index))
}

#[tauri::command]
fn queue_clear(state: State<'_, AppState>) -> Result<(), String> {
    state.engine.clear_queue();
    Ok(())
}

// ---------- 播放列表 ----------

#[derive(Serialize)]
struct PlaylistAddResult {
    added: i64,
    skipped: i64,
}

#[tauri::command]
fn list_playlists(state: State<'_, AppState>) -> Result<Vec<db::PlaylistSummary>, String> {
    let conn = ok(db::connect(&state.db_path))?;
    ok(db::list_playlists(&conn))
}

#[tauri::command]
fn playlist_tracks(
    state: State<'_, AppState>,
    playlist_id: i64,
) -> Result<Vec<db::PlaylistEntry>, String> {
    let conn = ok(db::connect(&state.db_path))?;
    ok(db::playlist_tracks(&conn, playlist_id))
}

#[tauri::command]
fn create_playlist(state: State<'_, AppState>, name: String, ids: Vec<i64>) -> Result<i64, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("播放列表名称不能为空".into());
    }
    let conn = ok(db::connect(&state.db_path))?;
    let id = ok(db::create_playlist(&conn, name))?;
    let tracks = ok(db::tracks_by_ids(&conn, &ids))?;
    let paths: Vec<String> = tracks.into_iter().map(|t| t.path).collect();
    ok(db::playlist_add(&conn, id, &paths))?;
    Ok(id)
}

#[tauri::command]
fn rename_playlist(
    state: State<'_, AppState>,
    playlist_id: i64,
    name: String,
) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("播放列表名称不能为空".into());
    }
    let conn = ok(db::connect(&state.db_path))?;
    ok(db::rename_playlist(&conn, playlist_id, name))
}

#[tauri::command]
fn delete_playlist(
    state: State<'_, AppState>,
    playlist_id: i64,
) -> Result<db::PlaylistSnapshot, String> {
    let mut conn = ok(db::connect(&state.db_path))?;
    ok(db::delete_playlist(&mut conn, playlist_id))
}

#[tauri::command]
fn restore_playlist(
    state: State<'_, AppState>,
    name: String,
    paths: Vec<String>,
) -> Result<i64, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("播放列表名称不能为空".into());
    }
    let mut conn = ok(db::connect(&state.db_path))?;
    ok(db::restore_playlist(&mut conn, name, &paths))
}

#[tauri::command]
fn playlist_add(
    state: State<'_, AppState>,
    playlist_id: i64,
    ids: Vec<i64>,
) -> Result<PlaylistAddResult, String> {
    let conn = ok(db::connect(&state.db_path))?;
    let tracks = ok(db::tracks_by_ids(&conn, &ids))?;
    let paths: Vec<String> = tracks.into_iter().map(|t| t.path).collect();
    let (added, skipped) = ok(db::playlist_add(&conn, playlist_id, &paths))?;
    Ok(PlaylistAddResult { added, skipped })
}

#[tauri::command]
fn playlist_move(
    state: State<'_, AppState>,
    source_id: i64,
    target_id: i64,
    entry_ids: Vec<i64>,
) -> Result<PlaylistAddResult, String> {
    if source_id == target_id {
        return Err("不能移动到同一个播放列表".into());
    }
    let mut conn = ok(db::connect(&state.db_path))?;
    let (added, skipped) = ok(db::playlist_move(&mut conn, source_id, target_id, &entry_ids))?;
    Ok(PlaylistAddResult { added, skipped })
}

#[tauri::command]
fn playlist_remove_entries(
    state: State<'_, AppState>,
    playlist_id: i64,
    entry_ids: Vec<i64>,
) -> Result<(), String> {
    let conn = ok(db::connect(&state.db_path))?;
    ok(db::playlist_remove_entries(&conn, playlist_id, &entry_ids))
}

#[tauri::command]
fn playlist_reorder(
    state: State<'_, AppState>,
    playlist_id: i64,
    entry_ids: Vec<i64>,
) -> Result<(), String> {
    let conn = ok(db::connect(&state.db_path))?;
    ok(db::playlist_reorder(&conn, playlist_id, &entry_ids))
}

// ---------- 启动 ----------

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let covers_dir = data_dir.join("covers");
            std::fs::create_dir_all(&covers_dir)?;
            let db_path = data_dir.join("library.db");
            db::init(&db_path)?;

            let engine = PlayerEngine::new(db_path.clone(), covers_dir.clone());
            engine.restore();
            engine.init_audio();

            if let Some(window) = app.get_webview_window("main") {
                match window.hwnd() {
                    Ok(h) => engine.init_smtc(h.0),
                    Err(e) => eprintln!("获取窗口句柄失败，SMTC 不可用: {e}"),
                }
                if let Some(icon) = app.default_window_icon() {
                    let _ = window.set_icon(icon.clone());
                }
            }

            let scanning = Arc::new(AtomicBool::new(false));
            let covers_for_scan = covers_dir.clone();
            app.manage(AppState {
                db_path: db_path.clone(),
                covers_dir,
                engine: engine.clone(),
                scanning: scanning.clone(),
            });

            let tick_engine = engine.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_millis(250));
                tick_engine.tick();
            });

            // 启动后 1.2s 触发一次增量扫描（等前端就绪）
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(1200));
                run_scan(handle, db_path, covers_for_scan, scanning);
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_tracks,
            get_app_info,
            list_folders,
            add_folder,
            remove_folder,
            rescan,
            is_scanning,
            reveal_in_explorer,
            track_lyrics,
            save_lyrics,
            search_lyrics,
            netease_lyrics,
            player_state,
            play_queue,
            play_shuffled,
            enqueue,
            toggle_play,
            next_track,
            prev_track,
            seek,
            set_volume,
            set_repeat,
            set_shuffle,
            set_gapless,
            set_crossfade,
            queue_remove,
            queue_jump,
            queue_clear,
            list_playlists,
            playlist_tracks,
            create_playlist,
            rename_playlist,
            delete_playlist,
            restore_playlist,
            playlist_add,
            playlist_move,
            playlist_remove_entries,
            playlist_reorder
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
