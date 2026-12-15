import assert from "node:assert/strict";
import { test } from "node:test";
import { firstTimeOrderConflict, mapLyricTimes, splitLyricText } from "./lyrics.ts";

test("splitLyricText 按行拆分、去首尾空白并丢弃空行", () => {
  assert.deepStrictEqual(splitLyricText(" 第一行 \r\n\n 第二行\n   \n第三行 "), [
    "第一行",
    "第二行",
    "第三行",
  ]);
  assert.deepStrictEqual(splitLyricText(""), []);
  assert.deepStrictEqual(splitLyricText(" \n\t\n"), []);
});

test("mapLyricTimes 文本不变时原样保留所有时间", () => {
  const old = [
    { time: 1000, text: "第一行" },
    { time: 2500, text: "第二行" },
    { time: null, text: "未对轴" },
    { time: 4000, text: "第三行" },
  ];
  assert.deepStrictEqual(mapLyricTimes(old, "第一行\n第二行\n未对轴\n第三行"), old);
});

test("mapLyricTimes 只改一行文字：改动行无时间，其余行保留时间", () => {
  const old = [
    { time: 1000, text: "第一行" },
    { time: 2000, text: "第二行" },
    { time: 3000, text: "第三行" },
  ];
  assert.deepStrictEqual(mapLyricTimes(old, "第一行\n第二行改\n第三行"), [
    { time: 1000, text: "第一行" },
    { time: null, text: "第二行改" },
    { time: 3000, text: "第三行" },
  ]);
});

test("mapLyricTimes 插入行：新行无时间，后续行时间后移仍保留", () => {
  const old = [
    { time: 1000, text: "第一行" },
    { time: 3000, text: "第二行" },
  ];
  assert.deepStrictEqual(mapLyricTimes(old, "第一行\n插入的新行\n第二行"), [
    { time: 1000, text: "第一行" },
    { time: null, text: "插入的新行" },
    { time: 3000, text: "第二行" },
  ]);
});

test("mapLyricTimes 删除行：被删行的时间丢弃", () => {
  const old = [
    { time: 1000, text: "第一行" },
    { time: 2000, text: "第二行" },
    { time: 3000, text: "第三行" },
  ];
  assert.deepStrictEqual(mapLyricTimes(old, "第一行\n第三行"), [
    { time: 1000, text: "第一行" },
    { time: 3000, text: "第三行" },
  ]);
});

test("mapLyricTimes 重复句按顺序对应保留时间", () => {
  const old = [
    { time: 1000, text: "副歌" },
    { time: 2000, text: "主歌" },
    { time: 3000, text: "副歌" },
  ];
  assert.deepStrictEqual(mapLyricTimes(old, "副歌\n新句\n主歌\n副歌"), [
    { time: 1000, text: "副歌" },
    { time: null, text: "新句" },
    { time: 2000, text: "主歌" },
    { time: 3000, text: "副歌" },
  ]);
  // 两句「副歌」删中间的主歌后仍分别取到 1000 / 3000
  assert.deepStrictEqual(mapLyricTimes(old, "副歌\n副歌"), [
    { time: 1000, text: "副歌" },
    { time: 3000, text: "副歌" },
  ]);
  // 在重复句中间插入/改动一行：后面的重复句仍能对上自己的时间
  assert.deepStrictEqual(
    mapLyricTimes(
      [
        { time: 1000, text: "副歌" },
        { time: 2000, text: "副歌" },
        { time: 3000, text: "结尾" },
      ],
      "副歌\n插入\n副歌\n结尾",
    ),
    [
      { time: 1000, text: "副歌" },
      { time: null, text: "插入" },
      { time: 2000, text: "副歌" },
      { time: 3000, text: "结尾" },
    ],
  );
  // 追加一个重复句：已有两行保留时间，新增行无时间
  assert.deepStrictEqual(
    mapLyricTimes(
      [
        { time: 1000, text: "副歌" },
        { time: 2000, text: "副歌" },
      ],
      "副歌\n副歌\n副歌",
    ),
    [
      { time: 1000, text: "副歌" },
      { time: 2000, text: "副歌" },
      { time: null, text: "副歌" },
    ],
  );
});

test("mapLyricTimes 处理空白、空行与无时间旧行", () => {
  const old = [
    { time: 1000, text: "第一行" },
    { time: null, text: "未对轴" },
    { time: 2000, text: "第二行" },
  ];
  assert.deepStrictEqual(mapLyricTimes(old, "  第一行  \n\n未对轴\n\n 第二行 \n\n"), old);
  assert.deepStrictEqual(mapLyricTimes(old, " \n\n "), []);
});

test("firstTimeOrderConflict 检测映射后的时间顺序冲突，无时间行跳过", () => {
  assert.strictEqual(
    firstTimeOrderConflict([
      { time: 1000 },
      { time: null },
      { time: 2000 },
    ]),
    -1,
  );
  const old = [
    { time: 3000, text: "A" },
    { time: 1000, text: "B" },
  ];
  const mapped = mapLyricTimes(old, "A\nB");
  assert.deepStrictEqual(mapped, [
    { time: 3000, text: "A" },
    { time: 1000, text: "B" },
  ]);
  assert.strictEqual(firstTimeOrderConflict(mapped), 1);
  // 重复时间同样视为冲突（要求严格递增）
  assert.strictEqual(
    firstTimeOrderConflict([{ time: 1000 }, { time: 1000 }]),
    1,
  );
});
