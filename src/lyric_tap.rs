//! Zamansız sözleri elle zamanlama: hesabın saf kısmı (arayüzü `ui/pages/lyrics.rs`).
//!
//! Kullanıcı her satırın **başladığı** an basar. Bastığı an çalma konumu, sesin o satırı
//! söylediği andan iki gecikme kadar ileridedir:
//! - **Ses çıkışı**: çalma konumu sesin karta verildiği yeri gösterir; ses kartının kuyruğu ve
//!   aygıtın kendi gecikmesi (Bluetooth kulaklıkta 150–250 ms) boşalana dek duyulmaz.
//! - **Tepki**: satırı duyup basmak ~0,25–0,3 sn sürer (beklenen bir başlangıçta).
//!
//! İkisi her dokunuştan düşülür; kalan bireysel fark gözden geçirmede bütün zamanları birlikte
//! kaydıran ±1 sn'lik ince ayarla giderilir. Zamanlar hiçbir adımda sıfırın altına inmez ve
//! satır sırası bozulmaz (bir satır öncekinden önce başlayamaz).

/// Satırın başladığını duyup basmaya kadar geçen ortalama süre (ms).
pub const REACTION_MS: u64 = 280;
/// Gözden geçirmedeki kaymanın sınırı (± ms) ve adımı.
pub const SHIFT_MAX_MS: i64 = 1_000;
pub const SHIFT_STEP_MS: i64 = 50;
/// Çıkış gecikmesi ölçümüne güvenilen üst sınır (ms): bunun üstü ölçüm hatası sayılır.
pub const OUTPUT_MAX_MS: u64 = 800;

/// Dokunuşun şarkıdaki anı: çalma konumundan sesin duyulana dek gecikmesi (`output_ms`) ve
/// tepki süresi düşülür.
pub fn tap_at(pos_ms: u64, output_ms: u64) -> u64 {
    pos_ms.saturating_sub(output_ms.min(OUTPUT_MAX_MS) + REACTION_MS)
}

/// Kaymayı ±`SHIFT_MAX_MS` içinde tut ve `SHIFT_STEP_MS` adımına oturt.
pub fn clamp_shift(ms: i64) -> i64 {
    let s = ms.clamp(-SHIFT_MAX_MS, SHIFT_MAX_MS);
    ((s as f64 / SHIFT_STEP_MS as f64).round() as i64 * SHIFT_STEP_MS).clamp(-SHIFT_MAX_MS, SHIFT_MAX_MS)
}

/// Bütün satır zamanlarına kayma: sıfırın altına inmez, sıra bozulmaz.
pub fn shifted(times: &[u64], shift_ms: i64) -> Vec<u64> {
    let mut prev = 0u64;
    times
        .iter()
        .map(|&t| {
            let v = ((t as i64).saturating_add(shift_ms).max(0) as u64).max(prev);
            prev = v;
            v
        })
        .collect()
}

/// Elle işaretlenen anlardan bütün satırların zamanı: boş satırlar sonrakine, işaretlenmeyen son
/// satırlar ortalama aralıkla (parça sonunu geçmeden) yayılır. Geride kalan bir işaret (yanlış
/// basış) öncekine eşitlenir. İkiden az işaret varsa `None`.
pub fn finish(marks: &[Option<u64>], dur: u64) -> Option<Vec<u64>> {
    let known: Vec<(usize, u64)> = marks.iter().enumerate().filter_map(|(i, m)| m.map(|m| (i, m))).collect();
    if known.len() < 2 {
        return None;
    }
    let (first, last) = (known[0], known[known.len() - 1]);
    // İşaretli satırlar arasındaki ortalama süre (boş satırlar süre sayılmaz).
    let gap = (last.1.saturating_sub(first.1) / (known.len() - 1) as u64).max(1_000);
    let end = if dur > 0 { dur } else { u64::MAX };
    let mut out = vec![0u64; marks.len()];
    let mut prev = 0u64;
    for i in 0..marks.len() {
        let t = match marks[i] {
            Some(m) => m,
            None if i > last.0 => (last.1 + gap * (i - last.0) as u64).min(end.saturating_sub(500)),
            // Boş ya da atlanan satır: sonraki işaretli satırın anı (yoksa öncekininki).
            None => marks[i..].iter().flatten().next().copied().unwrap_or(prev),
        };
        let t = t.max(prev);
        out[i] = t;
        prev = t;
    }
    Some(out)
}

/// `pos` anında söylenen satır (`times` satır başları, artan): başlamış son satır. `keep`
/// sayılmayan satırları (boş satırlar) atlar.
pub fn line_at(times: &[u64], pos: u64, keep: impl Fn(usize) -> bool) -> Option<usize> {
    (0..times.len()).rev().find(|&i| times[i] <= pos && keep(i))
}

/// Saniye, Türkçe yazımla ve işaretli: "+0,15", "−0,30", "0,00".
pub fn fmt_secs(ms: i64) -> String {
    let sign = match ms.signum() {
        1 => "+",
        -1 => "−",
        _ => "",
    };
    let a = ms.unsigned_abs();
    format!("{sign}{},{:02}", a / 1000, (a % 1000) / 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tap_subtracts_output_and_reaction_never_negative() {
        assert_eq!(tap_at(10_000, 120), 10_000 - 120 - REACTION_MS);
        assert_eq!(tap_at(10_000, 0), 10_000 - REACTION_MS);
        assert_eq!(tap_at(200, 120), 0, "şarkının başında sıfırın altına inmez");
        // Saçma ölçüm (saniyelerce gecikme) sınırlanır.
        assert_eq!(tap_at(30_000, 9_000), 30_000 - OUTPUT_MAX_MS - REACTION_MS);
    }

    #[test]
    fn shift_is_clamped_and_stepped() {
        assert_eq!(clamp_shift(0), 0);
        assert_eq!(clamp_shift(50), 50);
        assert_eq!(clamp_shift(-1_050), -1_000);
        assert_eq!(clamp_shift(5_000), 1_000);
        assert_eq!(clamp_shift(74), 50);
        assert_eq!(clamp_shift(76), 100);
        for ms in (-1_500..=1_500).step_by(7) {
            let s = clamp_shift(ms);
            assert!(s.abs() <= SHIFT_MAX_MS && s % SHIFT_STEP_MS == 0, "{ms} → {s}");
        }
    }

    #[test]
    fn shifted_times_stay_non_negative_and_ordered() {
        let t = [100, 400, 5_000, 9_000];
        assert_eq!(shifted(&t, 250), vec![350, 650, 5_250, 9_250]);
        assert_eq!(shifted(&t, -300), vec![0, 100, 4_700, 8_700], "sıfırın altı sıfır");
        assert_eq!(shifted(&t, -1_000), vec![0, 0, 4_000, 8_000]);
        // Sırası bozuk girdi (yanlış basış) düzelir: hiçbir satır öncekinden önce başlamaz.
        assert_eq!(shifted(&[3_000, 2_000, 4_000], 0), vec![3_000, 3_000, 4_000]);
        for s in [-1_000, -50, 0, 50, 1_000] {
            let out = shifted(&t, s);
            assert!(out.windows(2).all(|w| w[0] <= w[1]), "{s}: {out:?}");
        }
    }

    #[test]
    fn tapped_marks_become_line_times() {
        // Satırlar: boş giriş, üç işaretli, boş ara, işaretlenmemiş son iki satır.
        let marks = [None, Some(5_000), Some(9_000), None, Some(13_000), None, None];
        let t = finish(&marks, 30_000).unwrap();
        assert_eq!(&t[..5], &[5_000, 5_000, 9_000, 13_000, 13_000]);
        // Son iki satır ortalama aralıkla (4 sn).
        assert_eq!(&t[5..], &[17_000, 21_000]);
        assert!(finish(&[Some(1_000), None, None], 30_000).is_none(), "tek işaret yetmez");
        // Geride kalan işaret sırayı bozmaz.
        let t = finish(&[Some(4_000), Some(3_500), Some(8_000)], 0).unwrap();
        assert_eq!(t, vec![4_000, 4_000, 8_000]);
    }

    #[test]
    fn current_line_skips_blank_lines() {
        let times = [1_000, 4_000, 4_000, 8_000];
        let text = ["a", "b", "", "c"];
        let keep = |i: usize| !text[i].is_empty();
        assert_eq!(line_at(&times, 500, keep), None, "giriş");
        assert_eq!(line_at(&times, 1_000, keep), Some(0));
        assert_eq!(line_at(&times, 5_000, keep), Some(1), "boş satır atlanır");
        assert_eq!(line_at(&times, 9_000, keep), Some(3));
    }

    #[test]
    fn seconds_are_written_the_turkish_way() {
        assert_eq!(fmt_secs(0), "0,00");
        assert_eq!(fmt_secs(150), "+0,15");
        assert_eq!(fmt_secs(-300), "−0,30");
        assert_eq!(fmt_secs(1_000), "+1,00");
    }
}
