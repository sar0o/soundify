//! Simgeler: Phosphor ikon fontu (MIT, assets/fonts/Phosphor-LICENSE.txt). Hepsi aynı çizgi
//! kalınlığında ve aynı ızgarada çizildiği için arayüzde boyları ve ağırlıkları tutarlı.
//! Dolu hâller (kalp, oynat) "Fill" kesiminden gelir.
//!
//! Phosphor glifleri 1024 birimlik kare içinde ortalı (yükseliş 960, iniş 64): galeri satırının
//! ortası glifin ortası. Bu yüzden `paint` glifi verilen dikdörtgenin tam ortasına koyar.

use eframe::egui::{self, Align2, Color32, FontFamily, FontId, Rect, vec2};

pub const FAMILY: &str = "phosphor";
pub const FAMILY_FILL: &str = "phosphor-fill";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Play,
    Pause,
    Prev,
    Next,
    Shuffle,
    Repeat,
    RepeatOne,
    Volume,
    VolumeLow,
    Mute,
    Home,
    Search,
    Browse,
    Radio,
    Stats,
    Settings,
    Back,
    Forward,
    ChevronDown,
    ChevronRight,
    ChevronUp,
    Plus,
    PlusCircle,
    Close,
    Minimize,
    Maximize,
    Heart,
    HeartFill,
    Devices,
    Speaker,
    Lock,
    Unlock,
    Friends,
    User,
    UserPlus,
    UserCheck,
    Dots,
    List,
    Queue,
    Clock,
    History,
    Note,
    Notes,
    Playlist,
    Disc,
    Waveform,
    Sidebar,
    Check,
    CheckCircle,
    Info,
    Warning,
    Edit,
    Trash,
    Copy,
    Link,
    External,
    Refresh,
    Sparkle,
    Fire,
    Stack,
    Grid,
    Keyboard,
    Folder,
    Broom,
    Headphones,
    Monitor,
    Phone,
    Television,
    Bluetooth,
    Logout,
    Drag,
    Expand,
    SortUp,
    SortDown,
    Spinner,
    Cloud,
    Verified,
    MapPin,
    /// Raptiye (sabitle).
    PushPin,
    Lyrics,
    Moon,
    Timer,
    Calendar,
    Globe,
    Instagram,
    XLogo,
    Facebook,
    Youtube,
    Tiktok,
    Comment,
    Image,
    Users,
    Share,
    EyeSlash,
    Sliders,
    Quote,
    ListPlus,
    SpotifyLogo,
    SoundCloudLogo,
    Equalizer,
    Trophy,
    Vinyl,
    Rows,
    Lightning,
    Memory,
    Bell,
    Crown,
    Funnel,
    Eye,
    Drop,
    Square,
    Gauge,
    Countdown,
    Camera,
    PictureInPicture,
    Minus,
    Gear,
    Broadcast,
    Sun,
    Cpu,
    GameController,
    Download,
    FolderOpen,
    ChartBar,
    Palette,
    Translate,
    Microphone,
    FilmStrip,
    Export,
    Rocket,
}

impl Icon {
    /// (Phosphor kod noktası, dolu kesimden mi)
    fn glyph(self) -> (char, bool) {
        use Icon::*;
        let (cp, fill) = match self {
            Play => (0xE3D0, true),
            Pause => (0xE39E, true),
            Prev => (0xE5A4, true),
            Next => (0xE5A6, true),
            Shuffle => (0xE422, false),
            Repeat => (0xE3F6, false),
            RepeatOne => (0xE3F8, false),
            Volume => (0xE44A, false),
            VolumeLow => (0xE44C, false),
            Mute => (0xE45C, false),
            Home => (0xE2C2, false),
            Search => (0xE30C, false),
            Browse => (0xE1C8, false),
            Radio => (0xE77E, false),
            Stats => (0xE150, false),
            Settings => (0xE272, false),
            Back => (0xE138, false),
            Forward => (0xE13A, false),
            ChevronDown => (0xE136, false),
            ChevronRight => (0xE13A, false),
            ChevronUp => (0xE13C, false),
            Plus => (0xE3D4, false),
            PlusCircle => (0xE3D6, false),
            Close => (0xE4F6, false),
            Minimize => (0xE32A, false),
            Maximize => (0xE45E, false),
            Heart => (0xE2A8, false),
            HeartFill => (0xE2A8, true),
            Devices => (0xEBA4, false),
            Speaker => (0xEA08, false),
            Lock => (0xE308, false),
            Unlock => (0xE30A, false),
            Friends => (0xE4D6, false),
            User => (0xE4C2, false),
            UserPlus => (0xE4D0, false),
            UserCheck => (0xEAFA, false),
            Dots => (0xE1FE, false),
            List => (0xE2F0, false),
            Queue => (0xE6AC, false),
            Clock => (0xE19A, false),
            History => (0xE1A0, false),
            Note => (0xE33C, false),
            Notes => (0xE340, false),
            Playlist => (0xE6AA, false),
            Disc => (0xE564, false),
            Waveform => (0xE802, false),
            Sidebar => (0xEC24, false),
            Check => (0xE182, false),
            CheckCircle => (0xE184, true),
            Info => (0xE2CE, false),
            Warning => (0xE4E2, false),
            Edit => (0xE3B4, false),
            Trash => (0xE4A6, false),
            Copy => (0xE1CC, false),
            Link => (0xE2E2, false),
            External => (0xE5DE, false),
            Refresh => (0xE094, false),
            Sparkle => (0xE6A2, false),
            Fire => (0xE242, false),
            Stack => (0xE466, false),
            Grid => (0xE464, false),
            Keyboard => (0xE2D8, false),
            Folder => (0xE256, false),
            Broom => (0xEC54, false),
            Headphones => (0xE2A6, false),
            Monitor => (0xE32E, false),
            Phone => (0xE1E0, false),
            Television => (0xE754, false),
            Bluetooth => (0xE0DA, false),
            Logout => (0xE42A, false),
            Drag => (0xEAE2, false),
            Expand => (0xE0A6, false),
            SortUp => (0xE444, false),
            SortDown => (0xE446, false),
            Spinner => (0xEB44, false),
            Cloud => (0xE1AA, false),
            Verified => (0xE606, true),
            MapPin => (0xE316, false),
            PushPin => (0xE3E2, false),
            Lyrics => (0xE75C, false),
            Moon => (0xE330, false),
            Timer => (0xE492, false),
            Calendar => (0xE10A, false),
            Globe => (0xE288, false),
            Instagram => (0xE2D0, false),
            XLogo => (0xE4BC, false),
            Facebook => (0xE226, false),
            Youtube => (0xE4FC, false),
            Tiktok => (0xEAF2, false),
            Comment => (0xE16E, false),
            Image => (0xE2CA, false),
            Users => (0xE68E, false),
            Share => (0xE408, false),
            EyeSlash => (0xE224, false),
            Sliders => (0xE434, false),
            Quote => (0xE660, false),
            ListPlus => (0xE2F8, false),
            SpotifyLogo => (0xE66E, true),
            SoundCloudLogo => (0xE8DE, true),
            Equalizer => (0xEBBC, false),
            Trophy => (0xE67E, false),
            Vinyl => (0xECAC, false),
            Rows => (0xE5A2, false),
            Lightning => (0xE2DE, false),
            Memory => (0xE9C4, false),
            Bell => (0xE0CE, false),
            Crown => (0xE614, false),
            Funnel => (0xE266, false),
            Eye => (0xE220, false),
            Drop => (0xE210, false),
            Square => (0xE45E, false),
            Gauge => (0xE628, false),
            Countdown => (0xED2C, false),
            Camera => (0xE10E, false),
            PictureInPicture => (0xE64C, false),
            Minus => (0xE32A, false),
            Gear => (0xE272, false),
            Broadcast => (0xE0F2, false),
            Sun => (0xE472, false),
            Cpu => (0xE610, false),
            GameController => (0xE26E, false),
            Download => (0xE20C, false),
            FolderOpen => (0xE256, false),
            ChartBar => (0xE150, false),
            Palette => (0xE6C8, false),
            Translate => (0xE4A2, false),
            Microphone => (0xE326, false),
            FilmStrip => (0xE792, false),
            Export => (0xEAF0, false),
            Rocket => (0xE3FE, false),
        };
        (char::from_u32(cp).unwrap_or(' '), fill)
    }
}

/// Simgeyi `rect`'in ortasına, kısa kenarı kadar (glifin görünür kısmı ~%75'i) çizer.
pub fn paint(p: &egui::Painter, rect: Rect, icon: Icon, col: Color32) {
    let (ch, fill) = icon.glyph();
    let size = rect.width().min(rect.height());
    let family = FontFamily::Name(if fill { FAMILY_FILL } else { FAMILY }.into());
    p.text(rect.center() + vec2(optical_dx(icon) * size, 0.0), Align2::CENTER_CENTER, ch, FontId::new(size, family), col);
}

/// Gözle ortalama düzeltmesi (glif boyunun oranı). Oynat üçgeninin mürekkebi Phosphor'da
/// x 256..960 / 1024'te: kutusunun ortası glifin ortasından %9,4 sağda. Üçgen, genişliğinin
/// ~%42'si ortaya gelince gözle ortalanmış görünür (ağırlık merkezi %33, kutu ortası %50); bunun
/// için ~%3,9 sola. Çağıranlar ayrıca kaydırmaz.
fn optical_dx(icon: Icon) -> f32 {
    match icon {
        Icon::Play => -0.039,
        _ => 0.0,
    }
}

/// Ortası etrafında `angle` (radyan) döndürülmüş simge (yenile düğmesinin dönmesi gibi).
pub fn paint_rotated(p: &egui::Painter, center: egui::Pos2, px: f32, icon: Icon, col: Color32, angle: f32) {
    let (ch, fill) = icon.glyph();
    let family = FontFamily::Name(if fill { FAMILY_FILL } else { FAMILY }.into());
    let galley = p.layout_no_wrap(ch.to_string(), FontId::new(px, family), col);
    let rot = egui::emath::Rot2::from_angle(angle);
    let pos = center - rot * (galley.size() / 2.0);
    p.add(egui::epaint::TextShape::new(pos, galley, col).with_angle(angle));
}

/// Ekranda kaplayacağı kare için: `px` görünür boyutta simge.
pub fn paint_at(p: &egui::Painter, center: egui::Pos2, px: f32, icon: Icon, col: Color32) {
    paint(p, Rect::from_center_size(center, egui::Vec2::splat(px)), icon, col);
}

#[cfg(test)]
mod tests {
    use super::Icon;

    #[test]
    fn glyphs_are_private_use_codepoints() {
        for i in [Icon::Play, Icon::HeartFill, Icon::Shuffle, Icon::Queue, Icon::Radio, Icon::Spinner] {
            let (c, _) = i.glyph();
            assert!(('\u{E000}'..='\u{F8FF}').contains(&c), "{i:?}");
        }
    }
}
