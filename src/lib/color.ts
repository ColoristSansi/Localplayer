/** 自定义配色：由主色推导整套深浅两套令牌（底色带同色相，强调色=主色并按对比度修正） */

export interface ThemeTokens {
  bg: string;
  fg: string;
  card: string;
  popover: string;
  sidebar: string;
  muted: string;
  mutedFg: string;
  accent: string;
  border: string;
  ring: string;
  brand: string;
  brandFg: string;
}

/** 可自定义的 12 个颜色令牌（顺序即设置面板展示顺序） */
export const TOKEN_KEYS = [
  ["bg", "背景"],
  ["fg", "前景"],
  ["card", "卡片"],
  ["popover", "浮层"],
  ["sidebar", "侧边栏"],
  ["muted", "次级底"],
  ["accent", "悬停底"],
  ["border", "描边"],
  ["mutedFg", "次要文字"],
  ["ring", "焦点环"],
  ["brand", "强调色"],
  ["brandFg", "强调文字"],
] as const;

export type TokenKey = (typeof TOKEN_KEYS)[number][0];

export interface CustomTheme {
  base: string;
  dark: ThemeTokens;
  light: ThemeTokens;
  /** 用户手动改过的令牌（其余跟随主色推导） */
  overrides: { dark: TokenKey[]; light: TokenKey[] };
}

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

function hexToHsl(hex: string): { h: number; s: number; l: number } {
  const n = parseInt(hex.slice(1), 16);
  const r = ((n >> 16) & 255) / 255;
  const g = ((n >> 8) & 255) / 255;
  const b = (n & 255) / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  let h = 0;
  let s = 0;
  if (max !== min) {
    const d = max - min;
    s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
    if (max === r) h = (g - b) / d + (g < b ? 6 : 0);
    else if (max === g) h = (b - r) / d + 2;
    else h = (r - g) / d + 4;
    h *= 60;
  }
  return { h, s, l };
}

function hsl(h: number, s: number, l: number): string {
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    const c = l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    return Math.round(c * 255)
      .toString(16)
      .padStart(2, "0");
  };
  return `#${f(0)}${f(8)}${f(4)}`;
}

function relLum(hex: string): number {
  const n = parseInt(hex.slice(1), 16);
  const ch = [(n >> 16) & 255, (n >> 8) & 255, n & 255].map((v) => {
    const c = v / 255;
    return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * ch[0] + 0.7152 * ch[1] + 0.0722 * ch[2];
}

export function contrastRatio(a: string, b: string): number {
  const [x, y] = [relLum(a), relLum(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
}

/** 保持色相与饱和度，沿明度方向微调直到与背景达到目标对比度 */
function ensureContrast(hex: string, against: string, min: number, dir: 1 | -1): string {
  const { h, s } = hexToHsl(hex);
  let L = hexToHsl(hex).l;
  for (let i = 0; i < 50; i++) {
    const c = hsl(h, s, L);
    if (contrastRatio(c, against) >= min) return c;
    L = clamp(L + dir * 0.02, 0, 1);
  }
  return hsl(h, s, L);
}

export function randomBaseHex(): string {
  const h = Math.round(Math.random() * 360);
  const s = 0.55 + Math.random() * 0.25;
  const l = 0.55 + Math.random() * 0.12;
  return hsl(h, s, l);
}

export function deriveTheme(base: string): CustomTheme {
  const { h, s } = hexToHsl(base);
  const sd = clamp(Math.max(s, 0.25), 0, 0.85);

  const darkBg = hsl(h, sd * 0.5, 0.045);
  const dark: ThemeTokens = {
    bg: darkBg,
    sidebar: hsl(h, sd * 0.5, 0.065),
    card: hsl(h, sd * 0.45, 0.095),
    muted: hsl(h, sd * 0.42, 0.085),
    accent: hsl(h, sd * 0.4, 0.135),
    popover: hsl(h, sd * 0.42, 0.155),
    border: hsl(h, sd * 0.32, 0.215),
    ring: "",
    fg: hsl(h, sd * 0.25, 0.95),
    mutedFg: hsl(h, sd * 0.18, 0.63),
    brand: ensureContrast(base, darkBg, 4.5, 1),
    brandFg: "",
  };
  dark.ring = dark.brand;
  dark.brandFg = relLum(dark.brand) > 0.35 ? "#101010" : "#fafafa";

  const lightBg = hsl(h, sd * 0.4, 0.955);
  const light: ThemeTokens = {
    bg: lightBg,
    sidebar: hsl(h, sd * 0.35, 0.935),
    card: hsl(h, sd * 0.3, 0.995),
    muted: hsl(h, sd * 0.32, 0.93),
    accent: hsl(h, sd * 0.42, 0.875),
    popover: "#ffffff",
    border: hsl(h, sd * 0.22, 0.855),
    ring: "",
    fg: hsl(h, sd * 0.32, 0.12),
    mutedFg: hsl(h, sd * 0.18, 0.4),
    brand: ensureContrast(base, lightBg, 4.5, -1),
    brandFg: "",
  };
  light.ring = light.brand;
  light.brandFg = relLum(light.brand) > 0.35 ? "#101010" : "#ffffff";

  return { base, dark, light, overrides: { dark: [], light: [] } };
}

function varsOf(m: ThemeTokens, destructive: string): Record<string, string> {
  return {
    "--background": m.bg,
    "--foreground": m.fg,
    "--card": m.card,
    "--card-foreground": m.fg,
    "--popover": m.popover,
    "--popover-foreground": m.fg,
    "--primary": m.fg,
    "--primary-foreground": m.bg,
    "--secondary": m.muted,
    "--secondary-foreground": m.fg,
    "--muted": m.muted,
    "--muted-foreground": m.mutedFg,
    "--accent": m.accent,
    "--accent-foreground": m.fg,
    "--destructive": destructive,
    "--border": m.border,
    "--input": m.border,
    "--ring": m.ring,
    "--brand": m.brand,
    "--brand-foreground": m.brandFg,
    "--sidebar": m.sidebar,
    "--sidebar-foreground": m.fg,
    "--sidebar-primary": m.fg,
    "--sidebar-primary-foreground": m.bg,
    "--sidebar-accent": m.accent,
    "--sidebar-accent-foreground": m.fg,
    "--sidebar-border": m.border,
    "--sidebar-ring": m.ring,
  };
}

const block = (sel: string, vars: Record<string, string>) =>
  `${sel}{${Object.entries(vars)
    .map(([k, v]) => `${k}:${v};`)
    .join("")}}`;

export function customThemeCss(t: CustomTheme): string {
  return (
    block('[data-theme="custom"]', varsOf(t.light, "#d92d2d")) +
    block('[data-theme="custom"].dark', varsOf(t.dark, "#e5484d"))
  );
}
