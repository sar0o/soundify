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

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Soundify")
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).expect("ikon"))
            .with_inner_size([1180.0, 740.0])
            .with_min_inner_size([760.0, 480.0]),
        ..Default::default()
    };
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
