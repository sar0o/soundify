//! Sürüm imzası (Ed25519): `scripts/release.sh` `SHA256SUMS.txt`'i bununla imzalar, uygulama
//! (`src/update.rs`) imzası tutmayan güncellemeyi kurmaz.
//!
//!   cargo run --bin imzala -- anahtar-uret   gizli anahtarı üretir, açık anahtarı yazdırır
//!   cargo run --bin imzala -- <dosya>        <dosya>.sig yazar (64 baytlık imza, onaltılık)
//!
//! Gizli anahtar: `SOUNDIFY_IMZA_ANAHTARI` ya da `~/.config/soundify-release/imza.key` (0600).
//! Kaybolursa yeni sürümler imzalanamaz ve kurulu uygulamalar kendini güncelleyemez: yedekle.

use std::path::PathBuf;

use ed25519_dalek::{Signer, SigningKey};

fn key_path() -> PathBuf {
    std::env::var_os("SOUNDIFY_IMZA_ANAHTARI")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").expect("HOME yok")).join(".config/soundify-release/imza.key"))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    s.len().is_multiple_of(2).then_some(())?;
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

fn write_secret(path: &PathBuf, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    #[cfg(unix)]
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::create_dir_all(path.parent().expect("üst klasör"))?;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    o.mode(0o600);
    o.open(path)?.write_all(text.as_bytes())
}

fn main() {
    let arg = std::env::args().nth(1).unwrap_or_else(|| {
        eprintln!("kullanım: imzala anahtar-uret | imzala <dosya>");
        std::process::exit(2)
    });
    let path = key_path();
    if arg == "anahtar-uret" {
        let mut seed = [0u8; 32];
        use std::io::Read;
        std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut seed)).expect("rastgele bayt");
        if let Err(e) = write_secret(&path, &hex(&seed)) {
            eprintln!("{}: {e} (anahtar zaten varsa üzerine yazılmaz)", path.display());
            std::process::exit(1);
        }
        let key = SigningKey::from_bytes(&seed);
        println!("gizli anahtar: {}", path.display());
        println!("açık anahtar (src/update.rs UPDATE_KEY): {}", hex(key.verifying_key().as_bytes()));
        return;
    }
    let seed: [u8; 32] = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| unhex(&s))
        .and_then(|v| v.try_into().ok())
        .unwrap_or_else(|| {
            eprintln!("gizli anahtar okunamadı: {}", path.display());
            std::process::exit(1)
        });
    let key = SigningKey::from_bytes(&seed);
    let data = std::fs::read(&arg).unwrap_or_else(|e| {
        eprintln!("{arg}: {e}");
        std::process::exit(1)
    });
    let sig = key.sign(&data);
    std::fs::write(format!("{arg}.sig"), hex(&sig.to_bytes()) + "\n").expect("imza yazılamadı");
    println!("{arg}.sig ({})", hex(key.verifying_key().as_bytes()));
}
