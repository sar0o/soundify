//! Birleşik kuyruk: Spotify ve SoundCloud parçaları aynı sırada.
//!
//! Spotify'ın modeli: çalınan **bağlam** (bir liste, albüm, radyo; kendi çalma sırasıyla) ile
//! kullanıcının elle eklediği **sıra** ayrı tutulur. "Sonraki" önce elle eklenenleri çalar,
//! sonra bağlamın kaldığı yerden devam eder. Karıştırma yalnız bağlamın sırasını değiştirir;
//! elle eklenenler oldukları yerde kalır.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::model::{Source, Track};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

/// Kuyruk ekranındaki bir satır: elle eklenenlerden biri ya da bağlamın sıradaki parçası.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueItem {
    /// `manual` içindeki konum.
    Manual(usize),
    /// Bağlamın çalma sırasındaki konum (`upcoming` bunu verir).
    Context(usize),
}

#[derive(Default)]
pub struct Queue {
    /// Bağlamın parçaları (liste sırasıyla).
    tracks: Vec<Track>,
    /// Çalma sırası: `tracks` içine indeksler. Karıştırma kapalıyken 0..n.
    order: Vec<usize>,
    /// Bağlamda en son çalınan parçanın `order` içindeki konumu.
    cursor: Option<usize>,
    /// Elle eklenenler ("Sırada"); bağlamdan önce çalar.
    manual: VecDeque<Track>,
    /// `manual`'ın başındaki "sıradaki olarak çal" eklemelerinin sayısı. Ardışık eklemeler
    /// eklendikleri sırayla çalsın diye yenisi bunların arkasına girer.
    next_inserts: usize,
    current: Option<Track>,
    /// Çalan parça elle kuyruktan mı geldi (o zaman bağlamın imleci yerinde bekler).
    from_manual: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
}

/// Karıştırılmış çalma sırası üretir. `start` (tıklanan parça) her zaman ilk sırada olmalı.
///
/// Aynı sanatçının parçaları art arda gelmesin diye sanatçıya göre yayılır: her adımda son
/// çalınan sanatçıdan farklı olan en kalabalık gruptan rastgele bir parça seçilir. Tamamen
/// rastgele Fisher–Yates aynı sanatçıyı arka arkaya getirebiliyor ve "rastgele değil" gibi
/// geliyordu. Tek sanatçı baskın olduğunda (başka seçenek yoksa) art ardalar korunur.
fn shuffle_order(tracks: &[Track], start: usize) -> Vec<usize> {
    use rand::seq::SliceRandom;
    use std::collections::HashMap;
    let mut rng = rand::rng();
    let mut order = Vec::with_capacity(tracks.len());
    order.push(start);
    // Kalan parçaları sanatçı anahtarına göre grupla; grup içi sıra rastgele.
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for i in 0..tracks.len() {
        if i != start {
            groups.entry(tracks[i].artist_key()).or_default().push(i);
        }
    }
    for v in groups.values_mut() {
        v.shuffle(&mut rng);
    }
    let mut last = tracks[start].artist_key();
    while !groups.is_empty() {
        // Son çalınan sanatçıdan farklı, en kalabalık grubu seç; yalnız o kaldıysa onu kullan.
        let mut best: Option<&String> = None;
        let mut best_len = 0usize;
        for (k, v) in &groups {
            if k.as_str() != last.as_str() && v.len() > best_len {
                best = Some(k);
                best_len = v.len();
            }
        }
        let key = best.cloned().or_else(|| groups.keys().next().cloned()).unwrap();
        let g = groups.get_mut(&key).unwrap();
        order.push(g.pop().unwrap());
        if g.is_empty() {
            groups.remove(&key);
        }
        last = key;
    }
    order
}

/// Kalıcılık için kuyruğun özeti: parçalar kimlikleriyle (meta veri önbellekten tamamlanır).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct QueueSnapshot {
    pub tracks: Vec<(Source, String)>,
    pub order: Vec<usize>,
    pub cursor: Option<usize>,
    pub manual: Vec<(Source, String)>,
    pub current: Option<(Source, String)>,
    pub from_manual: bool,
}

fn key_of(t: &Track) -> (Source, String) {
    (t.source, t.id.clone())
}

impl Queue {
    /// Bir bağlamdan çalmaya başla: `start` çalar, elle eklenenler korunur.
    pub fn set(&mut self, tracks: Vec<Track>, start: usize) {
        self.tracks = tracks;
        if self.tracks.is_empty() {
            self.order.clear();
            self.cursor = None;
            return;
        }
        let start = start.min(self.tracks.len() - 1);
        if self.shuffle {
            self.order = shuffle_order(&self.tracks, start);
            self.cursor = Some(0);
        } else {
            self.order = (0..self.tracks.len()).collect();
            self.cursor = Some(start);
        }
        self.current = Some(self.tracks[start].clone());
        self.from_manual = false;
    }

    pub fn current(&self) -> Option<&Track> {
        self.current.as_ref()
    }

    /// Bağlamdaki parça çalıyorsa onun liste içindeki indeksi.
    pub fn context_index(&self) -> Option<usize> {
        if self.from_manual { None } else { self.cursor.map(|c| self.order[c]) }
    }

    pub fn context_len(&self) -> usize {
        self.tracks.len()
    }

    pub fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        let Some(c) = self.cursor else { return };
        let cur = self.order[c];
        // Yalnız sıradakiler karışır/düzelir: kullanıcının kuyruktan çıkardıkları geri gelmesin.
        let kept: std::collections::HashSet<usize> = self.order.iter().copied().collect();
        if self.shuffle {
            self.order = shuffle_order(&self.tracks, cur).into_iter().filter(|i| kept.contains(i)).collect();
            self.cursor = self.order.iter().position(|&i| i == cur);
        } else {
            let mut order: Vec<usize> = kept.into_iter().collect();
            order.sort_unstable();
            self.cursor = order.iter().position(|&i| i == cur);
            self.order = order;
        }
    }

    pub fn cycle_repeat(&mut self) {
        self.repeat = match self.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
    }

    /// Bağlamda sıradaki konum (sona gelindiyse "tümünü tekrarla"da başa sarar).
    fn next_pos(&self) -> Option<usize> {
        if self.order.is_empty() {
            return None;
        }
        // Elle eklenen bir parçadan dönerken bağlamın imlecindeki parça zaten çalmıştı.
        let n = match self.cursor {
            Some(c) => c + 1,
            None => 0,
        };
        if n < self.order.len() {
            Some(n)
        } else if self.repeat == Repeat::All {
            Some(0)
        } else {
            None
        }
    }

    /// Parça kendiliğinden bittiğinde ya da "sonraki"ye basıldığında. `auto` true ise
    /// "tekrar: tek parça" geçerli; kullanıcı elle atladıysa atlar. Sıra bittiyse `None`
    /// (çalan parça yerinde kalır, oynat'a basınca yeniden başlar).
    pub fn advance(&mut self, auto: bool) -> Option<&Track> {
        if auto && self.repeat == Repeat::One && self.current.is_some() {
            return self.current.as_ref();
        }
        if let Some(t) = self.manual.pop_front() {
            self.next_inserts = self.next_inserts.saturating_sub(1);
            self.current = Some(t);
            self.from_manual = true;
            return self.current.as_ref();
        }
        let n = self.next_pos()?;
        self.cursor = Some(n);
        self.current = Some(self.tracks[self.order[n]].clone());
        self.from_manual = false;
        self.current.as_ref()
    }

    /// "Önceki": 3 sn'den sonra başa sar (`None`, çağıran başa sarar). Elle eklenen bir
    /// parçadaysak bağlamın son parçasına, bağlamdaysak bir öncekine döner.
    pub fn back(&mut self, position_ms: u64) -> Option<&Track> {
        if position_ms > 3000 {
            return None;
        }
        let c = self.cursor?;
        let p = if self.from_manual {
            c
        } else if c > 0 {
            c - 1
        } else if self.repeat == Repeat::All && self.order.len() > 1 {
            self.order.len() - 1
        } else {
            return None;
        };
        self.cursor = Some(p);
        self.current = Some(self.tracks[self.order[p]].clone());
        self.from_manual = false;
        self.current.as_ref()
    }

    /// "Önceki"nin döneceği bir parça var mı (konum 3 sn'den önceyken).
    pub fn has_prev(&self) -> bool {
        let Some(c) = self.cursor else { return false };
        self.from_manual || c > 0 || (self.repeat == Repeat::All && self.order.len() > 1)
    }

    /// Sıradaki parça (SoundCloud ön-yükleme ve Spotify ön-yükleme için).
    pub fn peek_next(&self) -> Option<&Track> {
        if self.repeat == Repeat::One {
            return self.current.as_ref();
        }
        if let Some(t) = self.manual.front() {
            return Some(t);
        }
        self.next_pos().map(|n| &self.tracks[self.order[n]])
    }

    /// "Sıradaki olarak çal": önceki "sıradaki" eklemelerin arkasına, kuyruğun önüne.
    pub fn play_next(&mut self, track: Track) {
        let at = self.next_inserts.min(self.manual.len());
        self.manual.insert(at, track);
        self.next_inserts = at + 1;
    }

    /// "Kuyruğa ekle": elle eklenenlerin sonuna.
    pub fn enqueue(&mut self, track: Track) {
        self.manual.push_back(track);
    }

    pub fn manual(&self) -> impl Iterator<Item = &Track> {
        self.manual.iter()
    }

    pub fn manual_len(&self) -> usize {
        self.manual.len()
    }

    /// Bağlamdan sırada bekleyenler: (çalma sırasındaki konum, parça).
    pub fn upcoming(&self, limit: usize) -> impl Iterator<Item = (usize, &Track)> {
        let start = self.cursor.map(|c| c + 1).unwrap_or(0);
        self.order.iter().enumerate().skip(start).take(limit).map(|(pos, &i)| (pos, &self.tracks[i]))
    }

    /// Çıkarılan parçayı döner ("Geri al" için).
    pub fn remove(&mut self, item: QueueItem) -> Option<Track> {
        match item {
            QueueItem::Manual(i) if i < self.manual.len() => {
                let t = self.manual.remove(i);
                if i < self.next_inserts {
                    self.next_inserts -= 1;
                }
                t
            }
            // Sadece sırası çıkarılır; parçalar dizisi indeksler bozulmasın diye yerinde kalır.
            QueueItem::Context(p) if p < self.order.len() && self.cursor.is_none_or(|c| p > c) => {
                let i = self.order.remove(p);
                self.tracks.get(i).cloned()
            }
            _ => None,
        }
    }

    /// Elle eklenenler arasında taşı (sürükle-bırak).
    pub fn move_manual(&mut self, from: usize, to: usize) {
        if from >= self.manual.len() || to >= self.manual.len() || from == to {
            return;
        }
        let t = self.manual.remove(from).unwrap();
        self.manual.insert(to, t);
        // Elle sıralanınca "sıradaki" grubunun sınırı anlamını yitirir.
        self.next_inserts = 0;
    }

    pub fn clear_manual(&mut self) {
        self.manual.clear();
        self.next_inserts = 0;
    }

    /// Kuyruk ekranında bir satıra atla. Elle eklenende ondan öncekiler atlanır (çalındı sayılır);
    /// bağlamdakinde elle eklenenler yerinde kalır.
    pub fn jump(&mut self, item: QueueItem) -> Option<&Track> {
        match item {
            QueueItem::Manual(i) if i < self.manual.len() => {
                self.manual.drain(..i);
                self.next_inserts = self.next_inserts.saturating_sub(i);
                return self.advance(false);
            }
            QueueItem::Context(p) if p < self.order.len() => {
                self.cursor = Some(p);
                self.current = Some(self.tracks[self.order[p]].clone());
                self.from_manual = false;
            }
            _ => return None,
        }
        self.current.as_ref()
    }

    /// Dışarıda (Spotify Connect oynatıcısında) çalan parçaya hizalan: bağlamda varsa imleç
    /// oraya gelir (önce ileriye bakılır). Yoksa false: çalan, kuyruğun bilmediği bir bağlam.
    pub fn follow(&mut self, key: (Source, &str)) -> bool {
        if self.current.as_ref().is_some_and(|t| t.key() == key) {
            return true;
        }
        let start = self.cursor.unwrap_or(0).min(self.order.len());
        let found = (start..self.order.len()).chain(0..start).find(|&p| self.tracks[self.order[p]].key() == key);
        match found {
            Some(p) => {
                self.cursor = Some(p);
                self.current = Some(self.tracks[self.order[p]].clone());
                self.from_manual = false;
                true
            }
            None => false,
        }
    }

    /// Spotify meta verisi sonradan gelince kuyruktaki kopyaları da güncelle.
    pub fn fill_meta(&mut self, t: &Track) {
        let same = |q: &Track| q.key() == t.key();
        for q in self.tracks.iter_mut().chain(self.manual.iter_mut()).chain(self.current.iter_mut()).filter(|q| same(q)) {
            let added = q.added_at;
            *q = t.clone();
            q.added_at = added;
        }
    }

    pub fn snapshot(&self) -> QueueSnapshot {
        QueueSnapshot {
            tracks: self.tracks.iter().map(key_of).collect(),
            order: self.order.clone(),
            cursor: self.cursor,
            manual: self.manual.iter().map(key_of).collect(),
            current: self.current.as_ref().map(key_of),
            from_manual: self.from_manual,
        }
    }

    /// Özetten kur; `resolve` kimlikten parçayı (önbellekteki meta veriyle) üretir.
    pub fn restore(&mut self, s: QueueSnapshot, resolve: impl Fn(Source, String) -> Track) {
        let n = s.tracks.len();
        // Sıradan parça çıkarılmışsa sıra bağlamdan kısadır: o da geçerli (eskiden başa dönüyordu).
        let valid = s.order.len() <= n && s.order.iter().all(|&i| i < n) && s.cursor.is_none_or(|c| c < s.order.len());
        self.tracks = s.tracks.into_iter().map(|(src, id)| resolve(src, id)).collect();
        (self.order, self.cursor) = if valid { (s.order, s.cursor) } else { ((0..n).collect(), None) };
        self.manual = s.manual.into_iter().map(|(src, id)| resolve(src, id)).collect();
        self.next_inserts = 0;
        self.current = s.current.map(|(src, id)| resolve(src, id));
        self.from_manual = s.from_manual;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Source;

    fn tracks(n: usize) -> Vec<Track> {
        (0..n).map(|i| Track::stub(Source::Spotify, i.to_string())).collect()
    }

    fn sc(id: &str) -> Track {
        Track::stub(Source::SoundCloud, id.into())
    }

    fn ids(q: &Queue) -> Vec<String> {
        q.manual().map(|t| t.id.clone()).collect()
    }

    #[test]
    fn removed_items_stay_removed_after_shuffle_and_restart() {
        let mut q = Queue::default();
        q.set(tracks(6), 0);
        let gone = q.remove(QueueItem::Context(2)).unwrap().id;
        let left = |q: &Queue| q.upcoming(10).map(|(_, t)| t.id.clone()).collect::<Vec<_>>();
        q.toggle_shuffle();
        assert!(!left(&q).contains(&gone), "karıştırınca çıkarılan geri gelmemeli");
        q.toggle_shuffle();
        assert!(!left(&q).contains(&gone), "karıştırma kapanınca da");
        assert_eq!(q.current().map(|t| t.id.clone()), Some("0".to_string()));
        let snap = q.snapshot();
        let mut r = Queue::default();
        r.restore(snap, |src, id| Track::stub(src, id));
        assert_eq!(r.current().map(|t| t.id.clone()), Some("0".to_string()), "yeniden açılınca baştan başlamamalı");
        assert!(!left(&r).contains(&gone));
    }

    #[test]
    fn follows_track_played_elsewhere() {
        let mut q = Queue::default();
        q.set(tracks(5), 0);
        q.play_next(sc("x"));
        assert!(q.follow((Source::Spotify, "3")), "telefondan ileri atlanan parça");
        assert_eq!(q.current().unwrap().id, "3");
        assert_eq!(q.peek_next().unwrap().id, "x", "elle eklenen sırada kalır");
        assert!(q.follow((Source::Spotify, "1")), "geri de bulunur");
        assert!(!q.follow((Source::Spotify, "yabanci")), "bilinmeyen bağlam");
        assert_eq!(q.current().unwrap().id, "1");
    }

    #[test]
    fn plays_in_order_and_stops_at_end() {
        let mut q = Queue::default();
        q.set(tracks(3), 1);
        assert_eq!(q.current().unwrap().id, "1");
        assert_eq!(q.advance(true).unwrap().id, "2");
        assert!(q.advance(true).is_none());
        assert_eq!(q.current().unwrap().id, "2", "sıra bitince son parça yerinde kalır");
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
        let mut q = Queue { shuffle: true, ..Default::default() };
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
    fn shuffle_spreads_same_artist_apart() {
        // Her sanatçıdan 2 parça: yayıcı karıştırma aynı sanatçıyı art arda getirmemeli.
        let mut t = Vec::new();
        for i in 0..20 {
            let mut tr = Track::stub(Source::Spotify, i.to_string());
            tr.artist_id = format!("art{}", i / 2);
            t.push(tr);
        }
        let order = shuffle_order(&t, 3);
        assert_eq!(order[0], 3);
        for w in order.windows(2) {
            assert_ne!(t[w[0]].artist_id, t[w[1]].artist_id, "aynı sanatçı art arda gelmemeli");
        }
    }

    #[test]
    fn back_restarts_after_three_seconds_and_wraps_on_repeat_all() {
        let mut q = Queue::default();
        q.set(tracks(3), 2);
        assert!(q.back(5000).is_none());
        assert_eq!(q.back(1000).unwrap().id, "1");
        q.back(0);
        assert!(q.back(0).is_none(), "başta ve tekrar kapalıyken başa sarılır");
        q.repeat = Repeat::All;
        assert_eq!(q.back(0).unwrap().id, "2");
    }

    #[test]
    fn manual_queue_plays_before_context_and_keeps_insert_order() {
        let mut q = Queue::default();
        q.set(tracks(3), 0);
        q.enqueue(sc("e1"));
        q.play_next(sc("n1"));
        q.play_next(sc("n2"));
        assert_eq!(ids(&q), vec!["n1", "n2", "e1"], "ardışık 'sıradaki' eklemeler sırasını korur");
        let played: Vec<String> = (0..5).filter_map(|_| q.advance(false).map(|t| t.id.clone())).collect();
        assert_eq!(played, vec!["n1", "n2", "e1", "1", "2"], "bağlam kaldığı yerden devam eder");
    }

    #[test]
    fn shuffle_toggle_does_not_touch_manual_queue() {
        let mut q = Queue::default();
        q.set(tracks(10), 0);
        q.enqueue(sc("e1"));
        q.toggle_shuffle();
        assert_eq!(ids(&q), vec!["e1"]);
        assert_eq!(q.peek_next().unwrap().id, "e1");
        q.toggle_shuffle();
        assert_eq!(q.upcoming(1).next().unwrap().1.id, "1", "karıştırma kapanınca liste sırasına döner");
    }

    #[test]
    fn back_from_manual_returns_to_context_track() {
        let mut q = Queue::default();
        q.set(tracks(3), 1);
        q.enqueue(sc("e1"));
        assert_eq!(q.advance(false).unwrap().id, "e1");
        assert_eq!(q.back(0).unwrap().id, "1");
        assert_eq!(q.advance(false).unwrap().id, "2");
    }

    #[test]
    fn remove_move_clear_and_jump() {
        let mut q = Queue::default();
        q.set(tracks(5), 0);
        for id in ["a", "b", "c"] {
            q.enqueue(sc(id));
        }
        q.move_manual(2, 0);
        assert_eq!(ids(&q), vec!["c", "a", "b"]);
        q.remove(QueueItem::Manual(1));
        assert_eq!(ids(&q), vec!["c", "b"]);
        let pos2 = q.upcoming(10).find(|(_, t)| t.id == "2").unwrap().0;
        q.remove(QueueItem::Context(pos2));
        assert!(q.upcoming(10).all(|(_, t)| t.id != "2"));
        assert_eq!(q.jump(QueueItem::Manual(1)).unwrap().id, "b", "atlanan elle eklenenler düşer");
        assert_eq!(q.manual_len(), 0);
        q.enqueue(sc("d"));
        let pos4 = q.upcoming(10).find(|(_, t)| t.id == "4").unwrap().0;
        assert_eq!(q.jump(QueueItem::Context(pos4)).unwrap().id, "4");
        assert_eq!(ids(&q), vec!["d"], "bağlamda atlayınca elle eklenenler kalır");
        q.clear_manual();
        assert_eq!(q.manual_len(), 0);
    }

    #[test]
    fn current_cannot_be_removed_from_context() {
        let mut q = Queue::default();
        q.set(tracks(3), 1);
        q.remove(QueueItem::Context(1));
        q.remove(QueueItem::Context(0));
        assert_eq!(q.upcoming(10).count(), 1);
        assert_eq!(q.current().unwrap().id, "1");
    }

    #[test]
    fn idle_queue_starts_from_manual() {
        let mut q = Queue::default();
        q.enqueue(sc("x"));
        assert!(q.current().is_none());
        assert_eq!(q.advance(false).unwrap().id, "x");
    }

    #[test]
    fn snapshot_roundtrip() {
        let mut q = Queue { shuffle: true, ..Default::default() };
        q.set(tracks(6), 3);
        q.advance(false);
        q.enqueue(sc("e"));
        let s = q.snapshot();
        let mut r = Queue::default();
        r.restore(s.clone(), Track::stub);
        assert_eq!(r.snapshot(), s);
        assert_eq!(r.current().unwrap().id, q.current().unwrap().id);
        assert_eq!(r.peek_next().unwrap().id, "e");
        // Bozuk özet: sıra parçalarla uyuşmuyorsa liste sırasına düşülür, çökme yok.
        let bad = QueueSnapshot { order: vec![9, 9], ..s };
        r.restore(bad, Track::stub);
        assert_eq!(r.upcoming(10).count(), 6);
    }
}
