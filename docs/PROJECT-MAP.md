# Localplayer 项目地图

本文件只做导航：帮你（或 AI）在改动前快速定位「改哪里、看哪个文件、数据怎么流」。
术语以 `GLOSSARY.md` 为准，架构决策以 `docs/adr/` 为准，这里不复制它们的内容。
改动涉及文件职责、模块边界、命令表或数据流时，请在同一个改动里同步更新本文件。

## 1. 一句话定位与运行命令

Localplayer 是 Windows 桌面端本地音乐播放器：Tauri 2 外壳 + React 19 界面 + Rust 后端
（Symphonia 解码 → rodio 出声、lofty 读标签、SQLite 存曲库），除用户主动下载歌词外全程离线。
前端动效使用生产依赖 `motion`（见 ADR-0014），简单悬停/按压/颜色过渡沿用 Tailwind 与 shadcn/ui。

| 命令 | 用途 | 备注 |
|------|------|------|
| `pnpm tauri dev` | 启动开发模式（Vite 1420 + Rust debug） | 首次编译较慢；窗口无边框 |
| `pnpm build` | 前端类型检查 + 生产构建（`tsc --noEmit && vite build`） | 不启动应用，只验证前端 |
| `pnpm test` | 前端纯函数测试（歌词 + 标签文件名解析：`node --test src/lib/lyrics.test.ts src/lib/tags.test.ts`） | 无需额外依赖 |
| `cd src-tauri && cargo check` | 快速检查 Rust 编译 | 不产出二进制 |
| `node scripts/drive.mjs eval "<js表达式>"` | 在运行中的应用里执行 JS 并打印结果 | 需 WebView2 远程调试端口 9222（启动方式仓库内未记录，见 §10 未确认项） |
| `node scripts/drive.mjs shot <输出png>` | 截取应用窗口截图 | 同上 |
| `node scripts/drive.mjs key <键>` / `combo <组合>` / `move x,y` | 发送按键 / 组合键（如 `Control+=`）/ 鼠标移动 | 同上 |
| `powershell -File scripts/make-samples.ps1` | 生成 `sample-music/` 示例音频（FLAC/MP3/M4A/OGG/WAV + 损坏文件） | 依赖本机 ffmpeg 路径（脚本内硬编码） |
| `node scripts/build-icon-gallery.mjs` | 生成 lucide 图标画廊 `shots/icon-gallery.html` | 辅助脚本，与运行无关 |

软件数据目录为 `%APPDATA%\com.localplayer.app`（开发态由 Tauri 的 `app_data_dir` 决定）：`library.db` 是与所有业务数据相关的唯一数据库，`covers/` 存放扫描提取的内嵌封面；调试曲库问题时先看这两处。

## 2. 目录树

（省略 `node_modules/`、`dist/`、`src-tauri/target/`；`sample-music/` 与 `shots/` 是本地验收产物，已在 `.gitignore` 中）

```
Localplayer/
├─ src/                       React 前端
│  ├─ App.tsx                 视图状态机与页面组装
│  ├─ main.tsx                React 入口：按窗口 label 动态加载主界面或迷你窗分块
│  ├─ mini.tsx                迷你播放窗口独立轻量入口
│  ├─ index.css               Tailwind v4 + 主题令牌 + 质感/动效与减少动效样式
│  ├─ components/             业务组件
│  │  ├─ top-bar.tsx
│  │  ├─ player-queue-panel.tsx
│  │  ├─ lyrics-dialogs.tsx
│  │  ├─ tag-edit-dialog.tsx
│  │  ├─ views.tsx
│  │  ├─ track-list.tsx
│  │  ├─ playlist-dialogs.tsx
│  │  ├─ settings-dialog.tsx
│  │  ├─ cover.tsx
│  │  ├─ brand-cover.tsx
│  │  ├─ transport-icons.tsx
│  │  └─ ui/                  shadcn/ui 基础组件
│  ├─ hooks/                  状态与副作用
│  │  ├─ use-library.ts
│  │  ├─ use-player.ts
│  │  ├─ use-playlists.ts
│  │  ├─ use-color-theme.ts
│  │  ├─ use-texture.ts
│  │  ├─ use-motion.tsx       系统/设置双路减少动效与 MotionConfig
│  │  └─ use-zoom.ts
│  └─ lib/                    API 封装与纯函数
│     ├─ api.ts
│     ├─ library.ts
│     ├─ color.ts
│     ├─ format.ts
│     ├─ lyrics.ts
│     ├─ tags.ts
│     ├─ lyrics.test.ts       歌词纯函数测试（pnpm test）
│     ├─ tags.test.ts         标签文件名解析测试（pnpm test）
│     └─ utils.ts
├─ src-tauri/
│  ├─ src/
│  │  ├─ main.rs              进程入口
│  │  ├─ lib.rs               Tauri 命令层与应用装配
│  │  ├─ player.rs            播放引擎与 SMTC
│  │  ├─ db.rs                SQLite 存储
│  │  ├─ scan.rs              扫描与标签/封面提取、Opus 编解码器探测
│  │  ├─ lyrics.rs            歌词读取（.lrc → 内嵌标签）、LRC 序列化、侧文件与标签安全写入
│  │  ├─ tags.rs             属性标签编辑：字段补丁校验、临时副本读写校验替换、支持格式预检
│  │  ├─ lyrics_online.rs     LRCLIB / 网易云歌词搜索与抓取（唯一联网模块）
│  │  └─ taskbar.rs           Windows 任务栏集成（缩略图按钮 + 封面按比例等比缩放贴边缩略图/实时预览 + 占位回退 + 工具提示与窗口标题同步；Win32 子类化 + DWM iconic + 缩放/封面合成）
│  ├─ tests/fixtures/       歌词标签测试用微型音频（ffmpeg 生成 mp3/flac/m4a/ogg/wav）
│  ├─ Cargo.toml
│  ├─ build.rs               Tauri 构建脚本
│  ├─ capabilities/default.json  Tauri 2 权限清单（主窗口：窗口控制、缩放、目录对话框）
│  ├─ capabilities/mini.json     迷你播放窗口的最小权限（仅允许拖动区 start-dragging）
│  ├─ tauri.conf.json         窗口、打包、asset 协议
│  └─ icons/
├─ index.html                前端入口页
├─ scripts/                   drive.mjs / make-samples.ps1 / build-icon-gallery.mjs
├─ docs/
│  ├─ PROJECT-MAP.md          本文件
│  ├─ adr/                    架构决策记录
│  ├─ agents/                 给 agent 的项目约定
│  └─ screenshots/            README 截图
├─ GLOSSARY.md                领域术语
├─ README.md
├─ package.json / vite.config.ts / tsconfig.json / components.json
```

## 3. 前端文件职责

| 文件 | 职责 |
|------|------|
| `src/App.tsx` | 视图状态机（`View` 联合类型）、导航历史、搜索、文件夹选择、右下角悬浮播放组、启动初始化（`initAppInfo()`，失败显示「初始化失败」）；顶栏搜索词在顶层视图走全局搜索、在四个详情页就地过滤（`inDetail`），并决定搜索框占位文案；把 hooks 与视图组件拼成界面；监听曲目拖拽并在左侧浮出播放列表投放面板；主内容切换用进入过渡（淡入 + 5px 上移 180ms，无退出动画；减少动效时即时），拖拽投放浮层进出由 `AnimatePresence` 包裹；持有标签编辑目标曲目并渲染 `TagEditDialog`，保存后调用 `use-library` 的 `refresh()` |
| `src/main.tsx` | React 挂载；按窗口 label 动态加载分块：`main` 加载完整 `App`（包 `MotionProvider`、`TooltipProvider`、sonner `Toaster`），`mini` 只加载 `MiniPlayer` 并包 `MotionProvider`（不挂载 App/曲库/对话框）；`next-themes` 的 `ThemeProvider`（默认深色）统一包裹两个入口；加载分块前先铺 html 背景色避免白屏 |
| `src/mini.tsx` | 280×64 迷你播放窗口的独立轻量入口：左侧约 46px 圆角封面（`Cover`，缺失回退 `BrandCover`），中间信息区内截断且水平居中的标题与艺术家（`relative` 高 36px 垂直居中），最右侧固定一个 `icon-xs`「关闭」按钮始终可见（不随悬停变化，点击即回主窗口、播放继续）；不含进度条与时长；整窗悬停（根节点 `group`）时信息区交叉淡变：标题/艺术家 150ms 渐隐到 `opacity 0`，上一首/播放暂停/下一首（28px 按钮）150ms 渐显并可点，移出反向，`useMotionPreference().reduced` 时即时；无遮罩背景；控件层 `pointer-events-none`、按钮仅悬停时可点，未悬停不可点且不进 Tab 序；封面/文字/空白挂 `data-tauri-drag-region`；复用 `useColorTheme` 并监听 `storage` 同步主题 |
| `src/index.css` | Tailwind v4 引入；九套静态配色令牌（`:root`/`.dark` 为经典灰阶，另有 8 套 `[data-theme=...]`）；第十套「自定义」由 `lib/color.ts` 运行时生成并注入 `<style>`；颗粒、光晕、磨砂变量与动画；默认过渡 150ms ease-out、`.shimmer` 流光关键帧、非 `.animate-spin` 的减少动效 CSS 规则 |
| `src/components/top-bar.tsx` | 顶栏：五个导航项、折叠搜索框（占位文案随当前详情页变化）、扫描进度、设置按钮、迷你播放器入口按钮、窗口最小化/最大化/关闭、空白区拖拽窗口 |
| `src/components/player-queue-panel.tsx` | 左列播放控制台：大封面（光晕 + `BrandCover` 回退；换图预加载后新旧双层交叉淡入 200ms，最多保留新旧两层）、进度条、传输控制（随机/循环/上一首/下一首；播放按钮按压缩放 0.94、120ms）、「队列 / 歌词」切换（页签淡入 150ms；歌词跟随播放高亮、自动滚动在减少动效时改为即时定位、编辑/下载入口）；播放中标题流光只在播放且未减少动效时运行；列宽与播放区占比可拖拽并记忆 |
| `src/components/lyrics-dialogs.tsx` | 歌词编辑器（同一对话框「纯文本 / 对轴」双模式共享状态：默认纯文本用单个多行 textarea 展示整篇歌词、一行一句、系统粘贴，下方显示共 N 行 · 未对轴 M 行；切到对轴或保存时用 LCS 按顺序匹配旧行文本保留时间，冲突时明确提示并停用保存；对轴模式显示时间戳列、未对轴行时间列留空、空格逐行打点与撤销、重新对轴、可改文本与增删行；混合保存、写标签确认）与歌词下载搜索对话框（预填曲目字段、候选来源/时长/同步标记、选中载入编辑器并停在纯文本模式） |
| `src/components/tag-edit-dialog.tsx` | 属性标签编辑对话框（单曲/多选批量）：预填当前标签、值不一致显示「多个值」；各字段为带曲库建议的输入框，艺术家/流派为 `/` 连接的多值 token 字段（流派含内置常见列表，均可自由输入）；「从文件名填充」单曲填表单、批量给逐首标题/艺术家预览；「还原为原值」恢复打开时快照；保存前确认数量与格式；不支持格式整批拒绝并列出；写入结果逐首报告（部分成功语义） |
| `src/components/views.tsx` | 全部内容视图：全部音乐、专辑网格与详情、艺术家网格与详情、流派网格与详情、播放列表列表与详情、搜索结果、空曲库引导；定义 `ViewActions` 动作契约；四个详情页共用顶栏搜索词就地过滤（专辑/艺术家/流派过滤时隐藏封面分组，播放列表保留时长汇总与批量移除/复制/移动）；`PlaylistDropOverlay` 在拖拽时浮出可投放的播放列表（滑入淡入 180ms、退出反向、投放目标高亮 150ms ease-out，进出由 `AnimatePresence` 驱动，不影响拖拽与投放逻辑） |
| `src/components/track-list.tsx` | 通用曲目行列表：多选（Ctrl/Shift）、右键菜单（播放、加入播放队列、加入播放列表、编辑标签…、资源管理器定位）、播放列表内拖拽排序、跨列表拖拽载荷（`TRACK_DRAG_MIME`）、选中变化回调、当前曲目自动滚入视区；`sortable` 时显示可排序表头（标题/艺术家/专辑/流派，视图级不持久化，切视图或切换艺术家/流派详情即重置）；曲目行悬停/选中与当前曲目标题用 150ms ease-out 颜色过渡 |
| `src/components/playlist-dialogs.tsx` | `NewPlaylistDialog`（新建播放列表）、`AddTracksDialog`（搜索并多选添加曲目，已存在项置灰）、`CopyMoveDialog`（复制/移动到其他播放列表）、`DeletePlaylistDialog`（删除确认） |
| `src/components/settings-dialog.tsx` | 设置对话框：主题模式、质感三项、界面缩放、「减少动效」开关（说明：系统「减少动态效果」或开关任一生效，加载指示保留）、音量、无缝播放（实验）开关、交叉淡化开关与时长、音乐文件夹管理（添加/移除/重扫）、关于；嵌套「高级配色」子对话框（深浅两套色板 + 界面示意） |
| `src/components/cover.tsx` | 封面缩略图；封面缺失或加载失败时回退 `BrandCover` |
| `src/components/brand-cover.tsx` | 无封面占位：按名称取色相的渐变 + 黑胶同心环 + LOCALPLAYER 字标 |
| `src/components/transport-icons.tsx` | 自绘锐角播放控制图标（播放/暂停/跳转/随机/循环/音量），替代 lucide 圆头风格 |
| `src/components/ui/` | shadcn/ui 基础组件（Button、Dialog、ContextMenu、Select、Slider、Tabs 等），只放通用样式，不含业务逻辑，不逐个展开；弹层统一 150ms ease-out，滑块/进度过渡只用颜色或 transform |
| `src/hooks/use-library.ts` | 读取曲目与音乐文件夹；订阅 `scan:progress` / `scan:done` / `library:changed`；另有 1s 轮询 `is_scanning` 兜底启动期错过的事件 |
| `src/hooks/use-player.ts` | 每 300ms 轮询 `player_state` 得到播放快照，并把所有播放命令封装成方法；主窗口与迷你窗口各自轮询同一快照 |
| `src/hooks/use-playlists.ts` | 播放列表摘要（名称、曲目数、封面）读取与刷新 |
| `src/hooks/use-color-theme.ts` | 配色方案注册表 `COLOR_THEMES`；自定义配色的生成/逐项覆盖/重置；写入 `html[data-theme]` 与 `localStorage`；监听 `storage` 事件同步另一窗口（主窗口/迷你窗）的配色改动 |
| `src/hooks/use-texture.ts` | 质感三项（噪点颗粒/封面光晕/磨砂玻璃）各四档，写入 CSS 变量 `--grain-opacity`、`--glow-opacity`、`--glass-blur` 与 `html[data-glass]` |
| `src/hooks/use-motion.tsx` | 减少动效状态：`MotionProvider` 合并系统 `prefers-reduced-motion` 与设置开关（`localStorage` 的 `localplayer.reduceMotion`，默认关），配置 motion `MotionConfig` 并写入 `html[data-reduce-motion]`；`useMotionPreference()` 返回开关、setter 与有效减少状态 |
| `src/hooks/use-zoom.ts` | 界面缩放档位（80%–150%），调用 `webview.setZoom`，支持 Ctrl `+`/`-`/`0` |
| `src/lib/api.ts` | 所有 Tauri 命令的类型化封装、前端类型定义、`coverSrc`（封面文件名 → asset URL） |
| `src/lib/library.ts` | 专辑/艺术家/流派分组、全局搜索 `searchAll` 与顶栏详情页就地过滤 `filterTracks`（纯前端派生，不落库） |
| `src/lib/tags.ts` | 属性标签纯函数：文件名解析 `parseFileName`、多值 `/` 连接与拆分、曲库建议去重、格式白名单与确认文案；测试见 `src/lib/tags.test.ts`（`pnpm test`） |
| `src/lib/color.ts` | 自定义配色推导：主色 → 深浅两套令牌、令牌清单 `TOKEN_KEYS`、CSS 变量文本生成 |
| `src/lib/format.ts` | 毫秒 → `m:ss` |
| `src/lib/lyrics.ts` | LRC 解析（多时间戳、元数据行忽略、无时间戳平铺、混合文件按文件顺序保留全部行）与当前行计算（跳过无时间行，取时间不超过播放位置的带时间行）；纯文本拆行 `splitLyricText`、LCS 时间映射 `mapLyricTimes`、时间顺序冲突检测 `firstTimeOrderConflict`；纯函数测试见 `src/lib/lyrics.test.ts`（`pnpm test`） |
| `src/lib/utils.ts` | 重导出 `cn` |

### 3.1 视图 → 入口对照

| 视图 | 进入方式 | 组件（`views.tsx`） | 数据来源 |
|------|----------|---------------------|----------|
| 全部音乐 | 顶栏「全部音乐」 | `TracksView` | `App` 传入 `tracks` |
| 搜索 | 顶栏搜索框有内容且不在详情页 | `SearchView` | `searchAll(tracks, query)` |
| 专辑 | 顶栏「专辑」 | `AlbumsView` | `groupAlbums(tracks)` |
| 专辑详情 | 点专辑卡片 | `AlbumDetailView` | `albums.find(key)`，顶栏搜索词经 `filterTracks` 就地过滤 |
| 艺术家 | 顶栏「艺术家」 | `ArtistsView` | `groupArtists(tracks)` |
| 艺术家详情 | 点艺术家 | `ArtistDetailView` | `artists.find(name)` + `artistAlbums`，过滤时隐藏专辑网格 |
| 流派 | 顶栏「流派」 | `GenresView` | `groupGenres(tracks)` |
| 流派详情 | 点流派 | `GenreDetailView` | `genres.find(name)`，顶栏搜索词就地过滤 |
| 播放列表 | 顶栏「播放列表」 | `PlaylistsView` | `use-playlists.ts` 的摘要 |
| 播放列表详情 | 双击播放列表行 | `PlaylistDetailView` | `api.playlistTracks`，顶栏搜索词就地过滤（过滤时禁用拖拽排序） |
| 空曲库引导 | 曲目为 0 | `LibraryEmpty` | `folders`、`scanning` |
| 启动加载态 | `initAppInfo()` 未完成或失败 | `App.tsx` 内联（非 `views.tsx`） | `booted`、`bootError` |
| 设置 | 顶栏齿轮按钮 | `SettingsDialog`（对话框，非视图） | 各 hook + `AppInfo` |
| 播放与队列 | 常驻左列 | `PlayerQueuePanel`（非视图） | `use-player.ts` 快照 |

## 4. Rust 后端职责

| 文件 | 职责 |
|------|------|
| `src-tauri/src/main.rs` | 进程入口，调用 `localplayer_lib::run()`；release 下隐藏控制台窗口 |
| `src-tauri/src/lib.rs` | 应用装配与命令层：`AppState`（db 路径、封面目录、播放引擎、扫描标志、退出标志、迷你窗位置与待落库标志）、全部 `#[tauri::command]`、扫描线程调度与事件发射、窗口事件（主窗口关闭到托盘、迷你窗关闭回主窗口、迷你窗移动记忆）、托盘与右键菜单、迷你窗创建/位置夹回/切换、任务栏注册（缩略图按钮 + 自定义缩略图/工具提示/窗口标题）、启动流程（建目录 → 初始化 DB → `engine.restore()` / `init_audio()` / `init_smtc()` → 管理状态 → 创建隐藏迷你窗 → 注册任务栏 → 建托盘 → 250ms tick 线程（播放引擎、任务栏按钮与当前曲目/缩略图同步、迷你窗位置落库）→ 1.2s 后触发一次扫描） |
| `src-tauri/src/player.rs` | 播放引擎：播放状态机（队列、顺序、索引、循环、随机、音量、进度）、rodio 解码与出声（同一混音器上的 A/B 两个 `Player`）、自动切歌、顺序播放时的无缝播放预挂（实验开关，见 ADR-0010）、自动切歌的交叉淡化（开关与 1–12 秒时长，见 ADR-0011）、SMTC 系统媒体控制、会话持久化与恢复；`is_playing()`、`current_track()`、`covers_dir()` 供任务栏按钮/缩略图同步轻量读取 |
| `src-tauri/src/taskbar.rs` | Windows 任务栏集成（非 Windows 平台为空操作）。**缩略图按钮**：`ITaskbarList3::ThumbBarAddButtons` / `ThumbBarUpdateButtons` 为出现在任务栏的主窗口与迷你窗添加「上一首 / 播放暂停 / 下一首」；子类化窗口过程接收 `WM_COMMAND`（`THBN_CLICKED`）并直接调用引擎方法；`WM_TASKBARBUTTONCREATED` / 显示时补加按钮；运行时用 GDI 16×16 透明 32bpp 位图 + `CreateIconIndirect` 生成图标（`Segoe Fluent Icons` → `Segoe MDL2 Assets` 官方媒体字形，`GetTextFaceW` + `GetGlyphIndicesW` 校验，两者都不可用时回退自绘白色描边字形）。**自定义缩略图**：启用 `DWMWA_FORCE_ICONIC_REPRESENTATION` + `DWMWA_HAS_ICONIC_BITMAP`，子类过程处理 `WM_DWMSENDICONICTHUMBNAIL`（`HIWORD(lParam)` 宽 / `LOWORD(lParam)` 高）与 `WM_DWMSENDICONICLIVEPREVIEWBITMAP`（客户区尺寸，超 1920 按比例缩小），纯函数 `fit_fill_rect` / `compose_cover_fit` 把封面按**自身宽高比等比缩放、完整显示不裁切**并贴满一个方向（相对更宽→左右贴边、上下按比例居中；相对更高→上下贴边、左右按比例居中；等比例→整个铺满），余下区域透明（预乘 BGRA 全 0）；`image` 解码 jpg/png/webp/bmp/gif；无封面/损坏时改用 `layout_placeholder` / `placeholder_tile` / `compose_placeholder` 输出**透明底（预乘 BGRA 全 0）+ 居中约 5% 边距的圆角方形 `icons/icon.png` 占位**（不铺满）；位图内不画标题/艺术家与底色；歌曲信息交给系统文本层：`ITaskbarList3::SetThumbnailTooltip` 与 `SetWindowTextW` 把主窗口/迷你窗窗口标题设为「标题 — 艺术家 — Localplayer」（缺省段省略，无曲目或全空为 `Localplayer`；工具提示超 259 UTF-16 码元截断并保留后缀）；无当前曲目关闭 iconic 属性回退默认窗口预览；`taskbar::sync_track` 按（id、标题、艺术家、封面）去重，变化时重设属性/工具提示/窗口标题并 `DwmInvalidateIconicBitmaps`，播放/暂停不重绘。不设任务栏进度条（见 ADR-0015、ADR-0016） |
| `src-tauri/src/db.rs` | SQLite：建表、曲目/音乐文件夹/播放列表 CRUD、`kv` 读写、WAL 模式 |
| `src-tauri/src/scan.rs` | 扫描：遍历音乐文件夹、扩展名白名单、lofty 读标签与内嵌封面、封面落盘、GBK 乱码修复、时长探测、Symphonia 编解码器探测（跳过 Opus）、增量比对与失效清理、进度回调 |
| `src-tauri/src/lyrics.rs` | 歌词：同目录同名 `.lrc` 优先（UTF-8 → GBK），缺失回退音频标签内嵌歌词（ID3v2 USLT / Vorbis LYRICS / MP4 ©lyr）；LRC 序列化（支持混合：带时间行校验严格递增并写 `[mm:ss.xx]`，无时间行写纯文本）；写 `.lrc`；写标签走「临时副本 → 读回校验 → 原子替换」 |
| `src-tauri/src/tags.rs` | 属性标签编辑：`TagPatch` 校验与归一化、支持格式判定与 lofty 实际格式探测、写标签走「临时副本 → 只替换五个键 → 读回校验 → 原子替换」并保留其他标签项（歌词/封面/音轨号/碟号/年份/注释） |
| `src-tauri/src/lyrics_online.rs` | 唯一联网模块：LRCLIB 公开搜索（只取同步歌词）、网易云非官方搜索与歌词接口；固定端点、10 秒超时、解析与错误文案；不做批量抓取 |

职责边界：
- 解码与出声只在 `player.rs`；前端不碰音频。
- SQLite 访问只在 `db.rs`；`scan.rs` 与 `player.rs` 都经它写库。
- 扫描的遍历/解析逻辑在 `scan.rs`，扫描的线程、防重入与事件在 `lib.rs`。
- 命令注册、参数转换与跨模块编排在 `lib.rs`，不放业务状态。
- 窗口与权限：`main` 由 `tauri.conf.json` 创建（无边框主窗口，权限见 `capabilities/default.json`：窗口控制、缩放、拖动、目录对话框）；`mini` 由 `lib.rs` 的 `setup` 用 `WebviewWindowBuilder` 隐藏创建（280×64、置顶、无边框、不可缩放、出现在任务栏，label `mini`），仅由 `capabilities/mini.json` 授予 `core:window:allow-start-dragging`。两窗口的关闭/显示/隐藏与位置由 Rust 侧事件与命令控制，前端不申请额外窗口权限。

## 5. 前端 ↔ Rust 边界

### 5.1 Tauri 命令表（共 41 条）

命令名以 `lib.rs` 的 `generate_handler!` 为准，与 `api.ts` 一一对应；Rust 处理函数与命令同名。

| 命令 | `api.ts` 封装 | 用途 |
|------|---------------|------|
| `list_tracks` | `api.listTracks` | 读取全部曲目（按艺术家→专辑→碟号→音轨号→标题排序） |
| `get_app_info` | `initAppInfo` | 版本号、数据目录、封面目录；同时初始化 `coverSrc` 的封面根目录 |
| `list_folders` | `api.listFolders` | 音乐文件夹列表 |
| `add_folder` | `api.addFolder` | 校验目录存在后入库，并触发扫描 |
| `remove_folder` | `api.removeFolder` | 删除音乐文件夹及其下曲目，发 `library:changed` |
| `rescan` | `api.rescan` | 触发一次扫描（按 mtime+size 增量比对，非重建） |
| `is_scanning` | `api.isScanning` | 扫描中标志，供前端轮询兜底 |
| `reveal_in_explorer` | `api.reveal` | 在资源管理器中定位曲目文件 |
| `track_lyrics` | `api.lyrics` | 按曲目 id 读取歌词：同目录 `.lrc` 优先，缺失回退内嵌歌词（路径只取自曲库，不存在返回 `null`） |
| `save_lyrics` | `api.saveLyrics` | 校验并序列化歌词行（支持混合：带时间行须严格递增并写时间戳，无时间行写纯文本）、保留原 `.lrc` 的 `[ti:]`/`[offset:]` 元数据，写同目录 `.lrc`；`writeTag` 为真时再写音频内嵌歌词，分别返回标签写入结果 |
| `search_lyrics` | `api.searchLyrics` | 在线搜索歌词：先 LRCLIB，未命中再网易云；只返回候选，不保存 |
| `netease_lyrics` | `api.neteaseLyrics` | 按网易云歌曲 id 取 LRC（只用于用户选中的单条结果） |
| `save_track_tags` | `api.saveTrackTags` | 批量写属性标签：只改补丁出现的字段（标题/艺术家/专辑/专辑艺术家/流派）；整批预检不支持格式并列出文件名（整批拒绝不写任何文件）；逐首临时副本读写校验替换，成功后同步 `tracks` 对应列与 mtime/size；逐首返回 `written / unsupported / failed{message}` |
| `player_state` | `api.state` | 播放快照：队列、当前曲目、进度、音量、循环、随机 |
| `play_queue` | `api.playQueue` | 以给定 ids 整体替换播放队列，从 `start` 开始播放 |
| `play_shuffled` | `api.playShuffled` | 打乱顺序后整体替换队列并播放 |
| `enqueue` | `api.enqueue` | 把曲目追加到播放队列末尾 |
| `toggle_play` | `api.toggle` | 播放/暂停切换 |
| `next_track` | `api.next` | 下一首（按播放顺序） |
| `prev_track` | `api.prev` | 上一首；已播放超过 3 秒时先回到本曲开头 |
| `seek` | `api.seek` | 跳转到指定毫秒 |
| `set_volume` | `api.setVolume` | 设置音量（0–1） |
| `set_repeat` | `api.setRepeat` | 循环模式：`off` / `all` / `one` |
| `set_shuffle` | `api.setShuffle` | 开关随机并重排播放顺序 |
| `set_gapless` | `api.setGapless` | 开关无缝播放（实验）；开启且随机/循环关闭时顺序播放提前预挂下一首；开启时关掉交叉淡化 |
| `set_crossfade` | `api.setCrossfade` | 开关交叉淡化并设时长（服务端 clamp 到 1–12 秒）；开启时关掉无缝播放 |
| `queue_remove` | `api.queueRemove` | 从播放队列移除指定索引 |
| `queue_jump` | `api.queueJump` | 跳转到队列中指定索引并播放 |
| `queue_clear` | `api.queueClear` | 清空播放队列 |
| `open_mini_player` | `api.openMini` | 恢复迷你窗上次位置（离屏夹回可见工作区；首次为右下角），显示并聚焦迷你窗，隐藏主窗口 |
| `close_mini_player` | `api.closeMini` | 隐藏迷你窗，显示并聚焦主窗口（播放继续）；迷你窗口的「关闭」按钮与 Alt+F4 关闭路径都走此命令 |
| `list_playlists` | `api.listPlaylists` | 播放列表摘要：名称、可见曲目数、首个封面 |
| `playlist_tracks` | `api.playlistTracks` | 播放列表条目（与曲库按路径联表，仅返回可见条目） |
| `create_playlist` | `api.createPlaylist` | 新建播放列表，可同时加入一批曲目 |
| `rename_playlist` | `api.renamePlaylist` | 重命名播放列表 |
| `delete_playlist` | `api.deletePlaylist` | 删除播放列表及其条目，返回 `{ name, paths }` 快照供撤销 |
| `restore_playlist` | `api.restorePlaylist` | 按快照恢复播放列表（名称、条目顺序、缺失文件的条目），返回新 id |
| `playlist_add` | `api.playlistAdd` | 追加曲目，返回 `{ added, skipped }`（同列表内按路径去重） |
| `playlist_move` | `api.playlistMove` | 事务内先加入目标（按路径去重）再按条目 id 从源列表移除，返回 `{ added, skipped }` |
| `playlist_remove_entries` | `api.playlistRemove` | 按条目 id 移除条目 |
| `playlist_reorder` | `api.playlistReorder` | 按传入条目 id 顺序重写 `position` |

参数命名：前端用 camelCase（如 `playlistId`、`entryIds`），Tauri 自动映射到 Rust 的 snake_case 参数（`playlist_id`、`entry_ids`）；命令名本身两侧必须逐字一致。

### 5.2 事件（Rust → 前端）

| 事件 | 载荷 | 发射处 | 前端处理 |
|------|------|--------|----------|
| `scan:progress` | `{ scanned, total }` | `lib.rs` 的 `run_scan`，每 50 个文件一次 | `use-library.ts` 显示顶栏/设置页进度 |
| `scan:done` | `ScanSummary`（`added/updated/removed/total/skipped/errors`）或 `{ error }` | `run_scan` 结束 | 刷新曲库并弹 toast（含 Opus 跳过数与解析失败数） |
| `library:changed` | 无载荷 | `remove_folder` | 重新读取曲目与文件夹 |

注意：播放状态**不走事件**，`use-player.ts` 以 300ms 轮询 `player_state`；系统媒体键由 `player.rs` 通过 souvlaki 直接接收，不经过前端。托盘菜单与任务栏缩略图按钮同样在 Rust 侧直接调用 `PlayerEngine` 方法；主窗口与迷你窗口（WebView2 多窗口共享同一主进程）共用同一个 `PlayerEngine` 与同一份 `player_state` 快照。

## 6. 数据模型

### 6.1 SQLite 表（以 `db.rs` 的建表语句为准）

| 表 | 内容 |
|----|------|
| `tracks` | 曲目。`path` 唯一；标签字段 `title`、`artist`、`album`、`album_artist`、`genre`；`track_no`/`disc_no` 可空；`duration_ms`；`cover` 为封面文件名（指向封面目录）；`mtime`+`size` 用于增量扫描比对；`added_at` |
| `folders` | 音乐文件夹，`path` 唯一 |
| `kv` | 键值表；存 `session`（播放会话 JSON）与 `mini_pos`（迷你播放窗口物理坐标 `x,y`） |
| `playlists` | 播放列表：`name`、`created_at` |
| `playlist_entries` | 播放列表条目：`playlist_id`、`path`、`position`；`UNIQUE(playlist_id, path)` 保证同列表内不重复 |

索引：`idx_tracks_path`、`idx_playlist_entries(playlist_id, position)`。

专辑、艺术家、流派**没有独立表**：它们由前端按标签聚合（`lib/library.ts`），专辑键为「专辑艺术家 + NUL + 专辑名」。

### 6.2 关键类型

Rust（`db.rs` / `player.rs` / `scan.rs` / `lyrics.rs` / `lyrics_online.rs` / `tags.rs` / `lib.rs`）与 TS（`api.ts`）基本一一对应：

| 类型 | 侧 | 含义 |
|------|----|------|
| `Track` | Rust + TS | 一条曲目记录（除 `mtime`/`size` 外的全部列） |
| `PlaylistSummary` | Rust + TS | 播放列表摘要：id、名称、可见曲目数、封面 |
| `PlaylistEntry` | Rust + TS | 条目 id（`entry_id`）+ 曲目字段（Rust 侧用 `#[serde(flatten)]`） |
| `QueueTrack` | Rust + TS | 播放队列中的曲目快照（不含专辑艺术家、流派等） |
| `Repeat` / `RepeatMode` | Rust + TS | 循环模式 `off` / `all` / `one` |
| `PlayerSnapshot` | Rust + TS | `player_state` 的返回：`playing`、`position_ms`、`volume`、`repeat`、`shuffle`、`index`、`queue`、`current` |
| `ScanSummary` | Rust + TS | 一次扫描结果：新增、更新、移除、总数、Opus 跳过数、错误列表（Rust 最多收集 50 条，前端只提示错误数量） |
| `ScanProgress` | TS | `scan:progress` 载荷 |
| `AppInfo` | Rust（`lib.rs`）+ TS | 版本、数据目录、封面目录 |
| `PlaylistAddResult` | Rust + TS | `playlist_add` / `playlist_move` 的返回值：加入数、跳过数 |
| `PlaylistSnapshot` | Rust + TS | `delete_playlist` 返回的快照：名称 + 按 `position` 排序的全部路径，供 `restore_playlist` 撤销 |
| `LyricLine`（Rust）/ `NewLyricLine`（TS） | Rust + TS | `save_lyrics` 的输入行：毫秒时间 + 文本（`time = -1` 表示无时间戳）；Rust 对带时间戳的行校验严格递增，无时间戳行原样写文本 |
| `TagWriteResult` | Rust + TS | 标签写入结果：`written` / `unsupported` / `failed{message}` |
| `SaveLyricsResult` | Rust + TS | `save_lyrics` 返回：`.lrc` 路径 + 可空的标签写入结果 |
| `LyricsCandidate` | Rust + TS | 在线歌词候选：来源、id、标题、艺术家、专辑、时长、是否含时间戳（网易云为 `null`）、可空的歌词文本 |
| `TrackTagEdit` / `TagPatch` | Rust + TS | `save_track_tags` 的输入：曲目 id + 可空字段 `title/artist/album/album_artist/genre`（只出现改动过的字段）；Rust 侧字段扁平进 `TrackTagEdit` |
| `TagEditItem` / `TagEditResult` | Rust（`TagEditItem` + `TagEditOutcome`）+ TS | `save_track_tags` 的逐首结果（id、文件名、`written` / `unsupported` / `failed{message}`）与成功/失败计数 |

## 7. 五条核心数据流

### 7.1 扫描入库（`scan.rs` → `db.rs` → 前端刷新）

1. 触发：启动 1.2 秒后自动扫描（`setup` 内直接调 `run_scan`，不置扫描标志）；`add_folder` 之后；用户点「重新扫描全部」。
2. `add_folder` / `rescan` 走 `lib.rs::spawn_scan`，用 `AtomicBool` 防重入；启动扫描绕过该标志，所以启动扫描期间 `is_scanning` 为 false，且理论上可与一次 `add_folder` 扫描并发（已知小瑕疵，改扫描调度时留意）。
3. `scan::scan`：读取 `folders` → 先统计总文件数 → `WalkDir` 遍历（不跟随符号链接）→ 扩展名白名单 `SUPPORTED_EXTS` → 与 `existing_meta`（path → mtime+size）比对，未变化跳过。
4. 变化文件先做 Opus 探测：`.ogg`/`.oga`/`.m4a`/`.mp4`/`.caf` 用 Symphonia 读出实际编解码器，命中 Opus 就计入 `skipped` 且不加入 `seen`（旧记录随后按清理逻辑移除）；未变化的 `.ogg`/`.oga` 也会探测，确保旧版本误入库的 Opus 条目被清掉。其余变化文件交给 `parse_and_store`：lofty 读标签（缺失回退文件名与「未知艺术家/专辑/流派」常量）、`fix_text` 修复 GBK 乱码、内嵌封面按内容哈希存为 `covers/<hash>.<ext>`、无法解析的文件计入 `errors` 不入库，最后 `db::upsert_track` 按 path 写入或更新。
5. 清理：不在本次 `seen` 集合、且位于「仍然存在的音乐文件夹」下的曲目行删除；离线文件夹（路径不存在）下的曲目保留。
6. 过程发 `scan:progress`；结束发 `scan:done`（成功为 `ScanSummary`，失败为 `{ error }`）；一个音乐文件夹都没有时直接返回，不发事件。
7. 前端 `use-library.ts` 收到事件后 `refresh()` 重新 `list_tracks` + `list_folders`；1 秒一次的 `is_scanning` 轮询用于兜底。

### 7.2 播放（`player.rs` 状态真相源 → 快照 → `use-player.ts`）

1. `PlayerEngine` 的 `Inner` 是唯一真相源：队列、播放顺序 `order`、当前位置、循环、随机、音量、`playing`/`loaded`。
2. 前端所有播放动作都是命令：`lib.rs` 的 `resolve_queue` 把 ids 经 `db::tracks_by_ids` 解析为 `QueueTrack`，再调用引擎方法。
3. `play_queue` 先建 `order`（随机时做 Fisher–Yates 洗牌并把起始曲目提到首位），`load_track` 才打开文件、用 rodio 解码并 append 到播放器。
4. 无缝播放（实验开关且随机关闭、循环为 off）：`load_track` 之后 `preload_next` 把下一首解码并 append 到同一个 rodio `Player`，曲间由 rodio 队列直接衔接；`tick` 用 `get_pos` 回落（新音源从 0 开始）识别交界，切换 `index`/`order_pos` 并继续预挂下一首。`pending` 记录已预挂的队列索引，任何队列/模式/开关变化都会丢弃或重建它（预挂音源无法单独移除，必要时重载当前曲目）。其他情况 `pending` 恒为 `None`，完全走原有 `advance_auto`。
5. 交叉淡化（开关开启、1–12 秒可调，与无缝播放互斥）：`tick` 在「开关开启、正在播放、循环不是单曲、下一首不是当前曲目、当前曲目比淡化时长更长、剩余时间已进窗口」时开始淡化——新曲解码后挂到另一个 `Player`（两个槽位 A/B 交替，见 ADR-0011），一开始就把索引/顺序位/进度/SMTC 切到新曲，旧曲留在原槽位淡出；增益斜坡由内部音源 `Fade` 按样本线性插值，`fade_end_ms` 按播放位置判定收尾。手动切歌、`seek`、暂停、队列增删/清空、切换开关都走 `end_fade` 立即收尾（旧音源 30ms 淡出后停）。
6. `lib.rs` 的后台线程每 250ms 调 `engine.tick()`：把 rodio 实际播放位置写回 `position_ms`；播放器播完且 `playing` 时 `advance_auto()` 按循环/随机规则切歌（打不开的文件跳过）；每 20 个 tick（约 5 秒）把会话写入 `kv["session"]`。
7. 前端 `use-player.ts` 每 300ms 调 `player_state` 取 `PlayerSnapshot`；`PlayerQueuePanel` 与各视图据此渲染。进度条拖动先在本地预览，松手才 `seek`。
8. SMTC（souvlaki）在 `player.rs` 内接收系统媒体键（播放/暂停/切歌/跳转/音量），并同步曲目信息与播放状态。
9. 托盘右键菜单（播放/暂停、上一首、下一首）与任务栏缩略图按钮（上一首、播放暂停、下一首）在 Rust 侧直接调用同一套 `PlayerEngine` 方法（`toggle` / `prev` / `next`），不经过前端；250ms tick 线程比较 `is_playing()` 变化后调用 `taskbar::sync_playing` 刷新主窗口与迷你窗任务栏按钮的播放/暂停图标。
10. 任务栏缩略图（主窗口与迷你窗）：250ms tick 线程每拍调用 `taskbar::sync_track(engine.current_track())`；`taskbar.rs` 按（id、标题、艺术家、封面）去重，变化时对已注册窗口更新 `ITaskbarList3::SetThumbnailTooltip` 与 `SetWindowTextW` 窗口标题（均为「标题 — 艺术家 — Localplayer」，无曲目为 `Localplayer`）、开关 `DWMWA_FORCE_ICONIC_REPRESENTATION` / `DWMWA_HAS_ICONIC_BITMAP` 并调用 `DwmInvalidateIconicBitmaps`。DWM 随后在子类窗口中发 `WM_DWMSENDICONICTHUMBNAIL` / `WM_DWMSENDICONICLIVEPREVIEWBITMAP`：`taskbar.rs` 读 `engine.current_track()`、`engine.covers_dir()` 与封面文件（最近一张解码结果有缓存；失败则用内嵌 `icons/icon.png` 占位），用纯函数 `fit_fill_rect` / `compose_cover_fit` 把封面按自身比例等比缩放、完整显示不裁切并贴满一个方向（相对更宽→左右贴边、相对更高→上下贴边、等比例→整个铺满，余下区域透明、预乘 BGRA 全 0；无文字无底色），无封面/缺失/损坏时改用 `layout_placeholder` / `compose_placeholder` 输出透明底（预乘 BGRA 全 0）+ 居中圆角方形应用图标占位（不铺满），经 `DwmSetIconicThumbnail` / `DwmSetIconicLivePreviewBitmap` 提交并立即 `DeleteObject`。无当前曲目时关闭 iconic 属性回退默认窗口预览，工具提示与窗口标题回到 `Localplayer`；播放/暂停切换不改变位图内容，不触发重绘；缩略图生成或提交失败时输出一次日志并关闭 iconic 属性回退默认预览（下次切歌/窗口显示/`TaskbarButtonCreated` 重试），实时预览失败只忽略本次请求，均不影响窗口、播放与缩略图按钮。

### 7.3 播放列表（按文件路径关联曲库，见 ADR-0008）

1. 写入：`create_playlist` 先建列表再按 ids→paths 追加；`playlist_add` 用 `INSERT OR IGNORE` + 递增 `position`，返回加入/跳过数量；`playlist_remove_entries`、`playlist_reorder` 直接改条目；`playlist_move` 在事务内先加入目标再从源列表移除，失败整体回滚。
2. 读取：`playlist_tracks` 用 `playlist_entries JOIN tracks ON path = path`，文件暂时缺失的条目保留在表里但不显示、不播放；`list_playlists` 的曲目数与封面同样只统计联表命中的曲目。
3. 前端：`use-playlists.ts` 提供摘要；`PlaylistDetailView`（在 `views.tsx`）自行加载条目，顶栏搜索词经 `filterTracks` 就地过滤（标题/艺术家/专辑/流派/路径，过滤时禁用拖拽排序并提示），显示总时长与选中数汇总，拖拽排序先乐观更新再调用 `playlist_reorder`，失败时重新加载；`AddTracksDialog`（`playlist-dialogs.tsx`）把已在列表内的曲目按路径置灰。
4. 「播放全部 / 随机播放」整体替换播放队列（`play_queue` / `play_shuffled`），「加入队列」追加到队尾（`enqueue`）；两者都不改写播放列表内容；播放列表详情在过滤状态下只作用于当前可见条目。
5. 批量操作：详情页多选后，`CopyMoveDialog` 复制走 `playlist_add`（曲目 id，按路径去重），移动走 `playlist_move`（条目 id，事务内加入+移除）；拖拽任意曲目列表中的曲目时，`App` 在左侧浮出 `PlaylistDropOverlay`，放下即按曲目 id 走 `playlist_add`。
6. 删除与撤销：`delete_playlist` 在事务内读出名称与全部路径（含缺失文件的条目）后删除；toast 的「撤销」调用 `restore_playlist` 按快照重建（恢复为新 id）。前端只保留最近一次删除的快照，连续删除时以最后一次为准。

### 7.4 歌词（读取 → 编辑/对轴 → 保存 → 在线下载）

1. **读取**：`PlayerQueuePanel` 的「歌词」页监听当前曲目 id 变化，调用 `api.lyrics(id)`；切歌、保存后都重新读取。`lib.rs` 的 `track_lyrics` 只按 id 查库取路径（`db::tracks_by_ids`），不接受前端传任意路径；`lyrics::read_for_audio` 在同目录找同名 `.lrc`（扩展名/文件名不区分大小写），先按 UTF-8（去 BOM）解码，失败回退 GBK；没有 `.lrc` 时读音频标签内嵌歌词（先 `Lyrics`，再 ID3v2 的 `UnsyncLyrics`）。
2. **显示**：前端 `lib/lyrics.ts` 解析时间戳（一行多时间戳展开、`[ti:]` 等元数据行忽略），按 300ms 播放快照算当前行并高亮、自动滚动居中；点击行调用 `seek`；混合文件按文件顺序保留全部行，无时间戳行静态显示、不参与高亮与点击跳转，当前行取「最后一个时间不超过播放位置」的带时间行；纯无时间戳歌词全文平铺，无歌词显示空态提示与「编辑 / 下载歌词」入口。
3. **编辑与对轴**（`lyrics-dialogs.tsx`）：面板「编辑」或下载歌词选中后打开同一个对话框，默认停在「纯文本」模式：把当前歌词解析为可编辑行（时间戳 + 文本，无时间戳为 null），在一个多行 textarea 里按「一行一句」展示整篇歌词（去掉首尾空白、忽略空行；系统粘贴直接可用），下方显示「共 N 行 · 未对轴 M 行」。进入纯文本模式时已有时间戳只隐藏不清除；不改文本切回对轴时全部时间原样保留。切到「对轴」或保存时，用 LCS 按顺序匹配旧行与新文本：相同且顺序对应的行保留原时间，改动/新增行无时间，删除行时间丢弃；映射后带时间行不再严格递增时停用保存并提示冲突行。原 `.lrc` 的元数据行保留但不显示。切到「对轴」模式（不 seek、不改变播放）才显示逐行输入框与时间戳列（未对轴行时间列留空，打点后填入）并启用空格打点：空格读取最新 `player_state` 把当前播放位置记到待打点行并前进；「撤销打点」回退上一处；界面显示已打/总行数；对轴模式里仍可改文本、加删行；打早了也直接覆盖当前行（保存前再校验递增）；「重新对轴」seek 到 0、必要时开始播放，并从第 1 行重新打点。切歌后编辑窗冻结在原曲目、对轴退回纯文本并禁用「对轴」。
4. **保存**：`api.saveLyrics(id, lines, writeTag, header)` → `save_lyrics` 用 `serialize_lrc_with_header` 保留原 `.lrc` 的 `[ti:]`/`[offset:]` 等元数据行，并按行序列化混合格式：带时间戳的行生成 `[mm:ss.xx]`（UTF-8、毫秒截断到 10ms）且彼此严格递增，无时间戳行（`time = -1`）写成纯文本行。纯文本模式提交 LCS 映射后的每行时间（未对轴行 -1），底部提示「保存时保留各行现有时间，未对轴行不带时间」；映射后时间顺序冲突时显示冲突提示并禁用保存。对轴模式在前端要求每行有时间戳且严格递增。→ 先写临时文件再替换同目录同名 `.lrc`（已有大小写不同的同名 `.lrc` 则覆盖它）→ 用户确认后 `lyrics::write_embedded` 写标签：只对 lofty 识别出的 MPEG / FLAC / Vorbis / MP4 生效（USLT / LYRICS / ©lyr），其他格式返回 `unsupported`。标签写入先复制到同目录临时文件，在副本上清掉旧的两种歌词键再写入并保存，重新读回校验一致后用 `fs::rename` 替换原文件；失败删除临时文件、原文件不变。结果分 `written / unsupported / failed` 提示，`.lrc` 已写成功时标签失败不影响歌词文件。
5. **在线下载**：面板「下载歌词」打开搜索对话框，预填当前曲目标题、艺术家、专辑、时长且都可改（改编歌曲找原曲）。`search_lyrics` 在 Rust 侧先查 LRCLIB 公开搜索接口（只保留含 `syncedLyrics` 的非伴奏结果，按时长差排序），未命中再查网易云非官方搜索接口；选中 LRCLIB 候选直接用返回的歌词载入编辑器，选中网易云候选时再调 `netease_lyrics` 取 LRC。全程只有用户点「搜索」/选中时才联网，固定端点、10 秒超时，不上传曲库或其他用户数据；选中后只载入编辑器（停在纯文本模式），不自动保存。失败时提示网络/超时/未找到，用户可改用手动编辑或现有 `.lrc`。

### 7.5 属性标签编辑（标签补丁 → 文件写入 → 曲库同步）

1. **入口**：`TrackList` 右键菜单「编辑标签…」把当前选中曲目交给 `App` 的 `actions.editTags`，`App` 打开 `TagEditDialog`，曲库建议来自全量 `tracks`。单曲预填当前标签；多选时共同值直接显示、不一致的字段显示「多个值」。表单状态在对话框内以打开时快照为基线，「还原为原值」恢复该快照。
2. **从文件名填充**：`lib/tags.ts` 的 `parseFileName` 为纯函数。单曲把解析结果写入表单；多选时逐首解析，只生成标题与艺术家两列可编辑预览（识别不出艺术家时保留原值），其余字段不动。
3. **组装补丁**：提交时只为改动的字段生成 `TrackTagEdit`（标题/艺术家/专辑/专辑艺术家/流派，艺术家与流派以 `/` 连接），未改字段不出现；同一批中完全没有改动的曲目不带补丁。保存前在对话框内进入确认步骤，显示将修改的文件数与格式列表，取消不写。
4. **整批预检**：前端先用 `isEditableTagPath` 检查选中曲目，发现 WAV 等不支持格式时显示文件名并停用保存；后端 `apply_tag_edits` 再次按扩展名与 lofty 实际格式探测整批检查，任一不支持则返回错误并列出文件名，不写任何文件。
5. **逐首写入与同步**：`tags::write_tags` 在临时副本上只替换五个键、读回校验一致后 `rename` 替换原文件，保留内嵌歌词/封面/音轨号/碟号/年份/注释；成功后取新文件的 mtime/size，`db::update_track_tags` 只更新补丁字段与 mtime/size。失败（只读、锁定、损坏、校验/替换失败）逐首记录，原文件与曲库保持原状。
6. **结果与刷新**：`save_track_tags` 返回 `{ succeeded, failed, items }`。全部成功时前端 toast 提示并关闭对话框；有失败时在对话框内逐首列出结果并说明部分成功语义。只要有成功项，`App` 调用 `refresh()` 重新读取曲目与文件夹，曲目列表、专辑、艺术家、流派、搜索随之更新；播放列表详情在 `libraryTracks` 变化时重新加载条目（`PlaylistDetailView` 的 effect 依赖），保持同步。

## 8. 状态与持久化

| 状态 | 存放位置 | 重启后 |
|------|----------|--------|
| 曲目、音乐文件夹 | SQLite `tracks` / `folders` | 保留；启动增量扫描对齐磁盘 |
| 播放列表与条目 | SQLite `playlists` / `playlist_entries` | 保留 |
| 播放队列、当前曲目、进度、循环、随机、音量 | SQLite `kv["session"]` | `restore()` 恢复队列、当前曲目、进度、模式与音量；恢复后为暂停态（`playing=false`、`loaded=false`），点播放才真正加载文件 |
| 迷你播放窗口位置 | SQLite `kv["mini_pos"]`（物理坐标 `x,y`） | 保留；`WindowEvent::Moved` 先更新内存，由 250ms tick 线程防抖落库（托盘退出前补写）；再次打开时恢复，离屏/越界夹回可见显示器工作区，首开默认主显示器右下角 |
| 主题模式（深/浅/跟随系统） | `localStorage`（`next-themes` 的 `theme` 键） | 保留 |
| 配色方案 / 自定义配色 | `localStorage`：`localplayer.colorTheme`、`localplayer.customTheme` | 保留 |
| 质感三项 | `localStorage`：`localplayer.texture` | 保留 |
| 减少动效开关 | `localStorage`：`localplayer.reduceMotion`（默认关闭） | 保留；与系统 `prefers-reduced-motion` 任一生效即减少动效 |
| 界面缩放 | `localStorage`：`localplayer.zoom` | 保留 |
| 无缝播放（实验）开关 | `localStorage`：`localplayer.gapless` | 保留；前端启动时经 `set_gapless` 同步给播放引擎（引擎内默认关闭）。开启交叉淡化时自动置 0 |
| 交叉淡化开关与时长 | `localStorage`：`localplayer.crossfade`、`localplayer.crossfadeSecs` | 保留；前端启动时经 `set_crossfade` 同步给播放引擎（引擎内默认关闭，时长默认 3 秒、服务端 clamp 到 1–12） |
| 左列宽度、播放区占比 | `localStorage`：`localplayer.queueWidth`、`localplayer.playerPct` | 保留 |
| 当前视图、导航历史、搜索词、选中行、列头排序、对话框开关 | 前端组件 `useState` | 不保留（回到「全部音乐」与默认顺序） |
| 歌词编辑草稿、对轴打点、下载搜索结果 | 前端组件 `useState` | 不保留（关闭对话框即丢弃；保存后写 `.lrc` 与可选的内嵌标签） |
| 标签编辑表单、逐首填充预览、确认步骤与写入结果 | 前端组件 `useState` | 不保留；确认写入后写音频文件与 SQLite，界面经 `refresh()` 更新 |

## 9. 常见改动入口

| 想改什么 | 先看 | 通常要连带改 |
|----------|------|--------------|
| 加一个视图 | `App.tsx` 的 `View` 联合类型、`navKindOf`、`content` 分支；`top-bar.tsx` 的 `items` 与 `NavKind`；`views.tsx` 新组件；`lib/library.ts` 分组 | `ViewActions` 动作契约、`App` 传给视图的 props |
| 改播放逻辑（切歌/循环/随机/音量） | `player.rs`（状态机与 `advance_auto`）、`lib.rs` 命令层 | `use-player.ts`、`player-queue-panel.tsx`、`api.ts` 类型 |
| 改无缝播放 | `player.rs` 的 `gapless_ready` / `preload_next` / `tick` 交界处理、`lib.rs` 的 `set_gapless` | `settings-dialog.tsx` 开关、`App.tsx` 的 localStorage 状态、`api.ts`、ADR-0010 |
| 改交叉淡化 | `player.rs` 的 `fade_due` / `maybe_fade` / `start_fade` / `end_fade` / `finish_fade`、`Fade` 与 `Players`（双 Player 槽位）、`lib.rs` 的 `set_crossfade` | `settings-dialog.tsx` 开关与时长滑杆、`App.tsx` 的 localStorage 状态与互斥、`api.ts`、ADR-0011 |
| 改顶栏搜索/详情页过滤 | `App.tsx` 的 `inDetail` 与 `searchPlaceholder`、`lib/library.ts` 的 `filterTracks` | `top-bar.tsx` 占位文案、`views.tsx` 各详情页的 `filter` 属性与可见条目 |
| 改设置项 | `settings-dialog.tsx` + 对应 hook 的 `localStorage` 键 | `App.tsx` 的传参与状态 |
| 改界面动效 / 减少动效 | `src/hooks/use-motion.tsx`、`src/index.css`（默认过渡、shimmer、减少动效规则）、`App.tsx` / `player-queue-panel.tsx` / `views.tsx` 的 motion 用法、`src/components/ui/` 弹层时长缓动 | `settings-dialog.tsx` 的「减少动效」开关；新增动画需同时尊重系统与设置两路减少动效，加载指示用 `.animate-spin`；ADR-0014 |
| 改主题模式（深/浅/跟随系统） | `settings-dialog.tsx` 的 `themeOptions`、`main.tsx` 的 `ThemeProvider` | `index.css` 的 `.dark` 与 `[data-theme]` 规则 |
| 改右下角悬浮播放组 | `App.tsx` 的 `floatingTracks`、`fabOpen` 与 JSX 末尾按钮组 | 搜索/曲目视图的 `onPlay`/`playShuffled` |
| 改配色与质感 | `index.css` 令牌、`lib/color.ts` 推导、`use-color-theme.ts`、`use-texture.ts`、`settings-dialog.tsx` 高级配色 | `COLOR_THEMES` 注册表、`[data-theme]` 样式块 |
| 改右键菜单 | `track-list.tsx` 的 `ContextMenu`；播放列表行的菜单在 `views.tsx` 的 `PlaylistsView` | `api.playlist*`、`actions.editTags` 与 `ViewActions` |
| 改扫描规则（格式、标签、封面、清理） | `scan.rs`（`SUPPORTED_EXTS`、`parse_and_store`、`extract_cover`、`fix_text`、失效清理）、`db.rs` | `scan:done` 的 toast 文案 |
| 加/改 Tauri 命令 | `lib.rs` 的 `#[tauri::command]` 与 `generate_handler!` | `api.ts` 封装与类型、调用它的 hook/组件 |
| 改曲目列表列、多选、表头排序、拖拽排序 | `track-list.tsx`（`cols`、`sortable`、`rowClick`、拖拽处理） | `views.tsx` 传入的 `showArtist/showAlbum/showGenre` 与 `sortable`（仅全部音乐/搜索/艺术家详情/流派详情） |
| 改歌词面板、`.lrc` 解析、编辑/对轴/下载 | `player-queue-panel.tsx` 的 `LyricsPanel`、`lyrics-dialogs.tsx`、`lib/lyrics.ts`、`lyrics.rs`、`lyrics_online.rs`、`lib.rs` 的歌词命令 | `api.ts` 的歌词封装与类型、`GLOSSARY.md` 的「歌词 / 内嵌歌词 / 对轴」、ADR-0012 |
| 改属性标签编辑（字段、建议、文件名填充、批量语义） | `tag-edit-dialog.tsx`、`lib/tags.ts`、`tags.rs`、`lib.rs` 的 `apply_tag_edits` / `save_track_tags` | `api.ts` 的 `TrackTagEdit` / `saveTrackTags`、`db.rs` 的 `update_track_tags`、`track-list.tsx` 的「编辑标签…」、`views.tsx` 的 `onEditTags`、`GLOSSARY.md` 的「属性标签」、ADR-0013 |
| 改顶栏、窗口按钮、拖拽区 | `top-bar.tsx`、`tauri.conf.json`（无边框窗口；HTML5 拖拽依赖 `dragDropEnabled: false`）、`src-tauri/capabilities/default.json`（窗口/缩放/对话框权限） | 左列全高布局（ADR-0007） |
| 改托盘、关闭到托盘、迷你播放窗口、任务栏按钮/缩略图/工具提示/窗口标题 | `lib.rs` 的 `build_tray` / `show_main` / `toggle_main_from_tray` / `quit_app` / `open_mini_player` / `close_mini_player` / `place_mini` / `on_window_event` 与 tick 线程；`src-tauri/src/taskbar.rs`（按钮、DWM iconic 消息、封面按比例贴边缩放/占位布局合成纯函数、工具提示与 `SetWindowTextW` 标题同步、封面解码缓存）；`src/mini.tsx`、`src/main.tsx`、`top-bar.tsx` | `capabilities/mini.json`（迷你窗最小权限）、`api.ts` 的 `openMini`/`closeMini`、`use-color-theme.ts` 的跨窗口同步、`GLOSSARY.md` 的「托盘图标 / 迷你播放窗口 / 任务栏缩略图」、ADR-0015、ADR-0016 |
| 改播放列表结构 | `db.rs` 的 `playlist_*`、`lib.rs` 命令、`views.tsx` 的 `PlaylistDetailView`、`playlist-dialogs.tsx` | ADR-0008 的路径关联约定 |
| 改启动流程、数据目录、SMTC 初始化 | `lib.rs` 的 `run()` / `setup`、`player.rs` 的 `init_smtc` | `tauri.conf.json` 的 asset 协议 scope |

## 10. 术语与决策

- 术语：以仓库根 `GLOSSARY.md` 为准（曲目、曲库、专辑、艺术家、流派、属性标签、内嵌封面、歌词、内嵌歌词、对轴、播放队列、播放列表、音乐文件夹、扫描、无缝播放、交叉淡化、配色方案、强调色、自定义配色、质感、减少动效、迷你播放窗口、托盘图标、任务栏缩略图）。
- 决策：见 `docs/adr/`。
  - 0001 桌面壳采用 Tauri 2
  - 0002 音频解码与出声都在 Rust 端
  - 0003 曲库持久化用 SQLite（rusqlite），元数据用 lofty
  - 0004 v1 范围边界
  - 0007 左列全高、搜索折叠、自适应封面与可调播放区
  - 0008 播放列表按文件路径关联曲库
  - 0009 v1.x 范围调整：开放本地歌词与列头排序，Opus 扫描时跳过
  - 0010 顶栏统一搜索与无缝播放（实验）原型
  - 0011 交叉淡化：只作用于自动切歌，与无缝播放互斥
  - 0012 歌词下载、编辑与重新对轴：联网例外、来源合规、侧文件 + 标签写入
  - 0013 属性标签编辑：五个字段、`/` 连接多值、批量只改改动字段、临时副本校验替换、整批拒绝与部分成功
  - 0014 界面动效系统：引入 motion、克制动效与「系统或设置」双路减少动效
  - 0015 托盘图标、关闭到托盘、切换式迷你播放窗口与任务栏缩略图按钮：退出语义、位置记忆、Win32 子类化与窗口/权限边界
  - 0016 任务栏缩略图与实时预览：DWM iconic representation + 有封面时按自身比例等比缩放贴满一个方向（不裁切，余下透明）、无封面时透明底居中占位图标、歌曲信息交给系统文本层（工具提示与窗口标题同格式）、无曲目回退、工具提示截断与封面解码依赖

未确认项：`scripts/drive.mjs` 连接 `127.0.0.1:9222` 的 WebView2 远程调试端口，但仓库内没有说明如何以该端口启动应用（通常需要设置 WebView2 的附加浏览器参数），如要长期使用建议补一条启动命令。

维护约定：改动触及文件职责、模块边界、Tauri 命令/事件或数据流时，在同一会话内更新本文件；发现本文件与代码不一致时以代码为准并修正本文件。
