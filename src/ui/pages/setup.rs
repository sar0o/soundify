//! İlk kurulum: hoş geldin → Spotify'a giriş → SoundCloud'u bağla → hazır.
//!
//! Yeni bir bilgisayarda (henüz giriş yapılmamışken) pencerenin tamamını kaplar; Ayarlar'dan
//! tek bir adım olarak (yalnız SoundCloud'u bağla gibi) ya da baştan açılabilir. Spotify'a
//! giriş tarayıcıda Spotify'ın kendi izin sayfasıyla yapılır; SoundCloud resmi giriş
//! sunmadığından tarayıcıdaki oturumun `oauth_token` çerezi yapıştırılır ve doğrulanır.

use eframe::egui::{self, Align2, Color32, Key, Rect, pos2, vec2};

use crate::{
    engine::{Cmd, Conn},
    icons::{self, Icon},
    model::Source,
    ui::{
        App, Route, ds,
        kit::{self, button, states},
    },
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Step {
    Welcome,
    Spotify,
    SoundCloud,
    Done,
}

const STEPS: [Step; 4] = [Step::Welcome, Step::Spotify, Step::SoundCloud, Step::Done];

pub(crate) struct Setup {
    pub step: Step,
    /// Ayarlar'dan tek adım açıldı: bitince (ya da vazgeçince) uygulamaya dönülür.
    pub single: bool,
    /// Yapıştırılan SoundCloud token'ı (ekranda gizli).
    pub token: String,
    /// Adım değiştiği an (içerik yandan kayarak gelir) ve yönü.
    changed_at: f64,
    forward: bool,
    /// Panoya en son bakılan an ve görülen içerik (SoundCloud token'ı kendiliğinden tanınır).
    clip_at: f64,
    clip_seen: String,
    /// Spotify girişinin başladığı an (tarayıcıda bekleme süresi gösterilir).
    login_at: Option<f64>,
}

impl Setup {
    pub fn new() -> Self {
        Self { step: Step::Welcome, single: false, token: String::new(), changed_at: f64::NEG_INFINITY, forward: true, clip_at: f64::NEG_INFINITY, clip_seen: String::new(), login_at: None }
    }

    /// Baştan, `i`. adımdan (geliştirme: SOUNDIFY_KURULUM=<adım>).
    pub fn at(i: usize) -> Self {
        Self { step: STEPS[i.min(STEPS.len() - 1)], ..Self::new() }
    }

    pub fn only(step: Step) -> Self {
        Self { step, single: true, ..Self::new() }
    }
}

/// Kurulum gerekiyor mu: daha önce bitirilmemiş ve en az bir servise giriş yapılmamış.
pub(crate) fn needed(done: bool, spotify: &Conn, soundcloud: &Conn) -> bool {
    !done && (matches!(spotify, Conn::LoggedOut) || matches!(soundcloud, Conn::LoggedOut))
}

const CARD_W: f32 = 560.0;

impl App {
    pub(crate) fn setup_page(&mut self, ui: &mut egui::Ui) {
        let Some(setup) = self.setup.as_ref() else { return };
        let (step, single, changed_at, forward) = (setup.step, setup.single, setup.changed_at, setup.forward);
        let screen = ui.max_rect();
        let t = ui.input(|i| i.time);
        ui.painter().rect_filled(screen, 0.0, ds::bg());
        // Arkada adıma göre renk değiştiren akışkan zemin (GPU); renk yumuşakça geçer.
        let tint = match step {
            Step::Spotify => ds::spotify(),
            Step::SoundCloud => ds::soundcloud(),
            _ => ds::green(),
        };
        let tint = {
            let id = egui::Id::NULL.with("kurulum-renk");
            let cur: Color32 = ui.data(|d| d.get_temp(id)).unwrap_or(tint);
            let next = if cur == tint { tint } else { ds::mix(cur, tint, 0.08) };
            ui.data_mut(|d| d.insert_temp(id, next));
            if next != tint {
                crate::ui::ds::tick(ui.ctx());
            }
            next
        };
        let dark = ds::mix(ds::bg(), Color32::BLACK, 0.3);
        let f = |c: Color32| [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0];
        let pal = [f(dark), f(ds::mix(tint, dark, 0.55)), f(ds::mix(tint, Color32::from_rgb(40, 60, 160), 0.5)), f(ds::mix(tint, Color32::WHITE, 0.2))];
        let fluid = !ds::reduced(ui.ctx()) && self.gfx.fluid(ui, screen, 0.0, t as f32 * 1.6, pal, 0.0, !self.mem.effects());
        if fluid {
            crate::ui::ds::tick(ui.ctx());
        } else {
            kit::glow(ui, Rect::from_center_size(screen.center() - vec2(0.0, 80.0), vec2(520.0, 320.0)), 260.0, kit::with_alpha(tint, 26), 240.0);
        }
        // Pencere çerçevesi yok: üst şerit sürüklenir, Windows'ta kapat/küçült düğmeleri burada.
        let strip = Rect::from_min_size(screen.min, vec2(screen.width(), 44.0));
        self.drag_strip(ui, strip, "kurulum");
        self.window_buttons(ui, screen.right_top(), ds::text2());

        // Telefonda kart yok: adım ekranın tamamını kullanır (yazılar kesilmesin, düğmeler
        // başparmağın yetiştiği altta).
        let phone = ds::TOUCH || screen.width() < 600.0;
        let card = if phone {
            Rect::from_min_max(pos2(screen.left() - ds::S8 + 20.0, screen.top() + 48.0), pos2(screen.right() + ds::S8 - 20.0, screen.bottom() + ds::S8 - 16.0))
        } else {
            let w = CARD_W.min(screen.width() - 48.0);
            let card_h = 580.0_f32.min(screen.height() - 120.0);
            Rect::from_center_size(screen.center() + vec2(0.0, 12.0), vec2(w, card_h))
        };
        // Adım ilerleme noktaları (tek adım açıldıysa gerek yok).
        if !single {
            let i = STEPS.iter().position(|s| *s == step).unwrap_or(0);
            let y = if phone { screen.top() + 24.0 } else { card.top() - 28.0 };
            let total = STEPS.len() as f32 * 26.0 - 8.0;
            for (k, _) in STEPS.iter().enumerate() {
                let x = screen.center().x - total / 2.0 + k as f32 * 26.0;
                let (len, col) = if k == i { (18.0, ds::green()) } else if k < i { (8.0, kit::with_alpha(ds::green(), 150)) } else { (8.0, ds::border()) };
                ui.painter().rect_filled(Rect::from_min_size(pos2(x, y - 4.0), vec2(len, 8.0)), 4.0, col);
            }
        }
        // Kart: akışkan zeminin üstünde buzlu cam; GPU yoksa düz yüzey.
        if !phone {
            let glass = fluid && self.gfx.glass(ui, card, ds::r_xl(), kit::with_alpha(ds::surface(), 175), 1.0);
            if !glass {
                kit::shadow(ui, card, ds::r_xl(), 28, [0, 10], ds::shadow(110));
                ui.painter().rect_filled(card, ds::r_xl(), ds::surface());
            }
            ui.painter().rect_stroke(card, ds::r_xl(), egui::Stroke::new(1.0, ds::veil(if glass { 30 } else { 14 })), egui::StrokeKind::Inside);
        }

        // Adım geçişi: içerik yandan kayıp belirir.
        let k = ((t - changed_at) / 0.28).clamp(0.0, 1.0) as f32;
        let ease = if ds::reduced(ui.ctx()) { 1.0 } else { 1.0 - (1.0 - k).powi(3) };
        if k < 1.0 {
            crate::ui::ds::tick(ui.ctx());
        }
        let dx = (1.0 - ease) * if forward { 28.0 } else { -28.0 };
        let inner = card.shrink(ds::S8).translate(vec2(dx, 0.0));
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("kurulum-adim", step as u8)).max_rect(inner));
        child.set_opacity(ease);
        let next = match step {
            Step::Welcome => self.setup_welcome(&mut child, inner),
            Step::Spotify => self.setup_spotify(&mut child, inner),
            Step::SoundCloud => self.setup_soundcloud(&mut child, inner),
            Step::Done => self.setup_done(&mut child, inner),
        };
        if let Some(n) = next {
            self.setup_go(n, t);
        }
        self.toasts(ui, screen);
    }

    /// Adıma geç (`None`: kurulumu kapat).
    fn setup_go(&mut self, to: Option<Step>, t: f64) {
        let Some(s) = self.setup.as_mut() else { return };
        match to {
            Some(step) if !s.single || step == s.step => {
                let from = STEPS.iter().position(|x| *x == s.step).unwrap_or(0);
                let dest = STEPS.iter().position(|x| *x == step).unwrap_or(0);
                s.forward = dest >= from;
                s.step = step;
                s.changed_at = t;
            }
            _ => self.setup_finish(),
        }
    }

    /// Kurulum bitti (ya da atlandı): bir daha kendiliğinden açılmaz.
    pub(crate) fn setup_finish(&mut self) {
        let single = self.setup.take().is_some_and(|s| s.single);
        let _ = self.engine.db.set("kurulum", "tamam");
        if !single {
            self.go(Route::Home);
        }
    }

    fn setup_welcome(&mut self, ui: &mut egui::Ui, r: Rect) -> Option<Option<Step>> {
        let icon = Rect::from_center_size(pos2(r.center().x, r.top() + 52.0), vec2(96.0, 96.0));
        kit::put(ui, "kurulum-ikon", icon, egui::Image::new(egui::include_image!("../../../assets/icon-256.png")).corner_radius(22.0));
        let mut y = icon.bottom() + ds::S6;
        kit::text(ui, pos2(r.center().x, y), Align2::CENTER_TOP, t!("kurulum.hosgeldin"), ds::h1(), ds::text(), r.width());
        y += 46.0;
        let narrow = r.width() < 420.0;
        y += kit::text_wrapped_centered(ui, pos2(r.center().x, y), t!("kurulum.hosgeldin_aciklama"), ds::body(), ds::text2(), r.width() - if narrow { 0.0 } else { 40.0 }, if narrow { 5 } else { 2 });
        y += 22.0;
        let points = [
            (Icon::Stack, t!("kurulum.madde_kutuphane")),
            (Icon::Phone, t!("kurulum.madde_connect")),
            (Icon::Sparkle, t!("kurulum.madde_ozel")),
        ];
        for (ic, line) in points {
            let x0 = if narrow { r.left() } else { r.left() + 30.0 };
            icons::paint_at(ui.painter(), pos2(x0 + 10.0, y + 10.0), 20.0, ic, ds::green());
            let h = kit::text_wrapped(ui, pos2(x0 + 32.0, y), line, ds::body(), ds::text(), r.right() - x0 - 32.0 - if narrow { 0.0 } else { 20.0 }, if narrow { 3 } else { 1 });
            y += h.max(20.0) + 16.0;
        }
        // Görünüm: tema ilk adımda seçilir (sonra Ayarlar → Görünüm).
        y += ds::S2;
        let pref = self.theme_pref.clone();
        let widths: Vec<f32> = crate::ui::ThemePref::choices().iter().map(|p| kit::galley(ui, p.label(), ds::body(), ds::text(), 120.0).size().x + 28.0).collect();
        let total = widths.iter().sum::<f32>() + ds::S2 * (widths.len() as f32 - 1.0);
        let mut x = r.center().x - total / 2.0;
        for (p, w) in crate::ui::ThemePref::choices().iter().zip(widths) {
            if button::chip(ui, pos2(x, y), ("kurulum-tema", p.label()), p.label(), pref == *p).1 {
                let ctx = ui.ctx().clone();
                self.set_theme_pref(&ctx, p.clone());
            }
            x += w + ds::S2;
        }
        // Alt satır öbür adımlarla aynı çizgide: solda "Şimdilik atla", sağda "Başlayalım".
        let y = r.bottom() - 22.0;
        let go = Rect::from_min_size(pos2(r.right() - 170.0, y - 22.0), vec2(170.0, 44.0));
        let start = button::solid(ui, go, "kurulum-basla", t!("kurulum.basla"), ds::green(), ds::on_accent(), true).clicked() || ui.input(|i| i.key_pressed(Key::Enter));
        let (_, skip) = button::link(ui, pos2(r.left(), y), Align2::LEFT_CENTER, "kurulum-atla", t!("kurulum.atla"), ds::body(), ds::text2(), 200.0);
        if start {
            Some(Some(Step::Spotify))
        } else if skip {
            Some(None)
        } else {
            None
        }
    }

    fn setup_spotify(&mut self, ui: &mut egui::Ui, r: Rect) -> Option<Option<Step>> {
        let (conn, user) = {
            let st = self.engine.state.lock().unwrap();
            (st.spotify.clone(), st.profile.clone().map(|p| p.0).or_else(|| st.spotify_user.clone()))
        };
        let y = step_header(ui, r, Icon::SpotifyLogo, ds::spotify(), t!("kurulum.spotify_baslik"), t!("kurulum.spotify_aciklama"));
        let status = Rect::from_min_size(pos2(r.left(), y + ds::S6), vec2(r.width(), 120.0));
        match &conn {
            Conn::Ready => done_line(ui, status, &t!("kurulum.baglandi", ad = user.as_deref().unwrap_or(t!("kurulum.spotify_hesabin")))),
            Conn::Connecting => {
                states::arc_spinner(ui, pos2(status.left() + 12.0, status.top() + 14.0), 9.0, ds::spotify());
                // Tarayıcıdaki giriş 4 dakika beklenir: kalan süre.
                let now = ui.input(|i| i.time);
                let started = *self.setup.as_mut()?.login_at.get_or_insert(now);
                let left = (240.0 - (now - started)).max(0.0) as u64;
                let title = t!("kurulum.tarayicida_tamamla", sure = format!("{}:{:02}", left / 60, left % 60));
                kit::text(ui, pos2(status.left() + 32.0, status.top() + 14.0), Align2::LEFT_CENTER, &title, ds::title_bold(), ds::text(), status.width() - 40.0);
                kit::text_wrapped(ui, pos2(status.left() + 32.0, status.top() + 34.0), t!("kurulum.tarayici_ipucu"), ds::small(), ds::text2(), status.width() - 40.0, 2);
                crate::ui::ds::tick(ui.ctx());
            }
            Conn::LoggedOut | Conn::Failed(_) => {
                let b = Rect::from_min_size(status.min, vec2(260.0, 48.0));
                if button::solid(ui, b, "kurulum-spotify", t!("kurulum.spotify_giris"), ds::spotify(), Color32::BLACK, true).clicked() {
                    self.engine.send(Cmd::Login(Source::Spotify));
                    if let Some(s) = self.setup.as_mut() {
                        s.login_at = None;
                    }
                }
                if let Conn::Failed(e) = &conn {
                    let msg = t!("kurulum.baglanamadi", hata = e.lines().next().unwrap_or(""));
                    kit::text_wrapped(ui, pos2(status.left(), b.bottom() + ds::S3), &msg, ds::small(), ds::danger(), status.width(), 2);
                } else {
                    kit::text_wrapped(ui, pos2(status.left(), b.bottom() + ds::S4), t!("kurulum.premium_yok"), ds::small(), ds::text3(), status.width(), 2);
                }
            }
        }
        let ready = matches!(conn, Conn::Ready);
        footer(ui, r, ready, "kurulum-sp", Step::Welcome, Step::SoundCloud, self.setup.as_ref().is_some_and(|s| s.single))
    }

    fn setup_soundcloud(&mut self, ui: &mut egui::Ui, r: Rect) -> Option<Option<Step>> {
        let (conn, user) = {
            let st = self.engine.state.lock().unwrap();
            (st.soundcloud.clone(), st.sc_user.clone().map(|u| u.0))
        };
        let mut y = step_header(ui, r, Icon::SoundCloudLogo, ds::soundcloud(), t!("kurulum.soundcloud_baslik"), t!("kurulum.soundcloud_aciklama"));
        if let Conn::Ready = conn {
            done_line(ui, Rect::from_min_size(pos2(r.left(), y + ds::S6), vec2(r.width(), 40.0)), &t!("kurulum.baglandi", ad = user.as_deref().unwrap_or(t!("kurulum.soundcloud_hesabin"))));
            return footer(ui, r, true, "kurulum-sc", Step::Spotify, Step::Done, self.setup.as_ref().is_some_and(|s| s.single));
        }
        // Tek tık: tarayıcıdaki SoundCloud oturumunu al.
        y += ds::S4;
        let busy_now = matches!(conn, Conn::Connecting);
        let big = Rect::from_min_size(pos2(r.left(), y), vec2(r.width(), 46.0));
        // Telefonda: soundcloud.com uygulama içinde açılır, girişten sonra oturum kendiliğinden alınır.
        let big_label = if cfg!(target_os = "ios") { t!("kurulum.soundcloud_giris") } else { t!("kurulum.tarayicidan_bagla") };
        if button::solid(ui, big, "kurulum-sc-tarayici", big_label, ds::soundcloud(), Color32::WHITE, !busy_now).clicked() {
            #[cfg(target_os = "ios")]
            crate::ios::open_soundcloud_login();
            #[cfg(not(target_os = "ios"))]
            self.engine.send(Cmd::SoundCloudFromBrowser);
        }
        if busy_now {
            states::arc_spinner(ui, pos2(big.right() - 24.0, big.center().y), 9.0, Color32::WHITE);
        }
        y = big.bottom() + 6.0;
        let hint = if cfg!(target_os = "ios") { t!("kurulum.soundcloud_giris_ipucu") } else { t!("kurulum.tarayicidan_ipucu") };
        y += kit::text_wrapped(ui, pos2(r.left(), y), hint, ds::small(), ds::text2(), r.width(), if r.width() < 420.0 { 6 } else { 3 }) + ds::S3;
        // "ya da elle" ayırıcı.
        let lw = kit::galley(ui, t!("kurulum.ya_da_elle"), ds::small(), ds::text3(), 200.0).size().x;
        let cy = y + 8.0;
        ui.painter().line_segment([pos2(r.left(), cy), pos2(r.center().x - lw / 2.0 - 10.0, cy)], egui::Stroke::new(1.0, ds::border()));
        ui.painter().line_segment([pos2(r.center().x + lw / 2.0 + 10.0, cy), pos2(r.right(), cy)], egui::Stroke::new(1.0, ds::border()));
        kit::text(ui, pos2(r.center().x, cy), Align2::CENTER_CENTER, t!("kurulum.ya_da_elle"), ds::small(), ds::text3(), 200.0);
        y += 16.0 + ds::S3;
        let steps: [(&str, Option<&str>); 3] = [
            (t!("kurulum.adim_ac"), Some(t!("kurulum.adim_ac_dugme"))),
            (t!("kurulum.adim_komut"), Some(t!("kurulum.adim_komut_dugme"))),
            (t!("kurulum.adim_token"), None),
        ];
        // Konsol adımları telefonda yapılamaz: orada yalnız token kutusu (yapıştır düğmesiyle) kalır.
        let steps: &[(&str, Option<&str>)] = if cfg!(target_os = "ios") { &[] } else { &steps };
        for (i, (line, action)) in steps.iter().enumerate() {
            let c = pos2(r.left() + 12.0, y + 11.0);
            ui.painter().circle_filled(c, 11.0, ds::item());
            kit::text(ui, c, Align2::CENTER_CENTER, &(i + 1).to_string(), ds::small(), ds::text(), 20.0);
            // Düğme önce: yazı onun soluna sığacak kadar sarılır.
            let mut text_w = r.width() - 34.0;
            if let Some(a) = action {
                let console = i == 1;
                let (pr, resp) = button::pill(ui, pos2(r.right(), y + 11.0), Align2::RIGHT_CENTER, ("kurulum-sc-ac", i), a, Some(if console { Icon::Copy } else { Icon::External }));
                text_w = pr.left() - ds::S3 - (r.left() + 34.0);
                if resp.clicked() {
                    if console {
                        // Çerezdeki oauth_token'ı panoya kopyalar (yalnız kullanıcının kendi tarayıcısında).
                        ui.ctx().copy_text(SC_SNIPPET.to_string());
                        self.engine.notify(crate::engine::ToastKind::Success, t!("kurulum.komut_panoda"));
                    } else {
                        ui.ctx().open_url(egui::OpenUrl::new_tab("https://soundcloud.com/signin"));
                    }
                }
            }
            let h = kit::text_wrapped(ui, pos2(r.left() + 34.0, y + 2.0), line, ds::body(), ds::text(), text_w, 2);
            y += h.max(22.0) + ds::S3;
        }
        // Token kutusu (gizli yazı) + Bağla.
        y += ds::S2;
        let field = Rect::from_min_size(pos2(r.left(), y), vec2(r.width() - 132.0, 46.0));
        let id = ui.make_persistent_id("kurulum-sc-token");
        let focused = ui.memory(|m| m.has_focus(id));
        ui.painter().rect_filled(field, ds::r_s(), ds::bg());
        ui.painter().rect_stroke(field, ds::r_s(), egui::Stroke::new(if focused { 1.5 } else { 1.0 }, if focused { ds::text2() } else { ds::border() }), egui::StrokeKind::Inside);
        let busy = matches!(conn, Conn::Connecting);
        // Panoyu saniyede bir yokla: token biçiminde bir şey kopyalandıysa kutuya koy ve bağlan.
        let now = ui.input(|i| i.time);
        let setup = self.setup.as_mut()?;
        // iOS her pano okumasında izin sorar: orada yoklama yok, "Yapıştır" düğmesi var.
        if !cfg!(target_os = "ios") && !busy && setup.token.trim().is_empty() && now - setup.clip_at > 1.0 {
            setup.clip_at = now;
            if let Some(clip) = clipboard_text().map(|c| c.trim().to_string()).filter(|c| *c != setup.clip_seen) {
                setup.clip_seen = clip.clone();
                if looks_like_sc_token(&clip) {
                    setup.token = clip.clone();
                    self.engine.send(Cmd::SoundCloudLogin(clip));
                }
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        }
        let setup = self.setup.as_mut()?;
        let edit = egui::TextEdit::singleline(&mut setup.token)
            .id(id)
            .password(true)
            .frame(egui::Frame::NONE)
            .font(ds::body())
            .align(Align2::LEFT_CENTER)
            .hint_text(egui::RichText::new(t!("kurulum.token_ipucu")).color(ds::text3()));
        let resp = kit::put(ui, "kurulum-sc-alan", field.shrink2(vec2(12.0, 0.0)), edit);
        kit::label(&resp, egui::Role::PasswordInput, "SoundCloud oauth_token");
        let mut filled = !setup.token.trim().is_empty();
        if cfg!(target_os = "ios") && !filled && !busy {
            let (_, paste) = button::pill(ui, pos2(field.right() - 6.0, field.center().y), Align2::RIGHT_CENTER, "kurulum-sc-yapistir", t!("kurulum.yapistir"), Some(Icon::Copy));
            if paste.clicked()
                && let Some(clip) = clipboard_text().map(|c| c.trim().to_string())
            {
                setup.token = clip;
                filled = !setup.token.is_empty();
            }
        }
        let b = Rect::from_min_size(pos2(field.right() + ds::S3, field.top()), vec2(120.0, 46.0));
        let submit = button::solid(ui, b, "kurulum-sc-bagla", if busy { t!("kurulum.bakiliyor") } else { t!("kurulum.bagla") }, ds::soundcloud(), Color32::BLACK, filled && !busy).clicked()
            || (filled && !busy && resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
        if submit {
            self.engine.send(Cmd::SoundCloudLogin(setup.token.clone()));
        }
        y = field.bottom() + ds::S3;
        match &conn {
            Conn::Connecting => {
                states::arc_spinner(ui, pos2(r.left() + 8.0, y + 9.0), 7.0, ds::soundcloud());
                kit::text(ui, pos2(r.left() + 24.0, y + 9.0), Align2::LEFT_CENTER, t!("kurulum.soruluyor"), ds::small(), ds::text2(), r.width());
                crate::ui::ds::tick(ui.ctx());
            }
            Conn::Failed(e) => {
                kit::text_wrapped(ui, pos2(r.left(), y), e.lines().next().unwrap_or(""), ds::small(), ds::danger(), r.width(), 3);
            }
            _ => {
                kit::text(ui, pos2(r.left(), y + 9.0), Align2::LEFT_CENTER, t!("kurulum.token_saklama"), ds::small(), ds::text3(), r.width());
            }
        }
        footer(ui, r, false, "kurulum-sc", Step::Spotify, Step::Done, self.setup.as_ref().is_some_and(|s| s.single))
    }

    fn setup_done(&mut self, ui: &mut egui::Ui, r: Rect) -> Option<Option<Step>> {
        let (sp, sc, connect) = {
            let st = self.engine.state.lock().unwrap();
            (st.spotify.clone(), st.soundcloud.clone(), st.connect.ready)
        };
        let c = pos2(r.center().x, r.top() + 44.0);
        ui.painter().circle_filled(c, 34.0, kit::with_alpha(ds::green(), 40));
        icons::paint_at(ui.painter(), c, 34.0, Icon::Check, ds::green());
        let mut y = c.y + 52.0;
        kit::text(ui, pos2(r.center().x, y), Align2::CENTER_TOP, t!("kurulum.hazirsin"), ds::h1(), ds::text(), r.width());
        y += 48.0;
        let state = |x: &Conn| match x {
            Conn::Ready => (t!("kurulum.durum_bagli"), ds::green()),
            Conn::Connecting => (t!("kurulum.durum_baglaniyor"), ds::warn()),
            _ => (t!("kurulum.durum_bagli_degil"), ds::text3()),
        };
        for (name, conn) in [("Spotify", &sp), ("SoundCloud", &sc)] {
            let (s, col) = state(conn);
            ui.painter().circle_filled(pos2(r.left() + 46.0, y + 10.0), 4.5, col);
            kit::text(ui, pos2(r.left() + 60.0, y + 10.0), Align2::LEFT_CENTER, &format!("{name} · {s}"), ds::body(), ds::text(), r.width() - 70.0);
            y += 30.0;
        }
        y += ds::S3;
        let mut tips = vec![
            (Icon::Speaker, t!("kurulum.ipucu_ayarlar")),
            (Icon::Stats, t!("kurulum.ipucu_istatistik")),
        ];
        if connect || matches!(sp, Conn::Ready | Conn::Connecting) {
            tips.insert(0, (Icon::Phone, t!("kurulum.ipucu_connect")));
        }
        for (ic, line) in tips {
            icons::paint_at(ui.painter(), pos2(r.left() + 46.0, y + 10.0), 17.0, ic, ds::text2());
            let h = kit::text_wrapped(ui, pos2(r.left() + 66.0, y), line, ds::small(), ds::text2(), r.width() - 80.0, 2);
            y += h.max(20.0) + ds::S3;
        }
        let go = Rect::from_center_size(pos2(r.center().x, r.bottom() - 30.0), vec2(220.0, 48.0));
        if button::solid(ui, go, "kurulum-bitir", t!("kurulum.ac"), ds::green(), Color32::BLACK, true).clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
            return Some(None);
        }
        None
    }
}

/// SoundCloud sitesinin konsolunda çalıştırılan komut: oturum çerezindeki token'ı panoya kopyalar.
const SC_SNIPPET: &str = "copy(decodeURIComponent((document.cookie.match(/(?:^|; )oauth_token=([^;]+)/) || [])[1] || 'oauth_token bulunamadı: önce giriş yap'))";

/// SoundCloud token biçimi: "2-123456-1234567-AbCdEf…".
fn looks_like_sc_token(s: &str) -> bool {
    let p: Vec<&str> = s.split('-').collect();
    p.len() == 4 && p[0] == "2" && p[1].chars().all(|c| c.is_ascii_digit()) && p[2].chars().all(|c| c.is_ascii_digit()) && p[3].len() >= 8 && p[3].chars().all(|c| c.is_ascii_alphanumeric())
}

/// Panodaki metin (arayüz testlerinde ve okunamazsa None).
fn clipboard_text() -> Option<String> {
    if cfg!(test) {
        return None;
    }
    crate::dialogs::clipboard_text()
}

/// Adım başlığı: servis simgesi, başlık, açıklama. Altındaki ilk boş y'yi döner.
fn step_header(ui: &egui::Ui, r: Rect, icon: Icon, color: Color32, title: &str, body: &str) -> f32 {
    let c = pos2(r.left() + 24.0, r.top() + 24.0);
    ui.painter().circle_filled(c, 24.0, kit::with_alpha(color, 36));
    icons::paint_at(ui.painter(), c, 26.0, icon, color);
    kit::text(ui, pos2(r.left() + 64.0, c.y), Align2::LEFT_CENTER, title, ds::h2(), ds::text(), r.width() - 64.0);
    let h = kit::text_wrapped(ui, pos2(r.left(), r.top() + 64.0), body, ds::body(), ds::text2(), r.width(), if r.width() < 420.0 { 8 } else { 4 });
    r.top() + 64.0 + h
}

fn done_line(ui: &egui::Ui, r: Rect, text: &str) {
    let c = pos2(r.left() + 14.0, r.top() + 14.0);
    ui.painter().circle_filled(c, 14.0, kit::with_alpha(ds::green(), 40));
    icons::paint_at(ui.painter(), c, 16.0, Icon::Check, ds::green());
    kit::text(ui, pos2(r.left() + 38.0, c.y), Align2::LEFT_CENTER, text, ds::title_bold(), ds::text(), r.width() - 40.0);
}

/// Alt düğmeler: Geri (solda), Atla / Devam (sağda). Tek adım açıldıysa: Kapat / Tamam.
fn footer(ui: &egui::Ui, r: Rect, ready: bool, id: &str, back: Step, next: Step, single: bool) -> Option<Option<Step>> {
    let y = r.bottom() - 22.0;
    let right = Rect::from_min_size(pos2(r.right() - 140.0, y - 22.0), vec2(140.0, 44.0));
    let (label, bg, fg) = match (ready, single) {
        (true, true) => (t!("kurulum.tamam"), ds::green(), Color32::BLACK),
        (true, false) => (t!("kurulum.devam"), ds::green(), Color32::BLACK),
        (false, true) => (t!("kurulum.kapat"), ds::item(), ds::text()),
        (false, false) => (t!("kurulum.atla"), ds::item(), ds::text()),
    };
    if button::solid(ui, right, (id, "ileri"), label, bg, fg, true).clicked() {
        return Some(if single { None } else { Some(next) });
    }
    if !single {
        let (_, b) = button::link(ui, pos2(r.left(), y), Align2::LEFT_CENTER, (id, "geri"), t!("kurulum.geri"), ds::body(), ds::text2(), 120.0);
        if b {
            return Some(Some(back));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::looks_like_sc_token;

    #[test]
    fn recognises_soundcloud_tokens() {
        assert!(looks_like_sc_token("2-123456-1234567-AbCdEfGh12"));
        assert!(!looks_like_sc_token("hello"));
        assert!(!looks_like_sc_token("2-12a456-1234567-AbCdEfGh12"));
    }
}
