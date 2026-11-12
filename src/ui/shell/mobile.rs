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
        // Telefonda kaydırma çubukları ince ve yüzer (yalnız kaydırırken belirir).
        if ds::TOUCH && !ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::NULL.with("telefon-kaydirma"))).unwrap_or(false) {
            ui.ctx().all_styles_mut(|st| {
                st.spacing.scroll = egui::style::ScrollStyle::floating();
                st.spacing.scroll.floating_width = 3.0;
                st.spacing.scroll.bar_width = 3.0;
            });
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::NULL.with("telefon-kaydirma"), true));
        }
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

    /// Üst çubuk (masaüstündeki gibi daire düğmeler): kök sayfada solda sayfanın başlığı, sağda
    /// profil fotoğrafı ve sayfanın eylemi; alt sayfada solda geri (ayarların bir kategorisinde
    /// yanında kategorinin adı).
    fn phone_topbar(&mut self, ui: &mut egui::Ui, bar: Rect) {
        let d = 40.0;
        let cy = bar.center().y;
        let cur = self.nav.cur.clone();
        let left = bar.left() + ds::S4;
        let right = bar.right() - ds::S4 - crate::ui::chrome::caption_width();
        let detail = cur == Route::Settings && self.settings_detail;
        // Kaydırınca üst çubuğun zemini (durum çubuğunun arkasına dek) ve ince alt çizgi belirir.
        let scrolled = crate::ui::pages::page_scroll(ui.ctx());
        let k = ds::anim(ui.ctx(), egui::Id::NULL.with("ust-zemin"), scrolled > 6.0, ds::MED);
        if k > 0.0 {
            let band = Rect::from_min_max(pos2(bar.left(), ui.ctx().viewport_rect().top()), bar.max);
            let mut p = ui.painter().clone();
            p.set_clip_rect(band.expand(1.0));
            p.rect_filled(band, 0.0, ds::bg().gamma_multiply(0.96 * k));
            p.line_segment([band.left_bottom(), band.right_bottom()], egui::Stroke::new(1.0, ds::divider().gamma_multiply(k)));
        }
        // Alt sayfada başlık kartı ekrandan çıkınca adı üst çubuğun ortasında belirir.
        if !is_root(&cur)
            && !detail
            && let Some((title, after)) = crate::ui::pages::page_title_after(ui.ctx())
        {
            let t = ((scrolled - after + 30.0) / 40.0).clamp(0.0, 1.0);
            if t > 0.0 {
                let w = bar.width() - 2.0 * (ds::S4 + d + ds::S3);
                kit::text(ui, pos2(bar.center().x, cy + 6.0 * (1.0 - t)), Align2::CENTER_CENTER, &title, crate::fonts::bold(16.0), ds::text().gamma_multiply(t), w);
            }
        }
        if !is_root(&cur) || detail {
            let back = Rect::from_center_size(pos2(left + d / 2.0, cy), Vec2::splat(d));
            if IconButton::new(Icon::Back, t!("ust.geri")).circle(ds::circle()).fg(ds::text()).glyph(20.0).show(ui, back).clicked() {
                if detail {
                    self.settings_detail = false;
                } else {
                    self.back();
                }
            }
            if detail {
                let title = crate::ui::pages::settings_section_label(self.settings_cat);
                kit::text(ui, pos2(back.right() + 12.0, cy), Align2::LEFT_CENTER, title, ds::h2(), ds::text(), right - back.right() - 20.0);
            }
            return;
        }
        // Profil: dairede fotoğraf; dokununca profil sayfası.
        let av = Rect::from_center_size(pos2(right - d / 2.0, cy), Vec2::splat(d));
        let (_, img) = self.profile();
        let resp = kit::click(ui, av, "telefon-profil", t!("ust.profilim"));
        ui.painter().circle_filled(av.center(), d / 2.0, ds::circle());
        if img.is_some() {
            self.person_avatar(ui, img.as_deref(), av.center(), d / 2.0 - 4.0);
        } else {
            icons::paint_at(ui.painter(), av.center(), 19.0, Icon::User, ds::icon_color());
        }
        if resp.clicked() {
            self.go(Route::Profile);
        }
        let act = Rect::from_center_size(pos2(av.left() - ds::S3 - d / 2.0, cy), Vec2::splat(d));
        let mut title_right = av.left() - ds::S3;
        match cur {
            Route::Library => {
                title_right = act.left() - ds::S2;
                if IconButton::new(Icon::Plus, t!("kutuphane.yeni_playlist")).circle(ds::circle()).fg(ds::text()).glyph(20.0).id("telefon-yeni").show(ui, act).clicked() {
                    self.dialog = Some(Dialog::new_playlist(self.new_local_name(), Vec::new()));
                }
            }
            Route::Home => {
                title_right = act.left() - ds::S2;
                if IconButton::new(Icon::ChartBar, t!("ust.istatistikler")).circle(ds::circle()).fg(ds::text()).glyph(20.0).id("telefon-istatistik").show(ui, act).clicked() {
                    self.go(Route::Stats);
                }
            }
            _ => {}
        }
        let title = match cur {
            Route::Home => {
                let name = self.engine.state.lock().unwrap().profile.as_ref().map(|p| p.0.clone()).unwrap_or_default();
                match name.split_whitespace().next() {
                    Some(first) => format!("{}, {first}", greeting()),
                    None => greeting(),
                }
            }
            Route::Search => t!("mobil.ara").to_string(),
            Route::Library => t!("kutuphane.playlistlerin").to_string(),
            _ => t!("mobil.ayarlar").to_string(),
        };
        // Büyük başlık kaydırınca küçülür (iOS'un büyük başlığı gibi).
        let shrink = (scrolled / 60.0).clamp(0.0, 1.0);
        let size = ds::h1().size * (1.0 - 0.28 * shrink);
        kit::text(ui, pos2(left, cy), Align2::LEFT_CENTER, &title, crate::fonts::bold(size), ds::text(), title_right - left);
        // Masaüstünde dar pencerede yeni sürüm: başlığın altında değil, eylemin solunda küçük hap.
        let up = self.engine.state.lock().unwrap().update.clone();
        if up.available.is_some() && !ds::TOUCH && cur == Route::Home {
            let text = match up.progress {
                Some(p) => t!("ust.indiriliyor", n = format!("{:.0}", p * 100.0)),
                None => t!("ust.guncelle").to_string(),
            };
            let (_, r) = button::pill(ui, pos2(title_right, cy + 34.0), Align2::RIGHT_CENTER, "telefon-guncelle", &text, Some(Icon::Download));
            if r.clicked() && up.progress.is_none() {
                self.engine.send(Cmd::InstallUpdate);
            }
        }
    }

    /// Kart oynatıcı (masaüstündeki oynatıcı çubuğunun telefon hali): kapağın renginde yuvarlak
    /// kart; kapak, başlık ve sanatçı (başka cihazda çalıyorsa o cihaz), kalp ve beyaz çal
    /// düğmesi; altında yeşil ilerleme. Dokununca büyük oynatıcı, yana kaydırınca önceki/sonraki.
    pub(super) fn mobile_player(&mut self, ui: &mut egui::Ui, area: Rect) {
        let now = self.now();
        let Some(t) = now.track.clone() else { return };
        let card = Rect::from_min_max(pos2(area.left() + ds::S2, area.top() + 4.0), pos2(area.right() - ds::S2, area.bottom() - 4.0));
        let tint = self.player_tint(ui, now.art.as_deref());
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
            crate::ui::ds::tick(ui.ctx());
        }
        ui.data_mut(|d| d.insert_temp(id.with("dx"), dx));
        kit::shadow(ui, card, ds::R_L, 20, [0, 8], ds::shadow(120));
        kit::round_gradient(ui, card, ds::R_L, ds::mix(ds::surface(), tint, 0.5), ds::mix(ds::surface(), tint, 0.28), false);
        ui.painter().rect_stroke(card, ds::R_L, egui::Stroke::new(1.0, ds::veil(16)), egui::StrokeKind::Inside);
        // Parça değişince kapak ve yazılar sağdan kayarak gelir.
        let since = (ui.input(|i| i.time) - self.fx.changed_at) as f32;
        let swap = if ds::reduced(ui.ctx()) || !(0.0..0.35).contains(&since) { 1.0 } else { 1.0 - (1.0 - since / 0.35).powi(3) };
        if swap < 1.0 {
            crate::ui::ds::tick(ui.ctx());
        }
        let shift = vec2(dx * 0.8 + 18.0 * (1.0 - swap), 0.0);
        let cover = Rect::from_min_size(pos2(card.left() + 10.0, card.center().y - 22.0), Vec2::splat(44.0)).translate(shift);
        let play = pos2(card.right() - 30.0, card.center().y);
        let heart = Rect::from_center_size(pos2(play.x - 44.0, card.center().y), Vec2::splat(30.0));
        let tx = cover.right() + 12.0;
        let tw = heart.left() - 8.0 - tx;
        {
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt("mobil-kart-ic").max_rect(card));
            child.set_clip_rect(Rect::from_min_max(card.min, pos2(heart.left() - 4.0, card.bottom())).intersect(ui.clip_rect()));
            child.set_opacity(0.2 + 0.8 * swap);
            self.image(&child, now.art.as_deref(), cover, ds::R_S, ds::well());
            kit::marquee(&child, egui::Id::NULL.with("mobil-baslik"), pos2(tx + shift.x, card.center().y - 1.0), Align2::LEFT_BOTTOM, &t.title, ds::title_bold(), ds::text(), tw, Some(self.fx.changed_at.max(0.0)));
            let remote = self.engine.state.lock().unwrap().connect.remote.as_ref().filter(|r| !r.here).map(|r| r.name.clone());
            match remote {
                Some(d) => {
                    icons::paint_at(child.painter(), pos2(tx + 6.0, card.center().y + 11.0), 13.0, Icon::Speaker, ds::green());
                    kit::text(&child, pos2(tx + 16.0, card.center().y + 2.0), Align2::LEFT_TOP, &d, ds::small(), ds::green(), tw - 16.0);
                }
                None => {
                    kit::text(&child, pos2(tx + shift.x, card.center().y + 2.0), Align2::LEFT_TOP, &t.artist, ds::small(), ds::text2(), tw);
                }
            }
        }
        if button::heart(ui, heart, "mobil-kalp", now.liked).clicked() {
            let at = ui.input(|i| i.time);
            self.toggle_like_ui(&t, now.liked, at);
        } else if self.play_button(ui, play, 40.0, "mobil", &now, true) {
            self.engine.send(Cmd::TogglePlay);
        } else if resp.clicked() {
            self.open_now_playing();
        }
        // İlerleme: kartın alt kenarında ince yeşil çizgi.
        let line = Rect::from_min_max(pos2(card.left() + ds::R_L, card.bottom() - 3.0), pos2(card.right() - ds::R_L, card.bottom() - 1.0));
        ui.painter().rect_filled(line, 1.0, ds::veil(30));
        ui.painter().rect_filled(Rect::from_min_max(line.min, pos2(line.left() + line.width() * now.frac(), line.bottom())), 1.0, ds::green());
        if now.playing {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// Alt sekmeler (kenar çubuğunun telefon hali): kenar çubuğu renginde şerit; seçili sekmenin
    /// simgesinin arkasında yuvarlak vurgu, adı kalın. `h`: sekmelerin kendi yüksekliği (altı ana
    /// ekran çubuğunun payı).
    pub(super) fn mobile_tabs(&mut self, ui: &mut egui::Ui, area: Rect, h: f32) {
        // Üstte içerik şeride doğru söner (kaydırılan son satırlar kesik görünmesin).
        let fade = Rect::from_min_max(pos2(area.left(), area.top() - 28.0), pos2(area.right(), area.top()));
        kit::round_gradient(ui, fade, 0.0, Color32::TRANSPARENT, ds::sidebar(), true);
        ui.painter().rect_filled(area, 0.0, ds::sidebar());
        ui.painter().line_segment([area.left_top(), area.right_top()], egui::Stroke::new(1.0, ds::divider()));
        let tabs = [
            (Route::Home, Icon::Home, t!("mobil.ana_sayfa")),
            (Route::Search, Icon::Search, t!("mobil.ara")),
            (Route::Library, Icon::Stack, t!("mobil.kutuphane")),
            (Route::Settings, Icon::Settings, t!("mobil.ayarlar")),
        ];
        let w = area.width() / tabs.len() as f32;
        let cur = self.nav.cur.clone();
        let is_on = |route: &Route| match route {
            Route::Library => matches!(cur, Route::Library | Route::List(_) | Route::Albums | Route::Artists | Route::Album(_) | Route::Artist(_) | Route::MadeForYou | Route::Discography(_)),
            Route::Search => matches!(cur, Route::Search | Route::Browse | Route::Category(_)),
            Route::Settings => matches!(cur, Route::Settings | Route::Stats | Route::Profile),
            r => *r == cur,
        };
        // Hangi sekmeden gelindiyse o sekme yanar (Ana sayfadan açılan İstatistikler "Ayarlar"ı
        // yakıyordu); geçmişte kök sayfa yoksa sayfanın kendi sekmesi.
        let from_root = self.nav.root_of(is_root).and_then(|root| tabs.iter().position(|(r, _, _)| r == root));
        let active = from_root.or_else(|| tabs.iter().position(|(r, _, _)| is_on(r)));
        // Seçili sekmenin vurgusu sekmeler arasında yaylanarak kayar.
        if let Some(sel) = active {
            let target = area.left() + w * (sel as f32 + 0.5);
            let x = if ds::reduced(ui.ctx()) { target } else { ui.ctx().animate_value_with_time(egui::Id::NULL.with("sekme-vurgu"), target, 0.28) };
            let moving = (x - target).abs() / w;
            let pill = Rect::from_center_size(pos2(x, area.top() + 19.0), vec2(58.0 + 22.0 * moving.min(1.0), 30.0));
            ui.painter().rect_filled(pill, 15.0, ds::active());
        }
        for (i, (route, icon, label)) in tabs.into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(area.left() + w * i as f32, area.top()), vec2(w, h));
            let on = active == Some(i);
            let resp = kit::click(ui, r, ("mobil-sekme", i), label);
            let press = ds::anim(ui.ctx(), resp.id.with("bas"), resp.is_pointer_button_down_on(), ds::FAST);
            let ic = pos2(r.center().x, r.top() + 19.0);
            let c = if on { ds::text() } else { ds::text2() };
            // Seçilince simge kısa bir sıçrama yapar.
            let sel = ds::anim(ui.ctx(), resp.id.with("secim"), on, 0.32);
            let pop = if on { (sel * std::f32::consts::PI).sin() * 0.2 } else { 0.0 };
            icons::paint_at(ui.painter(), ic, 22.0 * (1.0 - 0.08 * press + pop), icon, if on { ds::green() } else { c });
            kit::text(ui, pos2(r.center().x, r.top() + 44.0), Align2::CENTER_CENTER, label, if on { crate::fonts::bold(11.0) } else { egui::FontId::proportional(11.0) }, c, w - 4.0);
            if resp.clicked() {
                if route == Route::Settings {
                    self.settings_detail = false;
                }
                if cur == route {
                    // Aynı sekmeye yeniden dokununca sayfanın başına.
                    self.reset_page_state();
                    self.route_changed_at = ui.input(|i| i.time);
                } else {
                    // Sekmeler arası geçişte geçmiş o sekmenin köküne iner.
                    self.nav = crate::ui::nav::Nav::new(route.clone());
                    self.reset_page_state();
                    self.go(route);
                    self.nav_dir = 0;
                    self.route_changed_at = ui.input(|i| i.time);
                    #[cfg(target_os = "ios")]
                    crate::ios::haptic(0);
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
