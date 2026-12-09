#!/usr/bin/env python3
"""生成 SameWave DMG 安装窗口背景。

设计语言与桌面端一致：纯黑底、低对比辉光、大字号紧字距、白色强调。
脚本只依赖 Pillow；输出 1x/2x 两张 PNG，供 dmgbuild 自动选择 HiDPI 图。
"""

from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = Path(__file__).resolve().parent
POINT_W, POINT_H = 660, 420
SCALE = 2
W, H = POINT_W * SCALE, POINT_H * SCALE

CJK_FONT = "/System/Library/Fonts/Hiragino Sans GB.ttc"
LATIN_FONT = "/System/Library/Fonts/Helvetica.ttc"
FALLBACK_FONT = "/System/Library/Fonts/SFNS.ttf"


def load_font(size: int, *, cjk: bool = False, bold: bool = False) -> ImageFont.FreeTypeFont:
    path = CJK_FONT if cjk else LATIN_FONT
    index = 2 if cjk and bold else 0
    if not cjk and bold:
        index = 1
    try:
        return ImageFont.truetype(path, size, index=index)
    except OSError:
        return ImageFont.truetype(FALLBACK_FONT, size)


def main() -> None:
    bg = Image.new("RGB", (W, H), (10, 10, 11))

    glow_mask = Image.new("L", (W, H), 0)
    glow = ImageDraw.Draw(glow_mask)
    radius = 300 * SCALE
    center = (POINT_W * SCALE // 2, 235 * SCALE)
    glow.ellipse(
        (center[0] - radius, center[1] - radius, center[0] + radius, center[1] + radius),
        fill=255,
    )
    glow_mask = glow_mask.filter(ImageFilter.GaussianBlur(150 * SCALE))
    glow_mask = glow_mask.point(lambda value: int(value * 0.055))
    bg = Image.composite(Image.new("RGB", (W, H), (255, 255, 255)), bg, glow_mask)

    overlay = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    draw = ImageDraw.Draw(overlay)

    for cx in (180, 480):
        cx *= SCALE
        cy = 230 * SCALE
        half = 62 * SCALE
        draw.rounded_rectangle(
            (cx - half, cy - half, cx + half, cy + half),
            radius=26 * SCALE,
            fill=(255, 255, 255, 9),
            outline=(255, 255, 255, 12),
            width=1 * SCALE,
        )

    line = (255, 255, 255, 46)
    draw.line(
        [(286 * SCALE, 230 * SCALE), (376 * SCALE, 230 * SCALE)],
        fill=line,
        width=2 * SCALE,
    )
    draw.line(
        [(366 * SCALE, 220 * SCALE), (377 * SCALE, 230 * SCALE), (366 * SCALE, 240 * SCALE)],
        fill=line,
        width=2 * SCALE,
    )

    draw.text(
        (POINT_W * SCALE // 2, 52 * SCALE),
        "SameWave",
        font=load_font(40 * SCALE, bold=True),
        fill=(255, 255, 255, 255),
        anchor="mm",
    )
    draw.text(
        (POINT_W * SCALE // 2, 95 * SCALE),
        "拖动到「应用程序」文件夹完成安装",
        font=load_font(15 * SCALE, cjk=True),
        fill=(255, 255, 255, 152),
        anchor="mm",
    )
    draw.text(
        (POINT_W * SCALE // 2, 390 * SCALE),
        "BETA · macOS 13+ · Apple Silicon / Intel",
        font=load_font(11 * SCALE),
        fill=(255, 255, 255, 92),
        anchor="mm",
    )

    composed = Image.alpha_composite(bg.convert("RGBA"), overlay).convert("RGB")
    composed.resize((POINT_W, POINT_H), Image.LANCZOS).save(
        HERE / "dmg-background.png", optimize=True
    )
    composed.save(HERE / "dmg-background@2x.png", optimize=True)


if __name__ == "__main__":
    main()
