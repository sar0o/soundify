// Windows için derlenirken exe dosyasına uygulama ikonunu ve sürüm bilgisini gömer (Mac'ten
// çapraz derlemede de: hedef derleme anında okunur). Diğer hedeflerde bir şey yapmaz.
fn main() {
    println!("cargo:rerun-if-changed=assets/soundify.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/soundify.ico");
        res.set("ProductName", "Soundify");
        res.set("FileDescription", "Soundify");
        res.compile().expect("Windows kaynakları derlenemedi");
    }
}
