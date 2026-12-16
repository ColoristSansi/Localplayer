import { convertFileSrc, invoke } from "@tauri-apps/api/core";

export type RepeatMode = "off" | "all" | "one";

export interface Track {
  id: number;
  path: string;
  title: string;
  artist: string;
  album: string;
  album_artist: string;
  genre: string;
  track_no: number | null;
  disc_no: number | null;
  duration_ms: number;
  cover: string | null;
  added_at: number;
}

export interface QueueTrack {
  id: number;
  path: string;
  title: string;
  artist: string;
  album: string;
  cover: string | null;
  duration_ms: number;
}

export interface PlayerSnapshot {
  playing: boolean;
  position_ms: number;
  volume: number;
  repeat: RepeatMode;
  shuffle: boolean;
  index: number;
  queue: QueueTrack[];
  current: QueueTrack | null;
}

export interface PlaylistSummary {
  id: number;
  name: string;
  count: number;
  cover: string | null;
}

export interface PlaylistEntry extends Track {
  entry_id: number;
}

export interface PlaylistAddResult {
  added: number;
  skipped: number;
}

/** 删除播放列表时的快照，用于撤销（按 position 排序的全部路径） */
export interface PlaylistSnapshot {
  name: string;
  paths: string[];
}

export interface AppInfo {
  version: string;
  data_dir: string;
  covers_dir: string;
}

export interface ScanSummary {
  added: number;
  updated: number;
  removed: number;
  total: number;
  skipped: number;
  errors: string[];
}

export interface ScanProgress {
  scanned: number;
  total: number;
}

/** 编辑器提交的一行，time 为毫秒；-1 表示无时间戳（混合/纯文本保存） */
export interface NewLyricLine {
  time: number;
  text: string;
}

export type TagWriteResult =
  | { status: "written" }
  | { status: "unsupported" }
  | { status: "failed"; message: string };

export interface SaveLyricsResult {
  lrc_path: string;
  tag: TagWriteResult | null;
}

export interface LyricsCandidate {
  source: "lrclib" | "netease";
  id: number;
  title: string;
  artist: string;
  album: string;
  duration_ms: number;
  /** null 表示要载入歌词后才能确认（网易云） */
  synced: boolean | null;
  /** LRCLIB 随搜索结果返回；网易云为 null，需再取 */
  lyrics: string | null;
}

/** 属性标签编辑：只传用户改动过的字段，未出现的字段保持该曲目原值 */
export interface TrackTagEdit {
  id: number;
  title?: string;
  artist?: string;
  album?: string;
  album_artist?: string;
  genre?: string;
}

export type TagEditItem =
  | { id: number; file_name: string; status: "written" }
  | { id: number; file_name: string; status: "unsupported" }
  | { id: number; file_name: string; status: "failed"; message: string };

export interface TagEditResult {
  succeeded: number;
  failed: number;
  items: TagEditItem[];
}

let coversDir = "";
export function coverSrc(cover: string | null): string | null {
  if (!cover || !coversDir) return null;
  return convertFileSrc(`${coversDir}\\${cover}`);
}

export async function initAppInfo(): Promise<AppInfo> {
  const info = await invoke<AppInfo>("get_app_info");
  coversDir = info.covers_dir;
  return info;
}

export const api = {
  listTracks: () => invoke<Track[]>("list_tracks"),
  listFolders: () => invoke<string[]>("list_folders"),
  addFolder: (path: string) => invoke<void>("add_folder", { path }),
  removeFolder: (path: string) => invoke<void>("remove_folder", { path }),
  rescan: () => invoke<void>("rescan"),
  isScanning: () => invoke<boolean>("is_scanning"),
  reveal: (path: string) => invoke<void>("reveal_in_explorer", { path }),
  lyrics: (id: number) => invoke<string | null>("track_lyrics", { id }),
  saveLyrics: (id: number, lines: NewLyricLine[], writeTag: boolean, header: string[]) =>
    invoke<SaveLyricsResult>("save_lyrics", { id, lines, writeTag, header }),
  searchLyrics: (title: string, artist: string, album: string, durationMs: number) =>
    invoke<LyricsCandidate[]>("search_lyrics", { title, artist, album, durationMs }),
  neteaseLyrics: (id: number) => invoke<string>("netease_lyrics", { id }),
  saveTrackTags: (edits: TrackTagEdit[]) =>
    invoke<TagEditResult>("save_track_tags", { edits }),

  state: () => invoke<PlayerSnapshot>("player_state"),
  playQueue: (ids: number[], start: number) => invoke<void>("play_queue", { ids, start }),
  playShuffled: (ids: number[]) => invoke<void>("play_shuffled", { ids }),
  enqueue: (ids: number[]) => invoke<void>("enqueue", { ids }),
  toggle: () => invoke<void>("toggle_play"),
  next: () => invoke<void>("next_track"),
  prev: () => invoke<void>("prev_track"),
  seek: (ms: number) => invoke<void>("seek", { ms }),
  setVolume: (volume: number) => invoke<void>("set_volume", { volume }),
  setRepeat: (mode: RepeatMode) => invoke<void>("set_repeat", { mode }),
  setShuffle: (on: boolean) => invoke<void>("set_shuffle", { on }),
  setGapless: (on: boolean) => invoke<void>("set_gapless", { on }),
  setCrossfade: (on: boolean, seconds: number) =>
    invoke<void>("set_crossfade", { on, seconds }),
  queueRemove: (index: number) => invoke<void>("queue_remove", { index }),
  queueJump: (index: number) => invoke<void>("queue_jump", { index }),
  queueClear: () => invoke<void>("queue_clear"),
  openMini: () => invoke<void>("open_mini_player"),
  closeMini: () => invoke<void>("close_mini_player"),

  listPlaylists: () => invoke<PlaylistSummary[]>("list_playlists"),
  playlistTracks: (playlistId: number) =>
    invoke<PlaylistEntry[]>("playlist_tracks", { playlistId }),
  createPlaylist: (name: string, ids: number[]) =>
    invoke<number>("create_playlist", { name, ids }),
  renamePlaylist: (playlistId: number, name: string) =>
    invoke<void>("rename_playlist", { playlistId, name }),
  deletePlaylist: (playlistId: number) =>
    invoke<PlaylistSnapshot>("delete_playlist", { playlistId }),
  restorePlaylist: (name: string, paths: string[]) =>
    invoke<number>("restore_playlist", { name, paths }),
  playlistAdd: (playlistId: number, ids: number[]) =>
    invoke<PlaylistAddResult>("playlist_add", { playlistId, ids }),
  playlistMove: (sourceId: number, targetId: number, entryIds: number[]) =>
    invoke<PlaylistAddResult>("playlist_move", { sourceId, targetId, entryIds }),
  playlistRemove: (playlistId: number, entryIds: number[]) =>
    invoke<void>("playlist_remove_entries", { playlistId, entryIds }),
  playlistReorder: (playlistId: number, entryIds: number[]) =>
    invoke<void>("playlist_reorder", { playlistId, entryIds }),
};
