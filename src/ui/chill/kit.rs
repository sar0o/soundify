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

/// Afişin yüksekliği: kartın yaklaşık üçte biri (referansta 1123×265).
pub(crate) fn banner_h(card: Rect) -> f32 {
    (card.width() * 0.235).clamp(210.0, 290.0).min(card.height() * 0.42)
}

/// Işıltı halkalı büyük oynat düğmesi (mor → mavi degrade; çalarken halka nefes alır).
pub(crate) fn glow_play(ui: &egui::Ui, c: egui::Pos2, d: f32, id: impl egui::AsIdSalt + Copy, playing: bool, enter: f32) -> egui::Response {
    let t = ui.input(|i| i.time) as f32;
    let pulse = if playing && !ds::reduced(ui.ctx()) {
        crate::ui::ds::tick_hz(ui.ctx(), 30.0);
        (t * 2.0).sin() * 0.5 + 0.5
    } else {
        0.0
    };
    let halo = ds::mix(ds::green(), Color32::WHITE, 0.45);
    ui.painter().circle_filled(c, d / 2.0 + 28.0 + 4.0 * pulse, kit::with_alpha(halo, (46.0 * enter) as u8));
    ui.painter().circle_filled(c, d / 2.0 + 14.0, kit::with_alpha(halo, (70.0 * enter) as u8));
    button::play_fab(ui, c, d, id, playing, if playing { t!("sayfalar.duraklat") } else { t!("sayfalar.cal") })
}

/// Beyaz simge düğmesi (afişin alt satırı).
fn banner_icon(ui: &egui::Ui, c: egui::Pos2, icon: Icon, name: &str, id: impl egui::AsIdSalt, on: bool) -> egui::Response {
    IconButton::new(icon, name).tip(name).fg(if on { ds::mix(ds::green(), Color32::WHITE, 0.55) } else { Color32::WHITE }).glyph(22.0).id(id).show(ui, Rect::from_center_size(c, Vec2::splat(36.0)))
}

impl App {
    pub(crate) fn chill_banner(&mut self, ui: &mut egui::Ui, r: Rect, h: Hero, side_cover: bool) -> HeroOut {
        self.chill_banner_in(ui, r, h, side_cover, false)
    }

    /// Kenardan kenara afiş (referanstaki "Chill Vibes" başlığı): kapak bütün genişliğe yayılır,
    /// üstünde dev beyaz başlık ve "Tür • 67 şarkı • 2 sa 31 dk", altta ⋯ / iğne / karıştır /
    /// kaydet / takip / radyo / kapak değiştir; sağda ışıltılı oynat. `r` kartın üst bandı: üst
    /// köşeler kartla birlikte yuvarlak, alt kenar düz (tablo hemen altında başlar).
    /// `tools`: alt satırın sağında süzgeç ve sıralama için yer.
    /// `side_cover`: albüm gibi kapağın kendisi solda kare olarak durur, zemin kapağın bulanığı.
    /// `inset`: kartın içinde (iç boşluklu sayfalarda) dört köşesi yuvarlak; değilse kartın üst
    /// bandı (alt kenar düz).
    pub(crate) fn chill_banner_in(&mut self, ui: &mut egui::Ui, r: Rect, h: Hero, side_cover: bool, inset: bool) -> HeroOut {
        let radius = ds::r_xl();
        let t_now = ui.input(|i| i.time);
        let enter = if ds::reduced(ui.ctx()) { 1.0 } else { (((t_now - self.route_changed_at) / 0.32) as f32).clamp(0.0, 1.0) };
        if enter < 1.0 {
            crate::ui::ds::tick(ui.ctx());
        }
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("chill-afis", h.salt)).max_rect(r));
        child.set_clip_rect(r.intersect(ui.clip_rect()));
        // Alt köşeler kırpılsın diye görseller kartın altına taşan dikdörtgene çizilir.
        let full = if inset { r } else { Rect::from_min_max(r.min, pos2(r.right(), r.bottom() + radius + 2.0)) };
        let found = h.color.or_else(|| cover_url(&h.cover).and_then(crate::ui::images::cover_color)).map(ds::ambient).unwrap_or_else(|| ds::mix(ds::green(), ds::accent2(), 0.5));
        kit::round_gradient(&child, full, radius, ds::mix(found, Color32::from_rgb(236, 150, 190), 0.35), ds::mix(found, ds::accent2(), 0.3), false);
        match &h.cover {
            Cover::Image(Some(u)) | Cover::Round(Some(u)) if side_cover => {
                self.backdrop(&child, Some(u), full, radius, None);
            }
            Cover::Image(Some(u)) | Cover::Round(Some(u)) => {
                if let Some(b) = h.banner {
                    self.image_at(&child, Some(b), full, radius, Color32::TRANSPARENT, vec2(0.6, 0.3));
                } else {
                    self.backdrop(&child, Some(u), full, radius, None);
                    self.image_at(&child, Some(u), full, radius, Color32::TRANSPARENT, vec2(0.5, 0.32));
                }
            }
            Cover::Mosaic(covers, _) if !covers.is_empty() => {
                self.backdrop(&child, Some(covers[0].as_str()), full, radius, None);
            }
            Cover::Liked => kit::round_gradient(&child, full, radius, Color32::from_rgb(150, 110, 240), Color32::from_rgb(236, 150, 200), false),
            _ => {
                if let Some(b) = h.banner {
                    self.image_at(&child, Some(b), full, radius, Color32::TRANSPARENT, vec2(0.6, 0.3));
                }
            }
        }
        // Pembe pus (referanstaki gibi yazının arkası açık-pembe, sağa doğru görsel açılır) ve
        // altta simgeler okunsun diye hafif koyuluk.
        let haze = ds::mix(found, Color32::from_rgb(232, 150, 196), 0.6);
        kit::round_gradient(&child, full, radius, kit::with_alpha(haze, 170), kit::with_alpha(haze, 30), false);
        kit::round_gradient(&child, full, radius, Color32::from_black_alpha(10), Color32::from_black_alpha(70), true);
        let pad = 32.0;
        let fade = |c: Color32| c.gamma_multiply(enter);
        // Kare kapak (albüm, sanatçı): solda, gölgeli; yazılar sağında başlar.
        let mut left = r.left() + pad;
        if side_cover {
            let cs = r.height() - 2.0 * pad;
            let cr = Rect::from_min_size(pos2(left, r.top() + pad), Vec2::splat(cs));
            let round = matches!(h.cover, Cover::Round(_));
            let rad = if round { cs / 2.0 } else { 14.0 };
            kit::shadow(&child, cr, rad, 30, [0, 12], Color32::from_black_alpha((90.0 * enter) as u8));
            match &h.cover {
                Cover::Image(u) | Cover::Round(u) => self.image(&child, *u, cr, rad, ds::well()),
                Cover::Mosaic(c, ic) => self.mosaic(&child, c, cr, rad, *ic),
                Cover::Liked => kit::liked_tile(&child, cr, rad),
                Cover::Icon(ic) => kit::icon_tile(&child, cr, *ic, rad),
            }
            left = cr.right() + 28.0;
        }
        // ---- başlık ----
        let play_d = 76.0;
        let tw = (r.right() - left - pad - play_d - 90.0).max(120.0);
        let mut g = None;
        for px in [76.0, 64.0, 54.0, 46.0, 38.0, 30.0] {
            let cand = kit::galley_wrapped(&child, h.title, crate::fonts::bold(px), Color32::WHITE, tw, 1);
            if !cand.elided {
                g = Some(cand);
                break;
            }
        }
        let g = g.unwrap_or_else(|| kit::galley_wrapped(&child, h.title, crate::fonts::bold(30.0), Color32::WHITE, tw, 1));
        let ty = r.top() + pad + (1.0 - enter) * 4.0;
        child.painter().galley_with_override_text_color(pos2(left - 3.0, ty + 2.0), g.clone(), Color32::from_black_alpha((60.0 * enter) as u8));
        child.painter().galley_with_override_text_color(pos2(left - 3.0, ty), g.clone(), fade(Color32::WHITE));
        // ---- bilgi satırı: tür • bağlantılar • haplar ----
        let my = ty + g.size().y + 12.0;
        let meta_font = crate::fonts::regular(16.0);
        let meta_col = fade(Color32::from_white_alpha(232));
        let mut x = left;
        let right = left + tw;
        let mut route = None;
        let dot = |ui: &egui::Ui, x: &mut f32| {
            *x += kit::text(ui, pos2(*x, my), Align2::LEFT_CENTER, "  •  ", meta_font.clone(), meta_col, 40.0);
        };
        if h.verified {
            icons::paint_at(child.painter(), pos2(x + 9.0, my), 18.0, Icon::Verified, Color32::WHITE);
            x += 24.0;
        }
        x += kit::text(&child, pos2(x, my), Align2::LEFT_CENTER, h.kind, meta_font.clone(), meta_col, right - x);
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
        for (_, text) in &h.chips {
            let tg = kit::galley(&child, text, meta_font.clone(), meta_col, 300.0);
            if x + tg.size().x + 30.0 > right {
                break;
            }
            dot(&child, &mut x);
            x += kit::text(&child, pos2(x, my), Align2::LEFT_CENTER, text, meta_font.clone(), meta_col, right - x);
        }
        if !h.desc.is_empty() && my + 40.0 < r.bottom() - 64.0 {
            kit::text(&child, pos2(left, my + 26.0), Align2::LEFT_CENTER, h.desc, crate::fonts::regular(14.5), fade(Color32::from_white_alpha(200)), tw);
        }
        // ---- alt satır: ⋯, iğne, karıştır, kaydet, hap, radyo, kapak ----
        let by = r.bottom() - pad - 6.0;
        let mut bx = left + 8.0;
        let mut out = HeroOut { play: false, shuffle: false, save: false, pill: false, radio: false, route, menu: child.interact(Rect::NOTHING, child.make_persistent_id(("chill-afis-bos", h.salt)), Sense::hover()), tools: None, cover_edit: false, pin: false };
        out.menu = banner_icon(&child, pos2(bx, by), Icon::Dots, t!("sahne.diger"), ("chill-afis-menu", h.salt), false);
        bx += 46.0;
        if let Some(p) = h.pinned {
            out.pin = banner_icon(&child, pos2(bx, by), Icon::PushPin, if p { t!("menu.sabitleme_kaldir") } else { t!("menu.sabitle") }, ("chill-afis-igne", h.salt), p).clicked();
            bx += 44.0;
        }
        if h.playable {
            out.shuffle = banner_icon(&child, pos2(bx, by), Icon::Shuffle, t!("sahne.karistir"), ("chill-afis-karistir", h.salt), false).clicked();
            bx += 44.0;
        }
        if let Some(s) = h.saved {
            let hr = Rect::from_center_size(pos2(bx, by), Vec2::splat(28.0));
            let _white = ds::dark_scope();
            out.save = button::heart(&child, hr, ("chill-afis-kaydet", h.salt), s).clicked();
            bx += 44.0;
        }
        if h.radio {
            out.radio = banner_icon(&child, pos2(bx, by), Icon::Radio, t!("sahne.radyo_ipucu"), ("chill-afis-radyo", h.salt), false).clicked();
            bx += 44.0;
        }
        if h.cover_edit {
            out.cover_edit = banner_icon(&child, pos2(bx, by), Icon::Edit, t!("sahne.kapak_degistir"), ("chill-afis-kapak", h.salt), false).clicked();
            bx += 44.0;
        }
        if let Some((text, icon, tip)) = h.pill {
            // Buzlu beyaz hap ("Takip et").
            let g = kit::galley(&child, text, ds::title_bold(), Color32::WHITE, 220.0);
            let pr = Rect::from_min_size(pos2(bx - 8.0, by - 17.0), vec2(g.size().x + 46.0, 34.0));
            let resp = kit::click(&child, pr, ("chill-afis-hap", h.salt), text).on_hover_text(tip);
            let hv = ds::anim(child.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            child.painter().rect_filled(pr, 17.0, Color32::from_white_alpha((46.0 + 40.0 * hv) as u8));
            child.painter().rect_stroke(pr, 17.0, Stroke::new(1.0, Color32::from_white_alpha(150)), egui::StrokeKind::Inside);
            icons::paint_at(child.painter(), pos2(pr.left() + 18.0, by), 16.0, icon, Color32::WHITE);
            child.painter().galley_with_override_text_color(pos2(pr.left() + 32.0, by - g.size().y / 2.0), g, Color32::WHITE);
            out.pill = resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
            bx = pr.right() + ds::S4;
        }
        // ---- oynat ----
        let pc = pos2(r.right() - pad - play_d / 2.0 - 50.0, r.center().y + 4.0);
        if h.playable {
            out.play = glow_play(&child, pc, play_d, ("chill-afis-oynat", h.salt), h.playing, enter).clicked();
        }
        if h.tools {
            let tl = bx + ds::S3;
            let tr = pc.x - play_d / 2.0 - 46.0;
            if tr - tl > 120.0 {
                out.tools = Some(Rect::from_min_max(pos2(tl, by - 20.0), pos2(tr, by + 20.0)));
            }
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
    }
}

/// Chill bölüm başlığı: koyu kalın başlık, sağda "Tümünü göster". Dönen: sağdaki bağlantıya basıldı.
pub(crate) fn section(ui: &mut egui::Ui, id: impl egui::AsIdSalt, title: &str, more: Option<&str>) -> bool {
    let w = ui.available_width();
    ui.add_space(ds::S5);
    let r = kit::space(ui, vec2(w, 34.0));
    kit::text(ui, r.left_center(), Align2::LEFT_CENTER, title, crate::fonts::bold(22.0), ds::text(), w - 160.0);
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
        let r = Rect::from_min_size(card.min, vec2(card.width(), HEAD_H));
        let radius = ds::r_xl();
        let full = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() + radius + 2.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
        child.set_clip_rect(r.intersect(ui.clip_rect()));
        let t_now = ui.input(|i| i.time);
        let enter = if ds::reduced(ui.ctx()) { 1.0 } else { (((t_now - self.route_changed_at) / 0.4) as f32).clamp(0.0, 1.0) };
        if enter < 1.0 {
            crate::ui::ds::tick(ui.ctx());
        }
        kit::round_gradient(&child, full, radius, ds::mix(ds::green(), Color32::from_rgb(240, 150, 196), 0.45), ds::mix(ds::accent2(), Color32::WHITE, 0.15), false);
        // Kolaj: sağdan sola küçülen kareler, hafif saydam (yazıyla yarışmasın).
        let n = covers.iter().filter(|c| c.is_some()).take(5).count();
        let mut x = r.right() - 36.0;
        for (k, u) in covers.iter().flatten().take(5).enumerate() {
            let s = 128.0 - k as f32 * 14.0;
            let cr = Rect::from_min_size(pos2(x - s, r.center().y - s / 2.0 + if k % 2 == 0 { 6.0 } else { -6.0 }), Vec2::splat(s));
            let mut layer = child.new_child(egui::UiBuilder::new().max_rect(cr));
            layer.set_opacity(enter * (1.0 - k as f32 / (n as f32 + 1.5)));
            kit::shadow(&layer, cr, 14.0, 20, [0, 8], Color32::from_black_alpha(50));
            self.image(&layer, Some(u), cr, 14.0, ds::well());
            x = cr.left() + s * 0.42;
        }
        kit::round_gradient(&child, full, radius, kit::with_alpha(ds::mix(ds::green(), Color32::from_rgb(236, 150, 196), 0.5), 120), Color32::TRANSPARENT, false);
        let tx = r.left() + 32.0;
        let g = kit::galley(&child, title, crate::fonts::bold(46.0), Color32::WHITE, r.width() * 0.6);
        let ty = r.center().y - g.size().y / 2.0 - 12.0 + (1.0 - enter) * 4.0;
        child.painter().galley_with_override_text_color(pos2(tx - 2.0, ty + 2.0), g.clone(), Color32::from_black_alpha(40));
        child.painter().galley_with_override_text_color(pos2(tx - 2.0, ty), g.clone(), Color32::WHITE.gamma_multiply(enter));
        kit::text(&child, pos2(tx, ty + g.size().y + 8.0), Align2::LEFT_TOP, meta, crate::fonts::regular(16.0), Color32::from_white_alpha((230.0 * enter) as u8), r.width() * 0.6);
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
