//! Alttaki oynatıcı: içerik alanının altında yüzen yuvarlak kart (Etkinlik paneliyle aynı dil).
//!
//! - Sol: kapak (üzerine gelince büyür ve "büyüt" simgesi belirir; tıklayınca büyük oynatıcı),
//!   sığmayınca kayan başlık, her biri ayrı bağlantı olan sanatçılar, nereden çaldığı; kalp ve
//!   playlist'e ekle. Bu bölgede sağ tık parçanın bütün seçeneklerini açar.
//! - Orta: karıştır · önceki · oynat · sonraki · tekrar; altında süreleriyle ilerleme çubuğu
//!   (üzerine gelince imlecin olduğu an balonda). Sağdaki süreye tıklayınca kalan süre.
//! - Sağ: büyük oynatıcı, sözler/yorumlar, kuyruk, aygıt, uyku zamanlayıcısı, ses.
//!
//! Kartın sol yanı çalan kapağın rengine bürünür; parça değişince kapak ve yazılar yumuşakça
//! yer değiştirir. Dar pencerede önce aygıt ve süreler, sonra karıştır/tekrar gizlenir.

use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, Sense, Stroke, Vec2, pos2, vec2};

use crate::{
    engine::Cmd,
    icons::{self, Icon},
    model::{Source, Track},
    queue::Repeat,
    ui::{
        App, Route,
        data::context_route,
        ds, images,
        kit::{self, button, button::IconButton, dialog::Dialog, menu, slider, states},
    },
};

/// Oynatıcının animasyon durumu (parça geçişi, kapak rengi, düğme dürtmeleri).
pub(crate) struct PlayerFx {
    /// Ekranda gösterilen parça ve kapağı; değişince öncekisi `prev`'e geçer.
    shown: Option<(Track, Option<String>)>,
    pub prev: Option<(Track, Option<String>)>,
    pub changed_at: f64,
    /// Kartın sol yanının o anki rengi (Oklab, hedef renge yumuşakça yaklaşır) ve hızı.
    tint: [f32; 3],
    tint_vel: [f32; 3],
    /// Son bilinen kapak rengi: yeni kapak çözülene dek bu tutulur (araya griye dönüş girmesin).
    tint_target: Color32,
    /// Önceki / sonraki düğmesine basılan an (düğme o yöne kısa bir dürtme yapar).
    nudge: [f64; 2],
    /// Oynat düğmesine basılan an (yayılan halka).
    pulse: f64,
    /// Sağdaki süre: kalan süre mi.
    pub remaining: bool,
}

impl PlayerFx {
    pub fn new(remaining: bool) -> Self {
        Self { shown: None, prev: None, changed_at: f64::NEG_INFINITY, tint: oklab(NEUTRAL), tint_vel: [0.0; 3], tint_target: NEUTRAL, nudge: [f64::NEG_INFINITY; 2], pulse: f64::NEG_INFINITY, remaining }
    }
}

const NEUTRAL: Color32 = Color32::from_rgb(64, 64, 72);

fn to_lin(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn from_lin(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round() as u8
}

/// sRGB → Oklab (Björn Ottosson).
fn oklab(c: Color32) -> [f32; 3] {
    let (r, g, b) = (to_lin(c.r()), to_lin(c.g()), to_lin(c.b()));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s]
}

fn from_oklab([l, a, b]: [f32; 3]) -> Color32 {
    let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    let r = 4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_;
    let g = -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_;
    let bb = -0.004_196_086_3 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_;
    Color32::from_rgb(from_lin(r), from_lin(g), from_lin(bb))
}
/// Süre yazılarının yeri ("12:34" ve kalan "-1:02:03" sığar).
const TIME_W: f32 = 44.0;

/// Oynatıcı kartının üç sütunu: (sol, orta, sağ). Geniş pencerede sol ve sağ eşit (%30);
/// orta en az ~330 px'e kadar önce sağ, sonra sol daralır.
pub(crate) fn columns(card: Rect) -> (Rect, Rect, Rect) {
    const LEFT_MIN: f32 = 240.0;
    const RIGHT_MIN: f32 = 96.0;
    const CENTER_MIN: f32 = 330.0;
    let w = card.width();
    let side = (w * 0.3).min(420.0);
    let (mut lw, mut rw) = (side.max(LEFT_MIN), side.max(RIGHT_MIN));
    let short = CENTER_MIN - (w - lw - rw);
    if short > 0.0 {
        let take_r = (rw - RIGHT_MIN).max(0.0).min(short);
        rw -= take_r;
        lw -= (lw - LEFT_MIN).max(0.0).min(short - take_r);
    }
    // Çok dar: orta neyse o (karıştır/tekrar gizlenir), sütunlar yine örtüşmez.
    let l = Rect::from_min_max(card.min, pos2(card.left() + lw, card.bottom()));
    let r = Rect::from_min_max(pos2((card.right() - rw).max(l.right()), card.top()), card.max);
    let c = Rect::from_min_max(pos2(l.right(), card.top()), pos2(r.left(), card.bottom()));
    (l, c, r)
}
/// Parça geçişi (sn).
const SWAP: f64 = 0.32;

impl App {
    pub(crate) fn player(&mut self, ui: &mut egui::Ui, bar: Rect) {
        let now = self.now();
        let t_now = ui.input(|i| i.time);
        let card = Rect::from_min_max(pos2(bar.left() + ds::S3, bar.top() + ds::S1), pos2(bar.right() - ds::S3, bar.bottom() - ds::S3));
        let tint = self.player_tint(ui, now.art.as_deref());

        // ---- zemin: mat cam kartı ya da (düz) kartsız çubuk ----
        // Camda gölge yok: gölge içi dolu bulanık bir kutu, camın arkasını karartıp bulanık
        // içeriği gizliyordu. Cam kendi ince kenarı ve üst ışığıyla ayrılır.
        let glass = self.glass_on() && self.gfx.glass(ui, card, ds::r_xl(), if ds::is_light() { Color32::from_rgba_unmultiplied(250, 250, 252, 96) } else { Color32::from_rgba_unmultiplied(18, 18, 22, 72) }, 0.85);
        if glass {
            let glow = Rect::from_min_max(card.min, pos2(card.left() + card.width() * 0.45, card.bottom()));
            let r = ds::r_xl() as u8;
            kit::round_gradient(ui, glow, CornerRadius { nw: r, sw: r, ne: 0, se: 0 }, kit::with_alpha(tint, 70), Color32::TRANSPARENT, false);
            ui.painter().rect_stroke(card, ds::r_xl(), Stroke::new(1.0, ds::veil(10)), egui::StrokeKind::Inside);
        } else {
            // Düz: yalnız hap biçimli kart. Çevresine hiçbir şey çizilmez (sayfa kartın etrafında
            // görünmeye devam eder); gölge küçük ve yumuşak ki kartın çevresinde koyu bir kutu
            // gibi durmasın.
            kit::shadow(ui, card, ds::r_xl(), 12, [0, 3], ds::shadow(46));
            let card_bg = ds::mix(ds::surface(), ds::bg(), 0.2);
            ui.painter().rect_filled(card, ds::r_xl(), card_bg);
            // Kapağın tarafında, kapağın renginde süzülen ışık (kartın içinde).
            let glow = Rect::from_min_max(card.min, pos2(card.left() + card.width() * 0.45, card.bottom()));
            let r = ds::r_xl() as u8;
            kit::round_gradient(ui, glow, CornerRadius { nw: r, sw: r, ne: 0, se: 0 }, kit::with_alpha(tint, if ds::is_light() { 70 } else { 110 }), kit::with_alpha(card_bg, 0), false);
            ui.painter().rect_stroke(card, ds::r_xl(), Stroke::new(1.0, ds::veil(12)), egui::StrokeKind::Inside);
        }

        // Üç sütun (Spotify gibi): sol parça, orta denetimler, sağ yardımcılar. Sol ve sağ aynı
        // genişlikte ki denetimler gerçekten ortada dursun. Yer azalınca önce sağ, sonra sol
        // sütun daralır; sağdaki düğmeler "⋯"ye, ses kaydırıcısı simgeye, en son karıştır ve
        // tekrar gizlenir. Sütunlar birbirine hiç taşmaz (her biri yalnız kendi alanına çizer).
        let (l, c, r) = columns(card);
        let show_modes = c.width() >= 270.0;
        self.player_left(ui, card, l.right(), &now, t_now);
        self.player_center(ui, card, c, &now, show_modes, t_now);
        self.player_right(ui, card, r, &now);
    }

    /// Parça değişti mi: değiştiyse eskisini geçiş için sakla (her karenin başında, sayfalar
    /// da aynı geçişi kullansın diye).
    pub(crate) fn player_track_change(&mut self, now: &crate::ui::data::Now, t_now: f64) {
        let key = |s: &Option<(Track, Option<String>)>| s.as_ref().map(|(t, _)| (t.source, t.id.clone()));
        let cur = now.track.as_ref().map(|t| (t.source, t.id.clone()));
        if key(&self.fx.shown) != cur && self.fx.shown.is_some() && cur.is_some() {
            self.fx.prev = self.fx.shown.take();
            self.fx.changed_at = t_now;
        }
        self.fx.shown = now.track.clone().map(|t| (t, now.art.clone()));
    }

    /// Kapağın rengine yumuşakça geç (renk kapak çözülünce bilinir). Geçiş Oklab'da (algıya
    /// göre eşit adımlı: maviden turuncuya giderken araya bulanık gri ya da mor girmez) ve
    /// kritik sönümlü yayla (~0,9 sn, taşmadan; başı ve sonu yumuşak). Önceden sRGB'de 8 bitlik
    /// adımlarla ilerliyordu: yavaşlarken renk basamak basamak atlıyor, sonda hedefe sıçrıyordu;
    /// yeni kapak çözülene dek de griye dönüp sonra yeni renge gidiyordu.
    pub(super) fn player_tint(&mut self, ui: &egui::Ui, art: Option<&str>) -> Color32 {
        match art {
            None => self.fx.tint_target = NEUTRAL,
            Some(a) => {
                if let Some(c) = images::cover_color(a) {
                    self.fx.tint_target = ds::ambient(c);
                }
            }
        }
        let target = oklab(self.fx.tint_target);
        if ds::reduced(ui.ctx()) {
            self.fx.tint = target;
            self.fx.tint_vel = [0.0; 3];
        } else {
            let dt = ui.input(|i| i.stable_dt).min(1.0 / 20.0);
            let omega = 6.5;
            let e = (-omega * dt).exp();
            let mut moving = false;
            for i in 0..3 {
                let d = self.fx.tint[i] - target[i];
                let c = self.fx.tint_vel[i] + omega * d;
                let x = target[i] + (d + c * dt) * e;
                let v = (c - omega * (d + c * dt)) * e;
                if (x - target[i]).abs() < 1e-4 && v.abs() < 1e-3 {
                    self.fx.tint[i] = target[i];
                    self.fx.tint_vel[i] = 0.0;
                } else {
                    self.fx.tint[i] = x;
                    self.fx.tint_vel[i] = v;
                    moving = true;
                }
            }
            if moving {
                crate::ui::ds::tick(ui.ctx());
            }
        }
        from_oklab(self.fx.tint)
    }

    // ------------------------------------------------------------------ sol: parça

    fn player_left(&mut self, ui: &mut egui::Ui, card: Rect, left_end: f32, now: &crate::ui::data::Now, t_now: f64) {
        let cy = card.center().y;
        let info = Rect::from_min_max(card.min, pos2(left_end, card.bottom()));
        // Önce zemin: üstündeki bağlantılar tıklamayı alır; sağ tık bölgenin her yerinde menüyü açar.
        let bg = ui.interact(info, ui.make_persistent_id("oynatici-sol"), Sense::hover());
        let Some(t) = now.track.clone() else {
            let cover = Rect::from_center_size(pos2(card.left() + ds::S4 + 31.0, cy), Vec2::splat(62.0));
            ui.painter().rect_filled(cover, ds::r_m(), ds::well());
            icons::paint_at(ui.painter(), cover.center(), 24.0, Icon::Note, ds::text3());
            kit::text(ui, pos2(cover.right() + ds::S4, cy - 1.0), Align2::LEFT_BOTTOM, t!("oynatici.bos_baslik"), ds::title(), ds::text2(), 260.0);
            kit::text(ui, pos2(cover.right() + ds::S4, cy + 3.0), Align2::LEFT_TOP, t!("oynatici.bos_ipucu"), ds::small(), ds::text3(), 300.0);
            return;
        };
        let k = if ds::reduced(ui.ctx()) { 1.0 } else { (((t_now - self.fx.changed_at) / SWAP) as f32).clamp(0.0, 1.0) };
        let ease = 1.0 - (1.0 - k).powi(3);
        if k < 1.0 {
            crate::ui::ds::tick(ui.ctx());
        } else {
            self.fx.prev = None;
        }

        // Kapak: üzerine gelince büyür, üstüne "büyüt" simgesi gelir.
        let base = Rect::from_center_size(pos2(card.left() + ds::S4 + 31.0, cy), Vec2::splat(62.0));
        let resp = kit::click(ui, base, "oynatici-kapak", t!("oynatici.simdi_ac"));
        let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::MED);
        let pressed = resp.is_pointer_button_down_on();
        let cover = Rect::from_center_size(base.center(), base.size() * (1.0 + 0.06 * hover - if pressed { 0.04 } else { 0.0 }));
        kit::shadow(ui, cover, ds::r_m(), 18, [0, 6], Color32::from_black_alpha((90.0 + 60.0 * hover) as u8));
        if let Some((_, old_art)) = self.fx.prev.clone().filter(|_| k < 1.0) {
            // Eski kapak küçülerek söner, yenisi üstüne belirir.
            let old = Rect::from_center_size(cover.center(), cover.size() * (1.0 - 0.12 * ease));
            self.image(ui, old_art.as_deref(), old, ds::r_m(), ds::well());
            ui.painter().rect_filled(old, ds::r_m(), Color32::from_black_alpha((160.0 * ease) as u8));
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt("oynatici-kapak-gecis").max_rect(cover));
            child.set_opacity(ease);
            let grow = Rect::from_center_size(cover.center(), cover.size() * (0.9 + 0.1 * ease));
            self.image(&child, now.art.as_deref(), grow, ds::r_m(), ds::well());
        } else {
            self.image(ui, now.art.as_deref(), cover, ds::r_m(), ds::well());
        }
        if hover > 0.01 {
            ui.painter().rect_filled(cover, ds::r_m(), Color32::from_black_alpha((110.0 * hover) as u8));
            icons::paint_at(ui.painter(), cover.center() - vec2(0.0, 4.0 * (1.0 - hover)), 22.0, Icon::Expand, Color32::from_white_alpha((255.0 * hover) as u8));
        }
        if resp.on_hover_text(t!("oynatici.buyuk_ac")).clicked() {
            self.open_now_playing();
        }
        self.cover_hint(ui, cover, t_now);

        // Yazılar: geçişte eskisi yukarı kayıp söner, yenisi aşağıdan gelir.
        let tx = base.right() + ds::S4;
        // Dar sütunda "playlist'e ekle" sağ tık menüsüne kalır; başlığa yer açılır.
        let roomy = left_end - tx - 64.0 - ds::S2 >= 150.0;
        let actions_w = if roomy { 64.0 } else { 30.0 };
        let tw = (left_end - tx - actions_w - ds::S2).clamp(60.0, 300.0);
        let dy = (1.0 - ease) * 10.0;
        if let Some((old, _)) = self.fx.prev.clone().filter(|_| k < 1.0) {
            let a = ds::text().gamma_multiply(1.0 - ease);
            let y = -ease * 10.0;
            kit::text(ui, pos2(tx, cy - 9.0 + y), Align2::LEFT_BOTTOM, &old.title, ds::title_bold(), a, tw);
            kit::text(ui, pos2(tx, cy - 7.0 + y), Align2::LEFT_TOP, &old.artist, ds::small(), ds::text2().gamma_multiply(1.0 - ease), tw);
        }
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("oynatici-yazilar").max_rect(info));
        child.set_opacity(if self.fx.prev.is_some() { ease } else { 1.0 });
        let ui2 = &mut child;
        let title = if t.is_loaded() { t.title.clone() } else { "…".into() };
        // Uzun başlık sürekli döner (ilk parçada da: başlangıç anı yoksa açılıştan itibaren).
        let auto = Some(self.fx.changed_at.max(0.0));
        let tr = kit::marquee(ui2, ui2.make_persistent_id("oynatici-baslik-kayan"), pos2(tx, cy - 9.0 + dy), Align2::LEFT_BOTTOM, &title, ds::title_bold(), ds::text(), tw, auto);
        // Başlık: çalınan bağlama (liste, albüm) götürür.
        let target = now.context.as_ref().and_then(|c| context_route(&c.ctx));
        if let Some(r) = target.clone() {
            let b = kit::click(ui2, tr, "oynatici-baslik", &t!("oynatici.baslik_git", baslik = title));
            if b.hovered() {
                ui2.painter().line_segment([tr.left_bottom() - vec2(0.0, 1.0), pos2(tr.right().min(tx + tw), tr.bottom() - 1.0)], Stroke::new(1.0, ds::text()));
            }
            if b.on_hover_text(t!("oynatici.caldigi_yer")).clicked() {
                self.go(r);
            }
        }
        let (artist_w, open_artist) = button::artist_links(ui2, pos2(tx, cy - 7.0 + dy), Align2::LEFT_TOP, "oynatici", &t, ds::small(), ds::text2(), tw);
        if let Some(key) = open_artist {
            self.go(Route::Artist(key));
        }
        // Nereden çalıyor: kaynak noktası + bağlam adı. Spotify Connect'te: hangi cihazda.
        let remote = self.engine.state.lock().unwrap().connect.remote.as_ref().map(|r| (r.here, r.name.clone(), r.kind));
        match remote {
            Some((false, name, kind)) => {
                // Başka cihazda çalıyor: yeşil cihaz simgesi ve adı (Spotify'daki yeşil şerit gibi).
                icons::paint_at(ui2.painter(), pos2(tx + 5.0, cy + 19.0 + dy), 12.0, kind.icon(), ds::green());
                let w = kit::text(ui2, pos2(tx + 14.0, cy + 19.0 + dy), Align2::LEFT_CENTER, &name, ds::tiny(), ds::green(), tw - 14.0);
                let r = Rect::from_min_size(pos2(tx - 2.0, cy + 11.0 + dy), vec2(w + 16.0, 16.0));
                ui2.interact(r, egui::Id::NULL.with("oynatici-uzak-ipucu"), egui::Sense::hover()).on_hover_text(t!("oynatici.uzakta_ipucu", ad = name));
            }
            Some((true, _, _)) => {
                // Connect'te çalıyor: telefondaki Spotify da görür (yeşil telefon) + bağlam adı.
                let from = now.context.as_ref().map(|c| c.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Spotify Connect".into());
                icons::paint_at(ui2.painter(), pos2(tx + 5.0, cy + 19.0 + dy), 12.0, Icon::Phone, ds::green());
                let w = kit::text(ui2, pos2(tx + 14.0, cy + 19.0 + dy), Align2::LEFT_CENTER, &from, ds::tiny(), ds::text3(), tw - 14.0);
                let r = Rect::from_min_size(pos2(tx - 2.0, cy + 11.0 + dy), vec2(w + 16.0, 16.0));
                ui2.interact(r, egui::Id::NULL.with("oynatici-connect-ipucu"), egui::Sense::hover()).on_hover_text(t!("oynatici.connect_ipucu"));
            }
            None => {
                // Yerel kayıpsız dosya: bağlam yerine altın "KAYIPSIZ · FLAC · 24 bit · 96 kHz".
                let lossless = (t.source == Source::Local).then(|| self.engine.state.lock().unwrap().local_quality.get(&t.id).cloned()).flatten();
                match lossless {
                    Some(q) => {
                        let col = ds::source(Source::Local);
                        let label = if q.lossless { format!("{} · {}", crate::i18n::upper(t!("yerel.kayipsiz")), q.label()) } else { q.label() };
                        icons::paint_at(ui2.painter(), pos2(tx + 5.0, cy + 19.0 + dy), 12.0, Icon::Waveform, col);
                        kit::text(ui2, pos2(tx + 14.0, cy + 19.0 + dy), Align2::LEFT_CENTER, &label, ds::tiny(), col, tw - 14.0);
                    }
                    None => {
                        let from = now.context.as_ref().map(|c| c.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| t.source.label().to_string());
                        ui2.painter().circle_filled(pos2(tx + 3.5, cy + 19.0 + dy), 3.0, ds::source(t.source));
                        kit::text(ui2, pos2(tx + 12.0, cy + 19.0 + dy), Align2::LEFT_CENTER, &from, ds::tiny(), ds::text3(), tw - 12.0);
                    }
                }
            }
        }

        // Kalp ve playlist'e ekle: yazının hemen sağında (Spotify gibi). Eskiden sütunun sağ
        // kenarına sabitti; kısa başlıkta yazıdan çok uzakta kalıyordu. Parça değişince yeni
        // yerine kayarak gider.
        let text_w = tr.width().max(artist_w).min(tw);
        let target = tx + text_w + ds::S4 + 8.0;
        let hx = ui.ctx().animate_value_with_time(egui::Id::NULL.with("oynatici-kalp-x"), target, if ds::reduced(ui.ctx()) { 0.0 } else { 0.25 });
        let heart = Rect::from_center_size(pos2(hx, cy), Vec2::splat(22.0));
        if button::heart(ui, heart, "oynatici", now.liked).clicked() {
            self.toggle_like_ui(&t, now.liked, t_now);
        }
        if roomy {
            let add = Rect::from_center_size(pos2(hx + 34.0, cy), Vec2::splat(28.0));
            let resp = IconButton::new(Icon::ListPlus, t!("ortak.playliste_ekle")).glyph(21.0).id("oynatici-ekle").show(ui, add);
            menu::popup_menu(&resp, egui::RectAlign::TOP_START, |ui| self.add_to_playlist_menu(ui, &t));
        }

        // Sağ tık: parçanın bütün seçenekleri (sanatçıya, albüme git, radyo, bağlantı…).
        let right = ui.input(|i| i.pointer.secondary_clicked()) && ui.rect_contains_pointer(info);
        let popup = egui::Popup::menu(&bg).open_memory(right.then_some(egui::SetOpenCommand::Bool(true))).at_pointer_fixed();
        menu::animated(popup, &bg, |ui| {
            let radio = matches!(now.context.as_ref().map(|c| &c.ctx), Some(crate::model::Context::Radio(..) | crate::model::Context::List(crate::model::ListId::Mix(_))));
            let extras: &[menu::Extra] = if radio { &[menu::Extra::Hide] } else { &[] };
            if self.track_menu_body(ui, &t, extras) == Some(menu::Pick::PlayNow) {
                self.engine.send(Cmd::Seek(0));
            }
        });
    }

    /// "Playlist'e ekle" menüsü (oynatıcıdaki + düğmesi).
    pub(crate) fn add_to_playlist_menu(&mut self, ui: &mut egui::Ui, t: &Track) {
        ui.set_min_width(240.0);
        if menu::item(ui, Icon::Plus, t!("ortak.yeni_playlist_menu")).clicked() {
            self.dialog = Some(Dialog::new_playlist(self.new_local_name(), vec![t.clone()]));
            ui.close();
        }
        let locals = self.locals();
        let editable: Vec<crate::model::PlaylistInfo> = self.playlists().into_iter().filter(|p| p.editable && p.source == Source::Spotify).collect();
        egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
            for p in &locals {
                if menu::item(ui, Icon::Playlist, &p.name).clicked() {
                    self.engine.send(Cmd::AddToLocal(p.id, vec![t.clone()]));
                    ui.close();
                }
            }
            if t.source == Source::Spotify {
                for p in &editable {
                    if menu::item(ui, Icon::SpotifyLogo, &p.name).clicked() {
                        self.engine.send(Cmd::AddToSpotify(p.id.clone(), vec![t.clone()]));
                        ui.close();
                    }
                }
            }
        });
    }

    /// Büyük oynatıcıyı aç (kapak ipucu bir daha gösterilmez).
    pub(crate) fn open_now_playing(&mut self) {
        if self.engine.db.get("ipucu_buyuk_oynatici").ok().flatten().is_none() {
            let _ = self.engine.db.set("ipucu_buyuk_oynatici", "goruldu");
        }
        self.hint_cover = false;
        self.now_tab = 0;
        self.go(Route::NowPlaying);
    }

    /// İlk parçalarda kapağın üstünde küçük bir balon: kapağın büyük oynatıcıyı açtığını söyler.
    /// Kapağa tıklayınca ya da × ile kapanır; bir kez görülünce bir daha çıkmaz.
    fn cover_hint(&mut self, ui: &egui::Ui, cover: Rect, t_now: f64) {
        if !self.hint_cover || self.nav.cur == Route::NowPlaying || self.dialog.is_some() {
            return;
        }
        let since = *self.hint_since.get_or_insert(t_now);
        // Çalmaya başladıktan biraz sonra belirir, ~14 sn görünür, sonra söner ve bir daha
        // çıkmaz. Nabız yalnız ilk saniyelerde (sürekli yeniden çizim olmasın).
        let age = t_now - since - 1.2;
        const SHOW: f64 = 14.0;
        if age >= SHOW {
            self.hint_cover = false;
            let _ = self.engine.db.set("ipucu_buyuk_oynatici", "goruldu");
            return;
        }
        let k = ((age / 0.35) as f32).clamp(0.0, 1.0) * (((SHOW - age) / 0.5) as f32).clamp(0.0, 1.0);
        if age <= 0.0 {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(-age + 0.01));
            return;
        }
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("kapak-ipucu"));
        let painter = ui.ctx().layer_painter(layer);
        let ease = 1.0 - (1.0 - k).powi(3);
        // Kapağın çevresinde üç kez yayılan halka.
        if age < 4.2 && !ds::reduced(ui.ctx()) {
            let pulse = ((age * 1.4) % 1.0) as f32;
            painter.rect_stroke(cover.expand(3.0 + 8.0 * pulse), ds::r_m() + 4.0, Stroke::new(2.0, ds::green().gamma_multiply((1.0 - pulse) * 0.7 * ease)), egui::StrokeKind::Outside);
            crate::ui::ds::tick(ui.ctx());
        } else if k < 1.0 {
            crate::ui::ds::tick(ui.ctx());
        } else {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((SHOW - 0.5 - age).max(0.05)));
        }
        let text = t!("oynatici.kapak_ipucu");
        let g = kit::galley(ui, text, ds::small(), ds::text(), 320.0);
        let bubble = Rect::from_min_size(pos2(cover.left() - 4.0, cover.top() - 14.0 - 36.0 + (1.0 - ease) * 8.0), vec2(g.size().x + 52.0, 36.0));
        painter.add(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha((140.0 * ease) as u8) }.as_shape(bubble, CornerRadius::same(12)));
        painter.rect_filled(bubble, 12.0, ds::green().gamma_multiply(ease));
        let tip = [pos2(cover.left() + 26.0, bubble.bottom()), pos2(cover.left() + 36.0, bubble.bottom()), pos2(cover.left() + 31.0, bubble.bottom() + 6.0)];
        painter.add(egui::Shape::convex_polygon(tip.to_vec(), ds::green().gamma_multiply(ease), Stroke::NONE));
        painter.galley_with_override_text_color(pos2(bubble.left() + 14.0, bubble.center().y - g.size().y / 2.0), g, Color32::BLACK.gamma_multiply(ease));
        let x = Rect::from_center_size(pos2(bubble.right() - 18.0, bubble.center().y), Vec2::splat(20.0));
        icons::paint_at(&painter, x.center(), 14.0, Icon::Close, Color32::BLACK.gamma_multiply(ease));
        let close = ui.interact(x.expand(4.0), egui::Id::NULL.with("kapak-ipucu-kapat"), Sense::click());
        kit::label(&close, egui::Role::Button, t!("oynatici.ipucu_kapat"));
        if close.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.hint_cover = false;
            let _ = self.engine.db.set("ipucu_buyuk_oynatici", "kapatildi");
        }
    }

    // ------------------------------------------------------------------ orta: denetimler

    fn player_center(&mut self, ui: &mut egui::Ui, card: Rect, col: Rect, now: &crate::ui::data::Now, show_modes: bool, t_now: f64) {
        let has = now.track.is_some();
        let c = col.center().x;
        let cy = card.top() + 32.0;
        let nudge = |at: f64, dir: f32| -> f32 {
            let k = ((t_now - at) / 0.28) as f32;
            if (0.0..1.0).contains(&k) {
                crate::ui::ds::tick(ui.ctx());
                dir * 4.0 * (k * std::f32::consts::PI).sin()
            } else {
                0.0
            }
        };
        let prev = Rect::from_center_size(pos2(c - 50.0 + nudge(self.fx.nudge[0], -1.0), cy), Vec2::splat(34.0));
        let next = Rect::from_center_size(pos2(c + 50.0 + nudge(self.fx.nudge[1], 1.0), cy), Vec2::splat(34.0));
        if IconButton::new(Icon::Prev, t!("ortak.onceki")).tip(t!("oynatici.onceki_ipucu")).fg(ds::icon_color()).glyph(20.0).enabled(has).show(ui, prev).clicked() {
            self.fx.nudge[0] = t_now;
            self.engine.send(Cmd::Prev);
        }
        if IconButton::new(Icon::Next, t!("ortak.sonraki")).tip(t!("oynatici.sonraki_ipucu")).fg(ds::icon_color()).glyph(20.0).enabled(has).show(ui, next).clicked() {
            self.fx.nudge[1] = t_now;
            self.engine.send(Cmd::Next);
        }
        if self.play_button(ui, pos2(c, cy), 40.0, "oynatici", now, has) {
            self.fx.pulse = t_now;
            self.engine.send(Cmd::TogglePlay);
        }
        // Basınca beyaz halka yayılıp söner.
        let pk = ((t_now - self.fx.pulse) / 0.45) as f32;
        if (0.0..1.0).contains(&pk) && !ds::reduced(ui.ctx()) {
            ui.painter().circle_stroke(pos2(c, cy), 20.0 + 12.0 * pk, Stroke::new(2.0 * (1.0 - pk), ds::text().gamma_multiply(0.47 * (1.0 - pk))));
            crate::ui::ds::tick(ui.ctx());
        }
        if show_modes {
            let sh = Rect::from_center_size(pos2(c - 96.0, cy), Vec2::splat(30.0));
            let tip = if now.shuffle { t!("oynatici.karistir_kapat_ipucu") } else { t!("oynatici.karistir_ac_ipucu") };
            if mode_button(ui, Icon::Shuffle, t!("oynatici.karistir"), tip, sh, now.shuffle).clicked() {
                self.engine.send(Cmd::ToggleShuffle);
            }
            let rp = Rect::from_center_size(pos2(c + 96.0, cy), Vec2::splat(30.0));
            let (icon, tip) = match now.repeat {
                Repeat::Off => (Icon::Repeat, t!("oynatici.tekrar_kapali")),
                Repeat::All => (Icon::Repeat, t!("oynatici.tekrar_tumu")),
                Repeat::One => (Icon::RepeatOne, t!("oynatici.tekrar_tek")),
            };
            if mode_button(ui, icon, t!("oynatici.tekrarla"), tip, rp, now.repeat != Repeat::Off).clicked() {
                self.engine.send(Cmd::CycleRepeat);
            }
        }
        // İlerleme çubuğu ve iki yanında süreler (sütunun içinde kalır, en fazla 600 px).
        let sy = card.top() + 68.0;
        let bw = (col.width() - 2.0 * (TIME_W + ds::S3)).clamp(80.0, 600.0);
        let bar = Rect::from_center_size(pos2(c, sy), vec2(bw, 4.0));
        self.seek_bar(ui, bar, "oynatici-ilerleme", now, 4.0);
        if has {
            let pos = self.seek_drag.map(|f| (f as f64 * now.dur as f64) as u64).unwrap_or(now.pos).min(now.dur);
            let (a, b) = if now.dur > 0 {
                let rest = now.dur.saturating_sub(pos);
                (crate::model::fmt_duration(pos), if self.fx.remaining { format!("-{}", crate::model::fmt_duration(rest)) } else { crate::model::fmt_duration(now.dur) })
            } else {
                ("-:--".into(), "-:--".into())
            };
            // Süreler arayüzün yazı tipiyle (Inter), küçük ve sakin; çubuğa yaslı.
            kit::text(ui, pos2(bar.left() - ds::S3, sy), Align2::RIGHT_CENTER, &a, ds::time(), ds::text2(), TIME_W);
            let g = kit::galley(ui, &b, ds::time(), ds::text2(), TIME_W);
            let br = Align2::LEFT_CENTER.anchor_size(pos2(bar.right() + ds::S3, sy), g.size());
            let resp = kit::click(ui, br.expand(4.0), "kalan-sure", t!("oynatici.kalan_goster"));
            ui.painter().galley_with_override_text_color(br.min, g, if resp.hovered() { ds::text() } else { ds::text2() });
            if resp.on_hover_text(if self.fx.remaining { t!("oynatici.toplam_goster") } else { t!("oynatici.kalan_goster") }).clicked() {
                self.fx.remaining = !self.fx.remaining;
                let _ = self.engine.db.set("kalan_sure", if self.fx.remaining { "1" } else { "0" });
            }
        }
    }

    /// Beyaz daire oynat/duraklat: basınca içe göçer, simge oynat↔duraklat arasında döner gibi
    /// geçer; yüklenirken çevresinde ince dönen halka. Tıklandıysa true.
    pub(crate) fn play_button(&mut self, ui: &egui::Ui, center: egui::Pos2, d: f32, id: &str, now: &crate::ui::data::Now, enabled: bool) -> bool {
        let rect = Rect::from_center_size(center, Vec2::splat(d));
        let sense = if enabled { Sense::click() } else { Sense::hover() };
        let resp = ui.interact(rect, ui.make_persistent_id(("oynat-dugme", id)), sense);
        let name = if now.playing { t!("ortak.duraklat") } else { t!("ortak.cal") };
        kit::label(&resp, egui::Role::Button, name);
        let hover = ds::anim(ui.ctx(), resp.id.with("h"), enabled && resp.hovered(), ds::FAST);
        let press = ds::anim(ui.ctx(), resp.id.with("p"), resp.is_pointer_button_down_on(), 0.1);
        let scale = 1.0 + 0.035 * hover - 0.06 * press;
        let r = d / 2.0 * scale;
        let fill = if enabled { ds::text() } else { ds::text3() };
        ui.painter().circle_filled(center, r, fill);
        // Simge: üçgen ikiye ayrılıp iki çubuğa akar (iki simgenin solup büyümesi yerine).
        let t = ds::anim(ui.ctx(), resp.id.with("ikon"), now.playing, 0.26);
        kit::morph::play_pause(ui.painter(), center, d * 0.36 * scale, t, ds::bg());
        states::loading_ring(ui, resp.id, center, d / 2.0 + 5.0, ds::text2(), now.buffering);
        // Tıklamada daireden yumuşak bir halka açılıp söner; çalarken güçlü vuruşlarda da su
        // halkası gibi belli belirsiz açılır (düğme müziğin nabzını tutar). Halkalar üst üste
        // biner, yeni vuruş eskisini baştan başlatmaz.
        let t_now = ui.input(|i| i.time);
        if resp.clicked() {
            states::ripple_push(ui.ctx(), resp.id, t_now, 0.8);
        } else if enabled && now.playing && self.mem.effects() && self.audio.is_some() {
            // Geciktirilmiş ölçüm: halka sesle aynı anda açılsın (bkz. `App::tick_heard`).
            let (beats, strength) = (self.heard.beats, self.heard.strength);
            let seen_id = resp.id.with("vurus");
            let seen: Option<u32> = ui.ctx().data(|dd| dd.get_temp(seen_id));
            if seen != Some(beats) {
                ui.ctx().data_mut(|dd| dd.insert_temp(seen_id, beats));
                if seen.is_some() && strength > 0.55 {
                    states::ripple_push(ui.ctx(), resp.id, t_now, (strength - 0.55) / 0.45);
                }
            }
        }
        states::ripples(ui, resp.id, center, r + 1.0, 11.0, kit::with_alpha(fill, 110), 3.0, t_now, 0.7);
        kit::focus_ring(ui, &resp, rect, d / 2.0);
        let tip = if now.playing { t!("oynatici.duraklat_ipucu") } else { t!("oynatici.cal_ipucu") };
        let resp = if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip) } else { resp };
        if resp.clicked() {
            ds::haptic(1);
        }
        resp.clicked()
    }

    // ------------------------------------------------------------------ sağ: yardımcılar, ses

    fn player_right(&mut self, ui: &mut egui::Ui, card: Rect, col: Rect, now: &crate::ui::data::Now) {
        let cy = card.center().y;
        let step = 36.0;
        let min_x = col.left() + ds::S2;
        let mut x = col.right() - ds::S5;
        // Önem sırasıyla (önce sığan yerleşir): kuyruk, sözler, yorumlar, büyük oynatıcı,
        // çıkış aygıtı, mini oynatıcı. Sığmayanlar "⋯" menüsünde.
        let has = now.track.is_some();
        let sc = now.track.as_ref().is_some_and(|t| t.source == Source::SoundCloud);
        let mut items: Vec<Side> = vec![Side::Queue];
        if has {
            items.push(Side::Lyrics);
            if sc {
                items.push(Side::Comments);
            }
            items.push(Side::Expand);
        }
        if self.audio.is_some() {
            items.push(Side::Device);
        }
        if has {
            items.push(Side::Mini);
        }
        // Ses kaydırıcısı yer varsa (simge + kaydırıcı + en az iki düğme sığıyorsa).
        // Ses: ince çubuk ya da (ayarlardan) eski büyük hap.
        let pill = self.volume_pill;
        let slider_w = if pill { 104.0 } else { 96.0 };
        let with_slider = x - slider_w - step - 3.0 * step >= min_x;
        if with_slider {
            let s = Rect::from_min_max(pos2(x - slider_w, cy - if pill { 12.0 } else { 10.0 }), pos2(x, cy + if pill { 12.0 } else { 10.0 }));
            let v = if pill { slider::volume_pill(ui, s, now.volume, now.muted) } else { slider::volume(ui, s, now.volume, now.muted) };
            if let Some(v) = v {
                self.engine.send(Cmd::SetVolume(v));
            }
            x = s.left() - ds::S2;
        }
        let vol = Rect::from_center_size(pos2(x - 15.0, cy), Vec2::splat(30.0));
        let level = if now.muted { 0.0 } else { now.volume };
        let vicon = if level <= 0.0 { Icon::Mute } else if level < 0.5 { Icon::VolumeLow } else { Icon::Volume };
        let vresp = IconButton::new(vicon, if now.muted { t!("oynatici.sesi_ac") } else { t!("oynatici.sessize_al") }).tip(if now.muted { t!("oynatici.sesi_ac_ipucu") } else { t!("oynatici.sessize_al_ipucu") }).glyph(20.0).show(ui, vol);
        // Kaydırıcı sığmadıysa ses düğmesinin üstünde tekerlekle açılıp kısılır.
        if vresp.hovered() && !with_slider {
            let d = ui.input(|i| i.smooth_scroll_delta.y + i.smooth_scroll_delta.x);
            if d.abs() > 0.1 {
                self.engine.send(Cmd::SetVolume((level + d * 0.0015).clamp(0.0, 1.0)));
            }
        }
        if vresp.clicked() {
            self.toggle_mute();
        }
        x = vol.left() - ds::S1;
        let mut overflow = Vec::new();
        for (k, it) in items.iter().enumerate() {
            // Son öğe değilse "⋯" için de yer kalsın.
            let need = if k + 1 < items.len() { step } else { 0.0 };
            if x - step - need < min_x || !overflow.is_empty() {
                overflow.push(*it);
                continue;
            }
            let r = Rect::from_center_size(pos2(x - step / 2.0, cy), Vec2::splat(30.0));
            self.side_button(ui, r, *it);
            x -= step;
        }
        if !overflow.is_empty() {
            let r = Rect::from_center_size(pos2(x - step / 2.0, cy), Vec2::splat(30.0));
            let resp = IconButton::new(Icon::Dots, t!("oynatici.diger")).tip(t!("oynatici.diger")).glyph(20.0).id("oynatici-diger").show(ui, r);
            menu::popup_menu(&resp, egui::RectAlign::TOP_END, |ui| {
                ui.set_min_width(220.0);
                for it in &overflow {
                    let (icon, label) = it.label();
                    if menu::item(ui, icon, label).clicked() {
                        self.side_action(ui.ctx(), *it);
                        ui.close();
                    }
                }
            });
            x -= step;
        }
        // Uyku zamanlayıcısı açıksa kalan süre (yer varsa).
        let sleep = self.engine.state.lock().unwrap().sleep;
        if let Some(s) = sleep {
            let label = match s.remaining() {
                Some(r) => t!("oynatici.uyku_dk", n = r.as_secs().div_ceil(60)),
                None => t!("oynatici.parca_sonu").into(),
            };
            let g = kit::galley(ui, &label, ds::tiny(), ds::text2(), 120.0);
            let r = Align2::RIGHT_CENTER.anchor_size(pos2(x - ds::S1, cy), vec2(g.size().x + 30.0, 24.0));
            if r.left() >= min_x {
                let resp = kit::click(ui, r, "uyku-rozet", t!("oynatici.uyku"));
                ui.painter().rect_filled(r, 12.0, ds::mix(ds::item(), ds::hover(), ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST)));
                icons::paint_at(ui.painter(), pos2(r.left() + 13.0, cy), 13.0, Icon::Moon, ds::green());
                ui.painter().galley_with_override_text_color(pos2(r.left() + 24.0, cy - g.size().y / 2.0), g, ds::text2());
                if resp.on_hover_text(t!("oynatici.uyku_ipucu")).clicked() {
                    self.engine.send(Cmd::SetSleep(None));
                }
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(10));
        }
    }

    /// Sağdaki düğmelerden biri (yerinde).
    fn side_button(&mut self, ui: &mut egui::Ui, r: Rect, it: Side) {
        let (icon, label) = it.label();
        let on = match it {
            Side::Queue => self.nav.cur == Route::Queue,
            Side::Lyrics => self.nav.cur == Route::NowPlaying && self.now_tab == 1,
            Side::Comments => self.nav.cur == Route::NowPlaying && self.now_tab == 2,
            Side::Expand => self.nav.cur == Route::NowPlaying && self.now_tab == 0,
            _ => false,
        };
        let tip = match it {
            Side::Expand => t!("oynatici.buyuk_ipucu"),
            Side::Mini => t!("oynatici.mini_ipucu"),
            Side::Lyrics => t!("oynatici.sozler_ipucu"),
            _ => label,
        };
        // Başka cihazda çalıyorsa çıkış düğmesi o cihazın simgesiyle yeşil.
        let elsewhere = if it == Side::Device { self.engine.state.lock().unwrap().connect.remote.as_ref().filter(|r| !r.here).map(|r| (r.kind.icon(), r.name.clone())) } else { None };
        let (icon, on, tip) = match &elsewhere {
            Some((i, name)) => (*i, true, t!("oynatici.cihazda_caliyor", ad = name)),
            None => (icon, on, tip.to_string()),
        };
        let resp = IconButton::new(icon, label).tip(&tip).active(on).glyph(19.0).show(ui, r);
        if it == Side::Device {
            // Geliştirme: SOUNDIFY_AYGIT_MENU=<sn> menüyü o saniyede bir kez açar (ekran görüntüsü).
            static OPENED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            let open = std::env::var("SOUNDIFY_AYGIT_MENU").ok().and_then(|s| s.parse::<f64>().ok()).is_some_and(|at| ui.input(|i| i.time) >= at)
                && !OPENED.swap(true, std::sync::atomic::Ordering::Relaxed);
            // `Popup::menu` tıklamada açıp kapatır; yalnız geliştirme kancası bunu ezer (eskiden
            // `open_memory(None)` her durumda ezdiği için düğme hiç açılmıyordu).
            let mut popup = egui::Popup::menu(&resp).align(egui::RectAlign::TOP_END).gap(ds::S3);
            if open {
                popup = popup.open_memory(Some(egui::SetOpenCommand::Bool(true)));
            }
            menu::animated(popup, &resp, |ui| self.device_menu(ui));
            return;
        }
        if resp.clicked() {
            if on {
                self.back();
            } else {
                self.side_action(ui.ctx(), it);
            }
        }
    }

    fn side_action(&mut self, ctx: &egui::Context, it: Side) {
        match it {
            Side::Queue => self.go(Route::Queue),
            Side::Lyrics => {
                self.now_tab = 1;
                self.go(Route::NowPlaying);
            }
            Side::Comments => {
                self.now_tab = 2;
                self.go(Route::NowPlaying);
            }
            Side::Expand => self.open_now_playing(),
            Side::Device => self.go(Route::Settings),
            Side::Mini => self.toggle_mini(ctx),
        }
    }

    /// Sessize al / aç (motorda; ses seviyesi korunur). Kaydırıcıyla sıfıra inmişse yarıya açar.
    pub(crate) fn toggle_mute(&mut self) {
        let now = self.now();
        if !now.muted && now.volume <= 0.0 {
            self.engine.send(Cmd::SetVolume(0.5));
        } else {
            self.engine.send(Cmd::SetMute(!now.muted));
        }
    }

    /// Çıkış menüsü: bu bilgisayarın ses aygıtları (hoparlör, kulaklık, Bluetooth, AirPlay) ve
    /// Spotify Connect cihazları (telefon, akıllı hoparlör, TV).
    pub(crate) fn device_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(300.0);
        let connect = self.engine.state.lock().unwrap().connect.clone();
        let elsewhere = connect.remote.as_ref().filter(|r| !r.here).cloned();
        if let Some(audio) = &self.audio {
            let (default, devices) = audio.device_list();
            let (current, preferred) = (audio.device.clone(), audio.preferred.clone());
            menu_heading(ui, t!("oynatici.bu_bilgisayar"), None);
            let mut pick = None;
            // Sistemle aynı: macOS'ta Denetim Merkezi'nden seçilen aygıtı (AirPods, AirPlay
            // hoparlör) kendiliğinden izler.
            let follow_sub = default.as_deref().map(|d| t!("oynatici.su_an", ad = d));
            let follow_icon = default.as_deref().map_or(Icon::Speaker, crate::audio::device_icon);
            if device_row(ui, follow_icon, t!("oynatici.sistemle_ayni"), follow_sub.as_deref(), elsewhere.is_none() && preferred.is_none()) {
                pick = Some(None);
            }
            for d in &devices {
                let sub = (current.is_none() && preferred.as_deref() == Some(d.as_str())).then_some(t!("oynatici.secili_aygit"));
                if device_row(ui, crate::audio::device_icon(d), d, sub, elsewhere.is_none() && preferred.as_deref() == Some(d.as_str())) {
                    pick = Some(Some(d.clone()));
                }
            }
            if let Some(p) = &preferred
                && !devices.contains(p)
                && device_row(ui, crate::audio::device_icon(p), p, Some(t!("oynatici.bagli_degil")), elsewhere.is_none())
            {
                pick = Some(Some(p.clone()));
            }
            if let Some(choice) = pick {
                self.set_output_device(choice);
                // Başka cihazda çalıyorsa çalmayı buraya al.
                if elsewhere.is_some() {
                    self.engine.send(Cmd::ConnectPull);
                }
                ui.close();
            }
        }
        // Spotify Connect: çalmayı telefona ya da hoparlöre aktar.
        if !connect.ready {
            return;
        }
        menu::sep(ui);
        menu_heading(ui, "Spotify Connect", Some(t!("oynatici.connect_alt")));
        if connect.devices.is_empty() {
            let (r, _) = ui.allocate_exact_size(vec2(300.0, 40.0), egui::Sense::hover());
            kit::text(ui, r.left_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER, t!("oynatici.connect_bos"), ds::small(), ds::text2(), 280.0);
            return;
        }
        for d in &connect.devices {
            let active = connect.active.as_deref() == Some(d.id.as_str());
            let playing_there = elsewhere.as_ref().is_some_and(|r| r.device_id == d.id);
            let sub = if playing_there {
                t!("oynatici.tur_caliyor", tur = d.kind.label())
            } else if active {
                t!("oynatici.tur_son", tur = d.kind.label())
            } else {
                d.kind.label().to_string()
            };
            if device_row(ui, d.kind.icon(), &d.name, Some(&sub), playing_there) && !playing_there {
                self.engine.send(Cmd::ConnectTransfer(d.id.clone()));
                ui.close();
            }
        }
    }
}

/// Menü bölüm başlığı (isteğe bağlı açıklamayla).
fn menu_heading(ui: &mut egui::Ui, title: &str, sub: Option<&str>) {
    let h = if sub.is_some() { 46.0 } else { 32.0 };
    let (r, _) = ui.allocate_exact_size(vec2(300.0, h), egui::Sense::hover());
    let y = if sub.is_some() { r.top() + 16.0 } else { r.center().y };
    kit::text(ui, pos2(r.left() + 10.0, y), Align2::LEFT_CENTER, title, ds::title_bold(), ds::text(), 280.0);
    if let Some(s) = sub {
        kit::text(ui, pos2(r.left() + 10.0, y + 18.0), Align2::LEFT_CENTER, s, ds::tiny(), ds::text3(), 280.0);
    }
}

/// Aygıt satırı: simge, ad ve (varsa) alt bilgi; seçiliyse yeşil yazı ve sağda onay.
fn device_row(ui: &mut egui::Ui, icon: Icon, label: &str, sub: Option<&str>, sel: bool) -> bool {
    let h = if sub.is_some() { 48.0 } else { 36.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(300.0), h), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
    if hv > 0.01 {
        ui.painter().rect_filled(r.shrink2(vec2(4.0, 1.0)), ds::r_s(), ds::hover().gamma_multiply(hv));
    }
    let col = if sel { ds::green() } else { ds::text() };
    icons::paint_at(ui.painter(), pos2(r.left() + 22.0, r.center().y), 18.0, icon, if sel { ds::green() } else { ds::text2() });
    let x = r.left() + 42.0;
    match sub {
        Some(s) => {
            kit::text(ui, pos2(x, r.center().y - 9.0), Align2::LEFT_CENTER, label, ds::body(), col, r.width() - 80.0);
            kit::text(ui, pos2(x, r.center().y + 10.0), Align2::LEFT_CENTER, s, ds::small(), ds::text2(), r.width() - 80.0);
        }
        None => {
            kit::text(ui, pos2(x, r.center().y), Align2::LEFT_CENTER, label, ds::body(), col, r.width() - 80.0);
        }
    }
    if sel {
        icons::paint_at(ui.painter(), pos2(r.right() - 22.0, r.center().y), 16.0, Icon::Check, ds::green());
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, sel, label));
    resp.clicked()
}

/// Oynatıcının sağındaki düğmeler (dar pencerede bir kısmı "⋯" menüsüne geçer).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    Queue,
    Lyrics,
    Comments,
    Expand,
    Device,
    Mini,
}

impl Side {
    fn label(self) -> (Icon, &'static str) {
        match self {
            Side::Queue => (Icon::Queue, t!("oynatici.kuyruk")),
            Side::Lyrics => (Icon::Lyrics, t!("oynatici.sozler")),
            Side::Comments => (Icon::Comment, t!("oynatici.yorumlar")),
            Side::Expand => (Icon::Expand, t!("oynatici.buyuk")),
            Side::Device => (Icon::Speaker, t!("oynatici.cikis_aygiti")),
            Side::Mini => (Icon::PictureInPicture, t!("oynatici.mini")),
        }
    }
}

/// Karıştır/tekrar: açılınca simge kısa bir "pop" yapar.
pub(crate) fn mode_button(ui: &egui::Ui, icon: Icon, name: &str, tip: &str, rect: Rect, on: bool) -> egui::Response {
    let t = ds::anim(ui.ctx(), ui.make_persistent_id(("mod-pop", name)), on, ds::MED);
    let pop = if on && t < 1.0 { 1.0 + 0.25 * (t * std::f32::consts::PI).sin() } else { 1.0 };
    IconButton::new(icon, name).tip(tip).active(on).glyph(18.0 * pop).show(ui, rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_never_overlap_and_center_is_centered_when_wide() {
        for w in [520.0, 640.0, 760.0, 900.0, 1100.0, 1500.0, 2200.0] {
            let card = Rect::from_min_size(pos2(100.0, 0.0), vec2(w, 88.0));
            let (l, c, r) = columns(card);
            assert!(l.right() <= c.left() + 0.01 && c.right() <= r.left() + 0.01, "{w}: örtüşme");
            assert!((l.left() - card.left()).abs() < 0.01 && (r.right() - card.right()).abs() < 0.01, "{w}: kartı doldurur");
            if w >= 1100.0 {
                assert!((c.center().x - card.center().x).abs() < 0.5, "{w}: orta grup ortada");
            }
        }
    }
}

#[cfg(test)]
mod tint_tests {
    use super::*;

    #[test]
    fn oklab_round_trips() {
        for c in [NEUTRAL, Color32::from_rgb(200, 30, 90), Color32::from_rgb(10, 180, 240), Color32::WHITE, Color32::BLACK] {
            let back = from_oklab(oklab(c));
            assert!((back.r() as i32 - c.r() as i32).abs() <= 1 && (back.g() as i32 - c.g() as i32).abs() <= 1 && (back.b() as i32 - c.b() as i32).abs() <= 1, "{c:?} → {back:?}");
        }
    }
}
