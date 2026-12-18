//! Keşif ekranları: Arama, Göz at, Kategori, Radyo, Podcast'ler, Kuyruk. Her biri üstte kolajlı
//! başlık afişi (sayfanın konusu, alt satır, ilgili kapaklar) ve altında sayfanın içeriği Chill
//! bileşenleriyle (gri hap sekmeler, büyük kapaklı kartlar, buzlu tablo).

use eframe::egui::{self, Rect, pos2};

use crate::{
    model::{Context, ListId},
    ui::{App, ds},
};

impl App {
    /// Başlık afişi + içerik: sayfanın kendi başlığı çizilmez, içeriği afişin altında yan
    /// boşluklu alanda (kendi kaydırmasıyla).
    pub(crate) fn chill_wrapped(&mut self, ui: &mut egui::Ui, card: Rect, title: &str, meta: &str, covers: &[Option<String>], page: impl FnOnce(&mut Self, &mut egui::Ui)) {
        let top = self.chill_head(ui, card, title, meta, covers);
        let inner = Rect::from_min_max(pos2(card.left() + 32.0, top + ds::S4), pos2(card.right() - 20.0, card.bottom()));
        let mut c = ui.new_child(egui::UiBuilder::new().id_salt(("chill-sarili", title)).max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
        c.set_clip_rect(inner.intersect(ui.clip_rect()));
        c.set_width(inner.width() - 12.0);
        self.chill_titled = true;
        page(self, &mut c);
        self.chill_titled = false;
    }

    pub(crate) fn chill_search(&mut self, ui: &mut egui::Ui, card: Rect) {
        let q = self.search.trim().to_string();
        let covers: Vec<Option<String>> = {
            let st = self.engine.state.lock().unwrap();
            if st.search.query == q {
                st.search.albums.iter().map(|a| a.image.clone()).chain(st.search.artists.iter().map(|a| a.image.clone())).collect()
            } else {
                Vec::new()
            }
        };
        let (title, meta) = if q.is_empty() { (t!("chill.arama_bos").to_string(), t!("chill.arama_bos_alt").to_string()) } else { (format!("“{q}”"), t!("chill.arama_alt").to_string()) };
        self.chill_wrapped(ui, card, &title, &meta, &covers, |app, ui| app.search_page(ui));
    }

    pub(crate) fn chill_browse(&mut self, ui: &mut egui::Ui, card: Rect) {
        let covers: Vec<Option<String>> = self.engine.state.lock().unwrap().browse.iter().map(|c| c.image.clone()).collect();
        self.chill_wrapped(ui, card, t!("gozat.baslik"), t!("gozat.alt"), &covers, |app, ui| app.browse_page(ui));
    }

    pub(crate) fn chill_category(&mut self, ui: &mut egui::Ui, card: Rect, uri: &str) {
        let (title, covers) = {
            let st = self.engine.state.lock().unwrap();
            let t = st.browse.iter().find(|c| c.uri == uri).map(|c| c.title.clone()).unwrap_or_else(|| t!("gozat.kategori").into());
            let covers: Vec<Option<String>> = st.browse_pages.get(uri).map(|sh| sh.iter().flat_map(|s| s.playlists.iter().map(|p| p.image.clone())).collect()).unwrap_or_default();
            (t, covers)
        };
        self.chill_wrapped(ui, card, &title, t!("gozat.kategori"), &covers, |app, ui| app.category_page(ui, uri));
    }

    pub(crate) fn chill_radio(&mut self, ui: &mut egui::Ui, card: Rect) {
        let (recent, _, _) = self.tracks_of(&ListId::Recent);
        let covers: Vec<Option<String>> = recent.iter().map(|t| t.artwork.clone()).collect();
        let now = self.now();
        let meta = match now.context.as_ref().filter(|c| matches!(c.ctx, Context::Radio(..))) {
            Some(c) => t!("radyo.su_an", ad = c.name),
            None => t!("radyo.alt").to_string(),
        };
        self.chill_wrapped(ui, card, t!("sayfalar.radyo"), &meta, &covers, |app, ui| app.radio_page(ui));
    }

    pub(crate) fn chill_podcasts(&mut self, ui: &mut egui::Ui, card: Rect) {
        let covers: Vec<Option<String>> = match &self.engine.state.lock().unwrap().podcasts {
            Some(Ok(l)) => l.iter().map(|s| s.image.clone()).collect(),
            _ => Vec::new(),
        };
        self.chill_wrapped(ui, card, t!("podcast.baslik"), t!("chill.podcast_alt"), &covers, |app, ui| app.podcasts_page(ui));
    }
}

impl App {
    /// İç boşluklu sayfa (kendi afişi ortak `hero` üstünden Chill afişi olan sayfalar).
    pub(crate) fn chill_padded(&mut self, ui: &mut egui::Ui, card: Rect, page: impl FnOnce(&mut Self, &mut egui::Ui)) {
        let inner = Rect::from_min_max(pos2(card.left() + 32.0, card.top() + 24.0), pos2(card.right() - 20.0, card.bottom()));
        let mut c = ui.new_child(egui::UiBuilder::new().id_salt("chill-ic").max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
        c.set_clip_rect(inner.intersect(ui.clip_rect()));
        page(self, &mut c);
    }

    pub(crate) fn chill_profile(&mut self, ui: &mut egui::Ui, card: Rect) {
        self.chill_padded(ui, card, |app, ui| app.profile_page(ui));
    }

    pub(crate) fn chill_stats(&mut self, ui: &mut egui::Ui, card: Rect) {
        let covers: Vec<Option<String>> = self.top_artists().into_iter().map(|a| a.image).collect();
        let (today_ms, _) = self.today_summary(ui.ctx());
        let meta = if today_ms > 0 { t!("tema.bugun", sure = crate::ui::data::fmt_long(today_ms)) } else { t!("tema.bugun_yok").to_string() };
        self.chill_wrapped(ui, card, t!("istatistik.baslik"), &meta, &covers, |app, ui| app.stats_page(ui));
    }

    pub(crate) fn chill_settings(&mut self, ui: &mut egui::Ui, card: Rect) {
        self.chill_padded(ui, card, |app, ui| app.settings_page(ui));
    }
}
