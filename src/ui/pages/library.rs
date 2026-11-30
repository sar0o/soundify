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
        scroll(ui, "kutuphane", |ui| {
            let w = ui.available_width();
            // Telefonda başlık ve "Yeni playlist" üst çubukta.
            if !ds::phone() {
                ui.add_space(ds::S2);
                let r = kit::space(ui, vec2(w, 40.0));
                kit::text(ui, r.left_center(), Align2::LEFT_CENTER, t!("kutuphane.playlistlerin"), ds::h1(), ds::text(), w - 200.0);
                let (_, resp) = button::pill(ui, r.right_center(), Align2::RIGHT_CENTER, "kutuphane-yeni", t!("kutuphane.yeni_playlist"), Some(Icon::Plus));
                if resp.clicked() {
                    self.dialog = Some(Dialog::new_playlist(self.new_local_name(), Vec::new()));
                }
                ui.add_space(ds::S3);
            }
            let row = kit::space(ui, vec2(w, 36.0));
            let mut x = row.left();
            for (i, label) in [t!("sayfalar.tumu"), "Soundify", "Spotify", "SoundCloud"].iter().enumerate() {
                let (r, clicked) = button::chip(ui, pos2(x, row.top()), ("kutuphane-cip", i), label, self.library_filter == i as u8);
                if clicked {
                    self.library_filter = i as u8;
                }
                x = r.right() + ds::S2;
            }
            // Sıralama: son çalınan (varsayılan), eklenme sırası, alfabetik, parça sayısı.
            // Sabitlenenler hep önde. Kenar çubuğu da aynı ayarı izler.
            let sort = self.library_sort;
            let labels = library_sort_labels();
            // Çiplerin yanına sığmıyorsa (dar ekran) bir alt satırda, sola yaslı.
            let pill_w = kit::galley(ui, labels[sort as usize % 4], ds::title_bold(), ds::text(), 260.0).size().x + 54.0;
            let at = if x + ds::S2 + pill_w <= row.right() {
                (pos2(row.right(), row.center().y), Align2::RIGHT_CENTER)
            } else {
                ui.add_space(ds::S2);
                let r2 = kit::space(ui, vec2(w, 36.0));
                (r2.left_center(), Align2::LEFT_CENTER)
            };
            // Her seçeneğin kendi simgesi (hepsi aynı ok simgesiydi).
            let icons = LIBRARY_SORT_ICONS;
            let (_, sresp) = button::pill(ui, at.0, at.1, "kutuphane-sirala", labels[sort as usize % 4], Some(icons[sort as usize % 4]));
            let sresp = sresp.on_hover_text(t!("sayfalar.sirala_ipucu"));
            self.library_sort_menu(&sresp);
            ui.add_space(ds::S4);
            let f = self.library_filter;
            // Telefonda kenar çubuğu yok: albümler ve sanatçılar sayfalarına iki hap.
            if ds::phone() {
                let row = kit::space(ui, vec2(w, 40.0));
                let (r1, a) = button::pill(ui, row.left_center(), Align2::LEFT_CENTER, "kutuphane-albumler", t!("sayfalar.albumler"), Some(Icon::Disc));
                let (_, b) = button::pill(ui, pos2(r1.right() + ds::S2, row.center().y), Align2::LEFT_CENTER, "kutuphane-sanatcilar", t!("sayfalar.sanatcilar"), Some(Icon::User));
                if a.clicked() {
                    self.go(Route::Albums);
                }
                if b.clicked() {
                    self.go(Route::Artists);
                }
                ui.add_space(ds::S3);
            }
            let (ids, cards) = self.library_cards(f, sort);
            if cards.is_empty() {
                let (t, hint) = if f == 1 {
                    (t!("kutuphane.soundify_yok"), t!("kutuphane.soundify_yok_ipucu"))
                } else {
                    (t!("kutuphane.playlist_yok"), t!("kutuphane.playlist_yok_ipucu"))
                };
                if states::empty(ui, "kutuphane-bos", Icon::Playlist, t, hint, (f == 1).then_some(t!("kutuphane.playlist_olustur"))) {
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
            self.page_title(ui, t!("sayfalar.senin_icin"), Some(t!("kutuphane.senin_icin_alt")));
            if list.is_empty() {
                states::empty(
                    ui,
                    "senin-icin-bos",
                    Icon::Sparkle,
                    t!("kutuphane.kisisel_yok"),
                    t!("kutuphane.kisisel_yok_ipucu"),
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
            self.page_title(ui, t!("sayfalar.albumler"), None);
            let w = ui.available_width();
            let row = kit::space(ui, vec2(w, 36.0));
            let labels = [
                match &saved {
                    Some(s) => t!("kutuphane.kaydettiklerin_n", n = s.len()),
                    None => t!("kutuphane.kaydettiklerin").to_string(),
                },
                t!("kutuphane.begenilerinden_n", n = albums.len()),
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
            let sub = if tab == 0 { t!("kutuphane.kayitli_alt") } else { t!("kutuphane.begeni_alt") };
            kit::text(ui, pos2(x + ds::S3, row.center().y), Align2::LEFT_CENTER, sub, ds::small(), ds::text2(), row.right() - x - ds::S3);
            ui.add_space(ds::S4);
            if tab == 0 {
                match &saved {
                    None => states::skeleton_rows(ui, 5),
                    Some(list) if list.is_empty() => {
                        states::empty(ui, "kayitli-bos", Icon::Disc, t!("kutuphane.kayitli_yok"), t!("kutuphane.kayitli_yok_ipucu"), None);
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
                    states::empty(ui, "album-bos", Icon::Disc, t!("kutuphane.album_yok"), t!("kutuphane.album_yok_ipucu"), None);
                }
                return;
            }
            let cards: Vec<Card> = albums.iter().take(300).map(|a| Card::new(&a.name, format!("{} · {}", a.artist, super::n_tracks(a.len())), a.cover.clone()).artists(a.artist_links(), format!(" · {}", super::n_tracks(a.len())))).collect();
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
        self.want_artist_images(&artists);
        let tab_id = ui.make_persistent_id("sanatcilar-sekme");
        // 0: kütüphanende en çok parçası olanlar, 1: Spotify'da takip ettiklerin.
        let mut tab: u8 = ui.data(|d| d.get_temp(tab_id)).unwrap_or(0);
        scroll(ui, "sanatcilar", |ui| {
            self.page_title(ui, t!("sayfalar.sanatcilar"), None);
            let w = ui.available_width();
            let row = kit::space(ui, vec2(w, 36.0));
            let labels = [
                t!("kutuphane.sik_dinlediklerin_n", n = artists.len()),
                match &followed {
                    Some(f) => t!("kutuphane.takip_ettiklerin_n", n = f.len()),
                    None => t!("kutuphane.takip_ettiklerin").to_string(),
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
                        states::empty(ui, "takip-bos", Icon::UserPlus, t!("kutuphane.takip_yok"), t!("kutuphane.takip_yok_ipucu"), None);
                    }
                    Some(f) => self.artist_cards(ui, "takip-edilen", f, false),
                }
                return;
            }
            if artists.is_empty() {
                states::empty(ui, "sanatci-bos", Icon::User, t!("kutuphane.sanatci_yok"), t!("kutuphane.sanatci_yok_ipucu"), None);
                return;
            }
            let cards: Vec<Card> = artists.iter().map(|a| Card::new(&a.name, format!("{} · {}", super::n_tracks(a.tracks as usize), a.source.label()), a.image.clone()).art(Art::Round)).collect();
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

impl App {
    /// Yenilikler: takip ettiğin Spotify sanatçılarının son dört ayda çıkardıkları, en yeni
    /// önce; "Bu hafta", "Bu ay", "Daha önce" diye gruplu.
    pub(crate) fn new_releases_page(&mut self, ui: &mut egui::Ui) {
        let list = self.new_releases_view();
        scroll(ui, "yenilikler", |ui| {
            self.page_title(ui, t!("kutuphane.yenilikler"), Some(t!("kutuphane.yenilikler_alt")));
            let list = match list {
                None => {
                    states::skeleton_rows(ui, 6);
                    return;
                }
                Some(Err(e)) => {
                    if states::error(ui, "yenilikler-hata", &e, true) {
                        self.retry_new_releases();
                    }
                    return;
                }
                Some(Ok(l)) => l,
            };
            if list.is_empty() {
                states::empty(ui, "yenilikler-bos", Icon::Bell, t!("kutuphane.yenilik_yok"), t!("kutuphane.yenilik_yok_ipucu"), None);
                return;
            }
            for (title, items) in release_groups(&list) {
                if items.is_empty() {
                    continue;
                }
                kit::section(ui, &format!("yenilik-{title}"), title, None);
                let cards: Vec<Card> = items.iter().map(|r| release_card(r)).collect();
                if let Some((i, o)) = self.card_grid(ui, &format!("yenilik-izgara-{title}"), &cards, 160.0)
                    && (o.open || o.play)
                {
                    let card = items[i].card.clone();
                    self.open_release(&card, o.play);
                }
            }
        });
    }

    /// Yenilikler (iki tema): bir kez istenir; açılınca "görüldü" yazılır (kenar çubuğundaki
    /// nokta söner).
    pub(crate) fn new_releases_view(&mut self) -> Option<Result<Vec<crate::model::NewRelease>, String>> {
        let (list, loading) = {
            let st = self.engine.state.lock().unwrap();
            (st.new_releases.clone(), st.new_releases_loading)
        };
        if list.is_none() && !loading && self.requested_pages.insert("yenilikler".into()) {
            self.engine.send(Cmd::LoadNewReleases);
        }
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        if self.engine.db.get("yenilikler_goruldu").ok().flatten().as_deref() != Some(today.as_str()) {
            let _ = self.engine.db.set("yenilikler_goruldu", &today);
        }
        list
    }

    pub(crate) fn retry_new_releases(&mut self) {
        self.requested_pages.remove("yenilikler");
        self.engine.state.lock().unwrap().new_releases = None;
    }

    /// Fotoğrafı olmayan sanatçıların görsellerini bir kez iste.
    pub(crate) fn want_artist_images(&mut self, artists: &[crate::model::ArtistInfo]) {
        let missing: Vec<String> = artists.iter().filter(|a| a.image.is_none() && !a.key.starts_with("ad:")).map(|a| a.key.clone()).collect();
        if !missing.is_empty() && self.requested_art.insert("sanatcilar-sayfasi".into()) {
            self.engine.send(Cmd::NeedArtistImages(missing));
        }
    }

    /// Kenar çubuğunda "Yenilikler"in yanında nokta: bugün bakılmadıysa ve son bir haftada yayın varsa.
    pub(crate) fn new_releases_badge(&self) -> bool {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        if self.engine.db.get("yenilikler_goruldu").ok().flatten().as_deref() == Some(today.as_str()) {
            return false;
        }
        let week = (chrono::Local::now() - chrono::Duration::days(7)).format("%Y-%m-%d").to_string();
        matches!(&self.engine.state.lock().unwrap().new_releases, Some(Ok(l)) if l.iter().any(|r| r.day >= week))
    }
}

/// Kütüphane sıralamasının adları (kv `kutuphane_sira`: 0 özel, 1 alfabetik, 2 parça sayısı, 3 son çalınan).
pub(crate) fn library_sort_labels() -> [&'static str; 4] {
    [t!("sayfalar.ozel_sira"), t!("kutuphane.alfabetik"), t!("kutuphane.parca_sayisi"), t!("kutuphane.son_calinan")]
}

pub(crate) const LIBRARY_SORT_ICONS: [Icon; 4] = [Icon::Rows, Icon::Note, Icon::Stack, Icon::History];

impl App {
    /// Kütüphane kartları (iki tema): `filter` 0 tümü / 1 Soundify / 2 Spotify / 3 SoundCloud;
    /// Beğenilenler başta, sabitlenenler önde, gerisi `sort` sırasıyla.
    pub(crate) fn library_cards(&mut self, f: u8, sort: u8) -> (Vec<ListId>, Vec<Card>) {
        let locals = self.locals();
        let playlists = self.playlists();
        let (liked, _, _) = self.tracks_of(&ListId::LikedAll);
        let ctx = self.now().context;
        let playing = |id: &ListId| ctx.as_ref().is_some_and(|c| c.ctx == Context::List(id.clone()));
        let mut ids = Vec::new();
        let mut cards = Vec::new();
        if f == 0 {
            ids.push(ListId::LikedAll);
            cards.push(Card::new(t!("kutuphane.begenilen_sarkilar"), super::n_tracks(liked.len()), None).art(Art::Liked).playing(playing(&ListId::LikedAll)));
        }
        if f == 0 || f == 1 {
            for p in &locals {
                let id = ListId::Local(p.id);
                cards.push(Card::new(&p.name, format!("Soundify · {}", super::n_tracks(p.len)), None).art(Art::Icon(Icon::Playlist)).covers(p.covers.clone()).playing(playing(&id)));
                ids.push(id);
            }
        }
        for p in playlists.iter().filter(|p| f == 0 || (f == 2 && p.source == Source::Spotify) || (f == 3 && p.source == Source::SoundCloud)) {
            if p.image.is_none() && p.source == Source::Spotify {
                self.request_art(&p.id);
            }
            let id = ListId::Playlist(p.source, p.id.clone());
            let sub = if p.len > 0 { format!("{} · {}", p.source.label(), super::n_tracks(p.len as usize)) } else { p.source.label().to_string() };
            cards.push(Card::new(&p.name, sub, p.image.clone()).source(p.source).playing(playing(&id)));
            ids.push(id);
        }
        if cards.is_empty() {
            return (ids, cards);
        }
        // Sırala: beğenilenler başta kalır; sabitlenenler (sabitleme sırasıyla) önde.
        let start = usize::from(f == 0);
        let mut order: Vec<usize> = (start..cards.len()).collect();
        let name = |i: usize| cards[i].title.to_lowercase();
        match sort {
            1 => order.sort_by_key(|&i| name(i)),
            2 => order.sort_by_key(|&i| std::cmp::Reverse(cards[i].subtitle.split(" · ").last().and_then(|s| s.split(' ').next()).and_then(|n| n.parse::<u32>().ok()).unwrap_or(0))),
            3 => {
                // Son çalınan önde: çalma geçmişindeki bağlam sırası (içinde olmayanlar kendi
                // sırasıyla arkada).
                let recents = self.engine.state.lock().unwrap().recent_contexts.clone();
                let rrank = |lid: &ListId| recents.iter().position(|(c, _)| matches!(&c.ctx, crate::model::Context::List(l) if l == lid)).unwrap_or(usize::MAX);
                order.sort_by_key(|&i| rrank(&ids[i]));
            }
            _ => {}
        }
        let pin_rank = |i: usize| App::cover_key(&ids[i]).and_then(|k| self.pinned.iter().position(|p| *p == k)).unwrap_or(usize::MAX);
        order.sort_by_key(|&i| pin_rank(i));
        let order: Vec<usize> = (0..start).chain(order).collect();
        let ids: Vec<ListId> = order.iter().map(|&i| ids[i].clone()).collect();
        let cards: Vec<Card> = order
            .iter()
            .map(|&i| {
                let c = cards[i].clone();
                if pin_rank(i) != usize::MAX { c.pinned(true) } else { c }
            })
            .collect();
        (ids, cards)
    }

    /// Kütüphane sıralama menüsü (seçim kv `kutuphane_sira`'ya yazılır; kenar çubuğu da izler).
    pub(crate) fn library_sort_menu(&mut self, resp: &egui::Response) {
        let sort = self.library_sort;
        let labels = library_sort_labels();
        kit::menu::popup_menu(resp, egui::RectAlign::BOTTOM_END, |ui| {
            for (i, l) in labels.iter().enumerate() {
                if kit::menu::item(ui, if i as u8 == sort { Icon::Check } else { LIBRARY_SORT_ICONS[i] }, l).clicked() {
                    self.library_sort = i as u8;
                    let _ = self.engine.db.set("kutuphane_sira", &i.to_string());
                    ui.close();
                }
            }
        });
    }
}

/// Yenilikler grupları: bu hafta, bu ay, daha önce.
pub(crate) fn release_groups(list: &[crate::model::NewRelease]) -> [(&'static str, Vec<&crate::model::NewRelease>); 3] {
    let day = |n: i64| (chrono::Local::now() - chrono::Duration::days(n)).format("%Y-%m-%d").to_string();
    let (week, month) = (day(7), day(31));
    [
        (t!("kutuphane.bu_hafta"), list.iter().filter(|r| r.day >= week).collect()),
        (t!("kutuphane.bu_ay"), list.iter().filter(|r| r.day < week && r.day >= month).collect()),
        (t!("kutuphane.daha_once"), list.iter().filter(|r| r.day < month).collect()),
    ]
}

/// Yenilik kartı: ad, tıklanabilir sanatçılar · tür · tarih.
pub(crate) fn release_card(r: &crate::model::NewRelease) -> Card {
    let links = if r.card.artists.is_empty() { vec![(r.artist_name.clone(), r.artist_key.clone())] } else { r.card.artists.clone() };
    Card::new(&r.card.name, format!("{} · {} · {}", r.artist_name, super::artist::kind_label(r.card.kind), r.card.date), r.card.image.clone())
        .art(Art::Square)
        .source(Source::Spotify)
        .artists(links, format!(" · {} · {}", super::artist::kind_label(r.card.kind), r.card.date))
}
