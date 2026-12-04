//! Ana sayfa: üstte selam afişi (degrade bant; solda "Günaydın" + bugün / seri / istatistikler,
//! sağda şu an çalanın kartı ya da son çalınanların kolajı), altında referansta sekmesi
//! olmayan sayfalara kısa yollar (Göz at, Radyo, Podcast'ler, Sana özel, Yenilikler), sonra
//! kadran ve kullanıcının sırasıyla raflar (Chill kartlarıyla).

use eframe::egui::{self, Align2, Color32, Rect, Vec2, pos2, vec2};

use crate::{
    engine::Cmd,
    icons::{self, Icon},
    ui::{App, Route, data::fmt_long, ds, kit},
};

const GREET_H: f32 = 214.0;

impl App {
    pub(crate) fn chill_home(&mut self, ui: &mut egui::Ui, card: Rect) {
        let r = Rect::from_min_size(card.min, vec2(card.width(), GREET_H));
        self.chill_greeting(ui, r);
        self.chill_body(ui, card, r.bottom(), "ana", |app, ui, _| {
            app.chill_shortcuts(ui);
            app.home_body(ui);
        });
    }

    fn chill_greeting(&mut self, ui: &mut egui::Ui, r: Rect) {
        let radius = super::prefs::card_r();
        let full = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() + radius + 2.0));
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("chill-selam").max_rect(r));
        child.set_clip_rect(r.intersect(ui.clip_rect()));
        let now = self.now();
        let art = now.art.clone().or_else(|| now.track.as_ref().and_then(|t| t.artwork.clone()));
        let tint = art.as_deref().and_then(crate::ui::images::cover_color).map(ds::ambient).unwrap_or_else(|| ds::mix(ds::green(), ds::accent2(), 0.5));
        kit::round_gradient(&child, full, radius, ds::mix(tint, super::kit::haze_hue(), 0.55), ds::mix(ds::accent2(), Color32::WHITE, 0.1), false);
        if art.is_some() {
            // Çalan kapağın bulanığı bütün afişte; soldan pembe pus yazının arkasını açar, sağa
            // doğru kapak görünür (dikiş yok).
            self.backdrop(&child, art.as_deref(), full, radius, None);
            // Pus kapağın kendi renginde, pembeye az çekilir: koyu kapakta %55 pembe karışım
            // gri-mor, çamurlu bir bant veriyordu.
            let haze = ds::mix(tint, super::kit::haze_hue(), 0.3);
            kit::round_gradient(&child, full, radius, kit::with_alpha(haze, 225), kit::with_alpha(haze, 20), false);
        }
        // Beyaz yazının arkası: soldan sağa sönen hafif bir gölge (açık kapaklarda okunurluk).
        let scrim = Rect::from_min_max(full.min, pos2(full.left() + full.width() * 0.62, full.bottom()));
        kit::round_gradient(&child, scrim, egui::CornerRadius { nw: radius as u8, sw: radius as u8, ne: 0, se: 0 }, Color32::from_black_alpha(46), Color32::TRANSPARENT, false);
        let pad = 32.0;
        let title = self.greeting_text();
        let g = kit::galley(&child, &title, crate::fonts::bold(46.0), Color32::WHITE, r.width() * 0.55);
        let ty = r.top() + pad + 10.0;
        child.painter().galley_with_override_text_color(pos2(r.left() + pad - 2.0, ty + 2.0), g.clone(), Color32::from_black_alpha(40));
        child.painter().galley_with_override_text_color(pos2(r.left() + pad - 2.0, ty), g.clone(), Color32::WHITE);
        // Bugün · seri · istatistikler
        let (today_ms, streak) = self.today_summary(ui.ctx());
        let y = ty + g.size().y + 22.0;
        let mut x = r.left() + pad;
        let line = if today_ms > 0 { t!("ana.bugun", sure = fmt_long(today_ms)) } else { t!("ana.bugun_yok").to_string() };
        icons::paint_at(child.painter(), pos2(x + 9.0, y), 18.0, Icon::Headphones, Color32::WHITE);
        x += 28.0 + kit::text(&child, pos2(x + 26.0, y), Align2::LEFT_CENTER, &line, crate::fonts::regular(16.0), Color32::from_white_alpha(235), 400.0);
        if streak >= 2 {
            icons::paint_at(child.painter(), pos2(x + 14.0, y), 18.0, Icon::Fire, Color32::from_rgb(255, 214, 150));
            x += 34.0 + kit::text(&child, pos2(x + 30.0, y), Align2::LEFT_CENTER, &t!("ana.seri", n = streak), crate::fonts::regular(16.0), Color32::from_white_alpha(235), 300.0);
        }
        let (_, open) = super::kit::glass_button(&child, pos2(r.left() + pad, r.bottom() - pad - 20.0), Align2::LEFT_CENTER, "chill-selam-istatistik", t!("ana.istatistikler"), Some(Icon::Stats));
        if open.clicked() {
            self.go(Route::Stats);
        }
        let _ = x;
        // Sağ: şu an çalan
        if let Some(t) = &now.track {
            let cs = r.height() - 2.0 * pad;
            let cover = Rect::from_min_size(pos2(r.right() - pad - cs, r.top() + pad), Vec2::splat(cs));
            kit::shadow(&child, cover, 16.0, 30, [0, 12], Color32::from_black_alpha(70));
            let cr = kit::click(&child, cover, "chill-selam-kapak", t!("oynatici.simdi_ac"));
            self.image(&child, art.as_deref(), cover, 16.0, ds::well());
            if cr.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.open_now_playing();
            }
            let tx = cover.left() - ds::S6;
            let tw = 300.0f32.min(cover.left() - r.left() - r.width() * 0.5);
            if tw > 120.0 {
                kit::text_spaced_font(&child, pos2(tx, cover.top() + 18.0), Align2::RIGHT_CENTER, &crate::i18n::upper(t!("ana.su_an_caliyor")), crate::fonts::bold(11.5), 1.4, Color32::from_white_alpha(220));
                kit::text(&child, pos2(tx, cover.top() + 50.0), Align2::RIGHT_CENTER, &t.title, crate::fonts::bold(22.0), Color32::WHITE, tw);
                kit::text(&child, pos2(tx, cover.top() + 78.0), Align2::RIGHT_CENTER, &t.artist, crate::fonts::regular(15.5), Color32::from_white_alpha(225), tw);
                let pc = pos2(tx - 28.0, cover.bottom() - 30.0);
                if super::kit::glow_play(&child, pc, 52.0, "chill-selam-oynat", now.playing, 1.0).clicked() {
                    self.engine.send(Cmd::TogglePlay);
                }
            }
        }
    }

    /// Referansta sekmesi olmayan sayfalara kısa yollar: buzlu karolar.
    fn chill_shortcuts(&mut self, ui: &mut egui::Ui) {
        let items: [(Icon, &str, Route); 5] = [
            (Icon::Browse, t!("kenar.goz_at"), Route::Browse),
            (Icon::Radio, t!("kenar.radyo"), Route::Radio),
            (Icon::Microphone, t!("kenar.podcastler"), Route::Podcasts),
            (Icon::Sparkle, t!("kenar.senin_icin"), Route::MadeForYou),
            (Icon::Bell, t!("kenar.yenilikler"), Route::NewReleases),
        ];
        let w = ui.available_width();
        let gap = ds::S3;
        let n = items.len() as f32;
        let tile_w = ((w - gap * (n - 1.0)) / n).max(120.0);
        let row = kit::space(ui, vec2(w, 64.0));
        let mut go = None;
        for (i, (icon, name, route)) in items.into_iter().enumerate() {
            let tr = Rect::from_min_size(pos2(row.left() + i as f32 * (tile_w + gap), row.top()), vec2(tile_w, 64.0));
            if tr.right() > row.right() + 1.0 {
                break;
            }
            let resp = kit::click(ui, tr, ("chill-kisayol", i), name);
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            ui.painter().rect_filled(tr, 18.0, Color32::from_white_alpha((120.0 + 80.0 * hv) as u8));
            ui.painter().rect_stroke(tr, 18.0, egui::Stroke::new(1.0, Color32::from_white_alpha(160)), egui::StrokeKind::Inside);
            let ic = Rect::from_center_size(pos2(tr.left() + 36.0, tr.center().y), Vec2::splat(40.0));
            kit::round_gradient(ui, ic, 12.0, ds::mix(ds::green(), Color32::WHITE, 0.1), ds::accent2(), true);
            icons::paint_at(ui.painter(), ic.center(), 21.0, icon, Color32::WHITE);
            kit::text(ui, pos2(ic.right() + ds::S3, tr.center().y), Align2::LEFT_CENTER, name, ds::title_bold(), ds::text(), tr.right() - ic.right() - ds::S4);
            if route == Route::NewReleases && self.new_releases_badge() {
                ui.painter().circle_filled(ic.right_top() + vec2(-2.0, 2.0), 5.0, ds::danger());
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                go = Some(route);
            }
        }
        if let Some(r) = go {
            self.go(r);
        }
    }
}
