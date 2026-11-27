//! Listelerin sıralaması: başlıktaki "Sırala" düğmesi ve açılan panel (telefonda alttan sayfa).
//!
//! Panel her ölçütü simgesi ve ne yaptığını anlatan kısa bir satırla gösterir; seçili ölçütün
//! yönü ayrı bir iki parçalı seçiciyle değişir (önceden yön, aynı seçeneğe yeniden tıklayınca
//! gizlice dönüyordu). "Listenin sırası" listenin kendi sırasıdır; sürüklenebilen listelerde
//! nasıl sürükleneceği de orada yazar. Sıralama listeye kayıtlıdır (kv `liste_sira:<anahtar>`).
//!
//! Karşılaştırma insan gibi: büyük/küçük harf ve baştaki noktalama yok sayılır, "The" atlanır,
//! sayılar doğal sırada (2 < 10), Türkçe harfler alfabedeki yerinde (c < ç < d, ı < i). Boş
//! değerler (albümü olmayan, hiç dinlenmemiş) yön ne olursa olsun sonda kalır.

use std::{cmp::Ordering, collections::HashMap, sync::Arc};

use eframe::egui::{self, Align2, Color32, Rect, Sense, Stroke, pos2, vec2};

use crate::{
    icons::{self, Icon},
    model::Track,
    ui::{
        App, ds,
        kit::{self, galley, label, track::SortCol},
    },
};

/// Dinleme özetleri (parça kimliği → kaç kez, en son ne zaman): "en çok / son dinlediğin".
pub(crate) type ListenStats = Arc<HashMap<String, (u64, i64)>>;

/// Listenin kendi sırası nasıl değişir (panelde "Listenin sırası"nın altında yazar).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Drag {
    /// Sürüklenemez: kaynağındaki sırayla.
    No,
    /// Soundify listesi: sürükleme listenin kendisini değiştirir.
    Soundify,
    /// Kendi Spotify listen: sürükleme Spotify'a da yazılır.
    Spotify,
    /// Salt okunur liste: sürükleme yerel özel sıra verir (`custom` kayıtlıysa var).
    Custom { saved: bool },
}

/// Panelin bağlamı: hangi ölçütler anlamlı, liste nasıl sürüklenir.
pub(crate) struct SortCtx {
    /// Parçaların eklenme tarihi var (beğeniler, playlist'ler).
    pub added: bool,
    /// Parçalar farklı albümlerden (albüm sayfasında albüme göre sıralamak anlamsız).
    pub album: bool,
    pub drag: Drag,
}

/// Panelde sırasıyla gösterilen ölçütler.
const COLS: [SortCol; 7] = [SortCol::Title, SortCol::Artist, SortCol::Album, SortCol::Added, SortCol::Duration, SortCol::Plays, SortCol::Recent];

/// İlk seçildiğinde yön: adlar A→Z, sayılar ve tarihler çoktan/yeniden başlar.
pub(crate) fn default_asc(c: SortCol) -> bool {
    matches!(c, SortCol::Title | SortCol::Artist | SortCol::Album)
}

pub(crate) fn col_label(c: SortCol) -> &'static str {
    match c {
        SortCol::Title => t!("sirala.baslik"),
        SortCol::Artist => t!("sirala.sanatci"),
        SortCol::Album => t!("sirala.album"),
        SortCol::Added => t!("sirala.eklenme"),
        SortCol::Duration => t!("sirala.sure"),
        SortCol::Plays => t!("sirala.cok_dinlenen"),
        SortCol::Recent => t!("sirala.son_dinlenen"),
    }
}

fn col_hint(c: SortCol) -> &'static str {
    match c {
        SortCol::Title => t!("sirala.ipucu_baslik"),
        SortCol::Artist => t!("sirala.ipucu_sanatci"),
        SortCol::Album => t!("sirala.ipucu_album"),
        SortCol::Added => t!("sirala.ipucu_eklenme"),
        SortCol::Duration => t!("sirala.ipucu_sure"),
        SortCol::Plays => t!("sirala.ipucu_cok"),
        SortCol::Recent => t!("sirala.ipucu_son"),
    }
}

fn col_icon(c: SortCol) -> Icon {
    match c {
        SortCol::Title => Icon::Note,
        SortCol::Artist => Icon::User,
        SortCol::Album => Icon::Disc,
        SortCol::Added => Icon::Calendar,
        SortCol::Duration => Icon::Timer,
        SortCol::Plays => Icon::Trophy,
        SortCol::Recent => Icon::History,
    }
}

/// Yönün adı (panelde, seçili ölçütün altında ve yön seçicide).
pub(crate) fn dir_label(c: SortCol, asc: bool) -> &'static str {
    match (c, asc) {
        (SortCol::Title | SortCol::Artist | SortCol::Album, true) => t!("sirala.a_z"),
        (SortCol::Title | SortCol::Artist | SortCol::Album, false) => t!("sirala.z_a"),
        (SortCol::Added | SortCol::Recent, true) => t!("sirala.eskiden"),
        (SortCol::Added | SortCol::Recent, false) => t!("sirala.yeniden"),
        (SortCol::Duration, true) => t!("sirala.kisadan"),
        (SortCol::Duration, false) => t!("sirala.uzundan"),
        (SortCol::Plays, true) => t!("sirala.azdan"),
        (SortCol::Plays, false) => t!("sirala.coktan"),
    }
}

/// Düğmedeki kısa yön ("Sanatçı · Z → A", "Eklenme tarihi · Yeni önce").
fn dir_short(c: SortCol, asc: bool) -> &'static str {
    match (c, asc) {
        (SortCol::Title | SortCol::Artist | SortCol::Album, _) => dir_label(c, asc),
        (SortCol::Added | SortCol::Recent, true) => t!("sirala.eski_once"),
        (SortCol::Added | SortCol::Recent, false) => t!("sirala.yeni_once"),
        (SortCol::Duration, true) => t!("sirala.kisa_once"),
        (SortCol::Duration, false) => t!("sirala.uzun_once"),
        (SortCol::Plays, true) => t!("sirala.az_once"),
        (SortCol::Plays, false) => t!("sirala.cok_once"),
    }
}

/// Kayıttaki adı (kv `liste_sira:<anahtar>` = "<ad>:a|d").
pub(crate) fn col_key(c: SortCol) -> &'static str {
    match c {
        SortCol::Title => "baslik",
        SortCol::Artist => "sanatci",
        SortCol::Album => "album",
        SortCol::Added => "eklenme",
        SortCol::Duration => "sure",
        SortCol::Plays => "dinlenme",
        SortCol::Recent => "son",
    }
}

pub(crate) fn col_from_key(k: &str) -> Option<SortCol> {
    COLS.into_iter().find(|c| col_key(*c) == k)
}

/// Bu ölçüt dinleme özetine mi bakıyor.
pub(crate) fn needs_stats(c: SortCol) -> bool {
    matches!(c, SortCol::Plays | SortCol::Recent)
}

/// Harfin alfabedeki ağırlığı: Türkçe harfler kendi yerinde, aksanlılar temel harfiyle.
fn weight(c: char) -> u32 {
    let base = |b: char| b as u32 * 4;
    match c {
        'ç' => base('c') + 2,
        'ğ' => base('g') + 2,
        'ı' => base('i') - 2,
        'ö' => base('o') + 2,
        'ş' => base('s') + 2,
        'ü' => base('u') + 2,
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => base('a') + 1,
        'é' | 'è' | 'ê' | 'ë' => base('e') + 1,
        'í' | 'ì' | 'î' | 'ï' => base('i') + 1,
        'ó' | 'ò' | 'ô' | 'õ' => base('o') + 1,
        'ú' | 'ù' | 'û' => base('u') + 1,
        'ñ' => base('n') + 1,
        c => base(c),
    }
}

/// Karşılaştırılacak biçim: küçük harf, baştaki noktalama/boşluk ve "The " atılmış.
pub(crate) fn fold(s: &str) -> Vec<char> {
    let s = s.trim_start_matches(|c: char| !c.is_alphanumeric());
    let lower: String = s.chars().flat_map(|c| if c == 'İ' { "i".chars().collect::<Vec<_>>() } else { c.to_lowercase().collect() }).collect();
    let body = lower.strip_prefix("the ").filter(|r| !r.trim().is_empty()).unwrap_or(&lower);
    body.chars().collect()
}

/// Doğal karşılaştırma: rakam dizileri sayı olarak (Parça 2 < Parça 10).
pub(crate) fn natural(a: &[char], b: &[char]) -> Ordering {
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let (si, sj) = (i, j);
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let na: String = a[si..i].iter().collect::<String>().trim_start_matches('0').to_string();
            let nb: String = b[sj..j].iter().collect::<String>().trim_start_matches('0').to_string();
            let o = na.len().cmp(&nb.len()).then_with(|| na.cmp(&nb));
            if o != Ordering::Equal {
                return o;
            }
            continue;
        }
        let o = weight(a[i]).cmp(&weight(b[j]));
        if o != Ordering::Equal {
            return o;
        }
        i += 1;
        j += 1;
    }
    (a.len() - i).cmp(&(b.len() - j))
}

/// `rows`'u (parça indeksleri) sırala. Boş değerler yönden bağımsız sonda; eşitlikte ikinci
/// ölçütler (sanatçıda albüm ve şarkı adı), en sonda listenin kendi sırası.
pub(crate) fn sort_rows(rows: &mut [usize], tracks: &[Track], col: SortCol, asc: bool, stats: Option<&HashMap<String, (u64, i64)>>) {
    let dir = |o: Ordering| if asc { o } else { o.reverse() };
    match col {
        SortCol::Title | SortCol::Artist | SortCol::Album => {
            // Katlanmış adlar bir kez hesaplanır (her karşılaştırmada değil).
            let key = |t: &Track| -> [Vec<char>; 3] {
                match col {
                    SortCol::Title => [fold(&t.title), fold(&t.artist), Vec::new()],
                    SortCol::Artist => [fold(&t.artist), fold(&t.album), fold(&t.title)],
                    _ => [fold(&t.album), fold(&t.artist), Vec::new()],
                }
            };
            let keys: HashMap<usize, [Vec<char>; 3]> = rows.iter().map(|&i| (i, key(&tracks[i]))).collect();
            rows.sort_by(|a, b| {
                let (x, y) = (&keys[a], &keys[b]);
                // Albümsüz parçalar sonda.
                let empty = x[0].is_empty().cmp(&y[0].is_empty());
                empty.then_with(|| dir(natural(&x[0], &y[0])).then_with(|| natural(&x[1], &y[1])).then_with(|| natural(&x[2], &y[2]))).then(a.cmp(b))
            });
        }
        SortCol::Added => rows.sort_by(|&a, &b| {
            let (x, y) = (tracks[a].added_at.unwrap_or(0), tracks[b].added_at.unwrap_or(0));
            (x == 0).cmp(&(y == 0)).then_with(|| dir(x.cmp(&y))).then(a.cmp(&b))
        }),
        SortCol::Duration => rows.sort_by(|&a, &b| {
            let (x, y) = (tracks[a].duration_ms, tracks[b].duration_ms);
            (x == 0).cmp(&(y == 0)).then_with(|| dir(x.cmp(&y))).then(a.cmp(&b))
        }),
        SortCol::Plays | SortCol::Recent => {
            let get = |i: usize| stats.and_then(|s| s.get(&tracks[i].id)).copied().unwrap_or((0, 0));
            rows.sort_by(|&a, &b| {
                let ((na, la), (nb, lb)) = (get(a), get(b));
                let (x, y, tx, ty) = if col == SortCol::Plays { (na as i64, nb as i64, la, lb) } else { (la, lb, na as i64, nb as i64) };
                (x == 0).cmp(&(y == 0)).then_with(|| dir(x.cmp(&y))).then_with(|| ty.cmp(&tx)).then(a.cmp(&b))
            });
        }
    }
}

impl App {
    /// Dinleme özetini (gerekiyorsa) yükle: "en çok / son dinlediğin" seçiliyken, liste başına
    /// bir kez. Seçim değişince bırakılır.
    pub(crate) fn ensure_listen_stats(&mut self) {
        let want = self.sort.is_some_and(|(c, _)| needs_stats(c));
        if !want {
            self.listen_stats = None;
        } else if self.listen_stats.is_none() {
            self.listen_stats = Some(Arc::new(self.engine.db.track_listen_stats().unwrap_or_default()));
        }
    }

    /// Sıralamayı değiştir ve listeye kaydet.
    fn set_sort(&mut self, sort: Option<(SortCol, bool)>) {
        if self.sort.map(|s| s.0) != sort.map(|s| s.0) {
            self.listen_stats = None;
        }
        self.sort = sort;
        self.save_sort();
    }

    /// Liste başlığındaki "Sırala" düğmesi: sağ kenarı `right_center`'da. `compact`: yer dar,
    /// yalnız simge.
    pub(crate) fn sort_button(&mut self, ui: &mut egui::Ui, right_center: egui::Pos2, compact: bool, cx: &SortCtx) {
        let (text, icon) = self.sort_title();
        let resp = if compact {
            kit::button::IconButton::new(icon, &format!("{}: {text}", t!("sayfalar.sirala_ipucu"))).circle(ds::circle()).fg(if self.sort.is_some() { ds::green() } else { ds::text() }).glyph(18.0).id("siralama-dar").show(ui, Rect::from_center_size(right_center - vec2(20.0, 0.0), egui::Vec2::splat(36.0)))
        } else {
            let w = sort_pill_width(ui, &text);
            sort_pill(ui, Rect::from_min_size(pos2(right_center.x - w, right_center.y - 17.0), vec2(w, 34.0)), &text, icon, self.sort.is_some())
        };
        let resp = resp.on_hover_text(t!("sayfalar.sirala_ipucu"));
        self.sort_popup(&resp, cx);
    }

    /// Telefon: başlığın altında, solda "Sırala" düğmesi (masaüstündeki araç çubuğu yok).
    pub(crate) fn sort_bar_phone(&mut self, ui: &mut egui::Ui, cx: &SortCtx) {
        let w = ui.available_width();
        let row = kit::space(ui, vec2(w, 48.0));
        let (text, icon) = self.sort_title();
        let pw = sort_pill_width(ui, &text);
        let resp = sort_pill(ui, Rect::from_min_size(pos2(row.left() + ds::S4, row.center().y - 17.0), vec2(pw, 34.0)), &text, icon, self.sort.is_some());
        self.sort_popup(&resp, cx);
    }

    /// Düğmenin tam (yazılı) genişliği: araç çubuğunda yer hesabı için.
    pub(crate) fn sort_button_width(&self, ui: &egui::Ui) -> f32 {
        sort_pill_width(ui, &self.sort_title().0)
    }

    /// Düğmenin yazısı ve simgesi: sırasızken "Sırala", sıralıyken "Sanatçı · Z → A".
    fn sort_title(&self) -> (String, Icon) {
        match self.sort {
            None => (t!("sirala.sirala").to_string(), Icon::Rows),
            Some((c, asc)) => (format!("{} · {}", col_label(c), dir_short(c, asc)), if asc { Icon::SortUp } else { Icon::SortDown }),
        }
    }

    fn sort_popup(&mut self, resp: &egui::Response, cx: &SortCtx) {
        kit::menu::animated(egui::Popup::menu(resp).align(egui::RectAlign::BOTTOM_END).align_alternatives(&[egui::RectAlign::TOP_END]).gap(ds::S2).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside), resp, |ui| self.sort_panel(ui, cx));
    }

    /// Panelin içi: başlık, ölçütler, yön, (varsa) özel sırayı sıfırlama ve sürükleme ipucu.
    fn sort_panel(&mut self, ui: &mut egui::Ui, cx: &SortCtx) {
        kit::menu::heading(ui, t!("sirala.sirala"));
        // Listenin kendi sırası: altında nasıl sürükleneceği.
        let drag_hint = match cx.drag {
            Drag::No => t!("sirala.liste_gibi"),
            Drag::Soundify => t!("sirala.surukle_soundify"),
            Drag::Spotify => t!("sirala.surukle_spotify"),
            Drag::Custom { saved: true } => t!("sirala.surukle_ozel"),
            Drag::Custom { saved: false } => t!("sirala.surukle_ozel_yok"),
        };
        let icon = if cx.drag == Drag::No { Icon::Rows } else { Icon::Drag };
        if option_row(ui, "liste", icon, t!("sirala.liste_sirasi"), drag_hint, self.sort.is_none()).clicked() && self.sort.is_some() {
            self.set_sort(None);
        }
        for c in COLS {
            if (c == SortCol::Added && !cx.added) || (c == SortCol::Album && !cx.album) {
                continue;
            }
            let on = self.sort.map(|s| s.0) == Some(c);
            let sub = match self.sort {
                Some((sc, asc)) if sc == c => dir_label(c, asc),
                _ => col_hint(c),
            };
            if option_row(ui, col_key(c), col_icon(c), col_label(c), sub, on).clicked() {
                // Seçili ölçüte yeniden dokunmak yönü çevirir (yön seçicisi de var).
                let next = match self.sort {
                    Some((sc, asc)) if sc == c => Some((c, !asc)),
                    _ => Some((c, default_asc(c))),
                };
                self.set_sort(next);
            }
        }
        // Yön: seçili ölçütün iki yönü yan yana.
        if let Some((c, asc)) = self.sort {
            kit::menu::sep(ui);
            kit::menu::heading(ui, t!("sirala.yon"));
            if let Some(a) = dir_toggle(ui, "siralama-yon", [dir_label(c, true), dir_label(c, false)], asc) {
                self.set_sort(Some((c, a)));
            }
        }
        if let Drag::Custom { saved: true } = cx.drag
            && let Some(k) = self.sort_loaded.clone()
        {
            kit::menu::sep(ui);
            if danger_row(ui, t!("sirala.sifirla")).clicked() {
                let _ = self.engine.db.delete(&format!("ozel_sira:{k}"));
                self.custom_order = None;
                self.custom_ver += 1;
                ui.close();
            }
        }
        // Sıralıyken satırlar sürüklenemez: nasıl elle sıralanacağı.
        if self.sort.is_some() && cx.drag != Drag::No {
            note(ui, t!("sirala.surukle_icin"));
        }
    }
}

/// Düğme genişliği: simge + yazı + kenar boşlukları.
fn sort_pill_width(ui: &egui::Ui, text: &str) -> f32 {
    galley(ui, text, ds::title_bold(), ds::text(), 280.0).size().x + 32.0 + 24.0
}

/// "Sırala" hapı: sıralıyken yeşil ince çerçeve ve yeşil simge (sıranın değiştiği belli olsun).
fn sort_pill(ui: &egui::Ui, rect: Rect, text: &str, icon: Icon, active: bool) -> egui::Response {
    let resp = kit::click(ui, rect, "siralama", text);
    let hover = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered() || resp.has_focus(), ds::FAST);
    let p = ui.painter();
    let r = rect.height() / 2.0;
    if active {
        p.rect_filled(rect, r, ds::green().gamma_multiply(0.10 + 0.06 * hover));
        p.rect_stroke(rect, r, Stroke::new(1.0, ds::green().gamma_multiply(0.75 + 0.25 * hover)), egui::StrokeKind::Inside);
    } else {
        p.rect_filled(rect, r, ds::veil((8.0 + 10.0 * hover) as u8));
        p.rect_stroke(rect, r, Stroke::new(1.0, ds::mix(ds::text3(), ds::text(), hover)), egui::StrokeKind::Inside);
    }
    icons::paint_at(p, pos2(rect.left() + 24.0, rect.center().y), 17.0, icon, if active { ds::green() } else { ds::text() });
    let g = galley(ui, text, ds::title_bold(), ds::text(), 280.0);
    p.galley_with_override_text_color(pos2(rect.left() + 40.0, rect.center().y - g.size().y / 2.0), g, ds::text());
    resp
}

/// Panel satırı: simge kutusu, ad ve altında açıklama (seçiliyse yönü, yeşil); sağda onay.
fn option_row(ui: &mut egui::Ui, id: &str, icon: Icon, title: &str, sub: &str, selected: bool) -> egui::Response {
    let phone = ds::phone();
    let h = if phone { 62.0 } else { 42.0 };
    let title_font = if selected { crate::fonts::bold(if phone { 16.5 } else { 13.5 }) } else { egui::FontId::proportional(if phone { 16.5 } else { 13.5 }) };
    let sub_font = egui::FontId::proportional(if phone { 13.5 } else { 11.5 });
    let natural_w = galley(ui, title, title_font.clone(), ds::text(), f32::INFINITY).size().x.max(galley(ui, sub, sub_font.clone(), ds::text(), f32::INFINITY).size().x) + 100.0;
    let w = if ui.is_sizing_pass() { natural_w.clamp(300.0, 360.0) } else { ui.available_width().max(300.0) };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    label(&resp, egui::Role::Button, &format!("{title}, {sub}"));
    let hover = ds::anim(ui.ctx(), ui.scope_id().with(("siralama-satir", id)), (!phone && resp.hovered()) || resp.has_focus() || resp.is_pointer_button_down_on(), ds::FAST);
    let sel = ds::anim(ui.ctx(), ui.scope_id().with(("siralama-secili", id)), selected, 0.18);
    let p = ui.painter();
    let radius = if phone { 12.0 } else { 7.0 };
    if hover > 0.0 {
        p.rect_filled(rect, radius, ds::hover().gamma_multiply(hover));
    }
    if sel > 0.0 {
        p.rect_filled(rect, radius, ds::green().gamma_multiply(0.07 * sel));
    }
    // Simge kutusu.
    let tile = Rect::from_center_size(pos2(rect.left() + 26.0, rect.center().y), egui::Vec2::splat(if phone { 38.0 } else { 28.0 }));
    p.rect_filled(tile, 8.0, ds::mix(ds::veil(14), ds::green().gamma_multiply(0.22), sel));
    icons::paint_at(p, tile.center(), if phone { 20.0 } else { 17.0 }, icon, ds::mix(ds::text2(), ds::green(), sel));
    let tx = tile.right() + 12.0;
    let max_w = rect.right() - 36.0 - tx;
    let g1 = galley(ui, title, title_font, ds::text(), max_w);
    let g2 = galley(ui, sub, sub_font, ds::text3(), max_w);
    let total = g1.size().y + 2.0 + g2.size().y;
    let top = rect.center().y - total / 2.0;
    p.galley_with_override_text_color(pos2(tx, top), g1.clone(), ds::text());
    p.galley_with_override_text_color(pos2(tx, top + g1.size().y + 2.0), g2, ds::mix(ds::text3(), ds::green(), sel));
    if sel > 0.01 {
        icons::paint_at(p, pos2(rect.right() - 18.0, rect.center().y), 16.0, Icon::Check, ds::green().gamma_multiply(sel));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// İki parçalı yön seçici: kayan vurgu. Döner: yeni yön (artan mı) seçildiyse.
fn dir_toggle(ui: &mut egui::Ui, id: &str, labels: [&str; 2], asc: bool) -> Option<bool> {
    let phone = ds::phone();
    let h = if phone { 44.0 } else { 32.0 };
    let w = if ui.is_sizing_pass() { 300.0 } else { ui.available_width().max(300.0) };
    let (outer, _) = ui.allocate_exact_size(vec2(w, h + 8.0), Sense::hover());
    let outer = outer.shrink2(vec2(6.0, 4.0));
    let p = ui.painter().clone();
    p.rect_filled(outer, outer.height() / 2.0, Color32::from_black_alpha(if ds::is_light() { 18 } else { 60 }));
    p.rect_stroke(outer, outer.height() / 2.0, Stroke::new(1.0, ds::veil(14)), egui::StrokeKind::Inside);
    let pad = 3.0;
    let half = (outer.width() - 2.0 * pad) / 2.0;
    let k = ds::anim(ui.ctx(), egui::Id::NULL.with((id, "yon")), !asc, 0.2);
    let hl = Rect::from_min_size(pos2(outer.left() + pad + half * k, outer.top() + pad), vec2(half, outer.height() - 2.0 * pad));
    p.rect_filled(hl, hl.height() / 2.0, ds::green());
    let mut picked = None;
    for (n, text) in labels.iter().enumerate() {
        let r = Rect::from_min_size(pos2(outer.left() + pad + half * n as f32, outer.top() + pad), vec2(half, outer.height() - 2.0 * pad));
        let resp = kit::click(ui, r, (id, n), text);
        // Vurgunun altındaki yazı koyu, dışındaki açık; kayarken kapladığı oranda.
        let cover = ((hl.right().min(r.right()) - hl.left().max(r.left())) / r.width()).clamp(0.0, 1.0);
        let base = if resp.hovered() { ds::text() } else { ds::text2() };
        let col = ds::mix(base, Color32::BLACK, cover);
        let g = galley(ui, text, crate::fonts::bold(if phone { 14.5 } else { 13.0 }), col, r.width() - 12.0);
        p.galley_with_override_text_color(Align2::CENTER_CENTER.anchor_size(r.center(), g.size()).min, g, col);
        let want = n == 0;
        if resp.clicked() && want != asc {
            picked = Some(want);
        }
    }
    picked
}

/// Kırmızı yazılı eylem satırı (geri alınamayan sıfırlama).
fn danger_row(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let h = if ds::phone() { 50.0 } else { 38.0 };
    let w = if ui.is_sizing_pass() { 300.0 } else { ui.available_width().max(300.0) };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    label(&resp, egui::Role::Button, text);
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(rect, 8.0, ds::danger().gamma_multiply(0.12));
    }
    icons::paint_at(ui.painter(), pos2(rect.left() + 26.0, rect.center().y), 16.0, Icon::Refresh, ds::danger());
    let g = galley(ui, text, ds::body(), ds::danger(), w - 60.0);
    ui.painter().galley_with_override_text_color(pos2(rect.left() + 50.0, rect.center().y - g.size().y / 2.0), g, ds::danger());
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Panelin altında küçük açıklama (bilgi simgesiyle).
fn note(ui: &mut egui::Ui, text: &str) {
    let w = if ui.is_sizing_pass() { 300.0 } else { ui.available_width().max(300.0) };
    // Satır kırılarak (tek satıra sığmayınca kesilmesin).
    let g = ui.painter().layout(text.to_string(), egui::FontId::proportional(if ds::phone() { 13.0 } else { 11.5 }), ds::text3(), w - 48.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, g.size().y + 16.0), Sense::hover());
    icons::paint_at(ui.painter(), pos2(rect.left() + 20.0, rect.top() + 8.0 + 7.0), 13.0, Icon::Info, ds::text3());
    ui.painter().galley_with_override_text_color(pos2(rect.left() + 36.0, rect.top() + 8.0), g, ds::text3());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmp(a: &str, b: &str) -> Ordering {
        natural(&fold(a), &fold(b))
    }

    #[test]
    fn human_order() {
        assert_eq!(cmp("Parça 2", "Parça 10"), Ordering::Less, "sayılar doğal sırada");
        assert_eq!(cmp("çiçek", "dal"), Ordering::Less, "ç, d'den önce");
        assert_eq!(cmp("cam", "çam"), Ordering::Less, "c, ç'den önce");
        assert_eq!(cmp("ılık", "ince"), Ordering::Less, "ı, i'den önce");
        assert_eq!(cmp("The Weeknd", "Tame Impala"), Ordering::Greater, "baştaki The atlanır");
        assert_eq!(cmp("\"Quoted\"", "Pop"), Ordering::Greater, "baştaki noktalama atlanır");
        assert_eq!(cmp("abc", "ABC"), Ordering::Equal);
        assert_eq!(cmp("İstanbul", "izmir"), Ordering::Less);
    }

    #[test]
    fn empties_stay_last_both_ways() {
        let mk = |album: &str| Track { album: album.into(), ..Track::stub(crate::model::Source::SoundCloud, album.to_string() + "x") };
        let tracks = vec![mk(""), mk("B"), mk("A")];
        for asc in [true, false] {
            let mut rows = vec![0, 1, 2];
            sort_rows(&mut rows, &tracks, SortCol::Album, asc, None);
            assert_eq!(rows[2], 0, "albümsüz sonda (artan={asc})");
            assert_eq!(rows[0], if asc { 2 } else { 1 });
        }
    }

    #[test]
    fn plays_then_recency() {
        let tracks: Vec<Track> = (0..3).map(|i| Track::stub(crate::model::Source::SoundCloud, format!("t{i}"))).collect();
        let stats: HashMap<String, (u64, i64)> = [("t0".to_string(), (2, 10)), ("t1".to_string(), (5, 5)), ("t2".to_string(), (2, 20))].into();
        let mut rows = vec![0, 1, 2];
        sort_rows(&mut rows, &tracks, SortCol::Plays, false, Some(&stats));
        assert_eq!(rows, vec![1, 2, 0], "çoktan aza; eşitte son dinlenen önce");
    }

    #[test]
    fn keys_roundtrip() {
        for c in COLS {
            assert_eq!(col_from_key(col_key(c)), Some(c));
        }
    }
}
