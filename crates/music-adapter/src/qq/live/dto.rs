//! QQ 社区 Web 接口的响应 DTO。
//!
//! 只覆盖当前阶段需要的搜索、歌曲详情、vkey、歌单、账户与登录检查；
//! 字段大量使用 `alias`，因为 Web/App 不同入口的命名并不统一。

use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// QQ 返回码可能是数字或字符串。
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum QqCode {
    Number(i64),
    Text(String),
}

impl QqCode {
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Number(value) => Some(*value),
            Self::Text(value) => value.trim().parse().ok(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct SearchData {
    #[serde(default)]
    pub body: Option<SearchBody>,
}

#[derive(Debug, Default, Deserialize)]
pub struct SearchBody {
    #[serde(default, alias = "item_song", deserialize_with = "section_or_default")]
    pub song: SearchSection<SearchSong>,
    #[serde(default, deserialize_with = "section_or_default")]
    pub singer: SearchSection<QqSinger>,
    #[serde(default, alias = "item_album", deserialize_with = "section_or_default")]
    pub album: SearchSection<QqAlbum>,
    #[serde(
        default,
        alias = "item_songlist",
        deserialize_with = "section_or_default"
    )]
    pub songlist: SearchSection<QqPlaylist>,
    #[serde(default, alias = "item_mv", deserialize_with = "section_or_default")]
    pub mv: SearchSection<QqMv>,
}

/// `null` 与缺失都按空列表处理；QQ 在不同分类下会返回 `null`。
fn section_or_default<'de, D, T>(deserializer: D) -> Result<SearchSection<T>, D::Error>
where
    D: Deserializer<'de>,
    SearchSection<T>: Deserialize<'de>,
{
    Ok(Option::<SearchSection<T>>::deserialize(deserializer)?.unwrap_or_default())
}

/// 兼容 `{ "items": [...] }`、`{ "list": [...] }` 与直接数组三种形状。
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum SearchSection<T> {
    Wrapped {
        #[serde(default, alias = "items")]
        list: Vec<T>,
        #[serde(default, alias = "totalnum", alias = "total")]
        total_num: Option<usize>,
    },
    Direct(Vec<T>),
}

impl<T> Default for SearchSection<T> {
    fn default() -> Self {
        Self::Wrapped {
            list: Vec::new(),
            total_num: None,
        }
    }
}

impl<T> SearchSection<T> {
    pub fn into_items(self) -> Vec<T> {
        match self {
            Self::Wrapped { list, .. } => list,
            Self::Direct(items) => items,
        }
    }

    /// 上游报告的总匹配数；协议允许缺失。
    pub fn total(&self) -> Option<usize> {
        match self {
            Self::Wrapped { total_num, .. } => *total_num,
            Self::Direct(_) => None,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct SearchSong {
    #[serde(default, alias = "song_id", alias = "songid")]
    pub id: Option<i64>,
    #[serde(default, alias = "songmid", alias = "song_mid")]
    pub mid: String,
    #[serde(default, alias = "songname")]
    pub name: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub interval: Option<u32>,
    #[serde(default, alias = "singer")]
    pub singers: Vec<QqSinger>,
    #[serde(default, alias = "album")]
    pub album: Option<QqAlbum>,
    #[serde(default, alias = "file")]
    pub file: Option<QqFile>,
    #[serde(default, alias = "mediaMid")]
    pub media_mid: String,
    #[serde(default, rename = "type")]
    pub song_type: Option<i32>,
    /// 搜索结果里的词曲编摘要，例如「作词: <em>方文山</em>」。
    #[serde(default)]
    pub desc: Option<String>,
    /// 歌词检索返回的命中片段（新版路由）。
    #[serde(default, deserialize_with = "optional_text")]
    pub content: Option<String>,
    /// 歌词检索返回的歌词文本（旧版/兼容字段）。
    #[serde(default, deserialize_with = "optional_text")]
    pub lyric: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct QqSinger {
    #[serde(
        default,
        alias = "singerMid",
        alias = "singerMID",
        alias = "singer_mid"
    )]
    pub mid: String,
    #[serde(default, alias = "singerName", alias = "singer_name")]
    pub name: String,
    #[serde(default, deserialize_with = "string_or_empty")]
    pub title: String,
    #[serde(default, alias = "singerPic", alias = "singer_pic", alias = "pic")]
    pub pic: Option<String>,
}

impl QqSinger {
    pub fn display_name(&self) -> &str {
        display_name(&self.name, &self.title)
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct QqAlbum {
    #[serde(default, alias = "albumMid", alias = "album_mid", alias = "albummid")]
    pub mid: String,
    #[serde(default, alias = "albumName", alias = "album_name")]
    pub name: String,
    #[serde(default, deserialize_with = "string_or_empty")]
    pub title: String,
    #[serde(default, alias = "albumPic", alias = "album_pic", alias = "pic")]
    pub pic: Option<String>,
    #[serde(
        default,
        alias = "song_count",
        alias = "songnum",
        alias = "song_num",
        alias = "song_cnt"
    )]
    pub song_count: Option<u32>,
    #[serde(default, alias = "singer_list", alias = "singerList")]
    pub singer_list: Vec<QqSinger>,
    #[serde(default, alias = "singer_name", alias = "singername")]
    pub singer_name: String,
}

impl QqAlbum {
    pub fn display_name(&self) -> &str {
        display_name(&self.name, &self.title)
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct QqFile {
    #[serde(default, alias = "mediaMid", alias = "media_mid")]
    pub media_mid: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct QqPlaylist {
    #[serde(default, alias = "dissid", alias = "tid", alias = "disstid")]
    pub id: String,
    #[serde(default, alias = "dissname")]
    pub name: String,
    #[serde(default, deserialize_with = "string_or_empty")]
    pub title: String,
    #[serde(default)]
    pub creator: Option<QqCreator>,
    #[serde(default, alias = "nickname")]
    pub creator_name: String,
    #[serde(
        default,
        alias = "imgurl",
        alias = "pic",
        alias = "cover",
        alias = "logo"
    )]
    pub cover: Option<String>,
    #[serde(default, alias = "song_count", alias = "songnum", alias = "song_cnt")]
    pub song_count: Option<u32>,
}

impl QqPlaylist {
    pub fn display_name(&self) -> &str {
        display_name(&self.name, &self.title)
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct QqCreator {
    #[serde(default, alias = "nick")]
    pub name: String,
    #[serde(default)]
    pub title: String,
}

impl QqCreator {
    pub fn display_name(&self) -> &str {
        display_name(&self.name, &self.title)
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct QqMv {
    #[serde(default, rename = "vid")]
    pub id: String,
    #[serde(default, rename = "mvname", deserialize_with = "string_or_empty")]
    pub name: String,
    #[serde(default, alias = "title_main", deserialize_with = "string_or_empty")]
    pub title: String,
    #[serde(default, alias = "singer_name", alias = "singername")]
    pub singer_name: String,
    #[serde(default, alias = "pic", alias = "cover")]
    pub cover: Option<String>,
    #[serde(default)]
    pub duration: Option<u32>,
}

impl QqMv {
    pub fn display_name(&self) -> &str {
        display_name(&self.name, &self.title)
    }
}

fn display_name<'a>(name: &'a str, title: &'a str) -> &'a str {
    let name = name.trim();
    if name.is_empty() {
        title.trim()
    } else {
        name
    }
}

fn string_or_empty<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Deserialize)]
pub struct DetailData {
    #[serde(default, alias = "track")]
    pub track_info: Option<SearchSong>,
}

/// `CgiGetDiss` 的歌单详情。
#[derive(Debug, Default, Deserialize)]
pub struct DissData {
    #[serde(default)]
    pub dirinfo: Option<DissInfo>,
    #[serde(default)]
    pub songlist: Vec<SearchSong>,
    #[serde(default, rename = "total_song_num")]
    pub total_song_num: i64,
    #[serde(default)]
    pub hasmore: i64,
    #[serde(default)]
    pub accessed_byfav: i64,
}

/// 歌单基础信息。字段形状在公开歌单与“我喜欢”之间略有差异，全部按可选处理。
#[derive(Debug, Clone, Default, Deserialize)]
pub struct DissInfo {
    #[serde(default)]
    pub id: i64,
    #[serde(default, alias = "dirId", alias = "dir_id")]
    pub dirid: i64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub desc: String,
    #[serde(default)]
    pub picurl: String,
    #[serde(default)]
    pub songnum: i64,
    #[serde(default)]
    pub listennum: i64,
    #[serde(default)]
    pub host_nick: String,
    #[serde(default)]
    pub creator: Option<QqCreator>,
    #[serde(default, alias = "vecTagName", alias = "vec_tag_name")]
    pub vec_tagname: Vec<String>,
    #[serde(default, alias = "vecTagId", alias = "vec_tag_id")]
    pub vec_tagid: Vec<i64>,
    #[serde(default)]
    pub dir_show: i64,
    #[serde(default)]
    pub encrypt_uin: String,
}

/// `GetPlaylistByUin` 的账户歌单列表。
#[derive(Debug, Default, Deserialize)]
pub struct UserPlaylistData {
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub v_playlist: Vec<UserPlaylist>,
}

#[derive(Debug, Default, Deserialize)]
pub struct UserPlaylist {
    #[serde(default)]
    pub tid: i64,
    #[serde(default, alias = "dirId")]
    pub dirid: i64,
    #[serde(default, alias = "dirName", alias = "name")]
    pub title: String,
    #[serde(default, alias = "songNum", alias = "songnum")]
    pub song_count: i64,
    #[serde(default, alias = "picUrl")]
    pub cover: String,
    #[serde(default, alias = "bigpicUrl")]
    pub big_cover: String,
    #[serde(default)]
    pub nick: String,
}

/// `GetLoginUserInfo` 的个人资料。
#[derive(Debug, Default, Deserialize)]
pub struct LoginUserData {
    #[serde(default)]
    pub info: Option<LoginUserInfo>,
}

#[derive(Debug, Default, Deserialize)]
pub struct LoginUserInfo {
    #[serde(default)]
    pub nick: String,
    #[serde(default)]
    pub logo: String,
}

/// `vip_login_base` 的会员信息。
#[derive(Debug, Default, Deserialize)]
pub struct VipData {
    #[serde(default)]
    pub svip: i64,
    #[serde(default)]
    pub identity: VipIdentity,
}

#[derive(Debug, Default, Deserialize)]
pub struct VipIdentity {
    #[serde(default)]
    pub vip: i64,
    #[serde(default, alias = "HugeVip")]
    pub huge_vip: i64,
}

/// 关注歌手列表的分页头。
#[derive(Debug, Default, Deserialize)]
pub struct FollowSingerData {
    #[serde(default, alias = "Total")]
    pub total: i64,
}

#[derive(Debug, Default, Deserialize)]
pub struct VkeyData {
    #[serde(default)]
    pub expiration: Option<QqCode>,
    #[serde(default)]
    pub sip: Vec<String>,
    #[serde(default)]
    pub midurlinfo: Vec<VkeyItem>,
}

#[derive(Debug, Default, Deserialize)]
pub struct VkeyItem {
    #[serde(default)]
    pub filename: String,
    #[serde(default)]
    pub purl: String,
    #[serde(default)]
    pub result: Option<QqCode>,
}

pub fn code_i64(value: &serde_json::Value, key: &str) -> Option<i64> {
    value.get(key).and_then(|code| match code {
        serde_json::Value::Number(number) => number.as_i64(),
        serde_json::Value::String(text) => text.trim().parse().ok(),
        _ => None,
    })
}

/// 数字或字符串 ID 统一转成字符串；缺失/对象按空串处理。
fn text_or_empty<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(Value::String(text)) => text,
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    })
}

/// 数字或字符串计数统一转成 i64；缺失/非法按 0 处理。
fn i64_or_zero<'de, D>(deserializer: D) -> Result<i64, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(Value::Number(number)) => number.as_i64().unwrap_or(0),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(0),
        _ => 0,
    })
}

fn optional_text<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(Value::String(text)) => Some(text),
        Some(Value::Number(number)) => Some(number.to_string()),
        _ => None,
    })
}

fn vec_or_default<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
}

/// 推荐流：`music.recommend.RecommendFeed/get_recommend_feed`。
#[derive(Debug, Default, Deserialize)]
pub struct RecommendFeedData {
    #[serde(
        default,
        alias = "vShelf",
        alias = "vshelf",
        deserialize_with = "vec_or_default"
    )]
    pub v_shelf: Vec<RecommendShelf>,
}

#[derive(Debug, Default, Deserialize)]
pub struct RecommendShelf {
    #[serde(
        default,
        alias = "vNiche",
        alias = "vniche",
        deserialize_with = "vec_or_default"
    )]
    pub v_niche: Vec<RecommendNiche>,
}

#[derive(Debug, Default, Deserialize)]
pub struct RecommendNiche {
    #[serde(
        default,
        alias = "vCard",
        alias = "vcard",
        deserialize_with = "vec_or_default"
    )]
    pub v_card: Vec<RecommendCard>,
}

#[derive(Debug, Default, Deserialize)]
pub struct RecommendCard {
    #[serde(default, deserialize_with = "text_or_empty")]
    pub id: String,
    #[serde(default, deserialize_with = "i64_or_zero")]
    pub subtype: i64,
    #[serde(default)]
    pub title: String,
}

/// 歌单广场：`music.playlist.PlaylistSquare/GetRecommendFeed`。
#[derive(Debug, Default, Deserialize)]
pub struct PlaylistSquareData {
    #[serde(
        default,
        rename = "List",
        alias = "list",
        deserialize_with = "vec_or_default"
    )]
    pub list: Vec<PlaylistSquareEntry>,
}

#[derive(Debug, Default, Deserialize)]
pub struct PlaylistSquareEntry {
    #[serde(default, rename = "Playlist", alias = "playlist")]
    pub playlist: Option<PlaylistSquare>,
}

#[derive(Debug, Default, Deserialize)]
pub struct PlaylistSquare {
    #[serde(default)]
    pub basic: Option<PlaylistBasic>,
}

#[derive(Debug, Default, Deserialize)]
pub struct PlaylistBasic {
    #[serde(default, deserialize_with = "i64_or_zero")]
    pub tid: i64,
    #[serde(default, deserialize_with = "i64_or_zero")]
    pub dirid: i64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub cover: Option<PlaylistCover>,
    #[serde(default)]
    pub creator: Option<PlaylistCreator>,
    #[serde(default, deserialize_with = "i64_or_zero")]
    pub song_cnt: i64,
}

#[derive(Debug, Default, Deserialize)]
pub struct PlaylistCover {
    #[serde(default)]
    pub small_url: String,
    #[serde(default)]
    pub medium_url: String,
    #[serde(default)]
    pub big_url: String,
}

impl PlaylistCover {
    pub fn best(&self) -> Option<String> {
        [&self.big_url, &self.medium_url, &self.small_url]
            .into_iter()
            .map(|value| value.trim())
            .find(|value| !value.is_empty())
            .map(str::to_string)
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct PlaylistCreator {
    #[serde(default, deserialize_with = "text_or_empty")]
    pub nick: String,
    #[serde(default, deserialize_with = "text_or_empty")]
    pub uin: String,
}

/// 音乐电台：`pf.radiosvr/GetRadiolist`。
#[derive(Debug, Default, Deserialize)]
pub struct RadioListData {
    #[serde(default, deserialize_with = "vec_or_default")]
    pub radio_list: Vec<RadioGroup>,
}

#[derive(Debug, Default, Deserialize)]
pub struct RadioGroup {
    #[serde(default, deserialize_with = "vec_or_default")]
    pub list: Vec<RadioStation>,
}

#[derive(Debug, Default, Deserialize)]
pub struct RadioStation {
    #[serde(default, deserialize_with = "text_or_empty")]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, alias = "listenDesc")]
    pub listen_desc: String,
    #[serde(default, alias = "picUrl", alias = "pic_url")]
    pub pic_url: String,
}

/// 音乐电台曲目：`pf.radiosvr/GetRadiosonglist`。
#[derive(Debug, Default, Deserialize)]
pub struct RadioSongsData {
    #[serde(default, deserialize_with = "vec_or_default")]
    pub track_list: Vec<SearchSong>,
}

/// 长音频 / 播客列表：`music.longRadio.recommend/getRadioList`。
#[derive(Debug, Default, Deserialize)]
pub struct LongAudioListData {
    #[serde(default, alias = "radioList", deserialize_with = "vec_or_default")]
    pub radio_list: Vec<LongAudioItem>,
}

#[derive(Debug, Default, Deserialize)]
pub struct LongAudioItem {
    #[serde(default, deserialize_with = "text_or_empty")]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub cover: String,
    #[serde(default)]
    pub miscellany: Option<LongAudioMiscellany>,
}

#[derive(Debug, Default, Deserialize)]
pub struct LongAudioMiscellany {
    #[serde(default)]
    pub anchor: String,
    #[serde(default)]
    pub recommend: String,
}

/// 私人 FM：`music.radioProxy.MbTrackRadioSvr/get_radio_track`。
#[derive(Debug, Default, Deserialize)]
pub struct FmData {
    #[serde(default, deserialize_with = "vec_or_default")]
    pub tracks: Vec<SearchSong>,
}

/// 搜索建议：`music.smartboxCgi.SmartBoxCgi/GetSmartBoxResult`。
#[derive(Debug, Default, Deserialize)]
pub struct SmartBoxData {
    #[serde(default, deserialize_with = "vec_or_default")]
    pub items: Vec<SmartBoxItem>,
}

#[derive(Debug, Default, Deserialize)]
pub struct SmartBoxItem {
    #[serde(default)]
    pub hint: String,
}

/// 热搜：`music.musicsearch.HotkeyService/GetHotkeyForQQMusicMobile`。
#[derive(Debug, Default, Deserialize)]
pub struct HotKeyData {
    #[serde(
        default,
        alias = "hotkey",
        alias = "vecHotkey",
        deserialize_with = "vec_or_default"
    )]
    pub vec_hotkey: Vec<HotKeyItem>,
}

#[derive(Debug, Default, Deserialize)]
pub struct HotKeyItem {
    #[serde(default)]
    pub query: String,
}

/// 专辑详情：`music.musichallAlbum.AlbumInfoServer/GetAlbumDetail`。
#[derive(Debug, Default, Deserialize)]
pub struct AlbumDetailData {
    #[serde(default, alias = "basicInfo")]
    pub basic_info: AlbumBasicInfo,
    #[serde(default)]
    pub singer: AlbumSingers,
    #[serde(default)]
    pub company: Option<AlbumCompany>,
}

#[derive(Debug, Default, Deserialize)]
pub struct AlbumBasicInfo {
    #[serde(default, alias = "albumID", deserialize_with = "i64_or_zero")]
    pub album_id: i64,
    #[serde(default, alias = "albumMid")]
    pub album_mid: String,
    #[serde(default, alias = "albumName")]
    pub album_name: String,
    #[serde(default)]
    pub desc: String,
    #[serde(default, alias = "publishDate")]
    pub publish_date: String,
    #[serde(default, alias = "albumTranName")]
    pub album_tran_name: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct AlbumSingers {
    #[serde(default, alias = "singerList", deserialize_with = "vec_or_default")]
    pub singer_list: Vec<QqSinger>,
}

#[derive(Debug, Default, Deserialize)]
pub struct AlbumCompany {
    #[serde(default)]
    pub name: String,
}

/// 专辑曲目：`music.musichallAlbum.AlbumSongList/GetAlbumSongList`。
#[derive(Debug, Default, Deserialize)]
pub struct AlbumSongListData {
    #[serde(default, alias = "totalNum", deserialize_with = "i64_or_zero")]
    pub total_num: i64,
    #[serde(default, alias = "songList", deserialize_with = "vec_or_default")]
    pub song_list: Vec<AlbumSongEntry>,
}

#[derive(Debug, Default, Deserialize)]
pub struct AlbumSongEntry {
    #[serde(default, alias = "songInfo")]
    pub song_info: SearchSong,
}

/// 歌手资料：`music.musichallSinger.SingerInfoInter/GetSingerDetail`。
#[derive(Debug, Default, Deserialize)]
pub struct SingerDetailData {
    #[serde(default, deserialize_with = "vec_or_default")]
    pub singer_list: Vec<SingerRecord>,
}

#[derive(Debug, Default, Deserialize)]
pub struct SingerRecord {
    #[serde(default, alias = "basic_info")]
    pub basic_info: SingerBasicInfo,
    #[serde(default, alias = "ex_info")]
    pub ex_info: SingerExtraInfo,
}

#[derive(Debug, Default, Deserialize)]
pub struct SingerBasicInfo {
    #[serde(default, alias = "singer_mid")]
    pub singer_mid: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct SingerExtraInfo {
    #[serde(default)]
    pub desc: String,
    #[serde(default, alias = "foreign_name")]
    pub foreign_name: String,
}

/// 歌手歌曲：`musichall.song_list_server/GetSingerSongList`。
#[derive(Debug, Default, Deserialize)]
pub struct SingerSongListData {
    #[serde(default, alias = "totalNum", deserialize_with = "i64_or_zero")]
    pub total_num: i64,
    #[serde(default, alias = "songList", deserialize_with = "vec_or_default")]
    pub song_list: Vec<AlbumSongEntry>,
}

/// 歌手专辑：`music.musichallAlbum.AlbumListServer/GetAlbumList`。
#[derive(Debug, Default, Deserialize)]
pub struct SingerAlbumListData {
    #[serde(default, deserialize_with = "i64_or_zero")]
    pub total: i64,
    #[serde(default, alias = "albumList", deserialize_with = "vec_or_default")]
    pub album_list: Vec<SingerAlbum>,
}

#[derive(Debug, Default, Deserialize)]
pub struct SingerAlbum {
    #[serde(default, alias = "albumMid")]
    pub album_mid: String,
    #[serde(default, alias = "albumID", deserialize_with = "i64_or_zero")]
    pub album_id: i64,
    #[serde(default, alias = "albumName")]
    pub album_name: String,
    #[serde(default, alias = "totalNum", deserialize_with = "i64_or_zero")]
    pub song_count: i64,
}
