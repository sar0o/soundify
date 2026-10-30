//! Büyük oynatıcı: içerik alanını kaplayan, kapağın bulanık renkleriyle canlanan sahne.
//!
//! Sekmeler (kayan vurguyla): **Oynatıcı** · **Sözler** · **Yorumlar** (SoundCloud).
//!
//! - Oynatıcı: duraklayınca hafifçe küçülen büyük kapak (arkasında kendi renginde parıltı;
//!   tıklayınca çal/duraklat), bağlam, başlık, sanatçılar, eylemler (kalp, playlist'e ekle,
//!   radyo, bağlantı, menü), SoundCloud'da yorum işaretli dalga formu, süreler, denetimler,
//!   ses; altta sıradaki parça ve çalan söz satırının önizlemesi.
//! - Sözler: çalan satır ortada; satırlar yaylanarak kayar, çalan satır soldan sağa dolar
//!   (kelime zamanı varsa kelime kelime), enstrümantal aralarda nefes alan noktalar. Satıra
//!   tıklayınca o ana atlanır; elle kaydırınca takip birkaç saniye durur, "Şarkıya dön" ile
//!   hemen döner. Yazı boyu ayarlanır ve hatırlanır.
//! - Yorumlar: SoundCloud'un zaman damgalı yorumları; çalan ana yakın olanlar vurgulu.
//!
//! Esc geri döner. Zemin yalnız bu sayfa açıkken ve çalarken yavaşça dolaşır.

use eframe::egui::{self, Align2, Color32, Rect, Sense, Vec2, pos2, vec2};

use crate::{
    engine::Cmd,
    icons::{self, Icon},
    model::{Lyrics, Source, Track, fmt_duration},
    queue::{QueueItem, Repeat},
    ui::{
        App, Route,
        data::{Now, context_route},
        ds, images,
        kit::{self, button, button::IconButton, slider, states},
    },
};

/// Söz ekranının kayma ve geçiş durumu (parça değişince sıfırlanır).
pub(crate) struct LyricsView {
    track: String,
    scroll: f32,
    active: Option<usize>,
    prev: Option<usize>,
    changed_at: f64,
    /// Elle kaydırılan an: birkaç saniye otomatik takip durur.
    touched: f64,
    /// Yazı boyu (0..=3), kalıcı.
    pub size: u8,
}

impl LyricsView {
    pub fn new(size: u8) -> Self {
        Self { track: String::new(), scroll: 0.0, active: None, prev: None, changed_at: f64::NEG_INFINITY, touched: f64::NEG_INFINITY, size: size.min(3) }
    }
}

const SIZES: [f32; 4] = [24.0, 30.0, 36.0, 44.0];
/// Elle kaydırmadan sonra takibin yeniden başlaması (sn).
const FOLLOW_AFTER: f64 = 4.0;

fn cubic_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

impl App {
    pub(crate) fn now_playing_page(&mut self, ui: &mut egui::Ui) {
        let now = self.now();
        let Some(t) = now.track.clone() else {
            states::empty(ui, "simdi-bos", Icon::Headphones, "Şu an bir şey çalmıyor", "Bir liste ya da parça seçince burada büyük kapağıyla görünür.", None);
            return;
        };
        if self.requested_pages.insert(format!("soz:{}", t.id)) {
            self.engine.send(Cmd::LoadLyrics(t.clone()));
        }
        if t.source == Source::SoundCloud {
            self.request_comments(&t.id);
        }
        let lyrics = self.engine.state.lock().unwrap().lyrics.clone().filter(|(id, _)| *id == t.id).map(|(_, r)| r);
        let has_lyrics = matches!(lyrics, Some(Ok(Some(_))));
        let t_now = ui.input(|i| i.time);
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        let stage = Rect::from_min_max(area.min, pos2(area.right(), area.bottom() - ds::S3));

        // ---- sahne: kapağın bulanık hâli, üstünde koyulaştıran degrade ----
        let tint = now.art.as_deref().and_then(images::cover_color).map(ds::ambient).unwrap_or(Color32::from_rgb(70, 70, 84));
        let lyric_tint = match (&lyrics, self.now_tab) {
            (Some(Ok(Some(l))), 1) => l.color.map(|[r, g, b]| ds::ambient(Color32::from_rgb(r, g, b))),
            _ => None,
        };
        ui.painter().rect_filled(stage, ds::R_XL, ds::mix(ds::BG, lyric_tint.unwrap_or(tint), 0.35));
        let live = !ds::reduced(ui.ctx()) && now.playing && self.engine.db.get("canli_zemin").ok().flatten().as_deref() != Some("0");
        // Zemin: bulanık kapak (varsayılan), sanatçının bulanık fotoğrafları ya da düz renk.
        let mode = Backdrop::from_kv(self.engine.db.get("simdi_zemin").ok().flatten().as_deref());
        match mode {
            Backdrop::Cover => {
                self.backdrop(ui, now.art.as_deref(), stage, ds::R_XL, live.then_some(t_now));
            }
            Backdrop::Artist => self.artist_backdrop(ui, &t, now.art.as_deref(), stage, live, t_now),
            Backdrop::Plain => {}
        }
        if let Some(c) = lyric_tint {
            ui.painter().rect_filled(stage, ds::R_XL, kit::with_alpha(c, 120));
        }
        kit::round_gradient(ui, stage, ds::R_XL, Color32::from_black_alpha(95), Color32::from_black_alpha(170), true);
        if live {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
        }

        // ---- sekmeler ----
        let mut tabs: Vec<(u8, &str, Option<Icon>)> = vec![(0, "Oynatıcı", Some(Icon::Disc)), (1, "Sözler", Some(Icon::Lyrics))];
        if t.source == Source::SoundCloud {
            tabs.push((2, "Yorumlar", Some(Icon::Comment)));
        } else {
            tabs.push((3, "Künye", Some(Icon::Users)));
        }
        if !tabs.iter().any(|(i, _, _)| *i == self.now_tab) {
            self.now_tab = 0;
        }
        let bar_y = stage.top() + 34.0;
        if let Some(i) = button::segmented(ui, pos2(stage.left() + ds::S6, bar_y), "simdi-sekme", &tabs, self.now_tab) {
            self.now_tab = i;
        }
        let close = Rect::from_center_size(pos2(stage.right() - 34.0, bar_y), Vec2::splat(36.0));
        if IconButton::new(Icon::ChevronDown, "Büyük oynatıcıyı kapat").tip("Kapat (Esc)").circle(Color32::from_white_alpha(18)).fg(ds::TEXT).glyph(20.0).show(ui, close).clicked() {
            self.back();
        }
        let q = Rect::from_center_size(pos2(close.left() - 26.0, bar_y), Vec2::splat(36.0));
        if IconButton::new(Icon::Queue, "Kuyruk").circle(Color32::from_white_alpha(18)).fg(ds::TEXT).glyph(18.0).show(ui, q).clicked() {
            self.go(Route::Queue);
        }
        // Zemin seçimi.
        let zb = Rect::from_center_size(pos2(q.left() - 26.0, bar_y), Vec2::splat(36.0));
        let zresp = IconButton::new(Icon::Image, "Zemin").tip("Arka plan: kapak, sanatçı fotoğrafları ya da düz").circle(Color32::from_white_alpha(18)).fg(ds::TEXT).glyph(18.0).id("simdi-zemin").show(ui, zb);
        crate::ui::kit::menu::popup_menu(&zresp, egui::RectAlign::BOTTOM_END, |ui| {
            ui.set_min_width(240.0);
            for (m, icon, label) in [(Backdrop::Cover, Icon::Disc, "Bulanık kapak"), (Backdrop::Artist, Icon::User, "Sanatçı fotoğrafları"), (Backdrop::Plain, Icon::Close, "Düz")] {
                let resp = crate::ui::kit::menu::item(ui, if m == mode { Icon::Check } else { icon }, label);
                if resp.clicked() {
                    let _ = self.engine.db.set("simdi_zemin", m.key());
                    ui.close();
                }
            }
        });
        let body = Rect::from_min_max(pos2(stage.left(), bar_y + 30.0), stage.max);
        // Sayfa açılırken içerik hafifçe yükselir.
        let enter = if ds::reduced(ui.ctx()) { 1.0 } else { cubic_out(((t_now - self.route_changed_at) / 0.5) as f32) };
        if enter < 1.0 {
            ui.ctx().request_repaint();
        }
        let body = body.translate(vec2(0.0, (1.0 - enter) * 18.0));
        match self.now_tab {
            1 => self.now_lyrics(ui, body, &t, &now, lyrics, t_now),
            2 => self.now_comments(ui, body.shrink2(vec2(ds::S6, ds::S3)), &t, &now),
            3 => self.now_credits(ui, body.shrink2(vec2(ds::S8, ds::S3)), &t),
            _ => {
                let preview = match &lyrics {
                    Some(Ok(Some(l))) if l.synced => current_line(l, now.pos).map(|i| l.lines[i].1.clone()).filter(|s| !s.is_empty()),
                    _ => None,
                };
                self.now_player(ui, body, &t, &now, preview, has_lyrics, enter, t_now);
            }
        }
    }

    // ------------------------------------------------------------------ oynatıcı sekmesi

    #[allow(clippy::too_many_arguments)]
    fn now_player(&mut self, ui: &mut egui::Ui, area: Rect, t: &Track, now: &Now, preview: Option<String>, has_lyrics: bool, enter: f32, t_now: f64) {
        let (wave, next) = {
            let st = self.engine.state.lock().unwrap();
            (st.waveform.clone().filter(|(id, _)| *id == t.id).map(|(_, w)| w), st.queue.peek_next().cloned())
        };
        let wide = area.width() > 920.0 && area.height() > 420.0;
        let col_w = if wide { (area.width() - 2.0 * ds::S8).min(1180.0) * 0.46 } else { (area.width() - 2.0 * ds::S6).min(560.0) };
        // Kapak, altındaki/yanındaki sütun (başlık, eylemler, SoundCloud'da yorum şeridi ve dalga,
        // ilerleme, denetimler) sığacak kadar büyür; sütun hiçbir zaman kartın dışına taşmaz.
        // Yer azaldıkça sırayla: yorum şeridi, sonra dalga formu (düz çubuğa döner) bırakılır,
        // en son kapak gizlenir. Denetimler her zaman görünür kalır.
        let sc_wave = wave.is_some() && t.source == Source::SoundCloud;
        let base = 312.0;
        let room = if wide { area.height() - 2.0 * ds::S4 - 90.0 } else { area.height() - 2.0 * ds::S5 - 110.0 };
        let (show_wave, show_lane) = match () {
            _ if !sc_wave => (false, false),
            _ if room >= base + 104.0 => (true, true),
            _ if room >= base + 60.0 => (true, false),
            _ => (false, false),
        };
        let need = base + if show_wave { 60.0 } else { 0.0 } + if show_lane { 44.0 } else { 0.0 };
        let size = if wide {
            (area.height() - 2.0 * ds::S8).min(area.width() * 0.40).clamp(220.0, 560.0)
        } else {
            let s = (area.height() - 2.0 * ds::S5 - need).min(area.width() - 2.0 * ds::S8).min(340.0);
            if s < 96.0 { 0.0 } else { s }
        };
        let (cover_c, col) = if wide {
            let total = size + 64.0 + col_w;
            let x0 = area.center().x - total / 2.0;
            (pos2(x0 + size / 2.0, area.center().y), Rect::from_min_max(pos2(x0 + size + 64.0, area.top() + ds::S4), pos2(x0 + total, area.bottom() - ds::S4)))
        } else {
            let c = pos2(area.center().x, area.top() + ds::S5 + size / 2.0);
            (c, Rect::from_min_max(pos2(area.center().x - col_w / 2.0, c.y + size / 2.0 + ds::S5), pos2(area.center().x + col_w / 2.0, area.bottom() - ds::S3)))
        };

        // ---- kapak: çalarken tam boy, duraklayınca biraz küçülür; arkasında kendi rengi ----
        let breathe = ds::anim(ui.ctx(), egui::Id::NULL.with("simdi-kapak-nefes"), now.playing, 0.45);
        let sc = (0.86 + 0.14 * breathe) * (0.94 + 0.06 * enter);
        let cover = Rect::from_center_size(cover_c, Vec2::splat(size * sc));
        // Kapağın arkasında kendi renginde yumuşak parıltı, altında gölge.
        kit::glow(ui, cover.shrink(size * 0.06), ds::R_L, kit::with_alpha(tint_of(now), (110.0 * enter) as u8), size * 0.22);
        kit::shadow(ui, cover, ds::R_L, 48, [0, 22], Color32::from_black_alpha(150));
        let k = ((t_now - self.fx.changed_at) / 0.4) as f32;
        let swapping = (0.0..1.0).contains(&k) && !ds::reduced(ui.ctx());
        match self.fx.prev.clone().filter(|_| swapping) {
            Some((_, old)) => {
                let e = cubic_out(k);
                self.image(ui, old.as_deref(), cover, ds::R_L, ds::BOX);
                let mut child = ui.new_child(egui::UiBuilder::new().id_salt("simdi-kapak-yeni").max_rect(cover));
                child.set_opacity(e);
                self.image(&child, now.art.as_deref(), Rect::from_center_size(cover.center(), cover.size() * (0.94 + 0.06 * e)), ds::R_L, ds::BOX);
                ui.ctx().request_repaint();
            }
            None => self.image(ui, now.art.as_deref(), cover, ds::R_L, ds::BOX),
        }
        // Kapağa tıklayınca çal/duraklat; ortada kısa bir simge belirir.
        let cr = kit::click(ui, cover, "simdi-kapak", if now.playing { "Duraklat" } else { "Çal" });
        let hover = ds::anim(ui.ctx(), cr.id.with("h"), cr.hovered(), ds::MED);
        let flash_id = cr.id.with("flas");
        if cr.clicked() {
            self.engine.send(Cmd::TogglePlay);
            ui.data_mut(|d| d.insert_temp(flash_id, t_now));
        }
        let flash: f64 = ui.data(|d| d.get_temp(flash_id)).unwrap_or(f64::NEG_INFINITY);
        let fk = ((t_now - flash) / 0.6) as f32;
        let show = if (0.0..1.0).contains(&fk) { 1.0 - fk } else { 0.6 * hover };
        if show > 0.01 {
            let d = 76.0 * (1.0 + 0.25 * fk.clamp(0.0, 1.0));
            ui.painter().circle_filled(cover.center(), d / 2.0, Color32::from_black_alpha((130.0 * show) as u8));
            let icon = if now.playing { Icon::Pause } else { Icon::Play };
            icons::paint_at(ui.painter(), cover.center() + vec2(if now.playing { 0.0 } else { 3.0 }, 0.0), d * 0.42, icon, Color32::from_white_alpha((255.0 * show) as u8));
            if fk < 1.0 {
                ui.ctx().request_repaint();
            }
        }

        // ---- metin ve denetimler ----
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("simdi-sutun").max_rect(col));
        child.set_opacity(enter);
        let ui = &mut child;
        let align = if wide { Align2::LEFT_TOP } else { Align2::CENTER_TOP };
        let x = if wide { col.left() } else { col.center().x };
        // Dikeyde ortalanmış blok (geniş ekranda).
        let block_h = need + 48.0;
        let mut y = if wide { col.top() + ((col.height() - block_h - 90.0) / 2.0).max(0.0) } else { col.top() };
        if let Some(c) = &now.context {
            let label = format!("{} · {}", if t.source == Source::Spotify { "SPOTIFY'DAN ÇALIYOR" } else { "SOUNDCLOUD'DAN ÇALIYOR" }, c.name.to_uppercase());
            let g = kit::galley(ui, &label, ds::label(), ds::TEXT2, col.width());
            let r = align.anchor_size(pos2(x, y), g.size());
            let resp = kit::click(ui, r.expand(4.0), "simdi-baglam", &c.name);
            kit::text_spaced(ui, pos2(x, y), align, &label, if resp.hovered() { ds::TEXT } else { ds::TEXT2 });
            if let Some(route) = context_route(&c.ctx)
                && resp.on_hover_text("Çaldığı yere git").clicked()
            {
                self.go(route);
            }
        }
        y += 26.0;
        let title = if t.is_loaded() { t.title.clone() } else { "…".into() };
        let font = crate::fonts::bold(if wide { 40.0 } else { 26.0 });
        let h = if wide {
            let g = kit::galley_wrapped(ui, &title, font.clone(), ds::TEXT, col.width(), 2);
            let h = g.size().y;
            ui.painter().galley(pos2(x, y), g, ds::TEXT);
            h
        } else {
            kit::marquee(ui, egui::Id::NULL.with("simdi-baslik"), pos2(x, y), align, &title, font.clone(), ds::TEXT, col.width(), Some(self.fx.changed_at).filter(|a| a.is_finite()));
            font.size * 1.25
        };
        y += h + 6.0;
        if let (_, Some(key)) = button::artist_links(ui, pos2(x, y), align, "simdi", t, egui::FontId::proportional(18.0), Color32::from_white_alpha(200), col.width()) {
            self.go(Route::Artist(key));
        }
        y += 38.0;

        // Eylemler: kalp, playlist'e ekle, radyo, (Spotify'da) bağlantı, menü. Var olanlar eşit
        // aralıkla dizilir (SoundCloud'da bağlantı yok: boşluk kalmasın).
        let share = match t.source {
            Source::Spotify => t.id.strip_prefix("spotify:track:").map(|id| format!("https://open.spotify.com/track/{id}")),
            Source::SoundCloud => None,
        };
        let n = if share.is_some() { 5.0 } else { 4.0 };
        let step = 50.0;
        let ax0 = if wide { col.left() + 18.0 } else { col.center().x - (n - 1.0) * step / 2.0 };
        let r = |i: f32| Rect::from_center_size(pos2(ax0 + i * step, y + 16.0), Vec2::splat(36.0));
        if button::heart(ui, Rect::from_center_size(r(0.0).center(), Vec2::splat(26.0)), "simdi", now.liked).clicked() {
            let at = ui.input(|i| i.time);
            self.toggle_like_ui(t, now.liked, at);
        }
        let add = IconButton::new(Icon::ListPlus, "Playlist'e ekle").fg(ds::TEXT).glyph(24.0).id("simdi-ekle").show(ui, r(1.0));
        crate::ui::kit::menu::animated(egui::Popup::menu(&add).align(egui::RectAlign::BOTTOM_START).gap(ds::S2), &add, |ui| self.add_to_playlist_menu(ui, t));
        if IconButton::new(Icon::Radio, "Parça radyosu").tip("Bu parçadan radyo başlat").fg(ds::TEXT).glyph(22.0).id("simdi-radyo").show(ui, r(2.0)).clicked() {
            self.engine.send(Cmd::StartRadio(t.clone()));
        }
        let has_share = share.is_some();
        if let Some(url) = share
            && IconButton::new(Icon::Link, "Bağlantıyı kopyala").fg(ds::TEXT).glyph(21.0).id("simdi-baglanti").show(ui, r(3.0)).clicked()
        {
            ui.ctx().copy_text(url);
            self.engine.notify(crate::engine::ToastKind::Success, "Bağlantı panoya kopyalandı");
        }
        let more = IconButton::new(Icon::Dots, "Diğer seçenekler").fg(ds::TEXT).glyph(24.0).id("simdi-menu").show(ui, r(if has_share { 4.0 } else { 3.0 }));
        crate::ui::kit::menu::animated(egui::Popup::menu(&more).align(egui::RectAlign::BOTTOM_START).gap(ds::S2), &more, |ui| {
            self.track_menu_body(ui, t, &[]);
        });
        y += 52.0;

        // İlerleme: SoundCloud'da dalga formu (yorum işaretli), Spotify'da çubuk.
        let bar_w = col.width().min(620.0);
        let bar_x = if wide { col.left() } else { col.center().x - bar_w / 2.0 };
        if let Some(bars) = wave.filter(|_| show_wave) {
            // Zamanlı yorumlar için dalganın üstünde ayrı şerit (eylemlerin üstüne binmesin).
            if show_lane {
                let lane = Rect::from_min_size(pos2(bar_x, y), vec2(bar_w, 34.0));
                self.comment_lane(ui, lane, now);
                y += 44.0;
            }
            let wr = Rect::from_min_size(pos2(bar_x, y), vec2(bar_w, 52.0));
            self.waveform(ui, wr, &bars, now);
            y += 60.0;
        }
        let bar = Rect::from_min_size(pos2(bar_x, y), vec2(bar_w, 6.0));
        self.seek_bar(ui, bar, "simdi-ilerleme", now, 5.0);
        let pos = self.seek_drag.map(|f| (f as f64 * now.dur as f64) as u64).unwrap_or(now.pos).min(now.dur);
        kit::text(ui, bar.left_bottom() + vec2(0.0, 16.0), Align2::LEFT_CENTER, &fmt_duration(pos), ds::time(), Color32::from_white_alpha(200), 60.0);
        let right = if self.fx.remaining { format!("-{}", fmt_duration(now.dur.saturating_sub(pos))) } else { fmt_duration(now.dur) };
        let g = kit::galley(ui, &right, ds::time(), Color32::from_white_alpha(200), 70.0);
        let rr = Align2::RIGHT_CENTER.anchor_size(bar.right_bottom() + vec2(0.0, 16.0), g.size());
        let rresp = kit::click(ui, rr.expand(4.0), "simdi-kalan", "Kalan süreyi göster");
        ui.painter().galley(rr.min, g, if rresp.hovered() { ds::TEXT } else { Color32::from_white_alpha(200) });
        if rresp.clicked() {
            self.fx.remaining = !self.fx.remaining;
            let _ = self.engine.db.set("kalan_sure", if self.fx.remaining { "1" } else { "0" });
        }
        y += 40.0;

        // Denetimler.
        let cx = bar.center().x;
        let mid = pos2(cx, y + 34.0);
        let small = |dx: f32| Rect::from_center_size(pos2(cx + dx, mid.y), Vec2::splat(44.0));
        if IconButton::new(Icon::Shuffle, "Karıştır").active(now.shuffle).fg(ds::TEXT).glyph(22.0).id("np-karistir").show(ui, small(-138.0)).clicked() {
            self.engine.send(Cmd::ToggleShuffle);
        }
        if IconButton::new(Icon::Prev, "Önceki").fg(ds::TEXT).glyph(30.0).id("np-onceki").show(ui, small(-74.0)).clicked() {
            self.engine.send(Cmd::Prev);
        }
        if self.play_button(ui, mid, 68.0, "simdi", now, true) {
            self.engine.send(Cmd::TogglePlay);
        }
        if IconButton::new(Icon::Next, "Sonraki").fg(ds::TEXT).glyph(30.0).id("np-sonraki").show(ui, small(74.0)).clicked() {
            self.engine.send(Cmd::Next);
        }
        let ricon = if now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
        if IconButton::new(ricon, "Tekrarla").active(now.repeat != Repeat::Off).fg(ds::TEXT).glyph(22.0).id("np-tekrar").show(ui, small(138.0)).clicked() {
            self.engine.send(Cmd::CycleRepeat);
        }
        y += 84.0;
        // Ses
        let vol_w = 200.0;
        let vrow = pos2(cx, y + 12.0);
        let vicon = Rect::from_center_size(pos2(vrow.x - vol_w / 2.0 - 24.0, vrow.y), Vec2::splat(30.0));
        if IconButton::new(if now.muted || now.volume <= 0.0 { Icon::Mute } else { Icon::Volume }, if now.muted { "Sesi aç" } else { "Sessize al" })
            .id("np-ses")
            .fg(ds::TEXT)
            .glyph(20.0)
            .show(ui, vicon)
            .clicked()
        {
            self.toggle_mute();
        }
        let pill = Rect::from_center_size(vrow, vec2(vol_w, 22.0));
        if let Some(v) = slider::volume(ui, pill, now.volume, now.muted) {
            self.engine.send(Cmd::SetVolume(v));
        }
        y += 44.0;

        // Altta: sıradaki parça ve söz önizlemesi (yer varsa yan yana).
        let cards_h = 68.0;
        if y + cards_h + ds::S2 > col.bottom() {
            return;
        }
        let cards = Rect::from_min_size(pos2(bar_x, y + ds::S2), vec2(bar_w, cards_h));
        let half = if preview.is_some() && next.is_some() { (cards.width() - ds::S3) / 2.0 } else { cards.width() };
        let mut cx0 = cards.left();
        if let Some(n) = next {
            let r = Rect::from_min_size(pos2(cx0, cards.top()), vec2(half, cards_h));
            let resp = kit::click(ui, r, "np-siradaki", "Sıradaki parçaya geç");
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            ui.painter().rect_filled(r, ds::R_L, Color32::from_white_alpha((14.0 + 14.0 * hv) as u8));
            let c = Rect::from_min_size(r.min + Vec2::splat(10.0), Vec2::splat(48.0));
            self.image(ui, n.artwork.as_deref(), c, ds::R_S, ds::BOX);
            let tw = r.right() - c.right() - 24.0;
            kit::text_spaced(ui, pos2(c.right() + 12.0, r.center().y - 12.0), Align2::LEFT_CENTER, "SIRADAKİ", Color32::from_white_alpha(170));
            kit::text(ui, pos2(c.right() + 12.0, r.center().y + 9.0), Align2::LEFT_CENTER, &format!("{} · {}", n.title, n.artist), ds::body(), ds::TEXT, tw);
            if resp.clicked() {
                let manual = self.engine.state.lock().unwrap().queue.manual_len() > 0;
                self.engine.send(if manual { Cmd::JumpQueue(QueueItem::Manual(0)) } else { Cmd::Next });
            }
            cx0 = r.right() + ds::S3;
        }
        if let Some(line) = preview {
            let r = Rect::from_min_size(pos2(cx0, cards.top()), vec2(half, cards_h));
            let resp = kit::click(ui, r, "np-soz-onizleme", "Sözleri aç");
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            ui.painter().rect_filled(r, ds::R_L, Color32::from_white_alpha((14.0 + 14.0 * hv) as u8));
            icons::paint_at(ui.painter(), pos2(r.left() + 30.0, r.center().y), 22.0, Icon::Lyrics, ds::GREEN);
            kit::text_spaced(ui, pos2(r.left() + 54.0, r.center().y - 12.0), Align2::LEFT_CENTER, "SÖZLER", Color32::from_white_alpha(170));
            kit::text(ui, pos2(r.left() + 54.0, r.center().y + 9.0), Align2::LEFT_CENTER, &line, ds::title_bold(), ds::TEXT, r.width() - 70.0);
            if resp.clicked() {
                self.now_tab = 1;
            }
        } else if has_lyrics && half == cards.width() && cx0 == cards.left() {
            // Zamanlı olmayan sözler: yalnız bağlantı.
            let r = Rect::from_min_size(cards.min, vec2(cards.width(), 44.0));
            if button::link(ui, r.left_center(), Align2::LEFT_CENTER, "np-soz-ac", "Sözleri göster", ds::title_bold(), ds::TEXT, 200.0).1 {
                self.now_tab = 1;
            }
        }
    }

    // ------------------------------------------------------------------ sözler sekmesi

    fn now_lyrics(&mut self, ui: &mut egui::Ui, area: Rect, t: &Track, now: &Now, lyrics: Option<Result<Option<Lyrics>, String>>, t_now: f64) {
        if self.lv.track != t.id {
            self.lv = LyricsView { track: t.id.clone(), ..LyricsView::new(self.lv.size) };
        }
        let wide = area.width() > 980.0;
        // Yan sütun (geniş) ya da üst şerit (dar): kapak, başlık, küçük denetimler.
        let lyr = if wide {
            let side = Rect::from_min_max(pos2(area.left() + ds::S8, area.top() + ds::S4), pos2(area.left() + ds::S8 + 280.0, area.bottom() - ds::S6));
            self.lyrics_side(ui, side, t, now);
            Rect::from_min_max(pos2(side.right() + ds::S8 + ds::S4, area.top()), pos2(area.right() - ds::S8, area.bottom() - ds::S3))
        } else {
            let head = Rect::from_min_size(pos2(area.left() + ds::S6, area.top() + ds::S2), vec2(area.width() - 2.0 * ds::S6, 64.0));
            self.lyrics_head(ui, head, t, now);
            Rect::from_min_max(pos2(area.left() + ds::S6, head.bottom() + ds::S2), pos2(area.right() - ds::S6, area.bottom() - ds::S3))
        };
        let l = match lyrics {
            None => {
                states::arc_spinner(ui, lyr.center(), 18.0, ds::TEXT);
                return;
            }
            Some(Err(e)) => {
                kit::text_wrapped_centered(ui, lyr.center() - vec2(0.0, 20.0), &format!("Sözler alınamadı: {e}"), ds::body(), ds::TEXT, lyr.width() - 40.0, 3);
                return;
            }
            Some(Ok(None)) => {
                kit::text(ui, lyr.center() - vec2(0.0, 14.0), Align2::CENTER_CENTER, "Bu parçanın sözleri bulunamadı", crate::fonts::bold(26.0), ds::TEXT, lyr.width());
                let hint = if t.source == Source::Spotify { "Enstrümantal olabilir; Spotify'da ve LRCLIB'de sözü yok." } else { "LRCLIB'de bu parçanın sözü yok. Başlık farklı yazılmış olabilir." };
                kit::text(ui, lyr.center() + vec2(0.0, 20.0), Align2::CENTER_CENTER, hint, ds::body(), Color32::from_white_alpha(200), lyr.width());
                return;
            }
            Some(Ok(Some(l))) => l,
        };
        self.lyrics_lines(ui, lyr, &l, now, wide, t_now);
    }

    /// Söz ekranının yan sütunu: kapak, başlık, sanatçılar, küçük denetimler ve ilerleme.
    fn lyrics_side(&mut self, ui: &mut egui::Ui, side: Rect, t: &Track, now: &Now) {
        let size = side.width();
        let cover = Rect::from_min_size(pos2(side.left(), side.center().y - size / 2.0 - 90.0).max(side.min), Vec2::splat(size));
        kit::shadow(ui, cover, ds::R_L, 36, [0, 16], Color32::from_black_alpha(150));
        self.image(ui, now.art.as_deref(), cover, ds::R_L, ds::BOX);
        let mut y = cover.bottom() + ds::S5;
        kit::marquee(ui, egui::Id::NULL.with("soz-baslik"), pos2(side.left(), y), Align2::LEFT_TOP, &t.title, crate::fonts::bold(22.0), ds::TEXT, size, None);
        y += 32.0;
        if let (_, Some(key)) = button::artist_links(ui, pos2(side.left(), y), Align2::LEFT_TOP, "soz-yan", t, ds::body(), Color32::from_white_alpha(200), size) {
            self.go(Route::Artist(key));
        }
        y += 34.0;
        let bar = Rect::from_min_size(pos2(side.left(), y), vec2(size, 5.0));
        self.seek_bar(ui, bar, "soz-ilerleme", now, 4.0);
        let pos = self.seek_drag.map(|f| (f as f64 * now.dur as f64) as u64).unwrap_or(now.pos).min(now.dur);
        kit::text(ui, bar.left_bottom() + vec2(0.0, 14.0), Align2::LEFT_CENTER, &fmt_duration(pos), ds::time(), Color32::from_white_alpha(190), 60.0);
        kit::text(ui, bar.right_bottom() + vec2(0.0, 14.0), Align2::RIGHT_CENTER, &fmt_duration(now.dur), ds::time(), Color32::from_white_alpha(190), 60.0);
        y += 50.0;
        let cx = side.center().x;
        if IconButton::new(Icon::Prev, "Önceki").fg(ds::TEXT).glyph(26.0).id("soz-onceki").show(ui, Rect::from_center_size(pos2(cx - 64.0, y + 26.0), Vec2::splat(40.0))).clicked() {
            self.engine.send(Cmd::Prev);
        }
        if self.play_button(ui, pos2(cx, y + 26.0), 54.0, "soz", now, true) {
            self.engine.send(Cmd::TogglePlay);
        }
        if IconButton::new(Icon::Next, "Sonraki").fg(ds::TEXT).glyph(26.0).id("soz-sonraki").show(ui, Rect::from_center_size(pos2(cx + 64.0, y + 26.0), Vec2::splat(40.0))).clicked() {
            self.engine.send(Cmd::Next);
        }
    }

    /// Dar ekranda söz ekranının üst şeridi.
    fn lyrics_head(&mut self, ui: &mut egui::Ui, head: Rect, t: &Track, now: &Now) {
        let c = Rect::from_min_size(head.min + vec2(0.0, 4.0), Vec2::splat(56.0));
        self.image(ui, now.art.as_deref(), c, ds::R_S, ds::BOX);
        let tw = head.right() - c.right() - 90.0;
        kit::marquee(ui, egui::Id::NULL.with("soz-dar-baslik"), pos2(c.right() + 14.0, c.center().y - 2.0), Align2::LEFT_BOTTOM, &t.title, ds::title_bold(), ds::TEXT, tw, None);
        kit::text(ui, pos2(c.right() + 14.0, c.center().y + 2.0), Align2::LEFT_TOP, &t.artist, ds::small(), Color32::from_white_alpha(200), tw);
        if self.play_button(ui, pos2(head.right() - 28.0, c.center().y), 46.0, "soz-dar", now, true) {
            self.engine.send(Cmd::TogglePlay);
        }
    }

    /// Satırlar: yaylanarak kayan, çalanı dolan, uzaklaştıkça sönen sözler.
    fn lyrics_lines(&mut self, ui: &mut egui::Ui, area: Rect, l: &Lyrics, now: &Now, wide: bool, t_now: f64) {
        let pos = now.pos;
        let px = SIZES[self.lv.size as usize] - if wide { 0.0 } else { 6.0 };
        let font = crate::fonts::bold(px);
        let gap = px * 0.62;
        let cur = if l.synced { current_line(l, pos) } else { None };
        if cur != self.lv.active {
            self.lv.prev = self.lv.active;
            self.lv.active = cur;
            self.lv.changed_at = t_now;
        }
        let tk = if ds::reduced(ui.ctx()) { 1.0 } else { cubic_out(((t_now - self.lv.changed_at) / 0.35) as f32) };
        // Yerleşim: her satırın üstü (içerik koordinatı).
        let w = area.width() - 40.0;
        let lead = area.height() * 0.32;
        let mut tops = Vec::with_capacity(l.lines.len());
        let mut galleys = Vec::with_capacity(l.lines.len());
        let mut y = lead;
        for (_, words) in &l.lines {
            let gap_line = words.trim().is_empty() || words.trim() == "♪";
            let g = if gap_line { None } else { Some(kit::galley_wrapped(ui, words, font.clone(), Color32::WHITE, w, 8)) };
            let h = g.as_ref().map_or(px * 0.9, |g| g.size().y);
            tops.push((y, h));
            galleys.push(g);
            y += h + gap;
        }
        let total = y + area.height() * 0.5;
        // Kayma: çalan satır alanın üçte birinde durur; elle kaydırınca takip bir süre durur.
        let wheel = if ui.rect_contains_pointer(area) { ui.input(|i| i.smooth_scroll_delta.y) } else { 0.0 };
        if wheel != 0.0 {
            self.lv.scroll = (self.lv.scroll - wheel).clamp(0.0, (total - area.height()).max(0.0));
            self.lv.touched = t_now;
        }
        // Zamanlı değilse sözler şarkının ilerleyişiyle orantılı kayar (giriş ve çıkış için
        // baştan ve sondan pay bırakılır): okuyan kabaca nerede olduğunu kaybetmez.
        let following = t_now - self.lv.touched > FOLLOW_AFTER;
        let max_scroll = (total - area.height()).max(0.0);
        let est = if l.synced || now.dur == 0 { 0.0 } else { ((pos as f32 - now.dur as f32 * 0.07) / (now.dur as f32 * 0.86)).clamp(0.0, 1.0) };
        if following {
            let target = match cur {
                _ if !l.synced => est * max_scroll,
                Some(i) => tops[i].0 + tops[i].1 / 2.0 - area.height() * 0.36,
                None if pos < l.lines.first().map_or(0, |x| x.0) => 0.0,
                None => self.lv.scroll,
            }
            .clamp(0.0, max_scroll);
            let dt = ui.input(|i| i.unstable_dt).min(1.0 / 30.0);
            let k = if ds::reduced(ui.ctx()) { 1.0 } else { 1.0 - (-7.5 * dt).exp() };
            let d = target - self.lv.scroll;
            self.lv.scroll = if d.abs() < 0.5 { target } else { self.lv.scroll + d * k };
            if d.abs() >= 0.5 {
                ui.ctx().request_repaint();
            }
        }
        let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
        let fade = 70.0;
        let mut seek = None;
        for (i, (at, _)) in l.lines.iter().enumerate() {
            let (top, h) = tops[i];
            let y0 = area.top() + top - self.lv.scroll;
            if y0 + h < area.top() - 4.0 || y0 > area.bottom() + 4.0 {
                continue;
            }
            // Kenarlarda yumuşak sönme.
            let edge = ((y0 + h / 2.0 - area.top()) / fade).clamp(0.0, 1.0) * ((area.bottom() - (y0 + h / 2.0)) / fade).clamp(0.0, 1.0);
            // Zamansızda okuma çizgisine (alanın üçte biri) yakın satırlar parlak.
            let focus = area.top() + area.height() * 0.36;
            let near = 1.0 - ((y0 + h / 2.0 - focus).abs() / (area.height() * 0.3)).min(1.0);
            let base = match cur {
                _ if !l.synced => 0.38 + 0.6 * near,
                Some(c) if i == c => 1.0,
                Some(c) if i < c => (0.46 - 0.03 * (c - i) as f32).max(0.2),
                Some(c) => (0.34 - 0.03 * (i - c) as f32).max(0.14),
                None => 0.34,
            };
            // Çalan satıra geçişte parlaklık yumuşakça değişir.
            let a = match (cur, self.lv.prev) {
                (Some(c), _) if i == c && l.synced => egui::lerp(0.34..=1.0, tk),
                (_, Some(p)) if i == p && cur != Some(p) => egui::lerp(1.0..=base, tk),
                _ => base,
            } * edge;
            let line_rect = Rect::from_min_size(pos2(area.left(), y0 - gap * 0.35), vec2(area.width(), h + gap * 0.7));
            let resp = ui.interact(line_rect.intersect(area), ui.make_persistent_id(("soz-satir", i)), if l.synced { Sense::click() } else { Sense::hover() });
            let hov = l.synced && resp.hovered();
            if hov {
                painter.rect_filled(line_rect.shrink2(vec2(0.0, 2.0)), ds::R_M, Color32::from_white_alpha(10));
                kit::text(ui, pos2(area.left() + 4.0, y0 + px * 0.55), Align2::LEFT_CENTER, &fmt_duration(*at), ds::time(), Color32::from_white_alpha(170), 50.0);
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let x = area.left() + 40.0 + if hov { 4.0 } else { 0.0 };
            match &galleys[i] {
                None => {
                    // Enstrümantal ara: nefes alan üç nokta (çalan satırsa ilerledikçe dolar).
                    let active = cur == Some(i);
                    let prog = if active { line_progress(l, i, pos) } else { 0.0 };
                    breathing_dots(&painter, pos2(x + 6.0, y0 + h / 2.0), px * 0.2, a.max(0.25), prog, active && !ds::reduced(ui.ctx()), t_now);
                    if active {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
                    }
                }
                Some(g) if cur == Some(i) && l.synced => {
                    // Karaoke: önce sönük, sonra dolan kısım parlak.
                    let p = line_progress(l, i, pos);
                    painter.galley_with_override_text_color(pos2(x, y0), g.clone(), Color32::from_white_alpha((115.0 * edge) as u8));
                    let total_chars: usize = g.rows.iter().map(|r| r.row.glyphs.len()).sum::<usize>().max(1);
                    let mut left = p * total_chars as f32;
                    for row in &g.rows {
                        let n = row.row.glyphs.len() as f32;
                        if left <= 0.0 {
                            break;
                        }
                        let rr = Rect::from_min_size(pos2(x, y0) + row.pos.to_vec2(), row.row.size);
                        let cut = if left >= n {
                            rr.right() + 2.0
                        } else {
                            let c = left.floor() as usize;
                            let gx = |k: usize| row.row.glyphs.get(k).map_or(row.row.size.x, |gl| gl.pos.x);
                            rr.left() + egui::lerp(gx(c)..=gx(c + 1), left.fract())
                        };
                        let clip = Rect::from_min_max(pos2(rr.left() - 2.0, rr.top() - 4.0), pos2(cut, rr.bottom() + 4.0)).intersect(area);
                        painter.with_clip_rect(clip).galley_with_override_text_color(pos2(x, y0), g.clone(), Color32::from_white_alpha((255.0 * a) as u8));
                        left -= n;
                    }
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
                }
                Some(g) => {
                    painter.galley_with_override_text_color(pos2(x, y0), g.clone(), Color32::from_white_alpha((255.0 * a) as u8));
                }
            }
            if resp.clicked() {
                seek = Some(*at);
            }
        }
        // Başta, ilk satır gelene dek: noktalar.
        if l.synced
            && let Some(first) = l.lines.first()
            && pos < first.0
            && first.0 > 3000
        {
            let y0 = area.top() + lead - self.lv.scroll - px * 1.4;
            breathing_dots(&painter, pos2(area.left() + 46.0, y0), px * 0.2, 0.9, pos as f32 / first.0 as f32, !ds::reduced(ui.ctx()), t_now);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        }
        // Kaynak
        if !l.provider.is_empty() {
            let y_end = area.top() + total - area.height() * 0.5 - self.lv.scroll + ds::S4;
            if y_end < area.bottom() {
                painter.text(pos2(area.left() + 40.0, y_end), Align2::LEFT_TOP, format!("Sözler: {}", l.provider), ds::small(), Color32::from_white_alpha(170));
            }
        }
        if !l.synced && following && now.playing {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
        if let Some(at) = seek {
            self.engine.send(Cmd::Seek(at));
            self.lv.touched = f64::NEG_INFINITY;
        }

        // Sağ üst: yazı boyu; altta takip durunca "Şarkıya dön".
        let a_minus = Rect::from_center_size(pos2(area.right() - 62.0, area.top() + 18.0), Vec2::splat(30.0));
        if !l.synced {
            let r = kit::text(ui, pos2(a_minus.left() - ds::S3, a_minus.center().y), Align2::RIGHT_CENTER, "Zamanlı değil · şarkıyla kayar", ds::small(), Color32::from_white_alpha(170), 240.0);
            let _ = r;
        }
        let a_plus = Rect::from_center_size(pos2(area.right() - 24.0, area.top() + 18.0), Vec2::splat(30.0));
        for (r, d, name) in [(a_minus, -1i8, "Yazıyı küçült"), (a_plus, 1, "Yazıyı büyüt")] {
            let resp = kit::click(ui, r, ("soz-boyu", d), name);
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            ui.painter().circle_filled(r.center(), 15.0, Color32::from_white_alpha((20.0 + 26.0 * hv) as u8));
            let label = if d < 0 { "A−" } else { "A+" };
            kit::text(ui, r.center(), Align2::CENTER_CENTER, label, crate::fonts::bold(if d < 0 { 12.0 } else { 14.0 }), ds::TEXT, 30.0);
            if resp.on_hover_text(name).clicked() {
                self.lv.size = (self.lv.size as i8 + d).clamp(0, 3) as u8;
                let _ = self.engine.db.set("soz_boyutu", &self.lv.size.to_string());
            }
        }
        if !following {
            let k = cubic_out(((t_now - self.lv.touched) / 0.25) as f32);
            let g = kit::galley(ui, "Şarkıya dön", ds::title_bold(), Color32::BLACK, 200.0);
            let r = Rect::from_center_size(pos2(area.center().x, area.bottom() - 30.0 + (1.0 - k) * 12.0), vec2(g.size().x + 54.0, 40.0));
            let resp = kit::click(ui, r, "soz-don", "Şarkıya dön");
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            kit::shadow(ui, r, 20.0, 18, [0, 6], Color32::from_black_alpha((120.0 * k) as u8));
            ui.painter().rect_filled(r, 20.0, ds::mix(Color32::WHITE, ds::GREEN, hv).gamma_multiply(k));
            icons::paint_at(ui.painter(), pos2(r.left() + 22.0, r.center().y), 16.0, Icon::Lyrics, Color32::BLACK.gamma_multiply(k));
            ui.painter().galley(pos2(r.left() + 36.0, r.center().y - g.size().y / 2.0), g, Color32::BLACK.gamma_multiply(k));
            if resp.clicked() {
                self.lv.touched = f64::NEG_INFINITY;
            }
            if k < 1.0 {
                ui.ctx().request_repaint();
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((FOLLOW_AFTER - (t_now - self.lv.touched)).max(0.05)));
        }
    }

    // ------------------------------------------------------------------ künye sekmesi

    /// Künye: rol gruplarına göre (sanatçı, söz ve beste, yapım ve mühendislik) kişiler ve
    /// rolleri; Spotify'da sayfası olan kişiye tıklayınca sanatçı sayfası. Altta plak şirketi.
    fn now_credits(&mut self, ui: &mut egui::Ui, area: Rect, t: &Track) {
        if self.requested_pages.insert(format!("kunye:{}", t.id)) {
            self.engine.send(Cmd::LoadCredits(t.id.clone()));
        }
        let credits = self.engine.state.lock().unwrap().credits.clone().filter(|(id, _)| *id == t.id).map(|(_, r)| r);
        let c = match credits {
            None => {
                states::arc_spinner(ui, area.center(), 18.0, ds::TEXT);
                return;
            }
            Some(Err(e)) => {
                kit::text_wrapped_centered(ui, area.center(), &format!("Künye alınamadı: {e}"), ds::body(), ds::TEXT, area.width() - 40.0, 3);
                return;
            }
            Some(Ok(c)) => c,
        };
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(area);
        let mut go = None;
        egui::ScrollArea::vertical().id_salt(("kunye", t.id.as_str())).auto_shrink(false).show(&mut child, |ui| {
            let w = ui.available_width().min(760.0);
            let r = kit::space(ui, vec2(w, 44.0));
            kit::text(ui, r.left_center(), Align2::LEFT_CENTER, &t.title, crate::fonts::bold(24.0), ds::TEXT, w);
            for (group, people) in &c.groups {
                let label = match group.as_str() {
                    "Artist" => "SANATÇILAR",
                    "Composition & Lyrics" => "SÖZ VE BESTE",
                    "Production & Engineering" => "YAPIM VE MÜHENDİSLİK",
                    "Performers" => "İCRACILAR",
                    _ => group.as_str(),
                };
                ui.add_space(ds::S4);
                let r = kit::space(ui, vec2(w, 24.0));
                kit::text_spaced(ui, r.left_center(), Align2::LEFT_CENTER, &label.to_uppercase(), Color32::from_white_alpha(170));
                for (name, role, uri) in people {
                    let (row, resp) = kit::alloc(ui, vec2(w, 54.0));
                    let link = uri.starts_with("spotify:artist:");
                    let hv = ds::anim(ui.ctx(), resp.id.with("h"), link && resp.hovered(), ds::FAST);
                    if hv > 0.0 {
                        ui.painter().rect_filled(row, ds::R_M, Color32::from_white_alpha((14.0 * hv) as u8));
                    }
                    kit::text(ui, pos2(row.left() + 12.0, row.center().y - 1.0), Align2::LEFT_BOTTOM, name, ds::title_bold(), ds::TEXT, w - 24.0);
                    kit::text(ui, pos2(row.left() + 12.0, row.center().y + 2.0), Align2::LEFT_TOP, &credit_role(role), ds::small(), Color32::from_white_alpha(190), w - 24.0);
                    kit::label(&resp, egui::Role::Button, name);
                    if link && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        go = Some(uri.clone());
                    }
                }
            }
            if !c.sources.is_empty() {
                ui.add_space(ds::S5);
                let r = kit::space(ui, vec2(w, 24.0));
                kit::text(ui, r.left_center(), Align2::LEFT_CENTER, &format!("Kaynak: {}", c.sources.join(", ")), ds::small(), Color32::from_white_alpha(170), w);
            }
            ui.add_space(ds::S8);
        });
        if let Some(k) = go {
            self.go(Route::Artist(k));
        }
    }

    // ------------------------------------------------------------------ yorumlar sekmesi

    pub(crate) fn request_comments(&mut self, id: &str) {
        if self.requested_pages.insert(format!("yorum:{id}")) {
            self.engine.send(Cmd::LoadComments(id.to_string()));
        }
    }

    /// SoundCloud yorumları, parçadaki zamanına göre; çalan ana yakın olanlar vurgulu.
    fn now_comments(&mut self, ui: &mut egui::Ui, area: Rect, t: &Track, now: &Now) {
        let comments = self.engine.state.lock().unwrap().comments.clone().filter(|(id, _)| *id == t.id).map(|(_, r)| r);
        let list = match comments {
            None => {
                states::arc_spinner(ui, area.center(), 18.0, ds::TEXT);
                return;
            }
            Some(Err(e)) => {
                kit::text_wrapped_centered(ui, area.center(), &format!("Yorumlar alınamadı: {e}"), ds::body(), ds::TEXT, area.width() - 40.0, 3);
                return;
            }
            Some(Ok(v)) => v,
        };
        if list.is_empty() {
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
            states::empty(&mut c, "yorum-yok", Icon::Comment, "Henüz yorum yok", "Bu parçaya SoundCloud'da yorum yazılmamış.", None);
            return;
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(area);
        let mut seek = None;
        // Çalan ana en yakın yorum (vurgulu ve kendiliğinden görünür).
        let near = list.iter().enumerate().filter(|(_, c)| c.at_ms <= now.pos).max_by_key(|(_, c)| c.at_ms).map(|(i, _)| i);
        egui::ScrollArea::vertical().id_salt(("yorumlar", t.id.as_str())).auto_shrink(false).show(&mut child, |ui| {
            let w = ui.available_width();
            let r = kit::space(ui, vec2(w, 40.0));
            kit::text(ui, r.left_center(), Align2::LEFT_CENTER, &format!("{} yorum", list.len()), ds::h3(), ds::TEXT, w);
            for (i, c) in list.iter().enumerate() {
                let body = kit::galley_wrapped(ui, &c.body, ds::body(), ds::TEXT, w - 150.0, 6);
                let h = (body.size().y + 36.0).max(60.0);
                let (r, resp) = kit::alloc(ui, vec2(w, h));
                kit::label(&resp, egui::Role::Button, &format!("{}: {}", c.user, c.body));
                let is_near = near == Some(i) && now.pos.abs_diff(c.at_ms) < 8000;
                let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
                let bg = if is_near { kit::with_alpha(ds::SOUNDCLOUD, 46) } else { Color32::from_white_alpha((10.0 * hv) as u8 + 6) };
                ui.painter().rect_filled(r.shrink2(vec2(0.0, 3.0)), ds::R_M, bg);
                self.person_avatar(ui, c.avatar.as_deref(), pos2(r.left() + 30.0, r.top() + 28.0), 17.0);
                let tx = r.left() + 60.0;
                let nw = kit::text(ui, pos2(tx, r.top() + 12.0), Align2::LEFT_TOP, &c.user, ds::title_bold(), ds::TEXT, w * 0.5);
                kit::text(ui, pos2(tx + nw + 8.0, r.top() + 13.0), Align2::LEFT_TOP, &format!("{}'de", fmt_duration(c.at_ms)), ds::small(), ds::SOUNDCLOUD, 80.0);
                ui.painter().galley(pos2(tx, r.top() + 34.0), body, ds::TEXT);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    seek = Some(c.at_ms);
                }
            }
        });
        if let Some(at) = seek {
            self.engine.send(Cmd::Seek(at));
        }
    }

    /// SoundCloud dalga formu: çalınan kısım yeşil, üzerine gelinen yere kadar açık; tıklayınca
    /// o noktaya atlar. Yorumların zamanı dalganın üstünde küçük işaretler; çalan ana yakın
    /// yorum dalganın üstünde kısa bir balonda belirir.
    fn waveform(&mut self, ui: &egui::Ui, rect: Rect, bars: &[f32], now: &Now) {
        let resp = ui.interact(rect, ui.make_persistent_id("dalga-formu"), Sense::click());
        kit::label(&resp, egui::Role::Slider, "Çalma konumu (dalga formu)");
        let frac = self.seek_drag.unwrap_or(now.frac());
        let hover_f = resp.hover_pos().map(|p| ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0));
        let n = bars.len().max(1);
        let bw = rect.width() / n as f32;
        for (i, v) in bars.iter().enumerate() {
            let h = (v.clamp(0.0, 1.0) * rect.height()).max(2.0);
            let x = rect.left() + i as f32 * bw;
            let f = (i as f32 + 0.5) / n as f32;
            let col = if f <= frac {
                ds::GREEN
            } else if hover_f.is_some_and(|h| f <= h) {
                Color32::from_white_alpha(150)
            } else {
                Color32::from_white_alpha(60)
            };
            ui.painter().rect_filled(Rect::from_min_max(pos2(x, rect.bottom() - h), pos2(x + (bw - 1.0).max(1.0), rect.bottom())), 0.0, col);
        }
        if let Some(h) = hover_f
            && now.dur > 0
        {
            slider::bubble(ui, pos2(rect.left() + rect.width() * h, rect.top() - 4.0), &fmt_duration((h as f64 * now.dur as f64) as u64));
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos()
            && now.dur > 0
        {
            let f = ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            self.engine.send(Cmd::Seek((f as f64 * now.dur as f64) as u64));
        }
        let comments = self.engine.state.lock().unwrap().comments.clone();
        if let (Some((id, Ok(list))), Some(t)) = (comments, now.track.as_ref())
            && id == t.id
            && now.dur > 0
        {
            // Yorumların yeri: dalganın altında ince işaretler (çalınan kısımdakiler soluk).
            for c in list.iter().take(400) {
                let f = (c.at_ms as f32 / now.dur as f32).clamp(0.0, 1.0);
                let x = rect.left() + rect.width() * f;
                let col = if f <= frac { ds::SOUNDCLOUD.gamma_multiply(0.45) } else { ds::SOUNDCLOUD.gamma_multiply(0.9) };
                ui.painter().circle_filled(pos2(x, rect.bottom() + 5.0), 1.8, col);
            }
        }
    }

    /// Zamanlı yorum şeridi: çalan ana gelen yorum, kim yazdıysa onunla, şeritte belirir.
    /// Yakın zamanlı yorumlar birbirini her karede ezmesin diye her biri en az `HOLD` kadar
    /// kalır; yenisi gelince eskisi yukarı kayıp söner, yenisi alttan gelir. Uzun yorum iki
    /// satıra sarılır. İşaretçi yorumun parçadaki yerini gösterir.
    fn comment_lane(&mut self, ui: &egui::Ui, lane: Rect, now: &Now) {
        const SHOW: u64 = 6000;
        const HOLD: f64 = 2.6;
        const SWAP: f64 = 0.3;
        let comments = self.engine.state.lock().unwrap().comments.clone();
        let Some(t) = now.track.as_ref() else { return };
        let list = match comments {
            Some((id, Ok(list))) if id == t.id && now.dur > 0 => list,
            _ => return,
        };
        let key = egui::Id::NULL.with(("yorum-serit", t.id.as_str()));
        let tnow = ui.input(|i| i.time);
        // (gösterilen yorumun sırası, gösterildiği an, önceki yorumun sırası)
        let (mut cur, mut at, mut prev): (Option<usize>, f64, Option<usize>) = ui.data(|d| d.get_temp(key)).unwrap_or((None, f64::NEG_INFINITY, None));
        let candidate = list.iter().enumerate().filter(|(_, c)| c.at_ms <= now.pos && now.pos - c.at_ms < SHOW).max_by_key(|(_, c)| c.at_ms).map(|(i, _)| i);
        // Geri sarıldıysa (aday gösterilenden önceyse) hemen geç; ileride yeni yorum geldiyse
        // gösterilen en az HOLD kadar kaldıktan sonra.
        let behind = matches!((candidate, cur), (Some(c), Some(s)) if list.get(c).map(|x| x.at_ms) < list.get(s).map(|x| x.at_ms));
        let expired = cur.is_some_and(|s| list.get(s).is_none_or(|c| now.pos < c.at_ms || now.pos - c.at_ms > SHOW + 1500));
        if candidate != cur && candidate.is_some() && (cur.is_none() || behind || tnow - at >= HOLD) {
            prev = cur;
            cur = candidate;
            at = tnow;
        } else if candidate.is_none() && expired && tnow - at >= HOLD {
            prev = cur;
            cur = None;
            at = tnow;
        }
        ui.data_mut(|d| d.insert_temp(key, (cur, at, prev)));
        let k = if ds::reduced(ui.ctx()) { 1.0 } else { ((tnow - at) / SWAP).clamp(0.0, 1.0) as f32 };
        let e = 1.0 - (1.0 - k).powi(3);
        if k < 1.0 {
            ui.ctx().request_repaint();
        }
        let painter = ui.painter().with_clip_rect(lane.expand2(vec2(0.0, 6.0)));
        let draw = |i: usize, alpha: f32, dy: f32| {
            let Some(c) = list.get(i) else { return };
            let f = (c.at_ms as f32 / now.dur as f32).clamp(0.0, 1.0);
            let name = kit::galley(ui, &c.user, ds::small(), ds::SOUNDCLOUD, 160.0);
            let body_w = (lane.width() - name.size().x - 46.0).max(80.0);
            let body = kit::galley_wrapped(ui, &c.body, ds::small(), ds::TEXT, body_w, 2);
            let h = body.size().y.max(name.size().y) + 12.0;
            let w = (name.size().x + body.size().x + 40.0).min(lane.width());
            // Balon, yorumun yerine yakın ama şeritten taşmadan.
            let x = (lane.left() + lane.width() * f - 20.0).clamp(lane.left(), lane.right() - w);
            let b = Rect::from_min_size(pos2(x, lane.bottom() - h + dy), vec2(w, h));
            painter.rect_filled(b, ds::R_M, Color32::from_black_alpha((150.0 * alpha) as u8));
            painter.rect_stroke(b, ds::R_M, egui::Stroke::new(1.0, ds::SOUNDCLOUD.gamma_multiply(0.35 * alpha)), egui::StrokeKind::Inside);
            icons::paint_at(&painter, pos2(b.left() + 14.0, b.top() + 6.0 + name.size().y / 2.0), 12.0, Icon::Comment, ds::SOUNDCLOUD.gamma_multiply(alpha));
            painter.galley(pos2(b.left() + 26.0, b.top() + 6.0), name.clone(), ds::SOUNDCLOUD.gamma_multiply(alpha));
            painter.galley(pos2(b.left() + 34.0 + name.size().x, b.top() + 6.0), body, ds::TEXT.gamma_multiply(alpha));
        };
        if let Some(p) = prev.filter(|_| k < 1.0) {
            draw(p, 1.0 - e, -10.0 * e);
        }
        if let Some(c) = cur {
            draw(c, e, 10.0 * (1.0 - e));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}

/// Künyedeki rol adlarının Türkçesi ("Composer, Lyricist" → "Besteci, Söz yazarı").
fn credit_role(role: &str) -> String {
    role.split(", ")
        .map(|r| match r {
            "Main Artist" => "Ana sanatçı",
            "Featured Artist" => "Konuk sanatçı",
            "Composer" => "Besteci",
            "Lyricist" => "Söz yazarı",
            "Producer" => "Yapımcı",
            "Co-Producer" => "Ortak yapımcı",
            "Executive Producer" => "Yürütücü yapımcı",
            "Mixing Engineer" => "Miks mühendisi",
            "Mastering Engineer" => "Mastering mühendisi",
            "Recording Engineer" => "Kayıt mühendisi",
            "Engineer" => "Mühendis",
            "Writer" | "Songwriter" => "Şarkı yazarı",
            "Arranger" => "Düzenleyen",
            other => other,
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Çalan kapağın ortam rengi (kapak henüz çözülmediyse nötr).
fn tint_of(now: &Now) -> Color32 {
    now.art.as_deref().and_then(images::cover_color).map(ds::ambient).unwrap_or(Color32::from_rgb(90, 90, 104))
}

/// Şu an çalan satır (zamanlı sözlerde).
fn current_line(l: &Lyrics, pos: u64) -> Option<usize> {
    l.lines.iter().rposition(|(at, _)| *at <= pos)
}

/// Çalan satırın dolma oranı (0..1). Kelime zamanları varsa kelimeden kelimeye; yoksa satırın
/// uzunluğundan kestirilen söyleme süresine göre (bir sonraki satırı geçmeden).
fn line_progress(l: &Lyrics, i: usize, pos: u64) -> f32 {
    let (start, text) = &l.lines[i];
    let chars = text.chars().count().max(1);
    if let Some(words) = l.words.get(i).filter(|w| !w.is_empty()) {
        let Some(k) = words.iter().rposition(|(at, _)| *at <= pos) else { return 0.0 };
        let (at, c0) = words[k];
        let (next_at, c1) = words.get(k + 1).copied().unwrap_or((at + 700, chars as u16));
        let f = ((pos - at) as f32 / next_at.saturating_sub(at).max(1) as f32).clamp(0.0, 1.0);
        return ((c0 as f32 + f * (c1 as f32 - c0 as f32)) / chars as f32).clamp(0.0, 1.0);
    }
    let next = l.lines.get(i + 1).map_or(start + 5000, |x| x.0);
    let room = next.saturating_sub(*start).max(1);
    // ~13 karakter/sn söylenir; satır arası boşluktan uzun sürmez.
    let est = ((chars as u64) * 80).clamp(800, 7000);
    let dur = room.min(est.max(room * 2 / 3)).max(300);
    ((pos.saturating_sub(*start)) as f32 / dur as f32).clamp(0.0, 1.0)
}

/// Enstrümantal ara için nefes alan üç nokta; `prog` ilerledikçe sırayla dolarlar.
fn breathing_dots(p: &egui::Painter, left: egui::Pos2, r: f32, alpha: f32, prog: f32, animate: bool, t: f64) {
    for k in 0..3 {
        let on = ((prog * 3.0) - k as f32).clamp(0.0, 1.0);
        let pulse = if animate { 1.0 + 0.18 * ((t as f32 * 3.2) - k as f32 * 0.5).sin() } else { 1.0 };
        let c = Color32::from_white_alpha((255.0 * alpha * (0.35 + 0.65 * on)) as u8);
        p.circle_filled(left + vec2(k as f32 * r * 3.2 + r, 0.0), r * pulse, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lyr(lines: &[(u64, &str)]) -> Lyrics {
        Lyrics { synced: true, lines: lines.iter().map(|(a, s)| (*a, s.to_string())).collect(), ..Default::default() }
    }

    #[test]
    fn progress_fills_within_line_and_stops_at_next() {
        let l = lyr(&[(1000, "kısa satır"), (2500, "sonraki")]);
        assert_eq!(line_progress(&l, 0, 1000), 0.0);
        assert!(line_progress(&l, 0, 1500) > 0.2);
        assert_eq!(line_progress(&l, 0, 2499), 1.0, "sonraki satırdan önce dolmuş olmalı");
        assert_eq!(current_line(&l, 999), None);
        assert_eq!(current_line(&l, 2600), Some(1));
    }

    #[test]
    fn word_timings_drive_progress() {
        let mut l = lyr(&[(0, "Bir iki üç")]);
        l.words = vec![vec![(0, 0), (1000, 4), (2000, 8), (3000, 10)]];
        let p = line_progress(&l, 0, 1000);
        assert!((p - 0.4).abs() < 0.01, "ikinci kelimenin başında %40: {p}");
        assert!((line_progress(&l, 0, 3000) - 1.0).abs() < 0.01);
    }
}

/// Büyük oynatıcının zemini.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Backdrop {
    Cover,
    Artist,
    Plain,
}

impl Backdrop {
    fn from_kv(v: Option<&str>) -> Self {
        match v {
            Some("sanatci") => Backdrop::Artist,
            Some("duz") => Backdrop::Plain,
            _ => Backdrop::Cover,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Backdrop::Cover => "kapak",
            Backdrop::Artist => "sanatci",
            Backdrop::Plain => "duz",
        }
    }
}

/// Sanatçı zemininde her fotoğrafın kalma süresi ve geçiş süresi (sn).
const ARTIST_SLIDE: f64 = 12.0;
const ARTIST_FADE: f64 = 1.6;

impl App {
    /// Sanatçının bulanık fotoğrafları (Spotify galerisi, başlık görseli, portre) sırayla,
    /// yumuşak geçişle. Sanatçı sayfası henüz yüklenmediyse istenir; o arada kapak.
    fn artist_backdrop(&mut self, ui: &mut egui::Ui, t: &Track, cover: Option<&str>, stage: Rect, live: bool, t_now: f64) {
        let key = t.artist_key();
        let page = self.engine.state.lock().unwrap().artist_pages.get(&key).cloned();
        let mut imgs: Vec<String> = match &page {
            Some(p) => p.gallery.iter().cloned().chain(p.banner.clone()).chain(p.image.clone()).collect(),
            None => {
                if !key.starts_with("ad:") && self.requested_pages.insert(format!("zemin:{key}")) {
                    self.engine.send(Cmd::LoadArtist(key.clone()));
                }
                Vec::new()
            }
        };
        imgs.dedup();
        if imgs.is_empty() {
            self.backdrop(ui, cover, stage, ds::R_XL, live.then_some(t_now));
            return;
        }
        let n = imgs.len();
        let slot = (t_now / ARTIST_SLIDE).floor();
        let i = slot as usize % n;
        let k = if n > 1 && !ds::reduced(ui.ctx()) { ((t_now - slot * ARTIST_SLIDE) / ARTIST_FADE).clamp(0.0, 1.0) as f32 } else { 1.0 };
        if k < 1.0 {
            self.backdrop(ui, Some(&imgs[(i + n - 1) % n]), stage, ds::R_XL, live.then_some(t_now));
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt("zemin-sanatci").max_rect(stage));
            child.set_opacity(k);
            self.backdrop(&child, Some(&imgs[i]), stage, ds::R_XL, live.then_some(t_now));
            ui.ctx().request_repaint();
        } else {
            self.backdrop(ui, Some(&imgs[i]), stage, ds::R_XL, live.then_some(t_now));
            if n > 1 {
                let wait = ARTIST_SLIDE - (t_now - slot * ARTIST_SLIDE);
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(wait.max(0.05)));
            }
        }
    }
}
