#!/usr/bin/env python3
"""Builds the Chitin Hive skin for Horizon: cut-cornered resin frames over honeycomb.

    pip install pillow numpy fonttools brotli
    python3 tools/skins/hive/build.py [OUT_FOLDER]

It draws its own frames, radar and icons, and keeps Horizon's fonts. The game's pictures it shows
are only named here, by their ids; the client reads them from the player's data files.
"""
import importlib.util
import json
import math
import shutil
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
spec = importlib.util.spec_from_file_location("frames", HERE.parent / "phosphor/build.py")
frames = importlib.util.module_from_spec(spec)
spec.loader.exec_module(frames)

NAME = "Chitin Hive"
THEME = dict(main="B5E04A", line="8A5626", btn="26150B", hi="F0FFC8", dim="3B2411",
             text="DCCDA6", bg="0C0705")

# The game's pictures by id: see `skin.json`'s "art" in the Horizon crate's README.
ART = {
    "window": {"id": "0x060072B3", "opacity": 0.16},
    "logo": {"id": "0x06001343", "clear_black": True},
    "emblem": {"id": "0x06005DA6"},
    "portrait-left": {"id": "0x06006E8A"},
    "portrait-right": {"id": "0x06006E8B"},
}

BIG = 4


def hexagon(cx, cy, r, turn=0.0):
    return [(cx + r * math.cos(turn + i * math.pi / 3), cy + r * math.sin(turn + i * math.pi / 3))
            for i in range(6)]


class Hive(frames.Skin):
    def box(self, w, h, r, fill=None, border=None, sides="ltrb", width=2, fill_a=255):
        """A plate with its outer corners cut, as a cell of comb is."""
        W, H = max(1, round(w * r)), max(1, round(h * r))
        cut = min(9.0, h * 0.32, w * 0.45) * r * BIG
        big = (W * BIG, H * BIG)
        corners = {"lt": (0, 0), "rt": (1, 0), "rb": (1, 1), "lb": (0, 1)}
        points = []
        for pair, (x, y) in corners.items():
            px, py = x * big[0], y * big[1]
            if all(s in sides for s in pair):
                along_x = (px + (cut if x == 0 else -cut), py)
                along_y = (px, py + (cut if y == 0 else -cut))
                points += [along_y, along_x] if pair in ("lt", "rb") else [along_x, along_y]
            else:
                points.append((px, py))
        shape = Image.new("L", big)
        ImageDraw.Draw(shape).polygon(points, fill=255)
        im = Image.new("RGBA", big, self.col(fill, fill_a) if fill else (0, 0, 0, 0))
        if fill:
            im.putalpha(shape.point(lambda v: v * fill_a // 255))
        if border:
            b = max(1, round(width * r)) * BIG
            edge = Image.new("L", big)
            d = ImageDraw.Draw(edge)
            for i, p in enumerate(points):
                q = points[(i + 1) % len(points)]
                # An edge is drawn unless it lies along a side the plate leaves open.
                flat = dict(l=p[0] == q[0] == 0, r=p[0] == q[0] == big[0],
                            t=p[1] == q[1] == 0, b=p[1] == q[1] == big[1])
                if not any(on and s not in sides for s, on in flat.items()):
                    d.line((p, q), fill=255, width=b * 2)
            edge = ImageChops.multiply(edge, shape)
            im.paste(Image.new("RGBA", big, self.col(border)), (0, 0), edge)
        return im.resize((W, H), Image.LANCZOS)

    def comb(self, size, r, base, line, cell=9.0):
        """Honeycomb that repeats across a square of `size` units."""
        S = round(size * r)
        im = Image.new("RGB", (S * BIG, S * BIG), base)
        d = ImageDraw.Draw(im)
        across = max(1, round(size / (cell * 1.5) / 2)) * 2
        down = max(1, round(size / (cell * math.sqrt(3))))
        dx, dy = S * BIG / across, S * BIG / down
        rx, ry = dx / 1.5, dy / math.sqrt(3)
        for i in range(-1, across + 2):
            for j in range(-1, down + 2):
                cx, cy = i * dx, j * dy + (dy / 2 if i % 2 else 0)
                points = [(cx + rx * math.cos(k * math.pi / 3), cy + ry * math.sin(k * math.pi / 3))
                          for k in range(6)]
                d.line(points + points[:1], fill=line, width=max(1, round(0.8 * r * BIG)))
        return im.resize((S, S), Image.LANCZOS).convert("RGBA")

    def circle(self, size, r, strokes, big=4):
        """The radar as a web of hexagons in place of rings."""
        S = round(size * r)
        k, c = r * big, S * big / 2
        mask = Image.new("L", (S * big, S * big))
        d = ImageDraw.Draw(mask)
        for kind, a, b, alpha in strokes:
            w = max(1, round(b * k))
            if kind == "ring":
                # The client turns the ring an eighth; this squares it up again.
                points = hexagon(c, c, a * k, -math.pi / 4)
                d.line(points + points[:2], fill=alpha, width=w, joint="curve")
            else:
                dx, dy, reach = *kind, a * k
                d.line((c - dx * reach, c - dy * reach, c + dx * reach, c + dy * reach), fill=alpha, width=w)
        im = Image.merge("RGBA", [Image.new("L", mask.size, v) for v in self.c["main"]] + [mask])
        return im.resize((S, S), Image.BOX)

    def icon(self, name, size, r):
        """A menu icon, drawn on a grid of 32 units."""
        S = round(size * r)
        k = S * BIG / 32
        mask = Image.new("L", (S * BIG, S * BIG))
        d = ImageDraw.Draw(mask)

        def at(points):
            return [(x * k, y * k) for x, y in points]

        def line(*points, w=2.4):
            d.line(at(points), fill=255, width=round(w * k), joint="curve")
            for x, y in at(points):
                e = w * k / 2
                d.ellipse((x - e, y - e, x + e, y + e), fill=255)

        def poly(*points, fill=255):
            d.polygon(at(points), fill=fill)

        def cell(x, y, radius, solid=False):
            points = hexagon(x, y, radius)
            if solid:
                poly(*points)
            else:
                line(*points, *points[:2], w=2.2)

        if name == "character":
            cell(16, 10, 6, True)
            poly((6, 28), (9, 20), (13, 18), (19, 18), (23, 20), (26, 28))
        elif name == "inventory":
            line((11, 10), (11, 6), (16, 3), (21, 6), (21, 10))
            poly((8, 10), (24, 10), (28, 19), (24, 29), (8, 29), (4, 19))
            line((9, 17), (23, 17), w=0.1)
            d.line(at([(7, 17), (25, 17)]), fill=0, width=round(2 * k))
            cell(16, 18, 3.4, True)
        elif name == "spellbook":
            # A book, its spine to the left and its pages' edge below, a star on the cover.
            line((7, 4), (26, 4), (26, 28), (7, 28), (7, 4))
            line((11, 4), (11, 28), w=1.6)
            line((11, 24), (26, 24), w=1.6)
            star = [(18.5 + rad * math.cos(i * math.pi / 5 - math.pi / 2),
                     14 + rad * math.sin(i * math.pi / 5 - math.pi / 2))
                    for i, rad in enumerate((7, 3) * 5)]
            poly(*star)
        elif name == "map":
            line((4, 8), (12, 4), (20, 8), (28, 4), (28, 24), (20, 28), (12, 24), (4, 28), (4, 8))
            line((12, 4), (12, 24), w=1.6)
            line((20, 8), (20, 28), w=1.6)
        elif name == "social":
            # Two people, the nearer in front.
            cell(22, 10, 4.5, True)
            poly((17, 25), (19, 18), (22, 16.5), (25, 16.5), (28, 19), (30, 25))
            # A gap round the nearer one keeps the two apart.
            d.line(at([(4, 29), (6, 20), (10, 17), (15, 17), (19, 20), (21, 29)]), fill=0,
                   width=round(3 * k), joint="curve")
            cell(12, 11, 5.5, True)
            poly((4, 28), (6, 21), (10, 18.5), (15, 18.5), (19, 21), (21, 28))
        elif name == "settings":
            teeth = 8
            points = []
            for i in range(teeth):
                a = i * 2 * math.pi / teeth
                for turn, rad in ((-0.30, 9.5), (-0.18, 13.5), (0.18, 13.5), (0.30, 9.5)):
                    points.append((16 + rad * math.cos(a + turn), 16 + rad * math.sin(a + turn)))
            poly(*points)
            poly(*hexagon(16, 16, 5), fill=0)
        elif name == "allegiance":
            poly((4, 26), (4, 8), (11, 16), (16, 4), (21, 16), (28, 8), (28, 26))
            d.line(at([(3, 21), (29, 21)]), fill=0, width=round(2 * k))
        elif name == "journal":
            line((7, 4), (22, 4), (26, 8), (26, 28), (7, 28), (7, 4))
            for y in (11, 16, 21):
                line((12, y), (21, y), w=1.8)
        elif name == "logout":
            line((18, 5), (6, 5), (6, 27), (18, 27))
            line((13, 16), (27, 16))
            line((21, 10), (27, 16), (21, 22))
        elif name == "examine":
            cell(13, 13, 9)
            line((20, 20), (28, 28), w=3.4)
        elif name == "crafting":
            line((8, 27), (21, 12), w=3.2)
            poly((14, 6), (20, 3), (29, 12), (26, 18), (22, 14), (20, 16), (16, 12), (18, 10))
        else:
            raise ValueError(f"no icon for {name}")
        out = Image.new("RGBA", mask.size, self.col("main"))
        out.putalpha(mask)
        return out.resize((S, S), Image.LANCZOS)

    def draw_pieces(self):
        super().draw_pieces()
        base = tuple((a * 3 + b) // 4 for a, b in zip(self.c["bg"], self.c["btn"]))
        line = self.c["dim"]
        self.add("window.fill", 128, 128, lambda r: self.comb(128, r, base, line))
        for name in frames.ICONS:
            self.add(f"menu.{name}", 32, 32, lambda r, n=name: self.icon(n, 32, r))
        # The glows were made from the pixel icons; they are made from these instead.
        for name in frames.ICONS:
            def glow(r, n=name):
                from PIL import ImageFilter
                small = self.icon(n, 32, r)
                S = round(46 * r)
                a = Image.new("L", (S, S))
                a.paste(small.getchannel("A"), ((S - small.width) // 2, (S - small.height) // 2))
                a = a.filter(ImageFilter.GaussianBlur(3.2 * r)).point(lambda v: min(255, int(v * 1.3)))
                out = Image.new("RGBA", (S, S), self.col("main"))
                out.putalpha(a)
                return out
            self.add(f"menu.{name}.glow", 46, 46, glow)

    def write_colors(self, out):
        super().write_colors(out)
        path = out / "skin.json"
        skin = json.loads(path.read_text())
        skin["blocks"] = {"width": 10, "gap": 2}
        skin["art"] = ART
        path.write_text(json.dumps(skin, indent=1) + "\n", newline="\n")


def main():
    root = Path(sys.argv[1]) if len(sys.argv) > 1 else REPO / "skins"
    out = root / NAME
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    skin = Hive(THEME)
    skin.draw_pieces()
    skin.write_pieces(out)
    skin.write_colors(out)


if __name__ == "__main__":
    main()
