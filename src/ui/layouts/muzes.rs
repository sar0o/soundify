//! "Muzes" — design/refs/4-muzes.webp'nin birebir karşılığı.
//! Mor geçişli kenar çubuğu (logo, gezinme, Playlists, Radio), üst sekmeler + arama hapı,
//! tam genişlikte mor kahraman bant (dev daire, büyük başlık, karusel noktaları),
//! selamlı sanatçı kartları, renkli "Recently played" kartları, dalga formlu oynatıcı.

use eframe::egui::{self, Align2, Color32, FontId, Rect, Vec2, pos2, vec2};

use super::PopStyle;

use crate::{
    engine::Cmd,
    fonts::bold,
    icons::{self, Icon},
    model::{ListId, Source, Track, fmt_duration},
    queue::Repeat,
    ui::{
        App, Route,
        chrome::LIGHTS,
        data::{fmt_long, greeting},
        widgets::{self, click, text},
    },
};

const SIDE_W: f32 = 250.0;
const TOP_H: f32 = 96.0;
const PLAYER_H: f32 = 92.0;

const BG: Color32 = Color32::from_rgb(30, 33, 64);
const SIDE_TOP: Color32 = Color32::from_rgb(43, 29, 79);
const SIDE_BOT: Color32 = Color32::from_rgb(23, 24, 49);
const PILL: Color32 = Color32::from_rgb(42, 45, 79);
const WHITE: Color32 = Color32::WHITE;
const GRAY: Color32 = Color32::from_rgb(169, 171, 201);
const PURPLE: Color32 = Color32::from_rgb(123, 43, 196);
const PURPLE_L: Color32 = Color32::from_rgb(150, 70, 216);

/// Kahraman bandında gösterilecek öğe.
struct Hero {
    kicker: &'static str,
    title: String,
    line: String,
    meta: String,
    image: Option<String>,
    route: Route,
    play: Option<ListId>,
}

impl App {
    pub(crate) fn layout_muzes(&mut self, ui: &mut egui::Ui, screen: Rect) {
        ui.painter().rect_filled(screen, 0.0, BG);
        let side = Rect::from_min_max(screen.min, pos2(screen.left() + SIDE_W, screen.bottom() - PLAYER_H));
        let main = Rect::from_min_max(pos2(side.right(), screen.top()), pos2(screen.right(), screen.bottom() - PLAYER_H));
        let player = Rect::from_min_max(pos2(screen.left(), screen.bottom() - PLAYER_H), screen.max);
        self.drag_strip(ui, Rect::from_min_max(main.min, pos2(main.right() - 360.0, main.top() + TOP_H)));
        self.drag_strip(ui, Rect::from_min_max(side.min, pos2(side.right(), side.top() + 30.0)));
        self.muzes_side(ui, side);
        self.muzes_top(ui, Rect::from_min_max(main.min, pos2(main.right(), main.top() + TOP_H)));
        let body = Rect::from_min_max(pos2(main.left(), main.top() + TOP_H), main.max);
        if self.nav.cur == Route::Home {
            self.muzes_home(ui, body);
        } else {
            self.content(ui, body.shrink2(vec2(34.0, 10.0)));
        }
        self.muzes_player(ui, player);
        self.window_buttons(ui, screen.right_top(), GRAY);
    }

    fn muzes_side(&mut self, ui: &mut egui::Ui, side: Rect) {
        let split = side.top() + 300.0;
        widgets::vgradient(ui, Rect::from_min_max(side.min, pos2(side.right(), split)), SIDE_TOP, Color32::from_rgb(33, 26, 64));
        ui.painter().rect_filled(Rect::from_min_max(pos2(side.left(), split), side.max), 0.0, SIDE_BOT);
        let x = side.left() + 34.0;
        text(ui, pos2(x, side.top() + LIGHTS.y.max(10.0) + 36.0), Align2::LEFT_CENTER, "Soundify", bold(34.0), WHITE, side.width());
        let cur = self.nav.cur.clone();
        let mut go = None;
        let mut y = side.top() + LIGHTS.y.max(10.0) + 108.0;
        for (route, icon, label) in [(Route::Home, Icon::Home, "Ana sayfa"), (Route::Search, Icon::Search, "Ara"), (Route::Library, Icon::Library, "Kütüphane")] {
            let row = Rect::from_min_size(pos2(x - 14.0, y - 16.0), vec2(side.width() - 40.0, 32.0));
            let resp = click(ui, row, ("muzes-nav", label));
            let sel = cur == route;
            if sel {
                ui.painter().circle_filled(pos2(x - 12.0, y), 2.5, WHITE);
            }
            icons::paint(ui.painter(), Rect::from_center_size(pos2(x + 9.0, y), Vec2::splat(18.0)), icon, if sel || resp.hovered() { WHITE } else { GRAY });
            text(ui, pos2(x + 28.0, y), Align2::LEFT_CENTER, label, FontId::proportional(16.0), if sel || resp.hovered() { WHITE } else { Color32::from_rgb(220, 220, 236) }, 160.0);
            if resp.clicked() {
                if route == Route::Search {
                    self.search_focus = true;
                }
                go = Some(route);
            }
            y += 46.0;
        }

        // Alt bölüm: Playlists + Radio, kendi içinde kayar.
        let lower = Rect::from_min_max(pos2(side.left() + 30.0, split + 18.0), pos2(side.right() - 6.0, side.bottom() - 10.0));
        let playlists = self.playlists();
        let locals = self.locals();
        let artists = self.top_artists();
        let mut radio = None;
        let clicked = widgets::vscroll(ui, lower, "muzes-alt", |ui| {
            let w = lower.width() - 16.0;
            let mut clicked: Option<Route> = None;
            let (r, _) = widgets::alloc(ui, vec2(w, 30.0));
            text(ui, r.left_center(), Align2::LEFT_CENTER, "Playlist'ler", FontId::proportional(14.0), GRAY, w);
            let (r, resp) = widgets::alloc(ui, vec2(w, 40.0));
            ui.painter().rect_filled(Rect::from_center_size(pos2(r.left() + 9.0, r.center().y), Vec2::splat(18.0)), 3.0, Color32::from_rgb(60, 62, 96));
            icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 9.0, r.center().y), Vec2::splat(13.0)), Icon::Plus, WHITE);
            text(ui, pos2(r.left() + 28.0, r.center().y), Align2::LEFT_CENTER, "Playlist oluştur", FontId::proportional(15.5), WHITE, w);
            if resp.clicked() {
                let name = self.new_local_name();
                self.engine.send(Cmd::CreateLocal { name, add: vec![] });
                clicked = Some(Route::Library);
            }
            let (r, resp) = widgets::alloc(ui, vec2(w, 38.0));
            icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 9.0, r.center().y), Vec2::splat(18.0)), Icon::Heart, WHITE);
            text(ui, pos2(r.left() + 28.0, r.center().y), Align2::LEFT_CENTER, "Beğenilen şarkılar", FontId::proportional(15.5), WHITE, w);
            if resp.clicked() {
                clicked = Some(Route::List(ListId::Liked(Source::Spotify)));
            }
            let names: Vec<(Route, String)> = locals
                .iter()
                .map(|p| (Route::List(ListId::Local(p.id)), p.name.clone()))
                .chain(std::iter::once((Route::List(ListId::Liked(Source::SoundCloud)), "SoundCloud beğenileri".to_string())))
                .chain(playlists.iter().map(|p| (Route::List(ListId::Playlist(p.source, p.id.clone())), p.name.clone())))
                .collect();
            for (route, name) in &names {
                let (r, resp) = widgets::alloc(ui, vec2(w, 36.0));
                let col = if cur == *route || resp.hovered() { WHITE } else { Color32::from_rgb(214, 214, 230) };
                text(ui, r.left_center(), Align2::LEFT_CENTER, name, FontId::proportional(15.0), col, w - 6.0);
                if resp.clicked() {
                    clicked = Some(route.clone());
                }
            }
            ui.add_space(14.0);
            let (r, _) = widgets::alloc(ui, vec2(w, 30.0));
            text(ui, r.left_center(), Align2::LEFT_CENTER, "Radyo", FontId::proportional(14.0), GRAY, w);
            for (i, a) in artists.iter().take(8).enumerate() {
                let (r, resp) = widgets::alloc(ui, vec2(w, 50.0));
                self.avatar(ui, a.image.as_deref(), pos2(r.left() + 17.0, r.center().y), 17.0, PILL);
                text(ui, pos2(r.left() + 46.0, r.center().y), Align2::LEFT_CENTER, &a.name, FontId::proportional(15.5), if resp.hovered() { WHITE } else { Color32::from_rgb(220, 220, 236) }, w - 50.0);
                if resp.on_hover_text("Bu sanatçıdan radyo").clicked() {
                    radio = Some(i);
                }
            }
            clicked
        });
        if let Some(i) = radio
            && let Some(t) = self.artist_tracks(&artists[i].key).first().cloned()
        {
            self.engine.send(Cmd::StartRadio(t));
        }
        if let Some(r) = clicked.or(go) {
            self.go(r);
        }
    }

    fn muzes_top(&mut self, ui: &mut egui::Ui, top: Rect) {
        let cy = top.center().y + 4.0;
        let mut x = top.left() + 34.0;
        for (i, label) in ["Yeni", "Trend", "Önerilen"].iter().enumerate() {
            let sel = self.muzes_tab == i;
            let g = widgets::galley(ui, label, if sel { bold(16.0) } else { FontId::proportional(16.0) }, WHITE, 200.0);
            let r = Rect::from_min_size(pos2(x, cy - 14.0), vec2(g.size().x, 28.0));
            let resp = click(ui, r.expand(6.0), ("muzes-sekme", i));
            ui.painter().galley(pos2(r.left(), cy - g.size().y / 2.0), g.clone(), WHITE);
            if sel {
                ui.painter().rect_filled(Rect::from_min_size(pos2(r.center().x - 13.0, cy + 15.0), vec2(26.0, 3.0)), 1.5, WHITE);
            }
            if resp.clicked() {
                self.muzes_tab = i;
                self.hero_index = 0;
                if self.nav.cur != Route::Home {
                    self.go(Route::Home);
                }
            }
            x = r.right() + 34.0;
        }
        let right = top.right() - (if cfg!(target_os = "macos") { 34.0 } else { 160.0 });
        let avatar = pos2(right - 26.0, cy);
        let (_, img) = self.profile();
        ui.painter().circle_filled(avatar, 26.0, PILL);
        self.avatar(ui, img.as_deref(), avatar, 25.0, PILL);
        if click(ui, Rect::from_center_size(avatar, Vec2::splat(52.0)), "muzes-avatar").on_hover_text("Ayarlar").clicked() {
            self.go(Route::Settings);
        }
        let bell = Rect::from_center_size(pos2(avatar.x - 58.0, cy), Vec2::splat(26.0));
        if icons::button_at(ui, bell, "muzes-zil", Icon::Bell, WHITE, None).on_hover_text("Arkadaş etkinliği").clicked() {
            self.friends_pop = !self.friends_pop;
        }
        self.friends_popover(ui, bell, PopStyle {
            bg: Color32::from_rgb(34, 28, 58),
            fg: WHITE,
            sub: Color32::from_rgb(170, 160, 200),
            accent: Color32::from_rgb(170, 60, 240),
            hover: Color32::from_rgb(48, 40, 78),
        });
        let n = self.friends().len();
        if n > 0 {
            ui.painter().circle_filled(bell.center() + vec2(-6.0, -10.0), 7.0, Color32::from_rgb(170, 60, 240));
            text(ui, bell.center() + vec2(-6.0, -10.0), Align2::CENTER_CENTER, &n.min(9).to_string(), bold(9.5), WHITE, 20.0);
        }
        // Dar pencerede sekmelerin bittiği yerden başlar, en az 140 px; o da sığmazsa çizilmez.
        let left = (bell.left() - 32.0 - 310.0).max(x);
        if bell.left() - 32.0 - left >= 140.0 {
            let search = Rect::from_min_max(pos2(left, cy - 23.0), pos2(bell.left() - 32.0, cy + 23.0));
            self.search_field(ui, search, "Ara", PILL, WHITE, GRAY, 23.0, FontId::proportional(15.5));
        }
    }

    fn muzes_heroes(&mut self) -> Vec<Hero> {
        let mut out = Vec::new();
        match self.muzes_tab {
            0 => {
                let (liked, _, _) = self.tracks_of(&ListId::Liked(Source::Spotify));
                let artists = names_of(&liked, 6);
                let total: u64 = liked.iter().map(|t| t.duration_ms).sum();
                out.push(Hero {
                    kicker: "Son eklediklerin",
                    title: "Beğenilen Şarkılar".into(),
                    line: artists,
                    meta: format!("{} parça{}", liked.len(), if total > 0 { format!(", {}", fmt_long(total)) } else { String::new() }),
                    image: liked.iter().find_map(|t| t.artwork.clone()),
                    route: Route::List(ListId::Liked(Source::Spotify)),
                    play: Some(ListId::Liked(Source::Spotify)),
                });
                let (sc, _, _) = self.tracks_of(&ListId::Liked(Source::SoundCloud));
                out.push(Hero {
                    kicker: "SoundCloud",
                    title: "SoundCloud Beğenileri".into(),
                    line: names_of(&sc, 6),
                    meta: format!("{} parça", sc.len()),
                    image: sc.iter().find_map(|t| t.artwork.clone()),
                    route: Route::List(ListId::Liked(Source::SoundCloud)),
                    play: Some(ListId::Liked(Source::SoundCloud)),
                });
            }
            1 => {
                for p in self.made_for_you().into_iter().take(4) {
                    out.push(Hero {
                        kicker: "Senin için",
                        title: p.name.clone(),
                        line: p.description.clone(),
                        meta: format!("{} · {} parça", p.source.label(), p.len),
                        image: p.image.clone(),
                        route: Route::List(ListId::Playlist(p.source, p.id.clone())),
                        play: Some(ListId::Playlist(p.source, p.id.clone())),
                    });
                }
            }
            _ => {
                for a in self.top_artists().into_iter().take(4) {
                    out.push(Hero {
                        kicker: "Sık dinlediğin sanatçı",
                        title: a.name.clone(),
                        line: format!("Kütüphanende {} parça, {} albüm", a.tracks, a.albums),
                        meta: a.source.label().to_string(),
                        image: a.image.clone(),
                        route: Route::Artist(a.key.clone()),
                        play: None,
                    });
                }
            }
        }
        out
    }

    fn muzes_home(&mut self, ui: &mut egui::Ui, body: Rect) {
        let heroes = self.muzes_heroes();
        let artists = self.top_artists();
        let (recent, _, _) = self.tracks_of(&ListId::Recent);
        self.want_meta(recent.iter().take(8));
        widgets::vscroll(ui, body, "muzes-ana", |ui| {
            let w = body.width();
            // Kahraman bant
            let (band, _) = widgets::alloc(ui, vec2(w, 446.0));
            widgets::hgradient(ui, band, PURPLE, PURPLE_L);
            let hi = self.hero_index.min(heroes.len().saturating_sub(1));
            if let Some(h) = heroes.get(hi) {
                let c = pos2(band.right() - band.width() * 0.3, band.center().y + 4.0);
                let mut clip = ui.new_child(egui::UiBuilder::new().max_rect(band));
                // Kaydırma alanının kırpmasıyla kesiştir: sayfa kayınca daire üst çubuğa taşmasın.
                clip.set_clip_rect(band.intersect(ui.clip_rect()));
                clip.painter().circle_filled(c, 360.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22));
                // Görsel dairenin içinde (referanstaki sanatçı fotoğrafının yerinde).
                self.image(&clip, h.image.as_deref(), Rect::from_center_size(c + vec2(0.0, 36.0), Vec2::splat(380.0)), 190.0, PURPLE_L);
                let x = band.left() + 70.0;
                // Yazılar görselin (daire c'de, yarıçap 190) soluna sığsın.
                let tw = (c.x - 190.0 - 24.0 - x).clamp(220.0, band.width() * 0.5);
                text(ui, pos2(x, band.top() + 82.0), Align2::LEFT_CENTER, h.kicker, FontId::proportional(18.0), WHITE, tw);
                widgets::text_wrapped(ui, pos2(x, band.top() + 112.0), &h.title, bold(64.0), WHITE, tw, 1);
                widgets::text_wrapped(ui, pos2(x, band.top() + 222.0), &h.line, FontId::proportional(25.0), WHITE, tw.min(band.width() * 0.45), 2);
                let meta_x = if h.play.is_some() { x + 62.0 } else { x };
                text(ui, pos2(meta_x, band.top() + 336.0), Align2::LEFT_CENTER, &h.meta, FontId::proportional(18.0), WHITE, tw);
                // Karusel noktaları
                for i in 0..heroes.len().clamp(1, 4) {
                    let p = pos2(x + 4.0 + i as f32 * 15.0, band.top() + 406.0);
                    let r = click(ui, Rect::from_center_size(p, Vec2::splat(12.0)), ("muzes-nokta", i));
                    ui.painter().circle_filled(p, 4.5, if i == hi { WHITE } else { Color32::from_rgba_unmultiplied(255, 255, 255, 110) });
                    if r.clicked() {
                        self.hero_index = i;
                    }
                }
                // Bant tıklaması sayfayı açar; çalma ayrı düğmede (çift tık, ilk tıkta sayfa
                // değiştiği için hiç gelmiyordu).
                let open = click(ui, Rect::from_min_max(band.min, pos2(band.left() + band.width() * 0.55, band.top() + 380.0)), "muzes-bant");
                let mut started = false;
                if let Some(id) = &h.play {
                    let pc = pos2(x + 22.0, band.top() + 336.0);
                    let pr = click(ui, Rect::from_center_size(pc, Vec2::splat(44.0)), "muzes-bant-cal").on_hover_text("Çal");
                    ui.painter().circle_filled(pc, 22.0, if pr.hovered() { WHITE } else { Color32::from_rgb(236, 230, 250) });
                    icons::paint(ui.painter(), Rect::from_center_size(pc + vec2(1.5, 0.0), Vec2::splat(16.0)), Icon::Play, PURPLE);
                    if pr.clicked() {
                        self.engine.send(Cmd::PlayFrom(id.clone(), 0));
                        started = true;
                    }
                }
                if open.clicked() && !started {
                    let r = h.route.clone();
                    if let Route::List(id) = &r {
                        self.ensure_list(id);
                    }
                    self.go(r);
                }
            } else {
                let msg = match self.muzes_tab {
                    0 => "Kütüphanen yükleniyor…",
                    1 => "Spotify'da sana özel liste bulunamadı.",
                    _ => "Sık dinlediğin sanatçılar beğenilerinden hesaplanıyor…",
                };
                text(ui, band.center(), Align2::CENTER_CENTER, msg, FontId::proportional(20.0), WHITE, w);
            }

            // Selamlama + sanatçı kartları
            let pad = 34.0;
            ui.add_space(30.0);
            let (h, _) = widgets::alloc(ui, vec2(w, 50.0));
            let hr = h.shrink2(vec2(pad, 0.0));
            if widgets::section_header(ui, hr, "muzes-tumu-1", greeting(), bold(34.0), WHITE, Some(("Tümünü gör", FontId::proportional(15.0), WHITE))) {
                self.go(Route::Artists);
            }
            ui.add_space(10.0);
            let (row, _) = widgets::alloc(ui, vec2(w, 260.0));
            let row = row.shrink2(vec2(pad, 0.0));
            let mut open = None;
            widgets::hscroll(ui, row, "muzes-sanatcilar", |ui| {
                for (i, a) in artists.iter().enumerate() {
                    let (r, resp) = widgets::alloc(ui, vec2(206.0, 250.0));
                    ui.add_space(34.0);
                    let img = Rect::from_min_size(r.min, Vec2::splat(206.0));
                    self.image(ui, a.image.as_deref(), img, 18.0, PILL);
                    if resp.hovered() {
                        ui.painter().rect_filled(img, 18.0, Color32::from_white_alpha(14));
                    }
                    text(ui, pos2(img.center().x, img.bottom() + 26.0), Align2::CENTER_CENTER, &a.name, FontId::proportional(17.0), WHITE, 206.0);
                    if resp.clicked() {
                        open = Some(i);
                    }
                }
            });
            if let Some(i) = open {
                self.go(Route::Artist(artists[i].key.clone()));
            }

            // Son çalınanlar: geniş renkli kartlar
            ui.add_space(24.0);
            let (h, _) = widgets::alloc(ui, vec2(w, 50.0));
            if widgets::section_header(ui, h.shrink2(vec2(pad, 0.0)), "muzes-tumu-2", "Son çalınanlar", bold(34.0), WHITE, Some(("Tümünü gör", FontId::proportional(15.0), WHITE))) {
                self.go(Route::List(ListId::Recent));
            }
            ui.add_space(12.0);
            if recent.is_empty() {
                let (r, _) = widgets::alloc(ui, vec2(w, 40.0));
                text(ui, r.left_center() + vec2(pad, 0.0), Align2::LEFT_CENTER, "Henüz bir şey çalmadın.", FontId::proportional(15.0), GRAY, w);
            }
            let cols = (((w - pad * 2.0 + 34.0) / (220.0 + 34.0)).floor() as usize).clamp(1, 4);
            let card_w = (w - pad * 2.0 - (cols - 1) as f32 * 34.0) / cols as f32;
            let mut play = None;
            for chunk in recent.iter().take(cols * 2).enumerate().collect::<Vec<_>>().chunks(cols) {
                let (row, _) = widgets::alloc(ui, vec2(w, 112.0));
                for (j, (i, t)) in chunk.iter().enumerate() {
                    let r = Rect::from_min_size(pos2(row.left() + pad + j as f32 * (card_w + 34.0), row.top()), vec2(card_w, 92.0));
                    let resp = click(ui, r, ("muzes-son", *i));
                    // İkinci kart turuncu gradyan, diğerleri lacivert (referanstaki gibi).
                    if *i % 4 == 1 {
                        let k = if resp.hovered() { 1.08 } else { 1.0 };
                        let (a, b) = (Color32::from_rgb(244, 113, 92), Color32::from_rgb(245, 178, 92));
                        widgets::round_gradient(ui, r, 18.0, widgets::lighten(a, k - 1.0), widgets::lighten(b, k - 1.0), false);
                    } else {
                        ui.painter().rect_filled(r, 18.0, if resp.hovered() { Color32::from_rgb(52, 56, 98) } else { Color32::from_rgb(43, 46, 85) });
                    }
                    let img = Rect::from_min_size(r.min + vec2(16.0, 14.0), Vec2::splat(64.0));
                    self.image(ui, t.artwork.as_deref(), img, 10.0, PILL);
                    text(ui, pos2(img.right() + 22.0, r.center().y - 2.0), Align2::LEFT_BOTTOM, if t.is_loaded() { &t.title } else { "…" }, bold(19.0), WHITE, r.right() - img.right() - 34.0);
                    text(ui, pos2(img.right() + 22.0, r.center().y + 4.0), Align2::LEFT_TOP, &t.artist, FontId::proportional(14.0), Color32::from_rgb(230, 230, 245), r.right() - img.right() - 34.0);
                    self.track_menu(&resp, t);
                    if resp.clicked() {
                        play = Some(*i);
                    }
                }
            }
            if let Some(i) = play {
                self.play_tracks(recent.clone(), i);
            }
            ui.add_space(20.0);
        });
    }

    fn muzes_player(&mut self, ui: &mut egui::Ui, bar: Rect) {
        widgets::hgradient(ui, bar, Color32::from_rgb(40, 26, 66), Color32::from_rgb(30, 28, 54));
        let now = self.now();
        let cy = bar.center().y;
        if let Some(t) = &now.track {
            let c = pos2(bar.left() + 60.0, cy);
            ui.painter().circle_filled(c, 27.0, PILL);
            self.avatar(ui, now.art.as_deref(), c, 26.0, PILL);
            if click(ui, Rect::from_center_size(c, Vec2::splat(54.0)), "muzes-kapak").clicked() {
                self.go(Route::NowPlaying);
            }
            text(ui, pos2(c.x + 40.0, cy - 1.0), Align2::LEFT_BOTTOM, if t.is_loaded() { &t.title } else { "…" }, FontId::proportional(16.0), WHITE, 170.0);
            text(ui, pos2(c.x + 40.0, cy + 3.0), Align2::LEFT_TOP, &format!("{} ({})", t.artist, t.source.label()), FontId::proportional(12.5), GRAY, 170.0);
        }
        let x0 = bar.left() + 316.0;
        let accent = self.accent();
        let items = [(Icon::Shuffle, 22.0, 0), (Icon::Prev, 24.0, 1), (if now.playing { Icon::Pause } else { Icon::Play }, 30.0, 2), (Icon::Next, 24.0, 3), (if now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat }, 22.0, 4)];
        for (k, (icon, size, id)) in items.iter().enumerate() {
            let r = Rect::from_center_size(pos2(x0 + k as f32 * 52.0, cy), Vec2::splat(*size));
            let on = (*id == 0 && now.shuffle) || (*id == 4 && now.repeat != Repeat::Off);
            if icons::button_at(ui, r, ("muzes-kontrol", *id), *icon, if on { accent } else { WHITE }, None).clicked() {
                self.engine.send(match id {
                    0 => Cmd::ToggleShuffle,
                    1 => Cmd::Prev,
                    2 => Cmd::TogglePlay,
                    3 => Cmd::Next,
                    _ => Cmd::CycleRepeat,
                });
            }
        }
        // Süre + dalga formu
        let tx = x0 + 4.0 * 52.0 + 30.0;
        let tw = text(ui, pos2(tx, cy), Align2::LEFT_CENTER, &format!("{} / {}", fmt_duration(now.pos), fmt_duration(now.dur)), FontId::proportional(13.0), WHITE, 120.0);
        let wave = Rect::from_min_max(pos2(tx + tw + 12.0, cy - 16.0), pos2(bar.right() - 270.0, cy + 16.0));
        let wf = self.engine.state.lock().unwrap().waveform.clone();
        let id = now.track.as_ref().map(|t| t.id.clone()).unwrap_or_default();
        let bars: Vec<f32> = match wf {
            Some((wid, w)) if wid == id => w,
            _ if now.track.is_none() => vec![0.0; 240],
            _ => pseudo_wave(&id, 240),
        };
        let resp = ui.interact(wave, ui.scope_id().with("muzes-dalga"), egui::Sense::click_and_drag());
        let v = if resp.clicked() || resp.dragged() { resp.interact_pointer_pos().map(|p| ((p.x - wave.left()) / wave.width()).clamp(0.0, 1.0)) } else { None };
        self.seek_input(ui, v, &now);
        let frac = self.seek_drag.unwrap_or(now.frac());
        let n = bars.len().max(1);
        let step = wave.width() / n as f32;
        for (i, h) in bars.iter().enumerate() {
            let x = wave.left() + i as f32 * step + step / 2.0;
            let played = (i as f32 + 0.5) / n as f32 <= frac;
            let hh = (h.clamp(0.06, 1.0) * wave.height()).max(2.0);
            ui.painter().line_segment([pos2(x, cy - hh / 2.0), pos2(x, cy + hh / 2.0)], egui::Stroke::new((step * 0.55).max(1.0), if played { WHITE } else { Color32::from_rgba_unmultiplied(255, 255, 255, 90) }));
        }
        // Kalp, kuyruk, ses, büyüt
        let rx = bar.right() - 240.0;
        if let Some(t) = &now.track {
            let heart = Rect::from_center_size(pos2(rx, cy), Vec2::splat(22.0));
            if icons::button_at(ui, heart, "muzes-kalp", if now.liked { Icon::HeartFill } else { Icon::Heart }, if now.liked { Color32::from_rgb(220, 90, 255) } else { WHITE }, None).clicked() {
                self.engine.send(Cmd::ToggleLike(t.clone()));
            }
        }
        let q = Rect::from_center_size(pos2(rx + 46.0, cy), Vec2::splat(22.0));
        if icons::button_at(ui, q, "muzes-kuyruk", Icon::List, if self.nav.cur == Route::Queue { accent } else { WHITE }, None).on_hover_text("Kuyruk").clicked() {
            if self.nav.cur == Route::Queue { self.nav.back(); } else { self.go(Route::Queue); }
        }
        let v = Rect::from_center_size(pos2(rx + 90.0, cy), Vec2::splat(22.0));
        if icons::button_at(ui, v, "muzes-ses", if now.volume == 0.0 { Icon::Mute } else { Icon::Volume }, WHITE, None).clicked() {
            self.toggle_mute(now.volume);
        }
        let vs = Rect::from_min_size(pos2(v.right() + 8.0, cy - 6.0), vec2(80.0, 12.0));
        if let Some(nv) = widgets::slider(ui, vs, "muzes-ses-cizgi", now.volume, Color32::from_rgba_unmultiplied(255, 255, 255, 60), WHITE, None, 2.0) {
            self.muted_from = None;
            self.engine.send(Cmd::SetVolume(nv));
        }
        let exp = Rect::from_center_size(pos2(bar.right() - 40.0, cy), Vec2::splat(20.0));
        if icons::button_at(ui, exp, "muzes-buyut", Icon::Expand, WHITE, None).clicked() {
            if self.nav.cur == Route::NowPlaying { self.nav.back(); } else { self.go(Route::NowPlaying); }
        }
    }
}

fn names_of(tracks: &[Track], n: usize) -> String {
    let mut seen = std::collections::HashSet::new();
    let names: Vec<String> = tracks
        .iter()
        .filter(|t| t.is_loaded())
        .map(|t| t.artist.split(", ").next().unwrap_or(&t.artist).to_string())
        .filter(|a| seen.insert(a.clone()))
        .take(n)
        .collect();
    if names.is_empty() { String::new() } else { format!("{}…", names.join(", ")) }
}

/// Spotify dalga formu vermiyor: parçaya özgü ama sabit, süsleme amaçlı bir desen.
/// (Gerçek veri ileride kendi ses hattımızdaki analizden gelecek.)
fn pseudo_wave(seed: &str, n: usize) -> Vec<f32> {
    let mut h: u32 = 2166136261;
    for b in seed.bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    (0..n)
        .map(|i| {
            h ^= h << 13;
            h ^= h >> 17;
            h ^= h << 5;
            let noise = (h % 1000) as f32 / 1000.0;
            let env = 0.55 + 0.35 * ((i as f32 / n as f32) * std::f32::consts::PI * 3.0).sin().abs();
            (0.2 + 0.8 * noise) * env
        })
        .collect()
}
