import { useEffect, useState } from "react";
import { customThemeCss, deriveTheme, randomBaseHex, type CustomTheme } from "@/lib/color";

/** 配色方案注册表（swatch 取深色模式主色，仅用于设置里的色板预览） */
export const COLOR_THEMES = [
  { id: "classic", name: "经典灰阶", swatch: { bg: "#060606", card: "#181818", brand: "#fbbf24" } },
  { id: "warm", name: "暖灰琥珀", swatch: { bg: "#121110", card: "#1a1816", brand: "#eba53a" } },
  { id: "cool", name: "冷蓝石墨翠", swatch: { bg: "#12161b", card: "#1a1f25", brand: "#34d399" } },
  { id: "oled", name: "纯黑罗兰", swatch: { bg: "#000000", card: "#0b0812", brand: "#a78bfa" } },
  { id: "navy", name: "墨蓝天青", swatch: { bg: "#0a0e14", card: "#101722", brand: "#38bdf8" } },
  { id: "coffee", name: "深烘咖啡", swatch: { bg: "#16110e", card: "#1e1813", brand: "#f08a3c" } },
  { id: "dusk", name: "雾紫薰衣草", swatch: { bg: "#151219", card: "#1d1925", brand: "#c4b5fd" } },
  { id: "custom", name: "自定义", swatch: { bg: "#0b0b0b", card: "#161616", brand: "#fbbf24" } },
] as const;

export type ColorThemeId = (typeof COLOR_THEMES)[number]["id"];

const THEME_KEY = "localplayer.colorTheme";
const CUSTOM_KEY = "localplayer.customTheme";
const STYLE_ID = "custom-theme-vars";

function readCustom(): CustomTheme | null {
  try {
    const raw = localStorage.getItem(CUSTOM_KEY);
    return raw ? (JSON.parse(raw) as CustomTheme) : null;
  } catch {
    return null;
  }
}

export function useColorTheme() {
  const [colorTheme, setColorTheme] = useState<ColorThemeId>(() => {
    const saved = localStorage.getItem(THEME_KEY);
    return COLOR_THEMES.some((t) => t.id === saved) ? (saved as ColorThemeId) : "classic";
  });
  const [custom, setCustom] = useState<CustomTheme | null>(readCustom);

  useEffect(() => {
    document.documentElement.dataset.theme = colorTheme;
    localStorage.setItem(THEME_KEY, colorTheme);
    const old = document.getElementById(STYLE_ID);
    if (colorTheme === "custom" && custom) {
      const style = old ?? document.createElement("style");
      if (!old) {
        style.id = STYLE_ID;
        document.head.appendChild(style);
      }
      style.textContent = customThemeCss(custom);
    } else if (old) {
      old.remove();
    }
  }, [colorTheme, custom]);

  const applyCustom = (theme: CustomTheme) => {
    setCustom(theme);
    localStorage.setItem(CUSTOM_KEY, JSON.stringify(theme));
    setColorTheme("custom");
  };
  const randomize = () => applyCustom(deriveTheme(randomBaseHex()));
  const setBase = (hex: string) => applyCustom(deriveTheme(hex));

  return { colorTheme, setColorTheme, custom, randomize, setBase };
}
