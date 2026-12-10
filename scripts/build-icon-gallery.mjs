// 从已安装的 lucide-react 包提取全部图标，生成可搜索、可点选的图标画廊
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

const dir = "node_modules/lucide-react/dist/esm/icons";
const out = "shots/icon-gallery.html";
const version = JSON.parse(
  fs.readFileSync("node_modules/lucide-react/package.json", "utf8"),
).version;

const files = fs.readdirSync(dir).filter((f) => f.endsWith(".mjs"));
const icons = [];
const seen = new Set();
for (const f of files) {
  try {
    const mod = await import(pathToFileURL(path.resolve(dir, f)).href);
    const d = mod.__iconData;
    if (!d?.name || !Array.isArray(d.node) || seen.has(d.name)) continue;
    seen.add(d.name);
    const inner = d.node
      .map(([tag, attrs]) => {
        const a = Object.entries(attrs)
          .filter(([k]) => k !== "key")
          .map(([k, v]) => ` ${k}="${String(v).replace(/"/g, "&quot;")}"`)
          .join("");
        return `<${tag}${a}/>`;
      })
      .join("");
    icons.push({ name: d.name, inner });
  } catch {
    /* 跳过无法解析的文件 */
  }
}
icons.sort((a, b) => a.name.localeCompare(b.name));
console.log(`icons: ${icons.length}`);

const byName = new Map(icons.map((i) => [i.name, i]));
const CURATED = {
  "播放控制": ["play","pause","square","skip-back","skip-forward","shuffle","repeat","repeat-1","list-music","audio-lines","audio-waveform","waveform","mic","mic-vocal","disc","disc-2","disc-3","music","music-2","music-3","music-4","radio","headphones","speaker","podcast"],
  "导航与检索": ["search","arrow-left","arrow-right","chevron-down","chevron-up","chevron-left","chevron-right","home","folder","folder-open","folder-plus","folder-search","file","file-audio"],
  "操作与菜单": ["ellipsis","ellipsis-vertical","plus","minus","x","check","settings","sliders-horizontal","sliders-vertical","panel-left","panel-right","layout-grid","list","list-ordered","rows-3","refresh-cw","rotate-cw","download","upload","trash-2","pencil"],
  "常用标记": ["heart","star","tag","bookmark","clock","history","sun","moon","monitor","volume","volume-1","volume-2","volume-x","shuffle"],
};

const svg = (i, cls) =>
  `<svg class="${cls}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${i.inner}</svg>`;

const cell = (i, small) =>
  `<button type="button" class="cell${small ? " sm" : ""}" data-name="${i.name}" title="${i.name}">${svg(i, small ? "ic sm" : "ic")}<span>${i.name}</span></button>`;

const curatedHtml = Object.entries(CURATED)
  .map(([group, names]) => {
    const cells = names
      .map((n) => byName.get(n))
      .filter(Boolean)
      .map((i) => cell(i, false))
      .join("");
    return `<h3>${group}</h3><div class="grid">${cells}</div>`;
  })
  .join("");

const allHtml = icons.map((i) => cell(i, true)).join("");

const html = `<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Lucide 图标库</title>
<style>
  * { box-sizing: border-box; }
  body { margin: 0; font-family: "Segoe UI", "Microsoft YaHei UI", system-ui, sans-serif; }
  .wrap { padding: 6px 2px 2px; }
  .bar { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; margin-bottom: 10px; }
  .bar input[type=search] { flex: 1; min-width: 180px; height: 30px; border: 1px solid rgba(127,127,127,.35); border-radius: 8px; background: transparent; color: inherit; padding: 0 10px; font-size: 12px; }
  .meta { font-size: 11px; color: #8a8a8a; }
  h2 { font-size: 13px; margin: 14px 2px 8px; }
  h3 { font-size: 11px; color: #8a8a8a; margin: 12px 2px 6px; font-weight: 600; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(72px, 1fr)); gap: 6px; }
  .cell { display: flex; flex-direction: column; align-items: center; gap: 5px; padding: 8px 4px 6px; border: 1px solid rgba(127,127,127,.22); border-radius: 8px; background: transparent; color: inherit; cursor: pointer; }
  .cell:hover { border-color: rgba(127,127,127,.55); }
  .cell.sel { border-color: #d9a441; box-shadow: 0 0 0 1px #d9a441 inset; }
  .cell span { font-size: 8.5px; color: #8a8a8a; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ic { width: 20px; height: 20px; }
  .ic.sm { width: 16px; height: 16px; }
  .scroll { height: 1000px; overflow: auto; border: 1px solid rgba(127,127,127,.18); border-radius: 10px; padding: 8px; margin-top: 4px; }
  .resultbar { position: sticky; top: 0; z-index: 5; display: flex; gap: 8px; align-items: center; background: transparent; padding: 4px 0; }
  .foot { position: sticky; bottom: 0; margin-top: 10px; display: flex; gap: 8px; align-items: center; padding: 8px 10px; border: 1px solid rgba(127,127,127,.3); border-radius: 10px; backdrop-filter: blur(6px); }
  .foot input { flex: 1; height: 26px; border: 1px solid rgba(127,127,127,.3); border-radius: 6px; background: transparent; color: inherit; padding: 0 8px; font-size: 11px; }
  .foot button { height: 26px; padding: 0 10px; border: 1px solid rgba(127,127,127,.4); border-radius: 6px; background: transparent; color: inherit; font-size: 11px; cursor: pointer; }
  .hidden { display: none !important; }
</style>
</head>
<body>
<div class="wrap">
  <div class="bar">
    <input type="search" id="q" placeholder="搜索图标名（如 play / volume / folder）">
    <span class="meta">Lucide ${version} · 共 <b id="count">${icons.length}</b> 个 · shadcn/ui 默认图标库</span>
  </div>

  <h2>播放器相关候选</h2>
  ${curatedHtml}

  <h2>全部图标</h2>
  <div class="scroll" id="scroll">
    <div class="grid" id="all">${allHtml}</div>
  </div>

  <div class="foot">
    <span class="meta" id="selCount">已选 0 个</span>
    <input id="selNames" readonly placeholder="点选图标后这里会出现名称，可复制后发给我">
    <button type="button" id="copyBtn">复制</button>
    <button type="button" id="clearBtn">清空</button>
  </div>
</div>
<script>
const q = document.getElementById("q");
const all = document.getElementById("all");
const cells = [...document.querySelectorAll(".cell")];
const sel = new Set();
const selCount = document.getElementById("selCount");
const selNames = document.getElementById("selNames");
const count = document.getElementById("count");

function refreshSel() {
  selCount.textContent = "已选 " + sel.size + " 个";
  selNames.value = [...sel].join(", ");
}
document.addEventListener("click", (e) => {
  const c = e.target.closest(".cell");
  if (!c) return;
  const n = c.dataset.name;
  if (sel.has(n)) { sel.delete(n); [...document.querySelectorAll('.cell[data-name="' + n + '"]')].forEach(x => x.classList.remove("sel")); }
  else { sel.add(n); [...document.querySelectorAll('.cell[data-name="' + n + '"]')].forEach(x => x.classList.add("sel")); }
  refreshSel();
});
q.addEventListener("input", () => {
  const s = q.value.trim().toLowerCase();
  let shown = 0;
  for (const c of cells) {
    const hit = !s || c.dataset.name.includes(s);
    c.classList.toggle("hidden", !hit);
    if (hit) shown++;
  }
  count.textContent = s ? shown : cells.length;
});
document.getElementById("clearBtn").addEventListener("click", () => {
  sel.clear(); document.querySelectorAll(".cell.sel").forEach(x => x.classList.remove("sel")); refreshSel();
});
document.getElementById("copyBtn").addEventListener("click", async () => {
  try { await navigator.clipboard.writeText(selNames.value); } catch {}
  selNames.select();
});
</script>
</body>
</html>`;

fs.writeFileSync(out, html);
console.log(`written ${out} (${(html.length / 1024).toFixed(0)} KB)`);
