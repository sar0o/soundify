//! egui arayüzü. Durumu motordan okur, kullanıcı eylemlerini `Cmd` olarak yollar.
//!
//! Tek görünüm var (design/refs/gece.webp): `shell` pencerenin iskeletini (kenar çubuğu, üst
//! çubuk, Etkinlik paneli, oynatıcı) kurar, `pages` içerik alanını çizer. Her şey `kit`
//! bileşenleriyle ve `ds` tokenlarıyla çizilir.

mod chrome;
mod data;
pub(crate) mod ds;
pub(crate) mod images;
pub(crate) mod kit;
mod media;
mod nav;
mod pages;
mod shell;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use eframe::egui::{self, Key, PointerButton};
pub use nav::Route;

use crate::{
    engine::{Cmd, Handle, ToastKind},
    model::{ListId, Source, Track},
};

/// Bellekte tutulacak en fazla kapak sayısı; fazlası unutulur (RAM sabit kalsın diye).
const MAX_IMAGES: usize = 400;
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
    images: HashMap<String, u64>,
    /// Önbellek temizlendi: bir sonraki karede bellekteki görseller de bırakılır.
    pub(crate) forget_images: bool,
    pub(crate) seek_drag: Option<f32>,
    /// Albüm önbelleği: (beğenilerdeki yüklü parça sayısı, albümler).
    albums_cache: Option<(usize, std::rc::Rc<Vec<data::AlbumInfo>>)>,
    /// Geliştirme: `SOUNDIFY_SHOT=yol.png` verilirse açılıştan sonra pencerenin görüntüsünü kaydeder.
    shot: Option<(std::path::PathBuf, std::time::Instant)>,
    /// Geliştirme: `SOUNDIFY_DEMO_PLAY` verilirse beğeniler yüklenince kısık sesle çalmaya başlar.
    demo_play: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, engine: Handle, rt: tokio::runtime::Runtime, audio: Option<AudioOut>) -> Self {
        Self::build(&cc.egui_ctx, engine, rt, audio)
    }

    /// `CreationContext` olmadan kurulum (arayüz testleri).
    pub fn build(ctx: &egui::Context, engine: Handle, rt: tokio::runtime::Runtime, audio: Option<AudioOut>) -> Self {
        crate::fonts::install(ctx);
        ds::apply(ctx);
        // Ağdan görseller: sınırlı eşzamanlılık + disk önbelleği (bkz. images.rs).
        ctx.add_bytes_loader(std::sync::Arc::new(images::CachedHttpLoader::new(rt.handle().clone())));
        let db = engine.db.clone();
        let kv = |k: &str| db.get(k).ok().flatten();
        // Geliştirme: SOUNDIFY_ROUTE açılış sayfası ("artist:<anahtar>", "album:<anahtar>",
        // "search:<sorgu>", "list:<recent|top>" de olur).
        let route_env = std::env::var("SOUNDIFY_ROUTE").unwrap_or_default();
        let mut start_search = None;
        let start = match route_env.as_str() {
            r if r.starts_with("artist:") => Route::Artist(r["artist:".len()..].to_string()),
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
            Ok("settings") => Route::Settings,
            Ok("now") => Route::NowPlaying,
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
            forget_images: false,
            seek_drag: None,
            albums_cache: None,
            shot: std::env::var_os("SOUNDIFY_SHOT").map(|p| (p.into(), std::time::Instant::now())),
            demo_play: std::env::var_os("SOUNDIFY_DEMO_PLAY").is_some(),
            engine,
        };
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
            Route::Stats => self.engine.send(Cmd::LoadList(ListId::Top)),
            Route::Albums | Route::Artists | Route::Radio => self.ensure_list(&ListId::LikedAll),
            Route::Browse | Route::Search => self.engine.send(Cmd::LoadBrowse),
            Route::Category(uri) => self.engine.send(Cmd::LoadBrowsePage(uri.clone())),
            Route::Artist(key) => {
                if !key.starts_with("ad:") && self.requested_pages.insert(key.clone()) {
                    self.engine.send(Cmd::LoadArtist(key.clone()));
                }
            }
            Route::Album(key) => self.request_album(key),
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
            self.albums().iter().find(|a| a.key == key).and_then(|a| a.tracks.iter().find(|t| t.source == Source::Spotify).map(|t| t.id.clone()))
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
    fn shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.text_edit_focused();
        let widget_focused = ctx.memory(|m| m.focused().is_some());
        let dialog = self.dialog.is_some();
        let i = ctx.input(|i| i.clone());
        let cmd = i.modifiers.command;
        let pressed = |k: Key| i.key_pressed(k);
        let now = self.now();
        if dialog {
            return;
        }
        // Boşluk: odakta bir düğme varsa onu tıklar (erişilebilirlik); yoksa çal/duraklat.
        if !typing && !widget_focused && pressed(Key::Space) {
            self.engine.send(Cmd::TogglePlay);
        }
        if cmd && pressed(Key::ArrowRight) {
            self.engine.send(Cmd::Next);
        }
        if cmd && pressed(Key::ArrowLeft) {
            self.engine.send(Cmd::Prev);
        }
        if i.modifiers.shift && !typing && now.dur > 0 {
            let step = 5000;
            if pressed(Key::ArrowRight) {
                self.engine.send(Cmd::Seek((now.pos + step).min(now.dur.saturating_sub(500))));
            }
            if pressed(Key::ArrowLeft) {
                self.engine.send(Cmd::Seek(now.pos.saturating_sub(step)));
            }
        }
        if cmd && pressed(Key::ArrowUp) {
            self.engine.send(Cmd::SetVolume((now.volume + 0.1).min(1.0)));
        }
        if cmd && pressed(Key::ArrowDown) {
            self.engine.send(Cmd::SetVolume((now.volume - 0.1).max(0.0)));
        }
        if !typing && !cmd && pressed(Key::M) {
            self.toggle_mute();
        }
        if cmd && pressed(Key::S) {
            self.engine.send(Cmd::ToggleShuffle);
        }
        if cmd && pressed(Key::R) {
            self.engine.send(Cmd::CycleRepeat);
        }
        if cmd
            && pressed(Key::L)
            && let Some(t) = now.track
        {
            self.engine.send(Cmd::ToggleLike(t));
        }
        if cmd && (pressed(Key::K) || pressed(Key::F)) {
            self.search_focus = true;
            if self.rail && self.nav.cur != Route::Search {
                self.go(Route::Search);
            }
        }
        if cmd && pressed(Key::N) {
            self.dialog = Some(kit::dialog::Dialog::new_playlist(self.new_local_name(), Vec::new()));
        }
        if cmd && pressed(Key::Comma) {
            self.go(Route::Settings);
        }
        // Geri/ileri: ⌘[ ⌘], Alt+ok, farenin yan tuşları.
        if (cmd && pressed(Key::OpenBracket)) || (i.modifiers.alt && pressed(Key::ArrowLeft)) || i.pointer.button_pressed(PointerButton::Extra1) {
            self.back();
        }
        if (cmd && pressed(Key::CloseBracket)) || (i.modifiers.alt && pressed(Key::ArrowRight)) || i.pointer.button_pressed(PointerButton::Extra2) {
            self.forward();
        }
        if !typing && pressed(Key::Escape) && matches!(self.nav.cur, Route::NowPlaying | Route::Queue) {
            self.back();
        }
    }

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
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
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
        self.demo_hook();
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

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.engine.shutdown(std::time::Duration::from_millis(800));
    }
}
