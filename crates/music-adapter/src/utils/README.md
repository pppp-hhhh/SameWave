# music-adapter::utils

与具体平台无关的公共工具。三个平台目录共用这里的实现，避免三份重复代码。

## 文件划分

| 文件 | 职责 | 状态 |
|---|---|---|
| `text.rs` | 关键词宽松匹配：`loose_contains` / `any_matches` | ✅ |
| `cache.rs` | 播放直链 TTL 缓存：`UrlCache` | ✅ |
| `lyric_fmt.rs` | 歌词文本解析：`parse_lrc` / `parse_yric` | ✅ |
| `http.rs` | HTTP 请求封装：超时、GET+query、JSON 解析、错误归一 | ✅ |
| `cookie.rs` | Cookie 导出解析：Cookie 头 / cookies.txt / JSON | ✅ |
| `sign.rs` | 跨平台签名的位置约定 | 📝 说明文件 |

平台专属的搜索、详情、探测与取流逻辑都在各平台的 `web/` 或 `live/` 目录，
`utils/` 不持有任何平台数据，也不提供可执行的假数据源。

## 文本匹配（text.rs）

```rust
pub fn loose_contains(haystack: &str, needle: &str) -> bool   // 双向包含，忽略大小写
pub fn any_matches<I, S>(haystack: I, needle: &str) -> bool    // 多候选中任一命中
```

双向判断的原因：让「周杰伦」搜到「周杰伦」，也让「周杰伦 晴天」命中标题「晴天」。
空 needle 显式返回 `false`（否则 `q.contains(&h)` 会误命中）。

## 直链缓存（cache.rs）

```rust
pub const DEFAULT_TTL: Duration = Duration::from_secs(600);

pub struct UrlCache { ... }
impl UrlCache {
    pub fn new(ttl: Duration) -> Self;
    pub fn with_default_ttl() -> Self;
    pub fn get(&mut self, key: &str) -> Option<&PlayUrl>;
    pub fn put(&mut self, key: impl Into<String>, url: PlayUrl);
    pub fn invalidate(&mut self, key: &str);
}
```

TTL 取「默认值」与「`PlayUrl.expires_in`」中较小者。过期条目在 `get` 时顺手删除。

**为什么必须带 TTL**：三家的直链都是短时效签名，过期后使用会拿到 403。

## Cookie 导出解析（cookie.rs）

```rust
pub fn parse_cookie_export(input: &str) -> Vec<(String, String)>
pub fn cookie_header(input: &str) -> Option<String>
```

统一解析 `Cookie: a=1; b=2`、裸 `a=1; b=2`、Netscape `cookies.txt`
（含 `#HttpOnly_` 前缀）和常见 JSON 导出（`cookies` 对象或 Cookie 数组）。
只做格式归一与同名覆盖，不判断平台字段；空输入返回空/`None`。

## 歌词解析（lyric_fmt.rs）

```rust
pub fn parse_lrc(input: &str) -> Vec<LyricLine>
pub fn parse_yric(input: &str) -> Vec<LyricLine>
pub fn build_syllables(pieces: &[(u64, u32, &str)]) -> Vec<Syllable>
```

`parse_yric` 会跳过 `{` 开头的 JSON 元数据行，按
`[行起始,行时长](字起始,字时长,标志位)文字` 解析逐字片段，
并把逐字时间换算成相对行起始的偏移。

只处理**已解密**的文本。KRC（酷狗二进制）与 QRC（QQ 加密 JSON）的解密在各自平台的 `lyric.rs`。
解析结果统一为 `music_core::LyricLine`，上层不再关心格式来源。

## HTTP 封装（http.rs）

```rust
pub struct HttpClient { .. }
impl HttpClient {
    pub fn new() -> Result<Self, HttpError>;
    pub async fn get_json<T: DeserializeOwned>(
        &self,
        url: &str,
        params: &[(String, String)],
    ) -> Result<T, HttpError>;
}
```

只做与平台无关的事情：超时、连接复用、`GET + query`、JSON 反序列化。
平台签名、业务参数和业务错误码由各平台目录处理。

安全约定：错误信息不包含完整 URL/query（可能带 `sign`/`accessToken`），
非 2xx 只保留状态码，不把响应体回传到日志。

## 签名位置（sign.rs）

`sign.rs` 只保留“跨平台签名放哪里”的约定，不实现任何签名算法。
酷狗的设备签名在 `kugou/live/sign.rs`；网易云网页版与 QQ 社区 Web 不使用
这一位置的签名工具。
