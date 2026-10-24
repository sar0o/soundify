//! Gömülü fontlar (hepsi SIL Open Font License 1.1, lisanslar assets/fonts/ altında).
//!
//! - Inter: arayüz metni; SemiBold başlıklar için ayrı aile ("bold").
//! - Noto Emoji: her ailede yedek; playlist adlarındaki emojiler kutu olarak görünmesin.
//! - DSEG7: yedi parçalı LCD rakamları ("lcd"), Radyo temasının ekranı için.

use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontId, TextStyle};

pub const BOLD: &str = "bold";
pub const LCD: &str = "lcd";

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

pub fn lcd(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(LCD.into()))
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    };
    add("inter", include_bytes!("../assets/fonts/Inter-Regular.ttf"));
    add("inter-semibold", include_bytes!("../assets/fonts/Inter-SemiBold.ttf"));
    add("noto-emoji", include_bytes!("../assets/fonts/NotoEmoji.ttf"));
    add("dseg7", include_bytes!("../assets/fonts/DSEG7Classic-Bold.ttf"));

    // egui'nin varsayılan fontları (Ubuntu + ikon/emoji yedekleri) en sonda yedek olarak kalsın.
    let defaults = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let with = |first: &str| -> Vec<String> {
        let mut v = vec![first.to_string(), "noto-emoji".to_string()];
        v.extend(defaults.iter().cloned());
        v
    };
    fonts.families.insert(FontFamily::Proportional, with("inter"));
    fonts.families.insert(FontFamily::Name(BOLD.into()), with("inter-semibold"));
    fonts.families.insert(FontFamily::Name(LCD.into()), vec!["dseg7".into(), "inter".into()]);
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        mono.push("noto-emoji".into());
    }
    ctx.set_fonts(fonts);

    ctx.all_styles_mut(|style| {
        style.text_styles.insert(TextStyle::Heading, bold(22.0));
        style.text_styles.insert(TextStyle::Body, FontId::proportional(14.5));
        style.text_styles.insert(TextStyle::Button, FontId::proportional(14.5));
        style.text_styles.insert(TextStyle::Small, FontId::proportional(11.5));
    });
}
