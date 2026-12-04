//! Pencereyi açar; asıl iş `soundify::engine` ve `soundify::ui` içinde.

// Windows'ta yayın derlemesi pencerenin arkasında boş bir konsol açmasın.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use eframe::egui;
use soundify::{audio, engine, ui};

/// Rust tarafının ayırıcısı: mimalloc. Sistem malloc'u geçici büyük ayırmaların (kapak çözme,
/// liste kurma) bıraktığı boşlukları ayak izinde tutuyordu; mimalloc boşalan sayfaları kısa
/// sürede sisteme geri veriyor ve daha az parçalanıyor. Windows'ta sistemin kendi yığını: orada
/// mimalloc (iş parçacığı başına yığınlarıyla) belleği daha çok tutuyordu.
#[cfg(not(windows))]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Günlük: terminalden açıldıysa ekrana, değilse (Finder, Başlat menüsü; Windows'ta konsol yok)
/// ayar klasöründeki `soundify.log`'a. Sorun olunca bu dosya gönderilir. Çökme de oraya yazılır.
fn init_logging() {
    use std::io::IsTerminal;
    let mut b = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,soundify=info"));
    if !std::io::stderr().is_terminal() {
        let path = soundify::config_dir().join("soundify.log");
        // Büyümesin: 2 MB'ı geçince baştan.
        let append = std::fs::metadata(&path).is_ok_and(|m| m.len() < 2 * 1024 * 1024);
        if let Ok(f) = std::fs::OpenOptions::new().create(true).append(append).write(true).truncate(!append).open(&path) {
            b.target(env_logger::Target::Pipe(Box::new(f)));
        }
    }
    b.init();
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("çökme: {info}\n{}", std::backtrace::Backtrace::force_capture());
        default(info);
    }));
}

/// Pencere açılamadıysa (örn. ekran kartı sürücüsü OpenGL vermiyor) kullanıcıya söyle: Windows'ta
/// konsol olmadığından aksi hâlde uygulama sessizce kapanır.
fn report_fatal(msg: &str) {
    log::error!("{msg}");
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let (text, title) = (wide(msg), wide(soundify::t!("motor.acilamadi")));
        // SAFETY: iki dizi de sıfırla biten UTF-16; sahipsiz ileti kutusu.
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
    }
}

/// Pencere açılamadıysa arayüz dili henüz seçmemiş olabilir: kayıtlı tercihe (yoksa sistemin
/// diline) göre seç ki hata iletisi doğru dilde çıksın.
fn pick_lang() {
    let saved = || soundify::db::Db::open(&soundify::config_dir().join("soundify.db")).ok()?.get("dil").ok().flatten();
    let pref = std::env::var("SOUNDIFY_DIL").ok().or_else(saved).unwrap_or_else(|| "sistem".into());
    soundify::i18n::set_lang(if pref == "sistem" { soundify::i18n::system_lang() } else { &pref });
}

/// Tek örnek: aynı ayar klasörüyle ikinci kez açılınca (Dock, kısayol, çift tık) yeni pencere
/// açılmaz; çalışan Soundify öne gelir. İki örnek aynı veritabanını ve Spotify Connect cihazını
/// paylaşıp birbirini bozuyordu. Ayar klasörüne göre seçilen yerel bir kapı (127.0.0.1) tutulur;
/// karşıdaki gerçekten Soundify değilse (kapı başka bir uygulamada) normal açılır.
fn single_instance() -> Option<std::net::TcpListener> {
    use std::hash::{Hash, Hasher};
    use std::io::{Read, Write};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    soundify::config_dir().hash(&mut h);
    let port = 47_000 + (h.finish() % 2_000) as u16;
    match std::net::TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => Some(l),
        Err(_) => {
            let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
            if let Ok(mut s) = std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(400)) {
                let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(800)));
                let _ = s.write_all(b"goster\n");
                let mut buf = [0u8; 8];
                if s.read_exact(&mut buf).is_ok() && &buf == b"soundify" {
                    log::info!("Soundify zaten açık; o pencere öne getirildi");
                    std::process::exit(0);
                }
            }
            None
        }
    }
}

fn main() -> eframe::Result {
    init_logging();
    let instance = single_instance();
    log::info!("Soundify {} başlıyor ({})", env!("CARGO_PKG_VERSION"), std::env::consts::OS);

    // İki çalışan thread yeterli: işlerin neredeyse tamamı ağ beklemesi.
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();

    // Ses: motor uygulamanın ana mikserine bağlanır; ana mikser bir "musluk"la çıkış aygıtına.
    // Aygıt değişince yalnız musluk taşınır (bkz. audio.rs). OutputStream thread'ler arası
    // taşınamıyor; burada açıp pencereyle birlikte yaşatıyoruz.
    // iPhone: müzik çalar ses oturumu (sessiz anahtarında ve kilit ekranında çalmaya devam).
    #[cfg(target_os = "ios")]
    {
        soundify::ios::setup_audio_session();
        soundify::ios::watch_audio_interruptions();
    }
    let (mixer, output) = audio::master();
    // Ses aygıtı yoksa (kapalı, sürücü sorunu) uygulama yine açılır; ses olmadan.
    let stream = match audio::open_stream(None) {
        Ok(s) => {
            output.attach(s.mixer());
            Some(s)
        }
        Err(e) => {
            log::error!("ses çıkışı açılamadı: {e}");
            None
        }
    };

    // Geliştirme: SOUNDIFY_SIZE=1711x1210 ile pencere boyu (ekran görüntüsü karşılaştırması).
    let size = std::env::var("SOUNDIFY_SIZE")
        .ok()
        .and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?])))
        .unwrap_or([1440.0, 940.0]);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Soundify")
        .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).expect("ikon"))
        .with_inner_size(size)
        // Masaüstünde arayüz hep masaüstü arayüzü: pencere telefon genişliğine indirilemez.
        .with_min_inner_size([820.0, 560.0])
        // İstatistikler: Spotify geçmişi klasörü pencereye sürüklenip bırakılır.
        .with_drag_and_drop(true);
    // Ayrı bir sistem başlık çubuğu yok: macOS'ta trafik ışıkları içeriğin üstünde (sol üst),
    // diğer sistemlerde çerçeve kapalı ve küçült/büyüt/kapat düğmelerini uygulama çiziyor.
    if cfg!(target_os = "macos") {
        viewport = viewport.with_fullsize_content_view(true).with_titlebar_shown(false).with_title_shown(false);
    } else {
        viewport = viewport.with_decorations(false);
    }
    // Linux: masaüstü ortamı pencereyi `soundify.desktop` ile eşleştirir (simge, görev çubuğu).
    if cfg!(target_os = "linux") {
        viewport = viewport.with_app_id("soundify");
    }
    // Geliştirme: ekran görüntüsü alınırken pencere arkada kalıp çizilmeden beklemesin.
    if std::env::var_os("SOUNDIFY_SHOT").is_some() {
        viewport = viewport.with_always_on_top();
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    // iPhone (Metal): eframe'in varsayılan WebGPU sınırlarını bazı GPU'lar (eski iPhone'lar,
    // simülatör) vermiyor ve pencere hiç açılmıyordu; cihazın kendi sınırları istenir.
    #[cfg(target_os = "ios")]
    let options = {
        use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
        let mut setup = WgpuSetupCreateNew::without_display_handle();
        setup.device_descriptor = std::sync::Arc::new(|adapter| eframe::wgpu::DeviceDescriptor { label: Some("soundify"), required_limits: adapter.limits(), ..Default::default() });
        eframe::NativeOptions { wgpu_options: WgpuConfiguration { wgpu_setup: WgpuSetup::CreateNew(setup), ..Default::default() }, ..options }
    };
    let result = eframe::run_native(
        "Soundify",
        options,
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            // İkinci açılış isteği: bu pencere öne gelir (gizliyse görünür, küçültülmüşse açılır).
            if let Some(l) = instance {
                let ctx = cc.egui_ctx.clone();
                std::thread::spawn(move || {
                    use std::io::{Read, Write};
                    for mut s in l.incoming().flatten() {
                        let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(1)));
                        let mut buf = [0u8; 7];
                        if s.read_exact(&mut buf).is_ok() && &buf == b"goster\n" {
                            let _ = s.write_all(b"soundify");
                            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                            ctx.request_repaint();
                        }
                    }
                });
            }
            let ctx = cc.egui_ctx.clone();
            let opts = engine::Options { audio_active: Some(output.active.clone()), audio_pulled: Some(output.pulled.clone()), ..Default::default() };
            let handle = engine::start_with(&rt, mixer, Box::new(move || soundify::ui::wake(&ctx)), opts);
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
            let audio = stream.map(|s| ui::AudioOut::new(s, output, move || wake.request_repaint()));
            let no_audio = audio.is_none().then(|| handle.clone());
            let app = ui::App::new(cc, handle, rt, audio);
            // Arayüz dili seçtikten sonra: bildirim seçili dilde çıksın.
            if let Some(h) = no_audio {
                h.notify(engine::ToastKind::Error, soundify::t!("motor.ses_cikisi_yok"));
            }
            Ok(Box::new(app))
        }),
    );
    if let Err(e) = &result {
        pick_lang();
        report_fatal(&soundify::t!("motor.pencere_acilamadi", e = e, yol = soundify::config_dir().join("soundify.log").display()));
    }
    result
}
