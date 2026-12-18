//! Global arama için metin eşleştirme ve beğeni önceliği.

use std::collections::{HashMap, HashSet};

use crate::model::{ArtistRef, SearchResults, Source, Track};

/// Arama için sadeleştirilmiş metin: küçük harf, aksansız, Türkçe harfler Latin karşılığıyla
/// ("Işık" → "isik", "Beyoncé" → "beyonce"); yazarken ikisi de bulunsun.
pub(crate) fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| {
            Some(match c {
                'ı' | 'í' | 'ì' | 'î' | 'ï' => 'i',
                '\u{307}' => return None, // "İ".to_lowercase() → i + birleşik nokta
                'ş' | 'ś' | 'š' => 's',
                'ç' | 'ć' | 'č' => 'c',
                'ğ' => 'g',
                'ö' | 'ó' | 'ò' | 'ô' | 'õ' | 'ø' => 'o',
                'ü' | 'ú' | 'ù' | 'û' => 'u',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
                'ñ' => 'n',
                'ý' | 'ÿ' => 'y',
                'ž' | 'ź' | 'ż' => 'z',
                c => c,
            })
        })
        .collect()
}

// Türkçe büyük I/İ ve klavyelerin birleşik/ayrı yazdığı aksanlar aynı aramaya düşsün.
fn lowered(s: &str, dotless_i: bool) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    let mut chars = s.chars().peekable();
    let mut out = String::with_capacity(s.len());
    while let Some(c) = chars.next() {
        let dotted_i = c == 'I' && chars.peek() == Some(&'\u{307}');
        let lower = if c == 'I' && dotless_i && !dotted_i { 'ı' } else { c.to_lowercase().next().unwrap_or(c) };
        let combined = match (lower, chars.peek().copied()) {
            ('s', Some('\u{327}')) => 'ş', ('c', Some('\u{327}')) => 'ç',
            ('g', Some('\u{306}')) => 'ğ', ('o', Some('\u{308}')) => 'ö',
            ('u', Some('\u{308}')) => 'ü', ('e', Some('\u{308}')) => 'ë',
            ('a', Some('\u{308}')) => 'ä', ('i', Some('\u{308}')) => 'ï',
            ('a', Some('\u{301}')) => 'á', ('e', Some('\u{301}')) => 'é',
            ('i', Some('\u{301}')) => 'í', ('o', Some('\u{301}')) => 'ó',
            ('u', Some('\u{301}')) => 'ú', ('n', Some('\u{303}')) => 'ñ',
            ('i', Some('\u{307}')) => { chars.next(); out.push('i'); continue; }
            _ => { out.push(lower); continue; }
        };
        chars.next();
        out.push(combined);
    }
    out
}

fn alternate_turkish(s: &str, lowered_text: &str) -> Option<String> {
    (s.contains('I') && lowered_text.contains(['ç', 'ğ', 'ö', 'ş', 'ü', 'ı'])).then(|| lowered(s, true))
}

pub(crate) struct Query {
    literal: String,
    folded: String,
    turkish: Option<String>,
    allow_fold: bool,
}

impl Query {
    pub(crate) fn new(query: &str) -> Self {
        let query = query.trim();
        let literal = lowered(query, false);
        let turkish = alternate_turkish(query, &literal);
        let folded = fold(&literal);
        let allow_fold = literal == folded;
        Self { literal, folded, turkish, allow_fold }
    }

    /// Liste içi süzgeç: değer aramayı içeriyor mu (Türkçe harf yazıldıysa birebir).
    pub(crate) fn matches(&self, value: &str) -> bool {
        self.text_rank(value).is_some()
    }

    pub(crate) fn exact(&self, value: &str) -> bool {
        self.text_rank(value) == Some(0)
    }

    fn text_rank(&self, value: &str) -> Option<u8> {
        if self.literal.is_empty() {
            return None;
        }
        let rank = |s: &str, q: &str| {
            if s == q { Some(0) }
            else if s.match_indices(q).any(|(i, _)| s[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric())) { Some(1) }
            else if s.contains(q) { Some(2) }
            else { None }
        };
        let raw = value.trim();
        let value = lowered(raw, false);
        let direct = rank(&value, &self.literal);
        if direct == Some(0) {
            return direct;
        }
        let alt_value = if self.literal.contains('ı') || self.turkish.is_some() {
            alternate_turkish(raw, &value)
        } else {
            None
        };
        direct.into_iter()
            .chain(self.turkish.as_deref().and_then(|q| rank(&value, q)))
            .chain(alt_value.as_deref().and_then(|v| rank(v, self.turkish.as_deref().unwrap_or(&self.literal))))
            .chain((self.allow_fold && !value.is_ascii()).then(|| rank(&fold(&value), &self.folded).map(|n| n + 3)).flatten())
            .min()
    }

    pub(crate) fn prune(&self, results: &mut SearchResults) {
        results.artists.retain(|a| self.text_rank(&a.name).is_some());
        results.artists.sort_by_key(|a| self.text_rank(&a.name));
        let album_rank = |a: &crate::model::AlbumCard| self.text_rank(&a.name).into_iter().chain(self.text_rank(&a.artist)).min();
        results.albums.retain(|a| album_rank(a).is_some());
        results.albums.sort_by_key(album_rank);
        results.playlists.retain(|p| self.text_rank(&p.name).is_some());
        results.playlists.sort_by_key(|p| self.text_rank(&p.name));
    }

    pub(crate) fn exact_spotify_artist<'a>(&self, artists: &'a [ArtistRef], tracks: &'a [Track]) -> Option<&'a str> {
        let names_and_ids = || artists.iter().map(|a| (a.name.as_str(), a.key.as_str()))
            .chain(tracks.iter().filter(|t| t.source == Source::Spotify).flat_map(Track::artist_links))
            .filter(|(_, id)| id.starts_with("spotify:artist:"));
        fn unique<'a>(mut ids: impl Iterator<Item = &'a str>) -> Option<&'a str> {
            let first = ids.next()?;
            ids.all(|id| id == first).then_some(first)
        }
        let mut exact = names_and_ids().filter(|(name, _)| self.exact(name)).map(|(_, id)| id).peekable();
        if exact.peek().is_some() {
            return unique(exact);
        }
        if !self.allow_fold || self.folded.is_empty() {
            return None;
        }
        unique(names_and_ids().filter(|(name, _)| fold(name.trim()) == self.folded).map(|(_, id)| id))
    }

    #[cfg(test)]
    pub(crate) fn ranked_tracks(&self, candidates: Vec<Track>, liked: &[Track], saved: &[Track], artists: &[ArtistRef]) -> Vec<Track> {
        let saved: Vec<_> = saved.iter().collect();
        self.ranked_tracks_ref(&candidates, liked, &saved, artists)
    }

    pub(crate) fn ranked_tracks_ref(&self, candidates: &[Track], liked: &[Track], saved: &[&Track], artists: &[ArtistRef]) -> Vec<Track> {
        let liked_keys: HashSet<_> = liked.iter().map(Track::key).collect();
        let saved_keys: HashSet<_> = saved.iter().map(|t| t.key()).collect();
        let artist_id = self.exact_spotify_artist(artists, candidates);
        let mut seen = HashMap::new();
        let mut matches: Vec<_> = Vec::new();
        for t in liked.iter().chain(saved.iter().copied()).chain(candidates).filter(|t| t.is_loaded()) {
            let credit = t.artist_links();
            let artist_match = artist_id.is_some_and(|id| {
                t.source == Source::Spotify && credit.iter().any(|&(_, key)| key == id)
            });
            let rank = if artist_match { Some(0) } else {
                self.text_rank(&t.title).into_iter()
                    .chain(self.text_rank(&t.artist))
                    .chain(credit.iter().filter_map(|&(name, _)| self.text_rank(name)))
                    .chain(self.text_rank(&t.album).map(|n| n + 6))
                    .min()
            };
            let Some(rank) = rank else { continue };
            let key = (rank, !liked_keys.contains(&t.key()), !saved_keys.contains(&t.key()));
            let quality = (artist_match, !t.artists.is_empty(), !t.artist_id.is_empty());
            match seen.entry(t.key()) {
                std::collections::hash_map::Entry::Occupied(e) => {
                    let previous: &mut (_, _, &Track) = &mut matches[*e.get()];
                    if key < previous.0 || (key == previous.0 && quality > previous.1) {
                        *previous = (key, quality, t);
                    }
                }
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert(matches.len());
                    matches.push((key, quality, t));
                }
            }
        }
        matches.sort_by_key(|(key, _, _)| *key);
        matches.into_iter().map(|(_, _, track)| track.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, title: &str, artist: &str) -> Track {
        let mut t = Track::stub(Source::Spotify, id.into());
        t.title = title.into();
        t.artist = artist.into();
        t
    }

    #[test]
    fn sam_keeps_turkish_letters_and_includes_liked_features_first() {
        let collab = |id| {
            let mut t = track(id, "Geceler", "Diğer, ŞAM");
            t.artists = crate::model::encode_artists([("Diğer", "a"), ("ŞAM", "b")]);
            t
        };
        let liked = [collab("liked-feature"), track("liked", "Başka Parça", "Şam"),
            Track::stub(Source::Spotify, "liked-uncached".into())];
        let remote = vec![track("unrelated", "Summer", "Sam"), collab("liked-feature"),
            track("liked-uncached", "Günler", "Şam"), track("unliked", "Yeni", "Şam")];
        let got = Query::new("şam").ranked_tracks(remote, &liked, &[], &[]);
        let ids: Vec<_> = got.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["liked-feature", "liked", "liked-uncached", "unliked"]);
    }

    #[test]
    fn finds_playlist_only_and_liked_tracks_outside_provider_first_page() {
        let saved = [track("playlist-only", "Older track", "Drake")];
        let mut collaboration = track("liked", "Older collaboration", "Drake, JAY-Z");
        collaboration.artists = crate::model::encode_artists([("Drake", "a"), ("JAY-Z", "b")]);
        let liked = [collaboration];
        let remote = vec![track("a", "Recent hit", "Drake"), track("b", "Other", "Different")];
        let got = Query::new("Drake").ranked_tracks(remote, &liked, &saved, &[]);
        let ids: Vec<_> = got.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["liked", "playlist-only", "a"]);
    }

    #[test]
    fn ascii_still_finds_accented_names_but_literal_ranks_first() {
        let got = Query::new("sam").ranked_tracks(vec![track("folded", "Yeni", "Şam"), track("direct", "Other", "SAM")], &[], &[], &[]);
        let ids: Vec<_> = got.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["direct", "folded"]);
        assert!(Query::new("istanbul").exact("İstanbul"));
    }

    #[test]
    fn canonical_turkish_spelling_preserves_distinct_letters() {
        assert!(Query::new("ışık").exact("IŞIK"));
        assert!(Query::new("IŞIK").exact("Işık"));
        assert!(Query::new("billy ö").exact("BILLY Ö"));
        assert!(Query::new("şağ").exact("S\u{327}AG\u{306}"));
        assert!(Query::new("gökçe").exact("GO\u{308}KC\u{327}E"));
        assert!(Query::new("beyoncé").exact("BEYONCE\u{301}"));
        assert!(!Query::new("şam").exact("sam"));
        assert!(Query::new("dua lipa").exact("DUA LIPA"));
    }

    #[test]
    fn list_filter_keeps_s_and_sh_apart() {
        assert!(Query::new("şam").matches("Şam - Geceler"));
        assert!(!Query::new("şam").matches("Sam Smith"));
        assert!(Query::new("sam").matches("Sam Smith"));
        assert!(Query::new("sam").matches("ŞAM"));
        assert!(Query::new("ışık").matches("IŞIK"));
        assert!(!Query::new("ışık").matches("isik"));
    }

    #[test]
    fn ambiguous_names_do_not_choose_an_arbitrary_catalog() {
        let one = ArtistRef { key: "spotify:artist:one".into(), name: "Mavi".into(), image: None };
        let mut other = ArtistRef { key: "spotify:artist:two".into(), name: "MAVI".into(), image: None };
        let q = Query::new("mavi");
        assert_eq!(q.exact_spotify_artist(std::slice::from_ref(&one), &[]), Some("spotify:artist:one"));
        assert_eq!(q.exact_spotify_artist(&[one.clone(), one.clone()], &[]), Some("spotify:artist:one"));
        assert_eq!(q.exact_spotify_artist(&[one, other.clone()], &[]), None);
        other.name = "Şam".into();
        assert_eq!(Query::new("sam").exact_spotify_artist(&[other], &[]), Some("spotify:artist:two"));
    }

    #[test]
    fn finds_arbitrary_artists_beyond_first_four_hundred_saved_rows() {
        for name in ["Mabel Matiz", "Göksel", "Güneş", "J. Cole", "Rosalía", "Björk", "Kendrick Lamar", "Dua Lipa"] {
            let artist = ArtistRef { key: "spotify:artist:match".into(), name: name.into(), image: None };
            let mut liked: Vec<_> = (0..510).map(|i| track(&format!("irrelevant-{i}"), "Different", "Another")).collect();
            liked.push(track("older-like", "Older song", name));
            let mut credited = track("playlist-only", "Obscure collaboration", "Guest");
            credited.artists = crate::model::encode_artists([("Guest", "spotify:artist:guest"), (name, &artist.key)]);
            let mut stale = track("duplicate", name, "Another");
            stale.album = "Incorrect old album".into();
            liked.push(stale);
            let mut richer = credited.clone();
            richer.id = "duplicate".into();
            let saved = [&credited];
            let result = Query::new(name).ranked_tracks_ref(&[richer], &liked, &saved, &[artist]);
            assert_eq!(result.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["older-like", "duplicate", "playlist-only"], "{name}");
            assert!(result[1].artist_links().iter().any(|(n, _)| *n == name), "{name}");
        }
    }

}
