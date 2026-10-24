//! Motor: arayüzden komut alır, iki çalıcıyı ve kuyruğu yönetir, paylaşılan durumu günceller.
//!
//! Arayüz `State`'i sadece okur; her değişiklik bir `Cmd` olarak buraya gelir. Uzun süren
//! işler (liste çekme, meta veri, SoundCloud indirme) ayrı görevlerde koşar ve sonucu
//! `Ev` olarak geri yollar; böylece döngü hiçbir zaman ağ beklerken tıkanmaz.

use std::{
    collections::{HashMap, HashSet},
    io::Cursor,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use librespot::playback::player::PlayerEvent;
use rodio::{Sink, mixer::Mixer};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::{
    model::{ListId, PlaylistInfo, Source, Track},
    queue::{Queue, Repeat},
    soundcloud::SoundCloud,
    spotify::Spotify,
};

#[derive(Debug, Clone, Default)]
pub enum Conn {
    #[default]
    Connecting,
    Ready,
    Failed(String),
}

#[derive(Default)]
pub struct ListState {
    pub tracks: Vec<Track>,
    pub loading: bool,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct State {
    pub spotify: Conn,
    pub soundcloud: Conn,
    pub playlists: Vec<PlaylistInfo>,
    pub lists: HashMap<ListId, ListState>,
    pub queue: Queue,
    pub playing: bool,
    /// Parça indiriliyor/yükleniyor.
    pub buffering: bool,
    position_ms: u64,
    position_at: Option<Instant>,
    pub volume: f32,
    pub toast: Option<(String, Instant)>,
}

impl State {
    /// Spotify konumu sadece olaylarla geliyor; aradaki süreyi saatle dolduruyoruz.
    pub fn position_ms(&self) -> u64 {
        match (self.playing, self.position_at) {
            (true, Some(at)) => self.position_ms + at.elapsed().as_millis() as u64,
            _ => self.position_ms,
        }
    }

    fn set_position(&mut self, ms: u64) {
        self.position_ms = ms;
        self.position_at = Some(Instant::now());
    }

    fn toast(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        log::warn!("{msg}");
        self.toast = Some((msg, Instant::now()));
    }
}

#[derive(Debug)]
pub enum Cmd {
    LoadList(ListId),
    Search(String),
    NeedMeta(Vec<String>),
    PlayFrom(ListId, usize),
    TogglePlay,
    Next,
    Prev,
    Seek(u64),
    SetVolume(f32),
    ToggleShuffle,
    CycleRepeat,
    PlayNext(Track),
    Enqueue(Track),
    JumpQueue(usize),
}

enum Ev {
    Cmd(Cmd),
    SpotifyReady(anyhow::Result<Spotify>),
    SoundCloudReady(anyhow::Result<SoundCloud>),
    Sp(PlayerEvent),
    Playlists(Vec<PlaylistInfo>),
    List(ListId, anyhow::Result<Vec<Track>>),
    Meta(Vec<Track>),
    Audio { seq: u64, id: String, data: anyhow::Result<Vec<u8>> },
    Prefetched(String, Vec<u8>),
    Tick,
}

#[derive(Serialize, Deserialize)]
struct Settings {
    volume: f32,
    shuffle: bool,
    repeat: u8,
}

fn settings_path() -> std::path::PathBuf {
    crate::config_dir().join("settings.json")
}

fn meta_path() -> std::path::PathBuf {
    crate::config_dir().join("spotify_meta.json")
}

pub struct Handle {
    pub state: Arc<Mutex<State>>,
    tx: UnboundedSender<Ev>,
}

impl Handle {
    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(Ev::Cmd(cmd));
    }
}

struct Engine {
    state: Arc<Mutex<State>>,
    tx: UnboundedSender<Ev>,
    repaint: Box<dyn Fn() + Send>,
    spotify: Option<Arc<Spotify>>,
    soundcloud: Option<Arc<SoundCloud>>,
    mixer: Mixer,
    sink: Option<Sink>,
    /// Hangi servis şu an ses çıkarıyor.
    active: Option<Source>,
    play_seq: u64,
    prefetch: Option<(String, Vec<u8>)>,
    prefetching: Option<String>,
    meta: HashMap<String, Track>,
    meta_inflight: HashSet<String>,
    meta_dirty: Option<Instant>,
    volume: f32,
}

/// Motoru tokio çalışma zamanında başlatır. `mixer` ana thread'de açılan ses akışından gelir.
pub fn start(rt: &tokio::runtime::Runtime, mixer: Mixer, repaint: Box<dyn Fn() + Send>) -> Handle {
    let settings: Option<Settings> =
        std::fs::read_to_string(settings_path()).ok().and_then(|s| serde_json::from_str(&s).ok());
    let meta: HashMap<String, Track> =
        std::fs::read_to_string(meta_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();

    let mut st = State { volume: 0.7, ..Default::default() };
    if let Some(s) = &settings {
        st.volume = s.volume;
        st.queue.shuffle = s.shuffle;
        st.queue.repeat = match s.repeat {
            1 => Repeat::All,
            2 => Repeat::One,
            _ => Repeat::Off,
        };
    }
    let volume = st.volume;
    let state = Arc::new(Mutex::new(st));
    let (tx, rx) = unbounded_channel();

    let engine = Engine {
        state: state.clone(),
        tx: tx.clone(),
        repaint,
        spotify: None,
        soundcloud: None,
        mixer,
        sink: None,
        active: None,
        play_seq: 0,
        prefetch: None,
        prefetching: None,
        meta,
        meta_inflight: HashSet::new(),
        meta_dirty: None,
        volume,
    };

    {
        let tx = tx.clone();
        rt.spawn(async move {
            let r = Spotify::connect().await;
            let r = r.map(|(sp, mut events)| {
                let tx2 = tx.clone();
                tokio::spawn(async move {
                    while let Some(ev) = events.recv().await {
                        if tx2.send(Ev::Sp(ev)).is_err() {
                            break;
                        }
                    }
                });
                sp
            });
            let _ = tx.send(Ev::SpotifyReady(r));
        });
    }
    {
        let tx = tx.clone();
        rt.spawn(async move {
            let _ = tx.send(Ev::SoundCloudReady(SoundCloud::connect().await));
        });
    }
    {
        let tx = tx.clone();
        rt.spawn(async move {
            let mut iv = tokio::time::interval(Duration::from_millis(250));
            loop {
                iv.tick().await;
                if tx.send(Ev::Tick).is_err() {
                    break;
                }
            }
        });
    }
    rt.spawn(engine.run(rx));
    Handle { state, tx }
}

impl Engine {
    async fn run(mut self, mut rx: UnboundedReceiver<Ev>) {
        while let Some(ev) = rx.recv().await {
            let repaint = !matches!(ev, Ev::Tick);
            self.handle(ev);
            if repaint {
                (self.repaint)();
            }
        }
    }

    fn st(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    fn handle(&mut self, ev: Ev) {
        match ev {
            Ev::Cmd(cmd) => self.command(cmd),
            Ev::SpotifyReady(Ok(sp)) => {
                sp.set_volume(self.volume);
                self.spotify = Some(Arc::new(sp));
                self.st().spotify = Conn::Ready;
                self.load_playlists(Source::Spotify);
                self.command(Cmd::LoadList(ListId::Liked(Source::Spotify)));
            }
            Ev::SpotifyReady(Err(e)) => self.st().spotify = Conn::Failed(format!("{e:#}")),
            Ev::SoundCloudReady(Ok(sc)) => {
                self.soundcloud = Some(Arc::new(sc));
                self.st().soundcloud = Conn::Ready;
                self.load_playlists(Source::SoundCloud);
                self.command(Cmd::LoadList(ListId::Liked(Source::SoundCloud)));
            }
            Ev::SoundCloudReady(Err(e)) => self.st().soundcloud = Conn::Failed(format!("{e:#}")),
            Ev::Playlists(mut pls) => {
                let mut st = self.st();
                st.playlists.append(&mut pls);
                st.playlists.sort_by_key(|p| p.source == Source::SoundCloud);
            }
            Ev::List(id, res) => {
                let mut st = self.st();
                let list = st.lists.entry(id).or_default();
                list.loading = false;
                match res {
                    Ok(tracks) => list.tracks = tracks,
                    Err(e) => list.error = Some(format!("{e:#}")),
                }
            }
            Ev::Meta(tracks) => self.apply_meta(tracks),
            Ev::Sp(ev) => self.spotify_event(ev),
            Ev::Audio { seq, id, data } => self.sc_audio_ready(seq, id, data),
            Ev::Prefetched(id, data) => {
                self.prefetching = None;
                self.prefetch = Some((id, data));
            }
            Ev::Tick => self.tick(),
        }
    }

    fn command(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::LoadList(id) => self.load_list(id),
            Cmd::Search(q) => self.search(q),
            Cmd::NeedMeta(uris) => self.fetch_meta(uris),
            Cmd::PlayFrom(list, idx) => {
                let tracks = self.st().lists.get(&list).map(|l| l.tracks.clone()).unwrap_or_default();
                if idx < tracks.len() {
                    self.st().queue.set(tracks, idx);
                    self.play_current(0);
                }
            }
            Cmd::TogglePlay => self.toggle_play(),
            Cmd::Next => self.next(false),
            Cmd::Prev => {
                let pos = self.st().position_ms();
                let moved = self.st().queue.back(pos).is_some();
                if moved { self.play_current(0) } else { self.seek(0) }
            }
            Cmd::Seek(ms) => self.seek(ms),
            Cmd::SetVolume(v) => {
                self.volume = v;
                self.st().volume = v;
                if let Some(sp) = &self.spotify {
                    sp.set_volume(v);
                }
                if let Some(s) = &self.sink {
                    s.set_volume(v);
                }
                self.save_settings();
            }
            Cmd::ToggleShuffle => {
                self.st().queue.toggle_shuffle();
                self.save_settings();
            }
            Cmd::CycleRepeat => {
                self.st().queue.cycle_repeat();
                self.save_settings();
            }
            Cmd::PlayNext(t) => {
                let idle = self.st().queue.current().is_none();
                self.st().queue.play_next(t);
                if idle {
                    self.st().queue.jump_to(0);
                    self.play_current(0);
                }
            }
            Cmd::Enqueue(t) => {
                let idle = self.st().queue.current().is_none();
                self.st().queue.enqueue(t);
                if idle {
                    self.st().queue.jump_to(0);
                    self.play_current(0);
                }
            }
            Cmd::JumpQueue(pos) => {
                if self.st().queue.jump_to(pos).is_some() {
                    self.play_current(0);
                }
            }
        }
    }

    // ---------- kütüphane ----------

    fn load_playlists(&self, source: Source) {
        let tx = self.tx.clone();
        match source {
            Source::Spotify => {
                let Some(sp) = self.spotify.clone() else { return };
                tokio::spawn(async move {
                    match sp.playlists().await {
                        Ok(p) => drop(tx.send(Ev::Playlists(p))),
                        Err(e) => log::warn!("Spotify playlist listesi: {e:#}"),
                    }
                });
            }
            Source::SoundCloud => {
                let Some(sc) = self.soundcloud.clone() else { return };
                tokio::spawn(async move {
                    match sc.playlists().await {
                        Ok(p) => drop(tx.send(Ev::Playlists(p))),
                        Err(e) => log::warn!("SoundCloud playlist listesi: {e:#}"),
                    }
                });
            }
        }
    }

    fn load_list(&mut self, id: ListId) {
        {
            let mut st = self.st();
            let l = st.lists.entry(id.clone()).or_default();
            if l.loading {
                return;
            }
            l.loading = true;
            l.error = None;
        }
        let tx = self.tx.clone();
        let meta = Arc::new(self.meta.clone());
        match &id {
            ListId::Liked(Source::Spotify) | ListId::Playlist(Source::Spotify, _) => {
                let Some(sp) = self.spotify.clone() else { return self.list_not_ready(id) };
                let id2 = id.clone();
                tokio::spawn(async move {
                    let uris = match &id2 {
                        ListId::Playlist(_, uri) => sp.playlist_tracks(uri).await,
                        _ => sp.liked().await,
                    };
                    let r = uris.map(|u| {
                        u.into_iter()
                            .map(|u| meta.get(&u).cloned().unwrap_or_else(|| Track::stub(Source::Spotify, u)))
                            .collect()
                    });
                    let _ = tx.send(Ev::List(id2, r));
                });
            }
            ListId::Liked(Source::SoundCloud) | ListId::Playlist(Source::SoundCloud, _) => {
                let Some(sc) = self.soundcloud.clone() else { return self.list_not_ready(id) };
                let id2 = id.clone();
                tokio::spawn(async move {
                    let r = match &id2 {
                        ListId::Playlist(_, pid) => sc.playlist_tracks(pid).await,
                        _ => sc.liked().await,
                    };
                    let _ = tx.send(Ev::List(id2, r));
                });
            }
            ListId::Search => {}
        }
    }

    fn list_not_ready(&mut self, id: ListId) {
        let mut st = self.st();
        let l = st.lists.entry(id).or_default();
        l.loading = false;
        l.error = Some("servis henüz bağlanmadı".into());
    }

    /// İki serviste aynı anda arar; sonuçları sırayla harmanlar (S, SC, S, SC, …).
    fn search(&mut self, q: String) {
        if q.trim().is_empty() {
            return;
        }
        {
            let mut st = self.st();
            let l = st.lists.entry(ListId::Search).or_default();
            l.loading = true;
            l.error = None;
            l.tracks.clear();
        }
        let (sp, sc, tx) = (self.spotify.clone(), self.soundcloud.clone(), self.tx.clone());
        tokio::spawn(async move {
            let sp_fut = async {
                match sp {
                    Some(sp) => {
                        let uris = sp.search(&q).await.unwrap_or_default();
                        sp.tracks_meta(uris.into_iter().take(20).collect()).await
                    }
                    None => vec![],
                }
            };
            let sc_fut = async {
                match sc {
                    Some(sc) => sc.search(&q).await.unwrap_or_default(),
                    None => vec![],
                }
            };
            let (a, b) = tokio::join!(sp_fut, sc_fut);
            let _ = tx.send(Ev::Meta(a.clone()));
            let mut merged = Vec::with_capacity(a.len() + b.len());
            let (mut a, mut b) = (a.into_iter(), b.into_iter());
            loop {
                match (a.next(), b.next()) {
                    (None, None) => break,
                    (x, y) => merged.extend(x.into_iter().chain(y)),
                }
            }
            let _ = tx.send(Ev::List(ListId::Search, Ok(merged)));
        });
    }

    fn fetch_meta(&mut self, uris: Vec<String>) {
        let Some(sp) = self.spotify.clone() else { return };
        let todo: Vec<String> = uris
            .into_iter()
            .filter(|u| !self.meta.contains_key(u) && !self.meta_inflight.contains(u))
            .take(60)
            .collect();
        if todo.is_empty() {
            return;
        }
        self.meta_inflight.extend(todo.iter().cloned());
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let tracks = sp.tracks_meta(todo).await;
            let _ = tx.send(Ev::Meta(tracks));
        });
    }

    fn apply_meta(&mut self, tracks: Vec<Track>) {
        if tracks.is_empty() {
            return;
        }
        let mut st = self.state.lock().unwrap();
        for t in &tracks {
            self.meta_inflight.remove(&t.id);
            self.meta.insert(t.id.clone(), t.clone());
        }
        let by_id: HashMap<&str, &Track> = tracks.iter().map(|t| (t.id.as_str(), t)).collect();
        for list in st.lists.values_mut() {
            for slot in list.tracks.iter_mut().filter(|s| s.source == Source::Spotify && !s.is_loaded()) {
                if let Some(t) = by_id.get(slot.id.as_str()) {
                    *slot = (*t).clone();
                }
            }
        }
        for t in &tracks {
            st.queue.fill_meta(t);
        }
        drop(st);
        self.meta_dirty.get_or_insert_with(Instant::now);
    }

    // ---------- oynatma ----------

    fn stop_all(&mut self) {
        if let Some(sp) = &self.spotify {
            if self.active == Some(Source::Spotify) {
                sp.player.stop();
            }
        }
        if let Some(s) = self.sink.take() {
            s.stop();
        }
        self.active = None;
    }

    fn play_current(&mut self, start_ms: u64) {
        let Some(track) = self.st().queue.current().cloned() else { return };
        self.stop_all();
        self.play_seq += 1;
        {
            let mut st = self.st();
            st.playing = false;
            st.buffering = true;
            st.set_position(start_ms);
        }
        if !track.is_loaded() && track.source == Source::Spotify {
            self.fetch_meta(vec![track.id.clone()]);
        }
        match track.source {
            Source::Spotify => {
                let Some(sp) = self.spotify.clone() else {
                    return self.st().toast("Spotify bağlı değil");
                };
                if sp.is_invalid() {
                    self.st().toast("Spotify oturumu düştü, uygulamayı yeniden başlat");
                    return;
                }
                if let Err(e) = sp.load(&track.id, start_ms as u32) {
                    self.st().toast(format!("Spotify: {e}"));
                }
                self.active = Some(Source::Spotify);
            }
            Source::SoundCloud => {
                let seq = self.play_seq;
                if let Some((id, data)) = self.prefetch.take() {
                    if id == track.id {
                        return self.sc_audio_ready(seq, id, Ok(data));
                    }
                }
                let Some(sc) = self.soundcloud.clone() else {
                    return self.st().toast("SoundCloud bağlı değil");
                };
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    let data = sc.fetch_audio(&track.id).await;
                    let _ = tx.send(Ev::Audio { seq, id: track.id, data });
                });
            }
        }
    }

    fn sc_audio_ready(&mut self, seq: u64, id: String, data: anyhow::Result<Vec<u8>>) {
        // Kullanıcı bu arada başka parçaya geçtiyse eski indirmeyi önbelleğe at, çalma.
        if seq != self.play_seq {
            if let Ok(d) = data {
                self.prefetch = Some((id, d));
            }
            return;
        }
        let data = match data {
            Ok(d) => d,
            Err(e) => {
                self.st().toast(format!("SoundCloud: {e:#}"));
                return self.next(true);
            }
        };
        let len = data.len() as u64;
        let decoder = rodio::Decoder::builder()
            .with_data(Cursor::new(data))
            .with_byte_len(len)
            .with_hint("mp4")
            .with_seekable(true)
            .build();
        let src = match decoder {
            Ok(s) => s,
            Err(e) => {
                self.st().toast(format!("SoundCloud çözülemedi: {e}"));
                return self.next(true);
            }
        };
        let sink = Sink::connect_new(&self.mixer);
        sink.set_volume(self.volume);
        sink.append(src);
        let start = self.st().position_ms();
        if start > 0 {
            let _ = sink.try_seek(Duration::from_millis(start));
        }
        self.sink = Some(sink);
        self.active = Some(Source::SoundCloud);
        {
            let mut st = self.st();
            st.playing = true;
            st.buffering = false;
        }
        self.maybe_prefetch();
    }

    /// Sıradaki SoundCloud parçasını önden indir: geçiş anında bekleme olmasın.
    fn maybe_prefetch(&mut self) {
        let Some(next) = self.st().queue.peek_next().cloned() else { return };
        if next.source != Source::SoundCloud
            || self.prefetch.as_ref().is_some_and(|(id, _)| *id == next.id)
            || self.prefetching.as_deref() == Some(next.id.as_str())
        {
            return;
        }
        let Some(sc) = self.soundcloud.clone() else { return };
        self.prefetching = Some(next.id.clone());
        let tx = self.tx.clone();
        tokio::spawn(async move {
            if let Ok(d) = sc.fetch_audio(&next.id).await {
                let _ = tx.send(Ev::Prefetched(next.id, d));
            }
        });
    }

    fn next(&mut self, auto: bool) {
        if self.st().queue.advance(auto).is_some() {
            self.play_current(0);
        } else {
            self.stop_all();
            let mut st = self.st();
            st.playing = false;
            st.buffering = false;
            st.set_position(0);
        }
    }

    fn toggle_play(&mut self) {
        let playing = self.st().playing;
        match self.active {
            Some(Source::Spotify) => {
                if let Some(sp) = &self.spotify {
                    if playing { sp.player.pause() } else { sp.player.play() }
                }
            }
            Some(Source::SoundCloud) => {
                if let Some(s) = &self.sink {
                    if playing { s.pause() } else { s.play() }
                    let pos = s.get_pos().as_millis() as u64;
                    let mut st = self.st();
                    st.playing = !playing;
                    st.set_position(pos);
                }
            }
            // Hiçbir şey çalmıyorsa ama kuyrukta parça varsa baştan başlat.
            None => {
                if self.st().queue.current().is_some() {
                    self.play_current(0);
                }
            }
        }
    }

    fn seek(&mut self, ms: u64) {
        match self.active {
            Some(Source::Spotify) => {
                if let Some(sp) = &self.spotify {
                    sp.player.seek(ms as u32);
                }
            }
            Some(Source::SoundCloud) => {
                if let Some(s) = &self.sink {
                    let _ = s.try_seek(Duration::from_millis(ms));
                }
            }
            None => {}
        }
        self.st().set_position(ms);
    }

    fn spotify_event(&mut self, ev: PlayerEvent) {
        let current = self.st().queue.current().map(|t| (t.source, t.id.clone()));
        let is_current = |uri: &librespot::core::SpotifyUri| {
            self.active == Some(Source::Spotify)
                && current.as_ref().is_some_and(|(s, id)| *s == Source::Spotify && uri.to_uri().ok().as_deref() == Some(id))
        };
        match ev {
            PlayerEvent::Playing { track_id, position_ms, .. } if is_current(&track_id) => {
                let mut st = self.st();
                st.playing = true;
                st.buffering = false;
                st.set_position(position_ms as u64);
            }
            PlayerEvent::Paused { track_id, position_ms, .. } if is_current(&track_id) => {
                let mut st = self.st();
                st.playing = false;
                st.set_position(position_ms as u64);
            }
            PlayerEvent::Seeked { track_id, position_ms, .. }
            | PlayerEvent::PositionCorrection { track_id, position_ms, .. }
            | PlayerEvent::PositionChanged { track_id, position_ms, .. }
                if is_current(&track_id) =>
            {
                self.st().set_position(position_ms as u64);
            }
            PlayerEvent::EndOfTrack { track_id, .. } if is_current(&track_id) => self.next(true),
            PlayerEvent::Unavailable { track_id, .. } if is_current(&track_id) => {
                self.st().toast("Spotify: parça çalınamıyor (bölge kısıtı ya da audio key hatası)");
                self.next(true);
            }
            PlayerEvent::TimeToPreloadNextTrack { .. } => {
                let next = self.st().queue.peek_next().cloned();
                match next {
                    Some(t) if t.source == Source::Spotify => {
                        if let (Some(sp), Ok(uri)) = (&self.spotify, librespot::core::SpotifyUri::from_uri(&t.id)) {
                            sp.player.preload(uri);
                        }
                    }
                    _ => self.maybe_prefetch(),
                }
            }
            _ => {}
        }
    }

    fn tick(&mut self) {
        // SoundCloud parçası bitti mi? rodio olay yollamıyor, yoklamamız gerekiyor.
        if self.active == Some(Source::SoundCloud) {
            let ended = self.sink.as_ref().is_some_and(|s| s.empty());
            if ended && self.st().playing {
                self.next(true);
                (self.repaint)();
            } else if let Some(s) = &self.sink {
                let pos = s.get_pos().as_millis() as u64;
                self.st().set_position(pos);
            }
        }
        if self.meta_dirty.is_some_and(|t| t.elapsed() > Duration::from_secs(5)) {
            self.meta_dirty = None;
            if let Ok(json) = serde_json::to_string(&self.meta) {
                let _ = std::fs::write(meta_path(), json);
            }
        }
        let expired = self.st().toast.as_ref().is_some_and(|(_, at)| at.elapsed() > Duration::from_secs(6));
        if expired {
            self.st().toast = None;
            (self.repaint)();
        }
    }

    fn save_settings(&self) {
        let st = self.st();
        let s = Settings {
            volume: st.volume,
            shuffle: st.queue.shuffle,
            repeat: match st.queue.repeat {
                Repeat::Off => 0,
                Repeat::All => 1,
                Repeat::One => 2,
            },
        };
        drop(st);
        if let Ok(json) = serde_json::to_string(&s) {
            let _ = std::fs::write(settings_path(), json);
        }
    }
}
