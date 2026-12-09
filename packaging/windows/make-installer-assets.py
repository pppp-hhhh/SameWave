#!/usr/bin/env python3
"""生成 NSIS 安装器品牌位图（MUI2 header / welcome）。"""

from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
ICON = ROOT / "assets" / "branding" / "samewave-icon.png"

CJK_FONT = "/System/Library/Fonts/Hiragino Sans GB.ttc"
LATIN_FONT = "/System/Library/Fonts/Helvetica.ttc"

BG = (10, 10, 11)
TEXT = (255, 255, 255)


def blend(alpha: int) -> tuple[int, int, int]:
    """BMP 没有 alpha，先把白色按透明度混到黑底上。"""
    return tuple(round(bg + (255 - bg) * alpha / 255) for bg in BG)


TEXT_2 = blend(168)
TEXT_3 = blend(110)
LINE = blend(26)


def font(size: int, *, cjk: bool = False, bold: bool = False):
    path = CJK_FONT if cjk else LATIN_FONT
    index = 2 if cjk and bold else 0
    if not cjk and bold:
        index = 1
    return ImageFont.truetype(path, size, index=index)


def rounded_icon(size: int) -> Image.Image:
    icon = Image.open(ICON).convert("RGBA").resize((size, size), Image.LANCZOS)
    return icon


def header() -> Image.Image:
    img = Image.new("RGB", (150, 57), BG)
    draw = ImageDraw.Draw(img)
    icon = rounded_icon(30)
    img.paste(icon, (11, 13), icon)
    draw.text((49, 27), "SameWave", font=font(15, bold=True), fill=TEXT, anchor="lm")
    draw.text((49, 41), "音乐，聚合于一处", font=font(7, cjk=True), fill=TEXT_3, anchor="lm")
    return img


def welcome() -> Image.Image:
    img = Image.new("RGB", (164, 314), BG)
    draw = ImageDraw.Draw(img)

    for y in range(314):
        shade = int(6 * (1 - y / 314))
        draw.line([(0, y), (164, y)], fill=(BG[0] + shade, BG[1] + shade, BG[2] + shade))

    icon = rounded_icon(76)
    img.paste(icon, (44, 44), icon)

    draw.text((82, 142), "SameWave", font=font(20, bold=True), fill=TEXT, anchor="mm")
    draw.text((82, 162), "多平台音乐聚合播放器", font=font(9, cjk=True), fill=TEXT_2, anchor="mm")

    draw.line([(34, 188), (130, 188)], fill=LINE, width=1)
    draw.text((82, 205), "网易云 · 酷狗 · QQ 音乐", font=font(8, cjk=True), fill=TEXT_3, anchor="mm")

    draw.text((82, 286), "BETA", font=font(8, bold=True), fill=TEXT_3, anchor="mm")
    return img


def main() -> None:
    header().save(HERE / "installer-header.bmp")
    welcome().save(HERE / "installer-welcome.bmp")


if __name__ == "__main__":
    main()
