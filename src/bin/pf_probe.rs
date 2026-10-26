//! Geliştirici aracı: Spotify oturumuyla tek bir pathfinder (GraphQL) sorgusu çalıştırıp
//! yanıtı yazdırır. Yeni sorguların değişkenlerini ve yanıt biçimini çözmek için.
//!
//! `cargo run --release --bin pf_probe -- <işlem> <sha256> '<değişkenler JSON>' [çıktı.json]`

use soundify::{pathfinder, spotify::Spotify};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    // `pf_probe sozler <spotify:track:…>`: şarkı sözleri JSON'u.
    if args.get(1).map(String::as_str) == Some("sozler") {
        let uri = args.get(2).cloned().unwrap_or_default();
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
        let (mixer, _out) = soundify::audio::master();
        return rt.block_on(async {
            let (sp, _events) = Spotify::connect(&mixer, 1, 1, false).await?;
            let id = librespot::core::SpotifyId::from_base62(uri.rsplit(':').next().unwrap_or(""))?;
            match sp.session.spclient().get_lyrics(&id).await {
                Ok(bytes) => {
                    let v: serde_json::Value = serde_json::from_slice(&bytes)?;
                    println!("{}", serde_json::to_string_pretty(&v)?.chars().take(1500).collect::<String>());
                }
                Err(e) => println!("hata: {e:#}"),
            }
            anyhow::Ok(())
        });
    }
    // `pf_probe profil`: spclient kullanıcı profili JSON'u.
    if args.get(1).map(String::as_str) == Some("profil") {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
        let (mixer, _out) = soundify::audio::master();
        return rt.block_on(async {
            let (sp, _events) = Spotify::connect(&mixer, 1, 1, false).await?;
            let bytes = sp.session.spclient().get_user_profile(&sp.session.username(), Some(5), Some(5)).await?;
            let v: serde_json::Value = serde_json::from_slice(&bytes)?;
            println!("{}", serde_json::to_string_pretty(&v)?);
            anyhow::Ok(())
        });
    }
    // `pf_probe koleksiyon <küme>`: kütüphane kümesinin öğeleri (türlerine göre sayılarıyla).
    if args.get(1).map(String::as_str) == Some("koleksiyon") {
        let set = args.get(2).cloned().unwrap_or_else(|| "collection".into());
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
        let (mixer, _out) = soundify::audio::master();
        return rt.block_on(async {
            let (sp, _events) = Spotify::connect(&mixer, 1, 1, false).await?;
            let items = sp.collection_items(&set).await?;
            let mut kinds = std::collections::BTreeMap::new();
            for (u, _) in &items {
                *kinds.entry(u.split(':').nth(1).unwrap_or("?").to_string()).or_insert(0) += 1;
            }
            println!("{set}: {} öğe {kinds:?}", items.len());
            for (u, at) in items.iter().filter(|(u, _)| !u.starts_with("spotify:track:")).take(5) {
                println!("  {u} {at}");
            }
            anyhow::Ok(())
        });
    }
    anyhow::ensure!(args.len() >= 4, "kullanım: pf_probe <işlem> <hash> '<değişkenler>' [çıktı.json]");
    let q = pathfinder::Query { name: Box::leak(args[1].clone().into_boxed_str()), hash: Box::leak(args[2].clone().into_boxed_str()) };
    let vars: serde_json::Value = serde_json::from_str(&args[3])?;
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let (mixer, _out) = soundify::audio::master();
    rt.block_on(async {
        let (sp, _events) = Spotify::connect(&mixer, 1, 1, false).await?;
        let v = sp.pf(&q, vars).await?;
        let text = serde_json::to_string_pretty(&v)?;
        match args.get(4) {
            Some(path) => std::fs::write(path, &text)?,
            None => println!("{text}"),
        }
        anyhow::Ok(())
    })
}
