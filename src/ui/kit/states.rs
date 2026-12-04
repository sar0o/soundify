//! Yükleniyor (iskelet), boş ve hata durumları: her sayfada aynı görünüm.

use eframe::egui::{self, Align2, Color32, Rect, Vec2, vec2};

use super::{button, space, text};
use crate::{
    icons::{self, Icon},
    ui::ds,
};

/// İskelet kutusu: içerik gelene kadar yerini tutar (sayfa sonradan kaymaz). Hafifçe nabız
/// atar; hareket azaltıldıysa durağan.
pub(crate) fn skeleton(ui: &egui::Ui, rect: Rect, radius: f32) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    // Parıltı dalgası: soldan sağa (biraz da yukarıdan aşağı) ekran boyunca akar; her iskelet
    // dalga üstünden geçerken parlar (hepsinin birden yanıp sönmesi yerine).
    let col = if ds::reduced(ui.ctx()) {
        ds::item()
    } else {
        let t = ui.input(|i| i.time) as f32;
        crate::ui::ds::tick(ui.ctx());
        let screen = ui.ctx().content_rect();
        let phase = (rect.center().x - screen.left()) / screen.width().max(1.0) * 0.8 + (rect.center().y - screen.top()) / screen.height().max(1.0) * 0.35;
        let d = (t * 0.7 - phase).rem_euclid(1.5);
        let glow = if d < 0.5 { (d / 0.5 * std::f32::consts::PI).sin() } else { 0.0 };
        ds::mix(ds::item(), ds::hover(), 0.25 + 0.75 * glow)
    };
    ui.painter().rect_filled(rect, radius, col);
}

/// İskelet parça satırları.
pub(crate) fn skeleton_rows(ui: &mut egui::Ui, n: usize) {
    let w = ui.available_width();
    for i in 0..n {
        let r = space(ui, vec2(w, ds::row_h()));
        let cover = Rect::from_center_size(egui::pos2(r.left() + 76.0, r.center().y), Vec2::splat(40.0));
        skeleton(ui, cover, 4.0);
        let tw = (w * 0.35).min(320.0) * (1.0 - (i % 3) as f32 * 0.15);
        skeleton(ui, Rect::from_min_size(egui::pos2(cover.right() + 14.0, r.center().y - 12.0), vec2(tw, 10.0)), 5.0);
        skeleton(ui, Rect::from_min_size(egui::pos2(cover.right() + 14.0, r.center().y + 4.0), vec2(tw * 0.6, 9.0)), 5.0);
    }
}

/// Boş durum: ikon, başlık, açıklama ve isteğe bağlı eylem düğmesi. Eylem tıklandıysa true.
pub(crate) fn empty(ui: &mut egui::Ui, id: &str, icon: Icon, title: &str, hint: &str, action: Option<&str>) -> bool {
    let w = ui.available_width();
    let h = if action.is_some() { 230.0 } else { 180.0 };
    let r = space(ui, vec2(w, h));
    let c = r.center_top() + vec2(0.0, 52.0);
    ui.painter().circle_filled(c, 34.0, ds::item());
    icons::paint_at(ui.painter(), c, 30.0, icon, ds::text2());
    text(ui, c + vec2(0.0, 56.0), Align2::CENTER_TOP, title, ds::h3(), ds::text(), w - 40.0);
    let tw = (w - 40.0).min(440.0);
    super::text_wrapped_centered(ui, egui::pos2(c.x, c.y + 86.0), hint, ds::body(), ds::text2(), tw, 2);
    if let Some(a) = action {
        let (_, resp) = button::pill(ui, c + vec2(0.0, 150.0), Align2::CENTER_TOP, ("bos", id), a, None);
        return resp.clicked();
    }
    false
}

/// Hata: kısa açıklama + "Tekrar dene". Tıklandıysa true.
pub(crate) fn error(ui: &mut egui::Ui, id: &str, msg: &str, retry: bool) -> bool {
    let w = ui.available_width();
    let r = space(ui, vec2(w, if retry { 64.0 } else { 44.0 }));
    let row = Rect::from_min_size(r.min, vec2(w.min(720.0), 44.0));
    ui.painter().rect_filled(row, ds::r_s(), ds::mix(ds::bg(), ds::danger(), 0.16));
    icons::paint_at(ui.painter(), egui::pos2(row.left() + 22.0, row.center().y), 18.0, Icon::Warning, ds::danger());
    // Düğme önce yerleşir; yazı onun soluna sığacak kadar kısalır.
    let mut tw = row.width() - 56.0;
    let mut clicked = false;
    if retry {
        let (pr, resp) = button::pill(ui, row.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, ("hata", id), t!("ortak.tekrar_dene"), Some(Icon::Refresh));
        tw = pr.left() - ds::S3 - (row.left() + 42.0);
        clicked = resp.clicked();
    }
    text(ui, egui::pos2(row.left() + 42.0, row.center().y), Align2::LEFT_CENTER, msg, ds::body(), ds::text(), tw);
    clicked
}

/// Dönen yükleniyor yayı: kuyruğu sönerek incelen, uzayıp kısalarak dönen ince bant (ucu
/// yuvarlak, kenarları yumuşatılmış). Hareket azaltıldıysa durağan.
pub(crate) fn arc_spinner(ui: &egui::Ui, center: egui::Pos2, r: f32, color: Color32) {
    let reduced = ds::reduced(ui.ctx());
    let t = if reduced { 0.0 } else { ui.input(|i| i.time) };
    spinner_at(ui.painter(), center, r, color, t);
    if !reduced {
        crate::ui::ds::tick(ui.ctx());
    }
}

/// `arc_spinner`'ın çizimi (`t` sn). Baş ve kuyruk ayrı yumuşak eğrilerle ilerler: döngünün ilk
/// yarısında baş öne kaçar (yay uzar), ikinci yarısında kuyruk yetişir (yay kısalır); üstüne
/// sabit bir dönüş eklenir.
fn spinner_at(p: &egui::Painter, c: egui::Pos2, r: f32, color: Color32, t: f64) {
    use std::f32::consts::PI;
    let smooth = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    let cyc = t * 0.72;
    let k = cyc.fract() as f32;
    let (min, grow) = (0.16 * PI, 1.25 * PI);
    // Her döngü yayı `grow` kadar ileri taşır; açı hep 2π içinde tutulur (uzun açık kalan
    // uygulamada f32 hassasiyeti kaybolmasın).
    let rot = (t * 3.6 + cyc.floor() * grow as f64).rem_euclid(std::f64::consts::TAU) as f32;
    let head = rot + grow * smooth(k * 2.0);
    let tail = rot + grow * smooth(k * 2.0 - 1.0) - min;
    let w = (r * 0.1).clamp(1.7, 3.2);
    arc_band(p, c, r, tail, head, w, color, &|s| s.powf(0.9));
    // Yuvarlak baş.
    let hp = c + vec2(head.cos(), head.sin()) * r;
    p.circle_filled(hp, w / 2.0, color);
}

/// Yay şeklinde bant: `a0`'dan `a1`'e (radyan), kalınlık `w`; boyunca örtücülük `alpha(s)`
/// (s: 0 kuyruk … 1 baş). Kenarlar bir piksellik geçişle yumuşar (çizgi tırtıklı durmasın).
pub(crate) fn arc_band(p: &egui::Painter, c: egui::Pos2, r: f32, a0: f32, a1: f32, w: f32, color: Color32, alpha: &dyn Fn(f32) -> f32) {
    let feather = 1.0 / p.pixels_per_point();
    let span = a1 - a0;
    if span <= 0.0 || color.a() == 0 {
        return;
    }
    let n = ((span.abs() * r / 2.5).ceil() as usize).clamp(8, 160);
    let radii = [r - w / 2.0 - feather, r - w / 2.0, r + w / 2.0, r + w / 2.0 + feather];
    let mut m = egui::Mesh::default();
    for i in 0..=n {
        let s = i as f32 / n as f32;
        let a = a0 + span * s;
        let dir = vec2(a.cos(), a.sin());
        let col = color.gamma_multiply(alpha(s).clamp(0.0, 1.0));
        for (j, rr) in radii.iter().enumerate() {
            m.colored_vertex(c + dir * rr.max(0.0), if j == 0 || j == 3 { Color32::TRANSPARENT } else { col });
        }
    }
    for i in 0..n as u32 {
        let (a, b) = (i * 4, (i + 1) * 4);
        for j in 0..3 {
            m.add_triangle(a + j, b + j, a + j + 1);
            m.add_triangle(a + j + 1, b + j, b + j + 1);
        }
    }
    p.add(egui::Shape::mesh(m));
}

/// Yumuşak halka: kesiti ortada dolu, iki yana sönen bant (parıltı gibi; sert çizgi değil).
pub(crate) fn soft_ring(p: &egui::Painter, c: egui::Pos2, r: f32, w: f32, color: Color32) {
    if color.a() == 0 || r <= 0.0 {
        return;
    }
    let n = ((r * 0.9) as usize).clamp(32, 128);
    // Kesit: iç kenar → orta → dış kenar.
    let prof: [(f32, f32); 5] = [(-1.0, 0.0), (-0.45, 0.7), (0.0, 1.0), (0.45, 0.7), (1.0, 0.0)];
    let mut m = egui::Mesh::default();
    for i in 0..n {
        let a = std::f32::consts::TAU * i as f32 / n as f32;
        let dir = vec2(a.cos(), a.sin());
        for (o, k) in prof {
            m.colored_vertex(c + dir * (r + o * w / 2.0).max(0.0), color.gamma_multiply(k));
        }
    }
    let l = prof.len() as u32;
    for i in 0..n as u32 {
        let (a, b) = (i * l, ((i + 1) % n as u32) * l);
        for j in 0..l - 1 {
            m.add_triangle(a + j, b + j, a + j + 1);
            m.add_triangle(a + j + 1, b + j, b + j + 1);
        }
    }
    p.add(egui::Shape::mesh(m));
}

/// Oynat düğmesinin yükleniyor halkası: yükleme 120 ms'yi geçerse yumuşakça belirir (hızlı
/// başlayan parçada yanıp sönmez), bitince söner; altında belli belirsiz tam bir iz.
pub(crate) fn loading_ring(ui: &egui::Ui, id: egui::Id, c: egui::Pos2, r: f32, color: Color32, on: bool) {
    let ctx = ui.ctx();
    let now = ui.input(|i| i.time);
    let since_id = id.with("yukleniyor-basi");
    let since: Option<f64> = ctx.data(|d| d.get_temp(since_id));
    let want = match (on, since) {
        (true, Some(s)) => now - s > 0.12,
        (true, None) => {
            ctx.data_mut(|d| d.insert_temp(since_id, now));
            false
        }
        (false, Some(_)) => {
            ctx.data_mut(|d| d.remove::<f64>(since_id));
            false
        }
        (false, None) => false,
    };
    if on && !want {
        ds::tick(ctx);
    }
    let v = ds::anim(ctx, id.with("yukleniyor"), want, 0.24);
    if v <= 0.002 {
        return;
    }
    let e = v * v * (3.0 - 2.0 * v);
    let rr = r * (0.94 + 0.06 * e);
    let w = (rr * 0.1).clamp(1.7, 3.2);
    soft_ring(ui.painter(), c, rr, w * 1.6, color.gamma_multiply(0.12 * e));
    let reduced = ds::reduced(ctx);
    spinner_at(ui.painter(), c, rr, color.gamma_multiply(e), if reduced { 0.0 } else { now });
    if !reduced {
        ds::tick(ctx);
    }
}

/// Vuruş halkaları (coşku): güçlü vuruşta düğmeden su halkası gibi yumuşak bir halka açılır.
/// Yeni vuruş eskisini baştan başlatmaz, ona eklenir (en çok üç); çok sık vuruşta (0,24 sn)
/// yenisi açılmaz. `strength` 0..1.
pub(crate) fn ripple_push(ctx: &egui::Context, id: egui::Id, t_now: f64, strength: f32) {
    let id = id.with("halkalar");
    let mut v: Vec<(f64, f32)> = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    if v.last().is_some_and(|(t, _)| t_now - t < 0.24) {
        return;
    }
    v.retain(|(t, _)| t_now - t < 1.2);
    if v.len() >= 3 {
        v.remove(0);
    }
    v.push((t_now, strength.clamp(0.0, 1.0)));
    ctx.data_mut(|d| d.insert_temp(id, v));
}

/// Açık halkaları çiz: yarıçap `r0`'dan `spread` kadar yavaşlayarak büyür, bant incelir ve
/// karesel söner; ilk anlar yumuşak girer (birden belirmez). `dur` bir halkanın ömrü (sn).
pub(crate) fn ripples(ui: &egui::Ui, id: egui::Id, c: egui::Pos2, r0: f32, spread: f32, color: Color32, w: f32, t_now: f64, dur: f32) {
    let ctx = ui.ctx();
    let id = id.with("halkalar");
    let Some(v) = ctx.data(|d| d.get_temp::<Vec<(f64, f32)>>(id)) else { return };
    let mut live = false;
    for (at, s) in &v {
        let k = ((t_now - at) as f32 / dur).max(0.0);
        if k >= 1.0 {
            continue;
        }
        live = true;
        let grow = 1.0 - (1.0 - k).powi(3);
        let fade_in = (k / 0.1).min(1.0);
        let a = (1.0 - k).powi(2) * fade_in * (0.45 + 0.55 * s);
        soft_ring(ui.painter(), c, r0 + spread * grow, w * (1.0 + 1.4 * k), color.gamma_multiply(a));
    }
    if live {
        ds::tick(ctx);
    } else if !v.is_empty() {
        ctx.data_mut(|d| d.remove::<Vec<(f64, f32)>>(id));
    }
}
