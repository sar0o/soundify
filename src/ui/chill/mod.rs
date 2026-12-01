//! Chill Vibes'ın kendi ekranları (design/refs/2-chill-vibes.webp). Tema seçilince çerçeve
//! (`frame`: üst sekmeler, kapaklı "Son çalınanlar", buzlu içerik kartı, sağ kart sütunu, tam
//! genişlik oynatıcı) ve her sayfa bu modülden çizilir.
//!
//! Yalnız çizim ayrıdır: veri (`list_view` gibi görünüm modelleri), komutlar ve eylemler
//! (`apply_list_hero`, `play_list`, menüler) varsayılan temayla ortak. Böylece bir özellik iki
//! kez yazılmaz; `covers` testleri hangi rotanın Chill ekranı olduğunu denetler.

mod album;
mod cover_fx;
mod artist;
mod discover;
mod frame;
mod home;
pub(crate) mod kit;
mod library;
mod list;
mod listen;
mod now;
mod player;
pub(crate) mod prefs;
pub(crate) mod spec;

use eframe::egui::{self, Rect};

pub(crate) use kit::section;

use super::{App, Route, ds};

/// Chill ekranları etkin mi (masaüstünde üst sekmeli tema; telefonda ortak telefon düzeni).
pub(crate) fn active() -> bool {
    ds::look().nav == super::theme::Nav::TopTabs && !ds::phone()
}

impl App {
    /// İçerik kartı: her rotanın Chill ekranı kartın tamamına çizilir (kenardan kenara afiş,
    /// tablo; iç boşluklu sayfalar kendi boşluğunu bırakır).
    ///
    /// Eşleme bilerek joker kolsuz: yeni bir rota eklenince Chill ekranı yazılmadan derlenmez.
    pub(crate) fn chill_page_area(&mut self, ui: &mut egui::Ui, card: Rect) {
        let route = self.nav.cur.clone();
        super::pages::clear_page_marks(ui.ctx());
        // Afişli ekranlarda geçişi afiş yapar (eski kapak yenisine çapraz söner, başlık
        // aşağıdan çıkar, tablo solarak gelir); bütün sayfa solsaydı çapraz geçiş görünmezdi.
        let banner = matches!(route, Route::List(_) | Route::Album(_) | Route::Artist(_));
        let mut child = if banner {
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(card).layout(egui::Layout::top_down(egui::Align::Min)));
            c.set_clip_rect(card.intersect(ui.clip_rect()));
            c
        } else {
            self.page_child(ui, card)
        };
        let card = child.max_rect();
        match &route {
            Route::Home => self.chill_home(&mut child, card),
            Route::Search => self.chill_search(&mut child, card),
            Route::Browse => self.chill_browse(&mut child, card),
            Route::Category(uri) => self.chill_category(&mut child, card, uri),
            Route::Radio => self.chill_radio(&mut child, card),
            Route::Podcasts => self.chill_podcasts(&mut child, card),
            Route::NowPlaying => self.chill_now(&mut child, card),
            Route::Queue => self.chill_queue(&mut child, card),
            Route::Profile => self.chill_profile(&mut child, card),
            Route::Stats => self.chill_stats(&mut child, card),
            Route::Settings => self.chill_settings(&mut child, card),
            Route::List(id) => self.chill_list(&mut child, card, id),
            Route::Album(key) => self.chill_album(&mut child, card, key),
            Route::Library => self.chill_library(&mut child, card),
            Route::Albums => self.chill_albums(&mut child, card),
            Route::Artists => self.chill_artists(&mut child, card),
            Route::MadeForYou => self.chill_made_for_you(&mut child, card),
            Route::NewReleases => self.chill_new_releases(&mut child, card),
            Route::Artist(key) => self.chill_artist(&mut child, card, key),
            Route::Discography(key) => self.chill_discography(&mut child, card, key),
        }
    }
}
