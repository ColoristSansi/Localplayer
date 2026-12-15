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
import { api, type TagEditResult, type Track, type TrackTagEdit } from "@/lib/api";
import {
  BUILTIN_GENRES,
  commonValue,
  fileNameOf,
  formatExtensions,
  isEditableTagPath,
  joinMultiValues,
  mergeTokens,
  parseFileName,
  splitMultiValue,
  uniqueValues,
} from "@/lib/tags";
import { cn } from "@/lib/utils";
import { AlertTriangle, FileText, Loader2, RotateCcw, X } from "lucide-react";
import { useMemo, useState } from "react";
import { toast } from "sonner";

interface SingleState {
  value: string;
  mixed: boolean;
}

interface MultiState {
  tokens: string[];
  mixed: boolean;
}

interface PerTrackRow {
  id: number;
  fileName: string;
  title: string;
  artist: string;
}

const NO_CHANGES = "没有改动任何字段";

function initSingle(tracks: Track[], key: "title" | "album" | "album_artist"): SingleState {
  return commonValue(tracks.map((t) => t[key]));
}

function initMulti(tracks: Track[], key: "artist" | "genre"): MultiState {
  const c = commonValue(tracks.map((t) => t[key]));
  return c.mixed ? { tokens: [], mixed: true } : { tokens: splitMultiValue(c.value), mixed: false };
}

function singleDirty(init: SingleState, cur: SingleState): boolean {
  if (init.mixed) return !cur.mixed;
  if (cur.mixed) return false;
  return cur.value.trim() !== init.value.trim();
}

function multiDirty(init: MultiState, cur: MultiState): boolean {
  if (init.mixed) return !cur.mixed;
  if (cur.mixed) return false;
  return joinMultiValues(cur.tokens) !== joinMultiValues(init.tokens);
}

interface SingleFieldProps {
  id: string;
  value: SingleState;
  onChange: (value: string) => void;
  suggestions?: string[];
  placeholder: string;
  disabled?: boolean;
  invalid?: boolean;
  ariaLabel: string;
}

function SingleField({
  id,
  value,
  onChange,
  suggestions,
  placeholder,
  disabled,
  invalid,
  ariaLabel,
}: SingleFieldProps) {
  return (
    <div>
      <Input
        aria-label={ariaLabel}
        aria-invalid={invalid || undefined}
        list={suggestions ? id : undefined}
        disabled={disabled}
        value={disabled || value.mixed ? "" : value.value}
        placeholder={disabled ? "由下方逐首预览设置" : value.mixed ? "多个值（输入后统一）" : placeholder}
        onChange={(e) => onChange(e.target.value)}
        className="h-8 text-xs"
      />
      {suggestions && (
        <datalist id={id}>
          {suggestions.map((s) => (
            <option key={s} value={s} />
          ))}
        </datalist>
      )}
    </div>
  );
}

interface MultiFieldProps {
  value: MultiState;
  input: string;
  onInput: (value: string) => void;
  onCommit: (next: MultiState) => void;
  suggestions: string[];
  disabled?: boolean;
  invalid?: boolean;
  ariaLabel: string;
}

function MultiField({
  value,
  input,
  onInput,
  onCommit,
  suggestions,
  disabled,
  invalid,
  ariaLabel,
}: MultiFieldProps) {
  const addRaw = (raw: string) => {
    const base = value.mixed ? [] : value.tokens;
    const tokens = mergeTokens(base, raw);
    if (!tokens.length) return;
    onCommit({ tokens, mixed: false });
    onInput("");
  };
  const commit = () => {
    if (input.trim()) addRaw(input);
  };
  const remove = (token: string) => {
    onCommit({ tokens: value.tokens.filter((t) => t !== token), mixed: false });
  };
  const kw = input.trim().toLowerCase();
  const filtered = suggestions.filter(
    (s) => !value.tokens.includes(s) && (!kw || s.toLowerCase().includes(kw)),
  );

  return (
    <div className="space-y-1">
      <div
        className={cn(
          "flex flex-wrap items-center gap-1 rounded-md border border-input bg-transparent p-1.5 transition-[color,box-shadow] focus-within:border-ring focus-within:ring-[3px] focus-within:ring-ring/50",
          invalid && "border-destructive",
          disabled && "opacity-50",
        )}
      >
        {value.mixed && (
          <Badge variant="outline" className="font-normal text-muted-foreground">
            多个值
          </Badge>
        )}
        {value.tokens.map((token) => (
          <Badge key={token} variant="secondary" className="gap-0.5 pr-1">
            {token}
            {!disabled && (
              <button
                type="button"
                aria-label={`移除 ${token}`}
                onClick={() => remove(token)}
                className="ml-0.5 rounded-full p-0.5 transition-colors hover:bg-background/50"
              >
                <X className="size-2.5" />
              </button>
            )}
          </Badge>
        ))}
        <input
          aria-label={ariaLabel}
          aria-invalid={invalid || undefined}
          disabled={disabled}
          value={input}
          onChange={(e) => onInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              commit();
            } else if (e.key === "," || e.key === "，") {
              e.preventDefault();
              commit();
            } else if (e.key === "Backspace" && !input && !value.mixed && value.tokens.length) {
              onCommit({ tokens: value.tokens.slice(0, -1), mixed: false });
            }
          }}
          onBlur={commit}
          placeholder={
            disabled
              ? "由下方逐首预览设置"
              : value.mixed
                ? "多个值，输入后统一…"
                : value.tokens.length
                  ? "继续添加…"
                  : "输入后按 Enter 添加，多个用 / 分隔"
          }
          className="h-5 min-w-24 flex-1 bg-transparent px-1 text-xs outline-none placeholder:text-muted-foreground disabled:cursor-not-allowed"
        />
      </div>
      {!disabled && filtered.length > 0 && (
        <div className="flex max-h-20 flex-wrap gap-1 overflow-y-auto rounded-md border border-border/60 bg-muted/20 p-1">
          {filtered.map((s) => (
            <button
              key={s}
              type="button"
              onClick={() => addRaw(s)}
              className="rounded-full border border-border px-2 py-0.5 text-[11px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
            >
              {s}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

interface TagEditDialogProps {
  tracks: Track[];
  libraryTracks: Track[];
  onClose: () => void;
  onSaved: () => void;
}

export function TagEditDialog({ tracks, libraryTracks, onClose, onSaved }: TagEditDialogProps) {
  const [init] = useState(() => ({
    title: initSingle(tracks, "title"),
    artist: initMulti(tracks, "artist"),
    album: initSingle(tracks, "album"),
    album_artist: initSingle(tracks, "album_artist"),
    genre: initMulti(tracks, "genre"),
  }));
  const [title, setTitle] = useState<SingleState>(init.title);
  const [artist, setArtist] = useState<MultiState>(init.artist);
  const [album, setAlbum] = useState<SingleState>(init.album);
  const [albumArtist, setAlbumArtist] = useState<SingleState>(init.album_artist);
  const [genre, setGenre] = useState<MultiState>(init.genre);
  const [multiInput, setMultiInput] = useState({ artist: "", genre: "" });
  const [perTrack, setPerTrack] = useState<PerTrackRow[] | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [pendingEdits, setPendingEdits] = useState<TrackTagEdit[] | null>(null);
  const [saving, setSaving] = useState(false);
  const [result, setResult] = useState<TagEditResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  const batch = tracks.length > 1;
  const locked = confirming || saving || !!result;

  const suggestions = useMemo(() => {
    const genreSet = new Set<string>(BUILTIN_GENRES);
    for (const t of libraryTracks) {
      for (const g of splitMultiValue(t.genre)) genreSet.add(g);
    }
    return {
      titles: uniqueValues(libraryTracks.map((t) => t.title)),
      artists: uniqueValues(
        libraryTracks.map((t) => t.artist),
        true,
      ),
      albums: uniqueValues(libraryTracks.map((t) => t.album)),
      albumArtists: uniqueValues(libraryTracks.map((t) => t.album_artist)),
      genres: [...genreSet],
    };
  }, [libraryTracks]);

  const unsupported = useMemo(
    () => tracks.filter((t) => !isEditableTagPath(t.path)).map((t) => fileNameOf(t.path)),
    [tracks],
  );

  const effectiveTokens = (field: "artist" | "genre", state: MultiState): MultiState => {
    const raw = multiInput[field];
    if (!raw.trim()) return state;
    return { tokens: mergeTokens(state.mixed ? [] : state.tokens, raw), mixed: false };
  };
  const artistCur = effectiveTokens("artist", artist);
  const genreCur = effectiveTokens("genre", genre);

  const buildDraft = (): { edits: TrackTagEdit[]; error: string | null } => {
    const shared: TrackTagEdit = { id: 0 };
    if (!perTrack) {
      if (singleDirty(init.title, title)) {
        if (!title.value.trim()) return { edits: [], error: "标题不能为空" };
        shared.title = title.value.trim();
      }
      if (multiDirty(init.artist, artistCur)) {
        const value = joinMultiValues(artistCur.tokens);
        if (!value) return { edits: [], error: "艺术家不能为空" };
        shared.artist = value;
      }
    }
    if (singleDirty(init.album, album)) {
      if (!album.value.trim()) return { edits: [], error: "专辑不能为空" };
      shared.album = album.value.trim();
    }
    if (singleDirty(init.album_artist, albumArtist)) {
      if (!albumArtist.value.trim()) return { edits: [], error: "专辑艺术家不能为空" };
      shared.album_artist = albumArtist.value.trim();
    }
    if (multiDirty(init.genre, genreCur)) {
      const value = joinMultiValues(genreCur.tokens);
      if (!value) return { edits: [], error: "流派不能为空" };
      shared.genre = value;
    }

    if (perTrack) {
      for (let i = 0; i < perTrack.length; i++) {
        const row = perTrack[i];
        if (!row.title.trim()) return { edits: [], error: `第 ${i + 1} 首的标题不能为空` };
        if (!joinMultiValues(splitMultiValue(row.artist))) {
          return { edits: [], error: `第 ${i + 1} 首的艺术家不能为空` };
        }
      }
    }

    const out: TrackTagEdit[] = [];
    for (const t of tracks) {
      const edit: TrackTagEdit = { id: t.id };
      if (perTrack) {
        const row = perTrack.find((r) => r.id === t.id);
        if (row) {
          const nextTitle = row.title.trim();
          if (nextTitle !== t.title.trim()) edit.title = nextTitle;
          const nextArtist = joinMultiValues(splitMultiValue(row.artist));
          if (nextArtist !== joinMultiValues(splitMultiValue(t.artist))) {
            edit.artist = nextArtist;
          }
        }
      }
      if (shared.title !== undefined) edit.title = shared.title;
      if (shared.artist !== undefined) edit.artist = shared.artist;
      if (shared.album !== undefined) edit.album = shared.album;
      if (shared.album_artist !== undefined) edit.album_artist = shared.album_artist;
      if (shared.genre !== undefined) edit.genre = shared.genre;
      if (
        edit.title !== undefined ||
        edit.artist !== undefined ||
        edit.album !== undefined ||
        edit.album_artist !== undefined ||
        edit.genre !== undefined
      ) {
        out.push(edit);
      }
    }
    if (!out.length) return { edits: [], error: NO_CHANGES };
    return { edits: out, error: null };
  };

  const draft = buildDraft();
  const noChanges = draft.error === NO_CHANGES;
  const titleInvalid = !perTrack && singleDirty(init.title, title) && !title.value.trim();
  const artistInvalid =
    !perTrack && multiDirty(init.artist, artistCur) && !joinMultiValues(artistCur.tokens);
  const albumInvalid = singleDirty(init.album, album) && !album.value.trim();
  const albumArtistInvalid =
    singleDirty(init.album_artist, albumArtist) && !albumArtist.value.trim();
  const genreInvalid = multiDirty(init.genre, genreCur) && !joinMultiValues(genreCur.tokens);

  const fillFromFileName = () => {
    setConfirming(false);
    setError(null);
    if (!batch) {
      const parsed = parseFileName(tracks[0].path);
      setTitle({ value: parsed.title, mixed: false });
      setMultiInput((prev) => ({ ...prev, artist: "" }));
      if (parsed.artist !== null) {
        setArtist({ tokens: splitMultiValue(parsed.artist), mixed: false });
      }
      return;
    }
    setPerTrack(
      tracks.map((t) => {
        const parsed = parseFileName(t.path);
        return {
          id: t.id,
          fileName: fileNameOf(t.path),
          title: parsed.title,
          artist: parsed.artist ?? t.artist,
        };
      }),
    );
  };

  const resetToOriginal = () => {
    setTitle(init.title);
    setArtist(init.artist);
    setAlbum(init.album);
    setAlbumArtist(init.album_artist);
    setGenre(init.genre);
    setMultiInput({ artist: "", genre: "" });
    setPerTrack(null);
    setConfirming(false);
    setPendingEdits(null);
    setError(null);
  };

  const updateRow = (id: number, field: "title" | "artist", value: string) => {
    setPerTrack((prev) =>
      prev ? prev.map((r) => (r.id === id ? { ...r, [field]: value } : r)) : prev,
    );
  };

  const requestSave = () => {
    if (draft.error || unsupported.length) return;
    // 把多值输入框里尚未按 Enter 的内容一并提交
    if (multiInput.artist.trim()) {
      setArtist(artistCur);
    }
    if (multiInput.genre.trim()) {
      setGenre(genreCur);
    }
    setMultiInput({ artist: "", genre: "" });
    setPendingEdits(draft.edits);
    setConfirming(true);
    setError(null);
  };

  const doSave = async () => {
    if (!pendingEdits || saving) return;
    setSaving(true);
    setError(null);
    try {
      const res = await api.saveTrackTags(pendingEdits);
      setSaving(false);
      setConfirming(false);
      setResult(res);
      if (res.succeeded > 0) onSaved();
      if (res.failed === 0) {
        toast.success(`已更新 ${res.succeeded} 首曲目的标签`);
        onClose();
      } else {
        toast.warning(
          `成功 ${res.succeeded} 首已更新，失败 ${res.failed} 首保持原状`,
        );
      }
    } catch (e) {
      setSaving(false);
      setConfirming(false);
      setError(String(e));
      toast.error(`保存失败：${e}`);
    }
  };

  if (result && result.failed > 0) {
    return (
      <Dialog open onOpenChange={(open) => !open && onClose()}>
        <DialogContent className="sm:max-w-lg">
          <DialogHeader>
            <DialogTitle>标签写入结果</DialogTitle>
            <DialogDescription>
              部分成功：成功 {result.succeeded} 首已更新并同步曲库，失败 {result.failed}{" "}
              首保持原状（原文件与曲库记录均未改动）。
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-1.5">
            <ScrollArea className="max-h-64">
              <div className="space-y-1 pr-2">
                {result.items.map((item) => (
                  <div
                    key={item.id}
                    className="rounded border border-border/60 px-2 py-1 text-[11px]"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="min-w-0 truncate">{item.file_name}</span>
                      <span
                        className={cn(
                          "shrink-0",
                          item.status === "written"
                            ? "text-emerald-600 dark:text-emerald-400"
                            : "text-destructive",
                        )}
                      >
                        {item.status === "written"
                          ? "已更新"
                          : item.status === "unsupported"
                            ? "格式不支持"
                            : "失败"}
                      </span>
                    </div>
                    {item.status === "failed" && (
                      <div className="mt-0.5 text-destructive">{item.message}</div>
                    )}
                  </div>
                ))}
              </div>
            </ScrollArea>
          </div>
          <DialogFooter>
            <Button size="sm" onClick={onClose}>
              关闭
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    );
  }

  const pendingPaths = pendingEdits
    ? pendingEdits
        .map((e) => tracks.find((t) => t.id === e.id)?.path)
        .filter((p): p is string => !!p)
    : [];

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !saving) onClose();
      }}
    >
      <DialogContent className="max-h-[calc(100vh-2rem)] overflow-y-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>
            {tracks.length === 1 ? `编辑标签 · ${tracks[0].title}` : `编辑标签 · 已选 ${tracks.length} 首`}
          </DialogTitle>
          <DialogDescription>
            {batch
              ? "只应用你改动过的字段到全部选中曲目；未改动的字段保留各曲目原值，值不一致的字段显示「多个值」。"
              : "打开时已预填当前属性标签；保存会写入原音频文件并同步更新曲库。"}
          </DialogDescription>
        </DialogHeader>

        {unsupported.length > 0 && (
          <div className="flex gap-2 rounded-md border border-destructive/40 bg-destructive/5 p-2.5 text-[11px] leading-relaxed">
            <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-destructive" />
            <div className="min-w-0">
              <div className="font-medium text-destructive">
                选中曲目包含不支持写入标签的格式，已整批拒绝，不会修改任何文件：
              </div>
              <ul className="mt-1 list-inside list-disc text-destructive">
                {unsupported.map((name, i) => (
                  <li key={`${name}-${i}`} className="break-all">
                    {name}
                  </li>
                ))}
              </ul>
              <div className="mt-1 text-muted-foreground">
                支持写入的格式：MP3、FLAC、M4A、OGG（含同容器 .mp4/.oga）。
              </div>
            </div>
          </div>
        )}

        <div className="flex flex-wrap items-center gap-1.5">
          <Button size="xs" variant="outline" onClick={fillFromFileName} disabled={locked}>
            <FileText /> 从文件名填充
          </Button>
          <Button size="xs" variant="outline" onClick={resetToOriginal} disabled={locked}>
            <RotateCcw /> 还原为原值
          </Button>
          <span className="ml-auto text-[11px] text-muted-foreground">
            {batch ? `批量编辑 ${tracks.length} 首` : fileNameOf(tracks[0].path)}
          </span>
        </div>

        {perTrack && (
          <div className="space-y-1.5 rounded-md border bg-muted/20 p-2">
            <div className="flex items-center justify-between gap-2">
              <span className="text-[11px] text-muted-foreground">
                逐首填充预览：每首按自己的文件名解析，只填标题与艺术家（其余字段保持原值），可继续修改。
              </span>
              <Button
                size="xs"
                variant="ghost"
                onClick={() => setPerTrack(null)}
                disabled={locked}
              >
                取消逐首填充
              </Button>
            </div>
            <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)_minmax(0,1fr)] gap-1.5 px-1 text-[10px] text-muted-foreground">
              <span>文件名</span>
              <span>标题</span>
              <span>艺术家（多个用 / 分隔）</span>
            </div>
            <ScrollArea className="max-h-52">
              <div className="space-y-1 pr-2">
                {perTrack.map((row, i) => (
                  <div
                    key={row.id}
                    className="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)_minmax(0,1fr)] items-center gap-1.5"
                  >
                    <span className="truncate text-[11px] text-muted-foreground" title={row.fileName}>
                      {row.fileName}
                    </span>
                    <Input
                      aria-label={`第 ${i + 1} 首标题`}
                      value={row.title}
                      disabled={locked}
                      onChange={(e) => updateRow(row.id, "title", e.target.value)}
                      placeholder="标题"
                      className="h-7 text-xs"
                    />
                    <Input
                      aria-label={`第 ${i + 1} 首艺术家`}
                      value={row.artist}
                      disabled={locked}
                      onChange={(e) => updateRow(row.id, "artist", e.target.value)}
                      placeholder="艺术家"
                      className="h-7 text-xs"
                    />
                  </div>
                ))}
              </div>
            </ScrollArea>
          </div>
        )}

        <div className="grid grid-cols-[4.75rem_minmax(0,1fr)] items-start gap-x-2 gap-y-2.5">
          <span className="pt-1.5 text-xs text-muted-foreground">标题</span>
          <SingleField
            id="tag-edit-title"
            ariaLabel="标题"
            value={title}
            onChange={(value) => setTitle({ value, mixed: false })}
            suggestions={suggestions.titles}
            placeholder="曲目标题"
            disabled={locked || !!perTrack}
            invalid={titleInvalid}
          />
          <span className="pt-1.5 text-xs text-muted-foreground">艺术家</span>
          <MultiField
            ariaLabel="艺术家"
            value={artist}
            input={multiInput.artist}
            onInput={(value) => setMultiInput((p) => ({ ...p, artist: value }))}
            onCommit={setArtist}
            suggestions={suggestions.artists}
            disabled={locked || !!perTrack}
            invalid={artistInvalid}
          />
          <span className="pt-1.5 text-xs text-muted-foreground">专辑</span>
          <SingleField
            id="tag-edit-album"
            ariaLabel="专辑"
            value={album}
            onChange={(value) => setAlbum({ value, mixed: false })}
            suggestions={suggestions.albums}
            placeholder="专辑名"
            disabled={locked}
            invalid={albumInvalid}
          />
          <span className="pt-1.5 text-xs text-muted-foreground">专辑艺术家</span>
          <SingleField
            id="tag-edit-album-artist"
            ariaLabel="专辑艺术家"
            value={albumArtist}
            onChange={(value) => setAlbumArtist({ value, mixed: false })}
            suggestions={suggestions.albumArtists}
            placeholder="专辑艺术家"
            disabled={locked}
            invalid={albumArtistInvalid}
          />
          <span className="pt-1.5 text-xs text-muted-foreground">流派</span>
          <MultiField
            ariaLabel="流派"
            value={genre}
            input={multiInput.genre}
            onInput={(value) => setMultiInput((p) => ({ ...p, genre: value }))}
            onCommit={setGenre}
            suggestions={suggestions.genres}
            disabled={locked}
            invalid={genreInvalid}
          />
        </div>

        {error && (
          <div className="rounded-md border border-destructive/40 bg-destructive/5 px-2.5 py-2 text-[11px] leading-relaxed whitespace-pre-wrap text-destructive">
            {error}
          </div>
        )}

        {confirming && pendingEdits && (
          <div className="rounded-md border border-destructive/40 bg-destructive/5 px-2.5 py-2 text-[11px] leading-relaxed">
            将修改 <b>{pendingEdits.length}</b> 个音频文件（
            {formatExtensions(pendingPaths)}），把属性标签写入原文件并同步曲库。
            每首先写临时副本、读回校验后再替换原文件；失败的文件保持原状。此操作无法撤销。
          </div>
        )}

        <DialogFooter>
          {confirming && pendingEdits ? (
            <>
              <span className="mr-auto text-[11px] text-muted-foreground">
                取消不会写入任何文件
              </span>
              <Button
                variant="secondary"
                size="sm"
                onClick={() => setConfirming(false)}
                disabled={saving}
              >
                取消
              </Button>
              <Button size="sm" onClick={() => void doSave()} disabled={saving}>
                {saving && <Loader2 className="animate-spin" />}
                确认写入 {pendingEdits.length} 个文件
              </Button>
            </>
          ) : (
            <>
              <span
                className={cn(
                  "mr-auto text-[11px]",
                  draft.error && !noChanges ? "text-destructive" : "text-muted-foreground",
                )}
              >
                {unsupported.length
                  ? "包含不支持写入的格式，保存已停用"
                  : draft.error
                    ? draft.error
                    : `将修改 ${draft.edits.length} 个音频文件（${formatExtensions(
                        draft.edits
                          .map((e) => tracks.find((t) => t.id === e.id)?.path)
                          .filter((p): p is string => !!p),
                      )}）`}
              </span>
              <Button variant="secondary" size="sm" onClick={onClose} disabled={saving}>
                取消
              </Button>
              <Button
                size="sm"
                onClick={requestSave}
                disabled={!!draft.error || unsupported.length > 0 || locked}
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
