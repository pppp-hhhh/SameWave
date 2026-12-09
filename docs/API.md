# API 参考

按 crate 与播放器拆分的公开 API 索引。**只包含当前真实存在的公开项**，骨架模块不在此列（见各 crate 的 README）。

## 目录

- [music-core](api/core.md)：统一领域模型（含账号/喜欢列表/每日推荐/听歌历史/云盘/关注歌手、专辑/歌手/MV 详情与 MV 直链、登录方式与账号槽位）、`Platform` trait、`PlatformCapabilities`、错误与状态。
- [music-adapter](api/adapter.md)：平台注册表，以及与平台无关的 `utils/`。
- [网易云音乐](api/netease.md)：`netease` 参数构造与 `netease::web` 网页版，含账号统计、喜欢列表/红心、每日推荐、二维码、手机号密码/短信、网易邮箱密码与浏览器 Cookie 导入。
- [酷狗音乐](api/kugou.md)：`kugou` 参数构造、`kugou::live` 社区网关、搜索/详情/MV/评论/榜单/推荐/电台/搜索建议、歌单读写、账号扩展、扫码/手机验证码/微信登录与会话导入、设备注册（`register_device`）。
- [QQ 音乐](api/qq.md)：`qq` 参数构造与 `qq::live` 社区 Web 接入，覆盖搜索、歌曲/专辑/歌手详情、取流、歌词与歌词检索、评论读写、相似歌曲、歌单读写、红心、榜单、歌单广场、推荐、电台、长音频播客、搜索建议、热搜、账户、手机 QQ/微信扫码、Cookie 导入与票据续期；音质映射显式区分 QQ 支持的档位。
- [music-player](api/player.md)：播放队列、歌词同步、音频播放线程、快照与 10 段均衡器。
- [music-service](api/service.md)：并发聚合搜索、同一首歌匹配、高质优先换源与自动降级、歌单迁移与账号会话巡检。
- [music-store](api/store.md)：配置、TUI 播放会话快照、账号凭据的安全存储与权限控制。
- [music-local](api/local.md)：本地目录扫描、音频标签、增量索引与播放列表导入导出。
- [music-cli](api/cli.md)：`samewave` 二进制的命令、全局参数与退出码，含个人账号、喜欢列表/红心、每日推荐、统一登录、会话导入、刷新与登出。
