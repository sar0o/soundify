//! Komut paleti (eklenti, ⌘K): eylemler, sayfalar, ayar bölümleri, listeler ve temalar tek
//! kutuda; yazdıkça süzülür (Türkçe harfler duyarsız: "calma" → "Çalma"). Eşleşme yoksa ya da en
//! altta: "Ara: …" genel aramayı açar. ↑/↓ seçer, Enter çalıştırır, Esc kapatır.

use eframe::egui::{self, Align2, Color32, Key, Rect, Sense, Stroke, Vec2, pos2, vec2};

use super::{App, Route, actions::Action, ds, kit};
use crate::{icons::Icon, model::ListId};

#[derive(Default)]
pub(crate) struct Palette {
    pub query: String,
    pub sel: usize,
    focus: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Pick {
    Act(Action),
    Go(Route),
    Settings(&'static str),
    List(ListId),
    Theme(super::ThemePref),
    Search(String),
}

struct Item {
    icon: Icon,
    label: String,
    hint: String,
    pick: Pick,
}

/// Karşılaştırma için: küçük harf, Türkçe ve aksanlı harfler tabanına.
pub(crate) fn key(s: &str) -> String {
    s.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'ç' => 'c',
            'ğ' => 'g',
            'ı' | 'i' | 'î' | 'í' => 'i',
            'ö' | 'ó' | 'ô' => 'o',
            'ş' => 's',
            'ü' | 'ú' | 'û' => 'u',
            'â' | 'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ê' => 'e',
            c => c,
        })
        .filter(|c| *c != '\u{307}')
        .collect()
}

/// Puan (yüksek önce; None: eşleşmez): baştan eşleşme > kelime başı > içinde; her sorgu
/// kelimesi geçmeli.
pub(crate) fn score(label: &str, query: &str) -> Option<i32> {
    let l = key(label);
    let words: Vec<String> = key(query).split_whitespace().map(str::to_string).collect();
    if words.is_empty() {
        return Some(0);
    }
    let mut total = 0;
    for w in &words {
        let pos = l.find(w.as_str())?;
        total += if pos == 0 {
            30
        } else if l[..pos].ends_with([' ', '-', '(', '·']) {
            20
        } else {
            8
        };
    }
    Some(total - (l.len() as i32 / 8))
}

impl App {
    pub(crate) fn open_palette(&mut self) {
        self.palette = Some(Palette { focus: true, ..Default::default() });
    }

    fn palette_items(&self) -> Vec<Item> {
        let mut v = Vec::new();
        for (a, _) in super::keymap::DEFAULTS {
            let chord = self.keymap.chords(a).first().map(|c| kit::keys(&c.display()).into_owned()).unwrap_or_default();
            v.push(Item { icon: Icon::Lightning, label: super::keymap::action_label(a).to_string(), hint: chord, pick: Pick::Act(a) });
        }
        for (r, l) in [
            (Route::Albums, t!("tema.sekme_albumler")),
            (Route::Artists, t!("tema.sekme_sanatcilar")),
            (Route::Radio, t!("kenar.radyo")),
            (Route::Podcasts, t!("kenar.podcastler")),
            (Route::NewReleases, t!("tema.yenilikler")),
            (Route::MadeForYou, t!("sayfalar.senin_icin")),
        ] {
            v.push(Item { icon: Icon::Browse, label: l.to_string(), hint: t!("palet.sayfa").to_string(), pick: Pick::Go(r) });
        }
        for (id, icon) in super::pages::settings::sections() {
            v.push(Item { icon, label: format!("{}: {}", t!("ust.ayarlar"), super::pages::settings::section_label(id)), hint: String::new(), pick: Pick::Settings(id) });
        }
        v.push(Item { icon: Icon::HeartFill, label: t!("kenar.begenilenler").to_string(), hint: t!("palet.liste").to_string(), pick: Pick::List(ListId::LikedAll) });
        for r in self.sidebar_rows().iter() {
            v.push(Item { icon: Icon::Playlist, label: r.name.clone(), hint: t!("palet.liste").to_string(), pick: Pick::List(r.id.clone()) });
        }
        for t in &self.themes {
            let pref = match t.id.as_str() {
                super::theme::GECE => super::ThemePref::Dark,
                super::theme::GUNDUZ => super::ThemePref::Light,
                id => super::ThemePref::Named(id.to_string()),
            };
            v.push(Item { icon: Icon::Palette, label: format!("{}: {}", t!("ayarlar.tema"), t.name), hint: String::new(), pick: Pick::Theme(pref) });
        }
        v
    }

    /// Paleti çiz (açıksa). Kapanırsa ya da seçilirse eylemi yapar.
    pub(crate) fn palette_overlay(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.palette.take() else { return };
        let screen = ctx.content_rect();
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("komut-paleti"));
        let dim = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::NULL.with("komut-paleti-ort")));
        dim.rect_filled(screen, 0.0, Color32::from_black_alpha(110));
        // Liste: eşleşenler (en çok 9), en altta "Ara: …".
        let mut items: Vec<(i32, Item)> = self.palette_items().into_iter().filter_map(|it| score(&it.label, &p.query).map(|s| (s, it))).collect();
        items.sort_by(|a, b| b.0.cmp(&a.0));
        let mut items: Vec<Item> = items.into_iter().map(|(_, i)| i).take(9).collect();
        if !p.query.trim().is_empty() {
            items.push(Item { icon: Icon::Search, label: t!("palet.ara", sorgu = p.query.trim()).to_string(), hint: String::new(), pick: Pick::Search(p.query.trim().to_string()) });
        }
        p.sel = p.sel.min(items.len().saturating_sub(1));
        let (up, down, enter, esc) = ctx.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        if up {
            p.sel = p.sel.saturating_sub(1);
        }
        if down && p.sel + 1 < items.len() {
            p.sel += 1;
        }
        const ROW: f32 = 44.0;
        let w = (screen.width() - 64.0).min(620.0);
        let h = 64.0 + items.len() as f32 * ROW + 12.0;
        let rect = Rect::from_min_size(pos2(screen.center().x - w / 2.0, screen.top() + (screen.height() * 0.16).max(60.0)), vec2(w, h));
        let mut picked = None;
        let mut close = esc;
        egui::Area::new(egui::Id::NULL.with("komut-paleti-alan")).order(egui::Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
            let _ = layer;
            kit::shadow(ui, rect, ds::r_l(), 40, [0, 16], ds::shadow(150));
            ui.painter().rect_filled(rect, ds::r_l(), ds::popup());
            ui.painter().rect_stroke(rect, ds::r_l(), Stroke::new(1.0, ds::border()), egui::StrokeKind::Inside);
            let field = Rect::from_min_size(rect.min + vec2(14.0, 12.0), vec2(w - 28.0, 42.0));
            crate::icons::paint_at(ui.painter(), pos2(field.left() + 16.0, field.center().y), 20.0, Icon::Search, ds::text2());
            let edit = egui::TextEdit::singleline(&mut p.query).hint_text(t!("palet.ipucu")).frame(egui::Frame::NONE).font(ds::h3()).vertical_align(egui::Align::Center).desired_width(field.width() - 44.0);
            let resp = ui.put(Rect::from_min_max(pos2(field.left() + 36.0, field.top()), field.max), edit);
            if p.focus {
                resp.request_focus();
                p.focus = false;
            }
            if resp.changed() {
                p.sel = 0;
            }
            ui.painter().hline(rect.x_range(), field.bottom() + 8.0, Stroke::new(1.0, ds::divider()));
            for (i, it) in items.iter().enumerate() {
                let r = Rect::from_min_size(pos2(rect.left() + 8.0, field.bottom() + 14.0 + i as f32 * ROW), vec2(w - 16.0, ROW - 4.0));
                let row = ui.interact(r, ui.make_persistent_id(("palet-satir", i)), Sense::click());
                if row.hovered() && ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
                    p.sel = i;
                }
                if i == p.sel {
                    ui.painter().rect_filled(r, ds::r_m(), ds::active());
                }
                crate::icons::paint_at(ui.painter(), pos2(r.left() + 20.0, r.center().y), 18.0, it.icon, if i == p.sel { ds::green() } else { ds::text2() });
                kit::text(ui, pos2(r.left() + 42.0, r.center().y), Align2::LEFT_CENTER, &it.label, ds::body(), ds::text(), r.width() - 180.0);
                if !it.hint.is_empty() {
                    kit::text(ui, pos2(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, &it.hint, ds::small(), ds::text3(), 160.0);
                }
                if row.clicked() {
                    picked = Some(it.pick.clone());
                }
            }
            // Dışarı tıklayınca kapanır.
            if ui.input(|i| i.pointer.any_pressed()) && !ui.rect_contains_pointer(rect) {
                close = true;
            }
        });
        if enter && let Some(it) = items.get(p.sel) {
            picked = Some(it.pick.clone());
        }
        if let Some(pick) = picked {
            self.run_pick(ctx, pick);
            return;
        }
        if !close {
            self.palette = Some(p);
        }
    }

    fn run_pick(&mut self, ctx: &egui::Context, pick: Pick) {
        match pick {
            Pick::Act(a) => self.act(ctx, a),
            Pick::Go(r) => self.go(r),
            Pick::Settings(id) => {
                self.settings_anchor = Some(id);
                self.go(Route::Settings);
            }
            Pick::List(id) => self.go(Route::List(id)),
            Pick::Theme(p) => self.set_theme_pref(ctx, p),
            Pick::Search(q) => {
                self.search = q;
                self.run_search(true);
                self.go(Route::Search);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turkish_insensitive_matching() {
        assert!(score("Çalma listeleri", "calma").is_some());
        assert!(score("Ayarlar: Görünüm", "gorunum").is_some());
        assert!(score("Beğen", "xyz").is_none());
        assert!(score("Sessiz", "ses").unwrap() > score("Sesi Aç ve Sessiz", "sessiz").unwrap() - 100);
        assert!(score("Ana sayfa", "ana").unwrap() > score("Sayfa ana", "ana").unwrap(), "baştan eşleşme önde");
        assert!(score("İstatistikler", "istat").is_some());
    }
}

impl App {
    /// "?" kısayol kartı: değiştirilebilir bütün kısayollar iki sütunda; Esc, "?" ya da dışarı
    /// tıklama kapatır.
    pub(crate) fn shortcut_card(&mut self, ctx: &egui::Context) {
        if !self.shortcut_card {
            return;
        }
        let screen = ctx.content_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::NULL.with("kisayol-karti-ort"))).rect_filled(screen, 0.0, Color32::from_black_alpha(120));
        let rows: Vec<(String, String)> = super::keymap::DEFAULTS
            .iter()
            .map(|(a, _)| {
                let keys: Vec<String> = self.keymap.chords(*a).iter().map(|c| kit::keys(&c.display()).into_owned()).collect();
                let keys = if *a == Action::PlayPause { std::iter::once(t!("ayarlar.ks_bosluk").to_string()).chain(keys).collect::<Vec<_>>() } else { keys };
                (super::keymap::action_label(*a).to_string(), keys.join("  /  "))
            })
            .filter(|(_, k)| !k.is_empty())
            .collect();
        const ROW: f32 = 30.0;
        let cols = if screen.width() > 1000.0 { 2 } else { 1 };
        let per = rows.len().div_ceil(cols);
        let col_w = 360.0;
        let w = (cols as f32 * col_w + 48.0).min(screen.width() - 32.0);
        let h = (per as f32 * ROW + 96.0).min(screen.height() - 40.0);
        let rect = Rect::from_center_size(screen.center(), vec2(w, h));
        let mut close = ctx.input(|i| i.key_pressed(Key::Escape));
        egui::Area::new(egui::Id::NULL.with("kisayol-karti")).order(egui::Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
            kit::shadow(ui, rect, ds::r_l(), 40, [0, 16], ds::shadow(150));
            ui.painter().rect_filled(rect, ds::r_l(), ds::popup());
            kit::text(ui, rect.left_top() + vec2(24.0, 32.0), Align2::LEFT_CENTER, t!("ayarlar.klavye_kisayollari"), ds::h3(), ds::text(), w - 48.0);
            for (i, (label, keys)) in rows.iter().enumerate() {
                let (c, r) = (i / per, i % per);
                let x = rect.left() + 24.0 + c as f32 * col_w;
                let y = rect.top() + 72.0 + r as f32 * ROW;
                kit::text(ui, pos2(x, y), Align2::LEFT_CENTER, label, ds::body(), ds::text2(), col_w * 0.5);
                kit::text(ui, pos2(x + col_w - 24.0, y), Align2::RIGHT_CENTER, keys, ds::time(), ds::text(), col_w * 0.5);
            }
            if ui.input(|i| i.pointer.any_pressed()) && !ui.rect_contains_pointer(rect) {
                close = true;
            }
        });
        let _ = Sense::hover();
        if close {
            self.shortcut_card = false;
        }
    }
}
