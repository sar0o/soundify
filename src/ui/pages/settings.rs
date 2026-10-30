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

/// Sayfanın üstündeki bölüm çipleri: (kimlik, ad).
const SECTIONS: [(&str, &str); 9] = [
    ("calma", "Çalma"),
    ("esitleyici", "Ekolayzer"),
    ("kalite", "Kalite"),
    ("arayuz", "Arayüz"),
    ("oneriler", "Öneriler"),
    ("gizlilik", "Gizlilik"),
    ("depolama", "Depolama"),
    ("kisayollar", "Kısayollar"),
    ("hakkinda", "Hakkında"),
];

/// Dikey bant kaydırıcısı: değer (dB) çubuğun yüksekliğinde; sürükle, çift tıkla sıfırla,
/// tekerlekle ±0.5 dB. Değişen değeri döner.
fn vslider(ui: &egui::Ui, track: Rect, id: impl egui::AsIdSalt, db: f32, y_of: impl Fn(f32) -> f32, accent: egui::Color32) -> Option<f32> {
    let resp = ui.interact(track.expand2(vec2(6.0, 8.0)), ui.make_persistent_id(("dikey", id)), egui::Sense::click_and_drag());
    kit::label(&resp, egui::Role::Slider, &format!("{db:+.1} dB"));
    let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.dragged(), ds::FAST);
    let x = track.center().x;
    let zero = y_of(0.0);
    let y = y_of(db);
    ui.painter().line_segment([pos2(x, track.top()), pos2(x, track.bottom())], egui::Stroke::new(3.0, ds::TRACK));
    ui.painter().line_segment([pos2(x, zero), pos2(x, y)], egui::Stroke::new(3.0, accent));
    let r = 7.0 + 2.0 * hover;
    ui.painter().circle_filled(pos2(x, y), r, egui::Color32::WHITE);
    if hover > 0.01 {
        crate::ui::kit::slider::bubble(ui, pos2(x, y - r - 2.0), &format!("{db:+.1} dB"));
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    let max = crate::dsp::MAX_DB;
    if resp.double_clicked() {
        return Some(0.0);
    }
    if (resp.dragged() || resp.clicked())
        && let Some(p) = resp.interact_pointer_pos()
    {
        let v = egui::remap_clamp(p.y, track.bottom()..=track.top(), -max..=max);
        return Some((v * 2.0).round() / 2.0);
    }
    if resp.hovered() {
        let d = ui.input(|i| i.smooth_scroll_delta.y);
        if d.abs() > 0.5 {
            return Some((db + d.signum() * 0.5).clamp(-max, max));
        }
    }
    None
}

impl App {
    pub(crate) fn settings_page(&mut self, ui: &mut egui::Ui) {
        let anchor = self.settings_anchor.take();
        scroll(ui, "ayarlar", |ui| {
            self.page_title(ui, "Ayarlar", None);
            let w = ui.available_width().min(W_MAX);
            // Bölümlere atla (uzun sayfada).
            let row = kit::space(ui, vec2(ui.available_width(), 34.0));
            let mut x = row.left();
            for (id, label) in SECTIONS {
                let g = kit::galley(ui, label, ds::body(), ds::TEXT, 200.0);
                if x + g.size().x + 28.0 > row.right() {
                    break;
                }
                let (r, clicked) = button::chip(ui, pos2(x, row.top()), ("ayar-bolum", id), label, false);
                if clicked {
                    self.settings_anchor = Some(id);
                }
                x = r.right() + ds::S2;
            }
            let jump = |ui: &mut egui::Ui, id: &str| {
                if anchor == Some(id) {
                    let top = ui.cursor().top();
                    ui.scroll_to_rect(Rect::from_min_size(pos2(ui.cursor().left(), top), vec2(w, 40.0)), Some(egui::Align::TOP));
                }
            };
            jump(ui, "hesaplar");
            self.settings_accounts(ui, w);
            jump(ui, "calma");
            self.settings_playback(ui, w);
            jump(ui, "esitleyici");
            self.settings_eq(ui, w);
            jump(ui, "kalite");
            self.settings_quality(ui, w);
            jump(ui, "arayuz");
            self.settings_interface(ui, w);
            jump(ui, "oneriler");
            self.settings_recs(ui, w);
            jump(ui, "gizlilik");
            self.settings_privacy(ui, w);
            jump(ui, "depolama");
            self.settings_storage(ui, w);
            jump(ui, "kisayollar");
            self.settings_shortcuts(ui, w);
            jump(ui, "hakkinda");
            self.settings_about(ui, w);
        });
    }

    /// Ses ayarını uygula (anında) ve kaydet.
    pub(crate) fn set_sound(&mut self, s: crate::dsp::Settings) {
        if let Some(a) = &self.audio {
            a.output.dsp.apply(&s);
        }
        if let Ok(j) = serde_json::to_string(&s) {
            let _ = self.engine.db.set("ses_isleme", &j);
        }
        self.sound = s;
    }

    /// Ekolayzer: aç/kapa ve hazır ayarlar; frekans yanıtı eğrisi, 10 dikey bant ve ön
    /// kazanç. Bant çubuğuna çift tıklamak sıfırlar, üzerindeyken tekerlek ±0.5 dB oynatır.
    fn settings_eq(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, "Ekolayzer");
        let s = self.sound.clone();
        row(self, ui, w, Pos::First, 76.0, "Ekolayzer", "İki servisin sesine birden uygulanır; ayarlar anında duyulur.", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Ekolayzer", s.eq) {
                app.set_sound(crate::dsp::Settings { eq: !s.eq, ..s.clone() });
            }
            let (_, resp) = button::pill(ui, ctrl.right_center() - vec2(60.0, 0.0), Align2::RIGHT_CENTER, "eq-hazir", &s.preset, Some(Icon::Sliders));
            crate::ui::kit::menu::animated(egui::Popup::menu(&resp), &resp, |ui| {
                ui.set_min_width(240.0);
                for (name, gains) in crate::dsp::PRESETS {
                    if menu::item(ui, if s.preset == name { Icon::Check } else { Icon::Equalizer }, name).clicked() {
                        app.set_sound(crate::dsp::Settings { eq: true, gains, preset: name.into(), ..s.clone() });
                        ui.close();
                    }
                }
            });
        });
        // Eğri + bantlar.
        let r = kit::space(ui, vec2(w, 250.0));
        ui.painter().rect_filled(r, 0.0, ds::SURFACE);
        ui.painter().line_segment([r.left_top() + vec2(18.0, 0.0), r.right_top() - vec2(18.0, 0.0)], egui::Stroke::new(1.0, ds::DIVIDER));
        let plot = Rect::from_min_max(pos2(r.left() + 100.0, r.top() + 22.0), pos2(r.right() - 28.0, r.bottom() - 40.0));
        let on = s.eq;
        let accent = if on { ds::GREEN } else { ds::TEXT3 };
        let y_of = |db: f32| egui::remap_clamp(db, -crate::dsp::MAX_DB..=crate::dsp::MAX_DB, plot.bottom()..=plot.top());
        for db in [-12.0f32, -6.0, 0.0, 6.0, 12.0] {
            let y = y_of(db);
            ui.painter().line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], egui::Stroke::new(1.0, if db == 0.0 { ds::BORDER } else { ds::DIVIDER }));
            kit::text(ui, pos2(plot.left() - 12.0, y), Align2::RIGHT_CENTER, &format!("{db:+.0}"), ds::tiny(), ds::TEXT3, 40.0);
        }
        // Frekans yanıtı (log ölçek): dolgu + çizgi.
        let curve = crate::dsp::response(&s, 160, 44_100.0);
        let x_of = |f: f32| plot.left() + plot.width() * ((f / 20.0).ln() / (20_000.0f32 / 20.0).ln()).clamp(0.0, 1.0);
        let pts: Vec<egui::Pos2> = curve.iter().map(|(f, db)| pos2(x_of(*f), y_of(*db))).collect();
        let zero = y_of(0.0);
        let mut mesh = egui::Mesh::default();
        for p in &pts {
            mesh.colored_vertex(*p, kit::with_alpha(accent, 60));
            mesh.colored_vertex(pos2(p.x, zero), kit::with_alpha(accent, 8));
        }
        for k in 0..pts.len().saturating_sub(1) as u32 {
            let i = k * 2;
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i + 1, i + 3, i + 2);
        }
        ui.painter().add(egui::Shape::mesh(mesh));
        ui.painter().add(egui::Shape::line(pts, egui::Stroke::new(2.0, accent)));
        // Bant kaydırıcıları (frekansın üstünde).
        let mut gains = s.gains;
        let mut changed = false;
        for (i, f) in crate::dsp::BANDS.iter().enumerate() {
            let x = x_of(*f).clamp(plot.left() + 10.0, plot.right() - 10.0);
            let track = Rect::from_center_size(pos2(x, plot.center().y), vec2(20.0, plot.height()));
            if let Some(v) = vslider(ui, track, ("eq-bant", i), gains[i], y_of, accent) {
                gains[i] = v;
                changed = true;
            }
            let label = if *f >= 1000.0 { format!("{}k", f / 1000.0) } else { format!("{f}") };
            kit::text(ui, pos2(x, plot.bottom() + 20.0), Align2::CENTER_CENTER, &label, ds::tiny(), ds::TEXT2, 40.0);
        }
        // Ön kazanç: solda ayrı çubuk.
        let pre = Rect::from_center_size(pos2(r.left() + 36.0, plot.center().y), vec2(20.0, plot.height()));
        let mut preamp = s.preamp;
        if let Some(v) = vslider(ui, pre, "eq-on-kazanc", preamp, y_of, ds::TEXT2) {
            preamp = v;
            changed = true;
        }
        kit::text(ui, pos2(pre.center().x, plot.bottom() + 20.0), Align2::CENTER_CENTER, "Ön", ds::tiny(), ds::TEXT2, 40.0);
        if changed {
            self.set_sound(crate::dsp::Settings { eq: true, gains, preamp, preset: "Özel".into(), ..s.clone() });
        }
        let s = self.sound.clone();
        row(self, ui, w, Pos::Middle, 64.0, "Sıfırla", "Bütün bantlar ve ön kazanç 0 dB.", |app, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "eq-sifirla", "Sıfırla", Some(Icon::Refresh));
            if resp.clicked() {
                app.set_sound(crate::dsp::Settings { gains: [0.0; 10], preamp: 0.0, preset: "Düz".into(), ..s.clone() });
            }
        });
        let s = self.sound.clone();
        row(self, ui, w, Pos::Middle, 76.0, "Denge", "Sol ve sağ kanal arasındaki ses dağılımı.", |app, ui, ctrl| {
            let label = if s.balance.abs() < 0.02 { "Orta".to_string() } else if s.balance < 0.0 { format!("Sol %{}", (-s.balance * 100.0).round()) } else { format!("Sağ %{}", (s.balance * 100.0).round()) };
            kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, &label, ds::title_bold(), ds::TEXT, 80.0);
            let bar = Rect::from_min_max(pos2(ctrl.left() + 40.0, ctrl.center().y - 8.0), pos2(ctrl.right() - 90.0, ctrl.center().y + 8.0));
            ui.painter().line_segment([pos2(bar.center().x, bar.top() - 4.0), pos2(bar.center().x, bar.bottom() + 4.0)], egui::Stroke::new(1.0, ds::TEXT3));
            if let Some(f) = slider::plain(ui, bar, "ayar-denge", "Denge", (s.balance + 1.0) / 2.0, 0.05) {
                let mut b = f * 2.0 - 1.0;
                if b.abs() < 0.04 {
                    b = 0.0; // ortaya yapışır
                }
                app.set_sound(crate::dsp::Settings { balance: b, ..s.clone() });
            }
        });
        let s = self.sound.clone();
        row(self, ui, w, Pos::Middle, 76.0, "Mono ses", "İki kanal tek kanalda birleşir (tek kulaklıkla dinlerken).", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Mono ses", s.mono) {
                app.set_sound(crate::dsp::Settings { mono: !s.mono, ..s.clone() });
            }
        });
        let s = self.sound.clone();
        row(self, ui, w, Pos::Last, 76.0, "Ses sınırlayıcı", "Yükseltilmiş bantlarda cızırtıyı önler; tepeleri yumuşakça bastırır.", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Ses sınırlayıcı", s.limiter) {
                app.set_sound(crate::dsp::Settings { limiter: !s.limiter, ..s.clone() });
            }
        });
    }

    /// Öneriler: günlük karışımlar ve "bunu önerme" dediklerin.
    fn settings_recs(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, "Öneriler");
        let (hidden, mixes, loading) = {
            let st = self.engine.state.lock().unwrap();
            (st.hidden.len(), st.mixes.len(), st.mixes_loading)
        };
        let desc = if loading { "Hazırlanıyor…".to_string() } else { format!("Bugün {mixes} karışım hazır. Kütüphanendeki sanatçı kümelerinden, her gün yenilenir.") };
        row(self, ui, w, Pos::First, 76.0, "Günlük karışımlar", &desc, |app, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-karisim", "Şimdi yenile", Some(Icon::Refresh));
            if resp.clicked() && !loading {
                app.engine.send(Cmd::BuildMixes(true));
            }
        });
        row(self, ui, w, Pos::Last, 76.0, "Önerilmeyen parçalar", &format!("“Bunu önerme” dediğin {hidden} parça radyo, karışım ve önerilerde çıkmaz."), |app, ui, ctrl| {
            if hidden > 0 {
                let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-gizli", "Listeyi temizle", Some(Icon::Trash));
                if resp.clicked() {
                    app.engine.state.lock().unwrap().hidden.clear();
                    let _ = app.engine.db.set("gizli_oneriler", "[]");
                    app.engine.notify(crate::engine::ToastKind::Success, "Önerilmeyenler listesi temizlendi");
                }
            }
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
                Conn::LoggedOut => ("Giriş yapılmadı", ds::TEXT3),
            };
            let desc = match (&conn, &user) {
                (Conn::Failed(e), _) => e.lines().next().unwrap_or("").to_string(),
                (Conn::LoggedOut, _) if src == Source::Spotify => "Spotify Premium hesabınla tarayıcıda giriş yap.".to_string(),
                (Conn::LoggedOut, _) => "Tarayıcıdaki SoundCloud oturumunla bağla.".to_string(),
                (_, Some((name, _))) => format!("{name} olarak bağlı"),
                (Conn::Connecting, _) => "Bağlanıyor…".to_string(),
                _ => String::new(),
            };
            // Duruma göre tek eylem: giriş yap / bağla, yeniden bağlan ya da çıkış yap.
            let action = match (&conn, src) {
                (Conn::Ready, _) => Some(("Çıkış yap", Icon::Logout)),
                (Conn::Connecting, _) => None,
                (Conn::LoggedOut, Source::Spotify) => Some(("Giriş yap", Icon::SpotifyLogo)),
                (Conn::LoggedOut | Conn::Failed(_), Source::SoundCloud) => Some(("Bağla", Icon::SoundCloudLogo)),
                (Conn::Failed(_), Source::Spotify) => Some(("Yeniden bağlan", Icon::Refresh)),
            };
            let img = user.and_then(|(_, i)| i);
            row(self, ui, w, pos_of(i, 3), 76.0, service, &desc, |app, ui, ctrl| {
                // Sağdan: eylem, durum, avatar.
                let mut lx = ctrl.right();
                if let Some((text, icon)) = action {
                    let (pr, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, ("hesap", service), text, Some(icon));
                    lx = pr.left() - ds::S4;
                    if resp.clicked() {
                        match (&conn, src) {
                            (Conn::Ready, _) => {
                                let body = format!("Bu bilgisayarda {service} oturumu kapanır; {service} beğenileri ve playlist'leri buradan kalkar. Soundify playlist'lerin ve geçmişin kalır.");
                                app.dialog = Some(Dialog::confirm(format!("{service} hesabından çıkılsın mı?"), body, "Çıkış yap", Confirmed::Logout(src)));
                            }
                            (_, Source::SoundCloud) => app.setup = Some(crate::ui::pages::setup::Setup::only(crate::ui::pages::setup::Step::SoundCloud)),
                            (Conn::LoggedOut, Source::Spotify) => app.engine.send(Cmd::Login(Source::Spotify)),
                            _ => app.engine.send(Cmd::Reconnect(src)),
                        }
                    }
                }
                let g = kit::galley(ui, label, ds::body(), ds::TEXT2, 160.0);
                kit::text(ui, pos2(lx, ctrl.center().y), Align2::RIGHT_CENTER, label, ds::body(), ds::TEXT2, 160.0);
                ui.painter().circle_filled(pos2(lx - g.size().x - 10.0, ctrl.center().y), 4.5, dot);
                let c = pos2(lx - g.size().x - 40.0, ctrl.center().y);
                app.person_avatar(ui, img.as_deref(), c, 16.0);
            });
        }
        row(self, ui, w, Pos::Last, 76.0, "Kurulum", "Hoş geldin ekranı: hesapları adım adım bağla (yeni bilgisayarda ilk açılışta kendiliğinden gelir).", |app, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-kurulum", "Kurulumu aç", Some(Icon::Sparkle));
            if resp.clicked() {
                app.setup = Some(crate::ui::pages::setup::Setup::new());
            }
        });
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
        if let Some(a) = &self.audio {
            let playing_on = a.device.clone().or_else(|| a.device_list().0);
            let icon = playing_on.as_deref().map_or(Icon::Speaker, crate::audio::device_icon);
            let cur = match (&a.preferred, &playing_on) {
                (None, Some(d)) => format!("Sistemle aynı · {d}"),
                (None, None) => "Sistemle aynı".into(),
                (Some(p), _) => p.clone(),
            };
            let desc = "Kulaklık, Bluetooth ya da AirPlay hoparlör bağlanınca ses kendiliğinden geçer. Spotify Connect cihazları da burada.";
            row(self, ui, w, Pos::Middle, 76.0, "Ses çıkışı", desc, |app, ui, ctrl| {
                let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-aygit", &cur, Some(icon));
                crate::ui::kit::menu::animated(egui::Popup::menu(&resp), &resp, |ui| app.device_menu(ui));
            });
        }
        // Spotify Connect: telefonda "Soundify" cihazı ve Soundify'da çalanın orada görünmesi.
        let (connect_on, publish_on, connect) = {
            let kv = |k: &str| self.engine.db.get(k).ok().flatten();
            let st = self.engine.state.lock().unwrap();
            (kv("spotify_connect").as_deref() != Some("0"), kv("connect_yayin").as_deref() != Some("0"), st.connect.clone())
        };
        let desc = match (&connect.error, connect.ready, connect_on) {
            (_, _, false) => "Kapalı: telefondaki Spotify Soundify'ı görmez.".to_string(),
            (_, true, _) => format!("Telefondaki Spotify'da “Soundify” olarak görünüyor · hesapta {} cihaz daha var.", connect.devices.len()),
            (Some(e), _, _) => format!("Kaydedilemedi: {e}"),
            _ => "Spotify bağlanınca kaydedilir.".to_string(),
        };
        row(self, ui, w, Pos::Middle, 76.0, "Spotify Connect cihazı", &desc, |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Spotify Connect cihazı", connect_on) {
                app.engine.send(Cmd::SetConnect(!connect_on));
            }
        });
        if connect_on {
            row(self, ui, w, Pos::Middle, 76.0, "Çalanı telefonda göster", "Spotify listeleri Connect üzerinden çalar: telefondaki Spotify çalanı görür ve yönetir. Geçiş (crossfade) bu kipte uygulanmaz.", |app, ui, ctrl| {
                if button::toggle(ui, ctrl, "Çalanı telefonda göster", publish_on) {
                    app.engine.send(Cmd::SetConnectPublish(!publish_on));
                }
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
            crate::ui::kit::menu::animated(egui::Popup::menu(&resp), &resp, |ui| {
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
        row(self, ui, w, Pos::Middle, 76.0, "Ses seviyesini dengele", "Parçalar arasındaki ses farkını eşitler (Spotify). Yeniden bağlanınca uygulanır.", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Ses seviyesini dengele", normalize) {
                app.engine.send(Cmd::SetNormalize(!normalize));
            }
        });
        row(self, ui, w, Pos::Middle, 88.0, "Kayıpsiz (FLAC)", "Spotify kayıpsız sesi yalnız kendi uygulamalarına, kopya korumalı (DRM) veriyor; bağımsız istemciler açamıyor. Spotify'da en yüksek kalite 320 kbps.", |_, ui, ctrl| {
            kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "Kullanılamıyor", ds::body(), ds::TEXT3, 160.0);
        });
        row(self, ui, w, Pos::Last, 76.0, "SoundCloud akış kalitesi", "Hesabın Go+ ise 256 kbps AAC, değilse 160 kbps; en iyisi kendiliğinden seçilir.", |_, ui, ctrl| {
            kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "Otomatik (en yüksek)", ds::body(), ds::TEXT2, 200.0);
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
        let live = self.engine.db.get("canli_zemin").ok().flatten().as_deref() != Some("0");
        row(self, ui, w, Pos::Middle, 76.0, "Canlı zemin", "Büyük oynatıcıda kapağın renkleri yavaşça dolaşır (yalnız o sayfa açıkken).", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Canlı zemin", live) {
                let _ = app.engine.db.set("canli_zemin", if live { "0" } else { "1" });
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
        // macOS sembolleriyle yazılır; diğer sistemlerde `kit::keys` Ctrl/Alt/Shift'e çevirir.
        let c = "⌘";
        let rows = [
            ("Çal / duraklat", "Boşluk".to_string()),
            ("Sonraki / önceki parça", format!("⌃{c}→  /  ⌃{c}←")),
            ("5 sn ileri / geri sar", "⇧ →  /  ⇧ ←".to_string()),
            ("Sesi aç / kıs", format!("{c} ↑  /  {c} ↓")),
            ("Sessize al", "M".to_string()),
            ("Karıştır / tekrarla", format!("{c} S  /  {c} R")),
            ("Beğen", format!("{c} L")),
            ("Ara", format!("{c} K")),
            ("Yeni playlist / kuyruğu kaydet", format!("{c} N  /  ⇧{c} S")),
            ("Ana sayfa / göz at / kütüphane", format!("{c} 1  /  {c} 2  /  {c} 3")),
            ("Kuyruk / büyük oynatıcı / sözler", format!("⌥{c} Q  /  ⌥{c} N  /  ⌥{c} L")),
            ("Benzer parçaları çal / ekolayzer", format!("⌥{c} R  /  ⌥{c} E")),
            ("İstatistikler", format!("⇧{c} I")),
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
            let keys = kit::keys(&keys).into_owned();
            row(self, ui, w, pos_of(i, n), 46.0, what, "", |_, ui, ctrl| {
                let g = kit::galley(ui, &keys, ds::time(), ds::TEXT, 300.0);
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
