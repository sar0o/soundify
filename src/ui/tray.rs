//! Windows bildirim alanı (tepsi) simgesi: "Kapatınca arka planda çal" açıkken pencere kapatılınca
//! gizlenir (görev çubuğunda ve Alt+Tab'da görünmez), müzik sürer, Soundify buradan geri açılır.
//!
//! Simgenin ve menünün olayları Windows'un ileti döngüsünde (ana iş parçacığı) gelir; bir kanala
//! yazılıp egui uyandırılır. Pencere gizliyken arayüz çizilmez ama `App::logic` çalışır: komutlar
//! orada işlenir (bkz. `App::tray_tick`).

use std::sync::{Mutex, OnceLock, mpsc};

use eframe::egui;
use tray_icon::{
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrayCmd {
    Show,
    PlayPause,
    Next,
    Prev,
    Quit,
}

/// Olay işleyicileri süreç başına bir kez kurulabiliyor (tray-icon ve muda içinde `OnceCell`):
/// kanal ve egui bağlamı da bir kez, burada.
struct Hub {
    tx: Mutex<mpsc::Sender<TrayCmd>>,
    ctx: egui::Context,
    ids: Mutex<Vec<(MenuId, TrayCmd)>>,
}

static HUB: OnceLock<Hub> = OnceLock::new();

fn send(cmd: TrayCmd) {
    if let Some(h) = HUB.get() {
        let _ = h.tx.lock().unwrap().send(cmd);
        h.ctx.request_repaint();
    }
}

pub(crate) struct Tray {
    icon: TrayIcon,
    rx: mpsc::Receiver<TrayCmd>,
    play: MenuItem,
    /// Son yazılan (ipucu, çalıyor mu): değişmedikçe sisteme yeniden yazılmaz.
    shown: Option<(String, bool)>,
}

impl Tray {
    pub(crate) fn new(ctx: &egui::Context) -> Option<Self> {
        let (tx, rx) = mpsc::channel();
        let hub = HUB.get_or_init(|| {
            MenuEvent::set_event_handler(Some(|e: MenuEvent| {
                let cmd = HUB.get().and_then(|h| h.ids.lock().unwrap().iter().find(|(id, _)| *id == e.id).map(|(_, c)| *c));
                if let Some(c) = cmd {
                    send(c);
                }
            }));
            TrayIconEvent::set_event_handler(Some(|e: TrayIconEvent| match e {
                // Sol tık (bırakınca) ya da çift tık: pencereyi aç. Sağ tık menüyü açar (sistem).
                TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } | TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => send(TrayCmd::Show),
                _ => {}
            }));
            Hub { tx: Mutex::new(tx.clone()), ctx: ctx.clone(), ids: Mutex::new(Vec::new()) }
        });
        // Simge yeniden kurulduysa (ayar kapatılıp açıldı) yeni kanal geçerli.
        *hub.tx.lock().unwrap() = tx;

        let show = MenuItem::new(t!("tepsi.goster"), true, None);
        let play = MenuItem::new(t!("tepsi.oynat"), true, None);
        let next = MenuItem::new(t!("tepsi.sonraki"), true, None);
        let prev = MenuItem::new(t!("tepsi.onceki"), true, None);
        let quit = MenuItem::new(t!("tepsi.cik"), true, None);
        let menu = Menu::new();
        menu.append_items(&[&show, &PredefinedMenuItem::separator(), &play, &next, &prev, &PredefinedMenuItem::separator(), &quit]).map_err(|e| log::warn!("tepsi menüsü kurulamadı: {e}")).ok()?;
        *hub.ids.lock().unwrap() = vec![
            (show.id().clone(), TrayCmd::Show),
            (play.id().clone(), TrayCmd::PlayPause),
            (next.id().clone(), TrayCmd::Next),
            (prev.id().clone(), TrayCmd::Prev),
            (quit.id().clone(), TrayCmd::Quit),
        ];
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("Soundify")
            .with_icon(icon()?)
            .build()
            .map_err(|e| log::warn!("tepsi simgesi kurulamadı: {e}"))
            .ok()?;
        Some(Self { icon, rx, play, shown: None })
    }

    /// Bekleyen komutlar.
    pub(crate) fn poll(&self) -> Vec<TrayCmd> {
        self.rx.try_iter().collect()
    }

    /// İpucunda çalan parça, menüde Oynat/Duraklat.
    pub(crate) fn sync(&mut self, now: Option<(&str, &str)>, playing: bool) {
        let tip = match now {
            // Windows ipucu 127 karakterle sınırlı.
            Some((title, artist)) => format!("{title} · {artist}").chars().take(120).collect(),
            None => "Soundify".to_string(),
        };
        if self.shown.as_ref().is_some_and(|(t, p)| *t == tip && *p == playing) {
            return;
        }
        let _ = self.icon.set_tooltip(Some(&tip));
        self.play.set_text(if playing { t!("tepsi.duraklat") } else { t!("tepsi.oynat") });
        self.shown = Some((tip, playing));
    }
}

/// Uygulama simgesi, bildirim alanı boyunda (Windows 32 px'e kadar ölçekler).
fn icon() -> Option<tray_icon::Icon> {
    let img = image::load_from_memory(include_bytes!("../../assets/icon-256.png")).ok()?.to_rgba8();
    // Görselin saydam kenar payı kırpılır: simge bildirim alanında küçük kalmasın.
    let (mut x0, mut y0, mut x1, mut y1) = (img.width(), img.height(), 0, 0);
    for (x, y, p) in img.enumerate_pixels() {
        if p[3] > 8 {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    let img = if x1 > x0 && y1 > y0 { image::imageops::crop_imm(&img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image() } else { img };
    let small = image::imageops::resize(&img, 32, 32, image::imageops::FilterType::Lanczos3);
    tray_icon::Icon::from_rgba(small.into_raw(), 32, 32).map_err(|e| log::warn!("tepsi simgesi: {e}")).ok()
}
