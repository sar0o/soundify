//! Düğmeler: ikon düğmesi, yeşil oynat düğmesi, çip, hap düğme, anahtar, bağlantı metni, kalp.
//! Hepsinde üzerine gelme, basılı, odak ve devre dışı hâli aynı kurala göre.

use eframe::egui::{self, Align2, Color32, Rect, Response, Sense, Stroke, Vec2, pos2, vec2};

use super::{focus_ring, galley, label, shadow, with_alpha};
use crate::{
    icons::{self, Icon},
    ui::ds,
};

/// İkon düğmesi. `IconButton::new(icon, "Etiket").fg(..).circle(..).show(ui, rect)`.
pub(crate) struct IconButton<'a> {
    icon: Icon,
    name: &'a str,
    tip: Option<&'a str>,
    fg: Color32,
    active: bool,
    bg: Option<Color32>,
    glyph: Option<f32>,
    enabled: bool,
    id: Option<egui::Id>,
    angle: f32,
}

impl<'a> IconButton<'a> {
    pub fn new(icon: Icon, name: &'a str) -> Self {
        Self { icon, name, tip: None, fg: ds::icon_color(), active: false, bg: None, glyph: None, enabled: true, id: None, angle: 0.0 }
    }

    /// Simgeyi döndürerek çiz (radyan; yenile düğmesinin dönmesi).
    pub fn rotate(mut self, angle: f32) -> Self {
        self.angle = angle;
        self
    }

    /// Aynı adlı düğmeler (satırlardaki kalpler, menüler) ayrı kimlik alsın.
    pub fn id(mut self, id: impl egui::AsIdSalt) -> Self {
        self.id = Some(egui::Id::NULL.with(id));
        self
    }

    /// İpucu (varsayılan: ad). Kısayolu olan düğmeler kısayolu da yazar.
    pub fn tip(mut self, t: &'a str) -> Self {
        self.tip = Some(t);
        self
    }

    pub fn fg(mut self, c: Color32) -> Self {
        self.fg = c;
        self
    }

    /// Açık durumdaki geçişli düğme (karıştır, tekrar, panel): yeşil + altında nokta.
    pub fn active(mut self, on: bool) -> Self {
        self.active = on;
        self
    }

    /// Dairesel zemin.
    pub fn circle(mut self, bg: Color32) -> Self {
        self.bg = Some(bg);
        self
    }

    /// Glif boyu (varsayılan: düğmenin %55'i).
    pub fn glyph(mut self, px: f32) -> Self {
        self.glyph = Some(px);
        self
    }

    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }

    pub fn show(self, ui: &egui::Ui, rect: Rect) -> Response {
        // Küçük ikonlar da en az 32 px'lik alandan tıklanır.
        let hit = Rect::from_center_size(rect.center(), rect.size().max(Vec2::splat(ds::HIT)));
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let id = match self.id {
            Some(i) => ui.scope_id().with(i),
            None => ui.scope_id().with(("ikon", self.name)),
        };
        let mut resp = ui.interact(hit, id, sense);
        label(&resp, egui::Role::Button, self.name);
        if self.enabled {
            resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
        let hover = ds::anim(ui.ctx(), resp.id.with("h"), self.enabled && resp.hovered(), ds::FAST);
        let pressed = resp.is_pointer_button_down_on();
        let base = if self.active { ds::green() } else { self.fg };
        let mut fg = if self.active { base } else { ds::mix(base, ds::text(), hover) };
        if !self.enabled {
            fg = with_alpha(fg, 100);
        }
        let d = rect.width().min(rect.height());
        if let Some(bg) = self.bg {
            let bg = ds::lift(bg, 0.10 * hover);
            ui.painter().circle_filled(rect.center(), d / 2.0, if pressed { ds::mix(bg, Color32::BLACK, 0.2) } else { bg });
        }
        let g = self.glyph.unwrap_or(d * if self.bg.is_some() { 0.46 } else { 0.62 }) * if pressed { 0.92 } else { 1.0 };
        if self.angle != 0.0 {
            icons::paint_rotated(ui.painter(), rect.center(), g, self.icon, fg, self.angle);
        } else {
            icons::paint_at(ui.painter(), rect.center(), g, self.icon, fg);
        }
        if self.active {
            ui.painter().circle_filled(pos2(rect.center().x, rect.center().y + g * 0.5 + 5.0), 2.0, ds::green());
        }
        focus_ring(ui, &resp, if self.bg.is_some() { rect } else { hit }, d / 2.0);
        resp.on_hover_text(super::keys(self.tip.unwrap_or(self.name)))
    }
}

/// Yeşil daire oynat/duraklat düğmesi (liste başlıkları, kart üstü). `playing`: duraklat simgesi.
pub(crate) fn play_fab(ui: &egui::Ui, center: egui::Pos2, d: f32, id: impl egui::AsIdSalt, playing: bool, name: &str) -> Response {
    play_fab_in(ui, center, d, id, playing, name, 1.0)
}

/// Beliren çal düğmesi: `appear` 0→1 arasında düğme büyüyerek ve solarak gelir (kartın üstüne
/// gelince aniden belirmesin). 0 ise hiç çizilmez ve tıklama almaz.
pub(crate) fn play_fab_in(ui: &egui::Ui, center: egui::Pos2, d: f32, id: impl egui::AsIdSalt, playing: bool, name: &str, appear: f32) -> Response {
    let e = appear.clamp(0.0, 1.0);
    let d = d * (0.76 + 0.24 * e);
    let rect = Rect::from_center_size(center, Vec2::splat(d));
    let resp = ui.interact(rect, ui.scope_id().with(("oynat-fab", id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    label(&resp, egui::Role::Button, name);
    let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
    let press = ds::anim(ui.ctx(), resp.id.with("p"), resp.is_pointer_button_down_on(), 0.1);
    let scale = 1.0 + 0.04 * hover - 0.05 * press;
    let r = d / 2.0 * scale;
    shadow(ui, Rect::from_center_size(center, Vec2::splat(r * 2.0)), r, 14, [0, 6], ds::shadow((110.0 * e) as u8));
    let fill = ds::mix(ds::green(), ds::mix(ds::green(), Color32::WHITE, 0.2), hover).gamma_multiply(e);
    // Chill Vibes: siyah daire, beyaz simge (Ayarlar → Chill Vibes → Oynat düğmeleri: Siyah).
    let ink = crate::ui::chill::active() && crate::ui::chill::prefs::get().play == crate::ui::chill::prefs::PlayStyle::Ink;
    if ink {
        use crate::ui::chill::spec::{INK, ON_INK};
        ui.painter().circle_filled(center, r, ds::mix(INK, Color32::from_rgb(44, 44, 52), 0.5 * hover).gamma_multiply(e));
        let t = ds::anim(ui.ctx(), resp.id.with("ikon"), playing, 0.26);
        super::morph::play_pause(ui.painter(), center, d * 0.36 * scale, t, ON_INK.gamma_multiply(e));
        focus_ring(ui, &resp, rect, d / 2.0);
        return resp.on_hover_text(name);
    }
    match ds::look().accent2 {
        // Temanın vurgu degradesi (Chill Vibes: mor → mavi).
        Some(_) => super::round_gradient_on(ui.painter(), Rect::from_center_size(center, Vec2::splat(r * 2.0)), r, fill, ds::accent2().gamma_multiply(e), false),
        None => {
            ui.painter().circle_filled(center, r, fill);
        }
    }
    let t = ds::anim(ui.ctx(), resp.id.with("ikon"), playing, 0.26);
    super::morph::play_pause(ui.painter(), center, d * 0.36 * scale, t, ds::on_accent().gamma_multiply(e));
    focus_ring(ui, &resp, rect, d / 2.0);
    resp.on_hover_text(name)
}

/// Seçilebilir çip (süzgeçler, sekmeler). Genişliği metne göre; dikdörtgeni döner.
pub(crate) fn chip(ui: &egui::Ui, pos: egui::Pos2, id: impl egui::AsIdSalt, text: &str, selected: bool) -> (Rect, bool) {
    let g = galley(ui, text, ds::body(), ds::text(), 260.0);
    let rect = Rect::from_min_size(pos, vec2(g.size().x + 28.0, 32.0));
    let resp = super::click(ui, rect, ("cip", id), text);
    let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
    // Chill: üst sekmelerle aynı gri hap (seçili dolu, değilse yalnız üzerine gelince).
    let chill = crate::ui::chill::active();
    let (bg, fg) = match (chill, selected) {
        (true, true) => (ds::active(), ds::text()),
        (true, false) => (with_alpha(ds::active(), (160.0 * hover) as u8), ds::text2()),
        (false, true) => (ds::text(), ds::bg()),
        (false, false) => (ds::mix(ds::item(), ds::hover(), hover), ds::text()),
    };
    let rad = if chill { ds::r_m() } else { rect.height() / 2.0 };
    ui.painter().rect_filled(rect, rad, bg);
    let g = galley(ui, text, ds::body(), fg, 260.0);
    ui.painter().galley_with_override_text_color(Align2::CENTER_CENTER.anchor_size(rect.center(), g.size()).min, g, fg);
    focus_ring(ui, &resp, rect, rect.height() / 2.0);
    (rect, resp.clicked())
}

/// Kenarlıklı hap düğme ("Takip et", "Temizle"). `align`'a göre `anchor`'a yerleşir.
/// `pill`'in çizeceği genişlik (yan yana sığıyor mu diye önceden bakmak için).
pub(crate) fn pill_w(ui: &egui::Ui, text: &str, icon: Option<Icon>) -> f32 {
    galley(ui, text, ds::title_bold(), ds::text(), 260.0).size().x + 32.0 + if icon.is_some() { 22.0 } else { 0.0 }
}

pub(crate) fn pill(ui: &egui::Ui, anchor: egui::Pos2, align: Align2, id: impl egui::AsIdSalt, text: &str, icon: Option<Icon>) -> (Rect, Response) {
    let g = galley(ui, text, ds::title_bold(), ds::text(), 260.0);
    let iw = if icon.is_some() { 22.0 } else { 0.0 };
    let rect = align.anchor_size(anchor, vec2(g.size().x + 32.0 + iw, 34.0));
    let resp = super::click(ui, rect, ("hap", id), text);
    let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
    if crate::ui::chill::active() {
        // Chill: beyaz zeminli yumuşak düğme, ince kenar.
        ui.painter().rect_filled(rect, rect.height() / 2.0, ds::mix(Color32::from_white_alpha(190), Color32::WHITE, hover));
        ui.painter().rect_stroke(rect, rect.height() / 2.0, Stroke::new(1.0, ds::border()), egui::StrokeKind::Inside);
    } else {
        ui.painter().rect_stroke(rect, rect.height() / 2.0, Stroke::new(1.0, ds::mix(ds::text3(), ds::text(), hover)), egui::StrokeKind::Inside);
    }
    let mut x = rect.left() + 16.0;
    if let Some(ic) = icon {
        icons::paint_at(ui.painter(), pos2(x + 8.0, rect.center().y), 17.0, ic, ds::text());
        x += iw;
    }
    ui.painter().galley_with_override_text_color(pos2(x, rect.center().y - g.size().y / 2.0), g, ds::text());
    focus_ring(ui, &resp, rect, rect.height() / 2.0);
    (rect, resp)
}

/// Dolgu düğme (diyaloglarda birincil eylem).
pub(crate) fn solid(ui: &egui::Ui, rect: Rect, id: impl egui::AsIdSalt, text: &str, bg: Color32, fg: Color32, enabled: bool) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, ui.scope_id().with(("dolgu", id)), sense);
    label(&resp, egui::Role::Button, text);
    let hover = ds::anim(ui.ctx(), resp.id.with("h"), enabled && resp.hovered(), ds::FAST);
    let bg = if enabled { ds::lift(bg, 0.15 * hover) } else { with_alpha(bg, 90) };
    ui.painter().rect_filled(rect, rect.height() / 2.0, bg);
    let g = galley(ui, text, ds::title_bold(), fg, rect.width());
    ui.painter().galley_with_override_text_color(Align2::CENTER_CENTER.anchor_size(rect.center(), g.size()).min, g, if enabled { fg } else { with_alpha(fg, 120) });
    focus_ring(ui, &resp, rect, rect.height() / 2.0);
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// Aç/kapa anahtarı (`area`'nın sağına yaslı); tıklandıysa true.
pub(crate) fn toggle(ui: &egui::Ui, area: Rect, id: &str, on: bool) -> bool {
    let r = Rect::from_min_size(pos2(area.right() - 44.0, area.center().y - 12.0), vec2(44.0, 24.0));
    let resp = super::click(ui, r, ("anahtar", id), id);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, id));
    let t = ds::anim(ui.ctx(), ui.make_persistent_id(("anahtar-anim", id)), on, ds::MED);
    let h = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
    if crate::ui::chill::active() {
        // Chill: kapalıyken açık gri, açılınca vurgu degradesi; tutamak gölgeli, kayarken uzar.
        let off = with_alpha(Color32::BLACK, (30.0 + 16.0 * h) as u8);
        ui.painter().rect_filled(r, 12.0, off);
        if t > 0.01 {
            let [a, _, b] = crate::ui::chill::prefs::get().accent.stops(None);
            super::round_gradient(ui, r, 12.0, with_alpha(a, (255.0 * t) as u8), with_alpha(b, (255.0 * t) as u8), false);
        }
        let stretch = 4.0 * (1.0 - (2.0 * t - 1.0).abs());
        let x = egui::lerp(r.left() + 12.0..=r.right() - 12.0, t);
        let knob = Rect::from_center_size(pos2(x, r.center().y), vec2(18.0 + stretch, 18.0));
        super::shadow(ui, knob, 9.0, 6, [0, 2], Color32::from_black_alpha(50));
        ui.painter().rect_filled(knob, 9.0, Color32::WHITE);
        focus_ring(ui, &resp, r, 12.0);
        return resp.clicked();
    }
    let bg = ds::mix(ds::mix(ds::track(), ds::text3(), h), ds::green(), t);
    ui.painter().rect_filled(r, 12.0, bg);
    let x = egui::lerp(r.left() + 12.0..=r.right() - 12.0, t);
    ui.painter().circle_filled(pos2(x, r.center().y), 9.0, Color32::WHITE);
    focus_ring(ui, &resp, r, 12.0);
    resp.clicked()
}

/// Altı çizili bağlantı metni (sanatçı adı, albüm adı); tıklandıysa true.
#[allow(clippy::too_many_arguments)]
pub(crate) fn link(ui: &egui::Ui, pos: egui::Pos2, align: Align2, id: impl egui::AsIdSalt, text: &str, font: egui::FontId, color: Color32, max_w: f32) -> (f32, bool) {
    let g = galley(ui, text, font, color, max_w);
    let rect = align.anchor_size(pos, g.size());
    let w = g.size().x;
    let resp = super::click(ui, rect, ("baglanti", id), text);
    // Renk ve alt çizgi yumuşakça gelir (alt çizgi ayrıca ortadan iki yana açılır).
    let h = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
    let col = ds::mix(color, ds::text(), h);
    ui.painter().galley_with_override_text_color(rect.min, g, col);
    if h > 0.01 {
        let half = rect.width() / 2.0 * h;
        let y = rect.bottom() - 1.0;
        ui.painter().line_segment([pos2(rect.center().x - half, y), pos2(rect.center().x + half, y)], Stroke::new(1.0, col.gamma_multiply(h)));
    }
    focus_ring(ui, &resp, rect, 3.0);
    (w, resp.clicked())
}

#[allow(clippy::too_many_arguments)]
/// Parçanın sanatçıları: her ad ayrı bağlantı ("A, B, C"); üzerine gelinen tek ad vurgulanır.
/// Sığmazsa son görünen ad "…" ile kısalır. Dönüş: (kaplanan genişlik, tıklanan sanatçının
/// anahtarı — `Route::Artist` için).
pub(crate) fn artist_links(ui: &egui::Ui, pos: egui::Pos2, align: Align2, id: impl egui::AsIdSalt + Copy, t: &crate::model::Track, font: egui::FontId, color: Color32, max_w: f32) -> (f32, Option<String>) {
    name_links(ui, pos, align, id, &t.artist_links(), font, color, max_w)
}

/// Virgülle ayrılmış tıklanabilir adlar (sanatçılar). Tıklanan adın sayfa anahtarı döner
/// (anahtarı bilinmeyen ad için "ad:<ad>"); ilk değer çizilen genişlik.
#[allow(clippy::too_many_arguments)]
pub(crate) fn name_links(ui: &egui::Ui, pos: egui::Pos2, align: Align2, id: impl egui::AsIdSalt + Copy, links: &[(&str, &str)], font: egui::FontId, color: Color32, max_w: f32) -> (f32, Option<String>) {
    let sep = galley(ui, ", ", font.clone(), color, f32::INFINITY);
    // Önce yerleşim: hangi adlar, hangi genişlikte sığıyor.
    let mut parts = Vec::with_capacity(links.len());
    let mut w = 0.0;
    for (i, (name, _)) in links.iter().enumerate() {
        let room = max_w - w - if i > 0 { sep.size().x } else { 0.0 };
        if room < 24.0 && i > 0 {
            break;
        }
        let g = galley(ui, name, font.clone(), color, room);
        let full = g.size().x;
        let cut = g.elided;
        w += full + if i > 0 { sep.size().x } else { 0.0 };
        parts.push((i, g));
        if cut {
            break;
        }
    }
    let h = sep.size().y;
    let area = align.anchor_size(pos, vec2(w, h));
    let mut x = area.left();
    let mut clicked = None;
    for (n, (i, g)) in parts.into_iter().enumerate() {
        if n > 0 {
            ui.painter().galley_with_override_text_color(pos2(x, area.top()), sep.clone(), color);
            x += sep.size().x;
        }
        let (name, key) = links[i];
        let rect = Rect::from_min_size(pos2(x, area.top()), g.size());
        let resp = super::click(ui, rect, ("sanatci-baglanti", id, i), name);
        let h = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
        let col = ds::mix(color, ds::text(), h);
        if h > 0.01 {
            let half = rect.width() / 2.0 * h;
            let y = rect.bottom() - 1.0;
            ui.painter().line_segment([pos2(rect.center().x - half, y), pos2(rect.center().x + half, y)], Stroke::new(1.0, col.gamma_multiply(h)));
        }
        x += g.size().x;
        ui.painter().galley_with_override_text_color(rect.min, g, col);
        focus_ring(ui, &resp, rect, 3.0);
        if resp.clicked() {
            clicked = Some(if key.is_empty() { format!("ad:{name}") } else { key.to_string() });
        }
    }
    (w, clicked)
}

/// Beğeni kalbi: beğenildiyse yeşil dolu; değişince kısa bir "pop".
pub(crate) fn heart(ui: &egui::Ui, rect: Rect, id: impl egui::AsIdSalt, liked: bool) -> Response {
    let name = if liked { t!("ortak.begenilerden_cikar") } else { t!("ortak.begenilere_ekle") };
    let resp = ui.interact(Rect::from_center_size(rect.center(), rect.size().max(Vec2::splat(ds::HIT))), ui.scope_id().with(("kalp", id)), Sense::click());
    label(&resp, egui::Role::Button, name);
    // Durum değiştiği an (bu karede ya da başka yerden: kısayol, öbür kalp) geçiş oynar.
    let now = ui.input(|i| i.time);
    let key = resp.id.with("gecis");
    let (was, at) = ui.data(|d| d.get_temp::<(bool, f64)>(key)).unwrap_or((liked, f64::NEG_INFINITY));
    let at = if was != liked { now } else { at };
    ui.data_mut(|d| d.insert_temp(key, (liked, at)));
    let k = if ds::reduced(ui.ctx()) { 1.0 } else { ((now - at) / 0.5).clamp(0.0, 1.0) as f32 };
    if k < 1.0 {
        crate::ui::ds::tick(ui.ctx());
    }
    let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
    let press = ds::anim(ui.ctx(), resp.id.with("p"), resp.is_pointer_button_down_on(), 0.06);
    let c = rect.center();
    let size = rect.height() * 0.8 * (1.0 + 0.08 * hover - 0.12 * press);
    if crate::ui::chill::active() {
        // Chill (referans): koyu dolu kalp; beğenilmemişse ince çizgili kalp. Beğenince kalp
        // esneyerek dolar, çevresinde pembe bir halka açılır.
        let dark = ds::is_light();
        let ink = if dark { Color32::from_rgb(40, 38, 44) } else { Color32::WHITE };
        if liked {
            let s = if k < 1.0 { back_out(k) } else { 1.0 };
            icons::paint_at(ui.painter(), c, size * (0.5 + 0.5 * s), Icon::HeartFill, ink);
            if k < 1.0 {
                let a = ((1.0 - k) * 220.0) as u8;
                ui.painter().circle_stroke(c, rect.height() * (0.4 + 0.55 * k), Stroke::new(2.0 * (1.0 - k), super::with_alpha(Color32::from_rgb(236, 72, 120), a)));
            }
        } else {
            let col = if dark { ds::mix(Color32::from_rgb(70, 68, 76), ds::text(), hover) } else { Color32::WHITE };
            if k < 1.0 {
                icons::paint_at(ui.painter(), c, size * (0.6 + 0.4 * (1.0 - k)), Icon::HeartFill, ink.gamma_multiply(1.0 - k));
            }
            icons::paint_at(ui.painter(), c, size, Icon::Heart, col.gamma_multiply(k.max(0.2)));
        }
        focus_ring(ui, &resp, rect, rect.height() / 2.0);
        return resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(name);
    }
    if liked {
        // Beğenildi: yeşil kalp esneyerek gelir (aşıp geri döner), çevresine yeşil kıvılcımlar saçılır.
        let s = if k < 1.0 { back_out(k) } else { 1.0 };
        icons::paint_at(ui.painter(), c, size * (0.4 + 0.6 * s), Icon::HeartFill, ds::green());
        if k < 1.0 {
            let spread = rect.height() * (0.55 + 0.6 * k);
            let a = ((1.0 - k) * 230.0) as u8;
            for n in 0..7 {
                let ang = n as f32 / 7.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                let p = c + vec2(ang.cos(), ang.sin()) * spread;
                ui.painter().circle_filled(p, 2.2 * (1.0 - k) + 0.6, super::with_alpha(ds::green(), a));
            }
            ui.painter().circle_stroke(c, rect.height() * (0.4 + 0.5 * k), Stroke::new(2.0 * (1.0 - k), super::with_alpha(ds::green(), a / 2)));
        }
    } else {
        // Beğenilmedi: yuvarlak içinde artı; çıkarıldıysa kalp sönerken artı belirir.
        if k < 1.0 {
            let f = 1.0 - k;
            icons::paint_at(ui.painter(), c, size * (0.5 + 0.5 * f), Icon::HeartFill, ds::green().gamma_multiply(f));
        }
        let col = ds::mix(ds::text2(), ds::text(), hover);
        icons::paint_at(ui.painter(), c, size * (0.7 + 0.3 * k), Icon::PlusCircle, col.gamma_multiply(k.max(0.15)));
    }
    focus_ring(ui, &resp, rect, rect.height() / 2.0);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(name)
}

/// Esneyerek oturma: hedefi biraz aşıp geri döner (0..1 → 0..1).
use crate::ui::anim::back_out;

/// Kayan vurgulu sekme şeridi: seçili sekmenin arkasındaki beyaz hap yeni sekmeye kayar,
/// üstündeki yazı vurgunun kapladığı oranda kararır. Seçilen (değişen) sekmeyi döner.
pub(crate) fn segmented(ui: &egui::Ui, left_center: egui::Pos2, id: &str, items: &[(u8, &str, Option<Icon>)], cur: u8) -> Option<u8> {
    let pad = 4.0;
    let h = 38.0;
    let widths: Vec<f32> = items.iter().map(|(_, l, ic)| galley(ui, l, ds::title_bold(), ds::text(), 200.0).size().x + if ic.is_some() { 52.0 } else { 34.0 }).collect();
    let total: f32 = widths.iter().sum::<f32>() + 2.0 * pad;
    let outer = Rect::from_min_size(pos2(left_center.x, left_center.y - h / 2.0), vec2(total, h));
    ui.painter().rect_filled(outer, h / 2.0, Color32::from_black_alpha(if ds::is_light() { 22 } else { 70 }));
    ui.painter().rect_stroke(outer, h / 2.0, Stroke::new(1.0, ds::veil(16)), egui::StrokeKind::Inside);
    let mut x = outer.left() + pad;
    let mut rects = Vec::new();
    for w in &widths {
        rects.push(Rect::from_min_size(pos2(x, outer.top() + pad), vec2(*w, h - 2.0 * pad)));
        x += w;
    }
    let sel = items.iter().position(|(i, _, _)| *i == cur).unwrap_or(0);
    let dur = if ds::reduced(ui.ctx()) { 0.0 } else { 0.22 };
    let ax = ui.ctx().animate_value_with_time(egui::Id::NULL.with((id, "x")), rects[sel].left(), dur);
    let aw = ui.ctx().animate_value_with_time(egui::Id::NULL.with((id, "w")), rects[sel].width(), dur);
    let hl = Rect::from_min_size(pos2(ax, outer.top() + pad), vec2(aw, h - 2.0 * pad));
    ui.painter().rect_filled(hl, hl.height() / 2.0, Color32::WHITE);
    let mut picked = None;
    for (k, (i, label, icon)) in items.iter().enumerate() {
        let r = rects[k];
        let resp = super::click(ui, r, (id, *i), label);
        // Vurgunun üstündeki yazı siyah; geçerken renk vurgunun kapladığı orana göre.
        let cover = ((hl.right().min(r.right()) - hl.left().max(r.left())) / r.width()).clamp(0.0, 1.0);
        let col = ds::mix(if resp.hovered() { ds::text() } else { ds::text().gamma_multiply(0.82) }, Color32::BLACK, cover);
        let g = galley(ui, label, ds::title_bold(), col, 200.0);
        let iw = if icon.is_some() { 22.0 } else { 0.0 };
        let gx = r.center().x - (g.size().x + iw) / 2.0;
        if let Some(ic) = icon {
            icons::paint_at(ui.painter(), pos2(gx + 8.0, r.center().y), 16.0, *ic, col);
        }
        ui.painter().galley_with_override_text_color(pos2(gx + iw, r.center().y - g.size().y / 2.0), g, col);
        if resp.clicked() && *i != cur {
            picked = Some(*i);
        }
    }
    picked
}
