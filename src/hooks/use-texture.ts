import { useEffect, useState } from "react";

/** 质感强度：联动颗粒浓度、封面光晕亮度与浮层磨砂强度 */
export type TextureLevel = "off" | "subtle" | "light" | "strong";

export const TEXTURE_LEVELS = [
  { id: "off", name: "关闭" },
  { id: "subtle", name: "极轻" },
  { id: "light", name: "轻" },
  { id: "strong", name: "明显" },
] as const;

const KEY = "localplayer.texture";

export function useTexture() {
  const [texture, setTexture] = useState<TextureLevel>(() => {
    const v = localStorage.getItem(KEY);
    return v === "off" || v === "light" || v === "strong" ? v : "subtle";
  });

  useEffect(() => {
    document.documentElement.dataset.texture = texture;
    localStorage.setItem(KEY, texture);
  }, [texture]);

  return { texture, setTexture };
}
