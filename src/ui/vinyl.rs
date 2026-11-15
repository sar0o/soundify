//! Plak kapak stili (büyük oynatıcı), SoundCloud'daki gibi: kapak plağın kutusu (kılıf), plak
//! arkasından sağa taşar ve döner. Çalmaya başlayınca plak kılıftan biraz daha dışarı kayar,
//! duraklayınca yavaşlayıp içeri döner.
//!
//! Plak görseli `assets/plak.png` (2048 px, `design/plak/gen.py` üretir: mikro oluklar, parça
//! ayırıcı halkalar, iki loblu ışık yıldızı, kenar pahı; lisans bizim). Gerçek plakta oluklar eş
//! merkezli olduğundan dönerken plak aynı görünür, ışık yerinde durur; bu yüzden görsel
//! döndürülmez, yalnız etiket (kapak) 33⅓ devirle döner. Duraklayınca ataletle yavaşlar, çalınca
//! hızlanır.

use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Stroke, TextureId, epaint::Vertex, pos2, vec2};
use std::f32::consts::TAU;

/// Dönüş durumu (parça değişse de sürer) ve plak fotoğrafının dokusu (ilk kullanımda yüklenir).
#[derive(Default)]
pub(crate) struct Vinyl {
    angle: f32,
    speed: f32,
    tex: Option<egui::TextureHandle>,
}

/// 33⅓ devir/dk (rad/sn).
const RPM33: f32 = 33.333 / 60.0 * TAU;
/// Fotoğraftaki etiketin yarıçapı (plağın yarıçapına oranı).
const LABEL: f32 = 0.352;

impl Vinyl {
    /// Her kare. Hâlâ dönüyorsa true (yeniden çizim gerekir).
    pub(crate) fn update(&mut self, playing: bool, dt: f32, reduced: bool) -> bool {
        let want = if playing && !reduced { RPM33 } else { 0.0 };
        // Kalkış ~1 sn, duruş ~1,5 sn (gerçek bir pikap tablası gibi).
        let k = if want > self.speed { 2.2 } else { 1.4 };
        self.speed += (want - self.speed) * (1.0 - (-k * dt).exp());
        if self.speed < 0.01 && want == 0.0 {
            self.speed = 0.0;
        }
        self.angle = (self.angle + self.speed * dt) % TAU;
        self.speed > 0.0
    }

    fn texture(&mut self, ctx: &egui::Context, small: bool) -> TextureId {
        self.tex
            .get_or_insert_with(|| {
                let mut img = image::load_from_memory(include_bytes!("../../assets/plak.png")).map(|i| i.to_rgba8()).unwrap_or_default();
                // "Hafif" profil dokuları 1024 ile sınırlar (`mem::texture_side`): plak yarıya iner.
                if small && img.width() > 1024 {
                    img = image::imageops::resize(&img, 1024, 1024, image::imageops::FilterType::Triangle);
                }
                let (w, h) = (img.width() as usize, img.height() as usize);
                let ci = egui::ColorImage::from_rgba_unmultiplied([w.max(1), h.max(1)], if w * h > 0 { img.as_raw() } else { &[0, 0, 0, 0] });
                // Mipmap: plak ekranda hep 2048'den küçük çizilir; süzmesiz küçülme olukları titretir.
                let opts = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
                ctx.load_texture("plak", ci, opts)
            })
            .id()
    }

    /// Kapak stili kapanınca doku bırakılır.
    pub(crate) fn release(&mut self) {
        self.tex = None;
    }
}

/// Kılıf genişliğinin kareye oranı ve plağın kılıftan taşma payı (kapalı / tam dönerken).
const SLEEVE: f32 = 0.78;
const OUT_REST: f32 = 0.26;
const OUT_SPIN: f32 = 0.40;
/// Plağın yarıçapı (kılıf genişliğine oranı).
const DISC: f32 = 0.47;

/// Kılıfın `rect` (kare) içindeki yeri: plak tam dışarıdayken bütün düzen ortalı kalır.
pub(crate) fn sleeve_rect(rect: Rect) -> Rect {
    let w = rect.width() * SLEEVE;
    let total = w * (0.5 + OUT_SPIN + DISC);
    let left = rect.center().x - total / 2.0;
    Rect::from_min_size(pos2(left, rect.center().y - w / 2.0), vec2(w, w))
}

/// Plağı ve kılıfı `rect`'in (kare) içine çiz: plak (fotoğraf sabit, `label` döner) kılıfın
/// arkasından sağa taşar; kılıf `label` kapağıdır.
pub(crate) fn paint(p: &egui::Painter, ctx: &egui::Context, rect: Rect, label: Option<TextureId>, tint: Color32, v: &mut Vinyl, small: bool) {
    let sleeve = sleeve_rect(rect);
    let w = sleeve.width();
    // Dönmeye başladıkça plak dışarı kayar (yumuşak: hız oranının karesi değil, kendisi).
    let spin = (v.speed / RPM33).clamp(0.0, 1.0);
    let out = OUT_REST + (OUT_SPIN - OUT_REST) * (spin * spin * (3.0 - 2.0 * spin));
    let r = w * DISC;
    let c = pos2(sleeve.center().x + w * out, sleeve.center().y);
    // Plağın altında yumuşak gölge.
    for i in 0..8 {
        let k = i as f32 / 8.0;
        p.circle_filled(c + vec2(0.0, r * 0.03), r * (1.0 + 0.04 * k), Color32::from_black_alpha((20.0 * (1.0 - k)) as u8));
    }
    let tex = v.texture(ctx, small);
    let mut m = Mesh::with_texture(tex);
    m.add_rect_with_uv(Rect::from_center_size(c, egui::Vec2::splat(r * 2.0)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    p.add(m);
    // Etiket: kapak, plakla döner; kenarında ince koyu çizgi, ortada mil deliği.
    let lr = r * LABEL;
    match label {
        Some(t) => disc_texture(p, c, lr, t, v.angle),
        None => {
            p.circle_filled(c, lr, tint);
        }
    }
    p.circle_stroke(c, lr, Stroke::new(1.0, Color32::from_black_alpha(150)));
    p.circle_filled(c, (r * 0.022).max(2.0), Color32::from_rgb(12, 12, 14));
    // Kılıf: plağın önünde, sağ kenarı plağa gölge düşürür.
    let radius = (w * 0.012).clamp(2.0, 6.0);
    for i in 0..12 {
        let k = i as f32 / 12.0;
        let grow = w * 0.05 * k;
        p.rect_filled(sleeve.expand(grow).translate(vec2(w * 0.012, w * 0.02)), radius + grow, Color32::from_black_alpha((26.0 * (1.0 - k)) as u8));
    }
    let shape = egui::epaint::RectShape::filled(sleeve, radius, if label.is_some() { Color32::WHITE } else { tint });
    p.add(match label {
        Some(t) => shape.with_texture(t, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))),
        None => shape,
    });
    // Karton kenarı: üstte ince ışık, sağda kılıfın ağzı (içe düşen koyu çizgi).
    p.rect_stroke(sleeve, radius, Stroke::new(1.0, Color32::from_white_alpha(22)), egui::StrokeKind::Inside);
    p.line_segment([sleeve.right_top() + vec2(-1.0, radius), sleeve.right_bottom() + vec2(-1.0, -radius)], Stroke::new(1.5, Color32::from_black_alpha(70)));
}

/// Dokuyu dönen bir daire olarak çiz (üçgen yelpazesi, doku koordinatları döner).
fn disc_texture(p: &egui::Painter, c: Pos2, r: f32, tex: TextureId, angle: f32) {
    const N: usize = 96;
    let mut m = Mesh::with_texture(tex);
    m.vertices.push(Vertex { pos: c, uv: pos2(0.5, 0.5), color: Color32::WHITE });
    for i in 0..=N {
        let a = i as f32 / N as f32 * TAU;
        let (s, co) = a.sin_cos();
        let ua = a - angle;
        m.vertices.push(Vertex { pos: c + vec2(co, s) * r, uv: pos2(0.5 + 0.5 * ua.cos(), 0.5 + 0.5 * ua.sin()), color: Color32::WHITE });
    }
    for i in 1..=N as u32 {
        m.add_triangle(0, i, i + 1);
    }
    p.add(egui::Shape::mesh(m));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spins_up_and_coasts_down() {
        let mut v = Vinyl::default();
        let dt = 1.0 / 60.0;
        for _ in 0..240 {
            v.update(true, dt, false);
        }
        assert!((v.speed - RPM33).abs() < 0.05, "33⅓'e çıkar: {}", v.speed);
        v.update(false, dt, false);
        assert!(v.speed > RPM33 * 0.9, "duraklayınca hemen durmaz (atalet)");
        for _ in 0..600 {
            v.update(false, dt, false);
        }
        assert_eq!(v.speed, 0.0);
        assert!(!v.update(false, dt, false), "durunca çizim gerekmez");
    }

    #[test]
    fn reduced_motion_never_spins() {
        let mut v = Vinyl::default();
        for _ in 0..120 {
            v.update(true, 1.0 / 60.0, true);
        }
        assert_eq!(v.speed, 0.0);
    }

    #[test]
    fn photo_asset_is_square_with_transparent_corners() {
        let img = image::load_from_memory(include_bytes!("../../assets/plak.png")).unwrap().to_rgba8();
        assert_eq!(img.width(), img.height());
        assert_eq!(img.get_pixel(0, 0)[3], 0);
        assert_eq!(img.get_pixel(img.width() / 2, img.height() / 2)[3], 255);
    }
}
