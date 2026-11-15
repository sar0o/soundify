# assets/plak.png üreteci: üstten, 33'lük siyah plak (2048×2048, köşeler saydam).
#
# Eski plak.png 768 px'lik, JPEG artefaktlı, kaynağı belirsiz bir web görseliydi; büyük
# oynatıcıda ~1075 px'e gerilip pikselleniyordu. Bu dosya plağı prosedürel çizer: lisans
# bizim, çözünürlük istenen kadar. Görsel kurallar gerçek plaktan:
# - mikro oluklar eş merkezli; parça aralarında daha açık ayırıcı halkalar,
# - kenarda pah (ışık yakalar), olukların bittiği yerde "ölü balmumu" (düz) bölge,
# - ışık üstten-soldan: oluk sırtlarında iki loblu yıldız parıltısı (anizotropik),
# - ortada etiket alanı (uygulama üstüne dönen kapağı çizer).
#
# Çalıştır: python3 design/plak/gen.py  →  assets/plak.png
import math
import os
import random
import zlib

from PIL import Image, ImageFilter

W = 2048
R = W * 0.48  # vinyl.rs çizimde yarıçapı genişliğin 0.48'i sayar
CX = CY = W / 2.0
LIGHT = -2.30  # ışığın açısı (rad): üst-sol

random.seed(33)

# --- radyal profil: çeyrek piksel çözünürlükte arama tabloları ---
STEPS = int(R * 4) + 8
base_t = [0.0] * STEPS   # taban parlaklık (0..255)
groove_t = [0.0] * STEPS # mikro oluk katkısı (parıltıyla çarpılır)
sheen_t = [0.0] * STEPS  # parıltının bu yarıçaptaki ağırlığı (0..1)

# Parça ayırıcı halkalar (rn) ve rastgele oluk yoğunluğu çeşitlemesi.
SEPS = [0.555, 0.635, 0.715, 0.800, 0.885]
band_amp = [0.75 + 0.5 * random.random() for _ in range(220)]

def smooth(a, b, x):
    if x <= a:
        return 0.0
    if x >= b:
        return 1.0
    t = (x - a) / (b - a)
    return t * t * (3 - 2 * t)

for i in range(STEPS):
    rn = (i / 4.0) / R  # 0..1+ normalleştirilmiş yarıçap
    if rn >= 1.0:
        continue
    if rn > 0.985:  # kenar pahı: ışık yakalayan ince açık halka
        base_t[i] = 38 + 30 * smooth(0.985, 0.998, rn)
        sheen_t[i] = 0.25
    elif rn > 0.957:  # giriş boşluğu (lead-in): oluksuz, koyu
        base_t[i] = 27.0
        sheen_t[i] = 0.45
    elif rn > 0.47:  # oluklu alan
        base_t[i] = 30.0
        # Mikro oluklar: ~0.9 px aralıklı; genlik banda göre değişir (tekdüze cızırtı olmasın).
        band = int((rn - 0.47) / (0.957 - 0.47) * len(band_amp))
        amp = band_amp[min(band, len(band_amp) - 1)]
        groove_t[i] = math.sin(rn * R * math.tau / 3.6) * 4.2 * amp
        # Parça ayırıcılar: biraz daha açık, yumuşak tepeli ince halkalar.
        for s in SEPS:
            d = abs(rn - s)
            if d < 0.0065:
                k = 1.0 - smooth(0.0, 0.0065, d)
                base_t[i] += 11.0 * k
                groove_t[i] *= 1.0 - 0.6 * k
        sheen_t[i] = smooth(0.47, 0.54, rn) * (1.0 - 0.55 * smooth(0.90, 0.957, rn))
    elif rn > 0.372:  # ölü balmumu: düz, mat
        base_t[i] = 26.0 + 1.6 * math.sin(rn * R * math.tau / 9.0)
        sheen_t[i] = 0.10
    else:  # etiket alanı (uygulama üstüne kapağı çizer); kenarında ince kabarık halka
        base_t[i] = 32.0
        d = 0.372 - rn
        if d < 0.008:
            base_t[i] = 32.0 + 16.0 * (1.0 - smooth(0.0, 0.008, d))
        sheen_t[i] = 0.04

# --- açısal parıltı: iki loblu yıldız + zayıf ikincil çift ---
ANG = 4096
sheen_a = [0.0] * ANG
for i in range(ANG):
    th = i / ANG * math.tau - math.pi
    v = 0.0
    for center, amp, sig in ((LIGHT, 1.0, 0.38), (LIGHT + math.pi, 0.85, 0.42), (LIGHT + math.pi / 2, 0.30, 0.22), (LIGHT - math.pi / 2, 0.30, 0.22)):
        d = (th - center + math.pi) % math.tau - math.pi
        v += amp * math.exp(-(d * d) / (2 * sig * sig))
    sheen_a[i] = v

# --- piksel döngüsü ---
buf = bytearray(W * W * 4)
inv_tau = ANG / math.tau
for y in range(W):
    dy = y + 0.5 - CY
    row = y * W * 4
    for x in range(W):
        dx = x + 0.5 - CX
        r = math.sqrt(dx * dx + dy * dy)
        if r >= R:
            continue
        i4 = int(r * 4.0)
        th = math.atan2(dy, dx)
        sa = sheen_a[int((th + math.pi) * inv_tau) % ANG]
        s = sa * sheen_t[i4]
        # Oluk sırtları parıltıda yanar: oluk katkısı parıltıyla büyür, taban az aydınlanır.
        v = base_t[i4] + groove_t[i4] * (1.0 + 8.0 * s) + 92.0 * s
        # Hafif tanecik.
        v += (zlib.crc32((x * 7919 + y * 104729).to_bytes(8, "little")) & 7) - 3.5
        if v < 6.0:
            v = 6.0
        elif v > 235.0:
            v = 235.0
        a = 255
        edge = R - r
        if edge < 2.0:  # kenar yumuşatma
            a = int(255 * edge / 2.0)
        o = row + x * 4
        vi = int(v)
        buf[o] = vi
        buf[o + 1] = vi
        # Parıltı hafif soğuk (gerçek plakta yansıma mavimsi süzülür).
        bb = vi + int(5.0 * s)
        buf[o + 2] = bb if bb < 255 else 255
        buf[o + 3] = a

img = Image.frombytes("RGBA", (W, W), bytes(buf))
# Mikro olukların moiresini kırmak için çok hafif bulanıklık.
rgb = img.convert("RGB").filter(ImageFilter.GaussianBlur(0.3))
img = Image.merge("RGBA", (*rgb.split(), img.split()[3]))
out = os.path.join(os.path.dirname(__file__), "..", "..", "assets", "plak.png")
img.save(out, optimize=True)
print("yazıldı:", os.path.abspath(out), img.size)
