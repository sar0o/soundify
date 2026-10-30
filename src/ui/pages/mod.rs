//! Sayfalar: içerik alanına çizilir (kabuk `shell`'de). Ortak parçalar burada: sayfa başlığı,
//! liste/albüm/sanatçı başlık bloğu, eylem çubuğu ve süzgeç kutusu.

mod album;
mod artist;
mod browse;
mod home;
mod library;
mod list;
pub(crate) mod now;
mod queue;
mod radio;
pub(crate) mod search;
pub(crate) mod profile;
mod settings;
pub(crate) mod setup;
pub(crate) mod stats;

use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, Sense, Stroke, Vec2, pos2, vec2};

use super::{
    App, ds,
    kit::{self, button, button::IconButton},
};
use crate::icons::{self, Icon};

/// Sahnenin kapağı.
pub(crate) enum Cover<'a> {
    Image(Option<&'a str>),
    /// Yuvarlak portre (sanatçı); yoksa adın baş harfi.
    Round(Option<&'a str>),
    Mosaic(&'a [String], Icon),
    Liked,
    Icon(Icon),
}

impl Cover<'_> {
    /// Bulanık zemin için görsel.
    fn url(&self) -> Option<&str> {
        match self {
            Cover::Image(u) | Cover::Round(u) => *u,
            Cover::Mosaic(c, _) => c.first().map(String::as_str),
            _ => None,
        }
    }
}

/// Liste, albüm ve sanatçı sayfalarının başlık sahnesi: kapağın bulanık renkleriyle dolan
/// yuvarlak kart; solda parıltılı kapak, sağda tür hapı, başlık, açıklama, bağlantılar ve bilgi
/// hapları; altta (kartın içinde) eylemler ve sağda araçlar (süzgeç, sıralama).
pub(crate) struct Hero<'a> {
    pub salt: &'a str,
    /// "Playlist", "Albüm", "Sanatçı"…
    pub kind: &'a str,
    pub source: Option<crate::model::Source>,
    pub title: &'a str,
    pub desc: &'a str,
    pub cover: Cover<'a>,
    /// Geniş görsel (sanatçı bandı): kartın sağ yanını doldurur, sola doğru renge söner.
    pub banner: Option<&'a str>,
    /// Sayfanın kendi rengi (servis veriyorsa); yoksa kapaktan.
    pub color: Option<Color32>,
    pub verified: bool,
    /// Sahip ya da sanatçılar: her biri ayrı bağlantı.
    pub links: Vec<(String, super::Route)>,
    /// Bağlantıların önünde küçük yuvarlak fotoğraf.
    pub avatar: Option<String>,
    /// Bilgi hapları: (simge, metin) — "24 şarkı", "1 sa 3 dk", "2020".
    pub chips: Vec<(Icon, String)>,
    pub playing: bool,
    pub playable: bool,
    /// Kaydet/beğen kalbi (None: yok).
    pub saved: Option<bool>,
    /// Ek hap düğme ("Takip et", "SoundCloud'da aç").
    pub pill: Option<(&'a str, Icon, &'a str)>,
    /// Radyo düğmesi.
    pub radio: bool,
    /// Sağda süzgeç/sıralama alanı istenir.
    pub tools: bool,
}

impl<'a> Hero<'a> {
    pub fn new(salt: &'a str, kind: &'a str, title: &'a str, cover: Cover<'a>) -> Self {
        Self {
            salt,
            kind,
            source: None,
            title,
            desc: "",
            cover,
            banner: None,
            color: None,
            verified: false,
            links: Vec::new(),
            avatar: None,
            chips: Vec::new(),
            playing: false,
            playable: true,
            saved: None,
            pill: None,
            radio: false,
            tools: false,
        }
    }
}

/// Sahneden dönen etkileşimler. `menu` "⋯" düğmesi (çağıran menüsünü bağlar), `tools`
/// süzgeç/sıralamanın çizileceği yer (dar ekranda sahnenin altında ayrı satır).
pub(crate) struct HeroOut {
    pub play: bool,
    pub shuffle: bool,
    pub save: bool,
    pub pill: bool,
    pub radio: bool,
    pub route: Option<super::Route>,
    pub menu: egui::Response,
    pub tools: Option<Rect>,
}

impl App {
    /// Sayfa başlığı (h1) ve isteğe bağlı alt yazı.
    pub(crate) fn page_title(&self, ui: &mut egui::Ui, title: &str, sub: Option<&str>) {
        let w = ui.available_width();
        ui.add_space(ds::S2);
        let r = kit::space(ui, vec2(w, 36.0));
        kit::text(ui, r.left_center(), Align2::LEFT_CENTER, title, ds::h1(), ds::TEXT, w);
        if let Some(s) = sub {
            let r = kit::space(ui, vec2(w, 22.0));
            kit::text(ui, r.left_center(), Align2::LEFT_CENTER, s, ds::body(), ds::TEXT2, w);
        }
        ui.add_space(ds::S3);
    }

    pub(crate) fn hero(&mut self, ui: &mut egui::Ui, h: Hero) -> HeroOut {
        let w = ui.available_width();
        let compact = w < 700.0;
        let pad = if compact { 18.0 } else { 24.0 };
        let size = if compact { 132.0 } else { 196.0 };
        let stage_h = if h.banner.is_some() { (w / 3.4).clamp(size + 2.0 * pad, 340.0) } else { size + 2.0 * pad };
        let r = kit::space(ui, vec2(w, stage_h));
        let t_now = ui.input(|i| i.time);
        let enter = if ds::reduced(ui.ctx()) { 1.0 } else { (((t_now - self.route_changed_at) / 0.45) as f32).clamp(0.0, 1.0) };
        let enter = 1.0 - (1.0 - enter).powi(3);
        if enter < 1.0 {
            ui.ctx().request_repaint();
        }

        // ---- zemin ----
        let found = h.color.or_else(|| h.cover.url().and_then(super::images::cover_color));
        let neutral = Color32::from_rgb(62, 62, 72);
        let tid = ui.make_persistent_id(("sahne-renk", h.salt));
        let tk = ds::anim(ui.ctx(), tid, found.is_some(), ds::MED * 2.0);
        let base = ds::mix(neutral, found.map(ds::ambient).unwrap_or(neutral), tk);
        let dark = ds::mix(base, ds::BG, 0.72);
        ui.painter().rect_filled(r, ds::R_XL, dark);
        match (&h.banner, &h.cover) {
            (Some(b), _) => {
                // Bant sağda; solu sayfa rengine söner (yazılar düz zeminde okunur).
                let x0 = r.left() + r.width() * if compact { 0.0 } else { 0.38 };
                let band = Rect::from_min_max(pos2(x0, r.top()), r.max);
                let rr = ds::R_XL as u8;
                self.image_at(ui, Some(b), band, ds::R_XL, Color32::TRANSPARENT, vec2(0.6, 0.3));
                ui.painter().rect_filled(band, CornerRadius { nw: 0, sw: 0, ne: rr, se: rr }, Color32::from_black_alpha(70));
                // Solu tam renk, sağa doğru açılır: yazılar her zaman düz zeminde.
                let solid = Rect::from_min_max(band.min, pos2(band.left() + band.width() * 0.32, band.bottom()));
                ui.painter().rect_filled(solid, 0.0, dark);
                let fade = Rect::from_min_max(solid.right_top(), pos2(band.left() + band.width() * 0.78, band.bottom()));
                kit::round_gradient(ui, fade, 0.0, dark, kit::with_alpha(dark, 0), false);
                kit::round_gradient(ui, band, CornerRadius { nw: 0, sw: 0, ne: rr, se: rr }, Color32::from_black_alpha(0), Color32::from_black_alpha(110), true);
                if compact {
                    ui.painter().rect_filled(r, ds::R_XL, Color32::from_black_alpha(110));
                }
            }
            (None, Cover::Liked) => kit::round_gradient(ui, r, ds::R_XL, Color32::from_rgb(22, 96, 60), Color32::from_rgb(12, 38, 28), false),
            (None, c) => {
                if self.backdrop(ui, c.url(), r, ds::R_XL, None) {
                    ui.painter().rect_filled(r, ds::R_XL, kit::with_alpha(dark, 150));
                }
                kit::round_gradient(ui, r, ds::R_XL, Color32::from_black_alpha(30), Color32::from_black_alpha(130), false);
            }
        }
        ui.painter().rect_stroke(r, ds::R_XL, Stroke::new(1.0, Color32::from_white_alpha(14)), egui::StrokeKind::Inside);

        // ---- kapak ----
        let round = matches!(h.cover, Cover::Round(_));
        let cs = size * (0.95 + 0.05 * enter);
        let cover = Rect::from_center_size(pos2(r.left() + pad + size / 2.0, r.bottom() - pad - size / 2.0), Vec2::splat(cs));
        let radius = if round { cs / 2.0 } else { ds::R_M };
        {
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("sahne-kapak", h.salt)).max_rect(cover.expand(80.0)));
            child.set_opacity(0.3 + 0.7 * enter);
            kit::glow(&child, cover.shrink(cs * 0.08), radius, kit::with_alpha(base, 120), cs * 0.2);
            kit::shadow(&child, cover, radius, 36, [0, 14], Color32::from_black_alpha(150));
            match &h.cover {
                Cover::Image(u) => self.image(&child, *u, cover, radius, ds::BOX),
                Cover::Round(Some(u)) => self.image(&child, Some(u), cover, radius, ds::BOX),
                Cover::Round(None) => initial_tile(&child, cover, h.title),
                Cover::Mosaic(covers, ic) => self.mosaic(&child, covers, cover, radius, *ic),
                Cover::Liked => kit::liked_tile(&child, cover, radius),
                Cover::Icon(ic) => kit::icon_tile(&child, cover, *ic, radius),
            }
        }

        // ---- metinler ----
        let x = cover.right() + if compact { 18.0 } else { 28.0 };
        // Bant görseli varsa yazılar onun görünen kısmına taşmaz (düz zeminde kalır).
        let right = match (&h.banner, compact) {
            (Some(_), false) => (r.left() + r.width() * 0.38 + (r.width() * 0.62) * 0.62).min(r.right() - pad),
            _ => r.right() - pad,
        };
        let tw = (right - x).max(80.0);
        let fade_in = |c: Color32| c.gamma_multiply(0.25 + 0.75 * enter);
        let dy = (1.0 - enter) * 10.0;
        // Tür hapı (ve servis simgesi, doğrulanmış rozeti).
        let mut y = r.top() + pad + dy;
        let label = h.kind.to_uppercase();
        let lg = kit::galley(ui, &label, ds::label(), ds::TEXT, 220.0);
        let icon_w = if h.source.is_some() { 18.0 } else { 0.0 };
        let chip = Rect::from_min_size(pos2(x, y), vec2(lg.size().x + ds::LABEL_SPACING * label.chars().count() as f32 + 22.0 + icon_w, 24.0));
        ui.painter().rect_filled(chip, 12.0, Color32::from_white_alpha(22));
        let mut cx = chip.left() + 11.0;
        if let Some(s) = h.source {
            let (ic, col) = if s == crate::model::Source::Spotify { (Icon::SpotifyLogo, ds::SPOTIFY) } else { (Icon::SoundCloudLogo, ds::SOUNDCLOUD) };
            icons::paint_at(ui.painter(), pos2(cx + 6.0, chip.center().y), 14.0, ic, fade_in(col));
            cx += icon_w;
        }
        kit::text_spaced(ui, pos2(cx, chip.center().y), Align2::LEFT_CENTER, &label, fade_in(ds::TEXT));
        if h.verified {
            let vx = chip.right() + ds::S2;
            ui.painter().circle_filled(pos2(vx + 10.0, chip.center().y), 7.0, Color32::WHITE);
            icons::paint_at(ui.painter(), pos2(vx + 10.0, chip.center().y), 20.0, Icon::Verified, Color32::from_rgb(61, 145, 244));
            kit::text(ui, pos2(vx + 24.0, chip.center().y), Align2::LEFT_CENTER, "Doğrulanmış", ds::small(), fade_in(ds::TEXT), 140.0);
        }
        y = chip.bottom() + 10.0;
        // Alt satır (eylemler) kapağın altına hizalı; başlık aradaki yere sığdırılır.
        let actions_y = cover.bottom() - 24.0;
        let meta_h = if h.links.is_empty() && h.chips.is_empty() { 0.0 } else { 34.0 };
        let desc_h = if h.desc.is_empty() { 0.0 } else { 24.0 };
        let room = (actions_y - 30.0 - meta_h - desc_h - y).max(24.0);
        let sizes: &[f32] = if compact { &[30.0, 26.0, 22.0, 18.0] } else { &[48.0, 42.0, 36.0, 30.0, 26.0, 22.0] };
        let mut title_g = None;
        for &px in sizes {
            for rows in [1usize, 2] {
                let g = kit::galley_wrapped(ui, h.title, crate::fonts::bold(px), ds::TEXT, tw, rows);
                let fits_w = !g.elided;
                if fits_w && g.size().y <= room {
                    title_g = Some(g);
                    break;
                }
            }
            if title_g.is_some() {
                break;
            }
        }
        let g = title_g.unwrap_or_else(|| kit::galley_wrapped(ui, h.title, crate::fonts::bold(*sizes.last().unwrap()), ds::TEXT, tw, 1));
        let gh = g.size().y;
        ui.painter().galley(pos2(x, y), g, fade_in(ds::TEXT));
        y += gh + 4.0;
        if !h.desc.is_empty() {
            kit::text(ui, pos2(x, y), Align2::LEFT_TOP, h.desc, ds::body(), fade_in(Color32::from_white_alpha(200)), tw);
            y += desc_h;
        }
        // Bağlantılar ve bilgi hapları tek satırda; eylem satırına yer kalmazsa gösterilmez
        // (alçak kartta düğmelerin üstüne binmesin).
        let mut clicked = None;
        if meta_h > 0.0 && y + 28.0 <= actions_y - 28.0 {
            let my = y + 14.0;
            let mut lx = x;
            if let Some(a) = &h.avatar {
                self.avatar(ui, Some(a), pos2(lx + 12.0, my), 12.0);
                lx += 30.0;
            }
            for (i, (name, route)) in h.links.iter().enumerate() {
                if i > 0 {
                    lx += kit::text(ui, pos2(lx, my), Align2::LEFT_CENTER, ", ", ds::title_bold(), ds::TEXT, 20.0);
                }
                let (lw, cl) = button::link(ui, pos2(lx, my), Align2::LEFT_CENTER, ("sahne-bag", h.salt, i), name, ds::title_bold(), ds::TEXT, (right - lx).max(40.0));
                if cl {
                    clicked = Some(route.clone());
                }
                lx += lw;
            }
            if !h.links.is_empty() {
                lx += ds::S3;
            }
            for (ic, text) in &h.chips {
                let g = kit::galley(ui, text, ds::small(), ds::TEXT, 220.0);
                let cw = g.size().x + 34.0;
                if lx + cw > right {
                    break;
                }
                let cr = Rect::from_min_size(pos2(lx, my - 13.0), vec2(cw, 26.0));
                ui.painter().rect_filled(cr, 13.0, Color32::from_white_alpha(16));
                icons::paint_at(ui.painter(), pos2(cr.left() + 14.0, my), 13.0, *ic, fade_in(Color32::from_white_alpha(200)));
                ui.painter().galley(pos2(cr.left() + 26.0, my - g.size().y / 2.0), g, fade_in(ds::TEXT));
                lx = cr.right() + ds::S2;
            }
        }

        // ---- eylemler (kartın içinde) ----
        let cy = actions_y;
        let mut out = HeroOut { play: false, shuffle: false, save: false, pill: false, radio: false, route: clicked, menu: ui.interact(Rect::NOTHING, ui.make_persistent_id(("sahne-bos", h.salt)), Sense::hover()), tools: None };
        let mut ax = x;
        if h.playable {
            out.play = button::play_fab(ui, pos2(ax + 26.0, cy), 52.0, ("sahne-oynat", h.salt), h.playing, if h.playing { "Duraklat" } else { "Çal" }).clicked();
            ax += 52.0 + ds::S3;
            let sh = Rect::from_center_size(pos2(ax + 20.0, cy), Vec2::splat(40.0));
            out.shuffle = IconButton::new(Icon::Shuffle, "Karıştırarak çal").fg(ds::TEXT).glyph(22.0).id(("sahne-karistir", h.salt)).show(ui, sh).clicked();
            ax += 40.0 + ds::S1;
        }
        if let Some(s) = h.saved {
            let hr = Rect::from_center_size(pos2(ax + 20.0, cy), Vec2::splat(28.0));
            out.save = button::heart(ui, hr, ("sahne-kaydet", h.salt), s).clicked();
            ax += 40.0 + ds::S1;
        }
        if let Some((text, icon, tip)) = h.pill {
            let (pr, resp) = button::pill(ui, pos2(ax + 4.0, cy), Align2::LEFT_CENTER, ("sahne-hap", h.salt), text, Some(icon));
            out.pill = resp.on_hover_text(tip).clicked();
            ax = pr.right() + ds::S2;
        }
        if h.radio {
            let rr = Rect::from_center_size(pos2(ax + 20.0, cy), Vec2::splat(40.0));
            out.radio = IconButton::new(Icon::Radio, "Radyo").tip("Benzer parçalarla istasyon başlat").fg(ds::TEXT).glyph(22.0).id(("sahne-radyo", h.salt)).show(ui, rr).clicked();
            ax += 40.0 + ds::S1;
        }
        let m = Rect::from_center_size(pos2(ax + 20.0, cy), Vec2::splat(40.0));
        out.menu = IconButton::new(Icon::Dots, "Diğer seçenekler").fg(ds::TEXT).glyph(24.0).id(("sahne-menu", h.salt)).show(ui, m);
        ax += 48.0;
        if h.tools {
            out.tools = if compact || right - ax < 420.0 {
                ui.add_space(ds::S2);
                Some(kit::space(ui, vec2(w, 44.0)))
            } else {
                Some(Rect::from_min_max(pos2(ax + ds::S3, cy - 20.0), pos2(right, cy + 20.0)))
            };
        }
        ui.add_space(ds::S3);
        out
    }

    /// Liste içi süzgeç kutusu (sağa yaslı). Metin `self.filter`'da.
    pub(crate) fn filter_box(&mut self, ui: &mut egui::Ui, right_center: egui::Pos2, width: f32) {
        let rect = Align2::RIGHT_CENTER.anchor_size(right_center, vec2(width, 36.0));
        ui.painter().rect_filled(rect, ds::R_S, ds::ITEM);
        icons::paint_at(ui.painter(), pos2(rect.left() + 18.0, rect.center().y), 16.0, Icon::Search, ds::TEXT2);
        let edit = egui::TextEdit::singleline(&mut self.filter)
            .frame(egui::Frame::NONE)
            .font(ds::body())
            .align(egui::Align2::LEFT_CENTER)
            .hint_text(egui::RichText::new("Listede ara").color(ds::TEXT2));
        let r = ui.put(Rect::from_min_max(pos2(rect.left() + 34.0, rect.top()), pos2(rect.right() - 8.0, rect.bottom())), edit);
        kit::label(&r, egui::Role::TextInput, "Listede ara");
        if r.has_focus() {
            ui.painter().rect_stroke(rect, ds::R_S, egui::Stroke::new(1.0, ds::TEXT3), egui::StrokeKind::Inside);
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.filter.clear();
                r.surrender_focus();
            }
        }
    }
}

/// Fotoğraf yokken: adın baş harfi, koyu dairede.
pub(crate) fn initial_tile(ui: &egui::Ui, rect: Rect, name: &str) {
    let r = rect.width() / 2.0;
    ui.painter().circle_filled(rect.center(), r, ds::BOX);
    let ch: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into());
    kit::text(ui, rect.center(), Align2::CENTER_CENTER, &ch, crate::fonts::bold(r * 0.9), ds::TEXT2, r * 2.0);
}

/// Geliştirme: `SOUNDIFY_SCROLL=<nokta>` sayfayı o konuma kaydırır (ekran görüntüsünde
/// sayfanın altını görmek için).
pub(crate) fn dev_scroll(area: egui::ScrollArea) -> egui::ScrollArea {
    match std::env::var("SOUNDIFY_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
        Some(y) => area.vertical_scroll_offset(y),
        None => area,
    }
}

/// Sayfa gövdesi: dikey kaydırma, altta nefes payı.
pub(crate) fn scroll<R>(ui: &mut egui::Ui, id: impl egui::AsIdSalt, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    dev_scroll(egui::ScrollArea::vertical())
        .id_salt(id)
        .auto_shrink(false)
        .show(ui, |ui| {
            let r = add(ui);
            ui.add_space(ds::S8);
            r
        })
        .inner
}
