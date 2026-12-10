import { useCallback, useEffect, useState } from "react";
import { toast } from "sonner";
import { api, type PlaylistSummary } from "@/lib/api";

export function usePlaylists() {
  const [playlists, setPlaylists] = useState<PlaylistSummary[]>([]);

  const refresh = useCallback(async () => {
    setPlaylists(await api.listPlaylists());
  }, []);

  useEffect(() => {
    refresh().catch((e) => toast.error(`读取播放列表失败：${e}`));
  }, [refresh]);

  return { playlists, refresh };
}
