//! Chill'in büyük oynatıcısı ("dinleme odası"): açık, pastel; kapağın bulanık hali beyaz pusun
//! altında, köşelerde kapağın ve vurgunun renginden bulutlar. Solda büyük kapak (kendi
//! renginde gölge, coşkuda vuruşla nabız), sağında bağlam hapı, büyük başlık, gri kare eylem
//! düğmeleri, canlı söz kartı (yoksa sıradaki), ilerleme, vurgu degradeli oynat düğmesi ve ses.
//!
//! Sözler, künye ve yorumlar sekmelerinde oda kapağın koyu rengine döner (yazılar beyaz):
//! geçiş yumuşak, aynı kart. Coşku ve sanatçı sahneleri varsayılan büyük oynatıcıyla ortak
//! (`App::now_hype`), böylece senkron tek yerde.

use eframe::egui::{self, Align2, Color32, Rect, Sense, Vec2, pos2, vec2};

use super::cover_fx::{blob, crossfade, ease_out, pastel};
use crate::{
    engine::Cmd,
    icons::{self, Icon},
    model::{Source, Track},
    queue::{QueueItem, Repeat},
    ui::{
        App, Route,
        data::{Now, context_route},
        ds,
        kit::{self, button},
        pages::lyrics::{current_line, line_sweep},
    },
};

/// Yarı saydam iki rengin karışımı (ön çarpımlı; `ds::mix` saydamları griye çeker).
fn pm(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}

/// Odanın gri kare düğmesi (açık zeminde gri, koyu zeminde beyaz cam). `on` vurgu dolgusu.
fn room_button(ui: &egui::Ui, r: Rect, icon: Icon, name: &str, id: &str, dark: f32, on: bool, accent: [Color32; 3]) -> egui::Response {
    let resp = kit::click(ui, r, id, name).on_hover_text(name).on_hover_cursor(egui::CursorIcon::PointingHand);
    let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.is_pointer_button_down_on(), ds::FAST);
    let pr = ds::anim(ui.ctx(), resp.id.with("p"), resp.is_pointer_button_down_on(), 0.08);
    let on_k = ds::anim(ui.ctx(), resp.id.with("on"), on, ds::MED);
    let rr = r.shrink(1.5 * pr);
    let light = pm(Color32::from_white_alpha(150), Color32::from_white_alpha(235), hv);
    let glass = Color32::from_white_alpha((26.0 + 24.0 * hv) as u8);
    ui.painter().rect_filled(rr, 12.0, pm(light, glass, dark));
    if on_k > 0.01 {
        kit::round_gradient(ui, rr.shrink(rr.width() / 2.0 * (1.0 - on_k)), 12.0, accent[0], accent[2], true);
    }
    let ic = ds::mix(ds::mix(super::spec::ICON, Color32::WHITE, dark), Color32::WHITE, on_k);
    icons::paint_at(ui.painter(), rr.center(), 20.0, icon, ic);
    kit::focus_ring(ui, &resp, r, 12.0);
    resp
}

/// Kayan haplı sekmeler (üst çubuktaki gibi).
fn room_tabs(ui: &egui::Ui, left_center: egui::Pos2, items: &[(u8, &str, Icon)], cur: u8, dark: f32) -> Option<u8> {
    let font = crate::fonts::regular(16.5);
    let h = 40.0;
    let mut x = left_center.x;
    let mut slots = Vec::new();
    for (id, name, icon) in items {
        let g = kit::galley(ui, name, font.clone(), ds::text(), 220.0);
        let r = Rect::from_min_size(pos2(x, left_center.y - h / 2.0), vec2(g.size().x + 58.0, h));
        x = r.right() + 4.0;
        slots.push((*id, *name, *icon, g, r));
    }
    let outer = Rect::from_min_max(slots[0].4.min - vec2(4.0, 4.0), slots.last().map_or(left_center, |s| s.4.max) + vec2(4.0, 4.0));
    ui.painter().rect_filled(outer, 14.0, pm(Color32::from_white_alpha(120), Color32::from_white_alpha(18), dark));
    if let Some((.., r)) = slots.iter().find(|s| s.0 == cur) {
        let secs = if ds::reduced(ui.ctx()) { 0.0 } else { 0.24 };
        let l = ui.ctx().animate_value_with_time(egui::Id::NULL.with("chill-oda-sekme-x"), r.left(), secs);
        let w = ui.ctx().animate_value_with_time(egui::Id::NULL.with("chill-oda-sekme-w"), r.width(), secs);
        let pill = Rect::from_min_size(pos2(l, r.top()), vec2(w, r.height()));
        kit::shadow(ui, pill, 11.0, 10, [0, 3], Color32::from_black_alpha((26.0 * (1.0 - dark)) as u8));
        ui.painter().rect_filled(pill, 11.0, pm(Color32::WHITE, Color32::from_white_alpha(40), dark));
    }
    let mut picked = None;
    for (id, name, icon, g, r) in slots {
        let resp = kit::click(ui, r, ("chill-oda-sekme", id), name).on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = id == cur;
        let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() && !on, ds::FAST);
        let base = ds::mix(Color32::from_rgb(22, 21, 26), Color32::WHITE, dark);
        let col = if on { base } else { base.gamma_multiply(0.55 + 0.3 * hv) };
        icons::paint_at(ui.painter(), pos2(r.left() + 24.0, r.center().y), 17.0, icon, col);
        ui.painter().galley_with_override_text_color(pos2(r.left() + 42.0, r.center().y - g.size().y / 2.0), g, col);
        if resp.clicked() && !on {
            picked = Some(id);
        }
    }
    picked
}

impl App {
    /// Odanın sahnesi (`chill_now` sağ sütunu ayrıca çizer).
    pub(super) fn chill_room(&mut self, ui: &mut egui::Ui, stage: Rect) {
        let now = self.now();
        let prefs = super::prefs::get();
        let radius = prefs.radius;
        let Some(t) = now.track.clone() else {
            ui.painter().rect_filled(stage, radius, super::spec::GRAY);
            let c = stage.center();
            blob(ui.painter(), c, vec2(stage.width() * 0.35, stage.height() * 0.3), Color32::from_rgba_unmultiplied(226, 186, 206, 120));
            icons::paint_at(ui.painter(), c - vec2(0.0, 40.0), 44.0, Icon::Headphones, ds::text3());
            kit::text(ui, c + vec2(0.0, 18.0), Align2::CENTER_CENTER, t!("simdi.bos_baslik"), crate::fonts::bold(26.0), ds::text(), stage.width() - 80.0);
            kit::text(ui, c + vec2(0.0, 52.0), Align2::CENTER_CENTER, t!("simdi.bos_aciklama"), crate::fonts::regular(16.0), ds::text2(), stage.width() - 80.0);
            return;
        };
        if self.requested_pages.insert(format!("soz:{}", t.id)) {
            self.engine.send(Cmd::LoadLyrics(t.clone()));
        }
        if t.source == Source::SoundCloud {
            self.request_comments(&t.id);
        }
        let lyrics = self.engine.state.lock().unwrap().lyrics.clone().filter(|(id, _)| *id == t.id).map(|(_, r)| r);
        let has_lyrics = matches!(lyrics, Some(Ok(Some(_))));
        let t_now = ui.input(|i| i.time);
        ui.allocate_rect(stage, Sense::hover());
        let ctx = ui.ctx().clone();
        let reduced = ds::reduced(&ctx);
        let live = !reduced && now.playing && self.mem.effects() && self.engine.db.get("canli_zemin").ok().flatten().as_deref() != Some("0");
        let tint = now.art.as_deref().and_then(crate::ui::images::cover_color).map(ds::ambient).unwrap_or(Color32::from_rgb(200, 150, 180));
        let accent = prefs.accent.stops(Some(tint));

        // ---- sekmeler ----
        let mut tabs: Vec<(u8, &str, Icon)> = vec![(0, t!("simdi.sekme_oynatici"), Icon::Disc), (1, t!("simdi.sekme_sozler"), Icon::Lyrics)];
        if t.source == Source::SoundCloud {
            tabs.push((2, t!("simdi.sekme_yorumlar"), Icon::Comment));
        } else {
            tabs.push((3, t!("simdi.sekme_kunye"), Icon::Users));
        }
        if !tabs.iter().any(|(i, ..)| *i == self.now_tab) {
            self.now_tab = 0;
        }
        // Sözler/künye/yorumlar: oda kapağın koyu rengine döner.
        let dark = ds::anim(&ctx, egui::Id::NULL.with("chill-oda-koyu"), self.now_tab != 0, 0.45);

        // ---- zemin: gri kart, bulanık kapak, beyaz pus, renk bulutları ----
        ui.painter().rect_filled(stage, radius, super::spec::GRAY);
        {
            let mut bg = ui.new_child(egui::UiBuilder::new().max_rect(stage));
            bg.set_opacity(0.9);
            self.backdrop(&bg, now.art.as_deref(), stage, radius, live.then_some(t_now));
        }
        let veil = 1.0 - dark;
        ui.painter().rect_filled(stage, radius, kit::with_alpha(ds::mix(Color32::from_rgb(252, 249, 252), pastel(tint, 0.3, 1.0), 0.3), (165.0 * veil) as u8));
        let painter = ui.painter().with_clip_rect(stage.intersect(ui.clip_rect()));
        let drift = if live { t_now as f32 } else { 0.0 };
        let (w, h) = (stage.width(), stage.height());
        super::cover_fx::blobs_in(
            &painter,
            stage,
            radius,
            &[
                (pos2(stage.left() + w * (0.08 + 0.02 * (drift * 0.21).sin()), stage.top() + h * 0.12), vec2(w * 0.42, h * 0.42), kit::with_alpha(pastel(tint, 0.55, 0.95), (190.0 * veil) as u8)),
                (pos2(stage.right() - w * (0.06 + 0.02 * (drift * 0.17).cos()), stage.bottom() - h * 0.08), vec2(w * 0.46, h * 0.44), kit::with_alpha(pastel(accent[1], 0.45, 0.96), (170.0 * veil) as u8)),
            ],
        );
        if dark > 0.0 {
            let deep = ds::mix(tint, Color32::from_rgb(10, 10, 14), 0.55);
            ui.painter().rect_filled(stage, radius, kit::with_alpha(deep, (232.0 * dark) as u8));
            super::cover_fx::blobs_in(&painter, stage, radius, &[(stage.center_top() + vec2(0.0, h * 0.1), vec2(w * 0.6, h * 0.5), kit::with_alpha(tint, (70.0 * dark) as u8))]);
        }
        if live {
            ds::tick_hz(&ctx, 30.0);
        }

        // ---- coşku / sahne (ortak) ----
        let shake = self.now_hype(ui, &t, &now, &lyrics, stage, tint, t_now);

        // ---- üst: sekmeler, sağda coşku, ⋯, kuyruk, kapat ----
        let bar_y = stage.top() + 40.0;
        if let Some(i) = room_tabs(ui, pos2(stage.left() + 28.0, bar_y), &tabs, self.now_tab, dark) {
            self.now_tab = i;
        }
        let close = Rect::from_center_size(pos2(stage.right() - 44.0, bar_y), Vec2::splat(42.0));
        if room_button(ui, close, Icon::ChevronDown, t!("simdi.kapat"), "chill-oda-kapat", dark, false, accent).clicked() {
            self.back();
        }
        let q = close.translate(vec2(-52.0, 0.0));
        if room_button(ui, q, Icon::Queue, t!("simdi.kuyruk"), "chill-oda-kuyruk", dark, false, accent).clicked() {
            self.go(Route::Queue);
        }
        let more = q.translate(vec2(-52.0, 0.0));
        let mresp = room_button(ui, more, Icon::Dots, t!("simdi.diger"), "chill-oda-menu", dark, false, accent);
        kit::menu::popup_menu(&mresp, egui::RectAlign::BOTTOM_END, |ui| {
            kit::menu::heading(ui, t!("simdi.kapak_stili"));
            for (vinyl, icon, label) in [(false, Icon::Square, t!("simdi.kapak_kare")), (true, Icon::Vinyl, t!("simdi.kapak_plak"))] {
                if kit::menu::item(ui, if vinyl == self.cover_vinyl { Icon::Check } else { icon }, label).clicked() {
                    self.cover_vinyl = vinyl;
                    if !vinyl {
                        self.vinyl.release();
                    }
                    let _ = self.engine.db.set("kapak_stili", if vinyl { "plak" } else { "kare" });
                    ui.close();
                }
            }
            kit::menu::sep(ui);
            let live_on = self.engine.db.get("canli_zemin").ok().flatten().as_deref() != Some("0");
            if kit::menu::item(ui, if live_on { Icon::Check } else { Icon::Sparkle }, t!("chill.canli_zemin")).clicked() {
                let _ = self.engine.db.set("canli_zemin", if live_on { "0" } else { "1" });
                ui.close();
            }
            if kit::menu::item(ui, Icon::Palette, t!("chill.kisisellestir")).clicked() {
                self.settings_anchor = Some("arayuz");
                self.go(Route::Settings);
                ui.close();
            }
        });
        let hb = more.translate(vec2(-52.0, 0.0));
        let elsewhere = self.engine.state.lock().unwrap().connect.remote.as_ref().is_some_and(|r| !r.here);
        let punch = if self.hype_on && now.playing && !reduced { self.hype.punch() } else { 0.0 };
        if punch > 0.02 {
            ui.painter().rect_stroke(hb.expand(3.0 + 8.0 * punch), 14.0 + 6.0 * punch, egui::Stroke::new(2.0 * punch, kit::with_alpha(accent[1], (200.0 * punch) as u8)), egui::StrokeKind::Outside);
        }
        if room_button(ui, hb, Icon::Lightning, if elsewhere { t!("simdi.cosku_uzakta") } else { t!("simdi.cosku_ipucu") }, "chill-oda-cosku", dark, self.hype_on, accent).clicked() {
            self.hype_on = !self.hype_on;
            let _ = self.engine.db.set("cosku", if self.hype_on { "1" } else { "0" });
            if self.hype_on && elsewhere {
                self.engine.notify(crate::engine::ToastKind::Info, t!("simdi.cosku_uzakta"));
            }
        }

        // ---- gövde ----
        let enter = if reduced { 1.0 } else { ease_out(((t_now - self.route_changed_at) / 0.5) as f32) };
        if enter < 1.0 {
            ds::tick(&ctx);
        }
        let body = Rect::from_min_max(pos2(stage.left(), bar_y + 32.0), stage.max).translate(vec2(0.0, (1.0 - enter) * 16.0) + shake);
        self.np_cover = Rect::NOTHING;
        match self.now_tab {
            0 => self.room_player(ui, body, &t, &now, &lyrics, has_lyrics, enter, t_now, accent, tint, live),
            tab => {
                let _dark = ds::dark_scope();
                let mut c = ui.new_child(egui::UiBuilder::new().id_salt(("chill-oda-sekme-govde", tab)).max_rect(body));
                c.set_clip_rect(stage.intersect(ui.clip_rect()));
                c.set_opacity(dark);
                match tab {
                    1 => self.now_lyrics(&mut c, body, &t, &now, lyrics, t_now),
                    2 => self.now_comments(&mut c, body.shrink2(vec2(ds::S6, ds::S3)), &t, &now),
                    _ => self.now_credits(&mut c, body.shrink2(vec2(ds::S8, ds::S3)), &t),
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn room_player(&mut self, ui: &mut egui::Ui, area: Rect, t: &Track, now: &Now, lyrics: &Option<Result<Option<crate::model::Lyrics>, String>>, has_lyrics: bool, enter: f32, t_now: f64, accent: [Color32; 3], tint: Color32, live: bool) {
        let next = {
            let st = self.engine.state.lock().unwrap();
            let local = st.connect.remote.as_ref().is_none_or(|r| r.here && !r.foreign);
            if local { st.queue.upcoming(1).map(|(_, t)| t.clone()).next() } else { None }
        };
        if let Some(n) = &next {
            self.want_meta(std::iter::once(n));
        }
        let wide = area.width() >= 820.0 && area.height() >= 460.0;
        let pad = 48.0;
        let col_w = if wide { (area.width() * 0.46).min(540.0) } else { (area.width() - 2.0 * pad).min(520.0) };
        let size = if wide { (area.height() - 2.0 * pad).min(area.width() - col_w - 3.0 * pad).clamp(220.0, 520.0) } else { (area.height() - 470.0).min(area.width() - 2.0 * pad).min(300.0) };
        let (cover_c, col) = if wide {
            let total = size + 56.0 + col_w;
            let x0 = area.center().x - total / 2.0;
            (pos2(x0 + size / 2.0, area.center().y - 6.0), Rect::from_min_max(pos2(x0 + size + 56.0, area.top() + 16.0), pos2(x0 + total, area.bottom() - 24.0)))
        } else {
            let c = pos2(area.center().x, area.top() + 24.0 + size.max(0.0) / 2.0);
            (c, Rect::from_min_max(pos2(area.center().x - col_w / 2.0, c.y + size.max(0.0) / 2.0 + 24.0), pos2(area.center().x + col_w / 2.0, area.bottom() - 16.0)))
        };

        // ---- kapak ----
        if size >= 120.0 {
            let playing = ds::anim(ui.ctx(), egui::Id::NULL.with("chill-oda-nefes"), now.playing, 0.45);
            let pump = if self.hype_on && !ds::reduced(ui.ctx()) { self.hype.pump() } else { 1.0 };
            let rest = if self.cover_vinyl { 1.0 } else { 0.9 + 0.1 * playing };
            let cover = Rect::from_center_size(cover_c, Vec2::splat(size * rest * (0.95 + 0.05 * enter) * pump));
            self.np_cover = cover;
            let r = super::prefs::card_r().max(10.0);
            if self.cover_vinyl {
                let dt = ui.input(|i| i.stable_dt).min(0.05);
                if self.vinyl.update(now.playing, dt, ds::reduced(ui.ctx())) {
                    ds::tick(ui.ctx());
                }
                let tex = self.cover_texture(ui, now.art.as_deref(), cover.width() * 0.74);
                crate::ui::vinyl::paint(ui.painter(), ui.ctx(), cover, tex, tint, &mut self.vinyl, !self.mem.effects());
            } else {
                blob(ui.painter(), cover.center() + vec2(0.0, size * 0.08), vec2(size * 0.7, size * 0.62), kit::with_alpha(tint, (120.0 * enter) as u8));
                kit::shadow(ui, cover, r, 40, [0, 18], kit::with_alpha(ds::mix(tint, Color32::BLACK, 0.5), 120));
                let (cur, prev, k) = crossfade(ui.ctx(), egui::Id::NULL.with("chill-oda-kapak"), now.art.as_deref(), 0.45);
                if let Some(p) = &prev {
                    self.image(ui, Some(p), cover, r, ds::well());
                }
                let mut top = ui.new_child(egui::UiBuilder::new().id_salt("chill-oda-kapak-yeni").max_rect(cover));
                top.set_opacity(k);
                self.image(&top, cur.as_deref(), Rect::from_center_size(cover.center(), cover.size() * (0.96 + 0.04 * k)), r, if prev.is_some() { Color32::TRANSPARENT } else { ds::well() });
            }
            let cr = ui.interact(cover, ui.make_persistent_id("chill-oda-kapak-tik"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            kit::label(&cr, egui::Role::Button, if now.playing { t!("simdi.duraklat") } else { t!("simdi.cal") });
            let hv = ds::anim(ui.ctx(), cr.id.with("h"), cr.hovered(), ds::MED);
            if hv > 0.01 {
                ui.painter().circle_filled(cover.center(), 40.0, Color32::from_black_alpha((110.0 * hv) as u8));
                icons::paint_at(ui.painter(), cover.center(), 32.0, if now.playing { Icon::Pause } else { Icon::Play }, Color32::WHITE.gamma_multiply(hv));
            }
            if cr.clicked() {
                self.engine.send(Cmd::TogglePlay);
            }
        }

        // ---- sütun ----
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("chill-oda-sutun").max_rect(col));
        child.set_opacity(enter);
        let ui = &mut child;
        let x = col.left();
        let w = col.width();
        let title_font = crate::fonts::bold(if wide { 46.0 } else { 32.0 });
        let title = if t.is_loaded() { t.title.clone() } else { "…".into() };
        let tg = kit::galley_wrapped(ui, &title, title_font, ds::text(), w, 2);
        let preview = match lyrics {
            Some(Ok(Some(l))) if l.synced => {
                let lp = self.lyric_pos(&t.id, now.pos);
                current_line(l, lp).filter(|i| !l.lines[*i].1.trim().is_empty()).map(|i| (i, l.lines[i].1.clone(), line_sweep(l, i, lp), l.lines.get(i + 1).map(|n| n.1.clone())))
            }
            _ => None,
        };
        let card_h = if preview.is_some() || next.is_some() { 96.0 } else { 0.0 };
        let stack = 34.0 + tg.size().y + 8.0 + 30.0 + 22.0 + 42.0 + 26.0 + if card_h > 0.0 { card_h + 26.0 } else { 0.0 } + 40.0 + 96.0 + 30.0;
        let mut y = if wide { col.top() + ((col.height() - stack) / 2.0).max(0.0) } else { col.top() };
        // Bağlam hapı.
        if let Some(c) = &now.context {
            let from = match t.source {
                Source::Spotify => t!("simdi.caliyor_spotify"),
                Source::SoundCloud => t!("simdi.caliyor_soundcloud"),
                Source::Local => t!("yerel.caliyor"),
            };
            let label = format!("{from}  ·  {}", c.name);
            let g = kit::galley(ui, &label, crate::fonts::regular(13.5), ds::text2(), w - 40.0);
            let r = Rect::from_min_size(pos2(x, y), vec2(g.size().x + 34.0, 26.0));
            let resp = kit::click(ui, r, "chill-oda-baglam", &c.name);
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            ui.painter().rect_filled(r, 13.0, Color32::from_rgba_unmultiplied(255, 255, 255, (150.0 + 80.0 * hv) as u8));
            ui.painter().circle_filled(pos2(r.left() + 13.0, r.center().y), 4.0, accent[1]);
            ui.painter().galley_with_override_text_color(pos2(r.left() + 24.0, r.center().y - g.size().y / 2.0), g, ds::text2());
            if let Some(route) = context_route(&c.ctx)
                && resp.on_hover_text(t!("simdi.baglama_git")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
            {
                self.go(route);
            }
        }
        y += 34.0;
        ui.painter().galley_with_override_text_color(pos2(x - 1.0, y), tg.clone(), ds::text());
        y += tg.size().y + 8.0;
        if let (_, Some(key)) = button::artist_links(ui, pos2(x, y), Align2::LEFT_TOP, "chill-oda", t, crate::fonts::regular(20.0), ds::text2(), w) {
            self.go(Route::Artist(key));
        }
        y += 30.0 + 22.0;

        // Eylemler: kalp, listeye ekle, radyo, bağlantı, ⋯ (gri kareler).
        let mut bx = x;
        let sq = |bx: f32| Rect::from_min_size(pos2(bx, y), Vec2::splat(42.0));
        {
            let r = sq(bx);
            ui.painter().rect_filled(r, 12.0, Color32::from_rgba_unmultiplied(255, 255, 255, 150));
            if button::heart(ui, Rect::from_center_size(r.center(), Vec2::splat(26.0)), "chill-oda", now.liked).clicked() {
                let at = ui.input(|i| i.time);
                self.toggle_like_ui(t, now.liked, at);
            }
            bx += 52.0;
        }
        let add = room_button(ui, sq(bx), Icon::ListPlus, t!("simdi.playliste_ekle"), "chill-oda-ekle", 0.0, false, accent);
        kit::menu::animated(egui::Popup::menu(&add).align(egui::RectAlign::BOTTOM_START).gap(ds::S2), &add, |ui| self.add_to_playlist_menu(ui, t));
        bx += 52.0;
        if room_button(ui, sq(bx), Icon::Radio, t!("simdi.parca_radyosu"), "chill-oda-radyo", 0.0, false, accent).clicked() {
            self.engine.send(Cmd::StartRadio(t.clone()));
        }
        bx += 52.0;
        if let Some(url) = match t.source {
            Source::Spotify => t.id.strip_prefix("spotify:track:").map(|id| format!("https://open.spotify.com/track/{id}")),
            _ => None,
        } {
            if room_button(ui, sq(bx), Icon::Link, t!("simdi.baglanti_kopyala"), "chill-oda-baglanti", 0.0, false, accent).clicked() {
                ui.ctx().copy_text(url);
                self.engine.notify(crate::engine::ToastKind::Success, t!("simdi.baglanti_kopyalandi"));
            }
            bx += 52.0;
        }
        let more = room_button(ui, sq(bx), Icon::Dots, t!("simdi.diger"), "chill-oda-parca-menu", 0.0, false, accent);
        kit::menu::animated(egui::Popup::menu(&more).align(egui::RectAlign::BOTTOM_START).gap(ds::S2), &more, |ui| {
            self.track_menu_body(ui, t, &[]);
        });
        y += 42.0 + 26.0;

        // Söz kartı (zamanlı sözler) ya da sıradaki.
        if card_h > 0.0 {
            let r = Rect::from_min_size(pos2(x, y), vec2(w, card_h));
            let resp = kit::click(ui, r, "chill-oda-kart", if preview.is_some() { t!("simdi.sozleri_ac") } else { t!("simdi.siradakine_gec") });
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            kit::shadow(ui, r, 18.0, 16, [0, 4], Color32::from_black_alpha((14.0 + 14.0 * hv) as u8));
            ui.painter().rect_filled(r, 18.0, Color32::from_rgba_unmultiplied(255, 255, 255, (170.0 + 60.0 * hv) as u8));
            if let Some((idx, line, prog, after)) = &preview {
                icons::paint_at(ui.painter(), pos2(r.left() + 26.0, r.top() + 24.0), 16.0, Icon::Lyrics, accent[1]);
                kit::text(ui, pos2(r.left() + 42.0, r.top() + 24.0), Align2::LEFT_CENTER, t!("simdi.sozler"), crate::fonts::regular(13.5), ds::text2(), 200.0);
                self.live_lyric(ui, Rect::from_min_max(pos2(r.left() + 20.0, r.top() + 38.0), pos2(r.right() - 20.0, r.top() + 64.0)), *idx, line, *prog, t_now, crate::fonts::bold(19.0), ds::text());
                if let Some(a) = after {
                    kit::text(ui, pos2(r.left() + 20.0, r.top() + 78.0), Align2::LEFT_CENTER, a, crate::fonts::regular(15.0), ds::text3(), w - 40.0);
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.now_tab = 1;
                }
            } else if let Some(n) = &next {
                let c = Rect::from_min_size(r.min + vec2(16.0, 16.0), Vec2::splat(64.0));
                self.image(ui, n.artwork.as_deref(), c, 12.0, ds::well());
                kit::text(ui, pos2(c.right() + 16.0, r.top() + 30.0), Align2::LEFT_CENTER, t!("simdi.siradaki"), crate::fonts::regular(13.5), ds::text2(), 200.0);
                kit::text(ui, pos2(c.right() + 16.0, r.top() + 52.0), Align2::LEFT_CENTER, &n.title, crate::fonts::bold(17.0), ds::text(), r.right() - c.right() - 70.0);
                kit::text(ui, pos2(c.right() + 16.0, r.top() + 73.0), Align2::LEFT_CENTER, &n.artist, crate::fonts::regular(14.5), ds::text2(), r.right() - c.right() - 70.0);
                icons::paint_at(ui.painter(), pos2(r.right() - 30.0, r.center().y), 20.0, Icon::Next, ds::mix(ds::text3(), ds::text(), hv));
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    let manual = self.engine.state.lock().unwrap().queue.manual_len() > 0;
                    self.engine.send(if manual { Cmd::JumpQueue(QueueItem::Manual(0)) } else { Cmd::Next });
                }
            }
            y += card_h + 26.0;
        } else if has_lyrics {
            if button::link(ui, pos2(x, y + 10.0), Align2::LEFT_CENTER, "chill-oda-soz", t!("simdi.sozleri_goster"), crate::fonts::bold(16.0), ds::text(), 220.0).1 {
                self.now_tab = 1;
            }
            y += 32.0;
        }

        // İlerleme ve süreler.
        let lv = if live && self.audio.is_some() { self.heard.level.clamp(0.0, 1.0) } else { 0.0 };
        let seek = Rect::from_min_size(pos2(x, y), vec2(w, 5.0));
        self.chill_seek(ui, seek, now, Some(tint), accent[1], lv, live && super::prefs::get().live);
        let pos = self.seek_drag.map(|f| (f as f64 * now.dur as f64) as u64).unwrap_or(now.pos).min(now.dur);
        kit::text(ui, pos2(x, y + 22.0), Align2::LEFT_CENTER, &super::player::fmt_clock(pos), crate::fonts::regular(14.5), ds::text2(), 80.0);
        kit::text(ui, pos2(x + w, y + 22.0), Align2::RIGHT_CENTER, &crate::model::fmt_duration(now.dur), crate::fonts::regular(14.5), ds::text2(), 80.0);
        y += 40.0;

        // Denetimler: karıştır, önceki, vurgu degradeli oynat, sonraki, tekrar.
        let cx = x + w / 2.0;
        let mid = pos2(cx, y + 48.0);
        let sm = |dx: f32| Rect::from_center_size(pos2(cx + dx, mid.y), Vec2::splat(46.0));
        let mode = |ui: &egui::Ui, r: Rect, icon: Icon, name: &str, id: &str, on: bool| -> bool {
            let resp = kit::click(ui, r, id, name).on_hover_text(name).on_hover_cursor(egui::CursorIcon::PointingHand);
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            if hv > 0.0 {
                ui.painter().rect_filled(r, 12.0, Color32::from_rgba_unmultiplied(255, 255, 255, (170.0 * hv) as u8));
            }
            let on_k = ds::anim(ui.ctx(), resp.id.with("on"), on, ds::MED);
            icons::paint_at(ui.painter(), r.center() - vec2(0.0, 2.0 * on_k), 22.0, icon, ds::mix(super::spec::ICON, accent[1], on_k));
            if on_k > 0.01 {
                ui.painter().circle_filled(pos2(r.center().x, r.bottom() - 4.0), 2.4 * on_k, accent[1]);
            }
            resp.clicked()
        };
        if mode(ui, sm(-170.0), Icon::Shuffle, t!("simdi.karistir"), "chill-oda-karistir", now.shuffle) {
            self.engine.send(Cmd::ToggleShuffle);
        }
        if mode(ui, sm(-96.0), Icon::Prev, t!("simdi.onceki"), "chill-oda-onceki", false) {
            self.engine.send(Cmd::Prev);
        }
        if super::kit::glow_play_tinted(ui, mid, 76.0, "chill-oda-oynat", now.playing, 1.0, tint).clicked() {
            self.engine.send(Cmd::TogglePlay);
        }
        if mode(ui, sm(96.0), Icon::Next, t!("simdi.sonraki"), "chill-oda-sonraki", false) {
            self.engine.send(Cmd::Next);
        }
        let ricon = if now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
        if mode(ui, sm(170.0), ricon, t!("simdi.tekrarla"), "chill-oda-tekrar", now.repeat != Repeat::Off) {
            self.engine.send(Cmd::CycleRepeat);
        }
        y += 96.0;
        // Ses.
        let vw = (w * 0.5).clamp(160.0, 240.0);
        let slider = Rect::from_min_max(pos2(cx - vw / 2.0 + 20.0, y + 6.0), pos2(cx + vw / 2.0 + 20.0, y + 26.0));
        let vol = Rect::from_center_size(pos2(slider.left() - 24.0, slider.center().y), Vec2::splat(40.0));
        self.chill_volume(ui, vol, slider, now, accent[1]);
    }
}
