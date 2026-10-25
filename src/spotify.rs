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
    model::{AlbumCard, AlbumPage, ArtistPage, ArtistRef, BrowseCategory, Friend, PlaylistInfo, Shelf, Source, Track},
    pathfinder,
};

const REDIRECT: &str = "http://127.0.0.1:5588/login";
const SCOPES: &[&str] = &["streaming", "user-library-read", "playlist-read-private", "user-read-private"];

fn token_path() -> PathBuf {
    crate::config_dir().join("spotify_refresh_token")
}

/// Kayıtlı refresh token varsa sessizce, yoksa tarayıcıda giriş açarak erişim token'ı alır.
async fn access_token(client_id: &str) -> Result<String> {
    let oauth = OAuthClientBuilder::new(client_id, REDIRECT, SCOPES.to_vec())
        .open_in_browser()
        .with_custom_message("Soundify'a bağlandın. Bu sekmeyi kapatabilirsin.")
        .build()?;

    let token = match fs::read_to_string(token_path()) {
        Ok(rt) => match oauth.refresh_token_async(rt.trim()).await {
            Ok(t) => t,
            // Token iptal edilmiş olabilir: bir kez etkileşimli girişe düş.
            Err(e) => {
                log::warn!("refresh başarısız ({e}), tarayıcıda giriş açılıyor");
                oauth.get_access_token_async().await?
            }
        },
        Err(_) => oauth.get_access_token_async().await?,
    };
    crate::write_private(&token_path(), token.refresh_token.as_bytes())?;
    Ok(token.access_token)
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
    pub async fn connect(mixer: &rodio::mixer::Mixer, decks: usize) -> Result<(Self, Vec<PlayerEventChannel>)> {
        let config = SessionConfig::default();
        let token = access_token(&config.client_id).await?;
        let session = Session::new(config, None);
        session
            .connect(Credentials::with_access_token(&token), false)
            .await
            .context("Spotify oturumu açılamadı (Premium gerekli)")?;

        let mut lanes = Vec::new();
        let mut events = Vec::new();
        for _ in 0..decks {
            let (bus, sink_builder) = audio::lane(mixer);
            // Ses seviyesini şerit kazancı yapıyor; librespot'un kendi yazılım mikseri gereksiz.
            let player = Player::new(PlayerConfig::default(), session.clone(), Box::new(NoOpVolume), sink_builder);
            events.push(player.get_player_event_channel());
            lanes.push(Lane { player, bus });
        }
        let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build()?;
        Ok((Self { session, lanes, http }, events))
    }

    pub fn is_invalid(&self) -> bool {
        self.session.is_invalid()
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
                }
            })
            .collect())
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

    async fn collection_set(&self, set: &str, uri: &str, add: bool) -> Result<()> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let body = collection_write(&self.session.username(), set, uri, now as u32, !add);
        let mut h = http::HeaderMap::new();
        h.insert("content-type", http::HeaderValue::from_static("application/vnd.collection-v2.spotify.proto"));
        self.session.spclient().request(&http::Method::POST, "/collection/v2/write", Some(h), Some(&body)).await?;
        Ok(())
    }

    async fn pf(&self, q: &pathfinder::Query, vars: Value) -> Result<Value> {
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
        let pl = v["mediaItems"][0]["uri"].as_str().ok_or_else(|| anyhow::anyhow!("radyo listesi yok"))?.to_string();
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

    /// Sanatçı sayfası: popüler parçalar (hesabın ülkesine göre), albümler, single/EP'ler,
    /// benzer sanatçılar ve biyografi. Alt istekler paralel gider.
    pub async fn artist_page(&self, uri: &str) -> Result<ArtistPage> {
        let a = librespot::metadata::Artist::get(&self.session, &SpotifyUri::from_uri(uri)?).await?;
        let top: Vec<String> = a.top_tracks.for_country(&self.session.country()).iter().take(10).filter_map(|u| u.to_uri().ok()).collect();
        let albums: Vec<SpotifyUri> = a.albums_current().take(24).cloned().collect();
        let singles: Vec<SpotifyUri> = a.singles_current().take(24).cloned().collect();
        let related: Vec<(String, String, Option<String>)> =
            a.related.iter().take(12).filter_map(|r| Some((r.id.to_uri().ok()?, r.name.clone(), img(&r.portraits, ImageSize::DEFAULT)))).collect();
        let need_img: Vec<String> = related.iter().filter(|r| r.2.is_none()).map(|r| r.0.clone()).collect();
        let (top, mut albums, mut singles, imgs, overview) = futures::join!(
            self.tracks_meta(top),
            self.album_cards(albums),
            self.album_cards(singles),
            stream::iter(need_img).map(|u| async move { (u.clone(), self.artist_image(&u).await) }).buffered(6).collect::<Vec<_>>(),
            self.pf(&pathfinder::ARTIST_OVERVIEW, json!({"uri": uri, "locale": "", "preReleaseV2": false}))
        );
        // Masaüstü uygulamasının sanatçı özeti: benzer sanatçılar, takipçi, aylık dinleyici,
        // kapak bandı, sanatçının playlist'leri. Gelmezse bu bölümler boş kalır.
        let ov = overview.map_err(|e| log::warn!("sanatçı özeti: {e:#}")).ok();
        let a_ov = ov.as_ref().map(|v| &v["data"]["artistUnion"]);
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
            url: uri.strip_prefix("spotify:artist:").map(|id| format!("https://open.spotify.com/artist/{id}")),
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
                })
            })
            .buffered(8)
            .filter_map(|c| async { c })
            .collect()
            .await
    }

    /// Albümün bütün parçaları (disk sırasıyla), künye bilgileriyle.
    pub async fn album_page(&self, uri: &str) -> Result<AlbumPage> {
        let a = librespot::metadata::Album::get(&self.session, &SpotifyUri::from_uri(uri)?).await?;
        let uris: Vec<String> = a.tracks().filter_map(|u| u.to_uri().ok()).collect();
        let tracks = self.tracks_meta(uris).await;
        const AYLAR: [&str; 12] = ["Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim", "Kasım", "Aralık"];
        let d = &a.date;
        Ok(AlbumPage {
            id: uri.to_string(),
            name: a.name.clone(),
            artist: a.artists.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(", "),
            artist_key: a.artists.first().and_then(|x| x.id.to_uri().ok()).unwrap_or_default(),
            kind: album_kind(a.album_type),
            year: Some(d.year()),
            date: format!("{} {} {}", d.day(), AYLAR[(u8::from(d.month()) as usize).clamp(1, 12) - 1], d.year()),
            label: a.label.clone(),
            image: img(&a.covers, ImageSize::LARGE),
            tracks,
        })
    }

    /// Parçanın albümü ("spotify:album:…"); kütüphaneden açılan albümleri servise bağlar.
    pub async fn album_of_track(&self, track_uri: &str) -> Result<String> {
        let t = librespot::metadata::Track::get(&self.session, &SpotifyUri::from_uri(track_uri)?).await?;
        Ok(t.album.id.to_uri()?)
    }

    /// Birden çok parçanın meta verisi, paralel. Başarısız olanlar atlanır.
    pub async fn tracks_meta(&self, uris: Vec<String>) -> Vec<Track> {
        stream::iter(uris)
            .map(|uri| {
                let s = self.session.clone();
                async move {
                    let id = SpotifyUri::from_uri(&uri).ok()?;
                    let t = librespot::metadata::Track::get(&s, &id).await.ok()?;
                    let covers = &t.album.covers;
                    let cover = covers
                        .iter()
                        .find(|c| c.size == ImageSize::SMALL)
                        .or_else(|| covers.first())
                        .and_then(|c| c.id.to_base16().ok())
                        .map(|hex| format!("https://i.scdn.co/image/{hex}"));
                    let artist = t.artists_with_role.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
                    let artist_id = t.artists_with_role.first().and_then(|a| a.id.to_uri().ok()).unwrap_or_default();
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
    })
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
    fn pathfinder_track_and_image_parse() {
        let v = serde_json::json!({
            "uri": "spotify:track:x", "name": "With That", "duration": {"totalMilliseconds": 202533},
            "artists": {"items": [{"profile": {"name": "Young Thug"}, "uri": "spotify:artist:a"}, {"profile": {"name": "Duke"}, "uri": "spotify:artist:b"}]},
            "albumOfTrack": {"name": "Barter 6", "coverArt": {"sources": [{"url": "big", "width": 640}, {"url": "small", "width": 64}]}}
        });
        let t = super::pf_track(&v).unwrap();
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.album.as_str()), ("With That", "Young Thug, Duke", "Barter 6"));
        assert_eq!(t.artist_id, "spotify:artist:a");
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
