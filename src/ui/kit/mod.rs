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
        let clip = ui.clip_rect();
        if !clip.intersects(rect) {
            // Görünür alanın hemen ötesindekiler (kayan raflar, sayfanın altı) önceden çözülür:
            // kaydırınca kapak hazır gelir. Çizilmez.
            // Bellek sınırına yaklaşıldıysa yapılmaz; önden yüklenenler sınır aşılınca ilk atılır
            // (görünenler hiçbir zaman onlar için atılmaz).
            let ahead = clip.expand2(vec2(clip.width() * 0.75, clip.height() * 0.75));
            if let Some(u) = url.filter(|u| !u.is_empty())
                && ahead.intersects(rect)
                && self.images.len() < MAX_IMAGES * 3 / 4
            {
                let px = rect.width().max(rect.height()) * ui.ctx().pixels_per_point();
                let uri = super::images::sized_uri(&data::art(u, px), px);
                let frame = ui.ctx().cumulative_frame_nr().saturating_sub(3);
                let now = ui.input(|i| i.time);
                self.images.entry(uri.clone()).or_insert(super::ImageUse { frame, seen: now, ready_at: f64::NEG_INFINITY, pending: false });
                let _ = ui.ctx().try_load_texture(&uri, egui::TextureOptions::default(), egui::SizeHint::default());
            }
            return;
        }
        ui.painter().rect_filled(rect, radius, fallback);
        let Some(url) = url.filter(|u| !u.is_empty()) else { return };
        let px = rect.width().max(rect.height()) * ui.ctx().pixels_per_point();
        let url = super::images::sized_uri(&data::art(url, px), px);
        self.keep_image(ui, &url);
        let tex = ui.ctx().try_load_texture(&url, egui::TextureOptions::default(), egui::SizeHint::default()).ok().and_then(|t| t.size());
        // Görsel gelince (ilk görüldüğünde hazır değildiyse) kısa bir solmayla belirir.
        let now = ui.input(|i| i.time);
        let alpha = match (tex.is_some(), self.images.get_mut(&url)) {
            (false, Some(st)) => {
                st.pending = true;
                0.0
            }
            (true, Some(st)) if st.pending => {
                st.pending = false;
                st.ready_at = now;
                0.0
            }
            (true, Some(st)) => (((now - st.ready_at) / 0.22) as f32).clamp(0.0, 1.0),
            _ => 1.0,
        };
        if alpha < 1.0 && tex.is_some() && !ds::reduced(ui.ctx()) {
            if std::env::var_os("SOUNDIFY_YENIDEN_CIZIM").is_some() {
                log::info!("solma {url} alfa={alpha} hazır={:?}", self.images.get(&url).map(|s| (s.ready_at, s.pending, now)));
            }
            ui.ctx().request_repaint();
        }
        let alpha = if ds::reduced(ui.ctx()) && tex.is_some() { 1.0 } else { alpha };
        // Kare görseller için; görselin gerçek oranı biliniyorsa ona göre (geniş başlıklar).
        let tex_aspect = tex.map_or(1.0, |s| s.x / s.y.max(1.0));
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
        if alpha > 0.0 {
            egui::Image::new(url).uv(uv).corner_radius(CornerRadius::same(radius.clamp(0.0, 255.0) as u8)).tint(Color32::WHITE.gamma_multiply(alpha)).paint_at(ui, rect);
        }
    }

    /// Görseli LRU'ya işle: sınır aşılınca en uzun süredir çizilmeyen, birkaç saniyede bir de
    /// `IMAGE_TTL` boyunca görülmeyenler bellekten atılır (bu karede görünen asla atılmaz).
    fn keep_image(&mut self, ui: &egui::Ui, uri: &str) {
        let frame = ui.ctx().cumulative_frame_nr();
        let now = ui.input(|i| i.time);
        let e = self.images.entry(uri.to_string()).or_insert(super::ImageUse { frame, seen: now, ready_at: f64::NEG_INFINITY, pending: false });
        e.frame = frame;
        e.seen = now;
        while self.images.len() > MAX_IMAGES {
            let Some(old) = self.images.iter().filter(|(_, u)| u.frame < frame).min_by_key(|(_, u)| u.frame).map(|(u, _)| u.clone()) else {
                break;
            };
            self.images.remove(&old);
            ui.ctx().forget_image(&old);
        }
        if now - self.images_swept > 5.0 {
            self.images_swept = now;
            let stale: Vec<String> = self.images.iter().filter(|(_, u)| u.frame < frame && now - u.seen > IMAGE_TTL).map(|(u, _)| u.clone()).collect();
            for u in stale {
                self.images.remove(&u);
                ui.ctx().forget_image(&u);
            }
        }
    }

    /// Kapaktan bulanık zemin: kapak 20 px'e küçültülüp ekran kartının yumuşak büyütmesiyle
    /// gerilir (bulanıklık filtresi kadar pahalı değil; dokusu ~2 KB). `drift` verilirse
    /// görselin içinde yavaşça dolaşan bir pencere gösterilir (canlı zemin). Görsel hazırsa true.
    pub(crate) fn backdrop(&mut self, ui: &egui::Ui, url: Option<&str>, rect: Rect, radius: f32, drift: Option<f64>) -> bool {
        let Some(url) = url.filter(|u| !u.is_empty()) else { return false };
        let uri = format!("{}#20", data::art(url, 64.0));
        self.keep_image(ui, &uri);
        let ready = ui.ctx().try_load_texture(&uri, egui::TextureOptions::LINEAR, egui::SizeHint::default()).ok().is_some_and(|t| t.size().is_some());
        if !ready {
            return false;
        }
        let aspect = rect.height() / rect.width().max(1.0);
        let (w, h) = if aspect <= 1.0 { (0.72, 0.72 * aspect) } else { (0.72 / aspect, 0.72) };
        let (cx, cy) = match drift {
            Some(t) => (0.5 + 0.13 * (t * 0.045 * std::f64::consts::TAU).sin() as f32, 0.5 + 0.13 * (t * 0.031 * std::f64::consts::TAU).cos() as f32),
            None => (0.5, 0.5),
        };
        let uv = Rect::from_center_size(pos2(cx.clamp(w / 2.0, 1.0 - w / 2.0), cy.clamp(h / 2.0, 1.0 - h / 2.0)), vec2(w, h));
        egui::Image::new(uri).uv(uv).corner_radius(CornerRadius::same(radius.clamp(0.0, 255.0) as u8)).paint_at(ui, rect);
        true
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

/// Kısayol yazımı: macOS sembolleri (⌘ ⌥ ⇧ ⌃) Windows ve Linux'ta Ctrl/Alt/Shift olur
/// ("Sonraki (⌃⌘→)" → "Sonraki (Ctrl+→)"). macOS'ta olduğu gibi kalır.
pub(crate) fn keys(s: &str) -> std::borrow::Cow<'_, str> {
    if cfg!(target_os = "macos") || !s.contains(['⌘', '⌥', '⇧', '⌃']) {
        return std::borrow::Cow::Borrowed(s);
    }
    std::borrow::Cow::Owned(pc_keys(s))
}

fn pc_keys(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let mut mods: Vec<&str> = Vec::new();
    for c in s.chars() {
        match c {
            // ⌃⌘ ikisi de Ctrl; Ctrl hep önde ("Ctrl+Alt+L").
            '⌘' | '⌃' => {
                if !mods.contains(&"Ctrl") {
                    mods.insert(0, "Ctrl");
                }
            }
            '⌥' => mods.push("Alt"),
            '⇧' => mods.push("Shift"),
            // "⌘ ↑": değiştiriciyle tuş arasındaki boşluk düşer.
            c if c.is_whitespace() && !mods.is_empty() => {}
            _ => {
                for m in mods.drain(..) {
                    out.push_str(m);
                    out.push('+');
                }
                out.push(c);
            }
        }
    }
    out
}

/// Metni `pos`'a, `align`'a göre yerleştirip çizer; genişliği döner.
pub(crate) fn text(ui: &egui::Ui, pos: Pos2, align: Align2, s: &str, font: FontId, color: Color32, max_w: f32) -> f32 {
    let g = galley(ui, s, font, color, max_w);
    let r = align.anchor_size(pos, g.size());
    let w = g.size().x;
    ui.painter().galley(r.min, g, color);
    w
}

/// Kayan yazı: sığan metin olduğu gibi çizilir. Sığmayan metin durağanken "…" ile kısalır;
/// üzerine gelince (ve `auto` anından 1.5 sn sonra bir kez: parça değişince) yavaşça sola
/// kayarak tamamını gösterir, arkasından kendisi tekrar gelir (kesintisiz şerit). Her turun
/// başında kısa bir duraklama var. Dönüş: metnin kapladığı dikdörtgen.
#[allow(clippy::too_many_arguments)]
pub(crate) fn marquee(ui: &egui::Ui, id: egui::Id, pos: Pos2, align: Align2, s: &str, font: FontId, color: Color32, max_w: f32, auto: Option<f64>) -> Rect {
    const PAUSE: f64 = 1.1;
    const SPEED: f64 = 36.0;
    const GAP: f32 = 44.0;
    let full = galley(ui, s, font.clone(), color, f32::INFINITY);
    if full.size().x <= max_w + 0.5 {
        let r = align.anchor_size(pos, full.size());
        ui.painter().galley(r.min, full, color);
        return r;
    }
    let area = align.anchor_size(pos, vec2(max_w, full.size().y));
    let now = ui.input(|i| i.time);
    let cycle = (full.size().x + GAP) as f64;
    let turn = PAUSE + cycle / SPEED;
    let hovered = ui.rect_contains_pointer(area);
    // Üzerine gelinen an (bırakınca sıfırlanır): kayma oradan başlar.
    let since_id = id.with("kayan-baslangic");
    let since: Option<f64> = ui.data(|d| d.get_temp(since_id));
    let since = match (hovered, since) {
        (true, Some(t)) => Some(t),
        (true, None) => {
            ui.data_mut(|d| d.insert_temp(since_id, now));
            Some(now)
        }
        (false, Some(_)) => {
            ui.data_mut(|d| d.remove::<f64>(since_id));
            None
        }
        (false, None) => None,
    };
    let reduced = ds::reduced(ui.ctx());
    let offset = match (since, auto) {
        _ if reduced => None,
        (Some(t), _) => Some(((now - t) % turn - PAUSE).max(0.0) * SPEED),
        (None, Some(a)) if (now - a - 1.5) >= 0.0 && now - a - 1.5 < turn => Some((now - a - 1.5 - PAUSE).max(0.0) * SPEED),
        (None, Some(a)) if now - a < 1.5 => {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(1.5 - (now - a)));
            None
        }
        _ => None,
    };
    match offset {
        Some(off) if off > 0.0 => {
            let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
            let x = area.left() - off as f32;
            painter.galley(pos2(x, area.top()), full.clone(), color);
            painter.galley(pos2(x + cycle as f32, area.top()), full, color);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
        }
        Some(_) => {
            // Tur başındaki duraklama: baştan görünen hâli, kısaltmadan.
            let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
            painter.galley(area.min, full, color);
            let t = since.map_or(0.0, |t| (now - t) % turn);
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((PAUSE - t).max(0.016)));
        }
        None => {
            let g = galley(ui, s, font, color, max_w);
            ui.painter().galley(area.min, g, color);
        }
    }
    area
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

/// Yumuşak renkli parıltı (kapağın arkası): dışa doğru sönen katmanlar. `spread` kadar taşar.
pub(crate) fn glow(ui: &egui::Ui, rect: Rect, radius: f32, color: Color32, spread: f32) {
    let s = Shadow { offset: [0, 0], blur: (spread * 2.0).min(255.0) as u8, spread: (spread * 0.25) as u8, color };
    ui.painter().add(s.as_shape(rect, CornerRadius::same(radius.clamp(0.0, 255.0) as u8)));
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
    let pos_id = ui.make_persistent_id(("serit-konum", id));
    let mut area = egui::ScrollArea::horizontal()
        .id_salt(id)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .auto_shrink([false, false]);
    // Ok düğmeleriyle kaydırma: hedefe birkaç karede yumuşakça varılır (sıçramaz).
    if let Some(t) = ui.data(|d| d.get_temp::<f32>(target_id)) {
        let cur = ui.data(|d| d.get_temp::<f32>(pos_id)).unwrap_or(t);
        let dt = ui.input(|i| i.unstable_dt).min(1.0 / 30.0);
        let next = if ds::reduced(ui.ctx()) { t } else { cur + (t - cur) * (1.0 - (-12.0 * dt).exp()) };
        if (t - next).abs() < 0.5 {
            ui.data_mut(|d| d.remove_temp::<f32>(target_id));
            area = area.horizontal_scroll_offset(t);
        } else {
            area = area.horizontal_scroll_offset(next);
            ui.ctx().request_repaint();
        }
    }
    let out = area.show(&mut child, |ui| add(ui));
    let offset = out.state.clamped_offset().x;
    ui.data_mut(|d| d.insert_temp(pos_id, offset));
    let max = (out.content_size.x - out.inner_rect.width()).max(0.0);
    // Kenarlarda devamı olduğunu gösteren yumuşak solma (kart kenarda aniden kesilmesin).
    let fade = 56.0;
    if offset < max - 1.0 {
        let f = Rect::from_min_max(pos2(rect.right() - fade, rect.top()), rect.max);
        round_gradient(ui, f, 0.0, Color32::TRANSPARENT, ds::BG, false);
    }
    if offset > 1.0 {
        let f = Rect::from_min_max(rect.min, pos2(rect.left() + fade, rect.bottom()));
        round_gradient(ui, f, 0.0, ds::BG, Color32::TRANSPARENT, false);
    }
    if max > 1.0 && ui.rect_contains_pointer(rect) {
        let step = rect.width() * 0.8;
        // Kapakların ortası (alttaki metin satırları hariç).
        let y = rect.top() + (rect.height() - 56.0).max(40.0) / 2.0;
        if offset > 1.0 {
            let b = Rect::from_center_size(pos2(rect.left() + 22.0, y), Vec2::splat(38.0));
            if button::IconButton::new(crate::icons::Icon::Back, "Sola kaydır").id(("serit-sol", id)).circle(ds::POPUP).fg(ds::TEXT).glyph(18.0).show(ui, b).clicked() {
                let from = ui.data(|d| d.get_temp::<f32>(target_id)).unwrap_or(offset);
                ui.data_mut(|d| d.insert_temp(target_id, (from - step).max(0.0)));
            }
        }
        if offset < max - 1.0 {
            let b = Rect::from_center_size(pos2(rect.right() - 22.0, y), Vec2::splat(38.0));
            if button::IconButton::new(crate::icons::Icon::Forward, "Sağa kaydır").id(("serit-sag", id)).circle(ds::POPUP).fg(ds::TEXT).glyph(18.0).show(ui, b).clicked() {
                let from = ui.data(|d| d.get_temp::<f32>(target_id)).unwrap_or(offset);
                ui.data_mut(|d| d.insert_temp(target_id, (from + step).min(max)));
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

#[cfg(test)]
mod key_tests {
    use super::pc_keys;

    #[test]
    fn shortcut_symbols_become_pc_keys() {
        assert_eq!(pc_keys("Sonraki (⌃⌘→)"), "Sonraki (Ctrl+→)");
        assert_eq!(pc_keys("Sözler (⌥⌘L)"), "Sözler (Ctrl+Alt+L)");
        assert_eq!(pc_keys("⇧⌘ S"), "Ctrl+Shift+S");
        assert_eq!(pc_keys("⌘ ↑  /  ⌘ ↓"), "Ctrl+↑  /  Ctrl+↓");
        assert_eq!(pc_keys("⇧ →"), "Shift+→");
    }
}
