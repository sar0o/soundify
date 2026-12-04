//! Dinleme: Şimdi çalıyor "dinleme odası" (içerik kartı ile sağ sütun birleşir: solda sahne,
//! sağda buzlu "Sıradaki" sütunu), kuyruk ve sayfaya göre değişen sağ sütun (listede en çok
//! çalınan sanatçılar, albümde sanatçının diğerleri, sanatçıda benzerler, öteki sayfalarda sık
//! dinlediklerin ve bugünün özeti).

use eframe::egui::{self, Align2, Color32, Rect, Sense, Vec2, pos2, vec2};

use crate::{
    engine::Cmd,
    icons::Icon,
    queue::QueueItem,
    ui::{App, Route, ds, kit, kit::button::IconButton},
};

/// Sağ sütunun bir satırı: fotoğraf, ad, alt satır, gidilecek sayfa.
pub(crate) struct SideRow {
    pub name: String,
    pub sub: String,
    pub image: Option<String>,
    pub round: bool,
    pub to: Route,
}

/// Odanın sağındaki "Sıradaki" sütununun genişliği.
const NEXT_W: f32 = 360.0;

impl App {
    pub(crate) fn chill_now(&mut self, ui: &mut egui::Ui, card: Rect) {
        let wide = card.width() >= 1180.0 && self.now().track.is_some();
        let stage = if wide { Rect::from_min_max(card.min, pos2(card.right() - NEXT_W, card.bottom())) } else { card };
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("chill-oda").max_rect(stage).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(stage.intersect(ui.clip_rect()));
        self.chill_room(&mut child, stage);
        if wide {
            let col = Rect::from_min_max(pos2(stage.right(), card.top()), card.max).shrink2(vec2(ds::S4, ds::S5));
            self.up_next(ui, col);
        }
    }

    /// "Sıradaki": elle eklenenler ve bağlamın sıradakileri; tıklayınca oraya atlar.
    pub(super) fn up_next(&mut self, ui: &mut egui::Ui, col: Rect) {
        let (manual, upcoming, ctx_name) = {
            let st = self.engine.state.lock().unwrap();
            let manual: Vec<crate::model::Track> = st.queue.manual().cloned().collect();
            let upcoming: Vec<(usize, crate::model::Track)> = st.queue.upcoming(30).map(|(p, t)| (p, t.clone())).collect();
            (manual, upcoming, st.context.as_ref().map(|c| c.name.clone()))
        };
        kit::text(ui, pos2(col.left(), col.top() + 16.0), Align2::LEFT_CENTER, t!("chill.siradaki"), crate::fonts::bold(22.0), ds::text(), col.width() - 60.0);
        let more = Rect::from_center_size(pos2(col.right() - 16.0, col.top() + 16.0), Vec2::splat(32.0));
        if IconButton::new(Icon::Queue, t!("kuyruk.baslik")).tip(t!("kuyruk.baslik")).fg(ds::text2()).glyph(20.0).show(ui, more).clicked() {
            self.go(Route::Queue);
        }
        if let Some(n) = &ctx_name {
            kit::text(ui, pos2(col.left(), col.top() + 46.0), Align2::LEFT_CENTER, &t!("kuyruk.sonraki", ad = n), ds::body(), ds::text2(), col.width());
        }
        let list = Rect::from_min_max(pos2(col.left(), col.top() + 70.0), col.max);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("chill-siradaki").max_rect(list).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(list.intersect(ui.clip_rect()));
        let rows: Vec<(QueueItem, crate::model::Track)> = manual.into_iter().enumerate().map(|(i, t)| (QueueItem::Manual(i), t)).chain(upcoming.into_iter().map(|(p, t)| (QueueItem::Context(p), t))).collect();
        if rows.is_empty() {
            kit::text_wrapped(&child, pos2(list.left(), list.top() + 10.0), t!("kuyruk.liste_sonu"), ds::body(), ds::text2(), list.width(), 3);
            return;
        }
        let mut jump = None;
        egui::ScrollArea::vertical().id_salt("chill-siradaki-kay").auto_shrink(false).show(&mut child, |ui| {
            for (n, (item, t)) in rows.iter().enumerate() {
                let (r, resp) = kit::alloc(ui, vec2(ui.available_width(), 64.0));
                let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
                if hv > 0.0 {
                    ui.painter().rect_filled(r, 12.0, kit::with_alpha(ds::active(), (170.0 * hv) as u8));
                }
                let c = Rect::from_min_size(pos2(r.left() + 6.0, r.center().y - 24.0), Vec2::splat(48.0));
                self.image(ui, t.artwork.as_deref(), c, 8.0, ds::well());
                let tx = c.right() + ds::S3;
                let tw = r.right() - tx - ds::S3;
                kit::text(ui, pos2(tx, r.center().y - 1.0), Align2::LEFT_BOTTOM, &t.title, ds::title_bold(), ds::text(), tw);
                kit::text(ui, pos2(tx, r.center().y + 2.0), Align2::LEFT_TOP, &t.artist, ds::small(), ds::text2(), tw);
                if matches!(item, QueueItem::Manual(_)) {
                    ui.painter().circle_filled(pos2(r.right() - 10.0, r.center().y), 3.5, ds::green());
                }
                kit::label(&resp, egui::Role::Button, &format!("{} — {}", t.title, t.artist));
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.double_clicked() {
                    jump = Some(*item);
                }
                let _ = n;
                self.track_menu(&resp, t, &[kit::menu::Extra::RemoveFromQueue(*item)]);
            }
        });
        if let Some(i) = jump {
            self.engine.send(Cmd::JumpQueue(i));
        }
    }

    pub(crate) fn chill_queue(&mut self, ui: &mut egui::Ui, card: Rect) {
        let (covers, n) = {
            let st = self.engine.state.lock().unwrap();
            let c: Vec<Option<String>> = st.queue.current().into_iter().chain(st.queue.upcoming(8).map(|(_, t)| t)).map(|t| t.artwork.clone()).collect();
            (c, st.queue.manual_len() + st.queue.upcoming(500).count())
        };
        self.chill_wrapped(ui, card, t!("kuyruk.baslik"), &t!("chill.kuyruk_alt", n = n), &covers, |app, ui| app.queue_page(ui));
    }

    /// Sağ sütun (referans): her sayfada "Sık dinlediğin sanatçılar" kartı ve altında bugünün
    /// özeti.
    pub(crate) fn chill_side(&mut self, ui: &mut egui::Ui, rect: Rect) {
        self.listen_panel(ui, rect);
    }

    /// Üst kart (referanstaki "Top Artists"): düz gri, 18 px gri başlık, sağda ⋯ menüsü,
    /// 79'luk satırlar (64'lük köşeli fotoğraf, ad, alt satır); alt kenarda kırpılır.
    pub(crate) fn side_people(&mut self, ui: &mut egui::Ui, top: Rect, title: &str, rows: &[SideRow], more: Option<Route>) {
        ui.painter().rect_filled(top, super::prefs::card_r(), Color32::from_rgba_unmultiplied(233, 232, 234, 214));
        let x = top.left() + 32.0;
        kit::text(ui, pos2(x, top.top() + 43.0), Align2::LEFT_CENTER, title, crate::fonts::regular(18.0), ds::text2(), top.width() - 100.0);
        let mut go = None;
        let mr = Rect::from_center_size(pos2(top.right() - 41.0, top.top() + 43.0), Vec2::splat(32.0));
        let mresp = IconButton::new(Icon::Dots, t!("sahne.diger")).tip(t!("sahne.diger")).fg(ds::text2()).glyph(20.0).id("chill-yan-menu").show(ui, mr);
        kit::menu::animated(egui::Popup::menu(&mresp).align(egui::RectAlign::BOTTOM_END), &mresp, |ui| {
            if let Some(m) = &more
                && kit::menu::item(ui, Icon::Friends, t!("sayfalar.tumunu_goster")).clicked()
            {
                go = Some(m.clone());
                ui.close();
            }
            if kit::menu::item(ui, Icon::Stats, t!("tema.istatistikler")).clicked() {
                go = Some(Route::Stats);
                ui.close();
            }
            if kit::menu::item(ui, Icon::Sidebar, t!("tema.panel_kapat")).clicked() {
                self.set_activity(false);
                ui.close();
            }
        });
        let list = Rect::from_min_max(pos2(top.left(), top.top() + 78.0), pos2(top.right(), top.bottom()));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
        child.set_clip_rect(list.intersect(ui.clip_rect()).shrink2(vec2(0.0, 0.0)));
        let n = ((list.height() / 79.0).ceil() as usize).max(1);
        for (i, a) in rows.iter().take(n).enumerate() {
            let r = Rect::from_min_size(pos2(list.left(), list.top() + i as f32 * 79.0), vec2(list.width(), 79.0));
            let resp = child.interact(r, child.scope_id().with(("chill-yan", i)), Sense::click());
            let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            if hover > 0.0 {
                child.painter().rect_filled(r.shrink2(vec2(16.0, 2.0)), 14.0, Color32::from_rgba_unmultiplied(110, 100, 120, (34.0 * hover) as u8));
            }
            let base = Rect::from_min_size(pos2(x, r.center().y - 32.0), Vec2::splat(64.0));
            let ph = Rect::from_center_size(base.center(), base.size() * (1.0 + 0.04 * hover));
            if hover > 0.0 {
                kit::shadow(&child, ph, 12.0, 16, [0, 5], Color32::from_black_alpha((50.0 * hover) as u8));
            }
            self.image(&child, a.image.as_deref(), ph, if a.round { 32.0 } else { 12.0 }, ds::well());
            let tx = base.right() + 16.0;
            kit::text(&child, pos2(tx, r.center().y - 13.0), Align2::LEFT_CENTER, &a.name, crate::fonts::regular(18.5), ds::text(), r.right() - tx - 24.0);
            kit::text(&child, pos2(tx, r.center().y + 13.0), Align2::LEFT_CENTER, &a.sub, crate::fonts::regular(15.5), ds::text2(), r.right() - tx - 24.0);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                go = Some(a.to.clone());
            }
        }
        if rows.is_empty() {
            kit::text_wrapped(&child, pos2(x, list.top() + 8.0), t!("tema.sanatci_yok"), ds::body(), ds::text2(), list.width() - 64.0, 3);
        }
        if let Some(r) = go {
            self.go(r);
        }
    }

    /// Alt kart (referanstaki "Uninterrupted Music Awaits"): pembe-lila degrade (çalan
    /// kapağın rengiyle hafifçe renklenir), 22 px başlık, alt yazı ve tam genişlik beyaz düğme.
    pub(crate) fn side_today(&mut self, ui: &mut egui::Ui, card: Rect) {
        let now = self.now();
        let art = now.art.clone().or_else(|| now.track.as_ref().and_then(|t| t.artwork.clone()));
        let c = art.as_deref().and_then(crate::ui::images::cover_color).map(ds::ambient).unwrap_or(Color32::from_rgb(220, 160, 200));
        let tint = super::cover_fx::anim_color(ui.ctx(), egui::Id::NULL.with("chill-bugun-renk"), super::cover_fx::pastel(c, 0.3, 0.9), 0.9);
        let a = ds::mix(Color32::from_rgb(238, 208, 224), tint, 0.25);
        let b = ds::mix(Color32::from_rgb(226, 206, 232), tint, 0.15);
        kit::round_gradient(ui, card, super::prefs::card_r(), a, b, false);
        super::cover_fx::blobs_in(ui.painter(), card, super::prefs::card_r(), &[(card.right_top() + vec2(-60.0, 30.0), vec2(card.width() * 0.5, card.height() * 0.7), kit::with_alpha(Color32::from_rgb(244, 196, 220), 110))]);
        let x = card.left() + 32.0;
        let (today_ms, _) = self.today_summary(ui.ctx());
        let title = if today_ms > 0 { t!("tema.bugun", sure = crate::ui::data::fmt_long(today_ms)) } else { t!("tema.bugun_yok").to_string() };
        kit::text(ui, pos2(x, card.top() + 45.0), Align2::LEFT_CENTER, &title, crate::fonts::bold(22.0), ds::text(), card.width() - 64.0);
        kit::text(ui, pos2(x + 1.0, card.top() + 75.0), Align2::LEFT_CENTER, t!("tema.bugun_alt"), crate::fonts::regular(15.5), ds::text2(), card.width() - 64.0);
        let b = Rect::from_min_max(pos2(x, card.top() + 102.0), pos2(card.right() - 31.0, card.top() + 144.0)).intersect(card.shrink(8.0));
        let resp = kit::click(ui, b, "chill-istatistik", t!("tema.istatistikler"));
        let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
        let press = ds::anim(ui.ctx(), resp.id.with("p"), resp.is_pointer_button_down_on(), 0.08);
        let br = Rect::from_center_size(b.center(), b.size() * (1.0 - 0.015 * press));
        kit::shadow(ui, br, 10.0, 12, [0, 3], Color32::from_black_alpha((14.0 + 20.0 * hover) as u8));
        ui.painter().rect_filled(br, 10.0, Color32::WHITE);
        kit::text(ui, br.center(), Align2::CENTER_CENTER, t!("tema.istatistikler"), crate::fonts::regular(18.0), ds::text(), br.width());
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.go(Route::Stats);
        }
    }
}
