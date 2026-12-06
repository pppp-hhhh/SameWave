//! 终端二维码渲染。
//!
//! 使用 Unicode 半块字符，一行字符对应两个模块行。二维码保留 4 模块静区，
//! 避免部分终端/扫码器因为贴边而无法识别。

/// 把文本渲染成终端可显示的二维码行。
pub(crate) fn terminal_lines(text: &str) -> Option<Vec<String>> {
    if text.trim().is_empty() {
        return None;
    }
    let code =
        qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::M).ok()?;
    let rendered = code
        .render::<qrcode::render::unicode::Dense1x2>()
        .quiet_zone(true)
        .module_dimensions(1, 1)
        .build();
    let lines: Vec<String> = rendered.lines().map(|line| format!(" {line} ")).collect();
    if lines.is_empty() {
        None
    } else {
        Some(lines)
    }
}

/// 从上游返回的图片中解码出二维码文本。微信二维码是 JPEG，QQ 是 PNG。
///
/// 登录接口只返回二维码图片，不返回明文内容；解码后再交给统一的终端渲染。
pub(crate) fn content_from_image(bytes: &[u8]) -> Option<String> {
    let image = image::load_from_memory(bytes).ok()?.to_luma8();
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 {
        return None;
    }
    let mut prepared =
        rqrr::PreparedImage::prepare_from_greyscale(width as usize, height as usize, |x, y| {
            image.get_pixel(x as u32, y as u32)[0]
        });
    let grids = prepared.detect_grids();
    let (_, content) = grids.first()?.decode().ok()?;
    let content = content.trim().to_string();
    if content.is_empty() {
        None
    } else {
        Some(content)
    }
}

/// 把 PNG / JPEG 二维码解码后按终端二维码渲染。
pub(crate) fn terminal_lines_from_image(bytes: &[u8]) -> Option<Vec<String>> {
    terminal_lines(&content_from_image(bytes)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GrayImage, ImageFormat, Luma};
    use std::io::Cursor;

    fn qr_png(text: &str) -> Vec<u8> {
        qr_image(text, ImageFormat::Png)
    }

    fn qr_jpeg(text: &str) -> Vec<u8> {
        qr_image(text, ImageFormat::Jpeg)
    }

    fn qr_image(text: &str, format: ImageFormat) -> Vec<u8> {
        let code = qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::M)
            .expect("测试二维码应可生成");
        let modules = code.width() as u32;
        let scale = 6;
        let quiet = 4;
        let side = (modules + quiet * 2) * scale;
        let mut image = GrayImage::from_pixel(side, side, Luma([255]));
        for (index, color) in code.to_colors().into_iter().enumerate() {
            if color != qrcode::Color::Dark {
                continue;
            }
            let x = (index as u32 % modules + quiet) * scale;
            let y = (index as u32 / modules + quiet) * scale;
            for dy in 0..scale {
                for dx in 0..scale {
                    image.put_pixel(x + dx, y + dy, Luma([0]));
                }
            }
        }
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::ImageLuma8(image)
            .write_to(&mut out, format)
            .expect("测试图片应可写入");
        out.into_inner()
    }

    #[test]
    fn renders_qr_with_equal_width_and_quiet_zone() {
        let lines = terminal_lines("https://music.163.com/login?codekey=0123456789abcdef")
            .expect("二维码应可生成");
        assert!(lines.len() > 10);
        let width = lines[0].chars().count();
        assert!(width > 20);
        assert!(lines.iter().all(|line| line.chars().count() == width));
        assert!(lines.iter().any(|line| line.contains('█')));
        assert!(lines[0].trim().is_empty());
        assert!(lines.last().is_some_and(|line| line.trim().is_empty()));
    }

    #[test]
    fn rejects_empty_text() {
        assert!(terminal_lines("").is_none());
    }

    #[test]
    fn decodes_png_and_renders_same_content() {
        let text =
            "https://ssl.ptlogin2.qq.com/ptqrlogin?u1=https%3A%2F%2Fgraph.qq.com&token=0123456789";
        let png = qr_png(text);
        assert_eq!(content_from_image(&png).as_deref(), Some(text));
        assert_eq!(terminal_lines_from_image(&png), terminal_lines(text));
    }

    #[test]
    fn decodes_jpeg_and_renders_same_content() {
        let text = "https://open.weixin.qq.com/connect/qrcode/0123456789abcdef";
        let jpeg = qr_jpeg(text);
        assert_eq!(content_from_image(&jpeg).as_deref(), Some(text));
        assert_eq!(terminal_lines_from_image(&jpeg), terminal_lines(text));
    }

    #[test]
    fn rejects_non_qr_image() {
        let image = GrayImage::from_pixel(32, 32, Luma([255]));
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::ImageLuma8(image)
            .write_to(&mut out, ImageFormat::Png)
            .expect("测试 PNG 应可写入");
        assert!(content_from_image(out.get_ref()).is_none());
    }
}
