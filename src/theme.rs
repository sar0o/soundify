//! Temalar: birkaç gömülü tema + ayar dizinindeki `themes/*.json` içindeki kullanıcı temaları.
//!
//! Bir tema dosyası sadece renklerden oluşur (hex). Eksik alanlar varsayılandan gelir,
//! böylece tek satırlık bir tema bile geçerli: `{"name": "Mor", "accent": "#a970ff"}`.

use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};
use serde::Deserialize;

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
                    match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| {
                        serde_json::from_str::<Theme>(&s).map_err(|e| e.to_string())
                    }) {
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

    pub fn apply(&self, ctx: &egui::Context) {
        let mut v = if self.is_light() { Visuals::light() } else { Visuals::dark() };
        let (bg, panel, surface, text, accent) =
            (hex(&self.bg), hex(&self.panel), hex(&self.surface), hex(&self.text), hex(&self.accent));
        v.panel_fill = panel;
        v.window_fill = panel;
        v.extreme_bg_color = bg;
        v.faint_bg_color = surface.gamma_multiply(0.5);
        v.override_text_color = Some(text);
        v.hyperlink_color = accent;
        v.selection.bg_fill = accent.gamma_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0, accent);
        v.slider_trailing_fill = true;
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(6);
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
