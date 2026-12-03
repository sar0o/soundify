//! Mini oynatıcı: pencere küçülüp her zaman üstte duran kompakt bir oynatıcıya döner
//! (⌥⌘M, oynatıcıdaki düğme ya da Pencere menüsü). Zeminden sürükleyince pencere taşınır; sağ
//! üstteki düğme (ya da kapağa çift tıklama) eski boyuta döndürür.
//!
//! Pencere büyüdükçe daha çok şey gösterir:
//! - **Küçük** (varsayılan): kapak, kayan başlık, sanatçı, önceki · oynat · sonraki, beğen,
//!   altta ince ilerleme.
//! - **Orta** (yükseklik ≥ 180 ya da genişlik ≥ 520): süreli ilerleme çubuğu, karıştır, tekrar,
//!   ses ve çalan söz satırı (canlı dolar).
//! - **Büyük** (dikey, yükseklik ≥ 300): üstte büyük kapak, altında başlık, tam denetimler,
//!   söz satırı ve sıradaki parça.
//!
//! İki görünüm: **Klasik** (bulanık kapak zemini) ve **Hextech** (League of Legends istemcisinin
//! "Match Found" ekranı ve kasa çerçeveleri; `mini_hex.rs`). Boyut ve görünüm hatırlanır. Mini oynatıcıya geçince büyük
//! pencerenin görselleri birkaç saniye içinde bellekten bırakılır.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Vec2, ViewportCommand, pos2, vec2};

use crate::{
    engine::Cmd,
    icons::Icon,
    model::fmt_duration,
    queue::Repeat,
    ui::{
        App, ds,
        kit::{self, button, button::IconButton, slider},
        pages::lyrics::{current_line, line_sweep},
    },
};

/// Mini oynatıcı durumu.
pub(crate) struct Mini {
    /// Geçmeden önceki pencere boyu (geri dönüşte).
    pub prev: Vec2,
    /// Hextech görünümü.
    pub hex: bool,
    /// Geçiş anı; büyük pencerenin görselleri bir süre sonra bırakılır.
    entered: f64,
    trimmed: bool,
    /// Pencere ekranı kaplıyordu (Windows'ta büyütülmüş pencere boyutlanmaz: önce eski boyuna
    /// döner, mini oynatıcıdan çıkınca yeniden büyütülür).
    was_max: bool,
}

const SIZE: Vec2 = Vec2::new(400.0, 136.0);

/// Pencerenin en büyük boyu. Hextech sabit oranlı bir istemci penceresi gibi davranır: içerik
/// zaten ölçüsüyle sınırlı, pencere de ona göre (dikey düzen dahil) sınırlı kalır.
pub(crate) const MAX_HEX: Vec2 = Vec2::new(700.0, 680.0);
pub(crate) const MAX_CLASSIC: Vec2 = Vec2::new(1200.0, 1200.0);

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tier {
    Small,
    Medium,
    Large,
}

fn tier(r: Rect) -> Tier {
    if r.height() >= 300.0 && r.width() >= 260.0 {
        Tier::Large
    } else if r.height() >= 180.0 || r.width() >= 520.0 {
        Tier::Medium
    } else {
        Tier::Small
    }
}

impl App {
    /// Mini oynatıcıyı aç/kapa.
    pub(crate) fn toggle_mini(&mut self, ctx: &egui::Context) {
        match self.mini.take() {
            Some(m) => {
                // Mini boyutu sonraki sefer için.
                if let Some(r) = ctx.input(|i| i.viewport().inner_rect) {
                    let _ = self.engine.db.set("mini_boyut", &format!("{},{}", r.width().round(), r.height().round()));
                }
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
                ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(Vec2::INFINITY));
                ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(360.0, 560.0)));
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(m.prev));
                if m.was_max {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
                }
            }
            None => {
                let prev = ctx.input(|i| i.viewport().inner_rect).map_or(vec2(1440.0, 940.0), |r| r.size());
                let kv = |k: &str| self.engine.db.get(k).ok().flatten();
                let size = kv("mini_boyut")
                    .and_then(|v| {
                        let (w, h) = v.split_once(',')?;
                        Some(vec2(w.parse().ok()?, h.parse().ok()?))
                    })
                    .filter(|s: &Vec2| s.x >= 300.0 && s.y >= 120.0 && s.x <= 1200.0 && s.y <= 1200.0)
                    .unwrap_or(SIZE);
                let hex = kv("mini_tema").as_deref() == Some("hextech");
                let was_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                self.mini = Some(Mini { prev, hex, entered: ctx.input(|i| i.time), trimmed: false, was_max });
                if was_max {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
                }
                ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(300.0, 120.0)));
                let max = if hex { MAX_HEX } else { MAX_CLASSIC };
                ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(max));
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(size.min(max)));
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
            }
        }
    }

    pub(crate) fn mini_player(&mut self, ui: &mut egui::Ui) {
        // Mini oynatıcı koyu zeminde: açık temada da beyaz yazı.
        let _dark = ds::dark_scope();
        let r = ui.max_rect();
        let now = self.now();
        let t_now = ui.input(|i| i.time);
        let Some(m) = self.mini.as_mut() else { return };
        let hex = m.hex;
        // Büyük pencerenin kapakları (artık görünmüyor) birkaç saniye sonra bırakılır.
        if !m.trimmed && t_now - m.entered > 3.0 {
            m.trimmed = true;
            let ctx = ui.ctx().clone();
            self.trim_memory(&ctx);
        }
        let tier = tier(r);
        let large = tier == Tier::Large;
        // Zemin: sürükleyince pencere taşınır.
        let drag = ui.interact(r, ui.make_persistent_id("mini-zemin"), Sense::click_and_drag());
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        // Söz satırı (küçükte sanatçı satırının yerinde, orta ve büyükte kendi satırında).
        let lyric = self.mini_lyric(&now);
        if hex {
            self.mini_hextech(ui, r, &now, tier, if tier != Tier::Small { lyric } else { None }, t_now);
            return;
        }

        // ---- yerleşim ----
        let pad = if tier == Tier::Small { 16.0 } else { 18.0 };
        let (cover, text_x, text_top, text_w) = if large {
            let side = (r.width() - 2.0 * pad).min(r.height() * 0.46).max(80.0);
            let c = Rect::from_center_size(pos2(r.center().x, r.top() + pad + 10.0 + side / 2.0), Vec2::splat(side));
            (c, r.left() + pad, c.bottom() + 16.0, r.width() - 2.0 * pad)
        } else {
            let h = if tier == Tier::Medium { (r.height() - 2.0 * pad - 54.0).clamp(72.0, 150.0) } else { (r.height() - 2.0 * pad - 6.0).min(104.0) };
            let top = if tier == Tier::Medium { r.top() + pad } else { r.top() + (r.height() - h) / 2.0 - 3.0 };
            let c = Rect::from_min_size(pos2(r.left() + pad, top), Vec2::splat(h));
            let x = c.right() + 14.0;
            (c, x, c.top() + 4.0, r.right() - x - 44.0)
        };

        // ---- zemin ve kapak ----
        ui.painter().rect_filled(r, 0.0, ds::bg());
        if self.backdrop(ui, now.art.as_deref(), r, 0.0, (now.playing && !ds::reduced(ui.ctx())).then_some(t_now)) {
            ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(150));
            ds::tick(ui.ctx());
        }
        // Coşku: kenarlarda kapağın renginde, çok soluk ve yavaş dolaşan ışık; bas ve vuruşla
        // hafifçe kabarır (dikkat çekmez, pencere müzikle nefes alır).
        if self.hype_on && now.playing && !ds::reduced(ui.ctx()) {
            let tint = now.art.as_deref().and_then(crate::ui::images::cover_color).unwrap_or(ds::green());
            let target = (self.heard.bass * 0.7 + self.heard.level * 0.3).clamp(0.0, 1.0);
            let energy = ui.ctx().animate_value_with_time(egui::Id::NULL.with("mini-cosku"), target, 0.25);
            edge_glow(ui.painter(), r, ds::mix(tint, Color32::WHITE, 0.15), energy, t_now as f32);
            ds::tick(ui.ctx());
        }
        kit::shadow(ui, cover, ds::r_m(), 18, [0, 6], Color32::from_black_alpha(140));
        self.image(ui, now.art.as_deref(), cover, ds::r_m(), ds::well());
        let cr = kit::click(ui, cover, "mini-kapak", t!("mini.buyuk_don"));
        if cr.on_hover_text(t!("mini.cift_tikla")).double_clicked() {
            let ctx = ui.ctx().clone();
            self.toggle_mini(&ctx);
            return;
        }

        // ---- başlık ve sanatçı ----
        let align = if large { Align2::CENTER_TOP } else { Align2::LEFT_TOP };
        let anchor = if large { pos2(r.center().x, text_top) } else { pos2(text_x, text_top) };
        match &now.track {
            Some(t) => {
                let title = if t.is_loaded() { t.title.as_str() } else { "…" };
                if large {
                    kit::text(ui, anchor, align, title, ds::title_bold(), ds::text(), text_w);
                    kit::text(ui, anchor + vec2(0.0, 24.0), align, &t.artist, ds::small(), Color32::from_white_alpha(200), text_w);
                } else {
                    kit::marquee(ui, egui::Id::NULL.with("mini-baslik"), anchor, align, title, ds::title_bold(), ds::text(), text_w, Some(self.fx.changed_at.max(0.0)));
                    // Küçükte söz söylenirken sanatçı satırının yerinde çalan satır (yumuşak geçişle);
                    // satır arasında ve sözsüz kısımda sanatçı geri gelir.
                    let sing = ui.ctx().animate_bool_with_time(egui::Id::NULL.with("mini-soz-kucuk"), tier == Tier::Small && lyric.is_some(), 0.3);
                    if sing < 1.0 {
                        let c = Color32::from_white_alpha((200.0 * (1.0 - sing)) as u8);
                        kit::text(ui, anchor + vec2(0.0, 22.0 + 6.0 * sing), align, &t.artist, ds::small(), c, text_w);
                    }
                    if tier == Tier::Small && let Some((idx, line, prog)) = &lyric {
                        let row = Rect::from_min_size(anchor + vec2(0.0, 16.0 + 6.0 * (1.0 - sing)), vec2(text_w, 20.0));
                        let mut sub = ui.new_child(egui::UiBuilder::new().max_rect(row));
                        sub.set_opacity(sing);
                        self.live_lyric(&sub, row, *idx, line, *prog, t_now, crate::fonts::bold(13.5), Color32::WHITE);
                    }
                }
            }
            None => {
                kit::text(ui, anchor, align, t!("oynatici.bos_baslik"), ds::title_bold(), ds::text2(), text_w);
            }
        }

        // ---- denetimler ----
        let has = now.track.is_some();
        let play_at = if large { pos2(r.center().x, text_top + 76.0) } else { pos2(text_x + 60.0, cover.bottom() - 22.0) };
        // Büyükte beş düğme pencereye sığacak aralıkla.
        let gap = if large { ((r.width() - 2.0 * pad - 34.0) / 4.0).min(56.0) } else { 44.0 };
        self.mini_controls(ui, r, play_at, gap, &now, has, tier);

        // ---- söz satırı ----
        if tier != Tier::Small && let Some((idx, line, prog)) = lyric {
            let ly = if large {
                Rect::from_min_max(pos2(r.left() + pad, play_at.y + 34.0), pos2(r.right() - pad, play_at.y + 62.0))
            } else {
                Rect::from_min_max(pos2(text_x, text_top + 42.0), pos2(r.right() - pad, text_top + 66.0))
            };
            // Yalnız denetimlerle ilerleme çubuğu arasında yer varsa.
            if ly.bottom() < r.bottom() - 36.0 && (large || ly.bottom() < play_at.y - 20.0) {
                let font = crate::fonts::bold(if large { 17.0 } else { 15.0 });
                // Büyükte her şey ortalı: satır da.
                let ly = if large {
                    let w = kit::galley(ui, &line, font.clone(), Color32::WHITE, ly.width()).size().x;
                    Rect::from_min_max(pos2(ly.center().x - w / 2.0, ly.top()), pos2(ly.center().x + w / 2.0 + 1.0, ly.bottom()))
                } else {
                    ly
                };
                self.live_lyric(ui, ly, idx, &line, prog, t_now, font, Color32::WHITE);
            }
        }

        // ---- sıradaki (büyük) ----
        if large {
            let next = {
                let st = self.engine.state.lock().unwrap();
                st.queue.upcoming(1).map(|(_, t)| format!("{} · {}", t.title, t.artist)).next()
            };
            let y = r.bottom() - 54.0;
            if let Some(n) = next.filter(|_| y > play_at.y + 70.0) {
                kit::text(ui, pos2(r.center().x, y), Align2::CENTER_TOP, &t!("mini.siradaki", ad = n), ds::small(), Color32::from_white_alpha(150), r.width() - 2.0 * pad);
            }
        }

        // ---- ilerleme ----
        if tier == Tier::Small {
            let bar = Rect::from_min_max(pos2(r.left(), r.bottom() - 4.0), pos2(r.right(), r.bottom()));
            self.seek_bar(ui, bar, "mini-ilerleme", &now, 3.0);
        } else {
            let y = r.bottom() - 22.0;
            let tw = 40.0;
            let bar = Rect::from_min_max(pos2(r.left() + pad + tw, y - 2.0), pos2(r.right() - pad - tw, y + 2.0));
            let fg = Color32::from_white_alpha(190);
            kit::text(ui, pos2(bar.left() - 8.0, y), Align2::RIGHT_CENTER, &fmt_duration(now.pos), ds::small(), fg, tw);
            kit::text(ui, pos2(bar.right() + 8.0, y), Align2::LEFT_CENTER, &fmt_duration(now.dur), ds::small(), fg, tw);
            self.seek_bar(ui, bar, "mini-ilerleme", &now, 4.0);
        }

        // ---- sağ üstte büyük pencere ve görünüm ----
        let fg = ds::text();
        let back = Rect::from_center_size(pos2(r.right() - 22.0, r.top() + 22.0), Vec2::splat(30.0));
        if IconButton::new(Icon::Expand, t!("mini.buyuk_don")).tip(t!("mini.buyuk_ipucu")).fg(fg).glyph(17.0).show(ui, back).clicked() {
            let ctx = ui.ctx().clone();
            self.toggle_mini(&ctx);
            return;
        }
        // Görünüm düğmesi yalnız fare pencerenin üstündeyken (küçük pencerede kalabalık olmasın).
        let theme = back.translate(vec2(0.0, 34.0));
        if (ui.rect_contains_pointer(r) || self.shot_mode)
            && theme.bottom() < r.bottom() - 30.0
            && IconButton::new(Icon::Sparkle, t!("mini.tema")).tip(t!("mini.tema")).fg(fg).glyph(15.0).id("mini-tema").show(ui, theme).clicked()
            && let Some(m) = self.mini.as_mut()
        {
            m.hex = true;
            let _ = self.engine.db.set("mini_tema", "hextech");
            ui.ctx().send_viewport_cmd(ViewportCommand::MaxInnerSize(MAX_HEX));
            if r.width() > MAX_HEX.x || r.height() > MAX_HEX.y {
                ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(r.size().min(MAX_HEX)));
            }
        }
    }

    /// Önceki · oynat · sonraki ve beğen; orta/büyükte karıştır ve tekrar, ortada ses.
    #[allow(clippy::too_many_arguments)]
    fn mini_controls(&mut self, ui: &mut egui::Ui, r: Rect, play_at: Pos2, gap: f32, now: &crate::ui::data::Now, has: bool, tier: Tier) {
        let large = tier == Tier::Large;
        let side = |k: f32| play_at + vec2(gap * k, 0.0);
        let button = |ui: &egui::Ui, at: Pos2, d: f32, id: &str, icon: Icon, name: &str, on: bool| -> bool {
            IconButton::new(icon, name).fg(if on { ds::green() } else { ds::text() }).glyph(d * 0.6).enabled(has).id(id).show(ui, Rect::from_center_size(at, Vec2::splat(d))).clicked()
        };
        if button(ui, side(-1.0), 32.0, "mini-onceki", Icon::Prev, t!("ortak.onceki"), false) {
            self.engine.send(Cmd::Prev);
        }
        if self.play_button(ui, play_at, if large { 44.0 } else { 38.0 }, "mini", now, has) {
            self.engine.send(Cmd::TogglePlay);
        }
        if button(ui, side(1.0), 32.0, "mini-sonraki", Icon::Next, t!("ortak.sonraki"), false) {
            self.engine.send(Cmd::Next);
        }
        if let Some(t) = now.track.clone() {
            // Büyükte denetim sırası simetrik kalsın diye beğen sol üst köşede.
            let at = if large { r.left_top() + vec2(22.0, 22.0) } else { side(1.95) };
            if button::heart(ui, Rect::from_center_size(at, Vec2::splat(22.0)), "mini", now.liked).clicked() {
                let at = ui.input(|i| i.time);
                self.toggle_like_ui(&t, now.liked, at);
            }
        }
        if tier == Tier::Small {
            return;
        }
        let (shuffle_at, repeat_at) = if large { (side(-2.0), side(2.0)) } else { (side(2.9), side(3.75)) };
        if button(ui, shuffle_at, 28.0, "mini-karistir", Icon::Shuffle, t!("oynatici.karistir"), now.shuffle) {
            self.engine.send(Cmd::ToggleShuffle);
        }
        let ricon = if now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
        if button(ui, repeat_at, 28.0, "mini-tekrar", ricon, t!("oynatici.tekrarla"), now.repeat != Repeat::Off) {
            self.engine.send(Cmd::CycleRepeat);
        }
        // Ses: ortada sağ uçta, yer varsa.
        if tier == Tier::Medium {
            let x1 = r.right() - 18.0;
            let x0 = (repeat_at.x + 26.0).max(x1 - 110.0);
            if x1 - x0 >= 60.0 {
                let s = Rect::from_min_max(pos2(x0, play_at.y - 10.0), pos2(x1, play_at.y + 10.0));
                if let Some(v) = slider::volume(ui, s, now.volume, now.muted) {
                    self.engine.send(Cmd::SetVolume(v));
                }
            }
        }
    }

    /// Çalan söz satırı (zamanlı sözler varsa): (satır, metin, dolma oranı). Sözler henüz
    /// yüklenmediyse istenir.
    pub(crate) fn mini_lyric(&mut self, now: &crate::ui::data::Now) -> Option<(usize, String, f32)> {
        let t = now.track.as_ref()?;
        if self.requested_pages.insert(format!("soz:{}", t.id)) {
            self.engine.send(Cmd::LoadLyrics(t.clone()));
        }
        let pos = self.lyric_pos(&t.id, now.pos);
        let st = self.engine.state.lock().unwrap();
        let (id, res) = st.lyrics.as_ref()?;
        if *id != t.id {
            return None;
        }
        let l = res.as_ref().ok()?.as_ref().filter(|l| l.synced)?;
        let i = current_line(l, pos).filter(|i| !l.lines[*i].1.trim().is_empty())?;
        Some((i, l.lines[i].1.clone(), line_sweep(l, i, pos)))
    }
}

/// Coşkunun mini oynatıcıdaki hâli: pencere kenarlarından içe sönen, kapağın renginde çok soluk
/// ışık. Kenar boyunca yavaşça dolaşan iki dalgayla parlaklığı değişir (ışık sızıntısı gibi
/// doğal; düz bir çerçeve gibi görünmez); `energy` (bas ağırlıklı, yumuşatılmış) ile kabarır.
fn edge_glow(p: &egui::Painter, r: Rect, tint: Color32, energy: f32, t: f32) {
    const N: usize = 18;
    let depth = 16.0 + 18.0 * energy;
    let base = 0.10 + 0.22 * energy;
    let wave = |s: f32| {
        let a = (0.55 + 0.45 * (t * 0.45 + s * 6.1).sin()) * (0.6 + 0.4 * (t * 0.27 - s * 9.3 + 1.7).sin());
        (base * a).clamp(0.0, 0.4)
    };
    // Çevre boyunca dört kenar: her biri N parça; dış köşe renkli, iç saydam.
    let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    let inward = [vec2(0.0, 1.0), vec2(-1.0, 0.0), vec2(0.0, -1.0), vec2(1.0, 0.0)];
    let mut m = egui::Mesh::default();
    for side in 0..4 {
        let (a, b) = (corners[side], corners[(side + 1) % 4]);
        let n = inward[side];
        for i in 0..=N {
            let f = i as f32 / N as f32;
            let at = a + (b - a) * f;
            let s = (side as f32 + f) / 4.0;
            // Köşelerde iki kenar üst üste binmesin diye uçlarda incelir.
            let ends = (f * (1.0 - f) * 4.0).sqrt().clamp(0.0, 1.0);
            let col = Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), (wave(s) * 255.0) as u8);
            m.colored_vertex(at, col);
            m.colored_vertex(at + n * depth * (0.4 + 0.6 * ends), Color32::TRANSPARENT);
            if i > 0 {
                let k = (m.vertices.len() - 4) as u32;
                m.add_triangle(k, k + 2, k + 1);
                m.add_triangle(k + 2, k + 3, k + 1);
            }
        }
    }
    p.add(m);
}
