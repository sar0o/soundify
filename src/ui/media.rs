//! İşletim sisteminin medya denetimleri: klavyedeki oynat/sonraki tuşları, macOS Denetim
//! Merkezi'ndeki "Şimdi Çalıyor" (kapak, başlık, süre, konum). Komutlar motora gider;
//! durum her karede yalnız değiştiyse işletim sistemine bildirilir.

use std::time::Duration;

use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};

use crate::engine::{Cmd, Handle};

pub(crate) struct MediaKeys {
    controls: MediaControls,
    /// Son bildirilen (parça kimliği, çalıyor mu, konum sn): değişmediyse tekrar yollanmaz.
    last_track: Option<String>,
    last_playing: Option<bool>,
    last_pos: u64,
}

impl MediaKeys {
    /// `hwnd`: Windows'ta pencere tutamacı (sistem medya denetimleri pencereye bağlanır);
    /// diğer sistemlerde None.
    pub fn new(engine: Handle, hwnd: Option<*mut std::ffi::c_void>) -> Option<Self> {
        let config = PlatformConfig { dbus_name: "soundify", display_name: "Soundify", hwnd };
        let mut controls = MediaControls::new(config).map_err(|e| log::warn!("medya denetimleri açılamadı: {e:?}")).ok()?;
        let h = engine.clone();
        controls
            .attach(move |ev| {
                let playing = h.state.lock().unwrap().playing;
                let cmd = match ev {
                    MediaControlEvent::Toggle => Some(Cmd::TogglePlay),
                    MediaControlEvent::Play if !playing => Some(Cmd::TogglePlay),
                    MediaControlEvent::Pause if playing => Some(Cmd::TogglePlay),
                    MediaControlEvent::Next => Some(Cmd::Next),
                    MediaControlEvent::Previous => Some(Cmd::Prev),
                    MediaControlEvent::SetPosition(MediaPosition(d)) => Some(Cmd::Seek(d.as_millis() as u64)),
                    MediaControlEvent::Seek(dir) | MediaControlEvent::SeekBy(dir, _) => {
                        let pos = h.state.lock().unwrap().position_ms();
                        Some(Cmd::Seek(match dir {
                            SeekDirection::Forward => pos + 10_000,
                            SeekDirection::Backward => pos.saturating_sub(10_000),
                        }))
                    }
                    _ => None,
                };
                if let Some(c) = cmd {
                    h.send(c);
                }
            })
            .map_err(|e| log::warn!("medya denetimleri bağlanamadı: {e:?}"))
            .ok()?;
        Some(Self { controls, last_track: None, last_playing: None, last_pos: 0 })
    }

    pub fn sync(&mut self, engine: &Handle) {
        let (track, playing, pos, art) = {
            let st = engine.state.lock().unwrap();
            (st.now_track().cloned(), st.playing, st.position_ms(), st.now_art.clone())
        };
        let Some(t) = track else { return };
        let cover = art.or_else(|| t.artwork.clone());
        // iPhone'da souvlaki kapak "adresini" dosya yolu olarak okur (ağ adresi verilince
        // çöküyordu): önce diske indirilir, inince dosya yolu verilir.
        #[cfg(target_os = "ios")]
        let cover = cover.and_then(|u| {
            super::images::prefetch([u.as_str()]);
            super::images::cached_file(&u).map(|p| p.to_string_lossy().into_owned())
        });
        let key = format!("{}:{}:{}", t.id, t.title, cover.as_deref().unwrap_or(""));
        if self.last_track.as_deref() != Some(key.as_str()) {
            let _ = self.controls.set_metadata(MediaMetadata {
                title: Some(&t.title),
                artist: Some(&t.artist),
                album: (!t.album.is_empty()).then_some(t.album.as_str()),
                cover_url: cover.as_deref(),
                duration: (t.duration_ms > 0).then(|| Duration::from_millis(t.duration_ms)),
            });
            self.last_track = Some(key);
            self.last_playing = None;
        }
        // Konum kendiliğinden ilerler; yalnız durum değişince ya da atlama olunca bildir.
        let secs = pos / 1000;
        let jumped = secs.abs_diff(self.last_pos) > 2 && !(playing && secs > self.last_pos && secs - self.last_pos <= 2);
        if self.last_playing != Some(playing) || jumped {
            let progress = Some(MediaPosition(Duration::from_millis(pos)));
            let _ = self.controls.set_playback(if playing { MediaPlayback::Playing { progress } } else { MediaPlayback::Paused { progress } });
            self.last_playing = Some(playing);
        }
        self.last_pos = secs;
    }
}
