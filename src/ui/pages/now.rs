//! Şimdi çalıyor: büyük kapak, bağlam, başlık, sanatçı, kalp; SoundCloud parçalarında gerçek
//! dalga formu; ilerleme ve süreler, bütün denetimler, ses ve sıradaki parça. Esc geri döner.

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
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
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
        if button::link(ui, pos2(x, y), align, "simdi-sanatci", &t.artist, ds::title(), ds::TEXT2, col.width()).1 {
            self.go(Route::Artist(t.artist_key()));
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

    /// SoundCloud dalga formu: çalınan kısım yeşil; tıklayınca o noktaya atlar.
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
    }
}
