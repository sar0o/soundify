//! Sürprizler: Konami kodu (↑↑↓↓←→←→BA) ile açılan "Notaları yakala" oyunu ve bazı
//! sanatçılara özel küçük dokunuşlar (büyük oynatıcıda süzülen simgeler, renkli ışık, kısa söz).
//!
//! Oyun: çalan parçanın temposunda yukarıdan notalar düşer; fareyle kaydırılan kapakla yakalanır.
//! Altın notalar iki puan, kırmızı kafatası can götürür. Rekor kv `oyun_rekor`'da.

use eframe::egui::{self, Align2, Color32, Key, Pos2, Rect, Vec2, pos2, vec2};

use crate::ui::ds;

/// Konami kodu izleyici: her karede basılan tuşlar verilir, dizi tamamlanınca true.
#[derive(Default)]
pub(crate) struct Konami {
    at: usize,
}

const KONAMI: [Key; 10] = [Key::ArrowUp, Key::ArrowUp, Key::ArrowDown, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight, Key::ArrowLeft, Key::ArrowRight, Key::B, Key::A];

impl Konami {
    pub(crate) fn feed(&mut self, key: Key) -> bool {
        if key == KONAMI[self.at] {
            self.at += 1;
            if self.at == KONAMI.len() {
                self.at = 0;
                return true;
            }
        } else {
            self.at = usize::from(key == KONAMI[0]);
        }
        false
    }
}

/// Sanatçıya özel dokunuş.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Special {
    /// Süzülen simge (Noto Emoji ile çizilir).
    pub glyph: &'static str,
    pub color: Color32,
    /// Bağlam satırının yanında kısa söz (çevrilmez: sanatçının kendi ifadesi).
    pub tag: &'static str,
}

/// Bilinen sanatçılar (ad küçük harfle, boşluksuz karşılaştırılır).
pub(crate) fn special_for(artist: &str) -> Option<Special> {
    let n: String = artist.split(", ").next().unwrap_or(artist).chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    let s = |glyph, rgb: [u8; 3], tag| Some(Special { glyph, color: Color32::from_rgb(rgb[0], rgb[1], rgb[2]), tag });
    match n.as_str() {
        "youngthug" | "thugger" => s("🐍", [111, 220, 60], "SLIME SEASON"),
        "travisscott" => s("🔥", [255, 140, 40], "IT'S LIT"),
        "playboicarti" => s("🦇", [200, 20, 50], "SLATT"),
        "drake" => s("🦉", [214, 170, 80], "OVO"),
        "kanyewest" | "ye" => s("🐻", [190, 150, 110], "YEEZY"),
        "future" => s("💧", [150, 90, 230], "FREEBANDZ"),
        "youngboyneverbrokeagain" | "nbayoungboy" => s("🖤", [90, 200, 120], "NEVER BROKE AGAIN"),
        "lildurk" => s("👑", [230, 190, 60], "SMURK"),
        "theweeknd" => s("🌙", [230, 40, 60], "XO"),
        "21savage" => s("🔪", [180, 180, 190], "SAVAGE MODE"),
        "metroboomin" => s("🎛", [120, 160, 255], "METRO BOOMIN WANT SOME MORE"),
        "kendricklamar" => s("👑", [210, 60, 50], "PGLANG"),
        "ezhel" => s("🌿", [120, 210, 120], "ÇEKMECE"),
        "sezenaksu" => s("🐦", [240, 200, 160], "MİNİK SERÇE"),
        "daftpunk" => s("🤖", [255, 210, 80], "AROUND THE WORLD"),
        "lanadelrey" => s("🌹", [230, 120, 140], "SUMMERTIME SADNESS"),
        "taylorswift" => s("✨", [230, 180, 220], "SWIFTIE"),
        _ => None,
    }
}

/// Büyük oynatıcıda süzülen simgeler: zamanla yukarı süzülür, yanlara salınır, söner.
pub(crate) fn float_glyphs(p: &egui::Painter, area: Rect, sp: Special, t: f64, energy: f32) {
    let font = egui::FontId::new(26.0, egui::FontFamily::Proportional);
    for i in 0..9u32 {
        let seed = i as f64 * 1.618;
        let period = 11.0 + (i % 4) as f64 * 2.3;
        let ph = ((t + seed * 7.0) / period).fract() as f32;
        let x = area.left() + area.width() * (((seed * 0.371).fract() as f32) * 0.9 + 0.05) + (ph * 6.0 + i as f32).sin() * 18.0;
        let y = area.bottom() - ph * (area.height() + 60.0);
        let fade = (ph * 4.0).min(1.0) * ((1.0 - ph) * 3.0).min(1.0);
        let a = (0.22 + 0.25 * energy) * fade;
        p.text(pos2(x, y), Align2::CENTER_CENTER, sp.glyph, font.clone(), Color32::from_white_alpha((a * 255.0) as u8));
    }
}

// ------------------------------------------------------------------ oyun

#[derive(Clone, Copy)]
enum Drop {
    Note,
    Gold,
    Skull,
}

struct Falling {
    x: f32,
    y: f32,
    speed: f32,
    kind: Drop,
}

/// "Notaları yakala".
pub(crate) struct Game {
    paddle: f32,
    items: Vec<Falling>,
    score: u32,
    lives: u32,
    best: u32,
    next_at: f64,
    started: f64,
    over_at: Option<f64>,
    /// Yakalama parıltıları: (yer, an, renk).
    pops: Vec<(Pos2, f64, Color32)>,
    rng: u64,
}

impl Game {
    pub(crate) fn new(best: u32, now: f64) -> Self {
        Self { paddle: 0.5, items: Vec::new(), score: 0, lives: 3, best, next_at: now + 0.8, started: now, over_at: None, pops: Vec::new(), rng: (now * 1e6) as u64 | 1 }
    }

    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng % 10_000) as f32 / 10_000.0
    }

    pub(crate) fn best(&self) -> u32 {
        self.best.max(self.score)
    }

    /// Bir kare: çizer ve ilerletir. `beat`: saniyedeki vuruş (tempo), `energy` 0..1 (müziğin
    /// o anki gücü: notalar hızlanır). Oyundan çıkılacaksa false.
    pub(crate) fn frame(&mut self, ui: &egui::Ui, area: Rect, beat: f32, energy: f32, cover: Option<egui::TextureId>) -> bool {
        let now = ui.input(|i| i.time);
        let dt = ui.input(|i| i.stable_dt).min(1.0 / 20.0);
        let p = ui.painter();
        p.rect_filled(area, 0.0, Color32::from_black_alpha(215));
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            return false;
        }
        // Kürek fareyle (ya da ok tuşlarıyla).
        if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
            self.paddle = ((pos.x - area.left()) / area.width()).clamp(0.05, 0.95);
        }
        let (l, r) = ui.input(|i| (i.key_down(Key::ArrowLeft), i.key_down(Key::ArrowRight)));
        self.paddle = (self.paddle + (r as i32 - l as i32) as f32 * dt * 1.2).clamp(0.05, 0.95);
        let pw = (area.width() * 0.14).clamp(90.0, 180.0);
        let pr = Rect::from_center_size(pos2(area.left() + area.width() * self.paddle, area.bottom() - 60.0), vec2(pw, 16.0));
        let playing = self.over_at.is_none();
        if playing {
            // Tempoya göre düşür; enerji ve süre arttıkça hızlanır.
            if now >= self.next_at {
                let roll = self.rand();
                let kind = if roll < 0.12 { Drop::Gold } else if roll < 0.24 + 0.1 * energy { Drop::Skull } else { Drop::Note };
                let x = 0.06 + 0.88 * self.rand();
                let speed = (220.0 + 160.0 * energy + ((now - self.started) as f32 * 4.0).min(260.0)) * (0.85 + 0.3 * self.rand());
                self.items.push(Falling { x, y: area.top() - 20.0, speed, kind });
                self.next_at = now + (1.0 / beat.max(0.8)) as f64 * if energy > 0.6 { 0.5 } else { 1.0 };
            }
            let mut caught = Vec::new();
            for it in &mut self.items {
                it.y += it.speed * dt;
            }
            let mut lost = 0;
            self.items.retain(|it| {
                let pos = pos2(area.left() + area.width() * it.x, it.y);
                if pr.expand2(vec2(10.0, 6.0)).contains(pos) {
                    caught.push((pos, it.kind));
                    false
                } else if it.y > area.bottom() + 20.0 {
                    if matches!(it.kind, Drop::Note | Drop::Gold) {
                        lost += 1;
                    }
                    false
                } else {
                    true
                }
            });
            for (pos, kind) in caught {
                match kind {
                    Drop::Note => self.score += 1,
                    Drop::Gold => self.score += 2,
                    Drop::Skull => self.lives = self.lives.saturating_sub(1),
                }
                let c = match kind {
                    Drop::Skull => ds::danger(),
                    Drop::Gold => Color32::from_rgb(240, 200, 80),
                    Drop::Note => ds::green(),
                };
                self.pops.push((pos, now, c));
            }
            // Kaçan notalar can götürmez ama seri bozulur; kafatası götürür.
            let _ = lost;
            if self.lives == 0 {
                self.over_at = Some(now);
            }
        }
        // Düşenler.
        let note_font = egui::FontId::new(30.0, egui::FontFamily::Proportional);
        for it in &self.items {
            let pos = pos2(area.left() + area.width() * it.x, it.y);
            let (g, c) = match it.kind {
                Drop::Note => ("♪", ds::green()),
                Drop::Gold => ("★", Color32::from_rgb(240, 200, 80)),
                Drop::Skull => ("☠", ds::danger()),
            };
            p.circle_filled(pos, 20.0, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 40));
            p.text(pos, Align2::CENTER_CENTER, g, note_font.clone(), c);
        }
        // Parıltılar.
        self.pops.retain(|(_, at, _)| now - at < 0.5);
        for (pos, at, c) in &self.pops {
            let k = ((now - at) / 0.5) as f32;
            p.circle_stroke(*pos, 10.0 + 40.0 * k, egui::Stroke::new(3.0 * (1.0 - k), Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (255.0 * (1.0 - k)) as u8)));
        }
        // Kürek: çalan kapak (yoksa yeşil).
        match cover {
            Some(tex) => {
                egui::Image::new((tex, Vec2::splat(64.0))).uv(Rect::from_min_max(pos2(0.0, 0.4), pos2(1.0, 0.6))).corner_radius(8.0).paint_at(ui, pr);
            }
            None => {
                p.rect_filled(pr, 8.0, ds::green());
            }
        }
        p.rect_stroke(pr, 8.0, egui::Stroke::new(1.5, Color32::from_white_alpha(120)), egui::StrokeKind::Outside);
        // Skor.
        let hud = crate::fonts::bold(22.0);
        p.text(area.left_top() + vec2(28.0, 28.0), Align2::LEFT_TOP, t!("oyun.skor", n = self.score), hud.clone(), Color32::WHITE);
        p.text(area.left_top() + vec2(28.0, 58.0), Align2::LEFT_TOP, "❤".repeat(self.lives as usize), egui::FontId::proportional(20.0), ds::danger());
        p.text(area.right_top() + vec2(-28.0, 28.0), Align2::RIGHT_TOP, t!("oyun.rekor", n = self.best()), egui::FontId::proportional(16.0), Color32::from_white_alpha(200));
        p.text(area.center_bottom() - vec2(0.0, 22.0), Align2::CENTER_CENTER, t!("oyun.ipucu"), egui::FontId::proportional(14.0), Color32::from_white_alpha(150));
        if let Some(at) = self.over_at {
            let k = ((now - at) / 0.4).clamp(0.0, 1.0) as f32;
            p.text(area.center() - vec2(0.0, 24.0), Align2::CENTER_CENTER, t!("oyun.bitti"), crate::fonts::bold(44.0 + 6.0 * (1.0 - k)), Color32::WHITE);
            p.text(area.center() + vec2(0.0, 24.0), Align2::CENTER_CENTER, t!("oyun.yeniden"), egui::FontId::proportional(16.0), Color32::from_white_alpha(200));
            if ui.input(|i| i.key_pressed(Key::Space) || i.pointer.primary_clicked()) && now - at > 0.6 {
                *self = Game::new(self.best(), now);
            }
        }
        ui.ctx().request_repaint();
        true
    }
}

impl crate::ui::App {
    /// Gizli oyun pencerenin üstünde: çalan parçanın gücüyle notalar hızlanır, kürek çalan kapak.
    pub(crate) fn game_overlay(&mut self, ctx: &egui::Context) {
        let energy = self.energy();
        let tex = self.now().art.as_deref().and_then(|u| match ctx.try_load_texture(&crate::ui::data::art(u, 128.0), egui::TextureOptions::LINEAR, egui::SizeHint::default()) {
            Ok(egui::load::TexturePoll::Ready { texture }) => Some(texture.id),
            _ => None,
        });
        let screen = ctx.content_rect();
        let Some(game) = self.game.as_mut() else { return };
        let mut alive = true;
        egui::Area::new(egui::Id::NULL.with("gizli-oyun")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            ui.set_min_size(screen.size());
            // Alttaki sayfa tıklanmasın.
            let _ = ui.interact(screen, egui::Id::NULL.with("gizli-oyun-perde"), egui::Sense::click_and_drag());
            alive = game.frame(ui, screen, 1.6 + energy * 1.4, energy, tex);
        });
        if !alive {
            let best = game.best();
            let _ = self.engine.db.set("oyun_rekor", &best.to_string());
            self.game = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn konami_sequence_unlocks_once() {
        let mut k = Konami::default();
        let seq = [Key::ArrowUp, Key::ArrowUp, Key::ArrowDown, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight, Key::ArrowLeft, Key::ArrowRight, Key::B];
        for key in seq {
            assert!(!k.feed(key));
        }
        assert!(k.feed(Key::A));
        assert!(!k.feed(Key::A));
    }

    #[test]
    fn known_artists_have_specials() {
        assert!(special_for("Young Thug").is_some());
        assert!(special_for("Travis Scott, Drake").is_some());
        assert!(special_for("Bilinmeyen Biri").is_none());
    }
}
