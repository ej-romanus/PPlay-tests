#!/usr/bin/env python3
"""Makes the lettering of the themes in App/Look/Fonts from the open-licence originals of Google Fonts.

    pip install fonttools
    scripts/fonts.py <folder with the originals>    (the paths under github.com/google/fonts/ofl are in FILES)

Every theme gets one font for titles and four weights for the rest. Their line heights are set here, as the design asks,
so that text takes the same room in every theme and SwiftUI needs no line spacing of its own for it. They get names of
their own, because the licence of some keeps the original name for the original font. Copyright and licence stay in them.
"""
import sys
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

FILES = {
    "Archivo": "archivo/Archivo[wdth,wght].ttf", "SofiaSans": "sofiasans/SofiaSans[wght].ttf",
    "SofiaSansExtraCondensed": "sofiasansextracondensed/SofiaSansExtraCondensed[wght].ttf",
    "Gabarito": "gabarito/Gabarito[wght].ttf", "Figtree": "figtree/Figtree[wght].ttf",
    "Bungee-Regular": "bungee/Bungee-Regular.ttf", "Cabin": "cabin/Cabin[wdth,wght].ttf",
    "AlfaSlabOne-Regular": "alfaslabone/AlfaSlabOne-Regular.ttf", "ZillaSlab-Regular": "zillaslab/ZillaSlab-Regular.ttf",
    "ZillaSlab-SemiBold": "zillaslab/ZillaSlab-SemiBold.ttf", "ZillaSlab-Bold": "zillaslab/ZillaSlab-Bold.ttf",
}
TEXT = 1.3
WEIGHTS = {"Regular": 400, "Medium": 550, "SemiBold": 650, "Bold": 700}
# Theme: the title's original, where on its axes, its line height; the rest's original and its other axes.
THEMES = {
    "Cinema": ("Archivo", {"wght": 800, "wdth": 125}, 0.94, "Archivo", {"wdth": 100}),
    "Blackout": ("SofiaSansExtraCondensed", {"wght": 800}, 0.84, "SofiaSans", {}),
    "Daylight": ("Gabarito", {"wght": 800}, 0.94, "Figtree", {}),
    "DriveIn": ("Bungee-Regular", {}, 0.98, "Cabin", {"wdth": 100}),
    "Ticket": ("AlfaSlabOne-Regular", {}, 1.0, "ZillaSlab", {}),
}


def make(source: Path, axes: dict, theme: str, style: str, height: float, out: Path):
    font = TTFont(source)
    if "fvar" in font:
        font = instantiateVariableFont(font, axes)
    size, lines, os2 = font["head"].unitsPerEm, font["hhea"], font["OS/2"]
    # What is taken off or added goes half above and half below, as browsers do it.
    extra = (lines.ascent - lines.descent - height * size) / 2
    up, down = round(lines.ascent - extra), round(-lines.descent - extra)
    lines.ascent, lines.descent, lines.lineGap = up, -down, 0
    os2.sTypoAscender, os2.sTypoDescender, os2.sTypoLineGap = up, -down, 0
    os2.usWinAscent, os2.usWinDescent = up, down
    family, full = f"PPlay {theme}", f"PPlay{theme}-{style}"
    names = font["name"]
    for number in (16, 17, 21, 22, 25):
        names.removeNames(nameID=number)
    for number, text in {1: f"{family} {style}", 2: "Regular", 3: full, 4: f"{family} {style}", 6: full}.items():
        names.removeNames(nameID=number)
        names.setName(text, number, 3, 1, 0x409)
    # Phones draw without hints, and nobody signs these.
    for table in ("fpgm", "prep", "cvt ", "cvar", "gasp", "DSIG", "hdmx", "VDMX", "LTSH", "STAT", "meta"):
        if table in font:
            del font[table]
    for glyph in font["glyf"].glyphs.values():
        glyph.expand(font["glyf"])
        if hasattr(glyph, "program"):
            glyph.program.fromBytecode(b"")
    font.save(out / f"{full}.ttf")


def main():
    folder, out = Path(sys.argv[1]), Path(__file__).parent.parent / "App/Look/Fonts"
    for theme, (title, axes, height, text, other) in THEMES.items():
        make(folder / f"{title}.ttf", axes, theme, "Title", height, out)
        for style, weight in WEIGHTS.items():
            if text == "ZillaSlab":      # It has no weights in between, so the next heavier one is taken.
                source = folder / f"ZillaSlab-{'SemiBold' if style == 'Medium' else 'Bold' if weight > 600 else style}.ttf"
            else:
                source = folder / f"{text}.ttf"
            make(source, {"wght": weight, **other}, theme, style, TEXT, out)


main()
