# 系统集成：托盘图标、关闭到托盘、切换式迷你播放窗口与任务栏缩略图按钮

此前 Localplayer 只有一个无边框主窗口：没有托盘，关闭主窗口即退出并停止播放，没有迷你播放窗口，也没有 Windows 任务栏缩略图播放按钮。本次新增三项系统集成能力，同时保持单一 `PlayerEngine`、单一播放状态与现有视觉风格。本 ADR 记录退出语义、窗口切换与位置记忆、Win32 任务栏按钮的实现边界，以及窗口/权限与依赖约束。

**决策一：托盘图标常驻；关闭主窗口只隐藏到托盘；托盘「退出」是唯一真正退出入口。**
- 启用 Tauri `tray-icon` 特性，用 `TrayIconBuilder` 创建常驻托盘（id `main-tray`），图标取 `app.default_window_icon()`（应用现有图标资源），提示文字 `Localplayer`；`show_menu_on_left_click(false)`，左键点击由托盘事件处理，右键弹出原生菜单。
- 左键单击：主窗口可见则隐藏；不可见则显示并聚焦主窗口（先 `unminimize`），若迷你窗正在显示则隐藏迷你窗回到主窗口。
- 右键菜单固定为：`播放 / 暂停`（单项切换）、`上一首`、`下一首`、分隔线、`显示主窗口`、`退出`。播放控制项直接调用 `AppState.engine` 的 `toggle` / `prev` / `next`（与 `lib.rs` 命令层同一套引擎方法，不复制规则）；「显示主窗口」复用与左键相同的显示流程。
- 全局 `on_window_event` 拦截主窗口 `CloseRequested`：未处于退出流程时 `prevent_close()` 并 `window.hide()`，播放引擎与后台 tick 线程继续运行。顶栏关闭按钮（`win.close()`）与 Alt+F4 都走这一条路径。
- `AppState` 增加 `exiting: AtomicBool`。托盘「退出」先把 `exiting` 置真、补写尚未落库的迷你窗位置，再调用 `app.exit(0)`；`CloseRequested` 处理看到退出标志时放行关闭，避免把退出再次变成隐藏。应用启动或从托盘恢复时主窗口照常显示。

**决策二：迷你播放窗口是独立的置顶无边框小窗，与主窗口切换显示、共享同一播放引擎，并记忆位置。**
- 迷你窗（label `mini`）在 `setup` 中用 `WebviewWindowBuilder` 以 `visible(false)` 隐藏创建一次：固定 `280×64` 逻辑尺寸（`inner_size`、`min_inner_size`、`max_inner_size` 同步，`resizable(false)`、`maximizable(false)`、`minimizable(false)`、`decorations(false)`、`always_on_top(true)`、`skip_taskbar(false)`（会出现在任务栏并获得缩略图按钮）），URL 与主窗口同为 `index.html`。关闭迷你窗只做隐藏（`prevent_close` + `hide`）并显示主窗口，不销毁 WebView，后续打开只是位置恢复与显示/隐藏切换。
- 入口在主窗口顶栏右上角、设置按钮旁（`PictureInPicture2` 图标，`aria-label="迷你播放器"`），调用新增命令 `open_mini_player`：恢复/夹回位置、`show` + `set_focus` 迷你窗、隐藏主窗口，保证两窗不同时显示。`close_mini_player` 供迷你窗「关闭」按钮与 Alt+F4 的关闭路径使用：隐藏迷你窗并显示、聚焦主窗口；不触碰播放引擎，所以关闭迷你窗不影响播放。回主窗口还可经托盘左键或「显示主窗口」。
- 前端入口按窗口 label 分流：`src/main.tsx` 用 `getCurrentWindow().label === "mini"` 判断，动态 `import("./mini")` 只挂载 `MiniPlayer`（包 `MotionProvider` 以读取「系统或设置」减少动效），主窗口才动态加载完整 `App`（Vite 独立小分块，不挂载曲库、对话框与完整 App）。`MiniPlayer` 复用 `Cover`（缺失回退 `BrandCover`）、`transport-icons`、`ui/slider`、`formatTime` 与 `use-player` 的 300ms `player_state` 轮询及现有播放命令，不引入第二份播放状态；主窗口与迷你窗共用同一 WebView2 主进程内的同一个 `PlayerEngine`。
- 迷你窗内容分两态：
  - 未悬停（默认）：左侧约 46px 圆角封面，中间截断且水平居中的标题与艺术家（信息区高 36px，垂直居中于 64px 窗口）；窗口最右侧固定一个 20px `icon-xs`「关闭」按钮，始终可见；不显示进度条与时间文字，64px 高度内不裁切。
  - 悬停（交叉淡变）：`group` 根节点（整窗悬停）在 `group-hover` 时，信息区（封面右侧，`relative` 高 36px）里的标题/艺术家整体渐隐到 `opacity: 0`（150ms `transition-opacity`），同时信息区内的上一首 / 播放暂停 / 下一首控件层 `opacity: 0→1` 并变为 `visible`（150ms `transition-[opacity,visibility]`）；移出时反向。文字与控件两层均读取 `useMotionPreference().reduced`，减少动效时用 `transition-none` 即时切换。不再用 `bg-background/85` 遮罩盖住文字，交叉淡变结束后信息文字完全不可见、无残留。三键居中（28px 按钮，复用 `transport-icons`，播放按钮 `active:scale-[0.94]`）。
  - 固定关闭按钮：位于信息区之外的窗口最右侧，始终可见、可点，不随悬停淡入淡出，也不随三键位置移动；点击即走 `close_mini_player` 隐藏迷你窗并回主窗口（播放继续）。中间信息区相应收窄（约 176px），三键仍在其中居中。
  - 悬停控件层自身 `pointer-events-none`，三键仅在悬停时启用 `pointer-events`（`pointer-events-none group-hover:pointer-events-auto`）；未悬停时按钮不可点，淡出结束后设回 `visibility:hidden`（不进入 Tab 顺序）。空白区仍可经底层的 `data-tauri-drag-region` 拖动窗口；36px 信息区可完整容纳 28px 三键，不裁切。
  - 拖动属性直接落在空白容器、封面外层与文字节点（按钮不挂，避免抢占交互）；主题同步与减少动效仍沿用现有 Provider 与 `storage` 监听。
- 主题一致性：迷你窗同样包在 `next-themes` 的 `ThemeProvider` 中并调用 `useColorTheme`；`use-color-theme.ts` 监听 `storage` 事件同步另一窗口的配色方案与自定义配色改动，迷你窗监听 `theme` 键同步深/浅模式。
- 位置记忆存 SQLite `kv["mini_pos"]`（物理坐标 `"x,y"`），与应用其余持久化一致，不新增配置文件格式。`WindowEvent::Moved`（仅 `mini`）先更新 `AppState.mini_pos` 并置脏标志，由既有 250ms tick 线程每拍检查并落库（拖动过程中的连续 `Moved` 被自然合并，约 250ms 内落盘一次），托盘退出前如仍脏则补写。
- 打开时由 `place_mini` 计算目标物理坐标：使用各显示器 `work_area()` 与缩放系数。保存位置完整落在某个显示器工作区内则原样恢复（包括左侧副屏的负坐标）；否则夹回与之重叠面积最大的工作区（把窗口完整夹进工作区边界）；完全离屏（如副屏已断开）时回到主显示器。首次打开（无保存值）放在主显示器工作区右下角，留 16 逻辑像素边距；无显示器信息时退回 `(100, 100)`。夹后的位置会在显示前 `set_position`，并随下一次 `Moved` 写回。
- 「首开」与「上次位置」都在主窗口隐藏前完成定位，避免窗口先出现在旧位置再跳动。

**决策三：任务栏缩略图按钮用 Win32 `ITaskbarList3` 实现，运行时生成图标并子类化窗口过程。**
- 新增 `src-tauri/src/taskbar.rs`（非 Windows 平台为空操作）。主窗口与迷你窗创建后各自调用 `taskbar::register(hwnd, engine)`：通过 `CoCreateInstance` 创建 `ITaskbarList3`（`CLSID_TaskbarList`），调用 `ThumbBarAddButtons` 添加三个按钮：`上一首`、`播放 / 暂停`、`下一首`；不调用 `SetProgressState`/`SetProgressValue`，即不显示任务栏进度条。
- 按钮点击：用 `SetWindowSubclass` 子类化窗口过程，接收 `WM_COMMAND` 中的 `THBN_CLICKED` 通知（低字 `wParam` 匹配按钮 id 1001/1002/1003；同时兼容通知码位于 `wParam` 高字或 `lParam` 高字），直接调用 `engine.prev()` / `engine.toggle()` / `engine.next()` 并立即刷新本窗口的播放/暂停图标，处理完返回 `LRESULT(0)`，其余消息交 `DefSubclassProc`。`WM_NCDESTROY` 时移除子类并释放子类数据。
- 图标：不引入图片资源或图标库，在运行时用 GDI 生成 16×16、32bpp 的透明 DIB 位图，以全零单色掩码经 `CreateIconIndirect` 转为 `HICON`，进程生命周期内复用不销毁。优先使用系统图标字体渲染白色字形：候选顺序 `Segoe Fluent Icons`（Win11）→ `Segoe MDL2 Assets`（Win10/11），官方媒体字形码位为上一首 `U+E892`、播放 `U+E768`、暂停 `U+E769`、下一首 `U+E893`。
  - 字体可用性判定不能只看 `CreateFontW` 是否返回句柄（缺字体时系统会替换）：把候选字体选入内存 DC 后用 `GetTextFaceW` 读回实际字体名与候选名忽略大小写比较，再用 `GetGlyphIndicesW` + `GGI_MARK_NONEXISTING_GLYPHS` 确认四个码位都有真实字形（非 `0xFFFF`）；两项都通过才视为可用。
  - 渲染：以 `ANTIALIASED_QUALITY` 创建 16px 起（`-16`，放不下时逐级缩到 `-15…-12`）的字体，把单个白色字形画到 24×24 黑底临时 DIB，读取 RGB 最大通道作为覆盖率（GDI 不写 alpha），按墨迹包围盒居中裁进 16×16 透明位图，重写为白色 + alpha（直通 alpha；背景 alpha=0）。这样不依赖字体自身的行高/基线即可居中且不裁切。
  - 回退：若两种候选字体都不可用（字体名不匹配、字形缺失或渲染失败），把已创建的 HICON 释放后改用现有自绘字形（上一首竖条 + 左向三角、播放右向三角、暂停双竖条、下一首右向三角 + 竖条；白色字形 + 1px 纯黑描边 alpha 255/200）并输出日志，不静默失败。图标生成或 COM 调用失败时只跳过按钮，不影响播放与其余功能。
- 时机与同步：注册时尝试 `ThumbBarAddButtons`；子类过程在 `TaskbarButtonCreated` 注册消息与 `WM_SHOWWINDOW(TRUE)`（尚未添加成功时）补加按钮，覆盖隐藏创建的迷你窗首次显示。既有 250ms tick 线程用 `engine.is_playing()`（新增的轻量读取方法）与上次值比较，变化时调用 `taskbar::sync_playing` 对已添加按钮的窗口调用 `ThumbBarUpdateButtons` 更新播放/暂停图标与提示文字；`is_playing()` 避免每拍 `snapshot()` 克隆整个队列。

**决策四：窗口与权限边界、依赖与数据流保持不变的最小集。**
- 新增窗口/托盘/任务栏逻辑都放在 Rust 侧（`lib.rs` + `taskbar.rs`）；前端只新增 `open_mini_player` / `close_mini_player` 两条命令封装（命令表 39 → 41 条）与顶栏入口、迷你窗入口。未新增事件，播放状态仍由两个窗口各自 300ms 轮询 `player_state`；托盘与任务栏按钮绕过前端直接调用引擎，tick 线程负责把按钮图标同步到最新播放状态。
- 权限：`capabilities/default.json` 仍只授予 `main` 原有权限（窗口控制、缩放、拖动、目录对话框）；新增 `capabilities/mini.json` 只授予 `mini` 的 `core:window:allow-start-dragging`——迷你窗不用 JS 关窗/显示主窗（改走自定义命令），不读取系统事件，也不申请任何额外核心权限。迷你窗的创建、显示、隐藏、关闭、置顶与位置都由 Rust 侧控制。
- 依赖：`tauri` 特性仅追加 `tray-icon`（`image-png` 不需要：Windows 默认图标来自内嵌图标资源，直接以 RGBA `Image` 交给托盘）；新增直接依赖 `windows` crate（版本与 lockfile 已有的 `0.62` 一致），仅启用 `Win32_Foundation`、`Win32_Graphics_Gdi`、`Win32_System_Com`、`Win32_UI_Shell`、`Win32_UI_WindowsAndMessaging` 特性。不引入其他托盘、窗口或 GUI 框架，不新增前端依赖。
- 版本保持 `0.15.0`。

**Considered Options**
- 关闭主窗口直接退出、另设「最小化到托盘」设置项：用户明确要求关闭即隐藏到托盘继续播放，只有托盘「退出」才退出；不增加多余开关。
- 主窗口最小化而非隐藏来实现迷你窗：任务栏仍会显示主窗口按钮且窗口状态混杂；改为隐藏主窗口、迷你窗独立出现在任务栏。
- 每次打开迷你窗重新创建 WebView：实现简单但打开延迟、位置与主题初始化抖动、任务栏按钮注册时机更复杂；改为启动时隐藏创建一次 + 隐藏/显示切换。
- 把迷你窗做成主窗口内的浮层或 DOM 元素：无法跨主窗口隐藏而独立置顶显示；必须是独立 WebView 窗口。
- 做任务栏进度条：用户明确不做，避免与现有进度条/SMTC 产生额外同步面。
- 用 `.ico` 资源或第三方图标库生成缩略图按钮图标：需要新增嵌入资源或依赖，且难以随状态切换播放/暂停；改为运行时用系统图标字体 + GDI 位图生成，两种字体都不可用时回退自绘字形。
- 始终使用自绘图标或始终只依赖某一种图标字体：自绘字形不如系统图标字体统一；只依赖 `Segoe Fluent Icons` 在 Win10 上会缺失，只依赖 `Segoe MDL2 Assets` 在 Win11 上不是首选。改为 Fluent → MDL2 顺序检测 + 自绘回退。
- 用 `SetWindowLongPtrW` 直接替换窗口过程：与 tao/wry 的窗口过程相互覆盖风险更高；使用 `SetWindowSubclass` 在调用链前插入并在销毁时移除。
- 把命令/任务栏按钮统一到前端轮询后再回调 Rust：会引入额外 IPC 往返与延迟，且窗口隐藏/最小化时前端定时器可能被节流；Rust 侧直接调用引擎最可靠。
- 位置存 `localStorage`：迷你窗在打开前无法由 Rust 读取以设置位置（避免首帧跳动），且与应用其余业务数据分处两地；改为存 SQLite `kv`。

**Consequences**
- 新增文件：`src-tauri/src/taskbar.rs`、`src-tauri/capabilities/mini.json`、`src/mini.tsx`、`docs/adr/0015-tray-mini-player-taskbar-buttons.md`。改动：`src-tauri/src/lib.rs`、`src-tauri/src/player.rs`（仅新增 `is_playing()`）、`src-tauri/Cargo.toml`、`src/main.tsx`、`src/lib/api.ts`、`src/components/top-bar.tsx`、`src/App.tsx`、`src/hooks/use-color-theme.ts`、文档与术语表。
- 托盘、失败回退与边界：托盘创建在 `setup` 中 `?` 传播错误（与现有插件初始化一致）；任务栏按钮采用尽力而为（日志输出失败，不阻断启动）；迷你窗复用隐藏实例，进程内始终存在一个隐藏 WebView2 渲染器分块。
- 仅支持 Windows 的任务栏按钮与托盘交互（`taskbar.rs` 在非 Windows 上为空操作；Tauri 托盘跨平台但本次只在 Windows 上验收）。任务栏图标按微软文档生成 16×16（96 DPI）位图，字体图标为白色透明底（无描边），高 DPI 缩放与深/浅色缩略图条上的可辨认性仍需真机确认；真机验收时本机已测得 `Segoe Fluent Icons` 可用（单元测试覆盖字体判定、四字形渲染与不存在字体名拒绝）。
- 前端仍由 Vite 单入口构建，但 `main`/`mini` 通过动态 import 拆成独立分块：`pnpm build` 时迷你窗入口独立为约 3.0 kB 的 `mini` 分块（不含完整 `App`）。
- 位置记忆按物理像素保存；多显示器拔插、不同 DPI 混用、任务栏自动隐藏等场景依赖 `work_area()` 的当前值，离屏会被夹回但可能回到主显示器右下角而非原副屏。跨屏拖动时的具体坐标恢复需真机验收。
- 相关术语见 `GLOSSARY.md`「迷你播放窗口」「托盘图标」；窗口与命令对照见 `docs/PROJECT-MAP.md` §4、§5.1、§8、§9。
