//! "Chill Vibes" — design/refs/2-chill-vibes.webp'nin birebir karşılığı.
//! Pastel gradyan zemin; üstte uygulama ikonu + sekmeler + arama + "…" + zil + avatar;
//! solda kapaklı "Recent" listesi; ortada kahraman başlıklı playlist ve kolonlu tablo;
//! sağda "Top Artists" ve tanıtım kartı; altta yarı saydam oynatıcı.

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
        data::{fmt_date, fmt_long},
        widgets::{self, click, text, with_alpha},
    },
};

const TOP_H: f32 = 66.0;
const LEFT_W: f32 = 272.0;
const RIGHT_W: f32 = 360.0;
const PLAYER_H: f32 = 92.0;

const INK: Color32 = Color32::from_rgb(23, 23, 28);
const GRAY: Color32 = Color32::from_rgb(110, 106, 120);
const SOFT: Color32 = Color32::from_rgb(140, 136, 150);
const PANEL: Color32 = Color32::from_rgba_premultiplied(120, 118, 128, 54);
const WHITE_SOFT: Color32 = Color32::from_rgba_premultiplied(130, 130, 130, 130);

impl App {
    pub(crate) fn layout_chill(&mut self, ui: &mut egui::Ui, screen: Rect) {
        // Zemin: şeftaliden lavantaya gradyan, üstüne hafif beyaz pencere.
        widgets::vgradient(ui, screen, Color32::from_rgb(246, 218, 206), Color32::from_rgb(220, 214, 246));
        widgets::hgradient(ui, screen, Color32::from_rgba_unmultiplied(250, 220, 230, 60), Color32::from_rgba_unmultiplied(205, 200, 250, 70));
        ui.painter().rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, 96));

        let top = Rect::from_min_max(screen.min, pos2(screen.right(), screen.top() + TOP_H));
        let player = Rect::from_min_max(pos2(screen.left(), screen.bottom() - PLAYER_H), screen.max);
        let left_w = if self.collapsed { 92.0 } else { LEFT_W };
        let left = Rect::from_min_max(pos2(screen.left(), top.bottom()), pos2(screen.left() + left_w, player.top()));
        let right = Rect::from_min_max(pos2(screen.right() - RIGHT_W, top.bottom() + 8.0), pos2(screen.right() - 12.0, player.top() - 10.0));
        let center = Rect::from_min_max(pos2(left.right() + 6.0, top.bottom() + 8.0), pos2(right.left() - 12.0, player.top() - 10.0));

        self.drag_strip(ui, top);
        self.chill_top(ui, top);
        self.chill_left(ui, left);
        // Orta: liste ise kahraman + tablo; diğer sayfalar ortak sayfalar (koyu metinle).
        match self.nav.cur.clone() {
            Route::Home => {
                let (recent, _, _) = self.tracks_of(&ListId::Recent);
                // Son çalınanlar ana sayfaya girerken yükleniyor (go/ilk açılış); burada her
                // karede istemek motoru sürekli yeniden çizdiriyordu.
                let id = if recent.is_empty() { ListId::Liked(Source::Spotify) } else { ListId::Recent };
                self.chill_list(ui, center, &id);
            }
            Route::List(id) => self.chill_list(ui, center, &id),
            _ => {
                ui.painter().rect_filled(center, 16.0, with_alpha(Color32::WHITE, 70));
                self.content(ui, center.shrink(20.0));
            }
        }
        self.chill_right(ui, right);
        self.chill_player(ui, player);
        self.window_buttons(ui, screen.right_top(), INK);
    }

    fn chill_top(&mut self, ui: &mut egui::Ui, top: Rect) {
        let cy = top.center().y;
        let mut x = top.left() + LIGHTS.x.max(14.0) + 18.0;
        // Uygulama ikonu: mor-pembe gradyanlı kare, beyaz nota.
        let app = Rect::from_center_size(pos2(x + 20.0, cy), Vec2::splat(40.0));
        widgets::vgradient(ui, app, Color32::from_rgb(196, 92, 214), Color32::from_rgb(120, 92, 240));
        ui.painter().rect_stroke(app, 10.0, egui::Stroke::new(3.0, Color32::from_rgb(244, 230, 236)), egui::StrokeKind::Outside);
        icons::paint(ui.painter(), Rect::from_center_size(app.center(), Vec2::splat(22.0)), Icon::Note, Color32::WHITE);
        x = app.right() + 22.0;
        let cur = self.nav.cur.clone();
        let tabs: [(&str, Route); 4] = [
            ("Ana sayfa", Route::Home),
            ("Playlist'ler", Route::Library),
            ("Albümler", Route::Albums),
            ("Sanatçılar", Route::Artists),
        ];
        for (i, (label, route)) in tabs.iter().enumerate() {
            let sel = match (i, &cur) {
                (1, Route::List(_) | Route::Library) => true,
                (2, Route::Album(_) | Route::Albums) => true,
                (3, Route::Artist(_) | Route::Artists) => true,
                _ => *route == cur,
            };
            let g = widgets::galley(ui, label, FontId::proportional(17.0), INK, 200.0);
            let r = Rect::from_min_size(pos2(x, cy - 19.0), vec2(g.size().x + 30.0, 38.0));
            let resp = click(ui, r, ("chill-sekme", i));
            if sel {
                ui.painter().rect_filled(r, 10.0, Color32::from_rgba_unmultiplied(255, 255, 255, 150));
            } else if resp.hovered() {
                ui.painter().rect_filled(r, 10.0, Color32::from_rgba_unmultiplied(255, 255, 255, 70));
            }
            text(ui, r.center(), Align2::CENTER_CENTER, label, if sel { bold(17.0) } else { FontId::proportional(17.0) }, if sel { INK } else { GRAY }, 200.0);
            if resp.clicked() && !sel {
                self.go(route.clone());
            }
            x = r.right() + 8.0;
        }
        // Sağ: avatar, zil, "…", arama.
        let right = top.right() - (if cfg!(target_os = "macos") { 20.0 } else { 150.0 });
        let avatar = Rect::from_center_size(pos2(right - 22.0, cy), Vec2::splat(42.0));
        let (_, img) = self.profile();
        self.image(ui, img.as_deref(), avatar, 10.0, Color32::from_rgb(214, 200, 230));
        if click(ui, avatar, "chill-avatar").on_hover_text("Ayarlar").clicked() {
            self.go(Route::Settings);
        }
        let bell = Rect::from_center_size(pos2(avatar.left() - 32.0, cy), Vec2::splat(42.0));
        let b = click(ui, bell, "chill-zil");
        ui.painter().rect_filled(bell, 10.0, Color32::from_rgba_unmultiplied(0, 0, 0, if b.hovered() { 22 } else { 12 }));
        icons::paint(ui.painter(), Rect::from_center_size(bell.center(), Vec2::splat(20.0)), Icon::Bell, INK);
        if !self.friends().is_empty() {
            ui.painter().circle_filled(bell.center() + vec2(7.0, -8.0), 4.0, Color32::from_rgb(240, 70, 90));
        }
        if b.on_hover_text("Arkadaş etkinliği").clicked() {
            self.friends_pop = !self.friends_pop;
        }
        self.friends_popover(ui, bell, PopStyle {
            bg: Color32::from_rgb(252, 249, 253),
            fg: INK,
            sub: Color32::from_rgb(130, 120, 140),
            accent: Color32::from_rgb(232, 90, 150),
            hover: Color32::from_rgb(240, 232, 244),
        });
        let dots = Rect::from_center_size(pos2(bell.left() - 30.0, cy), Vec2::splat(42.0));
        let d = click(ui, dots, "chill-menu");
        ui.painter().rect_filled(dots, 10.0, Color32::from_rgba_unmultiplied(0, 0, 0, if d.hovered() { 22 } else { 12 }));
        icons::paint(ui.painter(), Rect::from_center_size(dots.center(), Vec2::splat(20.0)), Icon::Dots, INK);
        if d.on_hover_text("Kütüphane").clicked() {
            self.go(Route::Library);
        }
        let sw = (dots.left() - 12.0 - (x + 30.0)).clamp(200.0, 470.0);
        let search = Rect::from_min_size(pos2(dots.left() - 12.0 - sw, cy - 21.0), vec2(sw, 42.0));
        self.search_field(ui, search, "Ne dinlemek istersin?", Color32::from_rgba_unmultiplied(0, 0, 0, 14), INK, SOFT, 10.0, FontId::proportional(16.0));
    }

    fn chill_left(&mut self, ui: &mut egui::Ui, left: Rect) {
        let collapsed = self.collapsed;
        let head = Rect::from_min_size(left.min + vec2(20.0, 8.0), vec2(left.width() - 32.0, 36.0));
        icons::paint(ui.painter(), Rect::from_center_size(pos2(head.left() + 10.0, head.center().y), Vec2::splat(18.0)), Icon::List, GRAY);
        if !collapsed {
            text(ui, pos2(head.left() + 30.0, head.center().y), Align2::LEFT_CENTER, "Son", FontId::proportional(17.0), GRAY, 120.0);
            let plus = Rect::from_center_size(pos2(head.right() - 50.0, head.center().y), Vec2::splat(26.0));
            if icons::button_at(ui, plus, "chill-yeni", Icon::Plus, GRAY, None).on_hover_text("Yeni karışık playlist").clicked() {
                let name = self.new_local_name();
                self.engine.send(Cmd::CreateLocal { name, add: vec![] });
            }
        }
        let col = Rect::from_center_size(pos2(head.right() - 8.0, head.center().y), Vec2::splat(26.0));
        if icons::button_at(ui, col, "chill-daralt", Icon::Collapse, GRAY, None).on_hover_text(if collapsed { "Genişlet" } else { "Daralt" }).clicked() {
            self.collapsed = !collapsed;
        }
        // Satırlar: karışık listeler, beğeniler, playlist'ler — kapak + "♪ sayı".
        let context = self.engine.state.lock().unwrap().context.clone();
        let mut rows: Vec<(ListId, String, Option<String>, u32, Color32)> = Vec::new();
        let (sp_liked, _, _) = self.tracks_of(&ListId::Liked(Source::Spotify));
        let (sc_liked, _, _) = self.tracks_of(&ListId::Liked(Source::SoundCloud));
        rows.push((ListId::Liked(Source::Spotify), "Beğenilen Şarkılar".into(), None, sp_liked.len() as u32, self.source_color(Source::Spotify)));
        rows.push((ListId::Liked(Source::SoundCloud), "SoundCloud Beğenileri".into(), None, sc_liked.len() as u32, self.source_color(Source::SoundCloud)));
        for p in self.locals() {
            rows.push((ListId::Local(p.id), p.name.clone(), None, p.len as u32, self.accent()));
        }
        for p in self.playlists() {
            if p.image.is_none() && p.source == Source::Spotify {
                self.request_art(&p.id);
            }
            rows.push((ListId::Playlist(p.source, p.id.clone()), p.name.clone(), p.image.clone(), p.len, self.source_color(p.source)));
        }
        let list = Rect::from_min_max(pos2(left.left(), head.bottom() + 8.0), left.max);
        let cur = self.nav.cur.clone();
        let mut open = None;
        widgets::vscroll(ui, list, "chill-sol", |ui| {
            for (i, (id, name, img, n, tint)) in rows.iter().enumerate() {
                let (r, resp) = widgets::alloc(ui, vec2(list.width() - 10.0, 84.0));
                let sel = cur == Route::List(id.clone());
                if sel {
                    ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, 120));
                } else if resp.hovered() {
                    ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, 60));
                }
                let cover = Rect::from_min_size(pos2(r.left() + 20.0, r.top() + 8.0), Vec2::splat(66.0));
                match img {
                    Some(_) => self.image(ui, img.as_deref(), cover, 10.0, *tint),
                    None => {
                        widgets::round_gradient(ui, cover, 10.0, widgets::lighten(*tint, 0.35), *tint, true);
                        ui.painter().rect_stroke(cover, 10.0, egui::Stroke::new(2.0, Color32::from_rgba_unmultiplied(255, 255, 255, 30)), egui::StrokeKind::Inside);
                        icons::paint(ui.painter(), Rect::from_center_size(cover.center(), Vec2::splat(26.0)), if matches!(id, ListId::Local(_)) { Icon::Layers } else { Icon::HeartFill }, Color32::WHITE);
                    }
                }
                // Kapak altında "♪ sayı"
                let shade = Rect::from_min_max(pos2(cover.left(), cover.bottom() - 22.0), cover.max);
                let bottom = egui::CornerRadius { nw: 0, ne: 0, sw: 10, se: 10 };
                widgets::round_gradient(ui, shade, bottom, Color32::TRANSPARENT, Color32::from_black_alpha(140), true);
                icons::paint(ui.painter(), Rect::from_center_size(shade.left_center() + vec2(12.0, 0.0), Vec2::splat(11.0)), Icon::Note, Color32::WHITE);
                text(ui, shade.left_center() + vec2(19.0, 0.0), Align2::LEFT_CENTER, &n.to_string(), bold(12.0), Color32::WHITE, 50.0);
                if !collapsed {
                    let tx = cover.right() + 14.0;
                    let tw = r.right() - tx - 30.0;
                    let w = text(ui, pos2(tx, r.center().y - 2.0), Align2::LEFT_BOTTOM, name, bold(17.0), INK, tw);
                    if context.as_ref() == Some(id) {
                        icons::paint(ui.painter(), Rect::from_min_size(pos2(tx + w + 8.0, r.center().y - 20.0), Vec2::splat(17.0)), Icon::Volume, INK);
                    }
                    text(ui, pos2(tx, r.center().y + 2.0), Align2::LEFT_TOP, if matches!(id, ListId::Local(_)) { "Karışık playlist" } else { "Playlist" }, FontId::proportional(14.5), GRAY, tw);
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    open = Some(i);
                }
            }
        });
        if let Some(i) = open {
            self.go(Route::List(rows[i].0.clone()));
        }
    }

    /// Kahraman başlık (kapak arka planlı, pembe tonlu) + kolonlu tablo.
    fn chill_list(&mut self, ui: &mut egui::Ui, center: Rect, id: &ListId) {
        let (tracks, loading, _) = self.tracks_of(id);
        let total: u64 = tracks.iter().map(|t| t.duration_ms).sum();
        let pl = match id {
            ListId::Playlist(_, pid) => self.playlists().into_iter().find(|p| &p.id == pid),
            _ => None,
        };
        let image = pl.as_ref().and_then(|p| p.image.clone()).or_else(|| tracks.iter().find_map(|t| t.artwork.clone()));
        // Kart: üst kahraman 236 px, altı tablo.
        ui.painter().rect_filled(center, 16.0, Color32::from_rgba_unmultiplied(232, 230, 236, 150));
        let hero = Rect::from_min_size(center.min, vec2(center.width(), 236.0));
        let mut hero_child = ui.new_child(egui::UiBuilder::new().max_rect(hero));
        hero_child.set_clip_rect(hero);
        self.image(&hero_child, image.as_deref(), hero, 16.0, Color32::from_rgb(214, 160, 200));
        widgets::round_gradient(&hero_child, hero, 16.0, Color32::from_rgba_unmultiplied(214, 120, 170, 120), Color32::from_rgba_unmultiplied(150, 110, 200, 60), false);
        widgets::round_gradient(&hero_child, hero, 16.0, Color32::from_black_alpha(10), Color32::from_black_alpha(60), true);
        // Sağda oynat düğmesi (merkez right-132, dış halka 74 px) var; yazılar onun soluna sığsın.
        let text_w = (hero.width() * 0.62).min(hero.width() - 30.0 - 132.0 - 74.0 - 16.0).max(120.0);
        let title = if *id == ListId::Recent && self.nav.cur == Route::Home { super::super::data::greeting().to_string() } else { self.list_title(id) };
        widgets::text_wrapped(ui, hero.min + vec2(30.0, 40.0), &title, bold(64.0), Color32::WHITE, text_w, 1);
        let mut meta = format!("{} · {} parça", if matches!(id, ListId::Local(_)) { "Karışık playlist" } else { "Playlist" }, tracks.len());
        if total > 0 {
            meta.push_str(&format!(" · {}", fmt_long(total)));
        }
        if loading {
            meta.push_str(" · yükleniyor…");
        }
        text(ui, hero.min + vec2(32.0, 132.0), Align2::LEFT_TOP, &meta, FontId::proportional(15.0), Color32::WHITE, text_w);
        let dots = Rect::from_center_size(hero.left_bottom() + vec2(42.0, -38.0), Vec2::splat(26.0));
        let pin = Rect::from_center_size(dots.center() + vec2(46.0, 0.0), Vec2::splat(24.0));
        let d = icons::button_at(ui, dots, "chill-hero-menu", Icon::Dots, Color32::WHITE, None).on_hover_text("İlk parçadan radyo");
        if d.clicked()
            && let Some(t) = tracks.first()
        {
            self.engine.send(Cmd::StartRadio(t.clone()));
        }
        let shuffle = self.now().shuffle;
        let pin_col = if shuffle { Color32::from_rgb(255, 214, 240) } else { Color32::WHITE };
        if icons::button_at(ui, pin, "chill-hero-pin", Icon::Pin, pin_col, if shuffle { Some(Color32::from_white_alpha(40)) } else { None })
            .on_hover_text(if shuffle { "Karıştırma açık" } else { "Karıştır" })
            .clicked()
        {
            self.engine.send(Cmd::ToggleShuffle);
        }
        // Parlayan gradyan oynat düğmesi.
        let pc = pos2(hero.right() - 132.0, hero.center().y);
        ui.painter().circle_filled(pc, 74.0, Color32::from_rgba_unmultiplied(255, 255, 255, 26));
        ui.painter().circle_filled(pc, 56.0, Color32::from_rgba_unmultiplied(170, 120, 255, 50));
        let play = Rect::from_center_size(pc, Vec2::splat(76.0));
        let pr = click(ui, play, "chill-hero-oynat");
        let grad = Rect::from_center_size(pc, Vec2::splat(76.0));
        let mut mesh = egui::Mesh::default();
        let n = 40;
        mesh.colored_vertex(pc, Color32::from_rgb(140, 96, 255));
        for i in 0..=n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            let p = pc + vec2(a.cos(), a.sin()) * 38.0;
            let k = (p.x - grad.left()) / grad.width();
            let col = Color32::from_rgb((176.0 - 90.0 * k) as u8, (70.0 + 40.0 * k) as u8, (220.0 + 30.0 * k) as u8);
            mesh.colored_vertex(p, col);
            if i > 0 {
                mesh.add_triangle(0, i as u32, i as u32 + 1);
            }
        }
        ui.painter().add(egui::Shape::mesh(mesh));
        if pr.hovered() {
            ui.painter().circle_filled(pc, 38.0, Color32::from_white_alpha(20));
        }
        let now = self.now();
        let this_list = now.track.is_some() && self.engine.state.lock().unwrap().context.as_ref() == Some(id);
        let (icon, nudge) = if this_list && now.playing { (Icon::Pause, 0.0) } else { (Icon::Play, 3.0) };
        icons::paint(ui.painter(), Rect::from_center_size(pc + vec2(nudge, 0.0), Vec2::splat(28.0)), icon, Color32::WHITE);
        if pr.clicked() {
            self.engine.send(if this_list { Cmd::TogglePlay } else { Cmd::PlayFrom(id.clone(), 0) });
        }

        // Tablo
        let table = Rect::from_min_max(pos2(center.left(), hero.bottom()), center.max);
        let w = table.width();
        let col_album = w * 0.47;
        let col_time = w - 92.0;
        // Tarih ~120 px; sığmıyorsa sütun gizlenir, albüm genişler.
        let show_added = col_time - w * 0.78 >= 130.0;
        let col_added = if show_added { w * 0.78 } else { col_time };
        let head = Rect::from_min_size(table.min + vec2(0.0, 8.0), vec2(w, 40.0));
        let hf = FontId::proportional(15.0);
        text(ui, pos2(head.left() + 34.0, head.center().y), Align2::CENTER_CENTER, "#", hf.clone(), GRAY, 30.0);
        text(ui, pos2(head.left() + 72.0, head.center().y), Align2::LEFT_CENTER, "Başlık", hf.clone(), GRAY, 200.0);
        text(ui, pos2(head.left() + col_album, head.center().y), Align2::LEFT_CENTER, "Albüm", hf.clone(), GRAY, 200.0);
        if show_added {
            text(ui, pos2(head.left() + col_added, head.center().y), Align2::LEFT_CENTER, "Eklenme", hf.clone(), GRAY, 120.0);
        }
        text(ui, pos2(head.left() + col_time, head.center().y), Align2::LEFT_CENTER, "Süre", hf, GRAY, 60.0);
        let rows_rect = Rect::from_min_max(pos2(table.left(), head.bottom() + 4.0), table.max - vec2(0.0, 6.0));
        let playing = now.track.as_ref().map(|t| (t.source, t.id.clone()));
        let rows = self.chill_filter(&tracks);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rows_rect).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(rows_rect);
        let mut missing = Vec::new();
        let mut action: Option<(usize, bool)> = None;
        egui::ScrollArea::vertical().id_salt(("chill-tablo", format!("{id:?}"))).auto_shrink(false).show_rows(&mut child, 62.0, rows.len(), |ui, range| {
            for &i in &rows[range] {
                let t = &tracks[i];
                if !t.is_loaded() && t.source == Source::Spotify {
                    missing.push(t.id.clone());
                }
                let (r, resp) = widgets::alloc(ui, vec2(w - 10.0, 62.0));
                let this = playing.as_ref().is_some_and(|(s, tid)| *s == t.source && *tid == t.id);
                // Satırın üstündeki düğmeler (▶, …) hover'ı alınca satır "hovered" sayılmıyor;
                // geometriye bakmak titremeyi önler.
                let over = resp.contains_pointer();
                if this {
                    ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 16));
                } else if over {
                    ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, 60));
                }
                let cy = r.center().y;
                if this || over {
                    let pr = Rect::from_center_size(pos2(r.left() + 34.0, cy), Vec2::splat(30.0));
                    icons::paint(ui.painter(), Rect::from_center_size(pr.center(), Vec2::splat(15.0)), if this && now.playing { Icon::Pause } else { Icon::Play }, INK);
                    if click(ui, pr, ("chill-satir-cal", i)).clicked() {
                        action = Some((i, true));
                    }
                } else {
                    text(ui, pos2(r.left() + 34.0, cy), Align2::CENTER_CENTER, &(i + 1).to_string(), FontId::proportional(16.0), GRAY, 40.0);
                }
                let cover = Rect::from_center_size(pos2(r.left() + 96.0, cy), Vec2::splat(48.0));
                self.image(ui, t.artwork.as_deref(), cover, 6.0, Color32::from_rgb(220, 214, 230));
                let tx = cover.right() + 12.0;
                let tw = r.left() + col_album - tx - 12.0;
                text(ui, pos2(tx, cy - 1.0), Align2::LEFT_BOTTOM, if t.is_loaded() { &t.title } else { "…" }, FontId::proportional(17.0), INK, tw);
                text(ui, pos2(tx, cy + 1.0), Align2::LEFT_TOP, &t.artist, FontId::proportional(14.5), GRAY, tw);
                text(ui, pos2(r.left() + col_album, cy), Align2::LEFT_CENTER, &t.album, FontId::proportional(15.0), GRAY, col_added - col_album - 16.0);
                if let (true, Some(a)) = (show_added, t.added_at) {
                    text(ui, pos2(r.left() + col_added, cy), Align2::LEFT_CENTER, &fmt_date(a), FontId::proportional(15.0), GRAY, 120.0);
                }
                if t.duration_ms > 0 {
                    text(ui, pos2(r.left() + col_time, cy), Align2::LEFT_CENTER, &fmt_duration(t.duration_ms), FontId::proportional(15.0), GRAY, 60.0);
                }
                if this || over {
                    let more = Rect::from_center_size(pos2(r.right() - 26.0, cy), Vec2::splat(22.0));
                    if icons::button_at(ui, more, ("chill-satir-menu", i), Icon::Dots, INK, None).clicked() {
                        action = Some((i, false));
                    }
                }
                if resp.double_clicked() || (this && resp.clicked()) {
                    action = Some((i, true));
                }
                self.track_menu(&resp, t);
            }
        });
        if let Some((i, play)) = action {
            let is_current = playing.as_ref().is_some_and(|(s, tid)| *s == tracks[i].source && *tid == tracks[i].id);
            if play && is_current {
                self.engine.send(Cmd::TogglePlay);
            } else if play {
                self.engine.send(Cmd::PlayFrom(id.clone(), i));
            } else {
                self.engine.send(Cmd::StartRadio(tracks[i].clone()));
            }
        }
        self.request_meta(missing);
    }

    fn chill_filter(&self, tracks: &[Track]) -> Vec<usize> {
        (0..tracks.len()).collect()
    }

    fn chill_right(&mut self, ui: &mut egui::Ui, right: Rect) {
        let promo_h = 170.0;
        let artists_rect = Rect::from_min_max(right.min, pos2(right.right(), right.bottom() - promo_h - 12.0));
        ui.painter().rect_filled(artists_rect, 16.0, Color32::from_rgba_unmultiplied(232, 230, 238, 130));
        text(ui, artists_rect.min + vec2(28.0, 34.0), Align2::LEFT_CENTER, "Sık dinlediklerin", FontId::proportional(18.0), GRAY, 220.0);
        let more = Rect::from_center_size(pos2(artists_rect.right() - 34.0, artists_rect.top() + 34.0), Vec2::splat(24.0));
        if icons::button_at(ui, more, "chill-sanatci-menu", Icon::Dots, GRAY, None).on_hover_text("Tüm sanatçılar").clicked() {
            self.go(Route::Artists);
        }
        let artists = self.top_artists();
        let list = Rect::from_min_max(artists_rect.min + vec2(18.0, 62.0), artists_rect.max - vec2(10.0, 8.0));
        let mut open = None;
        widgets::vscroll(ui, list, "chill-sanatcilar", |ui| {
            if artists.is_empty() {
                let (r, _) = widgets::alloc(ui, vec2(list.width() - 10.0, 60.0));
                widgets::text_wrapped(ui, r.min + vec2(10.0, 8.0), "Beğenilerin yüklendikçe en çok dinlediğin sanatçılar burada.", FontId::proportional(14.0), GRAY, r.width() - 20.0, 2);
            }
            for (i, a) in artists.iter().enumerate() {
                let (r, resp) = widgets::alloc(ui, vec2(list.width() - 10.0, 76.0));
                if resp.hovered() {
                    ui.painter().rect_filled(r, 10.0, Color32::from_rgba_unmultiplied(255, 255, 255, 70));
                }
                let img = Rect::from_min_size(pos2(r.left() + 10.0, r.top() + 8.0), Vec2::splat(60.0));
                self.image(ui, a.image.as_deref(), img, 10.0, self.source_color(a.source).gamma_multiply(0.5));
                let tx = img.right() + 16.0;
                text(ui, pos2(tx, r.center().y - 1.0), Align2::LEFT_BOTTOM, &a.name, FontId::proportional(17.0), INK, r.right() - tx - 8.0);
                text(ui, pos2(tx, r.center().y + 3.0), Align2::LEFT_TOP, &format!("{} parça  •  {} albüm", a.tracks, a.albums), FontId::proportional(14.5), GRAY, r.right() - tx - 8.0);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    open = Some(i);
                }
            }
        });
        if let Some(i) = open {
            self.go(Route::Artist(artists[i].key.clone()));
        }
        // Tanıtım kartı (referanstaki "Upgrade" kartının yerinde, Soundify'a özgü).
        let promo = Rect::from_min_max(pos2(right.left(), right.bottom() - promo_h), right.max);
        ui.painter().rect_filled(promo, 16.0, Color32::from_rgba_unmultiplied(250, 214, 236, 150));
        text(ui, promo.min + vec2(28.0, 26.0), Align2::LEFT_TOP, "İki servis, tek liste", bold(21.0), INK, promo.width() - 40.0);
        widgets::text_wrapped(ui, promo.min + vec2(28.0, 56.0), "Spotify ve SoundCloud'dan parçaları karışık playlist'te birleştir.", FontId::proportional(13.5), GRAY, promo.width() - 56.0, 2);
        let btn = Rect::from_min_max(pos2(promo.left() + 28.0, promo.bottom() - 62.0), pos2(promo.right() - 28.0, promo.bottom() - 22.0));
        let b = click(ui, btn, "chill-olustur");
        ui.painter().rect_filled(btn, 8.0, if b.hovered() { Color32::from_rgb(250, 250, 252) } else { Color32::WHITE });
        text(ui, btn.center(), Align2::CENTER_CENTER, "Karışık playlist oluştur", FontId::proportional(16.0), INK, btn.width());
        if b.clicked() {
            let name = self.new_local_name();
            self.engine.send(Cmd::CreateLocal { name, add: vec![] });
            self.go(Route::Library);
        }
    }

    fn chill_player(&mut self, ui: &mut egui::Ui, bar: Rect) {
        ui.painter().rect_filled(bar, 0.0, Color32::from_rgba_unmultiplied(255, 240, 238, 70));
        widgets::hgradient(ui, bar, Color32::from_rgba_unmultiplied(255, 255, 255, 40), Color32::from_rgba_unmultiplied(230, 200, 210, 70));
        let now = self.now();
        let cy = bar.center().y;
        if let Some(t) = &now.track {
            let cover = Rect::from_center_size(pos2(bar.left() + 22.0 + 35.0, cy), Vec2::splat(70.0));
            widgets::shadow(ui, cover, 10.0, 16, [0, 4], Color32::from_black_alpha(40));
            self.image(ui, now.art.as_deref(), cover, 10.0, Color32::from_rgb(220, 214, 230));
            if click(ui, cover, "chill-kapak").clicked() {
                self.go(Route::NowPlaying);
            }
            let tx = cover.right() + 14.0;
            text(ui, pos2(tx, cy - 2.0), Align2::LEFT_BOTTOM, if t.is_loaded() { &t.title } else { "…" }, FontId::proportional(18.0), INK, 170.0);
            text(ui, pos2(tx, cy + 3.0), Align2::LEFT_TOP, &t.artist, FontId::proportional(15.0), GRAY, 170.0);
            let heart = Rect::from_center_size(pos2(tx + 196.0, cy), Vec2::splat(24.0));
            if icons::button_at(ui, heart, "chill-kalp", Icon::HeartFill, if now.liked { Color32::from_rgb(230, 70, 110) } else { Color32::from_rgb(70, 66, 80) }, None).clicked() {
                self.engine.send(Cmd::ToggleLike(t.clone()));
            }
        }
        // Kontroller: önceki, siyah daire oynat, sonraki; süre + ince çizgi + süre.
        // Kalbin sağı ~314 px; dar pencerede kontroller ona yaslanır, süreler gizlenir.
        let narrow = bar.width() < 1250.0;
        let x0 = (bar.left() + bar.width() * 0.27).max(bar.left() + 352.0);
        let prev = Rect::from_center_size(pos2(x0, cy), Vec2::splat(28.0));
        let play = Rect::from_center_size(pos2(x0 + 68.0, cy), Vec2::splat(52.0));
        let next = Rect::from_center_size(pos2(x0 + 136.0, cy), Vec2::splat(28.0));
        if icons::button_at(ui, prev, "chill-onceki", Icon::Prev, INK, None).clicked() {
            self.engine.send(Cmd::Prev);
        }
        let pi = if now.buffering { Icon::Wait } else if now.playing { Icon::Pause } else { Icon::Play };
        if icons::button_at(ui, play, "chill-oynat", pi, Color32::WHITE, Some(Color32::from_rgb(12, 12, 16))).clicked() {
            self.engine.send(Cmd::TogglePlay);
        }
        if icons::button_at(ui, next, "chill-sonraki", Icon::Next, INK, None).clicked() {
            self.engine.send(Cmd::Next);
        }
        let t0 = next.right() + 34.0;
        let right_ctrl = bar.right() - if narrow { 360.0 } else { 450.0 };
        let line = if narrow {
            Rect::from_min_max(pos2(next.right() + 24.0, cy - 6.0), pos2(right_ctrl - 20.0, cy + 6.0))
        } else {
            Rect::from_min_max(pos2(t0 + 54.0, cy - 6.0), pos2(right_ctrl - 64.0, cy + 6.0))
        };
        if !narrow {
            text(ui, pos2(t0, cy), Align2::LEFT_CENTER, &fmt_duration(self.seek_drag.map(|f| (f as f64 * now.dur as f64) as u64).unwrap_or(now.pos)), FontId::proportional(15.0), GRAY, 60.0);
            text(ui, pos2(line.right() + 12.0, cy), Align2::LEFT_CENTER, &fmt_duration(now.dur), FontId::proportional(15.0), GRAY, 60.0);
        }
        self.seek_bar(ui, line, "chill-ilerleme", &now, Color32::from_rgba_unmultiplied(0, 0, 0, 30), Color32::from_rgb(40, 38, 46), Some((Color32::from_rgb(40, 38, 46), 0.0)), 3.0);
        let ctrl_x = right_ctrl + 30.0;
        let sh = Rect::from_center_size(pos2(ctrl_x, cy), Vec2::splat(26.0));
        let rp = Rect::from_center_size(pos2(ctrl_x + 52.0, cy), Vec2::splat(26.0));
        let vol = Rect::from_center_size(pos2(ctrl_x + 104.0, cy), Vec2::splat(26.0));
        let accent = Color32::from_rgb(124, 92, 255);
        if icons::button_at(ui, sh, "chill-karistir", Icon::Shuffle, if now.shuffle { accent } else { INK }, None).clicked() {
            self.engine.send(Cmd::ToggleShuffle);
        }
        let ri = if now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
        if icons::button_at(ui, rp, "chill-tekrar", ri, if now.repeat != Repeat::Off { accent } else { INK }, None).clicked() {
            self.engine.send(Cmd::CycleRepeat);
        }
        let v = icons::button_at(ui, vol, "chill-ses", if now.volume == 0.0 { Icon::Mute } else { Icon::Volume }, INK, None);
        if v.clicked() {
            self.toggle_mute(now.volume);
        }
        let vs = Rect::from_min_size(pos2(vol.right() + 10.0, cy - 6.0), vec2(if narrow { 60.0 } else { 110.0 }, 12.0));
        if let Some(nv) = widgets::slider(ui, vs, "chill-ses-cizgi", now.volume, Color32::from_rgba_unmultiplied(0, 0, 0, 30), INK, Some((INK, 0.0)), 3.0) {
            self.muted_from = None;
            self.engine.send(Cmd::SetVolume(nv));
        }
        let exp = Rect::from_center_size(pos2(bar.right() - 42.0, cy), Vec2::splat(26.0));
        if icons::button_at(ui, exp, "chill-buyut", Icon::Expand, INK, None).on_hover_text("Şimdi çalıyor").clicked() {
            if self.nav.cur == Route::NowPlaying { self.nav.back(); } else { self.go(Route::NowPlaying); }
        }
        let _ = (PANEL, WHITE_SOFT);
    }
}
