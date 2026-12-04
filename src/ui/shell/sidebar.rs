//! Kenar çubuğu (referanstaki gibi): arama, ana gezinme (ikon kutulu satırlar), KÜTÜPHANE,
//! PLAYLISTS. Aramanın altı tek parça kayar; çalan liste yeşil hoparlörle işaretlenir.
//! Dar pencerede (ya da kullanıcı daraltınca) yalnız ikonlardan oluşan bir raya iner.

use eframe::egui::{self, Align2, Key, Rect, Vec2, pos2, vec2};

use crate::{
    icons::{self, Icon},
    model::{Context, ListId, Source},
    ui::{
        App, Route,
        chrome::lights,
        ds,
        kit::{self, button::IconButton, dialog::Dialog},
    },
};

/// Kenar çubuğundaki playlist satırı.
/// Satır zemininin içinden ikon kutusuna/kapağa uzaklık, ikon kutusu/kapak boyu ve etikete boşluk.
const ROW_PAD: f32 = 9.0;
const BOX: f32 = 34.0;
const LABEL_GAP: f32 = 13.0;

pub(crate) struct Row {
    pub(crate) id: ListId,
    pub(crate) name: String,
    pub(crate) sub: String,
    pub(crate) image: Option<String>,
    pub(crate) covers: Vec<String>,
    /// Parça sayısı (Chill Vibes'ta kapağın üstündeki rozet; bilinmiyorsa 0).
    pub(crate) len: usize,
}

impl App {
    pub(crate) fn sidebar(&mut self, ui: &mut egui::Ui, side: Rect, rail: bool) {
        // Windows/Linux: kenar çubuğunun zemini başlık şeridinin arkasına da uzanır (şerit saydam).
        let band = crate::ui::chrome::band();
        ui.painter().with_clip_rect(ui.ctx().viewport_rect()).rect_filled(Rect::from_min_max(pos2(side.left(), side.top() - band), side.max), 0.0, ds::sidebar());
        if rail {
            return self.sidebar_rail(ui, side);
        }
        // Tek ızgara: satır zeminleri `row_l..row_r`; bölüm başlıkları, gezinme ikon kutuları ve
        // playlist kapakları aynı sol çizgide (`x`); etiketler ve playlist adları ikinci çizgide.
        let row_l = side.left() + ds::S3;
        let row_r = side.right() - ds::S3;
        let x = row_l + ROW_PAD;
        let w = row_r - x - ROW_PAD;
        // Kısa pencerede boşluklar daralır (680 px'te sıkı, 900 px ve üstünde ferah).
        let k = ((side.height() - 680.0) / 220.0).clamp(0.0, 1.0);
        let lerp = |a: f32, b: f32| a + (b - a) * k;
        // Pencere düğmeleri artık başlık şeridinde: kenar çubuğu her sistemde aynı payla başlar.
        let y = side.top() + lights().y.max(ds::S3) + ds::S3;

        let search = Rect::from_min_max(pos2(row_l, y), pos2(row_r, y + 42.0));
        self.search_field(ui, search);

        let cur = self.nav.cur.clone();
        let on = |r: &Route| match (r, &cur) {
            (Route::Browse, Route::Category(_)) => true,
            (Route::Albums, Route::Album(_)) | (Route::Artists, Route::Artist(_) | Route::Discography(_)) => true,
            _ => *r == cur,
        };
        let rows = self.sidebar_rows();
        let ctx = self.now().context;
        let playing = self.now().playing;
        // Arama sabit; altındaki her şey (gezinme, kütüphane, playlist'ler) tek parça kayar, kısa
        // pencerede alttaki menülere kaydırarak inilir. Sağ kenar içeride: kaydırma çubuğu
        // kenar çubuğunu genişletme tutamacına binmesin.
        let area = Rect::from_min_max(pos2(side.left(), search.bottom()), pos2(row_r, side.bottom() - ds::S3));
        let go = kit::vscroll(ui, area, "kenar-kaydirma", |ui| {
            let top = ui.max_rect().top();
            let mut y = top + lerp(10.0, 18.0);
            let mut go = None;
            let nav_h = lerp(42.0, ds::NAV_H);
            let gap = lerp(2.0, 6.0);
            for (route, icon, label) in [(Route::Home, Icon::Home, t!("kenar.ana_sayfa")), (Route::Browse, Icon::Browse, t!("kenar.goz_at")), (Route::Radio, Icon::Radio, t!("kenar.radyo")), (Route::Podcasts, Icon::Microphone, t!("kenar.podcastler"))] {
                let row = Rect::from_min_max(pos2(row_l, y), pos2(row_r, y + nav_h));
                if self.nav_row(ui, row, icon, label, on(&route)) {
                    go = Some(route);
                }
                y += nav_h + gap;
            }
            y += lerp(6.0, 16.0);
            kit::text_spaced(ui, pos2(x, y + 8.0), Align2::LEFT_CENTER, t!("kenar.kutuphane_baslik"), ds::label_color());
            let collapse = Rect::from_center_size(pos2(row_r - ROW_PAD - BOX / 2.0, y + 8.0), Vec2::splat(26.0));
            if IconButton::new(Icon::Sidebar, t!("kenar.daralt")).fg(ds::text3()).glyph(18.0).show(ui, collapse).clicked() {
                self.set_rail(true);
            }
            y += lerp(22.0, 28.0);
            let mut library = vec![
                (Route::MadeForYou, Icon::Sparkle, t!("kenar.senin_icin")),
                (Route::NewReleases, Icon::Bell, t!("kenar.yenilikler")),
                (Route::List(ListId::Recent), Icon::History, t!("kenar.son_calinanlar")),
                (Route::List(ListId::LikedAll), Icon::HeartFill, t!("kenar.begenilenler")),
                (Route::Albums, Icon::Disc, t!("kenar.albumler")),
                (Route::Artists, Icon::User, t!("kenar.sanatcilar")),
            ];
            // "Yerel dosyalar" (kayıpsız) masaüstünde hep kütüphanede: klasör eklemek ve dosya
            // bırakmak buradan (telefonda yalnız klasör eklendiyse).
            if self.has_local_files() || !ds::TOUCH {
                library.push((Route::List(ListId::LocalFiles), Icon::Folder, t!("yerel.baslik")));
            }
            for (route, icon, label) in library {
                let row = Rect::from_min_max(pos2(row_l, y), pos2(row_r, y + nav_h));
                let badge = route == Route::NewReleases && self.new_releases_badge();
                if self.nav_row(ui, row, icon, label, on(&route)) {
                    go = Some(route);
                }
                if badge {
                    ui.painter().circle_filled(pos2(row.right() - ds::S4, row.center().y), 4.5, ds::green());
                }
                y += nav_h + gap;
            }
            y += lerp(6.0, 14.0);
            // PLAYLISTS başlığı: tıklanınca tüm playlist'ler; "+" yeni playlist.
            let head = Rect::from_min_size(pos2(x, y), vec2(w - 36.0, 18.0));
            let hr = kit::click(ui, head, "playlist-baslik", t!("kenar.tum_playlistler"));
            kit::text_spaced(ui, pos2(x, head.center().y), Align2::LEFT_CENTER, t!("kenar.playlists_baslik"), if hr.hovered() || cur == Route::Library { ds::text() } else { ds::label_color() });
            if hr.clicked() {
                go = Some(Route::Library);
            }
            let plus = Rect::from_center_size(pos2(row_r - ROW_PAD - BOX / 2.0, head.center().y), Vec2::splat(26.0));
            if IconButton::new(Icon::Plus, t!("ortak.yeni_playlist")).tip(t!("kenar.yeni_playlist_ipucu")).fg(ds::text2()).glyph(18.0).show(ui, plus).clicked() {
                self.dialog = Some(Dialog::new_playlist(self.new_local_name(), Vec::new()));
            }
            y += lerp(22.0, 28.0);
            // Buraya dek serbest çizildi; kaydırma alanı bu yüksekliği bilsin, playlist'ler akışta.
            kit::space(ui, vec2(area.width(), y - top));
            if rows.is_empty() {
                let r = kit::space(ui, vec2(area.width(), 60.0));
                kit::text_wrapped(ui, pos2(x, r.top() + 4.0), t!("kenar.bos"), ds::small(), ds::text2(), w, 3);
            }
            for r in rows.iter() {
                let (full, resp) = kit::alloc(ui, vec2(area.width(), 48.0));
                let rect = Rect::from_min_max(pos2(row_l, full.top()), pos2(row_r, full.bottom()));
                kit::label(&resp, egui::Role::Button, &r.name);
                let sel = cur == Route::List(r.id.clone());
                let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.context_menu_opened(), ds::FAST);
                if sel || hover > 0.0 {
                    ui.painter().rect_filled(rect, ds::r_s(), if sel { ds::active() } else { kit::with_alpha(ds::active(), (200.0 * hover) as u8) });
                }
                kit::focus_ring(ui, &resp, rect, ds::r_s());
                let art = Rect::from_min_size(pos2(rect.left() + ROW_PAD, rect.center().y - BOX / 2.0), Vec2::splat(BOX));
                match &r.id {
                    ListId::Local(_) if r.image.is_none() => self.mosaic(ui, &r.covers, art, 4.0, Icon::Playlist),
                    _ => self.image(ui, r.image.as_deref(), art, 4.0, ds::well()),
                }
                let now_here = ctx.as_ref().is_some_and(|c| c.ctx == Context::List(r.id.clone()));
                let tx = rect.left() + ROW_PAD + BOX + LABEL_GAP;
                let tw = rect.right() - ROW_PAD - tx - if now_here { 26.0 } else { 0.0 };
                kit::text(ui, pos2(tx, rect.center().y - 1.0), Align2::LEFT_BOTTOM, &r.name, ds::body(), if now_here { ds::green() } else { ds::text() }, tw);
                kit::text(ui, pos2(tx, rect.center().y + 2.0), Align2::LEFT_TOP, &r.sub, ds::tiny(), ds::text2(), tw);
                if now_here {
                    // Çalan liste: canlı ekolayzır (duraklatılınca durur), sağ kenarda.
                    let eq = Rect::from_center_size(pos2(rect.right() - ROW_PAD - 8.0, rect.center().y), vec2(14.0, 14.0));
                    kit::track::equalizer(ui, eq, playing);
                }
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                if hover > 0.99 {
                    self.prefetch_list(&r.id);
                }
                if resp.clicked() {
                    go = Some(Route::List(r.id.clone()));
                }
                self.list_menu(&resp, &r.id);
            }
            go
        });
        if let Some(r) = go {
            self.go(r);
        }
    }

    /// Daraltılmış kenar çubuğu: ikonlar ve playlist kapakları. Genişlet düğmesinin altı tek
    /// parça kayar (kısa pencerede alttaki ikonlara da inilir).
    fn sidebar_rail(&mut self, ui: &mut egui::Ui, side: Rect) {
        let cx = side.center().x;
        let y = side.top() + lights().y.max(ds::S3) + ds::S4;
        let cur = self.nav.cur.clone();
        let expand = Rect::from_center_size(pos2(cx, y + 18.0), Vec2::splat(40.0));
        if IconButton::new(Icon::Sidebar, t!("kenar.genislet")).fg(ds::text2()).show(ui, expand).clicked() {
            self.set_rail(false);
        }
        let rows = self.sidebar_rows();
        let area = Rect::from_min_max(pos2(side.left(), y + 44.0), pos2(side.right(), side.bottom() - ds::S3));
        let go = kit::vscroll(ui, area, "ray-kaydirma", |ui| {
            let top = ui.max_rect().top();
            let mut y = top + 8.0;
            let mut go = None;
            for (route, icon, label) in [
                (Route::Search, Icon::Search, t!("kenar.ara")),
                (Route::Home, Icon::Home, t!("kenar.ana_sayfa")),
                (Route::Browse, Icon::Browse, t!("kenar.goz_at")),
                (Route::Radio, Icon::Radio, t!("kenar.radyo")),
                (Route::Podcasts, Icon::Microphone, t!("kenar.podcastler")),
                (Route::MadeForYou, Icon::Sparkle, t!("kenar.senin_icin")),
                (Route::NewReleases, Icon::Bell, t!("kenar.yenilikler")),
                (Route::List(ListId::Recent), Icon::History, t!("kenar.son_calinanlar")),
                (Route::List(ListId::LikedAll), Icon::HeartFill, t!("kenar.begenilenler")),
                (Route::Albums, Icon::Disc, t!("kenar.albumler")),
                (Route::Artists, Icon::User, t!("kenar.sanatcilar")),
            ]
            .into_iter()
            .chain((self.has_local_files() || !ds::TOUCH).then(|| (Route::List(ListId::LocalFiles), Icon::Folder, t!("yerel.baslik"))))
            {
                let r = Rect::from_center_size(pos2(cx, y + 22.0), Vec2::splat(44.0));
                let sel = cur == route;
                if sel {
                    ui.painter().rect_filled(r, ds::r_m(), ds::active());
                }
                if IconButton::new(icon, label).fg(if sel { ds::text() } else { ds::text2() }).glyph(22.0).show(ui, r).clicked() {
                    if route == Route::Search {
                        self.search_focus = true;
                    }
                    go = Some(route);
                }
                y += 50.0;
            }
            let plus = Rect::from_center_size(pos2(cx, y + 22.0), Vec2::splat(44.0));
            if IconButton::new(Icon::Plus, t!("ortak.yeni_playlist")).fg(ds::text2()).show(ui, plus).clicked() {
                self.dialog = Some(Dialog::new_playlist(self.new_local_name(), Vec::new()));
            }
            y += 56.0;
            kit::space(ui, vec2(area.width(), y - top));
            for r in rows.iter() {
                let (rect, resp) = kit::alloc(ui, vec2(area.width(), 56.0));
                kit::label(&resp, egui::Role::Button, &r.name);
                let art = Rect::from_center_size(rect.center(), Vec2::splat(44.0));
                let on = cur == Route::List(r.id.clone());
                let hv = ds::anim(ui.ctx(), resp.id.with("h"), on || resp.hovered(), ds::FAST);
                if hv > 0.01 {
                    ui.painter().rect_filled(art.expand(4.0), ds::r_s(), ds::active().gamma_multiply(hv));
                }
                match &r.id {
                    ListId::Local(_) if r.image.is_none() => self.mosaic(ui, &r.covers, art, 6.0, Icon::Playlist),
                    _ => self.image(ui, r.image.as_deref(), art, 6.0, ds::well()),
                }
                let resp = resp.on_hover_text(&r.name);
                if resp.clicked() {
                    go = Some(Route::List(r.id.clone()));
                }
                self.list_menu(&resp, &r.id);
            }
            go
        });
        if let Some(r) = go {
            self.go(r);
        }
    }

    /// Kenar çubuğu gezinme satırı: seçiliyken koyu zemin ve kutusuz beyaz ikon, değilken
    /// kutulu ikon (referans). Tıklandıysa true.
    /// Listenin üzerinde durulunca: ilk ekranın kapakları diske önden insin (açınca hazır).
    pub(crate) fn prefetch_list(&self, id: &ListId) {
        let (tracks, _, _) = self.tracks_of(id);
        let urls: Vec<String> = tracks.iter().take(30).filter_map(|t| t.artwork.as_deref().map(|u| crate::ui::data::art(u, 80.0))).collect();
        crate::ui::images::prefetch(urls.iter().map(String::as_str));
    }

    fn nav_row(&self, ui: &egui::Ui, row: Rect, icon: Icon, label: &str, selected: bool) -> bool {
        let resp = kit::click(ui, row, ("gezinme", label), label);
        let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
        if selected {
            ui.painter().rect_filled(row, ds::r_m(), ds::active());
        } else if hover > 0.0 {
            ui.painter().rect_filled(row, ds::r_m(), kit::with_alpha(ds::active(), (170.0 * hover) as u8));
        }
        let ib = Rect::from_min_size(pos2(row.left() + ROW_PAD, row.center().y - BOX / 2.0), Vec2::splat(BOX));
        if selected {
            icons::paint_at(ui.painter(), ib.center(), 24.0, icon, ds::text());
        } else {
            ui.painter().rect_filled(ib, ds::r_s(), ds::well());
            icons::paint_at(ui.painter(), ib.center(), 19.0, icon, ds::mix(ds::icon_color(), ds::text(), hover));
        }
        let font = if selected { ds::title_bold() } else { ds::title() };
        let lx = row.left() + ROW_PAD + BOX + LABEL_GAP;
        kit::text(ui, pos2(lx, row.center().y), Align2::LEFT_CENTER, label, font, ds::text(), row.right() - ROW_PAD - lx);
        kit::focus_ring(ui, &resp, row, ds::r_m());
        resp.clicked()
    }

    /// Arama kutusu: yazdıkça (kısa gecikmeyle) arar; Enter hemen arar ve geçmişe ekler;
    /// Esc temizler; ↓ sonuçlara geçer.
    pub(crate) fn search_field(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let focused = ui.memory(|m| m.focused()) == Some(ui.make_persistent_id("arama-kutusu"));
        // Telefonda Spotify'ın telefon uygulamasındaki gibi açık renkli kutu, koyu yazı.
        let phone = ds::phone() && !ds::is_light();
        let (fg, _hint) = if phone { (egui::Color32::from_rgb(18, 18, 18), egui::Color32::from_rgb(92, 92, 92)) } else { (ds::text(), ds::text2()) };
        if phone {
            ui.painter().rect_filled(rect, 8.0, egui::Color32::WHITE);
        } else {
            // Saydam kenar çubuklu temada (Chill Vibes) karışım koyulaşıyordu: düz öğe rengi.
            let idle = if ds::sidebar().a() < 255 { ds::item() } else { ds::mix(ds::sidebar(), ds::item(), 0.5) };
            let (rad, idle) = if crate::ui::chill::active() { (12.0, crate::ui::chill::spec::SEARCH) } else { (ds::r_m(), idle) };
            ui.painter().rect_filled(rect, rad, if focused { ds::item() } else { idle });
            if focused {
                ui.painter().rect_stroke(rect, ds::r_m(), egui::Stroke::new(1.0, ds::text3()), egui::StrokeKind::Inside);
            }
        }
        let chill = crate::ui::chill::active();
        icons::paint_at(ui.painter(), pos2(rect.left() + if chill { 26.0 } else { 20.0 }, rect.center().y), if chill { 23.0 } else { 20.0 }, Icon::Search, if phone { fg } else { ds::text2() });
        let clear_w = if self.search.is_empty() { 0.0 } else { 30.0 };
        // İpucu elle: egui odaktaki boş kutuda ipucunu göstermiyor (telefonda kutu açılışta odakta).
        if self.search.is_empty() {
            let (hint, font) = if ds::phone() && !ds::is_light() { (egui::Color32::from_rgb(92, 92, 92), egui::FontId::proportional(16.0)) } else { (ds::text2(), ds::body()) };
            // Chill: referanstaki gibi "Ne dinlemek istersin?" (18 px).
            let (text, font) = if crate::ui::chill::active() { (t!("chill.arama_bos"), crate::fonts::regular(18.0)) } else { (t!("kenar.ara"), font) };
            kit::text(ui, pos2(rect.left() + if crate::ui::chill::active() { 48.0 } else { 40.0 }, rect.center().y), egui::Align2::LEFT_CENTER, text, font, hint, rect.width() - 50.0);
        }
        let text_rect = Rect::from_min_max(pos2(rect.left() + 40.0, rect.top()), pos2(rect.right() - 10.0 - clear_w, rect.bottom()));
        let edit = egui::TextEdit::singleline(&mut self.search)
            .id(ui.make_persistent_id("arama-kutusu"))
            .frame(egui::Frame::NONE)
            .font(if phone { egui::FontId::proportional(16.0) } else { ds::body() })
            .text_color(fg)
            .align(egui::Align2::LEFT_CENTER)
            ;
        // Metin kutusu bütün yüksekliği kaplar: `ui.put` onu tek satır boyunda kutunun tepesine
        // koyuyordu; telefonda kutunun ortasına dokunmak "dışarıya dokunmak" sayılıp odak hiç
        // gelmiyordu (arama yazılamıyordu).
        let r = kit::put(ui, "arama-kutusu-yeri", text_rect, edit);
        kit::label(&r, egui::Role::TextInput, t!("kenar.ara"));
        if self.search_focus {
            r.request_focus();
            self.search_focus = false;
        }
        if r.gained_focus() && self.nav.cur != Route::Search {
            self.go(Route::Search);
        }
        if r.changed() {
            self.search_edit_at = Some(ui.input(|i| i.time));
            if self.nav.cur != Route::Search {
                self.go(Route::Search);
            }
        }
        if r.has_focus() {
            let (esc, down) = ui.input(|i| (i.key_pressed(Key::Escape), i.key_pressed(Key::ArrowDown)));
            if esc {
                self.search.clear();
                r.surrender_focus();
            }
            if down {
                // Sonuç listesinin ilk satırını seç; ↑↓ ve Enter oradan devam eder.
                ui.data_mut(|d| d.insert_temp(ui.make_persistent_id(("secili", "arama-parcalar")), 0usize));
                r.surrender_focus();
            }
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !self.search.trim().is_empty() {
            self.run_search(true);
        }
        if !self.search.is_empty() {
            let c = Rect::from_center_size(pos2(rect.right() - 22.0, rect.center().y), Vec2::splat(24.0));
            if IconButton::new(Icon::Close, t!("kenar.aramayi_temizle")).fg(ds::text2()).glyph(16.0).show(ui, c).clicked() {
                self.search.clear();
                self.search_focus = true;
            }
        }
    }

    /// Kenar çubuğundaki playlist'ler: önce Soundify'ın karışık listeleri, sonra servisler.
    /// Kenar çubuğu satırları. Her karede iki listeyi kopyalayıp metinleri yeniden biçimlemek
    /// yerine kütüphanenin parmak izi değişmedikçe önceki sonuç kullanılır.
    pub(crate) fn sidebar_rows(&self) -> std::sync::Arc<Vec<Row>> {
        let key = self.sidebar_fingerprint();
        if let Some((k, rows)) = &*self.sidebar_cache.borrow()
            && *k == key
        {
            return rows.clone();
        }
        let rows = std::sync::Arc::new(self.sidebar_rows_uncached());
        *self.sidebar_cache.borrow_mut() = Some((key, rows.clone()));
        rows
    }

    /// Kenar çubuğunu etkileyen her şeyin özeti (kopyalamadan, kilit altında).
    fn sidebar_fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        {
            let st = self.engine.state.lock().unwrap();
            for p in &st.playlists {
                (p.source, &p.id, &p.name, p.len, &p.image, p.made_for_you).hash(&mut h);
            }
            for p in &st.local_playlists {
                (p.id, &p.name, p.len, &p.covers).hash(&mut h);
            }
            if self.library_sort == 3 {
                for (c, _) in &st.recent_contexts {
                    if let crate::model::Context::List(l) = &c.ctx {
                        l.hash(&mut h);
                    }
                }
            }
        }
        (self.library_sort, &self.pinned, crate::i18n::lang()).hash(&mut h);
        for (k, v) in &self.custom_covers {
            (k, v).hash(&mut h);
        }
        h.finish()
    }

    fn sidebar_rows_uncached(&self) -> Vec<Row> {
        let locals = self.locals();
        let playlists = self.playlists();
        let mut rows: Vec<Row> = locals
            .into_iter()
            .map(|p| Row { id: ListId::Local(p.id), name: p.name, sub: format!("Soundify · {}", crate::ui::data::fmt_tracks(p.len as u64)), image: None, covers: p.covers, len: p.len })
            .chain(playlists.into_iter().filter(|p| !p.made_for_you || p.source == Source::Spotify).map(|p| {
                // Spotify'da sahip kullanıcı kimliği (okunmaz) geliyor: parça sayısı daha anlamlı.
                let sub = if p.len > 0 { format!("{} · {}", p.source.label(), crate::ui::data::fmt_tracks(p.len as u64)) } else { p.source.label().to_string() };
                Row { id: ListId::Playlist(p.source, p.id), name: p.name, sub, image: p.image, covers: Vec::new(), len: p.len as usize }
            }))
            .collect();
        // Kütüphaneyle aynı sıra ayarı: "Son çalınan" seçiliyse (varsayılan) son çalınan listeler
        // üstte; geçmişte olmayanlar kendi sırasıyla arkada.
        if self.library_sort == 3 {
            let recents = self.engine.state.lock().unwrap().recent_contexts.clone();
            let rrank = |r: &Row| recents.iter().position(|(c, _)| matches!(&c.ctx, crate::model::Context::List(l) if *l == r.id)).unwrap_or(usize::MAX);
            rows.sort_by_key(rrank);
        }
        // Sabitlenenler en üstte (sabitleme sırasıyla); alt satırları "Sabitlendi ·" ile başlar.
        let rank = |r: &Row| App::cover_key(&r.id).and_then(|k| self.pinned.iter().position(|p| *p == k)).unwrap_or(usize::MAX);
        rows.sort_by_key(rank);
        for r in rows.iter_mut().filter(|r| rank(r) != usize::MAX) {
            r.sub = t!("kenar.sabitlendi", alt = r.sub);
        }
        rows
    }

    /// Yerel müzik klasörü eklenmiş (parçalar taranmış ya da taranıyor).
    fn has_local_files(&self) -> bool {
        self.engine.state.lock().unwrap().lists.get(&ListId::LocalFiles).is_some_and(|l| !l.tracks.is_empty() || l.loading)
    }

    pub(crate) fn set_rail(&mut self, on: bool) {
        self.rail = on;
        let _ = self.engine.db.set("kenar_ray", if on { "1" } else { "0" });
    }
}
