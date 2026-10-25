//! egui arayüzü. Durumu motordan okur, kullanıcı eylemlerini `Cmd` olarak yollar.
//!
//! Her tema bir yerleşimdir (`layouts/`): kendi kenar çubuğu, üst çubuğu, ana sayfası ve
//! oynatıcısıyla tam bir istemci. Ortak sayfalar (`pages`) ve çizim parçaları (`widgets`)
//! temanın renkleriyle her yerleşimin içine oturur.

mod chrome;
mod data;
pub(crate) mod detail;
mod settings;
pub(crate) mod images;
mod layouts;
mod nav;
mod pages;
mod skin;
mod widgets;

use std::collections::{HashMap, HashSet};

use eframe::egui::{self, Color32, Key, PointerButton, TextureHandle};
pub use nav::Route;

use crate::{
    engine::{Cmd, Handle},
    model::{ListId, Source, Track},
    theme::{LayoutKind, Theme, hex},
};

/// Bellekte tutulacak en fazla kapak sayısı; fazlası unutulur (RAM sabit kalsın diye).
const MAX_IMAGES: usize = 400;

pub struct App {
    pub(crate) engine: Handle,
    _rt: tokio::runtime::Runtime,
    _stream: rodio::OutputStream,
    pub(crate) nav: nav::Nav,
    pub(crate) search: String,
    /// Arama kutusuna odak iste (kenar çubuğundaki arama düğmeleri).
    pub(crate) search_focus: bool,
    pub(crate) filter: String,
    pub(crate) themes: Vec<Theme>,
    pub(crate) theme: usize,
    requested_meta: HashSet<String>,
    requested_art: HashSet<String>,
    /// Bellekteki görseller ve en son çizildikleri kare (LRU).
    images: HashMap<String, u64>,
    pub(crate) seek_drag: Option<f32>,
    /// Kütüphane sayfasında adı düzenlenen karışık playlist.
    pub(crate) renaming: Option<(i64, String)>,
    /// Arama sayfasında kaynak süzgeci (None = hepsi).
    pub(crate) search_source: Option<Source>,
    /// Kapaktan üretilen bulanık arka plan dokusu (nesil, doku).
    backdrop_tex: Option<(u64, TextureHandle)>,
    /// egui görünümüne en son uygulanan vurgu; değişince yeniden uygulanır.
    applied_accent: Option<Color32>,
    // ---- yerleşimlere özgü durum ----
    /// Gece: sağdaki yüzen Etkinlik paneli.
    pub(crate) show_activity: bool,
    /// Gece dışındaki temalarda zil/arkadaş düğmesinin açtığı açılır pencere.
    pub(crate) friends_pop: bool,
    /// Cam: sağdaki "Şimdi çalıyor" paneli açık mı (kalıcı).
    pub(crate) now_panel: bool,
    /// Chill: soldaki listeyi daralt.
    pub(crate) collapsed: bool,
    /// Muzes üst sekmesi ve kahraman bandının hangi listede olduğu.
    pub(crate) muzes_tab: usize,
    pub(crate) hero_index: usize,
    /// Sessize alınmadan önceki ses seviyesi.
    pub(crate) muted_from: Option<f32>,
    pub(crate) focus: layouts::focus::FocusState,
    /// Radyo: ses düğmesini sürüklerken başlangıç değeri.
    pub(crate) knob_drag: Option<(f32, f32)>,
    /// Radyo teması: cihaz gövdesinin döşenen gürültü dokusu (bir kez üretilir).
    pub(crate) noise_tex: Option<TextureHandle>,
    /// Albüm önbelleği: (beğenilerdeki yüklü parça sayısı, albümler).
    albums_cache: Option<(usize, std::rc::Rc<Vec<data::AlbumInfo>>)>,
    /// Geliştirme: `SOUNDIFY_SHOT=yol.png` verilirse açılıştan 8 sn sonra pencerenin görüntüsünü kaydeder.
    shot: Option<(std::path::PathBuf, std::time::Instant)>,
    /// Geliştirme: `SOUNDIFY_DEMO_PLAY` verilirse beğeniler yüklenince kısık sesle çalmaya başlar.
    demo_play: bool,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        engine: Handle,
        rt: tokio::runtime::Runtime,
        stream: rodio::OutputStream,
    ) -> Self {
        crate::fonts::install(&cc.egui_ctx);
        // Ağdan görseller: sınırlı eşzamanlılık + disk önbelleği (bkz. images.rs).
        cc.egui_ctx.add_bytes_loader(std::sync::Arc::new(images::CachedHttpLoader::new(rt.handle().clone())));
        // Şimdilik yalnız Gece ve Cam: diğer yerleşimler (Chill, Muzes, Radyo, Odak) kodda
        // duruyor ama Spotify/SoundCloud özellikleri tamamlanana dek seçilemez.
        let mut themes = Theme::load_all();
        themes.retain(|t| matches!(t.layout, LayoutKind::Gece | LayoutKind::Glass));
        // Geliştirme: SOUNDIFY_THEME kayıtlı temayı bu oturum için geçersiz kılar.
        let saved = std::env::var("SOUNDIFY_THEME")
            .unwrap_or_else(|_| std::fs::read_to_string(crate::config_dir().join("theme")).unwrap_or_default());
        let theme = themes.iter().position(|t| t.name == saved.trim()).unwrap_or(0);
        themes[theme].apply(&cc.egui_ctx, None);
        let start = match std::env::var("SOUNDIFY_ROUTE").as_deref() {
            Ok("library") => Route::Library,
            Ok("stats") => Route::Stats,
            Ok("settings") => Route::Settings,
            Ok("now") => Route::NowPlaying,
            Ok("liked") => Route::List(ListId::Liked(Source::Spotify)),
            Ok("albums") => Route::Albums,
            _ => Route::Home,
        };
        let mut app = Self {
            engine,
            _rt: rt,
            _stream: stream,
            nav: nav::Nav::new(start),
            search: String::new(),
            search_focus: false,
            filter: String::new(),
            themes,
            theme,
            requested_meta: HashSet::new(),
            requested_art: HashSet::new(),
            images: HashMap::new(),
            seek_drag: None,
            renaming: None,
            search_source: None,
            backdrop_tex: None,
            applied_accent: None,
            show_activity: true,
            friends_pop: false,
            now_panel: false,
            collapsed: false,
            muzes_tab: 1,
            hero_index: 0,
            muted_from: None,
            focus: layouts::focus::FocusState::default(),
            knob_drag: None,
            noise_tex: None,
            albums_cache: None,
            shot: std::env::var_os("SOUNDIFY_SHOT").map(|p| (p.into(), std::time::Instant::now())),
            demo_play: std::env::var_os("SOUNDIFY_DEMO_PLAY").is_some(),
        };
        app.now_panel = app.engine.db.get("cam_panel").ok().flatten().as_deref() == Some("1");
        app.engine.send(Cmd::LoadList(ListId::Recent));
        app.engine.send(Cmd::LoadList(ListId::Top));
        app
    }

    pub(crate) fn t(&self) -> &Theme {
        &self.themes[self.theme]
    }

    pub(crate) fn source_color(&self, s: Source) -> Color32 {
        match s {
            Source::Spotify => hex(&self.t().spotify),
            Source::SoundCloud => hex(&self.t().soundcloud),
        }
    }

    pub(crate) fn text_color(&self) -> Color32 {
        hex(&self.t().text)
    }

    pub(crate) fn subtext(&self) -> Color32 {
        hex(&self.t().subtext)
    }

    /// Bir sayfaya git; liste sayfasıysa ve henüz yüklenmediyse yüklemeyi başlat.
    pub(crate) fn go(&mut self, r: Route) {
        match &r {
            Route::List(id) => {
                self.ensure_list(id);
                self.filter.clear();
            }
            Route::Home => {
                self.engine.send(Cmd::LoadList(ListId::Recent));
                self.engine.send(Cmd::LoadList(ListId::Top));
            }
            Route::Stats => self.engine.send(Cmd::LoadList(ListId::Top)),
            Route::Albums | Route::Artists => {
                self.ensure_list(&ListId::Liked(Source::Spotify));
                self.ensure_list(&ListId::Liked(Source::SoundCloud));
            }
            // Servis sayfaları: anahtar servise aitse çek ("ad:" kimliksiz, sadece kütüphane).
            Route::Artist(key) => {
                if !key.starts_with("ad:") {
                    self.engine.send(Cmd::LoadArtist(key.clone()));
                }
            }
            Route::Album(key) => {
                let track = if key.starts_with("spotify:album:") {
                    None
                } else {
                    self.albums().iter().find(|a| a.key == *key).and_then(|a| a.tracks.iter().find(|t| t.source == Source::Spotify).map(|t| t.id.clone()))
                };
                if key.starts_with("spotify:album:") || track.is_some() {
                    self.engine.send(Cmd::LoadAlbum { key: key.clone(), track });
                }
            }
            _ => {}
        }
        self.nav.go(r);
    }

    pub(crate) fn ensure_list(&self, id: &ListId) {
        let needs = {
            let st = self.engine.state.lock().unwrap();
            // Yerel listeler her açılışta tazelenir (geçmiş ve karışık listeler sık değişir).
            let local = matches!(id, ListId::Local(_) | ListId::Recent | ListId::Top);
            !matches!(id, ListId::Search | ListId::Radio)
                && (local || st.lists.get(id).is_none_or(|l| l.tracks.is_empty() && !l.loading))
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

    pub(crate) fn list_title(&self, id: &ListId) -> String {
        let st = self.engine.state.lock().unwrap();
        match id {
            ListId::Liked(Source::Spotify) => "Beğenilen Şarkılar".into(),
            ListId::Liked(Source::SoundCloud) => "SoundCloud Beğenileri".into(),
            ListId::Search => format!("“{}”", self.search),
            ListId::Playlist(_, pid) => st.playlists.iter().find(|p| &p.id == pid).map(|p| p.name.clone()).unwrap_or_default(),
            ListId::Local(pid) => st.local_playlists.iter().find(|p| p.id == *pid).map(|p| p.name.clone()).unwrap_or_default(),
            ListId::Recent => "Son çalınanlar".into(),
            ListId::Top => "En çok dinlediklerin".into(),
            ListId::Radio => "Radyo".into(),
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::Space)) {
            self.engine.send(Cmd::TogglePlay);
        }
        // Geri/ileri: Cmd/Ctrl + [ ], Alt + ok, farenin yan tuşları. Arama: Cmd/Ctrl + K.
        let (back, fwd, find) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            (
                (cmd && i.key_pressed(Key::OpenBracket))
                    || (i.modifiers.alt && i.key_pressed(Key::ArrowLeft))
                    || i.pointer.button_pressed(PointerButton::Extra1),
                (cmd && i.key_pressed(Key::CloseBracket))
                    || (i.modifiers.alt && i.key_pressed(Key::ArrowRight))
                    || i.pointer.button_pressed(PointerButton::Extra2),
                cmd && i.key_pressed(Key::K),
            )
        });
        if back {
            self.nav.back();
        }
        if fwd {
            self.nav.forward();
        }
        if find {
            self.search_focus = true;
        }
    }

    fn demo_hook(&mut self) {
        if !self.demo_play {
            return;
        }
        let ready = self
            .engine
            .state
            .lock()
            .unwrap()
            .lists
            .get(&ListId::Liked(Source::Spotify))
            .is_some_and(|l| !l.tracks.is_empty());
        if ready {
            self.demo_play = false;
            self.engine.send(Cmd::SetVolume(0.12));
            self.engine.send(Cmd::PlayFrom(ListId::Liked(Source::Spotify), 0));
        }
    }

    fn screenshot_hook(&mut self, ctx: &egui::Context) {
        if let Some((path, at)) = &self.shot {
            if at.elapsed().as_secs() >= 8 {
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

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.screenshot_hook(&ctx);
        self.demo_hook();
        self.sync_skin(&ctx);
        self.shortcuts(&ctx);
        self.render_layout(ui);

        // Çalarken ilerleme akıcı kalsın; animasyonlu temalar (Odak) kendi isteğini yapar.
        // Dururken hiç yeniden çizme (CPU ~0).
        if self.engine.state.lock().unwrap().playing {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}
