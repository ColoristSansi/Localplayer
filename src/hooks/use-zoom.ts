import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useCallback, useEffect, useRef, useState } from "react";
import { toast } from "sonner";

const ZOOM_LEVELS = [0.8, 0.9, 1, 1.1, 1.25, 1.5];
const STORAGE_KEY = "localplayer.zoom";

function readStored(): number {
  const raw = Number(localStorage.getItem(STORAGE_KEY));
  return ZOOM_LEVELS.includes(raw) ? raw : 1;
}

function apply(level: number) {
  getCurrentWebview().setZoom(level).catch(() => {});
}

export function useZoom() {
  const [zoom, setZoom] = useState(readStored);
  const zoomRef = useRef(zoom);
  zoomRef.current = zoom;

  useEffect(() => {
    apply(zoomRef.current);
  }, []);

  const commit = useCallback((level: number) => {
    zoomRef.current = level;
    setZoom(level);
    localStorage.setItem(STORAGE_KEY, String(level));
    apply(level);
    toast(`${Math.round(level * 100)}%`, { id: "zoom", duration: 900 });
  }, []);

  const zoomIn = useCallback(() => {
    const idx = ZOOM_LEVELS.indexOf(zoomRef.current);
    commit(ZOOM_LEVELS[Math.min(ZOOM_LEVELS.length - 1, idx + 1)]);
  }, [commit]);

  const zoomOut = useCallback(() => {
    const idx = ZOOM_LEVELS.indexOf(zoomRef.current);
    commit(ZOOM_LEVELS[Math.max(0, idx - 1)]);
  }, [commit]);

  const zoomReset = useCallback(() => commit(1), [commit]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey)) return;
      if (e.key === "=" || e.key === "+") {
        e.preventDefault();
        zoomIn();
      } else if (e.key === "-" || e.key === "_") {
        e.preventDefault();
        zoomOut();
      } else if (e.key === "0") {
        e.preventDefault();
        zoomReset();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [zoomIn, zoomOut, zoomReset]);

  return { zoom, zoomIn, zoomOut, zoomReset };
}
