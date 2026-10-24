//! Tema motoru: renkler + yerleşim + oynatıcı skin'i + malzeme + arka plan.
//!
//! Temalar gömülü gelir ya da ayar dizinindeki `themes/*.json` dosyalarından okunur. Her alanın
//! varsayılanı var; tek satırlık bir tema bile geçerli: `{"name": "Mor", "accent": "#a970ff"}`.
//! Yerleşim ve malzeme bağımsız: aynı yerleşim farklı malzemelerle, aynı renkler farklı
//! yerleşimlerle kullanılabilir.

use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};
use serde::Deserialize;

/// Bileşenlerin ekrandaki dizilişi. Klasik dışındakiler Faz 2'de geliyor; o zamana dek Klasik çizilir.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutKind {
    #[default]
    Classic,
    Editorial,
    Glass,
    Pastel,
    Device,
    Focus,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerSkin {
    #[default]
    Bar,
    Waveform,
    Pill,
    Lcd,
    Vinyl,
    Focus,
}

/// Panellerin yüzeyi. Faz 6'da Hextech (LoL) eklenecek.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Material {
    #[default]
    Flat,
    /// Arka planın bulanık hali üstünde yarı saydam panel (sahte backdrop blur).
    Glass,
    /// Zeminle aynı renk, iki yumuşak gölgeyle kabartılmış.
    Neumorphic,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Background {
    #[default]
    Solid,
    /// Dikeyde iki renk arası geçiş (açı derece: 0 = yukarıdan aşağı).
    Gradient { from: String, to: String, #[serde(default)] angle: f32 },
    /// Çalan parçanın kapağı, bulanık ve karartılmış. Kapak yoksa gradyana düşer.
    AlbumArt {
        #[serde(default = "default_dim")]
        dim: f32,
    },
}

fn default_dim() -> f32 {
    0.45
}

fn default_radius() -> f32 {
    6.0
}

#[derive(Clone, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub name: String,
    pub bg: String,
    pub panel: String,
    pub surface: String,
    pub text: String,
    pub subtext: String,
    pub accent: String,
    /// Satırlarda kaynak rozeti renkleri.
    pub spotify: String,
    pub soundcloud: String,
    pub layout: LayoutKind,
    pub player: PlayerSkin,
    pub material: Material,
    pub background: Background,
    #[serde(default = "default_radius")]
    pub radius: f32,
    /// Vurgu rengi çalan parçanın kapağından alınsın (Spotify'ın renkli arka planları gibi).
    pub dynamic_accent: bool,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            name: "Gece".into(),
            bg: "#121214".into(),
            panel: "#18181b".into(),
            surface: "#26262b".into(),
            text: "#ececf1".into(),
            subtext: "#9a9aa5".into(),
            accent: "#7c9cff".into(),
            spotify: "#1ed760".into(),
            soundcloud: "#ff7a1a".into(),
            layout: LayoutKind::Classic,
            player: PlayerSkin::Bar,
            material: Material::Flat,
            background: Background::Solid,
            radius: default_radius(),
            dynamic_accent: false,
        }
    }
}

pub fn hex(s: &str) -> Color32 {
    Color32::from_hex(s).unwrap_or(Color32::MAGENTA)
}

impl Theme {
    pub fn builtins() -> Vec<Theme> {
        let t = |name: &str, bg: &str, panel: &str, surface: &str, text: &str, sub: &str, accent: &str| Theme {
            name: name.into(),
            bg: bg.into(),
            panel: panel.into(),
            surface: surface.into(),
            text: text.into(),
            subtext: sub.into(),
            accent: accent.into(),
            ..Default::default()
        };
        vec![
            Theme::default(),
            t("Kömür", "#0b0b0b", "#101010", "#1c1c1c", "#f2f2f2", "#8c8c8c", "#e0e0e0"),
            t("Gün batımı", "#1a1016", "#22141c", "#34202b", "#fbe9ef", "#c59aab", "#ff8a65"),
            t("Orman", "#0e1512", "#131d18", "#1f2e26", "#e6f2ea", "#8fb09b", "#7bd88f"),
            t("Kâğıt", "#f4f1ea", "#ebe6db", "#ded7c8", "#2a2620", "#7a7266", "#b4532a"),
            // Motorun cam malzemesi ve kapak arka planı için deneme; Faz 2'de visionOS teması bunu tamamlar.
            Theme {
                name: "Buzlu cam (deneme)".into(),
                bg: "#101016".into(),
                panel: "#1c1c26".into(),
                surface: "#ffffff22".into(),
                text: "#f5f5fa".into(),
                subtext: "#c6c6d4".into(),
                accent: "#9fb4ff".into(),
                material: Material::Glass,
                background: Background::AlbumArt { dim: 0.35 },
                radius: 14.0,
                dynamic_accent: true,
                ..Default::default()
            },
        ]
    }

    pub fn load_all() -> Vec<Theme> {
        let mut all = Self::builtins();
        let dir = crate::config_dir().join("themes");
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| x == "json") {
                    match std::fs::read_to_string(&p)
                        .map_err(|e| e.to_string())
                        .and_then(|s| serde_json::from_str::<Theme>(&s).map_err(|e| e.to_string()))
                    {
                        Ok(t) => all.push(t),
                        Err(e) => log::warn!("tema okunamadı {}: {e}", p.display()),
                    }
                }
            }
        }
        all
    }

    pub fn is_light(&self) -> bool {
        let c = hex(&self.bg);
        (c.r() as u32 + c.g() as u32 + c.b() as u32) > 3 * 128
    }

    /// egui görünümünü uygular. `accent` verilirse temanınkinin yerine geçer (kapaktan alınan renk).
    pub fn apply(&self, ctx: &egui::Context, accent: Option<Color32>) {
        let mut v = if self.is_light() { Visuals::light() } else { Visuals::dark() };
        let (bg, panel, surface, text) = (hex(&self.bg), hex(&self.panel), hex(&self.surface), hex(&self.text));
        let accent = accent.unwrap_or_else(|| hex(&self.accent));
        let r = CornerRadius::same(self.radius.round().clamp(0.0, 255.0) as u8);
        v.panel_fill = panel;
        v.window_fill = panel;
        v.extreme_bg_color = bg;
        v.faint_bg_color = surface.gamma_multiply(0.5);
        v.override_text_color = Some(text);
        v.hyperlink_color = accent;
        v.selection.bg_fill = accent.gamma_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0, accent);
        v.slider_trailing_fill = true;
        v.window_corner_radius = r;
        v.menu_corner_radius = r;
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same((self.radius * 0.7).round() as u8);
        }
        v.widgets.inactive.bg_fill = surface;
        v.widgets.inactive.weak_bg_fill = surface;
        v.widgets.hovered.weak_bg_fill = surface.gamma_multiply(1.3);
        v.widgets.hovered.bg_fill = accent.gamma_multiply(0.6);
        v.widgets.active.bg_fill = accent;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, surface);
        ctx.set_visuals(v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_color_only_themes_still_parse() {
        let t: Theme = serde_json::from_str(r##"{"name": "Mor", "accent": "#a970ff"}"##).unwrap();
        assert_eq!(t.layout, LayoutKind::Classic);
        assert_eq!(t.material, Material::Flat);
        assert_eq!(t.background, Background::Solid);
        assert_eq!(t.bg, Theme::default().bg, "eksik renkler varsayılandan gelmeli");
    }

    #[test]
    fn full_theme_parses() {
        let t: Theme = serde_json::from_str(
            r##"{"name": "X", "layout": "glass", "player": "pill", "material": "neumorphic",
                "background": {"type": "gradient", "from": "#ffd1b3", "to": "#c9c5ff"},
                "radius": 16, "dynamic_accent": true}"##,
        )
        .unwrap();
        assert_eq!(t.layout, LayoutKind::Glass);
        assert_eq!(t.player, PlayerSkin::Pill);
        assert_eq!(t.material, Material::Neumorphic);
        assert!(matches!(t.background, Background::Gradient { .. }));
        assert!(t.dynamic_accent);
    }
}
