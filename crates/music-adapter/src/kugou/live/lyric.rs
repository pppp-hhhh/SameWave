//! 酷狗公开歌词接口。
//!
//! 流程：`lyrics.kugou.com/search` 按歌名/歌手找候选，再调用
//! `/download` 获取 base64 歌词。优先请求 KRC 逐字歌词；KRC 解压或解析
//! 失败时回退到 LRC 行级歌词。歌词正文不经过账号 Cookie，也不缓存。

use super::public::PublicClient;
use super::ID;
use crate::utils::lyric_fmt::parse_lrc;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use flate2::read::ZlibDecoder;
use music_core::{
    Artist, Lyric, LyricHit, LyricKind, LyricLine, PlatformError, SearchCategory, SearchHit,
    SearchQuery, Syllable, Track,
};
use serde::Deserialize;
use std::io::Read;

const SEARCH_PATH: &str = "/search";
const DOWNLOAD_PATH: &str = "/download";

#[derive(Debug, Deserialize, Default)]
struct SearchResponse {
    #[serde(default)]
    status: Option<i64>,
    #[serde(default)]
    errcode: Option<i64>,
    #[serde(default)]
    errmsg: Option<String>,
    #[serde(default)]
    candidates: Vec<Candidate>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct Candidate {
    #[serde(default)]
    id: String,
    #[serde(default)]
    accesskey: String,
    #[serde(default)]
    singer: String,
    #[serde(default)]
    song: String,
    #[serde(default)]
    duration: i64,
}

#[derive(Debug, Deserialize, Default)]
struct DownloadResponse {
    #[serde(default)]
    status: Option<i64>,
    #[serde(default)]
    error_code: Option<i64>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    errmsg: Option<String>,
    #[serde(default)]
    content: Option<String>,
}

pub async fn search(
    client: &PublicClient,
    query: &SearchQuery,
) -> Result<Vec<SearchHit>, PlatformError> {
    if query.category != SearchCategory::Lyric {
        return Err(PlatformError::UnsupportedCategory {
            platform: ID,
            category: query.category,
        });
    }

    let response = search_candidates(client, &query.keyword, None).await?;
    if query.limit == 0 {
        return Ok(Vec::new());
    }
    Ok(response
        .candidates
        .into_iter()
        .take(query.limit)
        .filter(|candidate| !candidate.id.trim().is_empty())
        .map(|candidate| LyricHit {
            source: ID,
            song_id: candidate.id,
            title: clean(candidate.song).unwrap_or_else(|| query.keyword.clone()),
            artists: clean(candidate.singer)
                .map(Artist::new)
                .into_iter()
                .collect(),
            snippet: None,
        })
        .map(SearchHit::Lyric)
        .collect())
}

pub async fn fetch(client: &PublicClient, track: &Track) -> Result<Lyric, PlatformError> {
    if track.source != ID {
        return Err(PlatformError::bad_response(ID, "传入曲目不属于酷狗"));
    }
    if track.source_id.trim().is_empty() {
        return Err(PlatformError::bad_response(ID, "酷狗曲目缺少 hash"));
    }

    let keyword = lyric_keyword(track);
    let response = search_candidates(client, &keyword, Some(track.duration_secs)).await?;
    let Some(candidate) = pick_candidate(response.candidates, track.duration_secs) else {
        return Ok(Lyric::empty());
    };

    let krc = download(client, &candidate, "krc").await?;
    if !krc.lines.is_empty() {
        return Ok(krc);
    }
    download(client, &candidate, "lrc").await
}

async fn download(
    client: &PublicClient,
    candidate: &Candidate,
    fmt: &str,
) -> Result<Lyric, PlatformError> {
    let params = vec![
        ("ver".to_string(), "1".to_string()),
        ("client".to_string(), "pc".to_string()),
        ("id".to_string(), candidate.id.clone()),
        ("accesskey".to_string(), candidate.accesskey.clone()),
        ("fmt".to_string(), fmt.to_string()),
        ("charset".to_string(), "utf8".to_string()),
    ];
    let value = client
        .get_json(&client.config().lyric_base_url, DOWNLOAD_PATH, &params)
        .await?;
    let response: DownloadResponse = serde_json::from_value(value).map_err(|error| {
        PlatformError::bad_response(ID, format!("歌词下载响应结构异常: {error}"))
    })?;

    let status = response.status.unwrap_or(0);
    let error_code = response.error_code.unwrap_or(0);
    if status != 200 || error_code != 0 {
        let message = response
            .error
            .as_deref()
            .or(response.errmsg.as_deref())
            .unwrap_or("酷狗歌词下载失败");
        return Err(PlatformError::unavailable(ID, message));
    }

    let content = response
        .content
        .as_deref()
        .map(str::trim)
        .filter(|content| !content.is_empty())
        .ok_or_else(|| PlatformError::unavailable(ID, "酷狗歌词下载没有正文"))?;
    let bytes = STANDARD
        .decode(content)
        .map_err(|_| PlatformError::bad_response(ID, "酷狗歌词正文不是合法 base64"))?;

    if fmt.eq_ignore_ascii_case("krc") {
        if let Some(text) = decode_krc(&bytes) {
            let lines = parse_krc(&text);
            if !lines.is_empty() {
                let kind = if lines.iter().any(|line| !line.syllables.is_empty()) {
                    LyricKind::Syllable
                } else {
                    LyricKind::Line
                };
                return Ok(Lyric {
                    kind,
                    lines,
                    translated: Vec::new(),
                    romanized: Vec::new(),
                });
            }
            let lines = parse_lrc(&text);
            if !lines.is_empty() {
                return Ok(Lyric {
                    kind: LyricKind::Line,
                    lines,
                    translated: Vec::new(),
                    romanized: Vec::new(),
                });
            }
        }
    }

    let text = String::from_utf8_lossy(&bytes);
    let lines = parse_lrc(&text);
    if lines.is_empty() {
        return Ok(Lyric::empty());
    }
    Ok(Lyric {
        kind: LyricKind::Line,
        lines,
        translated: Vec::new(),
        romanized: Vec::new(),
    })
}

/// KRC 是「4 字节头 + XOR + zlib」。密钥是歌词格式的固定协议常量，
/// 只用于本地解码，不属于账号凭据或网关签名材料。
const KRC_XOR_KEY: [u8; 16] = [
    0x40, 0x47, 0x61, 0x77, 0x5e, 0x32, 0x74, 0x47, 0x51, 0x36, 0x31, 0x2d, 0xce, 0xd2, 0x6e, 0x69,
];

fn decode_krc(bytes: &[u8]) -> Option<String> {
    if bytes.len() <= 4 {
        return None;
    }
    let mut data = bytes[4..].to_vec();
    for (index, byte) in data.iter_mut().enumerate() {
        *byte ^= KRC_XOR_KEY[index % KRC_XOR_KEY.len()];
    }
    let mut decoder = ZlibDecoder::new(&data[..]);
    let mut text = String::new();
    decoder.read_to_string(&mut text).ok()?;
    (!text.trim().is_empty()).then_some(text)
}

fn parse_krc(text: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for raw in text.lines() {
        let raw = raw.trim();
        let Some(header_end) = raw.find(']') else {
            continue;
        };
        if !raw.starts_with('[') {
            continue;
        }
        let header = &raw[1..header_end];
        let Some((start, duration)) = parse_krc_header(header) else {
            continue;
        };
        let body = &raw[header_end + 1..];
        let (line_text, syllables) = parse_krc_body(body);
        let line_text = line_text.trim().to_string();
        if line_text.is_empty() && syllables.is_empty() {
            continue;
        }
        lines.push(LyricLine {
            time_ms: start,
            duration_ms: (duration > 0).then_some(duration),
            text: line_text,
            syllables,
        });
    }
    lines
}

fn parse_krc_header(header: &str) -> Option<(u64, u32)> {
    let mut parts = header.split(',');
    let start = parts.next()?.trim().parse::<u64>().ok()?;
    let duration = parts
        .next()
        .and_then(|value| value.trim().parse::<u32>().ok())
        .unwrap_or(0);
    Some((start, duration))
}

fn parse_krc_body(body: &str) -> (String, Vec<Syllable>) {
    let mut text = String::new();
    let mut syllables = Vec::new();
    let mut rest = body;
    while let Some(open) = rest.find('<') {
        text.push_str(&rest[..open]);
        let Some(close) = rest[open + 1..].find('>') else {
            text.push_str(&rest[open..]);
            rest = "";
            break;
        };
        let tag = &rest[open + 1..open + 1 + close];
        let after = &rest[open + close + 2..];
        let next = after.find('<').unwrap_or(after.len());
        let fragment = &after[..next];

        let mut fields = tag.split(',');
        if let (Some(offset), Some(duration)) = (
            fields
                .next()
                .and_then(|value| value.trim().parse::<u64>().ok()),
            fields
                .next()
                .and_then(|value| value.trim().parse::<u32>().ok()),
        ) {
            syllables.push(Syllable {
                offset_ms: offset,
                duration_ms: duration,
                text: fragment.to_string(),
            });
        }
        text.push_str(fragment);
        rest = &after[next..];
    }
    if !rest.starts_with('<') {
        text.push_str(rest);
    }
    (text, syllables)
}

async fn search_candidates(
    client: &PublicClient,
    keyword: &str,
    duration_secs: Option<u32>,
) -> Result<SearchResponse, PlatformError> {
    let mut params = vec![
        ("ver".to_string(), "1".to_string()),
        ("man".to_string(), "yes".to_string()),
        ("client".to_string(), "pc".to_string()),
        ("keyword".to_string(), keyword.to_string()),
    ];
    if let Some(seconds) = duration_secs.filter(|seconds| *seconds > 0) {
        params.push(("duration".to_string(), (seconds as u64 * 1000).to_string()));
    }

    let value = client
        .get_json(&client.config().lyric_base_url, SEARCH_PATH, &params)
        .await?;
    let response: SearchResponse = serde_json::from_value(value).map_err(|error| {
        PlatformError::bad_response(ID, format!("歌词搜索响应结构异常: {error}"))
    })?;

    let status = response.status.unwrap_or(0);
    let errcode = response.errcode.unwrap_or(0);
    if status != 200 && errcode != 200 && response.candidates.is_empty() {
        let message = response.errmsg.as_deref().unwrap_or("酷狗歌词搜索失败");
        return Err(PlatformError::unavailable(ID, message));
    }
    Ok(response)
}

fn pick_candidate(candidates: Vec<Candidate>, duration_secs: u32) -> Option<Candidate> {
    let target = duration_secs as i64 * 1000;
    candidates
        .into_iter()
        .filter(|candidate| {
            !candidate.id.trim().is_empty() && !candidate.accesskey.trim().is_empty()
        })
        .min_by_key(|candidate| {
            if target > 0 && candidate.duration > 0 {
                (candidate.duration - target).abs()
            } else {
                0
            }
        })
}

fn lyric_keyword(track: &Track) -> String {
    let artist = track
        .artists
        .first()
        .map(|artist| artist.name.trim())
        .filter(|name| !name.is_empty());
    match artist {
        Some(artist) => format!("{artist} - {}", track.title),
        None => track.title.clone(),
    }
}

fn clean(value: String) -> Option<String> {
    let value = value.trim().to_string();
    (!value.is_empty()).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::Write;

    #[test]
    fn parses_krc_line_and_syllables() {
        let text = "[ti:晴天]\n[0,1000]<0,300,0>晴<300,700,0>天\n[1000,500]<0,500,0>故事的小黄花\n";
        let lines = parse_krc(text);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time_ms, 0);
        assert_eq!(lines[0].duration_ms, Some(1000));
        assert_eq!(lines[0].text, "晴天");
        assert_eq!(lines[0].syllables.len(), 2);
        assert_eq!(lines[0].syllables[1].offset_ms, 300);
        assert_eq!(lines[0].syllables[1].text, "天");
    }

    #[test]
    fn decodes_xor_and_zlib_krc_payload() {
        let plain = "[0,1000]<0,500,0>你好";
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(plain.as_bytes()).unwrap();
        let compressed = encoder.finish().unwrap();
        let mut bytes = vec![0_u8; 4];
        for (index, byte) in compressed.iter().enumerate() {
            bytes.push(*byte ^ KRC_XOR_KEY[index % KRC_XOR_KEY.len()]);
        }
        let decoded = decode_krc(&bytes).expect("应能解出 KRC");
        assert_eq!(decoded, plain);
    }
}
