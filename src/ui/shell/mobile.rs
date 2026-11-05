//! Telefon düzeni (pencere `COMPACT_BELOW`'dan dar; telefon uygulamasının da düzeni): kenar
//! çubuğu yerine altta dört sekme (Ana sayfa, Ara, Kitaplığın, Ayarlar) ve hemen üstünde
//! kapağın renginde kart biçimli mini oynatıcı. Karta dokununca büyük oynatıcı açılır.

use eframe::egui::{self, Align2, Rect, Sense, Vec2, pos2, vec2};

use crate::{
    engine::Cmd,
    icons::{self, Icon},
    ui::{
        App, Route, ds,
        kit::{self, button},
    },
};

impl App {
    /// Sekme çubuğunun üstündeki kart oynatıcı: kapak, başlık ve sanatçı, beğen, çal/duraklat;
    /// altında ince ilerleme çizgisi.
    pub(super) fn mobile_player(&mut self, ui: &mut egui::Ui, area: Rect) {
        let now = self.now();
        let card = area.shrink2(vec2(ds::S2, 4.0));
        let tint = self.player_tint(ui, now.art.as_deref());
        // Altındaki içerik sönsün (kartın arkası boş kalmasın).
        ui.painter().rect_filled(Rect::from_min_max(pos2(area.left(), area.center().y), area.max), 0.0, ds::bg());
        let bg = ds::mix(ds::bg(), tint, if ds::is_light() { 0.35 } else { 0.55 });
        kit::shadow(ui, card, ds::R_M, 16, [0, 4], ds::shadow(110));
        ui.painter().rect_filled(card, ds::R_M, bg);
        let Some(t) = now.track.clone() else {
            kit::text(ui, pos2(card.left() + 16.0, card.center().y), Align2::LEFT_CENTER, t!("mobil.calmiyor"), ds::body(), ds::text2(), card.width() - 32.0);
            return;
        };
        // Kartın gövdesine dokununca büyük oynatıcı (düğmeler kendi tıklamalarını alır).
        let open = ui.interact(card, ui.make_persistent_id("mobil-kart"), Sense::click());
        kit::label(&open, egui::Role::Button, t!("mobil.oynaticiyi_ac"));
        let cover = Rect::from_min_size(pos2(card.left() + 8.0, card.center().y - 22.0), Vec2::splat(44.0));
        self.image(ui, now.art.as_deref(), cover, ds::R_S, ds::well());
        let play = Rect::from_center_size(pos2(card.right() - 28.0, card.center().y), Vec2::splat(40.0));
        let heart = Rect::from_center_size(pos2(play.left() - 22.0, card.center().y), Vec2::splat(34.0));
        let tx = cover.right() + 10.0;
        let tw = heart.left() - 8.0 - tx;
        kit::marquee(ui, egui::Id::NULL.with("mobil-baslik"), pos2(tx, card.center().y - 1.0), Align2::LEFT_BOTTOM, &t.title, ds::title_bold(), ds::text(), tw, Some(self.fx.changed_at.max(0.0)));
        kit::text(ui, pos2(tx, card.center().y + 2.0), Align2::LEFT_TOP, &t.artist, ds::small(), ds::text2(), tw);
        if button::heart(ui, heart, "mobil", now.liked).clicked() {
            let at = ui.input(|i| i.time);
            self.toggle_like_ui(&t, now.liked, at);
        }
        let (icon, name) = if now.playing { (Icon::Pause, t!("ortak.duraklat")) } else { (Icon::Play, t!("ortak.cal")) };
        let pr = kit::click(ui, play, "mobil-cal", name);
        icons::paint_at(ui.painter(), play.center(), 26.0, icon, ds::text());
        if pr.clicked() {
            self.engine.send(Cmd::TogglePlay);
        } else if open.clicked() {
            self.go(Route::NowPlaying);
        }
        // İlerleme: kartın altında ince çizgi.
        let line = Rect::from_min_max(pos2(card.left() + 8.0, card.bottom() - 3.0), pos2(card.right() - 8.0, card.bottom() - 1.0));
        ui.painter().rect_filled(line, 1.0, ds::veil(40));
        let done = Rect::from_min_max(line.min, pos2(line.left() + line.width() * now.frac(), line.bottom()));
        ui.painter().rect_filled(done, 1.0, ds::text());
        if now.playing {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// Alt sekmeler: simge ve kısa ad; seçili olan parlak.
    pub(super) fn mobile_tabs(&mut self, ui: &mut egui::Ui, area: Rect) {
        ui.painter().rect_filled(area, 0.0, ds::bg());
        let tabs = [
            (Route::Home, Icon::Home, t!("mobil.ana_sayfa")),
            (Route::Search, Icon::Search, t!("mobil.ara")),
            (Route::Library, Icon::Stack, t!("mobil.kutuphane")),
            (Route::Settings, Icon::Settings, t!("mobil.ayarlar")),
        ];
        let w = area.width() / tabs.len() as f32;
        let cur = self.nav.cur.clone();
        for (i, (route, icon, label)) in tabs.into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(area.left() + w * i as f32, area.top()), vec2(w, area.height()));
            let on = match &route {
                Route::Library => matches!(cur, Route::Library | Route::List(_) | Route::Albums | Route::Artists | Route::Album(_) | Route::Artist(_) | Route::MadeForYou),
                r => *r == cur,
            };
            let resp = kit::click(ui, r, ("mobil-sekme", i), label);
            let c = if on { ds::text() } else { ds::text2() };
            icons::paint_at(ui.painter(), pos2(r.center().x, r.top() + 22.0), 22.0, icon, c);
            kit::text(ui, pos2(r.center().x, r.top() + 44.0), Align2::CENTER_CENTER, label, crate::fonts::bold(10.5), c, w - 4.0);
            if resp.clicked() && !on {
                self.go(route);
            }
        }
    }
}
