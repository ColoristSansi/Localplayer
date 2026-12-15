export interface LyricLine {
  /** 毫秒；无时间戳的 .lrc 为 -1 */
  time: number;
  text: string;
}

const TIME_TAG = /\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]/g;
const META_TAG = /^\[[a-zA-Z]+:/;

/** 解析 LRC：一行可带多个时间戳；纯带时间戳的行按时间排序，无时间戳时整篇平铺。
 *  混合文件（既有带时间戳行又有无时间戳行）按文件顺序保留全部行，不排序、不丢弃。
 *  编辑器用 keepUntimed 让纯带时间戳文件也保持文件顺序。 */
export function parseLyrics(raw: string, options?: { keepUntimed?: boolean }): LyricLine[] {
  const lines: LyricLine[] = [];
  let timed = false;
  let untimed = false;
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
      untimed = true;
      lines.push({ time: -1, text });
    }
  }
  if (!timed || untimed || options?.keepUntimed) return lines;
  return lines.filter((l) => l.time >= 0).sort((a, b) => a.time - b.time);
}

/** 提取 `.lrc` 元数据行（[ti:]、[ar:]、[offset:] 等）；编辑保存时原样保留，避免丢掉 offset */
export function lyricMetadata(raw: string): string[] {
  return raw
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line && META_TAG.test(line));
}

/** 当前行：时间戳不超过 position 且时间最大的带时间行（并列取靠后）；无时间戳行跳过不参与高亮。
 *  没有符合条件的行返回 -1 */
export function activeLineIndex(lines: LyricLine[], positionMs: number): number {
  let index = -1;
  let bestTime = -1;
  for (let i = 0; i < lines.length; i++) {
    const time = lines[i].time;
    if (time < 0 || time > positionMs || time < bestTime) continue;
    bestTime = time;
    index = i;
  }
  return index;
}

/** 把纯文本模式的多行文本拆成歌词行：去掉首尾空白、丢弃空行 */
export function splitLyricText(text: string): string[] {
  return text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
}

/** 按顺序用 LCS 把旧行的时间映射到新文本的行：文本相同且顺序对应的行保留旧时间，
 *  改动/新增行无时间（null），删除行的时间丢弃。新文本先经 splitLyricText 拆行。 */
export function mapLyricTimes(
  oldLines: { time: number | null; text: string }[],
  text: string,
): { time: number | null; text: string }[] {
  const nextTexts = splitLyricText(text);
  const oldTexts = oldLines.map((line) => line.text.trim());
  const n = oldLines.length;
  const m = nextTexts.length;
  const lcs = Array.from({ length: n + 1 }, () => new Array<number>(m + 1).fill(0));
  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) {
      lcs[i][j] =
        oldTexts[i] === nextTexts[j]
          ? lcs[i + 1][j + 1] + 1
          : Math.max(lcs[i + 1][j], lcs[i][j + 1]);
    }
  }
  const times: (number | null)[] = new Array(m).fill(null);
  let i = 0;
  let j = 0;
  while (i < n && j < m) {
    if (oldTexts[i] === nextTexts[j]) {
      times[j] = oldLines[i].time;
      i++;
      j++;
    } else if (lcs[i + 1][j] > lcs[i][j + 1]) {
      i++;
    } else {
      // 并列时优先跳过新文本行，让重复句尽量按顺序对上旧时间
      j++;
    }
  }
  return nextTexts.map((lineText, index) => ({ time: times[index], text: lineText }));
}

/** 带时间行之间必须严格递增；返回第一个冲突行的下标，无冲突返回 -1（无时间行跳过） */
export function firstTimeOrderConflict(lines: { time: number | null }[]): number {
  let last = -1;
  for (let i = 0; i < lines.length; i++) {
    const time = lines[i].time;
    if (time == null) continue;
    if (time <= last) return i;
    last = time;
  }
  return -1;
}
