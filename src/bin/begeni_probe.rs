//! Geliştirici aracı: Spotify beğenilerinin hepsini çekip bir sanatçı adına uyanları sayar.
//! `cargo run --release --bin begeni_probe -- "Şam"`
use soundify::spotify::Spotify;
fn main() -> anyhow::Result<()> {
    let name = std::env::args().nth(1).unwrap_or_else(|| "Şam".into());
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let (mixer, _out) = soundify::audio::master();
    rt.block_on(async {
        let (sp, _ev) = Spotify::connect(&mixer, 1, 1, false, true).await?;
        let liked = sp.liked().await?;
        println!("beğeni: {}", liked.len());
        let uris: Vec<String> = liked.into_iter().map(|(u, _)| u).collect();
        let mut all = Vec::new();
        for chunk in uris.chunks(200) {
            all.extend(sp.tracks_meta(chunk.to_vec()).await);
        }
        println!("meta gelen: {}", all.len());
        let hits: Vec<_> = all.iter().filter(|t| t.artist.contains(&name) || t.artist_links().iter().any(|(n, _)| n.contains(&name))).collect();
        println!("{name}: {}", hits.len());
        for t in hits { println!("  {} | {} | {}", t.id, t.title, t.artist); }
        anyhow::Ok(())
    })
}
