//! Ayarlar: gruplanmış satırlar (başlık + açıklama solda, denetim sağda). Hesaplar, çalma,
//! arayüz, depolama, klavye kısayolları, hakkında. Her denetim gerçek bir ayarı değiştirir ve
//! kalıcıdır.

use eframe::egui::{self, Align2, CornerRadius, Rect, pos2, vec2};

use super::scroll;
use crate::{
    engine::{Cmd, Conn},
    icons::Icon,
    ui::{
        App, ds, images,
        kit::{
            self, button,
            dialog::{Confirmed, Dialog},
            menu, slider,
        },
    },
};

/// Grup içindeki satırın yeri: köşe yuvarlatması ve ayırıcı çizgi için.
#[derive(Clone, Copy, PartialEq, Debug)]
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
        scroll(ui, "ayarlar", |ui| {
            self.page_title(ui, "Ayarlar", None);
            let w = ui.available_width().min(W_MAX);
            self.settings_accounts(ui, w);
            self.settings_playback(ui, w);
            self.settings_interface(ui, w);
            self.settings_storage(ui, w);
            self.settings_shortcuts(ui, w);
            group(ui, "Hakkında");
            let ver = format!("Soundify {}", env!("CARGO_PKG_VERSION"));
            row(self, ui, w, Pos::Only, 72.0, &ver, "Spotify ve SoundCloud tek istemcide; kişisel kullanım için. Fontlar: Inter, Noto Emoji (OFL); simgeler: Phosphor (MIT).", |_, _, _| {});
        });
    }

    fn settings_accounts(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, "Hesaplar");
        let (sp, sc, profile, sc_user) = {
            let st = self.engine.state.lock().unwrap();
            (st.spotify.clone(), st.soundcloud.clone(), st.profile.clone(), st.sc_user.clone())
        };
        let rows = [("Spotify", sp, profile, crate::model::Source::Spotify), ("SoundCloud", sc, sc_user, crate::model::Source::SoundCloud)];
        for (i, (service, conn, user, src)) in rows.into_iter().enumerate() {
            let (label, dot) = match &conn {
                Conn::Ready => ("Bağlı", ds::GREEN),
                Conn::Connecting => ("Bağlanıyor…", ds::WARN),
                Conn::Failed(_) => ("Bağlanamadı", ds::DANGER),
            };
            let desc = match (&conn, &user) {
                (Conn::Failed(e), _) => format!("{} — yeniden denemek için uygulamayı yeniden başlat.", e.lines().next().unwrap_or("")),
                (_, Some((name, _))) => name.clone(),
                _ => String::new(),
            };
            let img = user.and_then(|(_, i)| i);
            row(self, ui, w, pos_of(i, 2), 72.0, service, &desc, |app, ui, ctrl| {
                let g = kit::galley(ui, label, ds::body(), ds::TEXT2, 160.0);
                kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, label, ds::body(), ds::TEXT2, 160.0);
                ui.painter().circle_filled(pos2(ctrl.right() - g.size().x - 14.0, ctrl.center().y), 4.5, dot);
                let c = pos2(ctrl.right() - g.size().x - 48.0, ctrl.center().y);
                ui.painter().circle_filled(c, 18.0, ds::source(src).gamma_multiply(0.5));
                app.person_avatar(ui, img.as_deref(), c, 18.0);
            });
        }
    }

    fn settings_playback(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, "Çalma");
        let (crossfade, volume, private, autoplay) = {
            let st = self.engine.state.lock().unwrap();
            (st.crossfade_secs, st.volume, st.private_session, st.autoplay)
        };
        let n = if self.audio.is_some() { 5 } else { 4 };
        row(self, ui, w, pos_of(0, n), 72.0, "Geçiş (crossfade)", "Parça biterken sıradaki üstüne açılır; Spotify ile SoundCloud arasında da.", |app, ui, ctrl| {
            let label = if crossfade == 0 { "Kapalı".to_string() } else { format!("{crossfade} sn") };
            kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, &label, ds::title_bold(), ds::TEXT, 60.0);
            let s = Rect::from_min_max(pos2(ctrl.left() + 40.0, ctrl.center().y - 8.0), pos2(ctrl.right() - 70.0, ctrl.center().y + 8.0));
            if let Some(f) = slider::plain(ui, s, "ayar-gecis", "Geçiş süresi", crossfade as f32 / 12.0, 1.0 / 12.0) {
                let v = (f * 12.0).round() as u32;
                if v != crossfade {
                    app.engine.send(Cmd::SetCrossfade(v));
                }
            }
        });
        row(self, ui, w, Pos::Middle, 72.0, "Otomatik oynatma", "Liste bitince benzer parçalarla devam et.", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Otomatik oynatma", autoplay) {
                app.engine.send(Cmd::SetAutoplay(!autoplay));
            }
        });
        row(self, ui, w, Pos::Middle, 64.0, "Ses seviyesi", "", |app, ui, ctrl| {
            kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, &format!("%{}", (volume * 100.0).round()), ds::title_bold(), ds::TEXT, 60.0);
            let s = Rect::from_min_max(pos2(ctrl.left() + 40.0, ctrl.center().y - 8.0), pos2(ctrl.right() - 70.0, ctrl.center().y + 8.0));
            if let Some(v) = slider::plain(ui, s, "ayar-ses", "Ses seviyesi", volume, 0.05) {
                app.engine.send(Cmd::SetVolume(v));
            }
        });
        if self.audio.is_some() {
            let cur = self.audio.as_ref().and_then(|a| a.device.clone()).unwrap_or_else(|| "Sistemin varsayılanı".into());
            row(self, ui, w, Pos::Middle, 64.0, "Ses çıkışı", "", |app, ui, ctrl| {
                let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-aygit", &cur, Some(Icon::Speaker));
                egui::Popup::menu(&resp).show(|ui| {
                    ui.set_min_width(260.0);
                    for (i, d) in crate::audio::output_devices().iter().enumerate() {
                        let label = if i == 0 { format!("{d} (varsayılan)") } else { d.clone() };
                        if menu::item(ui, Icon::Speaker, &label).clicked() {
                            app.set_output_device(if i == 0 { None } else { Some(d.clone()) });
                            ui.close();
                        }
                    }
                });
            });
        }
        row(self, ui, w, Pos::Last, 72.0, "Gizli oturum", "Açıkken dinlediklerin geçmişe ve istatistiklere yazılmaz.", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Gizli oturum", private) {
                app.engine.send(Cmd::SetPrivate(!private));
            }
        });
    }

    fn settings_interface(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, "Arayüz");
        let (reduce, panel, rail) = (self.reduce_motion, self.show_activity, self.rail);
        row(self, ui, w, Pos::First, 72.0, "Hareketi azalt", "Geçiş animasyonları ve titreşen göstergeler kapanır.", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Hareketi azalt", reduce) {
                let ctx = ui.ctx().clone();
                app.set_reduce_motion(&ctx, !reduce);
            }
        });
        row(self, ui, w, Pos::Middle, 72.0, "Etkinlik paneli", "Sağda şu an çalan, arkadaş etkinliği ve geçmiş.", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Etkinlik paneli", panel) {
                app.set_activity(!panel);
            }
        });
        row(self, ui, w, Pos::Last, 72.0, "Kenar çubuğunu daralt", "Yalnız simgeler; içerik için daha çok yer.", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Kenar çubuğunu daralt", rail) {
                app.set_rail(!rail);
            }
        });
    }

    fn settings_storage(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, "Depolama");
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
        row(self, ui, w, Pos::First, 72.0, "Kapak önbelleği", &format!("İndirilen kapaklar diskte tutulur, açılış hızlanır. Şu an {mb:.1} MB."), |app, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-onbellek", "Temizle", Some(Icon::Broom));
            if resp.clicked() {
                app.dialog = Some(Dialog::confirm("Kapak önbelleği temizlensin mi?", "Kapaklar gerektikçe yeniden indirilir; çalma geçmişin ve playlist'lerin etkilenmez.", "Temizle", Confirmed::ClearCache));
                ui.data_mut(|d| d.remove::<(f64, u64)>(id));
            }
        });
        let dir = crate::config_dir();
        row(self, ui, w, Pos::Last, 72.0, "Veriler", &format!("Ayarlar, geçmiş ve Soundify playlist'leri: {}", dir.display()), |_, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-klasor", "Klasörü aç", Some(Icon::Folder));
            if resp.clicked() {
                open_folder(&dir);
            }
        });
    }

    fn settings_shortcuts(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, "Klavye kısayolları");
        let c = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };
        let rows = [
            ("Çal / duraklat", "Boşluk".to_string()),
            ("Sonraki / önceki parça", format!("{c} →  /  {c} ←")),
            ("5 sn ileri / geri sar", "⇧ →  /  ⇧ ←".to_string()),
            ("Sesi aç / kıs", format!("{c} ↑  /  {c} ↓")),
            ("Sessize al", "M".to_string()),
            ("Karıştır / tekrarla", format!("{c} S  /  {c} R")),
            ("Beğen", format!("{c} L")),
            ("Ara", format!("{c} K  /  {c} F")),
            ("Yeni playlist", format!("{c} N")),
            ("Ayarlar", format!("{c} ,")),
            ("Geri / ileri", format!("{c} [  /  {c} ]")),
            ("Listede gezin / çal", "↑ ↓  /  Enter".to_string()),
            ("Kapat (diyalog, panel)", "Esc".to_string()),
        ];
        let n = rows.len();
        for (i, (what, keys)) in rows.into_iter().enumerate() {
            row(self, ui, w, pos_of(i, n), 46.0, what, "", |_, ui, ctrl| {
                let g = kit::galley(ui, &keys, ds::mono(), ds::TEXT, 260.0);
                let r = Align2::RIGHT_CENTER.anchor_size(ctrl.right_center(), g.size() + vec2(16.0, 8.0));
                ui.painter().rect_filled(r, 6.0, ds::HOVER);
                ui.painter().galley(r.min + vec2(8.0, 4.0), g, ds::TEXT);
            });
        }
    }
}

fn group(ui: &mut egui::Ui, title: &str) {
    ui.add_space(ds::S6);
    let r = kit::space(ui, vec2(ui.available_width(), 30.0));
    kit::text(ui, r.left_center(), Align2::LEFT_CENTER, title, ds::h3(), ds::TEXT, r.width());
    ui.add_space(ds::S1);
}

/// Tek satır: solda başlık + açıklama, sağda `control`'ün çizdiği denetim (alanı verilir).
#[allow(clippy::too_many_arguments)]
fn row(app: &mut App, ui: &mut egui::Ui, w: f32, pos: Pos, h: f32, title: &str, desc: &str, control: impl FnOnce(&mut App, &mut egui::Ui, Rect)) {
    let r = kit::space(ui, vec2(w, h));
    let k = ds::R_M as u8;
    let cr = match pos {
        Pos::Only => CornerRadius::same(k),
        Pos::First => CornerRadius { nw: k, ne: k, sw: 0, se: 0 },
        Pos::Last => CornerRadius { nw: 0, ne: 0, sw: k, se: k },
        Pos::Middle => CornerRadius::ZERO,
    };
    ui.painter().rect_filled(r, cr, ds::SURFACE);
    if matches!(pos, Pos::Middle | Pos::Last) {
        ui.painter().line_segment([r.left_top() + vec2(18.0, 0.0), r.right_top() - vec2(18.0, 0.0)], egui::Stroke::new(1.0, ds::DIVIDER));
    }
    let ctrl = Rect::from_min_max(pos2(r.right() - 300.0, r.top()), pos2(r.right() - 18.0, r.bottom()));
    let tw = ctrl.left() - r.left() - 36.0;
    if desc.is_empty() {
        kit::text(ui, pos2(r.left() + 18.0, r.center().y), Align2::LEFT_CENTER, title, ds::title(), ds::TEXT, tw);
    } else {
        kit::text(ui, pos2(r.left() + 18.0, r.center().y - 1.0), Align2::LEFT_BOTTOM, title, ds::title(), ds::TEXT, tw);
        kit::text_wrapped(ui, pos2(r.left() + 18.0, r.center().y + 2.0), desc, ds::small(), ds::TEXT2, tw, 2);
    }
    control(app, ui, ctrl);
}

pub(crate) fn open_folder(dir: &std::path::Path) {
    let cmd = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(cmd).arg(dir).spawn();
}

#[cfg(test)]
mod tests {
    use super::{Pos, pos_of};

    #[test]
    fn row_positions() {
        assert_eq!(pos_of(0, 1), Pos::Only);
        assert_eq!(pos_of(0, 3), Pos::First);
        assert_eq!(pos_of(1, 3), Pos::Middle);
        assert_eq!(pos_of(2, 3), Pos::Last);
    }
}
