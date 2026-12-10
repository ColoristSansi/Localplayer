import { useEffect, useState } from "react";

/** 质感分项强度：颗粒噪点 / 封面光晕 / 浮层磨砂玻璃 各自独立 */
export type TextureLevel = "off" | "subtle" | "light" | "strong";
export type TextureKey = "grain" | "glow" | "glass";
export type TextureSettings = Record<TextureKey, TextureLevel>;

export const TEXTURE_LEVELS = [
  { id: "off", name: "关闭" },
  { id: "subtle", name: "极轻" },
  { id: "light", name: "轻" },
  { id: "strong", name: "明显" },
] as const;

export const TEXTURE_ITEMS = [
  { key: "grain", name: "噪点颗粒" },
  { key: "glow", name: "封面光晕" },
  { key: "glass", name: "磨砂玻璃" },
] as const;

const KEY = "localplayer.texture";

const GRAIN: Record<TextureLevel, number> = { off: 0, subtle: 0.02, light: 0.038, strong: 0.058 };
const GLOW: Record<TextureLevel, number> = { off: 0, subtle: 0.22, light: 0.32, strong: 0.42 };
const GLASS_BLUR: Record<TextureLevel, number> = { off: 0, subtle: 16, light: 24, strong: 32 };

const pickLevel = (v: unknown): TextureLevel =>
  v === "off" || v === "light" || v === "strong" ? v : "subtle";

function readTexture(): TextureSettings {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw && raw.startsWith("{")) {
      const parsed = JSON.parse(raw) as Partial<TextureSettings>;
      return {
        grain: pickLevel(parsed.grain),
        glow: pickLevel(parsed.glow),
        glass: pickLevel(parsed.glass),
      };
    }
    // 旧版单一档位迁移：同一档位扇入三项
    const legacy = pickLevel(raw);
    return { grain: legacy, glow: legacy, glass: legacy };
  } catch {
    return { grain: "subtle", glow: "subtle", glass: "subtle" };
  }
}

export function useTexture() {
  const [texture, setTexture] = useState<TextureSettings>(readTexture);

  useEffect(() => {
    const root = document.documentElement;
    root.style.setProperty("--grain-opacity", String(GRAIN[texture.grain]));
    root.style.setProperty("--glow-opacity", String(GLOW[texture.glow]));
    root.style.setProperty("--glass-blur", `${GLASS_BLUR[texture.glass]}px`);
    // 玻璃关闭时浮层恢复实底的 CSS 依据
    root.dataset.glass = texture.glass;
    localStorage.setItem(KEY, JSON.stringify(texture));
  }, [texture]);

  const setLevel = (key: TextureKey, level: TextureLevel) =>
    setTexture((t) => ({ ...t, [key]: level }));

  return { texture, setLevel };
}
