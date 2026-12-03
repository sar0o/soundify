//! Mini oynatıcının Hextech görünümü (LoL istemcisi; parçalar `ui/lol.rs`, kurallar
//! `design/lol/STIL.md`).
//!
//! Zemin istemcideki gibi büyük, bulanık bir "splash": çalan parçanın kapağı, üstünde koyu teal
//! örtü. Solda (yatay) ya da üstte (dikey) "Match Found" halkalı dairesel kapak; altında beğen ve
//! kaynak yuvaları. Başlık Marcellus BÜYÜK HARF; denetimler: daire düğmeler arasında "CONFIRM"
//! biçimli çal düğmesi, kare karolar (karıştır, tekrar), elmas tutamaklı ince çubuklar.
//!
//! **Tek ölçü:** Riot'un istemcisi sabit çözünürlüklerde tasarlanır; burada da her ölçü tek bir
//! tasarım biriminin (`u`) katıdır ve `u` dar bir aralıkta kalır (0,9–1,2). Pencere büyüdükçe
//! öğeler şişmez: içerik sabit oranlı bir alanda ortalanır, fazlası zemindir. Çizgiler fiziksel
//! piksele oturur (`lol::crisp`), arayüz ölçeği ne olursa olsun keskin kalır.
//!
//! Yer kalmayan isteğe bağlı parça (önce söz, sonra süre çubuğu, ayırıcı, ses, karolar) bırakılır.
//! `mini_hextech_layout_never_overlaps` her boyda çakışma olmadığını sınar.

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

/// Tasarım birimi: dar aralıkta, 0,05 adımlı (yazı boyları atlasta sınırlı sayıda kalsın).
fn unit(v: f32) -> f32 {
    (v.clamp(0.9, 1.2) * 20.0).round() / 20.0
}

/// Portrenin dış yarıçapı.
fn outer(cover_r: f32) -> f32 {
    cover_r + lol::portrait_extra(cover_r)
}

/// İçeriğin en geniş/uzun hâli (tasarım biriminde): fazlası zemin.
const MAX_W: f32 = 600.0;
const MAX_H_VERTICAL: f32 = 600.0;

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

        let vertical = r.height() >= 300.0 && r.height() > r.width() * 1.15;
        let u = if vertical { unit((r.width() / 330.0).min(r.height() / 520.0)) } else { unit((r.height() / 150.0).min(r.width() / 400.0)) };
        let knob = (pos2(r.right() - 15.0 * u, r.top() + 15.0 * u), 9.0 * u);
        let back = if vertical {
            let w = r.width().min(MAX_W * 0.6 * u);
            let h = r.height().min(MAX_H_VERTICAL * u);
            let inner = Rect::from_center_size(r.center(), vec2(w, h));
            self.hex_vertical(ui, inner, now, u, lyric, t_now, has, reduced)
        } else {
            let w = r.width().min(MAX_W * u);
            let inner = Rect::from_center_size(r.center(), vec2(w, r.height()));
            self.hex_horizontal(ui, inner, now, u, knob, lyric, t_now, has, reduced)
        };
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
        let theme = knob.0 - vec2(24.0 * u, 0.0);
        if (ui.rect_contains_pointer(r) || self.shot_mode)
            && lol::corner_button(ui, theme, knob.1 - 1.0, "mini-tema", Icon::Sparkle, t!("mini.tema")).clicked()
            && let Some(m) = self.mini.as_mut()
        {
            m.hex = false;
            let _ = self.engine.db.set("mini_tema", "klasik");
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(super::mini::MAX_CLASSIC));
        }
        if now.playing && !reduced {
            ds::tick(ui.ctx());
        }
        false
    }

    /// Kapak portresi ve altındaki yuvalar. Pencereye dönüldüyse true.
    #[allow(clippy::too_many_arguments)]
    fn hex_portrait(&mut self, ui: &mut egui::Ui, now: &Now, c: Pos2, cover_r: f32, u: f32, t_now: f64, reduced: bool) -> bool {
        // Arkada durağan, çok soluk büyü ışığı (istemcide portrelerin arkasındaki gibi).
        lol::glow(ui.painter(), c, outer(cover_r) * 1.9, lol::alpha(lol::TEAL, 0.07));
        let cover = Rect::from_center_size(c, Vec2::splat(cover_r * 2.0));
        self.image(ui, now.art.as_deref(), cover, cover_r, lol::BG2);
        lol::portrait_frame(ui.painter(), c, cover_r, now.frac(), now.playing && !reduced, t_now as f32);
        let cr = kit::click(ui, cover, "mini-kapak", t!("mini.buyuk_don"));
        if cr.on_hover_text(t!("mini.cift_tikla")).double_clicked() {
            let ctx = ui.ctx().clone();
            self.toggle_mini(&ctx);
            return true;
        }
        // Yuvalar: halkanın altında iki yanda (şampiyon portre çerçevelerindeki gibi).
        let ro = outer(cover_r);
        let sock = (cover_r * 0.2).clamp(8.5 * u, 11.5 * u);
        if let Some(tr) = now.track.clone() {
            let name = if now.liked { t!("ortak.begenilerden_cikar") } else { t!("ortak.begenilere_ekle") };
            let at = lol::arc_point(c, ro - 1.0, PI * 0.74);
            if lol::socket(ui, at, sock, "mini-begen", if now.liked { Icon::HeartFill } else { Icon::Heart }, name, now.liked, true) {
                self.toggle_like_ui(&tr, now.liked, t_now);
            }
            let logo = if tr.source == Source::SoundCloud { Icon::SoundCloudLogo } else { Icon::SpotifyLogo };
            let at = lol::arc_point(c, ro - 1.0, PI * 0.26);
            if lol::socket(ui, at, sock, "mini-kaynak", logo, t!("mini.buyuk_oynatici"), false, true) {
                let ctx = ui.ctx().clone();
                self.toggle_mini(&ctx);
                self.go(Route::NowPlaying);
                return true;
            }
        }
        false
    }

    /// Yatay düzen: solda portre, sağda başlık, sanatçı, (söz ya da ayırıcı), denetimler, (süre).
    #[allow(clippy::too_many_arguments)]
    fn hex_horizontal(&mut self, ui: &mut egui::Ui, r: Rect, now: &Now, u: f32, knob: (Pos2, f32), lyric: Option<(usize, String, f32)>, t_now: f64, has: bool, reduced: bool) -> bool {
        let pad = 14.0 * u;
        // Portre: yuvaların taşması için altta pay; yüksekliğe göre, en çok 50u.
        let sock_room = 6.0 * u;
        let avail = (r.height() - 2.0 * pad - sock_room) / 2.0;
        let cover_r = (avail - 9.0 * u).min(r.width() * 0.13).clamp(24.0, 50.0 * u);
        let ro = outer(cover_r);
        let c = pos2(r.left() + pad + ro + 4.0 * u, r.center().y - sock_room / 2.0);
        if self.hex_portrait(ui, now, c, cover_r, u, t_now, reduced) {
            return true;
        }

        let x0 = c.x + ro + 18.0 * u;
        let x1 = r.right() - pad;
        let col_w = (x1 - x0).max(40.0);
        let title_w = (knob.0.x.min(r.right()) - knob.1 - 30.0 * u - x0).clamp(40.0, col_w);
        // Bloklar (u biriminde): başlık 19, aralık 3, sanatçı 15, denetim 28; isteğe bağlı söz 20,
        // ayırıcı 1, süre 12. Aralıklar 9.
        let room = r.height() - 2.0 * pad;
        let (title_h, artist_h, ctrl_h, gap) = (19.0 * u, 15.0 * u, 28.0 * u, 9.0 * u);
        let base = title_h + 3.0 * u + artist_h + gap + ctrl_h;
        let prog_h = gap + 12.0 * u;
        let show_prog = base + prog_h <= room;
        let mid_room = room - base - if show_prog { prog_h } else { 0.0 };
        let show_lyric = lyric.is_some() && mid_room >= 20.0 * u + gap;
        let show_rule = !show_lyric && mid_room >= 2.0 * gap;
        let total = base + if show_prog { prog_h } else { 0.0 } + if show_lyric { 20.0 * u + gap } else if show_rule { gap } else { 0.0 };
        let mut y = (r.center().y - total / 2.0).max(r.top() + pad);

        match &now.track {
            Some(tr) => {
                let title = if tr.is_loaded() { tr.title.as_str() } else { "…" };
                lol::title(ui, pos2(x0, y), Align2::LEFT_TOP, title, 15.0 * u, title_w);
                kit::text(ui, pos2(x0, y + title_h + 3.0 * u), Align2::LEFT_TOP, &tr.artist, crate::fonts::regular(12.0 * u), lol::TEXT, col_w);
            }
            None => {
                lol::title(ui, pos2(x0, y), Align2::LEFT_TOP, t!("oynatici.bos_baslik"), 14.0 * u, title_w);
            }
        }
        y += title_h + 3.0 * u + artist_h;
        if show_lyric && let Some((idx, line, prog)) = &lyric {
            y += gap;
            self.live_lyric(ui, Rect::from_min_size(pos2(x0, y), vec2(col_w, 20.0 * u)), *idx, line, *prog, t_now, crate::fonts::bold(13.5 * u), lol::GOLD_TEXT);
            y += 20.0 * u;
        } else if show_rule {
            lol::rule(ui.painter(), x0, x0 + col_w.min(260.0 * u), y + gap / 2.0 + 1.0, false);
        }
        y += gap;
        self.hex_controls(ui, now, pos2(x0, y + ctrl_h / 2.0), x1, has, false, u);
        y += ctrl_h;
        if show_prog {
            y += gap;
            self.hex_progress(ui, now, x0, x1, y + 6.0 * u, has, u);
        }
        false
    }

    /// Dikey düzen ("Match Found" gibi ortalı): portre, başlık, sanatçı, denetimler, söz, ve altta
    /// sıradaki ile süre çubuğu.
    #[allow(clippy::too_many_arguments)]
    fn hex_vertical(&mut self, ui: &mut egui::Ui, r: Rect, now: &Now, u: f32, lyric: Option<(usize, String, f32)>, t_now: f64, has: bool, reduced: bool) -> bool {
        let pad = 16.0 * u;
        let cx = r.center().x;
        let w = r.width() - 2.0 * pad;
        let max_outer = (w / 2.0 - 12.0 * u).min(r.height() * 0.22).min(118.0 * u);
        let cover_r = (max_outer - 9.0 * u).clamp(34.0, 108.0 * u);
        let ro = outer(cover_r);
        let c = pos2(cx, r.top() + pad + 24.0 * u + ro);
        if self.hex_portrait(ui, now, c, cover_r, u, t_now, reduced) {
            return true;
        }
        let mut y = c.y + ro + 22.0 * u;
        match &now.track {
            Some(tr) => {
                let title = if tr.is_loaded() { tr.title.as_str() } else { "…" };
                let tr_r = lol::title(ui, pos2(cx, y), Align2::CENTER_TOP, title, 17.0 * u, w);
                y = tr_r.bottom() + 5.0 * u;
                let sub = if tr.album.is_empty() { tr.artist.clone() } else { format!("{}  •  {}", tr.artist, tr.album) };
                kit::text(ui, pos2(cx, y), Align2::CENTER_TOP, &sub, crate::fonts::regular(12.0 * u), lol::TEXT, w);
                y += 15.0 * u;
            }
            None => {
                let tr_r = lol::title(ui, pos2(cx, y), Align2::CENTER_TOP, t!("oynatici.bos_baslik"), 15.0 * u, w);
                y = tr_r.bottom() + 15.0 * u;
            }
        }
        y += 10.0 * u;
        lol::rule(ui.painter(), cx - w * 0.36, cx + w * 0.36, y, true);
        y += 12.0 * u;
        // Denetimler ortalı: genişlik önce ölçülür.
        let row_w = self.hex_controls_width(ui, now, w, true, u);
        self.hex_controls(ui, now, pos2(cx - row_w / 2.0, y + 14.0 * u), cx + row_w / 2.0, has, true, u);
        y += 28.0 * u + 14.0 * u;
        // Alttan yukarı: süre çubuğu, sıradaki; arada kalan yer söz satırının.
        let prog_y = r.bottom() - pad - 8.0 * u;
        let mut bottom = prog_y - 20.0 * u;
        if prog_y - 18.0 * u > y {
            self.hex_progress(ui, now, r.left() + pad, r.right() - pad, prog_y, has, u);
        } else {
            bottom = r.bottom() - pad;
        }
        let next = {
            let st = self.engine.state.lock().unwrap();
            st.queue.upcoming(1).map(|(_, t)| format!("{} · {}", t.title, t.artist)).next()
        };
        if let Some(n) = next
            && bottom - 34.0 * u > y + 28.0 * u
        {
            kit::text(ui, pos2(cx, bottom), Align2::CENTER_BOTTOM, &n, crate::fonts::regular(11.5 * u), lol::alpha(lol::TEXT, 0.85), w);
            lol::label(ui, pos2(cx, bottom - 17.0 * u), Align2::CENTER_BOTTOM, t!("mini.siradaki_baslik"), 9.5 * u, w);
            bottom -= 44.0 * u;
        }
        if let Some((idx, line, prog)) = lyric
            && bottom - y >= 24.0 * u
        {
            let font = crate::fonts::bold(14.0 * u);
            let lw = kit::galley(ui, &line, font.clone(), Color32::WHITE, w).size().x;
            let ly = Rect::from_center_size(pos2(cx, (y + bottom) / 2.0), vec2(lw + 1.0, 20.0 * u));
            self.live_lyric(ui, ly, idx, &line, prog, t_now, font, lol::GOLD_TEXT);
        }
        false
    }

    /// Denetim satırının genişliği (dikeyde ortalamak için); `max_w`'ye sığmayan parçalar düşer.
    fn hex_controls_width(&self, ui: &egui::Ui, now: &Now, max_w: f32, tiles: bool, u: f32) -> f32 {
        let (circle, gap, tile, h) = (26.0 * u, 7.0 * u, 22.0 * u, 28.0 * u);
        let label = if now.playing { t!("ortak.duraklat") } else { t!("ortak.cal") };
        let with_label = lol::confirm_width(ui, h, label, 12.0 * u);
        let bare = 56.0 * u;
        let core = |conf: f32| circle + gap + conf + gap + circle;
        let tiles_w = if tiles { 2.0 * (tile + 12.0 * u) } else { 0.0 };
        [(with_label, tiles_w), (with_label, 0.0), (bare, tiles_w), (bare, 0.0)].into_iter().map(|(c, t)| core(c) + t).find(|w| *w <= max_w).unwrap_or(core(bare))
    }

    /// Denetimler: (karo) ‹ ÇAL › (karo) ve yatayda yer varsa ses. `left_center`: satırın sol
    /// ortası; `x1`: sağ sınır. Sığmayan parça çizilmez.
    #[allow(clippy::too_many_arguments)]
    fn hex_controls(&mut self, ui: &mut egui::Ui, now: &Now, left_center: Pos2, x1: f32, has: bool, centered: bool, u: f32) {
        let (circle, gap, tile, h) = (26.0 * u, 7.0 * u, 22.0 * u, 28.0 * u);
        let cy = left_center.y;
        let label = if now.playing { t!("ortak.duraklat") } else { t!("ortak.cal") };
        let icon = if now.playing { Icon::Pause } else { Icon::Play };
        let avail = x1 - left_center.x;
        let with_label = lol::confirm_width(ui, h, label, 12.0 * u);
        let bare = 56.0 * u;
        let core = |conf: f32| circle + gap + conf + gap + circle;
        let tiles_w = 2.0 * (tile + 12.0 * u);
        let conf_w = if core(with_label) <= avail { with_label } else { bare };
        let show_label = conf_w > bare;
        let tiles = centered && core(conf_w) + tiles_w <= avail;
        let mut x = left_center.x;
        let ricon = if now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
        if tiles {
            if lol::tile(ui, pos2(x + tile / 2.0, cy), tile, "mini-karistir", Icon::Shuffle, t!("oynatici.karistir"), now.shuffle, has) {
                self.engine.send(Cmd::ToggleShuffle);
            }
            x += tile + 12.0 * u;
        }
        if lol::circle_button(ui, pos2(x + circle / 2.0, cy), circle, "mini-onceki", Icon::Prev, t!("ortak.onceki"), has) {
            self.engine.send(Cmd::Prev);
        }
        x += circle + gap;
        let conf = Rect::from_min_size(pos2(x, cy - h / 2.0), vec2(conf_w, h));
        if lol::confirm_button(ui, conf, "mini-cal", icon, show_label.then_some(label), label, has, 12.0 * u) {
            self.engine.send(Cmd::TogglePlay);
        }
        x += conf_w + gap;
        if lol::circle_button(ui, pos2(x + circle / 2.0, cy), circle, "mini-sonraki", Icon::Next, t!("ortak.sonraki"), has) {
            self.engine.send(Cmd::Next);
        }
        x += circle;
        if tiles {
            x += 12.0 * u;
            if lol::tile(ui, pos2(x + tile / 2.0, cy), tile, "mini-tekrar", ricon, t!("oynatici.tekrarla"), now.repeat != Repeat::Off, has) {
                self.engine.send(Cmd::CycleRepeat);
            }
            return;
        }
        if centered {
            return;
        }
        // Yatay: sağa doğru yer kaldıkça karolar, sonra ses.
        x += 16.0 * u;
        if x + 2.0 * tile + 10.0 * u <= x1 {
            if lol::tile(ui, pos2(x + tile / 2.0, cy), tile, "mini-karistir", Icon::Shuffle, t!("oynatici.karistir"), now.shuffle, has) {
                self.engine.send(Cmd::ToggleShuffle);
            }
            x += tile + 8.0 * u;
            if lol::tile(ui, pos2(x + tile / 2.0, cy), tile, "mini-tekrar", ricon, t!("oynatici.tekrarla"), now.repeat != Repeat::Off, has) {
                self.engine.send(Cmd::CycleRepeat);
            }
            x += tile + 16.0 * u;
            if x1 - x >= 86.0 * u {
                let w = (x1 - x).min(120.0 * u);
                let icon_at = pos2(x1 - w + 7.0 * u, cy);
                crate::icons::paint_at(ui.painter(), icon_at, 14.0 * u, if now.muted || now.volume <= 0.0 { Icon::Mute } else { Icon::Volume }, lol::GOLD3);
                let bar = Rect::from_min_max(pos2(icon_at.x + 16.0 * u, cy - 2.0), pos2(x1 - 6.0, cy + 2.0));
                let vol = if now.muted { 0.0 } else { now.volume };
                if let Some(v) = lol::progress(ui, bar, "mini-ses", vol) {
                    self.engine.send(Cmd::SetVolume(v));
                }
            }
        }
    }

    /// Süreli ilerleme çubuğu (`cy` ortası).
    #[allow(clippy::too_many_arguments)]
    fn hex_progress(&mut self, ui: &mut egui::Ui, now: &Now, x0: f32, x1: f32, cy: f32, has: bool, u: f32) {
        let font = crate::fonts::regular(11.0 * u);
        let tw = kit::galley(ui, &fmt_duration(now.dur.max(now.pos)), font.clone(), lol::GOLD4, 60.0).size().x;
        kit::text(ui, pos2(x0, cy), Align2::LEFT_CENTER, &fmt_duration(now.pos), font.clone(), lol::GOLD4, 60.0);
        kit::text(ui, pos2(x1, cy), Align2::RIGHT_CENTER, &fmt_duration(now.dur), font, lol::GOLD4, 60.0);
        let bar = Rect::from_min_max(pos2(x0 + tw + 12.0 * u, cy - 2.0), pos2(x1 - tw - 12.0 * u, cy + 2.0));
        if bar.width() > 20.0
            && let Some(f) = lol::progress(ui, bar, "mini", now.frac())
            && has
        {
            self.engine.send(Cmd::Seek((f as f64 * now.dur as f64) as u64));
        }
    }
}
