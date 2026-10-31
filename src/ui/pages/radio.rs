//! Radyo: sık dinlediğin sanatçılardan ve son çaldığın parçalardan istasyonlar. İstasyon,
//! servisin kendi benzerlik verisiyle kurulur (Spotify radyosu, SoundCloud "related").
//! Çalan istasyonun sıradaki parçaları en üstte. Karta tıklayınca istasyon kendi sayfasında
//! (kapak mozaiği, parçalar) açılır; oynat düğmesi doğrudan çalar.

use eframe::egui;

use super::scroll;
use crate::{
    engine::Cmd,
    icons::Icon,
    model::{Context, ListId, Source},
    ui::{
        App, ds,
        kit::{
            self,
            card::{Art, Card},
            states,
            track::{PlayAs, TrackList},
        },
    },
};

impl App {
    pub(crate) fn radio_page(&mut self, ui: &mut egui::Ui) {
        let now = self.now();
        let station = now.context.clone().filter(|c| matches!(c.ctx, Context::Radio(..)));
        let artists = self.top_artists();
        let (recent, _, _) = self.tracks_of(&ListId::Recent);
        let mut seen = std::collections::HashSet::new();
        let seeds: Vec<_> = recent.iter().filter(|t| t.is_loaded() && seen.insert(t.artist_key())).take(12).cloned().collect();
        // Beğenilerden: her servisten, sanatçısı farklı parçalar (dinleme geçmişi az olsa da dolu).
        let (liked, _, _) = self.tracks_of(&ListId::LikedAll);
        let pick = |src: Source, seen: &mut std::collections::HashSet<String>| -> Vec<crate::model::Track> {
            liked.iter().filter(|t| t.source == src && t.is_loaded() && seen.insert(t.artist_key())).take(12).cloned().collect()
        };
        let sp_seeds = pick(Source::Spotify, &mut seen);
        let sc_seeds = pick(Source::SoundCloud, &mut seen);
        let mut open_queue = false;
        // Karta tıklamak istasyonun sayfasını açar (çalmaz); oynat düğmesi doğrudan çalar.
        let mut open: Option<(crate::model::Track, bool)> = None;
        scroll(ui, "radyo", |ui| {
            self.page_title(ui, t!("sayfalar.radyo"), Some(t!("radyo.alt")));
            if let Some(st) = &station {
                open_queue = kit::section(ui, "calan-istasyon", &t!("radyo.su_an", ad = st.name), Some(t!("radyo.kuyrugu_ac")));
                let (tracks, _, _) = self.tracks_of(&ListId::Radio);
                let tl = TrackList { added: false, ..TrackList::new("istasyon", PlayAs::List(ListId::Radio)) };
                let rows: Vec<usize> = (0..tracks.len().min(8)).collect();
                self.track_rows(ui, &tl, &tracks, &rows, None);
            }
            if !artists.is_empty() {
                kit::section(ui, "sanatci-radyo", t!("radyo.sanatci_radyolari"), None);
                let cards: Vec<Card> = artists
                    .iter()
                    .take(12)
                    .map(|a| Card::new(t!("radyo.radyosu", ad = a.name), t!("radyo.benzer_sanatcilarla"), a.image.clone()).art(Art::Round).playing(station.as_ref().is_some_and(|s| s.name.starts_with(&a.name))))
                    .collect();
                if let Some((i, o)) = self.card_row(ui, "sanatci-radyo", &cards, 150.0)
                    && (o.open || o.play)
                {
                    match self.artist_tracks(&artists[i].key).into_iter().next() {
                        Some(seed) => open = Some((seed, o.play)),
                        None => self.engine.notify(crate::engine::ToastKind::Error, t!("radyo.parca_yok")),
                    }
                }
            }
            if !seeds.is_empty() {
                kit::section(ui, "parca-radyo", t!("radyo.son_dinlediklerinden"), None);
                let cards: Vec<Card> = seeds.iter().map(|t| Card::new(t!("radyo.radyosu", ad = t.title), t.artist.clone(), t.artwork.clone()).source(t.source)).collect();
                if let Some((i, o)) = self.card_row(ui, "parca-radyo", &cards, 150.0)
                    && (o.open || o.play)
                {
                    open = Some((seeds[i].clone(), o.play));
                }
            }
            for (salt, title, list) in [("begeni-radyo", t!("radyo.begenilerinden"), &sp_seeds), ("sc-radyo", t!("radyo.sc_istasyonlari"), &sc_seeds)] {
                if list.is_empty() {
                    continue;
                }
                kit::section(ui, salt, title, None);
                let cards: Vec<Card> = list.iter().map(|t| Card::new(t!("radyo.radyosu", ad = t.artist.split(", ").next().unwrap_or(&t.artist)), t!("radyo.ve_benzerleri", ad = t.title), t.artwork.clone()).source(t.source)).collect();
                if let Some((i, o)) = self.card_row(ui, salt, &cards, 150.0)
                    && (o.open || o.play)
                {
                    open = Some((list[i].clone(), o.play));
                }
            }
            if artists.is_empty() && seeds.is_empty() && sp_seeds.is_empty() && sc_seeds.is_empty() && station.is_none() {
                states::empty(ui, "radyo-bos", Icon::Radio, t!("radyo.bos"), t!("radyo.bos_ipucu"), None);
            }
            ui.add_space(ds::S4);
        });
        if open_queue {
            self.go(crate::ui::Route::Queue);
        }
        match open {
            Some((seed, true)) => self.engine.send(Cmd::StartRadio(seed)),
            Some((seed, false)) => {
                self.engine.send(Cmd::OpenStation(seed));
                self.go(crate::ui::Route::List(ListId::Station));
            }
            None => {}
        }
    }
}
