//! Diyaloglar: ekranı karartan, ortada duran kart. Esc kapatır, Enter onaylar; açıkken
//! altındaki arayüz tıklama almaz. İki tür: playlist formu (oluştur/düzenle) ve onay.

use eframe::egui::{self, Align2, Color32, Key, Rect, Sense, Vec2, pos2, vec2};

use super::{button, galley, shadow, text, text_wrapped};
use crate::{
    engine::{Cmd, ToastKind},
    icons::{self, Icon},
    model::{ListId, Track},
    ui::{App, ds},
};

const NAME_MAX: usize = 100;
const DESC_MAX: usize = 300;

/// Giriş kutusu zemini: diyalogdan koyu, ince kenarlı; odaktayken kenar belirginleşir.
fn field(ui: &egui::Ui, rect: Rect, focused: bool) {
    ui.painter().rect_filled(rect, ds::r_s(), ds::bg());
    let stroke = if focused { egui::Stroke::new(1.5, ds::text2()) } else { egui::Stroke::new(1.0, ds::border()) };
    ui.painter().rect_stroke(rect, ds::r_s(), stroke, egui::StrokeKind::Inside);
}

/// Açılış animasyonunun kimliği: diyalog kapanınca sıfırlanır ki her açılışta yeniden oynasın.
pub(crate) const OPEN_ANIM: egui::Id = egui::Id::NULL;

pub(crate) fn reset_anim(ctx: &egui::Context) {
    ctx.animate_bool_with_time(OPEN_ANIM.with(()), false, 0.0);
}

pub(crate) enum Dialog {
    /// Yeni playlist (`id` yok) ya da var olanı düzenleme.
    /// `start`: boş açılmış yeni listede başlangıç parçaları (0 boş, 1 kuyruk, 2 son çalınanlar);
    /// `open_after`: oluşturunca listeye git.
    Playlist { id: Option<i64>, name: String, description: String, add: Vec<Track>, opened: bool, start: u8, open_after: bool },
    Confirm { title: String, body: String, confirm: String, action: Confirmed },
    /// Yerel dosyanın görünen metaverisi (ad, sanatçı, albüm, kapak): kv'ye yazılır, dosyaya
    /// dokunulmaz, yeniden tarama silmez.
    EditLocal { track: Track, title: String, artist: String, album: String, cover: Option<std::path::PathBuf>, opened: bool },
    /// Elle söz yapıştırma/düzenleme (her kaynaktan parça için; boş bırakmak siler).
    EditLyrics { track: Track, text: String, opened: bool },
}

/// Onaylanınca yapılacak iş.
pub(crate) enum Confirmed {
    DeletePlaylist(i64),
    ClearCache,
    ClearSearchHistory,
    ClearHistory,
    Logout(crate::model::Source),
}

impl Dialog {
    pub fn new_playlist(name: String, add: Vec<Track>) -> Self {
        Dialog::Playlist { id: None, name, description: String::new(), add, opened: false, start: 0, open_after: true }
    }

    pub fn edit_playlist(id: i64, name: String, description: String) -> Self {
        Dialog::Playlist { id: Some(id), name, description, add: Vec::new(), opened: false, start: 0, open_after: false }
    }

    pub fn confirm(title: impl Into<String>, body: impl Into<String>, confirm: impl Into<String>, action: Confirmed) -> Self {
        Dialog::Confirm { title: title.into(), body: body.into(), confirm: confirm.into(), action }
    }

    pub fn edit_local(t: Track) -> Self {
        Dialog::EditLocal { title: t.title.clone(), artist: t.artist.clone(), album: t.album.clone(), cover: None, opened: false, track: t }
    }

    pub fn edit_lyrics(t: Track, text: String) -> Self {
        Dialog::EditLyrics { track: t, text, opened: false }
    }
}

impl App {
    /// Açık diyaloğu ön katmanda çizer; kapandıysa `self.dialog` boşalır.
    pub(crate) fn dialog(&mut self, ui: &mut egui::Ui) {
        let Some(mut d) = self.dialog.take() else { return };
        // Karartma ekranın tamamını (telefonda durum çubuğunun arkasını da) örter.
        let screen = ui.ctx().viewport_rect();
        let ctx = ui.ctx().clone();
        let ui = &*ui;
        super::overlay(&ctx, egui::Id::NULL.with("diyalog"), screen, |fg| {
            // Karartma: arkadaki her şeyi örter ve tıklamayı yutar; dışarı tıklamak kapatır.
            let t = ds::anim(ui.ctx(), OPEN_ANIM.with(()), true, ds::FAST);
            fg.painter().rect_filled(screen, 0.0, Color32::from_black_alpha((150.0 * t) as u8));
            let scrim = fg.interact(screen, ui.make_persistent_id("diyalog-perde"), Sense::click());
            let w = 600.0_f32.min(screen.width() - 48.0);
            let h = match &d {
                Dialog::Playlist { .. } => 428.0,
                Dialog::Confirm { .. } => 196.0,
                Dialog::EditLocal { .. } => 384.0,
                Dialog::EditLyrics { .. } => 520.0_f32.min(screen.height() - 48.0),
            };
            let card = Rect::from_center_size(screen.center() + vec2(0.0, (1.0 - t) * 16.0), vec2(w, h));
            // Kartın kendisi tıklamayı yutar (perde kapatmasın).
            fg.interact(card, ui.make_persistent_id("diyalog-kart"), Sense::click());
            shadow(fg, card, ds::r_l(), 40, [0, 16], Color32::from_black_alpha(160));
            fg.painter().rect_filled(card, ds::r_l(), ds::popup());
            let inner = card.shrink(ds::S6);
            let mut close = scrim.clicked() || ui.input(|i| i.key_pressed(Key::Escape));
            let mut done = false;

            match &mut d {
                Dialog::Playlist { id, name, description, add, opened, start, open_after } => {
                    let editing = id.is_some();
                    let title = if editing { t!("diyalog.duzenle_baslik") } else { t!("ortak.yeni_playlist") };
                    text(fg, inner.left_top(), Align2::LEFT_TOP, title, ds::h2(), ds::text(), inner.width() - 40.0);
                    if button::IconButton::new(Icon::Close, t!("ortak.kapat")).show(fg, Rect::from_center_size(pos2(inner.right() - 10.0, inner.top() + 12.0), Vec2::splat(28.0))).clicked() {
                        close = true;
                    }
                    // Başlangıç parçaları: dışarıdan gelenler, yoksa seçilen kaynak (kuyruk, son çalınanlar).
                    let choices: Vec<(&str, Vec<Track>)> = if add.is_empty() && !editing {
                        vec![(t!("diyalog.bos"), Vec::new()), (t!("diyalog.kuyruktakiler"), self.queue_tracks()), (t!("kenar.son_calinanlar"), self.tracks_of(&ListId::Recent).0.iter().filter(|t| t.is_loaded()).take(50).cloned().collect())]
                    } else {
                        Vec::new()
                    };
                    let picked: &[Track] = if !add.is_empty() { add } else { choices.get(*start as usize).map_or(&[][..], |c| c.1.as_slice()) };
                    // Kapak önizlemesi: eklenecek parçalardan mozaik (düzenlemede listenin kendi kapağı).
                    let cover = Rect::from_min_size(inner.left_top() + vec2(0.0, 52.0), Vec2::splat(156.0));
                    let covers: Vec<String> = match id {
                        Some(pid) => self.locals().into_iter().find(|p| p.id == *pid).map(|p| p.covers).unwrap_or_default(),
                        None => {
                            let mut seen = std::collections::HashSet::new();
                            picked.iter().filter_map(|t| t.artwork.clone()).filter(|a| seen.insert(a.clone())).take(4).collect()
                        }
                    };
                    shadow(fg, cover, ds::r_m(), 24, [0, 8], Color32::from_black_alpha(120));
                    self.mosaic(fg, &covers, cover, ds::r_m(), Icon::Playlist);
                    let sub = if picked.is_empty() {
                        if editing { t!("diyalog.kapak_alt").to_string() } else { t!("diyalog.karisik_alt").to_string() }
                    } else {
                        if picked.len() == 1 { t!("diyalog.eklenecek_tek", n = 1) } else { t!("diyalog.eklenecek", n = picked.len()) }
                    };
                    text_wrapped(fg, pos2(cover.left(), cover.bottom() + ds::S3), &sub, ds::small(), ds::text2(), cover.width(), 3);

                    let x = cover.right() + ds::S6;
                    let fw = inner.right() - x;
                    // Ad
                    let mut y = cover.top();
                    text(fg, pos2(x, y), Align2::LEFT_TOP, t!("diyalog.ad"), ds::small(), ds::text2(), 100.0);
                    text(fg, pos2(inner.right(), y), Align2::RIGHT_TOP, &format!("{}/{NAME_MAX}", name.chars().count()), ds::tiny(), ds::text3(), 80.0);
                    let name_rect = Rect::from_min_size(pos2(x, y + 20.0), vec2(fw, 42.0));
                    let name_id = ui.make_persistent_id("playlist-adi");
                    let edit = egui::TextEdit::singleline(name)
                        .id(name_id)
                        .frame(egui::Frame::NONE)
                        .font(ds::title())
                        .char_limit(NAME_MAX)
                        .align(egui::Align2::LEFT_CENTER)
                        .hint_text(egui::RichText::new(t!("diyalog.playlist_adi")).color(ds::text3()));
                    let focused = fg.memory(|m| m.has_focus(name_id));
                    field(fg, name_rect, focused);
                    let r = super::put(&mut *fg, "diyalog-ad", name_rect.shrink2(vec2(12.0, 0.0)), edit);
                    super::label(&r, egui::Role::TextInput, t!("diyalog.playlist_adi"));
                    // Açılışta ada odaklan (odak gelene dek dener; ilk karede pencere hazır olmayabilir).
                    if !*opened {
                        r.request_focus();
                        if r.has_focus() {
                            *opened = true;
                        }
                    }
                    y = name_rect.bottom() + 6.0;
                    let clash = !editing && self.locals().iter().any(|p| p.name.trim().eq_ignore_ascii_case(name.trim()));
                    if clash {
                        text(fg, pos2(x, y), Align2::LEFT_TOP, t!("diyalog.ad_var"), ds::tiny(), ds::warn(), fw);
                    }
                    y += 20.0;
                    // Açıklama
                    text(fg, pos2(x, y), Align2::LEFT_TOP, t!("diyalog.aciklama_baslik"), ds::small(), ds::text2(), fw - 80.0);
                    text(fg, pos2(inner.right(), y), Align2::RIGHT_TOP, &format!("{}/{DESC_MAX}", description.chars().count()), ds::tiny(), ds::text3(), 80.0);
                    let desc_rect = Rect::from_min_size(pos2(x, y + 20.0), vec2(fw, 76.0));
                    let desc_id = ui.make_persistent_id("playlist-aciklama");
                    field(fg, desc_rect, fg.memory(|m| m.has_focus(desc_id)));
                    let de = egui::TextEdit::multiline(description)
                        .id(desc_id)
                        .frame(egui::Frame::NONE)
                        .font(ds::body())
                        .char_limit(DESC_MAX)
                        .desired_rows(3)
                        .hint_text(egui::RichText::new(t!("diyalog.aciklama_ipucu")).color(ds::text3()));
                    let dr = super::put(&mut *fg, "diyalog-aciklama", desc_rect.shrink2(vec2(12.0, 10.0)), de);
                    super::label(&dr, egui::Role::TextInput, t!("diyalog.aciklama"));
                    y = desc_rect.bottom() + ds::S4;
                    // Başlangıç seçimi (yalnız yeni ve boş açılmış diyalogda).
                    if !choices.is_empty() {
                        text(fg, pos2(x, y), Align2::LEFT_TOP, t!("diyalog.baslangic"), ds::small(), ds::text2(), fw);
                        let mut cx = x;
                        for (i, (label, tracks)) in choices.iter().enumerate() {
                            let shown = if i == 0 { label.to_string() } else { format!("{label} {}", tracks.len()) };
                            let enabled = i == 0 || !tracks.is_empty();
                            if !enabled {
                                continue;
                            }
                            let (cr, clicked) = button::chip(fg, pos2(cx, y + 22.0), ("baslangic", i), &shown, *start as usize == i);
                            if clicked {
                                *start = i as u8;
                            }
                            cx = cr.right() + ds::S2;
                        }
                    }
                    // Alt satır: "Oluşturunca aç", Vazgeç, Oluştur.
                    let valid = !name.trim().is_empty();
                    let save = Rect::from_min_size(pos2(inner.right() - 120.0, inner.bottom() - 40.0), vec2(120.0, 40.0));
                    let cancel = Rect::from_min_size(pos2(save.left() - 104.0, save.top()), vec2(96.0, 40.0));
                    if !editing {
                        let row = Rect::from_min_max(pos2(inner.left(), save.top()), pos2(inner.left() + 220.0, save.bottom()));
                        if button::toggle(fg, row, t!("diyalog.olusturunca_ac"), *open_after) {
                            *open_after = !*open_after;
                        }
                        text(fg, pos2(row.left(), row.center().y), Align2::LEFT_CENTER, t!("diyalog.olusturunca_ac"), ds::body(), ds::text2(), 160.0);
                    }
                    if button::solid(fg, cancel, "diyalog-vazgec", t!("diyalog.vazgec"), ds::popup(), ds::text(), true).clicked() {
                        close = true;
                    }
                    let label = if editing { t!("diyalog.kaydet") } else { t!("diyalog.olustur") };
                    let submit = button::solid(fg, save, "diyalog-kaydet", label, ds::green(), Color32::BLACK, valid).clicked()
                        || (valid && r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                    if submit {
                        let (n, desc) = (name.trim().to_string(), description.trim().to_string());
                        match id {
                            Some(pid) => self.engine.send(Cmd::UpdateLocal { id: *pid, name: n, description: desc }),
                            None => {
                                let tracks = if add.is_empty() { picked.to_vec() } else { std::mem::take(add) };
                                self.open_created = *open_after;
                                self.engine.send(Cmd::CreateLocal { name: n, description: desc, add: tracks });
                            }
                        }
                        done = true;
                    }
                }
                Dialog::EditLocal { track, title, artist, album, cover, opened } => {
                    text(fg, inner.left_top(), Align2::LEFT_TOP, t!("diyalog.parca_duzenle"), ds::h2(), ds::text(), inner.width() - 40.0);
                    if button::IconButton::new(Icon::Close, t!("ortak.kapat")).show(fg, Rect::from_center_size(pos2(inner.right() - 10.0, inner.top() + 12.0), Vec2::splat(28.0))).clicked() {
                        close = true;
                    }
                    // Solda kapak önizlemesi + "Kapak seç"; sağda ad, sanatçı, albüm kutuları.
                    let cover_rect = Rect::from_min_size(inner.left_top() + vec2(0.0, 52.0), Vec2::splat(156.0));
                    let shown: Vec<String> = cover.as_ref().map(|p| p.to_string_lossy().into_owned()).or_else(|| track.artwork.clone()).into_iter().collect();
                    shadow(fg, cover_rect, ds::r_m(), 24, [0, 8], Color32::from_black_alpha(120));
                    self.mosaic(fg, &shown, cover_rect, ds::r_m(), Icon::Note);
                    let pick = Rect::from_min_size(pos2(cover_rect.left(), cover_rect.bottom() + ds::S3), vec2(cover_rect.width(), 36.0));
                    if button::solid(fg, pick, "duzenle-kapak", t!("diyalog.kapak_sec"), ds::popup(), ds::text(), true).clicked()
                        && !cfg!(test)
                        && let Some(p) = crate::dialogs::pick_image(t!("uygulama.kapak_sec"), t!("uygulama.gorsel"))
                    {
                        *cover = Some(p);
                    }
                    let x = cover_rect.right() + ds::S6;
                    let fw = inner.right() - x;
                    let mut y = cover_rect.top();
                    let mut first_rect = None;
                    for (i, (label, val)) in [(t!("diyalog.parca_adi"), &mut *title), (t!("sayfalar.sanatci"), &mut *artist), (t!("sayfalar.album"), &mut *album)].into_iter().enumerate() {
                        text(fg, pos2(x, y), Align2::LEFT_TOP, label, ds::small(), ds::text2(), fw);
                        let rect = Rect::from_min_size(pos2(x, y + 20.0), vec2(fw, 42.0));
                        let fid = ui.make_persistent_id(("duzenle-alan", i));
                        field(fg, rect, fg.memory(|m| m.has_focus(fid)));
                        let edit = egui::TextEdit::singleline(val).id(fid).frame(egui::Frame::NONE).font(ds::title()).char_limit(NAME_MAX * 2).align(egui::Align2::LEFT_CENTER);
                        let r = super::put(&mut *fg, ("duzenle-kutu", i), rect.shrink2(vec2(12.0, 0.0)), edit);
                        super::label(&r, egui::Role::TextInput, label);
                        if i == 0 {
                            first_rect = Some(r);
                        }
                        y = rect.bottom() + ds::S3;
                    }
                    if !*opened
                        && let Some(r) = &first_rect
                    {
                        r.request_focus();
                        if r.has_focus() {
                            *opened = true;
                        }
                    }
                    text_wrapped(fg, pos2(inner.left(), pick.bottom() + ds::S3), t!("diyalog.parca_duzenle_not"), ds::tiny(), ds::text3(), inner.width(), 3);
                    let save = Rect::from_min_size(pos2(inner.right() - 120.0, inner.bottom() - 40.0), vec2(120.0, 40.0));
                    let cancel = Rect::from_min_size(pos2(save.left() - 104.0, save.top()), vec2(96.0, 40.0));
                    if button::solid(fg, cancel, "diyalog-vazgec", t!("diyalog.vazgec"), ds::popup(), ds::text(), true).clicked() {
                        close = true;
                    }
                    let valid = !title.trim().is_empty();
                    if button::solid(fg, save, "diyalog-kaydet", t!("diyalog.kaydet"), ds::green(), Color32::BLACK, valid).clicked() {
                        self.engine.send(Cmd::EditLocal {
                            id: track.id.clone(),
                            title: title.trim().to_string(),
                            artist: artist.trim().to_string(),
                            album: album.trim().to_string(),
                            cover: cover.as_ref().map(|p| p.to_string_lossy().into_owned()),
                        });
                        done = true;
                    }
                }
                Dialog::EditLyrics { track, text: body_text, opened } => {
                    text(fg, inner.left_top(), Align2::LEFT_TOP, t!("diyalog.soz_duzenle"), ds::h2(), ds::text(), inner.width() - 40.0);
                    text(fg, inner.left_top() + vec2(0.0, 30.0), Align2::LEFT_TOP, &format!("{} — {}", track.artist, track.title), ds::small(), ds::text2(), inner.width() - 40.0);
                    if button::IconButton::new(Icon::Close, t!("ortak.kapat")).show(fg, Rect::from_center_size(pos2(inner.right() - 10.0, inner.top() + 12.0), Vec2::splat(28.0))).clicked() {
                        close = true;
                    }
                    let area = Rect::from_min_max(pos2(inner.left(), inner.top() + 58.0), pos2(inner.right(), inner.bottom() - 76.0));
                    let fid = ui.make_persistent_id("soz-duzenle");
                    field(fg, area, fg.memory(|m| m.has_focus(fid)));
                    let mut inner_ui = (*fg).new_child(egui::UiBuilder::new().max_rect(area.shrink2(vec2(12.0, 8.0))).layout(egui::Layout::top_down(egui::Align::Min)));
                    inner_ui.set_clip_rect(area.shrink(2.0).intersect(fg.clip_rect()));
                    egui::ScrollArea::vertical().id_salt("soz-duzenle-kaydir").show(&mut inner_ui, |ui| {
                        let edit = egui::TextEdit::multiline(body_text)
                            .id(fid)
                            .frame(egui::Frame::NONE)
                            .font(ds::body())
                            .desired_width(f32::INFINITY)
                            .desired_rows(16)
                            .hint_text(egui::RichText::new(t!("diyalog.soz_ipucu")).color(ds::text3()));
                        let r = ui.add(edit);
                        super::label(&r, egui::Role::TextInput, t!("diyalog.soz_duzenle"));
                        if !*opened {
                            r.request_focus();
                            if r.has_focus() {
                                *opened = true;
                            }
                        }
                    });
                    text_wrapped(fg, pos2(inner.left(), area.bottom() + ds::S2), t!("diyalog.soz_not"), ds::tiny(), ds::text3(), inner.width() - 240.0, 2);
                    let save = Rect::from_min_size(pos2(inner.right() - 120.0, inner.bottom() - 40.0), vec2(120.0, 40.0));
                    let cancel = Rect::from_min_size(pos2(save.left() - 104.0, save.top()), vec2(96.0, 40.0));
                    if button::solid(fg, cancel, "diyalog-vazgec", t!("diyalog.vazgec"), ds::popup(), ds::text(), true).clicked() {
                        close = true;
                    }
                    if button::solid(fg, save, "diyalog-kaydet", t!("diyalog.kaydet"), ds::green(), Color32::BLACK, true).clicked() {
                        self.engine.send(Cmd::SetLyricsText(track.clone(), body_text.clone()));
                        done = true;
                    }
                }
                Dialog::Confirm { title, body, confirm, action } => {
                    icons::paint_at(fg.painter(), inner.left_top() + vec2(14.0, 14.0), 26.0, Icon::Warning, ds::danger());
                    text(fg, inner.left_top() + vec2(40.0, 2.0), Align2::LEFT_TOP, title, ds::h3(), ds::text(), inner.width() - 40.0);
                    text_wrapped(fg, inner.left_top() + vec2(0.0, 44.0), body, ds::body(), ds::text2(), inner.width(), 3);
                    let g = galley(fg, confirm, ds::title_bold(), ds::text(), 240.0);
                    let ok = Rect::from_min_size(pos2(inner.right() - g.size().x - 40.0, inner.bottom() - 40.0), vec2(g.size().x + 40.0, 40.0));
                    let cancel = Rect::from_min_size(pos2(ok.left() - 104.0, ok.top()), vec2(96.0, 40.0));
                    if button::solid(fg, cancel, "onay-vazgec", t!("diyalog.vazgec"), ds::popup(), ds::text(), true).clicked() {
                        close = true;
                    }
                    let go = button::solid(fg, ok, "onay-tamam", confirm, ds::danger(), Color32::BLACK, true);
                    if go.clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                        self.confirmed(action);
                        done = true;
                    }
                }
            }
            if !(close || done) {
                self.dialog = Some(d);
            }
        });
    }

    fn confirmed(&mut self, action: &Confirmed) {
        match action {
            Confirmed::DeletePlaylist(id) => {
                // Silinen listenin sayfasındaysak geri dön.
                if self.nav.cur == crate::ui::Route::List(crate::model::ListId::Local(*id)) {
                    self.nav.back();
                }
                self.engine.send(Cmd::DeleteLocal(*id));
            }
            Confirmed::ClearCache => {
                let _ = std::fs::remove_dir_all(crate::ui::images::cache_dir());
                let _ = std::fs::create_dir_all(crate::ui::images::cache_dir());
                self.forget_images = true;
                self.engine.notify(ToastKind::Success, t!("diyalog.onbellek_temizlendi"));
            }
            Confirmed::ClearHistory => self.engine.send(Cmd::ClearHistory),
            Confirmed::ClearSearchHistory => {
                self.search_history.clear();
                self.save_search_history();
            }
            Confirmed::Logout(source) => self.engine.send(Cmd::Logout(*source)),
        }
    }
}
