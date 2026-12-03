//! Temalar: tek kabuk, değişen eksenler.
//!
//! Eski tema motoru (25 Ekim) her temaya kendi kabuğunu çizdiriyordu; altı kopya yerleşim
//! bakılamaz hale gelip silindi. Burada tema yalnız eksenleri değiştirir: renkler (`ds::Palette`),
//! pencere zemini, malzeme (cam/düz), köşe ölçeği, yoğunluk ve kabuğun birkaç biçimi (gezinme
//! kenarda mı üstte mi, kenar çubuğunda ne var, liste başlığı afişli mi). Sayfalar ve bileşenler
//! aynı kalır; renkleri ve ölçüleri `ds`'den okur.
//!
//! Tek istisna Chill Vibes: üst sekmeli gezinme (`Nav::TopTabs`) seçilince her sayfa
//! `ui::chill` ekranlarıyla çizilir. Orada da yalnız çizim ayrıdır; veri, komut ve eylemler
//! ortak fonksiyonlarda (bkz. `ui/chill/mod.rs`).
//!
//! Yerleşik temalar: Lime (varsayılan; sitenin koyu yeşil paleti), Gece (koyu), Gündüz (açık), Chill Vibes. Kullanıcı temaları
//! `<ayar klasörü>/temalar/*.json` (bkz. `parse` ve `EXAMPLE`); dosya değişince yeniden yüklenir.

use eframe::egui::Color32;

use super::ds::{self, Palette, Theme as Tone};

/// Pencerenin (ana alan) zemini.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) enum Backdrop {
    /// Paletin `bg` rengi.
    #[default]
    Solid,
    /// Üç duraklı degrade; açı derece (0 = soldan sağa, 90 = yukarıdan aşağı).
    Gradient { stops: [Color32; 3], angle: f32 },
}

/// Oynatıcı çubuğu ve yüzen yüzeylerin malzemesi.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Material {
    #[default]
    Glass,
    Flat,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Density {
    #[default]
    Comfortable,
    Compact,
}

/// Ana gezinme: kenar çubuğunda (Gece) ya da üst çubukta sekmeler (Chill Vibes).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Nav {
    #[default]
    Sidebar,
    TopTabs,
}

/// Kenar çubuğunun içeriği: gezinme + kütüphane + listeler, ya da yalnız listeler (kapaklı).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum SidebarStyle {
    #[default]
    Full,
    LibraryOnly,
}

/// Liste/albüm sayfasının başı: kapak + yazı, ya da kapaktan geniş afiş.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum ListHeader {
    #[default]
    Plain,
    Hero,
}

/// Temanın renk dışı eksenleri (kopyalanabilir; `ds` her karede okur).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Look {
    pub backdrop: Backdrop,
    pub material: Material,
    /// Köşe yarıçaplarının çarpanı (1 = Gece).
    pub radius: f32,
    pub density: Density,
    pub nav: Nav,
    pub sidebar: SidebarStyle,
    pub list_header: ListHeader,
    /// Vurgu degradesinin ikinci durağı (oynat düğmesi, afiş); yoksa düz vurgu.
    pub accent2: Option<Color32>,
}

impl Default for Look {
    fn default() -> Self {
        Self { backdrop: Backdrop::Solid, material: Material::Glass, radius: 1.0, density: Density::Comfortable, nav: Nav::Sidebar, sidebar: SidebarStyle::Full, list_header: ListHeader::Plain, accent2: None }
    }
}

/// Bir tema.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Theme {
    /// Kayıt anahtarı (kv `tema`): yerleşiklerde "gece"/"gunduz"/"chill", kullanıcınınkinde
    /// "dosya:<ad>".
    pub id: String,
    pub name: String,
    pub palette: Palette,
    pub look: Look,
    pub builtin: bool,
}

impl Theme {
    pub(crate) fn light(&self) -> bool {
        self.palette.theme == Tone::Light
    }
}

pub(crate) const GECE: &str = "gece";
pub(crate) const GUNDUZ: &str = "gunduz";
pub(crate) const CHILL: &str = "chill";
pub(crate) const LIME: &str = "lime";

/// Lime (varsayılan): sitenin görünümü. Yeşile çalan koyu zemin, üstten süzülen limon ışığı, limon
/// tonlu simgeler ve seçili menü, daha yuvarlak kartlar, misket limonu → açık limon oynat düğmesi.
/// Gece'den yalnız renkle değil biçimle de ayrılır (Gece: düz siyah, Spotify yeşili, sade başlık).
const LIME_PALETTE: Palette = Palette {
    theme: Tone::Dark,
    bg: Color32::from_rgb(9, 11, 6),
    sidebar: Color32::from_rgb(14, 18, 9),
    surface: Color32::from_rgb(21, 27, 14),
    panel: Color32::from_rgb(17, 22, 11),
    item: Color32::from_rgb(28, 36, 18),
    hover: Color32::from_rgb(40, 53, 24),
    active: Color32::from_rgb(38, 54, 18),
    well: Color32::from_rgb(40, 50, 27),
    circle: Color32::from_rgb(29, 39, 17),
    popup: Color32::from_rgb(25, 32, 17),
    text: Color32::from_rgb(238, 243, 228),
    text2: Color32::from_rgb(170, 180, 152),
    text3: Color32::from_rgb(118, 128, 100),
    label: Color32::from_rgb(150, 162, 128),
    icon: Color32::from_rgb(196, 226, 150),
    border: Color32::from_rgb(46, 58, 32),
    divider: Color32::from_rgb(34, 43, 24),
    track: Color32::from_rgb(58, 72, 40),
    green: Color32::from_rgb(141, 198, 63),
    danger: Color32::from_rgb(241, 94, 108),
    warn: Color32::from_rgb(240, 180, 60),
    focus: Color32::from_rgb(200, 242, 122),
    soundcloud: Color32::from_rgb(255, 122, 26),
};

const LIME_LOOK: Look = Look {
    backdrop: Backdrop::Gradient { stops: [Color32::from_rgb(30, 42, 12), Color32::from_rgb(12, 16, 8), Color32::from_rgb(8, 10, 6)], angle: 90.0 },
    material: Material::Glass,
    radius: 1.3,
    density: Density::Comfortable,
    nav: Nav::Sidebar,
    sidebar: SidebarStyle::Full,
    list_header: ListHeader::Plain,
    accent2: Some(Color32::from_rgb(200, 242, 122)),
};

/// Chill Vibes (design/refs/2-chill-vibes.webp): şeftali → pembe → lila degrade zemin, üstünde
/// buzlu beyaz kartlar; siyah oynat düğmesi. Vurgu (`green`/`accent2`) Chill kişiselleştirmesinden gelir
/// (bkz. `ui::theme_parts`, varsayılan mercan → mor → mavi). Kenar çubuğu zeminin üstünde saydam.
const CHILL_PALETTE: Palette = Palette {
    theme: Tone::Light,
    bg: Color32::from_rgb(244, 230, 234),
    sidebar: Color32::from_rgba_premultiplied(0, 0, 0, 0),
    surface: Color32::from_rgba_premultiplied(229, 227, 233, 235),
    panel: Color32::from_rgba_premultiplied(222, 218, 226, 228),
    item: Color32::from_rgb(232, 229, 236),
    hover: Color32::from_rgb(222, 219, 228),
    active: Color32::from_rgb(214, 211, 220),
    well: Color32::from_rgb(222, 219, 228),
    circle: Color32::from_rgba_premultiplied(228, 226, 232, 235),
    popup: Color32::from_rgb(252, 251, 253),
    text: Color32::from_rgb(22, 21, 26),
    text2: Color32::from_rgb(96, 94, 104),
    text3: Color32::from_rgb(140, 137, 148),
    label: Color32::from_rgb(100, 98, 108),
    icon: Color32::from_rgb(40, 39, 46),
    border: Color32::from_rgb(218, 214, 224),
    divider: Color32::from_rgb(220, 216, 226),
    track: Color32::from_rgb(200, 196, 208),
    green: Color32::from_rgb(124, 82, 236),
    danger: Color32::from_rgb(214, 56, 72),
    warn: Color32::from_rgb(196, 128, 16),
    focus: Color32::from_rgb(96, 64, 210),
    soundcloud: Color32::from_rgb(240, 100, 0),
};

const CHILL_LOOK: Look = Look {
    backdrop: Backdrop::Gradient { stops: [Color32::from_rgb(252, 216, 196), Color32::from_rgb(240, 208, 224), Color32::from_rgb(208, 206, 246)], angle: 40.0 },
    material: Material::Glass,
    radius: 1.15,
    density: Density::Comfortable,
    nav: Nav::TopTabs,
    sidebar: SidebarStyle::LibraryOnly,
    list_header: ListHeader::Hero,
    accent2: Some(Color32::from_rgb(72, 112, 238)),
};

/// Yerleşik temalar.
pub(crate) fn builtins() -> Vec<Theme> {
    vec![
        Theme { id: LIME.into(), name: t!("tema.lime").into(), palette: LIME_PALETTE, look: LIME_LOOK, builtin: true },
        Theme { id: GECE.into(), name: t!("tema.gece").into(), palette: ds::DARK, look: Look::default(), builtin: true },
        Theme { id: GUNDUZ.into(), name: t!("tema.gunduz").into(), palette: ds::LIGHT, look: Look::default(), builtin: true },
        Theme { id: CHILL.into(), name: t!("tema.chill").into(), palette: CHILL_PALETTE, look: CHILL_LOOK, builtin: true },
    ]
}

/// Kullanıcı temalarının klasörü.
pub(crate) fn user_dir() -> std::path::PathBuf {
    crate::config_dir().join("temalar")
}

/// Klasördeki bütün `.json` temaları (bozuk dosya günlüğe yazılır, atlanır). Ada göre sıralı.
pub(crate) fn load_user(dir: &std::path::Path) -> Vec<Theme> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<Theme> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json")))
        .filter_map(|p| {
            let stem = p.file_stem()?.to_string_lossy().to_string();
            let text = std::fs::read_to_string(&p).ok()?;
            match parse(&text, &format!("dosya:{stem}"), &stem) {
                Ok(t) => Some(t),
                Err(e) => {
                    log::warn!("tema dosyası okunamadı ({}): {e}", p.display());
                    None
                }
            }
        })
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

/// Klasördeki dosyaların değişiklik izi (yeniden yüklemek için).
pub(crate) fn dir_stamp(dir: &std::path::Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut v: Vec<(String, u64, u64)> = rd
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64;
                Some((e.file_name().to_string_lossy().to_string(), t, m.len()))
            })
            .collect();
        v.sort();
        v.hash(&mut h);
    }
    h.finish()
}

/// "#rrggbb" ya da "#rrggbbaa".
pub(crate) fn parse_hex(s: &str) -> Option<Color32> {
    let s = s.trim().strip_prefix('#')?;
    let b = |i: usize| u8::from_str_radix(s.get(i..i + 2)?, 16).ok();
    match s.len() {
        6 => Some(Color32::from_rgb(b(0)?, b(2)?, b(4)?)),
        8 => Some(Color32::from_rgba_unmultiplied(b(0)?, b(2)?, b(4)?, b(6)?)),
        _ => None,
    }
}

pub(crate) fn hex(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
}

/// Paletin alanlarına adıyla erişim (JSON'daki "renkler" anahtarları alan adlarıdır).
fn palette_field<'a>(p: &'a mut Palette, key: &str) -> Option<&'a mut Color32> {
    Some(match key {
        "bg" => &mut p.bg,
        "sidebar" => &mut p.sidebar,
        "surface" => &mut p.surface,
        "panel" => &mut p.panel,
        "item" => &mut p.item,
        "hover" => &mut p.hover,
        "active" => &mut p.active,
        "well" => &mut p.well,
        "circle" => &mut p.circle,
        "popup" => &mut p.popup,
        "text" => &mut p.text,
        "text2" => &mut p.text2,
        "text3" => &mut p.text3,
        "label" => &mut p.label,
        "icon" => &mut p.icon,
        "border" => &mut p.border,
        "divider" => &mut p.divider,
        "track" => &mut p.track,
        "accent" | "green" => &mut p.green,
        "danger" => &mut p.danger,
        "warn" => &mut p.warn,
        "focus" => &mut p.focus,
        "soundcloud" => &mut p.soundcloud,
        _ => return None,
    })
}

pub(crate) const PALETTE_KEYS: [&str; 23] = [
    "bg", "sidebar", "surface", "panel", "item", "hover", "active", "well", "circle", "popup", "text", "text2", "text3", "label", "icon", "border", "divider", "track", "accent", "danger", "warn", "focus", "soundcloud",
];

/// Tema dosyası. Bütün alanlar isteğe bağlı; verilmeyenler "taban"dan gelir.
///
/// ```json
/// {
///   "ad": "Gece mavisi",
///   "taban": "gece",                      // gece | gunduz | chill
///   "renkler": { "bg": "#0b0e14", "accent": "#5aa9ff", "sidebar": "#0f131bcc" },
///   "vurgu2": "#9b6bff",                  // vurgu degradesinin ikinci rengi
///   "zemin": { "degrade": ["#ffd9c7", "#f6cde0", "#d9d2f7"], "aci": 135 },
///   "malzeme": "cam",                     // cam | duz
///   "kose": 1.2,                          // köşe yarıçapı çarpanı (0.5–2)
///   "yogunluk": "rahat",                  // rahat | sik
///   "gezinme": "kenar",                   // kenar | ust
///   "kenar": "tam",                       // tam | kutuphane
///   "liste_basi": "duz"                   // duz | afis
/// }
/// ```
pub(crate) fn parse(text: &str, id: &str, fallback_name: &str) -> Result<Theme, String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let o = v.as_object().ok_or("tema bir JSON nesnesi olmalı")?;
    let base = match o.get("taban").and_then(|b| b.as_str()) {
        None | Some("gece") => builtin(GECE),
        Some("gunduz") => builtin(GUNDUZ),
        Some("chill") => builtin(CHILL),
        Some("lime") => builtin(LIME),
        Some(b) => return Err(format!("bilinmeyen taban \"{b}\"")),
    };
    let mut t = Theme { id: id.to_string(), name: o.get("ad").and_then(|n| n.as_str()).unwrap_or(fallback_name).to_string(), builtin: false, ..base };
    if let Some(r) = o.get("renkler") {
        let r = r.as_object().ok_or("\"renkler\" bir nesne olmalı")?;
        for (k, v) in r {
            let c = v.as_str().and_then(parse_hex).ok_or_else(|| format!("\"{k}\" rengi okunamadı (#rrggbb ya da #rrggbbaa)"))?;
            *palette_field(&mut t.palette, k).ok_or_else(|| format!("bilinmeyen renk \"{k}\""))? = c;
        }
    }
    if let Some(a) = o.get("acik").and_then(|a| a.as_bool()) {
        t.palette.theme = if a { Tone::Light } else { Tone::Dark };
    }
    let word = |k: &str| o.get(k).and_then(|x| x.as_str());
    if let Some(c) = word("vurgu2") {
        t.look.accent2 = Some(parse_hex(c).ok_or("\"vurgu2\" okunamadı")?);
    }
    if let Some(z) = o.get("zemin") {
        if z.as_str() == Some("duz") {
            t.look.backdrop = Backdrop::Solid;
        } else {
            let stops = z.get("degrade").and_then(|d| d.as_array()).ok_or("\"zemin\": { \"degrade\": [3 renk] } olmalı")?;
            let cs: Vec<Color32> = stops.iter().filter_map(|s| s.as_str().and_then(parse_hex)).collect();
            if cs.len() < 2 {
                return Err("\"degrade\" en az iki renk ister".into());
            }
            let stops = [cs[0], cs[cs.len() / 2], cs[cs.len() - 1]];
            let angle = z.get("aci").and_then(|a| a.as_f64()).unwrap_or(135.0) as f32;
            t.look.backdrop = Backdrop::Gradient { stops, angle };
        }
    }
    match word("malzeme") {
        Some("cam") => t.look.material = Material::Glass,
        Some("duz") => t.look.material = Material::Flat,
        Some(m) => return Err(format!("bilinmeyen malzeme \"{m}\"")),
        None => {}
    }
    if let Some(k) = o.get("kose").and_then(|k| k.as_f64()) {
        t.look.radius = (k as f32).clamp(0.5, 2.0);
    }
    match word("yogunluk") {
        Some("rahat") => t.look.density = Density::Comfortable,
        Some("sik") => t.look.density = Density::Compact,
        Some(d) => return Err(format!("bilinmeyen yoğunluk \"{d}\"")),
        None => {}
    }
    match word("gezinme") {
        Some("kenar") => t.look.nav = Nav::Sidebar,
        Some("ust") => t.look.nav = Nav::TopTabs,
        Some(d) => return Err(format!("bilinmeyen gezinme \"{d}\"")),
        None => {}
    }
    match word("kenar") {
        Some("tam") => t.look.sidebar = SidebarStyle::Full,
        Some("kutuphane") => t.look.sidebar = SidebarStyle::LibraryOnly,
        Some(d) => return Err(format!("bilinmeyen kenar \"{d}\"")),
        None => {}
    }
    match word("liste_basi") {
        Some("duz") => t.look.list_header = ListHeader::Plain,
        Some("afis") => t.look.list_header = ListHeader::Hero,
        Some(d) => return Err(format!("bilinmeyen liste başı \"{d}\"")),
        None => {}
    }
    Ok(t)
}

/// Yerleşik tema (yoksa Gece).
pub(crate) fn builtin(id: &str) -> Theme {
    let all = builtins();
    let i = all.iter().position(|t| t.id == id).or_else(|| all.iter().position(|t| t.id == GECE)).unwrap_or(0);
    all.into_iter().nth(i).expect("yerleşik tema")
}

/// "Örnek tema oluştur": o anki temanın bütün renkleriyle düzenlenebilir bir dosya.
pub(crate) fn example(from: &Theme) -> String {
    let p = from.palette;
    let mut colors = serde_json::Map::new();
    let mut pp = p;
    for k in PALETTE_KEYS {
        if let Some(c) = palette_field(&mut pp, k) {
            colors.insert(k.to_string(), serde_json::Value::String(hex(*c)));
        }
    }
    let mut o = serde_json::Map::new();
    o.insert("ad".into(), format!("{} (kopya)", from.name).into());
    o.insert("taban".into(), (if from.light() { GUNDUZ } else if from.id == LIME { LIME } else { GECE }).into());
    o.insert("acik".into(), from.light().into());
    o.insert("renkler".into(), serde_json::Value::Object(colors));
    if let Some(a2) = from.look.accent2 {
        o.insert("vurgu2".into(), hex(a2).into());
    }
    match from.look.backdrop {
        Backdrop::Solid => {
            o.insert("zemin".into(), "duz".into());
        }
        Backdrop::Gradient { stops, angle } => {
            o.insert("zemin".into(), serde_json::json!({ "degrade": stops.iter().map(|c| hex(*c)).collect::<Vec<_>>(), "aci": angle }));
        }
    }
    o.insert("malzeme".into(), (if from.look.material == Material::Flat { "duz" } else { "cam" }).into());
    o.insert("kose".into(), serde_json::json!(from.look.radius));
    o.insert("yogunluk".into(), (if from.look.density == Density::Compact { "sik" } else { "rahat" }).into());
    o.insert("gezinme".into(), (if from.look.nav == Nav::TopTabs { "ust" } else { "kenar" }).into());
    o.insert("kenar".into(), (if from.look.sidebar == SidebarStyle::LibraryOnly { "kutuphane" } else { "tam" }).into());
    o.insert("liste_basi".into(), (if from.look.list_header == ListHeader::Hero { "afis" } else { "duz" }).into());
    serde_json::to_string_pretty(&serde_json::Value::Object(o)).unwrap_or_default()
}

/// Vurgu seçimi (kv `vurgu`): tema varsayılanı, kapaktan ya da sabit renk.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) enum AccentPref {
    #[default]
    Theme,
    Cover,
    Fixed(Color32),
}

impl AccentPref {
    pub(crate) fn from_kv(v: Option<&str>) -> Self {
        match v {
            Some("kapak") => Self::Cover,
            Some(h) => parse_hex(h).map(Self::Fixed).unwrap_or_default(),
            None => Self::Theme,
        }
    }

    pub(crate) fn key(self) -> String {
        match self {
            Self::Theme => String::new(),
            Self::Cover => "kapak".into(),
            Self::Fixed(c) => hex(c),
        }
    }
}

/// Hazır vurgu renkleri (Ayarlar → Görünüm).
pub(crate) const ACCENTS: [Color32; 8] = [
    Color32::from_rgb(30, 215, 96),
    Color32::from_rgb(90, 169, 255),
    Color32::from_rgb(155, 107, 255),
    Color32::from_rgb(255, 92, 170),
    Color32::from_rgb(255, 99, 72),
    Color32::from_rgb(255, 176, 32),
    Color32::from_rgb(32, 208, 196),
    Color32::from_rgb(235, 235, 240),
];

/// Bir rengi vurgu olarak kullanılabilir yap: zeminde seçilsin (koyuda parlak, açıkta derin),
/// fazla soluksa doygunlaştır.
pub(crate) fn accent_from(c: Color32, light: bool) -> Color32 {
    let mut h = eframe::egui::ecolor::Hsva::from(c);
    if h.s > 0.12 {
        h.s = h.s.clamp(0.45, 0.9);
    }
    h.v = if light { h.v.clamp(0.42, 0.66) } else { h.v.clamp(0.72, 0.95) };
    h.a = 1.0;
    Color32::from(h)
}

/// Vurgunun üstündeki yazı/ikon: açık vurguda siyah, koyuda beyaz.
pub(crate) fn on(c: Color32) -> Color32 {
    let [r, g, b, _] = c.to_srgba_unmultiplied().map(|x| x as f32 / 255.0);
    if 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.45 { Color32::BLACK } else { Color32::WHITE }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        for c in [Color32::from_rgb(1, 2, 3), Color32::from_rgba_unmultiplied(250, 128, 0, 128)] {
            let back = parse_hex(&hex(c)).unwrap();
            assert_eq!(back.to_srgba_unmultiplied(), c.to_srgba_unmultiplied());
        }
        assert!(parse_hex("123456").is_none() && parse_hex("#12345").is_none());
    }

    #[test]
    fn theme_file_overrides_its_base() {
        let t = parse(r##"{"ad":"Mavi","taban":"gunduz","renkler":{"accent":"#5aa9ff","sidebar":"#ffffff80"},"zemin":{"degrade":["#ff0000","#00ff00","#0000ff"],"aci":90},"kose":3,"yogunluk":"sik","gezinme":"ust","liste_basi":"afis"}"##, "dosya:mavi", "mavi").unwrap();
        assert_eq!(t.name, "Mavi");
        assert!(t.light(), "taban açık");
        assert_eq!(t.palette.green, Color32::from_rgb(90, 169, 255));
        assert_eq!(t.palette.bg, ds::LIGHT.bg, "verilmeyen renk tabandan");
        assert_eq!(t.palette.sidebar.a(), 128);
        assert!(matches!(t.look.backdrop, Backdrop::Gradient { angle, .. } if angle == 90.0));
        assert_eq!(t.look.radius, 2.0, "köşe sınırlanır");
        assert_eq!((t.look.density, t.look.nav, t.look.list_header), (Density::Compact, Nav::TopTabs, ListHeader::Hero));
    }

    #[test]
    fn bad_files_say_why() {
        assert!(parse("[]", "x", "x").unwrap_err().contains("nesne"));
        assert!(parse(r#"{"renkler":{"bg":"mavi"}}"#, "x", "x").unwrap_err().contains("bg"));
        assert!(parse(r##"{"renkler":{"zemin":"#000000"}}"##, "x", "x").unwrap_err().contains("bilinmeyen renk"));
        assert!(parse(r#"{"gezinme":"yan"}"#, "x", "x").unwrap_err().contains("gezinme"));
    }

    #[test]
    fn example_parses_back_to_the_same_theme() {
        crate::i18n::set_thread_lang(Some("tr"));
        for base in builtins() {
            let t = parse(&example(&base), "dosya:k", "k").unwrap();
            assert_eq!(t.palette.bg, base.palette.bg);
            assert_eq!(t.palette.green, base.palette.green);
            assert_eq!(t.look, base.look);
        }
    }

    #[test]
    fn accent_stays_visible() {
        let pale = Color32::from_rgb(250, 250, 200);
        let dark = accent_from(pale, true);
        assert!(eframe::egui::ecolor::Hsva::from(dark).v <= 0.67, "açık temada vurgu koyulaşır");
        let dim = accent_from(Color32::from_rgb(20, 10, 60), false);
        assert!(eframe::egui::ecolor::Hsva::from(dim).v >= 0.71, "koyu temada vurgu parlar");
        assert_eq!(on(Color32::from_rgb(30, 215, 96)), Color32::BLACK);
        assert_eq!(on(Color32::from_rgb(60, 20, 140)), Color32::WHITE);
    }
}
