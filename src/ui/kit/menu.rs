//! Bağlam menüleri: parça ve playlist. Sağ tık ve "⋯" düğmesi aynı içeriği açar; yalnız
//! gerçekten yapılabilen eylemler listelenir.

use eframe::egui::{self, Rect, Response, Sense, pos2, vec2};

use super::{button::IconButton, dialog::Dialog, galley, label};
use crate::{
    engine::{Cmd, ToastKind},
    icons::{self, Icon},
    model::{ListId, PlaylistInfo, Source, Track},
    queue::QueueItem,
    ui::{App, Route, ds},
};

/// Menüden çağırana dönen, bağlama özgü seçim.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Pick {
    /// "Şimdi çal": çağıran, parçayı kendi bağlamında çalar.
    PlayNow,
}

/// Menünün bağlama göre ek satırları.
#[allow(clippy::enum_variant_names)]
#[derive(Clone, Copy)]
pub(crate) enum Extra {
    /// Yerel playlist'ten çıkar (liste kimliği, konum).
    RemoveFromLocal(i64, usize),
    /// Açık Spotify playlist'inden çıkar (konum); liste sayfanın rotasından.
    RemoveFromSpotify(usize),
    /// Kuyruktan çıkar.
    RemoveFromQueue(QueueItem),
    /// Radyo/karışım/önerilerde: "Bunu önerme".
    Hide,
}

/// Menü satırı: ikon + metin, tam genişlik, üzerine gelince açık zemin. egui menüyü açarken
/// görünmez bir ölçme turu çalıştırır; o turda satır yalnız metninin sığacağı kadar yer ister
/// (yoksa menü pencere genişliğine yayılır), sonra menünün genişliğini doldurur.
pub(crate) fn item(ui: &mut egui::Ui, icon: Icon, text: &str) -> Response {
    row(ui, icon, text, false)
}

/// Menü içi bölüm başlığı: küçük, harf aralıklı, satırların yazı çizgisinde.
pub(crate) fn heading(ui: &mut egui::Ui, text: &str) {
    if chill() {
        let w = if ui.is_sizing_pass() { 220.0 } else { ui.available_width().max(220.0) };
        let (rect, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
        super::text(ui, pos2(rect.left() + 12.0, rect.center().y + 3.0), egui::Align2::LEFT_CENTER, text, crate::fonts::regular(13.5), ds::text3(), w - 24.0);
        return;
    }
    let w = if ui.is_sizing_pass() { 220.0 } else { ui.available_width().max(220.0) };
    let (rect, _) = ui.allocate_exact_size(vec2(w, 26.0), Sense::hover());
    super::text_spaced_font(ui, pos2(rect.left() + 12.0, rect.center().y + 2.0), egui::Align2::LEFT_CENTER, &crate::ui::data::tr_upper(text), crate::fonts::bold(10.5), 1.2, ds::text3());
}

/// Alt menü satırı: öbür satırlarla aynı hizada simge ve yazı, sağda ok; üzerine gelince ya
/// da tıklayınca alt menü yanında açılır. (Kapanış canlandırmasının etkileşimsiz kopyasında
/// yalnız satır çizilir.)
pub(crate) fn submenu<R>(ui: &mut egui::Ui, icon: Icon, text: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    let resp = row(ui, icon, text, true);
    if !ui.is_enabled() {
        return None;
    }
    egui::containers::menu::SubMenu::new().show(ui, &resp, add).map(|r| r.inner)
}

/// Chill Vibes'ın kendi menüsü (masaüstünde): beyaz, büyük köşeli, gölgeli kart; satırlarda
/// gri simge karosu, üzerine gelince karo vurgu degradesiyle dolar.
fn chill() -> bool {
    crate::ui::chill::active()
}

fn chill_row(ui: &mut egui::Ui, icon: Icon, text: &str, chevron: bool) -> Response {
    let font = crate::fonts::regular(15.5);
    let natural = galley(ui, text, font.clone(), ds::text(), f32::INFINITY).size().x + if chevron { 96.0 } else { 72.0 };
    let w = if ui.is_sizing_pass() { natural.clamp(236.0, ds::MENU_MAX_W) } else { ui.available_width().max(236.0) };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 42.0), Sense::click());
    label(&resp, egui::Role::Button, text);
    let enabled = ui.is_enabled();
    let on = enabled && (resp.hovered() || resp.has_focus() || resp.is_pointer_button_down_on());
    let hv = ds::anim(ui.ctx(), resp.id.with("chill-h"), on, ds::FAST);
    let pr = ds::anim(ui.ctx(), resp.id.with("chill-p"), resp.is_pointer_button_down_on(), 0.08);
    if hv > 0.0 {
        ui.painter().rect_filled(rect.shrink2(vec2(2.0 * (1.0 - hv), 0.0)), 12.0, egui::Color32::from_rgba_unmultiplied(236, 234, 240, (255.0 * hv) as u8));
    }
    let tile = Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), egui::Vec2::splat(30.0 * (1.0 - 0.06 * pr)));
    ui.painter().rect_filled(tile, 9.0, crate::ui::chill::spec::PILL);
    if hv > 0.01 {
        let [a, _, b] = crate::ui::chill::prefs::get().accent.stops(None);
        let k = tile.shrink(15.0 * (1.0 - hv));
        super::round_gradient(ui, k, 9.0 * hv, a, b, true);
    }
    let ic = if enabled { ds::mix(egui::Color32::from_rgb(60, 58, 66), egui::Color32::WHITE, hv) } else { ds::text3() };
    icons::paint_at(ui.painter(), tile.center(), 16.0 * (1.0 + 0.08 * hv), icon, ic);
    let g = galley(ui, text, font, ds::text(), w - if chevron { 84.0 } else { 60.0 });
    let tc = if enabled { ds::text() } else { ds::text3() };
    ui.painter().galley_with_override_text_color(pos2(rect.left() + 50.0 + 3.0 * hv, rect.center().y - g.size().y / 2.0), g, tc);
    if chevron {
        icons::paint_at(ui.painter(), pos2(rect.right() - 18.0 + 2.0 * hv, rect.center().y), 14.0, Icon::ChevronRight, ds::text3());
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn row(ui: &mut egui::Ui, icon: Icon, text: &str, chevron: bool) -> Response {
    if chill() {
        return chill_row(ui, icon, text, chevron);
    }
    // Telefonda alttan açılan sayfanın satırları: parmak boyunda, büyük yazı.
    let phone = ds::phone();
    let (h, font, glyph, tx) = if phone { (50.0, egui::FontId::proportional(16.5), 22.0, 50.0) } else { (34.0, ds::body(), 17.0, 38.0) };
    let natural = galley(ui, text, font.clone(), ds::text(), f32::INFINITY).size().x + if chevron { 84.0 } else { 60.0 };
    let w = if ui.is_sizing_pass() { natural.clamp(220.0, ds::MENU_MAX_W) } else { ui.available_width().max(220.0) };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    label(&resp, egui::Role::Button, text);
    if (!phone && resp.hovered()) || resp.has_focus() || resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, if phone { 10.0 } else { 6.0 }, ds::hover());
    }
    icons::paint_at(ui.painter(), pos2(rect.left() + tx / 2.0 - 1.0, rect.center().y), glyph, icon, ds::text2());
    let g = galley(ui, text, font, ds::text(), w - if chevron { 72.0 } else { 48.0 });
    ui.painter().galley_with_override_text_color(pos2(rect.left() + tx, rect.center().y - g.size().y / 2.0), g, ds::text());
    if chevron {
        icons::paint_at(ui.painter(), pos2(rect.right() - 16.0, rect.center().y), 14.0, Icon::ChevronRight, ds::text2());
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Açılır menünün canlandırma durumu (bellekte, menü kimliğiyle).
#[derive(Clone, Copy, Default)]
struct Anim {
    opened_at: f64,
    last_frame: u64,
    rect: Option<Rect>,
    closing_at: Option<f64>,
}

const OPEN_S: f64 = 0.16;
const CLOSE_S: f64 = 0.12;

/// Düğmeye bağlı açılır menü: kısa bir solma ve kaymayla açılır, kapanırken de sönerek
/// kaybolur. egui menüyü anında kapattığı için kapanış, son görüntünün etkileşimsiz bir
/// kopyasıyla oynatılır.
pub(crate) fn popup_menu<R>(resp: &Response, align: egui::RectAlign, add: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    animated(egui::Popup::menu(resp).align(align).gap(ds::S2), resp, add)
}

/// Menü çerçevesi o anki paletten (büyük oynatıcıda açılan menü koyu, açık temada beyaz).
/// Telefonda alttan açılan sayfa: büyük yuvarlak köşeler, geniş iç boşluk.
fn menu_frame(ui: &egui::Ui) -> egui::Frame {
    if chill() {
        return egui::Frame::NONE
            .fill(egui::Color32::from_rgba_unmultiplied(253, 252, 254, 250))
            .corner_radius(18)
            .inner_margin(egui::Margin::same(8))
            .stroke(egui::Stroke::new(1.0, egui::Color32::from_black_alpha(10)))
            .shadow(egui::Shadow { offset: [0, 14], blur: 40, spread: 0, color: egui::Color32::from_black_alpha(46) });
    }
    let f = egui::Frame::menu(ui.style()).fill(ds::popup()).stroke(egui::Stroke::new(1.0, ds::border()));
    if ds::phone() { f.corner_radius(18).inner_margin(egui::Margin { left: 10, right: 10, top: 18, bottom: 10 }) } else { f }
}

/// Telefonda menünün genişliği: ekranın altında, kenarlardan 8 pt içeride (en çok 560).
fn sheet_width(ctx: &egui::Context) -> f32 {
    (ctx.content_rect().width() - 16.0).min(560.0)
}

/// Telefonda menü düğmenin yanında değil ekranın altından açılır (iOS eylem sayfası gibi).
fn as_sheet<'a>(popup: egui::Popup<'a>, ctx: &egui::Context) -> egui::Popup<'a> {
    // `content_rect` güvenli alanın içi: sayfa ana ekran çubuğunun üstünde durur.
    let r = ctx.content_rect();
    let w = sheet_width(ctx);
    popup.anchor(pos2(r.center().x - w / 2.0, r.bottom() - 8.0)).align(egui::RectAlign::TOP_START).align_alternatives(&[]).gap(0.0).width(w)
}

/// Herhangi bir egui `Popup`'ı (sağ tık menüsü dahil) aynı canlandırmayla göster.
pub(crate) fn animated<R>(popup: egui::Popup, anchor: &Response, add: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    let ctx = anchor.ctx.clone();
    let key = egui::Popup::default_response_id(anchor).with("canlandirma");
    let now = ctx.input(|i| i.time);
    let frame_nr = ctx.cumulative_frame_nr();
    let reduced = ds::reduced(&ctx);
    let mut st: Anim = ctx.data(|d| d.get_temp(key)).unwrap_or_default();
    let mut add = Some(add);
    let phone = ds::phone();
    let popup = if phone { as_sheet(popup, &ctx) } else { popup };
    let shown = popup.frame(egui::Frame::NONE).show(|ui| {
        if st.last_frame + 1 < frame_nr {
            st.opened_at = now;
            if phone {
                ds::haptic(2);
            }
        }
        st.last_frame = frame_nr;
        st.closing_at = None;
        let k = if reduced { 1.0 } else { ((now - st.opened_at) / OPEN_S).clamp(0.0, 1.0) as f32 };
        let e = 1.0 - (1.0 - k).powi(3);
        if k < 1.0 {
            crate::ui::ds::tick(ui.ctx());
        }
        if phone {
            // Arkadaki sayfa kararır; sayfa alttan kayarak gelir. Karartmaya dokunmak kapatır.
            let screen = ui.ctx().viewport_rect();
            let mut p = ui.ctx().layer_painter(ui.layer_id());
            p.set_clip_rect(screen);
            p.rect_filled(screen, 0.0, egui::Color32::from_black_alpha((150.0 * e) as u8));
            ui.add_space((1.0 - e) * 40.0);
        } else {
            ui.add_space((1.0 - e) * 8.0);
        }
        ui.set_opacity(e);
        menu_frame(ui)
            .show(ui, |ui| {
                if phone {
                    ui.set_min_width(sheet_width(ui.ctx()) - 22.0);
                    // Tutamak.
                    let top = ui.min_rect().top() - 10.0;
                    let c = ui.min_rect().center().x;
                    ui.painter().rect_filled(Rect::from_center_size(pos2(c, top), vec2(36.0, 5.0)), 2.5, ds::text3());
                }
                (add.take().expect("menü içeriği"))(ui)
            })
            .inner
    });
    let out = match shown {
        Some(r) => {
            st.rect = Some(r.response.rect);
            Some(r.inner)
        }
        None => {
            // Geçen kare açıktı: kapanış başlar.
            if st.last_frame + 1 == frame_nr && !reduced {
                st.closing_at = Some(now);
                st.last_frame = 0;
            }
            if let (Some(at), Some(rect), Some(add)) = (st.closing_at, st.rect, add.take()) {
                let k = ((now - at) / CLOSE_S).clamp(0.0, 1.0) as f32;
                if k < 1.0 {
                    egui::Area::new(key.with("kapanis"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(rect.min - egui::vec2(0.0, 0.0))
                        .interactable(false)
                        .show(&ctx, |ui| {
                            egui::containers::menu::menu_style(ui.style_mut());
                            ui.disable();
                            ui.set_opacity(1.0 - k);
                            ui.set_width(rect.width());
                            ui.add_space(k * 6.0);
                            menu_frame(ui).show(ui, |ui| add(ui));
                        });
                    crate::ui::ds::tick(&ctx);
                } else {
                    st.closing_at = None;
                }
            }
            None
        }
    };
    ctx.data_mut(|d| d.insert_temp(key, st));
    out
}

/// Satırdaki "⋯" menüsü açık mı ya da kapanış canlandırması sürüyor mu: satırın üzerinden
/// çıkılsa da düğme çizilmeye devam etmeli (yoksa menü bağlandığı düğmeyle birlikte kaybolur).
pub(crate) fn row_menu_active(ui: &egui::Ui, id: impl egui::AsIdSalt) -> bool {
    let popup = ui.scope_id().with(egui::Id::NULL.with(("satir-menu", id))).with("popup");
    let open = egui::Popup::is_id_open(ui.ctx(), popup);
    let now = ui.input(|i| i.time);
    let closing = ui.data(|d| d.get_temp::<Anim>(popup.with("canlandirma"))).and_then(|a| a.closing_at).is_some_and(|at| now - at < CLOSE_S);
    open || closing
}

pub(crate) fn sep(ui: &mut egui::Ui) {
    let w = if ui.is_sizing_pass() { 0.0 } else { ui.available_width() };
    if chill() {
        let (r, _) = ui.allocate_exact_size(vec2(w, 13.0), Sense::hover());
        ui.painter().line_segment([pos2(r.left() + 12.0, r.center().y), pos2(r.right() - 12.0, r.center().y)], egui::Stroke::new(1.0, egui::Color32::from_black_alpha(16)));
        return;
    }
    let (r, _) = ui.allocate_exact_size(vec2(w, 9.0), Sense::hover());
    ui.painter().line_segment([pos2(r.left() + 6.0, r.center().y), pos2(r.right() - 6.0, r.center().y)], egui::Stroke::new(1.0, ds::divider()));
}

/// Elektronik tablo formülü gibi başlayan alan (`=`, `+`, `-`, `@`, sekme, satır başı) metin
/// olarak kalsın: SoundCloud'da başlığı herkes yazabiliyor, Excel/LibreOffice `=HYPERLINK(...)`
/// gibi bir başlığı formül diye çalıştırırdı.
pub(crate) fn csv_safe(s: &str) -> std::borrow::Cow<'_, str> {
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}").into() } else { s.into() }
}

/// Listeyi CSV olarak kaydet (dosya penceresiyle): başlık, sanatçı, albüm, süre, servis, adres.
/// Başka uygulamalara (Excel, TuneMyMusic, Soundiiz) taşımak için.
fn export_csv(name: &str, tracks: &[Track], engine: &crate::engine::Handle) {
    if cfg!(test) {
        return;
    }
    let file = format!("{}.csv", name.replace(['/', '\\', ':'], "-"));
    let Some(path) = crate::dialogs::save_csv(t!("menu.disa_aktar_baslik"), &file) else { return };
    let q = |s: &str| format!("\"{}\"", csv_safe(s).replace('"', "\"\""));
    let mut out = format!("{}\n", t!("menu.csv_baslik"));
    for t in tracks.iter().filter(|t| t.is_loaded()) {
        let url = share_url(t).unwrap_or_else(|| t.id.clone());
        out.push_str(&format!("{},{},{},{},{},{}\n", q(&t.title), q(&t.artist), q(&t.album), t.duration_ms / 1000, t.source.label(), q(&url)));
    }
    match std::fs::write(&path, out) {
        Ok(()) => engine.notify(ToastKind::Success, if tracks.len() == 1 { t!("menu.disa_aktarildi_tek", n = 1) } else { t!("menu.disa_aktarildi", n = tracks.len()) }),
        Err(e) => engine.notify(ToastKind::Error, t!("menu.disa_aktarilamadi", hata = e)),
    }
}

/// Spotify parçasının paylaşılabilir adresi.
fn share_url(t: &Track) -> Option<String> {
    t.id.strip_prefix("spotify:track:").map(|id| format!("https://open.spotify.com/track/{id}"))
}

impl App {
    /// "Girişi atla": bazı yüklemelerin ilk dakikası telif yemesin diye boş bırakılıyor. Parça
    /// çalarken müziğin başladığı yerde işaretlenir; o parça her çalışında oradan başlar.
    /// İşaret parçaya bağlıdır (Ayarlar → Oynatma → "Parça girişleri" hepsini gösterir).
    fn intro_menu(&mut self, ui: &mut egui::Ui, t: &Track) {
        if !t.is_loaded() {
            return;
        }
        let saved = self.engine.db.intro_skip(t);
        // Bu parça şu an çalıyorsa konumu işaret olarak sunulur.
        let here = {
            let st = self.engine.state.lock().unwrap();
            st.queue.current().filter(|c| c.source == t.source && c.id == t.id).map(|_| st.position_ms())
        };
        if saved == 0 && here.is_none_or(|p| p < 1_000) {
            return;
        }
        submenu(ui, Icon::Timer, t!("menu.giris"), |ui| {
            ui.set_min_width(240.0);
            if let Some(pos) = here.filter(|p| *p >= 1_000) {
                if item(ui, Icon::Countdown, &t!("menu.giris_buradan", sure = crate::model::fmt_duration(pos))).clicked() {
                    let _ = self.engine.db.set_intro_skip(t, pos);
                    self.engine.notify(ToastKind::Success, t!("menu.giris_ayarlandi", sure = crate::model::fmt_duration(pos)));
                    ui.close();
                }
            } else {
                heading(ui, t!("menu.giris_ipucu"));
            }
            if saved > 0 && item(ui, Icon::Refresh, &t!("menu.giris_sifirla", sure = crate::model::fmt_duration(saved))).clicked() {
                let _ = self.engine.db.set_intro_skip(t, 0);
                self.engine.notify(ToastKind::Info, t!("menu.giris_kaldirildi"));
                ui.close();
            }
        });
    }

    /// Parça menüsünün içeriği.
    pub(crate) fn track_menu_body(&mut self, ui: &mut egui::Ui, t: &Track, extras: &[Extra]) -> Option<Pick> {
        let mut pick = None;
        ui.set_min_width(240.0);
        // Üstte: kaç kez dinlediğin (menü açılınca bir kez sorulur).
        let count_id = egui::Id::NULL.with(("dinleme-sayisi", t.source, t.id.as_str()));
        let count: u64 = match ui.data(|d| d.get_temp(count_id)) {
            Some(n) => n,
            None => {
                let n = self.engine.db.play_count(t).unwrap_or(0);
                ui.data_mut(|d| d.insert_temp(count_id, n));
                n
            }
        };
        if count > 0 && t.is_loaded() {
            let w = if ui.is_sizing_pass() { 220.0 } else { ui.available_width().max(220.0) };
            let (r, _) = ui.allocate_exact_size(vec2(w, 26.0), Sense::hover());
            let text = if count == 1 { t!("menu.bir_kez").to_string() } else { t!("menu.kez_dinledin", n = count) };
            icons::paint_at(ui.painter(), pos2(r.left() + 18.0, r.center().y), 14.0, Icon::Headphones, ds::text3());
            super::text(ui, pos2(r.left() + 38.0, r.center().y), egui::Align2::LEFT_CENTER, &text, ds::small(), ds::text3(), w - 48.0);
        }
        if item(ui, Icon::Play, t!("menu.simdi_cal")).clicked() {
            pick = Some(Pick::PlayNow);
            ui.close();
        }
        if item(ui, Icon::Queue, t!("menu.siradaki")).clicked() {
            self.engine.send(Cmd::PlayNext(t.clone()));
            ui.close();
        }
        if item(ui, Icon::List, t!("menu.kuyruga_ekle")).clicked() {
            self.engine.send(Cmd::Enqueue(t.clone()));
            ui.close();
        }
        // Yerel dosya: ad/sanatçı/albüm/kapak düzenleme (dosyaya yazılmaz, Soundify'da görünür).
        if t.source == crate::model::Source::Local && item(ui, Icon::Edit, t!("menu.duzenle")).clicked() {
            self.dialog = Some(Dialog::edit_local(t.clone()));
            ui.close();
        }
        self.intro_menu(ui, t);
        sep(ui);
        let locals = self.locals();
        submenu(ui, Icon::ListPlus, t!("ortak.playliste_ekle"), |ui| {
            ui.set_min_width(220.0);
            if item(ui, Icon::Plus, t!("ortak.yeni_playlist_menu")).clicked() {
                self.dialog = Some(Dialog::new_playlist(self.new_local_name(), vec![t.clone()]));
                ui.close();
            }
            if !locals.is_empty() {
                sep(ui);
            }
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for p in &locals {
                    if item(ui, Icon::Playlist, &p.name).clicked() {
                        self.engine.send(Cmd::AddToLocal(p.id, vec![t.clone()]));
                        ui.close();
                    }
                }
                // Düzenlenebilir Spotify listeleri (yalnız Spotify parçaları eklenebilir).
                let editable: Vec<crate::model::PlaylistInfo> = self.playlists().into_iter().filter(|p| p.editable && p.source == Source::Spotify).collect();
                if !editable.is_empty() && t.source == Source::Spotify {
                    sep(ui);
                    for p in &editable {
                        if item(ui, Icon::SpotifyLogo, &p.name).clicked() {
                            self.engine.send(Cmd::AddToSpotify(p.id.clone(), vec![t.clone()]));
                            ui.close();
                        }
                    }
                }
            });
        });
        let liked = self.is_liked(t);
        if item(ui, if liked { Icon::HeartFill } else { Icon::Heart }, if liked { t!("menu.begeni_cikar") } else { t!("menu.begeni_ekle") }).clicked() {
            // Beğeniler listesindeyken satır da kalkar: animasyonla.
            let in_liked = matches!(self.nav.cur, Route::List(ListId::LikedAll | ListId::Liked(_)));
            if liked && in_liked {
                let now = ui.input(|i| i.time);
                self.unlike_with_grace(t, now);
            } else {
                self.engine.send(Cmd::ToggleLike(t.clone()));
            }
            ui.close();
        }
        for e in extras {
            match *e {
                Extra::RemoveFromLocal(id, i) => {
                    if item(ui, Icon::Trash, t!("menu.listeden_cikar")).clicked() {
                        self.remove_with_fx(t, Cmd::RemoveFromLocal(id, i));
                        ui.close();
                    }
                }
                Extra::RemoveFromSpotify(i) => {
                    if let Route::List(ListId::Playlist(Source::Spotify, uri)) = self.nav.cur.clone()
                        && item(ui, Icon::Trash, t!("menu.listeden_cikar")).clicked()
                    {
                        self.remove_with_fx(t, Cmd::RemoveFromSpotify(uri, i, t.id.clone()));
                        ui.close();
                    }
                }
                Extra::RemoveFromQueue(q) => {
                    if item(ui, Icon::Close, t!("menu.kuyruktan_cikar")).clicked() {
                        self.remove_with_fx(t, Cmd::QueueRemove(q));
                        ui.close();
                    }
                }
                Extra::Hide => {
                    if item(ui, Icon::EyeSlash, t!("menu.onerme")).clicked() {
                        self.remove_with_fx(t, Cmd::HideTrack(t.clone()));
                        ui.close();
                    }
                }
            }
        }
        sep(ui);
        // Birden çok sanatçı varsa her biri ayrı seçenek.
        let links = t.artist_links();
        let key = |name: &str, id: &str| if id.is_empty() { format!("ad:{name}") } else { id.to_string() };
        if t.is_loaded() && links.len() > 1 {
            let mut go = None;
            submenu(ui, Icon::User, t!("menu.sanatciya_git"), |ui| {
                ui.set_min_width(200.0);
                for (name, id) in &links {
                    if item(ui, Icon::User, name).clicked() {
                        go = Some(key(name, id));
                        ui.close();
                    }
                }
            });
            if let Some(k) = go {
                self.go(Route::Artist(k));
                ui.close();
            }
        } else if t.is_loaded() && !t.artist.is_empty() && item(ui, Icon::User, t!("menu.sanatciya_git")).clicked() {
            self.go(Route::Artist(t.artist_key()));
            ui.close();
        }
        if t.source == Source::Spotify && !t.album.is_empty() && item(ui, Icon::Disc, t!("menu.albume_git")).clicked() {
            self.go(Route::Album(format!("parca:{}", t.id)));
            ui.close();
        }
        // Hayran yüklemesi: asıl sanatçı başlıktan bulundu, yükleyen hesap ayrıca açılabilir.
        if let Some((name, id)) = t.uploader().filter(|(_, id)| !id.is_empty())
            && item(ui, Icon::Cloud, &t!("menu.yukleyen", ad = name)).clicked()
        {
            self.go(Route::Artist(id.to_string()));
            ui.close();
        }
        if t.is_loaded() && !t.artist.is_empty() {
            let key = t.artist_key();
            let name = t.artist.split(", ").next().unwrap_or(&t.artist).to_string();
            let hidden = self.engine.state.lock().unwrap().hidden_artists.contains_key(&key);
            if item(ui, if hidden { Icon::Eye } else { Icon::EyeSlash }, &if hidden { t!("menu.sanatci_ac", ad = name) } else { t!("menu.sanatci_gizle", ad = name) }).clicked() {
                self.engine.send(Cmd::HideArtist(key, name, !hidden));
                ui.close();
            }
        }
        if item(ui, Icon::Radio, t!("menu.benzer")).clicked() {
            self.engine.send(Cmd::StartRadio(t.clone()));
            ui.close();
        }
        if let Some(url) = share_url(t) {
            sep(ui);
            if item(ui, Icon::Link, t!("menu.baglanti_kopyala")).clicked() {
                ui.ctx().copy_text(url);
                self.engine.notify(ToastKind::Success, t!("menu.baglanti_kopyalandi"));
                ui.close();
            }
        }
        pick
    }

    /// Sağ tık menüsü.
    pub(crate) fn track_menu(&mut self, resp: &Response, t: &Track, extras: &[Extra]) -> Option<Pick> {
        let mut pick = None;
        animated(egui::Popup::context_menu(resp), resp, |ui| pick = self.track_menu_body(ui, t, extras));
        pick
    }

    /// Satırdaki "⋯" düğmesi: aynı menüyü düğmenin altında açar.
    pub(crate) fn track_menu_button(&mut self, ui: &egui::Ui, rect: Rect, id: impl egui::AsIdSalt, t: &Track, extras: &[Extra]) -> Option<Pick> {
        let resp = IconButton::new(Icon::Dots, t!("menu.diger_secenekler")).id(("satir-menu", id)).glyph(20.0).show(ui, rect);
        if egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp)) {
            ui.painter().rect_filled(Rect::from_center_size(rect.center(), rect.size()), rect.height() / 2.0, ds::hover().gamma_multiply(0.8));
            icons::paint_at(ui.painter(), rect.center(), 20.0, Icon::Dots, ds::text());
        }
        let mut pick = None;
        crate::ui::kit::menu::animated(egui::Popup::menu(&resp), &resp, |ui| pick = self.track_menu_body(ui, t, extras));
        pick
    }

    /// Playlist menüsü (kenar çubuğu, kartlar, liste başlığı).
    pub(crate) fn list_menu_body(&mut self, ui: &mut egui::Ui, id: &ListId) {
        ui.set_min_width(220.0);
        if item(ui, Icon::Play, t!("ortak.cal")).clicked() {
            self.play_list(id);
            ui.close();
        }
        if item(ui, Icon::Shuffle, t!("menu.karistirarak_cal")).clicked() {
            self.play_list_shuffled(id);
            ui.close();
        }
        if !matches!(self.nav.cur, Route::List(ref cur) if cur == id) && item(ui, Icon::External, t!("menu.ac")).clicked() {
            self.go(Route::List(id.clone()));
            ui.close();
        }
        if matches!(self.nav.cur, Route::List(ref cur) if cur == id) && !matches!(id, ListId::Search) && item(ui, Icon::Search, t!("sahne.listede_ara")).clicked() {
            self.find_focus = true;
            ui.close();
        }
        // Sabitle: kütüphanede ve kenar çubuğunda en üstte.
        if let Some(key) = Self::cover_key(id) {
            let pinned = self.pinned.contains(&key);
            if item(ui, Icon::MapPin, if pinned { t!("menu.sabitleme_kaldir") } else { t!("menu.sabitle") }).clicked() {
                if pinned {
                    self.pinned.retain(|k| *k != key);
                } else {
                    self.pinned.push(key);
                }
                let _ = self.engine.db.set("sabitli", &serde_json::to_string(&self.pinned).unwrap_or_default());
                ui.close();
            }
        }
        // Kapak: Soundify listelerinde ve servis listelerinde (servis listesinde yalnız burada görünür).
        // Telefonda görsel seçici yok (düğme hiçbir şey yapmıyordu).
        if let Some(key) = Self::cover_key(id).filter(|_| !ds::TOUCH) {
            if item(ui, Icon::Image, t!("menu.kapak_degistir")).clicked() {
                ui.close();
                self.pick_cover(id);
            }
            if self.custom_covers.contains_key(&key) && item(ui, Icon::Refresh, t!("menu.kapak_sifirla")).clicked() {
                self.reset_cover(id);
                ui.close();
            }
        }
        let (tracks, _, _) = self.tracks_of(id);
        if !tracks.is_empty() {
            if item(ui, Icon::List, t!("menu.tumunu_kuyruga")).clicked() {
                for t in tracks.iter().filter(|t| t.is_loaded()) {
                    self.engine.send(Cmd::Enqueue(t.clone()));
                }
                ui.close();
            }
            if !matches!(id, ListId::Local(_)) && item(ui, Icon::Copy, t!("menu.soundify_kopya")).clicked() {
                let name = self.list_name(id);
                self.dialog = Some(Dialog::new_playlist(t!("menu.kopya_adi", ad = name), tracks.iter().filter(|t| t.is_loaded()).cloned().collect()));
                ui.close();
            }
            // Telefonda dosya kaydetme penceresi yok.
            if !ds::TOUCH && item(ui, Icon::Export, t!("menu.disa_aktar")).clicked() {
                export_csv(&self.list_name(id), &tracks, &self.engine);
                ui.close();
            }
            if item(ui, Icon::Notes, t!("menu.liste_kopyala")).clicked() {
                let text: String = tracks.iter().filter(|t| t.is_loaded()).map(|t| format!("{} — {}\n", t.title, t.artist)).collect();
                ui.ctx().copy_text(text);
                self.engine.notify(ToastKind::Success, if tracks.len() == 1 { t!("menu.liste_kopyalandi_tek", n = 1) } else { t!("menu.liste_kopyalandi", n = tracks.len()) });
                ui.close();
            }
        }
        match id {
            ListId::Local(pid) => {
                let pid = *pid;
                let p = self.locals().into_iter().find(|p| p.id == pid);
                sep(ui);
                if item(ui, Icon::Edit, t!("menu.duzenle")).clicked() {
                    if let Some(p) = &p {
                        self.dialog = Some(Dialog::edit_playlist(pid, p.name.clone(), p.description.clone()));
                    }
                    ui.close();
                }
                if item(ui, Icon::Copy, t!("menu.cogalt")).clicked() {
                    self.engine.send(Cmd::DuplicateLocal(pid));
                    ui.close();
                }
                if item(ui, Icon::Trash, t!("menu.sil")).clicked() {
                    let name = p.map(|p| p.name).unwrap_or_default();
                    self.dialog = Some(Dialog::confirm(
                        t!("menu.sil_baslik"),
                        t!("menu.sil_govde", ad = name),
                        t!("menu.sil"),
                        super::dialog::Confirmed::DeletePlaylist(pid),
                    ));
                    ui.close();
                }
            }
            ListId::Playlist(Source::Spotify, uri) => {
                if let Some(pid) = uri.strip_prefix("spotify:playlist:") {
                    sep(ui);
                    if item(ui, Icon::Link, t!("menu.baglanti_kopyala")).clicked() {
                        ui.ctx().copy_text(format!("https://open.spotify.com/playlist/{pid}"));
                        self.engine.notify(ToastKind::Success, t!("menu.baglanti_kopyalandi"));
                        ui.close();
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn list_menu(&mut self, resp: &Response, id: &ListId) {
        animated(egui::Popup::context_menu(resp), resp, |ui| self.list_menu_body(ui, id));
    }


    /// Servis playlist kartı için kısa menü (henüz kütüphanede olmayan playlist'ler dahil).
    pub(crate) fn playlist_card_menu(&mut self, resp: &Response, p: &PlaylistInfo) {
        let id = ListId::Playlist(p.source, p.id.clone());
        self.list_menu(resp, &id);
    }
}

#[cfg(test)]
mod guvenlik_tests {
    use super::*;

    #[test]
    fn csv_fields_never_start_a_formula() {
        assert_eq!(csv_safe("=HYPERLINK(\"x\")"), "'=HYPERLINK(\"x\")");
        assert_eq!(csv_safe("+1"), "'+1");
        assert_eq!(csv_safe("@SUM(A1)"), "'@SUM(A1)");
        assert_eq!(csv_safe("Parça"), "Parça");
        assert_eq!(csv_safe(""), "");
        assert!(crate::ui::safe_link("https://soundcloud.com/x") && crate::ui::safe_link("HTTP://a.b"));
        for bad in ["file:///etc/passwd", "smb://host/share", "javascript:alert(1)", "spotify:track:1", "  file:///x"] {
            assert!(!crate::ui::safe_link(bad), "{bad}");
        }
    }
}
