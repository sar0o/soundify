//! Sol kenar: logo, bağlantı durumu, sayfalar, kısayol listeler ve playlist'ler.

use eframe::egui::{self, Color32, RichText, Sense, Vec2};

use super::{App, Route, section};
use crate::{
    engine::Conn,
    icons::{self, Icon},
    model::{ListId, Source},
    theme::hex,
};

impl App {
    pub(crate) fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            // Açık temada C koyu, koyu temada açık çizilmiş işaret.
            let logo = if self.t().is_light() {
                egui::Image::from_bytes("bytes://soundify-mark-dark.png", include_bytes!("../../assets/mark-dark-96.png"))
            } else {
                egui::Image::from_bytes("bytes://soundify-mark.png", include_bytes!("../../assets/mark-96.png"))
            };
            ui.add(logo.fit_to_exact_size(Vec2::splat(30.0)));
            ui.label(RichText::new("Soundify").size(22.0).strong());
        });
        ui.add_space(6.0);
        let (sp, sc, playlists, locals) = {
            let st = self.engine.state.lock().unwrap();
            (st.spotify.clone(), st.soundcloud.clone(), st.playlists.clone(), st.local_playlists.clone())
        };
        for (src, conn) in [(Source::Spotify, sp), (Source::SoundCloud, sc)] {
            let (txt, col) = match conn {
                Conn::Connecting => ("bağlanıyor…".to_string(), self.subtext()),
                Conn::Ready => ("bağlı".to_string(), self.source_color(src)),
                Conn::Failed(e) => (format!("hata: {e}"), Color32::from_rgb(230, 90, 90)),
            };
            ui.horizontal(|ui| {
                icons::dot(ui, self.source_color(src));
                ui.label(RichText::new(format!("{} — {txt}", src.label())).small().color(col));
            });
        }
        ui.add_space(6.0);

        for (route, icon, label) in [
            (Route::Home, Icon::Home, "Ana sayfa"),
            (Route::Search, Icon::Search, "Ara"),
            (Route::Library, Icon::Library, "Kütüphane"),
            (Route::Stats, Icon::Stats, "İstatistikler"),
            (Route::Settings, Icon::Settings, "Ayarlar"),
        ] {
            if self.nav_item(ui, icon, label, self.nav.cur == route) {
                self.go(route);
            }
        }
        ui.separator();

        let sub = self.subtext();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            section(ui, "KÜTÜPHANE", sub);
            self.list_link(ui, ListId::Liked(Source::Spotify), "Beğenilenler".into(), self.source_color(Source::Spotify));
            self.list_link(ui, ListId::Liked(Source::SoundCloud), "Beğeniler".into(), self.source_color(Source::SoundCloud));
            if !locals.is_empty() {
                section(ui, "KARIŞIK", sub);
                let accent = hex(&self.t().accent);
                for p in &locals {
                    self.list_link(ui, ListId::Local(p.id), p.name.clone(), accent);
                }
            }
            section(ui, "PLAYLİSTLER", sub);
            for p in &playlists {
                self.list_link(ui, ListId::Playlist(p.source, p.id.clone()), p.name.clone(), self.source_color(p.source));
            }
        });
    }

    fn nav_item(&self, ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool) -> bool {
        let text = hex(&self.t().text);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
        if selected || resp.hovered() {
            ui.painter().rect_filled(rect, 6, hex(&self.t().surface));
        }
        let col = if selected { hex(&self.t().accent) } else { text };
        let ir = egui::Rect::from_min_size(rect.min + Vec2::new(6.0, 5.0), Vec2::splat(20.0));
        icons::paint(ui.painter(), ir, icon, col);
        ui.painter().text(
            rect.min + Vec2::new(34.0, rect.height() / 2.0),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(15.0),
            if selected { col } else { text },
        );
        resp.clicked()
    }

    fn list_link(&mut self, ui: &mut egui::Ui, id: ListId, label: String, color: Color32) {
        let selected = self.nav.cur == Route::List(id.clone());
        let resp = ui.horizontal(|ui| {
            icons::dot(ui, color);
            ui.add(egui::Button::selectable(selected, label).truncate())
        });
        if resp.inner.clicked() {
            self.go(Route::List(id));
        }
    }
}
