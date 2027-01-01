#!/usr/bin/env python3
"""Makes the lettering of the themes in App/Look/Fonts from the open-licence originals of Google Fonts.

    pip install fonttools
    scripts/fonts.py <folder with the originals>    (the paths under github.com/google/fonts/ofl are in FILES)

Every theme gets one font for titles and four weights for the rest. Their line heights are set here, as the design asks,
so that text takes the same room in every theme and SwiftUI needs no line spacing of its own for it. They get names of
their own, because the licence of some keeps the original name for the original font. Copyright and licence stay in them.

Only Sofia Sans has Cyrillic letters, so the four weights of the others borrow its. The system would otherwise put its own in
their place, which are bolder than the Latin ones beside them. Its usual ones are drawn as Bulgarian is written, where a "т" looks
like an "m", so the Russian ones it has as well take their place.
"""
import sys
from pathlib import Path

from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont
from fontTools.ttLib.tables._g_l_y_f import flagOverlapSimple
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
CYRILLIC = "SofiaSans"
LETTERS = [*range(0x400, 0x460), 0x490, 0x491, 0x2116]


def russian(font: TTFont) -> TTFont:
    swap(font, LETTERS, ".loclRUS")
    return font


def swap(font: TTFont, letters, ending: str):
    """Shows other drawings of these letters that the font has too, under the same name with this ending."""
    names = set(font.getGlyphOrder())
    for table in font["cmap"].tables:
        for letter in letters:
            if table.isUnicode() and f"{table.cmap.get(letter)}{ending}" in names:
                table.cmap[letter] += ending


def borrow(font: TTFont, lender: TTFont):
    """Takes over the letters that a font hasn't got, with small letters as high as its own."""
    has, theirs = font.getBestCmap(), lender.getBestCmap()
    scale = font["OS/2"].sxHeight / lender["OS/2"].sxHeight
    glyphs, order = lender.getGlyphSet(), font.getGlyphOrder()
    for letter in LETTERS:
        if letter in has or letter not in theirs:
            continue
        name, pen, drawn = f"uni{letter:04X}", TTGlyphPen(None), DecomposingRecordingPen(glyphs)
        glyphs[theirs[letter]].draw(drawn)
        drawn.replay(TransformPen(pen, (scale, 0, 0, scale, 0, 0)))
        glyph = pen.glyph()
        glyph.flags[0] |= flagOverlapSimple
        order.append(name)
        font["glyf"].glyphs[name] = glyph
        glyph.recalcBounds(font["glyf"])
        font["hmtx"][name] = (round(glyphs[theirs[letter]].width * scale), glyph.xMin)
        for table in font["cmap"].tables:
            if table.isUnicode():
                table.cmap[letter] = name
    font.setGlyphOrder(order)
    font["OS/2"].ulUnicodeRange1 |= 1 << 9
    names = font["name"]
    names.setName(f"{names.getDebugName(0)}. Cyrillic letters: {lender['name'].getDebugName(0)}", 0, 3, 1, 0x409)


def make(source: Path, axes: dict, theme: str, style: str, height: float, out: Path, lender: TTFont | None = None):
    font = TTFont(source)
    if "fvar" in font:
        font = instantiateVariableFont(font, axes)
    if lender:
        borrow(font, lender)
    russian(font)
    # Digits as high as capitals. Zilla Slab's usual ones go up and down like small letters, which looks wrong in times and on buttons.
    swap(font, range(0x30, 0x3A), ".pnum_lnum")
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
    lenders = {style: russian(instantiateVariableFont(TTFont(folder / f"{CYRILLIC}.ttf"), {"wght": weight})) for style, weight in WEIGHTS.items()}
    for theme, (title, axes, height, text, other) in THEMES.items():
        make(folder / f"{title}.ttf", axes, theme, "Title", height, out)
        for style, weight in WEIGHTS.items():
            if text == "ZillaSlab":      # It has no weights in between, so the next heavier one is taken.
                source = folder / f"ZillaSlab-{'SemiBold' if style == 'Medium' else 'Bold' if weight > 600 else style}.ttf"
            else:
                source = folder / f"{text}.ttf"
            make(source, {"wght": weight, **other}, theme, style, TEXT, out, None if text == CYRILLIC else lenders[style])


main()
