//! Kare ölçer: her karenin ne kadar sürdüğü, pencere durumuna göre saniyede kaç kare çizildiği
//! ve karenin hangi bölümünün (kenar çubuğu, sayfa, oynatıcı...) zaman yediği.
//!
//! Beş dakikada bir `kare:` satırı günlüğe yazılır (Windows'ta oyun oynarken Soundify'ın ekran
//! kartını ne kadar meşgul ettiği oradan okunur); `SOUNDIFY_KARE=1` ya da Ayarlar → Performans →
//! "Kare göstergesi" köşede canlı grafik çizer. Ölçüm tahsissizdir (sabit diziler).

use eframe::egui;
use std::cell::Cell;
use std::time::Instant;

/// Karenin ölçülen bölümleri.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum Part {
    /// Kare başındaki işler (kısayollar, motor durumu, görsel işleri).
    Setup,
    Sidebar,
    Topbar,
    Page,
    Activity,
    Player,
    /// Diyaloglar, bildirimler, yenilikler, açılış ekranı.
    Overlay,
}

pub(crate) const PARTS: usize = 7;
const PART_NAMES: [&str; PARTS] = ["hazırlık", "kenar", "üst", "sayfa", "panel", "oynatıcı", "kaplama"];

thread_local! {
    /// Bu karede bölümlerin harcadığı süre (ms).
    static CUR: Cell<[f32; PARTS]> = const { Cell::new([0.0; PARTS]) };
}

/// Bölüm zamanlayıcısı: düşünce süresini bu karenin hesabına ekler.
pub(crate) struct Span {
    part: Part,
    start: Instant,
}

impl Drop for Span {
    fn drop(&mut self) {
        let ms = self.start.elapsed().as_secs_f32() * 1000.0;
        CUR.with(|c| {
            let mut a = c.get();
            a[self.part as usize] += ms;
            c.set(a);
        });
    }
}

pub(crate) fn span(part: Part) -> Span {
    Span { part, start: Instant::now() }
}

/// Günlük satırının aralığı (sn).
const REPORT_EVERY: f64 = 300.0;
/// Yüzdelik için saklanan son kare sayısı.
const RING: usize = 4096;
/// Göstergedeki son kareler.
pub(crate) const HUD_LEN: usize = 120;
/// Bu süreyi aşan arayüz karesi "takılma" sayılır (ms).
const HITCH_MS: f32 = 33.0;

#[derive(Clone, Copy, Default)]
struct Sample {
    /// `ui()` süresi (yerleşim + çizim komutları, ms).
    ui: f32,
    /// eframe'in ölçtüğü önceki karenin tüm CPU süresi (döşeme + GL gönderimi dahil, ms).
    cpu: f32,
    /// Önceki kareden bu yana geçen süre (ms).
    gap: f32,
}

pub(crate) struct Meter {
    ring: Box<[Sample; RING]>,
    len: usize,
    head: usize,
    /// Pencere durumuna göre çizilen kare sayısı (0 önde, 1 arkada, 2 gizli).
    by_level: [u32; 3],
    hitches: u32,
    worst: f32,
    worst_route: &'static str,
    worst_parts: [f32; PARTS],
    window_start: f64,
    last: Option<Instant>,
    frame_start: Option<Instant>,
    hud: [Sample; HUD_LEN],
    hud_head: usize,
}

impl Default for Meter {
    fn default() -> Self {
        Self {
            ring: Box::new([Sample::default(); RING]),
            len: 0,
            head: 0,
            by_level: [0; 3],
            hitches: 0,
            worst: 0.0,
            worst_route: "",
            worst_parts: [0.0; PARTS],
            window_start: f64::NAN,
            last: None,
            frame_start: None,
            hud: [Sample::default(); HUD_LEN],
            hud_head: 0,
        }
    }
}

/// Sıralı dizide yüzdelik (p 0..1).
fn pct(sorted: &[f32], p: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let i = ((sorted.len() - 1) as f32 * p).round() as usize;
    sorted[i.min(sorted.len() - 1)]
}

impl Meter {
    /// Kare başı.
    pub(crate) fn begin(&mut self) {
        CUR.with(|c| c.set([0.0; PARTS]));
        self.frame_start = Some(Instant::now());
    }

    /// Kare sonu. `cpu`: eframe'in önceki kare için ölçtüğü CPU süresi (sn).
    pub(crate) fn end(&mut self, level: u8, route: &'static str, cpu: Option<f32>) {
        let Some(t0) = self.frame_start.take() else { return };
        let now = Instant::now();
        let ui = (now - t0).as_secs_f32() * 1000.0;
        let gap = self.last.map_or(0.0, |l| (t0 - l).as_secs_f32() * 1000.0);
        self.last = Some(t0);
        let s = Sample { ui, cpu: cpu.map_or(ui, |c| c * 1000.0), gap };
        self.ring[self.head] = s;
        self.head = (self.head + 1) % RING;
        self.len = (self.len + 1).min(RING);
        self.hud[self.hud_head] = s;
        self.hud_head = (self.hud_head + 1) % HUD_LEN;
        self.by_level[level.min(2) as usize] += 1;
        if ui > HITCH_MS {
            self.hitches += 1;
        }
        if ui > self.worst {
            self.worst = ui;
            self.worst_route = route;
            self.worst_parts = CUR.with(|c| c.get());
        }
    }

    /// Göstergedeki kareler, eskiden yeniye.
    pub(crate) fn hud_samples(&self) -> impl Iterator<Item = (f32, f32, f32)> + '_ {
        (0..HUD_LEN).map(move |i| {
            let s = self.hud[(self.hud_head + i) % HUD_LEN];
            (s.ui, s.cpu, s.gap)
        })
    }

    /// Son karelerden saniyedeki kare (göstergedeki aralıkların ortalaması).
    pub(crate) fn recent_fps(&self) -> f32 {
        let gaps: Vec<f32> = self.hud.iter().map(|s| s.gap).filter(|g| *g > 0.0).collect();
        if gaps.is_empty() {
            return 0.0;
        }
        1000.0 / (gaps.iter().sum::<f32>() / gaps.len() as f32)
    }

    /// Beş dakikada bir (geliştirme: `SOUNDIFY_RAPOR_SN`) günlük satırı; zamanı gelmediyse `None`. `t`: egui zamanı (sn).
    pub(crate) fn report(&mut self, t: f64) -> Option<String> {
        if self.window_start.is_nan() {
            self.window_start = t;
            return None;
        }
        let span = t - self.window_start;
        if span < report_every() {
            return None;
        }
        let line = self.summary(span as f32);
        self.reset(t);
        Some(line)
    }

    fn summary(&self, span: f32) -> String {
        let mut ui: Vec<f32> = self.samples().map(|s| s.ui).collect();
        let mut cpu: Vec<f32> = self.samples().map(|s| s.cpu).collect();
        ui.sort_by(f32::total_cmp);
        cpu.sort_by(f32::total_cmp);
        let fps = |n: u32| n as f32 / span.max(1.0);
        let parts = self
            .worst_parts
            .iter()
            .zip(PART_NAMES)
            .filter(|(ms, _)| **ms >= 1.0)
            .map(|(ms, n)| format!("{n} {ms:.0}"))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "kare: saniyede önde {:.1} / arkada {:.1} / gizli {:.2}; arayüz p50 {:.1} p95 {:.1} p99 {:.1} ms; cpu p50 {:.1} p95 {:.1} ms; takılma {} (>{HITCH_MS:.0} ms); en uzun {:.0} ms ({}{}{})",
            fps(self.by_level[0]),
            fps(self.by_level[1]),
            fps(self.by_level[2]),
            pct(&ui, 0.5),
            pct(&ui, 0.95),
            pct(&ui, 0.99),
            pct(&cpu, 0.5),
            pct(&cpu, 0.95),
            self.hitches,
            self.worst,
            if self.worst_route.is_empty() { "-" } else { self.worst_route },
            if parts.is_empty() { "" } else { ": " },
            parts,
        )
    }

    fn samples(&self) -> impl Iterator<Item = Sample> + '_ {
        self.ring[..self.len].iter().copied()
    }

    fn reset(&mut self, t: f64) {
        self.len = 0;
        self.head = 0;
        self.by_level = [0; 3];
        self.hitches = 0;
        self.worst = 0.0;
        self.worst_route = "";
        self.worst_parts = [0.0; PARTS];
        self.window_start = t;
    }
}

/// Köşede kare göstergesi: son 120 karenin arayüz süresi çubukları (16,7 ms çizgisi = 60 kare),
/// üstte saniyedeki kare ve son karenin süreleri.
pub(crate) fn hud(ctx: &egui::Context, m: &Meter) {
    use egui::{Align2, Color32, FontId, Rect, Stroke, pos2, vec2};
    let screen = ctx.content_rect();
    let size = vec2(HUD_LEN as f32 * 2.0 + 16.0, 86.0);
    let rect = Rect::from_min_size(pos2(screen.right() - size.x - 12.0, screen.bottom() - size.y - 120.0), size);
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Debug, egui::Id::NULL.with("kare-gostergesi")));
    p.rect_filled(rect, 8.0, Color32::from_black_alpha(200));
    let plot = Rect::from_min_max(pos2(rect.left() + 8.0, rect.top() + 26.0), pos2(rect.right() - 8.0, rect.bottom() - 8.0));
    // 0..33 ms ölçeği.
    let y = |ms: f32| plot.bottom() - (ms / 33.0).min(1.0) * plot.height();
    p.hline(plot.x_range(), y(16.7), Stroke::new(1.0, Color32::from_white_alpha(60)));
    for (i, (ui, cpu, _)) in m.hud_samples().enumerate() {
        let x = plot.left() + i as f32 * 2.0;
        let col = if ui > HITCH_MS { Color32::from_rgb(240, 80, 80) } else if ui > 16.7 { Color32::from_rgb(240, 190, 70) } else { Color32::from_rgb(80, 210, 130) };
        p.line_segment([pos2(x, plot.bottom()), pos2(x, y(ui))], Stroke::new(1.5, col));
        p.circle_filled(pos2(x, y(cpu)), 0.8, Color32::from_white_alpha(150));
    }
    let last = m.hud[(m.hud_head + HUD_LEN - 1) % HUD_LEN];
    let txt = format!("{:.0} kare/sn · arayüz {:.1} ms · cpu {:.1} ms", m.recent_fps(), last.ui, last.cpu);
    p.text(pos2(rect.left() + 8.0, rect.top() + 7.0), Align2::LEFT_TOP, txt, FontId::monospace(11.0), Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_and_report_window() {
        let mut m = Meter::default();
        assert!(m.report(0.0).is_none(), "ilk çağrı pencereyi başlatır");
        for i in 0..100 {
            m.begin();
            {
                let _s = span(Part::Page);
            }
            m.end(if i < 90 { 0 } else { 2 }, "ana", Some(0.004));
        }
        assert_eq!(m.by_level, [90, 0, 10]);
        assert!(m.report(100.0).is_none(), "beş dakika dolmadı");
        let line = m.report(301.0).expect("satır");
        assert!(line.starts_with("kare: saniyede önde 0.3"), "{line}");
        assert!(line.contains("cpu p50 4.0"), "{line}");
        assert_eq!(m.len, 0, "satırdan sonra pencere sıfırlanır");
    }

    #[test]
    fn worst_frame_keeps_its_parts() {
        let mut m = Meter::default();
        m.begin();
        {
            let s = span(Part::Sidebar);
            std::thread::sleep(std::time::Duration::from_millis(3));
            drop(s);
        }
        m.end(0, "liste", None);
        assert_eq!(m.worst_route, "liste");
        assert!(m.worst_parts[Part::Sidebar as usize] >= 2.5);
        assert!(m.summary(1.0).contains("kenar"), "{}", m.summary(1.0));
    }

    #[test]
    fn pct_handles_edges() {
        assert_eq!(pct(&[], 0.5), 0.0);
        assert_eq!(pct(&[1.0, 2.0, 3.0], 1.0), 3.0);
        assert_eq!(pct(&[1.0, 2.0, 3.0], 0.0), 1.0);
    }
}

/// Günlük satırlarının aralığı (sn): beş dakika; ölçüm denemelerinde `SOUNDIFY_RAPOR_SN`.
pub(crate) fn report_every() -> f64 {
    static EVERY: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *EVERY.get_or_init(|| std::env::var("SOUNDIFY_RAPOR_SN").ok().and_then(|v| v.parse().ok()).unwrap_or(REPORT_EVERY))
}
