//! Mini oynatıcının Hextech görünümü (League of Legends istemcisinin "Match Found" ekranı ve
//! kasa çerçeveleri örnek alınarak; parçalar `ui/lol.rs`).
//!
//! - **Küçük / orta** (yatay): solda dairesel kapak ve çevresinde parlayan ilerleme halkası;
//!   halkanın üstünde beğen ve kaynak yuvaları. Sağda başlık (altın, büyük harf), sanatçı,
//!   (orta: canlı söz satırı), denetimler: "DECLINE" levhaları arasında "ACCEPT!" biçimli çal
//!   düğmesi; orta boyutta karıştır/tekrar taşları, ses ve süreli ilerleme çubuğu.
//! - **Büyük** (dikey): "Match Found" düzeni: ortada büyük halka, çal düğmesi halkanın altındaki
//!   açıklığa oturur; altında başlık ve "sanatçı • albüm", taşlar ve levhalar, söz, ilerleme,
//!   sıradaki parça.
//!
//! Her ölçüde yerleşim gerçek yazı ölçüleriyle hesaplanır; sığmayan parça (önce söz, sonra
//! ilerleme satırı, en son ses) bırakılır, hiçbir şey üst üste binmez. Canlılık: halka müziğin
//! gücüyle parlar, kapağın arkasında büyü sisi dolaşır, parça değişince halkadan dalga yayılır.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Vec2, pos2, vec2};
use std::f32::consts::PI;

use super::mini::Tier;
use crate::{
    engine::Cmd,
    icons::Icon,
    model::{Source, fmt_duration},
    queue::Repeat,
    ui::{App, Route, data::Now, ds, kit, lol},
};

impl App {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn mini_hextech(&mut self, ui: &mut egui::Ui, r: Rect, now: &Now, tier: Tier, lyric: Option<(usize, String, f32)>, t_now: f64) -> bool {
        let t = t_now as f32;
        let reduced = ds::reduced(ui.ctx());
        let energy = if now.playing && !reduced { self.energy() } else { 0.0 };
        let has = now.track.is_some();
        let pad = 14.0;
        let knob = (pos2(r.right() - 18.0, r.top() + 18.0), 11.0);
        let large = tier == Tier::Large;

        // ---- halkanın yeri ve boyu ----
        let (c, d) = if large {
            let d = (r.width() - 2.0 * pad - 24.0).min(r.height() * 0.5).min(300.0);
            (pos2(r.center().x, r.top() + pad + 24.0 + d / 2.0), d)
        } else {
            let d = (r.height() - 2.0 * pad).min(if tier == Tier::Medium { 178.0 } else { 130.0 });
            (pos2(r.left() + pad + 4.0 + d / 2.0, r.center().y), d)
        };
        // İlerleme yayının yarıçapı: dış çemberler (r·1.09 + 6.5) d/2'yi aşmasın.
        let ring_r = (d / 2.0 - 6.5) / 1.09;
        let outer_r = ring_r * 1.09 + 3.0;

        // ---- zemin, kapak, halka ----
        lol::backdrop(ui.painter(), r, c, d * 0.75, if reduced { 0.0 } else { t }, energy);
        let cover_r = ring_r * 0.93 - 1.0;
        let cover = Rect::from_center_size(c, Vec2::splat(cover_r * 2.0));
        self.image(ui, now.art.as_deref(), cover, cover_r, lol::BG2);
        // Kapağın kenarına doğru hafif kararma (portre çerçevesi derinliği).
        ui.painter().circle_stroke(c, cover_r - 3.0, egui::Stroke::new(6.0, Color32::from_black_alpha(60)));
        let gap = if large { 0.42 } else { 0.0 };
        lol::ring(ui.painter(), c, ring_r, now.frac(), t, energy, now.playing && !reduced, gap);
        let wave = ((t_now - self.fx.changed_at) / 0.9) as f32;
        if !reduced {
            lol::found_wave(ui.painter(), c, outer_r, wave);
        }
        if now.playing && !reduced || (0.0..1.0).contains(&wave) {
            ds::tick(ui.ctx());
        }
        let cr = kit::click(ui, cover, "mini-kapak", t!("mini.buyuk_don"));
        if cr.on_hover_text(t!("mini.cift_tikla")).double_clicked() {
            let ctx = ui.ctx().clone();
            self.toggle_mini(&ctx);
            return true;
        }

        // ---- halkadaki yuvalar: beğen (sol alt) ve kaynak (sağ alt: büyük oynatıcıyı açar) ----
        let sock = (d * 0.085).clamp(9.0, 14.0);
        if let Some(tr) = now.track.clone() {
            let name = if now.liked { t!("ortak.begenilerden_cikar") } else { t!("ortak.begenilere_ekle") };
            let at = lol::on_ring(c, outer_r, if large { PI * 0.83 } else { PI * 0.75 });
            if lol::socket(ui, at, sock, "mini-begen", if now.liked { Icon::HeartFill } else { Icon::Heart }, name, now.liked, true) {
                self.toggle_like_ui(&tr, now.liked, t_now);
            }
            let logo = if tr.source == Source::SoundCloud { Icon::SoundCloudLogo } else { Icon::SpotifyLogo };
            let at = lol::on_ring(c, outer_r, if large { PI * 0.17 } else { PI * 0.25 });
            if lol::socket(ui, at, sock, "mini-kaynak", logo, t!("mini.buyuk_oynatici"), false, true) {
                let ctx = ui.ctx().clone();
                self.toggle_mini(&ctx);
                self.go(Route::NowPlaying);
                return true;
            }
        }

        if large {
            self.hex_large(ui, r, now, c, outer_r, d, lyric, t_now, has, energy);
        } else {
            self.hex_side(ui, r, now, c, d, knob, tier, lyric, t_now, has, energy);
        }

        // ---- kasa ve köşe düğmeleri ----
        lol::casing(ui.painter(), r, Some(knob));
        if lol::corner_button(ui, knob.0, knob.1, "mini-buyut", Icon::Expand, t!("mini.buyuk_don")).clicked() {
            let ctx = ui.ctx().clone();
            self.toggle_mini(&ctx);
            return true;
        }
        // Görünüm (Klasik ↔ Hextech): fare pencerenin üstündeyken köşe düğmesinin altında.
        let theme = knob.0 + vec2(0.0, 28.0);
        if (ui.rect_contains_pointer(r) || self.shot_mode)
            && theme.y + knob.1 < r.bottom() - 30.0
            && lol::corner_button(ui, theme, knob.1 - 1.0, "mini-tema", Icon::Sparkle, t!("mini.tema")).clicked()
            && let Some(m) = self.mini.as_mut()
        {
            m.hex = false;
            let _ = self.engine.db.set("mini_tema", "klasik");
        }
        false
    }

    /// Küçük ve orta (yatay) düzenin sağ sütunu.
    #[allow(clippy::too_many_arguments)]
    fn hex_side(&mut self, ui: &mut egui::Ui, r: Rect, now: &Now, c: Pos2, d: f32, knob: (Pos2, f32), tier: Tier, lyric: Option<(usize, String, f32)>, t_now: f64, has: bool, energy: f32) {
        let pad = 14.0;
        let x0 = c.x + d / 2.0 + 16.0;
        let x1 = r.right() - pad;
        let col_w = x1 - x0;
        let title_w = (knob.0.x - knob.1 - 10.0) - x0;
        let medium = tier == Tier::Medium;
        // Bloklar ve yükseklikleri; sığmayan isteğe bağlı bloklar bırakılır (önce söz, sonra ilerleme).
        let (title_h, artist_h, ctrl_h, prog_h, lyric_h) = (19.0, 16.0, 32.0, 18.0, 24.0);
        let base = title_h + 4.0 + artist_h + 12.0 + ctrl_h;
        let room = r.height() - 2.0 * pad;
        let show_prog = medium && base + 14.0 + prog_h <= room;
        let show_lyric = medium && lyric.is_some() && base + 10.0 + lyric_h + if show_prog { 14.0 + prog_h } else { 0.0 } <= room;
        let total = base + if show_prog { 14.0 + prog_h } else { 0.0 } + if show_lyric { 10.0 + lyric_h } else { 0.0 };
        let mut y = (r.center().y - total / 2.0).max(r.top() + pad);

        // Başlık ve sanatçı.
        match &now.track {
            Some(tr) => {
                let title = if tr.is_loaded() { tr.title.as_str() } else { "…" };
                lol::title(ui, pos2(x0, y), Align2::LEFT_TOP, title, if medium { 16.0 } else { 15.0 }, title_w);
                kit::text(ui, pos2(x0, y + title_h + 4.0), Align2::LEFT_TOP, &tr.artist, ds::small(), lol::TEXT, col_w);
            }
            None => {
                lol::title(ui, pos2(x0, y), Align2::LEFT_TOP, t!("oynatici.bos_baslik"), 15.0, title_w);
            }
        }
        y += title_h + 4.0 + artist_h;
        if show_lyric && let Some((idx, line, prog)) = &lyric {
            y += 10.0;
            let ly = Rect::from_min_size(pos2(x0, y), vec2(col_w, lyric_h));
            self.live_lyric(ui, ly, *idx, line, *prog, t_now, crate::fonts::bold(14.0), lol::GOLD_TEXT);
            y += lyric_h;
        }
        y += 12.0;

        // Denetimler: ‹ ACCEPT › ve (orta) taşlar, ses.
        let cy = y + ctrl_h / 2.0;
        let plate = vec2(34.0, 26.0);
        let accept = vec2(76.0, ctrl_h);
        let prev = Rect::from_min_size(pos2(x0, cy - plate.y / 2.0), plate);
        let play = Rect::from_min_size(pos2(prev.right() + 6.0, cy - accept.y / 2.0), accept);
        let next = Rect::from_min_size(pos2(play.right() + 6.0, cy - plate.y / 2.0), plate);
        if lol::plate_button(ui, prev, "mini-onceki", Icon::Prev, t!("ortak.onceki"), has) {
            self.engine.send(Cmd::Prev);
        }
        let (icon, name) = if now.playing { (Icon::Pause, t!("ortak.duraklat")) } else { (Icon::Play, t!("ortak.cal")) };
        if lol::accept_button(ui, play, "mini-cal", icon, None, name, has, energy) {
            self.engine.send(Cmd::TogglePlay);
        }
        if lol::plate_button(ui, next, "mini-sonraki", Icon::Next, t!("ortak.sonraki"), has) {
            self.engine.send(Cmd::Next);
        }
        let mut x = next.right() + 20.0;
        if medium && x + 54.0 <= x1 {
            if lol::gem(ui, pos2(x, cy), 12.0, "mini-karistir", Icon::Shuffle, t!("oynatici.karistir"), now.shuffle, has) {
                self.engine.send(Cmd::ToggleShuffle);
            }
            let ricon = if now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
            if lol::gem(ui, pos2(x + 32.0, cy), 12.0, "mini-tekrar", ricon, t!("oynatici.tekrarla"), now.repeat != Repeat::Off, has) {
                self.engine.send(Cmd::CycleRepeat);
            }
            x += 32.0 + 26.0;
            // Ses: kalan yer yeterse, sağa yaslı.
            if x1 - x >= 84.0 {
                let w = (x1 - x).min(130.0);
                let icon_at = pos2(x1 - w + 8.0, cy);
                crate::icons::paint_at(ui.painter(), icon_at, 15.0, if now.muted || now.volume <= 0.0 { Icon::Mute } else { Icon::Volume }, lol::GOLD3);
                let bar = Rect::from_min_max(pos2(icon_at.x + 18.0, cy - 1.5), pos2(x1 - 4.0, cy + 1.5));
                let vol = if now.muted { 0.0 } else { now.volume };
                if let Some(v) = lol::progress(ui, bar, "mini-ses", vol) {
                    self.engine.send(Cmd::SetVolume(v));
                }
            }
        }
        y += ctrl_h;

        // Süreli ilerleme çubuğu.
        if show_prog {
            y += 14.0;
            let cy = y + prog_h / 2.0;
            let font = ds::small();
            let pos_w = kit::galley(ui, &fmt_duration(now.dur.max(now.pos)), font.clone(), lol::GOLD4, 60.0).size().x;
            let bar = Rect::from_min_max(pos2(x0 + pos_w + 14.0, cy - 1.5), pos2(x1 - pos_w - 14.0, cy + 1.5));
            kit::text(ui, pos2(x0, cy), Align2::LEFT_CENTER, &fmt_duration(now.pos), font.clone(), lol::GOLD4, 60.0);
            kit::text(ui, pos2(x1, cy), Align2::RIGHT_CENTER, &fmt_duration(now.dur), font, lol::GOLD4, 60.0);
            if let Some(f) = lol::progress(ui, bar, "mini", now.frac())
                && has
            {
                self.engine.send(Cmd::Seek((f as f64 * now.dur as f64) as u64));
            }
        }
    }

    /// Büyük (dikey) "Match Found" düzeni: halkanın altında çal düğmesi, başlık, taşlar, söz,
    /// ilerleme ve sıradaki.
    #[allow(clippy::too_many_arguments)]
    fn hex_large(&mut self, ui: &mut egui::Ui, r: Rect, now: &Now, c: Pos2, outer_r: f32, d: f32, lyric: Option<(usize, String, f32)>, t_now: f64, has: bool, energy: f32) {
        let pad = 14.0;
        let cx = r.center().x;
        let w = r.width() - 2.0 * pad;
        // Çal: halkanın altındaki açıklığa oturur.
        let aw = (d * 0.46).clamp(104.0, 156.0);
        let play = Rect::from_center_size(pos2(cx, c.y + outer_r + 2.0), vec2(aw, 36.0));
        let (icon, name, label) = if now.playing { (Icon::Pause, t!("ortak.duraklat"), t!("ortak.duraklat")) } else { (Icon::Play, t!("ortak.cal"), t!("ortak.cal")) };
        if lol::accept_button(ui, play, "mini-cal", icon, (aw >= 130.0).then_some(label), name, has, energy) {
            self.engine.send(Cmd::TogglePlay);
        }
        let mut y = play.bottom() + 16.0;
        match &now.track {
            Some(tr) => {
                let title = if tr.is_loaded() { tr.title.as_str() } else { "…" };
                let tr_rect = lol::title(ui, pos2(cx, y), Align2::CENTER_TOP, title, 18.0, w);
                y = tr_rect.bottom() + 6.0;
                // "Sanatçı • Albüm" (referanstaki "Summoner's Rift • Co-op vs. AI").
                let sub = if tr.album.is_empty() { tr.artist.clone() } else { format!("{}  •  {}", tr.artist, tr.album) };
                kit::text(ui, pos2(cx, y), Align2::CENTER_TOP, &sub, ds::small(), lol::TEXT, w);
                y += 18.0;
            }
            None => {
                let tr_rect = lol::title(ui, pos2(cx, y), Align2::CENTER_TOP, t!("oynatici.bos_baslik"), 16.0, w);
                y = tr_rect.bottom() + 24.0;
            }
        }
        // Taşlar ve levhalar: ◇ ‹ › ◇ ortalı, aralık pencereye göre.
        y += 18.0;
        let cy = y + 13.0;
        let step = ((w - 40.0) / 4.0).clamp(36.0, 54.0);
        let plate = vec2(40.0, 26.0);
        if lol::gem(ui, pos2(cx - step * 1.6, cy), 12.0, "mini-karistir", Icon::Shuffle, t!("oynatici.karistir"), now.shuffle, has) {
            self.engine.send(Cmd::ToggleShuffle);
        }
        if lol::plate_button(ui, Rect::from_center_size(pos2(cx - step * 0.55, cy), plate), "mini-onceki", Icon::Prev, t!("ortak.onceki"), has) {
            self.engine.send(Cmd::Prev);
        }
        if lol::plate_button(ui, Rect::from_center_size(pos2(cx + step * 0.55, cy), plate), "mini-sonraki", Icon::Next, t!("ortak.sonraki"), has) {
            self.engine.send(Cmd::Next);
        }
        let ricon = if now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
        if lol::gem(ui, pos2(cx + step * 1.6, cy), 12.0, "mini-tekrar", ricon, t!("oynatici.tekrarla"), now.repeat != Repeat::Off, has) {
            self.engine.send(Cmd::CycleRepeat);
        }
        y = cy + 13.0 + 16.0;
        // Alttan yukarı: ilerleme, sıradaki; arada kalan yer söz satırının.
        let prog_y = r.bottom() - pad - 14.0;
        let font = ds::small();
        let tw = kit::galley(ui, &fmt_duration(now.dur.max(now.pos)), font.clone(), lol::GOLD4, 60.0).size().x;
        let bar = Rect::from_min_max(pos2(r.left() + pad + tw + 14.0, prog_y - 1.5), pos2(r.right() - pad - tw - 14.0, prog_y + 1.5));
        kit::text(ui, pos2(r.left() + pad, prog_y), Align2::LEFT_CENTER, &fmt_duration(now.pos), font.clone(), lol::GOLD4, 60.0);
        kit::text(ui, pos2(r.right() - pad, prog_y), Align2::RIGHT_CENTER, &fmt_duration(now.dur), font.clone(), lol::GOLD4, 60.0);
        if let Some(f) = lol::progress(ui, bar, "mini", now.frac())
            && has
        {
            self.engine.send(Cmd::Seek((f as f64 * now.dur as f64) as u64));
        }
        let mut bottom = prog_y - 18.0;
        let next = {
            let st = self.engine.state.lock().unwrap();
            st.queue.upcoming(1).map(|(_, t)| format!("{} · {}", t.title, t.artist)).next()
        };
        if let Some(n) = next
            && bottom - 16.0 > y + 30.0
        {
            kit::text(ui, pos2(cx, bottom), Align2::CENTER_BOTTOM, &t!("mini.siradaki", ad = n), font, lol::alpha(lol::TEXT, 0.8), w);
            bottom -= 26.0;
        }
        if let Some((idx, line, prog)) = lyric
            && bottom - y >= 24.0
        {
            let font = crate::fonts::bold(16.0);
            let lw = kit::galley(ui, &line, font.clone(), Color32::WHITE, w).size().x;
            let ly = Rect::from_center_size(pos2(cx, (y + bottom) / 2.0), vec2(lw + 1.0, 24.0));
            self.live_lyric(ui, ly, idx, &line, prog, t_now, font, lol::GOLD_TEXT);
        }
    }
}
