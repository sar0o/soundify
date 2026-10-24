//! Birleşik kuyruk: Spotify ve SoundCloud parçaları aynı listede, sıra/karıştırma/tekrar burada.

use crate::model::Track;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Default)]
pub struct Queue {
    pub tracks: Vec<Track>,
    /// Çalma sırası: `tracks` içine indeksler. Karıştırma kapalıyken 0..n.
    order: Vec<usize>,
    /// `order` içindeki konum.
    cursor: Option<usize>,
    pub shuffle: bool,
    pub repeat: Repeat,
}

/// Karıştırılmış çalma sırası üretir. `start` (tıklanan parça) her zaman ilk sırada olmalı.
///
/// TODO(sarp): Şu an düz Fisher–Yates. Spotify'ın meşhur sorunu: tamamen rastgele
/// karıştırma aynı sanatçıyı arka arkaya getirebiliyor ve insanlara "rastgele değil"
/// gibi geliyor. İstersen burada sanatçıları listeye yayan bir karıştırma yazabilirsin
/// (`tracks[i].artist` elinde). 5–10 satırlık bir iş; imza aynı kaldıkça başka hiçbir
/// yer değişmez.
fn shuffle_order(tracks: &[Track], start: usize) -> Vec<usize> {
    use rand::seq::SliceRandom;
    let mut rest: Vec<usize> = (0..tracks.len()).filter(|&i| i != start).collect();
    rest.shuffle(&mut rand::rng());
    let mut order = Vec::with_capacity(tracks.len());
    order.push(start);
    order.extend(rest);
    order
}

impl Queue {
    /// Bir listeden çalmaya başla: kuyruk o liste olur, `start` çalar.
    pub fn set(&mut self, tracks: Vec<Track>, start: usize) {
        self.tracks = tracks;
        self.rebuild_order(start);
    }

    fn rebuild_order(&mut self, current: usize) {
        if self.tracks.is_empty() {
            self.order.clear();
            self.cursor = None;
            return;
        }
        if self.shuffle {
            self.order = shuffle_order(&self.tracks, current);
            self.cursor = Some(0);
        } else {
            self.order = (0..self.tracks.len()).collect();
            self.cursor = Some(current);
        }
    }

    pub fn current_index(&self) -> Option<usize> {
        self.cursor.map(|c| self.order[c])
    }

    pub fn current(&self) -> Option<&Track> {
        self.current_index().map(|i| &self.tracks[i])
    }

    pub fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        if let Some(cur) = self.current_index() {
            self.rebuild_order(cur);
        }
    }

    pub fn cycle_repeat(&mut self) {
        self.repeat = match self.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
    }

    /// Parça kendiliğinden bittiğinde ya da "sonraki"ye basıldığında.
    /// `auto` true ise "tekrar: tek parça" geçerli; kullanıcı elle atladıysa atlar.
    pub fn advance(&mut self, auto: bool) -> Option<&Track> {
        let c = self.cursor?;
        if auto && self.repeat == Repeat::One {
            return self.current();
        }
        let next = if c + 1 < self.order.len() {
            c + 1
        } else if self.repeat == Repeat::Off {
            return None;
        } else {
            0
        };
        self.cursor = Some(next);
        self.current()
    }

    /// "Önceki": parçanın başındaysak bir öncekine, değilsek (3 sn'den sonra) başa sar.
    /// `None` dönerse çağıran taraf mevcut parçayı başa sarmalı.
    pub fn back(&mut self, position_ms: u64) -> Option<&Track> {
        let c = self.cursor?;
        if position_ms > 3000 || c == 0 {
            return None;
        }
        self.cursor = Some(c - 1);
        self.current()
    }

    /// Sıradaki parçayı önden indirebilmek için (SoundCloud ön-yükleme).
    pub fn peek_next(&self) -> Option<&Track> {
        let c = self.cursor?;
        if self.repeat == Repeat::One {
            return self.current();
        }
        let n = if c + 1 < self.order.len() { c + 1 } else if self.repeat == Repeat::All { 0 } else { return None };
        Some(&self.tracks[self.order[n]])
    }

    /// Mevcut parçanın hemen arkasına ekle ("Sıradaki olarak çal").
    pub fn play_next(&mut self, track: Track) {
        self.tracks.push(track);
        let idx = self.tracks.len() - 1;
        match self.cursor {
            Some(c) => self.order.insert(c + 1, idx),
            None => {
                self.order.push(idx);
            }
        }
    }

    /// Kuyruğun sonuna ekle.
    pub fn enqueue(&mut self, track: Track) {
        self.tracks.push(track);
        self.order.push(self.tracks.len() - 1);
    }

    /// Arayüzdeki kuyruk paneli için: (sıradaki konum, parça) çiftleri.
    pub fn upcoming(&self, limit: usize) -> impl Iterator<Item = (usize, &Track)> {
        let start = self.cursor.map(|c| c + 1).unwrap_or(0);
        self.order.iter().enumerate().skip(start).take(limit).map(|(pos, &i)| (pos, &self.tracks[i]))
    }

    /// Kuyruk panelinde bir parçaya tıklanınca oraya atla.
    pub fn jump_to(&mut self, pos: usize) -> Option<&Track> {
        if pos < self.order.len() {
            self.cursor = Some(pos);
        }
        self.current()
    }

    /// Spotify meta verisi sonradan gelince kuyruktaki kopyaları da güncelle.
    pub fn fill_meta(&mut self, t: &Track) {
        for q in self.tracks.iter_mut().filter(|q| q.key() == t.key()) {
            *q = t.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Source;

    fn tracks(n: usize) -> Vec<Track> {
        (0..n).map(|i| Track::stub(Source::Spotify, i.to_string())).collect()
    }

    #[test]
    fn plays_in_order_and_stops_at_end() {
        let mut q = Queue::default();
        q.set(tracks(3), 1);
        assert_eq!(q.current().unwrap().id, "1");
        assert_eq!(q.advance(true).unwrap().id, "2");
        assert!(q.advance(true).is_none());
    }

    #[test]
    fn repeat_all_wraps_and_repeat_one_sticks_only_when_auto() {
        let mut q = Queue::default();
        q.set(tracks(2), 1);
        q.repeat = Repeat::All;
        assert_eq!(q.advance(true).unwrap().id, "0");
        q.repeat = Repeat::One;
        assert_eq!(q.advance(true).unwrap().id, "0");
        assert_eq!(q.advance(false).unwrap().id, "1");
    }

    #[test]
    fn shuffle_keeps_current_first_and_visits_all() {
        let mut q = Queue::default();
        q.shuffle = true;
        q.set(tracks(50), 7);
        let mut seen = vec![q.current().unwrap().id.clone()];
        while let Some(t) = q.advance(true) {
            seen.push(t.id.clone());
        }
        assert_eq!(seen[0], "7");
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 50);
    }

    #[test]
    fn back_restarts_after_three_seconds() {
        let mut q = Queue::default();
        q.set(tracks(3), 2);
        assert!(q.back(5000).is_none());
        assert_eq!(q.back(1000).unwrap().id, "1");
    }

    #[test]
    fn play_next_inserts_after_current() {
        let mut q = Queue::default();
        q.set(tracks(3), 0);
        q.play_next(Track::stub(Source::SoundCloud, "sc".into()));
        assert_eq!(q.advance(false).unwrap().id, "sc");
        assert_eq!(q.advance(false).unwrap().id, "1");
    }
}
