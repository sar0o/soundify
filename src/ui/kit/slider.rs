//! Kaydırıcılar: çalma ilerlemesi (sürüklerken önizleme, bırakınca atlar) ve ses.
//! İkisi de klavyeyle (odaktayken ←/→) kullanılabilir.

use eframe::egui::{self, Align2, Color32, Key, Rect, Response, Sense, pos2, vec2};

use super::{focus_ring, label};
use crate::{
    engine::Cmd,
    model::fmt_duration,
    ui::{App, data::Now, ds},
};

/// Çizgi kaydırıcı. Dönüş: (yanıt, bu karede seçilen değer). Üzerine gelince kalınlaşır,
/// tutamaç belirir ve imleçle doldurulmuş kısım arası açık renkle önizlenir.
#[allow(clippy::too_many_arguments)]
pub(crate) fn line(ui: &egui::Ui, rect: Rect, id: impl egui::AsIdSalt, name: &str, frac: f32, fill: Color32, thickness: f32, step: f32) -> (Response, Option<f32>) {
    let hit = rect.expand2(vec2(6.0, (18.0 - rect.height()).max(0.0) / 2.0 + 4.0));
    let resp = ui.interact(hit, ui.scope_id().with(("kaydirici", id)), Sense::click_and_drag());
    label(&resp, egui::Role::Slider, name);
    let active = resp.hovered() || resp.dragged();
    let hover = ds::anim(ui.ctx(), resp.id.with("h"), active, ds::FAST);
    let th = thickness + 2.0 * hover;
    let bar = Rect::from_center_size(rect.center(), vec2(rect.width(), th));
    let f = frac.clamp(0.0, 1.0);
    ui.painter().rect_filled(bar, th / 2.0, ds::track());
    // İmlecin olduğu yere kadar açık önizleme (sürüklemiyorken).
    if resp.hovered()
        && !resp.dragged()
        && let Some(p) = resp.hover_pos()
    {
        let hx = p.x.clamp(bar.left(), bar.right());
        if hx > bar.left() + bar.width() * f {
            ui.painter().rect_filled(Rect::from_min_max(bar.min, pos2(hx, bar.bottom())), th / 2.0, ds::veil(46));
        }
    }
    let filled = Rect::from_min_max(bar.min, pos2(bar.left() + bar.width() * f, bar.bottom()));
    ui.painter().rect_filled(filled, th / 2.0, if hover > 0.0 { ds::mix(fill, ds::green(), hover) } else { fill });
    if hover > 0.01 {
        let knob = pos2(filled.right(), bar.center().y);
        ui.painter().circle_filled(knob + vec2(0.0, 1.0), 7.0 * hover, Color32::from_black_alpha(90));
        ui.painter().circle_filled(knob, (6.0 + if resp.dragged() { 1.5 } else { 0.0 }) * hover, ds::text());
    }
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    focus_ring(ui, &resp, bar, th / 2.0);
    let mut out = None;
    if (resp.dragged() || resp.clicked())
        && let Some(p) = resp.interact_pointer_pos()
    {
        out = Some(((p.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0));
    }
    if resp.has_focus() {
        let (l, r) = ui.input(|i| (i.key_pressed(Key::ArrowLeft), i.key_pressed(Key::ArrowRight)));
        if l || r {
            out = Some((f + if r { step } else { -step }).clamp(0.0, 1.0));
        }
    }
    (resp, out)
}

/// Kaydırıcının üstünde süzülen küçük balon (imlecin olduğu an, ses yüzdesi).
pub(crate) fn bubble(ui: &egui::Ui, anchor: egui::Pos2, text_s: &str) {
    let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::NULL.with("kaydirici-balon"));
    let painter = ui.ctx().layer_painter(layer);
    let g = super::galley(ui, text_s, ds::time(), ds::text(), 120.0);
    let r = Rect::from_center_size(anchor - vec2(0.0, 16.0), g.size() + vec2(16.0, 10.0));
    painter.add(egui::Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha(140) }.as_shape(r, egui::CornerRadius::same(7)));
    painter.rect_filled(r, 7.0, ds::popup());
    painter.rect_stroke(r, 7.0, egui::Stroke::new(1.0, ds::veil(18)), egui::StrokeKind::Inside);
    let tip = [pos2(anchor.x - 5.0, r.bottom() - 0.5), pos2(anchor.x + 5.0, r.bottom() - 0.5), pos2(anchor.x, r.bottom() + 5.0)];
    painter.add(egui::Shape::convex_polygon(tip.to_vec(), ds::popup(), egui::Stroke::NONE));
    painter.galley_with_override_text_color(Align2::CENTER_CENTER.anchor_size(r.center(), g.size()).min, g, ds::text());
}

impl App {
    /// Çalma ilerlemesi: sürüklerken yalnız önizler (`seek_drag`), bırakınca ya da tıklayınca
    /// bir kez atlar. Üzerine gelince imlecin olduğu yerin zamanı ipucu olarak görünür.
    pub(crate) fn seek_bar(&mut self, ui: &egui::Ui, rect: Rect, id: &str, now: &Now, thickness: f32) {
        let frac = self.seek_drag.unwrap_or(now.frac());
        let enabled = now.dur > 0;
        // Chill'de referanstaki gibi siyah dolgu.
        let fill = if crate::ui::chill::active() { egui::Color32::from_rgb(8, 8, 10) } else { ds::green() };
        let (resp, v) = line(ui, rect, id, t!("ortak.calma_konumu"), frac, if enabled { fill } else { ds::track() }, thickness, 5000.0 / now.dur.max(1) as f32);
        if !enabled {
            return;
        }
        // İmlecin olduğu an, çubuğun üstünde balonda (sürüklerken bırakılacak an).
        if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.dragged()).or(resp.hover_pos()) {
            let f = ((p.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
            let at = (f as f64 * now.dur as f64) as u64;
            bubble(ui, pos2(rect.left() + rect.width() * f, rect.top() - 4.0), &fmt_duration(at));
        }
        let down = ui.input(|i| i.pointer.primary_down());
        let keyboard = resp.has_focus() && v.is_some() && !resp.dragged() && !resp.clicked();
        let target = match (v, self.seek_drag) {
            (Some(f), _) if keyboard => Some(f),
            (Some(f), _) if down && resp.dragged() => {
                self.seek_drag = Some(f);
                None
            }
            (Some(f), _) => Some(f),
            (None, Some(f)) if !down => Some(f),
            _ => None,
        };
        if let Some(f) = target {
            self.seek_drag = None;
            self.engine.send(Cmd::Seek((f as f64 * now.dur as f64) as u64));
        }
    }
}

/// Oynatıcıdaki ses kaydırıcısı (Spotify gibi): ince çizgi; üzerine gelince yeşillenir,
/// kalınlaşır ve tutamak belirir. Sürükle, tıkla, tekerlek, ok tuşları. Yeni değeri döner.
pub(crate) fn volume(ui: &egui::Ui, rect: Rect, value: f32, muted: bool) -> Option<f32> {
    let resp = ui.interact(rect, ui.scope_id().with("ses-kaydirici"), Sense::click_and_drag());
    label(&resp, egui::Role::Slider, t!("ortak.ses_seviyesi"));
    let v = if muted { 0.0 } else { value.clamp(0.0, 1.0) };
    let active = resp.hovered() || resp.dragged() || resp.has_focus();
    let hover = ds::anim(ui.ctx(), resp.id.with("h"), active, ds::FAST);
    let th = 4.0 + 2.0 * hover;
    let track = Rect::from_center_size(rect.center(), vec2(rect.width() - 12.0, th));
    ui.painter().rect_filled(track, th / 2.0, ds::track());
    let kx = track.left() + track.width() * v;
    let fill = if muted { ds::text3() } else { ds::mix(ds::text(), ds::green(), hover) };
    ui.painter().rect_filled(Rect::from_min_max(track.min, pos2(kx, track.bottom())), th / 2.0, fill);
    if hover > 0.01 {
        ui.painter().circle_filled(pos2(kx, track.center().y), 6.0 * hover, ds::text());
    }
    focus_ring(ui, &resp, rect, rect.height() / 2.0);
    if resp.hovered() || resp.dragged() {
        bubble(ui, pos2(kx, track.top() - 6.0), &t!("ortak.yuzde", n = (v * 100.0).round()));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if (resp.dragged() || resp.clicked())
        && let Some(p) = resp.interact_pointer_pos()
    {
        return Some(((p.x - track.left()) / track.width()).clamp(0.0, 1.0));
    }
    if resp.hovered() {
        let d = ui.input(|i| i.smooth_scroll_delta.y + i.smooth_scroll_delta.x);
        if d.abs() > 0.1 {
            return Some((v + d * 0.0015).clamp(0.0, 1.0));
        }
    }
    if resp.has_focus() {
        let (l, rr) = ui.input(|i| (i.key_pressed(Key::ArrowLeft), i.key_pressed(Key::ArrowRight)));
        if l || rr {
            return Some((v + if rr { 0.05 } else { -0.05 }).clamp(0.0, 1.0));
        }
    }
    None
}

/// Ses: eski büyük yeşil "anahtar" hapı (ayarlardan seçilir). Tıklanan/sürüklenen değeri döner.
pub(crate) fn volume_pill(ui: &egui::Ui, rect: Rect, value: f32, muted: bool) -> Option<f32> {
    let resp = ui.interact(rect, ui.scope_id().with("ses-hapi"), Sense::click_and_drag());
    label(&resp, egui::Role::Slider, t!("ortak.ses_seviyesi"));
    let r = rect.height() / 2.0;
    let v = if muted { 0.0 } else { value.clamp(0.0, 1.0) };
    let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.dragged(), ds::FAST);
    ui.painter().rect_filled(rect, r, ds::lift(ds::track(), 0.06 * hover));
    let kx = rect.left() + r + (rect.width() - 2.0 * r) * v;
    let fill = if muted { ds::text3() } else { ds::green() };
    ui.painter().rect_filled(Rect::from_min_max(rect.min, pos2(kx + r, rect.bottom())), r, fill);
    ui.painter().circle_filled(pos2(kx, rect.center().y), r - 3.0, Color32::WHITE);
    focus_ring(ui, &resp, rect, r);
    if resp.hovered() || resp.dragged() {
        bubble(ui, pos2(kx, rect.top() - 2.0), &t!("ortak.yuzde", n = (v * 100.0).round()));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if (resp.dragged() || resp.clicked())
        && let Some(p) = resp.interact_pointer_pos()
    {
        return Some(((p.x - rect.left() - r) / (rect.width() - 2.0 * r)).clamp(0.0, 1.0));
    }
    // Üzerindeyken tekerlek/iki parmakla kaydırma sesi açar-kısar.
    if resp.hovered() {
        let d = ui.input(|i| i.smooth_scroll_delta.y + i.smooth_scroll_delta.x);
        if d.abs() > 0.1 {
            return Some((v + d * 0.0015).clamp(0.0, 1.0));
        }
    }
    if resp.has_focus() {
        let (l, rr) = ui.input(|i| (i.key_pressed(Key::ArrowLeft), i.key_pressed(Key::ArrowRight)));
        if l || rr {
            return Some((v + if rr { 0.05 } else { -0.05 }).clamp(0.0, 1.0));
        }
    }
    None
}

/// Ayarlardaki düz kaydırıcı (geçiş süresi gibi). Değeri döner.
pub(crate) fn plain(ui: &egui::Ui, rect: Rect, id: &str, name: &str, frac: f32, step: f32) -> Option<f32> {
    line(ui, rect, id, name, frac, ds::green(), 4.0, step).1
}
