//! Çalan parçanın kapağından tema malzemesi üretir: bulanık küçük bir arka plan ve renk paleti.
//!
//! Cam malzemesi bu bulanık görüntüyü panelin ekrandaki konumuna göre örnekleyerek "buzlu cam"
//! taklidi yapar (egui'de gerçek arka plan bulanıklığı yok). Küçük tutuyoruz: 64×64 RGBA = 16 KB.

use std::sync::Arc;

use image::{GenericImageView, imageops::FilterType};

pub const SIZE: u32 = 64;

#[derive(Clone)]
pub struct Backdrop {
    /// Her yeni kapakta artar; arayüz dokuyu ancak değişince yeniden yükler.
    pub generation: u64,
    pub size: [usize; 2],
    pub rgba: Arc<Vec<u8>>,
    pub average: [u8; 3],
    /// Kapağın en canlı rengi; koyu zeminde okunacak kadar aydınlatılmış.
    pub vibrant: [u8; 3],
}

/// Görüntü baytlarını (JPEG/PNG) çözer ve arka planı üretir.
pub fn analyze(bytes: &[u8], generation: u64) -> Option<Backdrop> {
    let img = image::load_from_memory(bytes).ok()?;
    let small = img.resize_exact(SIZE, SIZE, FilterType::Triangle);
    let blurred = image::imageops::blur(&small.to_rgba8(), 5.0);
    let (average, vibrant) = palette(&img.resize_exact(24, 24, FilterType::Triangle));
    Some(Backdrop {
        generation,
        size: [SIZE as usize, SIZE as usize],
        rgba: Arc::new(blurred.into_raw()),
        average,
        vibrant,
    })
}

/// Ortalama renk ve "canlı" renk: doygunluğu yüksek, ne çok koyu ne çok açık piksellerin
/// en iyi onda birinin ortalaması.
fn palette(img: &image::DynamicImage) -> ([u8; 3], [u8; 3]) {
    let mut sum = [0u64; 3];
    let mut scored: Vec<(f32, [u8; 3])> = Vec::new();
    for (_, _, p) in img.pixels() {
        let [r, g, b, _] = p.0;
        sum[0] += r as u64;
        sum[1] += g as u64;
        sum[2] += b as u64;
        let (mx, mn) = (r.max(g).max(b) as f32 / 255.0, r.min(g).min(b) as f32 / 255.0);
        let sat = if mx > 0.0 { (mx - mn) / mx } else { 0.0 };
        // Parlaklığı orta bölgede olanları ödüllendir.
        let light = 1.0 - ((mx - 0.65).abs() / 0.65).min(1.0);
        scored.push((sat * 0.75 + light * 0.25, [r, g, b]));
    }
    let n = scored.len().max(1) as u64;
    let average = [(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8];
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let top = &scored[..(scored.len() / 10).max(1)];
    let mut v = [0u32; 3];
    for (_, c) in top {
        for i in 0..3 {
            v[i] += c[i] as u32;
        }
    }
    let k = top.len() as u32;
    let mut vibrant = [(v[0] / k) as u8, (v[1] / k) as u8, (v[2] / k) as u8];
    // Koyu zeminde vurgu olarak okunabilsin: en parlak kanal en az ~170 olsun.
    let mx = *vibrant.iter().max().unwrap() as f32;
    if mx > 0.0 && mx < 170.0 {
        let f = 170.0 / mx;
        vibrant = vibrant.map(|c| (c as f32 * f).min(255.0) as u8);
    }
    (average, vibrant)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    fn png(f: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let img = ImageBuffer::from_fn(100, 100, |x, y| Rgba(f(x, y)));
        let mut out = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    #[test]
    fn vibrant_prefers_saturated_over_gray() {
        // Çoğu gri, bir köşesi canlı kırmızı.
        let bytes = png(|x, y| if x < 30 && y < 30 { [230, 30, 40, 255] } else { [120, 120, 120, 255] });
        let b = analyze(&bytes, 1).unwrap();
        assert!(b.vibrant[0] > 180 && b.vibrant[1] < 90, "canlı renk kırmızı olmalı: {:?}", b.vibrant);
        assert!(b.average[0] > b.average[2], "ortalama kırmızıya kaymalı");
        assert_eq!(b.rgba.len(), (SIZE * SIZE * 4) as usize);
    }

    #[test]
    fn dark_covers_get_a_readable_accent() {
        let bytes = png(|x, _| if x < 50 { [10, 20, 60, 255] } else { [5, 5, 5, 255] });
        let b = analyze(&bytes, 1).unwrap();
        assert!(*b.vibrant.iter().max().unwrap() >= 165, "koyu kapakta vurgu aydınlatılmalı: {:?}", b.vibrant);
    }

    #[test]
    fn garbage_is_rejected() {
        assert!(analyze(b"kapak degil", 1).is_none());
    }
}
