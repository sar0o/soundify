//! "Cam" — visionOS tarzı buzlu cam, Spotify masaüstü düzeninde.
//! Arka planda çalan parçanın kapağı; üstünde cam paneller (aynı görüntünün bulanık kopyası
//! panelin konumundan örneklenir). Solda gezinme + kütüphane, ortada üst çubuk ve sayfa
//! (ana sayfa: hızlı erişim kutuları + raflar), sağda açılıp kapanan "Şimdi çalıyor" paneli,
//! altta üç sütunlu oynatıcı çubuğu.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Mesh, Pos2, Rect, Stroke, Vec2, pos2, vec2};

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
        data::greeting,
        widgets::{self, click, text},
    },
};

const WHITE: Color32 = Color32::WHITE;
const SUB: Color32 = Color32::from_rgb(208, 208, 216);
const GAP: f32 = 10.0;
const SIDEBAR_W: f32 = 290.0;
const PANEL_W: f32 = 330.0;
const PLAYER_H: f32 = 86.0;
const CARD: f32 = 168.0;

/// Kenar çubuğundaki kütüphane süzgeci.
#[derive(Clone, Copy, PartialEq, Default)]
enum Shelf {
    #[default]
    Playlists,
    Artists,
    Albums,
}

/// Kütüphane satırı: (gidilecek sayfa, ad, alt yazı, görsel, görsel yoksa simge+renk,
/// yuvarlak mı, çalan bağlam mı).
type LibRow = (Route, String, String, Option<String>, Option<(Icon, Color32)>, bool, bool);

/// Hızlı erişim kutusu: (liste, ad, görsel, görsel yoksa simge+renk).
type QuickTile = (ListId, String, Option<String>, Option<(Icon, Color32)>);

/// Raf kartı (ana sayfa).
struct Tile {
    title: String,
    sub: String,
    image: Option<String>,
    round: bool,
}

impl App {
    pub(crate) fn layout_glass(&mut self, ui: &mut egui::Ui, screen: Rect) {
        let now = self.now();
        // Arka plan: kapak (yoksa sıcak gri tonlar), okunurluk için karartma.
        widgets::vgradient(ui, screen, Color32::from_rgb(96, 90, 86), Color32::from_rgb(52, 48, 46));
        if now.art.is_some() {
            let url = now.art.clone();
            self.image(ui, url.as_deref(), screen, 0.0, Color32::from_rgb(70, 66, 62));
        }
        ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(70));

        let player = Rect::from_min_max(pos2(screen.left() + GAP, screen.bottom() - PLAYER_H - GAP), screen.max - vec2(GAP, GAP));
        let side = Rect::from_min_max(screen.min + vec2(GAP, GAP), pos2(screen.left() + GAP + SIDEBAR_W, player.top() - GAP));
        let panel_open = self.now_panel && screen.width() > 1100.0;
        let right = if panel_open { screen.right() - GAP - PANEL_W - GAP } else { screen.right() - GAP };
        let main = Rect::from_min_max(pos2(side.right() + GAP, screen.top() + GAP), pos2(right, player.top() - GAP));

        self.drag_strip(ui, Rect::from_min_max(screen.min, pos2(screen.right(), screen.top() + GAP + 4.0)));
        self.glass_panel(ui, side, 18.0, 0.16, screen);
        self.glass_sidebar(ui, side);
        self.glass_panel(ui, main, 18.0, 0.12, screen);
        self.glass_main(ui, main);
        if panel_open {
            let p = Rect::from_min_max(pos2(main.right() + GAP, main.top()), pos2(screen.right() - GAP, main.bottom()));
            self.glass_panel(ui, p, 18.0, 0.14, screen);
            self.glass_now(ui, p);
        }
        self.glass_panel(ui, player, 18.0, 0.18, screen);
        self.glass_player(ui, player);
        self.window_buttons(ui, screen.right_top(), WHITE);
    }

    /// Buzlu cam yüzey: arka planın bulanık hali bu dikdörtgenden örneklenir, üstüne beyaz
    /// tül ve ince parlak kenar. `light`: tülün yoğunluğu (0..1).
    fn glass_panel(&self, ui: &egui::Ui, rect: Rect, radius: f32, light: f32, screen: Rect) {
        widgets::shadow(ui, rect, radius, 30, [0, 12], Color32::from_black_alpha(50));
        if let Some(tex) = self.backdrop() {
            let full = Self::cover_uv(screen);
            let uv = |p: Pos2| {
                let t = (p - screen.min) / screen.size();
                full.lerp_inside(t)
            };
            textured_round_rect(ui.painter(), rect, radius, tex.id(), uv, Color32::WHITE);
            ui.painter().rect_filled(rect, radius, Color32::from_black_alpha(60));
        } else {
            ui.painter().rect_filled(rect, radius, Color32::from_rgba_unmultiplied(70, 66, 64, 190));
        }
        ui.painter().rect_filled(rect, radius, Color32::from_white_alpha((light * 255.0 * 0.42) as u8));
        ui.painter().rect_stroke(rect, radius, Stroke::new(1.0, Color32::from_white_alpha(40)), egui::StrokeKind::Inside);
    }

    /// Daha açık iç yüzey (seçili satır, kartlar).
    fn glass_inner(&self, ui: &egui::Ui, rect: Rect, radius: f32, alpha: u8) {
        ui.painter().rect_filled(rect, radius, Color32::from_white_alpha(alpha));
    }

    // ---------- kenar çubuğu ----------

    fn glass_sidebar(&mut self, ui: &mut egui::Ui, side: Rect) {
        let cur = self.nav.cur.clone();
        let mut go = None;
        let mut y = side.top() + LIGHTS.y.max(10.0) + 8.0;
        for (route, icon, label) in [(Route::Home, Icon::Home, "Ana sayfa"), (Route::Search, Icon::Search, "Ara"), (Route::MadeForYou, Icon::Waveform, "Senin için")] {
            let row = Rect::from_min_size(pos2(side.left() + 10.0, y), vec2(side.width() - 20.0, 42.0));
            let resp = click(ui, row, ("cam-nav", label));
            let sel = cur == route;
            if sel || resp.hovered() {
                self.glass_inner(ui, row, 10.0, if sel { 44 } else { 20 });
            }
            icons::paint(ui.painter(), Rect::from_center_size(pos2(row.left() + 24.0, row.center().y), Vec2::splat(20.0)), icon, WHITE);
            text(ui, pos2(row.left() + 50.0, row.center().y), Align2::LEFT_CENTER, label, if sel { bold(15.5) } else { FontId::proportional(15.5) }, WHITE, row.width() - 60.0);
            if resp.clicked() {
                if route == Route::Search {
                    self.search_focus = true;
                }
                go = Some(route);
            }
            y += 46.0;
        }
        y += 8.0;
        ui.painter().line_segment([pos2(side.left() + 18.0, y), pos2(side.right() - 18.0, y)], Stroke::new(1.0, Color32::from_white_alpha(36)));
        y += 12.0;

        // Kütüphanen + yeni karışık playlist
        let head = Rect::from_min_size(pos2(side.left() + 10.0, y), vec2(side.width() - 60.0, 36.0));
        let h = click(ui, head, "cam-kutuphane").on_hover_text("Kütüphane");
        icons::paint(ui.painter(), Rect::from_center_size(pos2(head.left() + 24.0, head.center().y), Vec2::splat(20.0)), Icon::Library, if h.hovered() { WHITE } else { SUB });
        text(ui, pos2(head.left() + 50.0, head.center().y), Align2::LEFT_CENTER, "Kütüphanen", bold(15.5), if h.hovered() { WHITE } else { SUB }, head.width());
        if h.clicked() {
            go = Some(Route::Library);
        }
        let plus = Rect::from_center_size(pos2(side.right() - 30.0, head.center().y), Vec2::splat(30.0));
        if icons::button_at(ui, plus, "cam-yeni", Icon::Plus, SUB, None).on_hover_text("Yeni karışık playlist (Spotify + SoundCloud)").clicked() {
            let name = self.new_local_name();
            self.engine.send(Cmd::CreateLocal { name, add: vec![] });
            go = Some(Route::Library);
        }
        y += 44.0;

        // Süzgeç çipleri
        let shelf_id = ui.make_persistent_id("cam-raf");
        let mut shelf = ui.data(|d| d.get_temp::<Shelf>(shelf_id).unwrap_or_default());
        let mut x = side.left() + 18.0;
        for (s, label) in [(Shelf::Playlists, "Playlist'ler"), (Shelf::Artists, "Sanatçılar"), (Shelf::Albums, "Albümler")] {
            let g = widgets::galley(ui, label, FontId::proportional(13.0), WHITE, 120.0);
            let r = Rect::from_min_size(pos2(x, y), vec2(g.size().x + 24.0, 30.0));
            let resp = click(ui, r, ("cam-cip", label));
            let sel = shelf == s;
            ui.painter().rect_filled(r, 15.0, if sel { WHITE } else { Color32::from_white_alpha(if resp.hovered() { 40 } else { 24 }) });
            text(ui, r.center(), Align2::CENTER_CENTER, label, FontId::proportional(13.0), if sel { Color32::from_rgb(30, 30, 34) } else { WHITE }, 120.0);
            if resp.clicked() {
                shelf = s;
                ui.data_mut(|d| d.insert_temp(shelf_id, s));
            }
            x = r.right() + 8.0;
        }
        y += 42.0;

        // Liste
        let context = self.engine.state.lock().unwrap().context.clone();
        let mut rows: Vec<LibRow> = Vec::new();
        match shelf {
            Shelf::Playlists => {
                let s = self.source_color(Source::Spotify);
                let sc = self.source_color(Source::SoundCloud);
                for (id, name, col) in [(ListId::Liked(Source::Spotify), "Beğenilen şarkılar", s), (ListId::Liked(Source::SoundCloud), "SoundCloud beğenileri", sc)] {
                    let playing = context.as_ref() == Some(&id);
                    rows.push((Route::List(id), name.into(), "Playlist • beğeniler".into(), None, Some((Icon::HeartFill, col)), false, playing));
                }
                for p in self.locals() {
                    let id = ListId::Local(p.id);
                    let playing = context.as_ref() == Some(&id);
                    rows.push((Route::List(id), p.name, format!("Karışık playlist • {} parça", p.len), None, Some((Icon::Layers, self.accent())), false, playing));
                }
                for p in self.playlists() {
                    if p.image.is_none() && p.source == Source::Spotify {
                        self.request_art(&p.id);
                    }
                    let id = ListId::Playlist(p.source, p.id.clone());
                    let playing = context.as_ref() == Some(&id);
                    let owner = if p.owner == "spotify" { "Spotify".to_string() } else { p.owner.clone() };
                    let sub = if owner.is_empty() { "Playlist".to_string() } else { format!("Playlist • {owner}") };
                    rows.push((Route::List(id), p.name, sub, p.image, None, false, playing));
                }
            }
            Shelf::Artists => {
                for a in self.top_artists() {
                    rows.push((Route::Artist(a.key.clone()), a.name, "Sanatçı".into(), a.image, Some((Icon::Artist, self.source_color(a.source))), true, false));
                }
            }
            Shelf::Albums => {
                for a in self.albums().iter().take(300) {
                    rows.push((Route::Album(a.key.clone()), a.name.clone(), format!("Albüm • {}", a.artist), a.cover.clone(), Some((Icon::Disc, SUB)), false, false));
                }
            }
        }
        let list = Rect::from_min_max(pos2(side.left() + 8.0, y), side.max - vec2(4.0, 10.0));
        let accent = self.accent();
        let clicked = widgets::vscroll(ui, list, ("cam-kutuphane-liste", shelf as u8), |ui| {
            let mut clicked = None;
            if rows.is_empty() {
                let (r, _) = widgets::alloc(ui, vec2(list.width() - 10.0, 40.0));
                text(ui, r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, "Yükleniyor…", FontId::proportional(14.0), SUB, r.width());
            }
            for (i, (route, name, sub, img, icon, round, playing)) in rows.iter().enumerate() {
                let (r, resp) = widgets::alloc(ui, vec2(list.width() - 10.0, 60.0));
                let sel = cur == *route;
                if sel || resp.hovered() {
                    self.glass_inner(ui, r, 8.0, if sel { 40 } else { 18 });
                }
                let im = Rect::from_min_size(pos2(r.left() + 8.0, r.center().y - 22.0), Vec2::splat(44.0));
                match (img, icon) {
                    (None, Some((ic, col))) => {
                        widgets::round_gradient(ui, im, if *round { 22.0 } else { 6.0 }, widgets::lighten(*col, 0.25), col.gamma_multiply(0.7), true);
                        icons::paint(ui.painter(), Rect::from_center_size(im.center(), Vec2::splat(18.0)), *ic, WHITE);
                    }
                    _ => self.image(ui, img.as_deref(), im, if *round { 22.0 } else { 6.0 }, Color32::from_white_alpha(30)),
                }
                let tw = r.right() - im.right() - 44.0;
                text(ui, pos2(im.right() + 12.0, r.center().y - 1.0), Align2::LEFT_BOTTOM, name, FontId::proportional(14.5), if *playing { accent } else { WHITE }, tw);
                text(ui, pos2(im.right() + 12.0, r.center().y + 2.0), Align2::LEFT_TOP, sub, FontId::proportional(12.5), SUB, tw);
                if *playing {
                    icons::paint(ui.painter(), Rect::from_center_size(pos2(r.right() - 18.0, r.center().y), Vec2::splat(15.0)), Icon::Volume, accent);
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clicked = Some(i);
                }
            }
            clicked
        });
        if let Some(i) = clicked {
            go = Some(rows[i].0.clone());
        }
        if let Some(r) = go {
            self.go(r);
        }
    }

    // ---------- ana pencere ----------

    fn glass_main(&mut self, ui: &mut egui::Ui, main: Rect) {
        // Üst çubuk: geri/ileri, arama, sağda arkadaşlar, ayarlar, profil.
        let y = main.top() + 34.0;
        let fg = |on: bool| if on { WHITE } else { Color32::from_white_alpha(90) };
        let back = Rect::from_center_size(pos2(main.left() + 34.0, y), Vec2::splat(34.0));
        let fwd = Rect::from_center_size(pos2(back.right() + 24.0, y), Vec2::splat(34.0));
        if widgets::circle_button(ui, back, "cam-geri", Icon::Back, Color32::from_black_alpha(60), fg(self.nav.can_back())).on_hover_text("Geri").clicked() {
            self.nav.back();
        }
        if widgets::circle_button(ui, fwd, "cam-ileri", Icon::Forward, Color32::from_black_alpha(60), fg(self.nav.can_forward())).on_hover_text("İleri").clicked() {
            self.nav.forward();
        }
        let right = main.right() - if cfg!(target_os = "macos") { 18.0 } else { 150.0 };
        let avatar = pos2(right - 18.0, y);
        let (_, img) = self.profile();
        ui.painter().circle_filled(avatar, 18.0, Color32::from_black_alpha(60));
        self.avatar(ui, img.as_deref(), avatar, 15.0, Color32::from_white_alpha(40));
        if click(ui, Rect::from_center_size(avatar, Vec2::splat(36.0)), "cam-profil").on_hover_text("Profil ve istatistikler").clicked() {
            self.go(Route::Stats);
        }
        let gear = Rect::from_center_size(pos2(avatar.x - 46.0, y), Vec2::splat(34.0));
        if widgets::circle_button(ui, gear, "cam-ayar", Icon::Settings, Color32::from_black_alpha(60), WHITE).on_hover_text("Ayarlar").clicked() {
            self.go(Route::Settings);
        }
        let friends = Rect::from_center_size(pos2(gear.center().x - 46.0, y), Vec2::splat(34.0));
        if widgets::circle_button(ui, friends, "cam-arkadas", Icon::Friends, Color32::from_black_alpha(60), if self.friends_pop { WHITE } else { SUB })
            .on_hover_text("Arkadaş etkinliği")
            .clicked()
        {
            self.friends_pop = !self.friends_pop;
        }
        let sw = (friends.left() - 24.0 - (fwd.right() + 20.0)).min(440.0);
        if sw > 160.0 {
            let search = Rect::from_min_size(pos2(fwd.right() + 20.0, y - 20.0), vec2(sw, 40.0));
            self.search_field(ui, search, "Ne dinlemek istersin?", Color32::from_black_alpha(70), WHITE, SUB, 20.0, FontId::proportional(15.0));
            ui.painter().rect_stroke(search, 20.0, Stroke::new(1.0, Color32::from_white_alpha(36)), egui::StrokeKind::Inside);
        }

        let body = Rect::from_min_max(pos2(main.left() + 6.0, main.top() + 66.0), main.max - vec2(6.0, 8.0));
        if self.nav.cur == Route::Home {
            self.glass_home(ui, body);
        } else {
            self.content(ui, body);
        }
        // Açılır pencere en son: diğer her şeyin üstünde.
        self.friends_popover(ui, friends, PopStyle {
            bg: Color32::from_rgb(40, 38, 44),
            fg: WHITE,
            sub: SUB,
            accent: self.accent(),
            hover: Color32::from_white_alpha(18),
        });
    }

    // ---------- ana sayfa ----------

    fn glass_home(&mut self, ui: &mut egui::Ui, body: Rect) {
        let mfy = self.made_for_you();
        let artists = self.top_artists();
        let playlists = self.playlists();
        let locals = self.locals();
        let (recent, _, _) = self.tracks_of(&ListId::Recent);
        let (liked, _, _) = self.tracks_of(&ListId::Liked(Source::Spotify));
        let liked: Vec<Track> = liked.iter().filter(|t| t.is_loaded()).take(16).cloned().collect();
        let recent: Vec<Track> = recent.into_iter().take(16).collect();
        self.want_meta(recent.iter());

        // Hızlı erişim: beğeniler, karışık listeler, ilk playlist'ler (en fazla 8).
        let s_col = self.source_color(Source::Spotify);
        let sc_col = self.source_color(Source::SoundCloud);
        let mut quick: Vec<QuickTile> = vec![
            (ListId::Liked(Source::Spotify), "Beğenilen şarkılar".into(), None, Some((Icon::HeartFill, s_col))),
            (ListId::Liked(Source::SoundCloud), "SoundCloud beğenileri".into(), None, Some((Icon::HeartFill, sc_col))),
        ];
        for p in &locals {
            quick.push((ListId::Local(p.id), p.name.clone(), None, Some((Icon::Layers, self.accent()))));
        }
        for p in playlists.iter().filter(|p| !p.made_for_you) {
            quick.push((ListId::Playlist(p.source, p.id.clone()), p.name.clone(), p.image.clone(), None));
        }
        quick.truncate(8);
        let context = self.engine.state.lock().unwrap().context.clone();
        let now = self.now();

        widgets::vscroll(ui, body, "cam-ana", |ui| {
            let w = body.width() - 14.0;
            let pad = 18.0;
            let (g, _) = widgets::alloc(ui, vec2(w, 60.0));
            text(ui, pos2(g.left() + pad, g.center().y + 4.0), Align2::LEFT_CENTER, greeting(), bold(30.0), WHITE, w);

            // Hızlı erişim ızgarası
            let cols = if w > 980.0 { 4 } else { 2 };
            let tile_w = (w - pad * 2.0 - (cols - 1) as f32 * 10.0) / cols as f32;
            let mut open = None;
            let mut play = None;
            for chunk in quick.chunks(cols).enumerate() {
                let (row, _) = widgets::alloc(ui, vec2(w, 66.0));
                for (j, (id, name, img, icon)) in chunk.1.iter().enumerate() {
                    let i = chunk.0 * cols + j;
                    let r = Rect::from_min_size(pos2(row.left() + pad + j as f32 * (tile_w + 10.0), row.top()), vec2(tile_w, 58.0));
                    let resp = click(ui, r, ("cam-hizli", i));
                    self.glass_inner(ui, r, 8.0, if resp.hovered() { 46 } else { 26 });
                    let im = Rect::from_min_size(r.min, Vec2::splat(58.0));
                    let left = CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 };
                    match (img, icon) {
                        (None, Some((ic, col))) => {
                            widgets::round_gradient(ui, im, left, widgets::lighten(*col, 0.3), col.gamma_multiply(0.7), true);
                            icons::paint(ui.painter(), Rect::from_center_size(im.center(), Vec2::splat(22.0)), *ic, WHITE);
                        }
                        _ => self.image(ui, img.as_deref(), im, 8.0, Color32::from_white_alpha(30)),
                    }
                    let playing_this = context.as_ref() == Some(id) && now.track.is_some();
                    text(ui, pos2(im.right() + 14.0, r.center().y), Align2::LEFT_CENTER, name, bold(14.5), if playing_this { self.accent() } else { WHITE }, r.right() - im.right() - 70.0);
                    if resp.hovered() || playing_this {
                        let pc = pos2(r.right() - 26.0, r.center().y);
                        let pr = Rect::from_center_size(pc, Vec2::splat(34.0));
                        let p = click(ui, pr, ("cam-hizli-cal", i)).on_hover_text(if playing_this && now.playing { "Duraklat" } else { "Çal" });
                        ui.painter().circle_filled(pc, 17.0, if p.hovered() { widgets::lighten(self.accent(), 0.15) } else { self.accent() });
                        let ic = if playing_this && now.playing { Icon::Pause } else { Icon::Play };
                        icons::paint(ui.painter(), Rect::from_center_size(pc + vec2(if ic == Icon::Play { 1.5 } else { 0.0 }, 0.0), Vec2::splat(13.0)), ic, Color32::BLACK);
                        if p.clicked() {
                            play = Some((id.clone(), playing_this));
                        }
                    }
                    if resp.clicked() && play.is_none() {
                        open = Some(id.clone());
                    }
                }
            }
            if let Some((id, this)) = play {
                if this {
                    self.engine.send(Cmd::TogglePlay);
                } else {
                    self.play_list(&id);
                }
            } else if let Some(id) = open {
                self.go(Route::List(id));
            }

            // Raflar
            if !mfy.is_empty() {
                let tiles: Vec<Tile> = mfy.iter().map(|p| Tile { title: p.name.clone(), sub: p.description.clone(), image: p.image.clone(), round: false }).collect();
                for p in mfy.iter().filter(|p| p.image.is_none() && p.source == Source::Spotify) {
                    self.request_art(&p.id);
                }
                if let Some(c) = self.glass_shelf(ui, w, "Senin için", Some(Route::MadeForYou), &tiles) {
                    self.go(Route::List(ListId::Playlist(mfy[c].source, mfy[c].id.clone())));
                }
            }
            if !recent.is_empty() {
                let tiles: Vec<Tile> =
                    recent.iter().map(|t| Tile { title: if t.is_loaded() { t.title.clone() } else { "…".into() }, sub: t.artist.clone(), image: t.artwork.clone(), round: false }).collect();
                if let Some(c) = self.glass_shelf(ui, w, "Son çalınanlar", Some(Route::List(ListId::Recent)), &tiles) {
                    self.play_tracks(recent.clone(), c);
                }
            }
            if !artists.is_empty() {
                let tiles: Vec<Tile> = artists.iter().take(16).map(|a| Tile { title: a.name.clone(), sub: "Sanatçı".into(), image: a.image.clone(), round: true }).collect();
                if let Some(c) = self.glass_shelf(ui, w, "Sık dinlediğin sanatçılar", Some(Route::Artists), &tiles) {
                    self.go(Route::Artist(artists[c].key.clone()));
                }
            }
            let own: Vec<_> = playlists.iter().filter(|p| !p.made_for_you).take(16).cloned().collect();
            if !own.is_empty() {
                let tiles: Vec<Tile> = own
                    .iter()
                    .map(|p| Tile { title: p.name.clone(), sub: format!("{} • {} parça", p.source.label(), p.len), image: p.image.clone(), round: false })
                    .collect();
                if let Some(c) = self.glass_shelf(ui, w, "Playlist'lerin", Some(Route::Library), &tiles) {
                    self.go(Route::List(ListId::Playlist(own[c].source, own[c].id.clone())));
                }
            }
            if !liked.is_empty() {
                let tiles: Vec<Tile> = liked.iter().map(|t| Tile { title: t.title.clone(), sub: t.artist.clone(), image: t.artwork.clone(), round: false }).collect();
                if let Some(c) = self.glass_shelf(ui, w, "Son beğendiklerin", Some(Route::List(ListId::Liked(Source::Spotify))), &tiles) {
                    self.play_tracks(liked.clone(), c);
                }
            }
            if mfy.is_empty() && recent.is_empty() && artists.is_empty() && own.is_empty() {
                let (r, _) = widgets::alloc(ui, vec2(w, 80.0));
                text(ui, r.center(), Align2::CENTER_CENTER, "Kütüphanen yükleniyor…", FontId::proportional(16.0), SUB, w);
            }
            ui.add_space(24.0);
        });
    }

    /// Başlık + "Tümünü göster" + yatay kart şeridi. Tıklanan kartın indeksi.
    fn glass_shelf(&mut self, ui: &mut egui::Ui, w: f32, title: &str, all: Option<Route>, tiles: &[Tile]) -> Option<usize> {
        ui.add_space(18.0);
        let (h, _) = widgets::alloc(ui, vec2(w, 34.0));
        let h = h.shrink2(vec2(18.0, 0.0));
        let more = all.as_ref().map(|_| ("Tümünü göster", bold(13.0), SUB));
        if widgets::section_header(ui, h, ("cam-raf-baslik", title), title, bold(21.0), WHITE, more)
            && let Some(r) = all
        {
            self.go(r);
        }
        ui.add_space(4.0);
        let card_h = CARD + 20.0 + 52.0;
        let (row, _) = widgets::alloc(ui, vec2(w, card_h));
        let row = row.shrink2(vec2(8.0, 0.0));
        let mut clicked = None;
        widgets::hscroll(ui, row, ("cam-raf", title), |ui| {
            for (i, t) in tiles.iter().enumerate() {
                let (r, resp) = widgets::alloc(ui, vec2(CARD + 20.0, card_h));
                if resp.hovered() {
                    self.glass_inner(ui, r, 10.0, 26);
                }
                let im = Rect::from_min_size(r.min + vec2(10.0, 10.0), Vec2::splat(CARD));
                if !t.round {
                    widgets::shadow(ui, im, 8.0, 14, [0, 6], Color32::from_black_alpha(60));
                }
                self.image(ui, t.image.as_deref(), im, if t.round { CARD / 2.0 } else { 8.0 }, Color32::from_white_alpha(30));
                let align = if t.round { Align2::CENTER_TOP } else { Align2::LEFT_TOP };
                let x = if t.round { im.center().x } else { im.left() };
                text(ui, pos2(x, im.bottom() + 10.0), align, &t.title, bold(14.5), WHITE, CARD);
                text(ui, pos2(x, im.bottom() + 31.0), align, &t.sub, FontId::proportional(13.0), SUB, CARD);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clicked = Some(i);
                }
            }
        });
        clicked
    }

    // ---------- şimdi çalıyor paneli ----------

    fn glass_now(&mut self, ui: &mut egui::Ui, panel: Rect) {
        let now = self.now();
        let x = panel.left() + 18.0;
        let w = panel.width() - 36.0;
        text(ui, pos2(x, panel.top() + 30.0), Align2::LEFT_CENTER, "Şimdi çalıyor", bold(15.5), WHITE, w - 40.0);
        let close = Rect::from_center_size(pos2(panel.right() - 28.0, panel.top() + 30.0), Vec2::splat(28.0));
        if icons::button_at(ui, close, "cam-panel-kapat", Icon::Close, SUB, None).on_hover_text("Paneli kapat").clicked() {
            self.set_now_panel(false);
        }
        let Some(t) = now.track.clone() else {
            text(ui, panel.center(), Align2::CENTER_CENTER, "Bir şey çalmıyor", FontId::proportional(15.0), SUB, w);
            return;
        };
        let upcoming: Vec<(usize, Track)> = {
            let st = self.engine.state.lock().unwrap();
            st.queue.upcoming(30).map(|(p, t)| (p, t.clone())).collect()
        };
        self.want_meta(upcoming.iter().map(|(_, t)| t));
        widgets::vscroll(ui, Rect::from_min_max(pos2(panel.left() + 6.0, panel.top() + 56.0), panel.max - vec2(6.0, 10.0)), "cam-panel", |ui| {
            let iw = w;
            let (c, _) = widgets::alloc(ui, vec2(iw + 24.0, iw + 12.0));
            let cover = Rect::from_min_size(c.min + vec2(12.0, 0.0), Vec2::splat(iw));
            widgets::shadow(ui, cover, 10.0, 24, [0, 10], Color32::from_black_alpha(80));
            self.image(ui, now.art.as_deref(), cover, 10.0, Color32::from_white_alpha(30));
            if click(ui, cover, "cam-panel-kapak").on_hover_text("Tam ekran").clicked() {
                self.go(Route::NowPlaying);
            }
            let (info, _) = widgets::alloc(ui, vec2(iw + 24.0, 64.0));
            let tx = info.left() + 12.0;
            text(ui, pos2(tx, info.top() + 20.0), Align2::LEFT_CENTER, if t.is_loaded() { &t.title } else { "…" }, bold(20.0), WHITE, iw - 40.0);
            let aw = text(ui, pos2(tx, info.top() + 46.0), Align2::LEFT_CENTER, &t.artist, FontId::proportional(14.5), SUB, iw - 40.0);
            let ar = Rect::from_min_size(pos2(tx, info.top() + 37.0), vec2(aw, 18.0));
            if click(ui, ar, "cam-panel-sanatci").on_hover_text("Sanatçı sayfası").clicked() {
                self.go(Route::Artist(t.artist_key()));
            }
            let heart = Rect::from_center_size(pos2(info.right() - 22.0, info.top() + 30.0), Vec2::splat(24.0));
            if icons::button_at(ui, heart, "cam-panel-kalp", if now.liked { Icon::HeartFill } else { Icon::Heart }, if now.liked { self.accent() } else { SUB }, None).clicked() {
                self.engine.send(Cmd::ToggleLike(t.clone()));
            }
            // Sanatçı kartı (servis sayfası önbellekteyse).
            let key = t.artist_key();
            let artist = self.engine.state.lock().unwrap().artist_pages.get(&key).cloned();
            match artist {
                Some(a) => {
                    ui.add_space(10.0);
                    let (card, resp) = widgets::alloc(ui, vec2(iw + 24.0, 86.0));
                    let card = card.shrink2(vec2(12.0, 0.0));
                    self.glass_inner(ui, card, 10.0, if resp.hovered() { 34 } else { 22 });
                    let c = pos2(card.left() + 43.0, card.center().y);
                    self.avatar(ui, a.image.as_deref(), c, 29.0, Color32::from_white_alpha(30));
                    text(ui, pos2(c.x + 42.0, card.center().y - 2.0), Align2::LEFT_BOTTOM, &a.name, bold(15.0), WHITE, card.width() - 100.0);
                    let sub = match a.followers {
                        Some(f) => format!("{} takipçi • sanatçı sayfası", crate::ui::detail::compact(f)),
                        None => "Sanatçı sayfası".into(),
                    };
                    text(ui, pos2(c.x + 42.0, card.center().y + 2.0), Align2::LEFT_TOP, &sub, FontId::proportional(12.5), SUB, card.width() - 100.0);
                    if resp.clicked() {
                        self.go(Route::Artist(key.clone()));
                    }
                }
                None if !key.starts_with("ad:") => self.engine.send(Cmd::LoadArtist(key.clone())),
                None => {}
            }
            ui.add_space(16.0);
            let (h, _) = widgets::alloc(ui, vec2(iw + 24.0, 30.0));
            text(ui, pos2(h.left() + 12.0, h.center().y), Align2::LEFT_CENTER, "Sıradakiler", bold(15.5), WHITE, iw);
            let q = Rect::from_min_size(pos2(h.right() - 120.0, h.top()), vec2(110.0, 30.0));
            if click(ui, q, "cam-panel-kuyruk").clicked() {
                self.go(Route::Queue);
            }
            text(ui, q.right_center(), Align2::RIGHT_CENTER, "Kuyruğu aç", bold(12.5), SUB, 110.0);
            let mut jump = None;
            for (pos, t) in &upcoming {
                let (r, resp) = widgets::alloc(ui, vec2(iw + 24.0, 56.0));
                if resp.hovered() {
                    self.glass_inner(ui, r.shrink2(vec2(6.0, 2.0)), 8.0, 20);
                }
                let im = Rect::from_min_size(pos2(r.left() + 12.0, r.center().y - 20.0), Vec2::splat(40.0));
                self.image(ui, t.artwork.as_deref(), im, 4.0, Color32::from_white_alpha(30));
                text(ui, pos2(im.right() + 12.0, r.center().y - 1.0), Align2::LEFT_BOTTOM, if t.is_loaded() { &t.title } else { "…" }, FontId::proportional(14.0), WHITE, r.width() - 80.0);
                text(ui, pos2(im.right() + 12.0, r.center().y + 2.0), Align2::LEFT_TOP, &t.artist, FontId::proportional(12.5), SUB, r.width() - 80.0);
                self.track_menu(&resp, t);
                if resp.clicked() {
                    jump = Some(*pos);
                }
            }
            if upcoming.is_empty() {
                let (r, _) = widgets::alloc(ui, vec2(iw, 36.0));
                text(ui, r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, "Kuyruk boş.", FontId::proportional(14.0), SUB, iw);
            }
            if let Some(p) = jump {
                self.engine.send(Cmd::JumpQueue(p));
            }
        });
    }

    fn set_now_panel(&mut self, open: bool) {
        self.now_panel = open;
        let _ = self.engine.db.set("cam_panel", if open { "1" } else { "0" });
    }

    // ---------- oynatıcı çubuğu ----------

    /// Spotify oranlarında üç sütun: solda parça (kapak, ad, sanatçı, kalp), ortada kontroller
    /// ve ilerleme, sağda panel/kuyruk/ses/tam ekran. Simgeler 18–20 px, oynat 36 px daire.
    fn glass_player(&mut self, ui: &mut egui::Ui, bar: Rect) {
        let now = self.now();
        let cy = bar.center().y;
        let accent = self.accent();
        let left_w = (bar.width() * 0.3).min(380.0);
        if let Some(t) = &now.track {
            let cover = Rect::from_min_size(pos2(bar.left() + 14.0, cy - 28.0), Vec2::splat(56.0));
            self.image(ui, now.art.as_deref(), cover, 6.0, Color32::from_white_alpha(30));
            if click(ui, cover, "cam-kapak").on_hover_text("Şimdi çalıyor").clicked() {
                self.go(Route::NowPlaying);
            }
            let tx = cover.right() + 14.0;
            let tw = left_w - (tx - bar.left()) - 44.0;
            let t1 = text(ui, pos2(tx, cy - 1.0), Align2::LEFT_BOTTOM, if t.is_loaded() { &t.title } else { "…" }, bold(14.5), WHITE, tw);
            let t2 = text(ui, pos2(tx, cy + 3.0), Align2::LEFT_TOP, &t.artist, FontId::proportional(12.5), SUB, tw);
            let tr = Rect::from_min_size(pos2(tx, cy - 19.0), vec2(t1, 18.0));
            if click(ui, tr, "cam-baslik").clicked() {
                self.go(Route::NowPlaying);
            }
            let ar = Rect::from_min_size(pos2(tx, cy + 3.0), vec2(t2, 16.0));
            let a = click(ui, ar, "cam-sanatci").on_hover_text("Sanatçı sayfası");
            if a.hovered() {
                ui.painter().line_segment([ar.left_bottom(), ar.right_bottom()], Stroke::new(1.0, SUB));
            }
            if a.clicked() {
                self.go(Route::Artist(t.artist_key()));
            }
            let heart = Rect::from_center_size(pos2(tx + t1.max(t2) + 22.0, cy), Vec2::splat(26.0));
            if icons::button_at(ui, heart, "cam-kalp", if now.liked { Icon::HeartFill } else { Icon::Heart }, if now.liked { accent } else { SUB }, None)
                .on_hover_text(if now.liked { "Beğenilerden çıkar" } else { "Beğen" })
                .clicked()
            {
                self.engine.send(Cmd::ToggleLike(t.clone()));
            }
        }

        // Orta: kontroller + ilerleme
        let c = bar.center().x;
        let ky = cy - 13.0;
        let ri = if now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
        for (icon, dx, id, on, tip) in [
            (Icon::Shuffle, -88.0, 0, now.shuffle, "Karıştır"),
            (Icon::Prev, -46.0, 1, false, "Önceki"),
            (Icon::Next, 46.0, 3, false, "Sonraki"),
            (ri, 88.0, 4, now.repeat != Repeat::Off, "Tekrarla"),
        ] {
            let size = if id == 1 || id == 3 { 20.0 } else { 18.0 };
            let r = Rect::from_center_size(pos2(c + dx, ky), Vec2::splat(size + 12.0));
            let resp = click(ui, r, ("cam-kontrol", id)).on_hover_text(tip);
            let col = if on { accent } else if resp.hovered() { WHITE } else { SUB };
            icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(size)), icon, col);
            if on {
                ui.painter().circle_filled(pos2(r.center().x, r.center().y + size / 2.0 + 5.0), 2.0, accent);
            }
            if resp.clicked() {
                self.engine.send(match id {
                    0 => Cmd::ToggleShuffle,
                    1 => Cmd::Prev,
                    3 => Cmd::Next,
                    _ => Cmd::CycleRepeat,
                });
            }
        }
        let pr = Rect::from_center_size(pos2(c, ky), Vec2::splat(36.0));
        let p = click(ui, pr, "cam-oynat").on_hover_text(if now.playing { "Duraklat" } else { "Çal" });
        ui.painter().circle_filled(pr.center(), if p.hovered() { 18.5 } else { 18.0 }, WHITE);
        let pi = if now.buffering { Icon::Wait } else if now.playing { Icon::Pause } else { Icon::Play };
        icons::paint(ui.painter(), Rect::from_center_size(pr.center() + vec2(if pi == Icon::Play { 1.5 } else { 0.0 }, 0.0), Vec2::splat(15.0)), pi, Color32::from_rgb(28, 28, 32));
        if p.clicked() {
            self.engine.send(Cmd::TogglePlay);
        }
        let py = cy + 22.0;
        let right_w = 260.0;
        let half = ((bar.width() - 2.0 * left_w.max(right_w)) / 2.0 - 60.0).clamp(120.0, 300.0);
        let line = Rect::from_min_max(pos2(c - half, py - 6.0), pos2(c + half, py + 6.0));
        let shown = self.seek_drag.map(|f| (f as f64 * now.dur as f64) as u64).unwrap_or(now.pos);
        text(ui, pos2(line.left() - 10.0, py), Align2::RIGHT_CENTER, &fmt_duration(shown), FontId::proportional(11.5), SUB, 50.0);
        text(ui, pos2(line.right() + 10.0, py), Align2::LEFT_CENTER, &fmt_duration(now.dur), FontId::proportional(11.5), SUB, 50.0);
        self.seek_bar(ui, line, "cam-ilerleme", &now, Color32::from_white_alpha(50), WHITE, Some((WHITE, 0.0)), 4.0);

        // Sağ: panel, kuyruk, ses, tam ekran
        let rx = bar.right() - 22.0;
        let full = Rect::from_center_size(pos2(rx - 6.0, cy), Vec2::splat(30.0));
        if icons::button_at(ui, full, "cam-tam", Icon::Expand, SUB, None).on_hover_text("Tam ekran").clicked() {
            if self.nav.cur == Route::NowPlaying {
                self.nav.back();
            } else {
                self.go(Route::NowPlaying);
            }
        }
        let vs = Rect::from_min_max(pos2(full.left() - 112.0, cy - 6.0), pos2(full.left() - 14.0, cy + 6.0));
        if let Some(v) = widgets::slider(ui, vs, "cam-ses", now.volume, Color32::from_white_alpha(50), WHITE, Some((WHITE, 0.0)), 4.0) {
            self.muted_from = None;
            self.engine.send(Cmd::SetVolume(v));
        }
        let vol = Rect::from_center_size(pos2(vs.left() - 20.0, cy), Vec2::splat(30.0));
        if icons::button_at(ui, vol, "cam-sessiz", if now.volume == 0.0 { Icon::Mute } else { Icon::Volume }, SUB, None).on_hover_text("Sessiz").clicked() {
            self.toggle_mute(now.volume);
        }
        let q = Rect::from_center_size(pos2(vol.left() - 22.0, cy), Vec2::splat(30.0));
        let on_q = self.nav.cur == Route::Queue;
        if icons::button_at(ui, q, "cam-kuyruk", Icon::List, if on_q { accent } else { SUB }, None).on_hover_text("Kuyruk").clicked() {
            if on_q {
                self.nav.back();
            } else {
                self.go(Route::Queue);
            }
        }
        let np = Rect::from_center_size(pos2(q.left() - 22.0, cy), Vec2::splat(30.0));
        if icons::button_at(ui, np, "cam-panel", Icon::Note, if self.now_panel { accent } else { SUB }, None)
            .on_hover_text(if self.now_panel { "Şimdi çalıyor panelini kapat" } else { "Şimdi çalıyor paneli" })
            .clicked()
        {
            let open = !self.now_panel;
            self.set_now_panel(open);
        }
    }
}

/// Dokulu yuvarlak dikdörtgen: egui'nin doku dikdörtgenleri köşesiz; cam paneller için
/// köşe yaylarıyla bir yelpaze ağı kurup her köşeye kendi UV'sini veriyoruz.
fn textured_round_rect(p: &egui::Painter, rect: Rect, radius: f32, tex: egui::TextureId, uv: impl Fn(Pos2) -> Pos2, tint: Color32) {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let mut pts = Vec::new();
    let corners = [
        (pos2(rect.right() - r, rect.top() + r), -90.0f32),
        (pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (pos2(rect.left() + r, rect.bottom() - r), 90.0),
        (pos2(rect.left() + r, rect.top() + r), 180.0),
    ];
    for (c, start) in corners {
        for i in 0..=8 {
            let a = (start + 90.0 * i as f32 / 8.0).to_radians();
            pts.push(c + vec2(a.cos(), a.sin()) * r);
        }
    }
    let mut mesh = Mesh::with_texture(tex);
    let center = rect.center();
    mesh.vertices.push(egui::epaint::Vertex { pos: center, uv: uv(center), color: tint });
    for q in &pts {
        mesh.vertices.push(egui::epaint::Vertex { pos: *q, uv: uv(*q), color: tint });
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(egui::Shape::mesh(mesh));
}
