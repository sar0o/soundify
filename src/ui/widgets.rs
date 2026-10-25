//! Yerleşimlerin ortak çizim parçaları. Hepsi serbest konumlu: verilen dikdörtgene çizer,
//! tıklama/sürükleme için `Response` döner. Böylece referans tasarımlardaki ölçüler birebir
//! uygulanabiliyor (egui'nin akış düzenine sıkışmadan).

use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Galley, Mesh, Pos2, Rect, Response, Sense, Shadow, Stroke, Vec2, pos2,
    text::{LayoutJob, TextFormat, TextWrapping},
    vec2,
};

use super::{App, MAX_IMAGES, data};
use crate::{
    icons::{self, Icon},
    model::Track,
};

impl App {
    /// Kapak/fotoğraf: kare görseli `rect`'i dolduracak şekilde kırpar (cover). Görsel yoksa
    /// `fallback` renginde dolu kutu. Görünen görselleri takip edip en eskileri bellekten atar.
    pub(crate) fn image(&mut self, ui: &egui::Ui, url: Option<&str>, rect: Rect, radius: f32, fallback: Color32) {
        let Some(url) = url else {
            ui.painter().rect_filled(rect, radius, fallback);
            return;
        };
        // Ekran dışındaki görseli isteme: uzun sayfalar yüzlerce kapağı birden indirmesin.
        if !ui.is_rect_visible(rect) {
            return;
        }
        let url = data::art(url, rect.width().max(rect.height()) * ui.ctx().pixels_per_point());
        let frame = ui.ctx().cumulative_frame_nr();
        self.images.insert(url.clone(), frame);
        // Sınır aşılınca en uzun süredir çizilmeyeni at; bu karede görüneni asla atma.
        while self.images.len() > MAX_IMAGES {
            let Some((old, _)) = self.images.iter().filter(|(_, f)| **f < frame).min_by_key(|(_, f)| **f).map(|(u, f)| (u.clone(), *f)) else {
                break;
            };
            self.images.remove(&old);
            ui.ctx().forget_image(&old);
        }
        let aspect = rect.width() / rect.height().max(1.0);
        let uv = if aspect >= 1.0 {
            let h = 1.0 / aspect;
            Rect::from_min_max(pos2(0.0, 0.5 - h / 2.0), pos2(1.0, 0.5 + h / 2.0))
        } else {
            Rect::from_min_max(pos2(0.5 - aspect / 2.0, 0.0), pos2(0.5 + aspect / 2.0, 1.0))
        };
        ui.painter().rect_filled(rect, radius, fallback);
        egui::Image::new(url)
            .uv(uv)
            .corner_radius(CornerRadius::same(radius.clamp(0.0, 255.0) as u8))
            .paint_at(ui, rect);
    }

    /// Yuvarlak fotoğraf (avatar).
    pub(crate) fn avatar(&mut self, ui: &egui::Ui, url: Option<&str>, center: Pos2, r: f32, fallback: Color32) {
        self.image(ui, url, Rect::from_center_size(center, Vec2::splat(r * 2.0)), r, fallback);
    }

    /// Parça kapağı için sağ tık menüsü + çift tık yoksa tek tık çalma; yerleşimler kartlarda kullanır.
    pub(crate) fn track_menu(&self, resp: &Response, track: &Track) {
        resp.context_menu(|ui| self.track_menu_items(ui, track));
    }

    pub(crate) fn track_menu_items(&self, ui: &mut egui::Ui, track: &Track) {
        use crate::engine::Cmd;
        if ui.button("Sıradaki olarak çal").clicked() {
            self.engine.send(Cmd::PlayNext(track.clone()));
            ui.close();
        }
        if ui.button("Kuyruğa ekle").clicked() {
            self.engine.send(Cmd::Enqueue(track.clone()));
            ui.close();
        }
        if ui.button("Bu parçadan radyo başlat").clicked() {
            self.engine.send(Cmd::StartRadio(track.clone()));
            ui.close();
        }
        let liked = self.is_liked(track);
        if ui.button(if liked { "Beğenilerden çıkar" } else { "Beğen" }).clicked() {
            self.engine.send(Cmd::ToggleLike(track.clone()));
            ui.close();
        }
        let locals = self.locals();
        ui.menu_button("Karışık playlist'e ekle", |ui| {
            for p in &locals {
                if ui.button(&p.name).clicked() {
                    self.engine.send(Cmd::AddToLocal(p.id, vec![track.clone()]));
                    ui.close();
                }
            }
            if !locals.is_empty() {
                ui.separator();
            }
            if ui.button("+ Yeni karışık playlist").clicked() {
                let name = self.new_local_name();
                self.engine.send(Cmd::CreateLocal { name, add: vec![track.clone()] });
                ui.close();
            }
        });
    }
}

/// Dikdörtgeni tıklanabilir yap.
pub(crate) fn click(ui: &egui::Ui, rect: Rect, id: impl std::hash::Hash + std::fmt::Debug) -> Response {
    ui.interact(rect, ui.scope_id().with(id), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Tek satır, sığmazsa "…" ile kısalan metin.
pub(crate) fn galley(ui: &egui::Ui, text: &str, font: FontId, color: Color32, max_w: f32) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat::simple(font, color));
    job.wrap = TextWrapping { max_width: max_w.max(1.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    ui.fonts_mut(|f| f.layout_job(job))
}

/// Metni `pos`'a, `align`'a göre yerleştirip çizer; genişliği döner.
pub(crate) fn text(ui: &egui::Ui, pos: Pos2, align: Align2, s: &str, font: FontId, color: Color32, max_w: f32) -> f32 {
    let g = galley(ui, s, font, color, max_w);
    let r = align.anchor_size(pos, g.size());
    let w = g.size().x;
    ui.painter().galley(r.min, g, color);
    w
}

/// Çok satırlı metin (kahraman başlıklar): en fazla `rows` satır.
pub(crate) fn text_wrapped(ui: &egui::Ui, pos: Pos2, s: &str, font: FontId, color: Color32, max_w: f32, rows: usize) -> f32 {
    let mut job = LayoutJob::single_section(s.to_owned(), TextFormat::simple(font, color));
    job.wrap = TextWrapping { max_width: max_w, max_rows: rows, break_anywhere: false, overflow_character: Some('…') };
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let h = g.size().y;
    ui.painter().galley(pos, g, color);
    h
}

/// Dairesel düğme (arka planlı), ortada simge.
pub(crate) fn circle_button(ui: &egui::Ui, rect: Rect, id: impl std::hash::Hash + std::fmt::Debug, icon: Icon, bg: Color32, fg: Color32) -> Response {
    let resp = click(ui, rect, id);
    let bg = if resp.hovered() { lighten(bg, 0.08) } else { bg };
    ui.painter().circle_filled(rect.center(), rect.width() / 2.0, bg);
    let s = rect.width() * 0.42;
    icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(s)), icon, fg);
    resp
}

/// Kutulu simge (yuvarlak kare zemin).
pub(crate) fn icon_box(ui: &egui::Ui, rect: Rect, icon: Icon, bg: Color32, fg: Color32, radius: f32) {
    ui.painter().rect_filled(rect, radius, bg);
    icons::paint(ui.painter(), Rect::from_center_size(rect.center(), rect.size() * 0.5), icon, fg);
}

/// Kısmi halka (ilerleme): `frac` 0..1, saat 12'den başlar.
pub(crate) fn ring(ui: &egui::Ui, c: Pos2, r: f32, frac: f32, color: Color32, width: f32) {
    let n = 48;
    let end = frac.clamp(0.0, 1.0) * std::f32::consts::TAU;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + end * i as f32 / n as f32;
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    ui.painter().add(egui::Shape::line(pts, Stroke::new(width, color)));
}

/// Çalıyor göstergesi: üç ekolayzır çubuğu (oynarken titreşir).
pub(crate) fn eq_bars(ui: &egui::Ui, rect: Rect, color: Color32, animate: bool) {
    let t = ui.input(|i| i.time) as f32;
    for i in 0..3 {
        let phase = if animate { (t * (5.0 + i as f32 * 1.7)).sin() * 0.5 + 0.5 } else { [0.5, 0.9, 0.65][i] };
        let h = rect.height() * (0.35 + 0.65 * phase);
        let w = rect.width() / 5.0;
        let x = rect.left() + i as f32 * w * 2.0;
        ui.painter().rect_filled(Rect::from_min_max(pos2(x, rect.bottom() - h), pos2(x + w, rect.bottom())), 1.0, color);
    }
    if animate {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
    }
}

/// Yatay kaydırıcı (ilerleme/ses). Tıklanan ya da sürüklenen yeni değeri döner.
/// `knob`: tutamaç rengi (None = tutamaç yok, sadece çizgi).
#[allow(clippy::too_many_arguments)]
pub(crate) fn slider(
    ui: &egui::Ui,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    frac: f32,
    track: Color32,
    fill: Color32,
    knob: Option<(Color32, f32)>,
    thickness: f32,
) -> Option<f32> {
    let hit = rect.expand2(vec2(0.0, 6.0));
    let resp = ui.interact(hit, ui.scope_id().with(id), Sense::click_and_drag());
    let line = Rect::from_center_size(rect.center(), vec2(rect.width(), thickness));
    let f = frac.clamp(0.0, 1.0);
    ui.painter().rect_filled(line, thickness / 2.0, track);
    let filled = Rect::from_min_max(line.min, pos2(line.left() + line.width() * f, line.bottom()));
    ui.painter().rect_filled(filled, thickness / 2.0, fill);
    let show_knob = knob.is_some() && (resp.hovered() || resp.dragged() || knob.is_some_and(|(_, r)| r > 0.0));
    if let (true, Some((kc, kr))) = (show_knob, knob) {
        let kr = if kr > 0.0 { kr } else { thickness * 1.6 };
        ui.painter().circle_filled(pos2(filled.right(), line.center().y), kr, kc);
    }
    if (resp.dragged() || resp.clicked())
        && let Some(p) = resp.interact_pointer_pos()
    {
        return Some(((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0));
    }
    None
}

/// Hap biçimli ses kaydırıcısı (Gece teması: anahtar görünümlü yeşil hap).
pub(crate) fn pill_slider(ui: &egui::Ui, rect: Rect, id: impl std::hash::Hash + std::fmt::Debug, value: f32, track: Color32, fill: Color32, knob: Color32) -> Option<f32> {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click_and_drag());
    let r = rect.height() / 2.0;
    let v = value.clamp(0.0, 1.0);
    ui.painter().rect_filled(rect, r, track);
    let kx = rect.left() + r + (rect.width() - 2.0 * r) * v;
    ui.painter().rect_filled(Rect::from_min_max(rect.min, pos2(kx + r, rect.bottom())), r, fill);
    ui.painter().circle_filled(pos2(kx, rect.center().y), r - 3.0, knob);
    if (resp.dragged() || resp.clicked())
        && let Some(p) = resp.interact_pointer_pos()
    {
        return Some(((p.x - rect.left() - r) / (rect.width() - 2.0 * r)).clamp(0.0, 1.0));
    }
    None
}

/// Yumuşak gölge.
pub(crate) fn shadow(ui: &egui::Ui, rect: Rect, radius: f32, blur: u8, offset: [i8; 2], color: Color32) {
    let s = Shadow { offset, blur, spread: 0, color };
    ui.painter().add(s.as_shape(rect, CornerRadius::same(radius as u8)));
}

/// Dikey gradyan (köşesiz; köşeli kartlarda önce gradyan sonra kenarı maskeleyen çerçeve çizilir).
pub(crate) fn vgradient(ui: &egui::Ui, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// Köşeleri yuvarlak gradyan. `vgradient`/`hgradient` köşesiz olduğundan kart köşelerinden
/// taşıyordu; burada yuvarlak dikdörtgenin kenar noktalarından bir yelpaze ağı kuruluyor.
/// Renk konuma göre doğrusal olduğundan üçgen içi enterpolasyon birebir doğru.
pub(crate) fn round_gradient(ui: &egui::Ui, rect: Rect, radius: impl Into<egui::epaint::CornerRadiusF32>, from: Color32, to: Color32, vertical: bool) {
    let mut path = Vec::new();
    egui::epaint::tessellator::path::rounded_rectangle(&mut path, egui::epaint::RoundedRect::new(rect, radius));
    let col = |p: Pos2| {
        let t = if vertical { (p.y - rect.top()) / rect.height().max(1.0) } else { (p.x - rect.left()) / rect.width().max(1.0) };
        let t = t.clamp(0.0, 1.0);
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Color32::from_rgba_premultiplied(m(from.r(), to.r()), m(from.g(), to.g()), m(from.b(), to.b()), m(from.a(), to.a()))
    };
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.center(), col(rect.center()));
    for p in &path {
        mesh.colored_vertex(*p, col(*p));
    }
    let n = path.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    ui.painter().add(egui::Shape::mesh(mesh));
}

pub(crate) fn hgradient(ui: &egui::Ui, rect: Rect, left: Color32, right: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// Rengi beyaza doğru aç (k: 0..1).
pub(crate) fn lighten(c: Color32, k: f32) -> Color32 {
    let m = |x: u8| (x as f32 + (255.0 - x as f32) * k) as u8;
    Color32::from_rgba_unmultiplied(m(c.r()), m(c.g()), m(c.b()), c.a())
}

pub(crate) fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Başlık + sağda "Tümünü gör" bağlantısı; bağlantıya tıklanırsa true.
#[allow(clippy::too_many_arguments)]
pub(crate) fn section_header(
    ui: &egui::Ui,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    title: &str,
    font: FontId,
    color: Color32,
    see_all: Option<(&str, FontId, Color32)>,
) -> bool {
    text(ui, rect.left_center(), Align2::LEFT_CENTER, title, font, color, rect.width() * 0.7);
    if let Some((label, f, c)) = see_all {
        let g = galley(ui, label, f, c, 200.0);
        let r = Align2::RIGHT_CENTER.anchor_size(rect.right_center(), g.size());
        let resp = click(ui, r.expand(4.0), id);
        let col = if resp.hovered() { lighten(c, 0.3) } else { c };
        ui.painter().galley(r.min, g, col);
        return resp.clicked();
    }
    false
}

/// Kaydırılabilir yatay şerit: içerik genişliği `content_w`; fare tekerleği/yatay kaydırma ile kayar.
pub(crate) fn hscroll<R>(ui: &mut egui::Ui, rect: Rect, id: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Min)));
    egui::ScrollArea::horizontal()
        .id_salt(id)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .auto_shrink([false, false])
        .show(&mut child, |ui| add(ui))
        .inner
}

/// İçerik dikdörtgeni içinde dikey kaydırılan bölge.
pub(crate) fn vscroll<R>(ui: &mut egui::Ui, rect: Rect, id: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
    egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(&mut child, |ui| add(ui)).inner
}

/// Akış düzeninde sabit boyutlu boş alan ayırıp dikdörtgenini döner (kaydırma bölgelerinde
/// serbest çizim için).
pub(crate) fn alloc(ui: &mut egui::Ui, size: Vec2) -> (Rect, Response) {
    ui.allocate_exact_size(size, Sense::click())
}

/// Harf aralıklı küçük başlık ("LIBRARY", "PLAYLISTS").
pub(crate) fn text_spaced(ui: &egui::Ui, pos: Pos2, align: Align2, s: &str, font: FontId, color: Color32, spacing: f32) {
    let mut fmt = TextFormat::simple(font, color);
    fmt.extra_letter_spacing = spacing;
    let job = LayoutJob::single_section(s.to_owned(), fmt);
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let r = align.anchor_size(pos, g.size());
    ui.painter().galley(r.min, g, color);
}
