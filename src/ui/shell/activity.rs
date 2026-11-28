//! Sağdaki "Etkinlik" paneli: şu an çalan parça (gerçek ilerleme halkasıyla), Spotify arkadaş
//! etkinliği (servisin kendi listesi) ve dinleme geçmişi. Geniş pencerede sütun, dar pencerede
//! içeriğin üstünde açılan çekmece.

use eframe::egui::{self, Align2, Color32, Key, Rect, Sense, Stroke, Vec2, pos2, vec2};

use crate::{
    engine::{Cmd, Conn},
    icons::{self, Icon},
    model::{ListId, Track},
    ui::{
        App,
        data::fmt_ago,
        ds,
        kit::{self, button::IconButton, menu::Pick, track::equalizer},
    },
};

const ROW: f32 = 84.0;

impl App {
    /// `t`: açılma oranı (0..1); kayarken panel saydamlaşır, çekmecenin karartması da onunla gelir.
    pub(crate) fn activity(&mut self, ui: &mut egui::Ui, panel: Rect, drawer: bool, t: f32) {
        let layer = if drawer { egui::Order::Foreground } else { egui::Order::Middle };
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(panel.expand(40.0)).layer_id(egui::LayerId::new(layer, egui::Id::NULL.with("etkinlik-katman"))));
        let ui = &mut ui;
        // Pencerenin sağ kenarından dışarı taşan kısım çizilmez (kayma animasyonu).
        ui.set_clip_rect(Rect::from_min_max(pos2(self.shell.main.left(), 0.0), ui.ctx().content_rect().max));
        if drawer {
            // Çekmece: arkadaki içerik kararır; dışarı tıklamak ya da Esc kapatır.
            let screen = ui.ctx().content_rect();
            let scrim = Rect::from_min_max(pos2(self.shell.main.left(), self.shell.topbar.bottom()), pos2(screen.right(), self.shell.player.top()));
            ui.painter().rect_filled(scrim, 0.0, Color32::from_black_alpha((110.0 * t) as u8));
            let s = ui.interact(scrim, ui.make_persistent_id("etkinlik-perde"), Sense::click());
            if (s.clicked() && !panel.contains(s.interact_pointer_pos().unwrap_or_default())) || ui.input(|i| i.key_pressed(Key::Escape)) {
                self.drawer_open = false;
            }
        }
        ui.set_opacity(t.clamp(0.0, 1.0).powf(0.7));
        // Panel zemini tıklamayı yutar (alttaki kart açılmasın).
        ui.interact(panel, ui.make_persistent_id("etkinlik-zemin"), Sense::click());
        kit::shadow(ui, panel, ds::r_xl(), 36, [0, 12], Color32::from_black_alpha(150));
        ui.painter().rect_filled(panel, ds::r_xl(), ds::panel());
        kit::text(ui, panel.min + vec2(ds::S6, 34.0), Align2::LEFT_CENTER, t!("etkinlik.baslik"), ds::h2(), ds::text(), panel.width());
        let close = Rect::from_center_size(pos2(panel.right() - 30.0, panel.top() + 34.0), Vec2::splat(30.0));
        if IconButton::new(Icon::Close, t!("etkinlik.kapat")).fg(ds::text2()).glyph(18.0).show(ui, close).clicked() {
            if drawer { self.drawer_open = false } else { self.set_activity(false) }
        }
        let refresh = Rect::from_center_size(pos2(close.left() - 22.0, close.center().y), Vec2::splat(30.0));
        let angle = self.refresh_angle(ui, refresh);
        if IconButton::new(Icon::Refresh, t!("etkinlik.yenile")).fg(ds::text2()).glyph(17.0).rotate(angle).show(ui, refresh).clicked() {
            self.engine.send(Cmd::LoadFriends);
            self.engine.send(Cmd::LoadList(ListId::Recent));
            self.refresh_spin = Some((ui.input(|i| i.time), None));
        }

        let now = self.now();
        let friends = self.friends();
        let sp_ready = matches!(self.engine.state.lock().unwrap().spotify, Conn::Ready);
        let (recent, _, _) = self.tracks_of(&ListId::Recent);
        self.want_meta(recent.iter().take(20));
        let inner = Rect::from_min_max(panel.min + vec2(ds::S3, 64.0), panel.max - vec2(ds::S3, ds::S3));
        let now_ms = chrono::Utc::now().timestamp_millis();
        let mut play_friend = None;
        let mut play_hist = None;
        let mut open_now = false;
        let mut menu_pick: Option<usize> = None;
        // Panel açılırken kartlar sırayla, hafifçe sağdan gelir (kayma oranından türetilir).
        let reduced = ds::reduced(ui.ctx());
        let stagger = |n: usize| -> f32 {
            if reduced {
                return 0.0;
            }
            let k = (t * 1.6 - n as f32 * 0.07).clamp(0.0, 1.0);
            (1.0 - k).powi(3)
        };
        let mut n_card = 0usize;
        kit::vscroll(ui, inner, "etkinlik", |ui| {
            let w = inner.width() - 4.0;
            if let Some(t) = &now.track {
                heading(ui, w, t!("etkinlik.simdi_caliyor"));
                let (r, resp) = kit::alloc(ui, vec2(w, ROW));
                let r = r.translate(vec2(28.0 * stagger(n_card), 0.0));
                n_card += 1;
                kit::label(&resp, egui::Role::Button, t!("oynatici.simdi_ac"));
                self.entry_bg(ui, r, &resp);
                let c = pos2(r.left() + 46.0, r.center().y);
                ui.painter().circle_stroke(c, 31.0, Stroke::new(2.5, kit::with_alpha(ds::green(), 45)));
                ring(ui, c, 31.0, now.frac(), ds::green(), 2.5);
                self.avatar(ui, now.art.as_deref().or(t.artwork.as_deref()), c, 26.0);
                let ctx = now.context.as_ref().map(|c| c.name.clone()).unwrap_or_else(|| t.source.label().to_string());
                self.entry_text(ui, r, t, Icon::Playlist, &ctx, if now.playing { Tail::Eq } else { Tail::None });
                if resp.on_hover_text(t!("etkinlik.simdi_caliyor")).clicked() {
                    open_now = true;
                }
            }
            if sp_ready || !friends.is_empty() {
                heading(ui, w, t!("etkinlik.arkadaslar"));
                if friends.is_empty() {
                    note(ui, w, t!("etkinlik.arkadas_bos"));
                }
                for (i, f) in friends.iter().take(10).enumerate() {
                    let (r, resp) = kit::alloc(ui, vec2(w, ROW));
                    let r = r.translate(vec2(28.0 * stagger(n_card), 0.0));
                    n_card += 1;
                    kit::label(&resp, egui::Role::Button, &t!("etkinlik.dinliyor", ad = f.name, parca = f.track));
                    self.entry_bg(ui, r, &resp);
                    let c = pos2(r.left() + 46.0, r.center().y);
                    self.avatar(ui, f.image.as_deref().or(f.cover.as_deref()), c, 28.0);
                    let live = now_ms - f.at < 10 * 60 * 1000;
                    if live {
                        ui.painter().circle_filled(c + vec2(20.0, 20.0), 7.0, ds::panel());
                        ui.painter().circle_filled(c + vec2(20.0, 20.0), 4.5, ds::green());
                    }
                    let t = Track { title: f.track.clone(), artist: f.artist.clone(), ..Track::stub(crate::model::Source::Spotify, f.track_id.clone()) };
                    let ctx = if f.context.is_empty() { f.name.clone() } else { format!("{} · {}", f.name, f.context) };
                    self.entry_text(ui, r, &t, Icon::User, &ctx, if live { Tail::Text(t!("bicim.simdi").into()) } else { Tail::Text(fmt_ago(f.at)) });
                    if resp.on_hover_text(t!("etkinlik.bunu_cal")).clicked() {
                        play_friend = Some(i);
                    }
                }
            }
            heading(ui, w, t!("etkinlik.gecmis"));
            if recent.is_empty() {
                note(ui, w, t!("etkinlik.gecmis_bos"));
            }
            for (i, t) in recent.iter().take(20).enumerate() {
                let (r, resp) = kit::alloc(ui, vec2(w, ROW));
                let r = r.translate(vec2(28.0 * stagger(n_card), 0.0));
                n_card += 1;
                kit::label(&resp, egui::Role::Button, &t.title);
                self.entry_bg(ui, r, &resp);
                let c = pos2(r.left() + 46.0, r.center().y);
                self.avatar(ui, t.artwork.as_deref(), c, 28.0);
                let ctx = if t.album.is_empty() { t.source.label().to_string() } else { t.album.clone() };
                let when = t.added_at.map(fmt_ago).unwrap_or_default();
                self.entry_text(ui, r, t, Icon::Disc, &ctx, Tail::Text(when));
                if self.track_menu(&resp, t, &[]) == Some(Pick::PlayNow) {
                    menu_pick = Some(i);
                }
                if resp.clicked() {
                    play_hist = Some(i);
                }
            }
            ui.add_space(ds::S2);
        });
        if open_now {
            self.open_now_playing();
        }
        if let Some(i) = play_friend {
            self.play_friend(&friends[i]);
        }
        if let Some(i) = play_hist.or(menu_pick) {
            self.engine.send(Cmd::PlayFrom(ListId::Recent, i));
        }
    }

    /// Yenile simgesinin açısı: üzerine gelince hafifçe geri çekilir (dönecek gibi); tıklanınca
    /// yükleme sürdükçe döner ve tam turda yumuşakça durur (en az bir tur).
    fn refresh_angle(&mut self, ui: &egui::Ui, rect: Rect) -> f32 {
        const TURN: f64 = 0.7;
        let now = ui.input(|i| i.time);
        let hover = ds::anim(ui.ctx(), egui::Id::NULL.with("yenile-egil"), ui.rect_contains_pointer(rect) && self.refresh_spin.is_none(), ds::MED);
        let Some((start, end)) = self.refresh_spin else { return -0.45 * hover };
        let loading = self.engine.state.lock().unwrap().friends_loading;
        let el = now - start;
        let end = end.or_else(|| (!loading && el >= 0.3).then(|| start + (el / TURN).ceil().max(1.0) * TURN));
        if ds::reduced(ui.ctx()) || end.is_some_and(|e| now >= e) {
            self.refresh_spin = None;
            return 0.0;
        }
        self.refresh_spin = Some((start, end));
        crate::ui::ds::tick(ui.ctx());
        // Son tur yavaşlayarak biter.
        let turns = el / TURN;
        let eased = match end {
            Some(e) if e - now < TURN => {
                let last = (e - start) / TURN - 1.0;
                let f = ((turns - last) as f32).clamp(0.0, 1.0);
                // Hızı sıçratmadan yavaşla: g(0)=0, g(1)=1, g'(0)=1, g'(1)=0.
                last as f32 + f + f * f - f * f * f
            }
            _ => turns as f32,
        };
        eased * std::f32::consts::TAU
    }

    fn entry_bg(&self, ui: &egui::Ui, r: Rect, resp: &egui::Response) {
        let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.context_menu_opened(), ds::FAST);
        ui.painter().rect_filled(r.shrink2(vec2(0.0, 4.0)), ds::r_l(), ds::mix(ds::item(), ds::hover(), hover));
        kit::focus_ring(ui, resp, r.shrink2(vec2(0.0, 4.0)), ds::r_l());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }

    /// Kartın metinleri: kalın başlık, gri sanatçı, ikonlu bağlam satırı ve sağda kuyruk
    /// (çalıyor çubukları ya da zaman).
    fn entry_text(&self, ui: &egui::Ui, r: Rect, t: &Track, icon: Icon, ctx: &str, tail: Tail) {
        let tx = r.left() + 88.0;
        // Sağdaki zaman ("3 gün önce") ölçülür: başlık ona hiç değmeden kısalır.
        let tail_w = match &tail {
            Tail::Eq => 30.0,
            Tail::Text(s) if !s.is_empty() => kit::galley(ui, s, ds::tiny(), ds::text2(), 120.0).size().x + 14.0,
            _ => 8.0,
        };
        let tw = r.right() - tx - tail_w - 10.0;
        let title = if t.is_loaded() || !t.title.is_empty() { t.title.as_str() } else { "…" };
        kit::text(ui, pos2(tx, r.center().y - 21.0), Align2::LEFT_TOP, title, ds::title_bold(), ds::text(), tw);
        kit::text(ui, pos2(tx, r.center().y - 1.0), Align2::LEFT_TOP, &t.artist, ds::small(), ds::text2(), tw);
        icons::paint_at(ui.painter(), pos2(tx + 7.0, r.center().y + 25.0), 13.0, icon, ds::text2());
        kit::text(ui, pos2(tx + 18.0, r.center().y + 25.0), Align2::LEFT_CENTER, ctx, ds::tiny(), ds::text2(), tw - 18.0);
        match tail {
            Tail::Eq => equalizer(ui, Rect::from_center_size(pos2(r.right() - 22.0, r.center().y), Vec2::splat(14.0)), true),
            Tail::Text(s) => {
                kit::text(ui, pos2(r.right() - 14.0, r.center().y - 19.0), Align2::RIGHT_TOP, &s, ds::tiny(), ds::text2(), 120.0);
            }
            Tail::None => {}
        }
    }
}

enum Tail {
    Eq,
    Text(String),
    None,
}

fn heading(ui: &mut egui::Ui, w: f32, s: &str) {
    ui.add_space(ds::S2);
    let r = kit::space(ui, vec2(w, 30.0));
    kit::text(ui, r.left_center() + vec2(ds::S2, 0.0), Align2::LEFT_CENTER, s, ds::h3(), ds::text(), w);
}

fn note(ui: &mut egui::Ui, w: f32, s: &str) {
    let r = kit::space(ui, vec2(w, 44.0));
    kit::text_wrapped(ui, r.min + vec2(ds::S2, 4.0), s, ds::small(), ds::text2(), w - 16.0, 2);
}

/// Kısmi halka (gerçek çalma ilerlemesi): saat 12'den başlar.
fn ring(ui: &egui::Ui, c: egui::Pos2, r: f32, frac: f32, color: Color32, width: f32) {
    let n = 64;
    let end = frac.clamp(0.0, 1.0) * std::f32::consts::TAU;
    if end <= 0.0 {
        return;
    }
    let pts: Vec<egui::Pos2> = (0..=n)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + end * i as f32 / n as f32;
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    ui.painter().add(egui::Shape::line(pts, Stroke::new(width, color)));
}
