#!/usr/bin/env python3
"""Builds the glyphs of Horizon's code rain: half-width katakana and numbers, mirrored.

    pip install pillow fonttools
    python3 tools/typefaces/rain.py

Writes a font table and one glyph page into Horizon's `typefaces` folder. The rain names a glyph by
the character at its place, counting from `!`.
"""
import json
import shutil
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
OUT = HERE.parents[1] / "dereth/client/crates/horizon/typefaces/rain"
FONT = HERE / "fonts/MPLUS1p-kana-subset.ttf"
GLYPHS = "".join(map(chr, range(0xFF66, 0xFF9E))) + "0123456789Z*+=<>:"
SIZES = [8, 10, 12, 14, 16, 18, 20, 22, 24, 28, 32, 36, 40, 48]
PAGE = 1024


def main():
    shutil.rmtree(OUT, ignore_errors=True)
    OUT.mkdir(parents=True)
    page = Image.new("L", (PAGE, PAGE))
    x, y, row, sizes = 1, 1, 0, []
    for size in SIZES:
        font = ImageFont.truetype(str(FONT), size)
        glyphs = []
        for at, ch in enumerate(GLYPHS):
            left, top, right, bottom = font.getbbox(ch, anchor="ls")
            w, h = right - left, bottom - top
            im = Image.new("L", (w, h))
            ImageDraw.Draw(im).text((-left, -top), ch, fill=255, font=font, anchor="ls")
            if x + w + 1 > PAGE:
                x, y, row = 1, y + row + 2, 0
            assert y + h + 1 <= PAGE, "the glyphs need a larger page"
            page.paste(im.transpose(Image.Transpose.FLIP_LEFT_RIGHT), (x, y))
            advance = max(w, round(font.getlength(ch)))
            glyphs.append([ord("!") + at, 0, x, y, w, h, advance - w, size + top])
            x, row = x + w + 2, max(row, h)
        sizes.append({"size": size, "line_height": size + 2, "ascent": size,
                      "glyphs": glyphs, "kerning": []})
    page.save(OUT / "font-0.png")
    table = {"pages": 1, "families": {"Body": {"factor": 1.0, "sizes": sizes}}}
    (OUT / "fonts.json").write_text(json.dumps(table, separators=(",", ":")) + "\n", newline="\n")
    shutil.copy(HERE / "fonts/MPLUS1p-LICENSE.txt", OUT)
    print(len(GLYPHS), "glyphs")


if __name__ == "__main__":
    main()
