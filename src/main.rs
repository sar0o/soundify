//! Pencereyi açar; asıl iş `soundify::engine` ve `soundify::ui` içinde.

// Windows'ta yayın derlemesi pencerenin arkasında boş bir konsol açmasın.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use eframe::egui;
use soundify::{audio, engine, ui};

/// Rust tarafının ayırıcısı: mimalloc. Sistem malloc'u geçici büyük ayırmaların (kapak çözme,
/// liste kurma) bıraktığı boşlukları ayak izinde tutuyordu; mimalloc boşalan sayfaları kısa
/// sürede sisteme geri veriyor ve daha az parçalanıyor.
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> eframe::Result {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,soundify=info")).init();

    // İki çalışan thread yeterli: işlerin neredeyse tamamı ağ beklemesi.
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();

    // Ses: motor uygulamanın ana mikserine bağlanır; ana mikser bir "musluk"la çıkış aygıtına.
    // Aygıt değişince yalnız musluk taşınır (bkz. audio.rs). OutputStream thread'ler arası
    // taşınamıyor; burada açıp pencereyle birlikte yaşatıyoruz.
    let (mixer, output) = audio::master();
    let stream = audio::open_stream(None).expect("ses çıkışı açılamadı");
    output.attach(stream.mixer());

    // Geliştirme: SOUNDIFY_SIZE=1711x1210 ile pencere boyu (ekran görüntüsü karşılaştırması).
    let size = std::env::var("SOUNDIFY_SIZE")
        .ok()
        .and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?])))
        .unwrap_or([1440.0, 940.0]);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Soundify")
        .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).expect("ikon"))
        .with_inner_size(size)
        .with_min_inner_size([760.0, 560.0])
        // İstatistikler: Spotify geçmişi klasörü pencereye sürüklenip bırakılır.
        .with_drag_and_drop(true);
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
            let opts = engine::Options { audio_active: Some(output.active.clone()), ..Default::default() };
            let handle = engine::start_with(&rt, mixer, Box::new(move || ctx.request_repaint()), opts);
            // Sistem kapatırken ya da `kill` ile: pencere kapanmadan da kapanış işleri yapılsın
            // (çalma kaydı, kuyruk, Spotify Connect cihazının hesaptan düşmesi).
            #[cfg(unix)]
            {
                let h = handle.clone();
                rt.spawn(async move {
                    use tokio::signal::unix::{SignalKind, signal};
                    let (Ok(mut term), Ok(mut int)) = (signal(SignalKind::terminate()), signal(SignalKind::interrupt())) else { return };
                    tokio::select! {
                        _ = term.recv() => {}
                        _ = int.recv() => {}
                    }
                    tokio::task::spawn_blocking(move || {
                        h.shutdown(std::time::Duration::from_millis(1500));
                        std::process::exit(0);
                    });
                });
            }
            let wake = cc.egui_ctx.clone();
            let audio = ui::AudioOut::new(stream, output, move || wake.request_repaint());
            Ok(Box::new(ui::App::new(cc, handle, rt, Some(audio))))
        }),
    )
}
