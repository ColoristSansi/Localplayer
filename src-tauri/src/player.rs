use anyhow::{anyhow, Context, Result};
use rodio::mixer::Mixer;
use rodio::source::SeekError;
use rodio::{ChannelCount, Decoder, MixerDeviceSink, Player, Sample, SampleRate, Source};
use serde::{Deserialize, Serialize};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::db::{self, Track};

/// 手动打断淡化时给旧音源的淡出尾巴（毫秒），避免硬切出爆音
const FADE_TAIL_MS: u64 = 30;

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
    /// 交叉淡化时长（毫秒），0 表示关闭；与无缝播放互斥
    crossfade_ms: u64,
    /// 正常淡化在当前曲目播到该位置时结束（None 表示没有淡化）
    fade_end_ms: Option<u64>,
    /// 手动打断后的收尾倒计时（tick 次数）：给旧音源留出 30ms 淡出尾巴再 clear
    fade_tail: u8,
}

pub struct PlayerEngine {
    inner: Mutex<Inner>,
    players: Mutex<Option<Players>>,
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

// ---------- 交叉淡化用的可控增益音源 ----------

/// 一份增益控制：高 32 位是目标增益的 f32 位模式，低 32 位是达到目标的毫秒数。
/// 打包成一个原子量，读写不会出现「新目标配旧时长」的中间态。
#[derive(Clone)]
struct GainControl(Arc<AtomicU64>);

impl GainControl {
    fn new() -> Self {
        Self(Arc::new(AtomicU64::new(Self::pack(1.0, 0))))
    }

    fn pack(target: f32, ms: u64) -> u64 {
        ((target.max(0.0).to_bits() as u64) << 32) | ms.min(u32::MAX as u64)
    }

    fn set(&self, target: f32, ms: u64) {
        self.0.store(Self::pack(target, ms), Ordering::Relaxed);
    }

    fn get(&self) -> (u64, f32, u64) {
        let raw = self.0.load(Ordering::Relaxed);
        (raw, f32::from_bits((raw >> 32) as u32), raw & 0xFFFF_FFFF)
    }
}

/// 逐样本线性逼近期望增益的音源：挂到 Player 之后仍能改变增益，交叉淡化靠它。
/// rodio 自带的 `LinearGainRamp` 在构造时就固定了起止增益，改不了已在播放的音源。
struct Fade<S> {
    input: S,
    control: GainControl,
    gain: f32,
    target: f32,
    /// 每个样本的增益增量；0 毫秒表示一步到位
    step: f32,
    seen: u64,
}

impl<S: Source> Fade<S> {
    /// 起始增益由调用方给定（淡化淡入从 0、常规加载从 1），构造时不动控制量
    fn new(input: S, control: GainControl, start: f32) -> Self {
        let (seen, _, _) = control.get();
        Self {
            input,
            control,
            gain: start,
            target: start,
            step: 0.0,
            seen,
        }
    }
}

impl<S: Source> Iterator for Fade<S> {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        let (raw, target, ms) = self.control.get();
        if raw != self.seen {
            self.seen = raw;
            self.target = target;
            let frames = ms * self.input.sample_rate().get() as u64 * self.input.channels().get() as u64
                / 1000;
            self.step = if frames == 0 {
                target - self.gain
            } else {
                (target - self.gain) / frames as f32
            };
        }
        if self.gain != self.target {
            let next = self.gain + self.step;
            self.gain = if self.step >= 0.0 {
                next.min(self.target)
            } else {
                next.max(self.target)
            };
        }
        self.input.next().map(|s| s * self.gain)
    }
}

impl<S: Source> Source for Fade<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.input.current_span_len()
    }

    fn channels(&self) -> ChannelCount {
        self.input.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        self.input.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.input.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.input.try_seek(pos)
    }
}

/// 同一个混音器上的两个 Player：交叉淡化时新旧两首各占一个，每首各有一份增益控制。
/// 混音器本身支持多路同时出声，两个 Player 的音量与 seek 互相独立。
struct Players {
    slots: [Player; 2],
    gains: [GainControl; 2],
    /// 当前出声的槽位；淡化期间另一半是正在淡出的旧音源
    active: usize,
}

impl Players {
    fn new(mixer: &Mixer) -> Self {
        Self {
            slots: [Player::connect_new(mixer), Player::connect_new(mixer)],
            gains: [GainControl::new(), GainControl::new()],
            active: 0,
        }
    }

    fn cur(&self) -> &Player {
        &self.slots[self.active]
    }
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
                crossfade_ms: 0,
                fade_end_ms: None,
                fade_tail: 0,
            }),
            players: Mutex::new(None),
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
            *self.players.lock().unwrap() = Some(Players::new(s.mixer()));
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
        self.end_fade(inner);
        let decoder = open_decoder(&track.path)?;
        {
            let guard = self.players.lock().unwrap();
            if let Some(p) = guard.as_ref() {
                let pl = p.cur();
                pl.clear();
                pl.set_volume(inner.volume);
                pl.pause();
                p.gains[p.active].set(1.0, 0);
                pl.append(Fade::new(decoder, p.gains[p.active].clone(), 1.0));
                let target = start_ms.min(track.duration_ms.max(0) as u64);
                if target > 0 {
                    let _ = pl.try_seek(Duration::from_millis(target));
                }
                if autoplay {
                    pl.play();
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
        let guard = self.players.lock().unwrap();
        let Some(p) = guard.as_ref() else {
            return;
        };
        let mut pos = inner.order_pos + 1;
        while let Some(&idx) = inner.order.get(pos) {
            match open_decoder(&inner.queue[idx].path) {
                Ok(decoder) => {
                    p.cur().append(decoder);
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
        if on {
            // 与交叉淡化互斥
            inner.crossfade_ms = 0;
            self.end_fade(&mut inner);
        }
        self.resync_pending(&mut inner);
        drop(inner);
        self.persist();
    }

    /// 交叉淡化：`on` 为开关，`seconds` 由服务端 clamp 到 1–12 秒；与无缝播放互斥。
    /// 只改时长时不动正在进行的淡化，重复下发同样的值（互斥切换会多发一条）直接忽略。
    pub fn set_crossfade(&self, on: bool, seconds: u64) {
        let next = if on { seconds.clamp(1, 12) * 1000 } else { 0 };
        let mut inner = self.inner.lock().unwrap();
        if inner.crossfade_ms == next && (!on || !inner.gapless) {
            return;
        }
        let toggled = (inner.crossfade_ms == 0) != (next == 0);
        inner.crossfade_ms = next;
        if on {
            inner.gapless = false;
        }
        if toggled {
            self.end_fade(&mut inner);
        }
        self.resync_pending(&mut inner);
        drop(inner);
        self.persist();
    }

    /// 何时允许淡化，返回实际时长（毫秒）：
    /// 开关开启、是自动切歌（单曲循环不算）、下一首不是当前曲目（同名文件重播不淡化）、
    /// 当前曲目比淡化时长更长（短曲目整首都在窗口里，直接硬切），且已进入淡化窗口。
    fn fade_due(
        crossfade_ms: u64,
        auto: bool,
        remaining_ms: u64,
        duration_ms: u64,
        same_next: bool,
    ) -> Option<u64> {
        let allowed = crossfade_ms > 0 && auto && !same_next && duration_ms > crossfade_ms;
        (allowed && remaining_ms > 0 && remaining_ms <= crossfade_ms).then_some(remaining_ms)
    }

    /// 接近曲尾时开始淡化：新曲挂到另一个 Player 上从 0 淡入，旧曲同时淡出
    fn maybe_fade(&self, inner: &mut Inner, pos_ms: u64) {
        if inner.crossfade_ms == 0
            || inner.fade_end_ms.is_some()
            || inner.fade_tail > 0
            || !inner.playing
        {
            return;
        }
        let Some(duration_ms) = inner
            .queue
            .get(inner.index)
            .map(|t| t.duration_ms.max(0) as u64)
        else {
            return;
        };
        let Some(next) = Self::step(inner, inner.repeat == Repeat::All) else {
            return;
        };
        let Some(fade_ms) = Self::fade_due(
            inner.crossfade_ms,
            inner.repeat != Repeat::One,
            duration_ms.saturating_sub(pos_ms),
            duration_ms,
            next == inner.index,
        ) else {
            return;
        };
        self.start_fade(inner, next, fade_ms);
    }

    /// 淡化一开始就把「当前曲目」切到新曲：索引、顺序位、进度、SMTC 与快照立刻一致
    fn start_fade(&self, inner: &mut Inner, next: usize, duration_ms: u64) {
        let Some(track) = inner.queue.get(next).cloned() else {
            return;
        };
        let Ok(decoder) = open_decoder(&track.path) else {
            // 打不开就不淡化，交给曲尾的自动切歌按原逻辑跳过
            return;
        };
        {
            let mut guard = self.players.lock().unwrap();
            let Some(p) = guard.as_mut() else {
                return;
            };
            let (i_new, i_old) = (1 - p.active, p.active);
            p.slots[i_new].clear();
            p.slots[i_new].set_volume(inner.volume);
            p.gains[i_new].set(0.0, 0);
            p.slots[i_new].append(Fade::new(decoder, p.gains[i_new].clone(), 0.0));
            p.slots[i_new].play();
            p.gains[i_new].set(1.0, duration_ms);
            p.gains[i_old].set(0.0, duration_ms);
            p.active = i_new;
        }
        inner.index = next;
        inner.order_pos = inner
            .order
            .iter()
            .position(|&x| x == next)
            .unwrap_or(inner.order_pos);
        inner.position_ms = 0;
        inner.fade_end_ms = Some(duration_ms);
        self.smtc_sync(inner);
    }

    /// 收尾淡化：旧音源 30ms 内降到 0（直接 clear 会硬切出爆音），当前音源补回目标音量。
    /// 手动切歌/seek/暂停/队列增删/清空/开关变化都走这里；真正 clear 在 tick 里等尾巴走完。
    /// 尾巴用 tick 计数而不是播放位置：位置会被 load_track/seek 改写，当截止点会落空。
    fn end_fade(&self, inner: &mut Inner) {
        if inner.fade_end_ms.is_none() && inner.fade_tail == 0 {
            return;
        }
        let mut guard = self.players.lock().unwrap();
        if let Some(p) = guard.as_mut() {
            let (i_cur, i_old) = (p.active, 1 - p.active);
            p.gains[i_old].set(0.0, FADE_TAIL_MS);
            p.gains[i_cur].set(1.0, FADE_TAIL_MS);
            p.slots[i_cur].set_volume(inner.volume);
        }
        inner.fade_end_ms = None;
        // 两次 tick（≥250ms 音频）足以走完 30ms 尾巴
        inner.fade_tail = 2;
    }

    /// 尾巴走完：停掉旧音源，两个槽位都回到满增益待命
    fn finish_fade(&self, inner: &mut Inner) {
        inner.fade_end_ms = None;
        inner.fade_tail = 0;
        let mut guard = self.players.lock().unwrap();
        if let Some(p) = guard.as_mut() {
            let (i_cur, i_old) = (p.active, 1 - p.active);
            p.slots[i_old].clear();
            p.slots[i_old].set_volume(inner.volume);
            p.gains[i_old].set(1.0, 0);
            p.slots[i_cur].set_volume(inner.volume);
            p.gains[i_cur].set(1.0, 0);
        }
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

    pub fn enqueue(&self, tracks: Vec<QueueTrack>) -> Result<()> {
        let mut inner = self.inner.lock().unwrap();
        self.end_fade(&mut inner);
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
            let pl = self.players.lock().unwrap();
            pl.as_ref().map(|p| p.cur().is_paused()).unwrap_or(true)
        };
        if !paused {
            // 暂停时立即收掉淡化，不留半截音量
            self.end_fade(&mut inner);
        }
        if let Some(p) = self.players.lock().unwrap().as_ref() {
            if paused {
                p.cur().play();
            } else {
                p.cur().pause();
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
        if let Some(p) = self.players.lock().unwrap().as_ref() {
            p.cur().play();
        }
        inner.playing = true;
        self.smtc_sync(&inner);
        drop(inner);
        self.persist();
        Ok(())
    }

    pub fn pause(&self) {
        let mut inner = self.inner.lock().unwrap();
        self.end_fade(&mut inner);
        if let Some(p) = self.players.lock().unwrap().as_ref() {
            p.cur().pause();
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
            self.end_fade(&mut inner);
            if let Some(p) = self.players.lock().unwrap().as_ref() {
                let _ = p.cur().try_seek(Duration::ZERO);
                if inner.playing {
                    p.cur().play();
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
        self.end_fade(&mut inner);
        if let Some(p) = self.players.lock().unwrap().as_ref() {
            p.cur().clear();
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
        self.end_fade(&mut inner);
        let duration = inner
            .queue
            .get(inner.index)
            .map(|t| t.duration_ms.max(0) as u64)
            .unwrap_or(ms);
        let target = ms.min(duration);
        if let Some(p) = self.players.lock().unwrap().as_ref() {
            p.cur()
                .try_seek(Duration::from_millis(target))
                .map_err(|e| anyhow!("跳转失败: {e}"))?;
            if inner.playing {
                p.cur().play();
            } else {
                p.cur().pause();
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
        if let Some(p) = self.players.lock().unwrap().as_ref() {
            // 淡化中的旧音源也要跟着变：否则静音后旧曲还会按原音量响完整个淡化
            for slot in &p.slots {
                slot.set_volume(v);
            }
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
        self.end_fade(&mut inner);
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
            self.end_fade(&mut inner);
            if let Some(p) = self.players.lock().unwrap().as_ref() {
                p.cur().clear();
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
        self.end_fade(&mut inner);
        if let Some(p) = self.players.lock().unwrap().as_ref() {
            p.cur().clear();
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
        let mut inner = self.inner.lock().unwrap();
        // 锁顺序统一为 inner → players：位置与状态必须来自同一时刻，
        // 否则命令线程刚换曲时会把旧曲位置写进新曲（进而误判淡化窗口）
        let (empty, pos_ms) = {
            let pl = self.players.lock().unwrap();
            match pl.as_ref() {
                Some(p) => (p.cur().empty(), p.cur().get_pos().as_millis() as u64),
                None => (true, 0),
            }
        };
        let mut advance = false;
        let mut persist = false;
        {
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
                    self.maybe_fade(&mut inner, pos_ms);
                }
            }
            // 手动打断的尾巴按 tick 计数收；正常淡化按播放位置收（与增益斜坡同一个时钟）
            if inner.fade_tail > 0 {
                inner.fade_tail -= 1;
                if inner.fade_tail == 0 {
                    self.finish_fade(&mut inner);
                    persist = true;
                }
            } else if inner
                .fade_end_ms
                .is_some_and(|end| inner.position_ms >= end)
            {
                self.finish_fade(&mut inner);
                persist = true;
            }
            inner.tick = inner.tick.wrapping_add(1);
            if inner.tick.is_multiple_of(20) {
                persist = true;
            }
        }
        drop(inner);
        if advance {
            self.advance_auto();
        }
        if persist {
            self.persist();
            self.smtc_progress();
        }
    }

    pub fn is_playing(&self) -> bool {
        self.inner.lock().unwrap().playing
    }

    /// 当前曲目（只克隆一首，供任务栏缩略图等高频轻量读取）
    pub fn current_track(&self) -> Option<QueueTrack> {
        let inner = self.inner.lock().unwrap();
        inner.queue.get(inner.index).cloned()
    }

    /// 内嵌封面落盘目录（封面文件名为 `tracks.cover`）
    pub fn covers_dir(&self) -> &std::path::Path {
        &self.covers_dir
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

    fn engine() -> (tempfile::TempDir, Arc<PlayerEngine>) {
        let dir = tempfile::tempdir().unwrap();
        let engine = PlayerEngine::new(dir.path().join("library.db"), dir.path().to_path_buf());
        (dir, engine)
    }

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

    #[test]
    fn fade_starts_only_for_auto_transition_to_a_different_track() {
        // 自动切歌 + 进入窗口：允许，时长取剩余时间
        assert_eq!(PlayerEngine::fade_due(3000, true, 2000, 200_000, false), Some(2000));
        // 手动切歌不淡化
        assert_eq!(PlayerEngine::fade_due(3000, false, 2000, 200_000, false), None);
        // 同一首（单曲循环、队列只有一首）不淡化
        assert_eq!(PlayerEngine::fade_due(3000, true, 2000, 200_000, true), None);
        // 还没进窗口
        assert_eq!(PlayerEngine::fade_due(3000, true, 4000, 200_000, false), None);
        // 开关关闭
        assert_eq!(PlayerEngine::fade_due(0, true, 2000, 200_000, false), None);
        // 曲目比淡化时长还短：整首都在窗口里，直接硬切
        assert_eq!(PlayerEngine::fade_due(3000, true, 2000, 2500, false), None);
    }

    #[test]
    fn crossfade_is_clamped_to_1_12_seconds_and_excludes_gapless() {
        let (_dir, engine) = engine();
        engine.set_crossfade(true, 0);
        assert_eq!(engine.inner.lock().unwrap().crossfade_ms, 1000);
        engine.set_crossfade(true, 99);
        assert_eq!(engine.inner.lock().unwrap().crossfade_ms, 12_000);

        engine.set_gapless(true);
        assert!(engine.inner.lock().unwrap().gapless);
        assert_eq!(engine.inner.lock().unwrap().crossfade_ms, 0, "开无缝播放要关交叉淡化");

        engine.set_crossfade(true, 3);
        {
            let inner = engine.inner.lock().unwrap();
            assert_eq!(inner.crossfade_ms, 3000);
            assert!(!inner.gapless, "开交叉淡化要关无缝播放");
        }

        engine.set_crossfade(false, 3);
        assert_eq!(engine.inner.lock().unwrap().crossfade_ms, 0);
    }

    #[test]
    fn fade_ramps_from_silence_to_full_and_back() {
        let source = rodio::buffer::SamplesBuffer::new(
            std::num::NonZeroU16::new(1).unwrap(),
            std::num::NonZeroU32::new(1000).unwrap(),
            vec![1.0f32; 2000],
        );
        let control = GainControl::new();
        let mut faded = Fade::new(source, control.clone(), 0.0);
        // 1kHz 单声道，500ms 就是 500 个样本
        control.set(1.0, 500);
        let up: Vec<f32> = (&mut faded).take(500).collect();
        assert!(up[0] < 0.01, "从静音起步：{}", up[0]);
        assert!((up[249] - 0.5).abs() < 0.02, "半程约一半音量：{}", up[249]);
        assert!((up[499] - 1.0).abs() < 0.01, "到时满音量：{}", up[499]);

        control.set(0.0, 500);
        let down: Vec<f32> = faded.by_ref().take(500).collect();
        assert!(down[499].abs() < 0.01, "淡出到静音：{}", down[499]);
        assert!(down.windows(2).all(|w| w[0] >= w[1]), "淡出单调不回升");
    }

    /// 两段等幅音源交叉淡化：和应恒定，既不出现静音缺口，也没有增益跳变（爆音）
    #[test]
    fn mix_of_two_faded_sources_stays_constant() {
        let channels = std::num::NonZeroU16::new(1).unwrap();
        let rate = std::num::NonZeroU32::new(44_100).unwrap();
        let (mixer, mut out) = rodio::mixer::mixer(channels, rate);
        let (a, b) = (Player::connect_new(&mixer), Player::connect_new(&mixer));
        let (gain_a, gain_b) = (GainControl::new(), GainControl::new());
        // 2 秒等幅直流，A 从满音量起播，B 从静音起播
        let flat = || rodio::buffer::SamplesBuffer::new(channels, rate, vec![1.0f32; 88_200]);
        gain_a.set(1.0, 0);
        gain_b.set(0.0, 0);
        a.append(Fade::new(flat(), gain_a.clone(), 1.0));
        b.append(Fade::new(flat(), gain_b.clone(), 0.0));
        a.play();
        b.play();

        let mut samples: Vec<f32> = (&mut out).take(22_050).collect();
        // 0.25 秒的交叉淡化：A 淡出、B 淡入
        gain_a.set(0.0, 250);
        gain_b.set(1.0, 250);
        samples.extend((&mut out).take(44_100).collect::<Vec<f32>>());

        // 起播最初约 10ms 是 Player/队列的静音预热，与淡化无关，不参与断言
        let steady = &samples[2_000..];
        let bad = steady.iter().position(|s| (s - 1.0).abs() > 0.01);
        assert!(
            bad.is_none(),
            "淡化全程和应恒为 1，第 {:?} 个样本偏差 {:?}",
            bad,
            bad.map(|i| steady[i])
        );
    }
}
