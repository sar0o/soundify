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

use crate::{
    audio::{self, Bus},
    model::{PlaylistInfo, Source, Track},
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
        Ok((Self { session, lanes }, events))
    }

    pub fn is_invalid(&self) -> bool {
        self.session.is_invalid()
    }

    /// Beğenilen parçalar, en yeni en üstte. Sadece URI'ler; meta veri ayrı çekilir.
    pub async fn liked(&self) -> Result<Vec<String>> {
        let uri = format!("spotify:user:{}:collection", self.session.username());
        let ctx = self.session.spclient().get_context(&uri).await?;
        let mut out: Vec<String> = Vec::new();
        for page in &ctx.pages {
            out.extend(page.tracks.iter().map(|t| t.uri().to_string()));
            // Sayfalar bazen sadece adres olarak geliyor; büyük kütüphanelerde takip et.
            let mut next = page.next_page_url.clone();
            while let Some(url) = next.filter(|u| !u.is_empty()) {
                let bytes = self.session.spclient().get_next_page(&url).await?;
                let p: librespot::protocol::context_page::ContextPage =
                    protobuf_json_mapping::parse_from_str(std::str::from_utf8(&bytes)?)?;
                out.extend(p.tracks.iter().map(|t| t.uri().to_string()));
                next = p.next_page_url.clone();
            }
        }
        Ok(out.into_iter().filter(|u| u.starts_with("spotify:track:")).collect())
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
            .map(|(it, meta)| PlaylistInfo {
                source: Source::Spotify,
                id: it.uri().to_string(),
                name: meta.attributes.name().to_string(),
            })
            .collect())
    }

    pub async fn playlist_tracks(&self, uri: &str) -> Result<Vec<String>> {
        let pl = Playlist::get(&self.session, &SpotifyUri::from_uri(uri)?).await?;
        Ok(pl
            .contents
            .items
            .iter()
            .map(|i| i.id.to_uri().unwrap_or_default())
            .filter(|u| u.starts_with("spotify:track:"))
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
                    Some(Track {
                        source: Source::Spotify,
                        id: uri,
                        title: t.name,
                        artist,
                        duration_ms: t.duration.max(0) as u64,
                        artwork: cover,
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
