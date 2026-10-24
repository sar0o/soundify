"""LoL (Hextech) ikon seti: eski sürümün kabartmalı altın ikonlarını yeni istemcinin diline taşır.

Çalıştır:  python3 -I design/lol/gen_icons.py
Çıktı: design/lol/icons/<ad>.svg (tek ikon karosu) + design/lol/ikonlar.svg (önizleme sayfası)

Glifler 24'lük ızgarada, özgün çizim. Yeni dil: koyu teal karo, ince altın gradyan çerçeve,
düz altın glif, minimum ışık (STIL.md).
"""

import os

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "icons")

GOLD = ["#785a28", "#c89b3c", "#c8aa6e", "#deca7b"]

# (ad, açıklama, svg parçası). `s` = çizgi, `f` = dolgu sınıfı.
GLYPHS = [
    ("home", "Ana sayfa", '<path class="s" d="M3 11 L12 3.5 L21 11 M5.5 9.3 V20.5 H18.5 V9.3 M10 20.5 V15 H14 V20.5"/>'),
    ("search", "Ara", '<circle class="s" cx="10.5" cy="10.5" r="6.5"/><path class="s" d="M15.4 15.4 L21 21"/>'),
    ("library", "Kütüphane", '<path class="s" d="M4.5 4 V20 M9.5 4 V20 M14.2 4.6 L19.4 19.4"/>'),
    ("heart", "Beğen", '<path class="f" d="M12 20.3 C5 15.3 2.5 11.8 2.5 8.4 C2.5 5.6 4.6 3.6 7.2 3.6 C9.1 3.6 10.8 4.7 12 6.5 C13.2 4.7 14.9 3.6 16.8 3.6 C19.4 3.6 21.5 5.6 21.5 8.4 C21.5 11.8 19 15.3 12 20.3 Z"/>'),
    ("queue", "Kuyruk", '<path class="s" d="M3 6 H16 M3 11.5 H16 M3 17 H10"/><path class="f" d="M14 14 V21.5 L20.5 17.75 Z"/>'),
    ("note", "Nota", '<path class="s" d="M8.7 17.5 V5.2 L19.3 3.2 V15.5"/><circle class="f" cx="6.2" cy="17.6" r="2.6"/><circle class="f" cx="16.8" cy="15.6" r="2.6"/>'),
    ("play", "Oynat", '<path class="f" d="M7 4 L20 12 L7 20 Z"/>'),
    ("pause", "Duraklat", '<path class="f" d="M6.5 4.5 H10 V19.5 H6.5 Z M14 4.5 H17.5 V19.5 H14 Z"/>'),
    ("lightning", "DJ geçişi", '<path class="f" d="M13.6 2 L4.8 13.6 H11 L9.6 22 L19.2 9.6 H13 Z"/>'),
    ("pulse", "Görselleştirici", '<path class="s" d="M2 12.5 H6.3 L8.9 5 L13 19.5 L15.6 12.5 H22"/>'),
    ("folder", "Klasör", '<path class="s" d="M3 7 C3 6 3.7 5.3 4.6 5.3 H9.4 L11.4 7.6 H19.4 C20.3 7.6 21 8.3 21 9.2 V17.8 C21 18.7 20.3 19.4 19.4 19.4 H4.6 C3.7 19.4 3 18.7 3 17.8 Z"/>'),
    ("gamepad", "Oyun modu", '<path class="s" d="M7.2 8 H16.8 C19.6 8 21.3 10.4 21.6 13.4 L21.8 16.3 C21.9 18.1 19.8 19 18.6 17.7 L16.4 15.4 H7.6 L5.4 17.7 C4.2 19 2.1 18.1 2.2 16.3 L2.4 13.4 C2.7 10.4 4.4 8 7.2 8 Z M6.2 10.6 V13.8 M4.6 12.2 H7.8"/><circle class="f" cx="16" cy="11.3" r="1.05"/><circle class="f" cx="18" cy="13.4" r="1.05"/>'),
    ("disc", "Albüm", '<circle class="s" cx="12" cy="12" r="9"/><circle class="f" cx="12" cy="12" r="2.4"/><path class="s" d="M12 6.2 A5.8 5.8 0 0 1 17.8 12"/>'),
    ("devices", "Cihazlar", '<path class="s" d="M2.5 5 H16.5 V14.8 H2.5 Z M6.5 19 H12.5 M9.5 14.8 V19 M19 8.8 H21.8 V20 H19 Z"/>'),
    ("radio", "Radyo / istasyon", '<circle class="f" cx="12" cy="12" r="1.9"/><path class="s" d="M8.5 15.5 A5 5 0 0 1 8.5 8.5 M15.5 8.5 A5 5 0 0 1 15.5 15.5 M5.6 18.4 A9 9 0 0 1 5.6 5.6 M18.4 5.6 A9 9 0 0 1 18.4 18.4"/>'),
    ("merge", "Mash (birleştir)", '<path class="s" d="M4.5 3.5 C4.5 9.5 12 9.5 12 14.5 V19 M19.5 3.5 C19.5 9.5 12 9.5 12 14.5"/><path class="f" d="M8.8 18.2 H15.2 L12 22 Z"/>'),
    ("shuffle", "Karıştır", '<path class="s" d="M3 7 H6.8 C10.8 7 12.8 17 16.8 17 H20 M3 17 H6.8 C8.8 17 10 15 11 12.7 M13 11.3 C14 9 15.2 7 16.8 7 H20 M17.8 4.6 L20.4 7 L17.8 9.4 M17.8 14.6 L20.4 17 L17.8 19.4"/>'),
    ("repeat", "Tekrar", '<path class="s" d="M4 11.5 V9.5 C4 7.6 5.5 6 7.4 6 H19.5 M16.8 3.4 L19.5 6 L16.8 8.6 M20 12.5 V14.5 C20 16.4 18.5 18 16.6 18 H4.5 M7.2 20.6 L4.5 18 L7.2 15.4"/>'),
    ("volume", "Ses", '<path class="f" d="M3 9 H7 L12 5 V19 L7 15 H3 Z"/><path class="s" d="M15.3 9.2 A4 4 0 0 1 15.3 14.8 M18.2 6.4 A8 8 0 0 1 18.2 17.6"/>'),
    ("lyrics", "Şarkı sözü", '<path class="s" d="M9 3.5 H15 V12 C15 13.7 13.7 15 12 15 C10.3 15 9 13.7 9 12 Z M5.6 11 C5.6 14.8 8.5 17.8 12 17.8 C15.5 17.8 18.4 14.8 18.4 11 M12 17.8 V21 M8.6 21 H15.4"/>'),
    ("settings", "Ayarlar", None),  # dişler hesapla üretiliyor
    ("plus", "Yeni playlist", '<path class="s" d="M12 4.5 V19.5 M4.5 12 H19.5"/>'),
]


def gear():
    import math

    teeth = []
    for i in range(8):
        a = math.radians(i * 45)
        x1, y1 = 12 + 7.2 * math.cos(a), 12 + 7.2 * math.sin(a)
        x2, y2 = 12 + 9.6 * math.cos(a), 12 + 9.6 * math.sin(a)
        teeth.append(f"M{x1:.2f} {y1:.2f} L{x2:.2f} {y2:.2f}")
    return (
        f'<circle class="s" cx="12" cy="12" r="6.6"/><circle class="s" cx="12" cy="12" r="2.6"/>'
        f'<path class="s" style="stroke-width:2.6" d="{" ".join(teeth)}"/>'
    )


def defs(uid):
    g = GOLD
    return f"""<defs>
    <linearGradient id="{uid}gold" x1="0" y1="1" x2="0" y2="0">
      <stop offset="0" stop-color="{g[0]}"/><stop offset="0.35" stop-color="{g[1]}"/>
      <stop offset="0.7" stop-color="{g[2]}"/><stop offset="1" stop-color="{g[3]}"/>
    </linearGradient>
    <linearGradient id="{uid}glyph" x1="0" y1="1" x2="0" y2="0">
      <stop offset="0" stop-color="#b8945a"/><stop offset="1" stop-color="#f0e6d2"/>
    </linearGradient>
    <linearGradient id="{uid}bg" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#0a323c"/><stop offset="1" stop-color="#091428"/>
    </linearGradient>
    <radialGradient id="{uid}magic" cx="0.5" cy="0.5" r="0.55">
      <stop offset="0" stop-color="#3ef5f4" stop-opacity="0.55"/>
      <stop offset="0.6" stop-color="#0ac8b9" stop-opacity="0.18"/>
      <stop offset="1" stop-color="#0ac8b9" stop-opacity="0"/>
    </radialGradient>
    <filter id="{uid}shadow" x="-20%" y="-20%" width="140%" height="140%">
      <feDropShadow dx="0" dy="0.8" stdDeviation="0.6" flood-color="#000" flood-opacity="0.7"/>
    </filter>
  </defs>"""


def tile(name, body, state="normal", shape="square", uid=None):
    """64x64 karo. state: normal | hover | active | disabled. shape: square | circle."""
    uid = uid or f"{name}-{state}-{shape}-"
    glyph_fill = f"url(#{uid}glyph)" if state != "active" else "#f0e6d2"
    if state == "hover":
        glyph_fill = "#deca7b"
    style = (
        f".{uid}s{{fill:none;stroke:{glyph_fill};stroke-width:1.9;stroke-linecap:round;stroke-linejoin:round}}"
        f".{uid}f{{fill:{glyph_fill}}}"
    )
    opacity = ' opacity="0.35"' if state == "disabled" else ""
    if shape == "circle":
        frame = (
            f'<circle cx="32" cy="32" r="29" fill="url(#{uid}bg)" stroke="url(#{uid}gold)" stroke-width="2.4"/>'
            f'<circle cx="32" cy="32" r="25.6" fill="none" stroke="#0a323c" stroke-width="1"/>'
        )
    else:
        frame = (
            f'<rect x="3" y="3" width="58" height="58" fill="url(#{uid}bg)" stroke="url(#{uid}gold)" stroke-width="2.2"/>'
            f'<rect x="6.5" y="6.5" width="51" height="51" fill="none" stroke="#0a323c" stroke-width="1"/>'
        )
    magic = f'<rect x="4" y="4" width="56" height="56" fill="url(#{uid}magic)"/>' if state == "active" else ""
    if shape == "circle" and state == "active":
        magic = f'<circle cx="32" cy="32" r="27" fill="url(#{uid}magic)"/>'
    return f"""<g{opacity}>
  {defs(uid)}
  <style>{style}</style>
  {frame}
  {magic}
  <g transform="translate(17 17) scale(1.25)" filter="url(#{uid}shadow)">{body.replace('class="s"', f'class="{uid}s"').replace('class="f"', f'class="{uid}f"')}</g>
</g>"""


def standalone(name, body):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="64" height="64">{tile(name, body)}</svg>\n'


def primary_button(x, y, w, h, label):
    """Birincil düğme: teal çerçeveli, sağ ucu ok gibi sivrilen (istemcideki PLAY/CONFIRM dili)."""
    tip = h * 0.5
    path = f"M{x} {y} H{x + w - tip} L{x + w} {y + h / 2} L{x + w - tip} {y + h} H{x} Z"
    inner = f"M{x + 4} {y + 4} H{x + w - tip - 2} L{x + w - 5} {y + h / 2} L{x + w - tip - 2} {y + h - 4} H{x + 4} Z"
    return f"""<path d="{path}" fill="#010a13" stroke="url(#pgold)" stroke-width="2"/>
  <path d="{inner}" fill="url(#pteal)" stroke="#0ac8b9" stroke-width="1.6"/>
  <text x="{x + (w - tip) / 2 + 6}" y="{y + h / 2 + 6}" text-anchor="middle" font-family="Optima, Marcellus, Georgia, serif" font-weight="700" font-size="17" letter-spacing="2" fill="#f0e6d2">{label}</text>"""


def secondary_button(x, y, w, h, label):
    return f"""<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="#1e2328" stroke="url(#pgold)" stroke-width="2"/>
  <text x="{x + w / 2}" y="{y + h / 2 + 5}" text-anchor="middle" font-family="Optima, Marcellus, Georgia, serif" font-weight="700" font-size="14" letter-spacing="1.6" fill="#cdbe91">{label}</text>"""


def casing(x, y, w, h):
    """Pencere kasası: sol üst köşede içbükey çeyrek daire çentik, sağ üstte daire kapatma."""
    r = 12
    d = f"M{x + r} {y} H{x + w} V{y + h} H{x} V{y + r} A{r} {r} 0 0 0 {x + r} {y} Z"
    cx, cy = x + w, y
    return f"""<path d="{d}" fill="#010a13" stroke="url(#pgold)" stroke-width="2"/>
  <path d="M{x + r + 5} {y + 5} H{x + w - 5} V{y + h - 5} H{x + 5} V{y + r + 5}" fill="none" stroke="#0a323c" stroke-width="1"/>
  <circle cx="{cx}" cy="{cy}" r="13" fill="#010a13" stroke="url(#pgold)" stroke-width="2"/>
  <path d="M{cx - 4.5} {cy - 4.5} L{cx + 4.5} {cy + 4.5} M{cx + 4.5} {cy - 4.5} L{cx - 4.5} {cy + 4.5}" stroke="#c8aa6e" stroke-width="2" stroke-linecap="round"/>"""


def sheet(glyphs):
    cols = 10
    cell = 92
    w = h = 1100  # kare: önizleyiciler kare kırpıyor
    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">',
        f"""<defs>
    <linearGradient id="pgold" x1="0" y1="1" x2="0" y2="0">
      <stop offset="0" stop-color="{GOLD[0]}"/><stop offset="0.35" stop-color="{GOLD[1]}"/>
      <stop offset="0.7" stop-color="{GOLD[2]}"/><stop offset="1" stop-color="{GOLD[3]}"/>
    </linearGradient>
    <linearGradient id="pteal" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#0a5b66"/><stop offset="1" stop-color="#0a323c"/>
    </linearGradient>
  </defs>""",
        f'<rect width="{w}" height="{h}" fill="#010a13"/>',
        '<text x="60" y="58" font-family="Optima, Marcellus, Georgia, serif" font-size="26" font-weight="700" letter-spacing="3" fill="#f0e6d2">SOUNDIFY · HEXTECH İKON SETİ</text>',
        '<text x="60" y="86" font-family="Avenir Next, Helvetica" font-size="14" fill="#a09b8c">Eski sürümün mavi zeminli kabartma ikonları yeni istemcinin diline taşındı: koyu teal karo, ince altın çerçeve, düz glif.</text>',
    ]
    for i, (name, label, body) in enumerate(glyphs):
        r, c = divmod(i, cols)
        x, y = 60 + c * cell, 120 + r * 120
        parts.append(f'<svg x="{x}" y="{y}" width="64" height="64" viewBox="0 0 64 64">{tile(name, body)}</svg>')
        parts.append(
            f'<text x="{x + 32}" y="{y + 86}" text-anchor="middle" font-family="Avenir Next, Helvetica" font-size="11.5" fill="#a09b8c">{label}</text>'
        )

    # Durumlar
    y0 = 520
    parts.append(f'<text x="60" y="{y0}" font-family="Optima, Marcellus, Georgia, serif" font-size="16" font-weight="700" letter-spacing="2" fill="#c8aa6e">DURUMLAR</text>')
    lookup = {g[0]: g[2] for g in glyphs}
    for j, st in enumerate(["normal", "hover", "active", "disabled"]):
        x = 60 + j * cell
        parts.append(f'<svg x="{x}" y="{y0 + 20}" width="64" height="64" viewBox="0 0 64 64">{tile("heart", lookup["heart"], st)}</svg>')
        parts.append(f'<text x="{x + 32}" y="{y0 + 106}" text-anchor="middle" font-family="Avenir Next, Helvetica" font-size="11.5" fill="#a09b8c">{st}</text>')
    # Daire düğmeler (oynatıcı)
    parts.append(f'<text x="470" y="{y0}" font-family="Optima, Marcellus, Georgia, serif" font-size="16" font-weight="700" letter-spacing="2" fill="#c8aa6e">OYNATICI (DAİRE)</text>')
    for j, (nm, st) in enumerate([("shuffle", "normal"), ("play", "active"), ("pause", "normal"), ("repeat", "hover")]):
        x = 470 + j * cell
        parts.append(f'<svg x="{x}" y="{y0 + 20}" width="64" height="64" viewBox="0 0 64 64">{tile(nm, lookup[nm], st, "circle")}</svg>')
    # Gerçek boyut
    parts.append(f'<text x="850" y="{y0}" font-family="Optima, Marcellus, Georgia, serif" font-size="16" font-weight="700" letter-spacing="2" fill="#c8aa6e">GERÇEK BOYUT (28 px)</text>')
    for j, nm in enumerate(["home", "search", "library", "queue", "lyrics", "settings"]):
        x = 850 + j * 34
        parts.append(f'<svg x="{x}" y="{y0 + 38}" width="28" height="28" viewBox="0 0 64 64">{tile(nm, lookup[nm], uid=f"{nm}-small-")}</svg>')

    # Düğmeler + kasa
    y1 = 720
    parts.append(f'<text x="60" y="{y1}" font-family="Optima, Marcellus, Georgia, serif" font-size="16" font-weight="700" letter-spacing="2" fill="#c8aa6e">DÜĞMELER</text>')
    parts.append(primary_button(60, y1 + 24, 230, 52, "ÇAL"))
    parts.append(secondary_button(320, y1 + 30, 200, 42, "KUYRUĞA EKLE"))
    parts.append(secondary_button(540, y1 + 30, 170, 42, "MASHLE"))
    parts.append(f'<text x="60" y="{y1 + 140}" font-family="Optima, Marcellus, Georgia, serif" font-size="16" font-weight="700" letter-spacing="2" fill="#c8aa6e">KASA (PENCERE / KART)</text>')
    parts.append(casing(60, y1 + 170, 420, 150))
    parts.append(
        f'<text x="90" y="{y1 + 220}" font-family="Optima, Marcellus, Georgia, serif" font-size="20" font-weight="700" letter-spacing="2.5" fill="#f0e6d2">ŞİMDİ ÇALIYOR</text>'
        f'<text x="90" y="{y1 + 248}" font-family="Avenir Next, Helvetica" font-size="14" fill="#a09b8c">Kasa köşesindeki içbükey çentik ve daire kapatma düğmesi</text>'
        f'<rect x="90" y="{y1 + 272}" width="360" height="4" fill="#1e2328"/><rect x="90" y="{y1 + 272}" width="150" height="4" fill="#0ac8b9"/>'
        f'<circle cx="240" cy="{y1 + 274}" r="6" fill="#3ef5f4" opacity="0.35"/><circle cx="240" cy="{y1 + 274}" r="3" fill="#f0e6d2"/>'
    )
    # Palet
    parts.append(f'<text x="560" y="{y1 + 140}" font-family="Optima, Marcellus, Georgia, serif" font-size="16" font-weight="700" letter-spacing="2" fill="#c8aa6e">PALET</text>')
    palette = [("#010a13", "bg-0"), ("#091428", "bg-1"), ("#0a323c", "bg-2"), ("#785a28", "gold-1"), ("#c89b3c", "gold-2"),
               ("#c8aa6e", "gold-3"), ("#deca7b", "gold-4"), ("#f0e6d2", "gold-text"), ("#0ac8b9", "teal"), ("#3ef5f4", "magic")]
    for k, (hexv, nm) in enumerate(palette):
        r, c = divmod(k, 5)
        x, y = 560 + c * 96, y1 + 165 + r * 82
        parts.append(f'<rect x="{x}" y="{y}" width="84" height="44" fill="{hexv}" stroke="#1e2328"/>')
        parts.append(f'<text x="{x}" y="{y + 60}" font-family="Avenir Next, Helvetica" font-size="11" fill="#a09b8c">{nm} {hexv}</text>')
    parts.append("</svg>")
    return "\n".join(parts)


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    glyphs = [(n, l, b if b is not None else gear()) for n, l, b in GLYPHS]
    for name, _, body in glyphs:
        with open(os.path.join(OUT, f"{name}.svg"), "w") as f:
            f.write(standalone(name, body))
    with open(os.path.join(HERE, "ikonlar.svg"), "w") as f:
        f.write(sheet(glyphs))
    print(f"{len(glyphs)} ikon + ikonlar.svg yazıldı")
