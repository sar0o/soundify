//! Sayfalar: içerik alanına çizilir (kabuk `shell`'de). Ortak parçalar burada: sayfa başlığı,
//! liste/albüm/sanatçı başlık bloğu, eylem çubuğu ve süzgeç kutusu.

pub(crate) mod album;
pub(crate) mod artist;
mod browse;
pub(crate) mod home;
pub(crate) mod library;
pub(crate) mod list;
pub(crate) mod lyrics;
pub(crate) mod now;
mod podcasts;
mod queue;
mod radio;
pub(crate) mod search;
pub(crate) mod profile;
pub(crate) mod settings;
pub(crate) mod sort;
pub(crate) use settings::section_label as settings_section_label;
pub(crate) mod setup;
pub(crate) mod stats;

use eframe::egui::{self, Align2, Color32, Rect, Sense, Stroke, Vec2, pos2, vec2};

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
    /// Kapak değiştirilebilir (üzerine gelince "Kapağı değiştir" çıkar).
    pub cover_edit: bool,
    /// Sabitleme iğnesi (afişli başlıkta; None: yok): şu an sabitli mi.
    pub pinned: Option<bool>,
    /// Chill afişinde başlığın arkasındaki fotoğraf (kapak mozaikse ilk parçanın kapağı).
    pub photo: Option<&'a str>,
    /// Chill afişi kaydırıldıkça daralır: 0 tam, 1 ince şerit.
    pub collapse: f32,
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
            cover_edit: false,
            pinned: None,
            photo: None,
            collapse: 0.0,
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
    /// Kapağa tıklandı ("Kapağı değiştir").
    pub cover_edit: bool,
    /// İğneye tıklandı (sabitle/kaldır).
    pub pin: bool,
}

impl App {
    /// Sayfa başlığı (h1) ve isteğe bağlı alt yazı.
    pub(crate) fn page_title(&self, ui: &mut egui::Ui, title: &str, sub: Option<&str>) {
        // Chill ekranı başlığı kendi afişinde çizdi.
        if self.chill_titled {
            return;
        }
        let w = ui.available_width();
        ui.add_space(ds::S2);
        let r = kit::space(ui, vec2(w, 36.0));
        kit::text(ui, r.left_center(), Align2::LEFT_CENTER, title, ds::h1(), ds::text(), w);
        if let Some(s) = sub {
            let r = kit::space(ui, vec2(w, 22.0));
            kit::text(ui, r.left_center(), Align2::LEFT_CENTER, s, ds::body(), ds::text2(), w);
        }
        ui.add_space(ds::S3);
    }

    pub(crate) fn hero(&mut self, ui: &mut egui::Ui, h: Hero) -> HeroOut {
        if ds::phone() {
            return self.hero_phone(ui, h);
        }
        // Chill: iç boşluklu sayfalarda (profil, kuyruk…) da Chill afişi, bütün düğmeleriyle.
        if crate::ui::chill::active() {
            let w = ui.available_width();
            let r = kit::space(ui, vec2(w, crate::ui::chill::kit::banner_h(Rect::from_min_size(pos2(0.0, 0.0), vec2(w, 1200.0)))));
            let side = h.banner.is_none();
            let tools = h.tools;
            let mut out = self.chill_banner_in(ui, r, h, side, true);
            if tools && out.tools.is_none() {
                ui.add_space(ds::S3);
                out.tools = Some(kit::space(ui, vec2(w, 44.0)));
            }
            ui.add_space(ds::S4);
            return out;
        }
        // Afişli tema (kullanıcı teması, üst sekmesiz): sanatçı bandı olmayan listelerde kapaktan geniş afiş.
        if ds::look().list_header == crate::ui::theme::ListHeader::Hero && h.banner.is_none() {
            return self.hero_banner(ui, h);
        }
        // Fotoğrafın (sanatçı bandı) üstündeki yazılar açık temada da beyaz kalır.
        let _dark = h.banner.is_some().then(ds::dark_scope);
        let light = ds::is_light();
        let w = ui.available_width();
        let compact = w < 700.0;
        let pad = if compact { 18.0 } else { 24.0 };
        let size = if compact { 132.0 } else { 196.0 };
        let stage_h = if h.banner.is_some() { (w / 3.2).clamp(size + 2.0 * pad, 360.0) } else { size + 2.0 * pad };
        let r = kit::space(ui, vec2(w, stage_h));
        let t_now = ui.input(|i| i.time);
        // Giriş: büyüme yok, yalnız yumuşak solma (kapak ve yazılar yerinde belirir).
        let enter = if ds::reduced(ui.ctx()) { 1.0 } else { (((t_now - self.route_changed_at) / 0.32) as f32).clamp(0.0, 1.0) };
        let enter = enter * enter * (3.0 - 2.0 * enter);
        if enter < 1.0 {
            crate::ui::ds::tick(ui.ctx());
        }
        // Zemini koyulaştıran/açan örtü: koyu temada siyah, açıkta zemin rengi.
        let shade = |a: u8| if light { kit::with_alpha(ds::bg(), a) } else { Color32::from_black_alpha(a) };

        // ---- zemin ----
        let found = h.color.or_else(|| h.cover.url().and_then(super::images::cover_color));
        let neutral = if light { Color32::from_rgb(170, 170, 182) } else { Color32::from_rgb(62, 62, 72) };
        let tid = ui.make_persistent_id(("sahne-renk", h.salt));
        let tk = ds::anim(ui.ctx(), tid, found.is_some(), ds::MED * 2.0);
        let base = ds::mix(neutral, found.map(ds::ambient).unwrap_or(neutral), tk);
        let dark = ds::mix(base, ds::bg(), if light { 0.8 } else { 0.72 });
        ui.painter().rect_filled(r, ds::r_xl(), dark);
        match (&h.banner, &h.cover) {
            (Some(b), _) => {
                // Bant kartın tamamını doldurur (eskiden sağ %62'si; solu düz levhayla kapanıp
                // fotoğraf ikiye bölünmüş görünüyordu). Yazıların okunması için soldan sağa ve
                // aşağıdan yukarı yumuşak karartma. Altta bulanık kopyası: görsel geç gelir ya
                // da düşük çözünürlüklüyse boşluk görünmez.
                self.backdrop(ui, Some(b), r, ds::r_xl(), None);
                self.image_at(ui, Some(b), r, ds::r_xl(), Color32::TRANSPARENT, vec2(0.62, 0.32));
                // Yazı bölgesi (sol ~yarı) koyu, sağa doğru fotoğraf açılır; bant görselinin kendi
                // yazısı (albüm kapağı gibi) başlık ve haplarla yarışmasın.
                let mid = r.left() + r.width() * if compact { 0.7 } else { 0.5 };
                let end = r.left() + r.width() * if compact { 1.0 } else { 0.9 };
                let a = Rect::from_min_max(r.min, pos2(mid, r.bottom()));
                let b = Rect::from_min_max(pos2(mid, r.top()), pos2(end, r.bottom()));
                kit::round_gradient(ui, a, egui::CornerRadius { nw: ds::r_xl() as u8, sw: ds::r_xl() as u8, ne: 0, se: 0 }, kit::with_alpha(dark, 240), kit::with_alpha(dark, 190), false);
                kit::round_gradient(ui, b, 0.0, kit::with_alpha(dark, 190), kit::with_alpha(dark, 0), false);
                kit::round_gradient(ui, r, ds::r_xl(), Color32::from_black_alpha(0), Color32::from_black_alpha(150), true);
            }
            (None, Cover::Liked) => {
                let (a, b) = if light { (ds::mix(ds::green(), ds::bg(), 0.62), ds::mix(ds::green(), ds::bg(), 0.86)) } else { (Color32::from_rgb(22, 96, 60), Color32::from_rgb(12, 38, 28)) };
                kit::round_gradient(ui, r, ds::r_xl(), a, b, false);
            }
            (None, c) => {
                if self.backdrop(ui, c.url(), r, ds::r_xl(), None) {
                    ui.painter().rect_filled(r, ds::r_xl(), kit::with_alpha(dark, if light { 200 } else { 150 }));
                }
                kit::round_gradient(ui, r, ds::r_xl(), shade(30), shade(130), false);
            }
        }
        ui.painter().rect_stroke(r, ds::r_xl(), Stroke::new(1.0, ds::veil(14)), egui::StrokeKind::Inside);

        // ---- kapak ----
        let round = matches!(h.cover, Cover::Round(_));
        let cs = size;
        let cover = Rect::from_center_size(pos2(r.left() + pad + size / 2.0, r.bottom() - pad - size / 2.0), Vec2::splat(cs));
        let radius = if round { cs / 2.0 } else { ds::r_m() };
        let mut cover_edit = false;
        {
            // Gölge ve parıltı kartın dışına (sütun başlıklarının üstüne) taşmasın.
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("sahne-kapak", h.salt)).max_rect(cover.expand(80.0)));
            child.set_clip_rect(r.intersect(ui.clip_rect()));
            child.set_opacity(enter);
            kit::glow(&child, cover.shrink(cs * 0.08), radius, kit::with_alpha(base, 120), cs * 0.2);
            kit::shadow(&child, cover, radius, 36, [0, 14], ds::shadow(150));
            match &h.cover {
                Cover::Image(u) => self.image(&child, *u, cover, radius, ds::well()),
                Cover::Round(Some(u)) => self.image(&child, Some(u), cover, radius, ds::well()),
                Cover::Round(None) => initial_tile(&child, cover, h.title),
                Cover::Mosaic(covers, ic) => self.mosaic(&child, covers, cover, radius, *ic),
                Cover::Liked => kit::liked_tile(&child, cover, radius),
                Cover::Icon(ic) => kit::icon_tile(&child, cover, *ic, radius),
            }
            if h.cover_edit {
                // Üzerine gelince karartılır, kalem ve "Kapağı değiştir" çıkar.
                let resp = kit::click(ui, cover, ("sahne-kapak-degistir", h.salt), t!("sahne.kapak_degistir"));
                let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
                if hv > 0.01 {
                    let p = ui.painter();
                    p.rect_filled(cover, radius, Color32::from_black_alpha((140.0 * hv) as u8));
                    let c = cover.center() - vec2(0.0, 12.0 * (1.0 - 0.3 * hv));
                    icons::paint_at(p, c, 40.0, Icon::Edit, Color32::from_white_alpha((255.0 * hv) as u8));
                    kit::text(ui, cover.center() + vec2(0.0, 26.0), Align2::CENTER_CENTER, t!("sahne.kapak_degistir"), ds::title_bold(), Color32::from_white_alpha((255.0 * hv) as u8), cs - 16.0);
                }
                cover_edit = resp.clicked();
            }
        }

        // ---- metinler: eylem satırının üstüne, alta yaslı tek blok ----
        let x = cover.right() + if compact { 18.0 } else { 28.0 };
        let right = r.right() - pad;
        let tw = (right - x).max(80.0);
        let fade_in = |c: Color32| c.gamma_multiply(enter);
        let dy = (1.0 - enter) * 4.0;
        let actions_y = cover.bottom() - 26.0;
        let label = crate::i18n::upper(h.kind);
        let label_h = 16.0;
        let mut meta_h = if h.links.is_empty() && h.chips.is_empty() { 0.0 } else { 34.0 };
        let mut desc_h = if h.desc.is_empty() { 0.0 } else { 24.0 };
        // Başlığa kalan yer: kartın üst boşluğundan eylem satırına dek, öbür satırlar düşülünce.
        let block_bottom = actions_y - 26.0 - 18.0;
        let sizes: &[f32] = if compact { &[30.0, 26.0, 22.0, 18.0] } else { &[56.0, 48.0, 42.0, 36.0, 30.0, 26.0, 22.0] };
        // Alçak kartta (dar pencere, büyük ölçek) önce açıklama, sonra bilgi hapları bırakılır:
        // başlık en küçük boyunda bile sığmalı, satırlar eylem düğmelerine binmemeli.
        let min_title = sizes.last().copied().unwrap_or(18.0) * 1.3;
        let free = |meta: f32, desc: f32| block_bottom - (r.top() + pad) - label_h - 8.0 - meta - desc - 12.0;
        if free(meta_h, desc_h) < min_title {
            desc_h = 0.0;
        }
        if free(meta_h, desc_h) < min_title {
            meta_h = 0.0;
        }
        let room = free(meta_h, desc_h).max(24.0);
        let mut title_g = None;
        for &px in sizes {
            for rows in [1usize, 2] {
                let g = kit::galley_wrapped(ui, h.title, crate::fonts::bold(px), ds::text(), tw, rows);
                if !g.elided && g.size().y <= room {
                    title_g = Some(g);
                    break;
                }
            }
            if title_g.is_some() {
                break;
            }
        }
        let g = title_g.unwrap_or_else(|| kit::galley_wrapped(ui, h.title, crate::fonts::bold(*sizes.last().unwrap()), ds::text(), tw, 1));
        let gh = g.size().y;
        let block_h = label_h + 8.0 + gh + if desc_h > 0.0 { 6.0 + desc_h } else { 0.0 } + if meta_h > 0.0 { 6.0 + meta_h } else { 0.0 };
        let mut y = (block_bottom - block_h).max(r.top() + pad) + dy;
        // Tür etiketi: servis simgesi + aralıklı küçük harfler (hap yok), başlığın hemen üstünde.
        let mut lx = x;
        if let Some(s) = h.source {
            let (ic, col) = if s == crate::model::Source::Spotify { (Icon::SpotifyLogo, ds::spotify()) } else { (Icon::SoundCloudLogo, ds::soundcloud()) };
            icons::paint_at(ui.painter(), pos2(lx + 7.0, y + label_h / 2.0), 15.0, ic, fade_in(col));
            lx += 22.0;
        }
        let lw = kit::text_spaced_font(ui, pos2(lx, y + label_h / 2.0), Align2::LEFT_CENTER, &label, crate::fonts::bold(11.5), 1.4, fade_in(ds::text().gamma_multiply(0.86)));
        if h.verified {
            let vx = lx + lw + ds::S3;
            ui.painter().circle_filled(pos2(vx + 8.0, y + label_h / 2.0), 6.0, Color32::WHITE);
            icons::paint_at(ui.painter(), pos2(vx + 8.0, y + label_h / 2.0), 18.0, Icon::Verified, Color32::from_rgb(61, 145, 244));
            kit::text(ui, pos2(vx + 20.0, y + label_h / 2.0), Align2::LEFT_CENTER, t!("sahne.dogrulanmis"), ds::small(), fade_in(ds::text()), 180.0);
        }
        y += label_h + 8.0;
        if h.banner.is_some() {
            // Fotoğraf üstünde okunsun: başlığın altında yumuşak bir gölge kopyası.
            ui.painter().galley_with_override_text_color(pos2(x - 2.0, y + 2.0), g.clone(), Color32::from_black_alpha((110.0 * enter) as u8));
        }
        // Galeri metni kendi rengini taşır: girişteki solma için renk ezilir.
        ui.painter().galley_with_override_text_color(pos2(x - 2.0, y), g, fade_in(ds::text()));
        y += gh;
        if desc_h > 0.0 {
            y += 6.0;
            kit::text(ui, pos2(x, y), Align2::LEFT_TOP, h.desc, ds::body(), fade_in(ds::text().gamma_multiply(0.78)), tw);
            y += desc_h;
        }
        // Bağlantılar ve bilgi hapları tek satırda; sığmayan hap gösterilmez.
        let mut clicked = None;
        if meta_h > 0.0 {
            y += 6.0;
            let my = y + meta_h / 2.0;
            let mut lx = x;
            if let Some(a) = &h.avatar {
                self.avatar(ui, Some(a), pos2(lx + 12.0, my), 12.0);
                lx += 30.0;
            }
            for (i, (name, route)) in h.links.iter().enumerate() {
                if i > 0 {
                    lx += kit::text(ui, pos2(lx, my), Align2::LEFT_CENTER, ", ", ds::title_bold(), ds::text(), 20.0);
                }
                let (lw, cl) = button::link(ui, pos2(lx, my), Align2::LEFT_CENTER, ("sahne-bag", h.salt, i), name, ds::title_bold(), ds::text(), (right - lx).max(40.0));
                if cl {
                    clicked = Some(route.clone());
                }
                lx += lw;
            }
            if !h.links.is_empty() {
                lx += ds::S3;
            }
            for (ic, text) in &h.chips {
                let g = kit::galley(ui, text, ds::small(), ds::text(), 220.0);
                let cw = g.size().x + 34.0;
                if lx + cw > right {
                    break;
                }
                let cr = Rect::from_min_size(pos2(lx, my - 13.0), vec2(cw, 26.0));
                // Fotoğraf üstünde yarı saydam koyu hap; düz zeminde ince örtü.
                ui.painter().rect_filled(cr, 13.0, if h.banner.is_some() { Color32::from_black_alpha(120) } else { ds::veil(18) });
                icons::paint_at(ui.painter(), pos2(cr.left() + 14.0, my), 13.0, *ic, fade_in(ds::text().gamma_multiply(0.8)));
                ui.painter().galley_with_override_text_color(pos2(cr.left() + 26.0, my - g.size().y / 2.0), g, fade_in(ds::text()));
                lx = cr.right() + ds::S2;
            }
        }

        // ---- eylemler (kartın içinde, kapağın alt çizgisinde) ----
        let cy = actions_y;
        let mut out = HeroOut { play: false, shuffle: false, save: false, pill: false, radio: false, route: clicked, menu: ui.interact(Rect::NOTHING, ui.make_persistent_id(("sahne-bos", h.salt)), Sense::hover()), tools: None, cover_edit, pin: false };
        let mut ax = x;
        if h.playable {
            out.play = button::play_fab(ui, pos2(ax + 26.0, cy), 52.0, ("sahne-oynat", h.salt), h.playing, if h.playing { t!("sayfalar.duraklat") } else { t!("sayfalar.cal") }).clicked();
            ax += 52.0 + ds::S3;
            let sh = Rect::from_center_size(pos2(ax + 20.0, cy), Vec2::splat(40.0));
            out.shuffle = IconButton::new(Icon::Shuffle, t!("sahne.karistir")).fg(ds::text()).glyph(22.0).id(("sahne-karistir", h.salt)).show(ui, sh).clicked();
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
            out.radio = IconButton::new(Icon::Radio, t!("sayfalar.radyo")).tip(t!("sahne.radyo_ipucu")).fg(ds::text()).glyph(22.0).id(("sahne-radyo", h.salt)).show(ui, rr).clicked();
            ax += 40.0 + ds::S1;
        }
        // Boş listede "⋯" tek başına: eylem satırının ilk yerinde, diğer düğmelerle aynı çizgide.
        let m = Rect::from_center_size(pos2(ax + 20.0, cy), Vec2::splat(40.0));
        out.menu = IconButton::new(Icon::Dots, t!("sahne.diger")).fg(ds::text()).glyph(24.0).id(("sahne-menu", h.salt)).show(ui, m);
        ax += 48.0;
        if h.tools {
            out.tools = if compact || right - ax < 420.0 {
                ui.add_space(ds::S3);
                Some(kit::space(ui, vec2(w, 44.0)))
            } else {
                Some(Rect::from_min_max(pos2(ax + ds::S3, cy - 20.0), pos2(right, cy + 20.0)))
            };
        }
        ui.add_space(ds::S4);
        out
    }

    /// Afişli başlık (Chill Vibes): kapak bütün genişliğe yayılır, üstünde dev başlık ve
    /// "Tür • 67 şarkı • 2 sa 31 dk", altında "⋯" ve iğne; sağda ışıltı halkalı büyük oynat.
    fn hero_banner(&mut self, ui: &mut egui::Ui, h: Hero) -> HeroOut {
        let w = ui.available_width();
        let hgt = (w * 0.24).clamp(200.0, 270.0);
        let r = kit::space(ui, vec2(w, hgt));
        let radius = ds::r_xl();
        let t_now = ui.input(|i| i.time);
        let enter = if ds::reduced(ui.ctx()) { 1.0 } else { (((t_now - self.route_changed_at) / 0.32) as f32).clamp(0.0, 1.0) };
        if enter < 1.0 {
            crate::ui::ds::tick(ui.ctx());
        }
        let found = h.color.or_else(|| h.cover.url().and_then(super::images::cover_color)).map(ds::ambient).unwrap_or_else(|| ds::mix(ds::green(), ds::accent2(), 0.5));
        // Zemin: kapağın rengi, üstünde kapağın kendisi (sağa yaslı, yumuşak kenar), soldan sağa
        // yazının okunacağı koyuluk.
        kit::round_gradient(ui, r, radius, ds::mix(found, Color32::BLACK, 0.35), ds::mix(found, Color32::WHITE, 0.12), false);
        match &h.cover {
            Cover::Image(Some(u)) | Cover::Round(Some(u)) => {
                self.backdrop(ui, Some(u), r, radius, None);
                self.image_at(ui, Some(u), r, radius, Color32::TRANSPARENT, vec2(0.5, 0.3));
            }
            Cover::Mosaic(covers, _) if !covers.is_empty() => {
                let first = covers[0].clone();
                self.backdrop(ui, Some(&first), r, radius, None);
            }
            Cover::Liked => kit::liked_tile(ui, r, radius),
            _ => {}
        }
        kit::round_gradient(ui, r, radius, Color32::from_black_alpha(150), Color32::from_black_alpha(10), false);
        kit::round_gradient(ui, r, radius, Color32::from_black_alpha(0), Color32::from_black_alpha(90), true);
        let _dark = ds::dark_scope();
        let pad = 32.0;
        let fade = |c: Color32| c.gamma_multiply(enter);
        // Başlık: sığan en büyük boy.
        let play_d = 84.0;
        let tw = (r.width() - 2.0 * pad - play_d - 60.0).max(120.0);
        let mut g = None;
        for px in [72.0, 60.0, 50.0, 42.0, 34.0, 28.0] {
            let cand = kit::galley_wrapped(ui, h.title, crate::fonts::bold(px), Color32::WHITE, tw, 1);
            if !cand.elided {
                g = Some(cand);
                break;
            }
        }
        let g = g.unwrap_or_else(|| kit::galley_wrapped(ui, h.title, crate::fonts::bold(28.0), Color32::WHITE, tw, 1));
        let ty = r.top() + pad + 6.0 + (1.0 - enter) * 4.0;
        ui.painter().galley_with_override_text_color(pos2(r.left() + pad - 3.0, ty + 3.0), g.clone(), Color32::from_black_alpha((90.0 * enter) as u8));
        ui.painter().galley_with_override_text_color(pos2(r.left() + pad - 3.0, ty), g.clone(), fade(Color32::WHITE));
        let mut meta: Vec<String> = vec![h.kind.to_string()];
        meta.extend(h.chips.iter().map(|(_, t)| t.clone()));
        let my = ty + g.size().y + 10.0;
        kit::text(ui, pos2(r.left() + pad, my), Align2::LEFT_TOP, &meta.join("  •  "), ds::body(), fade(Color32::from_white_alpha(225)), tw);
        // Alt satır: ⋯ ve iğne.
        let by = r.bottom() - pad - 4.0;
        let m = Rect::from_center_size(pos2(r.left() + pad + 10.0, by), Vec2::splat(36.0));
        let menu = IconButton::new(Icon::Dots, t!("sahne.diger")).fg(Color32::WHITE).glyph(24.0).id(("afis-menu", h.salt)).show(ui, m);
        let mut pin = false;
        if let Some(p) = h.pinned {
            let pr = Rect::from_center_size(pos2(m.right() + 22.0, by), Vec2::splat(36.0));
            pin = IconButton::new(Icon::MapPin, if p { t!("menu.sabitleme_kaldir") } else { t!("menu.sabitle") })
                .fg(if p { ds::green() } else { Color32::WHITE })
                .glyph(20.0)
                .id(("afis-igne", h.salt))
                .show(ui, pr)
                .clicked();
        }
        // Oynat: degradeli büyük daire, çevresinde yumuşak ışıltı halkası.
        let mut play = false;
        if h.playable {
            let c = pos2(r.right() - pad - play_d / 2.0 - 30.0, r.center().y);
            let pulse = if h.playing && !ds::reduced(ui.ctx()) { (t_now as f32 * 2.0).sin() * 0.5 + 0.5 } else { 0.0 };
            if h.playing {
                crate::ui::ds::tick(ui.ctx());
            }
            ui.painter().circle_filled(c, play_d / 2.0 + 26.0 + 4.0 * pulse, kit::with_alpha(ds::mix(ds::green(), Color32::WHITE, 0.4), (40.0 * enter) as u8));
            ui.painter().circle_filled(c, play_d / 2.0 + 14.0, kit::with_alpha(ds::mix(ds::green(), Color32::WHITE, 0.3), (60.0 * enter) as u8));
            play = button::play_fab(ui, c, play_d, ("afis-oynat", h.salt), h.playing, if h.playing { t!("sayfalar.duraklat") } else { t!("sayfalar.cal") }).clicked();
        }
        drop(_dark);
        ui.add_space(ds::S4);
        let tools = h.tools.then(|| kit::space(ui, vec2(w, 44.0)));
        HeroOut { play, shuffle: false, save: false, pill: false, radio: false, route: None, menu, tools, cover_edit: false, pin }
    }

    /// Telefon başlık kartı: masaüstündeki sahnenin dikey hali. Kapağın bulanık renkleriyle
    /// dolan yuvarlak kart; üstte ortada kapak (sanatçıda yuvarlak portre), altında tür etiketi,
    /// başlık, açıklama, bağlantılar ve bilgi hapları; en altta ortalı eylemler (çal, karıştır,
    /// kaydet, hap, radyo, menü).
    fn hero_phone(&mut self, ui: &mut egui::Ui, h: Hero) -> HeroOut {
        let _dark = h.banner.is_some().then(ds::dark_scope);
        let light = ds::is_light();
        let w = ui.available_width();
        let t_now = ui.input(|i| i.time);
        let enter = if ds::reduced(ui.ctx()) { 1.0 } else { (((t_now - self.route_changed_at) / 0.3) as f32).clamp(0.0, 1.0) };
        if enter < 1.0 {
            crate::ui::ds::tick(ui.ctx());
        }
        let fade = |c: Color32| c.gamma_multiply(enter);
        let pad = 20.0;
        let iw = w - 2.0 * pad;
        let round = matches!(h.cover, Cover::Round(_));
        let size = if round { 150.0 } else { (w * 0.5).clamp(150.0, 196.0) };
        // Yükseklikleri önce ölç: kart içeriğe göre.
        let title_g = kit::galley_wrapped(ui, h.title, crate::fonts::bold(if h.title.chars().count() > 26 { 22.0 } else { 26.0 }), ds::text(), iw, 2);
        let desc_g = (!h.desc.is_empty()).then(|| kit::galley_wrapped(ui, h.desc, ds::small(), ds::text2(), iw, 2));
        let meta = !h.links.is_empty() || !h.chips.is_empty();
        let label_h = 16.0;
        let total = pad + size + 16.0 + label_h + 8.0 + title_g.size().y + desc_g.as_ref().map_or(0.0, |g| 6.0 + g.size().y) + if meta { 8.0 + 28.0 } else { 0.0 } + 14.0 + 56.0 + 14.0;
        let r = kit::space(ui, vec2(w, total));

        // ---- zemin: masaüstündeki sahneyle aynı ----
        let found = h.color.or_else(|| h.cover.url().and_then(super::images::cover_color));
        let neutral = if light { Color32::from_rgb(170, 170, 182) } else { Color32::from_rgb(62, 62, 72) };
        let tk = ds::anim(ui.ctx(), ui.make_persistent_id(("sahne-renk", h.salt)), found.is_some(), ds::MED * 2.0);
        let base = ds::mix(neutral, found.map(ds::ambient).unwrap_or(neutral), tk);
        let dark = ds::mix(base, ds::bg(), if light { 0.8 } else { 0.72 });
        let shade = |a: u8| if light { kit::with_alpha(ds::bg(), a) } else { Color32::from_black_alpha(a) };
        ui.painter().rect_filled(r, ds::r_xl(), dark);
        match (&h.banner, &h.cover) {
            (Some(b), _) => {
                self.backdrop(ui, Some(b), r, ds::r_xl(), None);
                self.image_at(ui, Some(b), r, ds::r_xl(), Color32::TRANSPARENT, vec2(0.5, 0.3));
                kit::round_gradient(ui, r, ds::r_xl(), kit::with_alpha(dark, 120), kit::with_alpha(dark, 235), true);
            }
            (None, Cover::Liked) => {
                let (a, b) = if light { (ds::mix(ds::green(), ds::bg(), 0.62), ds::mix(ds::green(), ds::bg(), 0.86)) } else { (Color32::from_rgb(22, 96, 60), Color32::from_rgb(12, 38, 28)) };
                kit::round_gradient(ui, r, ds::r_xl(), a, b, true);
            }
            (None, c) => {
                if self.backdrop(ui, c.url(), r, ds::r_xl(), None) {
                    ui.painter().rect_filled(r, ds::r_xl(), kit::with_alpha(dark, if light { 200 } else { 150 }));
                }
                kit::round_gradient(ui, r, ds::r_xl(), shade(30), shade(140), true);
            }
        }
        ui.painter().rect_stroke(r, ds::r_xl(), Stroke::new(1.0, ds::veil(14)), egui::StrokeKind::Inside);

        // ---- kapak ----
        let cover = Rect::from_center_size(pos2(r.center().x, r.top() + pad + size / 2.0), Vec2::splat(size * (0.97 + 0.03 * enter)));
        let radius = if round { size / 2.0 } else { ds::r_m() };
        let mut cover_edit = false;
        {
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("sahne-kapak", h.salt)).max_rect(cover.expand(60.0)));
            child.set_clip_rect(r.intersect(ui.clip_rect()));
            child.set_opacity(enter);
            kit::glow(&child, cover.shrink(size * 0.08), radius, kit::with_alpha(base, 120), size * 0.2);
            kit::shadow(&child, cover, radius, 32, [0, 12], ds::shadow(150));
            match &h.cover {
                Cover::Image(u) => self.image(&child, *u, cover, radius, ds::well()),
                Cover::Round(Some(u)) => self.image(&child, Some(u), cover, radius, ds::well()),
                Cover::Round(None) => initial_tile(&child, cover, h.title),
                Cover::Mosaic(covers, ic) => self.mosaic(&child, covers, cover, radius, *ic),
                Cover::Liked => kit::liked_tile(&child, cover, radius),
                Cover::Icon(ic) => kit::icon_tile(&child, cover, *ic, radius),
            }
        }
        if h.cover_edit && !ds::TOUCH {
            cover_edit = kit::click(ui, cover, ("sahne-kapak-degistir", h.salt), t!("sahne.kapak_degistir")).clicked();
        }
        let cx = r.center().x;
        let mut y = r.top() + pad + size + 16.0;

        // ---- tür etiketi (servis simgesiyle), başlık, açıklama ----
        let label = crate::i18n::upper(h.kind);
        let font = crate::fonts::bold(11.0);
        let lw = kit::spaced_size(ui, &label, font.clone(), 1.4).x + if h.source.is_some() { 22.0 } else { 0.0 };
        let mut lx = cx - lw / 2.0;
        if let Some(src) = h.source {
            let (ic, col) = if src == crate::model::Source::Spotify { (Icon::SpotifyLogo, ds::spotify()) } else { (Icon::SoundCloudLogo, ds::soundcloud()) };
            icons::paint_at(ui.painter(), pos2(lx + 7.0, y + label_h / 2.0), 15.0, ic, fade(col));
            lx += 22.0;
        }
        kit::text_spaced_font(ui, pos2(lx, y + label_h / 2.0), Align2::LEFT_CENTER, &label, font, 1.4, fade(ds::text().gamma_multiply(0.86)));
        if h.verified {
            icons::paint_at(ui.painter(), pos2(cx + lw / 2.0 + 14.0, y + label_h / 2.0), 17.0, Icon::Verified, Color32::from_rgb(61, 145, 244));
        }
        y += label_h + 8.0;
        let tg_w = title_g.size().x;
        let tg_h = title_g.size().y;
        // Başlık bu konumu geçince (kaydırma ile) üst çubukta küçük başlık belirir.
        note_title(ui.ctx(), h.title, y + tg_h - r.top() + pad);
        ui.painter().galley_with_override_text_color(pos2(cx - tg_w / 2.0, y), title_g, fade(ds::text()));
        y += tg_h;
        if let Some(g) = desc_g {
            y += 6.0;
            let gw = g.size().x;
            let gh = g.size().y;
            ui.painter().galley_with_override_text_color(pos2(cx - gw / 2.0, y), g, fade(ds::text2()));
            y += gh;
        }

        // ---- bağlantılar ve bilgi hapları (ortalı, sığanlar) ----
        let mut clicked = None;
        if meta {
            y += 8.0;
            let my = y + 14.0;
            // Önce genişliği ölç: bağlantılar + haplar.
            let link_font = ds::title_bold();
            let mut parts: Vec<f32> = Vec::new();
            let mut lw_total = if h.avatar.is_some() { 30.0 } else { 0.0 };
            for (i, (name, _)) in h.links.iter().enumerate() {
                lw_total += kit::galley(ui, name, link_font.clone(), ds::text(), iw).size().x + if i > 0 { 10.0 } else { 0.0 };
            }
            if !h.links.is_empty() {
                lw_total += ds::S3;
            }
            let mut total_w = lw_total;
            for (_, text) in &h.chips {
                let cw = kit::galley(ui, text, ds::small(), ds::text(), 200.0).size().x + 34.0;
                if total_w + cw > iw {
                    break;
                }
                parts.push(cw);
                total_w += cw + ds::S2;
            }
            let mut x = cx - total_w.min(iw) / 2.0;
            if let Some(a) = &h.avatar {
                self.avatar(ui, Some(a), pos2(x + 12.0, my), 12.0);
                x += 30.0;
            }
            for (i, (name, route)) in h.links.iter().enumerate() {
                if i > 0 {
                    x += kit::text(ui, pos2(x, my), Align2::LEFT_CENTER, ", ", link_font.clone(), ds::text(), 20.0);
                }
                let (lw, cl) = button::link(ui, pos2(x, my), Align2::LEFT_CENTER, ("sahne-bag", h.salt, i), name, link_font.clone(), ds::text(), (r.right() - pad - x).max(40.0));
                if cl {
                    clicked = Some(route.clone());
                }
                x += lw;
            }
            if !h.links.is_empty() {
                x += ds::S3;
            }
            for ((ic, text), cw) in h.chips.iter().zip(parts) {
                let cr = Rect::from_min_size(pos2(x, my - 13.0), vec2(cw, 26.0));
                ui.painter().rect_filled(cr, 13.0, if h.banner.is_some() { Color32::from_black_alpha(120) } else { ds::veil(18) });
                icons::paint_at(ui.painter(), pos2(cr.left() + 14.0, my), 13.0, *ic, fade(ds::text().gamma_multiply(0.8)));
                let g = kit::galley(ui, text, ds::small(), ds::text(), 200.0);
                ui.painter().galley_with_override_text_color(pos2(cr.left() + 26.0, my - g.size().y / 2.0), g, fade(ds::text()));
                x = cr.right() + ds::S2;
            }
            y += 28.0;
        }

        // ---- eylemler: ortalı ----
        y += 14.0;
        let cy = y + 28.0;
        let mut items: Vec<f32> = Vec::new();
        if h.playable {
            items.push(56.0);
            items.push(44.0);
        }
        if h.saved.is_some() {
            items.push(44.0);
        }
        let pill_w = h.pill.map(|(text, _, _)| kit::galley(ui, text, ds::title_bold(), ds::text(), 200.0).size().x + 54.0);
        if let Some(pw) = pill_w {
            items.push(pw);
        }
        if h.radio {
            items.push(44.0);
        }
        items.push(44.0);
        let gap = ds::S2;
        let row_w: f32 = items.iter().sum::<f32>() + gap * (items.len() as f32 - 1.0);
        let mut ax = cx - row_w / 2.0;
        let mut out = HeroOut { play: false, shuffle: false, save: false, pill: false, radio: false, route: clicked, menu: ui.interact(Rect::NOTHING, ui.make_persistent_id(("sahne-bos", h.salt)), Sense::hover()), tools: None, cover_edit, pin: false };
        if h.playable {
            out.play = button::play_fab(ui, pos2(ax + 28.0, cy), 56.0, ("sahne-oynat", h.salt), h.playing, if h.playing { t!("sayfalar.duraklat") } else { t!("sayfalar.cal") }).clicked();
            ax += 56.0 + gap;
            let sh = Rect::from_min_size(pos2(ax, cy - 22.0), Vec2::splat(44.0));
            out.shuffle = IconButton::new(Icon::Shuffle, t!("sahne.karistir")).fg(ds::text()).glyph(24.0).id(("sahne-karistir", h.salt)).show(ui, sh).clicked();
            ax += 44.0 + gap;
        }
        if let Some(sv) = h.saved {
            let hr = Rect::from_center_size(pos2(ax + 22.0, cy), Vec2::splat(30.0));
            out.save = button::heart(ui, hr, ("sahne-kaydet", h.salt), sv).clicked();
            ax += 44.0 + gap;
        }
        if let (Some((text, icon, tip)), Some(pw)) = (h.pill, pill_w) {
            let (_, resp) = button::pill(ui, pos2(ax, cy), Align2::LEFT_CENTER, ("sahne-hap", h.salt), text, Some(icon));
            out.pill = resp.on_hover_text(tip).clicked();
            ax += pw + gap;
        }
        if h.radio {
            let rr = Rect::from_min_size(pos2(ax, cy - 22.0), Vec2::splat(44.0));
            out.radio = IconButton::new(Icon::Radio, t!("sayfalar.radyo")).fg(ds::text()).glyph(24.0).id(("sahne-radyo", h.salt)).show(ui, rr).clicked();
            ax += 44.0 + gap;
        }
        let m = Rect::from_min_size(pos2(ax, cy - 22.0), Vec2::splat(44.0));
        out.menu = IconButton::new(Icon::Dots, t!("sahne.diger")).fg(ds::text()).glyph(26.0).id(("sahne-menu", h.salt)).show(ui, m);
        ui.add_space(ds::S4);
        out
    }

    /// Liste içi süzgeç kutusu (sağa yaslı). Metin `self.filter`'da.
    pub(crate) fn filter_box(&mut self, ui: &mut egui::Ui, right_center: egui::Pos2, width: f32) {
        let rect = Align2::RIGHT_CENTER.anchor_size(right_center, vec2(width, 36.0));
        ui.painter().rect_filled(rect, ds::r_s(), ds::item());
        icons::paint_at(ui.painter(), pos2(rect.left() + 18.0, rect.center().y), 16.0, Icon::Search, ds::text2());
        let edit = egui::TextEdit::singleline(&mut self.filter)
            .frame(egui::Frame::NONE)
            .font(ds::body())
            .align(egui::Align2::LEFT_CENTER)
            .hint_text(egui::RichText::new(t!("sahne.listede_ara")).color(ds::text2()));
        let r = kit::put(ui, "liste-suzgec", Rect::from_min_max(pos2(rect.left() + 34.0, rect.top()), pos2(rect.right() - 8.0, rect.bottom())), edit);
        kit::label(&r, egui::Role::TextInput, t!("sahne.listede_ara"));
        // ⌘F / Ctrl+F: bu sayfada liste içi arama.
        if std::mem::take(&mut self.find_focus) {
            r.request_focus();
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !self.filter.trim().is_empty() {
            self.filter_play = true;
        }
        if r.has_focus() {
            ui.painter().rect_stroke(rect, ds::r_s(), egui::Stroke::new(1.0, ds::text3()), egui::StrokeKind::Inside);
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.filter.clear();
                r.surrender_focus();
            }
        }
    }
}

/// "12 parça" (İngilizcede tekil/çoğul ayrı: "1 track", "12 tracks").
pub(crate) fn n_tracks(n: usize) -> String {
    if n == 1 { t!("sayfalar.parca_bir").to_string() } else { t!("sayfalar.parca", n = n) }
}

/// "18 liste".
pub(crate) fn n_lists(n: usize) -> String {
    t!("chill.liste_sayisi", n = n)
}

/// "12 bölüm" (podcast).
pub(crate) fn n_episodes(n: usize) -> String {
    if n == 1 { t!("sayfalar.bolum_bir").to_string() } else { t!("sayfalar.bolum", n = n) }
}

/// "1,2 B takipçi".
pub(crate) fn n_followers(n: u64) -> String {
    if n == 1 { t!("sayfalar.takipci_bir").to_string() } else { t!("sayfalar.takipci", n = super::data::compact(n)) }
}

/// Fotoğraf yokken: adın baş harfi, koyu dairede.
pub(crate) fn initial_tile(ui: &egui::Ui, rect: Rect, name: &str) {
    let r = rect.width() / 2.0;
    ui.painter().circle_filled(rect.center(), r, ds::well());
    let ch: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into());
    kit::text(ui, rect.center(), Align2::CENTER_CENTER, &ch, crate::fonts::bold(r * 0.9), ds::text2(), r * 2.0);
}

/// Geliştirme: `SOUNDIFY_SCROLL=<nokta>` sayfayı o konuma kaydırır (ekran görüntüsünde
/// sayfanın altını görmek için).
pub(crate) fn dev_scroll(area: egui::ScrollArea) -> egui::ScrollArea {
    match std::env::var("SOUNDIFY_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
        Some(y) => area.vertical_scroll_offset(y),
        None => area,
    }
}

/// Sayfa gövdesi: dikey kaydırma, altta nefes payı. Kaydırma konumu üst çubuğa bildirilir.
pub(crate) fn scroll<R>(ui: &mut egui::Ui, id: impl egui::AsIdSalt, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let out = dev_scroll(egui::ScrollArea::vertical()).id_salt(id).auto_shrink(false).show(ui, |ui| {
        let r = add(ui);
        ui.add_space(ds::S8 + ds::bottom_inset(ui.ctx()));
        r
    });
    note_scroll(ui.ctx(), out.state.clamped_offset().y);
    out.inner
}

/// `scroll` gibi, ama içerik görünen alanı da alır (uzun parça listeleri yalnız görünen satırları
/// çizsin diye).
pub(crate) fn scroll_vp<R>(ui: &mut egui::Ui, id: impl egui::AsIdSalt, add: impl FnOnce(&mut egui::Ui, egui::Rect) -> R) -> R {
    let out = dev_scroll(egui::ScrollArea::vertical()).id_salt(id).auto_shrink(false).show_viewport(ui, |ui, vp| {
        let r = add(ui, vp);
        ui.add_space(ds::S8 + ds::bottom_inset(ui.ctx()));
        r
    });
    note_scroll(ui.ctx(), out.state.clamped_offset().y);
    out.inner
}

const SCROLL_KEY: &str = "sayfa-kaydirma";
const TITLE_KEY: &str = "sayfa-basligi";
/// Son karede bildirilen kaydırma (her karede silinmez).
const LAST_SCROLL_KEY: &str = "sayfa-kaydirma-son";

/// Sayfanın ne kadar kaydırıldığı (üst çubuk zemini ve küçülen başlık için).
pub(crate) fn note_scroll(ctx: &egui::Context, y: f32) {
    let y = y.max(0.0);
    // Kabuk her karede SCROLL_KEY'i sıfırlıyor (`clear_page_marks`); kaydırmanın gerçekten oynayıp
    // oynamadığı ancak silinmeyen bir önceki değerle karşılaştırılarak anlaşılır. (0.2.11'de sıfırlanan
    // değerle karşılaştırılıyordu: aşağı kaydırılmış her sayfa "kayıyor" sayılıp telefonda bütün
    // dokunuşlar yutuluyordu.)
    let last: Option<f32> = ctx.data(|d| d.get_temp(egui::Id::NULL.with(LAST_SCROLL_KEY)));
    if last.is_some_and(|l| (l - y).abs() > 0.5) {
        crate::ui::touch::note_scroll_moved(ctx);
    }
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::NULL.with(SCROLL_KEY), y);
        d.insert_temp(egui::Id::NULL.with(LAST_SCROLL_KEY), y);
    });
}

pub(crate) fn page_scroll(ctx: &egui::Context) -> f32 {
    ctx.data(|d| d.get_temp(egui::Id::NULL.with(SCROLL_KEY))).unwrap_or(0.0)
}

/// Başlık kartı ekrandan çıkınca üst çubukta gösterilecek ad (sayfa yazar, kabuk okur).
pub(crate) fn note_title(ctx: &egui::Context, title: &str, bottom: f32) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with(TITLE_KEY), (title.to_string(), bottom)));
}

pub(crate) fn page_title_after(ctx: &egui::Context) -> Option<(String, f32)> {
    ctx.data(|d| d.get_temp(egui::Id::NULL.with(TITLE_KEY)))
}

pub(crate) fn clear_page_marks(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::NULL.with(SCROLL_KEY), 0.0f32);
        d.remove::<(String, f32)>(egui::Id::NULL.with(TITLE_KEY));
    });
}
