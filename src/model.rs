//! İki servisin ortak dili: arayüz ve kuyruk sadece bu türleri tanır.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Source {
    #[default]
    Spotify,
    SoundCloud,
    /// Kullanıcının bilgisayarındaki dosyalar (kimlik: dosya yolu).
    Local,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Spotify => "Spotify",
            Source::SoundCloud => "SoundCloud",
            Source::Local => "Yerel",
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
    /// Birden çok sanatçılı parçalarda bütün sanatçılar sırasıyla (`encode_artists`). Tek
    /// sanatçıda boş ve bellek ayırmaz; `artist_links` iki durumu da aynı biçimde verir.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub artists: String,
    /// SoundCloud: sanatçı başlıktan çıkarıldıysa parçayı yükleyen hesap (`ad\u{1f}sc-user:…`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub uploader: String,
}

/// Sanatçılar arası ve ad–kimlik arası ayraçlar (adlarda geçmeyen denetim karakterleri).
const ARTIST_SEP: char = '\u{1e}';
const FIELD_SEP: char = '\u{1f}';

/// (ad, kimlik) listesini `Track::artists` biçimine çevirir; tek sanatçıda boş döner.
pub fn encode_artists<'a>(list: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let list: Vec<(&str, &str)> = list.into_iter().collect();
    if list.len() < 2 {
        return String::new();
    }
    list.iter().map(|(n, id)| format!("{n}{FIELD_SEP}{id}")).collect::<Vec<_>>().join(&ARTIST_SEP.to_string())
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
            artists: String::new(),
            uploader: String::new(),
        }
    }

    /// Parçayı yükleyen (sanatçıdan farklıysa): (ad, `sc-user:…`).
    pub fn set_uploader(&mut self, name: &str, id: &str) {
        self.uploader = format!("{name}{FIELD_SEP}{id}");
    }

    pub fn uploader(&self) -> Option<(&str, &str)> {
        self.uploader.split_once(FIELD_SEP).filter(|(n, _)| !n.is_empty())
    }

    /// Parçanın bütün sanatçıları: (ad, kimlik). Kimlik bilinmiyorsa boş.
    pub fn artist_links(&self) -> Vec<(&str, &str)> {
        if self.artists.is_empty() {
            return vec![(self.artist.as_str(), self.artist_id.as_str())];
        }
        self.artists.split(ARTIST_SEP).map(|a| a.split_once(FIELD_SEP).unwrap_or((a, ""))).collect()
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
    /// Playlist'e parça bulma araması (sorguyla): arama sayfasının sonuçlarını ezmez.
    Find(String),
    /// Podcast'in bölümleri (`spotify:show:…`) ve "Bölümlerin" (daha sonra dinle).
    Show(String),
    Episodes,
    /// Soundify'ın kendi (karışık) playlist'i; veritabanı kimliği.
    Local(i64),
    /// Yerel geçmişten: son çalınanlar ve en çok dinlenenler.
    Recent,
    Top,
    /// Çalan parçadan başlatılan radyo.
    Radio,
    /// Radyo sayfasında açılan (henüz çalmayan) istasyon; adı ve tohumu `State::station`.
    Station,
    /// Yerel klasörlerdeki müzik dosyaları.
    LocalFiles,
    /// SoundCloud listeleri: (tür: "trending" | "top", tür kimliği "soundcloud:genres:…").
    Chart(String, String),
    /// SoundCloud sanatçısının bütün yüklemeleri ve repostları (sanatçı anahtarı `sc-user:…`).
    ArtistTracks(String),
    ArtistReposts(String),
    /// Günlük karışım (sırası).
    Mix(usize),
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
    /// Parça eklenip çıkarılabilir mi (Spotify: sahibi sensin ya da ortak liste).
    #[serde(default)]
    pub editable: bool,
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
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AlbumCard {
    pub source: Source,
    /// Spotify: "spotify:album:…"; SoundCloud: playlist kimliği.
    pub id: String,
    pub name: String,
    pub year: Option<i32>,
    /// "Albüm", "Single", "EP", "Playlist"…
    #[serde(deserialize_with = "static_kind")]
    pub kind: Kind,
    pub image: Option<String>,
    /// Arama sonuçlarında sanatçı adı (sanatçı sayfasında boş).
    pub artist: String,
    /// Sanatçılar ve sayfa anahtarları (karttaki adlar tıklanınca sanatçıya gider).
    pub artists: Vec<(String, String)>,
    /// Yayın tarihi, okunur ("11 Eylül 2026"; yalnız yıl biliniyorsa yıl).
    pub date: String,
    pub tracks: Option<u32>,
}

/// Takma ad: serde `&'static str` alanını ödünç alma sanıp `'de: 'static` istemesin.
pub type Kind = &'static str;

/// Diskteki önbellekten okunan yayın türü: bilinen adlar sabit dizgeye döner, bilinmeyen
/// (az sayıda) tür bir kez sızdırılır.
fn static_kind<'de, D: serde::Deserializer<'de>>(d: D) -> Result<&'static str, D::Error> {
    let k = String::deserialize(d)?;
    Ok(match k.as_str() {
        "" => "",
        "Albüm" => "Albüm",
        "Single" => "Single",
        "EP" => "EP",
        "Derleme" => "Derleme",
        "Playlist" => "Playlist",
        _ => {
            static EXTRA: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
            let mut extra = EXTRA.lock().unwrap();
            match extra.iter().find(|e| **e == k) {
                Some(e) => e,
                None => {
                    let e: &'static str = Box::leak(k.into_boxed_str());
                    extra.push(e);
                    e
                }
            }
        }
    })
}

impl AlbumCard {
    /// Yayın türünün seçili dildeki adı (`kind` Türkçe kimliktir; sayfalar onunla süzer).
    pub fn kind_label(&self) -> &'static str {
        match self.kind {
            "Albüm" => t!("model.tur_album"),
            "Derleme" => t!("model.tur_derleme"),
            k => k,
        }
    }
}

/// Sanatçının bütün yayınları (diskografi sayfası).
#[derive(Debug, Clone, Default)]
pub struct Discography {
    pub items: Vec<AlbumCard>,
    pub loading: bool,
    pub error: Option<String>,
}

/// Başka bir sanatçıya bağlantı (benzer sanatçılar, arama sonuçları).
#[derive(Debug, Clone, Serialize, Deserialize)]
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

/// "Yenilikler": takip edilen sanatçının yeni yayını.
#[derive(Debug, Clone)]
pub struct NewRelease {
    pub card: AlbumCard,
    /// Yayın günü "YYYY-AA-GG" (sıralama ve gruplama için).
    pub day: String,
    pub artist_key: String,
    pub artist_name: String,
    pub artist_image: Option<String>,
}

impl ArtistPage {
    /// Spotify'ın zengin özeti gelmemiş (yedek meta verisiyle kurulmuş) eksik sayfa:
    /// aylık dinleyici yok ya da popüler parça/yayın hiç yok.
    pub fn is_thin(&self) -> bool {
        self.source == Source::Spotify && (self.monthly.is_none() || self.top.is_empty() && self.albums.is_empty() && self.singles.is_empty())
    }
}

/// Servisten çekilen sanatçı sayfası (diskte önbelleklenir: kv `sanatci_sayfa:<anahtar>`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ArtistPage {
    pub key: String,
    pub source: Source,
    pub name: String,
    /// Kare portre (avatar).
    pub image: Option<String>,
    /// Geniş başlık görseli (SoundCloud kapak bandı); yoksa portre kullanılır.
    pub banner: Option<String>,
    /// Spotify sanatçı galerisi (fotoğraflar; büyük oynatıcının "sanatçı" zemini).
    pub gallery: Vec<String>,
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
    /// Servisin doğrulanmış rozeti.
    pub verified: bool,
    /// Spotify: dünya sıralaması; şehirler (şehir, ülke kodu, dinleyici).
    pub world_rank: Option<u32>,
    pub top_cities: Vec<(String, String, u64)>,
    /// Dış bağlantılar (ad, adres): Instagram, web sitesi…
    pub links: Vec<(String, String)>,
    /// Popüler parçaların dinlenme sayıları (`top` ile aynı sırada; bilinmiyorsa boş).
    pub top_plays: Vec<u64>,
    /// Son yayın, öne çıkan yayınlar, derlemeler, "şurada da var".
    pub latest_release: Option<AlbumCard>,
    pub popular: Vec<AlbumCard>,
    pub compilations: Vec<AlbumCard>,
    pub appears_on: Vec<AlbumCard>,
    /// Toplam yayın sayısı (albüm, single/EP, derleme): "Tümünü göster" için.
    pub totals: [u32; 3],
    /// Sayfa rengi (servisin kapaktan çıkardığı), başlık degradesi için.
    pub color: Option<[u8; 3]>,
    /// SoundCloud: şehir/ülke, takip edilen, parça ve playlist sayısı.
    pub location: String,
    pub followings: Option<u64>,
    pub track_count: Option<u64>,
    pub playlist_count: Option<u64>,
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
    /// Bütün sanatçılar (ad, anahtar).
    pub artists: Vec<(String, String)>,
    /// Telif satırları ("© 2020 …", "℗ 2020 …").
    pub copyright: Vec<String>,
}

/// Şarkı sözleri (Spotify ya da LRCLIB). Zamanlı ise her satırın başlangıcı (ms).
/// Serde: bulunan sözler veritabanında saklanır (kv `soz_onbellek:<id>`), her açılışta çekilmez.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Lyrics {
    pub synced: bool,
    pub lines: Vec<(u64, String)>,
    /// Kelime zamanları (satır başına: kelimenin başladığı an, satırdaki karakter konumu).
    /// Yalnız kelime eşitlemeli sözlerde dolu; yoksa boş.
    pub words: Vec<Vec<(u64, u16)>>,
    /// Sağlayıcı ("Musixmatch", "LRCLIB").
    pub provider: String,
    /// Spotify'ın bu parçanın söz ekranı için seçtiği zemin rengi.
    pub color: Option<[u8; 3]>,
    /// Zamanlama başka bir kayıttan uyarlandı (süresi farklı yükleme, hızlandırılmış/yavaşlatılmış
    /// sürüm): kabaca doğru, kullanıcı kaydırabilir.
    pub approx: bool,
    /// Zamanların ait olduğu kaydın süresi (ölçeklendiyse ölçekli, ms); bilinmiyorsa 0. Sesle
    /// eşlemede hız ipucu: süreler oranı hızlandırılmış/yavaşlatılmış yüklemeyi ele verir.
    pub span_ms: u64,
    /// Zamanlar bu sesin dinlenmesinden (`transcribe`): sesten yazıldı ya da duyulan kelimelerle
    /// eşlendi. Eşitleme ayarları bu sürüm için ayrı tutulur.
    pub heard: bool,
}

/// Podcast (Spotify "show").
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Show {
    /// `spotify:show:…`
    pub uri: String,
    pub name: String,
    pub publisher: String,
    pub image: Option<String>,
    #[serde(default)]
    pub description: String,
}

/// Podcast sayfası: şov ve bölümleri (en yeni önce). Bölümler çalınabilsin diye parça olarak:
/// kimlik `spotify:episode:…`, `artist` şovun adı, `album` yayın tarihi metni.
#[derive(Debug, Clone, Default)]
pub struct ShowPage {
    pub show: Show,
    pub episodes: Vec<Track>,
    /// Bölüm açıklamaları (kimlikle).
    pub notes: std::collections::HashMap<String, String>,
}

/// Künyede bir rol grubu: (grup adı, kişiler: ad, rol, sanatçı anahtarı).
pub type CreditGroup = (String, Vec<(String, String, String)>);

/// Parçanın künyesi: rol grupları (ad → katkıda bulunanlar: ad, rol, sanatçı anahtarı) ve
/// plak şirketleri.
#[derive(Debug, Clone, Default)]
pub struct Credits {
    pub groups: Vec<CreditGroup>,
    pub sources: Vec<String>,
}

/// SoundCloud parça yorumu: parçanın neresine yazıldıysa o an (ms).
#[derive(Debug, Clone)]
pub struct Comment {
    pub user: String,
    pub avatar: Option<String>,
    pub body: String,
    pub at_ms: u64,
}

/// Kendi profilin (Spotify profil sayfası + SoundCloud sayıları).
#[derive(Debug, Clone, Default)]
pub struct MyProfile {
    pub followers: Option<u64>,
    pub following: Option<u64>,
    pub playlists_total: Option<u64>,
    pub public_playlists: Vec<PlaylistInfo>,
    pub recent_artists: Vec<ArtistRef>,
    /// SoundCloud: (takipçi, takip, beğeni) sayıları.
    pub sc_counts: Option<(u64, u64, u64)>,
    pub sc_url: Option<String>,
}

/// Günlük karışım: öneri motorunun kütüphanendeki bir sanatçı kümesinden ürettiği liste
/// (tanıdık parçalar + o çevreden yeniler).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mix {
    pub title: String,
    pub artists: Vec<ArtistRef>,
    pub tracks: Vec<Track>,
    /// Kartın vurgu rengi.
    pub color: [u8; 3],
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artist_links_roundtrip() {
        let mut t = Track { artist: "Young Thug, Duke".into(), artist_id: "spotify:artist:a".into(), ..Track::stub(Source::Spotify, "x".into()) };
        assert_eq!(t.artist_links(), vec![("Young Thug, Duke", "spotify:artist:a")], "liste yoksa tek bağlantı");
        t.artists = encode_artists([("Tyler, The Creator", "spotify:artist:t"), ("Duke", "spotify:artist:b")]);
        assert_eq!(t.artist_links(), vec![("Tyler, The Creator", "spotify:artist:t"), ("Duke", "spotify:artist:b")], "virgüllü ad bölünmemeli");
        assert!(encode_artists([("Tek", "id")]).is_empty(), "tek sanatçıda bellek ayrılmamalı");
    }
}
