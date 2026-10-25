//! Ana sayfa (referans düzeni): "Senin için" büyük kartları, "Kısayollar" (son çalınan
//! listeler, albümler, radyolar), sık dinlenen sanatçılar, son beğenilenler, albümler ve
//! SoundCloud'un keşif rafı. Hepsi gerçek veriden; boş raf gösterilmez.

use eframe::egui::{self, Rect, Vec2, vec2};

use super::scroll;
use crate::{
    engine::{Cmd, Conn},
    icons::Icon,
    model::{Context, ListId, PlayContext, Source},
    ui::{
        App, Route,
        data::context_route,
        ds,
        kit::{
            self,
            card::{Art, Card},
            states,
        },
    },
};

const HERO: f32 = 300.0;

impl App {
    pub(crate) fn home_page(&mut self, ui: &mut egui::Ui) {
        let mfy = self.made_for_you();
        let (connecting, offline) = {
            let st = self.engine.state.lock().unwrap();
            let c = |x: &Conn| matches!(x, Conn::Connecting);
            let f = |x: &Conn| matches!(x, Conn::Failed(_));
            (c(&st.spotify) || c(&st.soundcloud), f(&st.spotify) && f(&st.soundcloud))
        };
        let recent_ctx = self.engine.state.lock().unwrap().recent_contexts.clone();
        // Bağlam kaydı olmayan eski geçmiş için: son çalınan parçaların albümleri.
        let recent_albums: Vec<crate::model::Track> = if recent_ctx.len() < 8 {
            let (recent, _, _) = self.tracks_of(&ListId::Recent);
            let mut seen = std::collections::HashSet::new();
            recent.into_iter().filter(|t| t.is_loaded() && t.artwork.is_some() && seen.insert(format!("{}|{}", t.album, t.artist))).take(10 - recent_ctx.len()).collect()
        } else {
            Vec::new()
        };
        let artists = self.top_artists();
        let (liked, liked_loading, _) = self.tracks_of(&ListId::LikedAll);
        let albums = self.albums();
        let sc_shelf = self.engine.state.lock().unwrap().sc_shelves.first().cloned();
        let ctx_now = self.now().context;

        scroll(ui, "ana-sayfa", |ui| {
            // ---- Senin için ----
            let (title, cards, ids): (&str, Vec<Card>, Vec<ListId>) = if !mfy.is_empty() {
                let cards = mfy
                    .iter()
                    .map(|p| {
                        let desc = if p.description.is_empty() { format!("{} için hazırlandı", p.source.label()) } else { p.description.clone() };
                        Card::new(&p.name, desc, p.image.clone()).source(p.source).playing(self.ctx_is(&ctx_now, &Context::List(ListId::Playlist(p.source, p.id.clone()))))
                    })
                    .collect();
                ("Senin için", cards, mfy.iter().map(|p| ListId::Playlist(p.source, p.id.clone())).collect())
            } else {
                // Servis henüz kişisel liste üretmediyse: kütüphanenin öne çıkanları.
                let mut cards = vec![Card::new("Beğenilen Şarkılar", format!("{} parça · iki servis", liked.len()), None).art(Art::Liked).playing(self.ctx_is(&ctx_now, &Context::List(ListId::LikedAll)))];
                let mut ids = vec![ListId::LikedAll];
                for p in self.locals().into_iter().take(4) {
                    let id = ListId::Local(p.id);
                    cards.push(Card::new(&p.name, format!("Soundify · {} parça", p.len), None).art(Art::Icon(Icon::Playlist)).covers(p.covers).playing(self.ctx_is(&ctx_now, &Context::List(id.clone()))));
                    ids.push(id);
                }
                for p in self.playlists().into_iter().filter(|p| p.image.is_some()).take(6) {
                    let id = ListId::Playlist(p.source, p.id.clone());
                    cards.push(Card::new(&p.name, p.source.label(), p.image.clone()).source(p.source).playing(self.ctx_is(&ctx_now, &Context::List(id.clone()))));
                    ids.push(id);
                }
                ("Kütüphanen", cards, ids)
            };
            let w = ui.available_width();
            ui.add_space(ds::S2);
            let r = kit::space(ui, vec2(w, 40.0));
            kit::text(ui, r.left_center(), egui::Align2::LEFT_CENTER, title, ds::h1(), ds::TEXT, w);
            ui.add_space(ds::S3);
            let hero = (w * 0.30).clamp(220.0, HERO);
            let size = vec2(hero + 16.0, hero + 76.0);
            let row = kit::space(ui, vec2(w, size.y));
            if cards.len() <= 1 && connecting {
                for i in 0..4 {
                    let r = Rect::from_min_size(row.min + vec2(i as f32 * (size.x + ds::S5), 0.0), size);
                    if r.right() <= row.right() {
                        states::skeleton(ui, r, ds::R_XL);
                    }
                }
            } else {
                let mut act = None;
                kit::hscroll(ui, row, "senin-icin", |ui| {
                    for (i, c) in cards.iter().enumerate() {
                        let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        ui.add_space(ds::S5);
                        let o = self.hero_card(ui, r, ("senin-icin", i), c);
                        self.list_menu(&o.resp, &ids[i]);
                        if o.open || o.play {
                            act = Some((i, o.play));
                        }
                    }
                });
                if let Some((i, play)) = act {
                    if play { self.play_list(&ids[i]) } else { self.go(Route::List(ids[i].clone())) }
                }
            }

            // ---- Kısayollar: son çalınan bağlamlar, eksikse son parçaların albümleri ----
            if !recent_ctx.is_empty() || !recent_albums.is_empty() {
                kit::section(ui, "kisayollar", "Kısayollar", None);
                let mut cards: Vec<Card> = recent_ctx
                    .iter()
                    .map(|(c, t)| {
                        let (art, image, sub) = self.context_card_art(c, t.artwork.clone());
                        Card::new(&c.name, sub, image).art(art).playing(self.ctx_is(&ctx_now, &c.ctx))
                    })
                    .collect();
                cards.extend(recent_albums.iter().map(|t| {
                    let title = if t.album.is_empty() { t.title.clone() } else { t.album.clone() };
                    Card::new(title, t.artist.clone(), t.artwork.clone()).source(t.source)
                }));
                let hit = self.card_row(ui, "kisayol", &cards, 168.0);
                if let Some((i, o)) = hit.as_ref().map(|(i, o)| (*i, (o.open, o.play)))
                    && i < recent_ctx.len()
                {
                    let (c, t) = recent_ctx[i].clone();
                    if o.1 {
                        self.play_context(&c, t);
                    } else if o.0 {
                        match context_route(&c.ctx) {
                            Some(r) => self.go(r),
                            None => self.play_context(&c, t),
                        }
                    }
                } else if let Some((i, o)) = hit {
                    let t = recent_albums[i - recent_ctx.len()].clone();
                    let spotify_album = t.source == Source::Spotify && !t.album.is_empty();
                    if o.play {
                        if spotify_album {
                            self.autoplay = Some(format!("parca:{}", t.id));
                            self.go(Route::Album(format!("parca:{}", t.id)));
                        } else {
                            self.play_tracks(vec![t.clone()], 0, PlayContext::new(Context::Tracks, t.title.clone()));
                        }
                    } else if o.open {
                        if spotify_album { self.go(Route::Album(format!("parca:{}", t.id))) } else { self.go(Route::Artist(t.artist_key())) }
                    }
                }
            }

            // ---- Sık dinlediğin sanatçılar ----
            if !artists.is_empty() {
                if kit::section(ui, "sanatcilar", "Sık dinlediğin sanatçılar", Some("Tümünü göster")) {
                    self.go(Route::Artists);
                }
                let cards: Vec<Card> = artists.iter().take(12).map(|a| Card::new(&a.name, format!("{} parça", a.tracks), a.image.clone()).art(Art::Round)).collect();
                if let Some((i, o)) = self.card_row(ui, "sanatci", &cards, 150.0) {
                    let key = artists[i].key.clone();
                    if o.play {
                        let tracks = self.artist_tracks(&key);
                        self.play_tracks(tracks, 0, PlayContext::new(Context::Artist(key), artists[i].name.clone()));
                    } else if o.open {
                        self.go(Route::Artist(key));
                    }
                }
            }

            // ---- Son beğendiklerin ----
            if !liked.is_empty() {
                if kit::section(ui, "begeni", "Son beğendiklerin", Some("Tümünü göster")) {
                    self.go(Route::List(ListId::LikedAll));
                }
                let top: Vec<_> = liked.iter().take(12).cloned().collect();
                self.want_meta(top.iter());
                let cards: Vec<Card> = top
                    .iter()
                    .map(|t| Card::new(if t.is_loaded() { t.title.as_str() } else { "…" }, t.artist.clone(), t.artwork.clone()).source(t.source))
                    .collect();
                if let Some((i, o)) = self.card_row(ui, "son-begeni", &cards, 150.0)
                    && (o.open || o.play)
                {
                    self.engine.send(Cmd::PlayFrom(ListId::LikedAll, i));
                }
            } else if liked_loading {
                kit::section(ui, "begeni-y", "Son beğendiklerin", None);
                let w = ui.available_width();
                let r = kit::space(ui, vec2(w, 220.0));
                for i in 0..6 {
                    let c = Rect::from_min_size(r.min + vec2(i as f32 * 190.0, 0.0), Vec2::splat(174.0));
                    if c.right() < r.right() {
                        states::skeleton(ui, c, ds::R_M);
                    }
                }
            }

            // ---- Albümler ----
            if !albums.is_empty() {
                if kit::section(ui, "albumler", "Kütüphanendeki albümler", Some("Tümünü göster")) {
                    self.go(Route::Albums);
                }
                let cards: Vec<Card> = albums.iter().take(12).map(|a| Card::new(&a.name, &a.artist, a.cover.clone())).collect();
                if let Some((i, o)) = self.card_row(ui, "album", &cards, 150.0) {
                    let a = albums[i].clone();
                    if o.play {
                        self.play_tracks(a.tracks.clone(), 0, PlayContext::new(Context::Album(a.key.clone()), a.name.clone()));
                    } else if o.open {
                        self.go(Route::Album(a.key));
                    }
                }
            }

            // ---- SoundCloud keşif ----
            if let Some(shelf) = sc_shelf {
                kit::section(ui, "sc-raf", &format!("SoundCloud · {}", shelf.title), None);
                let cards: Vec<Card> = shelf.playlists.iter().map(|p| Card::new(&p.name, if p.owner.is_empty() { "SoundCloud".into() } else { p.owner.clone() }, p.image.clone()).source(Source::SoundCloud)).collect();
                if let Some((i, o)) = self.card_row(ui, "sc-raf", &cards, 150.0) {
                    let id = ListId::Playlist(Source::SoundCloud, shelf.playlists[i].id.clone());
                    if o.play { self.play_list(&id) } else if o.open { self.go(Route::List(id)) }
                }
            }

            if offline && liked.is_empty() && mfy.is_empty() && kit::states::empty(
                ui,
                "ana-bos",
                Icon::Cloud,
                "Servislere bağlanılamadı",
                "Spotify ve SoundCloud bağlantısı kurulamadı. Hesap durumunu Ayarlar'da görebilirsin.",
                Some("Ayarlar'ı aç"),
            ) {
                self.go(Route::Settings);
            }
        });
    }

    fn ctx_is(&self, now: &Option<PlayContext>, c: &Context) -> bool {
        now.as_ref().is_some_and(|n| &n.ctx == c)
    }

    /// Kısayol kartının görseli ve alt yazısı (bağlamın türüne göre).
    fn context_card_art(&self, c: &PlayContext, sample: Option<String>) -> (Art, Option<String>, String) {
        match &c.ctx {
            Context::List(ListId::LikedAll | ListId::Liked(_)) => (Art::Liked, None, "Playlist".into()),
            Context::List(ListId::Local(id)) => {
                let p = self.locals().into_iter().find(|p| p.id == *id);
                let cover = p.as_ref().and_then(|p| p.covers.first().cloned()).or(sample);
                (Art::Square, cover, "Soundify playlist'i".into())
            }
            Context::List(ListId::Playlist(_, pid)) => {
                let img = self.playlists().into_iter().find(|p| &p.id == pid).and_then(|p| p.image).or(sample);
                (Art::Square, img, "Playlist".into())
            }
            Context::List(ListId::Chart(..)) => (Art::Square, sample, "SoundCloud listesi".into()),
            Context::Album(_) => (Art::Square, sample, "Albüm".into()),
            Context::Artist(k) => {
                let img = self.top_artists().into_iter().find(|a| &a.key == k).and_then(|a| a.image).or(sample);
                (Art::Round, img, "Sanatçı".into())
            }
            Context::Radio(..) => (Art::Square, sample, "Radyo".into()),
            _ => (Art::Square, sample, String::new()),
        }
    }

    /// Kısayolu çal: liste ise listeyi, radyo ise radyoyu, albüm/sanatçıyı sayfası yüklenince.
    pub(crate) fn play_context(&mut self, c: &PlayContext, sample: crate::model::Track) {
        if self.is_context(&c.ctx) {
            self.engine.send(Cmd::TogglePlay);
            return;
        }
        match &c.ctx {
            Context::List(id) => self.play_list(id),
            Context::Radio(..) => self.engine.send(Cmd::StartRadio(sample)),
            Context::Album(k) => {
                self.autoplay = Some(k.clone());
                self.go(Route::Album(k.clone()));
            }
            Context::Artist(k) => {
                self.autoplay = Some(k.clone());
                self.go(Route::Artist(k.clone()));
            }
            Context::Tracks => self.play_tracks(vec![sample], 0, c.clone()),
        }
    }
}
