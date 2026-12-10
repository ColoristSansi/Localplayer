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
import { Play } from "lucide-react";
import { useEffect, useRef, useState } from "react";

interface TrackListProps {
  tracks: Track[];
  currentId?: number | null;
  playing?: boolean;
  onPlay: (tracks: Track[], start: number) => void;
  onEnqueue: (tracks: Track[]) => void;
  playlists?: PlaylistSummary[];
  onAddToPlaylist?: (playlistId: number | null, tracks: Track[]) => void;
  onRemoveFromPlaylist?: (tracks: Track[]) => void;
  onReorder?: (from: number, to: number) => void;
  showArtist?: boolean;
  showAlbum?: boolean;
  showGenre?: boolean;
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
  onReorder,
  showArtist = true,
  showAlbum = true,
  showGenre = false,
  emptyText = "没有曲目",
}: TrackListProps) {
  const [selected, setSelected] = useState<ReadonlySet<number>>(new Set());
  const selectedRef = useRef(selected);
  selectedRef.current = selected;
  const anchorRef = useRef(-1);
  const menuIndexRef = useRef(-1);
  const dragFromRef = useRef(-1);
  const currentRowRef = useRef<HTMLDivElement | null>(null);
  const lastCurrentRef = useRef<number | null | undefined>(undefined);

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

  const rowClick = (e: React.MouseEvent, index: number) => {
    const id = tracks[index].id;
    if (e.shiftKey && anchorRef.current >= 0) {
      const [a, b] = [anchorRef.current, index].sort((x, y) => x - y);
      setSelected(new Set(tracks.slice(a, b + 1).map((t) => t.id)));
    } else if (e.ctrlKey || e.metaKey) {
      const next = new Set(selectedRef.current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      setSelected(next);
      anchorRef.current = index;
    } else {
      setSelected(new Set([id]));
      anchorRef.current = index;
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
    const id = tracks[index].id;
    if (!selectedRef.current.has(id)) {
      const next = new Set([id]);
      selectedRef.current = next;
      setSelected(next);
      anchorRef.current = index;
    }
  };

  const pickSelected = () => tracks.filter((t) => selectedRef.current.has(t.id));
  const menuTarget = menuIndexRef.current >= 0 ? tracks[menuIndexRef.current] : null;

  return (
    <ContextMenu>
      <ContextMenuTrigger asChild>
        <div className="min-w-0" onContextMenu={rowContextMenu}>
          {/* shortcut: 未虚拟化，上万首时首次渲染会偏慢，量级再大时引入虚拟滚动 */}
          <div>
            {tracks.map((t, i) => {
              const isCurrent = currentId != null && t.id === currentId;
              return (
                <div
                  key={t.id}
                  data-row-index={i}
                  ref={isCurrent ? currentRowRef : undefined}
                  draggable={!!onReorder}
                  onDragStart={
                    onReorder
                      ? (e) => {
                          dragFromRef.current = i;
                          e.dataTransfer.effectAllowed = "move";
                          e.dataTransfer.setData("text/plain", String(i));
                        }
                      : undefined
                  }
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
                    "select-none transition-colors",
                    selected.has(t.id) && "bg-accent/70",
                    !selected.has(t.id) && "hover:bg-accent/35",
                  )}
                  onClick={(e) => rowClick(e, i)}
                  onDoubleClick={() => onPlay(tracks, i)}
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
                  <div className={cn("truncate", isCurrent && "font-medium text-brand/90")}>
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
