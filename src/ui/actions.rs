//! Uygulama eylemleri: menü çubuğu, klavye kısayolları ve düğmeler aynı yoldan geçer.

use eframe::egui::{self, Key, PointerButton, ViewportCommand};

use super::{App, Route, kit};
use crate::engine::{Cmd, Sleep};

/// Uyku zamanlayıcısı seçenekleri (menüde ve Ayarlar'da aynı). Dizi gibi kullanılır
/// (`SLEEP_CHOICES.iter()`, `for (seçim, ad) in SLEEP_CHOICES`); adlar her çağrıda seçili dilde.
pub(crate) const SLEEP_CHOICES: SleepChoices = SleepChoices;

#[derive(Clone, Copy)]
pub(crate) struct SleepChoices;

impl SleepChoices {
    pub(crate) fn list(self) -> [(Option<Sleep>, &'static str); 7] {
        [
            (None, t!("uygulama.uyku_kapali")),
            (Some(Sleep::Minutes(15)), t!("uygulama.uyku_15")),
            (Some(Sleep::Minutes(30)), t!("uygulama.uyku_30")),
            (Some(Sleep::Minutes(45)), t!("uygulama.uyku_45")),
            (Some(Sleep::Minutes(60)), t!("uygulama.uyku_60")),
            (Some(Sleep::Minutes(90)), t!("uygulama.uyku_90")),
            (Some(Sleep::EndOfTrack), t!("uygulama.uyku_parca_sonu")),
        ]
    }

    pub(crate) fn iter(self) -> std::array::IntoIter<(Option<Sleep>, &'static str), 7> {
        self.list().into_iter()
    }

    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn get(self, i: usize) -> Option<(Option<Sleep>, &'static str)> {
        self.list().get(i).copied()
    }
}

impl IntoIterator for SleepChoices {
    type Item = (Option<Sleep>, &'static str);
    type IntoIter = std::array::IntoIter<Self::Item, 7>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Arayüz ölçeği sınırları ve adımı (⌘+ / ⌘−).
const ZOOM_MIN: f32 = 0.8;
const ZOOM_MAX: f32 = 1.5;
const ZOOM_STEP: f32 = 0.1;

/// Düzen menüsü: odaktaki metin kutusuna klavye olayı olarak verilir. Yalnız macOS menü
/// çubuğu üretir (Windows'ta metin kutuları kısayolları kendisi işler).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) enum EditOp {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
}

// Bazı eylemleri (Düzen, uyku, gizli oturum) yalnız macOS menü çubuğu üretir.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) enum Action {
    Edit(EditOp),
    PlayPause,
    Next,
    Prev,
    Shuffle,
    Repeat,
    Like,
    VolumeUp,
    VolumeDown,
    Mute,
    Sleep(Option<Sleep>),
    PrivateSession,
    Search,
    /// ⌘F: sayfada liste içi arama varsa ona, yoksa genel aramaya.
    Find,
    NewPlaylist,
    SaveQueue,
    Settings,
    Profile,
    Shortcuts,
    Home,
    Browse,
    Library,
    Queue,
    NowPlaying,
    Lyrics,
    Stats,
    SongRadio,
    Equalizer,
    MiniPlayer,
    Back,
    Forward,
    ToggleSidebar,
    ToggleActivity,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    HideWindow,
    Quit,
}

impl App {
    pub(crate) fn act(&mut self, ctx: &egui::Context, a: Action) {
        log::debug!("eylem: {a:?}");
        let now = self.now();
        match a {
            Action::Edit(op) => {
                let key = |key: Key, modifiers: egui::Modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
                let ev = match op {
                    EditOp::Undo => Some(key(Key::Z, egui::Modifiers::COMMAND)),
                    EditOp::Redo => Some(key(Key::Z, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT)),
                    EditOp::Cut => Some(egui::Event::Cut),
                    EditOp::Copy => Some(egui::Event::Copy),
                    EditOp::Paste => clipboard_text().map(egui::Event::Paste),
                    EditOp::SelectAll => Some(key(Key::A, egui::Modifiers::COMMAND)),
                };
                if let Some(ev) = ev {
                    ctx.input_mut(|i| i.events.push(ev));
                }
            }
            Action::PlayPause => self.engine.send(Cmd::TogglePlay),
            Action::Next => self.engine.send(Cmd::Next),
            Action::Prev => self.engine.send(Cmd::Prev),
            Action::Shuffle => self.engine.send(Cmd::ToggleShuffle),
            Action::Repeat => self.engine.send(Cmd::CycleRepeat),
            Action::Like => {
                if let Some(t) = now.track {
                    self.engine.send(Cmd::ToggleLike(t));
                }
            }
            Action::VolumeUp => self.engine.send(Cmd::SetVolume((now.volume + 0.1).min(1.0))),
            Action::VolumeDown => self.engine.send(Cmd::SetVolume((now.volume - 0.1).max(0.0))),
            Action::Mute => self.toggle_mute(),
            Action::Sleep(s) => self.engine.send(Cmd::SetSleep(s)),
            Action::PrivateSession => {
                let on = self.engine.state.lock().unwrap().private_session;
                self.engine.send(Cmd::SetPrivate(!on));
            }
            Action::Find => {
                // Liste içi arama kutusu olan sayfalar: listeler (arama sonuçları hariç) ve albümler.
                let has_box = match &self.nav.cur {
                    Route::List(id) => *id != crate::model::ListId::Search,
                    Route::Album(_) => true,
                    _ => false,
                };
                if has_box {
                    self.find_focus = true;
                } else {
                    self.act(ctx, Action::Search);
                }
            }
            Action::Search => {
                self.search_focus = true;
                if self.rail && self.nav.cur != Route::Search {
                    self.go(Route::Search);
                }
            }
            Action::NewPlaylist => self.dialog = Some(kit::dialog::Dialog::new_playlist(self.new_local_name(), Vec::new())),
            Action::SaveQueue => {
                let tracks = self.queue_tracks();
                if tracks.is_empty() {
                    self.engine.notify(crate::engine::ToastKind::Info, t!("uygulama.kuyruk_bos"));
                } else {
                    let name = match &now.context {
                        Some(c) => t!("uygulama.kuyruk_adi", ad = c.name),
                        None => self.new_local_name(),
                    };
                    self.dialog = Some(kit::dialog::Dialog::new_playlist(name, tracks));
                }
            }
            Action::Settings => self.go(Route::Settings),
            Action::Profile => self.go(Route::Profile),
            Action::Shortcuts => {
                self.settings_anchor = Some("kisayollar");
                self.go(Route::Settings);
            }
            Action::Home => self.go(Route::Home),
            Action::Browse => self.go(Route::Browse),
            Action::Library => self.go(Route::Library),
            Action::Queue => self.go(Route::Queue),
            Action::NowPlaying => self.open_now_playing(),
            Action::Lyrics => {
                self.now_tab = 1;
                self.go(Route::NowPlaying);
            }
            Action::Stats => self.go(Route::Stats),
            Action::SongRadio => {
                if let Some(t) = now.track {
                    self.engine.send(Cmd::StartRadio(t));
                }
            }
            Action::MiniPlayer => self.toggle_mini(ctx),
            Action::Equalizer => {
                self.settings_anchor = Some("esitleyici");
                self.go(Route::Settings);
            }
            Action::Back => self.back(),
            Action::Forward => self.forward(),
            Action::ToggleSidebar => self.set_rail(!self.rail),
            Action::ToggleActivity => {
                if self.shell.dockable {
                    self.set_activity(!self.show_activity);
                } else {
                    self.drawer_open = !self.drawer_open;
                }
            }
            Action::ZoomIn => self.set_zoom(ctx, ctx.zoom_factor() + ZOOM_STEP),
            Action::ZoomOut => self.set_zoom(ctx, ctx.zoom_factor() - ZOOM_STEP),
            Action::ZoomReset => self.set_zoom(ctx, 1.0),
            Action::HideWindow => {
                // Görünmeyen pencere kapak tutmasın: arka planda (oyun oynarken) bellek en aza iner.
                self.images.clear();
                ctx.forget_all_images();
                self.trim_memory(ctx);
                #[cfg(target_os = "macos")]
                super::macos::hide_app();
                // Windows: bildirim alanı simgesi varsa pencere tamamen gizlenir (görev çubuğunda ve
                // Alt+Tab'da görünmez; simgeden açılır), yoksa küçülür.
                #[cfg(windows)]
                {
                    self.window_hidden = self.has_tray();
                    ctx.send_viewport_cmd(if self.window_hidden { ViewportCommand::Visible(false) } else { ViewportCommand::Minimized(true) });
                }
                #[cfg(not(any(target_os = "macos", windows)))]
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
            Action::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    pub(crate) fn set_zoom(&mut self, ctx: &egui::Context, z: f32) {
        let z = ((z / ZOOM_STEP).round() * ZOOM_STEP).clamp(ZOOM_MIN, ZOOM_MAX);
        ctx.set_zoom_factor(z);
        let _ = self.engine.db.set("arayuz_olcegi", &format!("{z:.1}"));
    }

    /// Kuyruktaki her şey sırasıyla: çalan, elle eklenenler, bağlamdan sıradakiler.
    pub(crate) fn queue_tracks(&self) -> Vec<crate::model::Track> {
        let st = self.engine.state.lock().unwrap();
        let q = &st.queue;
        q.current().into_iter().chain(q.manual()).chain(q.upcoming(usize::MAX).map(|(_, t)| t)).cloned().collect()
    }

    /// Klavye kısayolları. macOS'ta menüdeki kısayolları AppKit yakalar (bu tuşlar buraya
    /// gelmez); menüsüz sistemlerde ve testlerde aynı eylemler buradan çalışır.
    pub(crate) fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() {
            return;
        }
        let typing = ctx.text_edit_focused();
        let widget_focused = ctx.memory(|m| m.focused().is_some());
        let (m, keys, extra1, extra2) = ctx.input(|i| {
            let keys: Vec<Key> = i.events.iter().filter_map(|e| if let egui::Event::Key { key, pressed: true, .. } = e { Some(*key) } else { None }).collect();
            (i.modifiers, keys, i.pointer.button_pressed(PointerButton::Extra1), i.pointer.button_pressed(PointerButton::Extra2))
        });
        // Gizli oyun: ↑↑↓↓←→←→BA. Oyun açıkken klavye oyunundur (Boşluk duraklatmasın).
        if !typing && !m.command {
            for k in &keys {
                if self.konami.feed(*k) && self.game.is_none() {
                    let best = self.engine.db.get("oyun_rekor").ok().flatten().and_then(|v| v.parse().ok()).unwrap_or(0);
                    self.game = Some(crate::ui::easter::Game::new(best, ctx.input(|i| i.time)));
                }
            }
        }
        if self.game.is_some() {
            return;
        }
        // Windows/Linux: AltGr, Ctrl+Alt olarak gelir. Türkçe klavyede @ (AltGr+Q), € (AltGr+E),
        // { } [ ] (AltGr+7/0/8/9) yazarken kısayollar (kuyruk, ölçek…) tetiklenmesin.
        if typing && !cfg!(target_os = "macos") && m.ctrl && m.alt {
            return;
        }
        let pressed = |k: Key| keys.contains(&k);
        let cmd = m.command;
        let mut todo: Vec<Action> = Vec::new();
        // Boşluk: odakta bir düğme varsa onu tıklar (erişilebilirlik); yoksa çal/duraklat.
        if !typing && !widget_focused && !cmd && self.lv.tap.is_none() && pressed(Key::Space) {
            todo.push(Action::PlayPause);
        }
        // Önceki/sonraki: ⌃⌘←/→ (Spotify'daki gibi); yazarken ⌘← satır başına gider.
        if cmd && (m.ctrl || !typing) && pressed(Key::ArrowRight) {
            todo.push(Action::Next);
        }
        if cmd && (m.ctrl || !typing) && pressed(Key::ArrowLeft) {
            todo.push(Action::Prev);
        }
        let now = self.now();
        if m.shift && !cmd && !typing && now.dur > 0 {
            let step = crate::ui::seek_step();
            if pressed(Key::ArrowRight) {
                self.engine.send(Cmd::Seek((now.pos + step).min(now.dur.saturating_sub(500))));
            }
            if pressed(Key::ArrowLeft) {
                self.engine.send(Cmd::Seek(now.pos.saturating_sub(step)));
            }
        }
        for (want, key, a) in [
            (cmd && !m.alt, Key::ArrowUp, Action::VolumeUp),
            (cmd && !m.alt, Key::ArrowDown, Action::VolumeDown),
            (cmd && m.alt, Key::ArrowDown, Action::Mute),
            (!typing && !cmd, Key::M, Action::Mute),
            (cmd && !m.shift && !m.alt, Key::S, Action::Shuffle),
            (cmd && m.shift, Key::S, Action::SaveQueue),
            (cmd && !m.alt, Key::R, Action::Repeat),
            (cmd, Key::L, Action::Like),
            (cmd, Key::K, Action::Search),
            (cmd && !m.shift, Key::F, Action::Find),
            (cmd && m.shift, Key::F, Action::Search),
            (!typing && !cmd && !m.alt, Key::Slash, Action::Search),
            (cmd && !m.alt, Key::N, Action::NewPlaylist),
            (cmd, Key::Comma, Action::Settings),
            (cmd && m.shift, Key::P, Action::Profile),
            (cmd, Key::Slash, Action::Shortcuts),
            (cmd && !m.alt, Key::Num1, Action::Home),
            (cmd && !m.alt, Key::Num2, Action::Browse),
            (cmd && !m.alt, Key::Num3, Action::Library),
            (cmd && m.alt, Key::Q, Action::Queue),
            (cmd && m.alt, Key::N, Action::NowPlaying),
            (cmd && m.alt, Key::L, Action::Lyrics),
            (cmd && m.shift, Key::I, Action::Stats),
            (cmd && m.alt, Key::R, Action::SongRadio),
            (cmd && m.alt, Key::E, Action::Equalizer),
            (cmd && m.alt, Key::M, Action::MiniPlayer),
            (cmd && m.alt, Key::S, Action::ToggleSidebar),
            (cmd && m.alt, Key::A, Action::ToggleActivity),
            (cmd, Key::OpenBracket, Action::Back),
            (cmd, Key::CloseBracket, Action::Forward),
            (cmd, Key::Equals, Action::ZoomIn),
            (cmd, Key::Plus, Action::ZoomIn),
            (cmd, Key::Minus, Action::ZoomOut),
            (cmd, Key::Num0, Action::ZoomReset),
            (cmd, Key::W, Action::HideWindow),
            (cmd && !m.alt, Key::Q, Action::Quit),
        ] {
            if want && pressed(key) && !todo.contains(&a) {
                todo.push(a);
            }
        }
        // Geri/ileri: Alt+ok ve farenin yan tuşları da.
        if (m.alt && !cmd && !typing && pressed(Key::ArrowLeft)) || extra1 {
            todo.push(Action::Back);
        }
        if (m.alt && !cmd && !typing && pressed(Key::ArrowRight)) || extra2 {
            todo.push(Action::Forward);
        }
        if !typing && pressed(Key::Escape) && matches!(self.nav.cur, Route::NowPlaying | Route::Queue) {
            todo.push(Action::Back);
        }
        for a in todo {
            self.act(ctx, a);
        }
    }
}

/// Panodaki metin (Düzen > Yapıştır).
fn clipboard_text() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        crate::dialogs::clipboard_text()
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}
