//! Mini oynatıcı: pencere küçülüp her zaman üstte duran kompakt bir oynatıcıya döner
//! (⌥⌘M, oynatıcıdaki düğme ya da Pencere menüsü). Bulanık kapak zemini, kapak, kayan başlık,
//! sanatçılar, önceki · oynat · sonraki, beğen ve altta ilerleme. Zeminden sürükleyince pencere
//! taşınır; sağ üstteki düğme (ya da kapağa çift tıklama) eski boyuta döndürür.

use eframe::egui::{self, Align2, Color32, Rect, Sense, Vec2, ViewportCommand, pos2, vec2};

use crate::{
    engine::Cmd,
    icons::Icon,
    ui::{
        App, ds,
        kit::{self, button, button::IconButton},
    },
};

/// Mini oynatıcıya geçmeden önceki pencere boyu (geri dönüşte).
pub(crate) struct Mini {
    pub prev: Vec2,
}

const SIZE: Vec2 = Vec2::new(400.0, 136.0);

impl App {
    /// Mini oynatıcıyı aç/kapa.
    pub(crate) fn toggle_mini(&mut self, ctx: &egui::Context) {
        match self.mini.take() {
            Some(m) => {
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
                ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(760.0, 560.0)));
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(m.prev));
            }
            None => {
                let prev = ctx.input(|i| i.viewport().inner_rect).map_or(vec2(1440.0, 940.0), |r| r.size());
                self.mini = Some(Mini { prev });
                ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(300.0, 120.0)));
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(SIZE));
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
            }
        }
    }

    pub(crate) fn mini_player(&mut self, ui: &mut egui::Ui) {
        // Mini oynatıcı kapağın koyu zemininde: açık temada da beyaz yazı.
        let _dark = ds::dark_scope();
        let r = ui.max_rect();
        let now = self.now();
        let t_now = ui.input(|i| i.time);
        // Zemin: sürükleyince pencere taşınır.
        let drag = ui.interact(r, ui.make_persistent_id("mini-zemin"), Sense::click_and_drag());
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        ui.painter().rect_filled(r, 0.0, ds::bg());
        if self.backdrop(ui, now.art.as_deref(), r, 0.0, (now.playing && !ds::reduced(ui.ctx())).then_some(t_now)) {
            ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(150));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        }
        let pad = 16.0;
        let size = (r.height() - 2.0 * pad - 6.0).min(104.0);
        let cover = Rect::from_min_size(r.min + vec2(pad, (r.height() - size) / 2.0 - 3.0), Vec2::splat(size));
        kit::shadow(ui, cover, ds::R_M, 18, [0, 6], Color32::from_black_alpha(140));
        self.image(ui, now.art.as_deref(), cover, ds::R_M, ds::well());
        let cr = kit::click(ui, cover, "mini-kapak", t!("mini.buyuk_don"));
        if cr.on_hover_text(t!("mini.cift_tikla")).double_clicked() {
            let ctx = ui.ctx().clone();
            self.toggle_mini(&ctx);
            return;
        }
        let x = cover.right() + 14.0;
        let tw = r.right() - x - 44.0;
        match &now.track {
            Some(t) => {
                let title = if t.is_loaded() { t.title.as_str() } else { "…" };
                kit::marquee(ui, egui::Id::NULL.with("mini-baslik"), pos2(x, cover.top() + 4.0), Align2::LEFT_TOP, title, ds::title_bold(), ds::text(), tw, Some(self.fx.changed_at.max(0.0)));
                kit::text(ui, pos2(x, cover.top() + 26.0), Align2::LEFT_TOP, &t.artist, ds::small(), Color32::from_white_alpha(200), tw);
            }
            None => {
                kit::text(ui, pos2(x, cover.top() + 4.0), Align2::LEFT_TOP, t!("oynatici.bos_baslik"), ds::title_bold(), ds::text2(), tw);
            }
        }
        // Denetimler.
        let cy = cover.bottom() - 22.0;
        let has = now.track.is_some();
        if IconButton::new(Icon::Prev, t!("ortak.onceki")).fg(ds::text()).glyph(20.0).enabled(has).id("mini-onceki").show(ui, Rect::from_center_size(pos2(x + 16.0, cy), Vec2::splat(32.0))).clicked() {
            self.engine.send(Cmd::Prev);
        }
        if self.play_button(ui, pos2(x + 60.0, cy), 38.0, "mini", &now, has) {
            self.engine.send(Cmd::TogglePlay);
        }
        if IconButton::new(Icon::Next, t!("ortak.sonraki")).fg(ds::text()).glyph(20.0).enabled(has).id("mini-sonraki").show(ui, Rect::from_center_size(pos2(x + 104.0, cy), Vec2::splat(32.0))).clicked() {
            self.engine.send(Cmd::Next);
        }
        if let Some(t) = now.track.clone()
            && button::heart(ui, Rect::from_center_size(pos2(x + 146.0, cy), Vec2::splat(22.0)), "mini", now.liked).clicked()
        {
            let at = ui.input(|i| i.time);
            self.toggle_like_ui(&t, now.liked, at);
        }
        // Sağ üst: büyük pencereye dön.
        let back = Rect::from_center_size(pos2(r.right() - 22.0, r.top() + 22.0), Vec2::splat(30.0));
        if IconButton::new(Icon::Expand, t!("mini.buyuk_don")).tip(t!("mini.buyuk_ipucu")).fg(ds::text()).glyph(17.0).show(ui, back).clicked() {
            let ctx = ui.ctx().clone();
            self.toggle_mini(&ctx);
            return;
        }
        // Altta ilerleme.
        let bar = Rect::from_min_max(pos2(r.left(), r.bottom() - 4.0), pos2(r.right(), r.bottom()));
        self.seek_bar(ui, bar, "mini-ilerleme", &now, 3.0);
    }
}
