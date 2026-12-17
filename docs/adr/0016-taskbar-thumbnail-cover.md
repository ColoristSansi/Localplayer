# 任务栏缩略图与实时预览：封面等比缩放贴边 + 系统文本层的歌曲信息

## 背景

ADR-0015 已让主窗口与迷你窗出现在任务栏并提供「上一首 / 播放暂停 / 下一首」缩略图按钮，但悬停任务栏图标时 DWM 仍显示整个程序窗口的截图：迷你窗（280×64）被缩成一条细缝，主窗口则是一张缩小的界面截图，看不出当前在播哪首歌。本改动把这两个窗口的任务栏缩略图与悬停实时预览（Peek）接管为 DWM iconic representation：有封面时，封面按**自身宽高比等比缩放、完整显示不裁切**，并贴满缩略图的一个方向——封面相对更宽时宽度铺满（左右贴边、上下按比例居中、剩余区域透明），相对更高时高度铺满（上下贴边、左右按比例居中、剩余区域透明），比例正好相等时整个铺满；不留 5% 边距、不裁切、位图内不画文字。无封面或封面损坏时，在透明底上居中显示内嵌应用图标占位（不铺满）。歌曲信息改用系统绘制的文本层——任务栏工具提示与主/迷你窗的窗口标题都显示「标题 — 艺术家 — Localplayer」，无当前曲目时为「Localplayer」。窗口内自绘顶栏不显示标题，托盘提示仍为 `Localplayer`；任务栏按钮、托盘、迷你窗切换、关闭到托盘与播放链均保持不变。

> 布局修订（真机查看后四次）：
> 1. 初版为「深色底 + 左侧封面 + 右侧两行文字」的左右分栏；用户看真机后要求缩略图只显示封面、歌曲信息放到控件按钮上方居中，改为「深色底 + 居中封面 + 底部居中标题/艺术家」的上下结构（矮卡片压成单行）。
> 2. 用户再次看真机后指出「歌曲信息不在缩略图同一层，和控件按钮同一层，不要背景颜色」：位图不再画标题/艺术家与深色底，只留透明底的完整封面；歌曲信息改由系统文本层绘制——`SetThumbnailTooltip` 与窗口标题（`SetWindowTextW`）同格式，不再进像素。
> 3. 用户要求「封面以对应比例铺满」：曾改为 cover 模式（居中裁切铺满整个矩形、不透明）。
> 4. 用户补充更正为「根据封面比例左右或者上下铺满」：封面按自身比例等比缩放、完整显示不裁切，只贴满一个方向（相对更宽→左右贴边，相对更高→上下贴边，余下区域透明，等比例→整个铺满）；无封面/损坏保持透明底居中应用图标占位（不铺满）。工具提示、窗口标题、切歌刷新、无曲目回退、三按钮与失败回退逻辑不变。

## 决策

**决策一：用 DWM iconic representation 接管主窗口与迷你窗的缩略图和实时预览，复用 `taskbar.rs` 的子类化窗口过程。**

- `taskbar::register(hwnd, engine)` 在原有 `SetWindowSubclass` 成功后，读取 `engine.current_track()`，对窗口调用 `DwmSetWindowAttribute` 设置 `DWMWA_FORCE_ICONIC_REPRESENTATION` 与 `DWMWA_HAS_ICONIC_BITMAP`（4 字节 `BOOL`，值为 1 或 0），随后 `DwmInvalidateIconicBitmaps`。有当前曲目时两个属性为 TRUE，DWM 在需要缩略图/实时预览时向窗口过程发送消息；无当前曲目时两个属性置 FALSE 并失效缓存，DWM 回退默认窗口截图预览。
- 子类过程在 `WM_COMMAND` 处理之前拦截两条消息：
  - `WM_DWMSENDICONICTHUMBNAIL`（`0x0323`）：`lParam` 的 `HIWORD` 是最大宽度、`LOWORD` 是最大高度（依微软文档与示例；`wParam` 未用）。按该尺寸生成 32bpp 位图并调用 `DwmSetIconicThumbnail(hwnd, hbmp, 0)`，成功返回 `LRESULT(0)`。
  - `WM_DWMSENDICONICLIVEPREVIEWBITMAP`（`0x0326`）：取 `GetClientRect` 的客户区尺寸；DWM 要求位图不得大于客户区，因此不超过 1920 边长时按客户区原尺寸，过大时按比例缩到最长边 1920（保持宽高比，仍满足“不大于客户区”）。调用 `DwmSetIconicLivePreviewBitmap(hwnd, hbmp, None, 0)`，成功返回 `LRESULT(0)`。
- 位图由 `render_cover_bitmap(cover, covers_dir, w, h)` 生成：创建 32bpp top-down DIB section，把纯函数产出的帧原样拷入后提交；不调用任何 GDI 绘图或文字 API，也不再把 alpha 改写为 `0xFF`：
  - 有可用封面：`compose_cover_fit` 输出透明底（预乘 BGRA 全 0）帧，封面按自身比例等比缩放贴满一个方向、居中放置，缩略图比例与封面不同时剩余条带保持 alpha=0。
  - 无封面/缺失/损坏：`layout_placeholder` + `placeholder_tile` + `compose_placeholder` 输出透明底（预乘 BGRA 全 0）+ 居中占位图标。
- 位图所有权：DWM 在调用时复制位图（微软文档明确调用方保留所有权，可在调用后释放），因此每次 `DwmSetIconicThumbnail` / `DwmSetIconicLivePreviewBitmap` 返回后立即 `DeleteObject(hbmp)`，不持有全局 HBITMAP。
- 失败回退：
  - 属性设置失败（如非 DWM 组合环境）只输出一次日志，DWM 维持默认预览，不影响窗口、播放与缩略图按钮。
  - 缩略图生成失败（尺寸过小占位布局被拒绝、DIB 分配失败）或 `DwmSetIconicThumbnail` 失败时，输出一次日志并调用 `apply_iconic_state(hwnd, false)` 关闭 iconic 属性，回退默认窗口截图；下一次切歌、窗口重新显示或 `TaskbarButtonCreated` 时会重新设置属性再尝试开启。
  - 实时预览生成或提交失败时只忽略本次请求（保留已开启的 iconic 属性，缩略图缓存仍有效）。
  - 封面文件缺失、损坏（`image` 解码失败）或文件名非法时不算失败：改用内嵌应用图标占位，透明底照常交付。
  - DWM 消息处理都在 UI 线程的子类过程中同步完成，不阻塞播放引擎；`current_track()` 只克隆一首曲目，不克隆整个队列。

**决策二：有封面时按封面比例等比缩放、完整显示不裁切并贴满一个方向；无封面时透明底居中显示内嵌应用图标占位。纯函数负责缩放布局与像素合成。**

- 有封面——**按自身比例贴边缩放**（`fit_fill_rect` / `compose_cover_fit`，均为纯函数）：
  - `fit_fill_rect(src_w, src_h, dst_w, dst_h) -> Option<(x, y, fw, fh)>`：比较封面与目标的宽高比（`src_w × dst_h` 与 `dst_w × src_h` 交叉相乘）。
    - 封面相对更宽（含等比例）：宽度铺满 `fw = dst_w`，高度按比例 `fh = round(src_h × dst_w / src_w)`（钳制到 `dst_h` 内），`x = 0`、`y = (dst_h − fh)/2`——左右贴边，上下居中，剩余上下条带透明。
    - 封面相对更高：高度铺满 `fh = dst_h`，宽度按比例 `fw = round(src_w × dst_h / src_h)`（钳制到 `dst_w` 内），`y = 0`、`x = (dst_w − fw)/2`——上下贴边，左右居中，剩余左右条带透明。
    - 比例正好相等：`fw = dst_w`、`fh = dst_h`、`x = y = 0`，整个铺满。
    - 任一边为 0 返回 `None`。不使用先前 5% 边距或 `fit_within` 的 contain 留边，也不裁切。
  - `compose_cover_fit(w, h, img) -> Option<Vec<u8>>`：用 `resize_rgba` 把完整封面等比缩放到 `fw×fh`（三角形滤波；含透明通道的封面先预乘再缩放后还原，不拉伸、不裁切），居中放到全 0 的透明帧缓冲中：封面像素按预乘 alpha 写入 BGRA（`rgb × a / 255`、alpha = a，不透明封面即 alpha 255 原色），封面矩形之外（含上下或左右条带与四角）保持 BGRA 全 0。
  - 尺寸示例：横图 600×300 铺 296×180 → 296×148（x=0, y=16，上下各 16px 透明）；横图 600×300 铺 280×64 → 因目标比例更宽（4.375:1），封面相对更高，改为高度铺满 128×64（x=76, y=0，左右各 76px 透明）；竖图 300×600 铺 296×180 → 90×180（x=103, y=0，左右各 103px 透明）；竖图 300×600 铺 280×64 → 32×64（x=124）；方图 512×512 铺 296×180 → 180×180（x=58, y=0）；方图铺 160×160 或 16:9 封面铺 320×180 → 整个铺满；1180×760 实时预览（方图）→ 760×760（x=210, y=0，左右透明）。缩略图与实时预览共用同一实现，只是目标 `w×h` 不同。
- 无封面/损坏——**透明底 + 居中应用图标占位**（保持上一版做法，不铺满、不贴边）：
  - `layout_placeholder(w, h)`：`side = min(w, h)`；`side < 16` 或图标方形槽 < 12 时返回 `None`（回退默认预览）。每侧边距 `margin = round(side × 5%)`（至少 1px）；占位正方形边长 `cover = side − 2×margin`，水平/垂直居中；圆角 `radius = clamp(cover × 8%, 2, 18)` 且不超过 `cover/2`。尺寸示例：296×180 → 162×162（x=67, y=9，圆角 12）；280×64 → 58×58（x=111, y=3，圆角 4）；1180×760 → 684×684（x=248, y=38，圆角封顶 18）。
  - `placeholder_tile(size)`：用 `include_bytes!("../icons/icon.png")` 内嵌应用图标（512×512 琥珀声柱 squircle，自带上透明圆角）经 `fit_within` 等比缩放到 `size×size` 内居中放到透明底方形槽（`make_tile`）；若内嵌图标万一解码失败，用琥珀色纯色槽兜底。不新增图片资源，发布包仅增加约 13 KB 内嵌 PNG。
  - `compose_placeholder` 的帧缓冲初始化为全 0（BGRA 四字节皆 0，alpha=0）；`blit_rounded_tile` 对占位矩形内每个像素取 `圆角覆盖率 mask × 图标 alpha / 255` 作为最终 alpha，再把 RGB 乘以该 alpha 写入 BGRA（预乘 alpha）；占位矩形之外（含四角）保持全 0。`rounded_alpha` 只对四角做 4×4 超采样抗锯齿，直边与内部 alpha=255。
- 封面解码缓存：`decode_cover` 读 `covers/<name>` 并用 `image` crate 解码为 RGBA8（支持 jpg/png/webp/bmp/gif）；最近一张成功或失败的结果缓存在 `COVER_CACHE`（按封面文件名），避免 DWM 连续请求缩略图与实时预览时重复解码。封面文件名由扫描生成（`hash.ext`），包含 `/`、`\` 或 `..` 时直接拒绝。
- 无当前曲目：不绘制“应用名卡片”，而是关闭 iconic 属性让 DWM 显示默认窗口截图，同时工具提示与窗口标题回到 `Localplayer`。若已有当前曲目但处于暂停状态，仍显示封面/占位。
- DWM 是否按 alpha 混合自定义缩略图/实时预览位图的透明区域**未经真机确认**：本实现按 32bpp 预乘 BGRA 交付透明底；封面比例与缩略图不一致时的透明条带、以及无封面/损坏的占位透明底都依赖 alpha 混合。如果 Win11 任务栏实际忽略 alpha 而显示黑底，属于 DWM/任务栏行为限制，保留当前实现并在验收报告中记录，不静默改回深色底或居中裁切。

**决策三：歌曲信息改用系统绘制的文本层——任务栏工具提示与窗口标题同格式，由现有 250ms tick 驱动并按当前曲目字段去重；播放/暂停不重绘。**

- 文本格式由纯函数 `title_text(np)` 生成：`标题 — 艺术家 — Localplayer`；标题或艺术家为空时省略对应段（仅有标题 → `标题 — Localplayer`，仅艺术家同理），两者皆空或无当前曲目为 `Localplayer`。窗口标题使用完整文本；任务栏工具提示 `tooltip_text(np)` 使用同一文本，超过 259 个 UTF-16 码元（Windows 提示文本上限）时按 UTF-16 码元截断（不拆代理对）并保留 ` — Localplayer` 后缀。
- 两个系统文本层：
  - `ITaskbarList3::SetThumbnailTooltip`：任务栏按钮/缩略图悬停提示，设为 `tooltip_text`。
  - `SetWindowTextW`：主窗口与迷你窗的 Win32 窗口标题，设为 `title_text`。这是系统绘制在缩略图/任务栏按钮上的文本层，位于控件按钮同一层而非位图内。Tauri 配置的初始标题仍为 `Localplayer`，窗口创建后由 `register` 立即设为当前曲目文本；`sync_track` 切歌与清空曲目时同步更新所有已注册窗口。前端不读取/修改窗口标题（无 `document.title` / `setTitle` 调用），窗口内顶栏是自绘的、不显示标题；托盘图标提示 `TrayIconBuilder::tooltip("Localplayer")` 保持不变，迷你窗/主窗切换逻辑与权限不变。
- `PlayerEngine` 新增两个轻量读取方法：`current_track()`（锁内只克隆当前 `QueueTrack`）与 `covers_dir()`（封面落盘目录）。不新增命令、事件或前端改动。
- `lib.rs` 的 250ms tick 线程每拍在 `engine.tick()` 之后调用 `taskbar::sync_track(tick_engine.current_track())`。`taskbar.rs` 把当前曲目映射为 `NowPlaying { id, title, artist, cover }`，与上次值比较：
  - 相同：直接返回，不做 COM/DWM/SetWindowTextW 调用，也不重建位图。
  - 变化（含从无到有、从有到无、标题/艺术家变化）：对 `WINDOWS` 中所有已注册窗口（各窗口独立，主窗口与迷你窗都覆盖）更新工具提示、窗口标题，按有无当前曲目开关 iconic 属性并 `DwmInvalidateIconicBitmaps`，由 DWM 在下次需要时重新发消息请求新位图。
  - 因为 `id`、`title`、`artist`、`cover` 都在比较键里，切歌、队列替换/恢复时这些字段变化都会触发刷新。刷新数据来自 `PlayerEngine.inner.queue` 的 `QueueTrack` 快照：属性标签编辑（只写数据库）与重新扫描封面不会更新当前队列快照，因此不会触发刷新，需等队列刷新或切歌后才反映（与既有播放队列/SMTC 行为一致，本次不改播放链）。
- 播放/暂停切换不改变位图内容（位图只有封面/占位，不含播放状态），因此 `sync_playing` 只更新播放/暂停按钮图标，不调用 `DwmInvalidateIconicBitmaps`，避免无谓重建帧。缩略图按钮点击后的播放状态仍由原有 `sync_playing` 与按钮处理即时同步。
- 启动注册时立即设置一次工具提示与窗口标题，之后随 `sync_track` 变化更新，并在 `TaskbarButtonCreated`（资源管理器重启）与 `WM_SHOWWINDOW(TRUE)`（隐藏创建的迷你窗首次显示、主窗从托盘恢复）时补设并重新失效缩略图缓存。
- 首次封面解码/缩放在 DWM 请求消息的 UI 线程中同步完成；命中缓存后只做按目标尺寸的缩放。该开销只在切歌后的首次请求发生，不随 tick 重复。

**决策四：依赖与边界最小化。**

- 在 `[target.'cfg(target_os = "windows")'.dependencies]` 新增 `image = { version = "0.25.10", default-features = false, features = ["bmp", "gif", "jpeg", "png", "webp"] }`，仅用于解码任务栏封面与内嵌占位图标；不启用默认格式（avif/exr/tiff 等）与 rayon。`windows` crate 仅追加 `Win32_Graphics_Dwm` 特性（`Dwm*` 函数所需的 `Win32_Graphics_Gdi` 已启用）。
- 封面解码依赖新增 11 个 crate（`image`、`image-webp`、`zune-core`、`zune-jpeg`、`gif`、`color_quant`、`weezl`、`moxcms`、`pxfm`、`byteorder-lite`、`quick-error`；`png`、`bytemuck`、`num-traits` 原本已在依赖树中）。本机 release 构建的 `localplayer.exe` 由 18,189,824 字节增至 18,647,040 字节（约 +446.5 KiB，+2.5%），包含新增解码代码与约 13 KB 内嵌图标。不新增前端依赖、Tauri 命令或权限；命令表仍为 41 条；版本保持 `0.16.0`。
- 播放链不改：仅 `player.rs` 追加只读方法 `current_track()` / `covers_dir()`，`lib.rs` 仅在 tick 线程追加一行 `sync_track` 调用，其余改动集中在 `taskbar.rs` 与文档。GDI 文字绘制（卡片文本、量宽、字体回退）已从 `taskbar.rs` 删除；GDI 仅保留任务栏三按钮的系统图标字体字形渲染。

**纯函数与测试边界**

- 不依赖 GDI/DWM 的纯函数：`thumbnail_size`（DWM 请求尺寸解析）、`live_preview_size`、`fit_fill_rect`、`compose_cover_fit`、`layout_placeholder`、`placeholder_tile`、`fit_within`、`resize_rgba`、`make_tile`、`rounded_alpha`、`blit_rounded_tile`、`compose_placeholder`、`title_text`、`tooltip_text`、`clip_utf16`。单元测试覆盖：
  - 工具提示与窗口标题格式（缺标题/缺艺术家/全空/无曲目回退 `Localplayer`）、超长中文按 UTF-16 截断并保留 ` — Localplayer`、emoji 代理对不拆半、窗口标题不截断；
  - 贴边缩放 `fit_fill_rect`：横图（2:1、4:1）铺 296×180/280×64 的贴左右或贴上下分支、竖图（1:2）铺 296×180/280×64、方图铺 296×180/280×64/160×160、等比例 1920×1080→320×180 与 296×180→296×180 整幅铺满；源×目标尺寸矩阵验证贴满一边（`fw==dst_w` 或 `fh==dst_h`）、不越界、另一维居中（±1px）、比例保持（取整误差内）、不裁切；零尺寸返回 `None`；
  - 贴边合成 `compose_cover_fit`：横图铺 296×180 宽度贴边、上下 16px 透明区 BGRA 全 0、左右边缘色保留证明无裁切；竖图铺 296×180 高度贴边、左右 103px 透明、上下边缘色保留；方图铺 280×64 为 64×64 居中、左右透明；等比例 320×180 整幅不透明；全图像素为合法预乘 alpha；非法尺寸 `None`；
  - 端到端 `render_cover_bitmap`：横图/竖图/方图铺 296×180 与方图/横图铺 280×64 用 GetDIBits 核对贴边方向、透明条带 alpha=0 且 BGRA 全 0、封面区 alpha=255、边缘颜色保留（无裁切）、等比例 160×160 整幅铺满；无封面/损坏/缺失回退：四角与占位槽外 BGRA 全 0、占位中心不透明、全图预乘合法、损坏/缺失与无封面位图完全一致，过小/非法/超大尺寸拒绝渲染；
  - 占位布局 `layout_placeholder`（多种请求尺寸：居中正方形、每侧边距约 4–6%、圆角范围、极小尺寸拒绝 `12×12`/`15×60`/`60×15` 等）；`compose_placeholder`（四角与占位槽外全 0、中心原色、圆角切角透明、抗锯齿为预乘 alpha）；`make_tile` 透明底居中；`placeholder_tile` 与内嵌图标解码（透明角、中心不透明）；
  - 封面解码：有效 PNG 解码、缺失/损坏返回 `None`、路径分隔符与 `..` 拒绝；
  - `sync_track` 去重返回值（相同曲目去重、艺术家变化/清空触发、无窗口时安全）；既有的任务栏按钮图标测试（字形、字体回退）与 DWM 尺寸解析、实时预览缩放、透明边缘预乘缩放。
- 真实 DWM 在 Win11 任务栏上的显示（贴边封面与透明条带、占位透明底是否被按 alpha 混合、高 DPI 清晰度）、悬停/Peek 时序、高 DPI 与系统主题下的观感不在单测覆盖范围内，需真机目视验收（见 `docs/PROJECT-MAP.md` 与交接报告的手动清单）。

## Considered Options

- 保持默认窗口截图，只在任务栏标题/工具提示里写歌名：迷你窗截图过细看不清信息，主窗口截图也与歌曲无关；改用 DWM iconic representation。
- 继续用窗口截图，在前端绘制一个总是显示歌曲卡片的隐藏窗口作为缩略图：需要第二个 WebView2 窗口与额外资源，且无法稳定控制 DWM 缩略图内容；改用 DWM iconic representation。
- 用 WIC（Windows Imaging Component）代替 `image` crate 解码封面：可省去新依赖，但 COM/WIC 样板代码多、格式探测与缩放实现更易出错；`image` 已是纯 Rust、可裁剪特性且离线可用，新增体积约 0.5 MiB 可接受。
- 用 Direct2D / DirectWrite 取代 GDI 绘制文字：本次需求位图不画文字、交给系统文本层，不再需要；任务栏按钮字形沿用既有 GDI 方案。
- 无当前曲目时绘制「Localplayer」应用名卡片：与“没在播放就回退默认窗口截图”的要求不符；改为关闭属性回退默认截图，窗口标题与提示回到 `Localplayer`。
- 播放/暂停切换也调用 `DwmInvalidateIconicBitmaps`：位图只有封面/占位，重绘结果完全相同，只会造成 DWM 重复请求；不重绘。
- 每次 DWM 请求都重新读盘解码封面：连续请求缩略图与实时预览会重复解码大图；改为最近一张封面结果缓存 + 内嵌图标 `OnceLock`。
- 实时预览按主窗口实际物理客户区原尺寸生成（可能 4K）：内存与耗时都随分辨率上升；改为最长边 1920 等比缩小，文档允许位图不大于客户区。
- 在 tick 线程预解码封面：会让 250ms 播放 tick 偶尔被封面解码阻塞；封面哈希命名且用户曲库封面通常较小，放在 DWM 请求时按需解码并缓存更简单，代价是切歌后首次悬停可能慢几十毫秒。
- 位图里画标题/艺术家并铺深色底（第一版左右分栏、第二版上下结构） vs 位图只画封面、歌曲信息交给系统文本层：用户两次真机查看后明确歌曲信息应与控件按钮同层、缩略图不要背景色，故采用后者；也避免透视/亚克力任务栏背景下位图底色与系统不协调。
- 封面 contain + 居中留边/圆角透明边（第二版修订） vs cover 铺满 + 居中裁切（第三版修订） vs 等比缩放贴满一个方向（本版）：用户先要求铺满，随即更正为「根据封面比例左右或者上下铺满」——完整显示不裁切，相对更宽贴左右、相对更高贴上下，剩余区域透明；无封面/损坏保留透明底居中应用图标占位（不贴边、不铺满），避免把放大的图标贴边或裁切。
- 封面贴边时加圆角或留 5% 边距：与「贴满一个方向、不要边距」的要求冲突，且会削弱封面显示面积；改为直角贴边、仅另一方向居中留透明条带。

## Consequences

- 改动文件：`docs/adr/0016-taskbar-thumbnail-cover.md`（本文件，新增）、`src-tauri/src/taskbar.rs`（贴边缩放/合成、占位布局、标题与工具提示、同步与测试）、`src-tauri/src/player.rs`（只读 `current_track()` / `covers_dir()`）、`src-tauri/src/lib.rs`（tick 调用 `sync_track`）、`src-tauri/Cargo.toml` / `Cargo.lock`（`image` 与 `Win32_Graphics_Dwm`）、`docs/PROJECT-MAP.md`、`README.md`、`GLOSSARY.md`。
- 主窗口与迷你窗共用同一套实现：有封面时缩略图与实时预览按各自请求的 `w×h` 等比缩放、完整显示不裁切并贴满一个方向（相对更宽→左右贴边、相对更高→上下贴边、等比例→整个铺满，余下区域透明）；实时预览与缩略图使用同一 `render_cover_bitmap`；无封面/损坏时透明底居中显示应用图标占位（约 5% 边距、圆角）；位图内没有文字区。
- 任务栏工具提示与主/迷你窗窗口标题随当前曲目变为「标题 — 艺术家 — Localplayer」，切歌自动更新，无曲目回到「Localplayer」；托盘提示仍为 `Localplayer`。主窗口/迷你窗前端不读取标题，界面自绘顶栏不显示标题。
- 参考预览图（`shots/` 已被 `.gitignore` 忽略，本地产物）：方形封面 `preview-thumb_296x180_square_cover.png`（左右透明）、横图 `preview-thumb_296x180_wide_cover.png`（左右贴边、上下透明）、竖图 `preview-thumb_296x180_tall_cover.png`（上下贴边、左右透明）、`preview-thumb_280x64_mini.png`（方图高度贴边、左右透明）、`preview-thumb_240x48_tiny.png`（横图高度贴边、左右透明）、`preview-live_1180x760_cover.png`（方图高度贴边、左右透明）；占位/损坏为透明底 `preview-thumb_296x180_placeholder.png`、`preview-thumb_280x64_corrupt.png`；`preview-on-checker.png` 把上述图垫在深色棋盘格上便于目视检查贴边方向与透明区域。
- 已知限制与风险：
  - **透明区域是否被 DWM 按 alpha 混合需真机确认**：封面比例与缩略图不一致时剩余条带为透明（BGRA 全 0），无封面/损坏的占位也是透明底；位图按 32bpp 预乘 BGRA 交付，单测可验证数据，但 DWM 是否对 `DwmSetIconicThumbnail` / `DwmSetIconicLivePreviewBitmap` 的位图做 alpha 混合未在本次真机验证。若系统实际忽略 alpha 或合成成黑底，这是 DWM/任务栏的限制，本 ADR 与交接报告记录该现象，不静默改回深色底或居中裁切（如需补偿应另行决策）。
  - 横图/竖图/方图铺到比例不同的缩略图时，未贴边的一侧会有透明条带（如方图在 296×180 中左右各约 58px、在 280×64 中左右各 108px；2:1 横图在 280×64 中左右各 76px），这是按封面比例贴满一个方向的预期结果。
  - 封面解码与缩放在 DWM 请求消息到达时于 UI 线程同步执行；首次遇到大尺寸封面可能有一次几十毫秒的卡顿（仅缓存未命中时）。
  - 缓存只保留最近一张封面；在同一首曲目内若封面文件被执行外部替换且文件名不变，不会自动失效（应用自身扫描按内容哈希命名，不会出现此情况）。
  - 任务栏缩略图由 DWM 按需缓存与请求；切歌后调用 `DwmInvalidateIconicBitmaps` 只保证下次需要时刷新，任务栏未悬停时不主动生成。
  - iconic 显示依赖 Windows 7+ DWM 与资源管理器任务栏；在无 DWM 的环境（或 API 调用失败）只记录一次日志并回退默认窗口截图，播放、托盘、迷你窗与任务栏按钮照常工作。
  - 悬停实时预览尺寸超过 1920 边长时使用缩小位图，由 DWM 放大显示，极高分辨率/多屏混合 DPI 下的清晰度需真机确认。
  - 窗口标题通过 `SetWindowTextW` 直接设置；当前前端与 Tauri 侧没有依赖标题文本的逻辑（无 `document.title`/`setTitle`），若将来前端或 WebView 页面改写文档标题/调用 setTitle，可能覆盖歌曲信息，需要改为在 `sync_track` 或窗口事件里重新同步。
  - 属性标签编辑不改写当前播放队列快照：编辑正在播放曲目的标题/艺术家后，窗口标题/工具提示需等队列刷新或切歌才更新（既有行为）。
- 术语见 `GLOSSARY.md`「任务栏缩略图」；数据流与文件职责见 `docs/PROJECT-MAP.md` §2、§4、§7.2、§9、§10；任务栏按钮与托盘的既有决策见 ADR-0015。
