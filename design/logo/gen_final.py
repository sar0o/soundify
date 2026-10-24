"""Soundify logosu: "Yankı" — bir hoparlör halkası ve ondan büyüyerek yayılan üç ses dalgası.

Çalıştır:  python3 -I design/logo/gen_final.py
Çıktı (design/logo/):
  soundify-mark.svg         işaret, açık C (koyu zeminler için)
  soundify-mark-dark.svg    işaret, koyu C (açık zeminler için)
  soundify-icon.svg         uygulama ikonu
  soundify-icon-lol.svg     Hextech teması varyantı
  final.svg                 sunum sayfası (renk seçenekleriyle)

Kaynak: design/refs/logo/buyuyen-dalga-yaylari.webp. Oranlar oradan ölçüldü; çizim özgün.
Her şey tek bir O merkezi etrafında eş merkezli:
  - C: iç yarıçap r, dış yarıçap R olan halkanın, O'nun biraz solundan dikey kesilmiş sol yarısı.
  - Dalga k: yarıçapı WAVE_R[k] olan dairenin, x ≥ O.x + WAVE_X[k] dilimi (düz sol kenar, yay sağ kenar).
  Yarıçaplar ve dilim başlangıçları eşit adımla büyüyor; ses dalgasının yayılması gibi.
Bizim farkımız: renkler Soundify paleti, köşeler daha yumuşak, parıltı/gölge yok (düz çizim).
"""

import math
import os

OUT = os.path.dirname(os.path.abspath(__file__))
SIZE = 512

# Referans piksellerinden ölçülen oranlar, 512'lik tuvale K ile ölçeklenmiş.
K = 0.431
O = (256 - 31.5, 256.0)
R_OUT = 275 * K
R_IN = 152 * K
CUT = 10 * K  # C'nin O'nun ne kadar solundan kesildiği
WAVE_R = [135 * K, 278 * K, 421 * K]
WAVE_X = [13 * K, 155 * K, 298 * K]
ROUND = 7  # köşe yumuşatma (çizgiyle; şekli her yönde ROUND/2 büyütür)

PALETTES = {
    # ad: (C açık, C koyu, dalga1, dalga2, dalga3)
    "gece": ("#f2f3f7", "#121218", "#7b6cff", "#1fc6ff", "#19e0b4"),
    "sicak": ("#f2f3f7", "#121218", "#ffb23e", "#ff7a45", "#ff4f6d"),
    "tek": ("#f2f3f7", "#121218", "#1fc6ff", "#1fc6ff", "#1fc6ff"),
}
DEFAULT = "gece"


# Yumuşatma çizgisi şekli her yönde ROUND/2 büyütür; şekiller o kadar içeriden çizilir ki
# net boyut referansla aynı kalsın ve aralar kapanmasın.
INSET = ROUND / 2


def c_shape():
    ox, oy = O
    ro, ri, cut = R_OUT - INSET, R_IN + INSET, CUT + INSET
    x = ox - cut
    ho = math.sqrt(ro**2 - cut**2)
    hi = math.sqrt(ri**2 - cut**2)
    return (
        f"M{x:.2f},{oy - ho:.2f} A{ro:.2f},{ro:.2f} 0 0 0 {x:.2f},{oy + ho:.2f} "
        f"L{x:.2f},{oy + hi:.2f} A{ri:.2f},{ri:.2f} 0 0 1 {x:.2f},{oy - hi:.2f} Z"
    )


def wave(k):
    ox, oy = O
    r, dx = WAVE_R[k] - INSET, WAVE_X[k] + INSET
    x = ox + dx
    h = math.sqrt(r**2 - dx**2)
    return f"M{x:.2f},{oy - h:.2f} A{r:.2f},{r:.2f} 0 0 1 {x:.2f},{oy + h:.2f} Z"


def shape(d, color):
    return f'<path d="{d}" fill="{color}" stroke="{color}" stroke-width="{ROUND}" stroke-linejoin="round"/>'


def mark(palette=DEFAULT, light_c=True, c_color=None, wave_colors=None):
    p = PALETTES[palette]
    c = c_color or (p[0] if light_c else p[1])
    waves = wave_colors or p[2:]
    return "\n  ".join([shape(c_shape(), c)] + [shape(wave(k), waves[k]) for k in range(3)])


def svg(body, defs="", view=f"0 0 {SIZE} {SIZE}", size=SIZE):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view}" width="{size}" height="{size}">\n  <defs>{defs}</defs>\n  {body}\n</svg>\n'


# İşaretin sıkı çerçevesi (kenar boşluğu olmadan): en geniş dalga ve C'yi kapsar.
MARK_VIEW = "96 118 318 276"


def icon_tile(palette=DEFAULT, light=False):
    """Düz uygulama ikonu: macOS oranlarında köşeli kare, işaret ortalı."""
    bg = "#f4f4f6" if light else "#111218"
    body = f"""<rect x="50" y="50" width="412" height="412" rx="92" fill="{bg}"/>
  <g transform="translate(256 256) scale(0.8) translate(-256 -256) translate(12 0)">
  {mark(palette, light_c=not light)}
  </g>"""
    return "", body


def lol_tile(prefix="lol"):
    """Hextech: koyu teal kare, ince altın çerçeve (LoL ikon karolarıyla aynı dil), altın C, teal dalgalar."""
    defs = f"""
    <linearGradient id="{prefix}bg" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#0a323c"/><stop offset="1" stop-color="#091428"/>
    </linearGradient>
    <linearGradient id="{prefix}gold" gradientUnits="userSpaceOnUse" x1="0" y1="430" x2="0" y2="80">
      <stop offset="0" stop-color="#785a28"/><stop offset="0.35" stop-color="#c89b3c"/>
      <stop offset="0.7" stop-color="#c8aa6e"/><stop offset="1" stop-color="#deca7b"/>
    </linearGradient>"""
    body = f"""<rect x="50" y="50" width="412" height="412" rx="92" fill="#010a13"/>
  <rect x="100" y="100" width="312" height="312" fill="url(#{prefix}bg)" stroke="url(#{prefix}gold)" stroke-width="6"/>
  <rect x="112" y="112" width="288" height="288" fill="none" stroke="#0a323c" stroke-width="2.5"/>
  <g transform="translate(256 256) scale(0.6) translate(-256 -256) translate(12 0)">
  {mark(c_color=f"url(#{prefix}gold)", wave_colors=["#0397ab", "#0ac8b9", "#3ef5f4"])}
  </g>"""
    return defs, body


def presentation():
    w = h = 1200
    out = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">', f'<rect width="{w}" height="{h}" fill="#ebebee"/>']

    def place(x, y, s, d, b, view="0 0 512 512"):
        out.append(f'<svg x="{x}" y="{y}" width="{s}" height="{s}" viewBox="{view}"><defs>{d}</defs>{b}</svg>')

    def label(x, y, t, size=24):
        out.append(f'<text x="{x}" y="{y}" text-anchor="middle" font-family="-apple-system, Helvetica" font-size="{size}" font-weight="600" fill="#222">{t}</text>')

    # Üst sıra: ana ikon (koyu), açık ikon, LoL
    place(30, 30, 360, *icon_tile())
    place(420, 30, 360, *icon_tile(light=True))
    place(810, 30, 360, *lol_tile("p"))
    label(210, 420, "Uygulama ikonu")
    label(600, 420, "Açık zemin")
    label(990, 420, "LoL (Hextech)")

    # Orta: renk seçenekleri, beyaz ve koyu zeminde yatay logo
    y = 470
    for i, (pal, name) in enumerate([("gece", "A · Gece (varsayılan)"), ("sicak", "B · Sıcak"), ("tek", "C · Tek renk")]):
        x = 30 + i * 390
        out.append(f'<rect x="{x}" y="{y}" width="360" height="150" rx="16" fill="#ffffff"/>')
        out.append(f'<svg x="{x + 18}" y="{y + 20}" width="110" height="110" viewBox="{MARK_VIEW}">{mark(pal, light_c=False)}</svg>')
        out.append(f'<text x="{x + 142}" y="{y + 92}" font-family="-apple-system, Helvetica" font-size="40" font-weight="700" letter-spacing="-0.5" fill="#121218">Soundify</text>')
        out.append(f'<rect x="{x}" y="{y + 170}" width="360" height="150" rx="16" fill="#121218"/>')
        out.append(f'<svg x="{x + 18}" y="{y + 190}" width="110" height="110" viewBox="{MARK_VIEW}">{mark(pal)}</svg>')
        out.append(f'<text x="{x + 142}" y="{y + 262}" font-family="-apple-system, Helvetica" font-size="40" font-weight="700" letter-spacing="-0.5" fill="#f2f3f7">Soundify</text>')
        label(x + 180, y + 360, name, 22)

    # Alt: küçük boyutlar
    label(600, 905, "Küçük boyutlar (128 · 64 · 32 · 16)", 22)
    x = 250
    for s in (128, 64, 32, 16):
        place(x, 930 + (128 - s) / 2, s, *icon_tile())
        x += s + 30
    x = 640
    for s in (128, 64, 32, 16):
        place(x, 930 + (128 - s) / 2, s, *lol_tile(f"s{s}"))
        x += s + 30
    out.append("</svg>")
    return "\n".join(out)


if __name__ == "__main__":
    d_icon, b_icon = icon_tile()
    d_lol, b_lol = lol_tile()
    files = {
        "soundify-mark.svg": svg(mark(), view=MARK_VIEW),
        "soundify-mark-dark.svg": svg(mark(light_c=False), view=MARK_VIEW),
        "soundify-icon.svg": svg(b_icon, d_icon),
        "soundify-icon-lol.svg": svg(b_lol, d_lol),
        "final.svg": presentation(),
    }
    for name, content in files.items():
        with open(os.path.join(OUT, name), "w") as f:
            f.write(content)
    print("yazıldı:", ", ".join(files))
