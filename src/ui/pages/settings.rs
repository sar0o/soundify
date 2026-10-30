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

/// Kategoriler (soldaki liste): (kimlik, ad, simge).
pub(crate) const SECTIONS: [(&str, &str, Icon); 11] = [
    ("hesaplar", "Hesaplar", Icon::User),
    ("calma", "Çalma", Icon::Play),
    ("esitleyici", "Ekolayzer", Icon::Equalizer),
    ("kalite", "Ses kalitesi", Icon::Waveform),
    ("arayuz", "Görünüm", Icon::Palette),
    ("performans", "Performans", Icon::Cpu),
    ("oneriler", "Öneriler", Icon::Sparkle),
    ("gizlilik", "Gizlilik", Icon::Lock),
    ("depolama", "Depolama", Icon::Folder),
    ("kisayollar", "Kısayollar", Icon::Keyboard),
    ("hakkinda", "Hakkında", Icon::Info),
];

thread_local! {
    /// Ayarlarda arama: sorgu ve henüz çizilmemiş grup başlığı. Arama sürerken bütün
    /// kategoriler çizilir; satırlar başlık/açıklamaya göre süzülür, grubun başlığı ilk eşleşen
    /// satırla birlikte çıkar.
    static FILTER: std::cell::RefCell<(String, Option<String>, usize)> = const { std::cell::RefCell::new((String::new(), None, 0)) };
}

/// Dikey bant kaydırıcısı: değer (dB) çubuğun yüksekliğinde; sürükle, çift tıkla sıfırla,
/// tekerlekle ±0.5 dB. Değişen değeri döner.
fn vslider(ui: &egui::Ui, track: Rect, id: impl egui::AsIdSalt, db: f32, y_of: impl Fn(f32) -> f32, accent: egui::Color32) -> Option<f32> {
    let resp = ui.interact(track.expand2(vec2(6.0, 8.0)), ui.make_persistent_id(("dikey", id)), egui::Sense::click_and_drag());
    kit::label(&resp, egui::Role::Slider, &format!("{db:+.1} dB"));
    let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.dragged(), ds::FAST);
    let x = track.center().x;
    let zero = y_of(0.0);
    let y = y_of(db);
    ui.painter().line_segment([pos2(x, track.top()), pos2(x, track.bottom())], egui::Stroke::new(3.0, ds::track()));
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
        if let Some(a) = self.settings_anchor.take() {
            self.settings_cat = a;
            self.settings_query.clear();
        }
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, egui::Sense::hover());
        let wide = area.width() >= 860.0;
        let side_w: f32 = if wide { 232.0 } else { 0.0 };
        // ---- sol: başlık, arama, kategoriler ----
        let side = Rect::from_min_size(area.min, vec2(if wide { side_w } else { area.width() }, area.height()));
        let mut y = side.top() + ds::S2;
        kit::text(ui, pos2(side.left(), y + 18.0), Align2::LEFT_CENTER, "Ayarlar", ds::h1(), ds::text(), side.width());
        y += 52.0;
        let search = Rect::from_min_size(pos2(side.left(), y), vec2(if wide { side_w - ds::S4 } else { area.width().min(420.0) }, 38.0));
        ui.painter().rect_filled(search, ds::R_S, ds::item());
        icons::paint_at(ui.painter(), pos2(search.left() + 18.0, search.center().y), 15.0, Icon::Search, ds::text2());
        let edit = egui::TextEdit::singleline(&mut self.settings_query).frame(egui::Frame::NONE).font(ds::body()).align(Align2::LEFT_CENTER).hint_text(egui::RichText::new("Ayarlarda ara").color(ds::text3()));
        let r = kit::put(ui, "ayar-ara", Rect::from_min_max(pos2(search.left() + 34.0, search.top()), pos2(search.right() - 8.0, search.bottom())), edit);
        kit::label(&r, egui::Role::TextInput, "Ayarlarda ara");
        if r.has_focus() {
            ui.painter().rect_stroke(search, ds::R_S, egui::Stroke::new(1.0, ds::text3()), egui::StrokeKind::Inside);
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.settings_query.clear();
            }
        }
        y = search.bottom() + ds::S3;
        let query = self.settings_query.trim().to_lowercase();
        let cat_h = 40.0;
        if wide {
            for (id, label, icon) in SECTIONS {
                let row = Rect::from_min_size(pos2(side.left() - ds::S2, y), vec2(side_w - ds::S2, cat_h));
                let on = query.is_empty() && self.settings_cat == id;
                let resp = kit::click(ui, row, ("ayar-kategori", id), label);
                let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
                if on || hv > 0.0 {
                    ui.painter().rect_filled(row, ds::R_S, if on { ds::active() } else { kit::with_alpha(ds::active(), (170.0 * hv) as u8) });
                }
                let ib = Rect::from_center_size(pos2(row.left() + 24.0, row.center().y), vec2(28.0, 28.0));
                ui.painter().rect_filled(ib, 8.0, if on { ds::green() } else { ds::well() });
                icons::paint_at(ui.painter(), ib.center(), 16.0, icon, if on { ds::on_accent() } else { ds::icon_color() });
                kit::text(ui, pos2(row.left() + 48.0, row.center().y), Align2::LEFT_CENTER, label, if on { ds::title_bold() } else { ds::title() }, ds::text(), row.width() - 56.0);
                if resp.clicked() {
                    self.settings_cat = id;
                    self.settings_query.clear();
                }
                y += cat_h + 2.0;
            }
        }
        // ---- sağ: seçili kategori (ya da arama sonuçları) ----
        let content = if wide {
            Rect::from_min_max(pos2(area.left() + side_w + ds::S4, area.top()), area.max)
        } else {
            // Dar pencerede kategoriler aramanın altında yatay çipler (sarar).
            let mut x = area.left();
            for (id, label, _) in SECTIONS {
                let g = kit::galley(ui, label, ds::body(), ds::text(), 200.0);
                if x + g.size().x + 28.0 > area.right() {
                    x = area.left();
                    y += 40.0;
                }
                let (r, clicked) = button::chip(ui, pos2(x, y), ("ayar-bolum", id), label, query.is_empty() && self.settings_cat == id);
                if clicked {
                    self.settings_cat = id;
                    self.settings_query.clear();
                }
                x = r.right() + ds::S2;
            }
            Rect::from_min_max(pos2(area.left(), y + 44.0), area.max)
        };
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("ayar-icerik").max_rect(content).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(content.intersect(ui.clip_rect()));
        let cat = self.settings_cat;
        FILTER.with(|f| *f.borrow_mut() = (query.clone(), None, 0));
        scroll(&mut child, ("ayarlar", cat, query.is_empty()), |ui| {
            let w = ui.available_width().min(W_MAX);
            let all = !query.is_empty();
            let show = |id: &str| all || cat == id;
            if show("hesaplar") {
                self.settings_accounts(ui, w);
            }
            if show("calma") {
                self.settings_playback(ui, w);
            }
            if show("esitleyici") {
                self.settings_eq(ui, w);
            }
            if show("kalite") {
                self.settings_quality(ui, w);
            }
            if show("arayuz") {
                self.settings_interface(ui, w);
            }
            if show("performans") {
                self.settings_performance(ui, w);
            }
            if show("oneriler") {
                self.settings_recs(ui, w);
            }
            if show("gizlilik") {
                self.settings_privacy(ui, w);
            }
            if show("depolama") {
                self.settings_storage(ui, w);
            }
            if show("kisayollar") {
                self.settings_shortcuts(ui, w);
            }
            if show("hakkinda") {
                self.settings_about(ui, w);
            }
            if all && FILTER.with(|f| f.borrow().2) == 0 {
                ui.add_space(ds::S8);
                let r = kit::space(ui, vec2(w, 40.0));
                kit::text(ui, r.left_center(), Align2::LEFT_CENTER, &format!("“{}” ile eşleşen ayar yok", self.settings_query.trim()), ds::body(), ds::text2(), w);
            }
        });
        FILTER.with(|f| *f.borrow_mut() = (String::new(), None, 0));
    }

    /// Performans: bellek profili ve şu anki kullanım.
    fn settings_performance(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, "Performans");
        let cur = self.mem;
        row(self, ui, w, Pos::First, 84.0, "Bellek profili", "Hafif: oyun oynarken arkada ~100 MB · Dengeli: ~250 MB · Tam: bütün efektler", |app, ui, ctrl| {
            let mut x = ctrl.right();
            for p in crate::ui::mem::MemProfile::ALL.iter().rev() {
                let gw = kit::galley(ui, p.label(), ds::body(), ds::text(), 120.0).size().x + 28.0;
                x -= gw;
                if button::chip(ui, pos2(x, ctrl.center().y - 16.0), ("bellek", p.key()), p.label(), cur == *p).1 {
                    let ctx = ui.ctx().clone();
                    app.set_mem_profile(&ctx, *p);
                }
                x -= ds::S2;
            }
        });
        let used = crate::memory_footprint().map(|b| b >> 20);
        let desc = match used {
            Some(mb) => format!("Şu an {mb} MB · hedef {} MB", cur.budget_mb()),
            None => "Bu sistemde ölçülemiyor".to_string(),
        };
        row(self, ui, w, Pos::Last, 76.0, "Bellek kullanımı", &desc, |app, ui, ctrl| {
            let (_, b) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "bellek-bosalt", "Şimdi boşalt", Some(Icon::Broom));
            if b.clicked() {
                let ctx = ui.ctx().clone();
                app.trim_memory(&ctx);
                app.engine.notify(crate::engine::ToastKind::Success, "Önbellekler boşaltıldı");
            }
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(2));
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
        row(self, ui, w, Pos::First, 76.0, "Ekolayzer", "", |app, ui, ctrl| {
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
        ui.painter().rect_filled(r, 0.0, ds::surface());
        ui.painter().line_segment([r.left_top() + vec2(18.0, 0.0), r.right_top() - vec2(18.0, 0.0)], egui::Stroke::new(1.0, ds::divider()));
        let plot = Rect::from_min_max(pos2(r.left() + 100.0, r.top() + 22.0), pos2(r.right() - 28.0, r.bottom() - 40.0));
        let on = s.eq;
        let accent = if on { ds::green() } else { ds::text3() };
        let y_of = |db: f32| egui::remap_clamp(db, -crate::dsp::MAX_DB..=crate::dsp::MAX_DB, plot.bottom()..=plot.top());
        for db in [-12.0f32, -6.0, 0.0, 6.0, 12.0] {
            let y = y_of(db);
            ui.painter().line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], egui::Stroke::new(1.0, if db == 0.0 { ds::border() } else { ds::divider() }));
            kit::text(ui, pos2(plot.left() - 12.0, y), Align2::RIGHT_CENTER, &format!("{db:+.0}"), ds::tiny(), ds::text3(), 40.0);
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
            kit::text(ui, pos2(x, plot.bottom() + 20.0), Align2::CENTER_CENTER, &label, ds::tiny(), ds::text2(), 40.0);
        }
        // Ön kazanç: solda ayrı çubuk.
        let pre = Rect::from_center_size(pos2(r.left() + 36.0, plot.center().y), vec2(20.0, plot.height()));
        let mut preamp = s.preamp;
        if let Some(v) = vslider(ui, pre, "eq-on-kazanc", preamp, y_of, ds::text2()) {
            preamp = v;
            changed = true;
        }
        kit::text(ui, pos2(pre.center().x, plot.bottom() + 20.0), Align2::CENTER_CENTER, "Ön", ds::tiny(), ds::text2(), 40.0);
        if changed {
            self.set_sound(crate::dsp::Settings { eq: true, gains, preamp, preset: "Özel".into(), ..s.clone() });
        }
        let s = self.sound.clone();
        row(self, ui, w, Pos::Middle, 64.0, "Sıfırla", "", |app, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "eq-sifirla", "Sıfırla", Some(Icon::Refresh));
            if resp.clicked() {
                app.set_sound(crate::dsp::Settings { gains: [0.0; 10], preamp: 0.0, preset: "Düz".into(), ..s.clone() });
            }
        });
        let s = self.sound.clone();
        row(self, ui, w, Pos::Middle, 76.0, "Denge", "", |app, ui, ctrl| {
            let label = if s.balance.abs() < 0.02 { "Orta".to_string() } else if s.balance < 0.0 { format!("Sol %{}", (-s.balance * 100.0).round()) } else { format!("Sağ %{}", (s.balance * 100.0).round()) };
            kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, &label, ds::title_bold(), ds::text(), 80.0);
            let bar = Rect::from_min_max(pos2(ctrl.left() + 40.0, ctrl.center().y - 8.0), pos2(ctrl.right() - 90.0, ctrl.center().y + 8.0));
            ui.painter().line_segment([pos2(bar.center().x, bar.top() - 4.0), pos2(bar.center().x, bar.bottom() + 4.0)], egui::Stroke::new(1.0, ds::text3()));
            if let Some(f) = slider::plain(ui, bar, "ayar-denge", "Denge", (s.balance + 1.0) / 2.0, 0.05) {
                let mut b = f * 2.0 - 1.0;
                if b.abs() < 0.04 {
                    b = 0.0; // ortaya yapışır
                }
                app.set_sound(crate::dsp::Settings { balance: b, ..s.clone() });
            }
        });
        let s = self.sound.clone();
        row(self, ui, w, Pos::Middle, 76.0, "Mono ses", "Tek kulaklıkla dinlerken", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Mono ses", s.mono) {
                app.set_sound(crate::dsp::Settings { mono: !s.mono, ..s.clone() });
            }
        });
        let s = self.sound.clone();
        row(self, ui, w, Pos::Last, 76.0, "Ses sınırlayıcı", "Yükseltilmiş bantlarda bozulmayı önler", |app, ui, ctrl| {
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
                Conn::Ready => ("Bağlı", ds::green()),
                Conn::Connecting => ("Bağlanıyor…", ds::warn()),
                Conn::Failed(_) => ("Bağlanamadı", ds::danger()),
                Conn::LoggedOut => ("Giriş yapılmadı", ds::text3()),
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
                let g = kit::galley(ui, label, ds::body(), ds::text2(), 160.0);
                kit::text(ui, pos2(lx, ctrl.center().y), Align2::RIGHT_CENTER, label, ds::body(), ds::text2(), 160.0);
                ui.painter().circle_filled(pos2(lx - g.size().x - 10.0, ctrl.center().y), 4.5, dot);
                let c = pos2(lx - g.size().x - 40.0, ctrl.center().y);
                app.person_avatar(ui, img.as_deref(), c, 16.0);
            });
        }
        row(self, ui, w, Pos::Last, 76.0, "Kurulum", "Hesapları adım adım bağla", |app, ui, ctrl| {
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
        row(self, ui, w, Pos::First, 76.0, "Geçiş (crossfade)", "", |app, ui, ctrl| {
            let label = if crossfade == 0 { "Kapalı".to_string() } else { format!("{crossfade} sn") };
            kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, &label, ds::title_bold(), ds::text(), 60.0);
            let s = Rect::from_min_max(pos2(ctrl.left() + 40.0, ctrl.center().y - 8.0), pos2(ctrl.right() - 70.0, ctrl.center().y + 8.0));
            if let Some(f) = slider::plain(ui, s, "ayar-gecis", "Geçiş süresi", crossfade as f32 / 12.0, 1.0 / 12.0) {
                let v = (f * 12.0).round() as u32;
                if v != crossfade {
                    app.engine.send(Cmd::SetCrossfade(v));
                }
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, "Otomatik oynatma", "Liste bitince benzer parçalarla sürer", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Otomatik oynatma", autoplay) {
                app.engine.send(Cmd::SetAutoplay(!autoplay));
            }
        });
        row(self, ui, w, Pos::Middle, 64.0, "Ses seviyesi", "", |app, ui, ctrl| {
            kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, &format!("%{}", (volume * 100.0).round()), ds::title_bold(), ds::text(), 60.0);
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
            row(self, ui, w, Pos::Middle, 76.0, "Çalanı telefonda göster", "Spotify listeleri Connect üzerinden çalar", |app, ui, ctrl| {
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
        row(self, ui, w, Pos::First, 76.0, "Spotify akış kalitesi", "Yeniden bağlanınca uygulanır", |app, ui, ctrl| {
            let mut x = ctrl.right();
            for (q, label) in [(2u8, "320 kbps"), (1, "160"), (0, "96")] {
                let gw = kit::galley(ui, label, ds::body(), ds::text(), 120.0).size().x + 28.0;
                x -= gw;
                let (_, clicked) = button::chip(ui, pos2(x, ctrl.center().y - 16.0), ("kalite", q), label, quality == q);
                if clicked && q != quality {
                    app.engine.send(Cmd::SetQuality(q));
                }
                x -= ds::S2;
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, "Ses seviyesini dengele", "Parçalar arası ses farkını eşitler", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Ses seviyesini dengele", normalize) {
                app.engine.send(Cmd::SetNormalize(!normalize));
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, "Kayıpsız (FLAC)", "Spotify kayıpsız sesi yalnız kendi uygulamasına veriyor", |_, ui, ctrl| {
            kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "Kullanılamıyor", ds::body(), ds::text3(), 160.0);
        });
        row(self, ui, w, Pos::Last, 76.0, "SoundCloud akış kalitesi", "Go+ hesapta 256 kbps", |_, ui, ctrl| {
            kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "Otomatik (en yüksek)", ds::body(), ds::text2(), 200.0);
        });
    }

    fn settings_interface(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, "Arayüz");
        let (reduce, panel, rail, bg) = (self.reduce_motion, self.show_activity, self.rail, self.close_to_background);
        let zoom = ui.ctx().zoom_factor();
        // Dil: sistemle aynı + bütün diller (yeni dil klasörü eklenince burada kendiliğinden çıkar).
        let lang = self.lang_pref.clone();
        let mut options: Vec<(String, String)> = vec![("sistem".into(), "Sistem".into())];
        options.extend(crate::i18n::langs().into_iter().map(|(c, n)| (c.to_string(), n.to_string())));
        row(self, ui, w, Pos::First, 76.0, "Dil", "", |app, ui, ctrl| {
            let mut x = ctrl.right();
            for (code, name) in options.iter().rev() {
                let gw = kit::galley(ui, name, ds::body(), ds::text(), 120.0).size().x + 28.0;
                x -= gw;
                if button::chip(ui, pos2(x, ctrl.center().y - 16.0), ("dil", code.as_str()), name, lang == *code).1 {
                    app.set_lang_pref(code);
                }
                x -= ds::S2;
            }
        });
        let pref = self.theme_pref;
        row(self, ui, w, Pos::Middle, 76.0, "Tema", "", |app, ui, ctrl| {
            let mut x = ctrl.right();
            for p in crate::ui::ThemePref::ALL.iter().rev() {
                let gw = kit::galley(ui, p.label(), ds::body(), ds::text(), 120.0).size().x + 28.0;
                x -= gw;
                let (_, clicked) = button::chip(ui, pos2(x, ctrl.center().y - 16.0), ("tema", p.label()), p.label(), pref == *p);
                if clicked {
                    let ctx = ui.ctx().clone();
                    app.set_theme_pref(&ctx, *p);
                }
                x -= ds::S2;
            }
        });
        let (glass, pill) = (self.player_glass, self.volume_pill);
        row(self, ui, w, Pos::Middle, 76.0, "Oynatıcı çubuğu", "", |app, ui, ctrl| {
            let mut x = ctrl.right();
            for (on, label) in [(false, "Düz"), (true, "Mat cam")].iter().rev() {
                let gw = kit::galley(ui, label, ds::body(), ds::text(), 120.0).size().x + 28.0;
                x -= gw;
                if button::chip(ui, pos2(x, ctrl.center().y - 16.0), ("cubuk", *label), label, glass == *on).1 {
                    app.set_player_glass(*on);
                }
                x -= ds::S2;
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, "Ses ayarı", "", |app, ui, ctrl| {
            let mut x = ctrl.right();
            for (on, label) in [(false, "İnce çubuk"), (true, "Büyük hap")].iter().rev() {
                let gw = kit::galley(ui, label, ds::body(), ds::text(), 120.0).size().x + 28.0;
                x -= gw;
                if button::chip(ui, pos2(x, ctrl.center().y - 16.0), ("ses-stili", *label), label, pill == *on).1 {
                    app.volume_pill = *on;
                    let _ = app.engine.db.set("ses_stili", if *on { "hap" } else { "ince" });
                }
                x -= ds::S2;
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, "Arayüz ölçeği", &kit::keys("⌘+ / ⌘−"), |app, ui, ctrl| {
            let mut x = ctrl.right();
            for z in ZOOMS.iter().rev() {
                let label = format!("%{}", (z * 100.0).round());
                let gw = kit::galley(ui, &label, ds::body(), ds::text(), 120.0).size().x + 28.0;
                x -= gw;
                let (_, clicked) = button::chip(ui, pos2(x, ctrl.center().y - 16.0), ("olcek", (z * 100.0) as u32), &label, (zoom - z).abs() < 0.01);
                if clicked {
                    let ctx = ui.ctx().clone();
                    app.set_zoom(&ctx, *z);
                }
                x -= ds::S2;
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, "Hareketi azalt", "", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Hareketi azalt", reduce) {
                let ctx = ui.ctx().clone();
                app.set_reduce_motion(&ctx, !reduce);
            }
        });
        let live = self.engine.db.get("canli_zemin").ok().flatten().as_deref() != Some("0");
        row(self, ui, w, Pos::Middle, 76.0, "Canlı zemin", "Büyük oynatıcıda", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Canlı zemin", live) {
                let _ = app.engine.db.set("canli_zemin", if live { "0" } else { "1" });
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, "Etkinlik paneli", &kit::keys("⌘⌥A"), |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Etkinlik paneli", panel) {
                app.set_activity(!panel);
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, "Kenar çubuğunu daralt", &kit::keys("⌘⌥S"), |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Kenar çubuğunu daralt", rail) {
                app.set_rail(!rail);
            }
        });
        row(self, ui, w, Pos::Last, 76.0, "Kapatınca arka planda çal", if cfg!(target_os = "macos") { "Çıkmak için ⌘Q" } else { "Pencere küçülür, müzik sürer" }, |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Kapatınca arka planda çal", bg) {
                app.close_to_background = !bg;
                let _ = app.engine.db.set("kapatinca", if app.close_to_background { "arka" } else { "cik" });
            }
        });
    }

    fn settings_privacy(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, "Gizlilik");
        let private = self.engine.state.lock().unwrap().private_session;
        row(self, ui, w, Pos::First, 76.0, "Gizli oturum", "Dinlediklerin geçmişe yazılmaz", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Gizli oturum", private) {
                app.engine.send(Cmd::SetPrivate(!private));
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, "Dinleme geçmişi", "Son çalınanlar ve istatistikler silinir", |app, ui, ctrl| {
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
        // Çalınmasın denen sanatçılar: tek tek geri alınır.
        let hidden: Vec<(String, String)> = self.engine.state.lock().unwrap().hidden_artists.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        if !hidden.is_empty() {
            group(ui, "Çalınmayan sanatçılar");
            let n = hidden.len();
            for (i, (key, name)) in hidden.into_iter().enumerate() {
                row(self, ui, w, pos_of(i, n), 60.0, &name, "", |app, ui, ctrl| {
                    let (_, b) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, ("gizli-sanatci", key.as_str()), "Yeniden çal", Some(Icon::Refresh));
                    if b.clicked() {
                        app.engine.send(Cmd::HideArtist(key.clone(), name.clone(), false));
                    }
                });
            }
        }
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
        row(self, ui, w, Pos::First, 76.0, "Kapak önbelleği", &format!("{mb:.1} MB"), |app, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-onbellek", "Temizle", Some(Icon::Broom));
            if resp.clicked() {
                app.dialog = Some(Dialog::confirm("Kapak önbelleği temizlensin mi?", "Kapaklar gerektikçe yeniden indirilir; çalma geçmişin ve playlist'lerin etkilenmez.", "Temizle", Confirmed::ClearCache));
                ui.data_mut(|d| d.remove::<(f64, u64)>(id));
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, "Önbellek sınırı", "", |app, ui, ctrl| {
            let mut x = ctrl.right();
            for l in CACHE_LIMITS.iter().rev() {
                let label = if *l >= 1000 { format!("{} GB", l / 1000) } else { format!("{l} MB") };
                let gw = kit::galley(ui, &label, ds::body(), ds::text(), 120.0).size().x + 28.0;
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
                let g = kit::galley(ui, &keys, ds::time(), ds::text(), 300.0);
                let r = Align2::RIGHT_CENTER.anchor_size(ctrl.right_center(), g.size() + vec2(16.0, 8.0));
                ui.painter().rect_filled(r, 6.0, ds::hover());
                ui.painter().galley_with_override_text_color(r.min + vec2(8.0, 4.0), g, ds::text());
            });
        }
    }

    fn settings_about(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, "Hakkında");
        let ver = format!("Soundify {}", env!("CARGO_PKG_VERSION"));
        row(self, ui, w, Pos::First, 76.0, &ver, "Spotify ve SoundCloud tek istemcide. Inter, Noto Emoji (OFL), Phosphor (MIT).", |_, _, _| {});
        // Güncellemeler: otomatik denetim ve şimdi denetle / güncelle.
        let up = self.engine.state.lock().unwrap().update.clone();
        let auto = self.engine.db.get("guncelleme_denetle").ok().flatten().as_deref() != Some("0");
        row(self, ui, w, Pos::Middle, 76.0, "Güncellemeleri denetle", "Açılışta ve altı saatte bir", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "Güncellemeleri denetle", auto) {
                let _ = app.engine.db.set("guncelleme_denetle", if auto { "0" } else { "1" });
            }
        });
        let (desc, action) = match (&up.available, up.progress, up.checking) {
            (Some(r), Some(p), _) => (format!("Soundify {} indiriliyor… %{:.0}", r.version, p * 100.0), None),
            (Some(r), None, _) => (format!("Soundify {} hazır", r.version), Some("Güncelle")),
            (None, _, true) => ("Denetleniyor…".to_string(), None),
            (None, _, false) if up.checked => ("Güncel".to_string(), Some("Şimdi denetle")),
            (None, _, false) => (String::new(), Some("Şimdi denetle")),
        };
        row(self, ui, w, Pos::Middle, 76.0, "Sürüm", &desc, |app, ui, ctrl| {
            if let Some(a) = action {
                let (_, b) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-guncelle", a, Some(if a == "Güncelle" { Icon::Download } else { Icon::Refresh }));
                if b.clicked() {
                    app.engine.send(if a == "Güncelle" { Cmd::InstallUpdate } else { Cmd::CheckUpdate(true) });
                }
            }
        });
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
            kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, &label, ds::title_bold(), ds::text(), 160.0);
            icons::paint_at(ui.painter(), pos2(ctrl.right() - kit::galley(ui, &label, ds::title_bold(), ds::text(), 160.0).size().x - 18.0, ctrl.center().y), 18.0, Icon::Memory, ds::text2());
        });
    }
}

fn group(ui: &mut egui::Ui, title: &str) {
    // Aramada başlık ilk eşleşen satıra dek bekler.
    if FILTER.with(|f| {
        let mut f = f.borrow_mut();
        if f.0.is_empty() {
            return false;
        }
        f.1 = Some(title.to_string());
        true
    }) {
        return;
    }
    draw_group(ui, title);
}

fn draw_group(ui: &mut egui::Ui, title: &str) {
    ui.add_space(ds::S5);
    let r = kit::space(ui, vec2(ui.available_width(), 30.0));
    kit::text(ui, r.left_center(), Align2::LEFT_CENTER, title, ds::h3(), ds::text(), r.width());
    ui.add_space(ds::S2);
}

/// Tek satır: solda başlık + açıklama, sağda `control`'ün çizdiği denetim (alanı verilir).
#[allow(clippy::too_many_arguments)]
fn row(app: &mut App, ui: &mut egui::Ui, w: f32, pos: Pos, h: f32, title: &str, desc: &str, control: impl FnOnce(&mut App, &mut egui::Ui, Rect)) {
    // Aramada: başlığı ya da açıklaması eşleşmeyen satır çizilmez; eşleşenler tek tek kart.
    let (searching, show, head) = FILTER.with(|f| {
        let mut f = f.borrow_mut();
        if f.0.is_empty() {
            return (false, true, None);
        }
        let hit = title.to_lowercase().contains(&f.0) || desc.to_lowercase().contains(&f.0);
        if hit {
            f.2 += 1;
        }
        (true, hit, if hit { f.1.take() } else { None })
    });
    if !show {
        return;
    }
    if let Some(g) = head {
        draw_group(ui, &g);
    }
    let pos = if searching { Pos::Only } else { pos };
    if searching {
        ui.add_space(ds::S1);
    }
    let r = kit::space(ui, vec2(w, h));
    // Grubun satırları bitişik (tek kart): aradaki boşluk geri alınır.
    if matches!(pos, Pos::First | Pos::Middle) {
        ui.add_space(-ui.spacing().item_spacing.y);
    }
    let k = ds::R_M as u8;
    let cr = match pos {
        Pos::Only => CornerRadius::same(k),
        Pos::First => CornerRadius { nw: k, ne: k, sw: 0, se: 0 },
        Pos::Last => CornerRadius { nw: 0, ne: 0, sw: k, se: k },
        Pos::Middle => CornerRadius::ZERO,
    };
    ui.painter().rect_filled(r, cr, ds::surface());
    if matches!(pos, Pos::Middle | Pos::Last) {
        ui.painter().line_segment([r.left_top() + vec2(18.0, 0.0), r.right_top() - vec2(18.0, 0.0)], egui::Stroke::new(1.0, ds::divider()));
    }
    let ctrl = Rect::from_min_max(pos2(r.right() - (w * 0.46).clamp(240.0, 340.0), r.top()), pos2(r.right() - 18.0, r.bottom()));
    let tw = ctrl.left() - r.left() - 36.0;
    if desc.is_empty() {
        kit::text(ui, pos2(r.left() + 18.0, r.center().y), Align2::LEFT_CENTER, title, ds::title(), ds::text(), tw);
    } else {
        // Başlık + açıklama bloğu satırda dikey ortalanır (açıklama iki satıra taşsa da).
        let dg = kit::galley_wrapped(ui, desc, ds::small(), ds::text2(), tw, 2);
        let block = 20.0 + 3.0 + dg.size().y;
        let top = r.center().y - block / 2.0;
        kit::text(ui, pos2(r.left() + 18.0, top), Align2::LEFT_TOP, title, ds::title(), ds::text(), tw);
        ui.painter().galley_with_override_text_color(pos2(r.left() + 18.0, top + 23.0), dg, ds::text2());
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
