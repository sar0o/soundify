//! Spotify Connect ile motor arasındaki köprü.
//!
//! İki uzak kip var (`State::connect.remote`):
//! - **Burada**: Soundify'ın Connect cihazı çalıyor. Telefondan aktarılan çalma ya da "telefonda
//!   göster" açıkken Soundify'da başlatılan Spotify bağlamı. Ses bu bilgisayarda; parça, konum
//!   ve denetimler Connect oynatıcısından gelir/ona gider, telefon da aynısını görür.
//! - **Uzakta**: başka bir cihaz (telefon, hoparlör) çalıyor. Durum hesabın cluster iletisinden
//!   yansıtılır, denetimler o cihaza komut olarak gider.
//!
//! Yerel desteler bu sürede susar; yerel çalma başlayınca uzak kipten çıkılır.

use futures::StreamExt;
use librespot::metadata::audio::UniqueFields;
use serde_json::json;

use super::*;
use crate::connect::{self, Cluster};


/// Connect oynatıcısına gönderilip yanıtı beklenen denetim.
#[derive(Debug, Clone, Copy)]
pub(super) enum SpircWait {
    /// Oynat/duraklat (gönderilirken çalıyor muydu).
    Toggle(bool),
    Next,
    Prev,
    Seek(u64),
    /// Parça Connect oynatıcısına yüklendi (başladığı an).
    Load(u64),
}

/// Connect cihazına verilen en uzun parça listesi (beğenilenler gibi büyük listelerde başlangıç
/// çevresinden bir pencere).
const LOAD_WINDOW: usize = 500;

/// Connect oynatıcısına bir seferde verilen ardışık Spotify parçası sayısı (telefonda
/// "sıradakiler" olarak görünür; ötesini motor sürdürür).
const RUN: usize = 50;

/// Connect, biten parçadan sonra kendi listesinde (`run`) sıradakini çalar. Motorun sıradakisi
/// tam o parça değilse (karıştırma açılıp kapandı, sıra değişti, liste bitti) sırayı motor
/// sürmeli: yalnız "listede var mı" bakılınca Connect eski sırayla sürüyor, aradakiler atlanıyordu.
fn connect_continues(run: &[String], cur: Option<&str>, next: Option<&str>) -> bool {
    let (Some(cur), Some(next)) = (cur, next) else { return false };
    run.iter().position(|u| u == cur).and_then(|p| run.get(p + 1)).is_some_and(|u| u == next)
}

impl Engine {
    /// Spotify bağlanınca Connect cihazını kaydet (ayarlardan kapatılabilir).
    pub(super) fn start_connect(&mut self) {
        if self.connect.is_some() || self.connect_starting || !self.connect_enabled() {
            return;
        }
        let Some(sp) = self.spotify.clone() else { return };
        // Kalıcı cihaz kimliği: her açılışta telefonda yeni bir "Soundify" birikmesin.
        let device_id = match self.db.get("connect_cihaz").ok().flatten().filter(|id| id.len() == 40) {
            Some(id) => id,
            None => {
                let id = format!("{:032x}{:08x}", rand::random::<u128>(), rand::random::<u32>());
                let _ = self.db.set("connect_cihaz", &id);
                id
            }
        };
        let (quality, normalize, volume) = {
            let st = self.st();
            (st.quality, st.normalize, st.volume)
        };
        self.connect_starting = true;
        self.connect_gen += 1;
        let generation = self.connect_gen;
        // Ana oturumun saklanabilir kimliği: erişim token'ı gibi bir saatte eskimez, kopunca
        // cihaz yeniden kurulabilir.
        let (mixer, tx, creds) = (self.mixer.clone(), self.tx.clone(), sp.stored_credentials());
        tokio::spawn(async move {
            let vtx = tx.clone();
            let on_volume = Box::new(move |v| drop(vtx.send(Ev::ConnectVolume(v))));
            match connect::start(&mixer, creds, device_id, quality, normalize, volume, on_volume).await {
                Ok((device, streams, task)) => {
                    // Spirc döngüsü biterse (oturum düştü) motor duysun: komutlar ölü hedefe gitmesin.
                    let ltx = tx.clone();
                    tokio::spawn(async move {
                        task.await;
                        let _ = ltx.send(Ev::ConnectLost(generation, "Connect döngüsü bitti".into()));
                    });
                    let (ptx, ctx) = (tx.clone(), tx.clone());
                    let mut player = streams.player;
                    tokio::spawn(async move {
                        while let Some(ev) = player.recv().await {
                            if ptx.send(Ev::ConnectPlayer(generation, ev)).is_err() {
                                break;
                            }
                        }
                    });
                    let mut cluster = streams.cluster;
                    tokio::spawn(async move {
                        while let Some(c) = cluster.next().await {
                            if ctx.send(Ev::Cluster(Some(generation), Box::new(c))).is_err() {
                                break;
                            }
                        }
                    });
                    let _ = tx.send(Ev::ConnectReady(Ok(Box::new(device))));
                }
                Err(e) => drop(tx.send(Ev::ConnectReady(Err(format!("{e:#}"))))),
            }
        });
    }

    fn connect_enabled(&self) -> bool {
        self.db.get("spotify_connect").ok().flatten().as_deref() != Some("0")
    }

    /// Soundify'da başlatılan Spotify bağlamları Connect üzerinden çalsın mı (telefonda görünür).
    fn publish_enabled(&self) -> bool {
        self.db.get("connect_yayin").ok().flatten().as_deref() != Some("0")
    }

    pub(super) fn connect_ready(&mut self, r: std::result::Result<Box<connect::Device>, String>) {
        self.connect_starting = false;
        match r {
            Ok(d) => {
                log::info!("Spotify Connect: \"{}\" cihazı kaydedildi", connect::NAME);
                self.connect_retry = None;
                {
                    let mut st = self.st();
                    st.connect.ready = true;
                    st.connect.own_id = d.id.clone();
                    st.connect.error = None;
                }
                let d: Arc<connect::Device> = Arc::from(d);
                self.connect = Some(d.clone());
                self.apply_all_gains();
                // Açılışta zaten açık olan cihazlar (cluster iletisi yalnız değişince gelir).
                let (tx, generation) = (self.tx.clone(), self.connect_gen);
                tokio::spawn(async move {
                    match d.snapshot().await {
                        Ok(c) => drop(tx.send(Ev::Cluster(Some(generation), Box::new(c)))),
                        Err(e) => log::warn!("Spotify Connect cihaz listesi alınamadı: {e:#}"),
                    }
                });
            }
            Err(e) => {
                log::warn!("Spotify Connect: {e}");
                {
                    let mut st = self.st();
                    st.connect.ready = false;
                    st.connect.error = Some(e);
                }
                self.schedule_connect_retry();
            }
        }
    }

    /// Bir sonraki Connect kurma denemesi: 2, 5, 15, 30 sn, sonra dakikada bir.
    fn schedule_connect_retry(&mut self) {
        let tries = self.connect_retry.map_or(0, |(_, n)| n) + 1;
        let wait = [2, 5, 15, 30, 60][(tries as usize - 1).min(4)];
        self.connect_retry = Some((Instant::now() + Duration::from_secs(wait), tries));
    }

    /// Beş saniyede bir: Connect cihazı ve ana Spotify oturumu canlı mı; değilse yeniden kur.
    pub(super) fn health_tick(&mut self) {
        if let Some(c) = &self.connect
            && c.session.is_invalid()
        {
            self.connect_lost("oturum düştü");
        }
        if self.connect.is_none()
            && !self.connect_starting
            && self.spotify.is_some()
            && self.connect_retry.is_some_and(|(at, _)| Instant::now() >= at)
        {
            self.start_connect();
        }
        let dead = self.spotify.as_ref().is_some_and(|sp| sp.is_invalid());
        if dead {
            self.reconnect_spotify();
        }
    }

    /// Ana Spotify oturumu düştü: desteler durur, oturum yeniden açılır ve çalan parça kaldığı
    /// yerden sürer (kullanıcının uygulamayı yeniden başlatması gerekmez).
    fn reconnect_spotify(&mut self) {
        log::warn!("Spotify oturumu düştü, yeniden bağlanılıyor");
        let (pos, playing_spotify) = {
            let st = self.st();
            let local = st.connect.remote.is_none();
            (st.position_ms(), local && st.playing && st.queue.current().is_some_and(|t| t.source == Source::Spotify))
        };
        for i in 0..DECKS {
            if self.decks[i].source() == Some(Source::Spotify) {
                self.stop_deck(i);
            }
        }
        self.spotify = None;
        self.connect(Source::Spotify);
        if playing_spotify {
            self.awaiting_service = Some(pos);
            let mut st = self.st();
            st.buffering = true;
            st.set_position(pos);
        } else {
            self.resume_ms.get_or_insert(pos);
        }
        self.st().notify_keyed(ToastKind::Info, "yeniden-baglan", t!("connect.yenileniyor"));
    }

    /// Connect cihazı koptu: uzak kipten çık, burada çalıyorsa yerelde kaldığı yerden sür ve
    /// cihazı biraz sonra yeniden kur. Denetimler bu sırada yerel destelere gider.
    pub(super) fn connect_lost(&mut self, why: &str) {
        // Aynı kopuşun ikinci haberi (oynatıcının "oturum kesildi" olayı gibi): ilki yerel çalmayı
        // çoktan sürdürdü; yeniden işlenince çalan parça "duraklatıldı" görünüyordu.
        if self.connect.is_none() {
            return;
        }
        // Eski cihazın geç gelen olayları bundan sonra yok sayılır.
        self.connect_gen += 1;
        log::warn!("Spotify Connect koptu ({why}); yeniden kurulacak");
        let (remote, pos, playing) = {
            let st = self.st();
            (st.connect.remote.clone(), st.position_ms(), st.playing)
        };
        if remote.as_ref().is_some_and(|r| r.here) {
            self.finish_remote_play();
        }
        if let Some(c) = self.connect.take() {
            c.lane.stop();
            let _ = c.spirc.shutdown();
        }
        self.pending_transfer = None;
        {
            let mut st = self.st();
            st.connect.ready = false;
            st.connect.remote = None;
            st.connect.devices.clear();
            st.connect.active = None;
            st.playing = false;
            st.buffering = false;
        }
        self.schedule_connect_retry();
        match remote {
            // Bu bilgisayarda çalıyordu: ses kesilmesin, yerel desteyle sürsün.
            Some(r) if r.here && playing => self.play_current(pos),
            Some(r) if r.here => self.resume_ms = Some(pos),
            _ => {}
        }
    }

    /// Uzak cihaza komut gitmedi: o cihaz hâlâ yansıtılıyorsa bırak (ölü cihaza denetim gitmesin).
    pub(super) fn remote_failed(&mut self, device: &str, e: String) {
        let mirrored = self.st().connect.remote.as_ref().is_some_and(|r| !r.here && r.device_id == device);
        if mirrored {
            self.leave_mirror();
        }
        self.st().error(e);
    }

    fn spirc_sent(&mut self, w: SpircWait) {
        // Yüklemede yalnız "çalmaya başladı" yanıt sayılır: önceki parçanın geç gelen olayları
        // (bitti, durdu, konum) bekçiyi susturup çalmayı "yükleniyor"da bırakıyordu.
        let seen = if matches!(w, SpircWait::Load(_)) { self.connect_started } else { self.connect_events };
        self.spirc_wait = Some((w, Instant::now(), seen));
    }

    /// Connect oynatıcısına gönderilen denetim 1,2 sn içinde hiçbir oynatıcı olayı doğurmadıysa
    /// (spirc yuttu) doğrudan yerel Connect oynatıcısına uygula; önceki/sonraki ise yerel kuyrukla.
    pub(super) fn spirc_watchdog(&mut self) {
        let Some((w, at, seen)) = self.spirc_wait else { return };
        let now = if matches!(w, SpircWait::Load(_)) { self.connect_started } else { self.connect_events };
        if now != seen {
            self.spirc_wait = None;
            return;
        }
        let wait = if matches!(w, SpircWait::Load(_)) { Duration::from_millis(5000) } else { Duration::from_millis(1200) };
        if at.elapsed() < wait {
            return;
        }
        self.spirc_wait = None;
        let here = self.st().connect.remote.as_ref().is_some_and(|r| r.here);
        let Some(c) = self.connect.clone().filter(|_| here) else { return };
        log::warn!("Connect denetimi yanıtsız kaldı ({w:?}); yerelde uygulanıyor");
        match w {
            SpircWait::Toggle(was_playing) => {
                if was_playing { c.lane.pause() } else { c.lane.resume() }
                let mut st = self.st();
                let pos = st.position_ms();
                st.playing = !was_playing;
                st.set_position(pos);
            }
            SpircWait::Seek(ms) => {
                c.lane.seek(ms as u32);
                self.st().set_position(ms);
            }
            // Bağlam Connect'te yüklenemedi: Connect yeniden kurulur, parça yerel destede çalar
            // (yalnız uzak kipten çıkmak yetmiyordu: sonraki parça yine aynı yanıtsız Connect'e
            // yükleniyor ve "yükleniyor"da kalıyordu).
            SpircWait::Next | SpircWait::Prev => {
                self.connect_lost("denetim yanıtsız");
                self.command(if matches!(w, SpircWait::Next) { Cmd::Next } else { Cmd::Prev });
            }
            SpircWait::Load(ms) => {
                let pos = if self.st().playing { self.st().position_ms() } else { ms };
                self.connect_lost("yükleme yanıtsız");
                if self.decks.iter().all(|d| d.track.is_none()) {
                    self.play_current(pos);
                }
            }
        }
    }

    /// Spirc komutunun sonucu: kanal kapandıysa cihaz ölmüştür; true dönerse komut yerelde işlenmeli.
    fn spirc_failed(&mut self, r: std::result::Result<(), librespot::core::Error>) -> bool {
        match r {
            Ok(()) => false,
            Err(e) => {
                self.connect_lost(&format!("komut gitmedi: {e}"));
                true
            }
        }
    }

    /// Connect cihazını kapat (ayar kapatıldı ya da uygulama kapanıyor): telefondaki listeden düşer.
    pub(super) fn stop_connect(&mut self) {
        if self.st().connect.remote.as_ref().is_some_and(|r| r.here) {
            self.finish_remote_play();
            self.st().connect.remote = None;
        }
        if let Some(c) = self.connect.take() {
            let _ = c.spirc.shutdown();
            c.lane.stop();
        }
        self.connect_retry = None;
        let mut st = self.st();
        st.connect = ConnectState::default();
    }

    /// Bu bilgisayarda çalan Connect parçasının ses kazancı (yerel destelerle aynı kurallar).
    pub(super) fn apply_connect_gain(&self) {
        if let Some(c) = &self.connect {
            // Başka cihaza aktarılmak üzere yüklenen çalma burada duyulmasın.
            let g = if self.st().muted || self.pending_transfer.is_some() { 0.0 } else { crate::audio::perceptual(self.volume) * self.sleep_gain };
            c.lane.bus.set_gain(g);
        }
    }

    /// Telefon Soundify'ın sesini değiştirdi.
    pub(super) fn connect_volume(&mut self, v: u16) {
        // Buradan az önce değiştirildi: gelen değer çoğunlukla kendi gönderdiğimizin gecikmiş yankısı.
        if self.local_volume_at.is_some_and(|t| t.elapsed() < Duration::from_millis(1500)) {
            return;
        }
        self.volume = v as f32 / u16::MAX as f32;
        {
            let mut st = self.st();
            st.volume = self.volume;
            if v > 0 {
                st.muted = false;
            }
        }
        self.apply_all_gains();
        self.settings_dirty = Some(Instant::now());
    }

    /// Yerel desteleri sustur: uzak kip başlıyor. Kaldığı yer saklanır (oynat'la oradan sürer).
    fn silence_local(&mut self) {
        if self.decks.iter().all(|d| d.track.is_none()) {
            return;
        }
        let pos = self.st().position_ms();
        for i in 0..DECKS {
            self.record_listened(i);
        }
        self.stop_all();
        self.resume_ms = Some(pos);
        self.buffering_since = None;
        self.save_queue();
    }

    /// Connect oynatıcısı (bu bilgisayar) çalmaya başladı: "burada" kipine geç.
    fn enter_here(&mut self, track: Option<Track>) {
        let (here, name) = {
            let st = self.st();
            (st.connect.remote.as_ref().is_some_and(|r| r.here), st.connect.own_id.clone())
        };
        if !here {
            log::info!("Connect: bu bilgisayarın Connect oynatıcısı çalmaya başladı");
            self.silence_local();
            let mut st = self.st();
            let volume = st.volume;
            st.connect.remote = Some(Remote { here: true, device_id: name, name: connect::NAME.into(), kind: connect::Kind::Computer, track: None, volume, shuffle: false, repeat: Repeat::Off, foreign: false });
            st.fading_out = None;
        }
        if let Some(t) = track {
            self.st().connect.remote.as_mut().unwrap().track = Some(t);
        }
        // Aktarma için susturulmuş şerit, aktarma bekleyen yoksa yeniden duyulsun.
        self.apply_connect_gain();
        self.wake_audio();
    }

    /// Connect oynatıcısının olayları. "Burada" kipine yalnız gerçek bir çalma başlangıcında
    /// (Playing) geçilir; yerel çalmaya dönerken susturulan oynatıcının geç gelen olayları
    /// yerel parçayı kesmesin.
    pub(super) fn connect_player_event(&mut self, ev: PlayerEvent) {
        self.connect_events += 1;
        let here = self.st().connect.remote.as_ref().is_some_and(|r| r.here);
        match ev {
            PlayerEvent::TrackChanged { audio_item } => {
                let mut t = track_from_item(&audio_item);
                // Önbellekte daha zengin kayıt (sanatçı kimlikleri, albüm) varsa o.
                if let Some(m) = self.meta.get(&t.id) {
                    t = m.clone();
                }
                self.connect_track = Some(t.clone());
                if here {
                    self.here_track(t);
                }
            }
            PlayerEvent::Loading { position_ms, .. } if here => {
                let mut st = self.st();
                st.buffering = true;
                st.set_position(position_ms as u64);
            }
            PlayerEvent::Playing { position_ms, .. } => {
                self.connect_started += 1;
                if let Some(t) = self.buffering_since.take() {
                    log::info!("Connect: ses {} ms sonra başladı", t.elapsed().as_millis());
                }
                if !here {
                    // Az önce yerele dönüldüyse bu, susturulan oynatıcının geç olayı.
                    if self.left_here_at.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) {
                        if let Some(c) = &self.connect {
                            let _ = c.spirc.pause();
                        }
                        return;
                    }
                    // Telefondan buraya aktarıldı ya da burada başlatıldı.
                    self.enter_here(None);
                    if let Some(t) = self.connect_track.clone() {
                        self.here_track(t);
                    }
                }
                {
                    let mut st = self.st();
                    st.playing = true;
                    st.buffering = false;
                    st.set_position(position_ms as u64);
                }
                if let Some(p) = &mut self.remote_play {
                    p.2.get_or_insert_with(Instant::now);
                }
                self.after_connect_load();
            }
            PlayerEvent::Paused { position_ms, .. } if here => {
                {
                    let mut st = self.st();
                    st.playing = false;
                    st.buffering = false;
                    st.set_position(position_ms as u64);
                }
                self.pause_remote_play();
                self.after_connect_load();
            }
            PlayerEvent::Seeked { position_ms, .. } | PlayerEvent::PositionCorrection { position_ms, .. } | PlayerEvent::PositionChanged { position_ms, .. } if here => {
                self.st().set_position(position_ms as u64);
            }
            PlayerEvent::Stopped { .. } if here => {
                let mut st = self.st();
                st.playing = false;
                st.buffering = false;
                drop(st);
                self.pause_remote_play();
                // Telefon çalmayı aldıysa o cluster iletisi burada çalarken gelip yok sayılmıştı
                // (ve aynısı bir daha gelmez): şimdi yeniden değerlendir.
                if let Some(c) = self.last_cluster.clone() {
                    self.cluster(c);
                }
            }
            PlayerEvent::SessionDisconnected { .. } => self.connect_lost("oturum bağlantısı kesildi"),
            PlayerEvent::Unavailable { .. } if here => self.st().error(t!("connect.calinamiyor")),
            // Parça bitti: Connect kendi listesinde sürer; ama sırada elle eklenen ya da Spotify
            // dışı parça varsa (ya da liste bittiyse) sırayı motor sürdürür.
            PlayerEvent::EndOfTrack { .. } if here && !self.st().connect.remote.as_ref().is_some_and(|r| r.foreign) => {
                let takeover = {
                    let st = self.st();
                    let cur = st.queue.current().map(|t| t.id.as_str());
                    let next = st.queue.peek_next().filter(|t| t.source == Source::Spotify).map(|t| t.id.as_str());
                    st.queue.manual_len() > 0 || !connect_continues(&self.connect_run, cur, next)
                };
                if takeover {
                    self.next(true);
                }
            }
            _ => {}
        }
    }

    /// Connect'te çalan parça değişti: göster, kuyruğu hizala, dinleme kaydını başlat.
    fn here_track(&mut self, t: Track) {
        if let Some(r) = self.st().connect.remote.as_mut() {
            r.track = Some(t.clone());
        }
        // Kuyruğu çalana hizala (telefondan ileri/geri atlanmış olabilir); bulunamazsa bağlamı
        // telefon başlatmıştır.
        let aligned = self.st().queue.follow((Source::Spotify, &t.id));
        if let Some(r) = self.st().connect.remote.as_mut() {
            r.foreign = !aligned;
        }
        if aligned {
            self.queue_dirty = Some(Instant::now());
        }
        self.finish_remote_play();
        if !self.st().private_session {
            let ctx = self.st().context.as_ref().filter(|_| aligned).and_then(|c| serde_json::to_string(c).ok()).unwrap_or_default();
            if let Ok(id) = self.db.play_started(&t, &ctx) {
                self.remote_play = Some((id, Duration::ZERO, None));
            }
        }
        self.st().now_art = None;
        self.fetch_now_art(&t);
        if !self.meta.contains_key(&t.id) {
            self.fetch_meta(vec![t.id.clone()]);
        }
    }

    /// Yerel çalma başka cihaza aktarılmak üzere Connect'e yüklendiyse şimdi aktar.
    fn after_connect_load(&mut self) {
        let Some(to) = self.pending_transfer.take() else { return };
        let Some(c) = self.connect.clone() else { return };
        let (tx, own) = (self.tx.clone(), c.id.clone());
        tokio::spawn(async move {
            if let Err(e) = c.transfer(&own, &to, true).await {
                let _ = tx.send(Ev::ConnectFailed(t!("connect.aktarilamadi", e = format!("{e:#}"))));
            }
        });
    }

    fn pause_remote_play(&mut self) {
        if let Some((_, listened, resumed)) = &mut self.remote_play
            && let Some(t) = resumed.take()
        {
            *listened += t.elapsed();
        }
    }

    /// Telefondan yönetilen parçanın dinleme süresini kaydet.
    pub(super) fn finish_remote_play(&mut self) {
        self.pause_remote_play();
        if let Some((id, listened, _)) = self.remote_play.take()
            && let Err(e) = self.db.play_finished(id, listened.as_millis() as u64)
        {
            log::warn!("Connect çalma kaydı: {e:#}");
        }
    }

    /// Hesabın Connect durumu değişti.
    pub(super) fn cluster(&mut self, c: Cluster) {
        self.last_cluster = Some(c.clone());
        let own = self.st().connect.own_id.clone();
        let (remote, local_playing) = {
            let st = self.st();
            // Burada parça başlıyor ya da yükleniyorsa (sonraki/önceki, atlama) da "çalıyor"
            // sayılır: o arada gelen bayat "başka cihazda çalıyor" iletisi denetimleri oraya
            // kaçırıyordu (tuşlar hiçbir şey yapmıyor gibiydi).
            (st.connect.remote.clone(), st.playing || st.buffering || self.awaiting_service.is_some())
        };
        {
            let mut st = self.st();
            log::debug!("Connect cluster: etkin {:?}, {} cihaz, çalıyor {}, parça {:?}", c.active, c.devices.len(), c.playing, c.track.as_ref().map(|t| &t.id));
            if st.connect.devices != c.devices {
                let names: Vec<String> = c.devices.iter().map(|d| format!("{} ({})", d.name, d.kind.label())).collect();
                log::info!("Spotify Connect cihazları: {}", if names.is_empty() { "yok".into() } else { names.join(", ") });
            }
            st.connect.devices = c.devices.clone();
            st.connect.active = c.active.clone();
        }
        let other = c.active.clone().filter(|a| *a != own && !a.is_empty());
        let device = |id: &str| c.devices.iter().find(|d| d.id == id).cloned();
        match (&remote, &other) {
            // Burada çalarken başka cihaz etkin görünüyor: Connect oynatıcısı hâlâ çalıyorsa bu,
            // buraya geçmeden önceki (gecikmiş) ileti; durduysa telefon çalmayı oraya aldı.
            (Some(r), Some(id)) if r.here => {
                if !local_playing {
                    self.mirror(id, device(id), &c);
                }
            }
            // Yansıtılan cihaz (ya da etkin cihaz değişti).
            (Some(_), Some(id)) => self.mirror(id, device(id), &c),
            // Burada bir şey çalmıyorken başka cihazda çalmaya başlandı: oynatıcıda göster.
            // Listede olmayan (kapalı ya da gizli) cihazın "çalıyor" hayaleti yansıtılmaz.
            (None, Some(id)) if !local_playing && c.playing && c.track.is_some() && device(id).is_some() => self.mirror(id, device(id), &c),
            // Uzaktaki çalma bitti ya da buraya geldi (oynatıcı olayları "burada"yı kurar).
            (Some(r), None) if !r.here => self.leave_mirror(),
            _ => {}
        }
    }

    /// Başka cihazdaki çalmayı yansıt.
    fn mirror(&mut self, id: &str, info: Option<connect::DeviceInfo>, c: &Cluster) {
        if self.remote_cmd_at.is_some_and(|t| t.elapsed() < Duration::from_millis(900)) && self.st().connect.remote.as_ref().is_some_and(|r| r.device_id == id) {
            // Az önce komut gönderildi: iyimser durum eski iletiyle geri sarılmasın; parça yine de güncellenir.
            if let Some(t) = &c.track {
                self.set_remote_track(t.clone());
            }
            return;
        }
        let was_here = self.st().connect.remote.as_ref().is_some_and(|r| r.here);
        if was_here {
            self.finish_remote_play();
        }
        let info = info.unwrap_or(connect::DeviceInfo { id: id.to_string(), name: t!("connect.baska_cihaz").into(), kind: connect::Kind::Other, volume: 0.5 });
        // Yerel kuyruğun konumu: uzak kipten çıkınca oradan.
        let local_pos = {
            let st = self.st();
            st.connect.remote.is_none().then(|| st.position_ms())
        };
        if local_pos.is_some() {
            log::info!("Connect: çalma başka cihazda ({}), yerel desteler susuyor", info.name);
        }
        if let Some(p) = local_pos {
            // Yerel desteler susar (denetimler artık o cihaza gidiyor; burada ses sürerse duraklat
            // ve sonraki tuşları etkisiz görünüyordu). Kaldığı yer saklanır.
            self.silence_local();
            self.resume_ms.get_or_insert(p);
        }
        {
            let mut st = self.st();
            let track = st.connect.remote.as_ref().filter(|r| r.device_id == id).and_then(|r| r.track.clone());
            st.connect.remote = Some(Remote { here: false, device_id: id.to_string(), name: info.name, kind: info.kind, track, volume: info.volume, shuffle: c.shuffle, repeat: c.repeat, foreign: false });
            st.playing = c.playing;
            st.buffering = false;
            st.set_position(c.position_ms);
        }
        if let Some(t) = &c.track {
            self.set_remote_track(t.clone());
        }
    }

    /// Uzaktaki parçayı göster; başlık gelmediyse önbellekten ya da meta verisi isteyerek.
    fn set_remote_track(&mut self, mut t: Track) {
        let changed = self.st().connect.remote.as_ref().and_then(|r| r.track.as_ref()).is_none_or(|o| o.id != t.id);
        match self.meta.get(&t.id) {
            Some(m) => t = Track { duration_ms: if t.duration_ms > 0 { t.duration_ms } else { m.duration_ms }, ..m.clone() },
            None => self.fetch_meta(vec![t.id.clone()]),
        }
        if let Some(r) = self.st().connect.remote.as_mut() {
            r.track = Some(t.clone());
        }
        if changed {
            self.st().now_art = None;
            self.fetch_now_art(&t);
        }
    }

    /// Meta verisi geldi: uzaktaki parçanın boş başlığını doldur.
    pub(super) fn refresh_remote_track(&mut self) {
        let id = self.st().connect.remote.as_ref().and_then(|r| r.track.as_ref()).filter(|t| t.title.is_empty() || t.artist_id.is_empty()).map(|t| t.id.clone());
        if let Some(id) = id
            && let Some(m) = self.meta.get(&id).cloned()
            && let Some(r) = self.st().connect.remote.as_mut()
            && let Some(t) = r.track.as_mut()
        {
            *t = Track { duration_ms: if t.duration_ms > 0 { t.duration_ms } else { m.duration_ms }, ..m };
        }
    }

    /// Uzaktaki çalmayı yansıtmayı bırak; yerel kuyruk kaldığı yerde bekler.
    fn leave_mirror(&mut self) {
        log::info!("Connect: başka cihazdaki çalma bitti, yerel kuyruğa dönüldü");
        let mut st = self.st();
        st.connect.remote = None;
        st.playing = false;
        st.buffering = false;
        let pos = self.resume_ms.unwrap_or(0);
        st.set_position(pos);
        st.now_art = None;
        if let Some(t) = st.queue.current().cloned() {
            drop(st);
            self.fetch_now_art(&t);
        }
    }

    /// Yerel çalma başlıyor: uzak kipten çık. Burada çalıyorsa Connect cihazı susar, uzakta
    /// çalıyorsa o cihaz duraklatılır (aynı hesap iki yerde çalmasın).
    pub(super) fn leave_remote(&mut self) {
        let Some(r) = self.st().connect.remote.clone() else { return };
        if r.here {
            self.finish_remote_play();
            self.left_here_at = Some(Instant::now());
            if let Some(c) = &self.connect {
                let _ = c.spirc.pause();
                c.lane.bus.flush();
            }
        } else {
            self.remote_command(&r.device_id, json!({ "endpoint": "pause" }));
        }
        let mut st = self.st();
        st.connect.remote = None;
        st.playing = false;
    }

    fn remote_command(&mut self, to: &str, cmd: serde_json::Value) {
        let Some(c) = self.connect.clone() else { return };
        self.remote_cmd_at = Some(Instant::now());
        let (tx, to) = (self.tx.clone(), to.to_string());
        tokio::spawn(async move {
            if let Err(e) = c.command(&to, cmd).await {
                let _ = tx.send(Ev::RemoteFailed(to, t!("connect.yanit_vermedi", e = format!("{e:#}"))));
            }
        });
    }

    /// Uzak kipteyken oynatıcı denetimleri o cihaza gider. Komut işlendiyse true.
    pub(super) fn remote_control(&mut self, cmd: &Cmd) -> bool {
        let Some(r) = self.st().connect.remote.clone() else { return false };
        let Some(c) = self.connect.clone() else { return false };
        let playing = self.st().playing;
        match cmd {
            Cmd::TogglePlay => {
                if r.here {
                    // Spirc'in kendi durumuna göre: bayat "çalıyor" işaretiyle ters iş yapılmasın.
                    if self.spirc_failed(c.spirc.play_pause()) {
                        return false;
                    }
                    self.spirc_sent(SpircWait::Toggle(playing));
                } else {
                    self.remote_command(&r.device_id, json!({ "endpoint": if playing { "pause" } else { "resume" } }));
                    let mut st = self.st();
                    let pos = st.position_ms();
                    st.playing = !playing;
                    st.set_position(pos);
                }
            }
            // Burada, kuyruğun bağlamı çalarken sonraki/önceki motorda (elle eklenenler, Spotify
            // dışı parçalar ve 3 sn kuralı aynı kalsın); telefonun bağlamında Connect'e.
            Cmd::Next if r.here && !r.foreign && self.st().queue.peek_next().is_some() => return false,
            Cmd::Next => {
                if r.here {
                    if self.spirc_failed(c.spirc.next()) {
                        return false;
                    }
                    self.spirc_sent(SpircWait::Next);
                } else {
                    self.remote_command(&r.device_id, json!({ "endpoint": "skip_next" }));
                }
            }
            Cmd::Prev if r.here && !r.foreign => {
                // Başta değilse ya da öncesinde parça yoksa başa sar (desteler boş: motor sarmaz).
                if self.st().position_ms() > 3000 || !self.st().queue.has_prev() {
                    if self.spirc_failed(c.spirc.set_position_ms(0)) {
                        return false;
                    }
                    self.st().set_position(0);
                } else {
                    return false;
                }
            }
            Cmd::Prev => {
                if r.here {
                    if self.spirc_failed(c.spirc.prev()) {
                        return false;
                    }
                    self.spirc_sent(SpircWait::Prev);
                } else {
                    self.remote_command(&r.device_id, json!({ "endpoint": "skip_prev" }));
                }
            }
            // Karıştırma yerel kuyrukta; Connect'in eski sırası parça sonunda bırakılır.
            Cmd::ToggleShuffle if r.here && !r.foreign => {
                self.connect_run.clear();
                return false;
            }
            Cmd::CycleRepeat if r.here && !r.foreign => {
                let one = {
                    let mut st = self.st();
                    st.queue.cycle_repeat();
                    st.queue.repeat == Repeat::One
                };
                let _ = c.spirc.repeat_track(one);
                self.settings_dirty = Some(Instant::now());
            }
            Cmd::Seek(ms) => {
                if r.here {
                    if self.spirc_failed(c.spirc.set_position_ms(*ms as u32)) {
                        return false;
                    }
                    self.spirc_sent(SpircWait::Seek(*ms));
                } else {
                    self.remote_command(&r.device_id, json!({ "endpoint": "seek_to", "value": ms }));
                }
                self.st().set_position(*ms);
            }
            Cmd::ToggleShuffle => {
                let on = !r.shuffle;
                if r.here {
                    let _ = c.spirc.shuffle(on);
                } else {
                    self.remote_command(&r.device_id, json!({ "endpoint": "set_shuffling_context", "value": on }));
                }
                if let Some(r) = self.st().connect.remote.as_mut() {
                    r.shuffle = on;
                }
            }
            Cmd::CycleRepeat => {
                let next = match r.repeat {
                    Repeat::Off => Repeat::All,
                    Repeat::All => Repeat::One,
                    Repeat::One => Repeat::Off,
                };
                if r.here {
                    let _ = c.spirc.repeat(next != Repeat::Off);
                    let _ = c.spirc.repeat_track(next == Repeat::One);
                } else {
                    self.remote_command(&r.device_id, json!({ "endpoint": "set_repeating_context", "value": next != Repeat::Off }));
                    self.remote_command(&r.device_id, json!({ "endpoint": "set_repeating_track", "value": next == Repeat::One }));
                }
                if let Some(r) = self.st().connect.remote.as_mut() {
                    r.repeat = next;
                }
            }
            // Başka cihazda sessize alma: o cihazın sesi sıfırlanır (aç: çubuktan ya da M ile yarıya).
            Cmd::SetMute(true) if !r.here => return self.remote_control(&Cmd::SetVolume(0.0)),
            Cmd::SetMute(false) if !r.here => return self.remote_control(&Cmd::SetVolume(0.5)),
            Cmd::SetVolume(v) if !r.here => {
                // Sürüklerken gelen küme iletisi (eski ses) iyimser değeri geri sarmasın.
                self.remote_cmd_at = Some(Instant::now());
                let (v, id) = (v.clamp(0.0, 1.0), r.device_id.clone());
                if let Some(r) = self.st().connect.remote.as_mut() {
                    r.volume = v;
                }
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    if let Err(e) = c.set_remote_volume(&id, v).await {
                        let _ = tx.send(Ev::ConnectFailed(t!("connect.ses_degismedi", e = format!("{e:#}"))));
                    }
                });
            }
            _ => return false,
        }
        true
    }

    /// Kuyruğun çalan Spotify parçasını (ve ardından gelen Spotify parçalarını) Connect
    /// oynatıcısında başlat: telefondaki Spotify çalanı görür, sonraki/önceki ve sesi yönetir.
    /// "Telefonda göster" kapalıysa (ve zaten burada çalmıyorsa) ya da parça Spotify değilse false.
    pub(super) fn play_here(&mut self, start_ms: u64) -> bool {
        let Some(c) = self.connect.clone() else { return false };
        let (here, elsewhere) = {
            let st = self.st();
            let r = st.connect.remote.as_ref();
            (r.is_some_and(|r| r.here), r.filter(|r| !r.here).map(|r| r.device_id.clone()))
        };
        if !(here || self.publish_enabled()) {
            return false;
        }
        // Çalan + ardından gelen Spotify parçaları (elle eklenen ya da Spotify dışı parçaya dek):
        // bu aralıkta Connect kendi sürer, telefon da sıradakileri görür.
        let (cur, run, one) = {
            let st = self.st();
            // Podcast bölümleri yerel destede çalar (Connect yalnız parça dizisi alır).
            let Some(cur) = st.queue.current().filter(|t| t.source == Source::Spotify && t.id.starts_with("spotify:track:")).cloned() else { return false };
            let run: Vec<String> = if st.queue.manual_len() > 0 || st.queue.repeat == Repeat::One {
                Vec::new()
            } else {
                st.queue.upcoming(RUN).map(|(_, t)| t).take_while(|t| t.source == Source::Spotify && t.id.starts_with("spotify:track:")).map(|t| t.id.clone()).collect()
            };
            (cur, run, st.queue.repeat == Repeat::One)
        };
        // Connect oynatıcısının az önce bitirdiği parça yeniden isteniyor (aynı parça art arda
        // kuyrukta): spirc aynı parçanın yeniden yüklenmesini yutabiliyor, çalma "yükleniyor"da
        // kalıyordu. Bu parça yerel destede çalar.
        if start_ms == 0 && self.connect_track.as_ref().is_some_and(|t| t.id == cur.id) {
            log::info!("Connect: aynı parça art arda, yerel destede çalınıyor");
            return false;
        }
        let mut uris = vec![cur.id.clone()];
        uris.extend(run);
        if let Err(e) = c.load(uris.clone(), 0, start_ms as u32, true, false, if one { Repeat::One } else { Repeat::Off }) {
            log::warn!("Connect'e yüklenemedi, yerelde çalınıyor: {e:#}");
            return false;
        }
        // Başka cihaz çalıyorsa sustur (hesap iki yerde çalmasın).
        if let Some(id) = elsewhere {
            self.remote_command(&id, json!({ "endpoint": "pause" }));
            self.st().connect.remote = None;
        }
        log::info!("çal (Connect): \"{}\" — {} ({start_ms} ms'den)", cur.title, cur.artist);
        self.buffering_since = Some(Instant::now());
        self.connect_run = uris;
        self.left_here_at = None;
        self.silence_local();
        self.resume_ms = None;
        self.enter_here(Some(cur));
        {
            let mut st = self.st();
            st.buffering = true;
            st.set_position(start_ms);
            if let Some(r) = st.connect.remote.as_mut() {
                r.foreign = false;
            }
        }
        self.apply_connect_gain();
        // Connect yüklemeyi yutarsa (bağlantı yeniden kuruluyor) yerelde çalınır.
        self.spirc_sent(SpircWait::Load(start_ms));
        true
    }

    /// Sıra bitti: burada çalıyorsa Connect oynatıcısı da dursun (kendi otomatik oynatmasına geçmesin).
    pub(super) fn pause_here(&mut self) {
        if self.st().connect.remote.as_ref().is_some_and(|r| r.here)
            && let Some(c) = &self.connect
        {
            let _ = c.spirc.pause();
        }
    }

    /// Çalmayı bir cihaza aktar (telefon, hoparlör). Yerelde çalan Spotify parçası önce Connect
    /// cihazına alınır, oradan Spotify'ın kendi aktarmasıyla taşınır.
    pub(super) fn transfer_to(&mut self, to: String) {
        let Some(c) = self.connect.clone() else {
            return self.st().error(t!("connect.hazir_degil"));
        };
        let name = self.st().connect.devices.iter().find(|d| d.id == to).map_or_else(|| t!("connect.cihaz").to_string(), |d| d.name.clone());
        let remote = self.st().connect.remote.clone();
        let from = match &remote {
            Some(r) if r.device_id == to => return,
            Some(r) => Some(if r.here { c.id.clone() } else { r.device_id.clone() }),
            None => None,
        };
        let playing = self.st().playing;
        if let Some(from) = from {
            let tx = self.tx.clone();
            tokio::spawn(async move {
                if let Err(e) = c.transfer(&from, &to, playing).await {
                    let _ = tx.send(Ev::ConnectFailed(t!("connect.aktarilamadi", e = format!("{e:#}"))));
                }
            });
            self.st().notify_keyed(ToastKind::Info, "aktarim", t!("connect.aktariliyor", ad = name));
            return;
        }
        // Yerel çalma: Spotify parçasıysa Connect'e yükle, yüklenince aktar.
        let (cur, upcoming, pos) = {
            let st = self.st();
            let upcoming: Vec<Track> = st.queue.upcoming(LOAD_WINDOW).map(|(_, t)| t).filter(|t| t.source == Source::Spotify).cloned().collect();
            (st.queue.current().cloned(), upcoming, st.position_ms())
        };
        let Some(cur) = cur else {
            return self.st().notify(ToastKind::Info, t!("connect.aktarilacak_yok"));
        };
        if cur.source != Source::Spotify {
            return self.st().notify(ToastKind::Info, t!("connect.sc_yalniz_burada"));
        }
        let mut uris = vec![cur.id.clone()];
        uris.extend(upcoming.into_iter().map(|t| t.id));
        let repeat = self.st().queue.repeat;
        self.silence_local();
        // Sessizce çalmaya başlatılır: oynatıcı "Playing" deyince (burada kipine geçilmiş olur)
        // Spotify'ın kendi aktarmasıyla hedef cihaza taşınır. Duraklatılmış yükleme bu olayı
        // hiç üretmediği için aktarma eskiden hiç gerçekleşmiyordu.
        self.pending_transfer = Some(to);
        c.lane.bus.set_gain(0.0);
        // Sıra zaten motorun (karıştırılmışsa karışık) sırası: Spotify bir daha karıştırmasın,
        // yoksa telefonda çalan sıra kuyruktan kopar ve parçalar atlanır.
        if let Err(e) = c.load(uris, 0, pos as u32, true, false, repeat) {
            self.pending_transfer = None;
            self.apply_connect_gain();
            return self.st().error(t!("connect.aktarilamadi", e = format!("{e:#}")));
        }
        self.st().notify_keyed(ToastKind::Info, "aktarim", t!("connect.aktariliyor", ad = name));
    }

    /// Başka cihazda süren çalmayı bu bilgisayara çek.
    pub(super) fn pull_here(&mut self) {
        let Some(c) = self.connect.clone() else { return };
        let Some(from) = self.st().connect.remote.as_ref().filter(|r| !r.here).map(|r| r.device_id.clone()) else { return };
        let (tx, own, playing) = (self.tx.clone(), c.id.clone(), self.st().playing);
        tokio::spawn(async move {
            if let Err(e) = c.transfer(&from, &own, playing).await {
                let _ = tx.send(Ev::ConnectFailed(t!("connect.buraya_alinamadi", e = format!("{e:#}"))));
            }
        });
        self.st().notify_keyed(ToastKind::Info, "aktarim", t!("connect.buraya_aliniyor"));
    }
}

/// Connect oynatıcısının parça bilgisinden ortak model.
fn track_from_item(a: &librespot::metadata::audio::AudioItem) -> Track {
    let mut t = Track::stub(Source::Spotify, a.uri.clone());
    t.title = a.name.clone();
    t.duration_ms = a.duration_ms as u64;
    t.artwork = a.covers.iter().max_by_key(|c| c.width).map(|c| c.url.clone());
    if let UniqueFields::Track { artists, album, .. } = &a.unique_fields {
        let list: Vec<(String, String)> = artists.0.iter().map(|x| (x.name.clone(), x.id.to_uri().unwrap_or_default())).collect();
        t.artist = list.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ");
        t.artist_id = list.first().map(|(_, id)| id.clone()).unwrap_or_default();
        t.artists = crate::model::encode_artists(list.iter().map(|(n, id)| (n.as_str(), id.as_str())));
        t.album = album.clone();
    }
    t
}

#[cfg(test)]
mod run_tests {
    use super::connect_continues;

    #[test]
    fn connect_keeps_going_only_when_its_next_track_is_the_queues_next() {
        let run: Vec<String> = ["a", "b", "c"].map(String::from).into();
        assert!(connect_continues(&run, Some("a"), Some("b")));
        // Karıştırma sonradan açıldı: motorun sıradakisi listede ama Connect'in sıradakisi değil.
        assert!(!connect_continues(&run, Some("a"), Some("c")));
        assert!(!connect_continues(&run, Some("c"), Some("a")), "liste bitti");
        assert!(!connect_continues(&run, Some("x"), Some("b")), "çalan listede değil");
        assert!(!connect_continues(&run, Some("a"), None));
    }
}
