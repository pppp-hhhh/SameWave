# music-adapter

> 覆盖：平台注册表，以及与平台无关的 `utils/`（文本匹配、直链缓存、歌词格式化、HTTP 封装、Cookie 导出解析）。
> 代码：`crates/music-adapter/src/lib.rs`、`crates/music-adapter/src/utils/`
> 平台专属 API 见 [netease](netease.md)、[kugou](kugou.md)、[qq](qq.md)。
>
> [← API 索引](../API.md) · 相关：[music-core](core.md) · [music-cli](cli.md)

---

## 注册表

```rust
pub type PlatformMap = HashMap<PlatformId, Box<dyn Platform>>;

pub fn build_platforms() -> Result<PlatformMap, PlatformError>;
pub fn build_platforms_with_overrides(
    netease_override: Option<Box<dyn Platform>>,
    qq_override: Option<Box<dyn Platform>>,
    kugou_override: Option<Box<dyn Platform>>,
) -> PlatformMap;
pub fn category_matrix_of(
    platforms: &PlatformMap,
) -> Vec<(PlatformId, Vec<PlatformCategorySupport>)>;
```

`build_platforms()` 默认构造网易云网页版、酷狗公开接口与 QQ 社区 Web，返回
真实注册表。酷狗通过 `kugou::live::KugouLivePlatform` 提供统一实现：默认走
公开移动端接口，签名材料齐全时优先使用社区网关；网关搜索、探测或取流失败
（包括 SSA 风控）时自动回退公开接口。

`build_platforms_with_overrides(..)` 只注册传入的 `Some` 平台，`None` 表示
该平台不注册，不会补任何模拟数据。`category_matrix_of` 按固定平台顺序返回
已注册平台的分类能力，未注册平台不会出现在结果中。

## 登录方式声明

三个平台目录都提供同构的 `auth::LOGIN_METHODS` / `auth::login_methods()`，
分别由各自的 `Platform::login_methods()` 转发：

```rust
music_adapter::netease::auth::login_methods();
music_adapter::kugou::auth::login_methods();
music_adapter::qq::auth::login_methods();
```

每条记录只包含 `id`、交互类型、展示名、状态和说明，不含任何凭据。`Available`
表示已有真实执行器；`Planned` 表示接口已预留但尚未接入；`Unavailable` 表示
平台或当前环境不支持。CLI 与 TUI 共用这份声明，避免界面与执行器各维护一套
登录入口清单。

## `music_adapter::utils`

```rust
// text.rs
pub fn loose_contains(haystack: &str, needle: &str) -> bool;
pub fn any_matches<I, S>(haystack: I, needle: &str) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>;

// cache.rs
pub const DEFAULT_TTL: Duration;
pub struct UrlCache { .. }
impl UrlCache {
    pub fn new(ttl: Duration) -> Self;
    pub fn with_default_ttl() -> Self;
    pub fn get(&mut self, key: &str) -> Option<&PlayUrl>;
    pub fn put(&mut self, key: impl Into<String>, url: PlayUrl);
    pub fn invalidate(&mut self, key: &str);
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
}

// lyric_fmt.rs
pub fn parse_lrc(input: &str) -> Vec<LyricLine>;
pub fn parse_yric(input: &str) -> Vec<LyricLine>;
pub fn build_syllables(pieces: &[(u64, u32, &str)]) -> Vec<Syllable>;

// cookie.rs
pub fn parse_cookie_export(input: &str) -> Vec<(String, String)>;
pub fn cookie_header(input: &str) -> Option<String>;

// http.rs
pub enum HttpError { Init, Request(String), Status(u16), Decode(String) }
pub struct HttpClient { .. }
impl HttpClient {
    pub fn new() -> Result<Self, HttpError>;
    pub async fn get_json<T: DeserializeOwned>(
        &self,
        url: &str,
        params: &[(String, String)],
    ) -> Result<T, HttpError>;
    pub async fn get_text(&self, url: &str) -> Result<String, HttpError>;
    pub async fn get_json_with_headers<T: DeserializeOwned>(
        &self,
        url: &str,
        params: &[(String, String)],
        headers: &[(String, String)],
    ) -> Result<T, HttpError>;
    pub async fn get_text_with_headers(
        &self,
        url: &str,
        params: &[(String, String)],
        headers: &[(String, String)],
    ) -> Result<String, HttpError>;
    pub async fn post_json_with_headers<T: DeserializeOwned>(
        &self,
        url: &str,
        headers: &[(String, String)],
        body: &Value,
    ) -> Result<T, HttpError>;
    pub async fn range_status(
        &self,
        url: &str,
        headers: &[(String, String)],
        range: &str,
    ) -> Result<u16, HttpError>;
}
```

直链缓存默认 TTL 为 600 秒。三家平台的播放地址都是短时效签名，过期后必须
重新探测/取流，不能持久化。
`get_text_with_headers` 供旧版 XML 文本接口使用（QQ 歌手简介）；
`range_status` 只返回状态码，不读取响应体，用于探测媒体直链是否可读。
错误信息不会带回完整 URL/query，避免把签名或票据写进日志。

`cookie` 解析器只做格式归一：支持 `Cookie:` 头、裸 `name=value; ...`、
Netscape `cookies.txt`（含 `#HttpOnly_`）以及常见 JSON 导出。它不判断平台
登录字段，也不打印凭据；平台登录态仍由各自的 `status()` 校验。
