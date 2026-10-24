//! SoundCloud: web uygulamasının kendi API'si (api-v2) ve HLS akışının native çözümü.
//!
//! Kimlik: tarayıcı oturumundaki `oauth_token`. ayar dizinindeki `soundcloud.json` yoksa
//! sc-likes-bot'un kaydettiği token kullanılır. `client_id` gizli değil, soundcloud.com'un
//! JS paketlerinde duruyor; bayatlayınca (401/403) yeniden kazınır.

use std::{sync::RwLock, time::Duration};

use anyhow::{Result, anyhow, bail};
use futures::{StreamExt, stream};
use serde_json::Value;

use crate::model::{PlaylistInfo, Source, Track};

const API: &str = "https://api-v2.soundcloud.com";
const UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

pub struct SoundCloud {
    http: reqwest::Client,
    token: String,
    client_id: RwLock<String>,
    user_id: u64,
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
        let mut sc = Self { http, token, client_id: RwLock::new(client_id), user_id: 0 };
        let me = sc.get(&format!("{API}/me")).await?;
        sc.user_id = me["id"].as_u64().ok_or_else(|| anyhow!("/me yanıtı beklenmedik"))?;
        Ok(sc)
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
        Ok(items.iter().filter_map(|i| to_track(&i["track"])).collect())
    }

    /// Kendi playlist'lerin ve beğendiğin playlist'ler.
    pub async fn playlists(&self) -> Result<Vec<PlaylistInfo>> {
        let items = self.paginate(format!("{API}/me/library/all?limit=200&linked_partitioning=1")).await?;
        Ok(items
            .iter()
            .filter_map(|i| {
                let p = &i["playlist"];
                Some(PlaylistInfo {
                    source: Source::SoundCloud,
                    id: p["id"].as_u64()?.to_string(),
                    name: p["title"].as_str()?.to_string(),
                })
            })
            .collect())
    }

    /// Playlist yanıtında sadece ilk birkaç parça tam geliyor; kalanı id olarak.
    /// Eksikleri /tracks?ids= ile 50'şer tamamlıyoruz, sırayı koruyarak.
    pub async fn playlist_tracks(&self, id: &str) -> Result<Vec<Track>> {
        let pl = self.get(&format!("{API}/playlists/{id}")).await?;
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
