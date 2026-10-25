//! Sanatçı sayfası (Spotify ve SoundCloud): kapak bandı, dinleyici/takipçi, çal/karıştır,
//! takip et, radyo; popüler parçalar, beğendiklerin, son yüklenenler, diskografi, sanatçının
//! playlist'leri, benzer sanatçılar ve hakkında. Servis sayfası gelmezse kütüphanedekiler.

use eframe::egui::{self, Align2, Color32, Rect, Vec2, pos2, vec2};

use super::scroll;
use crate::{
    engine::{Cmd, ToastKind},
    icons::Icon,
    model::{AlbumCard, Context, ListId, PlayContext, Source},
    ui::{
        App, Route,
        data::compact,
        ds,
        kit::{
            self, button,
            card::{Art, Card},
            menu, states,
            track::{PlayAs, TrackList},
        },
    },
};

impl App {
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
        let source = page.as_ref().map(|p| p.source).or(info.as_ref().map(|a| a.source)).unwrap_or(if key.starts_with("sc-user:") { Source::SoundCloud } else { Source::Spotify });
        let portrait = page.as_ref().and_then(|p| p.image.clone()).or_else(|| info.as_ref().and_then(|a| a.image.clone()));
        let banner = page.as_ref().and_then(|p| p.banner.clone()).or_else(|| portrait.clone());
        let top = page.as_ref().map(|p| p.top.clone()).unwrap_or_default();
        let playable = if top.is_empty() { liked.clone() } else { top.clone() };
        let ctx = PlayContext::new(Context::Artist(key.to_string()), name.clone());
        let this_ctx = self.is_context(&ctx.ctx);
        let playing = this_ctx && self.now().playing;
        // Başka sayfadan "çal" ile gelindi: parçalar hazır olunca çal.
        if self.autoplay.as_deref() == Some(key) && !playable.is_empty() {
            self.autoplay = None;
            self.play_tracks(playable.clone(), 0, ctx.clone());
        }

        scroll(ui, ("sanatci", key), |ui| {
            let w = ui.available_width();
            // Başlık bandı: görsel tam genişlik, alttan kararan; üstünde büyük ad.
            let head = kit::space(ui, vec2(w, if w < 620.0 { 220.0 } else { 300.0 }));
            self.image(ui, banner.as_deref(), head, ds::R_L, ds::SURFACE);
            kit::round_gradient(ui, head, ds::R_L, Color32::from_black_alpha(10), Color32::from_black_alpha(200), true);
            // Alttan yukarı: bilgi satırı, büyük ad, kaynak rozeti (çakışmasın diye ad galerinin
            // gerçek yüksekliğine göre).
            let big = if kit::galley(ui, &name, crate::fonts::bold(72.0), Color32::WHITE, f32::INFINITY).size().x < w - 60.0 { 72.0 } else { 44.0 };
            let name_g = kit::galley(ui, &name, crate::fonts::bold(big), Color32::WHITE, w - 48.0);
            let name_bottom = head.bottom() - 34.0;
            let name_top = name_bottom - name_g.size().y;
            ui.painter().galley(pos2(head.left() + 24.0, name_top), name_g, Color32::WHITE);
            let badge = format!("{} sanatçısı", source.label());
            ui.painter().circle_filled(pos2(head.left() + 30.0, name_top - 6.0), 5.0, ds::source(source));
            kit::text(ui, pos2(head.left() + 42.0, name_top - 6.0), Align2::LEFT_CENTER, &badge, ds::small(), Color32::WHITE, w);
            let mut meta = Vec::new();
            if let Some(m) = page.as_ref().and_then(|p| p.monthly) {
                meta.push(format!("{} aylık dinleyici", compact(m)));
            }
            if let Some(f) = page.as_ref().and_then(|p| p.followers) {
                meta.push(format!("{} takipçi", compact(f)));
            }
            if !liked.is_empty() {
                meta.push(format!("Kütüphanende {} parça", liked.len()));
            }
            kit::text(ui, pos2(head.left() + 26.0, head.bottom() - 22.0), Align2::LEFT_CENTER, &meta.join("  •  "), ds::body(), Color32::from_white_alpha(225), w - 52.0);

            let (play, shuffle, rest) = self.action_bar(ui, key, playing, !playable.is_empty());
            if play {
                if this_ctx { self.engine.send(Cmd::TogglePlay) } else { self.play_tracks(playable.clone(), 0, ctx.clone()) }
            }
            if shuffle && !playable.is_empty() {
                if !self.now().shuffle {
                    self.engine.send(Cmd::ToggleShuffle);
                }
                let start = rand::random_range(0..playable.len());
                self.play_tracks(playable.clone(), start, ctx.clone());
            }
            // Takip et (Spotify), profili aç (SoundCloud: takip web'de), radyo.
            let mut x = rest.left();
            if let Some(p) = &page {
                match (p.source, p.following) {
                    (Source::Spotify, Some(f)) => {
                        let (r, resp) = button::pill(ui, pos2(x, rest.center().y), Align2::LEFT_CENTER, ("takip", key), if f { "Takip ediliyor" } else { "Takip et" }, if f { Some(Icon::Check) } else { None });
                        if resp.clicked() {
                            self.engine.send(Cmd::FollowArtist(key.to_string(), !f));
                        }
                        x = r.right() + ds::S3;
                    }
                    (Source::SoundCloud, _) => {
                        if let Some(url) = &p.url {
                            let (r, resp) = button::pill(ui, pos2(x, rest.center().y), Align2::LEFT_CENTER, ("sc-profil", key), "SoundCloud'da aç", Some(Icon::External));
                            if resp.clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                            }
                            x = r.right() + ds::S3;
                        }
                    }
                    _ => {}
                }
            }
            if let Some(seed) = playable.first() {
                let (r, resp) = button::pill(ui, pos2(x, rest.center().y), Align2::LEFT_CENTER, ("radyo", key), "Radyo", Some(Icon::Radio));
                if resp.on_hover_text("Bu sanatçıya benzer parçalarla istasyon").clicked() {
                    self.engine.send(Cmd::StartRadio(seed.clone()));
                }
                x = r.right() + ds::S2;
            }
            if let Some(url) = page.as_ref().and_then(|p| p.url.clone()) {
                let m = Rect::from_center_size(pos2(x + 20.0, rest.center().y), Vec2::splat(36.0));
                let resp = button::IconButton::new(Icon::Dots, "Diğer seçenekler").id(("sanatci-menu", key)).glyph(24.0).show(ui, m);
                egui::Popup::menu(&resp).show(|ui| {
                    if menu::item(ui, Icon::Link, "Bağlantıyı kopyala").clicked() {
                        ui.ctx().copy_text(url.clone());
                        self.engine.notify(ToastKind::Success, "Bağlantı panoya kopyalandı");
                        ui.close();
                    }
                    if menu::item(ui, Icon::External, "Tarayıcıda aç").clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(&url));
                        ui.close();
                    }
                });
            }

            if page.is_none() {
                if loading {
                    states::skeleton_rows(ui, 5);
                } else if let Some(e) = &failed {
                    if !key.starts_with("ad:") && kit::states::error(ui, "sanatci-hata", &format!("Sanatçı sayfası alınamadı: {e}"), true) {
                        self.retry_page(key);
                    }
                } else if key.starts_with("ad:") && liked.is_empty() {
                    states::empty(ui, "sanatci-yok", Icon::User, "Sanatçı bulunamadı", "Bu sanatçının servis sayfası yok.", None);
                }
            }

            // Popüler: 5 parça, "Daha fazla göster" ile 10.
            if !top.is_empty() {
                kit::section(ui, "populer", "Popüler", None);
                let more_id = ui.make_persistent_id(("populer-daha", key));
                let more = ui.data(|d| d.get_temp::<bool>(more_id).unwrap_or(false));
                let n = if more { top.len() } else { top.len().min(5) };
                let tl = TrackList { album: false, source_dot: false, ..TrackList::new(format!("populer-{key}"), PlayAs::Tracks(ctx.clone())) };
                let rows: Vec<usize> = (0..n).collect();
                self.track_rows(ui, &tl, &top, &rows, None);
                if top.len() > 5 {
                    let r = kit::space(ui, vec2(w, 34.0));
                    let label = if more { "Daha az göster" } else { "Daha fazla göster" };
                    let (_, clicked) = button::link(ui, r.left_center() + vec2(ds::S4, 0.0), Align2::LEFT_CENTER, ("populer-daha", key), label, ds::title_bold(), ds::TEXT2, 200.0);
                    if clicked {
                        ui.data_mut(|d| d.insert_temp(more_id, !more));
                    }
                }
            }
            // Kütüphanendeki parçaları (iki servis).
            if !liked.is_empty() {
                let all_id = ui.make_persistent_id(("begeni-tum", key));
                let all = ui.data(|d| d.get_temp::<bool>(all_id).unwrap_or(false));
                let label = (liked.len() > 5).then_some(if all { "Daha az göster" } else { "Tümünü göster" });
                if kit::section(ui, "begenilen", &format!("Beğendiğin {} parça", liked.len()), label) {
                    ui.data_mut(|d| d.insert_temp(all_id, !all));
                }
                let n = if all { liked.len() } else { liked.len().min(5) };
                let tl = TrackList::new(format!("begeni-{key}"), PlayAs::Tracks(PlayContext::new(Context::Artist(key.to_string()), name.clone())));
                let rows: Vec<usize> = (0..n).collect();
                self.track_rows(ui, &tl, &liked, &rows, None);
            }
            let Some(p) = page else { return };
            if !p.latest.is_empty() {
                kit::section(ui, "son-yuklenen", "Son yüklenenler", None);
                let tl = TrackList { album: false, source_dot: false, ..TrackList::new(format!("son-{key}"), PlayAs::Tracks(ctx.clone())) };
                let rows: Vec<usize> = (0..p.latest.len().min(5)).collect();
                self.track_rows(ui, &tl, &p.latest, &rows, None);
            }
            // Diskografi: sekmeli.
            if !p.albums.is_empty() || !p.singles.is_empty() {
                kit::section(ui, "diskografi", "Diskografi", None);
                let tab_id = ui.make_persistent_id(("disko-sekme", key));
                let mut tab = ui.data(|d| d.get_temp::<usize>(tab_id).unwrap_or(if p.albums.is_empty() { 1 } else { 0 }));
                let second = if p.source == Source::SoundCloud { "Playlist'ler" } else { "Single'lar ve EP'ler" };
                let row = kit::space(ui, vec2(w, 40.0));
                let mut x = row.left();
                for (i, (label, n)) in [("Albümler", p.albums.len()), (second, p.singles.len())].iter().enumerate() {
                    if *n == 0 {
                        continue;
                    }
                    let (r, clicked) = button::chip(ui, pos2(x, row.top()), ("disko", key, i), label, tab == i);
                    if clicked {
                        tab = i;
                        ui.data_mut(|d| d.insert_temp(tab_id, i));
                    }
                    x = r.right() + ds::S2;
                }
                ui.add_space(ds::S2);
                let list = if tab == 0 { &p.albums } else { &p.singles };
                let cards = album_cards(list);
                if let Some((i, o)) = self.card_row(ui, &format!("disko{tab}"), &cards, 160.0)
                    && (o.open || o.play)
                {
                    let a = list[i].clone();
                    if o.play {
                        self.autoplay = Some(a.id.clone());
                    }
                    self.open_album_card(&a);
                }
            }
            if !p.playlists.is_empty() {
                kit::section(ui, "sanatci-liste", &format!("{} ile ilgili playlist'ler", p.name), None);
                let cards: Vec<Card> = p.playlists.iter().map(|x| Card::new(&x.name, if x.owner.is_empty() { "Spotify".into() } else { x.owner.clone() }, x.image.clone())).collect();
                if let Some((i, o)) = self.card_row(ui, "sanatci-liste", &cards, 160.0) {
                    let id = ListId::Playlist(p.playlists[i].source, p.playlists[i].id.clone());
                    self.list_menu(&o.resp, &id);
                    if o.play {
                        self.play_list(&id);
                    } else if o.open {
                        self.go(Route::List(id));
                    }
                }
            }
            if !p.related.is_empty() {
                kit::section(ui, "benzer", "Hayranlar bunları da dinliyor", None);
                self.artist_cards(ui, "benzer", &p.related, true);
            }
            if !p.bio.trim().is_empty() || p.followers.is_some() {
                kit::section(ui, "hakkinda", "Hakkında", None);
                let card = kit::space(ui, vec2(w.min(860.0), 220.0));
                ui.painter().rect_filled(card, ds::R_M, ds::SURFACE);
                let im = Rect::from_min_size(card.min + Vec2::splat(ds::S5), Vec2::splat(180.0));
                self.image(ui, portrait.as_deref(), im, 90.0, ds::BOX);
                let tx = im.right() + ds::S6;
                let mut y = card.top() + 34.0;
                for line in [p.monthly.map(|m| format!("{} aylık dinleyici", compact(m))), p.followers.map(|f| format!("{} takipçi", compact(f)))].into_iter().flatten() {
                    kit::text(ui, pos2(tx, y), Align2::LEFT_CENTER, &line, ds::title_bold(), ds::TEXT, card.right() - tx - 20.0);
                    y += 26.0;
                }
                let bio = if p.bio.trim().is_empty() { "Biyografi yok.".to_string() } else { p.bio.trim().to_string() };
                kit::text_wrapped(ui, pos2(tx, y), &bio, ds::body(), ds::TEXT2, card.right() - tx - ds::S6, ((card.bottom() - y - 16.0) / 20.0) as usize);
            }
        });
    }

    /// Yayın kartı açılınca: Spotify albüm sayfası, SoundCloud playlist (albüm) listesi.
    pub(crate) fn open_album_card(&mut self, a: &AlbumCard) {
        match a.source {
            Source::Spotify => self.go(Route::Album(a.id.clone())),
            Source::SoundCloud => {
                let id = ListId::Playlist(Source::SoundCloud, a.id.clone());
                if self.autoplay.as_deref() == Some(a.id.as_str()) {
                    self.autoplay = None;
                    self.play_list(&id);
                }
                self.go(Route::List(id));
            }
        }
    }
}

pub(crate) fn album_cards(cards: &[AlbumCard]) -> Vec<Card> {
    cards
        .iter()
        .map(|a| {
            let sub = match a.year {
                Some(y) if y > 0 => format!("{y} · {}", a.kind),
                _ => a.kind.to_string(),
            };
            Card::new(&a.name, sub, a.image.clone()).art(Art::Square)
        })
        .collect()
}
