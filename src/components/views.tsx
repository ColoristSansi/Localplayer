import { Cover } from "@/components/cover";
import {
  CopyMoveDialog,
  DeletePlaylistDialog,
  AddTracksDialog,
} from "@/components/playlist-dialogs";
import { TRACK_DRAG_MIME, TrackList } from "@/components/track-list";
import { Button } from "@/components/ui/button";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuTrigger,
} from "@/components/ui/context-menu";
import { Input } from "@/components/ui/input";
import { useMotionPreference } from "@/hooks/use-motion";
import { api, type PlaylistEntry, type PlaylistSummary, type Track } from "@/lib/api";
import {
  artistAlbums,
  filterTracks,
  searchAll,
  type AlbumGroup,
  type ArtistGroup,
  type GenreGroup,
} from "@/lib/library";
import { formatDuration } from "@/lib/format";
import { cn } from "@/lib/utils";
import {
  ArrowLeft,
  Copy,
  Disc3,
  FolderInput,
  FolderPlus,
  ListPlus,
  Loader2,
  Play,
  Plus,
  Shuffle,
  Tag,
  Trash2,
  UserRound,
} from "lucide-react";
import { motion } from "motion/react";
import { useCallback, useEffect, useRef, useState } from "react";
import { toast } from "sonner";

export interface ViewActions {
  play: (tracks: Track[], start: number) => void;
  playShuffled: (tracks: Track[]) => void;
  enqueue: (tracks: Track[]) => void;
  playlists: PlaylistSummary[];
  addToPlaylist: (playlistId: number | null, tracks: Track[]) => void;
  addIdsToPlaylist: (playlistId: number, ids: number[]) => void;
  editTags: (tracks: Track[]) => void;
  refreshPlaylists: () => void;
  openPlaylist: (id: number) => void;
  openAlbum: (key: string) => void;
  openArtist: (name: string) => void;
  openGenre: (name: string) => void;
  back: () => void;
  canGoBack: boolean;
}

interface ListProps {
  currentId?: number | null;
  playing?: boolean;
  actions: ViewActions;
}

const GRID =
  "grid grid-cols-3 gap-3 sm:grid-cols-4 md:grid-cols-5 xl:grid-cols-6 2xl:grid-cols-8";

// 只保留最近一次删除的快照：连续删除时以最后一次为准（跨页面重进同样生效）
let lastDeleteToken: object | null = null;
let lastDeleteToastId: string | number | undefined;

function BackButton({ actions }: { actions: ViewActions }) {
  if (!actions.canGoBack) return null;
  return (
    <Button
      variant="ghost"
      size="xs"
      className="-ml-1.5 h-6 gap-1 px-1.5 text-[11px] text-muted-foreground"
      onClick={actions.back}
    >
      <ArrowLeft className="size-3.5" />
      返回
    </Button>
  );
}

function PlayButtons({ tracks, actions }: { tracks: Track[]; actions: ViewActions }) {
  return (
    <div className="flex shrink-0 items-center gap-1.5">
      <Button size="xs" disabled={!tracks.length} onClick={() => actions.play(tracks, 0)}>
        <Play /> 播放全部
      </Button>
      <Button
        size="xs"
        variant="secondary"
        disabled={!tracks.length}
        onClick={() => actions.playShuffled(tracks)}
      >
        <Shuffle /> 随机播放
      </Button>
    </div>
  );
}

function AlbumCard({ album, actions }: { album: AlbumGroup; actions: ViewActions }) {
  return (
    <button className="group text-left" onClick={() => actions.openAlbum(album.key)}>
      <Cover
        cover={album.cover}
        name={album.title}
        className="aspect-square w-full rounded-md shadow-sm transition-transform group-hover:scale-[1.02]"
      />
      <div className="mt-1.5 truncate text-xs font-medium">{album.title}</div>
      <div className="truncate text-[11px] text-muted-foreground">{album.artist}</div>
    </button>
  );
}

export function TracksView({ tracks, currentId, playing, actions }: ListProps & { tracks: Track[] }) {
  return (
    <div className="pt-2">
      <TrackList
        tracks={tracks}
        currentId={currentId}
        playing={playing}
        onPlay={actions.play}
        onEnqueue={actions.enqueue}
        playlists={actions.playlists}
        onAddToPlaylist={actions.addToPlaylist}
        onEditTags={actions.editTags}
        showGenre
        sortable
      />
    </div>
  );
}

export function AlbumsView({
  albums,
  actions,
}: {
  albums: AlbumGroup[];
  actions: ViewActions;
}) {
  return (
    <div className="pt-2">
      {albums.length === 0 ? (
        <div className="py-12 text-center text-xs text-muted-foreground">没有专辑</div>
      ) : (
        <div className={GRID}>
          {albums.map((a) => (
            <AlbumCard key={a.key} album={a} actions={actions} />
          ))}
        </div>
      )}
    </div>
  );
}

export function AlbumDetailView({
  album,
  filter,
  currentId,
  playing,
  actions,
}: ListProps & { album: AlbumGroup; filter?: string }) {
  const q = filter?.trim() ?? "";
  const visible = q ? filterTracks(album.tracks, q) : album.tracks;
  return (
    <div className="space-y-4 pb-3">
      <div className="pt-1">
        <BackButton actions={actions} />
      </div>
      <div className="flex items-end gap-4">
        <Cover
          cover={album.cover}
          name={album.title}
          className="size-36 shrink-0 rounded-lg shadow-lg"
        />
        <div className="min-w-0">
          <div className="text-[11px] tracking-wider text-muted-foreground">专辑</div>
          <h1 className="truncate text-2xl font-bold tracking-tight">{album.title}</h1>
          <div className="mt-0.5 text-xs text-muted-foreground">
            <button
              className="hover:text-foreground hover:underline"
              onClick={() => actions.openArtist(album.artist)}
            >
              {album.artist}
            </button>
            <span> · {q ? `${visible.length} / ${album.tracks.length}` : album.tracks.length} 首</span>
          </div>
          <div className="mt-2.5">
            <PlayButtons tracks={visible} actions={actions} />
          </div>
        </div>
      </div>
      <TrackList
        tracks={visible}
        currentId={currentId}
        playing={playing}
        onPlay={actions.play}
        onEnqueue={actions.enqueue}
        playlists={actions.playlists}
        onAddToPlaylist={actions.addToPlaylist}
        onEditTags={actions.editTags}
        showArtist={false}
        showAlbum={false}
        emptyText={q ? "没有匹配的曲目" : "没有曲目"}
      />
    </div>
  );
}

export function ArtistsView({
  artists,
  actions,
}: {
  artists: ArtistGroup[];
  actions: ViewActions;
}) {
  return (
    <div className="pt-2">
      {artists.length === 0 ? (
        <div className="py-12 text-center text-xs text-muted-foreground">没有艺术家</div>
      ) : (
        <div className={GRID}>
          {artists.map((a) => (
            <button
              key={a.name}
              onClick={() => actions.openArtist(a.name)}
              className="group text-center"
            >
              <div className="flex aspect-square w-full items-center justify-center">
                <div className="grid size-[80%] place-items-center rounded-full bg-muted transition-colors group-hover:bg-accent/60">
                  <UserRound className="size-1/3 text-muted-foreground" />
                </div>
              </div>
              <div className="mt-1 truncate text-xs font-medium">{a.name}</div>
              <div className="truncate text-[11px] text-muted-foreground">
                {a.albumCount} 专辑 · {a.tracks.length} 首
              </div>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

export function ArtistDetailView({
  artist,
  albums,
  filter,
  currentId,
  playing,
  actions,
}: ListProps & { artist: ArtistGroup; albums: AlbumGroup[]; filter?: string }) {
  const ownAlbums = artistAlbums(albums, artist.name);
  const q = filter?.trim() ?? "";
  const visible = q ? filterTracks(artist.tracks, q) : artist.tracks;
  return (
    <div className="space-y-4 pb-3">
      <div className="pt-1">
        <BackButton actions={actions} />
      </div>
      <div className="flex items-end justify-between">
        <div className="flex items-center gap-3">
          <div className="grid size-14 place-items-center rounded-full bg-muted shadow-md">
            <UserRound className="size-6 text-muted-foreground" />
          </div>
          <div>
            <div className="text-[11px] tracking-wider text-muted-foreground">艺术家</div>
            <h1 className="text-2xl font-bold tracking-tight">{artist.name}</h1>
            <div className="text-[11px] text-muted-foreground">
              {ownAlbums.length} 张专辑 ·{" "}
              {q ? `${visible.length} / ${artist.tracks.length} 首` : `${artist.tracks.length} 首`}
            </div>
          </div>
        </div>
        <PlayButtons tracks={visible} actions={actions} />
      </div>
      {!q && ownAlbums.length > 0 && (
        <div className={GRID}>
          {ownAlbums.map((a) => (
            <AlbumCard key={a.key} album={a} actions={actions} />
          ))}
        </div>
      )}
      <TrackList
        key={artist.name}
        tracks={visible}
        currentId={currentId}
        playing={playing}
        onPlay={actions.play}
        onEnqueue={actions.enqueue}
        playlists={actions.playlists}
        onAddToPlaylist={actions.addToPlaylist}
        onEditTags={actions.editTags}
        sortable
        emptyText={q ? "没有匹配的曲目" : "没有曲目"}
      />
    </div>
  );
}

export function GenresView({
  genres,
  actions,
}: {
  genres: GenreGroup[];
  actions: ViewActions;
}) {
  return (
    <div className="pt-2">
      {genres.length === 0 ? (
        <div className="py-12 text-center text-xs text-muted-foreground">没有流派</div>
      ) : (
        <div className="grid grid-cols-2 gap-2 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-5 2xl:grid-cols-6">
          {genres.map((g) => (
            <button
              key={g.name}
              onClick={() => actions.openGenre(g.name)}
              className="group flex items-center gap-2 rounded-lg border bg-card/40 p-2 text-left transition-colors hover:bg-accent/50"
            >
              <div className="grid size-8 shrink-0 place-items-center rounded-md bg-muted">
                <Tag className="size-3.5 text-muted-foreground" />
              </div>
              <div className="min-w-0">
                <div className="truncate text-xs font-medium">{g.name}</div>
                <div className="text-[11px] text-muted-foreground">{g.tracks.length} 首</div>
              </div>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

export function GenreDetailView({
  genre,
  filter,
  currentId,
  playing,
  actions,
}: ListProps & { genre: GenreGroup; filter?: string }) {
  const q = filter?.trim() ?? "";
  const visible = q ? filterTracks(genre.tracks, q) : genre.tracks;
  return (
    <div className="space-y-3 pb-3">
      <div className="pt-1">
        <BackButton actions={actions} />
      </div>
      <div className="flex items-end justify-between">
        <div>
          <div className="text-[11px] tracking-wider text-muted-foreground">流派</div>
          <h1 className="text-2xl font-bold tracking-tight">{genre.name}</h1>
          <p className="text-[11px] text-muted-foreground">
            {q ? `${visible.length} / ${genre.tracks.length} 首曲目` : `${genre.tracks.length} 首曲目`}
          </p>
        </div>
        <PlayButtons tracks={visible} actions={actions} />
      </div>
      <TrackList
        key={genre.name}
        tracks={visible}
        currentId={currentId}
        playing={playing}
        onPlay={actions.play}
        onEnqueue={actions.enqueue}
        playlists={actions.playlists}
        onAddToPlaylist={actions.addToPlaylist}
        onEditTags={actions.editTags}
        showAlbum
        sortable
        emptyText={q ? "没有匹配的曲目" : "没有曲目"}
      />
    </div>
  );
}

export function SearchView({
  tracks,
  query,
  currentId,
  playing,
  actions,
}: ListProps & {
  tracks: Track[];
  query: string;
}) {
  const result = searchAll(tracks, query);
  return (
    <div className="space-y-6 pt-2 pb-3">
      {result.tracks.length + result.albums.length + result.artists.length === 0 && (
        <div className="py-12 text-center text-xs text-muted-foreground">没有匹配的结果</div>
      )}
      {result.artists.length > 0 && (
        <section className="space-y-1.5">
          <h2 className="text-[11px] font-semibold text-muted-foreground">艺术家</h2>
          <div className="flex flex-wrap gap-1.5">
            {result.artists.map((a) => (
              <Button
                key={a.name}
                variant="secondary"
                size="xs"
                onClick={() => actions.openArtist(a.name)}
              >
                <UserRound /> {a.name}
              </Button>
            ))}
          </div>
        </section>
      )}
      {result.albums.length > 0 && (
        <section className="space-y-2">
          <h2 className="text-[11px] font-semibold text-muted-foreground">专辑</h2>
          <div className={GRID}>
            {result.albums.map((a) => (
              <AlbumCard key={a.key} album={a} actions={actions} />
            ))}
          </div>
        </section>
      )}
      {result.tracks.length > 0 && (
        <section className="space-y-1.5">
          <h2 className="text-[11px] font-semibold text-muted-foreground">曲目</h2>
          <TrackList
            tracks={result.tracks}
            currentId={currentId}
            playing={playing}
            onPlay={actions.play}
            onEnqueue={actions.enqueue}
            playlists={actions.playlists}
            onAddToPlaylist={actions.addToPlaylist}
            onEditTags={actions.editTags}
            showGenre
            sortable
          />
        </section>
      )}
    </div>
  );
}

export function PlaylistsView({ actions }: { actions: ViewActions }) {
  const { playlists, refreshPlaylists } = actions;
  const [creating, setCreating] = useState(false);
  const [name, setName] = useState("");
  const [editing, setEditing] = useState<number | null>(null);
  const [editName, setEditName] = useState("");
  const [deleting, setDeleting] = useState<PlaylistSummary | null>(null);
  const cancelRef = useRef(false);

  const commitCreate = () => {
    const n = name.trim();
    setCreating(false);
    setName("");
    if (!n) return;
    api
      .createPlaylist(n, [])
      .then(refreshPlaylists)
      .catch((e) => toast.error(`新建失败：${e}`));
  };

  const commitRename = (p: PlaylistSummary) => {
    const n = editName.trim();
    setEditing(null);
    if (!n || n === p.name) return;
    api
      .renamePlaylist(p.id, n)
      .then(refreshPlaylists)
      .catch((e) => toast.error(`重命名失败：${e}`));
  };

  const confirmDelete = () => {
    const p = deleting;
    if (!p) return;
    setDeleting(null);
    api
      .deletePlaylist(p.id)
      .then((snapshot) => {
        refreshPlaylists();
        const token = {};
        lastDeleteToken = token;
        // 连续删除时让旧的「撤销」入口消失，避免点了没反应
        if (lastDeleteToastId !== undefined) toast.dismiss(lastDeleteToastId);
        lastDeleteToastId = toast.success(`已删除「${snapshot.name}」`, {
          action: {
            label: "撤销",
            onClick: () => {
              if (lastDeleteToken !== token) return;
              lastDeleteToken = null;
              lastDeleteToastId = undefined;
              api
                .restorePlaylist(snapshot.name, snapshot.paths)
                .then(() => {
                  refreshPlaylists();
                  toast.success(`已恢复「${snapshot.name}」`);
                })
                .catch((e) => toast.error(`恢复失败：${e}`));
            },
          },
        });
      })
      .catch((e) => toast.error(`删除失败：${e}`));
  };

  return (
    <div className="space-y-2 pt-1">
      <div className="flex items-center justify-between">
        <div className="text-[11px] text-muted-foreground">
          {playlists.length > 0 ? `${playlists.length} 个播放列表` : ""}
        </div>
        <Button
          size="xs"
          variant="secondary"
          onClick={() => {
            setCreating(true);
            setName("");
          }}
        >
          <Plus /> 新建播放列表
        </Button>
      </div>

      {creating && (
        <div className="px-2">
          <Input
            autoFocus
            value={name}
            placeholder="播放列表名称，回车创建"
            className="h-8 text-xs"
            onChange={(e) => setName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") e.currentTarget.blur();
              if (e.key === "Escape") {
                cancelRef.current = true;
                e.currentTarget.blur();
              }
            }}
            onBlur={() => {
              if (cancelRef.current) {
                cancelRef.current = false;
                setCreating(false);
                setName("");
              } else {
                commitCreate();
              }
            }}
          />
        </div>
      )}

      {playlists.length === 0 && !creating ? (
        <div className="py-12 text-center text-xs text-muted-foreground">
          还没有播放列表，点右上角「新建播放列表」创建一个
        </div>
      ) : (
        <div className="space-y-0.5">
          {playlists.map((p) => (
            <ContextMenu key={p.id}>
              <ContextMenuTrigger asChild>
                <div
                  className="flex cursor-default items-center gap-2.5 rounded-md px-2 py-1.5 transition-colors hover:bg-accent/35"
                  onDoubleClick={() => actions.openPlaylist(p.id)}
                >
                  <Cover cover={p.cover} name={p.name} className="size-10 shrink-0 rounded" />
                  <div className="min-w-0 flex-1">
                    {editing === p.id ? (
                      <Input
                        autoFocus
                        value={editName}
                        className="h-7 text-xs"
                        onChange={(e) => setEditName(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") e.currentTarget.blur();
                          if (e.key === "Escape") {
                            cancelRef.current = true;
                            e.currentTarget.blur();
                          }
                        }}
                        onBlur={() => {
                          if (cancelRef.current) {
                            cancelRef.current = false;
                            setEditing(null);
                          } else {
                            commitRename(p);
                          }
                        }}
                      />
                    ) : (
                      <div
                        className="truncate text-xs font-medium"
                        onDoubleClick={(e) => {
                          e.stopPropagation();
                          setEditing(p.id);
                          setEditName(p.name);
                        }}
                      >
                        {p.name}
                      </div>
                    )}
                    <div className="text-[11px] text-muted-foreground">{p.count} 首</div>
                  </div>
                </div>
              </ContextMenuTrigger>
              <ContextMenuContent className="w-40">
                <ContextMenuItem
                  onClick={() => {
                    setEditing(p.id);
                    setEditName(p.name);
                  }}
                >
                  重命名
                </ContextMenuItem>
                <ContextMenuItem onClick={() => setDeleting(p)}>删除</ContextMenuItem>
              </ContextMenuContent>
            </ContextMenu>
          ))}
        </div>
      )}
      <DeletePlaylistDialog
        open={deleting !== null}
        onOpenChange={(open) => {
          if (!open) setDeleting(null);
        }}
        playlist={deleting}
        onConfirm={confirmDelete}
      />
    </div>
  );
}

export function PlaylistDetailView({
  playlist,
  libraryTracks,
  filter,
  currentId,
  playing,
  actions,
}: ListProps & { playlist: PlaylistSummary; libraryTracks: Track[]; filter: string }) {
  const [entries, setEntries] = useState<PlaylistEntry[] | null>(null);
  const [addOpen, setAddOpen] = useState(false);
  const [selectedIds, setSelectedIds] = useState<ReadonlySet<number>>(new Set());
  const [selectionVersion, setSelectionVersion] = useState(0);
  const [copyMove, setCopyMove] = useState<"copy" | "move" | null>(null);

  const load = useCallback(() => {
    api
      .playlistTracks(playlist.id)
      .then(setEntries)
      .catch((e) => toast.error(`读取播放列表失败：${e}`));
  }, [playlist.id]);

  useEffect(() => {
    load();
  }, [load, libraryTracks]);
  const list = entries ?? [];
  const cover = list[0]?.cover ?? playlist.cover;

  const q = filter.trim();
  const visible = filterTracks(list, filter);
  const selected = visible.filter((e) => selectedIds.has(e.id));
  const totalMs = (tracks: Track[]) => tracks.reduce((sum, t) => sum + t.duration_ms, 0);
  const otherPlaylists = actions.playlists.filter((p) => p.id !== playlist.id);

  const removeTracks = (tracks: Track[]) => {
    const ids = new Set(tracks.map((t) => t.id));
    const entryIds = list.filter((e) => ids.has(e.id)).map((e) => e.entry_id);
    if (!entryIds.length) return;
    api
      .playlistRemove(playlist.id, entryIds)
      .then(() => {
        toast.success(`已移除 ${entryIds.length} 首`);
        setSelectedIds(new Set());
        setSelectionVersion((v) => v + 1);
        load();
        actions.refreshPlaylists();
      })
      .catch((e) => toast.error(`移除失败：${e}`));
  };

  const reorder = (from: number, to: number) => {
    const next = [...list];
    const [moved] = next.splice(from, 1);
    if (!moved) return;
    next.splice(to, 0, moved);
    setEntries(next);
    api.playlistReorder(playlist.id, next.map((e) => e.entry_id)).catch((e) => {
      toast.error(`排序失败：${e}`);
      load();
    });
  };

  return (
    <div className="space-y-4 pb-3">
      <div className="pt-1">
        <BackButton actions={actions} />
      </div>
      <div className="flex items-end gap-4">
        <Cover
          cover={cover}
          name={playlist.name}
          className="size-36 shrink-0 rounded-lg shadow-lg"
        />
        <div className="min-w-0">
          <div className="text-[11px] tracking-wider text-muted-foreground">播放列表</div>
          <h1 className="truncate text-2xl font-bold tracking-tight">{playlist.name}</h1>
          <div className="mt-0.5 text-xs text-muted-foreground">
            {selected.length > 0
              ? `已选 ${selected.length} 首 · ${formatDuration(totalMs(selected))}`
              : q
                ? `${visible.length} / ${list.length} 首 · ${formatDuration(totalMs(visible))}`
                : `${list.length} 首 · ${formatDuration(totalMs(list))}`}
          </div>
          <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
            <PlayButtons tracks={visible} actions={actions} />
            <Button
              size="xs"
              variant="secondary"
              disabled={!visible.length}
              onClick={() => actions.enqueue(visible)}
            >
              <ListPlus /> 加入队列
            </Button>
            <Button size="xs" variant="secondary" onClick={() => setAddOpen(true)}>
              <Plus /> 添加曲目
            </Button>
            <Button
              size="xs"
              variant="secondary"
              disabled={!selected.length}
              onClick={() => removeTracks(selected)}
            >
              <Trash2 /> 移除
            </Button>
            <span title={otherPlaylists.length ? undefined : "没有其他播放列表"}>
              <Button
                size="xs"
                variant="secondary"
                disabled={!selected.length || !otherPlaylists.length}
                onClick={() => setCopyMove("copy")}
              >
                <Copy /> 复制到…
              </Button>
            </span>
            <span title={otherPlaylists.length ? undefined : "没有其他播放列表"}>
              <Button
                size="xs"
                variant="secondary"
                disabled={!selected.length || !otherPlaylists.length}
                onClick={() => setCopyMove("move")}
              >
                <FolderInput /> 移动到…
              </Button>
            </span>
            {q && (
              <span className="text-[11px] text-muted-foreground">过滤中，拖拽排序已暂停</span>
            )}
          </div>
        </div>
      </div>
      <TrackList
        tracks={visible}
        currentId={currentId}
        playing={playing}
        onPlay={actions.play}
        onEnqueue={actions.enqueue}
        playlists={actions.playlists}
        onAddToPlaylist={actions.addToPlaylist}
        onEditTags={actions.editTags}
        onRemoveFromPlaylist={removeTracks}
        onReorder={q ? undefined : reorder}
        onSelectionChange={setSelectedIds}
        selectionVersion={selectionVersion}
        emptyText={q ? "没有匹配的曲目" : "播放列表是空的，点「添加曲目」加入曲目"}
      />
      <AddTracksDialog
        open={addOpen}
        onOpenChange={setAddOpen}
        playlistId={playlist.id}
        tracks={libraryTracks}
        existingPaths={new Set(list.map((e) => e.path))}
        onAdded={() => {
          load();
          actions.refreshPlaylists();
        }}
      />
      <CopyMoveDialog
        open={copyMove !== null}
        onOpenChange={(open) => {
          if (!open) setCopyMove(null);
        }}
        mode={copyMove ?? "copy"}
        sourceId={playlist.id}
        trackIds={selected.map((e) => e.id)}
        entryIds={selected.map((e) => e.entry_id)}
        playlists={actions.playlists}
        onDone={() => {
          if (copyMove === "move") {
            setSelectedIds(new Set());
            setSelectionVersion((v) => v + 1);
            load();
          }
          actions.refreshPlaylists();
        }}
      />
    </div>
  );
}

export function PlaylistDropOverlay({
  playlists,
  onAdd,
}: {
  playlists: PlaylistSummary[];
  onAdd: (playlistId: number, ids: number[]) => void;
}) {
  const [over, setOver] = useState<number | null>(null);
  const { reduced } = useMotionPreference();

  const drop = (e: React.DragEvent, playlistId: number) => {
    e.preventDefault();
    setOver(null);
    try {
      const ids = JSON.parse(e.dataTransfer.getData(TRACK_DRAG_MIME));
      if (Array.isArray(ids) && ids.length) onAdd(playlistId, ids.map(Number));
    } catch {
      // 非曲目拖拽，忽略
    }
  };

  return (
    <motion.div
      initial={reduced ? false : { opacity: 0, x: -8 }}
      animate={{ opacity: 1, x: 0 }}
      exit={
        reduced
          ? { opacity: 1, x: 0, pointerEvents: "none" }
          : { opacity: 0, x: -8, pointerEvents: "none" }
      }
      transition={reduced ? { duration: 0 } : { duration: 0.18, ease: "easeOut" }}
      className="fixed top-14 left-3 z-50 w-56 rounded-lg border bg-card/95 p-1.5 shadow-xl backdrop-blur"
    >
      <div className="px-1.5 pb-1 text-[11px] text-muted-foreground">拖到播放列表</div>
      <div className="max-h-64 space-y-0.5 overflow-y-auto">
        {playlists.map((p) => (
          <div
            key={p.id}
            onDragOver={(e) => {
              e.preventDefault();
              e.dataTransfer.dropEffect = "copy";
              setOver(p.id);
            }}
            onDragLeave={(e) => {
              if (e.currentTarget.contains(e.relatedTarget as Node)) return;
              setOver((v) => (v === p.id ? null : v));
            }}
            onDrop={(e) => drop(e, p.id)}
            className={cn(
              "flex items-center justify-between rounded px-2 py-1.5 text-xs transition-[background-color,color,box-shadow] duration-150 ease-out",
              over === p.id
                ? "bg-accent text-foreground ring-1 ring-brand/50"
                : "hover:bg-accent/40",
            )}
          >
            <span className="min-w-0 truncate">{p.name}</span>
            <span className="ml-2 shrink-0 text-[11px] text-muted-foreground">{p.count} 首</span>
          </div>
        ))}
      </div>
    </motion.div>
  );
}

export function LibraryEmpty({
  hasFolders,
  scanning,
  onPickFolder,
}: {
  hasFolders: boolean;
  scanning: boolean;
  onPickFolder: () => void;
}) {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-3 py-20 text-center">
      {scanning ? (
        <>
          <Loader2 className="size-6 animate-spin text-muted-foreground" />
          <p className="text-xs text-muted-foreground">正在扫描音乐文件夹…</p>
        </>
      ) : (
        <>
          <div className="grid size-12 place-items-center rounded-xl bg-muted">
            <Disc3 className="size-6 text-muted-foreground" />
          </div>
          <div>
            <h1 className="text-sm font-semibold">
              {hasFolders ? "没有找到音频文件" : "还没有音乐"}
            </h1>
            <p className="mt-1 text-xs text-muted-foreground">
              {hasFolders
                ? "当前文件夹中没有可播放的音频，或它们在扫描时被跳过了。"
                : "选择一个音乐文件夹，Localplayer 会扫描其中的曲目并建立曲库。"}
            </p>
          </div>
          <Button size="sm" onClick={onPickFolder}>
            <FolderPlus /> {hasFolders ? "添加其他文件夹" : "选择音乐文件夹"}
          </Button>
        </>
      )}
    </div>
  );
}
