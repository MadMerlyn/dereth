#!/usr/bin/env python3
"""Builds the Readable typeface Horizon offers, in Atkinson Hyperlegible.

    pip install pillow numpy fonttools
    python3 tools/typefaces/build.py

Writes its font table and glyph pages into Horizon's `typefaces` folder.
"""
import importlib.util
import shutil
from pathlib import Path

from fontTools.ttLib import TTFont

HERE = Path(__file__).resolve().parent
OUT = HERE.parents[1] / "dereth/client/crates/horizon/typefaces/readable"


def packer():
    """The glyph packer the Phosphor skins are built with."""
    spec = importlib.util.spec_from_file_location("phosphor", HERE.parent / "skins/phosphor/build.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def face(name):
    path = HERE / "fonts" / name
    return [(path, set(TTFont(path).getBestCmap()))]


def main():
    shutil.rmtree(OUT, ignore_errors=True)
    OUT.mkdir(parents=True)
    fonts = packer().Fonts(OUT)
    regular, bold = face("AtkinsonHyperlegible-Regular.ttf"), face("AtkinsonHyperlegible-Bold.ttf")
    fonts.family("Body", regular, 1.0, False)
    fonts.family("Numerals", bold, 1.0, False)
    fonts.family("BarNumbers", bold, 1.0, False)
    fonts.family("Heading", bold, 1.0, False)
    fonts.family("Banner", bold, 1.0, False)
    fonts.write()
    shutil.copy(HERE / "fonts/AtkinsonHyperlegible-LICENSE.txt", OUT)


if __name__ == "__main__":
    main()
