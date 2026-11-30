//! Kütüphane ekranları: "Çalma listeleri" sekmesi (kaynak hapları, sıralama, yeni liste),
//! Albümler, Sanatçılar, Sana özel, Yenilikler. Her biri üstte kolajlı başlık afişi, altında
//! gri hap sekmeler ve büyük kapaklı kart ızgarası.

use eframe::egui::{self, Align2, Rect, pos2, vec2};

use super::kit::{pills, soft_button};
use crate::{
    icons::Icon,
    model::{Context, ListId, PlayContext},
    ui::{
        App, Route, ds,
        kit::{
            self,
            card::{Art, Card},
            dialog::Dialog,
            states,
        },
        pages::{self, library::LIBRARY_SORT_ICONS, library::library_sort_labels},
    },
};

const GRID_ART: f32 = 176.0;

impl App {
    pub(crate) fn chill_library(&mut self, ui: &mut egui::Ui, card: Rect) {
        let f = self.library_filter;
        let sort = self.library_sort;
        let (ids, cards) = self.library_cards(f, sort);
        let covers: Vec<Option<String>> = cards.iter().filter_map(|c| c.image.clone().or_else(|| c.covers.first().cloned())).map(Some).collect();
        let top = self.chill_head(ui, card, t!("kutuphane.playlistlerin"), &pages::n_lists(cards.len()), &covers);
        self.chill_body(ui, card, top, "kutuphane", |app, ui, _| {
            let w = ui.available_width();
            let row = kit::space(ui, vec2(w, 40.0));
            let (pick, _) = pills(ui, row.min, "kutuphane", &[t!("sayfalar.tumu"), "Soundify", "Spotify", "SoundCloud"], f as usize);
            if let Some(i) = pick {
                app.library_filter = i as u8;
            }
            let (nr, new) = soft_button(ui, row.right_center(), Align2::RIGHT_CENTER, "kutuphane-yeni", t!("kutuphane.yeni_playlist"), Some(Icon::Plus));
            if new.clicked() {
                app.dialog = Some(Dialog::new_playlist(app.new_local_name(), Vec::new()));
            }
            let (_, sresp) = soft_button(ui, pos2(nr.left() - ds::S2, row.center().y), Align2::RIGHT_CENTER, "kutuphane-sirala", library_sort_labels()[sort as usize % 4], Some(LIBRARY_SORT_ICONS[sort as usize % 4]));
            app.library_sort_menu(&sresp.on_hover_text(t!("sayfalar.sirala_ipucu")));
            ui.add_space(ds::S5);
            if cards.is_empty() {
                let (t, hint) = if f == 1 { (t!("kutuphane.soundify_yok"), t!("kutuphane.soundify_yok_ipucu")) } else { (t!("kutuphane.playlist_yok"), t!("kutuphane.playlist_yok_ipucu")) };
                if states::empty(ui, "kutuphane-bos", Icon::Playlist, t, hint, (f == 1).then_some(t!("kutuphane.playlist_olustur"))) {
                    app.dialog = Some(Dialog::new_playlist(app.new_local_name(), Vec::new()));
                }
                return;
            }
            if let Some((i, o)) = app.chill_card_grid(ui, "kutuphane", &cards, GRID_ART) {
                app.list_menu(&o.resp, &ids[i]);
                if o.play {
                    app.play_list(&ids[i]);
                } else if o.open {
                    app.go(Route::List(ids[i].clone()));
                }
            }
        });
    }

    pub(crate) fn chill_albums(&mut self, ui: &mut egui::Ui, card: Rect) {
        let albums = self.albums();
        let saved = self.engine.state.lock().unwrap().saved_albums.clone();
        let (_, loading, _) = self.tracks_of(&ListId::LikedAll);
        let tab_id = ui.make_persistent_id("albumler-sekme");
        let mut tab: u8 = ui.data(|d| d.get_temp(tab_id)).unwrap_or(if saved.as_ref().is_some_and(|s| !s.is_empty()) { 0 } else { 1 });
        let covers: Vec<Option<String>> = match (tab, &saved) {
            (0, Some(s)) => s.iter().map(|a| a.image.clone()).collect(),
            _ => albums.iter().map(|a| a.cover.clone()).collect(),
        };
        let n = if tab == 0 { saved.as_ref().map_or(0, |s| s.len()) } else { albums.len() };
        let top = self.chill_head(ui, card, t!("sayfalar.albumler"), &t!("chill.album_sayisi", n = n), &covers);
        self.chill_body(ui, card, top, "albumler", |app, ui, _| {
            let w = ui.available_width();
            let row = kit::space(ui, vec2(w, 40.0));
            let labels = [
                match &saved {
                    Some(s) => t!("kutuphane.kaydettiklerin_n", n = s.len()),
                    None => t!("kutuphane.kaydettiklerin").to_string(),
                },
                t!("kutuphane.begenilerinden_n", n = albums.len()),
            ];
            let (pick, x) = pills(ui, row.min, "albumler", &[labels[0].as_str(), labels[1].as_str()], tab as usize);
            if let Some(i) = pick {
                tab = i as u8;
                ui.data_mut(|d| d.insert_temp(tab_id, tab));
            }
            let sub = if tab == 0 { t!("kutuphane.kayitli_alt") } else { t!("kutuphane.begeni_alt") };
            kit::text(ui, pos2(x + ds::S4, row.center().y), Align2::LEFT_CENTER, sub, ds::body(), ds::text2(), row.right() - x - ds::S4);
            ui.add_space(ds::S5);
            if tab == 0 {
                match &saved {
                    None => states::skeleton_rows(ui, 5),
                    Some(list) if list.is_empty() => {
                        states::empty(ui, "kayitli-bos", Icon::Disc, t!("kutuphane.kayitli_yok"), t!("kutuphane.kayitli_yok_ipucu"), None);
                    }
                    Some(list) => {
                        let cards = pages::artist::album_cards_with_artist(list);
                        if let Some((i, o)) = app.chill_card_grid(ui, "kayitli-albumler", &cards, GRID_ART)
                            && (o.open || o.play)
                        {
                            app.open_release(&list[i], o.play);
                        }
                    }
                }
                return;
            }
            if albums.is_empty() {
                if loading {
                    states::skeleton_rows(ui, 5);
                } else {
                    states::empty(ui, "album-bos", Icon::Disc, t!("kutuphane.album_yok"), t!("kutuphane.album_yok_ipucu"), None);
                }
                return;
            }
            let cards: Vec<Card> = albums.iter().take(300).map(|a| Card::new(&a.name, format!("{} · {}", a.artist, pages::n_tracks(a.len())), a.cover.clone()).artists(a.artist_links(), format!(" · {}", pages::n_tracks(a.len())))).collect();
            if let Some((i, o)) = app.chill_card_grid(ui, "albumler", &cards, GRID_ART) {
                let a = albums[i].clone();
                if o.play {
                    app.play_tracks(a.tracks(), 0, PlayContext::new(Context::Album(a.key.clone()), a.name.clone()));
                } else if o.open {
                    app.go(Route::Album(a.key));
                }
            }
        });
    }

    pub(crate) fn chill_artists(&mut self, ui: &mut egui::Ui, card: Rect) {
        let artists = self.top_artists();
        let followed = self.engine.state.lock().unwrap().followed_artists.clone();
        self.want_artist_images(&artists);
        let tab_id = ui.make_persistent_id("sanatcilar-sekme");
        let mut tab: u8 = ui.data(|d| d.get_temp(tab_id)).unwrap_or(0);
        let covers: Vec<Option<String>> = artists.iter().map(|a| a.image.clone()).collect();
        let top = self.chill_head(ui, card, t!("sayfalar.sanatcilar"), &t!("chill.sanatci_sayisi", n = artists.len()), &covers);
        self.chill_body(ui, card, top, "sanatcilar", |app, ui, _| {
            let w = ui.available_width();
            let row = kit::space(ui, vec2(w, 40.0));
            let labels = [
                t!("kutuphane.sik_dinlediklerin_n", n = artists.len()),
                match &followed {
                    Some(f) => t!("kutuphane.takip_ettiklerin_n", n = f.len()),
                    None => t!("kutuphane.takip_ettiklerin").to_string(),
                },
            ];
            if let (Some(i), _) = pills(ui, row.min, "sanatcilar", &[labels[0].as_str(), labels[1].as_str()], tab as usize) {
                tab = i as u8;
                ui.data_mut(|d| d.insert_temp(tab_id, tab));
            }
            ui.add_space(ds::S5);
            if tab == 1 {
                match &followed {
                    None => states::skeleton_rows(ui, 5),
                    Some(f) if f.is_empty() => {
                        states::empty(ui, "takip-bos", Icon::UserPlus, t!("kutuphane.takip_yok"), t!("kutuphane.takip_yok_ipucu"), None);
                    }
                    Some(f) => app.artist_cards(ui, "takip-edilen", f, false),
                }
                return;
            }
            if artists.is_empty() {
                states::empty(ui, "sanatci-bos", Icon::User, t!("kutuphane.sanatci_yok"), t!("kutuphane.sanatci_yok_ipucu"), None);
                return;
            }
            let cards: Vec<Card> = artists.iter().map(|a| Card::new(&a.name, format!("{} · {}", pages::n_tracks(a.tracks as usize), a.source.label()), a.image.clone()).art(Art::Round)).collect();
            if let Some((i, o)) = app.chill_card_grid(ui, "sanatcilar", &cards, GRID_ART) {
                let key = artists[i].key.clone();
                if o.play {
                    let tracks = app.artist_tracks(&key);
                    app.play_tracks(tracks, 0, PlayContext::new(Context::Artist(key), artists[i].name.clone()));
                } else if o.open {
                    app.go(Route::Artist(key));
                }
            }
        });
    }

    pub(crate) fn chill_made_for_you(&mut self, ui: &mut egui::Ui, card: Rect) {
        let list = self.made_for_you();
        let ctx = self.now().context;
        let covers: Vec<Option<String>> = list.iter().map(|p| p.image.clone()).collect();
        let top = self.chill_head(ui, card, t!("sayfalar.senin_icin"), t!("kutuphane.senin_icin_alt"), &covers);
        self.chill_body(ui, card, top, "senin-icin", |app, ui, _| {
            if list.is_empty() {
                states::empty(ui, "senin-icin-bos", Icon::Sparkle, t!("kutuphane.kisisel_yok"), t!("kutuphane.kisisel_yok_ipucu"), None);
                return;
            }
            let cards: Vec<Card> = list
                .iter()
                .map(|p| {
                    let id = ListId::Playlist(p.source, p.id.clone());
                    let sub = if p.description.is_empty() { p.source.label().to_string() } else { p.description.clone() };
                    Card::new(&p.name, sub, p.image.clone()).source(p.source).playing(ctx.as_ref().is_some_and(|c| c.ctx == Context::List(id)))
                })
                .collect();
            if let Some((i, o)) = app.chill_card_grid(ui, "senin-icin", &cards, GRID_ART) {
                let id = ListId::Playlist(list[i].source, list[i].id.clone());
                app.list_menu(&o.resp, &id);
                if o.play {
                    app.play_list(&id);
                } else if o.open {
                    app.go(Route::List(id));
                }
            }
        });
    }

    pub(crate) fn chill_new_releases(&mut self, ui: &mut egui::Ui, card: Rect) {
        let list = self.new_releases_view();
        let covers: Vec<Option<String>> = match &list {
            Some(Ok(l)) => l.iter().map(|r| r.card.image.clone()).collect(),
            _ => Vec::new(),
        };
        let top = self.chill_head(ui, card, t!("kutuphane.yenilikler"), t!("kutuphane.yenilikler_alt"), &covers);
        self.chill_body(ui, card, top, "yenilikler", |app, ui, _| {
            let list = match list {
                None => {
                    states::skeleton_rows(ui, 6);
                    return;
                }
                Some(Err(e)) => {
                    if states::error(ui, "yenilikler-hata", &e, true) {
                        app.retry_new_releases();
                    }
                    return;
                }
                Some(Ok(l)) => l,
            };
            if list.is_empty() {
                states::empty(ui, "yenilikler-bos", Icon::Bell, t!("kutuphane.yenilik_yok"), t!("kutuphane.yenilik_yok_ipucu"), None);
                return;
            }
            for (title, items) in pages::library::release_groups(&list) {
                if items.is_empty() {
                    continue;
                }
                super::kit::section(ui, ("yenilik", title), title, None);
                let cards: Vec<Card> = items.iter().map(|r| pages::library::release_card(r)).collect();
                if let Some((i, o)) = app.chill_card_grid(ui, &format!("yenilik-{title}"), &cards, GRID_ART)
                    && (o.open || o.play)
                {
                    let c = items[i].card.clone();
                    app.open_release(&c, o.play);
                }
            }
        });
    }
}
