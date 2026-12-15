import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { ScrollArea } from "@/components/ui/scroll-area";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { api, type LyricsCandidate, type QueueTrack } from "@/lib/api";
import { formatTime } from "@/lib/format";
import { firstTimeOrderConflict, lyricMetadata, mapLyricTimes, parseLyrics, type LyricLine } from "@/lib/lyrics";
import { cn } from "@/lib/utils";
import { Loader2, Plus, RotateCcw, Search, Trash2 } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";

export interface EditableLine {
  id: number;
  /** 毫秒；null 表示还没打点 */
  time: number | null;
  text: string;
}

let nextEditableId = 1;

/** 时间戳行按时间排序，无时间戳行保持原位置；保存时再要求逐行递增 */
function normalizeEditable(parsed: LyricLine[]): EditableLine[] {
  const timed = parsed.filter((line) => line.time >= 0).sort((a, b) => a.time - b.time);
  let next = 0;
  return parsed.map((line) => {
    if (line.time < 0) return { id: nextEditableId++, time: null, text: line.text };
    const source = timed[next++];
    return { id: nextEditableId++, time: source.time, text: source.text };
  });
}

function toEditable(raw: string | null): EditableLine[] {
  if (!raw) return [];
  return normalizeEditable(parseLyrics(raw, { keepUntimed: true }));
}

function editableText(lines: EditableLine[]): string {
  return lines.map((line) => line.text).join("\n");
}

function formatLrcTime(ms: number | null): string {
  if (ms == null) return "--:--.--";
  const cs = Math.floor(ms / 10);
  const mm = String(Math.floor(cs / 6000)).padStart(2, "0");
  const ss = String(Math.floor(cs / 100) % 60).padStart(2, "0");
  const ff = String(cs % 100).padStart(2, "0");
  return `${mm}:${ss}.${ff}`;
}

const TAG_EXTS = ["mp3", "flac", "m4a", "mp4", "ogg", "oga"];

function supportsEmbedded(path: string): boolean {
  const ext = path.split(".").pop()?.toLowerCase() ?? "";
  return TAG_EXTS.includes(ext);
}

interface LyricsEditorDialogProps {
  track: QueueTrack;
  /** 当前实际播放的曲目 id；切歌后与 track.id 不同则暂停对轴 */
  playbackTrackId: number | null;
  initialText: string | null;
  /** 原 .lrc 的 [ti:]/[offset:] 等元数据行，保存时原样保留 */
  initialMetadata: string[];
  notice?: string;
  positionMs: number;
  onClose: () => void;
  onSaved: () => void;
}

export function LyricsEditorDialog({
  track,
  playbackTrackId,
  initialText,
  initialMetadata,
  notice,
  positionMs,
  onClose,
  onSaved,
}: LyricsEditorDialogProps) {
  const [lines, setLines] = useState<EditableLine[]>(() => toEditable(initialText));
  const [textDraft, setTextDraft] = useState<string>(() => editableText(lines));
  const [metadata, setMetadata] = useState<string[]>(initialMetadata);
  const [mode, setMode] = useState<"text" | "sync">("text");
  const [cursor, setCursor] = useState(0);
  const [undo, setUndo] = useState<{ index: number; prev: number | null }[]>([]);
  const [hint, setHint] = useState<string | null>(null);
  const [pasting, setPasting] = useState(false);
  const [pasteText, setPasteText] = useState("");
  const [confirming, setConfirming] = useState(false);
  const [closePrompt, setClosePrompt] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const containerRef = useRef<HTMLDivElement | null>(null);
  // 打点用 ref 取最新值：api.state() 是异步的，等待期间可能又按了空格或改了行
  const linesRef = useRef(lines);
  linesRef.current = lines;
  const cursorRef = useRef(cursor);
  cursorRef.current = cursor;
  const undoRef = useRef(undo);
  undoRef.current = undo;
  const tapBusyRef = useRef(false);
  const restartingRef = useRef(false);

  const syncMode = mode === "sync";
  const embedded = supportsEmbedded(track.path);
  const playbackMatches = playbackTrackId === track.id;
  // 纯文本模式不改 lines，编辑的内容先留在 textDraft；切到对轴或保存时再按文本映射时间
  const mappedTextLines = useMemo(
    () => (mode === "text" ? mapLyricTimes(lines, textDraft) : []),
    [mode, lines, textDraft],
  );
  const conflictIndex = useMemo(
    () => (mode === "text" ? firstTimeOrderConflict(mappedTextLines) : -1),
    [mode, mappedTextLines],
  );
  const tapped = lines.filter((line) => line.time != null).length;
  const totalLines = syncMode ? lines.length : mappedTextLines.length;
  const untimedCount = (syncMode ? lines : mappedTextLines).filter(
    (line) => line.time == null,
  ).length;

  const validation = useMemo(() => {
    if (mode === "sync") {
      if (!lines.length) return "还没有歌词行";
      let last = -1;
      for (let i = 0; i < lines.length; i++) {
        const line = lines[i];
        if (line.time == null) return `第 ${i + 1} 行还没有时间戳`;
        if (line.time <= last) return "时间戳必须逐行递增";
        if (!line.text.trim()) return `第 ${i + 1} 行歌词为空`;
        last = line.time;
      }
      return null;
    }
    if (!mappedTextLines.length) return "还没有歌词行";
    if (conflictIndex >= 0) {
      return `第 ${conflictIndex + 1} 行保留的时间不晚于前一行，保存已停用：请调整文本顺序或切到「对轴」修改时间`;
    }
    return null;
  }, [lines, mode, mappedTextLines, conflictIndex]);

  const updateLine = (index: number, text: string) => {
    const next = linesRef.current.map((line, i) =>
      i === index ? { ...line, text } : line,
    );
    linesRef.current = next;
    setLines(next);
    setDirty(true);
  };

  const insertLine = (index: number) => {
    const next = [
      ...linesRef.current.slice(0, index),
      { id: nextEditableId++, time: null, text: "" },
      ...linesRef.current.slice(index),
    ];
    linesRef.current = next;
    setLines(next);
    // 待打点行跟住原行：插到它前面时仍停在新行；插到它后面时后移
    const nextCursor = cursorRef.current > index ? cursorRef.current + 1 : cursorRef.current;
    cursorRef.current = nextCursor;
    setCursor(nextCursor);
    const nextUndo = undoRef.current.map((u) =>
      u.index >= index ? { ...u, index: u.index + 1 } : u,
    );
    undoRef.current = nextUndo;
    setUndo(nextUndo);
    setDirty(true);
  };

  const removeLine = (index: number) => {
    const next = linesRef.current.filter((_, i) => i !== index);
    linesRef.current = next;
    setLines(next);
    const nextCursor = cursorRef.current > index ? cursorRef.current - 1 : cursorRef.current;
    cursorRef.current = nextCursor;
    setCursor(nextCursor);
    const nextUndo = undoRef.current
      .filter((u) => u.index !== index)
      .map((u) => (u.index > index ? { ...u, index: u.index - 1 } : u));
    undoRef.current = nextUndo;
    setUndo(nextUndo);
    setDirty(true);
  };

  const applyTap = (time: number) => {
    const current = linesRef.current;
    const index = cursorRef.current;
    if (index >= current.length) {
      setHint("全部歌词已打点");
      return;
    }
    // 允许覆盖为早于上一行的时间：当场打早了可以直接改，最终由保存校验拦下乱序
    const nextLines = current.map((line, i) => (i === index ? { ...line, time } : line));
    const nextUndo = [...undoRef.current, { index, prev: current[index].time }];
    linesRef.current = nextLines;
    undoRef.current = nextUndo;
    cursorRef.current = index + 1;
    setLines(nextLines);
    setUndo(nextUndo);
    setCursor(index + 1);
    setHint(null);
    setDirty(true);
  };

  const tap = () => {
    if (!playbackMatches) {
      setHint("当前播放已切到其他曲目，未记录");
      return;
    }
    if (restartingRef.current) {
      setHint("正在从头开始，稍等再按空格");
      return;
    }
    if (tapBusyRef.current) return;
    tapBusyRef.current = true;
    void api
      .state()
      .then((snap) => {
        if (snap.current?.id !== track.id) {
          setHint("当前播放已切到其他曲目，未记录");
          return;
        }
        applyTap(Math.floor(snap.position_ms));
      })
      .catch((e) => setHint(`无法读取播放位置：${e}`))
      .finally(() => {
        tapBusyRef.current = false;
      });
  };

  const restartFromStart = async () => {
    if (restartingRef.current) return;
    restartingRef.current = true;
    try {
      const snap = await api.state();
      if (snap.current?.id !== track.id) {
        setHint("当前播放已切到其他曲目，切回本曲目后才能对轴");
        return;
      }
      await api.seek(0);
      if (!snap.playing) await api.toggle();
      cursorRef.current = 0;
      undoRef.current = [];
      setCursor(0);
      setUndo([]);
      setMode("sync");
      setConfirming(false);
      setClosePrompt(false);
      setHint(null);
      requestAnimationFrame(() => containerRef.current?.focus());
    } catch (e) {
      setHint(`无法从头开始：${e}`);
    } finally {
      restartingRef.current = false;
    }
  };

  // 切到对轴模式只显示时间戳并准备打点，不 seek、不改变播放状态
  const switchMode = (next: "text" | "sync") => {
    if (next === mode) return;
    if (next === "sync") {
      if (!playbackMatches) return;
      const mapped = mapLyricTimes(linesRef.current, textDraft).map((line) => ({
        id: nextEditableId++,
        time: line.time,
        text: line.text,
      }));
      linesRef.current = mapped;
      setLines(mapped);
      const first = mapped.findIndex((line) => line.time == null);
      cursorRef.current = first >= 0 ? first : 0;
      undoRef.current = [];
      setCursor(first >= 0 ? first : 0);
      setUndo([]);
      setHint(null);
      setConfirming(false);
      setPasting(false);
      setMode("sync");
      requestAnimationFrame(() => containerRef.current?.focus());
    } else {
      setTextDraft(editableText(linesRef.current));
      setMode("text");
      setHint(null);
      setConfirming(false);
      setPasting(false);
    }
  };

  const undoLast = () => {
    const stack = undoRef.current;
    const last = stack[stack.length - 1];
    if (!last) return;
    const nextLines = linesRef.current.map((line, i) =>
      i === last.index ? { ...line, time: last.prev } : line,
    );
    const nextUndo = stack.slice(0, -1);
    linesRef.current = nextLines;
    undoRef.current = nextUndo;
    cursorRef.current = last.index;
    setLines(nextLines);
    setUndo(nextUndo);
    setCursor(last.index);
    setHint(null);
    setDirty(true);
  };

  useEffect(() => {
    if (!playbackMatches && mode === "sync") {
      setTextDraft(editableText(linesRef.current));
      setMode("text");
      setPasting(false);
    }
  }, [playbackMatches, mode]);

  const tapRef = useRef(tap);
  tapRef.current = tap;

  useEffect(() => {
    if (!syncMode) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.code !== "Space" || e.repeat) return;
      const target = e.target as HTMLElement | null;
      if (target?.closest("input, textarea, select, button, [contenteditable='true']")) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      tapRef.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [syncMode]);

  const loadPasted = () => {
    const parsed = normalizeEditable(parseLyrics(pasteText, { keepUntimed: true }));
    if (!parsed.length) {
      setHint("没有解析到歌词行");
      return;
    }
    setLines(parsed);
    setMetadata(lyricMetadata(pasteText));
    linesRef.current = parsed;
    setTextDraft(editableText(parsed));
    cursorRef.current = 0;
    undoRef.current = [];
    setCursor(0);
    setUndo([]);
    setMode("text");
    setPasting(false);
    setHint(null);
    setDirty(true);
  };

  const requestClose = () => {
    if (dirty) {
      setConfirming(false);
      setClosePrompt(true);
    } else {
      onClose();
    }
  };

  const save = async (writeTag: boolean) => {
    if (validation || saving) return;
    setSaving(true);
    try {
      const saveLines = syncMode ? lines : mappedTextLines;
      const payload = saveLines.map((line) => ({
        time: line.time ?? -1,
        text: line.text.trim(),
      }));
      const result = await api.saveLyrics(track.id, payload, writeTag, metadata);
      if (result.tag?.status === "written") {
        toast.success("歌词已保存（.lrc 与内嵌歌词）");
      } else if (result.tag?.status === "unsupported") {
        toast.success("歌词已保存到 .lrc；该格式不支持内嵌歌词");
      } else if (result.tag?.status === "failed") {
        toast.warning(`歌词已保存到 .lrc，但内嵌歌词写入失败：${result.tag.message}`);
      } else if (!writeTag && !embedded) {
        toast.success("歌词已保存到 .lrc；该格式不支持内嵌歌词");
      } else {
        toast.success("歌词已保存到 .lrc");
      }
      onSaved();
      onClose();
    } catch (e) {
      toast.error(`保存失败：${e}`);
      setSaving(false);
    }
  };

  return (
    <Dialog open onOpenChange={(open) => !open && requestClose()}>
      <DialogContent className="max-h-[calc(100vh-2rem)] overflow-y-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>编辑歌词 · {track.title}</DialogTitle>
          <DialogDescription>
            {notice ? `${notice}。` : ""}
            纯文本模式只改歌词文本；切到「对轴」后显示时间戳，播放中按空格逐行打点。
          </DialogDescription>
        </DialogHeader>

        <div className="flex flex-wrap items-center gap-1.5">
          <ToggleGroup
            type="single"
            value={mode}
            onValueChange={(v) => v && switchMode(v as "text" | "sync")}
            variant="outline"
            size="sm"
            className="h-6"
            aria-label="编辑模式"
          >
            <ToggleGroupItem value="text" className="h-6 px-2 text-[11px]">
              纯文本
            </ToggleGroupItem>
            <ToggleGroupItem
              value="sync"
              className="h-6 px-2 text-[11px]"
              disabled={!playbackMatches}
            >
              对轴
            </ToggleGroupItem>
          </ToggleGroup>
          {syncMode && (
            <>
              <Button
                size="xs"
                variant="outline"
                onClick={() => void restartFromStart()}
                disabled={!playbackMatches}
              >
                重新对轴
              </Button>
              <Button size="xs" variant="outline" onClick={undoLast} disabled={!undo.length}>
                <RotateCcw /> 撤销打点
              </Button>
              <Button
                size="xs"
                variant="outline"
                onClick={() => {
                  setPasting(true);
                  setHint(null);
                }}
              >
                粘贴歌词
              </Button>
              <span
                className="ml-auto text-[11px] tabular-nums text-muted-foreground"
                aria-live="polite"
              >
                已打点 {tapped} / {lines.length}
                {cursor < lines.length && ` · 下一行第 ${cursor + 1} 行`}
              </span>
            </>
          )}
        </div>

        {!playbackMatches && (
          <div className="rounded-md border border-border bg-accent/30 px-2.5 py-1.5 text-[11px] leading-relaxed text-muted-foreground">
            当前播放已切到其他曲目。编辑与保存仍针对「{track.title}」，切回该曲目后可继续对轴。
          </div>
        )}

        {syncMode && (
          <div className="rounded-md border border-brand/40 bg-brand/10 px-2.5 py-1.5 text-[11px] leading-relaxed">
            播放中按空格给第 {Math.min(cursor + 1, lines.length)} 行记录当前播放位置；按
            「撤销打点」回退上一处，「重新对轴」回到开头重新打点。当前播放位置{" "}
            {formatTime(positionMs)}。
          </div>
        )}
        {hint && (
          <div className="text-[11px] text-destructive" role="status" aria-live="polite">
            {hint}
          </div>
        )}
        {!syncMode && conflictIndex >= 0 && (
          <div className="rounded-md border border-destructive/40 bg-destructive/5 px-2.5 py-2 text-[11px] leading-relaxed text-destructive">
            保留的时间戳与新文本顺序冲突（第 {conflictIndex + 1} 行不晚于前一行），保存已停用。请调整文本顺序，或切到「对轴」修改时间。
          </div>
        )}
        {!syncMode && mappedTextLines.length > 0 && untimedCount > 0 && (
          <div className="rounded-md border border-border bg-accent/30 px-2.5 py-1.5 text-[11px] leading-relaxed text-muted-foreground">
            有 {untimedCount} 行未对轴。保存时保留各行现有时间，未对轴行不带时间；需要同步显示请切到「对轴」打点。
          </div>
        )}
        {syncMode && lines.length > 0 && tapped === 0 && (
          <div className="rounded-md border border-border bg-accent/30 px-2.5 py-1.5 text-[11px] leading-relaxed text-muted-foreground">
            这份歌词还没有时间戳。播放时按空格逐行记录时间后再保存。
          </div>
        )}
        {metadata.length > 0 && (
          <div className="text-[11px] text-muted-foreground">
            保存时会保留原歌词的 {metadata.length} 行元数据（如 [ti:]、[offset:]）。
          </div>
        )}

        {pasting && (
          <div className="space-y-2 rounded-md border p-2">
            <textarea
              value={pasteText}
              onChange={(e) => setPasteText(e.target.value)}
              placeholder="把 LRC 或纯文本歌词粘贴到这里，再点「载入」"
              aria-label="粘贴歌词文本"
              className="h-24 w-full resize-none rounded-md border border-input bg-transparent p-2 text-xs outline-none focus-visible:border-ring"
            />
            <div className="flex justify-end gap-2">
              <Button size="xs" variant="secondary" onClick={() => setPasting(false)}>
                取消
              </Button>
              <Button size="xs" onClick={loadPasted} disabled={!pasteText.trim()}>
                载入
              </Button>
            </div>
          </div>
        )}

        {syncMode ? (
          <ScrollArea className="h-[46vh] rounded-md border">
            <div
              ref={containerRef}
              tabIndex={-1}
              role="group"
              className="space-y-1 p-2 outline-none"
              aria-label="歌词行编辑器"
            >
              {lines.map((line, i) => (
                <div
                  key={line.id}
                  className={cn(
                    "group flex items-center gap-1.5 rounded px-1 py-0.5",
                    i === cursor && "bg-brand/10 ring-1 ring-brand/40",
                  )}
                >
                  <span
                    className={cn(
                      "w-[62px] shrink-0 font-mono text-[10px] tabular-nums",
                      line.time == null ? "text-muted-foreground" : "text-foreground/80",
                      i === cursor && "text-brand",
                    )}
                  >
                    {line.time == null ? "" : formatLrcTime(line.time)}
                  </span>
                  <Input
                    value={line.text}
                    onChange={(e) => updateLine(i, e.target.value)}
                    placeholder="歌词文本"
                    className="h-7 flex-1 text-xs"
                    aria-label={`第 ${i + 1} 行歌词`}
                  />
                  <Button
                    size="icon-xs"
                    variant="ghost"
                    onClick={() => insertLine(i + 1)}
                    aria-label={`在第 ${i + 1} 行后插入`}
                  >
                    <Plus />
                  </Button>
                  <Button
                    size="icon-xs"
                    variant="ghost"
                    onClick={() => removeLine(i)}
                    aria-label={`删除第 ${i + 1} 行`}
                  >
                    <Trash2 />
                  </Button>
                </div>
              ))}
              {lines.length === 0 && (
                <div className="px-1 py-6 text-center text-[11px] leading-relaxed text-muted-foreground">
                  还没有歌词行。点下方「添加行」从空白开始，或「粘贴歌词」载入现成文本。
                </div>
              )}
              <Button
                size="xs"
                variant="outline"
                className="mt-1"
                onClick={() => insertLine(lines.length)}
              >
                <Plus /> 添加行
              </Button>
            </div>
          </ScrollArea>
        ) : (
          <div className="space-y-1">
            <textarea
              value={textDraft}
              onChange={(e) => {
                setTextDraft(e.target.value);
                setDirty(true);
              }}
              placeholder="一行一句输入歌词，空行会被忽略；可直接粘贴整篇歌词"
              aria-label="歌词文本"
              className="h-[46vh] w-full resize-none rounded-md border border-input bg-transparent p-2 text-xs leading-relaxed outline-none focus-visible:border-ring"
            />
            <div
              className="text-right text-[11px] tabular-nums text-muted-foreground"
              aria-live="polite"
            >
              共 {mappedTextLines.length} 行 · 未对轴 {untimedCount} 行
            </div>
          </div>
        )}

        {confirming && (
          <div className="rounded-md border border-destructive/40 bg-destructive/5 px-2.5 py-2 text-[11px] leading-relaxed">
            {embedded
              ? "保存会写入同目录 .lrc，并修改音频文件写入内嵌歌词。写入失败时原音频保持不变。"
              : "该格式不支持写入内嵌歌词，只保存同目录 .lrc，音频文件不会被修改。"}
          </div>
        )}

        <DialogFooter>
          {closePrompt ? (
            <>
              <span className="mr-auto text-[11px] text-muted-foreground">
                有未保存的歌词修改，关闭会丢弃。
              </span>
              <Button
                variant="secondary"
                size="sm"
                onClick={() => setClosePrompt(false)}
              >
                继续编辑
              </Button>
              <Button variant="destructive" size="sm" onClick={onClose}>
                放弃并关闭
              </Button>
            </>
          ) : confirming ? (
            <>
              <Button variant="secondary" size="sm" onClick={() => setConfirming(false)} disabled={saving}>
                返回
              </Button>
              {embedded && (
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => save(false)}
                  disabled={saving || !!validation}
                >
                  仅保存 .lrc
                </Button>
              )}
              <Button
                size="sm"
                onClick={() => save(embedded)}
                disabled={saving || !!validation}
              >
                {saving && <Loader2 className="animate-spin" />}
                {embedded ? "写入 .lrc 与内嵌歌词" : "保存 .lrc"}
              </Button>
            </>
          ) : (
            <>
              <span className="mr-auto text-[11px] text-muted-foreground">
                {validation ??
                  (syncMode
                    ? `共 ${lines.length} 行，时间戳递增`
                    : `共 ${totalLines} 行，保存时保留各行现有时间，未对轴行不带时间`)}
              </span>
              <Button variant="secondary" size="sm" onClick={requestClose}>
                取消
              </Button>
              <Button
                size="sm"
                onClick={() => setConfirming(true)}
                disabled={!!validation}
              >
                保存
              </Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

interface LyricsSearchDialogProps {
  track: QueueTrack;
  onClose: () => void;
  onPick: (text: string, source: string) => void;
}

export function LyricsSearchDialog({ track, onClose, onPick }: LyricsSearchDialogProps) {
  const [title, setTitle] = useState(track.title);
  // 曲库里的占位标签会拖累搜索（尤其 LRCLIB 按专辑匹配），预填时留空
  const [artist, setArtist] = useState(track.artist === "未知艺术家" ? "" : track.artist);
  const [album, setAlbum] = useState(track.album === "未知专辑" ? "" : track.album);
  const [duration, setDuration] = useState(String(Math.round(track.duration_ms / 1000)));
  const [results, setResults] = useState<LyricsCandidate[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [loadingId, setLoadingId] = useState<string | null>(null);
  const aliveRef = useRef(true);

  // 关闭/切歌后，进行中的请求不得再打开编辑器或写状态；StrictMode 重挂时要恢复为 true
  useEffect(() => {
    aliveRef.current = true;
    return () => {
      aliveRef.current = false;
    };
  }, []);

  const search = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    setResults(null);
    try {
      const seconds = Number(duration);
      const durationMs =
        Number.isFinite(seconds) && seconds > 0 ? Math.round(seconds * 1000) : 0;
      const found = await api.searchLyrics(title, artist, album, durationMs);
      if (aliveRef.current) setResults(found);
    } catch (e) {
      if (aliveRef.current) setError(String(e));
    } finally {
      if (aliveRef.current) setBusy(false);
    }
  };

  const onEnter = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter" && !e.nativeEvent.isComposing) void search();
  };

  const pick = async (candidate: LyricsCandidate) => {
    if (loadingId) return;
    const source = candidate.source === "lrclib" ? "LRCLIB" : "网易云";
    if (candidate.lyrics) {
      onPick(candidate.lyrics, source);
      return;
    }
    setLoadingId(`${candidate.source}-${candidate.id}`);
    try {
      const text = await api.neteaseLyrics(candidate.id);
      if (aliveRef.current) onPick(text, source);
    } catch (e) {
      if (aliveRef.current) {
        toast.error(`获取歌词失败：${e}`);
        setLoadingId(null);
      }
    }
  };

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="max-h-[calc(100vh-2rem)] overflow-y-auto sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>下载歌词</DialogTitle>
          <DialogDescription>
            先查 LRCLIB，未命中再查网易云。改编歌曲可以先把字段改成原曲再搜索；选中后只载入编辑器，不会自动保存。
          </DialogDescription>
        </DialogHeader>

        <div className="grid grid-cols-2 gap-2">
          <label className="col-span-2 space-y-1 text-[11px] text-muted-foreground">
            标题
            <Input
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              onKeyDown={onEnter}
              className="h-8 text-xs"
            />
          </label>
          <label className="space-y-1 text-[11px] text-muted-foreground">
            艺术家
            <Input
              value={artist}
              onChange={(e) => setArtist(e.target.value)}
              onKeyDown={onEnter}
              className="h-8 text-xs"
            />
          </label>
          <label className="space-y-1 text-[11px] text-muted-foreground">
            专辑
            <Input
              value={album}
              onChange={(e) => setAlbum(e.target.value)}
              onKeyDown={onEnter}
              className="h-8 text-xs"
            />
          </label>
          <label className="space-y-1 text-[11px] text-muted-foreground">
            时长（秒）
            <Input
              value={duration}
              onChange={(e) => setDuration(e.target.value)}
              onKeyDown={onEnter}
              inputMode="numeric"
              className="h-8 text-xs"
            />
          </label>
          <div className="flex items-end">
            <Button size="sm" className="w-full" onClick={search} disabled={busy || !title.trim()}>
              {busy ? <Loader2 className="animate-spin" /> : <Search />}
              {busy ? "搜索中" : "搜索"}
            </Button>
          </div>
        </div>

        {error && (
          <div className="rounded-md border border-destructive/40 bg-destructive/5 px-2.5 py-2 text-[11px] leading-relaxed text-destructive">
            {error}。可关闭后手动编辑，或继续使用现有 .lrc。
          </div>
        )}

        <ScrollArea className="h-[38vh] rounded-md border">
          <div className="space-y-1 p-2">
            {results?.map((candidate) => {
              const key = `${candidate.source}-${candidate.id}`;
              return (
                <button
                  key={key}
                  type="button"
                  onClick={() => pick(candidate)}
                  disabled={!!loadingId}
                  className="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left transition-colors hover:bg-accent/50 disabled:opacity-60"
                >
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-xs">{candidate.title}</div>
                    <div className="truncate text-[11px] text-muted-foreground">
                      {candidate.artist}
                      {candidate.album ? ` · ${candidate.album}` : ""}
                    </div>
                  </div>
                  <span className="shrink-0 text-[10px] tabular-nums text-muted-foreground">
                    {formatTime(candidate.duration_ms)}
                  </span>
                  <Badge variant="outline" className="shrink-0 text-[10px]">
                    {candidate.source === "lrclib" ? "LRCLIB" : "网易云"}
                  </Badge>
                  <Badge
                    variant={candidate.synced === true ? "secondary" : "outline"}
                    className="shrink-0 text-[10px]"
                  >
                    {candidate.synced === true
                      ? "含时间戳"
                      : candidate.synced === false
                        ? "无时间戳"
                        : "载入后确认"}
                  </Badge>
                  {loadingId === key && <Loader2 className="size-3 shrink-0 animate-spin" />}
                </button>
              );
            })}
            {results?.length === 0 && (
              <div className="px-2 py-6 text-center text-[11px] leading-relaxed text-muted-foreground">
                没有找到歌词。换个搜索词试试，或关闭后手动编辑。
              </div>
            )}
            {results == null && !busy && !error && (
              <div className="px-2 py-6 text-center text-[11px] leading-relaxed text-muted-foreground">
                填好字段后点「搜索」。只查询这一首歌，不上传曲库或其他信息。
              </div>
            )}
          </div>
        </ScrollArea>

        <DialogFooter>
          <Button variant="secondary" size="sm" onClick={onClose}>
            关闭
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
