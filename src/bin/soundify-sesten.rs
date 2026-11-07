//! Sesten söz eklentisi: whisper.cpp'li yardımcı program. Uygulama bunu yalnız söz yazarken
//! çalıştırır; model belleği (~1 GB) uygulamada değil burada, iş bitince bırakılır.
//!
//! `soundify-sesten <ses dosyası> [--model <dosya>] [--sozler <dosya>]`: SoundCloud verisini (parçalı MP4/AAC) çözer, yazıya döker.
//! Standart hataya ilerleme ("%N"), standart çıkışa döküm (JSON). Hata: çıkış kodu 1, mesaj
//! standart hatada.

use std::sync::{Arc, atomic::AtomicBool};

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("kullanım: soundify-sesten <ses dosyası>");
        std::process::exit(2);
    };
    let run = || -> anyhow::Result<String> {
        let data = std::fs::read(&path)?;
        let pcm = soundify::transcribe::pcm16k(&data).ok_or_else(|| anyhow::anyhow!("ses çözülemedi"))?;
        // Bilinen sözler (varsa): `--sozler <dosya>` (JSON `transcribe::Guide`); dinleme onlara göre.
        let args: Vec<String> = std::env::args().collect();
        let guide: Option<soundify::transcribe::Guide> = args.iter().position(|a| a == "--sozler").and_then(|i| args.get(i + 1)).and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok());
        // Model: `--model <dosya>`, yoksa kurulu olan (sözler biliniyorsa hafif).
        let model = args.iter().position(|a| a == "--model").and_then(|i| args.get(i + 1)).map(std::path::PathBuf::from).or_else(|| soundify::transcribe::pick(guide.is_some())).ok_or_else(|| anyhow::anyhow!("model inmemiş"))?;
        let t = soundify::transcribe::transcribe(&model, &pcm, guide.as_ref(), |p| eprintln!("%{p}"), Arc::new(AtomicBool::new(false)))?;
        Ok(serde_json::to_string(&t)?)
    };
    match run() {
        Ok(json) => println!("{json}"),
        Err(e) => {
            eprintln!("hata: {e:#}");
            std::process::exit(1);
        }
    }
}
