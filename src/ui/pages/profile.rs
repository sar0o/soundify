//! Profil: iki servisteki hesabın, takipçi/takip sayıları, Spotify'ın "en çok dinlediklerin"i
//! (son 4 hafta / 6 ay / bütün zamanlar), Soundify'daki dinleme istatistiklerin (yerel geçmiş;
//! gizli oturum sayılmaz), herkese açık playlist'lerin, takip ettiğin ve son dinlediğin
//! sanatçılar.

use eframe::egui::{self, Align2, Color32, Rect, Vec2, pos2, vec2};

use super::scroll;
use crate::{
    engine::{Cmd, Conn},
    icons::{self, Icon},
    model::{ListId, Source},
    ui::{
        App, Route,
        data::{fmt_long, grouped},
        ds,
        kit::{
            self, button,
            card::{Art, Card},
            states,
            track::{PlayAs, TrackList},
        },
    },
};

/// En çok dinlenenlerin zaman aralıkları (Spotify'ın adları, görünen ad).
pub(crate) const RANGES: [(&str, &str); 3] = [("SHORT_TERM", "Son 4 hafta"), ("MEDIUM_TERM", "Son 6 ay"), ("LONG_TERM", "Bütün zamanlar")];

impl App {
    pub(crate) fn profile_page(&mut self, ui: &mut egui::Ui) {
        let (name, img) = self.profile();
        let range_id = ui.make_persistent_id("profil-aralik");
        let mut range: usize = ui.data(|d| d.get_temp(range_id)).unwrap_or(0);
        let (me, top, sp, sc, sc_user, followed) = {
            let st = self.engine.state.lock().unwrap();
            (st.me.clone(), st.top_content.get(RANGES[range].0).cloned(), st.spotify.clone(), st.soundcloud.clone(), st.sc_user.clone(), st.followed_artists.clone())
        };
        // Yerel sayılar diskten: birkaç saniyede bir tazelenir.
        let id = ui.make_persistent_id("istatistik-onbellek");
        let t = ui.input(|i| i.time);
        type Cached = (f64, (u32, u64, u32), Vec<(String, String, u32, Option<String>)>);
        let cached: Option<Cached> = ui.data(|d| d.get_temp(id));
        let ((plays, ms, distinct), local_artists) = match cached {
            Some((at, s, a)) if t - at < 5.0 => (s, a),
            _ => {
                let s = self.engine.db.listen_stats().unwrap_or_default();
                let a = self.engine.db.top_artists_by_plays(12).unwrap_or_default();
                ui.data_mut(|d| d.insert_temp(id, (t, s, a.clone())));
                (s, a)
            }
        };
        let (local_top, _, _) = self.tracks_of(&ListId::Top);

        scroll(ui, "profil", |ui| {
            let w = ui.available_width();
            // ---- başlık ----
            let compact = w < 620.0;
            let d = if compact { 132.0 } else { 196.0 };
            let head = kit::space(ui, vec2(w, d + 2.0 * ds::S6));
            kit::round_gradient(ui, head, ds::R_XL, ds::mix(ds::GREEN, ds::BG, 0.62), ds::mix(ds::GREEN, ds::BG, 0.9), true);
            let c = pos2(head.left() + ds::S6 + d / 2.0, head.center().y);
            kit::shadow(ui, Rect::from_center_size(c, Vec2::splat(d)), d / 2.0, 36, [0, 14], Color32::from_black_alpha(140));
            self.person_avatar(ui, img.as_deref(), c, d / 2.0);
            let x = c.x + d / 2.0 + ds::S6;
            let tw = head.right() - x - ds::S6;
            let mut meta = Vec::new();
            if let Some(m) = &me {
                if let Some(n) = m.playlists_total {
                    meta.push(format!("{n} herkese açık playlist"));
                }
                if let Some(n) = m.followers {
                    meta.push(format!("{} takipçi", grouped(n)));
                }
                if let Some(n) = m.following {
                    meta.push(format!("{} takip", grouped(n)));
                }
            }
            kit::text(ui, pos2(x, head.bottom() - ds::S6 - 10.0), Align2::LEFT_CENTER, &meta.join("  •  "), ds::body(), Color32::from_white_alpha(225), tw);
            let px = [72.0, 56.0, 40.0].into_iter().find(|s| kit::galley(ui, &name, crate::fonts::bold(*s), ds::TEXT, f32::INFINITY).size().x <= tw).unwrap_or(34.0);
            let g = kit::galley(ui, &name, crate::fonts::bold(px), ds::TEXT, tw);
            let ny = head.bottom() - ds::S6 - 28.0 - g.size().y;
            ui.painter().galley(pos2(x, ny), g, ds::TEXT);
            kit::text(ui, pos2(x, ny - 4.0), Align2::LEFT_BOTTOM, "Profil", ds::small(), ds::TEXT, tw);

            // ---- hesaplar ----
            ui.add_space(ds::S4);
            let row = kit::space(ui, vec2(w, 40.0));
            let mut ax = row.left();
            let status = |c: &Conn| match c {
                Conn::Ready => ds::GREEN,
                Conn::Connecting => ds::WARN,
                Conn::Failed(_) => ds::DANGER,
            };
            let sc_line = match (&sc_user, me.as_ref().and_then(|m| m.sc_counts)) {
                (Some((u, _)), Some((f, _, l))) => format!("SoundCloud · {u} · {} takipçi · {} beğeni", grouped(f), grouped(l)),
                (Some((u, _)), None) => format!("SoundCloud · {u}"),
                _ => "SoundCloud".into(),
            };
            for (label, col, url, icon) in [
                (format!("Spotify · {name}"), status(&sp), None::<String>, Icon::SpotifyLogo),
                (sc_line, status(&sc), me.as_ref().and_then(|m| m.sc_url.clone()), Icon::SoundCloudLogo),
            ] {
                let gw = kit::galley(ui, &label, ds::body(), ds::TEXT, 420.0).size().x;
                let r = Rect::from_min_size(pos2(ax, row.top()), vec2(gw + 64.0, 40.0));
                let resp = kit::click(ui, r, ("hesap", label.as_str()), &label);
                let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
                ui.painter().rect_filled(r, 20.0, ds::mix(ds::SURFACE, ds::ITEM, hover));
                icons::paint_at(ui.painter(), pos2(r.left() + 20.0, r.center().y), 18.0, icon, if icon == Icon::SpotifyLogo { ds::SPOTIFY } else { ds::SOUNDCLOUD });
                kit::text(ui, pos2(r.left() + 36.0, r.center().y), Align2::LEFT_CENTER, &label, ds::body(), ds::TEXT, gw + 4.0);
                ui.painter().circle_filled(pos2(r.right() - 16.0, r.center().y), 4.0, col);
                if resp.clicked() {
                    match url {
                        Some(u) => ui.ctx().open_url(egui::OpenUrl::new_tab(u)),
                        None => self.go(Route::Settings),
                    }
                }
                ax = r.right() + ds::S2;
            }

            // ---- en çok dinlediklerin (Spotify) ----
            kit::section(ui, "profil-top", "En çok dinlediklerin", None);
            let row = kit::space(ui, vec2(w, 36.0));
            let mut x = row.left();
            for (i, (key, label)) in RANGES.iter().enumerate() {
                let (r, clicked) = button::chip(ui, pos2(x, row.top()), ("aralik", i), label, range == i);
                if clicked {
                    range = i;
                    ui.data_mut(|d| d.insert_temp(range_id, i));
                    self.engine.send(Cmd::LoadMe(key.to_string()));
                }
                x = r.right() + ds::S2;
            }
            kit::text(ui, pos2(x + ds::S3, row.center().y), Align2::LEFT_CENTER, "Spotify'ın senin için hesapladığı", ds::small(), ds::TEXT2, row.right() - x);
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
                    kit::text(ui, r.left_center(), Align2::LEFT_CENTER, "Spotify'a bağlanınca görünür.", ds::body(), ds::TEXT2, w);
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
                            if button::link(ui, r.left_center() + vec2(ds::S4, 0.0), Align2::LEFT_CENTER, "profil-parca-daha", if more { "Daha az göster" } else { "Daha fazla göster" }, ds::title_bold(), ds::TEXT2, 200.0).1 {
                                ui.data_mut(|d| d.insert_temp(more_id, !more));
                            }
                        }
                    }
                }
            }

            // ---- Soundify'daki dinlemelerin ----
            kit::section(ui, "profil-yerel", "Soundify'daki dinlemelerin", None);
            if plays == 0 && local_top.is_empty() {
                states::empty(ui, "ist-bos", Icon::Stats, "Henüz istatistik yok", "En az 30 saniye dinlediğin parçalar sayılır. Gizli oturumdaki dinlemeler yazılmaz.", None);
            } else {
                let tiles = [(grouped(plays as u64), "dinleme", Icon::Headphones), (fmt_long(ms), "toplam süre", Icon::Clock), (grouped(distinct as u64), "farklı parça", Icon::Notes)];
                let row = kit::space(ui, vec2(w, 96.0));
                let tw = ((w - 2.0 * ds::S3) / 3.0).min(260.0);
                for (i, (big, small, icon)) in tiles.iter().enumerate() {
                    let r = Rect::from_min_size(pos2(row.left() + i as f32 * (tw + ds::S3), row.top()), vec2(tw, 96.0));
                    ui.painter().rect_filled(r, ds::R_M, ds::SURFACE);
                    icons::paint_at(ui.painter(), pos2(r.left() + 26.0, r.top() + 28.0), 20.0, *icon, ds::GREEN);
                    kit::text(ui, pos2(r.left() + 16.0, r.bottom() - 34.0), Align2::LEFT_CENTER, big, crate::fonts::bold(24.0), ds::TEXT, tw - 32.0);
                    kit::text(ui, pos2(r.left() + 16.0, r.bottom() - 12.0), Align2::LEFT_BOTTOM, small, ds::small(), ds::TEXT2, tw - 32.0);
                }
                if !local_artists.is_empty() {
                    ui.add_space(ds::S4);
                    let images = self.top_artists();
                    let cards: Vec<Card> = local_artists
                        .iter()
                        .map(|(n, k, p, art)| {
                            let image = images.iter().find(|a| &a.key == k).and_then(|a| a.image.clone()).or_else(|| art.clone());
                            Card::new(n, format!("{p} dinleme"), image).art(Art::Round)
                        })
                        .collect();
                    if let Some((i, o)) = self.card_row(ui, "ist-sanatci", &cards, 140.0)
                        && (o.open || o.play)
                    {
                        if o.play {
                            self.autoplay = Some(local_artists[i].1.clone());
                        }
                        self.go(Route::Artist(local_artists[i].1.clone()));
                    }
                }
                if !local_top.is_empty() {
                    ui.add_space(ds::S3);
                    let tl = TrackList { added: false, ..TrackList::new("ist-parca", PlayAs::List(ListId::Top)) };
                    let rows: Vec<usize> = (0..local_top.len().min(10)).collect();
                    self.track_rows(ui, &tl, &local_top, &rows, None);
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
}
