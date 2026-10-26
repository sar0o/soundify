//! egui arayüzü. Durumu motordan okur, kullanıcı eylemlerini `Cmd` olarak yollar.
//!
//! Tek görünüm var (design/refs/gece.webp): `shell` pencerenin iskeletini (kenar çubuğu, üst
//! çubuk, Etkinlik paneli, oynatıcı) kurar, `pages` içerik alanını çizer. Her şey `kit`
//! bileşenleriyle ve `ds` tokenlarıyla çizilir.

mod actions;
mod chrome;
mod data;
pub(crate) mod ds;
pub(crate) mod images;
pub(crate) mod kit;
mod media;
mod nav;
mod pages;
#[cfg(target_os = "macos")]
mod macos;
mod shell;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use eframe::egui;
pub use nav::Route;

use crate::{
    engine::{Cmd, Handle, ToastKind},
    model::{ListId, Source, Track},
};

/// Bellekte (GPU dokusu olarak) tutulacak en fazla kapak; fazlası ve `IMAGE_TTL` boyunca
/// görülmeyenler bırakılır (disk önbelleğinden hemen geri gelir). RAM sabit kalsın diye.
const MAX_IMAGES: usize = 120;
const IMAGE_TTL: f64 = 20.0;
/// Yazmayı bırakınca aramanın başlaması için beklenen süre (sn).
const SEARCH_DEBOUNCE: f64 = 0.3;

/// Ses çıkışı: aygıt akışı ve ana mikseri ona bağlayan musluk (aygıt değiştirmek için).
pub struct AudioOut {
    pub stream: rodio::OutputStream,
    pub output: crate::audio::Output,
    /// Seçili aygıt (None = sistemin varsayılanı).
    pub device: Option<String>,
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
    /// Beğenilenler sayfasında kaynak süzgeci.
    pub(crate) liked_source: Option<Source>,
    /// Playlist'ler sayfasında süzgeç (0 hepsi, 1 Soundify, 2 Spotify, 3 SoundCloud).
    pub(crate) library_filter: u8,
    /// SoundCloud listeleri: "trending" ya da "top".
    pub(crate) chart_kind: &'static str,
    pub(crate) row_drag: Option<kit::track::RowDrag>,
    pub(crate) dialog: Option<kit::dialog::Dialog>,
    pub(crate) show_activity: bool,
    /// Dar pencerede Etkinlik çekmecesi açık.
    pub(crate) drawer_open: bool,
    pub(crate) rail: bool,
    pub(crate) reduce_motion: bool,
    /// Başka sayfadan "çal" ile açılan albüm/sanatçı: verisi gelince çalınır.
    pub(crate) autoplay: Option<String>,
    // ---- istek takibi ----
    requested_meta: HashSet<String>,
    requested_art: HashSet<String>,
    /// Bu oturumda istenen sayfalar (sanatçı, albüm, kategori): her karede tekrar istenmez.
    requested_pages: HashSet<String>,
    /// Bellekteki görseller ve en son çizildikleri kare (LRU).
    images: HashMap<String, (u64, f64)>,
    /// Görülmeyen kapakların en son temizlendiği an.
    images_swept: f64,
    /// Önbellek temizlendi: bir sonraki karede bellekteki görseller de bırakılır.
    pub(crate) forget_images: bool,
    pub(crate) seek_drag: Option<f32>,
    /// Albüm önbelleği: (beğenilerdeki yüklü parça sayısı, albümler).
    albums_cache: Option<(usize, std::rc::Rc<Vec<data::AlbumInfo>>)>,
    /// Geliştirme: `SOUNDIFY_SHOT=yol.png` verilirse açılıştan sonra pencerenin görüntüsünü kaydeder.
    shot: Option<(std::path::PathBuf, std::time::Instant)>,
    /// Geliştirme: `SOUNDIFY_DEMO_PLAY` verilirse beğeniler yüklenince kısık sesle çalmaya başlar.
    demo_play: bool,
    /// Ekran görüntüsü kipi (dış girdi yok sayılır).
    shot_mode: bool,
    /// Ayarlar açılınca kaydırılacak bölüm ("kisayollar").
    pub(crate) settings_anchor: Option<&'static str>,
    /// Çık seçildi: pencere kapatma isteği arka plana alınmaz.
    pub(crate) quitting: bool,
    /// Diyalogda "Oluşturunca aç" seçildi: liste oluşunca sayfasına gidilir.
    pub(crate) open_created: bool,
    /// Şimdi çalıyor sekmesi (0 kapak, 1 sözler, 2 yorumlar) ve sözlerde elle kaydırma anı
    /// (birkaç saniye kendiliğinden kaydırma durur).
    pub(crate) now_tab: u8,
    pub(crate) lyrics_touched: f64,
    /// Playlist sayfasındaki "parça bul" araması: metin, son yazma anı, gönderilen sorgu.
    pub(crate) find: String,
    pub(crate) find_edit_at: Option<f64>,
    pub(crate) find_sent: String,
    /// Pencere kapatılınca: true → gizle, müzik sürsün; false → çık.
    pub(crate) close_to_background: bool,
    #[cfg(target_os = "macos")]
    menubar: Option<macos::MenuBar>,
    #[cfg(target_os = "macos")]
    pub(crate) double_click: macos::DoubleClick,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, engine: Handle, rt: tokio::runtime::Runtime, audio: Option<AudioOut>) -> Self {
        #[allow(unused_mut)]
        let mut app = Self::build(&cc.egui_ctx, engine, rt, audio);
        #[cfg(target_os = "macos")]
        {
            let ctx = cc.egui_ctx.clone();
            app.menubar = macos::MenuBar::install(move || ctx.request_repaint());
        }
        app
    }

    /// `CreationContext` olmadan kurulum (arayüz testleri).
    pub fn build(ctx: &egui::Context, engine: Handle, rt: tokio::runtime::Runtime, audio: Option<AudioOut>) -> Self {
        crate::fonts::install(ctx);
        ds::apply(ctx);
        // Ağdan görseller: sınırlı eşzamanlılık + disk önbelleği (bkz. images.rs).
        ctx.add_bytes_loader(std::sync::Arc::new(images::CachedHttpLoader::new(rt.handle().clone())));
        ctx.add_image_loader(std::sync::Arc::new(images::ScaledImageLoader::new(rt.handle().clone())));
        // Doku yüklenince görselin bayt ve çözülmüş kopyası bırakılır (gerekirse diskten gelir).
        ctx.options_mut(|o| o.reduce_texture_memory = true);
        let db = engine.db.clone();
        let kv = |k: &str| db.get(k).ok().flatten();
        // Geliştirme: SOUNDIFY_ROUTE açılış sayfası ("artist:<anahtar>", "album:<anahtar>",
        // "search:<sorgu>", "list:<recent|top>" de olur).
        let route_env = std::env::var("SOUNDIFY_ROUTE").unwrap_or_default();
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
            _ => match std::env::var("SOUNDIFY_ROUTE").as_deref() {
            Ok("library") => Route::Library,
            Ok("stats") => Route::Stats,
            Ok("profile") => Route::Profile,
            Ok("settings") => Route::Settings,
            Ok("now") => Route::NowPlaying,
            Ok("sozler") => Route::NowPlaying,
            Ok("liked") => Route::List(ListId::LikedAll),
            Ok("albums") => Route::Albums,
            Ok("artists") => Route::Artists,
            Ok("browse") => Route::Browse,
            Ok("radio") => Route::Radio,
            Ok("queue") => Route::Queue,
            Ok("search") => Route::Search,
            _ => Route::Home,
            },
        };
        let reduce_motion = kv("hareketi_azalt").map(|v| v == "1").unwrap_or_else(system_reduce_motion);
        ds::set_reduced(ctx, reduce_motion);
        let media = audio.as_ref().and_then(|_| media::MediaKeys::new(engine.clone()));
        let mut app = Self {
            _rt: rt,
            audio,
            media,
            nav: nav::Nav::new(Route::Home),
            route_changed_at: 0.0,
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
            liked_source: None,
            library_filter: 0,
            chart_kind: "trending",
            row_drag: None,
            dialog: None,
            show_activity: kv("etkinlik_paneli").as_deref() != Some("0"),
            drawer_open: false,
            rail: kv("kenar_ray").as_deref() == Some("1"),
            reduce_motion,
            autoplay: None,
            requested_meta: HashSet::new(),
            requested_art: HashSet::new(),
            requested_pages: HashSet::new(),
            images: HashMap::new(),
            images_swept: 0.0,
            forget_images: false,
            seek_drag: None,
            albums_cache: None,
            shot: std::env::var_os("SOUNDIFY_SHOT").map(|p| (p.into(), std::time::Instant::now())),
            demo_play: std::env::var_os("SOUNDIFY_DEMO_PLAY").is_some(),
            shot_mode: std::env::var_os("SOUNDIFY_SHOT").is_some(),
            settings_anchor: None,
            quitting: false,
            open_created: false,
            now_tab: if std::env::var("SOUNDIFY_ROUTE").as_deref() == Ok("sozler") { 1 } else { 0 },
            lyrics_touched: f64::NEG_INFINITY,
            find: String::new(),
            find_edit_at: None,
            find_sent: String::new(),
            close_to_background: kv("kapatinca").map_or(cfg!(target_os = "macos"), |v| v == "arka"),
            #[cfg(target_os = "macos")]
            menubar: None,
            #[cfg(target_os = "macos")]
            double_click: macos::double_click_action(),
            engine,
        };
        // Kapak önbelleği sınırı (MB): açılışta arka planda uygulanır.
        let limit = kv("onbellek_siniri").and_then(|v| v.parse::<u64>().ok()).unwrap_or(500);
        app._rt.spawn_blocking(move || images::prune_cache(limit * 1_048_576));
        // Arayüz ölçeği (⌘+ / ⌘−); egui'nin kendi kısayolu kapalı, menüden ve buradan yönetilir.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        if let Some(z) = kv("arayuz_olcegi").and_then(|v| v.parse::<f32>().ok()) {
            ctx.set_zoom_factor(z.clamp(0.8, 1.5));
        }
        // Kayıtlı çıkış aygıtı hâlâ takılıysa ona geç.
        if let Some(dev) = kv("cikis_aygiti").filter(|d| !d.is_empty())
            && app.audio.is_some()
            && crate::audio::output_devices().iter().skip(1).any(|d| *d == dev)
        {
            app.set_output_device(Some(dev));
        }
        app.engine.send(Cmd::LoadList(ListId::Recent));
        app.engine.send(Cmd::LoadList(ListId::Top));
        app.engine.send(Cmd::LoadList(ListId::LikedAll));
        app.go(start);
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
        }
        self.nav.go(r);
    }

    pub(crate) fn back(&mut self) {
        if self.nav.back() {
            self.reset_page_state();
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
        self.filter.clear();
        self.sort = None;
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
            Route::Stats | Route::Profile => {
                self.engine.send(Cmd::LoadList(ListId::Top));
                self.engine.send(Cmd::LoadMe(pages::profile::RANGES[0].0.to_string()));
            }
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
            !matches!(id, ListId::Search | ListId::Radio) && (local || st.lists.get(id).is_none_or(|l| l.tracks.is_empty() && !l.loading))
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
        (1..).map(|n| format!("Playlist'im {n}")).find(|n| !taken.contains(n)).unwrap()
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

    /// Çıkış aygıtını değiştir: yeni akışı aç, ana mikseri ona bağla (çalan ses kesilmez).
    pub(crate) fn set_output_device(&mut self, name: Option<String>) {
        let Some(audio) = &mut self.audio else { return };
        match crate::audio::open_stream(name.as_deref()) {
            Ok(stream) => {
                audio.output.attach(stream.mixer());
                audio.stream = stream;
                audio.device = name.clone();
                let _ = self.engine.db.set("cikis_aygiti", name.as_deref().unwrap_or(""));
                self.engine.notify(ToastKind::Success, format!("Ses çıkışı: {}", name.as_deref().unwrap_or("varsayılan aygıt")));
            }
            Err(e) => self.engine.notify(ToastKind::Error, format!("Aygıt açılamadı: {e}")),
        }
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
        let ready = self.engine.state.lock().unwrap().lists.get(&ListId::LikedAll).is_some_and(|l| !l.tracks.is_empty());
        if ready {
            self.demo_play = false;
            // Ekran görüntüsü denemelerinde ses çıkmasın: sessizde çal.
            self.engine.send(Cmd::SetMute(true));
            self.engine.send(Cmd::PlayFrom(ListId::LikedAll, 0));
        }
    }

    fn screenshot_hook(&mut self, ctx: &egui::Context) {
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
    /// Pencereyle ilgili her kare işleri: menü eylemleri ve işaretleri, trafik ışıklarının yeri,
    /// kapatma isteği (ayara göre arka planda çalmaya devam).
    fn window_hooks(&mut self, ctx: &egui::Context, #[allow(unused_variables)] frame: &eframe::Frame) {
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
                        liked: st.queue.current().map(|t| st.liked.contains(&t.like_key())),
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
                ctx.request_repaint();
            }
            if !ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
                let z = ctx.zoom_factor() as f64;
                macos::place_traffic_lights(frame, chrome::LIGHTS_X as f64 * z, chrome::LIGHTS_CY as f64 * z);
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.close_to_background && !self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.act(ctx, actions::Action::HideWindow);
        }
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

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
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
        self.screenshot_hook(&ctx);
        // Geliştirme: yazı tipi atlasının boyu (bellek ölçümü için), birkaç saniyede bir.
        let t = ctx.input(|i| i.time);
        if log::log_enabled!(log::Level::Debug) && (t / 5.0).floor() != ((t - ctx.input(|i| i.stable_dt) as f64) / 5.0).floor() {
            let (size, fill) = ctx.fonts(|f| (f.font_image_size(), f.font_atlas_fill_ratio()));
            log::debug!("yazı atlası {}×{} (%{:.0} dolu)", size[0], size[1], fill * 100.0);
        }
        self.demo_hook();
        self.window_hooks(&ctx, frame);
        // Yeni oluşturulan playlist'e git (diyalogda "Oluşturunca aç").
        let created = self.engine.state.lock().unwrap().last_created.take();
        if let Some(id) = created
            && std::mem::take(&mut self.open_created)
        {
            self.go(Route::List(ListId::Local(id)));
        }
        self.shortcuts(&ctx);
        self.search_tick(&ctx);
        self.frame(ui);
        if let Some(m) = &mut self.media {
            m.sync(&self.engine);
        }
        // Çalarken ilerleme akıcı kalsın; dururken hiç yeniden çizme (CPU ~0).
        if self.engine.state.lock().unwrap().playing {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    /// Ekran görüntüsü kipinde pencere hep üstte açılır; imleç altındaki gerçek kaydırma ve
    /// tıklamalar görüntüyü bozmasın diye dış girdi yok sayılır.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if self.shot_mode {
            raw.events.clear();
        }
        // egui yazı tipi atlasının genişliğini en büyük doku kenarına (GPU'da 16384) kuruyor:
        // %1'i dolu atlas CPU'da ve GPU'da 16'şar MB tutuyordu. Kapaklar zaten en fazla 2048 px.
        raw.max_texture_side = Some(raw.max_texture_side.unwrap_or(2048).min(2048));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Uyku zamanlayıcısı ve benzeri geçici durumlar kapanışta bırakılır.
        self.engine.shutdown(std::time::Duration::from_millis(800));
    }
}
