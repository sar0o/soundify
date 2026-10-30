//! Üst çubuk: solda geri/ileri, sağda gizli oturum kilidi, Etkinlik paneli ve profil menüsü
//! (referanstaki üç koyu daire).

use eframe::egui::{self, Align2, Rect, Vec2, pos2, vec2};

use crate::{
    engine::{Cmd, Conn},
    icons::{self, Icon},
    ui::{
        App, Route, ds,
        kit::{self, button::IconButton, menu},
    },
};

impl App {
    pub(crate) fn topbar(&mut self, ui: &mut egui::Ui, bar: Rect) {
        let d = ds::CIRCLE_D;
        let y = bar.center().y - 2.0;
        let back = Rect::from_center_size(pos2(bar.left() + ds::GUTTER + d / 2.0, y), Vec2::splat(d));
        let fwd = Rect::from_center_size(pos2(back.right() + ds::S2 + d / 2.0, y), Vec2::splat(d));
        if IconButton::new(Icon::Back, "Geri").tip("Geri (⌘[)").circle(ds::CIRCLE).enabled(self.nav.can_back()).glyph(20.0).show(ui, back).clicked() {
            self.back();
        }
        if IconButton::new(Icon::Forward, "İleri").tip("İleri (⌘])").circle(ds::CIRCLE).enabled(self.nav.can_forward()).glyph(20.0).show(ui, fwd).clicked() {
            self.forward();
        }

        // Windows/Linux'ta sağ üstte pencere düğmeleri var; onlara yer bırak.
        let right = bar.right() - if cfg!(target_os = "macos") { ds::GUTTER } else { 150.0 };
        let avatar = Rect::from_center_size(pos2(right - d / 2.0, y), Vec2::splat(d));
        let panel = Rect::from_center_size(pos2(avatar.left() - ds::S3 - d / 2.0, y), Vec2::splat(d));
        let lock = Rect::from_center_size(pos2(panel.left() - ds::S3 - d / 2.0, y), Vec2::splat(d));

        let private = self.engine.state.lock().unwrap().private_session;
        let tip = if private { "Gizli oturum açık: dinlediklerin geçmişe yazılmıyor" } else { "Gizli oturumu aç" };
        if IconButton::new(if private { Icon::Lock } else { Icon::Unlock }, "Gizli oturum")
            .tip(tip)
            .circle(ds::CIRCLE)
            .fg(if private { ds::GREEN } else { ds::ICON })
            .glyph(20.0)
            .show(ui, lock)
            .clicked()
        {
            self.engine.send(Cmd::SetPrivate(!private));
        }
        // Panel sığıyorsa sütunu, sığmıyorsa çekmeceyi açıp kapatır.
        let dockable = self.shell.dockable;
        let open = if dockable { self.show_activity } else { self.drawer_open };
        if IconButton::new(Icon::Friends, "Etkinlik paneli")
            .tip(if open { "Etkinlik panelini kapat" } else { "Etkinlik panelini aç" })
            .circle(if open { ds::ACTIVE } else { ds::CIRCLE })
            .fg(if open { ds::TEXT } else { ds::ICON })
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

        // Profil: fotoğraf; tıklayınca hesap menüsü.
        let (name, img) = self.profile();
        let resp = kit::click(ui, avatar, "profil", "Profil menüsü").on_hover_text(&name);
        let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
        ui.painter().circle_filled(avatar.center(), d / 2.0, ds::mix(ds::CIRCLE, ds::HOVER, hover));
        if img.is_some() {
            self.person_avatar(ui, img.as_deref(), avatar.center(), d / 2.0 - 5.0);
        } else {
            icons::paint_at(ui.painter(), avatar.center(), 20.0, Icon::User, ds::ICON);
        }
        kit::focus_ring(ui, &resp, avatar, d / 2.0);
        crate::ui::kit::menu::animated(egui::Popup::menu(&resp).align(egui::RectAlign::BOTTOM_END).gap(ds::S2), &resp, |ui| self.account_menu(ui, &name));
    }

    fn account_menu(&mut self, ui: &mut egui::Ui, name: &str) {
        ui.set_min_width(250.0);
        let (sp, sc, sc_user) = {
            let st = self.engine.state.lock().unwrap();
            (st.spotify.clone(), st.soundcloud.clone(), st.sc_user.clone())
        };
        let (r, _) = ui.allocate_exact_size(vec2(250.0, 40.0), egui::Sense::hover());
        kit::text(ui, r.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, name, ds::title_bold(), ds::TEXT, 230.0);
        let status = |c: &Conn| match c {
            Conn::Ready => ("bağlı", ds::GREEN),
            Conn::Connecting => ("bağlanıyor…", ds::WARN),
            Conn::Failed(_) => ("bağlanamadı", ds::DANGER),
            Conn::LoggedOut => ("giriş yapılmadı", ds::TEXT3),
        };
        for (svc, c, who) in [("Spotify", &sp, None), ("SoundCloud", &sc, sc_user.as_ref().map(|u| u.0.clone()))] {
            let (r, _) = ui.allocate_exact_size(vec2(250.0, 24.0), egui::Sense::hover());
            let (st, col) = status(c);
            ui.painter().circle_filled(pos2(r.left() + 14.0, r.center().y), 4.0, col);
            let line = match who {
                Some(w) => format!("{svc} · {w} · {st}"),
                None => format!("{svc} · {st}"),
            };
            kit::text(ui, pos2(r.left() + 26.0, r.center().y), Align2::LEFT_CENTER, &line, ds::small(), ds::TEXT2, 220.0);
        }
        ui.add_space(6.0);
        if menu::item(ui, Icon::User, "Profilim").clicked() {
            self.go(Route::Profile);
            ui.close();
        }
        if menu::item(ui, Icon::Stats, "İstatistiklerin").clicked() {
            self.go(Route::Stats);
            ui.close();
        }
        if menu::item(ui, Icon::Settings, "Ayarlar").clicked() {
            self.go(Route::Settings);
            ui.close();
        }
        if menu::item(ui, Icon::Queue, "Kuyruk").clicked() {
            self.go(Route::Queue);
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
