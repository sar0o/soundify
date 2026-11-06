//! Spotify Connect.
//!
//! Soundify hesaptaki Connect cihazlarından biri olur ("Soundify", bilgisayar): telefondaki
//! Spotify uygulaması onu cihaz listesinde görür, çalmayı ona aktarır ve yönetir; Soundify'da
//! çalan parça telefonda görünür. Ayrıca hesaptaki diğer cihazlar (telefon, hoparlör, TV)
//! izlenir: onlarda çalan Soundify'da görünür, buradan yönetilir ve çalma oraya aktarılır.
//!
//! Connect cihazı ayrı bir librespot oturumu ve oynatıcısıdır (librespot'un Spirc'i); sesi
//! uygulamanın ana mikserine bir şeritle akar, böylece seçili çıkış aygıtı, ekolayzer ve ses
//! seviyesi burada da geçerli. Hesaptaki cihazlar ve çalma durumu Spotify'ın "cluster"
//! iletilerinden (dealer) okunur; başka cihaza komutlar connect-state uç noktalarına gider.

use std::{
    future::Future,
    sync::{
        Arc,
        atomic::{AtomicU16, Ordering::Relaxed},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context as _, Result};
use futures::{Stream, StreamExt};
use librespot::{
    connect::{ConnectConfig, LoadContextOptions, LoadRequest, LoadRequestOptions, Options, PlayingTrack, Spirc},
    core::{
        Error, authentication::Credentials, config::DeviceType, config::SessionConfig, dealer::protocol::Message,
        dealer::protocol::TransferOptions, session::Session, spclient::TransferRequest,
    },
    playback::{
        config::PlayerConfig,
        mixer::{Mixer, MixerConfig, NoOpVolume},
        player::{Player, PlayerEventChannel},
    },
    protocol::{
        connect::{Cluster as ProtoCluster, ClusterUpdate, MemberType, PutStateReason, PutStateRequest},
        devices::DeviceType as ProtoDeviceType,
    },
};
use serde_json::json;

use crate::{
    audio,
    icons::Icon,
    model::{Source, Track},
    queue::Repeat,
    spotify::Lane,
};

/// Telefonda görünen ad.
pub const NAME: &str = "Soundify";

/// Hesaptaki bir Connect cihazı.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// 0..1
    pub volume: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    Computer,
    Phone,
    Tablet,
    Speaker,
    Tv,
    Car,
    Watch,
    #[default]
    Other,
}

impl Kind {
    fn from_proto(t: ProtoDeviceType) -> Self {
        use ProtoDeviceType::*;
        match t {
            COMPUTER | CHROMEBOOK => Kind::Computer,
            SMARTPHONE => Kind::Phone,
            TABLET => Kind::Tablet,
            SPEAKER | AVR | AUDIO_DONGLE | CAST_AUDIO | HOME_THING => Kind::Speaker,
            TV | STB | CAST_VIDEO | GAME_CONSOLE => Kind::Tv,
            AUTOMOBILE | CAR_THING => Kind::Car,
            SMARTWATCH => Kind::Watch,
            _ => Kind::Other,
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Kind::Computer => Icon::Monitor,
            Kind::Phone | Kind::Tablet | Kind::Watch => Icon::Phone,
            Kind::Tv => Icon::Television,
            Kind::Speaker | Kind::Car | Kind::Other => Icon::Speaker,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Computer => t!("connect.tur_bilgisayar"),
            Kind::Phone => t!("connect.tur_telefon"),
            Kind::Tablet => t!("connect.tur_tablet"),
            Kind::Speaker => t!("connect.tur_hoparlor"),
            Kind::Tv => t!("connect.tur_tv"),
            Kind::Car => t!("connect.tur_arac"),
            Kind::Watch => t!("connect.tur_saat"),
            Kind::Other => t!("connect.tur_cihaz"),
        }
    }
}

/// Hesabın Connect durumu (cluster iletisinden): cihazlar ve etkin cihazda çalan.
#[derive(Debug, Clone, Default)]
pub struct Cluster {
    /// Soundify'ın kendisi hariç, ada göre.
    pub devices: Vec<DeviceInfo>,
    /// Çalmanın sürdüğü cihaz (Soundify'ın kendisi olabilir).
    pub active: Option<String>,
    pub playing: bool,
    /// İletinin alındığı andaki konum.
    pub position_ms: u64,
    /// Etkin cihazda çalan parça (meta verisi eksik olabilir: başlık yoksa önbellekten doldurulur).
    pub track: Option<Track>,
    pub shuffle: bool,
    pub repeat: Repeat,
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// "spotify:image:ab67…" → kapak adresi.
fn image_url(s: &str) -> Option<String> {
    match s.strip_prefix("spotify:image:") {
        Some(id) => Some(format!("https://i.scdn.co/image/{id}")),
        None if s.starts_with("http") => Some(s.to_string()),
        None => None,
    }
}

/// Cluster iletisini sadeleştir (`own`: Soundify'ın cihaz kimliği, listeden çıkarılır).
pub fn parse(u: &ClusterUpdate, own: &str) -> Cluster {
    parse_cluster(&u.cluster, own)
}

fn parse_cluster(c: &ProtoCluster, own: &str) -> Cluster {
    let mut devices: Vec<DeviceInfo> = c
        .device
        .iter()
        .filter(|(id, d)| id.as_str() != own && !id.starts_with("hobs_") && !d.is_offline && !d.name.is_empty() && !d.capabilities.hidden)
        .map(|(id, d)| DeviceInfo {
            id: id.clone(),
            name: d.name.clone(),
            kind: Kind::from_proto(d.device_type.enum_value_or_default()),
            volume: d.volume as f32 / u16::MAX as f32,
        })
        .collect();
    devices.sort_by_key(|d| d.name.to_lowercase());
    let ps = &c.player_state;
    let active = Some(c.active_device_id.clone()).filter(|a| !a.is_empty());
    let playing = ps.is_playing && !ps.is_paused;
    let position_ms = if playing { ps.position_as_of_timestamp + (now_ms() - ps.timestamp).max(0) } else { ps.position_as_of_timestamp }.max(0) as u64;
    let track = ps.track.as_ref().filter(|t| t.uri.starts_with("spotify:track:")).map(|t| {
        let md = |k: &str| t.metadata.get(k).cloned().unwrap_or_default();
        let mut tr = Track::stub(Source::Spotify, t.uri.clone());
        tr.title = md("title");
        tr.artist = md("artist_name");
        tr.album = md("album_title");
        tr.artist_id = t.artist_uri.clone();
        tr.artwork = ["image_url", "image_small_url", "image_large_url"].iter().find_map(|k| t.metadata.get(*k).and_then(|v| image_url(v)));
        tr.duration_ms = ps.duration.max(0) as u64;
        tr
    });
    let o = &ps.options;
    let repeat = if o.repeating_track {
        Repeat::One
    } else if o.repeating_context {
        Repeat::All
    } else {
        Repeat::Off
    };
    Cluster { devices, active, playing, position_ms, track, shuffle: o.shuffling_context, repeat }
}

/// İki cluster durumu arasında görünen bir fark var mı (`at`: öncekinin alındığı an).
fn changed(prev: &Cluster, at: std::time::Instant, c: &Cluster) -> bool {
    let id = |c: &Cluster| c.track.as_ref().map(|t| t.id.clone());
    if prev.devices != c.devices || prev.active != c.active || prev.playing != c.playing || id(prev) != id(c) || prev.shuffle != c.shuffle || prev.repeat != c.repeat {
        return true;
    }
    // Konum: öncekinden beklenen yere göre 2 sn'den fazla sapma (sarma).
    let expected = prev.position_ms + if prev.playing { at.elapsed().as_millis() as u64 } else { 0 };
    expected.abs_diff(c.position_ms) > 2000
}

/// Telefondan değiştirilen ses seviyesini motora ileten librespot "mikseri" (sesi şerit kazancı
/// uygular; burada yalnız değer tutulur).
struct Volume {
    level: AtomicU16,
    on_change: Box<dyn Fn(u16) + Send + Sync>,
}

impl Mixer for Volume {
    fn open(_: MixerConfig) -> std::result::Result<Self, Error> {
        Err(Error::unimplemented("Soundify ses köprüsü doğrudan kurulur"))
    }

    fn volume(&self) -> u16 {
        self.level.load(Relaxed)
    }

    fn set_volume(&self, volume: u16) {
        if self.level.swap(volume, Relaxed) != volume {
            (self.on_change)(volume);
        }
    }
}

/// Soundify'ın Connect cihazı.
pub struct Device {
    pub spirc: Spirc,
    pub session: Session,
    /// Connect oynatıcısı ve ana miksere akan şeridi.
    pub lane: Lane,
    pub id: String,
    volume: Arc<Volume>,
}

/// Cihazı kaydettikten sonra motorun dinleyeceği akışlar.
pub struct Streams {
    pub player: PlayerEventChannel,
    pub cluster: std::pin::Pin<Box<dyn Stream<Item = Cluster> + Send>>,
}

/// Connect cihazını kur ve hesaba kaydet. Dönen gelecek Spirc'in olay döngüsüdür (çalışma
/// zamanında koşturulmalı). `creds`: ana oturumun saklanabilir kimliği (yenileme token'ı iki kez
/// harcanmaz, bir saat sonra eskimez; cihaz koptuğunda yeniden kurulabilir).
#[allow(clippy::too_many_arguments)]
pub async fn start(
    mixer: &rodio::mixer::Mixer,
    creds: Credentials,
    device_id: String,
    quality: u8,
    normalize: bool,
    volume: f32,
    on_volume: Box<dyn Fn(u16) + Send + Sync>,
) -> Result<(Device, Streams, impl Future<Output = ()> + Send + use<>)> {
    let config = SessionConfig { device_id: device_id.clone(), ..crate::spotify::session_config() };
    let session = Session::new(config, None);
    // Dinleyici oturum açılmadan kurulmalı (Spirc oturumu kendisi açar).
    let own = device_id.clone();
    // Çalarken Spotify konum için saniyede birkaç ileti yollar: yalnız görünen bir şey değişince
    // (cihazlar, etkin cihaz, parça, çalma, seçenekler ya da konumda sıçrama) iletilir.
    let last: std::sync::Mutex<Option<(Cluster, std::time::Instant)>> = std::sync::Mutex::new(None);
    let cluster = session
        .dealer()
        .listen_for("hm://connect-state/v1/cluster", Message::from_raw::<ClusterUpdate>)?
        .filter_map(move |r| {
            let c = match r {
                Ok(u) => Some(parse(&u, &own)),
                Err(e) => {
                    log::debug!("connect: cluster iletisi okunamadı: {e}");
                    None
                }
            };
            let c = c.filter(|c| {
                let mut last = last.lock().unwrap();
                let fresh = last.as_ref().is_none_or(|(p, at)| changed(p, *at, c));
                if fresh {
                    *last = Some((c.clone(), std::time::Instant::now()));
                }
                fresh
            });
            async move { c }
        });

    let (bus, sink_builder) = audio::lane(mixer);
    let bitrate = match quality {
        0 => librespot::playback::config::Bitrate::Bitrate96,
        1 => librespot::playback::config::Bitrate::Bitrate160,
        _ => librespot::playback::config::Bitrate::Bitrate320,
    };
    let player = Player::new(PlayerConfig { bitrate, normalisation: normalize, ..PlayerConfig::default() }, session.clone(), Box::new(NoOpVolume), sink_builder);
    let events = player.get_player_event_channel();
    let level = (volume.clamp(0.0, 1.0) * u16::MAX as f32) as u16;
    let vol = Arc::new(Volume { level: AtomicU16::new(level), on_change: on_volume });
    let config = ConnectConfig { name: NAME.into(), device_type: DeviceType::Computer, initial_volume: level, ..ConnectConfig::default() };
    let (spirc, task) = Spirc::new(config, session.clone(), creds, player.clone(), vol.clone())
        .await
        .context(t!("connect.cihaz_kaydedilemedi"))?;
    let device = Device { spirc, session, lane: Lane { player, bus }, id: device_id, volume: vol };
    Ok((device, Streams { player: events, cluster: Box::pin(cluster) }, task))
}

/// Komut kimliği (Spotify istekleri birbirinden ayırt etsin diye).
fn command_id() -> String {
    format!("{:032x}", rand::random::<u128>())
}

impl Device {
    /// Uygulamadaki ses değişince telefona bildir (döngü olmasın diye önce değer yazılır).
    pub fn sync_volume(&self, v: f32) {
        let level = (v.clamp(0.0, 1.0) * u16::MAX as f32) as u16;
        if self.volume.level.swap(level, Relaxed) != level {
            let _ = self.spirc.set_volume(level);
        }
    }

    /// Spotify parçalarını Connect cihazında çal (telefonda görünür). `start`: başlanacak sıra.
    pub fn load(&self, uris: Vec<String>, start: usize, position_ms: u32, play: bool, shuffle: bool, repeat: Repeat) -> Result<()> {
        let options = LoadRequestOptions {
            start_playing: play,
            seek_to: position_ms,
            playing_track: Some(PlayingTrack::Index(start as u32)),
            context_options: Some(LoadContextOptions::Options(Options {
                shuffle,
                repeat: repeat == Repeat::All,
                repeat_track: repeat == Repeat::One,
            })),
        };
        self.spirc.activate()?;
        self.spirc.load(LoadRequest::from_tracks(uris, options))?;
        Ok(())
    }

    /// Hesabın o anki Connect durumu. Cluster iletisi yalnız bir şey değişince geldiği için
    /// açılışta zaten açık olan cihazlar (telefon, hoparlör) bununla öğrenilir: Spotify'ın web
    /// oynatıcısı gibi gizli bir gözlemci ("hobs_") kaydedilir, yanıtı bütün cluster'dır.
    pub async fn snapshot(&self) -> Result<Cluster> {
        // Bağlantı kimliği Spirc'in olay döngüsü başlayınca gelir.
        let mut conn = self.session.connection_id();
        for _ in 0..50 {
            if !conn.is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            conn = self.session.connection_id();
        }
        anyhow::ensure!(!conn.is_empty(), t!("connect.baglanti_kurulmadi"));
        let observer = format!("hobs_{}", &self.id[..self.id.len().min(35)]);
        let mut req = PutStateRequest::new();
        req.member_type = MemberType::CONNECT_STATE.into();
        req.put_state_reason = PutStateReason::NEW_DEVICE.into();
        req.client_side_timestamp = now_ms() as u64;
        let info = req.device.mut_or_insert_default().device_info.mut_or_insert_default();
        info.device_id = observer.clone();
        info.device_type = ProtoDeviceType::OBSERVER.into();
        let caps = info.capabilities.mut_or_insert_default();
        caps.can_be_player = false;
        caps.hidden = true;
        caps.needs_full_player_state = true;
        let mut headers = http::HeaderMap::new();
        headers.insert("X-Spotify-Connection-Id", conn.parse()?);
        let bytes = self
            .session
            .spclient()
            .request_with_protobuf(&http::Method::PUT, &format!("/connect-state/v1/devices/{observer}"), Some(headers), &req)
            .await?;
        let cluster = <ProtoCluster as protobuf::Message>::parse_from_bytes(&bytes)?;
        Ok(parse_cluster(&cluster, &self.id))
    }

    /// Başka bir cihaza komut: "pause", "resume", "skip_next", "skip_prev", "seek_to" vb.
    pub async fn command(&self, to: &str, mut command: serde_json::Value) -> Result<()> {
        command["logging_params"] = json!({ "command_id": command_id() });
        let body = serde_json::to_vec(&json!({ "command": command }))?;
        let endpoint = format!("/connect-state/v1/player/command/from/{}/to/{to}", self.id);
        let mut headers = http::HeaderMap::new();
        headers.insert(http::header::CONTENT_TYPE, http::HeaderValue::from_static("application/json"));
        self.session.spclient().request(&http::Method::POST, &endpoint, Some(headers), Some(&body)).await?;
        Ok(())
    }

    /// Başka bir cihazın ses seviyesi (0..1).
    pub async fn set_remote_volume(&self, to: &str, v: f32) -> Result<()> {
        let body = serde_json::to_vec(&json!({ "volume": (v.clamp(0.0, 1.0) * u16::MAX as f32) as u16 }))?;
        let endpoint = format!("/connect-state/v1/connect/volume/from/{}/to/{to}", self.id);
        let mut headers = http::HeaderMap::new();
        headers.insert(http::header::CONTENT_TYPE, http::HeaderValue::from_static("application/json"));
        self.session.spclient().request(&http::Method::PUT, &endpoint, Some(headers), Some(&body)).await?;
        Ok(())
    }

    /// Çalmayı bir cihazdan ötekine aktar (kimlikler aynıysa etkin cihazdan buraya çekilir).
    pub async fn transfer(&self, from: &str, to: &str, play: bool) -> Result<()> {
        let req = TransferRequest {
            transfer_options: TransferOptions { restore_paused: Some(if play { "resume" } else { "restore" }.into()), ..Default::default() },
        };
        self.session.spclient().transfer(from, to, Some(&req)).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use librespot::protocol::{
        connect::DeviceInfo as ProtoDevice,
        player::{PlayerState, ProvidedTrack},
    };
    use protobuf::EnumOrUnknown;

    #[test]
    fn cluster_lists_other_devices_and_what_plays() {
        let mut u = ClusterUpdate::new();
        let mut c = ProtoCluster::new();
        c.active_device_id = "telefon".into();
        for (id, name, kind) in [("ben", "Soundify", ProtoDeviceType::COMPUTER), ("telefon", "Sarp'ın iPhone'u", ProtoDeviceType::SMARTPHONE), ("tv", "Salon", ProtoDeviceType::TV)] {
            let mut d = ProtoDevice::new();
            d.name = name.into();
            d.device_type = EnumOrUnknown::new(kind);
            d.volume = u16::MAX as u32 / 2;
            c.device.insert(id.into(), d);
        }
        let mut ps = PlayerState::new();
        ps.is_playing = true;
        ps.position_as_of_timestamp = 30_000;
        ps.timestamp = now_ms() - 1_000;
        ps.duration = 200_000;
        let mut t = ProvidedTrack::new();
        t.uri = "spotify:track:abc".into();
        t.metadata.insert("title".into(), "Parça".into());
        t.metadata.insert("image_url".into(), "spotify:image:ff".into());
        ps.track = Some(t).into();
        ps.options.mut_or_insert_default().repeating_context = true;
        c.player_state = Some(ps).into();
        u.cluster = Some(c).into();

        let p = parse(&u, "ben");
        assert_eq!(p.devices.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["Salon", "Sarp'ın iPhone'u"], "kendisi listede yok");
        assert_eq!(p.devices[1].kind, Kind::Phone);
        assert_eq!(p.active.as_deref(), Some("telefon"));
        assert!(p.playing);
        assert!((31_000..32_000).contains(&p.position_ms), "geçen süre eklenir: {}", p.position_ms);
        let t = p.track.clone().unwrap();
        assert_eq!((t.id.as_str(), t.title.as_str(), t.duration_ms), ("spotify:track:abc", "Parça", 200_000));
        assert_eq!(t.artwork.as_deref(), Some("https://i.scdn.co/image/ff"));
        assert_eq!(p.repeat, Repeat::All);

        // Yalnız konumu ilerleyen ileti yeni sayılmaz; parça ya da cihaz değişince sayılır.
        let at = std::time::Instant::now();
        let mut q = p.clone();
        q.position_ms += 300;
        assert!(!changed(&p, at, &q));
        q.position_ms += 60_000;
        assert!(changed(&p, at, &q), "sarma");
        let mut q = p.clone();
        q.playing = false;
        assert!(changed(&p, at, &q));
        let mut q = p.clone();
        q.devices.pop();
        assert!(changed(&p, at, &q));
    }
}
