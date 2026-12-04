//! Chill'in içerikle etkileşen görsel efektleri: kapağın yumuşak lekeleri (pencere zemini ve
//! oynatıcıdaki renk bulutları), kenarları sönen fotoğraf (afişte başlığın arkasındaki kapak),
//! yuvarlak köşeli ızgara ağları ve renk geçişleri.

use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Vec2, epaint::Vertex, pos2, vec2};

use crate::ui::{App, ds};

pub(crate) fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

pub(crate) fn ease_out(x: f32) -> f32 {
    1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(3)
}

/// Yumuşak eliptik renk lekesi: merkezde `col`, kenara doğru Gauss'a yakın sönüm.
pub(crate) fn blob(p: &egui::Painter, c: Pos2, r: Vec2, col: Color32) {
    const N: u32 = 48;
    const RINGS: [(f32, f32); 5] = [(0.22, 0.9), (0.45, 0.62), (0.68, 0.3), (0.86, 0.1), (1.0, 0.0)];
    let mut m = Mesh::default();
    m.colored_vertex(c, col);
    for (f, a) in RINGS {
        for i in 0..N {
            let t = std::f32::consts::TAU * i as f32 / N as f32;
            m.colored_vertex(c + vec2(t.cos() * r.x * f, t.sin() * r.y * f), col.gamma_multiply(a));
        }
    }
    for i in 0..N {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % N);
    }
    for k in 0..(RINGS.len() as u32 - 1) {
        let (a, b) = (1 + k * N, 1 + (k + 1) * N);
        for i in 0..N {
            let j = (i + 1) % N;
            m.add_triangle(a + i, b + i, a + j);
            m.add_triangle(a + j, b + i, b + j);
        }
    }
    p.add(egui::Shape::mesh(m));
}

/// `blob`'un halkalarıyla aynı sönüm: merkezden kenara (0..1) örtücülük.
fn blob_k(f: f32) -> f32 {
    const P: [(f32, f32); 6] = [(0.0, 1.0), (0.22, 0.9), (0.45, 0.62), (0.68, 0.3), (0.86, 0.1), (1.0, 0.0)];
    for w in P.windows(2) {
        let ((a, x), (b, y)) = (w[0], w[1]);
        if f <= b {
            return x + (y - x) * (f - a) / (b - a);
        }
    }
    0.0
}

/// Lekeler, yuvarlak köşeli kartın içine kırpılmış: renkler ızgara ağının köşelerinde
/// hesaplanır (sırayla üst üste), ağ köşe yaylarına oturur. Dikdörtgen kırpmayla çizilen
/// lekeler kartın yuvarlak köşesinin dışına taşıp köşede saydam bir kare bırakıyordu.
pub(crate) fn blobs_in(p: &egui::Painter, rect: Rect, radius: f32, blobs: &[(Pos2, Vec2, Color32)]) {
    if blobs.iter().all(|b| b.2.a() == 0) || rect.width() < 2.0 || rect.height() < 2.0 {
        return;
    }
    let col = |q: Pos2| {
        let mut out = [0.0f32; 4];
        for &(c, r, col) in blobs {
            let k = blob_k(vec2((q.x - c.x) / r.x.max(1.0), (q.y - c.y) / r.y.max(1.0)).length());
            if k <= 0.0 {
                continue;
            }
            let s = col.gamma_multiply(k);
            let keep = 1.0 - s.a() as f32 / 255.0;
            for (o, v) in out.iter_mut().zip([s.r(), s.g(), s.b(), s.a()]) {
                *o = v as f32 + *o * keep;
            }
        }
        let [r, g, b, a] = out.map(|v| v.round().clamp(0.0, 255.0) as u8);
        Color32::from_rgba_premultiplied(r, g, b, a)
    };
    let nx = (rect.width() / 48.0).ceil().clamp(8.0, 40.0) as u32;
    let ny = (rect.height() / 48.0).ceil().clamp(4.0, 28.0) as u32;
    p.add(egui::Shape::mesh(grid(rect, radius, nx, ny, &col, None)));
}

/// Yuvarlak köşeli dikdörtgeni kaplayan ızgara ağı: her köşenin rengi `col`, doku verilirse
/// koordinatı `uv`. Satırlar köşe yaylarının hizasında sıklaşır ve her satır o yükseklikte
/// yuvarlak dikdörtgenin içine sığacak kadar daralır (afişin üst köşeleri kartla birlikte
/// yuvarlak kalsın, kenarda boşluk kalmasın).
pub(crate) fn grid(rect: Rect, radius: f32, nx: u32, ny: u32, col: &dyn Fn(Pos2) -> Color32, tex: Option<(egui::TextureId, &dyn Fn(Pos2) -> Pos2)>) -> Mesh {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    let mut ys: Vec<f32> = (0..=ny).map(|j| rect.top() + rect.height() * j as f32 / ny as f32).collect();
    if r > 0.0 {
        for f in [0.0f32, 0.04, 0.12, 0.24, 0.4, 0.6, 0.8, 1.0] {
            ys.push(rect.top() + r * f);
            ys.push(rect.bottom() - r * f);
        }
    }
    ys.sort_by(|a, b| a.total_cmp(b));
    ys.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    let inset = |y: f32| -> f32 {
        if r <= 0.0 {
            return 0.0;
        }
        let d = if y < rect.top() + r { rect.top() + r - y } else if y > rect.bottom() - r { y - (rect.bottom() - r) } else { 0.0 };
        r - (r * r - d.min(r) * d.min(r)).max(0.0).sqrt()
    };
    let mut m = match tex {
        Some((t, _)) => Mesh::with_texture(t),
        None => Mesh::default(),
    };
    for &y in &ys {
        let dx = inset(y);
        let (l, w) = (rect.left() + dx, rect.width() - 2.0 * dx);
        for i in 0..=nx {
            let q = pos2(l + w * i as f32 / nx as f32, y);
            let uv = tex.as_ref().map_or(egui::epaint::WHITE_UV, |(_, f)| f(q));
            m.vertices.push(Vertex { pos: q, uv, color: col(q) });
        }
    }
    let w = nx + 1;
    for j in 0..(ys.len() as u32 - 1) {
        for i in 0..nx {
            let k = j * w + i;
            m.add_triangle(k, k + 1, k + w);
            m.add_triangle(k + 1, k + w + 1, k + w);
        }
    }
    m
}

/// Rengin pastel hali (afiş pusu, pencere bulutları): doygunluk yatışır, açıklık yükselir.
pub(crate) fn pastel(c: Color32, s_max: f32, v: f32) -> Color32 {
    let mut h = egui::ecolor::Hsva::from(c);
    h.s = h.s.min(s_max);
    h.v = v;
    Color32::from(h)
}

/// Rengi yumuşakça hedefe götürür (kapak değişince zeminin rengi bir anda dönmesin).
pub(crate) fn anim_color(ctx: &egui::Context, id: egui::Id, target: Color32, secs: f32) -> Color32 {
    let now = ctx.input(|i| i.time);
    let Some((from, to, t0)) = ctx.data(|d| d.get_temp::<(Color32, Color32, f64)>(id)) else {
        ctx.data_mut(|d| d.insert_temp(id, (target, target, now - 10.0)));
        return target;
    };
    let k = if ds::reduced(ctx) { 1.0 } else { ((now - t0) as f32 / secs).clamp(0.0, 1.0) };
    let cur = ds::mix(from, to, smooth(k));
    if to != target {
        ctx.data_mut(|d| d.insert_temp(id, (cur, target, now)));
        ds::tick(ctx);
        return cur;
    }
    if k < 1.0 {
        ds::tick(ctx);
    }
    cur
}

/// Görsel değişince eskisi yenisine çapraz söner: (şimdiki, önceki, ilerleme 0..1).
pub(crate) fn crossfade(ctx: &egui::Context, id: egui::Id, url: Option<&str>, secs: f32) -> (Option<String>, Option<String>, f32) {
    let now = ctx.input(|i| i.time);
    let cur = url.map(str::to_string);
    let Some((was, prev, t0)) = ctx.data(|d| d.get_temp::<(Option<String>, Option<String>, f64)>(id)) else {
        ctx.data_mut(|d| d.insert_temp(id, (cur.clone(), None::<String>, now - 10.0)));
        return (cur, None, 1.0);
    };
    if was != cur {
        ctx.data_mut(|d| d.insert_temp(id, (cur.clone(), was.clone(), now)));
        ds::tick(ctx);
        return (cur, if ds::reduced(ctx) { None } else { was }, 0.0);
    }
    let k = ((now - t0) as f32 / secs).clamp(0.0, 1.0);
    if k < 1.0 && prev.is_some() {
        ds::tick(ctx);
        return (cur, prev, smooth(k));
    }
    (cur, None, 1.0)
}

impl App {
    /// Görselin dokusu ve boyu (hazırsa); `image` ile aynı önbellek ve bellek sınırları.
    pub(crate) fn sized_texture(&mut self, ui: &egui::Ui, url: Option<&str>, px: f32) -> Option<egui::load::SizedTexture> {
        let url = url.filter(|u| !u.is_empty())?;
        let px = (px * ui.ctx().pixels_per_point()).min(self.mem.decode_cap());
        let uri = crate::ui::images::sized_uri(&crate::ui::data::art(url, px), px);
        self.keep_image(ui, &uri);
        match ui.ctx().try_load_texture(&uri, egui::TextureOptions::LINEAR, egui::SizeHint::default()) {
            Ok(egui::load::TexturePoll::Ready { texture }) => Some(texture),
            _ => None,
        }
    }

    /// Kenarları sönen fotoğraf: `rect`'i kaplayacak şekilde kırpılır (`focus` noktasına
    /// yaslanır); sol/sağ kenarlar `feather` oranında (genişliğin payı) saydamlaşır, `bottom`
    /// verilirse alt kenar da. `alpha` bütün görselin saydamlığı. Görsel hazırsa true.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn feathered_photo(&mut self, ui: &egui::Ui, url: Option<&str>, rect: Rect, clip: Rect, focus: Vec2, feather: (f32, f32), bottom: f32, alpha: f32) -> bool {
        let Some(tex) = self.sized_texture(ui, url, rect.width().max(rect.height())) else { return false };
        let ta = tex.size.x / tex.size.y.max(1.0);
        let ra = rect.width() / rect.height().max(1.0);
        let uv = if ra >= ta {
            let h = ta / ra;
            let y0 = ((1.0 - h) * focus.y).clamp(0.0, 1.0 - h);
            Rect::from_min_max(pos2(0.0, y0), pos2(1.0, y0 + h))
        } else {
            let w = ra / ta;
            let x0 = ((1.0 - w) * focus.x).clamp(0.0, 1.0 - w);
            Rect::from_min_max(pos2(x0, 0.0), pos2(x0 + w, 1.0))
        };
        let shown = rect.intersect(clip);
        if !shown.is_positive() {
            return true;
        }
        let uv_of = |q: Pos2| {
            let u = (q.x - rect.left()) / rect.width();
            let v = (q.y - rect.top()) / rect.height();
            pos2(uv.left() + u * uv.width(), uv.top() + v * uv.height())
        };
        let col = |q: Pos2| {
            let u = (q.x - rect.left()) / rect.width();
            let v = (q.y - rect.top()) / rect.height();
            let mut a = alpha;
            if feather.0 > 0.0 {
                a *= smooth(u / feather.0);
            }
            if feather.1 > 0.0 {
                a *= smooth((1.0 - u) / feather.1);
            }
            if bottom > 0.0 {
                a *= smooth((1.0 - v) / bottom);
            }
            Color32::from_white_alpha((a * 255.0) as u8)
        };
        ui.painter().add(egui::Shape::mesh(grid(shown, 0.0, 28, 8, &col, Some((tex.id, &uv_of)))));
        true
    }
}
