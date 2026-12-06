//! 浏览器 Cookie 导出文本解析。
//!
//! 支持三类常见输入，统一转换为 `name=value`：
//! - `Cookie: a=1; b=2` 或裸 `a=1; b=2`；
//! - 浏览器扩展导出的 Netscape `cookies.txt`；
//! - 本项目会话文件或常见 JSON 导出（`cookies` 对象 / Cookie 数组）。
//!
//! 这里不判断平台登录字段，也不读取或打印任何凭据。

use serde_json::Value;
use std::collections::BTreeMap;

/// 解析导出文本，按 Cookie 名去重；同名时后出现的值覆盖前面的值。
pub fn parse_cookie_export(input: &str) -> Vec<(String, String)> {
    let text = input.trim();
    if text.is_empty() {
        return Vec::new();
    }

    let mut cookies = BTreeMap::new();
    if let Ok(value) = serde_json::from_str::<Value>(text) {
        parse_json(&value, &mut cookies);
    }
    if !cookies.is_empty() {
        return cookies.into_iter().collect();
    }

    for raw_line in text.lines() {
        let line = raw_line.trim_end();
        if line.trim().is_empty() {
            continue;
        }

        let line = if let Some(rest) = line.strip_prefix("#HttpOnly_") {
            rest
        } else if line.starts_with('#') {
            continue;
        } else {
            line
        };

        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() >= 7 {
            insert(&mut cookies, fields[5], fields[6]);
            continue;
        }

        let header = line
            .strip_prefix("Cookie:")
            .or_else(|| line.strip_prefix("cookie:"))
            .unwrap_or(line);
        parse_header(header, &mut cookies);
    }

    cookies.into_iter().collect()
}

/// 解析并拼成可直接放进 `Cookie` 请求头的字符串。
pub fn cookie_header(input: &str) -> Option<String> {
    let cookies = parse_cookie_export(input);
    if cookies.is_empty() {
        return None;
    }
    Some(
        cookies
            .into_iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; "),
    )
}

fn parse_json(value: &Value, cookies: &mut BTreeMap<String, String>) {
    match value {
        Value::Array(items) => {
            for item in items {
                parse_json(item, cookies);
            }
        }
        Value::Object(object) => {
            if let Some(name) = object.get("name").and_then(Value::as_str) {
                if let Some(value) = object.get("value").and_then(Value::as_str) {
                    insert(cookies, name, value);
                    return;
                }
            }

            if let Some(nested) = object.get("cookies") {
                parse_json(nested, cookies);
                return;
            }

            for (name, value) in object {
                if let Some(value) = value.as_str() {
                    insert(cookies, name, value);
                }
            }
        }
        _ => {}
    }
}

fn parse_header(header: &str, cookies: &mut BTreeMap<String, String>) {
    for part in header.split(';') {
        let Some((name, value)) = part.split_once('=') else {
            continue;
        };
        insert(cookies, name, value);
    }
}

fn insert(cookies: &mut BTreeMap<String, String>, name: &str, value: &str) {
    let name = name.trim();
    let value = value.trim().trim_matches('"');
    if matches!(
        name.to_ascii_lowercase().as_str(),
        "path" | "domain" | "expires" | "max-age" | "samesite" | "secure" | "httponly"
    ) {
        return;
    }
    if !name.is_empty() && !value.is_empty() {
        cookies.insert(name.to_string(), value.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cookie_header() {
        assert_eq!(
            cookie_header("Cookie: MUSIC_U=secret; __csrf=token; Path=/"),
            Some("MUSIC_U=secret; __csrf=token".into())
        );
    }

    #[test]
    fn parses_netscape_exports_and_ignores_comments() {
        let text = "\
# Netscape HTTP Cookie File
.music.163.com\tTRUE\t/\tTRUE\t0\tMUSIC_U\tsecret
#HttpOnly_.qq.com\tTRUE\t/\tTRUE\t0\tqm_keyst\tfake-key
";
        let header = cookie_header(text).expect("应解析出 Cookie");
        assert!(header.contains("MUSIC_U=secret"));
        assert!(header.contains("qm_keyst=fake-key"));
    }

    #[test]
    fn parses_internal_and_array_json_exports() {
        let internal = r#"{"version":1,"cookies":{"uin":"123","qm_keyst":"key"}}"#;
        let header = cookie_header(internal).expect("内部会话 JSON 应可解析");
        assert!(header.contains("uin=123"));
        assert!(header.contains("qm_keyst=key"));

        let array = r#"[{"name":"MUSIC_U","value":"secret"},{"name":"__csrf","value":"token"}]"#;
        assert_eq!(
            cookie_header(array),
            Some("MUSIC_U=secret; __csrf=token".into())
        );
    }

    #[test]
    fn empty_input_returns_none() {
        assert_eq!(cookie_header("  "), None);
    }
}
