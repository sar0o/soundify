//! Üst çubuk: solda geri/ileri; sağda gizli oturum kilidi, Etkinlik paneli, ayarlar (dişli:
//! ayarlar, istatistikler, kısayollar, hesap durumu) ve profil fotoğrafı (profil sayfası).

use eframe::egui::{self, Align2, Rect, Vec2, pos2, vec2};

use crate::{
    engine::{Cmd, Conn},
    icons::{self, Icon},
    ui::{
        App, Route, ds,
        kit::{self, button, button::IconButton, menu},
    },
};

impl App {
    pub(crate) fn topbar(&mut self, ui: &mut egui::Ui, bar: Rect) {
        // Sayfa kaydırılınca üst çubuğun altında ince çizgi belirir (içerik altından akar).
        let scrolled = crate::ui::pages::page_scroll(ui.ctx());
        let k = ds::anim(ui.ctx(), egui::Id::NULL.with("ust-cizgi"), scrolled > 6.0, ds::MED);
        if k > 0.0 {
            let y = bar.bottom() - 0.5;
            ui.painter().line_segment([pos2(bar.left() + ds::GUTTER, y), pos2(bar.right() - ds::GUTTER, y)], egui::Stroke::new(1.0, ds::divider().gamma_multiply(k)));
        }
        let d = ds::CIRCLE_D;
        let y = crate::ui::chrome::topbar_row_y(bar);
        // Telefon düzeni: yalnız geri ve profil (ayarlar alttaki sekmede; panel ve gizli oturum
        // menüden). Kenar boşluğu daha dar.
        let compact = self.shell.tabs.is_some();
        let gutter = if compact { ds::S4 } else { ds::GUTTER };
        let back = Rect::from_center_size(pos2(bar.left() + gutter + d / 2.0, y), Vec2::splat(d));
        let fwd = Rect::from_center_size(pos2(back.right() + ds::S2 + d / 2.0, y), Vec2::splat(d));
        if IconButton::new(Icon::Back, t!("ust.geri")).tip(t!("ust.geri_ipucu")).circle(ds::circle()).enabled(self.nav.can_back()).glyph(20.0).show(ui, back).clicked() {
            self.back();
        }
        if !compact && IconButton::new(Icon::Forward, t!("ust.ileri")).tip(t!("ust.ileri_ipucu")).circle(ds::circle()).enabled(self.nav.can_forward()).glyph(20.0).show(ui, fwd).clicked() {
            self.forward();
        }

        // Windows/Linux'ta sağ üstte pencere düğmeleri var: öğeler onların solunda biter.
        let caption = crate::ui::chrome::caption_width();
        let right = bar.right() - if compact { ds::S4 } else if caption > 0.0 { caption + ds::S3 } else { ds::GUTTER };
        let avatar = Rect::from_center_size(pos2(right - d / 2.0, y), Vec2::splat(d));
        let gear = Rect::from_center_size(pos2(avatar.left() - ds::S3 - d / 2.0, y), Vec2::splat(d));
        let panel = Rect::from_center_size(pos2(gear.left() - ds::S3 - d / 2.0, y), Vec2::splat(d));
        let lock = Rect::from_center_size(pos2(panel.left() - ds::S3 - d / 2.0, y), Vec2::splat(d));

        // Yeni sürüm varsa kilidin solunda "Güncelle" hapı (indirirken ilerleme).
        let up = self.engine.state.lock().unwrap().update.clone();
        if let Some(rel) = &up.available {
            let text = match up.progress {
                Some(p) => t!("ust.indiriliyor", n = format!("{:.0}", p * 100.0)),
                None => t!("ust.guncelle").to_string(),
            };
            let (r, resp) = button::pill(ui, pos2(lock.left() - ds::S3, y), Align2::RIGHT_CENTER, "ust-guncelle", &text, Some(Icon::Download));
            ui.painter().rect_stroke(r, r.height() / 2.0, egui::Stroke::new(1.5, ds::green()), egui::StrokeKind::Inside);
            if resp.on_hover_text(t!("ust.guncelle_ipucu", surum = rel.version)).clicked() && up.progress.is_none() {
                self.engine.send(Cmd::InstallUpdate);
            }
        }
        if compact {
            self.topbar_avatar(ui, avatar, d);
            return;
        }
        let private = self.engine.state.lock().unwrap().private_session;
        let tip = if private { t!("ust.gizli_acik") } else { t!("ust.gizli_ac") };
        if IconButton::new(if private { Icon::Lock } else { Icon::Unlock }, t!("ust.gizli"))
            .tip(tip)
            .circle(ds::circle())
            .fg(if private { ds::green() } else { ds::icon_color() })
            .glyph(20.0)
            .show(ui, lock)
            .clicked()
        {
            self.engine.send(Cmd::SetPrivate(!private));
        }
        // Panel sığıyorsa sütunu, sığmıyorsa çekmeceyi açıp kapatır.
        let dockable = self.shell.dockable;
        let open = if dockable { self.show_activity } else { self.drawer_open };
        if IconButton::new(Icon::Friends, t!("ust.etkinlik"))
            .tip(if open { t!("ust.etkinlik_kapat") } else { t!("ust.etkinlik_ac") })
            .circle(if open { ds::active() } else { ds::circle() })
            .fg(if open { ds::text() } else { ds::icon_color() })
            .glyph(21.0)
            .show(ui, panel)
            .clicked()
        {
            if dockable {
                self.set_activity(!open);
            } else {
                self.drawer_open = !open;
                if self.drawer_open {
                    self.engine.send(Cmd::LoadFriends);
                }
            }
        }

        // Ayarlar: dişli; tıklayınca ayarlar, istatistikler, kısayollar ve hesap durumu.
        let (name, _) = self.profile();
        let on_settings = matches!(self.nav.cur, Route::Settings | Route::Stats);
        let gresp = IconButton::new(Icon::Gear, t!("ust.ayarlar_istatistik"))
            .tip(t!("ust.ayarlar_istatistik"))
            .circle(if on_settings { ds::active() } else { ds::circle() })
            .fg(if on_settings { ds::text() } else { ds::icon_color() })
            .glyph(21.0)
            .id("ust-ayarlar")
            .show(ui, gear);
        crate::ui::kit::menu::animated(egui::Popup::menu(&gresp).align(egui::RectAlign::BOTTOM_END).gap(ds::S2), &gresp, |ui| self.account_menu(ui, &name));

        self.topbar_avatar(ui, avatar, d);
    }

    /// Profil: fotoğraf; tıklayınca profil sayfası.
    pub(crate) fn topbar_avatar(&mut self, ui: &mut egui::Ui, avatar: Rect, d: f32) {
        let (name, img) = self.profile();
        let resp = kit::click(ui, avatar, "profil", t!("ust.profilim")).on_hover_text(&name);
        if resp.clicked() {
            self.go(Route::Profile);
        }
        let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
        ui.painter().circle_filled(avatar.center(), d / 2.0, ds::mix(ds::circle(), ds::hover(), hover));
        if img.is_some() {
            self.person_avatar(ui, img.as_deref(), avatar.center(), d / 2.0 - 5.0);
        } else {
            icons::paint_at(ui.painter(), avatar.center(), 20.0, Icon::User, ds::icon_color());
        }
        kit::focus_ring(ui, &resp, avatar, d / 2.0);
    }

    pub(crate) fn account_menu(&mut self, ui: &mut egui::Ui, name: &str) {
        ui.set_min_width(250.0);
        let (sp, sc, sc_user) = {
            let st = self.engine.state.lock().unwrap();
            (st.spotify.clone(), st.soundcloud.clone(), st.sc_user.clone())
        };
        let (r, _) = ui.allocate_exact_size(vec2(250.0, 40.0), egui::Sense::hover());
        kit::text(ui, r.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, name, ds::title_bold(), ds::text(), 230.0);
        let status = |c: &Conn| match c {
            Conn::Ready => (t!("ust.bagli"), ds::green()),
            Conn::Connecting => (t!("ust.baglaniyor"), ds::warn()),
            Conn::Failed(_) => (t!("ust.baglanamadi"), ds::danger()),
            Conn::LoggedOut => (t!("ust.giris_yok"), ds::text3()),
        };
        for (svc, c, who) in [("Spotify", &sp, None), ("SoundCloud", &sc, sc_user.as_ref().map(|u| u.0.clone()))] {
            let (r, _) = ui.allocate_exact_size(vec2(250.0, 24.0), egui::Sense::hover());
            let (st, col) = status(c);
            ui.painter().circle_filled(pos2(r.left() + 14.0, r.center().y), 4.0, col);
            let line = match who {
                Some(w) => format!("{svc} · {w} · {st}"),
                None => format!("{svc} · {st}"),
            };
            kit::text(ui, pos2(r.left() + 26.0, r.center().y), Align2::LEFT_CENTER, &line, ds::small(), ds::text2(), 220.0);
        }
        ui.add_space(6.0);
        ui.separator();
        if menu::item(ui, Icon::Settings, t!("ust.ayarlar")).clicked() {
            self.go(Route::Settings);
            ui.close();
        }
        if menu::item(ui, Icon::ChartBar, t!("ust.istatistikler")).clicked() {
            self.go(Route::Stats);
            ui.close();
        }
        if menu::item(ui, Icon::Sparkle, t!("ust.yenilikler")).clicked() {
            self.whats_new = Some(crate::ui::whats_new::WhatsNew::recent());
            ui.close();
        }
        if menu::item(ui, Icon::Keyboard, t!("ust.kisayollar")).clicked() {
            self.settings_anchor = Some("kisayollar");
            self.go(Route::Settings);
            ui.close();
        }
        if menu::item(ui, Icon::User, t!("ust.profilim")).clicked() {
            self.go(Route::Profile);
            ui.close();
        }
    }

    pub(crate) fn set_activity(&mut self, on: bool) {
        self.show_activity = on;
        let _ = self.engine.db.set("etkinlik_paneli", if on { "1" } else { "0" });
        if on {
            self.engine.send(Cmd::LoadFriends);
        }
    }
}
