# Localplayer

本地音乐播放器 · Windows 桌面应用

离线扫描本地音乐文件夹、建立曲库并播放。界面使用 React + shadcn/ui，解码与出声全部在 Rust 端；只有你主动下载歌词时才会联网。

![主界面](docs/screenshots/main.png)

## 功能

- **曲库**：多文件夹管理；启动时增量扫描 + 手动全量重扫；读取标签与内嵌封面；自动修复 GBK 老标签；跳过损坏文件与 Opus 文件
- **播放**：随机 / 循环 / 播放队列；重启恢复队列、进度、模式与音量；可选「无缝播放（实验）」与「交叉淡化」（1–12 秒可调，仅自动切歌，两者互斥）
- **歌词**：优先读同目录 `.lrc`，缺失时读内嵌歌词；编辑分「纯文本 / 对轴」双模式，播放时空格逐行打点；保存写 `.lrc` 与内嵌标签；按需从 LRCLIB 或网易云下载
- **标签编辑**：曲目右键「编辑标签…」，可改标题、艺术家、专辑、专辑艺术家、流派；支持多选批量、从文件名填充、多值与还原
- **播放列表**：新建 / 重命名 / 删除（可撤销）；详情页过滤与批量整理；拖拽排序与拖入加入；按文件路径关联曲库
- **搜索**：顶栏搜索在顶层视图走全局搜索，在专辑 / 艺术家 / 流派 / 播放列表详情页就地过滤
- **视图**：全部音乐 / 专辑 / 艺术家 / 流派 / 播放列表
- **动效**：视图淡入、封面交叉淡入、标题流光等克制动效；支持「减少动效」开关（同时跟随系统设置）
- **外观**：深色 / 浅色 / 跟随系统；自定义配色；质感三项四档；界面缩放（80–150%）
- **系统集成**：Windows SMTC 媒体控制（媒体键、锁屏与音量弹层）；托盘图标常驻（左键显示/隐藏主窗口，右键播放/暂停、上一首、下一首、显示主窗口、退出）；关闭主窗口隐藏到托盘并继续播放；迷你播放窗口（顶栏入口，置顶、无边框、可拖动、记住位置）；任务栏缩略图「上一首 / 播放暂停 / 下一首」按钮；悬停任务栏图标时的缩略图与实时预览为专辑封面按自身比例等比缩放、完整显示并贴满一个方向（余下区域透明；无封面/损坏时透明底居中显示应用图标；无当前曲目回退窗口截图），歌曲信息以「标题 — 艺术家 — Localplayer」显示在工具提示与窗口标题中
- **格式**：MP3、FLAC、AAC(M4A)、ALAC、WAV、Vorbis(OGG)、AIFF

## 界面预览

| 播放与队列 | 专辑网格 |
|:---:|:---:|
| <img src="docs/screenshots/playing.png" width="100%"> | <img src="docs/screenshots/albums.png" width="100%"> |
| 播放中 · 当前曲目居中跟随 | 专辑封面按原图比例显示 |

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
- 应用数据位于 `%APPDATA%\com.localplayer.app`（曲库数据库与封面缓存）

## 开发

前置：Node 22+、pnpm、Rust stable（MSVC 工具链）、Visual Studio 2022 Build Tools、WebView2 运行时。

```bash
pnpm install
pnpm tauri dev      # 开发运行
pnpm tauri build    # 构建 Release 与 NSIS 安装包
```

检查：

```bash
pnpm test
cd src-tauri && cargo test && cargo clippy --all-targets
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
  ├─ taskbar.rs      Windows 任务栏集成（缩略图按钮 + 封面按比例贴边缩略图/实时预览 + 工具提示与窗口标题同步）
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
