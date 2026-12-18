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
    db::{Db, LocalPlaylist},
    model::{
        AlbumCard, AlbumPage, ArtistInfo, ArtistPage, ArtistRef, BrowseCategory, Context, Friend, ListId, PlayContext, PlaylistInfo, SearchResults, Shelf, Source,
        Track,
    },
    queue::{Queue, QueueItem, QueueSnapshot, Repeat},
    soundcloud::SoundCloud,
    spotify::Spotify,
};

mod remote;

/// Spotify Connect durumu: hesaptaki cihazlar, çalmanın sürdüğü cihaz ve uzaktan çalma.
#[derive(Debug, Clone, Default)]
pub struct ConnectState {
    /// Soundify Connect cihazı olarak kayıtlı (telefondaki Spotify'da görünüyor).
    pub ready: bool,
    pub error: Option<String>,
    pub own_id: String,
    /// Hesaptaki diğer cihazlar (telefon, hoparlör, TV).
    pub devices: Vec<crate::connect::DeviceInfo>,
    /// Çalmanın sürdüğü cihaz; Soundify'ın kendisi olabilir.
    pub active: Option<String>,
    /// Uzaktan çalma: oynatıcı bu cihazı yansıtır, denetimler ona gider.
    pub remote: Option<Remote>,
}

/// Connect üzerinden süren çalma.
#[derive(Debug, Clone)]
pub struct Remote {
    /// Soundify'ın kendi Connect cihazı (ses bu bilgisayarda, telefondan da yönetilir).
    pub here: bool,
    pub device_id: String,
    pub name: String,
    pub kind: crate::connect::Kind,
    pub track: Option<Track>,
    /// Uzak cihazın ses seviyesi (burada çalarken uygulamanınki geçerli).
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// Burada çalan bağlamı telefon başlattı (kuyruk onu bilmiyor): sonraki/önceki, karıştırma
    /// ve tekrar doğrudan Connect oynatıcısına gider.
    pub foreign: bool,
}

#[derive(Debug, Clone, Default)]
pub enum Conn {
    #[default]
    Connecting,
    Ready,
    Failed(String),
    /// Giriş yapılmamış (yeni kurulum ya da çıkış yapıldı): kurulum ekranı ya da Ayarlar'dan bağlanır.
    LoggedOut,
}

#[derive(Default)]
pub struct ListState {
    /// Paylaşımlı: arayüz her karede kopyalamadan okur; değişince yalnız o an kopyalanır
    /// (`Arc::make_mut`). 7 bin parçalık beğeni listesi her karede çoğaltılmıyor.
    pub tracks: Arc<Vec<Track>>,
    pub loading: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

/// Bildirimdeki düğmenin yaptığı iş ("Geri al", "Aç").
#[derive(Debug, Clone)]
pub enum ToastAction {
    /// Beğeniyi eski hâline döndür (parça yeniden beğenilir ya da beğeni kalkar).
    Like(Track),
    /// Yerel playlist'ten çıkarılan parçayı eski yerine, eski eklenme tarihiyle koy.
    LocalInsert { id: i64, index: usize, track: Track },
    /// Spotify playlist'inden çıkarılan parçayı servisteki eski (ham) konumuna koy.
    SpotifyInsert { uri: String, raw_index: usize, track: String },
    /// Kuyruktan çıkarılan parçayı geri koy (elle kuyruğun başına).
    Requeue(Track),
    /// Listeyi aç.
    Open(ListId),
    /// Gizlenen sanatçıyı yeniden çal (anahtar, ad).
    UnhideArtist(String, String),
    /// Temizlenen elle kuyruğu geri koy (eski sırasıyla).
    RestoreQueue(Vec<Track>),
}

/// Öneri isteğinin amacı: sonuç nereye gidecek.
#[derive(Debug, Clone)]
pub enum RecPurpose {
    /// Radyo / otomatik devam: bağlam adı; `seed` verilirse en başta o çalar. `play` false ise
    /// istasyon yalnız hazırlanır (radyo sayfasında açılır, çalmaz).
    Radio { ctx: Box<PlayContext>, seed: Option<Box<Track>>, play: bool },
    /// Playlist sayfasının altındaki "Önerilen parçalar".
    Suggest(ListId),
}

/// Ekranın altında kısa süre görünen bildirim. Süresi dolunca hemen silinmez: arayüz
/// `TOAST_EXIT` boyunca çıkış animasyonunu oynatır, sonra motor kaldırır.
#[derive(Debug, Clone)]
pub struct Toast {
    pub id: u64,
    pub kind: ToastKind,
    pub text: String,
    pub at: Instant,
    /// Aynı anahtarlı yeni bildirim eskisinin yerine geçer (gizli oturum aç/kapa gibi).
    pub key: Option<&'static str>,
    /// Düğme: (etiket, iş).
    pub action: Option<(&'static str, ToastAction)>,
    /// Yerine yenisi yazıldığı an (kısa bir "nabız" animasyonu için).
    pub bumped: Option<Instant>,
    /// Üzerinde durulmaya başlandığı an: bu sürede yaşı ilerlemez (süre durur, sıfırlanmaz).
    pub held: Option<Instant>,
}

/// Bildirimin çıkış animasyonu süresi.
pub const TOAST_EXIT: Duration = Duration::from_millis(260);
/// Aynı anda en fazla bu kadar bildirim görünür; fazlası en eskiden başlayarak çıkar.
const TOAST_MAX: usize = 3;

impl Toast {
    /// Hatalar ve düğmeli bildirimler (geri almaya vakit kalsın) biraz daha uzun kalır.
    pub fn ttl(&self) -> Duration {
        Duration::from_millis(if self.kind == ToastKind::Error || self.action.is_some() { 6000 } else { 3500 })
    }

    /// Görünür kaldığı süre (üzerinde durulan süre sayılmaz).
    pub fn age(&self) -> Duration {
        self.held.unwrap_or_else(Instant::now).saturating_duration_since(self.at)
    }

    /// Henüz çıkışa geçmedi.
    pub fn alive(&self) -> bool {
        self.age() < self.ttl()
    }

    /// Hemen çıkış animasyonuna geçir.
    pub fn dismiss(&mut self) {
        self.held = None;
        if self.alive() {
            self.at = Instant::now().checked_sub(self.ttl()).unwrap_or(self.at);
        }
    }

    /// Üzerinde durulurken süre durur; bırakılınca kaldığı yerden işler (baştan başlamaz).
    pub fn set_held(&mut self, on: bool) {
        match (on, self.held) {
            (true, None) if self.alive() => self.held = Some(Instant::now()),
            (false, Some(h)) => {
                self.at += h.elapsed();
                self.held = None;
            }
            _ => {}
        }
    }
}

/// Otomatik güncellemenin durumu (bkz. `crate::update`).
#[derive(Debug, Clone, Default)]
pub struct UpdateState {
    pub checking: bool,
    /// Bulunan yeni sürüm.
    pub available: Option<crate::update::Release>,
    /// İndirme ilerlemesi (0..1); kurulum başlayınca 1.
    pub progress: Option<f32>,
    pub error: Option<String>,
    /// Kurulum başladı: arayüz uygulamayı kapatmalı (kurulum yerine yazacak ve yeniden açacak).
    pub restart: bool,
    /// Son denetim (elle denetimde "güncel" bildirimi için).
    pub checked: bool,
}

/// Uyku zamanlayıcısı: belli bir süre sonra ya da çalan parça bitince dur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sleep {
    Minutes(u32),
    EndOfTrack,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SleepTimer {
    pub choice: Sleep,
    /// Süreli seçimde durma anı.
    pub deadline: Option<Instant>,
}

impl SleepTimer {
    /// Kalan süre (süreli değilse None).
    pub fn remaining(&self) -> Option<Duration> {
        self.deadline.map(|d| d.saturating_duration_since(Instant::now()))
    }
}

/// Uyku zamanlayıcısı dolarken sesin kısıldığı son süre.
const SLEEP_FADE: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct State {
    pub spotify: Conn,
    pub soundcloud: Conn,
    pub playlists: Vec<PlaylistInfo>,
    /// Kütüphanede olmayan ama görülen playlist'ler (arama, göz at, sanatçı sayfası): açılınca
    /// başlık ve kapak bilinsin.
    pub known_playlists: HashMap<String, PlaylistInfo>,
    /// Soundify'ın kendi karışık playlist'leri.
    pub local_playlists: Vec<LocalPlaylist>,
    /// Çalan parçanın büyük kapağı ("Şimdi çalıyor").
    pub now_art: Option<String>,
    /// Spotify arkadaş etkinliği, en yeni önce.
    pub friends: Vec<Friend>,
    /// Arkadaş etkinliği isteniyor (yenile düğmesi dönsün).
    pub friends_loading: bool,
    /// (görünen ad, profil fotoğrafı)
    pub profile: Option<(String, Option<String>)>,
    /// Spotify kullanıcı kimliği (profil bağlantısı için).
    pub spotify_user: Option<String>,
    /// SoundCloud hesabı (kullanıcı adı, avatar).
    pub sc_user: Option<(String, Option<String>)>,
    /// Gizli oturum: dinleme geçmişine yazılmaz.
    pub private_session: bool,
    pub sleep: Option<SleepTimer>,
    /// Spotify akış kalitesi (0 = 96, 1 = 160, 2 = 320 kbps) ve ses dengeleme; Spotify
    /// yeniden bağlanınca uygulanır.
    pub quality: u8,
    pub normalize: bool,
    /// Spotify kullanıcı kimliği → görünen ad (playlist sahipleri).
    pub user_names: HashMap<String, String>,
    /// Son oluşturulan Soundify playlist'i (arayüz "oluşturunca aç" için alır).
    pub last_created: Option<i64>,
    /// Beğenilen parçaların anahtarları (`Track::like_key`); kalp düğmelerinin durumu.
    pub liked: HashSet<String>,
    /// Kütüphaneden çıkarılan en çok parçası olan sanatçılar.
    pub top_artists: Vec<ArtistInfo>,
    /// Kuyruğun nereden çaldığı (oynatıcıdaki bağlantı, "çalıyor" göstergeleri).
    pub context: Option<PlayContext>,
    /// Son çalınan bağlamlar ve en son çalan parçaları (ana sayfa kısayolları).
    pub recent_contexts: Vec<(PlayContext, Track)>,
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
    pub muted: bool,
    /// Bağlam bitince benzer parçalarla devam et.
    pub autoplay: bool,
    /// 0 = kapalı.
    pub crossfade_secs: u32,
    /// Crossfade sırasında kısılmakta olan eski parçanın kaynağı.
    pub fading_out: Option<Source>,
    /// Ses çıkış akışı öldü (aygıt kare çekmiyor): arayüz akışı yeniden açar ve bunu indirir.
    pub output_lost: bool,
    pub toasts: Vec<Toast>,
    toast_seq: u64,
    /// Servisten çekilen sanatçı/albüm sayfaları (oturum boyunca önbellek).
    pub artist_pages: HashMap<String, ArtistPage>,
    /// Sanatçı adına göre başka kaynaklardan fotoğraflar (büyük oynatıcı zemini).
    pub artist_photos: HashMap<String, Vec<String>>,
    /// Güncelleme durumu.
    pub update: UpdateState,
    /// Çalınmasın istenen sanatçılar (anahtar → ad; kv `gizli_sanatcilar`).
    pub hidden_artists: std::collections::BTreeMap<String, String>,
    /// Podcast'ler: takip edilenler, arama (sorgu, sonuçlar) ve açılan şov sayfaları.
    pub podcasts: Option<std::result::Result<Vec<crate::model::Show>, String>>,
    /// Radyo sayfasında açık istasyon: çalınca kullanılacak bağlam ve tohum parça.
    pub station: Option<(PlayContext, Track)>,
    /// Yerel dosyaların biçimi (parça kimliği = yol → "FLAC · 24 bit · 96 kHz"); tarama sürüyor mu.
    pub local_quality: HashMap<String, crate::local::Quality>,
    pub local_scanning: bool,
    pub podcast_search: (String, Vec<crate::model::Show>),
    pub show_pages: HashMap<String, crate::model::ShowPage>,
    pub album_pages: HashMap<String, AlbumPage>,
    /// Çalan parçanın sözleri ve (SoundCloud) yorumları: (parça kimliği, sonuç). Yalnız son
    /// istenen parçanınki tutulur.
    pub lyrics: Option<(String, std::result::Result<Option<crate::model::Lyrics>, String>)>,
    /// Çalan SoundCloud parçasının sözlerinin sese eşlenmesi: (parça kimliği, sonuç).
    pub lyric_align: Option<(String, crate::lyralign::Auto)>,
    /// Zamansız sözleri sesten zamanlama sürüyor: parça kimliği.
    pub lyric_timing: Option<String>,
    /// Sesten söz: model, çalan parçanın dinlenmesi, kendiliğinden dinleme ayarı.
    pub listen: crate::transcribe::Listen,
    /// Söz kaynakları listesi: (parça, bulunanlar; `None` = aranıyor).
    pub lyric_options: Option<(String, Option<Vec<crate::model::Lyrics>>)>,
    pub comments: Option<(String, std::result::Result<Vec<crate::model::Comment>, String>)>,
    /// Çalan parçanın künyesi (Spotify).
    pub credits: Option<(String, std::result::Result<crate::model::Credits, String>)>,
    /// Profil sayfası ve en çok dinlenenler (zaman aralığı → sanatçılar, parçalar).
    pub me: Option<crate::model::MyProfile>,
    pub top_content: HashMap<String, (Vec<ArtistRef>, Vec<Track>)>,
    /// Spotify kütüphanesinde kayıtlı albümler ve takip edilen sanatçılar (yüklenmediyse None).
    pub saved_albums: Option<Vec<AlbumCard>>,
    pub followed_artists: Option<Vec<ArtistRef>>,
    /// Sanatçıların bütün yayınları (diskografi sayfası), sanatçı anahtarıyla.
    pub discographies: HashMap<String, crate::model::Discography>,
    /// Yüklenen ya da başarısız olan sayfa anahtarları (hata metniyle).
    pub pages_loading: HashSet<String>,
    pub pages_failed: HashMap<String, String>,
    /// Birleşik aramanın parça dışı sonuçları (parçalar `lists[Search]`'te).
    pub search: SearchResults,
    pub search_loading: bool,
    /// Göz at: Spotify kategorileri, SoundCloud rafları ve kategori sayfaları.
    pub browse: Vec<BrowseCategory>,
    pub sc_shelves: Vec<Shelf>,
    pub browse_pages: HashMap<String, Vec<Shelf>>,
    pub browse_loading: bool,
    pub browse_error: Option<String>,
    /// Playlist önerileri (liste → parçalar) ve hazırlananlar.
    pub suggestions: HashMap<ListId, Vec<Track>>,
    pub suggesting: HashSet<ListId>,
    /// Günlük karışımlar (öneri motorunun kütüphane kümelerinden ürettiği).
    pub mixes: Vec<crate::model::Mix>,
    pub mixes_loading: bool,
    /// Kadran: kendi dinleme geçmişinden kurulan istasyonlar (bkz. `stations.rs`).
    pub stations: Vec<crate::stations::Station>,
    /// Kadranın havuzu, `Track::like_key` ile: DJ cümlesi buradan çıkar.
    pub listened: HashMap<String, crate::stations::Listened>,
    /// "Bunu önerme" denen parçalar (`Track::like_key`).
    pub hidden: HashSet<String>,
    pub connect: ConnectState,
    /// Takip edilen sanatçıların son yayınları (yüklenmediyse None) ve yükleniyor mu.
    pub new_releases: Option<std::result::Result<Vec<crate::model::NewRelease>, String>>,
    pub new_releases_loading: bool,
}

impl State {
    /// Oynatıcıda görünen parça: Connect üzerinden çalıyorsa o, değilse kuyruğun parçası.
    pub fn now_track(&self) -> Option<&Track> {
        match &self.connect.remote {
            Some(r) => r.track.as_ref(),
            None => self.queue.current(),
        }
    }

    /// Spotify konumu sadece olaylarla geliyor; aradaki süreyi saatle dolduruyoruz.
    pub fn position_ms(&self) -> u64 {
        match (self.playing, self.position_at) {
            (true, Some(at)) => self.position_ms + at.elapsed().as_millis() as u64,
            _ => self.position_ms,
        }
    }

    pub(crate) fn set_position(&mut self, ms: u64) {
        self.position_ms = ms;
        self.position_at = Some(Instant::now());
    }

    /// Kullanıcıya kısa bildirim; hatalar ayrıca günlüğe yazılır.
    pub fn notify(&mut self, kind: ToastKind, text: impl Into<String>) {
        self.push_toast(kind, text.into(), None, None);
    }

    /// Aynı `key`'li görünen bildirimin yerine geçer (art arda aç/kapa üst üste binmesin).
    pub fn notify_keyed(&mut self, kind: ToastKind, key: &'static str, text: impl Into<String>) {
        self.push_toast(kind, text.into(), Some(key), None);
    }

    /// Düğmeli bildirim ("Geri al", "Aç").
    pub fn notify_action(&mut self, kind: ToastKind, text: impl Into<String>, label: &'static str, action: ToastAction) {
        self.push_toast(kind, text.into(), None, Some((label, action)));
    }

    fn push_toast(&mut self, kind: ToastKind, text: String, key: Option<&'static str>, action: Option<(&'static str, ToastAction)>) {
        if kind == ToastKind::Error {
            log::warn!("{text}");
        }
        let now = Instant::now();
        // Aynı anahtar ya da aynı metin görünüyorsa yenisi onun yerine geçer (yığın büyümez).
        if let Some(t) = self.toasts.iter_mut().rev().find(|t| t.alive() && ((key.is_some() && t.key == key) || t.text == text)) {
            t.kind = kind;
            t.text = text;
            t.action = action;
            t.bumped = Some(now);
            // Giriş animasyonu bittiyse baştan oynamasın: yalnız süre yenilenir.
            t.held = None;
            t.at = now.checked_sub(t.age().min(Duration::from_millis(300))).unwrap_or(now);
            return;
        }
        self.toast_seq += 1;
        self.toasts.push(Toast { id: self.toast_seq, kind, text, at: now, key, action, bumped: None, held: None });
        let alive: Vec<usize> = (0..self.toasts.len()).filter(|&i| self.toasts[i].alive()).collect();
        for &i in alive.iter().take(alive.len().saturating_sub(TOAST_MAX)) {
            self.toasts[i].dismiss();
        }
        self.toasts.retain(|t| t.age() < t.ttl() + TOAST_EXIT);
    }

    fn error(&mut self, text: impl Into<String>) {
        self.notify(ToastKind::Error, text);
    }

    /// Bir listenin kullanıcıya görünen adı.
    pub fn list_name(&self, id: &ListId) -> String {
        match id {
            ListId::LikedAll => t!("motor.liste_begenilen").into(),
            ListId::Liked(Source::Spotify) => t!("motor.liste_begeni_spotify").into(),
            ListId::Liked(Source::SoundCloud) => t!("motor.liste_begeni_sc").into(),
            ListId::Search => t!("motor.liste_arama", q = self.search.query),
            ListId::Find(q) => t!("motor.liste_arama", q = q),
            ListId::Show(uri) => self.show_pages.get(uri).map(|p| p.show.name.clone()).unwrap_or_else(|| "Podcast".into()),
            ListId::Episodes => t!("motor.liste_bolumler").into(),
            ListId::Playlist(_, pid) => self.playlist_info(pid).map(|p| p.name).unwrap_or_else(|| "Playlist".into()),
            ListId::Local(pid) => self.local_playlists.iter().find(|p| p.id == *pid).map(|p| p.name.clone()).unwrap_or_else(|| "Playlist".into()),
            ListId::Recent => t!("motor.liste_son_calinanlar").into(),
            ListId::Top => t!("motor.liste_en_cok_dinlenen").into(),
            ListId::Radio => self.context.as_ref().filter(|c| matches!(c.ctx, Context::Radio(..))).map(|c| c.name.clone()).unwrap_or_else(|| t!("oneri.radyo").into()),
            ListId::Station => self.station.as_ref().map(|(c, _)| c.name.clone()).unwrap_or_else(|| t!("oneri.radyo").into()),
            ListId::LocalFiles | ListId::Liked(Source::Local) => t!("yerel.baslik").into(),
            ListId::Chart(kind, genre) => chart_name(kind, genre),
            ListId::ArtistTracks(k) => t!("motor.liste_sanatci_parcalari", ad = self.artist_pages.get(k).map_or(t!("motor.sanatci"), |p| p.name.as_str())),
            ListId::ArtistReposts(k) => t!("motor.liste_sanatci_repostlari", ad = self.artist_pages.get(k).map_or(t!("motor.sanatci"), |p| p.name.as_str())),
            ListId::Mix(i) => self.mixes.get(*i).map_or_else(|| t!("oneri.gunluk_karisim").into(), |m| m.title.clone()),
        }
    }

    /// Playlist bilgisi: önce kütüphane, sonra görülenler.
    pub fn playlist_info(&self, id: &str) -> Option<PlaylistInfo> {
        self.playlists.iter().find(|p| p.id == id).cloned().or_else(|| self.known_playlists.get(id).cloned())
    }

    fn know(&mut self, pls: &[PlaylistInfo]) {
        for p in pls {
            self.known_playlists.entry(p.id.clone()).or_insert_with(|| p.clone());
        }
    }

    /// Bu bağlam şu an çalınıyor mu (oynat düğmesi duraklat olsun diye).
    pub fn is_playing_context(&self, ctx: &Context) -> bool {
        self.context.as_ref().is_some_and(|c| &c.ctx == ctx)
    }
}

/// SoundCloud listesinin adı: "Hip-hop & Rap · Yükselenler".
pub fn chart_name(kind: &str, genre: &str) -> String {
    let g = crate::soundcloud::genre_name(genre);
    format!("{g} · {}", if kind == "top" { t!("motor.liste_en_cok_calinan") } else { t!("motor.liste_yukselenler") })
}

#[derive(Debug)]
pub enum Cmd {
    LoadList(ListId),
    Search(String),
    /// Güncelleme denetle (`true`: kullanıcı istedi, sonuç bildirilir) ve bulunanı indirip kur.
    CheckUpdate(bool),
    InstallUpdate,
    /// Bellek bekçisi: sayfa önbelleklerini boşalt (çalanla ilgili olanlar kalır).
    /// Sayfa önbelleklerini boşalt; verilen anahtarların (açık sayfa) sayfaları kalır.
    TrimCaches(Vec<String>),
    /// Sanatçıyı gizle (bir daha çalınmaz, kuyrukta atlanır) ya da geri al: (anahtar, ad, gizle).
    HideArtist(String, String, bool),
    /// Takip edilen podcast'ler; podcast araması; podcast'i takip et / bırak.
    LoadPodcasts,
    SearchPodcasts(String),
    FollowShow(String, bool),
    /// Çalan parçanın sözlerini başka bir kaynaktan iste (şu ankinin sağlayıcısı atlanır).
    LyricsElsewhere(Track),
    /// Sözleri sese eşle (SoundCloud). `anchor`: kullanıcının dokunduğu (çalma konumu, söz
    /// zamanı) ms, yalnız hız aranır; yoksa tam otomatik. `force` kayıtlı sonucu yok sayar.
    AlignLyrics { id: String, anchor: Option<(u64, u64)>, force: bool },
    /// Zamansız sözlere satır zamanları ver (elle dokunarak ya da sesten); `approx`: sesten
    /// kestirildi. Kaydedilir, sözler her yüklendiğinde uygulanır.
    TimeLyrics { id: String, times: Vec<u64>, approx: bool },
    /// Zamansız sözleri çalan SoundCloud parçasının sesindeki vokal bölgelerine göre zamanla.
    AutoTimeLyrics(String),
    /// Elle/sesten verilen zamanları sil: sözler kaynağındaki gibi (zamansız) yeniden yüklenir.
    ClearLyricTiming(Track),
    /// Beğenileri servislerde yokla (pencere öne gelince): dışarıda beğenilen hemen gelsin.
    SyncLikes,
    /// Sesten söz eklentisi: kur (yardımcı program + hafif model ~190 MB; `full`: büyük model
    /// ~575 MB), inişi durdur, kaldır.
    DownloadWhisper { full: bool },
    CancelWhisper,
    RemoveWhisper,
    /// Parçayı dinle: sözleri sesten yaz, sese eşle, başka şarkınınkiyse değiştir.
    Listen(String),
    /// SoundCloud parçaları kendiliğinden dinlensin mi.
    SetListenAuto(bool),
    /// Parçanın sözlerini bütün kaynaklardan getir (söz menüsünde liste).
    LyricsOptions(Track),
    /// Listeden seçilen kaynağın sözlerini kullan (parça için hatırlanır).
    UseLyrics(String, Box<crate::model::Lyrics>),
    /// Sanatçının adına göre ek fotoğraflar (TheAudioDB, Deezer).
    LoadArtistPhotos(String),
    /// Yalnız parça araması (iki servis), `ListId::Find(sorgu)` listesine.
    FindTracks(String),
    NeedMeta(Vec<String>),
    /// Listeyi o parçadan çal; liste henüz yüklenmediyse yüklenince çalar.
    PlayFrom(ListId, usize),
    /// Liste dışı parçaları (albüm, sanatçı, kısayollar) bağlamıyla çal.
    PlayTracks { tracks: Vec<Track>, start: usize, ctx: PlayContext },
    TogglePlay,
    Next,
    Prev,
    Seek(u64),
    SetVolume(f32),
    SetMute(bool),
    /// Uyku zamanlayıcısı (None: kapat).
    SetSleep(Option<Sleep>),
    /// Servise yeniden bağlan (bağlantı koptuysa ya da ayar değiştiyse).
    Reconnect(Source),
    /// Yerel dinleme geçmişini sil.
    ClearHistory,
    /// Spotify kullanıcısının görünen adı (playlist sahibi).
    ResolveUser(String),
    /// Parçanın sözleri (Spotify) ve yorumları (SoundCloud).
    LoadLyrics(Track),
    LoadComments(String),
    /// Parçanın künyesi (Spotify).
    LoadCredits(String),
    /// Spotify akış kalitesi (0 = 96, 1 = 160, 2 = 320 kbps) ve ses dengeleme.
    SetQuality(u8),
    SetNormalize(bool),
    SetCrossfade(u32),
    SetAutoplay(bool),
    ToggleShuffle,
    /// Yerel kuyruğun karıştırmasını aç/kapat ("karıştırarak çal"): başka cihaz yansıtılırken de
    /// ardından gelen çalma karışık başlasın (karıştır düğmesi o cihaza gider).
    SetShuffle(bool),
    CycleRepeat,
    PlayNext(Track),
    Enqueue(Track),
    JumpQueue(QueueItem),
    QueueRemove(QueueItem),
    QueueMove { from: usize, to: usize },
    QueueClear,
    /// Temizlenen elle kuyruğu geri koy ("Geri al").
    RestoreQueue(Vec<Track>),
    CreateLocal { name: String, description: String, add: Vec<Track> },
    AddToLocal(i64, Vec<Track>),
    /// Düzenlenebilir Spotify playlist'ine ekle / çıkar (playlist adresi, …).
    AddToSpotify(String, Vec<Track>),
    RemoveFromSpotify(String, usize, String),
    /// Kendi Spotify listesinde parçayı taşı (görünür sıra; `MoveInLocal` anlamı).
    MoveInSpotify { uri: String, from: usize, to: usize, track: String },
    /// Yerel dosyanın metaverisini düzenle (kv `yerel_duzen:<yol>`; dosyaya yazılmaz, tarama silmez).
    /// `cover`: yeni seçilen görselin yolu (yoksa eski kalır).
    EditLocal { id: String, title: String, artist: String, album: String, cover: Option<String> },
    /// Elle yapıştırılan sözler (her kaynak; kv `soz_metin:<id>`; boş metin siler).
    SetLyricsText(Track, String),
    RemoveFromLocal(i64, usize),
    /// "Geri al": çıkarılan parçayı yerel playlist'teki eski yerine (eski eklenme tarihiyle) koy.
    InsertLocal { id: i64, index: usize, track: Track },
    /// "Geri al": Spotify playlist'inde parçayı servisteki ham konumuna koy.
    InsertSpotify { uri: String, raw_index: usize, track: String },
    /// Yerel playlist'te parçayı taşı (sürükle-bırak).
    MoveInLocal { id: i64, from: usize, to: usize },
    UpdateLocal { id: i64, name: String, description: String },
    DuplicateLocal(i64),
    DeleteLocal(i64),
    LoadFriends,
    /// Kapağı olmayan Spotify playlist'i için mozaik üret.
    NeedPlaylistArt(String),
    ToggleLike(Track),
    /// Parçadan radyo: benzer parçalarla yeni bağlam (öneri motoruyla).
    StartRadio(Track),
    /// İstasyonu çalmadan radyo sayfasında aç.
    OpenStation(Track),
    /// Yerel klasörleri yeniden tara (klasör eklenince/çıkarılınca).
    ScanLocal,
    /// Öneri: tohumlara benzeyen parçalar (sonuç `purpose`'a göre gider).
    Recommend { seeds: Vec<Track>, purpose: RecPurpose },
    /// Günlük karışımları hazırla (`true`: bugünkü olsa da yeniden).
    BuildMixes(bool),
    /// Kadranı kur (yerel; ağ gerektirmez).
    BuildStations,
    /// "Bunu önerme": parça radyo, karışım ve önerilerde bir daha çıkmaz.
    HideTrack(Track),
    SetPrivate(bool),
    /// Sanatçı sayfasını servisten çek (anahtar: "spotify:artist:…" ya da "sc-user:…").
    LoadArtist(String),
    /// Sanatçının bütün yayınları (diskografi sayfası).
    LoadDiscography(String),
    /// Spotify kütüphanesindeki albümler ve takip edilen sanatçılar.
    LoadLibrary,
    /// Profil sayfası; `range`: en çok dinlenenlerin zaman aralığı ("SHORT_TERM"…).
    LoadMe(String),
    /// Albüm sayfası. `key` "spotify:album:…" ya da kütüphane anahtarı; ikincisinde albüm
    /// `track` (albümdeki bir Spotify parçası) üzerinden bulunur.
    LoadAlbum { key: String, track: Option<String> },
    /// Başarısız sayfayı yeniden dene.
    RetryPage(String),
    /// Göz at: Spotify kategorileri + SoundCloud rafları.
    LoadBrowse,
    /// Spotify göz at kategorisinin sayfası ("spotify:page:…").
    LoadBrowsePage(String),
    /// Görseli olmayan sanatçıların portrelerini getir (Sanatçılar sayfası).
    NeedArtistImages(Vec<String>),
    /// Spotify sanatçısını takip et / bırak.
    FollowArtist(String, bool),
    /// Albümü Spotify kütüphanesine kaydet / çıkar (`key`: albüm sayfası anahtarı).
    SaveAlbum { key: String, uri: String, save: bool },
    /// "Yenilikler": takip edilen sanatçıların son yayınları (Spotify).
    LoadNewReleases,
    /// Giriş: Spotify'da tarayıcıda izin sayfası açılır; SoundCloud'da tarayıcıdan kopyalanan
    /// `oauth_token` doğrulanıp kaydedilir.
    Login(Source),
    SoundCloudLogin(String),
    /// SoundCloud oturumunu kullanıcının kendi tarayıcısından al (tek tık) ve bağlan.
    SoundCloudFromBrowser,
    /// Çıkış: kayıtlı giriş silinir, o servisin kütüphanesi bu cihazdan kalkar.
    Logout(Source),
    /// Spotify Connect: çalmayı bu cihaza aktar / başka cihazdakini buraya al.
    ConnectTransfer(String),
    ConnectPull,
    /// Connect cihazı olarak görün (kapatınca telefondaki listeden düşer).
    SetConnect(bool),
    /// Soundify'da başlatılan Spotify bağlamları Connect üzerinden çalsın (telefonda görünür).
    SetConnectPublish(bool),
    /// Kapanış: çalma kaydını ve kuyruğu yaz, bitince haber ver.
    Shutdown(std::sync::mpsc::Sender<()>),
}

// Kanal mesajı: büyük kollar (sanatçı sayfası) kısa ömürlü, kutulamaya değmez.
#[allow(clippy::large_enum_variant)]
enum Ev {
    Cmd(Cmd),
    SpotifyReady(anyhow::Result<Spotify>),
    SoundCloudReady(anyhow::Result<SoundCloud>),
    /// Hangi destenin oynatıcısından geldiği ile birlikte.
    Sp(usize, PlayerEvent),
    /// Spotify Connect: cihaz kaydı, Connect oynatıcısının olayları, hesabın cihaz durumu,
    /// telefondan değişen ses ve başarısız uzak komut.
    ConnectReady(std::result::Result<Box<crate::connect::Device>, String>),
    /// Connect oynatıcısının olayı; ilk alan cihazın kuşağı (kopan eski cihazın geç olayları atılır).
    ConnectPlayer(u64, PlayerEvent),
    /// Hesabın Connect durumu; kuşak `None` ise elle verilmiş (testler), her zaman işlenir.
    Cluster(Option<u64>, Box<crate::connect::Cluster>),
    ConnectVolume(u16),
    ConnectFailed(String),
    ArtistPhotos(String, Vec<String>),
    UpdateChecked(bool, std::result::Result<Option<crate::update::Release>, String>),
    UpdateProgress(f32),
    UpdateDownloaded(std::result::Result<std::path::PathBuf, String>),
    Podcasts(std::result::Result<Vec<crate::model::Show>, String>),
    PodcastSearch(String, Vec<crate::model::Show>),
    ShowPage(String, Box<crate::model::ShowPage>),
    /// Arka plan işinden kullanıcıya bildirim.
    Notice(ToastKind, String),
    /// Connect cihazının olay döngüsü ya da oturumu bitti (kuşak numarasıyla: kasıtlı kapanış
    /// sonrası gelen bildirim yeni cihazı düşürmesin).
    ConnectLost(u64, String),
    /// Uzak cihaza komut gitmedi: o cihaz artık yoksa yansıtma bırakılır.
    RemoteFailed(String, String),
    NewReleases(std::result::Result<Vec<crate::model::NewRelease>, String>),
    Playlists(Vec<PlaylistInfo>),
    List(ListId, anyhow::Result<Vec<Track>>),
    Meta(Vec<Track>),
    MetaBatch(Vec<String>, Vec<Track>),
    /// İlk ses parçası indi: akıştan çalmaya hazır kaynak (ya da hata).
    AudioStream { deck: usize, seq: u64, id: String, at: u64, src: Result<crate::scstream::Streamed, String> },
    /// İndirme sürerken atlandı: o andan çalan yeni akış.
    AudioSeek { deck: usize, seq: u64, id: String, at: u64, src: Result<crate::scstream::Streamed, String> },
    /// Akışla çalınan parçanın indirmesi bitti.
    AudioDone { deck: usize, seq: u64, id: String, result: anyhow::Result<()> },
    LocalScanned(Vec<(Track, crate::local::Quality, Option<String>)>),
    Prefetched(String, Vec<u8>),
    /// (parça kimliği, büyük kapak adresi)
    NowArt(String, Option<String>),
    Friends(Vec<Friend>),
    FriendsFailed,
    Waveform(String, Vec<f32>),
    Profile(String, Option<String>),
    PlaylistArt(String, String),
    ArtistImage(String, String),
    /// Öneri sonucu: istek sırası, amaç, parçalar ve yolda çekilen sanatçı sayfaları.
    Recommended(u64, RecPurpose, std::result::Result<Vec<Track>, String>, Vec<(String, ArtistPage)>),
    Mixes(std::result::Result<Vec<crate::model::Mix>, String>, Vec<(String, ArtistPage)>),
    LikeFailed(Track, bool, String),
    LikeSaved(Track, bool),
    ArtistPage(String, std::result::Result<ArtistPage, String>),
    Discography(String, std::result::Result<Vec<crate::model::AlbumCard>, String>),
    SavedAlbums(std::result::Result<Vec<AlbumCard>, String>),
    Me(std::result::Result<crate::model::MyProfile, String>),
    Lyrics(String, std::result::Result<Option<crate::model::Lyrics>, String>),
    LyricOptions(String, Vec<crate::model::Lyrics>),
    /// Sesten zamanlama bitti: satır zamanları (bulunamadıysa `None`).
    LyricsTimed(String, Option<Vec<u64>>),
    LyricAlign {
        id: String,
        fp: u64,
        anchor: Option<(u64, u64)>,
        fit: Option<crate::lyralign::Fit>,
        env: Option<Arc<crate::lyralign::Envelope>>,
    },
    /// Servisin en yeni beğenileri (yalnız kimlikler) ve bütün beğenilerin bunlar olup olmadığı.
    LikesHead(Source, Vec<String>, bool),
    WhisperProgress(f32),
    WhisperDownloaded(std::result::Result<(), String>),
    ListenProgress(String, i32),
    Listened { id: String, result: std::result::Result<crate::transcribe::Transcript, String> },
    /// SoundCloud parçalarının asıl sanatçısı bulundu (Spotify kataloğu).
    Retagged(Vec<Track>),
    UserName(String, String),
    Comments(String, std::result::Result<Vec<crate::model::Comment>, String>),
    Credits(String, std::result::Result<crate::model::Credits, String>),
    Top(String, std::result::Result<(Vec<ArtistRef>, Vec<Track>), String>),
    FollowedArtists(std::result::Result<Vec<ArtistRef>, String>),
    AlbumPage(String, std::result::Result<AlbumPage, String>),
    Search(u64, SearchResults, Vec<Track>),
    SearchLiked(u64, Vec<Track>),
    SearchLibrary(u64, Vec<Track>),
    SearchRerank,
    /// Eksik gelen sanatçı sayfasını yeniden iste.
    RetryArtist(String),
    /// Söz parçasıyla bulunan parçalar (Genius söz araması → kütüphane/Spotify).
    SearchLyrics(u64, Vec<Track>),
    Browse(std::result::Result<Vec<BrowseCategory>, String>, Vec<Shelf>),
    BrowsePage(String, std::result::Result<Vec<Shelf>, String>),
    Followed(String, bool, std::result::Result<(), String>),
    AlbumSaved(String, bool, std::result::Result<(), String>),
    /// Spotify playlist değişikliği bitti: (playlist, başarı mesajı ya da hata).
    SpotifyPlaylistEdited(String, std::result::Result<String, String>, Option<(&'static str, ToastAction)>),
    Tick,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    volume: f32,
    shuffle: bool,
    repeat: u8,
    crossfade: u32,
    muted: bool,
    autoplay: bool,
    private_session: bool,
    /// Spotify akış kalitesi: 0 = 96, 1 = 160, 2 = 320 kbps.
    quality: u8,
    /// Spotify'ın ses dengelemesi (parçalar arası ses farkı).
    normalize: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { volume: 0.7, shuffle: false, repeat: 0, crossfade: 0, muted: false, autoplay: true, private_session: false, quality: 2, normalize: true }
    }
}

/// Kalıcı kuyruk: kapatıp açınca kaldığın yerden.
#[derive(Serialize, Deserialize)]
struct SavedQueue {
    queue: QueueSnapshot,
    context: Option<PlayContext>,
    position_ms: u64,
}

/// İki listeyi sırayla harmanlar: a0, b0, a1, b1, …
fn interleave<T>(a: Vec<T>, b: Vec<T>) -> Vec<T> {
    let mut out = Vec::with_capacity(a.len() + b.len());
    let (mut a, mut b) = (a.into_iter(), b.into_iter());
    loop {
        match (a.next(), b.next()) {
            (None, None) => break,
            (x, y) => out.extend(x.into_iter().chain(y)),
        }
    }
    out
}

/// İki servisin beğenileri tek listede, eklenme zamanına göre en yeni önce (tarihsizler sonda).
fn merge_liked(lists: Vec<&[Track]>) -> Vec<Track> {
    let mut all: Vec<Track> = lists.into_iter().flat_map(|l| l.iter().cloned()).collect();
    all.sort_by_key(|t| std::cmp::Reverse(t.added_at.unwrap_or(i64::MIN)));
    all
}

/// İki deste: biri çalarken öbürüne sıradaki yüklenir; geçişte biri kısılır, öbürü açılır.
const DECKS: usize = 2;
/// Elle geçişte eski parçanın kısılma süresi: kesme "tık"ı duyulmasın diye.
const MANUAL_FADE_OUT_MS: u64 = 150;

#[derive(Default)]
struct Deck {
    track: Option<Track>,
    /// SoundCloud parçası çalıyorsa onun rodio sesi ve indirilmiş verisi (atlamada çözücü
    /// bu veriden yeniden kurulur).
    sc: Option<Sink>,
    sc_data: Option<Arc<Vec<u8>>>,
    /// İndirme sürerken akıştan çalınıyor: inen veri ve indirme bitince uygulanacak atlama.
    sc_dl: Option<Arc<crate::scstream::Download>>,
    /// İndirmesi bitmiş parçanın HLS parçaları: atlama o anın parçasından yeniden kurulur
    /// (bütün veride çözücünün kendi atlaması parçalı MP4'te bazen baştan çalıyordu).
    sc_parts: Option<Arc<crate::scstream::Download>>,
    sc_seek: Option<u64>,
    /// Çalan SoundCloud/yerel sesin başladığı an (ms): rodio konumu kaynağın eklendiği andan
    /// sayar, atlamadan sonra gerçek konum = bu + `get_pos`.
    sc_base: u64,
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

/// Çalma bekçisinin durumu: son görülen sayaçlar ve değiştikleri an.
#[derive(Default)]
struct Flow {
    /// Musluğun kare sayacı ve son arttığı an.
    tap: u64,
    tap_at: Option<Instant>,
    /// Çıkışın yeniden açılması istendi (sayaç yeniden artınca iner).
    output_asked: bool,
    /// İzlenen çalma (`Deck::seq`), onun ilerleme ölçüsü ve son ilerlediği an.
    seq: u64,
    progress: u64,
    progress_at: Option<Instant>,
    /// Bu çalmada yapılan kurtarma denemesi.
    retries: u32,
}

/// İndirilmiş SoundCloud verisi (paylaşımlı): çözücü her atlamada bundan yeniden kurulur.
struct ScBytes(Arc<Vec<u8>>);

impl AsRef<[u8]> for ScBytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// SoundCloud verisinden `start_ms`'den başlayan ses: önce çözücünün kendi atlaması, olmazsa
/// baştan çözüp atlayarak (her zaman doğru, biraz daha yavaş).
fn sc_sink(mixer: &Mixer, data: &Arc<Vec<u8>>, start_ms: u64) -> std::result::Result<Sink, rodio::decoder::DecoderError> {
    let build = || rodio::Decoder::builder().with_data(Cursor::new(ScBytes(data.clone()))).with_byte_len(data.len() as u64).with_hint("mp4").with_seekable(true).build();
    let sink = Sink::connect_new(mixer);
    let mut src = build()?;
    if start_ms == 0 {
        sink.append(src);
        return Ok(sink);
    }
    let at = Duration::from_millis(start_ms);
    use rodio::Source;
    if src.try_seek(at).is_ok() {
        sink.append(src);
    } else {
        sink.append(build()?.skip_duration(at));
    }
    Ok(sink)
}

impl Deck {
    fn source(&self) -> Option<Source> {
        self.track.as_ref().map(|t| t.source)
    }

    /// Bütün SoundCloud verisi: tek parça tampon varsa o; yoksa saklanan HLS parçalarından o anda
    /// birleştirilir. Kalıcı ikinci kopya tutulmaz (0.2.11'de ikisi birden parça boyunca bellekte
    /// kalıyordu); isteyen iş bitince kopya bırakılır.
    fn sc_whole(&self) -> Option<Arc<Vec<u8>>> {
        self.sc_data.clone().or_else(|| self.sc_parts.as_ref().map(|p| Arc::new(p.snapshot())))
    }
}

/// Yerel parça için seçilen kapak görseli: kare kırpılıp 640 px'e küçültülerek ayar klasörüne
/// yazılır (dosyanın kendisine dokunulmaz); dönen değer yeni kapağın yolu.
fn local_cover(src: &str, track_id: &str) -> anyhow::Result<String> {
    use std::hash::{Hash, Hasher};
    let img = image::open(src)?;
    let s = img.width().min(img.height());
    let sq = img.crop_imm((img.width() - s) / 2, (img.height() - s) / 2, s, s).resize_exact(640, 640, image::imageops::FilterType::Lanczos3);
    let dir = crate::config_dir().join("kapaklar");
    std::fs::create_dir_all(&dir)?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    track_id.hash(&mut h);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let out = dir.join(format!("yerel-{:016x}-{stamp}.jpg", h.finish()));
    let mut f = std::io::BufWriter::new(std::fs::File::create(&out)?);
    sq.to_rgb8().write_to(&mut f, image::ImageFormat::Jpeg)?;
    Ok(out.to_string_lossy().into_owned())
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

#[derive(Clone)]
pub struct Handle {
    pub state: Arc<Mutex<State>>,
    pub db: Arc<Db>,
    tx: UnboundedSender<Ev>,
}

impl Handle {
    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(Ev::Cmd(cmd));
    }

    /// Arayüzün kendi bildirimleri ("Bağlantı kopyalandı" gibi).
    pub fn notify(&self, kind: ToastKind, text: impl Into<String>) {
        self.state.lock().unwrap().notify(kind, text);
    }

    /// Hesabın Connect durumunu elle ver (arayüz testleri: telefonsuz "başka cihazda çalıyor").
    #[doc(hidden)]
    pub fn inject_cluster(&self, c: crate::connect::Cluster) {
        let _ = self.tx.send(Ev::Cluster(None, Box::new(c)));
    }

    /// Aynı anahtarlı bildirim varsa onun yerine geçer (art arda aygıt değişimi gibi).
    pub fn notify_keyed(&self, kind: ToastKind, key: &'static str, text: impl Into<String>) {
        self.state.lock().unwrap().notify_keyed(kind, key, text);
    }

    /// Kapanırken: çalma kaydını ve kuyruğu yazdır, en fazla `wait` bekle.
    pub fn shutdown(&self, wait: Duration) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.send(Cmd::Shutdown(tx));
        let _ = rx.recv_timeout(wait);
    }
}

/// Motorun başlangıç seçenekleri.
#[derive(Clone)]
pub struct Options {
    /// Kapalıysa servislere bağlanılmaz (arayüz testleri, çevrimdışı deneme).
    pub online: bool,
    /// Verilirse ayar dizinindeki yerine bu veritabanı (arayüz testleri gerçek ayarlara
    /// dokunmasın, önceden doldurulmuş veriyle başlasın).
    pub db: Option<Arc<Db>>,
    /// Ses çıkışının "çalıyor" işareti (bkz. `audio::Output::active`); motor yazar.
    pub audio_active: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// Aygıtın musluktan çektiği kare sayacı (bkz. `audio::Output::pulled`); motor okur.
    pub audio_pulled: Option<Arc<std::sync::atomic::AtomicU64>>,
}

impl Default for Options {
    fn default() -> Self {
        Self { online: true, db: None, audio_active: None, audio_pulled: None }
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
    /// Spotify parça meta verisi önbelleği. Paylaşımlı: arka plan görevlerine kopyalanmadan
    /// verilir; değişirken yalnız o an başka görev tutuyorsa kopyalanır.
    meta: Arc<HashMap<String, Track>>,
    meta_inflight: HashSet<String>,
    db: Arc<Db>,
    art_inflight: HashSet<String>,
    artist_img_inflight: HashSet<String>,
    /// Arka planda meta verisi ısıtılacak Spotify URI'leri (Top Artists için).
    warm: Vec<String>,
    last_friends: Instant,
    volume: f32,
    /// Ayarlar her karede diske yazılmasın: son değişiklikten kısa süre sonra yazılır.
    settings_dirty: Option<Instant>,
    /// Kuyruk değişti: kısa süre sonra diske yazılır (çalarken ayrıca birkaç saniyede bir).
    queue_dirty: Option<Instant>,
    queue_saved_at: Instant,
    /// Yüklenmemiş listeden çalma isteği: liste gelince çalar.
    pending_play: Option<(ListId, usize)>,
    /// Kayıtlı kuyruktan açılışta: oynat'a basınca bu konumdan devam.
    resume_ms: Option<u64>,
    /// Arama isteklerinin sırası: geç gelen eski sonuç yenisini ezmesin.
    search_seq: u64,
    search_task: Option<tokio::task::AbortHandle>,
    search_saved: Vec<Track>,
    search_catalog: Vec<Track>,
    search_rerank_pending: bool,
    search_lyrics: Vec<Track>,
    artist_retry: HashSet<String>,
    align_deferred: bool,
    pl_search_cache: Arc<std::sync::Mutex<HashMap<String, (Instant, Vec<String>)>>>,
    lyric_search_task: Option<tokio::task::AbortHandle>,
    /// Art arda çalınamayan parça sayısı: "tümünü tekrarla"da sonsuz atlamayı keser.
    fail_streak: u32,
    /// Yükleme başladığında; uzun sürerse parça atlanır.
    buffering_since: Option<Instant>,
    /// Uyku zamanlayıcısı dolarken 1'den 0'a inen ses çarpanı.
    sleep_gain: f32,
    /// Boş belleğin sisteme en son geri verildiği an.
    relieved_at: Instant,
    /// Başarısız sayfa istekleri: kısa sürede tekrar denenmez.
    page_failed_at: HashMap<String, Instant>,
    /// Servis bağlanırken basılan oynat: bağlanınca bu konumdan başlar.
    awaiting_service: Option<u64>,
    /// Servis bağlanırken gelen sayfa istekleri (sanatçı, albüm, göz at): bağlanınca yeniden.
    deferred: Vec<Cmd>,
    /// Servis dışı istekler (LRCLIB sözleri) için paylaşımlı HTTP istemcisi.
    http: reqwest::Client,
    /// Motorun sık uyanması gerekiyor mu (çalıyor, geçiş, yükleme, ısıtma): değilse tik seyrekleşir.
    tick_busy: Arc<std::sync::atomic::AtomicBool>,
    /// Ses çıkışının "çalıyor" işareti ve boşa düştüğü an.
    audio_active: Option<Arc<std::sync::atomic::AtomicBool>>,
    audio_idle_since: Option<Instant>,
    audio_pulled: Option<Arc<std::sync::atomic::AtomicU64>>,
    /// Çalma bekçisi: "çalıyor görünüyor ama ses akmıyor" takılmasını yakalar (bkz. `flow_watch`).
    flow: Flow,
    /// Dinleme profili (öneriler için; iki dakikada bir tazelenir) ve öneri istek sırası.
    profile: Option<(Instant, Arc<crate::recommend::Profile>)>,
    rec_seq: u64,
    /// Son istenen parçaların sözleri (en fazla 12).
    lyrics_cache: std::collections::VecDeque<(String, std::result::Result<Option<crate::model::Lyrics>, String>)>,
    /// Soundify'ın Spotify Connect cihazı (bkz. `remote`).
    connect: Option<Arc<crate::connect::Device>>,
    connect_starting: bool,
    /// Connect'te çalan parçanın dinleme kaydı: (çalma kimliği, dinlenen, devam ettiği an).
    remote_play: Option<(i64, Duration, Option<Instant>)>,
    /// Connect'e yüklenen yerel çalma yüklenince bu cihaza aktarılacak.
    pending_transfer: Option<String>,
    /// Connect oynatıcısına son verilen parça dizisi (URI): parça bitince sıradaki bunun içindeyse
    /// Connect kendi sürer.
    connect_run: Vec<String>,
    /// Connect oynatıcısının son bildirdiği parça ("burada" kipine geçilince gösterilir) ve
    /// yerele en son dönüldüğü an.
    connect_track: Option<Track>,
    left_here_at: Option<Instant>,
    /// Connect oynatıcısına giden son denetim ve gönderildiği an; olay sayacı o andaki değer.
    /// Spotify durum güncellemelerini kısıtladığında (429) ya da bağlam yüklenemediğinde spirc
    /// komutu sessizce yutulabiliyor: yanıt gelmezse komut doğrudan yerel oynatıcıya uygulanır.
    spirc_wait: Option<(remote::SpircWait, Instant, u64)>,
    connect_events: u64,
    /// Connect oynatıcısının "çalmaya başladı" olay sayısı (yükleme bekçisi yalnız buna bakar).
    connect_started: u64,
    /// Uzak cihaza son komut: iyimser durumu gecikmeli eski cluster iletisi ezmesin.
    remote_cmd_at: Option<Instant>,
    /// Ses en son buradan (çubuk, kısayol) değiştirildiğinde: Connect'in geri yankısı (eski
    /// değerler) bir süre yok sayılır, yoksa sürüklerken çubuk geri sıçrar.
    local_volume_at: Option<Instant>,
    /// Connect cihazı kuşağı, yeniden kurma zamanı ve art arda deneme sayısı.
    connect_gen: u64,
    connect_retry: Option<(Instant, u32)>,
    /// Son cluster iletisi: "burada" çalma durunca etkin cihaz yeniden değerlendirilir.
    last_cluster: Option<crate::connect::Cluster>,
    /// Oturum sağlığı en son ne zaman denetlendi.
    health_at: Instant,
    /// "Başka kaynak dene" ile atlanan söz sağlayıcıları (parça kimliğiyle).
    lyrics_skip: (String, Vec<String>),
    /// Söz eşleme: son parçanın vokal eğrisi (başka kaynaktan sözler ya da dokunuşlu eşleme sesi
    /// yeniden çözmeden yapılsın) ve sürmekte olan istek (parça, sözlerin parmak izi, dokunuş).
    lyr_env: Option<(String, Arc<crate::lyralign::Envelope>)>,
    /// Son atlama (hedef, an, yinelendi mi): birkaç saniye içinde parça başa dönmüşse atlama
    /// bir kez doğrudan yoldan yinelenir (Windows'ta atlayınca parça baştan çalıyordu).
    seek_check: Option<(u64, Instant, bool)>,
    lyr_aligning: Option<AlignRequest>,
    /// Sesten söz: dinlenen parça (aynı anda bir tane) ve iptal bayrağı, sıradaki istek, model
    /// inişinin iptal bayrağı.
    listening: Option<(String, Arc<std::sync::atomic::AtomicBool>)>,
    listen_next: Option<String>,
    whisper_dl: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// Beğenilerin dışarıdaki değişiklikleri en son ne zaman yoklandı; kaynağa göre son tam
    /// yenileme ya da kendi beğeni yazımı (servis o an henüz güncellenmemiş olabilir: yoklama
    /// iyimser değişikliği geri almasın).
    likes_checked_at: Instant,
    likes_quiet: HashMap<Source, Instant>,
    /// Geçici bağlantı hatasından sonra yeniden deneme: (ne zaman, kaçıncı deneme).
    conn_retry: HashMap<Source, (Instant, u32)>,
    /// Son güncelleme denetimi ve motorun başladığı an (ilk denetim biraz sonra).
    update_checked_at: Option<Instant>,
    /// Önceki çalışmadaki güncelleme kurulumunun sonucu bildirildi mi.
    update_outcome_seen: bool,
    started_at: Instant,
    /// Ağa çıkılır mı (arayüz testlerinde hayır).
    online: bool,
}

/// Motoru tokio çalışma zamanında başlatır. `mixer` ana thread'de açılan ses akışından gelir.
pub fn start(rt: &tokio::runtime::Runtime, mixer: Mixer, repaint: Box<dyn Fn() + Send>) -> Handle {
    start_with(rt, mixer, repaint, Options::default())
}

pub fn start_with(rt: &tokio::runtime::Runtime, mixer: Mixer, repaint: Box<dyn Fn() + Send>, opts: Options) -> Handle {
    let db = opts.db.clone().unwrap_or_else(open_db);
    let settings: Settings = db.get("settings").ok().flatten().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let meta = db.tracks_of(Source::Spotify).unwrap_or_default();
    // Albüm ya da sanatçı kimlikleri eksik önbellek kayıtları: eldeki haliyle gösterilir (liste
    // boş satırlarla açılmasın), arka planda yenilenir.
    let stale: Vec<String> = meta.values().filter(|t| t.artist_id.is_empty()).map(|t| t.id.clone()).collect();
    // SoundCloud başlıklarındaki sanatçıları tanımak için bilinen adlar (önbellekteki Spotify
    // parçalarının sanatçıları). SoundCloud listeleri gelmeden hazır olsun diye burada.
    learn_artists(meta.values());
    reattribute_soundcloud(&db);

    let mut st = State {
        volume: settings.volume,
        muted: settings.muted,
        autoplay: settings.autoplay,
        private_session: settings.private_session,
        crossfade_secs: settings.crossfade,
        quality: settings.quality,
        normalize: settings.normalize,
        ..Default::default()
    };
    st.queue.shuffle = settings.shuffle;
    st.queue.repeat = match settings.repeat {
        1 => Repeat::All,
        2 => Repeat::One,
        _ => Repeat::Off,
    };
    if !opts.online {
        st.spotify = Conn::Failed(t!("motor.cevrimdisi").into());
        st.soundcloud = Conn::Failed(t!("motor.cevrimdisi").into());
    }
    st.local_playlists = db.playlists().unwrap_or_default();
    st.hidden = db.get("gizli_oneriler").ok().flatten().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
    st.hidden_artists = db.get("gizli_sanatcilar").ok().flatten().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
    st.listen = crate::transcribe::Listen {
        model: if crate::transcribe::addon_ready() { crate::transcribe::ModelState::Ready } else { crate::transcribe::ModelState::Missing },
        light: crate::transcribe::has(&crate::transcribe::LIGHT),
        full: crate::transcribe::has(&crate::transcribe::MODEL),
        job: None,
        // İsteğe bağlı: kendiliğinden dinleme kullanıcı açarsa (her parçada ~1 dk, ~1 GB).
        auto: db.get("sesten_soz").ok().flatten().as_deref() == Some("1"),
    };
    // Sesten sözsüz sürüm: önceki sürümlerde kurulan eklenti (yardımcı program ve yüzlerce MB'lık
    // model) diskte kalmasın. Testlerde (çevrimdışı) dokunulmaz.
    if !crate::transcribe::available() && opts.online && !cfg!(target_os = "ios") && crate::transcribe::leftover() {
        log::info!("sesten söz bu sürümde yok: eski eklenti dosyaları siliniyor");
        std::thread::spawn(crate::transcribe::remove);
    }
    // Bugünün karışımları hazırsa hemen göster (ana sayfa beklemesin).
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    if let Some((day, mixes)) = db.get("karisimlar").ok().flatten().and_then(|j| serde_json::from_str::<(String, Vec<crate::model::Mix>)>(&j).ok())
        && day == today
    {
        set_mixes(&mut st, mixes);
    }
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
        settings_dirty: None,
        queue_dirty: None,
        queue_saved_at: Instant::now(),
        pending_play: None,
        resume_ms: None,
        search_seq: 0,
        search_task: None,
        search_saved: Vec::new(),
        search_catalog: Vec::new(),
        search_rerank_pending: false,
        search_lyrics: Vec::new(),
        artist_retry: HashSet::new(),
        align_deferred: false,
        pl_search_cache: Default::default(),
        lyric_search_task: None,
        fail_streak: 0,
        buffering_since: None,
        sleep_gain: 1.0,
        relieved_at: Instant::now(),
        page_failed_at: HashMap::new(),
        awaiting_service: None,
        deferred: Vec::new(),
        http: reqwest::Client::builder().user_agent(concat!("Soundify/", env!("CARGO_PKG_VERSION"), " (https://github.com/sar0o/soundify)")).timeout(Duration::from_secs(15)).build().unwrap_or_default(),
        lyrics_cache: std::collections::VecDeque::new(),
        connect: None,
        connect_starting: false,
        remote_play: None,
        pending_transfer: None,
        connect_run: Vec::new(),
        connect_track: None,
        left_here_at: None,
        spirc_wait: None,
        connect_events: 0,
        connect_started: 0,
        connect_gen: 0,
        connect_retry: None,
        last_cluster: None,
        health_at: Instant::now(),
        lyrics_skip: (String::new(), Vec::new()),
        lyr_env: None,
        seek_check: None,
        lyr_aligning: None,
        listening: None,
        listen_next: None,
        whisper_dl: None,
        likes_checked_at: Instant::now(),
        likes_quiet: HashMap::new(),
        conn_retry: HashMap::new(),
        update_checked_at: None,
        update_outcome_seen: false,
        started_at: Instant::now(),
        online: opts.online,
        remote_cmd_at: None,
        local_volume_at: None,
        profile: None,
        rec_seq: 0,
        audio_active: opts.audio_active.clone(),
        audio_pulled: opts.audio_pulled.clone(),
        flow: Flow::default(),
        tick_busy: Arc::new(std::sync::atomic::AtomicBool::new(true)),
        audio_idle_since: None,
        meta: Arc::new(meta),
        meta_inflight: HashSet::new(),
        db: db.clone(),
        art_inflight: HashSet::new(),
        artist_img_inflight: HashSet::new(),
        warm: stale,
        last_friends: Instant::now(),
        volume,
    };

    if opts.online {
        let _guard = rt.enter();
        // Giriş yapılmamışsa bağlanma (Spotify'da tarayıcı habersiz açılmasın): kurulum ekranı sorar.
        if crate::spotify::has_login() {
            engine.connect(Source::Spotify);
        } else {
            engine.st().spotify = Conn::LoggedOut;
        }
        if crate::soundcloud::has_token() {
            engine.connect(Source::SoundCloud);
        } else {
            engine.st().soundcloud = Conn::LoggedOut;
        }
        engine.scan_local();
    }
    {
        let tx = tx.clone();
        let busy = engine.tick_busy.clone();
        rt.spawn(async move {
            // Çalarken 50 ms (geçişler akıcı); boştayken 400 ms (uyanma az, CPU ~0). Komutlar
            // ve servis olayları zaten kendi kanalından anında gelir.
            loop {
                let ms = if busy.load(std::sync::atomic::Ordering::Relaxed) { 50 } else { 400 };
                tokio::time::sleep(Duration::from_millis(ms)).await;
                if tx.send(Ev::Tick).is_err() {
                    break;
                }
            }
        });
    }
    // Son oturumun kütüphanesi: ağ gelene dek beğeniler ve playlist'ler hemen görünsün.
    // Son bilinen profil (Spotify adı ve fotoğrafı): selamlama açılışta önce başka bir adla
    // (SoundCloud kullanıcı adı) gelip sonra değişmesin.
    if crate::spotify::has_login()
        && let Ok(Some(v)) = engine.db.get("profil")
        && let Some((name, img)) = v.split_once('\t')
        && !name.is_empty()
    {
        engine.st().profile = Some((name.to_string(), (!img.is_empty()).then(|| img.to_string())));
    }
    if engine.restore_snapshot() {
        engine.rebuild_liked();
        engine.compute_top_artists();
    }
    engine.restore_queue();
    engine.refresh_recent_contexts();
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
                self.conn_retry.remove(&Source::Spotify);
                let user = sp.session.username();
                self.spotify = Some(Arc::new(sp));
                {
                    let mut st = self.st();
                    st.spotify = Conn::Ready;
                    st.spotify_user = Some(user);
                }
                self.command(Cmd::LoadFriends);
                self.command(Cmd::LoadLibrary);
                self.load_profile();
                self.load_playlists(Source::Spotify);
                self.command(Cmd::LoadList(ListId::Liked(Source::Spotify)));
                self.retry_pending_lists(Source::Spotify);
                self.resume_awaiting(Source::Spotify);
                self.start_connect();
            }
            // Kayıtlı giriş geçersiz: tarayıcı kendiliğinden açılmaz, kullanıcıya sorulur.
            Ev::SpotifyReady(Err(e)) if e.downcast_ref::<crate::spotify::NeedsLogin>().is_some() => {
                let mut st = self.st();
                st.spotify = Conn::LoggedOut;
                st.notify(ToastKind::Info, t!("spotify.giris_gerekli"));
                drop(st);
                self.fail_awaiting(Source::Spotify);
            }
            Ev::SpotifyReady(Err(e)) => {
                log::warn!("Spotify bağlanamadı: {e:#}");
                self.st().spotify = Conn::Failed(format!("{e:#}"));
                self.fail_awaiting(Source::Spotify);
                self.schedule_reconnect(Source::Spotify);
            }
            Ev::SoundCloudReady(Ok(sc)) => {
                self.conn_retry.remove(&Source::SoundCloud);
                {
                    let mut st = self.st();
                    let avatar = sc.avatar.clone().filter(|u| real_photo(u));
                    match &mut st.profile {
                        None if !sc.username.is_empty() => st.profile = Some((sc.username.clone(), avatar)),
                        // Spotify'ın fotoğrafı yoksa SoundCloud'unki.
                        Some((_, img @ None)) => *img = avatar,
                        _ => {}
                    }
                    st.sc_user = Some((sc.username.clone(), sc.avatar.clone()));
                }
                self.soundcloud = Some(Arc::new(sc));
                self.st().soundcloud = Conn::Ready;
                self.load_playlists(Source::SoundCloud);
                self.command(Cmd::LoadList(ListId::Liked(Source::SoundCloud)));
                self.retry_pending_lists(Source::SoundCloud);
                self.resume_awaiting(Source::SoundCloud);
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
            // Token gerçekten reddedildi: oturum kapanmış, giriş sorulur.
            Ev::SoundCloudReady(Err(e)) if e.downcast_ref::<crate::soundcloud::TokenRejected>().is_some() => {
                let mut st = self.st();
                st.soundcloud = Conn::LoggedOut;
                st.notify(ToastKind::Info, t!("soundcloud.token_reddedildi"));
                drop(st);
                self.fail_awaiting(Source::SoundCloud);
            }
            Ev::SoundCloudReady(Err(e)) => {
                log::warn!("SoundCloud bağlanamadı: {e:#}");
                self.st().soundcloud = Conn::Failed(format!("{e:#}"));
                self.fail_awaiting(Source::SoundCloud);
                self.schedule_reconnect(Source::SoundCloud);
            }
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
                dedupe_playlists(&mut st.playlists);
                st.playlists.sort_by_key(|p| p.source == Source::SoundCloud);
                if let Ok(json) = serde_json::to_string(&st.playlists) {
                    drop(st);
                    let _ = self.db.set("liste:playlistler", &json);
                }
            }
            Ev::Friends(f) => {
                let mut st = self.st();
                st.friends = f;
                st.friends_loading = false;
            }
            Ev::FriendsFailed => self.st().friends_loading = false,
            Ev::Waveform(id, w) => {
                let mut st = self.st();
                if st.queue.current().is_some_and(|t| t.id == id) {
                    st.waveform = Some((id, w));
                }
            }
            Ev::Profile(name, img) => {
                let me = self.spotify.as_ref().map(|sp| sp.session.username());
                let mut st = self.st();
                if let Some(me) = me {
                    st.user_names.insert(me, name.clone());
                }
                let sc = st.sc_user.as_ref().and_then(|u| u.1.clone());
                let img = img.filter(|u| real_photo(u)).or(sc.filter(|u| real_photo(u)));
                // Sonraki açılışta selamlama ilk karede doğru adla gelsin (ağ beklemeden).
                let _ = self.db.set("profil", &format!("{name}\t{}", img.clone().unwrap_or_default()));
                st.profile = Some((name, img));
            }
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
            Ev::Recommended(seq, purpose, r, pages) => {
                {
                    let mut st = self.st();
                    for (k, p) in pages {
                        st.artist_pages.entry(k).or_insert(p);
                    }
                }
                match purpose {
                    RecPurpose::Radio { ctx, seed, play: false } => {
                        let mut st = self.st();
                        // Bu arada başka istasyon açıldıysa eski sonuç yazılmaz.
                        if st.station.as_ref().is_none_or(|(c, _)| c.ctx != ctx.ctx) {
                            return;
                        }
                        let l = st.lists.entry(ListId::Station).or_default();
                        l.loading = false;
                        match r {
                            Ok(mut tracks) => {
                                if let Some(s) = seed {
                                    tracks.insert(0, *s);
                                }
                                l.tracks = Arc::new(tracks);
                            }
                            Err(e) => st.error(t!("oneri.radyo_baslatilamadi", e = e)),
                        }
                    }
                    RecPurpose::Radio { ctx, seed, .. } => {
                        if seq != self.rec_seq {
                            return;
                        }
                        match r {
                            Ok(mut tracks) => {
                                let announce = seed.is_some();
                                if let Some(s) = seed {
                                    tracks.insert(0, *s);
                                }
                                {
                                    let mut st = self.st();
                                    st.lists.entry(ListId::Radio).or_default().tracks = Arc::new(tracks.clone());
                                    st.queue.set(tracks, 0);
                                    if announce {
                                        st.notify_keyed(ToastKind::Success, "radyo", t!("oneri.caliyor", ad = ctx.name));
                                    }
                                    st.context = Some(*ctx);
                                }
                                self.play_current(0);
                            }
                            Err(e) => self.st().error(t!("oneri.radyo_baslatilamadi", e = e)),
                        }
                    }
                    RecPurpose::Suggest(id) => {
                        let mut st = self.st();
                        st.suggesting.remove(&id);
                        st.suggestions.insert(id, r.unwrap_or_default());
                    }
                }
            }
            Ev::Mixes(r, pages) => {
                let mut st = self.st();
                st.mixes_loading = false;
                for (k, p) in pages {
                    st.artist_pages.entry(k).or_insert(p);
                }
                match r {
                    Ok(mixes) => {
                        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
                        if let Ok(j) = serde_json::to_string(&(today, &mixes)) {
                            let _ = self.db.set("karisimlar", &j);
                        }
                        set_mixes(&mut st, mixes);
                    }
                    Err(e) => log::warn!("günlük karışımlar: {e}"),
                }
            }
            Ev::LikeFailed(t, was, err) => {
                self.set_like_state(&t, was);
                self.st().error(t!("motor.begeni_kaydedilemedi", e = err));
            }
            Ev::LikeSaved(t, liked) => {
                let id = ListId::Liked(t.source);
                let tracks = self.st().lists.get(&id).map(|l| l.tracks.clone()).unwrap_or_default();
                self.save_snapshot_list(&id, &tracks);
                // Çıkarınca "Geri al"; art arda beğenince tek bildirim güncellenir.
                if liked {
                    self.st().notify_keyed(ToastKind::Success, "begeni", t!("motor.begenilere_eklendi"));
                } else {
                    let name = if t.title.is_empty() { t!("motor.parca").to_string() } else { format!("“{}”", t.title) };
                    self.st().notify_action(ToastKind::Info, t!("motor.begenilerden_cikarildi", ad = name), t!("motor.geri_al"), ToastAction::Like(t));
                }
            }
            Ev::List(id, res) => {
                // SoundCloud sanatçıları: hayran hesabının sanatçısı, Spotify kataloğunda bulunanlar.
                let res = res.map(|mut v| {
                    self.fix_sc_artists(&mut v);
                    v
                });
                let liked_list = matches!(id, ListId::Liked(_));
                // SoundCloud parçaları tam meta veriyle geliyor: karışık listeler için önbelleğe yaz.
                if let Ok(tracks) = &res {
                    // Podcast bölümleri de: Spotify meta sorgusu bölüm çözmüyor, kuyruktan geri
                    // yüklenince adları buradan gelir.
                    let sc: Vec<Track> = tracks.iter().filter(|t| t.source == Source::SoundCloud || t.id.starts_with("spotify:episode:")).cloned().collect();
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
                        Ok(tracks) => {
                            list.tracks = Arc::new(tracks);
                            list.error = None;
                        }
                        Err(e) => list.error = Some(format!("{e:#}")),
                    }
                }
                if liked_list {
                    self.rebuild_liked();
                    if id == ListId::Liked(Source::Spotify) {
                        // Bütün beğenileri 60'lık partilerle tamamla; arama ve sanatçı
                        // sayfası listenin ilk 400 satırına bağlı kalmasın.
                        let st = self.st();
                        let missing: Vec<String> = st.lists[&id]
                            .tracks
                            .iter()
                            .filter(|t| !t.is_loaded() || t.artist_id.is_empty() || (t.artists.is_empty() && t.artist.contains(", ")))
                            .map(|t| t.id.clone())
                            .collect();
                        drop(st);
                        // Önce listenin başındakiler, sonra bekleyen eski önbellek yenilemeleri.
                        let mut seen: HashSet<String> = missing.iter().cloned().collect();
                        let rest: Vec<String> = std::mem::take(&mut self.warm).into_iter().filter(|u| seen.insert(u.clone())).collect();
                        self.warm = missing.into_iter().chain(rest).collect();
                    }
                    self.compute_top_artists();
                    self.schedule_search_rerank();
                }
                // Yüklenmesi beklenen listeden çalma isteği vardı.
                let waiting = self.pending_play.as_ref().is_some_and(|(p, _)| *p == id || (*p == ListId::LikedAll && liked_list));
                if waiting {
                    let (p, idx) = self.pending_play.take().unwrap();
                    let ready = self.st().lists.get(&p).is_some_and(|l| !l.tracks.is_empty());
                    if ready {
                        self.command(Cmd::PlayFrom(p, idx));
                    } else if let Some(e) = self.st().lists.get(&p).and_then(|l| l.error.clone()) {
                        self.st().error(t!("motor.liste_calinamadi", e = e));
                    }
                }
            }
            Ev::Meta(tracks) => {
                self.apply_meta(tracks);
                self.refresh_remote_track();
                self.schedule_search_rerank();
            }
            Ev::MetaBatch(requested, tracks) => {
                // Unavailable tracks are omitted by Spotify; they must not block later batches.
                for uri in requested {
                    self.meta_inflight.remove(&uri);
                }
                self.apply_meta(tracks);
                self.refresh_remote_track();
                self.schedule_search_rerank();
                if self.warm.is_empty() && self.meta_inflight.is_empty() {
                    self.compute_top_artists();
                }
            }
            Ev::Sp(deck, ev) => self.spotify_event(deck, ev),
            Ev::ConnectReady(r) => self.connect_ready(r),
            Ev::ConnectPlayer(g, ev) if g == self.connect_gen => self.connect_player_event(ev),
            Ev::ConnectPlayer(..) => {}
            Ev::Cluster(g, c) if g.is_none_or(|g| g == self.connect_gen) => self.cluster(*c),
            Ev::Cluster(..) => {}
            Ev::ConnectVolume(v) => self.connect_volume(v),
            Ev::NewReleases(r) => {
                let mut st = self.st();
                st.new_releases_loading = false;
                st.new_releases = Some(r);
            }
            Ev::ConnectFailed(e) => {
                self.pending_transfer = None;
                self.apply_connect_gain();
                self.st().error(e);
            }
            Ev::ConnectLost(generation, why) => {
                if generation == self.connect_gen && self.connect.is_some() {
                    self.connect_lost(&why);
                }
            }
            Ev::RemoteFailed(device, e) => self.remote_failed(&device, e),
            Ev::Notice(kind, text) => self.st().notify(kind, text),
            Ev::UpdateChecked(manual, r) => {
                // Geliştirme: `SOUNDIFY_OTO_KUR=1` bulunan sürümü hemen kurar (uçtan uca deneme).
                let auto = matches!(r, Ok(Some(_))) && std::env::var_os("SOUNDIFY_OTO_KUR").is_some();
                {
                    let mut st = self.st();
                    st.update.checking = false;
                    st.update.checked = true;
                    match r {
                        Ok(Some(rel)) => {
                            if st.update.available.as_ref().is_none_or(|a| a.version != rel.version) {
                                st.notify_keyed(ToastKind::Info, "guncelleme", t!("guncelleme.hazir", surum = rel.version));
                            }
                            st.update.available = Some(rel);
                        }
                        Ok(None) if manual => st.notify(ToastKind::Success, t!("guncelleme.guncel", surum = crate::update::current_version())),
                        Ok(None) => {}
                        Err(e) if manual => st.error(t!("guncelleme.denetlenemedi", e = e)),
                        Err(e) => log::info!("güncelleme denetlenemedi: {e}"),
                    }
                }
                if auto {
                    self.command(Cmd::InstallUpdate);
                }
            }
            Ev::UpdateProgress(p) => self.st().update.progress = Some(p),
            Ev::UpdateDownloaded(r) => {
                let version = self.st().update.available.as_ref().map(|a| a.version.clone()).unwrap_or_default();
                let r = r.and_then(|path| crate::update::install(&path, &version).map_err(|e| format!("{e:#}")));
                let mut st = self.st();
                match r {
                    Ok(()) => {
                        st.update.progress = Some(1.0);
                        st.update.restart = true;
                    }
                    Err(e) => {
                        st.update.progress = None;
                        st.update.error = Some(e.clone());
                        st.error(t!("guncelleme.kurulamadi", e = e));
                    }
                }
            }
            Ev::Podcasts(r) => self.st().podcasts = Some(r),
            Ev::PodcastSearch(q, r) => {
                let mut st = self.st();
                if st.podcast_search.0 == q {
                    st.podcast_search.1 = r;
                }
            }
            Ev::ShowPage(uri, page) => {
                let mut st = self.st();
                if st.show_pages.len() > 24 {
                    st.show_pages.clear();
                }
                st.show_pages.insert(uri, *page);
            }
            Ev::ArtistPhotos(name, photos) => {
                let mut st = self.st();
                if st.artist_photos.len() > 64 {
                    st.artist_photos.clear();
                }
                st.artist_photos.insert(name, photos);
            }
            Ev::AudioStream { deck, seq, id, at, src } => self.sc_stream_ready(deck, seq, id, at, src),
            Ev::AudioSeek { deck, seq, id, at, src } => self.sc_seek_ready(deck, seq, id, at, src),
            Ev::AudioDone { deck, seq, id, result } => self.sc_stream_done(deck, seq, id, result),
            Ev::LocalScanned(found) => {
                let mut tracks: Vec<Track> = found.iter().map(|(t, _, _)| t.clone()).collect();
                // Kullanıcının düzenlemeleri (kv `yerel_duzen:<yol>`) dosya etiketlerinin üstüne:
                // yeniden tarama silmez.
                for t in tracks.iter_mut() {
                    self.apply_local_override(t);
                }
                // Dosyanın içine gömülü sözler (USLT): elle girilmiş söz yoksa onun yerine geçer.
                for (t, _, lyr) in &found {
                    if let Some(text) = lyr
                        && self.db.get(&format!("soz_metin:{}", t.id)).ok().flatten().is_none()
                    {
                        let _ = self.db.set(&format!("soz_metin:{}", t.id), text);
                    }
                }
                tracks.sort_by_key(|t| (t.artist.to_lowercase(), t.album.to_lowercase(), t.id.clone()));
                // Geçmiş ve son çalınanlar adlarıyla görünsün.
                if let Err(e) = self.db.upsert_tracks(&tracks) {
                    log::warn!("yerel parçalar kaydedilemedi: {e:#}");
                }
                log::info!("yerel dosyalar: {} parça", tracks.len());
                let mut st = self.st();
                st.local_scanning = false;
                st.local_quality = found.into_iter().map(|(t, q, _)| (t.id, q)).collect();
                let l = st.lists.entry(ListId::LocalFiles).or_default();
                l.tracks = Arc::new(tracks);
                l.loading = false;
            }
            Ev::NowArt(id, art) => {
                let mut st = self.st();
                if st.now_track().is_some_and(|t| t.id == id) {
                    st.now_art = art;
                }
            }
            Ev::ArtistPage(key, r) => {
                let known = r.as_ref().ok().filter(|p| p.source == Source::Spotify)
                    .map(|p| p.top.iter().filter(|t| t.is_loaded() && !t.artist_id.is_empty()
                        && self.meta.get(&t.id).is_none_or(|old| old.artist_id.is_empty() || old.artists.is_empty() && !t.artists.is_empty()))
                        .cloned().collect()).unwrap_or_default();
                self.apply_meta(known);
                let mut st = self.state.lock().unwrap();
                st.pages_loading.remove(&key);
                match r {
                    Ok(p) if p.is_thin() && st.artist_pages.get(&key).is_some_and(|old| !old.is_thin()) => {
                        // Yedekten gelen eksik sayfa, önbellekteki dolu sayfayı ezmesin.
                        log::info!("sanatçı sayfası {key}: özet gelmedi, önbellekteki sayfa kalıyor");
                    }
                    Ok(p) => {
                        if p.is_thin() {
                            // Spotify'ın özeti yoğunluktan gelmedi: bir kez birkaç saniye sonra yeniden.
                            if self.artist_retry.insert(key.clone()) {
                                let (tx, k) = (self.tx.clone(), key.clone());
                                tokio::spawn(async move {
                                    tokio::time::sleep(Duration::from_secs(6)).await;
                                    let _ = tx.send(Ev::RetryArtist(k));
                                });
                            }
                        } else {
                            self.artist_retry.remove(&key);
                            if let Ok(j) = serde_json::to_string(&p) {
                                let _ = self.db.set(&format!("sanatci_sayfa:{key}"), &j);
                            }
                        }
                        st.know(&p.playlists);
                        if p.source == Source::Spotify {
                            let mut names: Vec<(&str, &str)> = vec![(p.name.as_str(), key.as_str())];
                            names.extend(p.related.iter().map(|r| (r.name.as_str(), r.key.as_str())));
                            crate::attribution::learn(names);
                            learn_artists(p.top.iter());
                        }
                        st.artist_pages.insert(key, p);
                    }
                    Err(e) => {
                        log::warn!("sanatçı sayfası {key}: {e}");
                        self.page_failed_at.insert(key.clone(), Instant::now());
                        st.pages_failed.insert(key, e);
                    }
                }
            }
            Ev::Lyrics(id, r) => {
                // Bulunan sözler veritabanına: bir daha açılışta ağ yerine buradan (elle girilenin
                // kendi anahtarı var; dökümler zaten `dokum:` altında).
                if let Ok(Some(l)) = &r
                    && l.provider != "elle"
                    && let Ok(j) = serde_json::to_string(l)
                {
                    let _ = self.db.set(&format!("soz_onbellek:{id}"), &j);
                }
                let r = self.with_saved_timing(&id, r);
                self.lyrics_cache.retain(|(i, _)| *i != id);
                self.lyrics_cache.push_back((id.clone(), r.clone()));
                if self.lyrics_cache.len() > 12 {
                    self.lyrics_cache.pop_front();
                }
                self.st().lyrics = Some((id, r));
                self.align_lyrics_auto();
            }
            Ev::LyricAlign { id, fp, anchor, fit, env } => self.lyric_aligned(id, fp, anchor, fit, env),
            Ev::LyricsTimed(id, times) => {
                if self.st().lyric_timing.as_ref() == Some(&id) {
                    self.st().lyric_timing = None;
                }
                match times {
                    Some(t) => self.time_lyrics(&id, t, true),
                    None => self.st().notify(ToastKind::Info, t!("sozler.zamanlanamadi")),
                }
            }
            Ev::LikesHead(src, ids, complete) => self.likes_head(src, ids, complete),
            Ev::WhisperProgress(p) => {
                let mut st = self.st();
                if matches!(st.listen.model, crate::transcribe::ModelState::Downloading(_)) {
                    st.listen.model = crate::transcribe::ModelState::Downloading(p);
                }
            }
            Ev::WhisperDownloaded(r) => self.whisper_downloaded(r),
            Ev::ListenProgress(id, p) => {
                let mut st = self.st();
                if let Some((i, j)) = st.listen.job.as_mut()
                    && *i == id
                {
                    *j = crate::transcribe::Job::Working(p);
                }
            }
            Ev::Listened { id, result } => self.listened(id, result, true),
            Ev::Retagged(tracks) => self.retag(tracks),
            Ev::LyricOptions(id, list) => {
                let mut st = self.st();
                if st.lyric_options.as_ref().is_some_and(|(i, _)| *i == id) {
                    st.lyric_options = Some((id, Some(list)));
                }
            }
            Ev::UserName(id, name) => {
                self.st().user_names.insert(id, name);
            }
            Ev::Comments(id, r) => self.st().comments = Some((id, r)),
            Ev::Credits(id, r) => self.st().credits = Some((id, r)),
            Ev::Me(r) => match r {
                Ok(mut p) => {
                    if let Some(sc) = &self.soundcloud {
                        p.sc_counts = Some(sc.counts);
                        p.sc_url = sc.permalink.clone();
                    }
                    self.st().me = Some(p);
                }
                Err(e) => log::warn!("profil: {e}"),
            },
            Ev::Top(range, r) => match r {
                Ok(v) => {
                    self.st().top_content.insert(range, v);
                }
                Err(e) => log::warn!("en çok dinlenenler: {e}"),
            },
            Ev::SavedAlbums(r) => match r {
                Ok(v) => self.st().saved_albums = Some(v),
                Err(e) => log::warn!("kayıtlı albümler: {e}"),
            },
            Ev::FollowedArtists(r) => match r {
                Ok(v) => {
                    crate::attribution::learn(v.iter().filter(|a| a.key.starts_with("spotify:")).map(|a| (a.name.as_str(), a.key.as_str())));
                    self.st().followed_artists = Some(v);
                }
                Err(e) => log::warn!("takip edilen sanatçılar: {e}"),
            },
            Ev::Discography(key, r) => {
                let mut st = self.state.lock().unwrap();
                let d = st.discographies.entry(key).or_default();
                d.loading = false;
                match r {
                    Ok(items) => d.items = items,
                    Err(e) => d.error = Some(e),
                }
            }
            Ev::AlbumPage(key, r) => {
                let mut st = self.state.lock().unwrap();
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
                        self.page_failed_at.insert(key.clone(), Instant::now());
                        st.pages_failed.insert(key, e);
                    }
                }
            }
            Ev::Search(seq, mut results, tracks) => {
                if seq != self.search_seq {
                    return;
                }
                // Sonuçlarda gelen meta, o ana kadar yalnız URI'si bilinen beğenileri de doldurur.
                let (spotify, other): (Vec<_>, Vec<_>) = tracks.iter().cloned().partition(|t| t.source == Source::Spotify);
                let _ = self.db.upsert_tracks(&other);
                self.apply_meta(spotify);
                let query = crate::search::Query::new(&results.query);
                query.prune(&mut results);
                let ranked = self.rank_search(&query, &tracks, &results.artists);
                self.search_catalog = tracks;
                let mut st = self.st();
                st.know(&results.playlists);
                st.search = results;
                st.search_loading = false;
                let l = st.lists.entry(ListId::Search).or_default();
                l.loading = false;
                l.tracks = Arc::new(ranked);
            }
            Ev::SearchLiked(seq, tracks) => {
                if seq != self.search_seq || tracks.is_empty() {
                    return;
                }
                self.apply_meta(tracks);
                self.schedule_search_rerank();
            }
            Ev::SearchLibrary(seq, tracks) => {
                if seq != self.search_seq {
                    return;
                }
                let mut seen: HashSet<_> = self.warm.iter().chain(self.meta_inflight.iter()).cloned().collect();
                self.warm.extend(tracks.iter().filter(|t| t.source == Source::Spotify
                    && self.meta.get(&t.id).is_none_or(|m| !m.is_loaded())
                    && seen.insert(t.id.clone())).map(|t| t.id.clone()));
                let mut keys: HashSet<_> = self.search_saved.iter().map(|t| (t.source, t.id.clone())).collect();
                self.search_saved.extend(tracks.into_iter().filter(|t| keys.insert((t.source, t.id.clone()))));
                self.schedule_search_rerank();
            }
            Ev::SearchLyrics(seq, tracks) => {
                if seq != self.search_seq || tracks.is_empty() {
                    return;
                }
                self.search_lyrics = tracks;
                self.rerank_search();
            }
            Ev::RetryArtist(key) => self.load_artist(key, true),
            Ev::SearchRerank => {
                self.search_rerank_pending = false;
                self.rerank_search();
            }
            Ev::Browse(cats, shelves) => {
                let mut st = self.st();
                st.browse_loading = false;
                match cats {
                    Ok(c) => {
                        st.browse = c;
                        st.browse_error = None;
                    }
                    Err(e) => st.browse_error = Some(e),
                }
                if !shelves.is_empty() {
                    for sh in &shelves {
                        st.know(&sh.playlists);
                    }
                    st.sc_shelves = shelves;
                }
            }
            Ev::BrowsePage(uri, r) => {
                let mut st = self.state.lock().unwrap();
                st.pages_loading.remove(&uri);
                match r {
                    Ok(s) => {
                        for sh in &s {
                            st.know(&sh.playlists);
                        }
                        st.browse_pages.insert(uri, s);
                    }
                    Err(e) => {
                        self.page_failed_at.insert(uri.clone(), Instant::now());
                        st.pages_failed.insert(uri, e);
                    }
                }
            }
            Ev::Followed(key, follow, r) => {
                let mut st = self.st();
                match r {
                    Ok(()) => st.notify(ToastKind::Success, if follow { t!("motor.takip_ediliyor") } else { t!("motor.takipten_cikildi") }),
                    Err(e) => {
                        if let Some(p) = st.artist_pages.get_mut(&key) {
                            p.following = Some(!follow);
                        }
                        st.error(t!("motor.takip_kaydedilemedi", e = e));
                    }
                }
            }
            Ev::SpotifyPlaylistEdited(uri, r, undo) => {
                let id = ListId::Playlist(Source::Spotify, uri);
                match (r, undo) {
                    (Ok(m), Some((label, a))) => self.st().notify_action(ToastKind::Success, m, label, a),
                    (Ok(m), None) => self.st().notify(ToastKind::Success, m),
                    (Err(e), _) => self.st().error(t!("motor.playlist_degistirilemedi", e = e)),
                }
                // Güncel hâli (sürüm ve sıra servisten) yeniden çek.
                if let Some(l) = self.st().lists.get_mut(&id) {
                    l.loading = false;
                }
                self.load_list(id);
            }
            Ev::AlbumSaved(key, save, r) => {
                let mut st = self.st();
                match r {
                    Ok(()) => st.notify(ToastKind::Success, if save { t!("motor.album_kaydedildi") } else { t!("motor.album_cikarildi") }),
                    Err(e) => {
                        if !save {
                            // Çıkarma başarısız: listeyi yeniden çekmek en doğrusu.
                            drop(st);
                            self.command(Cmd::LoadLibrary);
                            st = self.st();
                        } else {
                            let uri = st.album_pages.get(&key).map(|p| p.id.clone()).unwrap_or_default();
                            if let Some(list) = st.saved_albums.as_mut() {
                                list.retain(|a| a.id != uri);
                            }
                        }
                        st.error(t!("motor.album_kaydedilemedi", e = e));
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

    /// Bağlanmayı bekleyen çalma isteği bu servisinse şimdi başlat; servis yokken yapılmış
    /// arama varsa yenile (sonuçlar artık bu servisten de gelsin).
    fn resume_awaiting(&mut self, source: Source) {
        let q = self.st().search.query.clone();
        if !q.is_empty() {
            self.search(q);
        }
        self.replay_deferred();
        let mine = self.st().queue.current().is_some_and(|t| t.source == source);
        if mine && let Some(at) = self.awaiting_service.take() {
            self.play_current(at);
        }
    }

    /// Bekletilen sayfa isteklerini yeniden çalıştır (yükleniyor işaretleri temizlenerek; servis
    /// hâlâ bağlanıyorsa yeniden bekletilir).
    fn replay_deferred(&mut self) {
        let cmds = std::mem::take(&mut self.deferred);
        {
            let mut st = self.st();
            for c in &cmds {
                match c {
                    Cmd::RetryPage(k) | Cmd::LoadAlbum { key: k, .. } | Cmd::LoadBrowsePage(k) => {
                        st.pages_loading.remove(k);
                    }
                    Cmd::LoadBrowse => st.browse_loading = false,
                    Cmd::LoadDiscography(k) => st.discographies.entry(k.clone()).or_default().loading = false,
                    _ => {}
                }
            }
        }
        for cmd in cmds {
            self.command(cmd);
        }
    }

    /// Servis henüz bağlanıyor mu (istek bekletilsin mi).
    fn connecting(&self, source: Source) -> bool {
        let st = self.st();
        match source {
            Source::Spotify => matches!(st.spotify, Conn::Connecting),
            Source::SoundCloud => matches!(st.soundcloud, Conn::Connecting),
            Source::Local => false,
        }
    }

    fn fail_awaiting(&mut self, source: Source) {
        // Bekleyen sayfa istekleri şimdi çalışıp "bağlı değil" hatasını göstersin.
        self.replay_deferred();
        let mine = self.st().queue.current().is_some_and(|t| t.source == source);
        if mine && self.awaiting_service.take().is_some() {
            self.unplayable(&t!("motor.baglanamadi_calinamiyor", kaynak = source.label()));
        }
    }

    /// Servis bağlanınca, onu beklerken hata vermiş açık listeleri yeniden iste.
    fn retry_pending_lists(&mut self, source: Source) {
        let ids: Vec<ListId> = {
            let st = self.st();
            st.lists
                .iter()
                .filter(|(id, l)| {
                    l.error.is_some() && (matches!(id, ListId::Playlist(s, _) | ListId::Liked(s) if *s == source) || (source == Source::Spotify && matches!(id, ListId::Show(_) | ListId::Episodes)))
                })
                .map(|(id, _)| id.clone())
                .collect()
        };
        for id in ids {
            self.load_list(id);
        }
    }

    fn command(&mut self, cmd: Cmd) {
        // Oyun sırasında ertelenen söz eşlemesi: arayüz yeniden görününce (komut gelmeye başlayınca).
        if self.align_deferred && crate::ui::ds::background() < 2 {
            self.align_deferred = false;
            self.align_lyrics_auto();
        }
        if let Cmd::Seek(ms) = &cmd {
            self.seek_check = Some((*ms, Instant::now(), false));
        }
        // Connect üzerinden çalarken oynatıcı denetimleri o cihaza.
        if self.remote_control(&cmd) {
            return;
        }
        match cmd {
            Cmd::LoadList(id) => self.load_list(id),
            Cmd::Search(q) => self.search(q),
            Cmd::FindTracks(q) => self.find_tracks(q),
            Cmd::CheckUpdate(manual) => {
                if self.st().update.checking {
                    return;
                }
                self.update_checked_at = Some(Instant::now());
                self.st().update.checking = true;
                let (http, tx) = (self.http.clone(), self.tx.clone());
                tokio::spawn(async move {
                    let r = crate::update::check(&http).await.map_err(|e| format!("{e:#}"));
                    let _ = tx.send(Ev::UpdateChecked(manual, r));
                });
            }
            Cmd::InstallUpdate => {
                let Some(rel) = self.st().update.available.clone() else { return };
                if self.st().update.progress.is_some() {
                    return;
                }
                {
                    let mut st = self.st();
                    st.update.progress = Some(0.0);
                    st.update.error = None;
                }
                let (http, tx) = (self.http.clone(), self.tx.clone());
                tokio::spawn(async move {
                    let ptx = tx.clone();
                    let r = crate::update::download(&http, &rel, move |p| drop(ptx.send(Ev::UpdateProgress(p)))).await.map_err(|e| format!("{e:#}"));
                    let _ = tx.send(Ev::UpdateDownloaded(r));
                });
            }
            Cmd::TrimCaches(open) => {
                let (keep, keep_list) = {
                    let s = self.st();
                    let keep = s.now_track().map(|t| t.artist_key());
                    let keep_list = s.context.as_ref().and_then(|c| match &c.ctx {
                        Context::List(id) => Some(id.clone()),
                        _ => None,
                    });
                    (keep, keep_list)
                };
                let mut st = self.st();
                st.artist_pages.retain(|k, _| Some(k) == keep.as_ref() || open.contains(k));
                st.album_pages.retain(|k, _| open.contains(k));
                st.discographies.retain(|k, _| open.contains(k));
                st.browse_pages.clear();
                st.show_pages.clear();
                st.artist_photos.clear();
                st.known_playlists.clear();
                // Servisten yeniden çekilebilen büyük listeler boşaltılır; çalan bağlamın listesi ve
                // yüklenmekte olanlar kalır (kuyruk/sayfa onları kullanır, yeniden yüklemek gerekmez).
                st.lists.retain(|k, l| {
                    if Some(k) == keep_list.as_ref() || l.loading {
                        return true;
                    }
                    !matches!(k,
                        ListId::Find(_) | ListId::Search |
                        ListId::Playlist(Source::Spotify, _) | ListId::Playlist(Source::SoundCloud, _) |
                        ListId::Chart(_, _) | ListId::ArtistTracks(_) | ListId::ArtistReposts(_)
                    )
                });
                drop(st);
                if !self.st().lists.contains_key(&ListId::Search) {
                    if let Some(task) = self.search_task.take() {
                        task.abort();
                    }
                    self.search_seq += 1;
                    self.search_saved = Vec::new();
                    self.search_catalog = Vec::new();
                }
                self.prefetch = None;
                self.lyrics_cache.truncate(2);
                crate::ui::mem::release();
            }
            Cmd::HideArtist(key, name, hide) => {
                let json = {
                    let mut st = self.st();
                    if hide {
                        st.hidden_artists.insert(key.clone(), name.clone());
                        st.notify_action(ToastKind::Info, t!("motor.sanatci_gizlendi", ad = name), t!("motor.geri_al"), ToastAction::UnhideArtist(key.clone(), name));
                    } else {
                        st.hidden_artists.remove(&key);
                        st.notify(ToastKind::Success, t!("motor.sanatci_acildi", ad = name));
                    }
                    serde_json::to_string(&st.hidden_artists).unwrap_or_default()
                };
                let _ = self.db.set("gizli_sanatcilar", &json);
                // Çalan parça o sanatçınınsa hemen geç.
                if hide && self.st().now_track().is_some_and(|t| t.artist_key() == key) {
                    self.next(false);
                }
            }
            Cmd::LoadPodcasts => {
                let Some(sp) = self.spotify.clone() else {
                    if self.connecting(Source::Spotify) {
                        self.deferred.push(Cmd::LoadPodcasts);
                    } else {
                        // Spotify yok: sayfa sonsuza dek "yükleniyor"da kalmasın.
                        self.st().podcasts = Some(Err(t!("motor.spotify_bagli_degil").to_string()));
                    }
                    return;
                };
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    let _ = tx.send(Ev::Podcasts(sp.followed_shows().await.map_err(|e| format!("{e:#}"))));
                });
            }
            Cmd::SearchPodcasts(q) => {
                // Arama hep kaydedilir: Spotify yoksa ya da arama başarısızsa "sonuç yok" görünür
                // (eskiden iskelet sonsuza dek dönüyordu).
                self.st().podcast_search = (q.clone(), Vec::new());
                let Some(sp) = self.spotify.clone() else { return };
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    match sp.search_podcasts(&q).await {
                        Ok(r) => drop(tx.send(Ev::PodcastSearch(q, r))),
                        Err(e) => log::warn!("podcast araması: {e:#}"),
                    }
                });
            }
            Cmd::FollowShow(uri, on) => {
                let Some(sp) = self.spotify.clone() else { return };
                // İyimser: liste hemen değişir; servis reddederse yeniden yüklenir.
                {
                    let mut st = self.st();
                    let show = st.show_pages.get(&uri).map(|p| p.show.clone()).or_else(|| st.podcast_search.1.iter().find(|s| s.uri == uri).cloned());
                    if let Some(Ok(list)) = st.podcasts.as_mut() {
                        list.retain(|s| s.uri != uri);
                        if on && let Some(s) = show {
                            list.insert(0, s);
                        }
                    }
                    st.notify(ToastKind::Success, if on { t!("motor.podcast_takip") } else { t!("motor.podcast_takipten_cikti") });
                }
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    if let Err(e) = sp.set_show_follow(&uri, on).await {
                        let _ = tx.send(Ev::Notice(ToastKind::Error, t!("motor.podcast_takip_degismedi", e = format!("{e:#}"))));
                        let _ = tx.send(Ev::Cmd(Cmd::LoadPodcasts));
                    }
                });
            }
            Cmd::LyricsOptions(t) => {
                if self.st().lyric_options.as_ref().is_some_and(|(id, _)| *id == t.id) {
                    return;
                }
                self.st().lyric_options = Some((t.id.clone(), None));
                let sp = if t.source == Source::Spotify { self.spotify.clone() } else { None };
                let (tx, http) = (self.tx.clone(), self.http.clone());
                tokio::spawn(async move {
                    let mut list = Vec::new();
                    if let Some(sp) = sp
                        && let Ok(Some(l)) = sp.lyrics(&t.id).await
                    {
                        list.push(l);
                    }
                    list.extend(crate::lyrics::all(&http, &t.artist, &t.title, &t.album, t.duration_ms).await);
                    let _ = tx.send(Ev::LyricOptions(t.id, list));
                });
            }
            Cmd::UseLyrics(id, l) => {
                let _ = self.db.set(&format!("soz_kaynak:{id}"), &l.provider);
                let r = self.with_saved_timing(&id, Ok(Some(*l)));
                self.lyrics_cache.retain(|(i, _)| *i != id);
                self.lyrics_cache.push_back((id.clone(), r.clone()));
                self.st().lyrics = Some((id, r));
                self.align_lyrics_auto();
            }
            Cmd::AlignLyrics { id, anchor, force } => self.align_lyrics(&id, anchor, force),
            Cmd::TimeLyrics { id, times, approx } => self.time_lyrics(&id, times, approx),
            Cmd::AutoTimeLyrics(id) => self.auto_time_lyrics(&id),
            Cmd::ClearLyricTiming(t) => {
                let _ = self.db.delete(&format!("soz_zaman:{}", t.id));
                self.lyrics_cache.retain(|(i, _)| *i != t.id);
                self.st().lyrics = None;
                self.command(Cmd::LoadLyrics(t));
            }
            Cmd::SyncLikes => {
                // Uygulama öne geldi (telefonda arka plandan dönüş): kopmuş bağlantılar hemen yeniden.
                for src in [Source::Spotify, Source::SoundCloud] {
                    if self.conn_retry.contains_key(&src) {
                        self.conn_retry.insert(src, (Instant::now(), self.conn_retry[&src].1));
                    }
                }
                self.retry_connections();
                if self.likes_checked_at.elapsed() > Duration::from_secs(10) {
                    self.check_likes();
                }
                // Oyun/arka plan yüzünden beklettiğimiz otomatik döküm kaldığı yerden.
                self.listen_auto();
            }
            Cmd::DownloadWhisper { full } => self.download_whisper(full),
            Cmd::CancelWhisper => {
                if let Some(c) = self.whisper_dl.take() {
                    c.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                self.st().listen.model = crate::transcribe::ModelState::Missing;
            }
            Cmd::RemoveWhisper => {
                if let Some((_, c)) = self.listening.take() {
                    c.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                crate::transcribe::remove();
                let mut st = self.st();
                st.listen.model = crate::transcribe::ModelState::Missing;
                st.listen.full = false;
                st.listen.light = false;
                st.listen.job = None;
            }
            Cmd::Listen(id) => self.listen(&id, true),
            Cmd::SetListenAuto(on) => {
                let _ = self.db.set("sesten_soz", if on { "1" } else { "0" });
                self.st().listen.auto = on;
                if on {
                    self.listen_auto();
                }
            }
            Cmd::LyricsElsewhere(t) => {
                let current = self.st().lyrics.as_ref().filter(|(id, _)| *id == t.id).and_then(|(_, r)| r.as_ref().ok().cloned().flatten()).map(|l| l.provider);
                if self.lyrics_skip.0 != t.id {
                    self.lyrics_skip = (t.id.clone(), Vec::new());
                }
                if let Some(p) = current {
                    // Spotify'ın kendi sözleri ("Musixmatch" gibi) atlanınca yedeklere bakılır.
                    self.lyrics_skip.1.push(p);
                }
                let skip = self.lyrics_skip.1.clone();
                let (tx, http) = (self.tx.clone(), self.http.clone());
                tokio::spawn(async move {
                    match crate::lyrics::find_except(&http, &t.artist, &t.title, &t.album, t.duration_ms, &skip).await {
                        Ok(Some(l)) => drop(tx.send(Ev::Lyrics(t.id, Ok(Some(l))))),
                        _ => drop(tx.send(Ev::Notice(ToastKind::Info, t!("motor.soz_baska_kaynakta_yok").into()))),
                    }
                });
            }
            Cmd::LoadArtistPhotos(name) => {
                let (http, tx) = (self.http.clone(), self.tx.clone());
                tokio::spawn(async move {
                    let photos = crate::photos::artist_photos(&http, &name).await;
                    let _ = tx.send(Ev::ArtistPhotos(name, photos));
                });
            }
            Cmd::NeedMeta(uris) => self.fetch_meta(uris),
            Cmd::PlayFrom(list, idx) => {
                let (tracks, loading) = {
                    let st = self.st();
                    st.lists.get(&list).map(|l| (l.tracks.to_vec(), l.loading)).unwrap_or_default()
                };
                if idx < tracks.len() {
                    let mut st = self.st();
                    let name = st.list_name(&list);
                    st.queue.set(tracks, idx);
                    st.context = Some(PlayContext::new(Context::List(list), name));
                    drop(st);
                    self.after_queue_change();
                    self.play_current(0);
                } else if tracks.is_empty() {
                    // Henüz yüklenmemiş: yükle, gelince çal.
                    self.pending_play = Some((list.clone(), idx));
                    if !loading {
                        self.load_list(list.clone());
                    }
                    // Servis bağlı değilse liste hemen hatayla döner: çalma isteği bekletilmez
                    // (eskiden basınca hiçbir şey olmuyor, servis sonradan bağlanınca kendiliğinden
                    // çalmaya başlıyordu); sebep söylenir.
                    let failed = self.st().lists.get(&list).and_then(|l| l.error.clone()).filter(|_| !self.st().lists.get(&list).is_some_and(|l| l.loading));
                    if let Some(e) = failed {
                        self.pending_play = None;
                        self.st().error(t!("motor.liste_calinamadi", e = e));
                    }
                }
            }
            Cmd::PlayTracks { tracks, start, ctx } => {
                if start < tracks.len() {
                    {
                        let mut st = self.st();
                        st.queue.set(tracks, start);
                        st.context = Some(ctx);
                    }
                    self.after_queue_change();
                    self.play_current(0);
                }
            }
            Cmd::LoadNewReleases => {
                if self.st().new_releases_loading {
                    return;
                }
                let Some(sp) = self.spotify.clone() else {
                    if self.connecting(Source::Spotify) {
                        self.deferred.push(Cmd::LoadNewReleases);
                    } else {
                        self.st().new_releases = Some(Err(t!("motor.yenilikler_spotify_gerek").into()));
                    }
                    return;
                };
                self.st().new_releases_loading = true;
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    let _ = tx.send(Ev::NewReleases(new_releases(&sp).await.map_err(|e| format!("{e:#}"))));
                });
            }
            Cmd::Login(source) => {
                let busy = {
                    let st = self.st();
                    matches!(if source == Source::Spotify { &st.spotify } else { &st.soundcloud }, Conn::Ready | Conn::Connecting)
                };
                if !busy {
                    self.connect_with(source, true);
                }
            }
            Cmd::SoundCloudLogin(raw) => {
                self.soundcloud = None;
                self.st().soundcloud = Conn::Connecting;
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    let _ = tx.send(Ev::SoundCloudReady(SoundCloud::login(&raw).await));
                });
            }
            Cmd::SoundCloudFromBrowser => {
                self.st().soundcloud = Conn::Connecting;
                let tx = self.tx.clone();
                tokio::task::spawn_blocking(move || match crate::browser_cookies::soundcloud_token() {
                    Ok(f) => {
                        let _ = tx.send(Ev::Notice(ToastKind::Success, t!("kurulum.tarayicidan_alindi", ad = f.browser)));
                        let _ = tx.send(Ev::Cmd(Cmd::SoundCloudLogin(f.token)));
                    }
                    Err(e) => {
                        let _ = tx.send(Ev::SoundCloudReady(Err(anyhow::anyhow!(e))));
                    }
                });
            }
            Cmd::Logout(source) => self.logout(source),
            Cmd::ConnectTransfer(to) => self.transfer_to(to),
            Cmd::ConnectPull => self.pull_here(),
            Cmd::SetConnect(on) => {
                let _ = self.db.set("spotify_connect", if on { "1" } else { "0" });
                if on {
                    self.start_connect();
                } else {
                    self.stop_connect();
                }
            }
            Cmd::SetConnectPublish(on) => {
                let _ = self.db.set("connect_yayin", if on { "1" } else { "0" });
            }
            Cmd::TogglePlay => self.toggle_play(),
            Cmd::Next => self.next(false),
            Cmd::Prev => {
                let pos = self.st().position_ms();
                let moved = self.st().queue.back(pos).is_some();
                self.after_queue_change();
                if moved {
                    self.play_current(0)
                } else if self.decks[self.cur].track.is_some() {
                    self.seek(0)
                } else {
                    self.resume_ms = Some(0);
                }
            }
            Cmd::Seek(ms) => {
                if self.decks[self.cur].track.is_some() {
                    self.seek(ms);
                } else {
                    // Açılışta geri yüklenen (henüz çalmayan) parça: oynat'a basınca buradan.
                    self.resume_ms = Some(ms);
                    // Servis yeniden bağlanırken bekleyen çalma da yeni yerden başlasın.
                    if let Some(a) = self.awaiting_service.as_mut() {
                        *a = ms;
                    }
                    self.st().set_position(ms);
                }
            }
            Cmd::SetVolume(v) => {
                self.local_volume_at = Some(Instant::now());
                self.volume = v.clamp(0.0, 1.0);
                let mut st = self.st();
                st.volume = self.volume;
                if v > 0.0 {
                    st.muted = false;
                }
                drop(st);
                self.apply_all_gains();
                self.settings_dirty = Some(Instant::now());
                // Telefondan yönetilirken oradaki ses çubuğu da kıpırdasın.
                if self.st().connect.remote.as_ref().is_some_and(|r| r.here)
                    && let Some(c) = &self.connect
                {
                    c.sync_volume(self.volume);
                }
            }
            Cmd::Reconnect(source) => {
                // Eski oturumun desteleri durur; yeni oturum gelince kaldığı yerden sürer.
                if source == Source::Spotify {
                    for i in 0..DECKS {
                        if self.decks[i].source() == Some(Source::Spotify) {
                            self.stop_deck(i);
                        }
                    }
                    self.spotify = None;
                } else {
                    self.soundcloud = None;
                }
                self.connect(source);
            }
            Cmd::ResolveUser(id) => {
                let Some(sp) = self.spotify.clone() else {
                    if self.connecting(Source::Spotify) {
                        self.deferred.push(Cmd::ResolveUser(id));
                    }
                    return;
                };
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    if let Ok(name) = sp.user_name(&id).await {
                        let _ = tx.send(Ev::UserName(id, name));
                    }
                });
            }
            Cmd::LoadLyrics(t) => {
                if self.st().lyrics.as_ref().is_some_and(|(id, _)| *id == t.id) {
                    return;
                }
                // Son açılan parçaların sözleri bellekte: geri dönünce anında gelir.
                if let Some((_, r)) = self.lyrics_cache.iter().find(|(id, _)| *id == t.id) {
                    let r = r.clone();
                    self.st().lyrics = Some((t.id.clone(), r));
                    return;
                }
                // Elle yapıştırılan sözler her kaynaktan önce gelir (kv `soz_metin:<id>`).
                if let Some(text) = self.db.get(&format!("soz_metin:{}", t.id)).ok().flatten().filter(|s| !s.trim().is_empty()) {
                    return self.handle(Ev::Lyrics(t.id.clone(), Ok(Some(crate::lyrics::from_text(&text)))));
                }
                // Daha önce bulunmuş sözler veritabanında: her açılışta yeniden çekilmez.
                if let Some(l) = self.db.get(&format!("soz_onbellek:{}", t.id)).ok().flatten().and_then(|j| serde_json::from_str::<crate::model::Lyrics>(&j).ok()) {
                    return self.handle(Ev::Lyrics(t.id.clone(), Ok(Some(l))));
                }
                let sp = match (t.source, self.spotify.clone()) {
                    (Source::Spotify, Some(sp)) => Some(sp),
                    (Source::Spotify, None) if self.connecting(Source::Spotify) => {
                        self.deferred.push(Cmd::LoadLyrics(t));
                        return;
                    }
                    _ => None,
                };
                self.st().lyrics = None;
                let tx = self.tx.clone();
                let http = self.http.clone();
                let preferred = self.db.get(&format!("soz_kaynak:{}", t.id)).ok().flatten();
                // SoundCloud parçası Spotify kataloğunda varsa onun sözleri (ve asıl sanatçısı).
                let catalog = self.spotify.clone().filter(|_| t.source == Source::SoundCloud);
                let db = self.db.clone();
                tokio::spawn(async move {
                    let mut r = match sp {
                        Some(sp) => sp.lyrics(&t.id).await.map_err(|e| format!("{e:#}")),
                        None => Ok(None),
                    };
                    if let Some(csp) = catalog
                        && let Some(m) = crate::catalog::lookup(&csp, &db, &t).await
                    {
                        if let Some(fixed) = crate::catalog::corrected(&t, &m) {
                            let _ = tx.send(Ev::Retagged(vec![fixed]));
                        }
                        if let Ok(Some(l)) = csp.lyrics(&m.uri).await {
                            r = Ok(Some(crate::catalog::fit_lyrics(l, &m, t.duration_ms)));
                        }
                    }
                    // Kullanıcı bu parça için başka bir kaynak seçtiyse o.
                    if let Some(want) = &preferred
                        && !matches!(&r, Ok(Some(l)) if l.provider == *want)
                        && let Some(l) = crate::lyrics::all(&http, &t.artist, &t.title, &t.album, t.duration_ms).await.into_iter().find(|l| l.provider == *want)
                    {
                        r = Ok(Some(l));
                    }
                    // Spotify'da söz yoksa (ya da parça SoundCloud'daysa) LRCLIB, NetEase, Genius.
                    if !matches!(r, Ok(Some(_))) {
                        match crate::lyrics::find(&http, &t.artist, &t.title, &t.album, t.duration_ms).await {
                            Ok(Some(l)) => r = Ok(Some(l)),
                            Ok(None) => {}
                            Err(e) => log::debug!("sözler: {e:#}"),
                        }
                    }
                    let _ = tx.send(Ev::Lyrics(t.id, r));
                });
            }
            Cmd::LoadComments(id) => {
                if self.st().comments.as_ref().is_some_and(|(c, _)| *c == id) {
                    return;
                }
                let Some(sc) = self.soundcloud.clone() else {
                    if self.connecting(Source::SoundCloud) {
                        // Yuva boşalır: arayüz isteği sürüyor bilsin, her karede yeniden istemesin.
                        self.st().comments = None;
                        self.deferred.push(Cmd::LoadComments(id));
                    } else {
                        // Bağlı değil: döner durumda kalmasın, sebebi görünsün.
                        self.st().comments = Some((id, Err(t!("motor.sc_bagli_degil").to_string())));
                    }
                    return;
                };
                self.st().comments = None;
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    let r = sc.comments(&id).await.map_err(|e| format!("{e:#}"));
                    let _ = tx.send(Ev::Comments(id, r));
                });
            }
            Cmd::LoadCredits(uri) => {
                if self.st().credits.as_ref().is_some_and(|(id, _)| *id == uri) {
                    return;
                }
                let Some(sp) = self.spotify.clone() else {
                    if self.connecting(Source::Spotify) {
                        self.st().credits = None;
                        self.deferred.push(Cmd::LoadCredits(uri));
                    } else {
                        self.st().credits = Some((uri, Err(t!("motor.spotify_bagli_degil").to_string())));
                    }
                    return;
                };
                self.st().credits = None;
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    let r = sp.credits(&uri).await.map_err(|e| format!("{e:#}"));
                    let _ = tx.send(Ev::Credits(uri, r));
                });
            }
            Cmd::ClearHistory => {
                match self.db.clear_plays() {
                    Ok(()) => {
                        {
                            let mut st = self.st();
                            st.recent_contexts.clear();
                            st.lists.remove(&ListId::Recent);
                            st.lists.remove(&ListId::Top);
                            st.notify(ToastKind::Success, t!("motor.gecmis_temizlendi"));
                        }
                        self.load_list(ListId::Recent);
                        self.load_list(ListId::Top);
                    }
                    Err(e) => self.st().error(t!("motor.gecmis_silinemedi", e = format!("{e:#}"))),
                }
            }
            Cmd::SetQuality(q) => {
                self.st().quality = q.min(2);
                self.save_settings();
                self.st().notify(ToastKind::Info, t!("motor.kalite_sonra"));
            }
            Cmd::SetNormalize(on) => {
                self.st().normalize = on;
                self.save_settings();
                self.st().notify(ToastKind::Info, t!("motor.dengeleme_sonra"));
            }
            Cmd::SetSleep(choice) => {
                let timer = choice.map(|c| SleepTimer {
                    choice: c,
                    deadline: match c {
                        Sleep::Minutes(m) => Some(Instant::now() + Duration::from_secs(m as u64 * 60)),
                        Sleep::EndOfTrack => None,
                    },
                });
                self.st().sleep = timer;
                if self.sleep_gain != 1.0 {
                    self.sleep_gain = 1.0;
                    self.apply_all_gains();
                }
                let text = match choice {
                    None => t!("motor.uyku_kapali").to_string(),
                    Some(Sleep::EndOfTrack) => t!("motor.uyku_parca_sonu").to_string(),
                    Some(Sleep::Minutes(1)) => t!("motor.uyku_dakika_1").to_string(),
                    Some(Sleep::Minutes(m)) => t!("motor.uyku_dakika", n = m),
                };
                self.st().notify(ToastKind::Success, text);
            }
            Cmd::SetMute(m) => {
                self.st().muted = m;
                self.apply_all_gains();
                self.settings_dirty = Some(Instant::now());
            }
            Cmd::SetCrossfade(secs) => {
                self.crossfade_ms = secs as u64 * 1000;
                self.st().crossfade_secs = secs;
                self.settings_dirty = Some(Instant::now());
            }
            Cmd::SetAutoplay(on) => {
                self.st().autoplay = on;
                self.settings_dirty = Some(Instant::now());
            }
            Cmd::SetShuffle(on) => {
                if self.st().queue.shuffle != on {
                    self.st().queue.toggle_shuffle();
                    self.after_queue_change();
                    self.settings_dirty = Some(Instant::now());
                }
            }
            Cmd::ToggleShuffle => {
                self.st().queue.toggle_shuffle();
                self.after_queue_change();
                self.settings_dirty = Some(Instant::now());
            }
            Cmd::CycleRepeat => {
                self.st().queue.cycle_repeat();
                self.settings_dirty = Some(Instant::now());
            }
            Cmd::PlayNext(t) => {
                let idle = self.st().queue.current().is_none();
                {
                    let mut st = self.st();
                    st.queue.play_next(t);
                    st.notify(ToastKind::Success, t!("kuyruk_motor.siradaki_eklendi"));
                }
                self.start_if_idle(idle);
                // Sıradaki değişti: önceden indirilen/yüklenen eski "sıradaki" değil bu olsun
                // (yoksa geçişte soğuk yükleme, Spotify'da gecikmeli başlama).
                self.after_queue_change();
                self.preload_next_spotify();
            }
            Cmd::Enqueue(t) => {
                let idle = self.st().queue.current().is_none();
                {
                    let mut st = self.st();
                    st.queue.enqueue(t);
                    st.notify(ToastKind::Success, t!("kuyruk_motor.kuyruga_eklendi"));
                }
                self.start_if_idle(idle);
                self.after_queue_change();
                self.preload_next_spotify();
            }
            Cmd::JumpQueue(item) => {
                let ok = self.st().queue.jump(item).is_some();
                self.after_queue_change();
                if ok {
                    self.play_current(0);
                }
            }
            Cmd::QueueRemove(item) => {
                let removed = self.st().queue.remove(item);
                if let Some(t) = removed {
                    self.st().notify_action(ToastKind::Info, t!("kuyruk_motor.cikarildi", ad = t.title), t!("motor.geri_al"), ToastAction::Requeue(t));
                }
                self.after_queue_change();
            }
            Cmd::QueueMove { from, to } => {
                self.st().queue.move_manual(from, to);
                self.after_queue_change();
            }
            Cmd::QueueClear => {
                let mut st = self.st();
                let old: Vec<Track> = st.queue.manual().cloned().collect();
                st.queue.clear_manual();
                if old.is_empty() {
                    st.notify(ToastKind::Info, t!("kuyruk_motor.temizlendi"));
                } else {
                    st.notify_action(ToastKind::Info, t!("kuyruk_motor.temizlendi"), t!("motor.geri_al"), ToastAction::RestoreQueue(old));
                }
                drop(st);
                self.after_queue_change();
            }
            Cmd::RestoreQueue(tracks) => {
                let idle = self.st().queue.current().is_none();
                {
                    let mut st = self.st();
                    for t in tracks {
                        st.queue.enqueue(t);
                    }
                }
                self.after_queue_change();
                self.start_if_idle(idle);
            }
            Cmd::CreateLocal { name, description, add } => {
                let n = add.len();
                let r = self.db.create_playlist(&name, &description).and_then(|id| self.db.add_to_playlist(id, &add).map(|_| id));
                let ok = r.is_ok();
                let created = r.as_ref().ok().copied();
                self.local_changed(r.map(|_| ()), None);
                self.st().last_created = created;
                if let (true, Some(id)) = (ok, created) {
                    let text = match n {
                        0 => t!("motor.liste_olusturuldu", ad = name),
                        1 => t!("motor.liste_olusturuldu_1", ad = name),
                        _ => t!("motor.liste_olusturuldu_n", ad = name, n = n),
                    };
                    self.st().notify_action(ToastKind::Success, text, t!("motor.ac"), ToastAction::Open(ListId::Local(id)));
                }
            }
            Cmd::AddToLocal(id, tracks) => {
                // Listede zaten olan parçalar ikinci kez eklenmez (ve eklenenler arasında da tekrar yok).
                let mut have: HashSet<(Source, String)> = self.db.playlist_tracks(id).unwrap_or_default().into_iter().map(|t| (t.source, t.id)).collect();
                let total = tracks.len();
                let fresh: Vec<Track> = tracks.into_iter().filter(|t| have.insert((t.source, t.id.clone()))).collect();
                let n = fresh.len();
                let name = self.st().list_name(&ListId::Local(id));
                if n == 0 {
                    let text = if total == 1 { t!("motor.zaten_listede_1", ad = name) } else { t!("motor.zaten_listede", ad = name) };
                    self.st().notify(ToastKind::Info, text);
                    return;
                }
                let r = self.db.add_to_playlist(id, &fresh);
                let ok = r.is_ok();
                self.local_changed(r, Some(id));
                if ok {
                    let mut text = if n == 1 { t!("motor.listeye_eklendi_1", ad = name) } else { t!("motor.listeye_eklendi", ad = name, n = n) };
                    if total > n {
                        text.push_str(&t!("motor.zaten_vardi", n = total - n));
                    }
                    self.st().notify_action(ToastKind::Success, text, t!("motor.ac"), ToastAction::Open(ListId::Local(id)));
                }
            }
            Cmd::AddToSpotify(uri, tracks) => {
                let Some(sp) = self.spotify.clone() else {
                    return self.st().error(t!("motor.spotify_bagli_degil"));
                };
                // Yalnız Spotify parçaları; listede olanlar tekrar eklenmez.
                let total = tracks.len();
                let id = ListId::Playlist(Source::Spotify, uri.clone());
                let (name, have): (String, HashSet<String>) = {
                    let st = self.st();
                    (st.list_name(&id), st.lists.get(&id).map(|l| l.tracks.iter().map(|t| t.id.clone()).collect()).unwrap_or_default())
                };
                let mut seen = have;
                let uris: Vec<String> = tracks.into_iter().filter(|t| t.source == Source::Spotify && seen.insert(t.id.clone())).map(|t| t.id).collect();
                if uris.is_empty() {
                    let text = if total == 1 { t!("motor.zaten_listede_ya_da_sc", ad = name) } else { t!("motor.yeni_spotify_parcasi_yok", ad = name) };
                    return self.st().notify(ToastKind::Info, text);
                }
                let n = uris.len();
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    let r = sp.playlist_add(&uri, &uris).await.map(|_| {
                        let mut m = if n == 1 { t!("motor.listeye_eklendi_1", ad = name) } else { t!("motor.listeye_eklendi", ad = name, n = n) };
                        if total > n {
                            m.push_str(&t!("motor.atlandi", n = total - n));
                        }
                        m
                    });
                    let open = (t!("motor.ac"), ToastAction::Open(ListId::Playlist(Source::Spotify, uri.clone())));
                    let _ = tx.send(Ev::SpotifyPlaylistEdited(uri, r.map_err(|e| format!("{e:#}")), Some(open)));
                });
            }
            Cmd::RemoveFromSpotify(uri, index, track) => {
                let Some(sp) = self.spotify.clone() else {
                    return self.st().error(t!("motor.spotify_bagli_degil"));
                };
                // İyimser: satır hemen kalkar; hata olursa liste yeniden çekilir.
                if let Some(l) = self.st().lists.get_mut(&ListId::Playlist(Source::Spotify, uri.clone()))
                    && l.tracks.get(index).is_some_and(|t| t.id == track)
                {
                    Arc::make_mut(&mut l.tracks).remove(index);
                }
                let name = self.st().list_name(&ListId::Playlist(Source::Spotify, uri.clone()));
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    let r = sp.playlist_remove(&uri, index, &track).await;
                    let undo = r.as_ref().ok().map(|&raw_index| (t!("motor.geri_al"), ToastAction::SpotifyInsert { uri: uri.clone(), raw_index, track: track.clone() }));
                    let r = r.map(|_| t!("motor.listeden_cikarildi", ad = name)).map_err(|e| format!("{e:#}"));
                    let _ = tx.send(Ev::SpotifyPlaylistEdited(uri, r, undo));
                });
            }
            Cmd::MoveInSpotify { uri, from, to, track } => {
                let Some(sp) = self.spotify.clone() else {
                    return self.st().error(t!("motor.spotify_bagli_degil"));
                };
                // İyimser: sıra hemen değişir; hata olursa liste servisten yeniden çekilir.
                if let Some(l) = self.st().lists.get_mut(&ListId::Playlist(Source::Spotify, uri.clone()))
                    && l.tracks.get(from).is_some_and(|t| t.id == track)
                    && to < l.tracks.len()
                {
                    let ts = Arc::make_mut(&mut l.tracks);
                    let t = ts.remove(from);
                    ts.insert(to, t);
                }
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    let r = sp.playlist_move(&uri, from, to, &track).await.map(|_| String::new()).map_err(|e| format!("{e:#}"));
                    // Başarıda bildirim gösterme (sürükleme zaten görünür); hatada liste tazelenir.
                    if r.is_ok() {
                        return;
                    }
                    let _ = tx.send(Ev::SpotifyPlaylistEdited(uri, r, None));
                });
            }
            Cmd::EditLocal { id, title, artist, album, cover } => {
                // Önceki düzenlemenin kapağı yenisi seçilmedikçe korunur.
                let old: serde_json::Value = self.db.get(&format!("yerel_duzen:{id}")).ok().flatten().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
                let mut art = old["kapak"].as_str().filter(|s| !s.is_empty()).map(String::from);
                if let Some(src) = cover {
                    match local_cover(&src, &id) {
                        Ok(p) => art = Some(p),
                        Err(e) => self.st().error(t!("motor.kapak_olmadi", e = e)),
                    }
                }
                let ov = serde_json::json!({ "baslik": title.trim(), "sanatci": artist.trim(), "album": album.trim(), "kapak": art });
                let _ = self.db.set(&format!("yerel_duzen:{id}"), &ov.to_string());
                // Listelerde, kuyruğa ve çalana hemen işlensin (dosya yeniden taranmadan).
                let base = self.st().lists.get(&ListId::LocalFiles).and_then(|l| l.tracks.iter().find(|t| t.id == id).cloned());
                if let Some(mut t) = base {
                    self.apply_local_override(&mut t);
                    self.retag(vec![t]);
                }
            }
            Cmd::SetLyricsText(t, text) => {
                let key = format!("soz_metin:{}", t.id);
                if text.trim().is_empty() {
                    let _ = self.db.delete(&key);
                    let _ = self.db.delete(&format!("soz_onbellek:{}", t.id));
                } else {
                    let _ = self.db.set(&key, &text);
                }
                // Açık sözler yenilensin: elle metin varsa o, yoksa zincir yeniden arar.
                self.lyrics_cache.retain(|(i, _)| *i != t.id);
                if self.st().lyrics.as_ref().is_some_and(|(i, _)| *i == t.id) {
                    self.st().lyrics = None;
                    self.command(Cmd::LoadLyrics(t));
                }
            }
            Cmd::InsertSpotify { uri, raw_index, track } => {
                let Some(sp) = self.spotify.clone() else {
                    return self.st().error(t!("motor.spotify_bagli_degil"));
                };
                let name = self.st().list_name(&ListId::Playlist(Source::Spotify, uri.clone()));
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    let r = sp.playlist_insert(&uri, raw_index, std::slice::from_ref(&track)).await.map(|_| t!("motor.listeye_geri_kondu", ad = name));
                    let _ = tx.send(Ev::SpotifyPlaylistEdited(uri, r.map_err(|e| format!("{e:#}")), None));
                });
            }
            Cmd::RemoveFromLocal(id, index) => {
                let items = self.db.playlist_tracks(id).unwrap_or_default();
                let removed = items.get(index).cloned();
                let order: Vec<usize> = (0..items.len()).filter(|&i| i != index).collect();
                // Ekranda gecikme olmasın: satır hemen kalkar, sonra DB'den tazelenir.
                if let Some(l) = self.st().lists.get_mut(&ListId::Local(id))
                    && l.tracks.len() == items.len()
                    && index < items.len()
                {
                    Arc::make_mut(&mut l.tracks).remove(index);
                }
                let r = self.db.reorder_playlist(id, &order);
                let ok = r.is_ok();
                self.local_changed(r, Some(id));
                if let (true, Some(track)) = (ok, removed) {
                    let name = self.st().list_name(&ListId::Local(id));
                    self.st().notify_action(ToastKind::Info, t!("motor.listeden_cikarildi", ad = name), t!("motor.geri_al"), ToastAction::LocalInsert { id, index, track });
                }
            }
            Cmd::InsertLocal { id, index, track } => {
                let r = self.db.insert_at(id, index, &track);
                self.local_changed(r, Some(id));
            }
            Cmd::MoveInLocal { id, from, to } => {
                let len = self.db.playlist_tracks(id).map(|t| t.len()).unwrap_or(0);
                if from < len && to < len && from != to {
                    let mut order: Vec<usize> = (0..len).collect();
                    let x = order.remove(from);
                    order.insert(to, x);
                    // Ekranda gecikme olmasın: listeyi hemen aynı sıraya getir, sonra DB'den tazele.
                    if let Some(l) = self.st().lists.get_mut(&ListId::Local(id))
                        && l.tracks.len() == len
                    {
                        let t = Arc::make_mut(&mut l.tracks).remove(from);
                        Arc::make_mut(&mut l.tracks).insert(to, t);
                    }
                    let r = self.db.reorder_playlist(id, &order);
                    self.local_changed(r, Some(id));
                }
            }
            Cmd::UpdateLocal { id, name, description } => {
                let r = self.db.update_playlist(id, &name, &description);
                self.local_changed(r, None);
            }
            Cmd::DuplicateLocal(id) => {
                let name = t!("motor.kopya", ad = self.st().list_name(&ListId::Local(id)));
                let r = self.db.duplicate_playlist(id, &name).map(|_| ());
                let ok = r.is_ok();
                self.local_changed(r, None);
                if ok {
                    self.st().notify(ToastKind::Success, t!("motor.liste_olusturuldu", ad = name));
                }
            }
            Cmd::DeleteLocal(id) => {
                let name = self.st().list_name(&ListId::Local(id));
                let r = self.db.delete_playlist(id);
                self.st().lists.remove(&ListId::Local(id));
                let ok = r.is_ok();
                self.local_changed(r, None);
                if ok {
                    self.st().notify(ToastKind::Info, t!("motor.liste_silindi", ad = name));
                }
            }
            Cmd::LoadFriends => {
                self.last_friends = Instant::now();
                let Some(sp) = self.spotify.clone() else { return };
                self.st().friends_loading = true;
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    match sp.friends().await {
                        Ok(f) => drop(tx.send(Ev::Friends(f))),
                        Err(e) => {
                            log::warn!("arkadaş etkinliği: {e:#}");
                            let _ = tx.send(Ev::FriendsFailed);
                        }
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
            Cmd::ToggleLike(t) => self.toggle_like(t),
            Cmd::StartRadio(seed) => self.start_radio(seed, false),
            Cmd::OpenStation(seed) => self.open_station(seed),
            Cmd::ScanLocal => self.scan_local(),
            Cmd::Recommend { seeds, purpose } => self.recommend(seeds, purpose),
            Cmd::BuildMixes(force) => self.build_mixes(force),
            Cmd::BuildStations => self.build_stations(),
            Cmd::HideTrack(t) => {
                let key = t.like_key();
                let playing_it = {
                    let mut st = self.st();
                    st.hidden.insert(key.clone());
                    let j = serde_json::to_string(&st.hidden).unwrap_or_default();
                    let _ = self.db.set("gizli_oneriler", &j);
                    // Radyo, karışım ve önerilerden de çıkar.
                    for (id, l) in st.lists.iter_mut() {
                        if matches!(id, ListId::Radio | ListId::Station | ListId::Mix(_)) && l.tracks.iter().any(|x| x.like_key() == key) {
                            Arc::make_mut(&mut l.tracks).retain(|x| x.like_key() != key);
                        }
                    }
                    for v in st.suggestions.values_mut() {
                        v.retain(|x| x.like_key() != key);
                    }
                    st.notify_keyed(ToastKind::Info, "gizle", t!("oneri.onerilmeyecek", ad = t.title));
                    st.queue.current().is_some_and(|c| c.like_key() == key) && matches!(st.context.as_ref().map(|c| &c.ctx), Some(Context::Radio(..)))
                };
                self.profile = None;
                if playing_it {
                    self.command(Cmd::Next);
                }
            }
            Cmd::SetPrivate(on) => {
                let mut st = self.st();
                st.private_session = on;
                st.notify_keyed(ToastKind::Info, "gizli", if on { t!("motor.gizli_acik") } else { t!("motor.gizli_kapandi") });
                drop(st);
                self.settings_dirty = Some(Instant::now());
            }
            Cmd::LoadArtist(key) => self.load_artist(key, false),
            Cmd::LoadDiscography(key) => self.load_discography(key),
            Cmd::LoadMe(range) => {
                let Some(sp) = self.spotify.clone() else {
                    if self.connecting(Source::Spotify) && !self.deferred.iter().any(|c| matches!(c, Cmd::LoadMe(r) if *r == range)) {
                        self.deferred.push(Cmd::LoadMe(range));
                    }
                    return;
                };
                let tx = self.tx.clone();
                let need_profile = self.st().me.is_none();
                tokio::spawn(async move {
                    if need_profile {
                        let _ = tx.send(Ev::Me(sp.my_profile().await.map_err(|e| format!("{e:#}"))));
                    }
                    let top = sp.top_content(&range).await.map_err(|e| format!("{e:#}"));
                    let _ = tx.send(Ev::Top(range, top));
                });
            }
            Cmd::LoadLibrary => {
                let Some(sp) = self.spotify.clone() else { return };
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    let albums = sp.saved_albums().await.map_err(|e| format!("{e:#}"));
                    let _ = tx.send(Ev::SavedAlbums(albums));
                    let artists = sp.followed_artists().await.map_err(|e| format!("{e:#}"));
                    let _ = tx.send(Ev::FollowedArtists(artists));
                });
            }
            Cmd::LoadAlbum { key, track } => self.load_album(key, track, false),
            Cmd::RetryPage(key) => {
                self.page_failed_at.remove(&key);
                self.st().pages_failed.remove(&key);
                if key.starts_with("spotify:page:") {
                    self.command(Cmd::LoadBrowsePage(key));
                } else if key.starts_with("spotify:album:") {
                    self.load_album(key, None, true);
                } else {
                    self.load_artist(key, true);
                }
            }
            Cmd::LoadBrowse => self.load_browse(),
            Cmd::LoadBrowsePage(uri) => {
                if self.spotify.is_none() && self.connecting(Source::Spotify) {
                    self.st().pages_loading.insert(uri.clone());
                    self.deferred.push(Cmd::LoadBrowsePage(uri));
                    return;
                }
                {
                    let mut st = self.st();
                    if st.browse_pages.contains_key(&uri) || !st.pages_loading.insert(uri.clone()) {
                        return;
                    }
                    st.pages_failed.remove(&uri);
                }
                let tx = self.tx.clone();
                let Some(sp) = self.spotify.clone() else {
                    let _ = tx.send(Ev::BrowsePage(uri, Err(t!("motor.spotify_bagli_degil").into())));
                    return;
                };
                tokio::spawn(async move {
                    let r = sp.browse_page(&uri).await.map_err(|e| format!("{e:#}"));
                    let _ = tx.send(Ev::BrowsePage(uri, r));
                });
            }
            Cmd::FollowArtist(key, follow) => {
                let Some(sp) = self.spotify.clone() else {
                    return self.st().error(t!("motor.spotify_bagli_degil"));
                };
                {
                    let mut st = self.st();
                    let r = st.artist_pages.get_mut(&key).map(|p| {
                        p.following = Some(follow);
                        ArtistRef { key: key.clone(), name: p.name.clone(), image: p.image.clone() }
                    });
                    if let Some(list) = st.followed_artists.as_mut() {
                        list.retain(|a| a.key != key);
                        if follow && let Some(r) = r {
                            list.insert(0, r);
                        }
                    }
                }
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    let r = sp.set_following(&key, follow).await.map_err(|e| format!("{e:#}"));
                    let _ = tx.send(Ev::Followed(key, follow, r));
                });
            }
            Cmd::SaveAlbum { key, uri, save } => {
                let Some(sp) = self.spotify.clone() else {
                    return self.st().error(t!("motor.spotify_bagli_degil"));
                };
                // İyimser: kütüphane listesi hemen güncellenir (hata gelirse geri alınır).
                {
                    let mut st = self.st();
                    let card = st.album_pages.get(&key).map(|p| AlbumCard {
                        source: Source::Spotify,
                        id: uri.clone(),
                        name: p.name.clone(),
                        year: p.year,
                        kind: p.kind,
                        image: p.image.clone(),
                        artist: p.artist.clone(),
                        artists: p.artists.clone(),
                        date: p.date.clone(),
                        tracks: Some(p.tracks.len() as u32),
                    });
                    if let Some(list) = st.saved_albums.as_mut() {
                        list.retain(|a| a.id != uri);
                        if save && let Some(c) = card {
                            list.insert(0, c);
                        }
                    }
                }
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    let r = sp.set_liked(&uri, save).await.map_err(|e| format!("{e:#}"));
                    let _ = tx.send(Ev::AlbumSaved(key, save, r));
                });
            }
            Cmd::NeedArtistImages(keys) => {
                for k in keys.into_iter().take(60) {
                    self.fetch_artist_image(k);
                }
            }
            Cmd::Shutdown(done) => {
                for i in 0..DECKS {
                    self.record_listened(i);
                }
                // Connect cihazı telefondaki listeden hemen düşsün.
                self.finish_remote_play();
                if let Some(c) = &self.connect {
                    let _ = c.spirc.shutdown();
                }
                self.save_queue();
                self.save_settings();
                let _ = done.send(());
            }
        }
    }

    /// Hesaptan çık: oturum kapanır, kayıtlı giriş silinir, o servisin beğenileri ve playlist'leri
    /// bu cihazdan kalkar (başka hesapla girilince karışmasın). Soundify playlist'leri ve geçmiş kalır.
    fn logout(&mut self, source: Source) {
        if source == Source::Local {
            return;
        }
        for i in 0..DECKS {
            if self.decks[i].source() == Some(source) {
                self.stop_deck(i);
            }
        }
        match source {
            Source::Spotify => {
                self.stop_connect();
                self.spotify = None;
                crate::spotify::forget_login();
                let _ = self.db.delete("liste:begeni:sp");
            }
            Source::SoundCloud => {
                self.soundcloud = None;
                crate::soundcloud::forget_token();
                let _ = self.db.delete("liste:begeni:sc");
            }
            Source::Local => {}
        }
        {
            let mut st = self.st();
            if source == Source::Spotify {
                st.spotify = Conn::LoggedOut;
                st.spotify_user = None;
                st.friends.clear();
                st.me = None;
                st.saved_albums = None;
                st.followed_artists = None;
            } else {
                st.soundcloud = Conn::LoggedOut;
                st.sc_user = None;
            }
            if source == Source::Spotify {
                let _ = self.db.delete("profil");
            }
            st.profile = match source {
                Source::Spotify => st.sc_user.clone(),
                Source::SoundCloud if matches!(st.spotify, Conn::Ready) => st.profile.clone(),
                Source::SoundCloud | Source::Local => None,
            };
            st.playlists.retain(|p| p.source != source);
            st.lists.remove(&ListId::Liked(source));
            if st.queue.current().is_some_and(|t| t.source == source) {
                st.playing = false;
                st.buffering = false;
            }
            st.notify(ToastKind::Info, t!("motor.cikis_yapildi", kaynak = source.label()));
        }
        self.rebuild_liked();
    }

    /// Boştayken kuyruğa eklenen parça hemen çalsın.
    fn start_if_idle(&mut self, idle: bool) {
        if idle && self.st().queue.advance(false).is_some() {
            self.play_current(0);
        }
        self.after_queue_change();
    }

    /// Kuyruk değişti: sıradaki SoundCloud parçası önden insin, kuyruk kısa süre sonra yazılsın.
    fn after_queue_change(&mut self) {
        self.queue_dirty = Some(Instant::now());
        self.maybe_prefetch();
    }

    fn toggle_like(&mut self, t: Track) {
        let connected = match t.source {
            Source::Spotify => self.spotify.is_some(),
            Source::SoundCloud => self.soundcloud.is_some(),
            Source::Local => return self.st().notify(ToastKind::Info, t!("yerel.begenilemez")),
        };
        if !connected {
            return self.st().error(t!("motor.begeni_bagli_degil", kaynak = t.source.label()));
        }
        let was = self.st().liked.contains(&t.like_key());
        self.set_like_state(&t, !was);
        self.likes_quiet.insert(t.source, Instant::now());
        let tx = self.tx.clone();
        let (sp, sc) = (self.spotify.clone(), self.soundcloud.clone());
        tokio::spawn(async move {
            let r = match t.source {
                Source::Spotify => sp.unwrap().set_liked(&t.id, !was).await,
                Source::SoundCloud => sc.unwrap().set_liked(&t.id, !was).await,
                Source::Local => Ok(()),
            };
            let _ = tx.send(match r {
                Ok(()) => Ev::LikeSaved(t, !was),
                Err(e) => Ev::LikeFailed(t, was, format!("{e:#}")),
            });
        });
    }

    /// Radyo: tohum parçaya benzer parçalarla yeni bağlam (öneri motoru: servisin benzerlik
    /// listesi + sanatçı ağı + dinleme alışkanlıkların). `autoplay`'de tohum tekrar çalmaz.
    fn start_radio(&mut self, seed: Track, autoplay: bool) {
        let name = if autoplay {
            t!("oneri.otomatik").to_string()
        } else if seed.is_loaded() {
            t!("oneri.parca_radyosu", ad = seed.title)
        } else {
            t!("oneri.radyo").to_string()
        };
        let ctx = PlayContext::new(Context::Radio(seed.source, seed.id.clone()), name);
        if !autoplay {
            self.st().notify_keyed(ToastKind::Info, "radyo", t!("oneri.hazirlaniyor", ad = ctx.name));
        }
        let purpose = RecPurpose::Radio { ctx: Box::new(ctx), seed: (!autoplay).then(|| Box::new(seed.clone())), play: true };
        self.recommend(vec![seed], purpose);
    }

    /// İstasyonu çalmadan hazırla (radyo sayfası): `ListId::Station`'a dolar.
    fn open_station(&mut self, seed: Track) {
        let name = if seed.is_loaded() { t!("oneri.parca_radyosu", ad = seed.title) } else { t!("oneri.radyo").to_string() };
        let ctx = PlayContext::new(Context::Radio(seed.source, seed.id.clone()), name);
        {
            let mut st = self.st();
            st.station = Some((ctx.clone(), seed.clone()));
            let l = st.lists.entry(ListId::Station).or_default();
            l.tracks = Arc::new(Vec::new());
            l.loading = true;
        }
        let purpose = RecPurpose::Radio { ctx: Box::new(ctx), seed: Some(Box::new(seed.clone())), play: false };
        self.recommend(vec![seed], purpose);
    }

    /// Öneri isteği: adayları arka planda topla, puanla, çeşitlendir.
    fn recommend(&mut self, seeds: Vec<Track>, purpose: RecPurpose) {
        let seeds: Vec<Track> = seeds.into_iter().filter(|t| !t.id.is_empty()).collect();
        if seeds.is_empty() {
            return;
        }
        // Tohumların servisi bağlanıyorsa bekle (sonuç eksik kalmasın).
        if seeds.iter().any(|t| self.connecting(t.source)) {
            self.deferred.push(Cmd::Recommend { seeds, purpose });
            return;
        }
        let (sp, sc) = (self.spotify.clone(), self.soundcloud.clone());
        if sp.is_none() && sc.is_none() {
            // Çevrimdışı: öneri bölümü sessizce boş kalır; radyo istendiyse söylenir.
            return match purpose {
                RecPurpose::Suggest(id) => {
                    let mut st = self.st();
                    st.suggesting.remove(&id);
                    st.suggestions.insert(id, Vec::new());
                }
                RecPurpose::Radio { .. } => self.st().error(t!("oneri.radyo_servis_gerek")),
            };
        }
        let (mode, n, radio_seeds, artist_seeds, related) = match &purpose {
            RecPurpose::Radio { .. } => (crate::recommend::Mode::Radio, 50, 2, 1, 4),
            RecPurpose::Suggest(id) => {
                self.st().suggesting.insert(id.clone());
                (crate::recommend::Mode::Discover, 20, 3, 2, 3)
            }
        };
        if matches!(purpose, RecPurpose::Radio { play: true, .. }) {
            self.rec_seq += 1;
        }
        let seq = self.rec_seq;
        let profile = self.profile();
        let pages = self.st().artist_pages.clone();
        let meta = self.meta.clone();
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let (cands, fetched, metas) = gather(sp, sc, &seeds, pages, meta, radio_seeds, artist_seeds, related).await;
            if !metas.is_empty() {
                let _ = tx.send(Ev::Meta(metas));
            }
            let out = crate::recommend::rank(cands, &seeds, &profile, mode, n);
            let r = if out.is_empty() { Err(t!("oneri.benzer_yok").to_string()) } else { Ok(out) };
            let _ = tx.send(Ev::Recommended(seq, purpose, r, fetched));
        });
    }

    /// Dinleme profili (iki dakikada bir yeniden kurulur): sevdiğin sanatçılar, atlamalar,
    /// oturum geçişleri, beğeniler ve gizlenenler.
    fn profile(&mut self) -> Arc<crate::recommend::Profile> {
        if let Some((at, p)) = &self.profile
            && at.elapsed() < Duration::from_secs(120)
        {
            return p.clone();
        }
        let mut p = crate::recommend::Profile::default();
        let mut raw: HashMap<String, f32> = HashMap::new();
        {
            let st = self.st();
            p.liked = st.liked.clone();
            p.hidden = st.hidden.clone();
            if let Some(l) = st.lists.get(&ListId::LikedAll) {
                for t in l.tracks.iter().filter(|t| t.is_loaded()) {
                    *raw.entry(t.artist_key()).or_default() += 1.0;
                }
            }
        }
        for (k, plays, skips) in self.db.artist_listening().unwrap_or_default() {
            *raw.entry(k.clone()).or_default() += 2.0 * plays as f32;
            if plays + skips >= 3 {
                p.skip_rate.insert(k, skips as f32 / (plays + skips) as f32);
            }
        }
        let max = raw.values().copied().fold(1.0, f32::max);
        p.affinity = raw.into_iter().map(|(k, v)| (k, (1.0 + v).ln() / (1.0 + max).ln())).collect();
        p.skipped = self.db.skipped_tracks().unwrap_or_default().into_iter().collect();
        p.transitions = self.db.transitions().unwrap_or_default().into_iter().map(|(a, b, n)| ((a, b), n)).collect();
        let p = Arc::new(p);
        self.profile = Some((Instant::now(), p.clone()));
        p
    }

    fn load_artist(&mut self, key: String, force: bool) {
        let src = if key.starts_with("sc-user:") { Source::SoundCloud } else { Source::Spotify };
        let ready = if src == Source::Spotify { self.spotify.is_some() } else { self.soundcloud.is_some() };
        if !ready && self.connecting(src) {
            self.st().pages_loading.insert(key.clone());
            self.deferred.push(Cmd::RetryPage(key));
            return;
        }
        // Daha önce açılmış sanatçı: diskteki sayfa hemen gösterilir, arkada tazelenir
        // (Spotify yoğunken sayfa saniyelerce boş/yarım kalıyordu).
        let mut refreshing = false;
        if !self.st().artist_pages.contains_key(&key)
            && let Some(p) = self.db.get(&format!("sanatci_sayfa:{key}")).ok().flatten().and_then(|j| serde_json::from_str::<ArtistPage>(&j).ok())
            && !p.name.is_empty()
        {
            let mut st = self.st();
            st.know(&p.playlists);
            st.artist_pages.insert(key.clone(), p);
            refreshing = true;
        }
        {
            let mut st = self.st();
            if (!refreshing && !force && st.artist_pages.contains_key(&key)) || st.pages_loading.contains(&key) {
                return;
            }
            // Başarısız olan kısa süre içinde tekrar istenmez (her karede istek yağmasın).
            if !force && self.page_failed_at.get(&key).is_some_and(|t| t.elapsed() < Duration::from_secs(30)) {
                return;
            }
            if !refreshing {
                st.pages_loading.insert(key.clone());
            }
            st.pages_failed.remove(&key);
        }
        let tx = self.tx.clone();
        let (sp, sc) = (self.spotify.clone(), self.soundcloud.clone());
        tokio::spawn(async move {
            // Süre sınırı: bayat oturumda (uykudan dönüş) librespot isteği hiç dönmeyebiliyor;
            // sayfa sonsuza dek "yükleniyor"da kalıyordu. Süre dolunca hata ve yeniden dene.
            let r = with_page_timeout(async {
                match (key.strip_prefix("sc-user:"), sp, sc) {
                    (Some(id), _, Some(sc)) => sc.artist_page(id).await,
                    (Some(_), _, None) => Err(anyhow::anyhow!(t!("motor.sc_bagli_degil"))),
                    (None, Some(sp), _) if key.starts_with("spotify:artist:") => sp.artist_page(&key).await,
                    (None, None, _) if key.starts_with("spotify:artist:") => Err(anyhow::anyhow!(t!("motor.spotify_bagli_degil"))),
                    _ => Err(anyhow::anyhow!(t!("motor.sanatci_sayfasi_yok"))),
                }
            })
            .await;
            let _ = tx.send(Ev::ArtistPage(key, r.map_err(|e| format!("{e:#}"))));
        });
    }

    fn load_discography(&mut self, key: String) {
        // Servis bağlanırken: bağlanınca yeniden.
        let src = if key.starts_with("sc-user:") { Source::SoundCloud } else { Source::Spotify };
        let ready = if src == Source::Spotify { self.spotify.is_some() } else { self.soundcloud.is_some() };
        if !ready && self.connecting(src) {
            self.st().discographies.entry(key.clone()).or_default().loading = true;
            if !self.deferred.iter().any(|c| matches!(c, Cmd::LoadDiscography(k) if *k == key)) {
                self.deferred.push(Cmd::LoadDiscography(key));
            }
            return;
        }
        {
            let mut st = self.st();
            let d = st.discographies.entry(key.clone()).or_default();
            if d.loading || (!d.items.is_empty() && d.error.is_none()) {
                return;
            }
            d.loading = true;
            d.error = None;
        }
        let tx = self.tx.clone();
        let (sp, sc) = (self.spotify.clone(), self.soundcloud.clone());
        tokio::spawn(async move {
            let r = with_page_timeout(async {
                match (key.strip_prefix("sc-user:"), sp, sc) {
                    (Some(id), _, Some(sc)) => sc.user_releases(id).await,
                    (None, Some(sp), _) if key.starts_with("spotify:artist:") => sp.discography(&key).await,
                    _ => Err(anyhow::anyhow!(t!("motor.servis_bagli_degil"))),
                }
            })
            .await;
            let _ = tx.send(Ev::Discography(key, r.map_err(|e| format!("{e:#}"))));
        });
    }

    fn load_album(&mut self, key: String, track: Option<String>, force: bool) {
        if self.spotify.is_none() && self.connecting(Source::Spotify) {
            self.st().pages_loading.insert(key.clone());
            self.deferred.push(Cmd::LoadAlbum { key, track });
            return;
        }
        {
            let mut st = self.st();
            if st.album_pages.contains_key(&key) || st.pages_loading.contains(&key) {
                return;
            }
            if !force && self.page_failed_at.get(&key).is_some_and(|t| t.elapsed() < Duration::from_secs(30)) {
                return;
            }
            st.pages_loading.insert(key.clone());
            st.pages_failed.remove(&key);
        }
        let tx = self.tx.clone();
        let Some(sp) = self.spotify.clone() else {
            let _ = tx.send(Ev::AlbumPage(key, Err(t!("motor.spotify_bagli_degil").into())));
            return;
        };
        tokio::spawn(async move {
            let r = with_page_timeout(async {
                let uri = match (&track, key.starts_with("spotify:album:")) {
                    (_, true) => key.clone(),
                    (Some(t), false) => sp.album_of_track(t).await?,
                    (None, false) => anyhow::bail!(t!("motor.album_bulunamadi")),
                };
                sp.album_page(&uri).await
            })
            .await;
            let _ = tx.send(Ev::AlbumPage(key, r.map_err(|e| format!("{e:#}"))));
        });
    }

    fn load_browse(&mut self) {
        if self.spotify.is_none() && self.connecting(Source::Spotify) {
            self.st().browse_loading = true;
            if !self.deferred.iter().any(|c| matches!(c, Cmd::LoadBrowse)) {
                self.deferred.push(Cmd::LoadBrowse);
            }
            return;
        }
        {
            let mut st = self.st();
            if st.browse_loading || (!st.browse.is_empty() && !st.sc_shelves.is_empty()) {
                return;
            }
            st.browse_loading = true;
        }
        // SoundCloud henüz bağlanıyorsa rafları bağlanınca tekrar iste.
        if self.soundcloud.is_none() && self.connecting(Source::SoundCloud) && !self.deferred.iter().any(|c| matches!(c, Cmd::LoadBrowse)) {
            self.deferred.push(Cmd::LoadBrowse);
        }
        let (sp, sc, tx) = (self.spotify.clone(), self.soundcloud.clone(), self.tx.clone());
        tokio::spawn(async move {
            let sp_fut = async {
                match sp {
                    Some(sp) => sp.browse_all().await.map_err(|e| format!("{e:#}")),
                    None => Err(t!("motor.spotify_bagli_degil").to_string()),
                }
            };
            let sc_fut = async {
                match sc {
                    Some(sc) => sc.shelves().await.unwrap_or_else(|e| {
                        log::warn!("SoundCloud rafları: {e:#}");
                        Vec::new()
                    }),
                    None => Vec::new(),
                }
            };
            let (cats, shelves) = tokio::join!(sp_fut, sc_fut);
            let _ = tx.send(Ev::Browse(cats, shelves));
        });
    }

    /// Çalma kaydının dinlenen süresini yaz (deste durmadan; kapanışta).
    fn record_listened(&mut self, i: usize) {
        let d = &mut self.decks[i];
        if let Some(id) = d.play_id {
            let listened = d.listened + d.resumed_at.map_or(Duration::ZERO, |t| t.elapsed());
            if let Err(e) = self.db.play_finished(id, listened.as_millis() as u64) {
                log::warn!("çalma kaydı güncellenemedi: {e:#}");
            }
        }
    }

    fn save_queue(&mut self) {
        self.queue_dirty = None;
        self.queue_saved_at = Instant::now();
        let saved = {
            let st = self.st();
            SavedQueue { queue: st.queue.snapshot(), context: st.context.clone(), position_ms: st.position_ms() }
        };
        if let Ok(json) = serde_json::to_string(&saved) {
            let _ = self.db.set("kuyruk", &json);
        }
    }

    /// Son oturumun kuyruğu: çalmadan, kaldığı konumda bekler.
    fn restore_queue(&mut self) {
        let Some(saved) = self.db.get("kuyruk").ok().flatten().and_then(|j| serde_json::from_str::<SavedQueue>(&j).ok()) else { return };
        let sc_meta = self.db.tracks_of(Source::SoundCloud).unwrap_or_default();
        let local_meta = self.db.tracks_of(Source::Local).unwrap_or_default();
        let meta = &self.meta;
        let resolve = |src: Source, id: String| {
            let m = match src {
                Source::Spotify => meta.get(&id),
                Source::SoundCloud => sc_meta.get(&id),
                Source::Local => local_meta.get(&id),
            };
            m.cloned().unwrap_or_else(|| Track::stub(src, id))
        };
        let mut st = self.st();
        st.queue.restore(saved.queue, resolve);
        st.context = saved.context;
        if st.queue.current().is_some() {
            st.set_position(saved.position_ms);
            drop(st);
            self.resume_ms = Some(saved.position_ms);
        }
    }

    /// Ana sayfadaki "son çalınanlar" kısayolları için bağlamlar.
    fn refresh_recent_contexts(&mut self) {
        let rows = self.db.recent_contexts(24).unwrap_or_default();
        let list: Vec<(PlayContext, Track)> = rows
            .into_iter()
            .filter_map(|(json, t, _)| {
                let ctx: PlayContext = serde_json::from_str(&json).ok()?;
                let keep = !matches!(ctx.ctx, Context::Tracks | Context::List(ListId::Search | ListId::Radio | ListId::Station | ListId::Recent | ListId::Top));
                keep.then(|| (ctx, if t.is_loaded() { t } else { self.meta.get(&t.id).cloned().unwrap_or(t) }))
            })
            .collect();
        self.st().recent_contexts = list;
    }

    fn load_profile(&self) {
        let Some(sp) = self.spotify.clone() else { return };
        let tx = self.tx.clone();
        tokio::spawn(async move {
            if let Ok((name, mut img)) = sp.profile().await {
                if let Some(url) = &img {
                    let get = async { reqwest::get(url).await.ok()?.bytes().await.ok() };
                    let bytes = tokio::time::timeout(std::time::Duration::from_secs(15), get).await.ok().flatten();
                    if bytes.is_some_and(|b| blank_image(&b)) {
                        img = None;
                    }
                }
                let _ = tx.send(Ev::Profile(name, img));
            }
        });
    }

    /// Çalan SoundCloud parçasının zamanlı sözleri ve sesi hazırsa sözleri sese eşle (sonuç
    /// sözlerin parmak iziyle kaydedilir; aynı sözler için bir kez).
    fn align_lyrics_auto(&mut self) {
        // Pencere görünmüyorken (tam ekran oyun) bütün şarkıyı çözüp sese eşlemek işlemciyi
        // yoruyor ve oyunda kare düşürüyordu; sözler zaten görünmüyor: görününce yapılır.
        if crate::ui::ds::background() >= 2 {
            self.align_deferred = true;
            return;
        }
        self.listen_auto();
        let id = match self.st().lyrics.as_ref() {
            Some((id, Ok(Some(l)))) if l.synced => id.clone(),
            _ => return,
        };
        self.align_lyrics(&id, None, false);
    }

    /// Zamansız sözlere kayıtlı (elle ya da sesten verilmiş) satır zamanlarını uygula.
    fn with_saved_timing(&self, id: &str, r: std::result::Result<Option<crate::model::Lyrics>, String>) -> std::result::Result<Option<crate::model::Lyrics>, String> {
        let Ok(Some(mut l)) = r else { return r };
        if l.synced {
            return Ok(Some(l));
        }
        let Some(saved) = self.db.get(&format!("soz_zaman:{id}")).ok().flatten().and_then(|v| serde_json::from_str::<SavedTiming>(&v).ok()) else { return Ok(Some(l)) };
        if saved.fp != text_fingerprint(&l.lines) || saved.times.len() != l.lines.len() {
            return Ok(Some(l));
        }
        for ((at, _), t) in l.lines.iter_mut().zip(&saved.times) {
            *at = *t;
        }
        l.synced = true;
        l.approx = saved.approx;
        Ok(Some(l))
    }

    /// Zamansız sözlere satır zamanları ver ve kaydet.
    fn time_lyrics(&mut self, id: &str, times: Vec<u64>, approx: bool) {
        let Some(l) = self.st().lyrics.as_ref().filter(|(i, _)| i == id).and_then(|(_, r)| r.as_ref().ok().cloned().flatten()) else { return };
        if times.len() != l.lines.len() {
            return;
        }
        let saved = SavedTiming { fp: text_fingerprint(&l.lines), times, approx };
        if let Ok(v) = serde_json::to_string(&saved) {
            let _ = self.db.set(&format!("soz_zaman:{id}"), &v);
        }
        // Bu sözler için önceki kaydırma/hız ayarı yeni zamanlara binmesin.
        let _ = self.db.delete(&format!("soz_kayma:{id}"));
        let _ = self.db.delete(&format!("soz_hiz:{id}"));
        let r = self.with_saved_timing(id, Ok(Some(l)));
        self.lyrics_cache.retain(|(i, _)| i != id);
        self.lyrics_cache.push_back((id.to_string(), r.clone()));
        self.st().lyrics = Some((id.to_string(), r));
        self.st().notify(ToastKind::Success, if approx { t!("sozler.sesten_zamanlandi") } else { t!("sozler.elle_zamanlandi") });
    }

    /// Zamansız sözleri sesteki vokal bölgelerine yay (çalan SoundCloud parçası, ses inmişse).
    fn auto_time_lyrics(&mut self, id: &str) {
        let Some(l) = self.st().lyrics.as_ref().filter(|(i, _)| i == id).and_then(|(_, r)| r.as_ref().ok().cloned().flatten()).filter(|l| !l.synced) else { return };
        if self.st().lyric_timing.as_deref() == Some(id) {
            return;
        }
        let env = self.lyr_env.as_ref().filter(|(i, _)| i == id).map(|(_, e)| e.clone());
        let data = match env {
            Some(_) => None,
            None => {
                let deck = &self.decks[self.cur];
                let mine = deck.track.as_ref().is_some_and(|t| t.id == id && t.source == Source::SoundCloud);
                match mine.then(|| deck.sc_whole()).flatten() {
                    Some(d) => Some(d),
                    None => {
                        self.st().notify(ToastKind::Info, t!("sozler.ses_bekleniyor_zaman"));
                        return;
                    }
                }
            }
        };
        self.st().lyric_timing = Some(id.to_string());
        let (tx, id, texts) = (self.tx.clone(), id.to_string(), l.lines.into_iter().map(|(_, s)| s).collect::<Vec<_>>());
        tokio::task::spawn_blocking(move || {
            let env = env.or_else(|| data.and_then(crate::lyralign::analyze).map(Arc::new));
            let times = env.as_ref().and_then(|e| crate::lyralign::spread(e, &texts));
            let _ = tx.send(Ev::LyricsTimed(id, times));
        });
    }

    fn align_lyrics(&mut self, id: &str, anchor: Option<(u64, u64)>, force: bool) {
        use crate::lyralign::{Auto, AutoState};
        let Some(l) = self.st().lyrics.as_ref().filter(|(i, _)| i == id).and_then(|(_, r)| r.as_ref().ok().cloned().flatten()).filter(|l| l.synced) else { return };
        let fp = crate::lyralign::fingerprint(&l.lines);
        if self.lyr_aligning.as_ref().is_some_and(|(i, f, a)| i == id && *f == fp && *a == anchor) {
            return;
        }
        if anchor.is_none() && !force {
            if self.st().lyric_align.as_ref().is_some_and(|(i, a)| i == id && a.fp == fp && a.anchor.is_none()) {
                return;
            }
            if let Some(saved) = self.db.get(&format!("soz_oto:{id}")).ok().flatten().and_then(|v| Auto::decode(&v)).filter(|a| a.fp == fp) {
                self.st().lyric_align = Some((id.to_string(), saved));
                return;
            }
        }
        let env = self.lyr_env.as_ref().filter(|(i, _)| i == id).map(|(_, e)| e.clone());
        let data = match env {
            Some(_) => None,
            None => {
                let deck = &self.decks[self.cur];
                let mine = deck.track.as_ref().is_some_and(|t| t.id == id && t.source == Source::SoundCloud);
                // Ses henüz inmediyse inince yeniden denenir.
                let Some(d) = mine.then(|| deck.sc_whole()).flatten() else { return };
                Some(d)
            }
        };
        self.lyr_aligning = Some((id.to_string(), fp, anchor));
        self.st().lyric_align = Some((id.to_string(), Auto { fp, anchor, state: AutoState::Working }));
        let (tx, id, lines, span) = (self.tx.clone(), id.to_string(), l.lines, l.span_ms);
        tokio::task::spawn_blocking(move || {
            let env = env.or_else(|| data.and_then(crate::lyralign::analyze).map(Arc::new));
            let fit = env.as_ref().and_then(|e| match anchor {
                Some(a) => crate::lyralign::fit_anchored(e, &lines, span, a),
                None => crate::lyralign::fit(e, &lines, span),
            });
            let _ = tx.send(Ev::LyricAlign { id, fp, anchor, fit, env });
        });
    }

    fn lyric_aligned(&mut self, id: String, fp: u64, anchor: Option<(u64, u64)>, fit: Option<crate::lyralign::Fit>, env: Option<Arc<crate::lyralign::Envelope>>) {
        use crate::lyralign::{Auto, AutoState};
        if self.lyr_aligning.as_ref().is_some_and(|(i, f, a)| *i == id && *f == fp && *a == anchor) {
            self.lyr_aligning = None;
        }
        if let Some(e) = env {
            self.lyr_env = Some((id.clone(), e));
        }
        let state = match fit {
            Some(f) if if anchor.is_some() { f.reliable_anchored() } else { f.reliable() } => AutoState::Done(f),
            Some(f) => AutoState::Unsure(f),
            None => AutoState::Failed,
        };
        log::info!("söz eşleme {id} ({}): {state:?}", if anchor.is_some() { "dokunuşlu" } else { "otomatik" });
        let auto = Auto { fp, anchor, state };
        if let Some(v) = auto.encode() {
            let _ = self.db.set(&format!("soz_oto:{id}"), &v);
        }
        let mut st = self.st();
        let current = st.lyrics.as_ref().is_some_and(|(i, r)| *i == id && r.as_ref().ok().and_then(|l| l.as_ref()).is_some_and(|l| crate::lyralign::fingerprint(&l.lines) == fp));
        if current {
            st.lyric_align = Some((id, auto));
        }
    }

    /// Dışarıda (servisin kendi uygulamasında) yapılan beğeni değişikliklerini yakala: iki
    /// servisin en yeni beğenileri ucuzca yoklanır, listenin başı tutmazsa liste baştan yüklenir.
    fn check_likes(&mut self) {
        self.likes_checked_at = Instant::now();
        if !self.online {
            return;
        }
        let busy = |s: &Self, src| s.st().lists.get(&ListId::Liked(src)).is_none_or(|l| l.loading);
        if let Some(sp) = self.spotify.clone().filter(|_| !busy(self, Source::Spotify)) {
            let tx = self.tx.clone();
            tokio::spawn(async move {
                match sp.liked_head(LIKES_PAGE).await {
                    Ok((ids, all)) => drop(tx.send(Ev::LikesHead(Source::Spotify, ids, all))),
                    Err(e) => log::debug!("Spotify beğeni yoklaması: {e:#}"),
                }
            });
        }
        if let Some(sc) = self.soundcloud.clone().filter(|_| !busy(self, Source::SoundCloud)) {
            let tx = self.tx.clone();
            tokio::spawn(async move {
                match sc.liked_head(LIKES_PAGE).await {
                    Ok((ids, all)) => drop(tx.send(Ev::LikesHead(Source::SoundCloud, ids, all))),
                    Err(e) => log::debug!("SoundCloud beğeni yoklaması: {e:#}"),
                }
            });
        }
    }

    fn likes_head(&mut self, src: Source, head: Vec<String>, complete: bool) {
        let id = ListId::Liked(src);
        let changed = self.st().lists.get(&id).is_some_and(|l| !l.loading && likes_head_changed(&l.tracks, &head, complete));
        let quiet = self.likes_quiet.get(&src).is_some_and(|t| t.elapsed() < Duration::from_secs(90));
        if changed && !quiet {
            log::info!("{} beğenileri dışarıda değişmiş: liste yenileniyor", src.label());
            self.likes_quiet.insert(src, Instant::now());
            self.load_list(id);
        }
    }

    /// Sesten söz: model hazırsa ve ayar açıksa çalan SoundCloud parçasını dinle (döküm
    /// kayıtlıysa yalnız uygulanır).
    fn listen_auto(&mut self) {
        let (id, go) = {
            let st = self.st();
            let Some((id, _)) = st.lyrics.as_ref() else { return };
            (id.clone(), st.listen.model == crate::transcribe::ModelState::Ready && st.listen.auto)
        };
        if go {
            self.listen(&id, false);
        }
    }

    /// Çalan SoundCloud parçasını dinle. Döküm kayıtlıysa yeniden hesaplanmaz, sözlere uygulanır.
    /// Ses henüz inmediyse inince (`align_lyrics_auto` üzerinden) sürer. `asked`: kullanıcı istedi.
    fn listen(&mut self, id: &str, asked: bool) {
        self.listen_as(id, asked, true);
    }

    /// `guided`: bulunan sözler dinlemeye yol gösterir (hafif modelle eşleme). Yanlış sözler
    /// yakalanınca büyük modelle yönlendirmesiz yeniden dinlenir (sözleri o yazar).
    fn listen_as(&mut self, id: &str, asked: bool, guided: bool) {
        use crate::transcribe::{Job, Transcript};
        let deck = &self.decks[self.cur];
        if !deck.track.as_ref().is_some_and(|t| t.id == id && matches!(t.source, Source::SoundCloud | Source::Local)) {
            return;
        }
        let local = deck.track.as_ref().is_some_and(|t| t.source == Source::Local);
        // Kayıtlı döküm: önce yönlendirmesiz (sesin kendisi), sonra yönlendirmeli.
        let cached = |k: &str| self.db.get(&format!("{k}:{id}")).ok().flatten().and_then(|v| serde_json::from_str::<Transcript>(&v).ok());
        if let Some(tr) = cached("dokum").or_else(|| cached("dokum-eslem").filter(|_| guided)) {
            return self.listened(id.to_string(), Ok(tr), false);
        }
        // Pencere arkada ya da tam ekran oyun açık: otomatik döküm işlemciyi ve belleği oyundan
        // çalmasın; uygulama öne gelince (`Cmd::SyncLikes`) kaldığı yerden denenir. Elle istek hep çalışır.
        if !asked
            && crate::ui::ds::background() >= 1
            && self.db.get("dokum_bosta").ok().flatten().as_deref() != Some("0")
        {
            self.st().listen.job = Some((id.to_string(), crate::transcribe::Job::Waiting));
            return;
        }
        if self.st().listen.model != crate::transcribe::ModelState::Ready {
            return;
        }
        match &self.listening {
            Some((i, _)) if i == id => return,
            // Başka parça dinleniyor (geçildi): o durur, bu sıraya girer.
            Some((_, cancel)) => {
                cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                self.listen_next = Some(id.to_string());
                return;
            }
            None => {}
        }
        // Daha önce denendi ve olmadı: kullanıcı istemedikçe yeniden uğraşma.
        if !asked && self.st().listen.job.as_ref().is_some_and(|(i, j)| i == id && matches!(j, Job::Failed(_))) {
            return;
        }
        // Ses: SoundCloud'da inen tampon; yerel dosyada dosyanın kendisi (çözmeyi dinleyici yapar).
        let data = if local {
            match std::fs::read(id) {
                Ok(d) => Arc::new(d),
                Err(e) => {
                    log::warn!("sesten söz: yerel dosya okunamadı: {e}");
                    return;
                }
            }
        } else if let Some(d) = deck.sc_whole() {
            d
        } else {
            self.st().listen.job = Some((id.to_string(), Job::Waiting));
            return;
        };
        // Bulunan sözler dinlemeye yol gösterir (hafif model yeter); yoksa sözler yazılacak.
        let guide = self.st().lyrics.as_ref().filter(|(i, _)| i == id && guided).and_then(|(_, r)| r.as_ref().ok().cloned().flatten()).filter(|l| !l.heard && !l.lines.is_empty()).map(|l| crate::transcribe::Guide { lines: l.lines, synced: l.synced });
        let Some(model) = crate::transcribe::pick(guide.is_some()) else { return };
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.listening = Some((id.to_string(), cancel.clone()));
        self.st().listen.job = Some((id.to_string(), Job::Working(0)));
        let (tx, id) = (self.tx.clone(), id.to_string());
        log::info!("sesten söz: {id} dinleniyor");
        let spawned = std::thread::Builder::new().name("sesten-soz".into()).spawn(move || {
            let t0 = Instant::now();
            let progress = {
                let (tx, id) = (tx.clone(), id.clone());
                move |p: i32| drop(tx.send(Ev::ListenProgress(id.clone(), p)))
            };
            // Yazıya dökme eklentinin yardımcı programında: modelin belleği orada, bitince bırakılır.
            let result = crate::transcribe::listen(&data, &model, guide.as_ref(), progress, cancel).map_err(|e| format!("{e:#}"));
            log::info!("sesten söz: {id} {:.1} sn", t0.elapsed().as_secs_f32());
            let _ = tx.send(Ev::Listened { id, result });
        });
        if let Err(e) = spawned {
            self.listening = None;
            self.st().listen.job = Some((self.decks[self.cur].track.as_ref().map(|t| t.id.clone()).unwrap_or_default(), Job::Failed(e.to_string())));
        }
    }

    /// Döküm geldi (ya da kayıttan): sözlere uygula — sese eşle, yoksa yaz, yanlışsa değiştir.
    fn listened(&mut self, id: String, result: std::result::Result<crate::transcribe::Transcript, String>, fresh: bool) {
        use crate::transcribe::Job;
        if fresh && self.listening.as_ref().is_some_and(|(i, _)| *i == id) {
            self.listening = None;
        }
        let tr = match result {
            Ok(tr) => tr,
            Err(e) => {
                if e.contains("iptal") {
                    // Parça geçildi: sıradaki istek varsa o dinlensin.
                    self.st().listen.job = None;
                } else {
                    log::warn!("sesten söz ({id}): {e}");
                    self.st().listen.job = Some((id, Job::Failed(e)));
                }
                if let Some(next) = self.listen_next.take() {
                    self.listen(&next, false);
                }
                return;
            }
        };
        if fresh && let Ok(v) = serde_json::to_string(&tr) {
            let _ = self.db.set(&format!("{}:{id}", if tr.guided { "dokum-eslem" } else { "dokum" }), &v);
        }
        let chosen = self.db.get(&format!("soz_kaynak:{id}")).ok().flatten();
        let mut st = self.st();
        // Sözler başka parçaya geçtiyse döküm kayıtta kalır, sonra uygulanır.
        let Some(current) = st.lyrics.as_ref().filter(|(i, _)| *i == id).map(|(_, r)| r.as_ref().ok().cloned().flatten()) else {
            drop(st);
            if let Some(next) = self.listen_next.take() {
                self.listen(&next, false);
            }
            return;
        };
        let user_chose = current.as_ref().is_some_and(|l| chosen.as_deref() == Some(l.provider.as_str()));
        let (effect, new) = crate::transcribe::merge(current.as_ref(), &tr, user_chose);
        // Sözler başka şarkınınki çıktı ve büyük model kurulu: sözleri o yazsın (yönlendirmesiz).
        if effect == crate::transcribe::Effect::Replaced && tr.guided && crate::transcribe::has(&crate::transcribe::MODEL) {
            drop(st);
            log::info!("sesten söz {id}: sözler yanlış, büyük modelle yeniden dinleniyor");
            self.listen_as(&id, true, false);
            return;
        }
        if fresh || new.is_some() {
            log::info!("sesten söz {id}: {effect:?} ({} kelime, dil {})", tr.words.len(), tr.lang);
        }
        st.listen.job = Some((id.clone(), Job::Done(effect)));
        if let Some(n) = new {
            let r = Ok(Some(n));
            st.lyrics = Some((id.clone(), r.clone()));
            drop(st);
            self.lyrics_cache.retain(|(i, _)| *i != id);
            self.lyrics_cache.push_back((id, r));
            if self.lyrics_cache.len() > 12 {
                self.lyrics_cache.pop_front();
            }
        } else {
            drop(st);
        }
        if let Some(next) = self.listen_next.take() {
            self.listen(&next, false);
        }
    }

    fn download_whisper(&mut self, full: bool) {
        use crate::transcribe::ModelState;
        let ready = matches!(self.st().listen.model, ModelState::Ready);
        let have = if full { self.st().listen.full } else { self.st().listen.light };
        if !crate::transcribe::available() || matches!(self.st().listen.model, ModelState::Downloading(_)) || (ready && have) {
            return;
        }
        self.st().listen.model = ModelState::Downloading(0.0);
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.whisper_dl = Some(cancel.clone());
        let (tx, http) = (self.tx.clone(), self.http.clone());
        tokio::spawn(async move {
            let mut last = -1i32;
            let progress = {
                let tx = tx.clone();
                move |f: f32| {
                    let pct = (f * 100.0) as i32;
                    if pct != last {
                        last = pct;
                        let _ = tx.send(Ev::WhisperProgress(f));
                    }
                }
            };
            let r = crate::transcribe::install(&http, full, progress, cancel).await.map_err(|e| format!("{e:#}"));
            let _ = tx.send(Ev::WhisperDownloaded(r));
        });
    }

    fn whisper_downloaded(&mut self, r: std::result::Result<(), String>) {
        use crate::transcribe::ModelState;
        self.whisper_dl = None;
        match r {
            Ok(()) => {
                log::info!("sesten söz eklentisi kuruldu");
                {
                    let mut st = self.st();
                    st.listen.model = ModelState::Ready;
                    st.listen.full = crate::transcribe::has(&crate::transcribe::MODEL);
                    st.listen.light = crate::transcribe::has(&crate::transcribe::LIGHT);
                }
                self.listen_auto();
            }
            Err(e) if e.contains("iptal") => self.st().listen.model = if crate::transcribe::addon_ready() { ModelState::Ready } else { ModelState::Missing },
            Err(e) => {
                log::warn!("sesten söz modeli inemedi: {e}");
                self.st().listen.model = ModelState::Failed(e);
            }
        }
    }

    /// SoundCloud parçalarının düzelen sanatçısı: kayıt, listeler, kuyruk ve desteler.
    /// Kullanıcının yerel dosya düzenlemesini (kv `yerel_duzen:<yol>`) parçaya uygula.
    fn apply_local_override(&self, t: &mut Track) {
        let Some(j) = self.db.get(&format!("yerel_duzen:{}", t.id)).ok().flatten() else { return };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&j) else { return };
        let s = |k: &str| v[k].as_str().map(str::trim).filter(|x| !x.is_empty()).map(String::from);
        if let Some(x) = s("baslik") {
            t.title = x;
        }
        if let Some(x) = s("sanatci") {
            t.artist = x;
            t.artists = String::new();
        }
        if let Some(x) = s("album") {
            t.album = x;
        }
        if let Some(x) = s("kapak") {
            t.artwork = Some(x);
        }
    }

    fn retag(&mut self, fixed: Vec<Track>) {
        if fixed.is_empty() {
            return;
        }
        if let Err(e) = self.db.upsert_tracks(&fixed) {
            log::warn!("sanatçı düzeltmesi kaydedilemedi: {e:#}");
        }
        let by_id: HashMap<&str, &Track> = fixed.iter().map(|t| (t.id.as_str(), t)).collect();
        let hit = |t: &Track| matches!(t.source, Source::SoundCloud | Source::Local) && by_id.contains_key(t.id.as_str());
        let mut st = self.st();
        for list in st.lists.values_mut() {
            if !list.tracks.iter().any(hit) {
                continue;
            }
            for slot in Arc::make_mut(&mut list.tracks).iter_mut().filter(|s| hit(s)) {
                let added = slot.added_at;
                *slot = (*by_id[slot.id.as_str()]).clone();
                slot.added_at = added;
            }
        }
        for t in &fixed {
            st.queue.fill_meta(t);
        }
        drop(st);
        for d in self.decks.iter_mut() {
            if let Some(slot) = d.track.as_mut().filter(|s| hit(s)) {
                *slot = (*by_id[slot.id.as_str()]).clone();
            }
        }
    }

    /// Yeni gelen SoundCloud listesinde sanatçıları düzelt: hayran hesabının sanatçısı ve
    /// Spotify kataloğunda (daha önce) bulunanlar.
    fn fix_sc_artists(&self, tracks: &mut [Track]) {
        for t in tracks.iter_mut().filter(|t| t.source == Source::SoundCloud) {
            if let Some(n) = crate::attribution::fix_by_uploader(t) {
                *t = n;
            }
            if let Some(Some(m)) = crate::catalog::cached(&self.db, &t.id)
                && let Some(n) = crate::catalog::corrected(t, &m)
            {
                *t = n;
            }
        }
    }

    /// Geçici hatayla düşen bağlantıyı sonra yeniden dene: 5 sn, 10, 20… en çok 2 dk arayla.
    fn schedule_reconnect(&mut self, src: Source) {
        let n = self.conn_retry.get(&src).map_or(0, |r| r.1) + 1;
        let wait = Duration::from_secs((5u64 << (n - 1).min(5)).min(120));
        self.conn_retry.insert(src, (Instant::now() + wait, n));
    }

    fn retry_connections(&mut self) {
        let due: Vec<Source> = self.conn_retry.iter().filter(|(_, (at, _))| Instant::now() >= *at).map(|(s, _)| *s).collect();
        for src in due {
            let failed = {
                let st = self.st();
                matches!(if src == Source::Spotify { &st.spotify } else { &st.soundcloud }, Conn::Failed(_))
            };
            if !failed || !self.online {
                if !failed {
                    self.conn_retry.remove(&src);
                }
                continue;
            }
            // Bir sonraki deneme zamanı hata gelince yeniden kurulur; bu arada yinelenmesin.
            if let Some(r) = self.conn_retry.get_mut(&src) {
                r.0 = Instant::now() + Duration::from_secs(3600);
            }
            log::info!("{} yeniden bağlanıyor", src.label());
            self.connect(src);
        }
    }

    /// Beğeni kümesini ve beğenilenler listesini (iyimser olarak) günceller.
    fn set_like_state(&mut self, t: &Track, liked: bool) {
        {
            let mut st = self.st();
            let list = st.lists.entry(ListId::Liked(t.source)).or_default();
            Arc::make_mut(&mut list.tracks).retain(|x| x.key() != t.key());
            if liked {
                let mut t = t.clone();
                t.added_at = Some(chrono::Utc::now().timestamp_millis());
                Arc::make_mut(&mut list.tracks).insert(0, t);
            }
        }
        self.rebuild_liked();
    }

    /// Beğeni listelerini ve playlist'leri son oturumdaki haliyle yükler; servis bağlanınca taze
    /// liste istenir ve yerine geçer. Bir şey yüklendiyse true.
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
            // `loading` kapalı: açık kalırsa `load_list` istek sürüyor sanıp taze listeyi hiç
            // istemiyordu (dışarıda yapılan beğeniler hiç gelmiyordu).
            st.lists.insert(ListId::Liked(source), ListState { tracks: Arc::new(tracks), loading: false, error: None });
            any = true;
        }
        if let Some(mut pls) = self.db.get("liste:playlistler").ok().flatten().and_then(|j| serde_json::from_str::<Vec<PlaylistInfo>>(&j).ok()) {
            // Eski önbelleklerde aynı playlist iki kez yazılı olabilir.
            dedupe_playlists(&mut pls);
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

    /// Beğeni kümesi ve iki servisin birleşik beğeni listesi (en yeni önce).
    fn rebuild_liked(&mut self) {
        let mut st = self.st();
        let lists: Vec<&ListState> = [Source::Spotify, Source::SoundCloud].iter().filter_map(|s| st.lists.get(&ListId::Liked(*s))).collect();
        let keys: HashSet<String> = lists.iter().flat_map(|l| l.tracks.iter().map(|t| t.like_key())).collect();
        let loading = lists.iter().any(|l| l.loading);
        let error = lists.iter().find_map(|l| l.error.clone());
        let all = merge_liked(lists.iter().map(|l| l.tracks.as_slice()).collect());
        st.liked = keys;
        st.lists.insert(ListId::LikedAll, ListState { tracks: Arc::new(all), loading, error });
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
        list.truncate(60);
        // İlk 16'nın portresi hemen (ana sayfa); kalanı Sanatçılar sayfası görünce ister.
        for a in list.iter().take(16).filter(|a| a.image.is_none()) {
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
            let Some(sp) = self.spotify.clone() else {
                // Bağlanınca yeniden denensin (yoksa bu oturumda bir daha istenmez).
                self.artist_img_inflight.remove(&key);
                if self.connecting(Source::Spotify) {
                    self.deferred.push(Cmd::NeedArtistImages(vec![key]));
                }
                return;
            };
            tokio::spawn(async move {
                if let Some(url) = sp.artist_image(&uri).await {
                    let _ = tx.send(Ev::ArtistImage(key, url));
                }
            });
        } else if let Some(uid) = key.strip_prefix("sc-user:").map(String::from) {
            let Some(sc) = self.soundcloud.clone() else {
                self.artist_img_inflight.remove(&key);
                if self.connecting(Source::SoundCloud) {
                    self.deferred.push(Cmd::NeedArtistImages(vec![key]));
                }
                return;
            };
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
            self.st().error(t!("motor.playlist_kaydedilemedi", e = format!("{e:#}")));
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
            Source::Local => {}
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
        let meta = self.meta.clone();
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
            ListId::LikedAll => {
                // Birleşik liste iki servisin listelerinden kurulur.
                self.st().lists.entry(ListId::LikedAll).or_default().loading = false;
                for src in [Source::Spotify, Source::SoundCloud] {
                    let have = self.st().lists.get(&ListId::Liked(src)).is_some_and(|l| !l.tracks.is_empty() || l.loading);
                    if !have {
                        self.load_list(ListId::Liked(src));
                    }
                }
                self.rebuild_liked();
            }
            ListId::Chart(kind, genre) => {
                let Some(sc) = self.soundcloud.clone() else { return self.list_not_ready(id) };
                let (kind, genre, id2) = (kind.clone(), genre.clone(), id.clone());
                tokio::spawn(async move {
                    let r = sc.chart(&kind, &genre).await;
                    let _ = tx.send(Ev::List(id2, r));
                });
            }
            ListId::ArtistTracks(key) | ListId::ArtistReposts(key) => {
                let Some(sc) = self.soundcloud.clone() else { return self.list_not_ready(id) };
                let Some(uid) = key.strip_prefix("sc-user:").map(String::from) else {
                    self.st().lists.entry(id).or_default().loading = false;
                    return;
                };
                let id2 = id.clone();
                tokio::spawn(async move {
                    let r = if matches!(id2, ListId::ArtistTracks(_)) { sc.user_tracks(&uid).await } else { sc.user_reposts(&uid).await };
                    let _ = tx.send(Ev::List(id2, r));
                });
            }
            ListId::Show(uri) => {
                let Some(sp) = self.spotify.clone() else { return self.list_not_ready(id) };
                let (id2, uri) = (id.clone(), uri.clone());
                tokio::spawn(async move {
                    match sp.show_page(&uri).await {
                        Ok(page) => {
                            let eps = page.episodes.clone();
                            let _ = tx.send(Ev::ShowPage(uri, Box::new(page)));
                            let _ = tx.send(Ev::List(id2, Ok(eps)));
                        }
                        Err(e) => drop(tx.send(Ev::List(id2, Err(e)))),
                    }
                });
            }
            ListId::Episodes => {
                let Some(sp) = self.spotify.clone() else { return self.list_not_ready(id) };
                let id2 = id.clone();
                tokio::spawn(async move {
                    let _ = tx.send(Ev::List(id2, sp.saved_episodes().await));
                });
            }
            ListId::Search | ListId::Find(_) | ListId::Radio | ListId::Station | ListId::Mix(_) | ListId::Liked(Source::Local) | ListId::Playlist(Source::Local, _) => self.st().lists.entry(id).or_default().loading = false,
            ListId::LocalFiles => {
                self.st().lists.entry(id).or_default().loading = false;
                self.scan_local();
            }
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
        l.error = Some(t!("motor.servis_henuz_baglanmadi").into());
    }

    fn rank_search(&self, query: &crate::search::Query, catalog: &[Track], artists: &[ArtistRef]) -> Vec<Track> {
        // The renderer also needs the state mutex. Only snapshot the Arc under the lock.
        let liked = self.st().lists.get(&ListId::LikedAll).map(|l| l.tracks.clone()).unwrap_or_default();
        let saved: Vec<_> = self.search_saved.iter().map(|t| {
            if t.source == Source::Spotify { self.meta.get(&t.id).unwrap_or(t) } else { t }
        }).collect();
        let mut ranked = query.ranked_tracks_ref(catalog, liked.as_slice(), &saved, artists);
        if !self.search_lyrics.is_empty() {
            // Uzun (cümle gibi) aramada söz eşleşmeleri öne, kısa aramada başlık eşleşmelerinin ardına.
            let words = self.st().search.query.split_whitespace().count();
            let have: HashSet<_> = ranked.iter().map(Track::key).collect();
            let extra: Vec<Track> = self.search_lyrics.iter().filter(|t| !have.contains(&t.key())).cloned().collect();
            if words >= 4 || ranked.len() < 3 {
                ranked.splice(0..0, extra);
            } else {
                ranked.extend(extra);
            }
        }
        ranked
    }

    fn rerank_search(&mut self) {
        let (query, artists) = {
            let st = self.st();
            if st.search_loading || st.search.query.is_empty() || !st.lists.contains_key(&ListId::Search) {
                return;
            }
            (st.search.query.clone(), st.search.artists.clone())
        };
        let tracks = self.rank_search(&crate::search::Query::new(&query), &self.search_catalog, &artists);
        self.st().lists.entry(ListId::Search).or_default().tracks = Arc::new(tracks);
    }

    fn schedule_search_rerank(&mut self) {
        if self.search_rerank_pending || self.st().search.query.is_empty() {
            return;
        }
        // One publish for a burst of playlist pages / metadata, instead of a full sort per event.
        self.search_rerank_pending = true;
        let tx = self.tx.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(180)).await;
            let _ = tx.send(Ev::SearchRerank);
        });
    }

    /// İki servis ve beğenilerde aynı anda arar. Geç gelen eski arama yenisini ezmez.
    fn search(&mut self, q: String) {
        let q = q.trim().to_string();
        if q.is_empty() {
            return;
        }
        log::debug!("arama: {q:?}");
        self.search_seq += 1;
        let seq = self.search_seq;
        self.search_catalog.clear();
        self.search_lyrics.clear();
        {
            let mut st = self.st();
            st.search_loading = true;
            st.search = SearchResults { query: q.clone(), ..Default::default() };
            let l = st.lists.entry(ListId::Search).or_default();
            l.tracks = Arc::new(Vec::new());
            l.loading = true;
            l.error = None;
        }
        let (sp, sc, tx) = (self.spotify.clone(), self.soundcloud.clone(), self.tx.clone());
        let (spotify_likes, loaded, unopened, local_ids, spotify_list_known) = {
            let st = self.st();
            let spotify_likes = st.lists.get(&ListId::Liked(Source::Spotify)).map(|l| l.tracks.clone());
            let mut loaded = Vec::new();
            let mut unopened = Vec::new();
            for p in &st.playlists {
                if let Some(l) = st.lists.get(&ListId::Playlist(p.source, p.id.clone()))
                    && l.error.is_none() && !l.loading
                {
                    loaded.push(l.tracks.clone());
                    if p.source == Source::Spotify && (l.tracks.len() < p.len as usize || p.len == 0 && !l.tracks.is_empty()) {
                        unopened.push(p.id.clone());
                    }
                } else if p.source == Source::Spotify {
                    unopened.push(p.id.clone());
                }
            }
            let local_ids = st.local_playlists.iter().map(|p| p.id).collect::<Vec<_>>();
            (spotify_likes, loaded, unopened, local_ids, st.playlists.iter().any(|p| p.source == Source::Spotify))
        };
        let mut seen = HashSet::new();
        self.search_saved = local_ids.into_iter().flat_map(|id| self.db.playlist_tracks(id).unwrap_or_default())
            .chain(loaded.iter().flat_map(|ts| ts.iter().cloned()))
            .filter(|t| seen.insert((t.source, t.id.clone()))).collect();
        let mut search_saved: HashSet<String> = self.search_saved.iter()
            .filter(|t| !t.is_loaded() && t.source == Source::Spotify && !self.meta.contains_key(&t.id))
            .map(|t| t.id.clone()).collect();
        // The playlist worker needs IDs, not a strong reference to the whole metadata cache.
        let known_ids: HashSet<_> = if unopened.is_empty() && spotify_list_known {
            HashSet::new()
        } else {
            self.meta.keys().cloned().collect()
        };
        if let Some(task) = self.search_task.take() {
            task.abort();
        }
        if let Some(task) = self.lyric_search_task.take() {
            task.abort();
        }
        if q.split_whitespace().count() >= 3 {
            let (http, sp, tx, q) = (self.http.clone(), self.spotify.clone(), self.tx.clone(), q.clone());
            let liked: Vec<Track> = self.st().lists.get(&ListId::LikedAll).map(|l| l.tracks.iter().filter(|t| t.is_loaded()).cloned().collect()).unwrap_or_default();
            // Önce kendi kütüphanen: daha önce çekilip kaydedilmiş sözlerde ara (ağ gerekmez).
            let mut local: Vec<Track> = Vec::new();
            {
                let query = crate::search::Query::new(&q);
                let probe = q.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
                    .filter(|w| w.is_ascii()).max_by_key(|w| w.len()).unwrap_or("").to_ascii_lowercase();
                if probe.len() >= 3 {
                    for (id, json) in self.db.lyric_candidates(&probe, 400).unwrap_or_default() {
                        let Ok(l) = serde_json::from_str::<crate::model::Lyrics>(&json) else { continue };
                        let text = l.lines.iter().map(|(_, s)| s.as_str()).collect::<Vec<_>>().join(" ");
                        if !query.matches(&text) {
                            continue;
                        }
                        if let Some(t) = liked.iter().find(|t| t.id == id).cloned().or_else(|| self.meta.get(&id).cloned()) {
                            local.push(t);
                        }
                        if local.len() >= 6 {
                            break;
                        }
                    }
                }
            }
            self.lyric_search_task = Some(tokio::spawn(async move {
                if !local.is_empty() {
                    let _ = tx.send(Ev::SearchLyrics(seq, local.clone()));
                }
                let hits = crate::lyrics::search_by_lyrics(&http, &q, 4).await;
                let mut out: Vec<Track> = local;
                for (title, artist) in hits {
                    let tq = crate::search::Query::new(&crate::lyrics::core_title(&title));
                    let aq = crate::search::Query::new(&artist);
                    let same = |t: &Track| tq.matches(&t.title) && (aq.matches(&t.artist) || t.artist_links().iter().any(|&(n, _)| aq.matches(n)));
                    if let Some(t) = liked.iter().find(|t| same(t)) {
                        out.push(t.clone());
                        continue;
                    }
                    let Some(sp) = &sp else { continue };
                    if let Ok((found, ..)) = sp.search_all(&format!("{title} {artist}")).await
                        && let Some(t) = found.into_iter().find(|t| same(t))
                    {
                        out.push(t);
                    }
                }
                let mut keys = HashSet::new();
                out.retain(|t| keys.insert((t.source, t.id.clone())));
                let _ = tx.send(Ev::SearchLyrics(seq, out));
            }).abort_handle());
        }
        let pl_cache = self.pl_search_cache.clone();
        self.search_task = Some(tokio::spawn(async move {
            let sp_fut = async {
                match &sp {
                    Some(sp) => match sp.search_all(&q).await {
                        Ok(r) => (r, None),
                        // Pathfinder düştü: yalnız parça araması (spclient), dürüstçe belirtilir.
                        Err(e) => {
                            log::warn!("Spotify araması (pathfinder): {e:#}");
                            let uris = sp.search(&q).await.unwrap_or_default();
                            let tracks = sp.tracks_meta(uris.into_iter().take(20).collect()).await;
                            ((tracks, vec![], vec![], vec![]), Some(t!("motor.yalniz_parcalar_arandi").to_string()))
                        }
                    },
                    None => ((vec![], vec![], vec![], vec![]), Some(t!("motor.spotify_bagli_degil").to_string())),
                }
            };
            let sc_fut = async {
                match sc {
                    Some(sc) => sc.search_all(&q).await,
                    None => (vec![], vec![], vec![], vec![]),
                }
            };
            let (((a, sp_artists, sp_albums, sp_lists), partial), (b, sc_users, sc_albums, sc_lists)) = tokio::join!(sp_fut, sc_fut);
            let exact_artist = crate::search::Query::new(&q).exact_spotify_artist(&sp_artists, &a).map(str::to_owned);
            let results = SearchResults {
                query: q,
                artists: interleave(sp_artists, sc_users),
                albums: sp_albums.into_iter().chain(sc_albums).collect(),
                playlists: interleave(sp_lists, sc_lists),
                partial,
            };
            let tracks = interleave(a, b);
            let found: HashSet<String> = tracks.iter().filter(|t| t.source == Source::Spotify).map(|t| t.id.clone()).collect();
            let _ = tx.send(Ev::Search(seq, results, tracks));
            if let Some(sp) = sp {
                use futures::StreamExt;
                let mut unopened = unopened;
                if !spotify_list_known {
                    unopened = sp.playlists().await.unwrap_or_default().into_iter().map(|p| p.id).collect();
                }
                if !search_saved.is_empty() {
                    let pending = search_saved.iter().cloned().map(|uri| Track::stub(Source::Spotify, uri)).collect();
                    let _ = tx.send(Ev::SearchLibrary(seq, pending));
                }
                // Her aramada bütün playlist'leri yeniden indirmek Spotify'ı sınırlamaya
                // itiyordu (sanatçı sayfaları da bu yüzden boş geliyordu): 10 dk önbellek.
                let mut pages = futures::stream::iter(unopened)
                    .map(|uri| {
                        let (sp, cache) = (sp.clone(), pl_cache.clone());
                        async move {
                            if let Some((at, ids)) = cache.lock().unwrap().get(&uri)
                                && at.elapsed() < Duration::from_secs(600)
                            {
                                return anyhow::Ok(ids.clone());
                            }
                            let ids = sp.playlist_search_ids(&uri).await?;
                            cache.lock().unwrap().insert(uri, (Instant::now(), ids.clone()));
                            anyhow::Ok(ids)
                        }
                    }).buffered(3);
                let mut saved_ids = HashSet::new();
                while let Some(page) = pages.next().await {
                    let batch = page.unwrap_or_default().into_iter()
                        .filter(|uri| saved_ids.insert(uri.clone()))
                        .map(|uri| {
                            if !known_ids.contains(&uri) {
                                search_saved.insert(uri.clone());
                            }
                            Track::stub(Source::Spotify, uri)
                        }).collect::<Vec<_>>();
                    if !batch.is_empty() {
                        let _ = tx.send(Ev::SearchLibrary(seq, batch));
                    }
                }
                // İsmi kesin eşleşen sanatçının kaydedilmiş ama metası eksik
                // parçalarını genel kütüphane ısınmasından önce öne çıkar.
                if let Some(artist) = exact_artist {
                    let missing: HashSet<String> = spotify_likes.as_deref().into_iter().flatten()
                        .filter(|t| !t.is_loaded() || t.artist_id.is_empty())
                        .map(|t| t.id.clone()).chain(search_saved).filter(|id| !found.contains(id)).collect();
                    if !missing.is_empty() {
                        let tracks = sp.liked_in_artist_catalog(&artist, &missing).await;
                        let _ = tx.send(Ev::SearchLiked(seq, tracks));
                    }
                }
            }
        }).abort_handle());
    }

    /// Playlist'e eklenecek parçayı ara (arama sayfasının durumuna dokunmadan).
    fn find_tracks(&mut self, q: String) {
        let q = q.trim().to_string();
        if q.is_empty() {
            return;
        }
        let id = ListId::Find(q.clone());
        {
            let mut st = self.st();
            st.lists.retain(|k, _| !matches!(k, ListId::Find(_)));
            st.lists.entry(id.clone()).or_default().loading = true;
        }
        let (sp, sc, tx) = (self.spotify.clone(), self.soundcloud.clone(), self.tx.clone());
        tokio::spawn(async move {
            let sp_fut = async {
                match sp {
                    Some(sp) => match sp.search_all(&q).await {
                        Ok((tracks, ..)) => tracks,
                        Err(_) => {
                            let uris = sp.search(&q).await.unwrap_or_default();
                            sp.tracks_meta(uris.into_iter().take(12).collect()).await
                        }
                    },
                    None => Vec::new(),
                }
            };
            let sc_fut = async {
                match sc {
                    Some(sc) => sc.search_all(&q).await.0,
                    None => Vec::new(),
                }
            };
            let (a, b) = tokio::join!(sp_fut, sc_fut);
            let _ = tx.send(Ev::List(id, Ok(interleave(a, b))));
        });
    }

    fn fetch_meta(&mut self, uris: Vec<String>) {
        self.fetch_meta_with(uris, false);
    }

    /// `refresh`: önbellekte olsa da yeniden çek (eski şemadan kalan, sanatçı listesi eksik
    /// kayıtlar arka planda böyle tamamlanır).
    fn fetch_meta_with(&mut self, uris: Vec<String>, refresh: bool) {
        let Some(sp) = self.spotify.clone() else { return };
        let todo: Vec<String> = uris
            .into_iter()
            .filter(|u| u.starts_with("spotify:track:") && (refresh || !self.meta.contains_key(u)) && !self.meta_inflight.contains(u))
            .take(60)
            .collect();
        if todo.is_empty() {
            return;
        }
        self.meta_inflight.extend(todo.iter().cloned());
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let tracks = sp.tracks_meta(todo.clone()).await;
            let _ = tx.send(Ev::MetaBatch(todo, tracks));
        });
    }

    fn apply_meta(&mut self, tracks: Vec<Track>) {
        if tracks.is_empty() {
            return;
        }
        learn_artists(tracks.iter());
        let mut st = self.state.lock().unwrap();
        for t in &tracks {
            self.meta_inflight.remove(&t.id);
            Arc::make_mut(&mut self.meta).insert(t.id.clone(), t.clone());
        }
        let by_id: HashMap<&str, &Track> = tracks.iter().map(|t| (t.id.as_str(), t)).collect();
        // Eksik (henüz yüklenmemiş) ya da eskimiş (sanatçı kimliği/listesi yok) satır mı.
        let stale = |s: &Track| {
            s.source == Source::Spotify && by_id.get(s.id.as_str()).is_some_and(|t| !s.is_loaded() || s.artist_id != t.artist_id || s.artists != t.artists || s.album != t.album)
        };
        for list in st.lists.values_mut() {
            // Yalnız eksik satırı olan liste kopyalanır (paylaşımlıysa).
            if !list.tracks.iter().any(&stale) {
                continue;
            }
            for slot in Arc::make_mut(&mut list.tracks).iter_mut().filter(|s| stale(s)) {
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
            if let Some(slot) = d.track.as_mut().filter(|s| s.source == Source::Spotify && (!s.is_loaded() || s.artists.is_empty()))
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

    fn apply_all_gains(&self) {
        for i in 0..DECKS {
            self.apply_gain(i);
        }
        self.apply_connect_gain();
    }

    fn apply_gain(&self, i: usize) {
        let muted = self.st().muted;
        let g = if muted { 0.0 } else { crate::audio::perceptual(self.volume) * self.decks[i].fade * self.sleep_gain };
        match self.decks[i].source() {
            Some(Source::Spotify) => {
                if let Some(sp) = &self.spotify {
                    sp.lanes[i].bus.set_gain(g);
                }
            }
            Some(Source::SoundCloud | Source::Local) => {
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
            Some(Source::SoundCloud | Source::Local) => {
                if let Some(s) = self.decks[i].sc.take() {
                    s.stop();
                }
                if let Some(dl) = self.decks[i].sc_dl.take() {
                    dl.cancel();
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

    /// Kuyruktaki parçanın işaretli giriş atlaması. Parçanın sonuna taşan bir işaret yok sayılır.
    fn intro_skip_of_current(&self) -> u64 {
        let Some(t) = self.st().queue.current().cloned() else { return 0 };
        let ms = self.db.intro_skip(&t);
        if ms > 0 && t.duration_ms > 0 && ms + 5_000 >= t.duration_ms { 0 } else { ms }
    }

    /// Elle başlatılan çalma: yeni parça hemen, eski kısa bir kısılmayla.
    fn play_current(&mut self, start_ms: u64) {
        self.play_current_with(start_ms, 0, MANUAL_FADE_OUT_MS);
    }

    /// Kuyruğun mevcut parçasını boştaki destede başlatır. Eski deste `fade_out_ms` içinde
    /// kısılıp durur; yeni deste `fade_in_ms` içinde açılır (crossfade'de ikisi eşit).
    fn play_current_with(&mut self, start_ms: u64, fade_in_ms: u64, fade_out_ms: u64) {
        self.wake_audio();
        // Parçanın atlanacak girişi (Ayarlar → Oynatma → "Parça girişleri"): bazı yüklemelerin
        // ilk dakikası telif yemesin diye boştur. Yalnız baştan başlayan çalmada uygulanır;
        // kaydedilen konumdan devam ederken ya da elle atlarken karışmaz.
        let start_ms = if start_ms == 0 { self.intro_skip_of_current() } else { start_ms };
        // Spotify parçası: "telefonda göster" açıksa Connect oynatıcısında (telefon görür).
        if self.play_here(start_ms) {
            return;
        }
        // Yerel çalma: Connect'te (burada ya da başka cihazda) süren çalma susar.
        self.leave_remote();
        let Some(track) = self.st().queue.current().cloned() else { return };
        // Servis daha bağlanıyorsa hata verme: bağlanınca bu parçadan başlar.
        let ready = match track.source {
            Source::Spotify => self.spotify.is_some(),
            Source::SoundCloud => self.soundcloud.is_some(),
            Source::Local => true,
        };
        if !ready {
            let connecting = {
                let st = self.st();
                matches!(if track.source == Source::Spotify { &st.spotify } else { &st.soundcloud }, Conn::Connecting)
            };
            if connecting {
                self.awaiting_service = Some(start_ms);
                let mut st = self.st();
                st.buffering = true;
                st.set_position(start_ms);
                return;
            }
            return self.unplayable(&t!("motor.bagli_degil_calinamiyor", kaynak = track.source.label()));
        }
        let old = self.cur;
        let new = (old + 1) % DECKS;
        log::info!("çal: {} \"{}\" — {} ({} ms'den, deste {new})", track.source.label(), track.title, track.artist, start_ms);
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
        self.resume_ms = None;
        self.buffering_since = Some(Instant::now());
        let seq = self.play_seq;
        let (private, ctx_json) = {
            let st = self.st();
            (st.private_session, st.context.as_ref().and_then(|c| serde_json::to_string(c).ok()).unwrap_or_default())
        };
        let play_id = if private { None } else { self.db.play_started(&track, &ctx_json).ok() };
        if play_id.is_some() {
            self.refresh_recent_contexts();
        }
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
                    return self.unplayable(t!("motor.spotify_bagli_degil"));
                };
                if sp.is_invalid() {
                    return self.unplayable(t!("motor.spotify_oturumu_dustu"));
                }
                self.apply_gain(new);
                if let Err(e) = sp.lanes[new].load(&track.id, start_ms as u32) {
                    self.unplayable(&format!("Spotify: {e}"));
                }
            }
            Source::Local => {
                // Yerel dosya: doğrudan diskten (kayıpsız dosyalar bozulmadan çözülür).
                match crate::local::sink(&self.mixer, &track.id, start_ms) {
                    Ok(sink) => {
                        self.decks[new].sc = Some(sink);
                        self.apply_gain(new);
                        if new == self.cur {
                            let mut st = self.st();
                            st.playing = true;
                            st.buffering = false;
                            drop(st);
                            self.log_first_audio();
                            self.fail_streak = 0;
                            self.buffering_since = None;
                        }
                    }
                    Err(e) => self.skip_failed(&t!("yerel.calinamadi", e = e)),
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
                    return self.unplayable(t!("motor.sc_bagli_degil"));
                };
                let tx = self.tx.clone();
                // İlk (ortasından başlayan parçada o anın) ses parçası iner inmez çalmaya başla,
                // gerisi çalarken iner.
                let dl = crate::scstream::Download::new();
                dl.want(start_ms);
                self.decks[new].sc_dl = Some(dl.clone());
                let (tx2, dl2, id2) = (tx.clone(), dl.clone(), track.id.clone());
                tokio::spawn(async move {
                    let result = sc.stream_audio(&id2, dl2).await;
                    let _ = tx2.send(Ev::AudioDone { deck: new, seq, id: id2, result });
                });
                tokio::spawn(async move {
                    for _ in 0..600 {
                        if dl.started() || dl.is_cancelled() {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(25)).await;
                    }
                    if !dl.started() {
                        return;
                    }
                    let src = tokio::task::spawn_blocking(move || crate::scstream::Streamed::start_at(dl, start_ms)).await.unwrap_or_else(|e| Err(e.to_string()));
                    let _ = tx.send(Ev::AudioStream { deck: new, seq, id: track.id, at: start_ms, src });
                });
            }
        }
    }

    /// Akış hazır: indirme sürerken çalmaya başla.
    fn sc_stream_ready(&mut self, deck: usize, seq: u64, id: String, at: u64, src: Result<crate::scstream::Streamed, String>) {
        if self.decks[deck].seq != seq || self.decks[deck].track.as_ref().is_none_or(|t| t.id != id) || self.decks[deck].sc.is_some() {
            return;
        }
        let src = match src {
            Ok(s) => s,
            // Akıştan çözülemedi: indirme bitince bütün veriden denenir (`sc_stream_done`).
            Err(e) => return log::warn!("SoundCloud akışı: {e}"),
        };
        log::info!("SoundCloud akıştan başladı ({id}, {at} ms)");
        let sink = Sink::connect_new(&self.mixer);
        sink.append(src);
        self.decks[deck].sc = Some(sink);
        self.decks[deck].sc_base = at;
        self.apply_gain(deck);
        if deck == self.cur {
            let mut st = self.st();
            st.playing = true;
            st.buffering = false;
            drop(st);
            self.log_first_audio();
            self.fail_streak = 0;
            self.buffering_since = None;
        }
    }

    /// İndirme sürerken yapılan atlamanın akışı hazır: eski ses yerine o andan çalar. Bu arada
    /// yine atlandıysa (yalnız son istek geçerli) ya da parça değiştiyse bırakılır.
    fn sc_seek_ready(&mut self, deck: usize, seq: u64, id: String, at: u64, src: Result<crate::scstream::Streamed, String>) {
        let mine = self.decks[deck].seq == seq && self.decks[deck].track.as_ref().is_some_and(|t| t.id == id);
        if !mine || self.decks[deck].sc_seek != Some(at) {
            return;
        }
        let src = match src {
            Ok(s) => s,
            // Akış kurulamadı: veri inmişse bütün veriden atla; inmediyse indirme bitince
            // (`sc_stream_done`).
            Err(e) => {
                log::warn!("SoundCloud atlama akışı: {e}");
                if let Some(data) = self.decks[deck].sc_whole() {
                    self.decks[deck].sc_seek = None;
                    self.seek_whole(deck, &data, at);
                    if deck == self.cur {
                        let mut st = self.st();
                        st.buffering = false;
                        st.set_position(at);
                    }
                }
                return;
            }
        };
        let sink = Sink::connect_new(&self.mixer);
        sink.append(src);
        let playing = self.st().playing;
        if !playing {
            sink.pause();
        }
        if let Some(old) = self.decks[deck].sc.replace(sink) {
            old.stop();
        }
        self.decks[deck].sc_base = at;
        self.decks[deck].sc_seek = None;
        self.apply_gain(deck);
        if deck == self.cur {
            let mut st = self.st();
            st.buffering = false;
            st.set_position(at);
        }
    }

    /// Akışla çalınan parçanın indirmesi bitti: veri atlamalar için saklanır; akış hiç
    /// başlamadıysa bütün veriden çalınır.
    fn sc_stream_done(&mut self, deck: usize, seq: u64, id: String, result: anyhow::Result<()>) {
        let mine = self.decks[deck].seq == seq && self.decks[deck].track.as_ref().is_some_and(|t| t.id == id);
        let Some(dl) = self.decks[deck].sc_dl.clone().filter(|_| mine) else { return };
        match result {
            Ok(()) => {}
            Err(e) => {
                if self.decks[deck].sc.is_none() {
                    return self.sc_audio_ready(deck, seq, id, Err(e));
                }
                // Çalıyor ama sonu inmedi: inen kadarı çalar. Bekleyen atlama artık olamaz: susturulan
                // ses kaldığı yerden sürsün (eskiden takılı kalıyordu).
                if self.decks[deck].sc_seek.take().is_some() && deck == self.cur {
                    let playing = self.st().playing;
                    if playing && let Some(s) = &self.decks[deck].sc {
                        s.play();
                    }
                    self.st().buffering = false;
                }
                return log::warn!("SoundCloud indirmesi yarıda kaldı: {e:#}");
            }
        }
        log::info!("SoundCloud indirmesi bitti ({id}, {} KB)", dl.size() / 1024);
        // Geliştirme: SOUNDIFY_SC_DOKUM=<yol> inen veriyi dosyaya yazar (akış çözücüsünü sınamak için).
        if let Some(p) = std::env::var_os("SOUNDIFY_SC_DOKUM") {
            let _ = std::fs::write(p, dl.snapshot());
        }
        self.decks[deck].sc_dl = None;
        self.decks[deck].sc_parts = Some(dl.clone());
        if self.decks[deck].sc.is_none() {
            // Akış kurulamamıştı: bütün veriden çalınır (orada `sc_data` saklanır, parçalar bırakılır).
            return self.sc_audio_ready(deck, seq, id, Ok(dl.snapshot()));
        }
        // Bütün verinin ikinci kopyası saklanmaz: atlama ve dinleme `sc_whole` ile parçalardan
        // o anda birleştirir (bir şarkı boyunca 5-10 MB, uzun karışık kayıtlarda onlarca MB kazanç).
        if deck == self.cur {
            self.align_lyrics_auto();
        }
        if let Some(ms) = self.decks[deck].sc_seek.take()
            && deck == self.cur
        {
            self.seek(ms);
            // Beklerken susturulmuştu: çalıyorsa kaldığı (yeni) yerden sürsün.
            let playing = self.st().playing;
            if playing && let Some(s) = &self.decks[deck].sc {
                s.play();
            }
            self.st().buffering = false;
        }
        self.maybe_prefetch();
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
                return if deck == self.cur { self.skip_failed(&format!("SoundCloud: {e:#}")) } else { self.stop_deck(deck) };
            }
        };
        let data = Arc::new(data);
        let start = self.decks[deck].start_ms;
        let sink = match sc_sink(&self.mixer, &data, start) {
            Ok(s) => s,
            Err(e) => {
                return if deck == self.cur { self.skip_failed(&t!("motor.sc_cozulemedi", e = e)) } else { self.stop_deck(deck) };
            }
        };
        self.decks[deck].sc = Some(sink);
        self.decks[deck].sc_base = start;
        self.decks[deck].sc_data = Some(data);
        // Bütün veri saklandı: HLS parçalarının kopyası gereksiz.
        self.decks[deck].sc_parts = None;
        self.apply_gain(deck);
        if deck == self.cur {
            self.align_lyrics_auto();
        }
        if deck == self.cur {
            let mut st = self.st();
            st.playing = true;
            st.buffering = false;
            drop(st);
            self.log_first_audio();
            self.fail_streak = 0;
            self.buffering_since = None;
        }
        self.maybe_prefetch();
    }

    fn fetch_now_art(&self, track: &Track) {
        match track.source {
            // SoundCloud kapak adresinde boyut yazıyor: "-large" (100 px) yerine 500 px.
            Source::SoundCloud => {
                let art = track.artwork.as_ref().map(|a| a.replace("-large.", "-t500x500."));
                let _ = self.tx.send(Ev::NowArt(track.id.clone(), art));
            }
            Source::Local => {
                let _ = self.tx.send(Ev::NowArt(track.id.clone(), track.artwork.clone()));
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

    /// Çalma isteğinden ilk sese kadar geçen süre (gecikmeli başlamayı izlemek için).
    fn log_first_audio(&self) {
        if let Some(t) = self.buffering_since {
            let ms = t.elapsed().as_millis();
            if ms > 1500 {
                log::warn!("ses {ms} ms sonra başladı");
            } else {
                log::info!("ses {ms} ms sonra başladı");
            }
        }
    }

    /// Sıradaki Spotify parçasını diğer destenin şeridine önceden yükle (geçişte beklemesin).
    /// Sıradaki Spotify değilse false.
    fn preload_next_spotify(&mut self) -> bool {
        let next = self.st().queue.peek_next().cloned();
        let Some(t) = next.filter(|t| t.source == Source::Spotify) else { return false };
        // Şu an çalan bir parça yoksa (boşta) yükleme zaten hemen başlıyor.
        if self.decks[self.cur].track.is_none() {
            return true;
        }
        if let (Some(sp), Ok(uri)) = (&self.spotify, librespot::core::SpotifyUri::from_uri(&t.id)) {
            sp.lanes[(self.cur + 1) % DECKS].player.preload(uri);
        }
        true
    }

    /// Çalma bekçisi (her tikte): motor "çalıyor" derken ses gerçekten akıyor mu?
    ///
    /// 1. Aygıt musluktan kare çekmiyorsa çıkış akışı ölmüştür (uykudan dönüş, sürücü akışı
    ///    düşürdü): arayüze akışı yeniden açtırır. Eskiden ses yeniden başlatmaya dek gelmiyordu.
    /// 2. Çıkış akarken çalan deste ses üretmiyorsa (Spotify şeridi boş kaldı, SoundCloud
    ///    sesi ilerlemiyor ya da süresini çok aştı) parça kaldığı yerden yeniden yüklenir; iki
    ///    denemede düzelmezse sıradakine geçilir. Eskiden çalma sessizce takılı kalıyor, sonraki
    ///    parçalar da çalmıyordu.
    fn flow_watch(&mut self) {
        use std::sync::atomic::Ordering::Relaxed;
        let now = Instant::now();
        let (playing, buffering, remote, here, pos) = {
            let st = self.st();
            let r = st.connect.remote.as_ref();
            (st.playing, st.buffering, r.is_some(), r.is_some_and(|r| r.here), st.position_ms())
        };
        let cur = self.cur;
        let d = &self.decks[cur];
        // Bu bilgisayarın Connect oynatıcısı çalıyorsa onun şeridi izlenir; başka cihazda
        // çalıyorsa burada ses yok, izlenecek bir şey de yok.
        let local = !remote && d.track.is_some() && d.sc_seek.is_none() && d.fade_to > 0.0;
        let watching = playing && !buffering && (local || (here && self.connect.is_some()));
        if !watching {
            self.flow.tap_at = None;
            self.flow.progress_at = None;
            return;
        }
        // 1) Çıkış akışı.
        if let Some(p) = &self.audio_pulled {
            let tap = p.load(Relaxed);
            if tap != self.flow.tap || self.flow.tap_at.is_none() {
                if self.flow.output_asked && self.flow.tap_at.is_some() {
                    log::info!("ses çıkışı yeniden akıyor");
                }
                self.flow.tap = tap;
                self.flow.tap_at = Some(now);
                self.flow.output_asked = false;
            } else if self.flow.tap_at.is_some_and(|t| now - t > Duration::from_millis(2500)) {
                if !self.flow.output_asked {
                    log::warn!("ses çıkışı akmıyor (aygıt 2,5 sn'dir kare çekmiyor): akış yeniden açılıyor");
                    self.flow.output_asked = true;
                    self.st().output_lost = true;
                    (self.repaint)();
                }
                // Çıkış yokken destenin ilerlemesine bakılmaz (o da duruyor).
                self.flow.progress_at = None;
                return;
            }
        }
        // 2) Connect oynatıcısı (burada): şeridi 5 sn boş kalırsa Connect bırakılır, parça kaldığı
        //    yerden yerel destede sürer.
        if here {
            let fed = self.connect.as_ref().map_or(0, |c| c.lane.bus.fed());
            let key = u64::MAX - self.connect_started;
            if key != self.flow.seq || fed != self.flow.progress || self.flow.progress_at.is_none() {
                self.flow.seq = key;
                self.flow.progress = fed;
                self.flow.progress_at = Some(now);
            } else if self.flow.progress_at.is_some_and(|t| now - t > Duration::from_secs(5)) {
                self.flow.progress_at = None;
                log::warn!("Connect oynatıcısı 5 sn'dir ses üretmiyor ({pos} ms): yerel desteye geçiliyor");
                self.connect_lost("ses akmıyor");
            }
            return;
        }
        // 3) Çalan destenin ilerlemesi.
        let (seq, source, dur) = (d.seq, d.source(), d.track.as_ref().map_or(0, |t| t.duration_ms));
        let progress = match source {
            Some(Source::Spotify) => self.spotify.as_ref().map_or(0, |sp| sp.lanes[cur].bus.fed()),
            Some(Source::SoundCloud | Source::Local) => d.sc.as_ref().map_or(0, |s| s.get_pos().as_millis() as u64),
            None => 0,
        };
        // SoundCloud akışı ağ yetişmeyince sessizlik verir; indirme yarıda kalırsa ses hiç
        // bitmez, parça süresini aşar. Süreyi belirgin aşınca bitmiş say.
        if source == Some(Source::SoundCloud) && dur > 0 && pos > dur + 8_000 {
            log::warn!("SoundCloud parçası süresini aştı ({pos} / {dur} ms), sesi bitmedi: sıradakine geçiliyor");
            self.next(true);
            return;
        }
        if seq != self.flow.seq {
            self.flow.seq = seq;
            self.flow.retries = 0;
            self.flow.progress_at = None;
        }
        if progress != self.flow.progress || self.flow.progress_at.is_none() {
            self.flow.progress = progress;
            self.flow.progress_at = Some(now);
            return;
        }
        if self.flow.progress_at.is_some_and(|t| now - t < Duration::from_secs(5)) {
            return;
        }
        self.flow.progress_at = Some(now);
        self.flow.retries += 1;
        let id = self.decks[cur].track.as_ref().map(|t| t.id.clone()).unwrap_or_default();
        log::warn!("çalan parça 5 sn'dir ses üretmiyor ({:?} {id}, {pos} ms): deneme {}", source, self.flow.retries);
        if self.flow.retries > 2 {
            self.skip_failed(t!("motor.zaman_asimi"));
        } else {
            let retries = self.flow.retries;
            // Kaldığı yerden yeni destede yeniden yükle (aynı çalma sayılır: deneme sayacı korunur).
            self.play_current_with(pos, 0, 0);
            self.flow.seq = self.decks[self.cur].seq;
            self.flow.retries = retries;
        }
    }

    /// `auto`: parça kendiliğinden bitti (eski deste zaten sustu, kısma yok).
    fn next(&mut self, auto: bool) {
        // Uyku zamanlayıcısı "parça bitince": sıradakine geç ama çalma (oynat ile oradan sürer).
        if auto && self.st().sleep.is_some_and(|s| s.choice == Sleep::EndOfTrack) {
            self.st().queue.advance(true);
            self.after_queue_change();
            self.stop_for_sleep();
            return;
        }
        let mut advanced = self.st().queue.advance(auto).is_some();
        // Gizlenen sanatçıların parçaları atlanır (bütün kuyruk onlarsa sıra biter).
        for _ in 0..500 {
            let skip = {
                let st = self.st();
                advanced && st.queue.current().is_some_and(|t| st.hidden_artists.contains_key(&t.artist_key()))
            };
            if !skip {
                break;
            }
            advanced = self.st().queue.advance(auto).is_some();
        }
        self.after_queue_change();
        if advanced {
            self.play_current_with(0, 0, if auto { 0 } else { MANUAL_FADE_OUT_MS });
            return;
        }
        let seed = self.st().queue.current().cloned();
        self.stop_all();
        self.pause_here();
        {
            let mut st = self.st();
            st.playing = false;
            st.buffering = false;
            st.set_position(0);
        }
        self.buffering_since = None;
        // Bağlam bitti: otomatik oynatma açıksa benzer parçalarla devam et (son parçada elle
        // "sonraki"ye basılınca da; eskiden çalma durup başa sarıyordu).
        if self.st().autoplay
            && let Some(seed) = seed
        {
            self.start_radio(seed, true);
        }
    }

    /// Parça başlatılamadı (servis yok, oturum düştü): kullanıcıya söyle, çalma durumunu bırak.
    fn unplayable(&mut self, why: &str) {
        log::warn!("çalınamıyor: {why}");
        let mut st = self.st();
        st.buffering = false;
        st.playing = false;
        st.error(why.to_string());
        drop(st);
        self.buffering_since = None;
    }

    /// Çalınamayan parçayı atla; art arda çok olursa dur (tümünü tekrarla'da sonsuz döngü olmasın).
    fn skip_failed(&mut self, why: &str) {
        log::warn!("çalınamadı, atlanıyor: {why}");
        self.fail_streak += 1;
        self.buffering_since = None;
        if self.fail_streak >= 5 {
            self.fail_streak = 0;
            self.stop_all();
            let mut st = self.st();
            st.playing = false;
            st.buffering = false;
            st.error(t!("motor.art_arda_calinamadi", neden = why));
            return;
        }
        self.st().error(t!("motor.siradakine_geciliyor", neden = why));
        // Elle "sonraki" gibi: "bunu tekrarla" açıkken aynı çalınamayan parçaya dönülmesin.
        self.next(false);
    }

    /// Ses çıkışını uyandır (çalma başlamadan önce; boştayken musluk mikseri çekmiyor).
    fn wake_audio(&mut self) {
        self.audio_idle_since = None;
        if let Some(a) = &self.audio_active {
            a.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Bir şey çalmıyorsa (3 sn sonra) ses çıkışını boşta kipine al.
    fn audio_idle_tick(&mut self) {
        let want = {
            let st = self.st();
            // Başka cihazda çalan yansıtılırken burada ses yok.
            let elsewhere = st.connect.remote.as_ref().is_some_and(|r| !r.here);
            ((st.playing || st.buffering) && !elsewhere) || st.fading_out.is_some() || st.sleep.is_some() || !st.toasts.is_empty()
        } || self.decks.iter().any(|d| d.track.is_some() && d.fade != d.fade_to);
        self.tick_busy.store(want || !self.warm.is_empty() || self.settings_dirty.is_some() || self.queue_dirty.is_some(), std::sync::atomic::Ordering::Relaxed);
        if self.audio_active.is_none() {
            return;
        }
        if want {
            self.wake_audio();
        } else if self.audio_idle_since.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(3)
            && let Some(a) = &self.audio_active
        {
            a.store(false, std::sync::atomic::Ordering::Relaxed);
        }
    }

    fn toggle_play(&mut self) {
        self.wake_audio();
        // Servis bağlanırken basılan oynat'tan vazgeçildi.
        if self.awaiting_service.take().is_some() {
            self.st().buffering = false;
            return;
        }
        if self.decks.iter().all(|d| d.track.is_none()) {
            // Hiçbir şey çalmıyorsa ama kuyrukta parça varsa (açılışta kaldığı yerden) başlat.
            if self.st().queue.current().is_some() {
                let at = self.resume_ms.take().unwrap_or(0);
                self.play_current(at);
            } else if self.st().queue.advance(false).is_some() {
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
                Some(Source::SoundCloud | Source::Local) => {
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
        drop(st);
        if playing {
            self.save_queue();
        }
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
            Some(Source::Local) => {
                let paused = self.decks[i].sc.as_ref().is_some_and(|s| s.is_paused());
                let path = self.decks[i].track.as_ref().map(|t| t.id.clone()).unwrap_or_default();
                match crate::local::sink(&self.mixer, &path, ms) {
                    Ok(sink) => {
                        if paused {
                            sink.pause();
                        }
                        if let Some(old) = self.decks[i].sc.replace(sink) {
                            old.stop();
                        }
                        self.decks[i].sc_base = ms;
                        self.apply_gain(i);
                    }
                    Err(e) => log::warn!("yerel atlama: {e}"),
                }
            }
            Some(Source::SoundCloud) => {
                // Çözücü indirilmiş veriden o noktada yeniden kurulur: parçalı MP4'te yerinde
                // atlama bazen başarısız olup sesi takılı bırakıyordu (yoruma tıklayınca parça bir
                // daha çalmıyordu).
                // İniyorsa indirmenin, inmişse saklanan parçaların o ana düşen HLS parçasından.
                let parts = self.decks[i].sc_dl.clone().or_else(|| self.decks[i].sc_parts.clone());
                if let Some(dl) = parts {
                    // Hâlâ iniyor: o anın düştüğü HLS parçasından yeni akış kurulur (indirme oradan
                    // sürer). Hazır olana dek eski yerden çalmasın: ses durur, "yükleniyor" görünür.
                    self.decks[i].sc_seek = Some(ms);
                    if let Some(s) = &self.decks[i].sc {
                        s.pause();
                    }
                    self.st().buffering = true;
                    // İndirme takılırsa yükleme zaman aşımı devreye girsin ("yükleniyor"da kalmasın).
                    self.buffering_since.get_or_insert_with(Instant::now);
                    let (tx, seq) = (self.tx.clone(), self.decks[i].seq);
                    let id = self.decks[i].track.as_ref().map(|t| t.id.clone()).unwrap_or_default();
                    tokio::task::spawn_blocking(move || {
                        let src = crate::scstream::Streamed::start_at(dl, ms);
                        let _ = tx.send(Ev::AudioSeek { deck: i, seq, id, at: ms, src });
                    });
                } else if let Some(data) = self.decks[i].sc_data.clone() {
                    self.seek_whole(i, &data, ms);
                }
            }
            None => {}
        }
        self.st().set_position(ms);
    }

    /// Atlama tuttu mu: 1,5 sn sonra konum hedefin çok gerisinde ve parçanın başındaysa (atlama
    /// parçayı baştan başlattı) bir kez başka yoldan yinele, günlüğe yaz.
    fn check_seek(&mut self) {
        let Some((target, at, retried)) = self.seek_check else { return };
        if at.elapsed() < Duration::from_millis(1500) {
            return;
        }
        let (pos, busy) = {
            let st = self.st();
            (st.position_ms(), st.buffering)
        };
        if busy && at.elapsed() < Duration::from_secs(8) {
            return;
        }
        self.seek_check = None;
        let restarted = target >= 5_000 && pos + 3_000 < target && pos < 4_000;
        if !restarted {
            return;
        }
        let source = self.decks[self.cur].source();
        let here = self.st().connect.remote.as_ref().is_some_and(|r| r.here);
        log::warn!("atlama tutmadı: hedef {target} ms, konum {pos} ms ({source:?}, connect burada {here}){}", if retried { "" } else { "; yineleniyor" });
        if retried {
            return;
        }
        self.seek_check = Some((target, Instant::now(), true));
        if here && let Some(c) = &self.connect {
            c.lane.seek(target as u32);
            self.st().set_position(target);
            return;
        }
        match source {
            // Diğer yol: parça listesinden kurulduysa bu kez bütün veriden (ya da tersi).
            Some(Source::SoundCloud) => match self.decks[self.cur].sc_whole() {
                Some(data) if self.decks[self.cur].sc_parts.is_some() => {
                    let i = self.cur;
                    self.seek_whole(i, &data, target);
                    self.st().set_position(target);
                }
                _ => self.seek(target),
            },
            Some(_) => self.seek(target),
            None => {}
        }
    }

    /// Bütün SoundCloud verisinden `ms`'e atla (parça listesi yoksa).
    fn seek_whole(&mut self, i: usize, data: &Arc<Vec<u8>>, ms: u64) {
        let paused = self.decks[i].sc.as_ref().is_some_and(|s| s.is_paused()) || !self.st().playing;
        match sc_sink(&self.mixer, data, ms) {
            Ok(sink) => {
                if paused {
                    sink.pause();
                }
                if let Some(old) = self.decks[i].sc.replace(sink) {
                    old.stop();
                }
                self.decks[i].sc_base = ms;
                self.decks[i].sc_seek = None;
                self.apply_gain(i);
            }
            Err(e) => log::warn!("SoundCloud atlama: {e}"),
        }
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
                drop(st);
                self.log_first_audio();
                self.fail_streak = 0;
                self.buffering_since = None;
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
            PlayerEvent::EndOfTrack { track_id, .. } if mine(&track_id) => {
                log::info!("Spotify parçası bitti (deste {deck})");
                self.next(true)
            }
            PlayerEvent::Unavailable { track_id, .. } if mine(&track_id) => {
                log::warn!("Spotify parçası çalınamıyor: {}", track_id.to_uri().unwrap_or_default());
                self.skip_failed(t!("motor.spotify_calinamiyor"));
            }
            PlayerEvent::TimeToPreloadNextTrack { .. } => {
                if !self.preload_next_spotify() {
                    self.maybe_prefetch();
                }
            }
            _ => {}
        }
    }

    /// Servise bağlan (açılışta ve "yeniden bağlan"da). Spotify'da oynatıcılar kayıtlı kalite
    /// ve ses dengeleme ayarıyla kurulur.
    fn connect(&mut self, source: Source) {
        self.connect_with(source, false);
    }

    /// `interactive`: Spotify'da kayıtlı giriş geçersizse tarayıcıda giriş açılabilir (yalnız
    /// kullanıcı "Giriş yap" dediğinde).
    fn connect_with(&mut self, source: Source, interactive: bool) {
        let tx = self.tx.clone();
        match source {
            Source::Spotify => {
                self.st().spotify = Conn::Connecting;
                let (mixer, quality, normalize) = {
                    let st = self.st();
                    (self.mixer.clone(), st.quality, st.normalize)
                };
                tokio::spawn(async move {
                    let r = Spotify::connect(&mixer, DECKS, quality, normalize, interactive).await;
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
            Source::SoundCloud => {
                self.st().soundcloud = Conn::Connecting;
                tokio::spawn(async move {
                    let _ = tx.send(Ev::SoundCloudReady(SoundCloud::connect().await));
                });
            }
            Source::Local => self.scan_local(),
        }
    }

    /// Yerel klasörleri (kv `yerel_klasorler`, JSON dizi) arka planda tara.
    fn scan_local(&mut self) {
        let dirs: Vec<std::path::PathBuf> = self.db.get("yerel_klasorler").ok().flatten().and_then(|j| serde_json::from_str::<Vec<String>>(&j).ok()).unwrap_or_default().into_iter().map(Into::into).collect();
        {
            let mut st = self.st();
            if dirs.is_empty() {
                st.lists.entry(ListId::LocalFiles).or_default().tracks = Arc::new(Vec::new());
                st.local_quality.clear();
                return;
            }
            if st.local_scanning {
                return;
            }
            st.local_scanning = true;
            st.lists.entry(ListId::LocalFiles).or_default().loading = true;
        }
        let tx = self.tx.clone();
        let art = dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("soundify").join("yerel-kapak");
        tokio::task::spawn_blocking(move || {
            let found = crate::local::scan(&dirs, &art);
            let _ = tx.send(Ev::LocalScanned(found));
        });
    }

    /// Uyku zamanlayıcısı doldu: çalmayı durdur, zamanlayıcıyı kapat.
    fn stop_for_sleep(&mut self) {
        self.stop_all();
        {
            let mut st = self.st();
            st.playing = false;
            st.buffering = false;
            st.set_position(0);
            st.sleep = None;
            st.notify(ToastKind::Info, t!("motor.uyku_durdu"));
        }
        self.buffering_since = None;
        self.sleep_gain = 1.0;
        self.save_queue();
        (self.repaint)();
    }

    /// Süreli uyku zamanlayıcısı: son 10 sn'de ses kısılır, süre dolunca çalma durur.
    fn sleep_tick(&mut self) {
        let Some(left) = self.st().sleep.and_then(|s| s.remaining()) else { return };
        if left.is_zero() {
            if self.st().playing {
                self.toggle_play();
            }
            {
                let mut st = self.st();
                st.sleep = None;
                st.notify(ToastKind::Info, t!("motor.uyku_durdu"));
            }
            self.sleep_gain = 1.0;
            self.apply_all_gains();
            (self.repaint)();
        } else if left < SLEEP_FADE {
            self.sleep_gain = left.as_secs_f32() / SLEEP_FADE.as_secs_f32();
            self.apply_all_gains();
        }
    }

    fn tick(&mut self) {
        self.spirc_watchdog();
        self.retry_connections();
        if self.likes_checked_at.elapsed() > Duration::from_secs(60) {
            self.check_likes();
        }
        let dt = self.last_tick.elapsed().as_secs_f32();
        self.last_tick = Instant::now();
        self.sleep_tick();
        self.audio_idle_tick();
        // Geçici işlerden boşalan belleği periyodik olarak sisteme geri ver.
        if self.relieved_at.elapsed() > Duration::from_secs(20) {
            self.relieved_at = Instant::now();
            // Ayırıcının boşalan sayfaları da (önceden yalnız sistem malloc'u bırakılıyordu).
            crate::heap_collect(false);
            let freed = crate::release_free_memory();
            if freed > 1 << 20 {
                log::debug!("sisteme geri verilen bellek: {} MB", freed >> 20);
            }
        }
        if self.health_at.elapsed() > Duration::from_secs(5) {
            self.health_at = Instant::now();
            self.health_tick();
            // Bir önceki çalışmada başlatılan güncelleme kuruldu mu (kurulmadıysa sessizce
            // eski sürümle açılmasın, söylensin).
            if !self.update_outcome_seen {
                self.update_outcome_seen = true;
                match crate::update::take_outcome() {
                    Some(crate::update::Outcome::Installed(v)) => self.st().notify(ToastKind::Success, t!("guncelleme.kuruldu", surum = v)),
                    Some(crate::update::Outcome::Failed { version, log }) => {
                        log::error!("güncelleme {version} kurulmadı: {log}");
                        self.st().error(t!("guncelleme.kurulmadi", surum = version, e = if log.is_empty() { "?".to_string() } else { log }));
                    }
                    None => {}
                }
            }
            // Güncelleme: açılıştan 20 sn sonra, sonra 6 saatte bir (ayardan kapatılabilir).
            let due = match self.update_checked_at {
                None => self.started_at.elapsed() > Duration::from_secs(20),
                Some(t) => t.elapsed() > Duration::from_secs(6 * 3600),
            };
            if due && self.online && self.db.get("guncelleme_denetle").ok().flatten().as_deref() != Some("0") {
                self.command(Cmd::CheckUpdate(false));
            }
        }
        if self.settings_dirty.is_some_and(|t| t.elapsed() > Duration::from_millis(400)) {
            self.settings_dirty = None;
            self.save_settings();
        }
        // Kuyruk: değişince kısa süre sonra, çalarken de 10 sn'de bir (konum için) diske.
        let playing = self.st().playing;
        if self.queue_dirty.is_some_and(|t| t.elapsed() > Duration::from_millis(800))
            || (playing && self.queue_saved_at.elapsed() > Duration::from_secs(10))
        {
            self.save_queue();
        }
        // Yükleme 15 sn'yi geçti: ağ ya da servis takıldı, sıradakine geç.
        if self.buffering_since.is_some_and(|t| t.elapsed() > Duration::from_secs(15)) && self.st().buffering {
            self.skip_failed(t!("motor.zaman_asimi"));
            (self.repaint)();
            return;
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
            } else if let Some(s) = &self.decks[cur].sc
                && self.decks[cur].sc_seek.is_none()
            {
                // (İndirme bitince uygulanacak atlama beklerken çubuk istenen yerde dursun.)
                let pos = self.decks[cur].sc_base + s.get_pos().as_millis() as u64;
                self.st().set_position(pos);
            }
        }

        self.check_seek();
        self.flow_watch();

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
        // Meta ısıtma: önceki parti bitince sıradaki 60'ı iste (Spotify bağlıyken).
        if self.spotify.is_some() && !self.warm.is_empty() && self.meta_inflight.is_empty() {
            let n = self.warm.len().min(60);
            let batch: Vec<String> = self.warm.drain(..n).collect();
            self.fetch_meta_with(batch, true);
        }
        let expired = {
            let mut st = self.st();
            let before = st.toasts.len();
            st.toasts.retain(|t| t.age() < t.ttl() + TOAST_EXIT);
            st.toasts.len() != before
        };
        if expired {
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
            muted: st.muted,
            autoplay: st.autoplay,
            private_session: st.private_session,
            quality: st.quality,
            normalize: st.normalize,
        };
        drop(st);
        if let Ok(json) = serde_json::to_string(&s)
            && let Err(e) = self.db.set("settings", &json)
        {
            log::warn!("ayarlar kaydedilemedi: {e:#}");
        }
    }
}

/// SoundCloud'un varsayılan avatarı boş bir siluet; profil ikonu daha anlaşılır.
fn real_photo(url: &str) -> bool {
    !url.contains("default_avatar")
}

/// Görsel düz bir yer tutucu mu? Facebook'la bağlı Spotify hesaplarında profil resmi gizliyse
/// `platform-lookaside.fbsbx.com` köşeleri beyaz, düz siyah bir kare döndürür. Piksellerin
/// büyük çoğunluğu aynı tondaysa boş sayılır.
fn blank_image(bytes: &[u8]) -> bool {
    let Ok(img) = image::load_from_memory(bytes) else { return false };
    let small = img.thumbnail(16, 16).to_luma8();
    let mut lum: Vec<u8> = small.pixels().map(|p| p.0[0]).collect();
    lum.sort_unstable();
    let median = lum[lum.len() / 2];
    let same = lum.iter().filter(|&&v| v.abs_diff(median) <= 6).count();
    same * 100 >= lum.len() * 85
}

/// Takip edilen sanatçıların son 120 günde çıkan yayınları, en yeni önce (aynı yayın bir kez:
/// ortak çalışmalar birden çok sanatçıda görünür).
async fn new_releases(sp: &Spotify) -> anyhow::Result<Vec<crate::model::NewRelease>> {
    use futures::StreamExt;
    let artists: Vec<ArtistRef> = sp.followed_artists().await?.into_iter().filter(|a| a.key.starts_with("spotify:artist:")).take(80).collect();
    let since = (chrono::Local::now() - chrono::Duration::days(120)).format("%Y-%m-%d").to_string();
    let lists: Vec<Vec<crate::model::NewRelease>> = futures::stream::iter(artists)
        .map(|a| {
            let since = since.clone();
            async move {
                sp.latest_releases(&a.key, 4)
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|(_, day)| *day >= since)
                    .map(|(card, day)| crate::model::NewRelease { card, day, artist_key: a.key.clone(), artist_name: a.name.clone(), artist_image: a.image.clone() })
                    .collect()
            }
        })
        .buffer_unordered(6)
        .collect()
        .await;
    let mut all: Vec<crate::model::NewRelease> = lists.into_iter().flatten().collect();
    all.sort_by(|a, b| b.day.cmp(&a.day).then_with(|| a.card.name.cmp(&b.card.name)));
    // Aynı yayının sürümleri (açık/temiz, ülke baskıları) ve ortak çalışmalar bir kez.
    let mut seen = HashSet::new();
    all.retain(|r| {
        let name: String = r.card.name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
        seen.insert(r.card.id.clone()) && seen.insert(format!("{}|{}", r.card.artist.to_lowercase(), name))
    });
    Ok(all)
}

/// Sürmekte olan söz eşleme isteği: (parça, sözlerin parmak izi, dokunuş).
type AlignRequest = (String, u64, Option<(u64, u64)>);

/// Beğeni yoklamasında istenen en yeni beğeni sayısı.
const LIKES_PAGE: usize = 30;

/// Servisin en yeni beğenileri (`head`) listenin başıyla aynı mı. Sıra önemsiz (aynı anda
/// eklenenler farklı sıralanabilir). `complete`: servisteki bütün beğeniler bunlar.
fn likes_head_changed(ours: &[Track], head: &[String], complete: bool) -> bool {
    if complete && ours.len() != head.len() {
        return true;
    }
    if head.is_empty() {
        return false;
    }
    let mine: HashSet<&str> = ours.iter().take(head.len()).map(|t| t.id.as_str()).collect();
    mine.len() != head.len() || head.iter().any(|h| !mine.contains(h.as_str()))
}

/// Parçaların sanatçı adlarını SoundCloud başlık çözümleyicisine öğret (adı birleşik eski
/// kayıtlar hariç: "A, B" tek sanatçı sanılmasın).
fn learn_artists<'a>(tracks: impl Iterator<Item = &'a Track>) {
    let pairs: Vec<(String, String)> = tracks
        .filter(|t| t.source == Source::Spotify && !(t.artists.is_empty() && t.artist.contains(", ")))
        .flat_map(|t| t.artist_links().into_iter().map(|(n, id)| (n.to_string(), id.to_string())).collect::<Vec<_>>())
        .collect();
    crate::attribution::learn(pairs.iter().map(|(n, id)| (n.as_str(), id.as_str())));
}

/// Sanatçı tespitinden önce kaydedilmiş SoundCloud parçaları (başlık ham, sanatçı yükleyen
/// hesap) bir kez yeniden çözümlenir; listeler, istatistikler ve öneriler doğru sanatçıyı
/// görür. Yalnız bir kez: çözümlenmiş başlık yeniden ayrıştırılmaya uygun değil.
fn reattribute_soundcloud(db: &Db) {
    reattribute_stuck_soundcloud(db);
    reattribute_by_uploader(db);
    const DONE: &str = "sc_sanatci_tespiti";
    if db.get(DONE).ok().flatten().is_some() {
        return;
    }
    let Ok(all) = db.tracks_of(Source::SoundCloud) else { return };
    let fixed: Vec<Track> = all
        .into_values()
        .filter(|t| t.is_loaded() && t.artists.is_empty() && t.uploader.is_empty())
        .filter_map(|t| {
            let mut n = t.clone();
            crate::attribution::apply(&mut n, &t.title, (&t.artist, &t.artist_id), None);
            (n.title != t.title || n.artist != t.artist || n.artists != t.artists || n.uploader != t.uploader).then_some(n)
        })
        .collect();
    let moved = fixed.iter().filter(|t| t.uploader().is_some()).count();
    match db.upsert_tracks(&fixed).and_then(|()| db.set(DONE, "1")) {
        Ok(()) => log::info!("SoundCloud sanatçı tespiti: {} kayıt düzeltildi, {moved} parça asıl sanatçısına taşındı", fixed.len()),
        Err(e) => log::warn!("SoundCloud sanatçı tespiti kaydedilemedi: {e}"),
    }
}

/// Hayran hesaplarının asıl sanatçısı kütüphaneden öğrenilir; sanatçısı yükleyende kalmış ya da
/// başlıktan bozuk okunmuş ("THUG") kayıtlar her açılışta düzeltilir (sonradan gelenler de).
fn reattribute_by_uploader(db: &Db) {
    let Ok(all) = db.tracks_of(Source::SoundCloud) else { return };
    let all: Vec<Track> = all.into_values().collect();
    crate::attribution::learn_uploaders(&all);
    let fixed: Vec<Track> = all.iter().filter_map(crate::attribution::fix_by_uploader).collect();
    if fixed.is_empty() {
        return;
    }
    match db.upsert_tracks(&fixed) {
        Ok(()) => log::info!("SoundCloud sanatçı tespiti (yükleyen hesap): {} kayıt düzeltildi", fixed.len()),
        Err(e) => log::warn!("SoundCloud sanatçı tespiti (yükleyen hesap) kaydedilemedi: {e}"),
    }
}

/// Sanatçısı yükleyende kalmış kayıtlar (eski sürüm dağıtımcı bilgisi yükleyen adıyla dolu
/// olunca başlığa bakmıyordu) bir kez yeniden çözümlenir.
fn reattribute_stuck_soundcloud(db: &Db) {
    const DONE: &str = "sc_sanatci_tespiti_2";
    if db.get(DONE).ok().flatten().is_some() {
        return;
    }
    let Ok(all) = db.tracks_of(Source::SoundCloud) else { return };
    let fixed: Vec<Track> = all.values().filter_map(crate::attribution::reparse).collect();
    match db.upsert_tracks(&fixed).and_then(|()| db.set(DONE, "1")) {
        Ok(()) => log::info!("SoundCloud sanatçı tespiti (2): {} kayıt düzeltildi", fixed.len()),
        Err(e) => log::warn!("SoundCloud sanatçı tespiti (2) kaydedilemedi: {e}"),
    }
}

/// Karışımları duruma koy: her biri `ListId::Mix(i)` listesi olarak da açılıp çalınabilir.
fn set_mixes(st: &mut State, mixes: Vec<crate::model::Mix>) {
    st.lists.retain(|id, _| !matches!(id, ListId::Mix(_)));
    for (i, m) in mixes.iter().enumerate() {
        st.lists.insert(ListId::Mix(i), ListState { tracks: Arc::new(m.tracks.clone()), loading: false, error: None });
    }
    st.mixes = mixes;
}

/// Sanatçı sayfasını servisinden çek (anahtar `spotify:artist:…` ya da `sc-user:…`).
/// Sayfa yüklemelerine üst süre (sanatçı, diskografi, albüm): 25 sn'de dönmeyen istek hata olur.
async fn with_page_timeout<T>(f: impl std::future::Future<Output = anyhow::Result<T>>) -> anyhow::Result<T> {
    match tokio::time::timeout(Duration::from_secs(25), f).await {
        Ok(r) => r,
        Err(_) => Err(anyhow::anyhow!(t!("motor.sayfa_zaman_asimi"))),
    }
}

async fn fetch_artist(sp: Option<Arc<Spotify>>, sc: Option<Arc<SoundCloud>>, key: String) -> (String, Option<ArtistPage>) {
    let r = match key.strip_prefix("sc-user:") {
        Some(id) => match &sc {
            Some(sc) => Some(sc.artist_page(id).await),
            None => None,
        },
        None => match &sp {
            Some(sp) => Some(sp.artist_page(&key).await),
            None => None,
        },
    };
    let r = match r {
        Some(Ok(p)) => Some(p),
        Some(Err(e)) => {
            log::warn!("öneri: sanatçı sayfası {key}: {e:#}");
            None
        }
        None => None,
    };
    (key, r)
}

/// Eksik sanatçı sayfalarını (en fazla 6'şar paralel) çek; `pages`'e ekle, yeni gelenleri döner.
async fn fetch_artists(sp: &Option<Arc<Spotify>>, sc: &Option<Arc<SoundCloud>>, keys: Vec<String>, pages: &mut HashMap<String, ArtistPage>) -> Vec<(String, ArtistPage)> {
    let mut seen = HashSet::new();
    let missing: Vec<String> = keys.into_iter().filter(|k| !k.starts_with("ad:") && !pages.contains_key(k) && seen.insert(k.clone())).collect();
    let mut out = Vec::new();
    for chunk in missing.chunks(6) {
        let res = futures::future::join_all(chunk.iter().map(|k| fetch_artist(sp.clone(), sc.clone(), k.clone()))).await;
        for (k, p) in res {
            if let Some(p) = p {
                pages.insert(k.clone(), p.clone());
                out.push((k, p));
            }
        }
    }
    out
}

/// Öneri adayları: tohumların servis benzerlik listeleri (paralel) ve sanatçı ağı (tohum
/// sanatçıların ve benzerlerinin popüler parçaları). Yolda çekilen sanatçı sayfaları ve meta
/// veriler de döner (önbelleğe girsin).
#[allow(clippy::too_many_arguments)]
async fn gather(
    sp: Option<Arc<Spotify>>,
    sc: Option<Arc<SoundCloud>>,
    seeds: &[Track],
    mut pages: HashMap<String, ArtistPage>,
    meta: Arc<HashMap<String, Track>>,
    radio_seeds: usize,
    artist_seeds: usize,
    related: usize,
) -> (Vec<crate::recommend::Candidate>, Vec<(String, ArtistPage)>, Vec<Track>) {
    use crate::recommend::Candidate;
    let mut cands = Vec::new();
    // 1) Servislerin benzerlik listeleri.
    let radios = futures::future::join_all(seeds.iter().take(radio_seeds).map(|s| {
        let (sp, sc, s) = (sp.clone(), sc.clone(), s.clone());
        async move {
            match (s.source, sp, sc) {
                (Source::Spotify, Some(sp), _) => sp.radio(&s.id).await.map(|u| u.into_iter().map(|u| Track::stub(Source::Spotify, u)).collect()).unwrap_or_default(),
                (Source::SoundCloud, _, Some(sc)) => sc.related(&s.id).await.unwrap_or_default(),
                _ => Vec::new(),
            }
        }
    }))
    .await;
    for list in radios {
        for (i, t) in list.into_iter().take(60).enumerate() {
            cands.push(Candidate::radio(t, i));
        }
    }
    // 2) Sanatçı ağı: tohum sanatçılar ve benzerleri.
    let mut artists: Vec<String> = Vec::new();
    for t in seeds {
        let k = t.artist_key();
        if !k.starts_with("ad:") && !artists.contains(&k) {
            artists.push(k);
        }
    }
    artists.truncate(artist_seeds);
    let mut fetched = fetch_artists(&sp, &sc, artists.clone(), &mut pages).await;
    let mut rel: Vec<(String, f32)> = Vec::new();
    for a in &artists {
        if let Some(p) = pages.get(a) {
            for (i, t) in p.top.iter().take(8).enumerate() {
                cands.push(Candidate::artist(t.clone(), 1.0, i));
            }
            for (j, r) in p.related.iter().take(related).enumerate() {
                rel.push((r.key.clone(), 0.92 - 0.07 * j as f32));
            }
        }
    }
    fetched.extend(fetch_artists(&sp, &sc, rel.iter().map(|(k, _)| k.clone()).collect(), &mut pages).await);
    for (k, sim) in rel {
        if let Some(p) = pages.get(&k) {
            for (i, t) in p.top.iter().take(6).enumerate() {
                cands.push(Candidate::artist(t.clone(), sim, i));
            }
        }
    }
    // 3) Yalnız URI olarak gelen Spotify adaylarının meta verisi (sıralı, en fazla 80).
    let mut seen = HashSet::new();
    let missing: Vec<String> = cands
        .iter()
        .filter(|c| c.track.source == Source::Spotify && !c.track.is_loaded() && !meta.contains_key(&c.track.id))
        .map(|c| c.track.id.clone())
        .filter(|id| seen.insert(id.clone()))
        .take(80)
        .collect();
    let metas = match &sp {
        Some(sp) if !missing.is_empty() => sp.tracks_meta(missing).await,
        _ => Vec::new(),
    };
    let by: HashMap<&str, &Track> = metas.iter().map(|t| (t.id.as_str(), t)).collect();
    for c in cands.iter_mut().filter(|c| !c.track.is_loaded()) {
        if let Some(t) = meta.get(&c.track.id).or_else(|| by.get(c.track.id.as_str()).copied()) {
            c.track = t.clone();
        }
    }
    (cands, fetched, metas)
}

/// Karışım kartlarının renkleri.
const MIX_COLORS: [[u8; 3]; 4] = [[30, 215, 96], [168, 120, 255], [255, 138, 76], [64, 170, 255]];

impl Engine {
    /// Günlük karışımlar: kütüphanendeki sanatçılar benzerlik ağına göre kümelenir; her küme
    /// için o sanatçılardan beğendiklerin ve aynı çevreden yeni parçalar harmanlanır. Günde bir
    /// kez hazırlanır (ya da istenince yeniden).
    /// Kadranı kur: tek yerel sorgu, sonra saf `stations::build`. Ağ yok, servis yok — bu yüzden
    /// çevrimdışıyken ve hiçbir servise bağlı değilken de dolu.
    fn build_stations(&mut self) {
        let pool = match self.db.station_pool(1200) {
            Ok(p) => p,
            Err(e) => {
                log::warn!("kadran havuzu okunamadı: {e}");
                return;
            }
        };
        let now = chrono::Local::now().timestamp_millis();
        let stations = crate::stations::build(now, &pool);
        let listened = pool.into_iter().map(|l| (l.track.like_key(), l)).collect();
        let mut st = self.st();
        st.stations = stations;
        st.listened = listened;
    }

    fn build_mixes(&mut self, force: bool) {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        if !force
            && let Some(j) = self.db.get("karisimlar").ok().flatten()
            && let Ok((day, mixes)) = serde_json::from_str::<(String, Vec<crate::model::Mix>)>(&j)
            && day == today
        {
            set_mixes(&mut self.st(), mixes);
            return;
        }
        if self.st().mixes_loading {
            return;
        }
        // İki servis de bağlanmış olsun (biri bağlanırken kurulan karışım o servisin
        // sanatçılarını eksik tanır); bağlanınca yeniden denenir.
        if self.connecting(Source::Spotify) || self.connecting(Source::SoundCloud) {
            if !self.deferred.iter().any(|c| matches!(c, Cmd::BuildMixes(_))) {
                self.deferred.push(Cmd::BuildMixes(force));
            }
            return;
        }
        let (sp, sc) = (self.spotify.clone(), self.soundcloud.clone());
        if sp.is_none() && sc.is_none() {
            return;
        }
        let liked: Vec<Track> = self.st().lists.get(&ListId::LikedAll).map(|l| l.tracks.iter().filter(|t| t.is_loaded()).cloned().collect()).unwrap_or_default();
        if liked.len() < 12 {
            return;
        }
        let profile = self.profile();
        let mut by_artist: HashMap<String, Vec<Track>> = HashMap::new();
        for t in liked {
            by_artist.entry(t.artist_key()).or_default().push(t);
        }
        let mut artists: Vec<(String, f32)> = by_artist
            .iter()
            .filter(|(k, v)| v.len() >= 2 && !k.starts_with("ad:"))
            .map(|(k, v)| (k.clone(), profile.affinity.get(k).copied().unwrap_or(0.0) + v.len() as f32 * 0.001))
            .collect();
        artists.sort_by(|a, b| b.1.total_cmp(&a.1));
        artists.truncate(24);
        if artists.len() < 2 {
            return;
        }
        self.st().mixes_loading = true;
        let mut pages = self.st().artist_pages.clone();
        let tx = self.tx.clone();
        let day = chrono::Datelike::ordinal(&chrono::Local::now()) as usize;
        tokio::spawn(async move {
            let mut fetched = fetch_artists(&sp, &sc, artists.iter().map(|(k, _)| k.clone()).collect(), &mut pages).await;
            let related: HashMap<String, Vec<String>> = artists.iter().filter_map(|(k, _)| pages.get(k).map(|p| (k.clone(), p.related.iter().map(|r| r.key.clone()).collect()))).collect();
            let groups = crate::recommend::clusters(&artists, &related, 4, 5);
            // Her kümenin ilk iki sanatçısının iki benzeri: yeni parçaların kaynağı.
            let extra: Vec<String> = groups.iter().flat_map(|g| g.iter().take(2).flat_map(|a| related.get(a).into_iter().flatten().take(2).cloned())).collect();
            fetched.extend(fetch_artists(&sp, &sc, extra, &mut pages).await);
            let mut mixes = Vec::new();
            for g in groups {
                let total: usize = g.iter().map(|a| by_artist.get(a).map_or(0, |v| v.len())).sum();
                if total < 4 {
                    continue;
                }
                // Tanıdıklar: sanatçılar sırayla, her gün başka parçadan başlayarak.
                let lists: Vec<Vec<Track>> = g
                    .iter()
                    .map(|a| {
                        let mut v = by_artist.get(a).cloned().unwrap_or_default();
                        if !v.is_empty() {
                            let k = day % v.len();
                            v.rotate_left(k);
                        }
                        v
                    })
                    .collect();
                // Tek sanatçılı kümede tanıdıklar azalır, yerini aynı çevreden yeniler alır.
                let per = if lists.len() == 1 { 10 } else { 20 };
                let mut familiar = Vec::new();
                for round in 0..per {
                    for l in &lists {
                        if let Some(t) = l.get(round) {
                            familiar.push(t.clone());
                        }
                    }
                }
                familiar.truncate(20);
                // Yeniler: küme sanatçılarının ve benzerlerinin popülerleri, beğenilmemiş olanlar.
                let mut cands = Vec::new();
                for a in &g {
                    if let Some(p) = pages.get(a) {
                        // Kendi popülerleri de gelir ama aynı çevredeki başkaları biraz önde.
                        for (i, t) in p.top.iter().take(10).enumerate() {
                            cands.push(crate::recommend::Candidate::artist(t.clone(), 0.8, i));
                        }
                        for (j, r) in p.related.iter().take(2).enumerate() {
                            if let Some(rp) = pages.get(&r.key) {
                                for (i, t) in rp.top.iter().take(8).enumerate() {
                                    cands.push(crate::recommend::Candidate::artist(t.clone(), 0.88 - 0.06 * j as f32, i));
                                }
                            }
                        }
                    }
                }
                cands.retain(|c| !profile.liked.contains(&c.track.like_key()));
                let seeds: Vec<Track> = familiar.iter().take(5).cloned().collect();
                let fresh = crate::recommend::rank(cands, &seeds, &profile, crate::recommend::Mode::Mix, 30 - familiar.len().min(20));
                let tracks = crate::recommend::blend(familiar, fresh, 30);
                let artists = g
                    .iter()
                    .map(|k| {
                        let p = pages.get(k);
                        let name = p.map(|p| p.name.clone()).filter(|n| !n.is_empty()).or_else(|| by_artist.get(k).and_then(|v| v.first()).map(|t| t.artist.split(", ").next().unwrap_or(&t.artist).to_string())).unwrap_or_default();
                        crate::model::ArtistRef { key: k.clone(), name, image: p.and_then(|p| p.image.clone()) }
                    })
                    .collect();
                let i = mixes.len();
                mixes.push(crate::model::Mix { title: t!("oneri.gunluk_karisim_n", n = i + 1), artists, tracks, color: MIX_COLORS[i % MIX_COLORS.len()] });
            }
            let r = if mixes.is_empty() { Err("kümelenecek kadar sanatçı yok".to_string()) } else { Ok(mixes) };
            let _ = tx.send(Ev::Mixes(r, fetched));
        });
    }
}


/// Zamansız sözlere verilen satır zamanları (kv `soz_zaman:<parça>`): sözlerin metni değişirse
/// (başka kaynak) uygulanmaz.
#[derive(serde::Serialize, serde::Deserialize)]
struct SavedTiming {
    fp: u64,
    times: Vec<u64>,
    approx: bool,
}

/// Sözlerin yalnız metninden parmak izi (zamanlar hariç).
fn text_fingerprint(lines: &[(u64, String)]) -> u64 {
    let texts: Vec<(u64, String)> = lines.iter().map(|(_, s)| (0, s.clone())).collect();
    crate::lyralign::fingerprint(&texts)
}

/// Aynı playlist listede iki kez görünmesin: ilk kopyası kalır.
///
/// Spotify'ın kök listesi bir playlist'i iki klasörde de sayabiliyor, SoundCloud'un kütüphanesi
/// aynı listeyi hem "senin" hem "beğendiğin" olarak verebiliyor, eski bir önbellekten de ikinci
/// kopya kalmış olabilir. İkinci kopya serviste bulunmadığı için kullanıcı onu silemiyordu.
fn dedupe_playlists(pls: &mut Vec<PlaylistInfo>) {
    let mut seen = HashSet::new();
    pls.retain(|p| seen.insert((p.source, p.id.clone())));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_like_changes_are_noticed() {
        let list = |ids: &[&str]| ids.iter().map(|i| Track::stub(Source::SoundCloud, i.to_string())).collect::<Vec<_>>();
        let head = |ids: &[&str]| ids.iter().map(|i| i.to_string()).collect::<Vec<_>>();
        let ours = list(&["5", "4", "3", "2", "1"]);
        assert!(!likes_head_changed(&ours, &head(&["5", "4", "3"]), false), "aynı baş");
        assert!(!likes_head_changed(&ours, &head(&["4", "5", "3"]), false), "sıra önemsiz");
        assert!(likes_head_changed(&ours, &head(&["6", "5", "4"]), false), "dışarıda beğenildi");
        assert!(likes_head_changed(&ours, &head(&["5", "3", "2"]), false), "dışarıda beğeni kaldırıldı");
        assert!(likes_head_changed(&ours, &head(&["5", "4", "3", "2"]), true), "hepsi sığdı, biri eksik");
        assert!(!likes_head_changed(&ours, &head(&["5", "4"]), false), "kısa sayfa (kayıp parçalar atılmış) yenilemez");
        assert!(!likes_head_changed(&ours, &[], false), "boş yanıt");
        assert!(likes_head_changed(&ours, &[], true), "servisteki son beğeni de kaldırıldı");
        assert!(likes_head_changed(&[], &head(&["1"]), true), "boş listeye ilk beğeni");
    }

    #[test]
    fn legacy_soundcloud_rows_get_real_artists_once() {
        let db = Db::in_memory().unwrap();
        let mut legacy = Track::stub(Source::SoundCloud, "1".into());
        legacy.title = "Young Thug Ft. Offset - Muddy (Unreleased)".into();
        legacy.artist = "THUGGERSHARDDRIVE".into();
        legacy.artist_id = "sc-user:7".into();
        let mut own = Track::stub(Source::SoundCloud, "2".into());
        own.title = "Kendi Parçam".into();
        own.artist = "Sanatçı".into();
        own.artist_id = "sc-user:8".into();
        db.upsert_tracks(&[legacy, own]).unwrap();

        reattribute_soundcloud(&db);
        let t = db.tracks_of(Source::SoundCloud).unwrap();
        let fan = &t["1"];
        assert_eq!(fan.title, "Muddy");
        assert_eq!(fan.artist_links().iter().map(|(n, _)| *n).collect::<Vec<_>>(), ["Young Thug", "Offset"]);
        assert_eq!(fan.uploader(), Some(("THUGGERSHARDDRIVE", "sc-user:7")));
        let own = &t["2"];
        assert_eq!((own.title.as_str(), own.artist.as_str(), own.uploader()), ("Kendi Parçam", "Sanatçı", None));

        // Bir kez çalışır: sonraki açılışlarda kayıtlara dokunmaz.
        let mut later = Track::stub(Source::SoundCloud, "3".into());
        later.title = "Gunna - Top Floor".into();
        later.artist = "kullanici".into();
        db.upsert_tracks(&[later]).unwrap();
        reattribute_soundcloud(&db);
        assert_eq!(db.tracks_of(Source::SoundCloud).unwrap()["3"].title, "Gunna - Top Floor");
    }

    fn png(f: impl Fn(u32, u32) -> u8) -> Vec<u8> {
        let img = image::GrayImage::from_fn(32, 32, |x, y| image::Luma([f(x, y)]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn blank_profile_photo_is_detected() {
        assert!(blank_image(&png(|_, _| 0)), "düz siyah kare boş sayılmalı");
        let corner = |x: u32, y: u32| (x.min(31 - x) + y.min(31 - y) < 3) as u8 * 255;
        assert!(blank_image(&png(corner)), "köşeleri beyaz siyah kare de boş sayılmalı");
        assert!(!blank_image(&png(|x, y| ((x + y) * 4) as u8)), "gerçek görsel boş sayılmamalı");
        assert!(!blank_image(b"bozuk"), "çözülemeyen görsel elenmemeli");
    }

    fn liked(id: &str, src: Source, at: Option<i64>) -> Track {
        Track { added_at: at, ..Track::stub(src, id.into()) }
    }

    #[test]
    fn merged_likes_are_newest_first_across_services() {
        let sp = vec![liked("s1", Source::Spotify, Some(30)), liked("s2", Source::Spotify, Some(10))];
        let sc = vec![liked("c1", Source::SoundCloud, Some(20)), liked("c2", Source::SoundCloud, None)];
        let ids: Vec<String> = merge_liked(vec![&sp, &sc]).into_iter().map(|t| t.id).collect();
        assert_eq!(ids, vec!["s1", "c1", "s2", "c2"]);
    }

    #[test]
    fn interleave_alternates_and_keeps_leftovers() {
        assert_eq!(interleave(vec![1, 3, 5, 7], vec![2, 4]), vec![1, 2, 3, 4, 5, 7]);
        assert_eq!(interleave(Vec::<u8>::new(), vec![9]), vec![9]);
    }

    /// Aynı playlist iki kez gelirse kadranda tek görünsün (kullanıcı ikinci kopyayı
    /// servisten silemiyordu); farklı servislerdeki aynı kimlik ayrı listelerdir.
    #[test]
    fn the_same_playlist_is_listed_once() {
        let p = |src: Source, id: &str, name: &str| PlaylistInfo { source: src, id: id.into(), name: name.into(), ..Default::default() };
        let mut pls = vec![p(Source::SoundCloud, "9", "racks"), p(Source::Spotify, "a", "Başka"), p(Source::SoundCloud, "9", "racks"), p(Source::Spotify, "9", "Aynı kimlik, başka servis")];
        dedupe_playlists(&mut pls);
        assert_eq!(pls.iter().map(|p| (p.source, p.id.as_str())).collect::<Vec<_>>(), [(Source::SoundCloud, "9"), (Source::Spotify, "a"), (Source::Spotify, "9")]);
    }

    #[test]
    fn toasts_dedupe_and_cap() {
        let mut st = State::default();
        st.notify(ToastKind::Error, "a");
        st.notify(ToastKind::Error, "a");
        assert_eq!(st.toasts.len(), 1, "aynı metin üst üste eklenmez");
        for i in 0..6 {
            st.notify(ToastKind::Info, format!("m{i}"));
        }
        let alive: Vec<&str> = st.toasts.iter().filter(|t| t.alive()).map(|t| t.text.as_str()).collect();
        assert_eq!(alive, ["m3", "m4", "m5"], "en fazla 3 bildirim görünür; eskiler çıkış animasyonunda");
        // Anahtarlı bildirim (gizli oturum aç/kapa): art arda gelince yığılmaz, yerini alır.
        st.notify_keyed(ToastKind::Info, "gizli", "Gizli oturum açık");
        st.notify_keyed(ToastKind::Info, "gizli", "Gizli oturum kapandı");
        let keyed: Vec<&str> = st.toasts.iter().filter(|t| t.alive() && t.key == Some("gizli")).map(|t| t.text.as_str()).collect();
        assert_eq!(keyed, ["Gizli oturum kapandı"]);
        assert!(st.toasts.iter().find(|t| t.key == Some("gizli")).unwrap().bumped.is_some());
    }

    #[test]
    fn list_names_and_playing_context() {
        let mut st = State::default();
        st.local_playlists.push(LocalPlaylist { id: 7, name: "Yol".into(), ..Default::default() });
        assert_eq!(st.list_name(&ListId::Local(7)), "Yol");
        assert_eq!(st.list_name(&ListId::LikedAll), "Beğenilen Şarkılar");
        st.context = Some(PlayContext::new(Context::List(ListId::Local(7)), "Yol"));
        assert!(st.is_playing_context(&Context::List(ListId::Local(7))));
        assert!(!st.is_playing_context(&Context::List(ListId::LikedAll)));
    }
}
