<p align="center">
  <img src="docs/baslik.svg" alt="Soundify" width="100%">
</p>

<p align="center">
  <a href="https://github.com/sar0o/soundify-releases/releases/latest"><img alt="Son sürüm" src="https://img.shields.io/github/v/release/sar0o/soundify-releases?style=flat-square&label=s%C3%BCr%C3%BCm&color=1ed760"></a>
  <img alt="macOS" src="https://img.shields.io/badge/macOS-Apple%20Silicon-111?style=flat-square&logo=apple">
  <img alt="Windows" src="https://img.shields.io/badge/Windows-10%20%2F%2011-111?style=flat-square&logo=windows">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-egui%20%C2%B7%20glow-111?style=flat-square&logo=rust">
  <img alt="RAM" src="https://img.shields.io/badge/RAM-~200%E2%80%93250%20MB-111?style=flat-square">
</p>

<p align="center"><b>Spotify (Premium) ve SoundCloud'u tek pencerede, tek kuyrukta çalan native istemci.</b><br>
Electron yok, tarayıcı yok: Rust + egui, açılışı anında, belleği küçük.</p>

<p align="center">
  <img src="docs/ekran/ana-sayfa.png" alt="Ana sayfa" width="49%">
  <img src="docs/ekran/buyuk-oynatici.png" alt="Büyük oynatıcı" width="49%">
</p>

---

## Öne çıkanlar

<table>
<tr>
<td width="50%" valign="top">

### İki servis, tek kuyruk
Spotify ve SoundCloud parçaları aynı listede, aynı kuyrukta; aralarında **geçiş (crossfade)** bile var. Beğeniler, playlist'ler, albümler, sanatçılar, radyolar ve **podcast'ler** tek kütüphanede. SoundCloud'daki hayran yüklemelerinin asıl sanatçısı başlıktan çıkarılır.

</td>
<td width="50%" valign="top">

### Spotify Connect
Soundify hesabında bir Connect cihazı olur: telefondaki Spotify onu görür, çalmayı aktarır, yönetir. Hoparlör ve TV'ler çıkış menüsünde. Bağlantı koparsa kendiliğinden yeniden kurulur, çalma yerelde sürer.

</td>
</tr>
<tr>
<td valign="top">

### Apple Music tarzı sözler
Söylenen her kelime aydınlanıp hafifçe yükselir, uzaktaki satırlar bulanıklaşır; **coşku modunda** vuruşlarla ışık, kıvılcım ve parlayan sözler. Spotify'ın hece eşitlemesi, LRCLIB, NetEase (kelime zamanlı) ve Genius. SoundCloud başlıklarındaki süslü harfler, yazım farkları ve başa yazılmış sanatçı adları eşleşmeyi bozmaz; hızlandırılmış sürümlerde zamanlama ölçeklenir.

</td>
<td valign="top">

### Mat cam ve zeminler
Oynatıcı çubuğu gerçek GPU bulanıklığıyla **mat cam**: kenarda mercek kırılması ve üstten ışık (ya da klasik düz görünüm). Büyük oynatıcıda zemin: bulanık ya da pikselli kapak, sanatçı fotoğraflarından slayt, akışkan mermer, kutup ışıkları, renk ağı, dalgalar, yıldızlar.

</td>
</tr>
<tr>
<td valign="top">

### Ayrıntılı istatistikler
Hafta, ay, yıl ya da tümü: süre, seriler, keşifler, alışkanlıkların (oturumlar, atlananlar, gece payı) ve gün × saat haftalık ritim. Sanatçıya göre süzülür, her dinleme tek tek listelenir. Spotify'dan indirilen eski geçmiş içe aktarılır ("Hesap verileri" paketi yalnız son 1 yıldır; uygulama bunu söyleyip genişletilmişini istemeye yönlendirir). Parça menüsünde "N kez dinledin".

</td>
<td valign="top">

### Her şey senin elinde
Koyu / açık tema, Türkçe / English, arayüz ölçeği, ekolayzer, uyku zamanlayıcısı, **bellek profilleri** (Hafif · Dengeli · Tam), "bunu önerme" ve "bu sanatçı çalınmasın", playlist'i CSV'ye aktar, otomatik güncelleme.

</td>
</tr>
<tr>
<td valign="top">

### Kayıpsız yerel dosyalar
Müzik klasörünü ekle: FLAC, ALAC, WAV ve AIFF dosyaları dokunulmadan çalar (oynatıcıda altın "KAYIPSIZ · FLAC · 24 bit · 96 kHz"). Etiketler ve gömülü kapaklar okunur; sözler de gelir.

</td>
<td valign="top">

### Mini oynatıcı ve sürprizler
Pencere büyüdükçe denetimleri artan mini oynatıcı; **Hextech** (League of Legends) görünümü. Bazı sanatçılara özel dokunuşlar ve gizli bir oyun (↑↑↓↓←→←→BA).

</td>
</tr>
</table>

<p align="center">
  <img src="docs/ekran/playlist.png" alt="Playlist" width="49%">
  <img src="docs/ekran/acik-tema.png" alt="Açık tema" width="49%">
</p>

## Kurulum

1. Kur:
   - **macOS (Apple Silicon):** `brew install --cask sar0o/soundify/soundify`. Homebrew yoksa [son sürümden](https://github.com/sar0o/soundify-releases/releases/latest) `Soundify-macos.zip` indir, `Soundify.app`'i Uygulamalar'a taşı; imzasız olduğu için ilk açılışta Sistem Ayarları → Gizlilik ve Güvenlik → "Yine de aç" gerekir (Homebrew'da gerekmez, cask karantina etiketini siler).
   - **Windows:** [Son sürümden](https://github.com/sar0o/soundify-releases/releases/latest) `Soundify-Kurulum-<sürüm>.exe`. Yönetici izni istemez.
   - **Sesten söz isteyenler:** aynı sayfadan `Soundify-SestenSoz-Windows-<sürüm>.exe` ya da `Soundify-SestenSoz-Mac.zip` (sözü olmayan SoundCloud parçalarının sözünü sesten yazar; ilk kullanımda modeli indirir). Varsayılan sürümde bu özellik yok. İmzasız olduğu için ilk açılışta SmartScreen "Ek bilgi → Yine de çalıştır" der.
2. İlk açılışta kurulum ekranı hesapları adım adım bağlar:
   - **Spotify (Premium):** tarayıcıda Spotify'ın kendi izin sayfası açılır. Şifren Soundify'a hiç gelmez.
   - **SoundCloud:** "Komutu kopyala"ya bas, soundcloud.com'da F12 → Konsol'a yapıştır. Soundify panodaki oturumu tanıyıp kendisi bağlanır.

**Güncellemeler kendiliğinden gelir.** Yeni sürüm çıkınca üst çubukta "Güncelle" belirir. Tek tıkla indirilir, SHA-256 ile doğrulanır, kurulur ve yeniden açılır.

## Mimari

```mermaid
flowchart LR
  UI["Arayüz (egui · glow)<br/>sayfalar · kit · mat cam"] -- Cmd --> E["Motor (tokio)"]
  E -- durum --> UI
  E --> S["librespot<br/>Spotify oturumu + Connect"]
  E --> SC["SoundCloud api-v2<br/>HLS (AAC)"]
  E --> L["Sözler<br/>Spotify · LRCLIB · NetEase · Genius"]
  E --> DB[("SQLite<br/>geçmiş · ayarlar")]
  S & SC --> A["Ortak ses hattı<br/>crossfade · EQ · çıkış aygıtı"]
```

<details>
<summary><b>Geliştirme</b></summary>

```bash
cargo run --release
```

```bash
cargo test --lib
```

- Mac paketi: `./scripts/bundle-macos.sh` (`target/release/Soundify.app`).
- Windows paketi: Mac'ten çapraz derleme ile `./scripts/package-windows.sh`. Gerekenler: `rustup target add x86_64-pc-windows-gnu`, `brew install mingw-w64 makensis`.
- Sürüm yayınlama:
  1. `Cargo.toml`'da sürümü artır.
  2. `v<sürüm>` etiketini push et.
  3. CI bitince `./scripts/release.sh` çalıştır. Kurulum dosyaları herkese açık `sar0o/soundify-releases`'e gider; kurulu uygulamalar oradan güncellenir. Betik ayrıca `sar0o/homebrew-soundify` deposundaki Homebrew cask'ini yeni sürüme çeker.
- CI her push'ta macOS ve Windows'ta derler ve testleri koşar. Windows'ta uygulamayı yazılım OpenGL'iyle açıp sayfaların koyu/açık, iki ölçekte ekran görüntülerini alır (Actions → `windows-screens`).
- Arayüz testleri (`src/ui/tests.rs`) gerçek uygulamayı başsız açar. Bir test her sayfayı üç pencere boyunda, iki ölçekte, iki temada çizer ve üst üste binen yazı arar.
- Uçtan uca deneme (`cargo run --release --bin e2e`) gerçek hesaplarla Spotify ↔ SoundCloud geçişini, Connect'i ve aramayı kısık seste dener.
- Günlük dosyası: terminalden açılmadıysa ayar dizinindeki `soundify.log`.
  - macOS: `~/Library/Application Support/soundify/`
  - Windows: `%APPDATA%\soundify\`

</details>

<details>
<summary><b>Sınırlar (dürüstçe)</b></summary>

- **Kayıpsız Spotify yok.** Spotify FLAC'ı yalnız kendi uygulamalarına, kopya korumalı veriyor; bağımsız istemciler o dosyaları hiç görmüyor. En yüksek kalite 320 kbps. Kayıpsız dinleme yerel dosyalarla.
- **Canvas (döngü videoları) yok.** Spotify bu istemciye Canvas vermiyor.
- **Kişisel kullanım içindir.** İki servis de resmi olmayan istemcileri yasaklıyor. Ses indirilip saklanmaz.

</details>

<details>
<summary><b>Lisans ve kod imzalama ilkesi</b></summary>

Soundify **GPL-3.0-or-later** ile açık kaynak ([LICENSE](LICENSE)): kaynağı alabilir, değiştirebilir,
dağıtabilirsin; dağıttığın sürümün kaynağını da aynı lisansla açman gerekir.

Üçüncü taraf kodlar kendi lisanslarıyla gelir: `vendor/librespot-core` ve `vendor/sysinfo` MIT,
`vendor/winit` Apache-2.0, `vendor/whisper-rs-sys` Unlicense. Yazı tipleri `assets/fonts` altında
lisans dosyalarıyla birlikte (Inter, Marcellus, Noto Emoji → OFL; Phosphor → MIT). Uygulamanın
içinde Ayarlar → Hakkında → "Lisanslar ve teşekkürler" hepsini listeler.

**Kod imzalama ilkesi.** Kurulum dosyaları yalnız herkese açık
[sar0o/soundify-releases](https://github.com/sar0o/soundify-releases/releases) deposundaki
Release'lerden dağıtılır ve bu depodaki kaynaktan üretilir. Her sürümde bir `SHA256SUMS.txt` ile
onun Ed25519 imzası (`SHA256SUMS.txt.sig`) bulunur; uygulama kendini güncellerken indirdiği dosyayı
önce özete, sonra imzaya karşı denetler, tutmazsa kurmaz (`src/update.rs`). İmzalama anahtarı yalnız
sürümü çıkaran geliştiricidedir, depoda bulunmaz. Her sürüm elle onaylanarak çıkar.

Windows kurulum dosyası şu an bir kod imzalama sertifikasıyla imzalı **değildir**; bu yüzden
SmartScreen ilk çalıştırmada bir kez uyarır. Sertifika edinildiğinde `scripts/package-windows.sh`
içindeki `IMZA_KOMUT` kancası hem uygulamayı hem kurulumu imzalar ve bu bölüm imzalayanın adıyla
güncellenir.

</details>
