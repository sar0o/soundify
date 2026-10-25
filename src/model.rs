//! İki servisin ortak dili: arayüz ve kuyruk sadece bu türleri tanır.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Source {
    #[default]
    Spotify,
    SoundCloud,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Spotify => "Spotify",
            Source::SoundCloud => "SoundCloud",
        }
    }
}

/// Tek bir parça. Spotify'da `id` bir `spotify:track:…` URI'si, SoundCloud'da sayısal parça id'si.
///
/// Spotify beğenileri binlerce URI olarak geliyor; başlık/sanatçı ancak satır
/// ekrana girince çekiliyor. O yüzden `title` boşsa "henüz yüklenmedi" demek.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Track {
    pub source: Source,
    pub id: String,
    pub title: String,
    pub artist: String,
    pub duration_ms: u64,
    pub artwork: Option<String>,
    #[serde(default)]
    pub album: String,
    /// Listeye eklenme zamanı (ms); listeye özgü, parça kimliğinin parçası değil.
    #[serde(default)]
    pub added_at: Option<i64>,
    /// Ana sanatçının kimliği: Spotify'da `spotify:artist:…`, SoundCloud'da `sc-user:<id>`.
    #[serde(default)]
    pub artist_id: String,
}

impl Track {
    pub fn stub(source: Source, id: String) -> Self {
        Self {
            source,
            id,
            title: String::new(),
            artist: String::new(),
            duration_ms: 0,
            artwork: None,
            album: String::new(),
            added_at: None,
            artist_id: String::new(),
        }
    }

    pub fn is_loaded(&self) -> bool {
        !self.title.is_empty()
    }

    /// Kuyruk ve listelerde aynı parçayı tanımak için.
    pub fn key(&self) -> (Source, &str) {
        (self.source, &self.id)
    }

    /// Beğeni kümesindeki anahtar.
    pub fn like_key(&self) -> String {
        format!("{}:{}", self.source.label(), self.id)
    }

    /// Sanatçıyı gruplamak için: kimlik yoksa ad.
    pub fn artist_key(&self) -> String {
        if self.artist_id.is_empty() { format!("ad:{}", self.artist) } else { self.artist_id.clone() }
    }
}

/// Kenar çubuğundaki bir giriş: beğeniler, bir playlist ya da arama sonucu.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ListId {
    Liked(Source),
    /// İki servisin beğenileri tek listede, en yeni önce.
    LikedAll,
    Playlist(Source, String),
    Search,
    /// Soundify'ın kendi (karışık) playlist'i; veritabanı kimliği.
    Local(i64),
    /// Yerel geçmişten: son çalınanlar ve en çok dinlenenler.
    Recent,
    Top,
    /// Çalan parçadan başlatılan radyo.
    Radio,
    /// SoundCloud listeleri: (tür: "trending" | "top", tür kimliği "soundcloud:genres:…").
    Chart(String, String),
}

/// Kuyruğun nereden çaldığı: oynatıcıdaki bağlam bağlantısı ve "çalıyor" göstergeleri için.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Context {
    List(ListId),
    /// Albüm anahtarı (`Route::Album` ile aynı).
    Album(String),
    /// Sanatçı anahtarı.
    Artist(String),
    /// Radyo: tohum parçanın anahtarı.
    Radio(Source, String),
    /// Bağlamsız parçalar (kısayollar, arkadaş etkinliği…).
    Tracks,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayContext {
    pub ctx: Context,
    /// Kullanıcıya görünen ad ("Beğenilen Şarkılar", "Barter 6", "X radyosu").
    pub name: String,
}

impl PlayContext {
    pub fn new(ctx: Context, name: impl Into<String>) -> Self {
        Self { ctx, name: name.into() }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PlaylistInfo {
    pub source: Source,
    pub id: String,
    pub name: String,
    pub description: String,
    pub image: Option<String>,
    pub owner: String,
    pub len: u32,
    /// Servisin kullanıcıya özel ürettiği liste (Spotify daylist/Top Songs, SoundCloud Daily Drops…).
    pub made_for_you: bool,
}

/// Arkadaşın şu an / en son dinlediği (Spotify arkadaş etkinliği).
#[derive(Debug, Clone)]
pub struct Friend {
    pub name: String,
    pub image: Option<String>,
    pub track_id: String,
    pub track: String,
    pub artist: String,
    pub context: String,
    pub cover: Option<String>,
    /// Son dinleme zamanı (ms).
    pub at: i64,
}

pub fn fmt_duration(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Sanatçı ya da albüm sayfasındaki bir yayın kartı.
#[derive(Debug, Clone)]
pub struct AlbumCard {
    pub source: Source,
    /// Spotify: "spotify:album:…"; SoundCloud: playlist kimliği.
    pub id: String,
    pub name: String,
    pub year: Option<i32>,
    /// "Albüm", "Single", "EP", "Playlist"…
    pub kind: &'static str,
    pub image: Option<String>,
    /// Arama sonuçlarında sanatçı adı (sanatçı sayfasında boş).
    pub artist: String,
}

/// Başka bir sanatçıya bağlantı (benzer sanatçılar, arama sonuçları).
#[derive(Debug, Clone)]
pub struct ArtistRef {
    pub key: String,
    pub name: String,
    pub image: Option<String>,
}

impl ArtistRef {
    pub fn source(&self) -> Source {
        if self.key.starts_with("sc-user:") { Source::SoundCloud } else { Source::Spotify }
    }
}

/// Birleşik arama: parçalar `ListId::Search` listesinde, diğer türler burada.
#[derive(Debug, Clone, Default)]
pub struct SearchResults {
    pub query: String,
    pub artists: Vec<ArtistRef>,
    pub albums: Vec<AlbumCard>,
    pub playlists: Vec<PlaylistInfo>,
    /// Spotify'da sanatçı/albüm/playlist araması (pathfinder) başarısız olduysa nedeni.
    pub partial: Option<String>,
}

/// Göz at sayfasındaki kategori kartı (Spotify) ya da SoundCloud rafı.
#[derive(Debug, Clone)]
pub struct BrowseCategory {
    pub source: Source,
    /// Spotify: "spotify:page:…"; SoundCloud: tür kimliği ("soundcloud:genres:…").
    pub uri: String,
    pub title: String,
    pub color: [u8; 3],
    pub image: Option<String>,
}

/// Bir göz at sayfası ya da rafı: başlıklı playlist şeritleri.
#[derive(Debug, Clone, Default)]
pub struct Shelf {
    pub title: String,
    pub playlists: Vec<PlaylistInfo>,
}

/// Servisten çekilen sanatçı sayfası.
#[derive(Debug, Clone, Default)]
pub struct ArtistPage {
    pub key: String,
    pub source: Source,
    pub name: String,
    /// Kare portre (avatar).
    pub image: Option<String>,
    /// Geniş başlık görseli (SoundCloud kapak bandı); yoksa portre kullanılır.
    pub banner: Option<String>,
    pub followers: Option<u64>,
    pub bio: String,
    /// Popüler parçalar.
    pub top: Vec<Track>,
    /// SoundCloud: son yüklenenler.
    pub latest: Vec<Track>,
    pub albums: Vec<AlbumCard>,
    /// Spotify: single ve EP'ler; SoundCloud: playlist'ler.
    pub singles: Vec<AlbumCard>,
    pub related: Vec<ArtistRef>,
    /// Spotify: aylık dinleyici.
    pub monthly: Option<u64>,
    /// Sanatçının öne çıkan ve içinde geçtiği playlist'ler.
    pub playlists: Vec<PlaylistInfo>,
    /// Spotify'da takip ediliyor mu (bilinmiyorsa None).
    pub following: Option<bool>,
    /// Servisteki profil adresi (tarayıcıda açmak ve paylaşmak için).
    pub url: Option<String>,
}

/// Servisten çekilen albüm sayfası (albümün bütün parçaları, sırasıyla).
#[derive(Debug, Clone, Default)]
pub struct AlbumPage {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub artist_key: String,
    pub kind: &'static str,
    pub year: Option<i32>,
    /// "12 Mart 2021"
    pub date: String,
    pub label: String,
    pub image: Option<String>,
    pub tracks: Vec<Track>,
}

/// Kütüphaneden çıkarılan sanatçı özeti ("Top Artists", "Popular artists").
#[derive(Debug, Clone)]
pub struct ArtistInfo {
    pub key: String,
    pub name: String,
    pub source: Source,
    pub image: Option<String>,
    /// Kütüphanedeki parça ve albüm sayısı.
    pub tracks: u32,
    pub albums: u32,
}
