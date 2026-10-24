# LoL (Hextech) teması — stil rehberi

Kaynak: `design/refs/lol/`. Bu rehber, Faz 6'da tema motoruna eklenecek `Hextech` malzemesinin sözleşmesi. İkon seti `gen_icons.py` ile üretiliyor; önizleme `ikonlar.png`.

Riot'un varlıkları gömülmez. Beaufort/Spiegel fontları, logolar ve ekran görüntüleri dağıtılmaz; tarz çizimle yeniden üretilir.

## İlkeler (referanstaki tasarım sisteminden)

- **Az, daha çok:** tek malzeme altın, tek zemin koyu teal. Altın sadece ayırmak ve vurgulamak için kullanılır, dolgu olarak değil.
- **Altın ince ve cilalı:** dar plakalar, dikey hafif gradyan, minimum ışık. Kabartma (emboss) ve parlak mavi zemin eski sürüme ait; kullanılmaz.
- **Şekiller:** mükemmel daire + kare/dikdörtgen; birleşim, çıkarma, kesişim. Pencere/kart köşelerinde içbükey çeyrek daire çentik.
- **Büyü (teal parıltı):** seyrek. İşlev bildirirken (oynatılıyor, eşleşme bulundu) animasyonlu; atmosfer için durağan ve düşük opaklıkta.

## Renkler

| Belirteç | Hex | Kullanım |
|---|---|---|
| `bg-0` | `#010a13` | pencere zemini |
| `bg-1` | `#091428` | paneller |
| `bg-2` | `#0a1428` → `#0a323c` | kart/ikon zemini (dikey gradyan) |
| `line` | `#1e2328` | ayırıcı çizgiler |
| `gold-1` … `gold-4` | `#785a28` `#c89b3c` `#c8aa6e` `#deca7b` | altın gradyanı (alttan üste) |
| `gold-text` | `#f0e6d2` | başlıklar |
| `text` | `#a09b8c` | gövde metni |
| `teal` | `#0ac8b9` | birincil eylem çerçevesi |
| `magic` | `#3ef5f4` | parıltı merkezi (seyrek) |
| `blue` | `#0397ab` | bağlantılar, "oyunda" durumu |
| `danger` | `#c91d1d` | hata / yenilgi |

Kaynak servis rozetleri bu temada da korunur ama doygunluğu düşürülür: Spotify `#4fbf86`, SoundCloud `#d9823b`.

## Tipografi

- **Başlık:** Beaufort'a en yakın açık lisanslı font, **Marcellus** (OFL). BÜYÜK HARF, harf aralığı +%8, `gold-text`, hafif koyu gölge.
- **Gövde:** Spiegel yerine **Inter** (OFL).
- **Sayılar:** süre ve sayaçlar `gold-4`; okunurluk için parlak.

## Bileşenler

| Bileşen | Tarif | Referans |
|---|---|---|
| Birincil düğme ("ÇAL") | Koyu zemin, `teal` 2 px çerçeve, sağ ucu ok gibi sivrilen; üzerine gelince iç parıltı | istemci-oyun-modlari, PLAY/CONFIRM |
| İkincil düğme | Dikdörtgen, `gold-3` 1.5 px çerçeve, BÜYÜK HARF metin; basılıyken dolgu `gold-1` %25 | istemci-kulupler "CREATE CLUB" |
| İkon karosu | Kare; altın gradyan çerçeve + 1 px koyu boşluk + soluk teal iç çizgi; glif düz altın | tasarim-butonlar, eski-ikon-seti (yeniden çizildi) |
| Daire düğme | Altın halka + koyu teal iç; oynat/duraklat için | tasarim-butonlar "Champion Stats" |
| Pencere/kart kasası | İnce altın çerçeve, sol üst köşe içbükey çentik, kapatma düğmesi sağ üstte daire | tasarim-kasa |
| Kapak çerçevesi | Daima dairesel; altta iki küçük daire "soket" (ör. Spotify/SoundCloud rozeti) | tasarim-malzeme |
| Oynatıcı | Alt şerit; ilerleme çubuğu ince teal, oynatılan kısım `magic` parıltılı; "Match Found" halkası tam ekran oynatıcıya ilham | istemci-mac-bulundu |

## İkon durumları

- **normal:** altın glif, koyu zemin.
- **üzerinde:** glif `gold-4`, çerçeve parlaklığı +%15.
- **aktif:** zemin teal parıltı, glif `#f0e6d2`.
- **pasif:** glif ve çerçeve %35 opak.
