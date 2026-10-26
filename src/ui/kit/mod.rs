//! Bileşen kiti: her sayfanın kullandığı tek uygulama. Ölçü ve renkler `ds`'den gelir.
//!
//! Çizim serbest konumludur (verilen dikdörtgene çizer); egui'nin akış düzeni yalnız
//! kaydırılan bölgelerde satır/kart ayırmak için kullanılır. Etkileşimli her parça
//! AccessKit etiketi taşır (ekran okuyucu ve arayüz testleri aynı adları görür).

pub(crate) mod button;
pub(crate) mod card;
pub(crate) mod dialog;
pub(crate) mod menu;
pub(crate) mod slider;
pub(crate) mod states;
pub(crate) mod toast;
pub(crate) mod track;

use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Galley, Mesh, Pos2, Rect, Response, Sense, Shadow, Stroke, Vec2, WidgetInfo,
    pos2,
    text::{LayoutJob, TextFormat, TextWrapping},
    vec2,
};

use super::{App, IMAGE_TTL, MAX_IMAGES, data, ds};

impl App {
    /// Kapak/fotoğraf: kare görseli `rect`'i dolduracak şekilde kırpar. Görsel yoksa ya da
    /// yüklenirken `fallback` renginde kutu (yer tutucu boyu sabit: görsel gelince kayma olmaz).
    /// Görünen görselleri takip edip en eskileri bellekten atar.
    pub(crate) fn image(&mut self, ui: &egui::Ui, url: Option<&str>, rect: Rect, radius: f32, fallback: Color32) {
        self.image_at(ui, url, rect, radius, fallback, egui::vec2(0.5, 0.5));
    }

    /// `image` gibi; kırpma `focus` noktasına yaslanır (0..1; geniş başlık görsellerinde
    /// yüzler üst kısımda: (0.5, 0.25)).
    pub(crate) fn image_at(&mut self, ui: &egui::Ui, url: Option<&str>, rect: Rect, radius: f32, fallback: Color32, focus: Vec2) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        ui.painter().rect_filled(rect, radius, fallback);
        let Some(url) = url.filter(|u| !u.is_empty()) else { return };
        let px = rect.width().max(rect.height()) * ui.ctx().pixels_per_point();
        let url = super::images::sized_uri(&data::art(url, px), px);
        let frame = ui.ctx().cumulative_frame_nr();
        let now = ui.input(|i| i.time);
        self.images.insert(url.clone(), (frame, now));
        // Sınır aşılınca en uzun süredir çizilmeyeni at; bu karede görüneni asla atma.
        while self.images.len() > MAX_IMAGES {
            let Some(old) = self.images.iter().filter(|(_, (f, _))| *f < frame).min_by_key(|(_, (f, _))| *f).map(|(u, _)| u.clone()) else {
                break;
            };
            self.images.remove(&old);
            ui.ctx().forget_image(&old);
        }
        // Birkaç saniyede bir: uzun süredir görülmeyen kapakları bırak.
        if now - self.images_swept > 5.0 {
            self.images_swept = now;
            let stale: Vec<String> = self.images.iter().filter(|(_, (f, t))| *f < frame && now - t > IMAGE_TTL).map(|(u, _)| u.clone()).collect();
            for u in stale {
                self.images.remove(&u);
                ui.ctx().forget_image(&u);
            }
        }
        // Kare görseller için; görselin gerçek oranı biliniyorsa ona göre (geniş başlıklar).
        let tex_aspect = ui.ctx().try_load_texture(&url, egui::TextureOptions::default(), egui::SizeHint::default()).ok().and_then(|t| t.size()).map_or(1.0, |s| s.x / s.y.max(1.0));
        let aspect = rect.width() / rect.height().max(1.0);
        let uv = if aspect >= tex_aspect {
            // Rect daha geniş: görselin bir yatay şeridi.
            let h = tex_aspect / aspect;
            let y0 = ((1.0 - h) * focus.y).clamp(0.0, 1.0 - h);
            Rect::from_min_max(pos2(0.0, y0), pos2(1.0, y0 + h))
        } else {
            let w = aspect / tex_aspect;
            let x0 = ((1.0 - w) * focus.x).clamp(0.0, 1.0 - w);
            Rect::from_min_max(pos2(x0, 0.0), pos2(x0 + w, 1.0))
        };
        egui::Image::new(url).uv(uv).corner_radius(CornerRadius::same(radius.clamp(0.0, 255.0) as u8)).paint_at(ui, rect);
    }

    /// Yuvarlak fotoğraf (avatar).
    pub(crate) fn avatar(&mut self, ui: &egui::Ui, url: Option<&str>, center: Pos2, r: f32) {
        self.image(ui, url, Rect::from_center_size(center, Vec2::splat(r * 2.0)), r, ds::BOX);
    }

    /// Kişi fotoğrafı (hesap, profil): fotoğraf yoksa ya da servisin boş varsayılanıysa ikon.
    pub(crate) fn person_avatar(&mut self, ui: &egui::Ui, url: Option<&str>, center: Pos2, r: f32) {
        match url.filter(|u| !u.contains("default_avatar")) {
            Some(u) => self.avatar(ui, Some(u), center, r),
            None => {
                ui.painter().circle_filled(center, r, ds::BOX);
                crate::icons::paint_at(ui.painter(), center, r * 0.95, crate::icons::Icon::User, ds::ICON);
            }
        }
    }

    /// 2×2 kapak mozaiği (yerel playlist'ler); tek kapak varsa o, hiç yoksa ikonlu kutu.
    pub(crate) fn mosaic(&mut self, ui: &egui::Ui, covers: &[String], rect: Rect, radius: f32, icon: crate::icons::Icon) {
        match covers.len() {
            0 => icon_tile(ui, rect, icon, radius),
            1..=3 => self.image(ui, Some(&covers[0]), rect, radius, ds::BOX),
            _ => {
                ui.painter().rect_filled(rect, radius, ds::BOX);
                let h = rect.size() / 2.0;
                for (i, c) in covers.iter().take(4).enumerate() {
                    let r = Rect::from_min_size(rect.min + vec2((i % 2) as f32 * h.x, (i / 2) as f32 * h.y), h);
                    self.image(ui, Some(c), r, 0.0, ds::BOX);
                }
                // Köşeleri kart zeminiyle yuvarla.
                ui.painter().rect_stroke(rect.expand(1.0), radius + 1.0, Stroke::new(2.0, ds::SURFACE), egui::StrokeKind::Inside);
            }
        }
    }
}

/// Görseli olmayan liste için koyu degrade üstünde ikon.
pub(crate) fn icon_tile(ui: &egui::Ui, rect: Rect, icon: crate::icons::Icon, radius: f32) {
    round_gradient(ui, rect, radius, Color32::from_rgb(54, 54, 58), Color32::from_rgb(30, 30, 32), true);
    crate::icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(rect.height() * 0.4)), icon, ds::TEXT2);
}

/// Beğenilen şarkılar kapağı: Spotify'ın mor-mavi degradesi yerine Soundify yeşili.
pub(crate) fn liked_tile(ui: &egui::Ui, rect: Rect, radius: f32) {
    round_gradient(ui, rect, radius, Color32::from_rgb(24, 120, 72), Color32::from_rgb(10, 52, 34), true);
    crate::icons::paint(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(rect.height() * 0.42)), crate::icons::Icon::HeartFill, ds::TEXT);
}

/// Erişilebilirlik etiketi: ekran okuyucu ve arayüz testleri bu adla bulur.
pub(crate) fn label(resp: &Response, kind: egui::Role, text: &str) {
    let text = text.to_string();
    let enabled = resp.enabled();
    resp.widget_info(|| WidgetInfo::labeled(kind, enabled, text.clone()));
}

/// Dikdörtgeni tıklanabilir yap (el imleci, etiket).
pub(crate) fn click(ui: &egui::Ui, rect: Rect, id: impl egui::AsIdSalt, name: &str) -> Response {
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    label(&resp, egui::Role::Button, name);
    resp
}

/// Klavye odağı halkası (Tab ile gelinince).
pub(crate) fn focus_ring(ui: &egui::Ui, resp: &Response, rect: Rect, radius: f32) {
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), radius + 2.0, Stroke::new(2.0, ds::FOCUS), egui::StrokeKind::Outside);
    }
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

/// Çok satırlı metin: en fazla `rows` satır; yüksekliği döner.
pub(crate) fn text_wrapped(ui: &egui::Ui, pos: Pos2, s: &str, font: FontId, color: Color32, max_w: f32, rows: usize) -> f32 {
    let mut job = LayoutJob::single_section(s.to_owned(), TextFormat::simple(font, color));
    job.wrap = TextWrapping { max_width: max_w.max(1.0), max_rows: rows, break_anywhere: false, overflow_character: Some('…') };
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let h = g.size().y;
    ui.painter().galley(pos, g, color);
    h
}

/// Çok satırlı yerleşim (satır sayısını ölçmek için; çizmez).
pub(crate) fn galley_wrapped(ui: &egui::Ui, s: &str, font: FontId, color: Color32, max_w: f32, rows: usize) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(s.to_owned(), TextFormat::simple(font, color));
    job.wrap = TextWrapping { max_width: max_w.max(1.0), max_rows: rows, break_anywhere: false, overflow_character: Some('…') };
    ui.fonts_mut(|f| f.layout_job(job))
}

/// Satırları ortalanmış çok satırlı metin; `center_top` ilk satırın üst ortası. Yüksekliği döner.
pub(crate) fn text_wrapped_centered(ui: &egui::Ui, center_top: Pos2, s: &str, font: FontId, color: Color32, max_w: f32, rows: usize) -> f32 {
    let mut job = LayoutJob::single_section(s.to_owned(), TextFormat::simple(font, color));
    job.wrap = TextWrapping { max_width: max_w.max(1.0), max_rows: rows, break_anywhere: false, overflow_character: Some('…') };
    job.halign = egui::Align::Center;
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let h = g.size().y;
    ui.painter().galley(center_top, g, color);
    h
}

/// Harf aralıklı küçük başlık ("KÜTÜPHANE").
pub(crate) fn text_spaced(ui: &egui::Ui, pos: Pos2, align: Align2, s: &str, color: Color32) {
    let mut fmt = TextFormat::simple(ds::label(), color);
    fmt.extra_letter_spacing = ds::LABEL_SPACING;
    let g = ui.fonts_mut(|f| f.layout_job(LayoutJob::single_section(s.to_owned(), fmt)));
    let r = align.anchor_size(pos, g.size());
    ui.painter().galley(r.min, g, color);
}

/// Yumuşak gölge.
pub(crate) fn shadow(ui: &egui::Ui, rect: Rect, radius: f32, blur: u8, offset: [i8; 2], color: Color32) {
    let s = Shadow { offset, blur, spread: 0, color };
    ui.painter().add(s.as_shape(rect, CornerRadius::same(radius as u8)));
}

/// Köşeleri yuvarlak degrade: yuvarlak dikdörtgenin kenar noktalarından yelpaze ağı.
pub(crate) fn round_gradient(ui: &egui::Ui, rect: Rect, radius: impl Into<egui::epaint::CornerRadiusF32>, from: Color32, to: Color32, vertical: bool) {
    let mut path = Vec::new();
    egui::epaint::tessellator::path::rounded_rectangle(&mut path, egui::epaint::RoundedRect::new(rect, radius));
    let col = |p: Pos2| {
        let t = if vertical { (p.y - rect.top()) / rect.height().max(1.0) } else { (p.x - rect.left()) / rect.width().max(1.0) };
        ds::mix(from, to, t)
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

pub(crate) fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Kaydırılabilir yatay şerit (raflar). İçerik taşıyorsa üzerine gelince iki yanda ok
/// düğmeleri belirir (fareyle de kaydırılabilsin; trackpad zaten yatay kaydırır).
pub(crate) fn hscroll<R>(ui: &mut egui::Ui, rect: Rect, id: impl egui::AsIdSalt + Copy, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Min)));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    let target_id = ui.make_persistent_id(("serit-hedef", id));
    let mut area = egui::ScrollArea::horizontal()
        .id_salt(id)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .auto_shrink([false, false]);
    if let Some(t) = ui.data_mut(|d| d.remove_temp::<f32>(target_id)) {
        area = area.horizontal_scroll_offset(t);
    }
    let out = area.show(&mut child, |ui| add(ui));
    let offset = out.state.clamped_offset().x;
    let max = (out.content_size.x - out.inner_rect.width()).max(0.0);
    if max > 1.0 && ui.rect_contains_pointer(rect) {
        let step = rect.width() * 0.8;
        // Kapakların ortası (alttaki metin satırları hariç).
        let y = rect.top() + (rect.height() - 56.0).max(40.0) / 2.0;
        if offset > 1.0 {
            let b = Rect::from_center_size(pos2(rect.left() + 22.0, y), Vec2::splat(38.0));
            if button::IconButton::new(crate::icons::Icon::Back, "Sola kaydır").id(("serit-sol", id)).circle(ds::POPUP).fg(ds::TEXT).glyph(18.0).show(ui, b).clicked() {
                ui.data_mut(|d| d.insert_temp(target_id, (offset - step).max(0.0)));
            }
        }
        if offset < max - 1.0 {
            let b = Rect::from_center_size(pos2(rect.right() - 22.0, y), Vec2::splat(38.0));
            if button::IconButton::new(crate::icons::Icon::Forward, "Sağa kaydır").id(("serit-sag", id)).circle(ds::POPUP).fg(ds::TEXT).glyph(18.0).show(ui, b).clicked() {
                ui.data_mut(|d| d.insert_temp(target_id, (offset + step).min(max)));
            }
        }
    }
    out.inner
}

/// Dikdörtgen içinde dikey kaydırılan bölge.
pub(crate) fn vscroll<R>(ui: &mut egui::Ui, rect: Rect, id: impl egui::AsIdSalt, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(&mut child, |ui| add(ui)).inner
}

/// Akış düzeninde sabit boyutlu alan ayırır (kaydırma bölgelerinde serbest çizim için).
pub(crate) fn alloc(ui: &mut egui::Ui, size: Vec2) -> (Rect, Response) {
    ui.allocate_exact_size(size, Sense::click())
}

/// Yalnız yer ayırır (tıklama almaz; altındaki öğeleri engellemez).
pub(crate) fn space(ui: &mut egui::Ui, size: Vec2) -> Rect {
    ui.allocate_exact_size(size, Sense::hover()).0
}

/// Bölüm başlığı + sağda isteğe bağlı "Tümünü göster"; bağlantı tıklandıysa true.
pub(crate) fn section(ui: &mut egui::Ui, id: &str, title: &str, more: Option<&str>) -> bool {
    let w = ui.available_width();
    ui.add_space(ds::S6);
    let r = space(ui, vec2(w, 32.0));
    text(ui, r.left_center(), Align2::LEFT_CENTER, title, ds::h2(), ds::TEXT, w * 0.7);
    let mut clicked = false;
    if let Some(label) = more {
        let g = galley(ui, label, ds::title_bold(), ds::TEXT2, 220.0);
        let lr = Align2::RIGHT_CENTER.anchor_size(r.right_center(), g.size());
        let resp = click(ui, lr.expand(6.0), ("bolum-daha", id), label);
        let col = if resp.hovered() { ds::TEXT } else { ds::TEXT2 };
        ui.painter().galley(lr.min, g, col);
        if resp.hovered() {
            ui.painter().line_segment([lr.left_bottom(), lr.right_bottom()], Stroke::new(1.0, col));
        }
        focus_ring(ui, &resp, lr, 4.0);
        clicked = resp.clicked();
    }
    ui.add_space(ds::S3);
    clicked
}
