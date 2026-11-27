//! Büyük oynatıcının fotoğraflı zeminleri: gerçek gökyüzü ve gerçek kutup ışıkları.
//!
//! - **Yıldızlar**: Samanyolu (ESO/S. Brunier, CC BY 4.0; `assets/zemin-yildiz.jpg`). Fotoğraftaki
//!   en parlak yıldızlar yüklenirken bulunur; her biri kendi hızında, hafifçe parıldar (müzik
//!   güçlenince biraz daha).
//! - **Kutup ışığı**: Alaska, Bear Lake (ABD Hava Kuvvetleri, Kd. Hv. Er Joshua Strang; kamu
//!   malı; `assets/zemin-kutup.jpg`). Işık yavaşça nefes alır.
//!
//! İkisinde de kamera fotoğrafın üzerinde çok yavaş gezinir (Ken Burns). Doku yalnız bu zemin
//! seçiliyken bellekte durur.

use eframe::egui::{self, Color32, Mesh, Pos2, Rect, pos2, vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Photo {
    Stars,
    Aurora,
}

struct Loaded {
    which: Photo,
    tex: egui::TextureHandle,
    aspect: f32,
    /// Parlak yıldızlar: görsel içindeki konum (0..1) ve parlaklık.
    stars: Vec<(Pos2, f32)>,
}

/// Arka planda çözülmüş fotoğraf (doku yüklemesi arayüzde).
struct Decoded {
    which: Photo,
    image: egui::ColorImage,
    aspect: f32,
    stars: Vec<(Pos2, f32)>,
}

#[derive(Default)]
pub(crate) struct Sky {
    loaded: Option<Loaded>,
    /// Çözülmekte olan fotoğraf: 2048 px JPEG'i arayüzde çözmek bir kareyi 100 ms'den fazla
    /// takıyordu. Hazır olana dek sahne koyu düz renkle çizilir.
    pending: Option<(Photo, std::sync::mpsc::Receiver<Decoded>)>,
}

impl Sky {
    /// Fotoğraflı zemin seçili değilken doku bırakılır.
    pub(crate) fn release(&mut self) {
        self.loaded = None;
        self.pending = None;
    }

    fn load(&mut self, ctx: &egui::Context, which: Photo) -> Option<&Loaded> {
        if self.loaded.as_ref().is_some_and(|l| l.which == which) {
            return self.loaded.as_ref();
        }
        if self.pending.as_ref().is_none_or(|(w, _)| *w != which) {
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                let bytes: &[u8] = match which {
                    Photo::Stars => include_bytes!("../../assets/zemin-yildiz.jpg"),
                    Photo::Aurora => include_bytes!("../../assets/zemin-kutup.jpg"),
                };
                let img = image::load_from_memory(bytes).map(|i| i.to_rgba8()).unwrap_or_default();
                let (w, h) = (img.width().max(1) as usize, img.height().max(1) as usize);
                let stars = if which == Photo::Stars { brightest(&img, 48) } else { Vec::new() };
                let image = if img.is_empty() { egui::ColorImage::filled([1, 1], Color32::BLACK) } else { egui::ColorImage::from_rgba_unmultiplied([w, h], img.as_raw()) };
                let _ = tx.send(Decoded { which, image, aspect: w as f32 / h as f32, stars });
                ctx2.request_repaint();
            });
            self.pending = Some((which, rx));
        }
        // Testlerde (ekran görüntüleri) beklenir: fotoğraf ilk karede hazır olsun.
        let rx = &self.pending.as_ref()?.1;
        let d = if cfg!(test) { rx.recv().ok()? } else { rx.try_recv().ok()? };
        self.pending = None;
        let tex = ctx.load_texture(match d.which {
            Photo::Stars => "zemin-yildiz",
            Photo::Aurora => "zemin-kutup",
        }, d.image, egui::TextureOptions::LINEAR);
        self.loaded = Some(Loaded { which: d.which, tex, aspect: d.aspect, stars: d.stars });
        self.loaded.as_ref()
    }

    /// Zemini `stage`'e çiz. `t`: zaman (canlı değilse sabit), `energy`: müziğin gücü (0..1).
    pub(crate) fn paint(&mut self, ui: &egui::Ui, stage: Rect, radius: f32, which: Photo, t: f64, energy: f32) {
        let ctx = ui.ctx().clone();
        let Some(l) = self.load(&ctx, which) else {
            ui.painter().rect_filled(stage, radius, Color32::from_rgb(8, 9, 14));
            return;
        };
        let t = t as f32;
        // Ken Burns: %8–14 büyütülmüş, ~70 sn'lik yavaş gezinti.
        let zoom = 1.10 + 0.04 * (t * 0.045).sin();
        let pan = vec2((t * 0.031).sin(), (t * 0.023).cos()) * 0.035;
        let sa = stage.width() / stage.height().max(1.0);
        let (mut uw, mut uh) = if sa > l.aspect { (1.0, l.aspect / sa) } else { (sa / l.aspect, 1.0) };
        uw /= zoom;
        uh /= zoom;
        let cx = (0.5 + pan.x).clamp(uw / 2.0, 1.0 - uw / 2.0);
        let cy = (0.5 + pan.y).clamp(uh / 2.0, 1.0 - uh / 2.0);
        let uv = Rect::from_center_size(pos2(cx, cy), vec2(uw, uh));
        let breathe = match which {
            Photo::Aurora => 0.88 + 0.12 * (0.5 + 0.5 * (t * 0.35).sin()),
            Photo::Stars => 1.0,
        };
        let shade = (255.0 * breathe) as u8;
        ui.painter().add(egui::epaint::RectShape::filled(stage, radius, Color32::from_rgb(shade, shade, shade)).with_texture(l.tex.id(), uv));
        if which == Photo::Stars {
            twinkle(ui.painter(), stage, uv, &l.stars, t, energy);
        }
    }
}

/// Fotoğraftaki yıldızların parıldaması: her biri kendi evresinde, küçük ve yumuşak.
fn twinkle(p: &egui::Painter, stage: Rect, uv: Rect, stars: &[(Pos2, f32)], t: f32, energy: f32) {
    let p = p.with_clip_rect(stage.intersect(p.clip_rect()));
    for (i, (at, b)) in stars.iter().enumerate() {
        if !uv.contains(*at) {
            continue;
        }
        let x = stage.left() + (at.x - uv.left()) / uv.width() * stage.width();
        let y = stage.top() + (at.y - uv.top()) / uv.height() * stage.height();
        let seed = i as f32 * 2.399;
        // İki ayrı hızdaki dalganın çarpımı: düzenli değil, gerçek parıldama gibi ara ara.
        let k = ((t * (0.7 + 0.5 * (seed * 1.7).fract()) + seed).sin() * (t * 1.9 + seed * 3.1).sin()).max(0.0);
        let a = (k * k * (0.5 + 0.8 * energy) * b).min(1.0);
        if a < 0.02 {
            continue;
        }
        glow(&p, pos2(x, y), 5.0 + 4.0 * b, Color32::from_white_alpha((110.0 * a) as u8));
        p.circle_filled(pos2(x, y), 0.9 + 0.5 * b, Color32::from_white_alpha((230.0 * a) as u8));
    }
}

fn glow(p: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    const N: u32 = 16;
    let mut m = Mesh::default();
    m.colored_vertex(c, color);
    for i in 0..N {
        let a = i as f32 / N as f32 * std::f32::consts::TAU;
        m.colored_vertex(c + vec2(a.cos(), a.sin()) * r, Color32::TRANSPARENT);
    }
    for i in 0..N {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % N);
    }
    p.add(m);
}

/// Görseldeki en parlak `n` noktası (yerel en yüksek, birbirinden uzak): (konum 0..1, parlaklık 0..1).
fn brightest(img: &image::RgbaImage, n: usize) -> Vec<(Pos2, f32)> {
    let (w, h) = (img.width(), img.height());
    let step = 4;
    let lum = |x: u32, y: u32| {
        let p = img.get_pixel(x, y);
        0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
    };
    let mut cand: Vec<(u32, u32, f32)> = Vec::new();
    for y in (step..h.saturating_sub(step)).step_by(step as usize) {
        for x in (step..w.saturating_sub(step)).step_by(step as usize) {
            let v = lum(x, y);
            // Yıldız: çevresinden belirgin parlak küçük nokta (Samanyolu'nun bulutu değil).
            let around = (lum(x - step, y) + lum(x + step, y) + lum(x, y - step) + lum(x, y + step)) / 4.0;
            if v > 150.0 && v - around > 60.0 {
                cand.push((x, y, v));
            }
        }
    }
    cand.sort_by(|a, b| b.2.total_cmp(&a.2));
    let mut out: Vec<(Pos2, f32)> = Vec::new();
    for (x, y, v) in cand {
        let at = pos2(x as f32 / w as f32, y as f32 / h as f32);
        if out.iter().any(|(q, _)| (q.x - at.x).abs() < 0.03 && (q.y - at.y).abs() < 0.03) {
            continue;
        }
        out.push((at, ((v - 150.0) / 105.0).clamp(0.3, 1.0)));
        if out.len() >= n {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_real_stars_in_the_milky_way_photo() {
        let img = image::load_from_memory(include_bytes!("../../assets/zemin-yildiz.jpg")).unwrap().to_rgba8();
        let s = brightest(&img, 48);
        assert!(s.len() >= 20, "fotoğrafta parlak yıldızlar bulunmalı: {}", s.len());
        assert!(s.iter().all(|(p, b)| (0.0..=1.0).contains(&p.x) && (0.0..=1.0).contains(&p.y) && *b > 0.0));
    }
}
