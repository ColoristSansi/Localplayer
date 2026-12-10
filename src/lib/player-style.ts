export type PlayerStyle = "flat" | "card" | "rail";

export const PLAYER_STYLES = [
  { id: "flat", name: "平铺" },
  { id: "card", name: "播放区卡片" },
  { id: "rail", name: "左列卡片" },
] as const;

const KEY = "localplayer.playerStyle";

export function readPlayerStyle(): PlayerStyle {
  const v = localStorage.getItem(KEY);
  return v === "card" || v === "rail" ? v : "flat";
}

export function savePlayerStyle(style: PlayerStyle) {
  localStorage.setItem(KEY, style);
}
