//! SoundCloud: web uygulamasının kendi API'si (api-v2) ve HLS akışının native çözümü.
//!
//! Kimlik: tarayıcı oturumundaki `oauth_token`. ayar dizinindeki `soundcloud.json` yoksa
//! sc-likes-bot'un kaydettiği token kullanılır. `client_id` gizli değil, soundcloud.com'un
//! JS paketlerinde duruyor; bayatlayınca (401/403) yeniden kazınır.

use std::{sync::RwLock, time::Duration};

use anyhow::{Result, anyhow, bail};
use futures::{StreamExt, stream};
use serde_json::Value;

use crate::model::{AlbumCard, ArtistPage, ArtistRef, PlaylistInfo, Source, Track};

const API: &str = "https://api-v2.soundcloud.com";
const UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

pub struct SoundCloud {
    http: reqwest::Client,
    token: String,
    client_id: RwLock<String>,
    user_id: u64,
    pub username: String,
    pub avatar: Option<String>,
}

fn read_json(path: std::path::PathBuf) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn load_token() -> Option<String> {
    let own = read_json(crate::config_dir().join("soundcloud.json"));
    let bot = read_json(dirs::home_dir()?.join(".config/sc-likes-bot/config.json"));
    [own, bot].into_iter().flatten().find_map(|v| v["token"].as_str().map(String::from))
}

fn cached_client_id() -> Option<String> {
    let own = std::fs::read_to_string(crate::config_dir().join("sc_client_id")).ok();
    let bot = read_json(dirs::home_dir()?.join(".config/sc-likes-bot/state.json"))
        .and_then(|v| v["clientId"].as_str().map(String::from));
    own.map(|s| s.trim().to_string()).filter(|s| s.len() == 32).or(bot)
}

async fn scrape_client_id(http: &reqwest::Client) -> Result<String> {
    let html = http.get("https://soundcloud.com/").send().await?.text().await?;
    let script_re = regex::Regex::new(r#"https://a-v2\.sndcdn\.com/assets/[^"']+\.js"#)?;
    let id_re = regex::Regex::new(r#"client_id\s*:\s*"([0-9a-zA-Z]{32})""#)?;
    let mut scripts: Vec<&str> = script_re.find_iter(&html).map(|m| m.as_str()).collect();
    scripts.dedup();
    // client_id son paketlerde geçiyor; sondan başa taramak daha çabuk.
    for url in scripts.iter().rev() {
        let Ok(resp) = http.get(*url).send().await else { continue };
        let Ok(js) = resp.text().await else { continue };
        if let Some(c) = id_re.captures(&js) {
            let id = c[1].to_string();
            let _ = std::fs::write(crate::config_dir().join("sc_client_id"), &id);
            return Ok(id);
        }
    }
    bail!("SoundCloud client_id bulunamadı")
}

/// API yanıtındaki bir parçayı ortak modele çevirir.
fn to_track(t: &Value) -> Option<Track> {
    let title = t["title"].as_str()?;
    let artwork = t["artwork_url"]
        .as_str()
        .or_else(|| t["user"]["avatar_url"].as_str())
        .map(String::from);
    Some(Track {
        source: Source::SoundCloud,
        id: t["id"].as_u64()?.to_string(),
        title: title.to_string(),
        artist: t["user"]["username"].as_str().unwrap_or("").to_string(),
        duration_ms: t["full_duration"].as_u64().or(t["duration"].as_u64()).unwrap_or(0),
        artwork,
        album: t["publisher_metadata"]["album_title"].as_str().unwrap_or("").to_string(),
        added_at: None,
        artist_id: t["user"]["id"].as_u64().map(|i| format!("sc-user:{i}")).unwrap_or_default(),
    })
}

/// "2024-06-22T10:00:00Z" → ms.
fn parse_time(v: &Value) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(v.as_str()?).ok().map(|d| d.timestamp_millis())
}

fn to_playlist(p: &Value, made_for_you: bool) -> Option<PlaylistInfo> {
    // Sistem listelerinin (Daily Drops vb.) kimliği URN; normal listelerin sayısal id.
    let id = p["urn"].as_str().filter(|u| u.contains("system-playlists")).map(String::from).or_else(|| p["id"].as_u64().map(|i| i.to_string()))?;
    let image = p["artwork_url"]
        .as_str()
        .or_else(|| p["calculated_artwork_url"].as_str())
        .map(|a| a.replace("-large.", "-t500x500."));
    Some(PlaylistInfo {
        source: Source::SoundCloud,
        id,
        name: p["title"].as_str()?.to_string(),
        description: p["short_description"].as_str().or(p["description"].as_str()).unwrap_or("").to_string(),
        image,
        owner: p["user"]["username"].as_str().or(p["made_for"]["username"].as_str()).unwrap_or("").to_string(),
        len: p["track_count"].as_u64().unwrap_or(0) as u32,
        made_for_you,
    })
}

impl SoundCloud {
    pub async fn connect() -> Result<Self> {
        let token = load_token().ok_or_else(|| anyhow!("SoundCloud token yok (ayar dizininde soundcloud.json)"))?;
        let http = reqwest::Client::builder().user_agent(UA).timeout(Duration::from_secs(20)).build()?;
        let client_id = match cached_client_id() {
            Some(c) => c,
            None => scrape_client_id(&http).await?,
        };
        let mut sc = Self { http, token, client_id: RwLock::new(client_id), user_id: 0, username: String::new(), avatar: None };
        let me = sc.get(&format!("{API}/me")).await?;
        sc.user_id = me["id"].as_u64().ok_or_else(|| anyhow!("/me yanıtı beklenmedik"))?;
        sc.username = me["username"].as_str().unwrap_or("").to_string();
        sc.avatar = me["avatar_url"].as_str().map(|a| a.replace("-large.", "-t200x200."));
        Ok(sc)
    }

    /// Yazma isteği (PUT/DELETE). Yalnızca beğenme gibi kullanıcının kendi hesabındaki işlemler.
    async fn write(&self, method: reqwest::Method, url: &str) -> Result<()> {
        let cid = self.client_id.read().unwrap().clone();
        let resp = self
            .http
            .request(method, format!("{url}?client_id={cid}"))
            .header("Authorization", format!("OAuth {}", self.token))
            .header("Origin", "https://soundcloud.com")
            .send()
            .await?;
        if !resp.status().is_success() {
            bail!("SoundCloud HTTP {}", resp.status());
        }
        Ok(())
    }

    pub async fn set_liked(&self, track_id: &str, liked: bool) -> Result<()> {
        let url = format!("{API}/users/{}/track_likes/{track_id}", self.user_id);
        self.write(if liked { reqwest::Method::PUT } else { reqwest::Method::DELETE }, &url).await
    }

    /// "Fans also like": web oynatıcının otomatik devam (autoplay) kaynağı.
    pub async fn related(&self, track_id: &str) -> Result<Vec<Track>> {
        let r = self.get(&format!("{API}/tracks/{track_id}/related?user_id={}&limit=50", self.user_id)).await?;
        Ok(r["collection"].as_array().map(|a| a.iter().filter_map(to_track).collect()).unwrap_or_default())
    }

    /// Parçanın gerçek dalga formu: `waveform_url` → `{width, height, samples[]}`; 0..1'e
    /// normalize edilip `n` çubuğa indirgenir. Yetki gerektirmeyen sabit bir dosya.
    pub async fn waveform(&self, track_id: &str, n: usize) -> Result<Vec<f32>> {
        let t = self.get(&format!("{API}/tracks/{track_id}")).await?;
        let url = t["waveform_url"].as_str().ok_or_else(|| anyhow!("dalga formu yok"))?.replace(".png", ".json");
        let w: Value = self.http.get(url).send().await?.json().await?;
        let h = w["height"].as_f64().unwrap_or(140.0) as f32;
        let samples: Vec<f32> = w["samples"].as_array().map(|a| a.iter().filter_map(|v| v.as_f64()).map(|v| v as f32 / h).collect()).unwrap_or_default();
        if samples.is_empty() {
            bail!("dalga formu boş");
        }
        Ok((0..n)
            .map(|i| {
                let a = i * samples.len() / n;
                let b = ((i + 1) * samples.len() / n).max(a + 1).min(samples.len());
                samples[a..b].iter().cloned().fold(0.0, f32::max)
            })
            .collect())
    }

    /// Sanatçı (yükleyici) sayfası: profil, popüler ve son parçalar, albümler, playlist'ler,
    /// benzer sanatçılar. Alt istekler paralel; biri başarısız olursa o bölüm boş kalır.
    pub async fn artist_page(&self, user_id: &str) -> Result<ArtistPage> {
        let u = format!("{API}/users/{user_id}");
        let urls = [
            u.clone(),
            format!("{u}/toptracks?limit=10"),
            format!("{u}/tracks?limit=20"),
            format!("{u}/albums?limit=24"),
            format!("{u}/playlists_without_albums?limit=24"),
            format!("{u}/relatedartists?limit=12"),
        ];
        let (user, top, latest, albums, lists, related) =
            futures::join!(self.get(&urls[0]), self.get(&urls[1]), self.get(&urls[2]), self.get(&urls[3]), self.get(&urls[4]), self.get(&urls[5]));
        let user = user?;
        let coll = |v: Result<Value>| v.ok().and_then(|v| v["collection"].as_array().cloned()).unwrap_or_default();
        let big = |v: &Value| v.as_str().map(|a| a.replace("-large.", "-t500x500."));
        let card = |p: &Value, kind: &'static str| {
            Some(AlbumCard {
                source: Source::SoundCloud,
                id: p["id"].as_u64()?.to_string(),
                name: p["title"].as_str()?.to_string(),
                year: p["release_date"].as_str().or(p["created_at"].as_str()).and_then(|d| d.get(0..4)?.parse().ok()),
                kind,
                image: big(&p["artwork_url"]).or_else(|| big(&p["tracks"][0]["artwork_url"])),
            })
        };
        Ok(ArtistPage {
            key: format!("sc-user:{user_id}"),
            source: Source::SoundCloud,
            name: user["username"].as_str().unwrap_or("").to_string(),
            image: big(&user["avatar_url"]),
            banner: user["visuals"]["visuals"][0]["visual_url"].as_str().map(String::from),
            followers: user["followers_count"].as_u64(),
            bio: user["description"].as_str().unwrap_or("").to_string(),
            top: coll(top).iter().filter_map(to_track).take(10).collect(),
            latest: coll(latest).iter().filter_map(to_track).collect(),
            albums: coll(albums).iter().filter_map(|p| card(p, "Albüm")).collect(),
            singles: coll(lists).iter().filter_map(|p| card(p, "Playlist")).collect(),
            related: coll(related)
                .iter()
                .filter_map(|u| Some(ArtistRef { key: format!("sc-user:{}", u["id"].as_u64()?), name: u["username"].as_str()?.to_string(), image: big(&u["avatar_url"]) }))
                .collect(),
        })
    }

    /// Sanatçının (yükleyicinin) avatarı, büyük boy.
    pub async fn user_avatar(&self, user_id: &str) -> Option<String> {
        let u = self.get(&format!("{API}/users/{user_id}")).await.ok()?;
        u["avatar_url"].as_str().map(|a| a.replace("-large.", "-t300x300."))
    }

    /// Tek GET. 401/403'te önce client_id'yi tazeleyip bir kez daha dener:
    /// bayat client_id de aynı kodları üretiyor, token'ı suçlamadan önce onu ele.
    async fn get(&self, url: &str) -> Result<Value> {
        for attempt in 0..2 {
            let cid = self.client_id.read().unwrap().clone();
            let sep = if url.contains('?') { '&' } else { '?' };
            let full = if url.contains("client_id=") { url.to_string() } else { format!("{url}{sep}client_id={cid}") };
            let resp = self
                .http
                .get(&full)
                .header("Authorization", format!("OAuth {}", self.token))
                .header("Origin", "https://soundcloud.com")
                .send()
                .await?;
            let status = resp.status();
            if (status == 401 || status == 403) && attempt == 0 {
                *self.client_id.write().unwrap() = scrape_client_id(&self.http).await?;
                continue;
            }
            if !status.is_success() {
                bail!("SoundCloud HTTP {status}");
            }
            return Ok(resp.json().await?);
        }
        bail!("SoundCloud token reddedildi — tarayıcıdan yeni oauth_token al")
    }

    /// linked_partitioning ile tüm sayfaları gezer.
    async fn paginate(&self, first: String) -> Result<Vec<Value>> {
        let mut out = Vec::new();
        let mut next = Some(first);
        let mut pages = 0;
        while let Some(url) = next.take() {
            let page = self.get(&url).await?;
            out.extend(page["collection"].as_array().cloned().unwrap_or_default());
            next = page["next_href"].as_str().map(String::from);
            pages += 1;
            if pages > 200 {
                break;
            }
        }
        Ok(out)
    }

    pub async fn liked(&self) -> Result<Vec<Track>> {
        let items = self
            .paginate(format!("{API}/users/{}/track_likes?limit=200&linked_partitioning=1", self.user_id))
            .await?;
        Ok(items
            .iter()
            .filter_map(|i| {
                let mut t = to_track(&i["track"])?;
                t.added_at = parse_time(&i["created_at"]);
                Some(t)
            })
            .collect())
    }

    /// Ana sayfadaki "senin için" rafı: Daily Drops, Weekly Wave, Your Mix'ler.
    pub async fn made_for_you(&self) -> Result<Vec<PlaylistInfo>> {
        let v = self.get(&format!("{API}/mixed-selections?limit=20")).await?;
        let shelves = v["collection"].as_array().cloned().unwrap_or_default();
        Ok(shelves
            .iter()
            .filter(|sh| matches!(sh["tracking_feature_name"].as_str(), Some("made-for-you" | "your-moods")))
            .flat_map(|sh| sh["items"]["collection"].as_array().cloned().unwrap_or_default())
            .filter_map(|p| to_playlist(&p, true))
            .collect())
    }

    /// Kendi playlist'lerin ve beğendiğin playlist'ler.
    pub async fn playlists(&self) -> Result<Vec<PlaylistInfo>> {
        let items = self.paginate(format!("{API}/me/library/all?limit=200&linked_partitioning=1")).await?;
        Ok(items.iter().filter_map(|i| to_playlist(&i["playlist"], false)).collect())
    }

    /// Playlist yanıtında sadece ilk birkaç parça tam geliyor; kalanı id olarak.
    /// Eksikleri /tracks?ids= ile 50'şer tamamlıyoruz, sırayı koruyarak.
    pub async fn playlist_tracks(&self, id: &str) -> Result<Vec<Track>> {
        let pl = if id.contains("system-playlists") {
            self.get(&format!("{API}/system-playlists/{id}")).await?
        } else {
            self.get(&format!("{API}/playlists/{id}")).await?
        };
        let raw = pl["tracks"].as_array().cloned().unwrap_or_default();
        let missing: Vec<u64> = raw.iter().filter(|t| t["title"].is_null()).filter_map(|t| t["id"].as_u64()).collect();
        let mut filled: std::collections::HashMap<u64, Value> = std::collections::HashMap::new();
        for chunk in missing.chunks(50) {
            let ids = chunk.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
            if let Value::Array(arr) = self.get(&format!("{API}/tracks?ids={ids}")).await? {
                for t in arr {
                    if let Some(i) = t["id"].as_u64() {
                        filled.insert(i, t);
                    }
                }
            }
        }
        Ok(raw
            .iter()
            .filter_map(|t| match t["title"].is_null() {
                true => filled.get(&t["id"].as_u64()?).and_then(to_track),
                false => to_track(t),
            })
            .collect())
    }

    pub async fn search(&self, query: &str) -> Result<Vec<Track>> {
        let q: String = query.split_whitespace().collect::<Vec<_>>().join("%20");
        let r = self.get(&format!("{API}/search/tracks?q={q}&limit=50")).await?;
        Ok(r["collection"].as_array().map(|a| a.iter().filter_map(to_track).collect()).unwrap_or_default())
    }

    /// Parçanın tüm sesini indirir: HLS (fMP4/AAC) init + parçalar, birleşik tek tampon.
    /// Bir parça ~3–4 MB; tamamını bellekte tutmak seek'i bedava yapıyor.
    pub async fn fetch_audio(&self, track_id: &str) -> Result<Vec<u8>> {
        let t = self.get(&format!("{API}/tracks/{track_id}")).await?;
        let tcs = t["media"]["transcodings"].as_array().cloned().unwrap_or_default();
        let tc = ["aac_160k", "aac_96k"]
            .iter()
            .find_map(|p| tcs.iter().find(|x| x["preset"] == *p))
            .ok_or_else(|| anyhow!("bu parça için AAC akışı yok"))?;
        let auth = t["track_authorization"].as_str().unwrap_or("");
        let stream = self
            .get(&format!("{}?track_authorization={auth}", tc["url"].as_str().unwrap_or("")))
            .await?;
        let m3u8 = self.http.get(stream["url"].as_str().unwrap_or("")).send().await?.text().await?;

        let mut urls: Vec<String> = Vec::new();
        for line in m3u8.lines() {
            if let Some(rest) = line.strip_prefix("#EXT-X-MAP:URI=\"") {
                urls.push(rest.trim_end_matches('"').to_string());
            } else if line.starts_with("#EXT-X-KEY") && !line.contains("METHOD=NONE") {
                bail!("şifreli akış (DRM) — bu parça çalınamıyor");
            } else if !line.starts_with('#') && !line.is_empty() {
                urls.push(line.to_string());
            }
        }
        let parts: Vec<Result<Vec<u8>>> = stream::iter(urls)
            .map(|u| {
                let h = self.http.clone();
                async move { Ok(h.get(u).send().await?.error_for_status()?.bytes().await?.to_vec()) }
            })
            .buffered(6)
            .collect()
            .await;
        let mut data = Vec::new();
        for p in parts {
            data.extend(p?);
        }
        Ok(data)
    }
}
