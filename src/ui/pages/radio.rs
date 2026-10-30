//! Radyo: sık dinlediğin sanatçılardan ve son çaldığın parçalardan istasyonlar. İstasyon,
//! servisin kendi benzerlik verisiyle kurulur (Spotify radyosu, SoundCloud "related").
//! Çalan istasyonun sıradaki parçaları en üstte.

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
        scroll(ui, "radyo", |ui| {
            self.page_title(ui, "Radyo", Some("Sevdiğin sanatçılardan ve parçalardan kesintisiz istasyonlar"));
            if let Some(st) = &station {
                open_queue = kit::section(ui, "calan-istasyon", &format!("Şu an: {}", st.name), Some("Kuyruğu aç"));
                let (tracks, _, _) = self.tracks_of(&ListId::Radio);
                let tl = TrackList { added: false, ..TrackList::new("istasyon", PlayAs::List(ListId::Radio)) };
                let rows: Vec<usize> = (0..tracks.len().min(8)).collect();
                self.track_rows(ui, &tl, &tracks, &rows, None);
            }
            if !artists.is_empty() {
                kit::section(ui, "sanatci-radyo", "Sanatçı radyoları", None);
                let cards: Vec<Card> = artists
                    .iter()
                    .take(12)
                    .map(|a| Card::new(format!("{} radyosu", a.name), "Benzer sanatçılarla", a.image.clone()).art(Art::Round).playing(station.as_ref().is_some_and(|s| s.name.starts_with(&a.name))))
                    .collect();
                if let Some((i, o)) = self.card_row(ui, "sanatci-radyo", &cards, 150.0)
                    && (o.open || o.play)
                {
                    match self.artist_tracks(&artists[i].key).into_iter().next() {
                        Some(seed) => self.engine.send(Cmd::StartRadio(seed)),
                        None => self.engine.notify(crate::engine::ToastKind::Error, "Bu sanatçının kütüphanende parçası yok"),
                    }
                }
            }
            if !seeds.is_empty() {
                kit::section(ui, "parca-radyo", "Son dinlediklerinden", None);
                let cards: Vec<Card> = seeds.iter().map(|t| Card::new(format!("{} radyosu", t.title), t.artist.clone(), t.artwork.clone()).source(t.source)).collect();
                if let Some((i, o)) = self.card_row(ui, "parca-radyo", &cards, 150.0)
                    && (o.open || o.play)
                {
                    self.engine.send(Cmd::StartRadio(seeds[i].clone()));
                }
            }
            for (salt, title, list) in [("begeni-radyo", "Beğenilerinden", &sp_seeds), ("sc-radyo", "SoundCloud istasyonları", &sc_seeds)] {
                if list.is_empty() {
                    continue;
                }
                kit::section(ui, salt, title, None);
                let cards: Vec<Card> = list.iter().map(|t| Card::new(format!("{} radyosu", t.artist.split(", ").next().unwrap_or(&t.artist)), format!("{} ve benzerleri", t.title), t.artwork.clone()).source(t.source)).collect();
                if let Some((i, o)) = self.card_row(ui, salt, &cards, 150.0)
                    && (o.open || o.play)
                {
                    self.engine.send(Cmd::StartRadio(list[i].clone()));
                }
            }
            if artists.is_empty() && seeds.is_empty() && sp_seeds.is_empty() && sc_seeds.is_empty() && station.is_none() {
                states::empty(ui, "radyo-bos", Icon::Radio, "İstasyon için biraz dinleme gerek", "Beğendiğin ve dinlediğin parçalardan istasyonlar burada oluşur. Bir parçaya sağ tıklayıp “Parça radyosuna git” de diyebilirsin.", None);
            }
            ui.add_space(ds::S4);
        });
        if open_queue {
            self.go(crate::ui::Route::Queue);
        }
    }
}
