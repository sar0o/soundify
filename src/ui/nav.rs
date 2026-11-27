//! Sayfalar arası gezinme: geçerli sayfa + geri/ileri yığınları (tarayıcı gibi).

use crate::model::ListId;

#[derive(Debug, Clone, PartialEq)]
pub enum Route {
    Home,
    Search,
    /// Göz at: Spotify kategorileri, SoundCloud listeleri ve rafları.
    Browse,
    /// Spotify göz at kategorisi ("spotify:page:…").
    Category(String),
    /// İstasyonlar: sık dinlenen sanatçı ve parçalardan radyolar.
    Radio,
    /// Podcast'ler: bölümlerin, takip edilenler, arama.
    Podcasts,
    /// Tüm playlist'ler (Soundify, Spotify, SoundCloud).
    Library,
    List(ListId),
    /// Servislerin sana özel ürettiği listeler (daylist, Daily Drops…).
    MadeForYou,
    /// Takip ettiğin sanatçıların yeni yayınları.
    NewReleases,
    /// Kütüphanendeki albümler.
    Albums,
    /// Albüm anahtarı: "spotify:album:…", kütüphane anahtarı ("ad|sanatçı") ya da
    /// "parca:spotify:track:…" (albümü parçadan çözülür).
    Album(String),
    Artists,
    /// Sanatçı anahtarı (`Track::artist_key`).
    Artist(String),
    /// Sanatçının bütün yayınları.
    Discography(String),
    NowPlaying,
    Queue,
    Stats,
    /// Kendi profilin: iki servisteki hesap, playlist'ler, takip, dinleme özeti.
    Profile,
    Settings,
}

impl Route {
    /// Günlük ve kare ölçeri için kısa ad.
    pub fn label(&self) -> &'static str {
        match self {
            Route::Home => "ana",
            Route::Search => "arama",
            Route::Browse => "göz at",
            Route::Category(_) => "kategori",
            Route::Radio => "radyo",
            Route::Podcasts => "podcast",
            Route::Library => "kütüphane",
            Route::List(_) => "liste",
            Route::MadeForYou => "sana özel",
            Route::NewReleases => "yenilikler",
            Route::Albums => "albümler",
            Route::Album(_) => "albüm",
            Route::Artists => "sanatçılar",
            Route::Artist(_) => "sanatçı",
            Route::Discography(_) => "diskografi",
            Route::NowPlaying => "şimdi çalıyor",
            Route::Queue => "kuyruk",
            Route::Stats => "istatistik",
            Route::Profile => "profil",
            Route::Settings => "ayarlar",
        }
    }
}

pub struct Nav {
    pub cur: Route,
    back: Vec<Route>,
    fwd: Vec<Route>,
}

impl Nav {
    pub fn new(start: Route) -> Self {
        Self { cur: start, back: Vec::new(), fwd: Vec::new() }
    }

    /// Yeni sayfaya git; aynı sayfaya tekrar gitmek geçmişe eklenmez.
    pub fn go(&mut self, r: Route) {
        if r != self.cur {
            self.back.push(std::mem::replace(&mut self.cur, r));
            self.fwd.clear();
        }
    }

    pub fn back(&mut self) -> bool {
        match self.back.pop() {
            Some(r) => {
                self.fwd.push(std::mem::replace(&mut self.cur, r));
                true
            }
            None => false,
        }
    }

    pub fn forward(&mut self) -> bool {
        match self.fwd.pop() {
            Some(r) => {
                self.back.push(std::mem::replace(&mut self.cur, r));
                true
            }
            None => false,
        }
    }

    /// Geriye doğru ilk kök sayfa (telefonda hangi sekmeden gelindiği): yoksa `None`.
    pub fn root_of(&self, is_root: impl Fn(&Route) -> bool) -> Option<&Route> {
        std::iter::once(&self.cur).chain(self.back.iter().rev()).find(|r| is_root(r))
    }

    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_forward(&self) -> bool {
        !self.fwd.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_forward_like_a_browser() {
        let mut n = Nav::new(Route::Home);
        n.go(Route::Library);
        n.go(Route::Stats);
        n.go(Route::Stats);
        assert!(n.back());
        assert_eq!(n.cur, Route::Library);
        assert!(n.forward());
        assert_eq!(n.cur, Route::Stats);
        n.back();
        n.go(Route::Settings);
        assert!(!n.can_forward(), "yeni sayfa ileri geçmişini siler");
        n.back();
        n.back();
        assert_eq!(n.cur, Route::Home);
        assert!(!n.back());
    }
}
