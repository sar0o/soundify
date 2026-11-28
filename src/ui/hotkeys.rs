//! Genel kısayollar (eklenti): Soundify öndeyken olmasa da (oyun, tarayıcı) çal/duraklat,
//! sonraki/önceki, beğen, ses ve söz penceresi. Sistem genelinde kayıtlıdır; eklenti kapanınca
//! kayıt silinir. Kısayollar sabit (⌃⌥ + tuş): oyunların ve diğer uygulamaların sık kullandığı
//! tek değiştiricili kısayollarla çakışmasın.

use super::actions::Action;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Global {
    Act(Action),
    LyricsWindow,
}

/// (eylem, kısayol, ad).
pub(crate) const DEFAULTS: [(Global, &str, fn() -> &'static str); 7] = [
    (Global::Act(Action::PlayPause), "ctrl+alt+space", || t!("macos.oynat_duraklat")),
    (Global::Act(Action::Next), "ctrl+alt+right", || t!("macos.sonraki")),
    (Global::Act(Action::Prev), "ctrl+alt+left", || t!("macos.onceki")),
    (Global::Act(Action::VolumeUp), "ctrl+alt+up", || t!("macos.sesi_ac")),
    (Global::Act(Action::VolumeDown), "ctrl+alt+down", || t!("macos.sesi_kis")),
    (Global::Act(Action::Like), "ctrl+alt+l", || t!("macos.begen")),
    (Global::LyricsWindow, "ctrl+alt+y", || t!("eklenti.soz_penceresi")),
];

#[cfg(any(target_os = "macos", windows))]
pub(crate) struct Hotkeys {
    mgr: global_hotkey::GlobalHotKeyManager,
    keys: Vec<(global_hotkey::hotkey::HotKey, Global)>,
}

#[cfg(any(target_os = "macos", windows))]
impl Hotkeys {
    /// Kaydet (ana iş parçacığında). Kayıt edilemeyenler (başka uygulamanın) günlüğe yazılır.
    pub(crate) fn start(ctx: &eframe::egui::Context) -> Option<Self> {
        use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, hotkey::HotKey};
        let mgr = match GlobalHotKeyManager::new() {
            Ok(m) => m,
            Err(e) => {
                log::warn!("genel kısayollar kurulamadı: {e}");
                return None;
            }
        };
        let mut keys = Vec::new();
        for (g, spec, _) in DEFAULTS {
            match spec.parse::<HotKey>() {
                Ok(hk) => match mgr.register(hk) {
                    Ok(()) => keys.push((hk, g)),
                    Err(e) => log::warn!("genel kısayol {spec} kaydedilemedi: {e}"),
                },
                Err(e) => log::warn!("genel kısayol {spec} okunamadı: {e}"),
            }
        }
        // Basılınca arayüz uyansın (pencere arkadayken kare seyrek).
        let ctx = ctx.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |_e: GlobalHotKeyEvent| ctx.request_repaint()));
        Some(Self { mgr, keys })
    }

    /// Bu karede basılanlar.
    pub(crate) fn poll(&self) -> Vec<Global> {
        use global_hotkey::{GlobalHotKeyEvent, HotKeyState};
        let mut out = Vec::new();
        while let Ok(e) = GlobalHotKeyEvent::receiver().try_recv() {
            if e.state == HotKeyState::Pressed
                && let Some((_, g)) = self.keys.iter().find(|(hk, _)| hk.id() == e.id)
            {
                out.push(*g);
            }
        }
        out
    }
}

#[cfg(any(target_os = "macos", windows))]
impl Drop for Hotkeys {
    fn drop(&mut self) {
        let keys: Vec<_> = self.keys.iter().map(|(k, _)| *k).collect();
        let _ = self.mgr.unregister_all(&keys);
        global_hotkey::GlobalHotKeyEvent::set_event_handler(None::<fn(global_hotkey::GlobalHotKeyEvent)>);
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
pub(crate) struct Hotkeys;

#[cfg(not(any(target_os = "macos", windows)))]
impl Hotkeys {
    pub(crate) fn start(_ctx: &eframe::egui::Context) -> Option<Self> {
        None
    }
    pub(crate) fn poll(&self) -> Vec<Global> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn defaults_parse_as_chords() {
        for (_, spec, _) in super::DEFAULTS {
            assert!(crate::ui::keymap::Chord::parse(spec).is_some(), "{spec}");
        }
    }
}
