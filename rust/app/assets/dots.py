# Makes dots.ttf, a font whose every character is the same dot (pip install fonttools):
#   python3 rust/app/assets/dots.py
from pathlib import Path
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib.tables._c_m_a_p import CmapSubtable

pen = TTGlyphPen(None)
x, y, r, k = 300, 350, 170, 170 * 0.4142
pen.moveTo((x + r, y))
for a, b, c, d in [(r, -k, k, -r), (-k, -r, -r, -k), (-r, k, -k, r), (k, r, r, k)]:
    pen.qCurveTo((x + a, y + b), (x + (a + c) / 2, y + (b + d) / 2), (x + c, y + d), (x + (c if abs(c) == r else 0), y + (d if abs(d) == r else 0)))
pen.closePath()
dot = pen.glyph()
font = FontBuilder(1000, isTTF=True)
font.setupGlyphOrder(['.notdef', 'dot'])
font.setupCharacterMap({0x2022: 'dot'})
font.setupGlyf({'.notdef': dot, 'dot': dot})
font.setupHorizontalMetrics({'.notdef': (600, 130), 'dot': (600, 130)})
font.setupHorizontalHeader(ascent=930, descent=-250)
font.setupNameTable({'familyName': 'Reminote Dots', 'styleName': 'Regular'})
font.setupOS2(sTypoAscender=930, sTypoDescender=-250, usWinAscent=930, usWinDescent=250)
font.setupPost()
every = CmapSubtable.newSubtable(13)
every.platformID, every.platEncID, every.language = 3, 10, 0
every.cmap = {c: 'dot' for c in range(0x20, 0x110000)}
font.font['cmap'].tables = [every]
font.save(Path(__file__).with_name('dots.ttf'))
