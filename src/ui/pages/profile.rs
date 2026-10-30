//! Profil: sahne kartında fotoğraf, ad ve takipçi/takip/playlist hapları; iki hesabın kartı;
//! son 30 günün özeti (istatistik sayfasına götürür); Spotify'ın hesapladığı en çok
//! dinlediklerin (son 4 hafta / 6 ay / bütün zamanlar); herkese açık playlist'ler, takip
//! ettiğin ve son dinlediğin sanatçılar.

use eframe::egui::{self, Align2, Rect, Vec2, pos2, vec2};

use super::{Cover, Hero, scroll};
use crate::{
    engine::{Cmd, Conn, ToastKind},
    icons::{self, Icon},
    model::{ListId, Source},
    ui::{
        App, Route,
        data::{compact, fmt_long, grouped},
        ds,
        kit::{
            self, button,
            card::{Art, Card},
            menu, states,
            track::{PlayAs, TrackList},
        },
    },
};

/// En çok dinlenenlerin zaman aralıkları (Spotify'ın adları, görünen ad).
pub(crate) const RANGES: [(&str, &str); 3] = [("SHORT_TERM", "Son 4 hafta"), ("MEDIUM_TERM", "Son 6 ay"), ("LONG_TERM", "Bütün zamanlar")];

/// Son 30 günün özeti: (zaman, toplamlar, en çok dinlenen sanatçı, parça, seri).
type Month = (f64, (u32, u64, u32, u32), Vec<crate::db::StatRow>, Vec<crate::db::StatRow>, u32);

impl App {
    pub(crate) fn profile_page(&mut self, ui: &mut egui::Ui) {
        let (name, img) = self.profile();
        let range_id = ui.make_persistent_id("profil-aralik");
        let mut range: usize = ui.data(|d| d.get_temp(range_id)).unwrap_or(0);
        let (me, top, sp, sc, sc_user, followed) = {
            let st = self.engine.state.lock().unwrap();
            (st.me.clone(), st.top_content.get(RANGES[range].0).cloned(), st.spotify.clone(), st.soundcloud.clone(), st.sc_user.clone(), st.followed_artists.clone())
        };
        // Son 30 gün (yerel kayıt + içe aktarılan geçmiş): birkaç saniyede bir tazelenir.
        let id = ui.make_persistent_id("profil-ay");
        let t = ui.input(|i| i.time);
        let cached: Option<Month> = ui.data(|d| d.get_temp(id));
        let (_, month, m_artists, m_tracks, streak) = match cached {
            Some(c) if t - c.0 < 10.0 => c,
            _ => {
                let since = chrono::Utc::now().timestamp_millis() - 30 * 86_400_000;
                let db = &self.engine.db;
                let days = db.daily_listening(60).unwrap_or_default();
                let streak = super::home::streak_days(&days, chrono::Local::now().date_naive());
                let c: Month = (t, db.stats_totals(since, "").unwrap_or_default(), db.stats_top(0, since, "", 1).unwrap_or_default(), db.stats_top(1, since, "", 1).unwrap_or_default(), streak);
                ui.data_mut(|d| d.insert_temp(id, c.clone()));
                c
            }
        };
        let spotify_user = self.engine.state.lock().unwrap().spotify_user.clone();

        scroll(ui, "profil", |ui| {
            let w = ui.available_width();
            // ---- sahne ----
            let mut chips = Vec::new();
            if let Some(m) = &me {
                if let Some(n) = m.followers {
                    chips.push((Icon::Users, format!("{} takipçi", compact(n))));
                }
                if let Some(n) = m.following {
                    chips.push((Icon::UserCheck, format!("{} takip", compact(n))));
                }
                if let Some(n) = m.playlists_total {
                    chips.push((Icon::Playlist, format!("{n} herkese açık playlist")));
                }
            }
            if let Some((u, _)) = &sc_user {
                chips.push((Icon::SoundCloudLogo, u.clone()));
            }
            let hero = Hero {
                chips,
                playable: false,
                pill: Some(("İstatistiklerin", Icon::Stats, "Ayrıntılı dinleme istatistikleri")),
                ..Hero::new("profil", "Profil", &name, Cover::Round(img.as_deref()))
            };
            let out = self.hero(ui, hero);
            if out.pill {
                self.go(Route::Stats);
            }
            crate::ui::kit::menu::animated(egui::Popup::menu(&out.menu), &out.menu, |ui| {
                if menu::item(ui, Icon::Stats, "İstatistiklerin").clicked() {
                    self.go(Route::Stats);
                    ui.close();
                }
                if menu::item(ui, Icon::Settings, "Hesap ayarları").clicked() {
                    self.go(Route::Settings);
                    ui.close();
                }
                if let Some(user) = &spotify_user
                    && menu::item(ui, Icon::Link, "Spotify profil bağlantısını kopyala").clicked()
                {
                    ui.ctx().copy_text(format!("https://open.spotify.com/user/{user}"));
                    self.engine.notify(ToastKind::Success, "Bağlantı panoya kopyalandı");
                    ui.close();
                }
            });

            // ---- hesaplar ----
            ui.add_space(ds::S2);
            let row = kit::space(ui, vec2(w, 84.0));
            let cw = (w - ds::S4) / 2.0;
            let status = |c: &Conn| match c {
                Conn::Ready => ("bağlı", ds::green()),
                Conn::Connecting => ("bağlanıyor…", ds::warn()),
                Conn::Failed(_) => ("bağlanamadı", ds::danger()),
                Conn::LoggedOut => ("giriş yapılmadı", ds::text3()),
            };
            let sc_line = match (&sc_user, me.as_ref().and_then(|m| m.sc_counts)) {
                (Some((u, _)), Some((f, _, l))) => format!("{u} · {} takipçi · {} beğeni", compact(f), compact(l)),
                (Some((u, _)), None) => u.clone(),
                _ => "Hesap bağlı değil".into(),
            };
            let sp_line = match &me {
                Some(m) => format!("{name} · {} takipçi", m.followers.map(compact).unwrap_or_else(|| "–".into())),
                None => name.clone(),
            };
            for (k, (svc, line, conn, icon, col, url)) in [
                ("Spotify", sp_line, &sp, Icon::SpotifyLogo, ds::spotify(), None::<String>),
                ("SoundCloud", sc_line, &sc, Icon::SoundCloudLogo, ds::soundcloud(), me.as_ref().and_then(|m| m.sc_url.clone())),
            ]
            .into_iter()
            .enumerate()
            {
                let r = Rect::from_min_size(row.min + vec2(k as f32 * (cw + ds::S4), 0.0), vec2(cw, 84.0));
                let resp = kit::click(ui, r, ("hesap", svc), svc);
                let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
                ui.painter().rect_filled(r, ds::R_L, ds::mix(ds::surface(), ds::item(), hv));
                ui.painter().circle_filled(pos2(r.left() + 40.0, r.center().y), 22.0, kit::with_alpha(col, 30));
                icons::paint_at(ui.painter(), pos2(r.left() + 40.0, r.center().y), 24.0, icon, col);
                let (st, dot) = status(conn);
                kit::text(ui, pos2(r.left() + 76.0, r.center().y - 2.0), Align2::LEFT_BOTTOM, svc, ds::title_bold(), ds::text(), cw - 150.0);
                kit::text(ui, pos2(r.left() + 76.0, r.center().y + 2.0), Align2::LEFT_TOP, &line, ds::small(), ds::text2(), cw - 150.0);
                ui.painter().circle_filled(pos2(r.right() - 74.0, r.center().y), 4.0, dot);
                kit::text(ui, pos2(r.right() - 66.0, r.center().y), Align2::LEFT_CENTER, st, ds::tiny(), ds::text2(), 64.0);
                if resp.clicked() {
                    match url {
                        Some(u) => ui.ctx().open_url(egui::OpenUrl::new_tab(u)),
                        None => self.go(Route::Settings),
                    }
                }
            }

            // ---- son 30 gün ----
            if kit::section(ui, "profil-ay", "Son 30 gün", Some("Bütün istatistikler")) {
                self.go(Route::Stats);
            }
            if month.0 == 0 {
                states::empty(ui, "profil-ay-bos", Icon::Stats, "Bu ay henüz dinleme yok", "En az 30 saniye dinlediğin parçalar sayılır. Bütün Spotify geçmişini İstatistikler'den içe aktarabilirsin.", None);
            } else {
                let row = kit::space(ui, vec2(w, 120.0));
                let n = if w > 760.0 { 4 } else { 2 };
                let tw = (w - ds::S3 * (n - 1) as f32) / n as f32;
                let first_artist = m_artists.first();
                let artist_img = first_artist.and_then(|a| self.artist_photo(&a.key, &a.name).or_else(|| a.art.clone()));
                let tiles: Vec<(String, String, Option<String>, Icon, bool)> = vec![
                    (fmt_long(month.1), format!("{} dinleme", grouped(month.0 as u64)), None, Icon::Clock, false),
                    (first_artist.map(|a| a.name.clone()).unwrap_or_default(), "en çok dinlediğin sanatçı".into(), artist_img, Icon::User, true),
                    (m_tracks.first().map(|a| a.name.clone()).unwrap_or_default(), m_tracks.first().map(|a| a.sub.clone()).unwrap_or_default(), m_tracks.first().and_then(|a| a.art.clone()), Icon::Note, false),
                    (if streak > 0 { format!("{streak} gün") } else { "–".into() }, "üst üste dinleme".into(), None, Icon::Fire, false),
                ];
                for (k, (big, small, image, icon, round)) in tiles.into_iter().take(n).enumerate() {
                    let r = Rect::from_min_size(row.min + vec2(k as f32 * (tw + ds::S3), 0.0), vec2(tw, 120.0));
                    let resp = kit::click(ui, r, ("ay-karo", k), &big);
                    let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
                    ui.painter().rect_filled(r, ds::R_L, ds::mix(ds::surface(), ds::item(), hv));
                    match image {
                        Some(u) => {
                            let c = Rect::from_min_size(r.min + Vec2::splat(ds::S4), Vec2::splat(48.0));
                            if round {
                                self.avatar(ui, Some(&u), c.center(), 24.0);
                            } else {
                                self.image(ui, Some(&u), c, ds::R_S, ds::well());
                            }
                        }
                        None => icons::paint_at(ui.painter(), pos2(r.left() + 30.0, r.top() + 32.0), 22.0, icon, ds::green()),
                    }
                    kit::text(ui, pos2(r.left() + ds::S4, r.bottom() - 40.0), Align2::LEFT_CENTER, &big, crate::fonts::bold(19.0), ds::text(), tw - 2.0 * ds::S4);
                    kit::text(ui, pos2(r.left() + ds::S4, r.bottom() - 18.0), Align2::LEFT_CENTER, &small, ds::small(), ds::text2(), tw - 2.0 * ds::S4);
                    if resp.clicked() {
                        self.go(Route::Stats);
                    }
                }
            }

            // ---- Spotify'a göre en çok dinlediklerin ----
            kit::section(ui, "profil-top", "Spotify'a göre en çok dinlediklerin", None);
            let row = kit::space(ui, vec2(w, 40.0));
            let items: Vec<(u8, &str, Option<Icon>)> = RANGES.iter().enumerate().map(|(i, (_, l))| (i as u8, *l, None)).collect();
            if let Some(i) = button::segmented(ui, pos2(row.left(), row.center().y), "profil-aralik", &items, range as u8) {
                range = i as usize;
                ui.data_mut(|d| d.insert_temp(range_id, range));
                self.engine.send(Cmd::LoadMe(RANGES[range].0.to_string()));
            }
            ui.add_space(ds::S3);
            match &top {
                None if matches!(sp, Conn::Ready | Conn::Connecting) => {
                    let r = kit::space(ui, vec2(w, 220.0));
                    for i in 0..((w / 186.0) as usize).max(1) {
                        states::skeleton(ui, Rect::from_center_size(pos2(r.left() + 87.0 + i as f32 * 186.0, r.top() + 87.0), Vec2::splat(150.0)), 75.0);
                    }
                }
                None => {
                    let r = kit::space(ui, vec2(w, 40.0));
                    kit::text(ui, r.left_center(), Align2::LEFT_CENTER, "Spotify'a bağlanınca görünür.", ds::body(), ds::text2(), w);
                }
                Some((artists, tracks)) => {
                    if !artists.is_empty() {
                        let cards: Vec<Card> = artists.iter().enumerate().map(|(i, a)| Card::new(&a.name, format!("{}. sırada", i + 1), a.image.clone()).art(Art::Round)).collect();
                        if let Some((i, o)) = self.card_row(ui, "profil-sanatci", &cards, 150.0)
                            && (o.open || o.play)
                        {
                            if o.play {
                                self.autoplay = Some(artists[i].key.clone());
                            }
                            self.go(Route::Artist(artists[i].key.clone()));
                        }
                    }
                    if !tracks.is_empty() {
                        let more_id = ui.make_persistent_id("profil-parca-daha");
                        let more = ui.data(|d| d.get_temp::<bool>(more_id).unwrap_or(false));
                        ui.add_space(ds::S3);
                        let tl = TrackList { album: true, source_dot: false, ..TrackList::new("profil-parca", PlayAs::Tracks(crate::model::PlayContext::new(crate::model::Context::Tracks, format!("En çok dinlediklerin · {}", RANGES[range].1)))) };
                        let rows: Vec<usize> = (0..if more { tracks.len() } else { tracks.len().min(5) }).collect();
                        self.track_rows(ui, &tl, tracks, &rows, None);
                        if tracks.len() > 5 {
                            let r = kit::space(ui, vec2(w, 36.0));
                            if button::link(ui, r.left_center() + vec2(ds::S4, 0.0), Align2::LEFT_CENTER, "profil-parca-daha", if more { "Daha az göster" } else { "Daha fazla göster" }, ds::title_bold(), ds::text2(), 200.0).1 {
                                ui.data_mut(|d| d.insert_temp(more_id, !more));
                            }
                        }
                    }
                }
            }

            // ---- playlist'ler ve sanatçılar ----
            if let Some(m) = &me
                && !m.public_playlists.is_empty()
            {
                kit::section(ui, "profil-liste", "Herkese açık playlist'lerin", None);
                let cards: Vec<Card> = m.public_playlists.iter().map(|p| Card::new(&p.name, if p.owner.is_empty() { "Spotify".into() } else { p.owner.clone() }, p.image.clone()).source(Source::Spotify)).collect();
                if let Some((i, o)) = self.card_row(ui, "profil-liste", &cards, 150.0) {
                    let id = ListId::Playlist(Source::Spotify, m.public_playlists[i].id.clone());
                    self.list_menu(&o.resp, &id);
                    if o.play {
                        self.play_list(&id);
                    } else if o.open {
                        self.go(Route::List(id));
                    }
                }
            }
            if let Some(f) = followed.filter(|f| !f.is_empty()) {
                if kit::section(ui, "profil-takip", &format!("Takip ettiğin sanatçılar · {}", f.len()), Some("Tümünü göster")) {
                    self.go(Route::Artists);
                }
                self.artist_cards(ui, "profil-takip", &f, true);
            }
            if let Some(m) = &me
                && !m.recent_artists.is_empty()
            {
                kit::section(ui, "profil-son", "Son dinlediğin sanatçılar", None);
                self.artist_cards(ui, "profil-son", &m.recent_artists, true);
            }
        });
    }

    /// Sanatçının bilinen fotoğrafı (sayfası, kütüphane özeti ya da diskteki önbellek).
    pub(crate) fn artist_photo(&self, key: &str, name: &str) -> Option<String> {
        {
            let st = self.engine.state.lock().unwrap();
            if let Some(i) = st.artist_pages.get(key).and_then(|p| p.image.clone()) {
                return Some(i);
            }
            if let Some(i) = st.top_artists.iter().find(|a| a.key == key || a.name.eq_ignore_ascii_case(name)).and_then(|a| a.image.clone()) {
                return Some(i);
            }
        }
        self.engine.db.get(&format!("sanatci:{key}")).ok().flatten()
    }
}
