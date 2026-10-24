//! Temanın malzemesini çizer: pencere arka planı (düz, gradyan, bulanık kapak) ve panel
//! yüzeyleri (düz, cam, neumorphic). Yerleşimler bileşenleri buraya bırakılan yüzeylerin
//! üstüne koyar; böylece aynı bileşenler her temada çalışır.

use eframe::egui::{self, Color32, CornerRadius, Mesh, Pos2, Rect, Shadow, Stroke, TextureHandle, TextureOptions, Vec2, pos2};

use super::App;
use crate::theme::{Background, Material, hex};

impl App {
    /// Geçerli vurgu: tema dinamikse ve kapak paleti varsa kapağın canlı rengi.
    pub(crate) fn accent(&self) -> Color32 {
        if self.t().dynamic_accent {
            if let Some(b) = &self.engine.state.lock().unwrap().backdrop {
                let [r, g, bl] = b.vibrant;
                return Color32::from_rgb(r, g, bl);
            }
        }
        hex(&self.t().accent)
    }

    /// Her karenin başında: kapak dokusunu tazele, vurgu değiştiyse egui görünümünü yeniden uygula.
    pub(crate) fn sync_skin(&mut self, ctx: &egui::Context) {
        let backdrop = self.engine.state.lock().unwrap().backdrop.clone();
        if let Some(b) = backdrop {
            if self.backdrop_tex.as_ref().is_none_or(|(g, _)| *g != b.generation) {
                let img = egui::ColorImage::from_rgba_unmultiplied(b.size, &b.rgba);
                let tex = ctx.load_texture("kapak-arka-plan", img, TextureOptions::LINEAR);
                self.backdrop_tex = Some((b.generation, tex));
            }
        }
        let accent = self.accent();
        if self.applied_accent != Some(accent) {
            self.t().apply(ctx, Some(accent));
            self.applied_accent = Some(accent);
        }
    }

    pub(crate) fn backdrop(&self) -> Option<&TextureHandle> {
        self.backdrop_tex.as_ref().map(|(_, t)| t)
    }

    /// Kare dokuyu ekranı dolduracak şekilde (taşanı kırparak) eşleyen UV dikdörtgeni.
    fn cover_uv(screen: Rect) -> Rect {
        let aspect = screen.width() / screen.height().max(1.0);
        if aspect >= 1.0 {
            let h = 1.0 / aspect;
            Rect::from_min_max(pos2(0.0, 0.5 - h / 2.0), pos2(1.0, 0.5 + h / 2.0))
        } else {
            let w = aspect;
            Rect::from_min_max(pos2(0.5 - w / 2.0, 0.0), pos2(0.5 + w / 2.0, 1.0))
        }
    }

    /// Pencerenin tamamı.
    pub(crate) fn paint_background(&self, painter: &egui::Painter, screen: Rect) {
        let bg = hex(&self.t().bg);
        match &self.t().background {
            Background::Solid => {
                painter.rect_filled(screen, 0, bg);
            }
            Background::Gradient { from, to, angle } => {
                gradient(painter, screen, hex(from), hex(to), *angle);
            }
            Background::AlbumArt { dim } => match self.backdrop() {
                Some(tex) => {
                    painter.image(tex.id(), screen, Self::cover_uv(screen), Color32::WHITE);
                    painter.rect_filled(screen, 0, Color32::from_black_alpha((dim * 255.0) as u8));
                }
                // Henüz kapak yok: temanın renklerinden yumuşak bir geçiş.
                None => gradient(painter, screen, hex(&self.t().panel), bg, 0.0),
            },
        }
    }

    /// Bir panelin yüzeyi. `rect` panelin tamamı, `screen` pencere (cam örneklemesi için).
    pub(crate) fn paint_surface(&self, painter: &egui::Painter, rect: Rect, screen: Rect, rounded: bool) {
        let t = self.t();
        let radius = if rounded { CornerRadius::same(t.radius as u8) } else { CornerRadius::ZERO };
        let panel = hex(&t.panel);
        match t.material {
            Material::Flat => {
                painter.rect_filled(rect, radius, panel);
            }
            Material::Glass => {
                let dark = !t.is_light();
                match (self.backdrop(), &t.background) {
                    (Some(tex), Background::AlbumArt { dim }) => {
                        // Arka planın bu panelin altına düşen kısmını, biraz daha aydınlık çiz.
                        let full = Self::cover_uv(screen);
                        let uv = Rect::from_min_max(
                            full.lerp_inside(((rect.min - screen.min) / screen.size()).to_pos2().to_vec2()),
                            full.lerp_inside(((rect.max - screen.min) / screen.size()).to_pos2().to_vec2()),
                        );
                        let mut mesh = Mesh::with_texture(tex.id());
                        mesh.add_rect_with_uv(rect, uv, Color32::WHITE);
                        painter.add(egui::Shape::mesh(mesh));
                        painter.rect_filled(rect, radius, Color32::from_black_alpha((dim * 0.6 * 255.0) as u8));
                    }
                    _ => {}
                }
                let tint = if dark { Color32::from_white_alpha(22) } else { Color32::from_white_alpha(150) };
                painter.rect_filled(rect, radius, tint);
                painter.rect_stroke(
                    rect.shrink(0.5),
                    radius,
                    Stroke::new(1.0, Color32::from_white_alpha(if dark { 34 } else { 200 })),
                    egui::StrokeKind::Inside,
                );
            }
            Material::Neumorphic => {
                let light = t.is_light();
                let dark_shadow = Shadow {
                    offset: [7, 7],
                    blur: 18,
                    spread: 0,
                    color: Color32::from_black_alpha(if light { 45 } else { 140 }),
                };
                let light_shadow = Shadow {
                    offset: [-6, -6],
                    blur: 16,
                    spread: 0,
                    color: Color32::from_white_alpha(if light { 200 } else { 10 }),
                };
                painter.add(dark_shadow.as_shape(rect, radius));
                painter.add(light_shadow.as_shape(rect, radius));
                painter.rect_filled(rect, radius, panel);
            }
        }
    }

    /// Yüzeyi biz çizdiğimiz için panel çerçeveleri saydam; sadece iç boşluk taşır.
    pub(crate) fn clear_frame(margin: i8) -> egui::Frame {
        egui::Frame::new().inner_margin(margin)
    }
}

/// `angle` derece: 0 = yukarıdan aşağı, 90 = soldan sağa.
fn gradient(painter: &egui::Painter, r: Rect, from: Color32, to: Color32, angle: f32) {
    let a = angle.to_radians();
    let dir = Vec2::new(a.sin(), a.cos());
    let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    let proj: Vec<f32> = corners.iter().map(|p| (*p - r.center()).dot(dir)).collect();
    let (lo, hi) = proj.iter().fold((f32::MAX, f32::MIN), |(l, h), &v| (l.min(v), h.max(v)));
    let mut mesh = Mesh::default();
    for (p, t) in corners.iter().zip(proj.iter()) {
        let k = ((t - lo) / (hi - lo).max(1e-3)).clamp(0.0, 1.0);
        mesh.colored_vertex(Pos2::new(p.x, p.y), lerp(from, to, k));
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}
