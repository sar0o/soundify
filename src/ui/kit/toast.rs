//! Bildirimler: oynatıcının hemen üstünde, içerik alanının ortasında yığılır. Motorun ve
//! arayüzün bildirimleri aynı kuyruktan (`State::toasts`) gelir.
//!
//! Her bildirim aşağıdan yaylanarak girer, süresi dolunca solup aşağı kayarak çıkar;
//! diğerleri boşalan yere yumuşakça kayar (üst üste binmez). Üzerine gelince süre durur
//! (sıfırlanmaz; bırakınca kaldığı yerden işler), tıklayınca kapanır; "Geri al" / "Aç" düğmesi
//! varsa işi görür.

use eframe::egui::{self, Align2, Color32, Rect, Sense, Stroke, pos2, vec2};

use super::{galley, label};
use crate::{
    engine::{Cmd, TOAST_EXIT, ToastAction, ToastKind},
    icons::{self, Icon},
    ui::{App, Route, ds},
};

/// Giriş animasyonu (sn).
const ENTER: f32 = 0.34;
const H: f32 = 52.0;
const GAP: f32 = 10.0;
const R: f32 = 18.0;

/// Hafif aşan yay (giriş): 0→1, ortada ~%6 taşar.
fn back_out(t: f32) -> f32 {
    let c1 = 1.4;
    let c3 = c1 + 1.0;
    let x = t - 1.0;
    1.0 + c3 * x * x * x + c1 * x * x
}

use crate::ui::anim::cubic_out;

impl App {
    /// `area`: içerik alanı (bildirimler alt kenarının ortasına yerleşir).
    pub(crate) fn toasts(&mut self, ui: &mut egui::Ui, area: Rect) {
        let toasts = self.engine.state.lock().unwrap().toasts.clone();
        if toasts.is_empty() {
            return;
        }
        let ctx = ui.ctx().clone();
        let reduced = ds::reduced(&ctx);
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("bildirimler"));
        let ui = ui.new_child(egui::UiBuilder::new().layer_id(layer).max_rect(area));
        let exit_s = TOAST_EXIT.as_secs_f32();
        let mut stack = 0.0;
        let mut animating = false;
        let mut held = Vec::new();
        let mut dismiss = None;
        let mut act = None;
        // En yeni en altta.
        for t in toasts.iter().rev() {
            let age = t.age().as_secs_f32();
            let ttl = t.ttl().as_secs_f32();
            let raw_in = if reduced { 1.0 } else { (age / ENTER).min(1.0) };
            let raw_out = if age <= ttl { 1.0 } else if reduced { 0.0 } else { 1.0 - ((age - ttl) / exit_s).min(1.0) };
            if raw_out <= 0.0 {
                continue;
            }
            animating |= raw_in < 1.0 || raw_out < 1.0;
            let fade = cubic_out(raw_in) * cubic_out(raw_out);
            let (icon, col) = match t.kind {
                ToastKind::Success => (Icon::CheckCircle, ds::green()),
                ToastKind::Error => (Icon::Warning, ds::danger()),
                ToastKind::Info => (Icon::Info, ds::text2()),
            };
            let max_w = (area.width() - 48.0).min(560.0);
            let action_g = t.action.as_ref().map(|(l, _)| galley(&ui, l, ds::title_bold(), ds::green(), 120.0));
            let aw = action_g.as_ref().map_or(0.0, |g| g.size().x + 28.0);
            let g = galley(&ui, &t.text, ds::body(), ds::text(), max_w - 64.0 - aw);
            let size = vec2(g.size().x + 72.0 + aw + if aw > 0.0 { 4.0 } else { 0.0 }, H);
            // Yığındaki yeri yumuşakça değişir (alttaki çıkınca üsttekiler iner).
            let y = ctx.animate_value_with_time(egui::Id::NULL.with(("bildirim-y", t.id)), stack, if reduced { 0.0 } else { 0.22 });
            animating |= (y - stack).abs() > 0.5;
            // Giriş: aşağıdan yaylanarak; çıkış: aşağı kayıp küçülerek.
            let lift = (1.0 - back_out(raw_in)) * 22.0 + (1.0 - cubic_out(raw_out)) * 12.0;
            let bump = t.bumped.map_or(0.0, |b| {
                let s = b.elapsed().as_secs_f32() / 0.3;
                if s < 1.0 {
                    animating = true;
                    (s * std::f32::consts::PI).sin() * 0.035
                } else {
                    0.0
                }
            });
            let scale = 0.92 + 0.08 * fade + bump;
            let center = pos2(area.center().x, area.bottom() - ds::S4 - y - H / 2.0 + lift);
            let rect = Rect::from_center_size(center, size * scale);
            let a = |c: Color32| c.gamma_multiply(fade);
            let painter = ui.painter();
            let sh = egui::Shadow { offset: [0, 12], blur: 32, spread: 0, color: Color32::from_black_alpha((120.0 * fade) as u8) };
            painter.add(sh.as_shape(rect, egui::CornerRadius::same(R as u8)));
            let resp = ui.interact(rect, egui::Id::NULL.with(("bildirim", t.id)), if raw_out >= 1.0 { Sense::click() } else { Sense::hover() });
            label(&resp, egui::Role::Alert, &t.text);
            let hovered = resp.hovered() && raw_out >= 1.0;
            let hov = ds::anim(&ctx, resp.id.with("h"), hovered, ds::FAST);
            // Yüzey: menülerle aynı zemin, üstte ince ışık; türün rengi solda hafif bir parıltı.
            painter.rect_filled(rect, R, a(ds::mix(ds::popup(), ds::hover(), 0.4 + 0.6 * hov)));
            let glow = Rect::from_min_max(rect.min, pos2(rect.left() + rect.height() * 2.2, rect.bottom()));
            super::round_gradient(&ui, glow, R, a(col.gamma_multiply(0.16)), Color32::TRANSPARENT, false);
            painter.rect_stroke(rect, R, Stroke::new(1.0, a(ds::veil(18))), egui::StrokeKind::Inside);
            // Sol: türün ikonu, yuvarlatılmış kare rozet içinde.
            let ic = pos2(rect.left() + 28.0 * scale, rect.center().y);
            let badge = Rect::from_center_size(ic, vec2(30.0, 30.0) * scale);
            painter.rect_filled(badge, 10.0 * scale, a(col.gamma_multiply(0.2)));
            icons::paint_at(painter, ic, 17.0 * scale, icon, a(col));
            painter.galley_with_override_text_color(pos2(rect.left() + 54.0 * scale, rect.center().y - g.size().y / 2.0), g, a(ds::text()));
            // Sağ: düğme (hap).
            if let (Some(ag), Some((name, action))) = (action_g, &t.action) {
                let br = Rect::from_min_max(pos2(rect.right() - aw - 6.0, rect.top() + 9.0), pos2(rect.right() - 9.0, rect.bottom() - 9.0));
                let b = ui.interact(br, egui::Id::NULL.with(("bildirim-dugme", t.id)), if raw_out >= 1.0 { Sense::click() } else { Sense::hover() });
                label(&b, egui::Role::Button, name);
                let bh = ds::anim(&ctx, b.id.with("h"), b.hovered(), ds::FAST);
                painter.rect_filled(br, br.height() / 2.0, a(ds::green().gamma_multiply(0.12 + 0.16 * bh)));
                painter.galley_with_override_text_color(Align2::CENTER_CENTER.anchor_size(br.center(), ag.size()).min, ag, a(ds::green()));
                if b.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if b.clicked() {
                    act = Some((t.id, action.clone()));
                }
            }
            if hovered {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            held.push((t.id, hovered));
            if resp.clicked() && act.is_none() {
                dismiss = Some(t.id);
            }
            // Girerken yuvası da büyür: üsttekiler yeni gelen için yukarı kayar.
            let slot = if raw_out < 1.0 { cubic_out(raw_out) } else { cubic_out((raw_in * 1.6).min(1.0)) };
            stack += (H + GAP) * slot;
        }
        {
            let mut st = self.engine.state.lock().unwrap();
            for t in st.toasts.iter_mut() {
                // Üzerinde durulan bildirimin süresi durur; bırakılınca kaldığı yerden sürer.
                t.set_held(held.iter().any(|&(id, on)| on && id == t.id));
                if Some(t.id) == dismiss || act.as_ref().is_some_and(|(id, _)| *id == t.id) {
                    t.dismiss();
                }
            }
        }
        if let Some((_, a)) = act {
            self.toast_action(a);
        }
        if animating {
            crate::ui::ds::tick(&ctx);
        } else if let Some(next) = toasts.iter().filter(|t| t.alive() && t.held.is_none()).map(|t| t.ttl().saturating_sub(t.age())).min() {
            ctx.request_repaint_after(next);
        }
    }

    /// Bildirim düğmesinin işi.
    pub(crate) fn toast_action(&mut self, a: ToastAction) {
        match a {
            ToastAction::Like(t) => self.engine.send(Cmd::ToggleLike(t)),
            ToastAction::LocalInsert { id, index, track } => self.engine.send(Cmd::InsertLocal { id, index, track }),
            ToastAction::SpotifyInsert { uri, raw_index, track } => self.engine.send(Cmd::InsertSpotify { uri, raw_index, track }),
            ToastAction::Requeue(t) => self.engine.send(Cmd::PlayNext(t)),
            ToastAction::Open(id) => self.go(Route::List(id)),
            ToastAction::UnhideArtist(key, name) => self.engine.send(Cmd::HideArtist(key, name, false)),
            ToastAction::RestoreQueue(t) => self.engine.send(Cmd::RestoreQueue(t)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn springs_end_where_they_should() {
        assert!((back_out(1.0) - 1.0).abs() < 1e-5 && back_out(0.0).abs() < 1e-5);
        assert!((0..=10).map(|i| back_out(i as f32 / 10.0)).fold(0.0f32, f32::max) <= 1.08, "yay en fazla ~%8 taşmalı");
        assert!((cubic_out(1.0) - 1.0).abs() < 1e-6);
    }
}
