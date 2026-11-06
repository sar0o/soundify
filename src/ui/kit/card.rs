//! Kartlar: büyük "Senin için" kartı, kare kapak kartı (playlist, albüm), yuvarlak sanatçı
//! kartı. Hepsi aynı kurallar: üzerine gelince zemin açılır ve yeşil oynat düğmesi belirir;
//! karta tıklamak açar, düğmeye tıklamak çalar (çalıyorsa duraklatır).

use eframe::egui::{self, Align2, Color32, FontId, Rect, Response, Vec2, pos2, vec2};

use super::{button, focus_ring, galley, hscroll, icon_tile, liked_tile, shadow, space, text, text_wrapped, with_alpha};
use crate::{
    icons::Icon,
    model::Source,
    ui::{App, ds},
};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Art {
    Square,
    Round,
    /// Beğenilen şarkılar kapağı.
    Liked,
    /// Görsel yok: degrade üstünde ikon.
    Icon(Icon),
}

#[derive(Clone)]
pub(crate) struct Card {
    pub title: String,
    pub subtitle: String,
    pub image: Option<String>,
    /// Yerel playlist'lerde 2×2 mozaik.
    pub covers: Vec<String>,
    pub art: Art,
    /// Küçük kaynak rozeti (kapak köşesinde).
    pub source: Option<Source>,
    /// Bu kartın bağlamı şu an çalıyor.
    pub playing: bool,
    /// Kütüphanede sabitlenmiş (alt satırın başında yeşil iğne).
    pub pinned: bool,
    /// Alt satırdaki sanatçılar (ad, sayfa anahtarı): verilirse alt satır tıklanabilir adlar,
    /// ardından `after` ("· 12 parça", " ve dahası").
    pub artists: Vec<(String, String)>,
    pub after: String,
}

impl Card {
    pub fn new(title: impl Into<String>, subtitle: impl Into<String>, image: Option<String>) -> Self {
        Self { title: title.into(), subtitle: subtitle.into(), image, covers: Vec::new(), art: Art::Square, source: None, playing: false, pinned: false, artists: Vec::new(), after: String::new() }
    }

    pub fn art(mut self, a: Art) -> Self {
        self.art = a;
        self
    }

    pub fn covers(mut self, c: Vec<String>) -> Self {
        self.covers = c;
        self
    }

    pub fn source(mut self, s: Source) -> Self {
        self.source = Some(s);
        self
    }

    pub fn playing(mut self, p: bool) -> Self {
        self.playing = p;
        self
    }

    pub fn pinned(mut self, p: bool) -> Self {
        self.pinned = p;
        self
    }

    /// Alt satırı tıklanabilir sanatçı adları yap (adlar yoksa alt satır değişmez).
    pub fn artists(mut self, links: Vec<(String, String)>, after: impl Into<String>) -> Self {
        if !links.is_empty() {
            self.artists = links;
            self.after = after.into();
        }
        self
    }
}

/// Karttan dönen etkileşim.
pub(crate) struct CardOut {
    pub open: bool,
    pub play: bool,
    pub resp: Response,
}

/// Kapağın köşesindeki küçük kaynak rozeti (hangi servisten).
fn source_badge(ui: &egui::Ui, c: egui::Pos2, s: Option<Source>) {
    if let Some(s) = s {
        ui.painter().circle_filled(c, 8.0, Color32::from_black_alpha(150));
        ui.painter().circle_filled(c, 4.0, ds::source(s));
    }
}

/// Kart iç boşluğu ve metin alanı.
const PAD: f32 = 12.0;
const TEXT_H: f32 = 52.0;

/// Kapak boyu verilen kartın toplam boyu.
pub(crate) fn card_size(art: f32) -> Vec2 {
    if ds::phone() {
        return vec2(art, art + PHONE_TEXT_H);
    }
    vec2(art + 2.0 * PAD, art + 2.0 * PAD + TEXT_H)
}

/// Telefonda kartın altındaki iki satır (başlık, alt yazı).
const PHONE_TEXT_H: f32 = 46.0;
/// Telefonda raflardaki kapak boyu.
pub(crate) const PHONE_ART: f32 = 140.0;
/// Telefonda ızgaranın yerini alan liste satırı.
const PHONE_LIST_ROW: f32 = 68.0;

impl App {
    /// Kapak kartı.
    pub(crate) fn card(&mut self, ui: &egui::Ui, rect: Rect, id: impl egui::AsIdSalt + Copy, c: &Card) -> CardOut {
        if ds::phone() {
            return self.phone_card(ui, rect, id, c);
        }
        let resp = super::click(ui, rect, ("kart", id), &c.title);
        let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.has_focus(), ds::FAST);
        ui.painter().rect_filled(rect, ds::R_M, ds::mix(with_alpha(ds::surface(), 0), ds::surface(), 0.6 + 0.4 * hover));
        let size = rect.width() - 2.0 * PAD;
        let img = Rect::from_min_size(rect.min + Vec2::splat(PAD), Vec2::splat(size));
        let radius = if c.art == Art::Round { size / 2.0 } else { ds::R_S };
        if hover > 0.0 && c.art != Art::Round {
            shadow(ui, img, radius, 18, [0, 8], Color32::from_black_alpha((90.0 * hover) as u8));
        }
        match c.art {
            Art::Liked => liked_tile(ui, img, radius),
            Art::Icon(ic) if c.image.is_none() && c.covers.is_empty() => icon_tile(ui, img, ic, radius),
            Art::Icon(ic) if c.image.is_none() => self.mosaic(ui, &c.covers, img, radius, ic),
            _ => self.image(ui, c.image.as_deref(), img, radius, ds::well()),
        }
        source_badge(ui, img.right_top() + vec2(-14.0, 14.0), c.source);
        let align = if c.art == Art::Round { Align2::CENTER_TOP } else { Align2::LEFT_TOP };
        let x = if c.art == Art::Round { rect.center().x } else { img.left() };
        text(ui, pos2(x, img.bottom() + 12.0), align, &c.title, ds::title_bold(), if c.playing { ds::green() } else { ds::text() }, size);
        if c.pinned && c.art != Art::Round {
            crate::icons::paint_at(ui.painter(), pos2(x + 6.0, img.bottom() + 41.0), 13.0, Icon::MapPin, ds::green());
            text(ui, pos2(x + 16.0, img.bottom() + 33.0), align, &c.subtitle, ds::small(), ds::text2(), size - 16.0);
        } else if !c.artists.is_empty() && c.art != Art::Round {
            self.card_artists(ui, pos2(x, img.bottom() + 33.0), id, c, size);
        } else {
            text(ui, pos2(x, img.bottom() + 33.0), align, &c.subtitle, ds::small(), ds::text2(), size);
        }
        focus_ring(ui, &resp, rect, ds::R_M);
        let mut play = false;
        if hover > 0.01 || c.playing {
            let d = (size * 0.26).clamp(40.0, 52.0);
            let k = if c.playing { 1.0 } else { hover };
            let center = img.right_bottom() - vec2(d / 2.0 + 8.0, d / 2.0 + 8.0 - (1.0 - k) * 8.0);
            let name = if c.playing { t!("ortak.duraklat") } else { t!("ortak.cal") };
            play = button::play_fab(ui, center, d, ("kart-oynat", id), c.playing && self.now().playing, name).clicked();
        }
        CardOut { open: resp.clicked() && !play, play, resp }
    }

    /// Kartın alt satırı: tıklanabilir sanatçı adları ve ardından ek (sanatçıya tıklamak
    /// kartı açmaz, sanatçının sayfasına gider).
    fn card_artists(&mut self, ui: &egui::Ui, pos: egui::Pos2, id: impl egui::AsIdSalt + Copy, c: &Card, max_w: f32) {
        let after_w = if c.after.is_empty() { 0.0 } else { galley(ui, &c.after, ds::small(), ds::text2(), max_w).size().x.min(max_w * 0.5) };
        let links: Vec<(&str, &str)> = c.artists.iter().map(|(n, k)| (n.as_str(), k.as_str())).collect();
        let (w, open) = button::name_links(ui, pos, Align2::LEFT_TOP, ("kart-sanatci", id), &links, ds::small(), ds::text2(), max_w - after_w);
        if !c.after.is_empty() {
            text(ui, pos + vec2(w, 0.0), Align2::LEFT_TOP, &c.after, ds::small(), ds::text2(), max_w - w);
        }
        if let Some(key) = open {
            self.go(crate::ui::Route::Artist(key));
        }
    }

    /// Yatay kart şeridi (raflar). Tıklanan kartın indeksi ve eylemi.
    pub(crate) fn card_row(&mut self, ui: &mut egui::Ui, salt: &str, cards: &[Card], art: f32) -> Option<(usize, CardOut)> {
        let art = if ds::phone() { PHONE_ART } else { art };
        let gap = if ds::phone() { ds::S3 } else { ds::S2 };
        let cs = card_size(art);
        let w = ui.available_width();
        let row = space(ui, vec2(w, cs.y));
        let mut out = None;
        hscroll(ui, row, (salt, "serit"), |ui| {
            for (i, c) in cards.iter().enumerate() {
                let (r, _) = ui.allocate_exact_size(cs, egui::Sense::hover());
                ui.add_space(gap);
                let o = self.card(ui, r, (salt, i), c);
                if o.open || o.play || o.resp.secondary_clicked() || o.resp.context_menu_opened() {
                    out = Some((i, o));
                }
            }
        });
        out
    }

    /// Kart ızgarası: sütun sayısı genişliğe göre, kartlar satırı boşluksuz doldurur.
    pub(crate) fn card_grid(&mut self, ui: &mut egui::Ui, salt: &str, cards: &[Card], min_art: f32) -> Option<(usize, CardOut)> {
        if ds::phone() {
            return self.card_list(ui, salt, cards);
        }
        let w = ui.available_width();
        let gap = ds::S4;
        let min_w = card_size(min_art).x;
        let cols = ((w + gap) / (min_w + gap)).floor().max(1.0) as usize;
        let card_w = (w - gap * (cols - 1) as f32) / cols as f32;
        let cs = card_size(card_w - 2.0 * PAD);
        let mut out = None;
        for (ri, row) in cards.chunks(cols).enumerate() {
            let r = space(ui, vec2(w, cs.y));
            for (j, c) in row.iter().enumerate() {
                let i = ri * cols + j;
                let cr = Rect::from_min_size(r.min + vec2(j as f32 * (card_w + gap), 0.0), cs);
                let o = self.card(ui, cr, (salt, i), c);
                if o.open || o.play || o.resp.secondary_clicked() || o.resp.context_menu_opened() {
                    out = Some((i, o));
                }
            }
            ui.add_space(gap);
        }
        out
    }

    /// Referanstaki büyük "Senin için" kartı: kapağın üstünde iki satıra bölünmüş kalın başlık,
    /// altında ad ve açıklama.
    pub(crate) fn hero_card(&mut self, ui: &egui::Ui, rect: Rect, id: impl egui::AsIdSalt + Copy, c: &Card) -> CardOut {
        let resp = super::click(ui, rect, ("buyuk-kart", id), &c.title);
        let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.has_focus(), ds::FAST);
        ui.painter().rect_filled(rect, ds::R_XL, ds::mix(ds::surface(), ds::hover(), hover));
        let size = rect.width() - 16.0;
        let cover = Rect::from_min_size(rect.min + Vec2::splat(8.0), Vec2::splat(size));
        match c.art {
            Art::Liked => liked_tile(ui, cover, ds::R_L),
            Art::Icon(ic) if c.image.is_none() => self.mosaic(ui, &c.covers, cover, ds::R_L, ic),
            _ => self.image(ui, c.image.as_deref(), cover, ds::R_L, ds::well()),
        }
        // Servis kapakları sol üstte kendi logosunu taşıyor: rozet sağ üstte.
        source_badge(ui, cover.right_top() + vec2(-22.0, 22.0), c.source);
        // Kapak görseli kendi yazısını taşıyor (servis kapakları); büyük başlık yalnız görselsiz
        // kapakta (beğeniler, mozaik), okunsun diye alt yarı karartılarak.
        if c.image.is_none() {
            let shade = Rect::from_min_max(pos2(cover.left(), cover.center().y - 20.0), cover.max);
            super::round_gradient(ui, shade, egui::CornerRadius { nw: 0, ne: 0, sw: ds::R_L as u8, se: ds::R_L as u8 }, Color32::TRANSPARENT, Color32::from_black_alpha(150), true);
            let big = crate::fonts::bold((size * 0.095).clamp(24.0, 34.0));
            let tw = size - 48.0;
            let lines = galley(ui, &c.title, big.clone(), Color32::WHITE, f32::INFINITY);
            let rows = if lines.size().x > tw { 2.0 } else { 1.0 };
            let th = big.size * 1.2 * rows;
            text_wrapped(ui, pos2(cover.left() + 24.0, cover.bottom() - 24.0 - th), &c.title, big, Color32::WHITE, tw, 2);
        }
        text(ui, pos2(rect.left() + 22.0, cover.bottom() + 16.0), Align2::LEFT_TOP, &c.title, ds::title(), ds::text(), rect.width() - 40.0);
        if c.artists.is_empty() {
            text(ui, pos2(rect.left() + 22.0, cover.bottom() + 38.0), Align2::LEFT_TOP, &c.subtitle, ds::small(), ds::text2(), rect.width() - 40.0);
        } else {
            self.card_artists(ui, pos2(rect.left() + 22.0, cover.bottom() + 38.0), id, c, rect.width() - 40.0);
        }
        focus_ring(ui, &resp, rect, ds::R_XL);
        let mut play = false;
        if hover > 0.01 || c.playing {
            let d = 52.0;
            let center = cover.right_bottom() - vec2(d / 2.0 + 16.0, d / 2.0 + 16.0);
            play = button::play_fab(ui, center, d, ("buyuk-oynat", id), c.playing && self.now().playing, if c.playing { t!("ortak.duraklat") } else { t!("ortak.cal") }).clicked();
        }
        CardOut { open: resp.clicked() && !play, play, resp }
    }

    /// Telefon kartı: zeminsiz; kapak ve altında iki satır (Spotify'ın telefon rafları gibi).
    /// Dokununca açılır; çalan bağlamın başlığı yeşil.
    fn phone_card(&mut self, ui: &egui::Ui, rect: Rect, id: impl egui::AsIdSalt + Copy, c: &Card) -> CardOut {
        let resp = super::click(ui, rect, ("kart", id), &c.title);
        let press = ds::anim(ui.ctx(), resp.id.with("bas"), resp.is_pointer_button_down_on(), ds::FAST);
        let size = rect.width();
        let img = Rect::from_center_size(pos2(rect.center().x, rect.top() + size / 2.0), Vec2::splat(size * (1.0 - 0.03 * press)));
        let radius = if c.art == Art::Round { size / 2.0 } else { 6.0 };
        match c.art {
            Art::Liked => liked_tile(ui, img, radius),
            Art::Icon(ic) if c.image.is_none() && c.covers.is_empty() => icon_tile(ui, img, ic, radius),
            Art::Icon(ic) if c.image.is_none() => self.mosaic(ui, &c.covers, img, radius, ic),
            _ => self.image(ui, c.image.as_deref(), img, radius, ds::well()),
        }
        let (align, x) = if c.art == Art::Round { (Align2::CENTER_TOP, rect.center().x) } else { (Align2::LEFT_TOP, rect.left()) };
        let y = rect.top() + size + 8.0;
        text(ui, pos2(x, y), align, &c.title, crate::fonts::bold(13.5), if c.playing { ds::green() } else { ds::text() }, size);
        text(ui, pos2(x, y + 19.0), align, &c.subtitle, FontId::proportional(12.5), ds::text2(), size);
        CardOut { open: resp.clicked(), play: false, resp }
    }

    /// Telefonda ızgaranın yerine liste: solda kapak (sanatçıda yuvarlak), yanında ad ve alt
    /// yazı (kaynak noktasıyla). Dokununca açılır, uzun basınca menü.
    pub(crate) fn card_list(&mut self, ui: &mut egui::Ui, salt: &str, cards: &[Card]) -> Option<(usize, CardOut)> {
        let w = ui.available_width();
        let mut out = None;
        for (i, c) in cards.iter().enumerate() {
            let r = space(ui, vec2(w, PHONE_LIST_ROW));
            let resp = super::click(ui, r, (salt, "satir", i), &c.title);
            let press = ds::anim(ui.ctx(), resp.id.with("bas"), resp.is_pointer_button_down_on(), ds::FAST);
            if press > 0.0 {
                ui.painter().rect_filled(r.expand2(vec2(8.0, 0.0)), 8.0, with_alpha(ds::hover(), (255.0 * press) as u8));
            }
            let s = PHONE_LIST_ROW - 12.0;
            let img = Rect::from_min_size(pos2(r.left(), r.center().y - s / 2.0), Vec2::splat(s));
            let radius = if c.art == Art::Round { s / 2.0 } else { 4.0 };
            match c.art {
                Art::Liked => liked_tile(ui, img, radius),
                Art::Icon(ic) if c.image.is_none() && c.covers.is_empty() => icon_tile(ui, img, ic, radius),
                Art::Icon(ic) if c.image.is_none() => self.mosaic(ui, &c.covers, img, radius, ic),
                _ => self.image(ui, c.image.as_deref(), img, radius, ds::well()),
            }
            let x = img.right() + 12.0;
            let tw = r.right() - x - 8.0;
            text(ui, pos2(x, r.center().y - 1.0), Align2::LEFT_BOTTOM, &c.title, FontId::proportional(16.0), if c.playing { ds::green() } else { ds::text() }, tw);
            let mut sx = x;
            if c.pinned {
                crate::icons::paint_at(ui.painter(), pos2(sx + 6.0, r.center().y + 11.0), 13.0, Icon::MapPin, ds::green());
                sx += 18.0;
            }
            if let Some(src) = c.source {
                ui.painter().circle_filled(pos2(sx + 4.0, r.center().y + 11.0), 3.5, ds::source(src));
                sx += 13.0;
            }
            text(ui, pos2(sx, r.center().y + 3.0), Align2::LEFT_TOP, &c.subtitle, FontId::proportional(13.5), ds::text2(), r.right() - sx - 8.0);
            if c.playing {
                super::track::equalizer(ui, Rect::from_center_size(pos2(r.right() - 10.0, r.center().y), Vec2::splat(14.0)), self.now().playing);
            }
            let o = CardOut { open: resp.clicked(), play: false, resp };
            if o.open || o.resp.secondary_clicked() || o.resp.context_menu_opened() {
                out = Some((i, o));
            }
        }
        out
    }
}
