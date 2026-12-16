// 迷你播放窗口的独立轻量入口：不挂载完整 App / 曲库 / 对话框，只复用播放快照与播放命令。
// 默认显示封面与标题/艺术家；悬停时歌曲信息渐隐、上一首/播放暂停/下一首在信息区内渐显；
// 右侧固定「关闭」按钮始终可见（关闭即回主窗口）。
import { Cover } from "@/components/cover";
import {
  IconPause,
  IconPlay,
  IconSkipBack,
  IconSkipForward,
} from "@/components/transport-icons";
import { Button } from "@/components/ui/button";
import { Toaster } from "@/components/ui/sonner";
import { useColorTheme } from "@/hooks/use-color-theme";
import { useMotionPreference } from "@/hooks/use-motion";
import { usePlayer } from "@/hooks/use-player";
import { api, initAppInfo } from "@/lib/api";
import { cn } from "@/lib/utils";
import { X } from "lucide-react";
import { useTheme } from "next-themes";
import { useEffect, useState } from "react";

const drag = { "data-tauri-drag-region": true } as const;

export function MiniPlayer() {
  const player = usePlayer();
  useColorTheme();
  const { reduced } = useMotionPreference();
  const { setTheme } = useTheme();
  const [ready, setReady] = useState(false);

  // 封面地址依赖 get_app_info 提供的封面目录
  useEffect(() => {
    initAppInfo()
      .catch(() => {})
      .finally(() => setReady(true));
  }, []);

  // 主窗口与迷你窗不同时显示，主题在另一窗口里改动后通过 storage 事件同步过来
  useEffect(() => {
    const onStorage = (e: StorageEvent) => {
      if (e.key === "theme" && e.newValue) setTheme(e.newValue);
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, [setTheme]);

  const snap = player.snap;
  const current = snap?.current ?? null;
  const playing = snap?.playing ?? false;
  const hasQueue = (snap?.queue.length ?? 0) > 0;

  const returnToMain = () => {
    api.closeMini().catch(() => {});
  };

  if (!ready) {
    return (
      <div
        {...drag}
        className="h-screen w-screen border border-border bg-background"
        aria-hidden
      />
    );
  }

  return (
    <div
      {...drag}
      className="group relative flex h-screen w-screen items-center gap-2 overflow-hidden border border-border bg-background px-2.5 py-1.5 text-foreground select-none"
    >
      {/* 左侧封面 + 中间信息区（悬停交叉淡变）+ 右侧固定关闭按钮 */}
      <div {...drag} className="shrink-0">
        <Cover
          cover={current?.cover ?? null}
          name={current?.title ?? "Localplayer"}
          className="pointer-events-none size-[46px] rounded-md border border-border/60 bg-muted"
        />
      </div>

      {/* 信息区（标题 + 艺术家 / 悬停播放三键）：相对定位，两层交叉淡变，垂直居中 */}
      <div className="relative h-9 min-w-0 flex-1">
        <div
          {...drag}
          className={cn(
            "flex h-full min-w-0 flex-col justify-center text-center",
            reduced
              ? "transition-none"
              : "transition-opacity duration-150 ease-out group-hover:opacity-0",
          )}
        >
          <div {...drag} className="truncate text-[13px] leading-tight font-medium">
            {current?.title ?? "未在播放"}
          </div>
          <div
            {...drag}
            className="mt-0.5 truncate text-[10px] leading-tight text-muted-foreground"
          >
            {current?.artist ?? "在曲库中选择曲目"}
          </div>
        </div>

        {/* 悬停控件层：与信息文字交叉淡变；整体 pointer-events-none，仅悬停时按钮可点，空白区仍可拖动 */}
        <div
          className={cn(
            "pointer-events-none invisible absolute inset-0 z-10 flex items-center justify-center opacity-0 group-hover:visible group-hover:opacity-100",
            reduced ? "transition-none" : "transition-[opacity,visibility] duration-150 ease-out",
          )}
        >
          <div className="pointer-events-none flex items-center gap-1.5">
            <Button
              variant="ghost"
              size="icon-sm"
              className="pointer-events-none group-hover:pointer-events-auto"
              onClick={player.prev}
              aria-label="上一首"
              title="上一首"
            >
              <IconSkipBack />
            </Button>
            <Button
              size="icon"
              className="pointer-events-none size-7 rounded-full transition-[scale,background-color,color] duration-[120ms] ease-out group-hover:pointer-events-auto active:scale-[0.94]"
              onClick={player.toggle}
              disabled={!hasQueue}
              aria-label={playing ? "暂停" : "播放"}
              title={playing ? "暂停" : "播放"}
            >
              {playing ? <IconPause className="size-3.5" /> : <IconPlay className="size-3.5" />}
            </Button>
            <Button
              variant="ghost"
              size="icon-sm"
              className="pointer-events-none group-hover:pointer-events-auto"
              onClick={player.next}
              aria-label="下一首"
              title="下一首"
            >
              <IconSkipForward />
            </Button>
          </div>
        </div>
      </div>

      {/* 固定关闭按钮：始终可见，不随悬停淡入淡出；关闭迷你窗即回主窗口（播放继续） */}
      <Button
        variant="ghost"
        size="icon-xs"
        className="shrink-0 hover:text-destructive"
        onClick={returnToMain}
        aria-label="关闭"
        title="关闭"
      >
        <X />
      </Button>

      <Toaster position="bottom-right" />
    </div>
  );
}
