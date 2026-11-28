//! Sanatçı sahneleri: en çok dinlenen iki sanatçıya özel büyük oynatıcı zemini (Ayarlar →
//! Sanatçı sürprizleri ile kapanır). Çizim figürü yok; bir grafik tasarımcının yapacağı gibi
//! parçanın kendi kapağı işlenir:
//!
//! - **Playboi Carti** (Whole Lotta Red havası): kapak, kızıl tek renk baskı gibi, eski bir
//!   film makinesinden yansıtılıyormuş gibi: kare saniyede 12 kez hafifçe kayar ve titrer,
//!   ara ara film çizikleri ve toz, kalın gren, kararmış kenarlar. Vuruşta ışık bir an parlar.
//! - **Young Thug** (Slime Season havası): kapak asit yeşili tonda, önünde objektifin odak
//!   dışında kalmış yumuşak ışık lekeleri (bokeh) çok yavaş yükselir; vuruşta hafifçe parlarlar.
//!
//! Her şey zamanın saf fonksiyonu (durum yok); hareketi azalt açıkken çizilmez. Doku yalnız
//! gren için (160×162 px, bir kez); kapak zaten bellekte olan dokudur.

use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Stroke, TextureId, Vec2, epaint::Vertex, pos2, vec2};

/// Sahnesi olan sanatçılar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scene {
    Vamp,
    Slime,
}

/// Parçanın ilk sanatçısına göre sahne.
pub(crate) fn scene_for(artist: &str) -> Option<Scene> {
    let n: String = artist.split(", ").next().unwrap_or(artist).chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    match n.as_str() {
        "playboicarti" | "carti" => Some(Scene::Vamp),
        "youngthug" | "thugger" => Some(Scene::Slime),
        _ => None,
    }
}

/// Sahnelerin tek seferlik dokuları.
#[derive(Default)]
pub(crate) struct Scenes {
    grain: Option<egui::TextureHandle>,
}

/// Bir karede sahnenin girdileri.
pub(crate) struct Frame {
    pub stage: Rect,
    pub t: f64,
    /// Müziğin gücü (0..1) ve vuruş etkisi (0..1).
    pub energy: f32,
    pub punch: f32,
    /// Çalan parçanın kapağı (hazırsa).
    pub cover: Option<TextureId>,
    /// Müzik algısı (`ui::sense`): tempo, bantlar, vokal/satır sinyali.
    pub pulse: crate::ui::sense::Pulse,
}

impl Scenes {
    pub(crate) fn draw(&mut self, ctx: &egui::Context, p: &egui::Painter, scene: Scene, f: &Frame) {
        let grain = self.grain.get_or_insert_with(|| ctx.load_texture("sahne-gren", grain_image(), egui::TextureOptions::NEAREST_REPEAT)).id();
        match scene {
            Scene::Vamp => vamp(p, f, grain),
            Scene::Slime => slime(p, f, grain),
        }
    }
}

/// Kapağı sahneyi dolduracak kadar büyütüp (ortadan kırparak) `tint` ile çarparak çiz.
fn cover_fill(p: &egui::Painter, s: Rect, tex: TextureId, zoom: f32, offset: Vec2, tint: Color32) {
    let aspect = s.width() / s.height().max(1.0);
    let (uw, uh) = if aspect > 1.0 { (1.0, 1.0 / aspect) } else { (aspect, 1.0) };
    let uv = Rect::from_center_size(pos2(0.5, 0.5) + offset, vec2(uw, uh) / zoom);
    p.add(egui::epaint::RectShape::filled(s, crate::ui::ds::r_xl(), tint).with_texture(tex, uv));
}

fn grain_layer(p: &egui::Painter, s: Rect, grain: TextureId, t: f64, alpha: u8) {
    let frame = (t * 24.0).floor() as f32;
    let uv = Rect::from_min_size(pos2(hash(frame), hash(frame + 0.5)), vec2(s.width() / 160.0, s.height() / 162.0));
    p.add(egui::epaint::RectShape::filled(s, crate::ui::ds::r_xl(), Color32::from_white_alpha(alpha)).with_texture(grain, uv));
}

// ------------------------------------------------------------------ vamp

fn vamp(p: &egui::Painter, f: &Frame, grain: TextureId) {
    let s = f.stage;
    // Film makinesi: kare saniyede 12 kez değişir; her karede küçük kayma ve ışık titremesi.
    let fr = (f.t * 12.0).floor() as f32;
    // Kick kareyi daha sert oynatır, akı (trampet/efekt girişi) makarayı bir an titretir.
    let jitter = vec2(hash(fr * 1.3) - 0.5, hash(fr * 2.7) - 0.5) * (0.004 + 0.004 * f.pulse.kick + 0.005 * f.pulse.onset);
    // Vokal girince projektör lambası ısınır (kızıl ton bir tık parlar).
    let flicker = 0.93 + 0.07 * hash(fr * 0.71) + 0.12 * f.punch + 0.10 * f.pulse.onset + 0.10 * f.pulse.vocal_now;
    p.rect_filled(s, crate::ui::ds::r_xl(), Color32::from_rgb(10, 2, 4));
    if let Some(tex) = f.cover {
        let r = (160.0 * flicker).min(255.0) as u8;
        cover_fill(p, s, tex, 1.18, jitter, Color32::from_rgb(r, (18.0 * flicker) as u8, (26.0 * flicker) as u8));
        // Baskı gibi sert: koyu kısımlar daha koyu.
        p.rect_filled(s, crate::ui::ds::r_xl(), Color32::from_black_alpha(95));
    }
    vignette(p, s, Color32::from_rgba_unmultiplied(4, 0, 1, 210), 0.5);
    // Film çizikleri: bazı karelerde bir iki dikey, hafif eğri ince çizgi; hi-hat'li bölümlerde
    // makara daha yıpranmış (çizik sıklaşır), sözsüz köprüde film sakinleşir.
    if hash(fr * 3.1) > 0.55 - 0.22 * f.pulse.hats + 0.25 * f.pulse.instrumental {
        let n = 1 + (hash(fr * 5.3) * 2.0) as usize;
        for k in 0..n {
            let x = s.left() + s.width() * hash(fr * 7.9 + k as f32);
            let bend = (hash(fr * 2.2 + k as f32) - 0.5) * 6.0;
            let a = (30.0 + 50.0 * hash(fr * 4.4 + k as f32)) as u8;
            let pts = vec![pos2(x, s.top()), pos2(x + bend, s.center().y), pos2(x + bend * 0.3, s.bottom())];
            p.add(egui::Shape::line(pts, Stroke::new(0.8, Color32::from_white_alpha(a))));
        }
    }
    // Toz: her karede birkaç küçük leke ve kıl.
    for k in 0..7 {
        let at = pos2(s.left() + s.width() * hash(fr * 11.0 + k as f32 * 3.3), s.top() + s.height() * hash(fr * 13.0 + k as f32 * 1.7));
        let a = (20.0 + 60.0 * hash(fr + k as f32 * 9.1)) as u8;
        if k % 3 == 0 {
            let d = vec2(hash(fr * 1.1 + k as f32) - 0.5, hash(fr * 1.9 + k as f32) - 0.5) * 14.0;
            p.line_segment([at, at + d], Stroke::new(0.7, Color32::from_black_alpha(a)));
        } else {
            p.circle_filled(at, 0.8 + 1.4 * hash(fr * 3.0 + k as f32), Color32::from_white_alpha(a / 2));
        }
    }
    grain_layer(p, s, grain, f.t, 70);
}

// ------------------------------------------------------------------ slime

fn slime(p: &egui::Painter, f: &Frame, grain: TextureId) {
    let s = f.stage;
    let t = f.t as f32;
    p.rect_filled(s, crate::ui::ds::r_xl(), Color32::from_rgb(4, 14, 4));
    if let Some(tex) = f.cover {
        // Çok yavaş yakınlaşan, asit yeşili tonda kapak; kick'te belli belirsiz nefes alır.
        let zoom = 1.22 + 0.04 * (t * 0.05).sin() + 0.012 * f.pulse.kick;
        cover_fill(p, s, tex, zoom, vec2((t * 0.02).sin(), (t * 0.017).cos()) * 0.02, Color32::from_rgb(120, 230, 70));
        p.rect_filled(s, crate::ui::ds::r_xl(), Color32::from_black_alpha(120));
    }
    vignette(p, s, Color32::from_rgba_unmultiplied(0, 6, 0, 190), 0.45);
    // Bokeh: objektifin odak dışında kalmış ışıklar; farklı boy ve parlaklıkta, yavaş yükselir.
    for k in 0..16 {
        let fk = k as f32;
        let size = 18.0 + 70.0 * hash(fk * 1.7);
        // Tempo hızlandıkça ışıklar da biraz daha hızlı yükselir.
        let tempo = if f.pulse.bpm > 1.0 { (f.pulse.bpm / 120.0).clamp(0.7, 1.5) } else { 1.0 };
        let speed = (6.0 + 10.0 * hash(fk * 2.3)) * tempo;
        let span = s.height() + size * 2.0;
        let y = s.bottom() + size - (t * speed + hash(fk * 3.9) * span) % span;
        let x = s.left() + s.width() * hash(fk * 5.1) + (t * 0.2 + fk).sin() * 12.0;
        let base = 0.05 + 0.1 * hash(fk * 7.3);
        // Vokalde ışıklar hafif ısınır/parlar, sözsüz köprüde çekilir.
        let a = base * (1.0 + 1.5 * f.punch + 0.5 * f.energy + 0.6 * f.pulse.vocal_now) * (1.0 - 0.3 * f.pulse.instrumental);
        let warm = hash(fk * 9.7) > 0.7;
        let col = if warm { Color32::from_rgb(230, 255, 170) } else { Color32::from_rgb(140, 255, 110) };
        bokeh(p, pos2(x, y), size, col, a.min(0.35));
    }
    grain_layer(p, s, grain, f.t, 40);
}

/// Odak dışı ışık: kenarı hafifçe belirgin, içi düz ve soluk disk (gerçek bokeh gibi).
fn bokeh(p: &egui::Painter, c: Pos2, r: f32, color: Color32, a: f32) {
    const N: u32 = 40;
    let inner = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (255.0 * a * 0.8) as u8);
    let rim = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (255.0 * a) as u8);
    let mut m = Mesh::default();
    m.colored_vertex(c, inner);
    for (k, col) in [(0.86f32, inner), (0.97, rim), (1.0, Color32::TRANSPARENT)] {
        for i in 0..N {
            let ang = i as f32 / N as f32 * std::f32::consts::TAU;
            m.colored_vertex(c + vec2(ang.cos(), ang.sin()) * r * k, col);
        }
    }
    for i in 0..N {
        let j = (i + 1) % N;
        m.add_triangle(0, 1 + i, 1 + j);
        for ring in 0..2u32 {
            let (a0, b0) = (1 + ring * N, 1 + (ring + 1) * N);
            m.add_triangle(a0 + i, b0 + i, a0 + j);
            m.add_triangle(a0 + j, b0 + i, b0 + j);
        }
    }
    p.add(m);
}

/// Kenarlardan içe doğru kararma (dikdörtgen halka degradesi; tek ağ).
fn vignette(p: &egui::Painter, s: Rect, edge: Color32, inner: f32) {
    let mut m = Mesh::default();
    let c = s.center();
    let ring = |m: &mut Mesh, k: f32, col: Color32| {
        for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let corner = pos2(egui::lerp(s.left()..=s.right(), x), egui::lerp(s.top()..=s.bottom(), y));
            m.vertices.push(Vertex { pos: c + (corner - c) * k, uv: egui::epaint::WHITE_UV, color: col });
        }
    };
    ring(&mut m, 1.0, edge);
    ring(&mut m, 1.0 - inner * 0.5, Color32::TRANSPARENT);
    for i in 0..4u32 {
        let j = (i + 1) % 4;
        m.add_triangle(i, j, i + 4);
        m.add_triangle(j, j + 4, i + 4);
    }
    p.add(egui::Shape::mesh(m));
}

/// Film greni: rastgele açık ve koyu kum taneleri.
fn grain_image() -> egui::ColorImage {
    let (w, h) = (160usize, 162usize);
    let mut rng = 0x2545_F491_4F6C_DD1Du64;
    let mut px = Vec::with_capacity(w * h);
    for _ in 0..h {
        for _ in 0..w {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            let n = (rng % 1000) as f32 / 1000.0;
            px.push(if n > 0.9 { Color32::from_white_alpha(((n - 0.9) * 1400.0) as u8) } else { Color32::from_black_alpha((60.0 * n * n) as u8) });
        }
    }
    egui::ColorImage { size: [w, h], pixels: px, source_size: Vec2::new(w as f32, h as f32) }
}

/// 0..1 arası tekrar edilebilir sözde rastgele.
fn hash(x: f32) -> f32 {
    ((x * 12.9898).sin() * 43758.547).fract().abs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_first_artist_only() {
        assert_eq!(scene_for("Playboi Carti, Pi’erre Bourne"), Some(Scene::Vamp));
        assert_eq!(scene_for("Young Thug"), Some(Scene::Slime));
        assert_eq!(scene_for("Yeat, Young Thug"), None);
        assert_eq!(scene_for("Drake"), None);
    }

    #[test]
    fn hash_is_unit_range() {
        for i in 0..1000 {
            let h = hash(i as f32 * 0.37);
            assert!((0.0..1.0).contains(&h));
        }
    }
}
