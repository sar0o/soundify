//! Telefonda dokunma: kaydırırken ya da kayan listeyi durdurmak için dokunmak "tıklama" sayılmasın.
//!
//! Gerçek kayıt (iPhone): beğeni listesinde yukarı kaydırırken parmağın altına gelen satırlar
//! birer birer çalıyordu (25 sn'de 18 parça, listenin 47, 43, 40, 39… satırları). egui, işaretçi
//! az oynadıysa bırakışı tıklama sayıyor; kayan listeyi durduran dokunuş da öyle görünüyor.
//!
//! Çözüm girdide, her sayfadan önce (`raw_input_hook`): basıldığı anda sayfa kayıyorsa ya da az
//! önce bir savurma (sürükleyip bırakma) bittiyse, bırakıştan hemen önce işaretçi uzağa gidip
//! geri gelir. Aynı karede olduğu için kaydırma oynamaz (net hareket sıfır), ama egui bunu
//! sürükleme sayar: satır, kart, düğme hiçbiri tıklanmaz.

use eframe::egui::{self, Event, RawInput, vec2};

/// Sayfa kaydırması bu kadar yakın zamanda oynadıysa dokunuş kaydırmayı durdurmak içindir.
const SCROLL_QUIET: f64 = 0.18;
/// Savurmanın (bırakıştan sonra süren kayma) süresi.
const FLING: f64 = 0.6;
/// Bu kadar hareket eden basış sürüklemedir.
const DRAG_PX: f32 = 8.0;

const MOVED_KEY: &str = "sayfa-kaydirma-ani";

/// Sayfanın kaydırması değişti (sayfa her karede kaydırmasını bildirir).
pub(crate) fn note_scroll_moved(ctx: &egui::Context) {
    let t = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with(MOVED_KEY), t));
}

fn scroll_moved_at(ctx: &egui::Context) -> f64 {
    ctx.data(|d| d.get_temp(egui::Id::NULL.with(MOVED_KEY))).unwrap_or(f64::NEG_INFINITY)
}

pub(crate) struct TapGuard {
    /// Basış: başladığı an, başladığı yer, en uzak hareket, başta yok sayılacak mı.
    press: Option<(f64, egui::Pos2, f32, bool)>,
    /// Son savurmanın (sürükleyip bırakmanın) bittiği an.
    fling_at: f64,
}

impl Default for TapGuard {
    fn default() -> Self {
        // 0 olsaydı açılıştan sonraki ilk 0,6 sn'deki dokunuşlar savurma sanılırdı.
        Self { press: None, fling_at: f64::NEG_INFINITY }
    }
}

impl TapGuard {
    pub(crate) fn filter(&mut self, ctx: &egui::Context, raw: &mut RawInput) {
        let now = raw.time.unwrap_or_else(|| ctx.input(|i| i.time));
        let moved = scroll_moved_at(ctx);
        let mut out = Vec::with_capacity(raw.events.len() + 2);
        for ev in std::mem::take(&mut raw.events) {
            match &ev {
                Event::PointerButton { pos, pressed: true, .. } => {
                    let busy = now - moved < SCROLL_QUIET || now - self.fling_at < FLING;
                    self.press = Some((now, *pos, 0.0, busy));
                }
                Event::PointerMoved(p) => {
                    if let Some((_, start, far, _)) = &mut self.press {
                        *far = far.max(start.distance(*p));
                    }
                }
                Event::PointerButton { pos, pressed: false, .. } => {
                    if let Some((t0, _, far, busy)) = self.press.take() {
                        if far > DRAG_PX {
                            self.fling_at = now;
                        }
                        // Basılıyken sayfa kaydıysa da dokunuş değil.
                        if busy || moved > t0 {
                            out.push(Event::PointerMoved(*pos + vec2(0.0, 400.0)));
                            out.push(Event::PointerMoved(*pos));
                        }
                    }
                }
                _ => {}
            }
            out.push(ev);
        }
        raw.events = out;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(x: f32, y: f32, down: bool) -> Event {
        Event::PointerButton { pos: egui::pos2(x, y), button: egui::PointerButton::Primary, pressed: down, modifiers: Default::default() }
    }

    fn frame(g: &mut TapGuard, ctx: &egui::Context, t: f64, evs: Vec<Event>) -> Vec<Event> {
        let mut raw = RawInput { time: Some(t), events: evs, ..Default::default() };
        g.filter(ctx, &mut raw);
        raw.events
    }

    #[test]
    fn quiet_tap_passes_but_tap_on_moving_list_does_not() {
        let ctx = egui::Context::default();
        let mut g = TapGuard::default();
        // Sakin sayfada dokunuş olduğu gibi geçer.
        assert_eq!(frame(&mut g, &ctx, 10.0, vec![press(50.0, 50.0, true)]).len(), 1);
        assert_eq!(frame(&mut g, &ctx, 10.1, vec![press(50.0, 50.0, false)]).len(), 1);
        // Sayfa kayarken basılan dokunuşun bırakışından önce uzağa gidip gelen hareket eklenir.
        ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with(MOVED_KEY), 19.95));
        frame(&mut g, &ctx, 20.0, vec![press(50.0, 50.0, true)]);
        let out = frame(&mut g, &ctx, 20.1, vec![press(50.0, 50.0, false)]);
        assert!(matches!(out[0], Event::PointerMoved(p) if p.y > 400.0));
        assert!(matches!(out[1], Event::PointerMoved(p) if p.y == 50.0));
        // Savurmadan hemen sonraki dokunuş da (yatay raflar dahil).
        frame(&mut g, &ctx, 30.0, vec![press(10.0, 10.0, true), Event::PointerMoved(egui::pos2(10.0, 120.0))]);
        frame(&mut g, &ctx, 30.1, vec![press(10.0, 120.0, false)]);
        frame(&mut g, &ctx, 30.4, vec![press(60.0, 60.0, true)]);
        assert_eq!(frame(&mut g, &ctx, 30.5, vec![press(60.0, 60.0, false)]).len(), 3);
        // Savurma bitince dokunuş yine dokunuştur.
        frame(&mut g, &ctx, 32.0, vec![press(60.0, 60.0, true)]);
        assert_eq!(frame(&mut g, &ctx, 32.1, vec![press(60.0, 60.0, false)]).len(), 1);
    }

    /// 0.2.11 hatası: kabuk her karede kaydırma işaretini sıfırlıyor, sayfa yeniden yazıyordu;
    /// aşağı kaydırılmış (ama duran) sayfada her kare "kaydı" sayılıp bütün dokunuşlar yutuluyordu.
    #[test]
    fn tap_on_scrolled_but_still_page_passes() {
        let ctx = egui::Context::default();
        let mut g = TapGuard::default();
        // Bağlam dışında `i.time` 0: kaydırma bildirimi olursa an 0 sayılır, 0,1 sn sonraki dokunuş yutulur.
        for _ in 0..30 {
            crate::ui::pages::clear_page_marks(&ctx);
            crate::ui::pages::note_scroll(&ctx, 640.0);
        }
        assert_eq!(frame(&mut g, &ctx, 0.1, vec![press(50.0, 50.0, true)]).len(), 1);
        crate::ui::pages::clear_page_marks(&ctx);
        crate::ui::pages::note_scroll(&ctx, 640.0);
        assert_eq!(frame(&mut g, &ctx, 0.15, vec![press(50.0, 50.0, false)]).len(), 1, "duran sayfada dokunuş tıklamadır");
    }
}
