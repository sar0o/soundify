//! Kadran: istasyonlar kendi dinleme geçmişinden kurulur.
//!
//! Servisin benzerlik verisiyle kurulan istasyonlar `radyo` sayfasında (bkz. `ui/pages/radio.rs`);
//! buradakiler bambaşka: hepsi yerel, hepsi senin geçmişin. Spotify'ın sana söyleyemeyeceği şey,
//! SoundCloud'daki sızıntılarla aynı listede durması.
//!
//! İki aile:
//! - **Dönem**: parçayı ilk duyduğun ana göre — "üç yıl önce bugünlerde", "2019 keşiflerin".
//! - **Sahne**: SoundCloud'un kendi dünyası — kayıt dışı yüklemeler, remiksler.
//!
//! Radyonun kuralı: az ve karakterli istasyon. Sekiz zayıf istasyon, üç güçlüden kötüdür — bu
//! yüzden her istasyonun en az `MIN` parçası olmak zorunda ve kadrana en çok `MAX` istasyon çıkar.

use std::collections::HashMap;

use chrono::{DateTime, Datelike, Local, TimeZone};

use crate::model::Track;

/// Bir istasyonun kadrana çıkması için gereken en az parça.
const MIN: usize = 8;
/// Kadranda en çok kaç istasyon.
const MAX: usize = 5;
/// İstasyon başına en çok parça (kuyruk şişmesin).
const CAP: usize = 80;

/// Dinlediğin bir parça: kaç kez çaldın, ilk ve son ne zaman (ms).
#[derive(Debug, Clone)]
pub struct Listened {
    pub track: Track,
    pub plays: u32,
    pub first: i64,
    pub last: i64,
}

/// Kadrandaki bir istasyon.
#[derive(Debug, Clone)]
pub struct Station {
    /// Kalıcı kimlik ("yil:2019"); kadran hangi istasyonun seçili olduğunu bununla hatırlar.
    pub id: String,
    pub name: String,
    /// Adın altındaki kısa tanım.
    pub line: String,
    pub tracks: Vec<Track>,
}

fn at(ms: i64) -> Option<DateTime<Local>> {
    Local.timestamp_millis_opt(ms).single()
}

/// Yılın kaçıncı günü olduğuna göre iki anın "yılın aynı zamanı" olup olmadığı (yıl başında
/// dönerek: 31 Aralık ile 2 Ocak dört gün arayla sayılır).
fn near_in_year(a: &DateTime<Local>, b: &DateTime<Local>, days: i64) -> bool {
    let (x, y) = (a.ordinal() as i64, b.ordinal() as i64);
    let d = (x - y).abs();
    d.min(365 - d) <= days
}

fn station(id: impl Into<String>, name: impl Into<String>, line: impl Into<String>, mut tracks: Vec<Track>) -> Option<Station> {
    if tracks.len() < MIN {
        return None;
    }
    tracks.truncate(CAP);
    Some(Station { id: id.into(), name: name.into(), line: line.into(), tracks })
}

/// En çok çaldığın önce; eşitlikte en son çaldığın önce (kararlı sıra: testler ve önbellek).
fn by_weight(pool: &[&Listened]) -> Vec<Track> {
    let mut v: Vec<&&Listened> = pool.iter().collect();
    v.sort_by(|a, b| b.plays.cmp(&a.plays).then(b.last.cmp(&a.last)).then(a.track.id.cmp(&b.track.id)));
    v.into_iter().map(|l| l.track.clone()).collect()
}

/// Başlıkta geçen sahne işaretleri (SoundCloud yüklemelerinin dili).
fn marked(title: &str, words: &[&str]) -> bool {
    let t = title.to_lowercase();
    words.iter().any(|w| t.contains(w))
}

/// Kadranı kur. `now_ms` "şimdi"; sıralama kadrandaki sıradır (ilki en çarpıcı olan).
pub fn build(now_ms: i64, pool: &[Listened]) -> Vec<Station> {
    let Some(now) = at(now_ms) else { return Vec::new() };
    let loaded: Vec<&Listened> = pool.iter().filter(|l| l.track.is_loaded()).collect();
    let mut out: Vec<Station> = Vec::new();

    // ---- Yıldönümü: geçmiş bir yılın bu günlerinde tanıştıkların ----
    // Yılı en çok parçası olan kazanır; birden çok yıl varsa yalnız biri kadrana çıkar, yoksa
    // kadran aynı fikrin kopyalarıyla dolar.
    let mut by_year: HashMap<i32, Vec<&Listened>> = HashMap::new();
    for l in &loaded {
        if let Some(f) = at(l.first)
            && f.year() < now.year()
            && near_in_year(&f, &now, 10)
        {
            by_year.entry(f.year()).or_default().push(l);
        }
    }
    if let Some((year, group)) = by_year.iter().max_by_key(|(y, g)| (g.len(), **y)) {
        let n = now.year() - year;
        if let Some(s) = station(format!("yildonumu:{year}"), t!("kadran.yil_once", n = n), t!("kadran.yil_once_alt"), by_weight(group)) {
            out.push(s);
        }
    }

    // ---- Sahne: SoundCloud'un kendi dünyası ----
    //
    // Kayıt dışı yüklemeyi başlıktaki "[Unreleased]" işaretinden tanımak işe yaramaz: kütüphane
    // yüklenirken `attribution` bu ekleri gürültü sayıp başlıktan siliyor. Geriye kalan — ve
    // aslında daha doğru olan — işaret `uploader`: parçayı sanatçının kendisi değil bir arşiv ya
    // da hayran hesabı yüklediyse dolu olur. Sızıntı sahnesinin tanımı tam olarak budur.
    let sc = |l: &&Listened| l.track.source == crate::model::Source::SoundCloud;
    let leaks: Vec<&Listened> = loaded.iter().filter(|l| sc(l) && (!l.track.uploader.is_empty() || marked(&l.track.title, &["unreleased", "snippet", "unmastered", "leak"]))).copied().collect();
    if let Some(s) = station("sahne:kayitdisi", t!("kadran.kayit_disi"), t!("kadran.kayit_disi_alt"), by_weight(&leaks)) {
        out.push(s);
    }
    // Remiks adı şarkının adının parçası, başlıkta kalıyor; burada işaret okumak doğru.
    let rmx: Vec<&Listened> = loaded.iter().filter(|l| sc(l) && marked(&l.track.title, &["remix", "flip", "bootleg", "mashup", "vip mix"])).copied().collect();
    if let Some(s) = station("sahne:remiks", t!("kadran.remiksler"), t!("kadran.remiksler_alt"), by_weight(&rmx)) {
        out.push(s);
    }

    // ---- Keşif yılları: o yıl ilk kez duyduklarin ----
    let mut years: HashMap<i32, Vec<&Listened>> = HashMap::new();
    for l in &loaded {
        if let Some(f) = at(l.first) {
            years.entry(f.year()).or_default().push(l);
        }
    }
    let mut ys: Vec<(i32, Vec<&Listened>)> = years.into_iter().filter(|(y, g)| g.len() >= MIN && *y != now.year()).collect();
    // Çok parçalı yıl önce; eşitlikte yeni yıl önce.
    ys.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(b.0.cmp(&a.0)));
    for (y, g) in ys.into_iter().take(2) {
        if out.iter().any(|s| s.id == format!("yildonumu:{y}")) {
            continue;
        }
        if let Some(s) = station(format!("yil:{y}"), t!("kadran.yil_kesifleri", yil = y), t!("kadran.yil_kesifleri_alt"), by_weight(&g)) {
            out.push(s);
        }
    }

    // ---- Her zaman bir istasyon kalsın: en çok çaldıkların ----
    if out.len() < MAX
        && let Some(s) = station("en-cok", t!("kadran.en_cok"), t!("kadran.en_cok_alt"), by_weight(&loaded))
    {
        out.push(s);
    }

    out.truncate(MAX);
    out
}

/// DJ: çalan parça hakkında kendi verinden doğru bir cümle. En çarpıcı olan seçilir; söylenecek
/// ilginç bir şey yoksa `None` (DJ boş konuşmaz).
pub fn dj_line(now_ms: i64, l: &Listened) -> Option<String> {
    let day = 86_400_000i64;
    let gap_days = (now_ms - l.last) / day;
    // Uzun aradan sonra dönen parça: en iyi cümle.
    if gap_days >= 120 && l.plays >= 2 {
        let months = gap_days / 30;
        return Some(if months >= 12 { t!("kadran.dj_yil_sonra", n = months / 12) } else { t!("kadran.dj_ay_sonra", n = months) });
    }
    // Çok çaldığın parça.
    if l.plays >= 10 {
        return Some(t!("kadran.dj_kez", n = l.plays));
    }
    // Eski tanışıklık.
    if let Some(f) = at(l.first)
        && let Some(n) = at(now_ms)
        && n.year() - f.year() >= 1
    {
        return Some(t!("kadran.dj_ilk", yil = f.year()));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Source;

    fn t(id: &str, title: &str, src: Source) -> Track {
        Track {
            source: src,
            id: id.into(),
            title: title.into(),
            artist: "Sanatçı".into(),
            duration_ms: 180_000,
            artwork: None,
            album: String::new(),
            added_at: None,
            artist_id: String::new(),
            artists: String::new(),
            uploader: String::new(),
        }
    }

    fn l(id: &str, title: &str, src: Source, plays: u32, first: i64, last: i64) -> Listened {
        Listened { track: t(id, title, src), plays, first, last }
    }

    fn ms(y: i32, m: u32, d: u32) -> i64 {
        Local.with_ymd_and_hms(y, m, d, 12, 0, 0).single().unwrap().timestamp_millis()
    }

    /// Zayıf bir grup (eşiğin altında) kadrana çıkmaz: az ve güçlü istasyon kuralı.
    #[test]
    fn a_thin_group_never_becomes_a_station() {
        let pool: Vec<Listened> = (0..MIN - 1)
            .map(|i| {
                let mut x = l(&format!("s{i}"), "X", Source::SoundCloud, 3, ms(2024, 3, 1), ms(2024, 3, 2));
                x.track.uploader = "ARŞİV\u{1f}sc-user:1".into();
                x
            })
            .collect();
        let st = build(ms(2026, 11, 28), &pool);
        assert!(!st.iter().any(|s| s.id == "sahne:kayitdisi"), "{:?}", st.iter().map(|s| &s.id).collect::<Vec<_>>());
    }

    /// Yıldönümü: yılın aynı zamanında tanıştıkların ayrı bir istasyon olur.
    #[test]
    fn tracks_met_this_time_of_year_make_the_anniversary_station() {
        let mut pool: Vec<Listened> = (0..10).map(|i| l(&format!("a{i}"), "Eski", Source::Spotify, 2, ms(2023, 11, 25), ms(2023, 12, 1))).collect();
        // Yılın başka zamanı: yıldönümüne girmemeli.
        pool.extend((0..10).map(|i| l(&format!("b{i}"), "Yaz", Source::Spotify, 2, ms(2023, 6, 20), ms(2023, 7, 1))));
        let st = build(ms(2026, 11, 28), &pool);
        let a = st.iter().find(|s| s.id == "yildonumu:2023").expect("yıldönümü istasyonu");
        assert_eq!(a.tracks.len(), 10, "yalnız kasım parçaları");
        assert!(a.tracks.iter().all(|t| t.title == "Eski"));
        assert!(a.name.contains('3'), "üç yıl önce: {}", a.name);
        assert_eq!(a.tracks[0].title, "Eski");
    }

    /// Yılbaşında dönme: 31 Aralık ile 2 Ocak yakın sayılır.
    #[test]
    fn the_year_wraps_around_new_year() {
        let dec = Local.with_ymd_and_hms(2023, 12, 31, 12, 0, 0).single().unwrap();
        let jan = Local.with_ymd_and_hms(2026, 1, 2, 12, 0, 0).single().unwrap();
        assert!(near_in_year(&dec, &jan, 10));
        let jul = Local.with_ymd_and_hms(2026, 7, 1, 12, 0, 0).single().unwrap();
        assert!(!near_in_year(&dec, &jul, 10));
    }

    /// Sahne istasyonları yalnız SoundCloud'dan ve işaretli başlıklardan kurulur.
    #[test]
    fn scene_stations_read_the_titles() {
        // Gerçekte başlıktaki işaret silinmiş olur; sahneyi yükleyen hesap belli eder.
        let mut pool: Vec<Listened> = (0..9)
            .map(|i| {
                let mut x = l(&format!("u{i}"), "Stunna", Source::SoundCloud, 1, ms(2025, 2, 1), ms(2025, 2, 2));
                x.track.uploader = "THUGGERSHARDDRIVE\u{1f}sc-user:1".into();
                x
            })
            .collect();
        pool.extend((0..9).map(|i| l(&format!("r{i}"), "Song (Nick León Remix)", Source::SoundCloud, 1, ms(2025, 2, 1), ms(2025, 2, 2))));
        // Spotify'daki aynı işaretli başlık sahneye girmez.
        pool.extend((0..9).map(|i| l(&format!("sp{i}"), "Whatever (Remix)", Source::Spotify, 1, ms(2025, 2, 1), ms(2025, 2, 2))));
        let st = build(ms(2026, 11, 28), &pool);
        let leaks = st.iter().find(|s| s.id == "sahne:kayitdisi").expect("kayıt dışı");
        let rmx = st.iter().find(|s| s.id == "sahne:remiks").expect("remiksler");
        assert_eq!(leaks.tracks.len(), 9);
        assert!(rmx.tracks.iter().all(|t| t.source == Source::SoundCloud), "Spotify remiksi sahneye girmemeli");
    }

    /// Kadran taşmaz ve aynı yıl iki kez çıkmaz.
    #[test]
    fn the_dial_stays_short_and_never_repeats_a_year() {
        let mut pool = Vec::new();
        for (y, n) in [(2019, 20), (2020, 20), (2021, 20), (2022, 20), (2023, 20)] {
            pool.extend((0..n).map(|i| l(&format!("{y}-{i}"), "Parça", Source::Spotify, 1, ms(y, 11, 26), ms(y, 11, 27))));
        }
        let st = build(ms(2026, 11, 28), &pool);
        assert!(st.len() <= MAX, "{} istasyon", st.len());
        let mut ids: Vec<&str> = st.iter().map(|s| s.id.as_str()).collect();
        ids.sort_unstable();
        let n = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), n, "yinelenen istasyon");
        // Yıldönümü olan yıl, ayrıca "keşif yılı" olarak tekrarlanmaz.
        assert!(!st.iter().any(|s| s.id == "yil:2023") || !st.iter().any(|s| s.id == "yildonumu:2023"));
    }

    /// DJ yalnız söyleyecek bir şey varken konuşur.
    #[test]
    fn the_dj_speaks_only_when_there_is_something_to_say() {
        let now = ms(2026, 11, 28);
        // Dün keşfedilmiş, bir kez çalınmış: söylenecek bir şey yok.
        assert_eq!(dj_line(now, &l("x", "Yeni", Source::Spotify, 1, ms(2026, 11, 27), ms(2026, 11, 27))), None);
        // Uzun aradan sonra dönen.
        let back = dj_line(now, &l("x", "Eski", Source::Spotify, 4, ms(2021, 1, 1), ms(2024, 1, 1))).expect("ara cümlesi");
        assert!(back.contains('2'), "iki yıl sonra: {back}");
        // Çok çalınan.
        let many = dj_line(now, &l("x", "Sık", Source::Spotify, 47, ms(2026, 10, 1), now)).expect("sayı cümlesi");
        assert!(many.contains("47"), "{many}");
        // Eski tanışıklık.
        let old = dj_line(now, &l("x", "Tanıdık", Source::Spotify, 3, ms(2022, 5, 1), now)).expect("yıl cümlesi");
        assert!(old.contains("2022"), "{old}");
    }
}
