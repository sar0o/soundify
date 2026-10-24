//! egui arayüzü. Durumu motordan okur, kullanıcı eylemlerini `Cmd` olarak yollar.
//!
//! Bileşenler ayrı dosyalarda `impl App` blokları: kenar çubuğu, parça tablosu, oynatıcı,
//! kuyruk, sayfalar. Yerleşim (hangi bileşen nerede) `shell`'de; tema motoru farklı
//! yerleşimleri aynı bileşenlerle kurar.

mod nav;
mod pages;
mod player;
mod queue;
mod sidebar;
mod skin;
mod tracks;

use std::collections::{HashSet, VecDeque};

use eframe::egui::{self, Color32, Key, PointerButton, RichText, Sense, TextureHandle, Vec2};
pub use nav::Route;

use crate::{
    engine::{Cmd, Handle},
    icons::{self, Icon},
    model::{ListId, Source, Track},
    theme::{Theme, hex},
};

/// Bellekte tutulacak en fazla kapak sayısı; fazlası unutulur (RAM sabit kalsın diye).
const MAX_IMAGES: usize = 160;

pub struct App {
    pub(crate) engine: Handle,
    _rt: tokio::runtime::Runtime,
    _stream: rodio::OutputStream,
    pub(crate) nav: nav::Nav,
    pub(crate) search: String,
    pub(crate) filter: String,
    pub(crate) show_queue: bool,
    pub(crate) themes: Vec<Theme>,
    pub(crate) theme: usize,
    requested_meta: HashSet<String>,
    images: VecDeque<String>,
    pub(crate) seek_drag: Option<f32>,
    /// Kütüphane sayfasında adı düzenlenen karışık playlist.
    pub(crate) renaming: Option<(i64, String)>,
    /// Arama sayfasında kaynak süzgeci (None = hepsi).
    pub(crate) search_source: Option<Source>,
    /// Kapaktan üretilen bulanık arka plan dokusu (nesil, doku).
    backdrop_tex: Option<(u64, TextureHandle)>,
    /// egui görünümüne en son uygulanan vurgu; değişince yeniden uygulanır.
    applied_accent: Option<Color32>,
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
        let themes = Theme::load_all();
        // Geliştirme: SOUNDIFY_THEME kayıtlı temayı bu oturum için geçersiz kılar.
        let saved = std::env::var("SOUNDIFY_THEME")
            .unwrap_or_else(|_| std::fs::read_to_string(crate::config_dir().join("theme")).unwrap_or_default());
        let theme = themes.iter().position(|t| t.name == saved.trim()).unwrap_or(0);
        themes[theme].apply(&cc.egui_ctx, None);
        // Geliştirme: belirli bir sayfayla açılış (ekran görüntüsü almak için).
        let start = match std::env::var("SOUNDIFY_ROUTE").as_deref() {
            Ok("library") => Route::Library,
            Ok("stats") => Route::Stats,
            Ok("settings") => Route::Settings,
            Ok("now") => Route::NowPlaying,
            Ok("liked") => Route::List(ListId::Liked(Source::Spotify)),
            _ => Route::Home,
        };
        Self {
            engine,
            _rt: rt,
            _stream: stream,
            nav: nav::Nav::new(start),
            search: String::new(),
            filter: String::new(),
            show_queue: false,
            themes,
            theme,
            requested_meta: HashSet::new(),
            images: VecDeque::new(),
            seek_drag: None,
            renaming: None,
            search_source: None,
            backdrop_tex: None,
            applied_accent: None,
            shot: std::env::var_os("SOUNDIFY_SHOT").map(|p| (p.into(), std::time::Instant::now())),
            demo_play: std::env::var_os("SOUNDIFY_DEMO_PLAY").is_some(),
        }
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

    pub(crate) fn subtext(&self) -> Color32 {
        hex(&self.t().subtext)
    }

    /// Kapak göster; görünen kapakları sırayla takip edip en eskileri bellekten at.
    pub(crate) fn cover(&mut self, ui: &mut egui::Ui, url: Option<&str>, size: f32) -> egui::Response {
        match url {
            Some(url) => {
                if !self.images.iter().any(|u| u == url) {
                    self.images.push_back(url.to_string());
                    if self.images.len() > MAX_IMAGES {
                        if let Some(old) = self.images.pop_front() {
                            ui.ctx().forget_image(&old);
                        }
                    }
                }
                ui.add(egui::Image::new(url).fit_to_exact_size(Vec2::splat(size)).corner_radius(4).sense(Sense::click()))
            }
            None => {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
                ui.painter().rect_filled(r, 4, hex(&self.t().surface));
                resp
            }
        }
    }

    /// Bir sayfaya git; liste sayfasıysa ve henüz yüklenmediyse yüklemeyi başlat.
    pub(crate) fn go(&mut self, r: Route) {
        if let Route::List(id) = &r {
            self.ensure_list(id);
            self.filter.clear();
        }
        if r == Route::Home {
            self.engine.send(Cmd::LoadList(ListId::Recent));
            self.engine.send(Cmd::LoadList(ListId::Top));
        }
        if r == Route::Stats {
            self.engine.send(Cmd::LoadList(ListId::Top));
        }
        self.nav.go(r);
    }

    pub(crate) fn ensure_list(&self, id: &ListId) {
        let needs = {
            let st = self.engine.state.lock().unwrap();
            // Yerel listeler her açılışta tazelenir (geçmiş ve karışık listeler sık değişir).
            let local = matches!(id, ListId::Local(_) | ListId::Recent | ListId::Top);
            !matches!(id, ListId::Search) && (local || st.lists.get(id).is_none_or(|l| l.tracks.is_empty() && !l.loading))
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

    pub(crate) fn list_title(&self, id: &ListId) -> String {
        let st = self.engine.state.lock().unwrap();
        match id {
            ListId::Liked(Source::Spotify) => "Spotify — Beğenilenler".into(),
            ListId::Liked(Source::SoundCloud) => "SoundCloud — Beğeniler".into(),
            ListId::Search => format!("Arama: {}", self.search),
            ListId::Playlist(_, pid) => st.playlists.iter().find(|p| &p.id == pid).map(|p| p.name.clone()).unwrap_or_default(),
            ListId::Local(pid) => st.local_playlists.iter().find(|p| p.id == *pid).map(|p| p.name.clone()).unwrap_or_default(),
            ListId::Recent => "Son çalınanlar".into(),
            ListId::Top => "En çok dinlediklerin".into(),
        }
    }

    /// Sağ tık menüsünün ortak kısmı: kuyruk ve karışık playlist'lere ekleme.
    pub(crate) fn track_menu(&self, ui: &mut egui::Ui, track: &Track) {
        if ui.button("Sıradaki olarak çal").clicked() {
            self.engine.send(Cmd::PlayNext(track.clone()));
            ui.close();
        }
        if ui.button("Kuyruğa ekle").clicked() {
            self.engine.send(Cmd::Enqueue(track.clone()));
            ui.close();
        }
        let locals = self.engine.state.lock().unwrap().local_playlists.clone();
        ui.menu_button("Karışık playlist'e ekle", |ui| {
            for p in &locals {
                if ui.button(&p.name).clicked() {
                    self.engine.send(Cmd::AddToLocal(p.id, vec![track.clone()]));
                    ui.close();
                }
            }
            if !locals.is_empty() {
                ui.separator();
            }
            if ui.button("+ Yeni karışık playlist").clicked() {
                let name = format!("Karışık playlist {}", locals.len() + 1);
                self.engine.send(Cmd::CreateLocal { name, add: vec![track.clone()] });
                ui.close();
            }
        });
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let sub = self.subtext();
            let text = hex(&self.t().text);
            let col = |on: bool| if on { text } else { sub.gamma_multiply(0.5) };
            if icons::button(ui, Icon::Back, 28.0, col(self.nav.can_back()), None).on_hover_text("Geri").clicked() {
                self.nav.back();
            }
            if icons::button(ui, Icon::Forward, 28.0, col(self.nav.can_forward()), None).on_hover_text("İleri").clicked() {
                self.nav.forward();
            }
            ui.add_space(8.0);
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Spotify + SoundCloud'da ara…  (Enter)")
                    .desired_width(420.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !self.search.trim().is_empty() {
                self.engine.send(Cmd::Search(self.search.clone()));
                self.go(Route::Search);
            }
        });
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::Space)) {
            self.engine.send(Cmd::TogglePlay);
        }
        // Geri/ileri: Cmd/Ctrl + [ ], Alt + ok, farenin yan tuşları.
        let (back, fwd) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            (
                (cmd && i.key_pressed(Key::OpenBracket))
                    || (i.modifiers.alt && i.key_pressed(Key::ArrowLeft))
                    || i.pointer.button_pressed(PointerButton::Extra1),
                (cmd && i.key_pressed(Key::CloseBracket))
                    || (i.modifiers.alt && i.key_pressed(Key::ArrowRight))
                    || i.pointer.button_pressed(PointerButton::Extra2),
            )
        });
        if back {
            self.nav.back();
        }
        if fwd {
            self.nav.forward();
        }
    }

    /// Klasik yerleşim: üst çubuk, sol kenar, orta sayfa, alt oynatıcı, isteğe bağlı sağ kuyruk.
    /// Pencere arka planı temadan; paneller saydam çerçeveli, yüzeylerini malzeme çiziyor.
    fn shell(&mut self, ui: &mut egui::Ui) {
        let screen = ui.max_rect();
        self.paint_background(ui.painter(), screen);

        egui::Panel::top("ust").frame(Self::clear_frame(8)).show(ui, |ui| self.top_bar(ui));

        egui::Panel::bottom("oynatici").exact_size(84.0).frame(Self::clear_frame(10)).show(ui, |ui| {
            self.paint_surface(ui.painter(), ui.max_rect().expand(10.0), screen, false);
            self.player_bar(ui);
        });

        egui::Panel::left("kenar").resizable(true).default_size(230.0).frame(Self::clear_frame(10)).show(ui, |ui| {
            self.paint_surface(ui.painter(), ui.max_rect().expand(10.0), screen, false);
            self.sidebar(ui);
        });

        if self.show_queue {
            egui::Panel::right("kuyruk").resizable(true).default_size(280.0).frame(Self::clear_frame(10)).show(ui, |ui| {
                self.paint_surface(ui.painter(), ui.max_rect().expand(10.0), screen, false);
                self.queue_panel(ui);
            });
        }

        egui::CentralPanel::default().frame(Self::clear_frame(12)).show(ui, |ui| self.page(ui));
    }

    fn page(&mut self, ui: &mut egui::Ui) {
        match self.nav.cur.clone() {
            Route::Home => self.home_page(ui),
            Route::Search => self.search_page(ui),
            Route::Library => self.library_page(ui),
            Route::List(id) => self.list_page(ui, &id),
            Route::NowPlaying => self.now_playing_page(ui),
            Route::Stats => self.stats_page(ui),
            Route::Settings => self.settings_page(ui),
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
        self.shell(ui);

        // Çalarken ilerleme çubuğu akıcı kalsın; dururken hiç yeniden çizme (CPU ~0).
        if self.engine.state.lock().unwrap().playing {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }
}

/// Bölüm başlığı: küçük, harf aralıklı.
pub(crate) fn section(ui: &mut egui::Ui, text: &str, color: Color32) {
    ui.add_space(10.0);
    ui.label(RichText::new(text).small().strong().color(color));
    ui.add_space(4.0);
}
