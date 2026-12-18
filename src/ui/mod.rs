//! egui arayüzü. Durumu motordan okur, kullanıcı eylemlerini `Cmd` olarak yollar.
//!
//! Tek görünüm var (design/refs/gece.webp): `shell` pencerenin iskeletini (kenar çubuğu, üst
//! çubuk, Etkinlik paneli, oynatıcı) kurar, `pages` içerik alanını çizer. Her şey `kit`
//! bileşenleriyle ve `ds` tokenlarıyla çizilir.

mod actions;
mod chill;
mod chrome;
mod data;
mod easter;
#[cfg(not(target_os = "ios"))]
mod gfx;
#[cfg(target_os = "ios")]
#[path = "gfx_stub.rs"]
mod gfx;
mod anim;
mod hype;
pub(crate) mod frame;
pub(crate) mod theme;
pub(crate) mod keymap;
mod hotkeys;
mod lyric_window;
mod palette;
mod sense;
pub(crate) mod lol;
pub(crate) mod mem;
pub(crate) mod ds;
pub(crate) mod images;
pub(crate) mod kit;
mod media;
mod nav;
mod pages;
#[cfg(target_os = "macos")]
mod macos;
mod shell;
mod autoscroll;
#[cfg(test)]
mod tests;
mod touch;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod win;
mod vinyl;
mod scenes;
mod splash;
mod whats_new;

use std::collections::{HashMap, HashSet};

use eframe::egui;
pub use nav::Route;

/// İleri/geri sarma adımı (ms): klavye (⇧ ←/→) ve medya tuşları; Ayarlar → Çalma.
pub(crate) static SEEK_STEP_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(10_000);
/// Ses kısayollarının adımı (yüzde; kv `ses_adimi`).
pub(crate) static VOLUME_STEP: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(10);

pub(crate) fn volume_step() -> f32 {
    VOLUME_STEP.load(std::sync::atomic::Ordering::Relaxed) as f32 / 100.0
}

pub(crate) fn seek_step() -> u64 {
    SEEK_STEP_MS.load(std::sync::atomic::Ordering::Relaxed)
}
/// Motorun arayüzü uyandırması (pencere arkadayken kare sınırıyla).
pub use ds::wake;

use crate::{
    engine::{Cmd, Handle, ToastKind},
    model::{ListId, Source, Track},
};

/// Yazmayı bırakınca aramanın başlaması için beklenen süre (sn).
const SEARCH_DEBOUNCE: f64 = 0.3;

/// Bellekteki bir görselin kullanımı: en son çizildiği kare ve an (LRU), hazır olduğu an
/// (belirme solması için) ve görüldüğünde henüz yüklenmemiş miydi.
pub(crate) struct ImageUse {
    pub frame: u64,
    pub seen: f64,
    pub ready_at: f64,
    pub pending: bool,
}

/// Arka planda hazırlanan playlist kapakları: (kapak anahtarı, file:// adresi ya da hata).
pub(crate) type CoverJobs = std::sync::Arc<std::sync::Mutex<Vec<(String, Result<String, String>)>>>;

/// Ses çıkışı: aygıt akışı ve ana mikseri ona bağlayan musluk (aygıt değiştirmek için).
pub struct AudioOut {
    pub stream: rodio::OutputStream,
    pub output: crate::audio::Output,
    /// Şu an açık aygıt (None = sistemin varsayılanı).
    pub device: Option<String>,
    /// Kullanıcının seçtiği aygıt: takılı değilken varsayılan çalar, bağlanınca ona dönülür.
    pub preferred: Option<String>,
    /// Varsayılan kipte akışın açıldığı aygıt (sistem çıkışı değişti mi diye).
    pub opened_on: Option<String>,
    /// Arka planda yoklanan aygıt listesi ve en son bakılan sürümü.
    pub devices: std::sync::Arc<std::sync::Mutex<crate::audio::Devices>>,
    pub seen_rev: u64,
}

impl AudioOut {
    /// Varsayılan aygıtta açılmış akışla; aygıt değişince `repaint` arayüzü uyandırır.
    pub fn new(stream: rodio::OutputStream, output: crate::audio::Output, repaint: impl Fn() + Send + 'static) -> Self {
        Self { stream, output, device: None, preferred: None, opened_on: crate::audio::default_output(), devices: crate::audio::watch_devices(repaint), seen_rev: 0 }
    }

    /// Menüler için: (sistem varsayılanı, aygıtlar).
    pub fn device_list(&self) -> (Option<String>, Vec<String>) {
        let d = self.devices.lock().unwrap();
        (d.default.clone(), d.list.clone())
    }
}

pub struct App {
    pub(crate) engine: Handle,
    _rt: tokio::runtime::Runtime,
    pub(crate) audio: Option<AudioOut>,
    media: Option<media::MediaKeys>,
    pub(crate) nav: nav::Nav,
    /// Sayfanın açıldığı an (kısa solma için).
    route_changed_at: f64,
    pub(crate) shell: shell::Shell,
    /// Son karedeki içerik genişliği ve pencere.
    content_w: f32,
    last_screen: egui::Rect,
    /// Mini oynatıcı açıkken önceki pencere boyu.
    pub(crate) mini: Option<shell::Mini>,
    /// Oynatıcının animasyon durumu (parça geçişi, kapak rengi).
    pub(crate) fx: shell::PlayerFx,
    /// Kapağın büyük oynatıcıyı açtığını anlatan balon (bir kez görülür) ve belirdiği an.
    pub(crate) hint_cover: bool,
    pub(crate) hint_since: Option<f64>,
    /// Etkinlik panelindeki yenile düğmesinin dönüşü: (başladığı an, bitmesi gereken an).
    pub(crate) refresh_spin: Option<(f64, Option<f64>)>,
    // ---- arama ----
    pub(crate) search: String,
    pub(crate) search_focus: bool,
    pub(crate) search_edit_at: Option<f64>,
    last_search: String,
    pub(crate) search_history: Vec<String>,
    pub(crate) search_tab: pages::search::Tab,
    pub(crate) search_source: Option<Source>,
    // ---- sayfa durumu ----
    /// Liste sayfasındaki süzgeç metni ve sıralama (sayfa değişince sıfırlanır).
    pub(crate) filter: String,
    pub(crate) sort: Option<(kit::track::SortCol, bool)>,
    /// "En çok / son dinlediğin" sıralamasının dinleme özeti (yalnız o seçiliyken bellekte).
    pub(crate) listen_stats: Option<pages::sort::ListenStats>,
    /// Sıralamanın hangi liste için yüklendiği (kv `liste_sira:<anahtar>`, sayfa değişince sıfır).
    pub(crate) sort_loaded: Option<String>,
    /// Salt okunur listenin kayıtlı özel sırası önbelleği: (anahtar, parça kimliği → sıra).
    pub(crate) custom_order: Option<(String, std::collections::HashMap<String, usize>)>,
    /// Özel sıra her değiştiğinde artar (satır önbelleğinin anahtarında).
    pub(crate) custom_ver: u64,
    /// Son süzülmüş/sıralanmış satırlar (bkz. `visible_rows_in`).
    pub(crate) rows_cache: Option<(pages::list::RowsKey, Vec<usize>)>,
    /// Kütüphane ve kenar çubuğu sırası (kv `kutuphane_sira`): 0 özel, 1 alfabetik, 2 parça
    /// sayısı, 3 son çalınan (varsayılan).
    pub(crate) library_sort: u8,
    /// Beğenilenler sayfasında kaynak süzgeci.
    pub(crate) liked_source: Option<Source>,
    /// Playlist'ler sayfasında süzgeç (0 hepsi, 1 Soundify, 2 Spotify, 3 SoundCloud).
    pub(crate) library_filter: u8,
    /// SoundCloud listeleri: "trending" ya da "top".
    pub(crate) chart_kind: &'static str,
    pub(crate) row_drag: Option<kit::track::RowDrag>,
    /// Animasyonla çıkarılan satır ve ardından alttakilerin kayması.
    pub(crate) removing: Option<kit::track::Removing>,
    pub(crate) collapse: Option<kit::track::Collapse>,
    pub(crate) dialog: Option<kit::dialog::Dialog>,
    /// "Yenilikler" penceresi (yeni sürümle ilk açılışta ya da menüden).
    pub(crate) whats_new: Option<whats_new::WhatsNew>,
    pub(crate) show_activity: bool,
    /// Dar pencerede Etkinlik çekmecesi açık.
    pub(crate) drawer_open: bool,
    pub(crate) rail: bool,
    /// Kenar çubuğunun (açıkken) genişliği ve sürüklenirken başladığı genişlik.
    pub(crate) side_w: f32,
    pub(crate) side_drag: Option<f32>,
    /// Beğeniden çıkarılmayı bekleyen satırlar (geri alma süresi).
    pub(crate) unliking: Vec<kit::track::Unliking>,
    /// Kullanıcının seçtiği playlist kapakları (anahtar → file:// adresi) ve hazırlananlar.
    pub(crate) custom_covers: HashMap<String, String>,
    /// Kütüphanede sabitlenen listeler (kapak anahtarlarıyla, sabitleme sırasıyla).
    pub(crate) pinned: Vec<String>,
    /// Kenar çubuğu satırları ve kütüphanenin parmak izi (bkz. `sidebar_rows`).
    pub(crate) sidebar_cache: std::cell::RefCell<Option<(u64, std::sync::Arc<Vec<shell::SidebarRow>>)>>,
    pub(crate) cover_jobs: CoverJobs,
    pub(crate) reduce_motion: bool,
    /// Tema tercihi (koyu / açık / sistemle aynı).
    pub(crate) theme_pref: ThemePref,
    /// Yerleşik + kullanıcı temaları (ilki Gece).
    pub(crate) themes: Vec<theme::Theme>,
    /// Kullanıcı tema klasörünün izi ve son bakılan an (dosya değişince yeniden yüklenir).
    theme_stamp: u64,
    theme_checked: f64,
    /// Şu an gösterilen temanın kimliği (geçiş solması yalnız tema değişince).
    theme_shown: String,
    /// Vurgu seçimi (kv `vurgu`) ve yoğunluk (kv `yogunluk`; yoksa temanınki).
    pub(crate) accent_pref: theme::AccentPref,
    pub(crate) density_pref: Option<theme::Density>,
    /// Klavye kısayolları (kv `kisayollar`) ve Ayarlar'da yeni tuşu beklenen eylem.
    pub(crate) keymap: keymap::Keymap,
    pub(crate) capturing: Option<actions::Action>,
    /// Eklentiler (Discord, Last.fm, bildirim, yayıncı kartı): arka plan iş parçacığı.
    pub(crate) ext: crate::ext::Hub,
    /// Komut paleti (açıksa), masaüstü söz penceresi, genel kısayollar (eklentiler).
    pub(crate) palette: Option<palette::Palette>,
    /// "?" kısayol kartı açık.
    pub(crate) shortcut_card: bool,
    pub(crate) lyric_window: lyric_window::LyricWindow,
    hotkeys: Option<hotkeys::Hotkeys>,
    /// Dil tercihi: dil kodu ya da "sistem" (kv `dil`).
    pub(crate) lang_pref: String,
    /// Oynatıcı çubuğu mat cam mı (kv `oynatici_zemin`), GPU efektleri.
    pub(crate) player_glass: bool,
    /// Coşku modu (kv `cosku`), vuruş izleyicisi ve büyük oynatıcıdaki kapağın yeri (kıvılcımlar
    /// oradan saçılır); sanatçı sürprizleri (kv `sanatci_surpriz`).
    pub(crate) hype_on: bool,
    pub(crate) hype: hype::Hype,
    /// Müzik algısı (spektrum/tempo/söz akışı): coşku ve sahnelerin girdisi.
    pub(crate) sense: sense::Sense,
    /// Algının takip ettiği parça (değişince tempo/söz durumu sıfırlanır).
    pub(crate) sense_track: String,
    /// Ses ölçümünün gecikme hattı ve bu karede "duyulan" ölçüm: efektler sesin önünde
    /// gitmesin (bkz. `sense::Delay`). Kare başına bir kez doldurulur; coşku sahnesi de,
    /// oynat düğmesinin nabzı da aynı görüntüyü okur.
    pub(crate) beat_delay: sense::Delay,
    pub(crate) heard: sense::Heard,
    /// Kullanıcının elle kaydırması (sn, kv `cosku_gecikme`): uygulamanın göremediği
    /// gecikmeler için (Bluetooth kulaklık, televizyon, ses kartı sürücüsü).
    pub(crate) hype_offset: f32,
    /// Büyük oynatıcıda kapak plak olarak (kv `kapak_stili` = "plak") ve plağın dönüşü.
    pub(crate) cover_vinyl: bool,
    pub(crate) vinyl: vinyl::Vinyl,
    pub(crate) scenes: scenes::Scenes,
    /// Büyük oynatıcıda son fare/klavye hareketi (odak: bir süre kıpırdamazsa üst denetimler söner).
    pub(crate) np_active_at: f64,
    /// Gizli oyun (Konami kodu).
    pub(crate) konami: easter::Konami,
    pub(crate) game: Option<easter::Game>,
    pub(crate) np_cover: egui::Rect,
    pub(crate) surprises: bool,
    /// Bellek profili (kv `bellek_profili`) ve bekçinin son baktığı an.
    pub(crate) mem: mem::MemProfile,
    mem_checked: f64,
    /// Son ayak izi günlüğü (5 dakikada bir `bellek: N MB`).
    mem_logged: f64,
    /// Kare ölçer (bkz. `frame`).
    frames: frame::Meter,
    /// Köşede kare göstergesi (kv `kare_gostergesi`, `SOUNDIFY_KARE=1`).
    frame_hud: bool,
    /// Ayarlar → Performans → "Oyunlarım" düzenlenirken metin.
    pub(crate) game_list_edit: Option<String>,
    /// Gizliyken çalışma kümesinin son boşaltıldığı an.
    ws_trimmed: f64,
    /// Pencere görünür ama arkada (Windows): o zamandan beri.
    unfocused_since: Option<f64>,
    /// Pencerenin görünmez olduğu an (küçültüldü, gizlendi, tam ekran oyunun altında).
    hidden_since: Option<f64>,
    /// Chill ekranı sayfa başlığını kendi afişinde çizdi (ortak sayfanın `page_title`'ı çizmez).
    pub(crate) chill_titled: bool,
    /// Son fare/klavye/kaydırma hareketi (öndeyken boşaltma yalnız kullanıcı dururken).
    last_input: f64,
    /// Pencere bildirim alanına gizlendi (Windows; `ui` bu sürede çağrılmaz).
    pub(crate) window_hidden: bool,
    /// `--gizli` ile açıldı (bilgisayar açılınca sessizce): ilk karede pencere gizlenir ve
    /// bildirim alanı simgesi kurulur. Kullanıcı pencereyi bir kez açınca düşer.
    pub(crate) start_hidden: bool,
    /// Çalarken bilgisayarın uykuya geçmesini tutan sistem kilidi (bkz. `crate::awake`).
    awake: crate::awake::Awake,
    pub(crate) awake_pref: bool,
    /// Açılışta kaldığın yerden çalmaya devam: kuyruktaki parça çalınabilir olunca bir kez.
    resume_at_start: bool,
    /// Son boşaltmadan sonra ölçülen ayak izi (bayt): bunun belirgin üstüne çıkmadıkça yeniden
    /// boşaltılmaz (profilin hedefi ulaşılamayacak kadar düşükse her beş saniyede görseller
    /// silinip yeniden yüklenmesin).
    mem_floor: u64,
    mem_trimmed: bool,
    /// Kapak önbelleğinin sınıra göre son budandığı an (dakikada bir; yeni kapaklar diske
    /// yazıldıkça sınır aşılmasın).
    cache_pruned: f64,
    /// Sayfanın zemin yıkaması için kabukta ayrılan çizim yeri: (katman, şekil sırası, alan).
    pub(crate) wash_slot: Option<(egui::LayerId, egui::layers::ShapeIdx, egui::Rect)>,
    /// iPhone tanı kipi: kendiliğinden giriş bir kez gönderildi.
    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    diag_login_sent: bool,
    /// Telefonda ayarlarda bir kategorinin sayfası açık (değilse kategori listesi).
    pub(crate) settings_detail: bool,
    /// Son sayfa değişiminin yönü (telefonda geçiş kayması): 1 ileri, -1 geri, 0 sekme.
    pub(crate) nav_dir: i8,
    /// Tema geçişi: başladığı an ve eski zemin rengi.
    theme_fade: Option<(f64, egui::Color32)>,
    /// Pencere kendiliğinden bir kez gizlendi (`--gizli` sessiz açılış ya da `SOUNDIFY_GIZLE`).
    hidden_once: bool,
    /// Ses ayarı eski büyük hap mı (kv `ses_stili`).
    pub(crate) volume_pill: bool,
    pub(crate) gfx: gfx::Gfx,
    /// Başka sayfadan "çal" ile açılan albüm/sanatçı: verisi gelince çalınır.
    pub(crate) autoplay: Option<String>,
    // ---- istek takibi ----
    requested_meta: HashSet<String>,
    requested_art: HashSet<String>,
    /// Bu oturumda istenen sayfalar (sanatçı, albüm, kategori): her karede tekrar istenmez.
    requested_pages: HashSet<String>,
    /// Bellekteki görseller ve en son çizildikleri kare (LRU).
    images: HashMap<String, ImageUse>,
    /// Görülmeyen kapakların en son temizlendiği an.
    images_swept: f64,
    /// Önbellek temizlendi: bir sonraki karede bellekteki görseller de bırakılır.
    pub(crate) forget_images: bool,
    pub(crate) seek_drag: Option<f32>,
    /// İstatistik sayfasının hesaplanmış verisi.
    pub(crate) stats_cache: Option<pages::stats::StatsData>,
    /// "Yeniden keşfet" seçkisi: (beğeni sayısı, gün) değişene dek aynı.
    pub(crate) rediscover_cache: Option<((usize, usize), Vec<Track>)>,
    /// Albüm önbelleği: (beğenilerdeki yüklü parça sayısı, albümler).
    albums_cache: Option<(usize, std::rc::Rc<Vec<data::AlbumInfo>>)>,
    artist_tracks_cache: std::cell::RefCell<Option<data::ArtistTracksCache>>,
    /// Geliştirme: `SOUNDIFY_SHOT=yol.png` verilirse açılıştan sonra pencerenin görüntüsünü kaydeder.
    shot: Option<(std::path::PathBuf, std::time::Instant)>,
    /// Geliştirme: `SOUNDIFY_DEMO_PLAY` verilirse beğeniler yüklenince kısık sesle çalmaya başlar.
    demo_play: bool,
    /// Ekran görüntüsü kipi (dış girdi yok sayılır).
    shot_mode: bool,
    /// Ayarlar açılınca kaydırılacak bölüm ("kisayollar").
    pub(crate) settings_anchor: Option<&'static str>,
    /// Ayarlarda seçili kategori ve arama.
    pub(crate) settings_cat: &'static str,
    pub(crate) settings_query: String,
    /// Çık seçildi: pencere kapatma isteği arka plana alınmaz.
    pub(crate) quitting: bool,
    /// Diyalogda "Oluşturunca aç" seçildi: liste oluşunca sayfasına gidilir.
    pub(crate) open_created: bool,
    /// Şimdi çalıyor sekmesi (0 kapak, 1 sözler, 2 yorumlar) ve sözlerde elle kaydırma anı
    /// (birkaç saniye kendiliğinden kaydırma durur).
    pub(crate) now_tab: u8,
    /// Söz ekranının kayma/geçiş durumu.
    pub(crate) lv: pages::lyrics::LyricsView,
    /// Çalan parçanın söz eşitlemesi (kayma, hız).
    pub(crate) lsync: pages::lyrics::LyricSync,
    /// SoundCloud sözlerinde "satıra tıklayarak eşle" ipucu henüz gösterilmeli mi.
    pub(crate) tip_lyric_tap: bool,
    /// Telefonda kaydırma dokunuşları tıklama sayılmasın.
    tap_guard: touch::TapGuard,
    /// Farenin orta tuşuyla kaydırma.
    autoscroll: autoscroll::AutoScroll,
    /// ⌘F: sayfadaki liste içi arama kutusu odaklansın (kutu çizilince alır).
    pub(crate) find_focus: bool,
    /// Liste içi aramada Enter: sonuçlar çalsın (sayfa bu karede uygular).
    pub(crate) filter_play: bool,
    /// Pencere son karede öndeydi (öne gelişte beğeniler yoklanır).
    was_focused: bool,
    /// Playlist sayfasındaki "parça bul" araması: metin, son yazma anı, gönderilen sorgu.
    pub(crate) find: String,
    pub(crate) find_edit_at: Option<f64>,
    pub(crate) find_sent: String,
    /// Podcast araması: yazılan ve son yazma anı.
    pub(crate) podcast_query: String,
    pub(crate) podcast_edit_at: Option<f64>,
    /// Ekolayzer ve ses işleme ayarları (kalıcı; çıkış musluğuna uygulanır).
    pub(crate) sound: crate::dsp::Settings,
    /// İlk kurulum ekranı (pencerenin tamamı) açıksa durumu.
    pub(crate) setup: Option<pages::setup::Setup>,
    /// Pencere kapatılınca: true → gizle, müzik sürsün; false → çık.
    pub(crate) close_to_background: bool,
    /// Windows: bildirim alanı simgesi ("kapatınca arka planda çal" açıkken).
    #[cfg(windows)]
    tray: Option<tray::Tray>,
    #[cfg(target_os = "macos")]
    menubar: Option<macos::MenuBar>,
    #[cfg(target_os = "macos")]
    pub(crate) double_click: macos::DoubleClick,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, engine: Handle, rt: tokio::runtime::Runtime, audio: Option<AudioOut>) -> Self {
        #[allow(unused_mut)]
        let mut app = Self::build(&cc.egui_ctx, engine, rt, audio);
        // Windows: medya tuşları ve görev çubuğundaki "Şimdi çalıyor" penceresi (SMTC).
        #[cfg(windows)]
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(h) = cc.window_handle()
                && let RawWindowHandle::Win32(w) = h.as_raw()
            {
                let hwnd = w.hwnd.get() as *mut std::ffi::c_void;
                ds::set_hwnd(w.hwnd.get());
                // Çerçevesiz pencere Windows 11'de de yuvarlak köşeli olsun (Windows 10 yok sayar).
                use windows_sys::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute};
                let pref = DWMWCP_ROUND;
                unsafe { DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &pref as *const _ as *const std::ffi::c_void, std::mem::size_of_val(&pref) as u32) };
                // Çerçevesiz pencereye DWM gölgesi: 1 px'lik görünmez çerçeve uzatması yeter
                // (macOS'taki pencere gölgesinin karşılığı; penceresiz düz bir kart gibi duruyordu).
                let m = windows_sys::Win32::UI::Controls::MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 0, cyBottomHeight: 1 };
                unsafe { DwmExtendFrameIntoClientArea(hwnd, &m) };
                if app.audio.is_some() {
                    app.media = media::MediaKeys::new(app.engine.clone(), Some(hwnd));
                }
            }
        }
        #[cfg(target_os = "macos")]
        {
            let ctx = cc.egui_ctx.clone();
            app.menubar = macos::MenuBar::install(move || crate::ui::ds::tick(&ctx));
        }
        app
    }

    /// `CreationContext` olmadan kurulum (arayüz testleri).
    pub fn build(ctx: &egui::Context, engine: Handle, rt: tokio::runtime::Runtime, audio: Option<AudioOut>) -> Self {
        crate::fonts::install(ctx);
        ds::apply(ctx);
        // Ağdan görseller: sınırlı eşzamanlılık + disk önbelleği (bkz. images.rs).
        let bytes = images::CachedHttpLoader::new(rt.handle().clone());
        let cache = bytes.bytes_cache();
        ctx.add_bytes_loader(std::sync::Arc::new(bytes));
        ctx.add_image_loader(std::sync::Arc::new(images::ScaledImageLoader::new(rt.handle().clone(), cache)));
        // Doku yüklenince görselin bayt ve çözülmüş kopyası bırakılır (gerekirse diskten gelir).
        ctx.options_mut(|o| o.reduce_texture_memory = true);
        let db = engine.db.clone();
        let kv = |k: &str| db.get(k).ok().flatten();
        chill::prefs::set(chill::prefs::load(kv));
        // Geliştirme: SOUNDIFY_ROUTE açılış sayfası ("artist:<anahtar>", "album:<anahtar>",
        // "search:<sorgu>", "list:<recent|top>" de olur).
        // Ayarlardaki "açılışta şu sayfa" aynı adları kullanır; geliştirme değişkeni önce gelir.
        let route_env = std::env::var("SOUNDIFY_ROUTE").ok().or_else(|| kv("acilis_sayfasi")).unwrap_or_default();
        let mut start_search = None;
        let start = match route_env.as_str() {
            r if r.starts_with("artist:") => Route::Artist(r["artist:".len()..].to_string()),
            r if r.starts_with("disko:") => Route::Discography(r["disko:".len()..].to_string()),
            r if r.starts_with("yerel:") => Route::List(ListId::Local(r["yerel:".len()..].parse().unwrap_or(0))),
            r if r.starts_with("playlist:") => Route::List(ListId::Playlist(Source::Spotify, r["playlist:".len()..].to_string())),
            r if r.starts_with("album:") => Route::Album(r["album:".len()..].to_string()),
            r if r.starts_with("search:") => {
                start_search = Some(r["search:".len()..].to_string());
                Route::Search
            }
            "list:recent" => Route::List(ListId::Recent),
            "list:top" => Route::List(ListId::Top),
            "made" => Route::MadeForYou,
            "library" => Route::Library,
            "stats" => Route::Stats,
            "yenilikler" => Route::NewReleases,
            "profile" => Route::Profile,
            "settings" => Route::Settings,
            "now" => Route::NowPlaying,
            "sozler" | "kunye" => Route::NowPlaying,
            "liked" => Route::List(ListId::LikedAll),
            "albums" => Route::Albums,
            "artists" => Route::Artists,
            "browse" => Route::Browse,
            "radio" => Route::Radio,
            "yerel" => Route::List(ListId::LocalFiles),
            "podcast" => Route::Podcasts,
            "queue" => Route::Queue,
            "search" => Route::Search,
            _ => Route::Home,
        };
        let reduce_motion = kv("hareketi_azalt").map(|v| v == "1").unwrap_or_else(system_reduce_motion);
        ds::set_reduced(ctx, reduce_motion);
        // Geliştirme: SOUNDIFY_TEMA=acik|koyu|sistem kayıtlı tercihi ezer (ekran görüntüleri).
        let theme_pref = ThemePref::from_kv(std::env::var("SOUNDIFY_TEMA").ok().or_else(|| kv("tema")).as_deref());
        // Dil: kayıtlı seçim ya da sistemin dili (geliştirme: SOUNDIFY_DIL=en).
        let lang_pref = std::env::var("SOUNDIFY_DIL").ok().or_else(|| kv("dil")).unwrap_or_else(|| "sistem".into());
        // Testler Türkçe koşar (düğmeleri Türkçe adlarıyla bulur; makinenin diline bağlı kalmasın).
        if !cfg!(test) {
            crate::i18n::set_lang(if lang_pref == "sistem" { crate::i18n::system_lang() } else { &lang_pref });
        }
        let ext_rt = rt.handle().clone();
        let mut themes = theme::builtins();
        themes.extend(theme::load_user(&theme::user_dir()));
        let accent_pref = theme::AccentPref::from_kv(kv("vurgu").as_deref());
        let density_pref = match kv("yogunluk").as_deref() {
            Some("rahat") => Some(theme::Density::Comfortable),
            Some("sik") => Some(theme::Density::Compact),
            _ => None,
        };
        {
            let t = theme_pref.resolve(ctx, &themes);
            let (p, l) = theme_parts(t, accent_pref, density_pref, None);
            ds::set_palette(p);
            ds::set_look(l);
        }
        ds::apply(ctx);
        // Windows'ta pencere tutamacı gerekiyor: `new` kurar.
        let media = if cfg!(windows) { None } else { audio.as_ref().and_then(|_| media::MediaKeys::new(engine.clone(), None)) };
        let mut app = Self {
            _rt: rt,
            audio,
            media,
            nav: nav::Nav::new(Route::Home),
            route_changed_at: 0.0,
            content_w: 0.0,
            last_screen: egui::Rect::NOTHING,
            refresh_spin: None,
            mini: None,
            fx: shell::PlayerFx::new(kv("kalan_sure").as_deref() == Some("1")),
            hint_cover: kv("ipucu_buyuk_oynatici").is_none() && std::env::var_os("SOUNDIFY_SHOT").is_none(),
            hint_since: None,
            shell: shell::Shell::compute(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0)), shell::Prefs::default()),
            search: String::new(),
            search_focus: false,
            search_edit_at: None,
            last_search: String::new(),
            search_history: kv("arama_gecmisi").and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default(),
            search_tab: pages::search::Tab::All,
            search_source: None,
            filter: String::new(),
            sort: None,
            listen_stats: None,
            sort_loaded: None,
            custom_order: None,
            custom_ver: 0,
            rows_cache: None,
            library_sort: kv("kutuphane_sira").and_then(|v| v.parse().ok()).unwrap_or(3),
            liked_source: None,
            library_filter: 0,
            chart_kind: "trending",
            row_drag: None,
            removing: None,
            collapse: None,
            dialog: None,
            show_activity: kv("etkinlik_paneli").as_deref() != Some("0"),
            drawer_open: false,
            rail: kv("kenar_ray").as_deref() == Some("1"),
            side_w: kv("kenar_genislik").and_then(|v| v.parse::<f32>().ok()).unwrap_or(ds::SIDEBAR_W).clamp(shell::SIDE_MIN, shell::SIDE_MAX),
            side_drag: None,
            unliking: Vec::new(),
            custom_covers: db.kv_prefix("kapak-ozel:").unwrap_or_default().into_iter().map(|(k, v)| (k["kapak-ozel:".len()..].to_string(), v)).collect(),
            cover_jobs: Default::default(),
            sidebar_cache: Default::default(),
            pinned: kv("sabitli").and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default(),
            reduce_motion,
            theme_pref,
            theme_stamp: theme::dir_stamp(&theme::user_dir()),
            theme_checked: 0.0,
            themes,
            theme_shown: String::new(),
            accent_pref,
            density_pref,
            keymap: {
                let k = keymap::Keymap::from_kv(kv("kisayollar").as_deref());
                keymap::set_menu_keymap(&k);
                k
            },
            capturing: None,
            ext: crate::ext::Hub::start(db.clone(), ext_rt),
            palette: None,
            shortcut_card: false,
            lyric_window: lyric_window::LyricWindow::from_kv(crate::ext::enabled(&db, crate::ext::LYRICS_WINDOW), kv("eklenti:soz_penceresi:gecirgen").as_deref(), kv("eklenti:soz_penceresi:boy").as_deref()),
            hotkeys: if crate::ext::enabled(&db, crate::ext::HOTKEYS) && !cfg!(test) { hotkeys::Hotkeys::start(ctx) } else { None },
            lang_pref,
            player_glass: kv("oynatici_zemin").as_deref() != Some("duz"),
            mem: mem::MemProfile::from_kv(kv("bellek_profili").as_deref()),
            hype_on: kv("cosku").as_deref() == Some("1"),
            hype: hype::Hype::with_gain(kv("cosku_yogunluk").and_then(|v| v.parse().ok()).unwrap_or(1.0)),
            sense: sense::Sense::default(),
            sense_track: String::new(),
            beat_delay: sense::Delay::default(),
            heard: sense::Heard::default(),
            hype_offset: kv("cosku_gecikme").and_then(|v| v.parse().ok()).unwrap_or(0.0),
            cover_vinyl: kv("kapak_stili").as_deref() == Some("plak"),
            vinyl: vinyl::Vinyl::default(),
            scenes: scenes::Scenes::default(),
            np_active_at: 0.0,
            konami: easter::Konami::default(),
            game: None,
            np_cover: egui::Rect::NOTHING,
            surprises: kv("sanatci_surpriz").as_deref() != Some("0"),
            mem_checked: 0.0,
            mem_logged: 0.0,
            frames: frame::Meter::default(),
            game_list_edit: None,
            frame_hud: std::env::var_os("SOUNDIFY_KARE").is_some() || db.get("kare_gostergesi").ok().flatten().as_deref() == Some("1"),
            ws_trimmed: f64::NEG_INFINITY,
            unfocused_since: None,
            hidden_since: None,
            last_input: 0.0,
            chill_titled: false,
            window_hidden: false,
            start_hidden: std::env::args().any(|a| a == crate::autostart::HIDDEN_FLAG),
            awake: crate::awake::Awake::default(),
            awake_pref: kv("uyutma").as_deref() == Some("1"),
            resume_at_start: kv("acilista_cal").as_deref() == Some("1"),
            mem_floor: 0,
            mem_trimmed: false,
            cache_pruned: 0.0,
            theme_fade: None,
            hidden_once: false,
            wash_slot: None,
            diag_login_sent: false,
            settings_detail: false,
            nav_dir: 0,
            volume_pill: kv("ses_stili").as_deref() == Some("hap"),
            gfx: gfx::Gfx::default(),
            autoplay: None,
            requested_meta: HashSet::new(),
            requested_art: HashSet::new(),
            requested_pages: HashSet::new(),
            images: HashMap::new(),
            images_swept: 0.0,
            forget_images: false,
            seek_drag: None,
            albums_cache: None,
            artist_tracks_cache: Default::default(),
            rediscover_cache: None,
            stats_cache: None,
            shot: std::env::var_os("SOUNDIFY_SHOT").map(|p| (p.into(), std::time::Instant::now())),
            demo_play: std::env::var_os("SOUNDIFY_DEMO_PLAY").is_some(),
            shot_mode: std::env::var_os("SOUNDIFY_SHOT").is_some(),
            settings_anchor: None,
            settings_cat: "hesaplar",
            settings_query: String::new(),
            quitting: false,
            open_created: false,
            now_tab: match std::env::var("SOUNDIFY_ROUTE").as_deref() {
                Ok("sozler") => 1,
                Ok("kunye") => 3,
                _ => 0,
            },
            // Yeni sürümle ilk açılış: o sürümde gelenler gösterilir (yeni kurulumda değil).
            whats_new: {
                let (w, store) = if std::env::var_os("SOUNDIFY_SHOT").is_some() { (None, None) } else { whats_new::WhatsNew::on_start(kv("yenilikler_gorulen"), kv("kurulum").as_deref() == Some("tamam")) };
                if let Some(v) = store {
                    let _ = engine.db.set("yenilikler_gorulen", &v);
                }
                w
            },
            lsync: Default::default(),
            tip_lyric_tap: kv("ipucu_soz_esle").is_none(),
            tap_guard: Default::default(),
            autoscroll: Default::default(),
            find_focus: false,
            filter_play: false,
            was_focused: true,
            lv: {
                if let Some(v) = kv("atlama_adimi").and_then(|v| v.parse::<u64>().ok()) {
                    SEEK_STEP_MS.store(v.clamp(1_000, 60_000), std::sync::atomic::Ordering::Relaxed);
                }
                pages::lyrics::LyricsView::new(kv("soz_boyutu").and_then(|v| v.parse().ok()).unwrap_or(1))
            },
            find: String::new(),
            find_edit_at: None,
            find_sent: String::new(),
            podcast_query: String::new(),
            podcast_edit_at: None,
            sound: kv("ses_isleme").and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default(),
            // Yeni kurulum (giriş yapılmamış) ya da SOUNDIFY_KURULUM=1 (geliştirme): kurulum ekranı.
            setup: {
                let st = engine.state.lock().unwrap();
                // SOUNDIFY_KURULUM=yok: hiç gösterme (CI ekran görüntüleri, hesapsız).
                let env = std::env::var("SOUNDIFY_KURULUM").ok();
                let skip = env.as_deref() == Some("yok");
                let forced = env.filter(|_| !skip).map(|v| v.parse::<usize>().unwrap_or(0));
                (!skip && (pages::setup::needed(kv("kurulum").as_deref() == Some("tamam"), &st.spotify, &st.soundcloud) || forced.is_some())).then(|| pages::setup::Setup::at(forced.unwrap_or(0)))
            },
            close_to_background: kv("kapatinca").map_or(cfg!(target_os = "macos"), |v| v == "arka"),
            #[cfg(windows)]
            tray: None,
            #[cfg(target_os = "macos")]
            menubar: None,
            #[cfg(target_os = "macos")]
            double_click: macos::double_click_action(),
            engine,
        };
        // Kayıtlı ekolayzer/ses işleme ayarlarını çıkışa uygula.
        if let Some(a) = &app.audio {
            a.output.dsp.apply(&app.sound);
        }
        // Kapak önbelleği sınırı (MB): açılışta arka planda uygulanır.
        let limit = kv("onbellek_siniri").and_then(|v| v.parse::<u64>().ok()).unwrap_or(500);
        app._rt.spawn_blocking(move || images::prune_cache(limit * 1_048_576));
        // Arayüz ölçeği (⌘+ / ⌘−); egui'nin kendi kısayolu kapalı, menüden ve buradan yönetilir.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        // Geliştirme: SOUNDIFY_OLCEK=1.25 ölçeği zorlar (yerleşim denetimi).
        ds::set_smooth(app.mem.effects());
        ds::set_max_fps(ds::fps_from_kv(kv("kare_hizi").as_deref()));
        if let Some(v) = kv("ses_adimi").and_then(|v| v.parse::<u8>().ok()) {
            VOLUME_STEP.store(v.clamp(1, 50), std::sync::atomic::Ordering::Relaxed);
        }
        ds::set_game_mode(ds::GameMode::from_kv(kv("oyun_kipi").as_deref()));
        ds::set_game_list(&kv("oyun_listesi").unwrap_or_default());
        #[cfg(windows)]
        win::spawn_memory_guard();
        if let Some(z) = std::env::var("SOUNDIFY_OLCEK").ok().or_else(|| kv("arayuz_olcegi")).and_then(|v| v.parse::<f32>().ok()) {
            ctx.set_zoom_factor(z.clamp(0.8, 1.5));
        }
        // Kayıtlı çıkış aygıtı: takılıysa ilk karede ona geçilir, değilse bağlanınca (bkz. follow_output).
        if let Some(audio) = &mut app.audio {
            audio.preferred = kv("cikis_aygiti").filter(|d| !d.is_empty());
        }
        app.engine.send(Cmd::LoadList(ListId::Recent));
        app.engine.send(Cmd::LoadList(ListId::Top));
        app.engine.send(Cmd::LoadList(ListId::LikedAll));
        app.go(start);
        // Geliştirme: SOUNDIFY_IMPORT=<klasör ya da dosya> açılışta Spotify geçmişini içe aktarır
        // (bırakma ile aynı yol; sürükle-bırak denenemeyen ekran görüntüsü kipinde).
        if let Some(p) = std::env::var_os("SOUNDIFY_IMPORT") {
            let files = crate::history::files_in(std::path::Path::new(&p));
            let rows: Vec<crate::history::HistoryRow> = files.iter().filter_map(|f| std::fs::read_to_string(f).ok()).flat_map(|t| crate::history::parse(&t)).collect();
            let n = app.engine.db.import_history(&rows).unwrap_or(0);
            log::info!("içe aktarıldı: {n} / {}", rows.len());
        }
        // Geliştirme: SOUNDIFY_MINI=1 mini oynatıcıyla açılır.
        if std::env::var_os("SOUNDIFY_MINI").is_some() {
            app.toggle_mini(ctx);
        }
        // Geliştirme: SOUNDIFY_TOAST=1 açılışta örnek bildirimler gösterir (görünüm denemesi).
        if std::env::var_os("SOUNDIFY_TOAST").is_some() {
            let mut st = app.engine.state.lock().unwrap();
            st.notify(ToastKind::Success, "Kuyruğa eklendi");
            st.notify_action(ToastKind::Info, "“Stunna” beğenilerden çıkarıldı", "Geri al", crate::engine::ToastAction::Open(ListId::LikedAll));
        }
        // Geliştirme: SOUNDIFY_DIALOG=playlist açılışta yeni playlist diyaloğunu açar.
        if std::env::var("SOUNDIFY_DIALOG").as_deref() == Ok("playlist") {
            app.dialog = Some(kit::dialog::Dialog::new_playlist(app.new_local_name(), Vec::new()));
        }
        if let Some(q) = start_search {
            app.search = q;
            app.run_search(false);
        }
        app
    }

    /// Bir sayfaya git; gerekli veriyi iste.
    pub(crate) fn go(&mut self, r: Route) {
        self.prepare(&r);
        if r != self.nav.cur {
            self.reset_page_state();
            self.nav_dir = 1;
        }
        self.nav.go(r);
    }

    pub(crate) fn back(&mut self) {
        if self.nav.back() {
            self.reset_page_state();
            self.nav_dir = -1;
            let r = self.nav.cur.clone();
            self.prepare(&r);
        }
    }

    pub(crate) fn forward(&mut self) {
        if self.nav.forward() {
            self.reset_page_state();
            let r = self.nav.cur.clone();
            self.prepare(&r);
        }
    }

    fn reset_page_state(&mut self) {
        self.artist_tracks_cache.get_mut().take();
        self.filter.clear();
        self.filter_play = false;
        self.sort = None;
        self.sort_loaded = None;
        self.row_drag = None;
        // Arayüz saati yalnız kare içinde okunabiliyor: bir sonraki karede kaydedilir.
        self.route_changed_at = f64::INFINITY;
    }

    /// Sayfanın verisini iste (liste, sanatçı, albüm, göz at).
    fn prepare(&mut self, r: &Route) {
        match r {
            Route::List(id) => self.ensure_list(id),
            Route::Home => {
                self.engine.send(Cmd::LoadList(ListId::Recent));
                self.engine.send(Cmd::LoadList(ListId::Top));
            }
            Route::Profile => {
                self.engine.send(Cmd::LoadList(ListId::Top));
                self.engine.send(Cmd::LoadMe(pages::profile::RANGES[0].0.to_string()));
            }
            Route::Stats => self.stats_cache = None,
            Route::Albums | Route::Artists | Route::Radio => self.ensure_list(&ListId::LikedAll),
            Route::Browse | Route::Search => self.engine.send(Cmd::LoadBrowse),
            Route::Category(uri) => self.engine.send(Cmd::LoadBrowsePage(uri.clone())),
            Route::Artist(key) => {
                if !key.starts_with("ad:") && self.requested_pages.insert(key.clone()) {
                    self.engine.send(Cmd::LoadArtist(key.clone()));
                }
            }
            Route::Album(key) => self.request_album(key),
            Route::Discography(key) => {
                if self.requested_pages.insert(key.clone()) {
                    self.engine.send(Cmd::LoadArtist(key.clone()));
                }
                self.engine.send(Cmd::LoadDiscography(key.clone()));
            }
            _ => {}
        }
    }

    /// Albüm sayfası anahtarına göre servisten iste: "spotify:album:…" doğrudan, "parca:…" ve
    /// kütüphane anahtarı albümdeki bir Spotify parçasından çözülür.
    pub(crate) fn request_album(&mut self, key: &str) {
        if !self.requested_pages.insert(key.to_string()) {
            return;
        }
        let track = if key.starts_with("spotify:album:") {
            None
        } else if let Some(t) = key.strip_prefix("parca:") {
            Some(t.to_string())
        } else {
            self.albums().iter().find(|a| a.key == key).and_then(|a| a.iter().find(|t| t.source == Source::Spotify).map(|t| t.id.clone()))
        };
        if key.starts_with("spotify:album:") || track.is_some() {
            self.engine.send(Cmd::LoadAlbum { key: key.to_string(), track });
        }
    }

    /// Hata sonrası "Tekrar dene".
    pub(crate) fn retry_page(&mut self, key: &str) {
        self.engine.send(Cmd::RetryPage(key.to_string()));
    }

    pub(crate) fn ensure_list(&self, id: &ListId) {
        let needs = {
            let st = self.engine.state.lock().unwrap();
            // Yerel listeler her açılışta tazelenir (geçmiş ve karışık listeler sık değişir).
            let local = matches!(id, ListId::Local(_) | ListId::Recent | ListId::Top);
            !matches!(id, ListId::Search | ListId::Radio | ListId::Station) && (local || st.lists.get(id).is_none_or(|l| l.tracks.is_empty() && !l.loading))
        };
        if needs {
            self.engine.send(Cmd::LoadList(id.clone()));
        }
    }

    /// Görünür olup meta verisi eksik Spotify satırlarını iste (aynı parçayı iki kez istemeden).
    pub(crate) fn request_meta(&mut self, ids: Vec<String>) {
        let ids: Vec<String> = ids.into_iter().filter(|id| self.requested_meta.insert(id.clone())).collect();
        if !ids.is_empty() {
            self.engine.send(Cmd::NeedMeta(ids));
        }
    }

    /// Ekranda "…" olarak duran (meta verisi gelmemiş) Spotify parçalarını iste.
    pub(crate) fn want_meta<'a>(&mut self, tracks: impl IntoIterator<Item = &'a Track>) {
        let ids = tracks.into_iter().filter(|t| t.source == Source::Spotify && !t.is_loaded()).map(|t| t.id.clone()).collect();
        self.request_meta(ids);
    }

    /// Kapağı olmayan playlist görününce mozaik iste.
    pub(crate) fn request_art(&mut self, id: &str) {
        if self.requested_art.insert(id.to_string()) {
            self.engine.send(Cmd::NeedPlaylistArt(id.to_string()));
        }
    }

    /// Yeni playlist için boş bir ad ("Playlist'im N"; var olanlarla çakışmaz).
    pub(crate) fn new_local_name(&self) -> String {
        let taken: HashSet<String> = self.locals().into_iter().map(|p| p.name).collect();
        (1..).map(|n| t!("uygulama.yeni_liste_adi", n = n)).find(|n| !taken.contains(n)).unwrap()
    }

    /// Kutudaki metni ara. `commit`: kullanıcı Enter'a bastı ya da sonuca tıkladı (geçmişe yaz).
    pub(crate) fn run_search(&mut self, commit: bool) {
        let q = self.search.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.search_edit_at = None;
        if q != self.last_search {
            self.last_search = q.clone();
            self.engine.send(Cmd::Search(q.clone()));
        }
        if self.nav.cur != Route::Search {
            self.go(Route::Search);
        }
        if commit {
            self.search_history.retain(|h| !h.eq_ignore_ascii_case(&q));
            self.search_history.insert(0, q);
            self.search_history.truncate(10);
            self.save_search_history();
        }
    }

    pub(crate) fn save_search_history(&self) {
        if let Ok(j) = serde_json::to_string(&self.search_history) {
            let _ = self.engine.db.set("arama_gecmisi", &j);
        }
    }

    /// Çıkış aygıtını seç (None = sistemle aynı: macOS'ta AirPods ya da hoparlör seçilince onu izler).
    pub(crate) fn set_output_device(&mut self, name: Option<String>) {
        let Some(audio) = &mut self.audio else { return };
        audio.preferred = name.clone();
        let _ = self.engine.db.set("cikis_aygiti", name.as_deref().unwrap_or(""));
        let label = name.clone().or_else(crate::audio::default_output).unwrap_or_else(|| t!("uygulama.varsayilan_aygit").into());
        self.switch_output(name, Some(t!("uygulama.ses_cikisi", ad = label)));
    }

    /// Akışı aygıtta yeniden aç ve ana mikseri ona bağla (çalan ses kesilmeden taşınır).
    fn switch_output(&mut self, name: Option<String>, toast: Option<String>) {
        let Some(audio) = &mut self.audio else { return };
        match crate::audio::open_stream(name.as_deref()) {
            Ok(stream) => {
                audio.output.attach(stream.mixer());
                audio.stream = stream;
                audio.opened_on = if name.is_some() { name.clone() } else { crate::audio::default_output() };
                audio.device = name;
                if let Some(t) = toast {
                    self.engine.notify_keyed(ToastKind::Success, "cikis", t);
                }
                // Aygıta göre ekolayzer: yeni çıkışın kayıtlı ayarı (yoksa olduğu gibi).
                if let Some(dev) = self.eq_device()
                    && let Some(saved) = self.engine.db.get(&format!("ses_isleme:aygit:{dev}")).ok().flatten().and_then(|j| serde_json::from_str::<crate::dsp::Settings>(&j).ok())
                    && saved != self.sound
                {
                    log::info!("ekolayzer: {dev} aygıtının ayarı");
                    self.set_sound(saved);
                }
            }
            Err(e) => self.engine.notify_keyed(ToastKind::Error, "cikis", t!("uygulama.aygit_acilamadi", hata = e)),
        }
    }

    /// Aygıt değişimlerini izle (arka plan yoklaması yeni sürüm verdiyse, kare başına bir kilit):
    /// "sistemle aynı" seçiliyken sistem çıkışı değişince (AirPods bağlandı) ona geç; seçili aygıt
    /// ayrılınca varsayılana düş, yeniden bağlanınca ona dön.
    fn follow_output(&mut self) {
        // Motor çıkış akışının öldüğünü gördü (aygıt kare çekmiyor): aynı aygıtta yeniden aç.
        if self.audio.is_some() && std::mem::take(&mut self.engine.state.lock().unwrap().output_lost) {
            let dev = self.audio.as_ref().and_then(|a| a.device.clone());
            log::warn!("ses çıkışı yeniden açılıyor ({})", dev.as_deref().unwrap_or("varsayılan"));
            self.switch_output(dev, None);
        }
        let Some(audio) = &mut self.audio else { return };
        let d = {
            let d = audio.devices.lock().unwrap();
            if d.rev == audio.seen_rev {
                return;
            }
            d.clone()
        };
        let first = audio.seen_rev == 0;
        audio.seen_rev = d.rev;
        let default = d.default.clone().unwrap_or_else(|| t!("uygulama.varsayilan_aygit").into());
        let want = audio.preferred.clone().filter(|p| d.list.contains(p));
        let (target, toast) = match (&want, &audio.device) {
            (Some(p), cur) if cur.as_ref() != Some(p) => (Some(p.clone()), t!("uygulama.aygit_baglandi", ad = p)),
            (None, Some(cur)) => (None, t!("uygulama.aygit_ayrildi", ad = cur, varsayilan = default)),
            (None, None) if d.default.is_some() && d.default != audio.opened_on => (None, t!("uygulama.ses_cikisi", ad = default)),
            _ => return,
        };
        log::info!("ses çıkışı değişiyor: {:?} → {:?}", audio.device, target.as_deref().unwrap_or(&default));
        self.switch_output(target, (!first).then_some(toast));
    }

    /// Mat cam şu an etkin mi: ayar açık, GPU efekti çalışıyor.
    pub(crate) fn glass_on(&self) -> bool {
        self.player_glass && !self.gfx.glass_failed()
    }

    pub(crate) fn set_mem_profile(&mut self, ctx: &egui::Context, p: mem::MemProfile) {
        self.mem = p;
        ds::set_smooth(p.effects());
        let _ = self.engine.db.set("bellek_profili", p.key());
        // Plak dokusu profile göre (1024/2048) yüklenir: yeni profilde yeniden çözülsün.
        self.vinyl.release();
        // Daha sıkı profile geçilince fazlası hemen bırakılsın.
        self.trim_memory(ctx);
    }

    /// Ekranda olmayan görselleri ve sayfa önbelleklerini boşalt, belleği sisteme geri ver.
    pub(crate) fn trim_memory(&mut self, ctx: &egui::Context) {
        self.evict_hidden(ctx);
        // Açık olan sanatçı/albüm sayfası boşaltılmaz: Windows'ta bekçi 5 sn'de bir buraya
        // geliyor, bakılan sanatçının diskografisi siliniyor ve bir daha istenmiyordu.
        let keep: Vec<String> = match &self.nav.cur {
            Route::Artist(k) | Route::Album(k) | Route::Discography(k) => vec![k.clone()],
            _ => Vec::new(),
        };
        self.requested_pages.retain(|k| keep.contains(k));
        self.engine.send(Cmd::TrimCaches(keep));
        mem::release();
    }

    /// Beş saniyede bir: ayak izi profilin hedefini aşarsa boşalt. Pencere küçültülünce de
    /// (görünmeyen kapaklar bellekte durmasın).
    fn memory_watch(&mut self, ctx: &egui::Context) {
        let (t, busy) = ctx.input(|i| (i.time, !i.events.is_empty() || i.pointer.any_down() || i.pointer.is_moving() || i.smooth_scroll_delta != egui::Vec2::ZERO));
        if busy {
            self.last_input = t;
        }
        if t - self.mem_checked < 5.0 {
            return;
        }
        self.mem_checked = t;
        // Kanıt: beş dakikada bir ayak izi günlüğe (Windows'ta Görev Yöneticisi'nin "Bellek" sütunuyla
        // aynı ölçü; oyun sırasında log'dan bakılır).
        if t - self.mem_logged > frame::report_every() {
            self.mem_logged = t;
            if let Some(fp) = crate::memory_footprint() {
                // Dökümün nereye gittiğini ayırmak için: GPU dokuları (Windows'ta ekran sürücüsü
                // çoğunun bir kopyasını süreç belleğinde tutar) ve bellekteki görsel sayısı.
                let tex: usize = ctx.tex_manager().read().allocated().map(|(_, m)| m.bytes_used()).sum();
                log::info!("bellek: {} MB (profil {}, pencere durumu {}, dokular {} MB, görsel {}) {}", fp >> 20, self.mem.key(), ds::background(), tex >> 20, self.images.len(), crate::memory_detail());
            }
        }
        if t - self.cache_pruned > 60.0 {
            self.cache_pruned = t;
            let limit = self.engine.db.get("onbellek_siniri").ok().flatten().and_then(|v| v.parse::<u64>().ok()).unwrap_or(500);
            self._rt.spawn_blocking(move || images::prune_cache(limit * 1_048_576));
        }
        // Küçültülmüş, tamamen örtülmüş, bildirim alanına gizlenmiş ya da (Windows) tam ekran oyunun
        // altında kalan pencere: ekranda hiçbir şey yok. Windows örtülmeyi bildirmediği için oyunun
        // altındaki pencere önceden "görünür" sayılıp kapakları tutuyordu.
        let hidden = ctx.input(|i| i.viewport().minimized.unwrap_or(false) || i.viewport().occluded.unwrap_or(false)) || ds::background() >= 2 || self.window_hidden;
        if hidden {
            // Yeni gizlendi: beklemeden boşalt (oyun açılırken RAM'i hemen ona bırak).
            let fresh = self.hidden_since.is_none();
            let since = *self.hidden_since.get_or_insert(t);
            if !self.images.is_empty() {
                self.images.clear();
                ctx.forget_all_images();
                self.trim_memory(ctx);
            }
            // Gizli kaldıkça (ses çözme, ağ) biriken sayfalar da RAM'den çekilir: ilk dakika 10 sn'de
            // bir, sonra 20 sn'de bir. Ekranda bir şey yok (Windows'ta arayüz de çizilmiyor, bkz.
            // `ui`), sonraki karelerin sayfa hatası kimseye görünmez.
            let every = if t - since < 60.0 { 10.0 } else { 20.0 };
            if fresh || t - self.ws_trimmed > every {
                self.ws_trimmed = t;
                mem::release();
                crate::compact_heap();
                crate::trim_working_set();
            }
            return;
        }
        self.hidden_since = None;
        // macOS/Linux, pencere arkada: 30 sn sonra görünmeyen görseller bırakılır, boş sayfalar
        // sisteme döner (çalışma kümesi boşaltma yalnız Windows'ta var).
        if !cfg!(windows) && ds::background() == 1 {
            let since = *self.unfocused_since.get_or_insert(t);
            if t - since > 30.0 && t - self.ws_trimmed > 60.0 {
                self.ws_trimmed = t;
                self.evict_hidden(ctx);
                mem::release();
            }
        }
        // Windows: pencere görünür ama başka bir uygulama önde (pencereli oyun, tarayıcı): 20 sn
        // sonra görünmeyen görseller bırakılır ve çalışma kümesi 30 sn'de bir boşaltılır. Arkadaki
        // pencere saniyede birkaç kare çizer; yalnız o karelerin dokunduğu sayfalar geri gelir.
        if cfg!(windows) && ds::background() == 1 {
            let since = *self.unfocused_since.get_or_insert(t);
            // Başka ekranda oyun açıkken daha sık: oyun RAM'i ister, Soundify'ın yalnız birkaç karesi var.
            let (wait, every) = if ds::game_elsewhere() { (5.0, 12.0) } else { (20.0, 30.0) };
            if t - since > wait && t - self.ws_trimmed > every {
                self.ws_trimmed = t;
                self.evict_hidden(ctx);
                mem::release();
                crate::compact_heap();
                crate::trim_working_set();
            }
            return;
        }
        if ds::background() == 0 {
            self.unfocused_since = None;
        }
        let Some(fp) = crate::memory_footprint() else { return };
        if std::mem::take(&mut self.mem_trimmed) {
            self.mem_floor = fp;
        }
        // Windows'ta hedef düşük (bkz. `budget_mb`), eşik payı da küçük.
        let slack: u64 = if cfg!(windows) { 8 << 20 } else { 24 << 20 };
        // Windows'ta en çok 30 sn'de bir (hedef düşük; sürekli boşaltma sayfa önbelleklerini her
        // seferinde yeniden çektirir).
        let rested = !cfg!(windows) || t - self.ws_trimmed > 30.0;
        if rested && fp > self.mem.budget_mb() << 20 && fp > self.mem_floor + slack {
            log::debug!("bellek: {} MB, görünmeyen görseller ve önbellekler boşaltılıyor", fp >> 20);
            self.trim_memory(ctx);
            self.mem_trimmed = true;
        }
        // Windows, öndeyken: hedef aşılınca çalışma kümesi de boşaltılır (Görev Yöneticisi'nin
        // gösterdiği yalnız gerçekten kullanılan kalır), en çok 30 sn'de bir ve yalnız kullanıcı
        // 3 sn'dir dokunmuyorsa. Boşaltmadan sonra ekrandaki sayfalar ilk karelerde geri yüklenir;
        // kaydırırken ya da tıklarken olursa takılma hissedilir, dururken fark edilmez.
        if cfg!(windows) && rested && fp > self.mem.budget_mb() << 20 && t - self.last_input > 3.0 {
            self.ws_trimmed = t;
            crate::trim_working_set();
            self.mem_trimmed = true;
        }
    }

    /// Son iki saniyede çizilmeyen görselleri bırak (ekrandakiler kalır, titreme olmaz).
    fn evict_hidden(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let old: Vec<String> = self.images.iter().filter(|(_, u)| now - u.seen > 2.0).map(|(k, _)| k.clone()).collect();
        for u in old {
            self.images.remove(&u);
            ctx.forget_image(&u);
        }
    }

    pub(crate) fn set_player_glass(&mut self, on: bool) {
        self.player_glass = on;
        let _ = self.engine.db.set("oynatici_zemin", if on { "cam" } else { "duz" });
    }

    pub(crate) fn set_lang_pref(&mut self, pref: &str) {
        self.lang_pref = pref.to_string();
        let _ = self.engine.db.set("dil", pref);
        crate::i18n::set_lang(if pref == "sistem" { crate::i18n::system_lang() } else { pref });
    }

    pub(crate) fn set_theme_pref(&mut self, ctx: &egui::Context, pref: ThemePref) {
        let _ = self.engine.db.set("tema", pref.key());
        self.theme_pref = pref;
        self.follow_theme(ctx);
    }

    pub(crate) fn set_accent_pref(&mut self, ctx: &egui::Context, pref: theme::AccentPref) {
        let _ = self.engine.db.set("vurgu", &pref.key());
        self.accent_pref = pref;
        self.follow_theme(ctx);
    }

    pub(crate) fn set_density_pref(&mut self, ctx: &egui::Context, d: Option<theme::Density>) {
        let key = match d {
            None => "",
            Some(theme::Density::Comfortable) => "rahat",
            Some(theme::Density::Compact) => "sik",
        };
        let _ = self.engine.db.set("yogunluk", key);
        self.density_pref = d;
        self.follow_theme(ctx);
    }

    /// Eklenti açıldı/kapandı: arayüz tarafındakiler hemen.
    pub(crate) fn on_extension_toggled(&mut self, ctx: &egui::Context, id: &str, on: bool) {
        match id {
            crate::ext::LYRICS_WINDOW => self.lyric_window.open = on,
            crate::ext::HOTKEYS => self.hotkeys = if on { hotkeys::Hotkeys::start(ctx) } else { None },
            crate::ext::PALETTE if !on => self.palette = None,
            _ => {}
        }
    }

    /// Eklentilere çalanın özeti (değişince arka plana olay gider; bkz. `ext::Hub::update`).
    fn ext_tick(&mut self, ctx: &egui::Context) {
        let n = self.now();
        let private = self.engine.state.lock().unwrap().private_session;
        let track = n.track.as_ref().map(|t| crate::ext::TrackInfo {
            key: t.like_key(),
            title: t.title.clone(),
            artist: t.artist.clone(),
            album: t.album.clone(),
            art: n.art.clone().or_else(|| t.artwork.clone()).filter(|u| u.starts_with("http")),
            url: t.id.strip_prefix("spotify:track:").map(|id| format!("https://open.spotify.com/track/{id}")),
            source: match t.source {
                crate::model::Source::Spotify => "spotify",
                crate::model::Source::SoundCloud => "soundcloud",
                crate::model::Source::Local => "yerel",
            },
            duration_ms: n.dur.max(t.duration_ms),
        });
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true) && !self.window_hidden;
        self.ext.update(crate::ext::Snapshot { track, playing: n.playing, pos_ms: n.pos, private, focused });
    }

    /// Kullanıcı tema klasörü değiştiyse temaları yeniden yükle (iki saniyede bir bakılır).
    fn watch_user_themes(&mut self, ctx: &egui::Context) {
        let t = ctx.input(|i| i.time);
        if t - self.theme_checked < 2.0 {
            return;
        }
        self.theme_checked = t;
        let stamp = theme::dir_stamp(&theme::user_dir());
        if stamp != self.theme_stamp {
            self.theme_stamp = stamp;
            self.reload_themes();
            // Düzenlenen tema hemen görünsün (aynı kimlik, yeni renkler).
            self.theme_shown.clear();
        }
    }

    pub(crate) fn reload_themes(&mut self) {
        let mut themes = theme::builtins();
        themes.extend(theme::load_user(&theme::user_dir()));
        self.themes = themes;
    }

    /// Seçilen (ya da sistemin) temasına geç; değişmediyse bir şey yapmaz (her karede çağrılır:
    /// "sistemle aynı" seçiliyken işletim sistemi teması değişince, vurgu kapaktan geliyorsa
    /// parça değişince de güncellenir).
    fn follow_theme(&mut self, ctx: &egui::Context) {
        let chill_cover = self.accent_pref == theme::AccentPref::Theme && chill::prefs::get().accent == chill::prefs::Accent::Cover;
        let cover = if self.accent_pref == theme::AccentPref::Cover || chill_cover { self.now().art.as_deref().and_then(images::cover_color) } else { None };
        let t = self.theme_pref.resolve(ctx, &self.themes);
        let (p, l) = theme_parts(t, self.accent_pref, self.density_pref, cover);
        let changed_theme = t.id != self.theme_shown;
        if changed_theme || ds::palette() != p || ds::look() != l {
            // Ani geçiş yerine eski zeminden yumuşak geçiş (bkz. `theme_fade_overlay`); vurgunun
            // kapakla değişmesi solmasız.
            if changed_theme && !self.theme_shown.is_empty() && !ds::reduced(ctx) && !self.shot_mode {
                self.theme_fade = Some((ctx.input(|i| i.time), ds::bg()));
            }
            self.theme_shown = t.id.clone();
            ds::set_palette(p);
            ds::set_look(l);
            ds::apply(ctx);
            crate::ui::ds::tick(ctx);
        }
    }

    /// Tema değişince eski zemin rengi bütün pencerenin üstünde 0,3 sn'de söner.
    fn theme_fade_overlay(&mut self, ctx: &egui::Context) {
        let Some((at, from)) = self.theme_fade else { return };
        let k = ((ctx.input(|i| i.time) - at) / 0.3) as f32;
        if k >= 1.0 {
            self.theme_fade = None;
            return;
        }
        let a = 1.0 - k * k * (3.0 - 2.0 * k);
        ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::NULL.with("tema-gecisi"))).rect_filled(ctx.content_rect(), 0.0, from.gamma_multiply(a));
        crate::ui::ds::tick(ctx);
    }

    pub(crate) fn set_reduce_motion(&mut self, ctx: &egui::Context, on: bool) {
        self.reduce_motion = on;
        ds::set_reduced(ctx, on);
        let _ = self.engine.db.set("hareketi_azalt", if on { "1" } else { "0" });
    }

    /// Klavye kısayolları (metin kutusu odaktayken yalnız ⌘'li olanlar).
    /// Yazmayı bırakınca ara (Enter beklemeden).
    fn search_tick(&mut self, ctx: &egui::Context) {
        let Some(at) = self.search_edit_at else { return };
        let t = ctx.input(|i| i.time);
        if t - at >= SEARCH_DEBOUNCE {
            if self.search.trim().is_empty() {
                self.search_edit_at = None;
                self.last_search.clear();
            } else {
                self.run_search(false);
            }
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(SEARCH_DEBOUNCE - (t - at)));
        }
    }

    fn demo_hook(&mut self) {
        if !self.demo_play {
            return;
        }
        // SOUNDIFY_DEMO_PLAY=uzak: telefonda çalıyormuş gibi (Connect yansıtma görünümü; ekran görüntüsü).
        if std::env::var("SOUNDIFY_DEMO_PLAY").is_ok_and(|v| v == "uzak") {
            // Gerçek hesap durumu (Connect kaydı ve ilk liste) geldikten sonra; yoksa onu ezer.
            static READY: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            let (track, ready) = {
                let st = self.engine.state.lock().unwrap();
                (st.lists.get(&ListId::Liked(Source::Spotify)).and_then(|l| l.tracks.iter().find(|t| t.is_loaded()).cloned()), st.connect.ready)
            };
            let settled = ready && READY.get_or_init(std::time::Instant::now).elapsed().as_secs() >= 3;
            if let Some(t) = track.filter(|_| settled) {
                self.demo_play = false;
                let phone = crate::connect::DeviceInfo { id: "demo-telefon".into(), name: "Sarp'ın iPhone'u".into(), kind: crate::connect::Kind::Phone, volume: 0.6 };
                let tv = crate::connect::DeviceInfo { id: "demo-tv".into(), name: "Salon TV".into(), kind: crate::connect::Kind::Tv, volume: 0.3 };
                self.engine.inject_cluster(crate::connect::Cluster { devices: vec![phone, tv], active: Some("demo-telefon".into()), playing: true, position_ms: 42_000, track: Some(t), ..Default::default() });
            }
            return;
        }
        // SOUNDIFY_DEMO_PLAY=spotify: Spotify beğenileri, Connect cihazı kaydolunca (Connect yolu).
        let spotify = std::env::var("SOUNDIFY_DEMO_PLAY").is_ok_and(|v| v == "spotify");
        let sc = std::env::var("SOUNDIFY_DEMO_PLAY").is_ok_and(|v| v == "sc");
        let local = std::env::var("SOUNDIFY_DEMO_PLAY").is_ok_and(|v| v == "yerel");
        let list = if spotify {
            ListId::Liked(Source::Spotify)
        } else if sc {
            ListId::Liked(Source::SoundCloud)
        } else if local {
            ListId::LocalFiles
        } else {
            ListId::LikedAll
        };
        // SOUNDIFY_DEMO_PARCA=<ad>: listeden bu adlı parça (tanıtım kaydı hep aynı şarkıyla başlasın;
        // liste ağdan tazelenince sırası değişebiliyor). Bulunana kadar beklenir.
        let want = std::env::var("SOUNDIFY_DEMO_PARCA").ok();
        let (ready, at) = {
            let st = self.engine.state.lock().unwrap();
            let l = st.lists.get(&list);
            let at = match &want {
                Some(w) => l.and_then(|l| l.tracks.iter().position(|t| t.title.eq_ignore_ascii_case(w))),
                None => Some(0),
            };
            (l.is_some_and(|l| !l.tracks.is_empty()) && (!spotify || st.connect.ready) && at.is_some(), at.unwrap_or(0))
        };
        if ready {
            self.demo_play = false;
            // Ekran görüntüsü denemelerinde ses çıkmasın: sessizde çal.
            if std::env::var_os("SOUNDIFY_DEMO_SESSIZ").is_none() {
                self.engine.send(Cmd::SetMute(true));
            } else {
                self.engine.send(Cmd::SetMute(false));
            }
            self.engine.send(Cmd::PlayFrom(list, at));
        }
    }

    fn screenshot_hook(&mut self, ctx: &egui::Context) {
        // Geliştirme: SOUNDIFY_KAPAN=<sn> o kadar sonra uygulamadan düzgün çıkar (kapanış işleri,
        // Connect cihazının hesaptan silinmesi dahil; otomatik denemeler için).
        if let Some(secs) = std::env::var("SOUNDIFY_KAPAN").ok().and_then(|s| s.parse::<f64>().ok()) {
            if ctx.input(|i| i.time) >= secs && !self.quitting {
                self.act(ctx, crate::ui::actions::Action::Quit);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
        }
        // Geliştirme: SOUNDIFY_GIZLE=<sn> o anda pencereyi gizler (arka plan belleğini ölçmek için).
        if let Some(at) = std::env::var("SOUNDIFY_GIZLE").ok().and_then(|s| s.parse::<f64>().ok())
            && ctx.input(|i| i.time) >= at
            && !self.hidden_once
        {
            self.hidden_once = true;
            self.act(ctx, actions::Action::HideWindow);
        }
        // Geliştirme: SOUNDIFY_TEMA_GECIS=<sn> o anda açık temaya geçer (geçiş hatalarını görmek için).
        if let Some(at) = std::env::var("SOUNDIFY_TEMA_GECIS").ok().and_then(|s| s.parse::<f64>().ok())
            && ctx.input(|i| i.time) >= at
            && self.theme_pref != ThemePref::Light
        {
            self.set_theme_pref(ctx, ThemePref::Light);
        }
        self.demo_script(ctx);
        demo_record(ctx);
        let wait = std::env::var("SOUNDIFY_SHOT_WAIT").ok().and_then(|s| s.parse().ok()).unwrap_or(8);
        if let Some((path, at)) = &self.shot {
            if at.elapsed().as_secs() >= wait {
                let path = path.clone();
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                    let raw: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                    if let Some(buf) = image::RgbaImage::from_raw(img.width() as u32, img.height() as u32, raw) {
                        let _ = buf.save(&path);
                    }
                })));
                self.shot = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
        }
    }
}

impl App {
    /// Klasör seçiciyle yerel müzik klasörü ekle (Yerel dosyalar sayfasından).
    pub(crate) fn pick_local_folder(&mut self) {
        if cfg!(test) {
            return;
        }
        if let Some(dir) = crate::dialogs::pick_folder(t!("yerel.klasor_ekle")) {
            self.add_local_dirs(vec![dir]);
        }
    }

    /// Klasörleri yerel müzik klasörlerine ekle (zaten olanlar ya da bir eklenmiş klasörün
    /// içindekiler atlanır), taramayı başlat ve Yerel dosyalar'a git.
    pub(crate) fn add_local_dirs(&mut self, dirs: Vec<std::path::PathBuf>) {
        let mut list: Vec<String> = self.engine.db.get("yerel_klasorler").ok().flatten().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
        let mut added = 0;
        for d in dirs {
            let inside = list.iter().any(|have| d.starts_with(have));
            let s = d.to_string_lossy().into_owned();
            if !inside && !list.contains(&s) {
                list.push(s);
                added += 1;
            }
        }
        let _ = self.engine.db.set("yerel_klasorler", &serde_json::to_string(&list).unwrap_or_default());
        self.engine.send(Cmd::ScanLocal);
        if added > 0 {
            self.engine.notify(ToastKind::Success, t!("yerel.eklendi", n = added));
        }
        self.go(Route::List(ListId::LocalFiles));
    }

    /// Pencereye bırakılan müzik: klasörler doğrudan, müzik dosyaları bulundukları klasörle
    /// eklenir. Sürüklerken pencerede "bırak" katmanı görünür.
    fn dropped_music(&mut self, ctx: &egui::Context) {
        if ds::TOUCH {
            return;
        }
        let (hovering, dropped) = ctx.input(|i| (!i.raw.hovered_files.is_empty(), i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect::<Vec<_>>()));
        let k = ctx.animate_bool_with_time(egui::Id::NULL.with("muzik-birak"), hovering, 0.15);
        if k > 0.0 {
            let screen = ctx.content_rect();
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("muzik-birak-katman")));
            p.rect_filled(screen, 0.0, egui::Color32::from_black_alpha((150.0 * k) as u8));
            let card = egui::Rect::from_center_size(screen.center(), egui::vec2(380.0, 150.0));
            p.rect_filled(card, 20.0, ds::popup().gamma_multiply(k));
            p.rect_stroke(card.shrink(6.0), 14.0, egui::Stroke::new(1.5, ds::green().gamma_multiply(0.8 * k)), egui::StrokeKind::Inside);
            crate::icons::paint_at(&p, card.center() - egui::vec2(0.0, 26.0), 30.0, crate::icons::Icon::Folder, ds::green().gamma_multiply(k));
            p.text(card.center() + egui::vec2(0.0, 16.0), egui::Align2::CENTER_CENTER, t!("yerel.birak"), ds::title_bold(), ds::text().gamma_multiply(k));
            p.text(card.center() + egui::vec2(0.0, 40.0), egui::Align2::CENTER_CENTER, t!("yerel.birak_alt"), ds::small(), ds::text2().gamma_multiply(k));
        }
        if dropped.is_empty() {
            return;
        }
        let mut dirs: Vec<std::path::PathBuf> = Vec::new();
        for p in dropped {
            let d = if p.is_dir() {
                Some(p)
            } else if crate::local::is_audio(&p) {
                p.parent().map(|d| d.to_path_buf())
            } else {
                None
            };
            if let Some(d) = d
                && !dirs.contains(&d)
            {
                dirs.push(d);
            }
        }
        if dirs.is_empty() {
            self.engine.notify(ToastKind::Info, t!("yerel.muzik_degil"));
        } else {
            self.add_local_dirs(dirs);
        }
    }
}

impl App {
    /// Geliştirme: `SOUNDIFY_SENARYO="4:now;9:lyrics;12:tema=lime;…"` — tanıtım kaydında
    /// uygulamayı saniyesi gelince gerçek eylemlerle gezer (sayfa, sekme, tema, zemin, mini).
    fn demo_script(&mut self, ctx: &egui::Context) {
        static STEP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let Ok(script) = std::env::var("SOUNDIFY_SENARYO") else { return };
        let steps: Vec<(f64, &str)> = script.split(';').filter_map(|s| s.split_once(':')).filter_map(|(t, op)| Some((t.trim().parse().ok()?, op.trim()))).collect();
        let now = ctx.input(|i| i.time);
        let i = STEP.load(std::sync::atomic::Ordering::Relaxed);
        let Some(&(at, op)) = steps.get(i) else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        if now < at {
            return;
        }
        STEP.store(i + 1, std::sync::atomic::Ordering::Relaxed);
        use actions::Action as A;
        let (key, val) = op.split_once('=').unwrap_or((op, ""));
        match key {
            "now" => self.act(ctx, A::NowPlaying),
            "lyrics" => self.act(ctx, A::Lyrics),
            "home" => self.act(ctx, A::Home),
            "library" => self.act(ctx, A::Library),
            "settings" => self.act(ctx, A::Settings),
            "queue" => self.act(ctx, A::Queue),
            "stats" => self.act(ctx, A::Stats),
            "mini" => self.act(ctx, A::MiniPlayer),
            "next" => self.act(ctx, A::Next),
            "prev" => self.act(ctx, A::Prev),
            "play" => self.act(ctx, A::PlayPause),
            "back" => self.act(ctx, A::Back),
            "sekme" => self.now_tab = val.parse().unwrap_or(0),
            "ara" => self.engine.send(Cmd::Seek((val.parse::<f64>().unwrap_or(0.0) * 1000.0) as u64)),
            // Çalanı "sıradaki olarak çal" (aynı parçanın art arda kuyruğa girmesi denemesi).
            "siradaki" => {
                if let Some(t) = self.now().track {
                    self.engine.send(Cmd::PlayNext(t));
                }
            }
            "sonraki" => self.engine.send(Cmd::Next),
            "tema" => self.set_theme_pref(ctx, ThemePref::from_kv(Some(val))),
            "zemin" => {
                let _ = self.engine.db.set("simdi_zemin", val);
            }
            "kv" => {
                if let Some((k, v)) = val.split_once(',') {
                    let _ = self.engine.db.set(k, v);
                }
            }
            "boyut" => {
                if let Some((w, h)) = val.split_once('x').and_then(|(w, h)| Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
                }
            }
            _ => log::warn!("senaryo: bilinmeyen adım {op}"),
        }
    }
}

/// Geliştirme: `SOUNDIFY_KAYIT=<dizin>` her karenin görüntüsünü saniye damgalı JPEG olarak
/// yazar (`SOUNDIFY_KAYIT_FPS`, varsayılan 30; `SOUNDIFY_KAYIT_BASLA` sn'den sonra). Kare
/// adı zamandan gelir: kaydedici yavaşlasa da video gerçek hızda kalır (boşluklar kodlarken
/// önceki kareyle dolar).
fn demo_record(ctx: &egui::Context) {
    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(u64::MAX);
    let Some(dir) = std::env::var_os("SOUNDIFY_KAYIT").map(std::path::PathBuf::from) else { return };
    let fps: f64 = std::env::var("SOUNDIFY_KAYIT_FPS").ok().and_then(|v| v.parse().ok()).unwrap_or(30.0);
    let start: f64 = std::env::var("SOUNDIFY_KAYIT_BASLA").ok().and_then(|v| v.parse().ok()).unwrap_or(6.0);
    let t = ctx.input(|i| i.time);
    ctx.request_repaint();
    if t < start {
        return;
    }
    let idx = ((t - start) * fps).floor() as u64;
    if LAST.swap(idx, std::sync::atomic::Ordering::Relaxed) == idx {
        return;
    }
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("f{idx:05}.jpg"));
    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
        let (w, h) = (img.width() as u32, img.height() as u32);
        let raw: Vec<u8> = img.pixels.iter().flat_map(|c| { let [r, g, b, _] = c.to_array(); [r, g, b] }).collect();
        std::thread::spawn(move || {
            if let Ok(file) = std::fs::File::create(&path) {
                let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(file), 92);
                let _ = enc.encode(&raw, w, h, image::ExtendedColorType::Rgb8);
            }
        });
    })));
}

impl App {
    /// Pencereyle ilgili her kare işleri: menü eylemleri ve işaretleri, trafik ışıklarının yeri,
    /// kapatma isteği (ayara göre arka planda çalmaya devam).
    fn window_hooks(&mut self, #[allow(unused_variables)] ctx: &egui::Context, #[allow(unused_variables)] frame: &eframe::Frame) {
        self.dropped_music(ctx);
        #[cfg(target_os = "macos")]
        {
            let actions = self.menubar.as_ref().map(|m| m.actions()).unwrap_or_default();
            for a in actions {
                self.act(ctx, a);
            }
            if self.menubar.is_some() {
                let s = {
                    let st = self.engine.state.lock().unwrap();
                    macos::MenuState {
                        shuffle: st.queue.shuffle,
                        repeat: st.queue.repeat,
                        private: st.private_session,
                        rail: self.rail,
                        activity: if self.shell.dockable { self.show_activity } else { self.drawer_open },
                        sleep: st.sleep.map(|s| s.choice),
                        liked: st.now_track().map(|t| st.liked.contains(&t.like_key())),
                    }
                };
                if let Some(m) = &mut self.menubar {
                    m.sync(s);
                }
            }
            // Geliştirme: menü kısayollarını gerçek AppKit yolundan dene (⌘K aramaya odaklanır,
            // ⌘V panodakini yapıştırır, ⌘A + ⌘X keser).
            if std::env::var_os("SOUNDIFY_MENU_PROBE").is_some() {
                match ctx.cumulative_frame_nr() {
                    30 => macos::probe_key_equivalents(frame, &[("k", 40)]),
                    40 => macos::probe_key_equivalents(frame, &[("v", 9)]),
                    _ => {}
                }
                crate::ui::ds::tick(ctx);
            }
            macos::traffic_lights_hidden(frame, self.mini.is_some());
            if self.mini.is_none() && !ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
                let z = ctx.zoom_factor() as f64;
                // Daraltılmış kenar çubuğunda üçlü, simge sütununun ortasında.
                let mid = self.shell.rail.then(|| self.shell.side.center().x as f64 * z);
                if let Some(right) = macos::place_traffic_lights(frame, chrome::LIGHTS_X as f64 * z, chrome::LIGHTS_CY as f64 * z, mid) {
                    chrome::set_lights_right((right / z) as f32);
                }
            }
            macos::sync_dock_icon(matches!(&self.theme_pref, ThemePref::Named(id) if id == theme::LIME));
        }
    }
}

#[cfg(windows)]
impl App {
    /// Bildirim alanı simgesi: ayar açıkken kurulur, kapalıyken gizlenir; komutları işlenir.
    fn tray_tick(&mut self, ctx: &egui::Context) {
        if (self.close_to_background || self.start_hidden) && self.tray.is_none() && self.audio.is_some() {
            self.tray = tray::Tray::new(ctx);
        }
        let Some(tray) = &mut self.tray else { return };
        if !self.close_to_background && !self.start_hidden {
            // Ayar kapatıldı: simge kalkar (pencere gizliyse önce geri gelir).
            self.tray = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            return;
        }
        let (now, playing) = {
            let st = self.engine.state.lock().unwrap();
            (st.now_track().map(|t| (t.title.clone(), t.artist.clone())), st.playing)
        };
        tray.sync(now.as_ref().map(|(a, b)| (a.as_str(), b.as_str())), playing);
        for cmd in tray.poll() {
            match cmd {
                tray::TrayCmd::Show => {
                    self.window_hidden = false;
                    self.start_hidden = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                tray::TrayCmd::PlayPause => self.engine.send(crate::engine::Cmd::TogglePlay),
                tray::TrayCmd::Next => self.engine.send(crate::engine::Cmd::Next),
                tray::TrayCmd::Prev => self.engine.send(crate::engine::Cmd::Prev),
                tray::TrayCmd::Quit => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    // Gizli pencerede kapanış bir sonraki `logic`te işlenir.
                    ctx.request_repaint();
                }
            }
        }
    }

    /// Pencere bildirim alanına gizlenebilir mi (simge kurulu).
    pub(crate) fn has_tray(&self) -> bool {
        self.tray.is_some()
    }
}

/// Temadan, vurgu ve yoğunluk seçiminden gösterilecek palet ve görünüş. `cover`: vurgu kapaktan
/// geliyorsa çalan parçanın baskın rengi.
pub(crate) fn theme_parts(t: &theme::Theme, accent: theme::AccentPref, density: Option<theme::Density>, cover: Option<egui::Color32>) -> (ds::Palette, theme::Look) {
    let mut p = t.palette;
    let mut l = t.look;
    let pick = match accent {
        theme::AccentPref::Theme => None,
        theme::AccentPref::Cover => cover,
        theme::AccentPref::Fixed(c) => Some(c),
    };
    if let Some(c) = pick {
        p.green = theme::accent_from(c, t.light());
        // Temanın degradesi vurguyla uyuşmaz: seçilen vurgunun bir ton kaydırılmışı.
        l.accent2 = l.accent2.map(|_| ds::spin_hue(p.green, 0.08, 1.0));
    } else if t.id == theme::CHILL {
        // Chill Vibes'ın kendi vurgusu (Ayarlar → Chill Vibes → Vurgu) bütün arayüzde geçerli:
        // kart düğmeleri, selam afişi, kısayol kutuları da aynı degradeden.
        let stops = chill::prefs::get().accent.stops(cover);
        p.green = stops[1];
        l.accent2 = Some(stops[2]);
    }
    if let Some(d) = density {
        l.density = d;
    }
    (p, l)
}

/// Tema tercihi (kv `tema`): Gece, Gündüz, sistemle aynı (Gece/Gündüz) ya da adıyla bir tema
/// (Chill Vibes, kullanıcının dosyası).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ThemePref {
    Dark,
    Light,
    System,
    Named(String),
}

impl ThemePref {
    /// İlk açılış ekranındaki seçenekler (varsayılan Lime başta).
    pub(crate) fn choices() -> [ThemePref; 4] {
        [ThemePref::Named(theme::LIME.into()), ThemePref::Dark, ThemePref::Light, ThemePref::System]
    }

    /// Tercih kaydedilmemişse: Lime.
    fn from_kv(v: Option<&str>) -> Self {
        match v {
            None => Self::Named(theme::LIME.into()),
            Some("koyu") | Some(theme::GECE) => Self::Dark,
            Some("acik") | Some(theme::GUNDUZ) => Self::Light,
            Some("sistem") => Self::System,
            Some(id) => Self::Named(id.to_string()),
        }
    }

    fn key(&self) -> &str {
        match self {
            Self::Dark => "koyu",
            Self::Light => "acik",
            Self::System => "sistem",
            Self::Named(id) => id,
        }
    }

    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::Named(id) if id == theme::LIME => t!("tema.lime"),
            Self::Dark => t!("uygulama.tema_koyu"),
            Self::Light => t!("uygulama.tema_acik"),
            Self::System | Self::Named(_) => t!("uygulama.tema_sistem"),
        }
    }

    /// Bu tercihin şu an gösterilecek teması.
    pub(crate) fn resolve<'a>(&self, ctx: &egui::Context, themes: &'a [theme::Theme]) -> &'a theme::Theme {
        let id = match self {
            Self::Dark => theme::GECE,
            Self::Light => theme::GUNDUZ,
            Self::System => match ctx.system_theme() {
                Some(egui::Theme::Light) => theme::GUNDUZ,
                _ => theme::GECE,
            },
            Self::Named(id) => id.as_str(),
        };
        themes.iter().find(|t| t.id == id).unwrap_or(&themes[0])
    }
}

/// macOS'ta "Hareketi azalt" erişilebilirlik ayarı açık mı (ilk açılışta varsayılan).
fn system_reduce_motion() -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    std::process::Command::new("defaults")
        .args(["read", "com.apple.universalaccess", "reduceMotion"])
        .output()
        .ok()
        .is_some_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "1")
}

impl App {
    /// Bu karede duyulan sesin ölçümü.
    ///
    /// Musluk mikserin çıkışında durur: oradan okuduğumuz ses, aygıtın tamponu boşalana dek
    /// duyulmaz. Ölçüm "duyulacağı an" ile kuyruğa konur, o an gelince çıkar. Böylece coşku
    /// sahnesi de oynat düğmesinin nabzı da sesle aynı anda vurur — ölçmeden önce aygıta göre
    /// 10 ms ile 300 ms arası öndeydiler ("bazen tutuyor, bazen tutmuyor"un sebebi).
    fn tick_heard(&mut self, now: f64) {
        let Some(a) = &self.audio else {
            self.heard = sense::Heard::default();
            return;
        };
        let m = &a.output.meter;
        let (beats, strength) = m.beats();
        // Spektrum yalnız isteyen varken hesaplanır: `Meter::spectrum` çağrısı ses iş
        // parçacığını yarım saniyeliğine yetkilendirir. Ekolayzer ekranı kendi istiyor.
        let want_spectrum = self.hype_on;
        let got = sense::Heard {
            level: m.level(),
            bass: m.bass(),
            beats,
            strength,
            drops: m.drops(),
            beat_band: m.beat_band(),
            db: if want_spectrum { m.spectrum() } else { [-120.0; crate::audio::SPECTRUM] },
            chroma: if want_spectrum { m.chroma() } else { [0.0; 12] },
        };
        // Kuyruk + aygıtın kendi gecikmesi (sürücü, Bluetooth) + kullanıcının kaydırması.
        self.beat_delay.push(now, m.lead() + crate::audio::device_latency() + self.hype_offset, got);
        self.heard = self.beat_delay.take(now);
    }
}

impl App {
    /// Her karede (pencere gizliyken de): uyku kilidi, sessiz açılışta pencerenin gizlenmesi ve
    /// "açılışta kaldığın yerden" ilk oynatması.
    fn startup_tick(&mut self, ctx: &egui::Context) {
        let (playing, resume) = {
            let st = self.engine.state.lock().unwrap();
            let resume = self.resume_at_start
                && st.queue.current().is_some_and(|t| match t.source {
                    crate::model::Source::Local => true,
                    crate::model::Source::Spotify => matches!(st.spotify, crate::engine::Conn::Ready),
                    crate::model::Source::SoundCloud => matches!(st.soundcloud, crate::engine::Conn::Ready),
                });
            (st.playing, resume)
        };
        self.awake.set(self.awake_pref && playing);
        // Servis bağlanana dek bekler; hiç bağlanmazsa hiç çalmaz (hata bildirimi çıkmasın).
        if resume && !playing {
            self.resume_at_start = false;
            self.engine.send(crate::engine::Cmd::TogglePlay);
        } else if resume {
            self.resume_at_start = false;
        }
        // `--gizli`: tepsi simgesi kurulduktan sonraki ilk karede gizlen (Windows'ta simgeye,
        // macOS'ta Dock'a). Pencere bir an görünür; eframe açılmadan gizleyemiyor.
        if self.start_hidden && !self.hidden_once && ctx.cumulative_frame_nr() >= 2 {
            self.hidden_once = true;
            self.act(ctx, actions::Action::HideWindow);
        }
    }
}

impl eframe::App for App {
    /// Pencere gizliyken ya da küçültülmüşken de çalışır (arayüz çizilmez): medya tuşları ve
    /// sistemin "Şimdi çalıyor" bilgisi, bildirim alanı simgesi, kapanış ve güncelleme.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Bellek bekçisi burada: pencere bildirim alanına gizliyken `ui` hiç çağrılmıyor.
        self.memory_watch(ctx);
        self.ext_tick(ctx);
        // Genel kısayollar (uygulama arkadayken de) ve söz penceresi (ana pencere gizliyken de).
        let pressed = self.hotkeys.as_ref().map(|h| h.poll()).unwrap_or_default();
        for g in pressed {
            match g {
                hotkeys::Global::Act(a) => self.act(ctx, a),
                hotkeys::Global::LyricsWindow => self.lyric_window.open = !self.lyric_window.open,
            }
        }
        self.lyric_window(ctx);
        if let Some(m) = &mut self.media {
            m.sync(&self.engine);
        }
        #[cfg(windows)]
        self.tray_tick(ctx);
        self.startup_tick(ctx);
        // Güncelleme kurulumu başladı: uygulama kapanır (kurulum yerine yazıp yeniden açar).
        if !self.quitting && self.engine.state.lock().unwrap().update.restart {
            self.quitting = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.close_to_background && !self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.act(ctx, actions::Action::HideWindow);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Windows: tam ekran oyunun altında pencere görünmüyor ama winit bunu bildirmediği için
        // `ui` saniyede bir çağrılıyordu: her karede bütün sayfa (kapaklar, yazılar, sürücünün
        // tamponları) yeniden belleğe giriyor, boşaltılan çalışma kümesi oyun sürerken ~100 MB'a
        // dönüyordu. Görünmezken yalnız zemin boyanır; durum her karede yeniden sorulur, oyundan
        // çıkınca ilk kare tam çizilir.
        #[cfg(windows)]
        {
            ds::note_window(&ctx);
            if ds::background() >= 2 {
                ui.painter().rect_filled(ui.max_rect(), 0.0, ds::bg());
                ctx.request_repaint_after(std::time::Duration::from_millis(1000));
                return;
            }
        }
        self.frames.begin();
        let setup_span = frame::span(frame::Part::Setup);
        // `ui` yalnız pencere görünürken çalışır.
        self.window_hidden = false;
        if self.route_changed_at.is_infinite() {
            self.route_changed_at = ctx.input(|i| i.time);
        }
        if self.forget_images {
            self.forget_images = false;
            self.images.clear();
            ctx.forget_all_images();
        }
        if self.dialog.is_none() {
            kit::dialog::reset_anim(&ctx);
        }
        self.tick_heard(ctx.input(|i| i.time));
        ds::note_window(&ctx);
        // Düşük DPI Windows ekranı: yazıya yarım punto destek (monitör değişince de güncel kalır).
        #[cfg(windows)]
        ds::set_text_boost(ctx.pixels_per_point() <= 1.25);
        #[cfg(not(target_os = "ios"))]
        ds::throttle();
        self.watch_user_themes(&ctx);
        self.follow_theme(&ctx);
        // Pencere öne gelince beğenileri yokla: telefonda beğenilen şarkı hemen gelsin.
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
        if focused && !self.was_focused {
            self.engine.send(crate::engine::Cmd::SyncLikes);
        }
        self.was_focused = focused;
        self.screenshot_hook(&ctx);
        // Geliştirme: yazı tipi atlasının boyu (bellek ölçümü için), birkaç saniyede bir.
        let t = ctx.input(|i| i.time);
        if log::log_enabled!(log::Level::Debug) && (t / 5.0).floor() != ((t - ctx.input(|i| i.stable_dt) as f64) / 5.0).floor() {
            let (size, fill) = ctx.fonts(|f| (f.font_image_size(), f.font_atlas_fill_ratio()));
            log::debug!("yazı atlası {}×{} (%{:.0} dolu)", size[0], size[1], fill * 100.0);
        }
        self.demo_hook();
        // Geliştirme: SOUNDIFY_YENIDEN_CIZIM=1 hangi kodun yeniden çizim istediğini günlüğe yazar
        // (boştayken CPU harcayan animasyonu bulmak için).
        if std::env::var_os("SOUNDIFY_YENIDEN_CIZIM").is_some() {
            for c in ctx.repaint_causes() {
                log::info!("yeniden çizim: {c}");
            }
        }
        self.window_hooks(&ctx, frame);
        // Yeni oluşturulan playlist'e git (diyalogda "Oluşturunca aç").
        let created = self.engine.state.lock().unwrap().last_created.take();
        if let Some(id) = created
            && std::mem::take(&mut self.open_created)
        {
            self.go(Route::List(ListId::Local(id)));
        }
        self.follow_output();
        self.autoscroll.paint(&ctx);
        self.apply_cover_jobs();
        // "Yenilikler" ya da açılış ekranı açıkken arkası girdi almaz: işaretçi, kaydırma ve tuşlar
        // sayfadan saklanır, pencere çizilmeden hemen önce geri konur (egui'nin katman sıralaması
        // tıklamaları zaten keser; elle işaretçi okuyan yerler ve kısayollar da susar).
        let overlay = self.whats_new.is_some() || self.splash_on(&ctx);
        let saved_input = overlay.then(|| {
            let saved = ctx.input(|i| i.clone());
            ctx.input_mut(|i| {
                i.events.clear();
                i.keys_down.clear();
                i.smooth_scroll_delta = egui::Vec2::ZERO;
                i.pointer = Default::default();
            });
            saved
        });
        self.shortcuts(&ctx);
        self.search_tick(&ctx);
        self.tick_removal(&ctx);
        drop(setup_span);
        if self.setup.is_some() {
            self.setup_page(ui);
        } else if self.mini.is_some() {
            let now = self.now();
            self.player_track_change(&now, ctx.input(|i| i.time));
            self.mini_player(ui);
            self.toasts(ui, ui.max_rect());
        } else {
            self.frame(ui);
            if self.game.is_some() {
                self.game_overlay(&ctx);
            }
        }
        if let Some(saved) = saved_input {
            ctx.input_mut(|i| *i = saved);
        }
        let overlay_span = frame::span(frame::Part::Overlay);
        self.palette_overlay(&ctx);
        self.shortcut_card(&ctx);
        if self.setup.is_none() && self.mini.is_none() && !self.splash_on(&ctx) {
            self.whats_new(ui);
        }
        self.splash(&ctx);
        self.theme_fade_overlay(&ctx);
        drop(overlay_span);
        chrome::resize_edges(ui);
        // Dış bağlantılar yalnız http(s): sanatçı profillerindeki bağlantıları herkes yazabiliyor;
        // `file:`, `smb:` ya da özel şemalı bir adres tarayıcıya/sisteme verilmez.
        ctx.output_mut(|o| o.commands.retain(|c| !matches!(c, egui::OutputCommand::OpenUrl(u) if !safe_link(&u.url))));
        // iPhone: eframe'in panosu yok; kopyalananlar UIPasteboard'a. Giriş tarayıcısı burada
        // (ana iş parçacığında) açılıp kapanır.
        #[cfg(target_os = "ios")]
        {
            crate::ios::set_waker(&ctx);
            crate::ios::diag(&ctx);
            // Tanı: girişi kendiliğinden başlat (SOUNDIFY_TANI_GIRIS=spotify|soundcloud).
            if !self.diag_login_sent {
                self.diag_login_sent = true;
                match std::env::var("SOUNDIFY_TANI_GIRIS").as_deref() {
                    Ok("spotify") => self.engine.send(crate::engine::Cmd::Login(crate::model::Source::Spotify)),
                    Ok("soundcloud") => crate::ios::open_soundcloud_login(),
                    _ => {}
                }
            }
            ctx.output_mut(|o| {
                for c in &o.commands {
                    if let egui::OutputCommand::CopyText(t) = c {
                        crate::ios::set_clipboard(t);
                    }
                }
            });
            crate::ios::pump();
            // Ses kesintisi bitti: çıkışı yeniden aç (kesintide iOS ses birimini durduruyor).
            if crate::ios::take_audio_resume() {
                log::info!("ses kesintisinden sonra çıkış yeniden açılıyor");
                self.switch_output(None, None);
            }
            if let Some(token) = crate::ios::take_soundcloud_token() {
                self.engine.send(crate::engine::Cmd::SoundCloudLogin(token));
            }
            if crate::ios::login_active() || crate::ios::soundcloud_login_active() {
                ctx.request_repaint_after(std::time::Duration::from_millis(300));
            }
        }
        // Çalarken ilerleme akıcı kalsın; dururken hiç yeniden çizme (CPU ~0). Pencere
        // görünmüyorken (oyunun arkasında) saniyede bir.
        if self.engine.state.lock().unwrap().playing {
            ctx.request_repaint_after(std::time::Duration::from_millis(if ds::background() >= 2 { 1000 } else { 250 }));
        }
        if self.frame_hud {
            frame::hud(&ctx, &self.frames);
            ds::tick(&ctx);
        }
        self.frames.end(ds::background(), self.nav.cur.label(), frame.info().cpu_usage);
        if let Some(line) = self.frames.report(ctx.input(|i| i.time)) {
            log::info!("{line}");
        }
    }

    /// Ekran görüntüsü kipinde pencere hep üstte açılır; imleç altındaki gerçek kaydırma ve
    /// tıklamalar görüntüyü bozmasın diye dış girdi yok sayılır.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if self.shot_mode {
            raw.events.clear();
        }
        // Telefonda kaydırırken dokunmak satır çalmasın (bkz. `touch`).
        if ds::TOUCH {
            self.tap_guard.filter(ctx, raw);
        }
        if !ds::TOUCH {
            self.autoscroll.filter(raw);
            autoscroll::page_keys(raw, ctx.text_edit_focused());
        }
        // egui yazı tipi atlasının genişliğini en büyük doku kenarına (GPU'da 16384) kuruyor:
        // %1'i dolu atlas CPU'da ve GPU'da 16'şar MB tutuyordu. Kapaklar zaten en fazla 2048 px.
        raw.max_texture_side = Some(raw.max_texture_side.unwrap_or(2048).min(self.mem.texture_side()));
    }

    #[cfg(not(target_os = "ios"))]
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Uyku zamanlayıcısı ve benzeri geçici durumlar kapanışta bırakılır.
        self.engine.shutdown(std::time::Duration::from_millis(800));
    }

    #[cfg(target_os = "ios")]
    fn on_exit(&mut self) {
        self.engine.shutdown(std::time::Duration::from_millis(800));
    }
}

/// Tarayıcıda açılabilecek bağlantı: yalnız http ve https.
pub(crate) fn safe_link(url: &str) -> bool {
    let u = url.trim_start().to_ascii_lowercase();
    u.starts_with("https://") || u.starts_with("http://")
}
