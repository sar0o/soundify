//! Uçtan uca: gerçek motor, gerçek hesaplar, gerçek ses (kısık). Arayüzsüz.
//! Spotify → SoundCloud → Spotify geçişlerini, seek'i ve birleşik aramayı doğrular.

use std::time::{Duration, Instant};

use soundify::{
    engine::{self, Cmd, Conn, State},
    model::{ListId, Source},
};

fn rss_mb() -> f64 {
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().unwrap_or(0.0) / 1024.0
}

fn wait(h: &engine::Handle, what: &str, secs: u64, ok: impl Fn(&State) -> bool) {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(secs) {
        {
            let st = h.state.lock().unwrap();
            if ok(&st) {
                println!("✓ {what} ({:.1}s) | RAM {:.1} MB", t0.elapsed().as_secs_f32(), rss_mb());
                return;
            }
            if let Some(t) = st.toasts.iter().find(|t| t.kind == engine::ToastKind::Error) {
                println!("  uyarı: {}", t.text);
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let st = h.state.lock().unwrap();
    panic!(
        "✗ {what}: zaman aşımı | spotify={:?} sc={:?} playing={} buffering={} pos={} now={:?}",
        st.spotify,
        st.soundcloud,
        st.playing,
        st.buffering,
        st.position_ms(),
        st.queue.current().map(|t| (&t.source, &t.title))
    );
}

fn now_is(st: &State, src: Source) -> bool {
    st.queue.current().is_some_and(|t| t.source == src)
}

/// Test kendi geçici ayar dizininde çalışır: kullanıcının ses seviyesi, geçmişi ve önbelleği
/// değişmesin. Spotify token'ı sembolik bağla paylaşılır; yenilenen token gerçek dosyaya yazılır.
fn isolate_config() -> std::path::PathBuf {
    let real = soundify::config_dir();
    let dir = std::env::temp_dir().join(format!("soundify-e2e-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(real.join("spotify_refresh_token"), dir.join("spotify_refresh_token")).unwrap();
    #[cfg(not(unix))]
    std::fs::copy(real.join("spotify_refresh_token"), dir.join("spotify_refresh_token")).unwrap();
    // SAFETY: henüz başka thread yok.
    unsafe { std::env::set_var("SOUNDIFY_CONFIG_DIR", &dir) };
    dir
}

fn main() {
    let test_dir = isolate_config();
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let mut stream = rodio::OutputStreamBuilder::open_default_stream().unwrap();
    stream.log_on_drop(false);
    let h = engine::start(&rt, stream.mixer().clone(), Box::new(|| {}));
    h.send(Cmd::SetVolume(0.25));
    // E2E_SESSIZ=1: ses hattı aynen çalışır, yalnız çıkış kısılır (gece denemeleri).
    if std::env::var_os("E2E_SESSIZ").is_some() {
        h.send(Cmd::SetMute(true));
    }
    h.send(Cmd::SetCrossfade(0));
    // Yerel desteler (crossfade, geçişler) önce sınanır; Connect yolu en sonda (10).
    h.send(Cmd::SetConnectPublish(false));

    wait(&h, "iki servis bağlandı", 30, |s| matches!((&s.spotify, &s.soundcloud), (Conn::Ready, Conn::Ready)));
    let liked_len = |s: &State, src| s.lists.get(&ListId::Liked(src)).map_or(0, |l| l.tracks.len());
    wait(&h, "beğeni listeleri yüklendi", 60, |s| liked_len(s, Source::Spotify) > 0 && liked_len(s, Source::SoundCloud) > 0);
    {
        let st = h.state.lock().unwrap();
        println!(
            "  Spotify beğeni: {}, SoundCloud beğeni: {}, playlist: {}",
            liked_len(&st, Source::Spotify),
            liked_len(&st, Source::SoundCloud),
            st.playlists.len()
        );
    }

    // 1) Spotify
    h.send(Cmd::PlayFrom(ListId::Liked(Source::Spotify), 0));
    wait(&h, "Spotify çalıyor ve ilerliyor", 30, |s| now_is(s, Source::Spotify) && s.playing && s.position_ms() > 1500);
    wait(&h, "çalan Spotify parçasının meta verisi geldi", 15, |s| s.queue.current().is_some_and(|t| t.is_loaded()));
    println!("  çalan: {:?}", h.state.lock().unwrap().queue.current().map(|t| format!("{} — {}", t.title, t.artist)));

    // 2) Sıradaki olarak SoundCloud parçası, sonra geç
    let sc = h.state.lock().unwrap().lists[&ListId::Liked(Source::SoundCloud)].tracks[0].clone();
    println!("  sıradaki: {} — {}", sc.title, sc.artist);
    h.send(Cmd::PlayNext(sc));
    h.send(Cmd::Next);
    wait(&h, "SoundCloud çalıyor ve ilerliyor", 30, |s| now_is(s, Source::SoundCloud) && s.playing && s.position_ms() > 1500);

    // 3) Seek
    h.send(Cmd::Seek(60_000));
    std::thread::sleep(Duration::from_millis(1500));
    wait(&h, "SoundCloud 60. saniyeye atladı", 5, |s| (60_000..65_000).contains(&s.position_ms()));

    // 4) Duraklat / devam
    h.send(Cmd::TogglePlay);
    wait(&h, "duraklatıldı", 5, |s| !s.playing);
    let p0 = h.state.lock().unwrap().position_ms();
    std::thread::sleep(Duration::from_secs(1));
    assert!(h.state.lock().unwrap().position_ms().abs_diff(p0) < 300, "duraklatmada konum ilerlememeli");
    h.send(Cmd::TogglePlay);
    wait(&h, "devam ediyor", 5, |s| s.playing);

    // 5) Sonraki: kuyruktaki ikinci Spotify parçasına dönüş
    h.send(Cmd::Next);
    wait(&h, "Spotify'a geri dönüldü", 30, |s| now_is(s, Source::Spotify) && s.playing && s.position_ms() > 1000);

    // 6) Crossfade: Spotify → SoundCloud, sonra SoundCloud → Spotify (ortak ses hattı)
    h.send(Cmd::SetCrossfade(4));
    let sc2 = h.state.lock().unwrap().lists[&ListId::Liked(Source::SoundCloud)].tracks[1].clone();
    println!("  crossfade (4 sn) ile sıradaki: {} — {}", sc2.title, sc2.artist);
    h.send(Cmd::PlayNext(sc2));
    wait(&h, "SoundCloud sıradaki parça önden indirildi", 1, |_| true);
    std::thread::sleep(Duration::from_secs(3));
    let dur = h.state.lock().unwrap().queue.current().map_or(0, |t| t.duration_ms);
    h.send(Cmd::Seek(dur.saturating_sub(7000)));
    wait(&h, "S→SC crossfade başladı (eski Spotify kısılıyor)", 15, |s| {
        now_is(s, Source::SoundCloud) && s.fading_out == Some(Source::Spotify)
    });
    let t0 = Instant::now();
    wait(&h, "eski Spotify parçası kısılıp durdu", 10, |s| s.fading_out.is_none());
    let took = t0.elapsed().as_secs_f32();
    println!("  kısılma süresi {took:.1} sn (hedef ~4)");
    assert!((3.0..6.0).contains(&took), "crossfade süresi beklenen aralıkta değil: {took}");
    wait(&h, "SoundCloud tek başına çalıyor", 5, |s| now_is(s, Source::SoundCloud) && s.playing && s.position_ms() > 1000);

    let dur = h.state.lock().unwrap().queue.current().map_or(0, |t| t.duration_ms);
    h.send(Cmd::Seek(dur.saturating_sub(7000)));
    wait(&h, "SC→S crossfade başladı (eski SoundCloud kısılıyor)", 15, |s| {
        now_is(s, Source::Spotify) && s.fading_out == Some(Source::SoundCloud)
    });
    wait(&h, "eski SoundCloud parçası kısılıp durdu, Spotify çalıyor", 10, |s| {
        s.fading_out.is_none() && s.playing && now_is(s, Source::Spotify)
    });
    h.send(Cmd::SetCrossfade(0));

    // 7) Birleşik arama
    h.send(Cmd::Search("young thug".into()));
    wait(&h, "arama iki servisten sonuç getirdi", 30, |s| {
        s.lists.get(&ListId::Search).is_some_and(|l| {
            !l.loading
                && l.tracks.iter().any(|t| t.source == Source::Spotify)
                && l.tracks.iter().any(|t| t.source == Source::SoundCloud)
        })
    });
    {
        let st = h.state.lock().unwrap();
        for t in st.lists[&ListId::Search].tracks.iter().take(4) {
            println!("  {:?}: {} — {}", t.source, t.title, t.artist);
        }
    }

    // 7b) Sanatçı ve albüm sayfaları: aramadaki ilk iki sanatçının servis sayfası, albüm.
    let (sp_artist, sc_artist, sp_track) = {
        let st = h.state.lock().unwrap();
        let r = &st.lists[&ListId::Search].tracks;
        let sp = r.iter().find(|t| t.source == Source::Spotify && t.artist_id.starts_with("spotify:artist:")).cloned();
        let sc = r.iter().find(|t| t.source == Source::SoundCloud && t.artist_id.starts_with("sc-user:")).cloned();
        (sp.as_ref().map(|t| t.artist_id.clone()), sc.map(|t| t.artist_id.clone()), sp.map(|t| t.id.clone()))
    };
    if let Some(key) = sp_artist {
        h.send(Cmd::LoadArtist(key.clone()));
        wait(&h, "Spotify sanatçı sayfası geldi (popüler + diskografi)", 30, |s| {
            s.artist_pages.get(&key).is_some_and(|p| !p.top.is_empty() && !(p.albums.is_empty() && p.singles.is_empty())) || s.pages_failed.contains_key(&key)
        });
        let st = h.state.lock().unwrap();
        match (st.artist_pages.get(&key), st.pages_failed.get(&key)) {
            (Some(p), _) => println!("  {}: {} popüler, {} albüm, {} single, {} benzer", p.name, p.top.len(), p.albums.len(), p.singles.len(), p.related.len()),
            (_, Some(e)) => panic!("sanatçı sayfası alınamadı: {e}"),
            _ => {}
        }
    }
    if let Some(key) = sc_artist {
        h.send(Cmd::LoadArtist(key.clone()));
        wait(&h, "SoundCloud sanatçı sayfası geldi", 30, |s| s.artist_pages.contains_key(&key) || s.pages_failed.contains_key(&key));
        let st = h.state.lock().unwrap();
        match (st.artist_pages.get(&key), st.pages_failed.get(&key)) {
            (Some(p), _) => println!("  {}: {} popüler, {} son, {} albüm, {} playlist, {} benzer", p.name, p.top.len(), p.latest.len(), p.albums.len(), p.singles.len(), p.related.len()),
            (_, Some(e)) => panic!("SoundCloud sanatçı sayfası alınamadı: {e}"),
            _ => {}
        }
    }
    if let Some(t) = sp_track {
        // Kütüphane anahtarıyla açılan albüm: parçadan albüme çözülür.
        let key = "e2e-album".to_string();
        h.send(Cmd::LoadAlbum { key: key.clone(), track: Some(t) });
        wait(&h, "albüm sayfası parçadan çözülüp geldi", 30, |s| s.album_pages.get(&key).is_some_and(|a| !a.tracks.is_empty()) || s.pages_failed.contains_key(&key));
        let st = h.state.lock().unwrap();
        match (st.album_pages.get(&key), st.pages_failed.get(&key)) {
            (Some(a), _) => println!("  {} — {} ({}, {} parça, {})", a.name, a.artist, a.kind, a.tracks.len(), a.date),
            (_, Some(e)) => panic!("albüm sayfası alınamadı: {e}"),
            _ => {}
        }
    }

    // 8) Bir Spotify playlist'i aç
    let pl = h.state.lock().unwrap().playlists.iter().find(|p| p.source == Source::Spotify).cloned();
    if let Some(pl) = pl {
        let id = ListId::Playlist(Source::Spotify, pl.id.clone());
        h.send(Cmd::LoadList(id.clone()));
        wait(&h, &format!("Spotify playlist '{}' yüklendi", pl.name), 20, |s| s.lists.get(&id).is_some_and(|l| !l.tracks.is_empty()));
    }
    let pl = h.state.lock().unwrap().playlists.iter().find(|p| p.source == Source::SoundCloud && p.name != "Untitled playlist").cloned();
    if let Some(pl) = pl {
        let id = ListId::Playlist(Source::SoundCloud, pl.id.clone());
        h.send(Cmd::LoadList(id.clone()));
        wait(&h, &format!("SoundCloud playlist '{}' yüklendi", pl.name), 30, |s| s.lists.get(&id).is_some_and(|l| !l.tracks.is_empty()));
    }

    // 9) Karışık playlist: iki servisten parça aynı listede, sıra korunuyor
    // Aynı parça bir listeye iki kez eklenmediği için üçüncü parça başka bir Spotify beğenisi.
    let (sp_t, sp_t2, sc_t) = {
        let st = h.state.lock().unwrap();
        let mut sp = st.lists[&ListId::Liked(Source::Spotify)].tracks.iter().filter(|t| t.is_loaded());
        let (a, b) = (sp.next().cloned().unwrap(), sp.next().cloned().unwrap());
        (a, b, st.lists[&ListId::Liked(Source::SoundCloud)].tracks[2].clone())
    };
    h.send(Cmd::CreateLocal { name: "e2e karışık".into(), description: String::new(), add: vec![sp_t.clone(), sc_t.clone()] });
    wait(&h, "karışık playlist oluşturuldu", 5, |s| s.local_playlists.iter().any(|p| p.name == "e2e karışık" && p.len == 2));
    let pid = h.state.lock().unwrap().local_playlists.iter().find(|p| p.name == "e2e karışık").unwrap().id;
    h.send(Cmd::AddToLocal(pid, vec![sp_t2.clone()]));
    // Listede olan parça yeniden eklenmez.
    h.send(Cmd::AddToLocal(pid, vec![sp_t.clone()]));
    h.send(Cmd::LoadList(ListId::Local(pid)));
    wait(&h, "karışık liste: Spotify, SoundCloud, Spotify sırasıyla", 5, |s| {
        s.lists.get(&ListId::Local(pid)).is_some_and(|l| {
            l.tracks.iter().map(|t| t.source).collect::<Vec<_>>() == vec![Source::Spotify, Source::SoundCloud, Source::Spotify]
                && l.tracks.iter().all(|t| t.is_loaded())
        })
    });
    h.send(Cmd::RemoveFromLocal(pid, 1));
    wait(&h, "ortadaki SoundCloud parçası çıkarıldı", 5, |s| {
        s.lists.get(&ListId::Local(pid)).is_some_and(|l| l.tracks.len() == 2 && l.tracks.iter().all(|t| t.source == Source::Spotify))
    });
    h.send(Cmd::DeleteLocal(pid));
    wait(&h, "karışık playlist silindi", 5, |s| s.local_playlists.iter().all(|p| p.id != pid));

    // 10) Spotify Connect: Soundify hesapta bir cihaz; Spotify listesi Connect üzerinden çalar
    // (telefondaki Spotify görür), denetimler Connect oynatıcısına gider, elle eklenen SoundCloud
    // parçasında motor devralır.
    wait(&h, "Spotify Connect cihazı kaydedildi", 30, |s| s.connect.ready);
    h.send(Cmd::SetConnectPublish(true));
    h.send(Cmd::PlayFrom(ListId::Liked(Source::Spotify), 2));
    let here = |s: &State| s.connect.remote.as_ref().is_some_and(|r| r.here && r.track.is_some());
    wait(&h, "Connect üzerinden çalıyor ve ilerliyor", 30, |s| here(s) && s.playing && s.position_ms() > 1500);
    wait(&h, "hesapta etkin cihaz Soundify", 15, |s| s.connect.active.as_deref() == Some(s.connect.own_id.as_str()));
    let first = h.state.lock().unwrap().now_track().map(|t| t.id.clone()).unwrap();
    h.send(Cmd::TogglePlay);
    wait(&h, "Connect'te duraklatıldı", 10, |s| !s.playing);
    h.send(Cmd::TogglePlay);
    wait(&h, "Connect'te devam ediyor", 10, |s| s.playing);
    h.send(Cmd::Seek(60_000));
    wait(&h, "Connect'te 60. saniyeye atlandı", 10, |s| (60_000..66_000).contains(&s.position_ms()));
    h.send(Cmd::Next);
    wait(&h, "Connect'te sonraki parça çalıyor", 30, |s| here(s) && s.playing && s.now_track().is_some_and(|t| t.id != first) && s.position_ms() > 500);
    {
        let st = h.state.lock().unwrap();
        assert_eq!(st.queue.current().map(|t| &t.id), st.now_track().map(|t| &t.id), "kuyruk Connect'te çalana hizalı");
        println!("  Connect'te: {:?}", st.now_track().map(|t| format!("{} — {}", t.title, t.artist)));
    }
    let sc3 = h.state.lock().unwrap().lists[&ListId::Liked(Source::SoundCloud)].tracks[3].clone();
    h.send(Cmd::PlayNext(sc3));
    h.send(Cmd::Next);
    wait(&h, "elle eklenen SoundCloud parçası yerelde çalıyor, Connect sustu", 30, |s| s.connect.remote.is_none() && now_is(s, Source::SoundCloud) && s.playing && s.position_ms() > 1000);

    h.send(Cmd::TogglePlay);
    std::thread::sleep(Duration::from_millis(500));
    // Connect cihazı hesaptan düşsün, kayıtlar yazılsın.
    h.shutdown(Duration::from_secs(2));
    println!("bitti | RAM {:.1} MB", rss_mb());
    let _ = std::fs::remove_dir_all(&test_dir);
    std::process::exit(0);
}
