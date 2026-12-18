//! Arama: iki serviste aynı anda. Boşken son aramalar ve göz at kategorileri; yazınca
//! sekmeli sonuçlar (Tümü, Parçalar, Sanatçılar, Albümler, Playlist'ler), kaynak süzgeci,
//! "En iyi sonuç" kartı. Sonuç listesi ↑↓ ve Enter ile gezilir.

use eframe::egui::{self, Align2, Rect, Vec2, pos2, vec2};

use super::scroll;
use crate::{
    icons::{self, Icon},
    model::{ArtistRef, Context, ListId, PlayContext, Source, Track},
    ui::{
        App, Route, ds,
        kit::{
            self, button,
            button::IconButton,
            card::{Art, Card},
            dialog::{Confirmed, Dialog},
            states,
            track::{PlayAs, TrackList},
        },
    },
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tab {
    All,
    Tracks,
    Artists,
    Albums,
    Playlists,
}

impl App {
    pub(crate) fn search_page(&mut self, ui: &mut egui::Ui) {
        if self.shell.rail || ds::phone() {
            // Daraltılmış kenar çubuğunda ve telefonda (kenar çubuğu yok) arama kutusu sayfanın üstünde.
            let w = ui.available_width();
            ui.add_space(ds::S2);
            let r = kit::space(ui, vec2(w.min(460.0), if ds::phone() { 48.0 } else { 44.0 }));
            self.search_field(ui, r);
            ui.add_space(ds::S3);
        }
        let query = self.search.trim().to_string();
        if query.is_empty() {
            return self.search_home(ui);
        }
        let (results, loading) = {
            let st = self.engine.state.lock().unwrap();
            (st.search.clone(), st.search_loading)
        };
        let (tracks, _, err) = self.tracks_of(&ListId::Search);
        let src = self.search_source;
        let keep = |s: Source| src.is_none_or(|x| x == s);
        let shown_tracks: Vec<usize> = (0..tracks.len()).filter(|&i| keep(tracks[i].source)).collect();
        let artists: Vec<ArtistRef> = results.artists.iter().filter(|a| keep(a.source())).cloned().collect();
        let albums: Vec<_> = results.albums.iter().filter(|a| keep(a.source)).cloned().collect();
        let lists: Vec<_> = results.playlists.iter().filter(|p| keep(p.source)).cloned().collect();
        let stale = results.query != query;

        // Sekmeler ve kaynak çipleri
        let w = ui.available_width();
        let bar = kit::space(ui, vec2(w, 44.0));
        let mut x = bar.left();
        for (tab, label) in [(Tab::All, t!("sayfalar.tumu")), (Tab::Tracks, t!("arama.parcalar")), (Tab::Artists, t!("sayfalar.sanatcilar")), (Tab::Albums, t!("sayfalar.albumler")), (Tab::Playlists, t!("sayfalar.playlistler"))] {
            let (r, clicked) = button::chip(ui, pos2(x, bar.top() + 6.0), ("arama-sekme", label), label, self.search_tab == tab);
            if clicked {
                self.search_tab = tab;
            }
            x = r.right() + ds::S2;
        }
        // Kaynak çipleri: yer varsa aynı satırın sağında, yoksa alt satırın solunda.
        let sources = [(None, t!("arama.iki_servis")), (Some(Source::Spotify), "Spotify"), (Some(Source::SoundCloud), "SoundCloud")];
        let widths: f32 = sources.iter().map(|(_, l)| kit::galley(ui, l, ds::body(), ds::text(), 200.0).size().x + 28.0 + ds::S2).sum();
        let (row, mut sx) = if bar.right() - x > widths + ds::S6 { (bar, bar.right() - widths) } else {
            let r = kit::space(ui, vec2(w, 40.0));
            (r, r.left())
        };
        for (val, label) in sources {
            let (r, clicked) = button::chip(ui, pos2(sx, row.top() + if row == bar { 6.0 } else { 0.0 }), ("arama-kaynak", label), label, self.search_source == val);
            if clicked {
                self.search_source = val;
            }
            sx = r.right() + ds::S2;
        }
        ui.add_space(ds::S2);

        let nothing = shown_tracks.is_empty() && artists.is_empty() && albums.is_empty() && lists.is_empty();
        scroll(ui, "arama-sonuc", |ui| {
            if let Some(p) = &results.partial
                && !stale
            {
                let w = ui.available_width();
                let r = kit::space(ui, vec2(w, 26.0));
                icons::paint_at(ui.painter(), pos2(r.left() + 9.0, r.center().y), 15.0, Icon::Info, ds::text2());
                kit::text(ui, pos2(r.left() + 24.0, r.center().y), Align2::LEFT_CENTER, p, ds::small(), ds::text2(), w);
            }
            if stale {
                states::skeleton_rows(ui, 6);
                return;
            }
            if let Some(e) = err
                && nothing
            {
                // Hata kendi başına görünür ("sonuç yok" altına binmesin).
                if kit::states::error(ui, "arama-hata", &t!("arama.basarisiz", hata = e), true) {
                    self.last_search.clear();
                    self.run_search(false);
                }
                return;
            }
            let connecting = {
                let st = self.engine.state.lock().unwrap();
                matches!(st.spotify, crate::engine::Conn::Connecting) || matches!(st.soundcloud, crate::engine::Conn::Connecting)
            };
            if (loading || stale || connecting) && nothing {
                states::skeleton_rows(ui, 6);
                return;
            }
            if nothing {
                states::empty(ui, "arama-bos", Icon::Search, &t!("sayfalar.sonuc_yok", q = query), t!("arama.sonuc_yok_ipucu"), None);
                return;
            }
            let ctx = PlayContext::new(Context::List(ListId::Search), t!("arama.aramasi", q = query));
            let tl = TrackList { added: false, album: true, ..TrackList::new("arama-parcalar", PlayAs::Tracks(ctx)) };
            match self.search_tab {
                Tab::All => {
                    let w = ui.available_width();
                    let wide = w > 760.0;
                    // En iyi sonuç: adı aramayla birebir eşleşen sanatçı, yoksa ilk parça.
                    let top_artist = artists.iter().find(|a| crate::search::Query::new(&query).exact(&a.name)).cloned();
                    if wide {
                        let left_w = (w * 0.4).min(420.0);
                        let few: Vec<usize> = shown_tracks.iter().take(4).cloned().collect();
                        let narrow = TrackList { album: false, ..TrackList::new("arama-parcalar", tl.play.clone()) };
                        // Yükseklik içerikten: sağda başlık + gerçek satır adımıyla parçalar (Chill'de
                        // satırlar daha yüksek), solda kartın kendi içeriği. Sabit 4 × satır
                        // varsayılınca sağ sütun alttaki "Sanatçılar" bölümünün üstüne biniyordu.
                        let gap = ui.spacing().item_spacing.y;
                        let h = best_area_h(few.len(), narrow.row_h() + gap, 36.0 + gap);
                        let area = kit::space(ui, vec2(w, h));
                        let card = Rect::from_min_size(area.min, vec2(left_w, h));
                        self.best_result(ui, card, top_artist.as_ref(), shown_tracks.first().map(|&i| &tracks[i]), &tracks, &shown_tracks);
                        let right = Rect::from_min_max(pos2(card.right() + ds::S6, area.top()), area.max);
                        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(right).layout(egui::Layout::top_down(egui::Align::Min)));
                        child.set_clip_rect(right.intersect(ui.clip_rect()));
                        let r = kit::space(&mut child, vec2(right.width(), 36.0));
                        kit::text(&child, r.left_center(), Align2::LEFT_CENTER, t!("arama.parcalar"), ds::h2(), ds::text(), right.width());
                        self.track_rows(&mut child, &narrow, &tracks, &few, None);
                    } else {
                        kit::section(ui, "parcalar", t!("arama.parcalar"), None);
                        let few: Vec<usize> = shown_tracks.iter().take(5).cloned().collect();
                        self.track_rows(ui, &tl, &tracks, &few, None);
                    }
                    if !artists.is_empty() {
                        if kit::section(ui, "a-sanatci", t!("sayfalar.sanatcilar"), Some(t!("sayfalar.tumunu_goster"))) {
                            self.search_tab = Tab::Artists;
                        }
                        self.artist_cards(ui, "arama-sanatci", &artists, true);
                    }
                    if !albums.is_empty() {
                        if kit::section(ui, "a-album", t!("sayfalar.albumler"), Some(t!("sayfalar.tumunu_goster"))) {
                            self.search_tab = Tab::Albums;
                        }
                        self.album_result_cards(ui, &albums, true);
                    }
                    if !lists.is_empty() {
                        if kit::section(ui, "a-liste", t!("sayfalar.playlistler"), Some(t!("sayfalar.tumunu_goster"))) {
                            self.search_tab = Tab::Playlists;
                        }
                        self.playlist_result_cards(ui, &lists, true);
                    }
                }
                Tab::Tracks => {
                    self.track_header(ui, &tl, false);
                    self.track_rows(ui, &tl, &tracks, &shown_tracks, None);
                }
                Tab::Artists => self.artist_cards(ui, "arama-sanatci-tum", &artists, false),
                Tab::Albums => self.album_result_cards(ui, &albums, false),
                Tab::Playlists => self.playlist_result_cards(ui, &lists, false),
            }
        });
    }

    /// Boş arama: son aramalar + kategoriler.
    fn search_home(&mut self, ui: &mut egui::Ui) {
        scroll(ui, "arama-ana", |ui| {
            if !self.search_history.is_empty() {
                let w = ui.available_width();
                let r = kit::space(ui, vec2(w, 36.0));
                kit::text(ui, r.left_center(), Align2::LEFT_CENTER, t!("arama.son_aramalar"), ds::h2(), ds::text(), w);
                let (_, resp) = button::pill(ui, r.right_center(), Align2::RIGHT_CENTER, "gecmis-temizle", t!("sayfalar.temizle"), None);
                if resp.clicked() {
                    self.dialog = Some(Dialog::confirm(t!("arama.gecmis_sil_baslik"), t!("arama.gecmis_sil_metin"), t!("sayfalar.temizle"), Confirmed::ClearSearchHistory));
                }
                ui.add_space(ds::S2);
                let row = kit::space(ui, vec2(w, 40.0));
                let mut x = row.left();
                let mut pick = None;
                let mut remove = None;
                for (i, h) in self.search_history.iter().enumerate() {
                    let g = kit::galley(ui, h, ds::body(), ds::text(), 220.0);
                    let rect = Rect::from_min_size(pos2(x, row.top()), vec2(g.size().x + 58.0, 36.0));
                    if rect.right() > row.right() {
                        break;
                    }
                    let resp = kit::click(ui, rect, ("gecmis", i), h);
                    ui.painter().rect_filled(rect, 18.0, if resp.hovered() { ds::hover() } else { ds::item() });
                    icons::paint_at(ui.painter(), pos2(rect.left() + 16.0, rect.center().y), 15.0, Icon::History, ds::text2());
                    ui.painter().galley_with_override_text_color(pos2(rect.left() + 30.0, rect.center().y - g.size().y / 2.0), g, ds::text());
                    if resp.clicked() {
                        pick = Some(h.clone());
                    }
                    let x_btn = Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), Vec2::splat(20.0));
                    if IconButton::new(Icon::Close, t!("arama.gecmisten_sil")).id(("gecmis-sil", i)).fg(ds::text3()).glyph(13.0).show(ui, x_btn).clicked() {
                        remove = Some(i);
                    }
                    x = rect.right() + ds::S2;
                }
                if let Some(q) = pick {
                    self.search = q;
                    self.run_search(true);
                }
                if let Some(i) = remove {
                    self.search_history.remove(i);
                    self.save_search_history();
                }
            }
            kit::section(ui, "hepsine-goz-at", t!("arama.hepsine_goz_at"), None);
            self.category_grid(ui);
        });
    }

    /// "En iyi sonuç" kartı: sanatçı ya da parça; tıklayınca açar/çalar.
    fn best_result(&mut self, ui: &egui::Ui, card: Rect, artist: Option<&ArtistRef>, track: Option<&Track>, tracks: &[Track], rows: &[usize]) {
        kit::text(ui, card.left_top() + vec2(0.0, 18.0), Align2::LEFT_CENTER, t!("arama.en_iyi"), ds::h2(), ds::text(), card.width());
        let body = Rect::from_min_max(card.min + vec2(0.0, 44.0), card.max);
        let resp = kit::click(ui, body, "en-iyi", t!("arama.en_iyi"));
        let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
        ui.painter().rect_filled(body, ds::r_m(), ds::mix(ds::surface(), ds::item(), hover));
        let img = Rect::from_min_size(body.min + Vec2::splat(ds::S5), Vec2::splat(96.0));
        let (name, kind, src) = match (artist, track) {
            (Some(a), _) => {
                self.image(ui, a.image.as_deref(), img, 48.0, ds::well());
                (a.name.clone(), t!("sayfalar.sanatci"), a.source())
            }
            (None, Some(t)) => {
                self.image(ui, t.artwork.as_deref(), img, ds::r_s(), ds::well());
                (t.title.clone(), t!("arama.parca"), t.source)
            }
            _ => return,
        };
        let inner_w = body.width() - 2.0 * ds::S5;
        kit::text(ui, pos2(img.left(), img.bottom() + 28.0), Align2::LEFT_CENTER, &name, crate::fonts::bold(28.0), ds::text(), inner_w);
        // Tür hapı ("Sanatçı"/"Parça"): zemin her temada görünür (Chill'de kenar çubuğu rengi
        // saydam; yazı zeminsiz kalıyordu), yazı hapın içinde ortalı ve kısalır.
        let kg = kit::galley(ui, kind, ds::small(), ds::text(), 120.0);
        let chip = Rect::from_min_size(pos2(img.left(), img.bottom() + 52.0), vec2(kg.size().x + 24.0, 26.0));
        let chip_bg = if ds::sidebar().a() < 128 { kit::with_alpha(ds::text(), 20) } else { ds::sidebar() };
        ui.painter().rect_filled(chip, 13.0, chip_bg);
        ui.painter().galley_with_override_text_color(Align2::CENTER_CENTER.anchor_size(chip.center(), kg.size()).min, kg, ds::text());
        ui.painter().circle_filled(pos2(chip.right() + 12.0, chip.center().y), 4.0, ds::source(src));
        kit::text(ui, pos2(chip.right() + 22.0, chip.center().y), Align2::LEFT_CENTER, src.label(), ds::small(), ds::text2(), (body.right() - 80.0 - chip.right() - 22.0).max(40.0));
        let mut play = false;
        if hover > 0.01 {
            play = button::play_fab(ui, body.right_bottom() - vec2(44.0, 44.0), 52.0, "en-iyi-oynat", false, t!("sayfalar.cal")).clicked();
        }
        let q = self.search.clone();
        if play || resp.clicked() {
            self.run_search(true);
            match (artist, track) {
                (Some(a), _) if !play => self.go(Route::Artist(a.key.clone())),
                (Some(a), _) => {
                    self.autoplay = Some(a.key.clone());
                    self.go(Route::Artist(a.key.clone()));
                }
                (None, Some(_)) => {
                    let shown: Vec<Track> = rows.iter().map(|&i| tracks[i].clone()).collect();
                    self.play_tracks(shown, 0, PlayContext::new(Context::List(ListId::Search), t!("arama.aramasi", q = q)));
                }
                _ => {}
            }
        }
    }

    /// Sanatçı kartları (şerit ya da ızgara).
    pub(crate) fn artist_cards(&mut self, ui: &mut egui::Ui, salt: &str, artists: &[ArtistRef], row: bool) {
        let cards: Vec<Card> = artists.iter().map(|a| Card::new(&a.name, format!("{} · {}", t!("sayfalar.sanatci"), a.source().label()), a.image.clone()).art(Art::Round)).collect();
        let hit = if row { self.card_row(ui, salt, &cards, 150.0) } else { self.card_grid(ui, salt, &cards, 150.0) };
        if let Some((i, o)) = hit
            && (o.open || o.play)
        {
            if self.nav.cur == Route::Search {
                self.run_search(true);
            }
            if o.play {
                self.autoplay = Some(artists[i].key.clone());
            }
            self.go(Route::Artist(artists[i].key.clone()));
        }
    }

    fn album_result_cards(&mut self, ui: &mut egui::Ui, albums: &[crate::model::AlbumCard], row: bool) {
        let cards: Vec<Card> = albums
            .iter()
            .map(|a| {
                let sub = match a.year {
                    Some(y) if y > 0 => format!("{y} · {}", a.artist),
                    _ => a.artist.clone(),
                };
                Card::new(&a.name, sub, a.image.clone()).source(a.source).artists(a.artists.clone(), a.year.filter(|y| *y > 0).map(|y| format!(" · {y}")).unwrap_or_default())
            })
            .collect();
        let hit = if row { self.card_row(ui, "arama-album", &cards, 150.0) } else { self.card_grid(ui, "arama-album-tum", &cards, 150.0) };
        if let Some((i, o)) = hit
            && (o.open || o.play)
        {
            self.run_search(true);
            let a = albums[i].clone();
            if o.play {
                self.autoplay = Some(a.id.clone());
            }
            self.open_album_card(&a);
        }
    }

    fn playlist_result_cards(&mut self, ui: &mut egui::Ui, lists: &[crate::model::PlaylistInfo], row: bool) {
        let cards: Vec<Card> = lists.iter().map(|p| Card::new(&p.name, if p.owner.is_empty() { p.source.label().to_string() } else { p.owner.clone() }, p.image.clone()).source(p.source)).collect();
        let hit = if row { self.card_row(ui, "arama-liste", &cards, 150.0) } else { self.card_grid(ui, "arama-liste-tum", &cards, 150.0) };
        if let Some((i, o)) = hit {
            self.playlist_card_menu(&o.resp, &lists[i]);
            if o.open || o.play {
                self.run_search(true);
                let p = &lists[i];
                let id = ListId::Playlist(p.source, p.id.clone());
                if o.play { self.play_list(&id) } else { self.go(Route::List(id)) }
            }
        }
    }

}

/// "En iyi sonuç" kartının içeriği (başlık 44, boşluk, kapak 96, ad, tür hapı, alt boşluk).
const BEST_CARD_H: f32 = 44.0 + ds::S5 + 96.0 + 52.0 + 26.0 + ds::S5;

/// "Tümü" sekmesinin üst bandı: en iyi sonuç kartı ile sağdaki parça listesinin yüksekliği
/// (hangisi uzunsa). `rows`: sağdaki parça sayısı, `pitch`: satır adımı, `head`: başlık.
fn best_area_h(rows: usize, pitch: f32, head: f32) -> f32 {
    (head + rows as f32 * pitch).max(BEST_CARD_H)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sağ sütun (başlık + 4 parça) Chill'in yüksek satırlarında da bandın içinde kalır; kart
    /// içeriği de sığar (sıkı yoğunlukta tür hapı kartın altına taşıyordu).
    #[test]
    fn best_area_fits_rows_and_card() {
        for row_h in [46.0, 52.0, 56.0, 65.0] {
            let pitch = row_h + 4.0;
            let h = best_area_h(4, pitch, 40.0);
            assert!(h >= 40.0 + 4.0 * pitch, "{row_h}: parçalar taşar");
            assert!(h >= BEST_CARD_H, "{row_h}: kart içeriği taşar");
        }
        assert_eq!(best_area_h(0, 60.0, 40.0), BEST_CARD_H);
    }
}
