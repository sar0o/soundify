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
    backdrop::{self, Backdrop},
    db::{Db, LocalPlaylist},
    model::{AlbumPage, ArtistInfo, ArtistPage, Friend, ListId, PlaylistInfo, Source, Track},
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
    /// Soundify'ın kendi karışık playlist'leri.
    pub local_playlists: Vec<LocalPlaylist>,
    /// Çalan parçanın büyük kapağı ("Şimdi çalıyor", tema arka planları).
    pub now_art: Option<String>,
    /// Kapaktan üretilen bulanık arka plan ve renk paleti (cam malzemesi, dinamik vurgu).
    pub backdrop: Option<Backdrop>,
    /// Spotify arkadaş etkinliği, en yeni önce.
    pub friends: Vec<Friend>,
    /// (görünen ad, profil fotoğrafı)
    pub profile: Option<(String, Option<String>)>,
    /// SoundCloud hesabı (kullanıcı adı, avatar).
    pub sc_user: Option<(String, Option<String>)>,
    /// Gizli oturum: dinleme geçmişine yazılmaz.
    pub private_session: bool,
    /// Beğenilen parçaların anahtarları (`Track::like_key`); kalp düğmelerinin durumu.
    pub liked: HashSet<String>,
    /// Kütüphaneden çıkarılan en çok parçası olan sanatçılar.
    pub top_artists: Vec<ArtistInfo>,
    /// Kuyruğun hangi listeden başlatıldığı (kenar çubuğunda "çalıyor" göstergesi).
    pub context: Option<ListId>,
    /// Çalan parçanın dalga formu (parça kimliği, 0..1 çubuklar). SoundCloud'da gerçek veri.
    pub waveform: Option<(String, Vec<f32>)>,
    pub lists: HashMap<ListId, ListState>,
    pub queue: Queue,
    pub playing: bool,
    /// Parça indiriliyor/yükleniyor.
    pub buffering: bool,
    position_ms: u64,
    position_at: Option<Instant>,
    pub volume: f32,
    /// 0 = kapalı.
    pub crossfade_secs: u32,
    /// Crossfade sırasında kısılmakta olan eski parçanın kaynağı.
    pub fading_out: Option<Source>,
    pub toast: Option<(String, Instant)>,
    /// Servisten çekilen sanatçı/albüm sayfaları (oturum boyunca önbellek).
    pub artist_pages: HashMap<String, ArtistPage>,
    pub album_pages: HashMap<String, AlbumPage>,
    /// Yüklenen ya da başarısız olan sayfa anahtarları (hata metniyle).
    pub pages_loading: HashSet<String>,
    pub pages_failed: HashMap<String, String>,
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
    SetCrossfade(u32),
    ToggleShuffle,
    CycleRepeat,
    PlayNext(Track),
    Enqueue(Track),
    JumpQueue(usize),
    CreateLocal { name: String, add: Vec<Track> },
    AddToLocal(i64, Vec<Track>),
    RemoveFromLocal(i64, usize),
    RenameLocal(i64, String),
    DeleteLocal(i64),
    LoadFriends,
    /// Kapağı olmayan Spotify playlist'i için mozaik üret.
    NeedPlaylistArt(String),
    ToggleLike(Track),
    StartRadio(Track),
    SetPrivate(bool),
    /// Sanatçı sayfasını servisten çek (anahtar: "spotify:artist:…" ya da "sc-user:…").
    LoadArtist(String),
    /// Albüm sayfası. `key` "spotify:album:…" ya da kütüphane anahtarı; ikincisinde albüm
    /// `track` (albümdeki bir Spotify parçası) üzerinden bulunur.
    LoadAlbum { key: String, track: Option<String> },
}

enum Ev {
    Cmd(Cmd),
    SpotifyReady(anyhow::Result<Spotify>),
    SoundCloudReady(anyhow::Result<SoundCloud>),
    /// Hangi destenin oynatıcısından geldiği ile birlikte.
    Sp(usize, PlayerEvent),
    Playlists(Vec<PlaylistInfo>),
    List(ListId, anyhow::Result<Vec<Track>>),
    Meta(Vec<Track>),
    Audio { deck: usize, seq: u64, id: String, data: anyhow::Result<Vec<u8>> },
    Prefetched(String, Vec<u8>),
    /// (parça kimliği, büyük kapak adresi)
    NowArt(String, Option<String>),
    Backdrop(String, Backdrop),
    Friends(Vec<Friend>),
    Waveform(String, Vec<f32>),
    Profile(String, Option<String>),
    PlaylistArt(String, String),
    ArtistImage(String, String),
    Radio(anyhow::Result<Vec<Track>>),
    LikeFailed(Track, bool, String),
    ArtistPage(String, std::result::Result<ArtistPage, String>),
    AlbumPage(String, std::result::Result<AlbumPage, String>),
    Tick,
}

#[derive(Serialize, Deserialize)]
struct Settings {
    volume: f32,
    shuffle: bool,
    repeat: u8,
    #[serde(default)]
    crossfade: u32,
}

/// İki deste: biri çalarken öbürüne sıradaki yüklenir; geçişte biri kısılır, öbürü açılır.
const DECKS: usize = 2;
/// Elle geçişte eski parçanın kısılma süresi: kesme "tık"ı duyulmasın diye.
const MANUAL_FADE_OUT_MS: u64 = 150;

#[derive(Default)]
struct Deck {
    track: Option<Track>,
    /// SoundCloud parçası çalıyorsa onun rodio sesi.
    sc: Option<Sink>,
    start_ms: u64,
    /// SoundCloud indirmesinin hangi çalma isteğine ait olduğu.
    seq: u64,
    /// Geçiş çarpanı (0..1); duyulan ses = ana ses × fade.
    fade: f32,
    fade_to: f32,
    /// Saniyedeki değişim.
    fade_rate: f32,
    /// Çalma geçmişi: kayıt kimliği ve duraklatmalar hariç dinlenen süre.
    play_id: Option<i64>,
    listened: Duration,
    resumed_at: Option<Instant>,
}

impl Deck {
    fn source(&self) -> Option<Source> {
        self.track.as_ref().map(|t| t.source)
    }
}

/// Veritabanını açar; eski JSON dosyalarını (ilk sürümden kalan) bir kez içeri aktarır.
fn open_db() -> Arc<Db> {
    let dir = crate::config_dir();
    let db = match Db::open(&dir.join("soundify.db")) {
        Ok(db) => db,
        Err(e) => {
            log::error!("veritabanı açılamadı ({e:#}); bu oturum bellekte çalışacak");
            Db::in_memory().expect("bellek içi veritabanı")
        }
    };
    let old_meta = dir.join("spotify_meta.json");
    if let Ok(json) = std::fs::read_to_string(&old_meta)
        && let Ok(map) = serde_json::from_str::<HashMap<String, Track>>(&json)
    {
        let tracks: Vec<Track> = map.into_values().collect();
        if db.upsert_tracks(&tracks).is_ok() {
            let _ = std::fs::rename(&old_meta, dir.join("spotify_meta.json.aktarildi"));
            log::info!("{} parçalık eski önbellek veritabanına aktarıldı", tracks.len());
        }
    }
    let old_settings = dir.join("settings.json");
    if let Ok(json) = std::fs::read_to_string(&old_settings)
        && db.get("settings").ok().flatten().is_none() && db.set("settings", &json).is_ok()
    {
        let _ = std::fs::rename(&old_settings, dir.join("settings.json.aktarildi"));
    }
    Arc::new(db)
}

pub struct Handle {
    pub state: Arc<Mutex<State>>,
    pub db: Arc<Db>,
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
    decks: [Deck; DECKS],
    /// Şu an "asıl" çalan deste; durum (konum, oynuyor) onu yansıtır.
    cur: usize,
    crossfade_ms: u64,
    last_tick: Instant,
    play_seq: u64,
    prefetch: Option<(String, Vec<u8>)>,
    prefetching: Option<String>,
    meta: HashMap<String, Track>,
    meta_inflight: HashSet<String>,
    db: Arc<Db>,
    http: reqwest::Client,
    backdrop_gen: u64,
    art_inflight: HashSet<String>,
    artist_img_inflight: HashSet<String>,
    /// Arka planda meta verisi ısıtılacak Spotify URI'leri (Top Artists için).
    warm: Vec<String>,
    last_friends: Instant,
    volume: f32,
    /// Ses sürüklenirken ayarlar her karede diske yazılmasın: son değişiklikten kısa süre sonra yazılır.
    volume_dirty: Option<Instant>,
}

/// Motoru tokio çalışma zamanında başlatır. `mixer` ana thread'de açılan ses akışından gelir.
pub fn start(rt: &tokio::runtime::Runtime, mixer: Mixer, repaint: Box<dyn Fn() + Send>) -> Handle {
    let db = open_db();
    let settings: Option<Settings> = db.get("settings").ok().flatten().and_then(|s| serde_json::from_str(&s).ok());
    let meta = db.tracks_of(Source::Spotify).unwrap_or_default();

    let mut st = State { volume: 0.7, ..Default::default() };
    if let Some(s) = &settings {
        st.volume = s.volume;
        st.crossfade_secs = s.crossfade;
        st.queue.shuffle = s.shuffle;
        st.queue.repeat = match s.repeat {
            1 => Repeat::All,
            2 => Repeat::One,
            _ => Repeat::Off,
        };
    }
    st.local_playlists = db.playlists().unwrap_or_default();
    let volume = st.volume;
    let crossfade_ms = st.crossfade_secs as u64 * 1000;
    let state = Arc::new(Mutex::new(st));
    let (tx, rx) = unbounded_channel();

    let mut engine = Engine {
        state: state.clone(),
        tx: tx.clone(),
        repaint,
        spotify: None,
        soundcloud: None,
        mixer: mixer.clone(),
        decks: Default::default(),
        cur: 0,
        crossfade_ms,
        last_tick: Instant::now(),
        play_seq: 0,
        prefetch: None,
        prefetching: None,
        volume_dirty: None,
        meta,
        meta_inflight: HashSet::new(),
        db: db.clone(),
        http: reqwest::Client::new(),
        backdrop_gen: 0,
        art_inflight: HashSet::new(),
        artist_img_inflight: HashSet::new(),
        warm: Vec::new(),
        last_friends: Instant::now(),
        volume,
    };

    {
        let tx = tx.clone();
        rt.spawn(async move {
            let r = Spotify::connect(&mixer, DECKS).await;
            let r = r.map(|(sp, channels)| {
                for (deck, mut events) in channels.into_iter().enumerate() {
                    let tx2 = tx.clone();
                    tokio::spawn(async move {
                        while let Some(ev) = events.recv().await {
                            if tx2.send(Ev::Sp(deck, ev)).is_err() {
                                break;
                            }
                        }
                    });
                }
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
            // 50 ms: geçişler akıcı ilerlesin. Boştayken iş yok denecek kadar az.
            let mut iv = tokio::time::interval(Duration::from_millis(50));
            loop {
                iv.tick().await;
                if tx.send(Ev::Tick).is_err() {
                    break;
                }
            }
        });
    }
    // Son oturumun kütüphanesi: ağ gelene dek beğeniler ve playlist'ler hemen görünsün.
    if engine.restore_snapshot() {
        engine.rebuild_liked();
        engine.compute_top_artists();
    }
    rt.spawn(engine.run(rx));
    Handle { state, db, tx }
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
                self.spotify = Some(Arc::new(sp));
                self.st().spotify = Conn::Ready;
                self.command(Cmd::LoadFriends);
                self.load_profile();
                self.load_playlists(Source::Spotify);
                self.command(Cmd::LoadList(ListId::Liked(Source::Spotify)));
            }
            Ev::SpotifyReady(Err(e)) => self.st().spotify = Conn::Failed(format!("{e:#}")),
            Ev::SoundCloudReady(Ok(sc)) => {
                {
                    let mut st = self.st();
                    if st.profile.is_none() && !sc.username.is_empty() {
                        st.profile = Some((sc.username.clone(), sc.avatar.clone()));
                    }
                    st.sc_user = Some((sc.username.clone(), sc.avatar.clone()));
                }
                self.soundcloud = Some(Arc::new(sc));
                self.st().soundcloud = Conn::Ready;
                self.load_playlists(Source::SoundCloud);
                self.command(Cmd::LoadList(ListId::Liked(Source::SoundCloud)));
                if let Some(sc) = self.soundcloud.clone() {
                    let tx = self.tx.clone();
                    tokio::spawn(async move {
                        match sc.made_for_you().await {
                            Ok(p) => drop(tx.send(Ev::Playlists(p))),
                            Err(e) => log::warn!("SoundCloud senin için: {e:#}"),
                        }
                    });
                }
            }
            Ev::SoundCloudReady(Err(e)) => self.st().soundcloud = Conn::Failed(format!("{e:#}")),
            Ev::Playlists(mut pls) => {
                // Daha önce üretilmiş mozaik kapaklar.
                for p in pls.iter_mut().filter(|p| p.image.is_none()) {
                    p.image = self.db.get(&format!("kapak:{}", p.id)).ok().flatten();
                }
                // Aynı kaynaktan gelen liste grubunu bütün olarak değiştir (silinen playlist'ler
                // açılış önbelleğinde kalmasın). Spotify tek olayda gelir; SoundCloud'un kendi
                // listeleri ve "senin için" listeleri ayrı olaylarla.
                let group = |p: &PlaylistInfo| (p.source, p.source == Source::SoundCloud && p.made_for_you);
                let groups: HashSet<(Source, bool)> = pls.iter().map(group).collect();
                let mut st = self.st();
                st.playlists.retain(|old| !groups.contains(&group(old)) && !pls.iter().any(|n| n.id == old.id));
                st.playlists.append(&mut pls);
                st.playlists.sort_by_key(|p| p.source == Source::SoundCloud);
                if let Ok(json) = serde_json::to_string(&st.playlists) {
                    drop(st);
                    let _ = self.db.set("liste:playlistler", &json);
                }
            }
            Ev::Friends(f) => self.st().friends = f,
            Ev::Waveform(id, w) => {
                let mut st = self.st();
                if st.queue.current().is_some_and(|t| t.id == id) {
                    st.waveform = Some((id, w));
                }
            }
            Ev::Profile(name, img) => self.st().profile = Some((name, img)),
            Ev::PlaylistArt(id, url) => {
                let _ = self.db.set(&format!("kapak:{id}"), &url);
                let mut st = self.st();
                if let Some(p) = st.playlists.iter_mut().find(|p| p.id == id) {
                    p.image = Some(url);
                }
            }
            Ev::ArtistImage(key, url) => {
                let _ = self.db.set(&format!("sanatci:{key}"), &url);
                let mut st = self.st();
                if let Some(a) = st.top_artists.iter_mut().find(|a| a.key == key) {
                    a.image = Some(url);
                }
            }
            Ev::Radio(Ok(tracks)) if !tracks.is_empty() => {
                {
                    let mut st = self.st();
                    st.lists.entry(ListId::Radio).or_default().tracks = tracks.clone();
                    st.queue.set(tracks, 0);
                }
                self.play_current(0);
            }
            Ev::Radio(r) => {
                let msg = r.err().map(|e| format!("{e:#}")).unwrap_or_else(|| "boş".into());
                self.st().toast(format!("Radyo başlatılamadı: {msg}"));
            }
            Ev::LikeFailed(t, was, err) => {
                self.set_like_state(&t, was);
                self.st().toast(format!("Beğeni kaydedilemedi: {err}"));
            }
            Ev::List(id, res) => {
                let liked_list = matches!(id, ListId::Liked(_));
                // SoundCloud parçaları tam meta veriyle geliyor: karışık listeler için önbelleğe yaz.
                if let Ok(tracks) = &res {
                    let sc: Vec<Track> = tracks.iter().filter(|t| t.source == Source::SoundCloud).cloned().collect();
                    if let Err(e) = self.db.upsert_tracks(&sc) {
                        log::warn!("önbellek yazılamadı: {e:#}");
                    }
                    self.save_snapshot_list(&id, tracks);
                }
                {
                    let mut st = self.st();
                    let list = st.lists.entry(id.clone()).or_default();
                    list.loading = false;
                    match res {
                        Ok(tracks) => list.tracks = tracks,
                        Err(e) => list.error = Some(format!("{e:#}")),
                    }
                }
                if liked_list {
                    self.rebuild_liked();
                    if id == ListId::Liked(Source::Spotify) {
                        // İlk ~400 beğeninin meta verisini arka planda ısıt (Top Artists için).
                        let st = self.st();
                        let missing: Vec<String> = st.lists[&id]
                            .tracks
                            .iter()
                            .take(400)
                            .filter(|t| !t.is_loaded())
                            .map(|t| t.id.clone())
                            .collect();
                        drop(st);
                        self.warm = missing;
                    }
                    self.compute_top_artists();
                }
            }
            Ev::Meta(tracks) => self.apply_meta(tracks),
            Ev::Sp(deck, ev) => self.spotify_event(deck, ev),
            Ev::Audio { deck, seq, id, data } => self.sc_audio_ready(deck, seq, id, data),
            Ev::NowArt(id, art) => {
                let current = self.st().queue.current().is_some_and(|t| t.id == id);
                if current {
                    self.st().now_art = art.clone();
                    match art {
                        Some(url) => self.fetch_backdrop(id, url),
                        // Kapaksız parça: önceki parçanın bulanık kapağı cam panellerde kalmasın.
                        None => self.st().backdrop = None,
                    }
                }
            }
            Ev::Backdrop(id, b) => {
                let mut st = self.st();
                if st.queue.current().is_some_and(|t| t.id == id) {
                    st.backdrop = Some(b);
                }
            }
            Ev::ArtistPage(key, r) => {
                let mut st = self.st();
                st.pages_loading.remove(&key);
                match r {
                    Ok(p) => {
                        st.artist_pages.insert(key, p);
                    }
                    Err(e) => {
                        log::warn!("sanatçı sayfası {key}: {e}");
                        st.pages_failed.insert(key, e);
                    }
                }
            }
            Ev::AlbumPage(key, r) => {
                let mut st = self.st();
                st.pages_loading.remove(&key);
                match r {
                    Ok(p) => {
                        // Kütüphane anahtarıyla açıldıysa servis adresiyle de bulunsun.
                        if p.id != key {
                            st.album_pages.insert(p.id.clone(), p.clone());
                        }
                        st.album_pages.insert(key, p);
                    }
                    Err(e) => {
                        log::warn!("albüm sayfası {key}: {e}");
                        st.pages_failed.insert(key, e);
                    }
                }
            }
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
                    let mut st = self.st();
                    st.queue.set(tracks, idx);
                    st.context = Some(list);
                    drop(st);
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
                for i in 0..DECKS {
                    self.apply_gain(i);
                }
                self.volume_dirty = Some(Instant::now());
            }
            Cmd::SetCrossfade(secs) => {
                self.crossfade_ms = secs as u64 * 1000;
                self.st().crossfade_secs = secs;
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
            Cmd::CreateLocal { name, add } => {
                let r = self.db.create_playlist(&name).and_then(|id| self.db.add_to_playlist(id, &add));
                self.local_changed(r, None);
            }
            Cmd::AddToLocal(id, tracks) => {
                let r = self.db.add_to_playlist(id, &tracks);
                self.local_changed(r, Some(id));
            }
            Cmd::RemoveFromLocal(id, index) => {
                let r = self.db.playlist_tracks(id).and_then(|tracks| {
                    let order: Vec<(Source, String)> = tracks
                        .into_iter()
                        .enumerate()
                        .filter(|(i, _)| *i != index)
                        .map(|(_, t)| (t.source, t.id))
                        .collect();
                    self.db.set_playlist_order(id, &order)
                });
                self.local_changed(r, Some(id));
            }
            Cmd::RenameLocal(id, name) => {
                let r = self.db.rename_playlist(id, &name);
                self.local_changed(r, None);
            }
            Cmd::DeleteLocal(id) => {
                let r = self.db.delete_playlist(id);
                self.st().lists.remove(&ListId::Local(id));
                self.local_changed(r, None);
            }
            Cmd::LoadFriends => {
                self.last_friends = Instant::now();
                let Some(sp) = self.spotify.clone() else { return };
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    match sp.friends().await {
                        Ok(f) => drop(tx.send(Ev::Friends(f))),
                        Err(e) => log::warn!("arkadaş etkinliği: {e:#}"),
                    }
                });
            }
            Cmd::NeedPlaylistArt(id) => {
                let Some(sp) = self.spotify.clone() else { return };
                if !id.starts_with("spotify:playlist:") || !self.art_inflight.insert(id.clone()) {
                    return;
                }
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    if let Some(url) = sp.mosaic(&id).await {
                        let _ = tx.send(Ev::PlaylistArt(id, url));
                    }
                });
            }
            Cmd::ToggleLike(t) => {
                let was = self.st().liked.contains(&t.like_key());
                self.set_like_state(&t, !was);
                let tx = self.tx.clone();
                match t.source {
                    Source::Spotify => {
                        let Some(sp) = self.spotify.clone() else { return };
                        tokio::spawn(async move {
                            if let Err(e) = sp.set_liked(&t.id, !was).await {
                                let _ = tx.send(Ev::LikeFailed(t, was, format!("{e:#}")));
                            }
                        });
                    }
                    Source::SoundCloud => {
                        let Some(sc) = self.soundcloud.clone() else { return };
                        tokio::spawn(async move {
                            if let Err(e) = sc.set_liked(&t.id, !was).await {
                                let _ = tx.send(Ev::LikeFailed(t, was, format!("{e:#}")));
                            }
                        });
                    }
                }
            }
            Cmd::StartRadio(seed) => {
                let tx = self.tx.clone();
                let meta = Arc::new(self.meta.clone());
                match seed.source {
                    Source::Spotify => {
                        let Some(sp) = self.spotify.clone() else { return };
                        tokio::spawn(async move {
                            let r = sp.radio(&seed.id).await.map(|uris| {
                                uris.into_iter().map(|u| meta.get(&u).cloned().unwrap_or_else(|| Track::stub(Source::Spotify, u))).collect()
                            });
                            let _ = tx.send(Ev::Radio(r));
                        });
                    }
                    Source::SoundCloud => {
                        let Some(sc) = self.soundcloud.clone() else { return };
                        tokio::spawn(async move {
                            let r = sc.related(&seed.id).await.map(|mut v| {
                                v.insert(0, seed);
                                v
                            });
                            let _ = tx.send(Ev::Radio(r));
                        });
                    }
                }
            }
            Cmd::SetPrivate(on) => self.st().private_session = on,
            Cmd::LoadArtist(key) => {
                {
                    let mut st = self.st();
                    if st.artist_pages.contains_key(&key) || !st.pages_loading.insert(key.clone()) {
                        return;
                    }
                    st.pages_failed.remove(&key);
                }
                let tx = self.tx.clone();
                let (sp, sc) = (self.spotify.clone(), self.soundcloud.clone());
                tokio::spawn(async move {
                    let r = match (key.strip_prefix("sc-user:"), sp, sc) {
                        (Some(id), _, Some(sc)) => sc.artist_page(id).await,
                        (None, Some(sp), _) if key.starts_with("spotify:artist:") => sp.artist_page(&key).await,
                        _ => Err(anyhow::anyhow!("bu sanatçının servis sayfası yok")),
                    };
                    let _ = tx.send(Ev::ArtistPage(key, r.map_err(|e| format!("{e:#}"))));
                });
            }
            Cmd::LoadAlbum { key, track } => {
                {
                    let mut st = self.st();
                    if st.album_pages.contains_key(&key) || !st.pages_loading.insert(key.clone()) {
                        return;
                    }
                    st.pages_failed.remove(&key);
                }
                let tx = self.tx.clone();
                let Some(sp) = self.spotify.clone() else {
                    let _ = tx.send(Ev::AlbumPage(key, Err("Spotify bağlı değil".into())));
                    return;
                };
                tokio::spawn(async move {
                    let r = async {
                        let uri = match (&track, key.starts_with("spotify:album:")) {
                            (_, true) => key.clone(),
                            (Some(t), false) => sp.album_of_track(t).await?,
                            (None, false) => anyhow::bail!("albüm Spotify'da bulunamadı"),
                        };
                        sp.album_page(&uri).await
                    }
                    .await;
                    let _ = tx.send(Ev::AlbumPage(key, r.map_err(|e| format!("{e:#}"))));
                });
            }
        }
    }

    fn load_profile(&self) {
        let Some(sp) = self.spotify.clone() else { return };
        let tx = self.tx.clone();
        tokio::spawn(async move {
            if let Ok((name, img)) = sp.profile().await {
                let _ = tx.send(Ev::Profile(name, img));
            }
        });
    }

    /// Beğeni kümesini ve beğenilenler listesini (iyimser olarak) günceller.
    fn set_like_state(&mut self, t: &Track, liked: bool) {
        let mut st = self.st();
        if liked {
            st.liked.insert(t.like_key());
        } else {
            st.liked.remove(&t.like_key());
        }
        let list = st.lists.entry(ListId::Liked(t.source)).or_default();
        list.tracks.retain(|x| x.key() != t.key());
        if liked {
            let mut t = t.clone();
            t.added_at = Some(chrono::Utc::now().timestamp_millis());
            list.tracks.insert(0, t);
        }
    }

    /// Beğeni listelerini ve playlist'leri son oturumdaki haliyle yükler (`loading` açık kalır;
    /// servisten taze liste gelince yerine geçer). Bir şey yüklendiyse true.
    fn restore_snapshot(&mut self) -> bool {
        let mut any = false;
        let sc_meta = self.db.tracks_of(Source::SoundCloud).unwrap_or_default();
        for (source, key) in [(Source::Spotify, "liste:begeni:sp"), (Source::SoundCloud, "liste:begeni:sc")] {
            let Some(json) = self.db.get(key).ok().flatten() else { continue };
            let Ok(ids) = serde_json::from_str::<Vec<(String, Option<i64>)>>(&json) else { continue };
            let meta = if source == Source::Spotify { &self.meta } else { &sc_meta };
            let tracks: Vec<Track> = ids
                .into_iter()
                .map(|(id, added_at)| {
                    let mut t = meta.get(&id).cloned().unwrap_or_else(|| Track::stub(source, id));
                    t.added_at = added_at;
                    t
                })
                .collect();
            let mut st = self.st();
            st.lists.insert(ListId::Liked(source), ListState { tracks, loading: true, error: None });
            any = true;
        }
        if let Some(pls) = self.db.get("liste:playlistler").ok().flatten().and_then(|j| serde_json::from_str::<Vec<PlaylistInfo>>(&j).ok()) {
            self.st().playlists = pls;
            any = true;
        }
        any
    }

    fn save_snapshot_list(&self, id: &ListId, tracks: &[Track]) {
        let key = match id {
            ListId::Liked(Source::Spotify) => "liste:begeni:sp",
            ListId::Liked(Source::SoundCloud) => "liste:begeni:sc",
            _ => return,
        };
        let ids: Vec<(&str, Option<i64>)> = tracks.iter().map(|t| (t.id.as_str(), t.added_at)).collect();
        if let Ok(json) = serde_json::to_string(&ids) {
            let _ = self.db.set(key, &json);
        }
    }

    fn rebuild_liked(&mut self) {
        let mut st = self.st();
        let keys: HashSet<String> = [Source::Spotify, Source::SoundCloud]
            .iter()
            .filter_map(|s| st.lists.get(&ListId::Liked(*s)))
            .flat_map(|l| l.tracks.iter().map(|t| t.like_key()))
            .collect();
        st.liked = keys;
    }

    /// Beğenilerden en çok parçası olan sanatçılar; görselleri önbellekten ya da servisten.
    fn compute_top_artists(&mut self) {
        let mut groups: HashMap<String, (String, Source, u32, HashSet<String>)> = HashMap::new();
        {
            let st = self.st();
            for src in [Source::Spotify, Source::SoundCloud] {
                let Some(l) = st.lists.get(&ListId::Liked(src)) else { continue };
                for t in l.tracks.iter().filter(|t| t.is_loaded() && !t.artist.is_empty()) {
                    let first = t.artist.split(", ").next().unwrap_or(&t.artist).to_string();
                    let e = groups.entry(t.artist_key()).or_insert_with(|| (first, t.source, 0, HashSet::new()));
                    e.2 += 1;
                    if !t.album.is_empty() {
                        e.3.insert(t.album.clone());
                    }
                }
            }
        }
        let mut list: Vec<ArtistInfo> = groups
            .into_iter()
            .map(|(key, (name, source, tracks, albums))| ArtistInfo {
                image: self.db.get(&format!("sanatci:{key}")).ok().flatten(),
                key,
                name,
                source,
                tracks,
                albums: albums.len() as u32,
            })
            .collect();
        list.sort_by(|a, b| b.tracks.cmp(&a.tracks).then(a.name.cmp(&b.name)));
        list.truncate(16);
        for a in list.iter().filter(|a| a.image.is_none()) {
            self.fetch_artist_image(a.key.clone());
        }
        self.st().top_artists = list;
    }

    fn fetch_artist_image(&mut self, key: String) {
        if !self.artist_img_inflight.insert(key.clone()) {
            return;
        }
        let tx = self.tx.clone();
        if let Some(uri) = key.strip_prefix("spotify:artist:").map(|_| key.clone()) {
            let Some(sp) = self.spotify.clone() else { return };
            tokio::spawn(async move {
                if let Some(url) = sp.artist_image(&uri).await {
                    let _ = tx.send(Ev::ArtistImage(key, url));
                }
            });
        } else if let Some(uid) = key.strip_prefix("sc-user:").map(String::from) {
            let Some(sc) = self.soundcloud.clone() else { return };
            tokio::spawn(async move {
                if let Some(url) = sc.user_avatar(&uid).await {
                    let _ = tx.send(Ev::ArtistImage(key, url));
                }
            });
        }
    }

    /// Karışık playlist değişti: listeyi tazele, açıksa içeriğini yeniden yükle.
    fn local_changed(&mut self, r: anyhow::Result<()>, reload: Option<i64>) {
        if let Err(e) = r {
            self.st().toast(format!("Playlist kaydedilemedi: {e:#}"));
        }
        self.refresh_local();
        if let Some(id) = reload
            && self.st().lists.contains_key(&ListId::Local(id))
        {
            self.load_list(ListId::Local(id));
        }
    }

    fn refresh_local(&mut self) {
        let pls = self.db.playlists().unwrap_or_default();
        self.st().local_playlists = pls;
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
                            .map(|(u, added)| {
                                let mut t = meta.get(&u).cloned().unwrap_or_else(|| Track::stub(Source::Spotify, u));
                                t.added_at = added;
                                t
                            })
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
            ListId::Search | ListId::Radio => {}
            // Yerel kaynaklar: veritabanından anında; meta verisi olmayan Spotify satırları
            // görünür olunca NeedMeta ile dolar.
            ListId::Local(_) | ListId::Recent | ListId::Top => {
                let r = match &id {
                    ListId::Local(pid) => self.db.playlist_tracks(*pid),
                    ListId::Recent => self.db.recent_tracks(50),
                    _ => self.db.top_tracks(50).map(|v| v.into_iter().map(|(t, _)| t).collect()),
                };
                let r = r.map(|tracks| {
                    tracks
                        .into_iter()
                        .map(|t| if t.is_loaded() { t } else { meta.get(&t.id).cloned().unwrap_or(t) })
                        .collect()
                });
                let _ = tx.send(Ev::List(id, r));
            }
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
                    // Eklenme tarihi listeye ait: meta veri gelince korunmalı.
                    let added = slot.added_at;
                    *slot = (*t).clone();
                    slot.added_at = added;
                }
            }
        }
        for t in &tracks {
            st.queue.fill_meta(t);
        }
        drop(st);
        // Destelerdeki kopyalar da: crossfade "sona ne kadar kaldı"yı süreden hesaplıyor.
        for d in self.decks.iter_mut() {
            if let Some(slot) = d.track.as_mut().filter(|s| s.source == Source::Spotify && !s.is_loaded())
                && let Some(t) = by_id.get(slot.id.as_str())
            {
                *slot = (*t).clone();
            }
        }
        if let Err(e) = self.db.upsert_tracks(&tracks) {
            log::warn!("önbellek yazılamadı: {e:#}");
        }
    }

    // ---------- oynatma ----------

    fn apply_gain(&self, i: usize) {
        let g = self.volume * self.decks[i].fade;
        match self.decks[i].source() {
            Some(Source::Spotify) => {
                if let Some(sp) = &self.spotify {
                    sp.lanes[i].bus.set_gain(g);
                }
            }
            Some(Source::SoundCloud) => {
                if let Some(s) = &self.decks[i].sc {
                    s.set_volume(g);
                }
            }
            None => {}
        }
    }

    /// Desteyi `to` hedefine `ms` içinde götür (0 = hemen).
    fn fade(&mut self, i: usize, to: f32, ms: u64) {
        let d = &mut self.decks[i];
        d.fade_to = to;
        if ms == 0 {
            d.fade = to;
        } else {
            d.fade_rate = (to - d.fade).abs().max(0.01) / (ms as f32 / 1000.0);
        }
        self.apply_gain(i);
    }

    fn stop_deck(&mut self, i: usize) {
        if let Some(id) = self.decks[i].play_id {
            let d = &self.decks[i];
            let listened = d.listened + d.resumed_at.map_or(Duration::ZERO, |t| t.elapsed());
            if let Err(e) = self.db.play_finished(id, listened.as_millis() as u64) {
                log::warn!("çalma kaydı güncellenemedi: {e:#}");
            }
        }
        match self.decks[i].source() {
            Some(Source::Spotify) => {
                if let Some(sp) = &self.spotify {
                    sp.lanes[i].stop();
                }
            }
            Some(Source::SoundCloud) => {
                if let Some(s) = self.decks[i].sc.take() {
                    s.stop();
                }
            }
            None => {}
        }
        self.decks[i] = Deck::default();
        if i != self.cur {
            self.st().fading_out = None;
        }
    }

    fn stop_all(&mut self) {
        for i in 0..DECKS {
            self.stop_deck(i);
        }
    }

    /// Elle başlatılan çalma: yeni parça hemen, eski kısa bir kısılmayla.
    fn play_current(&mut self, start_ms: u64) {
        self.play_current_with(start_ms, 0, MANUAL_FADE_OUT_MS);
    }

    /// Kuyruğun mevcut parçasını boştaki destede başlatır. Eski deste `fade_out_ms` içinde
    /// kısılıp durur; yeni deste `fade_in_ms` içinde açılır (crossfade'de ikisi eşit).
    fn play_current_with(&mut self, start_ms: u64, fade_in_ms: u64, fade_out_ms: u64) {
        let Some(track) = self.st().queue.current().cloned() else { return };
        let old = self.cur;
        let new = (old + 1) % DECKS;
        // Önceki bir geçişten kalan ses varsa hemen sustur; yeni parça o desteye gelecek.
        self.stop_deck(new);
        if self.decks[old].track.is_some() {
            if fade_out_ms > 0 {
                self.fade(old, 0.0, fade_out_ms);
                self.st().fading_out = self.decks[old].source();
            } else {
                self.stop_deck(old);
            }
        }
        self.cur = new;
        self.play_seq += 1;
        let seq = self.play_seq;
        let play_id = if self.st().private_session { None } else { self.db.play_started(&track).ok() };
        {
            let d = &mut self.decks[new];
            d.track = Some(track.clone());
            d.start_ms = start_ms;
            d.seq = seq;
            d.play_id = play_id;
            d.resumed_at = Some(Instant::now());
            d.fade = if fade_in_ms > 0 { 0.0 } else { 1.0 };
        }
        self.fade(new, 1.0, fade_in_ms);
        {
            let mut st = self.st();
            st.playing = false;
            st.buffering = true;
            st.set_position(start_ms);
            st.now_art = None;
        }
        self.fetch_now_art(&track);
        self.st().waveform = None;
        if track.source == Source::SoundCloud
            && let Some(sc) = self.soundcloud.clone()
        {
            let (tx, id) = (self.tx.clone(), track.id.clone());
            tokio::spawn(async move {
                if let Ok(w) = sc.waveform(&id, 240).await {
                    let _ = tx.send(Ev::Waveform(id, w));
                }
            });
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
                self.apply_gain(new);
                if let Err(e) = sp.lanes[new].load(&track.id, start_ms as u32) {
                    self.st().toast(format!("Spotify: {e}"));
                }
            }
            Source::SoundCloud => {
                if let Some((id, data)) = self.prefetch.take() {
                    if id == track.id {
                        return self.sc_audio_ready(new, seq, id, Ok(data));
                    }
                    self.prefetch = Some((id, data));
                }
                let Some(sc) = self.soundcloud.clone() else {
                    return self.st().toast("SoundCloud bağlı değil");
                };
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    let data = sc.fetch_audio(&track.id).await;
                    let _ = tx.send(Ev::Audio { deck: new, seq, id: track.id, data });
                });
            }
        }
    }

    fn sc_audio_ready(&mut self, deck: usize, seq: u64, id: String, data: anyhow::Result<Vec<u8>>) {
        // Kullanıcı bu arada başka parçaya geçtiyse eski indirmeyi önbelleğe at, çalma.
        if self.decks[deck].seq != seq || self.decks[deck].track.as_ref().is_none_or(|t| t.id != id) {
            if let Ok(d) = data {
                self.prefetch = Some((id, d));
            }
            return;
        }
        let data = match data {
            Ok(d) => d,
            Err(e) => {
                self.st().toast(format!("SoundCloud: {e:#}"));
                return if deck == self.cur { self.next(true) } else { self.stop_deck(deck) };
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
                return if deck == self.cur { self.next(true) } else { self.stop_deck(deck) };
            }
        };
        let sink = Sink::connect_new(&self.mixer);
        sink.append(src);
        let start = self.decks[deck].start_ms;
        if start > 0 {
            let _ = sink.try_seek(Duration::from_millis(start));
        }
        self.decks[deck].sc = Some(sink);
        self.apply_gain(deck);
        if deck == self.cur {
            let mut st = self.st();
            st.playing = true;
            st.buffering = false;
        }
        self.maybe_prefetch();
    }

    /// Kapağı indirip bulanık arka plan ve paleti üret (iş parçacığında; çözme CPU işi).
    fn fetch_backdrop(&mut self, id: String, url: String) {
        self.backdrop_gen += 1;
        let (tx, http, generation) = (self.tx.clone(), self.http.clone(), self.backdrop_gen);
        tokio::spawn(async move {
            let Ok(resp) = http.get(&url).send().await else { return };
            let Ok(bytes) = resp.bytes().await else { return };
            let analyzed = tokio::task::spawn_blocking(move || backdrop::analyze(&bytes, generation)).await;
            if let Ok(Some(b)) = analyzed {
                let _ = tx.send(Ev::Backdrop(id, b));
            }
        });
    }

    fn fetch_now_art(&self, track: &Track) {
        match track.source {
            // SoundCloud kapak adresinde boyut yazıyor: "-large" (100 px) yerine 500 px.
            Source::SoundCloud => {
                let art = track.artwork.as_ref().map(|a| a.replace("-large.", "-t500x500."));
                let _ = self.tx.send(Ev::NowArt(track.id.clone(), art));
            }
            Source::Spotify => {
                let Some(sp) = self.spotify.clone() else { return };
                let (tx, id) = (self.tx.clone(), track.id.clone());
                tokio::spawn(async move {
                    let art = sp.cover_large(&id).await;
                    let _ = tx.send(Ev::NowArt(id, art));
                });
            }
        }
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

    /// `auto`: parça kendiliğinden bitti (eski deste zaten sustu, kısma yok).
    fn next(&mut self, auto: bool) {
        if self.st().queue.advance(auto).is_some() {
            self.play_current_with(0, 0, if auto { 0 } else { MANUAL_FADE_OUT_MS });
        } else {
            self.stop_all();
            let mut st = self.st();
            st.playing = false;
            st.buffering = false;
            st.set_position(0);
        }
    }

    fn toggle_play(&mut self) {
        if self.decks.iter().all(|d| d.track.is_none()) {
            // Hiçbir şey çalmıyorsa ama kuyrukta parça varsa baştan başlat.
            if self.st().queue.current().is_some() {
                self.play_current(0);
            }
            return;
        }
        let playing = self.st().playing;
        for i in 0..DECKS {
            let d = &mut self.decks[i];
            if playing {
                if let Some(t) = d.resumed_at.take() {
                    d.listened += t.elapsed();
                }
            } else if d.track.is_some() {
                d.resumed_at = Some(Instant::now());
            }
            match self.decks[i].source() {
                Some(Source::Spotify) => {
                    if let Some(sp) = &self.spotify {
                        if playing { sp.lanes[i].pause() } else { sp.lanes[i].resume() }
                    }
                }
                Some(Source::SoundCloud) => {
                    if let Some(s) = &self.decks[i].sc {
                        if playing { s.pause() } else { s.play() }
                    }
                }
                None => {}
            }
        }
        let pos = self.st().position_ms();
        let mut st = self.st();
        st.playing = !playing;
        st.set_position(pos);
    }

    fn seek(&mut self, ms: u64) {
        // Geçiş sürerken atlanırsa eski parçayı beklemeden kes.
        let old = (self.cur + 1) % DECKS;
        if self.decks[old].track.is_some() {
            self.stop_deck(old);
        }
        let i = self.cur;
        match self.decks[i].source() {
            Some(Source::Spotify) => {
                if let Some(sp) = &self.spotify {
                    sp.lanes[i].seek(ms as u32);
                }
            }
            Some(Source::SoundCloud) => {
                if let Some(s) = &self.decks[i].sc {
                    let _ = s.try_seek(Duration::from_millis(ms));
                }
            }
            None => {}
        }
        self.st().set_position(ms);
    }

    fn spotify_event(&mut self, deck: usize, ev: PlayerEvent) {
        let deck_track = self.decks[deck].track.as_ref().filter(|t| t.source == Source::Spotify).map(|t| t.id.clone());
        let mine = |uri: &librespot::core::SpotifyUri| deck_track.is_some() && uri.to_uri().ok() == deck_track;
        // Kısılmakta olan eski deste: sadece bittiğini dinle.
        if deck != self.cur {
            if let PlayerEvent::EndOfTrack { track_id, .. } | PlayerEvent::Unavailable { track_id, .. } = &ev
                && mine(track_id)
            {
                self.stop_deck(deck);
            }
            return;
        }
        match ev {
            PlayerEvent::Playing { track_id, position_ms, .. } if mine(&track_id) => {
                let mut st = self.st();
                st.playing = true;
                st.buffering = false;
                st.set_position(position_ms as u64);
            }
            PlayerEvent::Paused { track_id, position_ms, .. } if mine(&track_id) => {
                let mut st = self.st();
                st.playing = false;
                st.set_position(position_ms as u64);
            }
            PlayerEvent::Seeked { track_id, position_ms, .. }
            | PlayerEvent::PositionCorrection { track_id, position_ms, .. }
            | PlayerEvent::PositionChanged { track_id, position_ms, .. }
                if mine(&track_id) =>
            {
                self.st().set_position(position_ms as u64);
            }
            PlayerEvent::EndOfTrack { track_id, .. } if mine(&track_id) => self.next(true),
            PlayerEvent::Unavailable { track_id, .. } if mine(&track_id) => {
                self.st().toast("Spotify: parça çalınamıyor (bölge kısıtı ya da audio key hatası)");
                self.next(true);
            }
            PlayerEvent::TimeToPreloadNextTrack { .. } => {
                let next = self.st().queue.peek_next().cloned();
                match next {
                    // Sıradaki parça diğer destede çalacak: önyüklemeyi oraya yap.
                    Some(t) if t.source == Source::Spotify => {
                        if let (Some(sp), Ok(uri)) = (&self.spotify, librespot::core::SpotifyUri::from_uri(&t.id)) {
                            sp.lanes[(deck + 1) % DECKS].player.preload(uri);
                        }
                    }
                    _ => self.maybe_prefetch(),
                }
            }
            _ => {}
        }
    }

    fn tick(&mut self) {
        let dt = self.last_tick.elapsed().as_secs_f32();
        self.last_tick = Instant::now();
        if self.volume_dirty.is_some_and(|t| t.elapsed() > Duration::from_millis(400)) {
            self.volume_dirty = None;
            self.save_settings();
        }

        // Geçiş çarpanlarını ilerlet; sıfıra inen eski desteyi durdur.
        for i in 0..DECKS {
            let d = &mut self.decks[i];
            if d.track.is_none() || d.fade == d.fade_to {
                continue;
            }
            let step = d.fade_rate * dt;
            d.fade = if d.fade < d.fade_to { (d.fade + step).min(d.fade_to) } else { (d.fade - step).max(d.fade_to) };
            let done_out = d.fade == 0.0 && d.fade_to == 0.0;
            self.apply_gain(i);
            if done_out && i != self.cur {
                self.stop_deck(i);
            }
        }

        let cur = self.cur;
        // SoundCloud: rodio olay yollamıyor; bitişi ve konumu yokla.
        if self.decks[cur].source() == Some(Source::SoundCloud) {
            let ended = self.decks[cur].sc.as_ref().is_some_and(|s| s.empty());
            if ended && self.st().playing {
                self.next(true);
                (self.repaint)();
                return;
            } else if let Some(s) = &self.decks[cur].sc {
                let pos = s.get_pos().as_millis() as u64;
                self.st().set_position(pos);
            }
        }

        // Crossfade: sona `crossfade` kadar kala sıradakini diğer destede başlat.
        let other_busy = self.decks[(cur + 1) % DECKS].track.is_some();
        if self.crossfade_ms > 0 && !other_busy && self.st().playing {
            let dur = self.decks[cur].track.as_ref().map_or(0, |t| t.duration_ms);
            let pos = self.st().position_ms();
            let xf = self.crossfade_ms;
            if dur > 2 * xf && pos + xf >= dur && pos < dur && self.st().queue.peek_next().is_some() {
                self.st().queue.advance(true);
                self.play_current_with(0, xf, xf);
                (self.repaint)();
            }
        }

        // Arkadaş etkinliği iki dakikada bir tazelenir.
        if self.spotify.is_some() && self.last_friends.elapsed() > Duration::from_secs(120) {
            self.command(Cmd::LoadFriends);
        }
        // Meta ısıtma: önceki parti bitince sıradaki 60'ı iste.
        if !self.warm.is_empty() && self.meta_inflight.is_empty() {
            let n = self.warm.len().min(60);
            let batch: Vec<String> = self.warm.drain(..n).collect();
            self.fetch_meta(batch);
            if self.warm.is_empty() {
                self.compute_top_artists();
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
            crossfade: st.crossfade_secs,
        };
        drop(st);
        if let Ok(json) = serde_json::to_string(&s)
            && let Err(e) = self.db.set("settings", &json)
        {
            log::warn!("ayarlar kaydedilemedi: {e:#}");
        }
    }
}
