//! Diyaloglar: ekranı karartan, ortada duran kart. Esc kapatır, Enter onaylar; açıkken
//! altındaki arayüz tıklama almaz. İki tür: playlist formu (oluştur/düzenle) ve onay.

use eframe::egui::{self, Align2, Color32, Key, Rect, Sense, Vec2, pos2, vec2};

use super::{button, galley, shadow, text, text_wrapped};
use crate::{
    engine::{Cmd, ToastKind},
    icons::{self, Icon},
    model::Track,
    ui::{App, ds},
};

/// Açılış animasyonunun kimliği: diyalog kapanınca sıfırlanır ki her açılışta yeniden oynasın.
pub(crate) const OPEN_ANIM: egui::Id = egui::Id::NULL;

pub(crate) fn reset_anim(ctx: &egui::Context) {
    ctx.animate_bool_with_time(OPEN_ANIM.with(()), false, 0.0);
}

pub(crate) enum Dialog {
    /// Yeni playlist (`id` yok) ya da var olanı düzenleme.
    Playlist { id: Option<i64>, name: String, description: String, add: Vec<Track>, opened: bool },
    Confirm { title: String, body: String, confirm: String, action: Confirmed },
}

/// Onaylanınca yapılacak iş.
pub(crate) enum Confirmed {
    DeletePlaylist(i64),
    ClearCache,
    ClearSearchHistory,
}

impl Dialog {
    pub fn new_playlist(name: String, add: Vec<Track>) -> Self {
        Dialog::Playlist { id: None, name, description: String::new(), add, opened: false }
    }

    pub fn edit_playlist(id: i64, name: String, description: String) -> Self {
        Dialog::Playlist { id: Some(id), name, description, add: Vec::new(), opened: false }
    }

    pub fn confirm(title: impl Into<String>, body: impl Into<String>, confirm: impl Into<String>, action: Confirmed) -> Self {
        Dialog::Confirm { title: title.into(), body: body.into(), confirm: confirm.into(), action }
    }
}

impl App {
    /// Açık diyaloğu ön katmanda çizer; kapandıysa `self.dialog` boşalır.
    pub(crate) fn dialog(&mut self, ui: &mut egui::Ui) {
        let Some(mut d) = self.dialog.take() else { return };
        let screen = ui.ctx().content_rect();
        let layer = egui::LayerId::new(egui::Order::Foreground, ui.scope_id().with("diyalog"));
        let mut fg = ui.new_child(egui::UiBuilder::new().max_rect(screen).layer_id(layer));
        // Karartma: arkadaki her şeyi örter ve tıklamayı yutar; dışarı tıklamak kapatır.
        let t = ds::anim(ui.ctx(), OPEN_ANIM.with(()), true, ds::FAST);
        fg.painter().rect_filled(screen, 0.0, Color32::from_black_alpha((150.0 * t) as u8));
        let scrim = fg.interact(screen, ui.make_persistent_id("diyalog-perde"), Sense::click());
        let w = 460.0_f32.min(screen.width() - 48.0);
        let h = match &d {
            Dialog::Playlist { .. } => 330.0,
            Dialog::Confirm { .. } => 196.0,
        };
        let card = Rect::from_center_size(screen.center() + vec2(0.0, (1.0 - t) * 16.0), vec2(w, h));
        // Kartın kendisi tıklamayı yutar (perde kapatmasın).
        fg.interact(card, ui.make_persistent_id("diyalog-kart"), Sense::click());
        shadow(&fg, card, ds::R_L, 40, [0, 16], Color32::from_black_alpha(160));
        fg.painter().rect_filled(card, ds::R_L, ds::POPUP);
        let inner = card.shrink(ds::S6);
        let mut close = scrim.clicked() || ui.input(|i| i.key_pressed(Key::Escape));
        let mut done = false;

        match &mut d {
            Dialog::Playlist { id, name, description, add, opened } => {
                let title = if id.is_some() { "Playlist'i düzenle" } else { "Yeni playlist" };
                text(&fg, inner.left_top(), Align2::LEFT_TOP, title, ds::h2(), ds::TEXT, inner.width() - 40.0);
                if button::IconButton::new(Icon::Close, "Kapat").show(&fg, Rect::from_center_size(pos2(inner.right() - 10.0, inner.top() + 12.0), Vec2::splat(28.0))).clicked() {
                    close = true;
                }
                let sub = if add.is_empty() {
                    "Spotify ve SoundCloud parçaları aynı listede durabilir.".to_string()
                } else {
                    format!("{} parça bu listeye eklenecek.", add.len())
                };
                text(&fg, inner.left_top() + vec2(0.0, 38.0), Align2::LEFT_TOP, &sub, ds::small(), ds::TEXT2, inner.width());
                // Ad
                let y = inner.top() + 76.0;
                text(&fg, pos2(inner.left(), y), Align2::LEFT_TOP, "Ad", ds::small(), ds::TEXT2, 100.0);
                let name_rect = Rect::from_min_size(pos2(inner.left(), y + 22.0), vec2(inner.width(), 42.0));
                fg.painter().rect_filled(name_rect, ds::R_S, ds::ITEM);
                let edit = egui::TextEdit::singleline(name).frame(egui::Frame::NONE).font(ds::title()).hint_text("Playlist adı").margin(egui::Margin::symmetric(12, 11));
                let r = fg.put(name_rect, edit);
                super::label(&r, egui::Role::TextInput, "Playlist adı");
                if !*opened {
                    r.request_focus();
                    *opened = true;
                }
                if r.has_focus() {
                    fg.painter().rect_stroke(name_rect, ds::R_S, egui::Stroke::new(1.5, ds::TEXT3), egui::StrokeKind::Inside);
                }
                // Açıklama
                let y2 = name_rect.bottom() + 14.0;
                text(&fg, pos2(inner.left(), y2), Align2::LEFT_TOP, "Açıklama (isteğe bağlı)", ds::small(), ds::TEXT2, inner.width());
                let desc_rect = Rect::from_min_size(pos2(inner.left(), y2 + 22.0), vec2(inner.width(), 70.0));
                fg.painter().rect_filled(desc_rect, ds::R_S, ds::ITEM);
                let de = egui::TextEdit::multiline(description).frame(egui::Frame::NONE).font(ds::body()).hint_text("Bu liste ne için?").margin(egui::Margin::symmetric(12, 10));
                let dr = fg.put(desc_rect, de);
                super::label(&dr, egui::Role::TextInput, "Açıklama");
                if dr.has_focus() {
                    fg.painter().rect_stroke(desc_rect, ds::R_S, egui::Stroke::new(1.5, ds::TEXT3), egui::StrokeKind::Inside);
                }
                let valid = !name.trim().is_empty();
                let save = Rect::from_min_size(pos2(inner.right() - 120.0, inner.bottom() - 40.0), vec2(120.0, 40.0));
                let cancel = Rect::from_min_size(pos2(save.left() - 104.0, save.top()), vec2(96.0, 40.0));
                if button::solid(&fg, cancel, "diyalog-vazgec", "Vazgeç", ds::POPUP, ds::TEXT, true).clicked() {
                    close = true;
                }
                let label = if id.is_some() { "Kaydet" } else { "Oluştur" };
                let submit = button::solid(&fg, save, "diyalog-kaydet", label, ds::GREEN, Color32::BLACK, valid).clicked()
                    || (valid && r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                if submit {
                    let (n, desc) = (name.trim().to_string(), description.trim().to_string());
                    match id {
                        Some(pid) => self.engine.send(Cmd::UpdateLocal { id: *pid, name: n, description: desc }),
                        None => self.engine.send(Cmd::CreateLocal { name: n, description: desc, add: std::mem::take(add) }),
                    }
                    done = true;
                }
            }
            Dialog::Confirm { title, body, confirm, action } => {
                icons::paint_at(fg.painter(), inner.left_top() + vec2(14.0, 14.0), 26.0, Icon::Warning, ds::DANGER);
                text(&fg, inner.left_top() + vec2(40.0, 2.0), Align2::LEFT_TOP, title, ds::h3(), ds::TEXT, inner.width() - 40.0);
                text_wrapped(&fg, inner.left_top() + vec2(0.0, 44.0), body, ds::body(), ds::TEXT2, inner.width(), 3);
                let g = galley(&fg, confirm, ds::title_bold(), ds::TEXT, 240.0);
                let ok = Rect::from_min_size(pos2(inner.right() - g.size().x - 40.0, inner.bottom() - 40.0), vec2(g.size().x + 40.0, 40.0));
                let cancel = Rect::from_min_size(pos2(ok.left() - 104.0, ok.top()), vec2(96.0, 40.0));
                if button::solid(&fg, cancel, "onay-vazgec", "Vazgeç", ds::POPUP, ds::TEXT, true).clicked() {
                    close = true;
                }
                let go = button::solid(&fg, ok, "onay-tamam", confirm, ds::DANGER, Color32::BLACK, true);
                if go.clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                    self.confirmed(action);
                    done = true;
                }
            }
        }
        if !(close || done) {
            self.dialog = Some(d);
        }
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
                self.engine.notify(ToastKind::Success, "Kapak önbelleği temizlendi");
            }
            Confirmed::ClearSearchHistory => {
                self.search_history.clear();
                self.save_search_history();
            }
        }
    }
}
