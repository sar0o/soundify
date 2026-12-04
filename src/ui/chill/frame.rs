//! Üst sekmeli kabuk (Chill Vibes, design/refs/2-chill-vibes.webp): degrade zeminin üstünde
//! en üstte logo + sekmeler + geniş arama, solda kapaklı "Son çalınanlar" listesi, ortada buzlu
//! içerik kartı, sağda "Sık dinlediklerin" kartı, en altta tam genişlik oynatıcı şeridi.
//! Sayfalar `chill::*` ekranlarından; Chill ekranı olmayan rota kartın içinde ortak sayfayla.

use eframe::egui::{self, Align2, Color32, Rect, Vec2, pos2, vec2};

use crate::ui::shell::Shell;
use crate::{
    engine::Cmd,

    icons::{self, Icon},
    model::{Context, ListId},
    ui::{
        App, Route, ds,
        kit::{self, button::IconButton},
    },
};

use super::spec::{GAP, PANEL_W, PLAYER_GAP, PLAYER_H, SIDE_COVER as COVER, SIDE_ROW as ROW, SIDE_W, TOP_H};
const SIDE_RAIL: f32 = 96.0;

/// Sekmeler: (hedef, ad, hangi sayfalarda seçili görünür).
fn tabs() -> [(Route, &'static str); 4] {
    [(Route::Home, t!("tema.sekme_ana")), (Route::Library, t!("tema.sekme_listeler")), (Route::Albums, t!("tema.sekme_albumler")), (Route::Artists, t!("tema.sekme_sanatcilar"))]
}

fn tab_on(tab: &Route, cur: &Route) -> bool {
    match (tab, cur) {
        (Route::Library, Route::List(_) | Route::Library) => true,
        (Route::Albums, Route::Album(_) | Route::Albums) => true,
        (Route::Artists, Route::Artist(_) | Route::Discography(_) | Route::Artists) => true,
        _ => tab == cur,
    }
}

/// Üst çubuğun gri kare düğmesi (⋯, zil): köşeleri 10 px yuvarlak.
fn square_button(ui: &egui::Ui, r: Rect, icon: Icon, name: &str, id: &str) -> egui::Response {
    let resp = kit::click(ui, r, id, name).on_hover_text(name).on_hover_cursor(egui::CursorIcon::PointingHand);
    let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.is_pointer_button_down_on(), ds::FAST);
    ui.painter().rect_filled(r, super::spec::TOP_BTN_R, ds::mix(super::spec::PILL, ds::active(), hover));
    icons::paint_at(ui.painter(), r.center(), 21.0, icon, ds::mix(Color32::from_rgb(96, 96, 100), ds::text(), hover));
    kit::focus_ring(ui, &resp, r, super::spec::TOP_BTN_R);
    resp
}

/// Üst sekmeli düzenin dikdörtgenleri (saf; testlenir).
pub(crate) fn layout(screen: Rect, rail: bool, panel: bool) -> Shell {
    let topbar = Rect::from_min_size(screen.min, vec2(screen.width(), TOP_H));
    let player = Rect::from_min_max(pos2(screen.left(), screen.bottom() - PLAYER_H), screen.max);
    let rail = rail || screen.width() < 1000.0;
    let side_w = if rail { SIDE_RAIL } else { SIDE_W.min(screen.width() * 0.28) };
    let mid_top = topbar.bottom();
    let mid_bottom = player.top() - PLAYER_GAP;
    let side = Rect::from_min_max(pos2(screen.left(), mid_top), pos2(screen.left() + side_w, mid_bottom));
    let card_left = side.right() + GAP;
    let room = screen.right() - GAP - card_left;
    let dockable = room - PANEL_W - GAP >= 560.0;
    let activity = (panel && dockable).then(|| Rect::from_min_max(pos2(screen.right() - GAP - PANEL_W, mid_top), pos2(screen.right() - GAP, mid_bottom)));
    let main = Rect::from_min_max(pos2(card_left, mid_top), pos2(activity.map_or(screen.right() - GAP, |a| a.left() - GAP), mid_bottom));
    let content = Rect::from_min_max(pos2(main.left() + ds::S4, main.top() + ds::S4), pos2(main.right() - ds::S4, main.bottom()));
    Shell { side, rail, main, topbar, content, activity, drawer: None, dockable, player, tabs: None, inset: 0.0 }
}

impl App {
    pub(crate) fn frame_tabs(&mut self, ui: &mut egui::Ui, screen: Rect, full: Rect, band: Rect) {
        let shell = layout(screen, self.rail, self.show_activity);
        self.content_w = shell.content.width();
        ds::set_bottom_inset(ui.ctx(), 0.0);
        self.last_screen = screen;
        self.shell = shell;
        self.chill_backdrop(ui, full);
        self.drag_strip(ui, shell.topbar, "ust");
        let now = self.now();
        self.player_track_change(&now, ui.input(|i| i.time));
        {
            let _s = crate::ui::frame::span(crate::ui::frame::Part::Topbar);
            self.tabs_topbar(ui, shell.topbar);
        }
        {
            let _s = crate::ui::frame::span(crate::ui::frame::Part::Sidebar);
            self.library_side(ui, shell.side, shell.rail);
        }
        // İçerik kartı: buzlu beyaz, sayfa içinde kırpılır. Şimdi çalıyor'da kart sağ sütunu da
        // kaplar (tek "dinleme odası").
        let room = self.nav.cur == Route::NowPlaying;
        let card = match shell.activity {
            Some(a) if room => shell.main.union(a),
            _ => shell.main,
        };
        // Referansta kart düz gri, gölgesi yok denecek kadar az.
        kit::shadow(ui, card, super::prefs::card_r(), 24, [0, 6], ds::shadow(12));
        ui.painter().rect_filled(card, super::prefs::card_r(), super::spec::GRAY);
        self.wash_slot = None;
        {
            let _s = crate::ui::frame::span(crate::ui::frame::Part::Page);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(card));
            child.set_clip_rect(card.shrink(1.0).intersect(ui.clip_rect()));
            self.chill_page_area(&mut child, card);
        }
        if let Some(a) = shell.activity
            && !room
        {
            let _s = crate::ui::frame::span(crate::ui::frame::Part::Activity);
            self.chill_side(ui, a);
        }
        {
            let _s = crate::ui::frame::span(crate::ui::frame::Part::Player);
            self.tabs_player(ui, shell.player);
        }
        let _s = crate::ui::frame::span(crate::ui::frame::Part::Overlay);
        self.toasts(ui, Rect::from_min_max(shell.main.min, shell.player.right_top()));
        self.title_band(ui, band, None);
        self.dialog(ui);
    }

    /// Pencere zemini (referans): beyaz; sol sütunun alt yarısında, sağ altta ve oynatıcının
    /// arkasında çalan kapağın renginden yumuşak pastel bulutlar. Kapak değişince renkler
    /// yavaşça yenisine döner.
    fn chill_backdrop(&mut self, ui: &egui::Ui, full: Rect) {
        use super::cover_fx::{anim_color, blob, pastel};
        let p = ui.painter();
        p.rect_filled(full, 0.0, super::spec::WHITE);
        let mode = super::prefs::get().backdrop;
        if mode == super::prefs::Backdrop::Plain {
            return;
        }
        let now = self.now();
        let art = now.art.clone().or_else(|| now.track.as_ref().and_then(|t| t.artwork.clone()));
        let fixed = Color32::from_rgb(214, 150, 176);
        let c = if mode == super::prefs::Backdrop::Fixed { fixed } else { art.as_deref().and_then(crate::ui::images::cover_color).map(ds::ambient).unwrap_or(fixed) };
        let ctx = ui.ctx();
        let pink = anim_color(ctx, egui::Id::NULL.with("chill-bulut-pembe"), ds::mix(pastel(c, 0.4, 0.88), Color32::from_rgb(226, 178, 200), 0.55), 0.9);
        let peach = anim_color(ctx, egui::Id::NULL.with("chill-bulut-seftali"), ds::mix(pastel(c, 0.35, 0.86), Color32::from_rgb(226, 182, 166), 0.6), 0.9);
        let lilac = Color32::from_rgb(214, 206, 238);
        let (w, h) = (full.width(), full.height());
        blob(p, pos2(full.left() - w * 0.03, full.top() + h * 0.64), vec2(w * 0.26, h * 0.46), kit::with_alpha(pink, 215));
        blob(p, pos2(full.left() + w * 0.08, full.bottom() + h * 0.02), vec2(w * 0.2, h * 0.22), kit::with_alpha(lilac, 120));
        blob(p, pos2(full.right() + w * 0.02, full.bottom() + h * 0.04), vec2(w * 0.36, h * 0.5), kit::with_alpha(peach, 190));
        blob(p, pos2(full.left() + w * 0.6, full.bottom() + h * 0.1), vec2(w * 0.3, h * 0.16), kit::with_alpha(lilac, 70));
    }

    /// Üst çubuk (beyaz): logo, sekmeler (seçili hap sekmeler arasında kayar), geniş arama,
    /// gri kare ⋯ (ayarlar ve araçlar), zil (yenilikler) ve profil fotoğrafı.
    fn tabs_topbar(&mut self, ui: &mut egui::Ui, bar: Rect) {
        use super::spec::{PILL, SEARCH_W, TAB_H, TOP_BTN as D, TOP_BTN_R};
        let cy = crate::ui::chrome::topbar_row_y(bar);
        let lights = crate::ui::chrome::lights().x;
        let side = self.shell.side;
        let mut x = if self.shell.rail {
            if lights > 0.0 {
                // Daraltılmışken üçlü ışık kenar sütununun üstünde ortalanır; logo içerik kartının
                // sol kenarıyla aynı hizada başlar (ışıklara asla binmez).
                let after = crate::ui::chrome::lights_right().unwrap_or(lights) + ds::S3;
                (side.right() + GAP).max(after)
            } else {
                // Işık yok (Windows/Linux): logo dar sütunun ortasında.
                side.center().x - D / 2.0
            }
        } else {
            bar.left() + lights.max(ds::S4) + ds::S4
        };
        // Logo: uygulama simgesinin kendisi. Aydınlık temada beyaz kare + koyu işaret (koyu kare
        // beyaz çubukta delik gibi duruyordu), karanlıkta simgenin koyu karesi.
        let light = ds::is_light();
        let logo = Rect::from_center_size(pos2(x + D / 2.0, cy), Vec2::splat(D));
        let lr = kit::click(ui, logo, "chill-logo", t!("tema.sekme_ana"));
        let lh = ds::anim(ui.ctx(), lr.id.with("h"), lr.hovered(), ds::FAST);
        kit::shadow(ui, logo.translate(vec2(0.0, 2.0)), TOP_BTN_R, 10, [0, 3], Color32::from_black_alpha(if light { 22 } else { 36 }));
        let (base, hi) = if light { (Color32::WHITE, Color32::from_rgb(242, 242, 246)) } else { (Color32::from_rgb(17, 18, 24), Color32::from_rgb(40, 42, 52)) };
        ui.painter().rect_filled(logo, TOP_BTN_R, ds::mix(base, hi, 0.6 * lh));
        if light {
            ui.painter().rect_stroke(logo, TOP_BTN_R, egui::Stroke::new(1.0, Color32::from_black_alpha(14)), egui::StrokeKind::Inside);
        }
        let tex = crate::ui::chrome::mark_texture_for(ui.ctx(), light);
        let m = Rect::from_center_size(logo.center(), Vec2::splat(D * 0.62));
        ui.painter().image(tex.id(), m, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        if lr.clicked() {
            self.go(Route::Home);
        }
        x = logo.right() + ds::S4;
        let cur = self.nav.cur.clone();
        let mut go = None;
        let font = crate::fonts::regular(18.0);
        let mut slots = Vec::new();
        for (route, name) in tabs() {
            let g = kit::galley(ui, name, font.clone(), ds::text(), 220.0);
            let r = Rect::from_min_size(pos2(x, cy - TAB_H / 2.0), vec2(g.size().x + 32.0, TAB_H));
            x = r.right() + ds::S1;
            slots.push((route, name, g, r));
        }
        // Seçili hap: hedef sekmenin yerine kayar.
        if let Some((_, _, _, r)) = slots.iter().find(|(route, ..)| tab_on(route, &cur)) {
            let secs = if ds::reduced(ui.ctx()) { 0.0 } else { 0.24 };
            let l = ui.ctx().animate_value_with_time(egui::Id::NULL.with("chill-sekme-x"), r.left(), secs);
            let w = ui.ctx().animate_value_with_time(egui::Id::NULL.with("chill-sekme-w"), r.width(), secs);
            ui.painter().rect_filled(Rect::from_min_size(pos2(l, r.top()), vec2(w, r.height())), TOP_BTN_R, PILL);
        }
        for (route, name, g, r) in slots {
            let resp = kit::click(ui, r, ("chill-sekme", name), name);
            let on = tab_on(&route, &cur);
            let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() && !on, ds::FAST);
            if hover > 0.0 {
                ui.painter().rect_filled(r, TOP_BTN_R, kit::with_alpha(PILL, (150.0 * hover) as u8));
            }
            let col = if on { ds::text() } else { ds::mix(ds::text3(), ds::text(), hover * 0.6) };
            ui.painter().galley_with_override_text_color(pos2(r.left() + 16.0, cy - g.size().y / 2.0), g, col);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                go = Some(route);
            }
        }
        // Sağ: profil, zil, ⋯ (gri kareler); solunda geniş arama.
        let caption = crate::ui::chrome::caption_width();
        let right = bar.right() - if caption > 0.0 { caption + ds::S3 } else { 21.0 };
        let avatar = Rect::from_center_size(pos2(right - D / 2.0, cy), Vec2::splat(D));
        self.chill_avatar(ui, avatar);
        let bell = Rect::from_center_size(pos2(avatar.left() - 12.0 - D / 2.0, cy), Vec2::splat(D));
        let badge = self.new_releases_badge();
        if square_button(ui, bell, Icon::Bell, t!("tema.yenilikler"), "chill-zil").clicked() {
            go = Some(Route::NewReleases);
        }
        if badge {
            // Yeni yayın noktası: ilk görüldüğünde bir kez atar.
            let k = ds::anim(ui.ctx(), egui::Id::NULL.with("chill-zil-nokta"), true, 0.5);
            let pop = 1.0 + 0.6 * (k * std::f32::consts::PI).sin();
            ui.painter().circle_filled(bell.center() + vec2(8.0, -9.0), 5.5 * pop, Color32::WHITE);
            ui.painter().circle_filled(bell.center() + vec2(8.0, -9.0), 4.0 * pop, ds::danger());
        }
        let dots = Rect::from_center_size(pos2(bell.left() - 12.0 - D / 2.0, cy), Vec2::splat(D));
        let dresp = square_button(ui, dots, Icon::Dots, t!("ust.ayarlar_istatistik"), "chill-menu");
        let (name, _) = self.profile();
        kit::menu::animated(egui::Popup::menu(&dresp).align(egui::RectAlign::BOTTOM_END).gap(ds::S2), &dresp, |ui| {
            // Gece'deki üst çubuk düğmeleri burada: gizli oturum, Etkinlik/dinleme paneli.
            let private = self.engine.state.lock().unwrap().private_session;
            if kit::menu::item(ui, if private { Icon::Lock } else { Icon::Unlock }, if private { t!("ust.gizli_acik") } else { t!("ust.gizli_ac") }).clicked() {
                self.engine.send(Cmd::SetPrivate(!private));
                ui.close();
            }
            if kit::menu::item(ui, Icon::Friends, if self.show_activity { t!("tema.panel_kapat") } else { t!("tema.panel_ac") }).clicked() {
                let on = !self.show_activity;
                self.set_activity(on);
                ui.close();
            }
            if kit::menu::item(ui, Icon::Palette, t!("chill.kisisellestir")).clicked() {
                self.settings_anchor = Some("arayuz");
                go = Some(Route::Settings);
                ui.close();
            }
            ui.separator();
            self.account_menu(ui, &name);
        });
        let search_r = dots.left() - 12.0;
        let search_l = (x + ds::S5).max(search_r - SEARCH_W);
        if search_r - search_l > 160.0 {
            let sr = Rect::from_min_max(pos2(search_l, cy - D / 2.0), pos2(search_r, cy + D / 2.0));
            self.search_field(ui, sr);
        }
        if let Some(r) = go {
            self.go(r);
        }
    }

    /// Profil: köşeleri yuvarlak kare fotoğraf (yoksa gri kare içinde simge).
    fn chill_avatar(&mut self, ui: &mut egui::Ui, r: Rect) {
        let (name, img) = self.profile();
        let resp = kit::click(ui, r, "profil", t!("ust.profilim")).on_hover_text(&name);
        let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
        match img.filter(|u| !u.contains("default_avatar")) {
            Some(u) => {
                self.image(ui, Some(&u), r, super::spec::TOP_BTN_R, super::spec::PILL);
                if hover > 0.0 {
                    ui.painter().rect_filled(r, super::spec::TOP_BTN_R, Color32::from_white_alpha((40.0 * hover) as u8));
                }
            }
            None => {
                ui.painter().rect_filled(r, super::spec::TOP_BTN_R, ds::mix(super::spec::PILL, ds::active(), hover));
                icons::paint_at(ui.painter(), r.center(), 20.0, Icon::User, ds::icon_color());
            }
        }
        kit::focus_ring(ui, &resp, r, super::spec::TOP_BTN_R);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.go(Route::Profile);
        }
    }

    /// Sol: "Son çalınanlar" başlığı (+ yeni liste, daralt) ve kapaklı listeler. Seçili
    /// listenin gri bandı listeden listeye kayar; üzerine gelince kapak hafifçe büyür.
    fn library_side(&mut self, ui: &mut egui::Ui, side: Rect, rail: bool) {
        use super::spec::{SIDE_COVER_X, SIDE_HEAD_H};
        let x0 = side.left() + SIDE_COVER_X;
        let mut go = None;
        let head = Rect::from_min_max(pos2(side.left(), side.top()), pos2(side.right(), side.top() + SIDE_HEAD_H));
        if !rail {
            icons::paint_at(ui.painter(), pos2(x0 + 11.0, head.center().y), 21.0, Icon::Playlist, ds::text2());
            kit::text(ui, pos2(x0 + 30.0, head.center().y), Align2::LEFT_CENTER, t!("tema.son_calinanlar"), crate::fonts::regular(18.0), ds::text2(), side.width() - 140.0);
            let col = Rect::from_center_size(pos2(side.left() + 285.0_f32.min(side.width() - 20.0), head.center().y), Vec2::splat(32.0));
            let add = Rect::from_center_size(pos2(col.center().x - 49.0, head.center().y), Vec2::splat(32.0));
            if IconButton::new(Icon::Plus, t!("macos.yeni_playlist")).tip(t!("macos.yeni_playlist")).fg(ds::text2()).glyph(22.0).show(ui, add).clicked() {
                let ctx = ui.ctx().clone();
                self.act(&ctx, crate::ui::actions::Action::NewPlaylist);
            }
            if IconButton::new(Icon::Sidebar, t!("macos.kenar_cubugu")).tip(t!("macos.kenar_cubugu")).fg(ds::text2()).glyph(21.0).show(ui, col).clicked() {
                self.rail = true;
                let _ = self.engine.db.set("kenar_ray", "1");
            }
        } else {
            let open = Rect::from_center_size(head.center(), Vec2::splat(36.0));
            if IconButton::new(Icon::Sidebar, t!("macos.kenar_cubugu")).tip(t!("macos.kenar_cubugu")).fg(ds::text2()).glyph(20.0).show(ui, open).clicked() {
                self.rail = false;
                let _ = self.engine.db.set("kenar_ray", "0");
            }
        }
        let rows = self.sidebar_rows();
        let now = self.now();
        let cur = self.nav.cur.clone();
        let (liked, _, _) = self.tracks_of(&ListId::LikedAll);
        let area = Rect::from_min_max(pos2(side.left(), head.bottom()), side.max);
        let row_h = if rail { 80.0 } else { ROW };
        let cover = if rail { 60.0 } else { COVER };
        kit::vscroll(ui, area, "chill-kenar", |ui| {
            // Seçili bant satırlardan önce çizilsin diye yer ayrılır; yeri sonra bilinir.
            let band_slot = ui.painter().add(egui::Shape::Noop);
            let origin = ui.cursor().top();
            let mut sel_at = None;
            // İlk satır Beğenilen şarkılar, sonra listeler (kütüphane sırasıyla: son çalınan önde).
            let liked_row = (ListId::LikedAll, t!("kenar.begenilenler").to_string(), None::<String>, Vec::<String>::new(), liked.len());
            let all = std::iter::once(liked_row).chain(rows.iter().map(|r| (r.id.clone(), r.name.clone(), r.image.clone(), r.covers.clone(), r.len)));
            for (id, name, image, covers, len) in all {
                let (full, resp) = kit::alloc(ui, vec2(area.width(), row_h));
                kit::label(&resp, egui::Role::Button, &name);
                let sel = cur == Route::List(id.clone());
                if sel {
                    sel_at = Some(full.top() - origin);
                }
                let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.context_menu_opened(), ds::FAST);
                if hover > 0.0 && !sel {
                    ui.painter().rect_filled(full, 0.0, Color32::from_rgba_unmultiplied(110, 100, 120, (30.0 * hover) as u8));
                }
                let lift = if ds::reduced(ui.ctx()) { 0.0 } else { hover };
                let base = Rect::from_min_size(pos2(full.left() + if rail { (full.width() - cover) / 2.0 } else { SIDE_COVER_X }, full.center().y - cover / 2.0), Vec2::splat(cover));
                let art = Rect::from_center_size(base.center() - vec2(0.0, 1.5 * lift), base.size() * (1.0 + 0.035 * lift));
                if lift > 0.0 {
                    kit::shadow(ui, art, 12.0, 18, [0, 6], Color32::from_black_alpha((60.0 * lift) as u8));
                }
                match &id {
                    ListId::LikedAll => kit::liked_tile(ui, art, 12.0),
                    ListId::Local(_) if image.is_none() => self.mosaic(ui, &covers, art, 12.0, Icon::Playlist),
                    _ => self.image(ui, image.as_deref(), art, 12.0, ds::well()),
                }
                // Kapağın altında parça sayısı: koyu geçişin üstünde gölgeli beyaz "♪ 121".
                if len > 0 {
                    let fade = Rect::from_min_max(pos2(art.left(), art.bottom() - 30.0), art.max);
                    let shade = |q: egui::Pos2| Color32::from_black_alpha((120.0 * super::cover_fx::smooth((q.y - fade.top()) / fade.height())) as u8);
                    ui.painter().add(egui::Shape::mesh(super::cover_fx::grid(fade, 12.0, 1, 3, &shade, None)));
                    let txt = len.to_string();
                    let g = kit::galley(ui, &txt, crate::fonts::bold(14.0), Color32::WHITE, 60.0);
                    let by = art.bottom() - 12.0;
                    let ix = art.left() + 15.0;
                    icons::paint_at(ui.painter(), pos2(ix + 1.0, by + 1.0), 13.0, Icon::Note, Color32::from_black_alpha(90));
                    icons::paint_at(ui.painter(), pos2(ix, by), 13.0, Icon::Note, Color32::WHITE);
                    ui.painter().galley_with_override_text_color(pos2(ix + 8.0, by - g.size().y / 2.0 + 1.0), g.clone(), Color32::from_black_alpha(90));
                    ui.painter().galley_with_override_text_color(pos2(ix + 7.0, by - g.size().y / 2.0), g, Color32::WHITE);
                }
                if !rail {
                    let tx = base.right() + 16.0;
                    let here = now.context.as_ref().is_some_and(|c| c.ctx == Context::List(id.clone()));
                    let tw = full.right() - ds::S3 - tx - if here { 26.0 } else { 0.0 };
                    let g = kit::galley(ui, &name, crate::fonts::regular(18.5), ds::text(), tw);
                    let gw = g.size().x;
                    ui.painter().galley_with_override_text_color(pos2(tx, full.center().y - 13.5 - g.size().y / 2.0), g, ds::text());
                    if here {
                        // Çalan listenin yanında hoparlör (çalarken dalga dalga).
                        let ic = if now.playing { Icon::Volume } else { Icon::VolumeLow };
                        icons::paint_at(ui.painter(), pos2(tx + gw + 15.0, full.center().y - 13.5), 17.0, ic, ds::text());
                    }
                    kit::text(ui, pos2(tx, full.center().y + 12.5), Align2::LEFT_CENTER, t!("tema.calma_listesi"), crate::fonts::regular(15.5), ds::text2(), tw);
                }
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                if hover > 0.99 {
                    self.prefetch_list(&id);
                }
                if resp.double_clicked() {
                    self.play_list(&id);
                } else if resp.clicked() {
                    go = Some(Route::List(id.clone()));
                }
                if !matches!(id, ListId::LikedAll) {
                    self.list_menu(&resp, &id);
                }
            }
            if let Some(y) = sel_at {
                let secs = if ds::reduced(ui.ctx()) { 0.0 } else { 0.22 };
                let ay = ui.ctx().animate_value_with_time(egui::Id::NULL.with("chill-kenar-bant"), y, secs);
                let band = Rect::from_min_size(pos2(area.left(), origin + ay), vec2(area.width() - 5.0, row_h));
                ui.painter().set(band_slot, egui::Shape::rect_filled(band, 0.0, Color32::from_rgba_unmultiplied(110, 100, 120, 56)));
            }
            ui.add_space(ds::S4);
        });
        if let Some(r) = go {
            self.go(r);
        }
    }

    /// Sağ kart: sık dinlediğin sanatçılar (fotoğraf, ad, parça sayısı) ve altta bugünün özeti.
    pub(crate) fn listen_panel(&mut self, ui: &mut egui::Ui, rect: Rect) {
        // Referans: üst kart y 74–765, alt kart 777–952 (175), arası 12.
        let low_h = 175.0f32.min(rect.height() * 0.4);
        if super::prefs::get().side == super::prefs::Side::UpNext && self.nav.cur != Route::NowPlaying {
            // Sıradaki: aynı gri kartta, altında bugünün özeti.
            let top = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - low_h - GAP));
            ui.painter().rect_filled(top, super::prefs::card_r(), Color32::from_rgba_unmultiplied(233, 232, 234, 214));
            self.up_next(ui, top.shrink2(vec2(24.0, 24.0)));
            self.side_today(ui, Rect::from_min_max(pos2(rect.left(), rect.bottom() - low_h), rect.max));
            return;
        }
        let top = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - low_h - GAP));
        let rows: Vec<super::listen::SideRow> = self
            .top_artists()
            .into_iter()
            .map(|a| {
                let mut sub = crate::ui::pages::n_tracks(a.tracks as usize);
                if a.albums > 0 {
                    sub = format!("{sub}  •  {}", t!("chill.album_sayisi", n = a.albums));
                }
                super::listen::SideRow { name: a.name.clone(), sub, image: a.image.clone(), round: false, to: Route::Artist(a.key.clone()) }
            })
            .collect();
        self.side_people(ui, top, t!("chill.sik_sanatcilar"), &rows, Some(Route::Artists));
        self.side_today(ui, Rect::from_min_max(pos2(rect.left(), rect.bottom() - low_h), rect.max));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_layout_keeps_parts_apart() {
        for (w, h) in [(1920.0, 1080.0), (1440.0, 900.0), (1100.0, 720.0)] {
            let scr = Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h));
            for panel in [false, true] {
                let s = layout(scr, false, panel);
                assert!(s.main.left() > s.side.right() && s.main.bottom() < s.player.top() && s.main.top() >= s.topbar.bottom(), "{w}: {s:?}");
                assert!(s.content.width() >= 400.0, "{w}: içerik dar");
                if let Some(a) = s.activity {
                    assert!(a.left() > s.main.right() && a.right() <= w);
                }
                assert_eq!(s.player.width(), w, "oynatıcı tam genişlik");
            }
        }
        // Referans penceresi (1900×1068): kart 317–1440 × 74–952, sağ sütun 1451'den 437,
        // oynatıcı 963'ten 105.
        let s = layout(Rect::from_min_size(pos2(0.0, 0.0), vec2(1900.0, 1068.0)), false, true);
        let near = |a: f32, b: f32| (a - b).abs() <= 2.0;
        assert!(near(s.main.left(), 317.0) && near(s.main.right(), 1439.0) && near(s.main.top(), 74.0) && near(s.main.bottom(), 952.0), "kart: {:?}", s.main);
        let a = s.activity.expect("sağ sütun");
        assert!(near(a.left(), 1451.0) && near(a.width(), 437.0), "sağ sütun: {a:?}");
        assert!(near(s.player.top(), 963.0) && near(s.side.width(), 305.0), "oynatıcı/kenar: {:?} {:?}", s.player, s.side);
        let s = layout(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 700.0)), false, true);
        assert!(s.rail && s.activity.is_none(), "dar pencere: ray, panel yok");
    }
}
