export interface LyricLine {
  /** 毫秒；无时间戳的 .lrc 为 -1 */
  time: number;
  text: string;
}

const TIME_TAG = /\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]/g;
const META_TAG = /^\[[a-zA-Z]+:/;

/** 解析 LRC：一行可带多个时间戳；带时间戳的行按时间排序，无时间戳时整篇平铺。
 *  编辑器用 keepUntimed 保留混在时间轴里的无时间戳行，避免保存时丢行。 */
export function parseLyrics(raw: string, options?: { keepUntimed?: boolean }): LyricLine[] {
  const lines: LyricLine[] = [];
  let timed = false;
  for (const line of raw.split(/\r?\n/)) {
    if (META_TAG.test(line.trim())) continue;
    TIME_TAG.lastIndex = 0;
    const times: number[] = [];
    for (let m = TIME_TAG.exec(line); m; m = TIME_TAG.exec(line)) {
      const frac = m[3] ? Number(m[3].padEnd(3, "0")) : 0;
      times.push(Number(m[1]) * 60_000 + Number(m[2]) * 1_000 + frac);
    }
    const text = line.replace(TIME_TAG, "").trim();
    if (!text) continue;
    if (times.length) {
      timed = true;
      for (const time of times) lines.push({ time, text });
    } else {
      lines.push({ time: -1, text });
    }
  }
  if (!timed || options?.keepUntimed) return lines;
  return lines.filter((l) => l.time >= 0).sort((a, b) => a.time - b.time);
}

/** 提取 `.lrc` 元数据行（[ti:]、[ar:]、[offset:] 等）；编辑保存时原样保留，避免丢掉 offset */
export function lyricMetadata(raw: string): string[] {
  return raw
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line && META_TAG.test(line));
}

/** 当前行：最后一个时间戳不超过 position 的行；无时间戳返回 -1 */
export function activeLineIndex(lines: LyricLine[], positionMs: number): number {
  let index = -1;
  for (let i = 0; i < lines.length; i++) {
    if (lines[i].time < 0) return -1;
    if (lines[i].time > positionMs) break;
    index = i;
  }
  return index;
}
