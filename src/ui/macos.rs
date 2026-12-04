//! macOS'a özgü pencere ve uygulama işleri: menü çubuğu (Soundify, Dosya, Düzen, Görünüm,
//! Çalma, Pencere, Yardım), trafik ışıklarının yeri, uygulamayı gizleme ve sistemin "başlık
//! çubuğuna çift tıklayınca" tercihi.
//!
//! Menü öğeleri arayüzün eylemlerine (`Action`) bağlanır; kısayolu olan öğeyi AppKit yakalar,
//! tuş egui'ye hiç gelmez, böylece aynı eylem iki kez çalışmaz.

use std::sync::mpsc;

use muda::{AboutMetadata, CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu, accelerator::Accelerator};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSView, NSWindowButton};
use objc2_foundation::{NSPoint, NSString, NSUserDefaults};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::actions::{Action, EditOp, SLEEP_CHOICES};
use crate::{engine::Sleep, queue::Repeat};

/// Menüde işaretli gösterilen durumlar; değişince menüye yansıtılır.
#[derive(Clone, PartialEq)]
pub(crate) struct MenuState {
    pub shuffle: bool,
    pub repeat: Repeat,
    pub private: bool,
    pub rail: bool,
    pub activity: bool,
    pub sleep: Option<Sleep>,
    pub liked: Option<bool>,
}

pub(crate) struct MenuBar {
    _menu: Menu,
    rx: mpsc::Receiver<String>,
    shuffle: CheckMenuItem,
    repeat: CheckMenuItem,
    private: CheckMenuItem,
    sidebar: CheckMenuItem,
    activity: CheckMenuItem,
    like: MenuItem,
    sleep: Vec<(Option<Sleep>, CheckMenuItem)>,
    last: Option<MenuState>,
}

fn acc(s: &str) -> Option<Accelerator> {
    s.parse().ok()
}

/// Menüdeki kısayol: kullanıcı değiştirdiyse onunki (bkz. `keymap`).
fn accel_for(id: &str, default: &str) -> String {
    match action_of(id) {
        Some(a) => crate::ui::keymap::menu_accel(a, default),
        None => default.to_string(),
    }
}

fn item(id: &str, text: &str, accel: &str) -> MenuItem {
    let accel = accel_for(id, accel);
    MenuItem::with_id(id, text, true, if accel.is_empty() { None } else { acc(&accel) })
}

fn check(id: &str, text: &str, accel: &str) -> CheckMenuItem {
    let accel = accel_for(id, accel);
    CheckMenuItem::with_id(id, text, true, false, if accel.is_empty() { None } else { acc(&accel) })
}

impl MenuBar {
    /// Menüyü kurar ve uygulamaya takar. `repaint`: menü tıklanınca arayüzü uyandırır
    /// (uygulama boştayken kare çizilmiyor).
    pub fn install(repaint: impl Fn() + Send + Sync + 'static) -> Option<Self> {
        let menu = Menu::new();
        let sep = PredefinedMenuItem::separator;

        let about = AboutMetadata {
            name: Some("Soundify".into()),
            version: Some(env!("CARGO_PKG_VERSION").into()),
            copyright: Some(t!("macos.telif").into()),
            ..Default::default()
        };
        let app = Submenu::with_items(
            "Soundify",
            true,
            &[
                &PredefinedMenuItem::about(Some(t!("macos.hakkinda")), Some(about)),
                &sep(),
                &item("ayarlar", t!("macos.ayarlar"), "cmd+comma"),
                &item("profil", t!("macos.profilim"), "cmd+shift+p"),
                &sep(),
                &PredefinedMenuItem::services(Some(t!("macos.servisler"))),
                &sep(),
                &PredefinedMenuItem::hide(Some(t!("macos.gizle"))),
                &PredefinedMenuItem::hide_others(Some(t!("macos.digerlerini_gizle"))),
                &PredefinedMenuItem::show_all(Some(t!("macos.tumunu_goster"))),
                &sep(),
                // Çıkış kendi yolumuzdan: çalma kaydı ve kuyruk diske yazılsın.
                &item("cik", t!("macos.cik"), "cmd+q"),
            ],
        )
        .ok()?;

        let file = Submenu::with_items(
            t!("macos.dosya"),
            true,
            &[
                &item("yeni-playlist", t!("macos.yeni_playlist"), "cmd+n"),
                &item("kuyruktan-playlist", t!("macos.kuyrugu_kaydet"), "cmd+shift+s"),
                &sep(),
                &item("pencereyi-kapat", t!("macos.pencereyi_kapat"), "cmd+w"),
            ],
        )
        .ok()?;

        // Düzen: sistemin hazır öğeleri ⌘C/⌘V'yi yutuyor ve egui'nin metin kutularına iletmiyor
        // (denendi). Kendi öğelerimiz olayı doğrudan egui'ye verir.
        let edit = Submenu::with_items(
            t!("macos.duzen"),
            true,
            &[
                &item("geri-al", t!("macos.geri_al"), "cmd+z"),
                &item("yinele", t!("macos.yinele"), "cmd+shift+z"),
                &sep(),
                &item("kes", t!("macos.kes"), "cmd+x"),
                &item("kopyala", t!("macos.kopyala"), "cmd+c"),
                &item("yapistir", t!("macos.yapistir"), "cmd+v"),
                &item("tumunu-sec", t!("macos.tumunu_sec"), "cmd+a"),
                &sep(),
                &item("ara", t!("macos.ara"), "cmd+k"),
            ],
        )
        .ok()?;

        let sidebar = check("kenar", t!("macos.kenar_cubugu"), "cmd+alt+s");
        let activity = check("etkinlik", t!("macos.etkinlik_paneli"), "cmd+alt+a");
        let view = Submenu::with_items(
            t!("macos.gorunum"),
            true,
            &[
                &sidebar,
                &activity,
                &sep(),
                &item("git-ana", t!("macos.ana_sayfa"), "cmd+1"),
                &item("git-goz-at", t!("macos.goz_at"), "cmd+2"),
                &item("git-kutuphane", t!("macos.kutuphane"), "cmd+3"),
                &item("git-kuyruk", t!("macos.kuyruk"), "cmd+alt+q"),
                &item("git-simdi", t!("macos.buyuk_oynatici"), "cmd+alt+n"),
                &item("git-sozler", t!("macos.sozler"), "cmd+alt+l"),
                &item("git-istatistik", t!("macos.istatistikler"), "cmd+shift+i"),
                &sep(),
                &item("geri", t!("macos.geri"), "cmd+bracketleft"),
                &item("ileri", t!("macos.ileri"), "cmd+bracketright"),
                &sep(),
                &item("buyut", t!("macos.yakinlastir"), "cmd+equal"),
                &item("kucult", t!("macos.uzaklastir"), "cmd+minus"),
                &item("gercek-boyut", t!("macos.gercek_boyut"), "cmd+0"),
                &sep(),
                &PredefinedMenuItem::fullscreen(Some(t!("macos.tam_ekran"))),
            ],
        )
        .ok()?;

        let shuffle = check("karistir", t!("macos.karistir"), "cmd+s");
        let repeat = check("tekrar", t!("macos.tekrarla"), "cmd+r");
        let private = check("gizli", t!("macos.gizli_oturum"), "");
        let like = item("begen", t!("macos.begen"), "cmd+l");
        let sleep: Vec<(Option<Sleep>, CheckMenuItem)> = SLEEP_CHOICES.iter().enumerate().map(|(i, (s, label))| (s, check(&format!("uyku-{i}"), label, ""))).collect();
        let sleep_menu = Submenu::with_id("uyku", t!("macos.uyku"), true);
        for (_, it) in &sleep {
            sleep_menu.append(it).ok()?;
        }
        // Boşluk tuşu menüye bağlanmaz: metin kutularında boşluk yazılabilsin.
        let playback = Submenu::with_items(
            t!("macos.calma"),
            true,
            &[
                &item("oynat", t!("macos.oynat_duraklat"), ""),
                &item("sonraki", t!("macos.sonraki"), "cmd+ctrl+right"),
                &item("onceki", t!("macos.onceki"), "cmd+ctrl+left"),
                &sep(),
                &shuffle,
                &repeat,
                &like,
                &item("benzer", t!("macos.benzer"), "cmd+alt+r"),
                &sep(),
                &item("ses-ac", t!("macos.sesi_ac"), "cmd+up"),
                &item("ses-kis", t!("macos.sesi_kis"), "cmd+down"),
                &item("sessiz", t!("macos.sessiz"), "cmd+alt+down"),
                &sep(),
                &item("ekolayzer", t!("macos.ekolayzer"), "cmd+alt+e"),
                &sleep_menu,
                &private,
            ],
        )
        .ok()?;

        let window = Submenu::with_items(
            t!("macos.pencere"),
            true,
            &[
                &PredefinedMenuItem::minimize(Some(t!("macos.kucult"))),
                &PredefinedMenuItem::maximize(Some(t!("macos.pencere_yakinlastir"))),
                &item("mini", t!("macos.mini"), "cmd+alt+m"),
                &sep(),
                &PredefinedMenuItem::bring_all_to_front(Some(t!("macos.one_getir"))),
            ],
        )
        .ok()?;
        let help = Submenu::with_items(t!("macos.yardim"), true, &[&item("kisayollar", t!("macos.kisayollar"), "cmd+slash")]).ok()?;

        menu.append_items(&[&app, &file, &edit, &view, &playback, &window, &help]).ok()?;
        menu.init_for_nsapp();
        window.set_as_windows_menu_for_nsapp();
        help.set_as_help_menu_for_nsapp();

        if log::log_enabled!(log::Level::Debug)
            && let Some(mtm) = MainThreadMarker::new()
            && let Some(main) = NSApplication::sharedApplication(mtm).mainMenu()
        {
            let titles: Vec<String> = (0..main.numberOfItems()).filter_map(|i| main.itemAtIndex(i)).map(|it| it.title().to_string()).collect();
            log::debug!("menü çubuğu: {titles:?}");
        }
        let (tx, rx) = mpsc::channel();
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            let _ = tx.send(e.id.0);
            repaint();
        }));
        Some(Self { _menu: menu, rx, shuffle, repeat, private, sidebar, activity, like, sleep, last: None })
    }

    /// Tıklanan menü öğelerinin eylemleri.
    pub fn actions(&self) -> Vec<Action> {
        self.rx.try_iter().filter_map(|id| action_of(&id)).collect()
    }

    /// İşaretleri ve metinleri durumla eşitle (yalnız değiştiyse).
    pub fn sync(&mut self, s: MenuState) {
        if self.last.as_ref() == Some(&s) {
            return;
        }
        self.shuffle.set_checked(s.shuffle);
        self.repeat.set_checked(s.repeat != Repeat::Off);
        self.repeat.set_text(if s.repeat == Repeat::One { t!("macos.tekrarla_tek") } else { t!("macos.tekrarla") });
        self.private.set_checked(s.private);
        self.sidebar.set_checked(!s.rail);
        self.activity.set_checked(s.activity);
        self.like.set_enabled(s.liked.is_some());
        self.like.set_text(if s.liked == Some(true) { t!("macos.begeni_cikar") } else { t!("macos.begen") });
        for (choice, it) in &self.sleep {
            let on = match (choice, &s.sleep) {
                (None, None) => true,
                (Some(Sleep::EndOfTrack), Some(Sleep::EndOfTrack)) => true,
                (Some(Sleep::Minutes(m)), Some(Sleep::Minutes(n))) => m == n,
                _ => false,
            };
            it.set_checked(on);
        }
        self.last = Some(s);
    }
}

fn action_of(id: &str) -> Option<Action> {
    Some(match id {
        "ayarlar" => Action::Settings,
        "profil" => Action::Profile,
        "cik" => Action::Quit,
        "yeni-playlist" => Action::NewPlaylist,
        "kuyruktan-playlist" => Action::SaveQueue,
        "pencereyi-kapat" => Action::HideWindow,
        "ara" => Action::Search,
        "geri-al" => Action::Edit(EditOp::Undo),
        "yinele" => Action::Edit(EditOp::Redo),
        "kes" => Action::Edit(EditOp::Cut),
        "kopyala" => Action::Edit(EditOp::Copy),
        "yapistir" => Action::Edit(EditOp::Paste),
        "tumunu-sec" => Action::Edit(EditOp::SelectAll),
        "kenar" => Action::ToggleSidebar,
        "etkinlik" => Action::ToggleActivity,
        "git-ana" => Action::Home,
        "git-goz-at" => Action::Browse,
        "git-kutuphane" => Action::Library,
        "git-kuyruk" => Action::Queue,
        "git-simdi" => Action::NowPlaying,
        "git-sozler" => Action::Lyrics,
        "git-istatistik" => Action::Stats,
        "benzer" => Action::SongRadio,
        "ekolayzer" => Action::Equalizer,
        "mini" => Action::MiniPlayer,
        "geri" => Action::Back,
        "ileri" => Action::Forward,
        "buyut" => Action::ZoomIn,
        "kucult" => Action::ZoomOut,
        "gercek-boyut" => Action::ZoomReset,
        "oynat" => Action::PlayPause,
        "sonraki" => Action::Next,
        "onceki" => Action::Prev,
        "karistir" => Action::Shuffle,
        "tekrar" => Action::Repeat,
        "begen" => Action::Like,
        "ses-ac" => Action::VolumeUp,
        "ses-kis" => Action::VolumeDown,
        "sessiz" => Action::Mute,
        "gizli" => Action::PrivateSession,
        "kisayollar" => Action::Shortcuts,
        s if s.starts_with("uyku-") => Action::Sleep(SLEEP_CHOICES.get(s[5..].parse::<usize>().ok()?)?.0),
        _ => return None,
    })
}

/// Uygulamayı gizle (⌘W ve "kapatınca arka planda çal"): müzik sürer, Dock'tan geri gelir.
pub(crate) fn hide_app() {
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm).hide(None);
    }
}

/// Sistem tercihi: başlık çubuğuna çift tıklayınca ne olsun.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DoubleClick {
    Zoom,
    Minimize,
    Nothing,
}

pub(crate) fn double_click_action() -> DoubleClick {
    let d = NSUserDefaults::standardUserDefaults();
    match d.stringForKey(&NSString::from_str("AppleActionOnDoubleClick")).map(|s| s.to_string()).as_deref() {
        Some("Minimize") => DoubleClick::Minimize,
        Some("None") => DoubleClick::Nothing,
        Some(_) => DoubleClick::Zoom,
        None if d.boolForKey(&NSString::from_str("AppleMiniaturizeOnDoubleClick")) => DoubleClick::Minimize,
        None => DoubleClick::Zoom,
    }
}

/// Trafik ışıklarını (kapat/küçült/büyüt) köşeden içeri, üst çubuğun hizasına taşır.
/// AppKit yeniden boyutlandırmada düğmeleri eski yerine koyar; her karede denetlenir ve
/// yalnız kaymışsa yeniden yerleştirilir. `x`: ilk düğmenin sol kenarı, `center_y`: düğmelerin
/// dikey ortası (pencerenin üstünden, nokta).
/// Trafik ışıklarını gizle/göster (mini oynatıcıda gizli).
pub(crate) fn traffic_lights_hidden(frame: &eframe::Frame, hidden: bool) {
    let Ok(handle) = frame.window_handle() else { return };
    let RawWindowHandle::AppKit(h) = handle.as_raw() else { return };
    // SAFETY: AppKit görünümü pencere yaşadıkça geçerli ve bu çağrı ana thread'de (egui karesi).
    let view: &NSView = unsafe { h.ns_view.cast::<NSView>().as_ref() };
    let Some(window) = view.window() else { return };
    for b in [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton] {
        if let Some(btn) = window.standardWindowButton(b)
            && btn.isHidden() != hidden
        {
            btn.setHidden(hidden);
        }
    }
}

/// `mid_cx` verilirse ortadaki (sarı) düğmenin ortası oraya gelir (daraltılmış kenar çubuğu:
/// üçlü simge sütununa ortalanır; düğme boyu ve aralığı sistem sürümüne göre değiştiğinden
/// sabit bir sol pay simetrik durmuyordu). Dönen değer son düğmenin sağ kenarı (pencere noktası).
pub(crate) fn place_traffic_lights(frame: &eframe::Frame, x: f64, center_y: f64, mid_cx: Option<f64>) -> Option<f64> {
    let Ok(handle) = frame.window_handle() else { return None };
    let RawWindowHandle::AppKit(h) = handle.as_raw() else { return None };
    // SAFETY: AppKit görünümü pencere yaşadıkça geçerli ve bu çağrı ana thread'de (egui karesi).
    let view: &NSView = unsafe { h.ns_view.cast::<NSView>().as_ref() };
    let Some(window) = view.window() else { return None };
    let buttons: Vec<_> = [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton]
        .into_iter()
        .filter_map(|b| window.standardWindowButton(b))
        .collect();
    let first = buttons.first()?;
    let title_view = unsafe { first.superview() }?;
    let container = unsafe { title_view.superview() }?;
    let bh = first.frame().size.height;
    let bar_h = (center_y * 2.0).max(bh);
    let win_h = window.frame().size.height;
    let mut cf = container.frame();
    if (cf.size.height - bar_h).abs() > 0.5 || (cf.origin.y - (win_h - bar_h)).abs() > 0.5 {
        cf.size.height = bar_h;
        cf.origin.y = win_h - bar_h;
        container.setFrame(cf);
    }
    let gap = buttons.get(1).map_or(20.0, |b| b.frame().origin.x - first.frame().origin.x).max(20.0);
    let bw = first.frame().size.width;
    let x = match mid_cx {
        Some(cx) if buttons.len() == 3 => (cx - gap - bw / 2.0).max(4.0),
        _ => x,
    };
    for (i, b) in buttons.iter().enumerate() {
        let want = NSPoint::new(x + gap * i as f64, (bar_h - bh) / 2.0);
        let at = b.frame().origin;
        if (at.x - want.x).abs() > 0.5 || (at.y - want.y).abs() > 0.5 {
            b.setFrameOrigin(want);
            if log::log_enabled!(log::Level::Debug) {
                let r = b.convertRect_toView(b.bounds(), None);
                log::debug!("trafik ışığı {i}: pencerede x={:.1} üstten y={:.1}", r.origin.x, win_h - r.origin.y - r.size.height / 2.0);
            }
        }
    }
    Some(x + gap * (buttons.len() as f64 - 1.0) + bw)
}

/// Dock simgesi: Lime temasında sitedeki Lime ikonu, öteki temalarda paketteki asıl ikon.
/// Yalnız değişince AppKit'e gider.
pub(crate) fn sync_dock_icon(lime: bool) {
    use std::sync::atomic::{AtomicU8, Ordering};
    static SHOWN: AtomicU8 = AtomicU8::new(0);
    let want = if lime { 1 } else { 2 };
    if SHOWN.swap(want, Ordering::Relaxed) == want {
        return;
    }
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    if lime {
        let data = objc2_foundation::NSData::with_bytes(include_bytes!("../../assets/icon-lime-512.png"));
        let Some(img) = objc2_app_kit::NSImage::initWithData(mtm.alloc::<objc2_app_kit::NSImage>(), &data) else {
            log::warn!("Lime dock simgesi çözülemedi");
            return;
        };
        log::debug!("dock simgesi: lime {:?}", img.size());
        #[allow(unused_unsafe)]
        unsafe {
            app.setApplicationIconImage(Some(&img))
        };
    } else {
        log::debug!("dock simgesi: asıl");
        #[allow(unused_unsafe)]
        unsafe {
            app.setApplicationIconImage(None)
        };
    }
}

/// Geliştirme: `SOUNDIFY_MENU_PROBE=1` ile menünün hangi kısayolları yakaladığını günlüğe yazar
/// (⌘C/⌘V metin kutularına ulaşmalı, ⌘K menüde yakalanmalı). Pencere anahtar pencere
/// olduktan sonra bir kez çalışır.
pub(crate) fn probe_key_equivalents(frame: &eframe::Frame, keys: &[(&str, u16)]) {
    use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
    let Some(mtm) = MainThreadMarker::new() else { return };
    let Some(main) = NSApplication::sharedApplication(mtm).mainMenu() else { return };
    let Ok(handle) = frame.window_handle() else { return };
    let RawWindowHandle::AppKit(h) = handle.as_raw() else { return };
    // SAFETY: bkz. `place_traffic_lights`.
    let view: &NSView = unsafe { h.ns_view.cast::<NSView>().as_ref() };
    let Some(window) = view.window() else { return };
    for &(ch, code) in keys {
        let s = NSString::from_str(ch);
        let ev = {
            NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                NSEventType::KeyDown,
                NSPoint::new(0.0, 0.0),
                NSEventModifierFlags::Command,
                0.0,
                window.windowNumber(),
                None,
                &s,
                &s,
                false,
                code,
            )
        };
        if let Some(ev) = ev {
            // Yakalanırsa eylem gerçekten çalışır (⌘K aramayı, ⌘N yeni playlist diyaloğunu açar).
            let taken = main.performKeyEquivalent(&ev);
            log::info!("menü ⌘{ch}: {}", if taken { "menü yakaladı" } else { "egui'ye geçer" });
        }
    }
}
