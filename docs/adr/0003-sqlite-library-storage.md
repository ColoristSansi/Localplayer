# 曲库持久化用 SQLite（rusqlite），元数据用 lofty

曲库数据存于应用数据目录下的单个 SQLite 文件（用 rusqlite 访问）：只有 `tracks`、`folders`、`playlists`、`playlist_entries`、`kv` 五张表，曲目与音乐文件夹在 `tracks` / `folders`，播放列表与条目在 `playlists` / `playlist_entries`，`kv` 存播放会话 `session`（播放队列、当前曲目、进度、循环、随机、音量）。专辑、艺术家、流派没有独立表，由前端按曲目标签聚合展示。设置、主题、缩放等界面偏好存前端 `localStorage`，不进 SQLite。扫描时用 lofty 读取标签与内嵌封面，封面提取为图片文件单独存放，数据库只存引用。增量扫描按「路径 + 修改时间 + 文件大小」（mtime + size）比对。

**Considered Options**
- JSON 文件：实现最简，但曲库变大后变慢，写入中断有损坏整库的风险。
- 仅用 Symphonia 自带元数据：少一个依赖，但标签覆盖与容错明显更弱。
