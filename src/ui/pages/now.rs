//! Şimdi çalıyor: sekmeler (kapak, sözler, yorumlar). Kapak: büyük kapak, bağlam, başlık,
//! sanatçı, kalp; SoundCloud parçalarında gerçek dalga formu (yorum işaretleriyle); ilerleme ve
//! süreler, bütün denetimler, ses ve sıradaki parça. Sözler: zamanlı, çalan satır ortada,
//! satıra tıklayınca o ana atlar. Yorumlar: SoundCloud'un zaman damgalı yorumları. Esc geri döner.

use eframe::egui::{self, Align2, Color32, Rect, Sense, Vec2, pos2, vec2};

use crate::{
    engine::Cmd,
    icons::Icon,
    model::Source,
    queue::{QueueItem, Repeat},
    ui::{
        App, Route,
        data::context_route,
        ds,
        kit::{self, button, button::IconButton, slider, states},
    },
};

impl App {
    pub(crate) fn now_playing_page(&mut self, ui: &mut egui::Ui) {
        let now = self.now();
        let Some(t) = now.track.clone() else {
            states::empty(ui, "simdi-bos", Icon::Headphones, "Şu an bir şey çalmıyor", "Bir liste ya da parça seçince burada büyük kapağıyla görünür.", None);
            return;
        };
        let (wave, next) = {
            let st = self.engine.state.lock().unwrap();
            (st.waveform.clone().filter(|(id, _)| *id == t.id).map(|(_, w)| w), st.queue.peek_next().cloned())
        };
        // Sekmeler: sözler Spotify'da, yorumlar SoundCloud'da.
        let w = ui.available_width();
        let row = kit::space(ui, vec2(w, 44.0));
        let tabs: [(u8, &str, bool); 3] = [(0, "Kapak", true), (1, "Sözler", t.source == Source::Spotify), (2, "Yorumlar", t.source == Source::SoundCloud)];
        if !tabs.iter().any(|(i, _, ok)| *i == self.now_tab && *ok) {
            self.now_tab = 0;
        }
        let mut x = row.left();
        for (i, label, ok) in tabs {
            if !ok {
                continue;
            }
            let (r, clicked) = button::chip(ui, pos2(x, row.top() + 4.0), ("simdi-sekme", i), label, self.now_tab == i);
            if clicked {
                self.now_tab = i;
            }
            x = r.right() + ds::S2;
        }
        let (_, q) = button::pill(ui, row.right_center(), Align2::RIGHT_CENTER, "simdi-kuyruk", "Kuyruk", Some(Icon::Queue));
        if q.clicked() {
            self.go(Route::Queue);
        }
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        match self.now_tab {
            1 => return self.now_lyrics(ui, area, &t, &now),
            2 => return self.now_comments(ui, area, &t, &now),
            _ => {}
        }
        if t.source == Source::SoundCloud {
            self.request_comments(&t.id);
        }
        let wide = area.width() > 900.0;
        let size = if wide { (area.height() - 60.0).min(area.width() * 0.42).clamp(200.0, 520.0) } else { (area.height() * 0.42).min(area.width() - 40.0).clamp(160.0, 380.0) };
        let cover = if wide {
            Rect::from_min_size(pos2(area.left() + ds::S6, area.center().y - size / 2.0), Vec2::splat(size))
        } else {
            Rect::from_center_size(pos2(area.center().x, area.top() + ds::S4 + size / 2.0), Vec2::splat(size))
        };
        kit::shadow(ui, cover, ds::R_M, 48, [0, 18], Color32::from_black_alpha(150));
        self.image(ui, now.art.as_deref(), cover, ds::R_M, ds::BOX);
        // Metin ve denetimler: geniş ekranda kapağın sağında, dar ekranda altında.
        let col = if wide {
            Rect::from_min_max(pos2(cover.right() + ds::S8 + ds::S4, cover.top()), pos2(area.right() - ds::S6, cover.bottom()))
        } else {
            Rect::from_min_max(pos2(area.left() + ds::S5, cover.bottom() + ds::S5), pos2(area.right() - ds::S5, area.bottom()))
        };
        let align = if wide { Align2::LEFT_TOP } else { Align2::CENTER_TOP };
        let x = if wide { col.left() } else { col.center().x };
        let mut y = if wide { col.top() + (col.height() - 330.0).max(0.0) / 2.0 } else { col.top() };
        if let Some(c) = &now.context {
            let label = format!("{} · {}", t.source.label(), c.name);
            match context_route(&c.ctx) {
                Some(r) => {
                    if button::link(ui, pos2(x, y), align, "simdi-baglam", &label, ds::small(), ds::TEXT2, col.width()).1 {
                        self.go(r);
                    }
                }
                None => {
                    kit::text(ui, pos2(x, y), align, &label, ds::small(), ds::TEXT2, col.width());
                }
            }
        }
        y += 24.0;
        let title = if t.is_loaded() { t.title.clone() } else { "…".into() };
        let font = crate::fonts::bold(if wide { 40.0 } else { 28.0 });
        let h = if wide {
            kit::text_wrapped(ui, pos2(x, y), &title, font, ds::TEXT, col.width() - 50.0, 2)
        } else {
            kit::text(ui, pos2(x, y), align, &title, font.clone(), ds::TEXT, col.width() - 50.0);
            font.size * 1.25
        };
        let heart = if wide {
            Rect::from_center_size(pos2(col.right() - 18.0, y + 20.0), Vec2::splat(30.0))
        } else {
            Rect::from_center_size(pos2(col.right() - 18.0, y + h / 2.0), Vec2::splat(28.0))
        };
        if button::heart(ui, heart, "simdi", now.liked).clicked() {
            self.engine.send(Cmd::ToggleLike(t.clone()));
        }
        y += h + 6.0;
        if let (_, Some(key)) = button::artist_links(ui, pos2(x, y), align, "simdi", &t, ds::title(), ds::TEXT2, col.width()) {
            self.go(Route::Artist(key));
        }
        y += 44.0;
        // Dalga formu (SoundCloud) ya da düz ilerleme.
        let bar_w = col.width().min(640.0);
        let bar_x = if wide { col.left() } else { col.center().x - bar_w / 2.0 };
        if let Some(bars) = wave.filter(|_| t.source == Source::SoundCloud) {
            let wr = Rect::from_min_size(pos2(bar_x, y), vec2(bar_w, 56.0));
            self.waveform(ui, wr, &bars, &now);
            y += 64.0;
        }
        let bar = Rect::from_min_size(pos2(bar_x, y), vec2(bar_w, 6.0));
        self.seek_bar(ui, bar, "simdi-ilerleme", &now, 4.0);
        let pos = self.seek_drag.map(|f| (f as f64 * now.dur as f64) as u64).unwrap_or(now.pos);
        kit::text(ui, bar.left_bottom() + vec2(0.0, 14.0), Align2::LEFT_CENTER, &crate::model::fmt_duration(pos.min(now.dur)), ds::mono(), ds::TEXT2, 60.0);
        kit::text(ui, bar.right_bottom() + vec2(0.0, 14.0), Align2::RIGHT_CENTER, &crate::model::fmt_duration(now.dur), ds::mono(), ds::TEXT2, 60.0);
        y += 54.0;
        let cx = bar.center().x;
        let mid = pos2(cx, y + 28.0);
        let small = |dx: f32| Rect::from_center_size(pos2(cx + dx, mid.y), Vec2::splat(40.0));
        if IconButton::new(Icon::Shuffle, "Karıştır").active(now.shuffle).glyph(22.0).id("np-karistir").show(ui, small(-130.0)).clicked() {
            self.engine.send(Cmd::ToggleShuffle);
        }
        if IconButton::new(Icon::Prev, "Önceki").fg(ds::TEXT).glyph(28.0).id("np-onceki").show(ui, small(-68.0)).clicked() {
            self.engine.send(Cmd::Prev);
        }
        if now.buffering {
            states::spinner(ui, mid, 18.0);
        } else if button::play_fab(ui, mid, 64.0, "np-oynat", now.playing, if now.playing { "Duraklat" } else { "Çal" }).clicked() {
            self.engine.send(Cmd::TogglePlay);
        }
        if IconButton::new(Icon::Next, "Sonraki").fg(ds::TEXT).glyph(28.0).id("np-sonraki").show(ui, small(68.0)).clicked() {
            self.engine.send(Cmd::Next);
        }
        let ricon = if now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
        if IconButton::new(ricon, "Tekrarla").active(now.repeat != Repeat::Off).glyph(22.0).id("np-tekrar").show(ui, small(130.0)).clicked() {
            self.engine.send(Cmd::CycleRepeat);
        }
        y += 80.0;
        // Ses
        let vol_w = 180.0;
        let vrow = pos2(cx, y + 14.0);
        let vicon = Rect::from_center_size(pos2(vrow.x - vol_w / 2.0 - 22.0, vrow.y), Vec2::splat(30.0));
        if IconButton::new(if now.muted || now.volume <= 0.0 { Icon::Mute } else { Icon::Volume }, if now.muted { "Sesi aç" } else { "Sessize al" })
            .id("np-ses")
            .glyph(20.0)
            .show(ui, vicon)
            .clicked()
        {
            self.toggle_mute();
        }
        let pill = Rect::from_center_size(vrow, vec2(vol_w, 26.0));
        if let Some(v) = slider::volume_pill(ui, pill, now.volume, now.muted) {
            self.engine.send(Cmd::SetVolume(v));
        }
        y += 52.0;
        // Sıradaki
        if let Some(n) = next
            && y + 64.0 < area.bottom()
        {
            let r = Rect::from_min_size(pos2(bar_x, y), vec2(bar_w, 60.0));
            let resp = kit::click(ui, r, "np-siradaki", "Sıradaki parçaya geç");
            ui.painter().rect_filled(r, ds::R_M, if resp.hovered() { ds::HOVER } else { ds::ITEM });
            let c = Rect::from_min_size(r.min + Vec2::splat(10.0), Vec2::splat(40.0));
            self.image(ui, n.artwork.as_deref(), c, 4.0, ds::BOX);
            kit::text(ui, pos2(c.right() + 12.0, r.center().y - 1.0), Align2::LEFT_BOTTOM, "Sıradaki", ds::tiny(), ds::TEXT2, 200.0);
            kit::text(ui, pos2(c.right() + 12.0, r.center().y + 1.0), Align2::LEFT_TOP, &format!("{} — {}", n.title, n.artist), ds::body(), ds::TEXT, r.width() - 80.0);
            if resp.clicked() {
                let manual = self.engine.state.lock().unwrap().queue.manual_len() > 0;
                if manual {
                    self.engine.send(Cmd::JumpQueue(QueueItem::Manual(0)));
                } else {
                    self.engine.send(Cmd::Next);
                }
            }
        }
    }

    /// Sözler: kapak renginde zemin; söylenmiş satırlar beyaz, gelecekler koyu, çalan satır
    /// ortada (elle kaydırınca 4 sn bekler). Satıra tıklayınca o ana atlar.
    fn now_lyrics(&mut self, ui: &mut egui::Ui, area: Rect, t: &crate::model::Track, now: &crate::ui::data::Now) {
        if self.requested_pages.insert(format!("soz:{}", t.id)) {
            self.engine.send(Cmd::LoadLyrics(t.id.clone()));
        }
        let lyrics = self.engine.state.lock().unwrap().lyrics.clone().filter(|(id, _)| *id == t.id).map(|(_, r)| r);
        let base = now.art.as_deref().and_then(super::super::images::cover_color).unwrap_or(Color32::from_rgb(70, 70, 90));
        let bg = ds::mix(base, ds::BG, 0.3);
        kit::round_gradient(ui, area, ds::R_XL, bg, ds::mix(base, ds::BG, 0.55), true);
        let inner = area.shrink2(vec2(ds::S8, ds::S6));
        let l = match lyrics {
            None => {
                states::spinner(ui, area.center(), 18.0);
                return;
            }
            Some(Err(e)) => {
                kit::text_wrapped_centered(ui, area.center(), &format!("Sözler alınamadı: {e}"), ds::body(), Color32::WHITE, inner.width(), 3);
                return;
            }
            Some(Ok(None)) => {
                kit::text(ui, area.center() - vec2(0.0, 12.0), Align2::CENTER_CENTER, "Bu parçanın sözleri yok", crate::fonts::bold(24.0), Color32::WHITE, inner.width());
                kit::text(ui, area.center() + vec2(0.0, 20.0), Align2::CENTER_CENTER, "Enstrümantal olabilir ya da Spotify'da sözü eklenmemiş.", ds::body(), Color32::from_white_alpha(200), inner.width());
                return;
            }
            Some(Ok(Some(l))) => l,
        };
        let pos = now.pos;
        let cur = if l.synced { l.lines.iter().rposition(|(at, _)| *at <= pos) } else { None };
        let font = crate::fonts::bold(if inner.width() < 560.0 { 22.0 } else { 30.0 });
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(inner);
        let now_t = ui.input(|i| i.time);
        if child.rect_contains_pointer(inner) && ui.input(|i| i.smooth_scroll_delta.y != 0.0) {
            self.lyrics_touched = now_t;
        }
        let follow = l.synced && now_t - self.lyrics_touched > 4.0;
        let last_id = ui.make_persistent_id(("soz-satir", t.id.as_str()));
        let last: Option<usize> = ui.data(|d| d.get_temp(last_id));
        let mut seek = None;
        egui::ScrollArea::vertical().id_salt(("sozler", t.id.as_str())).auto_shrink(false).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(&mut child, |ui| {
            let w = ui.available_width();
            // Üstte ve altta boşluk: ilk ve son satır da ortaya gelebilsin.
            ui.add_space(inner.height() * 0.35);
            for (i, (at, words)) in l.lines.iter().enumerate() {
                let text = if words.is_empty() { "♪" } else { words.as_str() };
                let col = match cur {
                    Some(c) if i == c => Color32::WHITE,
                    Some(c) if i < c => Color32::from_white_alpha(170),
                    Some(_) => Color32::from_black_alpha(170),
                    None => Color32::from_white_alpha(225),
                };
                let g = kit::galley_wrapped(ui, text, font.clone(), col, w, 6);
                let (r, resp) = kit::alloc(ui, vec2(w, g.size().y + 14.0));
                kit::label(&resp, egui::Role::Button, text);
                let hover = l.synced && resp.hovered();
                ui.painter().galley(pos2(r.left(), r.top() + 7.0), g, if hover { Color32::WHITE } else { col });
                if l.synced && resp.clicked() {
                    seek = Some(*at);
                }
                if follow && Some(i) == cur && last != cur {
                    ui.scroll_to_rect(r, Some(egui::Align::Center));
                }
            }
            if !l.provider.is_empty() {
                ui.add_space(ds::S6);
                let r = kit::space(ui, vec2(w, 24.0));
                kit::text(ui, r.left_center(), Align2::LEFT_CENTER, &format!("Sözler: {}", l.provider), ds::small(), Color32::from_white_alpha(190), w);
            }
            ui.add_space(inner.height() * 0.45);
        });
        if follow {
            ui.data_mut(|d| d.insert_temp(last_id, cur));
        }
        if let Some(at) = seek {
            self.engine.send(Cmd::Seek(at));
            self.lyrics_touched = f64::NEG_INFINITY;
            ui.data_mut(|d| d.remove::<Option<usize>>(last_id));
        }
        // Satır geçişleri kaçmasın: çalarken sık çiz.
        if now.playing {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        }
    }

    pub(crate) fn request_comments(&mut self, id: &str) {
        if self.requested_pages.insert(format!("yorum:{id}")) {
            self.engine.send(Cmd::LoadComments(id.to_string()));
        }
    }

    /// SoundCloud yorumları, parçadaki zamanına göre; çalan ana yakın olanlar vurgulu.
    fn now_comments(&mut self, ui: &mut egui::Ui, area: Rect, t: &crate::model::Track, now: &crate::ui::data::Now) {
        self.request_comments(&t.id);
        let comments = self.engine.state.lock().unwrap().comments.clone().filter(|(id, _)| *id == t.id).map(|(_, r)| r);
        let list = match comments {
            None => {
                states::spinner(ui, area.center(), 18.0);
                return;
            }
            Some(Err(e)) => {
                kit::text_wrapped_centered(ui, area.center(), &format!("Yorumlar alınamadı: {e}"), ds::body(), ds::TEXT2, area.width() - 40.0, 3);
                return;
            }
            Some(Ok(v)) => v,
        };
        if list.is_empty() {
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
            states::empty(&mut c, "yorum-yok", Icon::Comment, "Henüz yorum yok", "Bu parçaya SoundCloud'da yorum yazılmamış.", None);
            return;
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(area);
        let mut seek = None;
        egui::ScrollArea::vertical().id_salt(("yorumlar", t.id.as_str())).auto_shrink(false).show(&mut child, |ui| {
            let w = ui.available_width();
            let r = kit::space(ui, vec2(w, 36.0));
            kit::text(ui, r.left_center(), Align2::LEFT_CENTER, &format!("{} yorum", list.len()), ds::h3(), ds::TEXT, w);
            for (i, c) in list.iter().enumerate() {
                let body = kit::galley_wrapped(ui, &c.body, ds::body(), ds::TEXT, w - 140.0, 6);
                let h = (body.size().y + 34.0).max(56.0);
                let (r, resp) = kit::alloc(ui, vec2(w, h));
                kit::label(&resp, egui::Role::Button, &format!("{}: {}", c.user, c.body));
                let near = now.pos.abs_diff(c.at_ms) < 3000;
                if near || resp.hovered() {
                    ui.painter().rect_filled(r, ds::R_S, if near { ds::mix(ds::SOUNDCLOUD, ds::BG, 0.85) } else { ds::ITEM });
                }
                self.person_avatar(ui, c.avatar.as_deref(), pos2(r.left() + 26.0, r.top() + 26.0), 16.0);
                let tx = r.left() + 54.0;
                let nw = kit::text(ui, pos2(tx, r.top() + 10.0), Align2::LEFT_TOP, &c.user, ds::title_bold(), ds::TEXT, w * 0.5);
                kit::text(ui, pos2(tx + nw + 8.0, r.top() + 11.0), Align2::LEFT_TOP, &format!("{}'de", crate::model::fmt_duration(c.at_ms)), ds::small(), ds::SOUNDCLOUD, 80.0);
                ui.painter().galley(pos2(tx, r.top() + 32.0), body, ds::TEXT);
                if resp.clicked() {
                    seek = Some(c.at_ms);
                }
                if i + 1 < list.len() {
                    ui.add_space(2.0);
                }
            }
        });
        if let Some(at) = seek {
            self.engine.send(Cmd::Seek(at));
        }
    }

    /// SoundCloud dalga formu: çalınan kısım yeşil; tıklayınca o noktaya atlar. Yorumların
    /// zamanı dalganın üstünde küçük işaretler.
    fn waveform(&mut self, ui: &egui::Ui, rect: Rect, bars: &[f32], now: &crate::ui::data::Now) {
        let resp = ui.interact(rect, ui.make_persistent_id("dalga-formu"), Sense::click());
        kit::label(&resp, egui::Role::Slider, "Çalma konumu (dalga formu)");
        let frac = self.seek_drag.unwrap_or(now.frac());
        let n = bars.len().max(1);
        let bw = rect.width() / n as f32;
        for (i, v) in bars.iter().enumerate() {
            let h = (v.clamp(0.0, 1.0) * rect.height()).max(2.0);
            let x = rect.left() + i as f32 * bw;
            let played = (i as f32 + 0.5) / n as f32 <= frac;
            let col = if played { ds::GREEN } else if resp.hovered() { ds::TEXT3 } else { ds::TRACK };
            ui.painter().rect_filled(Rect::from_min_max(pos2(x, rect.bottom() - h), pos2(x + (bw - 1.0).max(1.0), rect.bottom())), 0.0, col);
        }
        if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos()
            && now.dur > 0
        {
            let f = ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            self.engine.send(Cmd::Seek((f as f64 * now.dur as f64) as u64));
        }
        let comments = self.engine.state.lock().unwrap().comments.clone();
        if let (Some((id, Ok(list))), Some(t)) = (comments, now.track.as_ref())
            && id == t.id
            && now.dur > 0
        {
            for c in list.iter().take(200) {
                let x = rect.left() + rect.width() * (c.at_ms as f32 / now.dur as f32).clamp(0.0, 1.0);
                ui.painter().circle_filled(pos2(x, rect.top() - 5.0), 2.0, ds::SOUNDCLOUD.gamma_multiply(0.8));
            }
        }
    }
}
