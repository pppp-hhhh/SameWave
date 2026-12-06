//! QQ音乐 —— 歌单。
//!
//! 职责：歌单实体本身，不涉及账号收藏关系（那在 user.rs）。
//!
//! 读取实现见 `live/playlist.rs`：
//! - 歌单详情与曲目：`music.srfDissInfo.DissInfo/CgiGetDiss`，自动翻页；
//! - 当前账号歌单：`music.musicasset.PlaylistBaseRead/GetPlaylistByUin`；
//! - “我喜欢”：固定目录 ID `201`，详情用 `disstid=0&dirid=201`。
//!
//! 写操作见 `live/playlist_write.rs` 与 `live/favorite.rs`：公开 `tid` 先解析成
//! 内部 `dirId`，加删曲目先把 `songmid` 转成数字 `songId/songType`；红心写入
//! 后必须读回确认。失败会明确报错，不会伪造成功。
//!
//! 注意：QQ 音乐的歌单接口分 Web 端（c.y.qq.com）与移动端两套，
//! 参数与返回结构不同，接入时需选定其中一套。
