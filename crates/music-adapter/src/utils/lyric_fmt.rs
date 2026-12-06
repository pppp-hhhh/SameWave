//! 歌词文本解析（跨平台通用）。
//!
//! 只处理「已解密」的文本：
//! - LRC：三家通用基线，本文件完整实现
//! - YRC：网易云逐字（明文），本文件完整实现
//!
//! KRC（酷狗二进制）与 QRC（QQ 加密 JSON）的解密在各自平台的 lyric.rs，
//! 本文件只接收解密后的文本。
//!
//! 输出统一为 music_core::LyricLine，上层不再关心来源。

use music_core::{LyricLine, Syllable};

/// 解析 LRC。
///
/// 支持一行多个时间标签（如 [00:12.00][01:20.00]歌词），
/// 也支持 [mm:ss] 与 [mm:ss.xx]/[mm:ss.xxx] 两种精度。
/// 无时间标签的行会被丢弃（如 [ti:] 这类元信息）。
pub fn parse_lrc(input: &str) -> Vec<LyricLine> {
    let mut out = Vec::new();

    for raw in input.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }

        let mut times: Vec<u64> = Vec::new();
        let mut rest = line;

        while let Some(stripped) = rest.strip_prefix('[') {
            let Some(end) = stripped.find(']') else { break };
            let tag = &stripped[..end];
            match parse_timestamp(tag) {
                Some(ms) => {
                    times.push(ms);
                    rest = &stripped[end + 1..];
                }
                None => break,
            }
        }

        if times.is_empty() {
            continue;
        }

        let text = rest.trim().to_string();
        if text.is_empty() {
            continue;
        }

        for t in times {
            out.push(LyricLine {
                time_ms: t,
                duration_ms: None,
                text: text.clone(),
                syllables: Vec::new(),
            });
        }
    }

    out.sort_by_key(|l| l.time_ms);
    out
}

/// 解析 YRC（网易云逐字歌词）。
///
/// 行格式：`[行起始ms,行时长ms](绝对起始ms,时长ms,标志位)字...`
/// 例如：`[28720,3600](28720,600,0)故(29320,600,0)事...`
///
/// `Syllable.offset_ms` 是相对本行起始的偏移，因此会把绝对时间减去行起始时间。
/// 元信息行（`[ti:...]` 等）会被跳过；没有逐字片段的普通文本行按行级歌词返回。
pub fn parse_yric(input: &str) -> Vec<LyricLine> {
    let mut out = Vec::new();

    for raw in input.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }

        let Some(rest) = line.strip_prefix('[') else {
            continue;
        };
        let Some(header_end) = rest.find(']') else {
            continue;
        };

        let mut header = rest[..header_end].split(',');
        let (Some(start_part), Some(duration_part)) = (header.next(), header.next()) else {
            continue;
        };
        if header.next().is_some() {
            continue;
        }

        let (Ok(line_start), Ok(line_duration)) = (
            start_part.trim().parse::<u64>(),
            duration_part.trim().parse::<u32>(),
        ) else {
            continue;
        };

        let (text, syllables) = parse_yric_body(&rest[header_end + 1..], line_start);
        if text.is_empty() && syllables.is_empty() {
            continue;
        }

        out.push(LyricLine {
            time_ms: line_start,
            duration_ms: Some(line_duration),
            text,
            syllables,
        });
    }

    out.sort_by_key(|line| line.time_ms);
    out
}

/// 解析一行 YRC 正文，返回整行文本与逐字片段。
fn parse_yric_body(body: &str, line_start: u64) -> (String, Vec<Syllable>) {
    let mut text = String::new();
    let mut syllables = Vec::new();
    let mut cursor = body;

    while let Some(open) = cursor.find('(') {
        let prefix = &cursor[..open];
        if !prefix.trim().is_empty() {
            text.push_str(prefix);
        }

        let Some(close_rel) = cursor[open..].find(')') else {
            break;
        };
        let close = open + close_rel;
        let group = &cursor[open + 1..close];
        let values: Vec<&str> = group.split(',').map(str::trim).collect();

        let parsed = match values.as_slice() {
            [start, duration, ..] => start.parse::<u64>().ok().zip(duration.parse::<u32>().ok()),
            _ => None,
        };

        let after = &cursor[close + 1..];
        let next_open = after.find('(').unwrap_or(after.len());
        let piece = &after[..next_open];

        if let Some((abs_start, duration)) = parsed {
            if !piece.trim().is_empty() {
                let offset = abs_start.saturating_sub(line_start);
                text.push_str(piece);
                syllables.push(Syllable {
                    offset_ms: offset,
                    duration_ms: duration,
                    text: piece.to_string(),
                });
            }
        }

        cursor = &after[next_open..];
    }

    if !cursor.trim().is_empty() {
        text.push_str(cursor);
    }

    (text, syllables)
}

/// 由逐字片段合成 Syllable 列表（供各平台解密后复用）。
pub fn build_syllables(pieces: &[(u64, u32, &str)]) -> Vec<Syllable> {
    pieces
        .iter()
        .map(|(offset, dur, text)| Syllable {
            offset_ms: *offset,
            duration_ms: *dur,
            text: (*text).to_string(),
        })
        .collect()
}

/// 解析 mm:ss / mm:ss.xx / mm:ss.xxx 为毫秒。
fn parse_timestamp(tag: &str) -> Option<u64> {
    let (min_part, rest) = tag.split_once(':')?;
    let minutes: u64 = min_part.trim().parse().ok()?;

    let (sec_part, frac_part) = match rest.split_once('.') {
        Some((s, f)) => (s, Some(f)),
        None => (rest, None),
    };

    let seconds: u64 = sec_part.trim().parse().ok()?;

    let millis: u64 = match frac_part {
        Some(f) => {
            let f = f.trim();
            if f.is_empty() || !f.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let v: u64 = f.parse().ok()?;
            match f.len() {
                1 => v * 100,
                2 => v * 10,
                3 => v,
                n if n > 3 => v / 10u64.pow((n - 3) as u32),
                _ => 0,
            }
        }
        None => 0,
    };

    Some(minutes * 60_000 + seconds * 1000 + millis)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic_lrc() {
        let src = "[00:01.00]第一行\n[00:12.50]第二行";
        let lines = parse_lrc(src);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time_ms, 1000);
        assert_eq!(lines[0].text, "第一行");
        assert_eq!(lines[1].time_ms, 12_500);
    }

    #[test]
    fn parses_multi_timestamp_line() {
        let src = "[00:12.00][01:20.00]副歌";
        let lines = parse_lrc(src);
        assert_eq!(lines.len(), 2, "一行两个时间标签应展开成两行");
        assert_eq!(lines[0].time_ms, 12_000);
        assert_eq!(lines[1].time_ms, 80_000);
    }

    #[test]
    fn skips_metadata_lines() {
        let src = "[ti:晴天]\n[ar:周杰伦]\n[00:01.00]歌词";
        let lines = parse_lrc(src);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "歌词");
    }

    #[test]
    fn handles_three_digit_millis() {
        assert_eq!(parse_timestamp("00:01.234"), Some(1234));
        assert_eq!(parse_timestamp("01:02"), Some(62_000));
        assert_eq!(parse_timestamp("bad"), None);
    }

    #[test]
    fn output_is_sorted() {
        let src = "[00:30.00]后\n[00:10.00]前";
        let lines = parse_lrc(src);
        assert_eq!(lines[0].text, "前");
        assert_eq!(lines[1].text, "后");
    }

    #[test]
    fn lrc_lines_have_no_syllables() {
        let lines = parse_lrc("[00:01.00]测试");
        assert!(lines[0].syllables.is_empty());
        assert_eq!(lines[0].duration_ms, None);
    }

    #[test]
    fn build_syllables_maps_fields() {
        let s = build_syllables(&[(0, 100, "你"), (100, 120, "好")]);
        assert_eq!(s.len(), 2);
        assert_eq!(s[1].offset_ms, 100);
        assert_eq!(s[1].duration_ms, 120);
    }
}
