# 界面动效系统：motion、克制动效与系统/设置双路减少动效

此前界面只有零散的 `transition-colors`、tw-animate-css 弹层动画，以及一个来自 `shadcn/tailwind.css` 同名 utility 的 `shimmer`（`index.css` 未定义，风格与减少动效不受项目控制）。本 ADR 记录界面动效的依赖选型、时长与形态、减少动效语义及实现落点。

**决策一：引入 `motion` 作为唯一新增的前端动效依赖。**
- 生产依赖固定为 `motion`（`15.0.2`），只通过 `motion/react` 使用 `motion.div`、`AnimatePresence`、`MotionConfig` 与 `useReducedMotion`，不引入第二套动画库。
- 需要编排与退出的场景（主内容进入、大封面交叉淡入、拖拽投放浮层进出、队列/歌词页签淡入、有效减少状态）使用 motion；简单悬停、按压与颜色过渡继续用 Tailwind `transition-*`，不为颜色过渡增加运行时。
- 不做长列表逐项 stagger、弹簧或超过 250ms 的过渡。

**决策二：风格克制安静；默认 150–250ms ease-out；只动 transform / opacity / 颜色，不动布局属性。**
- `index.css` 的 `@theme` 把全站默认过渡设为 `150ms`、`cubic-bezier(0, 0, 0.2, 1)`（ease-out）；已有 `transition-colors` 等自动对齐。Radix/tw-animate 弹层统一为 `duration-150 ease-out`（对话框原 200ms、Sheet 原 300/500ms 一并改为 150ms）。
- 视图与详情切换：主内容进入为 `opacity 0→1` 加 `y 5px→0`，180ms ease-out；只在进入时播放，不做退出动画、不等待退出，避免拖慢导航。身份键包含视图/详情键、搜索态与空态；同一视图内修改搜索词不重播。
- 大封面换图：先预加载新封面，成功后把新封面放在下层、旧封面放在上层 200ms ease-out 淡出（新图在下方透出）；始终最多两层，再次切歌直接替换旧图，不堆叠残留；预加载失败/无封面回退 `BrandCover`，加载失败时不把破图叠在上面淡出；快速切歌会取消上一张的预加载。
- 播放状态反馈：播放/暂停按钮按压缩放 `0.94`（120ms ease-out，仅在未减少动效时添加）；进度/音量滑块、队列行、曲目行与歌词当前行只用颜色过渡（150ms ease-out）。
- 列表与拖拽：曲目行悬停/选中的背景与文字颜色过渡；`PlaylistDropOverlay` 进入 `opacity 0→1` 加 `x -8px→0`、退出反向，180ms ease-out；投放目标高亮只过渡背景色、文字色与 ring（box-shadow）；原有 HTML5 拖拽排序与投放逻辑不变。
- 弹层与面板：Dialog、DropdownMenu、ContextMenu、Select、Popover、Tooltip、Sheet 统一 150ms ease-out；队列/歌词页签切换 150ms 淡入；toast 保持现有。
- 修复 `.shimmer`：组件只在「播放中且未减少动效」时添加该 class；CSS 用单行文字渐变裁剪做 3s 循环扫光，两端留停顿。扫光只改绘制结果（单行 `background-position`，不触发布局），不改变元素尺寸；暂停或减少动效时移除/重置为普通文字。`shadcn/tailwind.css` 也带有同名 `@utility shimmer`，`index.css` 中未分层的 `.shimmer` 规则有意覆盖它（宽度、节奏、品牌高光与减少动效重置），避免两套效果叠加。

**决策三：减少动效 = 系统 `prefers-reduced-motion` 或设置开关，任一生效。**
- 设置项「减少动效」默认关闭，持久化到 `localStorage` 的 `localplayer.reduceMotion`（`"1"`/`"0"`），重启保留；位于设置对话框「外观」组并附说明。
- `MotionProvider`（`src/hooks/use-motion.tsx`）在 `main.tsx` 包裹应用：用 motion 的 `useReducedMotion()` 取系统偏好初值（motion 15 该 hook 及 `reducedMotion="user"` 都只读初始值、不订阅后续变化，因此同时监听 `matchMedia("(prefers-reduced-motion: reduce)")` 的 `change` 事件），与开关状态取 OR 得到有效状态 `reduced`，通过 `MotionConfig reducedMotion={reduced ? "always" : "never"}` 驱动 motion，并写入 `<html data-reduce-motion="1|0">` 供 CSS 匹配。
- CSS 双路生效：`html[data-reduce-motion="1"]` 与 `@media (prefers-reduced-motion: reduce)` 都让非 `.animate-spin` 元素的动画停止、过渡时长归零、`scroll-behavior: auto`；`.shimmer` 重置为普通文字。`.animate-spin` 等加载指示保留（Radix Presence 在计算 animationName 为 none 时立即卸载，不会让退出动画悬挂）。
- 组件层用 `useMotionPreference().reduced` 跳过装饰动画：视图 `initial={false}` 即时显示、封面不叠旧图且直接切换、播放按钮不缩放、拖拽浮层即时进出、页签即时显示、歌词自动滚动改用 `behavior: "auto"`。系统设置或开关任一变化即时生效，无需重启。

**Considered Options**
- 纯 CSS 实现全部动效：难以可靠处理快速切歌的封面交叉淡入与统一的减少状态；选择 motion（用户明确选择）。
- 所有动效都改用 motion：改动面与运行时开销过大；保留 Radix/tw-animate 与 Tailwind 过渡，只在需要编排/退出的场景使用 motion。
- 主视图也用 `AnimatePresence` 做退出动画：会延迟导航并可能残留交互层；只做进入动画。
- 使用较长时长、弹簧或逐项 stagger：与「克制安静」不符；统一 150–250ms ease-out 与单次过渡。
- 只尊重系统 `prefers-reduced-motion`：无法覆盖系统未开启但用户希望减少的场景；改为系统 OR 设置。
- 减少动效时停掉所有 CSS 动画：会让加载指示停住；保留 `.animate-spin`，其余停止。
- 用 JS 逐字或额外 DOM 做 shimmer：成本高；用单行 CSS 渐变扫光，并在减少动效时重置。

**Consequences**
- 新增唯一生产依赖 `motion@15.0.2`，无其他依赖变化。`pnpm build` 产物与改动前对比（2026-12-16）：JS 总计 616.56 kB → 779.38 kB（gzip 192.00 → 251.20 kB），CSS 88.83 kB → 91.22 kB（gzip 15.28 → 15.63 kB），`dist/` 705,802 → 871,003 字节（+165,201 字节）；其中 JS 增量包含 motion 及 Vite 拆出的 `measure` / `drag-measure` / `layout-fetched` 分块。
- Tauri 命令表保持 39 条；Rust 代码、歌词/标签编辑、播放链与数据流均未修改；键盘焦点环维持已移除现状，未重新引入。
- 维护约束：以后新增动效需同时尊重系统与设置两路减少动效；新增加载指示应使用 `.animate-spin`（或明确加入 CSS 例外），否则会在减少动效下静止。大封面最多保留新旧两层；shimmer 的扫光仅限单行文字绘制，不应扩展为布局动画。Tailwind v4 的 `scale` / `translate` 工具类编译为独立的 CSS 属性，自定义过渡列表要写 `scale` / `translate` 而不是 `transform`（内置 `transition-transform` 已包含两者）。
