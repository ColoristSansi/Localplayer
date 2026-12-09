# 音频解码与输出都在 Rust 端，前端只做遥控

Symphonia 只把文件解码为 PCM，不负责出声。我们决定：Symphonia 解码出的 PCM 经 rodio 直接送到声卡；暂停、进度、音量、队列推进等播放状态机全部在 Rust 侧管理，前端通过 Tauri 命令与事件做遥控和显示。

**Considered Options**
- PCM 流回前端用 WebAudio 播放：长播传输开销、seek 同步与后台限流都是坑。
- cpal 手写环形缓冲与混音器：控制力最强，但 v1 工作量过大。将来做 EQ / 淡入淡出时，可在此基础上平滑演进。
