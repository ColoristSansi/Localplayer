import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { ScrollArea } from "@/components/ui/scroll-area";
import { api, type PlaylistSummary, type Track } from "@/lib/api";
import { cn } from "@/lib/utils";
import { useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";

interface AddTracksDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  playlistId: number;
  tracks: Track[];
  existingPaths: ReadonlySet<string>;
  onAdded: () => void;
}

export function AddTracksDialog({
  open,
  onOpenChange,
  playlistId,
  tracks,
  existingPaths,
  onAdded,
}: AddTracksDialogProps) {
  const [query, setQuery] = useState("");
  const [checked, setChecked] = useState<ReadonlySet<number>>(new Set());
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (open) {
      setQuery("");
      setChecked(new Set());
    }
  }, [open]);

  const list = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return tracks;
    return tracks.filter(
      (t) =>
        t.title.toLowerCase().includes(q) ||
        t.artist.toLowerCase().includes(q) ||
        t.album.toLowerCase().includes(q),
    );
  }, [tracks, query]);

  const toggle = (id: number) => {
    setChecked((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const add = async () => {
    if (!checked.size || busy) return;
    setBusy(true);
    try {
      const r = await api.playlistAdd(playlistId, [...checked]);
      toast.success(
        r.skipped
          ? `已加入 ${r.added} 首，跳过 ${r.skipped} 首已存在`
          : `已加入 ${r.added} 首`,
      );
      onAdded();
      onOpenChange(false);
    } catch (e) {
      toast.error(`添加失败：${e}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>添加曲目</DialogTitle>
        </DialogHeader>
        <Input
          autoFocus
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="搜索曲目、艺术家、专辑"
          className="h-8 text-xs"
        />
        <ScrollArea className="h-72">
          <div className="space-y-0.5 pr-2">
            {list.map((t) => {
              const exists = existingPaths.has(t.path);
              return (
                <label
                  key={t.id}
                  htmlFor={`pick-${t.id}`}
                  className={cn(
                    "flex items-center gap-2 rounded px-2 py-1.5 text-xs",
                    exists ? "cursor-not-allowed opacity-50" : "cursor-pointer hover:bg-accent/35",
                  )}
                >
                  <Checkbox
                    id={`pick-${t.id}`}
                    checked={exists || checked.has(t.id)}
                    disabled={exists}
                    onCheckedChange={() => toggle(t.id)}
                  />
                  <span className="min-w-0 flex-1 truncate">{t.title}</span>
                  <span className="w-28 truncate text-muted-foreground">{t.artist}</span>
                  <span className="w-24 truncate text-muted-foreground">{t.album}</span>
                  {exists && <span className="w-10 text-right text-[11px]">已添加</span>}
                </label>
              );
            })}
            {list.length === 0 && (
              <div className="py-8 text-center text-xs text-muted-foreground">没有匹配的曲目</div>
            )}
          </div>
        </ScrollArea>
        <DialogFooter>
          <Button variant="secondary" size="sm" onClick={() => onOpenChange(false)}>
            取消
          </Button>
          <Button size="sm" disabled={!checked.size || busy} onClick={add}>
            添加{checked.size ? ` ${checked.size} 首` : ""}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

interface NewPlaylistDialogProps {  open: boolean;
  onOpenChange: (open: boolean) => void;
  tracks: Track[];
  onCreated: () => void;
}

export function NewPlaylistDialog({
  open,
  onOpenChange,
  tracks,
  onCreated,
}: NewPlaylistDialogProps) {
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (open) setName("");
  }, [open]);

  const create = async () => {
    const n = name.trim();
    if (!n || busy) return;
    setBusy(true);
    try {
      await api.createPlaylist(n, tracks.map((t) => t.id));
      toast.success(`已创建「${n}」 · ${tracks.length} 首`);
      onCreated();
      onOpenChange(false);
    } catch (e) {
      toast.error(`新建失败：${e}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-sm">
        <DialogHeader>
          <DialogTitle>新建播放列表</DialogTitle>
        </DialogHeader>
        <Input
          ref={inputRef}
          autoFocus
          value={name}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") create();
          }}
          placeholder="播放列表名称"
          className="h-8 text-xs"
        />
        <p className="text-[11px] text-muted-foreground">创建后加入所选的 {tracks.length} 首曲目</p>
        <DialogFooter>
          <Button variant="secondary" size="sm" onClick={() => onOpenChange(false)}>
            取消
          </Button>
          <Button size="sm" disabled={!name.trim() || busy} onClick={create}>
            创建
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

interface CopyMoveDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  mode: "copy" | "move";
  sourceId: number;
  /** 复制用曲目 id（后端按路径去重） */
  trackIds: number[];
  /** 移动用条目 id（后端按条目从源列表移除） */
  entryIds: number[];
  playlists: PlaylistSummary[];
  onDone: () => void;
}

export function CopyMoveDialog({
  open,
  onOpenChange,
  mode,
  sourceId,
  trackIds,
  entryIds,
  playlists,
  onDone,
}: CopyMoveDialogProps) {
  const [busy, setBusy] = useState(false);
  const targets = playlists.filter((p) => p.id !== sourceId);
  const verb = mode === "copy" ? "复制" : "移动";

  const run = async (target: PlaylistSummary) => {
    if (busy) return;
    setBusy(true);
    try {
      const r =
        mode === "copy"
          ? await api.playlistAdd(target.id, trackIds)
          : await api.playlistMove(sourceId, target.id, entryIds);
      toast.success(
        `已${verb} ${r.added} 首到「${target.name}」${r.skipped ? `，${r.skipped} 首目标中已存在` : ""}`,
      );
      onDone();
      onOpenChange(false);
    } catch (e) {
      toast.error(`${verb}失败：${e}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-sm">
        <DialogHeader>
          <DialogTitle>{verb}到其他播放列表</DialogTitle>
        </DialogHeader>
        {targets.length === 0 ? (
          <p className="text-xs text-muted-foreground">没有其他播放列表，先新建一个。</p>
        ) : (
          <ScrollArea className="max-h-72">
            <div className="space-y-0.5 pr-2">
              {targets.map((p) => (
                <button
                  key={p.id}
                  disabled={busy}
                  onClick={() => run(p)}
                  className="flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-xs transition-colors hover:bg-accent/50 disabled:opacity-50"
                >
                  <span className="min-w-0 flex-1 truncate">{p.name}</span>
                  <span className="shrink-0 text-[11px] text-muted-foreground">{p.count} 首</span>
                </button>
              ))}
            </div>
          </ScrollArea>
        )}
        <DialogFooter>
          <Button variant="secondary" size="sm" onClick={() => onOpenChange(false)}>
            取消
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

interface DeletePlaylistDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  playlist: PlaylistSummary | null;
  onConfirm: () => void;
}

export function DeletePlaylistDialog({
  open,
  onOpenChange,
  playlist,
  onConfirm,
}: DeletePlaylistDialogProps) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-sm">
        <DialogHeader>
          <DialogTitle>删除播放列表</DialogTitle>
        </DialogHeader>
        <p className="text-xs text-muted-foreground">
          删除「{playlist?.name}」？列表中的 {playlist?.count ?? 0} 首曲目会从该列表移除，曲库中的文件不受影响。
        </p>
        <DialogFooter>
          <Button variant="secondary" size="sm" onClick={() => onOpenChange(false)}>
            取消
          </Button>
          <Button size="sm" onClick={onConfirm}>
            删除
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
