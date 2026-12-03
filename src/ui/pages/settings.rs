//! Ayarlar: gruplanmış satırlar (başlık + açıklama solda, denetim sağda). Hesaplar, çalma,
//! arayüz, depolama, klavye kısayolları, hakkında. Her denetim gerçek bir ayarı değiştirir ve
//! kalıcıdır.

use eframe::egui::{self, Align2, CornerRadius, Rect, pos2, vec2};

use super::scroll;
use crate::{
    engine::{Cmd, Conn},
    icons::{self, Icon},
    model::{ListId, Source},
    ui::{
        App, ds, images,
        actions::SLEEP_CHOICES,
        kit::{
            self, button,
            dialog::{Confirmed, Dialog},
            menu, slider,
        },
    },
};

/// Grup içindeki satırın yeri: köşe yuvarlatması ve ayırıcı çizgi için.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Pos {
    First,
    Middle,
    Last,
    Only,
}

fn pos_of(i: usize, n: usize) -> Pos {
    match (i, n) {
        (_, 1) => Pos::Only,
        (0, _) => Pos::First,
        (i, n) if i + 1 == n => Pos::Last,
        _ => Pos::Middle,
    }
}

const W_MAX: f32 = 820.0;

/// Kapak önbelleği sınırları (MB).
const CACHE_LIMITS: [u64; 5] = [50, 100, 250, 500, 1000];
/// Arayüz ölçeği seçenekleri.
const ZOOMS: [f32; 4] = [0.9, 1.0, 1.1, 1.25];

/// Bu cihazda gösterilen kategoriler: telefonda klavye kısayolları yok; sesten söz yalnız onun
/// sürümünde.
pub(crate) fn sections() -> impl Iterator<Item = (&'static str, Icon)> {
    SECTIONS.into_iter().filter(|(id, _)| !(ds::TOUCH && (*id == "kisayollar" || *id == "baslangic")) && !(*id == "sesten" && !crate::transcribe::available()))
}

/// Kategoriler (soldaki liste): (kimlik, simge); adı `section_label` verir (seçili dilde).
pub(crate) const SECTIONS: [(&str, Icon); 14] = [
    ("hesaplar", Icon::User),
    ("calma", Icon::Play),
    ("baslangic", Icon::Rocket),
    ("esitleyici", Icon::Equalizer),
    ("kalite", Icon::Waveform),
    ("sesten", Icon::Microphone),
    ("arayuz", Icon::Palette),
    ("performans", Icon::Cpu),
    ("eklentiler", Icon::Lightning),
    ("oneriler", Icon::Sparkle),
    ("gizlilik", Icon::Lock),
    ("depolama", Icon::Folder),
    ("kisayollar", Icon::Keyboard),
    ("hakkinda", Icon::Info),
];

/// Kategorinin seçili dildeki adı.
pub(crate) fn section_label(id: &'static str) -> &'static str {
    match id {
        "hesaplar" => t!("ayarlar.hesaplar"),
        "calma" => t!("ayarlar.calma"),
        "baslangic" => t!("baslangic.baslik"),
        "esitleyici" => t!("ayarlar.ekolayzer"),
        "kalite" => t!("ayarlar.ses_kalitesi"),
        "sesten" => t!("sozler.sesten_baslik"),
        "arayuz" => t!("ayarlar.gorunum"),
        "performans" => t!("ayarlar.performans"),
        "eklentiler" => t!("eklenti.baslik"),
        "oneriler" => t!("ayarlar.oneriler"),
        "gizlilik" => t!("ayarlar.gizlilik"),
        "depolama" => t!("ayarlar.depolama"),
        "kisayollar" => t!("ayarlar.kisayollar"),
        "hakkinda" => t!("ayarlar.hakkinda"),
        other => other,
    }
}

/// Ekolayzer hazır ayarının seçili dildeki adı. Kayıtlı ad (`dsp::PRESETS`, ayarlarda saklanan
/// `preset`) Türkçe kimlik olarak kalır; yalnız gösterilirken çevrilir.
fn preset_label(name: &str) -> &str {
    match name {
        "Düz" => t!("ayarlar.eq_duz"),
        "Bas güçlendir" => t!("ayarlar.eq_bas_guclendir"),
        "Bas azalt" => t!("ayarlar.eq_bas_azalt"),
        "Tiz güçlendir" => t!("ayarlar.eq_tiz_guclendir"),
        "Vokal" => t!("ayarlar.eq_vokal"),
        "Elektronik" => t!("ayarlar.eq_elektronik"),
        "Akustik" => t!("ayarlar.eq_akustik"),
        "Gece (kısık seste net)" => t!("ayarlar.eq_gece"),
        "Kulaklık yükü" => t!("ayarlar.eq_kulaklik"),
        "Özel" => t!("ayarlar.eq_ozel"),
        other => other,
    }
}

thread_local! {
    /// Ayarlarda arama: sorgu ve henüz çizilmemiş grup başlığı. Arama sürerken bütün
    /// kategoriler çizilir; satırlar başlık/açıklamaya göre süzülür, grubun başlığı ilk eşleşen
    /// satırla birlikte çıkar.
    static FILTER: std::cell::RefCell<(String, Option<String>, usize)> = const { std::cell::RefCell::new((String::new(), None, 0)) };
}

/// Dikey bant kaydırıcısı: değer (dB) çubuğun yüksekliğinde; sürükle, çift tıkla sıfırla,
/// tekerlekle ±0.5 dB. Değişen değeri döner.
fn vslider(ui: &egui::Ui, track: Rect, id: impl egui::AsIdSalt, db: f32, y_of: impl Fn(f32) -> f32, accent: egui::Color32) -> Option<f32> {
    let resp = ui.interact(track.expand2(vec2(6.0, 8.0)), ui.make_persistent_id(("dikey", id)), egui::Sense::click_and_drag());
    kit::label(&resp, egui::Role::Slider, &format!("{db:+.1} dB"));
    let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.dragged(), ds::FAST);
    let x = track.center().x;
    let zero = y_of(0.0);
    let y = y_of(db);
    ui.painter().line_segment([pos2(x, track.top()), pos2(x, track.bottom())], egui::Stroke::new(3.0, ds::track()));
    ui.painter().line_segment([pos2(x, zero), pos2(x, y)], egui::Stroke::new(3.0, accent));
    let r = 7.0 + 2.0 * hover;
    ui.painter().circle_filled(pos2(x, y), r, egui::Color32::WHITE);
    if hover > 0.01 {
        crate::ui::kit::slider::bubble(ui, pos2(x, y - r - 2.0), &format!("{db:+.1} dB"));
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    let max = crate::dsp::MAX_DB;
    if resp.double_clicked() {
        return Some(0.0);
    }
    if (resp.dragged() || resp.clicked())
        && let Some(p) = resp.interact_pointer_pos()
    {
        let v = egui::remap_clamp(p.y, track.bottom()..=track.top(), -max..=max);
        return Some((v * 2.0).round() / 2.0);
    }
    if resp.hovered() {
        let d = ui.input(|i| i.smooth_scroll_delta.y);
        if d.abs() > 0.5 {
            return Some((db + d.signum() * 0.5).clamp(-max, max));
        }
    }
    None
}

impl App {
    pub(crate) fn settings_page(&mut self, ui: &mut egui::Ui) {
        if let Some(a) = self.settings_anchor.take() {
            self.settings_cat = a;
            self.settings_query.clear();
            self.settings_detail = true;
        }
        if ds::phone() {
            return self.settings_phone(ui);
        }
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, egui::Sense::hover());
        let wide = area.width() >= 860.0;
        let side_w: f32 = if wide { 232.0 } else { 0.0 };
        // ---- sol: başlık, arama, kategoriler ----
        let side = Rect::from_min_size(area.min, vec2(if wide { side_w } else { area.width() }, area.height()));
        let mut y = side.top() + ds::S2;
        // Chill Vibes: büyük başlık, beyaz arama, kayan seçim kartlı kategoriler.
        let chill = crate::ui::chill::active();
        // Telefonda başlık üst çubukta.
        if !ds::phone() {
            let font = if chill { crate::fonts::bold(34.0) } else { ds::h1() };
            kit::text(ui, pos2(side.left(), y + 18.0), Align2::LEFT_CENTER, t!("ayarlar.baslik"), font, ds::text(), side.width());
            y += if chill { 60.0 } else { 52.0 };
        }
        let search = Rect::from_min_size(pos2(side.left(), y), vec2(if wide { side_w - ds::S4 } else { area.width().min(420.0) }, if chill { 42.0 } else { 38.0 }));
        if chill {
            ui.painter().rect_filled(search, 12.0, egui::Color32::from_white_alpha(200));
        } else {
            ui.painter().rect_filled(search, ds::r_s(), ds::item());
        }
        icons::paint_at(ui.painter(), pos2(search.left() + 18.0, search.center().y), 15.0, Icon::Search, ds::text2());
        let edit = egui::TextEdit::singleline(&mut self.settings_query).frame(egui::Frame::NONE).font(ds::body()).align(Align2::LEFT_CENTER).hint_text(egui::RichText::new(t!("ayarlar.ara")).color(ds::text3()));
        let r = kit::put(ui, "ayar-ara", Rect::from_min_max(pos2(search.left() + 34.0, search.top()), pos2(search.right() - 8.0, search.bottom())), edit);
        kit::label(&r, egui::Role::TextInput, t!("ayarlar.ara"));
        if r.has_focus() {
            ui.painter().rect_stroke(search, ds::r_s(), egui::Stroke::new(1.0, ds::text3()), egui::StrokeKind::Inside);
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.settings_query.clear();
            }
        }
        y = search.bottom() + ds::S3;
        let query = self.settings_query.trim().to_lowercase();
        let cat_h = if chill { 46.0 } else { 40.0 };
        if wide && chill {
            // Seçili kategorinin beyaz kartı satırlar arasında kayar.
            let list: Vec<(&'static str, Icon)> = sections().collect();
            let sel = list.iter().position(|(id, _)| query.is_empty() && self.settings_cat == *id);
            let row_at = |i: usize| Rect::from_min_size(pos2(side.left() - ds::S2, y + i as f32 * (cat_h + 2.0)), vec2(side_w - ds::S2, cat_h));
            if let Some(i) = sel {
                let secs = if ds::reduced(ui.ctx()) { 0.0 } else { 0.22 };
                let ty = ui.ctx().animate_value_with_time(egui::Id::NULL.with("chill-ayar-secili"), row_at(i).top(), secs);
                let band = Rect::from_min_size(pos2(row_at(i).left(), ty), row_at(i).size());
                kit::shadow(ui, band, 14.0, 14, [0, 4], egui::Color32::from_black_alpha(18));
                ui.painter().rect_filled(band, 14.0, egui::Color32::WHITE);
            }
            let stops = crate::ui::chill::prefs::get().accent.stops(None);
            for (i, (id, icon)) in list.into_iter().enumerate() {
                let label = section_label(id);
                let row = row_at(i);
                let on = sel == Some(i);
                let resp = kit::click(ui, row, ("ayar-kategori", id), label);
                let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() && !on, ds::FAST);
                if hv > 0.0 {
                    ui.painter().rect_filled(row, 14.0, egui::Color32::from_white_alpha((110.0 * hv) as u8));
                }
                let on_k = ds::anim(ui.ctx(), resp.id.with("on"), on, ds::MED);
                let ib = Rect::from_center_size(pos2(row.left() + 26.0, row.center().y), vec2(30.0, 30.0));
                ui.painter().rect_filled(ib, 9.0, crate::ui::chill::spec::PILL);
                if on_k > 0.01 {
                    kit::round_gradient(ui, ib.shrink(15.0 * (1.0 - on_k)), 9.0, stops[0], stops[2], true);
                }
                icons::paint_at(ui.painter(), ib.center(), 16.0, icon, ds::mix(egui::Color32::from_rgb(60, 58, 66), egui::Color32::WHITE, on_k));
                let font = if on { crate::fonts::bold(16.0) } else { crate::fonts::regular(16.0) };
                kit::text(ui, pos2(row.left() + 52.0 + 2.0 * hv, row.center().y), Align2::LEFT_CENTER, label, font, ds::text(), row.width() - 60.0);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.settings_cat = id;
                    self.settings_query.clear();
                }
            }
        } else if wide {
            for (id, icon) in sections() {
                let label = section_label(id);
                let row = Rect::from_min_size(pos2(side.left() - ds::S2, y), vec2(side_w - ds::S2, cat_h));
                let on = query.is_empty() && self.settings_cat == id;
                let resp = kit::click(ui, row, ("ayar-kategori", id), label);
                let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
                if on || hv > 0.0 {
                    ui.painter().rect_filled(row, ds::r_s(), if on { ds::active() } else { kit::with_alpha(ds::active(), (170.0 * hv) as u8) });
                }
                let ib = Rect::from_center_size(pos2(row.left() + 24.0, row.center().y), vec2(28.0, 28.0));
                ui.painter().rect_filled(ib, 8.0, if on { ds::green() } else { ds::well() });
                icons::paint_at(ui.painter(), ib.center(), 16.0, icon, if on { ds::on_accent() } else { ds::icon_color() });
                kit::text(ui, pos2(row.left() + 48.0, row.center().y), Align2::LEFT_CENTER, label, if on { ds::title_bold() } else { ds::title() }, ds::text(), row.width() - 56.0);
                if resp.clicked() {
                    self.settings_cat = id;
                    self.settings_query.clear();
                }
                y += cat_h + 2.0;
            }
        }
        // ---- sağ: seçili kategori (ya da arama sonuçları) ----
        let content = if wide {
            Rect::from_min_max(pos2(area.left() + side_w + ds::S4, area.top()), area.max)
        } else {
            // Dar pencerede kategoriler aramanın altında yatay çipler (sarar).
            let mut x = area.left();
            for (id, _) in sections() {
                let label = section_label(id);
                let g = kit::galley(ui, label, ds::body(), ds::text(), 200.0);
                if x + g.size().x + 28.0 > area.right() {
                    x = area.left();
                    y += 40.0;
                }
                let (r, clicked) = button::chip(ui, pos2(x, y), ("ayar-bolum", id), label, query.is_empty() && self.settings_cat == id);
                if clicked {
                    self.settings_cat = id;
                    self.settings_query.clear();
                }
                x = r.right() + ds::S2;
            }
            Rect::from_min_max(pos2(area.left(), y + 44.0), area.max)
        };
        self.settings_body(ui, content, query);
    }

    /// Telefonda ayarlar iki katlı: önce arama kutusu ve kategori listesi (masaüstündeki renkli
    /// simge kutularıyla, tek kartta); dokununca kategorinin kendi sayfası (üst çubukta geri ve
    /// kategori adı). Arama yazılınca bütün kategorilerdeki eşleşen satırlar.
    fn settings_phone(&mut self, ui: &mut egui::Ui) {
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, egui::Sense::hover());
        let query = self.settings_query.trim().to_lowercase();
        if self.settings_detail && query.is_empty() {
            return self.settings_body(ui, area, query);
        }
        let mut y = area.top() + ds::S1;
        let search = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), 44.0));
        ui.painter().rect_filled(search, ds::r_m(), ds::item());
        icons::paint_at(ui.painter(), pos2(search.left() + 20.0, search.center().y), 18.0, Icon::Search, ds::text2());
        let edit = egui::TextEdit::singleline(&mut self.settings_query).frame(egui::Frame::NONE).font(ds::title()).align(Align2::LEFT_CENTER).hint_text(egui::RichText::new(t!("ayarlar.ara")).color(ds::text3()));
        let r = kit::put(ui, "ayar-ara", Rect::from_min_max(pos2(search.left() + 40.0, search.top()), pos2(search.right() - 10.0, search.bottom())), edit);
        kit::label(&r, egui::Role::TextInput, t!("ayarlar.ara"));
        y = search.bottom() + ds::S4;
        let content = Rect::from_min_max(pos2(area.left(), y), area.max);
        if !query.is_empty() {
            return self.settings_body(ui, content, query);
        }
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("ayar-kategoriler").max_rect(content).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(content.intersect(ui.clip_rect()));
        scroll(&mut child, "ayar-kategoriler", |ui| {
            let w = ui.available_width();
            let list: Vec<(&'static str, Icon)> = sections().collect();
            let n = list.len();
            let row_h = 58.0;
            let card = kit::space(ui, vec2(w, row_h * n as f32));
            ui.painter().rect_filled(card, ds::r_l(), ds::surface());
            for (i, (id, icon)) in list.into_iter().enumerate() {
                let r = Rect::from_min_size(pos2(card.left(), card.top() + i as f32 * row_h), vec2(w, row_h));
                let label = section_label(id);
                let resp = kit::click(ui, r, ("ayar-kategori", id), label);
                let press = ds::anim(ui.ctx(), resp.id.with("bas"), resp.is_pointer_button_down_on(), ds::FAST);
                if press > 0.0 {
                    let k = ds::r_l() as u8;
                    let cr = match (i == 0, i + 1 == n) {
                        (true, true) => CornerRadius::same(k),
                        (true, false) => CornerRadius { nw: k, ne: k, sw: 0, se: 0 },
                        (false, true) => CornerRadius { nw: 0, ne: 0, sw: k, se: k },
                        _ => CornerRadius::ZERO,
                    };
                    ui.painter().rect_filled(r, cr, kit::with_alpha(ds::active(), (255.0 * press) as u8));
                }
                if i > 0 {
                    ui.painter().line_segment([pos2(r.left() + 62.0, r.top()), pos2(r.right(), r.top())], egui::Stroke::new(1.0, ds::divider()));
                }
                let ib = Rect::from_center_size(pos2(r.left() + 32.0, r.center().y), vec2(32.0, 32.0));
                ui.painter().rect_filled(ib, 9.0, kit::with_alpha(ds::green(), 40));
                icons::paint_at(ui.painter(), ib.center(), 18.0, icon, ds::green());
                kit::text(ui, pos2(r.left() + 62.0, r.center().y), Align2::LEFT_CENTER, label, ds::title(), ds::text(), w - 100.0);
                icons::paint_at(ui.painter(), pos2(r.right() - 22.0, r.center().y), 16.0, Icon::ChevronRight, ds::text3());
                if resp.clicked() {
                    self.settings_cat = id;
                    self.settings_detail = true;
                }
            }
            ui.add_space(ds::S8 + ds::bottom_inset(ui.ctx()));
        });
    }

    /// Seçili kategorinin (ya da arama sonuçlarının) satırları `content` alanında.
    fn settings_body(&mut self, ui: &mut egui::Ui, content: Rect, query: String) {
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("ayar-icerik").max_rect(content).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(content.intersect(ui.clip_rect()));
        let cat = self.settings_cat;
        FILTER.with(|f| *f.borrow_mut() = (query.clone(), None, 0));
        scroll(&mut child, ("ayarlar", cat, query.is_empty()), |ui| {
            let w = ui.available_width().min(W_MAX);
            let all = !query.is_empty();
            let show = |id: &str| all || cat == id;
            if show("hesaplar") {
                self.settings_accounts(ui, w);
            }
            if show("calma") {
                self.settings_playback(ui, w);
            }
            if show("baslangic") && !ds::TOUCH {
                self.settings_startup(ui, w);
            }
            if show("esitleyici") {
                self.settings_eq(ui, w);
            }
            if show("kalite") {
                self.settings_quality(ui, w);
            }
            if show("sesten") && crate::transcribe::available() {
                self.settings_listen(ui, w);
            }
            if show("arayuz") {
                self.settings_interface(ui, w);
                if crate::ui::chill::active() {
                    self.settings_chill(ui, w);
                }
            }
            if show("performans") {
                self.settings_performance(ui, w);
            }
            if show("eklentiler") {
                self.settings_extensions(ui, w);
            }
            if show("oneriler") {
                self.settings_recs(ui, w);
            }
            if show("gizlilik") {
                self.settings_privacy(ui, w);
            }
            if show("depolama") {
                self.settings_storage(ui, w);
            }
            if show("kisayollar") && !ds::TOUCH {
                self.settings_shortcuts(ui, w);
            }
            if show("hakkinda") {
                self.settings_about(ui, w);
            }
            if all && FILTER.with(|f| f.borrow().2) == 0 {
                ui.add_space(ds::S8);
                let r = kit::space(ui, vec2(w, 40.0));
                kit::text(ui, r.left_center(), Align2::LEFT_CENTER, &t!("ayarlar.eslesme_yok", sorgu = self.settings_query.trim()), ds::body(), ds::text2(), w);
            }
        });
        FILTER.with(|f| *f.borrow_mut() = (String::new(), None, 0));
    }

    /// Tema kartları (önizlemeli), vurgu rengi, yoğunluk ve kendi tema dosyaların.
    fn settings_themes(&mut self, ui: &mut egui::Ui, w: f32) {
        // Kartlar: Otomatik (Gece/Gündüz sistemle), sonra bütün temalar.
        let mut cards: Vec<(crate::ui::ThemePref, String)> = vec![(crate::ui::ThemePref::System, t!("tema.otomatik").to_string())];
        for t in &self.themes {
            let pref = match t.id.as_str() {
                crate::ui::theme::GECE => crate::ui::ThemePref::Dark,
                crate::ui::theme::GUNDUZ => crate::ui::ThemePref::Light,
                id => crate::ui::ThemePref::Named(id.to_string()),
            };
            cards.push((pref, t.name.clone()));
        }
        const CW: f32 = 148.0;
        const CH: f32 = 112.0;
        const GAP: f32 = 12.0;
        let inner = w - 36.0;
        let cols = (((inner + GAP) / (CW + GAP)).floor() as usize).max(1);
        let rows = cards.len().div_ceil(cols);
        let grid_h = rows as f32 * (CH + GAP) - GAP;
        let cur = self.theme_pref.clone();
        let shown = self.theme_pref.resolve(ui.ctx(), &self.themes).name.clone();
        row_block(self, ui, w, Pos::Middle, t!("ayarlar.tema"), &t!("tema.aciklama", ad = shown), grid_h, |app, ui, area| {
            let cw = ((area.width() + GAP) / cols as f32 - GAP).min(CW + 40.0);
            for (i, (pref, name)) in cards.iter().enumerate() {
                let (c, r) = (i % cols, i / cols);
                let rect = Rect::from_min_size(pos2(area.left() + c as f32 * (cw + GAP), area.top() + r as f32 * (CH + GAP)), vec2(cw, CH));
                let resp = kit::click(ui, rect, ("tema-kart", i), name);
                let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
                let prev = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - 30.0));
                let p = ui.painter();
                match pref {
                    crate::ui::ThemePref::System => {
                        let night = crate::ui::theme::builtin(crate::ui::theme::GECE);
                        let day = crate::ui::theme::builtin(crate::ui::theme::GUNDUZ);
                        let half = Rect::from_min_max(prev.min, pos2(prev.center().x, prev.bottom()));
                        theme_preview(&p.with_clip_rect(half.intersect(ui.clip_rect())), prev, &night);
                        let other = Rect::from_min_max(pos2(prev.center().x, prev.top()), prev.max);
                        theme_preview(&p.with_clip_rect(other.intersect(ui.clip_rect())), prev, &day);
                    }
                    _ => {
                        let t = pref.resolve(ui.ctx(), &app.themes);
                        theme_preview(p, prev, t);
                    }
                }
                let sel = *pref == cur;
                let stroke = if sel { egui::Stroke::new(2.0, ds::green()) } else { egui::Stroke::new(1.0, ds::mix(ds::border(), ds::text3(), hover)) };
                p.rect_stroke(prev, 10.0, stroke, egui::StrokeKind::Outside);
                kit::text(ui, pos2(rect.left() + 2.0, rect.bottom() - 12.0), Align2::LEFT_CENTER, name, ds::small(), if sel { ds::text() } else { ds::text2() }, cw - 24.0);
                if sel {
                    icons::paint_at(ui.painter(), pos2(rect.right() - 8.0, rect.bottom() - 12.0), 14.0, Icon::Check, ds::green());
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    let ctx = ui.ctx().clone();
                    app.set_theme_pref(&ctx, pref.clone());
                }
            }
        });
        // Vurgu: tema varsayılanı, kapaktan ya da hazır/özel renk.
        let accent = self.accent_pref;
        row_block(self, ui, w, Pos::Middle, t!("tema.vurgu"), t!("tema.vurgu_aciklama"), 32.0, |app, ui, area| {
            use crate::ui::theme::{ACCENTS, AccentPref};
            let mut x = area.left();
            for (key, label, pref) in [("tema", t!("tema.vurgu_tema"), AccentPref::Theme), ("kapak", t!("tema.vurgu_kapak"), AccentPref::Cover)] {
                let (r, clicked) = button::chip(ui, pos2(x, area.top()), ("vurgu", key), label, accent == pref);
                if clicked {
                    let ctx = ui.ctx().clone();
                    app.set_accent_pref(&ctx, pref);
                }
                x = r.right() + ds::S2;
            }
            x += ds::S2;
            for (i, c) in ACCENTS.iter().enumerate() {
                let center = pos2(x + 14.0, area.top() + 16.0);
                let r = Rect::from_center_size(center, vec2(28.0, 28.0));
                let resp = kit::click(ui, r, ("vurgu-renk", i), &crate::ui::theme::hex(*c));
                let sel = accent == AccentPref::Fixed(*c);
                let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
                ui.painter().circle_filled(center, 11.0 + hover, *c);
                if sel {
                    ui.painter().circle_stroke(center, 14.5, egui::Stroke::new(2.0, ds::text()));
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    let ctx = ui.ctx().clone();
                    app.set_accent_pref(&ctx, AccentPref::Fixed(*c));
                }
                x += 34.0;
            }
            // Özel renk: hazır renklerle aynı yuvarlak göz, üstünde palet simgesi. Eskiden
            // egui'nin dört köşe düğmesi `ui.put` ile konuyordu; hem sıraya oturmuyor hem de
            // akış imlecini geri çekip sonraki ayar satırını üstüne bindiriyordu.
            let custom = match accent {
                AccentPref::Fixed(c) if !ACCENTS.contains(&c) => Some(c),
                _ => None,
            };
            let mut c = custom.unwrap_or_else(ds::green);
            let center = pos2(x + 14.0, area.top() + 16.0);
            let r = Rect::from_center_size(center, vec2(28.0, 28.0));
            let resp = kit::click(ui, r, "vurgu-ozel", t!("tema.vurgu_ozel")).on_hover_cursor(egui::CursorIcon::PointingHand);
            let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            ui.painter().circle_filled(center, 11.0 + hover, c);
            icons::paint_at(ui.painter(), center, 14.0, Icon::Palette, crate::ui::theme::on(c));
            if custom.is_some() {
                ui.painter().circle_stroke(center, 14.5, egui::Stroke::new(2.0, ds::text()));
            }
            let picked = crate::ui::kit::menu::animated(egui::Popup::menu(&resp), &resp, |ui| {
                ui.set_min_width(240.0);
                egui::color_picker::color_picker_color32(ui, &mut c, egui::color_picker::Alpha::Opaque)
            });
            if picked == Some(true) {
                let ctx = ui.ctx().clone();
                app.set_accent_pref(&ctx, AccentPref::Fixed(c));
            }
        });
        let density = self.density_pref;
        row(self, ui, w, Pos::Middle, 84.0, t!("tema.yogunluk"), t!("tema.yogunluk_aciklama"), |app, ui, ctrl| {
            use crate::ui::theme::Density;
            let opts = [(None, t!("tema.vurgu_tema")), (Some(Density::Comfortable), t!("tema.rahat")), (Some(Density::Compact), t!("tema.sik"))];
            if let Some(d) = chips(ui, ctrl, "yogunluk", &opts, density) {
                let ctx = ui.ctx().clone();
                app.set_density_pref(&ctx, d);
            }
        });
        // Ana sayfa rafları: göster/gizle, sırala.
        use crate::ui::pages::home::{shelf_kv, shelf_order};
        let order = shelf_order(self.engine.db.get("ana_raflar").ok().flatten().as_deref());
        const RH: f32 = 40.0;
        row_block(self, ui, w, Pos::Middle, t!("ana.raflar"), t!("ana.raflar_aciklama"), order.len() as f32 * RH, |app, ui, area| {
            let mut next = order.clone();
            let mut changed = false;
            for (i, (shelf, on)) in order.iter().enumerate() {
                let r = Rect::from_min_size(pos2(area.left(), area.top() + i as f32 * RH), vec2(area.width(), RH));
                if i > 0 {
                    ui.painter().hline(r.x_range(), r.top(), egui::Stroke::new(1.0, ds::divider()));
                }
                kit::text(ui, pos2(r.left(), r.center().y), Align2::LEFT_CENTER, shelf.label(), ds::body(), if *on { ds::text() } else { ds::text3() }, r.width() - 160.0);
                if button::toggle(ui, r, shelf.label(), *on) {
                    next[i].1 = !on;
                    changed = true;
                }
                let up = Rect::from_center_size(pos2(r.right() - 112.0, r.center().y), vec2(28.0, 28.0));
                let down = Rect::from_center_size(pos2(r.right() - 80.0, r.center().y), vec2(28.0, 28.0));
                if button::IconButton::new(Icon::ChevronUp, t!("ana.raf_yukari")).id(("raf-yukari", i)).enabled(i > 0).glyph(16.0).show(ui, up).clicked() {
                    next.swap(i, i - 1);
                    changed = true;
                }
                if button::IconButton::new(Icon::ChevronDown, t!("ana.raf_asagi")).id(("raf-asagi", i)).enabled(i + 1 < order.len()).glyph(16.0).show(ui, down).clicked() {
                    next.swap(i, i + 1);
                    changed = true;
                }
            }
            if changed {
                let _ = app.engine.db.set("ana_raflar", &shelf_kv(&next));
            }
        });
        // Kendi temaların: klasör ve şu anki temadan düzenlenebilir kopya.
        if !ds::phone() {
            let n_user = self.themes.iter().filter(|t| !t.builtin).count();
            let desc = if n_user == 0 { t!("tema.kendi_aciklama").to_string() } else { t!("tema.kendi_sayi", n = n_user).to_string() };
            row(self, ui, w, Pos::Middle, 84.0, t!("tema.kendi"), &desc, |app, ui, ctrl| {
                let (r, b) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "tema-klasor", t!("tema.klasoru_ac"), Some(Icon::Folder));
                if b.clicked() {
                    let dir = crate::ui::theme::user_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    open_folder(&dir);
                }
                let (_, b) = button::pill(ui, pos2(r.left() - ds::S2, ctrl.center().y), Align2::RIGHT_CENTER, "tema-kopya", t!("tema.kopya"), Some(Icon::Plus));
                if b.clicked() {
                    let ctx = ui.ctx().clone();
                    app.copy_current_theme(&ctx);
                }
            });
        }
    }

    /// Şu anki temanın düzenlenebilir kopyasını tema klasörüne yaz, seç ve klasörü göster.
    pub(crate) fn copy_current_theme(&mut self, ctx: &egui::Context) {
        let dir = crate::ui::theme::user_dir();
        let _ = std::fs::create_dir_all(&dir);
        let t = self.theme_pref.resolve(ctx, &self.themes).clone();
        let base: String = t.name.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
        let mut n = 1;
        let path = loop {
            let p = dir.join(format!("{}{}.json", base.trim_matches('-'), if n == 1 { String::new() } else { format!("-{n}") }));
            if !p.exists() {
                break p;
            }
            n += 1;
        };
        match std::fs::write(&path, crate::ui::theme::example(&t)) {
            Ok(()) => {
                self.reload_themes();
                let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                self.set_theme_pref(ctx, crate::ui::ThemePref::Named(format!("dosya:{stem}")));
                self.engine.notify(crate::engine::ToastKind::Success, t!("tema.kopya_tamam", dosya = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()));
                open_folder(&dir);
            }
            Err(e) => self.engine.notify(crate::engine::ToastKind::Error, t!("tema.kopya_hata", hata = e)),
        }
    }

    /// Eklentiler: her biri tek anahtarla açılır; açıkken kendi ayarları ve durumu görünür.
    fn settings_extensions(&mut self, ui: &mut egui::Ui, w: f32) {
        use crate::ext::{self, Status};
        group(ui, t!("eklenti.baslik"));
        let n = ext::ALL.len();
        for (i, id) in ext::ALL.iter().copied().enumerate() {
            // Telefonda masaüstü eklentileri yok.
            if ds::TOUCH && id != ext::LASTFM {
                continue;
            }
            let on = ext::enabled(&self.engine.db, id);
            let (title, about) = ext_text(id);
            let status = if on { self.ext.status(id) } else { Status::Off };
            let desc = match &status {
                Status::Ok(s) if !s.is_empty() => format!("{about}\n{}", t!("eklenti.durum_tamam", ayrinti = s)),
                Status::Working => format!("{about}\n{}", t!("eklenti.durum_baglaniyor")),
                Status::Error(e) => format!("{about}\n{}", t!("eklenti.durum_hata", hata = e)),
                _ => about.to_string(),
            };
            let pos = if i == 0 { Pos::First } else if i + 1 == n && !on { Pos::Last } else { Pos::Middle };
            row_switch(self, ui, w, pos, 92.0, title, &desc, |app, ui, ctrl| {
                if button::toggle(ui, ctrl, title, on) {
                    let _ = app.engine.db.set(&format!("eklenti:{id}"), if on { "0" } else { "1" });
                    app.ext.reconfigure();
                    let ctx = ui.ctx().clone();
                    app.on_extension_toggled(&ctx, id, !on);
                }
            });
            if !on {
                continue;
            }
            match id {
                ext::DISCORD => {
                    row(self, ui, w, Pos::Middle, 76.0, t!("eklenti.discord_kimlik"), t!("eklenti.discord_kimlik_aciklama"), |app, ui, ctrl| {
                        if kv_field(app, ui, ctrl, "eklenti:discord:kimlik", "1234567890", 240.0) {
                            app.ext.reconfigure();
                        }
                    });
                }
                ext::LASTFM => {
                    if crate::ext::lastfm::credentials(&self.engine.db).is_none() || self.engine.db.get("eklenti:lastfm:anahtar").ok().flatten().is_some() {
                        row(self, ui, w, Pos::Middle, 76.0, t!("eklenti.lastfm_anahtar"), t!("eklenti.lastfm_anahtar_aciklama"), |app, ui, ctrl| {
                            let a = Rect::from_min_max(pos2(ctrl.left(), ctrl.top()), pos2(ctrl.center().x - 4.0, ctrl.bottom()));
                            let b = Rect::from_min_max(pos2(ctrl.center().x + 4.0, ctrl.top()), ctrl.max);
                            let c1 = kv_field(app, ui, a, "eklenti:lastfm:anahtar", "API key", a.width());
                            let c2 = kv_field(app, ui, b, "eklenti:lastfm:gizli", "Shared secret", b.width());
                            if c1 || c2 {
                                app.ext.reconfigure();
                            }
                        });
                    }
                    let user = self.engine.db.get("eklenti:lastfm:kullanici").ok().flatten().filter(|u| !u.is_empty());
                    let waiting = self.engine.db.get("eklenti:lastfm:token").ok().flatten().is_some();
                    let desc = match (&user, waiting) {
                        (Some(u), _) => t!("eklenti.lastfm_bagli", kullanici = u).to_string(),
                        (None, true) => t!("eklenti.lastfm_onay_bekliyor").to_string(),
                        (None, false) => t!("eklenti.lastfm_baglan_aciklama").to_string(),
                    };
                    row(self, ui, w, Pos::Middle, 76.0, t!("eklenti.lastfm_hesap"), &desc, |app, ui, ctrl| {
                        let db = app.engine.db.clone();
                        let engine = app.engine.clone();
                        let ctx = ui.ctx().clone();
                        if user.is_some() {
                            if button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "lastfm-cikis", t!("eklenti.lastfm_cikis"), Some(Icon::Logout)).1.clicked() {
                                crate::ext::lastfm::sign_out(&db);
                                app.ext.reconfigure();
                            }
                        } else if waiting {
                            let (r, b) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "lastfm-onay", t!("eklenti.lastfm_onayladim"), Some(Icon::Check));
                            if b.clicked() {
                                let reconf = app.ext.reconfigure_handle();
                                app._rt.spawn(async move {
                                    match crate::ext::lastfm::finish_auth(db).await {
                                        Ok(u) => engine.notify(crate::engine::ToastKind::Success, t!("eklenti.lastfm_bagli", kullanici = u)),
                                        Err(e) => engine.notify(crate::engine::ToastKind::Error, t!("eklenti.lastfm_hata", hata = e)),
                                    }
                                    reconf();
                                    ctx.request_repaint();
                                });
                            }
                            if button::pill(ui, pos2(r.left() - ds::S2, ctrl.center().y), Align2::RIGHT_CENTER, "lastfm-yeniden", t!("eklenti.lastfm_baglan"), None).1.clicked() {
                                let _ = app.engine.db.delete("eklenti:lastfm:token");
                            }
                        } else if button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "lastfm-baglan", t!("eklenti.lastfm_baglan"), Some(Icon::Link)).1.clicked() {
                            app._rt.spawn(async move {
                                match crate::ext::lastfm::begin_auth(db).await {
                                    Ok(url) => ctx.open_url(egui::OpenUrl::new_tab(url)),
                                    Err(e) => engine.notify(crate::engine::ToastKind::Error, t!("eklenti.lastfm_hata", hata = e)),
                                }
                                ctx.request_repaint();
                            });
                        }
                    });
                }
                ext::NOTIFY => {
                    let always = self.engine.db.get("eklenti:bildirim:her_zaman").ok().flatten().as_deref() == Some("1");
                    row_switch(self, ui, w, Pos::Middle, 76.0, t!("eklenti.bildirim_her_zaman"), t!("eklenti.bildirim_her_zaman_aciklama"), |app, ui, ctrl| {
                        if button::toggle(ui, ctrl, t!("eklenti.bildirim_her_zaman"), always) {
                            let _ = app.engine.db.set("eklenti:bildirim:her_zaman", if always { "0" } else { "1" });
                            app.ext.reconfigure();
                        }
                    });
                }
                ext::LYRICS_WINDOW => {
                    let through = self.lyric_window.click_through;
                    row_switch(self, ui, w, Pos::Middle, 76.0, t!("eklenti.soz_gecirgen"), t!("eklenti.soz_gecirgen_aciklama"), |app, ui, ctrl| {
                        if button::toggle(ui, ctrl, t!("eklenti.soz_gecirgen"), through) {
                            app.lyric_window.click_through = !through;
                            let _ = app.engine.db.set("eklenti:soz_penceresi:gecirgen", if through { "0" } else { "1" });
                        }
                    });
                    let size = self.lyric_window.size;
                    row(self, ui, w, Pos::Middle, 76.0, t!("eklenti.soz_boyu"), "", |app, ui, ctrl| {
                        let opts = [(0u8, t!("tema.sik")), (1, t!("tema.rahat")), (2, t!("eklenti.soz_buyuk"))];
                        if let Some(v) = chips(ui, ctrl, "soz-pencere-boy", &opts, size) {
                            app.lyric_window.size = v;
                            let _ = app.engine.db.set("eklenti:soz_penceresi:boy", &v.to_string());
                        }
                    });
                }
                ext::HOTKEYS => {
                    let rows: Vec<String> = crate::ui::hotkeys::DEFAULTS.iter().map(|(_, spec, label)| format!("{}  {}", kit::keys(&crate::ui::keymap::Chord::parse(spec).map(|c| c.display()).unwrap_or_default()), label())).collect();
                    let text = rows.join("  ·  ");
                    row(self, ui, w, Pos::Middle, 84.0, t!("eklenti.kisayol_listesi"), &text, |_, _, _| {});
                }
                ext::OBS => {
                    let url = format!("http://127.0.0.1:{}/simdi", crate::ext::obs::PORT);
                    row(self, ui, w, Pos::Middle, 76.0, t!("eklenti.obs_adres"), &url, |_app, ui, ctrl| {
                        if button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "obs-kopyala", t!("eklenti.kopyala"), Some(Icon::Copy)).1.clicked() {
                            ui.ctx().copy_text(url.clone());
                        }
                    });
                }
                _ => {}
            }
        }
        // Kartın sonu.
        let r = kit::space(ui, vec2(w, 1.0));
        let _ = r;
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
    }

    /// Performans: bellek profili ve şu anki kullanım.
    fn settings_performance(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, t!("ayarlar.performans"));
        let cur = self.mem;
        row(self, ui, w, Pos::First, 84.0, t!("ayarlar.bellek_profili"), t!("ayarlar.bellek_profili_aciklama"), |app, ui, ctrl| {
            let mut x = ctrl.right();
            for p in crate::ui::mem::MemProfile::ALL.iter().rev() {
                let gw = kit::galley(ui, p.label(), ds::body(), ds::text(), 120.0).size().x + 28.0;
                x -= gw;
                if button::chip(ui, pos2(x, ctrl.center().y - 16.0), ("bellek", p.key()), p.label(), cur == *p).1 {
                    let ctx = ui.ctx().clone();
                    app.set_mem_profile(&ctx, *p);
                }
                x -= ds::S2;
            }
        });
        let used = crate::memory_footprint().map(|b| b >> 20);
        let desc = match used {
            Some(mb) => t!("ayarlar.bellek_simdi", mb = mb, hedef = cur.budget_mb()),
            None => t!("ayarlar.olculemiyor").to_string(),
        };
        row(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.bellek_kullanimi"), &desc, |app, ui, ctrl| {
            let (_, b) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "bellek-bosalt", t!("ayarlar.simdi_bosalt"), Some(Icon::Broom));
            if b.clicked() {
                let ctx = ui.ctx().clone();
                app.trim_memory(&ctx);
                app.engine.notify(crate::engine::ToastKind::Success, t!("ayarlar.onbellek_bosaltildi"));
            }
        });
        // Saniyedeki en çok kare (önde).
        let fps = ds::max_fps();
        row(self, ui, w, Pos::Middle, 84.0, t!("ayarlar.kare_hizi"), t!("ayarlar.kare_hizi_aciklama"), |app, ui, ctrl| {
            let opts: [(u16, &str, String); 3] = [(30, "30", t!("ayarlar.kare_30").to_string()), (60, "60", t!("ayarlar.kare_60").to_string()), (0, "0", t!("ayarlar.kare_ekran").to_string())];
            let picked = chips(ui, ctrl, "kare-hizi", &opts.iter().map(|(v, _, l)| (*v, l.as_str())).collect::<Vec<_>>(), fps);
            if let Some(v) = picked {
                ds::set_max_fps(v);
                let key = opts.iter().find(|o| o.0 == v).map_or("60", |o| o.1);
                let _ = app.engine.db.set("kare_hizi", key);
            }
        });
        let mode = ds::game_mode();
        // Telefonda oyun algısı yok.
        if !cfg!(target_os = "ios") {
        row(self, ui, w, Pos::Middle, 84.0, t!("ayarlar.oyun_kipi"), t!("ayarlar.oyun_kipi_aciklama"), |app, ui, ctrl| {
            let opts = [(ds::GameMode::Auto, t!("ayarlar.oyun_oto").to_string()), (ds::GameMode::Always, t!("ayarlar.oyun_hep").to_string()), (ds::GameMode::Off, t!("ayarlar.oyun_kapali").to_string())];
            if let Some(m) = chips(ui, ctrl, "oyun-kipi", &opts.iter().map(|(v, l)| (*v, l.as_str())).collect::<Vec<_>>(), mode) {
                ds::set_game_mode(m);
                let _ = app.engine.db.set("oyun_kipi", m.key());
            }
        });
        if cfg!(windows) && mode == ds::GameMode::Auto {
            row(self, ui, w, Pos::Middle, 84.0, t!("ayarlar.oyun_listesi"), t!("ayarlar.oyun_listesi_aciklama"), |app, ui, ctrl| {
                // Kutu denetim alanına sığsın: sabit 260 px dar pencerede açıklamanın üstüne taşıyordu.
                let edit = Rect::from_min_max(pos2(ctrl.right() - 260.0f32.min(ctrl.width()), ctrl.center().y - 16.0), pos2(ctrl.right(), ctrl.center().y + 16.0));
                let mut text = app.game_list_edit.take().unwrap_or_else(|| app.engine.db.get("oyun_listesi").ok().flatten().unwrap_or_default());
                let r = kit::put(ui, "oyun-listesi", edit, egui::TextEdit::singleline(&mut text).hint_text("valorant.exe, cs2.exe").margin(egui::vec2(10.0, 7.0)));
                if r.changed() {
                    let _ = app.engine.db.set("oyun_listesi", text.trim());
                    ds::set_game_list(&text);
                }
                app.game_list_edit = Some(text);
            });
        }
        }
        row_switch(self, ui, w, Pos::Last, 76.0, t!("ayarlar.kare_gostergesi"), t!("ayarlar.kare_gostergesi_aciklama"), |app, ui, ctrl| {
            let on = app.frame_hud;
            if button::toggle(ui, ctrl, t!("ayarlar.kare_gostergesi"), on) {
                app.frame_hud = !on;
                let _ = app.engine.db.set("kare_gostergesi", if on { "0" } else { "1" });
            }
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(2));
    }

    /// Sesten söz eklentisi: hafif model (sözleri sese eşler), büyük model (sözü olmayanları
    /// yazar), kendiliğinden dinleme, kaldırma. Hepsi isteğe bağlı; uygulama onlarsız da tam.
    fn settings_listen(&mut self, ui: &mut egui::Ui, w: f32) {
        use crate::transcribe::ModelState;
        group(ui, t!("sozler.sesten_baslik"));
        let l = self.engine.state.lock().unwrap().listen.clone();
        if !crate::transcribe::available() {
            row(self, ui, w, Pos::Only, 76.0, t!("sozler.sesten_baslik"), t!("sozler.bu_cihazda_yok"), |_, _, _| {});
            return;
        }
        let downloading = match l.model {
            ModelState::Downloading(f) => Some(f),
            _ => None,
        };
        // Bir satır: kurulu → "Kurulu", iniyor → yüzde ve durdur, değilse indir.
        let tier = |app: &mut App, ui: &mut egui::Ui, ctrl: Rect, installed: bool, id: &str, label: &str, full: bool| {
            if installed {
                kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, t!("sozler.kurulu"), ds::body(), ds::green(), ctrl.width());
            } else if let Some(f) = downloading {
                let (_, b) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, (id, "dur"), &t!("sozler.iniyor_durdur", n = (f * 100.0) as i32), Some(Icon::Close));
                if b.clicked() {
                    app.engine.send(Cmd::CancelWhisper);
                }
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
            } else {
                let (_, b) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, id, label, Some(Icon::Download));
                if b.clicked() {
                    app.engine.send(Cmd::DownloadWhisper { full });
                }
            }
        };
        let failed = match &l.model {
            ModelState::Failed(e) => Some(t!("sozler.model_hata", hata = e).to_string()),
            _ => None,
        };
        let light_desc = failed.clone().unwrap_or_else(|| t!("sozler.hafif_aciklama").to_string());
        row(self, ui, w, Pos::First, 96.0, t!("sozler.hafif_baslik"), &light_desc, |app, ui, ctrl| tier(app, ui, ctrl, l.light, "sesten-hafif", t!("sozler.indir_hafif"), false));
        row(self, ui, w, Pos::Middle, 96.0, t!("sozler.buyuk_baslik"), t!("sozler.buyuk_aciklama"), |app, ui, ctrl| tier(app, ui, ctrl, l.full, "sesten-buyuk", t!("sozler.indir_buyuk"), true));
        let ready = l.model == ModelState::Ready;
        row_switch(self, ui, w, if ready { Pos::Middle } else { Pos::Last }, 76.0, t!("sozler.kendiliginden"), t!("sozler.kendiliginden_aciklama"), |app, ui, ctrl| {
            if button::toggle(ui, ctrl, t!("sozler.kendiliginden"), l.auto) {
                app.engine.send(Cmd::SetListenAuto(!l.auto));
            }
        });
        if ready {
            row_switch(self, ui, w, Pos::Middle, 76.0, t!("sozler.bosta_baslik"), t!("sozler.bosta_aciklama"), |app, ui, ctrl| {
                let on = app.engine.db.get("dokum_bosta").ok().flatten().as_deref() != Some("0");
                if button::toggle(ui, ctrl, t!("sozler.bosta_baslik"), on) {
                    let _ = app.engine.db.set("dokum_bosta", if on { "0" } else { "1" });
                }
            });
            row(self, ui, w, Pos::Last, 76.0, t!("sozler.eklenti_kaldir"), t!("sozler.kaldir_aciklama"), |app, ui, ctrl| {
                let (_, b) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "sesten-kaldir", t!("sozler.kaldir"), Some(Icon::Trash));
                if b.clicked() {
                    app.engine.send(Cmd::RemoveWhisper);
                }
            });
        }
    }

    /// Ses ayarını uygula (anında) ve kaydet.
    pub(crate) fn set_sound(&mut self, s: crate::dsp::Settings) {
        if let Some(a) = &self.audio {
            a.output.dsp.apply(&s);
        }
        if let Ok(j) = serde_json::to_string(&s) {
            let _ = self.engine.db.set("ses_isleme", &j);
            // Aygıta göre: bu çıkışın ayarı olarak da saklanır (kulaklığa geçince onunki gelir).
            if let Some(dev) = self.eq_device() {
                let _ = self.engine.db.set(&format!("ses_isleme:aygit:{dev}"), &j);
            }
        }
        self.sound = s;
    }

    /// "Aygıta göre ekolayzer" açıksa şu anki çıkış aygıtının adı.
    pub(crate) fn eq_device(&self) -> Option<String> {
        if self.engine.db.get("ekolayzer_aygit").ok().flatten().as_deref() != Some("1") {
            return None;
        }
        self.audio.as_ref().and_then(|a| a.opened_on.clone())
    }

    /// Ekolayzer: aç/kapa ve hazır ayarlar; frekans yanıtı eğrisi, 10 dikey bant ve ön
    /// kazanç. Bant çubuğuna çift tıklamak sıfırlar, üzerindeyken tekerlek ±0.5 dB oynatır.
    fn settings_eq(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, t!("ayarlar.ekolayzer"));
        // Aygıta göre: her çıkışın (hoparlör, kulaklık) kendi ekolayzeri.
        if self.audio.is_some() {
            let on = self.engine.db.get("ekolayzer_aygit").ok().flatten().as_deref() == Some("1");
            let dev = self.audio.as_ref().and_then(|a| a.opened_on.clone()).unwrap_or_default();
            let desc = if on { t!("ayarlar.eq_aygit_simdi", ad = dev).to_string() } else { t!("ayarlar.eq_aygit_aciklama").to_string() };
            row_switch(self, ui, w, Pos::Only, 76.0, t!("ayarlar.eq_aygit"), &desc, |app, ui, ctrl| {
                if button::toggle(ui, ctrl, t!("ayarlar.eq_aygit"), on) {
                    let _ = app.engine.db.set("ekolayzer_aygit", if on { "0" } else { "1" });
                    // Açılınca şu anki ayar bu aygıtın ayarı olur.
                    let cur = app.sound.clone();
                    app.set_sound(cur);
                }
            });
            ui.add_space(ds::S3);
        }
        let s = self.sound.clone();
        row(self, ui, w, Pos::First, 76.0, t!("ayarlar.ekolayzer"), "", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, t!("ayarlar.ekolayzer"), s.eq) {
                app.set_sound(crate::dsp::Settings { eq: !s.eq, ..s.clone() });
            }
            let (_, resp) = button::pill(ui, ctrl.right_center() - vec2(60.0, 0.0), Align2::RIGHT_CENTER, "eq-hazir", preset_label(&s.preset), Some(Icon::Sliders));
            crate::ui::kit::menu::animated(egui::Popup::menu(&resp), &resp, |ui| {
                ui.set_min_width(240.0);
                for (name, gains) in crate::dsp::PRESETS {
                    if menu::item(ui, if s.preset == name { Icon::Check } else { Icon::Equalizer }, preset_label(name)).clicked() {
                        app.set_sound(crate::dsp::Settings { eq: true, gains, preset: name.into(), ..s.clone() });
                        ui.close();
                    }
                }
                // Kullanıcının kaydettikleri.
                if !s.custom.is_empty() {
                    menu::sep(ui);
                    menu::heading(ui, t!("ayarlar.eq_kayitli"));
                    for (name, gains) in &s.custom {
                        if menu::item(ui, if s.preset == *name { Icon::Check } else { Icon::Sliders }, name).clicked() {
                            app.set_sound(crate::dsp::Settings { eq: true, gains: *gains, preset: name.clone(), ..s.clone() });
                            ui.close();
                        }
                    }
                }
                menu::sep(ui);
                let builtin = crate::dsp::PRESETS.iter().any(|(n, _)| *n == s.preset);
                let saved = s.custom.iter().any(|(n, _)| *n == s.preset);
                if !builtin && !saved && menu::item(ui, Icon::Plus, t!("ayarlar.eq_kaydet")).clicked() {
                    let mut k = s.custom.len() + 1;
                    while s.custom.iter().any(|(n, _)| *n == t!("ayarlar.eq_ayarim", n = k)) {
                        k += 1;
                    }
                    let name = t!("ayarlar.eq_ayarim", n = k).to_string();
                    let mut custom = s.custom.clone();
                    custom.push((name.clone(), s.gains));
                    app.set_sound(crate::dsp::Settings { custom, preset: name, ..s.clone() });
                    ui.close();
                }
                if saved && menu::item(ui, Icon::Trash, &t!("ayarlar.eq_sil", ad = s.preset.as_str())).clicked() {
                    let custom = s.custom.iter().filter(|(n, _)| *n != s.preset).cloned().collect();
                    app.set_sound(crate::dsp::Settings { custom, preset: "Özel".into(), ..s.clone() });
                    ui.close();
                }
            });
        });
        // Eğri + bantlar.
        let r = kit::space(ui, vec2(w, 250.0));
        ui.painter().rect_filled(r, 0.0, ds::surface());
        ui.painter().line_segment([r.left_top() + vec2(18.0, 0.0), r.right_top() - vec2(18.0, 0.0)], egui::Stroke::new(1.0, ds::divider()));
        let plot = Rect::from_min_max(pos2(r.left() + 100.0, r.top() + 22.0), pos2(r.right() - 28.0, r.bottom() - 40.0));
        let on = s.eq;
        let accent = if on { ds::green() } else { ds::text3() };
        let y_of = |db: f32| egui::remap_clamp(db, -crate::dsp::MAX_DB..=crate::dsp::MAX_DB, plot.bottom()..=plot.top());
        for db in [-12.0f32, -6.0, 0.0, 6.0, 12.0] {
            let y = y_of(db);
            ui.painter().line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], egui::Stroke::new(1.0, if db == 0.0 { ds::border() } else { ds::divider() }));
            kit::text(ui, pos2(plot.left() - 12.0, y), Align2::RIGHT_CENTER, &format!("{db:+.0}"), ds::tiny(), ds::text3(), 40.0);
        }
        let x_of = |f: f32| plot.left() + plot.width() * ((f / 20.0).ln() / (20_000.0f32 / 20.0).ln()).clamp(0.0, 1.0);
        // Çalan sesin canlı spektrumu (eğrinin arkasında, sönük çubuklar): ekolayzerin neye
        // dokunduğu görünsün. Yalnız bu ekran açıkken hesaplanır.
        if let Some(a) = &self.audio
            && self.engine.state.lock().unwrap().playing
        {
            let spec = a.output.meter.spectrum();
            let n = crate::audio::SPECTRUM;
            let step = plot.width() / n as f32;
            for (i, db) in spec.iter().enumerate() {
                // −72..−12 dBFS → 0..1; kare kare yumuşatılır (inerken yavaş).
                let target = ((db + 72.0) / 60.0).clamp(0.0, 1.0);
                let id = egui::Id::NULL.with(("eq-spektrum", i));
                let prev: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
                let v = if target > prev { prev + (target - prev) * 0.5 } else { prev + (target - prev) * 0.12 };
                ui.data_mut(|d| d.insert_temp(id, v));
                let x = x_of(crate::audio::spectrum_freq(i));
                let bar = Rect::from_min_max(pos2(x - step * 0.36, plot.bottom() - plot.height() * v), pos2(x + step * 0.36, plot.bottom()));
                ui.painter().rect_filled(bar, 2.0, kit::with_alpha(ds::text(), (14.0 + 26.0 * v) as u8));
            }
            crate::ui::ds::tick(ui.ctx());
        }
        // Frekans yanıtı (log ölçek): dolgu + çizgi.
        let curve = crate::dsp::response(&s, 160, 44_100.0);
        let pts: Vec<egui::Pos2> = curve.iter().map(|(f, db)| pos2(x_of(*f), y_of(*db))).collect();
        let zero = y_of(0.0);
        let mut mesh = egui::Mesh::default();
        for p in &pts {
            mesh.colored_vertex(*p, kit::with_alpha(accent, 60));
            mesh.colored_vertex(pos2(p.x, zero), kit::with_alpha(accent, 8));
        }
        for k in 0..pts.len().saturating_sub(1) as u32 {
            let i = k * 2;
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i + 1, i + 3, i + 2);
        }
        ui.painter().add(egui::Shape::mesh(mesh));
        ui.painter().add(egui::Shape::line(pts, egui::Stroke::new(2.0, accent)));
        // Bant kaydırıcıları (frekansın üstünde).
        let mut gains = s.gains;
        let mut changed = false;
        for (i, f) in crate::dsp::BANDS.iter().enumerate() {
            let x = x_of(*f).clamp(plot.left() + 10.0, plot.right() - 10.0);
            let track = Rect::from_center_size(pos2(x, plot.center().y), vec2(20.0, plot.height()));
            if let Some(v) = vslider(ui, track, ("eq-bant", i), gains[i], y_of, accent) {
                gains[i] = v;
                changed = true;
            }
            let label = if *f >= 1000.0 { format!("{}k", f / 1000.0) } else { format!("{f}") };
            kit::text(ui, pos2(x, plot.bottom() + 20.0), Align2::CENTER_CENTER, &label, ds::tiny(), ds::text2(), 40.0);
        }
        // Ön kazanç: solda ayrı çubuk.
        let pre = Rect::from_center_size(pos2(r.left() + 36.0, plot.center().y), vec2(20.0, plot.height()));
        let mut preamp = s.preamp;
        if let Some(v) = vslider(ui, pre, "eq-on-kazanc", preamp, y_of, ds::text2()) {
            preamp = v;
            changed = true;
        }
        kit::text(ui, pos2(pre.center().x, plot.bottom() + 20.0), Align2::CENTER_CENTER, t!("ayarlar.on_kazanc"), ds::tiny(), ds::text2(), 40.0);
        if changed {
            self.set_sound(crate::dsp::Settings { eq: true, gains, preamp, preset: "Özel".into(), ..s.clone() });
        }
        let s = self.sound.clone();
        row(self, ui, w, Pos::Middle, 64.0, t!("ayarlar.sifirla"), "", |app, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "eq-sifirla", t!("ayarlar.sifirla"), Some(Icon::Refresh));
            if resp.clicked() {
                app.set_sound(crate::dsp::Settings { gains: [0.0; 10], preamp: 0.0, preset: "Düz".into(), ..s.clone() });
            }
        });
        let s = self.sound.clone();
        row(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.denge"), "", |app, ui, ctrl| {
            let label = if s.balance.abs() < 0.02 {
                t!("ayarlar.orta").to_string()
            } else if s.balance < 0.0 {
                t!("ayarlar.sol", n = (-s.balance * 100.0).round())
            } else {
                t!("ayarlar.sag", n = (s.balance * 100.0).round())
            };
            kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, &label, ds::title_bold(), ds::text(), 80.0);
            let bar = Rect::from_min_max(pos2(ctrl.left() + 40.0, ctrl.center().y - 8.0), pos2(ctrl.right() - 90.0, ctrl.center().y + 8.0));
            ui.painter().line_segment([pos2(bar.center().x, bar.top() - 4.0), pos2(bar.center().x, bar.bottom() + 4.0)], egui::Stroke::new(1.0, ds::text3()));
            if let Some(f) = slider::plain(ui, bar, "ayar-denge", t!("ayarlar.denge"), (s.balance + 1.0) / 2.0, 0.05) {
                let mut b = f * 2.0 - 1.0;
                if b.abs() < 0.04 {
                    b = 0.0; // ortaya yapışır
                }
                app.set_sound(crate::dsp::Settings { balance: b, ..s.clone() });
            }
        });
        let s = self.sound.clone();
        row_switch(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.mono"), t!("ayarlar.mono_aciklama"), |app, ui, ctrl| {
            if button::toggle(ui, ctrl, t!("ayarlar.mono"), s.mono) {
                app.set_sound(crate::dsp::Settings { mono: !s.mono, ..s.clone() });
            }
        });
        let s = self.sound.clone();
        row(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.genislik"), t!("ayarlar.genislik_aciklama"), |app, ui, ctrl| {
            kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, &t!("ortak.yuzde", n = (s.width * 100.0).round()), ds::title_bold(), ds::text(), 80.0);
            let bar = Rect::from_min_max(pos2(ctrl.left() + 40.0, ctrl.center().y - 8.0), pos2(ctrl.right() - 90.0, ctrl.center().y + 8.0));
            ui.painter().line_segment([pos2(bar.center().x, bar.top() - 4.0), pos2(bar.center().x, bar.bottom() + 4.0)], egui::Stroke::new(1.0, ds::text3()));
            if let Some(f) = slider::plain(ui, bar, "ayar-genislik", t!("ayarlar.genislik"), s.width / 2.0, 0.05) {
                let mut v = f * 2.0;
                if (v - 1.0).abs() < 0.04 {
                    v = 1.0; // özgüne yapışır
                }
                app.set_sound(crate::dsp::Settings { width: v, ..s.clone() });
            }
        });
        let s = self.sound.clone();
        row_switch(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.crossfeed"), t!("ayarlar.crossfeed_aciklama"), |app, ui, ctrl| {
            if button::toggle(ui, ctrl, t!("ayarlar.crossfeed"), s.crossfeed) {
                app.set_sound(crate::dsp::Settings { crossfeed: !s.crossfeed, ..s.clone() });
            }
        });
        let s = self.sound.clone();
        row_switch(self, ui, w, Pos::Last, 76.0, t!("ayarlar.sinirlayici"), t!("ayarlar.sinirlayici_aciklama"), |app, ui, ctrl| {
            if button::toggle(ui, ctrl, t!("ayarlar.sinirlayici"), s.limiter) {
                app.set_sound(crate::dsp::Settings { limiter: !s.limiter, ..s.clone() });
            }
        });
    }

    /// Öneriler: günlük karışımlar ve "bunu önerme" dediklerin.
    fn settings_recs(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, t!("ayarlar.oneriler"));
        let (hidden, mixes, loading) = {
            let st = self.engine.state.lock().unwrap();
            (st.hidden.len(), st.mixes.len(), st.mixes_loading)
        };
        let desc = match (loading, mixes) {
            (true, _) => t!("ayarlar.hazirlaniyor").to_string(),
            (false, 1) => t!("ayarlar.karisim_hazir_1", n = mixes),
            (false, _) => t!("ayarlar.karisim_hazir", n = mixes),
        };
        row(self, ui, w, Pos::First, 76.0, t!("ayarlar.gunluk_karisimlar"), &desc, |app, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-karisim", t!("ayarlar.simdi_yenile"), Some(Icon::Refresh));
            if resp.clicked() && !loading {
                app.engine.send(Cmd::BuildMixes(true));
            }
        });
        let desc = if hidden == 1 { t!("ayarlar.onerilmeyenler_aciklama_1", n = hidden) } else { t!("ayarlar.onerilmeyenler_aciklama", n = hidden) };
        row(self, ui, w, Pos::Last, 76.0, t!("ayarlar.onerilmeyenler"), &desc, |app, ui, ctrl| {
            if hidden > 0 {
                let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-gizli", t!("ayarlar.listeyi_temizle"), Some(Icon::Trash));
                if resp.clicked() {
                    app.engine.state.lock().unwrap().hidden.clear();
                    let _ = app.engine.db.set("gizli_oneriler", "[]");
                    app.engine.notify(crate::engine::ToastKind::Success, t!("ayarlar.onerilmeyenler_temizlendi"));
                }
            }
        });
    }

    fn settings_accounts(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, t!("ayarlar.hesaplar"));
        let (sp, sc, profile, sc_user) = {
            let st = self.engine.state.lock().unwrap();
            (st.spotify.clone(), st.soundcloud.clone(), st.profile.clone(), st.sc_user.clone())
        };
        let rows = [("Spotify", sp, profile, Source::Spotify), ("SoundCloud", sc, sc_user, Source::SoundCloud)];
        for (i, (service, conn, user, src)) in rows.into_iter().enumerate() {
            let (label, dot) = match &conn {
                Conn::Ready => (t!("ayarlar.bagli"), ds::green()),
                Conn::Connecting => (t!("ayarlar.baglaniyor"), ds::warn()),
                Conn::Failed(_) => (t!("ayarlar.baglanamadi"), ds::danger()),
                Conn::LoggedOut => (t!("ayarlar.giris_yapilmadi"), ds::text3()),
            };
            let desc = match (&conn, &user) {
                (Conn::Failed(e), _) => e.lines().next().unwrap_or("").to_string(),
                (Conn::LoggedOut, _) if src == Source::Spotify => t!("ayarlar.spotify_giris_aciklama").to_string(),
                (Conn::LoggedOut, _) => t!("ayarlar.soundcloud_bagla_aciklama").to_string(),
                (_, Some((name, _))) => t!("ayarlar.olarak_bagli", ad = name),
                (Conn::Connecting, _) => t!("ayarlar.baglaniyor").to_string(),
                _ => String::new(),
            };
            // Duruma göre tek eylem: giriş yap / bağla, yeniden bağlan ya da çıkış yap.
            let action = match (&conn, src) {
                (Conn::Ready, _) => Some((t!("ayarlar.cikis_yap"), Icon::Logout)),
                (Conn::Connecting, _) => None,
                (Conn::LoggedOut, Source::Spotify) => Some((t!("ayarlar.giris_yap"), Icon::SpotifyLogo)),
                (Conn::LoggedOut | Conn::Failed(_), Source::SoundCloud) => Some((t!("ayarlar.bagla"), Icon::SoundCloudLogo)),
                (Conn::Failed(_), Source::Spotify) => Some((t!("ayarlar.yeniden_baglan"), Icon::Refresh)),
                (_, Source::Local) => None,
            };
            let img = user.and_then(|(_, i)| i);
            row(self, ui, w, pos_of(i, 3), 76.0, service, &desc, |app, ui, ctrl| {
                // Sağdan: eylem, durum, avatar.
                let mut lx = ctrl.right();
                if let Some((text, icon)) = action {
                    let (pr, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, ("hesap", service), text, Some(icon));
                    lx = pr.left() - ds::S4;
                    if resp.clicked() {
                        match (&conn, src) {
                            (Conn::Ready, _) => {
                                let body = t!("ayarlar.cikis_govde", servis = service);
                                app.dialog = Some(Dialog::confirm(t!("ayarlar.cikis_baslik", servis = service), body, t!("ayarlar.cikis_yap"), Confirmed::Logout(src)));
                            }
                            (_, Source::SoundCloud) => app.setup = Some(crate::ui::pages::setup::Setup::only(crate::ui::pages::setup::Step::SoundCloud)),
                            (Conn::LoggedOut, Source::Spotify) => app.engine.send(Cmd::Login(Source::Spotify)),
                            _ => app.engine.send(Cmd::Reconnect(src)),
                        }
                    }
                    // Bağlanamayan Spotify'da çıkış da: kayıtlı giriş silinir, "Giriş yap" ile
                    // baştan denenir (yeniden bağlanmak aynı bozuk girişi denemeye devam ediyordu).
                    if matches!((&conn, src), (Conn::Failed(_), Source::Spotify)) {
                        let (pr2, out) = button::pill(ui, pos2(lx, ctrl.center().y), Align2::RIGHT_CENTER, ("hesap-cikis", service), t!("ayarlar.cikis_yap"), Some(Icon::Logout));
                        lx = pr2.left() - ds::S4;
                        if out.clicked() {
                            app.engine.send(Cmd::Logout(src));
                        }
                        // Dar satırda durum yazısına yer kalmaz.
                        if lx - ctrl.left() < 120.0 {
                            return;
                        }
                    }
                }
                let g = kit::galley(ui, label, ds::body(), ds::text2(), 160.0);
                kit::text(ui, pos2(lx, ctrl.center().y), Align2::RIGHT_CENTER, label, ds::body(), ds::text2(), 160.0);
                ui.painter().circle_filled(pos2(lx - g.size().x - 10.0, ctrl.center().y), 4.5, dot);
                let c = pos2(lx - g.size().x - 40.0, ctrl.center().y);
                app.person_avatar(ui, img.as_deref(), c, 16.0);
            });
        }
        row(self, ui, w, Pos::Last, 76.0, t!("ayarlar.kurulum"), t!("ayarlar.kurulum_aciklama"), |app, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-kurulum", t!("ayarlar.kurulumu_ac"), Some(Icon::Sparkle));
            if resp.clicked() {
                app.setup = Some(crate::ui::pages::setup::Setup::new());
            }
        });
    }

    fn settings_playback(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, t!("ayarlar.calma"));
        let (crossfade, volume, autoplay, sleep) = {
            let st = self.engine.state.lock().unwrap();
            (st.crossfade_secs, st.volume, st.autoplay, st.sleep)
        };
        row(self, ui, w, Pos::First, 76.0, t!("ayarlar.gecis"), "", |app, ui, ctrl| {
            let label = if crossfade == 0 { t!("ayarlar.kapali").to_string() } else { t!("ayarlar.sn", n = crossfade) };
            kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, &label, ds::title_bold(), ds::text(), 60.0);
            let s = Rect::from_min_max(pos2(ctrl.left() + 40.0, ctrl.center().y - 8.0), pos2(ctrl.right() - 70.0, ctrl.center().y + 8.0));
            if let Some(f) = slider::plain(ui, s, "ayar-gecis", t!("ayarlar.gecis_suresi"), crossfade as f32 / 12.0, 1.0 / 12.0) {
                let v = (f * 12.0).round() as u32;
                if v != crossfade {
                    app.engine.send(Cmd::SetCrossfade(v));
                }
            }
        });
        row_switch(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.otomatik_oynatma"), t!("ayarlar.otomatik_oynatma_aciklama"), |app, ui, ctrl| {
            if button::toggle(ui, ctrl, t!("ayarlar.otomatik_oynatma"), autoplay) {
                app.engine.send(Cmd::SetAutoplay(!autoplay));
            }
        });
        row(self, ui, w, Pos::Middle, 64.0, t!("ayarlar.ses_seviyesi"), "", |app, ui, ctrl| {
            kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, &t!("ayarlar.yuzde", n = (volume * 100.0).round()), ds::title_bold(), ds::text(), 60.0);
            let s = Rect::from_min_max(pos2(ctrl.left() + 40.0, ctrl.center().y - 8.0), pos2(ctrl.right() - 70.0, ctrl.center().y + 8.0));
            if let Some(v) = slider::plain(ui, s, "ayar-ses", t!("ayarlar.ses_seviyesi"), volume, 0.05) {
                app.engine.send(Cmd::SetVolume(v));
            }
        });
        if let Some(a) = &self.audio {
            let playing_on = a.device.clone().or_else(|| a.device_list().0);
            let icon = playing_on.as_deref().map_or(Icon::Speaker, crate::audio::device_icon);
            let cur = match (&a.preferred, &playing_on) {
                (None, Some(d)) => t!("ayarlar.sistemle_ayni_cihaz", cihaz = d),
                (None, None) => t!("ayarlar.sistemle_ayni").into(),
                (Some(p), _) => p.clone(),
            };
            let desc = t!("ayarlar.ses_cikisi_aciklama");
            row(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.ses_cikisi"), desc, |app, ui, ctrl| {
                let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-aygit", &cur, Some(icon));
                crate::ui::kit::menu::animated(egui::Popup::menu(&resp), &resp, |ui| app.device_menu(ui));
            });
        }
        // Spotify Connect: telefonda "Soundify" cihazı ve Soundify'da çalanın orada görünmesi.
        let (connect_on, publish_on, connect) = {
            let kv = |k: &str| self.engine.db.get(k).ok().flatten();
            let st = self.engine.state.lock().unwrap();
            (kv("spotify_connect").as_deref() != Some("0"), kv("connect_yayin").as_deref() != Some("0"), st.connect.clone())
        };
        let desc = match (&connect.error, connect.ready, connect_on) {
            (_, _, false) => t!("ayarlar.connect_kapali").to_string(),
            (_, true, _) if connect.devices.len() == 1 => t!("ayarlar.connect_gorunuyor_1", n = connect.devices.len()),
            (_, true, _) => t!("ayarlar.connect_gorunuyor", n = connect.devices.len()),
            (Some(e), _, _) => t!("ayarlar.kaydedilemedi", hata = e),
            _ => t!("ayarlar.connect_bekliyor").to_string(),
        };
        row_switch(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.connect_cihazi"), &desc, |app, ui, ctrl| {
            if button::toggle(ui, ctrl, t!("ayarlar.connect_cihazi"), connect_on) {
                app.engine.send(Cmd::SetConnect(!connect_on));
            }
        });
        if connect_on {
            row_switch(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.telefonda_goster"), t!("ayarlar.telefonda_goster_aciklama"), |app, ui, ctrl| {
                if button::toggle(ui, ctrl, t!("ayarlar.telefonda_goster"), publish_on) {
                    app.engine.send(Cmd::SetConnectPublish(!publish_on));
                }
            });
        }
        let step = crate::ui::seek_step();
        row(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.atlama_adimi"), t!("ayarlar.atlama_adimi_aciklama"), |app, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-atlama", &t!("ayarlar.sn", n = step / 1000), Some(Icon::Forward));
            crate::ui::kit::menu::animated(egui::Popup::menu(&resp), &resp, |ui| {
                for s in [5u64, 10, 15, 30] {
                    if menu::item(ui, if s * 1000 == step { Icon::Check } else { Icon::Clock }, &t!("ayarlar.sn", n = s)).clicked() {
                        crate::ui::SEEK_STEP_MS.store(s * 1000, std::sync::atomic::Ordering::Relaxed);
                        let _ = app.engine.db.set("atlama_adimi", &(s * 1000).to_string());
                        ui.close();
                    }
                }
            });
        });
        let vstep = crate::ui::VOLUME_STEP.load(std::sync::atomic::Ordering::Relaxed);
        row(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.ses_adimi"), t!("ayarlar.ses_adimi_aciklama"), |app, ui, ctrl| {
            let opts = [(5u8, "%5"), (10, "%10"), (20, "%20")];
            if let Some(v) = chips(ui, ctrl, "ses-adimi", &opts, vstep) {
                crate::ui::VOLUME_STEP.store(v, std::sync::atomic::Ordering::Relaxed);
                let _ = app.engine.db.set("ses_adimi", &v.to_string());
            }
        });
        let left = sleep.and_then(|s| s.remaining()).map(|d| t!("ayarlar.dk_kaldi", n = d.as_secs().div_ceil(60)));
        let desc = match (sleep.map(|s| s.choice), left) {
            (Some(crate::engine::Sleep::EndOfTrack), _) => t!("ayarlar.uyku_parca_sonu").to_string(),
            (Some(_), Some(l)) => t!("ayarlar.uyku_kalan", kalan = l),
            _ => t!("ayarlar.uyku_aciklama").to_string(),
        };
        row(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.uyku"), &desc, |app, ui, ctrl| {
            let cur = SLEEP_CHOICES.iter().find(|(c, _)| *c == sleep.map(|s| s.choice)).map_or(t!("ayarlar.kapali"), |c| c.1);
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-uyku", cur, Some(Icon::Moon));
            crate::ui::kit::menu::animated(egui::Popup::menu(&resp), &resp, |ui| {
                for (choice, label) in SLEEP_CHOICES {
                    if menu::item(ui, if choice == sleep.map(|s| s.choice) { Icon::Check } else { Icon::Timer }, label).clicked() {
                        app.engine.send(Cmd::SetSleep(choice));
                        ui.close();
                    }
                }
            });
            if sleep.is_some() {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs(10));
            }
        });
        // Parça girişleri: telif yemesin diye başı boş bırakılmış yüklemelerde şarkı hep
        // işaretlenen yerden başlar. İşaret parça menüsünden konur, burada görülür ve silinir.
        let intros = self.engine.db.intro_skips();
        let rows = intros.len().max(1) as f32;
        row_block(self, ui, w, Pos::Last, t!("ayarlar.giris_atlama"), t!("ayarlar.giris_atlama_aciklama"), rows * INTRO_ROW_H, |app, ui, area| {
            if intros.is_empty() {
                kit::text(ui, pos2(area.left(), area.top() + INTRO_ROW_H / 2.0), Align2::LEFT_CENTER, t!("ayarlar.giris_atlama_bos"), ds::body(), ds::text3(), area.width());
                return;
            }
            for (i, (key, ms, title, artist)) in intros.iter().enumerate() {
                let r = Rect::from_min_size(pos2(area.left(), area.top() + i as f32 * INTRO_ROW_H), vec2(area.width(), INTRO_ROW_H));
                if i > 0 {
                    ui.painter().line_segment([r.left_top(), r.right_top()], egui::Stroke::new(1.0, ds::divider()));
                }
                let time = crate::model::fmt_duration(*ms);
                let del = Rect::from_center_size(pos2(r.right() - 16.0, r.center().y), egui::Vec2::splat(30.0));
                // Ad ve sanatçı iki ayrı satır: ad orta çizginin üstüne, sanatçı altına yaslı
                // (eskiden ikisi üst üste biniyordu). Sağda başlangıç anı ve sil; metin onlara
                // binmeden "…" ile kısalır.
                let l = intro_row_layout(r, kit::galley(ui, &time, ds::body(), ds::text2(), 90.0).size().x);
                let name = if title.trim().is_empty() { t!("ayarlar.giris_adsiz") } else { title.as_str() };
                if artist.trim().is_empty() {
                    kit::text(ui, pos2(r.left(), r.center().y), Align2::LEFT_CENTER, name, ds::body(), ds::text(), l.text_w);
                } else {
                    kit::text(ui, pos2(r.left(), l.title_bottom), Align2::LEFT_BOTTOM, name, ds::body(), ds::text(), l.text_w);
                    kit::text(ui, pos2(r.left(), l.artist_top), Align2::LEFT_TOP, artist, ds::small(), ds::text3(), l.text_w);
                }
                kit::text(ui, pos2(del.left() - 12.0, r.center().y), Align2::RIGHT_CENTER, &time, ds::body(), ds::text2(), 90.0);
                if button::IconButton::new(Icon::Trash, t!("ortak.sil")).glyph(16.0).show(ui, del).clicked() {
                    let _ = app.engine.db.delete(key);
                }
            }
        });
    }

    /// Başlangıç: bilgisayar açılınca Soundify, sessiz açılış, kaldığın yerden devam, açılış
    /// sayfası ve çalarken uyku kilidi. Telefonda yok (orada başlangıç kaydı diye bir şey yok).
    fn settings_startup(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, t!("baslangic.baslik"));
        let (auto, quiet) = crate::autostart::state();
        let can = crate::autostart::supported();
        let desc = match can {
            true => t!("baslangic.acilinca_aciklama"),
            false => t!("baslangic.desteklenmiyor"),
        };
        row_switch(self, ui, w, Pos::First, 76.0, t!("baslangic.acilinca"), desc, |app, ui, ctrl| {
            if button::toggle(ui, ctrl, t!("baslangic.acilinca"), auto && can) && can {
                app.set_autostart(!auto, quiet);
            }
        });
        if auto && can {
            row_switch(self, ui, w, Pos::Middle, 76.0, t!("baslangic.sessiz"), t!("baslangic.sessiz_aciklama"), |app, ui, ctrl| {
                if button::toggle(ui, ctrl, t!("baslangic.sessiz"), quiet) {
                    app.set_autostart(true, !quiet);
                }
            });
        }
        let resume = self.engine.db.get("acilista_cal").ok().flatten().as_deref() == Some("1");
        row_switch(self, ui, w, Pos::Middle, 76.0, t!("baslangic.devam"), t!("baslangic.devam_aciklama"), |app, ui, ctrl| {
            if button::toggle(ui, ctrl, t!("baslangic.devam"), resume) {
                let _ = app.engine.db.set("acilista_cal", if resume { "0" } else { "1" });
            }
        });
        let page = self.engine.db.get("acilis_sayfasi").ok().flatten().unwrap_or_default();
        row(self, ui, w, Pos::Middle, 76.0, t!("baslangic.sayfa"), t!("baslangic.sayfa_aciklama"), |app, ui, ctrl| {
            let cur = start_page_label(&page);
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-acilis", cur, Some(Icon::Home));
            menu::animated(egui::Popup::menu(&resp), &resp, |ui| {
                for id in START_PAGES {
                    if menu::item(ui, if id == page { Icon::Check } else { Icon::ChevronRight }, start_page_label(id)).clicked() {
                        let _ = app.engine.db.set("acilis_sayfasi", id);
                        ui.close();
                    }
                }
            });
        });
        // Uyku kilidi yalnız macOS ve Windows'ta: Linux'ta sistemden sisteme değişiyor.
        if cfg!(any(target_os = "macos", windows)) {
            let awake = self.awake_pref;
            row_switch(self, ui, w, Pos::Last, 76.0, t!("baslangic.uyutma"), t!("baslangic.uyutma_aciklama"), |app, ui, ctrl| {
                if button::toggle(ui, ctrl, t!("baslangic.uyutma"), awake) {
                    app.awake_pref = !awake;
                    let _ = app.engine.db.set("uyutma", if app.awake_pref { "1" } else { "0" });
                }
            });
        }
    }

    /// Başlangıç kaydını yaz; olmadıysa nedenini söyle (izin, salt okunur disk).
    fn set_autostart(&mut self, on: bool, hidden: bool) {
        match crate::autostart::set(on, hidden) {
            Ok(()) => self.engine.notify(crate::engine::ToastKind::Success, if on { t!("baslangic.kuruldu") } else { t!("baslangic.kaldirildi") }.to_string()),
            Err(e) => self.engine.notify(crate::engine::ToastKind::Error, t!("baslangic.olmadi", hata = e)),
        }
    }

    fn settings_quality(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, t!("ayarlar.ses_kalitesi"));
        let (quality, normalize) = {
            let st = self.engine.state.lock().unwrap();
            (st.quality, st.normalize)
        };
        row(self, ui, w, Pos::First, 76.0, t!("ayarlar.spotify_kalite"), t!("ayarlar.kalite_aciklama"), |app, ui, ctrl| {
            let mut x = ctrl.right();
            for (q, label) in [(2u8, "320 kbps"), (1, "160"), (0, "96")] {
                let gw = kit::galley(ui, label, ds::body(), ds::text(), 120.0).size().x + 28.0;
                x -= gw;
                let (_, clicked) = button::chip(ui, pos2(x, ctrl.center().y - 16.0), ("kalite", q), label, quality == q);
                if clicked && q != quality {
                    app.engine.send(Cmd::SetQuality(q));
                }
                x -= ds::S2;
            }
        });
        row_switch(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.normalize"), t!("ayarlar.normalize_aciklama"), |app, ui, ctrl| {
            if button::toggle(ui, ctrl, t!("ayarlar.normalize"), normalize) {
                app.engine.send(Cmd::SetNormalize(!normalize));
            }
        });
        // Yerel klasörler telefonda yok (klasör seçici ve dosya erişimi masaüstünde).
        if !ds::TOUCH {
            // Kayıpsız: servisler vermiyor (ölçüldü); yerel FLAC/ALAC/WAV klasörleri bozulmadan çalar.
            let folders: Vec<String> = self.engine.db.get("yerel_klasorler").ok().flatten().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
            let (n_local, scanning) = {
                let st = self.engine.state.lock().unwrap();
                (st.lists.get(&ListId::LocalFiles).map_or(0, |l| l.tracks.len()), st.local_scanning)
            };
            let desc = if folders.is_empty() {
                t!("yerel.klasor_yok_aciklama").to_string()
            } else if scanning {
                t!("yerel.taraniyor").to_string()
            } else {
                t!("yerel.klasorler_aciklama", n = folders.len(), m = n_local)
            };
            let save = |app: &mut App, list: &[String]| {
                let _ = app.engine.db.set("yerel_klasorler", &serde_json::to_string(list).unwrap_or_default());
                app.engine.send(Cmd::ScanLocal);
            };
            let folders2 = folders.clone();
            row(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.kayipsiz"), &desc, |app, ui, ctrl| {
                let (pr, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "yerel-ekle", t!("yerel.klasor_ekle"), Some(Icon::Folder));
                if resp.clicked()
                    && !cfg!(test)
                    && let Some(dir) = crate::dialogs::pick_folder(t!("yerel.klasor_ekle"))
                {
                    let mut list = folders2.clone();
                    let d = dir.to_string_lossy().into_owned();
                    if !list.contains(&d) {
                        list.push(d);
                    }
                    save(app, &list);
                }
                if !folders2.is_empty() {
                    let (_, r2) = button::pill(ui, pos2(pr.left() - ds::S2, ctrl.center().y), Align2::RIGHT_CENTER, "yerel-tara", t!("yerel.yeniden_tara"), Some(Icon::Refresh));
                    if r2.clicked() {
                        app.engine.send(Cmd::ScanLocal);
                    }
                }
            });
            for (i, f) in folders.iter().enumerate() {
                let name = std::path::Path::new(f).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| f.clone());
                let all = folders.clone();
                row(self, ui, w, Pos::Middle, 64.0, &name, f, |app, ui, ctrl| {
                    let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, ("yerel-kaldir", i), t!("yerel.kaldir"), Some(Icon::Trash));
                    if resp.clicked() {
                        let list: Vec<String> = all.iter().filter(|x| *x != &all[i]).cloned().collect();
                        save(app, &list);
                    }
                });
            }
        }
        row(self, ui, w, Pos::Last, 76.0, t!("ayarlar.soundcloud_kalite"), t!("ayarlar.soundcloud_kalite_aciklama"), |_, ui, ctrl| {
            kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, t!("ayarlar.otomatik_en_yuksek"), ds::body(), ds::text2(), 200.0);
        });
    }

    fn settings_interface(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, t!("ayarlar.arayuz"));
        let (reduce, panel, rail, bg) = (self.reduce_motion, self.show_activity, self.rail, self.close_to_background);
        let zoom = ui.ctx().zoom_factor();
        // Dil: sistemle aynı + bütün diller (yeni dil klasörü eklenince burada kendiliğinden çıkar).
        let lang = self.lang_pref.clone();
        let mut options: Vec<(String, String)> = vec![("sistem".into(), t!("ayarlar.sistem").into())];
        options.extend(crate::i18n::langs().into_iter().map(|(c, n)| (c.to_string(), n.to_string())));
        row(self, ui, w, Pos::First, 76.0, t!("ayarlar.dil"), "", |app, ui, ctrl| {
            let mut x = ctrl.right();
            for (code, name) in options.iter().rev() {
                let gw = kit::galley(ui, name, ds::body(), ds::text(), 120.0).size().x + 28.0;
                x -= gw;
                if button::chip(ui, pos2(x, ctrl.center().y - 16.0), ("dil", code.as_str()), name, lang == *code).1 {
                    app.set_lang_pref(code);
                }
                x -= ds::S2;
            }
        });
        self.settings_themes(ui, w);
        let (glass, pill) = (self.player_glass, self.volume_pill);
        // Telefonda anlamsız (masaüstü oynatıcı çubuğu, klavyeyle ölçek).
        if !ds::phone() {
            row(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.oynatici_cubugu"), "", |app, ui, ctrl| {
                let mut x = ctrl.right();
                for (on, label) in [(false, t!("ayarlar.duz")), (true, t!("ayarlar.mat_cam"))].iter().rev() {
                    let gw = kit::galley(ui, label, ds::body(), ds::text(), 120.0).size().x + 28.0;
                    x -= gw;
                    if button::chip(ui, pos2(x, ctrl.center().y - 16.0), ("cubuk", *on), label, glass == *on).1 {
                        app.set_player_glass(*on);
                    }
                    x -= ds::S2;
                }
            });
        }
        // Telefonda anlamsız (masaüstü oynatıcı çubuğu, klavyeyle ölçek).
        if !ds::phone() {
            row(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.ses_ayari"), "", |app, ui, ctrl| {
                let mut x = ctrl.right();
                for (on, label) in [(false, t!("ayarlar.ince_cubuk")), (true, t!("ayarlar.buyuk_hap"))].iter().rev() {
                    let gw = kit::galley(ui, label, ds::body(), ds::text(), 120.0).size().x + 28.0;
                    x -= gw;
                    if button::chip(ui, pos2(x, ctrl.center().y - 16.0), ("ses-stili", *on), label, pill == *on).1 {
                        app.volume_pill = *on;
                        let _ = app.engine.db.set("ses_stili", if *on { "hap" } else { "ince" });
                    }
                    x -= ds::S2;
                }
            });
        }
        // Telefonda anlamsız (masaüstü oynatıcı çubuğu, klavyeyle ölçek).
        if !ds::phone() {
            row(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.olcek"), &kit::keys("⌘+ / ⌘−"), |app, ui, ctrl| {
                let mut x = ctrl.right();
                for z in ZOOMS.iter().rev() {
                    let label = t!("ayarlar.yuzde", n = (z * 100.0).round());
                    let gw = kit::galley(ui, &label, ds::body(), ds::text(), 120.0).size().x + 28.0;
                    x -= gw;
                    let (_, clicked) = button::chip(ui, pos2(x, ctrl.center().y - 16.0), ("olcek", (z * 100.0) as u32), &label, (zoom - z).abs() < 0.01);
                    if clicked {
                        let ctx = ui.ctx().clone();
                        app.set_zoom(&ctx, *z);
                    }
                    x -= ds::S2;
                }
            });
        }
        row_switch(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.hareketi_azalt"), "", |app, ui, ctrl| {
            if button::toggle(ui, ctrl, t!("ayarlar.hareketi_azalt"), reduce) {
                let ctx = ui.ctx().clone();
                app.set_reduce_motion(&ctx, !reduce);
            }
        });
        let live = self.engine.db.get("canli_zemin").ok().flatten().as_deref() != Some("0");
        row_switch(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.canli_zemin"), t!("ayarlar.canli_zemin_aciklama"), |app, ui, ctrl| {
            if button::toggle(ui, ctrl, t!("ayarlar.canli_zemin"), live) {
                let _ = app.engine.db.set("canli_zemin", if live { "0" } else { "1" });
            }
        });
        let (hype, surprises) = (self.hype_on, self.surprises);
        row_switch(self, ui, w, Pos::Middle, 76.0, t!("ayarlar_ek.cosku"), t!("ayarlar_ek.cosku_aciklama"), |app, ui, ctrl| {
            if button::toggle(ui, ctrl, t!("ayarlar_ek.cosku"), hype) {
                app.hype_on = !hype;
                let _ = app.engine.db.set("cosku", if app.hype_on { "1" } else { "0" });
            }
        });
        // Coşku gecikmesi: uygulamanın ölçtüğü çıkış gecikmesinin üstüne kullanıcının elle
        // kaydırması. Bluetooth kulaklıkta, televizyonda ya da bazı ses kartı sürücülerinde
        // ses, uygulamanın göremediği kadar daha geç duyuluyor.
        if hype {
            let gain = if self.hype.gain > 0.0 { self.hype.gain } else { 1.0 };
            row(self, ui, w, Pos::Middle, 76.0, t!("ayarlar_ek.cosku_yogunluk"), t!("ayarlar_ek.cosku_yogunluk_aciklama"), |app, ui, ctrl| {
                let (a, b, c) = (t!("ayarlar_ek.cosku_sakin"), t!("ayarlar_ek.cosku_normal"), t!("ayarlar_ek.cosku_yogun"));
                let opts = [(0.6f32, a.as_ref()), (1.0, b.as_ref()), (1.4, c.as_ref())];
                let cur = opts.iter().map(|(v, _)| *v).min_by(|x, y| (x - gain).abs().total_cmp(&(y - gain).abs())).unwrap_or(1.0);
                if let Some(v) = chips(ui, ctrl, "cosku-yogunluk", &opts, cur) {
                    app.hype.gain = v;
                    let _ = app.engine.db.set("cosku_yogunluk", &v.to_string());
                }
            });
            let off = self.hype_offset;
            let auto = self.audio.as_ref().map_or(0.0, |a| a.output.meter.lead());
            let desc = t!("ayarlar_ek.cosku_gecikme_aciklama", olculen = (auto * 1000.0).round() as i64);
            row(self, ui, w, Pos::Middle, 84.0, t!("ayarlar_ek.cosku_gecikme"), &desc, |app, ui, ctrl| {
                let opts = [(-0.08f32, "-80 ms"), (0.0, "0"), (0.08, "+80 ms"), (0.16, "+160 ms"), (0.30, "+300 ms")];
                let cur = opts.iter().map(|(v, _)| *v).min_by(|a, b| (a - off).abs().total_cmp(&(b - off).abs())).unwrap_or(0.0);
                if let Some(v) = chips(ui, ctrl, "cosku-gecikme", &opts, cur) {
                    app.hype_offset = v;
                    let _ = app.engine.db.set("cosku_gecikme", &v.to_string());
                }
            });
        }
        // Telefonda mini oynatıcı, kenar çubuğu, panel sütunu ve pencere kapatma yok: grup burada biter.
        let surprise_pos = if ds::TOUCH { Pos::Last } else { Pos::Middle };
        row_switch(self, ui, w, surprise_pos, 76.0, t!("ayarlar_ek.surpriz"), t!("ayarlar_ek.surpriz_aciklama"), |app, ui, ctrl| {
            if button::toggle(ui, ctrl, t!("ayarlar_ek.surpriz"), surprises) {
                app.surprises = !surprises;
                let _ = app.engine.db.set("sanatci_surpriz", if app.surprises { "1" } else { "0" });
            }
        });
        if ds::TOUCH {
            return;
        }
        let hex = self.engine.db.get("mini_tema").ok().flatten().as_deref() == Some("hextech");
        row(self, ui, w, Pos::Middle, 76.0, t!("ayarlar_ek.mini_gorunum"), "", |app, ui, ctrl| {
            let mut x = ctrl.right();
            for (on, label) in [(false, t!("ayarlar_ek.klasik")), (true, t!("ayarlar_ek.hextech"))].iter().rev() {
                let gw = kit::galley(ui, label, ds::body(), ds::text(), 120.0).size().x + 28.0;
                x -= gw;
                if button::chip(ui, pos2(x, ctrl.center().y - 16.0), ("mini-tema", *on), label, hex == *on).1 {
                    let _ = app.engine.db.set("mini_tema", if *on { "hextech" } else { "klasik" });
                    if let Some(m) = app.mini.as_mut() {
                        m.hex = *on;
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(if *on { crate::ui::shell::mini::MAX_HEX } else { crate::ui::shell::mini::MAX_CLASSIC }));
                    }
                }
                x -= ds::S2;
            }
        });
        row_switch(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.etkinlik_paneli"), &kit::keys("⌘⌥A"), |app, ui, ctrl| {
            if button::toggle(ui, ctrl, t!("ayarlar.etkinlik_paneli"), panel) {
                app.set_activity(!panel);
            }
        });
        row_switch(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.kenar_daralt"), &kit::keys("⌘⌥S"), |app, ui, ctrl| {
            if button::toggle(ui, ctrl, t!("ayarlar.kenar_daralt"), rail) {
                app.set_rail(!rail);
            }
        });
        row_switch(self, ui, w, Pos::Last, 76.0, t!("ayarlar.arka_planda_cal"), if cfg!(target_os = "macos") { t!("ayarlar.cikmak_icin") } else { t!("ayarlar.pencere_kuculur") }, |app, ui, ctrl| {
            if button::toggle(ui, ctrl, t!("ayarlar.arka_planda_cal"), bg) {
                app.close_to_background = !bg;
                let _ = app.engine.db.set("kapatinca", if app.close_to_background { "arka" } else { "cik" });
            }
        });
    }

    /// Chill Vibes'ın kişiselleştirmesi (yalnız tema Chill iken).
    fn settings_chill(&mut self, ui: &mut egui::Ui, w: f32) {
        use crate::ui::chill::prefs::{self, Accent, Backdrop, Banner, PlayStyle, Side};
        group(ui, t!("chill.ayar_grup"));
        let p = prefs::get();
        let save = |app: &mut App, n: prefs::Prefs| {
            prefs::set(n);
            let db = app.engine.db.clone();
            prefs::save(&n, |k, v| {
                let _ = db.set(k, v);
            });
        };
        row(self, ui, w, Pos::First, 76.0, t!("chill.ayar_vurgu"), t!("chill.ayar_vurgu_alt"), |app, ui, ctrl| {
            // Degradeli yuvarlak gözler; seçilinin çevresinde halka.
            let d = 30.0;
            let mut x = ctrl.right() - d / 2.0 - 2.0;
            for a in Accent::ALL.iter().rev() {
                let c = egui::pos2(x, ctrl.center().y);
                let r = Rect::from_center_size(c, egui::Vec2::splat(d));
                let resp = kit::click(ui, r.expand(3.0), ("chill-vurgu", a.key()), a.label()).on_hover_text(a.label()).on_hover_cursor(egui::CursorIcon::PointingHand);
                let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
                let rr = r.expand(1.5 * hv);
                let stops = a.stops(None);
                if *a == Accent::Cover {
                    // Kapaktan: dört renkli dilimli göz.
                    ui.painter().circle_filled(c, rr.width() / 2.0, egui::Color32::from_rgb(236, 232, 240));
                    for (i, col) in [egui::Color32::from_rgb(236, 120, 120), egui::Color32::from_rgb(240, 196, 96), egui::Color32::from_rgb(96, 186, 160), egui::Color32::from_rgb(112, 120, 230)].into_iter().enumerate() {
                        let a0 = i as f32 * std::f32::consts::FRAC_PI_2;
                        let pts: Vec<egui::Pos2> = std::iter::once(c).chain((0..=8).map(|k| {
                            let t = a0 + std::f32::consts::FRAC_PI_2 * k as f32 / 8.0;
                            c + egui::vec2(t.cos(), t.sin()) * (rr.width() / 2.0 - 3.0)
                        })).collect();
                        ui.painter().add(egui::Shape::convex_polygon(pts, col, egui::Stroke::NONE));
                    }
                } else {
                    kit::round_gradient(ui, rr, rr.width() / 2.0, stops[0], stops[2], true);
                }
                if p.accent == *a {
                    ui.painter().circle_stroke(c, d / 2.0 + 4.0, egui::Stroke::new(2.0, ds::text()));
                }
                if resp.clicked() {
                    save(app, prefs::Prefs { accent: *a, ..p });
                }
                x -= d + 12.0;
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, t!("chill.ayar_oynat"), t!("chill.ayar_oynat_alt"), |app, ui, ctrl| {
            if let Some(v) = chips(ui, ctrl, "chill-oynat", &[(PlayStyle::Ink, t!("chill.oynat_siyah")), (PlayStyle::Accent, t!("chill.oynat_vurgu"))], p.play) {
                save(app, prefs::Prefs { play: v, ..p });
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, t!("chill.ayar_zemin"), t!("chill.ayar_zemin_alt"), |app, ui, ctrl| {
            if let Some(v) = chips(ui, ctrl, "chill-zemin", &[(Backdrop::Cover, t!("chill.zemin_kapak")), (Backdrop::Fixed, t!("chill.zemin_sabit")), (Backdrop::Plain, t!("chill.zemin_duz"))], p.backdrop) {
                save(app, prefs::Prefs { backdrop: v, ..p });
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, t!("chill.ayar_afis"), t!("chill.ayar_afis_alt"), |app, ui, ctrl| {
            if let Some(v) = chips(ui, ctrl, "chill-afis", &[(Banner::Photo, t!("chill.afis_foto")), (Banner::Blur, t!("chill.afis_bulanik")), (Banner::Color, t!("chill.afis_renk"))], p.banner) {
                save(app, prefs::Prefs { banner: v, ..p });
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, t!("chill.ayar_sag"), t!("chill.ayar_sag_alt"), |app, ui, ctrl| {
            if let Some(v) = chips(ui, ctrl, "chill-sag", &[(Side::Artists, t!("chill.sag_sanatcilar")), (Side::UpNext, t!("chill.sag_siradaki"))], p.side) {
                save(app, prefs::Prefs { side: v, ..p });
            }
        });
        let corner = if p.radius <= 10.0 { 8 } else if p.radius <= 17.0 { 14 } else { 22 };
        row(self, ui, w, Pos::Middle, 76.0, t!("chill.ayar_kose"), t!("chill.ayar_kose_alt"), |app, ui, ctrl| {
            if let Some(v) = chips(ui, ctrl, "chill-kose", &[(8, t!("chill.kose_keskin")), (14, t!("chill.kose_orta")), (22, t!("chill.kose_yumusak"))], corner) {
                save(app, prefs::Prefs { radius: v as f32, ..p });
            }
        });
        row_switch(self, ui, w, Pos::Middle, 76.0, t!("chill.ayar_sik"), t!("chill.ayar_sik_alt"), |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "chill-sik", p.compact) {
                save(app, prefs::Prefs { compact: !p.compact, ..p });
            }
        });
        row_switch(self, ui, w, Pos::Middle, 76.0, t!("chill.ayar_canli"), t!("chill.ayar_canli_alt"), |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "chill-canli", p.live) {
                save(app, prefs::Prefs { live: !p.live, ..p });
            }
        });
        row_switch(self, ui, w, Pos::Middle, 76.0, t!("chill.ayar_isilti"), t!("chill.ayar_isilti_alt"), |app, ui, ctrl| {
            if button::toggle(ui, ctrl, "chill-isilti", p.glow) {
                save(app, prefs::Prefs { glow: !p.glow, ..p });
            }
        });
        row(self, ui, w, Pos::Last, 76.0, t!("chill.ayar_sifirla"), t!("chill.ayar_sifirla_alt"), |app, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "chill-sifirla", t!("chill.sifirla"), Some(Icon::Refresh));
            if resp.clicked() {
                save(app, prefs::Prefs::default());
            }
        });
    }

    fn settings_privacy(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, t!("ayarlar.gizlilik"));
        let private = self.engine.state.lock().unwrap().private_session;
        row_switch(self, ui, w, Pos::First, 76.0, t!("ayarlar.gizli_oturum"), t!("ayarlar.gizli_oturum_aciklama"), |app, ui, ctrl| {
            if button::toggle(ui, ctrl, t!("ayarlar.gizli_oturum"), private) {
                app.engine.send(Cmd::SetPrivate(!private));
            }
        });
        row(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.dinleme_gecmisi"), t!("ayarlar.dinleme_gecmisi_aciklama"), |app, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-gecmis", t!("ayarlar.temizle"), Some(Icon::Trash));
            if resp.clicked() {
                app.dialog = Some(Dialog::confirm(t!("ayarlar.dinleme_gecmisi_sil"), t!("ayarlar.dinleme_gecmisi_sil_govde"), t!("ayarlar.temizle"), Confirmed::ClearHistory));
            }
        });
        let n = self.search_history.len();
        let desc = if n == 1 { t!("ayarlar.kayitli_arama_1", n = n) } else { t!("ayarlar.kayitli_arama", n = n) };
        row(self, ui, w, Pos::Last, 76.0, t!("ayarlar.arama_gecmisi"), &desc, |app, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-arama", t!("ayarlar.temizle"), Some(Icon::Trash));
            if resp.clicked() {
                app.dialog = Some(Dialog::confirm(t!("ayarlar.arama_gecmisi_sil"), t!("ayarlar.arama_gecmisi_sil_govde"), t!("ayarlar.temizle"), Confirmed::ClearSearchHistory));
            }
        });
        // Çalınmasın denen sanatçılar: tek tek geri alınır.
        let hidden: Vec<(String, String)> = self.engine.state.lock().unwrap().hidden_artists.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        if !hidden.is_empty() {
            group(ui, t!("ayarlar.gizli_sanatcilar"));
            let n = hidden.len();
            for (i, (key, name)) in hidden.into_iter().enumerate() {
                row(self, ui, w, pos_of(i, n), 60.0, &name, "", |app, ui, ctrl| {
                    let (_, b) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, ("gizli-sanatci", key.as_str()), t!("ayarlar.yeniden_cal"), Some(Icon::Refresh));
                    if b.clicked() {
                        app.engine.send(Cmd::HideArtist(key.clone(), name.clone(), false));
                    }
                });
            }
        }
    }

    fn settings_storage(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, t!("ayarlar.depolama"));
        // Boyut her karede diskten okunmasın: birkaç saniyede bir tazelenir.
        let id = ui.make_persistent_id("ayar-onbellek-boyut");
        let now = ui.input(|i| i.time);
        let cached: Option<(f64, u64)> = ui.data(|d| d.get_temp(id));
        let size = match cached {
            Some((t, s)) if now - t < 3.0 => s,
            _ => {
                let s = images::cache_size();
                ui.data_mut(|d| d.insert_temp(id, (now, s)));
                s
            }
        };
        let mb = size as f64 / 1_048_576.0;
        let limit = self.engine.db.get("onbellek_siniri").ok().flatten().and_then(|v| v.parse::<u64>().ok()).unwrap_or(500);
        row(self, ui, w, if ds::TOUCH { Pos::Only } else { Pos::First }, 76.0, t!("ayarlar.kapak_onbellegi"), &format!("{mb:.1} MB"), |app, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-onbellek", t!("ayarlar.temizle"), Some(Icon::Broom));
            if resp.clicked() {
                app.dialog = Some(Dialog::confirm(t!("ayarlar.kapak_onbellegi_sil"), t!("ayarlar.kapak_onbellegi_sil_govde"), t!("ayarlar.temizle"), Confirmed::ClearCache));
                ui.data_mut(|d| d.remove::<(f64, u64)>(id));
            }
        });
        let fmt_mb = |mb: f64| if mb >= 1000.0 { format!("{:.1} GB", mb / 1000.0) } else { format!("{mb:.0} MB") };
        let usage = t!("ayarlar.onbellek_kullanim", kullanilan = fmt_mb(mb), sinir = fmt_mb(limit as f64));
        let fill = (mb / limit.max(1) as f64).clamp(0.0, 1.0) as f32;
        row_bar(self, ui, w, Pos::Middle, 86.0, t!("ayarlar.onbellek_siniri"), &usage, fill, |app, ui, ctrl| {
            let mut x = ctrl.right();
            for l in CACHE_LIMITS.iter().rev() {
                let label = if *l >= 1000 { format!("{} GB", l / 1000) } else { format!("{l} MB") };
                let gw = kit::galley(ui, &label, ds::body(), ds::text(), 120.0).size().x + 28.0;
                x -= gw;
                let (_, clicked) = button::chip(ui, pos2(x, ctrl.center().y - 16.0), ("sinir", *l), &label, limit == *l);
                if clicked {
                    let _ = app.engine.db.set("onbellek_siniri", &l.to_string());
                    let bytes = l * 1_048_576;
                    // Hemen uygula; boyut yeniden ölçülsün.
                    let ctx = ui.ctx().clone();
                    std::thread::spawn(move || {
                        images::prune_cache(bytes);
                        crate::ui::ds::tick(&ctx);
                    });
                    ui.data_mut(|d| d.remove::<(f64, u64)>(id));
                }
                x -= ds::S2;
            }
        });
        let dir = crate::config_dir();
        // Telefonda klasör açılamaz (düğme hiçbir şey yapmıyordu) ve iç yol anlamsız.
        if ds::TOUCH {
            return;
        }
        row(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.ayar_aktar"), t!("ayarlar.ayar_aktar_aciklama"), |app, ui, ctrl| {
            let (r, b) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-ice", t!("ayarlar.ice_aktar"), Some(Icon::Download));
            if b.clicked()
                && let Some(path) = crate::dialogs::pick_json(t!("ayarlar.ice_aktar"))
            {
                let ctx = ui.ctx().clone();
                app.import_settings(&ctx, &path);
            }
            let (_, b) = button::pill(ui, pos2(r.left() - ds::S2, ctrl.center().y), Align2::RIGHT_CENTER, "ayar-disa", t!("ayarlar.disa_aktar"), Some(Icon::Share));
            if b.clicked()
                && let Some(path) = crate::dialogs::save_json(t!("ayarlar.disa_aktar"), "soundify-ayarlar.json")
            {
                match std::fs::write(&path, app.export_settings()) {
                    Ok(()) => app.engine.notify(crate::engine::ToastKind::Success, t!("ayarlar.disa_tamam")),
                    Err(e) => app.engine.notify(crate::engine::ToastKind::Error, t!("ayarlar.aktar_hata", hata = e)),
                }
            }
        });
        row(self, ui, w, Pos::Last, 76.0, t!("ayarlar.veriler"), &t!("ayarlar.veriler_aciklama", yol = dir.display()), |_, ui, ctrl| {
            let (_, resp) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-klasor", t!("ayarlar.klasoru_ac"), Some(Icon::Folder));
            if resp.clicked() {
                open_folder(&dir);
            }
        });
    }

    /// Ayarlar dosyası: kişisel ayarlar (hesaplar, geçmiş, önbellek ve bu bilgisayara özgü
    /// klasör/aygıt seçimleri hariç), kısayollar ve kullanıcı tema dosyaları.
    pub(crate) fn export_settings(&self) -> String {
        let mut kv = serde_json::Map::new();
        for k in PORTABLE_KEYS {
            if let Ok(Some(v)) = self.engine.db.get(k) {
                kv.insert(k.to_string(), v.into());
            }
        }
        let mut themes = serde_json::Map::new();
        if let Ok(rd) = std::fs::read_dir(crate::ui::theme::user_dir()) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| x == "json")
                    && let (Some(name), Ok(text)) = (p.file_name(), std::fs::read_to_string(&p))
                {
                    themes.insert(name.to_string_lossy().to_string(), text.into());
                }
            }
        }
        serde_json::to_string_pretty(&serde_json::json!({ "soundify_ayarlar": 1, "surum": env!("CARGO_PKG_VERSION"), "ayarlar": kv, "temalar": themes })).unwrap_or_default()
    }

    /// Ayarlar dosyasını uygula: anahtarlar yazılır, tema dosyaları klasöre konur; tema, vurgu,
    /// yoğunluk ve kısayollar hemen, geri kalanı yeniden açılışta.
    pub(crate) fn import_settings(&mut self, ctx: &egui::Context, path: &std::path::Path) {
        let parsed: Result<serde_json::Value, String> = std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()));
        let v = match parsed {
            Ok(v) if v.get("soundify_ayarlar").is_some() => v,
            Ok(_) => return self.engine.notify(crate::engine::ToastKind::Error, t!("ayarlar.aktar_hata", hata = t!("ayarlar.aktar_degil"))),
            Err(e) => return self.engine.notify(crate::engine::ToastKind::Error, t!("ayarlar.aktar_hata", hata = e)),
        };
        let mut n = 0;
        if let Some(o) = v.get("ayarlar").and_then(|o| o.as_object()) {
            for (k, val) in o {
                if PORTABLE_KEYS.contains(&k.as_str())
                    && let Some(s) = val.as_str()
                {
                    let _ = self.engine.db.set(k, s);
                    n += 1;
                }
            }
        }
        if let Some(o) = v.get("temalar").and_then(|o| o.as_object()) {
            let dir = crate::ui::theme::user_dir();
            let _ = std::fs::create_dir_all(&dir);
            for (name, text) in o {
                // Yalnız düz dosya adı (klasör dışına yazılmaz).
                let safe = std::path::Path::new(name).file_name().is_some_and(|f| f == name.as_str()) && name.ends_with(".json");
                if safe && let Some(t) = text.as_str() {
                    let _ = std::fs::write(dir.join(name), t);
                }
            }
        }
        let db = self.engine.db.clone();
        let kv = |k: &str| db.get(k).ok().flatten();
        self.reload_themes();
        self.accent_pref = crate::ui::theme::AccentPref::from_kv(kv("vurgu").as_deref());
        self.density_pref = match kv("yogunluk").as_deref() {
            Some("rahat") => Some(crate::ui::theme::Density::Comfortable),
            Some("sik") => Some(crate::ui::theme::Density::Compact),
            _ => None,
        };
        self.hype_offset = kv("cosku_gecikme").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        self.hype.gain = kv("cosku_yogunluk").and_then(|v| v.parse().ok()).unwrap_or(1.0);
        self.awake_pref = kv("uyutma").as_deref() == Some("1");
        crate::ui::chill::prefs::set(crate::ui::chill::prefs::load(kv));
        self.keymap = crate::ui::keymap::Keymap::from_kv(kv("kisayollar").as_deref());
        crate::ui::keymap::set_menu_keymap(&self.keymap);
        let pref = crate::ui::ThemePref::from_kv(kv("tema").as_deref());
        self.set_theme_pref(ctx, pref);
        self.engine.notify(crate::engine::ToastKind::Success, t!("ayarlar.ice_tamam", n = n));
    }

    fn settings_shortcuts(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, t!("ayarlar.klavye_kisayollari"));
        // Değiştirilebilenler: kısayol(lar), "Değiştir" (sıradaki tuşu bekler), değiştirildiyse sıfırla.
        let rows: Vec<(crate::ui::actions::Action, Vec<String>, bool)> = crate::ui::keymap::DEFAULTS
            .iter()
            .map(|(a, _)| (*a, self.keymap.chords(*a).iter().map(|c| kit::keys(&c.display()).into_owned()).collect(), self.keymap.changed(*a)))
            .collect();
        let capturing = self.capturing;
        let n = rows.len();
        for (i, (a, keys, changed)) in rows.into_iter().enumerate() {
            let label = crate::ui::keymap::action_label(a);
            let mut shown = keys.join("  /  ");
            if a == crate::ui::actions::Action::PlayPause {
                let space = t!("ayarlar.ks_bosluk").to_string();
                shown = if shown.is_empty() { space } else { format!("{space}  /  {shown}") };
            }
            if shown.is_empty() {
                shown = t!("ayarlar.ks_yok").to_string();
            }
            row(self, ui, w, pos_of(i, n), 48.0, label, "", |app, ui, ctrl| {
                let waiting = capturing == Some(a);
                let (r, b) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, ("ks-degistir", i), if waiting { t!("ayarlar.ks_bekleniyor") } else { t!("ayarlar.ks_degistir") }, None);
                if b.clicked() {
                    app.capturing = if waiting { None } else { Some(a) };
                }
                let mut right = r.left() - ds::S2;
                if changed {
                    let reset = Rect::from_center_size(pos2(right - 14.0, ctrl.center().y), vec2(28.0, 28.0));
                    if button::IconButton::new(Icon::Refresh, t!("ayarlar.ks_varsayilan")).id(("ks-sifirla", i)).tip(t!("ayarlar.ks_varsayilan")).glyph(16.0).show(ui, reset).clicked() {
                        app.set_shortcut(a, None);
                    }
                    right = reset.left() - ds::S2;
                }
                let g = kit::galley(ui, &shown, ds::time(), if waiting { ds::green() } else { ds::text() }, 300.0);
                let kr = Align2::RIGHT_CENTER.anchor_size(pos2(right, ctrl.center().y), g.size() + vec2(16.0, 8.0));
                ui.painter().rect_filled(kr, 6.0, ds::hover());
                ui.painter().galley_with_override_text_color(kr.min + vec2(8.0, 4.0), g, if waiting { ds::green() } else { ds::text() });
            });
        }
        if cfg!(target_os = "macos") {
            kit::space(ui, vec2(w, 6.0));
            let r = kit::space(ui, vec2(w, 20.0));
            kit::text(ui, r.left_center() + vec2(18.0, 0.0), Align2::LEFT_CENTER, t!("ayarlar.ks_macos_not"), ds::small(), ds::text3(), w - 36.0);
        }
        // Sabitler (değişmez): sarma, kaydırma, liste, kapat.
        group(ui, t!("ayarlar.ks_sabit"));
        let fixed = [
            (t!("ayarlar.ks_sar"), "⇧ →  /  ⇧ ←".to_string()),
            (t!("ayarlar.ks_kaydir"), "Home  /  End  /  PgUp  /  PgDn".to_string()),
            (t!("ayarlar.ks_orta_tus"), t!("ayarlar.ks_orta_tus_tus").to_string()),
            (t!("ayarlar.ks_liste"), "↑ ↓  /  Enter".to_string()),
            (t!("ayarlar.ks_kapat"), "Esc".to_string()),
        ];
        let n = fixed.len();
        for (i, (what, keys)) in fixed.into_iter().enumerate() {
            let keys = kit::keys(&keys).into_owned();
            row(self, ui, w, pos_of(i, n), 46.0, what, "", |_, ui, ctrl| {
                let g = kit::galley(ui, &keys, ds::time(), ds::text(), 300.0);
                let r = Align2::RIGHT_CENTER.anchor_size(ctrl.right_center(), g.size() + vec2(16.0, 8.0));
                ui.painter().rect_filled(r, 6.0, ds::hover());
                ui.painter().galley_with_override_text_color(r.min + vec2(8.0, 4.0), g, ds::text());
            });
        }
    }

    fn settings_about(&mut self, ui: &mut egui::Ui, w: f32) {
        group(ui, t!("ayarlar.hakkinda"));
        let ver = format!("Soundify {}", env!("CARGO_PKG_VERSION"));
        row(self, ui, w, Pos::First, 76.0, &ver, t!("ayarlar.surum_aciklama"), |_, _, _| {});
        // Güncelleme ve günlük klasörü masaüstünde (telefonda uygulama mağazası/Xcode günceller).
        if !ds::TOUCH {
            // Güncellemeler: otomatik denetim ve şimdi denetle / güncelle.
            let up = self.engine.state.lock().unwrap().update.clone();
            let auto = self.engine.db.get("guncelleme_denetle").ok().flatten().as_deref() != Some("0");
            row_switch(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.guncelleme_denetle"), t!("ayarlar.guncelleme_denetle_aciklama"), |app, ui, ctrl| {
                if button::toggle(ui, ctrl, t!("ayarlar.guncelleme_denetle"), auto) {
                    let _ = app.engine.db.set("guncelleme_denetle", if auto { "0" } else { "1" });
                }
            });
            // Eylem: Some(true) güncelle, Some(false) şimdi denetle.
            let (desc, action) = match (&up.available, up.progress, up.checking) {
                (Some(r), Some(p), _) => (t!("ayarlar.indiriliyor", surum = r.version, yuzde = format!("{:.0}", p * 100.0)), None),
                (Some(r), None, _) => (t!("ayarlar.hazir", surum = r.version), Some(true)),
                (None, _, true) => (t!("ayarlar.denetleniyor").to_string(), None),
                (None, _, false) if up.checked => (t!("ayarlar.guncel").to_string(), Some(false)),
                (None, _, false) => (String::new(), Some(false)),
            };
            row(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.surum"), &desc, |app, ui, ctrl| {
                if let Some(install) = action {
                    let (text, icon) = if install { (t!("ayarlar.guncelle"), Icon::Download) } else { (t!("ayarlar.simdi_denetle"), Icon::Refresh) };
                    let (_, b) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-guncelle", text, Some(icon));
                    if b.clicked() {
                        app.engine.send(if install { Cmd::InstallUpdate } else { Cmd::CheckUpdate(true) });
                    }
                }
            });
            // Günlük dosyası (sorun bildirirken gönderilir): klasörde göster.
            row(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.gunluk"), t!("ayarlar.gunluk_aciklama"), |_, ui, ctrl| {
                let (_, b) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-gunluk", t!("ayarlar.klasorde_goster"), Some(Icon::FolderOpen));
                if b.clicked() && !cfg!(test) {
                    open_folder(&crate::config_dir());
                }
            });
        }
        // Lisanslar ve teşekkürler: kullanılan açık kaynak parçalar, yazı tipleri ve fotoğraflar.
        let open_id = ui.make_persistent_id("ayar-lisanslar-acik");
        let open: bool = ui.data(|d| d.get_temp(open_id)).unwrap_or(false);
        row(self, ui, w, Pos::Middle, 76.0, t!("ayarlar.lisanslar"), t!("ayarlar.lisanslar_aciklama"), |_, ui, ctrl| {
            let (_, b) = button::pill(ui, ctrl.right_center(), Align2::RIGHT_CENTER, "ayar-lisanslar", if open { t!("ayarlar.gizle") } else { t!("ayarlar.goster") }, Some(Icon::Info));
            if b.clicked() {
                ui.data_mut(|d| d.insert_temp(open_id, !open));
            }
        });
        if open {
            // Açılan liste kartın devamıdır: üstündeki satıra bitişik, aynı zemin, aynı
            // ayırıcı. Önceden kendi başına, köşesiz ve başka renkte bir kutu olarak
            // satırların arasına düşüyordu.
            let text = credits().join("\n");
            let g = kit::galley_wrapped(ui, &text, ds::small(), ds::text2(), w - 36.0, 60);
            let r = kit::space(ui, vec2(w, g.size().y + 28.0));
            ui.add_space(-ui.spacing().item_spacing.y);
            ui.painter().rect_filled(r, CornerRadius::ZERO, row_bg());
            ui.painter().line_segment([r.left_top() + vec2(18.0, 0.0), r.right_top() - vec2(18.0, 0.0)], egui::Stroke::new(1.0, ds::divider()));
            ui.painter().galley(pos2(r.left() + 18.0, r.top() + 14.0), g, ds::text2());
        }
        // Bellek: işletim sisteminin gördüğü ayak izi (Etkinlik Monitörü'ndeki değer).
        let id = ui.make_persistent_id("ayar-bellek");
        let now = ui.input(|i| i.time);
        let cached: Option<(f64, u64)> = ui.data(|d| d.get_temp(id));
        let mem = match cached {
            Some((t, m)) if now - t < 2.0 => Some(m),
            _ => crate::memory_footprint().inspect(|m| {
                ui.data_mut(|d| d.insert_temp(id, (now, *m)));
            }),
        };
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(2));
        let label = mem.map_or(t!("ayarlar.bilinmiyor").to_string(), |m| format!("{:.0} MB", m as f64 / 1_048_576.0));
        row(self, ui, w, Pos::Last, 64.0, t!("ayarlar.bellek_kullanimi"), "", |_, ui, ctrl| {
            kit::text(ui, ctrl.right_center(), Align2::RIGHT_CENTER, &label, ds::title_bold(), ds::text(), 160.0);
            icons::paint_at(ui.painter(), pos2(ctrl.right() - kit::galley(ui, &label, ds::title_bold(), ds::text(), 160.0).size().x - 18.0, ctrl.center().y), 18.0, Icon::Memory, ds::text2());
        });
    }
}

/// Açılışta açılacak sayfalar: kayıtlı değer `SOUNDIFY_ROUTE` ile aynı adları kullanır
/// (bkz. `App::build`); boş değer ana sayfa.
const START_PAGES: [&str; 6] = ["", "library", "liked", "list:recent", "browse", "now"];

/// Açılış sayfasının seçili dildeki adı.
fn start_page_label(id: &str) -> &'static str {
    match id {
        "library" => t!("baslangic.sayfa_kitaplik"),
        "liked" => t!("kenar.begenilenler"),
        "list:recent" => t!("kenar.son_calinanlar"),
        "browse" => t!("kenar.goz_at"),
        "now" => t!("baslangic.sayfa_caliniyor"),
        _ => t!("kenar.ana_sayfa"),
    }
}

fn group(ui: &mut egui::Ui, title: &str) {
    // Aramada başlık ilk eşleşen satıra dek bekler.
    if FILTER.with(|f| {
        let mut f = f.borrow_mut();
        if f.0.is_empty() {
            return false;
        }
        f.1 = Some(title.to_string());
        true
    }) {
        return;
    }
    draw_group(ui, title);
}

fn draw_group(ui: &mut egui::Ui, title: &str) {
    ui.add_space(ds::S5);
    let r = kit::space(ui, vec2(ui.available_width(), 30.0));
    let font = if crate::ui::chill::active() { crate::fonts::bold(21.0) } else { ds::h3() };
    kit::text(ui, r.left_center(), Align2::LEFT_CENTER, title, font, ds::text(), r.width());
    ui.add_space(ds::S2);
}

/// Tek satır: solda başlık + açıklama, sağda `control`'ün çizdiği denetim (alanı verilir).
#[allow(clippy::too_many_arguments)]
fn row(app: &mut App, ui: &mut egui::Ui, w: f32, pos: Pos, h: f32, title: &str, desc: &str, control: impl FnOnce(&mut App, &mut egui::Ui, Rect)) {
    row_impl(app, ui, w, pos, h, title, desc, false, None, control);
}

/// Açıklamasının altında doluluk çubuğu olan satır (önbellek kullanımı): çubuk başlık bloğunun
/// bir parçası, satırın boş bir köşesinde değil.
#[allow(clippy::too_many_arguments)]
fn row_bar(app: &mut App, ui: &mut egui::Ui, w: f32, pos: Pos, h: f32, title: &str, desc: &str, fill: f32, control: impl FnOnce(&mut App, &mut egui::Ui, Rect)) {
    row_impl(app, ui, w, pos, h, title, desc, false, Some(fill), control);
}

/// Yalnız aç/kapa anahtarı olan satır: dar ekranda da anahtar başlığın yanında (iOS gibi),
/// alt satıra inmez.
fn row_switch(app: &mut App, ui: &mut egui::Ui, w: f32, pos: Pos, h: f32, title: &str, desc: &str, control: impl FnOnce(&mut App, &mut egui::Ui, Rect)) {
    row_impl(app, ui, w, pos, h, title, desc, true, None, control);
}

/// Dışa aktarılan ayar anahtarları: hesap, geçmiş, önbellek, bu bilgisayara özgü yollar ve
/// aygıtlar yok.
const PORTABLE_KEYS: [&str; 54] = [
    "spotify_connect", "connect_yayin", "atlama_adimi", "ses_adimi", "ses_isleme", "dokum_bosta", "dil", "tema", "vurgu", "yogunluk", "oynatici_zemin", "ses_stili", "arayuz_olcegi", "hareketi_azalt", "canli_zemin", "cosku", "sanatci_surpriz", "mini_tema", "etkinlik_paneli", "kenar_ray", "kapatinca", "bellek_profili", "gizli_oneriler", "gizli_sanatcilar", "onbellek_siniri", "guncelleme_denetle", "kenar_genislik", "mini_boyut", "simdi_zemin", "kapak_stili", "kalan_sure", "soz_boyutu", "kutuphane_sira", "sabitli", "ana_raflar", "kisayollar", "kare_hizi", "oyun_kipi", "oyun_listesi", "kare_gostergesi", "cosku_gecikme", "cosku_yogunluk", "acilista_cal", "acilis_sayfasi", "uyutma", "chill_vurgu", "chill_zemin", "chill_afis", "chill_sag", "chill_kose", "chill_sik", "chill_canli", "chill_isilti", "chill_oynat",
];

/// Ayar satırının zemini: içerik kartının üstünde duran temada (Chill Vibes) kartla aynı renk
/// kaybolmasın diye menü beyazı.
fn row_bg() -> egui::Color32 {
    if ds::look().nav == crate::ui::theme::Nav::TopTabs { egui::Color32::from_white_alpha(225) } else { ds::surface() }
}

/// Satır kartının köşesi (Chill'de kartlarla aynı yumuşaklıkta).
fn row_r() -> u8 {
    if crate::ui::chill::active() { (crate::ui::chill::prefs::card_r() * 0.8).round() as u8 } else { ds::r_m() as u8 }
}

/// Başlık ve açıklamanın altında satır genişliğinde içerik olan satır (tema kartları, renkler).
#[allow(clippy::too_many_arguments)]
/// "Parça girişleri" listesinde bir satırın yüksekliği (ad + sanatçı iki satır).
const INTRO_ROW_H: f32 = 52.0;

/// Giriş satırının yerleşimi: adın alt kenarı, sanatçının üst kenarı (orta çizginin iki yanı)
/// ve sağdaki an ile sil düğmesine binmeyen metin genişliği.
struct IntroRow {
    title_bottom: f32,
    artist_top: f32,
    text_w: f32,
}

fn intro_row_layout(r: Rect, time_w: f32) -> IntroRow {
    let cy = r.center().y;
    // Sağdan: sil düğmesi (30, kenardan 1), 12 boşluk, an, adla arasında 28 boşluk.
    IntroRow { title_bottom: cy + 1.0, artist_top: cy + 3.0, text_w: (r.width() - 31.0 - 12.0 - time_w - 28.0).max(40.0) }
}

fn row_block(app: &mut App, ui: &mut egui::Ui, w: f32, pos: Pos, title: &str, desc: &str, content_h: f32, draw: impl FnOnce(&mut App, &mut egui::Ui, Rect)) {
    let (searching, show, head) = FILTER.with(|f| {
        let mut f = f.borrow_mut();
        if f.0.is_empty() {
            return (false, true, None);
        }
        let hit = title.to_lowercase().contains(&f.0) || desc.to_lowercase().contains(&f.0);
        if hit {
            f.2 += 1;
        }
        (true, hit, if hit { f.1.take() } else { None })
    });
    if !show {
        return;
    }
    if let Some(g) = head {
        draw_group(ui, &g);
    }
    let pos = if searching { Pos::Only } else { pos };
    let tw = w - 36.0;
    let dg = (!desc.is_empty()).then(|| kit::galley_wrapped(ui, desc, ds::small(), ds::text2(), tw, 2));
    let head_h = 18.0 + 20.0 + dg.as_ref().map_or(0.0, |g| 3.0 + g.size().y) + 14.0;
    let r = kit::space(ui, vec2(w, head_h + content_h + 18.0));
    if matches!(pos, Pos::First | Pos::Middle) {
        ui.add_space(-ui.spacing().item_spacing.y);
    }
    let k = row_r();
    let cr = match pos {
        Pos::Only => CornerRadius::same(k),
        Pos::First => CornerRadius { nw: k, ne: k, sw: 0, se: 0 },
        Pos::Last => CornerRadius { nw: 0, ne: 0, sw: k, se: k },
        Pos::Middle => CornerRadius::ZERO,
    };
    ui.painter().rect_filled(r, cr, row_bg());
    if matches!(pos, Pos::Middle | Pos::Last) {
        ui.painter().line_segment([r.left_top() + vec2(18.0, 0.0), r.right_top() - vec2(18.0, 0.0)], egui::Stroke::new(1.0, ds::divider()));
    }
    kit::text(ui, pos2(r.left() + 18.0, r.top() + 18.0), Align2::LEFT_TOP, title, ds::title(), ds::text(), tw);
    if let Some(g) = dg {
        ui.painter().galley_with_override_text_color(pos2(r.left() + 18.0, r.top() + 41.0), g, ds::text2());
    }
    let area = Rect::from_min_size(pos2(r.left() + 18.0, r.top() + head_h), vec2(tw, content_h));
    draw(app, ui, area);
}

/// Temanın küçük önizlemesi: zemin, kenar çubuğu ya da üst sekmeler, kartlar, oynatıcı ve vurgu.
fn theme_preview(p: &egui::Painter, rect: Rect, t: &crate::ui::theme::Theme) {
    use crate::ui::theme::{Backdrop, Nav};
    let pal = t.palette;
    let rad = 10.0;
    match t.look.backdrop {
        Backdrop::Solid => {
            p.rect_filled(rect, rad, pal.bg);
        }
        Backdrop::Gradient { stops, .. } => {
            crate::ui::kit::round_gradient_on(p, rect, rad, stops[0], stops[2], false);
        }
    }
    let inner = rect.shrink(6.0);
    let (side, main) = match t.look.nav {
        Nav::Sidebar => {
            let side = Rect::from_min_max(inner.min, pos2(inner.left() + inner.width() * 0.28, inner.bottom() - 18.0));
            (Some(side), Rect::from_min_max(pos2(side.right() + 5.0, inner.top()), pos2(inner.right(), inner.bottom() - 18.0)))
        }
        Nav::TopTabs => {
            for i in 0..3 {
                p.rect_filled(Rect::from_min_size(pos2(inner.left() + 16.0 + i as f32 * 22.0, inner.top() + 1.0), vec2(18.0, 6.0)), 3.0, if i == 0 { pal.active } else { pal.item });
            }
            let side = Rect::from_min_max(pos2(inner.left(), inner.top() + 12.0), pos2(inner.left() + inner.width() * 0.24, inner.bottom() - 18.0));
            (Some(side), Rect::from_min_max(pos2(side.right() + 5.0, inner.top() + 12.0), pos2(inner.right(), inner.bottom() - 18.0)))
        }
    };
    if let Some(s) = side {
        p.rect_filled(s, 5.0, pal.sidebar);
        for i in 0..4 {
            p.rect_filled(Rect::from_min_size(pos2(s.left() + 5.0, s.top() + 6.0 + i as f32 * 9.0), vec2(s.width() * if i == 0 { 0.7 } else { 0.5 }, 4.0)), 2.0, if i == 0 { pal.text } else { pal.text3 });
        }
    }
    p.rect_filled(main, 5.0, pal.surface);
    p.rect_filled(Rect::from_min_size(main.min + vec2(6.0, 6.0), vec2(main.width() * 0.5, 6.0)), 3.0, pal.text);
    p.rect_filled(Rect::from_min_size(main.min + vec2(6.0, 16.0), vec2(main.width() * 0.35, 4.0)), 2.0, pal.text2);
    for i in 0..3 {
        let x = main.left() + 6.0 + i as f32 * (main.width() - 12.0) / 3.0;
        p.rect_filled(Rect::from_min_size(pos2(x, main.top() + 26.0), vec2((main.width() - 12.0) / 3.0 - 4.0, main.height() - 32.0)), 3.0, pal.item);
    }
    let bar = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 13.0), inner.max);
    p.rect_filled(bar, 5.0, pal.popup);
    p.circle_filled(bar.center(), 4.5, pal.green);
    p.rect_filled(Rect::from_min_size(pos2(bar.center().x + 10.0, bar.center().y - 1.0), vec2(bar.width() * 0.3, 2.0)), 1.0, pal.track);
}

/// Eklentinin adı ve açıklaması.
fn ext_text(id: &str) -> (&'static str, &'static str) {
    use crate::ext::*;
    match id {
        DISCORD => (t!("eklenti.discord"), t!("eklenti.discord_aciklama")),
        LASTFM => (t!("eklenti.lastfm"), t!("eklenti.lastfm_aciklama")),
        NOTIFY => (t!("eklenti.bildirim"), t!("eklenti.bildirim_aciklama")),
        LYRICS_WINDOW => (t!("eklenti.soz_penceresi"), t!("eklenti.soz_penceresi_aciklama")),
        PALETTE => (t!("eklenti.palet"), t!("eklenti.palet_aciklama")),
        HOTKEYS => (t!("eklenti.genel_kisayol"), t!("eklenti.genel_kisayol_aciklama")),
        OBS => (t!("eklenti.obs"), t!("eklenti.obs_aciklama")),
        _ => ("", ""),
    }
}

/// kv'ye bağlı tek satırlık metin kutusu (sağa yaslı). Değişince true.
fn kv_field(app: &mut App, ui: &mut egui::Ui, ctrl: Rect, key: &str, hint: &str, width: f32) -> bool {
    let id = egui::Id::NULL.with(("kv-alan", key.to_string()));
    let mut text: String = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| app.engine.db.get(key).ok().flatten().unwrap_or_default());
    let r = Rect::from_min_max(pos2(ctrl.right() - width.min(ctrl.width()), ctrl.center().y - 16.0), pos2(ctrl.right(), ctrl.center().y + 16.0));
    let resp = kit::put(ui, ("kv-alan", key.to_string()), r, egui::TextEdit::singleline(&mut text).hint_text(hint).margin(egui::vec2(10.0, 7.0)));
    ui.data_mut(|d| d.insert_temp(id, text.clone()));
    if resp.changed() {
        let _ = app.engine.db.set(key, text.trim());
        return true;
    }
    false
}

/// Sağa yaslı seçim hapları (bellek profili deseni). Tıklanan değer döner.
fn chips<T: Copy + PartialEq>(ui: &mut egui::Ui, ctrl: Rect, salt: &str, opts: &[(T, &str)], cur: T) -> Option<T> {
    let mut x = ctrl.right();
    let mut picked = None;
    for (i, (v, label)) in opts.iter().enumerate().rev() {
        let gw = kit::galley(ui, label, ds::body(), ds::text(), 160.0).size().x + 28.0;
        x -= gw;
        if button::chip(ui, pos2(x, ctrl.center().y - 16.0), (salt, i), label, cur == *v).1 {
            picked = Some(*v);
        }
        x -= ds::S2;
    }
    picked
}

#[allow(clippy::too_many_arguments)]
fn row_impl(app: &mut App, ui: &mut egui::Ui, w: f32, pos: Pos, h: f32, title: &str, desc: &str, inline: bool, bar: Option<f32>, control: impl FnOnce(&mut App, &mut egui::Ui, Rect)) {
    // Aramada: başlığı ya da açıklaması eşleşmeyen satır çizilmez; eşleşenler tek tek kart.
    let (searching, show, head) = FILTER.with(|f| {
        let mut f = f.borrow_mut();
        if f.0.is_empty() {
            return (false, true, None);
        }
        let hit = title.to_lowercase().contains(&f.0) || desc.to_lowercase().contains(&f.0);
        if hit {
            f.2 += 1;
        }
        (true, hit, if hit { f.1.take() } else { None })
    });
    if !show {
        return;
    }
    if let Some(g) = head {
        draw_group(ui, &g);
    }
    let pos = if searching { Pos::Only } else { pos };
    if searching {
        ui.add_space(ds::S1);
    }
    // Dar ekranda (telefon) denetim başlığın altına iner: satır iki katlı.
    let narrow = w < 520.0 && !inline;
    let r = kit::space(ui, vec2(w, if narrow { h + 40.0 } else { h }));
    // Grubun satırları bitişik (tek kart): aradaki boşluk geri alınır.
    if matches!(pos, Pos::First | Pos::Middle) {
        ui.add_space(-ui.spacing().item_spacing.y);
    }
    let k = row_r();
    let cr = match pos {
        Pos::Only => CornerRadius::same(k),
        Pos::First => CornerRadius { nw: k, ne: k, sw: 0, se: 0 },
        Pos::Last => CornerRadius { nw: 0, ne: 0, sw: k, se: k },
        Pos::Middle => CornerRadius::ZERO,
    };
    ui.painter().rect_filled(r, cr, row_bg());
    if matches!(pos, Pos::Middle | Pos::Last) {
        ui.painter().line_segment([r.left_top() + vec2(18.0, 0.0), r.right_top() - vec2(18.0, 0.0)], egui::Stroke::new(1.0, ds::divider()));
    }
    let (ctrl, text_area) = if narrow {
        let c = Rect::from_min_max(pos2(r.left() + 18.0, r.bottom() - 48.0), pos2(r.right() - 18.0, r.bottom() - 8.0));
        (c, Rect::from_min_max(r.min, pos2(r.right(), c.top())))
    } else if inline {
        (Rect::from_min_max(pos2(r.right() - 78.0, r.top()), pos2(r.right() - 18.0, r.bottom())), r)
    } else {
        (Rect::from_min_max(pos2(r.right() - (w * 0.46).clamp(240.0, 340.0), r.top()), pos2(r.right() - 18.0, r.bottom())), r)
    };
    let tw = if narrow { r.width() - 36.0 } else { ctrl.left() - r.left() - 36.0 };
    if desc.is_empty() {
        kit::text(ui, pos2(r.left() + 18.0, text_area.center().y), Align2::LEFT_CENTER, title, ds::title(), ds::text(), tw);
    } else {
        // Başlık + açıklama bloğu satırda dikey ortalanır (açıklama iki satıra taşsa da).
        let dg = kit::galley_wrapped(ui, desc, ds::small(), ds::text2(), tw, 2);
        let bar_h = if bar.is_some() { 14.0 } else { 0.0 };
        let block = 20.0 + 3.0 + dg.size().y + bar_h;
        let top = text_area.center().y - block / 2.0 + if narrow { 4.0 } else { 0.0 };
        kit::text(ui, pos2(r.left() + 18.0, top), Align2::LEFT_TOP, title, ds::title(), ds::text(), tw);
        let desc_h = dg.size().y;
        ui.painter().galley_with_override_text_color(pos2(r.left() + 18.0, top + 23.0), dg, ds::text2());
        // Doluluk çubuğu: açıklamanın hemen altında, yazı genişliğince; dolum yumuşakça varır.
        if let Some(fill) = bar {
            let y = top + 23.0 + desc_h + 8.0;
            let bw = tw.min(320.0);
            let track = Rect::from_min_size(pos2(r.left() + 18.0, y), vec2(bw, 6.0));
            let id = ui.make_persistent_id(("ayar-dolum", title));
            let shown: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
            let dt = ui.input(|i| i.unstable_dt).min(1.0 / 30.0);
            let shown = if ds::reduced(ui.ctx()) { fill } else { shown + (fill - shown) * (1.0 - (-9.0 * dt).exp()) };
            ui.data_mut(|d| d.insert_temp(id, shown));
            if (fill - shown).abs() > 0.002 {
                crate::ui::ds::tick(ui.ctx());
            }
            ui.painter().rect_filled(track, 3.0, ds::veil(14));
            let col = if fill > 0.9 { ds::warn() } else { ds::green() };
            let fw = (bw * shown.clamp(0.0, 1.0)).max(if shown > 0.001 { 6.0 } else { 0.0 });
            if fw > 0.0 {
                ui.painter().rect_filled(Rect::from_min_size(track.min, vec2(fw, track.height())), 3.0, col);
            }
        }
    }
    control(app, ui, ctrl);
}

/// Teşekkürler ve lisanslar (Ayarlar → Hakkında). Adlar ve lisans kısaltmaları çevrilmez;
/// açıklama sözcükleri dile uyar (önceden İngilizce arayüzde de Türkçe kalıyordu).
fn credits() -> Vec<String> {
    vec![
        "Inter — Rasmus Andersson (SIL OFL 1.1)".into(),
        "Marcellus — Brian J. Bonislawsky, Astigmatic (SIL OFL 1.1)".into(),
        "Noto Emoji — Google (SIL OFL 1.1)".into(),
        "Phosphor Icons — Helena Zhang, Tobias Fried (MIT)".into(),
        "librespot — librespot-org (MIT)".into(),
        "egui / eframe — Emil Ernerfeldt (MIT / Apache-2.0)".into(),
        t!("ayarlar.k_rust").to_string(),
        t!("ayarlar.k_sozler").to_string(),
        t!("ayarlar.k_fotograflar").to_string(),
        t!("ayarlar.k_marka").to_string(),
    ]
}

pub(crate) fn open_folder(dir: &std::path::Path) {
    let cmd = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(cmd).arg(dir).spawn();
}

#[cfg(test)]
mod tests {
    use super::{Pos, pos_of};

    #[test]
    fn row_positions() {
        assert_eq!(pos_of(0, 1), Pos::Only);
        assert_eq!(pos_of(0, 3), Pos::First);
        assert_eq!(pos_of(1, 3), Pos::Middle);
        assert_eq!(pos_of(2, 3), Pos::Last);
    }
}
