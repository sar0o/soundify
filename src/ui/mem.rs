//! Bellek profilleri: kullanıcının RAM'e ne kadar yer vereceği (kv `bellek_profili`).
//!
//! - **Hafif** (oyun oynarken arkada): az kapak bellekte, küçük çözülür, önden yükleme yok;
//!   mat cam, canlı zemin ve akışkan zemin kapalı; animasyonlar saniyede en çok 60 kare.
//! - **Dengeli** (varsayılan).
//! - **Tam**: bütün efektler, bol kapak önbelleği.
//!
//! Ölçüm (31 Ekim 2026, macOS, 1440×841 retina pencere, SoundCloud çalarken): Hafif ~215 MB
//! görünür / ~200 MB gizli; Dengeli ~250 / ~215; Tam ~250. Bunun ~92 MB'ı pencerenin ekran
//! yüzeyleri (IOSurface: işletim sisteminin, pencere var oldukça gizliyken de durur), ~30 MB'ı
//! GPU dokuları; uygulamanın kendi yığını ~40–55 MB. Bütçeler (`budget_mb`) bekçinin eşiği:
//! aşılırsa görünmeyen görseller ve sayfa önbellekleri boşaltılıp bellek sisteme geri verilir.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MemProfile {
    Light,
    Balanced,
    Full,
}

impl MemProfile {
    pub(crate) const ALL: [MemProfile; 3] = [MemProfile::Light, MemProfile::Balanced, MemProfile::Full];

    pub(crate) fn from_kv(v: Option<&str>) -> Self {
        match v {
            Some("hafif") => Self::Light,
            Some("tam") => Self::Full,
            _ => Self::Balanced,
        }
    }

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Light => "hafif",
            Self::Balanced => "dengeli",
            Self::Full => "tam",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Light => t!("uygulama.bellek_hafif"),
            Self::Balanced => t!("uygulama.bellek_dengeli"),
            Self::Full => t!("uygulama.bellek_tam"),
        }
    }

    /// Hedef bellek (MB): bekçi bunun üstünde önbellekleri boşaltır.
    ///
    /// Windows'ta ölçü Görev Yöneticisi'nin "Bellek" sütunu (özel çalışma kümesi): pencere
    /// yüzeyleri onda yok, hedef çok daha düşük (0.2.10'daki 50-60 MB).
    /// macOS'ta ayak izinin ~90 MB'ı pencere yüzeyleri ve ekran kartı sürücüsünün havuzu (her GPU
    /// ile çizen uygulamada olan, uygulamanın elinde olmayan kısım): hedef onun üstüne konur.
    /// Linux'ta ölçü sürecin kendi sayfaları (RssAnon; sistem izleyicisindeki "Bellek").
    pub(crate) fn budget_mb(self) -> u64 {
        let os = if cfg!(windows) { 0 } else if cfg!(target_os = "linux") { 1 } else { 2 };
        match (os, self) {
            (0, Self::Light) => 40,
            (0, Self::Balanced) => 55,
            (0, Self::Full) => 150,
            (1, Self::Light) => 40,
            (1, Self::Balanced) => 60,
            (1, Self::Full) => 200,
            (_, Self::Light) => 110,
            (_, Self::Balanced) => 150,
            (_, Self::Full) => 400,
        }
    }

    /// Bellekte (GPU dokusu olarak) tutulacak en fazla görsel.
    pub(crate) fn max_images(self) -> usize {
        match self {
            Self::Light => 36,
            Self::Balanced => 120,
            Self::Full => 260,
        }
    }

    /// Görülmeyen görselin bellekte kalma süresi (sn).
    pub(crate) fn image_ttl(self) -> f64 {
        match self {
            Self::Light => 6.0,
            Self::Balanced => 20.0,
            Self::Full => 90.0,
        }
    }

    /// Görsellerin en uzun kenarı (fiziksel piksel) en fazla.
    pub(crate) fn decode_cap(self) -> f32 {
        match self {
            Self::Light => 384.0,
            Self::Balanced => 1024.0,
            Self::Full => 2048.0,
        }
    }

    /// Ekranın dışında kalan (kayınca görünecek) kapaklar önceden çözülsün mü.
    pub(crate) fn prefetch(self) -> bool {
        self != Self::Light
    }

    /// Mat cam, canlı ve akışkan zemin gibi GPU/sürekli çizim isteyen efektler.
    pub(crate) fn effects(self) -> bool {
        self != Self::Light
    }

    /// egui'nin tek bir dokuya izin verdiği en uzun kenar (yazı atlası dahil).
    pub(crate) fn texture_side(self) -> usize {
        if self == Self::Light { 1024 } else { 2048 }
    }
}

/// mimalloc'un boşalan sayfalarını işletim sistemine geri ver (macOS'ta ayrıca sistem malloc'u).
pub(crate) fn release() {
    crate::heap_collect(true);
    crate::release_free_memory();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_scale_up() {
        let [l, b, f] = MemProfile::ALL;
        assert!(l.budget_mb() < b.budget_mb() && b.budget_mb() < f.budget_mb());
        assert!(l.max_images() < b.max_images() && b.max_images() < f.max_images());
        assert!(!l.effects() && b.effects());
        for p in MemProfile::ALL {
            assert_eq!(MemProfile::from_kv(Some(p.key())), p);
        }
    }
}
