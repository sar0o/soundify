//! Göz at: Spotify'ın kategori kartları (her biri bir sayfa: playlist rafları), SoundCloud tür
//! listeleri (yükselenler / en çok çalınanlar) ve SoundCloud'un keşif rafları.

use eframe::egui::{self, Align2, Color32, Rect, Vec2, pos2, vec2};

use super::scroll;
use crate::{
    icons::Icon,
    model::{ListId, Source},
    soundcloud::GENRES,
    ui::{
        App, Route, ds,
        kit::{self, button, card::Card, states},
    },
};

/// Kategori kartının boyu (genişlik:yükseklik ≈ 16:10).
const TILE_W: f32 = 200.0;

impl App {
    pub(crate) fn browse_page(&mut self, ui: &mut egui::Ui) {
        let shelves = self.engine.state.lock().unwrap().sc_shelves.clone();
        scroll(ui, "goz-at", |ui| {
            self.page_title(ui, t!("gozat.baslik"), Some(t!("gozat.alt")));
            kit::section(ui, "sp-kategori", t!("gozat.spotify_kesfet"), None);
            self.category_grid(ui);

            kit::section(ui, "sc-liste", t!("gozat.sc_listeleri"), None);
            let w = ui.available_width();
            let row = kit::space(ui, vec2(w, 40.0));
            let mut x = row.left();
            for (kind, label) in [("trending", t!("gozat.yukselenler")), ("top", t!("gozat.en_cok"))] {
                let (r, clicked) = button::chip(ui, pos2(x, row.top()), ("liste-tur", kind), label, self.chart_kind == kind);
                if clicked {
                    self.chart_kind = kind;
                }
                x = r.right() + ds::S2;
            }
            ui.add_space(ds::S3);
            let kind = self.chart_kind;
            let tiles: Vec<(String, String, [u8; 3])> = GENRES.iter().map(|(id, name)| (id.to_string(), genre_name(id, name).to_string(), genre_color(id))).collect();
            if let Some(i) = self.tile_grid(ui, "sc-turler", &tiles, None) {
                self.go(Route::List(ListId::Chart(kind.to_string(), GENRES[i].0.to_string())));
            }

            for (n, sh) in shelves.iter().enumerate() {
                kit::section(ui, &format!("sc-raf-{n}"), &sh.title, None);
                let cards: Vec<Card> = sh.playlists.iter().map(|p| Card::new(&p.name, if p.owner.is_empty() { "SoundCloud".into() } else { p.owner.clone() }, p.image.clone()).source(Source::SoundCloud)).collect();
                if let Some((i, o)) = self.card_row(ui, &format!("sc-raf-{n}"), &cards, 150.0) {
                    let id = ListId::Playlist(Source::SoundCloud, sh.playlists[i].id.clone());
                    self.list_menu(&o.resp, &id);
                    if o.play {
                        self.play_list(&id);
                    } else if o.open {
                        self.go(Route::List(id));
                    }
                }
            }
        });
    }

    /// Spotify kategorileri ızgarası (göz at ve boş arama sayfası).
    pub(crate) fn category_grid(&mut self, ui: &mut egui::Ui) {
        let (cats, loading, error) = {
            let st = self.engine.state.lock().unwrap();
            (st.browse.clone(), st.browse_loading, st.browse_error.clone())
        };
        if cats.is_empty() {
            if loading {
                let w = ui.available_width();
                let r = kit::space(ui, vec2(w, 130.0));
                for i in 0..6 {
                    let t = Rect::from_min_size(r.min + vec2(i as f32 * (TILE_W + ds::S4), 0.0), vec2(TILE_W, 120.0));
                    if t.right() <= r.right() {
                        states::skeleton(ui, t, ds::r_m());
                    }
                }
            } else if let Some(e) = error
                && kit::states::error(ui, "goz-at-hata", &t!("gozat.kategoriler_alinamadi", hata = e), true)
            {
                self.engine.send(crate::engine::Cmd::LoadBrowse);
            }
            return;
        }
        let tiles: Vec<(String, String, [u8; 3])> = cats.iter().map(|c| (c.uri.clone(), c.title.clone(), c.color)).collect();
        let images: Vec<Option<String>> = cats.iter().map(|c| c.image.clone()).collect();
        if let Some(i) = self.tile_grid(ui, "sp-kategoriler", &tiles, Some(&images)) {
            self.go(Route::Category(cats[i].uri.clone()));
        }
    }

    /// Renkli kategori kartları: başlık sol üstte, görsel sağ altta hafif eğik. Tıklanan indeks.
    fn tile_grid(&mut self, ui: &mut egui::Ui, salt: &str, tiles: &[(String, String, [u8; 3])], images: Option<&[Option<String>]>) -> Option<usize> {
        let w = ui.available_width();
        let gap = ds::S4;
        // Telefonda iki sütun, yassı kartlar (tek sütunda kart ekranın üçte birini kaplıyordu).
        let (gap, cols) = if ds::phone() { (ds::S3, 2) } else { (gap, ((w + gap) / (TILE_W + gap)).floor().max(1.0) as usize) };
        let tw = (w - gap * (cols - 1) as f32) / cols as f32;
        let th = (tw * if ds::phone() { 0.56 } else { 0.6 }).round();
        let mut clicked = None;
        for (ri, row) in tiles.chunks(cols).enumerate() {
            let r = kit::space(ui, vec2(w, th));
            for (j, (_, title, color)) in row.iter().enumerate() {
                let i = ri * cols + j;
                let rect = Rect::from_min_size(r.min + vec2(j as f32 * (tw + gap), 0.0), vec2(tw, th));
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let resp = kit::click(ui, rect, (salt, i), title);
                let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
                let base = Color32::from_rgb(color[0], color[1], color[2]);
                ui.painter().rect_filled(rect, ds::r_m(), ds::mix(base, Color32::WHITE, 0.06 * hover));
                if let Some(img) = images.and_then(|v| v.get(i)).and_then(|x| x.as_deref()) {
                    let s = th * 0.62;
                    let ir = Rect::from_min_size(rect.right_bottom() - vec2(s + 12.0, s + 12.0), Vec2::splat(s));
                    let mut clip = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    clip.set_clip_rect(rect.intersect(ui.clip_rect()));
                    kit::shadow(&clip, ir, 4.0, 12, [0, 4], Color32::from_black_alpha(90));
                    self.image(&clip, Some(img), ir, 4.0, Color32::TRANSPARENT);
                }
                let (pad, size) = if ds::phone() { (ds::S3, 16.0) } else { (ds::S4, 18.0) };
                kit::text_wrapped(ui, rect.left_top() + vec2(pad, ds::S3), title, crate::fonts::bold(size), Color32::WHITE, tw * 0.62, 2);
                kit::focus_ring(ui, &resp, rect, ds::r_m());
                if resp.clicked() {
                    clicked = Some(i);
                }
            }
            ui.add_space(gap);
        }
        clicked
    }

    /// Spotify göz at kategorisi: başlık ve playlist rafları.
    pub(crate) fn category_page(&mut self, ui: &mut egui::Ui, uri: &str) {
        let (title, color, shelves, failed) = {
            let st = self.engine.state.lock().unwrap();
            let c = st.browse.iter().find(|c| c.uri == uri);
            (
                c.map(|c| c.title.clone()).unwrap_or_else(|| t!("gozat.kategori").into()),
                c.map(|c| c.color).unwrap_or([40, 40, 40]),
                st.browse_pages.get(uri).cloned(),
                st.pages_failed.get(uri).cloned(),
            )
        };
        scroll(ui, ("kategori", uri), |ui| {
            let w = ui.available_width();
            // Chill ekranı başlığı kendi afişinde çizdi.
            if !self.chill_titled {
                let head = kit::space(ui, vec2(w, 150.0));
                let base = Color32::from_rgb(color[0], color[1], color[2]);
                kit::round_gradient(ui, head, ds::r_l(), base, ds::mix(base, ds::bg(), 0.85), true);
                kit::text(ui, head.left_bottom() + vec2(ds::S6, -ds::S6), Align2::LEFT_BOTTOM, &title, crate::fonts::bold(48.0), Color32::WHITE, w - 48.0);
            }
            match (shelves, failed) {
                (Some(sh), _) if sh.is_empty() => {
                    states::empty(ui, "kategori-bos", Icon::Browse, t!("gozat.kategori_bos"), t!("gozat.kategori_bos_ipucu"), None);
                }
                (Some(sh), _) => {
                    for (n, s) in sh.iter().enumerate() {
                        kit::section(ui, &format!("kat-{n}"), &s.title, None);
                        let cards: Vec<Card> = s.playlists.iter().map(|p| Card::new(&p.name, if p.description.is_empty() { p.owner.clone() } else { p.description.clone() }, p.image.clone())).collect();
                        if let Some((i, o)) = self.card_row(ui, &format!("kat-{n}"), &cards, 160.0) {
                            let id = ListId::Playlist(Source::Spotify, s.playlists[i].id.clone());
                            self.list_menu(&o.resp, &id);
                            if o.play {
                                self.play_list(&id);
                            } else if o.open {
                                self.go(Route::List(id));
                            }
                        }
                    }
                }
                (None, Some(e)) => {
                    ui.add_space(ds::S4);
                    if kit::states::error(ui, "kategori-hata", &t!("gozat.kategori_yuklenemedi", hata = e), true) {
                        self.retry_page(uri);
                    }
                }
                // Yükleniyor (ya da henüz istenmedi; sayfa açılırken istendi).
                (None, None) => {
                    ui.add_space(ds::S4);
                    states::skeleton_rows(ui, 4);
                }
            }
        });
    }
}

/// Tür kartının görünen adı: servis katmanındaki adlar Türkçe veri; çevrilecek olanlar kimlikten.
fn genre_name<'a>(id: &str, name: &'a str) -> &'a str {
    match id.rsplit(':').next().unwrap_or("") {
        "all-music" => t!("gozat.tur_tum_muzik"),
        "electronic" => t!("gozat.tur_elektronik"),
        "alternativerock" => t!("gozat.tur_alternatif_rock"),
        "classical" => t!("gozat.tur_klasik"),
        _ => name,
    }
}

/// Tür kartlarının rengi: kimlikten türetilen, koyu tema içinde kalan doygun bir ton.
fn genre_color(id: &str) -> [u8; 3] {
    let h = id.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    const PALETTE: [[u8; 3]; 8] = [[186, 93, 7], [80, 55, 160], [20, 120, 92], [175, 40, 85], [30, 98, 170], [140, 25, 50], [96, 120, 25], [140, 80, 150]];
    PALETTE[(h % PALETTE.len() as u32) as usize]
}
