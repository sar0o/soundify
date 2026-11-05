# Soundify telefon uygulaması: hazırlık

## Şu an hazır olan

- **Telefon düzeni** (`src/ui/shell/mobile.rs`): pencere 600 pt'den dar olunca uygulama telefon arayüzüne geçer.
  - Kenar çubuğu yerine altta dört sekme vardır: Ana sayfa, Ara, Kitaplığın, Ayarlar.
  - Sekmelerin üstünde kapağın renginde kart biçimli mini oynatıcı durur; dokununca büyük oynatıcı açılır.
  - Üst çubukta yalnız geri ve profil düğmeleri kalır.
  - Ayarlar satırlarında denetim başlığın altına iner. Kitaplık sıralaması ayrı satıra geçer.
  - Masaüstünde pencereyi daraltarak denenebilir (en dar 360 pt).
- **Test:** `cargo test --lib shots::mobile_pages -- --ignored` yedi sayfayı 390×844 boyutunda (iPhone 14) çizer.
  - Görselleri görmek için `SOUNDIFY_TEST_SHOTS=<klasör>` ver.

## Android

egui/eframe Android'de çalışıyor (winit + android-activity, OpenGL ES). Uygulamanın yapı taşları da Android'de çalışıyor:

- **rodio/cpal:** AAudio/Oboe.
- **librespot:** pek çok Android Spotify Connect uygulaması kullanıyor.
- **rusqlite:** bundled.
- **reqwest:** rustls.

Yapılacaklar, sırayla:

1. **Masaüstüne özgü bağımlılıkları özellik bayrağına al.**
   - `muda` (menüler), `objc2-app-kit`, `rfd` (dosya penceresi), `arboard` ve `souvlaki` (medya tuşları) Android'de derlenmez ya da işe yaramaz.
   - `cfg(target_os = "android")` ile ayır.
2. **Giriş noktası:** `#[unsafe(no_mangle)] fn android_main(app: AndroidApp)` ekle. İçinde `eframe::run_native`'e `NativeOptions { android_app: Some(app), .. }` verilir.
3. **Paketleme:**
   - `cargo install xbuild` sonra `x build --platform android --arch arm64`.
   - Alternatif: `cargo-apk` (`[package.metadata.android]`).
4. **Ayar klasörü:** `config_dir()` Android'de `AndroidApp::internal_data_path()` olmalı.
5. **Arka planda çalma:** ekran kapanınca sesin sürmesi için ön plan hizmeti (foreground service) ve `MediaSession` gerekir.
   - İkisi de JNI ile küçük bir Kotlin parçası olarak eklenir.
   - Bildirimde çal/duraklat/sonraki, kilit ekranında kapak gösterilir.
6. **Spotify girişi:** OAuth yönlendirmesi `http://127.0.0.1:5588/login`.
   - Android'de tarayıcıdan uygulamaya dönmek için ya özel şema (`soundify://login`) ya da cihaz içi yerel sunucu gerekir.
   - Yerel sunucu librespot-oauth'ta zaten var.
7. **SoundCloud girişi:**
   - Telefonda tarayıcı çerezi okunamaz.
   - Yol: uygulama içi WebView'da soundcloud.com girişi, ardından `oauth_token` çerezinin alınması (`CookieManager`).
8. **Dokunma:** egui dokunmayı destekliyor. Düğmelerin dokunma alanları en az 44 pt olmalı (kart oynatıcı ve sekmeler buna göre). Çentik ve gezinme çubuğu için güvenli alan payları eklenmeli.

## iOS

eframe'in iOS desteği deneysel. Daha sağlam yol şu:

- Rust çekirdeği (motor, librespot, ses) `staticlib` olarak derlenir.
- Üstüne ince bir SwiftUI kabuğu yazılır. Ya da egui, wgpu (Metal) ile `UIView` içinde çalıştırılır.
- Arka planda ses için `AVAudioSession` (playback) ve `MPNowPlayingInfoCenter` gerekir; Apple bunları zorunlu tutuyor.

## Dağıtım gerçeği

- Spotify'ın geliştirici koşulları üçüncü taraf ses akışına (librespot) izin vermiyor. Play Store ve App Store'da yayın büyük olasılıkla reddedilir.
- Android'de APK, şimdiki masaüstü sürümleri gibi GitHub Releases'ten dağıtılabilir; güncelleyici aynı yolla genişletilir.
- iOS'ta yalnız kişisel kurulum mümkün: Xcode ile kendi cihaza, AltStore ya da TestFlight dâhili test.
