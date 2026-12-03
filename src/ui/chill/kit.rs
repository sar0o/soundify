//! Chill bileşenleri: kenardan kenara afiş, ışıltı halkalı oynat düğmesi, buzlu kartlar.

use eframe::egui::{self, Align2, Color32, Rect, Sense, Stroke, Vec2, pos2, vec2};

use crate::{
    icons::{self, Icon},
    ui::{
        App, ds,
        kit::{
            self, button,
            button::IconButton,
            card::{Art, Card, CardOut},
        },
        pages::{Cover, Hero, HeroOut},
    },
};

/// Afişin yüksekliği: referanstaki 265 (kısa pencerede kartın en çok %42'si).
pub(crate) fn banner_h(card: Rect) -> f32 {
    super::spec::BANNER_H.min(card.height() * 0.42).max(180.0)
}

/// Çapraz degradeli daire (vurgu dolgulu oynat düğmesi: seçili vurgunun üç durağı).
fn diag_disc(p: &egui::Painter, c: egui::Pos2, r: f32, stops: [Color32; 3], alpha: f32) {
    const N: u32 = 56;
    let dir = vec2(1.0, 1.0).normalized();
    let col = |q: egui::Pos2| {
        let t = (((q - c).dot(dir) / r) * 0.5 + 0.5).clamp(0.0, 1.0);
        let k = if t < 0.5 { ds::mix(stops[0], stops[1], t * 2.0) } else { ds::mix(stops[1], stops[2], (t - 0.5) * 2.0) };
        k.gamma_multiply(alpha)
    };
    let mut m = egui::Mesh::default();
    m.colored_vertex(c, col(c));
    for i in 0..N {
        let a = std::f32::consts::TAU * i as f32 / N as f32;
        let q = c + vec2(a.cos(), a.sin()) * r;
        m.colored_vertex(q, col(q));
    }
    for i in 0..N {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % N);
    }
    p.add(egui::Shape::mesh(m));
}

/// Işıltı halkalı büyük oynat düğmesi. Varsayılan siyah daire, beyaz simge (referans); arkasında
/// kapağın renginden yumuşak bir hale, çalarken nefes alır (yalnız "Canlı oynatıcı" açıkken).
/// "Oynat düğmeleri: Vurgu" seçilirse daire vurgu degradesiyle dolar. `tint`: kapağın rengi.
pub(crate) fn glow_play(ui: &egui::Ui, c: egui::Pos2, d: f32, id: impl egui::AsIdSalt + Copy, playing: bool, enter: f32) -> egui::Response {
    glow_play_tinted(ui, c, d, id, playing, enter, Color32::from_rgb(196, 150, 190))
}

pub(crate) fn glow_play_tinted(ui: &egui::Ui, c: egui::Pos2, d: f32, id: impl egui::AsIdSalt + Copy, playing: bool, enter: f32, tint: Color32) -> egui::Response {
    let t = ui.input(|i| i.time) as f32;
    let ink = super::prefs::get().play == super::prefs::PlayStyle::Ink;
    // Nabız yalnız vurgu düğmesinde: siyah düğme çalarken boşuna kare istemesin.
    let pulse = if playing && !ink && !ds::reduced(ui.ctx()) {
        crate::ui::ds::tick_hz(ui.ctx(), 30.0);
        (t * 1.8).sin() * 0.5 + 0.5
    } else {
        0.0
    };
    let rect = Rect::from_center_size(c, Vec2::splat(d));
    let name = if playing { t!("sayfalar.duraklat") } else { t!("sayfalar.cal") };
    let resp = kit::click(ui, rect, ("chill-oynat", id), name).on_hover_cursor(egui::CursorIcon::PointingHand);
    let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
    let press = ds::anim(ui.ctx(), resp.id.with("p"), resp.is_pointer_button_down_on(), 0.1);
    let k = d / super::spec::PLAY_D;
    let e = enter.clamp(0.0, 1.0);
    let prefs = super::prefs::get();
    let stops = prefs.accent.stops(Some(tint));
    // Vurgu düğmesinde dış ve iç hale (referansta ~80 ve ~56 yarıçap), çalarken nabız. Siyah düğme
    // sade: hale ve nabız yok, yalnız yumuşak bir gölge.
    if !ink {
        let (outer, inner) = (ds::mix(tint, ds::mix(stops[0], Color32::WHITE, 0.55), 0.45), ds::mix(tint, stops[1], 0.55));
        super::cover_fx::blob(ui.painter(), c, Vec2::splat((d / 2.0 + 46.0 * k) * (1.0 + 0.06 * pulse + 0.04 * hover)), kit::with_alpha(outer, (120.0 * e) as u8));
        ui.painter().circle_filled(c, (d / 2.0 + 19.0 * k) * (1.0 + 0.05 * pulse), kit::with_alpha(inner, ((58.0 + 20.0 * hover) * e) as u8));
    }
    let r = d / 2.0 * (1.0 + 0.04 * hover - 0.05 * press);
    let shade = if ink { Color32::from_black_alpha(((40.0 + 24.0 * hover) * e) as u8) } else { kit::with_alpha(ds::mix(stops[1], Color32::BLACK, 0.55), (70.0 * e) as u8) };
    kit::shadow(ui, Rect::from_center_size(c + vec2(0.0, (4.0 + 2.0 * hover) * k), Vec2::splat(r * 2.0)), r, 18, [0, 6], shade);
    if ink {
        // Üzerine gelince hafifçe açılan siyah; üst kenarda ince bir ışık.
        ui.painter().circle_filled(c, r, ds::mix(super::spec::INK, Color32::from_rgb(44, 44, 52), 0.5 * hover).gamma_multiply(e));
        ui.painter().circle_stroke(c, r - 0.5, egui::Stroke::new(1.0, Color32::from_white_alpha((18.0 * e) as u8)));
    } else {
        diag_disc(ui.painter(), c, r, stops, e);
    }
    let tp = ds::anim(ui.ctx(), resp.id.with("ikon"), playing, 0.26);
    kit::morph::play_pause(ui.painter(), c + vec2(if tp < 0.5 { 2.0 * k } else { 0.0 }, 0.0), d * 0.3 * (1.0 + 0.04 * hover), tp, super::spec::ON_INK.gamma_multiply(e));
    resp.on_hover_text(name)
}

/// Afişte başlığın arkasındaki pusun tonu: seçili vurgunun ilk durağı, referansın pembesine
/// yakın tutulur (Günbatımı'nda referansın kendisi).
pub(crate) fn haze_hue() -> Color32 {
    ds::mix(super::prefs::get().accent.stops(None)[0], Color32::from_rgb(206, 128, 160), 0.45)
}

/// Pusun altındaki koyu renk havuzu.
fn pool_hue() -> Color32 {
    ds::mix(super::prefs::get().accent.stops(None)[1], Color32::from_rgb(20, 12, 24), 0.62)
}

/// Beyaz simge düğmesi (afişin alt satırı).
fn banner_icon(ui: &egui::Ui, c: egui::Pos2, icon: Icon, name: &str, id: impl egui::AsIdSalt, on: bool, alpha: f32) -> egui::Response {
    let col = if on { ds::mix(super::prefs::get().accent.stops(None)[0], Color32::WHITE, 0.45) } else { Color32::WHITE };
    IconButton::new(icon, name).tip(name).fg(col.gamma_multiply(alpha)).glyph(22.0).id(id).show(ui, Rect::from_center_size(c, Vec2::splat(36.0)))
}

impl App {
    pub(crate) fn chill_banner(&mut self, ui: &mut egui::Ui, r: Rect, h: Hero, side_cover: bool) -> HeroOut {
        self.chill_banner_in(ui, r, h, side_cover, false)
    }

    /// Kenardan kenara afiş (referanstaki "Chill Vibes" başlığı). Arkada içeriğin fotoğrafı:
    /// kapağın bulanığı bütün genişliği doldurur, kapağın kendisi başlığın hemen sağında net
    /// durur ve iki yanı bulanığa söner; başlığın arkasında kapağın renginden pembe bir pus.
    /// Fotoğrafın yeri başlığın genişliğine göre ayarlanır (kısa başlıkta sola, uzunda sağa).
    /// Üstünde dev beyaz başlık, "Tür • N şarkı • süre", altta ⋯ ve iğne (albümde kalp,
    /// sanatçıda "Takip et"); sağda ışıltılı oynat.
    ///
    /// Hareket: sayfaya girince fotoğraf hafifçe yakından yerine oturur, başlık aşağıdan çıkar;
    /// bir sayfadan ötekine geçerken eski fotoğraf yenisine çapraz söner. `h.collapse` (0..1)
    /// tablonun kaydırılmasıyla afişi ince bir şeride daraltır: fotoğraf yarı hızda kayar
    /// (paralaks), büyük başlık söner, şeritte küçük başlık ve küçülmüş oynat kalır.
    ///
    /// `r` afişin tam (daralmamış) dikdörtgeni. `side_cover`: albüm/sanatçı kapağı solda kare.
    /// `inset`: kartın içinde dört köşesi yuvarlak; değilse kartın üst bandı (alt kenar düz).
    pub(crate) fn chill_banner_in(&mut self, ui: &mut egui::Ui, r: Rect, h: Hero, side_cover: bool, inset: bool) -> HeroOut {
        use super::cover_fx::{blob, crossfade, ease_out, grid, pastel, smooth};
        use super::spec::{BANNER_MINI, BANNER_PAD as PAD, PLAY_D, PLAY_FROM_RIGHT, PLAY_Y, TITLE_PX};
        let radius = super::prefs::card_r();
        let ctx = ui.ctx().clone();
        let t_now = ui.input(|i| i.time);
        let reduced = ds::reduced(&ctx);
        let since = (t_now - self.route_changed_at) as f32;
        let enter = if reduced { 1.0 } else { ease_out(since / 0.34) };
        let settle = if reduced { 1.0 } else { ease_out(since / 0.7) };
        let meta_in = if reduced { 1.0 } else { ease_out((since - 0.08) / 0.34) };
        if settle < 1.0 {
            crate::ui::ds::tick(&ctx);
        }
        let c = h.collapse.clamp(0.0, 1.0);
        let vis_h = r.height() - (r.height() - BANNER_MINI) * c;
        let vr = Rect::from_min_size(r.min, vec2(r.width(), vis_h));
        let shift = r.height() - vis_h;
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("chill-afis", h.salt)).max_rect(vr));
        child.set_clip_rect(vr.intersect(ui.clip_rect()));
        // Alt köşeler kırpılsın diye zemin kartın altına taşan dikdörtgene çizilir.
        let full = if inset { vr } else { Rect::from_min_max(vr.min, pos2(vr.right(), vr.bottom() + radius + 2.0)) };
        let photo = h.photo.or(match &h.cover {
            Cover::Image(Some(u)) | Cover::Round(Some(u)) => Some(*u),
            Cover::Mosaic(c, _) if !c.is_empty() => Some(c[0].as_str()),
            _ => None,
        });
        let found = h.color.or_else(|| photo.and_then(crate::ui::images::cover_color)).or_else(|| cover_url(&h.cover).and_then(crate::ui::images::cover_color));
        let tint = super::cover_fx::anim_color(&ctx, egui::Id::NULL.with(("chill-afis-renk", h.salt)), found.map(ds::ambient).unwrap_or(Color32::from_rgb(190, 130, 160)), 0.5);
        let haze = ds::mix(pastel(tint, 0.55, 0.78), haze_hue(), 0.42);
        // ---- zemin: renk, kapağın bulanığı ----
        kit::round_gradient(&child, full, radius, ds::mix(haze, Color32::WHITE, 0.08), ds::mix(tint, Color32::from_rgb(200, 190, 210), 0.5), false);
        let (cur, prev, k) = crossfade(&ctx, egui::Id::NULL.with("chill-afis-gecis"), photo.or(h.banner), 0.45);
        let painter = child.painter().clone();
        let style = super::prefs::get().banner;
        let blurred = style != super::prefs::Banner::Color;
        if blurred && let Some(p) = &prev {
            self.backdrop(&child, Some(p), full, radius, None);
        }
        if blurred && cur.is_some() {
            // Yeni bulanık zemin eskisinin üstüne solarak gelir.
            let mut layer = child.new_child(egui::UiBuilder::new().max_rect(full));
            layer.set_opacity(k);
            layer.set_clip_rect(child.clip_rect());
            self.backdrop(&layer, cur.as_deref(), full, radius, None);
        }
        // ---- başlık ölçüsü (fotoğrafın yeri buna göre) ----
        let mut left = r.left() + PAD;
        let cover_s = (r.height() - 2.0 * PAD).min(220.0);
        if side_cover {
            left += cover_s + 28.0;
        }
        let play_d = PLAY_D * (1.0 - 0.42 * c);
        let play_full = pos2(r.right() - PLAY_FROM_RIGHT, r.top() + PLAY_Y.min(r.height() * 0.5));
        let play_mini = pos2(r.right() - PAD - 22.0, vr.center().y);
        let pc = play_full + (play_mini - play_full) * smooth(c);
        let tw = (play_full.x - PLAY_D / 2.0 - 60.0 - left).max(120.0);
        let mut g = None;
        for px in [TITLE_PX, 64.0, 54.0, 46.0, 38.0, 30.0] {
            let cand = kit::galley_wrapped(&child, h.title, crate::fonts::bold(px), Color32::WHITE, tw, 1);
            if !cand.elided {
                g = Some(cand);
                break;
            }
        }
        let g = g.unwrap_or_else(|| kit::galley_wrapped(&child, h.title, crate::fonts::bold(30.0), Color32::WHITE, tw, 1));
        let ty = r.top() + PAD + (1.0 - enter) * 10.0 - shift * 0.6;
        let title_rect = Rect::from_min_size(pos2(left - 3.0, ty), g.size());
        // ---- net fotoğraf: başlığın sağında, kenarları bulanığa söner ----
        if !side_cover && style == super::prefs::Banner::Photo {
            if let Some(b) = h.banner {
                // Geniş sanatçı bandı: kartın sağ yanını doldurur, sola doğru söner.
                let br = Rect::from_min_max(pos2(r.left() + r.width() * 0.28, r.top() - shift * 0.5), pos2(r.right(), r.bottom() - shift * 0.5));
                let zr = br.expand2(br.size() * 0.03 * (1.0 - settle));
                self.feathered_photo(&child, Some(b), zr, vr, vec2(0.6, 0.3), (0.35, 0.0), 0.0, k.max(if prev.is_some() { 0.0 } else { 1.0 }));
            } else if photo.is_some() {
                let pw = r.height() * 1.3;
                let natural = r.left() + r.width() * 0.49;
                let after_title = title_rect.right() + pw * 0.4;
                let cx = natural.max(after_title).min(play_full.x - PLAY_D - pw * 0.42);
                let pr = Rect::from_center_size(pos2(cx, r.center().y - shift * 0.5), vec2(pw, r.height()));
                let zr = pr.expand2(pr.size() * 0.06 * (1.0 - settle));
                if let Some(p) = &prev {
                    self.feathered_photo(&child, Some(p), zr, vr, vec2(0.5, 0.32), (0.26, 0.3), 0.0, 1.0 - k);
                }
                self.feathered_photo(&child, cur.as_deref(), zr, vr, vec2(0.5, 0.32), (0.26, 0.3), 0.0, k);
            }
        }
        // ---- pus: başlığın arkası kapağın renginden pembe; sağa doğru fotoğraf açılır ----
        let haze_end = (title_rect.right() + 120.0).max(r.left() + r.width() * 0.36);
        let col = |q: egui::Pos2| {
            let u = ((q.x - r.left()) / (haze_end - r.left())).clamp(0.0, 1.0);
            kit::with_alpha(haze, (165.0 * (1.0 - smooth(u))) as u8)
        };
        painter.add(egui::Shape::mesh(grid(full, radius, 16, 4, &col, None)));
        // Başlığa uyan renk havuzu: yazının boyunca uzanan, kapağın renginde koyu bir leke
        // (beyaz yazı hangi fotoğrafta olsa okunur).
        let pool = ds::mix(haze, pool_hue(), 0.35);
        blob(&painter, title_rect.center() + vec2(0.0, 6.0), vec2(title_rect.width() * 0.62 + 50.0, title_rect.height() * 0.9 + 16.0), kit::with_alpha(pool, (60.0 * (1.0 - c)) as u8));
        // Alt kenarda hafif koyuluk (simgeler okunsun) ve üstte ince ışık.
        let shade = |q: egui::Pos2| {
            let v = ((q.y - vr.top()) / vr.height()).clamp(0.0, 1.0);
            Color32::from_black_alpha((44.0 * smooth((v - 0.45) / 0.55)) as u8)
        };
        painter.add(egui::Shape::mesh(grid(full, radius, 2, 6, &shade, None)));
        // ---- kare kapak (albüm, sanatçı) ----
        let big = (1.0 - c / 0.6).clamp(0.0, 1.0);
        if side_cover {
            let cr = Rect::from_min_size(pos2(r.left() + PAD, r.top() + PAD - shift * 0.6), Vec2::splat(cover_s));
            let round = matches!(h.cover, Cover::Round(_));
            let rad = if round { cover_s / 2.0 } else { 14.0 };
            let mut cc = child.new_child(egui::UiBuilder::new().max_rect(vr));
            cc.set_opacity(big * enter);
            cc.set_clip_rect(child.clip_rect());
            kit::shadow(&cc, cr, rad, 30, [0, 12], Color32::from_black_alpha(90));
            match &h.cover {
                Cover::Image(u) | Cover::Round(u) => self.image(&cc, *u, cr, rad, ds::well()),
                Cover::Mosaic(cv, ic) => self.mosaic(&cc, cv, cr, rad, *ic),
                Cover::Liked => kit::liked_tile(&cc, cr, rad),
                Cover::Icon(ic) => kit::icon_tile(&cc, cr, *ic, rad),
            }
        }
        // ---- başlık ----
        let fade = |c: Color32, a: f32| c.gamma_multiply(a);
        if big > 0.0 {
            child.painter().galley_with_override_text_color(title_rect.min + vec2(0.0, 2.0), g.clone(), Color32::from_black_alpha((50.0 * enter * big) as u8));
            child.painter().galley_with_override_text_color(title_rect.min, g.clone(), fade(Color32::WHITE, enter * big));
        }
        // Şeritteki küçük başlık.
        let mini = smooth((c - 0.5) / 0.5);
        if mini > 0.0 {
            kit::text(&child, pos2(r.left() + PAD, vr.center().y), Align2::LEFT_CENTER, h.title, crate::fonts::bold(28.0), fade(Color32::WHITE, mini), (pc.x - play_d - r.left() - 2.0 * PAD).max(80.0));
        }
        // ---- bilgi satırı: tür • (bağlantılar) • haplar ----
        let meta_a = meta_in * (1.0 - c / 0.4).clamp(0.0, 1.0);
        let my = ty + g.size().y + 16.0;
        let meta_font = crate::fonts::regular(16.0);
        let meta_col = fade(Color32::from_white_alpha(235), meta_a);
        let mut x = left;
        let right = left + tw;
        let mut route = None;
        if meta_a > 0.0 {
            let dot = |ui: &egui::Ui, x: &mut f32| {
                *x += kit::text(ui, pos2(*x, my), Align2::LEFT_CENTER, "  •  ", meta_font.clone(), meta_col, 40.0);
            };
            if h.verified {
                icons::paint_at(child.painter(), pos2(x + 9.0, my), 18.0, Icon::Verified, meta_col);
                x += 24.0;
            }
            x += kit::text(&child, pos2(x, my), Align2::LEFT_CENTER, h.kind, meta_font.clone(), meta_col, right - x);
            // Listede referanstaki gibi yalnız tür ve sayılar; albüm/sanatçıda sahip bağlantıları.
            if side_cover {
                for (i, (name, to)) in h.links.iter().enumerate() {
                    if x > right - 40.0 {
                        break;
                    }
                    dot(&child, &mut x);
                    if i == 0
                        && let Some(a) = &h.avatar
                    {
                        self.avatar(&child, Some(a), pos2(x + 11.0, my), 11.0);
                        x += 28.0;
                    }
                    let (lw, cl) = button::link(&child, pos2(x, my), Align2::LEFT_CENTER, ("chill-afis-bag", h.salt, i), name, crate::fonts::bold(16.0), meta_col, (right - x).max(40.0));
                    if cl {
                        route = Some(to.clone());
                    }
                    x += lw;
                }
            }
            for (_, text) in &h.chips {
                let tg = kit::galley(&child, text, meta_font.clone(), meta_col, 300.0);
                if x + tg.size().x + 30.0 > right {
                    break;
                }
                dot(&child, &mut x);
                x += kit::text(&child, pos2(x, my), Align2::LEFT_CENTER, text, meta_font.clone(), meta_col, right - x);
            }
        }
        // ---- alt satır: ⋯ ve iğne (albümde kalp, sanatçıda Takip et) ----
        let by = (r.top() + 222.0).min(r.bottom() - 40.0) - shift * 0.6;
        let mut bx = left + 10.0;
        let icons_a = meta_a;
        let mut out = HeroOut { play: false, shuffle: false, save: false, pill: false, radio: false, route, menu: child.interact(Rect::NOTHING, child.make_persistent_id(("chill-afis-bos", h.salt)), Sense::hover()), tools: None, cover_edit: false, pin: false };
        if icons_a > 0.05 {
            out.menu = banner_icon(&child, pos2(bx, by), Icon::Dots, t!("sahne.diger"), ("chill-afis-menu", h.salt), false, icons_a);
            bx += 52.0;
            if let Some(p) = h.pinned {
                out.pin = banner_icon(&child, pos2(bx, by), Icon::PushPin, if p { t!("menu.sabitleme_kaldir") } else { t!("menu.sabitle") }, ("chill-afis-igne", h.salt), p, icons_a).clicked();
                bx += 52.0;
            }
            if let Some(s) = h.saved {
                let hr = Rect::from_center_size(pos2(bx, by), Vec2::splat(28.0));
                let _white = ds::dark_scope();
                out.save = button::heart(&child, hr, ("chill-afis-kaydet", h.salt), s).clicked();
                bx += 52.0;
            }
            if let Some((text, icon, tip)) = h.pill {
                // Buzlu beyaz hap ("Takip et").
                let g = kit::galley(&child, text, ds::title_bold(), Color32::WHITE, 220.0);
                let pr = Rect::from_min_size(pos2(bx - 8.0, by - 17.0), vec2(g.size().x + 46.0, 34.0));
                let resp = kit::click(&child, pr, ("chill-afis-hap", h.salt), text).on_hover_text(tip);
                let hv = ds::anim(child.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
                child.painter().rect_filled(pr, 17.0, Color32::from_white_alpha(((46.0 + 40.0 * hv) * icons_a) as u8));
                child.painter().rect_stroke(pr, 17.0, Stroke::new(1.0, Color32::from_white_alpha((150.0 * icons_a) as u8)), egui::StrokeKind::Inside);
                icons::paint_at(child.painter(), pos2(pr.left() + 18.0, by), 16.0, icon, fade(Color32::WHITE, icons_a));
                child.painter().galley_with_override_text_color(pos2(pr.left() + 32.0, by - g.size().y / 2.0), g, fade(Color32::WHITE, icons_a));
                out.pill = resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
            }
        }
        // ---- oynat ----
        if h.playable {
            out.play = glow_play_tinted(&child, pc, play_d, ("chill-afis-oynat", h.salt), h.playing, enter, tint).clicked();
        }
        out
    }
}

fn cover_url<'a>(c: &Cover<'a>) -> Option<&'a str> {
    match c {
        Cover::Image(u) | Cover::Round(u) => *u,
        Cover::Mosaic(c, _) => c.first().map(String::as_str),
        _ => None,
    }
}

impl App {
    /// Afişin üstünde listede ara: buzlu beyaz hap, beyaz yazı (⌘F ile odaklanır).
    pub(crate) fn chill_filter(&mut self, ui: &mut egui::Ui, right_center: egui::Pos2, width: f32) {
        let rect = Align2::RIGHT_CENTER.anchor_size(right_center, vec2(width, 38.0));
        let focused = ui.memory(|m| m.has_focus(ui.make_persistent_id("chill-suzgec-odak")));
        ui.painter().rect_filled(rect, 19.0, Color32::from_white_alpha(if focused { 80 } else { 52 }));
        ui.painter().rect_stroke(rect, 19.0, Stroke::new(1.0, Color32::from_white_alpha(140)), egui::StrokeKind::Inside);
        icons::paint_at(ui.painter(), pos2(rect.left() + 20.0, rect.center().y), 17.0, Icon::Search, Color32::WHITE);
        let edit = egui::TextEdit::singleline(&mut self.filter)
            .id(ui.make_persistent_id("chill-suzgec-odak"))
            .frame(egui::Frame::NONE)
            .font(ds::body())
            .text_color(Color32::WHITE)
            .align(Align2::LEFT_CENTER)
            .hint_text(egui::RichText::new(t!("sahne.listede_ara")).color(Color32::from_white_alpha(200)));
        let r = kit::put(ui, "chill-suzgec", Rect::from_min_max(pos2(rect.left() + 38.0, rect.top()), pos2(rect.right() - 12.0, rect.bottom())), edit);
        kit::label(&r, egui::Role::TextInput, t!("sahne.listede_ara"));
        if std::mem::take(&mut self.find_focus) {
            r.request_focus();
        }
        if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.filter.clear();
            r.surrender_focus();
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !self.filter.trim().is_empty() {
            self.filter_play = true;
        }
    }
}

/// Chill bölüm başlığı: koyu kalın başlık, sağda "Tümünü göster". Dönen: sağdaki bağlantıya basıldı.
pub(crate) fn section(ui: &mut egui::Ui, id: impl egui::AsIdSalt, title: &str, more: Option<&str>) -> bool {
    let w = ui.available_width();
    ui.add_space(ds::S5);
    let r = kit::space(ui, vec2(w, 34.0));
    // Sağda bağlantı yoksa başlık bütün satırı kullanabilir (uzun raf adları kesilmesin).
    kit::text(ui, r.left_center(), Align2::LEFT_CENTER, title, crate::fonts::bold(22.0), ds::text(), if more.is_some() { w - 160.0 } else { w });
    let mut clicked = false;
    if let Some(m) = more {
        let g = kit::galley(ui, m, ds::title(), ds::text2(), 200.0);
        let mr = Rect::from_min_size(pos2(r.right() - g.size().x, r.center().y - g.size().y / 2.0), g.size());
        let resp = kit::click(ui, mr.expand(6.0), ("chill-bolum", id), m);
        let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
        ui.painter().galley_with_override_text_color(mr.min, g, ds::mix(ds::text2(), ds::text(), hv));
        clicked = resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    }
    ui.add_space(ds::S2);
    clicked
}

/// Kart: kapak (yuvarlak köşe, yumuşak gölge), altında kalın ad ve gri alt satır. Üzerine
/// gelince buzlu beyaz zemin açılır, kapağın köşesinde degradeli oynat belirir.
pub(crate) const CARD_TEXT: f32 = 58.0;

impl App {
    pub(crate) fn chill_card(&mut self, ui: &egui::Ui, rect: Rect, id: impl egui::AsIdSalt + Copy, c: &Card) -> CardOut {
        let resp = kit::click(ui, rect, ("chill-kart", id), &c.title);
        let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.has_focus() || resp.context_menu_opened(), ds::FAST);
        if hover > 0.0 {
            ui.painter().rect_filled(rect.expand(8.0), 20.0, Color32::from_white_alpha((120.0 * hover) as u8));
        }
        let art = Rect::from_min_size(rect.min, Vec2::splat(rect.width()));
        let round = c.art == Art::Round;
        let rad = if round { art.width() / 2.0 } else { 14.0 };
        kit::shadow(ui, art, rad, 18, [0, 8], Color32::from_black_alpha((26.0 + 30.0 * hover) as u8));
        match c.art {
            Art::Liked => kit::liked_tile(ui, art, rad),
            _ if !c.covers.is_empty() && c.image.is_none() => self.mosaic(ui, &c.covers, art, rad, Icon::Playlist),
            Art::Icon(ic) => kit::icon_tile(ui, art, ic, rad),
            _ => self.image(ui, c.image.as_deref(), art, rad, ds::well()),
        }
        let ty = art.bottom() + 12.0;
        let tw = rect.width();
        let mut tx = rect.left();
        if c.playing {
            icons::paint_at(ui.painter(), pos2(tx + 8.0, ty + 10.0), 15.0, Icon::Volume, ds::green());
            tx += 22.0;
        }
        kit::text(ui, pos2(tx, ty), Align2::LEFT_TOP, &c.title, crate::fonts::bold(16.0), ds::text(), tw - (tx - rect.left()));
        let mut route = None;
        if c.artists.is_empty() {
            kit::text(ui, pos2(rect.left(), ty + 24.0), Align2::LEFT_TOP, &c.subtitle, crate::fonts::regular(14.5), ds::text2(), tw);
        } else {
            let mut x = rect.left();
            for (i, (name, key)) in c.artists.iter().enumerate() {
                if i > 0 {
                    x += kit::text(ui, pos2(x, ty + 24.0), Align2::LEFT_TOP, ", ", crate::fonts::regular(14.5), ds::text2(), 20.0);
                }
                let (lw, cl) = button::link(ui, pos2(x, ty + 24.0), Align2::LEFT_TOP, ("chill-kart-bag", id, i), name, crate::fonts::regular(14.5), ds::text2(), (rect.right() - x).max(30.0));
                if cl {
                    route = Some(key.clone());
                }
                x += lw;
            }
            if !c.after.is_empty() {
                kit::text(ui, pos2(x, ty + 24.0), Align2::LEFT_TOP, &c.after, crate::fonts::regular(14.5), ds::text2(), (rect.right() - x).max(20.0));
            }
        }
        if let Some(k) = route {
            self.go(crate::ui::Route::Artist(k));
        }
        let fab_c = pos2(art.right() - 30.0, art.bottom() - 30.0);
        let appear = if c.playing { 1.0 } else { hover };
        let play = button::play_fab_in(ui, fab_c, 46.0, ("chill-kart-oynat", id), c.playing, if c.playing { t!("sayfalar.duraklat") } else { t!("sayfalar.cal") }, appear).clicked();
        let open = !play && resp.clicked();
        CardOut { open, play, resp: resp.on_hover_cursor(egui::CursorIcon::PointingHand) }
    }

    /// Yatay kart şeridi (kenarları kartın rengine solar).
    pub(crate) fn chill_card_row(&mut self, ui: &mut egui::Ui, salt: &str, cards: &[Card], art: f32) -> Option<(usize, CardOut)> {
        let w = ui.available_width();
        let gap = ds::S6;
        let row = kit::space(ui, vec2(w, art + CARD_TEXT + 12.0));
        let mut out = None;
        kit::hscroll(ui, row.expand2(vec2(0.0, 6.0)), (salt, "chill-serit"), |ui| {
            ui.add_space(8.0);
            for (i, c) in cards.iter().enumerate() {
                let (r, _) = ui.allocate_exact_size(vec2(art, art + CARD_TEXT + 12.0), Sense::hover());
                let r = Rect::from_min_size(r.min + vec2(0.0, 6.0), vec2(art, art + CARD_TEXT));
                let o = self.chill_card(ui, r, (salt, i), c);
                if o.open || o.play || o.resp.secondary_clicked() || o.resp.context_menu_opened() {
                    out = Some((i, o));
                } else if out.is_none() && o.resp.hovered() {
                    out = Some((i, o));
                }
                ui.add_space(gap);
            }
        });
        out
    }

    /// Kart ızgarası (sütun sayısı genişliğe göre).
    pub(crate) fn chill_card_grid(&mut self, ui: &mut egui::Ui, salt: &str, cards: &[Card], min_art: f32) -> Option<(usize, CardOut)> {
        let w = ui.available_width();
        let gap = ds::S6;
        let cols = ((w + gap) / (min_art + gap)).floor().max(1.0) as usize;
        let art = (w - gap * (cols - 1) as f32) / cols as f32;
        let mut out = None;
        for (ri, chunk) in cards.chunks(cols).enumerate() {
            let row = kit::space(ui, vec2(w, art + CARD_TEXT));
            for (ci, c) in chunk.iter().enumerate() {
                let i = ri * cols + ci;
                let r = Rect::from_min_size(pos2(row.left() + ci as f32 * (art + gap), row.top()), vec2(art, art + CARD_TEXT));
                let o = self.chill_card(ui, r, (salt, i), c);
                if o.open || o.play || o.resp.hovered() || o.resp.context_menu_opened() {
                    out = Some((i, o));
                }
            }
            ui.add_space(gap);
        }
        out
    }
}

/// Sayfa başlığı afişinin yüksekliği (kütüphane, keşif sayfaları).
pub(crate) const HEAD_H: f32 = 176.0;

/// Gri hap sekmeler (üst çubuktaki sekmelerle aynı dil). `at` sol üst; dönen: seçilen ve
/// sekmelerin sağ kenarı.
pub(crate) fn pills(ui: &egui::Ui, at: egui::Pos2, salt: &str, labels: &[&str], cur: usize) -> (Option<usize>, f32) {
    let mut x = at.x;
    let mut pick = None;
    for (i, name) in labels.iter().enumerate() {
        let g = kit::galley(ui, name, ds::title(), ds::text(), 260.0);
        let r = Rect::from_min_size(pos2(x, at.y), vec2(g.size().x + 32.0, 38.0));
        let resp = kit::click(ui, r, ("chill-hap", salt, i), name);
        let on = i == cur;
        let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
        if on || hover > 0.0 {
            ui.painter().rect_filled(r, ds::r_m(), if on { ds::active() } else { kit::with_alpha(ds::active(), (160.0 * hover) as u8) });
        }
        ui.painter().galley_with_override_text_color(pos2(r.left() + 16.0, r.center().y - g.size().y / 2.0), g, if on { ds::text() } else { ds::text2() });
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            pick = Some(i);
        }
        x = r.right() + ds::S1;
    }
    (pick, x)
}

/// Çerçeveli düğme (beyaz zemin, ince kenar): "Yeni liste", sıralama.
pub(crate) fn soft_button(ui: &egui::Ui, anchor: egui::Pos2, align: Align2, salt: impl egui::AsIdSalt, text: &str, icon: Option<Icon>) -> (Rect, egui::Response) {
    let g = kit::galley(ui, text, ds::title_bold(), ds::text(), 260.0);
    let w = g.size().x + 32.0 + if icon.is_some() { 24.0 } else { 0.0 };
    let r = align.anchor_size(anchor, vec2(w, 38.0));
    let resp = kit::click(ui, r, ("chill-dugme", salt), text);
    let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
    ui.painter().rect_filled(r, 19.0, ds::mix(Color32::from_white_alpha(200), Color32::WHITE, hv));
    ui.painter().rect_stroke(r, 19.0, Stroke::new(1.0, ds::border()), egui::StrokeKind::Inside);
    let mut tx = r.left() + 16.0;
    if let Some(ic) = icon {
        icons::paint_at(ui.painter(), pos2(tx + 8.0, r.center().y), 17.0, ic, ds::text());
        tx += 24.0;
    }
    ui.painter().galley_with_override_text_color(pos2(tx, r.center().y - g.size().y / 2.0), g, ds::text());
    (r, resp.on_hover_cursor(egui::CursorIcon::PointingHand))
}

impl App {
    /// Sayfa başlığı afişi: kartın üstünde degrade bant, solda dev başlık ve alt satır, sağda
    /// kapak kolajı (üst üste binen, sağa doğru büyüyen kareler). Dönen: afişin altı.
    pub(crate) fn chill_head(&mut self, ui: &mut egui::Ui, card: Rect, title: &str, meta: &str, covers: &[Option<String>]) -> f32 {
        use super::cover_fx::{blob, crossfade, ease_out, grid, pastel, smooth};
        let r = Rect::from_min_size(card.min, vec2(card.width(), HEAD_H));
        let radius = super::prefs::card_r();
        let full = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() + radius + 2.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
        child.set_clip_rect(r.intersect(ui.clip_rect()));
        let ctx = ui.ctx().clone();
        let since = (ui.input(|i| i.time) - self.route_changed_at) as f32;
        let reduced = ds::reduced(&ctx);
        let enter = if reduced { 1.0 } else { ease_out(since / 0.4) };
        if since < 0.9 && !reduced {
            crate::ui::ds::tick(&ctx);
        }
        // Zemin afişle aynı dilde: ilk kapağın renginden pus, üstünde kapağın bulanığı.
        let first = covers.iter().flatten().next().map(String::as_str);
        let found = first.and_then(crate::ui::images::cover_color).map(ds::ambient).unwrap_or(Color32::from_rgb(196, 140, 176));
        let tint = super::cover_fx::anim_color(&ctx, egui::Id::NULL.with("chill-bas-renk"), found, 0.5);
        let haze = ds::mix(pastel(tint, 0.55, 0.78), haze_hue(), 0.42);
        kit::round_gradient(&child, full, radius, ds::mix(haze, Color32::WHITE, 0.08), ds::mix(tint, Color32::from_rgb(200, 190, 210), 0.5), false);
        let (cur, prev, k) = crossfade(&ctx, egui::Id::NULL.with("chill-bas-gecis"), first, 0.45);
        let blurred = super::prefs::get().banner != super::prefs::Banner::Color;
        if blurred && let Some(p) = &prev {
            self.backdrop(&child, Some(p), full, radius, None);
        }
        if blurred && cur.is_some() {
            let mut layer = child.new_child(egui::UiBuilder::new().max_rect(full));
            layer.set_opacity(k);
            layer.set_clip_rect(child.clip_rect());
            self.backdrop(&layer, cur.as_deref(), full, radius, None);
        }
        let painter = child.painter().clone();
        let col = |q: egui::Pos2| {
            let u = ((q.x - r.left()) / (r.width() * 0.62)).clamp(0.0, 1.0);
            kit::with_alpha(haze, (175.0 * (1.0 - smooth(u))) as u8)
        };
        painter.add(egui::Shape::mesh(grid(full, radius, 12, 3, &col, None)));
        // Kolaj: sağdan sola küçülen, sırayla yükselerek gelen kapaklar.
        let n = covers.iter().filter(|c| c.is_some()).take(5).count();
        let mut x = r.right() - 40.0;
        for (k, u) in covers.iter().flatten().take(5).enumerate() {
            let s = 132.0 - k as f32 * 14.0;
            let e = if reduced { 1.0 } else { ease_out((since - 0.06 * k as f32) / 0.42) };
            let cr = Rect::from_min_size(pos2(x - s, r.center().y - s / 2.0 + if k % 2 == 0 { 6.0 } else { -6.0 } + 14.0 * (1.0 - e)), Vec2::splat(s));
            let mut layer = child.new_child(egui::UiBuilder::new().max_rect(cr));
            layer.set_opacity(e * (1.0 - k as f32 / (n as f32 + 1.5)));
            kit::shadow(&layer, cr, 14.0, 22, [0, 10], Color32::from_black_alpha(70));
            self.image(&layer, Some(u), cr, 14.0, ds::well());
            x = cr.left() + s * 0.42;
        }
        let tx = r.left() + 32.0;
        let g = kit::galley(&child, title, crate::fonts::bold(52.0), Color32::WHITE, r.width() * 0.6);
        let ty = r.center().y - g.size().y / 2.0 - 12.0 + (1.0 - enter) * 8.0;
        blob(&painter, pos2(tx + g.size().x * 0.5, ty + g.size().y * 0.55), vec2(g.size().x * 0.62 + 40.0, g.size().y + 10.0), kit::with_alpha(ds::mix(haze, pool_hue(), 0.35), 50));
        child.painter().galley_with_override_text_color(pos2(tx - 2.0, ty + 2.0), g.clone(), Color32::from_black_alpha((50.0 * enter) as u8));
        child.painter().galley_with_override_text_color(pos2(tx - 2.0, ty), g.clone(), Color32::WHITE.gamma_multiply(enter));
        kit::text(&child, pos2(tx, ty + g.size().y + 8.0), Align2::LEFT_TOP, meta, crate::fonts::regular(16.0), Color32::from_white_alpha((235.0 * ease_out((since - 0.08) / 0.34).max(if reduced { 1.0 } else { 0.0 })) as u8), r.width() * 0.6);
        r.bottom()
    }

    /// Afişin altındaki kayan gövde (32 pt yan boşluk).
    pub(crate) fn chill_body(&mut self, ui: &mut egui::Ui, card: Rect, top: f32, salt: &str, add: impl FnOnce(&mut Self, &mut egui::Ui, Rect)) {
        let body = Rect::from_min_max(pos2(card.left(), top), card.max);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("chill-govde", salt)).max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(body.intersect(ui.clip_rect()));
        crate::ui::pages::dev_scroll(egui::ScrollArea::vertical()).id_salt(("chill-govde-kay", salt)).auto_shrink(false).show_viewport(&mut child, |ui, vp| {
            crate::ui::pages::note_scroll(ui.ctx(), vp.top());
            egui::Frame::NONE.inner_margin(egui::Margin { left: 32, right: 32, top: 20, bottom: 0 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(self, ui, vp);
                ui.add_space(ds::S8);
            });
        });
    }
}

/// Afişin üstünde buzlu beyaz hap düğme (beyaz yazı).
pub(crate) fn glass_button(ui: &egui::Ui, anchor: egui::Pos2, align: Align2, salt: impl egui::AsIdSalt, text: &str, icon: Option<Icon>) -> (Rect, egui::Response) {
    let g = kit::galley(ui, text, ds::title_bold(), Color32::WHITE, 260.0);
    let w = g.size().x + 34.0 + if icon.is_some() { 24.0 } else { 0.0 };
    let r = align.anchor_size(anchor, vec2(w, 40.0));
    let resp = kit::click(ui, r, ("chill-cam-dugme", salt), text);
    let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
    ui.painter().rect_filled(r, 20.0, Color32::from_white_alpha((52.0 + 40.0 * hv) as u8));
    ui.painter().rect_stroke(r, 20.0, Stroke::new(1.0, Color32::from_white_alpha(150)), egui::StrokeKind::Inside);
    let mut tx = r.left() + 17.0;
    if let Some(ic) = icon {
        icons::paint_at(ui.painter(), pos2(tx + 8.0, r.center().y), 17.0, ic, Color32::WHITE);
        tx += 24.0;
    }
    ui.painter().galley_with_override_text_color(pos2(tx, r.center().y - g.size().y / 2.0), g, Color32::WHITE);
    (r, resp.on_hover_cursor(egui::CursorIcon::PointingHand))
}
