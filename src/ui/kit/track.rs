//! Parça listesi: uygulamadaki tek satır bileşeni (listeler, albüm, sanatçı, arama, kuyruk).
//!
//! Kolonlar: # · kapak + başlık + sanatçı · albüm · eklenme · kalp · süre · ⋯. Dar alanda albüm
//! ve eklenme gizlenir. Tek tık seçer, çift tık / Enter / # simgesi çalar, ↑↓ seçimi gezdirir.
//! Uzun listelerde yalnız görünen satırlar çizilir (`viewport`). Yerel playlist ve kuyrukta
//! satırlar sürüklenerek sıralanır.

use eframe::egui::{self, Align2, Color32, Key, Rect, Sense, Stroke, Vec2, pos2, vec2};

use super::{
    button::{self, IconButton},
    focus_ring, label,
    menu::{Extra, Pick},
    space, text,
};
use crate::{
    engine::Cmd,
    icons::{self, Icon},
    model::{Context, ListId, PlayContext, Source, Track, fmt_duration},
    queue::QueueItem,
    ui::{App, Route, data::fmt_added, ds},
};

/// Satıra çift tıklayınca ne çalınacağı.
#[derive(Clone)]
pub(crate) enum PlayAs {
    /// Listeyi o parçadan (gösterilen sırayla).
    List(ListId),
    /// Liste dışı parçalar (albüm, sanatçı popüler, arama) bu bağlamla.
    Tracks(PlayContext),
    /// Kuyruktaki konuma atla (satır başına `QueueItem`).
    Queue(Vec<QueueItem>),
}

/// Sıralanabilir kolonlar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SortCol {
    Title,
    Artist,
    Album,
    Added,
    Duration,
    /// Kaç kez dinlendi (çalma geçmişi + içe aktarılan Spotify geçmişi).
    Plays,
    /// En son ne zaman dinlendi.
    Recent,
}

pub(crate) struct TrackList {
    pub salt: String,
    pub play: PlayAs,
    /// Kapak küçük resmi.
    pub cover: bool,
    pub album: bool,
    pub added: bool,
    /// Kaynak rozeti (karışık listelerde hangi servis).
    pub source_dot: bool,
    /// Yerel playlist: satır silme ve sürükleyip sıralama.
    pub local: Option<i64>,
    /// Düzenlenebilir Spotify playlist'i: satır menüsünde "çıkar".
    pub spotify_edit: bool,
    /// Kendi Spotify listesi: sürükleyip sıralama gerçek sırayı yazar (liste URI'si).
    pub spotify_list: Option<String>,
    /// Salt okunur liste/albüm: sürükleme yerel özel sırayı yazar (kv `ozel_sira:<anahtar>`).
    /// Yalnız sıralama/süzgeç kapalıyken verilir (satırlar ekrandaki sırayla).
    pub custom: Option<String>,
    /// Kuyruk: elle eklenenler sürüklenebilir (ilk `n` satır).
    pub queue_manual: usize,
    /// Numara yerine eklenme sırası yok: albümde disk sırası (1..), diğerlerinde liste sırası.
    pub numbers: bool,
    /// Dinlenme sayıları (parça sırasıyla); doluysa albüm sütununun yerinde gösterilir.
    pub plays: Vec<u64>,
    /// Albüm sütununun başlığı (podcast bölümlerinde "Yayın tarihi").
    pub album_head: &'static str,
    /// Chill Vibes tablosu (design/refs/2-chill-vibes.webp): yazılı sütun başlıkları, 52 pt
    /// kapak, kenardan kenara gri satır vurgusu, çalanda ▶, gün.ay.yıl eklenme tarihi. Davranış
    /// (seçim, sürükleme, menüler, geri al) aynı.
    pub chill: bool,
    /// Chill tablosunun yan boşluğu: kenardan kenara tablolarda (liste, albüm) 32, iç boşluklu
    /// gövdelerde 4.
    pub pad: f32,
}

impl TrackList {
    /// Bu tablonun satır yüksekliği.
    pub fn row_h(&self) -> f32 {
        if self.chill { crate::ui::chill::prefs::row_h() } else { ds::row_h() }
    }

    pub fn new(salt: impl Into<String>, play: PlayAs) -> Self {
        Self { salt: salt.into(), play, cover: true, album: true, added: false, source_dot: true, local: None, spotify_edit: false, spotify_list: None, custom: None, queue_manual: 0, numbers: true, plays: Vec::new(), album_head: t!("satir.album"), chill: crate::ui::chill::active(), pad: 4.0 }
    }
}

enum Act {
    Play(usize),
    Toggle,
    Artist(String),
    Album(String),
    Like(Track),
    Move(usize, usize),
}

/// Çıkarılmakta olan satır: önce kırmızımsı solup sola kayar (`FADE_OUT`), sonra komut gider.
pub(crate) struct Removing {
    pub key: (Source, String),
    /// Başladığı an (ilk karede damgalanır).
    pub at: f64,
    pub cmd: Option<Cmd>,
    /// Satırın son çizildiği liste ve ekrandaki üst kenarı (alttakiler buradan kayar).
    pub top: Option<(String, f32)>,
}

/// Satır çıkınca altındakiler bir satır aşağıdan yerine kayar (`SLIDE_UP`).
pub(crate) struct Collapse {
    pub salt: String,
    pub top: f32,
    pub at: f64,
}

/// Beğenilerden çıkarılan satır bu kadar süre soluk ve "Geri al" düğmesiyle bekler (fikir
/// değiştirmeye zaman kalsın), sonra kayarak çıkar.
pub(crate) const UNLIKE_GRACE: f64 = 3.2;

/// Beğeniden çıkarılmayı bekleyen parça.
pub(crate) struct Unliking {
    pub key: (Source, String),
    pub track: Track,
    pub at: f64,
}

const FADE_OUT: f64 = 0.24;
const SLIDE_UP: f64 = 0.26;
/// Sayfa açılınca satırlar sırayla belirir: satır başına gecikme ve görünme süresi.
const STAGGER: f64 = 0.022;
const APPEAR: f64 = 0.22;

/// Sürükleme durumu (liste kimliği, kaynak satır).
#[derive(Clone, Default)]
pub(crate) struct RowDrag {
    pub salt: String,
    pub from: usize,
}

impl App {
    /// Satırı animasyonla çıkar: önce söner, sonra `cmd` gider (hareket azaltıldıysa hemen).
    pub(crate) fn remove_with_fx(&mut self, t: &Track, cmd: Cmd) {
        if let Some(c) = self.removing.take().and_then(|r| r.cmd) {
            self.engine.send(c);
        }
        if self.reduce_motion {
            self.engine.send(cmd);
            return;
        }
        self.removing = Some(Removing { key: (t.source, t.id.clone()), at: f64::NAN, cmd: Some(cmd), top: None });
    }

    /// Beğeniden çıkar; beğeniler listesi açıksa satır hemen gitmez, `UNLIKE_GRACE` boyunca
    /// "Geri al" ile bekler. Yeniden basılırsa vazgeçilir.
    pub(crate) fn unlike_with_grace(&mut self, t: &Track, now: f64) {
        let key = (t.source, t.id.clone());
        if let Some(i) = self.unliking.iter().position(|u| u.key == key) {
            self.unliking.remove(i);
            return;
        }
        let in_liked = matches!(self.nav.cur, Route::List(ListId::LikedAll | ListId::Liked(_)));
        if !in_liked || self.reduce_motion {
            self.engine.send(Cmd::ToggleLike(t.clone()));
            return;
        }
        self.unliking.push(Unliking { key, track: t.clone(), at: now });
    }

    /// Oynatıcı ve büyük oynatıcıdaki kalp: beğenilmişse geri alma süreli çıkarma.
    pub(crate) fn toggle_like_ui(&mut self, t: &Track, liked: bool, now: f64) {
        ds::haptic(1);
        if liked || self.unlike_pending(t).is_some() {
            self.unlike_with_grace(t, now);
        } else {
            self.engine.send(Cmd::ToggleLike(t.clone()));
        }
    }

    /// Bekleyen beğeniden çıkarma mı (satırda soluk + "Geri al").
    pub(crate) fn unlike_pending(&self, t: &Track) -> Option<f64> {
        self.unliking.iter().find(|u| u.key.0 == t.source && u.key.1 == t.id).map(|u| u.at)
    }

    /// Her karenin başında: süresi dolan çıkarmayı gönder, kayma bitince temizle.
    pub(crate) fn tick_removal(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        // Geri alma süresi dolan beğeni çıkarmaları kayarak gider (sayfadan çıkıldıysa hemen).
        let in_liked = matches!(self.nav.cur, Route::List(ListId::LikedAll | ListId::Liked(_)));
        if !self.unliking.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        while let Some(i) = self.unliking.iter().position(|u| now - u.at >= UNLIKE_GRACE || !in_liked) {
            let u = self.unliking.remove(i);
            if in_liked {
                self.remove_with_fx(&u.track, Cmd::ToggleLike(u.track.clone()));
            } else {
                self.engine.send(Cmd::ToggleLike(u.track));
            }
        }
        if let Some(r) = &mut self.removing {
            if r.at.is_nan() {
                r.at = now;
            }
            crate::ui::ds::tick(ctx);
            if now - r.at >= FADE_OUT {
                let r = self.removing.take().unwrap();
                if let Some(c) = r.cmd {
                    self.engine.send(c);
                }
                if let Some((salt, top)) = r.top {
                    self.collapse = Some(Collapse { salt, top, at: now });
                }
            }
        }
        if let Some(c) = &self.collapse {
            if now - c.at > SLIDE_UP {
                self.collapse = None;
            } else {
                crate::ui::ds::tick(ctx);
            }
        }
    }

    /// Kolon başlığı satırı; tıklanan sıralama kolonunu `self.sort`'a yazar.
    pub(crate) fn track_header(&mut self, ui: &mut egui::Ui, tl: &TrackList, sortable: bool) {
        // Telefonda kolon yok: başlık satırı da yok.
        if ds::phone() {
            ui.add_space(ds::S1);
            return;
        }
        let w = ui.available_width();
        let r = space(ui, vec2(w, if tl.chill { 48.0 } else { 36.0 }));
        let cols = Cols::of(r.left(), w, tl);
        let head_font = if tl.chill { ds::body() } else { ds::small() };
        let mut col = |x: f32, align: Align2, name: &str, key: Option<SortCol>| {
            let g = super::galley(ui, name, head_font.clone(), ds::text2(), 200.0);
            let rect = align.anchor_size(pos2(x, r.center().y), g.size());
            let Some(k) = key.filter(|_| sortable) else {
                ui.painter().galley_with_override_text_color(rect.min, g, ds::text2());
                return;
            };
            let resp = super::click(ui, rect.expand(6.0), (tl.salt.as_str(), "sirala", name), &t!("satir.sirala", ad = name));
            let on = self.sort.map(|(c, _)| c) == Some(k);
            let c = ds::mix(ds::text2(), ds::text(), ds::anim(ui.ctx(), resp.id.with("h"), on || resp.hovered(), ds::FAST));
            ui.painter().galley_with_override_text_color(rect.min, g, c);
            if on {
                let asc = self.sort.is_some_and(|(_, a)| a);
                icons::paint_at(ui.painter(), pos2(rect.right() + 12.0, rect.center().y), 14.0, if asc { Icon::SortUp } else { Icon::SortDown }, ds::green());
            }
            if resp.clicked() {
                // Aynı kolona tekrar: yön değişir; üçüncüde sıralama kalkar.
                self.sort = match self.sort {
                    Some((c, true)) if c == k => Some((k, false)),
                    Some((c, false)) if c == k => None,
                    _ => Some((k, true)),
                };
            }
        };
        col(cols.num_x, Align2::CENTER_CENTER, "#", None);
        col(cols.title_x, Align2::LEFT_CENTER, t!("satir.baslik"), Some(SortCol::Title));
        if let Some(x) = cols.album_x {
            col(x, Align2::LEFT_CENTER, tl.album_head, Some(SortCol::Album));
        }
        if let Some(x) = cols.added_x {
            col(x, Align2::LEFT_CENTER, if tl.chill { t!("satir.eklenme_tarihi") } else { t!("satir.eklenme") }, Some(SortCol::Added));
        }
        if tl.chill {
            // Chill: saat simgesi yerine yazılı "Süre"; çizgi yok.
            col(cols.time_x, Align2::LEFT_CENTER, t!("satir.sure"), Some(SortCol::Duration));
            return;
        }
        let clock = pos2(cols.time_x, r.center().y);
        if sortable {
            let resp = super::click(ui, Rect::from_center_size(clock, Vec2::splat(24.0)), (tl.salt.as_str(), "sirala-sure"), t!("satir.sure_sirala"));
            let on = self.sort.map(|(c, _)| c) == Some(SortCol::Duration);
            icons::paint_at(ui.painter(), clock, 16.0, Icon::Clock, ds::mix(ds::text2(), ds::text(), ds::anim(ui.ctx(), resp.id.with("h"), on || resp.hovered(), ds::FAST)));
            if resp.clicked() {
                self.sort = match self.sort {
                    Some((SortCol::Duration, true)) => Some((SortCol::Duration, false)),
                    Some((SortCol::Duration, false)) => None,
                    _ => Some((SortCol::Duration, true)),
                };
            }
        } else {
            icons::paint_at(ui.painter(), clock, 16.0, Icon::Clock, ds::text2());
        }
        ui.painter().line_segment([r.left_bottom() + vec2(8.0, 0.0), r.right_bottom() - vec2(8.0, 0.0)], Stroke::new(1.0, ds::divider()));
        ui.add_space(ds::S2);
    }

    /// Satırlar. `rows`: gösterilecek parçaların `tracks` içindeki indeksleri (süzülmüş/sıralı).
    /// `viewport` verilirse (kaydırma alanının görünen kısmı) yalnız görünen satırlar çizilir.
    pub(crate) fn track_rows(&mut self, ui: &mut egui::Ui, tl: &TrackList, tracks: &[Track], rows: &[usize], viewport: Option<Rect>) {
        if ds::phone() {
            return self.phone_track_rows(ui, tl, tracks, rows, viewport);
        }
        let rh = tl.row_h();
        // Satır adımı: satır + egui'nin her ayırmadan sonra eklediği öğe boşluğu. Görünen satırların
        // hesabı ve atlanan satırların yerine konan boşluk bunu saymazsa çizilen her satır biraz
        // daha aşağı kayar (kaydırırken satırlar zıplar, içerik boyu görünen satır sayısıyla değişir).
        let pitch = row_pitch(ui, rh);
        let now = self.now();
        let current = now.track.as_ref().map(|t| (t.source, t.id.clone()));
        let w = ui.available_width();
        let cols = Cols::of(ui.cursor().left(), w, tl);
        let top = ui.cursor().top();
        let (first, last) = match viewport {
            Some(vp) => {
                let origin = ui.min_rect().top();
                let y0 = top - origin;
                visible_range(vp.top() - y0, vp.bottom() - y0, pitch, rows.len())
            }
            None => (0, rows.len()),
        };
        if first > 0 {
            ui.add_space(first as f32 * pitch);
        }
        let mut acts: Vec<Act> = Vec::new();
        let mut missing = Vec::new();
        let drag_here = self.row_drag.as_ref().is_some_and(|d| d.salt == tl.salt);
        // Sıralı/süzülmüş görünümde sürüklemek anlamsız: yalnız liste kendi sırasındayken.
        // (`custom` zaten yalnız sıralama/süzgeç kapalıyken verilir: ekran sırası = kayıtlı sıra.)
        let identity = rows.len() == tracks.len() && rows.iter().enumerate().all(|(k, &i)| k == i);
        let can_drag = |n: usize| ((tl.local.is_some() && identity) || ((tl.spotify_list.is_some() || tl.custom.is_some()) && rows.len() == tracks.len())) || n < tl.queue_manual;
        // Seçim ↑↓ ile (bu listede seçili satır varsa ve metin kutusu odakta değilse).
        let sel_id = ui.make_persistent_id(("secili", &tl.salt));
        let mut selected: Option<usize> = ui.data(|d| d.get_temp(sel_id));
        if let Some(s) = selected
            && !ui.ctx().text_edit_focused()
            && self.dialog.is_none()
        {
            let (up, down, enter) = ui.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Enter)));
            if up && s > 0 {
                selected = Some(s - 1);
            }
            if down && s + 1 < rows.len() {
                selected = Some(s + 1);
            }
            if enter && s < rows.len() {
                acts.push(Act::Play(s));
            }
            if up || down {
                ui.data_mut(|d| d.insert_temp(sel_id, selected.unwrap()));
                // Seçili satır görünür kalsın.
                let y = top + selected.unwrap() as f32 * pitch;
                ui.scroll_to_rect(Rect::from_min_size(pos2(ui.min_rect().left(), y), vec2(w, rh)), None);
            }
        }

        for (n, &i) in rows.iter().enumerate().take(last).skip(first) {
            let Some(t) = tracks.get(i) else { break };
            if !t.is_loaded() && t.source == Source::Spotify {
                missing.push(t.id.clone());
            }
            // Dokunmatikte satır sürüklenmez: parmakla kaydırma listenin kendisine gitsin.
            let sense = if can_drag(n) && !ds::TOUCH { Sense::click_and_drag() } else { Sense::click() };
            let (slot, resp) = ui.allocate_exact_size(vec2(w, rh), sense);
            // Efektler: çıkarılan satır söner ve sola kayar; çıkınca alttakiler yukarı kayar;
            // sayfa açılırken satırlar sırayla belirir.
            let t_now = ui.input(|i| i.time);
            let ease = |x: f64| (1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(3)) as f32;
            let gone = match self.removing.as_mut().filter(|r| r.key.0 == t.source && r.key.1 == t.id) {
                Some(r) => {
                    r.top = Some((tl.salt.clone(), slot.top()));
                    if r.at.is_nan() { 0.0 } else { ease((t_now - r.at) / FADE_OUT) }
                }
                None => 0.0,
            };
            let lift = self.collapse.as_ref().filter(|c| c.salt == tl.salt && slot.top() >= c.top - 1.0).map_or(0.0, |c| rh * (1.0 - ease((t_now - c.at) / SLIDE_UP)));
            let k = n.saturating_sub(first) as f64;
            let appear = if self.reduce_motion || k > 18.0 { 1.0 } else { ease((t_now - self.route_changed_at - k * STAGGER) / APPEAR) };
            if appear < 1.0 {
                crate::ui::ds::tick(ui.ctx());
            }
            let rect = slot.translate(vec2(-22.0 * gone, lift + 8.0 * (1.0 - appear)));
            let opacity = ui.opacity();
            let pending = self.unlike_pending(t);
            ui.set_opacity(opacity * appear * (1.0 - gone) * if pending.is_some() { 0.5 } else { 1.0 });
            if gone > 0.0 {
                ui.painter().rect_filled(rect, 6.0, super::with_alpha(ds::danger(), 30));
            }
            label(&resp, egui::Role::Button, if t.is_loaded() { &t.title } else { t!("satir.yukleniyor") });
            let this = current.as_ref().is_some_and(|(s, id)| *s == t.source && *id == t.id);
            let over = resp.contains_pointer() || resp.context_menu_opened();
            let is_sel = selected == Some(n);
            let hover = ds::anim(ui.ctx(), resp.id.with("h"), over, ds::FAST);
            if tl.chill {
                // Kenardan kenara düz gri şerit: çalan, seçili ya da üzerine gelinen satır.
                let k = if this || is_sel { 1.0 } else { hover };
                if k > 0.0 {
                    // Kartın grisinde referanstaki koyu gri bant (218); başka zeminde saydam ton.
                    let band = if tl.pad < 16.0 { super::with_alpha(CHILL_ROW_TINT, (CHILL_ROW_ALPHA as f32 * k) as u8) } else { super::with_alpha(crate::ui::chill::spec::ROW_ON, (255.0 * k) as u8) };
                    ui.painter().rect_filled(rect, if tl.pad < 16.0 { 10.0 } else { 0.0 }, band);
                }
            } else {
                let bg = if is_sel { ds::active() } else { kit_mix_alpha(ds::item(), hover) };
                if this {
                    ui.painter().rect_filled(rect, 8.0, super::with_alpha(ds::green(), 14));
                }
                if bg != Color32::TRANSPARENT {
                    ui.painter().rect_filled(rect, 8.0, bg);
                }
            }
            focus_ring(ui, &resp, rect, 6.0);
            let cy = rect.center().y;
            let accent = if this && !tl.chill { ds::green() } else { ds::text() };

            // # sütunu: numara · çalıyorsa ekolayzır · üzerine gelince oynat/duraklat
            let num = Rect::from_center_size(pos2(cols.num_x, cy), Vec2::splat(30.0));
            if over {
                let name = if this && now.playing { t!("ortak.duraklat") } else { t!("ortak.cal") };
                let ic = if this && now.playing { Icon::Pause } else { Icon::Play };
                if IconButton::new(ic, name).id((tl.salt.as_str(), "cal", n)).fg(ds::text()).glyph(16.0).show(ui, num).clicked() {
                    acts.push(if this { Act::Toggle } else { Act::Play(n) });
                }
            } else if this && tl.chill {
                // Chill: çalan satırda sade ▶ (duraklatılmışsa da).
                icons::paint_at(ui.painter(), num.center(), 16.0, Icon::Play, ds::text());
            } else if this && now.playing {
                equalizer(ui, Rect::from_center_size(num.center(), Vec2::splat(14.0)), true);
            } else if tl.numbers {
                let f = if tl.chill { crate::fonts::regular(17.0) } else { ds::body() };
                text(ui, num.center(), Align2::CENTER_CENTER, &(n + 1).to_string(), f, if this && !tl.chill { ds::green() } else { ds::text2() }, 40.0);
            }

            // Başlık + sanatçı(lar)
            let mut tx = cols.title_x;
            let (cs, cr) = if tl.chill { (52.0, 6.0) } else { (40.0, 4.0) };
            if tl.cover {
                let c = Rect::from_min_size(pos2(tx, cy - cs / 2.0), Vec2::splat(cs));
                self.image(ui, t.artwork.as_deref(), c, cr, ds::well());
                tx = c.right() + if tl.chill { 12.0 } else { 12.0 };
            }
            let tw = (cols.title_end - tx - 8.0).max(60.0);
            let (tf, af) = if tl.chill { (crate::fonts::regular(17.5), crate::fonts::regular(15.0)) } else { (ds::title(), ds::small()) };
            text(ui, pos2(tx, cy - 1.0), Align2::LEFT_BOTTOM, if t.is_loaded() { &t.title } else { "…" }, tf, accent, tw);
            let mut ax = tx;
            if tl.source_dot && !tl.chill {
                ui.painter().circle_filled(pos2(ax + 3.5, cy + 10.0), 3.0, ds::source(t.source));
                ax += 12.0;
            }
            if !t.artist.is_empty()
                && let (_, Some(key)) = button::artist_links(ui, pos2(ax, cy + 2.0), Align2::LEFT_TOP, (tl.salt.as_str(), n), t, af.clone(), ds::text2(), tw - (ax - tx))
            {
                acts.push(Act::Artist(key));
            }
            if let (Some(x), Some(p)) = (cols.album_x, tl.plays.get(i).filter(|p| **p > 0)) {
                text(ui, pos2(x, cy), Align2::LEFT_CENTER, &crate::ui::data::grouped(*p), ds::small(), ds::text2(), cols.album_w - 16.0);
            } else if let Some(x) = cols.album_x
                && !t.album.is_empty()
                && tl.plays.is_empty()
            {
                let maxw = cols.album_w - 16.0;
                let f = if tl.chill { crate::fonts::regular(15.5) } else { ds::small() };
                if t.source == Source::Spotify {
                    let (_, clicked) = button::link(ui, pos2(x, cy), Align2::LEFT_CENTER, (tl.salt.as_str(), "album", n), &t.album, f, ds::text2(), maxw);
                    if clicked {
                        acts.push(Act::Album(t.id.clone()));
                    }
                } else {
                    text(ui, pos2(x, cy), Align2::LEFT_CENTER, &t.album, f, ds::text2(), maxw);
                }
            }
            if let (Some(x), Some(at)) = (cols.added_x, t.added_at) {
                if tl.chill {
                    text(ui, pos2(x, cy), Align2::LEFT_CENTER, &crate::ui::data::fmt_day(at), crate::fonts::regular(15.5), ds::text2(), 130.0);
                } else {
                    text(ui, pos2(x, cy), Align2::LEFT_CENTER, &fmt_added(at), ds::small(), ds::text2(), 130.0);
                }
            }
            // Kalp (beğenildiyse hep, değilse üzerine gelince ⊕), süre, menü. Çıkarılmayı
            // bekleyen satırda ⊕ ve solunda "Geri al" (kalan süre dolan halkayla).
            let liked = self.is_liked(t) && pending.is_none();
            // Chill: kalp yalnız üzerine gelince (referansta satırda kalp yok).
            if (liked && !tl.chill) || over || pending.is_some() {
                let h = Rect::from_center_size(pos2(cols.time_x - if tl.chill { 30.0 } else { 46.0 }, cy), Vec2::splat(20.0));
                if button::heart(ui, h, (tl.salt.as_str(), n), liked).clicked() {
                    acts.push(Act::Like(t.clone()));
                }
            }
            if let Some(at) = pending {
                let left = (1.0 - (t_now - at) / UNLIKE_GRACE).clamp(0.0, 1.0) as f32;
                let anchor = pos2(cols.time_x - 70.0, cy);
                ui.set_opacity(opacity);
                let (pr, presp) = button::pill(ui, anchor, Align2::RIGHT_CENTER, (tl.salt.as_str(), "geri-al", n), t!("ortak.geri_al"), None);
                // Kalan süre: düğmenin altında incelen çizgi.
                ui.painter().line_segment([pos2(pr.left() + 10.0, pr.bottom() + 3.0), pos2(pr.left() + 10.0 + (pr.width() - 20.0) * left, pr.bottom() + 3.0)], Stroke::new(2.0, ds::green()));
                if presp.clicked() {
                    acts.push(Act::Like(t.clone()));
                }
                ui.set_opacity(opacity * appear * 0.5);
            }
            if t.duration_ms > 0 {
                if tl.chill {
                    text(ui, pos2(cols.time_x, cy), Align2::LEFT_CENTER, &fmt_duration(t.duration_ms), crate::fonts::regular(15.5), ds::text2(), 60.0);
                } else {
                    text(ui, pos2(cols.time_x, cy), Align2::CENTER_CENTER, &fmt_duration(t.duration_ms), ds::time(), ds::text2(), 60.0);
                }
            }
            let mut extras = Vec::new();
            if let Some(pid) = tl.local {
                extras.push(Extra::RemoveFromLocal(pid, i));
            }
            if tl.spotify_edit {
                extras.push(Extra::RemoveFromSpotify(i));
            }
            if let PlayAs::Queue(items) = &tl.play
                && let Some(q) = items.get(i)
            {
                extras.push(Extra::RemoveFromQueue(*q));
            }
            if matches!(&tl.play, PlayAs::List(ListId::Radio | ListId::Station | ListId::Mix(_))) {
                extras.push(Extra::Hide);
            }
            if over || ds::TOUCH || (tl.chill && this) || super::menu::row_menu_active(ui, (tl.salt.as_str(), n)) {
                let m = Rect::from_center_size(pos2(cols.menu_x, cy), Vec2::splat(30.0));
                if self.track_menu_button(ui, m, (tl.salt.as_str(), n), t, &extras) == Some(Pick::PlayNow) {
                    acts.push(Act::Play(n));
                }
            }
            if self.track_menu(&resp, t, &extras) == Some(Pick::PlayNow) {
                acts.push(Act::Play(n));
            }
            if resp.clicked() && ds::TOUCH {
                // Telefonda seçim yok: dokunuş çalar (çalanınsa duraklatır).
                acts.push(if this { Act::Toggle } else { Act::Play(n) });
            } else if resp.clicked() {
                ui.data_mut(|d| d.insert_temp(sel_id, n));
                selected = Some(n);
            }
            if resp.double_clicked() && !ds::TOUCH {
                acts.push(if this { Act::Toggle } else { Act::Play(n) });
            }
            // Sürükle-bırak sıralama
            if can_drag(n) && !ds::TOUCH {
                if over && !drag_here {
                    icons::paint_at(ui.painter(), pos2(rect.left() + if tl.chill { 12.0 } else { 6.0 }, cy), 14.0, Icon::Drag, ds::text3());
                }
                if resp.drag_started() {
                    self.row_drag = Some(RowDrag { salt: tl.salt.clone(), from: n });
                }
            }
            ui.set_opacity(opacity);
        }
        if last < rows.len() {
            ui.add_space((rows.len() - last) as f32 * pitch);
            // Aşağıdaki satırların kapakları diske önden insin (kaydırınca hazır).
            if tl.cover {
                let px = 40.0 * ui.ctx().pixels_per_point();
                let urls: Vec<String> = rows[last..rows.len().min(last + 60)].iter().filter_map(|&i| tracks.get(i)?.artwork.as_deref().map(|u| crate::ui::data::art(u, px))).collect();
                crate::ui::images::prefetch(urls.iter().map(String::as_str));
            }
        }
        // Sürükleniyorsa bırakılacak yeri çizgiyle göster; bırakınca taşı.
        if let Some(d) = self.row_drag.clone().filter(|d| d.salt == tl.salt) {
            let limit = if tl.local.is_some() || tl.spotify_list.is_some() || tl.custom.is_some() { rows.len() } else { tl.queue_manual };
            if let Some(p) = ui.ctx().pointer_interact_pos() {
                let to = (((p.y - top) / pitch).round().max(0.0) as usize).min(limit);
                let y = top + to as f32 * pitch;
                ui.painter().line_segment([pos2(ui.min_rect().left() + 8.0, y), pos2(ui.min_rect().left() + w - 8.0, y)], Stroke::new(2.0, ds::green()));
                if ui.input(|i| i.pointer.any_released()) {
                    let dest = if to > d.from { to - 1 } else { to };
                    if dest != d.from && d.from < limit {
                        acts.push(Act::Move(d.from, dest));
                    }
                    self.row_drag = None;
                }
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            } else {
                self.row_drag = None;
            }
        }
        self.request_meta(missing);
        for a in acts {
            match a {
                Act::Play(n) => self.play_rows(tl, tracks, rows, n),
                Act::Toggle => self.engine.send(Cmd::TogglePlay),
                Act::Artist(k) => self.go(Route::Artist(k)),
                Act::Album(track) => self.go(Route::Album(format!("parca:{track}"))),
                // Beğeniler listesinde kalbi kapatmak satırı da kaldırır: önce sönsün.
                // Beğenilerde: çıkarma geri alma süresiyle bekler; bekleyen satıra yeniden basmak vazgeçer.
                Act::Like(t) if self.is_liked(&t) || self.unlike_pending(&t).is_some() => {
                    let now = ui.input(|i| i.time);
                    self.unlike_with_grace(&t, now);
                }
                Act::Like(t) => self.engine.send(Cmd::ToggleLike(t)),
                Act::Move(from, to) => match (&tl.play, tl.local) {
                    (_, Some(pid)) => self.engine.send(Cmd::MoveInLocal { id: pid, from: rows[from], to: rows[to] }),
                    _ if tl.spotify_list.is_some() => {
                        if let Some(t) = tracks.get(rows[from]) {
                            self.engine.send(Cmd::MoveInSpotify { uri: tl.spotify_list.clone().unwrap(), from, to, track: t.id.clone() });
                        }
                    }
                    _ if tl.custom.is_some() => self.custom_move(tl.custom.as_deref().unwrap(), tracks, rows, from, to),
                    (PlayAs::Queue(_), None) => self.engine.send(Cmd::QueueMove { from, to }),
                    _ => {}
                },
            }
        }
    }

    /// Telefon satırları (masaüstü satırının dar hali): kapak, başlık (çalıyorsa yeşil),
    /// kaynak noktası ve sanatçı; sağda "⋯". Kolon, numara, süre, kalp yok. Dokununca çalar
    /// (çalanınsa duraklatır), uzun basınca ya da "⋯" ile alttan açılan menü.
    fn phone_track_rows(&mut self, ui: &mut egui::Ui, tl: &TrackList, tracks: &[Track], rows: &[usize], viewport: Option<Rect>) {
        let row_h = ds::PHONE_ROW_H;
        let pitch = row_pitch(ui, row_h);
        let now = self.now();
        let current = now.track.as_ref().map(|t| (t.source, t.id.clone()));
        let w = ui.available_width();
        let top = ui.cursor().top();
        let (first, last) = match viewport {
            Some(vp) => {
                let y0 = top - ui.min_rect().top();
                visible_range(vp.top() - y0, vp.bottom() - y0, pitch, rows.len())
            }
            None => (0, rows.len()),
        };
        if first > 0 {
            ui.add_space(first as f32 * pitch);
        }
        let mut acts: Vec<Act> = Vec::new();
        let mut missing = Vec::new();
        for (n, &i) in rows.iter().enumerate().take(last).skip(first) {
            let Some(t) = tracks.get(i) else { break };
            if !t.is_loaded() && t.source == Source::Spotify {
                missing.push(t.id.clone());
            }
            let (slot, resp) = ui.allocate_exact_size(vec2(w, row_h), Sense::click());
            label(&resp, egui::Role::Button, if t.is_loaded() { &t.title } else { t!("satir.yukleniyor") });
            let this = current.as_ref().is_some_and(|(s, id)| *s == t.source && *id == t.id);
            let pending = self.unlike_pending(t);
            // Sayfa açılınca satırlar sırayla, hafifçe aşağıdan yükselerek belirir.
            let t_now = ui.input(|i| i.time);
            let k = n.saturating_sub(first) as f64;
            let appear = if self.reduce_motion || k > 14.0 { 1.0 } else { (((t_now - self.route_changed_at - k * 0.03) / 0.3).clamp(0.0, 1.0)) as f32 };
            let appear = 1.0 - (1.0 - appear).powi(3);
            if appear < 1.0 {
                crate::ui::ds::tick(ui.ctx());
            }
            let rect = slot.translate(vec2(0.0, 12.0 * (1.0 - appear)));
            let opacity = ui.opacity();
            ui.set_opacity(opacity * appear * if pending.is_some() { 0.5 } else { 1.0 });
            if this {
                ui.painter().rect_filled(rect.expand2(vec2(8.0, 0.0)), 8.0, super::with_alpha(ds::green(), 14));
            }
            let press = ds::anim(ui.ctx(), resp.id.with("bas"), ds::pressed(&resp) || resp.context_menu_opened(), ds::FAST);
            if press > 0.0 {
                ui.painter().rect_filled(rect.expand2(vec2(8.0, 0.0)), 8.0, kit_mix_alpha(ds::hover(), press));
            }
            let cy = rect.center().y;
            let mut tx = rect.left();
            if tl.cover {
                let c = Rect::from_min_size(pos2(tx, cy - 24.0), Vec2::splat(48.0));
                self.image(ui, t.artwork.as_deref(), c, 4.0, ds::well());
                tx = c.right() + 12.0;
            }
            let menu = Rect::from_center_size(pos2(rect.right() - 14.0, cy), vec2(40.0, 44.0));
            let tw = (menu.left() - tx - 4.0).max(60.0);
            let accent = if this { ds::green() } else { ds::text() };
            text(ui, pos2(tx, cy - 1.0), Align2::LEFT_BOTTOM, if t.is_loaded() { &t.title } else { "…" }, ds::title(), accent, tw);
            let mut ax = tx;
            if this && now.playing {
                equalizer(ui, Rect::from_center_size(pos2(ax + 6.0, cy + 11.0), Vec2::splat(12.0)), true);
                ax += 18.0;
            }
            if self.is_liked(t) && pending.is_none() {
                icons::paint_at(ui.painter(), pos2(ax + 6.0, cy + 11.0), 13.0, Icon::HeartFill, ds::green());
                ax += 18.0;
            }
            if tl.source_dot {
                ui.painter().circle_filled(pos2(ax + 3.5, cy + 11.0), 3.0, ds::source(t.source));
                ax += 12.0;
            }
            let sub = if t.artist.is_empty() { t.album.as_str() } else { t.artist.as_str() };
            text(ui, pos2(ax, cy + 3.0), Align2::LEFT_TOP, sub, ds::small(), ds::text2(), tw - (ax - tx));
            let mut extras = Vec::new();
            if let Some(pid) = tl.local {
                extras.push(Extra::RemoveFromLocal(pid, i));
            }
            if tl.spotify_edit {
                extras.push(Extra::RemoveFromSpotify(i));
            }
            if let PlayAs::Queue(items) = &tl.play
                && let Some(q) = items.get(i)
            {
                extras.push(Extra::RemoveFromQueue(*q));
            }
            if matches!(&tl.play, PlayAs::List(ListId::Radio | ListId::Station | ListId::Mix(_))) {
                extras.push(Extra::Hide);
            }
            if self.track_menu_button(ui, menu, (tl.salt.as_str(), n), t, &extras) == Some(Pick::PlayNow) {
                acts.push(Act::Play(n));
            }
            if self.track_menu(&resp, t, &extras) == Some(Pick::PlayNow) {
                acts.push(Act::Play(n));
            }
            if resp.clicked() {
                ds::haptic(0);
                acts.push(if this { Act::Toggle } else { Act::Play(n) });
            }
            ui.set_opacity(opacity);
        }
        if last < rows.len() {
            ui.add_space((rows.len() - last) as f32 * pitch);
            if tl.cover {
                let px = 48.0 * ui.ctx().pixels_per_point();
                let urls: Vec<String> = rows[last..rows.len().min(last + 40)].iter().filter_map(|&i| tracks.get(i)?.artwork.as_deref().map(|u| crate::ui::data::art(u, px))).collect();
                crate::ui::images::prefetch(urls.iter().map(String::as_str));
            }
        }
        self.request_meta(missing);
        for a in acts {
            match a {
                Act::Play(n) => self.play_rows(tl, tracks, rows, n),
                Act::Toggle => self.engine.send(Cmd::TogglePlay),
                _ => {}
            }
        }
    }

    /// Gösterilen sırayla çal: süzülmemiş/sıralanmamış listede liste bağlamı, değilse görünen
    /// parçalar aynı bağlam adıyla.
    fn play_rows(&mut self, tl: &TrackList, tracks: &[Track], rows: &[usize], n: usize) {
        // Liste kendi sırasında gösteriliyorsa (ilk k satır dahil) listenin bağlamıyla çal.
        let identity = rows.iter().enumerate().all(|(k, &i)| k == i);
        match &tl.play {
            PlayAs::List(id) if identity => self.engine.send(Cmd::PlayFrom(id.clone(), rows[n])),
            PlayAs::List(id) => {
                let name = self.engine.state.lock().unwrap().list_name(id);
                let shown: Vec<Track> = rows.iter().filter_map(|&i| tracks.get(i).cloned()).collect();
                self.engine.send(Cmd::PlayTracks { tracks: shown, start: n, ctx: PlayContext::new(Context::List(id.clone()), name) });
            }
            PlayAs::Tracks(ctx) => {
                let shown: Vec<Track> = rows.iter().filter_map(|&i| tracks.get(i).cloned()).collect();
                self.engine.send(Cmd::PlayTracks { tracks: shown, start: n, ctx: ctx.clone() });
            }
            PlayAs::Queue(items) => {
                if let Some(q) = items.get(rows[n]) {
                    self.engine.send(Cmd::JumpQueue(*q));
                }
            }
        }
    }
}

/// Üzerine gelme zemini: tam renk `c`, oran kadar görünür.
fn kit_mix_alpha(c: Color32, t: f32) -> Color32 {
    if t <= 0.0 { Color32::TRANSPARENT } else { super::with_alpha(c, (255.0 * t) as u8) }
}

/// Kolon konumları (satır başlığıyla satırlar aynı hesabı kullanır).
struct Cols {
    /// "#" sütununun ortası.
    num_x: f32,
    /// Satır menüsünün ("⋯") ortası.
    menu_x: f32,
    title_x: f32,
    title_end: f32,
    album_x: Option<f32>,
    album_w: f32,
    added_x: Option<f32>,
    time_x: f32,
}

/// Satırların gerçek adımı (satır yüksekliği + düzenin öğe boşluğu).
fn row_pitch(ui: &egui::Ui, row_h: f32) -> f32 {
    row_h + ui.spacing().item_spacing.y
}

/// Sanal listede çizilecek satırlar `[first, last)`: görünen alanın (satırların başına göre)
/// üst ve alt kenarı, satır adımı, satır sayısı. Görünen alan satırların tamamen altında ya da
/// üstünde kalsa bile aralık geçerli olur (`first <= last <= n`).
pub(crate) fn visible_range(top: f32, bottom: f32, pitch: f32, n: usize) -> (usize, usize) {
    if n == 0 || pitch <= 0.0 {
        return (0, n);
    }
    let first = ((top / pitch).floor().max(0.0) as usize).min(n);
    let last = (((bottom / pitch).ceil().max(0.0) as usize) + 1).min(n).max(first);
    (first, last)
}

impl Cols {
    /// `x0`: satırın sol kenarı (ekran koordinatı), `w`: satır genişliği.
    fn of(x0: f32, w: f32, tl: &TrackList) -> Self {
        if tl.chill {
            return Self::chill(x0, w, tl);
        }
        let left = x0 + 48.0;
        let time_x = x0 + w - 76.0;
        let show_album = (tl.album || !tl.plays.is_empty()) && w > 600.0;
        let show_added = tl.added && w > 940.0;
        let added_w = if show_added { 140.0 } else { 0.0 };
        let right = time_x - 70.0 - added_w;
        let (album_x, album_w) = if show_album {
            let x = left + (right - left) * 0.55;
            (Some(x), right - x)
        } else {
            (None, 0.0)
        };
        Self {
            num_x: x0 + 24.0,
            menu_x: x0 + w - 22.0,
            title_x: left,
            title_end: album_x.unwrap_or(right),
            album_x,
            album_w,
            added_x: show_added.then_some(right),
            time_x,
        }
    }
}

impl Cols {
    /// Chill tablosu (referansın oranları): # · kapak+başlık · albüm (%45) · eklenme (%77) ·
    /// süre (%89) · ⋯. Dar tabloda önce eklenme, sonra albüm düşer.
    fn chill(x0: f32, w: f32, tl: &TrackList) -> Self {
        let pad = tl.pad;
        // Referans (1123 geniş kart): ⋯ sağdan 41, Süre 119, Eklenme tarihi 247, Albüm %44.7.
        let menu_x = x0 + w - 41.0;
        let time_x = x0 + w - 119.0;
        let show_added = tl.added && w > 860.0;
        let show_album = (tl.album || !tl.plays.is_empty()) && w > 620.0;
        let added_x = show_added.then(|| x0 + w - 247.0);
        let album_x = show_album.then(|| x0 + w * if show_added { 0.447 } else { 0.52 });
        let album_end = added_x.unwrap_or(time_x - 30.0);
        Self {
            num_x: x0 + pad + 4.0,
            menu_x,
            title_x: x0 + pad + 42.0,
            title_end: album_x.unwrap_or(album_end) - 8.0,
            album_x,
            album_w: album_x.map_or(0.0, |a| album_end - a),
            added_x,
            time_x,
        }
    }
}

/// Chill satır vurgusu (buzlu kartın üstünde gri).
const CHILL_ROW_TINT: Color32 = Color32::from_rgb(110, 106, 122);
const CHILL_ROW_ALPHA: u8 = 34;

/// "Çalıyor" göstergesi: üç ekolayzır çubuğu. Animasyon yalnız çalarken ve hareket
/// azaltılmamışken (durağan hâli de anlaşılır).
pub(crate) fn equalizer(ui: &egui::Ui, rect: Rect, animate: bool) {
    let animate = animate && !ds::reduced(ui.ctx());
    let t = ui.input(|i| i.time) as f32;
    // Her çubuk iki farklı hızda sinüsün toplamı: düzenli salınım yerine canlı, müziğe benzer
    // bir kıpırtı. Saniyede 30 kare akıcı görünmeye yeter.
    const FAST: [f32; 3] = [9.4, 12.1, 8.2];
    const SLOW: [f32; 3] = [4.9, 6.7, 5.8];
    const REST: [f32; 3] = [0.5, 0.9, 0.65];
    let bw = rect.width() / 5.0;
    for i in 0..3 {
        let k = if animate {
            let a = (t * FAST[i] + i as f32 * 1.9).sin();
            let b = (t * SLOW[i] + i as f32 * 0.7).sin();
            (0.5 + 0.32 * a + 0.18 * b).clamp(0.0, 1.0)
        } else {
            REST[i]
        };
        let h = rect.height() * (0.28 + 0.72 * k);
        let x = rect.left() + i as f32 * bw * 2.0;
        ui.painter().rect_filled(Rect::from_min_max(pos2(x, rect.bottom() - h), pos2(x + bw, rect.bottom())), bw / 2.0, ds::green());
    }
    if animate {
        crate::ui::ds::tick_hz(ui.ctx(), 30.0);
    }
}

#[cfg(test)]
mod tests {
    use super::visible_range;

    /// Sanal listenin aralığı: görünen alan satırlarla örtüşür, liste kısalınca (süzgeç) ya da
    /// görünen alan satırların dışına düşünce aralık geçerli kalır.
    #[test]
    fn visible_range_covers_viewport_and_stays_valid() {
        // 1000 satır, adım 60, görünen alan 600..1200: satır 10'dan 21'e (alt kenar + bir satır).
        assert_eq!(visible_range(600.0, 1200.0, 60.0, 1000), (10, 21));
        // Görünen alan satırların üstünde (afiş/başlık görünürken): ilk satırlar çizilir.
        assert_eq!(visible_range(-300.0, 200.0, 60.0, 1000), (0, 5));
        // Süzgeçle liste kısaldı ama kaydırma eski uzun listedeki yerde: aralık boş ama geçerli.
        let (a, b) = visible_range(9_000.0, 9_600.0, 60.0, 8);
        assert!(a <= b && b <= 8);
        assert_eq!(visible_range(0.0, 600.0, 60.0, 0), (0, 0));
        // Her görünen satır aralıkta: alanın her y'si için satırı çizilir.
        for top in [0.0f32, 37.0, 599.0, 4321.0] {
            let (a, b) = visible_range(top, top + 700.0, 64.0, 500);
            let lo = (top / 64.0).floor() as usize;
            let hi = (((top + 700.0) / 64.0).floor() as usize).min(499);
            assert!(a <= lo && hi < b, "{top}: {a}..{b} ⊉ {lo}..={hi}");
        }
    }
}
