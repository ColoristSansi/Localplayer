# Localplayer

本地音乐播放器 · Windows 桌面应用

离线扫描本地音乐文件夹、建立曲库并播放。界面使用 shadcn/ui，Rust 端负责解码与出声（Symphonia → rodio），除用户主动下载歌词外不依赖网络。

![主界面](docs/screenshots/main.png)

## 功能

- **曲库**：多文件夹管理；启动时增量扫描 + 手动全量重扫；lofty 读取标签与内嵌封面；GBK 老标签自动修复；按实际编解码器跳过 Opus 文件并计入汇总；损坏文件跳过并汇总
- **标签编辑**：曲目右键「编辑标签…」，可改标题、艺术家、专辑、专辑艺术家、流派（艺术家与流派多值用 `/` 连接，内置常见流派 + 曲库已有值建议，可自由输入）；支持多选批量，只应用改动过的字段、未改字段保留各自原值，值不一致显示「多个值」；可从文件名识别并填充标题与艺术家、还原为原值；写入走临时副本 + 读回校验 + 替换，保留歌词/封面/音轨号等其他标签，支持 MP3/FLAC/M4A/OGG（其他格式整批拒绝），成功后同步曲库
- **播放**：双击播放；进度拖动 / 上一首下一首 / 随机 / 循环；音量在设置内调节（深色/浅色同款滑块）；重启恢复队列、进度、模式与音量；可选「无缝播放（实验）」与「交叉淡化」（1–12 秒可调，仅自动切歌，两者互斥，默认关闭）
- **歌词**：同目录 `.lrc` 优先、内嵌标签回退；编辑器分「纯文本 / 对轴」两种模式（默认纯文本：单个多行文本框编辑整篇歌词、一行一句，切到对轴或保存时按文本顺序匹配保留相同行的时间，未改文本不丢时间轴，未对轴行不带时间并与带时间行混合保存；对轴模式逐行显示时间戳、播放时空格逐行打点与撤销）；保存写 `.lrc` 并可在确认后写入 MP3/FLAC/M4A/OGG 内嵌歌词；按需从 LRCLIB 或网易云搜索下载（仅用户点击时联网）
- **格式**：MP3、FLAC、AAC(M4A)、ALAC、WAV、Vorbis(OGG)、AIFF（Symphonia 原生支持）
- **视图**：全部音乐 / 专辑 / 艺术家 / 流派 / 播放列表
- **搜索**：顶栏搜索框在全部音乐与各类网格走全局搜索（艺术家·专辑·曲目分组结果）；在专辑、艺术家、流派、播放列表详情页就地过滤当前列表，播放与加入队列只作用于可见曲目
- **播放列表**：新建 / 重命名 / 删除（删除前确认，删除后可在提示中撤销）；右键或详情页搜索添加曲目；详情页就地过滤、显示总时长与选中汇总；多选批量移除、复制 / 移动到其他列表；拖拽排序；从任意曲目列表拖起曲目到浮出的播放列表面板即可加入；播放、随机播放或整体加入队列；按文件路径关联曲库，重扫后仍保留
- **交互**：左侧常驻播放器与队列列（宽度、播放区高度可拖动并记忆）；切歌时当前曲目居中跟随；右键菜单（播放 / 加入队列 / 加入播放列表 / 编辑标签 / 资源管理器定位）；Ctrl/Shift 多选批量操作
- **动效**：视图/详情进入淡入上移、大封面交叉淡入、播放按钮按压反馈、拖拽投放面板滑入、队列/歌词页签淡入；播放中标题流光；支持「减少动效」（系统开启「减少动态效果」或设置开关任一生效，加载指示保留）
- **系统集成**：Windows SMTC 系统媒体控制（键盘媒体键，锁屏与音量弹层显示曲目与封面）
- **外观**：深色 / 浅色 / 跟随系统；自定义配色（随机生成 + 深浅两套各 12 色逐项微调）；质感三项独立四档（噪点颗粒 / 封面光晕 / 磨砂玻璃）；Ctrl `+` / `-` / `0` 界面缩放（80–150%）

## 界面预览

| 播放与队列 | 专辑网格 |
|:---:|:---:|
| <img src="docs/screenshots/playing.png" width="100%"> | <img src="docs/screenshots/albums.png" width="100%"> |
| 标题 shimmer、当前曲目居中跟随、可拖动宽度与高度 | 封面按原图比例显示 |

| 专辑详情 | 艺术家 |
|:---:|:---:|
| <img src="docs/screenshots/album-detail.png" width="100%"> | <img src="docs/screenshots/artists.png" width="100%"> |

| 流派 | 搜索 |
|:---:|:---:|
| <img src="docs/screenshots/genres.png" width="100%"> | <img src="docs/screenshots/search.png" width="100%"> |

| 悬浮播放组（悬停展开） | 浅色主题 |
|:---:|:---:|
| <img src="docs/screenshots/quick-actions.png" width="100%"> | <img src="docs/screenshots/light.png" width="100%"> |

## 技术栈

| 层 | 选型 |
|----|------|
| 桌面壳 | Tauri 2（Rust） |
| 前端 | React 19 + TypeScript + Vite + Tailwind CSS v4 + shadcn/ui + motion |
| 音频 | Symphonia 解码 → rodio 输出（全部在 Rust 端，前端只做遥控） |
| 元数据 | lofty |
| 网络 | reqwest（仅歌词下载，Windows 使用系统 TLS） |
| 存储 | SQLite（rusqlite，WAL） |
| 系统媒体 | souvlaki（Windows SMTC） |

## 安装

从 [Releases](https://github.com/ColoristSansi/Localplayer/releases) 下载 `Localplayer_<版本>_x64-setup.exe` 双击安装。

- 需要 Windows 10/11 与 WebView2 运行时
- 安装包未签名，SmartScreen 提示时选择「仍要运行」
- 应用数据位于 `%APPDATA%\com.localplayer.app`（曲库 SQLite 与封面缓存）

## 开发

前置：Node 22+、pnpm、Rust stable（MSVC 工具链）、Visual Studio 2022 Build Tools、WebView2 运行时。

```bash
pnpm install
pnpm tauri dev      # 开发运行
pnpm tauri build    # 构建 Release 与 NSIS 安装包
```

测试与检查：

```bash
pnpm test
cd src-tauri
cargo test
cargo clippy --all-targets
```

## 项目结构

```
src/                 React 前端（components/ hooks/ lib/）
src-tauri/src/       Rust 后端
  ├─ db.rs           曲库存储（SQLite）
  ├─ scan.rs         文件夹扫描、标签与封面提取
  ├─ lyrics.rs       歌词读取、LRC 序列化与标签安全写入
  ├─ tags.rs         属性标签编辑与安全写入
  ├─ lyrics_online.rs 歌词搜索下载（唯一联网模块）
  └─ player.rs       播放引擎（rodio）与 SMTC 媒体控制
docs/adr/            架构决策记录（ADR）
docs/PROJECT-MAP.md  项目地图（结构、文件职责、命令表、数据流）
docs/screenshots/    README 截图
GLOSSARY.md          领域术语表
```

## 文档

- [项目地图 docs/PROJECT-MAP.md](docs/PROJECT-MAP.md)
- [术语表 GLOSSARY.md](GLOSSARY.md)
- [架构决策记录 docs/adr/](docs/adr/)

## 许可证

[MIT](LICENSE)
