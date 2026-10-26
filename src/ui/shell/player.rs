//! Alttaki oynatıcı (her sayfada aynı yerde): üst kenarında yeşil ilerleme çizgisi; solda kapak,
//! başlık, sanatçı ve kalp; ortada karıştır · önceki · oynat · sonraki · tekrar ve süreler;
//! sağda kuyruk, çıkış aygıtı, ses. Dar oynatıcıda önce süreler ve aygıt, sonra karıştır/tekrar
//! gizlenir.

use eframe::egui::{self, Align2, Color32, Rect, Vec2, pos2, vec2};

use crate::{
    engine::Cmd,
    icons::{self, Icon},
    queue::Repeat,
    ui::{
        App, Route,
        data::context_route,
        ds,
        kit::{self, button, button::IconButton, menu, slider, states},
    },
};

impl App {
    pub(crate) fn player(&mut self, ui: &mut egui::Ui, bar: Rect) {
        kit::round_gradient(ui, bar, 0.0, Color32::from_rgb(20, 20, 20), Color32::from_rgb(26, 26, 26), true);
        let now = self.now();
        // Üst kenar: ilerleme çizgisi (tıkla/sürükle = atla).
        let line = Rect::from_min_size(bar.min, vec2(bar.width(), 4.0));
        self.seek_bar(ui, line, "oynatici-ilerleme", &now, 4.0);

        let cy = bar.center().y + 2.0;
        let c = bar.center().x;
        let w = bar.width();
        let show_times = w > 780.0;
        let show_modes = w > 620.0;

        // ---- sol: parça ----
        let left_end = c - if show_times { 230.0 } else { 150.0 };
        if let Some(t) = &now.track {
            let cover = Rect::from_center_size(pos2(bar.left() + ds::S5 + 30.0, cy), Vec2::splat(60.0));
            self.image(ui, now.art.as_deref(), cover, ds::R_S, ds::BOX);
            if kit::click(ui, cover, "oynatici-kapak", "Şimdi çalıyor sayfasını aç").on_hover_text("Şimdi çalıyor").clicked() {
                self.go(Route::NowPlaying);
            }
            let tx = cover.right() + ds::S3;
            let tw = (left_end - tx - 40.0).clamp(60.0, 280.0);
            let title = if t.is_loaded() { t.title.clone() } else { "…".into() };
            // Başlık: çalınan bağlama (liste, albüm) götürür.
            let target = now.context.as_ref().and_then(|c| context_route(&c.ctx));
            let (w1, open_ctx) = match &target {
                Some(_) => button::link(ui, pos2(tx, cy - 2.0), Align2::LEFT_BOTTOM, "oynatici-baslik", &title, ds::title(), ds::TEXT, tw),
                None => (kit::text(ui, pos2(tx, cy - 2.0), Align2::LEFT_BOTTOM, &title, ds::title(), ds::TEXT, tw), false),
            };
            if open_ctx && let Some(r) = target {
                self.go(r);
            }
            let (w2, open_artist) = button::artist_links(ui, pos2(tx, cy + 2.0), Align2::LEFT_TOP, "oynatici", t, ds::small(), ds::TEXT2, tw);
            if let Some(key) = open_artist {
                self.go(Route::Artist(key));
            }
            let heart = Rect::from_center_size(pos2(tx + w1.max(w2) + 24.0, cy), Vec2::splat(22.0));
            if button::heart(ui, heart, "oynatici", now.liked).clicked() {
                self.engine.send(Cmd::ToggleLike(t.clone()));
            }
        } else {
            kit::text(ui, pos2(bar.left() + ds::S5, cy), Align2::LEFT_CENTER, "Bir şey çalmıyor", ds::small(), ds::TEXT2, left_end - bar.left());
        }

        // ---- orta: denetimler ----
        let has = now.track.is_some();
        let play = Rect::from_center_size(pos2(c, cy), Vec2::splat(44.0));
        let prev = Rect::from_center_size(pos2(c - 52.0, cy), Vec2::splat(36.0));
        let next = Rect::from_center_size(pos2(c + 52.0, cy), Vec2::splat(36.0));
        if IconButton::new(Icon::Prev, "Önceki").tip("Önceki (⌘←)").fg(ds::ICON).glyph(22.0).enabled(has).show(ui, prev).clicked() {
            self.engine.send(Cmd::Prev);
        }
        if now.buffering {
            states::spinner(ui, play.center(), 13.0);
        } else {
            let (icon, name) = if now.playing { (Icon::Pause, "Duraklat") } else { (Icon::Play, "Çal") };
            if IconButton::new(icon, name).tip(if now.playing { "Duraklat (Boşluk)" } else { "Çal (Boşluk)" }).fg(ds::TEXT).glyph(32.0).enabled(has).show(ui, play).clicked() {
                self.engine.send(Cmd::TogglePlay);
            }
        }
        if IconButton::new(Icon::Next, "Sonraki").tip("Sonraki (⌘→)").fg(ds::ICON).glyph(22.0).enabled(has).show(ui, next).clicked() {
            self.engine.send(Cmd::Next);
        }
        if show_modes {
            let sh = Rect::from_center_size(pos2(c - 100.0, cy), Vec2::splat(32.0));
            let tip = if now.shuffle { "Karıştırmayı kapat (⌘S)" } else { "Karıştır (⌘S)" };
            if IconButton::new(Icon::Shuffle, "Karıştır").tip(tip).active(now.shuffle).glyph(19.0).show(ui, sh).clicked() {
                self.engine.send(Cmd::ToggleShuffle);
            }
            let rp = Rect::from_center_size(pos2(c + 100.0, cy), Vec2::splat(32.0));
            let (icon, tip) = match now.repeat {
                Repeat::Off => (Icon::Repeat, "Tekrarla: kapalı (⌘R)"),
                Repeat::All => (Icon::Repeat, "Tekrarla: tümü (⌘R)"),
                Repeat::One => (Icon::RepeatOne, "Tekrarla: bu parça (⌘R)"),
            };
            if IconButton::new(icon, "Tekrarla").tip(tip).active(now.repeat != Repeat::Off).glyph(19.0).show(ui, rp).clicked() {
                self.engine.send(Cmd::CycleRepeat);
            }
        }
        if show_times && has {
            self.time_labels(ui, &now, pos2(c - 128.0, cy), pos2(c + 128.0, cy));
        }

        // ---- sağ: kuyruk, aygıt, ses ----
        let pill = Rect::from_min_size(pos2(bar.right() - ds::GUTTER - 112.0, cy - 14.0), vec2(112.0, 28.0));
        if let Some(v) = slider::volume_pill(ui, pill, now.volume, now.muted) {
            self.engine.send(Cmd::SetVolume(v));
        }
        let vol = Rect::from_center_size(pos2(pill.left() - 22.0, cy), Vec2::splat(30.0));
        let level = if now.muted { 0.0 } else { now.volume };
        let vicon = if level <= 0.0 { Icon::Mute } else if level < 0.5 { Icon::VolumeLow } else { Icon::Volume };
        if IconButton::new(vicon, if now.muted { "Sesi aç" } else { "Sessize al" }).tip(if now.muted { "Sesi aç (M)" } else { "Sessize al (M)" }).glyph(20.0).show(ui, vol).clicked() {
            self.toggle_mute();
        }
        let mut x = vol.left() - 22.0;
        if show_times && self.audio.is_some() {
            let dev = Rect::from_center_size(pos2(x, cy), Vec2::splat(30.0));
            let resp = IconButton::new(Icon::Speaker, "Çıkış aygıtı").tip("Ses çıkışı").glyph(20.0).show(ui, dev);
            egui::Popup::menu(&resp).align(egui::RectAlign::TOP_END).gap(ds::S3).show(|ui| self.device_menu(ui));
            x -= 40.0;
        }
        // Sözler (Spotify) / yorumlar (SoundCloud): şimdi çalıyor sayfasının o sekmesi.
        if let Some(t) = &now.track {
            let (icon, name, tab) = if t.source == crate::model::Source::Spotify { (Icon::Lyrics, "Sözler", 1) } else { (Icon::Comment, "Yorumlar", 2) };
            let r = Rect::from_center_size(pos2(x, cy), Vec2::splat(30.0));
            let on = self.nav.cur == Route::NowPlaying && self.now_tab == tab;
            if IconButton::new(icon, name).tip(name).active(on).glyph(20.0).show(ui, r).clicked() {
                if on {
                    self.back();
                } else {
                    self.now_tab = tab;
                    self.go(Route::NowPlaying);
                }
            }
            x -= 40.0;
        }
        let q = Rect::from_center_size(pos2(x, cy), Vec2::splat(30.0));
        let on_queue = self.nav.cur == Route::Queue;
        if IconButton::new(Icon::Queue, "Kuyruk").tip("Kuyruk").active(on_queue).glyph(20.0).show(ui, q).clicked() {
            if on_queue {
                self.back();
            } else {
                self.go(Route::Queue);
            }
        }
    }

    /// Sessize al / aç (motorda; ses seviyesi korunur). Kaydırıcıyla sıfıra inmişse yarıya açar.
    pub(crate) fn toggle_mute(&mut self) {
        let now = self.now();
        if !now.muted && now.volume <= 0.0 {
            self.engine.send(Cmd::SetVolume(0.5));
        } else {
            self.engine.send(Cmd::SetMute(!now.muted));
        }
    }

    fn device_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(260.0);
        let (r, _) = ui.allocate_exact_size(vec2(260.0, 32.0), egui::Sense::hover());
        kit::text(ui, r.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, "Ses çıkışı", ds::title_bold(), ds::TEXT, 240.0);
        let devices = crate::audio::output_devices();
        if devices.is_empty() {
            let (r, _) = ui.allocate_exact_size(vec2(260.0, 30.0), egui::Sense::hover());
            kit::text(ui, r.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, "Aygıt bulunamadı", ds::small(), ds::TEXT2, 240.0);
        }
        let current = self.audio.as_ref().and_then(|a| a.device.clone()).or_else(|| devices.first().cloned());
        for (i, d) in devices.iter().enumerate() {
            let sel = current.as_deref() == Some(d.as_str());
            let label = if i == 0 { format!("{d} (varsayılan)") } else { d.clone() };
            let resp = menu::item(ui, if sel { Icon::Check } else { Icon::Speaker }, &label);
            if sel {
                icons::paint_at(ui.painter(), pos2(resp.rect.left() + 18.0, resp.rect.center().y), 17.0, Icon::Check, ds::GREEN);
            }
            if resp.clicked() {
                self.set_output_device(if i == 0 { None } else { Some(d.clone()) });
                ui.close();
            }
        }
    }
}
