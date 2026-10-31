// 1. Diller: `locales/<kod>/*.toml` dosyaları dil başına tek dosyada birleştirilir ve dil
//    listesi üretilir (`src/i18n.rs` derleme anında gömer). Yeni dil = yeni klasör.
// 2. Windows için derlenirken exe dosyasına uygulama ikonunu ve sürüm bilgisini gömer (Mac'ten
//    çapraz derlemede de: hedef derleme anında okunur).
fn main() {
    println!("cargo:rerun-if-changed=assets/soundify.ico");
    println!("cargo:rerun-if-changed=locales");
    locales();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/soundify.ico");
        res.set("ProductName", "Soundify");
        res.set("FileDescription", "Soundify");
        res.compile().expect("Windows kaynakları derlenemedi");
    }
}

fn locales() {
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let mut langs: Vec<_> = std::fs::read_dir("locales").map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default();
    langs.sort();
    let mut code = String::from("/// (dil kodu, birleştirilmiş toml metni) — build.rs üretir.\npub static SOURCES: &[(&str, &str)] = &[\n");
    for dir in langs {
        let lang = dir.file_name().unwrap().to_string_lossy().to_string();
        println!("cargo:rerun-if-changed={}", dir.display());
        let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "toml")).collect();
        files.sort();
        let mut text = String::new();
        for f in files {
            println!("cargo:rerun-if-changed={}", f.display());
            text.push_str(&std::fs::read_to_string(&f).unwrap());
            text.push('\n');
        }
        let path = out.join(format!("{lang}.toml"));
        std::fs::write(&path, text).unwrap();
        code.push_str(&format!("    ({lang:?}, include_str!({:?})),\n", path.display().to_string()));
    }
    code.push_str("];\n");
    std::fs::write(out.join("diller.rs"), code).unwrap();
}
