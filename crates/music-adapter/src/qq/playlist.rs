//! QQ音乐 —— 歌单。
//!
//! 职责：歌单实体本身，不涉及账号收藏关系（那在 user.rs）。
//!
//! 只读实现见 `live/playlist.rs`：
//! - 歌单详情与曲目：`music.srfDissInfo.DissInfo/CgiGetDiss`，自动翻页；
//! - 当前账号歌单：`music.musicasset.PlaylistBaseRead/GetPlaylistByUin`；
//! - “我喜欢”：固定目录 ID `201`，详情用 `disstid=0&dirid=201`。
//!
//! 写操作（创建、改名、增删曲目、收藏）需要额外的签名通道，本阶段不接入，
//! CLI 会明确报不支持，不会伪造成功。
//!
//! 注意：QQ 音乐的歌单接口分 Web 端（c.y.qq.com）与移动端两套，
//! 参数与返回结构不同，接入时需选定其中一套。
