/** 支持写入属性标签的扩展名（与内嵌歌词写入支持集一致）。 */
export const EDITABLE_TAG_EXTS = ["mp3", "flac", "m4a", "mp4", "ogg", "oga"];

/** 流派内置常见选项；曲库已有流派值会追加为建议。 */
export const BUILTIN_GENRES = [
  "流行",
  "摇滚",
  "民谣",
  "电子",
  "说唱",
  "爵士",
  "古典",
  "原声",
  "R&B",
  "金属",
  "轻音乐",
  "乡村",
  "蓝调",
  "放克",
  "灵魂乐",
  "雷鬼",
  "拉丁",
  "舞曲",
  "嘻哈",
  "后摇",
  "氛围",
  "独立",
  "朋克",
  "另类",
  "实验",
  "新世纪",
  "世界音乐",
  "原声带",
  "古风",
  "ACG",
  "迪斯科",
  "歌剧",
];

export function fileNameOf(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export function fileExt(path: string): string {
  const name = fileNameOf(path);
  const dot = name.lastIndexOf(".");
  return dot >= 0 ? name.slice(dot + 1).toLowerCase() : "";
}

export function isEditableTagPath(path: string): boolean {
  return EDITABLE_TAG_EXTS.includes(fileExt(path));
}

/** 确认框展示的格式列表，如「MP3、FLAC」。 */
export function formatExtensions(paths: string[]): string {
  const exts = [...new Set(paths.map(fileExt).filter(Boolean))].sort();
  return exts.length ? exts.map((e) => e.toUpperCase()).join("、") : "未知";
}

/** 多值字段用一个 `/` 连接成一个字符串。 */
export function joinMultiValues(values: string[]): string {
  return values
    .map((v) => v.trim())
    .filter(Boolean)
    .join("/");
}

export function splitMultiValue(value: string): string[] {
  return value
    .split("/")
    .map((v) => v.trim())
    .filter(Boolean);
}

/** 曲库已有值去重（按中文排序）；多值字段先按 `/` 拆成单个值。 */
export function uniqueValues(values: string[], splitSlash = false): string[] {
  const set = new Set<string>();
  for (const raw of values) {
    const items = splitSlash ? splitMultiValue(raw) : [raw.trim()];
    for (const item of items) {
      if (item) set.add(item);
    }
  }
  return [...set].sort((a, b) =>
    a.localeCompare(b, "zh-CN", { numeric: true, sensitivity: "base" }),
  );
}

export interface ParsedFileName {
  title: string;
  /** 文件名里识别不出艺术家时为 null（调用方保留原值）。 */
  artist: string | null;
}

/**
 * 从文件名解析标题与艺术家：
 * - 忽略 `01 - `、`01. `、`01 `、`01、` 等前导序号；
 * - `艺术家 - 标题`（含全角/长横线、无空格连字符）拆成艺术家与标题；
 * - 其余情况标题=去扩展名的文件名，artist=null。
 */
export function parseFileName(input: string): ParsedFileName {
  const base = fileNameOf(input).trim();
  // 只去掉形如 .mp3 的扩展名，避免把「01. 标题」里的点当成扩展名
  const stem = base.replace(/\.[A-Za-z0-9]{1,8}$/, "").trim() || base;
  let rest = stem;
  const seq = rest.match(/^\d{1,3}(?:\s*[.\-_、)）]\s*|\s+)(.+)$/);
  if (seq) rest = seq[1].trim();

  const spaced = rest.split(/\s+[-–—－]\s+/);
  if (spaced.length >= 2) {
    const artist = spaced[0].trim();
    const title = spaced.slice(1).join(" - ").trim();
    if (artist && title) return { title, artist };
  }
  const loose = rest.match(/^(.+?)\s*[-–—－]\s*(.+)$/);
  if (loose) {
    const artist = loose[1].trim();
    const title = loose[2].trim();
    if (artist && title) return { title, artist };
  }
  return { title: rest || stem || base, artist: null };
}

/** 把多值输入按 `/` 与逗号拆成去重后的 token 列表（保留已有顺序）。 */
export function mergeTokens(existing: string[], raw: string): string[] {
  const incoming = raw
    .split(/[/,，]/)
    .map((v) => v.trim())
    .filter(Boolean);
  const out: string[] = [];
  for (const value of [...existing, ...incoming]) {
    if (!out.includes(value)) out.push(value);
  }
  return out;
}

/** 多个曲目同一字段：全部相同返回共同值，否则标记为「多个值」。 */
export function commonValue(values: string[]): { value: string; mixed: boolean } {
  if (!values.length) return { value: "", mixed: false };
  const first = values[0];
  return values.every((v) => v === first)
    ? { value: first, mixed: false }
    : { value: "", mixed: true };
}
