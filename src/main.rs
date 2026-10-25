//! Pencereyi açar; asıl iş `soundify::engine` ve `soundify::ui` içinde.

// Windows'ta yayın derlemesi pencerenin arkasında boş bir konsol açmasın.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use eframe::egui;
use soundify::{engine, ui};

fn main() -> eframe::Result {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,soundify=info")).init();

    // İki çalışan thread yeterli: işlerin neredeyse tamamı ağ beklemesi.
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();

    // SoundCloud sesi için çıkış. OutputStream thread'ler arası taşınamıyor; burada açıp
    // pencereyle birlikte yaşatıyoruz, motora sadece mixer gidiyor.
    let mut stream = rodio::OutputStreamBuilder::open_default_stream().expect("ses çıkışı açılamadı");
    stream.log_on_drop(false);
    let mixer = stream.mixer().clone();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Soundify")
        .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).expect("ikon"))
        .with_inner_size([1440.0, 940.0])
        .with_min_inner_size([1040.0, 680.0]);
    // Ayrı bir sistem başlık çubuğu yok: macOS'ta trafik ışıkları içeriğin üstünde (sol üst),
    // diğer sistemlerde çerçeve kapalı ve küçült/büyüt/kapat düğmelerini uygulama çiziyor.
    if cfg!(target_os = "macos") {
        viewport = viewport.with_fullsize_content_view(true).with_titlebar_shown(false).with_title_shown(false);
    } else {
        viewport = viewport.with_decorations(false);
    }
    // Geliştirme: ekran görüntüsü alınırken pencere arkada kalıp çizilmeden beklemesin.
    if std::env::var_os("SOUNDIFY_SHOT").is_some() {
        viewport = viewport.with_always_on_top();
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "Soundify",
        options,
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            let ctx = cc.egui_ctx.clone();
            let handle = engine::start(&rt, mixer, Box::new(move || ctx.request_repaint()));
            Ok(Box::new(ui::App::new(cc, handle, rt, stream)))
        }),
    )
}
