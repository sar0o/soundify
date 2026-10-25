//! Arayüzün okuduğu veri: motor durumunun anlık kopyaları ve kütüphaneden türetilenler
//! (albümler, karışık "senin için" listesi). Kilit kısa tutulur; kopyalar kare başına alınır.

use std::rc::Rc;

use super::App;
use crate::{
    db::LocalPlaylist,
    model::{ArtistInfo, Friend, ListId, PlaylistInfo, Source, Track},
    queue::Repeat,
};

/// Çalan parçanın anlık durumu.
pub(crate) struct Now {
    pub track: Option<Track>,
    pub playing: bool,
    pub buffering: bool,
    pub pos: u64,
    pub dur: u64,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub liked: bool,
    /// Büyük kapak (yoksa listedeki küçük kapak).
    pub art: Option<String>,
}

impl Now {
    pub fn frac(&self) -> f32 {
        (self.pos as f32 / self.dur.max(1) as f32).clamp(0.0, 1.0)
    }
}

#[derive(Clone)]
pub(crate) struct AlbumInfo {
    pub key: String,
    pub name: String,
    pub artist: String,
    pub cover: Option<String>,
    pub tracks: Vec<Track>,
}

/// Kapak adresini istenen boyuta çevirir. Spotify görsel kimliğinde boyut kodu var
/// (`…00004851…` 64 px, `…00001e02…` 300 px, `…0000b273…` 640 px), gerisi aynı;
/// SoundCloud adreste yazıyor (`-large` 100 px, `-t500x500`).
pub(crate) fn art(url: &str, px: f32) -> String {
    if url.contains("i.scdn.co/image/ab67616d0000") {
        let code = if px <= 64.0 { "4851" } else if px <= 300.0 { "1e02" } else { "b273" };
        let prefix = "ab67616d0000";
        if let Some(i) = url.find(prefix) {
            let at = i + prefix.len();
            if url.len() >= at + 4 {
                return format!("{}{}{}", &url[..at], code, &url[at + 4..]);
            }
        }
    }
    if url.contains("sndcdn.com") {
        let want = if px <= 100.0 { "-large." } else if px <= 300.0 { "-t300x300." } else { "-t500x500." };
        for have in ["-large.", "-t300x300.", "-t500x500.", "-t200x200."] {
            if url.contains(have) {
                return url.replace(have, want);
            }
        }
    }
    url.to_string()
}

pub(crate) fn fmt_long(ms: u64) -> String {
    let m = ms / 60_000;
    if m >= 60 { format!("{} sa {} dk", m / 60, m % 60) } else { format!("{m} dk") }
}

pub(crate) fn fmt_date(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.with_timezone(&chrono::Local).format("%-d.%-m.%Y").to_string())
        .unwrap_or_default()
}

pub(crate) fn fmt_ago(ms: i64) -> String {
    let secs = (chrono::Utc::now().timestamp_millis() - ms).max(0) / 1000;
    match secs {
        0..60 => "şimdi".into(),
        60..3600 => format!("{} dk önce", secs / 60),
        3600..86_400 => format!("{} sa önce", secs / 3600),
        _ => format!("{} gün önce", secs / 86_400),
    }
}

pub(crate) fn greeting() -> &'static str {
    use chrono::Timelike;
    match chrono::Local::now().hour() {
        5..=11 => "Günaydın",
        12..=17 => "İyi günler",
        18..=22 => "İyi akşamlar",
        _ => "İyi geceler",
    }
}

impl App {
    pub(crate) fn now(&self) -> Now {
        let st = self.engine.state.lock().unwrap();
        let track = st.queue.current().cloned();
        Now {
            playing: st.playing,
            buffering: st.buffering,
            pos: st.position_ms(),
            dur: track.as_ref().map_or(0, |t| t.duration_ms),
            volume: st.volume,
            shuffle: st.queue.shuffle,
            repeat: st.queue.repeat,
            liked: track.as_ref().is_some_and(|t| st.liked.contains(&t.like_key())),
            art: st.now_art.clone().or_else(|| track.as_ref().and_then(|t| t.artwork.clone())),
            track,
        }
    }

    pub(crate) fn tracks_of(&self, id: &ListId) -> (Vec<Track>, bool, Option<String>) {
        let st = self.engine.state.lock().unwrap();
        let l = st.lists.get(id);
        (
            l.map(|l| l.tracks.clone()).unwrap_or_default(),
            l.is_some_and(|l| l.loading),
            l.and_then(|l| l.error.clone()),
        )
    }

    pub(crate) fn playlists(&self) -> Vec<PlaylistInfo> {
        self.engine.state.lock().unwrap().playlists.clone()
    }

    pub(crate) fn locals(&self) -> Vec<LocalPlaylist> {
        self.engine.state.lock().unwrap().local_playlists.clone()
    }

    pub(crate) fn friends(&self) -> Vec<Friend> {
        self.engine.state.lock().unwrap().friends.clone()
    }

    pub(crate) fn top_artists(&self) -> Vec<ArtistInfo> {
        self.engine.state.lock().unwrap().top_artists.clone()
    }

    pub(crate) fn profile(&self) -> (String, Option<String>) {
        self.engine.state.lock().unwrap().profile.clone().unwrap_or_else(|| ("Sen".into(), None))
    }

    pub(crate) fn is_liked(&self, t: &Track) -> bool {
        self.engine.state.lock().unwrap().liked.contains(&t.like_key())
    }

    /// "Senin için": servislerin ürettiği listeler; yoksa kapaklı kendi listelerin.
    pub(crate) fn made_for_you(&self) -> Vec<PlaylistInfo> {
        let all = self.playlists();
        let mut mfy: Vec<PlaylistInfo> = all.iter().filter(|p| p.made_for_you).cloned().collect();
        if mfy.len() < 4 {
            mfy.extend(all.iter().filter(|p| !p.made_for_you && p.image.is_some()).take(6 - mfy.len()).cloned());
        }
        mfy
    }

    /// Beğenilerden albümler (iki servis), en çok parçası olan önce. Kare başına yeniden
    /// hesaplanmasın diye yüklü parça sayısı değişene kadar önbellekte.
    pub(crate) fn albums(&mut self) -> Rc<Vec<AlbumInfo>> {
        let (sp, sc, _) = self.tracks_of(&ListId::Liked(Source::Spotify));
        let _ = sc;
        let (sc_tracks, _, _) = self.tracks_of(&ListId::Liked(Source::SoundCloud));
        let loaded = sp.iter().chain(sc_tracks.iter()).filter(|t| t.is_loaded()).count();
        if let Some((n, cached)) = &self.albums_cache
            && *n == loaded
        {
            return cached.clone();
        }
        let mut map: Vec<AlbumInfo> = Vec::new();
        let mut index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for t in sp.iter().chain(sc_tracks.iter()).filter(|t| t.is_loaded() && !t.album.is_empty()) {
            let artist = t.artist.split(", ").next().unwrap_or(&t.artist).to_string();
            let key = format!("{}|{}", t.album, artist);
            let i = *index.entry(key.clone()).or_insert_with(|| {
                map.push(AlbumInfo { key, name: t.album.clone(), artist, cover: t.artwork.clone(), tracks: Vec::new() });
                map.len() - 1
            });
            map[i].tracks.push(t.clone());
        }
        map.sort_by(|a, b| b.tracks.len().cmp(&a.tracks.len()).then(a.name.cmp(&b.name)));
        let rc = Rc::new(map);
        self.albums_cache = Some((loaded, rc.clone()));
        rc
    }

    /// Bir sanatçının kütüphanedeki parçaları (iki servis).
    pub(crate) fn artist_tracks(&self, key: &str) -> Vec<Track> {
        let st = self.engine.state.lock().unwrap();
        [Source::Spotify, Source::SoundCloud]
            .iter()
            .filter_map(|s| st.lists.get(&ListId::Liked(*s)))
            .flat_map(|l| l.tracks.iter())
            .filter(|t| t.is_loaded() && t.artist_key() == key)
            .cloned()
            .collect()
    }

    /// Bir liste dışı parça kümesini kuyruğa alıp çal (albüm, sanatçı, kartlar).
    /// Arkadaş etkinliğindeki parçayı çal (Spotify; meta yüklenene dek arkadaş akışındaki adlar).
    pub(crate) fn play_friend(&self, f: &Friend) {
        let t = Track {
            title: f.track.clone(),
            artist: f.artist.clone(),
            artwork: f.cover.clone(),
            ..Track::stub(Source::Spotify, f.track_id.clone())
        };
        self.play_tracks(vec![t], 0);
    }

    pub(crate) fn play_tracks(&self, tracks: Vec<Track>, start: usize) {
        if tracks.is_empty() {
            return;
        }
        let mut st = self.engine.state.lock().unwrap();
        st.lists.entry(ListId::Radio).or_default().tracks = tracks.clone();
        drop(st);
        self.engine.send(crate::engine::Cmd::PlayFrom(ListId::Radio, start));
    }

    /// Bir playlist'i baştan çal: yüklüyse hemen, değilse yükleyip ilk parçadan.
    pub(crate) fn play_list(&mut self, id: &ListId) {
        self.ensure_list(id);
        self.engine.send(crate::engine::Cmd::PlayFrom(id.clone(), 0));
    }
}
