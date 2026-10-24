// Windows'ta exe dosyasına uygulama ikonunu gömer. Diğer platformlarda bir şey yapmaz.
fn main() {
    println!("cargo:rerun-if-changed=assets/soundify.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/soundify.ico");
        res.compile().expect("Windows kaynakları derlenemedi");
    }
}
