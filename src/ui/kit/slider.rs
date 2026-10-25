//! Kaydırıcılar: çalma ilerlemesi (sürüklerken önizleme, bırakınca atlar) ve ses.
//! İkisi de klavyeyle (odaktayken ←/→) kullanılabilir.

use eframe::egui::{self, Align2, Color32, Key, Rect, Response, Sense, pos2, vec2};

use super::{focus_ring, label, text};
use crate::{
    engine::Cmd,
    model::fmt_duration,
    ui::{App, data::Now, ds},
};

/// Çizgi kaydırıcı. Dönüş: (yanıt, bu karede seçilen değer).
#[allow(clippy::too_many_arguments)]
pub(crate) fn line(ui: &egui::Ui, rect: Rect, id: impl egui::AsIdSalt, name: &str, frac: f32, fill: Color32, thickness: f32, step: f32) -> (Response, Option<f32>) {
    let hit = rect.expand2(vec2(0.0, (16.0 - rect.height()).max(0.0) / 2.0 + 4.0));
    let resp = ui.interact(hit, ui.scope_id().with(("kaydirici", id)), Sense::click_and_drag());
    label(&resp, egui::Role::Slider, name);
    let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.dragged(), ds::FAST);
    let th = thickness + 2.0 * hover;
    let bar = Rect::from_center_size(rect.center(), vec2(rect.width(), th));
    let f = frac.clamp(0.0, 1.0);
    ui.painter().rect_filled(bar, th / 2.0, ds::TRACK);
    let filled = Rect::from_min_max(bar.min, pos2(bar.left() + bar.width() * f, bar.bottom()));
    ui.painter().rect_filled(filled, th / 2.0, if hover > 0.0 { ds::mix(fill, ds::GREEN, hover) } else { fill });
    if hover > 0.01 {
        ui.painter().circle_filled(pos2(filled.right(), bar.center().y), 6.0 * hover, Color32::WHITE);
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

impl App {
    /// Çalma ilerlemesi: sürüklerken yalnız önizler (`seek_drag`), bırakınca ya da tıklayınca
    /// bir kez atlar. Üzerine gelince imlecin olduğu yerin zamanı ipucu olarak görünür.
    pub(crate) fn seek_bar(&mut self, ui: &egui::Ui, rect: Rect, id: &str, now: &Now, thickness: f32) {
        let frac = self.seek_drag.unwrap_or(now.frac());
        let enabled = now.dur > 0;
        let (resp, v) = line(ui, rect, id, "Çalma konumu", frac, if enabled { ds::GREEN } else { ds::TRACK }, thickness, 5000.0 / now.dur.max(1) as f32);
        if !enabled {
            return;
        }
        if let Some(p) = resp.hover_pos().or(resp.interact_pointer_pos()) {
            let f = ((p.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
            let at = (f as f64 * now.dur as f64) as u64;
            resp.clone().on_hover_text_at_pointer(fmt_duration(at));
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

    /// Süre etiketleri: "1:23" solda, "3:45" sağda (`left`/`right` noktalarına).
    pub(crate) fn time_labels(&self, ui: &egui::Ui, now: &Now, left: egui::Pos2, right: egui::Pos2) {
        let pos = self.seek_drag.map(|f| (f as f64 * now.dur as f64) as u64).unwrap_or(now.pos);
        let (a, b) = if now.dur > 0 { (fmt_duration(pos.min(now.dur)), fmt_duration(now.dur)) } else { ("-:--".into(), "-:--".into()) };
        text(ui, left, Align2::RIGHT_CENTER, &a, ds::mono(), ds::TEXT2, 60.0);
        text(ui, right, Align2::LEFT_CENTER, &b, ds::mono(), ds::TEXT2, 60.0);
    }
}

/// Ses: referanstaki yeşil "anahtar" hapı. Tıklanan/sürüklenen değeri döner.
pub(crate) fn volume_pill(ui: &egui::Ui, rect: Rect, value: f32, muted: bool) -> Option<f32> {
    let resp = ui.interact(rect, ui.scope_id().with("ses-hapi"), Sense::click_and_drag());
    label(&resp, egui::Role::Slider, "Ses seviyesi");
    let r = rect.height() / 2.0;
    let v = if muted { 0.0 } else { value.clamp(0.0, 1.0) };
    let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.dragged(), ds::FAST);
    ui.painter().rect_filled(rect, r, ds::mix(ds::TRACK, Color32::from_rgb(64, 64, 64), hover));
    let kx = rect.left() + r + (rect.width() - 2.0 * r) * v;
    let fill = if muted { ds::TEXT3 } else { ds::GREEN };
    ui.painter().rect_filled(Rect::from_min_max(rect.min, pos2(kx + r, rect.bottom())), r, fill);
    ui.painter().circle_filled(pos2(kx, rect.center().y), r - 3.0, Color32::WHITE);
    focus_ring(ui, &resp, rect, r);
    let tip = format!("Ses %{}", (v * 100.0).round());
    let resp = resp.on_hover_text(tip);
    if (resp.dragged() || resp.clicked())
        && let Some(p) = resp.interact_pointer_pos()
    {
        return Some(((p.x - rect.left() - r) / (rect.width() - 2.0 * r)).clamp(0.0, 1.0));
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
    line(ui, rect, id, name, frac, ds::GREEN, 4.0, step).1
}
