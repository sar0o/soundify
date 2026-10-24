//! egui arayüzü. Durumu motordan okur, kullanıcı eylemlerini `Cmd` olarak yollar.

use std::collections::{HashSet, VecDeque};

use eframe::egui::{self, Align, Color32, Key, Layout, RichText, Sense, Vec2};

use crate::{
    engine::{Cmd, Conn, Handle},
    icons::{self, Icon},
    model::{ListId, Source, Track, fmt_duration},
    queue::Repeat,
    theme::{Theme, hex},
};

const ROW_H: f32 = 40.0;
/// Bellekte tutulacak en fazla kapak sayısı; fazlası unutulur (RAM sabit kalsın diye).
const MAX_IMAGES: usize = 160;

pub struct App {
    engine: Handle,
    _rt: tokio::runtime::Runtime,
    _stream: rodio::OutputStream,
    current: ListId,
    search: String,
    filter: String,
    show_queue: bool,
    themes: Vec<Theme>,
    theme: usize,
    requested_meta: HashSet<String>,
    images: VecDeque<String>,
    seek_drag: Option<f32>,
    /// Geliştirme: `SOUNDIFY_SHOT=yol.png` verilirse açılıştan 8 sn sonra pencerenin görüntüsünü kaydeder.
    shot: Option<(std::path::PathBuf, std::time::Instant)>,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        engine: Handle,
        rt: tokio::runtime::Runtime,
        stream: rodio::OutputStream,
    ) -> Self {
        let themes = Theme::load_all();
        let saved = std::fs::read_to_string(crate::config_dir().join("theme")).unwrap_or_default();
        let theme = themes.iter().position(|t| t.name == saved.trim()).unwrap_or(0);
        themes[theme].apply(&cc.egui_ctx);
        Self {
            engine,
            _rt: rt,
            _stream: stream,
            current: ListId::Liked(Source::Spotify),
            search: String::new(),
            filter: String::new(),
            show_queue: false,
            themes,
            theme,
            requested_meta: HashSet::new(),
            images: VecDeque::new(),
            seek_drag: None,
            shot: std::env::var_os("SOUNDIFY_SHOT").map(|p| (p.into(), std::time::Instant::now())),
        }
    }

    fn t(&self) -> &Theme {
        &self.themes[self.theme]
    }

    fn source_color(&self, s: Source) -> Color32 {
        match s {
            Source::Spotify => hex(&self.t().spotify),
            Source::SoundCloud => hex(&self.t().soundcloud),
        }
    }

    /// Kapak göster; görünen kapakları sırayla takip edip en eskileri bellekten at.
    fn cover(&mut self, ui: &mut egui::Ui, url: Option<&str>, size: f32) {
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
                ui.add(egui::Image::new(url).fit_to_exact_size(Vec2::splat(size)).corner_radius(4));
            }
            None => {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
                ui.painter().rect_filled(r, 4, hex(&self.t().surface));
            }
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let state = self.engine.state.clone();
        let st = state.lock().unwrap();
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            // Açık temada C koyu, koyu temada açık çizilmiş işaret.
            let logo = if self.t().is_light() {
                egui::Image::from_bytes("bytes://soundify-mark-dark.png", include_bytes!("../assets/mark-dark-96.png"))
            } else {
                egui::Image::from_bytes("bytes://soundify-mark.png", include_bytes!("../assets/mark-96.png"))
            };
            ui.add(logo.fit_to_exact_size(Vec2::splat(30.0)));
            ui.label(RichText::new("Soundify").size(22.0).strong());
        });
        ui.add_space(6.0);
        for (src, conn) in [(Source::Spotify, &st.spotify), (Source::SoundCloud, &st.soundcloud)] {
            let (txt, col) = match conn {
                Conn::Connecting => ("bağlanıyor…".to_string(), hex(&self.t().subtext)),
                Conn::Ready => ("bağlı".to_string(), self.source_color(src)),
                Conn::Failed(e) => (format!("hata: {e}"), Color32::from_rgb(230, 90, 90)),
            };
            ui.horizontal(|ui| {
                icons::dot(ui, self.source_color(src));
                ui.label(RichText::new(format!("{} — {txt}", src.label())).small().color(col));
            });
        }
        ui.separator();

        let nav = |ui: &mut egui::Ui, id: ListId, label: String, color: Color32, current: &mut ListId| {
            let sel = *current == id;
            let resp = ui.horizontal(|ui| {
                icons::dot(ui, color);
                ui.selectable_label(sel, label)
            });
            if resp.inner.clicked() {
                *current = id;
            }
        };
        let mut current = self.current.clone();
        ui.label(RichText::new("KÜTÜPHANE").small().color(hex(&self.t().subtext)));
        nav(ui, ListId::Liked(Source::Spotify), "Beğenilenler".into(), self.source_color(Source::Spotify), &mut current);
        nav(ui, ListId::Liked(Source::SoundCloud), "Beğeniler".into(), self.source_color(Source::SoundCloud), &mut current);
        nav(ui, ListId::Search, "Arama sonuçları".into(), hex(&self.t().accent), &mut current);
        ui.add_space(6.0);
        ui.label(RichText::new("PLAYLİSTLER").small().color(hex(&self.t().subtext)));
        let playlists = st.playlists.clone();
        drop(st);
        egui::ScrollArea::vertical().auto_shrink(false).max_height(ui.available_height() - 40.0).show(ui, |ui| {
            for p in &playlists {
                nav(ui, ListId::Playlist(p.source, p.id.clone()), p.name.clone(), self.source_color(p.source), &mut current);
            }
        });
        if current != self.current {
            self.select_list(current);
        }

        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            let before = self.theme;
            egui::ComboBox::from_id_salt("tema")
                .selected_text(format!("Tema: {}", self.t().name))
                .show_ui(ui, |ui| {
                    for (i, t) in self.themes.iter().enumerate() {
                        ui.selectable_value(&mut self.theme, i, &t.name);
                    }
                });
            if before != self.theme {
                self.themes[self.theme].apply(ui.ctx());
                let _ = std::fs::write(crate::config_dir().join("theme"), &self.themes[self.theme].name);
            }
        });
    }

    fn select_list(&mut self, id: ListId) {
        self.filter.clear();
        let needs_load = {
            let st = self.engine.state.lock().unwrap();
            !matches!(id, ListId::Search) && st.lists.get(&id).is_none_or(|l| l.tracks.is_empty() && !l.loading)
        };
        if needs_load {
            self.engine.send(Cmd::LoadList(id.clone()));
        }
        self.current = id;
    }

    fn list_title(&self) -> String {
        match &self.current {
            ListId::Liked(Source::Spotify) => "Spotify — Beğenilenler".into(),
            ListId::Liked(Source::SoundCloud) => "SoundCloud — Beğeniler".into(),
            ListId::Search => format!("Arama: {}", self.search),
            ListId::Playlist(_, id) => {
                let st = self.engine.state.lock().unwrap();
                st.playlists.iter().find(|p| &p.id == id).map(|p| p.name.clone()).unwrap_or_default()
            }
        }
    }

    fn track_list(&mut self, ui: &mut egui::Ui) {
        let state = self.engine.state.clone();
        let (tracks, loading, error, now) = {
            let st = state.lock().unwrap();
            let l = st.lists.get(&self.current);
            (
                l.map(|l| l.tracks.clone()).unwrap_or_default(),
                l.is_some_and(|l| l.loading),
                l.and_then(|l| l.error.clone()),
                st.queue.current().map(|t| (t.source, t.id.clone())),
            )
        };

        ui.horizontal(|ui| {
            ui.heading(self.list_title());
            ui.label(RichText::new(format!("{} parça", tracks.len())).color(hex(&self.t().subtext)));
            if loading {
                ui.spinner();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Listede süz…").desired_width(180.0));
            });
        });
        if let Some(e) = error {
            ui.colored_label(Color32::from_rgb(230, 90, 90), e);
        }
        ui.add_space(4.0);

        // Süzgeç: sadece meta verisi yüklenmiş satırlarda anlamlı.
        let f = self.filter.to_lowercase();
        let rows: Vec<usize> = (0..tracks.len())
            .filter(|&i| f.is_empty() || {
                let t = &tracks[i];
                t.title.to_lowercase().contains(&f) || t.artist.to_lowercase().contains(&f)
            })
            .collect();

        let mut missing: Vec<String> = Vec::new();
        let subtext = hex(&self.t().subtext);
        let accent = hex(&self.t().accent);
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, ROW_H, rows.len(), |ui, range| {
            for &i in &rows[range] {
                let t = &tracks[i];
                if !t.is_loaded() && !self.requested_meta.contains(&t.id) {
                    missing.push(t.id.clone());
                }
                let playing_this = now.as_ref().is_some_and(|(s, id)| *s == t.source && *id == t.id);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(rect, 6, hex(&self.t().surface));
                }
                let mut row = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(8.0, 4.0))).layout(Layout::left_to_right(Align::Center)));
                row.label(RichText::new(format!("{:>4}", i + 1)).monospace().color(subtext));
                icons::dot(&mut row, self.source_color(t.source));
                self.cover(&mut row, t.artwork.as_deref(), 32.0);
                let title = if t.is_loaded() { t.title.clone() } else { "…".into() };
                row.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let mut rt = RichText::new(title);
                    if playing_this {
                        rt = rt.color(accent).strong();
                    }
                    ui.add(egui::Label::new(rt).truncate());
                    ui.add(egui::Label::new(RichText::new(&t.artist).small().color(subtext)).truncate());
                });
                row.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if t.duration_ms > 0 {
                        ui.label(RichText::new(fmt_duration(t.duration_ms)).color(subtext));
                    }
                });

                if resp.double_clicked() {
                    self.engine.send(Cmd::PlayFrom(self.current.clone(), i));
                }
                let t2 = t.clone();
                resp.context_menu(|ui| {
                    if ui.button("Çal").clicked() {
                        self.engine.send(Cmd::PlayFrom(self.current.clone(), i));
                        ui.close();
                    }
                    if ui.button("Sıradaki olarak çal").clicked() {
                        self.engine.send(Cmd::PlayNext(t2.clone()));
                        ui.close();
                    }
                    if ui.button("Kuyruğa ekle").clicked() {
                        self.engine.send(Cmd::Enqueue(t2.clone()));
                        ui.close();
                    }
                });
            }
        });
        if !missing.is_empty() {
            self.requested_meta.extend(missing.iter().cloned());
            self.engine.send(Cmd::NeedMeta(missing));
        }
    }

    fn player_bar(&mut self, ui: &mut egui::Ui) {
        let state = self.engine.state.clone();
        let (track, playing, buffering, pos, volume, shuffle, repeat, toast) = {
            let st = state.lock().unwrap();
            (
                st.queue.current().cloned(),
                st.playing,
                st.buffering,
                st.position_ms(),
                st.volume,
                st.queue.shuffle,
                st.queue.repeat,
                st.toast.as_ref().map(|(m, _)| m.clone()),
            )
        };
        let accent = hex(&self.t().accent);
        let subtext = hex(&self.t().subtext);

        ui.columns(3, |cols| {
            // Sol: çalan parça
            cols[0].horizontal(|ui| {
                if let Some(t) = &track {
                    self.cover(ui, t.artwork.as_deref(), 56.0);
                    ui.vertical(|ui| {
                        ui.add_space(8.0);
                        ui.add(egui::Label::new(RichText::new(if t.is_loaded() { &t.title } else { "…" }).strong()).truncate());
                        ui.horizontal(|ui| {
                            icons::dot(ui, self.source_color(t.source));
                            ui.add(egui::Label::new(RichText::new(&t.artist).small().color(subtext)).truncate());
                        });
                    });
                }
            });

            // Orta: kontroller + ilerleme
            let ui = &mut cols[1];
            ui.vertical_centered(|ui| {
                ui.horizontal(|ui| {
                    let w = 26.0 * 2.0 + 28.0 * 2.0 + 38.0 + 4.0 * 8.0;
                    ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                    let tint = |on: bool| if on { accent } else { subtext };
                    let text = hex(&self.t().text);
                    if icons::button(ui, Icon::Shuffle, 26.0, tint(shuffle), None).on_hover_text("Karıştır").clicked() {
                        self.engine.send(Cmd::ToggleShuffle);
                    }
                    if icons::button(ui, Icon::Prev, 28.0, text, None).clicked() {
                        self.engine.send(Cmd::Prev);
                    }
                    let icon = if buffering { Icon::Wait } else if playing { Icon::Pause } else { Icon::Play };
                    if icons::button(ui, icon, 38.0, hex(&self.t().bg), Some(text)).clicked() {
                        self.engine.send(Cmd::TogglePlay);
                    }
                    if icons::button(ui, Icon::Next, 28.0, text, None).clicked() {
                        self.engine.send(Cmd::Next);
                    }
                    let (ri, rh) = match repeat {
                        Repeat::Off => (Icon::Repeat, "Tekrar: kapalı"),
                        Repeat::All => (Icon::Repeat, "Tekrar: liste"),
                        Repeat::One => (Icon::RepeatOne, "Tekrar: tek parça"),
                    };
                    if icons::button(ui, ri, 26.0, tint(repeat != Repeat::Off), None).on_hover_text(rh).clicked() {
                        self.engine.send(Cmd::CycleRepeat);
                    }
                });
                let dur = track.as_ref().map(|t| t.duration_ms).unwrap_or(0).max(1);
                ui.horizontal(|ui| {
                    let shown = self.seek_drag.map(|f| (f as f64 * dur as f64) as u64).unwrap_or(pos.min(dur));
                    ui.label(RichText::new(fmt_duration(shown)).small().color(subtext));
                    let mut frac = self.seek_drag.unwrap_or((pos as f32 / dur as f32).min(1.0));
                    ui.spacing_mut().slider_width = (ui.available_width() - 44.0).max(60.0);
                    let r = ui.add(egui::Slider::new(&mut frac, 0.0..=1.0).show_value(false));
                    if r.dragged() {
                        self.seek_drag = Some(frac);
                    }
                    if r.drag_stopped() || (r.clicked() && self.seek_drag.is_none()) {
                        self.engine.send(Cmd::Seek((frac as f64 * dur as f64) as u64));
                        self.seek_drag = None;
                    }
                    ui.label(RichText::new(fmt_duration(dur)).small().color(subtext));
                });
            });

            // Sağ: ses + kuyruk
            cols[2].with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.selectable_label(self.show_queue, "Kuyruk").clicked() {
                    self.show_queue = !self.show_queue;
                }
                let mut v = volume;
                ui.spacing_mut().slider_width = 100.0;
                if ui.add(egui::Slider::new(&mut v, 0.0..=1.0).show_value(false)).changed() {
                    self.engine.send(Cmd::SetVolume(v));
                }
                let (vr, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                icons::paint(ui.painter(), vr, Icon::Volume, subtext);
                if let Some(msg) = &toast {
                    ui.add(egui::Label::new(RichText::new(msg).small().color(Color32::from_rgb(240, 160, 80))).truncate());
                }
            });
        });
    }

    fn queue_panel(&mut self, ui: &mut egui::Ui) {
        let state = self.engine.state.clone();
        let (current, upcoming): (Option<Track>, Vec<(usize, Track)>) = {
            let st = state.lock().unwrap();
            (st.queue.current().cloned(), st.queue.upcoming(200).map(|(p, t)| (p, t.clone())).collect())
        };
        ui.add_space(8.0);
        ui.heading("Kuyruk");
        if let Some(t) = current {
            ui.label(RichText::new("Şimdi çalıyor").small().color(hex(&self.t().subtext)));
            ui.horizontal(|ui| {
                icons::dot(ui, self.source_color(t.source));
                ui.add(egui::Label::new(RichText::new(&t.title).strong()).truncate());
            });
        }
        ui.separator();
        ui.label(RichText::new("Sıradakiler").small().color(hex(&self.t().subtext)));
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (pos, t) in upcoming {
                let label = if t.is_loaded() { format!("{} — {}", t.title, t.artist) } else { "…".into() };
                let r = ui.horizontal(|ui| {
                    icons::dot(ui, self.source_color(t.source));
                    ui.add(egui::Label::new(label).truncate().sense(Sense::click()))
                });
                if r.inner.double_clicked() {
                    self.engine.send(Cmd::JumpQueue(pos));
                }
            }
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if let Some((path, at)) = &self.shot {
            if at.elapsed().as_secs() >= 8 {
                let path = path.clone();
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                    let raw: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                    if let Some(buf) = image::RgbaImage::from_raw(img.width() as u32, img.height() as u32, raw) {
                        let _ = buf.save(&path);
                    }
                })));
                self.shot = None;
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
            }
        }

        // Boşluk: oynat/duraklat (bir metin kutusu odakta değilse).
        if !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::Space)) {
            self.engine.send(Cmd::TogglePlay);
        }

        let panel_fill = hex(&self.t().panel);
        let bg = hex(&self.t().bg);

        egui::Panel::top("ust").frame(egui::Frame::new().fill(bg).inner_margin(8)).show(ui, |ui| {
            ui.horizontal(|ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Spotify + SoundCloud'da ara…  (Enter)")
                        .desired_width(420.0),
                );
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !self.search.trim().is_empty() {
                    self.engine.send(Cmd::Search(self.search.clone()));
                    self.current = ListId::Search;
                    self.filter.clear();
                }
            });
        });

        egui::Panel::bottom("oynatici")
            .exact_size(84.0)
            .frame(egui::Frame::new().fill(panel_fill).inner_margin(10))
            .show(ui, |ui| self.player_bar(ui));

        egui::Panel::left("kenar")
            .resizable(true)
            .default_size(230.0)
            .frame(egui::Frame::new().fill(panel_fill).inner_margin(10))
            .show(ui, |ui| self.sidebar(ui));

        if self.show_queue {
            egui::Panel::right("kuyruk")
                .resizable(true)
                .default_size(280.0)
                .frame(egui::Frame::new().fill(panel_fill).inner_margin(10))
                .show(ui, |ui| self.queue_panel(ui));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(bg).inner_margin(12))
            .show(ui, |ui| self.track_list(ui));

        // Çalarken ilerleme çubuğu akıcı kalsın; dururken hiç yeniden çizme (CPU ~0).
        if self.engine.state.lock().unwrap().playing {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
    }
}
