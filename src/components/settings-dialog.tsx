import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { COLOR_THEMES, type ColorThemeId } from "@/hooks/use-color-theme";
import type { AppInfo, ScanProgress } from "@/lib/api";
import type { CustomTheme } from "@/lib/color";
import { PLAYER_STYLES, type PlayerStyle } from "@/lib/player-style";
import { cn } from "@/lib/utils";
import { ChevronRight, Dices, Folder, FolderPlus, RotateCw, X } from "lucide-react";
import { useTheme } from "next-themes";
import { useState } from "react";

interface SettingsDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  colorTheme: ColorThemeId;
  onColorThemeChange: (id: ColorThemeId) => void;
  customTheme: CustomTheme | null;
  onRandomTheme: () => void;
  onCustomBaseChange: (hex: string) => void;
  playerStyle: PlayerStyle;
  onPlayerStyleChange: (style: PlayerStyle) => void;
  info: AppInfo | null;
  folders: string[];
  folderCounts: Record<string, number>;
  scanning: boolean;
  progress: ScanProgress | null;
  onPickFolder: () => void;
  onRemoveFolder: (path: string) => void;
  onRescan: () => void;
  onRevealDataDir: () => void;
  zoom: number;
  zoomIn: () => void;
  zoomOut: () => void;
  zoomReset: () => void;
}

const themeOptions = [
  { value: "dark", label: "深色" },
  { value: "light", label: "浅色" },
  { value: "system", label: "跟随系统" },
] as const;

const folderName = (p: string) => p.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || p;

export function SettingsDialog({
  open,
  onOpenChange,
  colorTheme,
  onColorThemeChange,
  customTheme,
  onRandomTheme,
  onCustomBaseChange,
  playerStyle,
  onPlayerStyleChange,
  info,
  folders,
  folderCounts,
  scanning,
  progress,
  onPickFolder,
  onRemoveFolder,
  onRescan,
  onRevealDataDir,
  zoom,
  zoomIn,
  zoomOut,
  zoomReset,
}: SettingsDialogProps) {
  const { theme, setTheme } = useTheme();
  const [foldersOpen, setFoldersOpen] = useState(false);

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-xl">
        <DialogHeader>
          <DialogTitle>设置</DialogTitle>
          <DialogDescription>主题、音乐文件夹与曲库维护</DialogDescription>
        </DialogHeader>

        <div className="space-y-6">
          <section>
            <h3 className="mb-2 text-xs font-semibold">主题</h3>
            <div className="flex gap-2">
              {themeOptions.map((opt) => (
                <Button
                  key={opt.value}
                  size="sm"
                  className="text-xs"
                  variant={theme === opt.value ? "secondary" : "outline"}
                  onClick={() => setTheme(opt.value)}
                >
                  {opt.label}
                </Button>
              ))}
            </div>
          </section>

          <section>
            <h3 className="mb-2 text-xs font-semibold">配色方案</h3>
            <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
              {COLOR_THEMES.map((t) => {
                const sw =
                  t.id === "custom" && customTheme
                    ? {
                        bg: customTheme.dark.bg,
                        card: customTheme.dark.card,
                        brand: customTheme.dark.brand,
                      }
                    : t.swatch;
                return (
                  <button
                    key={t.id}
                    type="button"
                    aria-pressed={colorTheme === t.id}
                    onClick={() =>
                      t.id === "custom" && !customTheme
                        ? onRandomTheme()
                        : onColorThemeChange(t.id)
                    }
                    className={cn(
                      "flex items-center gap-2 rounded-md border px-2.5 py-2 text-left transition-colors",
                      colorTheme === t.id
                        ? "border-ring bg-accent/60"
                        : "border-border hover:bg-accent/40",
                    )}
                  >
                    <span className="flex shrink-0 gap-0.5">
                      <i className="size-2.5 rounded-full border border-black/20" style={{ background: sw.bg }} />
                      <i className="size-2.5 rounded-full border border-black/20" style={{ background: sw.card }} />
                      <i className="size-2.5 rounded-full border border-black/20" style={{ background: sw.brand }} />
                    </span>
                    <span className="truncate text-xs">{t.name}</span>
                  </button>
                );
              })}
            </div>
            <div className="mt-2 flex items-center gap-2">
              <Button size="xs" variant="outline" onClick={onRandomTheme}>
                <Dices /> 随机
              </Button>
              <label className="flex h-6 cursor-pointer items-center gap-1.5 rounded-md border px-2 text-xs text-muted-foreground transition-colors hover:bg-accent/40">
                <input
                  type="color"
                  value={customTheme?.base ?? "#fbbf24"}
                  onChange={(e) => onCustomBaseChange(e.target.value)}
                  className="size-3.5 cursor-pointer appearance-none rounded-sm border-0 bg-transparent p-0 [&::-webkit-color-swatch-wrapper]:p-0 [&::-webkit-color-swatch]:rounded-sm [&::-webkit-color-swatch]:border-0"
                  aria-label="定制主色"
                />
                定制主色
              </label>
            </div>
          </section>

          <section>
            <h3 className="mb-2 text-xs font-semibold">播放区样式</h3>
            <div className="flex gap-2">
              {PLAYER_STYLES.map((opt) => (
                <Button
                  key={opt.id}
                  size="sm"
                  className="text-xs"
                  variant={playerStyle === opt.id ? "secondary" : "outline"}
                  onClick={() => onPlayerStyleChange(opt.id)}
                >
                  {opt.name}
                </Button>
              ))}
            </div>
          </section>

          <section>
            <h3 className="mb-2 text-xs font-semibold">界面缩放</h3>
            <div className="flex items-center gap-2">
              <Button size="xs" variant="outline" onClick={zoomOut} aria-label="缩小">
                −
              </Button>
              <span className="w-12 text-center text-xs tabular-nums">
                {Math.round(zoom * 100)}%
              </span>
              <Button size="xs" variant="outline" onClick={zoomIn} aria-label="放大">
                +
              </Button>
              <Button size="xs" variant="ghost" onClick={zoomReset}>
                重置
              </Button>
              <span className="text-[10px] text-muted-foreground">Ctrl + / − / 0</span>
            </div>
          </section>

          <section>
            <button
              type="button"
              onClick={() => setFoldersOpen((v) => !v)}
              className="mb-2 flex items-center gap-1 text-xs font-semibold transition-colors hover:text-muted-foreground"
              aria-expanded={foldersOpen}
            >
              <ChevronRight
                className={cn("size-3.5 transition-transform", foldersOpen && "rotate-90")}
              />
              音乐文件夹 · {folders.length} 个
            </button>
            {foldersOpen && (
              <div className="space-y-1">
                {folders.length === 0 && (
                  <p className="text-xs text-muted-foreground">尚未添加音乐文件夹</p>
                )}
                {folders.map((f) => (
                  <div
                    key={f}
                    className="group flex items-center gap-2 rounded-md bg-muted/60 px-3 py-1.5"
                  >
                    <Folder className="size-3.5 shrink-0 text-muted-foreground" />
                    <Tooltip>
                      <TooltipTrigger asChild>
                        <span className="min-w-0 flex-1 truncate text-left text-xs">
                          {folderName(f)}
                        </span>
                      </TooltipTrigger>
                      <TooltipContent side="top" className="max-w-md break-all">
                        {f}
                      </TooltipContent>
                    </Tooltip>
                    <span className="shrink-0 text-[10px] tabular-nums text-muted-foreground">
                      {folderCounts[f] ?? 0} 首
                    </span>
                    <Button
                      variant="ghost"
                      size="icon-xs"
                      className="opacity-0 group-hover:opacity-100"
                      onClick={() => onRemoveFolder(f)}
                      aria-label="移除文件夹"
                    >
                      <X />
                    </Button>
                  </div>
                ))}
              </div>
            )}
            <div className="mt-3 flex items-center gap-2">
              <Button size="sm" variant="secondary" className="text-xs" onClick={onPickFolder}>
                <FolderPlus /> 添加文件夹
              </Button>
              <Button
                size="sm"
                variant="outline"
                className="text-xs"
                onClick={onRescan}
                disabled={scanning}
              >
                <RotateCw className={scanning ? "animate-spin" : ""} />
                {scanning
                  ? progress && progress.total > 0
                    ? `扫描中 ${progress.scanned}/${progress.total}`
                    : "扫描中…"
                  : "重新扫描全部"}
              </Button>
            </div>
          </section>

          <section className="space-y-1 border-t pt-4">
            <h3 className="text-xs font-semibold">关于</h3>
            <p className="text-[11px] text-muted-foreground">
              Localplayer v{info?.version ?? "…"} · 本地音乐播放器，全程离线
            </p>
            <button
              className="max-w-full truncate text-left text-[10px] text-muted-foreground hover:text-foreground hover:underline"
              onClick={onRevealDataDir}
            >
              数据目录：{info?.data_dir ?? "…"}
            </button>
          </section>
        </div>
      </DialogContent>
    </Dialog>
  );
}
