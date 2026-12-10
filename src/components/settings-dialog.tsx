import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Slider } from "@/components/ui/slider";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { IconVolume, IconVolumeX } from "@/components/transport-icons";
import { COLOR_THEMES, type ColorThemeId } from "@/hooks/use-color-theme";
import { TEXTURE_LEVELS, type TextureLevel } from "@/hooks/use-texture";
import type { AppInfo, ScanProgress } from "@/lib/api";
import { TOKEN_KEYS, type CustomTheme, type TokenKey } from "@/lib/color";
import { cn } from "@/lib/utils";
import {
  ChevronRight,
  Dices,
  Folder,
  FolderPlus,
  RotateCcw,
  RotateCw,
  SlidersHorizontal,
  X,
} from "lucide-react";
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
  onTokenOverride: (mode: "dark" | "light", key: TokenKey, hex: string) => void;
  onTokenReset: (mode: "dark" | "light", key: TokenKey) => void;
  onModeReset: (mode: "dark" | "light") => void;
  texture: TextureLevel;
  onTextureChange: (level: TextureLevel) => void;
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
  volume: number;
  onVolumeChange: (v: number) => void;
  onToggleMute: () => void;
}

const themeOptions = [
  { value: "dark", label: "深色" },
  { value: "light", label: "浅色" },
  { value: "system", label: "跟随系统" },
] as const;

const SWATCH_INPUT =
  "size-4 cursor-pointer appearance-none rounded-sm border-0 bg-transparent p-0 [&::-webkit-color-swatch-wrapper]:p-0 [&::-webkit-color-swatch]:rounded-sm [&::-webkit-color-swatch]:border-0";

const folderName = (p: string) => p.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || p;

function Row({
  label,
  children,
  className,
}: {
  label: string;
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <div className={cn("flex min-h-10 items-center justify-between gap-3 py-1.5", className)}>
      <span className="shrink-0 text-xs font-semibold">{label}</span>
      <div className="flex min-w-0 items-center gap-1.5">{children}</div>
    </div>
  );
}

export function SettingsDialog({
  open,
  onOpenChange,
  colorTheme,
  onColorThemeChange,
  customTheme,
  onRandomTheme,
  onCustomBaseChange,
  onTokenOverride,
  onTokenReset,
  onModeReset,
  texture,
  onTextureChange,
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
  volume,
  onVolumeChange,
  onToggleMute,
}: SettingsDialogProps) {
  const { theme, setTheme, resolvedTheme } = useTheme();
  const [foldersOpen, setFoldersOpen] = useState(false);
  const [advancedOpen, setAdvancedOpen] = useState(false);

  const swatchOf = (id: string, swatch: { bg: string; card: string; brand: string }) =>
    id === "custom" && customTheme
      ? { bg: customTheme.dark.bg, card: customTheme.dark.card, brand: customTheme.dark.brand }
      : swatch;

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => {
        if (!o) setAdvancedOpen(false);
        onOpenChange(o);
      }}
    >
      <DialogContent className="max-w-md">
        <DialogHeader>
          <DialogTitle>设置</DialogTitle>
          <DialogDescription>外观、质感、缩放与曲库维护</DialogDescription>
        </DialogHeader>

        <div className="divide-y">
          <Row label="主题">
            <Select value={theme} onValueChange={setTheme}>
              <SelectTrigger size="sm" className="h-7 w-[128px] text-xs" aria-label="主题模式">
                <SelectValue />
              </SelectTrigger>
              <SelectContent align="end">
                {themeOptions.map((opt) => (
                  <SelectItem key={opt.value} value={opt.value} className="text-xs">
                    {opt.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </Row>

          <Row label="配色方案" className="py-1.5">
            <Select
              value={colorTheme}
              onValueChange={(v) =>
                v === "custom" && !customTheme ? onRandomTheme() : onColorThemeChange(v as ColorThemeId)
              }
            >
              <SelectTrigger size="sm" className="h-7 w-[136px] text-xs" aria-label="配色方案">
                <SelectValue />
              </SelectTrigger>
              <SelectContent align="end">
                {COLOR_THEMES.map((t) => {
                  const sw = swatchOf(t.id, t.swatch);
                  return (
                    <SelectItem key={t.id} value={t.id} className="text-xs">
                      <span className="flex items-center gap-1.5">
                        <span className="flex shrink-0 gap-0.5">
                          <i className="size-2 rounded-full border border-black/20" style={{ background: sw.bg }} />
                          <i className="size-2 rounded-full border border-black/20" style={{ background: sw.card }} />
                          <i className="size-2 rounded-full border border-black/20" style={{ background: sw.brand }} />
                        </span>
                        <span>{t.name}</span>
                      </span>
                    </SelectItem>
                  );
                })}
              </SelectContent>
            </Select>
            <Button
              size="icon-xs"
              variant="ghost"
              className="size-7"
              onClick={onRandomTheme}
              aria-label="随机配色"
              title="随机配色"
            >
              <Dices />
            </Button>
            <label
              className="flex size-7 cursor-pointer items-center justify-center rounded-md transition-colors hover:bg-accent/40"
              title="定制主色"
            >
              <input
                type="color"
                value={customTheme?.base ?? "#fbbf24"}
                onChange={(e) => onCustomBaseChange(e.target.value)}
                className={SWATCH_INPUT}
                aria-label="定制主色"
              />
            </label>
            <Button
              size="icon-xs"
              variant="ghost"
              className="size-7"
              onClick={() => setAdvancedOpen(true)}
              aria-label="高级配色"
              title="高级配色"
            >
              <SlidersHorizontal />
            </Button>
          </Row>

          <Row label="质感">
            <Select value={texture} onValueChange={(v) => onTextureChange(v as TextureLevel)}>
              <SelectTrigger size="sm" className="h-7 w-[128px] text-xs" aria-label="质感强度">
                <SelectValue />
              </SelectTrigger>
              <SelectContent align="end">
                {TEXTURE_LEVELS.map((opt) => (
                  <SelectItem key={opt.id} value={opt.id} className="text-xs">
                    {opt.name}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </Row>

          <Row label="界面缩放">
            <Button size="icon-xs" variant="outline" className="size-7" onClick={zoomOut} aria-label="缩小">
              −
            </Button>
            <span className="w-10 text-center text-xs tabular-nums">{Math.round(zoom * 100)}%</span>
            <Button size="icon-xs" variant="outline" className="size-7" onClick={zoomIn} aria-label="放大">
              +
            </Button>
            <Button size="xs" variant="ghost" onClick={zoomReset}>
              重置
            </Button>
          </Row>

          <Row label="音量">
            <Button
              size="icon-xs"
              variant="ghost"
              className="size-7"
              onClick={onToggleMute}
              aria-label={volume <= 0 ? "取消静音" : "静音"}
            >
              {volume <= 0 ? <IconVolumeX /> : <IconVolume />}
            </Button>
            <Slider
              className="w-32"
              value={[volume]}
              max={100}
              onValueChange={(v) => onVolumeChange(v[0])}
              aria-label="音量"
            />
            <span className="w-9 text-right text-xs tabular-nums">{volume}%</span>
          </Row>

          <div className="py-1.5">
            <div className="flex min-h-10 items-center justify-between gap-3">
              <span className="text-xs font-semibold">音乐文件夹</span>
              <button
                type="button"
                onClick={() => setFoldersOpen((v) => !v)}
                className="flex h-7 items-center gap-1 rounded-md px-2 text-xs text-muted-foreground transition-colors hover:bg-accent/40 hover:text-foreground"
                aria-expanded={foldersOpen}
              >
                {folders.length} 个
                <ChevronRight className={cn("size-3.5 transition-transform", foldersOpen && "rotate-90")} />
              </button>
            </div>
            {foldersOpen && (
              <div className="mt-1 space-y-1">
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
                        <span className="min-w-0 flex-1 truncate text-left text-xs">{folderName(f)}</span>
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
                <div className="mt-2 flex items-center gap-2">
                  <Button size="sm" variant="secondary" className="text-xs" onClick={onPickFolder}>
                    <FolderPlus /> 添加文件夹
                  </Button>
                  <Button size="sm" variant="outline" className="text-xs" onClick={onRescan} disabled={scanning}>
                    <RotateCw className={scanning ? "animate-spin" : ""} />
                    {scanning
                      ? progress && progress.total > 0
                        ? `扫描中 ${progress.scanned}/${progress.total}`
                        : "扫描中…"
                      : "重新扫描全部"}
                  </Button>
                </div>
              </div>
            )}
          </div>

          <div className="space-y-0.5 pt-3">
            <p className="text-[11px] text-muted-foreground">
              Localplayer v{info?.version ?? "…"} · 本地音乐播放器，全程离线
            </p>
            <button
              className="max-w-full truncate text-left text-[10px] text-muted-foreground hover:text-foreground hover:underline"
              onClick={onRevealDataDir}
            >
              数据目录：{info?.data_dir ?? "…"}
            </button>
          </div>
        </div>
      </DialogContent>

      <Dialog open={advancedOpen} onOpenChange={setAdvancedOpen}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>自定义配色 · 高级</DialogTitle>
            <DialogDescription>
              逐项微调深浅两套色板，未修改项跟随主色 {customTheme?.base ?? "—"} 推导
            </DialogDescription>
          </DialogHeader>
          {customTheme ? (
            <Tabs defaultValue={resolvedTheme === "light" ? "light" : "dark"}>
              <TabsList className="w-full">
                <TabsTrigger value="dark" className="text-xs">
                  深色
                </TabsTrigger>
                <TabsTrigger value="light" className="text-xs">
                  浅色
                </TabsTrigger>
              </TabsList>
              {(["dark", "light"] as const).map((mode) => (
                <TabsContent key={mode} value={mode} className="mt-2">
                  <div className="grid grid-cols-2 gap-1.5">
                    {TOKEN_KEYS.map(([key, label]) => {
                      const overridden = customTheme.overrides[mode].includes(key);
                      return (
                        <div
                          key={key}
                          className="flex items-center justify-between gap-2 rounded-md border px-2 py-1"
                        >
                          <span className="truncate text-[11px] text-muted-foreground">{label}</span>
                          <span className="flex shrink-0 items-center gap-1">
                            {overridden && (
                              <button
                                type="button"
                                onClick={() => onTokenReset(mode, key)}
                                className="text-muted-foreground transition-colors hover:text-foreground"
                                aria-label={`恢复${label}推导值`}
                                title="恢复主色推导值"
                              >
                                <RotateCcw className="size-3" />
                              </button>
                            )}
                            <input
                              type="color"
                              value={customTheme[mode][key]}
                              onChange={(e) => onTokenOverride(mode, key, e.target.value)}
                              className={SWATCH_INPUT}
                              aria-label={label}
                            />
                          </span>
                        </div>
                      );
                    })}
                  </div>
                  <div className="mt-2 flex justify-end">
                    <Button size="xs" variant="outline" onClick={() => onModeReset(mode)}>
                      恢复主色推导
                    </Button>
                  </div>
                </TabsContent>
              ))}
            </Tabs>
          ) : (
            <p className="text-xs text-muted-foreground">
              先生成一套自定义配色（随机或选择主色）后再编辑。
            </p>
          )}
        </DialogContent>
      </Dialog>
    </Dialog>
  );
}
