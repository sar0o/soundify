//! Masaüstü söz penceresi (eklenti): her şeyin üstünde duran, kenarlıksız küçük şerit; çalan
//! satır büyük, altında şarkı ve sanatçı. Sürüklenerek taşınır; "tıklama geçsin" açıkken
//! fareyi yakalamaz (oyunun üstünde durur). Özel tam ekran (exclusive fullscreen) oyunların
//! üstünde görünmez: işletim sistemi izin vermez; kenarlıksız/pencereli tam ekranda görünür.
//!
//! Açıkken ana pencere gizli olsa bile saniyede ~15 kare çizilir (ana pencere tam ekran oyunun
//! altında saniyede bire inerdi; söz akışı donardı).

use eframe::egui::{self, Align2, Color32, Rect, Sense, ViewportBuilder, ViewportCommand, ViewportId, pos2, vec2};

use super::{App, ds};

#[derive(Default)]
pub(crate) struct LyricWindow {
    pub open: bool,
    pub click_through: bool,
    /// 0 küçük, 1 orta, 2 büyük.
    pub size: u8,
    /// İlk açılışta ekranın altına konuldu mu.
    placed: bool,
}

impl LyricWindow {
    pub(crate) fn from_kv(open: bool, through: Option<&str>, size: Option<&str>) -> Self {
        Self { open, click_through: through == Some("1"), size: size.and_then(|s| s.parse().ok()).unwrap_or(1).min(2), placed: false }
    }

    fn font(&self) -> f32 {
        [20.0, 26.0, 34.0][self.size as usize]
    }

    fn window(&self) -> egui::Vec2 {
        vec2([560.0, 720.0, 900.0][self.size as usize], [92.0, 112.0, 140.0][self.size as usize])
    }
}

impl App {
    /// Her kare (ana pencerenin karesinde): pencere açıksa çiz.
    pub(crate) fn lyric_window(&mut self, ctx: &egui::Context) {
        ds::set_overlay(self.lyric_window.open);
        if !self.lyric_window.open {
            return;
        }
        let now = self.now();
        let lyric = self.mini_lyric(&now);
        let size = self.lyric_window.window();
        let mut builder = ViewportBuilder::default()
            .with_title("Soundify — sözler")
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_resizable(false)
            .with_inner_size(size)
            .with_mouse_passthrough(self.lyric_window.click_through)
            .with_taskbar(false);
        if !self.lyric_window.placed {
            self.lyric_window.placed = true;
            let mon = ctx.input(|i| i.viewport().monitor_size).unwrap_or(vec2(1440.0, 900.0));
            builder = builder.with_position(pos2((mon.x - size.x) / 2.0, mon.y - size.y - 90.0));
        }
        let font = self.lyric_window.font();
        let through = self.lyric_window.click_through;
        let mut close = false;
        ctx.show_viewport_immediate(ViewportId::from_hash_of("soz-penceresi"), builder, |ui, _class| {
            let ctx = ui.ctx().clone();
            {
                let r = ui.max_rect();
                ui.painter().rect_filled(r, 18.0, Color32::from_black_alpha(190));
                let drag = ui.interact(r, ui.make_persistent_id("soz-penceresi-zemin"), Sense::click_and_drag());
                if drag.drag_started() && !through {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                let (line, k) = match &lyric {
                    Some((_, text, k)) => (text.clone(), *k),
                    None => (now.track.as_ref().map(|t| t.title.clone()).unwrap_or_else(|| "Soundify".into()), 0.0),
                };
                let sub = now.track.as_ref().map(|t| if lyric.is_some() { format!("{} — {}", t.title, t.artist) } else { t.artist.clone() }).unwrap_or_default();
                let tw = r.width() - 48.0;
                let g = super::kit::galley(ui, &line, crate::fonts::bold(font), Color32::WHITE, tw);
                let y = r.center().y - (g.size().y + 22.0) / 2.0;
                let x = r.center().x - g.size().x / 2.0;
                ui.painter().galley_with_override_text_color(pos2(x + 1.5, y + 2.0), g.clone(), Color32::from_black_alpha(160));
                ui.painter().galley_with_override_text_color(pos2(x, y), g.clone(), Color32::from_white_alpha(140));
                // Söylenen kısım parlak: satırın ilerlemesi kadar soldan.
                if k > 0.0 {
                    let clip = Rect::from_min_max(pos2(x, y), pos2(x + g.size().x * k, y + g.size().y));
                    ui.painter().with_clip_rect(clip).galley_with_override_text_color(pos2(x, y), g.clone(), Color32::WHITE);
                }
                super::kit::text(ui, pos2(r.center().x, y + g.size().y + 8.0), Align2::CENTER_TOP, &sub, ds::small(), Color32::from_white_alpha(170), tw);
                // Kapat düğmesi (üzerine gelince; tıklama geçerken fare buraya gelmez).
                if !through && ui.rect_contains_pointer(r) {
                    let c = Rect::from_center_size(pos2(r.right() - 20.0, r.top() + 20.0), vec2(22.0, 22.0));
                    let resp = ui.interact(c, ui.make_persistent_id("soz-penceresi-kapat"), Sense::click());
                    ui.painter().circle_filled(c.center(), 11.0, Color32::from_white_alpha(if resp.hovered() { 60 } else { 30 }));
                    crate::icons::paint_at(ui.painter(), c.center(), 12.0, crate::icons::Icon::Close, Color32::WHITE);
                    if resp.clicked() {
                        close = true;
                    }
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(66));
        });
        if close {
            self.lyric_window.open = false;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(66));
    }
}
