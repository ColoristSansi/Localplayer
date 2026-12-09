# 桌面壳采用 Tauri 2

应用需要同时承载 Rust 音频管线（Symphonia / rodio）与 React 界面，因此需要一个带系统 WebView 的桌面壳。选择 Tauri 2：Rust 后端与前端通过 Tauri 命令/事件桥接，复用系统 WebView2，安装包约 10MB。

**Considered Options**
- Electron：Rust 需经 napi-rs 额外桥接，安装包 150MB+，内存开销大。
- 纯网页应用：无法运行 Rust，只能放弃 Symphonia，违背指定技术栈。
