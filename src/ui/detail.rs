//! Servis sayfaları: sanatçı (Spotify ve SoundCloud) ve albüm. Kütüphaneden türetilen
//! özet yerine servisten çekilen tam içerik (popüler parçalar, diskografi, benzer sanatçılar,
//! albümün bütün parçaları). Yerleşimden bağımsız; temanın renkleriyle çizilir.

use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, Vec2, pos2, vec2};

use super::{
    App, Route,
    data::fmt_long,
    pages::Card,
    widgets::{self, click, text},
};
use crate::{
    engine::Cmd,
    fonts::bold,
    icons::{self, Icon},
    model::{AlbumCard, ListId, Source, Track, fmt_duration},
};

const ROW_H: f32 = 56.0;

/// 1 234 567 → "1,2 Mn"; 12 345 → "12,3 B".
pub(crate) fn compact(n: u64) -> String {
    match n {
        0..=9_999 => n.to_string(),
        10_000..=999_999 => format!("{:.1} B", n as f64 / 1e3).replace('.', ","),
        _ => format!("{:.1} Mn", n as f64 / 1e6).replace('.', ","),
    }
}

impl App {
    // ---------- ortak parçalar ----------

    /// Sayfa başlığı: kapak, tür etiketi, dev başlık, bilgi satırı. Bilgi satırındaki ilk
    /// öğe (sanatçı adı) bağlantıysa tıklanınca `link` döner.
    #[allow(clippy::too_many_arguments)]
    fn detail_header(&mut self, ui: &mut egui::Ui, kind: &str, title: &str, link: Option<&str>, meta: &str, image: Option<&str>, round: bool) -> bool {
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(w, 264.0), Sense::hover());
        let tint = self.accent_now();
        widgets::round_gradient(ui, rect, 12.0, widgets::with_alpha(tint, 60), Color32::TRANSPARENT, true);
        let cover = Rect::from_min_size(rect.min + vec2(24.0, 28.0), Vec2::splat(208.0));
        widgets::shadow(ui, cover, if round { 104.0 } else { 8.0 }, 30, [0, 10], Color32::from_black_alpha(110));
        self.image(ui, image, cover, if round { 104.0 } else { 8.0 }, self.card_bg());
        let (fg, sub) = (self.text_color(), self.subtext());
        let x = cover.right() + 28.0;
        let tw = rect.right() - x - 24.0;
        text(ui, pos2(x, cover.top() + 44.0), Align2::LEFT_BOTTOM, kind, bold(13.0), fg, tw);
        let size = if widgets::galley(ui, title, bold(64.0), fg, f32::INFINITY).size().x <= tw { 64.0 } else if title.chars().count() < 40 { 44.0 } else { 32.0 };
        widgets::text_wrapped(ui, pos2(x, cover.top() + 52.0), title, bold(size), fg, tw, 2);
        let y = cover.bottom() - 10.0;
        let mut lx = x;
        let mut clicked = false;
        if let Some(name) = link {
            let lw = text(ui, pos2(lx, y), Align2::LEFT_CENTER, name, bold(14.5), fg, tw * 0.6);
            let r = Rect::from_min_size(pos2(lx, y - 10.0), vec2(lw, 20.0));
            let resp = click(ui, r, ("baslik-baglanti", name));
            if resp.hovered() {
                ui.painter().line_segment([pos2(r.left(), y + 9.0), pos2(r.right(), y + 9.0)], egui::Stroke::new(1.0, fg));
            }
            clicked = resp.clicked();
            lx += lw;
        }
        let rest = if link.is_some() { format!(" • {meta}") } else { meta.to_string() };
        text(ui, pos2(lx, y), Align2::LEFT_CENTER, &rest, FontId::proportional(14.5), sub, (x + tw - lx).max(40.0));
        clicked
    }

    /// Büyük oynat düğmesi + karıştır + radyo. Bu liste çalıyorsa düğme duraklat olur.
    /// Dönüş: (oynat/duraklat, radyo) tıklandı mı.
    fn detail_actions(&mut self, ui: &mut egui::Ui, salt: &str, playing_this: bool, radio: bool) -> (bool, bool) {
        let w = ui.available_width();
        let (bar, _) = ui.allocate_exact_size(vec2(w, 84.0), Sense::hover());
        let accent = self.accent_now();
        let play = Rect::from_min_size(bar.min + vec2(24.0, 14.0), Vec2::splat(56.0));
        let p = click(ui, play, ("detay-oynat", salt)).on_hover_text(if playing_this { "Duraklat" } else { "Çal" });
        widgets::shadow(ui, play, 28.0, 16, [0, 4], Color32::from_black_alpha(80));
        ui.painter().circle_filled(play.center(), 28.0, if p.hovered() { widgets::lighten(accent, 0.12) } else { accent });
        let now = self.now();
        let icon = if playing_this && now.playing { Icon::Pause } else { Icon::Play };
        icons::paint(ui.painter(), Rect::from_center_size(play.center() + vec2(if icon == Icon::Play { 2.0 } else { 0.0 }, 0.0), Vec2::splat(22.0)), icon, Color32::BLACK);
        let sh = Rect::from_center_size(play.right_center() + vec2(36.0, 0.0), Vec2::splat(34.0));
        let s = icons::button_at(ui, sh, ("detay-karistir", salt), Icon::Shuffle, if now.shuffle { accent } else { self.subtext() }, None)
            .on_hover_text(if now.shuffle { "Karıştırma açık" } else { "Karıştır" });
        if s.clicked() {
            self.engine.send(Cmd::ToggleShuffle);
        }
        let mut r = false;
        if radio {
            let pill = Rect::from_min_size(pos2(sh.right() + 18.0, play.center().y - 16.0), vec2(96.0, 32.0));
            let resp = click(ui, pill, ("detay-radyo", salt)).on_hover_text("Buna benzer parçalarla radyo başlat");
            ui.painter().rect_stroke(pill, 16.0, egui::Stroke::new(1.0, widgets::with_alpha(self.text_color(), if resp.hovered() { 200 } else { 90 })), egui::StrokeKind::Inside);
            icons::paint(ui.painter(), Rect::from_center_size(pill.left_center() + vec2(20.0, 0.0), Vec2::splat(15.0)), Icon::Radio, self.text_color());
            text(ui, pill.left_center() + vec2(34.0, 0.0), Align2::LEFT_CENTER, "Radyo", bold(13.5), self.text_color(), 60.0);
            r = resp.clicked();
        }
        (p.clicked(), r)
    }

    /// Kaydırmasız kısa parça listesi (popüler, albüm). Çift tık ya da numaradaki oynat
    /// simgesi `tracks`'i o parçadan çalar; çalan parçada duraklatır. Sanatçı adı bağlantı.
    fn track_rows(&mut self, ui: &mut egui::Ui, salt: &str, tracks: &[Track], range: std::ops::Range<usize>, cover: bool) {
        let now = self.now();
        let current = now.track.as_ref().map(|t| (t.source, t.id.clone()));
        let (fg, sub, accent) = (self.text_color(), self.subtext(), self.accent_now());
        let w = ui.available_width();
        let mut play = None;
        let mut open_artist = None;
        let h = if cover { ROW_H } else { 52.0 };
        for i in range {
            let Some(t) = tracks.get(i) else { break };
            let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
            let this = current.as_ref().is_some_and(|(s, id)| *s == t.source && *id == t.id);
            let over = resp.contains_pointer();
            if over {
                ui.painter().rect_filled(rect, 6.0, widgets::with_alpha(fg, 16));
            }
            let cy = rect.center().y;
            let num = Rect::from_center_size(pos2(rect.left() + 26.0, cy), Vec2::splat(30.0));
            if over {
                let ic = if this && now.playing { Icon::Pause } else { Icon::Play };
                icons::paint(ui.painter(), Rect::from_center_size(num.center(), Vec2::splat(14.0)), ic, fg);
                if click(ui, num, (salt, "cal", i)).clicked() {
                    play = Some(i);
                }
            } else if this && now.playing {
                widgets::eq_bars(ui, Rect::from_center_size(num.center(), Vec2::splat(14.0)), accent, true);
            } else {
                text(ui, num.center(), Align2::CENTER_CENTER, &(i + 1).to_string(), FontId::proportional(14.5), if this { accent } else { sub }, 40.0);
            }
            let mut tx = rect.left() + 56.0;
            if cover {
                let c = Rect::from_center_size(pos2(tx + 20.0, cy), Vec2::splat(40.0));
                self.image(ui, t.artwork.as_deref(), c, 4.0, self.card_bg());
                tx = c.right() + 12.0;
            }
            let tw = (rect.right() - 150.0 - tx).max(80.0);
            text(ui, pos2(tx, cy - 1.0), Align2::LEFT_BOTTOM, if t.is_loaded() { &t.title } else { "…" }, FontId::proportional(15.5), if this { accent } else { fg }, tw);
            let aw = text(ui, pos2(tx, cy + 2.0), Align2::LEFT_TOP, &t.artist, FontId::proportional(13.5), sub, tw);
            let ar = Rect::from_min_size(pos2(tx, cy + 2.0), vec2(aw, 17.0));
            let a = click(ui, ar, (salt, "sanatci", i));
            if a.hovered() {
                ui.painter().line_segment([ar.left_bottom(), ar.right_bottom()], egui::Stroke::new(1.0, sub));
            }
            if a.clicked() {
                open_artist = Some(t.artist_key());
            }
            let liked = self.is_liked(t);
            if liked || over {
                let heart = Rect::from_center_size(pos2(rect.right() - 96.0, cy), Vec2::splat(20.0));
                if icons::button_at(ui, heart, (salt, "kalp", i), if liked { Icon::HeartFill } else { Icon::Heart }, if liked { accent } else { sub }, None).clicked() {
                    self.engine.send(Cmd::ToggleLike(t.clone()));
                }
            }
            if t.duration_ms > 0 {
                text(ui, pos2(rect.right() - 24.0, cy), Align2::RIGHT_CENTER, &fmt_duration(t.duration_ms), FontId::proportional(13.5), sub, 60.0);
            }
            if resp.double_clicked() {
                play = Some(i);
            }
            self.track_menu(&resp, t);
        }
        if let Some(i) = play {
            let cur = current.as_ref().is_some_and(|(s, id)| *s == tracks[i].source && *id == tracks[i].id);
            if cur {
                self.engine.send(Cmd::TogglePlay);
            } else {
                self.play_tracks(tracks.to_vec(), i);
            }
        }
        if let Some(k) = open_artist {
            self.go(Route::Artist(k));
        }
    }

    /// Bölüm başlığı + (varsa) sağda bağlantı; bağlantı tıklandıysa true.
    fn detail_section(&self, ui: &mut egui::Ui, title: &str, more: Option<&str>) -> bool {
        ui.add_space(18.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
        let r = r.shrink2(vec2(24.0, 0.0));
        let sub = self.subtext();
        let clicked = widgets::section_header(ui, r, ("bolum", title), title, bold(22.0), self.text_color(), more.map(|m| (m, bold(13.5), sub)));
        ui.add_space(6.0);
        clicked
    }

    /// Yatay kart şeridi; tıklanan kartın indeksi.
    fn card_row(&mut self, ui: &mut egui::Ui, salt: &str, cards: &[Card]) -> Option<usize> {
        let size = 168.0;
        let card_h = size + 24.0 + 56.0;
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), card_h), Sense::hover());
        let row = row.shrink2(vec2(12.0, 0.0));
        let mut clicked = None;
        widgets::hscroll(ui, row, (salt, "serit"), |ui| {
            for (i, c) in cards.iter().enumerate() {
                let (r, _) = ui.allocate_exact_size(vec2(size + 24.0, card_h), Sense::hover());
                ui.add_space(8.0);
                if self.card(ui, r, (salt, i), c) {
                    clicked = Some(i);
                }
            }
        });
        clicked
    }

    fn album_cards_to(&self, cards: &[AlbumCard]) -> Vec<Card> {
        cards
            .iter()
            .map(|a| Card {
                title: a.name.clone(),
                subtitle: match a.year {
                    Some(y) if y > 0 => format!("{y} • {}", a.kind),
                    _ => a.kind.to_string(),
                },
                image: a.image.clone(),
                round: false,
                tint: self.card_bg(),
                icon: None,
            })
            .collect()
    }

    fn open_album_card(&mut self, a: &AlbumCard) {
        match a.source {
            Source::Spotify => self.go(Route::Album(a.id.clone())),
            Source::SoundCloud => self.go(Route::List(ListId::Playlist(Source::SoundCloud, a.id.clone()))),
        }
    }

    // ---------- sanatçı ----------

    pub(crate) fn artist_page(&mut self, ui: &mut egui::Ui, key: &str) {
        let (page, loading, failed) = {
            let st = self.engine.state.lock().unwrap();
            (st.artist_pages.get(key).cloned(), st.pages_loading.contains(key), st.pages_failed.get(key).cloned())
        };
        let info = self.top_artists().into_iter().find(|a| a.key == key);
        let liked = self.artist_tracks(key);
        let name = page
            .as_ref()
            .map(|p| p.name.clone())
            .or_else(|| info.as_ref().map(|a| a.name.clone()))
            .or_else(|| liked.first().map(|t| t.artist.split(", ").next().unwrap_or(&t.artist).to_string()))
            .unwrap_or_default();
        let source = page.as_ref().map(|p| p.source).or(info.as_ref().map(|a| a.source)).unwrap_or(Source::Spotify);
        let portrait = page.as_ref().and_then(|p| p.image.clone()).or_else(|| info.as_ref().and_then(|a| a.image.clone()));
        let banner = page.as_ref().and_then(|p| p.banner.clone()).or_else(|| portrait.clone());
        let top = page.as_ref().map(|p| p.top.clone()).unwrap_or_default();
        let (fg, sub) = (self.text_color(), self.subtext());

        egui::ScrollArea::vertical().id_salt(("sanatci", key)).auto_shrink(false).show(ui, |ui| {
            let w = ui.available_width();
            // Başlık bandı: görsel tam genişlik, alttan kararan; üstünde dev ad.
            let (head, _) = ui.allocate_exact_size(vec2(w, 320.0), Sense::hover());
            self.image(ui, banner.as_deref(), head, 12.0, widgets::with_alpha(self.source_color(source), 90));
            widgets::round_gradient(ui, head, 12.0, Color32::from_black_alpha(10), Color32::from_black_alpha(190), true);
            let badge = format!("{} sanatçısı", source.label());
            ui.painter().circle_filled(pos2(head.left() + 34.0, head.bottom() - 124.0), 5.0, self.source_color(source));
            text(ui, pos2(head.left() + 46.0, head.bottom() - 124.0), Align2::LEFT_CENTER, &badge, bold(14.0), Color32::WHITE, w);
            let size = if widgets::galley(ui, &name, bold(84.0), Color32::WHITE, f32::INFINITY).size().x < w - 60.0 { 84.0 } else { 52.0 };
            text(ui, pos2(head.left() + 26.0, head.bottom() - 62.0), Align2::LEFT_CENTER, &name, bold(size), Color32::WHITE, w - 52.0);
            let mut meta = Vec::new();
            if let Some(f) = page.as_ref().and_then(|p| p.followers) {
                meta.push(format!("{} takipçi", compact(f)));
            }
            if !liked.is_empty() {
                meta.push(format!("Kütüphanende {} parça", liked.len()));
            }
            text(ui, pos2(head.left() + 28.0, head.bottom() - 22.0), Align2::LEFT_CENTER, &meta.join(" • "), FontId::proportional(15.0), Color32::from_white_alpha(220), w);

            let playable = if top.is_empty() { liked.clone() } else { top.clone() };
            let playing_this = self.now().track.as_ref().is_some_and(|c| playable.iter().any(|t| t.key() == c.key()));
            let (play, radio) = self.detail_actions(ui, key, playing_this, !playable.is_empty());
            if play {
                if playing_this {
                    self.engine.send(Cmd::TogglePlay);
                } else if !playable.is_empty() {
                    self.play_tracks(playable.clone(), 0);
                }
            }
            if radio && let Some(t) = playable.first() {
                self.engine.send(Cmd::StartRadio(t.clone()));
            }

            if loading && page.is_none() {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.spinner();
                    ui.label(egui::RichText::new(format!("{} sayfası yükleniyor…", source.label())).color(sub));
                });
            }
            if let Some(e) = &failed {
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.label(egui::RichText::new(format!("Servis sayfası alınamadı ({e}). Kütüphanendeki parçalar gösteriliyor.")).color(sub));
                });
            }

            // Popüler: 5 parça, "Daha fazla göster" ile 10.
            if !top.is_empty() {
                self.detail_section(ui, "Popüler", None);
                let more_id = ui.make_persistent_id(("populer-daha", key));
                let more = ui.data(|d| d.get_temp::<bool>(more_id).unwrap_or(false));
                let n = if more { top.len() } else { top.len().min(5) };
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.set_width(w - 36.0);
                        self.track_rows(ui, "populer", &top, 0..n, true);
                    });
                });
                if top.len() > 5 {
                    let (r, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
                    let label = if more { "Daha az göster" } else { "Daha fazla göster" };
                    let g = widgets::galley(ui, label, bold(13.5), sub, 200.0);
                    let lr = Align2::LEFT_CENTER.anchor_size(r.left_center() + vec2(36.0, 0.0), g.size());
                    let resp = click(ui, lr.expand(4.0), ("populer-daha-dugme", key));
                    ui.painter().galley(lr.min, g, if resp.hovered() { fg } else { sub });
                    if resp.clicked() {
                        ui.data_mut(|d| d.insert_temp(more_id, !more));
                    }
                }
            }

            // Beğendiklerin: kütüphanedeki parçaları (iki servis).
            if !liked.is_empty() {
                let all_id = ui.make_persistent_id(("begeni-tum", key));
                let all = ui.data(|d| d.get_temp::<bool>(all_id).unwrap_or(false));
                let label = if liked.len() > 5 { Some(if all { "Daha az göster" } else { "Tümünü göster" }) } else { None };
                if self.detail_section(ui, &format!("Beğendiğin {} parça", liked.len()), label) {
                    ui.data_mut(|d| d.insert_temp(all_id, !all));
                }
                let n = if all { liked.len() } else { liked.len().min(5) };
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.set_width(w - 36.0);
                        self.track_rows(ui, "begenilen", &liked, 0..n, true);
                    });
                });
            }

            if let Some(p) = &page {
                // SoundCloud: son yüklenenler.
                if !p.latest.is_empty() {
                    self.detail_section(ui, "Son yüklenenler", None);
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            ui.set_width(w - 36.0);
                            self.track_rows(ui, "son-yuklenen", &p.latest, 0..p.latest.len().min(5), true);
                        });
                    });
                }
                // Diskografi: sekmeli (Albümler / Single'lar — SoundCloud'da Playlist'ler).
                if !p.albums.is_empty() || !p.singles.is_empty() {
                    self.detail_section(ui, "Diskografi", None);
                    let tab_id = ui.make_persistent_id(("disko-sekme", key));
                    let mut tab = ui.data(|d| d.get_temp::<usize>(tab_id).unwrap_or(if p.albums.is_empty() { 1 } else { 0 }));
                    let second = if p.source == Source::SoundCloud { "Playlist'ler" } else { "Single'lar ve EP'ler" };
                    let (chips, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
                    let mut x = chips.left() + 24.0;
                    for (i, (label, n)) in [("Albümler", p.albums.len()), (second, p.singles.len())].iter().enumerate() {
                        if *n == 0 {
                            continue;
                        }
                        let g = widgets::galley(ui, label, FontId::proportional(14.0), fg, 220.0);
                        let r = Rect::from_min_size(pos2(x, chips.top() + 4.0), vec2(g.size().x + 28.0, 32.0));
                        let resp = click(ui, r, ("disko-cip", key, i));
                        let sel = tab == i;
                        ui.painter().rect_filled(r, 16.0, if sel { fg } else { widgets::with_alpha(fg, if resp.hovered() { 40 } else { 22 }) });
                        text(ui, r.center(), Align2::CENTER_CENTER, label, FontId::proportional(14.0), if sel { self.t_bg() } else { fg }, 220.0);
                        if resp.clicked() {
                            tab = i;
                            ui.data_mut(|d| d.insert_temp(tab_id, i));
                        }
                        x = r.right() + 10.0;
                    }
                    let list = if tab == 0 { &p.albums } else { &p.singles };
                    let cards = self.album_cards_to(list);
                    if let Some(i) = self.card_row(ui, &format!("disko{tab}"), &cards) {
                        let a = list[i].clone();
                        self.open_album_card(&a);
                    }
                }
                // Benzer sanatçılar
                if !p.related.is_empty() {
                    self.detail_section(ui, "Hayranlar bunları da dinliyor", None);
                    let cards: Vec<Card> = p
                        .related
                        .iter()
                        .map(|r| Card { title: r.name.clone(), subtitle: "Sanatçı".into(), image: r.image.clone(), round: true, tint: self.card_bg(), icon: None })
                        .collect();
                    if let Some(i) = self.card_row(ui, "benzer", &cards) {
                        self.go(Route::Artist(p.related[i].key.clone()));
                    }
                }
                // Hakkında
                if !p.bio.trim().is_empty() || p.followers.is_some() {
                    self.detail_section(ui, "Hakkında", None);
                    let (card, _) = ui.allocate_exact_size(vec2(w, 230.0), Sense::hover());
                    let card = card.shrink2(vec2(24.0, 0.0));
                    ui.painter().rect_filled(card, 12.0, widgets::with_alpha(self.card_bg(), 200));
                    let im = Rect::from_min_size(card.min + vec2(20.0, 20.0), Vec2::splat(190.0));
                    self.image(ui, portrait.as_deref(), im, 95.0, self.card_bg());
                    let tx = im.right() + 26.0;
                    let mut y = card.top() + 30.0;
                    if let Some(f) = p.followers {
                        text(ui, pos2(tx, y), Align2::LEFT_CENTER, &format!("{} takipçi", compact(f)), bold(18.0), fg, card.right() - tx - 20.0);
                        y += 30.0;
                    }
                    let bio = if p.bio.trim().is_empty() { "Biyografi yok.".to_string() } else { p.bio.trim().to_string() };
                    widgets::text_wrapped(ui, pos2(tx, y - 8.0), &bio, FontId::proportional(14.5), sub, card.right() - tx - 24.0, 7);
                }
            }
            ui.add_space(30.0);
        });
    }

    // ---------- albüm ----------

    pub(crate) fn album_page(&mut self, ui: &mut egui::Ui, key: &str) {
        let (page, loading, failed) = {
            let st = self.engine.state.lock().unwrap();
            (st.album_pages.get(key).cloned(), st.pages_loading.contains(key), st.pages_failed.get(key).cloned())
        };
        let lib = self.albums().iter().find(|a| a.key == key).cloned();
        if page.is_none() && lib.is_none() && !loading {
            ui.label(egui::RichText::new(failed.unwrap_or_else(|| "Albüm bulunamadı.".into())).color(self.subtext()));
            return;
        }
        // Servis sayfası geldiyse albümün tamamı; gelmediyse kütüphanedeki parçaları.
        let (name, artist, artist_key, image, tracks, kind) = match (&page, &lib) {
            (Some(p), _) => (p.name.clone(), p.artist.clone(), p.artist_key.clone(), p.image.clone(), p.tracks.clone(), p.kind),
            (None, Some(a)) => {
                let key = a.tracks.first().map(|t| t.artist_key()).unwrap_or_default();
                (a.name.clone(), a.artist.clone(), key, a.cover.clone(), a.tracks.clone(), "Albüm")
            }
            (None, None) => (String::new(), String::new(), String::new(), None, Vec::new(), "Albüm"),
        };
        let total: u64 = tracks.iter().map(|t| t.duration_ms).sum();
        let mut meta = Vec::new();
        if let Some(y) = page.as_ref().and_then(|p| p.year).filter(|y| *y > 0) {
            meta.push(y.to_string());
        }
        meta.push(format!("{} şarkı", tracks.len()));
        if total > 0 {
            meta.push(fmt_long(total));
        }
        let sub = self.subtext();
        egui::ScrollArea::vertical().id_salt(("album", key)).auto_shrink(false).show(ui, |ui| {
            let w = ui.available_width();
            let link = (!artist.is_empty()).then_some(artist.as_str());
            if self.detail_header(ui, kind, &name, link, &meta.join(" • "), image.as_deref(), false) && !artist_key.is_empty() {
                self.go(Route::Artist(artist_key.clone()));
            }
            let playing_this = self.now().track.as_ref().is_some_and(|c| tracks.iter().any(|t| t.key() == c.key()));
            let (play, radio) = self.detail_actions(ui, key, playing_this, !tracks.is_empty());
            if play {
                if playing_this {
                    self.engine.send(Cmd::TogglePlay);
                } else if !tracks.is_empty() {
                    self.play_tracks(tracks.clone(), 0);
                }
            }
            if radio && let Some(t) = tracks.first() {
                self.engine.send(Cmd::StartRadio(t.clone()));
            }
            if page.is_none() {
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    if loading {
                        ui.spinner();
                        ui.label(egui::RichText::new("Albümün tamamı yükleniyor; şimdilik kütüphanendeki parçalar.").color(sub));
                    } else if lib.is_some() {
                        ui.label(egui::RichText::new("Kütüphanendeki parçalar gösteriliyor.").color(sub));
                    }
                });
            }
            // Sütun başlığı: # | Başlık | süre
            let (head, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
            let head = head.shrink2(vec2(12.0, 0.0));
            text(ui, head.left_center() + vec2(26.0, 0.0), Align2::CENTER_CENTER, "#", FontId::proportional(13.0), sub, 30.0);
            text(ui, head.left_center() + vec2(56.0, 0.0), Align2::LEFT_CENTER, "Başlık", FontId::proportional(13.0), sub, 200.0);
            icons::paint(ui.painter(), Rect::from_center_size(head.right_center() - vec2(40.0, 0.0), Vec2::splat(15.0)), Icon::Clock, sub);
            ui.painter().line_segment([head.left_bottom(), head.right_bottom()], egui::Stroke::new(1.0, widgets::with_alpha(sub, 40)));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.set_width(w - 24.0);
                    self.track_rows(ui, "album-parca", &tracks, 0..tracks.len(), false);
                });
            });
            if let Some(p) = &page {
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.vertical(|ui| {
                        if !p.date.is_empty() {
                            ui.label(egui::RichText::new(&p.date).color(sub));
                        }
                        if !p.label.is_empty() {
                            ui.label(egui::RichText::new(format!("℗ {}", p.label)).small().color(sub));
                        }
                    });
                });
            }
            // Sanatçının diğer yayınları (sanatçı sayfası önbellekteyse).
            let more: Vec<AlbumCard> = {
                let st = self.engine.state.lock().unwrap();
                st.artist_pages.get(&artist_key).map(|a| a.albums.iter().chain(a.singles.iter()).filter(|c| page.as_ref().is_none_or(|p| p.id != c.id)).take(12).cloned().collect()).unwrap_or_default()
            };
            if !more.is_empty() {
                if self.detail_section(ui, &format!("{} diskografisi", artist.split(", ").next().unwrap_or(&artist)), Some("Sanatçı sayfası")) {
                    self.go(Route::Artist(artist_key.clone()));
                }
                let cards = self.album_cards_to(&more);
                if let Some(i) = self.card_row(ui, "album-diger", &cards) {
                    let a = more[i].clone();
                    self.open_album_card(&a);
                }
            } else if !artist_key.is_empty() && !artist_key.starts_with("ad:") {
                // Diskografiyi göstermek için sanatçı sayfasını arka planda iste.
                self.engine.send(Cmd::LoadArtist(artist_key.clone()));
            }
            ui.add_space(30.0);
        });
    }

    /// Temanın zemin rengi (seçili çip yazısı gibi ters renkli yerler için).
    fn t_bg(&self) -> Color32 {
        crate::theme::hex(&self.t().bg)
    }
}

#[cfg(test)]
mod tests {
    use super::compact;

    #[test]
    fn compact_counts_use_turkish_units() {
        assert_eq!(compact(950), "950");
        assert_eq!(compact(12_345), "12,3 B");
        assert_eq!(compact(1_234_567), "1,2 Mn");
    }
}
