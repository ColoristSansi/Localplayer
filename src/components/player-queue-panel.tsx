import { BrandCover } from "@/components/brand-cover";
import { Cover } from "@/components/cover";
import { LyricsEditorDialog, LyricsSearchDialog } from "@/components/lyrics-dialogs";
import { Button } from "@/components/ui/button";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Slider } from "@/components/ui/slider";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import type { Player } from "@/hooks/use-player";
import { api, coverSrc, type QueueTrack } from "@/lib/api";
import { formatTime } from "@/lib/format";
import { activeLineIndex, lyricMetadata, parseLyrics } from "@/lib/lyrics";
import { cn } from "@/lib/utils";
import {
  IconPause,
  IconPlay,
  IconRepeat,
  IconRepeat1,
  IconShuffle,
  IconSkipBack,
  IconSkipForward,
} from "@/components/transport-icons";
import { Download, Pencil, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";

const MIN_WIDTH = 260;
const MAX_WIDTH = 480;
const WIDTH_KEY = "localplayer.queueWidth";
const MIN_PCT = 0.3;
const MAX_PCT = 0.85;
const PCT_KEY = "localplayer.playerPct";

// 1px 轨道 + 3×12px 竖线播放头（仅播放控件使用）
const SLIM_SLIDER =
  "cursor-pointer [&_[data-slot=slider-track]]:h-px [&_[data-slot=slider-track]]:bg-foreground/15 [&_[data-slot=slider-range]]:bg-foreground/80 [&_[data-slot=slider-thumb]]:h-3 [&_[data-slot=slider-thumb]]:w-[3px] [&_[data-slot=slider-thumb]]:border-0 [&_[data-slot=slider-thumb]]:bg-foreground [&_[data-slot=slider-thumb]]:shadow-none";

function readWidth(): number {
  const v = Number(localStorage.getItem(WIDTH_KEY));
  return Number.isFinite(v) && v >= MIN_WIDTH && v <= MAX_WIDTH ? v : 320;
}

function readPct(): number {
  const v = Number(localStorage.getItem(PCT_KEY));
  return Number.isFinite(v) && v >= MIN_PCT && v <= MAX_PCT ? v : 0.5;
}

function BigCover({ track }: { track?: QueueTrack | null }) {
  const src = useMemo(() => coverSrc(track?.cover ?? null), [track?.cover]);
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [track?.cover]);

  if (src && !failed) {
    return (
      <div className="relative flex h-full w-full items-center justify-center">
        <img
          src={src}
          aria-hidden
          draggable={false}
          alt=""
          className="pointer-events-none absolute inset-0 m-auto max-h-full max-w-full scale-110 object-contain"
          style={{ opacity: "var(--glow-opacity, 0.22)", filter: "blur(42px) saturate(1.25)" }}
        />
        <img
          src={src}
          onError={() => setFailed(true)}
          draggable={false}
          alt=""
          className="relative max-h-full max-w-full rounded-lg object-contain shadow-lg"
        />
      </div>
    );
  }
  return <BrandCover name={track?.title ?? "Localplayer"} className="h-full w-full rounded-lg" />;
}

interface PlayerQueuePanelProps {
  player: Player;
}

function LyricsPanel({
  track,
  positionMs,
  playbackMs,
  onSeek,
}: {
  track: QueueTrack | null;
  positionMs: number;
  playbackMs: number;
  onSeek: (ms: number) => void;
}) {
  const trackId = track?.id ?? null;
  const [raw, setRaw] = useState<string | null>(null);
  const [reload, setReload] = useState(0);
  const [editor, setEditor] = useState<{
    track: QueueTrack;
    text: string | null;
    metadata: string[];
    notice?: string;
  } | null>(null);
  const [searching, setSearching] = useState<QueueTrack | null>(null);
  const activeRef = useRef<HTMLDivElement | null>(null);

  // 切歌或保存后重新读取歌词（只按曲目 id 取，路径由后端从曲库解析）
  useEffect(() => {
    let cancelled = false;
    setRaw(null);
    if (trackId == null) return;
    api
      .lyrics(trackId)
      .then((text) => {
        if (!cancelled) setRaw(text);
      })
      .catch(() => {
        if (!cancelled) setRaw(null);
      });
    return () => {
      cancelled = true;
    };
  }, [trackId, reload]);

  // 切歌时只关闭下载窗口；编辑窗口冻结在原曲目，避免草稿丢失或写错曲目
  useEffect(() => {
    setSearching(null);
  }, [trackId]);

  const lines = useMemo(() => (raw ? parseLyrics(raw) : []), [raw]);
  const active = useMemo(() => activeLineIndex(lines, positionMs), [lines, positionMs]);
  const timed = lines.length > 0 && lines[0].time >= 0;

  // 当前行随 300ms 播放快照居中；暂停时行不变，不会滚动
  useEffect(() => {
    if (active < 0) return;
    activeRef.current?.scrollIntoView({ block: "center", behavior: "smooth" });
  }, [active]);

  if (trackId == null || !track) {
    return (
      <div className="px-3 py-6 text-center text-[11px] text-muted-foreground">未在播放</div>
    );
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 items-center gap-1 px-2 pb-1">
        <Button
          size="xs"
          variant="ghost"
          className="h-6 px-2 text-[11px]"
          onClick={() =>
            setEditor({ track, text: raw, metadata: lyricMetadata(raw ?? "") })
          }
        >
          <Pencil /> 编辑
        </Button>
        <Button
          size="xs"
          variant="ghost"
          className="h-6 px-2 text-[11px]"
          onClick={() => setSearching(track)}
        >
          <Download /> 下载歌词
        </Button>
      </div>

      {lines.length === 0 ? (
        <div className="px-3 py-6 text-center text-[11px] leading-relaxed text-muted-foreground">
          未找到歌词：同目录 .lrc 或音频内嵌歌词。可「编辑」从空白/粘贴开始，或「下载歌词」。
        </div>
      ) : (
        <ScrollArea className="min-h-0 flex-1">
          <div className="space-y-1.5 px-4 py-3">
            {lines.map((line, i) => (
              <div
                key={`${line.time}-${i}`}
                ref={i === active ? activeRef : undefined}
                onClick={timed ? () => onSeek(line.time) : undefined}
                className={cn(
                  "text-center text-xs leading-relaxed transition-colors",
                  timed && "cursor-pointer hover:text-foreground",
                  i === active
                    ? "font-medium text-brand"
                    : timed
                      ? "text-muted-foreground"
                      : "text-foreground/80",
                )}
              >
                {line.text}
              </div>
            ))}
          </div>
        </ScrollArea>
      )}

      {editor && (
        <LyricsEditorDialog
          track={editor.track}
          playbackTrackId={trackId}
          initialText={editor.text}
          initialMetadata={editor.metadata}
          notice={editor.notice}
          positionMs={playbackMs}
          onClose={() => setEditor(null)}
          onSaved={() => setReload((n) => n + 1)}
        />
      )}
      {searching && (
        <LyricsSearchDialog
          track={searching}
          onClose={() => setSearching(null)}
          onPick={(text, source) => {
            setSearching(null);
            setEditor({
              track: searching,
              text,
              metadata: lyricMetadata(text),
              notice: `歌词来自${source}`,
            });
          }}
        />
      )}
    </div>
  );
}

export function PlayerQueuePanel({ player }: PlayerQueuePanelProps) {
  const snap = player.snap;
  const current = snap?.current ?? null;
  const queue = snap?.queue ?? [];
  const currentIndex = snap?.index ?? -1;
  const duration = current?.duration_ms ?? 0;
  const playing = snap?.playing ?? false;
  const repeat = snap?.repeat ?? "off";

  const asideRef = useRef<HTMLElement | null>(null);
  const [width, setWidth] = useState(readWidth);
  const widthRef = useRef(width);
  widthRef.current = width;

  const [pct, setPct] = useState(readPct);
  const pctRef = useRef(pct);
  pctRef.current = pct;

  const [seekPreview, setSeekPreview] = useState<number | null>(null);
  const [tab, setTab] = useState<"queue" | "lyrics">("queue");

  const position = seekPreview ?? snap?.position_ms ?? 0;
  const hasQueue = queue.length > 0;

  const currentItemRef = useRef<HTMLDivElement | null>(null);

  // 切歌时让当前曲目居中可见（头尾由滚动容器自然贴边）
  useEffect(() => {
    if (currentIndex < 0) return;
    const raf = requestAnimationFrame(() => {
      currentItemRef.current?.scrollIntoView({ block: "center" });
    });
    return () => cancelAnimationFrame(raf);
  }, [currentIndex, current?.id]);

  const startResizeWidth = (e: React.PointerEvent) => {
    e.preventDefault();
    const startX = e.clientX;
    const startW = widthRef.current;
    const move = (ev: PointerEvent) => {
      const w = Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, Math.round(startW + ev.clientX - startX)));
      setWidth(w);
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      localStorage.setItem(WIDTH_KEY, String(widthRef.current));
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };

  const startResizeHeight = (e: React.PointerEvent) => {
    e.preventDefault();
    const h = asideRef.current?.getBoundingClientRect().height || 800;
    const startY = e.clientY;
    const startPct = pctRef.current;
    const move = (ev: PointerEvent) => {
      const next = Math.min(MAX_PCT, Math.max(MIN_PCT, startPct + (ev.clientY - startY) / h));
      setPct(next);
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      localStorage.setItem(PCT_KEY, String(pctRef.current));
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };

  const playerSection = (
    <div style={{ height: `${pct * 100}%` }} className="flex min-h-0 shrink-0 flex-col p-3">
      <div className="flex min-h-0 flex-1 flex-col">
        <div className="flex min-h-0 flex-1 items-center justify-center">
          <BigCover track={current} />
        </div>
        <div className="mt-2 shrink-0 space-y-1.5">
          <div className="min-w-0 text-center">
            <div className={cn("truncate text-sm font-medium", playing && "shimmer")}>
              {current?.title ?? "未在播放"}
            </div>
            <div className="truncate text-[11px] text-muted-foreground">
              {current?.artist ?? "双击曲目开始播放"}
            </div>
          </div>
          <div className="flex items-center gap-2">
            <span className="shrink-0 text-[10px] tabular-nums text-muted-foreground">
              {formatTime(position)}
            </span>
            <Slider
              className={cn("flex-1", SLIM_SLIDER)}
              value={[Math.min(position, Math.max(duration, 1))]}
              max={Math.max(duration, 1)}
              disabled={!current}
              onValueChange={(v) => setSeekPreview(v[0])}
              onValueCommit={(v) => {
                setSeekPreview(null);
                player.seek(Math.round(v[0]));
              }}
              aria-label="播放进度"
            />
            <span className="shrink-0 text-[10px] tabular-nums text-muted-foreground">
              {formatTime(duration)}
            </span>
          </div>
          <div className="mx-auto flex w-full max-w-[200px] items-center justify-between">
            <Button
              variant="ghost"
              size="icon-xs"
              className={cn(snap?.shuffle && "text-brand")}
              onClick={() => player.setShuffle(!snap?.shuffle)}
              aria-label="随机播放"
            >
              <IconShuffle />
            </Button>
            <Button variant="ghost" size="icon-sm" onClick={player.prev} aria-label="上一首">
              <IconSkipBack />
            </Button>
            <Button
              size="icon"
              className="size-8 rounded-full"
              onClick={player.toggle}
              disabled={!hasQueue}
              aria-label={playing ? "暂停" : "播放"}
            >
              {playing ? <IconPause className="size-4" /> : <IconPlay className="size-4" />}
            </Button>
            <Button variant="ghost" size="icon-sm" onClick={player.next} aria-label="下一首">
              <IconSkipForward />
            </Button>
            <Button
              variant="ghost"
              size="icon-xs"
              className={cn(repeat !== "off" && "text-brand")}
              onClick={() =>
                player.setRepeat(repeat === "off" ? "all" : repeat === "all" ? "one" : "off")
              }
              aria-label="循环模式"
            >
              {repeat === "one" ? <IconRepeat1 /> : <IconRepeat />}
            </Button>
          </div>
        </div>
      </div>
    </div>
  );

  // 播放区与队列的分界线
  const resizeHandle = (
    <div
      className="group relative h-1.5 shrink-0 cursor-row-resize border-y border-transparent transition-colors hover:border-border hover:bg-accent/30"
      onPointerDown={startResizeHeight}
      aria-label="拖动调整播放区高度"
    >
      <div className="absolute inset-x-0 top-1/2 mx-auto h-0.5 w-8 -translate-y-1/2 rounded-full bg-border opacity-0 transition-opacity group-hover:opacity-100" />
    </div>
  );

  const queueSection = (
    <>
      <div className="flex shrink-0 items-center justify-between px-3 py-1.5">
        <ToggleGroup
          type="single"
          value={tab}
          onValueChange={(v) => v && setTab(v as "queue" | "lyrics")}
          variant="outline"
          size="sm"
          className="h-6"
          aria-label="播放面板内容"
        >
          <ToggleGroupItem value="queue" className="h-6 px-2 text-[11px]">
            队列 · {queue.length}
          </ToggleGroupItem>
          <ToggleGroupItem value="lyrics" className="h-6 px-2 text-[11px]">
            歌词
          </ToggleGroupItem>
        </ToggleGroup>
        {tab === "queue" && (
          <Button
            size="xs"
            variant="ghost"
            className="h-6 px-2 text-[11px]"
            disabled={!hasQueue}
            onClick={player.queueClear}
          >
            清空
          </Button>
        )}
      </div>

      {tab === "queue" ? (
        <ScrollArea className="min-h-0 flex-1">
          <div className="space-y-0.5 px-2 pb-2">
            {queue.map((t, i) => (
              <div
                key={`${i}-${t.id}`}
                ref={i === currentIndex ? currentItemRef : undefined}
                onDoubleClick={() => player.queueJump(i)}
                className={cn(
                  "group flex cursor-default items-center gap-2 rounded px-1.5 py-0.5 transition-colors",
                  i === currentIndex ? "bg-accent/70" : "hover:bg-accent/35",
                )}
              >
                <Cover cover={t.cover} name={t.title} className="size-7 rounded" />
                <div className="min-w-0 flex-1">
                  <div
                    className={cn(
                      "truncate text-xs",
                      i === currentIndex && (playing ? "text-brand" : "text-brand/70"),
                    )}
                  >
                    {t.title}
                  </div>
                  <div className="truncate text-[11px] text-muted-foreground">{t.artist}</div>
                </div>
                <span className="text-[10px] tabular-nums text-muted-foreground">
                  {formatTime(t.duration_ms)}
                </span>
                <Button
                  variant="ghost"
                  size="icon-xs"
                  className="size-5 opacity-0 group-hover:opacity-100"
                  onClick={(e) => {
                    e.stopPropagation();
                    player.queueRemove(i);
                  }}
                  aria-label="从队列移除"
                >
                  <X />
                </Button>
              </div>
            ))}
            {queue.length === 0 && (
              <div className="px-2 py-6 text-center text-[11px] text-muted-foreground">
                队列为空
              </div>
            )}
          </div>
        </ScrollArea>
      ) : (
        <LyricsPanel
          track={current}
          positionMs={position}
          playbackMs={snap?.position_ms ?? 0}
          onSeek={player.seek}
        />
      )}
    </>
  );

  return (
    <aside
      ref={asideRef}
      style={{ width }}
      className="relative flex h-full shrink-0 flex-col border-r bg-sidebar text-sidebar-foreground"
    >
      {playerSection}
      {resizeHandle}
      {queueSection}

      <div
        className="absolute inset-y-0 -right-0.5 w-1.5 cursor-col-resize transition-colors hover:bg-primary/30"
        onPointerDown={startResizeWidth}
        aria-label="拖动调整队列列宽度"
      />
    </aside>
  );
}
