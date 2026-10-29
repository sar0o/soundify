//! Bildirimler: oynatıcının hemen üstünde, içerik alanının ortasında yığılır. Motorun ve
//! arayüzün bildirimleri aynı kuyruktan (`State::toasts`) gelir.
//!
//! Her bildirim aşağıdan hafif yaylanarak girer, süresi dolunca solup aşağı kayarak çıkar;
//! diğerleri boşalan yere yumuşakça kayar (üst üste binmez). Üzerine gelince süre durur,
//! tıklayınca kapanır; "Geri al" / "Aç" düğmesi varsa işi görür. Altındaki ince çizgi kalan
//! süreyi gösterir.

use eframe::egui::{self, Align2, Color32, Rect, Sense, Stroke, pos2, vec2};

use super::{galley, label};
use crate::{
    engine::{Cmd, TOAST_EXIT, ToastAction, ToastKind},
    icons::{self, Icon},
    ui::{App, Route, ds},
};

/// Giriş animasyonu (sn).
const ENTER: f32 = 0.34;
const H: f32 = 48.0;
const GAP: f32 = 10.0;

/// Hafif aşan yay (giriş): 0→1, ortada ~%6 taşar.
fn back_out(t: f32) -> f32 {
    let c1 = 1.4;
    let c3 = c1 + 1.0;
    let x = t - 1.0;
    1.0 + c3 * x * x * x + c1 * x * x
}

fn cubic_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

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
        let mut hold = None;
        let mut dismiss = None;
        let mut act = None;
        // En yeni en altta.
        for t in toasts.iter().rev() {
            let age = t.at.elapsed().as_secs_f32();
            let ttl = t.ttl().as_secs_f32();
            let raw_in = if reduced { 1.0 } else { (age / ENTER).min(1.0) };
            let raw_out = if age <= ttl { 1.0 } else if reduced { 0.0 } else { 1.0 - ((age - ttl) / exit_s).min(1.0) };
            if raw_out <= 0.0 {
                continue;
            }
            animating |= raw_in < 1.0 || raw_out < 1.0;
            let fade = cubic_out(raw_in) * cubic_out(raw_out);
            let (icon, col) = match t.kind {
                ToastKind::Success => (Icon::CheckCircle, ds::GREEN),
                ToastKind::Error => (Icon::Warning, ds::DANGER),
                ToastKind::Info => (Icon::Info, ds::TEXT2),
            };
            let max_w = (area.width() - 48.0).min(560.0);
            let action_g = t.action.as_ref().map(|(l, _)| galley(&ui, l, ds::title_bold(), ds::GREEN, 120.0));
            let aw = action_g.as_ref().map_or(0.0, |g| g.size().x + 28.0);
            let g = galley(&ui, &t.text, ds::body(), ds::TEXT, max_w - 64.0 - aw);
            let size = vec2(g.size().x + 60.0 + aw + if aw > 0.0 { 4.0 } else { 0.0 }, H);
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
            let sh = egui::Shadow { offset: [0, 10], blur: 28, spread: 0, color: Color32::from_black_alpha((150.0 * fade) as u8) };
            painter.add(sh.as_shape(rect, egui::CornerRadius::same(16)));
            let resp = ui.interact(rect, egui::Id::NULL.with(("bildirim", t.id)), if raw_out >= 1.0 { Sense::click() } else { Sense::hover() });
            label(&resp, egui::Role::Alert, &t.text);
            let hovered = resp.hovered() && raw_out >= 1.0;
            let hov = ds::anim(&ctx, resp.id.with("h"), hovered, ds::FAST);
            painter.rect_filled(rect, 16.0, a(ds::mix(Color32::from_rgb(38, 38, 41), Color32::from_rgb(48, 48, 52), hov)));
            painter.rect_stroke(rect, 16.0, Stroke::new(1.0, a(Color32::from_white_alpha(16))), egui::StrokeKind::Inside);
            // Sol: türün ikonu, renkli halka içinde.
            let ic = pos2(rect.left() + 26.0 * scale, rect.center().y);
            painter.circle_filled(ic, 13.0 * scale, a(col.gamma_multiply(0.18)));
            icons::paint_at(painter, ic, 16.0 * scale, icon, a(col));
            painter.galley(pos2(rect.left() + 48.0 * scale, rect.center().y - g.size().y / 2.0), g, a(ds::TEXT));
            // Sağ: düğme.
            if let (Some(ag), Some((name, action))) = (action_g, &t.action) {
                let br = Rect::from_min_max(pos2(rect.right() - aw - 6.0, rect.top() + 7.0), pos2(rect.right() - 7.0, rect.bottom() - 7.0));
                let b = ui.interact(br, egui::Id::NULL.with(("bildirim-dugme", t.id)), if raw_out >= 1.0 { Sense::click() } else { Sense::hover() });
                label(&b, egui::Role::Button, name);
                let bh = ds::anim(&ctx, b.id.with("h"), b.hovered(), ds::FAST);
                painter.rect_filled(br, 11.0, a(ds::GREEN.gamma_multiply(0.10 + 0.14 * bh)));
                painter.galley(Align2::CENTER_CENTER.anchor_size(br.center(), ag.size()).min, ag, a(ds::GREEN));
                if b.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    hold = Some(t.id);
                }
                if b.clicked() {
                    act = Some((t.id, action.clone()));
                }
            }
            // Kalan süre: alt kenarda incelen çizgi (üzerinde durulurken durur).
            if raw_out >= 1.0 && !reduced {
                let left = (1.0 - age / ttl).clamp(0.0, 1.0);
                let line = Rect::from_min_size(pos2(rect.left() + 16.0, rect.bottom() - 3.0), vec2((rect.width() - 32.0) * left, 2.0));
                painter.rect_filled(line, 1.0, a(col.gamma_multiply(0.45)));
                animating = true;
            }
            if hovered {
                hold = Some(t.id);
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() && act.is_none() {
                dismiss = Some(t.id);
            }
            // Girerken yuvası da büyür: üsttekiler yeni gelen için yukarı kayar.
            let slot = if raw_out < 1.0 { cubic_out(raw_out) } else { cubic_out((raw_in * 1.6).min(1.0)) };
            stack += (H + GAP) * slot;
        }
        if hold.is_some() || dismiss.is_some() || act.is_some() {
            let mut st = self.engine.state.lock().unwrap();
            for t in st.toasts.iter_mut() {
                if Some(t.id) == hold {
                    t.hold();
                }
                if Some(t.id) == dismiss || act.as_ref().is_some_and(|(id, _)| *id == t.id) {
                    t.dismiss();
                }
            }
        }
        if let Some((_, a)) = act {
            self.toast_action(a);
        }
        if animating {
            // Kalan süre çizgisi için 30 kare/sn yeter; giriş/çıkışta tam hız.
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        } else if let Some(next) = toasts.iter().filter(|t| t.alive()).map(|t| t.ttl().saturating_sub(t.at.elapsed())).min() {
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
