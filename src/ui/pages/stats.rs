//! İstatistikler (stats.fm tarzı): Soundify'da dinlediklerin ve istersen Spotify'dan indirdiğin
//! bütün geçmiş, tek yerde.
//!
//! - Aralık (4 hafta, 6 ay, 1 yıl, bütün zamanlar) ve kaynak (hepsi, Soundify, Spotify geçmişi).
//! - Sayılar (sayarak yükselir): süre, dinleme, farklı parça/sanatçı, günlük ortalama, en uzun
//!   seri.
//! - Etkinlik grafiği: gün/hafta/ay çubukları (yükselerek gelir, üzerine gelince değer).
//! - En çok dinlenen sanatçılar, parçalar, albümler (payı gösteren çubuklarla).
//! - Dinleme saati (24 saatlik kadran), haftanın günleri, servis payı.
//! - Spotify geçmişini içe aktarma: indirilen klasörü pencereye sürükle-bırak.

use std::collections::HashMap;

use eframe::egui::{self, Align2, Color32, Rect, Sense, Stroke, Vec2, pos2, vec2};

use super::scroll;
use crate::{
    db::StatRow,
    icons::{self, Icon},
    model::{Context, PlayContext, Source, Track},
    ui::{
        App, Route,
        data::{fmt_long, grouped},
        ds,
        kit::{self, button, slider, states},
    },
};

const RANGES: [(&str, i64); 4] = [("4 hafta", 28), ("6 ay", 182), ("1 yıl", 365), ("Bütün zamanlar", 0)];
const ORIGINS: [(&str, &str); 3] = [("Tümü", ""), ("Soundify", "soundify"), ("Spotify geçmişi", "spotify-gecmis")];
const DAYS: [&str; 7] = ["Pzt", "Sal", "Çar", "Per", "Cum", "Cmt", "Paz"];

/// Hesaplanmış istatistikler (aralık + kaynak değişene ya da 20 sn geçene dek önbellekte).
#[derive(Clone, Default)]
pub(crate) struct StatsData {
    key: (usize, usize, u64),
    at: f64,
    totals: (u32, u64, u32, u32),
    days: Vec<(String, u64)>,
    hours: [u64; 24],
    weekdays: [u64; 7],
    artists: Vec<StatRow>,
    tracks: Vec<StatRow>,
    albums: Vec<StatRow>,
    sources: Vec<(String, u64)>,
    first: Option<i64>,
    imported: u64,
    /// Sanatçı fotoğrafları (diskteki önbellekten; anahtar → adres).
    images: HashMap<String, String>,
}

impl App {
    pub(crate) fn stats_page(&mut self, ui: &mut egui::Ui) {
        self.stats_drop(ui);
        let range_id = ui.make_persistent_id("ist-aralik");
        let origin_id = ui.make_persistent_id("ist-kaynak");
        let mut range: usize = ui.data(|d| d.get_temp(range_id)).unwrap_or(0);
        let mut origin: usize = ui.data(|d| d.get_temp(origin_id)).unwrap_or(0);
        let t = ui.input(|i| i.time);
        let d = self.stats_data(range, origin, t);
        let since_days = RANGES[range].1;

        scroll(ui, "istatistik", |ui| {
            let w = ui.available_width();
            // ---- başlık ve süzgeçler ----
            ui.add_space(ds::S2);
            let r = kit::space(ui, vec2(w, 40.0));
            kit::text(ui, r.left_center(), Align2::LEFT_CENTER, "İstatistiklerin", ds::h1(), ds::text(), w);
            let sub = match (d.imported, d.first) {
                (n, Some(f)) if n > 0 => format!("Soundify kaydı ve {} satırlık Spotify geçmişin · ilk dinleme {}", grouped(n), crate::ui::data::fmt_added(f)),
                (_, Some(f)) => format!("Soundify'da dinlediklerin · {} tarihinden beri", crate::ui::data::fmt_added(f)),
                _ => "Soundify'da dinledikçe burada birikir".to_string(),
            };
            let r = kit::space(ui, vec2(w, 22.0));
            kit::text(ui, r.left_center(), Align2::LEFT_CENTER, &sub, ds::body(), ds::text2(), w);
            ui.add_space(ds::S4);
            let row = kit::space(ui, vec2(w, 40.0));
            let items: Vec<(u8, &str, Option<Icon>)> = RANGES.iter().enumerate().map(|(i, (l, _))| (i as u8, *l, None)).collect();
            if let Some(i) = button::segmented(ui, pos2(row.left(), row.center().y), "ist-aralik", &items, range as u8) {
                range = i as usize;
                ui.data_mut(|dd| dd.insert_temp(range_id, range));
            }
            if d.imported > 0 {
                let items: Vec<(u8, &str, Option<Icon>)> = ORIGINS.iter().enumerate().map(|(i, (l, _))| (i as u8, *l, None)).collect();
                let ow: f32 = ORIGINS.iter().map(|(l, _)| kit::galley(ui, l, ds::title_bold(), ds::text(), 200.0).size().x + 34.0).sum::<f32>() + 8.0;
                if row.width() > 700.0
                    && let Some(i) = button::segmented(ui, pos2(row.right() - ow, row.center().y), "ist-kaynak", &items, origin as u8)
                {
                    origin = i as usize;
                    ui.data_mut(|dd| dd.insert_temp(origin_id, origin));
                }
            }
            ui.add_space(ds::S4);

            if d.totals.0 == 0 {
                states::empty(ui, "ist-bos", Icon::Stats, "Bu aralıkta dinleme yok", "En az 30 saniye dinlediğin parçalar sayılır; gizli oturum sayılmaz. Bütün geçmişin için aşağıdan Spotify verini içe aktarabilirsin.", None);
                self.stats_import(ui, &d, w);
                return;
            }

            // ---- sayılar ----
            let span_days = match (since_days, d.first) {
                (0, Some(f)) => ((chrono::Utc::now().timestamp_millis() - f) / 86_400_000).max(1),
                (n, Some(f)) => n.min(((chrono::Utc::now().timestamp_millis() - f) / 86_400_000).max(1)),
                (n, None) => n.max(1),
            };
            let streak = longest_streak(&d.days);
            let hours = d.totals.1 as f64 / 3_600_000.0;
            let tiles: [(f64, String, &str, Icon); 6] = [
                (hours, if hours >= 10.0 { format!("{hours:.0} sa") } else { fmt_long(d.totals.1) }, "dinleme süresi", Icon::Clock),
                (d.totals.0 as f64, grouped(d.totals.0 as u64), "dinleme", Icon::Headphones),
                (d.totals.2 as f64, grouped(d.totals.2 as u64), "farklı parça", Icon::Notes),
                (d.totals.3 as f64, grouped(d.totals.3 as u64), "farklı sanatçı", Icon::Users),
                ((d.totals.1 / span_days as u64) as f64, fmt_long(d.totals.1 / span_days as u64), "günde ortalama", Icon::Gauge),
                (streak as f64, format!("{streak} gün"), "en uzun seri", Icon::Fire),
            ];
            let cols = if w > 900.0 { 6 } else if w > 560.0 { 3 } else { 2 };
            let gap = ds::S3;
            let tw = (w - gap * (cols - 1) as f32) / cols as f32;
            for chunk in tiles.chunks(cols) {
                let r = kit::space(ui, vec2(w, 104.0));
                for (k, (val, text, label, icon)) in chunk.iter().enumerate() {
                    let tr = Rect::from_min_size(r.min + vec2(k as f32 * (tw + gap), 0.0), vec2(tw, 104.0));
                    stat_tile(ui, tr, ("ist-karo", label), *val, text, label, *icon);
                }
                ui.add_space(gap);
            }

            // ---- etkinlik grafiği ----
            kit::section(ui, "ist-etkinlik", "Dinleme etkinliğin", None);
            let card = kit::space(ui, vec2(w, 220.0));
            ui.painter().rect_filled(card, ds::R_L, ds::surface());
            activity_chart(ui, card.shrink2(vec2(ds::S5, ds::S4)), &d.days, since_days, d.first);

            // ---- en çok dinlenenler ----
            let two = w > 900.0;
            let col_w = if two { (w - ds::S6) / 2.0 } else { w };
            let top = ui.cursor().min;
            let mut left = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(top, vec2(col_w, f32::INFINITY))).layout(egui::Layout::top_down(egui::Align::Min)));
            kit::section(&mut left, "ist-sanatci", "En çok dinlediğin sanatçılar", None);
            let mut artist_imgs = self.artist_images();
            artist_imgs.extend(d.images.clone());
            if let Some(key) = self.rank_rows(&mut left, &d.artists, col_w, true, &artist_imgs) {
                self.go(Route::Artist(key));
            }
            let lh = left.min_rect().height();
            let right_top = if two { top + vec2(col_w + ds::S6, 0.0) } else { top + vec2(0.0, lh) };
            let mut right = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(right_top, vec2(col_w, f32::INFINITY))).layout(egui::Layout::top_down(egui::Align::Min)));
            kit::section(&mut right, "ist-parca", "En çok dinlediğin parçalar", None);
            if let Some(key) = self.rank_rows(&mut right, &d.tracks, col_w, false, &HashMap::new()) {
                self.play_stat_track(&key, &d.tracks);
            }
            let rh = right.min_rect().height();
            let used = if two { lh.max(rh) } else { lh + rh };
            kit::space(ui, vec2(w, used));

            // ---- albümler ----
            if !d.albums.is_empty() {
                kit::section(ui, "ist-album", "En çok dinlediğin albümler", None);
                let cards: Vec<kit::card::Card> = d.albums.iter().take(12).map(|a| kit::card::Card::new(&a.name, format!("{} · {} dinleme", a.sub.split(", ").next().unwrap_or(&a.sub), a.plays), a.art.clone())).collect();
                if let Some((i, o)) = self.card_row(ui, "ist-albumler", &cards, 150.0)
                    && (o.open || o.play)
                {
                    self.go(Route::Artist(d.albums[i].key.clone()));
                }
            }

            // ---- saat, gün, servis ----
            kit::section(ui, "ist-saat", "Ne zaman dinliyorsun", None);
            let row = kit::space(ui, vec2(w, 280.0));
            let n = if w > 900.0 { 3.0 } else { 2.0 };
            let cw = (w - ds::S4 * (n - 1.0)) / n;
            let c1 = Rect::from_min_size(row.min, vec2(cw, 280.0));
            ui.painter().rect_filled(c1, ds::R_L, ds::surface());
            clock_chart(ui, c1, &d.hours);
            let c2 = Rect::from_min_size(row.min + vec2(cw + ds::S4, 0.0), vec2(cw, 280.0));
            ui.painter().rect_filled(c2, ds::R_L, ds::surface());
            weekday_chart(ui, c2, &d.weekdays);
            if n > 2.0 {
                let c3 = Rect::from_min_size(row.min + vec2(2.0 * (cw + ds::S4), 0.0), vec2(cw, 280.0));
                ui.painter().rect_filled(c3, ds::R_L, ds::surface());
                source_chart(ui, c3, &d.sources);
            }

            self.stats_import(ui, &d, w);
        });
    }

    /// İstatistikleri hesapla ya da önbellekten ver.
    fn stats_data(&mut self, range: usize, origin: usize, t: f64) -> StatsData {
        let plays_now = self.engine.db.listen_stats().map(|s| s.0 as u64).unwrap_or(0);
        let key = (range, origin, plays_now);
        if let Some(d) = &self.stats_cache
            && d.key == key
            && t - d.at < 20.0
        {
            return d.clone();
        }
        let since = match RANGES[range].1 {
            0 => 0,
            n => chrono::Utc::now().timestamp_millis() - n * 86_400_000,
        };
        let o = ORIGINS[origin].1;
        let db = &self.engine.db;
        let (hours, weekdays) = db.stats_clock(since, o).unwrap_or_default();
        let (first, imported) = db.stats_span().unwrap_or_default();
        let artists = db.stats_top(0, since, o, 15).unwrap_or_default();
        // Fotoğraflar: önce diskteki önbellek; bilinmeyenler bir kez istenir.
        let mut images = HashMap::new();
        let mut missing = Vec::new();
        for a in artists.iter().filter(|a| !a.key.starts_with("ad:")) {
            match db.get(&format!("sanatci:{}", a.key)).ok().flatten() {
                Some(u) => {
                    images.insert(a.key.clone(), u);
                }
                None => {
                    if self.requested_pages.insert(format!("sanatci-foto:{}", a.key)) {
                        missing.push(a.key.clone());
                    }
                }
            }
        }
        if !missing.is_empty() {
            self.engine.send(crate::engine::Cmd::NeedArtistImages(missing));
        }
        let d = StatsData {
            key,
            at: t,
            totals: db.stats_totals(since, o).unwrap_or_default(),
            days: db.stats_days(since, o).unwrap_or_default(),
            hours,
            weekdays,
            artists,
            images,
            tracks: db.stats_top(1, since, o, 15).unwrap_or_default(),
            albums: db.stats_top(2, since, o, 12).unwrap_or_default(),
            sources: db.stats_sources(since, o).unwrap_or_default(),
            first,
            imported,
        };
        self.stats_cache = Some(d.clone());
        d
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

    /// Sıralı liste: sıra, görsel, ad, alt yazı, süre ve payını gösteren çubuk. Tıklanan
    /// satırın anahtarı döner.
    fn rank_rows(&mut self, ui: &mut egui::Ui, rows: &[StatRow], w: f32, round: bool, imgs: &HashMap<String, String>) -> Option<String> {
        if rows.is_empty() {
            let r = kit::space(ui, vec2(w, 40.0));
            kit::text(ui, r.left_center(), Align2::LEFT_CENTER, "Henüz yok", ds::body(), ds::text2(), w);
            return None;
        }
        let max = rows.iter().map(|r| r.ms).max().unwrap_or(1).max(1) as f32;
        let t_now = ui.input(|i| i.time);
        let since = self.route_changed_at;
        let mut out = None;
        for (i, r) in rows.iter().take(10).enumerate() {
            let (rect, resp) = kit::alloc(ui, vec2(w, 60.0));
            kit::label(&resp, egui::Role::Button, &r.name);
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            if hv > 0.0 {
                ui.painter().rect_filled(rect, ds::R_M, kit::with_alpha(ds::item(), (255.0 * hv) as u8));
            }
            let cy = rect.center().y;
            let rank_col = if i < 3 { ds::green() } else { ds::text2() };
            kit::text(ui, pos2(rect.left() + 18.0, cy), Align2::CENTER_CENTER, &(i + 1).to_string(), crate::fonts::bold(16.0), rank_col, 30.0);
            let img = Rect::from_center_size(pos2(rect.left() + 62.0, cy), Vec2::splat(44.0));
            let url = if round { imgs.get(&r.key).or_else(|| imgs.get(&r.name.to_lowercase())).cloned().or(r.art.clone()) } else { r.art.clone() };
            if round {
                if url.is_some() {
                    self.avatar(ui, url.as_deref(), img.center(), 22.0);
                } else {
                    super::initial_tile(ui, img, &r.name);
                }
            } else {
                self.image(ui, url.as_deref(), img, 6.0, ds::well());
            }
            let tx = img.right() + ds::S3;
            let tw = rect.right() - tx - 110.0;
            kit::text(ui, pos2(tx, cy - 2.0), Align2::LEFT_BOTTOM, &r.name, ds::title_bold(), ds::text(), tw);
            let sub = if r.sub.is_empty() { format!("{} dinleme", grouped(r.plays as u64)) } else { format!("{} · {} dinleme", r.sub, grouped(r.plays as u64)) };
            kit::text(ui, pos2(tx, cy + 2.0), Align2::LEFT_TOP, &sub, ds::small(), ds::text2(), tw);
            // Payını gösteren çubuk: sayfa açılınca sırayla dolar.
            let k = if ds::reduced(ui.ctx()) { 1.0 } else { ((t_now - since - 0.05 * i as f64) / 0.6).clamp(0.0, 1.0) as f32 };
            let k = 1.0 - (1.0 - k).powi(3);
            if k < 1.0 {
                ui.ctx().request_repaint();
            }
            let bar = Rect::from_min_size(pos2(rect.right() - 100.0, cy + 8.0), vec2(86.0, 4.0));
            ui.painter().rect_filled(bar, 2.0, ds::track());
            ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * (r.ms as f32 / max) * k, 4.0)), 2.0, ds::green());
            kit::text(ui, pos2(bar.right(), cy - 6.0), Align2::RIGHT_CENTER, &fmt_long(r.ms), ds::small(), ds::text2(), 100.0);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                out = Some(r.key.clone());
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
        let list: Vec<Track> = rows.iter().filter(|r| !r.key.starts_with("ad:")).filter_map(|r| {
            let mut t = track(&r.key)?;
            t.title = r.name.clone();
            t.artist = r.sub.clone();
            t.artwork = r.art.clone();
            Some(t)
        }).collect();
        if let Some(i) = list.iter().position(|t| key.ends_with(&t.id)) {
            self.want_meta(list.iter());
            self.play_tracks(list, i, PlayContext::new(Context::Tracks, "En çok dinlediklerin"));
        }
    }

    /// Spotify geçmişini içe aktarma kartı (bırakma yeri ve talimat).
    fn stats_import(&mut self, ui: &mut egui::Ui, d: &StatsData, w: f32) {
        kit::section(ui, "ist-ice-aktar", "Bütün Spotify geçmişin", None);
        let hovering = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        let card = kit::space(ui, vec2(w, 132.0));
        let hv = ds::anim(ui.ctx(), egui::Id::NULL.with("ist-birak"), hovering, ds::FAST);
        ui.painter().rect_filled(card, ds::R_L, ds::mix(ds::surface(), kit::with_alpha(ds::green(), 40), hv));
        ui.painter().rect_stroke(card.shrink(1.0), ds::R_L, Stroke::new(1.5, ds::mix(ds::border(), ds::green(), hv)), egui::StrokeKind::Inside);
        icons::paint_at(ui.painter(), pos2(card.left() + 40.0, card.center().y), 30.0, Icon::Folder, ds::mix(ds::text2(), ds::green(), hv));
        let tx = card.left() + 76.0;
        let tw = card.right() - tx - 200.0;
        let title = if hovering { "Bırak: geçmiş içe aktarılsın" } else if d.imported > 0 { "Spotify geçmişin içe aktarıldı" } else { "Spotify geçmişini içe aktar" };
        kit::text(ui, pos2(tx, card.top() + 30.0), Align2::LEFT_CENTER, title, ds::title_bold(), ds::text(), tw);
        let hint = if d.imported > 0 {
            format!("{} dinleme kaydı. Yenisini indirdiğinde klasörü yine buraya sürükle; tekrar eden kayıtlar atlanır.", grouped(d.imported))
        } else {
            "Spotify hesabında Gizlilik → “Hesap verilerini indir” → “Genişletilmiş dinleme geçmişi”ni iste. Gelen klasörü (ya da JSON dosyalarını) bu pencereye sürükle-bırak; yıllar öncesine kadar istatistik çıkar.".to_string()
        };
        kit::text_wrapped(ui, pos2(tx, card.top() + 48.0), &hint, ds::small(), ds::text2(), tw, 3);
        if d.imported > 0 {
            let (_, resp) = button::pill(ui, card.right_center() - vec2(ds::S5, 0.0), Align2::RIGHT_CENTER, "ist-kaldir", "Geçmişi kaldır", Some(Icon::Trash));
            if resp.clicked() {
                let _ = self.engine.db.clear_history_import();
                self.stats_cache = None;
                self.engine.notify(crate::engine::ToastKind::Info, "İçe aktarılan Spotify geçmişi kaldırıldı");
            }
        } else {
            let (_, resp) = button::pill(ui, card.right_center() - vec2(ds::S5, 0.0), Align2::RIGHT_CENTER, "ist-spotify", "Spotify'da iste", Some(Icon::External));
            if resp.clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab("https://www.spotify.com/account/privacy/"));
            }
        }
    }

    /// Pencereye bırakılan Spotify geçmişi dosyalarını arka planda içe aktar.
    fn stats_drop(&mut self, ui: &egui::Ui) {
        let dropped: Vec<std::path::PathBuf> = ui.ctx().input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if dropped.is_empty() {
            return;
        }
        let files: Vec<std::path::PathBuf> = dropped.iter().flat_map(|p| crate::history::files_in(p)).collect();
        if files.is_empty() {
            self.engine.notify(crate::engine::ToastKind::Error, "Bırakılanlarda Spotify geçmiş dosyası yok (Streaming_History… .json)");
            return;
        }
        let db = self.engine.db.clone();
        let handle = self.engine.clone();
        self.engine.state.lock().unwrap().notify_keyed(crate::engine::ToastKind::Info, "ice-aktar", format!("{} dosya içe aktarılıyor…", files.len()));
        self.stats_cache = None;
        std::thread::spawn(move || {
            let mut added = 0;
            let mut seen = 0;
            for f in files {
                if let Ok(text) = std::fs::read_to_string(&f) {
                    let rows = crate::history::parse(&text);
                    seen += rows.len();
                    added += db.import_history(&rows).unwrap_or(0);
                }
            }
            handle.state.lock().unwrap().notify_keyed(
                crate::engine::ToastKind::Success,
                "ice-aktar",
                format!("{} dinleme içe aktarıldı ({} kayıt okundu)", grouped(added as u64), grouped(seen as u64)),
            );
        });
    }
}

/// Sayı kartı: değer sayarak yükselir (ilk açılışta ve değişince).
fn stat_tile(ui: &egui::Ui, r: Rect, id: impl egui::AsIdSalt, value: f64, text: &str, label: &str, icon: Icon) {
    let resp = ui.interact(r, ui.make_persistent_id(("ist-karo", id)), Sense::hover());
    let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
    ui.painter().rect_filled(r, ds::R_L, ds::mix(ds::surface(), ds::item(), hv));
    icons::paint_at(ui.painter(), pos2(r.left() + 26.0, r.top() + 26.0), 18.0, icon, ds::green());
    let shown = ui.ctx().animate_value_with_time(resp.id.with("deger"), value as f32, if ds::reduced(ui.ctx()) { 0.0 } else { 0.7 }) as f64;
    // Animasyon sürerken ara değer, bitince biçimli metin.
    let s = if (shown - value).abs() > value.abs() * 0.001 + 0.5 { grouped(shown.round().max(0.0) as u64) } else { text.to_string() };
    kit::text(ui, pos2(r.left() + 18.0, r.bottom() - 40.0), Align2::LEFT_CENTER, &s, crate::fonts::bold(24.0), ds::text(), r.width() - 30.0);
    kit::text(ui, pos2(r.left() + 18.0, r.bottom() - 16.0), Align2::LEFT_CENTER, label, ds::small(), ds::text2(), r.width() - 30.0);
}

/// En uzun üst üste dinlenen gün sayısı.
fn longest_streak(days: &[(String, u64)]) -> u32 {
    let mut dates: Vec<chrono::NaiveDate> = days.iter().filter_map(|(d, _)| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()).collect();
    dates.sort();
    let (mut best, mut cur) = (0u32, 0u32);
    let mut prev: Option<chrono::NaiveDate> = None;
    for d in dates {
        cur = match prev {
            Some(p) if d.signed_duration_since(p).num_days() == 1 => cur + 1,
            Some(p) if p == d => cur,
            _ => 1,
        };
        best = best.max(cur);
        prev = Some(d);
    }
    best
}

/// Etkinlik çubukları: 4 haftada gün, 6 ay/1 yılda hafta, bütün zamanlarda ay. Çubuklar
/// sayfa açılınca yükselir; üzerine gelince tarih ve süre.
fn activity_chart(ui: &egui::Ui, r: Rect, days: &[(String, u64)], since_days: i64, first: Option<i64>) {
    use chrono::{Datelike, NaiveDate};
    let today = chrono::Local::now().date_naive();
    let start = match since_days {
        0 => first.and_then(chrono::DateTime::from_timestamp_millis).map(|d| d.with_timezone(&chrono::Local).date_naive()).unwrap_or(today),
        n => today - chrono::Duration::days(n - 1),
    };
    let span = (today - start).num_days().max(1);
    // Kova: gün (≤ 45), hafta (≤ 400), ay.
    let (unit, label_of): (u8, fn(NaiveDate) -> String) = if span <= 45 {
        (0, |d| format!("{} {}", d.day(), month(d.month())))
    } else if span <= 400 {
        (1, |d| format!("{} {} haftası", d.day(), month(d.month())))
    } else {
        (2, |d| format!("{} {}", month(d.month()), d.year()))
    };
    let bucket = |d: NaiveDate| -> NaiveDate {
        match unit {
            0 => d,
            1 => d - chrono::Duration::days(d.weekday().num_days_from_monday() as i64),
            _ => NaiveDate::from_ymd_opt(d.year(), d.month(), 1).unwrap_or(d),
        }
    };
    let mut buckets: Vec<(NaiveDate, u64)> = Vec::new();
    let mut d = bucket(start);
    while d <= today {
        buckets.push((d, 0));
        d = match unit {
            0 => d + chrono::Duration::days(1),
            1 => d + chrono::Duration::days(7),
            _ => {
                let (y, m) = if d.month() == 12 { (d.year() + 1, 1) } else { (d.year(), d.month() + 1) };
                NaiveDate::from_ymd_opt(y, m, 1).unwrap_or(d + chrono::Duration::days(31))
            }
        };
    }
    let index: HashMap<NaiveDate, usize> = buckets.iter().enumerate().map(|(i, (d, _))| (*d, i)).collect();
    for (day, ms) in days {
        if let Ok(dd) = NaiveDate::parse_from_str(day, "%Y-%m-%d")
            && let Some(&i) = index.get(&bucket(dd))
        {
            buckets[i].1 += ms;
        }
    }
    let n = buckets.len().max(1);
    let max = buckets.iter().map(|b| b.1).max().unwrap_or(1).max(1) as f32;
    let plot = Rect::from_min_max(r.min + vec2(0.0, 6.0), r.max - vec2(0.0, 24.0));
    let bw = plot.width() / n as f32;
    let t_now = ui.input(|i| i.time);
    let grow_id = egui::Id::NULL.with(("ist-grafik", n, since_days));
    let grow = ui.ctx().animate_bool_with_time(grow_id, true, if ds::reduced(ui.ctx()) { 0.0 } else { 0.8 });
    let _ = t_now;
    let hover_x = ui.ctx().pointer_hover_pos().filter(|p| plot.expand(4.0).contains(*p)).map(|p| p.x);
    let mut tip = None;
    for (i, (d, ms)) in buckets.iter().enumerate() {
        let h = (*ms as f32 / max) * plot.height() * grow;
        let x0 = plot.left() + i as f32 * bw;
        let bar = Rect::from_min_max(pos2(x0 + bw * 0.15, plot.bottom() - h.max(if *ms > 0 { 2.0 } else { 0.0 })), pos2(x0 + bw * 0.85, plot.bottom()));
        let hot = hover_x.is_some_and(|x| x >= x0 && x < x0 + bw);
        let col = if hot { ds::green() } else if *ms as f32 >= max { ds::mix(ds::green(), Color32::WHITE, 0.1) } else { ds::green().gamma_multiply(0.75) };
        ui.painter().rect_filled(bar, (bw * 0.3).min(4.0), col);
        if hot {
            tip = Some((pos2(bar.center().x, bar.top()), format!("{} · {}", label_of(*d), if *ms > 0 { fmt_long(*ms) } else { "dinleme yok".into() })));
        }
    }
    ui.painter().line_segment([plot.left_bottom(), plot.right_bottom()], Stroke::new(1.0, ds::divider()));
    // Eksen etiketleri: baş, orta, son.
    for i in [0, n / 2, n - 1] {
        if let Some((d, _)) = buckets.get(i) {
            let x = plot.left() + (i as f32 + 0.5) * bw;
            let align = if i == 0 { Align2::LEFT_CENTER } else if i == n - 1 { Align2::RIGHT_CENTER } else { Align2::CENTER_CENTER };
            let x = if i == 0 { plot.left() } else if i == n - 1 { plot.right() } else { x };
            kit::text(ui, pos2(x, r.bottom() - 8.0), align, &label_of(*d), ds::tiny(), ds::text3(), 160.0);
        }
    }
    if let Some((p, s)) = tip {
        slider::bubble(ui, p - vec2(0.0, 2.0), &s);
    }
}

/// 24 saatlik kadran: her saat bir dilim; uzunluğu o saatte dinlenen süre.
fn clock_chart(ui: &egui::Ui, r: Rect, hours: &[u64; 24]) {
    kit::text(ui, pos2(r.left() + ds::S5, r.top() + 24.0), Align2::LEFT_CENTER, "Günün saatleri", ds::title_bold(), ds::text(), r.width());
    let c = pos2(r.center().x, r.center().y + 16.0);
    let r0 = 30.0;
    let r1 = (r.height() / 2.0 - 34.0).min(r.width() / 2.0 - 30.0);
    let max = hours.iter().copied().max().unwrap_or(1).max(1) as f32;
    let peak = hours.iter().enumerate().max_by_key(|(_, v)| **v).map(|(i, _)| i).unwrap_or(0);
    ui.painter().circle_stroke(c, r0, Stroke::new(1.0, ds::divider()));
    ui.painter().circle_stroke(c, r1, Stroke::new(1.0, ds::divider()));
    for (h, v) in hours.iter().enumerate() {
        let a0 = (h as f32 / 24.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2 + 0.02;
        let a1 = ((h + 1) as f32 / 24.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2 - 0.02;
        let len = r0 + (r1 - r0) * (*v as f32 / max);
        let col = if h == peak { ds::green() } else { ds::green().gamma_multiply(0.55) };
        let mut pts = Vec::new();
        for k in 0..=6 {
            let a = a0 + (a1 - a0) * k as f32 / 6.0;
            pts.push(c + vec2(a.cos(), a.sin()) * r0);
        }
        for k in (0..=6).rev() {
            let a = a0 + (a1 - a0) * k as f32 / 6.0;
            pts.push(c + vec2(a.cos(), a.sin()) * len);
        }
        if *v > 0 {
            ui.painter().add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
        }
    }
    for (h, label) in [(0, "00"), (6, "06"), (12, "12"), (18, "18")] {
        let a = (h as f32 / 24.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        kit::text(ui, c + vec2(a.cos(), a.sin()) * (r1 + 12.0), Align2::CENTER_CENTER, label, ds::tiny(), ds::text3(), 30.0);
    }
    kit::text(ui, c, Align2::CENTER_CENTER, &format!("{peak:02}:00"), ds::small(), ds::text(), 60.0);
}

/// Haftanın günleri: yatay çubuklar.
fn weekday_chart(ui: &egui::Ui, r: Rect, days: &[u64; 7]) {
    kit::text(ui, pos2(r.left() + ds::S5, r.top() + 24.0), Align2::LEFT_CENTER, "Haftanın günleri", ds::title_bold(), ds::text(), r.width());
    let max = days.iter().copied().max().unwrap_or(1).max(1) as f32;
    let top = r.top() + 52.0;
    let rh = (r.height() - 66.0) / 7.0;
    for (i, v) in days.iter().enumerate() {
        let y = top + i as f32 * rh + rh / 2.0;
        kit::text(ui, pos2(r.left() + ds::S5, y), Align2::LEFT_CENTER, DAYS[i], ds::small(), ds::text2(), 40.0);
        let bar = Rect::from_min_max(pos2(r.left() + 64.0, y - 6.0), pos2(r.right() - 104.0, y + 6.0));
        ui.painter().rect_filled(bar, 6.0, ds::track());
        let f = *v as f32 / max;
        ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * f, bar.height())), 6.0, if f >= 1.0 { ds::green() } else { ds::green().gamma_multiply(0.7) });
        kit::text(ui, pos2(r.right() - ds::S5, y), Align2::RIGHT_CENTER, &fmt_long(*v), ds::tiny(), ds::text2(), 84.0);
    }
}

/// Servis payı: halka grafik.
fn source_chart(ui: &egui::Ui, r: Rect, sources: &[(String, u64)]) {
    kit::text(ui, pos2(r.left() + ds::S5, r.top() + 24.0), Align2::LEFT_CENTER, "Servisler", ds::title_bold(), ds::text(), r.width());
    let total: u64 = sources.iter().map(|s| s.1).sum::<u64>().max(1);
    let c = pos2(r.center().x, r.center().y + 4.0);
    let rad = (r.height() / 2.0 - 60.0).min(r.width() / 2.0 - 40.0);
    let mut a = -std::f32::consts::FRAC_PI_2;
    let mut legend = Vec::new();
    for (s, ms) in sources {
        let col = if s == "soundcloud" { ds::soundcloud() } else { ds::spotify() };
        let sweep = *ms as f32 / total as f32 * std::f32::consts::TAU;
        let n = ((sweep / 0.05) as usize).max(2);
        let pts: Vec<egui::Pos2> = (0..=n).map(|k| {
            let t = a + sweep * k as f32 / n as f32;
            c + vec2(t.cos(), t.sin()) * rad
        }).collect();
        ui.painter().add(egui::Shape::line(pts, Stroke::new(16.0, col)));
        legend.push((if s == "soundcloud" { "SoundCloud" } else { "Spotify" }, col, *ms));
        a += sweep;
    }
    let main = legend.iter().max_by_key(|l| l.2);
    if let Some((name, _, ms)) = main {
        kit::text(ui, c - vec2(0.0, 8.0), Align2::CENTER_CENTER, &format!("%{}", (*ms as f32 / total as f32 * 100.0).round()), crate::fonts::bold(22.0), ds::text(), 100.0);
        kit::text(ui, c + vec2(0.0, 14.0), Align2::CENTER_CENTER, name, ds::small(), ds::text2(), 100.0);
    }
    let mut y = r.bottom() - 22.0;
    for (name, col, ms) in legend.iter().rev() {
        ui.painter().circle_filled(pos2(r.left() + ds::S5 + 5.0, y), 5.0, *col);
        kit::text(ui, pos2(r.left() + ds::S5 + 16.0, y), Align2::LEFT_CENTER, &format!("{name} · {}", fmt_long(*ms)), ds::small(), ds::text2(), r.width() - 40.0);
        y -= 20.0;
    }
}

fn month(m: u32) -> &'static str {
    ["Oca", "Şub", "Mar", "Nis", "May", "Haz", "Tem", "Ağu", "Eyl", "Eki", "Kas", "Ara"][(m.clamp(1, 12) - 1) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaks() {
        let d = |s: &str| (s.to_string(), 1u64);
        assert_eq!(longest_streak(&[d("2026-01-01"), d("2026-01-02"), d("2026-01-03"), d("2026-01-05"), d("2026-01-06")]), 3);
        assert_eq!(longest_streak(&[]), 0);
    }
}
