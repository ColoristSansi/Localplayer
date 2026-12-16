import { useEffect, useState } from "react";
import { customThemeCss, deriveTheme, randomBaseHex, type CustomTheme, type TokenKey } from "@/lib/color";

/** 配色方案注册表（swatch 取深色模式主色，仅用于设置里的色板预览） */
export const COLOR_THEMES = [
  { id: "classic", name: "经典灰阶", swatch: { bg: "#060606", card: "#181818", brand: "#fbbf24" } },
  { id: "warm", name: "暖灰琥珀", swatch: { bg: "#121110", card: "#1a1816", brand: "#eba53a" } },
  { id: "cool", name: "冷蓝石墨翠", swatch: { bg: "#12161b", card: "#1a1f25", brand: "#34d399" } },
  { id: "oled", name: "纯黑罗兰", swatch: { bg: "#000000", card: "#0b0812", brand: "#a78bfa" } },
  { id: "navy", name: "墨蓝天青", swatch: { bg: "#0a0e14", card: "#101722", brand: "#38bdf8" } },
  { id: "coffee", name: "深烘咖啡", swatch: { bg: "#16110e", card: "#1e1813", brand: "#f08a3c" } },
  { id: "dusk", name: "雾紫薰衣草", swatch: { bg: "#151219", card: "#1d1925", brand: "#c4b5fd" } },
  { id: "velvet", name: "丝绒巧克力", swatch: { bg: "#0d060f", card: "#1e2824", brand: "#d2914e" } },
  { id: "storm", name: "暗红风暴", swatch: { bg: "#1c1515", card: "#241c1c", brand: "#d9554a" } },
  { id: "custom", name: "自定义", swatch: { bg: "#0b0b0b", card: "#161616", brand: "#fbbf24" } },
] as const;

export type ColorThemeId = (typeof COLOR_THEMES)[number]["id"];

const THEME_KEY = "localplayer.colorTheme";
const CUSTOM_KEY = "localplayer.customTheme";
const STYLE_ID = "custom-theme-vars";

function readCustom(): CustomTheme | null {
  try {
    const raw = localStorage.getItem(CUSTOM_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as CustomTheme;
    return { ...parsed, overrides: parsed.overrides ?? { dark: [], light: [] } };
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

  // 主窗口与迷你窗口共享 localStorage：另一窗口改动配色时同步过来
  useEffect(() => {
    const onStorage = (e: StorageEvent) => {
      if (e.key === THEME_KEY) {
        const saved = localStorage.getItem(THEME_KEY);
        setColorTheme(
          COLOR_THEMES.some((t) => t.id === saved) ? (saved as ColorThemeId) : "classic",
        );
      } else if (e.key === CUSTOM_KEY) {
        setCustom(readCustom());
      }
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, []);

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

  /** 单项覆盖：改过的高亮标记，未改项继续跟随主色推导 */
  const overrideToken = (mode: "dark" | "light", key: TokenKey, hex: string) => {
    if (!custom) return;
    applyCustom({
      ...custom,
      [mode]: { ...custom[mode], [key]: hex },
      overrides: {
        ...custom.overrides,
        [mode]: custom.overrides[mode].includes(key)
          ? custom.overrides[mode]
          : [...custom.overrides[mode], key],
      },
    });
  };

  const resetToken = (mode: "dark" | "light", key: TokenKey) => {
    if (!custom) return;
    const fresh = deriveTheme(custom.base);
    applyCustom({
      ...custom,
      [mode]: { ...custom[mode], [key]: fresh[mode][key] },
      overrides: {
        ...custom.overrides,
        [mode]: custom.overrides[mode].filter((k) => k !== key),
      },
    });
  };

  const resetMode = (mode: "dark" | "light") => {
    if (!custom) return;
    const fresh = deriveTheme(custom.base);
    applyCustom({
      ...custom,
      [mode]: fresh[mode],
      overrides: { ...custom.overrides, [mode]: [] },
    });
  };

  return {
    colorTheme,
    setColorTheme,
    custom,
    randomize,
    setBase,
    overrideToken,
    resetToken,
    resetMode,
  };
}
