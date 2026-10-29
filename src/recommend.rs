//! Öneri motoru: "benzer parça" bulmanın kalbi. Rastgele değil; her aday birkaç bağımsız
//! sinyalden puan alır, sonra çeşitlilik için yeniden sıralanır.
//!
//! **Sinyaller**
//! - *Servis benzerliği*: Spotify radyosu ("inspired by") ve SoundCloud "fans also like"
//!   listelerindeki sıra. Birden çok tohumun listesinde geçen aday daha güçlü.
//! - *Sanatçı ağı*: tohum sanatçının kendisi ve benzer sanatçıları (sıraları yakınlık), o
//!   sanatçıların popüler parçalarındaki sırası.
//! - *Senin alışkanlıkların*: sevdiğin sanatçılara yakınlık (beğeni + dinleme), dinleme
//!   oturumlarında tohumdan sonra çaldığın parçalar (geçişler), kısa dinleyip geçtiklerin
//!   (atlama) ve "bunu önerme" dediklerin.
//! - *Uyum*: bir aday hem servis listesinde hem sanatçı ağında çıkıyorsa ek puan.
//!
//! **Çeşitlilik (MMR):** puanı yüksek ama seçilmişlere çok benzeyen (aynı sanatçı, aynı albüm)
//! aday geri düşer; aynı parçanın sürümleri (remix, sped up, slowed…) tek sayılır.

use std::collections::{HashMap, HashSet};

use crate::model::{Source, Track};

/// Bir aday ve hangi kaynaklardan, nasıl geldiği.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub track: Track,
    /// Servis benzerlik listelerindeki en iyi sırası (0 en benzer).
    pub radio_rank: Option<usize>,
    /// Kaç tohumun servis listesinde geçtiği.
    pub radio_hits: u8,
    /// Sanatçı ağındaki yakınlık (tohum sanatçısı 1.0; benzerler sırasıyla azalır).
    pub artist_sim: f32,
    /// Sanatçının popüler parçaları arasındaki sırası (sanatçı ağından gelenlerde).
    pub top_rank: Option<usize>,
}

impl Candidate {
    pub fn radio(track: Track, rank: usize) -> Self {
        Self { track, radio_rank: Some(rank), radio_hits: 1, artist_sim: 0.0, top_rank: None }
    }

    pub fn artist(track: Track, sim: f32, top_rank: usize) -> Self {
        Self { track, radio_rank: None, radio_hits: 0, artist_sim: sim, top_rank: Some(top_rank) }
    }
}

/// Kullanıcının dinleme profili (yerel geçmiş + kütüphane).
#[derive(Debug, Clone, Default)]
pub struct Profile {
    /// Sanatçı anahtarı → yakınlık (0..1; beğeni ve dinleme sayısından, log ölçekli).
    pub affinity: HashMap<String, f32>,
    /// Beğenilen parçalar (`Track::like_key`).
    pub liked: HashSet<String>,
    /// Sanatçı anahtarı → atlama oranı (0..1; 30 sn'den kısa dinlenen çalmaların payı).
    pub skip_rate: HashMap<String, f32>,
    /// Kısa dinlenip geçilen parçalar ve "bunu önerme" dediklerin (`like_key`).
    pub skipped: HashSet<String>,
    pub hidden: HashSet<String>,
    /// Oturum içi geçişler: (önceki like_key, sonraki like_key) → kaç kez.
    pub transitions: HashMap<(String, String), u32>,
}

/// Ne için öneriliyor: ağırlıklar buna göre değişir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Parça/sanatçı radyosu: dengeli; bildiklerin de gelir ama baskın değil.
    Radio,
    /// Keşif (playlist önerileri, "yeni bul"): kütüphanendekiler geri düşer.
    Discover,
    /// Günlük karışım: tanıdık sanatçılar öne çıkar.
    Mix,
}

/// Adayın puanı. Tohumlar puanlamada geçişler için kullanılır.
pub fn score(c: &Candidate, seeds: &[Track], p: &Profile, mode: Mode) -> f32 {
    let key = c.track.like_key();
    let artist = artist_key(&c.track);
    let radio = c.radio_rank.map_or(0.0, |r| 1.0 / (1.0 + r as f32 / 8.0)) * (1.0 + 0.3 * (c.radio_hits.saturating_sub(1)) as f32).min(1.8);
    let net = if c.artist_sim > 0.0 { c.artist_sim * c.top_rank.map_or(0.6, |r| (1.0 / (1.0 + r as f32 / 4.0)).max(0.25)) } else { 0.0 };
    let affinity = p.affinity.get(&artist).copied().unwrap_or(0.0);
    let trans: u32 = seeds.iter().map(|s| p.transitions.get(&(s.like_key(), key.clone())).copied().unwrap_or(0)).sum();
    let trans = (trans as f32).ln_1p() / 3.0_f32.ln_1p().max(1e-3);
    let skip = p.skip_rate.get(&artist).copied().unwrap_or(0.0);
    let known = p.liked.contains(&key);
    let (w_aff, known_penalty) = match mode {
        Mode::Radio => (0.35, 0.12),
        Mode::Discover => (0.25, 0.9),
        Mode::Mix => (0.6, 0.0),
    };
    let mut s = 1.0 * radio + 0.85 * net + w_aff * affinity + 0.45 * trans.min(1.5) - 0.7 * skip;
    if radio > 0.0 && net > 0.0 {
        s += 0.25;
    }
    if known {
        s -= known_penalty;
    }
    if p.skipped.contains(&key) {
        s -= 0.5;
    }
    s
}

/// Aynı parçanın sürümlerini (remix, sped up, slowed, remaster, feat. farkı) tek anahtarda
/// toplar: ilk sanatçı + sadeleştirilmiş ad.
pub fn version_key(t: &Track) -> String {
    let mut title = t.title.to_lowercase();
    for cut in [" (", " [", " - "] {
        if let Some(i) = title.find(cut) {
            title.truncate(i);
        }
    }
    let title: String = title.chars().filter(|c| c.is_alphanumeric()).collect();
    let first = t.artist.split(", ").next().unwrap_or(&t.artist).to_lowercase();
    format!("{first}|{title}")
}

/// Sanatçı anahtarı (kimlik yoksa ad).
pub fn artist_key(t: &Track) -> String {
    t.artist_key()
}

/// İki parçanın benzerliği (çeşitlilik için): aynı ana sanatçı 1, ortak sanatçı 0.7,
/// aynı albüm 0.45, yoksa 0.
fn similarity(a: &Track, b: &Track) -> f32 {
    if artist_key(a) == artist_key(b) {
        return 1.0;
    }
    let names = |t: &Track| t.artist_links().into_iter().map(|(n, _)| n.to_lowercase()).collect::<HashSet<_>>();
    if !names(a).is_disjoint(&names(b)) {
        return 0.7;
    }
    if !a.album.is_empty() && a.album == b.album {
        return 0.45;
    }
    0.0
}

/// Adayları birleştir, puanla, çeşitlendir; en iyi `n` parçayı döner. Tohumlar, gizlenenler ve
/// aynı parçanın başka sürümleri elenir.
pub fn rank(cands: Vec<Candidate>, seeds: &[Track], p: &Profile, mode: Mode, n: usize) -> Vec<Track> {
    // Aynı parça birden çok kaynaktan gelebilir: sinyaller birleşir.
    let mut merged: Vec<Candidate> = Vec::new();
    let mut at: HashMap<(Source, String), usize> = HashMap::new();
    for c in cands {
        if !c.track.is_loaded() {
            continue;
        }
        match at.get(&(c.track.source, c.track.id.clone())) {
            Some(&i) => {
                let m = &mut merged[i];
                m.radio_rank = match (m.radio_rank, c.radio_rank) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
                m.radio_hits = m.radio_hits.saturating_add(c.radio_hits);
                if c.artist_sim > m.artist_sim {
                    m.artist_sim = c.artist_sim;
                    m.top_rank = c.top_rank;
                }
            }
            None => {
                at.insert((c.track.source, c.track.id.clone()), merged.len());
                merged.push(c);
            }
        }
    }
    let seed_keys: HashSet<String> = seeds.iter().map(version_key).collect();
    let seed_ids: HashSet<String> = seeds.iter().map(|t| t.like_key()).collect();
    let mut scored: Vec<(f32, Candidate)> = merged
        .into_iter()
        .filter(|c| !seed_ids.contains(&c.track.like_key()) && !p.hidden.contains(&c.track.like_key()) && !seed_keys.contains(&version_key(&c.track)))
        .map(|c| (score(&c, seeds, p, mode), c))
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    // Sürüm tekrarı: en yüksek puanlı sürüm kalır.
    let mut versions = HashSet::new();
    scored.retain(|(_, c)| versions.insert(version_key(&c.track)));
    // MMR: puan − benzerlik cezası; aynı sanatçıdan en fazla 3 parça (her 20'lik dilimde).
    const LAMBDA: f32 = 0.72;
    let mut picked: Vec<Track> = Vec::with_capacity(n);
    let mut per_artist: HashMap<String, usize> = HashMap::new();
    while picked.len() < n && !scored.is_empty() {
        let window = picked.len() / 20;
        let best = scored
            .iter()
            .enumerate()
            .filter(|(_, (_, c))| per_artist.get(&format!("{}#{window}", artist_key(&c.track))).copied().unwrap_or(0) < 3)
            .map(|(i, (s, c))| {
                let recent = picked.iter().rev().take(6);
                let sim = recent.map(|t| similarity(t, &c.track)).fold(0.0, f32::max);
                (i, LAMBDA * s - (1.0 - LAMBDA) * sim * 2.0)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let Some((i, _)) = best else { break };
        let (_, c) = scored.remove(i);
        *per_artist.entry(format!("{}#{window}", artist_key(&c.track))).or_insert(0) += 1;
        picked.push(c.track);
    }
    picked
}

/// Günlük karışım: tanıdık parçalarla yenileri harmanla (iki tanıdığa bir yeni), aynı
/// sanatçı arka arkaya gelmesin.
pub fn blend(familiar: Vec<Track>, fresh: Vec<Track>, n: usize) -> Vec<Track> {
    let mut out: Vec<Track> = Vec::with_capacity(n);
    let (mut f, mut r) = (familiar.into_iter().peekable(), fresh.into_iter().peekable());
    let mut seen = HashSet::new();
    while out.len() < n && (f.peek().is_some() || r.peek().is_some()) {
        let take_fresh = out.len() % 3 == 2 || f.peek().is_none();
        let next = if take_fresh { r.next().or_else(|| f.next()) } else { f.next().or_else(|| r.next()) };
        let Some(t) = next else { break };
        if !seen.insert(version_key(&t)) {
            continue;
        }
        // Bir öncekiyle aynı sanatçıysa bir sonrakiyle yer değiştir (varsa).
        if out.last().is_some_and(|l| artist_key(l) == artist_key(&t)) {
            let alt = if take_fresh { f.next() } else { r.next() };
            if let Some(a) = alt.filter(|a| seen.insert(version_key(a))) {
                out.push(a);
            }
        }
        out.push(t);
    }
    out.truncate(n);
    out
}

/// Sanatçıları benzerlik ağına göre kümelere ayır (günlük karışımlar). `related`: sanatçı →
/// benzer sanatçıları. En sevilen kümelenmemiş sanatçı merkez olur; kümedeki herhangi biriyle
/// doğrudan bağlı olan ya da benzerleri kümenin benzerleriyle yeterince örtüşen sanatçılar
/// kümeye girer. Tek kişilik kümeler, en az iki gerçek küme varsa atılır.
pub fn clusters(artists: &[(String, f32)], related: &HashMap<String, Vec<String>>, max_clusters: usize, max_size: usize) -> Vec<Vec<String>> {
    let mut order: Vec<&(String, f32)> = artists.iter().collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1));
    let rel = |a: &str| -> HashSet<&str> { related.get(a).map(|v| v.iter().map(String::as_str).collect()).unwrap_or_default() };
    let mut used: HashSet<&str> = HashSet::new();
    let mut out: Vec<Vec<String>> = Vec::new();
    for (center, _) in &order {
        if used.contains(center.as_str()) {
            continue;
        }
        let mut group = vec![center.clone()];
        let mut group_rel: HashSet<&str> = rel(center);
        used.insert(center);
        // Kümeye katılan yeni üyeler başkalarını da çekebilsin diye birkaç tur.
        for _ in 0..3 {
            for (other, _) in &order {
                if group.len() >= max_size || used.contains(other.as_str()) {
                    continue;
                }
                let rel_o = rel(other);
                let linked = group_rel.contains(other.as_str()) || group.iter().any(|g| rel_o.contains(g.as_str()));
                let inter = group_rel.intersection(&rel_o).count() as f32;
                let union = group_rel.union(&rel_o).count().max(1) as f32;
                if linked || inter / union >= 0.12 {
                    group.push(other.clone());
                    group_rel.extend(rel_o);
                    used.insert(other);
                }
            }
        }
        out.push(group);
    }
    if out.iter().filter(|g| g.len() >= 2).count() >= 2 {
        out.retain(|g| g.len() >= 2);
    }
    out.truncate(max_clusters);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: &str, title: &str, artist: &str) -> Track {
        Track { title: title.into(), artist: artist.into(), artist_id: format!("a:{artist}"), ..Track::stub(Source::Spotify, id.into()) }
    }

    #[test]
    fn versions_collapse() {
        assert_eq!(version_key(&t("1", "Stunna (Sped Up)", "Young Thug")), version_key(&t("2", "Stunna", "Young Thug")));
        assert_eq!(version_key(&t("1", "Song - Remastered 2011", "A")), version_key(&t("2", "Song", "A")));
        assert_ne!(version_key(&t("1", "Song", "A")), version_key(&t("2", "Song", "B")));
    }

    #[test]
    fn agreement_and_affinity_win_and_seeds_are_excluded() {
        let seed = t("s", "Tohum", "A");
        let both = Candidate { artist_sim: 0.9, top_rank: Some(0), ..Candidate::radio(t("1", "İkisinde", "B"), 3) };
        let radio_only = Candidate::radio(t("2", "Radyoda", "C"), 0);
        let again_seed = Candidate::radio(t("s", "Tohum", "A"), 0);
        let mut p = Profile::default();
        p.affinity.insert("a:D".into(), 1.0);
        let loved = Candidate::radio(t("3", "Sevdiğin", "D"), 6);
        let out = rank(vec![radio_only, both, again_seed, loved], &[seed], &p, Mode::Radio, 10);
        let ids: Vec<&str> = out.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids[0], "1", "hem radyoda hem sanatçı ağında olan önde: {ids:?}");
        assert!(!ids.contains(&"s"), "tohum tekrar önerilmez");
        assert!(ids.iter().position(|i| *i == "3").unwrap() < ids.len(), "sevilen sanatçı listede");
    }

    #[test]
    fn diversity_spreads_artists_and_skips_hurt() {
        let seed = t("s", "Tohum", "Z");
        let mut cands: Vec<Candidate> = (0..6).map(|i| Candidate::radio(t(&format!("a{i}"), &format!("A{i}"), "A"), i)).collect();
        cands.push(Candidate::radio(t("b", "B", "B"), 7));
        cands.push(Candidate::radio(t("c", "C", "C"), 8));
        let out = rank(cands.clone(), std::slice::from_ref(&seed), &Profile::default(), Mode::Radio, 5);
        let a_in_top3 = out.iter().take(3).filter(|t| t.artist == "A").count();
        assert!(a_in_top3 <= 2, "ilk üçte aynı sanatçı en fazla iki: {:?}", out.iter().map(|t| &t.id).collect::<Vec<_>>());
        let mut p = Profile::default();
        p.skip_rate.insert("a:B".into(), 1.0);
        let out = rank(cands, &[seed], &p, Mode::Radio, 8);
        assert_eq!(out.last().map(|t| t.id.as_str()), Some("b"), "hep atlanan sanatçı sona düşer");
    }

    #[test]
    fn discover_mode_prefers_new_tracks() {
        let seed = t("s", "Tohum", "Z");
        let mut p = Profile::default();
        p.liked.insert(t("k", "Bildik", "K").like_key());
        let cands = vec![Candidate::radio(t("k", "Bildik", "K"), 0), Candidate::radio(t("n", "Yeni", "N"), 2)];
        let out = rank(cands, &[seed], &p, Mode::Discover, 2);
        assert_eq!(out[0].id, "n", "keşifte kütüphanedekiler geri düşer");
    }

    #[test]
    fn blend_mixes_familiar_and_fresh() {
        let fam: Vec<Track> = (0..6).map(|i| t(&format!("f{i}"), &format!("F{i}"), &format!("F{i}"))).collect();
        let fresh: Vec<Track> = (0..6).map(|i| t(&format!("n{i}"), &format!("N{i}"), &format!("N{i}"))).collect();
        let out = blend(fam, fresh, 9);
        assert_eq!(out.len(), 9);
        assert_eq!(out.iter().filter(|t| t.id.starts_with('n')).count(), 3, "üçte bir yeni");
    }

    #[test]
    fn clusters_follow_the_artist_graph() {
        let artists: Vec<(String, f32)> = [("thug", 1.0), ("gunna", 0.9), ("adele", 0.8), ("baby", 0.7), ("sam", 0.6)].iter().map(|(a, w)| (a.to_string(), *w)).collect();
        let mut rel: HashMap<String, Vec<String>> = HashMap::new();
        rel.insert("thug".into(), vec!["gunna".into(), "baby".into()]);
        rel.insert("adele".into(), vec!["sam".into()]);
        let c = clusters(&artists, &rel, 4, 5);
        assert_eq!(c[0], ["thug", "gunna", "baby"]);
        assert_eq!(c[1], ["adele", "sam"]);
        assert_eq!(c.len(), 2, "iki gerçek küme varken tek kişilikler atılır");
        // Üyelerden birine bağlı olan da katılır (yalnız merkeze değil).
        rel.insert("gunna".into(), vec!["keef".into()]);
        let artists2: Vec<(String, f32)> = [("thug", 1.0), ("gunna", 0.9), ("keef", 0.5)].iter().map(|(a, w)| (a.to_string(), *w)).collect();
        assert_eq!(clusters(&artists2, &rel, 4, 5)[0], ["thug", "gunna", "keef"]);
    }
}
