//! Klavye kısayolları: varsayılanlar ve kullanıcının değiştirdikleri (kv `kisayollar`).
//!
//! Kısayol yazımı muda'nın (macOS menüsü) hızlandırıcı yazımıyla aynı: "cmd+alt+s",
//! "cmd+bracketleft", "m". `cmd` macOS'ta ⌘, diğer sistemlerde Ctrl. Eşleşme tamdır: ⌘L beğeni,
//! ⌥⌘L sözler; değiştirici fazlası başka kısayol sayılır.
//!
//! macOS'ta menüdeki kısayolları AppKit yakalar: menü açılışta bu tablodan kurulur, değişiklik
//! hemen çalışır (menüde olmayan tuş uygulamaya gelir), menüdeki yazı yeniden açılışta güncellenir.

use eframe::egui::{Key, Modifiers};
use std::sync::Mutex;

use super::actions::Action;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Chord {
    pub cmd: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: Key,
}

/// muda adı ↔ egui tuşu (harf ve rakamlar ayrıca).
const NAMES: [(&str, Key); 26] = [
    ("up", Key::ArrowUp),
    ("down", Key::ArrowDown),
    ("left", Key::ArrowLeft),
    ("right", Key::ArrowRight),
    ("comma", Key::Comma),
    ("period", Key::Period),
    ("slash", Key::Slash),
    ("backslash", Key::Backslash),
    ("bracketleft", Key::OpenBracket),
    ("bracketright", Key::CloseBracket),
    ("equal", Key::Equals),
    ("plus", Key::Plus),
    ("minus", Key::Minus),
    ("semicolon", Key::Semicolon),
    ("quote", Key::Quote),
    ("backquote", Key::Backtick),
    ("space", Key::Space),
    ("enter", Key::Enter),
    ("tab", Key::Tab),
    ("backspace", Key::Backspace),
    ("delete", Key::Delete),
    ("home", Key::Home),
    ("end", Key::End),
    ("pageup", Key::PageUp),
    ("pagedown", Key::PageDown),
    ("escape", Key::Escape),
];

fn key_of(name: &str) -> Option<Key> {
    if let Some((_, k)) = NAMES.iter().find(|(n, _)| *n == name) {
        return Some(*k);
    }
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u8>().ok())
        && (1..=20).contains(&n)
    {
        return Key::from_name(&format!("F{n}"));
    }
    if name.len() == 1 {
        let c = name.chars().next()?;
        if c.is_ascii_alphabetic() {
            return Key::from_name(&c.to_ascii_uppercase().to_string());
        }
        if c.is_ascii_digit() {
            return Key::from_name(&c.to_string());
        }
    }
    None
}

fn name_of(k: Key) -> String {
    if let Some((n, _)) = NAMES.iter().find(|(_, x)| *x == k) {
        return n.to_string();
    }
    k.name().to_lowercase()
}

impl Chord {
    pub(crate) fn parse(s: &str) -> Option<Self> {
        let mut c = Chord { cmd: false, ctrl: false, alt: false, shift: false, key: Key::Space };
        let mut key = None;
        for part in s.split('+').map(|p| p.trim().to_lowercase()) {
            match part.as_str() {
                "cmd" | "command" | "super" => c.cmd = true,
                "ctrl" | "control" => c.ctrl = true,
                "alt" | "option" => c.alt = true,
                "shift" => c.shift = true,
                "" => return None,
                k => key = Some(key_of(k)?),
            }
        }
        c.key = key?;
        Some(c)
    }

    /// muda/kv yazımı.
    pub(crate) fn spec(&self) -> String {
        let mut s = String::new();
        for (on, n) in [(self.cmd, "cmd"), (self.ctrl, "ctrl"), (self.alt, "alt"), (self.shift, "shift")] {
            if on {
                s.push_str(n);
                s.push('+');
            }
        }
        s.push_str(&name_of(self.key));
        s
    }

    /// Ekranda: macOS sembolleriyle (diğer sistemlerde `kit::keys` Ctrl/Alt/Shift'e çevirir).
    pub(crate) fn display(&self) -> String {
        let mut s = String::new();
        for (on, sym) in [(self.ctrl, "⌃"), (self.alt, "⌥"), (self.shift, "⇧"), (self.cmd, "⌘")] {
            if on {
                s.push_str(sym);
            }
        }
        let k = match self.key {
            Key::ArrowUp => "↑".to_string(),
            Key::ArrowDown => "↓".to_string(),
            Key::ArrowLeft => "←".to_string(),
            Key::ArrowRight => "→".to_string(),
            Key::Space => t!("ayarlar.ks_bosluk").to_string(),
            k => k.symbol_or_name().to_string(),
        };
        if !s.is_empty() && k.chars().count() > 1 {
            s.push(' ');
        }
        s.push_str(&k);
        s
    }

    /// Basılan tuş + değiştiriciler bu kısayol mu. macOS dışında ⌘ ile Ctrl aynı tuş.
    pub(crate) fn matches(&self, m: Modifiers, key: Key) -> bool {
        if key != self.key {
            return false;
        }
        // "+" çoğu klavyede ⇧ ister: ⇧ fazlası sayılmaz.
        let shift_ok = self.shift == m.shift || self.key == Key::Plus;
        if cfg!(target_os = "macos") {
            // egui'de `command` macOS'ta ⌘ (testlerde yalnız o gelir).
            self.cmd == (m.command || m.mac_cmd) && self.ctrl == m.ctrl && self.alt == m.alt && shift_ok
        } else {
            (self.cmd || self.ctrl) == m.command && self.alt == m.alt && shift_ok
        }
    }

    /// Yazarken çalışmaz: değiştiricisiz tuşlar ve ⌃'siz ok/gezinme tuşları metin kutusunun.
    pub(crate) fn fires_while_typing(&self) -> bool {
        let nav = matches!(self.key, Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight | Key::Home | Key::End | Key::PageUp | Key::PageDown | Key::Backspace | Key::Delete);
        (self.cmd || self.ctrl) && !(nav && !self.ctrl)
    }
}

/// Değiştirilebilir eylemler ve varsayılan kısayolları (sıra Ayarlar → Kısayollar sırası).
pub(crate) const DEFAULTS: [(Action, &[&str]); 35] = [
    (Action::PlayPause, &[]),
    (Action::Next, &["cmd+ctrl+right", "cmd+right"]),
    (Action::Prev, &["cmd+ctrl+left", "cmd+left"]),
    (Action::VolumeUp, &["cmd+up"]),
    (Action::VolumeDown, &["cmd+down"]),
    (Action::Mute, &["m", "cmd+alt+down"]),
    (Action::Shuffle, &["cmd+s"]),
    (Action::Repeat, &["cmd+r"]),
    (Action::Like, &["cmd+l"]),
    (Action::Search, &["cmd+k", "cmd+shift+f", "slash"]),
    (Action::Find, &["cmd+f"]),
    (Action::NewPlaylist, &["cmd+n"]),
    (Action::SaveQueue, &["cmd+shift+s"]),
    (Action::Home, &["cmd+1"]),
    (Action::Browse, &["cmd+2"]),
    (Action::Library, &["cmd+3"]),
    (Action::Queue, &["cmd+alt+q"]),
    (Action::NowPlaying, &["cmd+alt+n"]),
    (Action::Lyrics, &["cmd+alt+l"]),
    (Action::Stats, &["cmd+shift+i"]),
    (Action::SongRadio, &["cmd+alt+r"]),
    (Action::Equalizer, &["cmd+alt+e"]),
    (Action::MiniPlayer, &["cmd+alt+m"]),
    (Action::ToggleSidebar, &["cmd+alt+s"]),
    (Action::ToggleActivity, &["cmd+alt+a"]),
    (Action::Settings, &["cmd+comma"]),
    (Action::Profile, &["cmd+shift+p"]),
    (Action::Shortcuts, &["cmd+slash"]),
    (Action::Back, &["cmd+bracketleft", "alt+left"]),
    (Action::Forward, &["cmd+bracketright", "alt+right"]),
    (Action::ZoomIn, &["cmd+equal", "cmd+plus"]),
    (Action::ZoomOut, &["cmd+minus"]),
    (Action::ZoomReset, &["cmd+0"]),
    (Action::HideWindow, &["cmd+w"]),
    (Action::Quit, &["cmd+q"]),
];

/// Kayıt anahtarı (kv `kisayollar` içinde).
pub(crate) fn action_key(a: Action) -> String {
    format!("{a:?}")
}

/// Ayarlardaki adı.
pub(crate) fn action_label(a: Action) -> &'static str {
    match a {
        Action::PlayPause => t!("macos.oynat_duraklat"),
        Action::Next => t!("macos.sonraki"),
        Action::Prev => t!("macos.onceki"),
        Action::VolumeUp => t!("macos.sesi_ac"),
        Action::VolumeDown => t!("macos.sesi_kis"),
        Action::Mute => t!("macos.sessiz"),
        Action::Shuffle => t!("macos.karistir"),
        Action::Repeat => t!("macos.tekrarla"),
        Action::Like => t!("macos.begen"),
        Action::Search => t!("macos.ara"),
        Action::Find => t!("ayarlar.ks_listede_ara"),
        Action::NewPlaylist => t!("macos.yeni_playlist"),
        Action::SaveQueue => t!("macos.kuyrugu_kaydet"),
        Action::Home => t!("macos.ana_sayfa"),
        Action::Browse => t!("macos.goz_at"),
        Action::Library => t!("macos.kutuphane"),
        Action::Queue => t!("macos.kuyruk"),
        Action::NowPlaying => t!("macos.buyuk_oynatici"),
        Action::Lyrics => t!("macos.sozler"),
        Action::Stats => t!("macos.istatistikler"),
        Action::SongRadio => t!("macos.benzer"),
        Action::Equalizer => t!("macos.ekolayzer"),
        Action::MiniPlayer => t!("macos.mini"),
        Action::ToggleSidebar => t!("macos.kenar_cubugu"),
        Action::ToggleActivity => t!("macos.etkinlik_paneli"),
        Action::Settings => t!("macos.ayarlar"),
        Action::Profile => t!("macos.profilim"),
        Action::Shortcuts => t!("macos.kisayollar"),
        Action::Back => t!("macos.geri"),
        Action::Forward => t!("macos.ileri"),
        Action::ZoomIn => t!("macos.yakinlastir"),
        Action::ZoomOut => t!("macos.uzaklastir"),
        Action::ZoomReset => t!("macos.gercek_boyut"),
        Action::HideWindow => t!("macos.pencereyi_kapat"),
        Action::Quit => t!("macos.cik"),
        _ => "",
    }
}

/// Etkin tablo: her eylemin kısayolları (kullanıcının değiştirdiği varsa yalnız o).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Keymap {
    pub entries: Vec<(Action, Vec<Chord>)>,
    /// Değiştirilen eylemler (kayıt anahtarı → kısayol; boş = kapalı).
    pub overrides: std::collections::BTreeMap<String, String>,
}

impl Keymap {
    pub(crate) fn from_kv(v: Option<&str>) -> Self {
        let overrides: std::collections::BTreeMap<String, String> = v.and_then(|v| serde_json::from_str(v).ok()).unwrap_or_default();
        let entries = DEFAULTS
            .iter()
            .map(|(a, defs)| {
                let chords = match overrides.get(&action_key(*a)) {
                    Some(s) => Chord::parse(s).into_iter().collect(),
                    None => defs.iter().filter_map(|d| Chord::parse(d)).collect(),
                };
                (*a, chords)
            })
            .collect();
        Self { entries, overrides }
    }

    pub(crate) fn kv(&self) -> String {
        serde_json::to_string(&self.overrides).unwrap_or_default()
    }

    pub(crate) fn chords(&self, a: Action) -> &[Chord] {
        self.entries.iter().find(|(x, _)| *x == a).map_or(&[], |(_, c)| c.as_slice())
    }

    /// Basılan tuşun eylemi.
    pub(crate) fn lookup(&self, m: Modifiers, key: Key, typing: bool) -> Option<Action> {
        self.entries.iter().find(|(_, cs)| cs.iter().any(|c| c.matches(m, key) && (!typing || c.fires_while_typing()))).map(|(a, _)| *a)
    }

    /// `a`'ya tek kısayol ata (None: varsayılana dön). Aynı kısayolu kullanan başka eylem varsa
    /// ondan alınır; o eylem döner.
    pub(crate) fn set(&mut self, a: Action, chord: Option<Chord>) -> Option<Action> {
        let mut taken = None;
        match chord {
            Some(c) => {
                for (other, cs) in self.entries.clone() {
                    if other != a && cs.contains(&c) {
                        let rest: Vec<String> = cs.iter().filter(|x| **x != c).map(|x| x.spec()).collect();
                        self.overrides.insert(action_key(other), rest.first().cloned().unwrap_or_default());
                        taken = Some(other);
                    }
                }
                self.overrides.insert(action_key(a), c.spec());
            }
            None => {
                self.overrides.remove(&action_key(a));
            }
        }
        *self = Self::from_kv(Some(&self.kv()));
        taken
    }

    pub(crate) fn changed(&self, a: Action) -> bool {
        self.overrides.contains_key(&action_key(a))
    }
}

/// macOS menüsü açılırken kullanılan tablo (menü kurulumu `App` kurulduktan sonra).
static MENU: Mutex<Option<Keymap>> = Mutex::new(None);

pub(crate) fn set_menu_keymap(k: &Keymap) {
    *MENU.lock().unwrap() = Some(k.clone());
}

/// Menü öğesinin hızlandırıcısı: eylemin ilk kısayolu (değiştirildiyse yenisi, kapalıysa yok).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn menu_accel(a: Action, default: &str) -> String {
    match &*MENU.lock().unwrap() {
        Some(k) if k.changed(a) => k.chords(a).first().map(|c| c.spec()).unwrap_or_default(),
        _ => default.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_round_trip() {
        for (_, defs) in DEFAULTS {
            for d in defs {
                let c = Chord::parse(d).unwrap_or_else(|| panic!("{d}"));
                assert_eq!(Chord::parse(&c.spec()), Some(c), "{d}");
            }
        }
        assert!(Chord::parse("cmd+").is_none() && Chord::parse("cmd+hyper").is_none());
        assert_eq!(Chord::parse("F8").unwrap().key, Key::F8);
    }

    #[test]
    fn exact_modifiers_pick_the_right_action() {
        let k = Keymap::from_kv(None);
        let cmd = if cfg!(target_os = "macos") { Modifiers::MAC_CMD | Modifiers::COMMAND } else { Modifiers::CTRL | Modifiers::COMMAND };
        assert_eq!(k.lookup(cmd, Key::L, false), Some(Action::Like));
        assert_eq!(k.lookup(cmd | Modifiers::ALT, Key::L, false), Some(Action::Lyrics));
        assert_eq!(k.lookup(Modifiers::NONE, Key::M, false), Some(Action::Mute));
        assert_eq!(k.lookup(Modifiers::NONE, Key::M, true), None, "yazarken M harftir");
        assert_eq!(k.lookup(cmd, Key::ArrowRight, true), None, "yazarken ⌘→ satır sonu");
        assert_eq!(k.lookup(cmd | Modifiers::SHIFT, Key::Plus, false), Some(Action::ZoomIn));
    }

    #[test]
    fn rebinding_takes_the_chord_from_its_old_owner() {
        let mut k = Keymap::from_kv(None);
        let taken = k.set(Action::Like, Chord::parse("cmd+s"));
        assert_eq!(taken, Some(Action::Shuffle));
        assert!(k.chords(Action::Shuffle).is_empty(), "karıştırmanın tek kısayolu gitti");
        let back = Keymap::from_kv(Some(&k.kv()));
        assert_eq!(back, k, "kayıttan aynı tablo");
        k.set(Action::Like, None);
        assert_eq!(k.chords(Action::Like), [Chord::parse("cmd+l").unwrap()]);
        // Birden çok kısayolu olandan biri alınınca öbürü kalır.
        let mut k = Keymap::from_kv(None);
        k.set(Action::Like, Chord::parse("slash"));
        assert_eq!(k.chords(Action::Search).len(), 1);
    }
}
