//! Farenin orta tuşuyla kaydırma (tarayıcılardaki gibi):
//! - Orta tıklama: kendiliğinden kaydırma açılır; imleç bırakılan noktadan ne kadar uzaksa sayfa o
//!   kadar hızlı kayar (yukarı/aşağı). Herhangi bir tıklama ya da Esc kapatır.
//! - Orta tuşa basılı tutup sürükleyip bırakmak: yalnız basılıyken kayar.
//!
//! Kaydırma, karenin girdisine tekerlek olayı olarak eklenir (`raw_input_hook`): imlecin altındaki
//! her kaydırılabilir alan (sayfa, liste, panel) ayrıca bir şey yapmadan kayar.

use eframe::egui::{self, Event, Pos2, RawInput, vec2};

/// Bu kadar yakın imleç kaydırmaz (bırakılan noktanın çevresi).
const DEAD: f32 = 12.0;
/// Basılı tutup bu kadar sürüklenip bırakılınca kaydırma biter (tıklama değil).
const DRAG: f32 = 16.0;

#[derive(Default)]
pub(crate) struct AutoScroll {
    /// Bırakılan nokta (açıkken).
    anchor: Option<Pos2>,
    /// İmlecin son yeri.
    pos: Option<Pos2>,
    /// Orta tuş basılıyken sürüklendi mi.
    dragged: bool,
    last: f64,
}

impl AutoScroll {
    #[cfg(test)]
    pub(crate) fn active(&self) -> Option<Pos2> {
        self.anchor
    }

    /// Girdiyi işle: orta tuş olaylarını yakalar, açıkken bu karenin kayma miktarını ekler.
    pub(crate) fn filter(&mut self, raw: &mut RawInput) {
        let now = raw.time.unwrap_or(self.last);
        let dt = ((now - self.last) as f32).clamp(0.0, 0.1);
        self.last = now;
        let mut out = Vec::with_capacity(raw.events.len() + 1);
        for ev in std::mem::take(&mut raw.events) {
            match &ev {
                Event::PointerMoved(p) => {
                    self.pos = Some(*p);
                    if let Some(a) = self.anchor
                        && a.distance(*p) > DRAG
                    {
                        self.dragged = true;
                    }
                }
                Event::PointerButton { pos, button: egui::PointerButton::Middle, pressed, .. } => {
                    self.pos = Some(*pos);
                    if *pressed {
                        if self.anchor.take().is_none() {
                            self.anchor = Some(*pos);
                            self.dragged = false;
                        }
                    } else if self.dragged {
                        // Basılı tutup sürükleme: bırakınca biter.
                        self.anchor = None;
                    }
                    // Orta tuş sayfaya geçmez (bağlantı/satır orta tıklaması yok).
                    continue;
                }
                // Açıkken başka bir tıklama yalnız kaydırmayı kapatır, tıklama sayılmaz.
                Event::PointerButton { pressed: true, .. } if self.anchor.is_some() => {
                    self.anchor = None;
                    continue;
                }
                Event::Key { key: egui::Key::Escape, pressed: true, .. } if self.anchor.is_some() => {
                    self.anchor = None;
                    continue;
                }
                Event::PointerGone => self.anchor = None,
                _ => {}
            }
            out.push(ev);
        }
        if let (Some(a), Some(p)) = (self.anchor, self.pos) {
            let d = p.y - a.y;
            if d.abs() > DEAD {
                // Uzaklıkla hızlanır: 40 px'te ~250, 200 px'te ~2500 pt/sn.
                let x = d.abs() - DEAD;
                let speed = (x * 6.0 + x * x * 0.035).min(6000.0) * d.signum();
                out.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -speed * dt), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE });
            }
        }
        raw.events = out;
    }

    /// Açıkken bırakılan noktada işaret ve imleç.
    pub(crate) fn paint(&self, ctx: &egui::Context) {
        let Some(a) = self.anchor else { return };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::NULL.with("orta-kaydirma")));
        let fg = crate::ui::ds::text();
        painter.circle_filled(a, 15.0, crate::ui::ds::surface().gamma_multiply(0.92));
        painter.circle_stroke(a, 15.0, egui::Stroke::new(1.5, fg.gamma_multiply(0.7)));
        painter.circle_filled(a, 2.5, fg);
        for s in [-1.0f32, 1.0] {
            let tip = a + vec2(0.0, 9.0 * s);
            painter.add(egui::Shape::convex_polygon(vec![tip, tip + vec2(-4.0, -4.0 * s), tip + vec2(4.0, -4.0 * s)], fg, egui::Stroke::NONE));
        }
        ctx.set_cursor_icon(egui::CursorIcon::AllScroll);
        ctx.request_repaint();
    }
}

/// Home/End/PgUp/PgDn: imlecin altındaki kaydırılabilir alanı başına/sonuna götürür ya da bir
/// ekran kaydırır (yazı yazılırken değil).
pub(crate) fn page_keys(raw: &mut RawInput, typing: bool) {
    if typing {
        return;
    }
    let h = raw.screen_rect.map_or(800.0, |r| r.height());
    let mut add = Vec::new();
    for ev in &raw.events {
        if let Event::Key { key, pressed: true, modifiers, .. } = ev
            && !modifiers.command
            && !modifiers.alt
        {
            let dy = match key {
                egui::Key::Home => 1.0e6,
                egui::Key::End => -1.0e6,
                egui::Key::PageUp => h * 0.8,
                egui::Key::PageDown => -h * 0.8,
                _ => continue,
            };
            add.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, dy), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE });
        }
    }
    raw.events.extend(add);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn middle(x: f32, y: f32, down: bool) -> Event {
        Event::PointerButton { pos: egui::pos2(x, y), button: egui::PointerButton::Middle, pressed: down, modifiers: Default::default() }
    }

    fn run(a: &mut AutoScroll, t: f64, evs: Vec<Event>) -> Vec<Event> {
        let mut raw = RawInput { time: Some(t), events: evs, ..Default::default() };
        a.filter(&mut raw);
        raw.events
    }

    fn wheel(evs: &[Event]) -> f32 {
        evs.iter().map(|e| if let Event::MouseWheel { delta, .. } = e { delta.y } else { 0.0 }).sum()
    }

    #[test]
    fn middle_click_scrolls_by_distance_until_next_click() {
        let mut a = AutoScroll::default();
        run(&mut a, 0.0, vec![middle(100.0, 100.0, true), middle(100.0, 100.0, false)]);
        assert!(a.active().is_some(), "tıklama kaydırmayı açar");
        // Ölü bölgede kaymaz; aşağıda aşağı (tekerlekte negatif) ve uzaklaştıkça hızlı kayar.
        assert_eq!(wheel(&run(&mut a, 0.05, vec![Event::PointerMoved(egui::pos2(100.0, 105.0))])), 0.0);
        let slow = wheel(&run(&mut a, 0.10, vec![Event::PointerMoved(egui::pos2(100.0, 150.0))]));
        let fast = wheel(&run(&mut a, 0.15, vec![Event::PointerMoved(egui::pos2(100.0, 300.0))]));
        assert!(slow < 0.0 && fast < slow * 3.0, "{slow} {fast}");
        // Herhangi bir tıklama kapatır ve sayfaya geçmez.
        let out = run(&mut a, 0.2, vec![Event::PointerButton { pos: egui::pos2(1.0, 1.0), button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }]);
        assert!(a.active().is_none() && !out.iter().any(|e| matches!(e, Event::PointerButton { .. })));
    }

    #[test]
    fn press_drag_release_scrolls_only_while_held() {
        let mut a = AutoScroll::default();
        run(&mut a, 0.0, vec![middle(100.0, 100.0, true), Event::PointerMoved(egui::pos2(100.0, 200.0))]);
        assert!(a.active().is_some());
        run(&mut a, 0.1, vec![middle(100.0, 200.0, false)]);
        assert!(a.active().is_none(), "sürükleyip bırakınca biter");
    }
}
