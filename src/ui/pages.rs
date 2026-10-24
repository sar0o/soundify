//! Sayfalar: ana sayfa, arama, kütüphane, istatistikler, ayarlar, tam ekran "şimdi çalıyor".

use chrono::Timelike;
use eframe::egui::{self, Align, Key, Layout, RichText, Sense, Vec2};

use super::{App, Route, section};
use crate::{
    engine::Cmd,
    icons::{self, Icon},
    model::{ListId, Source, Track},
    theme::hex,
};

const CARD: f32 = 140.0;

impl App {
    // ---------- ana sayfa ----------

    pub(crate) fn home_page(&mut self, ui: &mut egui::Ui) {
        let greet = match chrono::Local::now().hour() {
            5..=11 => "Günaydın",
            12..=17 => "İyi günler",
            18..=22 => "İyi akşamlar",
            _ => "İyi geceler",
        };
        let sub = self.subtext();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_space(4.0);
            ui.label(RichText::new(greet).size(30.0).strong());

            for (id, title, empty) in [
                (ListId::Recent, "SON ÇALINANLAR", "Çaldıkça burada görünecek."),
                (ListId::Top, "EN ÇOK DİNLEDİKLERİN", "En az 30 saniye dinlediğin parçalar burada toplanacak."),
            ] {
                section(ui, title, sub);
                let (tracks, _, _) = self.list_snapshot(&id);
                if tracks.is_empty() {
                    ui.label(RichText::new(empty).color(sub));
                    continue;
                }
                egui::ScrollArea::horizontal().id_salt(title).auto_shrink([false, true]).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let mut missing = Vec::new();
                        for (i, t) in tracks.iter().enumerate().take(20) {
                            if !t.is_loaded() && t.source == Source::Spotify {
                                missing.push(t.id.clone());
                            }
                            if self.track_card(ui, t).clicked() {
                                self.engine.send(Cmd::PlayFrom(id.clone(), i));
                            }
                        }
                        self.request_meta(missing);
                    });
                });
            }

            section(ui, "PLAYLİST'LERİN", sub);
            let (locals, playlists) = {
                let st = self.engine.state.lock().unwrap();
                (st.local_playlists.clone(), st.playlists.clone())
            };
            let accent = hex(&self.t().accent);
            let mut links: Vec<(ListId, String, egui::Color32)> = vec![
                (ListId::Liked(Source::Spotify), "Spotify beğenilenler".into(), self.source_color(Source::Spotify)),
                (ListId::Liked(Source::SoundCloud), "SoundCloud beğeniler".into(), self.source_color(Source::SoundCloud)),
            ];
            links.extend(locals.iter().map(|p| (ListId::Local(p.id), p.name.clone(), accent)));
            links.extend(playlists.iter().take(12).map(|p| (ListId::Playlist(p.source, p.id.clone()), p.name.clone(), self.source_color(p.source))));
            ui.horizontal_wrapped(|ui| {
                for (id, name, col) in links {
                    if self.tile(ui, &name, col).clicked() {
                        self.go(Route::List(id));
                    }
                }
            });
        });
    }

    fn track_card(&mut self, ui: &mut egui::Ui, t: &Track) -> egui::Response {
        let sub = self.subtext();
        let r = ui
            .vertical(|ui| {
                ui.set_width(CARD);
                let resp = self.cover(ui, t.artwork.as_deref(), CARD);
                ui.add(egui::Label::new(RichText::new(if t.is_loaded() { &t.title } else { "…" }).strong()).truncate());
                ui.horizontal(|ui| {
                    icons::dot(ui, self.source_color(t.source));
                    ui.add(egui::Label::new(RichText::new(&t.artist).small().color(sub)).truncate());
                });
                resp
            })
            .inner;
        r.on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    fn tile(&self, ui: &mut egui::Ui, name: &str, col: egui::Color32) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(220.0, 52.0), Sense::click());
        let surface = hex(&self.t().surface);
        ui.painter().rect_filled(rect, 8, if resp.hovered() { surface.gamma_multiply(1.4) } else { surface });
        ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, Vec2::new(6.0, rect.height())), 3, col);
        let galley = ui.painter().layout(
            name.to_owned(),
            egui::FontId::proportional(15.0),
            hex(&self.t().text),
            rect.width() - 28.0,
        );
        ui.painter().galley(rect.min + Vec2::new(18.0, (rect.height() - galley.size().y) / 2.0), galley, hex(&self.t().text));
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    // ---------- arama ----------

    pub(crate) fn search_page(&mut self, ui: &mut egui::Ui) {
        let (tracks, loading, error) = self.list_snapshot(&ListId::Search);
        ui.horizontal(|ui| {
            ui.heading(if self.search.is_empty() { "Ara".to_string() } else { format!("“{}”", self.search) });
            if loading {
                ui.spinner();
            }
        });
        if self.search.is_empty() {
            ui.label(RichText::new("Üstteki kutuya yaz ve Enter'a bas: iki serviste birden aranır.").color(self.subtext()));
            return;
        }
        ui.horizontal(|ui| {
            for (val, label) in [(None, "Hepsi"), (Some(Source::Spotify), "Spotify"), (Some(Source::SoundCloud), "SoundCloud")] {
                if ui.selectable_label(self.search_source == val, label).clicked() {
                    self.search_source = val;
                }
            }
        });
        if let Some(e) = error {
            ui.colored_label(egui::Color32::from_rgb(230, 90, 90), e);
        }
        ui.add_space(4.0);
        let rows: Vec<usize> = (0..tracks.len()).filter(|&i| self.search_source.is_none_or(|s| tracks[i].source == s)).collect();
        self.track_table(ui, &ListId::Search, &tracks, &rows);
    }

    // ---------- kütüphane ----------

    pub(crate) fn library_page(&mut self, ui: &mut egui::Ui) {
        let (locals, playlists) = {
            let st = self.engine.state.lock().unwrap();
            (st.local_playlists.clone(), st.playlists.clone())
        };
        let sub = self.subtext();
        let accent = hex(&self.t().accent);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.heading("Kütüphane");
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("KARIŞIK PLAYLIST'LER (SPOTIFY + SOUNDCLOUD)").small().strong().color(sub));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("+ Yeni").clicked() {
                        let name = format!("Karışık playlist {}", locals.len() + 1);
                        self.engine.send(Cmd::CreateLocal { name, add: vec![] });
                    }
                });
            });
            if locals.is_empty() {
                ui.label(
                    RichText::new("Henüz yok. Bir parçaya sağ tıklayıp “Karışık playlist'e ekle” de; iki servisten parçalar aynı listede durur.")
                        .color(sub),
                );
            }
            for p in &locals {
                ui.horizontal(|ui| {
                    icons::dot(ui, accent);
                    match &mut self.renaming {
                        Some((id, name)) if *id == p.id => {
                            let r = ui.add(egui::TextEdit::singleline(name).desired_width(260.0));
                            r.request_focus();
                            if ui.input(|i| i.key_pressed(Key::Enter)) {
                                let new = name.trim().to_string();
                                if !new.is_empty() {
                                    self.engine.send(Cmd::RenameLocal(p.id, new));
                                }
                                self.renaming = None;
                            } else if ui.input(|i| i.key_pressed(Key::Escape)) {
                                self.renaming = None;
                            }
                        }
                        _ => {
                            let r = ui.add(egui::Button::new(&p.name).frame(false));
                            if r.clicked() {
                                self.go(Route::List(ListId::Local(p.id)));
                            }
                            r.context_menu(|ui| {
                                if ui.button("Yeniden adlandır").clicked() {
                                    self.renaming = Some((p.id, p.name.clone()));
                                    ui.close();
                                }
                                if ui.button("Sil").clicked() {
                                    self.engine.send(Cmd::DeleteLocal(p.id));
                                    ui.close();
                                }
                            });
                        }
                    }
                    ui.label(RichText::new(format!("{} parça", p.len)).small().color(sub));
                });
            }

            for (src, title) in [(Source::Spotify, "SPOTIFY"), (Source::SoundCloud, "SOUNDCLOUD")] {
                section(ui, title, sub);
                let col = self.source_color(src);
                ui.horizontal_wrapped(|ui| {
                    let liked = if src == Source::Spotify { "Beğenilenler" } else { "Beğeniler" };
                    if self.tile(ui, liked, col).clicked() {
                        self.go(Route::List(ListId::Liked(src)));
                    }
                    for p in playlists.iter().filter(|p| p.source == src) {
                        if self.tile(ui, &p.name, col).clicked() {
                            self.go(Route::List(ListId::Playlist(src, p.id.clone())));
                        }
                    }
                });
            }
        });
    }

    // ---------- istatistikler ----------

    pub(crate) fn stats_page(&mut self, ui: &mut egui::Ui) {
        ui.heading("İstatistikler");
        ui.label(RichText::new("Soundify'da en az 30 saniye dinlediğin parçalar, en çok çalınan önce.").color(self.subtext()));
        ui.add_space(6.0);
        let (tracks, _, _) = self.list_snapshot(&ListId::Top);
        let rows: Vec<usize> = (0..tracks.len()).collect();
        self.track_table(ui, &ListId::Top, &tracks, &rows);
    }

    // ---------- ayarlar ----------

    pub(crate) fn settings_page(&mut self, ui: &mut egui::Ui) {
        let sub = self.subtext();
        let (crossfade, volume) = {
            let st = self.engine.state.lock().unwrap();
            (st.crossfade_secs, st.volume)
        };
        ui.heading("Ayarlar");

        section(ui, "GÖRÜNÜM", sub);
        let before = self.theme;
        egui::ComboBox::from_label("Tema").selected_text(self.t().name.clone()).show_ui(ui, |ui| {
            for (i, t) in self.themes.iter().enumerate() {
                ui.selectable_value(&mut self.theme, i, &t.name);
            }
        });
        if before != self.theme {
            self.applied_accent = None; // sync_skin bir sonraki karede yeni temayı uygular
            let _ = std::fs::write(crate::config_dir().join("theme"), &self.themes[self.theme].name);
        }

        section(ui, "ÇALMA", sub);
        let mut xf = crossfade;
        ui.horizontal(|ui| {
            ui.label("Crossfade");
            if ui.add(egui::Slider::new(&mut xf, 0..=12).suffix(" sn")).changed() {
                self.engine.send(Cmd::SetCrossfade(xf));
            }
        });
        ui.label(
            RichText::new("Parça biterken sıradaki üstüne açılır; Spotify ve SoundCloud arasında da çalışır. 0 = kapalı.")
                .small()
                .color(sub),
        );
        let mut v = volume;
        ui.horizontal(|ui| {
            ui.label("Ses");
            if ui.add(egui::Slider::new(&mut v, 0.0..=1.0).show_value(false)).changed() {
                self.engine.send(Cmd::SetVolume(v));
            }
        });

        section(ui, "HAKKINDA", sub);
        ui.label(format!("Soundify {}", env!("CARGO_PKG_VERSION")));
        let dir = crate::config_dir();
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Ayarlar ve veritabanı: {}", dir.display())).small().color(sub));
            if ui.small_button("Klasörü aç").clicked() {
                open_folder(&dir);
            }
        });
    }

    // ---------- şimdi çalıyor ----------

    pub(crate) fn now_playing_page(&mut self, ui: &mut egui::Ui) {
        let (track, art, playing, buffering, pos, shuffle, repeat) = {
            let st = self.engine.state.lock().unwrap();
            (
                st.queue.current().cloned(),
                st.now_art.clone(),
                st.playing,
                st.buffering,
                st.position_ms(),
                st.queue.shuffle,
                st.queue.repeat,
            )
        };
        let sub = self.subtext();
        let Some(t) = track else {
            ui.centered_and_justified(|ui| ui.label(RichText::new("Şu an bir şey çalmıyor.").color(sub)));
            return;
        };
        let accent = hex(&self.t().accent);
        let text = hex(&self.t().text);
        ui.vertical_centered(|ui| {
            let size = (ui.available_height() - 210.0).min(ui.available_width() * 0.6).clamp(160.0, 560.0);
            ui.add_space(12.0);
            self.cover(ui, art.as_deref().or(t.artwork.as_deref()), size);
            ui.add_space(14.0);
            ui.label(RichText::new(if t.is_loaded() { &t.title } else { "…" }).size(28.0).strong());
            ui.horizontal(|ui| {
                let w = 260.0f32.min(ui.available_width());
                ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                icons::dot(ui, self.source_color(t.source));
                ui.label(RichText::new(format!("{} · {}", t.artist, t.source.label())).color(sub));
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let w = 26.0 * 2.0 + 28.0 * 2.0 + 38.0 + 4.0 * 8.0;
                ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                self.transport(ui, playing, buffering, shuffle, repeat, accent, sub, text);
            });
            ui.horizontal(|ui| {
                let w = 520.0f32.min(ui.available_width());
                ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                ui.allocate_ui(Vec2::new(w, 24.0), |ui| ui.horizontal(|ui| self.seek_bar(ui, pos, t.duration_ms.max(1), sub)));
            });
            ui.add_space(6.0);
            if icons::button(ui, Icon::Close, 26.0, sub, None).on_hover_text("Kapat").clicked() {
                self.nav.back();
            }
        });
    }
}

fn open_folder(dir: &std::path::Path) {
    let cmd = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(cmd).arg(dir).spawn();
}
