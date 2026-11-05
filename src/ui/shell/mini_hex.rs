//! Mini oynatıcının Hextech görünümü (LoL istemcisi; parçalar `ui/lol.rs`, kurallar
//! `design/lol/STIL.md`).
//!
//! Zemin istemcideki gibi büyük, bulanık bir "splash": çalan parçanın kapağı, üstünde koyu teal
//! örtü. Solda (yatay) ya da üstte (dikey) altın portre çerçevesinde dairesel kapak; altında
//! beğen ve kaynak yuvaları. Başlık Marcellus BÜYÜK HARF; denetimler: daire düğmeler arasında
//! "CONFIRM" biçimli çal düğmesi, kare karolar (karıştır, tekrar), elmas tutamaklı ince çubuklar.
//!
//! Yerleşim boyuta göre sürekli hesaplanır (kademe sıçraması yok): her parça ölçülen boyuyla
//! yerleştirilir, yer kalmayan isteğe bağlı parça (önce söz, sonra süre çubuğu, ses, karolar,
//! etiket) bırakılır. `mini_hextech_layout_never_overlaps` her boyda çakışma olmadığını sınar.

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

/// Portrenin kapak yarıçapına göre dış yarıçapı (altın halka + boşluk + ince halka).
fn outer(cover_r: f32) -> f32 {
    cover_r + (cover_r * 0.07).clamp(3.0, 6.0) + 6.0
}

impl App {
    /// Hextech mini oynatıcı. Pencereye dönüldüyse true.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn mini_hextech(&mut self, ui: &mut egui::Ui, r: Rect, now: &Now, _tier: Tier, lyric: Option<(usize, String, f32)>, t_now: f64) -> bool {
        let has = now.track.is_some();
        let reduced = ds::reduced(ui.ctx());
        // ---- zemin: kapağın bulanık splash'ı ve örtü ----
        ui.painter().rect_filled(r, 0.0, lol::BG0);
        let art = self.backdrop(ui, now.art.as_deref(), r, 0.0, None);
        lol::shade(ui.painter(), r, art);

        let pad = 16.0;
        let knob = (pos2(r.right() - 16.0, r.top() + 16.0), 10.0);
        let vertical = r.height() >= 300.0 && r.height() > r.width() * 1.15;
        let back = if vertical { self.hex_vertical(ui, r, now, pad, lyric, t_now, has, reduced) } else { self.hex_horizontal(ui, r, now, pad, knob, lyric, t_now, has, reduced) };
        if back {
            return true;
        }

        // ---- kasa ve köşe düğmeleri ----
        lol::casing(ui.painter(), r, Some(knob));
        if lol::corner_button(ui, knob.0, knob.1, "mini-buyut", Icon::Expand, t!("mini.buyuk_don")).clicked() {
            let ctx = ui.ctx().clone();
            self.toggle_mini(&ctx);
            return true;
        }
        // Görünüm (Hextech → Klasik): fare pencerenin üstündeyken köşe düğmesinin solunda.
        let theme = knob.0 - vec2(26.0, 0.0);
        if (ui.rect_contains_pointer(r) || self.shot_mode)
            && lol::corner_button(ui, theme, knob.1 - 1.0, "mini-tema", Icon::Sparkle, t!("mini.tema")).clicked()
            && let Some(m) = self.mini.as_mut()
        {
            m.hex = false;
            let _ = self.engine.db.set("mini_tema", "klasik");
        }
        if now.playing && !reduced {
            ds::tick(ui.ctx());
        }
        false
    }

    /// Kapak portresi ve altındaki yuvalar. Pencereye dönüldüyse true.
    fn hex_portrait(&mut self, ui: &mut egui::Ui, now: &Now, c: Pos2, cover_r: f32, t_now: f64, reduced: bool) -> bool {
        let cover = Rect::from_center_size(c, Vec2::splat(cover_r * 2.0));
        self.image(ui, now.art.as_deref(), cover, cover_r, lol::BG2);
        lol::portrait_frame(ui.painter(), c, cover_r, now.frac(), now.playing && !reduced, t_now as f32);
        let cr = kit::click(ui, cover, "mini-kapak", t!("mini.buyuk_don"));
        if cr.on_hover_text(t!("mini.cift_tikla")).double_clicked() {
            let ctx = ui.ctx().clone();
            self.toggle_mini(&ctx);
            return true;
        }
        // Yuvalar: halkanın altında iki yanda (portre çerçevelerindeki gibi).
        let ro = outer(cover_r);
        let sock = (cover_r * 0.17).clamp(9.0, 13.0);
        if let Some(tr) = now.track.clone() {
            let name = if now.liked { t!("ortak.begenilerden_cikar") } else { t!("ortak.begenilere_ekle") };
            let at = lol::arc_point(c, ro - 2.0, PI * 0.72);
            if lol::socket(ui, at, sock, "mini-begen", if now.liked { Icon::HeartFill } else { Icon::Heart }, name, now.liked, true) {
                self.toggle_like_ui(&tr, now.liked, t_now);
            }
            let logo = if tr.source == Source::SoundCloud { Icon::SoundCloudLogo } else { Icon::SpotifyLogo };
            let at = lol::arc_point(c, ro - 2.0, PI * 0.28);
            if lol::socket(ui, at, sock, "mini-kaynak", logo, t!("mini.buyuk_oynatici"), false, true) {
                let ctx = ui.ctx().clone();
                self.toggle_mini(&ctx);
                self.go(Route::NowPlaying);
                return true;
            }
        }
        false
    }

    /// Yatay düzen: solda portre, sağda başlık, sanatçı, (söz), denetimler, (süre çubuğu).
    #[allow(clippy::too_many_arguments)]
    fn hex_horizontal(&mut self, ui: &mut egui::Ui, r: Rect, now: &Now, pad: f32, knob: (Pos2, f32), lyric: Option<(usize, String, f32)>, t_now: f64, has: bool, reduced: bool) -> bool {
        // Portre: yuvaların taşması için altta pay; genişliğin en çok %28'i.
        let sock_room = 10.0;
        let max_outer = ((r.height() - 2.0 * pad - sock_room) / 2.0).min(r.width() * 0.14 + 20.0).min(112.0);
        let mut cover_r = (max_outer - 6.0) / 1.07;
        cover_r = cover_r.clamp(26.0, 100.0);
        let ro = outer(cover_r);
        let c = pos2(r.left() + pad + ro, r.center().y - sock_room / 2.0);
        if self.hex_portrait(ui, now, c, cover_r, t_now, reduced) {
            return true;
        }

        let x0 = c.x + ro + 18.0;
        let x1 = r.right() - pad;
        let col_w = (x1 - x0).max(40.0);
        let title_w = (knob.0.x - knob.1 - 34.0 - x0).max(40.0);
        // Bloklar: başlık 20, sanatçı 15, (söz 22), denetim 32, (süre 16); aralıklar.
        let room = r.height() - 2.0 * pad;
        let base = 20.0 + 4.0 + 15.0 + 12.0 + 32.0;
        let show_prog = base + 12.0 + 16.0 <= room;
        let show_lyric = lyric.is_some() && base + 10.0 + 22.0 + if show_prog { 28.0 } else { 0.0 } <= room;
        let total = base + if show_prog { 28.0 } else { 0.0 } + if show_lyric { 32.0 } else { 0.0 };
        let mut y = (r.center().y - total / 2.0).max(r.top() + pad);

        match &now.track {
            Some(tr) => {
                let title = if tr.is_loaded() { tr.title.as_str() } else { "…" };
                lol::title(ui, pos2(x0, y), Align2::LEFT_TOP, title, 16.0, title_w);
                kit::text(ui, pos2(x0, y + 24.0), Align2::LEFT_TOP, &tr.artist, ds::small(), lol::TEXT, col_w);
            }
            None => {
                lol::title(ui, pos2(x0, y), Align2::LEFT_TOP, t!("oynatici.bos_baslik"), 15.0, title_w);
            }
        }
        y += 20.0 + 4.0 + 15.0;
        if show_lyric && let Some((idx, line, prog)) = &lyric {
            y += 10.0;
            self.live_lyric(ui, Rect::from_min_size(pos2(x0, y), vec2(col_w, 22.0)), *idx, line, *prog, t_now, crate::fonts::bold(14.0), lol::GOLD_TEXT);
            y += 22.0;
        }
        y += 12.0;
        self.hex_controls(ui, now, pos2(x0, y + 16.0), x1, has, false);
        y += 32.0;
        if show_prog {
            y += 12.0;
            self.hex_progress(ui, now, x0, x1, y + 8.0, has);
        }
        false
    }

    /// Dikey düzen ("Match Found" gibi ortalı): portre, başlık, sanatçı, denetimler, söz, ve altta
    /// sıradaki ile süre çubuğu.
    #[allow(clippy::too_many_arguments)]
    fn hex_vertical(&mut self, ui: &mut egui::Ui, r: Rect, now: &Now, pad: f32, lyric: Option<(usize, String, f32)>, t_now: f64, has: bool, reduced: bool) -> bool {
        let cx = r.center().x;
        let w = r.width() - 2.0 * pad;
        let max_outer = (w / 2.0 - 10.0).min(r.height() * 0.24).min(132.0);
        let cover_r = ((max_outer - 6.0) / 1.07).clamp(36.0, 124.0);
        let ro = outer(cover_r);
        let c = pos2(cx, r.top() + pad + 26.0 + ro);
        if self.hex_portrait(ui, now, c, cover_r, t_now, reduced) {
            return true;
        }
        let mut y = c.y + ro + 22.0;
        match &now.track {
            Some(tr) => {
                let title = if tr.is_loaded() { tr.title.as_str() } else { "…" };
                let tr_r = lol::title(ui, pos2(cx, y), Align2::CENTER_TOP, title, 18.0, w);
                y = tr_r.bottom() + 6.0;
                let sub = if tr.album.is_empty() { tr.artist.clone() } else { format!("{}  •  {}", tr.artist, tr.album) };
                kit::text(ui, pos2(cx, y), Align2::CENTER_TOP, &sub, ds::small(), lol::TEXT, w);
                y += 16.0;
            }
            None => {
                let tr_r = lol::title(ui, pos2(cx, y), Align2::CENTER_TOP, t!("oynatici.bos_baslik"), 16.0, w);
                y = tr_r.bottom() + 16.0;
            }
        }
        y += 18.0;
        // Denetimler ortalı: genişlik önce ölçülür.
        let row_w = self.hex_controls_width(ui, now, w, true);
        self.hex_controls(ui, now, pos2(cx - row_w / 2.0, y + 16.0), cx + row_w / 2.0, has, true);
        y += 32.0 + 16.0;
        // Alttan yukarı: süre çubuğu, sıradaki; arada kalan yer söz satırının.
        let prog_y = r.bottom() - pad - 12.0;
        let mut bottom = prog_y - 22.0;
        if prog_y - 20.0 > y {
            self.hex_progress(ui, now, r.left() + pad, r.right() - pad, prog_y, has);
        } else {
            bottom = r.bottom() - pad;
        }
        let next = {
            let st = self.engine.state.lock().unwrap();
            st.queue.upcoming(1).map(|(_, t)| format!("{} · {}", t.title, t.artist)).next()
        };
        if let Some(n) = next
            && bottom - 36.0 > y + 30.0
        {
            kit::text(ui, pos2(cx, bottom), Align2::CENTER_BOTTOM, &n, ds::small(), lol::alpha(lol::TEXT, 0.85), w);
            lol::label(ui, pos2(cx, bottom - 18.0), Align2::CENTER_BOTTOM, t!("mini.siradaki_baslik"), w);
            bottom -= 46.0;
        }
        if let Some((idx, line, prog)) = lyric
            && bottom - y >= 26.0
        {
            let font = crate::fonts::bold(15.0);
            let lw = kit::galley(ui, &line, font.clone(), Color32::WHITE, w).size().x;
            let ly = Rect::from_center_size(pos2(cx, (y + bottom) / 2.0), vec2(lw + 1.0, 22.0));
            self.live_lyric(ui, ly, idx, &line, prog, t_now, font, lol::GOLD_TEXT);
        }
        false
    }

    /// Denetim satırının genişliği (dikeyde ortalamak için); `max_w`'ye sığmayan parçalar düşer.
    fn hex_controls_width(&self, ui: &egui::Ui, now: &Now, max_w: f32, tiles: bool) -> f32 {
        let (circle, gap, tile) = (30.0, 8.0, 26.0);
        let label = if now.playing { t!("ortak.duraklat") } else { t!("ortak.cal") };
        let with_label = lol::confirm_width(ui, 34.0, label);
        let core = |conf: f32| circle + gap + conf + gap + circle;
        let tiles_w = if tiles { 2.0 * (tile + 12.0) } else { 0.0 };
        [(with_label, tiles_w), (with_label, 0.0), (64.0, tiles_w), (64.0, 0.0)].into_iter().map(|(c, t)| core(c) + t).find(|w| *w <= max_w).unwrap_or(core(64.0))
    }

    /// Denetimler: (karo) ‹ ÇAL › (karo) ve yatayda yer varsa ses. `left_center`: satırın sol
    /// ortası; `x1`: sağ sınır. Sığmayan parça çizilmez.
    fn hex_controls(&mut self, ui: &mut egui::Ui, now: &Now, left_center: Pos2, x1: f32, has: bool, centered: bool) {
        let (circle, gap, tile) = (30.0, 8.0, 26.0);
        let cy = left_center.y;
        let label = if now.playing { t!("ortak.duraklat") } else { t!("ortak.cal") };
        let name = label;
        let icon = if now.playing { Icon::Pause } else { Icon::Play };
        let avail = x1 - left_center.x;
        let with_label = lol::confirm_width(ui, 34.0, label);
        let core = |conf: f32| circle + gap + conf + gap + circle;
        let conf_w = if core(with_label) + if centered { 2.0 * (tile + 12.0) } else { 0.0 } <= avail || core(with_label) <= avail { with_label } else { 64.0 };
        let show_label = conf_w > 64.0;
        let tiles = centered && core(conf_w) + 2.0 * (tile + 12.0) <= avail;
        let mut x = left_center.x;
        let ricon = if now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
        if tiles {
            if lol::tile(ui, pos2(x + tile / 2.0, cy), tile, "mini-karistir", Icon::Shuffle, t!("oynatici.karistir"), now.shuffle, has) {
                self.engine.send(Cmd::ToggleShuffle);
            }
            x += tile + 12.0;
        }
        if lol::circle_button(ui, pos2(x + circle / 2.0, cy), circle, "mini-onceki", Icon::Prev, t!("ortak.onceki"), has) {
            self.engine.send(Cmd::Prev);
        }
        x += circle + gap;
        let conf = Rect::from_min_size(pos2(x, cy - 17.0), vec2(conf_w, 34.0));
        if lol::confirm_button(ui, conf, "mini-cal", icon, show_label.then_some(label), name, has) {
            self.engine.send(Cmd::TogglePlay);
        }
        x += conf_w + gap;
        if lol::circle_button(ui, pos2(x + circle / 2.0, cy), circle, "mini-sonraki", Icon::Next, t!("ortak.sonraki"), has) {
            self.engine.send(Cmd::Next);
        }
        x += circle;
        if tiles {
            x += 12.0;
            if lol::tile(ui, pos2(x + tile / 2.0, cy), tile, "mini-tekrar", ricon, t!("oynatici.tekrarla"), now.repeat != Repeat::Off, has) {
                self.engine.send(Cmd::CycleRepeat);
            }
            return;
        }
        if centered {
            return;
        }
        // Yatay: sağa doğru yer kaldıkça karolar, sonra ses.
        x += 16.0;
        if x + 2.0 * tile + 10.0 <= x1 {
            if lol::tile(ui, pos2(x + tile / 2.0, cy), tile, "mini-karistir", Icon::Shuffle, t!("oynatici.karistir"), now.shuffle, has) {
                self.engine.send(Cmd::ToggleShuffle);
            }
            x += tile + 10.0;
            if lol::tile(ui, pos2(x + tile / 2.0, cy), tile, "mini-tekrar", ricon, t!("oynatici.tekrarla"), now.repeat != Repeat::Off, has) {
                self.engine.send(Cmd::CycleRepeat);
            }
            x += tile + 18.0;
            if x1 - x >= 90.0 {
                let w = (x1 - x).min(130.0);
                let icon_at = pos2(x1 - w + 8.0, cy);
                crate::icons::paint_at(ui.painter(), icon_at, 15.0, if now.muted || now.volume <= 0.0 { Icon::Mute } else { Icon::Volume }, lol::GOLD3);
                let bar = Rect::from_min_max(pos2(icon_at.x + 18.0, cy - 2.0), pos2(x1 - 6.0, cy + 2.0));
                let vol = if now.muted { 0.0 } else { now.volume };
                if let Some(v) = lol::progress(ui, bar, "mini-ses", vol) {
                    self.engine.send(Cmd::SetVolume(v));
                }
            }
        }
    }

    /// Süreli ilerleme çubuğu (`cy` ortası).
    fn hex_progress(&mut self, ui: &mut egui::Ui, now: &Now, x0: f32, x1: f32, cy: f32, has: bool) {
        let font = ds::small();
        let tw = kit::galley(ui, &fmt_duration(now.dur.max(now.pos)), font.clone(), lol::GOLD4, 60.0).size().x;
        kit::text(ui, pos2(x0, cy), Align2::LEFT_CENTER, &fmt_duration(now.pos), font.clone(), lol::GOLD4, 60.0);
        kit::text(ui, pos2(x1, cy), Align2::RIGHT_CENTER, &fmt_duration(now.dur), font, lol::GOLD4, 60.0);
        let bar = Rect::from_min_max(pos2(x0 + tw + 14.0, cy - 2.0), pos2(x1 - tw - 14.0, cy + 2.0));
        if bar.width() > 20.0
            && let Some(f) = lol::progress(ui, bar, "mini", now.frac())
            && has
        {
            self.engine.send(Cmd::Seek((f as f64 * now.dur as f64) as u64));
        }
    }
}
