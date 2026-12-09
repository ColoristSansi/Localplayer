import { useCallback, useEffect, useState } from "react";
import { toast } from "sonner";
import { api, type PlayerSnapshot, type RepeatMode, type Track } from "@/lib/api";

export function usePlayer() {
  const [snap, setSnap] = useState<PlayerSnapshot | null>(null);

  const refresh = useCallback(async () => {
    try {
      setSnap(await api.state());
    } catch {
      /* 应用退出中，忽略 */
    }
  }, []);

  useEffect(() => {
    refresh();
    const timer = setInterval(refresh, 300);
    return () => clearInterval(timer);
  }, [refresh]);

  const ids = (tracks: Track[]) => tracks.map((t) => t.id);
  const guard = (p: Promise<void>) => p.catch((e) => toast.error(String(e)));

  return {
    snap,
    refresh,
    playList: async (tracks: Track[], start: number) => {
      await api.playQueue(ids(tracks), start);
      refresh();
    },
    playShuffled: async (tracks: Track[]) => {
      await api.playShuffled(ids(tracks));
      refresh();
    },
    enqueue: async (tracks: Track[]) => {
      await api.enqueue(ids(tracks));
      refresh();
    },
    toggle: async () => {
      await guard(api.toggle());
      refresh();
    },
    next: async () => {
      await guard(api.next());
      refresh();
    },
    prev: async () => {
      await guard(api.prev());
      refresh();
    },
    seek: async (ms: number) => {
      await guard(api.seek(ms));
      refresh();
    },
    setVolume: async (v: number) => {
      await guard(api.setVolume(v));
    },
    setRepeat: async (mode: RepeatMode) => {
      await guard(api.setRepeat(mode));
      refresh();
    },
    setShuffle: async (on: boolean) => {
      await guard(api.setShuffle(on));
      refresh();
    },
    queueRemove: async (index: number) => {
      await guard(api.queueRemove(index));
      refresh();
    },
    queueJump: async (index: number) => {
      await guard(api.queueJump(index));
      refresh();
    },
    queueClear: async () => {
      await guard(api.queueClear());
      refresh();
    },
  };
}

export type Player = ReturnType<typeof usePlayer>;
