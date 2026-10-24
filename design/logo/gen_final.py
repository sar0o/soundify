"""Soundify son logosu: "Akış" konseptinin referanslarla yeniden kurulmuş hali.

Çalıştır:  python3 -I design/logo/gen_final.py
Çıktı (design/logo/):
  soundify-mark.svg      saydam zeminli işaret (uygulama içi başlık)
  soundify-icon.svg      uygulama ikonu (koyu, cam parlaklığı)
  soundify-icon-lol.svg  Hextech teması için altın varyant
  final.svg              sunum sayfası

Referanslardan alınanlar (design/refs/logo/):
- es-merkezli-yay-s: şeritler gerçek eş merkezli yaylar, uçlar düz kesik.
- buyuyen-dalga-yaylari: şeritler ayrık renk adımları (nane, kehribar, mercan).
- daire-girdap-s: LoL varyantında S bir halkanın içinde.
- cam-krom: ikon zemininde hafif cam parlaklığı ve iç kenar ışığı.

Geometri: S iki kaseden oluşur. Şerit k için üst kase yarıçapı R + k·d, alt kase R − k·d.
Bu sayede şeritler kavşakta teğet ve süreklidir (paralel ofset eğrisi).
"""

import math
import os

OUT = os.path.dirname(os.path.abspath(__file__))
SIZE = 512
CX = 256
R = 62  # orta şeridin kase yarıçapı
D = 27  # şeritler arası mesafe
W = 19  # şerit kalınlığı
CY = 256
C1 = (CX, CY - R)  # üst kase merkezi
C2 = (CX, CY + R)  # alt kase merkezi
START = -28  # üst ucun açısı (derece); alt uç simetrik: START + 180
SWEEP = 248

LANES = [(-1, "#3BE8B0"), (0, "#FFB23E"), (1, "#FF5E3A")]


def pt(c, ang, r):
    a = math.radians(ang)
    return c[0] + r * math.cos(a), c[1] + r * math.sin(a)


def lane_path(k):
    r_top = R + k * D
    r_bot = R - k * D
    s = pt(C1, START, r_top)
    mid = (CX, CY + k * D)  # kavşak: üst kasenin 90°, alt kasenin −90° noktası
    e = pt(C2, START + 180, r_bot)
    return (
        f"M{s[0]:.2f},{s[1]:.2f} "
        f"A{r_top},{r_top} 0 1 0 {mid[0]:.2f},{mid[1]:.2f} "
        f"A{r_bot},{r_bot} 0 1 1 {e[0]:.2f},{e[1]:.2f}"
    )


def mark(colors=None, stroke=None):
    """Üç şerit. `stroke` verilirse hepsi aynı boya (örn. altın gradyan)."""
    parts = []
    for (k, col), c in zip(LANES, colors or [l[1] for l in LANES]):
        paint = stroke or c
        parts.append(f'<path d="{lane_path(k)}" fill="none" stroke="{paint}" stroke-width="{W}" stroke-linecap="butt"/>')
    return "\n    ".join(parts)


def svg(body, defs="", size=SIZE, view=f"0 0 {SIZE} {SIZE}"):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view}" width="{size}" height="{size}">\n  <defs>{defs}</defs>\n  {body}\n</svg>\n'


def icon_tile(prefix=""):
    """macOS ikon oranları: 1024'te 824'lük gövde, ~%22 köşe. Cam: üstte yumuşak parlaklık + iç kenar ışığı."""
    defs = f"""
    <radialGradient id="{prefix}bg" cx="0.32" cy="0.18" r="1.05">
      <stop offset="0" stop-color="#26263f"/><stop offset="0.55" stop-color="#13131f"/><stop offset="1" stop-color="#0a0a12"/>
    </radialGradient>
    <linearGradient id="{prefix}sheen" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#ffffff" stop-opacity="0.13"/><stop offset="0.45" stop-color="#ffffff" stop-opacity="0.02"/>
      <stop offset="1" stop-color="#ffffff" stop-opacity="0"/>
    </linearGradient>
    <linearGradient id="{prefix}rim" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#ffffff" stop-opacity="0.22"/><stop offset="1" stop-color="#ffffff" stop-opacity="0.03"/>
    </linearGradient>
    <filter id="{prefix}glow" x="-30%" y="-30%" width="160%" height="160%">
      <feGaussianBlur stdDeviation="9" result="b"/><feMerge><feMergeNode in="b"/><feMergeNode in="SourceGraphic"/></feMerge>
    </filter>"""
    body = f"""<rect x="50" y="50" width="412" height="412" rx="92" fill="url(#{prefix}bg)"/>
  <g filter="url(#{prefix}glow)" opacity="0.98" transform="translate(256 256) scale(0.86) translate(-256 -256)">
    {mark()}
  </g>
  <rect x="50" y="50" width="412" height="412" rx="92" fill="url(#{prefix}sheen)"/>
  <rect x="51" y="51" width="410" height="410" rx="91" fill="none" stroke="url(#{prefix}rim)" stroke-width="2"/>"""
    return defs, body


def lol_tile(prefix="lol"):
    """Hextech varyantı: koyu teal, altın gradyanlı S, halka ve üstte plaka (tasarim-malzeme)."""
    defs = f"""
    <radialGradient id="{prefix}bg" cx="0.5" cy="0.38" r="0.8">
      <stop offset="0" stop-color="#0a323c"/><stop offset="0.6" stop-color="#091428"/><stop offset="1" stop-color="#010a13"/>
    </radialGradient>
    <linearGradient id="{prefix}gold" gradientUnits="userSpaceOnUse" x1="0" y1="430" x2="0" y2="80">
      <stop offset="0" stop-color="#785a28"/><stop offset="0.35" stop-color="#c89b3c"/>
      <stop offset="0.7" stop-color="#c8aa6e"/><stop offset="1" stop-color="#f0e6d2"/>
    </linearGradient>
    <radialGradient id="{prefix}magic" cx="0.5" cy="0.5" r="0.5">
      <stop offset="0" stop-color="#3ef5f4" stop-opacity="0.28"/><stop offset="1" stop-color="#0ac8b9" stop-opacity="0"/>
    </radialGradient>"""
    ring_r = 168
    body = f"""<rect x="50" y="50" width="412" height="412" rx="92" fill="url(#{prefix}bg)"/>
  <circle cx="256" cy="256" r="150" fill="url(#{prefix}magic)"/>
  <circle cx="256" cy="256" r="{ring_r}" fill="none" stroke="url(#{prefix}gold)" stroke-width="7"/>
  <circle cx="256" cy="256" r="{ring_r - 12}" fill="none" stroke="#0a323c" stroke-width="2"/>
  {sockets(prefix, ring_r)}
  <g transform="translate(256 256) scale(0.74) translate(-256 -256)">
    {mark(stroke=f"url(#{prefix}gold)")}
  </g>"""
    return defs, body


def sockets(prefix, ring_r):
    """Şampiyon portre çerçevesi dili (tasarim-kasa): altta iki soket, üstte teal mücevher.
    Üst/alt dikey plaka kullanılmıyor: S ile hizalanınca "$" gibi okunuyor."""
    out = []
    for ang in (122, 58):
        x, y = pt((256, 256), ang, ring_r)
        out.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="22" fill="#010a13" stroke="url(#{prefix}gold)" stroke-width="5"/>')
        out.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="11" fill="#0a323c"/>')
    gx, gy = pt((256, 256), -90, ring_r)
    out.append(f'<circle cx="{gx:.1f}" cy="{gy:.1f}" r="14" fill="#010a13" stroke="url(#{prefix}gold)" stroke-width="4"/>')
    out.append(f'<circle cx="{gx:.1f}" cy="{gy:.1f}" r="7" fill="#0ac8b9"/>')
    out.append(f'<circle cx="{gx:.1f}" cy="{gy:.1f}" r="14" fill="url(#{prefix}magic)"/>')
    return "\n  ".join(out)


def presentation():
    w = h = 1200
    d1, b1 = icon_tile("p1")
    d2, b2 = lol_tile("p2")
    mark_body = mark()
    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">',
        f'<rect width="{w}" height="{h}" fill="#f4f2ee"/>',
        f'<svg x="40" y="40" width="540" height="540" viewBox="0 0 512 512"><defs>{d1}</defs>{b1}</svg>',
        f'<svg x="620" y="40" width="540" height="540" viewBox="0 0 512 512"><defs>{d2}</defs>{b2}</svg>',
        '<text x="310" y="610" text-anchor="middle" font-family="-apple-system, Helvetica" font-size="26" font-weight="600" fill="#222">Uygulama ikonu</text>',
        '<text x="890" y="610" text-anchor="middle" font-family="-apple-system, Helvetica" font-size="26" font-weight="600" fill="#222">LoL (Hextech) teması</text>',
        # açık ve koyu zeminde yatay logo
        '<rect x="40" y="660" width="540" height="200" rx="18" fill="#ffffff"/>',
        f'<svg x="60" y="680" width="160" height="160" viewBox="96 96 320 320">{mark_body}</svg>',
        '<text x="236" y="785" font-family="-apple-system, Helvetica" font-size="62" font-weight="700" letter-spacing="-1" fill="#14141f">Soundify</text>',
        '<rect x="620" y="660" width="540" height="200" rx="18" fill="#101018"/>',
        f'<svg x="640" y="680" width="160" height="160" viewBox="96 96 320 320">{mark_body}</svg>',
        '<text x="816" y="785" font-family="-apple-system, Helvetica" font-size="62" font-weight="700" letter-spacing="-1" fill="#f2f2f5">Soundify</text>',
        '<text x="600" y="910" text-anchor="middle" font-family="-apple-system, Helvetica" font-size="24" font-weight="600" fill="#222">Küçük boyutlar</text>',
    ]
    x = 300
    for s in (128, 64, 32, 16):
        out.append(f'<svg x="{x}" y="{940 + (128 - s) / 2}" width="{s}" height="{s}" viewBox="0 0 512 512"><defs>{d1}</defs>{b1}</svg>')
        x += s + 40
    x = 700
    for s in (64, 32, 16):
        out.append(f'<svg x="{x}" y="{940 + (128 - s) / 2}" width="{s}" height="{s}" viewBox="0 0 512 512"><defs>{d2}</defs>{b2}</svg>')
        x += s + 40
    out.append("</svg>")
    return "\n".join(out)


if __name__ == "__main__":
    files = {
        # İşaret, kenar boşluğu olmadan (uygulama içi başlık ve sekmeler için).
        "soundify-mark.svg": svg(mark(), view="96 96 320 320"),
        "soundify-icon.svg": svg(icon_tile()[1], icon_tile()[0]),
        "soundify-icon-lol.svg": svg(lol_tile()[1], lol_tile()[0]),
        "final.svg": presentation(),
    }
    for name, content in files.items():
        with open(os.path.join(OUT, name), "w") as f:
            f.write(content)
    print("yazıldı:", ", ".join(files))
