//! Tasarım sistemi: Soundify'ın tek görünümünün (design/refs/gece.webp) tokenları.
//!
//! Renkler, yazı ölçeği, boşluklar, yarıçaplar, ikon boyları, yerleşim ölçüleri ve hareket
//! süreleri yalnız burada tanımlı. Bileşenler (`kit`) ve sayfalar sayı yazmaz, buradan alır;
//! böylece aynı şey her yerde aynı görünür.

use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, Visuals};

use crate::{fonts::bold, model::Source};

// ---------- renkler ----------

/// Pencere zemini (ana alan).
pub const BG: Color32 = Color32::from_rgb(11, 11, 12);
/// Kenar çubuğu: ana alandan bir ton açık.
pub const SIDEBAR: Color32 = Color32::from_rgb(18, 18, 18);
/// Kart zemini (büyük kartlar, kısayollar).
pub const SURFACE: Color32 = Color32::from_rgb(22, 22, 22);
/// Etkinlik paneli zemini.
pub const PANEL: Color32 = Color32::from_rgb(20, 20, 20);
/// Panel içi öğe (etkinlik kartı, giriş kutusu, ayar satırı).
pub const ITEM: Color32 = Color32::from_rgb(28, 28, 28);
/// Üzerine gelince.
pub const HOVER: Color32 = Color32::from_rgb(36, 36, 36);
/// Seçili gezinme satırı.
pub const ACTIVE: Color32 = Color32::from_rgb(31, 31, 31);
/// İkon kutusu ve görsel yokken yer tutucu.
pub const BOX: Color32 = Color32::from_rgb(38, 38, 38);
/// Üst çubuktaki koyu daire düğmeler.
pub const CIRCLE: Color32 = Color32::from_rgb(26, 26, 26);
/// Menü ve diyalog zemini.
pub const POPUP: Color32 = Color32::from_rgb(30, 30, 30);

pub const TEXT: Color32 = Color32::WHITE;
/// İkincil metin (sanatçı, açıklama).
pub const TEXT2: Color32 = Color32::from_rgb(160, 160, 160);
/// Sönük metin ve pasif ikonlar.
pub const TEXT3: Color32 = Color32::from_rgb(110, 110, 110);
/// Harf aralıklı bölüm etiketleri ("KÜTÜPHANE").
pub const LABEL: Color32 = Color32::from_rgb(139, 139, 139);
/// Pasif ikonlar (oynatıcı, satırlar).
pub const ICON: Color32 = Color32::from_rgb(200, 200, 200);

pub const BORDER: Color32 = Color32::from_rgb(40, 40, 40);
pub const DIVIDER: Color32 = Color32::from_rgb(34, 34, 34);
/// İlerleme çizgisinin dolmamış kısmı, kaydırıcı rayı.
pub const TRACK: Color32 = Color32::from_rgb(52, 52, 52);

/// Çalma yeşili: ilerleme, aktif durumlar, oynat düğmesi.
pub const GREEN: Color32 = Color32::from_rgb(30, 215, 96);
pub const DANGER: Color32 = Color32::from_rgb(241, 94, 108);
pub const WARN: Color32 = Color32::from_rgb(240, 180, 60);
/// Klavye odağı halkası.
pub const FOCUS: Color32 = Color32::from_rgb(200, 240, 215);

pub const SPOTIFY: Color32 = GREEN;
pub const SOUNDCLOUD: Color32 = Color32::from_rgb(255, 122, 26);

pub fn source(s: Source) -> Color32 {
    match s {
        Source::Spotify => SPOTIFY,
        Source::SoundCloud => SOUNDCLOUD,
    }
}

// ---------- yazı ----------

/// Sayfa başlığı ("Senin için", "Göz at").
pub fn h1() -> FontId {
    bold(26.0)
}
/// Bölüm başlığı ("Kısayollar", "Popüler").
pub fn h2() -> FontId {
    bold(21.0)
}
/// Panel başlığı ("Etkinlik").
pub fn h3() -> FontId {
    bold(18.0)
}
/// Kart başlığı, satır başlığı.
pub fn title() -> FontId {
    FontId::proportional(15.5)
}
pub fn title_bold() -> FontId {
    bold(15.5)
}
pub fn body() -> FontId {
    FontId::proportional(14.5)
}
/// İkincil satır (sanatçı, açıklama).
pub fn small() -> FontId {
    FontId::proportional(13.5)
}
/// Süre, sayaç, rozet.
pub fn tiny() -> FontId {
    FontId::proportional(12.0)
}
/// Harf aralıklı etiket.
pub fn label() -> FontId {
    FontId::proportional(11.5)
}
pub const LABEL_SPACING: f32 = 2.0;
/// Süreler: rakamlar aynı genişlikte.
/// Süreler (oynatıcı, satırlar): arayüzün yazı tipi, küçük; eş genişlikli yazı tipinin
/// makine havası yok.
pub fn time() -> FontId {
    FontId::proportional(12.5)
}

// ---------- boşluk, yarıçap ----------

pub const S1: f32 = 4.0;
pub const S2: f32 = 8.0;
pub const S3: f32 = 12.0;
pub const S4: f32 = 16.0;
pub const S5: f32 = 20.0;
pub const S6: f32 = 24.0;
pub const S8: f32 = 32.0;

pub const R_S: f32 = 8.0;
pub const R_M: f32 = 12.0;
pub const R_L: f32 = 18.0;
pub const R_XL: f32 = 24.0;


// ---------- yerleşim ----------

pub const SIDEBAR_W: f32 = 296.0;
/// Daraltılmış kenar çubuğu (ikon rayı).
pub const RAIL_W: f32 = 88.0;
pub const TOPBAR_H: f32 = 84.0;
/// Oynatıcı şeridi (içinde 12 px kenar boşluklu yüzen kart).
pub const PLAYER_H: f32 = 104.0;
pub const ACTIVITY_W: f32 = 340.0;
/// İçerik kenar boşluğu.
pub const GUTTER: f32 = 28.0;
pub const ROW_H: f32 = 56.0;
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

/// "Hareketi azalt" açık mı (ayar ya da sistem). Arayüz her karede bağlama yazar.
pub fn reduced(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::NULL.with("hareketi-azalt")).unwrap_or(false))
}

pub fn set_reduced(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("hareketi-azalt"), on));
    ctx.all_styles_mut(|s| s.animation_time = if on { 0.0 } else { FAST });
}

/// Yumuşak aç/kapa (0..1); hareket azaltıldıysa anında.
pub fn anim(ctx: &egui::Context, id: egui::Id, on: bool, secs: f32) -> f32 {
    ctx.animate_bool_with_time(id, on, if reduced(ctx) { 0.0 } else { secs })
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
    let mut v = Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = POPUP;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.extreme_bg_color = ITEM;
    v.faint_bg_color = SURFACE;
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = GREEN;
    v.selection.bg_fill = GREEN.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, GREEN);
    v.text_cursor.stroke = Stroke::new(1.5, TEXT);
    v.window_corner_radius = CornerRadius::same(R_M as u8);
    v.menu_corner_radius = CornerRadius::same(R_S as u8);
    v.popup_shadow = egui::Shadow { offset: [0, 10], blur: 28, spread: 0, color: Color32::from_black_alpha(140) };
    v.window_shadow = v.popup_shadow;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = CornerRadius::same(6);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, DIVIDER);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT2);
    v.widgets.inactive.bg_fill = ITEM;
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.hovered.bg_fill = HOVER;
    v.widgets.hovered.weak_bg_fill = HOVER;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.active.bg_fill = ACTIVE;
    v.widgets.active.weak_bg_fill = ACTIVE;
    v.widgets.open.weak_bg_fill = HOVER;
    v.slider_trailing_fill = true;
    ctx.set_visuals(v);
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

#[cfg(test)]
mod tests {
    use super::*;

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
        for bg in [BG, SIDEBAR, SURFACE, ITEM] {
            assert!(ratio(TEXT2, bg) >= 4.5, "TEXT2 {bg:?} üzerinde {}", ratio(TEXT2, bg));
            assert!(ratio(LABEL, bg) >= 4.5, "LABEL {bg:?} üzerinde {}", ratio(LABEL, bg));
        }
    }
}
