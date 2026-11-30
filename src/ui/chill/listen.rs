//! Dinleme: Şimdi çalıyor "dinleme odası" (içerik kartı ile sağ sütun birleşir: solda sahne,
//! sağda buzlu "Sıradaki" sütunu), kuyruk ve sayfaya göre değişen sağ sütun (listede en çok
//! çalınan sanatçılar, albümde sanatçının diğerleri, sanatçıda benzerler, öteki sayfalarda sık
//! dinlediklerin ve bugünün özeti).

use eframe::egui::{self, Align2, Color32, Rect, Sense, Stroke, Vec2, pos2, vec2};

use crate::{
    engine::Cmd,
    icons::{self, Icon},
    model::ListId,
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
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("chill-oda").max_rect(stage.shrink(10.0)).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(stage.intersect(ui.clip_rect()));
        self.now_playing_page(&mut child);
        if wide {
            let col = Rect::from_min_max(pos2(stage.right(), card.top()), card.max).shrink2(vec2(ds::S4, ds::S5));
            self.up_next(ui, col);
        }
    }

    /// "Sıradaki": elle eklenenler ve bağlamın sıradakileri; tıklayınca oraya atlar.
    fn up_next(&mut self, ui: &mut egui::Ui, col: Rect) {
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

    /// Sağ sütun: sayfaya göre içerik. Üst kart bir kişi/yayın listesi, alt kart bugünün özeti.
    pub(crate) fn chill_side(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let rows = match self.nav.cur.clone() {
            Route::List(id) if !matches!(id, ListId::Search) => Some((t!("chill.listede_en_cok").to_string(), self.list_artists(&id))),
            Route::Album(key) => self.album_side(&key),
            Route::Artist(key) => self.artist_side(&key),
            _ => None,
        };
        match rows {
            Some((title, rows)) if !rows.is_empty() => {
                let top_h = (rect.height() - 190.0).max(200.0);
                let top = Rect::from_min_size(rect.min, vec2(rect.width(), top_h));
                self.side_people(ui, top, &title, &rows, None);
                self.side_today(ui, Rect::from_min_max(pos2(rect.left(), top.bottom() + ds::S3), rect.max));
            }
            _ => self.listen_panel(ui, rect),
        }
    }

    /// Listedeki parçalardan en çok geçen sanatçılar.
    fn list_artists(&mut self, id: &ListId) -> Vec<SideRow> {
        let (tracks, _, _) = self.tracks_of(id);
        let mut count: Vec<(String, String, usize, Option<String>)> = Vec::new();
        for t in tracks.iter().filter(|t| t.is_loaded()) {
            for (name, key) in t.artist_links() {
                match count.iter_mut().find(|c| c.1 == key) {
                    Some(c) => c.2 += 1,
                    None => count.push((name.to_string(), key.to_string(), 1, t.artwork.clone())),
                }
            }
        }
        count.sort_by_key(|c| std::cmp::Reverse(c.2));
        let known = self.top_artists();
        count
            .into_iter()
            .take(8)
            .map(|(name, key, n, art)| SideRow { image: known.iter().find(|a| a.key == key).and_then(|a| a.image.clone()).or(art), name, sub: crate::ui::pages::n_tracks(n), round: false, to: Route::Artist(key) })
            .collect()
    }

    fn album_side(&mut self, key: &str) -> Option<(String, Vec<SideRow>)> {
        let st = self.engine.state.lock().unwrap();
        let page = st.album_pages.get(key)?;
        let ap = st.artist_pages.get(&page.artist_key)?;
        let rows: Vec<SideRow> = ap
            .albums
            .iter()
            .chain(ap.singles.iter())
            .filter(|c| c.id != page.id)
            .take(8)
            .map(|c| SideRow {
                name: c.name.clone(),
                sub: [c.year.filter(|y| *y > 0).map(|y| y.to_string()), Some(crate::ui::pages::artist::kind_label(c.kind).to_string())].into_iter().flatten().collect::<Vec<_>>().join(" • "),
                image: c.image.clone(),
                round: false,
                to: if c.source == crate::model::Source::SoundCloud { Route::List(ListId::Playlist(c.source, c.id.clone())) } else { Route::Album(c.id.clone()) },
            })
            .collect();
        Some((t!("album.diskografi", ad = ap.name.clone()), rows))
    }

    fn artist_side(&mut self, key: &str) -> Option<(String, Vec<SideRow>)> {
        let st = self.engine.state.lock().unwrap();
        let p = st.artist_pages.get(key)?;
        let rows = p.related.iter().take(8).map(|a| SideRow { name: a.name.clone(), sub: t!("sayfalar.sanatci").to_string(), image: a.image.clone(), round: true, to: Route::Artist(a.key.clone()) }).collect();
        Some((t!("sanatci.hayranlar").to_string(), rows))
    }

    /// Üst kart: başlık, sağda "⋯" (isteğe bağlı sayfa), fotoğraflı satırlar.
    pub(crate) fn side_people(&mut self, ui: &mut egui::Ui, top: Rect, title: &str, rows: &[SideRow], more: Option<Route>) {
        kit::shadow(ui, top, ds::r_xl(), 24, [0, 8], ds::shadow(36));
        ui.painter().rect_filled(top, ds::r_xl(), ds::panel());
        ui.painter().rect_stroke(top, ds::r_xl(), Stroke::new(1.0, Color32::from_white_alpha(110)), egui::StrokeKind::Inside);
        let x = top.left() + ds::S5;
        kit::text(ui, pos2(x, top.top() + 32.0), Align2::LEFT_CENTER, title, ds::title(), ds::text2(), top.width() - 80.0);
        let mut go = None;
        if let Some(m) = more {
            let mr = Rect::from_center_size(pos2(top.right() - ds::S5 - 14.0, top.top() + 32.0), Vec2::splat(30.0));
            if IconButton::new(Icon::Dots, t!("sayfalar.tumunu_goster")).tip(t!("sayfalar.tumunu_goster")).fg(ds::text2()).glyph(20.0).show(ui, mr).clicked() {
                go = Some(m);
            }
        }
        let list = Rect::from_min_max(pos2(top.left(), top.top() + 62.0), pos2(top.right(), top.bottom() - ds::S3));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
        child.set_clip_rect(list.intersect(ui.clip_rect()));
        let n = ((list.height() / 80.0).floor() as usize).max(1);
        for (i, a) in rows.iter().take(n).enumerate() {
            let r = Rect::from_min_size(pos2(list.left(), list.top() + i as f32 * 80.0), vec2(list.width(), 80.0));
            let resp = child.interact(r, child.scope_id().with(("chill-yan", i)), Sense::click());
            let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            if hover > 0.0 {
                child.painter().rect_filled(r.shrink2(vec2(ds::S2, 2.0)), ds::r_m(), kit::with_alpha(ds::active(), (150.0 * hover) as u8));
            }
            let ph = Rect::from_min_size(pos2(x, r.center().y - 32.0), Vec2::splat(64.0));
            self.image(&child, a.image.as_deref(), ph, if a.round { 32.0 } else { 12.0 }, ds::well());
            let tx = ph.right() + ds::S4;
            kit::text(&child, pos2(tx, r.center().y - 2.0), Align2::LEFT_BOTTOM, &a.name, ds::h3(), ds::text(), r.right() - tx - ds::S4);
            kit::text(&child, pos2(tx, r.center().y + 4.0), Align2::LEFT_TOP, &a.sub, ds::body(), ds::text2(), r.right() - tx - ds::S4);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                go = Some(a.to.clone());
            }
        }
        if rows.is_empty() {
            kit::text_wrapped(&child, pos2(x, list.top() + 8.0), t!("tema.sanatci_yok"), ds::body(), ds::text2(), list.width() - 2.0 * ds::S5, 3);
        }
        if let Some(r) = go {
            self.go(r);
        }
    }

    /// Alt kart: bugün ne kadar dinledin, istatistikler.
    pub(crate) fn side_today(&mut self, ui: &mut egui::Ui, card: Rect) {
        ui.painter().rect_filled(card, ds::r_xl(), ds::panel());
        ui.painter().rect_stroke(card, ds::r_xl(), Stroke::new(1.0, Color32::from_white_alpha(110)), egui::StrokeKind::Inside);
        let x = card.left() + ds::S5;
        let (today_ms, _) = self.today_summary(ui.ctx());
        let title = if today_ms > 0 { t!("tema.bugun", sure = crate::ui::data::fmt_long(today_ms)) } else { t!("tema.bugun_yok").to_string() };
        kit::text(ui, pos2(x, card.top() + 38.0), Align2::LEFT_CENTER, &title, crate::fonts::bold(20.0), ds::text(), card.width() - 2.0 * ds::S5);
        kit::text(ui, pos2(x, card.top() + 66.0), Align2::LEFT_CENTER, t!("tema.bugun_alt"), ds::body(), ds::text2(), card.width() - 2.0 * ds::S5);
        let b = Rect::from_min_max(pos2(x, card.bottom() - ds::S5 - 42.0), pos2(card.right() - ds::S5, card.bottom() - ds::S5));
        let resp = kit::click(ui, b, "chill-istatistik", t!("tema.istatistikler"));
        let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
        ui.painter().rect_filled(b, ds::r_m(), ds::mix(Color32::WHITE, ds::hover(), hover));
        kit::text(ui, b.center(), Align2::CENTER_CENTER, t!("tema.istatistikler"), ds::title(), ds::text(), b.width());
        icons::paint_at(ui.painter(), pos2(b.right() - 22.0, b.center().y), 16.0, Icon::Stats, ds::text2());
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.go(Route::Stats);
        }
    }
}
