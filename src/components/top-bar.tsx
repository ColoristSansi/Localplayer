import { getCurrentWindow } from "@tauri-apps/api/window";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import type { ScanProgress } from "@/lib/api";
import { cn } from "@/lib/utils";
import {
  Disc3,
  ListMusic,
  ListPlus,
  Loader2,
  Minus,
  PictureInPicture2,
  Search,
  Settings,
  Square,
  Tags,
  UserRound,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";

export type NavKind = "tracks" | "albums" | "artists" | "genres" | "playlists";

interface TopBarProps {
  active: NavKind;
  onNavigate: (kind: NavKind) => void;
  query: string;
  onQueryChange: (q: string) => void;
  placeholder?: string;
  scanning: boolean;
  progress: ScanProgress | null;
  onOpenSettings: () => void;
  onOpenMini: () => void;
}

const items: { kind: NavKind; label: string; icon: typeof ListMusic }[] = [
  { kind: "tracks", label: "全部音乐", icon: ListMusic },
  { kind: "albums", label: "专辑", icon: Disc3 },
  { kind: "artists", label: "艺术家", icon: UserRound },
  { kind: "genres", label: "流派", icon: Tags },
  { kind: "playlists", label: "播放列表", icon: ListPlus },
];

export function TopBar({
  active,
  onNavigate,
  query,
  onQueryChange,
  placeholder = "搜索曲目、专辑、艺术家",
  scanning,
  progress,
  onOpenSettings,
  onOpenMini,
}: TopBarProps) {
  const win = getCurrentWindow();
  const [searchOpen, setSearchOpen] = useState(query.trim().length > 0);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (searchOpen) inputRef.current?.focus();
  }, [searchOpen]);

  // 有搜索内容时保持展开
  useEffect(() => {
    if (query.trim()) setSearchOpen(true);
  }, [query]);

  const drag = {
    "data-tauri-drag-region": true,
    onDoubleClick: () => win.toggleMaximize(),
  } as const;

  return (
    <div
      data-tauri-drag-region
      className="flex h-11 shrink-0 items-center gap-1 bg-background px-2 select-none"
    >
      <nav className="flex items-center gap-0.5 pl-1">
        {items.map(({ kind, label, icon: Icon }) => (
          <button
            key={kind}
            onClick={() => onNavigate(kind)}
            className={cn(
              "flex h-6 items-center gap-1.5 rounded-md px-2 text-xs font-medium transition-colors",
              active === kind
                ? "bg-accent text-accent-foreground"
                : "text-muted-foreground hover:bg-accent/60 hover:text-foreground",
            )}
          >
            <Icon className="size-3.5" />
            {label}
          </button>
        ))}
      </nav>

      {/* 窗口拖拽区：顶栏空白处 */}
      <div {...drag} className="h-full min-w-2 flex-1" />

      {scanning && (
        <span className="flex items-center gap-1 pr-1 text-[11px] text-muted-foreground">
          <Loader2 className="size-3 animate-spin" />
          {progress && progress.total > 0 ? `${progress.scanned}/${progress.total}` : "扫描中"}
        </span>
      )}

      <div
        className={cn(
          "flex h-full items-center overflow-hidden transition-[width] duration-200",
          searchOpen ? "w-60" : "w-0",
        )}
      >
        <div className="relative w-full px-1">
          <Search className="pointer-events-none absolute top-1/2 left-3 size-3.5 -translate-y-1/2 text-muted-foreground" />
          <Input
            ref={inputRef}
            value={query}
            onChange={(e) => onQueryChange(e.target.value)}
            onBlur={() => {
              if (!query.trim()) setSearchOpen(false);
            }}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                onQueryChange("");
                setSearchOpen(false);
                inputRef.current?.blur();
              }
            }}
            placeholder={placeholder}
            className="h-8 pl-7 text-xs"
          />
        </div>
      </div>
      {!searchOpen && (
        <Button
          variant="ghost"
          size="icon-sm"
          onClick={() => setSearchOpen(true)}
          aria-label="搜索"
        >
          <Search />
        </Button>
      )}

      <Button variant="ghost" size="icon-sm" onClick={onOpenSettings} aria-label="设置">
        <Settings />
      </Button>
      <Button
        variant="ghost"
        size="icon-sm"
        onClick={onOpenMini}
        aria-label="迷你播放器"
        title="迷你播放器"
      >
        <PictureInPicture2 />
      </Button>

      <div className="flex items-center gap-0.5 pr-0.5">
        <Button
          variant="ghost"
          size="icon-sm"
          onClick={() => win.minimize()}
          aria-label="最小化"
        >
          <Minus />
        </Button>
        <Button
          variant="ghost"
          size="icon-sm"
          onClick={() => win.toggleMaximize()}
          aria-label="最大化"
        >
          <Square />
        </Button>
        <Button
          variant="ghost"
          size="icon-sm"
          className="hover:text-destructive"
          onClick={() => win.close()}
          aria-label="关闭"
        >
          <X />
        </Button>
      </div>
    </div>
  );
}
