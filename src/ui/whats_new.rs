//! "Yenilikler": uygulama yeni bir sürümle ilk kez açılınca o sürümde gelenler küçük, canlı bir
//! pencerede gösterilir (birkaç sürüm atlandıysa hepsi, yeniden eskiye). Notlar uygulamanın
//! içinde (`assets/yenilikler/<dil>.md`): çevrimdışı da görünür; aynı metin GitHub sürüm notlarına
//! da gider. Üst çubuktaki dişli menüsünden ("Yenilikler") yeniden açılabilir.
//!
//! Canlandırma: karartma solar; kart hafifçe taşarak büyür ve yükselir; başlık şeridinde logonun
//! renklerinden akan degrade ve açılışta bir avuç konfeti; maddeler sırayla soldan kayarak gelir.
//! "Hareketi azalt" açıksa hepsi bir anda.

use eframe::egui::{self, Align2, Color32, Mesh, Pos2, Rect, Sense, Vec2, pos2, vec2};

use crate::{
    icons::{self, Icon},
    ui::{App, ds, kit},
};

/// Logonun renkleri (mor, mavi, turkuaz).
const PALETTE: [Color32; 3] = [Color32::from_rgb(0x7b, 0x6c, 0xff), Color32::from_rgb(0x1f, 0xc6, 0xff), Color32::from_rgb(0x19, 0xe0, 0xb4)];

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Item {
    pub icon: Icon,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Section {
    pub version: String,
    pub items: Vec<Item>,
}

/// Açık "Yenilikler" penceresi.
pub(crate) struct WhatsNew {
    sections: Vec<Section>,
    /// Açıldığı an (ilk çizimde yazılır) ve kapanmaya başladığı an.
    opened_at: Option<f64>,
    closing_at: Option<f64>,
}

/// Dilin notları (yoksa Türkçe).
fn notes() -> &'static str {
    match crate::i18n::lang() {
        "en" => include_str!("../../assets/yenilikler/en.md"),
        _ => include_str!("../../assets/yenilikler/tr.md"),
    }
}

fn icon_of(tag: &str) -> Icon {
    match tag {
        "istatistik" => Icon::ChartBar,
        "soz" => Icon::Lyrics,
        "ses" => Icon::Waveform,
        "telefon" => Icon::Phone,
        "kilit" => Icon::Lock,
        "hiz" => Icon::Gauge,
        "guvenlik" => Icon::Verified,
        "duzelt" => Icon::CheckCircle,
        "guncelle" => Icon::Download,
        _ => Icon::Sparkle,
    }
}

/// Not dosyasını bölümlere ayır: "## 0.2.6" başlıkları, "- [simge] Başlık: açıklama" maddeleri.
pub(crate) fn parse(text: &str) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(v) = line.strip_prefix("## ") {
            out.push(Section { version: v.trim().to_string(), items: Vec::new() });
        } else if let Some(rest) = line.strip_prefix("- ")
            && let Some(sec) = out.last_mut()
        {
            let (tag, rest) = match rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
                Some((t, r)) => (t.trim(), r.trim()),
                None => ("", rest),
            };
            let (title, body) = rest.split_once(": ").map_or((rest, ""), |(a, b)| (a, b));
            sec.items.push(Item { icon: icon_of(tag), title: title.trim().to_string(), body: body.trim().to_string() });
        }
    }
    out
}

/// Gösterilecek bölümler: `seen`'den yeni olup `current`'ı geçmeyenler, yeniden eskiye. `seen` yoksa
/// yalnız şimdiki sürüm.
pub(crate) fn pending(sections: &[Section], seen: Option<&str>, current: &str) -> Vec<Section> {
    sections
        .iter()
        .filter(|s| !crate::update::is_newer(&s.version, current))
        .filter(|s| match seen {
            Some(v) => crate::update::is_newer(&s.version, v),
            None => s.version == current,
        })
        .filter(|s| !s.items.is_empty())
        .cloned()
        .collect()
}

impl WhatsNew {
    /// Açılışta: bu sürüm görülmediyse pencere. Yeni kurulumda (kurulum bitmemiş) gösterilmez,
    /// yalnız sürüm kaydedilir. Kaydedilecek sürüm de döner.
    pub(crate) fn on_start(seen: Option<String>, setup_done: bool) -> (Option<Self>, Option<String>) {
        let current = crate::update::current_version();
        if seen.as_deref() == Some(current.as_str()) {
            return (None, None);
        }
        if !setup_done {
            return (None, Some(current));
        }
        let secs = pending(&parse(notes()), seen.as_deref(), &current);
        if secs.is_empty() {
            return (None, Some(current));
        }
        (Some(Self { sections: secs, opened_at: None, closing_at: None }), Some(current))
    }

    /// Menüden: son üç sürümün notları.
    pub(crate) fn recent() -> Self {
        let current = crate::update::current_version();
        let secs: Vec<Section> = parse(notes()).into_iter().filter(|s| !crate::update::is_newer(&s.version, &current) && !s.items.is_empty()).take(3).collect();
        Self { sections: secs, opened_at: None, closing_at: None }
    }
}

/// Yaylı giriş (hafif taşar): 0..1 → 0..~1.06..1.
fn back_out(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0) - 1.0;
    let c = 1.6;
    1.0 + (c + 1.0) * x * x * x + c * x * x
}

fn hash(x: f32) -> f32 {
    ((x * 12.9898).sin() * 43758.547).fract().abs()
}

impl App {
    /// "Yenilikler" penceresini çiz (açıksa). Kapanınca durum bırakılır.
    pub(crate) fn whats_new(&mut self, ui: &mut egui::Ui) {
        let Some(wn) = self.whats_new.as_mut() else { return };
        let now = ui.input(|i| i.time);
        let reduced = ds::reduced(ui.ctx());
        let opened = *wn.opened_at.get_or_insert(now);
        let since = (now - opened) as f32;
        let open_k = if reduced { 1.0 } else { (since / 0.45).clamp(0.0, 1.0) };
        let close_k = wn.closing_at.map_or(0.0, |c| if reduced { 1.0 } else { ((now - c) / 0.22).clamp(0.0, 1.0) as f32 });
        if close_k >= 1.0 {
            self.whats_new = None;
            return;
        }
        let vis = (open_k.min(1.0) * (1.0 - close_k)).clamp(0.0, 1.0);
        let screen = ui.ctx().viewport_rect();
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("yenilikler"));
        let mut fg = ui.new_child(egui::UiBuilder::new().max_rect(screen).layer_id(layer));
        fg.set_clip_rect(screen);
        fg.painter().rect_filled(screen, 0.0, Color32::from_black_alpha((160.0 * vis) as u8));
        let scrim = fg.interact(screen, egui::Id::NULL.with("yenilikler-perde"), Sense::click());

        // ---- yerleşim: maddelerin gerçek yüksekliği ----
        let w = 560.0f32.min(screen.width() - 32.0);
        let inner_w = w - 2.0 * ds::S6;
        let text_w = inner_w - 52.0;
        let head_h = 128.0;
        let foot_h = 72.0;
        let multi = wn.sections.len() > 1;
        let mut body_h = ds::S4;
        let mut blocks: Vec<(Option<String>, Vec<(Icon, std::sync::Arc<egui::Galley>, std::sync::Arc<egui::Galley>)>)> = Vec::new();
        for sec in &wn.sections {
            let mut items = Vec::new();
            if multi {
                body_h += 34.0;
            }
            for it in &sec.items {
                let tg = kit::galley_wrapped(&fg, &it.title, ds::title_bold(), ds::text(), text_w, 2);
                let bg = kit::galley_wrapped(&fg, &it.body, ds::small(), ds::text2(), text_w, 6);
                body_h += (tg.size().y + 4.0 + bg.size().y).max(36.0) + ds::S5;
                items.push((it.icon, tg, bg));
            }
            blocks.push((multi.then(|| sec.version.clone()), items));
        }
        let max_h = (screen.height() * 0.84).min(720.0);
        let h = (head_h + body_h + foot_h).min(max_h);
        let pop = if reduced { 1.0 } else { back_out(open_k) } * (1.0 - 0.06 * close_k);
        let card = Rect::from_center_size(screen.center() + vec2(0.0, (1.0 - open_k) * 24.0 + close_k * 12.0), vec2(w, h) * (0.9 + 0.1 * pop));
        fg.set_opacity(vis);
        kit::shadow(&fg, card, ds::R_XL, 40, [0, 18], Color32::from_black_alpha(140));
        fg.painter().rect_filled(card, ds::R_XL, ds::surface());
        fg.painter().rect_stroke(card, ds::R_XL, egui::Stroke::new(1.0, ds::veil(14)), egui::StrokeKind::Inside);
        // Kartın kendi tıklaması (karartmaya geçmesin).
        let _ = fg.interact(card, egui::Id::NULL.with("yenilikler-kart"), Sense::click());

        // ---- başlık şeridi: logonun renklerinden akan degrade ----
        let head = Rect::from_min_size(card.min, vec2(card.width(), head_h.min(card.height())));
        let shift = if reduced { 0.0 } else { (now as f32 * 0.12).sin() * 0.5 + 0.5 };
        let c0 = ds::mix(PALETTE[0], PALETTE[1], shift * 0.5);
        let c1 = ds::mix(PALETTE[1], PALETTE[2], 0.3 + 0.5 * shift);
        // Şerit: üst köşeleri kartla aynı yuvarlak tek ağ (merkezden yelpaze), renk soldan sağa
        // logonun renkleri, aşağı doğru kartın zeminine söner.
        let r = ds::R_XL;
        let fade = ds::surface();
        let mut outline: Vec<Pos2> = Vec::new();
        for (cx, start) in [(head.left() + r, 180.0f32), (head.right() - r, 270.0)] {
            for k in 0..=8 {
                let a = (start + 90.0 * k as f32 / 8.0).to_radians();
                outline.push(pos2(cx + r * a.cos(), head.top() + r + r * a.sin()));
            }
        }
        outline.push(head.right_bottom());
        outline.push(head.left_bottom());
        let color_at = |q: Pos2| {
            let fx = ((q.x - head.left()) / head.width()).clamp(0.0, 1.0);
            let fy = ((q.y - head.top()) / head.height()).clamp(0.0, 1.0);
            ds::mix(ds::mix(c0, c1, fx), fade, fy.powf(1.6))
        };
        let mut m = Mesh::default();
        let mid = head.center();
        m.colored_vertex(mid, color_at(mid));
        for q in &outline {
            m.colored_vertex(*q, color_at(*q));
        }
        let n = outline.len() as u32;
        for k in 0..n {
            m.add_triangle(0, 1 + k, 1 + (k + 1) % n);
        }
        fg.painter().add(m);
        // Logo rozeti: yarı saydam daire içinde logonun dalgaları (nabız gibi), sağında başlık.
        let badge = pos2(head.left() + ds::S6 + 28.0, head.top() + head_h * 0.46);
        fg.painter().circle_filled(badge, 28.0, Color32::from_white_alpha(38));
        fg.painter().circle_stroke(badge, 28.0, egui::Stroke::new(1.0, Color32::from_white_alpha(70)));
        let dot = badge - vec2(9.0, 0.0);
        for (k, col) in PALETTE.iter().enumerate() {
            let pulse = if reduced { 0.0 } else { ((now as f32 * 2.2) - k as f32 * 0.6).sin() * 0.5 + 0.5 };
            let rad = 6.0 + k as f32 * 5.5 + 1.2 * pulse;
            let start = -std::f32::consts::FRAC_PI_3;
            let pts: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let a = start + 2.0 * std::f32::consts::FRAC_PI_3 * i as f32 / 16.0;
                    dot + vec2(a.cos(), a.sin()) * rad
                })
                .collect();
            fg.painter().add(egui::Shape::line(pts, egui::Stroke::new(3.0, ds::mix(*col, Color32::WHITE, 0.45))));
        }
        fg.painter().circle_filled(dot, 3.5, Color32::WHITE);
        let tx = badge.x + 28.0 + ds::S4;
        let ly = badge.y;
        kit::text(&fg, pos2(tx, ly + 1.0), Align2::LEFT_BOTTOM, t!("yenilikler.baslik"), crate::fonts::bold(26.0), Color32::WHITE, card.width() - (tx - card.left()) - 60.0);
        let ver = wn.sections.first().map(|s| s.version.clone()).unwrap_or_default();
        kit::text_wrapped(&fg, pos2(tx, ly + 5.0), &t!("yenilikler.alt", surum = ver), ds::small(), Color32::from_white_alpha(225), card.width() - (tx - card.left()) - 60.0, 2);
        // Kapat (sağ üst).
        let close = Rect::from_center_size(pos2(head.right() - 30.0, head.top() + 30.0), Vec2::splat(32.0));
        let cr = kit::click(&fg, close, "yenilikler-kapat", t!("yenilikler.kapat"));
        let ch = ds::anim(fg.ctx(), cr.id.with("h"), cr.hovered(), ds::FAST);
        fg.painter().circle_filled(close.center(), 16.0, Color32::from_black_alpha((50.0 + 50.0 * ch) as u8));
        icons::paint_at(fg.painter(), close.center(), 16.0, Icon::Close, Color32::WHITE);

        // ---- konfeti: açılışta başlıktan saçılır, yerçekimiyle düşüp söner ----
        if !reduced && since < 1.8 {
            let origin = pos2(head.center().x, head.top() + 24.0);
            let p = fg.painter().with_clip_rect(screen);
            for i in 0..32 {
                let fi = i as f32;
                let a = -std::f32::consts::PI * (0.12 + 0.76 * hash(fi * 3.7));
                let v = 260.0 + 260.0 * hash(fi * 1.3);
                let t = since;
                let pos = origin + vec2(a.cos() * v * t, a.sin() * v * t + 520.0 * t * t);
                let alpha = (1.0 - t / 1.8).clamp(0.0, 1.0);
                let col = PALETTE[i % 3];
                let spin = t * (6.0 + 6.0 * hash(fi)) + fi;
                let size = vec2(7.0, 3.5);
                let rot = egui::emath::Rot2::from_angle(spin);
                let corners = [vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0)].map(|c| pos + rot * (c * size * 0.5));
                p.add(egui::Shape::convex_polygon(corners.to_vec(), Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), (255.0 * alpha) as u8), egui::Stroke::NONE));
            }
        }

        // ---- maddeler (kaydırılabilir), sırayla kayarak gelir ----
        let body = Rect::from_min_max(pos2(card.left(), head.bottom()), pos2(card.right(), card.bottom() - foot_h));
        let mut bui = fg.new_child(egui::UiBuilder::new().max_rect(body.shrink2(vec2(ds::S6, 0.0))).layout(egui::Layout::top_down(egui::Align::Min)));
        bui.set_clip_rect(body.intersect(screen));
        let mut idx = 0usize;
        egui::ScrollArea::vertical().id_salt("yenilikler-kaydir").auto_shrink(false).show(&mut bui, |ui| {
            ui.add_space(ds::S4);
            for (label, items) in &blocks {
                if let Some(v) = label {
                    let (r, _) = ui.allocate_exact_size(vec2(inner_w, 34.0), Sense::hover());
                    kit::text_spaced_font(ui, pos2(r.left(), r.center().y), Align2::LEFT_CENTER, &format!("SOUNDIFY {v}"), crate::fonts::bold(11.0), 1.2, ds::text3());
                }
                for (icon, tg, bg) in items {
                    let ih = (tg.size().y + 4.0 + bg.size().y).max(36.0);
                    let (r, _) = ui.allocate_exact_size(vec2(inner_w, ih + ds::S5), Sense::hover());
                    let delay = 0.22 + 0.07 * idx as f32;
                    let k = if reduced { 1.0 } else { ((since - delay) / 0.35).clamp(0.0, 1.0) };
                    let e = 1.0 - (1.0 - k).powi(3);
                    let dx = (1.0 - e) * 18.0;
                    let col = PALETTE[idx % 3];
                    let a = |c: Color32| c.gamma_multiply(e);
                    let ic = pos2(r.left() + 18.0 + dx, r.top() + 18.0);
                    ui.painter().circle_filled(ic, 18.0, a(kit::with_alpha(col, 46)));
                    icons::paint_at(ui.painter(), ic, 18.0, *icon, a(col));
                    let x = r.left() + 52.0 + dx;
                    ui.painter().galley_with_override_text_color(pos2(x, r.top()), tg.clone(), a(ds::text()));
                    ui.painter().galley_with_override_text_color(pos2(x, r.top() + tg.size().y + 4.0), bg.clone(), a(ds::text2()));
                    idx += 1;
                }
            }
        });

        // ---- alt: "Harika" ve bütün sürüm notları ----
        let foot = Rect::from_min_max(pos2(card.left(), card.bottom() - foot_h), card.max);
        fg.painter().line_segment([pos2(foot.left() + ds::S6, foot.top()), pos2(foot.right() - ds::S6, foot.top())], egui::Stroke::new(1.0, ds::veil(10)));
        let ok_g = kit::galley(&fg, t!("yenilikler.tamam"), ds::title_bold(), ds::on_accent(), 200.0);
        let ok = Rect::from_min_size(pos2(foot.right() - ds::S6 - ok_g.size().x - 48.0, foot.center().y - 22.0), vec2(ok_g.size().x + 48.0, 44.0));
        let ok_resp = kit::button::solid(&fg, ok, "yenilikler-tamam", t!("yenilikler.tamam"), ds::green(), ds::on_accent(), true);
        let (_, all) = kit::button::link(&fg, pos2(foot.left() + ds::S6, foot.center().y), Align2::LEFT_CENTER, "yenilikler-tumu", t!("yenilikler.tum_notlar"), ds::body(), ds::text2(), ok.left() - foot.left() - 2.0 * ds::S6);
        if all {
            fg.ctx().open_url(egui::OpenUrl::new_tab("https://github.com/sar0o/soundify-releases/releases"));
        }
        let esc = fg.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter));
        if (ok_resp.clicked() || cr.clicked() || scrim.clicked() || esc) && wn.closing_at.is_none() {
            wn.closing_at = Some(now);
        }
        fg.ctx().request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTES: &str = "# yorum\n\n## 0.3.0\n- [istatistik] Yeni: açıklama\n- Düz madde\n\n## 0.2.9\n- [soz] Söz: düzeldi\n\n## 0.2.8\n- [kilit] Eski: madde\n";

    #[test]
    fn parses_sections_and_items() {
        let s = parse(NOTES);
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].version, "0.3.0");
        assert_eq!(s[0].items[0], Item { icon: Icon::ChartBar, title: "Yeni".into(), body: "açıklama".into() });
        assert_eq!(s[0].items[1].title, "Düz madde");
        assert_eq!(s[0].items[1].icon, Icon::Sparkle);
    }

    #[test]
    fn shows_versions_since_last_seen() {
        let s = parse(NOTES);
        let v = |p: Vec<Section>| p.into_iter().map(|s| s.version).collect::<Vec<_>>();
        assert_eq!(v(pending(&s, Some("0.2.8"), "0.3.0")), ["0.3.0", "0.2.9"]);
        assert_eq!(v(pending(&s, None, "0.2.9")), ["0.2.9"], "ilk kez: yalnız şimdiki sürüm");
        assert!(pending(&s, Some("0.3.0"), "0.3.0").is_empty());
        assert_eq!(v(pending(&s, Some("0.2.8"), "0.2.9")), ["0.2.9"], "henüz çıkmamış sürümün notu gösterilmez");
    }

    #[test]
    fn bundled_notes_cover_this_version() {
        for text in [include_str!("../../assets/yenilikler/tr.md"), include_str!("../../assets/yenilikler/en.md")] {
            let s = parse(text);
            assert!(s.iter().any(|x| x.version == env!("CARGO_PKG_VERSION") && !x.items.is_empty()), "assets/yenilikler'de {} için not yok", env!("CARGO_PKG_VERSION"));
        }
    }
}
