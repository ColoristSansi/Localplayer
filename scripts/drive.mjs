// 通过 WebView2 本地调试端口驱动 Localplayer 的辅助脚本
// 用法: node drive.mjs eval "<js表达式>" | node drive.mjs shot <输出png路径>
const mode = process.argv[2];
const arg = process.argv[3];

const res = await fetch("http://127.0.0.1:9222/json/list");
const targets = await res.json();
const page = targets.find((t) => t.type === "page" && t.url.includes("localhost"));
if (!page) {
  console.error("未找到页面目标:", JSON.stringify(targets.map((t) => t.url)));
  process.exit(1);
}
const ws = new WebSocket(page.webSocketDebuggerUrl);
let id = 0;
const pending = new Map();
ws.onmessage = (ev) => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) {
    pending.get(m.id)(m);
    pending.delete(m.id);
  }
};
await new Promise((r) => (ws.onopen = r));
const call = (method, params = {}) =>
  new Promise((resolve) => {
    const i = ++id;
    pending.set(i, resolve);
    ws.send(JSON.stringify({ id: i, method, params }));
  });

if (mode === "eval") {
  const r = await call("Runtime.evaluate", {
    expression: arg,
    awaitPromise: true,
    returnByValue: true,
  });
  if (r.result?.exceptionDetails) {
    console.error(JSON.stringify(r.result.exceptionDetails, null, 2));
    ws.close();
    process.exit(2);
  }
  console.log(JSON.stringify(r.result?.result?.value ?? null, null, 2));
} else if (mode === "shot") {
  const r = await call("Page.captureScreenshot", { format: "png" });
  const fs = await import("node:fs");
  fs.writeFileSync(arg, Buffer.from(r.result.data, "base64"));
  console.log("saved", arg);
} else if (mode === "key") {
  const keyInfo = { Escape: 27, Space: 32, "=": 187, "-": 189, "0": 48 }[arg] ?? 0;
  await call("Input.dispatchKeyEvent", {
    type: "keyDown",
    key: arg,
    code: arg,
    windowsVirtualKeyCode: keyInfo,
    nativeVirtualKeyCode: keyInfo,
  });
  await call("Input.dispatchKeyEvent", {
    type: "keyUp",
    key: arg,
    code: arg,
    windowsVirtualKeyCode: keyInfo,
    nativeVirtualKeyCode: keyInfo,
  });
  console.log("key", arg);
} else if (mode === "combo") {
  // 例: "Control+=" / "Control+-" / "Control+0"
  const parts = arg.split("+");
  const key = parts.pop();
  const MOD = { Alt: 1, Control: 2, Meta: 4, Shift: 8 };
  const modifiers = parts.reduce((m, p) => m | (MOD[p] ?? 0), 0);
  const vk = { Escape: 27, Space: 32, "=": 187, "-": 189, "0": 48 }[key] ?? 0;
  await call("Input.dispatchKeyEvent", {
    type: "keyDown",
    key,
    code: key,
    modifiers,
    windowsVirtualKeyCode: vk,
    nativeVirtualKeyCode: vk,
  });
  await call("Input.dispatchKeyEvent", {
    type: "keyUp",
    key,
    code: key,
    modifiers,
    windowsVirtualKeyCode: vk,
    nativeVirtualKeyCode: vk,
  });
  console.log("combo", arg);
} else if (mode === "move") {
  // 鼠标悬停到坐标: "move x,y"
  const [x, y] = arg.split(",").map(Number);
  await call("Input.dispatchMouseEvent", { type: "mouseMoved", x, y });
  console.log("moved", x, y);
}
ws.close();
