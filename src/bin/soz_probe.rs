//! Geliştirici aracı: kütüphanedeki SoundCloud parçalarından rastgele `n` tanesinin sözlerini
//! arar ve kaç tanesinin (zamanlı/zamansız) bulunduğunu yazar. Söz eşleştirmesini ölçmek için.
//!
//! `SOUNDIFY_CONFIG_DIR=<izole> cargo run --bin soz_probe -- [n]`

fn main() -> anyhow::Result<()> {
    let n: usize = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(30);
    let db = soundify::db::Db::open(&soundify::config_dir().join("soundify.db"))?;
    let mut tracks: Vec<_> = db.tracks_of(soundify::model::Source::SoundCloud)?.into_values().filter(|t| t.is_loaded()).collect();
    tracks.sort_by(|a, b| a.id.cmp(&b.id));
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(15)).build()?;
    let (mut synced, mut plain, mut none) = (0, 0, 0);
    let step = (tracks.len() / n.max(1)).max(1);
    for t in tracks.iter().step_by(step).take(n) {
        let r = rt.block_on(soundify::lyrics::find(&http, &t.artist, &t.title, &t.album, t.duration_ms));
        let tag = match &r {
            Ok(Some(l)) if l.synced => {
                synced += 1;
                format!("ZAMANLI {}{}", l.provider, if l.approx { " (yaklaşık)" } else { "" })
            }
            Ok(Some(l)) => {
                plain += 1;
                format!("zamansız {}", l.provider)
            }
            Ok(None) => {
                none += 1;
                "—".into()
            }
            Err(e) => {
                none += 1;
                format!("hata {e}")
            }
        };
        println!("{:<14} | {} · {}", tag, t.artist, t.title);
    }
    println!("\nzamanlı {synced} · zamansız {plain} · yok {none}");
    Ok(())
}
