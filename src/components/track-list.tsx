import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuSub,
  ContextMenuSubContent,
  ContextMenuSubTrigger,
  ContextMenuTrigger,
} from "@/components/ui/context-menu";
import { api, type PlaylistSummary, type Track } from "@/lib/api";
import { formatTime } from "@/lib/format";
import { cn } from "@/lib/utils";
import { Play, ChevronDown, ChevronUp } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";

/** 跨列表拖拽的曲目 id 载荷（JSON 数组） */
export const TRACK_DRAG_MIME = "application/x-localplayer-tracks";

type SortKey = "title" | "artist" | "album" | "genre";

interface TrackListProps {
  tracks: Track[];
  currentId?: number | null;
  playing?: boolean;
  onPlay: (tracks: Track[], start: number) => void;
  onEnqueue: (tracks: Track[]) => void;
  playlists?: PlaylistSummary[];
  onAddToPlaylist?: (playlistId: number | null, tracks: Track[]) => void;
  onRemoveFromPlaylist?: (tracks: Track[]) => void;
  onEditTags?: (tracks: Track[]) => void;
  onReorder?: (from: number, to: number) => void;
  onSelectionChange?: (ids: ReadonlySet<number>) => void;
  /** 变化时清空选中（批量移除/移动后由父组件递增） */
  selectionVersion?: number;
  showArtist?: boolean;
  showAlbum?: boolean;
  showGenre?: boolean;
  /** 显示可排序表头（仅视图级排序，不持久化） */
  sortable?: boolean;
  emptyText?: string;
}

export function TrackList({
  tracks,
  currentId,
  playing,
  onPlay,
  onEnqueue,
  playlists,
  onAddToPlaylist,
  onRemoveFromPlaylist,
  onEditTags,
  onReorder,
  onSelectionChange,
  selectionVersion,
  showArtist = true,
  showAlbum = true,
  showGenre = false,
  sortable = false,
  emptyText = "没有曲目",
}: TrackListProps) {
  const [selected, setSelected] = useState<ReadonlySet<number>>(new Set());
  const [sort, setSort] = useState<{ key: SortKey; dir: 1 | -1 } | null>(null);
  const selectedRef = useRef(selected);
  selectedRef.current = selected;
  const anchorIdRef = useRef<number | null>(null);
  const menuIndexRef = useRef(-1);
  const dragFromRef = useRef(-1);
  const currentRowRef = useRef<HTMLDivElement | null>(null);
  const lastCurrentRef = useRef<number | null | undefined>(undefined);

  useEffect(() => {
    onSelectionChange?.(selected);
  }, [selected, onSelectionChange]);

  useEffect(() => {
    setSelected(new Set());
    anchorIdRef.current = null;
  }, [selectionVersion]);

  // 自动切歌时把当前播放行滚入可视区（手动浏览不打断）
  useEffect(() => {
    if (currentId == null) {
      lastCurrentRef.current = currentId;
      return;
    }
    const changed = lastCurrentRef.current !== undefined && lastCurrentRef.current !== currentId;
    lastCurrentRef.current = currentId;
    if (!changed) return;
    const raf = requestAnimationFrame(() => {
      currentRowRef.current?.scrollIntoView({ block: "center" });
    });
    return () => cancelAnimationFrame(raf);
  }, [currentId]);

  // 视图级排序：同值按原索引稳定兜底；切换视图即重置（组件随之卸载）
  const rows = useMemo(() => {
    if (!sort) return tracks;
    return tracks
      .map((track, index) => ({ track, index }))
      .sort((a, b) => {
        const diff =
          a.track[sort.key].localeCompare(b.track[sort.key], "zh-CN", {
            numeric: true,
            sensitivity: "base",
          }) * sort.dir;
        return diff || a.index - b.index;
      })
      .map(({ track }) => track);
  }, [tracks, sort]);

  const toggleSort = (key: SortKey) =>
    setSort((s) =>
      s?.key === key ? (s.dir === 1 ? { key, dir: -1 } : null) : { key, dir: 1 },
    );

  if (tracks.length === 0) {
    return <div className="py-12 text-center text-xs text-muted-foreground">{emptyText}</div>;
  }

  const cols = cn(
    "grid items-center gap-2 px-2 h-7 rounded text-xs",
    showAlbum && showGenre
      ? "grid-cols-[28px_minmax(0,2.2fr)_minmax(0,1.2fr)_minmax(0,1.2fr)_minmax(0,0.9fr)_44px]"
      : showAlbum
        ? "grid-cols-[28px_minmax(0,2.2fr)_minmax(0,1.2fr)_minmax(0,1.2fr)_44px]"
        : showArtist
          ? "grid-cols-[28px_minmax(0,1fr)_minmax(0,1.5fr)_44px]"
          : "grid-cols-[28px_minmax(0,1fr)_44px]",
  );

  const sortColumns: Array<{ key: SortKey; label: string; show: boolean }> = [
    { key: "title", label: "标题", show: true },
    { key: "artist", label: "艺术家", show: showArtist },
    { key: "album", label: "专辑", show: showAlbum },
    { key: "genre", label: "流派", show: showGenre },
  ];

  const rowClick = (e: React.MouseEvent, index: number) => {
    const id = rows[index].id;
    const anchorIndex =
      anchorIdRef.current == null
        ? -1
        : rows.findIndex((t) => t.id === anchorIdRef.current);
    if (e.shiftKey && anchorIndex >= 0) {
      const [a, b] = [anchorIndex, index].sort((x, y) => x - y);
      setSelected(new Set(rows.slice(a, b + 1).map((t) => t.id)));
    } else if (e.ctrlKey || e.metaKey) {
      const next = new Set(selectedRef.current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      setSelected(next);
      anchorIdRef.current = id;
    } else {
      setSelected(new Set([id]));
      anchorIdRef.current = id;
    }
  };

  const rowContextMenu = (e: React.MouseEvent) => {
    const el = (e.target as HTMLElement).closest<HTMLElement>("[data-row-index]");
    if (!el) {
      menuIndexRef.current = -1;
      return;
    }
    const index = Number(el.dataset.rowIndex);
    menuIndexRef.current = index;
    const id = rows[index].id;
    if (!selectedRef.current.has(id)) {
      const next = new Set([id]);
      selectedRef.current = next;
      setSelected(next);
      anchorIdRef.current = id;
    }
  };

  const pickSelected = () => rows.filter((t) => selectedRef.current.has(t.id));
  const menuTarget = menuIndexRef.current >= 0 ? rows[menuIndexRef.current] : null;

  return (
    <ContextMenu>
      <ContextMenuTrigger asChild>
        <div className="min-w-0" onContextMenu={rowContextMenu}>
          {sortable && (
            <div className={cn(cols, "text-[11px] text-muted-foreground")}>
              <span />
              {sortColumns
                .filter((c) => c.show)
                .map((c) => (
                  <button
                    key={c.key}
                    type="button"
                    onClick={() => toggleSort(c.key)}
                    className="flex min-w-0 cursor-pointer items-center gap-0.5 text-left select-none hover:text-foreground"
                  >
                    <span className="truncate">{c.label}</span>
                    {sort?.key === c.key &&
                      (sort.dir === 1 ? (
                        <ChevronUp className="size-3 shrink-0" />
                      ) : (
                        <ChevronDown className="size-3 shrink-0" />
                      ))}
                  </button>
                ))}
              <span />
            </div>
          )}
          {/* shortcut: 未虚拟化，上万首时首次渲染会偏慢，量级再大时引入虚拟滚动 */}
          <div>
            {rows.map((t, i) => {
              const isCurrent = currentId != null && t.id === currentId;
              return (
                <div
                  key={t.id}
                  data-row-index={i}
                  ref={isCurrent ? currentRowRef : undefined}
                  draggable
                  onDragStart={(e) => {
                    if (onReorder) dragFromRef.current = i;
                    // 选中多行时整组拖拽，未选中的行只带自己
                    const ids = selectedRef.current.has(t.id)
                      ? rows.filter((x) => selectedRef.current.has(x.id)).map((x) => x.id)
                      : [t.id];
                    e.dataTransfer.effectAllowed = "copyMove";
                    e.dataTransfer.setData(TRACK_DRAG_MIME, JSON.stringify(ids));
                    if (onReorder) e.dataTransfer.setData("text/plain", String(i));
                  }}
                  onDragOver={onReorder ? (e) => e.preventDefault() : undefined}
                  onDrop={
                    onReorder
                      ? (e) => {
                          e.preventDefault();
                          const from = dragFromRef.current;
                          dragFromRef.current = -1;
                          if (from >= 0 && from !== i) onReorder(from, i);
                        }
                      : undefined
                  }
                  onDragEnd={() => {
                    dragFromRef.current = -1;
                  }}
                  className={cn(
                    cols,
                    onReorder ? "cursor-grab active:cursor-grabbing" : "cursor-default",
                    "select-none transition-colors duration-150 ease-out",
                    selected.has(t.id) && "bg-accent/70",
                    !selected.has(t.id) && "hover:bg-accent/35",
                  )}
                  onClick={(e) => rowClick(e, i)}
                  onDoubleClick={() => onPlay(rows, i)}
                >
                  <div className="flex items-center justify-end">
                    {isCurrent ? (
                      playing ? (
                        <span className="flex items-end gap-[2px] pr-0.5" aria-label="正在播放">
                          <i className="h-1.5 w-[2.5px] animate-pulse rounded-full bg-brand" />
                          <i className="h-2.5 w-[2.5px] animate-pulse rounded-full bg-brand [animation-delay:150ms]" />
                          <i className="h-2 w-[2.5px] animate-pulse rounded-full bg-brand [animation-delay:300ms]" />
                        </span>
                      ) : (
                        <Play className="size-2.5 fill-current text-brand" />
                      )
                    ) : (
                      <span className="text-[11px] tabular-nums text-muted-foreground">{i + 1}</span>
                    )}
                  </div>
                  <div
                    className={cn(
                      "truncate transition-colors duration-150 ease-out",
                      isCurrent && "font-medium text-brand/90",
                    )}
                  >
                    {t.title}
                  </div>
                  {showArtist && (
                    <div className="truncate text-muted-foreground">{t.artist}</div>
                  )}
                  {showAlbum && <div className="truncate text-muted-foreground">{t.album}</div>}
                  {showGenre && <div className="truncate text-muted-foreground">{t.genre}</div>}
                  <div className="text-right text-[11px] tabular-nums text-muted-foreground">
                    {formatTime(t.duration_ms)}
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      </ContextMenuTrigger>
      <ContextMenuContent className="w-44">
        <ContextMenuItem
          disabled={!menuTarget}
          onClick={() => {
            const sel = pickSelected();
            if (sel.length) onPlay(sel, 0);
          }}
        >
          播放
        </ContextMenuItem>
        <ContextMenuItem
          disabled={!menuTarget}
          onClick={() => {
            const sel = pickSelected();
            if (sel.length) onEnqueue(sel);
          }}
        >
          加入播放队列
        </ContextMenuItem>
        {onAddToPlaylist && (
          <ContextMenuSub>
            <ContextMenuSubTrigger disabled={!menuTarget}>加入播放列表</ContextMenuSubTrigger>
            <ContextMenuSubContent className="w-48">
              <ContextMenuItem
                onClick={() => {
                  const sel = pickSelected();
                  if (sel.length) onAddToPlaylist(null, sel);
                }}
              >
                新建播放列表…
              </ContextMenuItem>
              {playlists && playlists.length > 0 && <ContextMenuSeparator />}
              {playlists?.map((p) => (
                <ContextMenuItem
                  key={p.id}
                  onClick={() => {
                    const sel = pickSelected();
                    if (sel.length) onAddToPlaylist(p.id, sel);
                  }}
                >
                  {p.name}
                </ContextMenuItem>
              ))}
            </ContextMenuSubContent>
          </ContextMenuSub>
        )}
        {onEditTags && (
          <ContextMenuItem
            disabled={!menuTarget}
            onClick={() => {
              const sel = pickSelected();
              if (sel.length) onEditTags(sel);
            }}
          >
            编辑标签…
          </ContextMenuItem>
        )}
        {onRemoveFromPlaylist && (
          <ContextMenuItem
            disabled={!menuTarget}
            onClick={() => {
              const sel = pickSelected();
              if (sel.length) onRemoveFromPlaylist(sel);
            }}
          >
            从播放列表移除
          </ContextMenuItem>
        )}
        <ContextMenuSeparator />
        <ContextMenuItem
          disabled={!menuTarget}
          onClick={() => {
            if (menuTarget) api.reveal(menuTarget.path).catch(() => {});
          }}
        >
          在资源管理器中显示
        </ContextMenuItem>
      </ContextMenuContent>
    </ContextMenu>
  );
}
