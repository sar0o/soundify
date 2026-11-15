//! Spotify'ın GraphQL kapısı ("pathfinder"). Masaüstü uygulamasının arama, göz at ve sanatçı
//! sayfaları buradan geliyor. Sorgular metin olarak değil "persisted query" hash'iyle gider;
//! hash'ler kurulu Spotify'ın arayüz paketinden (`xpui.spa`) okundu ve sürümüyle burada duruyor.
//! Spotify güncellenip bir hash geçersiz olursa istek hata döner, çağıran taraf yedeğe düşer.

use anyhow::{Result, bail};
use librespot::core::session::Session;
use serde_json::{Value, json};

const URL: &str = "https://api-partner.spotify.com/pathfinder/v2/query";
/// Hash'lerin okunduğu masaüstü sürümü (istek başlığında da gider).
pub const APP_VERSION: &str = "1.2.95.453";

pub struct Query {
    pub name: &'static str,
    pub hash: &'static str,
}

pub const SEARCH_DESKTOP: Query = Query { name: "searchDesktop", hash: "db61238974d27839a136c9dc02bfdbe3fab7635f21cf85976ebff9a1ee281345" };
pub const BROWSE_ALL: Query = Query { name: "browseAll", hash: "dbd8b55e09a58afc52eab438bc228ba28fd72ac2f2148c6c26354980e4579001" };
pub const BROWSE_PAGE: Query = Query { name: "browsePage", hash: "f5c4e6d668f5716464a231c1cc8b22c1cbf6ad68b09929fd7de813a30581298b" };
pub const ARTIST_OVERVIEW: Query = Query { name: "queryArtistOverview", hash: "1ac33ddab5d39a3a9c27802774e6d78b9405cc188c6f75aed007df2a32737c72" };
// Masaüstü 1.3.5.3058 paketinden: bütün yayınlar (sayfalı, `order: DATE_DESC`) ve kullanıcının
// en çok dinledikleri (`sortBy: AFFINITY`, `timeRange: SHORT_TERM | MEDIUM_TERM | LONG_TERM`).
pub const DISCOGRAPHY_ALL: Query = Query { name: "queryArtistDiscographyAll", hash: "5e07d323febb57b4a56a42abbf781490e58764aa45feb6e3dc0591564fc56599" };
/// Parçanın künyesi: rol gruplarına göre katkıda bulunanlar ve plak şirketi.
pub const TRACK_CREDITS: Query = Query { name: "queryTrackCreditsGroupedModal", hash: "f135fb9be58a72d041ab5d214d817021a272405d883860468e2627afb01a3ca9" };
/// Podcast araması (masaüstü 1.3.x paketinden).
pub const SEARCH_PODCASTS: Query = Query { name: "searchPodcasts", hash: "0195d9f61b43606d490bca64c3456e3593528cea6cc05c7e822c7c42beed0f4e" };
pub const USER_TOP_CONTENT: Query = Query { name: "userTopContent", hash: "49ee15704de4a7fdeac65a02db20604aa11e46f02e809c55d9a89f6db9754356" };

/// Tek sorgu. Kimlik librespot oturumundan: login5 erişim token'ı + istemci token'ı.
pub async fn query(session: &Session, http: &reqwest::Client, q: &Query, variables: Value) -> Result<Value> {
    let token = session.login5().auth_token().await?.access_token;
    let client_token = session.spclient().client_token().await?;
    let body = json!({
        "variables": variables,
        "operationName": q.name,
        "extensions": { "persistedQuery": { "version": 1, "sha256Hash": q.hash } },
    });
    // Spotify yoğunken (429) ya da geçici sunucu hatasında kısa bekleyip iki kez daha denenir:
    // sanatçı sayfaları bazen hiç gelmiyordu.
    let mut tries = 0;
    let resp = loop {
        let resp = http
            .post(URL)
            .bearer_auth(&token)
            .header("client-token", &client_token)
            .header("app-platform", if cfg!(target_os = "macos") { "OSX" } else { "Win32" })
            .header("spotify-app-version", APP_VERSION)
            .header("accept", "application/json")
            .json(&body)
            .send()
            .await?;
        let st = resp.status();
        if tries < 2 && (st.as_u16() == 429 || st.is_server_error()) {
            tries += 1;
            let wait = resp.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse::<u64>().ok()).unwrap_or(2).min(6);
            log::info!("pathfinder {} HTTP {st}: {wait} sn sonra yeniden", q.name);
            tokio::time::sleep(std::time::Duration::from_secs(wait.max(1) * tries)).await;
            continue;
        }
        break resp;
    };
    let status = resp.status();
    let v: Value = resp.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        bail!("pathfinder {} HTTP {status}", q.name);
    }
    // GraphQL hataları 200 ile gelir; veri hiç yoksa hata say.
    if v["data"].is_null() {
        let msg = v["errors"][0]["message"].as_str().unwrap_or(t!("spotify.pf_veri_yok"));
        bail!("pathfinder {}: {msg}", q.name);
    }
    Ok(v)
}
