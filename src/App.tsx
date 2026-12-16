import { open } from "@tauri-apps/plugin-dialog";
import { Loader2, MoreHorizontal } from "lucide-react";
import { IconPlay, IconShuffle } from "@/components/transport-icons";
import { AnimatePresence, motion } from "motion/react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";

import { PlayerQueuePanel } from "@/components/player-queue-panel";
import { NewPlaylistDialog } from "@/components/playlist-dialogs";
import { SettingsDialog } from "@/components/settings-dialog";
import { TagEditDialog } from "@/components/tag-edit-dialog";
import { TopBar, type NavKind } from "@/components/top-bar";
import { ScrollArea } from "@/components/ui/scroll-area";
import {
  AlbumDetailView,
  AlbumsView,
  ArtistDetailView,
  ArtistsView,
  GenreDetailView,
  GenresView,
  LibraryEmpty,
  PlaylistDetailView,
  PlaylistDropOverlay,
  PlaylistsView,
  SearchView,
  TracksView,
  type ViewActions,
} from "@/components/views";
import { TRACK_DRAG_MIME } from "@/components/track-list";
import { useColorTheme } from "@/hooks/use-color-theme";
import { useLibrary } from "@/hooks/use-library";
import { useMotionPreference } from "@/hooks/use-motion";
import { usePlayer } from "@/hooks/use-player";
import { usePlaylists } from "@/hooks/use-playlists";
import { useTexture } from "@/hooks/use-texture";
import { useZoom } from "@/hooks/use-zoom";
import { api, initAppInfo, type AppInfo, type Track } from "@/lib/api";
import { groupAlbums, groupArtists, groupGenres, searchAll } from "@/lib/library";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

type View =
  | { kind: "tracks" }
  | { kind: "albums" }
  | { kind: "album"; key: string }
  | { kind: "artists" }
  | { kind: "artist"; name: string }
  | { kind: "genres" }
  | { kind: "genre"; name: string }
  | { kind: "playlists" }
  | { kind: "playlist"; id: number };

function navKindOf(v: View): NavKind {
  switch (v.kind) {
    case "albums":
    case "album":
      return "albums";
    case "artists":
    case "artist":
      return "artists";
    case "genres":
    case "genre":
      return "genres";
    case "playlists":
    case "playlist":
      return "playlists";
    default:
      return "tracks";
  }
}

export default function App() {
  const library = useLibrary();
  const player = usePlayer();
  const zoom = useZoom();
  const { playlists, refresh: refreshPlaylists } = usePlaylists();
  const { setColorTheme, custom, randomize, overrideToken, resetToken, resetMode } = useColorTheme();
  const { texture, setLevel: setTextureLevel } = useTexture();
  const { reduced, reduceMotion, setReduceMotion } = useMotionPreference();
  const [gapless, setGapless] = useState(() => localStorage.getItem("localplayer.gapless") === "1");
  const [crossfade, setCrossfade] = useState(
    () => localStorage.getItem("localplayer.crossfade") === "1",
  );
  const [crossfadeSecs, setCrossfadeSecs] = useState(() => {
    const saved = Math.round(Number(localStorage.getItem("localplayer.crossfadeSecs")));
    return saved >= 1 && saved <= 12 ? saved : 3;
  });
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [booted, setBooted] = useState(false);
  const [bootError, setBootError] = useState<string | null>(null);
  const [view, setView] = useState<View>({ kind: "tracks" });
  const [history, setHistory] = useState<View[]>([]);
  const [query, setQuery] = useState("");
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [fabOpen, setFabOpen] = useState(false);
  const [newPlaylistTracks, setNewPlaylistTracks] = useState<Track[] | null>(null);
  const [tagEditTracks, setTagEditTracks] = useState<Track[] | null>(null);
  const [draggingTracks, setDraggingTracks] = useState(false);

  const { tracks, folders, scanning, progress, refresh } = library;
  const folderCounts = useMemo(() => {
    const counts: Record<string, number> = {};
    for (const f of folders) {
      const prefix = f.toLowerCase().replace(/[\\/]+$/, "");
      counts[f] = tracks.filter((t) =>
        t.path.toLowerCase().startsWith(`${prefix}\\`) ||
        t.path.toLowerCase().startsWith(`${prefix}/`),
      ).length;
    }
    return counts;
  }, [tracks, folders]);
  const albums = useMemo(() => groupAlbums(tracks), [tracks]);
  const artists = useMemo(() => groupArtists(tracks), [tracks]);
  const genres = useMemo(() => groupGenres(tracks), [tracks]);
  const currentId = player.snap?.current?.id ?? null;
  const playing = player.snap?.playing ?? false;

  // 音量（设置页调节；记忆上次非零音量用于取消静音）
  const volumePct = Math.round((player.snap?.volume ?? 0.8) * 100);
  const lastVolumeRef = useRef(0.8);
  useEffect(() => {
    const v = player.snap?.volume;
    if (v && v > 0) lastVolumeRef.current = v;
  }, [player.snap?.volume]);

  useEffect(() => {
    initAppInfo()
      .then((i) => {
        setInfo(i);
        setBooted(true);
      })
      .catch((e) => {
        setBootError(String(e));
      });
  }, []);

  // 无缝播放开关（实验）：本地记忆，启动时同步给播放引擎
  useEffect(() => {
    api.setGapless(gapless).catch(() => {});
  }, [gapless]);

  // 交叉淡化：本地记忆，启动时同步给播放引擎
  useEffect(() => {
    api.setCrossfade(crossfade, crossfadeSecs).catch(() => {});
  }, [crossfade, crossfadeSecs]);

  // 两者互斥：开一个就把另一个关掉（含本地记忆，两边状态一致）
  const changeGapless = (on: boolean) => {
    localStorage.setItem("localplayer.gapless", on ? "1" : "0");
    setGapless(on);
    if (on) {
      localStorage.setItem("localplayer.crossfade", "0");
      setCrossfade(false);
    }
  };

  const changeCrossfade = (on: boolean) => {
    localStorage.setItem("localplayer.crossfade", on ? "1" : "0");
    setCrossfade(on);
    if (on) {
      localStorage.setItem("localplayer.gapless", "0");
      setGapless(false);
    }
  };

  const changeCrossfadeSecs = (secs: number) => {
    const s = Math.min(12, Math.max(1, Math.round(secs)));
    localStorage.setItem("localplayer.crossfadeSecs", String(s));
    setCrossfadeSecs(s);
  };

  // 空格键播放/暂停
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.code !== "Space" || e.repeat) return;
      // 对话框打开时不抢空格（歌词对轴等需要空格）
      if (document.querySelector('[role="dialog"]')) return;
      const el = e.target as HTMLElement | null;
      if (el?.closest("input, textarea, select, button, [contenteditable='true']")) return;
      e.preventDefault();
      player.toggle();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [player]);

  // 切换视图或搜索时收起右下角菜单
  useEffect(() => setFabOpen(false), [view, query]);

  // 拖起曲目时在左侧浮出播放列表投放面板
  useEffect(() => {
    const start = (e: DragEvent) => {
      if (
        e.dataTransfer?.types.includes(TRACK_DRAG_MIME) ||
        e.dataTransfer?.getData(TRACK_DRAG_MIME)
      ) {
        setDraggingTracks(true);
      }
    };
    const end = () => setDraggingTracks(false);
    window.addEventListener("dragstart", start);
    window.addEventListener("dragend", end);
    window.addEventListener("drop", end);
    return () => {
      window.removeEventListener("dragstart", start);
      window.removeEventListener("dragend", end);
      window.removeEventListener("drop", end);
    };
  }, []);

  const navigate = useCallback(
    (v: View) => {
      setHistory((h) => [...h, view]);
      setView(v);
      setQuery("");
    },
    [view],
  );

  const goBack = () => {
    if (!history.length) return;
    setView(history[history.length - 1]);
    setHistory(history.slice(0, -1));
    setQuery("");
  };

  const goRoot = (kind: NavKind) => {
    setView({ kind } as View);
    setHistory([]);
    setQuery("");
  };

  const actions: ViewActions = useMemo(() => {
    const addIdsToPlaylist = (playlistId: number, ids: number[]) => {
      const target = playlists.find((p) => p.id === playlistId);
      const name = target?.name ?? "播放列表";
      api
        .playlistAdd(playlistId, ids)
        .then((r) => {
          toast.success(
            r.added === 0 && r.skipped
              ? `「${name}」中已存在这 ${r.skipped} 首`
              : `已加入「${name}」${r.added} 首${r.skipped ? `，跳过 ${r.skipped} 首已存在` : ""}`,
          );
          refreshPlaylists();
        })
        .catch((e) => toast.error(`加入播放列表失败：${e}`));
    };
    return {
      play: (list, start) => {
        player.playList(list, start).catch((e) => toast.error(`播放失败：${e}`));
      },
      playShuffled: (list) => {
        player.playShuffled(list).catch((e) => toast.error(`播放失败：${e}`));
      },
      enqueue: (list) => {
        player
          .enqueue(list)
          .then(() => toast.success(`已加入播放队列 · ${list.length} 首`))
          .catch((e) => toast.error(`加入队列失败：${e}`));
      },
      playlists,
      addToPlaylist: (playlistId, list) => {
        if (playlistId == null) {
          setNewPlaylistTracks(list);
          return;
        }
        addIdsToPlaylist(
          playlistId,
          list.map((t) => t.id),
        );
      },
      addIdsToPlaylist,
      editTags: (list) => setTagEditTracks(list),
      refreshPlaylists,
      openPlaylist: (id) => navigate({ kind: "playlist", id }),
      openAlbum: (key) => navigate({ kind: "album", key }),
      openArtist: (name) => navigate({ kind: "artist", name }),
      openGenre: (name) => navigate({ kind: "genre", name }),
      back: goBack,
      canGoBack: history.length > 0,
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [player, navigate, history.length, playlists, refreshPlaylists]);

  const pickFolder = async () => {
    try {
      const dir = await open({ directory: true, multiple: false, title: "选择音乐文件夹" });
      if (typeof dir === "string") {
        await api.addFolder(dir);
        await refresh();
        toast.success("已添加文件夹，正在扫描…");
      }
    } catch (e) {
      toast.error(`添加文件夹失败：${e}`);
    }
  };

  const removeFolder = async (path: string) => {
    if (!window.confirm(`从曲库移除该文件夹？\n${path}`)) return;
    try {
      await api.removeFolder(path);
      await refresh();
    } catch (e) {
      toast.error(`移除失败：${e}`);
    }
  };

  const rescan = () => {
    api.rescan().catch((e) => toast.error(`扫描失败：${e}`));
  };

  const libraryEmpty = tracks.length === 0;
  const activeKind = navKindOf(view);

  const album = view.kind === "album" ? albums.find((a) => a.key === view.key) : undefined;
  const artist = view.kind === "artist" ? artists.find((a) => a.name === view.name) : undefined;
  const genre = view.kind === "genre" ? genres.find((g) => g.name === view.name) : undefined;
  const playlist = view.kind === "playlist" ? playlists.find((p) => p.id === view.id) : undefined;
  // 详情页里顶栏搜索框就地过滤；顶层视图才切到全局搜索
  const inDetail =
    (view.kind === "album" && !!album) ||
    (view.kind === "artist" && !!artist) ||
    (view.kind === "genre" && !!genre) ||
    (view.kind === "playlist" && !!playlist);
  const searchActive = query.trim().length > 0 && !inDetail;
  const searchPlaceholder = !inDetail
    ? "搜索曲目、专辑、艺术家"
    : view.kind === "album"
      ? "在此专辑中搜索"
      : view.kind === "artist"
        ? "在此艺术家中搜索"
        : view.kind === "genre"
          ? "在此流派中搜索"
          : "在播放列表中搜索";

  // 右下角悬浮组作用的曲目集合（列表页与搜索结果页）
  const floatingTracks = searchActive
    ? searchAll(tracks, query).tracks
    : view.kind === "tracks" && !libraryEmpty
      ? tracks
      : null;

  // 主内容进入动画的身份：视图（含详情键）或搜索/空态切换；同一视图内改搜索词不重播
  const viewKey = !booted
    ? "boot"
    : searchActive
      ? "search"
      : libraryEmpty
        ? "empty"
        : view.kind === "album"
          ? album
            ? `album:${view.key}`
            : "albums"
          : view.kind === "artist"
            ? artist
              ? `artist:${view.name}`
              : "artists"
            : view.kind === "genre"
              ? genre
                ? `genre:${view.name}`
                : "genres"
              : view.kind === "playlist"
                ? playlist
                  ? `playlist:${view.id}`
                  : "playlists"
                : view.kind;

  let content: React.ReactNode;
  if (!booted) {
    content = (
      <div className="grid h-full place-items-center text-xs text-muted-foreground">
        {bootError ? `初始化失败：${bootError}` : <Loader2 className="size-5 animate-spin" />}
      </div>
    );
  } else if (searchActive) {
    content = (
      <SearchView
        tracks={tracks}
        query={query}
        currentId={currentId}
        playing={playing}
        actions={actions}
      />
    );
  } else if (libraryEmpty) {
    content = <LibraryEmpty hasFolders={folders.length > 0} scanning={scanning} onPickFolder={pickFolder} />;
  } else if (view.kind === "albums" || (view.kind === "album" && !album)) {
    content = <AlbumsView albums={albums} actions={actions} />;
  } else if (view.kind === "album" && album) {
    content = (
      <AlbumDetailView
        album={album}
        filter={query}
        currentId={currentId}
        playing={playing}
        actions={actions}
      />
    );
  } else if (view.kind === "artists" || (view.kind === "artist" && !artist)) {
    content = <ArtistsView artists={artists} actions={actions} />;
  } else if (view.kind === "artist" && artist) {
    content = (
      <ArtistDetailView
        artist={artist}
        albums={albums}
        filter={query}
        currentId={currentId}
        playing={playing}
        actions={actions}
      />
    );
  } else if (view.kind === "genres" || (view.kind === "genre" && !genre)) {
    content = <GenresView genres={genres} actions={actions} />;
  } else if (view.kind === "genre" && genre) {
    content = (
      <GenreDetailView
        genre={genre}
        filter={query}
        currentId={currentId}
        playing={playing}
        actions={actions}
      />
    );
  } else if (view.kind === "playlists") {
    content = <PlaylistsView actions={actions} />;
  } else if (view.kind === "playlist") {
    content = playlist ? (
      <PlaylistDetailView
        playlist={playlist}
        libraryTracks={tracks}
        filter={query}
        currentId={currentId}
        playing={playing}
        actions={actions}
      />
    ) : (
      <PlaylistsView actions={actions} />
    );
  } else {
    content = (
      <TracksView tracks={tracks} currentId={currentId} playing={playing} actions={actions} />
    );
  }

  return (
    <div className="flex h-screen min-h-0 overflow-hidden bg-background text-foreground">
      <PlayerQueuePanel player={player} />
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        <TopBar
          active={activeKind}
          onNavigate={goRoot}
          query={query}
          onQueryChange={setQuery}
          placeholder={searchPlaceholder}
          scanning={scanning}
          progress={progress}
          onOpenSettings={() => setSettingsOpen(true)}
          onOpenMini={() => {
            api.openMini().catch((e) => toast.error(`打开迷你播放器失败：${e}`));
          }}
        />
        <main className="relative flex min-h-0 min-w-0 flex-1 flex-col">
          <ScrollArea className="min-h-0 flex-1">
            <div className={cn("px-3", floatingTracks && floatingTracks.length > 0 ? "pb-20" : "pb-3")}>
              {/* 只做进入动画，不等待退出，避免拖慢导航 */}
              <motion.div
                key={viewKey}
                initial={reduced ? false : { opacity: 0, y: 5 }}
                animate={{ opacity: 1, y: 0 }}
                transition={reduced ? { duration: 0 } : { duration: 0.18, ease: "easeOut" }}
              >
                {content}
              </motion.div>
            </div>
          </ScrollArea>
          {floatingTracks && floatingTracks.length > 0 && (
            <div className="pointer-events-none absolute right-4 bottom-4 z-20">
              <div className="group pointer-events-auto flex flex-col items-end gap-1.5">
                <div
                  className={cn(
                    "flex flex-col items-end gap-1.5 transition-[translate,opacity] duration-150 ease-out",
                    fabOpen
                      ? "pointer-events-auto translate-y-0 opacity-100"
                      : "pointer-events-none translate-y-2 opacity-0 group-hover:pointer-events-auto group-hover:translate-y-0 group-hover:opacity-100",
                  )}
                >
                  <Button
                    size="xs"
                    variant="secondary"
                    className="fab-glass rounded-full shadow-lg"
                    onClick={() => {
                      setFabOpen(false);
                      actions.playShuffled(floatingTracks);
                    }}
                  >
                    <IconShuffle /> 随机播放
                  </Button>
                  <Button
                    size="xs"
                    variant="secondary"
                    className="fab-glass rounded-full shadow-lg"
                    onClick={() => {
                      setFabOpen(false);
                      actions.play(floatingTracks, 0);
                    }}
                  >
                    <IconPlay /> 播放全部
                  </Button>
                </div>
                <Button
                  variant="secondary"
                  size="icon"
                  className="fab-glass size-7 rounded-full shadow-lg"
                  onClick={() => setFabOpen((v) => !v)}
                  aria-label="更多操作"
                  aria-expanded={fabOpen}
                >
                  <MoreHorizontal className="size-4" />
                </Button>
              </div>
            </div>
          )}
        </main>
      </div>
      <NewPlaylistDialog
        open={newPlaylistTracks !== null}
        onOpenChange={(open) => {
          if (!open) setNewPlaylistTracks(null);
        }}
        tracks={newPlaylistTracks ?? []}
        onCreated={() => {
          setNewPlaylistTracks(null);
          refreshPlaylists();
        }}
      />
      {tagEditTracks && (
        <TagEditDialog
          tracks={tagEditTracks}
          libraryTracks={tracks}
          onClose={() => setTagEditTracks(null)}
          onSaved={refresh}
        />
      )}
      <SettingsDialog
        open={settingsOpen}
        onOpenChange={setSettingsOpen}
        customTheme={custom}
        onRandomTheme={randomize}
        onResetToDefault={() => setColorTheme("classic")}
        onTokenOverride={overrideToken}
        onTokenReset={resetToken}
        onModeReset={resetMode}
        texture={texture}
        onTextureLevelChange={setTextureLevel}
        reduceMotion={reduceMotion}
        onReduceMotionChange={setReduceMotion}
        info={info}
        folders={folders}
        folderCounts={folderCounts}
        scanning={scanning}
        progress={progress}
        onPickFolder={pickFolder}
        onRemoveFolder={removeFolder}
        onRescan={rescan}
        onRevealDataDir={() => {
          if (info) api.reveal(info.data_dir).catch(() => {});
        }}
        zoom={zoom.zoom}
        zoomIn={zoom.zoomIn}
        zoomOut={zoom.zoomOut}
        zoomReset={zoom.zoomReset}
        volume={volumePct}
        onVolumeChange={(v) => player.setVolume(v / 100)}
        onToggleMute={() => player.setVolume(volumePct > 0 ? 0 : lastVolumeRef.current)}
        gapless={gapless}
        onGaplessChange={changeGapless}
        crossfade={crossfade}
        crossfadeSecs={crossfadeSecs}
        onCrossfadeChange={changeCrossfade}
        onCrossfadeSecsChange={changeCrossfadeSecs}
      />
      <AnimatePresence>
        {draggingTracks && playlists.length > 0 && (
          <PlaylistDropOverlay
            key="playlist-drop-overlay"
            playlists={playlists}
            onAdd={actions.addIdsToPlaylist}
          />
        )}
      </AnimatePresence>
      <div className="grain-overlay" aria-hidden />
    </div>
  );
}
