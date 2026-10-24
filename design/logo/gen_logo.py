"""ESKİ — reddedilen ilk logo konseptleri ("dalgadan S"). Son logo için gen_final.py.

Soundify logo konseptleri: "dalgadan S" yönünde üç varyasyon.

Çalıştır:  python3 -I design/logo/gen_logo.py
Çıktı: design/logo/{akis,ekolayzer,dalga}.svg + karsilastirma.svg

S harfi iki yaydan kuruluyor: üst kase saat yönünün tersine, alt kase saat yönünde.
Renkler bilinçli olarak iki servisin marka renklerinden farklı: nane → kehribar → mercan.
"""

import math
import os

OUT = os.path.dirname(os.path.abspath(__file__))
SIZE = 512

# S geometrisi (512'lik tuvalde)
CX = 256
R = 72
C1 = (CX, 184)  # üst kase merkezi
C2 = (CX, 184 + 2 * R)  # alt kase merkezi (iki kase ortada değiyor)
ARC_SWEEP = 240  # her kasenin açısı (derece)


def pt(c, ang_deg, r=R):
    a = math.radians(ang_deg)
    return (c[0] + r * math.cos(a), c[1] + r * math.sin(a))


def s_path():
    start = pt(C1, -30)
    mid = (CX, C1[1] + R)
    end = pt(C2, 150)
    return (
        f"M{start[0]:.1f},{start[1]:.1f} "
        f"A{R},{R} 0 1 0 {mid[0]:.1f},{mid[1]:.1f} "
        f"A{R},{R} 0 1 1 {end[0]:.1f},{end[1]:.1f}"
    )


def s_samples(n=600):
    """S yolunu eşit aralıklı noktalara böler: (x, y, teğet açısı)."""
    pts = []
    half = n // 2
    for i in range(half):  # üst kase: -30° → 90°, saat yönünün tersi (açı azalarak, 360 sarmalı)
        t = i / (half - 1)
        ang = -30 - t * ARC_SWEEP
        x, y = pt(C1, ang)
        tangent = math.radians(ang - 90)
        pts.append((x, y, tangent))
    for i in range(half):  # alt kase: -90° → 150°, saat yönü
        t = i / (half - 1)
        ang = -90 + t * ARC_SWEEP
        x, y = pt(C2, ang)
        tangent = math.radians(ang + 90)
        pts.append((x, y, tangent))
    return pts


DEFS = """
  <defs>
    <linearGradient id="g" gradientUnits="userSpaceOnUse" x1="160" y1="120" x2="350" y2="390">
      <stop offset="0" stop-color="#3BE8B0"/>
      <stop offset="0.55" stop-color="#FFB23E"/>
      <stop offset="1" stop-color="#FF5E3A"/>
    </linearGradient>
    <radialGradient id="bg" cx="0.3" cy="0.2" r="1">
      <stop offset="0" stop-color="#23233a"/>
      <stop offset="1" stop-color="#0c0c14"/>
    </radialGradient>
  </defs>"""


def frame(body, size=SIZE):
    # macOS uygulama ikonu oranları: 1024'te 824'lük gövde, ~%22 köşe.
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {SIZE} {SIZE}" width="{size}" height="{size}">{DEFS}
  <rect x="50" y="50" width="412" height="412" rx="92" fill="url(#bg)"/>
{body}
</svg>
"""


def akis():
    """Üç şeritli akış: aynı S, içi oyulmuş paralel çizgiler (ses dalgası halkaları gibi)."""
    d = s_path()
    return frame(
        f"""  <path d="{d}" fill="none" stroke="url(#g)" stroke-width="62" stroke-linecap="round"/>
  <path d="{d}" fill="none" stroke="#14141f" stroke-width="40" stroke-linecap="round"/>
  <path d="{d}" fill="none" stroke="url(#g)" stroke-width="20" stroke-linecap="round"/>
  <path d="{d}" fill="none" stroke="#14141f" stroke-width="6" stroke-linecap="round"/>"""
    )


def ekolayzer():
    """Ekolayzer çubukları; görünür kısımları kalın bir S maskesiyle kesiliyor."""
    d = s_path()
    bars = []
    x = 132
    i = 0
    while x < 382:
        bars.append(f'<rect x="{x}" y="96" width="11" height="320" rx="5.5" fill="url(#g)"/>')
        x += 17
        i += 1
    bars = "\n      ".join(bars)
    return frame(
        f"""  <mask id="m">
    <rect width="{SIZE}" height="{SIZE}" fill="black"/>
    <path d="{d}" fill="none" stroke="white" stroke-width="62" stroke-linecap="round"/>
  </mask>
  <g mask="url(#m)">
      {bars}
  </g>"""
    )


def dalga():
    """İnce, pürüzsüz bir S; omurgası yola dik çizilmiş dalga formu çubuklarından oluşuyor."""
    pts = s_samples()
    n = len(pts)
    lo, hi = 0.37, 0.63  # omurga bölgesi (yol üzerinde)
    d = s_path()
    bars = []
    k = 0
    for i in range(int(lo * n), int(hi * n), 12):
        x, y, tan = pts[i]
        t = (i / (n - 1) - lo) / (hi - lo)
        # Ortada yükselen, deterministik "müzik" deseni: birkaç sinüsün toplamı.
        level = abs(math.sin(k * 1.7) * 0.6 + math.sin(k * 0.55) * 0.4)
        h = 8 + 40 * math.sin(math.pi * t) * (0.4 + 0.6 * level)
        nx, ny = -math.sin(tan), math.cos(tan)
        bars.append(
            f'<line x1="{x - nx * h:.1f}" y1="{y - ny * h:.1f}" x2="{x + nx * h:.1f}" y2="{y + ny * h:.1f}"/>'
        )
        k += 1
    bars = "\n    ".join(bars)
    # Kaseleri omurga dışında çiz: maske ile ortayı boşalt.
    mid = pts[n // 2]
    return frame(
        f"""  <mask id="cut">
    <rect width="{SIZE}" height="{SIZE}" fill="white"/>
    <circle cx="{mid[0]:.1f}" cy="{mid[1]:.1f}" r="52" fill="black"/>
  </mask>
  <path d="{d}" fill="none" stroke="url(#g)" stroke-width="24" stroke-linecap="round" mask="url(#cut)"/>
  <g stroke="url(#g)" stroke-width="9" stroke-linecap="round">
    {bars}
  </g>"""
    )


def comparison(variants):
    """2x2 kare: üç konsept + dock (64 px) ve menü çubuğu (24 px) boyutlarında okunurluk."""
    w = h = 1200
    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">',
        f'<rect width="{w}" height="{h}" fill="#f4f2ee"/>',
    ]
    cells = [(0, 0), (600, 0), (0, 600)]
    for i, (name, label, svg) in enumerate(variants):
        x, y = cells[i]
        inner = svg.split(">", 1)[1].rsplit("</svg>", 1)[0].replace('id="', f'id="{name}-').replace("url(#", f"url(#{name}-")
        parts.append(f'<svg x="{x + 60}" y="{y + 20}" width="480" height="480" viewBox="0 0 {SIZE} {SIZE}">{inner}</svg>')
        parts.append(
            f'<text x="{x + 300}" y="{y + 545}" font-family="-apple-system, Helvetica" font-size="34" '
            f'font-weight="600" text-anchor="middle" fill="#222">{chr(65 + i)} — {label}</text>'
        )
        # küçük boyutlar: sağ alt hücre
        sy = 660 + i * 170
        parts.append(f'<svg x="700" y="{sy}" width="128" height="128" viewBox="0 0 {SIZE} {SIZE}">{inner}</svg>')
        parts.append(f'<svg x="860" y="{sy + 32}" width="64" height="64" viewBox="0 0 {SIZE} {SIZE}">{inner}</svg>')
        parts.append(f'<svg x="950" y="{sy + 52}" width="24" height="24" viewBox="0 0 {SIZE} {SIZE}">{inner}</svg>')
        parts.append(f'<text x="1010" y="{sy + 76}" font-family="-apple-system, Helvetica" font-size="30" font-weight="600" fill="#222">{chr(65 + i)}</text>')
    parts.append("</svg>")
    return "\n".join(parts)


if __name__ == "__main__":
    variants = [("akis", "Akış", akis()), ("ekolayzer", "Ekolayzer", ekolayzer()), ("dalga", "Dalga", dalga())]
    for name, _, svg in variants:
        with open(os.path.join(OUT, f"{name}.svg"), "w") as f:
            f.write(svg)
    with open(os.path.join(OUT, "karsilastirma.svg"), "w") as f:
        f.write(comparison(variants))
    print("yazıldı:", ", ".join(v[0] for v in variants), "+ karsilastirma")
