//! Chill'in alt oynatıcı şeridi (referans yerleşimi: kapak + ad + kalp; ortada önceki / siyah
//! oynat / sonraki, süre ve uzun ilerleme; sağda karıştır, tekrar, ses).
//!
//! Referanstan farkı canlılık: solda kapağın rengiyle ışıltı (sağda tamamlayıcı tonu), kapak
//! müzikle hafifçe nefes alır ve üstünde küçük ekolayzer oynar, oynat düğmesinin halesi sesin
//! gücüyle büyür ve güçlü vuruşlarda halka atar, ilerleme kapağın renginden siyaha akar ve
//! ucunda parıltı taşır. Ses kaydırıcısı ses simgesinin sağında hep açık; sözler ve kuyruk
//! düğmeleri büyük oynatıcıya giden düğmenin solunda.

use eframe::egui::{self, Align2, Color32, Mesh, Rect, Sense, Stroke, Vec2, pos2, vec2};

use super::cover_fx::{anim_color, blob, crossfade, pastel};
use crate::{
    engine::Cmd,
    icons::{self, Icon},
    queue::Repeat,
    ui::{
        App, Route,
        data::Now,
        ds,
        kit::{self, button},
    },
};

/// Şeridin sağındaki simge düğmesi: üzerine gelince gri köşeli kare, açıkken simge vurgu
/// renginde ve altında nokta.
fn pill_button(ui: &egui::Ui, r: Rect, icon: Icon, name: &str, on: bool, enabled: bool, accent: Color32) -> egui::Response {
    let resp = kit::click(ui, r, ("chill-serit", name), name);
    let resp = if enabled { resp.on_hover_text(name).on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
    let hv = ds::anim(ui.ctx(), resp.id.with("h"), enabled && (resp.hovered() || resp.is_pointer_button_down_on()), ds::FAST);
    let pr = ds::anim(ui.ctx(), resp.id.with("p"), resp.is_pointer_button_down_on(), 0.08);
    if hv > 0.0 {
        ui.painter().rect_filled(r.shrink(1.0 * (1.0 - hv)), 10.0, kit::with_alpha(super::spec::PILL, (255.0 * hv) as u8));
    }
    let on_k = ds::anim(ui.ctx(), resp.id.with("on"), on, ds::MED);
    // Açılınca kısa "pop".
    let pop = if on && on_k < 1.0 { 1.0 + 0.22 * (on_k * std::f32::consts::PI).sin() } else { 1.0 };
    let col = if !enabled { ds::text3() } else { ds::mix(Color32::from_rgb(40, 39, 46), accent, on_k) };
    icons::paint_at(ui.painter(), r.center() - vec2(0.0, 1.5 * on_k), 21.0 * pop * (1.0 - 0.06 * pr), icon, col);
    if on_k > 0.01 {
        ui.painter().circle_filled(pos2(r.center().x, r.bottom() - 3.0), 2.2 * on_k, accent);
    }
    kit::focus_ring(ui, &resp, r, 10.0);
    resp
}

fn hue_shift(c: Color32, dh: f32) -> Color32 {
    let mut h = egui::ecolor::Hsva::from(c);
    h.h = (h.h + dh).rem_euclid(1.0);
    Color32::from(h)
}

/// "00:57": referanstaki gibi iki haneli dakika.
pub(super) fn fmt_clock(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 { crate::model::fmt_duration(ms) } else { format!("{:02}:{:02}", s / 60, s % 60) }
}

/// Soldan sağa iki renk arasında degradeli yuvarlak uçlu çubuk.
fn gradient_bar(p: &egui::Painter, r: Rect, a: Color32, b: Color32) {
    if r.width() <= 0.5 {
        return;
    }
    let rad = r.height() / 2.0;
    let w = r.width().max(r.height());
    let r = Rect::from_min_size(r.min, vec2(w, r.height()));
    // Uçlar: yarım daireler (sol a, sağ b); gövde: degrade dörtgen.
    p.circle_filled(pos2(r.left() + rad, r.center().y), rad, a);
    p.circle_filled(pos2(r.right() - rad, r.center().y), rad, b);
    let body = Rect::from_min_max(pos2(r.left() + rad, r.top()), pos2(r.right() - rad, r.bottom()));
    if body.width() > 0.0 {
        let mut m = Mesh::default();
        m.colored_vertex(body.left_top(), a);
        m.colored_vertex(body.right_top(), b);
        m.colored_vertex(body.right_bottom(), b);
        m.colored_vertex(body.left_bottom(), a);
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        p.add(egui::Shape::mesh(m));
    }
}

impl App {
    pub(super) fn tabs_player(&mut self, ui: &mut egui::Ui, bar: Rect) {
        let prefs = super::prefs::get();
        let now = self.now();
        let art = now.art.clone().or_else(|| now.track.as_ref().and_then(|t| t.artwork.clone()));
        let ctx = ui.ctx().clone();
        let t_now = ui.input(|i| i.time);
        let reduced = ds::reduced(&ctx);
        // Canlı ayrıntılar yalnız yerel seste ölçülebilir; başka cihazda çalarken sakin.
        let live = prefs.live && now.playing && !reduced && self.mem.effects();
        let level = if live && self.audio.is_some() { self.heard.level.clamp(0.0, 1.0) } else { 0.0 };
        let lv = {
            // Düzey yumuşatılır: kare kare titremesin.
            let id = egui::Id::NULL.with("chill-serit-duzey");
            let prev: f32 = ctx.data(|d| d.get_temp(id)).unwrap_or(0.0);
            let dt = ui.input(|i| i.stable_dt).min(0.05);
            let k = if level > prev { 1.0 - (-28.0 * dt).exp() } else { 1.0 - (-6.0 * dt).exp() };
            let v = prev + (level - prev) * k;
            ctx.data_mut(|d| d.insert_temp(id, v));
            v
        };
        if live {
            // Ekolayzer ve hale akıcı dursun (30 Hz yeter; kare göstergesi sınırına uyar).
            ds::tick_hz(&ctx, 30.0);
        }
        let cover_col = art.as_deref().and_then(crate::ui::images::cover_color).map(ds::ambient);
        let accent = prefs.accent.mid(cover_col);

        // ---- zemin: gri buz, solda kapağın ışıltısı, sağda tamamlayıcı tonu ----
        ui.painter().rect_filled(bar, 0.0, Color32::from_rgba_unmultiplied(229, 229, 230, 196));
        let cy = bar.center().y;
        let cover = Rect::from_min_size(pos2(bar.left() + 21.0, cy - 37.0), Vec2::splat(74.0));
        let glow = anim_color(&ctx, egui::Id::NULL.with("chill-oynatici-isik"), cover_col.map(|c| pastel(c, 0.55, 0.86)).unwrap_or(Color32::TRANSPARENT), 0.6);
        let far = anim_color(&ctx, egui::Id::NULL.with("chill-oynatici-isik-sag"), cover_col.map(|c| pastel(hue_shift(c, 0.12), 0.4, 0.9)).unwrap_or(Color32::TRANSPARENT), 0.9);
        {
            let mut clipped = ui.new_child(egui::UiBuilder::new().max_rect(bar));
            clipped.set_clip_rect(bar.intersect(ui.clip_rect()));
            if prefs.glow && glow.a() > 0 {
                blob(clipped.painter(), cover.center() + vec2(30.0, 6.0), vec2(250.0, 110.0), kit::with_alpha(glow, 170));
            }
            if prefs.glow && far.a() > 0 {
                // Sağ uçta, oynarken sesle hafifçe kabaran ikinci ışık.
                blob(clipped.painter(), pos2(bar.right() - 140.0, cy + 18.0), vec2(360.0 * (1.0 + 0.08 * lv), 120.0), kit::with_alpha(far, (70.0 + 40.0 * lv) as u8));
            }
        }
        ui.painter().line_segment([bar.left_top(), bar.right_top()], Stroke::new(1.0, Color32::from_white_alpha(150)));
        let has = now.track.is_some();

        // ---- sol: kapak, ad, kalp ----
        match &now.track {
            Some(t) => {
                let cr = kit::click(ui, cover, "chill-kapak", t!("oynatici.simdi_ac"));
                let hv = ds::anim(&ctx, cr.id.with("h"), cr.hovered(), ds::FAST);
                let breathe = 1.0 + 0.025 * lv;
                let shown = Rect::from_center_size(cover.center(), cover.size() * (1.0 + 0.03 * hv) * breathe);
                kit::shadow(ui, shown, 12.0, 20, [0, 6], kit::with_alpha(cover_col.unwrap_or(Color32::BLACK), (90.0 + 40.0 * hv + 50.0 * lv) as u8));
                let (cur, prev, k) = crossfade(&ctx, egui::Id::NULL.with("chill-oynatici-kapak"), art.as_deref(), 0.4);
                if let Some(p) = &prev {
                    self.image(ui, Some(p), shown, 12.0, ds::well());
                }
                let mut top = ui.new_child(egui::UiBuilder::new().max_rect(bar));
                top.set_opacity(k);
                self.image(&top, cur.as_deref(), shown, 12.0, if prev.is_some() { Color32::TRANSPARENT } else { ds::well() });
                // Üzerine gelince büyük oynatıcıyı açacağı belli olur; çalarken köşede ekolayzer.
                if hv > 0.01 {
                    ui.painter().rect_filled(shown, 12.0, Color32::from_black_alpha((110.0 * hv) as u8));
                    icons::paint_at(ui.painter(), shown.center(), 24.0 * (0.8 + 0.2 * hv), Icon::Expand, Color32::WHITE.gamma_multiply(hv));
                }
                let eq_k = ds::anim(&ctx, egui::Id::NULL.with("chill-serit-ekolayzer"), now.playing && prefs.live && hv < 0.5, ds::MED);
                if eq_k > 0.01 {
                    let base = pos2(shown.left() + 9.0, shown.bottom() - 9.0);
                    let chip = Rect::from_min_max(base - vec2(4.0, 22.0), base + vec2(22.0, 4.0));
                    ui.painter().rect_filled(chip, 7.0, Color32::from_black_alpha((120.0 * eq_k) as u8));
                    for i in 0..3 {
                        let ph = t_now as f32 * (5.2 + 1.7 * i as f32) + i as f32 * 1.9;
                        let wave = if live { 0.5 + 0.5 * ph.sin() } else { 0.35 };
                        let h = (5.0 + 11.0 * wave * (0.45 + 0.55 * lv.max(if self.audio.is_some() { 0.0 } else { 0.6 }))) * eq_k;
                        let x = base.x + 1.5 + i as f32 * 6.0;
                        ui.painter().rect_filled(Rect::from_min_max(pos2(x, base.y - h), pos2(x + 3.5, base.y)), 1.5, Color32::WHITE.gamma_multiply(eq_k));
                    }
                }
                if cr.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.open_now_playing();
                }
                let tx = cover.right() + 10.0;
                let heart_x = bar.left() + 295.0;
                let tw = heart_x - 22.0 - tx;
                // Parça değişince ad ve sanatçı aşağıdan kayarak gelir, eskisi yukarı söner.
                let key = format!("{}\u{1f}{}", t.title, t.artist);
                let (_, old, k) = crossfade(&ctx, egui::Id::NULL.with("chill-serit-ad"), Some(&key), 0.38);
                let e = super::cover_fx::ease_out(k);
                let text_box = Rect::from_min_max(pos2(tx, bar.top()), pos2(tx + tw, bar.bottom()));
                let mut tui = ui.new_child(egui::UiBuilder::new().max_rect(text_box));
                tui.set_clip_rect(text_box.intersect(ui.clip_rect()));
                if let Some(o) = &old {
                    let mut parts = o.splitn(2, '\u{1f}');
                    let (ot, oa) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                    let a = 1.0 - e;
                    kit::text(&tui, pos2(tx, cy - 13.0 - 14.0 * e), Align2::LEFT_CENTER, ot, crate::fonts::regular(18.5), ds::text().gamma_multiply(a), tw);
                    kit::text(&tui, pos2(tx, cy + 13.0 - 14.0 * e), Align2::LEFT_CENTER, oa, crate::fonts::regular(15.5), ds::text2().gamma_multiply(a), tw);
                }
                let dy = 14.0 * (1.0 - e);
                // Uzun ad üzerine gelince kayar (kayan yazı); yoksa sonu "…" ile kesilir.
                let tg = kit::galley(ui, &t.title, crate::fonts::regular(18.5), ds::text(), f32::INFINITY);
                let over = tg.size().x - tw;
                let hover_text = ui.rect_contains_pointer(text_box);
                let scroll_id = egui::Id::NULL.with("chill-serit-kayan");
                let since: Option<f64> = ctx.data(|d| d.get_temp(scroll_id));
                if over > 0.0 && hover_text && !reduced {
                    let t0 = since.unwrap_or(t_now);
                    ctx.data_mut(|d| d.insert_temp(scroll_id, t0));
                    let span = over + 40.0;
                    let s = ((t_now - t0 - 0.6).max(0.0) as f32 * 38.0) % (span * 2.0);
                    let off = if s < span { s } else { 2.0 * span - s }.min(over);
                    tui.painter().galley(pos2(tx - off, cy - 13.0 + dy - tg.size().y / 2.0), tg, ds::text().gamma_multiply(e));
                    ds::tick(&ctx);
                } else {
                    if since.is_some() {
                        ctx.data_mut(|d| d.remove::<f64>(scroll_id));
                    }
                    kit::text(&tui, pos2(tx, cy - 13.0 + dy), Align2::LEFT_CENTER, &t.title, crate::fonts::regular(18.5), ds::text().gamma_multiply(e), tw);
                }
                kit::text(&tui, pos2(tx, cy + 13.0 + dy), Align2::LEFT_CENTER, &t.artist, crate::fonts::regular(15.5), ds::text2().gamma_multiply(e), tw);
                if old.is_some() {
                    ds::tick(&ctx);
                }
                let hr = Rect::from_center_size(pos2(heart_x, cy), Vec2::splat(30.0));
                // Kalbe basınca "pop" ve dışa açılan halka.
                let pop_id = egui::Id::NULL.with("chill-kalp-pop");
                let resp = button::heart(ui, hr, "chill-kalp", now.liked);
                if resp.clicked() {
                    ctx.data_mut(|d| d.insert_temp(pop_id, t_now));
                    self.engine.send(Cmd::ToggleLike(t.clone()));
                }
                if let Some(t0) = ctx.data(|d| d.get_temp::<f64>(pop_id)) {
                    let k = ((t_now - t0) / 0.32) as f32;
                    if k < 1.0 && !reduced {
                        let pink = Color32::from_rgb(236, 72, 120);
                        ui.painter().circle_stroke(hr.center(), 15.0 + 12.0 * k, Stroke::new(2.0 * (1.0 - k), kit::with_alpha(pink, (200.0 * (1.0 - k)) as u8)));
                        for i in 0..6 {
                            let a = i as f32 / 6.0 * std::f32::consts::TAU + 0.3;
                            let p = hr.center() + vec2(a.cos(), a.sin()) * (14.0 + 14.0 * k);
                            ui.painter().circle_filled(p, 2.0 * (1.0 - k), kit::with_alpha(pink, (220.0 * (1.0 - k)) as u8));
                        }
                        ds::tick(&ctx);
                    }
                }
            }
            None => {
                ui.painter().rect_filled(cover, 12.0, ds::well());
                icons::paint_at(ui.painter(), cover.center(), 24.0, Icon::Note, ds::text3());
                kit::text(ui, pos2(cover.right() + 10.0, cy), Align2::LEFT_CENTER, t!("oynatici.bos_baslik"), ds::title(), ds::text2(), 220.0);
            }
        }

        // ---- sağ: büyük oynatıcı, kuyruk, sözler | ses kaydırıcısı, ses, tekrar, karıştır ----
        // Referans 1900 genişlikte; dar pencerede bloklar yaklaşır, sözler/kuyruk menüye değil
        // gizlenir (büyük oynatıcıda da var).
        let r0 = bar.right();
        let sq = ((bar.width() - 1300.0) / 600.0).clamp(0.0, 1.0);
        let lerp = |a: f32, b: f32| a + (b - a) * sq;
        let extras = bar.width() >= 1380.0;
        let exp = Rect::from_center_size(pos2(r0 - 43.0, cy), Vec2::splat(40.0));
        let on_now = self.nav.cur == Route::NowPlaying;
        if pill_button(ui, exp, if on_now { Icon::ChevronDown } else { Icon::Expand }, if on_now { t!("simdi.kapat") } else { t!("oynatici.simdi_ac") }, false, has, accent).clicked() && has {
            if on_now { self.back() } else { self.open_now_playing() }
        }
        let mut slider_r = r0 - 80.0;
        if extras {
            let q = Rect::from_center_size(pos2(r0 - 95.0, cy), Vec2::splat(40.0));
            let on_q = self.nav.cur == Route::Queue;
            if pill_button(ui, q, Icon::Queue, t!("oynatici.kuyruk"), on_q, true, accent).clicked() {
                if on_q { self.back() } else { self.go(Route::Queue) }
            }
            let ly = Rect::from_center_size(pos2(r0 - 147.0, cy), Vec2::splat(40.0));
            let on_l = on_now && self.now_tab == 1;
            if pill_button(ui, ly, Icon::Lyrics, t!("oynatici.sozler"), on_l, has, accent).clicked() && has {
                if on_l {
                    self.now_tab = 0;
                } else {
                    self.now_tab = 1;
                    if !on_now {
                        self.go(Route::NowPlaying);
                    }
                }
            }
            slider_r = r0 - 178.0;
        }
        let slider_w = lerp(96.0, 140.0);
        let slider = Rect::from_min_max(pos2(slider_r - slider_w, cy - 10.0), pos2(slider_r, cy + 10.0));
        let vol = Rect::from_center_size(pos2(slider.left() - 22.0, cy), Vec2::splat(40.0));
        self.chill_volume(ui, vol, slider, &now, accent);
        let rp = Rect::from_center_size(pos2(vol.center().x - 52.0, cy), Vec2::splat(40.0));
        let (ricon, rtip) = match now.repeat {
            Repeat::Off => (Icon::Repeat, t!("oynatici.tekrar_kapali")),
            Repeat::All => (Icon::Repeat, t!("oynatici.tekrar_tumu")),
            Repeat::One => (Icon::RepeatOne, t!("oynatici.tekrar_tek")),
        };
        if pill_button(ui, rp, ricon, rtip, now.repeat != Repeat::Off, true, accent).clicked() {
            self.engine.send(Cmd::CycleRepeat);
        }
        let sh = Rect::from_center_size(pos2(rp.center().x - 53.0, cy), Vec2::splat(40.0));
        if pill_button(ui, sh, Icon::Shuffle, if now.shuffle { t!("oynatici.karistir_kapat_ipucu") } else { t!("oynatici.karistir_ac_ipucu") }, now.shuffle, true, accent).clicked() {
            self.engine.send(Cmd::ToggleShuffle);
        }

        // ---- orta: önceki (511), oynat (580), sonraki (648), süre, ilerleme ----
        let prev = Rect::from_center_size(pos2(bar.left() + lerp(390.0, 511.0), cy), Vec2::splat(40.0));
        if pill_button(ui, prev, Icon::Prev, t!("ortak.onceki"), false, has, accent).clicked() && has {
            self.engine.send(Cmd::Prev);
        }
        let play_c = pos2(prev.center().x + 69.0, cy);
        self.chill_play(ui, play_c, &now, accent, lv, live, t_now);
        let next = Rect::from_center_size(pos2(play_c.x + 68.0, cy), Vec2::splat(40.0));
        if pill_button(ui, next, Icon::Next, t!("ortak.sonraki"), false, has, accent).clicked() && has {
            self.engine.send(Cmd::Next);
        }
        let pos = self.seek_drag.map(|f| (f as f64 * now.dur as f64) as u64).unwrap_or(now.pos).min(now.dur);
        let (a, b) = if has && now.dur > 0 { (fmt_clock(pos), crate::model::fmt_duration(now.dur)) } else { ("00:00".into(), "0:00".into()) };
        let font = crate::fonts::regular(16.0);
        kit::text(ui, pos2(next.center().x + 84.0, cy), Align2::CENTER_CENTER, &a, font.clone(), ds::text2(), 80.0);
        let bar_l = next.center().x + 118.0;
        let bar_r = (sh.center().x - 110.0).max(bar_l + 40.0);
        let seek = Rect::from_min_max(pos2(bar_l, cy - 2.0), pos2(bar_r, cy + 2.0));
        self.chill_seek(ui, seek, &now, cover_col, accent, lv, live);
        kit::text(ui, pos2(bar_r + 11.0, cy), Align2::LEFT_CENTER, &b, font, ds::text2(), 80.0);
    }

    /// Siyah oynat düğmesi: arkasında vurgu renginde, sesin gücüyle kabaran hale; güçlü
    /// vuruşlarda dışa halka (geciktirilmiş ölçümle, sesle aynı anda).
    #[allow(clippy::too_many_arguments)]
    fn chill_play(&mut self, ui: &egui::Ui, c: egui::Pos2, now: &Now, accent: Color32, lv: f32, live: bool, t_now: f64) {
        let has = now.track.is_some();
        let play = Rect::from_center_size(c, Vec2::splat(54.0));
        let resp = kit::click(ui, play, "chill-oynat", if now.playing { t!("ortak.duraklat") } else { t!("ortak.cal") });
        let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
        let pr = ds::anim(ui.ctx(), resp.id.with("p"), resp.is_pointer_button_down_on(), 0.08);
        let on = ds::anim(ui.ctx(), resp.id.with("calar"), now.playing, 0.4);
        if on > 0.01 {
            blob(ui.painter(), c, Vec2::splat((58.0 + 20.0 * lv + 6.0 * hv) * (0.7 + 0.3 * on)), kit::with_alpha(accent, ((130.0 + 90.0 * lv) * on) as u8));
            ui.painter().circle_filled(c, 27.0 + (5.0 + 5.0 * lv) * on, kit::with_alpha(accent, ((46.0 + 50.0 * lv) * on) as u8));
        }
        let ring_id = resp.id.with("halka");
        if resp.clicked() {
            ui.ctx().data_mut(|d| d.insert_temp(ring_id, t_now));
        } else if live && self.audio.is_some() {
            let (beats, strength) = (self.heard.beats, self.heard.strength);
            let seen_id = resp.id.with("vurus");
            let seen: Option<u32> = ui.ctx().data(|d| d.get_temp(seen_id));
            if seen != Some(beats) {
                ui.ctx().data_mut(|d| d.insert_temp(seen_id, beats));
                if seen.is_some() && strength > 0.5 {
                    ui.ctx().data_mut(|d| d.insert_temp(ring_id, t_now));
                }
            }
        }
        if let Some(at) = ui.ctx().data(|d| d.get_temp::<f64>(ring_id)) {
            let k = ((t_now - at) / 0.5) as f32;
            if (0.0..1.0).contains(&k) {
                let e = crate::ui::anim::cubic_out(k);
                ui.painter().circle_stroke(c, 27.0 + 14.0 * e, Stroke::new(2.0 * (1.0 - k), kit::with_alpha(accent, (170.0 * (1.0 - k)) as u8)));
                ds::tick(ui.ctx());
            }
        }
        let r = 27.0 * (1.0 + 0.04 * hv - 0.05 * pr + 0.02 * lv);
        kit::shadow(ui, Rect::from_center_size(c + vec2(0.0, 3.0), Vec2::splat(r * 2.0)), r, 14, [0, 4], Color32::from_black_alpha(60));
        ui.painter().circle_filled(c, r, Color32::from_rgb(10, 10, 12));
        let tp = ds::anim(ui.ctx(), resp.id.with("ikon"), now.playing, 0.26);
        kit::morph::play_pause(ui.painter(), c + vec2(if tp < 0.5 { 1.5 } else { 0.0 }, 0.0), 19.0, tp, Color32::WHITE);
        if now.buffering {
            crate::ui::kit::states::arc_spinner(ui, c, 32.0, accent);
        }
        kit::focus_ring(ui, &resp, play, 27.0);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && has {
            self.engine.send(Cmd::TogglePlay);
        }
    }

    /// İlerleme: dolu kısım kapağın renginden siyaha akar; çalarken ucunda nabız gibi parıltı;
    /// üzerine gelince kalınlaşır, tutamak ve imlecin anı belirir.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn chill_seek(&mut self, ui: &egui::Ui, rect: Rect, now: &Now, cover: Option<Color32>, accent: Color32, lv: f32, live: bool) {
        let enabled = now.dur > 0;
        let hit = rect.expand2(vec2(6.0, 10.0));
        let resp = ui.interact(hit, ui.scope_id().with("chill-ilerleme"), if enabled { Sense::click_and_drag() } else { Sense::hover() });
        kit::label(&resp, egui::Role::Slider, t!("ortak.calma_konumu"));
        let active = enabled && (resp.hovered() || resp.dragged());
        let hover = ds::anim(ui.ctx(), resp.id.with("h"), active, ds::FAST);
        let th = 4.0 + 4.0 * hover;
        let track = Rect::from_center_size(rect.center(), vec2(rect.width(), th));
        ui.painter().rect_filled(track, th / 2.0, Color32::from_black_alpha(26));
        let frac = self.seek_drag.unwrap_or(now.frac());
        if resp.hovered()
            && !resp.dragged()
            && let Some(p) = resp.hover_pos()
        {
            let hx = p.x.clamp(track.left(), track.right());
            if hx > track.left() + track.width() * frac {
                ui.painter().rect_filled(Rect::from_min_max(track.min, pos2(hx, track.bottom())), th / 2.0, Color32::from_black_alpha(30));
            }
        }
        let fx = track.left() + track.width() * frac;
        if enabled {
            let start = cover.map(|c| {
                let mut h = egui::ecolor::Hsva::from(c);
                h.s = h.s.clamp(0.35, 0.75);
                h.v = 0.62;
                Color32::from(h)
            });
            let end = Color32::from_rgb(12, 12, 16);
            let fill = Rect::from_min_max(track.min, pos2(fx, track.bottom()));
            match start {
                Some(s) if super::prefs::get().glow => gradient_bar(ui.painter(), fill, s, end),
                _ => {
                    ui.painter().rect_filled(fill, th / 2.0, end);
                }
            }
            if live && hover < 0.5 {
                // Ucun parıltısı sesle kabarır.
                blob(ui.painter(), pos2(fx, track.center().y), Vec2::splat(9.0 + 8.0 * lv), kit::with_alpha(accent, (110.0 + 100.0 * lv) as u8));
                ui.painter().circle_filled(pos2(fx, track.center().y), 3.0, Color32::WHITE);
            }
            if hover > 0.01 {
                let knob = pos2(fx, track.center().y);
                ui.painter().circle_filled(knob + vec2(0.0, 1.0), 8.0 * hover, Color32::from_black_alpha(60));
                ui.painter().circle_filled(knob, 7.5 * hover, Color32::WHITE);
                ui.painter().circle_filled(knob, 4.5 * hover, end);
            }
        }
        if active {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        kit::focus_ring(ui, &resp, track, th / 2.0);
        if !enabled {
            return;
        }
        if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.dragged()).or(resp.hover_pos()) {
            let f = ((p.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0);
            kit::slider::bubble(ui, pos2(track.left() + track.width() * f, track.top() - 4.0), &crate::model::fmt_duration((f as f64 * now.dur as f64) as u64));
        }
        let picked = if (resp.dragged() || resp.clicked())
            && let Some(p) = resp.interact_pointer_pos()
        {
            Some(((p.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0))
        } else if resp.has_focus() {
            let step = 5000.0 / now.dur.max(1) as f32;
            let (l, r) = ui.input(|i| (i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight)));
            (l || r).then(|| (frac + if r { step } else { -step }).clamp(0.0, 1.0))
        } else {
            None
        };
        let down = ui.input(|i| i.pointer.primary_down());
        match (picked, self.seek_drag) {
            (Some(f), _) if down && resp.dragged() => self.seek_drag = Some(f),
            (Some(f), _) => {
                self.seek_drag = None;
                self.engine.send(Cmd::Seek((f as f64 * now.dur as f64) as u64));
            }
            (None, Some(f)) if !down => {
                self.seek_drag = None;
                self.engine.send(Cmd::Seek((f as f64 * now.dur as f64) as u64));
            }
            _ => {}
        }
    }

    /// Ses: simge (tıklayınca sessiz) ve sağında hep açık kaydırıcı. Tekerlek ikisinin
    /// üzerinde de sesi değiştirir; sürüklerken yüzde balonu.
    pub(super) fn chill_volume(&mut self, ui: &mut egui::Ui, vol: Rect, slider: Rect, now: &Now, accent: Color32) {
        let level = if now.muted { 0.0 } else { now.volume.clamp(0.0, 1.0) };
        let vicon = if level <= 0.0 { Icon::Mute } else if level < 0.5 { Icon::VolumeLow } else { Icon::Volume };
        let resp = pill_button(ui, vol, vicon, if now.muted { t!("oynatici.sesi_ac") } else { t!("oynatici.sessize_al") }, false, true, accent);
        if resp.clicked() {
            self.toggle_mute();
        }
        let sresp = ui.interact(slider.expand2(vec2(4.0, 6.0)), ui.scope_id().with("chill-ses"), Sense::click_and_drag());
        kit::label(&sresp, egui::Role::Slider, t!("ortak.ses_seviyesi"));
        let over = resp.hovered() || sresp.hovered() || sresp.dragged();
        if over {
            let d = ui.input(|i| i.smooth_scroll_delta.y + i.smooth_scroll_delta.x);
            if d.abs() > 0.1 {
                self.engine.send(Cmd::SetVolume((level + d * 0.0015).clamp(0.0, 1.0)));
            }
        }
        let hv = ds::anim(ui.ctx(), sresp.id.with("h"), sresp.hovered() || sresp.dragged() || sresp.has_focus(), ds::FAST);
        let th = 4.0 + 2.0 * hv;
        let track = Rect::from_center_size(slider.center(), vec2(slider.width(), th));
        ui.painter().rect_filled(track, th / 2.0, Color32::from_black_alpha(26));
        // Ses değişince dolgu yumuşakça yetişir (tekerlek, kısayol, başka cihaz).
        let shown = ui.ctx().animate_value_with_time(sresp.id.with("dolgu"), level, if sresp.dragged() || ds::reduced(ui.ctx()) { 0.0 } else { 0.12 });
        let kx = track.left() + track.width() * shown;
        let fill = if now.muted { ds::text3() } else { ds::mix(Color32::from_rgb(12, 12, 16), accent, hv * 0.8) };
        if kx > track.left() + 0.5 {
            ui.painter().rect_filled(Rect::from_min_max(track.min, pos2(kx.max(track.left() + th), track.bottom())), th / 2.0, fill);
        }
        if hv > 0.01 {
            ui.painter().circle_filled(pos2(kx, track.center().y) + vec2(0.0, 1.0), 7.0 * hv, Color32::from_black_alpha(60));
            ui.painter().circle_filled(pos2(kx, track.center().y), 6.5 * hv, Color32::WHITE);
            ui.painter().circle_filled(pos2(kx, track.center().y), 3.5 * hv, fill);
        }
        if sresp.hovered() || sresp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            kit::slider::bubble(ui, pos2(kx, track.top() - 6.0), &t!("ortak.yuzde", n = (level * 100.0).round()));
        }
        kit::focus_ring(ui, &sresp, track, th / 2.0);
        if (sresp.dragged() || sresp.clicked())
            && let Some(p) = sresp.interact_pointer_pos()
        {
            self.engine.send(Cmd::SetVolume(((p.x - track.left()) / track.width()).clamp(0.0, 1.0)));
        } else if sresp.has_focus() {
            let (l, r) = ui.input(|i| (i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight)));
            if l || r {
                self.engine.send(Cmd::SetVolume((level + if r { 0.05 } else { -0.05 }).clamp(0.0, 1.0)));
            }
        }
    }
}
