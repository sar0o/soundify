//! Sesten söz eklentisi: whisper.cpp'li yardımcı program. Uygulama bunu yalnız söz yazarken
//! çalıştırır; model belleği (~1 GB) uygulamada değil burada, iş bitince bırakılır.
//!
//! `soundify-sesten <ses dosyası>`: SoundCloud verisini (parçalı MP4/AAC) çözer, yazıya döker.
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
        let t = soundify::transcribe::transcribe(&pcm, "", |p| eprintln!("%{p}"), Arc::new(AtomicBool::new(false)))?;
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
