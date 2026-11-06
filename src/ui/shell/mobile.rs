//! Telefon düzeni (telefonda hep; masaüstünde pencere `COMPACT_BELOW`'dan dar olunca).
//!
//! Spotify'ın telefon uygulaması gibi:
//! - Üst çubuk: kök sayfalarda (Ana sayfa, Ara, Kitaplığın, Ayarlar) solda profil fotoğrafı
//!   ve sayfanın büyük başlığı, sağda sayfanın eylemi; alt sayfalarda yalnız geri oku.
//! - Altta dört sekme; zemini içeriğin üstünde koyulaşan degrade.
//! - Sekmelerin üstünde kapağın renginde kart oynatıcı: dokununca tam ekran oynatıcı, sağa/sola
//!   kaydırınca önceki/sonraki parça.
//! - Büyük oynatıcı sekmeleri ve kartı da örten tam ekran (`now::phone_now_page`).

use eframe::egui::{self, Align2, Color32, Rect, Sense, Vec2, pos2, vec2};

use super::Shell;
use crate::{
    engine::Cmd,
    icons::{self, Icon},
    ui::{
        App, Route, ds,
        kit::{self, button, button::IconButton, dialog::Dialog},
    },
};

/// Kök sayfalar: üst çubukta geri yerine profil ve büyük başlık.
fn is_root(r: &Route) -> bool {
    matches!(r, Route::Home | Route::Search | Route::Library | Route::Settings)
}

impl App {
    /// Telefon kabuğu: sayfa, üst çubuk, kart oynatıcı ve sekmeler; büyük oynatıcıda tam ekran.
    /// `screen` güvenli alanın içi, `full` ekranın tamamı (zemin ve sekmelerin altı).
    pub(super) fn phone_frame(&mut self, ui: &mut egui::Ui, shell: Shell, screen: Rect, full: Rect) {
        self.content_w = shell.content.width();
        ds::set_bottom_inset(ui.ctx(), shell.inset);
        self.last_screen = screen;
        self.shell = shell;
        ui.painter().rect_filled(full, 0.0, ds::bg());
        let now = self.now();
        self.player_track_change(&now, ui.input(|i| i.time));
        if self.nav.cur == Route::NowPlaying {
            self.wash_slot = None;
            self.phone_now_page(ui, full, screen);
        } else {
            // Sayfanın renk yıkaması ekranın tepesinden (durum çubuğunun arkasından) başlar.
            let wash = Rect::from_min_max(full.min, pos2(full.right(), shell.content.bottom()));
            self.wash_slot = Some((ui.layer_id(), ui.painter().add(egui::Shape::Noop), wash));
            self.page_area(ui, shell.content);
            self.phone_topbar(ui, shell.topbar);
            if let Some(tabs) = shell.tabs {
                // Sekmelerin degradesi kartın altında kalsın: önce sekmeler.
                self.mobile_tabs(ui, Rect::from_min_max(tabs.min, pos2(tabs.right(), full.bottom())), tabs.height());
                self.mobile_player(ui, shell.player);
            }
        }
        self.toasts(ui, Rect::from_min_max(screen.min, shell.player.right_top()));
        self.window_buttons(ui, screen.right_top(), ds::text2());
        self.dialog(ui);
    }

    /// Üst çubuk. Kök sayfada: profil fotoğrafı, büyük başlık, sağda sayfanın eylemi. Alt
    /// sayfada: yarı saydam daire içinde geri oku (kapak degradesinin üstünde de okunur).
    fn phone_topbar(&mut self, ui: &mut egui::Ui, bar: Rect) {
        let cy = bar.center().y;
        let cur = self.nav.cur.clone();
        if !is_root(&cur) {
            let back = Rect::from_center_size(pos2(bar.left() + ds::S4 + 18.0, cy), Vec2::splat(36.0));
            if IconButton::new(Icon::Back, t!("ust.geri")).circle(ds::veil(if ds::is_light() { 16 } else { 30 })).fg(ds::text()).glyph(20.0).show(ui, back).clicked() {
                self.back();
            }
            return;
        }
        // Profil: dokununca profil sayfası.
        let av = Rect::from_center_size(pos2(bar.left() + ds::S4 + 17.0, cy), Vec2::splat(34.0));
        let (name, img) = self.profile();
        let resp = kit::click(ui, av, "telefon-profil", t!("ust.profilim"));
        if img.is_some() {
            self.person_avatar(ui, img.as_deref(), av.center(), 17.0);
        } else {
            ui.painter().circle_filled(av.center(), 17.0, ds::green());
            let initial: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
            kit::text(ui, av.center(), Align2::CENTER_CENTER, &initial, crate::fonts::bold(15.0), ds::on_accent(), 30.0);
        }
        if resp.clicked() {
            self.go(Route::Profile);
        }
        let title = match cur {
            Route::Home => greeting(),
            Route::Search => t!("mobil.ara").to_string(),
            Route::Library => t!("mobil.kutuphane").to_string(),
            _ => t!("mobil.ayarlar").to_string(),
        };
        // Windows'ta dar pencerede sağ üstte pencere düğmeleri var: onlara yer bırak.
        let right = bar.right() - ds::S4 - crate::ui::chrome::caption_width();
        kit::text(ui, pos2(av.right() + 12.0, cy), Align2::LEFT_CENTER, &title, crate::fonts::bold(23.0), ds::text(), right - av.right() - 60.0);
        let act = Rect::from_center_size(pos2(right - 18.0, cy), Vec2::splat(40.0));
        match cur {
            Route::Library if IconButton::new(Icon::Plus, t!("kutuphane.yeni_playlist")).fg(ds::text()).glyph(26.0).id("telefon-yeni").show(ui, act).clicked() => {
                self.dialog = Some(Dialog::new_playlist(self.new_local_name(), Vec::new()));
            }
            Route::Home if IconButton::new(Icon::ChartBar, t!("ust.istatistikler")).fg(ds::text()).glyph(24.0).id("telefon-istatistik").show(ui, act).clicked() => {
                self.go(Route::Stats);
            }
            _ => {}
        }
        // Masaüstünde dar pencerede yeni sürüm: başlığın yanında küçük hap.
        let up = self.engine.state.lock().unwrap().update.clone();
        if up.available.is_some() && !ds::TOUCH {
            let text = match up.progress {
                Some(p) => t!("ust.indiriliyor", n = format!("{:.0}", p * 100.0)),
                None => t!("ust.guncelle").to_string(),
            };
            let (_, r) = button::pill(ui, pos2(act.left() - ds::S2, cy), Align2::RIGHT_CENTER, "telefon-guncelle", &text, Some(Icon::Download));
            if r.clicked() && up.progress.is_none() {
                self.engine.send(Cmd::InstallUpdate);
            }
        }
    }

    /// Kart oynatıcı: kapak, başlık ve sanatçı, cihaz ve çal/duraklat; altında ince ilerleme.
    /// Dokununca büyük oynatıcı, yana kaydırınca önceki/sonraki.
    pub(super) fn mobile_player(&mut self, ui: &mut egui::Ui, area: Rect) {
        let now = self.now();
        let Some(t) = now.track.clone() else { return };
        let card = Rect::from_min_max(pos2(area.left() + ds::S2, area.top() + 4.0), pos2(area.right() - ds::S2, area.bottom() - 4.0));
        let tint = self.player_tint(ui, now.art.as_deref());
        let _dark = ds::dark_scope();
        let bg = ds::mix(Color32::from_rgb(18, 18, 20), tint, 0.62);
        // Kart sürüklenebilir: yana çekince kayar, bırakınca eşiği geçtiyse parça değişir.
        let id = egui::Id::NULL.with("mobil-kart");
        let resp = ui.interact(card, id, Sense::click_and_drag());
        kit::label(&resp, egui::Role::Button, t!("mobil.oynaticiyi_ac"));
        let mut dx: f32 = ui.data(|d| d.get_temp(id.with("dx"))).unwrap_or(0.0);
        if resp.dragged() {
            dx += resp.drag_delta().x;
        } else if dx != 0.0 {
            if resp.drag_stopped() && dx.abs() > 70.0 {
                self.engine.send(if dx < 0.0 { Cmd::Next } else { Cmd::Prev });
            }
            dx = if dx.abs() < 1.0 || ds::reduced(ui.ctx()) { 0.0 } else { dx * 0.6 };
            ui.ctx().request_repaint();
        }
        ui.data_mut(|d| d.insert_temp(id.with("dx"), dx));
        kit::shadow(ui, card, 8.0, 18, [0, 6], Color32::from_black_alpha(120));
        ui.painter().rect_filled(card, 8.0, bg);
        let p = ui.painter().with_clip_rect(card.intersect(ui.clip_rect()));
        let shift = vec2(dx * 0.8, 0.0);
        let cover = Rect::from_min_size(pos2(card.left() + 8.0, card.center().y - 20.0), Vec2::splat(40.0)).translate(shift);
        let play = Rect::from_center_size(pos2(card.right() - 26.0, card.center().y), Vec2::splat(44.0));
        let dev = Rect::from_center_size(pos2(play.left() - 20.0, card.center().y), Vec2::splat(40.0));
        let tx = cover.right() + 10.0;
        let tw = dev.left() - 6.0 - tx;
        {
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt("mobil-kart-ic").max_rect(card));
            child.set_clip_rect(Rect::from_min_max(card.min, pos2(dev.left() - 2.0, card.bottom())).intersect(ui.clip_rect()));
            self.image(&child, now.art.as_deref(), cover, 4.0, ds::well());
            kit::marquee(&child, egui::Id::NULL.with("mobil-baslik"), pos2(tx, card.center().y - 1.0), Align2::LEFT_BOTTOM, &t.title, crate::fonts::bold(13.5), Color32::WHITE, tw, Some(self.fx.changed_at.max(0.0)));
            // Başka cihazda çalıyorsa sanatçının yerine o cihaz (yeşil).
            let remote = self.engine.state.lock().unwrap().connect.remote.as_ref().filter(|r| !r.here).map(|r| r.name.clone());
            match remote {
                Some(d) => {
                    icons::paint_at(child.painter(), pos2(tx + 6.0, card.center().y + 10.0), 13.0, Icon::Speaker, ds::green());
                    kit::text(&child, pos2(tx + 16.0, card.center().y + 2.0), Align2::LEFT_TOP, &d, egui::FontId::proportional(12.5), ds::green(), tw - 16.0);
                }
                None => {
                    kit::text(&child, pos2(tx, card.center().y + 2.0), Align2::LEFT_TOP, &t.artist, egui::FontId::proportional(12.5), Color32::from_white_alpha(180), tw);
                }
            }
        }
        let _ = p;
        // Cihazlar (Spotify Connect): alttan açılan menü.
        let dresp = IconButton::new(Icon::Devices, t!("mobil.cihazlar")).fg(Color32::WHITE).glyph(22.0).id("mobil-cihaz").show(ui, dev);
        kit::menu::popup_menu(&dresp, egui::RectAlign::TOP_END, |ui| self.device_menu(ui));
        let pr = kit::click(ui, play, "mobil-cal", if now.playing { t!("ortak.duraklat") } else { t!("ortak.cal") });
        let k = ds::anim(ui.ctx(), pr.id.with("ikon"), now.playing, 0.22);
        kit::morph::play_pause(ui.painter(), play.center(), 12.0, k, Color32::WHITE);
        if pr.clicked() {
            self.engine.send(Cmd::TogglePlay);
        } else if resp.clicked() {
            self.open_now_playing();
        }
        // İlerleme: kartın altında ince çizgi.
        let line = Rect::from_min_max(pos2(card.left() + 8.0, card.bottom() - 2.0), pos2(card.right() - 8.0, card.bottom()));
        ui.painter().rect_filled(line, 1.0, Color32::from_white_alpha(50));
        ui.painter().rect_filled(Rect::from_min_max(line.min, pos2(line.left() + line.width() * now.frac(), line.bottom())), 1.0, Color32::WHITE);
        if now.playing {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// Alt sekmeler: simge ve kısa ad; seçili olan beyaz. Zemin içeriğin üstünde aşağı doğru
    /// koyulaşır (kaydırılan içerik altında söner). `h`: sekmelerin kendi yüksekliği (altı
    /// ana ekran çubuğunun payı).
    pub(super) fn mobile_tabs(&mut self, ui: &mut egui::Ui, area: Rect, h: f32) {
        let fade = Rect::from_min_max(pos2(area.left(), area.top() - 90.0), area.max);
        let bg = ds::bg();
        let mut mesh = egui::Mesh::default();
        for (y, a) in [(fade.top(), 0.0), (area.top() - 8.0, 0.82), (area.top() + 14.0, 0.97), (fade.bottom(), 1.0)] {
            let c = bg.gamma_multiply(a);
            mesh.colored_vertex(pos2(fade.left(), y), c);
            mesh.colored_vertex(pos2(fade.right(), y), c);
        }
        for k in 0..3u32 {
            let i = k * 2;
            mesh.add_triangle(i, i + 1, i + 3);
            mesh.add_triangle(i, i + 3, i + 2);
        }
        ui.painter().with_clip_rect(Rect::from_min_max(pos2(fade.left(), area.top() - 90.0), fade.max)).add(mesh);
        let tabs = [
            (Route::Home, Icon::Home, t!("mobil.ana_sayfa")),
            (Route::Search, Icon::Search, t!("mobil.ara")),
            (Route::Library, Icon::Stack, t!("mobil.kutuphane")),
            (Route::Settings, Icon::Settings, t!("mobil.ayarlar")),
        ];
        let w = area.width() / tabs.len() as f32;
        let cur = self.nav.cur.clone();
        for (i, (route, icon, label)) in tabs.into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(area.left() + w * i as f32, area.top()), vec2(w, h));
            let on = match &route {
                Route::Library => matches!(cur, Route::Library | Route::List(_) | Route::Albums | Route::Artists | Route::Album(_) | Route::Artist(_) | Route::MadeForYou | Route::Discography(_)),
                Route::Search => matches!(cur, Route::Search | Route::Browse | Route::Category(_)),
                Route::Settings => matches!(cur, Route::Settings | Route::Stats | Route::Profile),
                r => *r == cur,
            };
            let resp = kit::click(ui, r, ("mobil-sekme", i), label);
            let press = ds::anim(ui.ctx(), resp.id.with("bas"), resp.is_pointer_button_down_on(), ds::FAST);
            let c = if on { ds::text() } else { ds::text2() };
            icons::paint_at(ui.painter(), pos2(r.center().x, r.top() + 18.0), 25.0 * (1.0 - 0.08 * press), icon, c);
            kit::text(ui, pos2(r.center().x, r.top() + 40.0), Align2::CENTER_CENTER, label, if on { crate::fonts::bold(10.5) } else { egui::FontId::proportional(10.5) }, c, w - 4.0);
            if resp.clicked() {
                if cur == route {
                    // Aynı sekmeye yeniden dokununca sayfanın başına (kaydırma sıfırlanır).
                    self.reset_page_state();
                    self.route_changed_at = ui.input(|i| i.time);
                } else {
                    // Sekmeler arası geçişte geçmiş sekmenin köküne iner (iOS sekme davranışı).
                    self.nav = crate::ui::nav::Nav::new(route.clone());
                    self.reset_page_state();
                    self.go(route);
                }
            }
        }
    }
}

/// Günün saatine göre selam (ana sayfanın başlığı).
fn greeting() -> String {
    use chrono::Timelike;
    match chrono::Local::now().hour() {
        5..=11 => t!("ana.gunaydin"),
        12..=17 => t!("ana.iyi_gunler"),
        18..=22 => t!("ana.iyi_aksamlar"),
        _ => t!("ana.iyi_geceler"),
    }
    .to_string()
}
