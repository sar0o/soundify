//! İstatistikler: Soundify'da dinlediklerin ve içe aktarılan Spotify geçmişin, dönem dönem.
//!
//! - Dönem: hafta, ay, yıl ya da tümü; oklarla geçmiş dönemlere gidilir. Servis süzgeci.
//! - Başlık kartı: dönemdeki toplam süre, önceki eşit uzunluktaki döneme göre değişim,
//!   dinleme / parça / sanatçı / günlük ortalama ve karşılaştırma çubukları.
//! - Etkinlik: hafta ve ayda gün çubukları; yılda takvim ısı haritası ve ay çubukları (ay
//!   tıklanınca o aya, takvimde gün tıklanınca o haftaya iner); tümünde yıl yıl takvim ve yıl
//!   çubukları.
//! - Seriler, keşifler (ilk kez dinlenen sanatçılar), en çok dinlenen sanatçılar, parçalar ve
//!   albümler, 24 saatlik kadran, haftanın günleri, servis payı.
//! - Spotify geçmişini içe aktarma: "Dosya seç" (JSON ya da zip; telefonda Dosyalar), masaüstünde
//!   pencereye sürükle-bırak da olur.
//!
//! Veri arka planda hesaplanır ve (dönem, servis) başına kısa süre önbellekte kalır; karede
//! SQL çalışmaz. Yerleşim 12 sütunlu ızgaraya oturur; kartlar içerik genişliğine göre yan
//! yana dizilir ya da alt alta iner.

use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use chrono::{Datelike, Duration, Local, NaiveDate, TimeZone};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Galley, Pos2, Rect, Sense, Stroke, Vec2, pos2, vec2};

use super::scroll;
use crate::{
    db::{Db, StatRow},
    fonts::bold,
    icons::{self, Icon},
    model::{Context, PlayContext, Source, Track},
    ui::{
        App, Route,
        data::{fmt_long, grouped, tr_upper},
        ds,
        kit::{self, button, states},
    },
};

/// Izgara aralığı (kartlar arası) ve kart iç boşluğu.
const GAP: f32 = ds::S5;
const PAD: f32 = ds::S6;
/// Kart başlık satırı.
const HEAD: f32 = 24.0;
/// Parça ve albüm listeleri: önce 10, "Tümünü göster" ile en fazla bu kadar.
const LIST_MAX: usize = 25;
/// Genişletilmiş Spotify geçmişi hiç aktarıldı mı (kv).
const GENIS_KEY: &str = "gecmis_genis";
/// Takvimde gün adları sütunu.
const LABW: f32 = 30.0;
/// Önbellek ömrü: süren dönem ve geçmiş dönem (geçmiş değişmez; içe aktarınca önbellek boşalır).
const TTL_NOW: f64 = 30.0;
const TTL_PAST: f64 = 300.0;

/// Dönem seçicisi: tür ve adı.
fn spans() -> [(Span, &'static str); 4] {
    [(Span::Week, t!("istatistik.donem_hafta")), (Span::Month, t!("istatistik.donem_ay")), (Span::Year, t!("istatistik.donem_yil")), (Span::All, t!("istatistik.donem_tumu"))]
}
/// İçe aktarma bitince artar: önbellekteki (geçmiş dönemler dahil) bütün veri tazelenir.
static IMPORTS: AtomicU64 = AtomicU64::new(0);

/// Servis süzgeci: `listens.src` değeri (adları `source_labels`).
const SOURCES: [&str; 3] = ["", "spotify", "soundcloud"];

/// Servis süzgecinin adları (marka adları çevrilmez).
fn source_labels() -> [&'static str; 3] {
    [t!("istatistik.servis_hepsi"), "Spotify", "SoundCloud"]
}

/// Kısa gün adları (pazartesiden başlar).
fn days() -> [&'static str; 7] {
    [
        t!("istatistik.gun.kisa_1"),
        t!("istatistik.gun.kisa_2"),
        t!("istatistik.gun.kisa_3"),
        t!("istatistik.gun.kisa_4"),
        t!("istatistik.gun.kisa_5"),
        t!("istatistik.gun.kisa_6"),
        t!("istatistik.gun.kisa_7"),
    ]
}

fn days_long() -> [&'static str; 7] {
    [
        t!("istatistik.gun.uzun_1"),
        t!("istatistik.gun.uzun_2"),
        t!("istatistik.gun.uzun_3"),
        t!("istatistik.gun.uzun_4"),
        t!("istatistik.gun.uzun_5"),
        t!("istatistik.gun.uzun_6"),
        t!("istatistik.gun.uzun_7"),
    ]
}

fn months() -> [&'static str; 12] {
    [
        t!("istatistik.ay.uzun_01"),
        t!("istatistik.ay.uzun_02"),
        t!("istatistik.ay.uzun_03"),
        t!("istatistik.ay.uzun_04"),
        t!("istatistik.ay.uzun_05"),
        t!("istatistik.ay.uzun_06"),
        t!("istatistik.ay.uzun_07"),
        t!("istatistik.ay.uzun_08"),
        t!("istatistik.ay.uzun_09"),
        t!("istatistik.ay.uzun_10"),
        t!("istatistik.ay.uzun_11"),
        t!("istatistik.ay.uzun_12"),
    ]
}

fn months_short() -> [&'static str; 12] {
    [
        t!("istatistik.ay.kisa_01"),
        t!("istatistik.ay.kisa_02"),
        t!("istatistik.ay.kisa_03"),
        t!("istatistik.ay.kisa_04"),
        t!("istatistik.ay.kisa_05"),
        t!("istatistik.ay.kisa_06"),
        t!("istatistik.ay.kisa_07"),
        t!("istatistik.ay.kisa_08"),
        t!("istatistik.ay.kisa_09"),
        t!("istatistik.ay.kisa_10"),
        t!("istatistik.ay.kisa_11"),
        t!("istatistik.ay.kisa_12"),
    ]
}

/// Sayılı metin: sayı 1 ise tekil anahtar (`…_tek`), değilse çoğul; `{n}` binlik ayraçlı sayı.
macro_rules! count {
    ($n:expr, $one:literal, $many:literal $(, $k:ident = $v:expr)* $(,)?) => {{
        let n: u64 = $n;
        if n == 1 { t!($one, n = grouped(n) $(, $k = $v)*) } else { t!($many, n = grouped(n) $(, $k = $v)*) }
    }};
}

/// Dönem türü.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub(crate) enum Span {
    #[default]
    Week,
    Month,
    Year,
    All,
}

/// Seçim: dönem türü, bugünden kaç dönem geri (0 = bu dönem, -1 = önceki) ve servis.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Sel {
    pub span: Span,
    pub offset: i32,
    pub src: u8,
    /// Sanatçı süzgeci: 0 yok, n ise `ARTISTS[n - 1]`.
    pub artist: u16,
}

/// Süzgece girmiş sanatçılar (küçük harfli anahtar, görünen ad); `Sel` kopyalanabilir kalsın diye
/// seçim yalnız sırayı tutar.
static ARTISTS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// Sanatçıyı süzgece kaydet, sırası (1'den) döner.
fn artist_slot(aname: &str, display: &str) -> u16 {
    let mut v = ARTISTS.lock().unwrap();
    if let Some(i) = v.iter().position(|(k, _)| k == aname) {
        return i as u16 + 1;
    }
    v.push((aname.to_string(), display.to_string()));
    v.len() as u16
}

/// Sıra değişimi işareti: ▲n yeşil, ▼n sönük, YENİ yeşil.
fn move_mark(ui: &egui::Ui, at: Pos2, align: Align2, m: Move) {
    let (icon, text, col) = match m {
        Move::Up(n) => (Some(Icon::SortUp), n.to_string(), ds::green()),
        Move::Down(n) => (Some(Icon::SortDown), n.to_string(), ds::text3()),
        Move::New => (None, t!("istatistik.yeni_giris").to_string(), ds::green()),
        Move::Same => (None, "–".to_string(), ds::text3()),
    };
    let font = bold(10.5);
    let gw = kit::galley(ui, &text, font.clone(), col, 60.0).size().x;
    let w = gw + if icon.is_some() { 11.0 } else { 0.0 };
    let left = match align.x() {
        egui::Align::Min => at.x,
        egui::Align::Center => at.x - w / 2.0,
        egui::Align::Max => at.x - w,
    };
    let mut x = left;
    if let Some(ic) = icon {
        // Küçük dolu üçgen (yukarı/aşağı).
        let (cx, cy, h) = (x + 4.0, at.y, 3.6);
        let tri = if ic == Icon::SortUp { vec![pos2(cx, cy - h), pos2(cx + h, cy + h * 0.8), pos2(cx - h, cy + h * 0.8)] } else { vec![pos2(cx - h, cy - h * 0.8), pos2(cx + h, cy - h * 0.8), pos2(cx, cy + h)] };
        ui.painter().add(egui::Shape::convex_polygon(tri, col, egui::Stroke::NONE));
        x += 11.0;
    }
    kit::text(ui, pos2(x, at.y), Align2::LEFT_CENTER, &text, font, col, 60.0);
}

/// Öne çıkanlar: (simge, başlık, açıklama).
fn highlight_items(s: &Snap) -> Vec<(Icon, String, String)> {
    let mut out = Vec::new();
    let h = &s.highlights;
    if let Some(n) = h.hours_milestone {
        out.push((Icon::Trophy, t!("istatistik.esik_saat", n = grouped(n as u64)).to_string(), t!("istatistik.esik_saat_alt").to_string()));
    }
    if let Some((title, artist, n)) = &h.track_milestone {
        let artist = artist.split(", ").next().unwrap_or(artist);
        out.push((Icon::Fire, t!("istatistik.esik_parca", ad = title.as_str(), n = n.to_string()).to_string(), artist.to_string()));
    }
    if let Some(a) = s.found.first() {
        out.push((Icon::Sparkle, t!("istatistik.en_buyuk_kesif", ad = a.name.as_str()).to_string(), t!("istatistik.en_buyuk_kesif_alt", sure = fmt_dur(a.ms)).to_string()));
    }
    if let Some((name, gap)) = &h.comeback {
        out.push((Icon::History, t!("istatistik.geri_donus", ad = name.as_str()).to_string(), t!("istatistik.geri_donus_alt", n = gap.to_string()).to_string()));
    }
    if let Some((artist, title, c, total)) = &h.crush {
        let pct = (*c as f32 / (*total).max(1) as f32 * 100.0).round();
        out.push((Icon::HeartFill, t!("istatistik.tutku", ad = title.as_str()).to_string(), t!("istatistik.tutku_alt", sanatci = artist.as_str(), n = pct.to_string()).to_string()));
    }
    if let Some((d, ms)) = s.peak {
        out.push((Icon::Calendar, t!("istatistik.hl_yogun_gun", gun = day_label(d, s.today)).to_string(), fmt_dur(ms)));
    }
    out.truncate(6);
    out
}

fn highlights_card(ui: &egui::Ui, r: Rect, items: &[(Icon, String, String)], fx: &Fx) {
    let ct = card_title(ui, r, t!("istatistik.one_cikanlar"), None);
    let x = r.left() + PAD;
    let w = r.width() - 2.0 * PAD;
    if items.is_empty() {
        kit::text(ui, pos2(x, ct + 20.0), Align2::LEFT_CENTER, t!("istatistik.henuz_yok"), ds::body(), ds::text3(), w);
        return;
    }
    for (i, (icon, head, sub)) in items.iter().enumerate() {
        let k = fx.grow(0.1 + 0.05 * i as f64, 0.45);
        let y = ct + ds::S1 + i as f32 * 58.0 + (1.0 - k) * 8.0;
        let c = pos2(x + 20.0, y + 22.0);
        ui.painter().circle_filled(c, 20.0, kit::with_alpha(ds::green(), (38.0 * k) as u8));
        icons::paint_at(ui.painter(), c, 18.0, *icon, kit::with_alpha(ds::green(), (255.0 * k) as u8));
        kit::text(ui, pos2(x + 52.0, y + 21.0), Align2::LEFT_BOTTOM, head, ds::title_bold(), kit::with_alpha(ds::text(), (255.0 * k) as u8), w - 52.0);
        kit::text(ui, pos2(x + 52.0, y + 24.0), Align2::LEFT_TOP, sub, ds::small(), kit::with_alpha(ds::text2(), (255.0 * k) as u8), w - 52.0);
    }
}

/// Dinleme parmak izi: beş ölçü (0..1).
fn fingerprint(s: &Snap) -> [(&'static str, f32); 5] {
    let plays = s.totals.0.max(1) as f32;
    let distinct = s.totals.2.max(1) as f32;
    let replay = (1.0 - s.totals.2 as f32 / plays).clamp(0.0, 1.0);
    let discovery = (s.new_tracks as f32 / distinct).clamp(0.0, 1.0);
    let consistency = (s.active as f32 / s.elapsed.max(1) as f32).clamp(0.0, 1.0);
    // Dalgalanma: günlük sürenin değişim katsayısı (dinlenmeyen günler sıfır), 2'de doyar.
    let n = s.elapsed.max(1) as f32;
    let mean = s.days.values().sum::<u64>() as f32 / n;
    let var = (s.days.values().map(|v| (*v as f32 - mean).powi(2)).sum::<f32>() + (n - s.days.len() as f32).max(0.0) * mean * mean) / n;
    let cv = if mean > 0.0 { var.sqrt() / mean } else { 0.0 };
    [
        (t!("istatistik.iz_yogunlasma"), s.highlights.top10_share.clamp(0.0, 1.0)),
        (t!("istatistik.iz_tekrar"), replay),
        (t!("istatistik.iz_kesif"), discovery),
        (t!("istatistik.iz_duzen"), consistency),
        (t!("istatistik.iz_dalga"), (cv / 2.0).clamp(0.0, 1.0)),
    ]
}

fn fingerprint_card(ui: &egui::Ui, r: Rect, s: &Snap, fx: &Fx) {
    let ct = card_title_sub(ui, r, t!("istatistik.parmak_izi"), Some(t!("istatistik.parmak_izi_alt")));
    let axes = fingerprint(s);
    let rad = ((r.width() - 2.0 * PAD) / 2.0 - 58.0).min((r.bottom() - ct - PAD) / 2.0 - 22.0).max(40.0);
    let c = pos2(r.center().x, ct + ds::S3 + rad + 20.0);
    let dir = |i: usize| {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 5.0;
        vec2(a.cos(), a.sin())
    };
    for ring in [0.33f32, 0.66, 1.0] {
        let pts: Vec<Pos2> = (0..5).map(|i| c + dir(i) * rad * ring).collect();
        ui.painter().add(egui::Shape::closed_line(pts, egui::Stroke::new(1.0, ds::divider())));
    }
    for i in 0..5 {
        ui.painter().line_segment([c, c + dir(i) * rad], egui::Stroke::new(1.0, ds::divider()));
    }
    let k = fx.grow(0.2, 0.7);
    let pts: Vec<Pos2> = axes.iter().enumerate().map(|(i, (_, v))| c + dir(i) * rad * (0.06 + 0.94 * v) * k).collect();
    // Dolgu merkezden yelpaze (şekil içbükey olabilir).
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(c, kit::with_alpha(ds::green(), 46));
    for p in &pts {
        mesh.colored_vertex(*p, kit::with_alpha(ds::green(), 46));
    }
    for i in 0..5u32 {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % 5);
    }
    ui.painter().add(egui::Shape::mesh(mesh));
    ui.painter().add(egui::Shape::closed_line(pts.clone(), egui::Stroke::new(2.0, ds::green())));
    for p in &pts {
        ui.painter().circle_filled(*p, 3.5, ds::green());
    }
    for (i, (name, v)) in axes.iter().enumerate() {
        let d = dir(i);
        let at = c + d * (rad + 14.0);
        let align = if d.x > 0.3 { Align2::LEFT_CENTER } else if d.x < -0.3 { Align2::RIGHT_CENTER } else if d.y < 0.0 { Align2::CENTER_BOTTOM } else { Align2::CENTER_TOP };
        let off = if d.y < -0.5 { vec2(0.0, -12.0) } else { vec2(0.0, -7.0) };
        kit::text(ui, at + off, align, name, ds::small(), ds::text2(), 110.0);
        kit::text(ui, at + off + vec2(0.0, 15.0), align, &t!("istatistik.yuzde", n = (v * 100.0).round()), bold(13.0), ds::text(), 110.0);
    }
}

/// Sanatçı yarışı: yılın en çok dinlenen beş sanatçısının ay ay sırası (1 üstte).
fn sprint_card(ui: &egui::Ui, r: Rect, s: &Snap, fx: &Fx) {
    let ct = card_title_sub(ui, r, t!("istatistik.yaris"), Some(t!("istatistik.yaris_alt")));
    let (months_k, lines) = &s.sprint;
    let names_w = 130.0;
    let plot = Rect::from_min_max(pos2(r.left() + PAD + 26.0, ct + ds::S4), pos2(r.right() - PAD - names_w, r.bottom() - PAD - 24.0));
    let max_rank = 10u32;
    let y_of = |rank: u32| egui::remap(rank.min(max_rank) as f32, 1.0..=max_rank as f32, plot.top()..=plot.bottom());
    let n = months_k.len();
    let x_of = |i: usize| if n > 1 { plot.left() + plot.width() * i as f32 / (n - 1) as f32 } else { plot.center().x };
    for rank in [1u32, 5, 10] {
        let y = y_of(rank);
        ui.painter().line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], egui::Stroke::new(1.0, ds::divider()));
        kit::text(ui, pos2(plot.left() - 10.0, y), Align2::RIGHT_CENTER, &if rank == max_rank { format!("{rank}+") } else { rank.to_string() }, ds::tiny(), ds::text3(), 30.0);
    }
    let names = months_short();
    for (i, m) in months_k.iter().enumerate() {
        let mi = m.get(5..7).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, 12) - 1;
        kit::text(ui, pos2(x_of(i), plot.bottom() + 14.0), Align2::CENTER_CENTER, names[mi], ds::tiny(), ds::text3(), 40.0);
    }
    let palette = [ds::green(), Color32::from_rgb(76, 201, 240), Color32::from_rgb(157, 124, 255), Color32::from_rgb(255, 159, 67), Color32::from_rgb(255, 92, 138)];
    let k = fx.grow(0.2, 0.9);
    let hover = ui.input(|i| i.pointer.hover_pos()).filter(|p| r.contains(*p));
    let mut labels: Vec<(f32, &str, Color32)> = Vec::new();
    for (li, (name, ranks)) in lines.iter().enumerate().rev() {
        let col = palette[li % palette.len()];
        // Kesintisiz parçalar (dinlenmeyen ayda çizgi kopar); soldan sağa açılarak çizilir.
        let reveal = plot.left() + (plot.width() + 40.0) * k;
        let mut seg: Vec<Pos2> = Vec::new();
        let flush = |seg: &mut Vec<Pos2>| {
            if seg.len() >= 2 {
                ui.painter().add(egui::Shape::line(std::mem::take(seg), egui::Stroke::new(3.0, col)));
            }
            seg.clear();
        };
        let mut last = None;
        for (i, rk) in ranks.iter().enumerate() {
            match rk {
                Some(rk) if x_of(i) <= reveal => {
                    let p = pos2(x_of(i), y_of(*rk));
                    seg.push(p);
                    ui.painter().circle_filled(p, 4.5, col);
                    if hover.is_some_and(|h| h.distance(p) < 10.0) {
                        tip(ui, p, name, &t!("istatistik.yaris_sira", n = rk.to_string()));
                    }
                    last = Some(p);
                }
                _ => flush(&mut seg),
            }
        }
        flush(&mut seg);
        if let Some(p) = last.filter(|_| k >= 0.99) {
            labels.push((p.y, name.as_str(), col));
        }
    }
    // Adlar son noktalarının hizasında; yakın bitenler üst üste binmesin diye aralanır.
    labels.sort_by(|a, b| a.0.total_cmp(&b.0));
    let gap = 17.0;
    for i in 1..labels.len() {
        labels[i].0 = labels[i].0.max(labels[i - 1].0 + gap);
    }
    if let Some(over) = labels.last().map(|l| l.0 - (plot.bottom() + 6.0)).filter(|o| *o > 0.0) {
        for l in &mut labels {
            l.0 -= over;
        }
        for i in (0..labels.len().saturating_sub(1)).rev() {
            labels[i].0 = labels[i].0.min(labels[i + 1].0 - gap);
        }
    }
    for (y, name, col) in labels {
        kit::text(ui, pos2(plot.right() + 14.0, y), Align2::LEFT_CENTER, name, ds::small(), col, names_w - 16.0);
    }
}

/// Testler: istatistik seçimini sanatçıya süzülmüş olarak ayarla.
#[cfg(test)]
pub(crate) fn dev_filter(ctx: &egui::Context, aname: &str, display: &str) {
    let id = egui::Id::NULL.with("ist-secim");
    let sel: Sel = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    let artist = artist_slot(aname, display);
    ctx.data_mut(|d| d.insert_temp(id, Sel { artist, ..sel }));
}

fn artist_of(sel: Sel) -> Option<(String, String)> {
    (sel.artist > 0).then(|| ARTISTS.lock().unwrap().get(sel.artist as usize - 1).cloned()).flatten()
}

/// Sorguların kapsamı: "" hepsi, "spotify", "|sanatçı", "spotify|sanatçı" (db istatistikleri).
fn scope(sel: Sel) -> String {
    let src = SOURCES[(sel.src as usize).min(SOURCES.len() - 1)];
    match artist_of(sel) {
        Some((a, _)) => format!("{src}|{a}"),
        None => src.to_string(),
    }
}

/// SQLite'ın `lower()`'ı yalnız ASCII harfleri küçültür: anahtar aynı biçimde.
fn aname_of(display: &str) -> String {
    display.split(", ").next().unwrap_or(display).to_ascii_lowercase()
}

impl Default for Sel {
    /// Açılışta bu ay: bir haftalık kayıt çoğu zaman az, ay hem dolu hem güncel.
    fn default() -> Self {
        Sel { span: Span::Month, offset: 0, src: 0, artist: 0 }
    }
}

/// Geliştirme: `SOUNDIFY_ISTATISTIK=yil,-1,0` (dönem, kaç dönem geri, servis) açılış seçimini
/// belirler (ekran görüntüleri).
fn dev_sel() -> Sel {
    let Ok(v) = std::env::var("SOUNDIFY_ISTATISTIK") else { return Sel::default() };
    let mut it = v.split(',');
    let span = match it.next().unwrap_or("") {
        "hafta" => Span::Week,
        "yil" => Span::Year,
        "tumu" => Span::All,
        _ => Span::Month,
    };
    let offset = it.next().and_then(|x| x.trim().parse().ok()).unwrap_or(0);
    let src = it.next().and_then(|x| x.trim().parse().ok()).unwrap_or(0u8).min(SOURCES.len() as u8 - 1);
    Sel { span, offset, src, artist: 0 }
}

/// Takvim dönemi: [start, end) yerel günler.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Period {
    start: NaiveDate,
    end: NaiveDate,
}

/// Bir seçimin hesaplanmış istatistikleri (arka planda bir kez hesaplanır).
pub(crate) struct Snap {
    sel: Sel,
    today: NaiveDate,
    p: Period,
    /// (dinleme, ms, farklı parça, farklı sanatçı).
    totals: (u32, u64, u32, u32),
    /// Önceki eşit uzunluktaki dönem: (dinleme, ms). "Tümü"nde yok.
    prev: Option<(u32, u64)>,
    prev_label: String,
    /// Dönemdeki günler (yalnız dinlenenler).
    days: HashMap<NaiveDate, u64>,
    /// Takvim renk ölçeği: dinlenen günlerin %90'lık dilimi.
    q90: u64,
    peak: Option<(NaiveDate, u64)>,
    /// Bütün zamanlar, yıl yıl (eskiden yeniye).
    years: Vec<(i32, u64)>,
    hours: [u64; 24],
    weekdays: [u64; 7],
    artists: Vec<StatRow>,
    tracks: Vec<StatRow>,
    albums: Vec<StatRow>,
    sources: Vec<(String, u64)>,
    new_artists: u32,
    new_tracks: u32,
    found: Vec<StatRow>,
    streak_now: u32,
    streak_best: u32,
    streak_record: u32,
    active: u32,
    elapsed: u32,
    first: Option<NaiveDate>,
    imported: u64,
    /// İçe aktarılan geçmişin kapsadığı günler.
    imported_span: Option<(NaiveDate, NaiveDate)>,
    /// İçe aktarılan paket Spotify'ın "hesap verisi" (yalnız son 1 yıl) gibi duruyor:
    /// genişletilmiş geçmiş hiç aktarılmamış ve kapsanan aralık bir yılı aşmıyor.
    imported_short: bool,
    /// Alışkanlıklar: atlananlar, oturumlar, gün × saat, tekrar şampiyonu.
    habits: crate::db::Habits,
    /// Diskteki önbellekten sanatçı fotoğrafları (anahtar → adres).
    images: Vec<(String, String)>,
    /// Önceki döneme göre sıra değişimi (listelerle aynı sırada; "Tümü"nde boş).
    artist_moves: Vec<Move>,
    track_moves: Vec<Move>,
    album_moves: Vec<Move>,
    /// Öne çıkanlar ve parmak izinin yoğunlaşma payı.
    highlights: crate::db::Highlights,
    /// Sanatçı yarışı (yıl): aylar ve ilk beş sanatçının ay ay sırası.
    sprint: crate::db::Sprint,
}

/// Listede önceki döneme göre yer değişimi.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Move {
    New,
    Up(u32),
    Down(u32),
    Same,
}

/// Satırların önceki dönemdeki sıralarına göre değişimi (`key` aynı öğeyi tanır).
fn moves(now: &[StatRow], before: &[StatRow], key: impl Fn(&StatRow) -> String) -> Vec<Move> {
    let prev: HashMap<String, usize> = before.iter().enumerate().map(|(i, r)| (key(r), i)).collect();
    now.iter()
        .enumerate()
        .map(|(i, r)| match prev.get(&key(r)) {
            None => Move::New,
            Some(&p) if p > i => Move::Up((p - i) as u32),
            Some(&p) if p < i => Move::Down((i - p) as u32),
            Some(_) => Move::Same,
        })
        .collect()
}

/// İstatistik önbelleği: seçim başına hesaplanmış veri, süren hesap, fotoğraflar ve
/// hareketlerin başlangıç anları. Sayfaya her girişte boşalır (`Route::Stats` hazırlığı).
#[derive(Default)]
pub(crate) struct StatsData {
    /// Hesaplandığı andaki içe aktarma sayacı.
    imports: u64,
    snaps: HashMap<Sel, (f64, Arc<Snap>)>,
    pending: Option<(Sel, Arc<Mutex<Option<Snap>>>)>,
    shown: Option<Sel>,
    enter_at: f64,
    swap_at: f64,
    images: HashMap<String, String>,
    tries: HashMap<String, u8>,
    img_at: f64,
}

impl StatsData {
    /// Ekranda olan verinin seçimi (yüklenmeden önce yok).
    #[cfg(test)]
    pub(crate) fn shown(&self) -> Option<Sel> {
        self.shown
    }
}

/// Sayfadan çıkan eylem (çizim bittikten sonra uygulanır).
enum Act {
    Sel(Sel),
    Artist(String),
    Track(String),
    /// Sanatçıya göre süz (küçük harfli anahtar, görünen ad); None süzgeci kaldırır.
    Filter(Option<(String, String)>),
}

/// Hareketler: kart girişi (sırayla) ve veri değişince büyüyen çubuklar.
#[derive(Clone, Copy)]
struct Fx {
    t: f64,
    enter: f64,
    swap: f64,
    reduced: bool,
}

impl Fx {
    fn k(&self, since: f64, delay: f64, dur: f64) -> f32 {
        if self.reduced { 1.0 } else { ease(((self.t - since - delay) / dur) as f32) }
    }
    /// Kartın girişi: sırası `i`.
    fn card(&self, i: usize) -> f32 {
        self.k(self.enter, 0.055 * i as f64, 0.5)
    }
    /// Veri gelince/değişince dolan öğeler.
    fn grow(&self, delay: f64, dur: f64) -> f32 {
        self.k(self.swap.max(self.enter), delay, dur)
    }
    fn animating(&self) -> bool {
        !self.reduced && self.t - self.swap.max(self.enter) < 2.0
    }
}

use crate::ui::anim::cubic_out as ease;

/// 12 sütunlu ızgara.
#[derive(Clone, Copy)]
struct Grid {
    x0: f32,
    col: f32,
}

impl Grid {
    fn new(x0: f32, w: f32) -> Self {
        Self { x0, col: (w - 11.0 * GAP) / 12.0 }
    }
    fn x(&self, c: usize) -> f32 {
        self.x0 + c as f32 * (self.col + GAP)
    }
    fn w(&self, n: usize) -> f32 {
        n as f32 * self.col + (n as f32 - 1.0).max(0.0) * GAP
    }
}

/// Izgarada bir sıra kart: (sütun sayısı, yükseklik). Toplam 12'yi aşınca alt satıra geçer;
/// aynı satırdaki kartlar en yükseğinin boyunu alır (alt kenarlar hizalı).
fn grid_row(ui: &mut egui::Ui, cards: &[(usize, f32)]) -> Vec<Rect> {
    let w = ui.available_width();
    let mut lines: Vec<Vec<(usize, f32)>> = vec![Vec::new()];
    let mut used = 0;
    for &(span, h) in cards {
        if used + span > 12 && used > 0 {
            lines.push(Vec::new());
            used = 0;
        }
        lines.last_mut().unwrap().push((span, h));
        used += span;
    }
    let heights: Vec<f32> = lines.iter().map(|l| l.iter().map(|c| c.1).fold(0.0, f32::max)).collect();
    let total = heights.iter().sum::<f32>() + GAP * (lines.len() as f32 - 1.0);
    let area = kit::space(ui, vec2(w, total));
    let g = Grid::new(area.left(), w);
    let mut out = Vec::new();
    let mut y = area.top();
    for (line, h) in lines.iter().zip(&heights) {
        let mut c = 0;
        for &(span, _) in line {
            out.push(Rect::from_min_size(pos2(g.x(c), y), vec2(g.w(span), *h)));
            c += span;
        }
        y += h + GAP;
    }
    ui.add_space(GAP);
    out
}

// ---------- tarih ----------

fn ymd(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap_or_default()
}

fn add_months(y: i32, m: u32, k: i32) -> (i32, u32) {
    let i = y * 12 + m as i32 - 1 + k;
    (i.div_euclid(12), (i.rem_euclid(12) + 1) as u32)
}

fn monday(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}

/// Yerel gece yarısı (ms).
fn ms_of(d: NaiveDate) -> i64 {
    let dt = d.and_hms_opt(0, 0, 0).unwrap_or_default();
    Local.from_local_datetime(&dt).earliest().map(|x| x.timestamp_millis()).unwrap_or_else(|| dt.and_utc().timestamp_millis())
}

fn date_of(ms: i64) -> NaiveDate {
    chrono::DateTime::from_timestamp_millis(ms).map(|d| d.with_timezone(&Local).date_naive()).unwrap_or_default()
}

fn period(span: Span, offset: i32, today: NaiveDate, first: Option<NaiveDate>) -> Period {
    match span {
        Span::Week => {
            let start = monday(today) + Duration::weeks(offset as i64);
            Period { start, end: start + Duration::days(7) }
        }
        Span::Month => {
            let (y, m) = add_months(today.year(), today.month(), offset);
            let (ny, nm) = add_months(y, m, 1);
            Period { start: ymd(y, m, 1), end: ymd(ny, nm, 1) }
        }
        Span::Year => {
            let y = today.year() + offset;
            Period { start: ymd(y, 1, 1), end: ymd(y + 1, 1, 1) }
        }
        Span::All => Period { start: first.unwrap_or(today).min(today), end: today + Duration::days(1) },
    }
}

/// Tarihe eklenen yıl (" 2025"; `show` değilse boş).
fn year_suffix(y: i32, show: bool) -> String {
    if show { t!("istatistik.yil_eki", y = y) } else { String::new() }
}

/// "14 Eki", yılıyla "14 Eki 2025" (`mon` kısa ya da uzun ay adı).
fn date_text(d: NaiveDate, mon: &str, with_year: bool) -> String {
    t!("istatistik.tarih", g = d.day(), ay = mon, yil = year_suffix(d.year(), with_year))
}

/// "27 Eki – 2 Kas", "1–30 Eyl", "29 Ara 2025 – 4 Oca 2026" (`b` dahil; bu yılsa yıl yazılmaz).
fn range_label(a: NaiveDate, b: NaiveDate, today: NaiveDate) -> String {
    let short = months_short();
    let mon = |d: NaiveDate| short[d.month0() as usize];
    let other = |d: NaiveDate| d.year() != today.year();
    if a == b {
        date_text(a, mon(a), other(a))
    } else if a.year() == b.year() && a.month() == b.month() {
        t!("istatistik.tarih_ayni_ay", g1 = a.day(), g2 = b.day(), ay = mon(b), yil = year_suffix(b.year(), other(b)))
    } else if a.year() == b.year() {
        format!("{} – {}", date_text(a, mon(a), false), date_text(b, mon(b), other(b)))
    } else {
        format!("{} – {}", date_text(a, mon(a), true), date_text(b, mon(b), true))
    }
}

fn period_label(span: Span, p: Period, today: NaiveDate) -> String {
    match span {
        Span::Week => range_label(p.start, p.end - Duration::days(1), today),
        Span::Month => format!("{} {}", months()[p.start.month0() as usize], p.start.year()),
        Span::Year => p.start.year().to_string(),
        Span::All => t!("istatistik.tum_zamanlar").into(),
    }
}

/// "Bu ay", "Geçen hafta" ya da dönemin adı.
fn relative_label(sel: Sel, p: Period, today: NaiveDate) -> String {
    match (sel.span, sel.offset) {
        (Span::All, _) => t!("istatistik.tum_zamanlar").into(),
        (Span::Week, 0) => t!("istatistik.bu_hafta").into(),
        (Span::Month, 0) => t!("istatistik.bu_ay").into(),
        (Span::Year, 0) => t!("istatistik.bu_yil").into(),
        (Span::Week, -1) => t!("istatistik.gecen_hafta").into(),
        (Span::Month, -1) => t!("istatistik.gecen_ay").into(),
        (Span::Year, -1) => t!("istatistik.gecen_yil").into(),
        _ => period_label(sel.span, p, today),
    }
}

fn compare_phrase(sel: Sel) -> &'static str {
    match (sel.span, sel.offset == 0) {
        (Span::Week, true) => t!("istatistik.gore_gecen_hafta"),
        (Span::Month, true) => t!("istatistik.gore_gecen_ay"),
        (Span::Year, true) => t!("istatistik.gore_gecen_yil"),
        (Span::Week, false) => t!("istatistik.gore_onceki_hafta"),
        (Span::Month, false) => t!("istatistik.gore_onceki_ay"),
        _ => t!("istatistik.gore_onceki_yil"),
    }
}

/// "14 Ekim Salı" (başka yılsa "14 Ekim 2025 Salı").
fn day_label(d: NaiveDate, today: NaiveDate) -> String {
    let (mon, day) = (months()[d.month0() as usize], days_long()[d.weekday().num_days_from_monday() as usize]);
    t!("istatistik.gun_etiket", g = d.day(), ay = mon, yil = year_suffix(d.year(), d.year() != today.year()), gun = day)
}

/// Süre: "1.284 sa", "21 sa 24 dk", "42 dk".
fn fmt_dur(ms: u64) -> String {
    let h = ms / 3_600_000;
    if h >= 100 { t!("istatistik.sa", n = grouped(h)) } else { fmt_long(ms) }
}

/// Kısa süre (dar yerler): "21 sa", "42 dk".
fn fmt_short(ms: u64) -> String {
    let m = ms / 60_000;
    if m >= 60 { t!("istatistik.sa", n = grouped(m / 60)) } else { t!("istatistik.dk", n = m) }
}

/// En uzun üst üste dinlenen gün sayısı (sıralı tarihler).
fn longest_streak(dates: &[NaiveDate]) -> u32 {
    let (mut best, mut cur) = (0u32, 0u32);
    let mut prev: Option<NaiveDate> = None;
    for &d in dates {
        cur = match prev {
            Some(p) if (d - p).num_days() == 1 => cur + 1,
            Some(p) if p == d => cur,
            _ => 1,
        };
        best = best.max(cur);
        prev = Some(d);
    }
    best
}

/// Bugüne (bugün henüz dinlenmediyse düne) uzanan seri.
fn current_streak(dates: &[NaiveDate], today: NaiveDate) -> u32 {
    let set: HashSet<NaiveDate> = dates.iter().copied().collect();
    let mut d = if set.contains(&today) { today } else { today - Duration::days(1) };
    let mut n = 0;
    while set.contains(&d) {
        n += 1;
        d -= Duration::days(1);
    }
    n
}

/// Seçimin istatistiklerini hesapla (arka plan iş parçacığında).
fn load(db: &Db, sel: Sel, today: NaiveDate, now: i64) -> Snap {
    let scope = scope(sel);
    let src = scope.as_str();
    let first = db.stats_first(src).ok().flatten().map(date_of);
    let p = period(sel.span, sel.offset, today, first);
    let all = sel.span == Span::All;
    let (since, until) = if all { (0, i64::MAX) } else { (ms_of(p.start), ms_of(p.end)) };
    let totals = db.stats_range_totals(since, until, src).unwrap_or_default();
    // Önceki dönem: süren dönemde aynı uzunluk (bu ayın ilk 30 günü ↔ geçen ayın ilk 30 günü).
    let current = p.end > today;
    let mut prev_range = None;
    let (prev, prev_label) = if all {
        (None, String::new())
    } else {
        let pp = period(sel.span, sel.offset - 1, today, first);
        let ps = ms_of(pp.start);
        let pe = if current { (ps + (now - since).max(0)).min(ms_of(pp.end)) } else { ms_of(pp.end) };
        let t = db.stats_range_totals(ps, pe, src).unwrap_or_default();
        // Sıra değişimi bütün önceki dönemle (süren dönemde de: "geçen ay"ın listesiyle).
        if db.stats_range_totals(ps, ms_of(pp.end), src).is_ok_and(|t| t.0 > 0) {
            prev_range = Some((ps, ms_of(pp.end)));
        }
        let label = if current {
            range_label(pp.start, (pp.start + (today - p.start)).min(pp.end - Duration::days(1)), today)
        } else {
            period_label(sel.span, pp, today)
        };
        (Some((t.0, t.1)), label)
    };
    let all_days: Vec<(NaiveDate, u64)> = db
        .stats_range_days(0, i64::MAX, src)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(d, ms)| Some((NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()?, ms)))
        .collect();
    let days: HashMap<NaiveDate, u64> = all_days.iter().filter(|(d, _)| *d >= p.start && *d < p.end).copied().collect();
    let dates: Vec<NaiveDate> = all_days.iter().map(|d| d.0).collect();
    let mut in_period: Vec<NaiveDate> = days.keys().copied().collect();
    in_period.sort();
    let mut vals: Vec<u64> = days.values().copied().collect();
    vals.sort_unstable();
    let q90 = vals.get(((vals.len() as f32 * 0.9) as usize).min(vals.len().saturating_sub(1))).copied().unwrap_or(1).max(1);
    let mut years: Vec<(i32, u64)> = Vec::new();
    for (d, ms) in &all_days {
        match years.last_mut() {
            Some((y, v)) if *y == d.year() => *v += ms,
            _ => years.push((d.year(), *ms)),
        }
    }
    let last = (p.end - Duration::days(1)).min(today);
    let (hours, weekdays) = db.stats_range_clock(since, until, src).unwrap_or_default();
    let artists = db.stats_range_top(0, since, until, src, 12).unwrap_or_default();
    let tracks = db.stats_range_top(1, since, until, src, LIST_MAX).unwrap_or_default();
    let albums = db.stats_range_top(2, since, until, src, LIST_MAX).unwrap_or_default();
    let album_key = |r: &StatRow| format!("{}|{}", r.key, r.name.to_lowercase());
    let (artist_moves, track_moves, album_moves) = match prev_range {
        Some((ps, pe)) => (
            moves(&artists, &db.stats_range_top(0, ps, pe, src, 200).unwrap_or_default(), |r| r.key.clone()),
            moves(&tracks, &db.stats_range_top(1, ps, pe, src, 300).unwrap_or_default(), |r| r.key.clone()),
            moves(&albums, &db.stats_range_top(2, ps, pe, src, 300).unwrap_or_default(), album_key),
        ),
        None => Default::default(),
    };
    let highlights = db.stats_highlights(since, until, src).unwrap_or_default();
    let sprint = if sel.span == Span::Year { db.stats_sprint(since, until, src, 5).unwrap_or_default() } else { Default::default() };
    let (new_artists, new_tracks, found) = db.stats_discoveries(since, until, src, 12, all).unwrap_or_default();
    let imported = db.stats_span().map(|s| s.1).unwrap_or(0);
    let hspan = db.history_span().ok().flatten();
    // Genişletilmiş geçmiş bir kez aktarıldıysa işaretli (içe aktarma yazar).
    let wide = db.get(GENIS_KEY).ok().flatten().as_deref() == Some("1");
    let mut images = Vec::new();
    for r in artists.iter().chain(&found).filter(|r| !r.key.starts_with("ad:")) {
        if let Ok(Some(u)) = db.get(&format!("sanatci:{}", r.key)) {
            images.push((r.key.clone(), u));
        }
    }
    Snap {
        sel,
        today,
        p,
        totals,
        prev,
        prev_label,
        q90,
        peak: days.iter().max_by_key(|(d, ms)| (**ms, **d)).map(|(d, ms)| (*d, *ms)),
        days,
        years,
        hours,
        weekdays,
        artists,
        tracks,
        albums,
        artist_moves,
        track_moves,
        album_moves,
        highlights,
        sprint,
        habits: db.stats_range_habits(since, until, src).unwrap_or_default(),
        sources: db.stats_range_sources(since, until, src).unwrap_or_default(),
        new_artists,
        new_tracks,
        found,
        streak_now: current_streak(&dates, today),
        streak_best: longest_streak(&in_period),
        streak_record: longest_streak(&dates),
        active: in_period.len() as u32,
        elapsed: ((last - p.start).num_days() + 1).max(1) as u32,
        first,
        imported,
        imported_span: hspan.map(|(a, b)| (date_of(a), date_of(b))),
        imported_short: imported > 0 && !wide && hspan.is_some_and(|(a, b)| (b - a) / 86_400_000 <= 400),
        images,
    }
}

impl App {
    pub(crate) fn stats_page(&mut self, ui: &mut egui::Ui) {
        self.stats_drop(ui);
        let sel_id = egui::Id::NULL.with("ist-secim");
        let sel: Sel = ui.data(|d| d.get_temp(sel_id)).unwrap_or_else(dev_sel);
        let t = ui.input(|i| i.time);
        let snap = self.stats_snapshot(ui.ctx(), sel, t);
        let (enter, swap, images) = match &self.stats_cache {
            Some(c) => (c.enter_at, c.swap_at, c.images.clone()),
            None => (t, t, HashMap::new()),
        };
        let fx = Fx { t, enter, swap, reduced: ds::reduced(ui.ctx()) };
        let mut act = None;
        scroll(ui, "istatistik", |ui| act = self.stats_body(ui, sel, snap.as_deref(), &images, &fx));
        if fx.animating() {
            crate::ui::ds::tick(ui.ctx());
        }
        match act {
            Some(Act::Sel(s)) => {
                ui.data_mut(|d| d.insert_temp(sel_id, s));
            }
            Some(Act::Artist(key)) => self.go(Route::Artist(key)),
            Some(Act::Filter(f)) => {
                let artist = f.map_or(0, |(k, d)| artist_slot(&k, &d));
                ui.data_mut(|d| d.insert_temp(sel_id, Sel { artist, offset: 0, ..sel }));
            }
            Some(Act::Track(key)) => {
                if let Some(s) = &snap {
                    let rows = s.tracks.clone();
                    self.play_stat_track(&key, &rows);
                }
            }
            None => {}
        }
    }

    /// Seçimin verisi: önbellekte tazesi varsa o; yoksa arka planda hesaplatır, o sırada
    /// ekrandaki eski veri kalır (sayfa boşalıp titremez).
    fn stats_snapshot(&mut self, ctx: &egui::Context, sel: Sel, t: f64) -> Option<Arc<Snap>> {
        let cache = self.stats_cache.get_or_insert_with(StatsData::default);
        let imports = IMPORTS.load(Ordering::Relaxed);
        if cache.imports != imports {
            // İçe aktarma bitti: eski hesaplar atılır, ekrandaki yeni veri gelene dek kalır.
            cache.imports = imports;
            cache.snaps.retain(|k, _| Some(*k) == cache.shown);
            for v in cache.snaps.values_mut() {
                v.0 = f64::NEG_INFINITY;
            }
        }
        let mut arrived = None;
        if let Some((k, slot)) = &cache.pending
            && let Some(s) = slot.lock().unwrap().take()
        {
            arrived = Some((*k, Arc::new(s)));
        }
        if let Some((k, s)) = &arrived {
            cache.pending = None;
            cache.snaps.insert(*k, (t, s.clone()));
            if cache.snaps.len() > 12
                && let Some(old) = cache.snaps.iter().filter(|(k2, _)| *k2 != k).min_by(|a, b| a.1.0.total_cmp(&b.1.0)).map(|(k2, _)| *k2)
            {
                cache.snaps.remove(&old);
            }
        }
        let fresh = cache.snaps.get(&sel).is_some_and(|(at, s)| {
            let ttl = if s.p.end > s.today { TTL_NOW } else { TTL_PAST };
            t - at < ttl
        });
        let loading = cache.pending.as_ref().is_some_and(|(k, _)| *k == sel);
        if !fresh && !loading {
            let db = self.engine.db.clone();
            let slot = Arc::new(Mutex::new(None));
            let out = slot.clone();
            let ctx2 = ctx.clone();
            let today = Local::now().date_naive();
            let now = chrono::Utc::now().timestamp_millis();
            std::thread::spawn(move || {
                let s = load(&db, sel, today, now);
                *out.lock().unwrap() = Some(s);
                crate::ui::ds::tick(&ctx2);
            });
            cache.pending = Some((sel, slot));
        }
        if cache.pending.is_some() {
            crate::ui::ds::tick(ctx);
        }
        let snap = cache.snaps.get(&sel).or_else(|| cache.shown.and_then(|k| cache.snaps.get(&k))).map(|x| x.1.clone());
        if let Some(s) = &snap
            && cache.shown != Some(s.sel)
        {
            if cache.shown.is_none() {
                cache.enter_at = t;
            }
            cache.shown = Some(s.sel);
            cache.swap_at = t;
        }

        // Sanatçı fotoğrafları: diskteki önbellek, açık sayfaların bildiği ve bilinmeyenler bir
        // kez servisten istenir; gelenler birkaç saniyede bir yoklanır.
        if let Some((_, s)) = arrived {
            let known = self.artist_images();
            let cache = self.stats_cache.as_mut().unwrap();
            cache.images.extend(s.images.iter().cloned());
            let mut missing = Vec::new();
            for r in s.artists.iter().chain(&s.found) {
                if cache.images.contains_key(&r.key) {
                    continue;
                }
                if let Some(u) = known.get(&r.key).or_else(|| known.get(&r.name.to_lowercase())) {
                    cache.images.insert(r.key.clone(), u.clone());
                } else if !r.key.starts_with("ad:") && self.requested_pages.insert(format!("sanatci-foto:{}", r.key)) {
                    missing.push(r.key.clone());
                }
            }
            if !missing.is_empty() {
                self.engine.send(crate::engine::Cmd::NeedArtistImages(missing));
            }
        }
        let cache = self.stats_cache.as_mut().unwrap();
        if let Some(s) = &snap
            && t - cache.img_at > 3.0
        {
            cache.img_at = t;
            let db = &self.engine.db;
            for r in s.artists.iter().chain(&s.found).filter(|r| !r.key.starts_with("ad:")) {
                if cache.images.contains_key(&r.key) {
                    continue;
                }
                let n = cache.tries.entry(r.key.clone()).or_insert(0);
                if *n < 10 {
                    *n += 1;
                    if let Ok(Some(u)) = db.get(&format!("sanatci:{}", r.key)) {
                        cache.images.insert(r.key.clone(), u);
                    }
                }
            }
        }
        snap
    }

    /// Bilinen sanatçı fotoğrafları (anahtar ya da küçük harf ad → fotoğraf).
    fn artist_images(&self) -> HashMap<String, String> {
        let st = self.engine.state.lock().unwrap();
        let mut m = HashMap::new();
        for a in &st.top_artists {
            if let Some(i) = &a.image {
                m.insert(a.key.clone(), i.clone());
                m.insert(a.name.to_lowercase(), i.clone());
            }
        }
        for (k, p) in &st.artist_pages {
            if let Some(i) = &p.image {
                m.insert(k.clone(), i.clone());
                m.insert(p.name.to_lowercase(), i.clone());
            }
        }
        m
    }

    fn stats_body(&mut self, ui: &mut egui::Ui, sel: Sel, s: Option<&Snap>, images: &HashMap<String, String>, fx: &Fx) -> Option<Act> {
        let w = ui.available_width();
        let today = Local::now().date_naive();
        let first = s.and_then(|s| s.first);
        let p = period(sel.span, sel.offset, today, first);
        let mut act = None;

        // ---- başlık ve süzgeçler ----
        ui.add_space(ds::S2);
        let r = kit::space(ui, vec2(w, 40.0));
        // Chill'de başlık afişte (kaynak seçici burada kalır).
        if !self.chill_titled {
            kit::text(ui, r.left_center(), Align2::LEFT_CENTER, t!("istatistik.baslik"), ds::h1(), ds::text(), w * 0.5);
        }
        let src_items: Vec<(u8, &str, Option<Icon>)> = source_labels().iter().enumerate().map(|(i, l)| (i as u8, *l, None)).collect();
        let src_w = seg_width(ui, &src_items);
        let src_inline = w - src_w - ds::S4 >= 200.0;
        if src_inline && let Some(i) = button::segmented(ui, pos2(r.right() - src_w, r.center().y), "ist-kaynak", &src_items, sel.src) {
            act = Some(Act::Sel(Sel { src: i, ..sel }));
        }
        if let Some(f) = first.filter(|_| !self.chill_titled) {
            let mut sub = t!("istatistik.ilk_dinleme", tarih = date_text(f, months()[f.month0() as usize], true));
            if let Some(n) = s.map(|s| s.imported).filter(|n| *n > 0) {
                sub.push_str(" · ");
                sub.push_str(&count!(n, "istatistik.ice_aktarilan_tek", "istatistik.ice_aktarilan"));
            }
            // Dar ekranda (telefon) iki satıra sarılır, kesilmez.
            let h = kit::galley_wrapped(ui, &sub, ds::body(), ds::text2(), w, 2).size().y.max(22.0);
            let r = kit::space(ui, vec2(w, h));
            kit::text_wrapped(ui, r.left_top(), &sub, ds::body(), ds::text2(), w, 2);
        }
        ui.add_space(ds::S5);
        let spans = spans();
        let span_items: Vec<(u8, &str, Option<Icon>)> = spans.iter().map(|(sp, l)| (*sp as u8, *l, None)).collect();
        let span_w = seg_width(ui, &span_items);
        let nav_w = nav_width(ui, sel.span);
        let r = kit::space(ui, vec2(w, 40.0));
        if let Some(i) = button::segmented(ui, r.left_center(), "ist-donem", &span_items, sel.span as u8) {
            let span = spans.iter().find(|(sp, _)| *sp as u8 == i).map(|x| x.0).unwrap_or_default();
            act = Some(Act::Sel(Sel { span, offset: 0, ..sel }));
        }
        // "Bugün" düğmesinin yeri de hesaba katılır: geçmişe gidince gezgin satır değiştirmesin.
        let today_w = kit::galley(ui, t!("istatistik.bugun"), ds::title_bold(), ds::text(), 200.0).size().x + 32.0 + ds::S3;
        let nav_at = if w - span_w - ds::S4 >= nav_w + today_w {
            r.right_center()
        } else {
            ui.add_space(ds::S3);
            kit::space(ui, vec2(w, 40.0)).right_center()
        };
        if let Some(a) = navigator(ui, nav_at, nav_w, sel, p, today, first) {
            act = Some(a);
        }
        if !src_inline {
            ui.add_space(ds::S3);
            let r = kit::space(ui, vec2(w, 40.0));
            if let Some(i) = button::segmented(ui, r.left_center(), "ist-kaynak", &src_items, sel.src) {
                act = Some(Act::Sel(Sel { src: i, ..sel }));
            }
        }
        ui.add_space(ds::S4);
        if let Some(a) = self.stats_filter_bar(ui, sel, s) {
            act = Some(a);
        }
        ui.add_space(ds::S6);

        let Some(s) = s else {
            // İlk hesap sürerken: kartların yerini tutan iskelet.
            let rects = grid_row(ui, &[(12, hero_h(w, 2)), (12, 300.0)]);
            for r in rects {
                states::skeleton(ui, r, ds::r_xl());
            }
            return act;
        };
        if s.first.is_none() {
            states::empty(ui, "ist-bos", Icon::Stats, t!("istatistik.bos_baslik"), t!("istatistik.bos_aciklama"), None);
            self.stats_import(ui, s, fx, 0);
            return act;
        }
        let stale = s.sel != sel;
        let mut ci = 0usize;
        let mut next = || {
            ci += 1;
            fx.card(ci - 1)
        };

        // ---- başlık kartı ----
        let rows = compare_rows(s, today);
        let r = grid_row(ui, &[(12, hero_h(w, rows.len()))])[0];
        let g = Grid::new(r.left(), w);
        let rel = relative_label(s.sel, s.p, today);
        self.stat_card(ui, r, "ist-ozet", next(), |_, ui, r| hero(ui, r, &g, s, &rel, &rows, fx));
        if stale {
            // Yeni dönem hesaplanırken eskisi sönük durur.
            crate::ui::ds::tick(ui.ctx());
        }

        if s.totals.0 == 0 {
            let r = grid_row(ui, &[(12, 150.0)])[0];
            self.stat_card(ui, r, "ist-donem-bos", next(), |_, ui, r| {
                let c = r.center() - vec2(0.0, 14.0);
                ui.painter().circle_filled(c, 22.0, ds::item());
                icons::paint_at(ui.painter(), c, 20.0, Icon::Stats, ds::text2());
                kit::text(ui, c + vec2(0.0, 44.0), Align2::CENTER_CENTER, t!("istatistik.donem_bos"), ds::title_bold(), ds::text2(), r.width() - 2.0 * PAD);
            });
            self.stats_import(ui, s, fx, ci);
            return act;
        }

        // ---- etkinlik ----
        match s.sel.span {
            Span::Week | Span::Month => {
                let r = grid_row(ui, &[(12, 300.0)])[0];
                self.stat_card(ui, r, "ist-gunler", next(), |_, ui, r| day_bars(ui, r, s, fx));
            }
            Span::Year => {
                let (cell, gap) = heat_cell(w - 2.0 * PAD, year_cols(s.p.start.year()));
                let h = PAD + HEAD + ds::S4 + heat_h(cell, gap) + ds::S5 + 14.0 + PAD;
                let r = grid_row(ui, &[(12, h)])[0];
                if let Some(Some(d)) = self.stat_card(ui, r, "ist-takvim", next(), |_, ui, r| calendar_year(ui, r, s, cell, gap, fx)) {
                    act = Some(Act::Sel(Sel { span: Span::Week, offset: ((monday(d) - monday(today)).num_days() / 7) as i32, src: s.sel.src, artist: s.sel.artist }));
                }
                let r = grid_row(ui, &[(12, 236.0)])[0];
                if let Some(Some(m)) = self.stat_card(ui, r, "ist-aylar", next(), |_, ui, r| months_card(ui, r, s, fx)) {
                    let y = s.p.start.year();
                    act = Some(Act::Sel(Sel { span: Span::Month, offset: (y * 12 + m as i32) - (today.year() * 12 + today.month0() as i32), src: s.sel.src, artist: s.sel.artist }));
                }
                // Sanatçı yarışı: en az iki ay ve iki sanatçı varsa.
                if s.sprint.0.len() >= 2 && s.sprint.1.len() >= 2 {
                    let r = grid_row(ui, &[(12, 300.0)])[0];
                    self.stat_card(ui, r, "ist-yaris", next(), |_, ui, r| sprint_card(ui, r, s, fx));
                }
            }
            Span::All => {
                let (cell, gap) = heat_cell(w - 2.0 * PAD, s.years.iter().map(|y| year_cols(y.0)).max().unwrap_or(53));
                let n = s.years.len().max(1) as f32;
                let h = PAD + HEAD + ds::S4 + n * (26.0 + heat_h(cell, gap)) + (n - 1.0) * ds::S6 + ds::S5 + 14.0 + PAD;
                let r = grid_row(ui, &[(12, h)])[0];
                if let Some(Some(a)) = self.stat_card(ui, r, "ist-takvim", next(), |_, ui, r| calendar_all(ui, r, s, cell, gap, fx)) {
                    act = Some(Act::Sel(match a {
                        Ok(y) => Sel { span: Span::Year, offset: y - today.year(), src: s.sel.src, artist: s.sel.artist },
                        Err(d) => Sel { span: Span::Week, offset: ((monday(d) - monday(today)).num_days() / 7) as i32, src: s.sel.src, artist: s.sel.artist },
                    }));
                }
                let r = grid_row(ui, &[(12, 236.0)])[0];
                if let Some(Some(y)) = self.stat_card(ui, r, "ist-yillar", next(), |_, ui, r| years_card(ui, r, s, fx)) {
                    act = Some(Act::Sel(Sel { span: Span::Year, offset: y - today.year(), src: s.sel.src, artist: s.sel.artist }));
                }
            }
        }

        // ---- seriler ve keşifler ----
        // Geniş: 4 + 8; orta: 6 + 6; dar: alt alta (seri kartı yatay, kısa).
        let cards = if w >= 700.0 {
            [(4, 236.0), (8, 236.0)]
        } else if w >= 560.0 {
            [(6, 236.0), (6, 236.0)]
        } else {
            [(12, 196.0), (12, 236.0)]
        };
        let rs = grid_row(ui, &cards);
        self.stat_card(ui, rs[0], "ist-seri", next(), |_, ui, r| streak_card(ui, r, s));
        if let Some(Some(k)) = self.stat_card(ui, rs[1], "ist-kesif", next(), |app, ui, r| app.discoveries_card(ui, r, s, images, fx)) {
            act = Some(match s.found.iter().find(|a| a.key == k) {
                Some(row) => Act::Filter(Some((aname_of(&row.name), row.name.clone()))),
                None => Act::Artist(k),
            });
        }

        // ---- sanatçılar ----
        if !s.artists.is_empty() {
            let inner = w - 2.0 * PAD;
            let (_, d) = artist_layout(inner, s.artists.len());
            let h = PAD + HEAD + ds::S5 + d + 14.0 + 20.0 + 18.0 + PAD;
            let r = grid_row(ui, &[(12, h)])[0];
            // Sanatçıya tıklayınca bütün sayfa o sanatçıya süzülür (sayfasına süzgeç şeridinden gidilir).
            if let Some(Some(k)) = self.stat_card(ui, r, "ist-sanatcilar", next(), |app, ui, r| app.artists_card(ui, r, s, images, fx))
                && let Some(row) = s.artists.iter().find(|a| a.key == k)
            {
                act = Some(Act::Filter(Some((aname_of(&row.name), row.name.clone()))));
            }
        }

        // ---- alışkanlıklar ve çeşitlilik ----
        let narrow_cards = w < 760.0;
        let hab_h = if w < 560.0 { 330.0 } else { 236.0 };
        let var_h = 320.0;
        let cards = if narrow_cards { vec![(12, hab_h), (12, var_h)] } else { vec![(6, var_h), (6, var_h)] };
        let rs = grid_row(ui, &cards);
        self.stat_card(ui, rs[0], "ist-aliskanlik", next(), |_, ui, r| habits_card(ui, r, s));
        self.stat_card(ui, rs[1], "ist-cesitlilik", next(), |_, ui, r| variety_card(ui, r, s, fx));

        // ---- öne çıkanlar ve dinleme parmak izi ----
        let items = highlight_items(s);
        let hl_h = PAD + HEAD + ds::S3 + items.len().max(1) as f32 * 58.0 + PAD - ds::S2;
        let fp_h = 340.0;
        let cards = if narrow_cards { vec![(12, hl_h), (12, fp_h)] } else { vec![(7, hl_h.max(fp_h)), (5, hl_h.max(fp_h))] };
        let rs = grid_row(ui, &cards);
        self.stat_card(ui, rs[0], "ist-one-cikan", next(), |_, ui, r| highlights_card(ui, r, &items, fx));
        self.stat_card(ui, rs[1], "ist-parmak-izi", next(), |_, ui, r| fingerprint_card(ui, r, s, fx));

        // ---- parçalar ve albümler (önce 10; "Tümünü göster" ile 25) ----
        let open_id = egui::Id::NULL.with("ist-liste-acik");
        let open: bool = ui.data(|d| d.get_temp(open_id)).unwrap_or(false);
        let shown = |n: usize| if open { n.min(LIST_MAX) } else { n.min(10) };
        let more = s.tracks.len().max(s.albums.len()) > 10;
        let n = shown(s.tracks.len().max(s.albums.len())).max(1);
        let h = PAD + HEAD + ds::S3 + n as f32 * 56.0 + PAD - ds::S2 + if more { 52.0 } else { 0.0 };
        let pair = w >= 760.0 && !s.albums.is_empty();
        let mut cards = vec![(if pair { 6 } else { 12 }, h)];
        if !s.albums.is_empty() {
            cards.push((if pair { 6 } else { 12 }, h));
        }
        let rs = grid_row(ui, &cards);
        let accessory = count!(s.totals.2 as u64, "istatistik.farkli_parca_tek", "istatistik.farkli_parca");
        let mut toggle = false;
        let tracks = &s.tracks[..shown(s.tracks.len())];
        if let Some((k, t)) = self.stat_card(ui, rs[0], "ist-parcalar", next(), |app, ui, r| {
            let k = app.rank_list(ui, r, t!("istatistik.parcalar"), Some(&accessory), tracks, &s.track_moves, "parca", fx);
            (k, more && list_toggle(ui, r, "ist-parca-tumu", open, s.tracks.len()))
        }) {
            toggle |= t;
            if let Some(k) = k {
                act = Some(Act::Track(k));
            }
        }
        let albums = &s.albums[..shown(s.albums.len())];
        if let Some(r) = rs.get(1)
            && let Some((k, t)) = self.stat_card(ui, *r, "ist-albumler", next(), |app, ui, r| {
                let k = app.rank_list(ui, r, t!("istatistik.albumler"), Some(&count!(s.habits.albums as u64, "istatistik.farkli_album_tek", "istatistik.farkli_album")), albums, &s.album_moves, "album", fx);
                (k, more && list_toggle(ui, r, "ist-album-tumu", open, s.albums.len()))
            })
        {
            toggle |= t;
            if let Some(k) = k {
                act = Some(Act::Artist(k));
            }
        }
        if toggle {
            ui.data_mut(|d| d.insert_temp(open_id, !open));
        }

        // ---- ne zaman, nereden ----
        // Geniş: 4 + 4 + 4; orta: 6 + 6 + 12; dar: alt alta. Tek başına kalan servis kartı yatay.
        let cards = if w >= 700.0 {
            [(4, 300.0), (4, 300.0), (4, 300.0)]
        } else if w >= 560.0 {
            [(6, 300.0), (6, 300.0), (12, 200.0)]
        } else {
            [(12, 300.0), (12, 260.0), (12, 300.0)]
        };
        let rs = grid_row(ui, &cards);
        self.stat_card(ui, rs[0], "ist-saat", next(), |_, ui, r| clock_card(ui, r, &s.hours, fx));
        self.stat_card(ui, rs[1], "ist-hafta", next(), |_, ui, r| weekday_card(ui, r, &s.weekdays, fx));
        self.stat_card(ui, rs[2], "ist-servis", next(), |_, ui, r| sources_card(ui, r, &s.sources, fx));

        // ---- haftalık ritim (gün × saat) ----
        let inner = w - 2.0 * PAD;
        // Dar ekranda (telefon) saatler ikişer birleşir: hücreler okunur boyda kalsın.
        let cols = if inner < 600.0 { 12 } else { 24 };
        let cell = ((inner - 36.0) / cols as f32 - 3.0).clamp(10.0, 26.0);
        let h = PAD + HEAD + ds::S4 + 7.0 * (cell + 3.0) + 40.0 + PAD;
        let r = grid_row(ui, &[(12, h)])[0];
        self.stat_card(ui, r, "ist-ritim", next(), |_, ui, r| rhythm_card(ui, r, s, cell, fx));

        // ---- bütün sıralama ve bütün dinlemeler (aranır, sıralanır, sayfa sayfa) ----
        if let Some(a) = self.stats_ranking(ui, s, next()) {
            act = Some(a);
        }
        if let Some(a) = self.stats_history(ui, s, next()) {
            act = Some(a);
        }

        self.stats_import(ui, s, fx, ci);
        act
    }

    /// Kart: zemin, sırayla belirip hafifçe yükselerek giriş. Görünmüyorsa çizilmez.
    fn stat_card<R>(&mut self, ui: &mut egui::Ui, slot: Rect, salt: &str, a: f32, add: impl FnOnce(&mut Self, &mut egui::Ui, Rect) -> R) -> Option<R> {
        if !ui.is_rect_visible(slot.expand(24.0)) {
            return None;
        }
        let r = slot.translate(vec2(0.0, (1.0 - a) * 18.0));
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(salt).max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)));
        child.multiply_opacity(a);
        if ds::is_light() {
            kit::shadow(&child, r, ds::r_xl(), 20, [0, 4], ds::shadow(60));
        }
        if crate::ui::chill::active() {
            // Chill: buzlu kartın üstünde daha açık, beyaz kenarlı kart.
            child.painter().rect_filled(r, ds::r_xl(), Color32::from_white_alpha(150));
            child.painter().rect_stroke(r, ds::r_xl(), Stroke::new(1.0, Color32::from_white_alpha(210)), egui::StrokeKind::Inside);
        } else {
            child.painter().rect_filled(r, ds::r_xl(), ds::surface());
            child.painter().rect_stroke(r, ds::r_xl(), Stroke::new(1.0, ds::veil(8)), egui::StrokeKind::Inside);
        }
        Some(add(self, &mut child, r))
    }

    /// Keşifler: ilk kez bu dönemde dinlenen sanatçılar. Tıklanan sanatçının anahtarı döner.
    fn discoveries_card(&mut self, ui: &mut egui::Ui, r: Rect, s: &Snap, images: &HashMap<String, String>, fx: &Fx) -> Option<String> {
        let all = s.sel.span == Span::All;
        let nt = s.new_tracks as u64;
        let acc = if all { count!(nt, "istatistik.parca_tek", "istatistik.parca") } else { count!(nt, "istatistik.yeni_parca_tek", "istatistik.yeni_parca") };
        let ct = card_title(ui, r, if all { t!("istatistik.ilk_dinlediklerin") } else { t!("istatistik.kesifler") }, Some(&acc));
        let x = r.left() + PAD;
        let shown = (s.new_artists as f32 * fx.grow(0.1, 0.7)).round() as u64;
        let unit = match (all, shown == 1) {
            (true, true) => t!("istatistik.birim_sanatci_tek"),
            (true, false) => t!("istatistik.birim_sanatci"),
            (false, true) => t!("istatistik.birim_yeni_sanatci_tek"),
            (false, false) => t!("istatistik.birim_yeni_sanatci"),
        };
        rich(ui, x, ct + 34.0, &[(grouped(shown), bold(36.0), ds::text()), (format!(" {unit}"), bold(17.0), ds::text2())]);
        let inner = r.width() - 2.0 * PAD;
        let d = 52.0;
        let top = ct + 58.0;
        if s.found.is_empty() {
            kit::text(ui, pos2(x, top + d / 2.0), Align2::LEFT_CENTER, t!("istatistik.yeni_sanatci_yok"), ds::body(), ds::text3(), inner);
            return None;
        }
        // Daireler iki kenara yaslı dağılır (ilki başlıkla, sonuncusu sağ kenarla hizalı).
        let fit = (((inner - d) / 88.0).floor() as usize + 1).max(1);
        let n = s.found.len().min(fit);
        let step = if s.found.len() >= fit && n > 1 { (inner - d) / (n - 1) as f32 } else { 88.0 };
        let mut out = None;
        for (i, a) in s.found.iter().take(n).enumerate() {
            let cx = x + d / 2.0 + i as f32 * step;
            let k = fx.grow(0.15 + 0.04 * i as f64, 0.45);
            let c = pos2(cx, top + d / 2.0 + (1.0 - k) * 8.0);
            let hit = Rect::from_center_size(pos2(cx, top + 34.0), vec2(step.min(88.0), d + 36.0));
            let resp = kit::click(ui, hit, ("ist-kesif", i), &a.name);
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            let rad = d / 2.0 * (0.92 + 0.08 * k) * (1.0 + 0.04 * hv);
            self.artist_avatar(ui, a, images, c, rad, k);
            kit::text(ui, pos2(cx, top + d + 14.0), Align2::CENTER_CENTER, &a.name, ds::small(), ds::mix(ds::text2(), ds::text(), hv), step.min(88.0) - 6.0);
            kit::text(ui, pos2(cx, top + d + 31.0), Align2::CENTER_CENTER, &fmt_short(a.ms), ds::tiny(), ds::text3(), step.min(88.0) - 6.0);
            if resp.clicked() {
                out = Some(a.key.clone());
            }
        }
        out
    }

    /// Sanatçı fotoğrafı ya da baş harfi; `k` giriş saydamlığı.
    fn artist_avatar(&mut self, ui: &mut egui::Ui, a: &StatRow, images: &HashMap<String, String>, c: Pos2, rad: f32, k: f32) {
        let url = images.get(&a.key).or_else(|| images.get(&a.name.to_lowercase())).cloned();
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_center_size(c, Vec2::splat(rad * 2.0))));
        child.multiply_opacity(k);
        match url {
            Some(u) => self.avatar(&child, Some(&u), c, rad),
            None => super::initial_tile(&child, Rect::from_center_size(c, Vec2::splat(rad * 2.0)), &a.name),
        }
    }

    /// En çok dinlenen sanatçılar: büyük daireler, sıra rozeti, ad ve süre.
    fn artists_card(&mut self, ui: &mut egui::Ui, r: Rect, s: &Snap, images: &HashMap<String, String>, fx: &Fx) -> Option<String> {
        let acc = count!(s.totals.3 as u64, "istatistik.sanatci_tek", "istatistik.sanatci");
        let ct = card_title(ui, r, t!("istatistik.en_cok_sanatcilar"), Some(&acc));
        let inner = r.width() - 2.0 * PAD;
        let (n, d) = artist_layout(inner, s.artists.len());
        let x = r.left() + PAD;
        let step = if n > 1 { (inner - d) / (n - 1) as f32 } else { 0.0 };
        let top = ct + ds::S1;
        let mut out = None;
        for (i, a) in s.artists.iter().take(n).enumerate() {
            let cx = if n > 1 { x + d / 2.0 + i as f32 * step } else { x + d / 2.0 };
            let k = fx.grow(0.1 + 0.06 * i as f64, 0.5);
            let c = pos2(cx, top + d / 2.0 + (1.0 - k) * 10.0);
            let hit = Rect::from_center_size(pos2(cx, top + (d + 52.0) / 2.0), vec2(d + 16.0, d + 52.0));
            let resp = kit::click(ui, hit, ("ist-sanatci", i), &a.name);
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            let rad = d / 2.0 * (0.94 + 0.06 * k) * (1.0 + 0.03 * hv);
            if hv > 0.0 {
                kit::shadow(ui, Rect::from_center_size(c, Vec2::splat(rad * 2.0)), rad, 24, [0, 8], ds::shadow((90.0 * hv) as u8));
            }
            self.artist_avatar(ui, a, images, c, rad, k);
            // Sıra rozeti: dairenin sol altında, kart zemininden oyulmuş gibi.
            let bc = c + vec2(-rad, rad) * std::f32::consts::FRAC_1_SQRT_2;
            let br = (d * 0.13).clamp(11.0, 15.0);
            ui.painter().circle_filled(bc, br + 2.5, kit::with_alpha(ds::surface(), (255.0 * k) as u8));
            let (bg, fg) = if i == 0 { (ds::green(), ds::on_accent()) } else { (ds::popup(), ds::text()) };
            ui.painter().circle_filled(bc, br, kit::with_alpha(bg, (255.0 * k) as u8));
            kit::text(ui, bc, Align2::CENTER_CENTER, &(i + 1).to_string(), bold(br * 0.95), fg, br * 2.0);
            // Önceki döneme göre: dairenin sağ üstünde küçük hap.
            if let Some(m) = s.artist_moves.get(i).copied().filter(|m| *m != Move::Same) {
                let pc = c + vec2(rad, -rad) * std::f32::consts::FRAC_1_SQRT_2;
                let pill = Rect::from_center_size(pc, vec2(if m == Move::New { 42.0 } else { 34.0 }, 18.0));
                ui.painter().rect_filled(pill.expand(2.5), 11.0, kit::with_alpha(ds::surface(), (255.0 * k) as u8));
                ui.painter().rect_filled(pill, 9.0, kit::with_alpha(ds::popup(), (255.0 * k) as u8));
                move_mark(ui, pill.center(), Align2::CENTER_CENTER, m);
            }
            let ty = top + d + 14.0 + 9.0;
            kit::text(ui, pos2(cx, ty), Align2::CENTER_CENTER, &a.name, ds::title_bold(), ds::text(), d + 14.0);
            kit::text(ui, pos2(cx, ty + 20.0), Align2::CENTER_CENTER, &fmt_dur(a.ms), ds::small(), ds::text2(), d + 14.0);
            let resp = resp.on_hover_text(count!(a.plays as u64, "istatistik.dinleme_tek", "istatistik.dinleme"));
            if resp.clicked() {
                out = Some(a.key.clone());
            }
        }
        out
    }

    /// Sıralı liste kartı (parçalar, albümler): sıra, kapak, ad, sanatçı, süre ve dinleme.
    /// Tıklanan satırın anahtarı döner.
    #[allow(clippy::too_many_arguments)]
    fn rank_list(&mut self, ui: &mut egui::Ui, r: Rect, title: &str, accessory: Option<&str>, rows: &[StatRow], moves: &[Move], salt: &str, fx: &Fx) -> Option<String> {
        let ct = card_title(ui, r, title, accessory);
        let x = r.left() + PAD;
        let right = r.right() - PAD;
        if rows.is_empty() {
            kit::text(ui, pos2(x, ct + 20.0), Align2::LEFT_CENTER, t!("istatistik.henuz_yok"), ds::body(), ds::text3(), right - x);
            return None;
        }
        let mut out = None;
        for (i, row) in rows.iter().enumerate() {
            let y = ct - ds::S1 + i as f32 * 56.0;
            let k = fx.grow(0.05 + 0.035 * i as f64, 0.4);
            let rr = Rect::from_min_max(pos2(x - 10.0, y), pos2(right + 10.0, y + 56.0)).translate(vec2((1.0 - k) * 12.0, 0.0));
            let mut rui = ui.new_child(egui::UiBuilder::new().id_salt((salt, i)).max_rect(rr));
            rui.multiply_opacity(k);
            let resp = kit::click(&rui, rr, (salt, i), &row.name);
            let hv = ds::anim(rui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            if hv > 0.0 {
                rui.painter().rect_filled(rr, ds::r_m(), kit::with_alpha(ds::hover(), (255.0 * hv) as u8));
            }
            let cy = rr.center().y;
            let lx = rr.left() + 10.0;
            // Sıra; altında önceki döneme göre değişim.
            let mv = moves.get(i).copied();
            let ny = if mv.is_some() { cy - 7.0 } else { cy };
            kit::text(&rui, pos2(lx + 18.0, ny), Align2::RIGHT_CENTER, &(i + 1).to_string(), bold(14.0), if i < 3 { ds::text() } else { ds::text3() }, 30.0);
            if let Some(m) = mv {
                move_mark(&rui, pos2(lx + 18.0, cy + 9.0), Align2::RIGHT_CENTER, m);
            }
            let cover = Rect::from_min_size(pos2(lx + 30.0, cy - 22.0), Vec2::splat(44.0));
            self.image(&rui, row.art.as_deref(), cover, ds::r_s(), ds::well());
            let tx = cover.right() + ds::S3;
            let dur = fmt_dur(row.ms);
            let plays = count!(row.plays as u64, "istatistik.dinleme_tek", "istatistik.dinleme");
            let rw = kit::galley(&rui, &dur, bold(13.5), ds::text(), 200.0).size().x.max(kit::galley(&rui, &plays, ds::tiny(), ds::text3(), 200.0).size().x);
            let tw = (rr.right() - 10.0 - rw - ds::S4 - tx).max(40.0);
            kit::text(&rui, pos2(tx, cy - 1.0), Align2::LEFT_BOTTOM, &row.name, ds::title_bold(), ds::text(), tw);
            let sub = row.sub.split(", ").next().unwrap_or(&row.sub);
            kit::text(&rui, pos2(tx, cy + 2.0), Align2::LEFT_TOP, sub, ds::small(), ds::text2(), tw);
            let vx = rr.right() - 10.0;
            kit::text(&rui, pos2(vx, cy - 1.0), Align2::RIGHT_BOTTOM, &dur, bold(13.5), ds::text(), rw + 1.0);
            kit::text(&rui, pos2(vx, cy + 3.0), Align2::RIGHT_TOP, &plays, ds::tiny(), ds::text3(), rw + 1.0);
            if resp.clicked() {
                out = Some(row.key.clone());
            }
        }
        out
    }

    /// İstatistikteki parçayı çal (Spotify kimliği biliniyorsa; değilse sanatçısına git).
    fn play_stat_track(&mut self, key: &str, rows: &[StatRow]) {
        // Anahtar "spotify:spotify:track:…" ya da "soundcloud:123".
        let track = |k: &str| -> Option<Track> {
            let (src, id) = k.split_once(':')?;
            let source = if src == "soundcloud" { Source::SoundCloud } else { Source::Spotify };
            Some(Track::stub(source, id.to_string()))
        };
        let list: Vec<Track> = rows
            .iter()
            .filter(|r| !r.key.starts_with("ad:"))
            .filter_map(|r| {
                let mut t = track(&r.key)?;
                t.title = r.name.clone();
                t.artist = r.sub.clone();
                t.artwork = r.art.clone();
                Some(t)
            })
            .collect();
        if let Some(i) = list.iter().position(|t| key.ends_with(&t.id)) {
            self.want_meta(list.iter());
            self.play_tracks(list, i, PlayContext::new(Context::Tracks, t!("istatistik.en_cok_dinlediklerin")));
        }
    }

    /// Spotify geçmişini içe aktarma kartı (bırakma yeri ve talimat).
    /// Sanatçı süzgeci: arama kutusu ve önerileri; süzgeç açıksa sanatçı hapı (✕ ile kalkar) ve
    /// sanatçı sayfasına bağlantı.
    fn stats_filter_bar(&mut self, ui: &mut egui::Ui, sel: Sel, s: Option<&Snap>) -> Option<Act> {
        let w = ui.available_width();
        let r = kit::space(ui, vec2(w, 40.0));
        let mut act = None;
        if let Some((_, name)) = artist_of(sel) {
            // Süzgeç hapı: sanatçı adı ve kaldır düğmesi.
            let label = t!("istatistik.suzgec_sanatci", ad = name);
            let (pr, resp) = button::pill(ui, r.left_center(), Align2::LEFT_CENTER, "ist-suzgec-kaldir", &label, Some(Icon::Close));
            if resp.clicked() {
                act = Some(Act::Filter(None));
            }
            let key = s.and_then(|s| s.artists.first()).map(|a| a.key.clone()).filter(|k| !k.starts_with("ad:"));
            if let Some(k) = key {
                let (_, go) = button::pill(ui, pos2(pr.right() + ds::S3, r.center().y), Align2::LEFT_CENTER, "ist-sanatci-sayfa", t!("istatistik.sanatci_sayfasi"), Some(Icon::External));
                if go.clicked() {
                    act = Some(Act::Artist(k));
                }
            }
            return act;
        }
        let id = egui::Id::NULL.with("ist-sanatci-ara");
        let mut q: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        let bw = w.min(360.0);
        let field = Rect::from_min_size(r.left_top() + vec2(0.0, 2.0), vec2(bw, 36.0));
        let resp = search_input(ui, field, "ist-sanatci-ara-kutu", &mut q, t!("istatistik.sanatci_suz"));
        ui.data_mut(|d| d.insert_temp(id, q.clone()));
        if !q.trim().is_empty() && (resp.has_focus() || resp.lost_focus()) {
            let cache_id = id.with("oneri");
            let cached: Option<(String, Vec<(String, String)>)> = ui.data(|d| d.get_temp(cache_id));
            let list = match cached {
                Some((cq, l)) if cq == q => l,
                _ => {
                    let l = self.engine.db.stats_artist_names(&q, 8).unwrap_or_default();
                    ui.data_mut(|d| d.insert_temp(cache_id, (q.clone(), l.clone())));
                    l
                }
            };
            // Öneriler kutunun altında, sayfanın üstünde (açılır liste).
            let area = egui::Area::new(id.with("liste")).order(egui::Order::Foreground).fixed_pos(field.left_bottom() + vec2(0.0, 6.0));
            area.show(ui.ctx(), |ui| {
                let h = list.len().max(1) as f32 * 40.0 + 8.0;
                let (box_r, _) = ui.allocate_exact_size(vec2(bw, h), Sense::hover());
                kit::shadow(ui, box_r, ds::r_m(), 18, [0, 6], ds::shadow(90));
                ui.painter().rect_filled(box_r, ds::r_m(), ds::surface());
                ui.painter().rect_stroke(box_r, ds::r_m(), Stroke::new(1.0, ds::veil(12)), egui::StrokeKind::Inside);
                if list.is_empty() {
                    kit::text(ui, pos2(box_r.left() + 14.0, box_r.top() + 24.0), Align2::LEFT_CENTER, t!("istatistik.sanatci_yok"), ds::small(), ds::text3(), bw - 28.0);
                }
                for (i, (key, name)) in list.iter().enumerate() {
                    let rr = Rect::from_min_size(box_r.left_top() + vec2(4.0, 4.0 + i as f32 * 40.0), vec2(bw - 8.0, 40.0));
                    let c = kit::click(ui, rr, ("ist-oneri", i), name);
                    if c.hovered() {
                        ui.painter().rect_filled(rr, ds::r_s(), ds::hover());
                    }
                    icons::paint_at(ui.painter(), pos2(rr.left() + 18.0, rr.center().y), 16.0, Icon::User, ds::text2());
                    kit::text(ui, pos2(rr.left() + 38.0, rr.center().y), Align2::LEFT_CENTER, name, ds::body(), ds::text(), rr.width() - 46.0);
                    if c.clicked() {
                        act = Some(Act::Filter(Some((key.clone(), name.clone()))));
                    }
                }
            });
            if act.is_some() {
                ui.data_mut(|d| d.insert_temp(id, String::new()));
            }
        }
        act
    }

    /// "Bütün sıralama": parça/sanatçı/albüm, süreye ya da dinleme sayısına göre, aranabilir,
    /// 50'şer yüklenir. Parça çalar, sanatçı süzer, albüm sanatçısına gider.
    fn stats_ranking(&mut self, ui: &mut egui::Ui, s: &Snap, a: f32) -> Option<Act> {
        let w = ui.available_width();
        let id = egui::Id::NULL.with("ist-siralama");
        // (tür, dinlemeye göre, arama, gösterilen sayı)
        let (mut kind, mut by_plays, mut q, mut shown): (u8, bool, String, usize) = ui.data(|d| d.get_temp(id)).unwrap_or((1, false, String::new(), 50));
        let (since, until) = if s.sel.span == Span::All { (0, i64::MAX) } else { (ms_of(s.p.start), ms_of(s.p.end)) };
        let key = (kind, by_plays, q.clone(), shown, scope(s.sel), since, until, IMPORTS.load(Ordering::Relaxed));
        let cache_id = id.with("veri");
        let rows: Arc<Vec<StatRow>> = match ui.data(|d| d.get_temp::<(RankKey, Arc<Vec<StatRow>>)>(cache_id)) {
            Some((k, v)) if k == key => v,
            _ => {
                let v = Arc::new(self.engine.db.stats_rank(kind, since, until, &scope(s.sel), &q, by_plays, 0, shown + 1).unwrap_or_default());
                ui.data_mut(|d| d.insert_temp(cache_id, (key, v.clone())));
                v
            }
        };
        let has_more = rows.len() > shown;
        let visible = &rows[..rows.len().min(shown)];
        let narrow = w < 640.0;
        let controls_h = if narrow { 128.0 } else { 44.0 };
        let h = PAD + HEAD + ds::S4 + controls_h + ds::S3 + visible.len().max(1) as f32 * 52.0 + if has_more { 56.0 } else { 0.0 } + PAD;
        let r = grid_row(ui, &[(12, h)])[0];
        let mut act = None;
        self.stat_card(ui, r, "ist-siralama-kart", a, |app, ui, r| {
            let ct = card_title(ui, r, t!("istatistik.butun_siralama"), None);
            let x = r.left() + PAD;
            let right = r.right() - PAD;
            let mut y = ct + ds::S3;
            let kinds: Vec<(u8, &str, Option<Icon>)> = vec![(1, t!("istatistik.parcalar"), None), (0, t!("istatistik.sanatcilar"), None), (2, t!("istatistik.albumler"), None)];
            if let Some(k) = button::segmented(ui, pos2(x, y + 20.0), "ist-sira-tur", &kinds, kind) {
                kind = k;
                shown = 50;
            }
            let orders: Vec<(u8, &str, Option<Icon>)> = vec![(0, t!("istatistik.sure_gore"), None), (1, t!("istatistik.dinleme_gore"), None)];
            let ow = seg_width(ui, &orders);
            let (ox, oy) = if narrow { (x, y + 62.0) } else { (x + seg_width(ui, &kinds) + ds::S4, y + 20.0) };
            if let Some(o) = button::segmented(ui, pos2(ox, oy), "ist-sira-duzen", &orders, by_plays as u8) {
                by_plays = o == 1;
            }
            let field = if narrow { Rect::from_min_size(pos2(x, y + 86.0), vec2(right - x, 36.0)) } else { Rect::from_min_max(pos2((ox + ow + ds::S4).max(right - 300.0), y + 2.0), pos2(right, y + 38.0)) };
            let before = q.clone();
            search_input(ui, field, "ist-sira-ara", &mut q, t!("istatistik.listede_ara"));
            if q != before {
                shown = 50;
            }
            y += controls_h + ds::S3;
            if visible.is_empty() {
                kit::text(ui, pos2(x, y + 24.0), Align2::LEFT_CENTER, t!("istatistik.henuz_yok"), ds::body(), ds::text3(), right - x);
            }
            for (i, row) in visible.iter().enumerate() {
                let rr = Rect::from_min_size(pos2(x - 10.0, y + i as f32 * 52.0), vec2(right - x + 20.0, 52.0));
                if !ui.is_rect_visible(rr) {
                    continue;
                }
                let resp = kit::click(ui, rr, ("ist-sira-satir", i), &row.name);
                if resp.hovered() {
                    ui.painter().rect_filled(rr, ds::r_m(), ds::hover());
                }
                let cy = rr.center().y;
                kit::text(ui, pos2(rr.left() + 40.0, cy), Align2::RIGHT_CENTER, &(i + 1).to_string(), bold(13.0), if i < 3 { ds::text() } else { ds::text3() }, 36.0);
                let cover = Rect::from_min_size(pos2(rr.left() + 50.0, cy - 19.0), Vec2::splat(38.0));
                app.image(ui, row.art.as_deref(), cover, if kind == 0 { 19.0 } else { ds::r_s() }, ds::well());
                let tx = cover.right() + ds::S3;
                let dur = fmt_dur(row.ms);
                let plays = count!(row.plays as u64, "istatistik.dinleme_tek", "istatistik.dinleme");
                let rw = 110.0;
                let tw = (rr.right() - 10.0 - rw - tx).max(40.0);
                let sub_text = row.sub.split(", ").next().unwrap_or(&row.sub);
                if sub_text.is_empty() {
                    kit::text(ui, pos2(tx, cy), Align2::LEFT_CENTER, &row.name, ds::title_bold(), ds::text(), tw);
                } else {
                    kit::text(ui, pos2(tx, cy - 1.0), Align2::LEFT_BOTTOM, &row.name, ds::title_bold(), ds::text(), tw);
                    kit::text(ui, pos2(tx, cy + 2.0), Align2::LEFT_TOP, sub_text, ds::small(), ds::text2(), tw);
                }
                let (big, small) = if by_plays { (plays.clone(), dur.clone()) } else { (dur.clone(), plays.clone()) };
                kit::text(ui, pos2(rr.right() - 10.0, cy - 1.0), Align2::RIGHT_BOTTOM, &big, bold(13.0), ds::text(), rw);
                kit::text(ui, pos2(rr.right() - 10.0, cy + 3.0), Align2::RIGHT_TOP, &small, ds::tiny(), ds::text3(), rw);
                if resp.clicked() {
                    act = Some(match kind {
                        1 => Act::Track(row.key.clone()),
                        0 => Act::Filter(Some((aname_of(&row.name), row.name.clone()))),
                        _ => Act::Artist(row.key.clone()),
                    });
                }
            }
            if has_more {
                let (_, more) = button::pill(ui, pos2(r.center().x, r.bottom() - PAD + 4.0), Align2::CENTER_BOTTOM, "ist-sira-daha", t!("istatistik.daha_fazla"), Some(Icon::ChevronDown));
                if more.clicked() {
                    shown += 50;
                }
            }
        });
        // Parça tıklandıysa çalınabilsin diye satırlar sayfaya verilir.
        if let Some(Act::Track(k)) = &act {
            let rows = visible.to_vec();
            self.play_stat_track(k, &rows);
            act = None;
        }
        ui.data_mut(|d| d.insert_temp(id, (kind, by_plays, q, shown)));
        act
    }

    /// "Bütün dinlemeler": tek tek her dinleme (ne zaman, ne kadar, nereden), aranabilir,
    /// yalnız atlananlar süzülebilir, yeni ya da uzun önce; 50'şer yüklenir.
    fn stats_history(&mut self, ui: &mut egui::Ui, s: &Snap, a: f32) -> Option<Act> {
        let w = ui.available_width();
        let id = egui::Id::NULL.with("ist-dinlemeler");
        // (yalnız atlananlar, uzun önce, arama, gösterilen)
        let (mut skipped, mut longest, mut q, mut shown): (bool, bool, String, usize) = ui.data(|d| d.get_temp(id)).unwrap_or((false, false, String::new(), 50));
        let (since, until) = if s.sel.span == Span::All { (0, i64::MAX) } else { (ms_of(s.p.start), ms_of(s.p.end)) };
        let key = (skipped, longest, q.clone(), shown, scope(s.sel), since, until, IMPORTS.load(Ordering::Relaxed));
        let cache_id = id.with("veri");
        let rows: Arc<Vec<crate::db::PlayRow>> = match ui.data(|d| d.get_temp::<(PlaysKey, Arc<Vec<crate::db::PlayRow>>)>(cache_id)) {
            Some((k, v)) if k == key => v,
            _ => {
                let v = Arc::new(self.engine.db.stats_plays(since, until, &scope(s.sel), &q, skipped, longest, 0, shown + 1).unwrap_or_default());
                ui.data_mut(|d| d.insert_temp(cache_id, (key, v.clone())));
                v
            }
        };
        let has_more = rows.len() > shown;
        let visible = &rows[..rows.len().min(shown)];
        let narrow = w < 640.0;
        let controls_h = if narrow { 128.0 } else { 44.0 };
        let row_h = 54.0;
        let h = PAD + HEAD + ds::S4 + controls_h + ds::S3 + visible.len().max(1) as f32 * row_h + if has_more { 56.0 } else { 0.0 } + PAD;
        let r = grid_row(ui, &[(12, h)])[0];
        let mut act = None;
        let today = s.today;
        self.stat_card(ui, r, "ist-dinlemeler-kart", a, |app, ui, r| {
            let ct = card_title(ui, r, t!("istatistik.butun_dinlemeler"), Some(&t!("istatistik.atlanan_oran", n = s.habits.skipped.to_string(), toplam = s.habits.attempts.to_string())));
            let x = r.left() + PAD;
            let right = r.right() - PAD;
            let mut y = ct + ds::S3;
            let which: Vec<(u8, &str, Option<Icon>)> = vec![(0, t!("istatistik.hepsi"), None), (1, t!("istatistik.atlananlar"), None)];
            if let Some(k) = button::segmented(ui, pos2(x, y + 20.0), "ist-din-tur", &which, skipped as u8) {
                skipped = k == 1;
                shown = 50;
            }
            let orders: Vec<(u8, &str, Option<Icon>)> = vec![(0, t!("istatistik.yeni_once"), None), (1, t!("istatistik.uzun_once"), None)];
            let ow = seg_width(ui, &orders);
            let (ox, oy) = if narrow { (x, y + 62.0) } else { (x + seg_width(ui, &which) + ds::S4, y + 20.0) };
            if let Some(o) = button::segmented(ui, pos2(ox, oy), "ist-din-duzen", &orders, longest as u8) {
                longest = o == 1;
            }
            let field = if narrow { Rect::from_min_size(pos2(x, y + 86.0), vec2(right - x, 36.0)) } else { Rect::from_min_max(pos2((ox + ow + ds::S4).max(right - 300.0), y + 2.0), pos2(right, y + 38.0)) };
            let before = q.clone();
            search_input(ui, field, "ist-din-ara", &mut q, t!("istatistik.dinleme_ara"));
            if q != before {
                shown = 50;
            }
            y += controls_h + ds::S3;
            if visible.is_empty() {
                kit::text(ui, pos2(x, y + 24.0), Align2::LEFT_CENTER, t!("istatistik.henuz_yok"), ds::body(), ds::text3(), right - x);
            }
            for (i, p) in visible.iter().enumerate() {
                let rr = Rect::from_min_size(pos2(x - 10.0, y + i as f32 * row_h), vec2(right - x + 20.0, row_h));
                if !ui.is_rect_visible(rr) {
                    continue;
                }
                let resp = kit::click(ui, rr, ("ist-din-satir", i), &p.title);
                if resp.hovered() {
                    ui.painter().rect_filled(rr, ds::r_m(), ds::hover());
                }
                let cy = rr.center().y;
                // Sol: gün ve saat.
                let when = chrono::DateTime::from_timestamp_millis(p.ts).map(|t| t.with_timezone(&Local)).map(|t| (day_label(t.date_naive(), today), t.format("%H:%M").to_string())).unwrap_or_default();
                let tw0 = if narrow { 0.0 } else { 136.0 };
                if !narrow {
                    kit::text(ui, pos2(rr.left() + 10.0, cy - 1.0), Align2::LEFT_BOTTOM, &when.0, ds::small(), ds::text2(), tw0 - 8.0);
                    kit::text(ui, pos2(rr.left() + 10.0, cy + 2.0), Align2::LEFT_TOP, &when.1, ds::tiny(), ds::text3(), tw0 - 8.0);
                }
                let cover = Rect::from_min_size(pos2(rr.left() + 10.0 + tw0, cy - 19.0), Vec2::splat(38.0));
                app.image(ui, p.art.as_deref(), cover, ds::r_s(), ds::well());
                let tx = cover.right() + ds::S3;
                let rw = if narrow { 86.0 } else { 120.0 };
                let tw = (rr.right() - 10.0 - rw - tx).max(40.0);
                kit::text(ui, pos2(tx, cy - 1.0), Align2::LEFT_BOTTOM, if p.title.is_empty() { "—" } else { &p.title }, ds::title_bold(), ds::text(), tw);
                let artist = p.artist.split(", ").next().unwrap_or(&p.artist);
                let sub = if narrow { format!("{artist} · {} {}", when.0, when.1) } else if p.album.is_empty() { artist.to_string() } else { format!("{artist} · {}", p.album) };
                kit::text(ui, pos2(tx, cy + 2.0), Align2::LEFT_TOP, &sub, ds::small(), ds::text2(), tw);
                // Sağ: dinlenen süre, servis noktası, atlandıysa etiket.
                let secs = p.ms / 1000;
                let len = format!("{}:{:02}", secs / 60, secs % 60);
                kit::text(ui, pos2(rr.right() - 10.0, cy - 1.0), Align2::RIGHT_BOTTOM, &len, bold(13.0), ds::text(), rw);
                let col = if p.src == "soundcloud" { ds::soundcloud() } else { ds::spotify() };
                let skipped_row = p.ms < 30_000;
                let tag = if skipped_row { t!("istatistik.atlandi") } else if p.src == "soundcloud" { "SoundCloud" } else { "Spotify" };
                let tg = kit::galley(ui, tag, ds::tiny(), if skipped_row { ds::warn() } else { ds::text3() }, rw);
                let tr = Align2::RIGHT_TOP.anchor_size(pos2(rr.right() - 10.0, cy + 4.0), tg.size());
                ui.painter().galley(tr.min, tg, ds::text3());
                ui.painter().circle_filled(pos2(tr.left() - 7.0, tr.center().y), 3.0, col);
                if resp.clicked() && p.key.starts_with("spotify:spotify:track:") {
                    act = Some(Act::Track(p.key.clone()));
                }
            }
            if has_more {
                let (_, more) = button::pill(ui, pos2(r.center().x, r.bottom() - PAD + 4.0), Align2::CENTER_BOTTOM, "ist-din-daha", t!("istatistik.daha_fazla"), Some(Icon::ChevronDown));
                if more.clicked() {
                    shown += 50;
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(id, (skipped, longest, q, shown)));
        if let Some(Act::Track(k)) = &act {
            let rows: Vec<StatRow> = visible.iter().map(|p| StatRow { name: p.title.clone(), sub: p.artist.clone(), key: p.key.clone(), plays: 1, ms: p.ms, art: p.art.clone() }).collect();
            self.play_stat_track(k, &rows);
            act = None;
        }
        act
    }

    /// Spotify geçmişi kartı: "Dosya seç" (JSON ya da Spotify'ın gönderdiği zip; masaüstünde
    /// pencereye sürüklemek de olur), henüz yoksa "Spotify'da iste"; aktarıldıysa "Kaldır".
    /// Telefonda kartın tamamı dokunulabilir (sürükle-bırak yok).
    fn stats_import(&mut self, ui: &mut egui::Ui, s: &Snap, fx: &Fx, ci: usize) {
        let w = ui.available_width();
        let hovering = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        let narrow = w < 560.0;
        // Kısa paket uyarısı kartın altına bir satır ekler.
        let note_h = if s.imported_short { 40.0 } else { 0.0 };
        let r = grid_row(ui, &[(12, (if narrow { 176.0 } else { 108.0 }) + note_h)])[0];
        let imported = s.imported;
        self.stat_card(ui, r, "ist-ice-aktar", fx.card(ci), |app, ui, r| {
            // Telefonda kartın tamamı seçiciyi açar (düğmeler kendi tıklamalarını alır).
            let card = ds::phone().then(|| kit::click(ui, r, "ist-ice-aktar-kart", t!("istatistik.dosya_sec")));
            let hv = ds::anim(ui.ctx(), egui::Id::NULL.with("ist-birak"), hovering || card.as_ref().is_some_and(|c| c.is_pointer_button_down_on()), ds::FAST);
            if hv > 0.0 {
                ui.painter().rect_filled(r, ds::r_xl(), kit::with_alpha(ds::green(), (30.0 * hv) as u8));
                ui.painter().rect_stroke(r.shrink(1.0), ds::r_xl(), Stroke::new(1.5, kit::with_alpha(ds::green(), (255.0 * hv) as u8)), egui::StrokeKind::Inside);
            }
            // Uyarı satırı dışında kalan alanın ortası.
            let bottom = r.bottom() - note_h;
            let cy = if narrow { r.top() + PAD + 28.0 } else { (r.top() + bottom) / 2.0 };
            let tile = Rect::from_min_size(pos2(r.left() + PAD, cy - 28.0), Vec2::splat(56.0));
            ui.painter().rect_filled(tile, ds::r_m(), ds::mix(ds::item(), ds::green(), 0.22 * hv));
            icons::paint_at(ui.painter(), tile.center(), 26.0, Icon::Folder, ds::mix(ds::text2(), ds::green(), hv));
            // Düğmeler: dar kartta altta soldan, genişte sağda ortalı.
            let (primary, pi) = if imported > 0 { (t!("istatistik.dosya_ekle"), Icon::Plus) } else { (t!("istatistik.dosya_sec"), Icon::FolderOpen) };
            let (secondary, si) = if imported > 0 { (t!("istatistik.gecmisi_kaldir"), Icon::Trash) } else { (t!("istatistik.spotifyda_iste"), Icon::External) };
            let (p_rect, p_resp, s_rect, s_resp) = if narrow {
                let (pr, presp) = button::pill(ui, pos2(r.left() + PAD, bottom - PAD), Align2::LEFT_BOTTOM, "ist-sec", primary, Some(pi));
                let (sr, sresp) = button::pill(ui, pos2(pr.right() + ds::S3, bottom - PAD), Align2::LEFT_BOTTOM, "ist-gecmis", secondary, Some(si));
                (pr, presp, sr, sresp)
            } else {
                let (sr, sresp) = button::pill(ui, pos2(r.right() - PAD, cy), Align2::RIGHT_CENTER, "ist-gecmis", secondary, Some(si));
                let (pr, presp) = button::pill(ui, pos2(sr.left() - ds::S3, cy), Align2::RIGHT_CENTER, "ist-sec", primary, Some(pi));
                (pr, presp, sr, sresp)
            };
            let _ = s_rect;
            if p_resp.clicked() || card.is_some_and(|c| c.clicked()) {
                app.pick_history();
            }
            if s_resp.clicked() {
                if imported > 0 {
                    let _ = app.engine.db.clear_history_import();
                    app.stats_cache = None;
                    app.engine.notify(crate::engine::ToastKind::Info, t!("istatistik.gecmis_kaldirildi"));
                } else {
                    ui.ctx().open_url(egui::OpenUrl::new_tab("https://www.spotify.com/account/privacy/"));
                }
            }
            let tx = tile.right() + ds::S4;
            let tw = if narrow { r.right() - PAD - tx } else { p_rect.left() - ds::S6 - tx };
            let title = if hovering {
                t!("istatistik.birak")
            } else if imported > 0 {
                t!("istatistik.gecmis_aktarildi")
            } else {
                t!("istatistik.gecmisi_aktar")
            };
            let span_line = s.imported_span.map(|(a, b)| t!("istatistik.aktarildi_aralik", n = grouped(imported), aralik = range_label(a, b, s.today)).to_string());
            let hint = if let Some(line) = span_line {
                let more = if ds::phone() { t!("istatistik.yeni_indirme_tel") } else { t!("istatistik.yeni_indirme") };
                if s.imported_short { line } else { format!("{line}\n{more}") }
            } else if imported > 0 && ds::phone() {
                count!(imported, "istatistik.aktarildi_ipucu_tel_tek", "istatistik.aktarildi_ipucu_tel")
            } else if imported > 0 {
                count!(imported, "istatistik.aktarildi_ipucu_tek", "istatistik.aktarildi_ipucu")
            } else if ds::phone() {
                t!("istatistik.aktar_ipucu_telefon").to_string()
            } else {
                t!("istatistik.aktar_ipucu").to_string()
            };
            // Başlık ve açıklama birlikte simgeye göre ortalanır.
            let th = kit::galley(ui, title, ds::title_bold(), ds::text(), tw).size().y;
            let hh = kit::galley_wrapped(ui, &hint, ds::small(), ds::text2(), tw, 3).size().y;
            let y0 = cy - (th + 2.0 + hh) / 2.0;
            kit::text(ui, pos2(tx, y0), Align2::LEFT_TOP, title, ds::title_bold(), ds::text(), tw);
            kit::text_wrapped(ui, pos2(tx, y0 + th + 2.0), &hint, ds::small(), ds::text2(), tw, 3);
            // Hesap verisi paketi: yalnız son 1 yıl. Genişletilmiş geçmişin nasıl isteneceğini söyle.
            if s.imported_short {
                let ny = bottom + note_h / 2.0;
                let x = r.left() + PAD;
                icons::paint_at(ui.painter(), pos2(x + 9.0, ny), 17.0, Icon::Warning, ds::warn());
                let (_, go) = button::link(ui, pos2(x + 26.0, ny), Align2::LEFT_CENTER, "ist-genis-iste", if narrow { t!("istatistik.kisa_paket_kisa") } else { t!("istatistik.kisa_paket") }, ds::small(), ds::text(), r.right() - PAD - x - 26.0);
                if go {
                    ui.ctx().open_url(egui::OpenUrl::new_tab("https://www.spotify.com/account/privacy/"));
                }
            }
        });
    }

    /// Pencereye bırakılan Spotify geçmişi dosyalarını arka planda içe aktar.
    fn stats_drop(&mut self, ui: &egui::Ui) {
        let dropped: Vec<std::path::PathBuf> = ui.ctx().input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !dropped.is_empty() {
            self.import_history(dropped);
        }
        // Telefonda dosya seçiciden gelenler.
        #[cfg(target_os = "ios")]
        if let Some(picked) = crate::ios_files::take_picked() {
            self.import_history(picked);
        }
    }

    /// Spotify geçmişini seç: masaüstünde dosya penceresi (JSON ya da zip), telefonda "Dosyalar".
    fn pick_history(&mut self) {
        if cfg!(test) {
            return;
        }
        #[cfg(target_os = "ios")]
        crate::ios_files::pick_history();
        #[cfg(not(target_os = "ios"))]
        if let Some(files) = crate::dialogs::pick_history(t!("istatistik.gecmisi_aktar")) {
            self.import_history(files);
        }
    }

    /// Seçilen ya da bırakılan yolları (klasör, JSON, zip) arka planda içe aktar.
    fn import_history(&mut self, paths: Vec<std::path::PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let files: Vec<std::path::PathBuf> = paths.iter().flat_map(|p| crate::history::expand(p)).collect();
        if files.is_empty() {
            self.engine.notify(crate::engine::ToastKind::Error, t!("istatistik.dosya_yok"));
            return;
        }
        let db = self.engine.db.clone();
        let handle = self.engine.clone();
        self.engine.state.lock().unwrap().notify_keyed(crate::engine::ToastKind::Info, "ice-aktar", count!(files.len() as u64, "istatistik.aktariliyor_tek", "istatistik.aktariliyor"));
        self.stats_cache = None;
        std::thread::spawn(move || {
            let mut added = 0;
            let mut seen = 0;
            for f in files {
                if let Ok(text) = std::fs::read_to_string(&f) {
                    let rows = crate::history::parse(&text);
                    seen += rows.len();
                    if rows.iter().any(|r| r.extended) {
                        let _ = db.set(GENIS_KEY, "1");
                    }
                    added += db.import_history(&rows).unwrap_or(0);
                }
            }
            IMPORTS.fetch_add(1, Ordering::Relaxed);
            handle.state.lock().unwrap().notify_keyed(
                crate::engine::ToastKind::Success,
                "ice-aktar",
                count!(added as u64, "istatistik.aktarim_bitti_tek", "istatistik.aktarim_bitti", okunan = grouped(seen as u64)),
            );
        });
    }
}

// ---------- denetimler ----------

fn seg_width(ui: &egui::Ui, items: &[(u8, &str, Option<Icon>)]) -> f32 {
    items.iter().map(|(_, l, _)| kit::galley(ui, l, ds::title_bold(), ds::text(), 200.0).size().x + 34.0).sum::<f32>() + 8.0
}

/// Dönem adı alanı sabit genişlikte: oklar dönemden döneme kaymaz.
fn nav_label_w(ui: &egui::Ui, span: Span) -> f32 {
    let w = |s: &str| kit::galley(ui, s, ds::title_bold(), ds::text(), 400.0).size().x;
    // En uzun adlar: iki yıla yayılan hafta, en uzun ay adı.
    let (a, b) = (ymd(2026, 12, 28), ymd(2027, 1, 3));
    let widest = match span {
        Span::Week => w(&range_label(a, b, ymd(2000, 1, 1))),
        Span::Month => months().iter().map(|m| w(&format!("{m} 2026"))).fold(0.0, f32::max),
        Span::Year => w(t!("istatistik.gecen_yil")),
        Span::All => w(&t!("istatistik.tumu_aralik", tarih = date_text(a, months_short()[11], true))),
    };
    widest + ds::S4
}

fn nav_width(ui: &egui::Ui, span: Span) -> f32 {
    nav_label_w(ui, span) + 2.0 * (34.0 + ds::S2)
}

/// ‹ dönem › gezgini (sağ kenarı `right_center`'a yaslı). Dönem adına tıklanınca bu döneme
/// dönülür; geçmişteyken solunda "Bugün" düğmesi çıkar.
fn navigator(ui: &egui::Ui, right_center: Pos2, w: f32, sel: Sel, p: Period, today: NaiveDate, first: Option<NaiveDate>) -> Option<Act> {
    let d = 34.0;
    let cy = right_center.y;
    let next = Rect::from_center_size(pos2(right_center.x - d / 2.0, cy), Vec2::splat(d));
    let all = sel.span == Span::All;
    // Tümünde ok yok: ad bütün alana yayılır (sağa yaslı).
    let lab = if all {
        Rect::from_min_max(pos2(right_center.x - w, cy - d / 2.0), pos2(right_center.x, cy + d / 2.0))
    } else {
        Rect::from_min_max(pos2(right_center.x - w + d + ds::S2, cy - d / 2.0), pos2(next.left() - ds::S2, cy + d / 2.0))
    };
    let prev = Rect::from_center_size(pos2(lab.left() - ds::S2 - d / 2.0, cy), Vec2::splat(d));
    let label = if all {
        match first {
            Some(f) => t!("istatistik.tumu_aralik", tarih = date_text(f, months_short()[f.month0() as usize], true)),
            None => t!("istatistik.tum_zamanlar").into(),
        }
    } else {
        period_label(sel.span, p, today)
    };
    let mut act = None;
    let can_prev = !all && first.is_some_and(|f| period(sel.span, sel.offset - 1, today, None).end > f);
    let can_next = !all && sel.offset < 0;
    if !all {
        if button::IconButton::new(Icon::Back, t!("istatistik.onceki_donem")).id("ist-onceki").circle(ds::item()).fg(ds::text()).glyph(16.0).enabled(can_prev).show(ui, prev).clicked() {
            act = Some(Act::Sel(Sel { offset: sel.offset - 1, ..sel }));
        }
        if button::IconButton::new(Icon::Forward, t!("istatistik.sonraki_donem")).id("ist-sonraki").circle(ds::item()).fg(ds::text()).glyph(16.0).enabled(can_next).show(ui, next).clicked() {
            act = Some(Act::Sel(Sel { offset: sel.offset + 1, ..sel }));
        }
    }
    let resp = kit::click(ui, lab, "ist-donem-adi", &label);
    let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() && sel.offset != 0, ds::FAST);
    if hv > 0.0 {
        ui.painter().rect_filled(lab, lab.height() / 2.0, kit::with_alpha(ds::item(), (255.0 * hv) as u8));
    }
    let lab_text = if all { lab.right_center() } else { lab.center() };
    kit::text(ui, lab_text, if all { Align2::RIGHT_CENTER } else { Align2::CENTER_CENTER }, &label, ds::title_bold(), ds::text(), lab.width());
    if resp.clicked() && sel.offset != 0 {
        act = Some(Act::Sel(Sel { offset: 0, ..sel }));
    }
    if sel.offset != 0 {
        let (_, r) = button::pill(ui, pos2(prev.left() - ds::S3, cy), Align2::RIGHT_CENTER, "ist-bugun", t!("istatistik.bugun"), None);
        if r.clicked() {
            act = Some(Act::Sel(Sel { offset: 0, ..sel }));
        }
    }
    act
}

// ---------- çizim yardımcıları ----------

/// Kart başlığı ve altında alt başlık (yan yana dizilen küçük grafik kartlarında hepsi aynı
/// hizada başlasın diye). İçeriğin başladığı y döner.
fn card_title_sub(ui: &egui::Ui, r: Rect, title: &str, sub: Option<&str>) -> f32 {
    let y = r.top() + PAD + HEAD / 2.0;
    let inner = r.width() - 2.0 * PAD;
    kit::text(ui, pos2(r.left() + PAD, y), Align2::LEFT_CENTER, title, ds::h3(), ds::text(), inner);
    if let Some(s) = sub {
        kit::text(ui, pos2(r.left() + PAD, y + 22.0), Align2::LEFT_CENTER, s, ds::small(), ds::text2(), inner);
    }
    r.top() + PAD + HEAD + 18.0 + ds::S4
}

/// Kart başlığı (sol) ve isteğe bağlı yan bilgi (sağ). İçeriğin başladığı y döner.
fn card_title(ui: &egui::Ui, r: Rect, title: &str, accessory: Option<&str>) -> f32 {
    let y = r.top() + PAD + HEAD / 2.0;
    let inner = r.width() - 2.0 * PAD;
    let tw = kit::galley(ui, title, ds::h3(), ds::text(), f32::INFINITY).size().x;
    let aw = accessory.map(|a| kit::galley(ui, a, ds::small(), ds::text2(), f32::INFINITY).size().x).unwrap_or(0.0);
    kit::text(ui, pos2(r.left() + PAD, y), Align2::LEFT_CENTER, title, ds::h3(), ds::text(), inner);
    match accessory {
        // Sığarsa sağda; dar kartta başlığın altında.
        Some(a) if tw + ds::S4 + aw <= inner => {
            kit::text(ui, pos2(r.right() - PAD, y), Align2::RIGHT_CENTER, a, ds::small(), ds::text2(), inner);
        }
        Some(a) => {
            kit::text(ui, pos2(r.left() + PAD, y + 22.0), Align2::LEFT_CENTER, a, ds::small(), ds::text2(), inner);
            return r.top() + PAD + HEAD + 18.0 + ds::S4;
        }
        None => {}
    }
    r.top() + PAD + HEAD + ds::S4
}

/// Yazının taban çizgisi (galeri üstünden).
fn baseline_of(g: &Galley) -> f32 {
    g.rows.first().and_then(|r| r.row.glyphs.first().map(|gl| r.pos.y + gl.pos.y)).unwrap_or(g.size().y * 0.8)
}

/// Ortak taban çizgisine dizilen parçalar (büyük sayı + küçük birim); genişliği döner.
fn rich(ui: &egui::Ui, x: f32, baseline: f32, parts: &[(String, FontId, Color32)]) -> f32 {
    let mut cx = x;
    for (s, f, c) in parts {
        let g = kit::galley(ui, s, f.clone(), *c, f32::INFINITY);
        let b = baseline_of(&g);
        let w = g.size().x;
        ui.painter().galley_with_override_text_color(pos2(cx, baseline - b), g, *c);
        cx += w;
    }
    cx - x
}

/// Süreyi büyük sayı + küçük birim parçalarına böl ("21" "sa" "24" "dk").
fn dur_parts(ms: u64, num: FontId, unit: FontId) -> Vec<(String, FontId, Color32)> {
    let m = ms / 60_000;
    let (h, mm) = (m / 60, m % 60);
    let n = |s: String| (s, num.clone(), ds::text());
    let u = |s: String| (s, unit.clone(), ds::text2());
    let (sa, dk) = (t!("istatistik.birim_sa"), t!("istatistik.birim_dk"));
    if h >= 100 {
        vec![n(grouped(h)), u(format!(" {sa}"))]
    } else if h >= 1 && mm > 0 {
        vec![n(h.to_string()), u(format!(" {sa}  ")), n(mm.to_string()), u(format!(" {dk}"))]
    } else if h >= 1 {
        vec![n(h.to_string()), u(format!(" {sa}"))]
    } else {
        vec![n(m.to_string()), u(format!(" {dk}"))]
    }
}

/// Grafik ipucu: üstte tarih/saat, altta değer. Tooltip katmanında, ekrandan taşmaz.
fn tip(ui: &egui::Ui, anchor: Pos2, head: &str, value: &str) {
    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::NULL.with("ist-ipucu")));
    let g1 = kit::galley(ui, head, ds::tiny(), ds::text2(), 300.0);
    let g2 = kit::galley(ui, value, bold(14.0), ds::text(), 300.0);
    let size = vec2(g1.size().x.max(g2.size().x) + 24.0, g1.size().y + g2.size().y + 16.0);
    let screen = ui.ctx().content_rect();
    let x = (anchor.x - size.x / 2.0).clamp(screen.left() + 8.0, screen.right() - size.x - 8.0);
    let r = Rect::from_min_size(pos2(x, anchor.y - size.y - 10.0), size);
    painter.add(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: ds::shadow(120) }.as_shape(r, CornerRadius::same(10)));
    painter.rect_filled(r, 10.0, ds::popup());
    painter.rect_stroke(r, 10.0, Stroke::new(1.0, ds::veil(18)), egui::StrokeKind::Inside);
    let h1 = g1.size().y;
    painter.galley_with_override_text_color(pos2(r.left() + 12.0, r.top() + 8.0), g1, ds::text2());
    painter.galley_with_override_text_color(pos2(r.left() + 12.0, r.top() + 8.0 + h1), g2, ds::text());
}

/// Eksen adımı (dakika): en fazla 4 çizgi.
fn nice_step(max_min: f64) -> f64 {
    for s in [5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 180.0, 240.0, 360.0, 480.0, 720.0, 1200.0, 1800.0, 3000.0, 6000.0, 12000.0, 30000.0, 60000.0] {
        if max_min / s <= 4.0 {
            return s;
        }
    }
    (max_min / 4.0).ceil().max(1.0)
}

fn axis_label(min: f64) -> String {
    let h = min / 60.0;
    if min < 60.0 {
        t!("istatistik.dk", n = format!("{min:.0}"))
    } else if (h - h.round()).abs() < 0.01 {
        t!("istatistik.sa", n = grouped(h.round() as u64))
    } else {
        t!("istatistik.sa", n = format!("{h:.1}").replace('.', t!("bicim.ondalik")))
    }
}

/// Üstü yuvarlak çubuk.
fn bar(ui: &egui::Ui, r: Rect, col: Color32) {
    let rad = (r.width() / 2.0).min(6.0).min(r.height()) as u8;
    ui.painter().rect_filled(r, CornerRadius { nw: rad, ne: rad, sw: 2.min(rad), se: 2.min(rad) }, col);
}

// ---------- başlık kartı ----------

/// Karşılaştırma satırları: bu dönem ve önceki; "Tümü"nde son üç yıl.
fn compare_rows(s: &Snap, today: NaiveDate) -> Vec<(String, u64)> {
    match s.prev {
        Some((_, pms)) => vec![(relative_label(s.sel, s.p, today), s.totals.1), (s.prev_label.clone(), pms)],
        None => s.years.iter().rev().take(3).map(|(y, ms)| (y.to_string(), *ms)).collect(),
    }
}

fn rows_h(n: usize) -> f32 {
    n as f32 * 32.0 + (n as f32 - 1.0).max(0.0) * 12.0
}

/// Başlık kartının yüksekliği: dar ekranda karşılaştırma alta, sayılar iki satıra iner.
fn hero_h(w: f32, rows: usize) -> f32 {
    let mut h = 264.0;
    if w < 600.0 && rows > 0 {
        h += rows_h(rows) + ds::S6;
    }
    if w < 520.0 {
        h += 64.0;
    }
    h
}

fn hero(ui: &egui::Ui, r: Rect, g: &Grid, s: &Snap, rel: &str, rows: &[(String, u64)], fx: &Fx) {
    // Soldan sağa sönen yeşil ton (opak renklerle: yarı saydam karışım koyulaştırıyordu).
    kit::round_gradient(ui, r, ds::r_xl(), ds::mix(ds::surface(), ds::green(), if ds::is_light() { 0.07 } else { 0.085 }), ds::surface(), false);
    ui.painter().rect_stroke(r, ds::r_xl(), Stroke::new(1.0, ds::veil(8)), egui::StrokeKind::Inside);
    let x = r.left() + PAD;
    let right = r.right() - PAD;
    let top = r.top() + PAD;
    let w = r.width();
    let side = w >= 600.0;
    kit::text_spaced_font(ui, pos2(x, top + 7.0), Align2::LEFT_CENTER, &tr_upper(rel), ds::label(), 1.6, ds::green());
    // Toplam süre: sayfaya girişte sayarak gelir, dönem değişince eskisinden kayar.
    let target = (s.totals.1 / 60_000) as f32;
    let tw = ui.ctx().animate_value_with_time(egui::Id::NULL.with("ist-sure"), target, if fx.reduced { 0.0 } else { 0.55 });
    let shown = tw * fx.card(0).max(fx.k(fx.enter, 0.0, 0.9));
    let ms = if (shown - target).abs() < 0.5 { s.totals.1 } else { shown.max(0.0) as u64 * 60_000 };
    let big = if w < 420.0 { 46.0 } else { 60.0 };
    let base = top + 22.0 + big * 0.93;
    rich(ui, x, base, &dur_parts(ms, bold(big), bold(big * 0.42)));

    // Değişim hapı.
    let dy = top + 106.0 + 12.0;
    match s.prev {
        Some((_, pms)) if pms > 0 => {
            let pct = (s.totals.1 as f64 - pms as f64) / pms as f64 * 100.0;
            let up = pct >= 0.0;
            let col = if up { ds::green() } else { ds::danger() };
            let txt = format!("{} {}", if up { "↑" } else { "↓" }, t!("istatistik.yuzde", n = grouped(pct.abs().round() as u64)));
            let gw = kit::galley(ui, &txt, bold(13.0), col, 200.0).size().x;
            let pill = Rect::from_min_size(pos2(x, dy - 13.0), vec2(gw + 20.0, 26.0));
            ui.painter().rect_filled(pill, 13.0, kit::with_alpha(col, if ds::is_light() { 30 } else { 40 }));
            kit::text(ui, pill.center(), Align2::CENTER_CENTER, &txt, bold(13.0), col, 200.0);
            kit::text(ui, pos2(pill.right() + ds::S2, dy), Align2::LEFT_CENTER, compare_phrase(s.sel), ds::body(), ds::text2(), (if side { g.x(6) - ds::S6 } else { right }) - pill.right() - ds::S2);
        }
        Some(_) => {
            kit::text(ui, pos2(x, dy), Align2::LEFT_CENTER, t!("istatistik.onceki_donem_bos"), ds::body(), ds::text3(), right - x);
        }
        None => {
            let busiest = s.years.iter().max_by_key(|y| y.1).map(|y| y.0).unwrap_or(s.today.year());
            let txt = count!(s.active as u64, "istatistik.aktif_gun_yogun_yil_tek", "istatistik.aktif_gun_yogun_yil", yil = busiest);
            kit::text(ui, pos2(x, dy), Align2::LEFT_CENTER, &txt, ds::body(), ds::text2(), if side { g.x(6) - ds::S6 - x } else { right - x });
        }
    }

    // Karşılaştırma çubukları: yanda (geniş) ya da altta (dar).
    let (cx, cw, cy) = if side {
        let area = (top, top + 142.0);
        (g.x(6) + PAD, right - g.x(6) - PAD, area.0 + (area.1 - area.0 - rows_h(rows.len())) / 2.0)
    } else {
        (x, right - x, dy + 13.0 + ds::S6)
    };
    let max = rows.iter().map(|r| r.1).max().unwrap_or(1).max(1) as f32;
    for (i, (label, v)) in rows.iter().enumerate() {
        let y = cy + i as f32 * 44.0;
        let strong = i == 0;
        kit::text(ui, pos2(cx, y + 9.0), Align2::LEFT_CENTER, label, ds::small(), if strong { ds::text() } else { ds::text2() }, cw * 0.6);
        kit::text(ui, pos2(cx + cw, y + 9.0), Align2::RIGHT_CENTER, &fmt_dur(*v), bold(13.5), if strong { ds::text() } else { ds::text2() }, cw * 0.4);
        let track = Rect::from_min_size(pos2(cx, y + 24.0), vec2(cw, 8.0));
        ui.painter().rect_filled(track, 4.0, ds::veil(10));
        let k = fx.grow(0.15 + 0.08 * i as f64, 0.7);
        let fw = (cw * *v as f32 / max * k).max(if *v > 0 { 8.0 } else { 0.0 });
        ui.painter().rect_filled(Rect::from_min_size(track.min, vec2(fw, 8.0)), 4.0, if strong { ds::green() } else { ds::text3() });
    }

    // Sayılar: ızgaranın 0, 3, 6, 9. sütunlarına hizalı.
    let div = r.top() + 166.0 + if side || rows.is_empty() { 0.0 } else { rows_h(rows.len()) + ds::S6 };
    ui.painter().line_segment([pos2(x, div), pos2(right, div)], Stroke::new(1.0, ds::veil(14)));
    let days = s.elapsed.max(1) as u64;
    let k = fx.card(0).max(fx.k(fx.enter, 0.0, 0.9));
    let items: [(String, &str); 4] = [
        (grouped((s.totals.0 as f32 * k) as u64), t!("istatistik.ozet_dinleme")),
        (grouped((s.totals.2 as f32 * k) as u64), t!("istatistik.ozet_parca")),
        (grouped((s.totals.3 as f32 * k) as u64), t!("istatistik.ozet_sanatci")),
        (String::new(), t!("istatistik.gunluk_ortalama")),
    ];
    let two_rows = w < 520.0;
    for (i, (val, label)) in items.iter().enumerate() {
        let (col, row) = if two_rows { (i % 2, i / 2) } else { (i, 0) };
        let mx = if two_rows { x + col as f32 * (right - x) / 2.0 } else if i == 0 { x } else { g.x(3 * i) + PAD };
        let mw = if two_rows { (right - x) / 2.0 - ds::S3 } else { (g.w(3) - ds::S3).min(right - mx) };
        let vb = div + 20.0 + 24.0 + row as f32 * 64.0;
        if i == 3 {
            let avg = ((s.totals.1 / days) as f32 * k) as u64;
            rich(ui, mx, vb, &dur_parts(avg, bold(26.0), bold(15.0)));
        } else {
            kit::text(ui, pos2(mx, vb - baseline_of(&kit::galley(ui, val, bold(26.0), ds::text(), mw))), Align2::LEFT_TOP, val, bold(26.0), ds::text(), mw);
        }
        // Sığmazsa kısa adı ("Günlük ortalama" → "Günlük ort.").
        let label = if i == 3 && kit::galley(ui, label, ds::small(), ds::text2(), f32::INFINITY).size().x > mw { t!("istatistik.gunluk_ort") } else { label };
        kit::text(ui, pos2(mx, vb + 16.0), Align2::LEFT_CENTER, label, ds::small(), ds::text2(), mw);
    }
}

// ---------- etkinlik ----------

/// Hafta ve ay: gün çubukları, ızgara çizgileri, kesik ortalama çizgisi.
fn day_bars(ui: &egui::Ui, r: Rect, s: &Snap, fx: &Fx) {
    let acc = s.peak.map(|(d, ms)| t!("istatistik.en_yogun_gun", tarih = date_text(d, months_short()[d.month0() as usize], false), sure = fmt_long(ms)));
    let ct = card_title(ui, r, t!("istatistik.gunluk_dinleme"), acc.as_deref());
    let axis = 44.0;
    let plot = Rect::from_min_max(pos2(r.left() + PAD, ct + 10.0), pos2(r.right() - PAD - axis, r.bottom() - PAD - 24.0));
    let n = (s.p.end - s.p.start).num_days().max(1) as usize;
    let max_min = s.days.values().copied().max().unwrap_or(0) as f64 / 60_000.0;
    let step = nice_step(max_min.max(1.0));
    let top_val = (max_min / step).ceil().max(1.0) * step;
    let y_of = |min: f64| plot.bottom() - (min / top_val) as f32 * plot.height();
    // Izgara.
    let avg_min = s.totals.1 as f64 / 60_000.0 / s.elapsed.max(1) as f64;
    let avg_y = y_of(avg_min);
    let mut v = step;
    while v <= top_val + 0.01 {
        let y = y_of(v);
        ui.painter().line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, ds::veil(9)));
        if (y - avg_y).abs() > 14.0 {
            kit::text(ui, pos2(plot.right() + ds::S2, y), Align2::LEFT_CENTER, &axis_label(v), ds::tiny(), ds::text3(), axis);
        }
        v += step;
    }
    ui.painter().line_segment([plot.left_bottom(), plot.right_bottom()], Stroke::new(1.0, ds::veil(22)));
    // Çubuklar.
    let slot = plot.width() / n as f32;
    let bw = (slot * 0.58).clamp(3.0, 44.0);
    let hover = ui.ctx().pointer_hover_pos().filter(|p| ui.rect_contains_pointer(plot.expand2(vec2(0.0, 24.0))) && plot.expand2(vec2(0.0, 24.0)).contains(*p));
    let mut tipped = None;
    let names = days();
    for i in 0..n {
        let d = s.p.start + Duration::days(i as i64);
        let ms = s.days.get(&d).copied().unwrap_or(0);
        let cx = plot.left() + (i as f32 + 0.5) * slot;
        let future = d > s.today;
        let hot = !future && hover.is_some_and(|p| (p.x - cx).abs() <= slot / 2.0);
        let k = fx.grow(0.05 + if n <= 7 { 0.05 } else { 0.012 } * i as f64, 0.55);
        let h = ((ms as f64 / 60_000.0 / top_val) as f32 * plot.height() * k).max(if ms > 0 { 3.0 } else { 0.0 });
        if ms == 0 && !future {
            ui.painter().circle_filled(pos2(cx, plot.bottom() - 3.0), 2.0, ds::veil(30));
        }
        if h > 0.0 {
            let col = if hot { ds::lift(ds::green(), 0.18) } else if d == s.today { ds::green() } else { ds::mix(ds::green(), ds::surface(), 0.12) };
            bar(ui, Rect::from_min_max(pos2(cx - bw / 2.0, plot.bottom() - h), pos2(cx + bw / 2.0, plot.bottom())), col);
        }
        if hot {
            tipped = Some((pos2(cx, plot.bottom() - h), day_label(d, s.today), if ms > 0 { fmt_long(ms) } else { t!("istatistik.dinleme_yok").into() }));
        }
        // Gün adı / numarası.
        let lab = if n <= 7 { names[d.weekday().num_days_from_monday() as usize].to_string() } else { d.day().to_string() };
        let show = n <= 7 || slot >= 20.0 || matches!(d.day(), 1 | 5 | 10 | 15 | 20 | 25) || i == n - 1;
        if show {
            let (font, col) = if d == s.today { (bold(12.0), ds::text()) } else { (ds::tiny(), if future { ds::text3() } else { ds::text2() }) };
            kit::text(ui, pos2(cx, plot.bottom() + 14.0), Align2::CENTER_CENTER, &lab, font, col, slot.max(24.0));
        }
    }
    // Ortalama: kesik yeşil çizgi.
    if avg_min > 0.0 {
        let k = fx.grow(0.5, 0.4);
        let x1 = plot.left() + (plot.width()) * k;
        ui.painter().extend(egui::Shape::dashed_line(&[pos2(plot.left(), avg_y), pos2(x1, avg_y)], Stroke::new(1.5, kit::with_alpha(ds::green(), (220.0 * k) as u8)), 5.0, 4.0));
        kit::text(ui, pos2(plot.right() + ds::S2, avg_y), Align2::LEFT_CENTER, t!("istatistik.ort"), bold(12.0), kit::with_alpha(ds::green(), (255.0 * k) as u8), axis);
    }
    if let Some((p, h, v)) = tipped {
        tip(ui, p, &h, &v);
    }
}

/// Yılın takvimindeki hafta sütunu sayısı (53 ya da 54).
fn year_cols(y: i32) -> usize {
    ((ymd(y, 12, 31) - monday(ymd(y, 1, 1))).num_days() / 7 + 1) as usize
}

/// Takvim hücresi boyu ve aralığı: `cols` sütun kartın iç genişliğini tam doldurur (sağ
/// kenar başlıkla aynı hizada); çok geniş ekranda hücre büyümeyi bırakır.
fn heat_cell(avail: f32, cols: usize) -> (f32, f32) {
    let gap = if avail > 1000.0 { 4.0 } else { 3.0 };
    let n = cols.max(1) as f32;
    let cell = ((avail - LABW - (n - 1.0) * gap) / n).clamp(5.0, 22.0);
    (cell, gap)
}

fn heat_h(cell: f32, gap: f32) -> f32 {
    18.0 + 7.0 * cell + 6.0 * gap
}

fn heat_color(ms: u64, q90: u64) -> Color32 {
    if ms == 0 {
        return ds::well();
    }
    let q = ms as f64 / q90.max(1) as f64;
    let t = if q < 0.25 { 0.3 } else if q < 0.5 { 0.52 } else if q < 0.85 { 0.76 } else { 1.0 };
    ds::mix(ds::well(), ds::green(), t)
}

/// Takvim: haftalar sütun, günler satır (Pzt üstte). `origin` ay adları satırının sol üstü.
/// Tıklanan gün döner.
#[allow(clippy::too_many_arguments)]
fn heatmap(ui: &egui::Ui, origin: Pos2, cell: f32, gap: f32, from: NaiveDate, to: NaiveDate, s: &Snap, fx: &Fx, salt: i32) -> Option<NaiveDate> {
    let x0 = origin.x + LABW;
    let y0 = origin.y + 18.0;
    let m0 = monday(from);
    let cols = ((to - Duration::days(1) - m0).num_days() / 7 + 1).max(1) as usize;
    let pitch = cell + gap;
    let grid = Rect::from_min_size(pos2(x0, y0), vec2(cols as f32 * pitch - gap, 7.0 * pitch - gap));
    let names = days();
    for row in [0, 2, 4] {
        kit::text(ui, pos2(origin.x, y0 + row as f32 * pitch + cell / 2.0), Align2::LEFT_CENTER, names[row], ds::tiny(), ds::text3(), LABW);
    }
    let short = months_short();
    let mut last_x = f32::NEG_INFINITY;
    let (mut y, mut m) = (from.year(), from.month());
    loop {
        let d1 = ymd(y, m, 1).max(from);
        if d1 >= to {
            break;
        }
        let x = x0 + ((d1 - m0).num_days() / 7) as f32 * pitch;
        if x - last_x >= 30.0 && x + 20.0 <= grid.right() + 4.0 {
            kit::text(ui, pos2(x, origin.y + 7.0), Align2::LEFT_CENTER, short[m as usize - 1], ds::tiny(), ds::text3(), 40.0);
            last_x = x;
        }
        (y, m) = add_months(y, m, 1);
    }
    let resp = ui.interact(grid, ui.scope_id().with(("ist-takvim", salt)), Sense::click());
    kit::label(&resp, egui::Role::Button, &t!("istatistik.takvim_adi", yil = from.year()));
    let hovered = resp.hover_pos().and_then(|p| {
        let c = ((p.x - x0) / pitch).floor() as i64;
        let r = ((p.y - y0) / pitch).floor() as i64;
        let d = m0 + Duration::days(c * 7 + r);
        ((0..7).contains(&r) && c >= 0 && d >= from && d < to && d <= s.today).then_some(d)
    });
    if hovered.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let rad = (cell * 0.22).clamp(1.5, 4.0);
    let mut d = from;
    while d < to {
        let idx = (d - m0).num_days();
        let (c, row) = (idx / 7, idx % 7);
        let cr = Rect::from_min_size(pos2(x0 + c as f32 * pitch, y0 + row as f32 * pitch), Vec2::splat(cell));
        let k = fx.grow(0.05 + c as f64 * 0.006, 0.35);
        // Gelecek ve ilk dinlemeden önceki günler: yalnız silik iz.
        if d > s.today || s.first.is_some_and(|f| d < f) {
            ui.painter().rect_filled(cr, rad, ds::veil((5.0 * k) as u8));
        } else {
            let ms = s.days.get(&d).copied().unwrap_or(0);
            ui.painter().rect_filled(cr, rad, heat_color(ms, s.q90).gamma_multiply(k));
            if d == s.today {
                ui.painter().rect_stroke(cr.expand(1.0), rad + 1.0, Stroke::new(1.0, ds::text2()), egui::StrokeKind::Inside);
            }
            if hovered == Some(d) {
                ui.painter().rect_stroke(cr.expand(1.5), rad + 1.5, Stroke::new(1.5, ds::text()), egui::StrokeKind::Inside);
                tip(ui, cr.center_top(), &day_label(d, s.today), &if ms > 0 { fmt_long(ms) } else { t!("istatistik.dinleme_yok").into() });
            }
        }
        d += Duration::days(1);
    }
    if resp.clicked() { hovered } else { None }
}

/// "Az ▢▢▢▢▢ Çok" (sağ kenarı `right_center`'a yaslı).
fn heat_legend(ui: &egui::Ui, right_center: Pos2, q90: u64) {
    let c = 10.0;
    let mut x = right_center.x - kit::text(ui, right_center, Align2::RIGHT_CENTER, t!("istatistik.cok"), ds::tiny(), ds::text3(), 60.0) - ds::S2;
    for ms in [q90 * 2, q90 * 7 / 10, q90 * 4 / 10, q90 / 10 + 1, 0].iter() {
        let r = Rect::from_min_size(pos2(x - c, right_center.y - c / 2.0), Vec2::splat(c));
        ui.painter().rect_filled(r, 2.5, heat_color(*ms, q90));
        x -= c + 3.0;
    }
    kit::text(ui, pos2(x - 3.0, right_center.y), Align2::RIGHT_CENTER, t!("istatistik.az"), ds::tiny(), ds::text3(), 60.0);
}

fn calendar_year(ui: &egui::Ui, r: Rect, s: &Snap, cell: f32, gap: f32, fx: &Fx) -> Option<NaiveDate> {
    let acc = count!(s.active as u64, "istatistik.aktif_gun_tek", "istatistik.aktif_gun");
    let ct = card_title(ui, r, t!("istatistik.dinleme_takvimi"), Some(&acc));
    let out = heatmap(ui, pos2(r.left() + PAD, ct), cell, gap, s.p.start, s.p.end, s, fx, s.p.start.year());
    heat_legend(ui, pos2(r.right() - PAD, r.bottom() - PAD - 7.0), s.q90);
    out
}

/// Tümü: yıl yıl takvim (yenisi üstte). Yıl adına tıklanınca `Ok(yıl)`, güne tıklanınca
/// `Err(gün)`.
fn calendar_all(ui: &egui::Ui, r: Rect, s: &Snap, cell: f32, gap: f32, fx: &Fx) -> Option<Result<i32, NaiveDate>> {
    let acc = count!(s.active as u64, "istatistik.aktif_gun_tek", "istatistik.aktif_gun");
    let ct = card_title(ui, r, t!("istatistik.dinleme_takvimi"), Some(&acc));
    let x = r.left() + PAD;
    let mut y = ct;
    let mut out = None;
    for (yr, ms) in s.years.iter().rev() {
        let head = Rect::from_min_size(pos2(x, y), vec2(r.width() - 2.0 * PAD, 20.0));
        let name = yr.to_string();
        let gw = kit::galley(ui, &name, ds::title_bold(), ds::text(), 100.0).size().x;
        let resp = kit::click(ui, Rect::from_min_size(head.min, vec2(gw + 120.0, 20.0)), ("ist-yil", *yr), &name);
        let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
        kit::text(ui, head.left_center(), Align2::LEFT_CENTER, &name, ds::title_bold(), ds::mix(ds::text(), ds::green(), hv), 100.0);
        kit::text(ui, pos2(head.left() + gw + ds::S3, head.center().y), Align2::LEFT_CENTER, &fmt_dur(*ms), ds::small(), ds::text2(), 120.0);
        if resp.clicked() {
            out = Some(Ok(*yr));
        }
        if let Some(d) = heatmap(ui, pos2(x, y + 26.0), cell, gap, ymd(*yr, 1, 1), ymd(*yr + 1, 1, 1), s, fx, *yr) {
            out = Some(Err(d));
        }
        y += 26.0 + heat_h(cell, gap) + ds::S6;
    }
    heat_legend(ui, pos2(r.right() - PAD, r.bottom() - PAD - 7.0), s.q90);
    out
}

/// Dönem çubukları (yılın ayları, bütün yıllar): her çubuk tıklanınca o döneme iner. Tıklanan
/// çubuğun sırası döner.
#[allow(clippy::too_many_arguments)]
fn period_bars(ui: &egui::Ui, r: Rect, title: &str, acc: Option<&str>, items: &[(String, String, u64, bool)], current: Option<usize>, fx: &Fx, salt: &str) -> Option<usize> {
    let ct = card_title(ui, r, title, acc);
    let plot = Rect::from_min_max(pos2(r.left() + PAD, ct + 20.0), pos2(r.right() - PAD, r.bottom() - PAD - 26.0));
    let n = items.len().max(1);
    let slot = plot.width() / n as f32;
    let bw = (slot * 0.5).clamp(6.0, 44.0);
    let max = items.iter().map(|i| i.2).max().unwrap_or(1).max(1) as f32;
    ui.painter().line_segment([plot.left_bottom(), plot.right_bottom()], Stroke::new(1.0, ds::veil(22)));
    let mut out = None;
    for (i, (label, name, ms, enabled)) in items.iter().enumerate() {
        let cx = plot.left() + (i as f32 + 0.5) * slot;
        let col_r = Rect::from_min_max(pos2(cx - slot / 2.0 + 2.0, ct), pos2(cx + slot / 2.0 - 2.0, r.bottom() - PAD));
        let hv = if *enabled {
            let resp = kit::click(ui, col_r, (salt, i), name);
            if resp.clicked() {
                out = Some(i);
            }
            ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST)
        } else {
            0.0
        };
        if hv > 0.0 {
            ui.painter().rect_filled(col_r, ds::r_s(), ds::veil((10.0 * hv) as u8));
        }
        let k = fx.grow(0.1 + 0.03 * i as f64, 0.6);
        let h = (*ms as f32 / max * plot.height() * k).max(if *ms > 0 { 3.0 } else { 0.0 });
        let cur = current == Some(i);
        if h > 0.0 {
            let col = if cur || hv > 0.5 { ds::green() } else { ds::mix(ds::green(), ds::surface(), 0.35) };
            bar(ui, Rect::from_min_max(pos2(cx - bw / 2.0, plot.bottom() - h), pos2(cx + bw / 2.0, plot.bottom())), col);
            if slot >= 34.0 {
                kit::text(ui, pos2(cx, plot.bottom() - h - 9.0), Align2::CENTER_CENTER, &fmt_short(*ms), ds::tiny(), kit::with_alpha(ds::text2(), (255.0 * k) as u8), slot);
            }
        }
        let (font, col) = if cur { (bold(12.5), ds::text()) } else { (ds::tiny(), if *enabled { ds::text2() } else { ds::text3() }) };
        kit::text(ui, pos2(cx, plot.bottom() + 15.0), Align2::CENTER_CENTER, label, font, col, slot);
    }
    out
}

/// Yılın ayları; tıklanan ayın sırası (0 = Ocak) döner.
fn months_card(ui: &egui::Ui, r: Rect, s: &Snap, fx: &Fx) -> Option<u32> {
    let y = s.p.start.year();
    let mut sums = [0u64; 12];
    for (d, ms) in &s.days {
        sums[d.month0() as usize] += ms;
    }
    let (long, short) = (months(), months_short());
    let items: Vec<(String, String, u64, bool)> = (0..12).map(|m| (short[m].to_string(), format!("{} {}", long[m], y), sums[m], ymd(y, m as u32 + 1, 1) <= s.today)).collect();
    let peak = sums.iter().enumerate().max_by_key(|(_, v)| **v).filter(|(_, v)| **v > 0).map(|(m, _)| t!("istatistik.en_yogun_ay", ay = long[m]));
    let cur = (y == s.today.year()).then_some(s.today.month0() as usize);
    period_bars(ui, r, t!("istatistik.aylar"), peak.as_deref(), &items, cur, fx, "ist-ay").map(|i| i as u32)
}

/// Bütün yıllar; tıklanan yıl döner.
fn years_card(ui: &egui::Ui, r: Rect, s: &Snap, fx: &Fx) -> Option<i32> {
    let items: Vec<(String, String, u64, bool)> = s.years.iter().map(|(y, ms)| (y.to_string(), y.to_string(), *ms, true)).collect();
    let cur = s.years.iter().position(|(y, _)| *y == s.today.year());
    let avg = s.years.iter().map(|y| y.1).sum::<u64>() / s.years.len().max(1) as u64;
    let acc = t!("istatistik.yilda_ortalama", sure = fmt_dur(avg));
    period_bars(ui, r, t!("istatistik.yillar"), Some(&acc), &items, cur, fx, "ist-yil-cubuk").map(|i| s.years[i].0)
}

// ---------- seriler ----------

fn streak_card(ui: &egui::Ui, r: Rect, s: &Snap) {
    let ct = card_title(ui, r, t!("istatistik.seriler"), None);
    let x = r.left() + PAD;
    let right = r.right() - PAD;
    let base = ct + 34.0;
    // Geniş kartta (dar ekranda tek başına) iki küçük sayı sağ yarıda, büyük sayıyla aynı hizada.
    let wide = r.width() >= 520.0;
    let left_w = if wide { (right - x) / 2.0 - ds::S4 } else { right - x };
    icons::paint_at(ui.painter(), pos2(x + 13.0, base - 13.0), 28.0, Icon::Fire, if s.streak_now > 0 { ds::warn() } else { ds::text3() });
    let unit = if s.streak_now == 1 { t!("istatistik.birim_gun_tek") } else { t!("istatistik.birim_gun") };
    rich(ui, x + 36.0, base, &[(grouped(s.streak_now as u64), bold(36.0), ds::text()), (format!(" {unit}"), bold(17.0), ds::text2())]);
    let cap = if s.streak_record > s.streak_now {
        count!(s.streak_record as u64, "istatistik.seri_rekor_tek", "istatistik.seri_rekor")
    } else {
        t!("istatistik.seri_rekor_bu").to_string()
    };
    kit::text(ui, pos2(x, base + 20.0), Align2::LEFT_CENTER, &cap, ds::small(), ds::text2(), left_w);
    let minis = [
        (count!(s.streak_best as u64, "istatistik.gun_sayisi_tek", "istatistik.gun_sayisi"), t!("istatistik.en_uzun")),
        (format!("{} / {}", s.active, s.elapsed), t!("istatistik.aktif_gunler")),
    ];
    let (x0, vy, half) = if wide {
        (x + (right - x) / 2.0, base, (right - x) / 4.0)
    } else {
        // Ayırıcı büyük sayının ve altyazısının altında (kartın altından değil: kısa kartta
        // büyük sayının üstüne çıkıyordu).
        let div = base + 40.0;
        ui.painter().line_segment([pos2(x, div), pos2(right, div)], Stroke::new(1.0, ds::veil(12)));
        (x, div + 30.0, (right - x) / 2.0)
    };
    for (i, (v, l)) in minis.iter().enumerate() {
        let mx = x0 + i as f32 * half;
        rich(ui, mx, vy, &[(v.clone(), bold(20.0), ds::text())]);
        kit::text(ui, pos2(mx, vy + if wide { 20.0 } else { 14.0 }), Align2::LEFT_CENTER, l, if wide { ds::small() } else { ds::tiny() }, ds::text2(), half - ds::S2);
    }
}

/// Bütün sıralama önbelleğinin anahtarı: (tür, dinlemeye göre, arama, sayı, kapsam, başlangıç, bitiş, içe aktarma).
type RankKey = (u8, bool, String, usize, String, i64, i64, u64);
/// Bütün dinlemeler önbelleğinin anahtarı: (atlananlar, uzun önce, arama, sayı, kapsam, başlangıç, bitiş, içe aktarma).
type PlaysKey = (bool, bool, String, usize, String, i64, i64, u64);

/// Arama kutusu (simge, ipucu, Esc ile temizlenir).
fn search_input(ui: &mut egui::Ui, rect: Rect, id: &str, text: &mut String, hint: &str) -> egui::Response {
    ui.painter().rect_filled(rect, ds::r_s(), ds::item());
    icons::paint_at(ui.painter(), pos2(rect.left() + 18.0, rect.center().y), 16.0, Icon::Search, ds::text2());
    let edit = egui::TextEdit::singleline(text).frame(egui::Frame::NONE).font(ds::body()).align(egui::Align2::LEFT_CENTER).hint_text(egui::RichText::new(hint).color(ds::text2()));
    let r = kit::put(ui, id, Rect::from_min_max(pos2(rect.left() + 34.0, rect.top()), pos2(rect.right() - 8.0, rect.bottom())), edit);
    kit::label(&r, egui::Role::TextInput, hint);
    if r.has_focus() {
        ui.painter().rect_stroke(rect, ds::r_s(), Stroke::new(1.0, ds::text3()), egui::StrokeKind::Inside);
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            text.clear();
            r.surrender_focus();
        }
    }
    r
}

/// Listenin altında "Tümünü göster / Daha az göster". Tıklandıysa true.
fn list_toggle(ui: &egui::Ui, r: Rect, id: &str, open: bool, n: usize) -> bool {
    let label = if open { t!("istatistik.daha_az").to_string() } else { t!("istatistik.tumunu_goster", n = n.min(LIST_MAX)) };
    let (_, resp) = button::pill(ui, pos2(r.center().x, r.bottom() - PAD + 4.0), Align2::CENTER_BOTTOM, id, &label, Some(if open { Icon::ChevronUp } else { Icon::ChevronDown }));
    resp.clicked()
}

/// "Alışkanlıkların": parça başına dinleme, atlananlar, oturumlar, en uzun oturum, gece ve
/// hafta sonu payı. Geniş kartta 3 × 2, dar kartta 2 × 3.
fn habits_card(ui: &egui::Ui, r: Rect, s: &Snap) {
    let ct = card_title_sub(ui, r, t!("istatistik.aliskanliklar"), Some(t!("istatistik.aliskanliklar_alt")));
    let hb = &s.habits;
    let pct = |a: u64, b: u64| if b == 0 { 0.0 } else { a as f32 / b as f32 * 100.0 };
    let total_h: u64 = s.hours.iter().sum();
    let night: u64 = s.hours[0..6].iter().sum();
    let total_w: u64 = s.weekdays.iter().sum();
    let weekend = s.weekdays[5] + s.weekdays[6];
    let avg = if s.totals.0 > 0 { s.totals.1 / s.totals.0 as u64 } else { 0 };
    let longest_day = (hb.longest.1 > 0).then(|| date_of(hb.longest.0)).map(|d| day_label(d, s.today)).unwrap_or_default();
    let avg_session = if hb.sessions > 0 { hb.session_ms / hb.sessions as u64 } else { 0 };
    let metrics: [(String, String); 6] = [
        (fmt_track_len(avg), t!("istatistik.parca_basina").to_string()),
        (t!("istatistik.yuzde", n = pct(hb.skipped as u64, hb.attempts as u64).round()).to_string(), count!(hb.skipped as u64, "istatistik.atlanan_tek", "istatistik.atlanan")),
        (grouped(hb.sessions as u64), t!("istatistik.oturum_ort", sure = fmt_short(avg_session))),
        (fmt_short(hb.longest.1), if longest_day.is_empty() { t!("istatistik.en_uzun_oturum").to_string() } else { t!("istatistik.en_uzun_oturum_gun", gun = longest_day) }),
        (t!("istatistik.yuzde", n = pct(night, total_h).round()).to_string(), t!("istatistik.gece_payi").to_string()),
        (t!("istatistik.yuzde", n = pct(weekend, total_w).round()).to_string(), t!("istatistik.hafta_sonu_payi").to_string()),
    ];
    let cols = if r.width() >= 520.0 { 3 } else { 2 };
    let x0 = r.left() + PAD;
    let cw = (r.width() - 2.0 * PAD) / cols as f32;
    let rows = metrics.len().div_ceil(cols);
    let rh = ((r.bottom() - PAD - ct - ds::S2) / rows as f32).min(110.0);
    for (i, (v, l)) in metrics.iter().enumerate() {
        let (c, row) = (i % cols, i / cols);
        let x = x0 + c as f32 * cw;
        let y = ct + ds::S3 + row as f32 * rh;
        rich(ui, x, y + 26.0, &[(v.clone(), bold(26.0), ds::text())]);
        kit::text_wrapped(ui, pos2(x, y + 34.0), l, ds::small(), ds::text2(), cw - ds::S4, 2);
    }
}

/// "Çeşitlilik": farklı parça/sanatçı/albüm, en çok dinlenen sanatçının ve ilk beşin payı, yeni
/// parça oranı (çubuklarla) ve tekrar şampiyonu.
fn variety_card(ui: &egui::Ui, r: Rect, s: &Snap, fx: &Fx) {
    let ct = card_title_sub(ui, r, t!("istatistik.cesitlilik"), Some(t!("istatistik.cesitlilik_alt")));
    let x = r.left() + PAD;
    let right = r.right() - PAD;
    let w = right - x;
    // Üç sayı yan yana.
    let nums = [(s.totals.2, t!("istatistik.parca_sayisi")), (s.totals.3, t!("istatistik.sanatci_sayisi")), (s.habits.albums, t!("istatistik.album_sayisi"))];
    let y = ct + ds::S3;
    for (i, (n, l)) in nums.iter().enumerate() {
        let cx = x + i as f32 * w / 3.0;
        rich(ui, cx, y + 24.0, &[(grouped(*n as u64), bold(24.0), ds::text())]);
        kit::text(ui, pos2(cx, y + 34.0), Align2::LEFT_TOP, l, ds::small(), ds::text2(), w / 3.0 - ds::S2);
    }
    let total = s.totals.1.max(1) as f32;
    let top1 = s.artists.first().map_or(0.0, |a| a.ms as f32 / total);
    let top5 = s.artists.iter().take(5).map(|a| a.ms).sum::<u64>() as f32 / total;
    let fresh = if s.totals.2 > 0 { s.new_tracks as f32 / s.totals.2 as f32 } else { 0.0 };
    let top_name = s.artists.first().map(|a| a.name.clone()).unwrap_or_default();
    let bars = [
        (t!("istatistik.en_cok_sanatci_payi", ad = top_name), top1.min(1.0)),
        (t!("istatistik.ilk_bes_payi").to_string(), top5.min(1.0)),
        (t!("istatistik.yeni_parca_orani").to_string(), fresh.min(1.0)),
    ];
    let k = fx.grow(0.2, 0.7);
    let mut y = y + 72.0;
    for (label, f) in bars {
        let pct = t!("istatistik.yuzde", n = (f * 100.0).round());
        let pw = kit::galley(ui, &pct, bold(13.0), ds::text(), 80.0).size().x;
        kit::text(ui, pos2(x, y), Align2::LEFT_CENTER, &label, ds::small(), ds::text2(), w - pw - ds::S3);
        kit::text(ui, pos2(right, y), Align2::RIGHT_CENTER, &pct, bold(13.0), ds::text(), 80.0);
        let bar = Rect::from_min_size(pos2(x, y + 12.0), vec2(w, 6.0));
        ui.painter().rect_filled(bar, 3.0, ds::veil(10));
        ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(w * f * k, 6.0)), 3.0, ds::green());
        y += 40.0;
    }
    // Tekrar şampiyonu.
    if let Some((title, artist, n, day)) = &s.habits.repeat
        && y + 30.0 < r.bottom()
    {
        let d = NaiveDate::parse_from_str(day, "%Y-%m-%d").map(|d| day_label(d, s.today)).unwrap_or_default();
        icons::paint_at(ui.painter(), pos2(x + 9.0, y + 10.0), 18.0, Icon::Repeat, ds::green());
        let head = t!("istatistik.tekrar_sampiyonu", n = n.to_string(), gun = d);
        kit::text(ui, pos2(x + 26.0, y + 2.0), Align2::LEFT_TOP, &head, ds::small(), ds::text2(), w - 26.0);
        let artist = artist.split(", ").next().unwrap_or(artist);
        kit::text(ui, pos2(x + 26.0, y + 20.0), Align2::LEFT_TOP, &format!("{title} · {artist}"), ds::title_bold(), ds::text(), w - 26.0);
    }
}

/// "Haftalık ritim": 7 gün × 24 saat; her hücre o gün o saatte dinlenen süre (en yoğun hücreye
/// göre ölçekli). Üzerine gelince gün, saat ve süre.
fn rhythm_card(ui: &egui::Ui, r: Rect, s: &Snap, cell: f32, fx: &Fx) {
    let hb = &s.habits;
    let cols = if r.width() - 2.0 * PAD < 600.0 { 12 } else { 24 };
    let per = 24 / cols;
    let grid: Vec<Vec<u64>> = hb.rhythm.iter().map(|row| (0..cols).map(|c| row[c * per..(c + 1) * per].iter().sum()).collect()).collect();
    let mut best = (0usize, 0usize, 0u64);
    for (d, row) in hb.rhythm.iter().enumerate() {
        for (h, ms) in row.iter().enumerate() {
            if *ms > best.2 {
                best = (d, h, *ms);
            }
        }
    }
    let acc = (best.2 > 0).then(|| t!("istatistik.ritim_zirve", gun = days_long()[best.0], saat = format!("{:02}:00", best.1)));
    let ct = card_title_sub(ui, r, t!("istatistik.haftalik_ritim"), acc.as_deref());
    let gap = 3.0;
    // Izgara kartta ortalı (geniş kartta hücreler en fazla 26 px; boşluk iki yana dağılır).
    let grid_w = 36.0 + cols as f32 * (cell + gap) - gap;
    let x0 = r.left() + PAD + ((r.width() - 2.0 * PAD - grid_w) / 2.0).max(0.0) + 36.0;
    let y0 = ct + ds::S4;
    let max = grid.iter().flatten().copied().max().unwrap_or(1).max(1) as f32;
    let k = fx.grow(0.1, 0.6);
    let hover = ui.input(|i| i.pointer.hover_pos());
    let mut tip_at = None;
    for (d, row) in grid.iter().enumerate() {
        let y = y0 + d as f32 * (cell + gap);
        kit::text(ui, pos2(x0 - 36.0, y + cell / 2.0), Align2::LEFT_CENTER, days()[d], ds::tiny(), ds::text3(), 34.0);
        for (h, ms) in row.iter().enumerate() {
            let c = Rect::from_min_size(pos2(x0 + h as f32 * (cell + gap), y), Vec2::splat(cell));
            let f = (*ms as f32 / max).sqrt() * k;
            let col = if *ms == 0 { ds::veil(7) } else { ds::mix(ds::mix(ds::item(), ds::green(), 0.25), ds::green(), f) };
            ui.painter().rect_filled(c, (cell * 0.22).min(4.0), col);
            if *ms > 0 && hover.is_some_and(|p| c.contains(p)) {
                ui.painter().rect_stroke(c, (cell * 0.22).min(4.0), Stroke::new(1.5, ds::text()), egui::StrokeKind::Outside);
                tip_at = Some((c.center_top(), d, h * per, *ms));
            }
        }
    }
    let ly = y0 + 7.0 * (cell + gap) + 8.0;
    for h in [0usize, 6, 12, 18] {
        let x = x0 + (h / per) as f32 * (cell + gap);
        kit::text(ui, pos2(x, ly), Align2::LEFT_TOP, &format!("{h:02}"), ds::tiny(), ds::text3(), 30.0);
    }
    if let Some((at, d, h, ms)) = tip_at {
        let head = if per == 1 { format!("{} {:02}:00", days_long()[d], h) } else { format!("{} {:02}:00–{:02}:00", days_long()[d], h, h + per) };
        tip(ui, at, &head, &fmt_dur(ms));
    }
}

/// Parça başına süre: "3:12" gibi dakika:saniye.
fn fmt_track_len(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

fn artist_layout(inner: f32, len: usize) -> (usize, f32) {
    let n = ((inner / 136.0).floor() as usize).clamp(3, 6).min(len.max(1));
    let n_cols = ((inner / 136.0).floor() as usize).clamp(3, 6);
    let d = ((inner - (n_cols as f32 - 1.0) * 24.0) / n_cols as f32).clamp(64.0, 132.0);
    (n, d)
}

// ---------- ne zaman, nereden ----------

/// "En çok sabah" (en yoğun saatin günün hangi bölümünde olduğu).
fn part_of_day(h: usize) -> &'static str {
    match h {
        5..=11 => t!("istatistik.en_cok_sabah"),
        12..=16 => t!("istatistik.en_cok_ogleden_sonra"),
        17..=21 => t!("istatistik.en_cok_aksam"),
        _ => t!("istatistik.en_cok_gece"),
    }
}

/// "En çok cuma" (haftanın en yoğun günü; 0 = pazartesi).
fn busiest_weekday(i: usize) -> &'static str {
    match i {
        0 => t!("istatistik.en_cok_gun_1"),
        1 => t!("istatistik.en_cok_gun_2"),
        2 => t!("istatistik.en_cok_gun_3"),
        3 => t!("istatistik.en_cok_gun_4"),
        4 => t!("istatistik.en_cok_gun_5"),
        5 => t!("istatistik.en_cok_gun_6"),
        _ => t!("istatistik.en_cok_gun_7"),
    }
}

/// 24 saatlik kadran: her saat bir dilim; uzunluğu o saatte dinlenen süre.
fn clock_card(ui: &egui::Ui, r: Rect, hours: &[u64; 24], fx: &Fx) {
    let max = hours.iter().copied().max().unwrap_or(0);
    let peak = hours.iter().enumerate().max_by_key(|(_, v)| **v).map(|(i, _)| i).unwrap_or(0);
    let acc = (max > 0).then(|| part_of_day(peak));
    let ct = card_title_sub(ui, r, t!("istatistik.gunun_saatleri"), acc);
    let area = Rect::from_min_max(pos2(r.left() + PAD, ct), pos2(r.right() - PAD, r.bottom() - PAD));
    let c = area.center();
    let r1 = (area.width().min(area.height()) / 2.0 - 16.0).max(30.0);
    let r0 = r1 * 0.4;
    let tau = std::f32::consts::TAU;
    let a_of = |h: f32| h / 24.0 * tau - std::f32::consts::FRAC_PI_2;
    let hover = ui.ctx().pointer_hover_pos().filter(|_| ui.rect_contains_pointer(area)).and_then(|p| {
        let v = p - c;
        let dist = v.length();
        if dist < r0 - 4.0 || dist > r1 + 6.0 {
            return None;
        }
        let a = (v.y.atan2(v.x) + std::f32::consts::FRAC_PI_2).rem_euclid(tau);
        Some(((a / tau * 24.0).floor() as usize).min(23))
    });
    let wedge = |h: usize, len: f32, col: Color32| {
        let gapa = 0.035;
        let (a0, a1) = (a_of(h as f32) + gapa, a_of(h as f32 + 1.0) - gapa);
        let mut pts = Vec::with_capacity(16);
        for k in 0..=6 {
            let a = a0 + (a1 - a0) * k as f32 / 6.0;
            pts.push(c + vec2(a.cos(), a.sin()) * r0);
        }
        for k in (0..=6).rev() {
            let a = a0 + (a1 - a0) * k as f32 / 6.0;
            pts.push(c + vec2(a.cos(), a.sin()) * len);
        }
        ui.painter().add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
    };
    for h in 0..24 {
        wedge(h, r1, ds::veil(7));
    }
    for (h, v) in hours.iter().enumerate() {
        if *v == 0 {
            continue;
        }
        let f = *v as f32 / max.max(1) as f32;
        let k = fx.grow(0.1 + 0.02 * h as f64, 0.6);
        let len = r0 + (r1 - r0) * f * k;
        let col = if hover == Some(h) { ds::lift(ds::green(), 0.18) } else if h == peak { ds::green() } else { ds::mix(ds::surface(), ds::green(), 0.3 + 0.5 * f) };
        wedge(h, len.max(r0 + 2.0), col);
    }
    for (h, label) in [(0.0, "00"), (6.0, "06"), (12.0, "12"), (18.0, "18")] {
        let a = a_of(h);
        kit::text(ui, c + vec2(a.cos(), a.sin()) * (r1 + 10.0), Align2::CENTER_CENTER, label, ds::tiny(), ds::text3(), 30.0);
    }
    let shown = hover.unwrap_or(peak);
    if max > 0 {
        kit::text(ui, c - vec2(0.0, 6.0), Align2::CENTER_CENTER, &format!("{shown:02}:00"), bold(17.0), ds::text(), r0 * 2.0);
        kit::text(ui, c + vec2(0.0, 13.0), Align2::CENTER_CENTER, &if hover.is_some() { fmt_short(hours[shown]) } else { t!("istatistik.zirve").into() }, ds::tiny(), ds::text3(), r0 * 2.0);
    }
    if let Some(h) = hover {
        let a = a_of(h as f32 + 0.5);
        tip(ui, c + vec2(a.cos(), a.sin()) * r1 * 0.75, &format!("{h:02}:00 – {:02}:00", (h + 1) % 24), &fmt_long(hours[h]));
    }
}

/// Haftanın günleri: dikey çubuklar, en yoğun gün yeşil.
fn weekday_card(ui: &egui::Ui, r: Rect, days: &[u64; 7], fx: &Fx) {
    let max = days.iter().copied().max().unwrap_or(0);
    let peak = days.iter().enumerate().max_by_key(|(_, v)| **v).map(|(i, _)| i).unwrap_or(0);
    let acc = (max > 0).then(|| busiest_weekday(peak));
    let ct = card_title_sub(ui, r, t!("istatistik.haftanin_gunleri"), acc);
    let (names, long) = (self::days(), days_long());
    let plot = Rect::from_min_max(pos2(r.left() + PAD, ct + 22.0), pos2(r.right() - PAD, r.bottom() - PAD - 24.0));
    let slot = plot.width() / 7.0;
    let bw = (slot * 0.56).clamp(8.0, 32.0);
    ui.painter().line_segment([plot.left_bottom(), plot.right_bottom()], Stroke::new(1.0, ds::veil(22)));
    let hover = ui.ctx().pointer_hover_pos().filter(|p| ui.rect_contains_pointer(plot.expand2(vec2(0.0, 24.0))) && plot.expand2(vec2(0.0, 24.0)).contains(*p));
    let mut tipped = None;
    for (i, v) in days.iter().enumerate() {
        let cx = plot.left() + (i as f32 + 0.5) * slot;
        let f = *v as f32 / max.max(1) as f32;
        let k = fx.grow(0.1 + 0.04 * i as f64, 0.6);
        let h = (f * plot.height() * k).max(if *v > 0 { 3.0 } else { 0.0 });
        let hot = hover.is_some_and(|p| (p.x - cx).abs() <= slot / 2.0);
        let col = if hot { ds::lift(ds::green(), 0.18) } else if i == peak { ds::green() } else { ds::mix(ds::green(), ds::surface(), 0.4) };
        if h > 0.0 {
            bar(ui, Rect::from_min_max(pos2(cx - bw / 2.0, plot.bottom() - h), pos2(cx + bw / 2.0, plot.bottom())), col);
        }
        if i == peak && max > 0 {
            kit::text(ui, pos2(cx, plot.bottom() - h - 10.0), Align2::CENTER_CENTER, &fmt_short(*v), ds::tiny(), kit::with_alpha(ds::text2(), (255.0 * k) as u8), slot + 20.0);
        }
        let (font, tc) = if i == peak && max > 0 { (bold(12.0), ds::text()) } else { (ds::tiny(), ds::text2()) };
        kit::text(ui, pos2(cx, plot.bottom() + 14.0), Align2::CENTER_CENTER, names[i], font, tc, slot);
        if hot {
            tipped = Some((pos2(cx, plot.bottom() - h), long[i], fmt_long(*v)));
        }
    }
    if let Some((p, h, v)) = tipped {
        tip(ui, p, h, &v);
    }
}

/// Servis payı: halka ve açıklama.
fn sources_card(ui: &egui::Ui, r: Rect, sources: &[(String, u64)], fx: &Fx) {
    let name = |s: &str| if s == "soundcloud" { "SoundCloud" } else { "Spotify" };
    let acc = sources.first().map(|s| t!("istatistik.en_cok_servis", servis = name(&s.0)));
    let ct = card_title_sub(ui, r, t!("istatistik.servisler"), acc.as_deref());
    let total: u64 = sources.iter().map(|s| s.1).sum::<u64>().max(1);
    let color = |s: &str| if s == "soundcloud" { ds::soundcloud() } else { ds::spotify() };
    let legend_h = sources.len() as f32 * 26.0;
    // Geniş ve alçak kartta halka solda, açıklama sağda (dikey ortalı).
    let side = r.width() > r.height() * 1.8;
    let area = if side {
        Rect::from_min_max(pos2(r.left() + PAD, ct), pos2(r.left() + PAD + (r.bottom() - PAD - ct), r.bottom() - PAD))
    } else {
        Rect::from_min_max(pos2(r.left() + PAD, ct), pos2(r.right() - PAD, r.bottom() - PAD - legend_h - ds::S3))
    };
    let c = area.center();
    let th = 14.0;
    let rad = (area.width().min(area.height()) / 2.0 - th / 2.0 - 2.0).max(20.0);
    ui.painter().circle_stroke(c, rad, Stroke::new(th, ds::veil(8)));
    let k = fx.grow(0.15, 0.8);
    let gapa = if sources.len() > 1 { 0.05 } else { 0.0 };
    let mut a = -std::f32::consts::FRAC_PI_2;
    for (s, ms) in sources {
        let sweep = *ms as f32 / total as f32 * std::f32::consts::TAU * k;
        let span = (sweep - gapa).max(0.0);
        let n = ((span / 0.04) as usize).max(2);
        let pts: Vec<Pos2> = (0..=n)
            .map(|i| {
                let t = a + gapa / 2.0 + span * i as f32 / n as f32;
                c + vec2(t.cos(), t.sin()) * rad
            })
            .collect();
        if span > 0.0 {
            ui.painter().add(egui::Shape::line(pts, Stroke::new(th, color(s))));
        }
        a += sweep;
    }
    if let Some((s, ms)) = sources.first() {
        kit::text(ui, c - vec2(0.0, 7.0), Align2::CENTER_CENTER, &t!("istatistik.yuzde", n = (*ms as f32 / total as f32 * 100.0).round()), bold(22.0), ds::text(), rad * 2.0);
        kit::text(ui, c + vec2(0.0, 14.0), Align2::CENTER_CENTER, name(s), ds::tiny(), ds::text2(), rad * 2.0 - th);
    }
    let x = if side { area.right() + ds::S8 } else { r.left() + PAD };
    let right = if side { (x + 320.0).min(r.right() - PAD) } else { r.right() - PAD };
    let y0 = if side { c.y - legend_h / 2.0 } else { r.bottom() - PAD - legend_h };
    for (i, (s, ms)) in sources.iter().enumerate() {
        let y = y0 + 13.0 + i as f32 * 26.0;
        ui.painter().circle_filled(pos2(x + 5.0, y), 5.0, color(s));
        kit::text(ui, pos2(x + 18.0, y), Align2::LEFT_CENTER, name(s), ds::small(), ds::text(), (right - x) * 0.5);
        let pct = t!("istatistik.yuzde", n = (*ms as f32 / total as f32 * 100.0).round());
        kit::text(ui, pos2(right, y), Align2::RIGHT_CENTER, &pct, bold(13.0), ds::text(), 48.0);
        kit::text(ui, pos2(right - 48.0, y), Align2::RIGHT_CENTER, &fmt_short(*ms), ds::small(), ds::text2(), (right - x) * 0.35);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn streaks() {
        let dates = [d("2026-01-01"), d("2026-01-02"), d("2026-01-03"), d("2026-01-05"), d("2026-01-06")];
        assert_eq!(longest_streak(&dates), 3);
        assert_eq!(longest_streak(&[]), 0);
        assert_eq!(current_streak(&dates, d("2026-01-06")), 2);
        assert_eq!(current_streak(&dates, d("2026-01-07")), 2, "bugün henüz dinlenmediyse dünden sayılır");
        assert_eq!(current_streak(&dates, d("2026-01-09")), 0);
    }

    #[test]
    fn periods_step_back_through_calendar() {
        let today = d("2026-10-30"); // Cuma
        let w = period(Span::Week, 0, today, None);
        assert_eq!((w.start, w.end), (d("2026-10-26"), d("2026-11-02")));
        assert_eq!(period_label(Span::Week, period(Span::Week, -1, today, None), today), "19–25 Eki");
        assert_eq!(period_label(Span::Week, w, today), "26 Eki – 1 Kas");
        let m = period(Span::Month, -10, today, None);
        assert_eq!((m.start, m.end), (d("2025-12-01"), d("2026-01-01")));
        assert_eq!(period_label(Span::Month, m, today), "Aralık 2025");
        assert_eq!(period(Span::Month, -11, today, None).start, d("2025-11-01"));
        assert_eq!(period_label(Span::Year, period(Span::Year, -2, today, None), today), "2024");
        assert_eq!(range_label(d("2025-12-29"), d("2026-01-04"), today), "29 Ara 2025 – 4 Oca 2026");
        let all = period(Span::All, 0, today, Some(d("2024-11-26")));
        assert_eq!((all.start, all.end), (d("2024-11-26"), d("2026-10-31")));
        assert_eq!(relative_label(Sel { span: Span::Month, offset: -1, src: 0, artist: 0 }, m, today), "Geçen ay");
    }

    #[test]
    fn english_dates_follow_english_order() {
        crate::i18n::set_thread_lang(Some("en"));
        let today = d("2026-10-30");
        assert_eq!(range_label(d("2026-10-26"), d("2026-11-01"), today), "Oct 26 – Nov 1");
        assert_eq!(range_label(d("2026-10-19"), d("2026-10-25"), today), "Oct 19–25");
        assert_eq!(range_label(d("2025-12-29"), d("2026-01-04"), today), "Dec 29, 2025 – Jan 4, 2026");
        assert_eq!(day_label(d("2026-10-27"), today), "Tuesday, October 27");
        assert_eq!(axis_label(90.0), "1.5 hr");
        crate::i18n::set_thread_lang(None);
    }

    /// Spotify'ın "hesap verisi" paketi yalnız son 1 yıldır: kart bunu söyleyebilsin diye
    /// kapsanan aralık ve "kısa paket" durumu hesaplanır.
    #[test]
    fn short_account_package_is_flagged() {
        let db = Db::in_memory().unwrap();
        let today = d("2026-10-20");
        let now = ms_of(today) + 12 * 3_600_000;
        let row = |ts: &str| crate::history::HistoryRow { ts: ms_of(d(ts)), ms: 200_000, title: "A".into(), artist: "B".into(), album: String::new(), uri: String::new(), extended: false };
        db.import_history(&[row("2025-11-05"), row("2026-10-18")]).unwrap();
        let sel = Sel { span: Span::All, offset: 0, src: 0, artist: 0 };
        let s = load(&db, sel, today, now);
        assert_eq!(s.imported_span, Some((d("2025-11-05"), d("2026-10-18"))));
        assert!(s.imported_short, "bir yıllık hesap verisi: uyarı gösterilmeli");
        // Genişletilmiş geçmiş bir kez aktarıldıysa uyarı yok (eskisi de içeride).
        db.set(GENIS_KEY, "1").unwrap();
        assert!(!load(&db, sel, today, now).imported_short);
        // Bir yılı aşan geçmişte de uyarı yok.
        let db2 = Db::in_memory().unwrap();
        db2.import_history(&[row("2018-03-01"), row("2026-10-18")]).unwrap();
        assert!(!load(&db2, sel, today, now).imported_short);
    }

    #[test]
    fn snapshot_compares_with_previous_period_and_finds_discoveries() {
        let db = Db::in_memory().unwrap();
        let rows = crate::history::parse(
            r#"[{"ts":"2026-09-10T12:00:00Z","ms_played":600000,"master_metadata_track_name":"A","master_metadata_album_artist_name":"Eski","master_metadata_album_album_name":"X","spotify_track_uri":"spotify:track:a"},
                {"ts":"2026-10-05T12:00:00Z","ms_played":900000,"master_metadata_track_name":"A","master_metadata_album_artist_name":"Eski","master_metadata_album_album_name":"X","spotify_track_uri":"spotify:track:a"},
                {"ts":"2026-10-06T12:00:00Z","ms_played":300000,"master_metadata_track_name":"B","master_metadata_album_artist_name":"Yeni","master_metadata_album_album_name":"Y","spotify_track_uri":"spotify:track:b"},
                {"ts":"2026-10-07T12:00:00Z","ms_played":20000,"master_metadata_track_name":"C","master_metadata_album_artist_name":"Kısa","master_metadata_album_album_name":"Z","spotify_track_uri":"spotify:track:c"}]"#,
        );
        db.import_history(&rows).unwrap();
        let today = d("2026-10-20");
        let now = ms_of(today) + 12 * 3_600_000;
        // Geçen ay (Eylül): tam ay, önceki Ağustos boş.
        let s = load(&db, Sel { span: Span::Month, offset: -1, src: 0, artist: 0 }, today, now);
        assert_eq!(s.totals.1, 600_000);
        assert_eq!(s.prev, Some((0, 0)));
        assert_eq!(s.new_artists, 1);
        // Bu ay: 30 sn'den kısa sayılmaz; "Eski" önceden dinlendiği için keşif değil.
        let s = load(&db, Sel { span: Span::Month, offset: 0, src: 0, artist: 0 }, today, now);
        assert_eq!((s.totals.0, s.totals.1, s.totals.3), (2, 1_200_000, 2));
        assert_eq!(s.prev.map(|p| p.1), Some(600_000), "Eylül'ün ilk 20 günü");
        assert_eq!(s.new_artists, 1);
        assert_eq!(s.found.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Yeni"]);
        assert_eq!(s.active, 2);
        assert_eq!(s.elapsed, 20);
        assert_eq!(s.artists[0].name, "Eski");
        // SoundCloud süzgeci: hiç dinleme yok.
        let s = load(&db, Sel { span: Span::All, offset: 0, src: 2, artist: 0 }, today, now);
        assert!(s.first.is_none());
        assert_eq!(s.totals.0, 0);
        let s = load(&db, Sel { span: Span::All, offset: 0, src: 0, artist: 0 }, today, now);
        assert_eq!(s.years, vec![(2026, 1_800_000)]);
        assert_eq!(s.new_artists, 2);
    }
}
