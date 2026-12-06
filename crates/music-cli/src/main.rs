//! SameWave —— 多平台音乐聚合播放器入口。
//!
//! 无子命令时直接启动交互式 TUI；子命令继续提供脚本化 CLI。
//!
//! 命令：
//! - sources    : 各平台登录状态
//! - account    : 个人账号资料、会员与歌单统计
//! - categories : 各平台官方搜索分类对照表
//! - playlist   : 各平台歌单读取、管理、红心与收藏
//! - search     : 按官方分类并发搜索（song/album/artist/playlist/mv/lyric）
//! - album      : 专辑详情、曲目与发行信息（可选平台）
//! - artist     : 歌手详情、热门歌曲与专辑（可选平台）
//! - song       : 单曲详情、歌词、评论与相似歌曲（可选平台）
//! - comment    : QQ 歌曲评论的发表、删除与点赞
//! - mv         : MV 详情、清晰度与播放直链
//! - recommend  : 每日推荐、私人 FM、推荐歌单与场景音乐
//! - radio      : 电台与长音频
//! - suggest    : 搜索建议、热搜与默认搜索词
//! - play       : 单曲搜索 -> 探测版权 -> 自动换源 -> 取播放直链
//! - local      : 本地音乐扫描、搜索、播放与播放列表导入导出
//! - tui        : 交互式终端播放器（搜索 / 队列 / 歌词 / 播放控制）

mod app;
mod browser_cookie;
mod qr;
mod render;
mod session;
mod tui;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "samewave",
    version,
    about = "SameWave：多平台音乐聚合播放器（默认启动 TUI）"
)]
struct Cli {
    /// 输出调试日志
    #[arg(long, global = true)]
    verbose: bool,

    /// 兼容旧参数；酷狗默认启用，签名材料齐全时自动使用社区网关
    #[arg(long, global = true)]
    kugou_live: bool,

    /// 省略子命令时启动 TUI
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// 查看各平台登录状态
    Sources,

    /// 查看个人账号资料、会员状态与歌单统计
    Account {
        /// 平台: netease | kugou | qq
        #[arg(default_value = "qq")]
        platform: String,

        /// 显示听歌历史条数（酷狗）
        #[arg(long, value_name = "N")]
        history: Option<usize>,

        /// 显示云盘曲目条数（酷狗）
        #[arg(long, value_name = "N")]
        cloud: Option<usize>,

        /// 显示关注歌手条数（酷狗）
        #[arg(long, value_name = "N")]
        follows: Option<usize>,

        /// 显示粉丝条数（酷狗）
        #[arg(long, value_name = "N")]
        fans: Option<usize>,
    },

    /// 查看各平台官方搜索分类对照表
    Categories,

    /// 登录：二维码、手机号密码/短信、邮箱密码或会话导入
    Login {
        /// 登录平台: netease | qq | kugou
        #[arg(default_value = "netease")]
        platform: String,

        /// 登录方式 id（如 web-qr / mobile-password / mobile-captcha / email-password /
        /// app-qr / qq-qr）；省略时使用该平台已接入的方式
        #[arg(long)]
        method: Option<String>,

        /// 手机号登录使用的手机号（网易云 / 酷狗）
        #[arg(long)]
        phone: Option<String>,

        /// 网易云手机号登录使用的国家/地区码
        #[arg(long, default_value = "86")]
        country_code: String,

        /// 网易云邮箱登录使用的网易邮箱
        #[arg(long)]
        email: Option<String>,

        /// 短信验证码（网易云不填时提示输入；酷狗配合 --send-code 使用）
        #[arg(long)]
        captcha: Option<String>,

        /// 从 stdin 读取登录密码（适合脚本；不会写入命令行历史）
        #[arg(
            long,
            conflicts_with_all = [
                "input_file",
                "input_stdin",
                "browser",
                "profile",
                "clear_session",
                "list_methods"
            ]
        )]
        password_stdin: bool,

        /// 兼容脚本：从文件读取 Cookie 导出或酷狗会话 JSON（别名 --cookie-file）
        #[arg(
            long,
            visible_alias = "cookie-file",
            value_name = "PATH",
            conflicts_with_all = [
                "input_stdin",
                "browser",
                "profile",
                "clear_session",
                "list_methods"
            ]
        )]
        input_file: Option<PathBuf>,

        /// 兼容脚本：从 stdin 读取 Cookie（别名 --cookie）
        #[arg(
            long,
            visible_alias = "cookie",
            conflicts_with_all = [
                "input_file",
                "browser",
                "profile",
                "clear_session",
                "list_methods"
            ]
        )]
        input_stdin: bool,

        /// 从本机浏览器导入 Cookie: chrome|chromium|brave|arc|dia|edge|firefox|safari
        #[arg(
            long,
            value_name = "BROWSER",
            conflicts_with_all = ["clear_session", "list_methods"]
        )]
        browser: Option<String>,

        /// 浏览器 profile 目录名或显示名；省略时自动检测并在终端选择
        #[arg(
            long,
            value_name = "PROFILE",
            conflicts_with_all = ["clear_session", "list_methods"]
        )]
        profile: Option<String>,

        /// 删除该平台已保存的本地会话（别名 --logout）
        #[arg(
            long,
            visible_alias = "logout",
            conflicts_with_all = ["input_file", "input_stdin", "list_methods"]
        )]
        clear_session: bool,

        /// 列出该平台声明的登录方式（别名 --methods）
        #[arg(long, visible_alias = "methods")]
        list_methods: bool,

        /// 重新输入酷狗登录签名材料并写入 macOS Keychain（仅 kugou）
        #[arg(long = "reset-kugou-salt")]
        reset_kugou_salt: bool,

        /// 酷狗：发送手机验证码（配合 --phone）
        #[arg(long)]
        send_code: bool,

        /// 酷狗：用已保存的 token 刷新登录态
        #[arg(long)]
        refresh: bool,
    },

    /// 删除本地登录会话；--all 删除三个平台的会话
    Logout {
        /// 平台: netease | qq | kugou
        #[arg(default_value = "netease")]
        platform: String,

        /// 删除三个平台的全部本地会话
        #[arg(long)]
        all: bool,
    },

    /// 刷新或复核本地登录态（酷狗/QQ 会真实刷新票据）
    Refresh {
        /// 平台: netease | qq | kugou
        #[arg(default_value = "netease")]
        platform: String,
    },

    /// 酷狗签名材料：同步到 Keychain 或查看状态
    KugouSalt {
        #[command(subcommand)]
        action: KugouSaltCommand,
    },

    /// 酷狗设备注册：刷新 dfid 或查看设备状态
    KugouDevice {
        #[command(subcommand)]
        action: KugouDeviceCommand,
    },

    /// 歌单：查看、列表、创建、编辑、增删曲目与收藏
    Playlist {
        /// 平台: netease（默认）| kugou（读写）| qq（读写）
        #[arg(short = 'p', long, global = true, default_value = "netease")]
        platform: String,

        #[command(subcommand)]
        action: PlaylistCommand,
    },

    /// 歌单迁移：默认只 dry-run，确认后加 --execute 才写入目标平台
    Migrate {
        /// 源平台: netease | kugou | qq
        source_platform: String,

        /// 源歌单 ID
        source_playlist_id: String,

        /// 目标平台: netease | kugou | qq
        #[arg(long, default_value = "qq")]
        to: String,

        /// 目标歌单名；不填使用「源歌单名（迁移）」
        #[arg(long)]
        name: Option<String>,

        /// 真正创建歌单并写曲目；不加时只输出匹配报告
        #[arg(long)]
        execute: bool,

        /// 目标歌单设为私密
        #[arg(long)]
        private: bool,

        /// 每首源曲目在目标平台的搜索条数
        #[arg(long, default_value_t = 5)]
        search_limit: usize,

        /// 加歌接口的批大小
        #[arg(long, default_value_t = 50)]
        batch_size: usize,
    },

    /// 按官方分类搜索
    Search {
        /// 关键词（歌名、歌手、专辑名等）
        keyword: String,

        /// 搜索分类: song | album | artist | playlist | mv | lyric
        #[arg(short, long, default_value = "song")]
        category: String,

        /// 只搜索某个平台: netease | kugou | qq
        #[arg(short = 'p', long = "only", visible_alias = "platform")]
        only: Option<String>,

        /// 每个平台返回条数
        #[arg(short, long, default_value_t = 5)]
        limit: usize,
    },

    /// 专辑详情、曲目与发行信息
    Album {
        /// 关键词（专辑名或歌手名）
        keyword: String,

        /// 选择搜索结果中的第 N 张（从 1 开始）
        #[arg(long, default_value_t = 1)]
        pick: usize,

        /// 指定平台: netease | kugou | qq（默认按 netease → kugou → qq 顺序）
        #[arg(long)]
        from: Option<String>,

        /// 只使用某个平台: netease | kugou | qq
        #[arg(short = 'p', long = "only", visible_alias = "platform")]
        only: Option<String>,

        /// 显示的曲目数；0 表示不显示曲目
        #[arg(long, default_value_t = 20)]
        tracks: usize,
    },

    /// 歌手详情、热门歌曲与热门专辑
    Artist {
        /// 关键词（歌手名）
        keyword: String,

        /// 选择搜索结果中的第 N 位（从 1 开始）
        #[arg(long, default_value_t = 1)]
        pick: usize,

        /// 指定平台: netease | kugou | qq（默认按 netease → kugou → qq 顺序）
        #[arg(long)]
        from: Option<String>,

        /// 只使用某个平台: netease | kugou | qq
        #[arg(short = 'p', long = "only", visible_alias = "platform")]
        only: Option<String>,

        /// 显示的热门歌曲数；0 表示不显示
        #[arg(long, default_value_t = 20)]
        songs: usize,

        /// 显示的热门专辑数；0 表示不显示
        #[arg(long, default_value_t = 10)]
        albums: usize,
    },

    /// 单曲详情、歌词、评论与相似歌曲
    Song {
        /// 关键词（默认取搜索结果第一首）
        keyword: String,

        /// 选择搜索结果中的第 N 首（从 1 开始）
        #[arg(long, default_value_t = 1)]
        pick: usize,

        /// 指定平台: netease | kugou | qq（默认按 netease → kugou → qq 顺序）
        #[arg(long)]
        from: Option<String>,

        /// 只使用某个平台: netease | kugou | qq
        #[arg(short = 'p', long = "only", visible_alias = "platform")]
        only: Option<String>,

        /// 显示歌曲详情与当前账号可播放性
        #[arg(long)]
        info: bool,

        /// 显示 LRC 歌词与翻译
        #[arg(long)]
        lyrics: bool,

        /// 显示热评；可指定条数
        #[arg(long)]
        comments: Option<usize>,

        /// 评论改为最新优先
        #[arg(long = "new")]
        new_comments: bool,

        /// 显示相似歌曲；可指定条数
        #[arg(long)]
        similar: Option<usize>,
    },

    /// QQ 歌曲评论的发表、删除与点赞
    Comment {
        #[command(subcommand)]
        action: CommentCommand,
    },

    /// MV 详情、清晰度与播放直链
    Mv {
        /// 关键词（MV 名或歌手名）
        keyword: String,

        /// 选择搜索结果中的第 N 个（从 1 开始）
        #[arg(long, default_value_t = 1)]
        pick: usize,

        /// 请求清晰度: 240 | 480 | 720 | 1080 | 2160
        #[arg(long, default_value_t = 720)]
        br: u32,

        /// 指定平台: netease | kugou | qq（默认按 netease → kugou → qq 顺序）
        #[arg(long)]
        from: Option<String>,

        /// 只使用某个平台: netease | kugou | qq
        #[arg(short = 'p', long = "only", visible_alias = "platform")]
        only: Option<String>,
    },

    /// 搜索并播放：先探测版权，不可用则自动换源
    Play {
        /// 关键词（歌名或歌手）
        keyword: String,

        /// 音质: 128k | 320k | flac | flac24bit | hires | viper_atmos | viper_clear | viper_tape | dsd
        #[arg(short, long, default_value = "320k")]
        quality: String,

        /// 首选平台: netease | kugou | qq
        #[arg(long)]
        from: Option<String>,

        /// 只搜索某个平台: netease | kugou | qq
        #[arg(short = 'p', long = "only", visible_alias = "platform")]
        only: Option<String>,
    },

    /// 打开交互式终端播放器
    Tui {
        /// 启动后自动搜索的关键词
        keyword: Option<String>,

        /// 音质: 128k | 320k | flac | flac24bit | hires | viper_atmos | viper_clear | viper_tape | dsd
        #[arg(short, long, default_value = "320k")]
        quality: String,

        /// 首选平台: netease | kugou | qq
        #[arg(long)]
        from: Option<String>,

        /// 只搜索某个平台: netease | kugou | qq
        #[arg(short = 'p', long = "only", visible_alias = "platform")]
        only: Option<String>,
    },

    /// 推荐流：每日推荐、私人 FM、推荐歌单
    Recommend {
        /// 平台: netease | kugou | qq
        #[arg(short = 'p', long, global = true, default_value = "netease")]
        platform: String,

        #[command(subcommand)]
        action: RecommendCommand,
    },

    /// 音乐电台：列表与曲目
    Radio {
        /// 平台: netease | kugou | qq
        #[arg(short = 'p', long, global = true, default_value = "qq")]
        platform: String,

        #[command(subcommand)]
        action: RadioCommand,
    },

    /// 搜索建议与热搜
    Suggest {
        /// 输入的关键词；使用 --hot 时可省略
        keyword: Option<String>,

        /// 查看热搜词
        #[arg(long)]
        hot: bool,

        /// 查看平台默认搜索词
        #[arg(long)]
        default: bool,

        /// 返回条数
        #[arg(short, long, default_value_t = 10)]
        limit: usize,

        /// 平台: netease | kugou | qq
        #[arg(short = 'p', long, default_value = "qq")]
        platform: String,
    },

    /// 本地音乐：扫描目录、浏览、播放与播放列表导入导出
    Local {
        /// 本地库索引路径；默认 ~/.config/music-player/local-library.json
        #[arg(long, global = true)]
        index: Option<PathBuf>,

        #[command(subcommand)]
        action: LocalCommand,
    },
}

impl Default for Command {
    fn default() -> Self {
        Self::Tui {
            keyword: None,
            quality: "320k".into(),
            from: None,
            only: None,
        }
    }
}

#[derive(Subcommand, Debug)]
pub(crate) enum KugouSaltCommand {
    /// 从公开社区源获取三项签名材料并写入 macOS Keychain
    Sync {
        /// 覆盖来源 URL
        #[arg(long)]
        source: Option<String>,

        /// 已有材料时也重新获取
        #[arg(long)]
        force: bool,
    },

    /// 查看三项签名材料是否已配置（不显示值）
    Status,
}

#[derive(Subcommand, Debug)]
pub(crate) enum KugouDeviceCommand {
    /// 调用官方设备注册接口刷新 dfid，并写回登录会话
    Register,

    /// 查看会话中的设备标识是否完整（不显示具体值）
    Status,
}

#[derive(Subcommand, Debug)]
pub(crate) enum PlaylistCommand {
    /// 按关键词搜索歌单
    Search {
        keyword: String,
        #[arg(short, long, default_value_t = 20)]
        limit: usize,
        #[arg(long, default_value_t = 0)]
        offset: usize,
    },

    /// 查看歌单元数据与详情附带的前 10 首
    Show { id: String },

    /// 按歌单原始顺序查看曲目；不传 --limit 时取全部
    Tracks {
        id: String,
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long, default_value_t = 0)]
        offset: usize,
    },

    /// 当前账号的歌单；不传 --limit 时自动翻页取全部
    Mine {
        #[arg(short, long)]
        limit: Option<usize>,
        #[arg(long, default_value_t = 0)]
        offset: usize,
    },

    /// 歌单广场
    Square {
        #[arg(long, default_value = "全部")]
        cat: String,
        #[arg(long, default_value = "hot")]
        order: String,
        #[arg(short, long, default_value_t = 20)]
        limit: usize,
        #[arg(long, default_value_t = 0)]
        offset: usize,
    },

    /// 官方榜单列表（榜单本身也是歌单）
    Toplist {
        #[arg(short, long, default_value_t = 20)]
        limit: usize,
    },

    /// 我喜欢的音乐；按收藏顺序分页
    Liked {
        #[arg(short, long, default_value_t = 50)]
        limit: usize,
        #[arg(long, default_value_t = 0)]
        offset: usize,
    },

    /// 为单曲点红心
    Like { song_id: String },

    /// 取消单曲红心
    Unlike { song_id: String },

    /// 创建歌单
    Create {
        name: String,
        /// 创建为私密歌单
        #[arg(long)]
        private: bool,
    },

    /// 重命名歌单
    Rename { id: String, name: String },

    /// 修改歌单描述
    Desc { id: String, text: String },

    /// 修改歌单标签（逗号分隔，如 华语,流行）
    Tags {
        id: String,
        #[arg(value_delimiter = ',', required = true)]
        tags: Vec<String>,
    },

    /// 向歌单添加歌曲
    Add {
        id: String,
        #[arg(required = true)]
        song_ids: Vec<String>,
    },

    /// 从歌单移除歌曲
    Del {
        id: String,
        #[arg(required = true)]
        song_ids: Vec<String>,
    },

    /// 删除自己的歌单（必须显式 --yes）
    Delete {
        id: String,
        #[arg(long)]
        yes: bool,
    },

    /// 收藏歌单
    Subscribe { id: String },

    /// 取消收藏歌单
    Unsubscribe { id: String },
}

#[derive(Subcommand, Debug)]
pub(crate) enum RecommendCommand {
    /// 每日推荐（账号级，未登录会明确报错）
    Daily {
        #[arg(short, long, default_value_t = 30)]
        limit: usize,
    },

    /// 私人 FM / 猜你喜欢
    Fm {
        #[arg(short, long, default_value_t = 15)]
        limit: usize,
    },

    /// 首页推荐歌单 / 歌单广场
    Playlists {
        #[arg(short, long, default_value_t = 12)]
        limit: usize,
        #[arg(long, default_value_t = 0)]
        offset: usize,
    },

    /// 场景音乐曲目
    Scene {
        /// 场景 id（酷狗场景分类）
        scene_id: String,
        /// 模块 id；不填时自动使用场景的第一个模块
        #[arg(long)]
        module_id: Option<String>,
        /// 标签 id 或标签名；不填时自动使用第一个标签
        #[arg(long)]
        tag: Option<String>,
        #[arg(short, long, default_value_t = 20)]
        limit: usize,
    },
}

#[derive(Subcommand, Debug)]
pub(crate) enum CommentCommand {
    /// 搜索歌曲并发表评论（必须已登录）
    Post {
        /// 关键词（默认取搜索结果第一首）
        keyword: String,

        /// 评论正文（最多 300 字）
        #[arg(long)]
        content: String,

        /// 选择搜索结果中的第 N 首（从 1 开始）
        #[arg(long, default_value_t = 1)]
        pick: usize,

        /// 平台；评论写操作目前仅支持 QQ
        #[arg(short = 'p', long, default_value = "qq")]
        platform: String,
    },

    /// 删除自己的评论
    Delete {
        comment_id: String,

        /// 平台；评论写操作目前仅支持 QQ
        #[arg(short = 'p', long, default_value = "qq")]
        platform: String,
    },

    /// 点赞评论
    Like {
        comment_id: String,

        /// 取消赞
        #[arg(long)]
        undo: bool,

        /// 平台；评论写操作目前仅支持 QQ
        #[arg(short = 'p', long, default_value = "qq")]
        platform: String,
    },
}

#[derive(Subcommand, Debug)]
pub(crate) enum RadioCommand {
    /// 电台列表
    List {
        #[arg(short, long, default_value_t = 20)]
        limit: usize,
    },

    /// 某个电台的曲目
    Tracks {
        id: String,
        #[arg(short, long, default_value_t = 20)]
        limit: usize,
    },

    /// 长音频（有声书 / 播客）专辑列表
    LongAudio {
        #[arg(short, long, default_value_t = 20)]
        limit: usize,
    },

    /// 长音频 / 播客节目列表（QQ 的长音频 ID 即专辑 ID）
    LongAudioTracks {
        id: String,
        #[arg(short, long, default_value_t = 20)]
        limit: usize,
    },
}

#[derive(Subcommand, Debug)]
pub(crate) enum LocalCommand {
    /// 扫描目录并增量更新本地库索引
    Scan {
        /// 一个或多个目录 / 音频文件
        #[arg(required = true, value_name = "PATH")]
        paths: Vec<PathBuf>,
    },

    /// 列出本地曲目
    List {
        /// 可选关键词过滤
        keyword: Option<String>,
        /// 显示条数；0 表示全部
        #[arg(short, long, default_value_t = 50)]
        limit: usize,
    },

    /// 按标题 / 歌手 / 专辑 / 路径搜索本地曲目
    Search {
        keyword: String,
        /// 显示条数；0 表示全部
        #[arg(short, long, default_value_t = 20)]
        limit: usize,
    },

    /// 播放本地文件或按关键词播放本地库曲目
    Play {
        /// 本地音频路径或标题 / 歌手关键词
        target: String,
        /// 音量 0.0 ~ 1.0
        #[arg(long, default_value_t = 0.7)]
        volume: f32,
    },

    /// 导入 M3U / M3U8 / 纯文本并匹配本地库
    Import { file: PathBuf },

    /// 导出本地曲目为 M3U / M3U8 / 纯文本
    Export {
        file: PathBuf,
        /// 只导出匹配关键词的曲目；不填导出整个本地库
        #[arg(short, long)]
        query: Option<String>,
        /// 导出条数；0 表示全部
        #[arg(short, long, default_value_t = 0)]
        limit: usize,
    },

    /// 查看本地库索引路径、根目录与曲目数
    Status,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let tui = cli
        .command
        .as_ref()
        .map_or(true, |command| matches!(command, Command::Tui { .. }));
    init_tracing(cli.verbose, tui);
    let kugou_live = cli.kugou_live || env_flag("KUGOU_LIVE");

    match cli.command.unwrap_or_default() {
        Command::Sources => app::cmd_sources(kugou_live).await,
        Command::Account {
            platform,
            history,
            cloud,
            follows,
            fans,
        } => {
            app::cmd_account(
                &platform,
                app::AccountOptions {
                    history,
                    cloud,
                    follows,
                    fans,
                },
            )
            .await
        }
        Command::Categories => app::cmd_categories(kugou_live).await,
        Command::Login {
            platform,
            method,
            phone,
            country_code,
            email,
            captcha,
            password_stdin,
            reset_kugou_salt,
            input_file,
            input_stdin,
            browser,
            profile,
            clear_session,
            list_methods,
            send_code,
            refresh,
        } => {
            app::cmd_login(
                &platform,
                app::LoginOptions {
                    method,
                    phone,
                    country_code,
                    email,
                    captcha,
                    password_stdin,
                    reset_kugou_salt,
                    input_file,
                    input_stdin,
                    browser,
                    profile,
                    clear_session,
                    list_methods,
                    send_code,
                    refresh,
                },
            )
            .await
        }
        Command::Logout { platform, all } => app::cmd_logout(&platform, all).await,
        Command::Refresh { platform } => app::cmd_refresh(&platform).await,
        Command::KugouSalt { action } => app::cmd_kugou_salt(action).await,
        Command::KugouDevice { action } => app::cmd_kugou_device(action).await,
        Command::Playlist { platform, action } => app::cmd_playlist(&platform, action).await,
        Command::Migrate {
            source_platform,
            source_playlist_id,
            to,
            name,
            execute,
            private,
            search_limit,
            batch_size,
        } => {
            app::cmd_migrate(
                &source_platform,
                &source_playlist_id,
                &to,
                name.as_deref(),
                execute,
                private,
                search_limit,
                batch_size,
                kugou_live,
            )
            .await
        }
        Command::Search {
            keyword,
            category,
            only,
            limit,
        } => app::cmd_search(&keyword, only.as_deref(), &category, limit, kugou_live).await,
        Command::Album {
            keyword,
            pick,
            from,
            only,
            tracks,
        } => {
            app::cmd_album(
                &keyword,
                pick,
                from.as_deref(),
                only.as_deref(),
                tracks,
                kugou_live,
            )
            .await
        }
        Command::Artist {
            keyword,
            pick,
            from,
            only,
            songs,
            albums,
        } => {
            app::cmd_artist(
                &keyword,
                pick,
                from.as_deref(),
                only.as_deref(),
                songs,
                albums,
                kugou_live,
            )
            .await
        }
        Command::Song {
            keyword,
            pick,
            from,
            only,
            info,
            lyrics,
            comments,
            new_comments,
            similar,
        } => {
            app::cmd_song(
                &keyword,
                pick,
                from.as_deref(),
                only.as_deref(),
                info,
                lyrics,
                comments,
                new_comments,
                similar,
                kugou_live,
            )
            .await
        }
        Command::Comment { action } => app::cmd_comment(action).await,
        Command::Mv {
            keyword,
            pick,
            br,
            from,
            only,
        } => {
            app::cmd_mv(
                &keyword,
                pick,
                br,
                from.as_deref(),
                only.as_deref(),
                kugou_live,
            )
            .await
        }
        Command::Play {
            keyword,
            quality,
            from,
            only,
        } => {
            app::cmd_play(
                &keyword,
                &quality,
                only.as_deref(),
                from.as_deref(),
                kugou_live,
            )
            .await
        }
        Command::Tui {
            keyword,
            quality,
            from,
            only,
        } => {
            let only = only.as_deref().map(app::parse_platform).transpose()?;
            let from = from.as_deref().map(app::parse_platform).transpose()?;
            let options = tui::TuiOptions {
                initial_query: keyword,
                quality: app::parse_quality(&quality)?,
                order: app::platform_order(only, from)?,
                only,
                kugou_live,
            };
            tui::run(options).await
        }
        Command::Recommend { platform, action } => app::cmd_recommend(&platform, action).await,
        Command::Radio { platform, action } => app::cmd_radio(&platform, action).await,
        Command::Suggest {
            keyword,
            hot,
            default,
            limit,
            platform,
        } => app::cmd_suggest(&platform, keyword.as_deref(), hot, default, limit).await,
        Command::Local { index, action } => app::cmd_local(index, action).await,
    }
}

fn env_flag(name: &str) -> bool {
    std::env::var(name)
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes"
            )
        })
        .unwrap_or(false)
}

fn init_tracing(verbose: bool, tui: bool) {
    use tracing_subscriber::{fmt, EnvFilter};
    let filter = if verbose {
        EnvFilter::new("debug")
    } else if tui {
        EnvFilter::new("off")
    } else {
        EnvFilter::new("warn")
    };
    let _ = fmt().with_env_filter(filter).with_target(false).try_init();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(cli: Cli) -> Command {
        cli.command.expect("测试参数应包含子命令")
    }

    #[test]
    fn launches_tui_when_no_subcommand_is_given() {
        let cli = Cli::try_parse_from(["samewave"]).expect("无参数时不应报错");
        assert!(cli.command.is_none());
        assert!(matches!(
            cli.command.unwrap_or_default(),
            Command::Tui { .. }
        ));
    }

    #[test]
    fn parses_login_method_without_requiring_it() {
        let login = Cli::try_parse_from(["music", "login", "netease", "--method", "web-qr"])
            .expect("login 应接受 --method");
        match command(login) {
            Command::Login { method, .. } => {
                assert_eq!(method.as_deref(), Some("web-qr"));
            }
            _ => panic!("应解析为 login"),
        }

        let login = Cli::try_parse_from(["music", "login", "qq"]).expect("login 平台参数应兼容");
        match command(login) {
            Command::Login { method, .. } => assert_eq!(method, None),
            _ => panic!("应解析为 login"),
        }

        let login = Cli::try_parse_from([
            "music",
            "login",
            "netease",
            "--method",
            "mobile-password",
            "--phone",
            "13800000000",
            "--password-stdin",
        ])
        .expect("手机号密码参数应可解析");
        match command(login) {
            Command::Login {
                phone,
                password_stdin,
                ..
            } => {
                assert_eq!(phone.as_deref(), Some("13800000000"));
                assert!(password_stdin);
            }
            _ => panic!("应解析为手机号登录"),
        }

        let login = Cli::try_parse_from([
            "music",
            "login",
            "qq",
            "--method",
            "web-cookie",
            "--browser",
            "chrome",
            "--profile",
            "Default",
        ])
        .expect("浏览器导入参数应可解析");
        match command(login) {
            Command::Login {
                method,
                browser,
                profile,
                ..
            } => {
                assert_eq!(method.as_deref(), Some("web-cookie"));
                assert_eq!(browser.as_deref(), Some("chrome"));
                assert_eq!(profile.as_deref(), Some("Default"));
            }
            _ => panic!("应解析为浏览器 Cookie 导入"),
        }
    }

    #[test]
    fn parses_logout_and_refresh_commands() {
        let logout =
            Cli::try_parse_from(["music", "logout", "kugou"]).expect("logout 应接受平台参数");
        match command(logout) {
            Command::Logout { platform, all } => {
                assert_eq!(platform, "kugou");
                assert!(!all);
            }
            _ => panic!("应解析为 logout"),
        }

        let logout_all =
            Cli::try_parse_from(["music", "logout", "--all"]).expect("logout 应接受 --all");
        match command(logout_all) {
            Command::Logout { all, .. } => assert!(all),
            _ => panic!("应解析为 logout --all"),
        }

        let refresh =
            Cli::try_parse_from(["music", "refresh", "qq"]).expect("refresh 应接受平台参数");
        match command(refresh) {
            Command::Refresh { platform } => assert_eq!(platform, "qq"),
            _ => panic!("应解析为 refresh"),
        }
    }

    #[test]
    fn parses_only_for_search_play_and_tui() {
        let search = Cli::try_parse_from(["music", "search", "晴天", "--only", "netease"])
            .expect("search 应接受 --only");
        match command(search) {
            Command::Search { only, .. } => assert_eq!(only.as_deref(), Some("netease")),
            _ => panic!("应解析为 search"),
        }

        let play = Cli::try_parse_from(["music", "play", "晴天", "--only", "qq"])
            .expect("play 应接受 --only");
        match command(play) {
            Command::Play { only, .. } => assert_eq!(only.as_deref(), Some("qq")),
            _ => panic!("应解析为 play"),
        }

        let tui = Cli::try_parse_from(["music", "tui", "晴天", "--only", "kugou"])
            .expect("tui 应接受 --only");
        match command(tui) {
            Command::Tui { only, .. } => assert_eq!(only.as_deref(), Some("kugou")),
            _ => panic!("应解析为 tui"),
        }
    }

    #[test]
    fn keeps_platform_alias_and_short_option() {
        for args in [
            vec!["music", "search", "晴天", "--platform", "netease"],
            vec!["music", "search", "晴天", "-p", "netease"],
            vec!["music", "play", "晴天", "--platform", "qq"],
            vec!["music", "tui", "晴天", "-p", "kugou"],
        ] {
            assert!(Cli::try_parse_from(args).is_ok(), "参数应兼容旧写法");
        }
    }

    #[test]
    fn parses_recommend_radio_and_suggest() {
        let daily = Cli::try_parse_from(["music", "recommend", "daily", "-p", "qq", "-l", "9"])
            .expect("recommend daily 应可解析");
        match command(daily) {
            Command::Recommend {
                platform,
                action: RecommendCommand::Daily { limit },
            } => {
                assert_eq!(platform, "qq");
                assert_eq!(limit, 9);
            }
            _ => panic!("应解析为 recommend daily"),
        }

        let radio = Cli::try_parse_from(["music", "radio", "tracks", "199", "-p", "qq"])
            .expect("radio tracks 应可解析");
        match command(radio) {
            Command::Radio {
                platform,
                action: RadioCommand::Tracks { id, limit },
            } => {
                assert_eq!(platform, "qq");
                assert_eq!(id, "199");
                assert_eq!(limit, 20);
            }
            _ => panic!("应解析为 radio tracks"),
        }

        let hot = Cli::try_parse_from(["music", "suggest", "--hot", "-p", "qq"])
            .expect("suggest --hot 应可解析");
        match command(hot) {
            Command::Suggest {
                keyword,
                hot,
                limit,
                platform,
                ..
            } => {
                assert!(keyword.is_none());
                assert!(hot);
                assert_eq!(limit, 10);
                assert_eq!(platform, "qq");
            }
            _ => panic!("应解析为 suggest --hot"),
        }
    }

    #[test]
    fn parses_comment_long_audio_tracks_and_migrate() {
        let comment = Cli::try_parse_from([
            "music",
            "comment",
            "post",
            "晴天",
            "--content",
            "好听",
            "--pick",
            "2",
        ])
        .expect("comment post 应可解析");
        match command(comment) {
            Command::Comment {
                action:
                    CommentCommand::Post {
                        keyword,
                        content,
                        pick,
                        platform,
                    },
            } => {
                assert_eq!(keyword, "晴天");
                assert_eq!(content, "好听");
                assert_eq!(pick, 2);
                assert_eq!(platform, "qq");
            }
            _ => panic!("应解析为 comment post"),
        }

        let tracks = Cli::try_parse_from([
            "music",
            "radio",
            "long-audio-tracks",
            "17314215",
            "-p",
            "qq",
            "-l",
            "3",
        ])
        .expect("long-audio-tracks 应可解析");
        match command(tracks) {
            Command::Radio {
                platform,
                action: RadioCommand::LongAudioTracks { id, limit },
            } => {
                assert_eq!(platform, "qq");
                assert_eq!(id, "17314215");
                assert_eq!(limit, 3);
            }
            _ => panic!("应解析为 long-audio-tracks"),
        }

        let migrate = Cli::try_parse_from([
            "music",
            "migrate",
            "netease",
            "3778678",
            "--to",
            "qq",
            "--name",
            "迁移测试",
            "--execute",
        ])
        .expect("migrate 应可解析");
        match command(migrate) {
            Command::Migrate {
                source_platform,
                source_playlist_id,
                to,
                name,
                execute,
                ..
            } => {
                assert_eq!(source_platform, "netease");
                assert_eq!(source_playlist_id, "3778678");
                assert_eq!(to, "qq");
                assert_eq!(name.as_deref(), Some("迁移测试"));
                assert!(execute);
            }
            _ => panic!("应解析为 migrate"),
        }
    }

    #[test]
    fn parses_playlist_commands_and_delete_confirmation() {
        let search = Cli::try_parse_from([
            "music",
            "playlist",
            "search",
            "五月天",
            "--limit",
            "5",
            "--offset",
            "10",
        ])
        .expect("playlist search 应可解析");
        match command(search) {
            Command::Playlist {
                platform,
                action:
                    PlaylistCommand::Search {
                        keyword,
                        limit,
                        offset,
                    },
            } => {
                assert_eq!(platform, "netease");
                assert_eq!(keyword, "五月天");
                assert_eq!(limit, 5);
                assert_eq!(offset, 10);
            }
            _ => panic!("应解析为 playlist search"),
        }

        let tracks = Cli::try_parse_from([
            "music", "playlist", "tracks", "3778678", "--limit", "5", "--offset", "2",
        ])
        .expect("playlist tracks 应可解析");
        match command(tracks) {
            Command::Playlist {
                platform,
                action: PlaylistCommand::Tracks { id, limit, offset },
            } => {
                assert_eq!(platform, "netease");
                assert_eq!(id, "3778678");
                assert_eq!(limit, Some(5));
                assert_eq!(offset, 2);
            }
            _ => panic!("应解析为 playlist tracks"),
        }

        let delete = Cli::try_parse_from(["music", "playlist", "delete", "3778678", "--yes"])
            .expect("playlist delete 应可解析");
        match command(delete) {
            Command::Playlist {
                platform,
                action: PlaylistCommand::Delete { id, yes },
            } => {
                assert_eq!(platform, "netease");
                assert_eq!(id, "3778678");
                assert!(yes);
            }
            _ => panic!("应解析为 playlist delete"),
        }

        let liked = Cli::try_parse_from([
            "music", "playlist", "liked", "-p", "netease", "--limit", "20", "--offset", "5",
        ])
        .expect("playlist liked 应可解析");
        match command(liked) {
            Command::Playlist {
                platform,
                action: PlaylistCommand::Liked { limit, offset },
            } => {
                assert_eq!(platform, "netease");
                assert_eq!(limit, 20);
                assert_eq!(offset, 5);
            }
            _ => panic!("应解析为 playlist liked"),
        }

        let like = Cli::try_parse_from(["music", "playlist", "like", "186016"])
            .expect("playlist like 应可解析");
        match command(like) {
            Command::Playlist {
                action: PlaylistCommand::Like { song_id },
                ..
            } => assert_eq!(song_id, "186016"),
            _ => panic!("应解析为 playlist like"),
        }

        let qq = Cli::try_parse_from(["music", "playlist", "--platform", "qq", "mine"])
            .expect("playlist --platform qq 应可解析");
        match command(qq) {
            Command::Playlist {
                platform,
                action: PlaylistCommand::Mine { .. },
            } => assert_eq!(platform, "qq"),
            _ => panic!("应解析为 QQ playlist mine"),
        }

        let account = Cli::try_parse_from(["music", "account", "qq"]).expect("account qq 应可解析");
        assert!(matches!(
            command(account),
            Command::Account { platform, .. } if platform == "qq"
        ));

        let netease_account =
            Cli::try_parse_from(["music", "account", "netease"]).expect("account netease 应可解析");
        assert!(matches!(
            command(netease_account),
            Command::Account { platform, .. } if platform == "netease"
        ));
    }

    #[test]
    fn parses_song_options() {
        let song = Cli::try_parse_from([
            "music",
            "song",
            "晴天",
            "--pick",
            "2",
            "--lyrics",
            "--comments",
            "8",
            "--new",
            "--similar",
            "5",
        ])
        .expect("song 参数应可解析");
        match command(song) {
            Command::Song {
                keyword,
                pick,
                lyrics,
                comments,
                new_comments,
                similar,
                from,
                only,
                ..
            } => {
                assert_eq!(keyword, "晴天");
                assert_eq!(pick, 2);
                assert_eq!(from, None);
                assert_eq!(only, None);
                assert!(lyrics);
                assert_eq!(comments, Some(8));
                assert!(new_comments);
                assert_eq!(similar, Some(5));
            }
            _ => panic!("应解析为 song"),
        }

        let netease = Cli::try_parse_from([
            "music",
            "song",
            "温柔",
            "--from",
            "netease",
            "--comments",
            "3",
        ])
        .expect("song --from 应可解析");
        match command(netease) {
            Command::Song { from, .. } => assert_eq!(from.as_deref(), Some("netease")),
            _ => panic!("应解析为 song"),
        }

        let only = Cli::try_parse_from([
            "music",
            "song",
            "温柔",
            "--only",
            "netease",
            "--similar",
            "3",
        ])
        .expect("song --only 应可解析");
        match command(only) {
            Command::Song { only, .. } => assert_eq!(only.as_deref(), Some("netease")),
            _ => panic!("应解析为 song"),
        }
    }

    #[test]
    fn parses_album_and_artist_options() {
        let album = Cli::try_parse_from([
            "music",
            "album",
            "床边故事",
            "--pick",
            "2",
            "--from",
            "netease",
            "--tracks",
            "5",
        ])
        .expect("album 参数应可解析");
        match command(album) {
            Command::Album {
                keyword,
                pick,
                from,
                tracks,
                ..
            } => {
                assert_eq!(keyword, "床边故事");
                assert_eq!(pick, 2);
                assert_eq!(from.as_deref(), Some("netease"));
                assert_eq!(tracks, 5);
            }
            _ => panic!("应解析为 album"),
        }

        let artist = Cli::try_parse_from([
            "music",
            "artist",
            "周杰伦",
            "--only",
            "netease",
            "--songs",
            "8",
            "--albums",
            "3",
        ])
        .expect("artist 参数应可解析");
        match command(artist) {
            Command::Artist {
                keyword,
                only,
                songs,
                albums,
                ..
            } => {
                assert_eq!(keyword, "周杰伦");
                assert_eq!(only.as_deref(), Some("netease"));
                assert_eq!(songs, 8);
                assert_eq!(albums, 3);
            }
            _ => panic!("应解析为 artist"),
        }
    }
}
