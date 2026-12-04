//! Sözler sekmesi (büyük oynatıcı), Apple Music'teki gibi:
//!
//! - Satırlar büyük ve kalın; çalan satır tam parlak, ötekiler uzaklaştıkça söner. Satır
//!   değişince her satır kendi yayıyla yerine oturur: çalanın altındakiler biraz geriden gelir.
//! - Kelime zamanı olan sözlerde söylenen kelime soldan sağa yumuşak kenarla dolar, hafifçe
//!   yükselir ve parlar. Yalnız satır zamanı olanlarda bütün satır birden yanar: sesle tutmayan
//!   tahmini süpürme hatalı görünür.
//! - Yazı tek ağ (mesh) olarak çizilir: renk köşe başına (yumuşak kesim, kenarlarda sönme),
//!   glifler atlastakilerin aynısı (yeni yazı boyu yok, bellek büyümez).
//! - Eşitleme parça başına ve kalıcı: sözlerin zamanı = (çalma konumu + kayma) × hız.
//!   SoundCloud'da sözler ses inince sese kendiliğinden eşlenir (`lyralign`, emin olunca).
//!   Satıra tıklamak "bu satır şimdi" demektir: kayma o ana oturur, hız sesten bulunur; olmazsa
//!   ikinci bir satıra tıklamak hızı da belirler ya da hız kaydırılır (hızlandırılmış/
//!   yavaşlatılmış yüklemeler). Spotify'da satıra tıklayınca o ana atlar; ⌥ ile tıklamak
//!   öbürünü yapar.
//! - Elle kaydırınca takip birkaç saniye durur; "Şarkıya dön" hemen döner.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Vec2, epaint::Vertex, pos2, vec2};

use super::now::cubic_out;
use crate::{
    engine::Cmd,
    icons::{self, Icon},
    lyralign::{Auto, AutoState},
    model::{Lyrics, Source, Track, fmt_duration},
    ui::{
        App, Route,
        data::Now,
        ds,
        kit::{self, button, button::IconButton, states},
    },
};

/// Söz ekranının kayma ve geçiş durumu (parça değişince sıfırlanır).
pub(crate) struct LyricsView {
    track: String,
    /// Temel kayma (elle kaydırma bunu değiştirir) ve hızı.
    scroll: f32,
    vel: f32,
    /// Satır başına yay (kendi kayması, hızı): satırlar kaymaya kendi hızlarıyla katılır.
    lines: Vec<(f32, f32)>,
    active: Option<usize>,
    prev: Option<usize>,
    changed_at: f64,
    /// Elle kaydırılan an: birkaç saniye otomatik takip durur.
    touched: f64,
    /// "Bu satır şimdi" onayı (satır, an): satır kısa bir an yeşil parlar.
    tapped: Option<(usize, f64)>,
    /// Yazı boyu (0..=3), kalıcı.
    pub size: u8,
    /// Zamansız sözleri elle zamanlama (dokunarak) sürüyor.
    pub(crate) tap: Option<Tap>,
}

/// Elle zamanlama (iki adım): önce her satır **başladığı an** dokunulur, sonra zamanlar şarkıyla
/// birlikte dinlenip toptan kaydırılır ve kaydedilir. Hesap `crate::lyric_tap`'te.
pub(crate) struct Tap {
    /// Satır başına işaretlenen an (ms, tepki ve ses gecikmesi düşülmüş); işaretlenmeyenler `None`.
    pub(crate) times: Vec<Option<u64>>,
    /// Sıradaki (işaretlenecek) satır.
    pub(crate) next: usize,
    /// Gözden geçirme: bütün satırların zamanı (kaydırılmamış); `None` iken dokunma adımı.
    pub(crate) review: Option<Vec<u64>>,
    /// Gözden geçirmede bütün zamanlara eklenen kayma (ms).
    pub(crate) shift: i64,
}

impl LyricsView {
    pub fn new(size: u8) -> Self {
        Self { track: String::new(), scroll: 0.0, vel: 0.0, lines: Vec::new(), active: None, prev: None, changed_at: f64::NEG_INFINITY, touched: f64::NEG_INFINITY, tapped: None, size: size.min(3), tap: None }
    }
}

const SIZES: [f32; 4] = [24.0, 30.0, 36.0, 44.0];
/// Elle kaydırmadan sonra takibin yeniden başlaması (sn).
const FOLLOW_AFTER: f64 = 4.0;
/// "Bu satır şimdi" dokunuşunda tepki payı: insan satırı duyduktan biraz sonra tıklar.
const REACTION_MS: u64 = 220;

/// Hız kaydıracının aralığı.
const RATE_RANGE: std::ops::RangeInclusive<f32> = 0.80..=1.25;

/// Parça başına söz eşitlemesi: sözlerin zamanı = (çalma konumu + `offset`) × `rate`.
/// kv: `soz_kayma:<parça>` (ms) ve `soz_hiz:<parça>`: yalnız kullanıcının ayarı yazılır; yokken
/// sesten bulunan otomatik eşleme (varsa) kullanılır.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LyricSync {
    pub track: String,
    pub offset: i64,
    pub rate: f32,
    /// Son "bu satır şimdi" dokunuşu (çalma konumu, söz zamanı): sonraki dokunuş hızı bulur.
    anchor: Option<(u64, u64)>,
    /// Kullanıcının ayarı (kayıtlı): varken otomatik eşleme uygulanmaz.
    pub manual: bool,
    /// Değerler sesten bulundu (otomatik ya da dokunuşlu eşleme): sözlerin parmak izi.
    pub from_audio: Option<u64>,
    /// Sese eşlenmesi istenen dokunuş: sonuç gelince bir kez uygulanır.
    pub(crate) pending: Option<(u64, u64)>,
}

impl Default for LyricSync {
    fn default() -> Self {
        Self { track: String::new(), offset: 0, rate: 1.0, anchor: None, manual: false, from_audio: None, pending: None }
    }
}

impl LyricSync {
    /// Çalma konumundan söz zamanına.
    pub fn map(&self, pos: u64) -> u64 {
        ((pos as i64 + self.offset).max(0) as f64 * self.rate as f64) as u64
    }

    /// Söz zamanından çalma konumuna (satıra tıklayınca atlanacak an).
    pub fn unmap(&self, at: u64) -> u64 {
        ((at as f64 / self.rate as f64).round() as i64 - self.offset).max(0) as u64
    }

    pub fn is_default(&self) -> bool {
        self.offset == 0 && (self.rate - 1.0).abs() < 0.0005
    }

    /// Kullanıcı `line_at` anlı satırın şu an (`pos`) söylendiğini söyledi. Önceki dokunuştan
    /// yeterince uzaksa iki nokta hızı da belirler (makul aralıktaysa).
    pub fn tap(&mut self, pos: u64, line_at: u64) {
        let p = pos.saturating_sub(REACTION_MS);
        if let Some((p1, l1)) = self.anchor
            && line_at.abs_diff(l1) >= 6_000
            && p.abs_diff(p1) >= 4_000
        {
            let rate = ((line_at as f64 - l1 as f64) / (p as f64 - p1 as f64)) as f32;
            if (0.6..=1.6).contains(&rate) {
                self.rate = (rate * 1000.0).round() / 1000.0;
            }
        }
        self.offset = (line_at as f64 / self.rate as f64).round() as i64 - p as i64;
        self.anchor = Some((p, line_at));
        self.touched();
    }

    pub fn nudge_offset(&mut self, ms: i64) {
        self.offset += ms;
        self.anchor = None;
        self.touched();
    }

    /// Hızı değiştir; o anda söylenen yer kaymasın diye kayma da düzeltilir.
    pub fn set_rate(&mut self, rate: f32, pos: u64) {
        let at = self.map(pos);
        self.rate = (rate.clamp(0.5, 2.0) * 1000.0).round() / 1000.0;
        self.offset = (at as f64 / self.rate as f64).round() as i64 - pos as i64;
        self.anchor = None;
        self.touched();
    }

    /// Kullanıcı elle değiştirdi: kayıtlı ayar olur, otomatik sonuç ve bekleyen istek bırakılır.
    fn touched(&mut self) {
        self.manual = true;
        self.from_audio = None;
        self.pending = None;
    }

    /// Motorun eşleme sonucunu uygula: dokunuşlu sonuç yalnız son dokunuşa aitse ve bir kez;
    /// otomatik sonuç kullanıcının ayarı yokken. Kaydedilmesi gerekiyorsa true.
    fn apply_auto(&mut self, a: &Auto) -> bool {
        match (a.anchor, a.state) {
            (Some(anc), AutoState::Done(f)) if self.pending == Some(anc) => {
                (self.rate, self.offset) = (f.rate, f.offset_ms);
                (self.manual, self.from_audio, self.pending) = (true, Some(a.fp), None);
                true
            }
            (Some(anc), AutoState::Unsure(_) | AutoState::Failed) if self.pending == Some(anc) => {
                self.pending = None;
                false
            }
            (None, AutoState::Done(f)) if !self.manual && self.from_audio != Some(a.fp) => {
                (self.rate, self.offset) = (f.rate, f.offset_ms);
                (self.from_audio, self.anchor) = (Some(a.fp), None);
                false
            }
            _ => false,
        }
    }
}

impl App {
    /// Parçanın söz eşitlemesi (gerekirse veritabanından yüklenir).
    pub(crate) fn lyric_sync(&mut self, track: &str) -> &mut LyricSync {
        if self.lsync.track != track {
            let get = |k: &str| self.engine.db.get(&format!("{k}:{track}")).ok().flatten();
            let (offset, rate) = (get("soz_kayma"), get("soz_hiz"));
            self.lsync = LyricSync {
                track: track.to_string(),
                manual: offset.is_some() || rate.is_some(),
                offset: offset.and_then(|v| v.parse().ok()).unwrap_or(0),
                rate: rate.and_then(|v| v.parse::<f32>().ok()).filter(|r| (0.5..=2.0).contains(r)).unwrap_or(1.0),
                ..Default::default()
            };
        }
        if let Some(a) = self.lyric_auto(track)
            && self.lsync.apply_auto(&a)
        {
            self.save_lyric_sync();
        }
        &mut self.lsync
    }

    /// Motorun bu parça için son eşleme sonucu.
    fn lyric_auto(&self, track: &str) -> Option<Auto> {
        self.engine.state.lock().unwrap().lyric_align.as_ref().filter(|(i, _)| i == track).map(|(_, a)| *a)
    }

    /// Çalma konumunun sözlerdeki karşılığı (eşitleme uygulanmış).
    pub(crate) fn lyric_pos(&mut self, track: &str, pos: u64) -> u64 {
        let key = self.sync_key(track);
        self.lyric_sync(&key).map(pos)
    }

    /// Eşitleme ayarlarının anahtarı: sözler sesten (yazıldı ya da duyulanla eşlendi) ise o sürümün
    /// ayarı ayrı tutulur ("<parça>#ses"): eski sözler için yapılan kaydırma yeni zamanlara binmez.
    pub(crate) fn sync_key(&self, track: &str) -> String {
        let heard = self.engine.state.lock().unwrap().lyrics.as_ref().is_some_and(|(id, r)| id == track && matches!(r, Ok(Some(l)) if l.heard));
        if heard { format!("{track}#ses") } else { track.to_string() }
    }

    /// Çalan parçanın sesten söz durumu: (model, bu parçanın dinlenmesi, kendiliğinden).
    fn listen_state(&self, track: &str) -> (crate::transcribe::ModelState, Option<crate::transcribe::Job>, bool) {
        let st = self.engine.state.lock().unwrap();
        let l = &st.listen;
        (l.model.clone(), l.job.as_ref().filter(|(i, _)| i == track).map(|(_, j)| j.clone()), l.auto)
    }

    /// Kullanıcının ayarını yaz (varsayılan değerler de: otomatik eşlemenin önüne geçer); ayar
    /// yoksa kayıtlar silinir.
    fn save_lyric_sync(&self) {
        let s = &self.lsync;
        let db = &self.engine.db;
        let (k_off, k_rate) = (format!("soz_kayma:{}", s.track), format!("soz_hiz:{}", s.track));
        let _ = if s.manual { db.set(&k_off, &s.offset.to_string()) } else { db.delete(&k_off) };
        let _ = if s.manual { db.set(&k_rate, &format!("{:.3}", s.rate)) } else { db.delete(&k_rate) };
    }

    pub(crate) fn now_lyrics(&mut self, ui: &mut egui::Ui, area: Rect, t: &Track, now: &Now, lyrics: Option<Result<Option<Lyrics>, String>>, t_now: f64) {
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
                let listen = t.source == Source::SoundCloud && crate::transcribe::available();
                let c = lyr.center() - vec2(0.0, if listen { 50.0 } else { 0.0 });
                kit::text(ui, c - vec2(0.0, 14.0), Align2::CENTER_CENTER, t!("sozler.bulunamadi"), crate::fonts::bold(26.0), ds::text(), lyr.width());
                let hint = if t.source == Source::Spotify { t!("sozler.yok_spotify") } else { t!("sozler.yok_lrclib") };
                kit::text(ui, c + vec2(0.0, 20.0), Align2::CENTER_CENTER, hint, ds::body(), Color32::from_white_alpha(200), lyr.width());
                if listen {
                    self.listen_offer(ui, pos2(lyr.center().x, c.y + 64.0), lyr.width().min(520.0), t);
                }
                // Hiçbir kaynakta yoksa elle yapıştırma: yapıştırılan metin kalıcıdır.
                let (_, pb) = crate::ui::kit::button::pill(ui, pos2(c.x, c.y + (if listen { 128.0 } else { 64.0 })), Align2::CENTER_CENTER, "soz-yapistir", t!("sozler.yapistir"), Some(Icon::Edit));
                if pb.clicked() {
                    self.dialog = Some(crate::ui::kit::dialog::Dialog::edit_lyrics(t.clone(), String::new()));
                }
                return;
            }
            Some(Ok(Some(l))) => l,
        };
        // Araç satırı (eşitleme, yazı boyu) satırların üstünde kendi şeridinde.
        let bar = Rect::from_min_size(lyr.min, vec2(lyr.width(), 36.0));
        self.lyrics_toolbar(ui, bar, t, now, &l);
        let lines = Rect::from_min_max(pos2(lyr.left(), bar.bottom() + ds::S2), lyr.max);
        if l.synced {
            self.lv.tap = None;
        }
        if self.lv.tap.is_some() {
            self.lyrics_tap(ui, lines, &l, now);
            return;
        }
        self.lyrics_lines(ui, lines, t, &l, now, wide, t_now);
    }

    /// Elle zamanlamayı başlat: şarkı baştan çalar, satırlar sırayla işaretlenir.
    pub(crate) fn start_tap(&mut self, l: &Lyrics, now: &Now) {
        let next = l.lines.iter().position(|(_, s)| !s.trim().is_empty()).unwrap_or(0);
        self.lv.tap = Some(Tap { times: vec![None; l.lines.len()], next, review: None, shift: 0 });
        self.engine.send(Cmd::Seek(0));
        if !now.playing {
            self.engine.send(Cmd::TogglePlay);
        }
    }

    /// Çalma konumu ile sesin duyulması arasındaki gecikme (ms): ses kartının kuyruğu + aygıtın
    /// kendi gecikmesi (Bluetooth'ta yüzlerce ms). Elle zamanlamada her dokunuştan düşülür.
    pub(crate) fn output_delay_ms(&self) -> u64 {
        let lead = self.audio.as_ref().map_or(0.0, |a| a.output.meter.lead());
        ((lead + crate::audio::device_latency()).max(0.0) * 1000.0).round() as u64
    }

    /// Elle zamanlama ekranı. Dokunma adımı: üstte ne yapılacağı, "Şu an" (son işaretlenen) ve
    /// yeşil çerçevede "Sıradaki" satır (başladığı an basılacak), altında gelecek iki satır;
    /// altta büyük "Şimdi" (boşluk), geri al, bitir, vazgeç. Gözden geçirme adımı: bkz.
    /// `lyrics_tap_review`.
    fn lyrics_tap(&mut self, ui: &mut egui::Ui, area: Rect, l: &Lyrics, now: &Now) {
        if self.lv.tap.as_ref().is_some_and(|t| t.review.is_some()) {
            return self.lyrics_tap_review(ui, area, l, now);
        }
        let delay = self.output_delay_ms();
        let Some(tap) = self.lv.tap.as_mut() else { return };
        let n = l.lines.len();
        let nonempty = |i: usize| l.lines.get(i).is_some_and(|(_, s)| !s.trim().is_empty());
        let total = (0..n).filter(|&i| nonempty(i)).count().max(1);
        let done = (0..tap.next.min(n)).filter(|&i| nonempty(i)).count();
        let phone = ds::phone();
        let w = area.width().min(760.0);
        let cx = area.center().x;
        let mut y = area.top() + ds::S3;
        y = tap_heading(ui, pos2(cx, y), w, t!("sozler.elle_adim1"), t!("sozler.elle_baslik"), if phone { t!("sozler.elle_ipucu_tel") } else { t!("sozler.elle_ipucu") });
        // İlerleme: ince çubuk ve "3 / 24".
        y = tap_progress(ui, pos2(cx, y), w.min(420.0), done, total) + ds::S5;
        let dim = crate::fonts::bold(if phone { 16.0 } else { 18.0 });
        let prev = (0..tap.next.min(n)).rev().find(|&i| nonempty(i));
        // Şu an: son işaretlenen satır (şarkı orada); henüz yoksa giriş çalıyor.
        y += tap_caption(ui, pos2(cx, y), t!("sozler.elle_su_an"), ds::text3());
        let (cur, cur_c) = match prev {
            Some(p) => (l.lines[p].1.as_str(), ds::text2()),
            None => (t!("sozler.elle_giris"), ds::text3()),
        };
        y += kit::text_wrapped_centered(ui, pos2(cx, y), cur, dim.clone(), cur_c, w, 2) + ds::S5;
        // Sıradaki: yeşil çerçeve; "Şimdi" bunun başladığı anı işaretler.
        y += tap_caption(ui, pos2(cx, y), t!("sozler.elle_siradaki"), ds::green());
        let target = if tap.next < n { l.lines[tap.next].1.as_str() } else { "" };
        let big = crate::fonts::bold(if phone { 26.0 } else { 34.0 });
        let ts = kit::galley_wrapped(ui, target, big.clone(), ds::text(), w - 40.0, 3).size();
        let frame = Rect::from_center_size(pos2(cx, y + 14.0 + ts.y / 2.0), vec2((ts.x + 48.0).clamp(220.0, w), ts.y + 28.0));
        ui.painter().rect_filled(frame, ds::r_m(), kit::with_alpha(ds::green(), 22));
        ui.painter().rect_stroke(frame, ds::r_m(), egui::Stroke::new(2.0, ds::green()), egui::StrokeKind::Inside);
        kit::text_wrapped_centered(ui, pos2(cx, frame.top() + 14.0), target, big, ds::text(), w - 40.0, 3);
        y = frame.bottom() + ds::S4;
        for i in ((tap.next + 1)..n).filter(|&i| nonempty(i)).take(2) {
            y += kit::text_wrapped_centered(ui, pos2(cx, y), &l.lines[i].1, dim.clone(), ds::text3(), w, 2) + ds::S3;
        }
        // Düğmeler: ortada büyük "Şimdi", altında geri al / bitir, en altta vazgeç.
        let by = (area.bottom() - 175.0).max(y + ds::S5 + 28.0);
        let main = Rect::from_center_size(pos2(cx, by), vec2(if phone { 220.0 } else { 260.0 }, 56.0));
        let space = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space));
        let mark = button::solid(ui, main, "soz-elle-simdi", t!("sozler.elle_simdi"), ds::green(), ds::on_accent(), tap.next < n).clicked() || (space && tap.next < n);
        let row = by + 56.0;
        let (_, undo) = button::pill(ui, pos2(cx - ds::S3, row), Align2::RIGHT_CENTER, "soz-elle-geri", t!("sozler.elle_geri"), Some(Icon::Back));
        let (_, finish) = button::pill(ui, pos2(cx + ds::S3, row), Align2::LEFT_CENTER, "soz-elle-bitir", t!("sozler.elle_bitir"), Some(Icon::Check));
        let (_, cancel) = button::pill(ui, pos2(cx, row + 46.0), Align2::CENTER_CENTER, "soz-elle-vazgec", t!("sozler.elle_vazgec"), None);
        // Neyin düşüldüğü (kullanıcı neden "erken" göründüğünü bilsin).
        let note = t!("sozler.elle_telafi", tepki = crate::lyric_tap::fmt_secs(crate::lyric_tap::REACTION_MS as i64).trim_start_matches('+'), ses = crate::lyric_tap::fmt_secs(delay.min(crate::lyric_tap::OUTPUT_MAX_MS) as i64).trim_start_matches('+'));
        kit::text_wrapped_centered(ui, pos2(cx, row + 72.0), &note, ds::small(), ds::text3(), w, 2);
        if mark {
            ds::haptic(1);
            tap.times[tap.next] = Some(crate::lyric_tap::tap_at(now.pos, delay));
            tap.next += 1;
            while tap.next < n && !nonempty(tap.next) {
                tap.next += 1;
            }
        }
        if undo.clicked()
            && let Some(p) = prev
        {
            let at = tap.times[p].take().unwrap_or(0);
            tap.next = p;
            self.engine.send(Cmd::Seek(at.saturating_sub(2_500)));
        }
        if cancel.clicked() {
            self.lv.tap = None;
            return;
        }
        let complete = tap.next >= n;
        if complete || finish.clicked() {
            match crate::lyric_tap::finish(&tap.times, now.dur) {
                Some(times) => {
                    // Gözden geçirmeye: ilk satırdan biraz önceden yeniden çal.
                    let from = times.iter().zip(&l.lines).find(|(_, (_, s))| !s.trim().is_empty()).map_or(0, |(t, _)| *t);
                    tap.review = Some(times);
                    tap.shift = 0;
                    self.engine.send(Cmd::Seek(from.saturating_sub(3_000)));
                    if !now.playing {
                        self.engine.send(Cmd::TogglePlay);
                    }
                }
                None => {
                    self.engine.notify(crate::engine::ToastKind::Info, t!("sozler.elle_az"));
                    if complete {
                        self.lv.tap = None;
                    }
                }
            }
        }
    }

    /// Gözden geçirme: zamanlar şarkıyla birlikte canlı (çalan satır büyük, sonraki sönük);
    /// "Daha erken / Daha geç" bütün satırları 0,05 sn adımla (±1 sn) kaydırır (← → de olur);
    /// "Kaydet" yazar, "Son dokunuşu geri al" dokunma adımına döner.
    fn lyrics_tap_review(&mut self, ui: &mut egui::Ui, area: Rect, l: &Lyrics, now: &Now) {
        use crate::lyric_tap::{SHIFT_MAX_MS, SHIFT_STEP_MS, clamp_shift, fmt_secs, line_at, shifted};
        let Some(tap) = self.lv.tap.as_mut() else { return };
        let Some(base) = tap.review.clone() else { return };
        let phone = ds::phone();
        let nonempty = |i: usize| l.lines.get(i).is_some_and(|(_, s)| !s.trim().is_empty());
        let w = area.width().min(760.0);
        let cx = area.center().x;
        let mut y = area.top() + ds::S3;
        y = tap_heading(ui, pos2(cx, y), w, t!("sozler.elle_adim2"), t!("sozler.elle_kontrol_baslik"), t!("sozler.elle_kontrol_ipucu")) + ds::S3;
        // Önizleme: kaydırılmış zamanlarla şu an söylenen satır ve sonraki.
        let times = shifted(&base, tap.shift);
        let cur = line_at(&times, now.pos, nonempty);
        let next = (cur.map_or(0, |c| c + 1)..l.lines.len()).find(|&i| nonempty(i));
        let big = crate::fonts::bold(if phone { 26.0 } else { 34.0 });
        let dim = crate::fonts::bold(if phone { 16.0 } else { 18.0 });
        let box_h = if phone { 120.0 } else { 140.0 };
        let stage = Rect::from_min_size(pos2(cx - w / 2.0, y), vec2(w, box_h));
        ui.painter().rect_filled(stage, ds::r_m(), kit::with_alpha(ds::text(), 10));
        let (line, color) = match cur {
            Some(c) => (l.lines[c].1.as_str(), ds::text()),
            None => (t!("sozler.elle_giris"), ds::text3()),
        };
        let lh = kit::text_wrapped_centered(ui, pos2(cx, stage.top() + 18.0), line, big, color, w - 40.0, 2);
        if let Some(nx) = next {
            kit::text_wrapped_centered(ui, pos2(cx, stage.top() + 26.0 + lh), &l.lines[nx].1, dim, ds::text3(), w - 40.0, 1);
        }
        y = stage.bottom() + ds::S5;
        // Kayma: [Daha erken] +0,15 sn [Daha geç]; sıfırdan farklıysa "Sıfırla".
        let (left, right) = ui.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft), i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)));
        kit::text(ui, pos2(cx, y), Align2::CENTER_TOP, t!("sozler.elle_kayma"), ds::small(), ds::text3(), w);
        let vy = y + 40.0;
        kit::text(ui, pos2(cx, vy), Align2::CENTER_CENTER, &format!("{} sn", fmt_secs(tap.shift)), crate::fonts::bold(22.0), ds::text(), 160.0);
        // Değerin iki yanına sığmıyorsa (telefon) düğmeler değerin altında yan yana.
        let (te, tg) = (t!("sozler.elle_daha_erken"), t!("sozler.elle_daha_gec"));
        let side = button::pill_w(ui, &te, Some(Icon::Minus)).max(button::pill_w(ui, &tg, Some(Icon::Plus)));
        let beside = 2.0 * (80.0 + side) <= w;
        let (by_, gap) = if beside { (vy, 80.0) } else { (vy + 44.0, ds::S2) };
        let (_, earlier) = button::pill(ui, pos2(cx - gap, by_), Align2::RIGHT_CENTER, "soz-elle-erken", &te, Some(Icon::Minus));
        let (_, later) = button::pill(ui, pos2(cx + gap, by_), Align2::LEFT_CENTER, "soz-elle-gec", &tg, Some(Icon::Plus));
        if earlier.clicked() || left {
            tap.shift = clamp_shift(tap.shift - SHIFT_STEP_MS);
        }
        if later.clicked() || right {
            tap.shift = clamp_shift(tap.shift + SHIFT_STEP_MS);
        }
        y = by_ + 30.0;
        if tap.shift != 0 {
            let (_, reset) = button::pill(ui, pos2(cx, y + 16.0), Align2::CENTER_CENTER, "soz-elle-sifirla", t!("sozler.elle_sifirla"), None);
            if reset.clicked() {
                tap.shift = 0;
            }
        }
        let at_limit = tap.shift.abs() >= SHIFT_MAX_MS;
        if at_limit {
            kit::text(ui, pos2(cx, y + 44.0), Align2::CENTER_TOP, t!("sozler.elle_sinir"), ds::small(), ds::text3(), w);
        }
        // Eylemler: büyük "Kaydet", altında son dokunuşu geri al / baştan dinle, en altta vazgeç.
        let by = (area.bottom() - if phone { 196.0 } else { 150.0 }).max(y + 72.0);
        let main = Rect::from_center_size(pos2(cx, by), vec2(if phone { 220.0 } else { 260.0 }, 56.0));
        let enter = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let save = button::solid(ui, main, "soz-elle-kaydet", t!("sozler.elle_kaydet"), ds::green(), ds::on_accent(), true).clicked() || enter;
        let row = by + 56.0;
        let (tu, tr) = (t!("sozler.elle_son_geri"), t!("sozler.elle_bastan"));
        // Yan yana sığmıyorsa (telefon) alt alta, ortalı.
        let pair = button::pill_w(ui, &tu, Some(Icon::Back)) + button::pill_w(ui, &tr, Some(Icon::Play)) + 2.0 * ds::S3;
        let (undo, replay, last) = if pair <= w {
            let (_, u) = button::pill(ui, pos2(cx - ds::S3, row), Align2::RIGHT_CENTER, "soz-elle-son-geri", &tu, Some(Icon::Back));
            let (_, r) = button::pill(ui, pos2(cx + ds::S3, row), Align2::LEFT_CENTER, "soz-elle-bastan", &tr, Some(Icon::Play));
            (u, r, row)
        } else {
            let (_, r) = button::pill(ui, pos2(cx, row), Align2::CENTER_CENTER, "soz-elle-bastan", &tr, Some(Icon::Play));
            let (_, u) = button::pill(ui, pos2(cx, row + 44.0), Align2::CENTER_CENTER, "soz-elle-son-geri", &tu, Some(Icon::Back));
            (u, r, row + 44.0)
        };
        let (_, cancel) = button::pill(ui, pos2(cx, last + 46.0), Align2::CENTER_CENTER, "soz-elle-vazgec2", t!("sozler.elle_vazgec"), None);
        if replay.clicked() {
            let from = times.iter().enumerate().find(|&(i, _)| nonempty(i)).map_or(0, |(_, t)| *t);
            self.engine.send(Cmd::Seek(from.saturating_sub(3_000)));
            if !now.playing {
                self.engine.send(Cmd::TogglePlay);
            }
        }
        if undo.clicked() {
            // Dokunma adımına: son işaret silinir, şarkı o satırın biraz öncesinden çalar.
            if let Some(p) = tap.times.iter().rposition(Option::is_some) {
                let at = tap.times[p].take().unwrap_or(0);
                tap.next = p;
                tap.review = None;
                self.engine.send(Cmd::Seek(at.saturating_sub(2_500)));
            }
            return;
        }
        if cancel.clicked() {
            self.lv.tap = None;
            return;
        }
        if save {
            self.lv.tap = None;
            // Eski kaydırma/hız bu parçanın yeni zamanlarına binmesin (motor kayıtlarını da siler).
            self.lsync = LyricSync::default();
            self.engine.send(Cmd::TimeLyrics { id: self.lv.track.clone(), times, approx: false });
        }
    }

    /// Söz ekranının yan sütunu: kapak, başlık, sanatçılar, küçük denetimler ve ilerleme.
    fn lyrics_side(&mut self, ui: &mut egui::Ui, side: Rect, t: &Track, now: &Now) {
        let size = side.width();
        // Kapak + başlık + sanatçı + çubuk + denetimler bloğu (≈ size + 190) dikeyde ortalanır.
        let block = size + 190.0;
        let top = (side.center().y - block / 2.0).max(side.top());
        let cover = Rect::from_min_size(pos2(side.left(), top), Vec2::splat(size));
        kit::shadow(ui, cover, ds::r_l(), 36, [0, 16], Color32::from_black_alpha(150));
        self.image(ui, now.art.as_deref(), cover, ds::r_l(), ds::well());
        self.np_cover = cover;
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
        self.image(ui, now.art.as_deref(), c, ds::r_s(), ds::well());
        let tw = head.right() - c.right() - 90.0;
        kit::marquee(ui, egui::Id::NULL.with("soz-dar-baslik"), pos2(c.right() + 14.0, c.center().y - 2.0), Align2::LEFT_BOTTOM, &t.title, ds::title_bold(), ds::text(), tw, None);
        kit::text(ui, pos2(c.right() + 14.0, c.center().y + 2.0), Align2::LEFT_TOP, &t.artist, ds::small(), Color32::from_white_alpha(200), tw);
        if self.play_button(ui, pos2(head.right() - 28.0, c.center().y), 46.0, "soz-dar", now, true) {
            self.engine.send(Cmd::TogglePlay);
        }
    }

    /// Sağda: eşitleme menüsü ve yazı boyu. Solda (SoundCloud'da, ilk kez): "satıra tıkla" ipucu.
    fn lyrics_toolbar(&mut self, ui: &mut egui::Ui, bar: Rect, t: &Track, now: &Now, l: &Lyrics) {
        let cy = bar.center().y;
        let a_plus = Rect::from_center_size(pos2(bar.right() - 16.0, cy), Vec2::splat(30.0));
        let a_minus = Rect::from_center_size(pos2(a_plus.left() - 21.0, cy), Vec2::splat(30.0));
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
        // Eşitleme hapı: değiştirilmediyse "Eşitle", değiştirildiyse kayma ve hız; sesten
        // bulunduysa "Otomatik eşlendi".
        let key = self.sync_key(&t.id);
        let sync = self.lyric_sync(&key).clone();
        let auto = self.lyric_auto(&key);
        let working = auto.is_some_and(|a| a.state == AutoState::Working);
        let (_, job, _) = self.listen_state(&t.id);
        let listening = match job {
            Some(crate::transcribe::Job::Working(p)) if !l.heard => Some(p),
            _ => None,
        };
        let label = if let Some(p) = listening {
            t!("sozler.dinleniyor", n = p).to_string()
        } else if l.heard {
            let base = if l.provider == crate::transcribe::PROVIDER { t!("sozler.sesten_yazildi") } else { t!("sozler.sesle_eslendi") };
            if sync.is_default() { base.to_string() } else { format!("{base} · {}", sync_label(&sync)) }
        } else if !l.synced {
            t!("sozler.zamansiz").to_string()
        } else if sync.from_audio.is_some() {
            if sync.is_default() { t!("sozler.oto_eslendi").to_string() } else { format!("{} · {}", t!("sozler.oto_eslendi"), sync_label(&sync)) }
        } else if working && (sync.is_default() || sync.pending.is_some()) {
            t!("sozler.esleniyor").to_string()
        } else if sync.is_default() {
            if l.approx { t!("sozler.yaklasik").to_string() } else { t!("sozler.esitle").to_string() }
        } else {
            sync_label(&sync)
        };
        let g = kit::galley(ui, &label, ds::small(), ds::text(), 220.0);
        let pill = Rect::from_min_max(pos2(a_minus.left() - ds::S3 - g.size().x - 56.0, cy - 15.0), pos2(a_minus.left() - ds::S3, cy + 15.0));
        let resp = kit::click(ui, pill, "soz-esitle", t!("sozler.esitleme"));
        let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
        let on = !sync.is_default() || sync.from_audio.is_some() || l.heard;
        ui.painter().rect_filled(pill, 15.0, if on { kit::with_alpha(ds::green(), (60.0 + 40.0 * hv) as u8) } else { Color32::from_white_alpha((20.0 + 26.0 * hv) as u8) });
        icons::paint_at(ui.painter(), pos2(pill.left() + 17.0, cy), 14.0, Icon::Timer, ds::text());
        ui.painter().galley_with_override_text_color(pos2(pill.left() + 30.0, cy - g.size().y / 2.0), g, ds::text());
        icons::paint_at(ui.painter(), pos2(pill.right() - 16.0, cy + 1.0), 11.0, Icon::ChevronDown, Color32::from_white_alpha(200));
        let sc = t.source == Source::SoundCloud;
        crate::ui::kit::menu::popup_menu(&resp, egui::RectAlign::BOTTOM_END, |ui| {
            ui.set_min_width(300.0);
            crate::ui::kit::menu::heading(ui, t!("sozler.esitleme"));
            if l.synced {
                let s = &mut self.lsync;
                let off = format!("{:+.2} sn", s.offset as f32 / 1000.0).replace('.', ",");
                match step_row(ui, "soz-kayma", t!("sozler.zamanlama"), &off, (t!("sozler.daha_gec"), t!("sozler.daha_erken"))) {
                    -1 => s.nudge_offset(-250),
                    1 => s.nudge_offset(250),
                    _ => {}
                }
                let rate = format!("{:.3}×", s.rate).replace('.', ",");
                match step_row(ui, "soz-hiz", t!("sozler.hiz"), &rate, (t!("sozler.yavaslat"), t!("sozler.hizlandir"))) {
                    -1 => s.set_rate(s.rate - 0.005, now.pos),
                    1 => s.set_rate(s.rate + 0.005, now.pos),
                    _ => {}
                }
                if let Some(r) = rate_slider(ui, "soz-hiz-kaydirac", s.rate) {
                    s.set_rate(r, now.pos);
                }
                let hint = if sc { t!("sozler.esle_ipucu_sc") } else { t!("sozler.esle_ipucu") };
                let w = if ui.is_sizing_pass() { 300.0 } else { ui.available_width() };
                let (r, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
                kit::text_wrapped(ui, pos2(r.left() + 12.0, r.top() + 4.0), hint, ds::small(), ds::text2(), r.width() - 24.0, 2);
                if sc && !l.heard {
                    self.auto_sync_item(ui, t, auto);
                }
                if (!self.lsync.is_default() || self.lsync.from_audio.is_some()) && crate::ui::kit::menu::item(ui, Icon::Refresh, t!("sozler.sifirla")).clicked() {
                    // Özgün zamanlar: otomatik eşleme de uygulanmasın diye kayıtlı ayar olarak.
                    self.lsync = LyricSync { track: self.lsync.track.clone(), manual: true, ..Default::default() };
                    self.save_lyric_sync();
                    ui.close();
                } else if self.lsync != sync {
                    self.save_lyric_sync();
                }
                crate::ui::kit::menu::sep(ui);
            } else {
                // Zamansız sözler: elle (dokunarak) ya da sesten zamanla.
                let w = if ui.is_sizing_pass() { 300.0 } else { ui.available_width() };
                let (r, _) = ui.allocate_exact_size(vec2(w, 58.0), Sense::hover());
                kit::text_wrapped(ui, pos2(r.left() + 12.0, r.top() + 4.0), t!("sozler.zamansiz_ipucu"), ds::small(), ds::text2(), r.width() - 24.0, 3);
                if crate::ui::kit::menu::item(ui, Icon::Timer, t!("sozler.elle_zamanla")).clicked() {
                    self.start_tap(l, now);
                    ui.close();
                }
                if sc {
                    let busy = self.engine.state.lock().unwrap().lyric_timing.as_deref() == Some(t.id.as_str());
                    if busy {
                        let (r, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
                        kit::text(ui, pos2(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, t!("sozler.zamanlaniyor"), ds::small(), ds::text2(), r.width() - 24.0);
                    } else if crate::ui::kit::menu::item(ui, Icon::Sparkle, t!("sozler.sesten_zamanla")).clicked() {
                        self.engine.send(Cmd::AutoTimeLyrics(t.id.clone()));
                        ui.close();
                    }
                }
                crate::ui::kit::menu::sep(ui);
            }
            // Elle ya da sesten verilmiş zamanlar silinebilir (sözler kaynağındaki gibi döner).
            if l.synced && self.engine.db.get(&format!("soz_zaman:{}", t.id)).ok().flatten().is_some() && crate::ui::kit::menu::item(ui, Icon::Trash, t!("sozler.zamanlama_sil")).clicked() {
                self.engine.send(Cmd::ClearLyricTiming(t.clone()));
                ui.close();
            }
            if sc && crate::transcribe::available() {
                self.listen_menu(ui, t);
                crate::ui::kit::menu::sep(ui);
            }
            // Elle düzenleme: sözler yanlışsa ya da eksikse yapıştırılan metin her kaynaktan önce gelir.
            if crate::ui::kit::menu::item(ui, Icon::Edit, t!("sozler.duzenle")).clicked() {
                let text = self
                    .engine
                    .db
                    .get(&format!("soz_metin:{}", t.id))
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| l.lines.iter().map(|(_, s)| s.as_str()).collect::<Vec<_>>().join("\n"));
                self.dialog = Some(crate::ui::kit::dialog::Dialog::edit_lyrics(t.clone(), text));
                ui.close();
            }
            // Kaynaklar: bütün sağlayıcılardan gelenler; seçilen parça için hatırlanır, geri dönülebilir.
            crate::ui::kit::menu::heading(ui, t!("sozler.kaynaklar"));
            let options = self.engine.state.lock().unwrap().lyric_options.clone().filter(|(id, _)| *id == t.id);
            match options {
                None => {
                    self.engine.send(Cmd::LyricsOptions(t.clone()));
                    source_loading(ui);
                }
                Some((_, None)) => source_loading(ui),
                Some((_, Some(list))) if list.is_empty() => {
                    let w = if ui.is_sizing_pass() { 300.0 } else { ui.available_width() };
                    let (r, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
                    kit::text(ui, pos2(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, t!("sozler.kaynak_yok"), ds::small(), ds::text2(), r.width() - 24.0);
                }
                Some((_, Some(list))) => {
                    for (k, cand) in list.iter().enumerate() {
                        let kind = if !cand.synced {
                            t!("sozler.tur_zamansiz")
                        } else if cand.words.iter().any(|w| !w.is_empty()) {
                            t!("sozler.tur_kelime")
                        } else {
                            t!("sozler.tur_satir")
                        };
                        let current = cand.provider == l.provider && cand.synced == l.synced && cand.lines.len() == l.lines.len();
                        if source_row(ui, ("soz-kaynak", k), &cand.provider, kind, current).clicked() && !current {
                            self.engine.send(Cmd::UseLyrics(t.id.clone(), Box::new(cand.clone())));
                            ui.close();
                        }
                    }
                }
            }
        });
        // İlk kez (SoundCloud): sözlerin satıra tıklayarak eşlenebildiğini söyle.
        if sc && l.synced && sync.is_default() && self.tip_lyric_tap {
            let w = pill.left() - bar.left() - ds::S3;
            let g = kit::galley(ui, t!("sozler.esle_ipucu_kisa"), ds::small(), ds::text2(), (w - 64.0).max(1.0));
            // Satırların sol çizgisinde (yazı alanın 36 px içinden başlar).
            if g.size().x + 64.0 <= w && !g.elided {
                icons::paint_at(ui.painter(), pos2(bar.left() + 43.0, cy), 14.0, Icon::Info, ds::text2());
                ui.painter().galley(pos2(bar.left() + 57.0, cy - g.size().y / 2.0), g, ds::text2());
            }
        }
    }

    /// Satırlar: yaylanarak kayan, çalanı dolan, uzaklaştıkça sönen sözler.
    #[allow(clippy::too_many_arguments)]
    fn lyrics_lines(&mut self, ui: &mut egui::Ui, area: Rect, t: &Track, l: &Lyrics, now: &Now, wide: bool, t_now: f64) {
        let reduced = ds::reduced(ui.ctx());
        let pos = self.lyric_pos(&t.id, now.pos);
        let px = SIZES[self.lv.size as usize] - if wide { 0.0 } else { 6.0 };
        let font = crate::fonts::bold(px);
        let gap = px * 0.62;
        let cur = if l.synced { current_line(l, pos) } else { None };
        if cur != self.lv.active {
            self.lv.prev = self.lv.active;
            self.lv.active = cur;
            self.lv.changed_at = t_now;
        }
        let tk = if reduced { 1.0 } else { cubic_out(((t_now - self.lv.changed_at) / 0.4) as f32) };
        // Yerleşim: her satırın üstü (içerik koordinatı).
        // Sol boşluk: üzerine gelince satırın zamanı (ya da eşle simgesi) vurgu kutusunun kenarıyla
        // sözün başı arasına ortalanır; "12:34" iki yanda eşit payla sığar.
        let x = area.left() + 52.0;
        let gutter_c = (area.left() + 4.0 + x) / 2.0;
        let w = area.right() - x - 12.0;
        let lead = area.height() * 0.3;
        let mut tops = Vec::with_capacity(l.lines.len());
        let mut galleys = Vec::with_capacity(l.lines.len());
        let mut y = lead;
        for (_, words) in &l.lines {
            let gap_line = words.trim().is_empty() || words.trim() == "♪";
            let g = if gap_line { None } else { Some(kit::galley_wrapped(ui, words.trim(), font.clone(), Color32::WHITE, w, 8)) };
            let h = g.as_ref().map_or(px * 0.9, |g| g.size().y);
            tops.push((y, h));
            galleys.push(g);
            y += h + gap;
        }
        let total = y + area.height() * 0.55;
        let max_scroll = (total - area.height()).max(0.0);
        // Kayma: çalan satır alanın üçte birinde durur; elle kaydırınca takip bir süre durur.
        let wheel = if ui.rect_contains_pointer(area) { ui.input(|i| i.smooth_scroll_delta.y) } else { 0.0 };
        if wheel != 0.0 {
            self.lv.scroll = (self.lv.scroll - wheel).clamp(0.0, max_scroll);
            self.lv.vel = 0.0;
            self.lv.touched = t_now;
        }
        let following = t_now - self.lv.touched > FOLLOW_AFTER;
        // Zamanlı değilse sözler şarkının ilerleyişiyle orantılı kayar (giriş ve çıkış için
        // baştan ve sondan pay bırakılır): okuyan kabaca nerede olduğunu kaybetmez.
        let est = if l.synced || now.dur == 0 { 0.0 } else { ((now.pos as f32 - now.dur as f32 * 0.07) / (now.dur as f32 * 0.86)).clamp(0.0, 1.0) };
        let target = match cur {
            _ if !l.synced => est * max_scroll,
            Some(i) => tops[i].0 + tops[i].1 / 2.0 - area.height() * 0.32,
            None if l.lines.first().is_none_or(|f| pos < f.0) => 0.0,
            None => self.lv.scroll,
        }
        .clamp(0.0, max_scroll);
        let dt = ui.input(|i| i.stable_dt).min(1.0 / 20.0);
        if self.lv.lines.len() != l.lines.len() {
            self.lv.lines = vec![(self.lv.scroll, 0.0); l.lines.len()];
        }
        let mut moving = false;
        if following {
            // Kritik sönümlü yay: taşmadan, Apple Music'teki gibi yumuşak oturur.
            moving |= spring(&mut self.lv.scroll, &mut self.lv.vel, target, 9.0, dt, reduced);
            // Satırlar ileri kayarken çalanın altındakiler biraz daha yumuşak yayla (geriden) gelir.
            let forward = target > self.lv.scroll - 0.5;
            for (i, (s, v)) in self.lv.lines.iter_mut().enumerate() {
                let d = match cur {
                    Some(c) if forward && l.synced && i > c => ((i - c) as f32).min(7.0),
                    _ => 0.0,
                };
                moving |= spring(s, v, target, 9.0 / (1.0 + 0.11 * d), dt, reduced);
            }
        } else {
            let at = self.lv.scroll;
            self.lv.lines.fill((at, 0.0));
        }
        if moving {
            crate::ui::ds::tick(ui.ctx());
        }
        let painter = ui.painter().with_clip_rect(area.expand2(vec2(0.0, 8.0)).intersect(ui.clip_rect()));
        let fade = 64.0;
        let edge = |y: f32| ((y - area.top() + 8.0) / fade).clamp(0.0, 1.0) * ((area.bottom() - y) / fade).clamp(0.0, 1.0);
        let atlas = ui.ctx().fonts(|f| f.font_image_size());
        let punch = if self.hype_on { self.hype.punch() } else { 0.0 };
        let tap_mode = t.source == Source::SoundCloud;
        let mut clicked: Option<(usize, bool)> = None;
        for (i, (at, _)) in l.lines.iter().enumerate() {
            let (top, h) = tops[i];
            let y0 = area.top() + top - self.lv.lines.get(i).map_or(self.lv.scroll, |s| s.0);
            if y0 + h < area.top() - 8.0 || y0 > area.bottom() + 8.0 {
                continue;
            }
            // Parlaklık: çalan tam; geçmiş ve gelecek uzaklaştıkça söner.
            let dist = cur.map_or(2, |c| (i as i64 - c as i64).unsigned_abs() as usize);
            let base = if !l.synced {
                // Zamansızda okuma çizgisine yakın satırlar parlak.
                let focus = area.top() + area.height() * 0.32;
                0.4 + 0.55 * (1.0 - ((y0 + h / 2.0 - focus).abs() / (area.height() * 0.3)).min(1.0))
            } else {
                match dist {
                    0 if cur == Some(i) => 1.0,
                    0 | 1 => 0.42,
                    2 => 0.34,
                    _ => 0.27,
                }
            };
            let a = match (cur, self.lv.prev) {
                (Some(c), _) if i == c && l.synced => egui::lerp(0.42..=1.0, tk),
                (_, Some(p)) if i == p && cur != Some(p) => egui::lerp(1.0..=base, tk),
                _ => base,
            };
            let line_rect = Rect::from_min_max(pos2(area.left(), y0 - gap * 0.4), pos2(area.right(), y0 + h + gap * 0.4));
            let resp = ui.interact(line_rect.intersect(area), ui.make_persistent_id(("soz-satir", i)), if l.synced { Sense::click() } else { Sense::hover() });
            kit::label(&resp, egui::Role::Button, l.lines[i].1.trim());
            let hov = ds::anim(ui.ctx(), resp.id.with("h"), l.synced && resp.hovered(), ds::FAST);
            if hov > 0.0 {
                painter.rect_filled(line_rect.shrink2(vec2(4.0, 2.0)), ds::r_m(), Color32::from_white_alpha((12.0 * hov * edge(y0 + h / 2.0)) as u8));
                // Sol boşlukta: Spotify'da satırın zamanı, SoundCloud'da "şimdiye eşle" simgesi.
                let row_c = galleys[i].as_ref().and_then(|g| g.rows.first().map(|r| r.pos.y + r.row.size.y / 2.0)).unwrap_or(h / 2.0);
                let c = Color32::from_white_alpha((200.0 * hov * edge(y0 + row_c)) as u8);
                if tap_mode {
                    icons::paint_at(&painter, pos2(gutter_c, y0 + row_c), 15.0, Icon::Timer, c);
                } else {
                    painter.text(pos2(gutter_c, y0 + row_c), Align2::CENTER_CENTER, fmt_duration(*at), ds::time(), c);
                }
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            // Eşleme onayı: satır kısa bir an yeşilden beyaza döner.
            let flash = self.lv.tapped.filter(|(k, _)| *k == i).map_or(0.0, |(_, at)| 1.0 - ((t_now - at) / 0.9).clamp(0.0, 1.0) as f32);
            match &galleys[i] {
                None => {
                    // Enstrümantal ara: nefes alan üç nokta (çalan satırsa ilerledikçe dolar).
                    let active = cur == Some(i);
                    let prog = if active { gap_progress(l, i, pos) } else { 0.0 };
                    breathing_dots(&painter, pos2(x + 2.0, y0 + h / 2.0), px * 0.19, a.max(0.27) * edge(y0 + h / 2.0), prog, active && !reduced, t_now);
                    if active {
                        ds::tick(ui.ctx());
                    }
                }
                Some(g) => {
                    let origin = pos2(x, y0);
                    let sung = if cur == Some(i) && l.synced { sung_chars(l, i, pos) } else { None };
                    // Apple Music gibi: çalan satır tam boyda ve net; ötekiler biraz küçük ve
                    // uzaklaştıkça odak dışı. Elle kaydırırken, üzerine gelinen satırda ve
                    // zamansız sözde herkes net (okunsun).
                    let calm = reduced || !l.synced || !following;
                    let rest = |d: usize| match d {
                        0 => 0.0,
                        1 => 0.9,
                        2 => 1.5,
                        _ => 2.1,
                    };
                    let (scale, blur) = if calm {
                        (1.0, 0.0)
                    } else {
                        let far = if cur.is_some() { dist } else { 2 };
                        match (cur, self.lv.prev) {
                            (Some(c), _) if i == c => (egui::lerp(0.965..=1.0, tk), egui::lerp(rest(1)..=0.0, tk)),
                            (_, Some(p)) if i == p && cur != Some(p) => (egui::lerp(1.0..=0.965, tk), egui::lerp(0.0..=rest(far), tk)),
                            _ => (0.965, rest(far)),
                        }
                    };
                    let blur = blur * (1.0 - hov);
                    match sung {
                        // Kelime kelime: söylenen kısım yumuşak kenarla dolar, kelime yükselir, parlar.
                        Some((chars, word_k, dur)) => {
                            // Uzun tutulan kelime tutuldukça parlar (kısa kelimeler yanıp sönmesin).
                            let held = ((dur as f32 - 450.0) / 900.0).clamp(0.0, 1.0) * word_k;
                            let fill = Fill {
                                chars,
                                soft: if reduced { 0.0 } else { px * 0.6 },
                                lit: a,
                                dim: 0.42,
                                lift: if reduced { 0.0 } else { px * 0.06 },
                                glow: if reduced { 0.0 } else { (0.35 + 0.6 * held + 0.8 * punch).min(1.0) },
                                scale,
                                blur,
                                ..Fill::flat(a)
                            };
                            paint_line(&painter, g, origin, atlas, &fill, &|p: Pos2| edge(p.y));
                            crate::ui::ds::tick(ui.ctx());
                        }
                        // Bütün satır birden (satır zamanlı, ya da çalmayan satır).
                        None => {
                            let lit = egui::lerp(a..=1.0, flash);
                            let fill = Fill { glow: if cur == Some(i) && l.synced && !reduced { 0.25 * punch } else { 0.0 }, scale, blur: blur * (1.0 - flash), ..Fill::flat(lit) };
                            paint_line(&painter, g, origin, atlas, &fill, &|p: Pos2| edge(p.y));
                            if tk < 1.0 && !calm {
                                crate::ui::ds::tick(ui.ctx());
                            }
                        }
                    }
                    if flash > 0.0 {
                        let r = Rect::from_min_size(origin, g.size()).expand(6.0);
                        painter.rect_filled(r, ds::r_m(), kit::with_alpha(ds::green(), (40.0 * flash) as u8));
                        crate::ui::ds::tick(ui.ctx());
                    }
                }
            }
            if resp.clicked() {
                let alt = ui.input(|i| i.modifiers.alt);
                clicked = Some((i, tap_mode != alt));
            }
        }
        // Başta, ilk satır gelene dek: noktalar.
        if l.synced
            && let Some(first) = l.lines.first()
            && pos < first.0
            && first.0 > 3000
        {
            let y0 = area.top() + lead - self.lv.scroll - px * 1.4;
            breathing_dots(&painter, pos2(x + 2.0, y0), px * 0.19, 0.9 * edge(y0), pos as f32 / first.0 as f32, !reduced, t_now);
            ds::tick(ui.ctx());
        }
        // Kaynak
        if !l.provider.is_empty() {
            let y_end = area.top() + total - area.height() * 0.55 - self.lv.scroll + ds::S4;
            if y_end < area.bottom() {
                let replaced = matches!(self.listen_state(&t.id).1, Some(crate::transcribe::Job::Done(crate::transcribe::Effect::Replaced)));
                let text = if l.provider == crate::transcribe::PROVIDER {
                    if replaced { t!("sozler.yanlis_degisti").to_string() } else { t!("sozler.sesten_kaynak").to_string() }
                } else if l.heard {
                    t!("sozler.kaynak_eslendi", ad = l.provider).to_string()
                } else {
                    t!("sozler.kaynak", ad = l.provider).to_string()
                };
                painter.text(pos2(x, y_end), Align2::LEFT_TOP, text, ds::small(), Color32::from_white_alpha((170.0 * edge(y_end + 8.0)) as u8));
            }
        }
        if !l.synced && following && now.playing {
            ds::tick(ui.ctx());
        }
        match clicked {
            // "Bu satır şimdi": sözler bu ana eşlenir (ikinci dokunuş hızı da bulur).
            Some((i, true)) => {
                let at = l.lines[i].0;
                let key = self.sync_key(&t.id);
                let first = self.lyric_sync(&key).anchor.is_none();
                self.lsync.tap(now.pos, at);
                // İlk dokunuş kaymayı sabitler; hızı ses bulsun (SoundCloud, ses inmişse; sözler
                // zaten sesten zamanlandıysa gerek yok).
                if first
                    && l.synced
                    && !l.heard
                    && t.source == Source::SoundCloud
                    && let Some(anchor) = self.lsync.anchor
                {
                    self.lsync.pending = Some(anchor);
                    self.engine.send(Cmd::AlignLyrics { id: t.id.clone(), anchor: Some(anchor), force: false });
                }
                self.save_lyric_sync();
                self.lv.tapped = Some((i, t_now));
                self.lv.touched = f64::NEG_INFINITY;
                if std::mem::take(&mut self.tip_lyric_tap) {
                    let _ = self.engine.db.set("ipucu_soz_esle", "1");
                }
            }
            Some((i, false)) => {
                let key = self.sync_key(&t.id);
                let at = self.lyric_sync(&key).unmap(l.lines[i].0);
                self.engine.send(Cmd::Seek(at));
                self.lv.touched = f64::NEG_INFINITY;
            }
            None => {}
        }
        if !following {
            self.back_to_song(ui, area, t_now);
        }
    }

    /// Elle kaydırınca altta beliren "Şarkıya dön" düğmesi.
    fn back_to_song(&mut self, ui: &egui::Ui, area: Rect, t_now: f64) {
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
            crate::ui::ds::tick(ui.ctx());
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((FOLLOW_AFTER - (t_now - self.lv.touched)).max(0.05)));
    }
}

/// Eşitleme hapındaki kısa durum: "+0,75 sn · 1,04×".
impl App {
    /// Sözü bulunamayan SoundCloud parçasında: sesten yazma önerisi ya da durumu.
    fn listen_offer(&mut self, ui: &mut egui::Ui, top: Pos2, width: f32, t: &Track) {
        use crate::transcribe::{Job, ModelState};
        let (model, job, auto) = self.listen_state(&t.id);
        let line = |ui: &mut egui::Ui, y: f32, text: &str| {
            kit::text_wrapped_centered(ui, pos2(top.x, y), text, ds::small(), ds::text2(), width, 3);
        };
        match (model, job) {
            (ModelState::Downloading(f), _) => {
                kit::text(ui, top, Align2::CENTER_CENTER, &t!("sozler.model_iniyor", n = (f * 100.0) as i32), ds::body(), ds::text(), width);
                let bar = Rect::from_center_size(top + vec2(0.0, 24.0), vec2(width.min(280.0), 4.0));
                ui.painter().rect_filled(bar, 2.0, Color32::from_white_alpha(40));
                ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * f.clamp(0.0, 1.0), bar.height())), 2.0, ds::green());
                let (_, r) = button::pill(ui, top + vec2(0.0, 52.0), Align2::CENTER_TOP, "sesten-dur", t!("sozler.durdur"), None);
                if r.clicked() {
                    self.engine.send(Cmd::CancelWhisper);
                }
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
            (ModelState::Ready, Some(Job::Working(p))) => {
                states::arc_spinner(ui, top - vec2(0.0, 2.0), 10.0, ds::text());
                kit::text(ui, top + vec2(0.0, 26.0), Align2::CENTER_CENTER, &t!("sozler.dinleniyor", n = p), ds::body(), ds::text(), width);
                line(ui, top.y + 50.0, t!("sozler.dinleme_aciklama"));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
            }
            (ModelState::Ready, Some(Job::Waiting)) => {
                states::arc_spinner(ui, top - vec2(0.0, 2.0), 10.0, ds::text());
                kit::text(ui, top + vec2(0.0, 26.0), Align2::CENTER_CENTER, t!("sozler.ses_bekleniyor"), ds::body(), ds::text(), width);
            }
            (ModelState::Ready, Some(Job::Done(crate::transcribe::Effect::Silent))) => {
                kit::text(ui, top, Align2::CENTER_CENTER, t!("sozler.duyulmadi"), ds::body(), ds::text2(), width);
            }
            (ModelState::Ready, Some(Job::Failed(e))) => {
                line(ui, top.y, &t!("sozler.dinlenemedi", hata = e));
                let (_, r) = button::pill(ui, top + vec2(0.0, 40.0), Align2::CENTER_TOP, "sesten-yeniden", t!("sozler.simdi_dinle"), Some(Icon::Microphone));
                if r.clicked() {
                    self.engine.send(Cmd::Listen(t.id.clone()));
                }
            }
            (ModelState::Ready, _) => {
                // Hazır ama kendiliğinden dinleme kapalı (ya da henüz başlamadı).
                let (_, r) = button::pill(ui, top, Align2::CENTER_TOP, "sesten-dinle", t!("sozler.sesten_yaz"), Some(Icon::Microphone));
                if r.clicked() {
                    self.engine.send(Cmd::Listen(t.id.clone()));
                }
                if !auto {
                    line(ui, top.y + 56.0, t!("sozler.kendiliginden_kapali"));
                }
            }
            (model, _) => {
                let (_, r) = button::pill(ui, top, Align2::CENTER_TOP, "sesten-indir", t!("sozler.eklenti_kur"), Some(Icon::Download));
                if r.clicked() {
                    self.engine.send(Cmd::DownloadWhisper { full: false });
                }
                let note = match model {
                    ModelState::Failed(e) => t!("sozler.model_hata", hata = e).to_string(),
                    _ => t!("sozler.sesten_aciklama").to_string(),
                };
                line(ui, top.y + 56.0, &note);
            }
        }
    }

    /// Söz menüsünde "Sesten söz": durum, şimdi dinle / modeli indir, kendiliğinden anahtarı.
    fn listen_menu(&mut self, ui: &mut egui::Ui, t: &Track) {
        use crate::transcribe::{Effect, Job, ModelState};
        crate::ui::kit::menu::heading(ui, t!("sozler.sesten_baslik"));
        let (model, job, auto) = self.listen_state(&t.id);
        let status = match (&model, &job) {
            (ModelState::Downloading(f), _) => Some(t!("sozler.model_iniyor", n = (f * 100.0) as i32).to_string()),
            (ModelState::Failed(e), _) => Some(t!("sozler.model_hata", hata = e).to_string()),
            (_, Some(Job::Working(p))) => Some(t!("sozler.dinleniyor", n = p).to_string()),
            (_, Some(Job::Waiting)) => Some(t!("sozler.ses_bekleniyor").to_string()),
            (_, Some(Job::Failed(e))) => Some(t!("sozler.dinlenemedi", hata = e).to_string()),
            (_, Some(Job::Done(Effect::Synced))) => Some(t!("sozler.sesle_eslendi").to_string()),
            (_, Some(Job::Done(Effect::Written))) => Some(t!("sozler.sesten_yazildi").to_string()),
            (_, Some(Job::Done(Effect::Replaced))) => Some(t!("sozler.yanlis_degisti").to_string()),
            (_, Some(Job::Done(Effect::Silent))) => Some(t!("sozler.duyulmadi").to_string()),
            (_, Some(Job::Done(Effect::Kept))) => Some(t!("sozler.dinlendi_dokunulmadi").to_string()),
            _ => None,
        };
        if let Some(text) = status {
            let w = if ui.is_sizing_pass() { 300.0 } else { ui.available_width() };
            let (r, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
            kit::text_wrapped(ui, pos2(r.left() + 12.0, r.top() + 2.0), &text, ds::small(), ds::text2(), r.width() - 24.0, 2);
        }
        match model {
            ModelState::Ready => {
                let busy = matches!(job, Some(Job::Working(_) | Job::Waiting));
                if !busy && crate::ui::kit::menu::item(ui, Icon::Microphone, t!("sozler.simdi_dinle")).clicked() {
                    self.engine.send(Cmd::Listen(t.id.clone()));
                    ui.close();
                }
                let full = self.engine.state.lock().unwrap().listen.full;
                if !full && crate::ui::kit::menu::item(ui, Icon::Download, t!("sozler.buyuk_model")).clicked() {
                    self.engine.send(Cmd::DownloadWhisper { full: true });
                }
                if crate::ui::kit::menu::item(ui, Icon::Trash, t!("sozler.eklenti_kaldir")).clicked() {
                    self.engine.send(Cmd::RemoveWhisper);
                    ui.close();
                }
            }
            ModelState::Downloading(_) => {
                if crate::ui::kit::menu::item(ui, Icon::Close, t!("sozler.durdur")).clicked() {
                    self.engine.send(Cmd::CancelWhisper);
                }
            }
            _ => {
                if crate::ui::kit::menu::item(ui, Icon::Download, t!("sozler.model_indir")).clicked() {
                    self.engine.send(Cmd::DownloadWhisper { full: false });
                }
            }
        }
        let w = if ui.is_sizing_pass() { 300.0 } else { ui.available_width() };
        let (r, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
        kit::text_wrapped(ui, pos2(r.left() + 12.0, r.center().y - 8.0), t!("sozler.kendiliginden"), ds::small(), ds::text(), r.width() - 80.0, 2);
        if button::toggle(ui, r.shrink2(vec2(12.0, 0.0)), "sesten-kendiliginden", auto) {
            self.engine.send(Cmd::SetListenAuto(!auto));
        }
    }

    /// Söz menüsünde "Sese otomatik eşle" ve durumu.
    fn auto_sync_item(&mut self, ui: &mut egui::Ui, t: &Track, auto: Option<Auto>) {
        let plain = auto.filter(|a| a.anchor.is_none());
        let fmt = |f: &crate::lyralign::Fit| format!("{:.3}× · {:+.2} sn", f.rate, f.offset_ms as f32 / 1000.0).replace('.', ",");
        let status = match plain.map(|a| a.state) {
            Some(AutoState::Working) => Some(t!("sozler.esleniyor").to_string()),
            Some(AutoState::Done(f)) => Some(t!("sozler.oto_sonuc", deger = fmt(&f)).to_string()),
            Some(AutoState::Unsure(f)) => Some(t!("sozler.oto_belirsiz", deger = fmt(&f)).to_string()),
            Some(AutoState::Failed) => Some(t!("sozler.oto_yok").to_string()),
            None => None,
        };
        let working = plain.is_some_and(|a| a.state == AutoState::Working);
        let active = self.lsync.from_audio.is_some() && !self.lsync.manual;
        if !working && !active && crate::ui::kit::menu::item(ui, Icon::Sparkle, t!("sozler.oto_esle")).clicked() {
            match plain.map(|a| (a.fp, a.state)) {
                // Bulunmuş: kullanıcının ayarı kalkınca kendiliğinden uygulanır.
                Some((_, AutoState::Done(_))) => {
                    self.lsync = LyricSync { track: self.lsync.track.clone(), ..Default::default() };
                    self.save_lyric_sync();
                }
                // Emin değil ama kullanıcı istedi: kayıtlı ayar olarak dene.
                Some((fp, AutoState::Unsure(f))) => {
                    self.lsync = LyricSync { track: self.lsync.track.clone(), offset: f.offset_ms, rate: f.rate, manual: true, from_audio: Some(fp), ..Default::default() };
                    self.save_lyric_sync();
                }
                other => {
                    self.lsync = LyricSync { track: self.lsync.track.clone(), ..Default::default() };
                    self.save_lyric_sync();
                    let force = matches!(other, Some((_, AutoState::Failed)));
                    self.engine.send(Cmd::AlignLyrics { id: t.id.clone(), anchor: None, force });
                }
            }
            ui.close();
        }
        if let Some(text) = status {
            let w = if ui.is_sizing_pass() { 300.0 } else { ui.available_width() };
            let (r, _) = ui.allocate_exact_size(vec2(w, 24.0), Sense::hover());
            kit::text(ui, pos2(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, &text, ds::small(), ds::text2(), r.width() - 24.0);
        }
    }
}

/// Hız kaydıracı (0,80–1,25×): sürükleyince ya da tıklayınca yeni hız; 1× işaretli.
fn rate_slider(ui: &mut egui::Ui, id: &str, rate: f32) -> Option<f32> {
    let w = if ui.is_sizing_pass() { 300.0 } else { ui.available_width() };
    let (r, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
    let track = Rect::from_min_max(pos2(r.left() + 16.0, r.center().y - 2.0), pos2(r.right() - 16.0, r.center().y + 2.0));
    let resp = ui.interact(track.expand2(vec2(8.0, 11.0)), ui.scope_id().with(id), Sense::click_and_drag()).on_hover_text(t!("sozler.hiz_kaydir"));
    let (lo, hi) = (*RATE_RANGE.start(), *RATE_RANGE.end());
    let x_of = |v: f32| track.left() + (v.clamp(lo, hi) - lo) / (hi - lo) * track.width();
    let p = ui.painter();
    p.rect_filled(track, 2.0, ds::hover());
    let one = x_of(1.0);
    p.line_segment([pos2(one, track.top() - 5.0), pos2(one, track.bottom() + 5.0)], egui::Stroke::new(1.5, ds::text3()));
    let (a, b) = if rate >= 1.0 { (one, x_of(rate)) } else { (x_of(rate), one) };
    p.rect_filled(Rect::from_min_max(pos2(a, track.top()), pos2(b, track.bottom())), 2.0, ds::green());
    let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.dragged(), ds::FAST);
    p.circle_filled(pos2(x_of(rate), track.center().y), 6.0 + 2.0 * hv, ds::text());
    let pointer = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked())?;
    let v = lo + ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0) * (hi - lo);
    // 1×'e yakınsa oraya yapışır.
    let v = if (v - 1.0).abs() < 0.004 { 1.0 } else { (v * 1000.0).round() / 1000.0 };
    ((v - rate).abs() >= 0.0005).then_some(v)
}

fn sync_label(s: &LyricSync) -> String {
    let mut parts = Vec::new();
    if s.offset != 0 {
        parts.push(format!("{:+.2} sn", s.offset as f32 / 1000.0).replace('.', ","));
    }
    if (s.rate - 1.0).abs() >= 0.0005 {
        let r = format!("{:.3}", s.rate);
        parts.push(format!("{}×", r.trim_end_matches('0').trim_end_matches('.')).replace('.', ","));
    }
    parts.join(" · ")
}

/// Söz kaynakları aranırken menüdeki satır.
fn source_loading(ui: &mut egui::Ui) {
    let w = if ui.is_sizing_pass() { 300.0 } else { ui.available_width() };
    let (r, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
    states::arc_spinner(ui, pos2(r.left() + 22.0, r.center().y), 8.0, ds::text2());
    kit::text(ui, pos2(r.left() + 40.0, r.center().y), Align2::LEFT_CENTER, t!("sozler.kaynaklar_araniyor"), ds::small(), ds::text2(), r.width() - 52.0);
    crate::ui::ds::tick(ui.ctx());
}

/// Kaynak satırı: sağlayıcı adı, altında türü (zamanlı, kelime kelime, zamansız); seçili olanda tik.
fn source_row(ui: &mut egui::Ui, id: impl egui::AsIdSalt, name: &str, kind: &str, current: bool) -> egui::Response {
    let w = if ui.is_sizing_pass() { 300.0 } else { ui.available_width() };
    let (r, _) = ui.allocate_exact_size(vec2(w, 44.0), Sense::hover());
    let resp = kit::click(ui, r, id, name);
    let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
    if hv > 0.0 {
        ui.painter().rect_filled(r.shrink2(vec2(4.0, 1.0)), ds::r_s(), ds::hover().gamma_multiply(hv));
    }
    icons::paint_at(ui.painter(), pos2(r.left() + 22.0, r.center().y), 16.0, if current { Icon::Check } else { Icon::Lyrics }, if current { ds::green() } else { ds::text2() });
    kit::text(ui, pos2(r.left() + 40.0, r.center().y - 8.0), Align2::LEFT_CENTER, name, ds::body(), ds::text(), r.width() - 52.0);
    kit::text(ui, pos2(r.left() + 40.0, r.center().y + 10.0), Align2::LEFT_CENTER, kind, ds::small(), ds::text2(), r.width() - 52.0);
    resp
}

/// Menüde "ad   − değer +" satırı. −1/0/+1 döner.
fn step_row(ui: &mut egui::Ui, id: &str, label: &str, value: &str, names: (&str, &str)) -> i8 {
    let w = if ui.is_sizing_pass() { 300.0 } else { ui.available_width() };
    let (r, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
    kit::text(ui, pos2(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, label, ds::body(), ds::text(), 120.0);
    let plus = Rect::from_center_size(pos2(r.right() - 22.0, r.center().y), Vec2::splat(28.0));
    let minus = Rect::from_center_size(pos2(plus.left() - 76.0, r.center().y), Vec2::splat(28.0));
    kit::text(ui, pos2((minus.right() + plus.left()) / 2.0, r.center().y), Align2::CENTER_CENTER, value, crate::fonts::bold(13.0), ds::text(), 70.0);
    let mut out = 0;
    for (rect, d, name) in [(minus, -1i8, names.0), (plus, 1, names.1)] {
        let resp = kit::click(ui, rect, (id, d), name);
        let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
        ui.painter().circle_filled(rect.center(), 14.0, ds::mix(ds::hover(), ds::text3(), 0.35 * hv));
        icons::paint_at(ui.painter(), rect.center(), 13.0, if d < 0 { Icon::Minus } else { Icon::Plus }, ds::text());
        if resp.on_hover_text(name).clicked() {
            out = d;
        }
    }
    out
}

/// Elle zamanlama başlığı: küçük adım etiketi, kalın başlık, ne yapılacağını anlatan metin.
/// Dönen: altındaki ilk boş y.
fn tap_heading(ui: &egui::Ui, top: Pos2, w: f32, step: &str, title: &str, hint: &str) -> f32 {
    let mut y = top.y;
    kit::text(ui, pos2(top.x, y), Align2::CENTER_TOP, &crate::i18n::upper(step), ds::tiny(), ds::green(), w);
    y += 18.0;
    y += kit::text_wrapped_centered(ui, pos2(top.x, y), title, crate::fonts::bold(if ds::phone() { 20.0 } else { 22.0 }), ds::text(), w, 2) + ds::S1;
    y + kit::text_wrapped_centered(ui, pos2(top.x, y), hint, ds::body(), ds::text2(), w - 24.0, 4) + ds::S4
}

/// İnce ilerleme çubuğu ve "3 / 24"; dönen: altı.
fn tap_progress(ui: &egui::Ui, top: Pos2, w: f32, done: usize, total: usize) -> f32 {
    let bar = Rect::from_center_size(pos2(top.x, top.y + 3.0), vec2(w, 4.0));
    ui.painter().rect_filled(bar, 2.0, kit::with_alpha(ds::text(), 28));
    let k = (done as f32 / total.max(1) as f32).clamp(0.0, 1.0);
    ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * k, bar.height())), 2.0, ds::green());
    kit::text(ui, pos2(top.x, bar.bottom() + 6.0), Align2::CENTER_TOP, &format!("{done} / {total}"), ds::time(), ds::text2(), w);
    bar.bottom() + 24.0
}

/// Satırın üstündeki küçük büyük harfli etiket ("ŞU AN", "SIRADAKİ"); dönen: kapladığı yükseklik.
fn tap_caption(ui: &egui::Ui, top: Pos2, text: &str, color: Color32) -> f32 {
    kit::text(ui, top, Align2::CENTER_TOP, &crate::i18n::upper(text), ds::tiny(), color, 400.0);
    20.0
}

/// Kritik sönümlü yay adımı; hâlâ hareket ediyorsa true.
fn spring(x: &mut f32, v: &mut f32, target: f32, omega: f32, dt: f32, instant: bool) -> bool {
    let d = *x - target;
    if instant || (d.abs() < 0.3 && v.abs() < 2.0) {
        *x = target;
        *v = 0.0;
        return false;
    }
    // Kapalı çözüm (ζ = 1): büyük adımlarda da kararlı.
    let e = (-omega * dt).exp();
    let c = *v + omega * d;
    *x = target + (d + c * dt) * e;
    *v = (c - omega * (d + c * dt)) * e;
    true
}

/// Satırın çizim ayarları: `chars` o ana dek söylenen karakter (kesirli; ∞ = hepsi), `soft`
/// kesimin yumuşak kenarı (px), `lit`/`dim` parlaklıklar, `lift` söylenen kelimenin yükselişi,
/// `glow` o an söylenen kelimenin parıltısı (0..1). `color` yazının rengi (parlaklık onun
/// opaklığıdır), `scale` satırın sol üstten büyüklüğü, `blur` odak dışı bulanıklık (pt),
/// `enter` satırın girişi (0 → 1): sıralar arka arkaya, aşağıdan yaylanarak ve bulanıktan
/// netleşerek gelir.
#[derive(Clone, Copy)]
pub(crate) struct Fill {
    pub chars: f32,
    pub soft: f32,
    pub lit: f32,
    pub dim: f32,
    pub lift: f32,
    pub glow: f32,
    pub color: Color32,
    pub scale: f32,
    pub blur: f32,
    pub enter: f32,
}

impl Fill {
    /// Bütün satır aynı parlaklıkta (söylenmiyor).
    pub(crate) fn flat(lit: f32) -> Self {
        Self { chars: f32::INFINITY, soft: 0.0, lit, dim: lit, lift: 0.0, glow: 0.0, color: Color32::WHITE, scale: 1.0, blur: 0.0, enter: 1.0 }
    }
}

/// Hafif taşmalı yay eğrisi (0 → 1): girişte satır yerine "oturur".
fn ease_back(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0) - 1.0;
    let s = 1.25;
    1.0 + k * k * ((s + 1.0) * k + s)
}

/// Satırı tek ağ olarak çiz. Her glif yazı atlasındaki karesiyle eklenir; renk köşe başına
/// (yumuşak kesim, alanın kenarında sönme), yükseliş kelime başına. Bulanıklık glifin çevresine
/// halka hâlinde konan soluk kopyalarla (gerçek bulanıklık her karede ekran kartında ayrı bir
/// geçiş isterdi; birkaç pikselde göz farkı ayırmıyor).
pub(crate) fn paint_line(p: &egui::Painter, g: &egui::Galley, origin: Pos2, atlas: [usize; 2], f: &Fill, edge: &dyn Fn(Pos2) -> f32) {
    let ppp = p.pixels_per_point();
    let origin = pos2((origin.x * ppp).round() / ppp, (origin.y * ppp).round() / ppp);
    let uv = vec2(1.0 / atlas[0].max(1) as f32, 1.0 / atlas[1].max(1) as f32);
    let sweep = f.chars.is_finite();
    let sc = f.scale;
    // Kelimeler (genel glif sırasıyla [baş, son)) ve kesimin x'i (söylenen karakterin glif konumu).
    let mut words: Vec<(usize, usize)> = Vec::new();
    let mut cut: Option<(usize, f32)> = None;
    let mut gi = 0usize;
    let mut start: Option<usize> = None;
    for (ri, row) in g.rows.iter().enumerate() {
        let n = row.row.glyphs.len();
        for (k, gl) in row.row.glyphs.iter().enumerate() {
            match (gl.chr.is_whitespace(), start) {
                (false, None) => start = Some(gi + k),
                (true, Some(s0)) => {
                    words.push((s0, gi + k));
                    start = None;
                }
                _ => {}
            }
        }
        if sweep && cut.is_none() && (f.chars < (gi + n) as f32 || ri + 1 == g.rows.len()) {
            let local = (f.chars - gi as f32).clamp(0.0, n as f32);
            let k = local.floor() as usize;
            let gx = |k: usize| row.row.glyphs.get(k).map_or(row.row.size.x, |gl| gl.pos.x);
            cut = Some((ri, row.pos.x + egui::lerp(gx(k)..=gx(k + 1), local.fract())));
        }
        gi += n;
    }
    if let Some(s0) = start {
        words.push((s0, gi));
    }
    // Kesim galeri koordinatında (ölçekten bağımsız): `lx` glifin galerideki x'i.
    let shade = |ri: usize, lx: f32| -> f32 {
        let lit = match cut {
            None => 1.0,
            Some((cr, _)) if ri < cr => 1.0,
            Some((cr, _)) if ri > cr => 0.0,
            Some((_, cx)) if f.soft <= 0.0 => (lx <= cx) as u8 as f32,
            Some((_, cx)) => ((cx - lx) / f.soft + 0.5).clamp(0.0, 1.0),
        };
        egui::lerp(f.dim..=f.lit, lit)
    };
    let tint = |a: f32| f.color.gamma_multiply(a.clamp(0.0, 1.0));
    let rows = g.rows.len().max(1) as f32;
    let mut mesh = egui::Mesh::with_texture(egui::TextureId::default());
    let mut halo = egui::Mesh::with_texture(egui::TextureId::default());
    let quad_idx = |m: &mut egui::Mesh, i0: u32| m.indices.extend_from_slice(&[i0, i0 + 1, i0 + 2, i0 + 2, i0 + 1, i0 + 3]);
    let mut gi = 0usize;
    let mut wi = 0usize;
    for (ri, row) in g.rows.iter().enumerate() {
        // Giriş: her sıra bir öncekinden biraz sonra başlar.
        let (dy, ea, eb) = if f.enter >= 1.0 {
            (0.0, 1.0, 0.0)
        } else {
            let lag = 0.18 * ri as f32 / (rows - 1.0).max(1.0);
            let k = ((f.enter - lag) / (1.0 - lag).max(0.01)).clamp(0.0, 1.0);
            let e = 1.0 - (1.0 - k).powi(3);
            ((1.0 - ease_back(k)) * 20.0, e, (1.0 - e) * 4.0)
        };
        let blur = f.blur + eb;
        let verts = &row.row.visuals.mesh.vertices;
        let base = origin + (row.pos.to_vec2() * sc) + vec2(0.0, dy);
        for (k, gl) in row.row.glyphs.iter().enumerate() {
            let idx = gi + k;
            while wi < words.len() && words[wi].1 <= idx {
                wi += 1;
            }
            if gl.uv_rect.is_nothing() || gl.chr.is_whitespace() {
                continue;
            }
            let v0 = gl.first_vertex as usize;
            let Some(quad) = verts.get(v0..v0 + 4) else {
                continue;
            };
            // Kelimenin söylenme oranı: yükseliş kelime söylendikçe, parıltı yalnız çalan kelimede.
            let (ws, we) = words.get(wi).copied().unwrap_or((idx, idx + 1));
            let word_k = if sweep { ((f.chars - ws as f32) / (we - ws).max(1) as f32).clamp(0.0, 1.0) } else { 0.0 };
            let lift = f.lift * cubic_out(word_k);
            let lx = row.pos.x + (quad[0].pos.x + quad[3].pos.x) / 2.0;
            let a = shade(ri, lx) * ea;
            // Odak dışı: çekirdek söner, ışığı çevresine dağılır.
            let core = if blur > 0.2 { 1.0 - 0.55 * (blur / 3.0).min(1.0) } else { 1.0 };
            let i0 = mesh.vertices.len() as u32;
            for v in quad {
                let pos = base + v.pos.to_vec2() * sc - vec2(0.0, lift);
                mesh.vertices.push(Vertex { pos, uv: pos2(v.uv.x * uv.x, v.uv.y * uv.y), color: tint(a * core * edge(pos)) });
            }
            quad_idx(&mut mesh, i0);
            if blur > 0.2 {
                for t in 0..6 {
                    let ang = t as f32 * std::f32::consts::TAU / 6.0 + 0.3;
                    let off = vec2(ang.cos(), ang.sin()) * blur;
                    let h0 = halo.vertices.len() as u32;
                    for v in quad {
                        let pos = base + v.pos.to_vec2() * sc - vec2(0.0, lift) + off;
                        halo.vertices.push(Vertex { pos, uv: pos2(v.uv.x * uv.x, v.uv.y * uv.y), color: tint(a * 0.16 * edge(pos)) });
                    }
                    quad_idx(&mut halo, h0);
                }
            }
            // Parıltı: glifin merkezinden büyütülmüş iki soluk kopya (bulanık ışık gibi durur).
            let glowing = if sweep { word_k > 0.0 && word_k < 1.0 } else { true };
            if f.glow > 0.01 && glowing {
                let c = (quad[0].pos + quad[3].pos.to_vec2()) / 2.0;
                for (scale, alpha) in [(1.14f32, 0.17f32), (1.34, 0.07)] {
                    let h0 = halo.vertices.len() as u32;
                    for v in quad {
                        let pos = base + (c + (v.pos - c) * scale).to_vec2() * sc - vec2(0.0, lift);
                        halo.vertices.push(Vertex { pos, uv: pos2(v.uv.x * uv.x, v.uv.y * uv.y), color: tint(alpha * f.glow * f.lit * ea * edge(pos)) });
                    }
                    quad_idx(&mut halo, h0);
                }
            }
        }
        gi += row.row.glyphs.len();
    }
    if !halo.is_empty() {
        p.add(egui::Shape::mesh(halo));
    }
    p.add(egui::Shape::mesh(mesh));
}

/// Şu an çalan satır (zamanlı sözlerde).
pub(crate) fn current_line(l: &Lyrics, pos: u64) -> Option<usize> {
    l.lines.iter().rposition(|(at, _)| *at <= pos)
}

/// Kelime zamanlı satırda o ana dek söylenen karakter sayısı (kesirli), çalan kelimenin
/// dolma oranı ve süresi (ms). Kelime zamanı yoksa `None` (bütün satır birden yanar).
fn sung_chars(l: &Lyrics, i: usize, pos: u64) -> Option<(f32, f32, u64)> {
    let words = l.words.get(i).filter(|w| !w.is_empty())?;
    let text = l.lines[i].1.trim();
    // Kelime konumları satırın kırpılmamış metnine göre; baştaki boşluk kadar kaydır.
    let lead = l.lines[i].1.chars().take_while(|c| c.is_whitespace()).count() as f32;
    let chars = text.chars().count() as f32;
    let Some(k) = words.iter().rposition(|(at, _)| *at <= pos) else {
        return Some((0.0, 0.0, 0));
    };
    let (at, c0) = words[k];
    let line_end = l.lines.get(i + 1).map_or(at + 1500, |x| x.0);
    let (next_at, c1) = words.get(k + 1).copied().unwrap_or((at.saturating_add(900).min(line_end).max(at + 200), (chars + lead) as u16));
    let f = ((pos - at) as f32 / next_at.saturating_sub(at).max(1) as f32).clamp(0.0, 1.0);
    let sung = (c0 as f32 + f * (c1 as f32 - c0 as f32) - lead).clamp(0.0, chars);
    Some((sung, f, next_at.saturating_sub(at)))
}

/// Çalan satırın dolma oranı (0..1; önizleme ve mini oynatıcı için). Kelime zamanları varsa
/// kelimeden kelimeye; yoksa satır hemen (çeyrek saniyede) yanar.
pub(crate) fn line_progress(l: &Lyrics, i: usize, pos: u64) -> f32 {
    let chars = l.lines[i].1.trim().chars().count().max(1) as f32;
    if let Some((sung, _, _)) = sung_chars(l, i, pos) {
        return (sung / chars).clamp(0.0, 1.0);
    }
    ((pos.saturating_sub(l.lines[i].0)) as f32 / 250.0).clamp(0.0, 1.0)
}

/// Önizleme ve mini oynatıcıdaki satır süpürmesi: kelime zamanları varsa kelimeden kelimeye;
/// yoksa satırın süresine yayılan tahmin (konuşma hızıyla sınırlı: uzun arada süpürme erken
/// biter, satır boyunca beklemez). Süpürme hiçbir zaman kelime zamansız sözde "atlamaz".
pub(crate) fn line_sweep(l: &Lyrics, i: usize, pos: u64) -> f32 {
    let chars = l.lines[i].1.trim().chars().count().max(1) as f32;
    if let Some((sung, _, _)) = sung_chars(l, i, pos) {
        return (sung / chars).clamp(0.0, 1.0);
    }
    let start = l.lines[i].0;
    let gap = l.lines.get(i + 1).map_or(4000, |n| n.0.saturating_sub(start)) as f32;
    let dur = (gap * 0.88).min(chars * 85.0 + 350.0).max(300.0);
    let f = (pos.saturating_sub(start) as f32 / dur).clamp(0.0, 1.0);
    // Hafif yumuşak başlangıç: ilk hece hemen yanmaz.
    f * f * (3.0 - 2.0 * f) * 0.35 + f * 0.65
}

/// Enstrümantal aranın ilerlemesi (noktalar sırayla dolar).
fn gap_progress(l: &Lyrics, i: usize, pos: u64) -> f32 {
    let start = l.lines[i].0;
    let end = l.lines.get(i + 1).map_or(start + 5000, |x| x.0);
    (pos.saturating_sub(start) as f32 / end.saturating_sub(start).max(1) as f32).clamp(0.0, 1.0)
}

/// Enstrümantal ara için nefes alan üç nokta: `prog` ilerledikçe sırayla dolar, grup hafifçe
/// büyüyüp küçülür; ara bitmeden hemen önce noktalar söner (Apple Music'teki gibi).
fn breathing_dots(p: &egui::Painter, left: Pos2, r: f32, alpha: f32, prog: f32, animate: bool, t: f64) {
    let out = if prog > 0.9 { 1.0 - (prog - 0.9) / 0.1 } else { 1.0 };
    let breathe = if animate { 1.0 + 0.1 * (t as f32 * 2.4).sin() } else { 1.0 };
    let s = breathe * (0.6 + 0.4 * out);
    for k in 0..3 {
        let on = ((prog * 3.0) - k as f32).clamp(0.0, 1.0);
        let c = Color32::from_white_alpha((255.0 * alpha * out.max(0.0) * (0.3 + 0.7 * on)) as u8);
        p.circle_filled(left + vec2((k as f32 * 3.0 + 1.0) * r * s, 0.0), r * s, c);
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    fn lyr(lines: &[(u64, &str)]) -> Lyrics {
        Lyrics { synced: true, lines: lines.iter().map(|(a, s)| (*a, s.to_string())).collect(), ..Default::default() }
    }

    #[test]
    fn line_synced_lights_whole_line_quickly() {
        let l = lyr(&[(1000, "kısa satır"), (2500, "sonraki")]);
        assert_eq!(line_progress(&l, 0, 1000), 0.0);
        assert_eq!(line_progress(&l, 0, 1300), 1.0, "satır zamanlı sözde süpürme yok, satır hemen yanar");
        assert_eq!(current_line(&l, 999), None);
        assert_eq!(current_line(&l, 2600), Some(1));
    }

    #[test]
    fn word_timings_drive_progress() {
        let mut l = lyr(&[(0, "Bir iki üç")]);
        l.words = vec![vec![(0, 0), (1000, 4), (2000, 8)]];
        let p = line_progress(&l, 0, 1000);
        assert!((p - 0.4).abs() < 0.01, "ikinci kelimenin başında %40: {p}");
        assert!((line_progress(&l, 0, 2900) - 1.0).abs() < 0.01);
        assert_eq!(sung_chars(&l, 0, 1500).map(|s| s.1), Some(0.5));
        assert_eq!(sung_chars(&l, 0, 1500).map(|s| s.2), Some(1000));
    }

    #[test]
    fn sync_maps_both_ways() {
        let s = LyricSync { offset: 1500, rate: 1.25, ..Default::default() };
        assert_eq!(s.map(10_000), 14_375);
        assert_eq!(s.unmap(14_375), 10_000);
        assert_eq!(LyricSync::default().map(1234), 1234);
    }

    #[test]
    fn one_tap_sets_offset_two_taps_find_tempo() {
        let mut s = LyricSync::default();
        // Söz kaydı 1,2 kat hızlı bir yüklemeye ait: söz anı = konum × 1,2 (+ kayma yok).
        s.tap(10_000 + REACTION_MS, 12_000);
        assert_eq!(s.map(10_000), 12_000, "ilk dokunuş o anı satıra eşler");
        s.tap(40_000 + REACTION_MS, 48_000);
        assert!((s.rate - 1.2).abs() < 0.002, "iki dokunuş hızı bulur: {}", s.rate);
        assert!(s.map(40_000).abs_diff(48_000) <= 2);
        assert!(s.map(10_000).abs_diff(12_000) <= 2, "ilk nokta da tutmalı");
        // Saçma ikinci dokunuş (geri sarılmış) hızı bozmaz.
        let before = s.rate;
        s.tap(20_000, 90_000);
        assert_eq!(s.rate, before);
    }

    #[test]
    fn rate_change_keeps_current_line_in_place() {
        let mut s = LyricSync::default();
        let at = s.map(60_000);
        s.set_rate(1.1, 60_000);
        assert!(s.map(60_000).abs_diff(at) <= 1);
        assert!((s.rate - 1.1).abs() < 0.001);
    }

    #[test]
    fn spring_settles_without_overshoot() {
        let (mut x, mut v) = (0.0, 0.0);
        let mut max = 0.0f32;
        for _ in 0..120 {
            spring(&mut x, &mut v, 100.0, 9.0, 1.0 / 60.0, false);
            max = max.max(x);
        }
        assert!((x - 100.0).abs() < 0.5, "oturmalı: {x}");
        assert!(max <= 100.0 + 0.01, "taşmamalı: {max}");
    }
}
