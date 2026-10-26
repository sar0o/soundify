//! Ayarlar: gruplanmış satırlar (başlık + açıklama solda, denetim sağda). Hesaplar, çalma,
//! arayüz, depolama, klavye kısayolları, hakkında. Her denetim gerçek bir ayarı değiştirir ve
//! kalıcıdır.

use eframe::egui::{self, Align2, CornerRadius, Rect, pos2, vec2};

use super::scroll;
use crate::{
    engine::{Cmd, Conn},
    icons::{self, Icon},
    model::Source,
    ui::{
        App, ds, images,
        actions::SLEEP_CHOICES,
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

/// Kapak önbelleği sınırları (MB).
const CACHE_LIMITS: [u64; 4] = [100, 250, 500, 1000];
/// Arayüz ölçeği seçenekleri.
const ZOOMS: [f32; 4] = [0.9, 1.0, 1.1, 1.25];

impl App {
    pub(crate) fn settings_page(&mut self, ui: &mut egui::Ui) {
        let anchor = self.settings_anchor.take();
        scroll(ui, "ayarlar", |ui| {
            self.page_title(ui, "Ayarlar", None);
            let w = ui.available_width().min(W_MAX);
            self.settings_accounts(ui, w);
            self.settings_playback(ui, w);
            self.settings_quality(ui, w);
            self.settings_interface(ui, w);
            self.settings_privacy(ui, w);
            self.settings_storage(ui, w);
            let top = ui.cursor().top();
            self.settings_shortcuts(ui, w);
            if anchor == Some("kisayollar") {
                ui.scroll_to_rect(Rect::from_min_size(pos2(ui.cursor().left(), top), vec2(w, 40.0)), Some(egui::Align::TOP));
            }
            self.settings_about(ui, w);
        });
    }

    fn settings_accounts(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, "Hesaplar");
        let (sp, sc, profile, sc_user) = {
            let st = self.engine.state.lock().unwrap();
            (st.spotify.clone(), st.soundcloud.clone(), st.profile.clone(), st.sc_user.clone())
        };
        let rows = [("Spotify", sp, profile, Source::Spotify), ("SoundCloud", sc, sc_user, Source::SoundCloud)];
        for (i, (service, conn, user, src)) in rows.into_iter().enumerate() {
            let (label, dot) = match &conn {
                Conn::Ready => ("Bağlı", ds::GREEN),
                Conn::Connecting => ("Bağlanıyor…", ds::WARN),
                Conn::Failed(_) => ("Bağlanamadı", ds::DANGER),
            };
            let desc = match (&conn, &user) {
                (Conn::Failed(e), _) => e.lines().next().unwrap_or("").to_string(),
                (_, Some((name, _))) => format!("{name} olarak bağlı"),
                (Conn::Connecting, _) => "Bağlanıyor…".to_string(),
                _ => String::new(),
            };
            let img = user.and_then(|(_, i)| i);
            row(self, ui, w, pos_of(i, 2), 76.0, service, &desc, |app, ui, ctrl| {
                // Sağdan: yeniden bağlan, durum, avatar.
                let (pr, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, ("yeniden", service), "Yeniden bağlan", Some(Icon::Refresh));
                if resp.on_hover_text("Oturumu yenile (bağlantı koptuysa ya da ayar değiştiyse)").clicked() {
                    app.engine.send(Cmd::Reconnect(src));
                }
                let g = kit::galley(ui, label, ds::body(), ds::TEXT2, 160.0);
                let lx = pr.left() - ds::S4;
                kit::text(ui, pos2(lx, ctrl.center().y), Align2::RIGHT_CENTER, label, ds::body(), ds::TEXT2, 160.0);
                ui.painter().circle_filled(pos2(lx - g.size().x - 10.0, ctrl.center().y), 4.5, dot);
                let c = pos2(lx - g.size().x - 40.0, ctrl.center().y);
                app.person_avatar(ui, img.as_deref(), c, 16.0);
            });
        }
    }

    fn settings_playback(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, "Çalma");
        let (crossfade, volume, autoplay, sleep) = {
            let st = self.engine.state.lock().unwrap();
            (st.crossfade_secs, st.volume, st.autoplay, st.sleep)
        };
        row(self, ui, w, Pos::First, 76.0, "Geçiş (crossfade)", "Parça biterken sıradaki üstüne açılır; servisler arasında da.", |app, ui, ctrl| {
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
        row(self, ui, w, Pos::Middle, 76.0, "Otomatik oynatma", "Liste bitince benzer parçalarla devam et.", |app, ui, ctrl| {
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
        let left = sleep.and_then(|s| s.remaining()).map(|d| format!("{} dk kaldı", d.as_secs().div_ceil(60)));
        let desc = match (sleep.map(|s| s.choice), left) {
            (Some(crate::engine::Sleep::EndOfTrack), _) => "Çalan parça bitince duracak.".to_string(),
            (Some(_), Some(l)) => format!("Ses yavaşça kısılıp duracak · {l}"),
            _ => "Belirlediğin süre sonunda ses yavaşça kısılıp durur.".to_string(),
        };
        row(self, ui, w, Pos::Last, 76.0, "Uyku zamanlayıcısı", &desc, |app, ui, ctrl| {
            let cur = SLEEP_CHOICES.iter().find(|(c, _)| *c == sleep.map(|s| s.choice)).map_or("Kapalı", |c| c.1);
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-uyku", cur, Some(Icon::Moon));
            egui::Popup::menu(&resp).show(|ui| {
                for (choice, label) in SLEEP_CHOICES {
                    if menu::item(ui, if choice == sleep.map(|s| s.choice) { Icon::Check } else { Icon::Timer }, label).clicked() {
                        app.engine.send(Cmd::SetSleep(choice));
                        ui.close();
                    }
                }
            });
            if sleep.is_some() {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs(10));
            }
        });
    }

    fn settings_quality(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, "Ses kalitesi");
        let (quality, normalize) = {
            let st = self.engine.state.lock().unwrap();
            (st.quality, st.normalize)
        };
        row(self, ui, w, Pos::First, 76.0, "Spotify akış kalitesi", "Yüksek kalite daha çok veri kullanır. Spotify yeniden bağlanınca uygulanır.", |app, ui, ctrl| {
            let mut x = ctrl.right();
            for (q, label) in [(2u8, "320 kbps"), (1, "160"), (0, "96")] {
                let gw = kit::galley(ui, label, ds::body(), ds::TEXT, 120.0).size().x + 28.0;
                x -= gw;
                let (_, clicked) = button::chip(ui, pos2(x, ctrl.center().y - 16.0), ("kalite", q), label, quality == q);
                if clicked && q != quality {
                    app.engine.send(Cmd::SetQuality(q));
                }
                x -= ds::S2;
            }
        });
        row(self, ui, w, Pos::Last, 76.0, "Ses seviyesini dengele", "Parçalar arasındaki ses farkını eşitler (Spotify). Yeniden bağlanınca uygulanır.", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Ses seviyesini dengele", normalize) {
                app.engine.send(Cmd::SetNormalize(!normalize));
            }
        });
    }

    fn settings_interface(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, "Arayüz");
        let (reduce, panel, rail, bg) = (self.reduce_motion, self.show_activity, self.rail, self.close_to_background);
        let zoom = ui.ctx().zoom_factor();
        row(self, ui, w, Pos::First, 76.0, "Arayüz ölçeği", "Yazılar ve düğmeler büyür ya da küçülür (⌘+ / ⌘−).", |app, ui, ctrl| {
            let mut x = ctrl.right();
            for z in ZOOMS.iter().rev() {
                let label = format!("%{}", (z * 100.0).round());
                let gw = kit::galley(ui, &label, ds::body(), ds::TEXT, 120.0).size().x + 28.0;
                x -= gw;
                let (_, clicked) = button::chip(ui, pos2(x, ctrl.center().y - 16.0), ("olcek", (z * 100.0) as u32), &label, (zoom - z).abs() < 0.01);
                if clicked {
                    let ctx = ui.ctx().clone();
                    app.set_zoom(&ctx, *z);
                }
                x -= ds::S2;
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, "Hareketi azalt", "Geçiş animasyonları ve titreşen göstergeler kapanır.", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Hareketi azalt", reduce) {
                let ctx = ui.ctx().clone();
                app.set_reduce_motion(&ctx, !reduce);
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, "Etkinlik paneli", "Sağda şu an çalan, arkadaş etkinliği ve geçmiş (⌘⌥A).", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Etkinlik paneli", panel) {
                app.set_activity(!panel);
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, "Kenar çubuğunu daralt", "Yalnız simgeler; içerik için daha çok yer (⌘⌥S).", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Kenar çubuğunu daralt", rail) {
                app.set_rail(!rail);
            }
        });
        row(self, ui, w, Pos::Last, 76.0, "Kapatınca arka planda çal", "Pencereyi kapatmak müziği durdurmaz; Dock'tan geri açılır. Çıkmak için ⌘Q.", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Kapatınca arka planda çal", bg) {
                app.close_to_background = !bg;
                let _ = app.engine.db.set("kapatinca", if app.close_to_background { "arka" } else { "cik" });
            }
        });
    }

    fn settings_privacy(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, "Gizlilik");
        let private = self.engine.state.lock().unwrap().private_session;
        row(self, ui, w, Pos::First, 76.0, "Gizli oturum", "Açıkken dinlediklerin geçmişe ve istatistiklere yazılmaz.", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Gizli oturum", private) {
                app.engine.send(Cmd::SetPrivate(!private));
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, "Dinleme geçmişi", "Son çalınanlar, kısayollar ve Soundify istatistiklerin silinir.", |app, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-gecmis", "Temizle", Some(Icon::Trash));
            if resp.clicked() {
                app.dialog = Some(Dialog::confirm("Dinleme geçmişi silinsin mi?", "Son çalınanlar, ana sayfa kısayolları ve istatistiklerin sıfırlanır. Spotify ve SoundCloud'daki geçmişin etkilenmez.", "Temizle", Confirmed::ClearHistory));
            }
        });
        let n = self.search_history.len();
        row(self, ui, w, Pos::Last, 76.0, "Arama geçmişi", &format!("{n} kayıtlı arama"), |app, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-arama", "Temizle", Some(Icon::Trash));
            if resp.clicked() {
                app.dialog = Some(Dialog::confirm("Arama geçmişi silinsin mi?", "Arama kutusunun önerdiği son aramalar silinir.", "Temizle", Confirmed::ClearSearchHistory));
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
        let limit = self.engine.db.get("onbellek_siniri").ok().flatten().and_then(|v| v.parse::<u64>().ok()).unwrap_or(500);
        row(self, ui, w, Pos::First, 76.0, "Kapak önbelleği", &format!("Kapaklar diskte tutulur, sayfalar hızlı açılır. Şu an {mb:.1} MB."), |app, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-onbellek", "Temizle", Some(Icon::Broom));
            if resp.clicked() {
                app.dialog = Some(Dialog::confirm("Kapak önbelleği temizlensin mi?", "Kapaklar gerektikçe yeniden indirilir; çalma geçmişin ve playlist'lerin etkilenmez.", "Temizle", Confirmed::ClearCache));
                ui.data_mut(|d| d.remove::<(f64, u64)>(id));
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, "Önbellek sınırı", "Sınır aşılınca en uzun süredir görülmeyen kapaklar silinir.", |app, ui, ctrl| {
            let mut x = ctrl.right();
            for l in CACHE_LIMITS.iter().rev() {
                let label = if *l >= 1000 { format!("{} GB", l / 1000) } else { format!("{l} MB") };
                let gw = kit::galley(ui, &label, ds::body(), ds::TEXT, 120.0).size().x + 28.0;
                x -= gw;
                let (_, clicked) = button::chip(ui, pos2(x, ctrl.center().y - 16.0), ("sinir", *l), &label, limit == *l);
                if clicked {
                    let _ = app.engine.db.set("onbellek_siniri", &l.to_string());
                    let bytes = l * 1_048_576;
                    std::thread::spawn(move || images::prune_cache(bytes));
                    ui.data_mut(|d| d.remove::<(f64, u64)>(id));
                }
                x -= ds::S2;
            }
        });
        let dir = crate::config_dir();
        row(self, ui, w, Pos::Last, 76.0, "Veriler", &format!("Ayarlar, geçmiş ve Soundify playlist'leri: {}", dir.display()), |_, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-klasor", "Klasörü aç", Some(Icon::Folder));
            if resp.clicked() {
                open_folder(&dir);
            }
        });
    }

    fn settings_shortcuts(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, "Klavye kısayolları");
        let c = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };
        let ctrl = if cfg!(target_os = "macos") { "⌃" } else { "Ctrl+" };
        let rows = [
            ("Çal / duraklat", "Boşluk".to_string()),
            ("Sonraki / önceki parça", format!("{ctrl}{c} →  /  {ctrl}{c} ←")),
            ("5 sn ileri / geri sar", "⇧ →  /  ⇧ ←".to_string()),
            ("Sesi aç / kıs", format!("{c} ↑  /  {c} ↓")),
            ("Sessize al", "M".to_string()),
            ("Karıştır / tekrarla", format!("{c} S  /  {c} R")),
            ("Beğen", format!("{c} L")),
            ("Ara", format!("{c} K")),
            ("Yeni playlist / kuyruğu kaydet", format!("{c} N  /  ⇧{c} S")),
            ("Ana sayfa / göz at / kütüphane", format!("{c} 1  /  {c} 2  /  {c} 3")),
            ("Kuyruk / şimdi çalıyor", format!("⌥{c} Q  /  ⌥{c} N")),
            ("Kenar çubuğu / Etkinlik paneli", format!("⌥{c} S  /  ⌥{c} A")),
            ("Profil / ayarlar", format!("⇧{c} P  /  {c} ,")),
            ("Geri / ileri", format!("{c} [  /  {c} ]")),
            ("Yakınlaştır / uzaklaştır / sıfırla", format!("{c} +  /  {c} −  /  {c} 0")),
            ("Pencereyi gizle / çık", format!("{c} W  /  {c} Q")),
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

    fn settings_about(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, "Hakkında");
        let ver = format!("Soundify {}", env!("CARGO_PKG_VERSION"));
        row(self, ui, w, Pos::First, 76.0, &ver, "Spotify ve SoundCloud tek istemcide; kişisel kullanım için. Inter, Noto Emoji (OFL), Phosphor (MIT).", |_, _, _| {});
        // Bellek: işletim sisteminin gördüğü ayak izi (Etkinlik Monitörü'ndeki değer).
        let id = ui.make_persistent_id("ayar-bellek");
        let now = ui.input(|i| i.time);
        let cached: Option<(f64, u64)> = ui.data(|d| d.get_temp(id));
        let mem = match cached {
            Some((t, m)) if now - t < 2.0 => Some(m),
            _ => crate::memory_footprint().inspect(|m| {
                ui.data_mut(|d| d.insert_temp(id, (now, *m)));
            }),
        };
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(2));
        let label = mem.map_or("bilinmiyor".to_string(), |m| format!("{:.0} MB", m as f64 / 1_048_576.0));
        row(self, ui, w, Pos::Last, 64.0, "Bellek kullanımı", "", |_, ui, ctrl| {
            kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, &label, ds::title_bold(), ds::TEXT, 160.0);
            icons::paint_at(ui.painter(), pos2(ctrl.right() - kit::galley(ui, &label, ds::title_bold(), ds::TEXT, 160.0).size().x - 18.0, ctrl.center().y), 18.0, Icon::Memory, ds::TEXT2);
        });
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
    let ctrl = Rect::from_min_max(pos2(r.right() - 330.0, r.top()), pos2(r.right() - 18.0, r.bottom()));
    let tw = ctrl.left() - r.left() - 36.0;
    if desc.is_empty() {
        kit::text(ui, pos2(r.left() + 18.0, r.center().y), Align2::LEFT_CENTER, title, ds::title(), ds::TEXT, tw);
    } else {
        // Başlık + açıklama bloğu satırda dikey ortalanır (açıklama iki satıra taşsa da).
        let dg = kit::galley_wrapped(ui, desc, ds::small(), ds::TEXT2, tw, 2);
        let block = 20.0 + 3.0 + dg.size().y;
        let top = r.center().y - block / 2.0;
        kit::text(ui, pos2(r.left() + 18.0, top), Align2::LEFT_TOP, title, ds::title(), ds::TEXT, tw);
        ui.painter().galley(pos2(r.left() + 18.0, top + 23.0), dg, ds::TEXT2);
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
