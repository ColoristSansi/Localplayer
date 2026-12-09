# v1 范围边界：全格式解码，不做歌单 / 无缝 / 监视

v1 定位「标准本地播放器」。解码支持 Symphonia 原生全部格式：MP3、FLAC、AAC(M4A)、ALAC、WAV、Vorbis(OGG)、AIFF。明确不做：Opus 解码（Symphonia 不支持，单独引入 opus 库不划算）、gapless 无缝播放、用户自建歌单（只有单一播放队列）、歌词、均衡器、文件夹实时监视、列头排序。

**Consequences**
这些明确的不做既避免范围膨胀，也让代码结构保留余地：队列模型可扩展为歌单，输出层（rodio）可演进为自管 cpal 缓冲以支持 gapless 与 EQ。
