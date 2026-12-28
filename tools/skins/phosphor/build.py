#!/usr/bin/env python3
"""Builds the Phosphor skins for Horizon: a green, an amber and an ice terminal.

    pip install pillow numpy fonttools brotli
    python3 tools/skins/phosphor/build.py [OUT_FOLDER]

Writes one folder a skin, each to be put in the client's `skins` folder and named by `skin=` in
`horizon.txt`. The pieces Phosphor does not draw itself are Horizon's own in the skin's colors.
"""
import colorsys
import json
import math
import re
import shutil
import sys
import tempfile
from pathlib import Path

import numpy as np
from fontTools.ttLib import TTFont
from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
CRATES = REPO / "dereth/client/crates"
OWN = CRATES / "horizon-art/pieces"
# Each atlas's name and its pixels a layout unit: 1.5 is what a 1440-line screen draws at.
SCALES = {"1": 1.0, "2": 1.5, "3": 2.0, "4": 3.0}
ATLAS = 2048

THEMES = {
    "Phosphor": dict(main="5CFF9D", line="1E7A48", btn="0A2A19", hi="C9FFE0", dim="0F4629",
                     text="A9E8C4", bg="020C07"),
    "Phosphor Amber": dict(main="FFC24A", line="8A6420", btn="2E210A", hi="FFEBC2", dim="4A350F",
                           text="F0D49A", bg="0C0802"),
    "Phosphor Ice": dict(main="6FE3FF", line="2A7488", btn="0A2830", hi="D6F7FF", dim="12414E",
                         text="A9DDEA", bg="020A0D"),
}
RED, AMBER, BLUE, PINK, GREEN = "FF7A6B", "FFC24A", "6FE3FF", "FF7DF2", "5CFF9D"

ICONS = {
    "character": "......####...... .....######..... .....######..... .....######..... ......####...... ................ ...##########... ..############.. ..##.######.##.. ..##.######.##.. ..##.######.##.. .....######..... .....##..##..... .....##..##..... .....##..##..... ....###..###....",
    "inventory": ".....######..... ....##....##.... ....##....##.... ..############.. .##############. .##############. .##############. ................ .######..######. .######..######. .######..######. .##############. .##############. .##############. .##############. ..############..",
    "spellbook": "..############.. .##############. .##.##########.. .##.#####.####.. .##.#####.####.. .##.####...###.. .##.##.......#.. .##.####...###.. .##.#####.####.. .##.#####.####.. .##.##########.. .##.##########.. .##############. .#............#. .#.############. ..############..",
    "map": ".....######..... ....########.... ...###....###... ...##......##... ...##......##... ...###....###... ...##########... ....########.... .....######..... ......####...... ..##..####..##.. .##....##....##. ##.....##.....## ##............## .####......####. ...##########...",
    "social": "................ ....###......... ...#####........ ...#####...###.. ...#####..#####. ....###...#####. ..........#####. ..#######..###.. .#########...... .#########.####. .#########.##### .#########.##### .#########.##### .#########.##### ................ ................",
    "allegiance": ".#.....##.....#. .##...####...##. .####.####.####. .##############. .##############. ................ .##############. .##############. .##.########.##. .##..######..##. .###..####..###. .####..##..####. ..####....####.. ...####..####... ....########.... ......####......",
    "settings": "......####...... ......####...... ..##.######.##.. ..############.. ...##########... ..####....####.. #####......##### #####......##### #####......##### #####......##### ..####....####.. ...##########... ..############.. ..##.######.##.. ......####...... ......####......",
    "journal": ".....######..... ..####....####.. ..#..######..#.. ..#..........#.. ..#.....#....#.. ..#.#..#.....#.. ..#..##..###.#.. ..#..........#.. ..#.....#....#.. ..#.#..#.....#.. ..#..##..###.#.. ..#..........#.. ..#.###..###.#.. ..#.###..###.#.. ..#..........#.. ..############..",
    "logout": "######..... #....#..... #....#..#.. #....#..##. #..######## #..######## #....#..##. #....#..#.. #....#..... #....#..... ######.....",
    "examine": "..####..... .#....#.... #......#... #..##..#... #..##..#... #......#... .#....#.... ..######... .......###. ........### .........##",
    "crafting": ".######.... ########... ########.#. .######..## ...##...### ...##..###. ...##.###.. ...#####... ...###..... ...##...... ...##......",
}


def rgb(h):
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4))


class Skin:
    def __init__(self, theme):
        self.c = {k: rgb(v) for k, v in theme.items()}
        self.own = json.loads((OWN / "manifest.json").read_text())
        self.pages = {}
        # name -> (size in layout units, a function drawing it at a number of pixels a unit)
        self.pieces = {}

    # ---- drawing ----

    def col(self, c, a=255):
        return (*(self.c[c] if isinstance(c, str) else c), a)

    def box(self, w, h, r, fill=None, border=None, sides="ltrb", width=2, fill_a=255):
        W, H = max(1, round(w * r)), max(1, round(h * r))
        im = Image.new("RGBA", (W, H), self.col(fill, fill_a) if fill else (0, 0, 0, 0))
        if border:
            b, d = max(1, round(width * r)), ImageDraw.Draw(im)
            for side, at in dict(l=(0, 0, b - 1, H), t=(0, 0, W, b - 1), r=(W - b, 0, W, H),
                                 b=(0, H - b, W, H)).items():
                if side in sides:
                    d.rectangle(at, fill=self.col(border))
        return im

    def add(self, name, w, h, draw):
        self.pieces[name] = ([w, h], draw)

    def plate(self, group, h, fill, border, sides="tb", wide=32, fill_a=255):
        """The three parts of a plate stretched along its width."""
        for part, edge in (("left", "l"), ("mid", ""), ("right", "r")):
            if f"{group}.{part}" in self.own["pieces"]:
                self.add(f"{group}.{part}", wide, h, lambda r, e=edge: self.box(
                    wide, h, r, fill, border, sides + e, fill_a=fill_a))

    def bitmap(self, rows, w, h, r, color, room=0.9):
        """A picture of cells, each a whole number of pixels, in the middle of its room."""
        rows = rows.split() if isinstance(rows, str) else rows
        W, H = round(w * r), round(h * r)
        cell = max(1, int(min(W * room / len(rows[0]), H * room / len(rows))))
        im, x0, y0 = Image.new("RGBA", (W, H)), (W - cell * len(rows[0])) // 2, (H - cell * len(rows)) // 2
        d = ImageDraw.Draw(im)
        for y, row in enumerate(rows):
            for x, on in enumerate(row):
                if on == "#":
                    at = (x0 + x * cell, y0 + y * cell)
                    d.rectangle((*at, at[0] + cell - 1, at[1] + cell - 1), fill=self.col(color))
        return im

    def ramp(self, im, tone=None):
        """A picture in the skin's colors, dark to bright, its alpha kept."""
        a = np.asarray(im.convert("RGBA")).astype(np.float32)
        lum = (a[..., :3] @ [0.299, 0.587, 0.114]) / 255
        stops = [self.c["bg"], self.c["line"], self.c["main"], self.c["hi"]]
        if tone:
            stops = [self.c["bg"], tuple(v // 2 for v in rgb(tone)), rgb(tone), (255, 240, 235)]
        out = np.empty_like(a)
        for i in range(3):
            out[..., i] = np.interp(lum, [0, 0.35, 0.7, 1], [s[i] for s in stops])
        out[..., 3] = a[..., 3]
        return Image.fromarray(out.round().astype(np.uint8), "RGBA")

    def recolored(self, name, tone=None, keep=False):
        piece = self.own["pieces"][name]

        def draw(r):
            at = {s: v[3] / piece["size"][0] for s, v in piece["at"].items()}
            s = min((s for s in at if at[s] >= r * 0.98), key=at.get, default=max(at, key=at.get))
            page, x, y, w, h = piece["at"][s]
            sheet = self.pages.setdefault((s, page), Image.open(OWN / f"atlas-{s}-{page}.png").convert("RGBA"))
            size = tuple(max(1, round(v * r)) for v in piece["size"])
            im = sheet.crop((x, y, x + w, y + h))
            if im.size != size:
                im = im.resize(size, Image.LANCZOS)
            return im if keep else self.ramp(im, tone)
        self.add(name, *piece["size"], draw)

    def tinted(self, name, color):
        """Horizon's own white shape in one color."""
        self.recolored(name, keep=True)
        size, own = self.pieces[name]

        def draw(r):
            alpha = own(r).getchannel("A")
            im = Image.new("RGBA", alpha.size, self.col(color))
            im.putalpha(alpha)
            return im
        self.add(name, *size, draw)

    def circle(self, size, r, strokes, big=4):
        """Rings and lines, drawn large and brought down so their edges are smooth."""
        S = round(size * r)
        im = Image.new("RGBA", (S * big, S * big), (*self.c["main"], 0))
        mask = Image.new("L", im.size)
        d, k, c = ImageDraw.Draw(mask), r * big, S * big / 2
        for kind, a, b, alpha in strokes:
            w = max(1, round(b * k))
            if kind == "ring":
                R = a * k
                d.ellipse((c - R, c - R, c + R, c + R), outline=alpha, width=w)
            else:
                dx, dy, reach = *kind, a * k
                d.line((c - dx * reach, c - dy * reach, c + dx * reach, c + dy * reach), fill=alpha, width=w)
        im = Image.merge("RGBA", [Image.new("L", im.size, v) for v in self.c["main"]] + [mask])
        return im.resize((S, S), Image.BOX)

    def polygon(self, w, h, r, points, color, big=4):
        im = Image.new("L", (round(w * r) * big, round(h * r) * big))
        ImageDraw.Draw(im).polygon([(x * im.width, y * im.height) for x, y in points], fill=255)
        im = im.resize((round(w * r), round(h * r)), Image.BOX)
        out = Image.new("RGBA", im.size, self.col(color))
        out.putalpha(im)
        return out

    # ---- the pieces ----

    def draw_pieces(self):
        box, add = self.box, self.add

        def fill(r):
            im = box(128, 128, r, "bg")
            a = np.asarray(im).copy()
            a[..., :3] = np.array(self.c["bg"]) + (np.array(self.c["btn"]) * 0.22).astype(np.uint8)
            period, dark = round(4 * r), max(1, round(4 * r / 3))
            for y in range(a.shape[0]):
                if y % period < dark:
                    a[y, :, :3] = (a[y, :, :3] * 0.62).astype(np.uint8)
            return Image.fromarray(a)
        add("window.fill", 128, 128, fill)
        # The title bar: a lit strip with a rule under it.
        for part, w, sides in (("tl", 24, "tl"), ("top", 32, "t"), ("tr", 24, "tr")):
            def bar(r, w=w, sides=sides):
                im = box(w, 26, r, "btn", "line", sides)
                b = round(2 * r)
                ImageDraw.Draw(im).rectangle((0, im.height - b, im.width, im.height), fill=self.col("line"))
                return im
            add(f"window.{part}", w, 26, bar)
        for part, w, h, sides in (("left", 2, 32, "l"), ("right", 2, 32, "r"), ("bl", 12, 12, "lb"),
                                  ("bottom", 32, 12, "b"), ("br", 12, 12, "rb"), ("plain.tl", 12, 12, "lt"),
                                  ("plain.top", 32, 12, "t"), ("plain.tr", 12, 12, "rt")):
            add(f"window.{part}", w, h, lambda r, a=(w, h, sides): box(a[0], a[1], r, None, "line", a[2]))

        cross = "#.....# ##...## .##.##. ..###.. .##.##. ##...## #.....#"
        for state, f, line, mark in (("normal", "bg", "line", "main"), ("hover", "dim", "main", "hi"),
                                     ("pressed", "line", "main", "hi")):
            def close(r, f=f, line=line, mark=mark):
                im = box(16, 16, r, f, line, width=1)
                im.alpha_composite(self.bitmap(cross, 16, 16, r, mark, 0.62))
                return im
            add(f"window.close.{state}", 16, 16, close)

        for state, f, line in (("normal", "btn", "line"), ("hover", "dim", "main"),
                               ("pressed", "line", "hi"), ("disabled", "bg", "dim")):
            self.plate(f"button.{state}", 28, f, line)
        for state, f, line in (("selected", "dim", "main"), ("unselected", "bg", "line"), ("hover", "btn", "main")):
            self.plate(f"tab.{state}", 26, f, line, "t")
        for state, f, line in (("normal", "btn", "line"), ("hover", "dim", "main")):
            self.plate(f"title.button.{state}", 40, f, line, fill_a=235)
        for state, f, line in (("normal", "bg", "line"), ("selected", "btn", "main")):
            self.plate(f"card.{state}", 136, f, line, wide=64, fill_a=225)
        self.plate("title.plate", 300, "bg", "line", wide=64, fill_a=225)
        self.plate("party", 32, "btn", "line")
        self.plate("field", 24, "bg", "line")
        for state, f, line in (("normal", "btn", "line"), ("lit", "dim", "main")):
            self.plate(f"badge.{state}", 28, f, line, wide=17)
            add(f"badge.{state}.mid", 1, 28, lambda r, f=f, l=line: box(1, 28, r, f, l, "tb"))

        # The gauges have no frame: the blocks are the gauge.
        for part in ("left", "mid", "right"):
            add(f"gauge.frame.{part}", 32, 20, lambda r: box(32, 20, r))

        def strip(r):
            im = box(32, 10, r, (255, 255, 255))
            return im
        add("gauge.fill", 32, 10, strip)
        add("control.knob", 16, 16, lambda r: self.knob(r))

        for part, h in (("track-top", 19), ("track-mid", 68), ("track-bottom", 17)):
            add(f"scroll.{part}", 16, h, lambda r, h=h: box(16, h, r, "bg", "dim", "lr", width=1))
        for part, h in (("thumb-top", 9), ("thumb-mid", 25), ("thumb-grip", 10), ("thumb-bottom", 9)):
            add(f"scroll.{part}", 8, h, lambda r, h=h: box(8, h, r, "main"))
        up = "...#... ..###.. .#####. #######".split()
        for name, rows, h in (("scroll.up", up, 15), ("scroll.down", up[::-1], 15)):
            def arrow(r, rows=rows, h=h):
                im = box(16, h, r, "btn", "line", width=1)
                im.alpha_composite(self.bitmap(rows, 16, h, r, "main", 0.55))
                return im
            add(name, 16, h, arrow)

        for state, line, width in (("empty", "line", 2), ("hover", "main", 2), ("pressed", "hi", 2), ("drag", "hi", 3)):
            add(f"slot.{state}", 48, 48, lambda r, l=line, w=width: box(48, 48, r, None, l, width=w))
        for state, f, line in (("empty", "bg", "line"), ("filled", "btn", "line"), ("lit", "dim", "hi"), ("pressed", "line", "hi")):
            add(f"cross.slot.{state}", 48, 48, lambda r, f=f, l=line: box(48, 48, r, f, l, fill_a=220))
        add("control.box", 20, 20, lambda r: box(20, 20, r, None, "line"))
        add("control.box-hover", 20, 20, lambda r: box(20, 20, r, None, "main"))
        add("control.check", 16, 16, lambda r: self.bitmap(
            "......## .....##. #...##.. ##.##... .###.... ..#.....", 16, 16, r, "main", 0.8))
        add("focus.pointer", 32, 17, lambda r: self.bitmap(
            "##...... .##..... ..##.... ...##... ..##.... .##..... ##......", 32, 17, r, "hi", 0.95))

        # The radar: turned an eighth, as Horizon's own ring is, so its lines meet the letters.
        q = math.sqrt(0.5)
        add("minimap.ring", 176, 176, lambda r: self.circle(176, r, [
            ("ring", 76, 0.7, 120), ((q, q), 75, 0.7, 70), ((q, -q), 75, 0.7, 70),
            ("ring", 50, 0.7, 90), ("ring", 25, 0.7, 90), ("ring", 77, 1.8, 200)]))
        # Both are multiplied by a color of the interface's own, so they are lit to outshine it.
        self.tinted("minimap.mask", (70, 255, 130) if self.c["main"] == rgb(GREEN) else self.c["main"])
        self.tinted("minimap.cone", self.c["main"])
        add("minimap.arrow", 12, 16, lambda r: self.polygon(
            12, 16, r, [(0.5, 0), (1, 1), (0.5, 0.74), (0, 1)], "hi"))
        for name, rows in (("plus", "..#.. ..#.. ##### ..#.. ..#.."), ("minus", "..... ..... ##### ..... .....")):
            def zoom(r, rows=rows):
                im = box(18, 18, r, "btn", "line")
                im.alpha_composite(self.bitmap(rows, 18, 18, r, "hi", 0.6))
                return im
            add(f"minimap.zoom-{name}", 18, 18, zoom)
        add("target.marker", 48, 39, lambda r: self.bitmap(
            "##.......## ###.....### .###...###. ..###.###.. ...#####... ....###.... .....#.....", 48, 39, r, "hi", 1.0))

        for name, rows in ICONS.items():
            # A picture 16 cells wide fills its piece, so each cell is whole pixels at every scale.
            room = 1.0 if len(rows.split()[0]) == 16 else 0.8
            add(f"menu.{name}", 32, 32,
                lambda r, rows=rows, room=room: self.bitmap(rows, 32, 32, r, "main", room))

            def glow(r, rows=rows, room=room):
                small = self.bitmap(rows, 32, 32, r, "main", room)
                S = round(46 * r)
                a = Image.new("L", (S, S))
                a.paste(small.getchannel("A"), ((S - small.width) // 2, (S - small.height) // 2))
                a = a.filter(ImageFilter.GaussianBlur(3.2 * r)).point(lambda v: min(255, int(v * 1.3)))
                out = Image.new("RGBA", (S, S), self.col("main"))
                out.putalpha(a)
                return out
            add(f"menu.{name}.glow", 46, 46, glow)

        tones = {"status.harmful": RED, "status.overburden": RED, "status.vitae": RED, "status.burden": AMBER,
                 "attack.on": RED, "attack.on.glow": RED, "lamp.kingdom": RED, "lamp.free-for-all": RED}
        for name in self.own["pieces"]:
            if name not in self.pieces:
                self.recolored(name, tones.get(name), keep=name.startswith("brand."))
        missing = set(self.own["pieces"]) ^ set(self.pieces)
        assert not missing, missing

    def knob(self, r):
        im = Image.new("RGBA", (round(16 * r),) * 2)
        w, h = max(2, round(5 * r)), im.height
        x = (im.width - w) // 2
        ImageDraw.Draw(im).rectangle((x, 0, x + w - 1, h), fill=self.col("hi"))
        return im

    def values(self):
        return {**self.own["values"], "window.fill_inset": [2, 25, 2, 2], "window.plain_fill_inset": [2, 2, 2, 2],
                "window.band": [1, 25], "window.plate_tr": [14, 13, 22], "window.body": [15, 30, 14, 15],
                "gauge.channel": [0, 6, 0, 4]}

    def write_pieces(self, out):
        manifest = {"scales": [int(s) for s in SCALES], "pieces": {}, "values": self.values()}
        for name, (size, _) in self.pieces.items():
            manifest["pieces"][name] = {"size": size, "at": {}}
        for scale, r in SCALES.items():
            drawn = {n: draw(r) for n, (_, draw) in self.pieces.items()}
            page, x, y, row, sheets = 0, 2, 2, 0, []
            sheet = Image.new("RGBA", (ATLAS, ATLAS))
            for name, im in sorted(drawn.items(), key=lambda i: (-i[1].height, i[0])):
                if x + im.width + 2 > ATLAS:
                    x, y, row = 2, y + row + 4, 0
                if y + im.height + 2 > ATLAS:
                    sheets.append(sheet)
                    sheet, page, x, y, row = Image.new("RGBA", (ATLAS, ATLAS)), page + 1, 2, 2, 0
                sheet.paste(im, (x, y))
                manifest["pieces"][name]["at"][scale] = [page, x, y, im.width, im.height]
                x, row = x + im.width + 4, max(row, im.height)
            sheets.append(sheet)
            for i, sheet in enumerate(sheets):
                sheet.save(out / f"atlas-{scale}-{i}.png")
        (out / "manifest.json").write_text(json.dumps(manifest, separators=(",", ":")) + "\n", newline="\n")

    # ---- the colors ----

    def color(self, h, ground):
        """The skin's color for one the interface draws with: what it means is kept (red is still
        a warning), and what is only its trim takes the skin's own."""
        r, g, b = rgb(h)
        hue, sat, val = colorsys.rgb_to_hsv(r / 255, g / 255, b / 255)
        lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255
        hue *= 360

        def near(stops):
            return tuple(round(float(np.interp(lum, [s[0] for s in stops], [s[1][i] for s in stops]))) for i in range(3))
        c = self.c
        plain = [(0, c["bg"]), (0.12, c["bg"]), (0.35, c["line"]), (0.6, c["text"]), (0.85, c["hi"]), (1, c["hi"])]
        if ground:
            plain = [(0, c["bg"]), (0.12, c["btn"]), (0.4, c["line"]), (0.7, c["main"]), (0.9, c["hi"]), (1, c["hi"])]
        if val < 0.35 or sat < 0.3:
            return near(plain)
        # Bronze and gold, Horizon's trim.
        if 20 <= hue <= 62:
            if ground:
                return near([(0, c["bg"]), (0.45, c["line"]), (0.75, c["main"]), (1, c["hi"])])
            return near([(0, c["bg"]), (0.45, c["line"]), (0.62, c["main"]), (1, c["main"])]) if sat > 0.5 else near(plain)
        tone = RED if hue < 20 or hue > 345 else GREEN if hue < 160 else BLUE if hue < 255 else PINK
        t = rgb(tone)
        k = min(1.0, val / 0.85)
        return tuple(round(v * k) for v in t)

    def write_colors(self, out):
        found = set()
        for crate in ("horizon", "ui-kit", "plugin-ui"):
            for path in (CRATES / crate / "src").rglob("*.rs"):
                if path.name == "skin.rs":
                    continue
                text = path.read_text().split("#[cfg(test)]")[0]
                for a, h in re.findall(r"0x([0-9A-F]{2})([0-9A-F]{2}_[0-9A-F]{4})\b", text):
                    if int(a, 16) >= 0x08 or h.startswith(("FF", "EE")):
                        found.add(h.replace("_", ""))
        hexed = lambda c: "#%02X%02X%02X" % c
        text = {f"#{h}": hexed(self.color(h, False)) for h in sorted(found)}
        grounds = {f"#{h}": hexed(self.color(h, True)) for h in sorted(found)}
        main, hi = hexed(self.c["main"]), hexed(self.c["hi"])
        text |= {"#F7F7F7": hexed(self.c["text"]), "#CCCCCC": hexed(self.c["text"]), "#FFDE73": "#" + AMBER,
                 "#FFA666": "#" + AMBER, "#FFB8DE": "#" + PINK, "#BAFFF0": "#" + BLUE, "#ABDBE5": "#" + BLUE, "#D4FF7D": main, "#332211": hexed(self.c["bg"])}
        # Blips: people who trade and teach in amber, players in blue, portals in pink.
        grounds |= {"#90F070": "#" + AMBER, "#70C0FF": "#" + BLUE, "#D090FF": "#" + PINK, "#FF7050": "#" + RED,
                    "#E0E0E0": hi, "#5C6066": hexed(self.c["dim"]), "#181A1E": hexed(self.c["bg"])}
        gauges = {h: main for h in grounds}
        gauges |= {"#78D85A": "#" + RED, "#C81E22": "#" + RED, "#F0C050": "#" + AMBER, "#E09E1C": "#" + AMBER,
                   "#F080D8": "#" + BLUE, "#1A70B4": "#" + BLUE, "#E8DCC8": hi, "#C8A060": main, "#E04030": hi}
        for h in found - {"E04030"}:
            if h != "78D85A":
                hue, sat, _ = colorsys.rgb_to_hsv(*(v / 255 for v in rgb(h)))
                if sat > 0.5 and (hue < 0.055 or hue > 0.96):
                    gauges["#" + h] = "#" + RED
        gauges["#080A0C"] = hexed(self.c["dim"])
        (out / "skin.json").write_text(json.dumps(
            {"blocks": {"width": 9, "gap": 3}, "text": text, "grounds": grounds, "gauges": gauges}, indent=1) + "\n", newline="\n")


# ---- the fonts ----

def faces(folder, *names):
    out = []
    for name in names:
        font = TTFont(HERE / "fonts" / name)
        font.flavor = None
        path = Path(folder) / (name + ".ttf")
        font.save(path)
        out.append((path, set(font.getBestCmap())))
    return out


class Fonts:
    """The interface's font table drawn again in the skin's faces: every size and every letter it
    has, on the same baselines, so its layout holds. A letter a face lacks stays Horizon's."""

    def __init__(self, out):
        self.out, self.table = out, json.loads((OWN / "fonts.json").read_text())
        self.sheets = [Image.open(OWN / f"font-{i}.png").convert("L") for i in range(self.table["pages"])]
        self.pages, self.x, self.y, self.row = [Image.new("L", (2048, 2048))], 1, 1, 0

    def place(self, im):
        if self.x + im.width + 1 > 2048:
            self.x, self.y, self.row = 1, self.y + self.row + 2, 0
        if self.y + im.height + 1 > 2048:
            self.pages.append(Image.new("L", (2048, 2048)))
            self.x, self.y, self.row = 1, 1, 0
        at = (len(self.pages) - 1, self.x, self.y)
        self.pages[-1].paste(im, at[1:])
        self.x, self.row = self.x + im.width + 2, max(self.row, im.height)
        return at

    def family(self, name, files, grow, crisp):
        for size in self.table["families"][name]["sizes"]:
            em = max(6, round(size["size"] * grow))
            # A pixel face is sharp only at whole multiples of its own size.
            if crisp and abs(em - 16 * round(em / 16)) <= 2 and em > 13:
                em = 16 * round(em / 16)
            fonts = [(ImageFont.truetype(str(p), em), cover) for p, cover in files]
            glyphs = []
            for g in size["glyphs"]:
                ch = chr(g[0])
                font = next((f for f, cover in fonts if g[0] in cover), None)
                if font is None:
                    if g[4] and g[5]:
                        page, x, y = self.place(self.sheets[g[1]].crop((g[2], g[3], g[2] + g[4], g[3] + g[5])))
                        g = [g[0], page, x, y, *g[4:]]
                    glyphs.append(g)
                    continue
                advance = max(1, round(font.getlength(ch)))
                left, top, right, bottom = font.getbbox(ch, anchor="ls")
                if right <= left or bottom <= top:
                    glyphs.append([g[0], 0, 0, 0, 0, 0, advance, size["ascent"]])
                    continue
                over = max(0, -left)
                w, h = max(advance, right) + over, bottom - top
                im = Image.new("L", (w, h))
                d = ImageDraw.Draw(im)
                d.fontmode = "1" if crisp and em % 16 == 0 else "L"
                d.text((over, -top), ch, fill=255, font=font, anchor="ls")
                glyphs.append([g[0], *self.place(im), w, h, advance - w, size["ascent"] + top])
            size["glyphs"], size["kerning"] = glyphs, []

    def write(self):
        self.table["pages"] = len(self.pages)
        for i, page in enumerate(self.pages):
            page.save(self.out / f"font-{i}.png")
        (self.out / "fonts.json").write_text(json.dumps(self.table, separators=(",", ":")) + "\n", newline="\n")


def main():
    root = Path(sys.argv[1]) if len(sys.argv) > 1 else REPO / "skins"
    for name, theme in THEMES.items():
        out = root / name
        shutil.rmtree(out, ignore_errors=True)
        out.mkdir(parents=True)
        skin = Skin(theme)
        skin.draw_pieces()
        skin.write_pieces(out)
        skin.write_colors(out)
        for license in (HERE / "fonts").glob("*.txt"):
            shutil.copy(license, out)
    first = root / next(iter(THEMES))
    with tempfile.TemporaryDirectory() as folder:
        body = faces(folder, "share-tech-mono-latin-400-normal.woff2", "share-tech-mono-extra-400-normal.woff2")
        label = faces(folder, "vt323-latin-400-normal.woff2", "vt323-latin-ext-400-normal.woff2")
        fonts = Fonts(first)
        fonts.family("Body", body, 0.98, False)
        fonts.family("Numerals", label, 1.3, True)
        fonts.family("BarNumbers", label, 1.4, True)
        fonts.family("Heading", label, 1.15, True)
        fonts.family("Banner", label, 1.3, True)
        fonts.write()
    for name in list(THEMES)[1:]:
        for file in [first / "fonts.json", *first.glob("font-*.png")]:
            shutil.copy(file, root / name)


if __name__ == "__main__":
    main()
