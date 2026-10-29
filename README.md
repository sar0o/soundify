# Soundify

Spotify (Premium) ve SoundCloud'u tek pencerede, tek kuyrukta çalan native istemci. Rust + egui (glow), Electron yok.

- **Spotify:** librespot ile doğrudan çalma; kütüphane, arama ve meta veri librespot'un kendi kanalından (spclient). Web API kullanılmıyor (librespot'un client_id'si orada sürekli 429 alıyor).
- **SoundCloud:** api-v2 + HLS (fMP4/AAC) akışı indirilip symphonia ile çözülüyor. Hayran yüklemelerinde asıl sanatçı başlıktan çıkarılır ("Young Thug - Stunna (prod. X) [Unreleased]" → Young Thug · Stunna) ve kütüphanedeki Spotify sanatçısına bağlanır; yükleyen hesap parça menüsünde ayrıca durur (`src/attribution.rs`).
- **Spotify Connect:** Soundify hesapta "Soundify" adlı bir Connect cihazı olur. Telefondaki Spotify onu görür, çalmayı ona aktarır, çalanı görür ve yönetir; Soundify'da başlatılan Spotify listeleri de Connect üzerinden çalar (Ayarlar → "Çalanı telefonda göster"). Hesaptaki diğer cihazlar (telefon, hoparlör, TV) çıkış menüsünde: çalma oraya aktarılır, orada çalan oynatıcıda görünür ve buradan yönetilir (`src/connect.rs`, `src/engine/remote.rs`).
- **Ses çıkışı:** "Sistemle aynı" seçiliyken kulaklık, Bluetooth ya da AirPlay hoparlör bağlanınca ses kendiliğinden ona geçer; seçili aygıt ayrılınca varsayılana düşer, geri gelince ona döner.
- **Bellek:** motor ~20–45 MB; pencereyle physical footprint ~120 MB (bunun ~65 MB'ı macOS'un retina pencere tamponları).

Kişisel kullanım içindir. İki servisin de resmi olmayan istemci kullanımını yasakladığını unutma; ses indirilip saklanmaz.

## Çalıştır

```bash
cargo run --release
```

Mac'te gerçek bir uygulama olarak (`target/release/Soundify.app`, ikonlu):

```bash
./scripts/bundle-macos.sh
```

Windows ve macOS derlemeleri her push'ta GitHub Actions'ta üretilir (Actions → çalıştırma → Artifacts).

İlk açılışta tarayıcıda Spotify girişi açılır; refresh token ayar dizinine (macOS: `~/Library/Application Support/soundify/`, Windows: `%APPDATA%\soundify\`) `0600` izniyle kaydedilir.
SoundCloud token'ı ayar dizinindeki `soundcloud.json` (`{"token": "2-…"}`) içinden, yoksa sc-likes-bot'un ayarından okunur.

## Kullanım

- Çift tık: listeden çal (kuyruk o liste olur) · Sağ tık: sıradaki olarak çal / kuyruğa ekle
- Boşluk: oynat/duraklat · Üstteki arama iki serviste birden arar, sonuçları harmanlar

## Temalar

Ayar dizinindeki `themes/*.json` — eksik alanlar varsayılandan gelir:

```json
{ "name": "Mor", "bg": "#120f1a", "panel": "#181322", "surface": "#2a2140", "text": "#efe9ff", "subtext": "#a69bc2", "accent": "#a970ff" }
```

## Test

```bash
cargo test --lib
```

```bash
cargo run --release --bin e2e
```

`e2e` gerçek hesaplarla Spotify → SoundCloud → Spotify geçişini, seek'i, duraklatmayı, birleşik aramayı ve Spotify Connect'i (cihaz kaydı, Connect'te çalma ve denetimler, yerele dönüş) kısık seste doğrular.

## Tasarım

- `design/refs/`: tema referansları (5 örnek tasarım, `lol/`, `logo/`).
- `design/logo/gen_final.py`: logo ("Akış" S). İkonları yeniden üretmek için `./scripts/make-icons.sh` (gerekli: `cargo install resvg`).
- `design/lol/`: Hextech (LoL) teması stil rehberi (`STIL.md`) ve ikon seti (`gen_icons.py`, önizleme `ikonlar.png`).
