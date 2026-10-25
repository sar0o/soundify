//! Tema motoru: renkler + yerleşim + oynatıcı skin'i + malzeme + arka plan.
//!
//! Temalar gömülü gelir ya da ayar dizinindeki `themes/*.json` dosyalarından okunur. Her alanın
//! varsayılanı var; tek satırlık bir tema bile geçerli: `{"name": "Mor", "accent": "#a970ff"}`.
//! Yerleşim ve malzeme bağımsız: aynı yerleşim farklı malzemelerle, aynı renkler farklı
//! yerleşimlerle kullanılabilir.

use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};
use serde::Deserialize;

/// Bileşenlerin ekrandaki dizilişi; her biri bir referans tasarımın birebir karşılığı
/// (design/refs/). Hepsi aynı veriyi ve aynı ortak sayfaları kullanır.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutKind {
    /// Koyu "Made for you" (varsayılan): kenar çubuğu, büyük kartlar, yüzen Etkinlik paneli.
    #[default]
    Gece,
    /// Pastel "Chill Vibes": üst sekmeler, kahraman başlıklı tablo, Top Artists.
    Chill,
    /// visionOS cam: yüzen cam pencere, ikon rayı, Now Playing + Queue, hap oynatıcı.
    Glass,
    /// Muzes: mor kahraman bant, sanatçı kartları, dalga formlu oynatıcı.
    Muzes,
    /// Radyo cihazı: neumorphic, LCD ekran, ses düğmesi, vinil öneriler.
    Radio,
    /// Odak: tam ekran akışkan arka plan, sayaç, sade kontroller.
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
        // Varsayılan "Gece": design/refs/0-varsayilan.md
        Self {
            name: "Gece".into(),
            bg: "#0b0b0c".into(),
            panel: "#121212".into(),
            surface: "#1c1c1c".into(),
            text: "#ffffff".into(),
            subtext: "#9a9a9a".into(),
            accent: "#1ed760".into(),
            spotify: "#1ed760".into(),
            soundcloud: "#ff7a1a".into(),
            layout: LayoutKind::Gece,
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
        let base = |name: &str, layout: LayoutKind| Theme { name: name.into(), layout, ..Default::default() };
        vec![
            Theme::default(),
            Theme {
                bg: "#f3e3e2".into(),
                panel: "#ffffff73".into(),
                surface: "#ffffff99".into(),
                text: "#17171c".into(),
                subtext: "#6e6a78".into(),
                accent: "#7c5cff".into(),
                spotify: "#1aa34a".into(),
                soundcloud: "#e8650f".into(),
                background: Background::Gradient { from: "#f8d8c8".into(), to: "#d6d2f7".into(), angle: 35.0 },
                radius: 16.0,
                ..base("Chill Vibes", LayoutKind::Chill)
            },
            Theme {
                bg: "#2a2a2e".into(),
                panel: "#6e6e7466".into(),
                surface: "#ffffff1f".into(),
                text: "#ffffff".into(),
                subtext: "#d4d4dc".into(),
                accent: "#ffffff".into(),
                material: Material::Glass,
                background: Background::AlbumArt { dim: 0.25 },
                radius: 28.0,
                dynamic_accent: false,
                ..base("Cam", LayoutKind::Glass)
            },
            Theme {
                bg: "#1c1f3c".into(),
                panel: "#141631".into(),
                surface: "#262a4f".into(),
                text: "#ffffff".into(),
                subtext: "#a9abc9".into(),
                accent: "#9d3fd6".into(),
                radius: 14.0,
                ..base("Muzes", LayoutKind::Muzes)
            },
            Theme {
                bg: "#ebebee".into(),
                panel: "#f2f2f4".into(),
                surface: "#e3e3e8".into(),
                text: "#1b1b22".into(),
                subtext: "#8d8d98".into(),
                accent: "#f25022".into(),
                material: Material::Neumorphic,
                radius: 22.0,
                ..base("Radyo", LayoutKind::Radio)
            },
            Theme {
                bg: "#190f22".into(),
                panel: "#24152f".into(),
                surface: "#ffffff1a".into(),
                text: "#ffffff".into(),
                subtext: "#cbbfd8".into(),
                accent: "#ff5c93".into(),
                radius: 12.0,
                ..base("Odak", LayoutKind::Focus)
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
        assert_eq!(t.layout, LayoutKind::Gece);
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
