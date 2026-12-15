import assert from "node:assert/strict";
import { test } from "node:test";
import {
  commonValue,
  formatExtensions,
  isEditableTagPath,
  joinMultiValues,
  mergeTokens,
  parseFileName,
  splitMultiValue,
  uniqueValues,
} from "./tags.ts";

test("parseFileName 识别常见命名并忽略前导序号", () => {
  assert.deepStrictEqual(parseFileName("01 - 周杰伦 - 晴天.mp3"), {
    title: "晴天",
    artist: "周杰伦",
  });
  assert.deepStrictEqual(parseFileName("周杰伦 - 晴天.flac"), {
    title: "晴天",
    artist: "周杰伦",
  });
  assert.deepStrictEqual(parseFileName("01. 晴天.m4a"), {
    title: "晴天",
    artist: null,
  });
  assert.deepStrictEqual(parseFileName("01 晴天.ogg"), {
    title: "晴天",
    artist: null,
  });
  assert.deepStrictEqual(parseFileName("C:\\Music\\02、艺术家－标题.mp3"), {
    title: "标题",
    artist: "艺术家",
  });
  assert.deepStrictEqual(parseFileName("01-周杰伦-晴天.mp3"), {
    title: "晴天",
    artist: "周杰伦",
  });
});

test("parseFileName 无法识别时标题为去扩展名文件名", () => {
  assert.deepStrictEqual(parseFileName("晴天.mp3"), { title: "晴天", artist: null });
  assert.deepStrictEqual(parseFileName("01. Track.Name.flac"), {
    title: "Track.Name",
    artist: null,
  });
  assert.deepStrictEqual(parseFileName("/music/纯音乐.mp3"), {
    title: "纯音乐",
    artist: null,
  });
  assert.deepStrictEqual(parseFileName("A - B - C.mp3"), {
    title: "B - C",
    artist: "A",
  });
});

test("多值字段用 / 连接与拆分", () => {
  assert.strictEqual(joinMultiValues(["甲", " 乙 ", ""]), "甲/乙");
  assert.deepStrictEqual(splitMultiValue(" 甲 / 乙 / /丙 "), ["甲", "乙", "丙"]);
  assert.strictEqual(joinMultiValues([]), "");
  assert.deepStrictEqual(mergeTokens(["甲"], "乙/丙，甲"), ["甲", "乙", "丙"]);
  assert.deepStrictEqual(uniqueValues(["乙", "甲/乙", " 甲 "], true), ["甲", "乙"]);
});

test("commonValue 识别共同值与多个值", () => {
  assert.deepStrictEqual(commonValue(["A", "A"]), { value: "A", mixed: false });
  assert.deepStrictEqual(commonValue(["A", "B"]), { value: "", mixed: true });
  assert.deepStrictEqual(commonValue(["A"]), { value: "A", mixed: false });
});

test("格式支持与确认文案", () => {
  assert.ok(isEditableTagPath("C:\\a\\Song.MP3"));
  assert.ok(isEditableTagPath("a.flac"));
  assert.ok(isEditableTagPath("a.m4a"));
  assert.ok(isEditableTagPath("a.ogg"));
  assert.ok(!isEditableTagPath("a.wav"));
  assert.ok(!isEditableTagPath("a.aiff"));
  assert.strictEqual(formatExtensions(["a.mp3", "b.flac", "c.mp3"]), "FLAC、MP3");
});
