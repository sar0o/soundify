//! Chill Vibes'ın kişiselleştirmesi (Ayarlar → Görünüm → Chill Vibes ve üst çubuktaki ⋯).
//!
//! Değerler kv'de `chill_*` anahtarlarıyla durur; açılışta ve her değişiklikte bu iş
//! parçacığının kopyasına yazılır (`ds::look` gibi), çizim her karede buradan okur. Testler
//! ayrı iş parçacıklarında koştuğu için varsayılanlarla (referansın kendisi) çizer.

use eframe::egui::Color32;

/// Vurgu degradesi (oynat düğmesi, logo, seçili simgeler, "Bugün" kartı).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Accent {
    /// Referans: mercan → mor → mavi.
    #[default]
    Sunset,
    Peach,
    Mint,
    Ocean,
    Lavender,
    /// Soundify logosunun dalgaları: mor → camgöbeği → turkuaz.
    Soundify,
    /// Çalan kapağın renklerinden.
    Cover,
}

/// Büyük oynat düğmelerinin dolgusu.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum PlayStyle {
    /// Siyah daire, beyaz simge (referans).
    #[default]
    Ink,
    /// Vurgu degradesi.
    Accent,
}

/// Pencere zemini.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Backdrop {
    /// Beyaz üstünde çalan kapağın renginden pastel bulutlar.
    #[default]
    Cover,
    /// Referansın sabit şeftali → pembe → lila bulutları.
    Fixed,
    /// Düz beyaz.
    Plain,
}

/// Afişte başlığın arkası.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Banner {
    /// Kapak fotoğrafı başlığın yanında, pus ve renk havuzuyla (referans).
    #[default]
    Photo,
    /// Yalnız bulanık kapak.
    Blur,
    /// Kapağın renginden degrade.
    Color,
}

/// Sağ sütun.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Side {
    /// Sık dinlediğin sanatçılar + bugünün özeti (referans).
    #[default]
    Artists,
    /// Sıradaki parçalar.
    UpNext,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Prefs {
    pub accent: Accent,
    pub backdrop: Backdrop,
    pub banner: Banner,
    pub side: Side,
    /// Kart köşesi (22 referans).
    pub radius: f32,
    /// Sıkı tablo satırları (52; referans 65).
    pub compact: bool,
    /// Oynatıcı çubuğunun canlı ayrıntıları: kapakta ekolayzer, oynat halesinin nabzı,
    /// ilerlemenin parıltısı.
    pub live: bool,
    /// Oynatıcı çubuğunda kapağın rengiyle ışıltı.
    pub glow: bool,
    /// Oynat düğmelerinin dolgusu.
    pub play: PlayStyle,
}

impl Default for Prefs {
    fn default() -> Self {
        Self { accent: Accent::default(), backdrop: Backdrop::default(), banner: Banner::default(), side: Side::default(), radius: 22.0, compact: false, live: true, glow: true, play: PlayStyle::default() }
    }
}

thread_local! {
    static PREFS: std::cell::Cell<Prefs> = std::cell::Cell::new(Prefs::default());
}

pub(crate) fn get() -> Prefs {
    PREFS.with(|p| p.get())
}

pub(crate) fn set(p: Prefs) {
    PREFS.with(|c| c.set(p));
}

/// kv anahtarları (ayar dışa aktarımı da bunları taşır).
pub(crate) const KEYS: [&str; 9] = ["chill_vurgu", "chill_zemin", "chill_afis", "chill_sag", "chill_kose", "chill_sik", "chill_canli", "chill_isilti", "chill_oynat"];

impl Accent {
    pub(crate) const ALL: [Accent; 7] = [Accent::Sunset, Accent::Peach, Accent::Mint, Accent::Ocean, Accent::Lavender, Accent::Soundify, Accent::Cover];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Accent::Sunset => "gunbatimi",
            Accent::Peach => "seftali",
            Accent::Mint => "nane",
            Accent::Ocean => "okyanus",
            Accent::Lavender => "lavanta",
            Accent::Soundify => "soundify",
            Accent::Cover => "kapak",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Accent::Sunset => t!("chill.vurgu_gunbatimi"),
            Accent::Peach => t!("chill.vurgu_seftali"),
            Accent::Mint => t!("chill.vurgu_nane"),
            Accent::Ocean => t!("chill.vurgu_okyanus"),
            Accent::Lavender => t!("chill.vurgu_lavanta"),
            Accent::Soundify => t!("chill.vurgu_soundify"),
            Accent::Cover => t!("chill.vurgu_kapak"),
        }
    }

    /// Degradenin üç durağı (sol üst → sağ alt). `Cover` çalan kapağın renginden türer.
    pub(crate) fn stops(self, cover: Option<Color32>) -> [Color32; 3] {
        let rgb = Color32::from_rgb;
        match self {
            Accent::Sunset => [rgb(228, 128, 116), rgb(126, 88, 206), rgb(92, 72, 214)],
            Accent::Peach => [rgb(248, 170, 120), rgb(236, 112, 120), rgb(206, 78, 140)],
            Accent::Mint => [rgb(120, 214, 170), rgb(56, 170, 168), rgb(48, 118, 196)],
            Accent::Ocean => [rgb(96, 196, 236), rgb(64, 120, 226), rgb(76, 72, 200)],
            Accent::Lavender => [rgb(206, 156, 236), rgb(150, 104, 226), rgb(110, 76, 200)],
            Accent::Soundify => [rgb(123, 108, 255), rgb(31, 198, 255), rgb(25, 224, 180)],
            Accent::Cover => match cover {
                Some(c) => {
                    let mut h = eframe::egui::ecolor::Hsva::from(c);
                    h.s = h.s.clamp(0.45, 0.8);
                    h.v = 0.86;
                    let a = Color32::from(h);
                    h.h = (h.h + 0.08).fract();
                    h.v = 0.72;
                    let b = Color32::from(h);
                    h.h = (h.h + 0.08).fract();
                    h.v = 0.62;
                    [a, b, Color32::from(h)]
                }
                None => Accent::Sunset.stops(None),
            },
        }
    }

    /// Haleler ve seçili simgeler için tek renk (degradenin ortası).
    pub(crate) fn mid(self, cover: Option<Color32>) -> Color32 {
        self.stops(cover)[1]
    }
}

macro_rules! keyed {
    ($t:ty, $($v:ident => $k:literal),+ $(,)?) => {
        impl $t {
            pub(crate) fn key(self) -> &'static str {
                match self { $(Self::$v => $k),+ }
            }
            fn from_key(k: &str) -> Option<Self> {
                match k { $($k => Some(Self::$v),)+ _ => None }
            }
        }
    };
}

keyed!(Backdrop, Cover => "kapak", Fixed => "sabit", Plain => "duz");
keyed!(Banner, Photo => "foto", Blur => "bulanik", Color => "renk");
keyed!(Side, Artists => "sanatcilar", UpNext => "siradaki");
keyed!(PlayStyle, Ink => "siyah", Accent => "vurgu");

impl Accent {
    fn from_key(k: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.key() == k)
    }
}

/// kv'den oku (bilinmeyen değer varsayılana döner).
pub(crate) fn load(kv: impl Fn(&str) -> Option<String>) -> Prefs {
    let d = Prefs::default();
    let on = |k: &str, def: bool| kv(k).map_or(def, |v| v == "1");
    Prefs {
        accent: kv("chill_vurgu").and_then(|v| Accent::from_key(&v)).unwrap_or(d.accent),
        backdrop: kv("chill_zemin").and_then(|v| Backdrop::from_key(&v)).unwrap_or(d.backdrop),
        banner: kv("chill_afis").and_then(|v| Banner::from_key(&v)).unwrap_or(d.banner),
        side: kv("chill_sag").and_then(|v| Side::from_key(&v)).unwrap_or(d.side),
        radius: kv("chill_kose").and_then(|v| v.parse::<f32>().ok()).map_or(d.radius, |r| r.clamp(4.0, 28.0)),
        compact: on("chill_sik", d.compact),
        live: on("chill_canli", d.live),
        glow: on("chill_isilti", d.glow),
        play: kv("chill_oynat").and_then(|v| PlayStyle::from_key(&v)).unwrap_or(d.play),
    }
}

/// kv'ye yaz (yalnız değişenler değil, hepsi: dışa aktarım tam olsun).
pub(crate) fn save(p: &Prefs, set: impl Fn(&str, &str)) {
    let b = |v: bool| if v { "1" } else { "0" };
    set("chill_vurgu", p.accent.key());
    set("chill_zemin", p.backdrop.key());
    set("chill_afis", p.banner.key());
    set("chill_sag", p.side.key());
    set("chill_kose", &format!("{}", p.radius.round()));
    set("chill_sik", b(p.compact));
    set("chill_canli", b(p.live));
    set("chill_isilti", b(p.glow));
    set("chill_oynat", p.play.key());
}

/// Kart köşesi.
pub(crate) fn card_r() -> f32 {
    get().radius
}

/// Tablo satırı.
pub(crate) fn row_h() -> f32 {
    if get().compact { 52.0 } else { 65.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_kv() {
        let p = Prefs { accent: Accent::Mint, backdrop: Backdrop::Plain, banner: Banner::Blur, side: Side::UpNext, radius: 10.0, compact: true, live: false, glow: false, play: PlayStyle::Accent };
        let store = std::cell::RefCell::new(std::collections::HashMap::<String, String>::new());
        save(&p, |k, v| {
            store.borrow_mut().insert(k.into(), v.into());
        });
        assert_eq!(store.borrow().len(), KEYS.len());
        assert!(KEYS.iter().all(|k| store.borrow().contains_key(*k)));
        let back = load(|k| store.borrow().get(k).cloned());
        assert_eq!(back, p);
        // Boş kv referansın kendisi.
        assert_eq!(load(|_| None), Prefs::default());
        assert_eq!(load(|k| (k == "chill_kose").then(|| "abc".to_string())), Prefs::default());
    }
}
