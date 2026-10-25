//! Ayarlar: gruplanmış satırlar (başlık + açıklama solda, denetim sağda), temanın renkleriyle.
//! Hesaplar, görünüm, çalma, depolama, kısayollar, hakkında.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Rect, Sense, pos2, vec2};

use super::{
    App, images,
    pages::open_folder,
    widgets::{self, click, text},
};
use crate::{
    engine::{Cmd, Conn},
    fonts::bold,
    theme::{LayoutKind, hex},
};

/// Grup içindeki satırın yeri: köşe yuvarlatması ve ayırıcı çizgi için.
#[derive(Clone, Copy, PartialEq)]
enum Pos {
    First,
    Middle,
    Last,
    Only,
}

fn pos_of(i: usize, n: usize) -> Pos {
    match (i, n) {
        (_, 1) => Pos::Only,
        (0, _) => Pos::First,
        (i, n) if i + 1 == n => Pos::Last,
        _ => Pos::Middle,
    }
}

const W_MAX: f32 = 820.0;

impl App {
    pub(crate) fn settings_page(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("ayarlar").auto_shrink(false).show(ui, |ui| {
            let full = ui.available_width();
            let w = full.min(W_MAX);
            ui.add_space(18.0);
            let (t, _) = ui.allocate_exact_size(vec2(full, 52.0), Sense::hover());
            text(ui, t.left_center() + vec2(24.0, 0.0), Align2::LEFT_CENTER, "Ayarlar", bold(34.0), self.text_color(), w);
            ui.add_space(8.0);

            self.settings_accounts(ui, w);
            self.settings_theme(ui, w);
            self.settings_playback(ui, w);
            self.settings_storage(ui, w);
            self.settings_shortcuts(ui, w);
            self.group_title(ui, "Hakkında");
            let ver = format!("Soundify {}", env!("CARGO_PKG_VERSION"));
            self.row(ui, w, Pos::Only, 64.0, &ver, "Spotify ve SoundCloud tek istemcide. Kişisel kullanım için.", |_, _, _| {});
            ui.add_space(40.0);
        });
    }

    fn group_title(&self, ui: &mut egui::Ui, title: &str) {
        ui.add_space(22.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
        text(ui, r.left_center() + vec2(26.0, 0.0), Align2::LEFT_CENTER, title, bold(19.0), self.text_color(), r.width());
        ui.add_space(4.0);
    }

    /// Tek satır: solda başlık + açıklama, sağda `control`'ün çizdiği denetim (alanı verilir).
    #[allow(clippy::too_many_arguments)]
    fn row(&mut self, ui: &mut egui::Ui, w: f32, pos: Pos, h: f32, title: &str, desc: &str, control: impl FnOnce(&mut Self, &mut egui::Ui, Rect)) {
        let (r, _) = ui.allocate_exact_size(vec2(w + 24.0, h), Sense::hover());
        let r = Rect::from_min_max(pos2(r.left() + 24.0, r.top()), r.max);
        let k = 12u8;
        let cr = match pos {
            Pos::Only => CornerRadius::same(k),
            Pos::First => CornerRadius { nw: k, ne: k, sw: 0, se: 0 },
            Pos::Last => CornerRadius { nw: 0, ne: 0, sw: k, se: k },
            Pos::Middle => CornerRadius::ZERO,
        };
        let fg = self.text_color();
        ui.painter().rect_filled(r, cr, widgets::with_alpha(self.card_bg(), 210));
        if matches!(pos, Pos::Middle | Pos::Last) {
            ui.painter().line_segment([r.left_top() + vec2(18.0, 0.0), r.right_top() - vec2(18.0, 0.0)], egui::Stroke::new(1.0, widgets::with_alpha(fg, 18)));
        }
        let ctrl = Rect::from_min_max(pos2(r.right() - 300.0, r.top()), pos2(r.right() - 18.0, r.bottom()));
        let tw = ctrl.left() - r.left() - 36.0;
        if desc.is_empty() {
            text(ui, pos2(r.left() + 18.0, r.center().y), Align2::LEFT_CENTER, title, FontId::proportional(15.5), fg, tw);
        } else {
            text(ui, pos2(r.left() + 18.0, r.center().y - 1.0), Align2::LEFT_BOTTOM, title, FontId::proportional(15.5), fg, tw);
            widgets::text_wrapped(ui, pos2(r.left() + 18.0, r.center().y + 2.0), desc, FontId::proportional(13.0), self.subtext(), tw, 2);
        }
        control(self, ui, ctrl);
    }

    fn settings_accounts(&mut self, ui: &mut egui::Ui, w: f32) {
        self.group_title(ui, "Hesaplar");
        let (sp, sc, profile, sc_user) = {
            let st = self.engine.state.lock().unwrap();
            (st.spotify.clone(), st.soundcloud.clone(), st.profile.clone(), st.sc_user.clone())
        };
        let status = |c: &Conn| match c {
            Conn::Ready => ("Bağlı", Color32::from_rgb(30, 215, 96)),
            Conn::Connecting => ("Bağlanıyor…", Color32::from_rgb(240, 180, 60)),
            Conn::Failed(_) => ("Bağlanamadı", Color32::from_rgb(235, 80, 80)),
        };
        let rows = [
            ("Spotify", sp, profile.clone(), self.source_color(crate::model::Source::Spotify)),
            ("SoundCloud", sc, sc_user, self.source_color(crate::model::Source::SoundCloud)),
        ];
        for (i, (service, conn, user, col)) in rows.into_iter().enumerate() {
            let (label, dot) = status(&conn);
            let desc = match (&conn, &user) {
                (Conn::Failed(e), _) => e.lines().next().unwrap_or("").to_string(),
                (_, Some((name, _))) => name.clone(),
                _ => String::new(),
            };
            let img = user.and_then(|(_, i)| i);
            self.row(ui, w, pos_of(i, 2), 72.0, service, &desc, |app, ui, ctrl| {
                text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, label, FontId::proportional(14.0), app.subtext(), 160.0);
                let g = widgets::galley(ui, label, FontId::proportional(14.0), dot, 160.0);
                ui.painter().circle_filled(pos2(ctrl.right() - g.size().x - 14.0, ctrl.center().y), 4.5, dot);
                let c = pos2(ctrl.right() - g.size().x - 50.0, ctrl.center().y);
                app.avatar(ui, img.as_deref(), c, 18.0, widgets::with_alpha(col, 120));
            });
        }
    }

    fn settings_theme(&mut self, ui: &mut egui::Ui, w: f32) {
        self.group_title(ui, "Görünüm");
        let (r, _) = ui.allocate_exact_size(vec2(w + 24.0, 196.0), Sense::hover());
        let r = Rect::from_min_max(pos2(r.left() + 24.0, r.top()), r.max);
        ui.painter().rect_filled(r, 12.0, widgets::with_alpha(self.card_bg(), 210));
        let themes: Vec<(usize, String, LayoutKind, Color32, Color32, Color32)> =
            self.themes.iter().enumerate().map(|(i, t)| (i, t.name.clone(), t.layout, hex(&t.bg), hex(&t.panel), hex(&t.accent))).collect();
        let card_w = 220.0;
        for (n, (i, name, layout, bg, panel, accent)) in themes.into_iter().enumerate() {
            let c = Rect::from_min_size(pos2(r.left() + 18.0 + n as f32 * (card_w + 18.0), r.top() + 18.0), vec2(card_w, 130.0));
            let resp = click(ui, c.expand2(vec2(0.0, 34.0)), ("tema-karti", i));
            // Küçük önizleme: tema yerleşiminin kaba hatları.
            match layout {
                LayoutKind::Glass => {
                    widgets::round_gradient(ui, c, 10.0, Color32::from_rgb(58, 92, 128), Color32::from_rgb(150, 92, 120), false);
                    ui.painter().rect_filled(Rect::from_min_size(c.min + vec2(10.0, 12.0), vec2(16.0, 80.0)), 8.0, Color32::from_white_alpha(70));
                    ui.painter().rect_filled(Rect::from_min_max(c.min + vec2(34.0, 12.0), c.max - vec2(10.0, 30.0)), 10.0, Color32::from_white_alpha(45));
                    ui.painter().rect_filled(Rect::from_min_max(pos2(c.left() + 34.0, c.bottom() - 22.0), c.max - vec2(10.0, 8.0)), 7.0, Color32::from_white_alpha(70));
                }
                _ => {
                    ui.painter().rect_filled(c, 10.0, bg);
                    ui.painter().rect_filled(Rect::from_min_size(c.min + vec2(8.0, 8.0), vec2(46.0, c.height() - 34.0)), 6.0, panel);
                    for k in 0..3 {
                        ui.painter().rect_filled(Rect::from_min_size(c.min + vec2(62.0 + k as f32 * 50.0, 10.0), vec2(42.0, 50.0)), 6.0, widgets::lighten(panel, 0.06));
                    }
                    ui.painter().rect_filled(Rect::from_min_max(pos2(c.left() + 62.0, c.top() + 68.0), pos2(c.right() - 8.0, c.top() + 84.0)), 4.0, widgets::lighten(panel, 0.04));
                    ui.painter().rect_filled(Rect::from_min_max(pos2(c.left(), c.bottom() - 20.0), c.max), CornerRadius { nw: 0, ne: 0, sw: 10, se: 10 }, panel);
                    ui.painter().rect_filled(Rect::from_min_size(pos2(c.center().x - 30.0, c.bottom() - 11.0), vec2(60.0, 2.0)), 1.0, accent);
                }
            }
            let sel = i == self.theme;
            let stroke = if sel { egui::Stroke::new(2.5, self.accent_now()) } else { egui::Stroke::new(1.0, widgets::with_alpha(self.text_color(), if resp.hovered() { 90 } else { 30 })) };
            ui.painter().rect_stroke(c, 10.0, stroke, egui::StrokeKind::Outside);
            text(ui, pos2(c.left() + 2.0, c.bottom() + 20.0), Align2::LEFT_CENTER, &name, bold(15.0), self.text_color(), card_w);
            if sel {
                text(ui, pos2(c.right(), c.bottom() + 20.0), Align2::RIGHT_CENTER, "Seçili", FontId::proportional(13.0), self.accent_now(), 80.0);
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.set_theme(i);
            }
        }
        let note = "Diğer temalar (Chill, Muzes, Radyo, Odak) Spotify ve SoundCloud özellikleri tamamlanınca geri gelecek.";
        text(ui, pos2(r.left() + 18.0, r.bottom() - 14.0), Align2::LEFT_CENTER, note, FontId::proportional(12.5), self.subtext(), r.width() - 36.0);
    }

    fn settings_playback(&mut self, ui: &mut egui::Ui, w: f32) {
        self.group_title(ui, "Çalma");
        let (crossfade, volume, private) = {
            let st = self.engine.state.lock().unwrap();
            (st.crossfade_secs, st.volume, st.private_session)
        };
        let accent = self.accent_now();
        let track = widgets::with_alpha(self.text_color(), 40);
        self.row(ui, w, Pos::First, 72.0, "Geçiş (crossfade)", "Parça biterken sıradaki üstüne açılır; Spotify ile SoundCloud arasında da.", |app, ui, ctrl| {
            let label = if crossfade == 0 { "Kapalı".to_string() } else { format!("{crossfade} sn") };
            text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, &label, bold(14.0), app.text_color(), 60.0);
            let s = Rect::from_min_max(pos2(ctrl.left() + 40.0, ctrl.center().y - 8.0), pos2(ctrl.right() - 70.0, ctrl.center().y + 8.0));
            if let Some(f) = widgets::slider(ui, s, "ayar-gecis", crossfade as f32 / 12.0, track, accent, Some((Color32::WHITE, 8.0)), 5.0) {
                let v = (f * 12.0).round() as u32;
                if v != crossfade {
                    app.engine.send(Cmd::SetCrossfade(v));
                }
            }
        });
        self.row(ui, w, Pos::Middle, 64.0, "Ses seviyesi", "", |app, ui, ctrl| {
            text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, &format!("%{}", (volume * 100.0).round()), bold(14.0), app.text_color(), 60.0);
            let s = Rect::from_min_max(pos2(ctrl.left() + 40.0, ctrl.center().y - 8.0), pos2(ctrl.right() - 70.0, ctrl.center().y + 8.0));
            if let Some(v) = widgets::slider(ui, s, "ayar-ses", volume, track, accent, Some((Color32::WHITE, 8.0)), 5.0) {
                app.muted_from = None;
                app.engine.send(Cmd::SetVolume(v));
            }
        });
        self.row(ui, w, Pos::Last, 72.0, "Gizli oturum", "Açıkken dinlediklerin geçmişe ve istatistiklere yazılmaz.", |app, ui, ctrl| {
            if toggle(ui, ctrl, "ayar-gizli", private, accent) {
                app.engine.send(Cmd::SetPrivate(!private));
            }
        });
    }

    fn settings_storage(&mut self, ui: &mut egui::Ui, w: f32) {
        self.group_title(ui, "Depolama");
        // Boyut her karede diskten okunmasın: birkaç saniyede bir tazelenir.
        let id = ui.make_persistent_id("ayar-onbellek-boyut");
        let now = ui.input(|i| i.time);
        let cached: Option<(f64, u64)> = ui.data(|d| d.get_temp(id));
        let size = match cached {
            Some((t, s)) if now - t < 3.0 => s,
            _ => {
                let s = images::cache_size();
                ui.data_mut(|d| d.insert_temp(id, (now, s)));
                s
            }
        };
        let mb = size as f64 / 1_048_576.0;
        self.row(ui, w, Pos::First, 72.0, "Kapak önbelleği", &format!("İndirilen kapaklar diskte tutulur, açılış hızlanır. Şu an {mb:.1} MB."), |app, ui, ctrl| {
            if pill_button(ui, ctrl, "ayar-onbellek-temizle", "Temizle", app.text_color()) {
                let _ = std::fs::remove_dir_all(images::cache_dir());
                let _ = std::fs::create_dir_all(images::cache_dir());
                ui.ctx().forget_all_images();
                ui.data_mut(|d| d.remove::<(f64, u64)>(id));
            }
        });
        let dir = crate::config_dir();
        self.row(ui, w, Pos::Last, 72.0, "Veriler", &format!("Ayarlar, geçmiş ve karışık playlist'ler: {}", dir.display()), |app, ui, ctrl| {
            if pill_button(ui, ctrl, "ayar-klasor", "Klasörü aç", app.text_color()) {
                open_folder(&dir);
            }
        });
    }

    fn settings_shortcuts(&mut self, ui: &mut egui::Ui, w: f32) {
        self.group_title(ui, "Klavye kısayolları");
        let cmd = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };
        let rows = [
            ("Çal / duraklat".to_string(), "Boşluk".to_string()),
            ("Ara".to_string(), format!("{cmd} K")),
            ("Geri / ileri".to_string(), format!("{cmd} [  /  {cmd} ]")),
            ("Geri / ileri (alternatif)".to_string(), "Alt ←  /  Alt →".to_string()),
            ("Geri / ileri (fare)".to_string(), "Yan tuşlar".to_string()),
        ];
        let n = rows.len();
        for (i, (what, keys)) in rows.into_iter().enumerate() {
            self.row(ui, w, pos_of(i, n), 48.0, &what, "", |app, ui, ctrl| {
                let g = widgets::galley(ui, &keys, FontId::monospace(13.0), app.text_color(), 260.0);
                let r = Align2::RIGHT_CENTER.anchor_size(ctrl.right_center(), g.size() + vec2(16.0, 8.0));
                ui.painter().rect_filled(r, 6.0, widgets::with_alpha(app.text_color(), 20));
                ui.painter().galley(r.min + vec2(8.0, 4.0), g, app.text_color());
            });
        }
    }
}

/// Aç/kapa anahtarı (sağa yaslı); tıklandıysa true.
fn toggle(ui: &egui::Ui, area: Rect, id: &str, on: bool, accent: Color32) -> bool {
    let r = Rect::from_min_size(pos2(area.right() - 46.0, area.center().y - 13.0), vec2(46.0, 26.0));
    let resp = click(ui, r, id);
    let t = ui.ctx().animate_bool(ui.make_persistent_id(id), on);
    let bg = if on { accent } else { Color32::from_gray(if resp.hovered() { 110 } else { 90 }) };
    ui.painter().rect_filled(r, 13.0, bg);
    let x = egui::lerp(r.left() + 13.0..=r.right() - 13.0, t);
    ui.painter().circle_filled(pos2(x, r.center().y), 10.0, Color32::WHITE);
    resp.clicked()
}

/// Kenarlıklı hap düğme (sağa yaslı).
fn pill_button(ui: &egui::Ui, area: Rect, id: &str, label: &str, fg: Color32) -> bool {
    let g = widgets::galley(ui, label, bold(13.5), fg, 200.0);
    let r = Align2::RIGHT_CENTER.anchor_size(area.right_center(), g.size() + vec2(32.0, 16.0));
    let resp = click(ui, r, id);
    ui.painter().rect_stroke(r, r.height() / 2.0, egui::Stroke::new(1.0, widgets::with_alpha(fg, if resp.hovered() { 220 } else { 110 })), egui::StrokeKind::Inside);
    if resp.hovered() {
        ui.painter().rect_filled(r, r.height() / 2.0, widgets::with_alpha(fg, 14));
    }
    ui.painter().galley(r.min + vec2(16.0, 8.0), g, fg);
    resp.clicked()
}

#[cfg(test)]
mod tests {
    use super::{Pos, pos_of};

    #[test]
    fn row_positions() {
        assert!(pos_of(0, 1) == Pos::Only);
        assert!(pos_of(0, 3) == Pos::First);
        assert!(pos_of(1, 3) == Pos::Middle);
        assert!(pos_of(2, 3) == Pos::Last);
    }
}
