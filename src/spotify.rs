//! Spotify: librespot ile giriş, oynatma ve kütüphane.
//!
//! Web API'yi bilerek kullanmıyoruz: Spotify'ın masaüstü client_id'si (librespot'un
//! kullandığı) Web API'de ilk istekte bile 429 alıyor. Kütüphane, arama ve meta veri
//! librespot'un kendi kanalından (spclient) geliyor; resmi uygulamanın kullandığı yol.

use std::{fs, path::PathBuf, sync::Arc};

use anyhow::{Context as _, Result};
use futures::{StreamExt, stream};
use librespot::{
    core::{SpotifyUri, authentication::Credentials, config::SessionConfig, session::Session},
    metadata::{Metadata, Playlist, image::ImageSize},
    oauth::OAuthClientBuilder,
    playback::{
        config::PlayerConfig,
        mixer::NoOpVolume,
        player::{Player, PlayerEventChannel},
    },
    protocol::playlist4_external::SelectedListContent,
};
use protobuf::Message;

use serde_json::{Value, json};

use crate::{
    audio::{self, Bus},
    model::{AlbumCard, AlbumPage, ArtistPage, ArtistRef, BrowseCategory, Friend, PlaylistInfo, Shelf, Show, ShowPage, Source, Track},
    pathfinder,
};

const REDIRECT: &str = "http://127.0.0.1:5588/login";
/// librespot'un masaüstü (keymaster) istemci kimliği: dönüş adresi `REDIRECT` bunda kayıtlı.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
const DESKTOP_CLIENT_ID: &str = "65b708073fc0480ea92a077233ca87bd";

/// Oturum ayarı. librespot iPhone'da Spotify'ın kendi iOS uygulamasının kimliğini seçiyor; o
/// kimlikte bizim dönüş adresimiz kayıtlı değil ("redirect_uri not matching configuration").
/// Masaüstündeki kimlik her yerde (Connect cihazı dahil) kullanılır.
pub(crate) fn session_config() -> SessionConfig {
    #[allow(unused_mut)]
    let mut config = SessionConfig::default();
    #[cfg(target_os = "ios")]
    {
        config.client_id = DESKTOP_CLIENT_ID.to_string();
    }
    config
}
const SCOPES: &[&str] = &["streaming", "user-library-read", "playlist-read-private", "user-read-private"];

fn token_path() -> PathBuf {
    crate::config_dir().join("spotify_refresh_token")
}

/// Spotify'ın girişten sonra verdiği saklanabilir kimlik (librespot'un "stored credentials"ı):
/// sonraki açılışlarda bununla bağlanılır; tarayıcı ve refresh token gerekmez.
fn creds_path() -> PathBuf {
    crate::config_dir().join("spotify_credentials.json")
}

/// Daha önce giriş yapılmış mı (kayıtlı kimlik ya da refresh token). Yoksa açılışta tarayıcı
/// habersiz açılmaz; giriş kurulum ekranından ya da Ayarlar'dan başlatılır.
pub fn has_login() -> bool {
    creds_path().exists() || fs::read_to_string(token_path()).is_ok_and(|t| !t.trim().is_empty())
}

/// Çıkış: kayıtlı kimlik ve refresh token silinir (bir dahaki girişte tarayıcı yeniden sorar).
pub fn forget_login() {
    let _ = fs::remove_file(token_path());
    let _ = fs::remove_file(creds_path());
}

/// Spotify'da izin verildikten sonra tarayıcıda açılan Soundify sayfası (`assets/giris.html`).
#[cfg_attr(target_os = "ios", allow(dead_code))]
fn login_page() -> String {
    include_str!("../assets/giris.html")
        .replace("{dil}", crate::i18n::lang())
        .replace("{rozet}", t!("spotify.sayfa_rozet"))
        .replace("{baslik}", t!("spotify.sayfa_baslik"))
        .replace("{aciklama}", t!("spotify.sayfa_aciklama"))
        .replace("{dugme}", t!("spotify.sayfa_dugme"))
        .replace("{elle}", t!("spotify.sayfa_elle"))
}

/// Tarayıcıda yeniden giriş gerekiyor (kayıtlı kimlik ve refresh token geçersiz) ama giriş
/// kullanıcı istemeden açılmaz: arayüz "Giriş yap" düğmesi gösterir.
#[derive(Debug)]
pub struct NeedsLogin;

impl std::fmt::Display for NeedsLogin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(t!("spotify.giris_gerekli"))
    }
}

impl std::error::Error for NeedsLogin {}

/// Token yenilemeleri sırayla: Spotify refresh token'ı her yenilemede değiştirebilir; iki istek
/// aynı eski token'la yarışırsa biri geçersiz sayılıp tarayıcıya düşürüyordu.
static TOKEN_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Süresi dolan girişin dinleyicisini bırak: kapıya boş bir istek gönderilir, dinleyici onu
/// okuyup (kod yok) kapanır.
#[cfg(not(target_os = "ios"))]
fn release_login_port() {
    use std::io::Write;
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], 5588));
    if let Ok(mut s) = std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(500)) {
        let _ = s.write_all(b"GET /iptal HTTP/1.0\r\n\r\n");
    }
}

/// RFC 7636 için base64url (dolgusuz).
fn b64url(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(data.len() * 4 / 3 + 3);
    for chunk in data.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..=chunk.len() {
            out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

fn random_token(bytes: usize) -> Result<String> {
    use std::io::Read;
    let mut buf = vec![0u8; bytes];
    fs::File::open("/dev/urandom")?.read_exact(&mut buf)?;
    Ok(b64url(&buf))
}

/// Tarayıcının giriş dönüşünü (`/login?code=…&state=…`) yerel kapıda bekler. Başka yol ya da
/// tutmayan `state` (başka bir sayfanın ya da sürecin isteği) reddedilir ve beklemeye devam
/// edilir; yalnız bu girişin dönüşü kabul edilir.
#[cfg_attr(not(any(target_os = "ios", test)), allow(dead_code))]
fn wait_for_code(listener: &std::net::TcpListener, state: &str, page: &str, limit: std::time::Duration, cancelled: impl Fn() -> bool) -> Result<String> {
    use std::io::{Read, Write};
    let deadline = std::time::Instant::now() + limit;
    listener.set_nonblocking(true)?;
    let reply = |s: &mut std::net::TcpStream, status: &str, body: &str| {
        let _ = s.write_all(format!("HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).as_bytes());
    };
    loop {
        if std::time::Instant::now() > deadline {
            anyhow::bail!(t!("spotify.giris_zaman_asimi"));
        }
        if cancelled() {
            anyhow::bail!(t!("spotify.giris_iptal"));
        }
        let mut s = match listener.accept() {
            Ok((s, _)) => s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(100));
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        let _ = s.set_nonblocking(false);
        let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(2)));
        let mut buf = [0u8; 8192];
        let n = s.read(&mut buf).unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]);
        let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("");
        let Ok(url) = reqwest::Url::parse(&format!("http://127.0.0.1{path}")) else { continue };
        if url.path() != "/login" {
            reply(&mut s, "404 Not Found", "");
            continue;
        }
        let param = |k: &str| url.query_pairs().find(|(n, _)| n == k).map(|(_, v)| v.into_owned());
        if param("state").as_deref() != Some(state) {
            reply(&mut s, "400 Bad Request", "");
            continue;
        }
        if let Some(err) = param("error") {
            reply(&mut s, "200 OK", page);
            anyhow::bail!("Spotify: {err}");
        }
        let Some(code) = param("code") else {
            reply(&mut s, "400 Bad Request", "");
            continue;
        };
        reply(&mut s, "200 OK", page);
        return Ok(code);
    }
}

/// Telefonda Spotify girişi (PKCE): adres `open` ile uygulama içi tarayıcıda açılır, dönüş yerel
/// kapıda `state` denetlenerek alınır, kod token'la değiştirilir.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
async fn pkce_login(client_id: &str, open: fn(&str), close: fn(), cancelled: fn() -> bool) -> Result<librespot::oauth::OAuthToken> {
    use sha2::Digest;
    let verifier = random_token(48)?;
    let challenge = b64url(&sha2::Sha256::digest(verifier.as_bytes()));
    let state = random_token(16)?;
    let scope = SCOPES.join(" ");
    let url = reqwest::Url::parse_with_params(
        "https://accounts.spotify.com/authorize",
        [("response_type", "code"), ("client_id", client_id), ("redirect_uri", REDIRECT), ("scope", &scope), ("code_challenge_method", "S256"), ("code_challenge", &challenge), ("state", &state)],
    )?;
    let listener = std::net::TcpListener::bind(("127.0.0.1", 5588))?;
    open(url.as_str());
    // Telefonda dönüş sayfası uygulamanın giriş şemasına yönlenir: Apple'ın giriş oturumu bunu
    // görünce kendiliğinden kapanır (uygulama o sırada çizim yapmasa da).
    #[cfg(target_os = "ios")]
    let page = format!("<!doctype html><html><head><meta name=viewport content=\"width=device-width\"><meta http-equiv=refresh content=\"0;url={}://tamam\"></head><body style=\"font-family:-apple-system;background:#0b0b0c;color:#fff;text-align:center;padding-top:30vh\">Soundify ✓</body></html>", crate::ios::AUTH_SCHEME);
    #[cfg(not(target_os = "ios"))]
    let page = login_page();
    let code = tokio::task::spawn_blocking(move || wait_for_code(&listener, &state, &page, std::time::Duration::from_secs(240), cancelled)).await?;
    close();
    let code = code?;
    let mut form = reqwest::Url::parse("http://x/")?;
    form.query_pairs_mut().extend_pairs([("grant_type", "authorization_code"), ("code", code.as_str()), ("redirect_uri", REDIRECT), ("client_id", client_id), ("code_verifier", verifier.as_str())]);
    let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build()?;
    let v: Value = http
        .post("https://accounts.spotify.com/api/token")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(form.query().unwrap_or_default().to_string())
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(librespot::oauth::OAuthToken {
        access_token: v["access_token"].as_str().context("Spotify token yanıtında access_token yok")?.to_string(),
        refresh_token: v["refresh_token"].as_str().unwrap_or_default().to_string(),
        expires_at: std::time::Instant::now() + std::time::Duration::from_secs(v["expires_in"].as_u64().unwrap_or(3600)),
        token_type: v["token_type"].as_str().unwrap_or("Bearer").to_string(),
        scopes: SCOPES.iter().map(|s| s.to_string()).collect(),
    })
}

/// Kayıtlı refresh token varsa sessizce erişim token'ı alır. Yoksa ya da geçersizse: `interactive`
/// ise tarayıcıda giriş açar, değilse `NeedsLogin` döner.
async fn access_token(client_id: &str, interactive_ok: bool) -> Result<String> {
    let _serial = TOKEN_LOCK.lock().await;
    let oauth = OAuthClientBuilder::new(client_id, REDIRECT, SCOPES.to_vec()).build()?;

    // Tarayıcıdaki giriş beklenir; sekme kapatılırsa sonsuza dek beklemesin (yeniden denenebilsin).
    // librespot'un yerel dinleyicisi engelleyici: async'te çalışırsa zaman aşımı hiç dolmaz ve
    // iki motor iş parçacığından biri kilitlenir. Ayrı iş parçacığında bekletilir; süre dolunca
    // kapıya biz bağlanıp dinleyiciyi bırakırız ki sonraki deneme kapıyı açabilsin.
    #[cfg(target_os = "ios")]
    let interactive = || pkce_login(client_id, crate::ios::open_login, crate::ios::close_login, crate::ios::login_cancelled);
    #[cfg(not(target_os = "ios"))]
    let interactive = || async {
        let cid = client_id.to_string();
        let job = tokio::task::spawn_blocking(move || -> Result<librespot::oauth::OAuthToken> {
            let oauth = OAuthClientBuilder::new(&cid, REDIRECT, SCOPES.to_vec()).open_in_browser().with_custom_message(&login_page()).build()?;
            Ok(oauth.get_access_token()?)
        });
        match tokio::time::timeout(std::time::Duration::from_secs(240), job).await {
            Ok(r) => r.map_err(anyhow::Error::from)?,
            Err(_) => {
                release_login_port();
                Err(anyhow::anyhow!(t!("spotify.giris_zaman_asimi")))
            }
        }
    };
    let token = match fs::read_to_string(token_path()) {
        Ok(rt) => match oauth.refresh_token_async(rt.trim()).await {
            Ok(t) => t,
            // Token iptal edilmiş olabilir: kullanıcı istediyse etkileşimli girişe düş.
            Err(e) if interactive_ok => {
                log::warn!("refresh başarısız ({e}), tarayıcıda giriş açılıyor");
                interactive().await?
            }
            // Yalnız Spotify token'ı gerçekten reddettiyse giriş sorulur. Ağ yokken (telefon uyanırken,
            // uçak kipi) yenileme de başarısız olur; bu oturumu kapatmamalı: geçici hata, motor
            // kendiliğinden yeniden dener.
            Err(e) if token_revoked(&format!("{e:?} {e}")) => {
                log::warn!("refresh reddedildi ({e}); giriş kullanıcıya soruluyor");
                return Err(NeedsLogin.into());
            }
            Err(e) => {
                log::warn!("refresh şimdilik olmadı ({e}); sonra yeniden denenecek");
                return Err(anyhow::anyhow!(t!("spotify.gecici_baglanti", hata = e.to_string())));
            }
        },
        Err(_) if interactive_ok => interactive().await?,
        Err(_) => return Err(NeedsLogin.into()),
    };
    // Yeni refresh token gelmediyse eskisi geçerli kalır (boşla ezilmesin).
    if !token.refresh_token.trim().is_empty() {
        crate::write_private(&token_path(), token.refresh_token.as_bytes())?;
    }
    Ok(token.access_token)
}

/// Yenileme hatası token'ın geçersiz olduğunu mu söylüyor (OAuth `invalid_grant` vb.); ağ ya da
/// sunucu hatası değil.
fn token_revoked(err: &str) -> bool {
    let e = err.to_ascii_lowercase();
    ["invalid_grant", "invalid_client", "unauthorized_client", "revoked", "invalid refresh token"].iter().any(|k| e.contains(k))
}

/// Bir desteye ait librespot oynatıcısı ve onun ses şeridi.
pub struct Lane {
    pub player: Arc<Player>,
    pub bus: Arc<Bus>,
}

impl Lane {
    /// Yeni parça: önce tampondaki eski sesi at, sonra yükle.
    pub fn load(&self, uri: &str, position_ms: u32) -> Result<()> {
        let uri = SpotifyUri::from_uri(uri)?;
        self.bus.flush();
        self.bus.set_paused(false);
        self.player.load(uri, true, position_ms);
        Ok(())
    }

    pub fn stop(&self) {
        self.player.stop();
        self.bus.flush();
        self.bus.set_paused(false);
    }

    pub fn pause(&self) {
        self.bus.set_paused(true);
        self.player.pause();
    }

    pub fn resume(&self) {
        self.bus.set_paused(false);
        self.player.play();
    }

    pub fn seek(&self, ms: u32) {
        self.bus.flush();
        self.player.seek(ms);
    }
}

pub struct Spotify {
    pub session: Session,
    /// Her deste için bir oynatıcı: crossfade'de iki Spotify parçası aynı anda çözülebilsin.
    pub lanes: Vec<Lane>,
    /// Pathfinder (GraphQL) istekleri için.
    http: reqwest::Client,
}

impl Spotify {
    /// `decks` kadar oynatıcı kurar; sesleri `mixer`'a akar (librespot kendi çıkışını açmaz).
    /// `quality`: 0 = 96, 1 = 160, 2 = 320 kbps; `normalize`: Spotify'ın ses dengelemesi.
    /// `interactive`: kayıtlı kimlik ve refresh token işe yaramazsa tarayıcıda giriş açılsın mı
    /// (yalnız kullanıcı "Giriş yap" dediğinde; açılışta ve yeniden bağlanmada hayır).
    pub async fn connect(mixer: &rodio::mixer::Mixer, decks: usize, quality: u8, normalize: bool, interactive: bool) -> Result<(Self, Vec<PlayerEventChannel>)> {
        let config = session_config();
        // Önce saklı kimlik: tarayıcısız, token yenilemesiz.
        let stored: Option<Credentials> = fs::read(creds_path()).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let mut session = None;
        if let Some(creds) = stored {
            let s = Session::new(config.clone(), None);
            match s.connect(creds, false).await {
                Ok(()) => session = Some(s),
                Err(e) => log::warn!("saklı Spotify kimliği geçmedi ({e}); token ile deneniyor"),
            }
        }
        let session = match session {
            Some(s) => s,
            None => {
                let token = access_token(&config.client_id, interactive).await?;
                let s = Session::new(config, None);
                s.connect(Credentials::with_access_token(&token), false).await.context(t!("spotify.oturum_acilamadi"))?;
                s
            }
        };
        // Sonraki açılışlar için saklı kimliği yaz (Spotify onu zaman zaman yeniler).
        let creds = Credentials {
            username: Some(session.username()),
            auth_type: librespot::protocol::authentication::AuthenticationType::AUTHENTICATION_STORED_SPOTIFY_CREDENTIALS,
            auth_data: session.auth_data(),
        };
        if !creds.auth_data.is_empty()
            && let Ok(json) = serde_json::to_vec(&creds)
        {
            let _ = crate::write_private(&creds_path(), &json);
        }

        let mut lanes = Vec::new();
        let mut events = Vec::new();
        for _ in 0..decks {
            let (bus, sink_builder) = audio::lane(mixer);
            // Ses seviyesini şerit kazancı yapıyor; librespot'un kendi yazılım mikseri gereksiz.
            let bitrate = match quality {
                0 => librespot::playback::config::Bitrate::Bitrate96,
                1 => librespot::playback::config::Bitrate::Bitrate160,
                _ => librespot::playback::config::Bitrate::Bitrate320,
            };
            let config = PlayerConfig { bitrate, normalisation: normalize, ..PlayerConfig::default() };
            let player = Player::new(config, session.clone(), Box::new(NoOpVolume), sink_builder);
            events.push(player.get_player_event_channel());
            lanes.push(Lane { player, bus });
        }
        let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build()?;
        Ok((Self { session, lanes, http }, events))
    }

    pub fn is_invalid(&self) -> bool {
        self.session.is_invalid()
    }

    /// Oturumun saklanabilir kimliği (Spotify'ın girişte verdiği): Connect cihazı aynı hesapla
    /// bununla kaydolur; erişim token'ı gibi bir saatte eskimez.
    pub fn stored_credentials(&self) -> Credentials {
        Credentials {
            username: Some(self.session.username()),
            auth_type: librespot::protocol::authentication::AuthenticationType::AUTHENTICATION_STORED_SPOTIFY_CREDENTIALS,
            auth_data: self.session.auth_data(),
        }
    }

    /// Beğenilen parçalar, en yeni en üstte: (URI, eklenme ms). Meta veri ayrı çekilir.
    pub async fn liked(&self) -> Result<Vec<(String, Option<i64>)>> {
        let uri = format!("spotify:user:{}:collection", self.session.username());
        let ctx = self.session.spclient().get_context(&uri).await?;
        let added = |t: &librespot::protocol::context_track::ContextTrack| {
            (t.uri().to_string(), t.metadata.get("added_at").and_then(|v| v.parse::<i64>().ok()))
        };
        let mut out: Vec<(String, Option<i64>)> = Vec::new();
        for page in &ctx.pages {
            out.extend(page.tracks.iter().map(added));
            // Sayfalar bazen sadece adres olarak geliyor; büyük kütüphanelerde takip et.
            let mut next = page.next_page_url.clone();
            while let Some(url) = next.filter(|u| !u.is_empty()) {
                let bytes = self.session.spclient().get_next_page(&url).await?;
                let p: librespot::protocol::context_page::ContextPage =
                    protobuf_json_mapping::parse_from_str(std::str::from_utf8(&bytes)?)?;
                out.extend(p.tracks.iter().map(added));
                next = p.next_page_url.clone();
            }
        }
        Ok(out.into_iter().filter(|(u, _)| u.starts_with("spotify:track:")).collect())
    }

    /// Beğenilerin ilk sayfası (yalnız adresler): Spotify uygulamasında yapılan beğenileri fark
    /// etmek için ucuz yoklama (değişmişse liste baştan yüklenir).
    /// İkincisi: bütün beğeniler bu sayfalardaydı.
    pub async fn liked_head(&self, n: usize) -> Result<(Vec<String>, bool)> {
        let uri = format!("spotify:user:{}:collection", self.session.username());
        let ctx = self.session.spclient().get_context(&uri).await?;
        let tracks = |list: &[librespot::protocol::context_track::ContextTrack]| list.iter().map(|t| t.uri().to_string()).filter(|u| u.starts_with("spotify:track:")).collect::<Vec<_>>();
        let mut out: Vec<String> = Vec::new();
        let mut more = false;
        for page in &ctx.pages {
            out.extend(tracks(&page.tracks));
            // Sayfa yalnız adres olarak gelebilir: istenen sayıya ulaşana dek takip et.
            let mut next = page.next_page_url.clone().filter(|u| !u.is_empty());
            while out.len() < n
                && let Some(url) = next.take()
            {
                let bytes = self.session.spclient().get_next_page(&url).await?;
                let p: librespot::protocol::context_page::ContextPage = protobuf_json_mapping::parse_from_str(std::str::from_utf8(&bytes)?)?;
                out.extend(tracks(&p.tracks));
                next = p.next_page_url.clone().filter(|u| !u.is_empty());
            }
            more |= next.is_some();
            if out.len() >= n {
                more = true;
                break;
            }
        }
        let complete = !more && out.len() < n;
        out.truncate(n);
        Ok((out, complete))
    }

    pub async fn playlists(&self) -> Result<Vec<PlaylistInfo>> {
        let bytes = self.session.spclient().get_rootlist(0, Some(1000)).await?;
        let list = SelectedListContent::parse_from_bytes(&bytes)?;
        let c = &list.contents;
        Ok(c.items
            .iter()
            .zip(c.meta_items.iter())
            // Klasör başlangıç/bitiş işaretleri de listede geliyor; sadece playlist'ler.
            .filter(|(it, _)| it.uri().starts_with("spotify:playlist:"))
            .map(|(it, meta)| {
                let a = &meta.attributes;
                // Kapak: kullanıcının yüklediği görsel ya da Spotify'ın ürettiği hazır adres.
                // İkisi de yoksa liste açılınca ilk albümlerden mozaik üretilir.
                let image = a
                    .picture
                    .as_ref()
                    .map(|p| format!("https://i.scdn.co/image/{}", hex(p)))
                    .or_else(|| {
                        ["large", "default", "small"]
                            .iter()
                            .find_map(|want| a.picture_size.iter().find(|p| p.target_name() == *want))
                            .map(|p| p.url().to_string())
                    });
                PlaylistInfo {
                    source: Source::Spotify,
                    id: it.uri().to_string(),
                    name: a.name().to_string(),
                    description: html_unescape(a.description()),
                    image,
                    owner: meta.owner_username().to_string(),
                    len: meta.length().max(0) as u32,
                    made_for_you: meta.owner_username() == "spotify",
                    editable: meta.owner_username() == self.session.username() || a.collaborative(),
                }
            })
            .collect())
    }

    /// Spotify playlist'ine parçaları sona ekle (`playlist4` değişikliği; masaüstü çekirdeğinin
    /// kullandığı uç nokta). Önce güncel sürüm alınır, değişiklik ona göre yollanır.
    pub async fn playlist_add(&self, uri: &str, tracks: &[String]) -> Result<()> {
        self.playlist_insert_at(uri, None, tracks).await
    }

    /// Parçaları servisteki ham listenin `raw_index` konumuna koy (geri alınan çıkarma).
    pub async fn playlist_insert(&self, uri: &str, raw_index: usize, tracks: &[String]) -> Result<()> {
        self.playlist_insert_at(uri, Some(raw_index), tracks).await
    }

    async fn playlist_insert_at(&self, uri: &str, at: Option<usize>, tracks: &[String]) -> Result<()> {
        use librespot::protocol::playlist4_external::{Add, Item, Op, op::Kind};
        let mut add = Add::new();
        match at {
            Some(i) => add.set_from_index(i as i32),
            None => add.set_add_last(true),
        }
        add.items = tracks
            .iter()
            .map(|u| {
                let mut it = Item::new();
                it.set_uri(u.clone());
                it
            })
            .collect();
        let mut op = Op::new();
        op.set_kind(Kind::ADD);
        op.add = protobuf::MessageField::some(add);
        self.playlist_changes(uri, |_| Ok(op)).await
    }

    /// Spotify playlist'inden parçayı çıkar. `index`: uygulamanın gösterdiği (yalnız parçaları
    /// içeren) listedeki konum; listede bölüm ya da yerel dosya da olabildiği için gerçek konum
    /// servisteki ham listeden bulunur. O konumda parça yoksa parçanın son geçtiği yer.
    /// Dönüş: parçanın ham listedeki konumu ("Geri al" aynı yere koyar).
    pub async fn playlist_remove(&self, uri: &str, index: usize, track: &str) -> Result<usize> {
        use librespot::protocol::playlist4_external::{Item, Op, Rem, op::Kind};
        let mut found = 0;
        self.playlist_changes(uri, |current| {
            let raw: Vec<&str> = current.contents.items.iter().map(|i| i.uri()).collect();
            let raw_index = raw_index(&raw, index, track).ok_or_else(|| anyhow::anyhow!(t!("spotify.parca_listede_yok")))?;
            found = raw_index;
            let mut rem = Rem::new();
            rem.set_from_index(raw_index as i32);
            rem.set_length(1);
            let mut it = Item::new();
            it.set_uri(track.to_string());
            rem.items.push(it);
            let mut op = Op::new();
            op.set_kind(Kind::REM);
            op.rem = protobuf::MessageField::some(rem);
            Ok(op)
        })
        .await?;
        Ok(found)
    }

    /// Parçayı listenin içinde taşı: `from`→`to` uygulamadaki görünür (yalnız `spotify:track:`
    /// satırlı) sıra; ham listedeki konumlara çevrilir (arada bölüm/yerel dosya olabilir).
    /// Anlam `MoveInLocal` ile aynı: parça çıkarılıp görünür `to` konumuna konur.
    pub async fn playlist_move(&self, uri: &str, from: usize, to: usize, track: &str) -> Result<()> {
        use librespot::protocol::playlist4_external::{Mov, Op, op::Kind};
        self.playlist_changes(uri, |current| {
            let raw: Vec<&str> = current.contents.items.iter().map(|i| i.uri()).collect();
            let (from_raw, to_raw) = move_raw_indexes(&raw, from, to, track).ok_or_else(|| anyhow::anyhow!(t!("spotify.parca_listede_yok")))?;
            let mut mov = Mov::new();
            mov.set_from_index(from_raw as i32);
            mov.set_length(1);
            mov.set_to_index(to_raw as i32);
            let mut op = Op::new();
            op.set_kind(Kind::MOV);
            op.mov = protobuf::MessageField::some(mov);
            Ok(op)
        })
        .await
    }

    /// Güncel sürümü al, değişikliği (`build` güncel içerikten kurar) o sürüme göre yolla.
    async fn playlist_changes(&self, uri: &str, build: impl FnOnce(&SelectedListContent) -> Result<librespot::protocol::playlist4_external::Op>) -> Result<()> {
        use librespot::protocol::playlist4_external::{ChangeInfo, Delta, ListChanges};
        let id = librespot::core::SpotifyId::from_base62(uri.rsplit(':').next().unwrap_or(""))?;
        let current = SelectedListContent::parse_from_bytes(&self.session.spclient().get_playlist(&id).await?)?;
        let op = build(&current)?;
        let mut info = ChangeInfo::new();
        info.set_user(self.session.username());
        info.set_timestamp(chrono::Utc::now().timestamp_millis());
        let mut delta = Delta::new();
        delta.ops.push(op);
        delta.info = protobuf::MessageField::some(info);
        let mut changes = ListChanges::new();
        changes.set_base_revision(current.revision().to_vec());
        changes.deltas.push(delta);
        changes.set_want_resulting_revisions(true);
        let endpoint = format!("/playlist/v2/playlist/{}/changes", id.to_base62()?);
        self.session.spclient().request_with_protobuf(&http::Method::POST, &endpoint, None, &changes).await?;
        Ok(())
    }

    /// Kapaksız playlist için Spotify'ın yaptığı gibi ilk dört farklı albümden 2×2 mozaik.
    pub async fn mosaic(&self, uri: &str) -> Option<String> {
        let tracks = self.playlist_tracks(uri).await.ok()?;
        let mut ids: Vec<String> = Vec::new();
        for (t, _) in tracks.iter().take(40) {
            let Ok(id) = SpotifyUri::from_uri(t) else { continue };
            let Ok(meta) = librespot::metadata::Track::get(&self.session, &id).await else { continue };
            let Some(cover) = meta.album.covers.iter().find(|c| c.size == ImageSize::DEFAULT).or(meta.album.covers.first()) else {
                continue;
            };
            let Ok(h) = cover.id.to_base16() else { continue };
            if !ids.contains(&h) {
                ids.push(h);
            }
            if ids.len() == 4 {
                return Some(format!("https://mosaic.scdn.co/640/{}", ids.concat()));
            }
        }
        ids.first().map(|h| format!("https://i.scdn.co/image/{h}"))
    }

    /// Beğen / beğeniyi kaldır ("Beğenilen Şarkılar" koleksiyonu).
    pub async fn set_liked(&self, uri: &str, liked: bool) -> Result<()> {
        self.collection_set("collection", uri, liked).await
    }

    /// Sanatçıyı takip et / bırak (kütüphanenin "artist" kümesi).
    pub async fn set_following(&self, artist_uri: &str, follow: bool) -> Result<()> {
        self.collection_set("artist", artist_uri, follow).await
    }

    /// Koleksiyon kümesinin bütün öğeleri (`collection2v2.PageRequest` → `PageResponse`):
    /// (adres, eklenme zamanı sn). "collection" kümesinde beğenilen parçalar ve kayıtlı albümler.
    pub async fn collection_items(&self, set: &str) -> Result<Vec<(String, i64)>> {
        let mut out = Vec::new();
        let mut token = String::new();
        for _ in 0..200 {
            let mut body = Vec::new();
            proto_bytes(&mut body, 1, self.session.username().as_bytes());
            proto_bytes(&mut body, 2, set.as_bytes());
            if !token.is_empty() {
                proto_bytes(&mut body, 3, token.as_bytes());
            }
            proto_varint(&mut body, 4 << 3);
            proto_varint(&mut body, 300);
            let mut h = http::HeaderMap::new();
            h.insert("content-type", http::HeaderValue::from_static("application/vnd.collection-v2.spotify.proto"));
            h.insert("accept", http::HeaderValue::from_static("application/vnd.collection-v2.spotify.proto"));
            let resp = self.session.spclient().request(&http::Method::POST, "/collection/v2/paging", Some(h), Some(&body)).await?;
            let (items, next) = parse_page(&resp);
            out.extend(items);
            if next.is_empty() {
                break;
            }
            token = next;
        }
        Ok(out)
    }

    /// Takip edilen podcast'ler (kütüphanenin "show" kümesi), en son eklenen önce.
    pub async fn followed_shows(&self) -> Result<Vec<Show>> {
        let mut items = self.collection_items("show").await?;
        items.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
        Ok(stream::iter(items).map(|(uri, _)| async move { self.show_meta(&uri).await.ok().map(|(s, _)| s) }).buffered(8).filter_map(|s| async { s }).collect().await)
    }

    /// Şovun bilgisi ve bölüm adresleri.
    async fn show_meta(&self, uri: &str) -> Result<(Show, Vec<String>)> {
        let s = librespot::metadata::Show::get(&self.session, &SpotifyUri::from_uri(uri)?).await?;
        let show = Show { uri: uri.to_string(), name: s.name.clone(), publisher: s.publisher.clone(), image: img(&s.covers, ImageSize::DEFAULT), description: s.description.clone() };
        let eps = s.episodes.iter().filter_map(|e| e.to_uri().ok()).collect();
        Ok((show, eps))
    }

    /// Bölümler parça olarak (çalınabilsin): sırayla, en fazla `limit` tanesi.
    pub async fn episodes(&self, uris: &[String], limit: usize) -> Vec<(Track, String)> {
        stream::iter(uris.iter().take(limit).cloned())
            .map(|uri| async move {
                let e = librespot::metadata::Episode::get(&self.session, &SpotifyUri::from_uri(&uri).ok()?).await.ok()?;
                let mut t = Track::stub(Source::Spotify, uri);
                t.title = e.name.clone();
                t.artist = e.show_name.clone();
                t.duration_ms = e.duration.max(0) as u64;
                t.artwork = img(&e.covers, ImageSize::DEFAULT);
                let d = e.publish_time;
                t.album = format!("{}.{}.{}", d.day(), d.month() as u8, d.year());
                t.added_at = Some(d.as_timestamp_ms());
                Some((t, e.description.clone()))
            })
            .buffered(8)
            .filter_map(|x| async { x })
            .collect()
            .await
    }

    /// Podcast sayfası: şov + en yeni bölümler.
    pub async fn show_page(&self, uri: &str) -> Result<ShowPage> {
        let (show, eps) = self.show_meta(uri).await?;
        let list = self.episodes(&eps, 60).await;
        let mut page = ShowPage { show, ..Default::default() };
        for (t, note) in list {
            page.notes.insert(t.id.clone(), note);
            page.episodes.push(t);
        }
        page.episodes.sort_by_key(|t| std::cmp::Reverse(t.added_at.unwrap_or(0)));
        Ok(page)
    }

    /// "Bölümlerin" (daha sonra dinle) listesi, en son eklenen önce.
    pub async fn saved_episodes(&self) -> Result<Vec<Track>> {
        let mut items = self.collection_items("listenlater").await?;
        items.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
        let uris: Vec<String> = items.into_iter().map(|(u, _)| u).filter(|u| u.starts_with("spotify:episode:")).collect();
        Ok(self.episodes(&uris, 100).await.into_iter().map(|(t, _)| t).collect())
    }

    /// Podcast ara (masaüstü uygulamasının sorgusu).
    pub async fn search_podcasts(&self, q: &str) -> Result<Vec<Show>> {
        let v = self.pf(&pathfinder::SEARCH_PODCASTS, json!({"searchTerm": q, "offset": 0, "limit": 20, "numberOfTopResults": 5, "includeAudiobooks": false})).await?;
        let items = v["data"]["searchV2"]["podcasts"]["items"].as_array().cloned().unwrap_or_default();
        Ok(items
            .iter()
            .filter_map(|i| {
                let d = if i["data"].is_object() { &i["data"] } else { i };
                Some(Show {
                    uri: d["uri"].as_str()?.to_string(),
                    name: d["name"].as_str()?.to_string(),
                    publisher: d["publisher"]["name"].as_str().unwrap_or("").to_string(),
                    image: pf_image(&d["coverArt"]["sources"], 300),
                    description: String::new(),
                })
            })
            .filter(|s| s.uri.starts_with("spotify:show:"))
            .collect())
    }

    /// Podcast'i takip et / bırak.
    pub async fn set_show_follow(&self, uri: &str, follow: bool) -> Result<()> {
        self.collection_set("show", uri, follow).await
    }

    /// Kütüphanede kayıtlı albümler, en son kaydedilen önce.
    pub async fn saved_albums(&self) -> Result<Vec<AlbumCard>> {
        let mut items: Vec<(String, i64)> = self.collection_items("collection").await?.into_iter().filter(|(u, _)| u.starts_with("spotify:album:")).collect();
        items.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
        let uris: Vec<SpotifyUri> = items.iter().filter_map(|(u, _)| SpotifyUri::from_uri(u).ok()).collect();
        Ok(self.album_cards(uris).await)
    }

    /// Takip edilen sanatçılar, en son takip edilen önce.
    pub async fn followed_artists(&self) -> Result<Vec<ArtistRef>> {
        let mut items = self.collection_items("artist").await?;
        items.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
        Ok(stream::iter(items)
            .map(|(uri, _)| async move {
                let a = librespot::metadata::Artist::get(&self.session, &SpotifyUri::from_uri(&uri).ok()?).await.ok()?;
                let image = img(&a.portraits, ImageSize::DEFAULT).or_else(|| img(&a.portrait_group, ImageSize::DEFAULT));
                Some(ArtistRef { key: uri, name: a.name.clone(), image })
            })
            .buffered(8)
            .filter_map(|a| async { a })
            .collect()
            .await)
    }

    async fn collection_set(&self, set: &str, uri: &str, add: bool) -> Result<()> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let body = collection_write(&self.session.username(), set, uri, now as u32, !add);
        let mut h = http::HeaderMap::new();
        h.insert("content-type", http::HeaderValue::from_static("application/vnd.collection-v2.spotify.proto"));
        self.session.spclient().request(&http::Method::POST, "/collection/v2/write", Some(h), Some(&body)).await?;
        Ok(())
    }

    pub async fn pf(&self, q: &pathfinder::Query, vars: Value) -> Result<Value> {
        pathfinder::query(&self.session, &self.http, q, vars).await
    }

    /// Birleşik arama (masaüstü uygulamasının sorgusu): parçalar tam meta veriyle, sanatçılar,
    /// albümler ve playlist'ler.
    pub async fn search_all(&self, query: &str) -> Result<(Vec<Track>, Vec<ArtistRef>, Vec<AlbumCard>, Vec<PlaylistInfo>)> {
        let vars = json!({
            "searchTerm": query, "offset": 0, "limit": 20, "numberOfTopResults": 5,
            "includeAudiobooks": false, "includeArtistHasConcertsField": false, "includePreReleases": false,
            "includeLocalConcertsField": false, "includeAuthors": false,
        });
        let v = self.pf(&pathfinder::SEARCH_DESKTOP, vars).await?;
        let s = &v["data"]["searchV2"];
        let arr = |x: &Value| x.as_array().cloned().unwrap_or_default();
        let tracks = arr(&s["tracksV2"]["items"]).iter().filter_map(|i| pf_track(&i["item"]["data"])).collect();
        let artists = arr(&s["artists"]["items"])
            .iter()
            .filter_map(|a| {
                let d = &a["data"];
                Some(ArtistRef { key: d["uri"].as_str()?.to_string(), name: d["profile"]["name"].as_str()?.to_string(), image: pf_image(&d["visuals"]["avatarImage"]["sources"], 300) })
            })
            .collect();
        let albums = arr(&s["albumsV2"]["items"])
            .iter()
            .filter_map(|a| {
                let d = &a["data"];
                Some(AlbumCard {
                    source: Source::Spotify,
                    id: d["uri"].as_str()?.to_string(),
                    name: d["name"].as_str()?.to_string(),
                    year: d["date"]["year"].as_i64().map(|y| y as i32),
                    kind: match d["type"].as_str() {
                        Some("SINGLE") => "Single",
                        Some("EP") => "EP",
                        Some("COMPILATION") => "Derleme",
                        _ => "Albüm",
                    },
                    image: pf_image(&d["coverArt"]["sources"], 300),
                    artist: d["artists"]["items"][0]["profile"]["name"].as_str().unwrap_or("").to_string(),
                    artists: pf_artist_links(&d["artists"]),
                    ..Default::default()
                })
            })
            .collect();
        let playlists = arr(&s["playlists"]["items"]).iter().filter_map(|p| pf_playlist(&p["data"])).collect();
        Ok((tracks, artists, albums, playlists))
    }

    /// Göz at: "Hepsine göz at" kategori kartları.
    pub async fn browse_all(&self) -> Result<Vec<BrowseCategory>> {
        let vars = json!({"pagePagination": {"offset": 0, "limit": 10}, "sectionPagination": {"offset": 0, "limit": 99}, "browseEndUserIntegration": "INTEGRATION_WEB_PLAYER"});
        let v = self.pf(&pathfinder::BROWSE_ALL, vars).await?;
        let mut out = Vec::new();
        for sec in v["data"]["browseStart"]["sections"]["items"].as_array().cloned().unwrap_or_default() {
            for it in sec["sectionItems"]["items"].as_array().cloned().unwrap_or_default() {
                let uri = it["uri"].as_str().unwrap_or("");
                let card = &it["content"]["data"]["data"]["cardRepresentation"];
                let Some(title) = card["title"]["transformedLabel"].as_str() else { continue };
                // Podcast ve sesli kitap kategorileri bu istemcinin kapsamı dışında.
                if !uri.starts_with("spotify:page:") || ["Podcasts", "Audiobooks", "Podcast Charts", "Podcast New Releases"].contains(&title) {
                    continue;
                }
                out.push(BrowseCategory {
                    source: Source::Spotify,
                    uri: uri.to_string(),
                    title: title.to_string(),
                    color: card["backgroundColor"]["hex"].as_str().and_then(parse_hex).unwrap_or([40, 40, 40]),
                    image: pf_image(&card["artwork"]["sources"], 300),
                });
            }
        }
        Ok(out)
    }

    /// Bir göz at kategorisinin rafları (playlist'ler).
    pub async fn browse_page(&self, uri: &str) -> Result<Vec<Shelf>> {
        let vars = json!({"pagePagination": {"offset": 0, "limit": 10}, "sectionPagination": {"offset": 0, "limit": 20}, "uri": uri, "browseEndUserIntegration": "INTEGRATION_WEB_PLAYER", "includeEpisodeContentRatingsV2": false});
        let v = self.pf(&pathfinder::BROWSE_PAGE, vars).await?;
        let mut out = Vec::new();
        for sec in v["data"]["browse"]["sections"]["items"].as_array().cloned().unwrap_or_default() {
            let title = sec["data"]["title"]["transformedLabel"].as_str().unwrap_or("").to_string();
            let playlists: Vec<PlaylistInfo> =
                sec["sectionItems"]["items"].as_array().cloned().unwrap_or_default().iter().filter_map(|i| pf_playlist(&i["content"]["data"])).collect();
            if !playlists.is_empty() {
                out.push(Shelf { title, playlists });
            }
        }
        Ok(out)
    }

    /// Parçadan radyo: Spotify'ın "inspired by" listesi, URI'ler olarak.
    pub async fn radio(&self, track_uri: &str) -> Result<Vec<String>> {
        let bytes = self.session.spclient().get_radio_for_track(&SpotifyUri::from_uri(track_uri)?).await?;
        let v: serde_json::Value = serde_json::from_slice(&bytes)?;
        let pl = v["mediaItems"][0]["uri"].as_str().ok_or_else(|| anyhow::anyhow!(t!("spotify.radyo_listesi_yok")))?.to_string();
        Ok(self.playlist_tracks(&pl).await?.into_iter().map(|(u, _)| u).collect())
    }

    /// Profil adı ve fotoğrafı.
    pub async fn profile(&self) -> Result<(String, Option<String>)> {
        let bytes = self.session.spclient().get_user_profile(&self.session.username(), Some(0), Some(0)).await?;
        let v: serde_json::Value = serde_json::from_slice(&bytes)?;
        Ok((
            v["name"].as_str().unwrap_or(&self.session.username()).to_string(),
            v["image_url"].as_str().filter(|s| !s.is_empty()).map(String::from),
        ))
    }

    /// Şarkı sözleri; parçanın sözü yoksa `None`.
    pub async fn lyrics(&self, track_uri: &str) -> Result<Option<crate::model::Lyrics>> {
        let id = librespot::core::SpotifyId::from_base62(track_uri.rsplit(':').next().unwrap_or(""))?;
        let bytes = match self.session.spclient().get_lyrics(&id).await {
            Ok(b) => b,
            // Sözü olmayan parçada servis 404 döner.
            Err(e) if format!("{e:#}").contains("404") || format!("{e:#}").to_lowercase().contains("not found") => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let v: Value = serde_json::from_slice(&bytes)?;
        let l = &v["lyrics"];
        let raw = l["lines"].as_array().cloned().unwrap_or_default();
        let lines: Vec<(u64, String)> = raw.iter().filter_map(|x| Some((x["startTimeMs"].as_str()?.parse().unwrap_or(0), x["words"].as_str()?.trim().to_string()))).collect();
        if lines.is_empty() {
            return Ok(None);
        }
        // Hece eşitlemeli sözler: satır başına (hecenin başladığı an, satırdaki karakter konumu).
        let sync = l["syncType"].as_str().unwrap_or("");
        let words: Vec<Vec<(u64, u16)>> = if sync == "SYLLABLE_SYNCED" {
            raw.iter()
                .map(|x| {
                    let mut at = 0u16;
                    x["syllables"]
                        .as_array()
                        .map(|s| {
                            s.iter()
                                .map(|y| {
                                    let w = (y["startTimeMs"].as_str().and_then(|v| v.parse().ok()).unwrap_or(0), at);
                                    at += y["numChars"].as_str().and_then(|v| v.parse().ok()).unwrap_or(0);
                                    w
                                })
                                .collect()
                        })
                        .unwrap_or_default()
                })
                .collect()
        } else {
            Vec::new()
        };
        // Renk ARGB işaretli tamsayı (-2475494 = 0xFFDA3A1A).
        let color = v["colors"]["background"].as_i64().map(|c| {
            let c = c as u32;
            [(c >> 16) as u8, (c >> 8) as u8, c as u8]
        });
        Ok(Some(crate::model::Lyrics {
            // "UNSYNCED" dışındaki her şey zamanlı (satır ya da hece); hece eşitlemeli sözler eskiden
            // zamansız sayılıyordu.
            synced: !sync.is_empty() && sync != "UNSYNCED",
            lines,
            words,
            approx: false,
            span_ms: 0,
            heard: false,
            provider: l["providerDisplayName"].as_str().or(l["provider"].as_str()).unwrap_or("").to_string(),
            color,
        }))
    }

    /// Parçanın künyesi (rol grupları sırasıyla; aynı kişinin birden çok rolü birleştirilir).
    pub async fn credits(&self, track_uri: &str) -> Result<crate::model::Credits> {
        let v = self.pf(&pathfinder::TRACK_CREDITS, json!({"trackUri": track_uri, "contributorsLimit": 100, "contributorsOffset": 0})).await?;
        let t = &v["data"]["trackUnion"]["creditsTrait"];
        let mut groups: Vec<crate::model::CreditGroup> = Vec::new();
        for c in t["contributors"]["items"].as_array().cloned().unwrap_or_default() {
            let group = c["roleGroup"]["name"].as_str().unwrap_or(t!("spotify.kunye_diger")).to_string();
            let name = c["name"].as_str().unwrap_or("").to_string();
            let role = c["role"].as_str().unwrap_or("").to_string();
            let uri = c["uri"].as_str().unwrap_or("").to_string();
            if name.is_empty() {
                continue;
            }
            let gi = match groups.iter().position(|g| g.0 == group) {
                Some(i) => i,
                None => {
                    groups.push((group, Vec::new()));
                    groups.len() - 1
                }
            };
            match groups[gi].1.iter_mut().find(|p| p.0 == name) {
                Some(p) => {
                    if !p.1.split(", ").any(|r| r == role) {
                        p.1 = format!("{}, {role}", p.1);
                    }
                }
                None => groups[gi].1.push((name, role, uri)),
            }
        }
        let sources = t["sources"]["items"].as_array().map(|a| a.iter().filter_map(|s| s["name"].as_str().map(String::from)).collect()).unwrap_or_default();
        Ok(crate::model::Credits { groups, sources })
    }

    /// Spotify kullanıcısının görünen adı (yoksa kimliği).
    pub async fn user_name(&self, id: &str) -> Result<String> {
        let bytes = self.session.spclient().get_user_profile(id, Some(0), Some(0)).await?;
        let v: Value = serde_json::from_slice(&bytes)?;
        Ok(v["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(id).to_string())
    }

    /// Profil sayfası: takipçi/takip, herkese açık playlist'ler, son dinlenen sanatçılar.
    pub async fn my_profile(&self) -> Result<crate::model::MyProfile> {
        let bytes = self.session.spclient().get_user_profile(&self.session.username(), Some(50), Some(20)).await?;
        let v: Value = serde_json::from_slice(&bytes)?;
        let arr = |k: &str| v[k].as_array().cloned().unwrap_or_default();
        Ok(crate::model::MyProfile {
            followers: v["followers_count"].as_u64(),
            following: v["following_count"].as_u64(),
            playlists_total: v["total_public_playlists_count"].as_u64(),
            public_playlists: arr("public_playlists")
                .iter()
                .filter_map(|p| {
                    Some(PlaylistInfo {
                        source: Source::Spotify,
                        id: p["uri"].as_str()?.to_string(),
                        name: p["name"].as_str()?.to_string(),
                        image: p["image_url"].as_str().and_then(image_url),
                        owner: p["owner_name"].as_str().unwrap_or("").to_string(),
                        ..Default::default()
                    })
                })
                .collect(),
            recent_artists: arr("recently_played_artists")
                .iter()
                .filter_map(|a| Some(ArtistRef { key: a["uri"].as_str()?.to_string(), name: a["name"].as_str()?.to_string(), image: a["image_url"].as_str().and_then(image_url) }))
                .collect(),
            ..Default::default()
        })
    }

    /// Sanatçı portresi (orta boy).
    pub async fn artist_image(&self, artist_uri: &str) -> Option<String> {
        let a = librespot::metadata::Artist::get(&self.session, &SpotifyUri::from_uri(artist_uri).ok()?).await.ok()?;
        let imgs = &a.portraits;
        imgs.iter()
            .find(|i| i.size == ImageSize::DEFAULT)
            .or_else(|| imgs.first())
            .or_else(|| a.portrait_group.first())
            .and_then(|i| i.id.to_base16().ok())
            .map(|h| format!("https://i.scdn.co/image/{h}"))
    }

    /// Arkadaşların en son dinledikleri (masaüstü uygulamasının "Friend Activity" paneli).
    pub async fn friends(&self) -> Result<Vec<Friend>> {
        let bytes = self.session.spclient().request(&http::Method::GET, "/presence-view/v1/buddylist", None, None).await?;
        let v: serde_json::Value = serde_json::from_slice(&bytes)?;
        let list = v["friends"].as_array().cloned().unwrap_or_default();
        Ok(list
            .iter()
            .filter_map(|f| {
                let t = &f["track"];
                Some(Friend {
                    name: f["user"]["name"].as_str()?.to_string(),
                    image: f["user"]["imageUrl"].as_str().map(String::from),
                    track_id: t["uri"].as_str()?.to_string(),
                    track: t["name"].as_str()?.to_string(),
                    artist: t["artist"]["name"].as_str().unwrap_or("").to_string(),
                    context: t["context"]["name"].as_str().or(t["album"]["name"].as_str()).unwrap_or("").to_string(),
                    cover: t["imageUrl"].as_str().map(String::from),
                    at: f["timestamp"].as_i64().unwrap_or(0),
                })
            })
            .collect())
    }

    /// Playlist parçaları: (URI, eklenme ms).
    pub async fn playlist_tracks(&self, uri: &str) -> Result<Vec<(String, Option<i64>)>> {
        let pl = Playlist::get(&self.session, &SpotifyUri::from_uri(uri)?).await?;
        Ok(pl
            .contents
            .items
            .iter()
            .map(|i| {
                let ts = i.attributes.timestamp.as_timestamp_ms();
                (i.id.to_uri().unwrap_or_default(), (ts > 0).then_some(ts))
            })
            .filter(|(u, _)| u.starts_with("spotify:track:"))
            .collect())
    }

    /// Search only needs membership, not playlist row order. If the playlist's edit API
    /// clips its first page, follow the same context pagination as the liked collection.
    pub async fn playlist_search_ids(&self, uri: &str) -> Result<Vec<String>> {
        let pl = Playlist::get(&self.session, &SpotifyUri::from_uri(uri)?).await?;
        let mut ids: std::collections::HashSet<String> = pl.contents.items.iter().filter_map(|i| i.id.to_uri().ok())
            .filter(|u| u.starts_with("spotify:track:")).collect();
        if pl.contents.is_truncated && let Ok(ctx) = self.session.spclient().get_context(uri).await {
            let mut followed = std::collections::HashSet::new();
            for page in &ctx.pages {
                ids.extend(page.tracks.iter().map(|t| t.uri().to_string()).filter(|u| u.starts_with("spotify:track:")));
                let mut next = page.next_page_url.clone();
                while let Some(url) = next.filter(|u| !u.is_empty() && followed.insert(u.clone())) {
                    let Ok(bytes) = self.session.spclient().get_next_page(&url).await else { break };
                    let Ok(json) = std::str::from_utf8(&bytes) else { break };
                    let Ok(p) = protobuf_json_mapping::parse_from_str::<librespot::protocol::context_page::ContextPage>(json) else { break };
                    ids.extend(p.tracks.iter().map(|t| t.uri().to_string()).filter(|u| u.starts_with("spotify:track:")));
                    next = p.next_page_url.clone();
                }
            }
        }
        let mut ids: Vec<_> = ids.into_iter().collect();
        ids.sort_unstable();
        Ok(ids)
    }

    pub async fn search(&self, query: &str) -> Result<Vec<String>> {
        let q: String = query.split_whitespace().collect::<Vec<_>>().join("+");
        let ctx = self.session.spclient().get_context(&format!("spotify:search:{q}")).await?;
        Ok(ctx
            .pages
            .iter()
            .flat_map(|p| p.tracks.iter().map(|t| t.uri().to_string()))
            .filter(|u| u.starts_with("spotify:track:"))
            .collect())
    }

    /// "Şimdi çalıyor" ve temaların arka planı için büyük kapak (listelerde küçüğü tutuyoruz).
    pub async fn cover_large(&self, uri: &str) -> Option<String> {
        let t = librespot::metadata::Track::get(&self.session, &SpotifyUri::from_uri(uri).ok()?).await.ok()?;
        let covers = &t.album.covers;
        covers
            .iter()
            .find(|c| c.size == ImageSize::LARGE)
            .or_else(|| covers.iter().find(|c| c.size == ImageSize::DEFAULT))
            .or_else(|| covers.first())
            .and_then(|c| c.id.to_base16().ok())
            .map(|hex| format!("https://i.scdn.co/image/{hex}"))
    }

    /// Sanatçı sayfası: masaüstü uygulamasının özet sorgusu (popüler parçalar ve dinlenme
    /// sayıları, yayınlar, benzer sanatçılar, istatistikler, bağlantılar). Sorgu geçersiz
    /// olursa (Spotify güncellendi) librespot meta verisinden daha sade bir sayfa kurulur.
    pub async fn artist_page(&self, uri: &str) -> Result<ArtistPage> {
        match self.pf(&pathfinder::ARTIST_OVERVIEW, json!({"uri": uri, "locale": "", "preReleaseV2": false})).await {
            Ok(v) => {
                if let Some(dir) = std::env::var_os("SOUNDIFY_DUMP") {
                    let _ = std::fs::write(std::path::Path::new(&dir).join("artist-overview.json"), serde_json::to_vec_pretty(&v).unwrap_or_default());
                }
                let p = parse_overview(uri, &v["data"]["artistUnion"]);
                if !p.name.is_empty() {
                    return Ok(p);
                }
                self.artist_page_meta(uri).await
            }
            Err(e) => {
                log::warn!("sanatçı özeti: {e:#}");
                self.artist_page_meta(uri).await
            }
        }
    }

    /// Yedek sanatçı sayfası: librespot meta verisi (popüler, albümler, single'lar, benzerler).
    async fn artist_page_meta(&self, uri: &str) -> Result<ArtistPage> {
        let a = librespot::metadata::Artist::get(&self.session, &SpotifyUri::from_uri(uri)?).await?;
        let top: Vec<String> = a.top_tracks.for_country(&self.session.country()).iter().take(10).filter_map(|u| u.to_uri().ok()).collect();
        let albums: Vec<SpotifyUri> = a.albums_current().take(24).cloned().collect();
        let singles: Vec<SpotifyUri> = a.singles_current().take(24).cloned().collect();
        let related: Vec<(String, String, Option<String>)> =
            a.related.iter().take(12).filter_map(|r| Some((r.id.to_uri().ok()?, r.name.clone(), img(&r.portraits, ImageSize::DEFAULT)))).collect();
        let need_img: Vec<String> = related.iter().filter(|r| r.2.is_none()).map(|r| r.0.clone()).collect();
        let (top, mut albums, mut singles, imgs) = futures::join!(
            self.tracks_meta(top),
            self.album_cards(albums),
            self.album_cards(singles),
            stream::iter(need_img).map(|u| async move { (u.clone(), self.artist_image(&u).await) }).buffered(6).collect::<Vec<_>>(),
        );
        let a_ov: Option<&Value> = None;
        // En yeni önce (Spotify'ın diskografi sırası).
        albums.sort_by_key(|c| std::cmp::Reverse(c.year));
        singles.sort_by_key(|c| std::cmp::Reverse(c.year));
        let imgs: std::collections::HashMap<String, Option<String>> = imgs.into_iter().collect();
        let mut related: Vec<ArtistRef> = related
            .into_iter()
            .map(|(key, name, image)| {
                let image = image.or_else(|| imgs.get(&key).cloned().flatten());
                ArtistRef { key, name, image }
            })
            .collect();
        if related.is_empty()
            && let Some(o) = a_ov
        {
            related = o["relatedContent"]["relatedArtists"]["items"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .take(16)
                .filter_map(|r| Some(ArtistRef { key: r["uri"].as_str()?.to_string(), name: r["profile"]["name"].as_str()?.to_string(), image: pf_image(&r["visuals"]["avatarImage"]["sources"], 300) }))
                .collect();
        }
        let bio = a.biographies.first().map(|b| html_unescape(&b.text)).filter(|b| !b.is_empty()).or_else(|| a_ov.and_then(|o| o["profile"]["biography"]["text"].as_str()).map(html_unescape)).unwrap_or_default();
        Ok(ArtistPage {
            key: uri.to_string(),
            source: Source::Spotify,
            name: a.name.clone(),
            image: img(&a.portrait_group, ImageSize::LARGE).or_else(|| img(&a.portraits, ImageSize::LARGE)),
            banner: a_ov.and_then(|o| o["headerImage"]["data"]["sources"][0]["url"].as_str()).map(String::from),
            followers: a_ov.and_then(|o| o["stats"]["followers"].as_u64()),
            monthly: a_ov.and_then(|o| o["stats"]["monthlyListeners"].as_u64()),
            bio,
            top,
            latest: Vec::new(),
            albums,
            singles,
            related,
            playlists: a_ov
                .map(|o| o["profile"]["playlistsV2"]["items"].as_array().cloned().unwrap_or_default().iter().filter_map(|p| pf_playlist(&p["data"])).collect())
                .unwrap_or_default(),
            following: a_ov.and_then(|o| o["saved"].as_bool()),
            gallery: a_ov.map(|o| o["visuals"]["gallery"]["items"].as_array().cloned().unwrap_or_default().iter().filter_map(|g| pf_image(&g["sources"], 1000)).take(12).collect()).unwrap_or_default(),
            url: uri.strip_prefix("spotify:artist:").map(|id| format!("https://open.spotify.com/artist/{id}")),
            ..Default::default()
        })
    }

    async fn album_cards(&self, uris: Vec<SpotifyUri>) -> Vec<AlbumCard> {
        stream::iter(uris)
            .map(|u| async move {
                let a = librespot::metadata::Album::get(&self.session, &u).await.ok()?;
                Some(AlbumCard {
                    source: Source::Spotify,
                    id: u.to_uri().ok()?,
                    name: a.name.clone(),
                    year: Some(a.date.year()),
                    kind: album_kind(a.album_type),
                    image: img(&a.covers, ImageSize::DEFAULT),
                    artist: a.artists.first().map(|x| x.name.clone()).unwrap_or_default(),
                    artists: a.artists.iter().filter_map(|x| Some((x.name.clone(), x.id.to_uri().ok()?))).collect(),
                    date: fmt_release(Some(a.date.year()), Some(u8::from(a.date.month())), Some(a.date.day()), "DAY"),
                    tracks: None,
                })
            })
            .buffered(8)
            .filter_map(|c| async { c })
            .collect()
            .await
    }

    /// Sanatçının bütün yayınları, en yeni önce (50'şerlik sayfalarla).
    pub async fn discography(&self, uri: &str) -> Result<Vec<AlbumCard>> {
        let mut out = Vec::new();
        let mut offset = 0;
        loop {
            let v = self.pf(&pathfinder::DISCOGRAPHY_ALL, json!({"uri": uri, "offset": offset, "limit": 50, "order": "DATE_DESC"})).await?;
            let all = &v["data"]["artistUnion"]["discography"]["all"];
            let items = all["items"].as_array().cloned().unwrap_or_default();
            out.extend(items.iter().filter_map(|x| pf_release(&x["releases"]["items"][0])));
            let total = all["totalCount"].as_u64().unwrap_or(0) as usize;
            offset += 50;
            if items.is_empty() || offset >= total || offset >= 1000 {
                break;
            }
        }
        Ok(out)
    }

    /// Sanatçının en yeni yayınları (en yeni önce): (kart, "YYYY-AA-GG").
    pub async fn latest_releases(&self, uri: &str, limit: usize) -> Result<Vec<(AlbumCard, String)>> {
        let v = self.pf(&pathfinder::DISCOGRAPHY_ALL, json!({"uri": uri, "offset": 0, "limit": limit, "order": "DATE_DESC"})).await?;
        let items = v["data"]["artistUnion"]["discography"]["all"]["items"].as_array().cloned().unwrap_or_default();
        Ok(items
            .iter()
            .filter_map(|x| {
                let r = &x["releases"]["items"][0];
                let day = r["date"]["isoString"].as_str().and_then(|s| s.get(..10)).map(String::from)?;
                Some((pf_release(r)?, day))
            })
            .collect())
    }

    /// Kullanıcının en çok dinledikleri. `range`: "SHORT_TERM" (son 4 hafta), "MEDIUM_TERM"
    /// (6 ay), "LONG_TERM" (bütün zamanlar).
    pub async fn top_content(&self, range: &str) -> Result<(Vec<ArtistRef>, Vec<Track>)> {
        let input = json!({"offset": 0, "limit": 20, "sortBy": "AFFINITY", "timeRange": range});
        let v = self.pf(&pathfinder::USER_TOP_CONTENT, json!({"includeTopArtists": true, "topArtistsInput": input, "includeTopTracks": true, "topTracksInput": input})).await?;
        let p = &v["data"]["me"]["profile"];
        let artists = p["topArtists"]["items"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| {
                        let d = &x["data"];
                        Some(ArtistRef { key: d["uri"].as_str()?.to_string(), name: d["profile"]["name"].as_str()?.to_string(), image: pf_image(&d["visuals"]["avatarImage"]["sources"], 320) })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let tracks = p["topTracks"]["items"].as_array().map(|a| a.iter().filter_map(|x| pf_track(&x["data"])).collect()).unwrap_or_default();
        Ok((artists, tracks))
    }

    /// Başlık/sanatçı bilgisi henüz gelmemiş beğenileri, yalnız aranan sanatçının
    /// yayınlarıyla karşılaştır. Albüm metadata'sı tek istekte diskin parça URI'lerini verir.
    pub async fn liked_in_artist_catalog(&self, artist: &str, missing: &std::collections::HashSet<String>) -> Vec<Track> {
        use librespot::metadata::{Album, Artist};
        let Ok(id) = SpotifyUri::from_uri(artist) else { return Vec::new() };
        let Ok(artist_data) = Artist::get(&self.session, &id).await else { return Vec::new() };
        let mut seen_albums = std::collections::HashSet::new();
        let albums: Vec<_> = artist_data.albums_current().chain(artist_data.singles_current())
            .chain(artist_data.appears_on_albums_current()).chain(artist_data.compilations_current())
            .filter(|uri| seen_albums.insert((*uri).clone())).take(40).cloned().collect();
        let mut known = std::collections::HashSet::new();
        let mut candidates: Vec<_> = artist_data.top_tracks.for_country(&self.session.country())
            .iter().filter_map(|uri| uri.to_uri().ok())
            .filter(|uri| missing.contains(uri) && known.insert(uri.clone())).collect();
        let mut pages = stream::iter(albums).map(|uri| async move { Album::get(&self.session, &uri).await.ok() }).buffered(5);
        while let Some(page) = pages.next().await {
            if let Some(album) = page {
                candidates.extend(album.tracks().filter_map(|uri| uri.to_uri().ok())
                    .filter(|uri| missing.contains(uri) && known.insert(uri.clone())));
            }
            if known.len() == missing.len() {
                break;
            }
        }
        // Derleme/konuk yayınları başka sanatçıların parçalarını da barındırabilir.
        self.tracks_meta(candidates).await.into_iter()
            .filter(|t| t.artist_links().iter().any(|&(_, id)| id == artist))
            .collect()
    }

    /// Albümün bütün parçaları (disk sırasıyla), künye bilgileriyle.
    pub async fn album_page(&self, uri: &str) -> Result<AlbumPage> {
        let a = librespot::metadata::Album::get(&self.session, &SpotifyUri::from_uri(uri)?).await?;
        let uris: Vec<String> = a.tracks().filter_map(|u| u.to_uri().ok()).collect();
        let tracks = self.tracks_meta(uris).await;
        let d = &a.date;
        Ok(AlbumPage {
            id: uri.to_string(),
            name: a.name.clone(),
            artist: a.artists.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(", "),
            artist_key: a.artists.first().and_then(|x| x.id.to_uri().ok()).unwrap_or_default(),
            kind: album_kind(a.album_type),
            year: Some(d.year()),
            date: fmt_release(Some(d.year()), Some(u8::from(d.month())), Some(d.day()), "DAY"),
            label: a.label.clone(),
            image: img(&a.covers, ImageSize::LARGE),
            tracks,
            artists: a.artists.iter().filter_map(|x| Some((x.name.clone(), x.id.to_uri().ok()?))).collect(),
            copyright: a.copyrights.iter().map(|c| format!("{} {}", if format!("{:?}", c.copyright_type).contains('P') { "℗" } else { "©" }, c.text.trim_start_matches(['©', '℗', ' ']))).collect(),
        })
    }

    /// Parçanın albümü ("spotify:album:…"); kütüphaneden açılan albümleri servise bağlar.
    pub async fn album_of_track(&self, track_uri: &str) -> Result<String> {
        let t = librespot::metadata::Track::get(&self.session, &SpotifyUri::from_uri(track_uri)?).await?;
        Ok(t.album.id.to_uri()?)
    }

    /// Birden çok parçanın meta verisi, paralel. Başarısız olanlar atlanır.
    /// Parça metası toplu: tek istekte 200 parça (extended-metadata). Parça parça istemek
    /// ~300 istekten sonra Spotify'ın sınırına takılıyor, kalan binlerce beğeni hiç
    /// yüklenmiyordu (aramada görünmüyorlardı).
    async fn track_meta_batch(&self, uris: &[String]) -> std::collections::HashMap<String, librespot::metadata::Track> {
        use librespot::metadata::Metadata;
        use librespot::protocol::extended_metadata::{BatchedEntityRequest, EntityRequest, ExtensionQuery};
        use librespot::protocol::extension_kind::ExtensionKind;
        use protobuf::{EnumOrUnknown, Message};
        let mut out = std::collections::HashMap::new();
        let chunks: Vec<Vec<String>> = uris.iter().filter(|u| u.starts_with("spotify:track:")).cloned()
            .collect::<Vec<_>>().chunks(200).map(<[String]>::to_vec).collect();
        let mut pages = stream::iter(chunks).map(|chunk| async move {
            let req = BatchedEntityRequest {
                entity_request: chunk.iter().map(|u| EntityRequest {
                    entity_uri: u.clone(),
                    query: vec![ExtensionQuery { extension_kind: EnumOrUnknown::new(ExtensionKind::TRACK_V4), ..Default::default() }],
                    ..Default::default()
                }).collect(),
                ..Default::default()
            };
            for attempt in 0..3u64 {
                match self.session.spclient().get_extended_metadata(req.clone()).await {
                    Ok(r) => return Some(r),
                    Err(e) => {
                        log::info!("toplu parça metası ({} parça): {e}; yeniden {}", chunk.len(), attempt + 1);
                        tokio::time::sleep(std::time::Duration::from_secs(1 + attempt * 2)).await;
                    }
                }
            }
            None
        }).buffered(2);
        while let Some(res) = pages.next().await {
            let Some(res) = res else { continue };
            for em in &res.extended_metadata {
                for d in &em.extension_data {
                    let uri = d.entity_uri.clone();
                    let Some(any) = d.extension_data.as_ref() else { continue };
                    let Ok(msg) = librespot::protocol::metadata::Track::parse_from_bytes(&any.value) else { continue };
                    let Ok(id) = SpotifyUri::from_uri(&uri) else { continue };
                    if let Ok(t) = librespot::metadata::Track::parse(&msg, &id) {
                        out.insert(uri, t);
                    }
                }
            }
        }
        out
    }

    pub async fn tracks_meta(&self, uris: Vec<String>) -> Vec<Track> {
        let batch = std::sync::Arc::new(if uris.len() > 3 { self.track_meta_batch(&uris).await } else { Default::default() });
        stream::iter(uris)
            .map(|uri| {
                let s = self.session.clone();
                let batch = batch.clone();
                async move {
                    let id = SpotifyUri::from_uri(&uri).ok()?;
                    let t = match batch.get(&uri) {
                        Some(t) => t.clone(),
                        None => tokio::time::timeout(
                            std::time::Duration::from_secs(8),
                            librespot::metadata::Track::get(&s, &id),
                        ).await.ok()?.ok()?,
                    };
                    let covers = &t.album.covers;
                    let cover = covers
                        .iter()
                        .find(|c| c.size == ImageSize::SMALL)
                        .or_else(|| covers.first())
                        .and_then(|c| c.id.to_base16().ok())
                        .map(|hex| format!("https://i.scdn.co/image/{hex}"));
                    // Some tracks have only the basic Spotify artist credits, not role data.
                    let mut credits: Vec<_> = t.artists.iter().filter_map(|a| Some((a.name.as_str(), a.id.to_uri().ok()?))).collect();
                    for a in t.artists_with_role.iter() {
                        if let Ok(id) = a.id.to_uri()
                            && !credits.iter().any(|(_, saved)| *saved == id)
                        {
                            credits.push((a.name.as_str(), id));
                        }
                    }
                    let artist = credits.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", ");
                    let artist_id = credits.first().map(|(_, id)| id.clone()).unwrap_or_default();
                    let artists = crate::model::encode_artists(credits.iter().map(|(name, id)| (*name, id.as_str())));
                    Some(Track {
                        source: Source::Spotify,
                        id: uri,
                        title: t.name,
                        artist,
                        duration_ms: t.duration.max(0) as u64,
                        artwork: cover,
                        album: t.album.name,
                        added_at: None,
                        artist_id,
                        artists,
                        uploader: String::new(),
                    })
                }
            })
            // `buffered` sırayı korur: arama sonuçlarında alaka sırası önemli.
            .buffered(8)
            .filter_map(|t| async { t })
            .collect()
            .await
    }
}

/// Yalnız parçaları sayan listedeki `index`'i ham listedeki konuma çevirir (arada bölüm, yerel
/// dosya olabilir). O konumda `track` yoksa parçanın son geçtiği yer.
/// Taşımanın ham konumları: `from_raw` sürüklenen parçanın ham yeri; `to_raw` çıkarma SONRASI
/// listede ekleneceği ham konum (playlist4 Mov böyle uygular; görünürde parça `to`. sıraya düşer).
fn move_raw_indexes(raw: &[&str], from: usize, to: usize, track: &str) -> Option<(usize, usize)> {
    let from_raw = raw_index(raw, from, track)?;
    // Görünür parçaların ham konumları, sürüklenen çıkarılmış sayılarak.
    let tracks: Vec<usize> = raw.iter().enumerate().filter(|&(i, u)| u.starts_with("spotify:track:") && i != from_raw).map(|(i, _)| i).collect();
    let to_raw = match tracks.get(to) {
        // Hedefteki parçanın ham yeri; sürüklenen ondan önce çıkarıldıysa ham liste bir kısalır.
        Some(&i) => i - usize::from(i > from_raw),
        None => raw.len() - 1,
    };
    Some((from_raw, to_raw))
}

fn raw_index(raw: &[&str], index: usize, track: &str) -> Option<usize> {
    let at = raw.iter().enumerate().filter(|(_, u)| u.starts_with("spotify:track:")).nth(index).map(|(i, _)| i);
    match at {
        Some(i) if raw[i] == track => Some(i),
        _ => raw.iter().rposition(|u| *u == track),
    }
}

/// Spotify görsel adresi: `spotify:image:<id>` ve `spotify:mosaic:<id>:<id>…` CDN adresine
/// çevrilir (mozaik: dört kapak tek görselde), https adresleri olduğu gibi.
fn image_url(s: &str) -> Option<String> {
    if let Some(ids) = s.strip_prefix("spotify:mosaic:") {
        return Some(format!("https://mosaic.scdn.co/640/{}", ids.replace(':', "")));
    }
    if let Some(id) = s.strip_prefix("spotify:image:") {
        return Some(format!("https://i.scdn.co/image/{id}"));
    }
    if let Some(rest) = s.strip_prefix("http://") {
        return Some(format!("https://{rest}"));
    }
    s.starts_with("https://").then(|| s.to_string())
}

/// Pathfinder parçası → ortak model.
fn pf_track(d: &Value) -> Option<Track> {
    let artists: Vec<&Value> = d["artists"]["items"].as_array()?.iter().collect();
    Some(Track {
        source: Source::Spotify,
        id: d["uri"].as_str()?.to_string(),
        title: d["name"].as_str()?.to_string(),
        artist: artists.iter().filter_map(|a| a["profile"]["name"].as_str()).collect::<Vec<_>>().join(", "),
        duration_ms: d["duration"]["totalMilliseconds"].as_u64().unwrap_or(0),
        artwork: pf_image(&d["albumOfTrack"]["coverArt"]["sources"], 64),
        album: d["albumOfTrack"]["name"].as_str().unwrap_or("").to_string(),
        added_at: None,
        artist_id: artists.first().and_then(|a| a["uri"].as_str()).unwrap_or("").to_string(),
        artists: crate::model::encode_artists(artists.iter().map(|a| (a["profile"]["name"].as_str().unwrap_or(""), a["uri"].as_str().unwrap_or("")))),
        uploader: String::new(),
    })
}

/// Yayın tarihi okunur biçimde; kesinliğe göre "11 Eylül 2026", "Eylül 2026" ya da "2026".
pub(crate) fn fmt_release(year: Option<i32>, month: Option<u8>, day: Option<u8>, precision: &str) -> String {
    let Some(y) = year else { return String::new() };
    let months = [
        t!("spotify.ay_01"),
        t!("spotify.ay_02"),
        t!("spotify.ay_03"),
        t!("spotify.ay_04"),
        t!("spotify.ay_05"),
        t!("spotify.ay_06"),
        t!("spotify.ay_07"),
        t!("spotify.ay_08"),
        t!("spotify.ay_09"),
        t!("spotify.ay_10"),
        t!("spotify.ay_11"),
        t!("spotify.ay_12"),
    ];
    let m = month.filter(|m| (1..=12).contains(m)).map(|m| months[m as usize - 1]);
    match (precision, m, day) {
        ("DAY", Some(m), Some(d)) => t!("spotify.tarih_gun", gun = d, ay = m, yil = y),
        ("DAY" | "MONTH", Some(m), _) => t!("spotify.tarih_ay", ay = m, yil = y),
        _ => y.to_string(),
    }
}

/// Pathfinder tarih nesnesi: `{year, month, day, precision}` ya da `{isoString, precision}`.
fn pf_date(d: &Value) -> (Option<i32>, String) {
    let iso = d["isoString"].as_str().unwrap_or("");
    let num = |k: &str, range: std::ops::Range<usize>| d[k].as_i64().or_else(|| iso.get(range)?.parse().ok());
    let year = num("year", 0..4).map(|y| y as i32);
    let month = num("month", 5..7).map(|m| m as u8);
    let day = num("day", 8..10).map(|x| x as u8);
    (year, fmt_release(year, month, day, d["precision"].as_str().unwrap_or("YEAR")))
}

/// Pathfinder `artists.items` → (ad, `spotify:artist:…`).
fn pf_artist_links(v: &Value) -> Vec<(String, String)> {
    v["items"].as_array().map(|a| a.iter().filter_map(|x| Some((x["profile"]["name"].as_str()?.to_string(), x["uri"].as_str()?.to_string()))).collect()).unwrap_or_default()
}

/// Pathfinder yayını (albüm, single, EP, derleme) → kart.
fn pf_release(r: &Value) -> Option<AlbumCard> {
    let kind = match r["type"].as_str().unwrap_or("") {
        "SINGLE" => "Single",
        "EP" => "EP",
        "COMPILATION" => "Derleme",
        _ => "Albüm",
    };
    let (year, date) = pf_date(&r["date"]);
    Some(AlbumCard {
        source: Source::Spotify,
        id: r["uri"].as_str()?.to_string(),
        name: r["name"].as_str()?.to_string(),
        year,
        kind,
        image: pf_image(&r["coverArt"]["sources"], 300),
        artist: r["artists"]["items"].as_array().map(|a| a.iter().filter_map(|x| x["profile"]["name"].as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default(),
        artists: pf_artist_links(&r["artists"]),
        date,
        tracks: r["tracks"]["totalCount"].as_u64().map(|n| n as u32),
    })
}

/// Sanatçı özeti (`queryArtistOverview` → `artistUnion`) → sayfa.
fn parse_overview(uri: &str, a: &Value) -> ArtistPage {
    let items = |v: &Value| v["items"].as_array().cloned().unwrap_or_default();
    let releases = |v: &Value| items(v).iter().filter_map(|x| pf_release(&x["releases"]["items"][0])).collect::<Vec<_>>();
    let d = &a["discography"];
    let top_items = items(&d["topTracks"]);
    let top: Vec<Track> = top_items.iter().filter_map(|x| pf_track(&x["track"])).collect();
    let top_plays = top_items.iter().filter(|x| pf_track(&x["track"]).is_some()).map(|x| x["track"]["playcount"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0)).collect();
    let mut playlists: Vec<PlaylistInfo> = Vec::new();
    for v in [&a["profile"]["playlistsV2"], &a["relatedContent"]["featuringV2"], &a["relatedContent"]["discoveredOnV2"]] {
        for p in items(v).iter().filter_map(|x| pf_playlist(&x["data"])) {
            if !playlists.iter().any(|q| q.id == p.id) {
                playlists.push(p);
            }
        }
    }
    let rgb = |c: &Value| Some([c["red"].as_u64()? as u8, c["green"].as_u64()? as u8, c["blue"].as_u64()? as u8]);
    let banner = a["headerImage"]["data"]["sources"].as_array().and_then(|s| s.iter().max_by_key(|x| x["maxWidth"].as_i64().or(x["width"].as_i64()).unwrap_or(0))?["url"].as_str()).map(String::from);
    ArtistPage {
        key: uri.to_string(),
        source: Source::Spotify,
        name: a["profile"]["name"].as_str().unwrap_or("").to_string(),
        image: pf_image(&a["visuals"]["avatarImage"]["sources"], 640),
        banner,
        followers: a["stats"]["followers"].as_u64(),
        monthly: a["stats"]["monthlyListeners"].as_u64(),
        world_rank: a["stats"]["worldRank"].as_u64().filter(|r| *r > 0).map(|r| r as u32),
        top_cities: items(&a["stats"]["topCities"])
            .iter()
            .filter_map(|c| Some((c["city"].as_str()?.to_string(), c["country"].as_str().unwrap_or("").to_string(), c["numberOfListeners"].as_u64()?)))
            .collect(),
        bio: html_unescape(a["profile"]["biography"]["text"].as_str().unwrap_or("")),
        verified: a["profile"]["verified"].as_bool().unwrap_or(false),
        links: items(&a["profile"]["externalLinks"]).iter().filter_map(|l| Some((link_name(l["name"].as_str()?), l["url"].as_str()?.to_string()))).collect(),
        top,
        top_plays,
        latest_release: pf_release(&d["latest"]),
        popular: releases(&d["popularReleasesAlbums"]).into_iter().take(12).collect(),
        albums: releases(&d["albums"]),
        singles: releases(&d["singles"]),
        compilations: releases(&d["compilations"]),
        appears_on: releases(&a["relatedContent"]["appearsOn"]),
        totals: [&d["albums"], &d["singles"], &d["compilations"]].map(|v| v["totalCount"].as_u64().unwrap_or(0) as u32),
        related: items(&a["relatedContent"]["relatedArtists"])
            .iter()
            .filter_map(|r| Some(ArtistRef { key: r["uri"].as_str()?.to_string(), name: r["profile"]["name"].as_str()?.to_string(), image: pf_image(&r["visuals"]["avatarImage"]["sources"], 320) }))
            .collect(),
        playlists,
        following: a["saved"].as_bool(),
        gallery: items(&a["visuals"]["gallery"]).iter().filter_map(|g| pf_image(&g["sources"], 1000)).take(12).collect(),
        color: rgb(&a["visualIdentity"]["wideFullBleedImage"]["extractedColorSet"]["highContrast"]["backgroundBase"]),
        url: a["sharingInfo"]["shareUrl"].as_str().map(|u| u.split('?').next().unwrap_or(u).to_string()).or_else(|| uri.strip_prefix("spotify:artist:").map(|id| format!("https://open.spotify.com/artist/{id}"))),
        ..Default::default()
    }
}

/// Dış bağlantı adı ("INSTAGRAM" → "Instagram").
fn link_name(s: &str) -> String {
    match s {
        "WIKIPEDIA" => "Wikipedia".into(),
        "TWITTER" => "X (Twitter)".into(),
        s => {
            let lower = s.to_lowercase();
            let mut c = lower.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

fn pf_playlist(d: &Value) -> Option<PlaylistInfo> {
    let uri = d["uri"].as_str()?;
    if !uri.starts_with("spotify:playlist:") {
        return None;
    }
    let owner = d["ownerV2"]["data"]["name"].as_str().unwrap_or("").to_string();
    Some(PlaylistInfo {
        source: Source::Spotify,
        id: uri.to_string(),
        name: d["name"].as_str()?.to_string(),
        description: html_unescape(d["description"].as_str().unwrap_or("")),
        image: pf_image(&d["images"]["items"][0]["sources"], 300),
        made_for_you: owner == "Spotify",
        owner,
        len: 0,
        editable: false,
    })
}

/// Görsel kaynaklarından istenen boya en yakını (boyutsuz kaynak varsa o).
fn pf_image(sources: &Value, want: i64) -> Option<String> {
    let arr = sources.as_array()?;
    arr.iter()
        .min_by_key(|s| s["width"].as_i64().map_or(0, |w| (w - want).abs()))
        .and_then(|s| s["url"].as_str())
        .map(String::from)
}

fn parse_hex(h: &str) -> Option<[u8; 3]> {
    let h = h.trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([p(0)?, p(2)?, p(4)?])
}

/// Tercih edilen boyuttaki görsel; yoksa en genişi.
fn img(images: &[librespot::metadata::image::Image], prefer: ImageSize) -> Option<String> {
    images
        .iter()
        .find(|i| i.size == prefer)
        .or_else(|| images.iter().max_by_key(|i| i.width))
        .and_then(|i| i.id.to_base16().ok())
        .map(|h| format!("https://i.scdn.co/image/{h}"))
}

fn album_kind(t: librespot::metadata::album::AlbumType) -> &'static str {
    use librespot::metadata::album::AlbumType as T;
    match t {
        T::SINGLE => "Single",
        T::EP => "EP",
        T::COMPILATION => "Derleme",
        _ => "Albüm",
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Spotify açıklamaları HTML kaçışlı geliyor ("ain&#x27;t").
fn html_unescape(s: &str) -> String {
    // Playlist açıklamalarında <a href="spotify:…">…</a> bağlantıları geliyor; etiketleri at, metni tut.
    let mut plain = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => plain.push(c),
            _ => {}
        }
    }
    plain.replace("&#x27;", "'").replace("&#39;", "'").replace("&quot;", "\"").replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">")
}

fn proto_varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// Protobuf uzunluklu alan (metin, bayt, iç mesaj).
fn proto_bytes(out: &mut Vec<u8>, field: u64, data: &[u8]) {
    proto_varint(out, (field << 3) | 2);
    proto_varint(out, data.len() as u64);
    out.extend_from_slice(data);
}

/// `PageResponse`: 1 items { 1 uri, 2 added_at, 3 is_removed }, 2 next_page_token.
fn parse_page(buf: &[u8]) -> (Vec<(String, i64)>, String) {
    let mut items = Vec::new();
    let mut next = String::new();
    for (field, data) in proto_fields(buf) {
        match (field, data) {
            (1, ProtoVal::Bytes(item)) => {
                let (mut uri, mut at, mut removed) = (String::new(), 0i64, false);
                for (f, v) in proto_fields(item) {
                    match (f, v) {
                        (1, ProtoVal::Bytes(b)) => uri = String::from_utf8_lossy(b).into_owned(),
                        (2, ProtoVal::Int(n)) => at = n as i64,
                        (3, ProtoVal::Int(n)) => removed = n != 0,
                        _ => {}
                    }
                }
                if !uri.is_empty() && !removed {
                    items.push((uri, at));
                }
            }
            (2, ProtoVal::Bytes(b)) => next = String::from_utf8_lossy(b).into_owned(),
            _ => {}
        }
    }
    (items, next)
}

enum ProtoVal<'a> {
    Int(u64),
    Bytes(&'a [u8]),
}

/// Bir protobuf mesajının üst düzey alanları (sırasıyla).
fn proto_fields(buf: &[u8]) -> Vec<(u64, ProtoVal<'_>)> {
    fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
        let (mut v, mut shift) = (0u64, 0);
        loop {
            let byte = *b.get(*i)?;
            *i += 1;
            v |= ((byte & 0x7f) as u64) << shift;
            if byte & 0x80 == 0 {
                return Some(v);
            }
            shift += 7;
            if shift > 63 {
                return None;
            }
        }
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < buf.len() {
        let Some(key) = varint(buf, &mut i) else { break };
        let field = key >> 3;
        match key & 7 {
            0 => match varint(buf, &mut i) {
                Some(v) => out.push((field, ProtoVal::Int(v))),
                None => break,
            },
            2 => {
                let Some(len) = varint(buf, &mut i) else { break };
                let end = i + len as usize;
                let Some(b) = buf.get(i..end) else { break };
                out.push((field, ProtoVal::Bytes(b)));
                i = end;
            }
            1 => i += 8,
            5 => i += 4,
            _ => break,
        }
    }
    out
}

/// `collection2v2.WriteRequest` elle kodlanmış protobuf (librespot bu .proto'yu derlemiyor):
/// 1 username, 2 set, 3 items { 1 uri, 2 added_at, 3 is_removed }, 4 client_update_id.
fn collection_write(username: &str, set: &str, uri: &str, added_at: u32, removed: bool) -> Vec<u8> {
    fn varint(out: &mut Vec<u8>, mut v: u64) {
        while v >= 0x80 {
            out.push((v as u8) | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
    }
    fn bytes_field(out: &mut Vec<u8>, field: u64, data: &[u8]) {
        varint(out, (field << 3) | 2);
        varint(out, data.len() as u64);
        out.extend_from_slice(data);
    }
    let mut item = Vec::new();
    bytes_field(&mut item, 1, uri.as_bytes());
    varint(&mut item, 2 << 3);
    varint(&mut item, added_at as u64);
    if removed {
        varint(&mut item, 3 << 3);
        varint(&mut item, 1);
    }
    let mut out = Vec::new();
    bytes_field(&mut out, 1, username.as_bytes());
    bytes_field(&mut out, 2, set.as_bytes());
    bytes_field(&mut out, 3, &item);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_rejected_refresh_asks_for_login() {
        assert!(super::token_revoked("ServerResponse { error: InvalidGrant } invalid_grant: Refresh token revoked"));
        assert!(!super::token_revoked("Request(Reqwest(error sending request: dns error: no route to host))"));
        assert!(!super::token_revoked("timed out"));
    }

    use super::{b64url, wait_for_code};

    #[test]
    fn b64url_matches_rfc7636_example() {
        // RFC 7636 Ek B: doğrulayıcı → S256 meydan okuması.
        use sha2::Digest;
        let challenge = b64url(&sha2::Sha256::digest(b"dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"));
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(b64url(b"f"), "Zg");
        assert_eq!(b64url(b"fo"), "Zm8");
        assert_eq!(b64url(b"foo"), "Zm9v");
        assert_eq!(b64url(&[0xfb, 0xff]), "-_8");
    }

    #[test]
    fn login_listener_takes_only_its_own_redirect() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let send = move |path: &str| {
            let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).unwrap();
            let mut out = String::new();
            let _ = s.read_to_string(&mut out);
            out
        };
        let t = std::thread::spawn(move || {
            let a = send("/");
            let b = send("/login?code=calinti&state=yanlis");
            let c = send("/login?code=dogru&state=dogru-state");
            (a, b, c)
        });
        let code = wait_for_code(&l, "dogru-state", "tamam", std::time::Duration::from_secs(10), || false).unwrap();
        let (a, b, c) = t.join().unwrap();
        assert_eq!(code, "dogru");
        assert!(a.starts_with("HTTP/1.1 404") && b.starts_with("HTTP/1.1 400") && c.starts_with("HTTP/1.1 200") && c.ends_with("tamam"));
        let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        assert!(wait_for_code(&l, "s", "", std::time::Duration::from_secs(5), || true).is_err(), "vazgeçilince biter");
    }

    #[test]
    fn move_raw_maps_display_to_raw_positions() {
        let raw = ["spotify:episode:e", "spotify:local:x", "spotify:track:a", "spotify:track:b", "spotify:track:c"];
        // Başa, sona ve araya taşıma: to_raw çıkarma sonrası listede eklenecek konum.
        assert_eq!(super::move_raw_indexes(&raw, 2, 0, "spotify:track:c"), Some((4, 2)), "c başa");
        assert_eq!(super::move_raw_indexes(&raw, 0, 2, "spotify:track:a"), Some((2, 4)), "a sona");
        assert_eq!(super::move_raw_indexes(&raw, 0, 1, "spotify:track:a"), Some((2, 3)), "a ortaya");
        assert_eq!(super::move_raw_indexes(&raw, 1, 0, "spotify:track:yok"), None);
    }

    #[test]
    fn raw_index_skips_non_track_items() {
        let raw = ["spotify:episode:e", "spotify:local:x", "spotify:track:a", "spotify:track:b"];
        assert_eq!(super::raw_index(&raw, 1, "spotify:track:b"), Some(3), "süzülmüş 1. parça ham listede 3.");
        assert_eq!(super::raw_index(&raw, 0, "spotify:track:b"), Some(3), "konum uyuşmazsa parçanın yeri");
        assert_eq!(super::raw_index(&raw, 0, "spotify:track:z"), None);
    }

    #[test]
    fn spotify_image_uris_become_urls() {
        assert_eq!(super::image_url("spotify:mosaic:aa:bb:cc:dd").as_deref(), Some("https://mosaic.scdn.co/640/aabbccdd"));
        assert_eq!(super::image_url("spotify:image:ab67").as_deref(), Some("https://i.scdn.co/image/ab67"));
        assert_eq!(super::image_url("").as_deref(), None);
    }

    #[test]
    fn page_response_parses_items_and_token() {
        // items { uri "spotify:album:a", added_at 5 }, items { uri "x", is_removed 1 }, next "t"
        let mut item = Vec::new();
        super::proto_bytes(&mut item, 1, b"spotify:album:a");
        item.extend([0x10, 5]);
        let mut gone = Vec::new();
        super::proto_bytes(&mut gone, 1, b"x");
        gone.extend([0x18, 1]);
        let mut buf = Vec::new();
        super::proto_bytes(&mut buf, 1, &item);
        super::proto_bytes(&mut buf, 1, &gone);
        super::proto_bytes(&mut buf, 2, b"t");
        let (items, next) = super::parse_page(&buf);
        assert_eq!(items, vec![("spotify:album:a".to_string(), 5)], "silinmiş öğe atlanır");
        assert_eq!(next, "t");
    }

    #[test]
    fn pathfinder_track_and_image_parse() {
        let v = serde_json::json!({
            "uri": "spotify:track:x", "name": "With That", "duration": {"totalMilliseconds": 202533},
            "artists": {"items": [{"profile": {"name": "Young Thug"}, "uri": "spotify:artist:a"}, {"profile": {"name": "Duke"}, "uri": "spotify:artist:b"}]},
            "albumOfTrack": {"name": "Barter 6", "coverArt": {"sources": [{"url": "big", "width": 640}, {"url": "small", "width": 64}]}}
        });
        let t = super::pf_track(&v).unwrap();
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.album.as_str()), ("With That", "Young Thug, Duke", "Barter 6"));
        assert_eq!(t.artist_id, "spotify:artist:a");
        assert_eq!(t.artist_links(), vec![("Young Thug", "spotify:artist:a"), ("Duke", "spotify:artist:b")]);
        assert_eq!(t.artwork.as_deref(), Some("small"));
        assert_eq!(super::parse_hex("#DC148C"), Some([220, 20, 140]));
    }

    #[test]
    fn collection_write_encodes_like_and_unlike() {
        let like = super::collection_write("u", "collection", "spotify:track:x", 300, false);
        // 0a 01 'u' | 12 0a "collection" | 1a <len> { 0a 0f "spotify:track:x" 10 ac 02 }
        assert_eq!(&like[..3], &[0x0a, 0x01, b'u']);
        let item_start = like.iter().position(|&b| b == 0x1a).unwrap();
        let item = &like[item_start + 2..];
        assert_eq!(item[0], 0x0a);
        assert_eq!(&item[item.len() - 3..], &[0x10, 0xac, 0x02], "300 varint olarak ac 02");
        let unlike = super::collection_write("u", "collection", "spotify:track:x", 300, true);
        assert_eq!(&unlike[unlike.len() - 2..], &[0x18, 0x01], "is_removed = true");
    }
}
