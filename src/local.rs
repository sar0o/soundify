//! Yerel dosyalar: kullanıcının seçtiği klasörlerdeki müzik (FLAC, ALAC, WAV, AIFF kayıpsız;
//! MP3, OGG, AAC/M4A da). Spotify bu hesaba kayıpsız (FLAC) dosya vermiyor, SoundCloud en fazla
//! 256 kbps AAC: gerçek kayıpsız dinleme yalnız yerel dosyalarla mümkün.
//!
//! Tarama: klasörler (alt klasörleriyle) gezilir, her dosyanın etiketleri (ad, sanatçı, albüm),
//! süresi, gömülü kapağı ve biçimi (kodek, örnekleme hızı, bit derinliği) okunur. Kapak önbellek
//! klasörüne yazılır ve `file://` adresiyle gösterilir. Çalma ve atlama doğrudan dosyadan.

use std::{
    fs::File,
    path::{Path, PathBuf},
};

use symphonia::core::{
    codecs::{CODEC_TYPE_ALAC, CODEC_TYPE_FLAC, CodecType},
    formats::FormatOptions,
    io::MediaSourceStream,
    meta::{MetadataOptions, StandardTagKey, Tag, Value},
    probe::Hint,
};

use crate::model::{Source, Track};

/// Çalınabilen uzantılar.
const EXTS: [&str; 10] = ["flac", "wav", "aif", "aiff", "m4a", "alac", "mp3", "ogg", "oga", "aac"];

/// Dosyanın biçimi (oynatıcıda gösterilir: "FLAC · 24 bit · 96 kHz").
#[derive(Debug, Clone, PartialEq)]
pub struct Quality {
    pub codec: String,
    pub lossless: bool,
    pub bits: Option<u32>,
    pub rate: Option<u32>,
}

impl Quality {
    pub fn label(&self) -> String {
        let mut parts = vec![self.codec.clone()];
        if let Some(b) = self.bits {
            parts.push(format!("{b} bit"));
        }
        if let Some(r) = self.rate {
            let khz = r as f32 / 1000.0;
            parts.push(if (khz - khz.round()).abs() < 0.05 { format!("{khz:.0} kHz") } else { format!("{khz:.1} kHz") });
        }
        parts.join(" · ")
    }
}

/// Çalınabilen bir müzik dosyası mı (uzantıdan).
pub fn is_audio(p: &Path) -> bool {
    p.extension().and_then(|x| x.to_str()).is_some_and(|x| EXTS.contains(&x.to_lowercase().as_str()))
}

/// Klasörlerdeki bütün müzik dosyaları (en derin 8 alt klasör; gizli klasörler atlanır).
pub fn files(dirs: &[PathBuf]) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let hidden = p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.'));
            if hidden {
                continue;
            }
            if p.is_dir() {
                if depth < 8 {
                    walk(&p, depth + 1, out);
                }
            } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| EXTS.contains(&x.to_lowercase().as_str())) {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    for d in dirs {
        walk(d, 0, &mut out);
    }
    out.sort();
    out.dedup();
    out
}

/// Bir dosyanın parçası ve biçimi. Etiket yoksa ad dosya adından ("Sanatçı - Ad.flac").
/// Dönen üçüncü eleman: dosyanın içine gömülü şarkı sözü etiketi (USLT/LYRICS), varsa.
pub fn read(path: &Path, art_dir: &Path) -> Option<(Track, Quality, Option<String>)> {
    let file = File::open(path).ok()?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|x| x.to_str()) {
        hint.with_extension(ext);
    }
    let mut probed = symphonia::default::get_probe().format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default()).ok()?;
    let mut tags: Vec<Tag> = Vec::new();
    let mut cover: Option<(Vec<u8>, String)> = None;
    let mut take = |rev: &symphonia::core::meta::MetadataRevision| {
        tags.extend(rev.tags().iter().cloned());
        if cover.is_none()
            && let Some(v) = rev.visuals().first()
        {
            cover = Some((v.data.to_vec(), v.media_type.clone()));
        }
    };
    if let Some(m) = probed.metadata.get()
        && let Some(rev) = m.current()
    {
        take(rev);
    }
    if let Some(rev) = probed.format.metadata().current() {
        take(rev);
    }
    let track = probed.format.default_track()?;
    let p = &track.codec_params;
    let rate = p.sample_rate;
    let duration_ms = match (p.n_frames, rate) {
        (Some(n), Some(r)) if r > 0 => n * 1000 / r as u64,
        _ => 0,
    };
    let quality = Quality { codec: codec_name(p.codec, path), lossless: is_lossless(p.codec, path), bits: p.bits_per_sample.or(p.bits_per_coded_sample).filter(|b| *b > 0), rate };
    let tag = |k: StandardTagKey| {
        tags.iter().find(|t| t.std_key == Some(k)).map(|t| match &t.value {
            Value::String(s) => s.trim().to_string(),
            v => v.to_string(),
        })
    };
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
    let (file_artist, file_title) = match stem.split_once(" - ") {
        Some((a, t)) => (a.trim().to_string(), t.trim().to_string()),
        None => (String::new(), stem.clone()),
    };
    let title = tag(StandardTagKey::TrackTitle).filter(|s| !s.is_empty()).unwrap_or(file_title);
    let artist = tag(StandardTagKey::Artist).or_else(|| tag(StandardTagKey::AlbumArtist)).filter(|s| !s.is_empty()).unwrap_or(file_artist);
    let album = tag(StandardTagKey::Album).unwrap_or_default();
    let artwork = cover.and_then(|(data, mime)| save_cover(art_dir, path, &data, &mime)).or_else(|| folder_cover(path));
    let t = Track {
        source: Source::Local,
        id: path.to_string_lossy().into_owned(),
        title,
        artist,
        duration_ms,
        artwork,
        album,
        added_at: None,
        artist_id: String::new(),
        artists: String::new(),
        uploader: String::new(),
    };
    let lyrics = tag(StandardTagKey::Lyrics).filter(|s| !s.trim().is_empty());
    Some((t, quality, lyrics))
}

/// Klasörlerdeki her şeyi oku.
pub fn scan(dirs: &[PathBuf], art_dir: &Path) -> Vec<(Track, Quality, Option<String>)> {
    let _ = std::fs::create_dir_all(art_dir);
    files(dirs).iter().filter_map(|p| read(p, art_dir)).collect()
}

fn codec_name(c: CodecType, path: &Path) -> String {
    use symphonia::core::codecs::*;
    match c {
        CODEC_TYPE_FLAC => "FLAC".into(),
        CODEC_TYPE_ALAC => "ALAC".into(),
        CODEC_TYPE_MP3 => "MP3".into(),
        CODEC_TYPE_AAC => "AAC".into(),
        CODEC_TYPE_VORBIS => "Vorbis".into(),
        CODEC_TYPE_OPUS => "Opus".into(),
        _ if is_pcm(c) => if path.extension().is_some_and(|x| x.to_string_lossy().to_lowercase().starts_with("aif")) { "AIFF".into() } else { "WAV".into() },
        _ => path.extension().map(|x| x.to_string_lossy().to_uppercase()).unwrap_or_default(),
    }
}

fn is_pcm(c: CodecType) -> bool {
    use symphonia::core::codecs::*;
    [
        CODEC_TYPE_PCM_S16LE,
        CODEC_TYPE_PCM_S24LE,
        CODEC_TYPE_PCM_S32LE,
        CODEC_TYPE_PCM_S16BE,
        CODEC_TYPE_PCM_S24BE,
        CODEC_TYPE_PCM_S32BE,
        CODEC_TYPE_PCM_F32LE,
        CODEC_TYPE_PCM_F64LE,
        CODEC_TYPE_PCM_F32BE,
        CODEC_TYPE_PCM_F64BE,
        CODEC_TYPE_PCM_U8,
        CODEC_TYPE_PCM_S8,
    ]
    .contains(&c)
}

fn is_lossless(c: CodecType, path: &Path) -> bool {
    c == CODEC_TYPE_FLAC || c == CODEC_TYPE_ALAC || is_pcm(c) || path.extension().is_some_and(|x| x.eq_ignore_ascii_case("flac"))
}

/// Gömülü kapağı önbelleğe yaz (dosya yolunun özetiyle adlandırılır; varsa yeniden yazılmaz).
fn save_cover(dir: &Path, track: &Path, data: &[u8], mime: &str) -> Option<String> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    track.hash(&mut h);
    let ext = if mime.contains("png") { "png" } else { "jpg" };
    let path = dir.join(format!("{:016x}.{ext}", h.finish()));
    if !path.exists() {
        std::fs::write(&path, data).ok()?;
    }
    Some(format!("file://{}", path.display()))
}

/// Gömülü kapak yoksa klasördeki "cover.jpg" / "folder.jpg".
fn folder_cover(track: &Path) -> Option<String> {
    let dir = track.parent()?;
    ["cover.jpg", "cover.png", "folder.jpg", "folder.png", "Cover.jpg", "Folder.jpg", "front.jpg"]
        .iter()
        .map(|n| dir.join(n))
        .find(|p| p.exists())
        .map(|p| format!("file://{}", p.display()))
}

/// Dosyadan `start_ms`'den çalan ses (atlama: çözücünün kendisi, olmazsa baştan atlayarak).
pub fn sink(mixer: &rodio::mixer::Mixer, path: &str, start_ms: u64) -> Result<rodio::Sink, String> {
    use rodio::Source as _;
    let open = || -> Result<rodio::Decoder<std::io::BufReader<File>>, String> {
        let f = File::open(path).map_err(|e| e.to_string())?;
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        let mut b = rodio::Decoder::builder().with_data(std::io::BufReader::new(f)).with_byte_len(len).with_seekable(true);
        if let Some(ext) = Path::new(path).extension().and_then(|x| x.to_str()) {
            b = b.with_hint(ext);
        }
        b.build().map_err(|e| e.to_string())
    };
    let sink = rodio::Sink::connect_new(mixer);
    let mut src = open()?;
    if start_ms > 0 {
        let at = std::time::Duration::from_millis(start_ms);
        if src.try_seek(at).is_err() {
            sink.append(open()?.skip_duration(at));
            return Ok(sink);
        }
    }
    sink.append(src);
    Ok(sink)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_labels_read_naturally() {
        let q = Quality { codec: "FLAC".into(), lossless: true, bits: Some(24), rate: Some(96_000) };
        assert_eq!(q.label(), "FLAC · 24 bit · 96 kHz");
        let q = Quality { codec: "FLAC".into(), lossless: true, bits: Some(16), rate: Some(44_100) };
        assert_eq!(q.label(), "FLAC · 16 bit · 44.1 kHz");
    }

    #[test]
    fn wav_file_is_read_with_name_from_filename() {
        // 0,5 sn 16 bit 44,1 kHz sessizlik.
        let dir = std::env::temp_dir().join(format!("soundify-yerel-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Biri - Deneme Parçası.wav");
        let frames = 22_050u32;
        let mut w = Vec::new();
        let data_len = frames * 2;
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + data_len).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&44_100u32.to_le_bytes());
        w.extend_from_slice(&88_200u32.to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&data_len.to_le_bytes());
        w.resize(w.len() + data_len as usize, 0);
        std::fs::write(&path, w).unwrap();
        let found = scan(std::slice::from_ref(&dir), &dir.join("kapak"));
        assert_eq!(found.len(), 1);
        let (t, q, _) = &found[0];
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.duration_ms), ("Deneme Parçası", "Biri", 500));
        assert!(q.lossless);
        assert_eq!(q.label(), "WAV · 16 bit · 44.1 kHz");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
