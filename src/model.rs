//! İki servisin ortak dili: arayüz ve kuyruk sadece bu türleri tanır.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    Spotify,
    SoundCloud,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Spotify => "Spotify",
            Source::SoundCloud => "SoundCloud",
        }
    }
}

/// Tek bir parça. Spotify'da `id` bir `spotify:track:…` URI'si, SoundCloud'da sayısal parça id'si.
///
/// Spotify beğenileri binlerce URI olarak geliyor; başlık/sanatçı ancak satır
/// ekrana girince çekiliyor. O yüzden `title` boşsa "henüz yüklenmedi" demek.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Track {
    pub source: Source,
    pub id: String,
    pub title: String,
    pub artist: String,
    pub duration_ms: u64,
    pub artwork: Option<String>,
}

impl Track {
    pub fn stub(source: Source, id: String) -> Self {
        Self { source, id, title: String::new(), artist: String::new(), duration_ms: 0, artwork: None }
    }

    pub fn is_loaded(&self) -> bool {
        !self.title.is_empty()
    }

    /// Kuyruk ve listelerde aynı parçayı tanımak için.
    pub fn key(&self) -> (Source, &str) {
        (self.source, &self.id)
    }
}

/// Kenar çubuğundaki bir giriş: beğeniler, bir playlist ya da arama sonucu.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ListId {
    Liked(Source),
    Playlist(Source, String),
    Search,
    /// Soundify'ın kendi (karışık) playlist'i; veritabanı kimliği.
    Local(i64),
    /// Yerel geçmişten: son çalınanlar ve en çok dinlenenler.
    Recent,
    Top,
}

#[derive(Debug, Clone)]
pub struct PlaylistInfo {
    pub source: Source,
    pub id: String,
    pub name: String,
}

pub fn fmt_duration(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}
