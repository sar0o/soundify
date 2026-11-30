//! Gömülü fontlar (lisanslar assets/fonts/ altında).
//!
//! - Inter (OFL): arayüz metni; SemiBold başlıklar için ayrı aile ("bold").
//! - Noto Emoji (OFL): her ailede yedek; playlist adlarındaki emojiler kutu olarak görünmesin.
//! - Phosphor (MIT): simgeler; normal ve dolu kesim ayrı aileler (`icons.rs`).

use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontId, TextStyle};

use crate::icons;

pub const BOLD: &str = "bold";
/// Hextech (LoL) başlıkları: Beaufort'a en yakın açık lisanslı yazı, Marcellus (OFL).
pub const HEX: &str = "hex";

/// Hextech başlık yazısı (boy yarım noktaya yuvarlanır).
pub fn hex(size: f32) -> FontId {
    FontId::new((size * 2.0).round() / 2.0, FontFamily::Name(HEX.into()))
}

/// Kalın yazı. Boy yarım noktaya yuvarlanır: pencereyle sürekli değişen boylar yazı atlasında her
/// biri için yeni glif çizdirip belleği büyütmesin (fark gözle görülmez).
pub fn bold(size: f32) -> FontId {
    FontId::new((size * 2.0).round() / 2.0, FontFamily::Name(BOLD.into()))
}

/// Normal yazı (boy yarım noktaya yuvarlanır; bkz. `bold`).
pub fn regular(size: f32) -> FontId {
    FontId::proportional((size * 2.0).round() / 2.0)
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    };
    add("inter", include_bytes!("../assets/fonts/Inter-Regular.ttf"));
    add("inter-semibold", include_bytes!("../assets/fonts/Inter-SemiBold.ttf"));
    add("noto-emoji", include_bytes!("../assets/fonts/NotoEmoji.ttf"));
    add("marcellus", include_bytes!("../assets/fonts/Marcellus-Regular.ttf"));
    add(icons::FAMILY, include_bytes!("../assets/fonts/Phosphor.ttf"));
    add(icons::FAMILY_FILL, include_bytes!("../assets/fonts/Phosphor-Fill.ttf"));

    // egui'nin varsayılan fontları (Ubuntu + ikon/emoji yedekleri) en sonda yedek olarak kalsın.
    let defaults = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let with = |first: &str| -> Vec<String> {
        let mut v = vec![first.to_string(), "noto-emoji".to_string()];
        v.extend(defaults.iter().cloned());
        v
    };
    fonts.families.insert(FontFamily::Proportional, with("inter"));
    fonts.families.insert(FontFamily::Name(BOLD.into()), with("inter-semibold"));
    // Marcellus'ta olmayan harfler (Türkçe İ, Ş, Ğ gibi) Inter SemiBold'dan.
    let mut hexf = vec!["marcellus".to_string()];
    hexf.extend(with("inter-semibold"));
    fonts.families.insert(FontFamily::Name(HEX.into()), hexf);
    fonts.families.insert(FontFamily::Name(icons::FAMILY.into()), vec![icons::FAMILY.into(), "inter".into()]);
    fonts.families.insert(FontFamily::Name(icons::FAMILY_FILL.into()), vec![icons::FAMILY_FILL.into(), "inter".into()]);
    // Eş aralıklı (süreler, kısayol tuşları): Hack'te olmayan ⌘ ⌥ ⇧ gibi işaretler Inter'den.
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        mono.push("inter".into());
        mono.push("noto-emoji".into());
    }
    ctx.set_fonts(fonts);

    ctx.all_styles_mut(|style| {
        style.text_styles.insert(TextStyle::Heading, bold(21.0));
        style.text_styles.insert(TextStyle::Body, FontId::proportional(14.5));
        style.text_styles.insert(TextStyle::Button, FontId::proportional(14.5));
        style.text_styles.insert(TextStyle::Small, FontId::proportional(12.0));
    });
}
