import { StrictMode, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ThemeProvider } from "next-themes";
import { Toaster } from "@/components/ui/sonner";
import { TooltipProvider } from "@/components/ui/tooltip";
import { MotionProvider } from "@/hooks/use-motion";
import "./index.css";

// 动态加载前先铺好窗口底色，避免分块加载瞬间白屏闪烁
document.documentElement.style.backgroundColor = "var(--background)";

const root = createRoot(document.getElementById("root")!);

function mount(node: ReactNode) {
  root.render(
    <StrictMode>
      <ThemeProvider attribute="class" defaultTheme="dark" enableSystem disableTransitionOnChange>
        {node}
      </ThemeProvider>
    </StrictMode>,
  );
}

function isMiniWindow(): boolean {
  try {
    return getCurrentWindow().label === "mini";
  } catch {
    return false;
  }
}

// 两个窗口共用同一进程与入口：按窗口 label 分别加载完整主界面或迷你播放器的独立分块
if (isMiniWindow()) {
  void import("./mini").then(({ MiniPlayer }) =>
    mount(
      <MotionProvider>
        <MiniPlayer />
      </MotionProvider>,
    ),
  );
} else {
  void import("./App").then(({ default: App }) =>
    mount(
      <MotionProvider>
        <TooltipProvider delayDuration={300}>
          <App />
          <Toaster position="bottom-right" />
        </TooltipProvider>
      </MotionProvider>,
    ),
  );
}
