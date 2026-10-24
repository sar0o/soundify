//! Spotify: librespot ile giriş, oynatma ve kütüphane.
//!
//! Web API'yi bilerek kullanmıyoruz: Spotify'ın masaüstü client_id'si (librespot'un
//! kullandığı) Web API'de ilk istekte bile 429 alıyor. Kütüphane, arama ve meta veri
//! librespot'un kendi kanalından (spclient) geliyor; resmi uygulamanın kullandığı yol.

use std::{fs, path::PathBuf, sync::Arc};

use anyhow::{Context as _, Result, anyhow};
use futures::{StreamExt, stream};
use librespot::{
    core::{SpotifyUri, authentication::Credentials, config::SessionConfig, session::Session},
    metadata::{Metadata, Playlist, image::ImageSize},
    oauth::OAuthClientBuilder,
    playback::{
        audio_backend,
        config::{AudioFormat, PlayerConfig},
        mixer::{Mixer, MixerConfig, softmixer::SoftMixer},
        player::{Player, PlayerEventChannel},
    },
    protocol::playlist4_external::SelectedListContent,
};
use protobuf::Message;

use crate::model::{PlaylistInfo, Source, Track};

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

pub struct Spotify {
    pub session: Session,
    pub player: Arc<Player>,
    mixer: Arc<SoftMixer>,
}

impl Spotify {
    pub async fn connect() -> Result<(Self, PlayerEventChannel)> {
        let config = SessionConfig::default();
        let token = access_token(&config.client_id).await?;
        let session = Session::new(config, None);
        session
            .connect(Credentials::with_access_token(&token), false)
            .await
            .context("Spotify oturumu açılamadı (Premium gerekli)")?;

        let mixer = Arc::new(SoftMixer::open(MixerConfig::default())?);
        let backend = audio_backend::find(None).ok_or_else(|| anyhow!("ses çıkışı bulunamadı"))?;
        let player = Player::new(PlayerConfig::default(), session.clone(), mixer.get_soft_volume(), move || {
            backend(None, AudioFormat::default())
        });
        let events = player.get_player_event_channel();
        Ok((Self { session, player, mixer }, events))
    }

    pub fn is_invalid(&self) -> bool {
        self.session.is_invalid()
    }

    /// 0.0–1.0 arası; librespot u16 bekliyor.
    pub fn set_volume(&self, v: f32) {
        self.mixer.set_volume((v.clamp(0.0, 1.0) * u16::MAX as f32) as u16);
    }

    pub fn load(&self, uri: &str, position_ms: u32) -> Result<()> {
        let uri = SpotifyUri::from_uri(uri)?;
        self.player.load(uri, true, position_ms);
        Ok(())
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
