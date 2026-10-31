//! Sanatçı fotoğrafları (büyük oynatıcının "sanatçı" zemini için): Spotify galerisine ek olarak
//! TheAudioDB'nin geniş "fanart" görselleri ve Deezer'ın büyük portresi. İkisi de anahtarsız,
//! herkese açık uç noktalar; yalnız sanatçının adı gönderilir.

use serde_json::Value;

/// Ada göre sanatçı fotoğrafları (geniş olanlar önce). Bulunamazsa boş.
pub async fn artist_photos(http: &reqwest::Client, name: &str) -> Vec<String> {
    let (a, b) = tokio::join!(audiodb(http, name), deezer(http, name));
    let mut out: Vec<String> = a.into_iter().chain(b).collect();
    out.dedup();
    out
}

fn same(a: &str, b: &str) -> bool {
    let n = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    n(a) == n(b)
}

async fn audiodb(http: &reqwest::Client, name: &str) -> Vec<String> {
    let Ok(url) = reqwest::Url::parse_with_params("https://www.theaudiodb.com/api/v1/json/2/search.php", &[("s", name)]) else { return Vec::new() };
    let Ok(r) = http.get(url).send().await else { return Vec::new() };
    let Ok(v) = r.json::<Value>().await else { return Vec::new() };
    let Some(a) = v["artists"].as_array().and_then(|a| a.iter().find(|a| a["strArtist"].as_str().is_some_and(|n| same(n, name)))) else { return Vec::new() };
    ["strArtistFanart", "strArtistFanart2", "strArtistFanart3", "strArtistFanart4", "strArtistWideThumb", "strArtistThumb"]
        .iter()
        .filter_map(|k| a[*k].as_str().filter(|u| u.starts_with("http")).map(str::to_string))
        .collect()
}

async fn deezer(http: &reqwest::Client, name: &str) -> Vec<String> {
    let Ok(url) = reqwest::Url::parse_with_params("https://api.deezer.com/search/artist", &[("q", name), ("limit", "3")]) else { return Vec::new() };
    let Ok(r) = http.get(url).send().await else { return Vec::new() };
    let Ok(v) = r.json::<Value>().await else { return Vec::new() };
    v["data"]
        .as_array()
        .and_then(|d| d.iter().find(|a| a["name"].as_str().is_some_and(|n| same(n, name))))
        .and_then(|a| a["picture_xl"].as_str())
        // Deezer'ın fotoğrafsız sanatçılar için verdiği boş görsel.
        .filter(|u| !u.contains("/artist//"))
        .map(|u| vec![u.to_string()])
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_loosely() {
        assert!(same("Young Thug", "young thug"));
        assert!(same("A$AP Rocky", "A$AP ROCKY"));
        assert!(!same("Future", "Future Islands"));
    }
}
