//! Üst sekmeli kabuk (Chill Vibes, design/refs/2-chill-vibes.webp): degrade zeminin üstünde
//! en üstte logo + sekmeler + geniş arama, solda kapaklı "Son çalınanlar" listesi, ortada buzlu
//! içerik kartı, sağda "Sık dinlediklerin" kartı, en altta tam genişlik oynatıcı şeridi.
//! Sayfalar `chill::*` ekranlarından; Chill ekranı olmayan rota kartın içinde ortak sayfayla.

use eframe::egui::{self, Align2, Color32, Rect, Sense, Stroke, Vec2, pos2, vec2};

use crate::ui::shell::{Shell, paint_backdrop};
use crate::{
    engine::Cmd,
    queue::Repeat,
    icons::{self, Icon},
    model::{Context, ListId},
    ui::{
        App, Route, ds,
        kit::{self, button, button::IconButton, slider},
    },
};

const TOP_H: f32 = 78.0;
const PLAYER_H: f32 = 96.0;
const SIDE_W: f32 = 300.0;
const SIDE_RAIL: f32 = 96.0;
const PANEL_W: f32 = 340.0;
const ROW: f32 = 92.0;
const COVER: f32 = 72.0;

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

/// Üst sekmeli düzenin dikdörtgenleri (saf; testlenir).
pub(crate) fn layout(screen: Rect, rail: bool, panel: bool) -> Shell {
    let topbar = Rect::from_min_size(screen.min, vec2(screen.width(), TOP_H));
    let player = Rect::from_min_max(pos2(screen.left(), screen.bottom() - PLAYER_H), screen.max);
    let rail = rail || screen.width() < 1000.0;
    let side_w = if rail { SIDE_RAIL } else { SIDE_W.min(screen.width() * 0.28) };
    let mid_top = topbar.bottom();
    let mid_bottom = player.top() - ds::S2;
    let side = Rect::from_min_max(pos2(screen.left(), mid_top), pos2(screen.left() + side_w, mid_bottom));
    let card_left = side.right() + ds::S2;
    let room = screen.right() - ds::S4 - card_left;
    let dockable = room - PANEL_W - ds::S3 >= 560.0;
    let activity = (panel && dockable).then(|| Rect::from_min_max(pos2(screen.right() - ds::S4 - PANEL_W, mid_top), pos2(screen.right() - ds::S4, mid_bottom)));
    let main = Rect::from_min_max(pos2(card_left, mid_top), pos2(activity.map_or(screen.right() - ds::S4, |a| a.left() - ds::S3), mid_bottom));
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
        paint_backdrop(ui.painter(), full);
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
        // İçerik kartı: buzlu beyaz, sayfa içinde kırpılır.
        let card = shell.main;
        kit::shadow(ui, card, ds::r_xl(), 24, [0, 8], ds::shadow(40));
        ui.painter().rect_filled(card, ds::r_xl(), ds::surface());
        ui.painter().rect_stroke(card, ds::r_xl(), Stroke::new(1.0, Color32::from_white_alpha(110)), egui::StrokeKind::Inside);
        self.wash_slot = None;
        {
            let _s = crate::ui::frame::span(crate::ui::frame::Part::Page);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(card));
            child.set_clip_rect(card.shrink(1.0).intersect(ui.clip_rect()));
            self.chill_page_area(&mut child, card, shell.content);
        }
        if let Some(a) = shell.activity {
            let _s = crate::ui::frame::span(crate::ui::frame::Part::Activity);
            self.listen_panel(ui, a);
        }
        {
            let _s = crate::ui::frame::span(crate::ui::frame::Part::Player);
            self.tabs_player(ui, shell.player);
        }
        let _s = crate::ui::frame::span(crate::ui::frame::Part::Overlay);
        self.toasts(ui, Rect::from_min_max(shell.main.min, shell.player.right_top()));
        self.title_band(ui, band);
        self.dialog(ui);
    }

    /// Üst çubuk: logo, sekmeler, arama, "⋯" (ayarlar ve araçlar), zil (yenilikler), profil.
    fn tabs_topbar(&mut self, ui: &mut egui::Ui, bar: Rect) {
        let cy = crate::ui::chrome::topbar_row_y(bar);
        let lights = crate::ui::chrome::lights().x;
        let mut x = bar.left() + lights.max(ds::S4) + ds::S3;
        // Logo: vurgu degradeli yuvarlak kare, içinde nota.
        let logo = Rect::from_center_size(pos2(x + 22.0, cy), Vec2::splat(44.0));
        let lr = kit::click(ui, logo, "chill-logo", t!("tema.sekme_ana"));
        kit::round_gradient(ui, logo, 12.0, ds::mix(ds::green(), Color32::WHITE, 0.15), ds::accent2(), true);
        icons::paint_at(ui.painter(), logo.center(), 24.0, Icon::Note, Color32::WHITE);
        if lr.clicked() {
            self.go(Route::Home);
        }
        x = logo.right() + ds::S5;
        let cur = self.nav.cur.clone();
        let mut go = None;
        for (route, name) in tabs() {
            let g = kit::galley(ui, name, ds::title(), ds::text(), 220.0);
            let r = Rect::from_min_size(pos2(x, cy - 20.0), vec2(g.size().x + 32.0, 40.0));
            let resp = kit::click(ui, r, ("chill-sekme", name), name);
            let on = tab_on(&route, &cur);
            let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            if on || hover > 0.0 {
                ui.painter().rect_filled(r, ds::r_m(), if on { ds::active() } else { kit::with_alpha(ds::active(), (160.0 * hover) as u8) });
            }
            ui.painter().galley_with_override_text_color(pos2(r.left() + 16.0, cy - g.size().y / 2.0), g, if on { ds::text() } else { ds::text2() });
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                go = Some(route);
            }
            x = r.right() + ds::S1;
        }
        // Sağ: profil, zil, ⋯; solunda geniş arama.
        let d = 44.0;
        let caption = crate::ui::chrome::caption_width();
        let right = bar.right() - if caption > 0.0 { caption + ds::S3 } else { ds::S5 };
        let avatar = Rect::from_center_size(pos2(right - d / 2.0, cy), Vec2::splat(d));
        self.topbar_avatar(ui, avatar, d);
        let bell = Rect::from_center_size(pos2(avatar.left() - ds::S3 - d / 2.0, cy), Vec2::splat(d));
        let badge = self.new_releases_badge();
        if IconButton::new(Icon::Bell, t!("tema.yenilikler")).tip(t!("tema.yenilikler")).circle(ds::circle()).fg(ds::icon_color()).glyph(21.0).show(ui, bell).clicked() {
            go = Some(Route::NewReleases);
        }
        if badge {
            ui.painter().circle_filled(bell.center() + vec2(9.0, -9.0), 4.5, ds::danger());
        }
        let dots = Rect::from_center_size(pos2(bell.left() - ds::S3 - d / 2.0, cy), Vec2::splat(d));
        let dresp = IconButton::new(Icon::Dots, t!("ust.ayarlar_istatistik")).tip(t!("ust.ayarlar_istatistik")).circle(ds::circle()).fg(ds::icon_color()).glyph(22.0).id("chill-menu").show(ui, dots);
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
            ui.separator();
            self.account_menu(ui, &name);
        });
        let search_r = dots.left() - ds::S3;
        let search_l = (x + ds::S5).max(search_r - 520.0);
        if search_r - search_l > 160.0 {
            let sr = Rect::from_min_max(pos2(search_l, cy - 22.0), pos2(search_r, cy + 22.0));
            self.search_field(ui, sr);
        }
        if let Some(r) = go {
            self.go(r);
        }
    }

    /// Sol: "Son çalınanlar" başlığı (+ yeni liste, daralt) ve kapaklı listeler.
    fn library_side(&mut self, ui: &mut egui::Ui, side: Rect, rail: bool) {
        let x0 = side.left() + ds::S4;
        let mut go = None;
        let head = Rect::from_min_max(pos2(side.left(), side.top()), pos2(side.right(), side.top() + 48.0));
        if !rail {
            icons::paint_at(ui.painter(), pos2(x0 + 12.0, head.center().y), 20.0, Icon::Playlist, ds::text2());
            kit::text(ui, pos2(x0 + 32.0, head.center().y), Align2::LEFT_CENTER, t!("tema.son_calinanlar"), ds::title(), ds::text2(), side.width() - 140.0);
            let col = Rect::from_center_size(pos2(side.right() - ds::S3 - 16.0, head.center().y), Vec2::splat(32.0));
            let add = Rect::from_center_size(pos2(col.left() - ds::S2 - 16.0, head.center().y), Vec2::splat(32.0));
            if IconButton::new(Icon::Plus, t!("macos.yeni_playlist")).tip(t!("macos.yeni_playlist")).fg(ds::text2()).glyph(20.0).show(ui, add).clicked() {
                let ctx = ui.ctx().clone();
                self.act(&ctx, crate::ui::actions::Action::NewPlaylist);
            }
            if IconButton::new(Icon::Sidebar, t!("macos.kenar_cubugu")).tip(t!("macos.kenar_cubugu")).fg(ds::text2()).glyph(20.0).show(ui, col).clicked() {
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
            // İlk satır Beğenilen şarkılar, sonra listeler (kütüphane sırasıyla: son çalınan önde).
            let liked_row = (ListId::LikedAll, t!("kenar.begenilenler").to_string(), None::<String>, Vec::<String>::new(), liked.len());
            let all = std::iter::once(liked_row).chain(rows.iter().map(|r| (r.id.clone(), r.name.clone(), r.image.clone(), r.covers.clone(), r.len)));
            for (id, name, image, covers, len) in all {
                let (full, resp) = kit::alloc(ui, vec2(area.width(), row_h));
                kit::label(&resp, egui::Role::Button, &name);
                let sel = cur == Route::List(id.clone());
                let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.context_menu_opened(), ds::FAST);
                if sel || hover > 0.0 {
                    ui.painter().rect_filled(full, 0.0, if sel { kit::with_alpha(ds::active(), 210) } else { kit::with_alpha(ds::active(), (150.0 * hover) as u8) });
                }
                let art = Rect::from_min_size(pos2(full.left() + if rail { (full.width() - cover) / 2.0 } else { ds::S4 + 4.0 }, full.center().y - cover / 2.0), Vec2::splat(cover));
                match &id {
                    ListId::LikedAll => kit::liked_tile(ui, art, 10.0),
                    ListId::Local(_) if image.is_none() => self.mosaic(ui, &covers, art, 10.0, Icon::Playlist),
                    _ => self.image(ui, image.as_deref(), art, 10.0, ds::well()),
                }
                // Kapağın altında parça sayısı rozeti: "♪ 121".
                if len > 0 {
                    let txt = len.to_string();
                    let g = kit::galley(ui, &txt, crate::fonts::bold(12.0), Color32::WHITE, 60.0);
                    let br = Rect::from_min_size(pos2(art.left() + 5.0, art.bottom() - 22.0), vec2(g.size().x + 26.0, 18.0));
                    ui.painter().rect_filled(br, 9.0, Color32::from_black_alpha(110));
                    icons::paint_at(ui.painter(), pos2(br.left() + 10.0, br.center().y), 11.0, Icon::Note, Color32::WHITE);
                    ui.painter().galley_with_override_text_color(pos2(br.left() + 19.0, br.center().y - g.size().y / 2.0), g, Color32::WHITE);
                }
                if !rail {
                    let tx = art.right() + ds::S4;
                    let here = now.context.as_ref().is_some_and(|c| c.ctx == Context::List(id.clone()));
                    let tw = full.right() - ds::S3 - tx - if here { 26.0 } else { 0.0 };
                    let g = kit::galley(ui, &name, ds::h3(), ds::text(), tw);
                    let gw = g.size().x;
                    ui.painter().galley_with_override_text_color(pos2(tx, full.center().y - g.size().y - 1.0), g, ds::text());
                    if here {
                        icons::paint_at(ui.painter(), pos2(tx + gw + 14.0, full.center().y - 12.0), 16.0, if now.playing { Icon::Volume } else { Icon::VolumeLow }, ds::text());
                    }
                    kit::text(ui, pos2(tx, full.center().y + 3.0), Align2::LEFT_TOP, t!("tema.calma_listesi"), ds::body(), ds::text2(), tw);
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
            ui.add_space(ds::S4);
        });
        if let Some(r) = go {
            self.go(r);
        }
    }

    /// Sağ kart: sık dinlediğin sanatçılar (fotoğraf, ad, parça sayısı) ve altta bugünün özeti.
    fn listen_panel(&mut self, ui: &mut egui::Ui, rect: Rect) {
        kit::shadow(ui, rect, ds::r_xl(), 24, [0, 8], ds::shadow(36));
        let top_h = (rect.height() - 190.0).max(200.0);
        let top = Rect::from_min_size(rect.min, vec2(rect.width(), top_h));
        ui.painter().rect_filled(top, ds::r_xl(), ds::panel());
        ui.painter().rect_stroke(top, ds::r_xl(), Stroke::new(1.0, Color32::from_white_alpha(110)), egui::StrokeKind::Inside);
        let x = top.left() + ds::S5;
        kit::text(ui, pos2(x, top.top() + 32.0), Align2::LEFT_CENTER, t!("tema.sik_dinlediklerin"), ds::title(), ds::text2(), top.width() - 80.0);
        let more = Rect::from_center_size(pos2(top.right() - ds::S5 - 14.0, top.top() + 32.0), Vec2::splat(30.0));
        let mut go = None;
        if IconButton::new(Icon::Dots, t!("sayfalar.tumunu_goster")).tip(t!("sayfalar.tumunu_goster")).fg(ds::text2()).glyph(20.0).show(ui, more).clicked() {
            go = Some(Route::Artists);
        }
        let artists = self.top_artists();
        let list = Rect::from_min_max(pos2(top.left(), top.top() + 62.0), pos2(top.right(), top.bottom() - ds::S3));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
        child.set_clip_rect(list.intersect(ui.clip_rect()));
        let rows = ((list.height() / 80.0).floor() as usize).max(1);
        for (i, a) in artists.iter().take(rows).enumerate() {
            let r = Rect::from_min_size(pos2(list.left(), list.top() + i as f32 * 80.0), vec2(list.width(), 80.0));
            let resp = child.interact(r, child.scope_id().with(("chill-sanatci", i)), Sense::click());
            let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            if hover > 0.0 {
                child.painter().rect_filled(r.shrink2(vec2(ds::S2, 2.0)), ds::r_m(), kit::with_alpha(ds::active(), (150.0 * hover) as u8));
            }
            let ph = Rect::from_min_size(pos2(x, r.center().y - 32.0), Vec2::splat(64.0));
            self.image(&child, a.image.as_deref(), ph, 12.0, ds::well());
            let tx = ph.right() + ds::S4;
            kit::text(&child, pos2(tx, r.center().y - 2.0), Align2::LEFT_BOTTOM, &a.name, ds::h3(), ds::text(), r.right() - tx - ds::S4);
            kit::text(&child, pos2(tx, r.center().y + 4.0), Align2::LEFT_TOP, &crate::ui::pages::n_tracks(a.tracks as usize), ds::body(), ds::text2(), r.right() - tx - ds::S4);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                go = Some(Route::Artist(a.key.clone()));
            }
        }
        if artists.is_empty() {
            kit::text_wrapped(&child, pos2(x, list.top() + 8.0), t!("tema.sanatci_yok"), ds::body(), ds::text2(), list.width() - 2.0 * ds::S5, 3);
        }
        // Alt kart: bugün ne kadar dinledin, istatistikler.
        let card = Rect::from_min_max(pos2(rect.left(), top.bottom() + ds::S3), rect.max);
        ui.painter().rect_filled(card, ds::r_xl(), ds::panel());
        ui.painter().rect_stroke(card, ds::r_xl(), Stroke::new(1.0, Color32::from_white_alpha(110)), egui::StrokeKind::Inside);
        let id = ui.make_persistent_id("chill-bugun");
        let t = ui.input(|i| i.time);
        let cached: Option<(f64, u64)> = ui.data(|d| d.get_temp(id));
        let today_ms = match cached {
            Some((at, ms)) if t - at < 10.0 => ms,
            _ => {
                let today = chrono::Local::now().format("%Y-%m-%d").to_string();
                let ms = self.engine.db.daily_listening(2).unwrap_or_default().iter().find(|d| d.0 == today).map_or(0, |d| d.1);
                ui.data_mut(|d| d.insert_temp(id, (t, ms)));
                ms
            }
        };
        let title = if today_ms > 0 { t!("tema.bugun", sure = crate::ui::data::fmt_long(today_ms)) } else { t!("tema.bugun_yok").to_string() };
        kit::text(ui, pos2(x, card.top() + 38.0), Align2::LEFT_CENTER, &title, crate::fonts::bold(20.0), ds::text(), card.width() - 2.0 * ds::S5);
        kit::text(ui, pos2(x, card.top() + 66.0), Align2::LEFT_CENTER, t!("tema.bugun_alt"), ds::body(), ds::text2(), card.width() - 2.0 * ds::S5);
        let b = Rect::from_min_max(pos2(x, card.bottom() - ds::S5 - 42.0), pos2(card.right() - ds::S5, card.bottom() - ds::S5));
        let resp = kit::click(ui, b, "chill-istatistik", t!("tema.istatistikler"));
        let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
        ui.painter().rect_filled(b, ds::r_m(), ds::mix(Color32::WHITE, ds::hover(), hover));
        kit::text(ui, b.center(), Align2::CENTER_CENTER, t!("tema.istatistikler"), ds::title(), ds::text(), b.width());
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            go = Some(Route::Stats);
        }
        if let Some(r) = go {
            self.go(r);
        }
    }

    /// Alt şerit: solda kapak + ad + kalp; ortada önceki / siyah oynat / sonraki, süre ve uzun
    /// ilerleme; sağda karıştır, tekrar, ses, büyük oynatıcı.
    fn tabs_player(&mut self, ui: &mut egui::Ui, bar: Rect) {
        let now = self.now();
        // Zemin: degradenin üstünde buzlu, üst kenarda ince ışık.
        let glass = self.glass_on() && self.gfx.glass(ui, bar, 0.0, Color32::from_rgba_unmultiplied(250, 246, 250, 120), 0.85);
        if !glass {
            ui.painter().rect_filled(bar, 0.0, kit::with_alpha(Color32::from_rgb(244, 238, 242), 225));
        }
        ui.painter().hline(bar.x_range(), bar.top() + 0.5, Stroke::new(1.0, Color32::from_white_alpha(140)));
        let cy = bar.center().y;
        let has = now.track.is_some();
        // ---- sol ----
        let cover = Rect::from_min_size(pos2(bar.left() + ds::S5, cy - 36.0), Vec2::splat(72.0));
        let tx = cover.right() + ds::S4;
        let left_w = (bar.width() * 0.22).clamp(220.0, 360.0);
        match &now.track {
            Some(t) => {
                let cr = kit::click(ui, cover, "chill-kapak", t!("oynatici.simdi_ac"));
                self.image(ui, now.art.as_deref().or(t.artwork.as_deref()), cover, 10.0, ds::well());
                if cr.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.open_now_playing();
                }
                let tw = left_w - (tx - bar.left()) - 40.0;
                kit::text(ui, pos2(tx, cy - 2.0), Align2::LEFT_BOTTOM, &t.title, ds::h3(), ds::text(), tw);
                kit::text(ui, pos2(tx, cy + 3.0), Align2::LEFT_TOP, &t.artist, ds::body(), ds::text2(), tw);
                let hr = Rect::from_center_size(pos2(bar.left() + left_w - 8.0, cy), Vec2::splat(30.0));
                if button::heart(ui, hr, "chill-kalp", now.liked).clicked() {
                    self.engine.send(Cmd::ToggleLike(t.clone()));
                }
            }
            None => {
                ui.painter().rect_filled(cover, 10.0, ds::well());
                icons::paint_at(ui.painter(), cover.center(), 24.0, Icon::Note, ds::text3());
                kit::text(ui, pos2(tx, cy), Align2::LEFT_CENTER, t!("oynatici.bos_baslik"), ds::title(), ds::text2(), left_w - 100.0);
            }
        }
        // ---- sağ ----
        let mut x = bar.right() - ds::S5;
        let exp = Rect::from_center_size(pos2(x - 16.0, cy), Vec2::splat(32.0));
        if IconButton::new(Icon::Expand, t!("oynatici.simdi_ac")).tip(t!("oynatici.simdi_ac")).fg(ds::icon_color()).glyph(22.0).enabled(has).show(ui, exp).clicked() {
            self.open_now_playing();
        }
        x = exp.left() - ds::S5;
        let vs = Rect::from_min_max(pos2(x - 96.0, cy - 10.0), pos2(x, cy + 10.0));
        if bar.width() > 1100.0 {
            if let Some(v) = slider::volume(ui, vs, now.volume, now.muted) {
                self.engine.send(Cmd::SetVolume(v));
            }
            x = vs.left() - ds::S2;
        }
        let vol = Rect::from_center_size(pos2(x - 16.0, cy), Vec2::splat(32.0));
        let level = if now.muted { 0.0 } else { now.volume };
        let vicon = if level <= 0.0 { Icon::Mute } else if level < 0.5 { Icon::VolumeLow } else { Icon::Volume };
        if IconButton::new(vicon, if now.muted { t!("oynatici.sesi_ac") } else { t!("oynatici.sessize_al") }).fg(ds::icon_color()).glyph(22.0).show(ui, vol).clicked() {
            self.toggle_mute();
        }
        let rp = Rect::from_center_size(pos2(vol.left() - ds::S4 - 16.0, cy), Vec2::splat(32.0));
        let (ricon, rtip) = match now.repeat {
            Repeat::Off => (Icon::Repeat, t!("oynatici.tekrar_kapali")),
            Repeat::All => (Icon::Repeat, t!("oynatici.tekrar_tumu")),
            Repeat::One => (Icon::RepeatOne, t!("oynatici.tekrar_tek")),
        };
        if crate::ui::shell::player::mode_button(ui, ricon, t!("oynatici.tekrarla"), rtip, rp, now.repeat != Repeat::Off).clicked() {
            self.engine.send(Cmd::CycleRepeat);
        }
        let sh = Rect::from_center_size(pos2(rp.left() - ds::S4 - 16.0, cy), Vec2::splat(32.0));
        if crate::ui::shell::player::mode_button(ui, Icon::Shuffle, t!("oynatici.karistir"), t!("oynatici.karistir_ac_ipucu"), sh, now.shuffle).clicked() {
            self.engine.send(Cmd::ToggleShuffle);
        }
        let right_end = sh.left() - ds::S6;
        // ---- orta: denetimler, süre, ilerleme ----
        let c0 = bar.left() + left_w + ds::S6;
        let prev = Rect::from_center_size(pos2(c0 + 18.0, cy), Vec2::splat(36.0));
        if IconButton::new(Icon::Prev, t!("ortak.onceki")).fg(ds::icon_color()).glyph(22.0).enabled(has).show(ui, prev).clicked() {
            self.engine.send(Cmd::Prev);
        }
        let play_c = pos2(prev.right() + ds::S5 + 26.0, cy);
        let play = Rect::from_center_size(play_c, Vec2::splat(54.0));
        let presp = kit::click(ui, play, "chill-oynat", if now.playing { t!("ortak.duraklat") } else { t!("ortak.cal") });
        let hv = ds::anim(ui.ctx(), presp.id.with("h"), presp.hovered(), ds::FAST);
        ui.painter().circle_filled(play_c, 27.0 + hv, Color32::from_rgb(14, 14, 16));
        let tp = ds::anim(ui.ctx(), presp.id.with("ikon"), now.playing, 0.26);
        kit::morph::play_pause(ui.painter(), play_c, 20.0, tp, Color32::WHITE);
        if presp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && has {
            self.engine.send(Cmd::TogglePlay);
        }
        let next = Rect::from_center_size(pos2(play.right() + ds::S5 + 18.0, cy), Vec2::splat(36.0));
        if IconButton::new(Icon::Next, t!("ortak.sonraki")).fg(ds::icon_color()).glyph(22.0).enabled(has).show(ui, next).clicked() {
            self.engine.send(Cmd::Next);
        }
        let tl = next.right() + ds::S6;
        let pos = self.seek_drag.map(|f| (f as f64 * now.dur as f64) as u64).unwrap_or(now.pos).min(now.dur);
        let (a, b) = if has && now.dur > 0 { (crate::model::fmt_duration(pos), crate::model::fmt_duration(now.dur)) } else { ("0:00".into(), "0:00".into()) };
        let ag = kit::galley(ui, &a, ds::body(), ds::text2(), 80.0);
        let bg = kit::galley(ui, &b, ds::body(), ds::text2(), 80.0);
        let bar_l = tl + ag.size().x + ds::S4;
        let bar_r = right_end - bg.size().x - ds::S4;
        ui.painter().galley_with_override_text_color(pos2(tl, cy - ag.size().y / 2.0), ag, ds::text2());
        if bar_r - bar_l > 60.0 {
            let seek = Rect::from_min_max(pos2(bar_l, cy - 2.0), pos2(bar_r, cy + 2.0));
            self.seek_bar(ui, seek, "chill-ilerleme", &now, 4.0);
            ui.painter().galley_with_override_text_color(pos2(bar_r + ds::S4, cy - bg.size().y / 2.0), bg, ds::text2());
        }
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
        let s = layout(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 700.0)), false, true);
        assert!(s.rail && s.activity.is_none(), "dar pencere: ray, panel yok");
    }
}
