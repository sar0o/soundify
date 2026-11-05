//! Geçici geliştirici aracı (commitlenmez): gerçek SoundCloud sesinde söz eşlemesini dener.
//! Her parça için: (1) olduğu gibi, (2) %7 hızlandırılıp başına 2,5 sn sessizlik eklenmiş hâli.
//! İkincide bulunan eşleme birincinin beklenen dönüşümüyle tutmalı: hız ×1,07, kayma o/1,07 − 2,5.
use std::sync::Arc;
use soundify::{lyralign, model::Source};

fn main() -> anyhow::Result<()> {
    let n: usize = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(6);
    let skip: usize = std::env::args().nth(2).and_then(|v| v.parse().ok()).unwrap_or(0);
    let db = soundify::db::Db::open(&std::path::PathBuf::from(std::env::var("PROBE_DB")?))?;
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build()?;
    let sc = rt.block_on(soundify::soundcloud::SoundCloud::connect())?;
    let mut tracks: Vec<_> = db.tracks_of(Source::SoundCloud)?.into_values().filter(|t| t.is_loaded() && t.duration_ms > 90_000 && t.duration_ms < 330_000).collect();
    tracks.sort_by(|a, b| a.id.cmp(&b.id));
    let mut done = 0;
    for t in tracks.iter().skip(skip) {
        if done >= n { break; }
        let Ok(Some(l)) = rt.block_on(soundify::lyrics::find(&http, &t.artist, &t.title, &t.album, t.duration_ms)) else { continue };
        if !l.synced { continue; }
        let Ok(data) = rt.block_on(sc.fetch_audio(&t.id)) else { continue };
        done += 1;
        let t0 = std::time::Instant::now();
        let env = lyralign::analyze(Arc::new(data.clone()));
        let dt = t0.elapsed();
        let Some(env) = env else { println!("çözülemedi: {}", t.title); continue };
        let f = lyralign::fit(&env, &l.lines);
        println!("\n{} — {} [{} {}satır, yaklaşık={}] analiz {:?}", t.artist, t.title, l.provider, l.lines.len(), l.approx, dt);
        println!("  özgün:       {:?}", f);
        // Hızlandırılmış + başa sessizlik.
        use rodio::Source as _;
        let dec = rodio::Decoder::builder().with_data(std::io::Cursor::new(data.clone())).with_byte_len(data.len() as u64).with_hint("mp4").with_seekable(false).build()?;
        let (sr, ch) = (dec.sample_rate(), dec.channels() as usize);
        let pcm: Vec<f32> = dec.collect();
        let frames = pcm.len() / ch;
        let s = 1.07f64;
        let pad = (2.5 * sr as f64) as usize;
        let out_frames = (frames as f64 / s) as usize;
        let mut out = vec![0f32; (pad + out_frames) * ch];
        for i in 0..out_frames {
            let x = i as f64 * s;
            let (j, fr) = (x as usize, (x - x.floor()) as f32);
            if j + 1 >= frames { break; }
            for c in 0..ch {
                out[(pad + i) * ch + c] = pcm[j * ch + c] * (1.0 - fr) + pcm[(j + 1) * ch + c] * fr;
            }
        }
        let env2 = lyralign::envelope_from_pcm(out.into_iter(), sr, ch as u16).unwrap();
        let f2 = lyralign::fit(&env2, &l.lines);
        if let Some(f) = f {
            println!("  hızlı:       {:?}\n  beklenen:    rate {:.4} offset {}", f2, f.rate as f64 * s, (f.offset_ms as f64 / s - 2500.0).round());
        }
    }
    Ok(())
}
