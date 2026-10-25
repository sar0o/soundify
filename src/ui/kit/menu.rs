//! Bağlam menüleri: parça ve playlist. Sağ tık ve "⋯" düğmesi aynı içeriği açar; yalnız
//! gerçekten yapılabilen eylemler listelenir.

use eframe::egui::{self, Rect, Response, Sense, pos2, vec2};

use super::{button::IconButton, dialog::Dialog, galley, label};
use crate::{
    engine::{Cmd, ToastKind},
    icons::{self, Icon},
    model::{ListId, PlaylistInfo, Source, Track},
    queue::QueueItem,
    ui::{App, Route, ds},
};

/// Menüden çağırana dönen, bağlama özgü seçim.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Pick {
    /// "Şimdi çal": çağıran, parçayı kendi bağlamında çalar.
    PlayNow,
}

/// Menünün bağlama göre ek satırları.
#[derive(Clone, Copy)]
pub(crate) enum Extra {
    /// Yerel playlist'ten çıkar (liste kimliği, konum).
    RemoveFromLocal(i64, usize),
    /// Kuyruktan çıkar.
    RemoveFromQueue(QueueItem),
}

/// Menü satırı: ikon + metin, tam genişlik, üzerine gelince açık zemin. egui menüyü açarken
/// görünmez bir ölçme turu çalıştırır; o turda satır yalnız metninin sığacağı kadar yer ister
/// (yoksa menü pencere genişliğine yayılır), sonra menünün genişliğini doldurur.
pub(crate) fn item(ui: &mut egui::Ui, icon: Icon, text: &str) -> Response {
    let natural = galley(ui, text, ds::body(), ds::TEXT, f32::INFINITY).size().x + 60.0;
    let w = if ui.is_sizing_pass() { natural.clamp(220.0, ds::MENU_MAX_W) } else { ui.available_width().max(220.0) };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 34.0), Sense::click());
    label(&resp, egui::Role::Button, text);
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(rect, 6.0, ds::HOVER);
    }
    icons::paint_at(ui.painter(), pos2(rect.left() + 18.0, rect.center().y), 17.0, icon, ds::TEXT2);
    let g = galley(ui, text, ds::body(), ds::TEXT, w - 48.0);
    ui.painter().galley(pos2(rect.left() + 38.0, rect.center().y - g.size().y / 2.0), g, ds::TEXT);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn sep(ui: &mut egui::Ui) {
    let w = if ui.is_sizing_pass() { 0.0 } else { ui.available_width() };
    let (r, _) = ui.allocate_exact_size(vec2(w, 9.0), Sense::hover());
    ui.painter().line_segment([pos2(r.left() + 6.0, r.center().y), pos2(r.right() - 6.0, r.center().y)], egui::Stroke::new(1.0, ds::DIVIDER));
}

/// Spotify parçasının paylaşılabilir adresi.
fn share_url(t: &Track) -> Option<String> {
    t.id.strip_prefix("spotify:track:").map(|id| format!("https://open.spotify.com/track/{id}"))
}

impl App {
    /// Parça menüsünün içeriği.
    pub(crate) fn track_menu_body(&mut self, ui: &mut egui::Ui, t: &Track, extras: &[Extra]) -> Option<Pick> {
        let mut pick = None;
        ui.set_min_width(240.0);
        if item(ui, Icon::Play, "Şimdi çal").clicked() {
            pick = Some(Pick::PlayNow);
            ui.close();
        }
        if item(ui, Icon::Queue, "Sıradaki olarak çal").clicked() {
            self.engine.send(Cmd::PlayNext(t.clone()));
            ui.close();
        }
        if item(ui, Icon::List, "Kuyruğa ekle").clicked() {
            self.engine.send(Cmd::Enqueue(t.clone()));
            ui.close();
        }
        sep(ui);
        let locals = self.locals();
        ui.menu_button("     Playlist'e ekle", |ui| {
            ui.set_min_width(220.0);
            if item(ui, Icon::Plus, "Yeni playlist…").clicked() {
                self.dialog = Some(Dialog::new_playlist(self.new_local_name(), vec![t.clone()]));
                ui.close();
            }
            if !locals.is_empty() {
                sep(ui);
            }
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for p in &locals {
                    if item(ui, Icon::Playlist, &p.name).clicked() {
                        self.engine.send(Cmd::AddToLocal(p.id, vec![t.clone()]));
                        ui.close();
                    }
                }
            });
        });
        let liked = self.is_liked(t);
        if item(ui, if liked { Icon::HeartFill } else { Icon::Heart }, if liked { "Beğenilerden çıkar" } else { "Beğenilen Şarkılar'a ekle" }).clicked() {
            self.engine.send(Cmd::ToggleLike(t.clone()));
            ui.close();
        }
        for e in extras {
            match *e {
                Extra::RemoveFromLocal(id, i) => {
                    if item(ui, Icon::Trash, "Bu playlist'ten çıkar").clicked() {
                        self.engine.send(Cmd::RemoveFromLocal(id, i));
                        ui.close();
                    }
                }
                Extra::RemoveFromQueue(q) => {
                    if item(ui, Icon::Close, "Kuyruktan çıkar").clicked() {
                        self.engine.send(Cmd::QueueRemove(q));
                        ui.close();
                    }
                }
            }
        }
        sep(ui);
        if t.is_loaded() && !t.artist.is_empty() && item(ui, Icon::User, "Sanatçıya git").clicked() {
            self.go(Route::Artist(t.artist_key()));
            ui.close();
        }
        if t.source == Source::Spotify && !t.album.is_empty() && item(ui, Icon::Disc, "Albüme git").clicked() {
            self.go(Route::Album(format!("parca:{}", t.id)));
            ui.close();
        }
        if item(ui, Icon::Radio, "Parça radyosuna git").clicked() {
            self.engine.send(Cmd::StartRadio(t.clone()));
            ui.close();
        }
        if let Some(url) = share_url(t) {
            sep(ui);
            if item(ui, Icon::Link, "Bağlantıyı kopyala").clicked() {
                ui.ctx().copy_text(url);
                self.engine.notify(ToastKind::Success, "Bağlantı panoya kopyalandı");
                ui.close();
            }
        }
        pick
    }

    /// Sağ tık menüsü.
    pub(crate) fn track_menu(&mut self, resp: &Response, t: &Track, extras: &[Extra]) -> Option<Pick> {
        let mut pick = None;
        resp.context_menu(|ui| pick = self.track_menu_body(ui, t, extras));
        pick
    }

    /// Satırdaki "⋯" düğmesi: aynı menüyü düğmenin altında açar.
    pub(crate) fn track_menu_button(&mut self, ui: &egui::Ui, rect: Rect, id: impl egui::AsIdSalt, t: &Track, extras: &[Extra]) -> Option<Pick> {
        let resp = IconButton::new(Icon::Dots, "Diğer seçenekler").id(("satir-menu", id)).glyph(20.0).show(ui, rect);
        let mut pick = None;
        egui::Popup::menu(&resp).show(|ui| pick = self.track_menu_body(ui, t, extras));
        pick
    }

    /// Playlist menüsü (kenar çubuğu, kartlar, liste başlığı).
    pub(crate) fn list_menu_body(&mut self, ui: &mut egui::Ui, id: &ListId) {
        ui.set_min_width(220.0);
        if item(ui, Icon::Play, "Çal").clicked() {
            self.play_list(id);
            ui.close();
        }
        if item(ui, Icon::Shuffle, "Karıştırarak çal").clicked() {
            self.play_list_shuffled(id);
            ui.close();
        }
        if !matches!(self.nav.cur, Route::List(ref cur) if cur == id) && item(ui, Icon::External, "Aç").clicked() {
            self.go(Route::List(id.clone()));
            ui.close();
        }
        match id {
            ListId::Local(pid) => {
                let pid = *pid;
                let p = self.locals().into_iter().find(|p| p.id == pid);
                sep(ui);
                if item(ui, Icon::Edit, "Ayrıntıları düzenle").clicked() {
                    if let Some(p) = &p {
                        self.dialog = Some(Dialog::edit_playlist(pid, p.name.clone(), p.description.clone()));
                    }
                    ui.close();
                }
                if item(ui, Icon::Copy, "Çoğalt").clicked() {
                    self.engine.send(Cmd::DuplicateLocal(pid));
                    ui.close();
                }
                if item(ui, Icon::Trash, "Sil").clicked() {
                    let name = p.map(|p| p.name).unwrap_or_default();
                    self.dialog = Some(Dialog::confirm(
                        "Playlist silinsin mi?",
                        format!("“{name}” kalıcı olarak silinecek. Parçalar Spotify ve SoundCloud'da kalır."),
                        "Sil",
                        super::dialog::Confirmed::DeletePlaylist(pid),
                    ));
                    ui.close();
                }
            }
            ListId::Playlist(Source::Spotify, uri) => {
                if let Some(pid) = uri.strip_prefix("spotify:playlist:") {
                    sep(ui);
                    if item(ui, Icon::Link, "Bağlantıyı kopyala").clicked() {
                        ui.ctx().copy_text(format!("https://open.spotify.com/playlist/{pid}"));
                        self.engine.notify(ToastKind::Success, "Bağlantı panoya kopyalandı");
                        ui.close();
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn list_menu(&mut self, resp: &Response, id: &ListId) {
        resp.context_menu(|ui| self.list_menu_body(ui, id));
    }

    pub(crate) fn list_menu_button(&mut self, ui: &egui::Ui, rect: Rect, id: &ListId) {
        let resp = IconButton::new(Icon::Dots, "Diğer seçenekler").id(("liste-menu", id)).glyph(26.0).show(ui, rect);
        egui::Popup::menu(&resp).show(|ui| self.list_menu_body(ui, id));
    }

    /// Servis playlist kartı için kısa menü (henüz kütüphanede olmayan playlist'ler dahil).
    pub(crate) fn playlist_card_menu(&mut self, resp: &Response, p: &PlaylistInfo) {
        let id = ListId::Playlist(p.source, p.id.clone());
        self.list_menu(resp, &id);
    }
}
