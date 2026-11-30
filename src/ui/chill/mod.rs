//! Chill Vibes'ın kendi ekranları (design/refs/2-chill-vibes.webp). Tema seçilince çerçeve
//! (`frame`: üst sekmeler, kapaklı "Son çalınanlar", buzlu içerik kartı, sağ kart sütunu, tam
//! genişlik oynatıcı) ve her sayfa bu modülden çizilir.
//!
//! Yalnız çizim ayrıdır: veri (`list_view` gibi görünüm modelleri), komutlar ve eylemler
//! (`apply_list_hero`, `play_list`, menüler) varsayılan temayla ortak. Böylece bir özellik iki
//! kez yazılmaz; `covers` testleri hangi rotanın Chill ekranı olduğunu denetler.

mod album;
mod artist;
mod frame;
mod home;
pub(crate) mod kit;
mod library;
mod list;

use eframe::egui::{self, Rect};

pub(crate) use kit::section;

use super::{App, Route, ds};

/// Chill ekranları etkin mi (masaüstünde üst sekmeli tema; telefonda ortak telefon düzeni).
pub(crate) fn active() -> bool {
    ds::look().nav == super::theme::Nav::TopTabs && !ds::phone()
}

/// Bu rotanın Chill'e özgü ekranı var mı (yoksa ortak sayfa kartın içinde çizilir).
pub(crate) fn covers(r: &Route) -> bool {
    matches!(r, Route::List(_) | Route::Album(_) | Route::Library | Route::Albums | Route::Artists | Route::MadeForYou | Route::NewReleases | Route::Artist(_) | Route::Discography(_) | Route::Home)
}

impl App {
    /// İçerik kartı: Chill ekranı varsa kartın tamamına (kenardan kenara afiş, tablo), yoksa
    /// ortak sayfa kartın iç boşluklu alanına.
    pub(crate) fn chill_page_area(&mut self, ui: &mut egui::Ui, card: Rect, content: Rect) {
        let route = self.nav.cur.clone();
        if !covers(&route) {
            return self.page_area(ui, content);
        }
        super::pages::clear_page_marks(ui.ctx());
        let mut child = self.page_child(ui, card);
        let card = child.max_rect();
        match &route {
            Route::Home => self.chill_home(&mut child, card),
            Route::List(id) => self.chill_list(&mut child, card, id),
            Route::Album(key) => self.chill_album(&mut child, card, key),
            Route::Library => self.chill_library(&mut child, card),
            Route::Albums => self.chill_albums(&mut child, card),
            Route::Artists => self.chill_artists(&mut child, card),
            Route::MadeForYou => self.chill_made_for_you(&mut child, card),
            Route::NewReleases => self.chill_new_releases(&mut child, card),
            Route::Artist(key) => self.chill_artist(&mut child, card, key),
            Route::Discography(key) => self.chill_discography(&mut child, card, key),
            _ => {}
        }
    }
}
