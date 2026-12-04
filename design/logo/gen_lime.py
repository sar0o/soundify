"""Lime teması için uygulama ikonu: sitedeki Lime paletiyle aynı renkler (zemin #0B0C0A, C #eef3e6,
yaylar #5f9a2a / #8dc63f / #c8f27a). Asıl ikonun renkleri piksel piksel eşlenir: kenar yumuşatması
(zemin ile rengin karışımı) aynı oranla korunur.

    python3 design/logo/gen_lime.py <kaynak-ikon.png>    → assets/icon-lime-512.png
"""
import os
import sys

from PIL import Image

SRC = [(0x11, 0x12, 0x18), (0xf2, 0xf3, 0xf7), (0x7b, 0x6c, 0xff), (0x1f, 0xc6, 0xff), (0x19, 0xe0, 0xb4)]
DST = [(0x0b, 0x0c, 0x0a), (0xee, 0xf3, 0xe6), (0x5f, 0x9a, 0x2a), (0x8d, 0xc6, 0x3f), (0xc8, 0xf2, 0x7a)]


def remap(p):
    r, g, b, a = p
    if a == 0:
        return p
    bg = SRC[0]
    best = None
    for k in range(1, len(SRC)):
        c = SRC[k]
        d = [c[i] - bg[i] for i in range(3)]
        n = sum(x * x for x in d)
        t = max(0.0, min(1.0, sum((p[i] - bg[i]) * d[i] for i in range(3)) / n))
        err = sum((bg[i] + d[i] * t - p[i]) ** 2 for i in range(3))
        if best is None or err < best[0]:
            best = (err, k, t)
    _, k, t = best
    o = tuple(round(DST[0][i] + (DST[k][i] - DST[0][i]) * t) for i in range(3))
    return o + (a,)


im = Image.open(sys.argv[1]).convert("RGBA").resize((512, 512), Image.LANCZOS)
im.putdata([remap(p) for p in im.getdata()])
out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "assets", "icon-lime-512.png")
im.save(out, optimize=True)
print(out)
