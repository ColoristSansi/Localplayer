use anyhow::{anyhow, Context, Result};
use rodio::{Decoder, MixerDeviceSink, Player};
use serde::{Deserialize, Serialize};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::db::{self, Track};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueTrack {
    pub id: i64,
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover: Option<String>,
    pub duration_ms: i64,
}

impl QueueTrack {
    pub fn from_track(t: &Track) -> Self {
        Self {
            id: t.id,
            path: t.path.clone(),
            title: t.title.clone(),
            artist: t.artist.clone(),
            album: t.album.clone(),
            cover: t.cover.clone(),
            duration_ms: t.duration_ms,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    Off,
    All,
    One,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlayerSnapshot {
    pub playing: bool,
    pub position_ms: u64,
    pub volume: f32,
    pub repeat: Repeat,
    pub shuffle: bool,
    pub index: usize,
    pub queue: Vec<QueueTrack>,
    pub current: Option<QueueTrack>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SessionState {
    ids: Vec<i64>,
    index: usize,
    #[serde(default)]
    current_id: Option<i64>,
    position_ms: u64,
    repeat: Repeat,
    shuffle: bool,
    order: Vec<usize>,
    volume: f32,
}

struct Inner {
    queue: Vec<QueueTrack>,
    index: usize,
    order: Vec<usize>,
    order_pos: usize,
    repeat: Repeat,
    shuffle: bool,
    playing: bool,
    loaded: bool,
    position_ms: u64,
    volume: f32,
    tick: u64,
    rng: u64,
    /// 设置里的「无缝播放（实验）」开关
    gapless: bool,
    /// 已提前解码并挂到 rodio 队列的下一首（队列索引）
    pending: Option<usize>,
}

pub struct PlayerEngine {
    inner: Mutex<Inner>,
    player: Mutex<Option<Player>>,
    sink: Mutex<Option<MixerDeviceSink>>,
    smtc: Mutex<Option<MediaControls>>,
    db_path: PathBuf,
    covers_dir: PathBuf,
}

fn next_rand(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

fn build_order(len: usize, shuffle: bool, first: usize, rng: &mut u64) -> Vec<usize> {
    let mut v: Vec<usize> = (0..len).collect();
    if shuffle && len > 1 {
        for i in (1..len).rev() {
            let j = (next_rand(rng) % (i as u64 + 1)) as usize;
            v.swap(i, j);
        }
        if first < len {
            if let Some(pos) = v.iter().position(|&x| x == first) {
                v.remove(pos);
                v.insert(0, first);
            }
        }
    }
    v
}

fn open_decoder(path: &str) -> Result<Decoder<BufReader<File>>> {
    let file = File::open(path).with_context(|| format!("无法打开文件: {path}"))?;
    Decoder::try_from(file).map_err(|e| anyhow!("无法解码 {path}: {e}"))
}

impl PlayerEngine {
    pub fn new(db_path: PathBuf, covers_dir: PathBuf) -> Arc<Self> {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15)
            | 1;
        Arc::new(Self {
            inner: Mutex::new(Inner {
                queue: Vec::new(),
                index: 0,
                order: Vec::new(),
                order_pos: 0,
                repeat: Repeat::Off,
                shuffle: false,
                playing: false,
                loaded: false,
                position_ms: 0,
                volume: 0.8,
                tick: 0,
                rng: seed,
                gapless: false,
                pending: None,
            }),
            player: Mutex::new(None),
            sink: Mutex::new(None),
            smtc: Mutex::new(None),
            db_path,
            covers_dir,
        })
    }

    pub fn init_audio(&self) {
        let _ = self.ensure_audio();
    }

    fn ensure_audio(&self) -> Result<()> {
        let mut sink = self.sink.lock().unwrap();
        if sink.is_none() {
            let s = rodio::DeviceSinkBuilder::open_default_sink()
                .map_err(|e| anyhow!("无法打开音频设备: {e}"))?;
            let p = Player::connect_new(s.mixer());
            *self.player.lock().unwrap() = Some(p);
            *sink = Some(s);
        }
        Ok(())
    }

    // ---------- SMTC ----------

    pub fn init_smtc(self: &Arc<Self>, hwnd: *mut std::ffi::c_void) {
        let controls = MediaControls::new(PlatformConfig {
            display_name: "Localplayer",
            dbus_name: "com.localplayer.app",
            hwnd: Some(hwnd),
        });
        let mut controls = match controls {
            Ok(c) => c,
            Err(e) => {
                eprintln!("SMTC 初始化失败: {e}");
                return;
            }
        };
        let engine = Arc::clone(self);
        if let Err(e) = controls.attach(move |ev| engine.on_media_event(ev)) {
            eprintln!("SMTC 事件绑定失败: {e}");
            return;
        }
        *self.smtc.lock().unwrap() = Some(controls);
        let inner = self.inner.lock().unwrap();
        self.smtc_sync(&inner);
    }

    fn on_media_event(&self, ev: MediaControlEvent) {
        match ev {
            MediaControlEvent::Play => {
                let _ = self.resume();
            }
            MediaControlEvent::Pause => self.pause(),
            MediaControlEvent::Toggle => {
                let _ = self.toggle();
            }
            MediaControlEvent::Next => {
                let _ = self.next();
            }
            MediaControlEvent::Previous => {
                let _ = self.prev();
            }
            MediaControlEvent::Stop => self.pause(),
            MediaControlEvent::Seek(dir) => self.seek_by(dir, Duration::from_secs(10)),
            MediaControlEvent::SeekBy(dir, d) => self.seek_by(dir, d),
            MediaControlEvent::SetPosition(MediaPosition(d)) => {
                let _ = self.seek_ms(d.as_millis() as u64);
            }
            MediaControlEvent::SetVolume(v) => {
                let _ = self.set_volume(v as f32);
            }
            _ => {}
        }
    }

    fn seek_by(&self, dir: SeekDirection, delta: Duration) {
        let pos = self.inner.lock().unwrap().position_ms;
        let target = match dir {
            SeekDirection::Forward => pos + delta.as_millis() as u64,
            SeekDirection::Backward => pos.saturating_sub(delta.as_millis() as u64),
        };
        let _ = self.seek_ms(target);
    }

    fn smtc_sync(&self, inner: &Inner) {
        let mut guard = self.smtc.lock().unwrap();
        let Some(controls) = guard.as_mut() else {
            return;
        };
        if let Some(track) = inner.queue.get(inner.index) {
            let cover_url = track
                .cover
                .as_ref()
                .map(|c| format!("file://{}", self.covers_dir.join(c).display()))
                .unwrap_or_default();
            let _ = controls.set_metadata(MediaMetadata {
                title: Some(&track.title),
                artist: Some(&track.artist),
                album: Some(&track.album),
                cover_url: if cover_url.is_empty() {
                    None
                } else {
                    Some(&cover_url)
                },
                duration: Some(Duration::from_millis(track.duration_ms.max(0) as u64)),
            });
        }
        let progress = Some(MediaPosition(Duration::from_millis(inner.position_ms)));
        let playback = match (inner.playing, inner.loaded) {
            (true, true) => MediaPlayback::Playing { progress },
            (false, true) => MediaPlayback::Paused { progress },
            _ => MediaPlayback::Stopped,
        };
        let _ = controls.set_playback(playback);
    }

    fn smtc_progress(&self) {
        let (playing, loaded, pos) = {
            let inner = self.inner.lock().unwrap();
            (inner.playing, inner.loaded, inner.position_ms)
        };
        let mut guard = self.smtc.lock().unwrap();
        let Some(controls) = guard.as_mut() else {
            return;
        };
        let progress = Some(MediaPosition(Duration::from_millis(pos)));
        let playback = match (playing, loaded) {
            (true, true) => MediaPlayback::Playing { progress },
            (false, true) => MediaPlayback::Paused { progress },
            _ => MediaPlayback::Stopped,
        };
        let _ = controls.set_playback(playback);
    }

    // ---------- 播放 ----------

    fn load_track(
        &self,
        inner: &mut Inner,
        idx: usize,
        autoplay: bool,
        start_ms: u64,
    ) -> Result<()> {
        let track = inner
            .queue
            .get(idx)
            .cloned()
            .ok_or_else(|| anyhow!("队列为空"))?;
        self.ensure_audio()?;
        let decoder = open_decoder(&track.path)?;
        {
            let pl = self.player.lock().unwrap();
            if let Some(p) = pl.as_ref() {
                p.clear();
                p.set_volume(inner.volume);
                p.pause();
                p.append(decoder);
                let target = start_ms.min(track.duration_ms.max(0) as u64);
                if target > 0 {
                    let _ = p.try_seek(Duration::from_millis(target));
                }
                if autoplay {
                    p.play();
                }
            }
        }
        inner.index = idx;
        inner.order_pos = inner.order.iter().position(|&x| x == idx).unwrap_or(0);
        inner.loaded = true;
        inner.playing = autoplay;
        inner.position_ms = start_ms.min(track.duration_ms.max(0) as u64);
        self.preload_next(inner);
        self.smtc_sync(inner);
        Ok(())
    }

    /// 何时走无缝播放：开关开启、随机关闭、循环为 off
    fn gapless_ready(gapless: bool, shuffle: bool, repeat: Repeat) -> bool {
        gapless && !shuffle && repeat == Repeat::Off
    }

    /// 顺序播放时提前解码并挂上下一首，曲间由 rodio 队列直接衔接
    fn preload_next(&self, inner: &mut Inner) {
        inner.pending = None;
        if !Self::gapless_ready(inner.gapless, inner.shuffle, inner.repeat) {
            return;
        }
        let guard = self.player.lock().unwrap();
        let Some(p) = guard.as_ref() else {
            return;
        };
        let mut pos = inner.order_pos + 1;
        while let Some(&idx) = inner.order.get(pos) {
            match open_decoder(&inner.queue[idx].path) {
                Ok(decoder) => {
                    p.append(decoder);
                    inner.pending = Some(idx);
                    return;
                }
                // 坏文件直接跳过，与自动切歌的跳过口径一致
                Err(e) => eprintln!("跳过无法播放的曲目: {e}"),
            }
            pos += 1;
        }
    }

    /// 预挂的下一首无法单独从 rodio 队列移除：要丢弃它只能重载当前曲目
    fn resync_pending(&self, inner: &mut Inner) {
        if inner.pending.take().is_some() {
            if inner.loaded {
                let (idx, pos, playing) = (inner.index, inner.position_ms, inner.playing);
                let _ = self.load_track(inner, idx, playing, pos);
            }
        } else if inner.loaded {
            self.preload_next(inner);
        }
    }

    pub fn set_gapless(&self, on: bool) {
        let mut inner = self.inner.lock().unwrap();
        inner.gapless = on;
        self.resync_pending(&mut inner);
        drop(inner);
        self.persist();
    }

    pub fn play_queue(&self, queue: Vec<QueueTrack>, start_index: usize) -> Result<()> {
        if queue.is_empty() {
            return Ok(());
        }
        let mut inner = self.inner.lock().unwrap();
        let start = start_index.min(queue.len() - 1);
        let shuffle = inner.shuffle;
        let mut rng = inner.rng;
        let order = build_order(queue.len(), shuffle, start, &mut rng);
        inner.rng = rng;
        inner.queue = queue;
        inner.order = order;
        self.load_track(&mut inner, start, true, 0)?;
        drop(inner);
        self.persist();
        Ok(())
    }

    pub fn play_shuffled(&self, queue: Vec<QueueTrack>) -> Result<()> {
        if queue.is_empty() {
            return Ok(());
        }
        let mut inner = self.inner.lock().unwrap();
        inner.shuffle = true;
        let mut rng = inner.rng;
        let order = build_order(queue.len(), true, usize::MAX, &mut rng);
        inner.rng = rng;
        let first = order[0];
        inner.queue = queue;
        inner.order = order;
        self.load_track(&mut inner, first, true, 0)?;
        drop(inner);
        self.persist();
        Ok(())
    }

    pub fn enqueue(&self, tracks: Vec<QueueTrack>) -> Result<()> {        let mut inner = self.inner.lock().unwrap();
        let old_len = inner.queue.len();
        let new_len = old_len + tracks.len();
        inner.queue.extend(tracks);
        if inner.order.is_empty() {
            inner.order = (0..new_len).collect();
        } else {
            inner.order.extend(old_len..new_len);
        }
        if inner.loaded && inner.pending.is_none() {
            self.preload_next(&mut inner);
        }
        drop(inner);
        self.persist();
        Ok(())
    }

    pub fn jump_to(&self, idx: usize) -> Result<()> {
        let mut inner = self.inner.lock().unwrap();
        if idx >= inner.queue.len() {
            return Ok(());
        }
        let r = self.load_track(&mut inner, idx, true, 0);
        drop(inner);
        self.persist();
        r
    }

    pub fn toggle(&self) -> Result<()> {
        let mut inner = self.inner.lock().unwrap();
        if inner.queue.is_empty() {
            return Ok(());
        }
        if !inner.loaded {
            let idx = inner.index.min(inner.queue.len() - 1);
            let pos = inner.position_ms;
            let r = self.load_track(&mut inner, idx, true, pos);
            drop(inner);
            self.persist();
            return r;
        }
        let paused = {
            let pl = self.player.lock().unwrap();
            pl.as_ref().map(|p| p.is_paused()).unwrap_or(true)
        };
        if let Some(p) = self.player.lock().unwrap().as_ref() {
            if paused {
                p.play();
            } else {
                p.pause();
            }
        }
        inner.playing = paused;
        self.smtc_sync(&inner);
        drop(inner);
        self.persist();
        Ok(())
    }

    pub fn resume(&self) -> Result<()> {
        let mut inner = self.inner.lock().unwrap();
        if inner.queue.is_empty() {
            return Ok(());
        }
        if !inner.loaded {
            let idx = inner.index.min(inner.queue.len() - 1);
            let pos = inner.position_ms;
            let r = self.load_track(&mut inner, idx, true, pos);
            drop(inner);
            self.persist();
            return r;
        }
        if let Some(p) = self.player.lock().unwrap().as_ref() {
            p.play();
        }
        inner.playing = true;
        self.smtc_sync(&inner);
        drop(inner);
        self.persist();
        Ok(())
    }

    pub fn pause(&self) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(p) = self.player.lock().unwrap().as_ref() {
            p.pause();
        }
        inner.playing = false;
        self.smtc_sync(&inner);
        drop(inner);
        self.persist();
    }

    fn step(inner: &Inner, wrap: bool) -> Option<usize> {
        if inner.order.is_empty() {
            return None;
        }
        if inner.order_pos + 1 < inner.order.len() {
            Some(inner.order[inner.order_pos + 1])
        } else if wrap {
            Some(inner.order[0])
        } else {
            None
        }
    }

    pub fn next(&self) -> Result<()> {
        let mut inner = self.inner.lock().unwrap();
        if inner.queue.is_empty() {
            return Ok(());
        }
        let Some(idx) = Self::step(&inner, true) else {
            return Ok(());
        };
        let r = self.load_track(&mut inner, idx, true, 0);
        drop(inner);
        self.persist();
        r
    }

    pub fn prev(&self) -> Result<()> {
        let mut inner = self.inner.lock().unwrap();
        if inner.queue.is_empty() {
            return Ok(());
        }
        if inner.loaded && inner.position_ms > 3000 {
            if let Some(p) = self.player.lock().unwrap().as_ref() {
                let _ = p.try_seek(Duration::ZERO);
                if inner.playing {
                    p.play();
                }
            }
            inner.position_ms = 0;
            self.smtc_sync(&inner);
            drop(inner);
            self.persist();
            return Ok(());
        }
        let idx = if inner.order_pos > 0 {
            inner.order[inner.order_pos - 1]
        } else {
            *inner.order.last().unwrap()
        };
        let r = self.load_track(&mut inner, idx, true, 0);
        drop(inner);
        self.persist();
        r
    }

    fn advance_auto(&self) {
        let mut inner = self.inner.lock().unwrap();
        let wrap = inner.repeat == Repeat::All;
        let mut attempts = 0usize;
        loop {
            attempts += 1;
            if attempts > inner.queue.len() + 1 {
                break;
            }
            if inner.repeat == Repeat::One && attempts == 1 {
                let idx = inner.index;
                if self.load_track(&mut inner, idx, true, 0).is_ok() {
                    return;
                }
                inner.order_pos = inner.order.iter().position(|&x| x == idx).unwrap_or(inner.order_pos);
                continue;
            }
            match Self::step(&inner, wrap) {
                Some(idx) => match self.load_track(&mut inner, idx, true, 0) {
                    Ok(_) => return,
                    Err(e) => {
                        // 文件缺失/损坏时跳到下一首，避免卡在同一曲目上无限重试
                        eprintln!("跳过无法播放的曲目: {e}");
                        inner.order_pos =
                            inner.order.iter().position(|&x| x == idx).unwrap_or(inner.order_pos);
                    }
                },
                None => break,
            }
        }
        // 播放完毕或全部曲目都无法播放
        if let Some(p) = self.player.lock().unwrap().as_ref() {
            p.clear();
        }
        inner.playing = false;
        inner.loaded = false;
        inner.position_ms = 0;
        self.smtc_sync(&inner);
    }

    pub fn seek_ms(&self, ms: u64) -> Result<()> {
        let mut inner = self.inner.lock().unwrap();
        if !inner.loaded {
            inner.position_ms = ms;
            return Ok(());
        }
        let duration = inner
            .queue
            .get(inner.index)
            .map(|t| t.duration_ms.max(0) as u64)
            .unwrap_or(ms);
        let target = ms.min(duration);
        if let Some(p) = self.player.lock().unwrap().as_ref() {
            p.try_seek(Duration::from_millis(target))
                .map_err(|e| anyhow!("跳转失败: {e}"))?;
            if inner.playing {
                p.play();
            } else {
                p.pause();
            }
        }
        inner.position_ms = target;
        self.smtc_sync(&inner);
        drop(inner);
        self.persist();
        Ok(())
    }

    pub fn set_volume(&self, v: f32) -> Result<()> {
        let v = v.clamp(0.0, 1.0);
        let mut inner = self.inner.lock().unwrap();
        inner.volume = v;
        if let Some(p) = self.player.lock().unwrap().as_ref() {
            p.set_volume(v);
        }
        drop(inner);
        Ok(())
    }

    pub fn set_repeat(&self, r: Repeat) {
        let mut inner = self.inner.lock().unwrap();
        inner.repeat = r;
        self.resync_pending(&mut inner);
        drop(inner);
        self.persist();
    }

    pub fn set_shuffle(&self, on: bool) {
        let mut inner = self.inner.lock().unwrap();
        inner.shuffle = on;
        let first = inner.index;
        let mut rng = inner.rng;
        inner.order = build_order(inner.queue.len(), on, first, &mut rng);
        inner.rng = rng;
        inner.order_pos = inner.order.iter().position(|&x| x == first).unwrap_or(0);
        self.resync_pending(&mut inner);
        drop(inner);
        self.persist();
    }

    pub fn remove_index(&self, i: usize) -> Result<()> {
        let mut inner = self.inner.lock().unwrap();
        if i >= inner.queue.len() {
            return Ok(());
        }
        // 队列改动会让预挂索引失效：先丢弃标记，必要时重载当前曲目一并丢弃预挂音源
        let had_pending = inner.pending.take().is_some();
        inner.queue.remove(i);
        inner.order = inner
            .order
            .iter()
            .filter_map(|&x| {
                if x == i {
                    None
                } else if x > i {
                    Some(x - 1)
                } else {
                    Some(x)
                }
            })
            .collect();
        if inner.queue.is_empty() {
            if let Some(p) = self.player.lock().unwrap().as_ref() {
                p.clear();
            }
            inner.order.clear();
            inner.order_pos = 0;
            inner.index = 0;
            inner.loaded = false;
            inner.playing = false;
            inner.position_ms = 0;
            self.smtc_sync(&inner);
            drop(inner);
            self.persist();
            return Ok(());
        }
        if inner.order.is_empty() {
            inner.order = (0..inner.queue.len()).collect();
        }
        if i == inner.index {
            let pos = inner.order_pos.min(inner.order.len() - 1);
            inner.order_pos = pos;
            let idx = inner.order[pos];
            let playing = inner.playing;
            let r = self.load_track(&mut inner, idx, playing, 0);
            drop(inner);
            self.persist();
            r
        } else {
            if i < inner.index {
                inner.index -= 1;
            }
            inner.order_pos = inner.order.iter().position(|&x| x == inner.index).unwrap_or(0);
            if had_pending {
                let (idx, pos, playing) = (inner.index, inner.position_ms, inner.playing);
                let r = self.load_track(&mut inner, idx, playing, pos);
                drop(inner);
                self.persist();
                return r;
            }
            drop(inner);
            self.persist();
            Ok(())
        }
    }

    pub fn clear_queue(&self) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(p) = self.player.lock().unwrap().as_ref() {
            p.clear();
        }
        inner.queue.clear();
        inner.order.clear();
        inner.index = 0;
        inner.order_pos = 0;
        inner.loaded = false;
        inner.playing = false;
        inner.position_ms = 0;
        inner.pending = None;
        self.smtc_sync(&inner);
        drop(inner);
        self.persist();
    }

    pub fn tick(&self) {
        let (empty, pos) = {
            let pl = self.player.lock().unwrap();
            match pl.as_ref() {
                Some(p) => (p.empty(), p.get_pos()),
                None => (true, Duration::ZERO),
            }
        };
        let pos_ms = pos.as_millis() as u64;
        let mut advance = false;
        let mut persist = false;
        {
            let mut inner = self.inner.lock().unwrap();
            if inner.loaded {
                // 预挂的下一首已经接上：rodio 位置回到开头（或两首都已播完）
                let handoff = inner.pending.is_some()
                    && inner.playing
                    && (empty || pos_ms + 100 < inner.position_ms);
                if let Some(next) = inner.pending.filter(|_| handoff) {
                    inner.index = next;
                    inner.order_pos = inner
                        .order
                        .iter()
                        .position(|&x| x == next)
                        .unwrap_or(inner.order_pos);
                    inner.pending = None;
                    inner.position_ms = if empty { 0 } else { pos_ms };
                    if empty {
                        // 两首都在两次 tick 之间播完，交给正常切歌继续
                        advance = true;
                    } else {
                        self.preload_next(&mut inner);
                    }
                    self.smtc_sync(&inner);
                    persist = true;
                } else if inner.playing && empty {
                    advance = true;
                } else {
                    inner.position_ms = pos_ms;
                }
            }
            inner.tick = inner.tick.wrapping_add(1);
            if inner.tick.is_multiple_of(20) {
                persist = true;
            }
        }
        if advance {
            self.advance_auto();
        }
        if persist {
            self.persist();
            self.smtc_progress();
        }
    }

    pub fn snapshot(&self) -> PlayerSnapshot {
        let inner = self.inner.lock().unwrap();
        PlayerSnapshot {
            playing: inner.playing,
            position_ms: inner.position_ms,
            volume: inner.volume,
            repeat: inner.repeat,
            shuffle: inner.shuffle,
            index: inner.index,
            queue: inner.queue.clone(),
            current: inner.queue.get(inner.index).cloned(),
        }
    }

    pub fn persist(&self) {
        let sess = {
            let inner = self.inner.lock().unwrap();
            SessionState {
                ids: inner.queue.iter().map(|t| t.id).collect(),
                index: inner.index,
                current_id: inner.queue.get(inner.index).map(|t| t.id),
                position_ms: inner.position_ms,
                repeat: inner.repeat,
                shuffle: inner.shuffle,
                order: inner.order.clone(),
                volume: inner.volume,
            }
        };
        if let Ok(conn) = db::connect(&self.db_path) {
            if let Ok(json) = serde_json::to_string(&sess) {
                let _ = db::kv_set(&conn, "session", &json);
            }
        }
    }

    pub fn restore(&self) {
        let Ok(conn) = db::connect(&self.db_path) else {
            return;
        };
        let Ok(Some(raw)) = db::kv_get(&conn, "session") else {
            return;
        };
        let Ok(sess) = serde_json::from_str::<SessionState>(&raw) else {
            return;
        };
        let Ok(tracks) = db::tracks_by_ids(&conn, &sess.ids) else {
            return;
        };
        let queue: Vec<QueueTrack> = tracks.iter().map(QueueTrack::from_track).collect();
        let mut inner = self.inner.lock().unwrap();
        inner.volume = sess.volume.clamp(0.0, 1.0);
        if queue.is_empty() {
            return;
        }
        let len = queue.len();
        let index = sess
            .current_id
            .and_then(|id| queue.iter().position(|t| t.id == id))
            .unwrap_or_else(|| sess.index.min(len - 1));
        let mut order: Vec<usize> = sess.order.into_iter().filter(|&x| x < len).collect();
        order.dedup();
        if order.len() != len {
            order = (0..len).collect();
        }
        inner.queue = queue;
        inner.index = index;
        inner.order = order;
        inner.order_pos = inner.order.iter().position(|&x| x == index).unwrap_or(0);
        inner.repeat = sess.repeat;
        inner.shuffle = sess.shuffle;
        inner.position_ms = sess.position_ms;
        inner.loaded = false;
        inner.playing = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gapless_gate_requires_switch_on_and_sequential_playback() {
        // 开关开启 + 随机关闭 + 循环 off：走无缝播放
        assert!(PlayerEngine::gapless_ready(true, false, Repeat::Off));
        // 开关关闭：旧逻辑
        assert!(!PlayerEngine::gapless_ready(false, false, Repeat::Off));
        // 随机：旧逻辑
        assert!(!PlayerEngine::gapless_ready(true, true, Repeat::Off));
        // 循环 all / one：旧逻辑
        assert!(!PlayerEngine::gapless_ready(true, false, Repeat::All));
        assert!(!PlayerEngine::gapless_ready(true, false, Repeat::One));
    }
}
