//! Tasarım sistemi: Soundify'ın tek görünümünün (design/refs/gece.webp) tokenları.
//!
//! Renkler, yazı ölçeği, boşluklar, yarıçaplar, ikon boyları, yerleşim ölçüleri ve hareket
//! süreleri yalnız burada tanımlı. Bileşenler (`kit`) ve sayfalar sayı yazmaz, buradan alır;
//! böylece aynı şey her yerde aynı görünür.

use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, Visuals};

use crate::{fonts::bold, model::Source};

// ---------- renkler ----------

/// Tema: koyu (varsayılan) ya da açık. "Sistem" seçimi arayüzde çözülür, buraya ikisinden
/// biri gelir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

/// Bir temanın renkleri. Bileşenler ve sayfalar renkleri buradaki erişimcilerden alır
/// (`ds::text()` gibi); sayı yazmaz.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub theme: Theme,
    /// Pencere zemini (ana alan).
    pub bg: Color32,
    /// Kenar çubuğu: ana alandan bir ton farklı.
    pub sidebar: Color32,
    /// Kart zemini (büyük kartlar, kısayollar).
    pub surface: Color32,
    /// Etkinlik paneli zemini.
    pub panel: Color32,
    /// Panel içi öğe (etkinlik kartı, giriş kutusu, ayar satırı).
    pub item: Color32,
    /// Üzerine gelince.
    pub hover: Color32,
    /// Seçili gezinme satırı.
    pub active: Color32,
    /// İkon kutusu ve görsel yokken yer tutucu.
    pub well: Color32,
    /// Üst çubuktaki daire düğmeler.
    pub circle: Color32,
    /// Menü ve diyalog zemini.
    pub popup: Color32,
    pub text: Color32,
    /// İkincil metin (sanatçı, açıklama).
    pub text2: Color32,
    /// Sönük metin ve pasif ikonlar.
    pub text3: Color32,
    /// Harf aralıklı bölüm etiketleri ("KÜTÜPHANE").
    pub label: Color32,
    /// Pasif ikonlar (oynatıcı, satırlar).
    pub icon: Color32,
    pub border: Color32,
    pub divider: Color32,
    /// İlerleme çizgisinin dolmamış kısmı, kaydırıcı rayı.
    pub track: Color32,
    /// Çalma yeşili: ilerleme, aktif durumlar, oynat düğmesi.
    pub green: Color32,
    pub danger: Color32,
    pub warn: Color32,
    /// Klavye odağı halkası.
    pub focus: Color32,
    pub soundcloud: Color32,
}

pub const DARK: Palette = Palette {
    theme: Theme::Dark,
    bg: Color32::from_rgb(11, 11, 12),
    sidebar: Color32::from_rgb(18, 18, 18),
    surface: Color32::from_rgb(22, 22, 22),
    panel: Color32::from_rgb(20, 20, 20),
    item: Color32::from_rgb(28, 28, 28),
    hover: Color32::from_rgb(36, 36, 36),
    active: Color32::from_rgb(31, 31, 31),
    well: Color32::from_rgb(38, 38, 38),
    circle: Color32::from_rgb(26, 26, 26),
    popup: Color32::from_rgb(30, 30, 30),
    text: Color32::WHITE,
    text2: Color32::from_rgb(160, 160, 160),
    text3: Color32::from_rgb(110, 110, 110),
    label: Color32::from_rgb(139, 139, 139),
    icon: Color32::from_rgb(200, 200, 200),
    border: Color32::from_rgb(40, 40, 40),
    divider: Color32::from_rgb(34, 34, 34),
    track: Color32::from_rgb(52, 52, 52),
    green: Color32::from_rgb(30, 215, 96),
    danger: Color32::from_rgb(241, 94, 108),
    warn: Color32::from_rgb(240, 180, 60),
    focus: Color32::from_rgb(200, 240, 215),
    soundcloud: Color32::from_rgb(255, 122, 26),
};

/// Açık tema: kırık beyaz zemin, beyaz kartlar, nötr griler. Yeşil ve turuncu beyaz üstünde
/// okunsun diye biraz koyulaştırıldı.
pub const LIGHT: Palette = Palette {
    theme: Theme::Light,
    bg: Color32::from_rgb(245, 245, 247),
    sidebar: Color32::from_rgb(237, 237, 240),
    surface: Color32::from_rgb(255, 255, 255),
    panel: Color32::from_rgb(240, 240, 243),
    item: Color32::from_rgb(233, 233, 237),
    hover: Color32::from_rgb(224, 224, 229),
    active: Color32::from_rgb(228, 228, 233),
    well: Color32::from_rgb(222, 222, 227),
    circle: Color32::from_rgb(232, 232, 236),
    popup: Color32::from_rgb(255, 255, 255),
    text: Color32::from_rgb(17, 17, 19),
    text2: Color32::from_rgb(88, 88, 95),
    text3: Color32::from_rgb(138, 138, 145),
    label: Color32::from_rgb(98, 98, 105),
    icon: Color32::from_rgb(58, 58, 64),
    border: Color32::from_rgb(218, 218, 223),
    divider: Color32::from_rgb(226, 226, 231),
    track: Color32::from_rgb(206, 206, 212),
    green: Color32::from_rgb(20, 168, 78),
    danger: Color32::from_rgb(214, 56, 72),
    warn: Color32::from_rgb(196, 128, 16),
    focus: Color32::from_rgb(18, 120, 60),
    soundcloud: Color32::from_rgb(240, 100, 0),
};

thread_local! {
    /// Bu thread'in (arayüz) o anki paleti. Testler ayrı thread'lerde koştuğu için birbirini
    /// etkilemez.
    static PALETTE: std::cell::Cell<Palette> = const { std::cell::Cell::new(DARK) };
    /// Temanın renk dışı eksenleri (zemin, malzeme, köşe, yoğunluk, kabuk biçimi).
    static LOOK: std::cell::Cell<super::theme::Look> = std::cell::Cell::new(super::theme::Look::default());
}

/// O anki temanın renk dışı eksenleri.
pub(crate) fn look() -> super::theme::Look {
    LOOK.with(|l| l.get())
}

pub(crate) fn set_look(l: super::theme::Look) {
    LOOK.with(|c| c.set(l));
}

/// Paleti doğrudan kur (tema + vurgu seçimi).
pub fn set_palette(p: Palette) {
    PALETTE.with(|c| c.set(p));
}

/// O anki palet.
pub fn palette() -> Palette {
    PALETTE.with(|p| p.get())
}

pub fn set_theme(t: Theme) {
    PALETTE.with(|p| p.set(if t == Theme::Light { LIGHT } else { DARK }));
}

pub fn is_light() -> bool {
    palette().theme == Theme::Light
}

/// Bu kapsam boyunca koyu palet: görselin (kapak, sanatçı fotoğrafı) üstüne çizilen yazılar
/// açık temada da beyaz kalsın (büyük oynatıcı, sanatçı bandı). Bırakılınca eski palet döner.
pub struct DarkScope(Palette);

pub fn dark_scope() -> DarkScope {
    let old = palette();
    // Vurgu (kullanıcının seçtiği ya da kapaktan) görselin üstünde de aynı kalır.
    let accent = if old.theme == Theme::Light { super::theme::accent_from(old.green, false) } else { old.green };
    PALETTE.with(|p| p.set(Palette { green: accent, ..DARK }));
    DarkScope(old)
}

impl Drop for DarkScope {
    fn drop(&mut self) {
        let old = self.0;
        PALETTE.with(|p| p.set(old));
    }
}

pub fn bg() -> Color32 { palette().bg }
pub fn sidebar() -> Color32 { palette().sidebar }
pub fn surface() -> Color32 { palette().surface }
pub fn panel() -> Color32 { palette().panel }
pub fn item() -> Color32 { palette().item }
pub fn hover() -> Color32 { palette().hover }
pub fn active() -> Color32 { palette().active }
pub fn well() -> Color32 { palette().well }
pub fn circle() -> Color32 { palette().circle }
pub fn popup() -> Color32 { palette().popup }
pub fn text() -> Color32 { palette().text }
pub fn text2() -> Color32 { palette().text2 }
pub fn text3() -> Color32 { palette().text3 }
pub fn label_color() -> Color32 { palette().label }
pub fn icon_color() -> Color32 { palette().icon }
pub fn border() -> Color32 { palette().border }
pub fn divider() -> Color32 { palette().divider }
pub fn track() -> Color32 { palette().track }
pub fn green() -> Color32 { palette().green }
pub fn danger() -> Color32 { palette().danger }
pub fn warn() -> Color32 { palette().warn }
pub fn focus() -> Color32 { palette().focus }
/// Spotify'ın kendi yeşili: vurgu rengi değişse de kaynak işareti marka renginde kalır.
pub fn spotify() -> Color32 { if is_light() { LIGHT.green } else { DARK.green } }

/// Vurgu degradesinin ikinci durağı (oynat düğmesi, afiş); temada yoksa vurgunun kendisi.
pub fn accent2() -> Color32 { look().accent2.unwrap_or_else(green) }
pub fn soundcloud() -> Color32 { palette().soundcloud }

/// Zeminin üstüne ince örtü (üzerine gelme, ayraç, yarı saydam yüzey): koyu temada beyaz,
/// açık temada siyah; `a` 0..255 opaklık (açıkta biraz kısılır, siyah daha baskın görünür).
pub fn veil(a: u8) -> Color32 {
    if is_light() { Color32::from_black_alpha((a as f32 * 0.7) as u8) } else { Color32::from_white_alpha(a) }
}

/// Üzerine gelince yüzeyi belirginleştir: koyu temada beyaza, açıkta siyaha doğru `k` kadar.
pub fn lift(c: Color32, k: f32) -> Color32 {
    mix(c, if is_light() { Color32::BLACK } else { Color32::WHITE }, k * if is_light() { 0.6 } else { 1.0 })
}

/// Yeşil (ya da başka canlı) dolgunun üstündeki ikon/yazı.
pub fn on_accent() -> Color32 {
    super::theme::on(green())
}

/// Gölgelerin rengi (açık temada daha hafif).
pub fn shadow(a: u8) -> Color32 {
    Color32::from_black_alpha(if is_light() { (a as f32 * 0.35) as u8 } else { a })
}

pub fn source(s: Source) -> Color32 {
    match s {
        Source::Spotify => spotify(),
        Source::SoundCloud => soundcloud(),
        // Yerel dosyalar: altın (kayıpsız).
        Source::Local => Color32::from_rgb(214, 172, 84),
    }
}

// ---------- yazı ----------

/// Düşük DPI (Windows'ta 1x/1.25x yaygın): egui yazıyı hinting'siz çizer, Inter retina'da keskin
/// görünürken orada ince ve soluk kalıyordu. Yarım punto büyütme okunurluğu belirgin düzeltir.
static TEXT_BOOST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn set_text_boost(on: bool) {
    TEXT_BOOST.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Telefonda yazılar biraz büyük (ekran gözden uzakta değil ama küçük; ince yazılar okunmuyordu).
/// Yarım noktaya yuvarlanır (yazı atlasında az çeşit). Düşük DPI ekranda yarım punto destek.
fn sz(x: f32) -> f32 {
    let x = if TEXT_BOOST.load(std::sync::atomic::Ordering::Relaxed) { x + 0.5 } else { x };
    if phone() { (x * 1.08 * 2.0).round() / 2.0 } else { x }
}

/// Sayfa başlığı ("Senin için", "Göz at").
pub fn h1() -> FontId {
    bold(sz(26.0))
}
/// Bölüm başlığı ("Kısayollar", "Popüler").
pub fn h2() -> FontId {
    bold(sz(21.0))
}
/// Panel başlığı ("Etkinlik").
pub fn h3() -> FontId {
    bold(sz(18.0))
}
/// Kart başlığı, satır başlığı.
pub fn title() -> FontId {
    FontId::proportional(sz(15.5))
}
pub fn title_bold() -> FontId {
    bold(sz(15.5))
}
pub fn body() -> FontId {
    FontId::proportional(sz(14.5))
}
/// İkincil satır (sanatçı, açıklama).
pub fn small() -> FontId {
    FontId::proportional(sz(13.5))
}
/// Süre, sayaç, rozet.
pub fn tiny() -> FontId {
    FontId::proportional(sz(12.0))
}
/// Harf aralıklı etiket.
pub fn label() -> FontId {
    FontId::proportional(sz(11.5))
}
pub const LABEL_SPACING: f32 = 2.0;
/// Süreler: rakamlar aynı genişlikte.
/// Süreler (oynatıcı, satırlar): arayüzün yazı tipi, küçük; eş genişlikli yazı tipinin
/// makine havası yok.
pub fn time() -> FontId {
    FontId::proportional(sz(12.5))
}

// ---------- boşluk, yarıçap ----------

pub const S1: f32 = 4.0;
pub const S2: f32 = 8.0;
pub const S3: f32 = 12.0;
pub const S4: f32 = 16.0;
pub const S5: f32 = 20.0;
pub const S6: f32 = 24.0;
pub const S8: f32 = 32.0;

/// Köşe yarıçapları (Gece). Bileşenler `r_s()`… erişimcileriyle okur: tema köşe ölçeğini değiştirir.
pub const R_S: f32 = 8.0;
pub const R_M: f32 = 12.0;
pub const R_L: f32 = 18.0;
pub const R_XL: f32 = 24.0;

pub fn r_s() -> f32 {
    R_S * look().radius
}
pub fn r_m() -> f32 {
    R_M * look().radius
}
pub fn r_l() -> f32 {
    R_L * look().radius
}
pub fn r_xl() -> f32 {
    R_XL * look().radius
}


// ---------- yerleşim ----------

pub const SIDEBAR_W: f32 = 296.0;
/// Daraltılmış kenar çubuğu (ikon rayı). macOS pencere düğmeleri (x 22…76) rayın tam
/// ortasında dursun diye 98: düğme kümesinin ortası (49) ikon sütununun ortasıyla aynı çizgide.
pub const RAIL_W: f32 = 98.0;
pub const TOPBAR_H: f32 = 84.0;
/// Oynatıcı şeridi (içinde 12 px kenar boşluklu yüzen kart).
pub const PLAYER_H: f32 = 104.0;
pub const ACTIVITY_W: f32 = 340.0;
/// İçerik kenar boşluğu.
pub const GUTTER: f32 = 28.0;
/// Parça satırının yüksekliği (Rahat); Sıkı yoğunlukta `ROW_H_COMPACT`. Okuyan `row_h()`.
pub const ROW_H: f32 = 56.0;
pub const ROW_H_COMPACT: f32 = 46.0;

pub fn row_h() -> f32 {
    if look().density == super::theme::Density::Compact { ROW_H_COMPACT } else { ROW_H }
}

/// Dokunmatik ekran (telefon): üzerine gelme yok. Satırlar tek dokunuşla çalar, menü düğmeleri
/// hep görünür, satırlar sürüklenmez (kaydırma parmağın), pencere kenarı/şeridi yok. Uzun basış
/// egui'de zaten sağ tık sayılır (bağlam menüsü).
pub const TOUCH: bool = cfg!(any(target_os = "ios", target_os = "android"));

thread_local! {
    static PHONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Telefon düzeni (telefonda hep; masaüstünde pencere telefon genişliğine inince): kartlar,
/// satırlar, başlık blokları ve menüler telefon biçiminde çizilir. Kabuk her karede yazar.
pub fn phone() -> bool {
    PHONE.with(|p| p.get())
}

pub fn set_phone(on: bool) {
    PHONE.with(|p| p.set(on));
}

/// Dokunsal geri bildirim (yalnız iPhone'da; başka yerde bir şey yapmaz): 0 hafif, 1 orta,
/// 2 seçim değişimi.
pub fn haptic(kind: u8) {
    #[cfg(target_os = "ios")]
    crate::ios::haptic(kind);
    let _ = kind;
}

/// Telefon düzeninde parça satırı yüksekliği (kapak 48 + boşluk).
pub const PHONE_ROW_H: f32 = 64.0;
/// Gezinme satırı.
pub const NAV_H: f32 = 48.0;
/// Üst çubuk daire düğmeleri.
pub const CIRCLE_D: f32 = 44.0;
/// Asgari tıklama alanı.
pub const HIT: f32 = 32.0;
/// Menülerin en geniş hali (uzun playlist adları "…" ile kısalır).
pub const MENU_MAX_W: f32 = 320.0;

// ---------- hareket ----------

pub const FAST: f32 = 0.12;
pub const MED: f32 = 0.2;

/// Sayfa sonunda bırakılacak alt pay (mat cam oynatıcının altında kalan kısım). Kabuk her
/// karede yazar; kaydırılan sayfalar sonlarına ekler.
pub fn bottom_inset(ctx: &egui::Context) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(egui::Id::NULL.with("alt-pay")).unwrap_or(0.0))
}

pub fn set_bottom_inset(ctx: &egui::Context, v: f32) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("alt-pay"), v));
}

/// "Hareketi azalt" açık mı (ayar ya da sistem). Arayüz her karede bağlama yazar.
pub fn reduced(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::NULL.with("hareketi-azalt")).unwrap_or(false))
}

pub fn set_reduced(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("hareketi-azalt"), on));
    ctx.all_styles_mut(|s| s.animation_time = if on { 0.0 } else { FAST });
}

/// Yumuşak aç/kapa (0..1); hareket azaltıldıysa anında. egui'nin değeri doğrusaldır ve mekanik
/// hissettiriyordu: iki yönde de yumuşak girip yumuşak otursun diye `anim::smooth` ile
/// şekillendirilir (uçlar 0 ve 1'de birebir; ~95 kullanım yeri tek yerden doğallaşır).
pub fn anim(ctx: &egui::Context, id: egui::Id, on: bool, secs: f32) -> f32 {
    crate::ui::anim::smooth(ctx.animate_bool_with_time(id, on, if reduced(ctx) { 0.0 } else { secs }))
}

/// Doğrusal aç/kapa: ilerleme çubuğu gibi değerin kendisi gösterilen yerler için.
pub fn anim_linear(ctx: &egui::Context, id: egui::Id, on: bool, secs: f32) -> f32 {
    ctx.animate_bool_with_time(id, on, if reduced(ctx) { 0.0 } else { secs })
}

/// Rengin tonunu çemberde kaydır (`turn`: tur cinsinden, 0,25 = çeyrek tur), `amount` kadar
/// karıştır: 0 renge dokunmaz, 1 tamamen kaymış hâli. Doygunluk ve parlaklık korunur, böylece
/// kapağın rengi tanınır kalır.
pub fn spin_hue(c: Color32, turn: f32, amount: f32) -> Color32 {
    let amount = amount.clamp(0.0, 1.0);
    if amount <= 0.001 || turn.abs() < 1e-4 {
        return c;
    }
    let mut h = egui::ecolor::Hsva::from(c);
    h.h = (h.h + turn).rem_euclid(1.0);
    mix(c, Color32::from(h), amount)
}

/// İki renk arası (t: 0..1).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}

/// Kapağın baskın renginden ortam rengi: çok koyu/soluk kapaklarda da seçilebilir bir ton
/// (oynatıcı ve şimdi çalıyor zemini için). Çok canlı renkler de biraz yatıştırılır.
pub fn ambient(c: Color32) -> Color32 {
    let mut h = egui::ecolor::Hsva::from(c);
    h.v = h.v.clamp(0.42, 0.72);
    h.s = if h.s < 0.08 { h.s } else { h.s.clamp(0.28, 0.78) };
    Color32::from(h)
}

/// egui'nin kendi bileşenleri (metin kutusu, menü, ipucu, kaydırma çubuğu) aynı görünsün.
pub fn apply(ctx: &egui::Context) {
    let p = palette();
    let mut v = if p.theme == Theme::Light { Visuals::light() } else { Visuals::dark() };
    v.panel_fill = p.bg;
    v.window_fill = p.popup;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.extreme_bg_color = p.item;
    v.faint_bg_color = p.surface;
    v.override_text_color = Some(p.text);
    v.hyperlink_color = p.green;
    v.selection.bg_fill = p.green.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, p.green);
    v.text_cursor.stroke = Stroke::new(1.5, p.text);
    v.window_corner_radius = CornerRadius::same(R_M as u8);
    v.menu_corner_radius = CornerRadius::same(R_S as u8);
    v.popup_shadow = egui::Shadow { offset: [0, 10], blur: 28, spread: 0, color: shadow(140) };
    v.window_shadow = v.popup_shadow;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = CornerRadius::same(6);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.divider);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text2);
    v.widgets.inactive.bg_fill = p.item;
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.hovered.bg_fill = p.hover;
    v.widgets.hovered.weak_bg_fill = p.hover;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.active.bg_fill = p.active;
    v.widgets.active.weak_bg_fill = p.active;
    v.widgets.open.weak_bg_fill = p.hover;
    v.slider_trailing_fill = true;
    // İki temanın stiline de: `set_visuals` yalnız o anki temayı boyar; Windows açık temadayken
    // egui ilk karede kendi açık görseline geçiyor, menüler ve ipuçları beyaz çıkıyordu. Hangi
    // temanın görüneceğini egui değil bizim seçimimiz belirler.
    ctx.set_visuals_of(egui::Theme::Dark, v.clone());
    ctx.set_visuals_of(egui::Theme::Light, v);
    ctx.options_mut(|o| o.theme_preference = if p.theme == Theme::Light { egui::ThemePreference::Light } else { egui::ThemePreference::Dark });
    ctx.all_styles_mut(|s| {
        s.spacing.menu_margin = egui::Margin::same(6);
        s.spacing.menu_width = MENU_MAX_W;
        s.spacing.button_padding = egui::vec2(10.0, 6.0);
        s.spacing.item_spacing = egui::vec2(8.0, 4.0);
        s.spacing.scroll = egui::style::ScrollStyle::floating();
        s.interaction.tooltip_delay = 0.35;
        s.animation_time = FAST;
    });
}

static SMOOTH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Önde saniyedeki en çok kare (0 = ekranın tazeleme hızı). Varsayılan 60: 144/240 Hz ekranda
/// müzik çalarken bütün arayüzü (ve cam bulanıklığını) ekran hızında çizmek ekran kartını
/// boşuna meşgul ediyordu. Ayarlar → Performans → "Kare hızı" (kv `kare_hizi`).
static MAX_FPS: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(60);

pub(crate) fn set_max_fps(fps: u16) {
    MAX_FPS.store(fps, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn max_fps() -> u16 {
    MAX_FPS.load(std::sync::atomic::Ordering::Relaxed)
}

/// kv `kare_hizi` → saniyedeki kare (0 = ekranın hızı).
pub(crate) fn fps_from_kv(v: Option<&str>) -> u16 {
    match v {
        Some("30") => 30,
        Some("0") => 0,
        _ => 60,
    }
}

/// `hz` hızında bir sonraki karenin bekleme süresi. Dikey eşitleme (vsync) kareyi zaten bir
/// sonraki ekran tazelemesine bekletir; tam aralığı beklemek 60 Hz ekranda bir tazelemeyi
/// kaçırıp 30 kareye düşürürdü, bu yüzden aralığın %80'i beklenir.
fn interval(hz: f32) -> std::time::Duration {
    std::time::Duration::from_secs_f32(0.8 / hz.max(1.0))
}

/// Akıcı animasyon (ekranın tazeleme hızında) açık mı; "Hafif" bellek profilinde kapalı.
pub(crate) fn set_smooth(on: bool) {
    SMOOTH.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Pencerenin durumu: 0 önde (odakta), 1 arkada ama görünür, 2 gizli (küçültülmüş ya da
/// tamamen örtülü). Her karenin başında güncellenir; motorun uyandırmaları da buna bakar.
static BACKGROUND: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Odak dışı ama görünürken saniyede en çok 30 kare (yan ekrandaki sözler akıcı kalır; odaktaki
/// uygulamayla, çoğu zaman pencereli oyunla, ekran kartını paylaşmaz); başka ekranda tam ekran
/// oyun varken 15 kare; gizliyken saniyede bir (medya denetimleri ve parça değişimi yine işlenir).
/// Önde oyun açıkken Soundify ekran kartını ekranın tazeleme hızında meşgul edip oyunun karesini
/// düşürüyordu.
const UNFOCUSED_FRAME: std::time::Duration = std::time::Duration::from_millis(33);
const GAME_FRAME: std::time::Duration = std::time::Duration::from_millis(66);
const HIDDEN_FRAME: std::time::Duration = std::time::Duration::from_millis(1000);

/// Öndeki pencerenin durumu (Soundify'a göre).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Foreground {
    /// Önde oyun yok (ya da önde Soundify var).
    Normal,
    /// Oyun var ama Soundify görünür: başka ekranda tam ekran ya da pencereli oyun.
    FullscreenElsewhere,
    /// Soundify'ın bulunduğu ekranı tam ekran bir uygulama kaplıyor: Soundify görünmüyor.
    FullscreenOver,
}

/// Öndeki pencere bir ekranı tamamen kaplıyor mu, hangisini.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) enum Cover {
    None,
    /// Soundify'ın ekranını.
    Same,
    /// Başka bir ekranı.
    Other,
}

/// Öndeki pencereden Soundify'ın durumu (saf; Windows'ta `win::foreground` besler).
/// `game`: bilinen oyun sınıfı ya da kullanıcının listesindeki exe; `d3d`: Windows "tam ekran
/// Direct3D çalışıyor" diyor ama pencere ekranı kaplamıyor görünüyor (özel tam ekran);
/// `same_monitor`: öndeki pencere Soundify'la aynı ekranda.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn classify(cover: Cover, game: bool, d3d: bool, same_monitor: bool) -> Foreground {
    match cover {
        Cover::Same => Foreground::FullscreenOver,
        Cover::Other => Foreground::FullscreenElsewhere,
        Cover::None if d3d && same_monitor => Foreground::FullscreenOver,
        Cover::None if d3d || game => Foreground::FullscreenElsewhere,
        Cover::None => Foreground::Normal,
    }
}

/// Oyun kipi (kv `oyun_kipi`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GameMode {
    /// Tam ekranı, bilinen oyunları ve kullanıcının listesini algıla.
    Auto,
    /// Soundify odakta değilken hep oyun var say.
    Always,
    /// Algılama yok.
    Off,
}

impl GameMode {
    pub(crate) fn key(self) -> &'static str {
        match self {
            GameMode::Auto => "oto",
            GameMode::Always => "hep",
            GameMode::Off => "kapali",
        }
    }

    pub(crate) fn from_kv(v: Option<&str>) -> Self {
        match v {
            Some("hep") => GameMode::Always,
            Some("kapali") => GameMode::Off,
            _ => GameMode::Auto,
        }
    }
}

static GAME_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub(crate) fn set_game_mode(m: GameMode) {
    GAME_MODE.store(m as u8, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn game_mode() -> GameMode {
    match GAME_MODE.load(std::sync::atomic::Ordering::Relaxed) {
        1 => GameMode::Always,
        2 => GameMode::Off,
        _ => GameMode::Auto,
    }
}

/// "Oyunlarım" listesi (Windows; diğer sistemlerde yok sayılır).
pub(crate) fn set_game_list(_s: &str) {
    #[cfg(windows)]
    super::win::set_game_list(_s);
}

/// Masaüstü söz penceresi açık: ana pencere gizli olsa da sözler akmalı (en çok "arkada").
static OVERLAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn set_overlay(on: bool) {
    OVERLAY.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Başka ekranda tam ekran uygulama (oyun) var: arkadayken kare daha da kısılır.
static GAME_ELSEWHERE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Başka ekranda tam ekran oyun açık (Soundify görünür ama arkada).
pub(crate) fn game_elsewhere() -> bool {
    GAME_ELSEWHERE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Arkadayken iki kare arası.
fn bg_frame() -> std::time::Duration {
    if GAME_ELSEWHERE.load(std::sync::atomic::Ordering::Relaxed) { GAME_FRAME } else { UNFOCUSED_FRAME }
}

/// Windows: pencere tutamacı (öndeki tam ekran uygulamayı Soundify'ın ekranıyla karşılaştırmak için).
#[cfg(windows)]
static HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

#[cfg(windows)]
pub(crate) fn set_hwnd(h: isize) {
    HWND.store(h, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn note_window(ctx: &egui::Context) {
    let (focused, minimized, occluded) = ctx.input(|i| {
        let v = i.viewport();
        (v.focused.unwrap_or(true), v.minimized.unwrap_or(false), v.occluded.unwrap_or(false))
    });
    #[allow(unused_mut)]
    let mut level = if minimized || occluded { 2 } else if !focused && !cfg!(target_os = "ios") { 1 } else { 0 };
    // Windows örtülmeyi bildirmiyor: Soundify'ın ekranını tam ekran oyun kaplıyorsa gizli say;
    // başka ekranda tam ekran oyun varken de arkada say (ikinci ekrandaki hareket oyunu yavaşlatır).
    #[allow(unused_mut)]
    let mut game = false;
    let mode = game_mode();
    #[cfg(windows)]
    if level < 2 && mode != GameMode::Off {
        let hwnd = HWND.load(std::sync::atomic::Ordering::Relaxed);
        if hwnd != 0 {
            match super::win::foreground(hwnd) {
                Foreground::FullscreenOver => level = 2,
                Foreground::FullscreenElsewhere => {
                    level = level.max(1);
                    game = true;
                }
                Foreground::Normal => {}
            }
        }
    }
    if mode == GameMode::Always && level == 1 {
        game = true;
    }
    // Söz penceresi açıkken ana pencere gizli sayılmaz (saniyede bir kare sözü dondururdu);
    // oyun varsayılır: ~15 kare.
    if OVERLAY.load(std::sync::atomic::Ordering::Relaxed) && level == 2 {
        level = 1;
        game = true;
    }
    GAME_ELSEWHERE.store(game, std::sync::atomic::Ordering::Relaxed);
    let _old = BACKGROUND.swap(level, std::sync::atomic::Ordering::Relaxed);
    #[cfg(windows)]
    if (_old == 0) != (level == 0) {
        super::win::set_ui_priority(level > 0);
        super::win::set_efficiency(level > 0);
    }
}

/// Pencere arkadayken kesin kare sınırı: egui'nin kendi animasyonları (üzerine gelme, kaydırma,
/// açılır menüler) yeniden çizimi doğrudan istiyor, `tick`/`wake` sınırını atlıyordu. Arkadayken
/// iki kare arası en az `bg_frame()`; ardışık kare kalmadıysa beklemez.
#[cfg(not(target_os = "ios"))]
pub(crate) fn throttle() {
    use std::sync::Mutex;
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if background() > 0
        && let Some(prev) = *last
    {
        let since = prev.elapsed();
        let min = bg_frame();
        if since < min {
            std::thread::sleep(min - since);
        }
    }
    *last = Some(std::time::Instant::now());
}

/// Basılı görünüm: dokunmatikte iOS gibi kısa bir gecikmeyle ve parmak kaymadıysa (kaydırmaya
/// başlayan parmak altındaki satırı bir an "basılı" yakmasın). Fareyle hemen.
pub(crate) fn pressed(resp: &egui::Response) -> bool {
    if !resp.is_pointer_button_down_on() {
        return false;
    }
    if !TOUCH {
        return true;
    }
    resp.ctx.input(|i| {
        let held = i.pointer.press_start_time().is_some_and(|t0| i.time - t0 > 0.07);
        if !held {
            // Gecikme bitince basılı görünüm gelsin diye bir kare daha.
            resp.ctx.request_repaint_after(std::time::Duration::from_millis(75));
        }
        held && !i.pointer.is_decidedly_dragging()
    })
}

/// 0 önde, 1 arkada ama görünür, 2 görünmüyor.
pub(crate) fn background() -> u8 {
    BACKGROUND.load(std::sync::atomic::Ordering::Relaxed)
}

/// Motordan gelen uyandırma: önde hemen, arkadayken kare sınırıyla.
pub fn wake(ctx: &egui::Context) {
    match BACKGROUND.load(std::sync::atomic::Ordering::Relaxed) {
        0 => ctx.request_repaint(),
        1 => ctx.request_repaint_after(bg_frame()),
        _ => ctx.request_repaint_after(HIDDEN_FRAME),
    }
}

/// Animasyon sürüyor: sonraki kareyi iste. Önde `max_fps` sınırıyla (0 ise ekranın tazeleme
/// hızında); "Hafif" profilde en çok 60; pencere arkadayken `bg_frame`, gizliyken saniyede bir.
pub(crate) fn tick(ctx: &egui::Context) {
    let cap = match max_fps() {
        0 if SMOOTH.load(std::sync::atomic::Ordering::Relaxed) => 0.0,
        0 => 60.0,
        f if SMOOTH.load(std::sync::atomic::Ordering::Relaxed) => f as f32,
        f => (f as f32).min(60.0),
    };
    tick_hz(ctx, cap);
}

/// Yavaş bir gösterge (çalıyor çubukları, yükleniyor dönmesi): en çok `hz` karede bir çizilir.
/// `hz` 0 ise sınırsız (ekranın hızı). Bütün arayüz her karede yeniden çizildiği için küçük bir
/// göstergenin istediği hız bütün pencerenin hızı olur; çubuklara 30 kare yeter.
pub(crate) fn tick_hz(ctx: &egui::Context, hz: f32) {
    match BACKGROUND.load(std::sync::atomic::Ordering::Relaxed) {
        0 if hz <= 0.0 => ctx.request_repaint(),
        0 => {
            let cap = max_fps();
            let hz = if cap == 0 { hz } else { hz.min(cap as f32) };
            ctx.request_repaint_after(interval(hz))
        }
        1 => ctx.request_repaint_after(bg_frame().max(if hz > 0.0 { interval(hz) } else { std::time::Duration::ZERO })),
        _ => ctx.request_repaint_after(HIDDEN_FRAME),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covering_beats_game_class() {
        // Soundify'ı örten tam ekran oyun, sınıfı bilinen bir motor olsa da "görünmüyor".
        assert_eq!(classify(Cover::Same, true, false, true), Foreground::FullscreenOver);
        assert_eq!(classify(Cover::Other, false, false, false), Foreground::FullscreenElsewhere);
        // Pencereli bilinen oyun ya da listede: oyun var, Soundify görünür.
        assert_eq!(classify(Cover::None, true, false, true), Foreground::FullscreenElsewhere);
        // Özel tam ekran (pencere ekranı kaplamıyor görünür ama Windows D3D diyor).
        assert_eq!(classify(Cover::None, false, true, true), Foreground::FullscreenOver);
        assert_eq!(classify(Cover::None, false, true, false), Foreground::FullscreenElsewhere);
        assert_eq!(classify(Cover::None, false, false, true), Foreground::Normal);
    }

    #[test]
    fn game_mode_round_trips() {
        for m in [GameMode::Auto, GameMode::Always, GameMode::Off] {
            assert_eq!(GameMode::from_kv(Some(m.key())), m);
        }
        assert_eq!(GameMode::from_kv(None), GameMode::Auto);
        assert_eq!(fps_from_kv(None), 60);
        assert_eq!(fps_from_kv(Some("0")), 0);
    }

    #[test]
    fn mix_endpoints() {
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 0.0), Color32::BLACK);
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 1.0), Color32::WHITE);
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 0.5).r(), 128);
    }

    #[test]
    fn text_contrast_is_readable() {
        // Gri metin, zemin ve kartlar üzerinde WCAG AA (4.5:1) sınırının üstünde kalmalı.
        fn lum(c: Color32) -> f32 {
            let f = |x: u8| {
                let v = x as f32 / 255.0;
                if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
        }
        let ratio = |a: Color32, b: Color32| {
            let (x, y) = (lum(a), lum(b));
            (x.max(y) + 0.05) / (x.min(y) + 0.05)
        };
        // Yerleşik bütün temalar (yarı saydam yüzeyler koyu/açık zeminde ölçülür).
        crate::i18n::set_thread_lang(Some("tr"));
        for p in super::super::theme::builtins().into_iter().map(|t| t.palette) {
            let solid = |c: Color32| if c.a() == 255 { c } else { mix(p.bg, Color32::from_rgb(c.r(), c.g(), c.b()), c.a() as f32 / 255.0) };
            for bg in [p.bg, p.sidebar, p.surface, p.item].map(solid) {
                assert!(ratio(p.text, bg) >= 7.0, "{:?} metin {bg:?} üzerinde {}", p.theme, ratio(p.text, bg));
                assert!(ratio(p.text2, bg) >= 4.5, "{:?} text2 {bg:?} üzerinde {}", p.theme, ratio(p.text2, bg));
                assert!(ratio(p.label, bg) >= 4.5, "{:?} etiket {bg:?} üzerinde {}", p.theme, ratio(p.label, bg));
            }
            // Yeşil: ikon ve dolgu olarak zeminden seçilebilmeli (büyük öğeler için 3:1).
            assert!(ratio(p.green, p.bg) >= 2.2, "{:?} yeşil {}", p.theme, ratio(p.green, p.bg));
        }
    }
}

