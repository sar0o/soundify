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
        // Büyük oynatıcı her zaman kapağın koyu, bulanık zemininde: açık temada da beyaz yazı.
        let now = self.now();
        // Çalan yoksa kapak zemini de yok: boş durum sayfanın kendi temasında (açık temada
        // beyaz yazı okunmuyordu).
        let Some(t) = now.track.clone() else {
            states::empty(ui, "simdi-bos", Icon::Headphones, t!("simdi.bos_baslik"), t!("simdi.bos_aciklama"), None);
            return;
        };
        let _dark = ds::dark_scope();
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
        ui.painter().rect_filled(stage, ds::R_XL, ds::mix(ds::bg(), lyric_tint.unwrap_or(tint), 0.35));
        // Canlı zemin sürekli çizim ister: "Hafif" bellek profilinde kapalı.
        let live = !ds::reduced(ui.ctx()) && now.playing && self.mem.effects() && self.engine.db.get("canli_zemin").ok().flatten().as_deref() != Some("0");
        // Zemin: bulanık kapak (varsayılan), sanatçının bulanık fotoğrafları ya da düz renk.
        let mode = match Backdrop::from_kv(self.engine.db.get("simdi_zemin").ok().flatten().as_deref()) {
            // Akışkan zemin GPU'da sürekli çizilir: "Hafif" profilde yumuşak kapak.
            Backdrop::Fluid if !self.mem.effects() => Backdrop::Cover,
            m => m,
        };
        match mode {
            Backdrop::Cover => {
                self.backdrop(ui, now.art.as_deref(), stage, ds::R_XL, live.then_some(t_now));
            }
            Backdrop::Pixel => {
                self.backdrop_pixel(ui, now.art.as_deref(), stage, live.then_some(t_now));
            }
            Backdrop::Artist => self.artist_backdrop(ui, &t, now.art.as_deref(), stage, live, t_now),
            Backdrop::Fluid => {
                // Kapağın renklerinden akışkan mermer; GPU yoksa yumuşak kapak.
                let base = ds::mix(Color32::from_rgb(8, 8, 10), tint, 0.18);
                let c2 = hue_shift(tint, 0.11);
                let c3 = ds::mix(hue_shift(tint, -0.08), Color32::WHITE, 0.25);
                let f = |c: Color32| [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0];
                let t = if live { t_now as f32 } else { 0.0 };
                if !self.gfx.fluid(ui, stage, ds::R_XL, t, [f(base), f(tint), f(c2), f(c3)]) {
                    self.backdrop(ui, now.art.as_deref(), stage, ds::R_XL, live.then_some(t_now));
                }
            }
            Backdrop::Aurora => aurora(ui, stage, tint, if live { t_now } else { 0.0 }),
            Backdrop::Mesh => mesh(ui, stage, tint, if live { t_now } else { 0.0 }),
            Backdrop::Waves => waves(ui, stage, tint, t_now, self.energy(), live),
            Backdrop::Stars => stars(ui, stage, tint, t_now, self.energy(), live),
            Backdrop::Plain => {}
        }
        if let Some(c) = lyric_tint {
            ui.painter().rect_filled(stage, ds::R_XL, kit::with_alpha(c, 120));
        }
        kit::round_gradient(ui, stage, ds::R_XL, Color32::from_black_alpha(95), Color32::from_black_alpha(170), true);
        if live {
            ui.ctx().request_repaint();
        }
        // Coşku modu: vuruşlarda nabız, kıvılcım, hafif sarsıntı. Sanatçı sürprizi: süzülen simgeler.
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        let energy = if now.playing { self.energy() } else { 0.0 };
        let beat = self.hype.update(energy, t_now, dt);
        let reduced = ds::reduced(ui.ctx());
        let stage_painter = ui.painter().with_clip_rect(stage.intersect(ui.clip_rect()));
        if self.surprises
            && !reduced
            && let Some(sp) = crate::ui::easter::special_for(&t.artist)
        {
            kit::glow(ui, Rect::from_center_size(stage.center_top() + vec2(0.0, stage.height() * 0.25), vec2(stage.width() * 0.6, stage.height() * 0.3)), 200.0, kit::with_alpha(sp.color, 18), 180.0);
            crate::ui::easter::float_glyphs(&stage_painter, stage, sp, t_now, energy);
            ui.ctx().request_repaint();
        }
        let shake = if self.hype_on && !reduced {
            if beat && self.np_cover.is_positive() {
                self.hype.burst(self.np_cover, t_now);
            }
            let focus = if self.np_cover.is_positive() { self.np_cover.center() } else { stage.center() };
            self.hype.draw(&stage_painter, stage, focus, tint, t_now, dt);
            // Duraklatılınca kıvılcımlar sönene dek; sonra çizim durur.
            if now.playing || self.hype.busy() {
                ds::tick(ui.ctx());
            }
            self.hype.shake()
        } else {
            Vec2::ZERO
        };

        // ---- sekmeler ----
        let mut tabs: Vec<(u8, &str, Option<Icon>)> = vec![(0, t!("simdi.sekme_oynatici"), Some(Icon::Disc)), (1, t!("simdi.sekme_sozler"), Some(Icon::Lyrics))];
        if t.source == Source::SoundCloud {
            tabs.push((2, t!("simdi.sekme_yorumlar"), Some(Icon::Comment)));
        } else {
            tabs.push((3, t!("simdi.sekme_kunye"), Some(Icon::Users)));
        }
        if !tabs.iter().any(|(i, _, _)| *i == self.now_tab) {
            self.now_tab = 0;
        }
        let bar_y = stage.top() + 34.0;
        if let Some(i) = button::segmented(ui, pos2(stage.left() + ds::S6, bar_y), "simdi-sekme", &tabs, self.now_tab) {
            self.now_tab = i;
        }
        let close = Rect::from_center_size(pos2(stage.right() - 34.0, bar_y), Vec2::splat(36.0));
        if IconButton::new(Icon::ChevronDown, t!("simdi.kapat")).tip(t!("simdi.kapat_ipucu")).circle(Color32::from_white_alpha(18)).fg(ds::text()).glyph(20.0).show(ui, close).clicked() {
            self.back();
        }
        let q = Rect::from_center_size(pos2(close.left() - 26.0, bar_y), Vec2::splat(36.0));
        if IconButton::new(Icon::Queue, t!("simdi.kuyruk")).circle(Color32::from_white_alpha(18)).fg(ds::text()).glyph(18.0).show(ui, q).clicked() {
            self.go(Route::Queue);
        }
        // Coşku modu.
        let hb = Rect::from_center_size(pos2(q.left() - 26.0, bar_y), Vec2::splat(36.0));
        let hype_on = self.hype_on;
        if IconButton::new(Icon::Lightning, t!("simdi.cosku")).tip(t!("simdi.cosku_ipucu")).active(hype_on).circle(Color32::from_white_alpha(if hype_on { 40 } else { 18 })).fg(ds::text()).glyph(18.0).id("simdi-cosku").show(ui, hb).clicked() {
            self.hype_on = !hype_on;
            let _ = self.engine.db.set("cosku", if self.hype_on { "1" } else { "0" });
        }
        // Zemin seçimi.
        let zb = Rect::from_center_size(pos2(hb.left() - 26.0, bar_y), Vec2::splat(36.0));
        let zresp = IconButton::new(Icon::Image, t!("simdi.zemin")).tip(t!("simdi.zemin_ipucu")).circle(Color32::from_white_alpha(18)).fg(ds::text()).glyph(18.0).id("simdi-zemin").show(ui, zb);
        crate::ui::kit::menu::popup_menu(&zresp, egui::RectAlign::BOTTOM_END, |ui| {
            ui.set_min_width(260.0);
            type Group<'a> = (&'a str, &'a [(Backdrop, Icon, &'a str)]);
            let groups: [Group; 4] = [
                (t!("simdi.zemin_kapak"), &[(Backdrop::Cover, Icon::Disc, t!("simdi.zemin_bulanik")), (Backdrop::Mesh, Icon::Palette, t!("simdi.zemin_renk_agi")), (Backdrop::Pixel, Icon::Image, t!("simdi.zemin_pikselli"))]),
                (t!("simdi.zemin_sanatci"), &[(Backdrop::Artist, Icon::User, t!("simdi.zemin_fotograflar"))]),
                (t!("simdi.zemin_muzik"), &[(Backdrop::Waves, Icon::Waveform, t!("simdi.zemin_dalgalar")), (Backdrop::Stars, Icon::Sparkle, t!("simdi.zemin_yildizlar"))]),
                (
                    t!("simdi.zemin_temalar"),
                    &[(Backdrop::Fluid, Icon::Sparkle, t!("simdi.zemin_akiskan")), (Backdrop::Aurora, Icon::Sparkle, t!("simdi.zemin_aurora")), (Backdrop::Plain, Icon::Close, t!("simdi.zemin_duz"))],
                ),
            ];
            for (gi, (head, items)) in groups.iter().enumerate() {
                if gi > 0 {
                    ui.separator();
                }
                crate::ui::kit::menu::heading(ui, head);
                for (m, icon, label) in items.iter() {
                    let resp = crate::ui::kit::menu::item(ui, if *m == mode { Icon::Check } else { *icon }, label);
                    if resp.clicked() {
                        let _ = self.engine.db.set("simdi_zemin", m.key());
                        ui.close();
                    }
                }
            }
        });
        // Mat camda sahne çubuğun altına uzanır (cam onu bulanık gösterir); içerik çubuğun üstünde biter.
        let body = Rect::from_min_max(pos2(stage.left(), bar_y + 30.0), pos2(stage.right(), stage.bottom() - ds::bottom_inset(ui.ctx())));
        // Sayfa açılırken içerik hafifçe yükselir.
        let enter = if ds::reduced(ui.ctx()) { 1.0 } else { cubic_out(((t_now - self.route_changed_at) / 0.5) as f32) };
        if enter < 1.0 {
            ui.ctx().request_repaint();
        }
        let body = body.translate(vec2(0.0, (1.0 - enter) * 18.0) + shake);
        match self.now_tab {
            1 => self.now_lyrics(ui, body, &t, &now, lyrics, t_now),
            2 => self.now_comments(ui, body.shrink2(vec2(ds::S6, ds::S3)), &t, &now),
            3 => self.now_credits(ui, body.shrink2(vec2(ds::S8, ds::S3)), &t),
            _ => {
                // Söz önizlemesi: çalan satır ve dolma oranı (kart canlı yazar).
                let preview = match &lyrics {
                    Some(Ok(Some(l))) if l.synced => current_line(l, now.pos).filter(|i| !l.lines[*i].1.trim().is_empty()).map(|i| (i, l.lines[i].1.clone(), line_progress(l, i, now.pos))),
                    _ => None,
                };
                self.now_player(ui, body, &t, &now, preview, has_lyrics, enter, t_now);
            }
        }
    }

    // ------------------------------------------------------------------ oynatıcı sekmesi

    #[allow(clippy::too_many_arguments)]
    fn now_player(&mut self, ui: &mut egui::Ui, area: Rect, t: &Track, now: &Now, preview: Option<(usize, String, f32)>, has_lyrics: bool, enter: f32, t_now: f64) {
        let (wave, next, soon) = {
            let st = self.engine.state.lock().unwrap();
            // Başka cihaz ya da telefonun başlattığı bağlam çalarken yerel kuyruğun sıradakisi
            // çalanla ilgisiz: gösterilmez.
            let local = st.connect.remote.as_ref().is_none_or(|r| r.here && !r.foreign);
            let soon: Vec<Track> = if local { st.queue.upcoming(3).map(|(_, t)| t.clone()).collect() } else { Vec::new() };
            (st.waveform.clone().filter(|(id, _)| *id == t.id).map(|(_, w)| w), soon.first().cloned(), soon)
        };
        // Kuyruktaki parçalar çoğu zaman yalnız URI: başlık ve kapak buradan da istenir (eskiden
        // yalnız kuyruk sayfası istediği için "Sıradaki" o sayfa açılana dek boş kalıyordu).
        self.want_meta(soon.iter());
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
            _ if room >= base + 116.0 => (true, true),
            _ if room >= base + 60.0 => (true, false),
            _ => (false, false),
        };
        let need = base + if show_wave { 60.0 } else { 0.0 } + if show_lane { 56.0 } else { 0.0 };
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
        self.np_cover = cover;
        // Kapağın arkasında kendi renginde yumuşak parıltı, altında gölge.
        kit::glow(ui, cover.shrink(size * 0.06), ds::R_L, kit::with_alpha(tint_of(now), (110.0 * enter) as u8), size * 0.22);
        kit::shadow(ui, cover, ds::R_L, 48, [0, 22], Color32::from_black_alpha(150));
        let k = ((t_now - self.fx.changed_at) / 0.4) as f32;
        let swapping = (0.0..1.0).contains(&k) && !ds::reduced(ui.ctx());
        match self.fx.prev.clone().filter(|_| swapping) {
            Some((_, old)) => {
                let e = cubic_out(k);
                self.image(ui, old.as_deref(), cover, ds::R_L, ds::well());
                let mut child = ui.new_child(egui::UiBuilder::new().id_salt("simdi-kapak-yeni").max_rect(cover));
                child.set_opacity(e);
                self.image(&child, now.art.as_deref(), Rect::from_center_size(cover.center(), cover.size() * (0.94 + 0.06 * e)), ds::R_L, ds::well());
                ui.ctx().request_repaint();
            }
            None => self.image(ui, now.art.as_deref(), cover, ds::R_L, ds::well()),
        }
        // Kapağa tıklayınca çal/duraklat; ortada kısa bir simge belirir.
        let cr = kit::click(ui, cover, "simdi-kapak", if now.playing { t!("simdi.duraklat") } else { t!("simdi.cal") });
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
            icons::paint_at(ui.painter(), cover.center(), d * 0.42, icon, Color32::from_white_alpha((255.0 * show) as u8));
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
        let title = if t.is_loaded() { t.title.clone() } else { "…".into() };
        let font = crate::fonts::bold(if wide { 40.0 } else { 26.0 });
        let title_g = wide.then(|| kit::galley_wrapped(ui, &title, font.clone(), ds::text(), col.width(), 2));
        let title_h = title_g.as_ref().map_or(font.size * 1.25, |g| g.size().y);
        // Bloğun gerçek yüksekliği (bağlam, başlık, sanatçılar, eylemler, yorum şeridi, dalga,
        // ilerleme, denetimler, ses, kartlar): kapağın yanında tam ortalanır (eskiden tahmini
        // bir yükseklik ve sabit bir kaydırmayla yukarıda duruyordu).
        let ctx_h = if now.context.is_some() { 26.0 } else { 0.0 };
        let stack = ctx_h + title_h + 6.0 + 38.0 + 52.0 + if show_lane { 56.0 } else { 0.0 } + if show_wave { 60.0 } else { 0.0 } + 40.0 + 84.0 + 44.0;
        let with_cards = stack + 76.0 <= col.height();
        let total = stack + if with_cards { 76.0 } else { 0.0 };
        let mut y = if wide { col.top() + ((col.height() - total) / 2.0).max(0.0) } else { col.top() };
        if let Some(c) = &now.context {
            // Bağlam satırı: yarı kalın, harf aralıklı büyük harf; adı dile göre büyük harfle.
            let from = match t.source {
                Source::Spotify => t!("simdi.caliyor_spotify"),
                Source::SoundCloud => t!("simdi.caliyor_soundcloud"),
                Source::Local => t!("yerel.caliyor"),
            };
            let label = format!("{from}  ·  {}", crate::i18n::upper_content(&c.name));
            let font = crate::fonts::bold(11.0);
            let size = kit::spaced_size(ui, &label, font.clone(), 1.5).min(vec2(col.width(), 20.0));
            let r = align.anchor_size(pos2(x, y), size);
            let resp = kit::click(ui, r.expand(4.0), "simdi-baglam", &c.name);
            let col_c = if resp.hovered() { ds::text() } else { ds::text().gamma_multiply(0.72) };
            kit::text_spaced_font(ui, pos2(x, y), align, &label, font, 1.5, col_c);
            if let Some(route) = context_route(&c.ctx)
                && resp.on_hover_text(t!("simdi.baglama_git")).clicked()
            {
                self.go(route);
            }
        }
        y += ctx_h;
        match title_g {
            Some(g) => {
                ui.painter().galley_with_override_text_color(pos2(x - 1.0, y), g, ds::text());
            }
            None => {
                kit::marquee(ui, egui::Id::NULL.with("simdi-baslik"), pos2(x, y), align, &title, font.clone(), ds::text(), col.width(), Some(self.fx.changed_at.max(0.0)));
            }
        }
        y += title_h + 6.0;
        if let (_, Some(key)) = button::artist_links(ui, pos2(x, y), align, "simdi", t, egui::FontId::proportional(18.0), ds::text().gamma_multiply(0.78), col.width()) {
            self.go(Route::Artist(key));
        }
        y += 38.0;

        // Eylemler: kalp, playlist'e ekle, radyo, (Spotify'da) bağlantı, menü. Var olanlar eşit
        // aralıkla dizilir (SoundCloud'da bağlantı yok: boşluk kalmasın).
        let share = match t.source {
            Source::Spotify => t.id.strip_prefix("spotify:track:").map(|id| format!("https://open.spotify.com/track/{id}")),
            Source::SoundCloud | Source::Local => None,
        };
        let n = if share.is_some() { 5.0 } else { 4.0 };
        let step = 50.0;
        // Geniş ekranda kalbin sol kenarı başlığın sol çizgisinde.
        let ax0 = if wide { col.left() + 13.0 } else { col.center().x - (n - 1.0) * step / 2.0 };
        let r = |i: f32| Rect::from_center_size(pos2(ax0 + i * step, y + 16.0), Vec2::splat(36.0));
        if button::heart(ui, Rect::from_center_size(r(0.0).center(), Vec2::splat(26.0)), "simdi", now.liked).clicked() {
            let at = ui.input(|i| i.time);
            self.toggle_like_ui(t, now.liked, at);
        }
        let add = IconButton::new(Icon::ListPlus, t!("simdi.playliste_ekle")).fg(ds::text()).glyph(24.0).id("simdi-ekle").show(ui, r(1.0));
        crate::ui::kit::menu::animated(egui::Popup::menu(&add).align(egui::RectAlign::BOTTOM_START).gap(ds::S2), &add, |ui| self.add_to_playlist_menu(ui, t));
        if IconButton::new(Icon::Radio, t!("simdi.parca_radyosu")).tip(t!("simdi.radyo_ipucu")).fg(ds::text()).glyph(22.0).id("simdi-radyo").show(ui, r(2.0)).clicked() {
            self.engine.send(Cmd::StartRadio(t.clone()));
        }
        let has_share = share.is_some();
        if let Some(url) = share
            && IconButton::new(Icon::Link, t!("simdi.baglanti_kopyala")).fg(ds::text()).glyph(21.0).id("simdi-baglanti").show(ui, r(3.0)).clicked()
        {
            ui.ctx().copy_text(url);
            self.engine.notify(crate::engine::ToastKind::Success, t!("simdi.baglanti_kopyalandi"));
        }
        let more = IconButton::new(Icon::Dots, t!("simdi.diger")).fg(ds::text()).glyph(24.0).id("simdi-menu").show(ui, r(if has_share { 4.0 } else { 3.0 }));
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
                let lane = Rect::from_min_size(pos2(bar_x, y), vec2(bar_w, 44.0));
                self.comment_lane(ui, lane, now);
                y += 56.0;
            }
            let wr = Rect::from_min_size(pos2(bar_x, y), vec2(bar_w, 52.0));
            self.waveform(ui, wr, &bars, now);
            y += 60.0;
        }
        let bar = Rect::from_min_size(pos2(bar_x, y), vec2(bar_w, 6.0));
        self.seek_bar(ui, bar, "simdi-ilerleme", now, 5.0);
        let pos = self.seek_drag.map(|f| (f as f64 * now.dur as f64) as u64).unwrap_or(now.pos).min(now.dur);
        kit::text(ui, bar.left_bottom() + vec2(0.0, 16.0), Align2::LEFT_CENTER, &fmt_duration(pos), ds::time(), ds::text().gamma_multiply(0.78), 60.0);
        let right = if self.fx.remaining { format!("-{}", fmt_duration(now.dur.saturating_sub(pos))) } else { fmt_duration(now.dur) };
        let g = kit::galley(ui, &right, ds::time(), ds::text().gamma_multiply(0.78), 70.0);
        let rr = Align2::RIGHT_CENTER.anchor_size(bar.right_bottom() + vec2(0.0, 16.0), g.size());
        let rresp = kit::click(ui, rr.expand(4.0), "simdi-kalan", t!("simdi.kalan_sure"));
        ui.painter().galley_with_override_text_color(rr.min, g, if rresp.hovered() { ds::text() } else { ds::text().gamma_multiply(0.78) });
        if rresp.clicked() {
            self.fx.remaining = !self.fx.remaining;
            let _ = self.engine.db.set("kalan_sure", if self.fx.remaining { "1" } else { "0" });
        }
        y += 40.0;

        // Denetimler.
        let cx = bar.center().x;
        let mid = pos2(cx, y + 34.0);
        let small = |dx: f32| Rect::from_center_size(pos2(cx + dx, mid.y), Vec2::splat(44.0));
        if IconButton::new(Icon::Shuffle, t!("simdi.karistir")).active(now.shuffle).fg(ds::text()).glyph(22.0).id("np-karistir").show(ui, small(-138.0)).clicked() {
            self.engine.send(Cmd::ToggleShuffle);
        }
        if IconButton::new(Icon::Prev, t!("simdi.onceki")).fg(ds::text()).glyph(30.0).id("np-onceki").show(ui, small(-74.0)).clicked() {
            self.engine.send(Cmd::Prev);
        }
        if self.play_button(ui, mid, 68.0, "simdi", now, true) {
            self.engine.send(Cmd::TogglePlay);
        }
        if IconButton::new(Icon::Next, t!("simdi.sonraki")).fg(ds::text()).glyph(30.0).id("np-sonraki").show(ui, small(74.0)).clicked() {
            self.engine.send(Cmd::Next);
        }
        let ricon = if now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
        if IconButton::new(ricon, t!("simdi.tekrarla")).active(now.repeat != Repeat::Off).fg(ds::text()).glyph(22.0).id("np-tekrar").show(ui, small(138.0)).clicked() {
            self.engine.send(Cmd::CycleRepeat);
        }
        y += 84.0;
        // Ses
        let vol_w = 200.0;
        let vrow = pos2(cx, y + 12.0);
        let vicon = Rect::from_center_size(pos2(vrow.x - vol_w / 2.0 - 24.0, vrow.y), Vec2::splat(30.0));
        if IconButton::new(if now.muted || now.volume <= 0.0 { Icon::Mute } else { Icon::Volume }, if now.muted { t!("simdi.sesi_ac") } else { t!("simdi.sessize_al") })
            .id("np-ses")
            .fg(ds::text())
            .glyph(20.0)
            .show(ui, vicon)
            .clicked()
        {
            self.toggle_mute();
        }
        let pill = Rect::from_center_size(vrow, vec2(vol_w, if self.volume_pill { 24.0 } else { 22.0 }));
        let v = if self.volume_pill { slider::volume_pill(ui, pill, now.volume, now.muted) } else { slider::volume(ui, pill, now.volume, now.muted) };
        if let Some(v) = v {
            self.engine.send(Cmd::SetVolume(v));
        }
        y += 44.0;

        // Altta: sıradaki parça ve söz önizlemesi (yer varsa yan yana).
        let cards_h = 68.0;
        if !with_cards || y + cards_h + ds::S2 > col.bottom() {
            return;
        }
        let cards = Rect::from_min_size(pos2(bar_x, y + ds::S2), vec2(bar_w, cards_h));
        let half = if preview.is_some() && next.is_some() { (cards.width() - ds::S3) / 2.0 } else { cards.width() };
        let mut cx0 = cards.left();
        if let Some(n) = next {
            let r = Rect::from_min_size(pos2(cx0, cards.top()), vec2(half, cards_h));
            let resp = kit::click(ui, r, "np-siradaki", t!("simdi.siradakine_gec"));
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            ui.painter().rect_filled(r, ds::R_L, Color32::from_white_alpha((14.0 + 14.0 * hv) as u8));
            let c = Rect::from_min_size(r.min + Vec2::splat(10.0), Vec2::splat(48.0));
            self.image(ui, n.artwork.as_deref(), c, ds::R_S, ds::well());
            let tw = r.right() - c.right() - 24.0;
            kit::text_spaced(ui, pos2(c.right() + 12.0, r.center().y - 12.0), Align2::LEFT_CENTER, t!("simdi.siradaki"), Color32::from_white_alpha(170));
            kit::text(ui, pos2(c.right() + 12.0, r.center().y + 9.0), Align2::LEFT_CENTER, &format!("{} · {}", n.title, n.artist), ds::body(), ds::text(), tw);
            if resp.clicked() {
                let manual = self.engine.state.lock().unwrap().queue.manual_len() > 0;
                self.engine.send(if manual { Cmd::JumpQueue(QueueItem::Manual(0)) } else { Cmd::Next });
            }
            cx0 = r.right() + ds::S3;
        }
        if let Some((idx, line, prog)) = preview {
            let r = Rect::from_min_size(pos2(cx0, cards.top()), vec2(half, cards_h));
            let resp = kit::click(ui, r, "np-soz-onizleme", t!("simdi.sozleri_ac"));
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            ui.painter().rect_filled(r, ds::R_L, Color32::from_white_alpha((14.0 + 14.0 * hv) as u8));
            icons::paint_at(ui.painter(), pos2(r.left() + 30.0, r.center().y), 22.0, Icon::Lyrics, ds::green());
            kit::text_spaced(ui, pos2(r.left() + 54.0, r.center().y - 12.0), Align2::LEFT_CENTER, t!("simdi.sozler"), Color32::from_white_alpha(170));
            self.live_lyric(ui, Rect::from_min_max(pos2(r.left() + 54.0, r.center().y - 2.0), pos2(r.right() - 16.0, r.bottom() - 6.0)), idx, &line, prog, t_now, ds::title_bold(), Color32::WHITE);
            if resp.clicked() {
                self.now_tab = 1;
            }
        } else if has_lyrics && half == cards.width() && cx0 == cards.left() {
            // Zamanlı olmayan sözler: yalnız bağlantı.
            let r = Rect::from_min_size(cards.min, vec2(cards.width(), 44.0));
            if button::link(ui, r.left_center(), Align2::LEFT_CENTER, "np-soz-ac", t!("simdi.sozleri_goster"), ds::title_bold(), ds::text(), 200.0).1 {
                self.now_tab = 1;
            }
        }
    }

    /// Çıkan sesin anlık gücü (bas ağırlıklı, 0..1); ses çıkışı yoksa 0.
    pub(crate) fn energy(&self) -> f32 {
        self.audio.as_ref().map_or(0.0, |a| (a.output.meter.bass() * 0.65 + a.output.meter.level() * 0.35).clamp(0.0, 1.0))
    }

    /// Söz önizlemesindeki canlı satır: satır değişince eskisi yukarı kayıp söner, yenisi aşağıdan
    /// yaylanarak gelir; söylenen kısım soldan sağa yumuşak kenarlı aydınlanır.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn live_lyric(&mut self, ui: &egui::Ui, r: Rect, idx: usize, line: &str, prog: f32, t_now: f64, font: egui::FontId, lit: Color32) {
        let key = egui::Id::NULL.with("canli-soz");
        let (mut cur, mut prev, mut at): (usize, String, f64) = ui.data(|d| d.get_temp(key)).unwrap_or((idx, String::new(), f64::NEG_INFINITY));
        let mut shown_prev: String = ui.data(|d| d.get_temp(key.with("metin"))).unwrap_or_default();
        if cur != idx {
            prev = shown_prev.clone();
            cur = idx;
            at = t_now;
        }
        shown_prev = line.to_string();
        ui.data_mut(|d| {
            d.insert_temp(key, (cur, prev.clone(), at));
            d.insert_temp(key.with("metin"), shown_prev);
        });
        let k = if ds::reduced(ui.ctx()) { 1.0 } else { ((t_now - at) / 0.42).clamp(0.0, 1.0) as f32 };
        let e = 1.0 - (1.0 - k).powi(3);
        let painter = ui.painter().with_clip_rect(r.expand2(vec2(0.0, 2.0)).intersect(ui.clip_rect()));
        let y = r.center().y;
        if k < 1.0 && !prev.is_empty() {
            let g = kit::galley(ui, &prev, font.clone(), lit, r.width());
            painter.galley_with_override_text_color(pos2(r.left(), y - g.size().y / 2.0 - 16.0 * e), g, lit.gamma_multiply(0.9 * (1.0 - e)));
        }
        let g = kit::galley(ui, line, font, lit, r.width());
        let top = y - g.size().y / 2.0 + 16.0 * (1.0 - e);
        // Sönük satır, üstünde söylenen kısım parlak (yumuşak kenarlı süpürme).
        painter.galley_with_override_text_color(pos2(r.left(), top), g.clone(), lit.gamma_multiply(0.43 * e));
        let cut = r.left() + g.size().x * prog.clamp(0.0, 1.0);
        let soft = 18.0;
        painter.with_clip_rect(Rect::from_min_max(pos2(r.left() - 2.0, r.top() - 4.0), pos2(cut - soft, r.bottom() + 4.0))).galley_with_override_text_color(pos2(r.left(), top), g.clone(), lit.gamma_multiply(e));
        for s in 0..6 {
            let x0 = cut - soft + soft * s as f32 / 6.0;
            let f = 1.0 - (s as f32 + 0.5) / 6.0;
            painter.with_clip_rect(Rect::from_min_max(pos2(x0, r.top() - 4.0), pos2(x0 + soft / 6.0 + 0.5, r.bottom() + 4.0))).galley_with_override_text_color(pos2(r.left(), top), g.clone(), lit.gamma_multiply((0.43 + 0.57 * f) * e));
        }
        ui.ctx().request_repaint();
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
                states::arc_spinner(ui, lyr.center(), 18.0, ds::text());
                return;
            }
            Some(Err(e)) => {
                kit::text_wrapped_centered(ui, lyr.center() - vec2(0.0, 20.0), &t!("sozler.alinamadi", hata = e), ds::body(), ds::text(), lyr.width() - 40.0, 3);
                return;
            }
            Some(Ok(None)) => {
                kit::text(ui, lyr.center() - vec2(0.0, 14.0), Align2::CENTER_CENTER, t!("sozler.bulunamadi"), crate::fonts::bold(26.0), ds::text(), lyr.width());
                let hint = if t.source == Source::Spotify { t!("sozler.yok_spotify") } else { t!("sozler.yok_lrclib") };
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
        self.image(ui, now.art.as_deref(), cover, ds::R_L, ds::well());
        let mut y = cover.bottom() + ds::S5;
        kit::marquee(ui, egui::Id::NULL.with("soz-baslik"), pos2(side.left(), y), Align2::LEFT_TOP, &t.title, crate::fonts::bold(22.0), ds::text(), size, None);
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
        if IconButton::new(Icon::Prev, t!("simdi.onceki")).fg(ds::text()).glyph(26.0).id("soz-onceki").show(ui, Rect::from_center_size(pos2(cx - 64.0, y + 26.0), Vec2::splat(40.0))).clicked() {
            self.engine.send(Cmd::Prev);
        }
        if self.play_button(ui, pos2(cx, y + 26.0), 54.0, "soz", now, true) {
            self.engine.send(Cmd::TogglePlay);
        }
        if IconButton::new(Icon::Next, t!("simdi.sonraki")).fg(ds::text()).glyph(26.0).id("soz-sonraki").show(ui, Rect::from_center_size(pos2(cx + 64.0, y + 26.0), Vec2::splat(40.0))).clicked() {
            self.engine.send(Cmd::Next);
        }
    }

    /// Dar ekranda söz ekranının üst şeridi.
    fn lyrics_head(&mut self, ui: &mut egui::Ui, head: Rect, t: &Track, now: &Now) {
        let c = Rect::from_min_size(head.min + vec2(0.0, 4.0), Vec2::splat(56.0));
        self.image(ui, now.art.as_deref(), c, ds::R_S, ds::well());
        let tw = head.right() - c.right() - 90.0;
        kit::marquee(ui, egui::Id::NULL.with("soz-dar-baslik"), pos2(c.right() + 14.0, c.center().y - 2.0), Align2::LEFT_BOTTOM, &t.title, ds::title_bold(), ds::text(), tw, None);
        kit::text(ui, pos2(c.right() + 14.0, c.center().y + 2.0), Align2::LEFT_TOP, &t.artist, ds::small(), Color32::from_white_alpha(200), tw);
        if self.play_button(ui, pos2(head.right() - 28.0, c.center().y), 46.0, "soz-dar", now, true) {
            self.engine.send(Cmd::TogglePlay);
        }
    }

    /// Satırlar: yaylanarak kayan, çalanı dolan, uzaklaştıkça sönen sözler.
    fn lyrics_lines(&mut self, ui: &mut egui::Ui, area: Rect, l: &Lyrics, now: &Now, wide: bool, t_now: f64) {
        // Parça başına söz kayması (kullanıcı ayarlar; kv `soz_kayma:<parça>`, ms): sözler bu kadar
        // erken (+) ya da geç (−) gelir.
        let tid = now.track.as_ref().map(|t| t.id.clone()).unwrap_or_default();
        let off_id = egui::Id::NULL.with(("soz-kayma", &tid));
        let offset: i64 = match ui.data(|d| d.get_temp::<i64>(off_id)) {
            Some(v) => v,
            None => {
                let v = self.engine.db.get(&format!("soz_kayma:{tid}")).ok().flatten().and_then(|v| v.parse().ok()).unwrap_or(0);
                ui.data_mut(|d| d.insert_temp(off_id, v));
                v
            }
        };
        let pos = (now.pos as i64 + offset).max(0) as u64;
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
        let target = match cur {
            _ if !l.synced => est * max_scroll,
            Some(i) => tops[i].0 + tops[i].1 / 2.0 - area.height() * 0.36,
            None if pos < l.lines.first().map_or(0, |x| x.0) => 0.0,
            None => self.lv.scroll,
        }
        .clamp(0.0, max_scroll);
        // Kademeli yay: çalan satırın altındakiler kaymaya biraz geriden katılır (Apple Music'teki
        // gibi satırlar tek blok değil, dalga gibi yerine oturur).
        let lag_d = if following && l.synced && !ds::reduced(ui.ctx()) { target - self.lv.scroll } else { 0.0 };
        if following {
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
        let reduced = ds::reduced(ui.ctx());
        let mut seek = None;
        for (i, (at, _)) in l.lines.iter().enumerate() {
            let (top, h) = tops[i];
            let lag = match cur {
                Some(c) if i > c => (0.07 * (i - c) as f32).min(0.45),
                _ => 0.0,
            };
            let y0 = area.top() + top - self.lv.scroll + lag_d * lag;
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
            let x = area.left() + 40.0 + if hov { 4.0 } else { 0.0 };
            if hov {
                painter.rect_filled(line_rect.shrink2(vec2(0.0, 2.0)), ds::R_M, Color32::from_white_alpha(10));
                // Zaman: satırın ilk sırasının ortasına hizalı, yazının hemen solunda (kırpılan
                // ressamla; kenarda satırla birlikte söner).
                let row_c = galleys[i].as_ref().and_then(|g| g.rows.first().map(|r| r.pos.y + r.row.size.y / 2.0)).unwrap_or(h / 2.0);
                painter.text(pos2(x - 10.0, y0 + row_c), Align2::RIGHT_CENTER, fmt_duration(*at), ds::time(), Color32::from_white_alpha((170.0 * edge) as u8));
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            match &galleys[i] {
                None => {
                    // Enstrümantal ara: nefes alan üç nokta (çalan satırsa ilerledikçe dolar).
                    let active = cur == Some(i);
                    let prog = if active { line_progress(l, i, pos) } else { 0.0 };
                    breathing_dots(&painter, pos2(x + 6.0, y0 + h / 2.0), px * 0.2, a.max(0.25), prog, active && !ds::reduced(ui.ctx()), t_now);
                    if active {
                        crate::ui::ds::tick(ui.ctx());
                    }
                }
                Some(g) if cur == Some(i) && l.synced => {
                    // Karaoke (Apple Music gibi): söylenen her kelime aydınlanırken hafifçe yükselir
                    // ve parlar; kesim yumuşak kenarlı süpürme. Coşku modunda parıltı vuruşla güçlenir.
                    let p = line_progress(l, i, pos);
                    let total_chars: usize = g.rows.iter().map(|r| r.row.glyphs.len()).sum::<usize>().max(1);
                    let mut left = p * total_chars as f32;
                    let soft = if reduced { 0.0 } else { px * 0.55 };
                    let lift_max = if reduced { 0.0 } else { px * 0.07 };
                    let punch = if self.hype_on { self.hype.punch() } else { 0.0 };
                    let lit = Color32::from_white_alpha((255.0 * a) as u8);
                    let dim = Color32::from_white_alpha((105.0 * edge) as u8);
                    for row in &g.rows {
                        let n = row.row.glyphs.len() as f32;
                        let rr = Rect::from_min_size(pos2(x, y0) + row.pos.to_vec2(), row.row.size);
                        let band = |x0: f32, x1: f32| Rect::from_min_max(pos2(x0, rr.top() - 8.0), pos2(x1, rr.bottom() + 8.0)).intersect(area);
                        let gx = |k: usize| rr.left() + row.row.glyphs.get(k).map_or(row.row.size.x, |gl| gl.pos.x);
                        let cut = if left >= n {
                            rr.right() + 2.0
                        } else if left <= 0.0 {
                            rr.left() - 2.0
                        } else {
                            let c = left.floor() as usize;
                            egui::lerp(gx(c)..=gx(c + 1), left.fract())
                        };
                        // Söylenmemiş kısım: sönük.
                        painter.with_clip_rect(band(cut, rr.right() + 4.0)).galley_with_override_text_color(pos2(x, y0), g.clone(), dim);
                        // Kelimeler (boşlukla ayrılan glif dizileri): her biri kendi yükselişiyle.
                        let mut words: Vec<(f32, f32)> = Vec::new();
                        let mut start: Option<usize> = None;
                        for (k, gl) in row.row.glyphs.iter().enumerate() {
                            match (gl.chr.is_whitespace(), start) {
                                (false, None) => start = Some(k),
                                (true, Some(s0)) => {
                                    words.push((gx(s0), gx(k)));
                                    start = None;
                                }
                                _ => {}
                            }
                        }
                        if let Some(s0) = start {
                            words.push((gx(s0), rr.right()));
                        }
                        for (wx0, wx1) in words {
                            if wx0 >= cut {
                                break;
                            }
                            let k = ((cut - wx0) / (wx1 - wx0).max(1.0)).clamp(0.0, 1.0);
                            let lift = lift_max * (1.0 - (1.0 - k).powi(3));
                            let at = pos2(x, y0 - lift);
                            let solid = if cut >= wx1 { wx1 + 2.0 } else { cut - soft };
                            // Parıltı: söylenen kelimenin çevresinde bulanık ışık (vuruşla güçlenir).
                            if !reduced {
                                let glow = Color32::from_white_alpha(((36.0 + 110.0 * punch) * a) as u8);
                                soft_text(&painter.with_clip_rect(band(wx0 - 8.0, solid.max(wx0) + 8.0)), at, g, glow, 2.6 + 2.0 * punch);
                            }
                            painter.with_clip_rect(band(wx0 - 2.0, solid.max(wx0 - 2.0))).galley_with_override_text_color(at, g.clone(), lit);
                            if cut < wx1 && soft > 0.0 {
                                const SLICES: usize = 6;
                                let w = soft / SLICES as f32;
                                for s in 0..SLICES {
                                    let x0 = solid + w * s as f32;
                                    let f = 1.0 - (s as f32 + 0.5) / SLICES as f32;
                                    let c = Color32::from_white_alpha((105.0 * edge + (255.0 * a - 105.0 * edge) * f) as u8);
                                    painter.with_clip_rect(band(x0.max(wx0 - 2.0), x0 + w + 0.5)).galley_with_override_text_color(at, g.clone(), c);
                                }
                            }
                        }
                        left -= n;
                    }
                    ui.ctx().request_repaint();
                }
                Some(g) => {
                    // Çalmayan satırlar uzaklaştıkça hafifçe bulanır (zamanlı sözlerde).
                    let dist = cur.map_or(3, |c| (i as i64 - c as i64).unsigned_abs() as usize);
                    let blur = if l.synced && !reduced && cur.is_some() { (0.35 + 0.42 * dist as f32).min(2.2) } else { 0.0 };
                    soft_text(&painter, pos2(x, y0), g, Color32::from_white_alpha((255.0 * a) as u8), blur);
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
            crate::ui::ds::tick(ui.ctx());
        }
        // Kaynak
        if !l.provider.is_empty() {
            let y_end = area.top() + total - area.height() * 0.5 - self.lv.scroll + ds::S4;
            if y_end < area.bottom() {
                painter.text(pos2(area.left() + 40.0, y_end), Align2::LEFT_TOP, t!("sozler.kaynak", ad = l.provider), ds::small(), Color32::from_white_alpha(170));
            }
        }
        if !l.synced && following && now.playing {
            crate::ui::ds::tick(ui.ctx());
        }
        if let Some(at) = seek {
            self.engine.send(Cmd::Seek(at));
            self.lv.touched = f64::NEG_INFINITY;
        }

        // Sağ üst: kaynak, zamanlama kayması, yazı boyu; altta takip durunca "Şarkıya dön".
        let a_minus = Rect::from_center_size(pos2(area.right() - 62.0, area.top() + 18.0), Vec2::splat(30.0));
        let mut tx = a_minus.left() - ds::S3;
        // Başka kaynak: bu kayıt yanlış/alakasızsa sıradaki sağlayıcıya geçilir.
        {
            let r = Rect::from_center_size(pos2(tx - 15.0, a_minus.center().y), Vec2::splat(30.0));
            if IconButton::new(Icon::Refresh, t!("sozler.baska_kaynak")).tip(&t!("sozler.baska_kaynak_ipucu", ad = l.provider)).circle(Color32::from_white_alpha(20)).fg(ds::text()).glyph(15.0).id("soz-kaynak").show(ui, r).clicked()
                && let Some(t) = now.track.clone()
            {
                self.engine.send(Cmd::LyricsElsewhere(t));
            }
            tx = r.left() - ds::S3;
        }
        if l.synced {
            // Zamanlama: −0,5 sn · değer · +0,5 sn.
            let label = if offset == 0 { t!("sozler.zamanlama").to_string() } else { t!("sozler.kayma", n = format!("{:+.1}", offset as f32 / 1000.0)) };
            let g = kit::galley(ui, &label, ds::small(), ds::text(), 120.0);
            let pill = Rect::from_min_max(pos2(tx - g.size().x - 76.0, a_minus.top()), pos2(tx, a_minus.bottom()));
            ui.painter().rect_filled(pill, 15.0, Color32::from_white_alpha(20));
            ui.painter().galley_with_override_text_color(Align2::CENTER_CENTER.anchor_size(pill.center(), g.size()).min, g, ds::text());
            let mut set = None;
            for (dx, d, name) in [(pill.left() + 16.0, -500i64, t!("sozler.daha_gec")), (pill.right() - 16.0, 500, t!("sozler.daha_erken"))] {
                let r = Rect::from_center_size(pos2(dx, pill.center().y), Vec2::splat(26.0));
                let resp = kit::click(ui, r, ("soz-kayma-dugme", d), name);
                let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
                ui.painter().circle_filled(r.center(), 11.0, Color32::from_white_alpha((14.0 * hv) as u8));
                icons::paint_at(ui.painter(), r.center(), 14.0, if d < 0 { Icon::Minus } else { Icon::Plus }, ds::text());
                if resp.on_hover_text(name).clicked() {
                    set = Some(offset + d);
                }
            }
            if let Some(v) = set {
                ui.data_mut(|d| d.insert_temp(off_id, v));
                let _ = if v == 0 { self.engine.db.delete(&format!("soz_kayma:{tid}")) } else { self.engine.db.set(&format!("soz_kayma:{tid}"), &v.to_string()) };
            }
            tx = pill.left() - ds::S3;
            if l.approx {
                kit::text(ui, pos2(tx, a_minus.center().y), Align2::RIGHT_CENTER, t!("sozler.yaklasik"), ds::small(), Color32::from_white_alpha(170), 200.0);
            }
        } else {
            kit::text(ui, pos2(tx, a_minus.center().y), Align2::RIGHT_CENTER, t!("sozler.zamansiz"), ds::small(), Color32::from_white_alpha(170), 240.0);
        }
        let a_plus = Rect::from_center_size(pos2(area.right() - 24.0, area.top() + 18.0), Vec2::splat(30.0));
        for (r, d, name) in [(a_minus, -1i8, t!("sozler.kucult")), (a_plus, 1, t!("sozler.buyut"))] {
            let resp = kit::click(ui, r, ("soz-boyu", d), name);
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            ui.painter().circle_filled(r.center(), 15.0, Color32::from_white_alpha((20.0 + 26.0 * hv) as u8));
            let label = if d < 0 { "A−" } else { "A+" };
            kit::text(ui, r.center(), Align2::CENTER_CENTER, label, crate::fonts::bold(if d < 0 { 12.0 } else { 14.0 }), ds::text(), 30.0);
            if resp.on_hover_text(name).clicked() {
                self.lv.size = (self.lv.size as i8 + d).clamp(0, 3) as u8;
                let _ = self.engine.db.set("soz_boyutu", &self.lv.size.to_string());
            }
        }
        if !following {
            let k = cubic_out(((t_now - self.lv.touched) / 0.25) as f32);
            let g = kit::galley(ui, t!("sozler.sarkiya_don"), ds::title_bold(), Color32::BLACK, 200.0);
            let r = Rect::from_center_size(pos2(area.center().x, area.bottom() - 30.0 + (1.0 - k) * 12.0), vec2(g.size().x + 54.0, 40.0));
            let resp = kit::click(ui, r, "soz-don", t!("sozler.sarkiya_don"));
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            kit::shadow(ui, r, 20.0, 18, [0, 6], Color32::from_black_alpha((120.0 * k) as u8));
            ui.painter().rect_filled(r, 20.0, ds::mix(Color32::WHITE, ds::green(), hv).gamma_multiply(k));
            icons::paint_at(ui.painter(), pos2(r.left() + 22.0, r.center().y), 16.0, Icon::Lyrics, Color32::BLACK.gamma_multiply(k));
            ui.painter().galley_with_override_text_color(pos2(r.left() + 36.0, r.center().y - g.size().y / 2.0), g, Color32::BLACK.gamma_multiply(k));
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
                states::arc_spinner(ui, area.center(), 18.0, ds::text());
                return;
            }
            Some(Err(e)) => {
                kit::text_wrapped_centered(ui, area.center(), &t!("simdi.kunye_alinamadi", hata = e), ds::body(), ds::text(), area.width() - 40.0, 3);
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
            kit::text(ui, r.left_center(), Align2::LEFT_CENTER, &t.title, crate::fonts::bold(24.0), ds::text(), w);
            for (group, people) in &c.groups {
                let label = match group.as_str() {
                    "Artist" => t!("simdi.kunye_sanatcilar"),
                    "Composition & Lyrics" => t!("simdi.kunye_soz_beste"),
                    "Production & Engineering" => t!("simdi.kunye_yapim"),
                    "Performers" => t!("simdi.kunye_icracilar"),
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
                    kit::text(ui, pos2(row.left() + 12.0, row.center().y - 1.0), Align2::LEFT_BOTTOM, name, ds::title_bold(), ds::text(), w - 24.0);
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
                kit::text(ui, r.left_center(), Align2::LEFT_CENTER, &t!("simdi.kunye_kaynak", ad = c.sources.join(", ")), ds::small(), Color32::from_white_alpha(170), w);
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
                states::arc_spinner(ui, area.center(), 18.0, ds::text());
                return;
            }
            Some(Err(e)) => {
                kit::text_wrapped_centered(ui, area.center(), &t!("simdi.yorumlar_alinamadi", hata = e), ds::body(), ds::text(), area.width() - 40.0, 3);
                return;
            }
            Some(Ok(v)) => v,
        };
        if list.is_empty() {
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
            states::empty(&mut c, "yorum-yok", Icon::Comment, t!("simdi.yorum_yok"), t!("simdi.yorum_yok_aciklama"), None);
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
            let head = if list.len() == 1 { t!("simdi.yorum_sayisi_1", n = list.len()) } else { t!("simdi.yorum_sayisi", n = list.len()) };
            kit::text(ui, r.left_center(), Align2::LEFT_CENTER, &head, ds::h3(), ds::text(), w);
            for (i, c) in list.iter().enumerate() {
                let body = kit::galley_wrapped(ui, &c.body, ds::body(), ds::text(), w - 150.0, 6);
                let h = (body.size().y + 36.0).max(60.0);
                let (r, resp) = kit::alloc(ui, vec2(w, h));
                kit::label(&resp, egui::Role::Button, &format!("{}: {}", c.user, c.body));
                let is_near = near == Some(i) && now.pos.abs_diff(c.at_ms) < 8000;
                let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
                let bg = if is_near { kit::with_alpha(ds::soundcloud(), 46) } else { Color32::from_white_alpha((10.0 * hv) as u8 + 6) };
                ui.painter().rect_filled(r.shrink2(vec2(0.0, 3.0)), ds::R_M, bg);
                self.person_avatar(ui, c.avatar.as_deref(), pos2(r.left() + 30.0, r.top() + 28.0), 17.0);
                let tx = r.left() + 60.0;
                let nw = kit::text(ui, pos2(tx, r.top() + 12.0), Align2::LEFT_TOP, &c.user, ds::title_bold(), ds::text(), w * 0.5);
                kit::text(ui, pos2(tx + nw + 8.0, r.top() + 13.0), Align2::LEFT_TOP, &t!("simdi.yorum_zamani", sure = fmt_duration(c.at_ms)), ds::small(), ds::soundcloud(), 80.0);
                ui.painter().galley_with_override_text_color(pos2(tx, r.top() + 34.0), body, ds::text());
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
        kit::label(&resp, egui::Role::Slider, t!("simdi.dalga_formu"));
        let frac = self.seek_drag.unwrap_or(now.frac());
        let hover_f = resp.hover_pos().map(|p| ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0));
        let n = bars.len().max(1);
        let bw = rect.width() / n as f32;
        for (i, v) in bars.iter().enumerate() {
            let h = (v.clamp(0.0, 1.0) * rect.height()).max(2.0);
            let x = rect.left() + i as f32 * bw;
            let f = (i as f32 + 0.5) / n as f32;
            let col = if f <= frac {
                ds::green()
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
                let col = if f <= frac { ds::soundcloud().gamma_multiply(0.45) } else { ds::soundcloud().gamma_multiply(0.9) };
                ui.painter().circle_filled(pos2(x, rect.bottom() + 5.0), 1.8, col);
            }
        }
    }

    /// Zamanlı yorum şeridi: çalan ana gelen yorum, kim yazdıysa onunla, şeritte belirir.
    /// Yakın zamanlı yorumlar birbirini her karede ezmesin diye her biri en az `HOLD` kadar
    /// kalır; yenisi gelince eskisi yukarı kayıp söner, yenisi alttan gelir. Uzun yorum iki
    /// satıra sarılır. İşaretçi yorumun parçadaki yerini gösterir.
    fn comment_lane(&mut self, ui: &egui::Ui, lane: Rect, now: &Now) {
        /// Yorum, zamanından bu kadar sonra şeritten çıkar; aynı anda en fazla iki yorum görünür.
        const SHOW: u64 = 6000;
        const ENTER: f64 = 0.42;
        const EXIT: f64 = 0.28;
        let comments = self.engine.state.lock().unwrap().comments.clone();
        let Some(t) = now.track.as_ref() else { return };
        let list = match comments {
            Some((id, Ok(list))) if id == t.id && now.dur > 0 => list,
            _ => return,
        };
        let key = egui::Id::NULL.with(("yorum-serit", t.id.as_str()));
        let tnow = ui.input(|i| i.time);
        let reduced = ds::reduced(ui.ctx());
        // Görünen yorumlar: (sıra, girdiği an); çıkanlar: (sıra, çıktığı an, son yeri).
        type Lane = (Vec<(usize, f64)>, Vec<(usize, f64, Rect)>, std::collections::HashMap<usize, Rect>);
        let (mut shown, mut leaving, mut places): Lane = ui.data(|d| d.get_temp(key)).unwrap_or_default();
        // Zamanı geçmiş en yeni iki yorum (aynı anda gelenlerde metni kısa olan önce).
        let mut want: Vec<usize> = list.iter().enumerate().filter(|(_, c)| c.at_ms <= now.pos && now.pos - c.at_ms < SHOW).map(|(i, _)| i).collect();
        want.sort_by_key(|&i| (std::cmp::Reverse(list[i].at_ms), list[i].body.len()));
        want.truncate(2);
        for (i, _) in shown.iter().filter(|(i, _)| !want.contains(i)) {
            if let Some(r) = places.get(i) {
                leaving.push((*i, tnow, *r));
            }
        }
        shown.retain(|(i, _)| want.contains(i));
        for i in &want {
            if !shown.iter().any(|(s, _)| s == i) {
                shown.push((*i, tnow));
            }
        }
        leaving.retain(|(_, at, _)| tnow - at < EXIT && !reduced);
        // Yerleşim: her kart yorumun zaman çizgisindeki yerine yakın; iki kart çakışırsa eskisi
        // kenara itilir (üst üste binmez).
        let card_w = |i: usize| -> f32 {
            let c = &list[i];
            let name = kit::galley(ui, &c.user, crate::fonts::bold(12.5), ds::soundcloud(), 140.0).size().x;
            let body = kit::galley(ui, &c.body, ds::small(), ds::text(), f32::INFINITY).size().x;
            (44.0 + name.max(body) + 16.0).clamp(140.0, (lane.width() * 0.48).max(140.0))
        };
        let mut rects: Vec<(usize, f64, Rect)> = Vec::new();
        let mut order: Vec<&(usize, f64)> = shown.iter().collect();
        order.sort_by(|a, b| b.1.total_cmp(&a.1));
        for &&(i, at) in &order {
            let w = card_w(i);
            let f = (list[i].at_ms as f32 / now.dur as f32).clamp(0.0, 1.0);
            let mut x = (lane.left() + lane.width() * f - 22.0).clamp(lane.left(), lane.right() - w);
            if let Some((_, _, other)) = rects.first() {
                let r = Rect::from_min_size(pos2(x, lane.top()), vec2(w, lane.height()));
                if r.intersects(other.expand(6.0)) {
                    // Yeniye yer aç: sığan tarafa it.
                    x = if other.left() - lane.left() >= w + 12.0 { other.left() - 12.0 - w } else { (other.right() + 12.0).min(lane.right() - w) };
                }
            }
            rects.push((i, at, Rect::from_min_size(pos2(x, lane.top()), vec2(w, lane.height()))));
        }
        // Kart yeri yumuşakça kayar (eskisi kenara itilince).
        for (i, _, r) in rects.iter_mut() {
            let id = key.with(("x", *i));
            let x = ui.ctx().animate_value_with_time(id, r.left(), if reduced { 0.0 } else { 0.25 });
            *r = Rect::from_min_size(pos2(x, r.top()), r.size());
            places.insert(*i, *r);
        }
        places.retain(|i, _| shown.iter().any(|(s, _)| s == i) || leaving.iter().any(|(l, _, _)| l == i));
        let mut animating = !leaving.is_empty();
        let painter = ui.painter().with_clip_rect(lane.expand2(vec2(8.0, 12.0)).intersect(ui.clip_rect()));
        let draw = |app: &mut App, i: usize, r: Rect, alpha: f32, scale: f32, dy: f32| {
            let c = &list[i];
            let b = Rect::from_center_size(r.center() + vec2(0.0, dy), r.size() * scale);
            // Cam baloncuk: koyu yarı saydam, ince turuncu kenar, altında zamanına işaret eden uç.
            kit::shadow(ui, b, 14.0, 16, [0, 6], Color32::from_black_alpha((90.0 * alpha) as u8));
            painter.rect_filled(b, 14.0, Color32::from_rgba_unmultiplied(16, 16, 18, (200.0 * alpha) as u8));
            painter.rect_stroke(b, 14.0, egui::Stroke::new(1.0, ds::soundcloud().gamma_multiply(0.28 * alpha)), egui::StrokeKind::Inside);
            let f = (c.at_ms as f32 / now.dur as f32).clamp(0.0, 1.0);
            let tip_x = (lane.left() + lane.width() * f).clamp(b.left() + 14.0, b.right() - 14.0);
            let tip = vec![pos2(tip_x - 6.0, b.bottom() - 0.5), pos2(tip_x + 6.0, b.bottom() - 0.5), pos2(tip_x, b.bottom() + 6.0)];
            painter.add(egui::Shape::convex_polygon(tip, Color32::from_rgba_unmultiplied(16, 16, 18, (200.0 * alpha) as u8), egui::Stroke::NONE));
            let av = pos2(b.left() + 22.0, b.center().y);
            match c.avatar.as_deref().filter(|u| !u.contains("default_avatar") && alpha > 0.35) {
                Some(u) => app.avatar(ui, Some(u), av, 13.0 * scale),
                None => {
                    painter.circle_filled(av, 13.0 * scale, ds::soundcloud().gamma_multiply(0.25 * alpha));
                    icons::paint_at(&painter, av, 13.0, Icon::Comment, ds::soundcloud().gamma_multiply(alpha));
                }
            }
            let tx = b.left() + 42.0;
            let tw = b.right() - tx - 12.0;
            let name = kit::galley(ui, &c.user, crate::fonts::bold(12.5), ds::soundcloud(), tw);
            let body = kit::galley(ui, &c.body, ds::small(), ds::text(), tw);
            let top = b.center().y - (name.size().y + body.size().y) / 2.0;
            painter.galley_with_override_text_color(pos2(tx, top), name.clone(), ds::soundcloud().gamma_multiply(alpha));
            painter.galley_with_override_text_color(pos2(tx, top + name.size().y), body, ds::text().gamma_multiply(alpha));
        };
        for (i, at, r) in leaving.clone() {
            let k = ((tnow - at) / EXIT).clamp(0.0, 1.0) as f32;
            let e = 1.0 - (1.0 - k).powi(3);
            draw(self, i, r, 1.0 - e, 1.0 - 0.06 * e, -10.0 * e);
        }
        for (i, at, r) in rects.clone() {
            let k = if reduced { 1.0 } else { ((tnow - at) / ENTER).clamp(0.0, 1.0) as f32 };
            animating |= k < 1.0;
            // Yaylı giriş: hafif taşarak büyür, aşağıdan yükselir.
            let c1 = 1.7;
            let x = k - 1.0;
            let spring = 1.0 + (c1 + 1.0) * x * x * x + c1 * x * x;
            draw(self, i, r, k.min(1.0), 0.9 + 0.1 * spring, 10.0 * (1.0 - spring));
        }
        ui.data_mut(|d| d.insert_temp(key, (shown, leaving, places)));
        if animating {
            ui.ctx().request_repaint();
        } else if !want.is_empty() || list.iter().any(|c| c.at_ms > now.pos) {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }
    }
}

/// Künyedeki rol adlarının seçili dildeki karşılığı ("Composer, Lyricist" → "Besteci, Söz yazarı").
fn credit_role(role: &str) -> String {
    role.split(", ")
        .map(|r| match r {
            "Main Artist" => t!("simdi.rol_ana_sanatci"),
            "Featured Artist" => t!("simdi.rol_konuk_sanatci"),
            "Composer" => t!("simdi.rol_besteci"),
            "Lyricist" => t!("simdi.rol_soz_yazari"),
            "Producer" => t!("simdi.rol_yapimci"),
            "Co-Producer" => t!("simdi.rol_ortak_yapimci"),
            "Executive Producer" => t!("simdi.rol_yurutucu_yapimci"),
            "Mixing Engineer" => t!("simdi.rol_miks"),
            "Mastering Engineer" => t!("simdi.rol_mastering"),
            "Recording Engineer" => t!("simdi.rol_kayit"),
            "Engineer" => t!("simdi.rol_muhendis"),
            "Writer" | "Songwriter" => t!("simdi.rol_sarki_yazari"),
            "Arranger" => t!("simdi.rol_duzenleyen"),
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
pub(crate) fn current_line(l: &Lyrics, pos: u64) -> Option<usize> {
    l.lines.iter().rposition(|(at, _)| *at <= pos)
}

/// Çalan satırın dolma oranı (0..1). Kelime zamanları varsa kelimeden kelimeye; yoksa satırın
/// uzunluğundan kestirilen söyleme süresine göre (bir sonraki satırı geçmeden).
pub(crate) fn line_progress(l: &Lyrics, i: usize, pos: u64) -> f32 {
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

/// Yazıyı yumuşak (bulanık görünümlü) çiz: `blur` piksel kadar dört yöne kaydırılmış soluk
/// kopyalar ve ortada biraz daha belirgin bir kopya. Yazı tipiyle gerçek bulanıklık yapılamıyor;
/// bu, uzaktaki satırlara Apple Music'teki odak dışı hissini verir.
fn soft_text(p: &egui::Painter, pos: egui::Pos2, g: &std::sync::Arc<egui::Galley>, c: Color32, blur: f32) {
    if blur < 0.3 {
        p.galley_with_override_text_color(pos, g.clone(), c);
        return;
    }
    let k = (blur / 2.2).clamp(0.0, 1.0);
    p.galley_with_override_text_color(pos, g.clone(), c.gamma_multiply(0.55 - 0.2 * k));
    for d in [vec2(-blur, 0.0), vec2(blur, 0.0), vec2(0.0, -blur), vec2(0.0, blur)] {
        p.galley_with_override_text_color(pos + d, g.clone(), c.gamma_multiply(0.24));
    }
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
    /// Kapağın yumuşak bulanık, akan hâli.
    Cover,
    /// Kapağın bilinçli olarak pikselli hâli.
    Pixel,
    /// Sanatçı fotoğrafları (hafif bulanık, yavaş yakınlaşan slayt).
    Artist,
    /// Temalar: akışkan mermer (GPU), kutup ışıkları, düz.
    Fluid,
    Aurora,
    /// Kapağın renklerinden akan renk ağı (Apple Music'teki gibi).
    Mesh,
    /// Müziğe tepki veren dalgalar ve yıldızlar.
    Waves,
    Stars,
    Plain,
}

impl Backdrop {
    fn from_kv(v: Option<&str>) -> Self {
        match v {
            Some("piksel") => Backdrop::Pixel,
            Some("sanatci") => Backdrop::Artist,
            Some("akiskan") => Backdrop::Fluid,
            Some("aurora") => Backdrop::Aurora,
            Some("renk_agi") => Backdrop::Mesh,
            Some("dalga") => Backdrop::Waves,
            Some("yildiz") => Backdrop::Stars,
            Some("duz") => Backdrop::Plain,
            _ => Backdrop::Cover,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Backdrop::Cover => "kapak",
            Backdrop::Pixel => "piksel",
            Backdrop::Artist => "sanatci",
            Backdrop::Fluid => "akiskan",
            Backdrop::Aurora => "aurora",
            Backdrop::Mesh => "renk_agi",
            Backdrop::Waves => "dalga",
            Backdrop::Stars => "yildiz",
            Backdrop::Plain => "duz",
        }
    }
}

/// Rengin tonunu çevir (`dh`: tam tur oranı); koyu zeminde seçilsin diye parlaklık korunur.
fn hue_shift(c: Color32, dh: f32) -> Color32 {
    let mut h = egui::ecolor::Hsva::from(c);
    h.h = (h.h + dh).rem_euclid(1.0);
    Color32::from(h)
}

/// Renk ağı: kapağın renginden türetilen beş büyük, yumuşak renk alanı yavaşça dolaşır ve
/// birbirine karışır; üstte ters yönde dönen ikinci bir katman (Apple Music'in canlı zemini gibi).
fn mesh(ui: &egui::Ui, stage: Rect, tint: Color32, t: f64) {
    let base = ds::mix(Color32::from_rgb(10, 10, 14), tint, 0.22);
    ui.painter().rect_filled(stage, ds::R_XL, base);
    let painter = ui.painter().with_clip_rect(stage.intersect(ui.clip_rect()));
    let cols = [tint, hue_shift(tint, 0.07), hue_shift(tint, -0.09), ds::mix(tint, Color32::WHITE, 0.25), ds::mix(hue_shift(tint, 0.18), Color32::BLACK, 0.2)];
    let t = t as f32;
    for (i, c) in cols.iter().enumerate() {
        let fi = i as f32;
        let a = t * (0.06 + 0.013 * fi) + fi * 1.7;
        let b = t * (0.045 + 0.011 * fi) + fi * 2.9;
        let center = stage.center() + vec2(a.cos() * stage.width() * 0.32, b.sin() * stage.height() * 0.3);
        let r = stage.width().max(stage.height()) * (0.42 - 0.03 * fi);
        for k in 0..22 {
            let f = 1.0 - k as f32 / 22.0;
            painter.circle_filled(center, r * f, kit::with_alpha(*c, (6.0 + 6.0 * (1.0 - f)) as u8));
        }
    }
}

/// Dalgalar: ekran boyunca ince ışık şeritleri; genlikleri çalan sesin gücüyle büyür.
fn waves(ui: &egui::Ui, stage: Rect, tint: Color32, t: f64, energy: f32, live: bool) {
    ui.painter().rect_filled(stage, ds::R_XL, ds::mix(Color32::from_rgb(6, 6, 10), tint, 0.1));
    let painter = ui.painter().with_clip_rect(stage.intersect(ui.clip_rect()));
    let t = if live { t as f32 } else { 0.0 };
    let cols = [tint, hue_shift(tint, 0.1), hue_shift(tint, -0.12), ds::mix(tint, Color32::WHITE, 0.4)];
    for (i, c) in cols.iter().enumerate() {
        let fi = i as f32;
        let amp = stage.height() * (0.05 + 0.04 * fi / 3.0) * (0.5 + 1.6 * energy);
        let y0 = stage.center().y + (fi - 1.5) * stage.height() * 0.08;
        let n = 120;
        let pts: Vec<egui::Pos2> = (0..=n)
            .map(|k| {
                let x = stage.left() + stage.width() * k as f32 / n as f32;
                let u = k as f32 / n as f32 * std::f32::consts::TAU;
                let y = y0 + amp * ((u * (1.5 + 0.4 * fi) + t * (0.8 + 0.3 * fi)).sin() + 0.35 * (u * 3.7 - t * 1.3 + fi).sin());
                pos2(x, y)
            })
            .collect();
        for (w, a) in [(14.0, 18u8), (6.0, 50), (2.0, 200)] {
            painter.add(egui::Shape::line(pts.clone(), egui::Stroke::new(w, kit::with_alpha(*c, a))));
        }
    }
    if live {
        ui.ctx().request_repaint();
    }
}

/// Yıldızlar: merkezden dışa akan yıldız alanı; müzik güçlendikçe hızlanır, parlar.
fn stars(ui: &egui::Ui, stage: Rect, tint: Color32, t: f64, energy: f32, live: bool) {
    ui.painter().rect_filled(stage, ds::R_XL, ds::mix(Color32::from_rgb(3, 3, 8), tint, 0.08));
    let painter = ui.painter().with_clip_rect(stage.intersect(ui.clip_rect()));
    let center = stage.center();
    let speed = 0.08 + 0.35 * energy;
    // Yıldızın derinliği zamanla azalır (yakınlaşır); sürekli yenilenmesi için kesirli kısım.
    let time = if live { t as f32 } else { 0.0 };
    for i in 0..220u32 {
        let h = (i.wrapping_mul(2_654_435_761)) as f32 / u32::MAX as f32;
        let h2 = (i.wrapping_mul(40_503).wrapping_add(17)) as f32 / u32::MAX as f32 * 4096.0 % 1.0;
        let angle = h * std::f32::consts::TAU;
        let depth = 1.0 - ((h2 + time * speed * (0.6 + 0.8 * h)) % 1.0);
        let dist = (1.0 - depth).powf(2.2) * stage.width().max(stage.height()) * 0.75;
        let p = center + vec2(angle.cos(), angle.sin()) * dist;
        let size = 0.6 + 2.4 * (1.0 - depth);
        let a = ((1.0 - depth) * 255.0 * (0.6 + 0.4 * energy)) as u8;
        let c = if i % 7 == 0 { kit::with_alpha(ds::mix(tint, Color32::WHITE, 0.5), a) } else { Color32::from_white_alpha(a) };
        painter.circle_filled(p, size, c);
    }
    if live {
        ui.ctx().request_repaint();
    }
}

/// Kutup ışıkları: kapağın renginden üç yumuşak ışık lekesi koyu zeminde yavaşça dolaşır.
fn aurora(ui: &egui::Ui, stage: Rect, tint: Color32, t: f64) {
    ui.painter().rect_filled(stage, ds::R_XL, ds::mix(Color32::from_rgb(6, 6, 9), tint, 0.08));
    let painter = ui.painter().with_clip_rect(stage.intersect(ui.clip_rect()));
    let cols = [tint, hue_shift(tint, 0.14), hue_shift(tint, -0.12)];
    for (i, c) in cols.iter().enumerate() {
        let a = t as f32 * (0.05 + 0.017 * i as f32) + i as f32 * 2.1;
        let center = stage.center() + vec2(a.cos() * stage.width() * 0.28, (a * 1.3).sin() * stage.height() * 0.22);
        let r = stage.height() * (0.55 - 0.08 * i as f32);
        for k in 0..18 {
            let f = 1.0 - k as f32 / 18.0;
            painter.circle_filled(center, r * f, kit::with_alpha(*c, (7.0 + 3.0 * (1.0 - f)) as u8));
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
        let name = t.artist.split(", ").next().unwrap_or_default().to_string();
        let (page, extra) = {
            let st = self.engine.state.lock().unwrap();
            (st.artist_pages.get(&key).cloned(), st.artist_photos.get(&name).cloned())
        };
        if page.is_none() && !key.starts_with("ad:") && self.requested_pages.insert(format!("zemin:{key}")) {
            self.engine.send(Cmd::LoadArtist(key.clone()));
        }
        if extra.is_none() && !name.is_empty() && self.requested_pages.insert(format!("foto:{name}")) {
            self.engine.send(Cmd::LoadArtistPhotos(name.clone()));
        }
        // Geniş görseller önce (TheAudioDB fanart'ı, Spotify bandı), sonra galeri ve portreler.
        let mut imgs: Vec<String> = Vec::new();
        let page_imgs = page.iter().flat_map(|p| p.banner.iter().chain(p.gallery.iter()).chain(p.image.iter()));
        for u in extra.iter().flatten().chain(page_imgs) {
            if !imgs.contains(u) {
                imgs.push(u.clone());
            }
        }
        if imgs.is_empty() {
            self.backdrop(ui, cover, stage, ds::R_XL, live.then_some(t_now));
            return;
        }
        // Yavaşça yakınlaşıp kayan fotoğraflar (Ken Burns), yumuşak geçişle.
        let n = imgs.len();
        let still = !live || ds::reduced(ui.ctx());
        let slot = if still { 0.0 } else { (t_now / ARTIST_SLIDE).floor() };
        let i = slot as usize % n;
        let p = if still { 0.5 } else { ((t_now - slot * ARTIST_SLIDE) / ARTIST_SLIDE) as f32 };
        let k = if n > 1 && !still { ((t_now - slot * ARTIST_SLIDE) / ARTIST_FADE).clamp(0.0, 1.0) as f32 } else { 1.0 };
        if !self.ken_burns(ui, &imgs[i], stage, p, i, 1.0) && !self.backdrop(ui, cover, stage, ds::R_XL, live.then_some(t_now)) {
            return;
        }
        if k < 1.0 {
            // Önceki fotoğraf üstte sönerek çıkar (sürdüğü hareketle).
            let j = (i + n - 1) % n;
            self.ken_burns(ui, &imgs[j], stage, 1.0 + p, j, 1.0 - k);
        }
        if !still {
            crate::ui::ds::tick(ui.ctx());
        }
    }

    /// Hafif bulanık fotoğraf, sahneyi kaplayacak biçimde kırpılıp `p` (0..1) ilerledikçe
    /// yakınlaşarak ve `seed`'e göre bir yöne kayarak. Görsel hazırsa true.
    fn ken_burns(&mut self, ui: &egui::Ui, url: &str, stage: Rect, p: f32, seed: usize, alpha: f32) -> bool {
        let uri = images::soft_uri(&crate::ui::data::art(url, 640.0));
        self.keep_image(ui, &uri);
        let Ok(egui::load::TexturePoll::Ready { texture }) = ui.ctx().try_load_texture(&uri, egui::TextureOptions::LINEAR, egui::SizeHint::default()) else { return false };
        let (ai, a_s) = (texture.size.x / texture.size.y.max(1.0), stage.width() / stage.height().max(1.0));
        let (uw, uh) = if ai > a_s { (a_s / ai, 1.0) } else { (1.0, ai / a_s) };
        let z = 1.0 / (1.04 + 0.14 * p.clamp(0.0, 1.4));
        let (uw, uh) = (uw * z, uh * z);
        let dirs = [(1.0, 0.25), (-1.0, 0.15), (0.35, -1.0), (-0.3, 0.8)];
        let (dx, dy) = dirs[seed % dirs.len()];
        let m = p.clamp(0.0, 1.4) - 0.5;
        // Yüzler çoğunlukla üst yarıda: dikey odak biraz yukarıda.
        let cx = (0.5 + dx * (1.0 - uw) * 0.45 * m).clamp(uw / 2.0, 1.0 - uw / 2.0);
        let cy = (0.38 + dy * (1.0 - uh) * 0.45 * m).clamp(uh / 2.0, 1.0 - uh / 2.0);
        let uv = Rect::from_center_size(pos2(cx, cy), vec2(uw, uh));
        egui::Image::new(texture).uv(uv).tint(Color32::WHITE.gamma_multiply(alpha)).corner_radius(egui::CornerRadius::same(ds::R_XL as u8)).paint_at(ui, stage);
        true
    }
}
