//! SoundCloud: web uygulamasının kendi API'si (api-v2) ve HLS akışının native çözümü.
//!
//! Kimlik: tarayıcı oturumundaki `oauth_token`. ayar dizinindeki `soundcloud.json` yoksa
//! sc-likes-bot'un kaydettiği token kullanılır. `client_id` gizli değil, soundcloud.com'un
//! JS paketlerinde duruyor; bayatlayınca (401/403) yeniden kazınır.

use std::{sync::RwLock, time::Duration};

use anyhow::{Result, anyhow, bail};
use futures::StreamExt;
use serde_json::Value;

use crate::model::{AlbumCard, ArtistPage, ArtistRef, PlaylistInfo, Shelf, Source, Track};

const API: &str = "https://api-v2.soundcloud.com";

/// Oturum token'ı yalnız SoundCloud'un kendi API'sine gider: sunucunun verdiği adresler
/// (`next_href`, akış adresi) başka bir sunucuyu gösterse bile token oraya gönderilmez.
fn ensure_api(url: &str) -> Result<()> {
    let ok = reqwest::Url::parse(url).is_ok_and(|u| u.scheme() == "https" && matches!(u.host_str(), Some("api-v2.soundcloud.com" | "api.soundcloud.com")));
    if !ok {
        bail!("SoundCloud API dışı adres reddedildi");
    }
    Ok(())
}

/// SoundCloud listelerinin (charts) türleri: (tür kimliği, görünen ad).
pub const GENRES: &[(&str, &str)] = &[
    ("soundcloud:genres:all-music", "Tüm müzik"),
    ("soundcloud:genres:hiphoprap", "Hip-hop & Rap"),
    ("soundcloud:genres:electronic", "Elektronik"),
    ("soundcloud:genres:pop", "Pop"),
    ("soundcloud:genres:rbsoul", "R&B & Soul"),
    ("soundcloud:genres:house", "House"),
    ("soundcloud:genres:techno", "Techno"),
    ("soundcloud:genres:drumbass", "Drum & Bass"),
    ("soundcloud:genres:dubstep", "Dubstep"),
    ("soundcloud:genres:alternativerock", "Alternatif rock"),
    ("soundcloud:genres:indie", "Indie"),
    ("soundcloud:genres:latin", "Latin"),
    ("soundcloud:genres:reggaeton", "Reggaeton"),
    ("soundcloud:genres:dancehall", "Dancehall"),
    ("soundcloud:genres:ambient", "Ambient"),
    ("soundcloud:genres:classical", "Klasik"),
];

/// Türün seçili dildeki adı (`GENRES`'teki ad Türkçedir); bilinmeyen tür "Tüm müzik".
pub fn genre_name(id: &str) -> &'static str {
    match id {
        "soundcloud:genres:electronic" => t!("soundcloud.tur_elektronik"),
        "soundcloud:genres:alternativerock" => t!("soundcloud.tur_alternatif_rock"),
        "soundcloud:genres:classical" => t!("soundcloud.tur_klasik"),
        "soundcloud:genres:all-music" => t!("soundcloud.tur_tum_muzik"),
        _ => GENRES.iter().find(|(g, _)| *g == id).map(|(_, n)| *n).unwrap_or_else(|| t!("soundcloud.tur_tum_muzik")),
    }
}

/// Sorgu parametrelerini doğru kodlanmış bir adrese çevirir ("&", "#", "?" içeren aramalar).
fn url(path: &str, params: &[(&str, &str)]) -> String {
    reqwest::Url::parse_with_params(&format!("{API}{path}"), params).map(|u| u.to_string()).unwrap_or_else(|_| format!("{API}{path}"))
}
const UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

pub struct SoundCloud {
    http: reqwest::Client,
    token: String,
    client_id: RwLock<String>,
    /// client_id tazelemesi tek seferde: aynı anda düşen istekler sayfayı ayrı ayrı kazımasın.
    refreshing: tokio::sync::Mutex<()>,
    user_id: u64,
    pub username: String,
    pub avatar: Option<String>,
    /// Hesabın (takipçi, takip, beğenilen parça) sayıları ve profil adresi.
    pub counts: (u64, u64, u64),
    pub permalink: Option<String>,
}

fn read_json(path: std::path::PathBuf) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn token_file() -> std::path::PathBuf {
    crate::config_dir().join("soundcloud.json")
}

/// Kendi dosyası varsa yalnız o (çıkışta token boşaltılır); yoksa sc-likes-bot'un ayarı.
fn load_token() -> Option<String> {
    let token = |v: Value| v["token"].as_str().map(str::trim).filter(|t| !t.is_empty()).map(String::from);
    if token_file().exists() {
        return read_json(token_file()).and_then(token);
    }
    read_json(dirs::home_dir()?.join(".config/sc-likes-bot/config.json")).and_then(token)
}

/// SoundCloud hesabın kendisi (`/me`) için token'ı reddetti: oturum gerçekten kapanmış, yeniden
/// giriş gerekir. Diğer hatalar geçicidir (ağ, hız sınırı): kendiliğinden yeniden denenir.
#[derive(Debug)]
pub struct TokenRejected;

impl std::fmt::Display for TokenRejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&t!("soundcloud.token_reddedildi"))
    }
}

impl std::error::Error for TokenRejected {}

/// Kayıtlı token var mı (açılışta bağlanmayı denemeye değer mi).
pub fn has_token() -> bool {
    load_token().is_some()
}

/// Çıkış: token boşaltılır (sc-likes-bot'unki de artık kullanılmaz).
pub fn forget_token() {
    let _ = crate::write_private(&token_file(), br#"{"token": null}"#);
}

/// Tarayıcıdan kopyalanan `oauth_token`'ı ayıkla: çerez satırı ("oauth_token=2-…"), tırnak ya da
/// "OAuth 2-…" başlığı olarak yapıştırılmış olabilir.
pub fn clean_token(raw: &str) -> String {
    let t = raw.trim().trim_matches(['"', '\'', ';', ' ']);
    let t = t.rsplit("oauth_token=").next().unwrap_or(t);
    let t = t.strip_prefix("OAuth ").unwrap_or(t);
    t.split([';', ' ', '\n']).next().unwrap_or("").trim().to_string()
}

fn cached_client_id() -> Option<String> {
    let own = std::fs::read_to_string(crate::config_dir().join("sc_client_id")).ok();
    let bot = read_json(dirs::home_dir()?.join(".config/sc-likes-bot/state.json"))
        .and_then(|v| v["clientId"].as_str().map(String::from));
    own.map(|s| s.trim().to_string()).filter(|s| s.len() == 32).or(bot)
}

async fn scrape_client_id(http: &reqwest::Client) -> Result<String> {
    let html = http.get("https://soundcloud.com/").send().await?.text().await?;
    let script_re = regex::Regex::new(r#"https://a-v2\.sndcdn\.com/assets/[^"']+\.js"#)?;
    let id_re = regex::Regex::new(r#"client_id\s*:\s*"([0-9a-zA-Z]{32})""#)?;
    let mut scripts: Vec<&str> = script_re.find_iter(&html).map(|m| m.as_str()).collect();
    scripts.dedup();
    // client_id son paketlerde geçiyor; sondan başa taramak daha çabuk.
    for url in scripts.iter().rev() {
        let Ok(resp) = http.get(*url).send().await else { continue };
        let Ok(js) = resp.text().await else { continue };
        if let Some(c) = id_re.captures(&js) {
            let id = c[1].to_string();
            let _ = std::fs::write(crate::config_dir().join("sc_client_id"), &id);
            return Ok(id);
        }
    }
    bail!(t!("soundcloud.client_id_yok"))
}

/// API yanıtındaki parça. Sanatçı başlıktan çıkarılır (hayran yüklemelerinde yükleyen değil
/// asıl sanatçı; bkz. `attribution`); yükleyen ayrıca tutulur.
fn to_track(t: &Value) -> Option<Track> {
    let title = t["title"].as_str()?;
    let artwork = t["artwork_url"]
        .as_str()
        .or_else(|| t["user"]["avatar_url"].as_str())
        .map(String::from);
    let user = t["user"]["username"].as_str().unwrap_or("");
    let user_id = t["user"]["id"].as_u64().map(|i| format!("sc-user:{i}")).unwrap_or_default();
    let mut track = Track {
        source: Source::SoundCloud,
        id: t["id"].as_u64()?.to_string(),
        title: String::new(),
        artist: String::new(),
        duration_ms: t["full_duration"].as_u64().or(t["duration"].as_u64()).unwrap_or(0),
        artwork,
        album: t["publisher_metadata"]["album_title"].as_str().unwrap_or("").to_string(),
        added_at: None,
        artist_id: String::new(),
        artists: String::new(),
        uploader: String::new(),
    };
    crate::attribution::apply(&mut track, title, (user, &user_id), t["publisher_metadata"]["artist"].as_str());
    Some(track)
}

fn to_artist(u: &Value) -> Option<ArtistRef> {
    Some(ArtistRef {
        key: format!("sc-user:{}", u["id"].as_u64()?),
        name: u["username"].as_str()?.to_string(),
        image: u["avatar_url"].as_str().map(|a| a.replace("-large.", "-t300x300.")),
    })
}

/// "2024-06-22T10:00:00Z" → ms.
fn parse_time(v: &Value) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(v.as_str()?).ok().map(|d| d.timestamp_millis())
}

fn to_playlist(p: &Value, made_for_you: bool) -> Option<PlaylistInfo> {
    // Sistem listelerinin (Daily Drops vb.) kimliği URN; normal listelerin sayısal id.
    let id = p["urn"].as_str().filter(|u| u.contains("system-playlists")).map(String::from).or_else(|| p["id"].as_u64().map(|i| i.to_string()))?;
    let image = p["artwork_url"]
        .as_str()
        .or_else(|| p["calculated_artwork_url"].as_str())
        .map(|a| a.replace("-large.", "-t500x500."));
    Some(PlaylistInfo {
        source: Source::SoundCloud,
        id,
        name: p["title"].as_str()?.to_string(),
        description: p["short_description"].as_str().or(p["description"].as_str()).unwrap_or("").to_string(),
        image,
        owner: p["user"]["username"].as_str().or(p["made_for"]["username"].as_str()).unwrap_or("").to_string(),
        len: p["track_count"].as_u64().unwrap_or(0) as u32,
        made_for_you,
        editable: false,
    })
}

impl SoundCloud {
    pub async fn connect() -> Result<Self> {
        let token = load_token().ok_or_else(|| anyhow!(t!("soundcloud.hesap_bagli_degil")))?;
        Self::connect_with(token).await
    }

    /// Kurulum ekranında yapıştırılan token: doğrulanırsa (`/me` yanıt verirse) kaydedilir.
    pub async fn login(raw: &str) -> Result<Self> {
        let token = clean_token(raw);
        if token.len() < 20 {
            bail!(t!("soundcloud.token_bicimi"));
        }
        let sc = Self::connect_with(token.clone()).await.map_err(|e| anyhow!(t!("soundcloud.token_kabul_edilmedi", e = format!("{e:#}"))))?;
        crate::write_private(&token_file(), serde_json::json!({ "token": token }).to_string().as_bytes())?;
        Ok(sc)
    }

    async fn connect_with(token: String) -> Result<Self> {
        let http = reqwest::Client::builder().user_agent(UA).timeout(Duration::from_secs(20)).build()?;
        let client_id = match cached_client_id() {
            Some(c) => c,
            None => scrape_client_id(&http).await?,
        };
        let mut sc = Self { http, token, client_id: RwLock::new(client_id), refreshing: tokio::sync::Mutex::new(()), user_id: 0, username: String::new(), avatar: None, counts: (0, 0, 0), permalink: None };
        let me = sc.get(&format!("{API}/me")).await?;
        sc.user_id = me["id"].as_u64().ok_or_else(|| anyhow!(t!("soundcloud.me_beklenmedik")))?;
        sc.username = me["username"].as_str().unwrap_or("").to_string();
        sc.avatar = me["avatar_url"].as_str().map(|a| a.replace("-large.", "-t200x200."));
        sc.counts = (me["followers_count"].as_u64().unwrap_or(0), me["followings_count"].as_u64().unwrap_or(0), me["likes_count"].as_u64().or(me["public_favorites_count"].as_u64()).unwrap_or(0));
        sc.permalink = me["permalink_url"].as_str().map(String::from);
        Ok(sc)
    }

    /// Yazma isteği (PUT/DELETE). Yalnızca beğenme gibi kullanıcının kendi hesabındaki işlemler.
    /// `get` gibi dayanıklı: 401/403'te client_id tazelenir, 429/5xx'te kısa bekleyip yinelenir.
    async fn write(&self, method: reqwest::Method, url: &str) -> Result<()> {
        ensure_api(url)?;
        let mut last = reqwest::StatusCode::OK;
        for attempt in 0..3 {
            let cid = self.client_id.read().unwrap().clone();
            let resp = self
                .http
                .request(method.clone(), format!("{url}?client_id={cid}"))
                .header("Authorization", format!("OAuth {}", self.token))
                .header("Origin", "https://soundcloud.com")
                .send()
                .await?;
            let status = resp.status();
            if status.is_success() {
                return Ok(());
            }
            last = status;
            if status == 401 || status == 403 {
                self.refresh_client_id(&cid).await?;
            }
            if retryable(status) && attempt < 2 {
                tokio::time::sleep(Duration::from_millis(400 + 600 * attempt as u64)).await;
                continue;
            }
            break;
        }
        Err(self.failure(url, last))
    }

    /// Bayat client_id'yi tazele; başka bir istek az önce tazelediyse bekleyip onunkini kullan.
    async fn refresh_client_id(&self, used: &str) -> Result<()> {
        let _one = self.refreshing.lock().await;
        if *self.client_id.read().unwrap() != used {
            return Ok(());
        }
        *self.client_id.write().unwrap() = scrape_client_id(&self.http).await?;
        Ok(())
    }

    /// Başarısız isteğin kullanıcıya söylenecek hâli. "Token reddedildi" (yeniden giriş) yalnız
    /// hesabın kendisi (`/me`) yetki vermediğinde; geri kalanlar geçici sayılır (403 çoğunlukla
    /// SoundCloud'un hız sınırı ya da bot korumasıdır, oturum kapanmış değildir).
    fn failure(&self, url: &str, status: reqwest::StatusCode) -> anyhow::Error {
        if status == 401 && own_account(url) {
            anyhow::Error::new(TokenRejected)
        } else {
            anyhow!(t!("soundcloud.gecici", kod = status.as_u16().to_string()))
        }
    }

    pub async fn set_liked(&self, track_id: &str, liked: bool) -> Result<()> {
        let url = format!("{API}/users/{}/track_likes/{track_id}", self.user_id);
        self.write(if liked { reqwest::Method::PUT } else { reqwest::Method::DELETE }, &url).await
    }

    /// "Fans also like": web oynatıcının otomatik devam (autoplay) kaynağı.
    pub async fn related(&self, track_id: &str) -> Result<Vec<Track>> {
        let r = self.get(&format!("{API}/tracks/{track_id}/related?user_id={}&limit=50", self.user_id)).await?;
        Ok(r["collection"].as_array().map(|a| a.iter().filter_map(to_track).collect()).unwrap_or_default())
    }

    /// Parçanın gerçek dalga formu: `waveform_url` → `{width, height, samples[]}`; 0..1'e
    /// normalize edilip `n` çubuğa indirgenir. Yetki gerektirmeyen sabit bir dosya.
    pub async fn waveform(&self, track_id: &str, n: usize) -> Result<Vec<f32>> {
        let t = self.get(&format!("{API}/tracks/{track_id}")).await?;
        let url = t["waveform_url"].as_str().ok_or_else(|| anyhow!("dalga formu yok"))?.replace(".png", ".json");
        let w: Value = self.http.get(url).send().await?.json().await?;
        let h = w["height"].as_f64().unwrap_or(140.0) as f32;
        let samples: Vec<f32> = w["samples"].as_array().map(|a| a.iter().filter_map(|v| v.as_f64()).map(|v| v as f32 / h).collect()).unwrap_or_default();
        if samples.is_empty() {
            bail!("dalga formu boş");
        }
        Ok((0..n)
            .map(|i| {
                let a = i * samples.len() / n;
                let b = ((i + 1) * samples.len() / n).max(a + 1).min(samples.len());
                samples[a..b].iter().cloned().fold(0.0, f32::max)
            })
            .collect())
    }

    /// Sanatçı (yükleyici) sayfası: profil (şehir, sayılar, doğrulama, web profilleri),
    /// popüler ve son parçalar, albümler, playlist'ler, benzer sanatçılar. Alt istekler paralel;
    /// biri başarısız olursa o bölüm boş kalır.
    pub async fn artist_page(&self, user_id: &str) -> Result<ArtistPage> {
        let u = format!("{API}/users/{user_id}");
        let urls = [
            u.clone(),
            format!("{u}/toptracks?limit=50"),
            format!("{u}/tracks?limit=20"),
            format!("{u}/albums?limit=24"),
            format!("{u}/playlists_without_albums?limit=24"),
            format!("{u}/relatedartists?limit=16"),
            format!("{API}/users/soundcloud:users:{user_id}/web-profiles"),
        ];
        let (user, top, latest, albums, lists, related, web) =
            futures::join!(self.get(&urls[0]), self.get(&urls[1]), self.get(&urls[2]), self.get(&urls[3]), self.get(&urls[4]), self.get(&urls[5]), self.get(&urls[6]));
        let user = user?;
        let coll = |v: Result<Value>| v.ok().and_then(|v| v["collection"].as_array().cloned()).unwrap_or_default();
        let big = |v: &Value| v.as_str().map(|a| a.replace("-large.", "-t500x500."));
        let location = [user["city"].as_str().unwrap_or(""), user["country_code"].as_str().unwrap_or("")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
        let links = web
            .ok()
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|l| {
                let url = l["url"].as_str()?.to_string();
                let title = l["title"].as_str().filter(|t| !t.is_empty()).or(l["network"].as_str()).unwrap_or(t!("soundcloud.baglanti"));
                Some((title.to_string(), url))
            })
            .collect();
        let albums: Vec<AlbumCard> = coll(albums).iter().filter_map(|p| sc_release(p, "Albüm")).collect();
        let singles: Vec<AlbumCard> = coll(lists).iter().filter_map(|p| sc_release(p, "Playlist")).collect();
        Ok(ArtistPage {
            key: format!("sc-user:{user_id}"),
            source: Source::SoundCloud,
            name: user["username"].as_str().unwrap_or("").to_string(),
            image: big(&user["avatar_url"]).filter(|a| !a.contains("default_avatar")),
            banner: user["visuals"]["visuals"][0]["visual_url"].as_str().map(String::from),
            followers: user["followers_count"].as_u64(),
            followings: user["followings_count"].as_u64(),
            track_count: user["track_count"].as_u64(),
            playlist_count: user["playlist_count"].as_u64(),
            verified: user["verified"].as_bool().or(user["badges"]["verified"].as_bool()).unwrap_or(false),
            location,
            bio: user["description"].as_str().unwrap_or("").trim().to_string(),
            links,
            top: coll(top).iter().filter_map(to_track).collect(),
            latest: coll(latest).iter().filter_map(to_track).collect(),
            latest_release: albums.first().cloned(),
            albums,
            singles,
            related: coll(related).iter().filter_map(to_artist).collect(),
            url: user["permalink_url"].as_str().map(String::from),
            ..Default::default()
        })
    }

    /// Parçanın yorumları, parçadaki zamanına göre sıralı (en fazla 400).
    pub async fn comments(&self, track_id: &str) -> Result<Vec<crate::model::Comment>> {
        let mut items = Vec::new();
        let mut next = Some(format!("{API}/tracks/{track_id}/comments?threaded=0&filter_replies=0&limit=200&linked_partitioning=1"));
        while let Some(url) = next.take() {
            let page = self.get(&url).await?;
            items.extend(page["collection"].as_array().cloned().unwrap_or_default());
            next = page["next_href"].as_str().map(String::from).filter(|_| items.len() < 400);
        }
        let mut out: Vec<crate::model::Comment> = items
            .iter()
            .filter_map(|c| {
                Some(crate::model::Comment {
                    user: c["user"]["username"].as_str()?.to_string(),
                    avatar: c["user"]["avatar_url"].as_str().filter(|a| !a.contains("default_avatar")).map(String::from),
                    body: c["body"].as_str()?.trim().to_string(),
                    at_ms: c["timestamp"].as_u64().unwrap_or(0),
                })
            })
            .collect();
        out.sort_by_key(|c| c.at_ms);
        Ok(out)
    }

    /// Sanatçının bütün yüklemeleri, en yeni önce.
    pub async fn user_tracks(&self, user_id: &str) -> Result<Vec<Track>> {
        let items = self.paginate(format!("{API}/users/{user_id}/tracks?limit=200&linked_partitioning=1")).await?;
        Ok(items.iter().filter_map(to_track).collect())
    }

    /// Sanatçının repostladığı parçalar (playlist repostları atlanır).
    pub async fn user_reposts(&self, user_id: &str) -> Result<Vec<Track>> {
        let items = self.paginate(format!("{API}/stream/users/{user_id}/reposts?limit=100&linked_partitioning=1")).await?;
        Ok(items.iter().filter_map(|i| to_track(&i["track"])).collect())
    }

    /// Sanatçının bütün albümleri ve playlist'leri (diskografi sayfası).
    pub async fn user_releases(&self, user_id: &str) -> Result<Vec<AlbumCard>> {
        let (albums, lists) = futures::join!(
            self.paginate(format!("{API}/users/{user_id}/albums?limit=50&linked_partitioning=1")),
            self.paginate(format!("{API}/users/{user_id}/playlists_without_albums?limit=50&linked_partitioning=1"))
        );
        let mut out: Vec<AlbumCard> = albums?.iter().filter_map(|p| sc_release(p, "Albüm")).collect();
        out.extend(lists.unwrap_or_default().iter().filter_map(|p| sc_release(p, "Playlist")));
        Ok(out)
    }

    /// Sanatçının (yükleyicinin) avatarı, büyük boy.
    pub async fn user_avatar(&self, user_id: &str) -> Option<String> {
        let u = self.get(&format!("{API}/users/{user_id}")).await.ok()?;
        u["avatar_url"].as_str().map(|a| a.replace("-large.", "-t300x300."))
    }

    /// Tek GET, dayanıklı: 401/403'te client_id tazelenir (bayat client_id de aynı kodları
    /// üretiyor), 429/5xx'te kısa bekleyip yinelenir. Hâlâ olmuyorsa ve adres herkese açık bir
    /// kaynaksa (parça, akış, yorum, kullanıcı) token'sız denenir: token'daki geçici bir sorun
    /// çalmayı durdurmasın.
    async fn get(&self, url: &str) -> Result<Value> {
        ensure_api(url)?;
        let mut last = reqwest::StatusCode::OK;
        for attempt in 0..4 {
            let anonymous = attempt == 3;
            if anonymous && !public(url) {
                break;
            }
            let cid = self.client_id.read().unwrap().clone();
            let sep = if url.contains('?') { '&' } else { '?' };
            let full = if url.contains("client_id=") { url.to_string() } else { format!("{url}{sep}client_id={cid}") };
            let mut req = self.http.get(&full).header("Origin", "https://soundcloud.com");
            if !anonymous {
                req = req.header("Authorization", format!("OAuth {}", self.token));
            }
            let resp = req.send().await?;
            let status = resp.status();
            if status.is_success() {
                return Ok(resp.json().await?);
            }
            last = status;
            if status == 401 || status == 403 {
                self.refresh_client_id(&cid).await?;
            } else if !retryable(status) {
                break;
            }
            if attempt < 2 {
                tokio::time::sleep(Duration::from_millis(350 + 650 * attempt as u64)).await;
            }
        }
        Err(self.failure(url, last))
    }

    /// linked_partitioning ile tüm sayfaları gezer.
    async fn paginate(&self, first: String) -> Result<Vec<Value>> {
        let mut out = Vec::new();
        let mut next = Some(first);
        let mut pages = 0;
        while let Some(url) = next.take() {
            let page = self.get(&url).await?;
            out.extend(page["collection"].as_array().cloned().unwrap_or_default());
            next = page["next_href"].as_str().map(String::from);
            pages += 1;
            if pages > 200 {
                break;
            }
        }
        Ok(out)
    }

    pub async fn liked(&self) -> Result<Vec<Track>> {
        let items = self
            .paginate(format!("{API}/users/{}/track_likes?limit=200&linked_partitioning=1", self.user_id))
            .await?;
        Ok(items
            .iter()
            .filter_map(|i| {
                let mut t = to_track(&i["track"])?;
                t.added_at = parse_time(&i["created_at"]);
                Some(t)
            })
            .collect())
    }

    /// En yeni beğenilerin kimlikleri: SoundCloud sitesinde/uygulamasında yapılan beğenileri fark
    /// etmek için ucuz yoklama (değişmişse liste baştan yüklenir).
    /// İkincisi: bütün beğeniler bu sayfadaydı (sonraki sayfa yok).
    pub async fn liked_head(&self, n: usize) -> Result<(Vec<String>, bool)> {
        let v = self.get(&format!("{API}/users/{}/track_likes?limit={n}&linked_partitioning=1", self.user_id)).await?;
        let ids = v["collection"].as_array().map(|a| a.iter().filter_map(|i| i["track"]["id"].as_u64().map(|id| id.to_string())).collect()).unwrap_or_default();
        Ok((ids, v["next_href"].as_str().is_none_or(str::is_empty)))
    }

    /// Ana sayfadaki "senin için" rafı: Daily Drops, Weekly Wave, Your Mix'ler.
    pub async fn made_for_you(&self) -> Result<Vec<PlaylistInfo>> {
        let v = self.get(&format!("{API}/mixed-selections?limit=20")).await?;
        let shelves = v["collection"].as_array().cloned().unwrap_or_default();
        Ok(shelves
            .iter()
            .filter(|sh| matches!(sh["tracking_feature_name"].as_str(), Some("made-for-you" | "your-moods")))
            .flat_map(|sh| sh["items"]["collection"].as_array().cloned().unwrap_or_default())
            .filter_map(|p| to_playlist(&p, true))
            .collect())
    }

    /// Kendi playlist'lerin ve beğendiğin playlist'ler.
    pub async fn playlists(&self) -> Result<Vec<PlaylistInfo>> {
        let items = self.paginate(format!("{API}/me/library/all?limit=200&linked_partitioning=1")).await?;
        Ok(items.iter().filter_map(|i| to_playlist(&i["playlist"], false)).collect())
    }

    /// Playlist yanıtında sadece ilk birkaç parça tam geliyor; kalanı id olarak.
    /// Eksikleri /tracks?ids= ile 50'şer tamamlıyoruz, sırayı koruyarak.
    pub async fn playlist_tracks(&self, id: &str) -> Result<Vec<Track>> {
        let pl = if id.contains("system-playlists") {
            self.get(&format!("{API}/system-playlists/{id}")).await?
        } else {
            self.get(&format!("{API}/playlists/{id}")).await?
        };
        let raw = pl["tracks"].as_array().cloned().unwrap_or_default();
        let missing: Vec<u64> = raw.iter().filter(|t| t["title"].is_null()).filter_map(|t| t["id"].as_u64()).collect();
        let mut filled: std::collections::HashMap<u64, Value> = std::collections::HashMap::new();
        for chunk in missing.chunks(50) {
            let ids = chunk.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
            if let Value::Array(arr) = self.get(&format!("{API}/tracks?ids={ids}")).await? {
                for t in arr {
                    if let Some(i) = t["id"].as_u64() {
                        filled.insert(i, t);
                    }
                }
            }
        }
        Ok(raw
            .iter()
            .filter_map(|t| match t["title"].is_null() {
                true => filled.get(&t["id"].as_u64()?).and_then(to_track),
                false => to_track(t),
            })
            .collect())
    }

    /// Birleşik arama: parçalar, kullanıcılar (sanatçılar), albümler ve playlist'ler paralel.
    /// Biri başarısız olursa o tür boş kalır.
    pub async fn search_all(&self, query: &str) -> (Vec<Track>, Vec<ArtistRef>, Vec<AlbumCard>, Vec<PlaylistInfo>) {
        let urls = [
            url("/search/tracks", &[("q", query), ("limit", "30")]),
            url("/search/users", &[("q", query), ("limit", "10")]),
            url("/search/albums", &[("q", query), ("limit", "10")]),
            url("/search/playlists_without_albums", &[("q", query), ("limit", "10")]),
        ];
        let (t, u, a, p) = futures::join!(self.get(&urls[0]), self.get(&urls[1]), self.get(&urls[2]), self.get(&urls[3]));
        let coll = |v: Result<Value>| {
            v.map_err(|e| log::warn!("SoundCloud araması: {e:#}")).ok().and_then(|v| v["collection"].as_array().cloned()).unwrap_or_default()
        };
        let albums = coll(a)
            .iter()
            .filter_map(|p| {
                let mut c = sc_release(p, "Albüm")?;
                c.artist = p["user"]["username"].as_str().unwrap_or("").to_string();
                Some(c)
            })
            .collect();
        (
            coll(t).iter().filter_map(to_track).collect(),
            coll(u).iter().filter_map(to_artist).collect(),
            albums,
            coll(p).iter().filter_map(|p| to_playlist(p, false)).collect(),
        )
    }

    /// Bir türün listesi: "trending" (yükselenler) ya da "top" (en çok çalınanlar).
    pub async fn chart(&self, kind: &str, genre: &str) -> Result<Vec<Track>> {
        let r = self.get(&url("/charts", &[("kind", kind), ("genre", genre), ("limit", "50")])).await?;
        Ok(r["collection"].as_array().map(|a| a.iter().filter_map(|i| to_track(&i["track"])).collect()).unwrap_or_default())
    }

    /// Keşif rafları (ana sayfanın "senin için" dışındaki rafları): başlık + playlist'ler.
    pub async fn shelves(&self) -> Result<Vec<Shelf>> {
        let v = self.get(&format!("{API}/mixed-selections?limit=20")).await?;
        Ok(v["collection"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter(|sh| !matches!(sh["tracking_feature_name"].as_str(), Some("made-for-you" | "your-moods")))
            .filter_map(|sh| {
                let playlists: Vec<PlaylistInfo> =
                    sh["items"]["collection"].as_array().cloned().unwrap_or_default().iter().filter_map(|p| to_playlist(p, false)).collect();
                let title = sh["title"].as_str().filter(|t| !t.is_empty())?.to_string();
                (!playlists.is_empty()).then_some(Shelf { title, playlists })
            })
            .collect())
    }

    /// Parçanın HLS (fMP4/AAC) adresleri: başlangıç (init) parçası (yoksa boş) ve ses parçaları
    /// süreleriyle (ms).
    async fn segments(&self, track_id: &str) -> Result<Hls> {
        let t = self.get(&format!("{API}/tracks/{track_id}")).await?;
        let tcs = t["media"]["transcodings"].as_array().cloned().unwrap_or_default();
        // Go+ hesaplarda 256 kbps AAC ("hq") gelir; yoksa 160, en kötü 96 kbps.
        let tc = ["aac_256k", "aac_160k", "aac_96k"]
            .iter()
            .find_map(|p| tcs.iter().find(|x| x["preset"] == *p))
            .ok_or_else(|| anyhow!(t!("soundcloud.aac_yok")))?;
        let auth = t["track_authorization"].as_str().unwrap_or("");
        let stream = self
            .get(&format!("{}?track_authorization={auth}", tc["url"].as_str().unwrap_or("")))
            .await?;
        let m3u8 = self.http.get(stream["url"].as_str().unwrap_or("")).send().await?.text().await?;
        let (init, media) = parse_m3u8(&m3u8)?;
        if media.is_empty() {
            bail!(t!("soundcloud.aac_yok"));
        }
        Ok((init, media))
    }

    /// Parçanın tüm sesini indirir: HLS init + parçalar, birleşik tek tampon (sıradakinin
    /// önceden indirilmesi). Bir parça ~3–4 MB; tamamını bellekte tutmak seek'i bedava yapıyor.
    pub async fn fetch_audio(&self, track_id: &str) -> Result<Vec<u8>> {
        let dl = crate::scstream::Download::new();
        self.stream_audio(track_id, dl.clone()).await?;
        Ok(dl.snapshot())
    }

    /// Sesi `dl`'ye indir: altı parça birden, önce çalmanın beklediği yer (`Download::want`;
    /// atlamada oradan sürer). Takılan parça bir kez yeniden denenir. Dinleyen kalmazsa durur.
    pub async fn stream_audio(&self, track_id: &str, dl: std::sync::Arc<crate::scstream::Download>) -> Result<()> {
        let result = async {
            let (init, media) = self.segments(track_id).await?;
            dl.plan(&media.iter().map(|m| m.1).collect::<Vec<_>>());
            let fetch = |u: String| {
                let h = self.http.clone();
                async move {
                    let mut last = None;
                    for _ in 0..2 {
                        match async { anyhow::Ok(h.get(&u).timeout(std::time::Duration::from_secs(20)).send().await?.error_for_status()?.bytes().await?) }.await {
                            Ok(b) => return Ok(b.to_vec()),
                            Err(e) => last = Some(e),
                        }
                    }
                    Err(last.unwrap_or_else(|| anyhow!("indirilemedi")))
                }
            };
            dl.set_init(match init {
                Some(u) => fetch(u).await?,
                None => Vec::new(),
            });
            let mut busy = std::collections::HashSet::new();
            let mut running = futures::stream::FuturesUnordered::new();
            loop {
                if dl.is_cancelled() {
                    bail!("iptal");
                }
                while running.len() < 6
                    && let Some(i) = dl.next_missing(&busy)
                {
                    busy.insert(i);
                    let f = fetch(media[i].0.clone());
                    running.push(async move { (i, f.await) });
                }
                let Some((i, r)) = running.next().await else { break };
                busy.remove(&i);
                dl.put(i, r?);
            }
            Ok(())
        }
        .await;
        dl.finish();
        result
    }
}

/// Yeniden denemeye değer yanıt: yetki/kimlik (client_id tazelenir), hız sınırı, sunucu hatası.
fn retryable(status: reqwest::StatusCode) -> bool {
    status == 401 || status == 403 || status == 429 || status.is_server_error()
}

/// Token'sız da okunabilen kaynak mı (hesaba özel olanlar: /me ve altındakiler, beğeniler).
/// Parça, ses akışı (HLS adresi), yorum ve kullanıcı sayfaları herkese açık.
fn public(url: &str) -> bool {
    !(own_account(url) || url.contains("_likes"))
}

/// Adres hesabın kendisine mi (`/me`, `/me/...`): yol parçası olarak, "/media" gibi
/// adreslerle karışmadan.
fn own_account(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.split('/').any(|seg| seg == "me")
}

/// HLS listesi: başlangıç parçasının adresi (yoksa `None`) ve ses parçaları süreleriyle (ms).
type Hls = (Option<String>, Vec<(String, u64)>);

/// HLS çalma listesi: başlangıç parçası (`#EXT-X-MAP`) ve ses parçaları süreleriyle (ms,
/// `#EXTINF`). Şifreli liste reddedilir.
fn parse_m3u8(m3u8: &str) -> Result<Hls> {
    let (mut init, mut media) = (None, Vec::new());
    let mut dur = 0u64;
    for line in m3u8.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("#EXT-X-MAP:URI=\"") {
            init = Some(rest.split('"').next().unwrap_or("").to_string());
        } else if line.starts_with("#EXT-X-KEY") && !line.contains("METHOD=NONE") {
            bail!(t!("soundcloud.drm"));
        } else if let Some(rest) = line.strip_prefix("#EXTINF:") {
            dur = (rest.split(',').next().and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(0.0) * 1000.0).round() as u64;
        } else if !line.starts_with('#') && !line.is_empty() {
            media.push((line.to_string(), dur));
            dur = 0;
        }
    }
    Ok((init, media))
}

/// SoundCloud albüm/playlist → yayın kartı (tarih: yayın tarihi, yoksa yükleme).
fn sc_release(p: &Value, kind: &'static str) -> Option<AlbumCard> {
    let big = |v: &Value| v.as_str().map(|a| a.replace("-large.", "-t500x500."));
    let raw = p["release_date"].as_str().or(p["display_date"].as_str()).or(p["created_at"].as_str()).unwrap_or("");
    let year = raw.get(0..4).and_then(|y| y.parse().ok());
    let month = raw.get(5..7).and_then(|m| m.parse().ok());
    let day = raw.get(8..10).and_then(|d| d.parse().ok());
    Some(AlbumCard {
        source: Source::SoundCloud,
        id: p["id"].as_u64()?.to_string(),
        name: p["title"].as_str()?.to_string(),
        year,
        kind,
        image: big(&p["artwork_url"]).or_else(|| big(&p["tracks"][0]["artwork_url"])),
        artist: String::new(),
        artists: p["user"]["id"].as_u64().map(|id| vec![(p["user"]["username"].as_str().unwrap_or("").to_string(), format!("sc-user:{id}"))]).unwrap_or_default(),
        date: crate::spotify::fmt_release(year, month, day, "DAY"),
        tracks: p["track_count"].as_u64().map(|n| n as u32),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_account_endpoints_need_the_token() {
        use super::{public, retryable};
        assert!(public("https://api-v2.soundcloud.com/tracks/123"));
        assert!(public("https://api-v2.soundcloud.com/media/soundcloud:tracks:1/abc/stream/hls?track_authorization=x"));
        assert!(!public("https://api-v2.soundcloud.com/me"));
        assert!(!public("https://api-v2.soundcloud.com/me/play-history/tracks"));
        assert!(!public("https://api-v2.soundcloud.com/users/9/track_likes?limit=200"));
        assert!(retryable(reqwest::StatusCode::TOO_MANY_REQUESTS) && retryable(reqwest::StatusCode::BAD_GATEWAY));
        assert!(!retryable(reqwest::StatusCode::NOT_FOUND));
    }

    #[test]
    fn m3u8_gives_init_and_segment_durations() {
        let list = "#EXTM3U\n#EXT-X-TARGETDURATION:10\n#EXT-X-MAP:URI=\"https://cf/init.mp4\"\n#EXTINF:9.985,\nhttps://cf/1.m4s\n#EXTINF:10.007,\nhttps://cf/2.m4s\n#EXTINF:3.2,\nhttps://cf/3.m4s\n#EXT-X-ENDLIST\n";
        let (init, media) = super::parse_m3u8(list).unwrap();
        assert_eq!(init.as_deref(), Some("https://cf/init.mp4"));
        assert_eq!(media, vec![("https://cf/1.m4s".into(), 9985), ("https://cf/2.m4s".into(), 10007), ("https://cf/3.m4s".into(), 3200)]);
        assert!(super::parse_m3u8("#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"x\"\n#EXTINF:1,\nu\n").is_err());
    }

    #[test]
    fn token_only_goes_to_soundcloud_api() {
        assert!(super::ensure_api("https://api-v2.soundcloud.com/tracks/1").is_ok());
        assert!(super::ensure_api("https://api.soundcloud.com/me").is_ok());
        for bad in ["http://api-v2.soundcloud.com/x", "https://api-v2.soundcloud.com.evil.net/x", "https://evil.net/?u=api-v2.soundcloud.com", "https://user@evil.net/", "file:///etc/passwd", ""] {
            assert!(super::ensure_api(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn pasted_token_is_cleaned() {
        let t = "2-312345-123456789-AbCdEfGhIjKl";
        assert_eq!(super::clean_token(t), t);
        assert_eq!(super::clean_token(&format!("  \"{t}\"  ")), t, "tırnak ve boşluk");
        assert_eq!(super::clean_token(&format!("oauth_token={t}; Path=/; Secure")), t, "çerez satırı");
        assert_eq!(super::clean_token(&format!("OAuth {t}")), t, "Authorization başlığı");
        assert_eq!(super::clean_token(&format!("{t}\n")), t);
    }

    #[test]
    fn query_params_are_encoded() {
        let u = super::url("/search/tracks", &[("q", "drum & bass #1?"), ("limit", "30")]);
        assert!(u.ends_with("/search/tracks?q=drum+%26+bass+%231%3F&limit=30"), "{u}");
    }
}
