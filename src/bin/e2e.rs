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
            if let Some((m, _)) = &st.toast {
                println!("  uyarı: {m}");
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

fn main() {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let mut stream = rodio::OutputStreamBuilder::open_default_stream().unwrap();
    stream.log_on_drop(false);
    let h = engine::start(&rt, stream.mixer().clone(), Box::new(|| {}));
    h.send(Cmd::SetVolume(0.25));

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

    // 6) Birleşik arama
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

    // 7) Bir Spotify playlist'i aç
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

    h.send(Cmd::TogglePlay);
    std::thread::sleep(Duration::from_millis(500));
    println!("bitti | RAM {:.1} MB", rss_mb());
    std::process::exit(0);
}
