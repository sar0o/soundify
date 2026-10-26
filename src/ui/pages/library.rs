//! Kütüphane sayfaları: tüm playlist'ler (süzgeçli), Senin için, Albümler, Sanatçılar.

use eframe::egui::{self, Align2, pos2, vec2};

use super::scroll;
use crate::{
    engine::Cmd,
    icons::Icon,
    model::{Context, ListId, PlayContext, Source},
    ui::{
        App, Route, ds,
        kit::{
            self, button,
            card::{Art, Card},
            dialog::Dialog,
            states,
        },
    },
};

impl App {
    pub(crate) fn library_page(&mut self, ui: &mut egui::Ui) {
        let locals = self.locals();
        let playlists = self.playlists();
        let (liked, _, _) = self.tracks_of(&ListId::LikedAll);
        let ctx = self.now().context;
        let playing = |id: &ListId| ctx.as_ref().is_some_and(|c| c.ctx == Context::List(id.clone()));
        scroll(ui, "kutuphane", |ui| {
            let w = ui.available_width();
            ui.add_space(ds::S2);
            let r = kit::space(ui, vec2(w, 40.0));
            kit::text(ui, r.left_center(), Align2::LEFT_CENTER, "Playlist'lerin", ds::h1(), ds::TEXT, w - 200.0);
            let (_, resp) = button::pill(ui, r.right_center(), Align2::RIGHT_CENTER, "kutuphane-yeni", "Yeni playlist", Some(Icon::Plus));
            if resp.clicked() {
                self.dialog = Some(Dialog::new_playlist(self.new_local_name(), Vec::new()));
            }
            ui.add_space(ds::S3);
            let row = kit::space(ui, vec2(w, 36.0));
            let mut x = row.left();
            for (i, label) in ["Tümü", "Soundify", "Spotify", "SoundCloud"].iter().enumerate() {
                let (r, clicked) = button::chip(ui, pos2(x, row.top()), ("kutuphane-cip", i), label, self.library_filter == i as u8);
                if clicked {
                    self.library_filter = i as u8;
                }
                x = r.right() + ds::S2;
            }
            ui.add_space(ds::S4);
            let f = self.library_filter;
            let mut ids = Vec::new();
            let mut cards = Vec::new();
            if f == 0 {
                ids.push(ListId::LikedAll);
                cards.push(Card::new("Beğenilen Şarkılar", format!("{} parça", liked.len()), None).art(Art::Liked).playing(playing(&ListId::LikedAll)));
            }
            if f == 0 || f == 1 {
                for p in &locals {
                    let id = ListId::Local(p.id);
                    cards.push(Card::new(&p.name, format!("Soundify · {} parça", p.len), None).art(Art::Icon(Icon::Playlist)).covers(p.covers.clone()).playing(playing(&id)));
                    ids.push(id);
                }
            }
            for p in playlists.iter().filter(|p| f == 0 || (f == 2 && p.source == Source::Spotify) || (f == 3 && p.source == Source::SoundCloud)) {
                if p.image.is_none() && p.source == Source::Spotify {
                    self.request_art(&p.id);
                }
                let id = ListId::Playlist(p.source, p.id.clone());
                let sub = if p.len > 0 { format!("{} · {} parça", p.source.label(), p.len) } else { p.source.label().to_string() };
                cards.push(Card::new(&p.name, sub, p.image.clone()).source(p.source).playing(playing(&id)));
                ids.push(id);
            }
            if cards.is_empty() {
                let (t, hint) = if f == 1 {
                    ("Henüz Soundify playlist'in yok", "Spotify ve SoundCloud parçalarını aynı listede toplayan karışık playlist'ler oluştur.")
                } else {
                    ("Playlist yok", "Servis bağlandıkça playlist'lerin burada görünür.")
                };
                if states::empty(ui, "kutuphane-bos", Icon::Playlist, t, hint, (f == 1).then_some("Playlist oluştur")) {
                    self.dialog = Some(Dialog::new_playlist(self.new_local_name(), Vec::new()));
                }
                return;
            }
            if let Some((i, o)) = self.card_grid(ui, "kutuphane", &cards, 150.0) {
                self.list_menu(&o.resp, &ids[i]);
                if o.play {
                    self.play_list(&ids[i]);
                } else if o.open {
                    self.go(Route::List(ids[i].clone()));
                }
            }
        });
    }

    pub(crate) fn made_for_you_page(&mut self, ui: &mut egui::Ui) {
        let list = self.made_for_you();
        let ctx = self.now().context;
        scroll(ui, "senin-icin", |ui| {
            self.page_title(ui, "Senin için", Some("Spotify ve SoundCloud'un dinleme alışkanlıklarından ürettiği listeler"));
            if list.is_empty() {
                states::empty(
                    ui,
                    "senin-icin-bos",
                    Icon::Sparkle,
                    "Henüz kişisel liste yok",
                    "Spotify'da kaydettiğin Daily Mix ve Discover Weekly gibi listeler ile SoundCloud'un Daily Drops ve Weekly Wave listeleri burada görünür.",
                    None,
                );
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
            if let Some((i, o)) = self.card_grid(ui, "senin-icin", &cards, 170.0) {
                let id = ListId::Playlist(list[i].source, list[i].id.clone());
                self.list_menu(&o.resp, &id);
                if o.play {
                    self.play_list(&id);
                } else if o.open {
                    self.go(Route::List(id));
                }
            }
        });
    }

    pub(crate) fn albums_page(&mut self, ui: &mut egui::Ui) {
        let albums = self.albums();
        let saved = self.engine.state.lock().unwrap().saved_albums.clone();
        let (_, loading, _) = self.tracks_of(&ListId::LikedAll);
        let tab_id = ui.make_persistent_id("albumler-sekme");
        // 0: Spotify'da kaydettiklerin, 1: beğendiğin parçaların albümleri.
        let mut tab: u8 = ui.data(|d| d.get_temp(tab_id)).unwrap_or(if saved.as_ref().is_some_and(|s| !s.is_empty()) { 0 } else { 1 });
        scroll(ui, "albumler", |ui| {
            self.page_title(ui, "Albümler", None);
            let w = ui.available_width();
            let row = kit::space(ui, vec2(w, 36.0));
            let labels = [
                match &saved {
                    Some(s) => format!("Kaydettiklerin {}", s.len()),
                    None => "Kaydettiklerin".to_string(),
                },
                format!("Beğenilerinden {}", albums.len()),
            ];
            let mut x = row.left();
            for (i, label) in labels.iter().enumerate() {
                let (r, clicked) = button::chip(ui, pos2(x, row.top()), ("albumler-cip", i), label, tab == i as u8);
                if clicked {
                    tab = i as u8;
                    ui.data_mut(|d| d.insert_temp(tab_id, tab));
                }
                x = r.right() + ds::S2;
            }
            let sub = if tab == 0 { "Spotify kütüphanende kayıtlı albümler, en son kaydedilen önce" } else { "Beğendiğin parçaların albümleri, en çok parçası olan önce" };
            kit::text(ui, pos2(x + ds::S3, row.center().y), Align2::LEFT_CENTER, sub, ds::small(), ds::TEXT2, row.right() - x - ds::S3);
            ui.add_space(ds::S4);
            if tab == 0 {
                match &saved {
                    None => states::skeleton_rows(ui, 5),
                    Some(list) if list.is_empty() => {
                        states::empty(ui, "kayitli-bos", Icon::Disc, "Kayıtlı albüm yok", "Bir albüm sayfasında kalbe dokununca Spotify kütüphanene kaydedilir.", None);
                    }
                    Some(list) => {
                        let cards = super::artist::album_cards_with_artist(list);
                        if let Some((i, o)) = self.card_grid(ui, "kayitli-albumler", &cards, 150.0)
                            && (o.open || o.play)
                        {
                            self.open_release(&list[i], o.play);
                        }
                    }
                }
                return;
            }
            if albums.is_empty() {
                if loading {
                    states::skeleton_rows(ui, 5);
                } else {
                    states::empty(ui, "album-bos", Icon::Disc, "Henüz albüm yok", "Beğendiğin parçaların albümleri burada toplanır.", None);
                }
                return;
            }
            let cards: Vec<Card> = albums.iter().take(300).map(|a| Card::new(&a.name, format!("{} · {} parça", a.artist, a.len()), a.cover.clone())).collect();
            if let Some((i, o)) = self.card_grid(ui, "albumler", &cards, 150.0) {
                let a = albums[i].clone();
                if o.play {
                    self.play_tracks(a.tracks(), 0, PlayContext::new(Context::Album(a.key.clone()), a.name.clone()));
                } else if o.open {
                    self.go(Route::Album(a.key));
                }
            }
        });
    }

    pub(crate) fn artists_page(&mut self, ui: &mut egui::Ui) {
        let artists = self.top_artists();
        let followed = self.engine.state.lock().unwrap().followed_artists.clone();
        let missing: Vec<String> = artists.iter().filter(|a| a.image.is_none() && !a.key.starts_with("ad:")).map(|a| a.key.clone()).collect();
        if !missing.is_empty() && self.requested_art.insert("sanatcilar-sayfasi".into()) {
            self.engine.send(Cmd::NeedArtistImages(missing));
        }
        let tab_id = ui.make_persistent_id("sanatcilar-sekme");
        // 0: kütüphanende en çok parçası olanlar, 1: Spotify'da takip ettiklerin.
        let mut tab: u8 = ui.data(|d| d.get_temp(tab_id)).unwrap_or(0);
        scroll(ui, "sanatcilar", |ui| {
            self.page_title(ui, "Sanatçılar", None);
            let w = ui.available_width();
            let row = kit::space(ui, vec2(w, 36.0));
            let labels = [
                format!("Sık dinlediklerin {}", artists.len()),
                match &followed {
                    Some(f) => format!("Takip ettiklerin {}", f.len()),
                    None => "Takip ettiklerin".to_string(),
                },
            ];
            let mut x = row.left();
            for (i, label) in labels.iter().enumerate() {
                let (r, clicked) = button::chip(ui, pos2(x, row.top()), ("sanatci-cip", i), label, tab == i as u8);
                if clicked {
                    tab = i as u8;
                    ui.data_mut(|d| d.insert_temp(tab_id, tab));
                }
                x = r.right() + ds::S2;
            }
            ui.add_space(ds::S4);
            if tab == 1 {
                match &followed {
                    None => states::skeleton_rows(ui, 5),
                    Some(f) if f.is_empty() => {
                        states::empty(ui, "takip-bos", Icon::UserPlus, "Takip ettiğin sanatçı yok", "Bir sanatçı sayfasında “Takip et”e dokununca burada görünür.", None);
                    }
                    Some(f) => self.artist_cards(ui, "takip-edilen", f, false),
                }
                return;
            }
            if artists.is_empty() {
                states::empty(ui, "sanatci-bos", Icon::User, "Henüz sanatçı yok", "Beğendiğin parçaların sanatçıları burada toplanır.", None);
                return;
            }
            let cards: Vec<Card> = artists.iter().map(|a| Card::new(&a.name, format!("{} parça · {}", a.tracks, a.source.label()), a.image.clone()).art(Art::Round)).collect();
            if let Some((i, o)) = self.card_grid(ui, "sanatcilar", &cards, 150.0) {
                let key = artists[i].key.clone();
                if o.play {
                    let tracks = self.artist_tracks(&key);
                    self.play_tracks(tracks, 0, PlayContext::new(Context::Artist(key), artists[i].name.clone()));
                } else if o.open {
                    self.go(Route::Artist(key));
                }
            }
        });
    }
}
