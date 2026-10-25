//! "Radyo" — design/refs/1-radyo.webp'nin birebir karşılığı.
//! Açık gri neumorphic pencere; solda ikon rayı; dokulu "Radio Player" cihazı (LCD ekran,
//! dört yuvarlak tuş, döndürülen ses düğmesi, metal düğmeler, anahtar, LED, turuncu LCD'li
//! ön ayar şeridi); sağda arama + profil, vinil plaklı öneriler, Top Artist, Recent Playlist,
//! Top Album kartları ve lacivert mini oynatıcı.

use eframe::egui::{self, Align2, Color32, FontId, Rect, Stroke, TextureOptions, Vec2, pos2, vec2};

use super::PopStyle;

use crate::{
    engine::Cmd,
    fonts::{bold, lcd},
    icons::{self, Icon},
    model::{ListId, Source, fmt_duration},
    ui::{
        App, Route,
        chrome::LIGHTS,
        widgets::{self, click, text},
    },
};

const BG: Color32 = Color32::from_rgb(236, 236, 238);
const INK: Color32 = Color32::from_rgb(27, 27, 34);
const GRAY: Color32 = Color32::from_rgb(141, 141, 152);
const DEVICE: Color32 = Color32::from_rgb(76, 86, 119);
const DEVICE_D: Color32 = Color32::from_rgb(58, 66, 94);
const LABEL: Color32 = Color32::from_rgb(140, 150, 178);
const ORANGE: Color32 = Color32::from_rgb(242, 80, 34);
const LCD_BG: Color32 = Color32::from_rgb(169, 170, 165);
const LCD_INK: Color32 = Color32::from_rgb(38, 40, 38);
const CARD: Color32 = Color32::from_rgb(242, 242, 244);

impl App {
    pub(crate) fn layout_radio(&mut self, ui: &mut egui::Ui, screen: Rect) {
        ui.painter().rect_filled(screen, 0.0, BG);
        let rail = Rect::from_min_max(screen.min, pos2(screen.left() + 76.0, screen.bottom()));
        let device = Rect::from_min_max(pos2(rail.right() + 10.0, screen.top() + 16.0), pos2(rail.right() + 10.0 + (screen.width() * 0.32).clamp(380.0, 440.0), screen.bottom() - 16.0));
        let right = Rect::from_min_max(pos2(device.right() + 26.0, screen.top() + 12.0), pos2(screen.right() - 20.0, screen.bottom() - 14.0));
        self.drag_strip(ui, Rect::from_min_max(pos2(right.left(), screen.top()), pos2(right.right() - 260.0, screen.top() + 16.0)));
        self.drag_strip(ui, Rect::from_min_max(screen.min, pos2(rail.right(), screen.top() + LIGHTS.y)));
        self.radio_rail(ui, rail);
        self.radio_device(ui, device);
        self.radio_right(ui, right);
        self.window_buttons(ui, screen.right_top(), INK);
    }

    /// Neumorphic kabartma: açık sol-üst, koyu sağ-alt gölge.
    fn raised(&self, ui: &egui::Ui, r: Rect, radius: f32, fill: Color32) {
        widgets::shadow(ui, r, radius, 18, [6, 6], Color32::from_rgba_unmultiplied(170, 170, 182, 120));
        widgets::shadow(ui, r, radius, 16, [-5, -5], Color32::from_rgba_unmultiplied(255, 255, 255, 220));
        ui.painter().rect_filled(r, radius, fill);
    }

    fn radio_rail(&mut self, ui: &mut egui::Ui, rail: Rect) {
        let cx = rail.center().x;
        let logo = pos2(cx, rail.top() + LIGHTS.y + 30.0);
        ui.painter().circle_filled(logo, 16.0, ORANGE);
        icons::paint(ui.painter(), Rect::from_center_size(logo, Vec2::splat(15.0)), Icon::Waveform, Color32::WHITE);
        let cur = self.nav.cur.clone();
        let items = [
            (Icon::Home, Route::Home, "Ana sayfa"),
            (Icon::Note, Route::List(ListId::Liked(Source::Spotify)), "Beğenilen şarkılar"),
            (Icon::Playlist, Route::Library, "Kütüphane"),
            (Icon::HeartFill, Route::List(ListId::Liked(Source::SoundCloud)), "SoundCloud beğenileri"),
            (Icon::Stats, Route::Stats, "İstatistikler"),
            (Icon::Settings, Route::Settings, "Ayarlar"),
        ];
        let mut y = logo.y + 92.0;
        for (i, (icon, route, tip)) in items.iter().enumerate() {
            let r = Rect::from_center_size(pos2(cx, y), Vec2::splat(38.0));
            let resp = click(ui, r, ("radyo-ray", i)).on_hover_text(*tip);
            let sel = cur == *route;
            if sel {
                widgets::shadow(ui, r, 10.0, 10, [0, 4], Color32::from_rgba_unmultiplied(76, 86, 119, 90));
                ui.painter().rect_filled(r, 10.0, DEVICE);
            }
            icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(17.0)), *icon, if sel { Color32::WHITE } else if resp.hovered() { DEVICE } else { INK });
            if resp.clicked() {
                self.go(route.clone());
            }
            y += 60.0;
        }
        let out = Rect::from_center_size(pos2(cx, rail.bottom() - 46.0), Vec2::splat(36.0));
        if icons::button_at(ui, out, "radyo-cikis", Icon::Logout, INK, None).on_hover_text("Kapat").clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn noise(&mut self, ctx: &egui::Context) -> egui::TextureId {
        if self.noise_tex.is_none() {
            let n = 128usize;
            let mut h: u32 = 0x9e37_79b9;
            let mut px = Vec::with_capacity(n * n * 4);
            for _ in 0..n * n {
                h ^= h << 13;
                h ^= h >> 17;
                h ^= h << 5;
                let v = (h % 255) as u8;
                px.extend_from_slice(&[v, v, v, 22]);
            }
            let img = egui::ColorImage::from_rgba_unmultiplied([n, n], &px);
            let opts = TextureOptions { wrap_mode: egui::TextureWrapMode::Repeat, ..TextureOptions::NEAREST };
            self.noise_tex = Some(ctx.load_texture("radyo-gurultu", img, opts));
        }
        self.noise_tex.as_ref().unwrap().id()
    }

    fn radio_device(&mut self, ui: &mut egui::Ui, d: Rect) {
        let now = self.now();
        widgets::shadow(ui, d, 26.0, 40, [10, 16], Color32::from_rgba_unmultiplied(60, 66, 90, 120));
        widgets::vgradient(ui, d, DEVICE, DEVICE_D);
        let tex = self.noise(ui.ctx());
        let mut mesh = egui::Mesh::with_texture(tex);
        mesh.add_rect_with_uv(d, Rect::from_min_size(egui::Pos2::ZERO, d.size() / 128.0), Color32::WHITE);
        ui.painter().add(egui::Shape::mesh(mesh));
        // Gradyan ve doku köşesiz; yuvarlak gövdeyi zemin renginde dış çizgi keser.
        ui.painter().rect_stroke(d, 26.0, Stroke::new(12.0, BG), egui::StrokeKind::Outside);
        ui.painter().rect_stroke(d, 26.0, Stroke::new(1.0, Color32::from_white_alpha(30)), egui::StrokeKind::Inside);

        let x = d.left() + 28.0;
        let w = d.width() - 56.0;
        text(ui, pos2(x, d.top() + 66.0), Align2::LEFT_CENTER, "Radyo Çalar", bold(22.0), Color32::WHITE, w);
        let bc = Rect::from_center_size(pos2(d.right() - 46.0, d.top() + 64.0), Vec2::splat(30.0));
        if icons::button_at(ui, bc, "radyo-yayin", Icon::Broadcast, Color32::from_rgb(214, 220, 236), None).on_hover_text("Çalan parçadan radyo").clicked()
            && let Some(t) = &now.track
        {
            self.engine.send(Cmd::StartRadio(t.clone()));
        }

        // LCD ekran
        let lcd_r = Rect::from_min_size(pos2(x, d.top() + 118.0), vec2(w, 196.0));
        ui.painter().rect_filled(lcd_r, 14.0, LCD_BG);
        widgets::vgradient(ui, lcd_r.shrink(2.0), Color32::from_black_alpha(30), Color32::TRANSPARENT);
        ui.painter().rect_stroke(lcd_r, 14.0, Stroke::new(3.0, Color32::from_rgb(200, 202, 196)), egui::StrokeKind::Outside);
        let title = now.track.as_ref().map(|t| t.title.to_uppercase()).unwrap_or_else(|| "HAZIR".into());
        text(ui, pos2(lcd_r.center().x, lcd_r.top() + 50.0), Align2::CENTER_CENTER, &format!("ŞİMDİ ÇALIYOR.....{title}"), lcd(15.0), LCD_INK, lcd_r.width() - 30.0);
        let (m, s) = (now.pos / 60_000, (now.pos / 1000) % 60);
        text(ui, pos2(lcd_r.center().x, lcd_r.top() + 112.0), Align2::CENTER_CENTER, &format!("{m:02}.{s:02}"), lcd(70.0), LCD_INK, lcd_r.width());
        let src = now.track.as_ref().map_or("--", |t| if t.source == Source::Spotify { "SP" } else { "SC" });
        text(ui, pos2(lcd_r.left() + lcd_r.width() * 0.22, lcd_r.bottom() - 32.0), Align2::LEFT_CENTER, src, lcd(12.0), LCD_INK, 60.0);
        text(ui, pos2(lcd_r.left() + lcd_r.width() * 0.47, lcd_r.bottom() - 32.0), Align2::LEFT_CENTER, &fmt_duration(now.dur), lcd(12.0), LCD_INK, 80.0);

        // Dört yuvarlak tuş
        let by = lcd_r.bottom() + 76.0;
        let labels = [("İstasyon", Icon::Radio), ("Kaynak", Icon::Mic), ("Ön ayar", Icon::Sliders), ("Bilgi", Icon::Info)];
        for (i, (label, icon)) in labels.iter().enumerate() {
            let cx = x + w * (0.11 + 0.26 * i as f32);
            let c = pos2(cx, by);
            let r = Rect::from_center_size(c, Vec2::splat(64.0));
            let resp = click(ui, r, ("radyo-tus", i));
            ui.painter().circle_filled(c + vec2(3.0, 5.0), 33.0, Color32::from_black_alpha(70));
            ui.painter().circle_filled(c, 33.0, if resp.is_pointer_button_down_on() { DEVICE_D } else { Color32::from_rgb(70, 79, 110) });
            ui.painter().circle_stroke(c, 32.0, Stroke::new(1.5, Color32::from_white_alpha(if resp.hovered() { 70 } else { 36 })));
            icons::paint(ui.painter(), Rect::from_center_size(c, Vec2::splat(24.0)), *icon, Color32::from_rgb(226, 230, 240));
            text(ui, pos2(cx, by + 60.0), Align2::CENTER_CENTER, label, FontId::proportional(15.0), LABEL, 100.0);
            if resp.clicked() {
                match i {
                    0 => {
                        if let Some(t) = &now.track {
                            self.engine.send(Cmd::StartRadio(t.clone()));
                        }
                    }
                    1 => {
                        let to = if self.nav.cur == Route::List(ListId::Liked(Source::Spotify)) { Source::SoundCloud } else { Source::Spotify };
                        self.go(Route::List(ListId::Liked(to)));
                    }
                    2 => self.go(Route::Library),
                    _ => self.go(Route::NowPlaying),
                }
            }
        }

        // Ses düğmesi: dikey/yatay sürükle = döndür. -135°…+135° = 0…1.
        let kc = pos2(x + w * 0.5, by + 230.0);
        let kr = 88.0;
        let kresp = ui.interact(Rect::from_center_size(kc, Vec2::splat(kr * 2.0)), ui.scope_id().with("radyo-dugme"), egui::Sense::drag());
        if kresp.drag_started() {
            self.knob_drag = Some((now.volume, 0.0));
        }
        if let (true, Some((start, acc))) = (kresp.dragged(), self.knob_drag) {
            let dlt = kresp.drag_delta();
            let acc = acc + (dlt.x - dlt.y) / 260.0;
            self.knob_drag = Some((start, acc));
            self.muted_from = None;
            self.engine.send(Cmd::SetVolume((start + acc).clamp(0.0, 1.0)));
        }
        if kresp.drag_stopped() {
            self.knob_drag = None;
        }
        ui.painter().circle_filled(kc + vec2(6.0, 10.0), kr, Color32::from_black_alpha(80));
        ui.painter().circle_filled(kc, kr, Color32::from_rgb(52, 59, 86));
        ui.painter().circle_stroke(kc, kr - 10.0, Stroke::new(2.0, Color32::from_white_alpha(26)));
        ui.painter().circle_filled(kc, kr - 14.0, Color32::from_rgb(46, 52, 78));
        let ang = (-225.0f32 + 270.0 * now.volume).to_radians();
        ui.painter().circle_filled(kc + vec2(ang.cos(), ang.sin()) * (kr - 36.0), 11.0, Color32::from_rgb(28, 32, 50));
        text(ui, pos2(kc.x, kc.y + kr + 30.0), Align2::CENTER_CENTER, "Ses kontrolü", FontId::proportional(15.0), LABEL, 200.0);

        // Küçük metal düğmeler (önceki / ayarlar), anahtar (karıştır), LED (çalıyor)
        let mk = |ui: &egui::Ui, c: egui::Pos2| {
            ui.painter().circle_filled(c + vec2(2.0, 4.0), 26.0, Color32::from_black_alpha(70));
            widgets::vgradient(ui, Rect::from_center_size(c, Vec2::splat(4.0)), Color32::TRANSPARENT, Color32::TRANSPARENT);
            ui.painter().circle_filled(c, 26.0, Color32::from_rgb(126, 134, 158));
            ui.painter().circle_filled(c, 22.0, Color32::from_rgb(104, 112, 138));
        };
        let k1 = pos2(x + 30.0, kc.y - 46.0);
        mk(ui, k1);
        icons::paint(ui.painter(), Rect::from_center_size(k1, Vec2::splat(14.0)), Icon::Prev, Color32::from_rgb(230, 232, 240));
        if click(ui, Rect::from_center_size(k1, Vec2::splat(52.0)), "radyo-onceki").on_hover_text("Önceki").clicked() {
            self.engine.send(Cmd::Prev);
        }
        let k2 = pos2(x + 30.0, kc.y + 48.0);
        mk(ui, k2);
        icons::paint(ui.painter(), Rect::from_center_size(k2, Vec2::splat(16.0)), Icon::Settings, Color32::from_rgb(230, 232, 240));
        if click(ui, Rect::from_center_size(k2, Vec2::splat(52.0)), "radyo-ayar").on_hover_text("Ayarlar").clicked() {
            self.go(Route::Settings);
        }
        let sw = Rect::from_center_size(pos2(x + w - 30.0, kc.y - 50.0), vec2(54.0, 24.0));
        let sresp = click(ui, sw, "radyo-anahtar").on_hover_text("Karıştır");
        ui.painter().rect_filled(sw, 12.0, Color32::from_rgb(56, 63, 92));
        let kx = if now.shuffle { sw.right() - 12.0 } else { sw.left() + 12.0 };
        ui.painter().circle_filled(pos2(kx, sw.center().y), 10.0, Color32::from_rgb(170, 176, 196));
        if sresp.clicked() {
            self.engine.send(Cmd::ToggleShuffle);
        }
        let led = pos2(x + w - 30.0, kc.y + 50.0);
        let on = now.playing;
        if on {
            ui.painter().circle_filled(led, 18.0, Color32::from_rgba_unmultiplied(80, 255, 100, 40));
        }
        ui.painter().circle_filled(led, 10.0, if on { Color32::from_rgb(98, 222, 72) } else { Color32::from_rgb(70, 80, 70) });
        if click(ui, Rect::from_center_size(led, Vec2::splat(30.0)), "radyo-led").on_hover_text(if on { "Duraklat" } else { "Çal" }).clicked() {
            self.engine.send(Cmd::TogglePlay);
        }

        // Ön ayar şeridi: turuncu LCD + iki yuva + ok.
        let strip = Rect::from_min_max(pos2(x, d.bottom() - 156.0), pos2(x + w, d.bottom() - 30.0));
        widgets::shadow(ui, strip, 14.0, 14, [0, 6], Color32::from_black_alpha(60));
        ui.painter().rect_filled(strip, 14.0, Color32::from_rgb(64, 72, 102));
        ui.painter().rect_stroke(strip, 14.0, Stroke::new(1.0, Color32::from_white_alpha(40)), egui::StrokeKind::Inside);
        let third = strip.width() / 3.0;
        let qlen = self.engine.state.lock().unwrap().queue.tracks.len();
        let qpos = self.engine.state.lock().unwrap().queue.current_index().map(|i| i + 1).unwrap_or(0);
        text(ui, pos2(strip.left() + third / 2.0 + 4.0, strip.center().y - 6.0), Align2::CENTER_CENTER, &format!("{qpos:02}-{:02}", qlen.min(99)), lcd(30.0), ORANGE, third - 10.0);
        text(ui, pos2(strip.left() + third / 2.0 + 4.0, strip.center().y + 24.0), Align2::CENTER_CENTER, "KUYRUK", lcd(8.0), widgets::with_alpha(ORANGE, 160), third);
        let context = self.engine.state.lock().unwrap().context.clone();
        for slot in 0..2 {
            let r = Rect::from_min_size(pos2(strip.left() + third * (slot + 1) as f32, strip.top()), vec2(third - (if slot == 1 { 26.0 } else { 0.0 }), strip.height()));
            ui.painter().line_segment([pos2(r.left(), strip.top() + 18.0), pos2(r.left(), strip.bottom() - 18.0)], Stroke::new(1.0, Color32::from_white_alpha(40)));
            let key = format!("radyo-onayar-{slot}");
            let saved = self.engine.db.get(&key).ok().flatten();
            let resp = click(ui, r, ("radyo-onayar", slot));
            let (title, sub) = match &saved {
                Some(s) => (format!("Ö{}", slot + 1), s.split('|').nth(1).unwrap_or("").to_string()),
                None => ("Yeni".to_string(), "Eklemek için dokun".to_string()),
            };
            text(ui, pos2(r.center().x, r.center().y - 12.0), Align2::CENTER_CENTER, &title, FontId::proportional(18.0), Color32::from_rgb(214, 220, 236), r.width() - 8.0);
            text(ui, pos2(r.center().x, r.center().y + 16.0), Align2::CENTER_CENTER, &sub, FontId::proportional(12.5), LABEL, r.width() - 12.0);
            if resp.clicked() {
                match saved.as_deref().and_then(|s| s.split('|').next()).and_then(parse_list) {
                    Some(id) => self.play_list(&id),
                    None => {
                        if let Some(id) = &context {
                            let _ = self.engine.db.set(&key, &format!("{}|{}", list_key(id), self.list_title(id)));
                        }
                    }
                }
            }
            if saved.is_some() && resp.secondary_clicked() {
                let _ = self.engine.db.set(&key, "");
            }
        }
        let arrow = Rect::from_center_size(pos2(strip.right() - 16.0, strip.center().y), Vec2::splat(18.0));
        if icons::button_at(ui, arrow, "radyo-ok", Icon::Forward, Color32::from_rgb(214, 220, 236), None).on_hover_text("Sonraki parça").clicked() {
            self.engine.send(Cmd::Next);
        }
    }

    fn radio_right(&mut self, ui: &mut egui::Ui, right: Rect) {
        let top = right.top() + LIGHTS.y.max(8.0) + 16.0;
        // Arama (içe gömük), posta, zil, profil çipi.
        let search = Rect::from_min_size(pos2(right.left() + 8.0, top), vec2((right.width() * 0.4).min(300.0), 42.0));
        widgets::shadow(ui, search, 12.0, 10, [-3, -3], Color32::from_rgba_unmultiplied(255, 255, 255, 200));
        widgets::shadow(ui, search, 12.0, 10, [3, 3], Color32::from_rgba_unmultiplied(170, 170, 182, 90));
        self.search_field(ui, search, "Müzik ara", Color32::from_rgb(232, 232, 235), INK, GRAY, 12.0, FontId::proportional(14.5));
        let (name, img) = self.profile();
        let chip = Rect::from_min_size(pos2(right.right() - (if cfg!(target_os = "macos") { 190.0 } else { 330.0 }), top - 2.0), vec2(186.0, 46.0));
        if click(ui, chip, "radyo-profil").on_hover_text("Ayarlar").clicked() {
            self.go(Route::Settings);
        }
        self.avatar(ui, img.as_deref(), pos2(chip.left() + 22.0, chip.center().y), 17.0, Color32::from_rgb(220, 200, 180));
        text(ui, pos2(chip.left() + 48.0, chip.center().y), Align2::LEFT_CENTER, &name, FontId::proportional(14.0), INK, 110.0);
        icons::paint(ui.painter(), Rect::from_center_size(pos2(chip.right() - 14.0, chip.center().y), Vec2::splat(12.0)), Icon::ChevronDown, GRAY);
        let bell = Rect::from_center_size(pos2(chip.left() - 34.0, chip.center().y), Vec2::splat(42.0));
        self.raised(ui, bell, 12.0, CARD);
        icons::paint(ui.painter(), Rect::from_center_size(bell.center(), Vec2::splat(18.0)), Icon::Bell, INK);
        if click(ui, bell, "radyo-zil").on_hover_text("Arkadaş etkinliği").clicked() {
            self.friends_pop = !self.friends_pop;
        }
        self.friends_popover(ui, bell, PopStyle { bg: CARD, fg: INK, sub: GRAY, accent: ORANGE, hover: Color32::from_rgb(230, 230, 234) });
        let mail = Rect::from_center_size(pos2(bell.left() - 34.0, chip.center().y), Vec2::splat(42.0));
        self.raised(ui, mail, 12.0, CARD);
        icons::paint(ui.painter(), Rect::from_center_size(mail.center(), Vec2::splat(18.0)), Icon::Mail, INK);
        if click(ui, mail, "radyo-posta").on_hover_text("Kuyruk").clicked() {
            self.go(Route::Queue);
        }

        let body = Rect::from_min_max(pos2(right.left(), top + 66.0), right.max);
        if self.nav.cur != Route::Home {
            ui.painter().rect_filled(body, 20.0, Color32::from_rgb(244, 244, 246));
            self.content(ui, body.shrink(18.0));
            return;
        }
        // Öneriler: vinil plaklar
        let rec = self.made_for_you();
        let hdr = Rect::from_min_size(body.min, vec2(body.width(), 32.0));
        if widgets::section_header(ui, hdr, "radyo-tumu-1", "Senin için öneriler", bold(21.0), INK, Some(("Tümünü gör", FontId::proportional(15.0), INK))) {
            self.go(Route::MadeForYou);
        }
        let disc_d = ((body.width() - 40.0) / 3.6).clamp(150.0, 190.0);
        let row = Rect::from_min_size(pos2(body.left(), hdr.bottom() + 14.0), vec2(body.width(), disc_d + 80.0));
        let mut open = None;
        widgets::hscroll(ui, row, "radyo-plak", |ui| {
            for (i, p) in rec.iter().enumerate() {
                let (r, resp) = widgets::alloc(ui, vec2(disc_d + 24.0, disc_d + 76.0));
                let c = pos2(r.center().x, r.top() + disc_d / 2.0 + 2.0);
                widgets::shadow(ui, Rect::from_center_size(c, Vec2::splat(disc_d)), disc_d / 2.0, 16, [4, 8], Color32::from_black_alpha(60));
                ui.painter().circle_filled(c, disc_d / 2.0, Color32::from_rgb(24, 24, 28));
                ui.painter().circle_stroke(c, disc_d / 2.0 - 3.0, Stroke::new(1.0, Color32::from_white_alpha(30)));
                if p.image.is_none() && p.source == Source::Spotify {
                    self.request_art(&p.id);
                }
                self.avatar(ui, p.image.as_deref(), c, disc_d / 2.0 - 8.0, self.source_color(p.source));
                ui.painter().circle_filled(c, disc_d * 0.11, BG);
                if resp.hovered() {
                    ui.painter().circle_stroke(c, disc_d / 2.0 + 2.0, Stroke::new(2.0, ORANGE));
                }
                text(ui, pos2(c.x, r.top() + disc_d + 26.0), Align2::CENTER_CENTER, &p.name, bold(17.0), INK, disc_d + 20.0);
                let sub = if p.description.is_empty() { p.source.label().to_string() } else { p.description.clone() };
                text(ui, pos2(c.x, r.top() + disc_d + 52.0), Align2::CENTER_CENTER, &sub, FontId::proportional(14.5), GRAY, disc_d + 20.0);
                if resp.clicked() {
                    open = Some(i);
                }
            }
        });
        if let Some(i) = open {
            self.go(Route::List(ListId::Playlist(rec[i].source, rec[i].id.clone())));
        }

        let cards_top = row.bottom() + 16.0;
        let col_w = (body.width() - 22.0) / 2.0;
        let left = Rect::from_min_max(pos2(body.left(), cards_top), pos2(body.left() + col_w, body.bottom()));
        let rightc = Rect::from_min_max(pos2(left.right() + 22.0, cards_top), body.max);

        // Top Artist
        let artists_card = Rect::from_min_size(left.min, vec2(col_w, 164.0));
        self.raised(ui, artists_card, 18.0, CARD);
        let h = Rect::from_min_size(artists_card.min + vec2(20.0, 12.0), vec2(col_w - 40.0, 34.0));
        if widgets::section_header(ui, h, "radyo-tumu-2", "Sık sanatçılar", bold(16.0), INK, Some(("Tümü", FontId::proportional(12.5), ORANGE))) {
            self.go(Route::Artists);
        }
        let artists = self.top_artists();
        let n = 4.min(artists.len());
        for (i, a) in artists.iter().take(4).enumerate() {
            let cx = artists_card.left() + 20.0 + 29.0 + i as f32 * ((col_w - 40.0 - 58.0) / 3.0);
            let c = pos2(cx, artists_card.top() + 86.0);
            self.avatar(ui, a.image.as_deref(), c, 29.0, self.source_color(a.source).gamma_multiply(0.5));
            text(ui, pos2(cx, c.y + 46.0), Align2::CENTER_CENTER, &a.name, FontId::proportional(12.0), GRAY, 80.0);
            if click(ui, Rect::from_center_size(c, Vec2::splat(58.0)), ("radyo-sanatci", i)).clicked() {
                self.go(Route::Artist(a.key.clone()));
            }
        }
        if n == 0 {
            text(ui, artists_card.center() + vec2(0.0, 14.0), Align2::CENTER_CENTER, "Beğeniler yükleniyor…", FontId::proportional(13.0), GRAY, col_w);
        }

        // Recent Playlist
        let recent_card = Rect::from_min_max(pos2(left.left(), artists_card.bottom() + 18.0), left.max);
        self.raised(ui, recent_card, 18.0, CARD);
        let h = Rect::from_min_size(recent_card.min + vec2(24.0, 14.0), vec2(col_w - 48.0, 34.0));
        if widgets::section_header(ui, h, "radyo-tumu-3", "Son çalınanlar", bold(16.0), INK, Some(("Tümü", FontId::proportional(12.5), ORANGE))) {
            self.go(Route::List(ListId::Recent));
        }
        let (recent, _, _) = self.tracks_of(&ListId::Recent);
        let now = self.now();
        let list = Rect::from_min_max(recent_card.min + vec2(14.0, 56.0), recent_card.max - vec2(14.0, 10.0));
        let mut play = None;
        widgets::vscroll(ui, list, "radyo-son", |ui| {
            for (i, t) in recent.iter().take(12).enumerate() {
                let (r, resp) = widgets::alloc(ui, vec2(list.width() - 6.0, 62.0));
                let this = now.track.as_ref().is_some_and(|c| c.key() == t.key());
                if this {
                    self.raised(ui, r.shrink(3.0), 14.0, Color32::WHITE);
                }
                let c = pos2(r.left() + 32.0, r.center().y);
                ui.painter().circle_filled(c, 22.0, Color32::from_rgb(28, 28, 32));
                self.avatar(ui, t.artwork.as_deref(), c, 19.0, GRAY);
                ui.painter().circle_filled(c, 4.0, BG);
                text(ui, pos2(c.x + 34.0, r.center().y - 1.0), Align2::LEFT_BOTTOM, if t.is_loaded() { &t.title } else { "…" }, bold(15.5), INK, r.width() - 110.0);
                text(ui, pos2(c.x + 34.0, r.center().y + 2.0), Align2::LEFT_TOP, &t.artist, FontId::proportional(12.5), GRAY, r.width() - 110.0);
                let pc = pos2(r.right() - 26.0, r.center().y);
                ui.painter().circle_filled(pc + vec2(0.0, 2.0), 14.0, Color32::from_rgba_unmultiplied(242, 80, 34, 60));
                ui.painter().circle_filled(pc, 13.0, ORANGE);
                icons::paint(ui.painter(), Rect::from_center_size(pc, Vec2::splat(10.0)), if this && now.playing { Icon::Pause } else { Icon::Play }, Color32::WHITE);
                self.track_menu(&resp, t);
                if resp.clicked() {
                    play = Some((i, this));
                }
            }
        });
        if let Some((i, this)) = play {
            if this {
                self.engine.send(Cmd::TogglePlay);
            } else {
                self.play_tracks(recent.clone(), i);
            }
        }

        // Top Album
        let mini_h = 104.0;
        let album_card = Rect::from_min_max(rightc.min, pos2(rightc.right(), rightc.bottom() - mini_h - 14.0));
        self.raised(ui, album_card, 18.0, CARD);
        let h = Rect::from_min_size(album_card.min + vec2(24.0, 14.0), vec2(col_w - 48.0, 34.0));
        if widgets::section_header(ui, h, "radyo-tumu-4", "Albümlerin", bold(16.0), INK, Some(("Tümü", FontId::proportional(12.5), ORANGE))) {
            self.go(Route::Albums);
        }
        let albums = self.albums();
        let list = Rect::from_min_max(album_card.min + vec2(20.0, 60.0), album_card.max - vec2(14.0, 10.0));
        let mut open_album = None;
        let mut play_album = None;
        widgets::vscroll(ui, list, "radyo-album", |ui| {
            for (i, a) in albums.iter().take(10).enumerate() {
                let (r, resp) = widgets::alloc(ui, vec2(list.width() - 6.0, 108.0));
                let sq = Rect::from_min_size(pos2(r.left(), r.top() + 6.0), Vec2::splat(88.0));
                // Kapağın arkasından taşan plak
                let dc = pos2(sq.right() + 6.0, sq.center().y);
                ui.painter().circle_filled(dc, 40.0, Color32::from_rgb(28, 28, 32));
                self.avatar(ui, a.cover.as_deref(), dc, 15.0, GRAY);
                widgets::shadow(ui, sq, 6.0, 10, [2, 4], Color32::from_black_alpha(50));
                self.image(ui, a.cover.as_deref(), sq, 6.0, GRAY);
                let tx = sq.right() + 64.0;
                let tw = r.right() - tx - 50.0;
                text(ui, pos2(tx, r.top() + 22.0), Align2::LEFT_CENTER, &a.name, bold(15.5), INK, tw);
                text(ui, pos2(tx, r.top() + 44.0), Align2::LEFT_CENTER, &a.artist, FontId::proportional(12.5), GRAY, tw);
                icons::paint(ui.painter(), Rect::from_center_size(pos2(r.right() - 46.0, r.top() + 22.0), Vec2::splat(12.0)), Icon::Star, Color32::from_rgb(244, 168, 40));
                text(ui, pos2(r.right() - 36.0, r.top() + 22.0), Align2::LEFT_CENTER, &a.tracks.len().to_string(), FontId::proportional(12.5), GRAY, 40.0);
                let pill = Rect::from_min_size(pos2(tx, r.top() + 62.0), vec2(96.0, 26.0));
                self.raised(ui, pill, 13.0, Color32::WHITE);
                ui.painter().circle_filled(pill.left_center() + vec2(14.0, 0.0), 6.0, ORANGE);
                icons::paint(ui.painter(), Rect::from_center_size(pill.left_center() + vec2(14.0, 0.0), Vec2::splat(6.0)), Icon::Play, Color32::WHITE);
                text(ui, pill.left_center() + vec2(26.0, 0.0), Align2::LEFT_CENTER, "Albümü çal", FontId::proportional(11.5), INK, 70.0);
                if click(ui, pill, ("radyo-album-cal", i)).clicked() {
                    play_album = Some(i);
                } else if resp.clicked() {
                    open_album = Some(i);
                }
                icons::paint(ui.painter(), Rect::from_center_size(pos2(r.right() - 20.0, pill.center().y), Vec2::splat(15.0)), Icon::HeartFill, ORANGE);
            }
        });
        if let Some(i) = play_album {
            self.play_tracks(albums[i].tracks.clone(), 0);
        } else if let Some(i) = open_album {
            self.go(Route::Album(albums[i].key.clone()));
        }

        // Mini oynatıcı (lacivert)
        let mini = Rect::from_min_max(pos2(rightc.left(), rightc.bottom() - mini_h), rightc.max);
        widgets::shadow(ui, mini, 18.0, 20, [6, 10], Color32::from_rgba_unmultiplied(60, 66, 90, 120));
        ui.painter().rect_filled(mini, 18.0, DEVICE);
        if let Some(t) = &now.track {
            let c = pos2(mini.left() + 50.0, mini.center().y);
            self.avatar(ui, now.art.as_deref(), c, 33.0, DEVICE_D);
            if click(ui, Rect::from_center_size(c, Vec2::splat(66.0)), "radyo-mini-kapak").clicked() {
                self.go(Route::NowPlaying);
            }
            let tx = c.x + 50.0;
            text(ui, pos2(tx, mini.top() + 28.0), Align2::LEFT_CENTER, if t.is_loaded() { &t.title } else { "…" }, bold(17.0), Color32::WHITE, mini.width() - 160.0);
            text(ui, pos2(tx, mini.top() + 52.0), Align2::LEFT_CENTER, &t.artist, FontId::proportional(13.0), Color32::from_rgb(196, 202, 222), mini.width() - 160.0);
            let pr = Rect::from_center_size(pos2(mini.right() - 32.0, mini.top() + 28.0), Vec2::splat(28.0));
            if icons::button_at(ui, pr, "radyo-mini-oynat", if now.playing { Icon::Pause } else { Icon::Play }, Color32::WHITE, Some(ORANGE)).clicked() {
                self.engine.send(Cmd::TogglePlay);
            }
            let line = Rect::from_min_max(pos2(tx, mini.bottom() - 30.0), pos2(mini.right() - 20.0, mini.bottom() - 22.0));
            self.seek_bar(ui, line, "radyo-mini-ilerleme", &now, Color32::from_rgb(40, 46, 70), ORANGE, Some((ORANGE, 6.0)), 4.0);
            text(ui, pos2(tx, mini.bottom() - 10.0), Align2::LEFT_CENTER, &fmt_duration(now.pos), FontId::proportional(9.5), ORANGE, 40.0);
            text(ui, pos2(line.right(), mini.bottom() - 10.0), Align2::RIGHT_CENTER, &fmt_duration(now.dur), FontId::proportional(9.5), Color32::from_rgb(196, 202, 222), 40.0);
        } else {
            text(ui, mini.center(), Align2::CENTER_CENTER, "Bir şey çalmıyor", FontId::proportional(15.0), Color32::from_rgb(196, 202, 222), mini.width());
        }
    }
}

/// Ön ayar yuvası için liste anahtarı.
fn list_key(id: &ListId) -> String {
    match id {
        ListId::Liked(Source::Spotify) => "begeni:sp".into(),
        ListId::Liked(Source::SoundCloud) => "begeni:sc".into(),
        ListId::Playlist(Source::Spotify, p) => format!("pl:sp:{p}"),
        ListId::Playlist(Source::SoundCloud, p) => format!("pl:sc:{p}"),
        ListId::Local(n) => format!("yerel:{n}"),
        ListId::Recent => "son".into(),
        ListId::Top => "top".into(),
        ListId::Radio | ListId::Search => "son".into(),
    }
}

fn parse_list(s: &str) -> Option<ListId> {
    Some(match s {
        "begeni:sp" => ListId::Liked(Source::Spotify),
        "begeni:sc" => ListId::Liked(Source::SoundCloud),
        "son" => ListId::Recent,
        "top" => ListId::Top,
        _ => {
            if let Some(p) = s.strip_prefix("pl:sp:") {
                ListId::Playlist(Source::Spotify, p.into())
            } else if let Some(p) = s.strip_prefix("pl:sc:") {
                ListId::Playlist(Source::SoundCloud, p.into())
            } else {
                ListId::Local(s.strip_prefix("yerel:")?.parse().ok()?)
            }
        }
    })
}
