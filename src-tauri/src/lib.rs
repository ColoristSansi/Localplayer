mod db;
mod lyrics;
mod lyrics_online;
mod player;
mod scan;
mod tags;
mod taskbar;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, Position, State, WebviewUrl,
    WebviewWindowBuilder, WindowEvent,
};

use player::{PlayerEngine, PlayerSnapshot, QueueTrack, Repeat};

const MAIN_LABEL: &str = "main";
const MINI_LABEL: &str = "mini";
const MINI_WIDTH: f64 = 280.0;
const MINI_HEIGHT: f64 = 64.0;
const MINI_MARGIN: f64 = 16.0;
const MINI_POS_KEY: &str = "mini_pos";

pub struct AppState {
    pub db_path: PathBuf,
    pub covers_dir: PathBuf,
    pub engine: Arc<PlayerEngine>,
    pub scanning: Arc<AtomicBool>,
    exiting: AtomicBool,
    mini_pos: Mutex<Option<(i32, i32)>>,
    mini_pos_dirty: AtomicBool,
}

impl AppState {
    fn persist_mini_pos(&self) {
        let Some((x, y)) = *self.mini_pos.lock().unwrap() else {
            return;
        };
        if let Ok(conn) = db::connect(&self.db_path) {
            let _ = db::kv_set(&conn, MINI_POS_KEY, &format!("{x},{y}"));
        }
    }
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

// ---------- 标签编辑 ----------

/// 批量写入属性标签。先整批校验（任一文件格式不支持就整批拒绝，不写任何文件），
/// 再逐首「临时副本 → 读回校验 → 替换原文件」并把成功的曲目同步进曲库；失败逐首报告。
fn apply_tag_edits(
    db_path: &Path,
    edits: Vec<tags::TrackTagEdit>,
) -> Result<tags::TagEditResult, String> {
    if edits.is_empty() {
        return Err("没有可保存的改动".into());
    }
    let normalized = edits
        .into_iter()
        .map(|e| {
            let patch = e.patch.normalize()?;
            if patch.is_empty() {
                return Err("没有可保存的改动".to_string());
            }
            Ok((e.id, patch))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let ids: Vec<i64> = normalized.iter().map(|(id, _)| *id).collect();
    let conn = ok(db::connect(db_path))?;
    let tracks = ok(db::tracks_by_ids(&conn, &ids))?;
    if tracks.len() != ids.len() {
        return Err("部分曲目已不在曲库中，请刷新后重试".into());
    }
    let track_by_id: HashMap<i64, db::Track> = tracks.into_iter().map(|t| (t.id, t)).collect();

    let unsupported: Vec<String> = normalized
        .iter()
        .filter_map(|(id, _)| track_by_id.get(id))
        .filter(|t| {
            let path = Path::new(&t.path);
            !tags::is_editable_path(path) || !tags::probe_editable(path)
        })
        .map(|t| tags::file_name(Path::new(&t.path)))
        .collect();
    if !unsupported.is_empty() {
        return Err(format!(
            "以下文件格式不支持写入标签，已取消整批操作，未修改任何文件：\n{}",
            unsupported.join("\n")
        ));
    }

    let mut items = Vec::with_capacity(normalized.len());
    let (mut succeeded, mut failed) = (0usize, 0usize);
    for (id, patch) in &normalized {
        let track = match track_by_id.get(id) {
            Some(t) => t,
            None => continue,
        };
        let path = Path::new(&track.path);
        let outcome = match tags::write_tags(path, patch) {
            tags::TagEditOutcome::Written => match tags::file_meta(path) {
                Ok((mtime, size)) => {
                    match db::update_track_tags(
                        &conn,
                        track.id,
                        patch.title.as_deref(),
                        patch.artist.as_deref(),
                        patch.album.as_deref(),
                        patch.album_artist.as_deref(),
                        patch.genre.as_deref(),
                        mtime,
                        size,
                    ) {
                        Ok(()) => tags::TagEditOutcome::Written,
                        Err(e) => tags::TagEditOutcome::Failed {
                            message: format!("标签已写入文件，但更新曲库失败：{e}"),
                        },
                    }
                }
                Err(e) => tags::TagEditOutcome::Failed {
                    message: format!("标签已写入文件，但{e}"),
                },
            },
            other => other,
        };
        match &outcome {
            tags::TagEditOutcome::Written => succeeded += 1,
            _ => failed += 1,
        }
        items.push(tags::TagEditItem {
            id: track.id,
            file_name: tags::file_name(path),
            outcome,
        });
    }
    Ok(tags::TagEditResult {
        succeeded,
        failed,
        items,
    })
}

#[tauri::command]
fn save_track_tags(
    state: State<'_, AppState>,
    edits: Vec<tags::TrackTagEdit>,
) -> Result<tags::TagEditResult, String> {
    apply_tag_edits(&state.db_path, edits)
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

// ---------- 窗口与托盘 ----------

#[derive(Clone, Copy, Debug, PartialEq)]
struct WorkArea {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl WorkArea {
    fn from_monitor(m: &tauri::Monitor) -> Self {
        let wa = m.work_area();
        Self {
            left: wa.position.x,
            top: wa.position.y,
            right: wa.position.x + wa.size.width as i32,
            bottom: wa.position.y + wa.size.height as i32,
        }
    }
}

fn parse_pos(raw: &str) -> Option<(i32, i32)> {
    let mut parts = raw.split(',');
    let x = parts.next()?.trim().parse().ok()?;
    let y = parts.next()?.trim().parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((x, y))
}

fn load_mini_pos(db_path: &Path) -> Option<(i32, i32)> {
    let conn = db::connect(db_path).ok()?;
    let raw = db::kv_get(&conn, MINI_POS_KEY).ok()??;
    parse_pos(&raw)
}

fn mini_size(scale: f64) -> (i32, i32) {
    (
        (MINI_WIDTH * scale).round() as i32,
        (MINI_HEIGHT * scale).round() as i32,
    )
}

/// 窗口与工作区的重叠面积（无重叠为 0）
fn overlap_area(area: WorkArea, x: i32, y: i32, w: i32, h: i32) -> i64 {
    let ix = (x + w).min(area.right) - x.max(area.left);
    let iy = (y + h).min(area.bottom) - y.max(area.top);
    if ix > 0 && iy > 0 {
        ix as i64 * iy as i64
    } else {
        0
    }
}

/// 计算迷你窗的物理坐标：有保存位置且完整落在某个显示器工作区内则原样恢复；
/// 离屏/跨屏越界时夹回重叠最大的工作区；首次打开默认放在主显示器（列表首项）右下角。
/// `monitors` 首项应为主显示器。
fn place_mini(saved: Option<(i32, i32)>, monitors: &[(WorkArea, f64)]) -> (i32, i32) {
    let Some(&(first, first_scale)) = monitors.first() else {
        return saved.unwrap_or((100, 100));
    };

    let Some((sx, sy)) = saved else {
        let (w, h) = mini_size(first_scale);
        let margin = (MINI_MARGIN * first_scale).round() as i32;
        return (
            (first.right - w - margin).max(first.left),
            (first.bottom - h - margin).max(first.top),
        );
    };

    // 完整位于某个显示器工作区内：保持原位
    for &(area, scale) in monitors {
        let (w, h) = mini_size(scale);
        if sx >= area.left && sy >= area.top && sx + w <= area.right && sy + h <= area.bottom {
            return (sx, sy);
        }
    }

    // 选重叠面积最大的工作区；完全离屏时回到主显示器
    let (target, scale) = monitors
        .iter()
        .copied()
        .max_by_key(|&(area, scale)| {
            let (w, h) = mini_size(scale);
            overlap_area(area, sx, sy, w, h)
        })
        .filter(|&(area, scale)| {
            let (w, h) = mini_size(scale);
            overlap_area(area, sx, sy, w, h) > 0
        })
        .unwrap_or((first, first_scale));
    let (w, h) = mini_size(scale);
    (
        sx.clamp(target.left, (target.right - w).max(target.left)),
        sy.clamp(target.top, (target.bottom - h).max(target.top)),
    )
}

fn show_main(app: &AppHandle) {
    if let Some(mini) = app.get_webview_window(MINI_LABEL) {
        let _ = mini.hide();
    }
    if let Some(main) = app.get_webview_window(MAIN_LABEL) {
        let _ = main.unminimize();
        let _ = main.show();
        let _ = main.set_focus();
    }
}

fn toggle_main_from_tray(app: &AppHandle) {
    let main = app.get_webview_window(MAIN_LABEL);
    let visible = main
        .as_ref()
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    let minimized = main
        .as_ref()
        .and_then(|w| w.is_minimized().ok())
        .unwrap_or(false);
    // 最小化也视为「不在屏幕上」，托盘左键应恢复而不是隐藏
    if visible && !minimized {
        if let Some(main) = main {
            let _ = main.hide();
        }
    } else {
        show_main(app);
    }
}

fn quit_app(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        // 先置退出标志：CloseRequested 拦截据此放行，不再把退出变成隐藏
        state.exiting.store(true, Ordering::SeqCst);
        if state.mini_pos_dirty.swap(false, Ordering::SeqCst) {
            state.persist_mini_pos();
        }
    }
    app.exit(0);
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let play = MenuItemBuilder::with_id("tray-toggle", "播放 / 暂停").build(app)?;
    let prev = MenuItemBuilder::with_id("tray-prev", "上一首").build(app)?;
    let next = MenuItemBuilder::with_id("tray-next", "下一首").build(app)?;
    let show = MenuItemBuilder::with_id("tray-show", "显示主窗口").build(app)?;
    let quit = MenuItemBuilder::with_id("tray-quit", "退出").build(app)?;
    let menu = MenuBuilder::new(app)
        .item(&play)
        .item(&prev)
        .item(&next)
        .separator()
        .item(&show)
        .item(&quit)
        .build()?;

    let mut builder = TrayIconBuilder::with_id("main-tray")
        .tooltip("Localplayer")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let state = app.try_state::<AppState>();
            match event.id.as_ref() {
                "tray-toggle" => {
                    if let Some(state) = &state {
                        let _ = state.engine.toggle();
                    }
                }
                "tray-prev" => {
                    if let Some(state) = &state {
                        let _ = state.engine.prev();
                    }
                }
                "tray-next" => {
                    if let Some(state) = &state {
                        let _ = state.engine.next();
                    }
                }
                "tray-show" => show_main(app),
                "tray-quit" => quit_app(app),
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main_from_tray(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// 打开迷你播放窗口（隐藏主窗口）；再次打开时恢复上次位置并夹回可见区域。
#[tauri::command]
fn open_mini_player(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let mini = app
        .get_webview_window(MINI_LABEL)
        .ok_or("迷你播放窗口尚未创建")?;
    let mut monitors: Vec<(WorkArea, f64)> = Vec::new();
    if let Ok(Some(primary)) = mini.primary_monitor() {
        monitors.push((WorkArea::from_monitor(&primary), primary.scale_factor()));
    }
    if let Ok(available) = mini.available_monitors() {
        for m in &available {
            let area = WorkArea::from_monitor(m);
            if !monitors.iter().any(|(a, _)| *a == area) {
                monitors.push((area, m.scale_factor()));
            }
        }
    }
    let saved = *state.mini_pos.lock().unwrap();
    let (x, y) = place_mini(saved, &monitors);
    if saved != Some((x, y)) {
        *state.mini_pos.lock().unwrap() = Some((x, y));
        state.mini_pos_dirty.store(true, Ordering::SeqCst);
    }
    let _ = mini.set_position(Position::Physical(PhysicalPosition::new(x, y)));
    mini.show().map_err(|e| e.to_string())?;
    let _ = mini.set_focus();
    if let Some(main) = app.get_webview_window(MAIN_LABEL) {
        let _ = main.hide();
    }
    Ok(())
}

/// 迷你窗口的「打开主窗口」与「关闭」：隐藏迷你窗并回到主窗口（播放继续）。
#[tauri::command]
fn close_mini_player(app: AppHandle) {
    if let Some(mini) = app.get_webview_window(MINI_LABEL) {
        let _ = mini.hide();
    }
    show_main(&app);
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
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                let app = window.app_handle();
                let exiting = app
                    .try_state::<AppState>()
                    .map(|s| s.exiting.load(Ordering::SeqCst))
                    .unwrap_or(false);
                if exiting {
                    return;
                }
                match window.label() {
                    MAIN_LABEL => {
                        // 关闭主窗口 = 隐藏到托盘，播放继续
                        api.prevent_close();
                        let _ = window.hide();
                    }
                    MINI_LABEL => {
                        // 关闭迷你窗回主窗口，播放继续
                        api.prevent_close();
                        let _ = window.hide();
                        show_main(app);
                    }
                    _ => {}
                }
            }
            WindowEvent::Moved(pos) if window.label() == MINI_LABEL => {
                if let Some(state) = window.app_handle().try_state::<AppState>() {
                    *state.mini_pos.lock().unwrap() = Some((pos.x, pos.y));
                    state.mini_pos_dirty.store(true, Ordering::SeqCst);
                }
            }
            _ => {}
        })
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

            if let Some(window) = app.get_webview_window(MAIN_LABEL) {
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
                exiting: AtomicBool::new(false),
                mini_pos: Mutex::new(load_mini_pos(&db_path)),
                mini_pos_dirty: AtomicBool::new(false),
            });

            // 迷你播放窗口：启动时隐藏创建，打开时只做位置恢复与显示/隐藏切换
            let mini = WebviewWindowBuilder::new(app, MINI_LABEL, WebviewUrl::App("index.html".into()))
                .title("Localplayer")
                .inner_size(MINI_WIDTH, MINI_HEIGHT)
                .min_inner_size(MINI_WIDTH, MINI_HEIGHT)
                .max_inner_size(MINI_WIDTH, MINI_HEIGHT)
                .resizable(false)
                .maximizable(false)
                .minimizable(false)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(false)
                .visible(false)
                .build()?;
            if let Some(icon) = app.default_window_icon() {
                let _ = mini.set_icon(icon.clone());
            }

            // 任务栏缩略图按钮：主窗口与迷你窗口都注册
            for label in [MAIN_LABEL, MINI_LABEL] {
                if let Some(window) = app.get_webview_window(label) {
                    match window.hwnd() {
                        Ok(h) => taskbar::register(h.0 as isize, engine.clone()),
                        Err(e) => eprintln!("{label} 窗口句柄获取失败，任务栏按钮不可用: {e}"),
                    }
                }
            }

            build_tray(app)?;

            let tick_app = app.handle().clone();
            let tick_engine = engine.clone();
            std::thread::spawn(move || {
                let mut last_playing: Option<bool> = None;
                loop {
                    std::thread::sleep(Duration::from_millis(250));
                    tick_engine.tick();
                    let playing = tick_engine.is_playing();
                    if last_playing != Some(playing) {
                        last_playing = Some(playing);
                        taskbar::sync_playing(playing);
                    }
                    // 内部按（id、标题、艺术家、封面）去重，切歌才刷新缩略图与工具提示
                    taskbar::sync_track(tick_engine.current_track());
                    if let Some(state) = tick_app.try_state::<AppState>() {
                        if state.mini_pos_dirty.swap(false, Ordering::SeqCst) {
                            state.persist_mini_pos();
                        }
                    }
                }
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
            open_mini_player,
            close_mini_player,
            list_playlists,
            playlist_tracks,
            create_playlist,
            rename_playlist,
            delete_playlist,
            restore_playlist,
            playlist_add,
            playlist_move,
            playlist_remove_entries,
            playlist_reorder,
            save_track_tags
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;
    use lofty::config::ParseOptions;
    use lofty::file::TaggedFile;
    use lofty::prelude::*;

    fn read_title(path: &Path) -> String {
        let mut file = std::fs::File::open(path).unwrap();
        let tagged = TaggedFile::read_from(&mut file, ParseOptions::new()).unwrap();
        let tag = tagged.primary_tag().or_else(|| tagged.first_tag()).unwrap();
        tag.title().map(|s| s.into_owned()).unwrap_or_default()
    }

    fn insert_track(conn: &rusqlite::Connection, path: &Path, title: &str) -> i64 {
        db::upsert_track(
            conn,
            path.to_str().unwrap(),
            title,
            "原艺术家",
            "原专辑",
            "原专辑艺术家",
            "原流派",
            Some(1),
            Some(1),
            1000,
            None,
            0,
            0,
            0,
        )
        .unwrap();
        conn.query_row(
            "SELECT id FROM tracks WHERE path = ?1",
            [path.to_str().unwrap()],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn apply_edits_partial_success_updates_only_written_tracks() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("test.db");
        db::init(&db_path).unwrap();
        let good = tmp.path().join("good.mp3");
        let bad = tmp.path().join("bad.mp3");
        std::fs::write(&good, include_bytes!("../tests/fixtures/tiny.mp3")).unwrap();
        std::fs::write(&bad, b"broken mp3").unwrap();
        let bad_before = std::fs::read(&bad).unwrap();

        let conn = db::connect(&db_path).unwrap();
        let good_id = insert_track(&conn, &good, "旧标题");
        let bad_id = insert_track(&conn, &bad, "坏标题");
        drop(conn);

        let result = apply_tag_edits(
            &db_path,
            vec![
                tags::TrackTagEdit {
                    id: good_id,
                    patch: tags::TagPatch {
                        title: Some("新标题".into()),
                        ..Default::default()
                    },
                },
                tags::TrackTagEdit {
                    id: bad_id,
                    patch: tags::TagPatch {
                        title: Some("不该写入".into()),
                        ..Default::default()
                    },
                },
            ],
        )
        .unwrap();
        assert_eq!((result.succeeded, result.failed), (1, 1));
        assert_eq!(result.items.len(), 2);
        assert!(matches!(
            result.items[0].outcome,
            tags::TagEditOutcome::Written
        ));
        assert!(matches!(
            result.items[1].outcome,
            tags::TagEditOutcome::Failed { .. }
        ));

        assert_eq!(read_title(&good), "新标题");
        assert_eq!(std::fs::read(&bad).unwrap(), bad_before, "失败文件保持原状");

        let conn = db::connect(&db_path).unwrap();
        let tracks = db::list_tracks(&conn).unwrap();
        let good_row = tracks.iter().find(|t| t.id == good_id).unwrap();
        assert_eq!(good_row.title, "新标题");
        assert_eq!(good_row.artist, "原艺术家", "未改字段保持原值");
        assert_eq!(good_row.album_artist, "原专辑艺术家");
        let bad_row = tracks.iter().find(|t| t.id == bad_id).unwrap();
        assert_eq!(bad_row.title, "坏标题", "失败曲目曲库不变");

        let md = std::fs::metadata(&good).unwrap();
        let (mtime, size): (i64, i64) = conn
            .query_row(
                "SELECT mtime, size FROM tracks WHERE id = ?1",
                [good_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(size, md.len() as i64);
        let expected_mtime = md
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        assert_eq!(mtime, expected_mtime);
    }

    #[test]
    fn apply_edits_rejects_whole_batch_with_unsupported_format() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("test.db");
        db::init(&db_path).unwrap();
        let good = tmp.path().join("good.mp3");
        let wav = tmp.path().join("song.wav");
        std::fs::write(&good, include_bytes!("../tests/fixtures/tiny.mp3")).unwrap();
        std::fs::write(&wav, include_bytes!("../tests/fixtures/tiny.wav")).unwrap();
        let good_before = std::fs::read(&good).unwrap();
        let wav_before = std::fs::read(&wav).unwrap();

        let conn = db::connect(&db_path).unwrap();
        let good_id = insert_track(&conn, &good, "旧标题");
        let wav_id = insert_track(&conn, &wav, "旧 WAV");
        drop(conn);

        let err = apply_tag_edits(
            &db_path,
            vec![
                tags::TrackTagEdit {
                    id: good_id,
                    patch: tags::TagPatch {
                        title: Some("新标题".into()),
                        ..Default::default()
                    },
                },
                tags::TrackTagEdit {
                    id: wav_id,
                    patch: tags::TagPatch {
                        title: Some("新 WAV".into()),
                        ..Default::default()
                    },
                },
            ],
        )
        .unwrap_err();
        assert!(err.contains("song.wav"), "应列出不支持的文件名：{err}");
        assert_eq!(std::fs::read(&good).unwrap(), good_before, "整批拒绝不写任何文件");
        assert_eq!(std::fs::read(&wav).unwrap(), wav_before);
        let conn = db::connect(&db_path).unwrap();
        let tracks = db::list_tracks(&conn).unwrap();
        assert_eq!(tracks.iter().find(|t| t.id == good_id).unwrap().title, "旧标题");
    }

    #[test]
    fn apply_edits_rejects_invalid_patch_before_writing() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("test.db");
        db::init(&db_path).unwrap();
        let good = tmp.path().join("good.mp3");
        std::fs::write(&good, include_bytes!("../tests/fixtures/tiny.mp3")).unwrap();
        let before = std::fs::read(&good).unwrap();
        let conn = db::connect(&db_path).unwrap();
        let id = insert_track(&conn, &good, "旧标题");
        drop(conn);

        assert!(apply_tag_edits(
            &db_path,
            vec![tags::TrackTagEdit {
                id,
                patch: tags::TagPatch {
                    title: Some("   ".into()),
                    ..Default::default()
                },
            }],
        )
        .is_err());
        assert_eq!(std::fs::read(&good).unwrap(), before);
    }

    #[test]
    fn tag_result_serializes_to_frontend_shape() {
        let item = tags::TagEditItem {
            id: 7,
            file_name: "a.mp3".into(),
            outcome: tags::TagEditOutcome::Failed {
                message: "原因".into(),
            },
        };
        let v = serde_json::to_value(item).unwrap();
        assert_eq!(v["id"], 7);
        assert_eq!(v["file_name"], "a.mp3");
        assert_eq!(v["status"], "failed");
        assert_eq!(v["message"], "原因");
        let ok = serde_json::to_value(tags::TagEditItem {
            id: 8,
            file_name: "b.flac".into(),
            outcome: tags::TagEditOutcome::Written,
        })
        .unwrap();
        assert_eq!(ok["status"], "written");
        assert!(ok.get("message").is_none());
    }

    fn area(left: i32, top: i32, right: i32, bottom: i32) -> WorkArea {
        WorkArea {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn parse_pos_requires_exactly_two_integers() {
        assert_eq!(parse_pos("12,-34"), Some((12, -34)));
        assert_eq!(parse_pos(" 5 , 6 "), Some((5, 6)));
        assert_eq!(parse_pos("1,2,3"), None);
        assert_eq!(parse_pos("1"), None);
        assert_eq!(parse_pos("a,b"), None);
    }

    #[test]
    fn place_mini_defaults_to_bottom_right_of_primary_monitor() {
        let monitors = [(area(0, 0, 1920, 1040), 1.0)];
        assert_eq!(place_mini(None, &monitors), (1920 - 280 - 16, 1040 - 64 - 16));
        // 150% 缩放：窗口物理尺寸与边距一起放大
        assert_eq!(
            place_mini(None, &[(area(0, 0, 2880, 1560), 1.5)]),
            (2880 - 420 - 24, 1560 - 96 - 24)
        );
        assert_eq!(place_mini(Some((1, 2)), &[]), (1, 2));
        assert_eq!(place_mini(None, &[]), (100, 100));
    }

    #[test]
    fn place_mini_keeps_visible_saved_position_including_negative_coordinates() {
        let monitors = [(area(0, 0, 1920, 1040), 1.0), (area(-1280, 0, 0, 720), 1.0)];
        assert_eq!(place_mini(Some((100, 100)), &monitors), (100, 100));
        // 左侧副屏（负坐标）
        assert_eq!(place_mini(Some((-1200, 50)), &monitors), (-1200, 50));
    }

    #[test]
    fn place_mini_clamps_offscreen_or_overhanging_position_back_into_view() {
        let monitors = [(area(0, 0, 1920, 1040), 1.0), (area(-1280, 0, 0, 720), 1.0)];
        // 完全离屏（副屏已断开）→ 夹回主显示器右下边界
        assert_eq!(place_mini(Some((5000, 5000)), &monitors), (1640, 976));
        // 右/下越界 → 越界方向贴边，未越界的轴保持原值
        assert_eq!(place_mini(Some((1800, 900)), &monitors), (1640, 900));
        assert_eq!(place_mini(Some((100, 1000)), &monitors), (100, 976));
        // 副屏左上越界 → 夹进副屏
        assert_eq!(place_mini(Some((-1300, -50)), &monitors), (-1280, 0));
        // 跨主/副屏且主要落在副屏：夹进重叠最大的副屏
        assert_eq!(place_mini(Some((-200, 100)), &monitors), (-280, 100));
    }
}
