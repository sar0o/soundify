//! Geliştirici aracı: Spotify oturumuyla tek bir pathfinder (GraphQL) sorgusu çalıştırıp
//! yanıtı yazdırır. Yeni sorguların değişkenlerini ve yanıt biçimini çözmek için.
//!
//! `cargo run --release --bin pf_probe -- <işlem> <sha256> '<değişkenler JSON>' [çıktı.json]`

use soundify::{pathfinder, spotify::Spotify};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    // `pf_probe sozler <spotify:track:…>`: şarkı sözleri JSON'u.
    // `pf_probe cikar <playlist adı> <spotify:track:…>`: sahibi olunan listeden o parçanın son
    // geçtiği yeri çıkarır (yarım kalan bir denemeyi geri almak için).
    if args.get(1).map(String::as_str) == Some("cikar") {
        let (name, track) = (args.get(2).cloned().unwrap_or_default(), args.get(3).cloned().unwrap_or_default());
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
        let (mixer, _out) = soundify::audio::master();
        return rt.block_on(async {
            let (sp, _events) = Spotify::connect(&mixer, 1, 1, false, true).await?;
            let Some(p) = sp.playlists().await?.into_iter().find(|p| p.editable && p.name.trim() == name.trim()) else {
                println!("“{name}” adlı düzenlenebilir playlist yok");
                return anyhow::Ok(());
            };
            let before: Vec<String> = sp.playlist_tracks(&p.id).await?.into_iter().map(|t| t.0).collect();
            let Some(i) = before.iter().rposition(|u| *u == track) else {
                println!("parça listede yok ({} parça) — bir şey yapılmadı", before.len());
                return anyhow::Ok(());
            };
            sp.playlist_remove(&p.id, i, &track).await?;
            let after: Vec<String> = sp.playlist_tracks(&p.id).await?.into_iter().map(|t| t.0).collect();
            println!("{}: {} → {} parça, parça hâlâ listede = {}", p.name, before.len(), after.len(), after.contains(&track));
            anyhow::Ok(())
        });
    }
    // `pf_probe duzenle-dene`: herkese açık olmayan, sahibi olunan en küçük playlist'e bir
    // parça ekleyip hemen çıkarır; liste eski hâline dönmeli (geri alınabilir uçtan uca deneme).
    if args.get(1).map(String::as_str) == Some("duzenle-dene") {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
        let (mixer, _out) = soundify::audio::master();
        return rt.block_on(async {
            let (sp, _events) = Spotify::connect(&mixer, 1, 1, false, true).await?;
            let public: std::collections::HashSet<String> = sp.my_profile().await?.public_playlists.into_iter().map(|p| p.id).collect();
            let mut mine: Vec<_> = sp.playlists().await?.into_iter().filter(|p| p.editable && !public.contains(&p.id) && p.len > 0).collect();
            mine.sort_by_key(|p| p.len);
            let Some(p) = mine.first() else {
                println!("herkese açık olmayan, düzenlenebilir playlist yok — deneme atlandı");
                return anyhow::Ok(());
            };
            let before: Vec<String> = sp.playlist_tracks(&p.id).await?.into_iter().map(|t| t.0).collect();
            println!("liste: {} ({} parça)", p.name, before.len());
            let probe = "spotify:track:5wG3HvLhF6Y5KTGlK0IW3J".to_string();
            sp.playlist_add(&p.id, std::slice::from_ref(&probe)).await?;
            let after: Vec<String> = sp.playlist_tracks(&p.id).await?.into_iter().map(|t| t.0).collect();
            println!("eklendi: {} parça, son = {}", after.len(), after.last().map(String::as_str).unwrap_or(""));
            let ok_add = after.len() == before.len() + 1 && after.last() == Some(&probe);
            // Ekleme beklenenden farklı olsa da denemenin parçası listede kalmasın.
            if let Some(i) = after.iter().rposition(|u| *u == probe) {
                sp.playlist_remove(&p.id, i, &probe).await?;
            }
            let restored: Vec<String> = sp.playlist_tracks(&p.id).await?.into_iter().map(|t| t.0).collect();
            println!("çıkarıldı: {} parça, eski hâliyle aynı = {}", restored.len(), restored == before);
            println!("SONUÇ: ekleme {} · geri alma {}", if ok_add { "doğru" } else { "YANLIŞ" }, if restored == before { "doğru" } else { "YANLIŞ" });
            anyhow::Ok(())
        });
    }
    // `pf_probe kayipsiz <spotify:track:…>`: parçanın dosya biçimleri; FLAC varsa anahtarı alıp
    // çözülen ilk baytlarda "fLaC" imzası var mı (lossless çalınabilir mi).
    // `pf_probe podcast [arama]`: takip edilen şovlar, bölümlerin ve arama.
    if args.get(1).map(String::as_str) == Some("podcast") {
        let q = args.get(2).cloned().unwrap_or_else(|| "huberman".into());
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
        let (mixer, _out) = soundify::audio::master();
        return rt.block_on(async {
            let (sp, _events) = Spotify::connect(&mixer, 1, 1, false, true).await?;
            match sp.followed_shows().await {
                Ok(s) => println!("takip edilen: {} şov {:?}", s.len(), s.iter().take(3).map(|s| &s.name).collect::<Vec<_>>()),
                Err(e) => println!("takip edilen: HATA {e:#}"),
            }
            match sp.saved_episodes().await {
                Ok(e) => println!("bölümlerin: {}", e.len()),
                Err(e) => println!("bölümlerin: HATA {e:#}"),
            }
            match sp.search_podcasts(&q).await {
                Ok(s) => {
                    println!("arama: {} sonuç {:?}", s.len(), s.iter().take(3).map(|s| (&s.name, &s.uri)).collect::<Vec<_>>());
                    if let Some(first) = s.first() {
                        match sp.show_page(&first.uri).await {
                            Ok(p) => println!("sayfa: {} · {} bölüm, ilk: {:?}", p.show.name, p.episodes.len(), p.episodes.first().map(|t| (&t.title, &t.album, t.duration_ms))),
                            Err(e) => println!("sayfa: HATA {e:#}"),
                        }
                    }
                }
                Err(e) => println!("arama: HATA {e:#}"),
            }
            anyhow::Ok(())
        });
    }
    if args.get(1).map(String::as_str) == Some("kayipsiz") {
        let uri = args.get(2).cloned().unwrap_or_default();
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
        let (mixer, _out) = soundify::audio::master();
        return rt.block_on(async {
            use librespot::audio::{AudioDecrypt, AudioFile};
            use librespot::metadata::{Metadata, audio::AudioFileFormat};
            use std::io::Read;
            let (sp, _events) = Spotify::connect(&mixer, 1, 1, false, true).await?;
            let id = librespot::core::SpotifyUri::from_uri(&uri)?;
            let t = librespot::metadata::Track::get(&sp.session, &id).await?;
            let mut formats: Vec<String> = t.files.keys().map(|f| format!("{f:?}")).collect();
            formats.sort();
            println!("{}: {formats:?}", t.name);
            for fmt in [AudioFileFormat::FLAC_FLAC, AudioFileFormat::FLAC_FLAC_24BIT] {
                let Some(&file) = t.files.get(&fmt) else {
                    println!("{fmt:?}: yok");
                    continue;
                };
                let tid = librespot::core::SpotifyId::from_base62(uri.rsplit(':').next().unwrap_or(""))?;
                let key = sp.session.audio_key().request(tid, file).await;
                println!("{fmt:?}: anahtar {}", if key.is_ok() { "alındı" } else { "ALINAMADI" });
                let enc = AudioFile::open(&sp.session, file, 1024 * 1024).await?;
                let mut dec = AudioDecrypt::new(key.ok(), enc);
                let head = tokio::task::spawn_blocking(move || {
                    let mut b = [0u8; 4];
                    dec.read_exact(&mut b).map(|_| b)
                })
                .await??;
                println!("{fmt:?}: ilk baytlar {:?} → {}", head, if &head == b"fLaC" { "FLAC (çalınabilir)" } else { "FLAC değil" });
            }
            anyhow::Ok(())
        });
    }
    if args.get(1).map(String::as_str) == Some("sozler") {
        let uri = args.get(2).cloned().unwrap_or_default();
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
        let (mixer, _out) = soundify::audio::master();
        return rt.block_on(async {
            let (sp, _events) = Spotify::connect(&mixer, 1, 1, false, true).await?;
            let id = librespot::core::SpotifyId::from_base62(uri.rsplit(':').next().unwrap_or(""))?;
            match sp.session.spclient().get_lyrics(&id).await {
                Ok(bytes) => {
                    let v: serde_json::Value = serde_json::from_slice(&bytes)?;
                    // İlk iki satır ve satır dışı alanlar (renkler, eşitleme türü, hece zamanları).
                    let mut short = v.clone();
                    if let Some(lines) = short["lyrics"]["lines"].as_array_mut() {
                        lines.truncate(2);
                    }
                    println!("{}", serde_json::to_string_pretty(&short)?);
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
            let (sp, _events) = Spotify::connect(&mixer, 1, 1, false, true).await?;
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
            let (sp, _events) = Spotify::connect(&mixer, 1, 1, false, true).await?;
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
        let (sp, _events) = Spotify::connect(&mixer, 1, 1, false, true).await?;
        let v = sp.pf(&q, vars).await?;
        let text = serde_json::to_string_pretty(&v)?;
        match args.get(4) {
            Some(path) => std::fs::write(path, &text)?,
            None => println!("{text}"),
        }
        anyhow::Ok(())
    })
}
