import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { api, type ScanProgress, type ScanSummary, type Track } from "@/lib/api";

export function useLibrary() {
  const [tracks, setTracks] = useState<Track[]>([]);
  const [folders, setFolders] = useState<string[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [progress, setProgress] = useState<ScanProgress | null>(null);
  const scanningRef = useRef(false);

  const refresh = useCallback(async () => {
    const [t, f] = await Promise.all([api.listTracks(), api.listFolders()]);
    setTracks(t);
    setFolders(f);
    setLoaded(true);
  }, []);

  useEffect(() => {
    refresh().catch((e) => toast.error(`读取曲库失败：${e}`));
    api.isScanning().then((s) => {
      scanningRef.current = s;
      setScanning(s);
    });

    // 轮询扫描状态：兜底启动期错过的事件，状态翻转时刷新曲库
    const timer = setInterval(async () => {
      try {
        const s = await api.isScanning();
        if (scanningRef.current && !s) {
          setScanning(false);
          setProgress(null);
          refresh();
        } else if (s && !scanningRef.current) {
          setScanning(true);
        }
        scanningRef.current = s;
      } catch {
        /* 应用退出中，忽略 */
      }
    }, 1000);

    const unlisteners: Array<() => void> = [];
    (async () => {
      unlisteners.push(
        await listen<ScanProgress>("scan:progress", (e) => {
          setScanning(true);
          setProgress(e.payload);
        }),
      );
      unlisteners.push(
        await listen<ScanSummary & { error?: string }>("scan:done", (e) => {
          setScanning(false);
          setProgress(null);
          refresh();
          const p = e.payload;
          if ("error" in p && p.error) {
            toast.error(`扫描失败：${p.error}`);
          } else {
            const notes: string[] = [];
            if (p.skipped) notes.push(`${p.skipped} 个 Opus 文件已跳过`);
            if (p.errors.length) notes.push(`${p.errors.length} 个文件解析失败，已跳过`);
            toast.success(
              `扫描完成：新增 ${p.added}，更新 ${p.updated}，移除 ${p.removed}`,
              { description: notes.length ? notes.join("；") : undefined },
            );
          }
        }),
      );
      unlisteners.push(await listen("library:changed", () => refresh()));
    })();

    return () => {
      clearInterval(timer);
      unlisteners.forEach((u) => u());
    };
  }, [refresh]);

  return { tracks, folders, loaded, scanning, progress, refresh };
}
