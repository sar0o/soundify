//! Arayüz testleri: gerçek `App`, başsız (egui_kittest), çevrimdışı motor ve bellek içi
//! veritabanı. Düğmeleri AccessKit adlarıyla bulup tıklar, sonucu uygulama durumundan ve
//! veritabanından okur. Gerçek ayarlara, token'lara ve ağa dokunmaz.

use std::{sync::Arc, time::Duration};

use eframe::egui::{self, Key, Modifiers, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

use super::{App, Route};
use crate::{
    db::Db,
    engine::{self, ToastKind},
    model::{ListId, Source, Track},
};

fn track(i: usize) -> Track {
    Track {
        title: format!("Parça {i}"),
        artist: format!("Sanatçı {i}"),
        duration_ms: 180_000,
        artist_id: format!("sc-user:{i}"),
        artists: String::new(),
        ..Track::stub(Source::SoundCloud, format!("{}", 1000 + i))
    }
}

/// Önceden doldurulmuş veritabanı: dört parçalık bir Soundify playlist'i (biri iki sanatçılı)
/// ve çalma geçmişi.
fn seeded_db() -> Arc<Db> {
    let db = Db::in_memory().unwrap();
    let mut tracks: Vec<Track> = (1..=4).map(track).collect();
    tracks[3].artist = "Birinci, İkinci".into();
    tracks[3].artist_id = "sc-user:91".into();
    tracks[3].artists = crate::model::encode_artists([("Birinci", "sc-user:91"), ("İkinci", "sc-user:92")]);
    db.upsert_tracks(&tracks).unwrap();
    let id = db.create_playlist("Gece listesi", "Deneme listesi").unwrap();
    db.add_to_playlist(id, &tracks).unwrap();
    for t in &tracks[..2] {
        let play = db.play_started(t, "").unwrap();
        db.play_finished(play, 60_000).unwrap();
    }
    Arc::new(db)
}

/// Kadran için zengin geçmiş: üç yıl önce bu günlerde tanışılan parçalar, SoundCloud'un kayıt
/// dışı yüklemeleri ve remiksleri. Gerçek boru hattını kurar (plays → listens → istasyonlar).
fn dial_db() -> Arc<Db> {
    use chrono::{Datelike, Local, TimeZone};
    let db = Db::in_memory().unwrap();
    let art = Some(shots::cover_art());
    let now = Local::now();
    let mk = |src: Source, id: &str, title: &str, artist: &str| Track {
        source: src,
        id: id.into(),
        title: title.into(),
        artist: artist.into(),
        duration_ms: 195_000,
        artwork: art.clone(),
        album: String::new(),
        added_at: None,
        artist_id: String::new(),
        artists: String::new(),
        uploader: String::new(),
    };
    let day = 86_400_000i64;
    let mut all = Vec::new();
    let mut plays: Vec<(Track, i64, u32)> = Vec::new();
    // Üç yıl önce, yılın bu zamanı: yıldönümü istasyonu.
    let then = Local.with_ymd_and_hms(now.year() - 3, now.month(), now.day(), 12, 0, 0).single().unwrap().timestamp_millis();
    for i in 0..11 {
        let t = mk(Source::Spotify, &format!("eski{i}"), &format!("Eski Şarkı {i}"), "Geçmiş Grubu");
        plays.push((t.clone(), then + i as i64 * day / 4, 3));
        all.push(t);
    }
    // SoundCloud sahnesi: kayıt dışı ve remiksler (geçen yıl).
    let recent = now.timestamp_millis() - 300 * day;
    for i in 0..10 {
        let mut t = mk(Source::SoundCloud, &format!("leak{i}"), &format!("Young Thug - Parça {i} [Unreleased]"), "Young Thug");
        // Gerçekte bunları sanatçı değil bir arşiv hesabı yükler; kadran sahneyi buradan tanır.
        t.uploader = "THUGGERSHARDDRIVE\u{1f}sc-user:4242".into();
        plays.push((t.clone(), recent + i as i64 * day, 2));
        all.push(t);
        let r = mk(Source::SoundCloud, &format!("rmx{i}"), &format!("Gece {i} (Nick León Remix)"), "Nick León");
        plays.push((r.clone(), recent + i as i64 * day + day / 2, 2));
        all.push(r);
    }
    db.upsert_tracks(&all).unwrap();
    for (t, at, n) in &plays {
        for k in 0..*n {
            db.seed_play(t, at + k as i64 * day * 30, 90_000).unwrap();
        }
    }
    Arc::new(db)
}

fn app_with(size: egui::Vec2, db: Arc<Db>) -> Harness<'static, App> {
    crate::i18n::set_thread_lang(Some("tr"));
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
    let (mixer, _output) = crate::audio::master();
    let handle = engine::start_with(&rt, mixer, Box::new(|| {}), engine::Options { online: false, db: Some(db), ..Default::default() });
    crate::ui::shell::force_compact(size.x < crate::ui::shell::COMPACT_BELOW);
    let mut h = Harness::builder().with_size(size).with_max_steps(400).build_eframe(move |cc| App::build(&cc.egui_ctx, handle, rt, None));
    h.run_steps(3);
    h
}

fn app() -> Harness<'static, App> {
    app_with(vec2(1440.0, 900.0), seeded_db())
}

/// Uzun listede süzme/sıralama her karede yeniden yapılmaz: ikinci çağrı önbellekten gelir,
/// süzgeç ya da sıralama değişince yeniden hesaplanır.
#[test]
fn visible_rows_are_cached_between_frames() {
    use crate::ui::kit::track::SortCol;
    let mut h = app();
    let tracks: Arc<Vec<Track>> = Arc::new((0..10_000).map(|i| Track { title: format!("Parça {}", 10_000 - i), ..track(i) }).collect());
    let app = h.state_mut();
    app.sort = Some((SortCol::Title, true));
    let t0 = std::time::Instant::now();
    let first = app.visible_rows_in(&tracks, None);
    let cold = t0.elapsed();
    let t1 = std::time::Instant::now();
    let again = app.visible_rows_in(&tracks, None);
    let warm = t1.elapsed();
    assert_eq!(first, again);
    assert_eq!(tracks[first[0]].title, "Parça 1", "doğal sıra: 1 başta");
    assert!(warm * 20 < cold, "önbellek: soğuk {cold:?}, sıcak {warm:?}");
    assert!(warm < Duration::from_millis(1), "sıcak çağrı {warm:?}");
    app.filter = "Parça 99".into();
    let filtered = app.visible_rows_in(&tracks, None);
    assert!(filtered.len() < first.len() && filtered.iter().all(|&i| tracks[i].title.starts_with("Parça 99")));
}

/// Listede arama yapınca başlıktaki oynat, ekrandaki sonuçları çalar; süzgeç yokken liste
/// kendi bağlamıyla baştan çalar (`None`).
#[test]
fn header_play_uses_search_results() {
    let mut h = app();
    let tracks: Vec<Track> = (1..=20).map(track).collect();
    let app = h.state_mut();
    let all = app.visible_rows_in(&tracks, None);
    assert!(App::shown_tracks(&tracks, &all).is_none(), "süzgeçsiz: listenin tamamı");
    app.filter = "Parça 1".into();
    let rows = app.visible_rows_in(&tracks, None);
    let shown = App::shown_tracks(&tracks, &rows).expect("süzgeçli: ekrandakiler");
    let titles: Vec<&str> = shown.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles.first(), Some(&"Parça 1"));
    assert!(titles.iter().all(|t| t.starts_with("Parça 1")) && titles.len() == 11, "{titles:?}");
    // Aksan ve Türkçe harf duyarsız: "isik" → "Işık", "beyonce" → "Beyoncé".
    assert!(crate::ui::pages::list::search_fold("Işık Beyoncé İstanbul").contains(&crate::ui::pages::list::search_fold("isik beyonce istanbul")));
    app.filter = "yok böyle".into();
    let none = app.visible_rows_in(&tracks, None);
    assert_eq!(App::shown_tracks(&tracks, &none).map(|v| v.len()), Some(0), "eşleşme yoksa hiçbir şey çalmaz");
}

/// Ayarlar dosyası: dışa aktarılan vurgu, kısayol ve raf sırası başka bir kurulumda geri gelir;
/// vurgu hemen uygulanır.
#[test]
fn settings_export_round_trips() {
    use crate::ui::{actions::Action, keymap::Chord, theme::AccentPref};
    let mut a = app();
    let ctx = a.ctx.clone();
    let st = a.state_mut();
    st.set_accent_pref(&ctx, AccentPref::Fixed(egui::Color32::from_rgb(90, 169, 255)));
    st.set_shortcut(Action::Like, Chord::parse("cmd+j"));
    let _ = st.engine.db.set("ana_raflar", r#"["albumler","-turler"]"#);
    let file = st.export_settings();
    assert!(!file.contains("spotify_refresh") && file.contains("\"vurgu\""), "yalnız taşınabilir ayarlar");
    let dir = tempfile_dir();
    let path = dir.join("ayarlar.json");
    std::fs::write(&path, &file).unwrap();
    let mut b = app();
    let ctx = b.ctx.clone();
    let st = b.state_mut();
    st.import_settings(&ctx, &path);
    assert_eq!(st.engine.db.get("ana_raflar").unwrap().as_deref(), Some(r#"["albumler","-turler"]"#));
    assert_eq!(st.keymap.chords(Action::Like), [Chord::parse("cmd+j").unwrap()]);
    assert!(matches!(st.accent_pref, AccentPref::Fixed(_)));
    b.run_steps(2);
    let accent = crate::ui::ds::palette().green;
    assert_ne!(accent, crate::ui::ds::DARK.green, "vurgu hemen uygulandı");
}

fn tempfile_dir() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("soundify-test-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Sıkı yoğunluk satırları kısaltır; tema köşe ölçeği yarıçapları büyütür.
#[test]
fn density_and_radius_follow_the_look() {
    let mut h = app();
    let ctx = h.ctx.clone();
    h.state_mut().set_density_pref(&ctx, Some(crate::ui::theme::Density::Compact));
    h.run_steps(1);
    assert_eq!(crate::ui::ds::row_h(), crate::ui::ds::ROW_H_COMPACT);
    crate::ui::ds::set_look(crate::ui::theme::Look { radius: 1.5, ..crate::ui::ds::look() });
    assert_eq!(crate::ui::ds::r_m(), crate::ui::ds::R_M * 1.5);
}

/// Motor ayrı thread'de çalışır: koşul sağlanana kadar kare çiz (en fazla ~3 sn).
fn until(h: &mut Harness<'static, App>, what: &str, ok: impl Fn(&App) -> bool) {
    for _ in 0..300 {
        h.step();
        if ok(h.state()) {
            h.run_steps(2);
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("beklenen olmadı: {what}");
}

/// Bu adla ilk öğeye tıkla (kenar çubuğu, ana sayfa kartından önce gelir).
fn click(h: &mut Harness<'static, App>, label: &str) {
    h.query_all_by_label(label).next().unwrap_or_else(|| panic!("“{label}” bulunamadı")).click();
    h.run_steps(2);
}

fn right_click(h: &mut Harness<'static, App>, label: &str) {
    h.query_all_by_label(label).next().unwrap_or_else(|| panic!("“{label}” bulunamadı")).click_secondary();
    h.run_steps(2);
}

fn local_playlists(app: &App) -> Vec<(i64, String, usize)> {
    app.engine.state.lock().unwrap().local_playlists.iter().map(|p| (p.id, p.name.clone(), p.len)).collect()
}

#[test]
fn sidebar_routes_and_history() {
    let mut h = app();
    let routes = [
        ("Göz at", Route::Browse),
        ("Radyo", Route::Radio),
        ("Senin için", Route::MadeForYou),
        ("Son çalınanlar", Route::List(ListId::Recent)),
        ("Beğenilen şarkılar", Route::List(ListId::LikedAll)),
        ("Albümler", Route::Albums),
        ("Sanatçılar", Route::Artists),
        ("Tüm playlist'ler", Route::Library),
        ("Ana sayfa", Route::Home),
    ];
    for (label, route) in &routes {
        click(&mut h, label);
        assert_eq!(&h.state().nav.cur, route, "{label} doğru sayfayı açmalı");
    }
    click(&mut h, "Geri");
    assert_eq!(h.state().nav.cur, Route::Library);
    click(&mut h, "Geri");
    assert_eq!(h.state().nav.cur, Route::Artists);
    click(&mut h, "İleri");
    assert_eq!(h.state().nav.cur, Route::Library);
    // Klavye: ⌘[ geri.
    h.key_press_modifiers(Modifiers::COMMAND, Key::OpenBracket);
    h.run_steps(2);
    assert_eq!(h.state().nav.cur, Route::Artists);
}

/// Kısa pencerede kenar çubuğunun alt menüleri sığmaz: tekerlekle kaydırılınca görünür ve
/// tıklanabilir olmalı (yalnız playlist listesi değil, gezinme de kayar).
#[test]
fn short_sidebar_scrolls_to_lower_menus() {
    let mut h = app_with(vec2(1100.0, 560.0), seeded_db());
    let before = h.query_all_by_label("Sanatçılar").next().expect("Sanatçılar").rect();
    h.hover_at(egui::pos2(120.0, 300.0));
    for _ in 0..6 {
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -120.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        });
        h.run_steps(2);
    }
    h.run_steps(30);
    let after = h.query_all_by_label("Sanatçılar").next().expect("Sanatçılar").rect();
    assert!(after.top() < before.top() - 100.0, "kenar çubuğu kaymadı: {before:?} → {after:?}");
    assert!(after.bottom() < 560.0, "Sanatçılar kaydırınca pencerede görünmeli: {after:?}");
    click(&mut h, "Sanatçılar");
    assert_eq!(h.state().nav.cur, Route::Artists);
}

#[test]
fn create_rename_and_delete_playlist() {
    let mut h = app();
    until(&mut h, "kayıtlı playlist yüklensin", |a| local_playlists(a).len() == 1);

    // Oluştur: "+" → ad → Oluştur.
    click(&mut h, "Yeni playlist");
    assert!(h.state().dialog.is_some(), "diyalog açılmalı");
    h.get_by_label("Playlist adı").focus();
    h.key_combination_modifiers(Modifiers::COMMAND, &[Key::A]);
    h.get_by_label("Playlist adı").type_text("Sabah koşusu");
    h.run_steps(2);
    click(&mut h, "Oluştur");
    assert!(h.state().dialog.is_none(), "diyalog kapanmalı");
    until(&mut h, "yeni playlist motora ve veritabanına yazılsın", |a| local_playlists(a).iter().any(|p| p.1 == "Sabah koşusu"));
    assert!(h.state().engine.db.playlists().unwrap().iter().any(|p| p.name == "Sabah koşusu"), "kalıcı olmalı");
    // Kenar çubuğunda görünür ve açılır.
    click(&mut h, "Sabah koşusu");
    let id = local_playlists(h.state()).into_iter().find(|p| p.1 == "Sabah koşusu").unwrap().0;
    assert_eq!(h.state().nav.cur, Route::List(ListId::Local(id)));

    // Sil: kenar çubuğunda sağ tık → Sil → onay.
    right_click(&mut h, "Sabah koşusu");
    click(&mut h, "Sil");
    assert!(matches!(h.state().dialog, Some(super::kit::dialog::Dialog::Confirm { .. })), "silmeden önce onay sorulmalı");
    click(&mut h, "Sil");
    until(&mut h, "playlist silinsin", |a| !local_playlists(a).iter().any(|p| p.1 == "Sabah koşusu"));
    assert!(!h.state().engine.db.playlists().unwrap().iter().any(|p| p.name == "Sabah koşusu"));
    assert_ne!(h.state().nav.cur, Route::List(ListId::Local(id)), "silinen listenin sayfasında kalınmamalı");
}

/// Kuyruğu temizle → bildirimdeki "Geri al" elle kuyruğu eski sırasıyla geri koyar.
#[test]
fn queue_clear_can_be_undone() {
    let mut h = app();
    let st = &h.state().engine;
    for i in [1, 2, 3] {
        st.send(engine::Cmd::Enqueue(track(i)));
    }
    until(&mut h, "kuyrukta üç parça (biri çalıyor)", |a| {
        let st = a.engine.state.lock().unwrap();
        st.queue.manual_len() + st.queue.current().is_some() as usize == 3
    });
    let before: Vec<String> = h.state().engine.state.lock().unwrap().queue.manual().map(|t| t.title.clone()).collect();
    h.state().engine.state.lock().unwrap().toasts.clear();
    h.state().engine.send(engine::Cmd::QueueClear);
    until(&mut h, "kuyruk boşalsın, geri al çıksın", |a| {
        let st = a.engine.state.lock().unwrap();
        st.queue.manual_len() == 0 && st.toasts.iter().any(|t| matches!(t.action, Some((_, engine::ToastAction::RestoreQueue(_)))))
    });
    let action = h.state().engine.state.lock().unwrap().toasts.iter().find_map(|t| t.action.clone()).unwrap().1;
    h.state_mut().toast_action(action);
    until(&mut h, "kuyruk geri gelsin", |a| a.engine.state.lock().unwrap().queue.manual_len() == before.len());
    let after: Vec<String> = h.state().engine.state.lock().unwrap().queue.manual().map(|t| t.title.clone()).collect();
    assert_eq!(after, before);
}

/// "?" kısayol kartını açar ve kapatır; yazarken açmaz.
#[test]
fn question_mark_opens_shortcut_card() {
    let mut h = app();
    h.event(egui::Event::Text("?".into()));
    h.run_steps(2);
    assert!(h.state().shortcut_card);
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert!(!h.state().shortcut_card);
}

/// Yenilikler kartı fare tekerleğini almalı. Ham `LayerId` ile açılan katman egui'nin alan
/// defterinde olmadığından `rect_contains_pointer` hep false dönüyor, kart ne tekerlekle
/// kayıyor ne de kaydırma çubuğunu yumuşakça gösterebiliyordu.
#[test]
fn whats_new_card_takes_the_mouse_wheel() {
    let mut h = app();
    h.state_mut().whats_new = Some(crate::ui::whats_new::WhatsNew::recent());
    h.run_steps(4);
    let mid = h.ctx.viewport_rect().center();
    h.hover_at(mid);
    h.run_steps(2);
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("yenilikler"));
    assert_eq!(h.ctx.layer_id_at(mid), Some(layer), "kart en üstteki katman değil");
    assert!(h.ctx.rect_contains_pointer(layer, egui::Rect::from_center_size(mid, vec2(200.0, 200.0))), "tekerlek kartın kaydırma bölgesine ulaşmıyor");
}

#[test]
fn track_menu_queue_and_remove() {
    let mut h = app();
    until(&mut h, "kayıtlı playlist yüklensin", |a| local_playlists(a).len() == 1);
    click(&mut h, "Gece listesi");
    let (id, _, _) = local_playlists(h.state())[0].clone();
    until(&mut h, "parçalar yüklensin", |a| a.engine.state.lock().unwrap().lists.get(&ListId::Local(id)).is_some_and(|l| l.tracks.len() == 4));

    // Sağ tık → Sıraya ekle.
    right_click(&mut h, "Parça 2");
    click(&mut h, "Kuyruğa ekle");
    // Hiçbir şey çalmıyorken kuyruğa eklenen parça hemen sıraya girip çalınmaya başlar.
    until(&mut h, "parça kuyruğa girsin", |a| {
        let st = a.engine.state.lock().unwrap();
        st.queue.manual().any(|t| t.title == "Parça 2") || st.queue.current().is_some_and(|t| t.title == "Parça 2")
    });
    // Bir şey çalarken eklenen kuyrukta bekler (çalanı değiştirmez).
    // Bildirimler alttaki satırların üstüne binebilir (gerçek kullanımda da): tıklama satıra gitsin.
    h.state().engine.state.lock().unwrap().toasts.clear();
    right_click(&mut h, "Parça 4");
    click(&mut h, "Kuyruğa ekle");
    until(&mut h, "ikinci parça kuyrukta beklesin", |a| a.engine.state.lock().unwrap().queue.manual().any(|t| t.title == "Parça 4"));
    assert_eq!(h.state().engine.state.lock().unwrap().queue.current().map(|t| t.title.clone()).as_deref(), Some("Parça 2"));

    // Sağ tık → Bu listeden çıkar.
    h.state().engine.state.lock().unwrap().toasts.clear();
    right_click(&mut h, "Parça 3");
    click(&mut h, "Bu playlist'ten çıkar");
    until(&mut h, "parça listeden çıksın", |a| a.engine.state.lock().unwrap().lists.get(&ListId::Local(id)).is_some_and(|l| l.tracks.len() == 3));
    let titles: Vec<String> = h.state().engine.db.playlist_tracks(id).unwrap().into_iter().map(|t| t.title).collect();
    assert_eq!(titles, ["Parça 1", "Parça 2", "Parça 4"], "veritabanında da çıkmalı, sıra korunmalı");

    // Bildirimdeki "Geri al" parçayı eski yerine koyar.
    until(&mut h, "geri alınabilir bildirim gelsin", |a| a.engine.state.lock().unwrap().toasts.iter().any(|t| t.alive() && t.action.is_some()));
    click(&mut h, "Geri al");
    until(&mut h, "parça geri gelsin", |a| a.engine.db.playlist_tracks(id).unwrap().len() == 4);
    let titles: Vec<String> = h.state().engine.db.playlist_tracks(id).unwrap().into_iter().map(|t| t.title).collect();
    assert_eq!(titles, ["Parça 1", "Parça 2", "Parça 3", "Parça 4"], "eski konumuna dönmeli");
}

/// Gizli oturumu art arda aç/kapa: bildirimler üst üste yığılmaz, tek bildirim güncellenir.
#[test]
fn repeated_toggles_reuse_one_toast() {
    let mut h = app();
    for _ in 0..3 {
        click(&mut h, "Gizli oturum");
        h.run_steps(2);
    }
    // Motor ayrı thread'de: yavaş makinede komutlar karelerden sonra işlenir. Durumun açılması
    // bildirimin yazılmasından önce görülebildiği için (CI'de yarışıyordu) bildirimin son
    // metni beklenir.
    until(&mut h, "gizli oturum açık bildirimi", |a| {
        let s = a.engine.state.lock().unwrap();
        s.private_session && s.toasts.iter().filter(|t| t.alive()).next_back().is_some_and(|t| t.text.starts_with("Gizli oturum açık"))
    });
    let alive: Vec<String> = h.state().engine.state.lock().unwrap().toasts.iter().filter(|t| t.alive()).map(|t| t.text.clone()).collect();
    assert_eq!(alive.len(), 1, "tek bildirim kalmalı: {alive:?}");
    assert!(alive[0].starts_with("Gizli oturum açık"), "son durum yazmalı: {alive:?}");
}

#[test]
fn panel_and_sidebar_toggles() {
    let mut h = app();
    let open = h.state().show_activity;
    click(&mut h, "Etkinlik paneli");
    assert_eq!(h.state().show_activity, !open);
    assert_eq!(h.state().engine.db.get("etkinlik_paneli").unwrap().as_deref(), Some(if open { "0" } else { "1" }), "tercih kalıcı olmalı");
    click(&mut h, "Etkinlik paneli");
    assert_eq!(h.state().show_activity, open);

    click(&mut h, "Kenar çubuğunu daralt");
    assert!(h.state().rail);
    // Genişlik yumuşakça daralır: ray düzenine birkaç karede geçer.
    until(&mut h, "kenar çubuğu raya insin", |a| a.shell.rail && a.shell.side.width() <= crate::ui::ds::RAIL_W + 1.0);
    click(&mut h, "Kenar çubuğunu genişlet");
    assert!(!h.state().rail);
    until(&mut h, "kenar çubuğu açılsın", |a| !a.shell.rail);
}

#[test]
fn activity_panel_shows_real_history() {
    let db = seeded_db();
    db.set("etkinlik_paneli", "1").unwrap();
    let mut h = app_with(vec2(1440.0, 900.0), db);
    until(&mut h, "geçmiş yüklensin", |a| a.engine.state.lock().unwrap().lists.get(&ListId::Recent).is_some_and(|l| !l.tracks.is_empty()));
    assert!(h.state().shell.activity.is_some(), "geniş pencerede panel sütun olmalı");
    // Geçmişteki parçalar panelde (başka yerde bu adla düğme yok: kapaksız parçalar
    // kısayollara girmez).
    for title in ["Parça 1", "Parça 2"] {
        assert!(h.query_all_by_label(title).next().is_some(), "{title} geçmişte görünmeli");
    }
}

/// Ayarlar → Başlangıç: açma/kapama tercihleri kalıcı; "açılış sayfası" bir sonraki açılışta
/// gerçekten o sayfayı getirir.
#[test]
fn startup_settings_persist_and_pick_the_first_page() {
    let mut h = app();
    h.state_mut().settings_anchor = Some("baslangic");
    h.state_mut().go(Route::Settings);
    h.run_steps(10);
    click(&mut h, "Çalarken bilgisayar uyumasın");
    assert!(h.state().awake_pref, "tercih uygulamada açılmalı");
    assert_eq!(h.state().engine.db.get("uyutma").unwrap().as_deref(), Some("1"), "uyku kilidi kalıcı olmalı");
    click(&mut h, "Kaldığın yerden devam et");
    assert_eq!(h.state().engine.db.get("acilista_cal").unwrap().as_deref(), Some("1"), "açılışta çalma kalıcı olmalı");

    // Kayıtlı açılış sayfasıyla yeniden açılınca ana sayfa yerine o gelir.
    let db = seeded_db();
    db.set("acilis_sayfasi", "liked").unwrap();
    let h = app_with(vec2(1440.0, 900.0), db);
    assert_eq!(h.state().nav.cur, Route::List(ListId::LikedAll), "kayıtlı açılış sayfası açılmalı");
}

/// Ayarlar → Kısayollar: "Değiştir"den sonraki tuş eylemin kısayolu olur, hemen çalışır,
/// eski kısayol çalışmaz; Esc vazgeçer.
#[test]
fn shortcut_capture_rebinds() {
    use crate::ui::actions::Action;
    let mut h = app();
    h.state_mut().capturing = Some(Action::Search);
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::ALT, Key::J);
    h.run_steps(2);
    assert_eq!(h.state().capturing, None);
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(2);
    assert_eq!(h.state().nav.cur, Route::Home, "eski kısayol artık aramıyor");
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::ALT, Key::J);
    h.run_steps(3);
    assert_eq!(h.state().nav.cur, Route::Search, "yeni kısayol arıyor");
    h.state_mut().capturing = Some(Action::Like);
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().capturing, None);
    assert!(!h.state().keymap.changed(Action::Like), "Esc değiştirmez");
}

/// ⌘K komut paletini açar (eklenti varsayılan açık); "Ara: …" satırı genel aramaya gider,
/// listeden bir eylem Enter'la çalışır.
#[test]
fn command_palette_opens_and_runs() {
    let mut h = app();
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(2);
    assert!(h.state().palette.is_some(), "⌘K paleti açmalı");
    // Hiçbir şeyle eşleşmeyen sorgu: tek satır "Ara: …".
    h.state_mut().palette.as_mut().unwrap().query = "zqxw".into();
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert!(h.state().palette.is_none());
    assert_eq!(h.state().nav.cur, Route::Search);
    assert_eq!(h.state().search, "zqxw");
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(2);
    h.state_mut().palette.as_mut().unwrap().query = "istatistik".into();
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().nav.cur, Route::Stats);
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(2);
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert!(h.state().palette.is_none(), "Esc kapatır");
}

#[test]
fn search_shortcut_focuses_and_opens_search() {
    let mut h = app();
    let _ = h.state().engine.db.set("eklenti:komut_paleti", "0");
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(3);
    assert_eq!(h.state().nav.cur, Route::Search, "⌘K arama sayfasını açmalı");
    h.get_by_label("Ara").type_text("parça");
    h.run_steps(2);
    assert_eq!(h.state().search, "parça");
}

#[test]
fn narrow_window_switches_to_rail_and_drawer() {
    let db = seeded_db();
    db.set("etkinlik_paneli", "1").unwrap();
    let mut h = app_with(vec2(900.0, 640.0), db);
    assert!(h.state().shell.rail, "dar pencerede kenar çubuğu ray olmalı");
    assert!(h.state().shell.activity.is_none() && h.state().shell.drawer.is_none(), "panel içeriği kendiliğinden örtmemeli");
    click(&mut h, "Etkinlik paneli");
    assert!(h.state().shell.drawer.is_some(), "düğme çekmeceyi açmalı");
    h.key_press(Key::Escape);
    // Çekmece kayarak kapanır (~0.2 sn).
    h.run_steps(40);
    assert!(h.state().shell.drawer.is_none(), "Esc çekmeceyi kapatmalı");
    // Ray ikonlarıyla da gezinilir.
    click(&mut h, "Göz at");
    assert_eq!(h.state().nav.cur, Route::Browse);
}

/// Her sayfadaki her düğmeye tıkla: hiçbiri çökertmemeli. (Ayarlar hariç: "Klasörü aç"
/// gerçek Finder açar.) Açılan menü/diyalog Esc ile kapatılır.
#[test]
fn every_button_survives_a_click() {
    let mut h = app();
    until(&mut h, "kayıtlı playlist yüklensin", |a| local_playlists(a).len() == 1);
    let id = local_playlists(h.state())[0].0;
    let pages = [
        Route::Home,
        Route::Browse,
        Route::Radio,
        Route::Library,
        Route::MadeForYou,
        Route::List(ListId::Recent),
        Route::List(ListId::LikedAll),
        Route::List(ListId::Local(id)),
        Route::Albums,
        Route::Artists,
        Route::Queue,
        Route::Stats,
        Route::NowPlaying,
    ];
    let mut clicked = 0;
    for page in pages {
        h.state_mut().go(page.clone());
        h.run_steps(3);
        let labels: Vec<String> = h
            .query_all_by_role(egui::accesskit::Role::Button)
            .filter_map(|n| n.accesskit_node().label())
            .filter(|l| !l.is_empty())
            .collect();
        for label in labels {
            // Sayfa değişmiş olabilir; düğme artık yoksa geç.
            if h.state().nav.cur != page {
                h.state_mut().go(page.clone());
                h.run_steps(2);
            }
            let Some(node) = h.query_all_by_label(&label).next() else { continue };
            node.click();
            h.run_steps(2);
            clicked += 1;
            for _ in 0..2 {
                h.key_press(Key::Escape);
                h.run_steps(1);
            }
            h.state_mut().dialog = None;
        }
    }
    assert!(clicked > 60, "yeterince düğme denenmeli ({clicked})");
    // Çevrimdışı motor hata bildirimi verebilir ama arayüz ayakta kalmalı.
    let errors: Vec<String> = h.state().engine.state.lock().unwrap().toasts.iter().filter(|t| t.kind == ToastKind::Error).map(|t| t.text.clone()).collect();
    println!("{clicked} düğme denendi; hata bildirimleri: {errors:?}");
}

/// Menüler içerikleri kadar geniş olmalı (egui'nin ölçme turunda pencereye yayılmamalı).
#[test]
fn menus_keep_a_compact_width() {
    let mut h = app();
    until(&mut h, "kayıtlı playlist yüklensin", |a| local_playlists(a).len() == 1);
    click(&mut h, "Ayarlar ve istatistikler");
    h.run_steps(3);
    let w = h.get_by_label("Ayarlar").rect().width();
    assert!(w <= super::ds::MENU_MAX_W, "ayarlar menüsü çok geniş: {w}");
    h.key_press(Key::Escape);
    h.run_steps(2);

    click(&mut h, "Gece listesi");
    let id = local_playlists(h.state())[0].0;
    until(&mut h, "parçalar yüklensin", |a| a.engine.state.lock().unwrap().lists.get(&ListId::Local(id)).is_some_and(|l| l.tracks.len() == 4));
    right_click(&mut h, "Parça 1");
    h.run_steps(3);
    let w = h.get_by_label("Kuyruğa ekle").rect().width();
    assert!((220.0..=super::ds::MENU_MAX_W).contains(&w), "parça menüsü genişliği {w}");
}

/// Çok sanatçılı parçada her sanatçı ayrı bağlantı; ikincisine tıklamak onun sayfasını açar.
#[test]
fn each_artist_is_its_own_link() {
    let mut h = app();
    until(&mut h, "kayıtlı playlist yüklensin", |a| local_playlists(a).len() == 1);
    click(&mut h, "Gece listesi");
    let id = local_playlists(h.state())[0].0;
    until(&mut h, "parçalar yüklensin", |a| a.engine.state.lock().unwrap().lists.get(&ListId::Local(id)).is_some_and(|l| l.tracks.len() == 4));
    assert!(h.query_by_label("Birinci, İkinci").is_none(), "sanatçılar tek bağlantı olmamalı");
    click(&mut h, "İkinci");
    assert_eq!(h.state().nav.cur, Route::Artist("sc-user:92".into()));
    h.state_mut().back();
    h.run_steps(2);
    click(&mut h, "Birinci");
    assert_eq!(h.state().nav.cur, Route::Artist("sc-user:91".into()));
}

/// Etkinlik paneli kayarak açılır: ilk karelerde son konumunun sağında, sonunda yerinde;
/// içerik alanı da aynı anda daralır.
#[test]
fn activity_panel_slides_in() {
    let db = seeded_db();
    db.set("etkinlik_paneli", "0").unwrap();
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
    let (mixer, _output) = crate::audio::master();
    let handle = engine::start_with(&rt, mixer, Box::new(|| {}), engine::Options { online: false, db: Some(db), ..Default::default() });
    let mut h = Harness::builder().with_size(vec2(1440.0, 900.0)).with_step_dt(1.0 / 60.0).build_eframe(move |cc| App::build(&cc.egui_ctx, handle, rt, None));
    h.run_steps(3);
    // Hareketi azalt kapalı olsun (sistem ayarı açıksa geçiş anında olur).
    let ctx = h.ctx.clone();
    h.state_mut().set_reduce_motion(&ctx, false);
    let closed_w = h.state().shell.content.width();
    click(&mut h, "Etkinlik paneli");
    let early = h.state().shell.activity.expect("panel açılmaya başlamalı");
    h.run_steps(40);
    let done = h.state().shell.activity.expect("panel açık");
    assert!(early.left() > done.left() + 20.0, "ilk karelerde sağdan kayarak gelmeli: {} → {}", early.left(), done.left());
    assert!(h.state().shell.content.width() < closed_w, "içerik alanı daralmalı");
    click(&mut h, "Etkinlik paneli");
    h.run_steps(40);
    assert!(h.state().shell.activity.is_none(), "kapanınca panel çizilmez");
    assert!((h.state().shell.content.width() - closed_w).abs() < 1.0, "içerik eski genişliğine dönmeli");
}

/// Playlist'e zaten olan parça ikinci kez eklenmez; yenisi eklenir ve atlanan söylenir.
#[test]
fn adding_duplicates_to_a_playlist_is_skipped() {
    let mut h = app();
    until(&mut h, "kayıtlı playlist yüklensin", |a| local_playlists(a).len() == 1);
    let id = local_playlists(h.state())[0].0;
    let mut fresh = track(9);
    fresh.id = "9999".into();
    h.state().engine.send(crate::engine::Cmd::AddToLocal(id, vec![track(1), fresh]));
    until(&mut h, "yeni parça eklensin", |a| a.engine.db.playlist_tracks(id).unwrap().len() == 5);
    let toast = h.state().engine.state.lock().unwrap().toasts.last().map(|t| t.text.clone()).unwrap_or_default();
    assert!(toast.contains("zaten vardı"), "atlanan parça söylenmeli: {toast}");
    h.state().engine.send(crate::engine::Cmd::AddToLocal(id, vec![track(2)]));
    until(&mut h, "bildirim gelsin", |a| a.engine.state.lock().unwrap().toasts.last().is_some_and(|t| t.text.contains("zaten")));
    assert_eq!(h.state().engine.db.playlist_tracks(id).unwrap().len(), 5, "aynı parça tekrar eklenmemeli");
}

#[test]
fn mirrors_playback_on_another_connect_device() {
    let mut h = app();
    let mut remote = Track::stub(Source::Spotify, "spotify:track:uzak".into());
    remote.title = "Uzak Parça".into();
    remote.artist = "Telefondaki Sanatçı".into();
    remote.duration_ms = 200_000;
    let phone = crate::connect::DeviceInfo { id: "telefon".into(), name: "Sarp'ın iPhone'u".into(), kind: crate::connect::Kind::Phone, volume: 0.4 };
    let cluster = crate::connect::Cluster { devices: vec![phone], active: Some("telefon".into()), playing: true, position_ms: 30_000, track: Some(remote), ..Default::default() };
    h.state().engine.inject_cluster(cluster);
    until(&mut h, "telefonda çalan oynatıcıda görünür", |a| a.now().track.is_some_and(|t| t.title == "Uzak Parça"));
    let now = h.state().now();
    assert!(now.playing, "telefondaki çalma sürüyor");
    assert!((now.volume - 0.4).abs() < 0.01, "ses çubuğu telefonun sesini gösterir");
    assert!(now.pos >= 30_000);
    {
        let st = h.state().engine.state.lock().unwrap();
        let r = st.connect.remote.as_ref().unwrap();
        assert_eq!((r.here, r.name.as_str()), (false, "Sarp'ın iPhone'u"));
        assert_eq!(st.connect.devices.len(), 1);
    }
    h.run_steps(5);

    // Telefonda Spotify kapandı: yansıtma biter, yerel kuyruk duraklatılmış hâlde geri gelir.
    h.state().engine.inject_cluster(crate::connect::Cluster::default());
    until(&mut h, "yansıtma bitti", |a| a.engine.state.lock().unwrap().connect.remote.is_none());
    assert!(!h.state().now().playing);
}

/// Cihaz listesinde olmayan (kapalı ya da bayat) bir cihazın "çalıyor" iletisi yansıtılmaz:
/// yoksa sonraki/önceki/atlama o cihaza gidip burada hiçbir şey yapmıyordu.
#[test]
fn ghost_connect_device_is_not_mirrored() {
    let mut h = app();
    let mut remote = Track::stub(Source::Spotify, "spotify:track:hayalet".into());
    remote.title = "Hayalet Parça".into();
    let cluster = crate::connect::Cluster { devices: vec![], active: Some("kapali-pc".into()), playing: true, position_ms: 10_000, track: Some(remote), ..Default::default() };
    h.state().engine.inject_cluster(cluster);
    h.run_steps(30);
    std::thread::sleep(std::time::Duration::from_millis(300));
    h.run_steps(5);
    assert!(h.state().engine.state.lock().unwrap().connect.remote.is_none(), "listede olmayan cihaz yansıtılmamalı");
    assert!(h.state().now().track.is_none_or(|t| t.title != "Hayalet Parça"));
}

#[test]
fn first_run_setup_walks_through_and_finishes() {
    use crate::ui::pages::setup::{Setup, Step};
    let mut h = app();
    assert!(h.state().setup.is_none(), "çevrimdışı motorda (giriş yapılmamış değil) kurulum açılmaz");
    h.state_mut().setup = Some(Setup::new());
    h.run_steps(3);
    let step = |h: &Harness<'static, App>| h.state().setup.as_ref().map(|s| s.step);
    click(&mut h, "Başlayalım");
    h.run_steps(20);
    assert_eq!(step(&h), Some(Step::Spotify));
    click(&mut h, "Şimdilik atla");
    h.run_steps(20);
    assert_eq!(step(&h), Some(Step::SoundCloud));
    click(&mut h, "← Geri");
    h.run_steps(20);
    assert_eq!(step(&h), Some(Step::Spotify), "geri döner");
    click(&mut h, "Şimdilik atla");
    h.run_steps(20);
    click(&mut h, "Şimdilik atla");
    h.run_steps(20);
    assert_eq!(step(&h), Some(Step::Done));
    click(&mut h, "Soundify'ı aç");
    assert!(h.state().setup.is_none());
    assert_eq!(h.state().engine.db.get("kurulum").unwrap().as_deref(), Some("tamam"), "bir daha kendiliğinden açılmaz");
    assert_eq!(h.state().nav.cur, Route::Home);
}

#[test]
fn custom_playlist_cover_replaces_mosaic_and_resets() {
    let mut h = app();
    let (pid, _, _) = local_playlists(h.state())[0].clone();
    let key = format!("yerel:{pid}");
    // Dosya seçme penceresi başsız açılamaz: hazırlanmış kapak doğrudan kuyruğa konur.
    h.state().cover_jobs.lock().unwrap().push((key.clone(), Ok("file:///yok/kapak.jpg".into())));
    h.run_steps(2);
    let covers = h.state().locals().into_iter().find(|p| p.id == pid).unwrap().covers;
    assert_eq!(covers, vec!["file:///yok/kapak.jpg".to_string()], "mozaik yerine seçilen kapak");
    assert_eq!(h.state().engine.db.get(&format!("kapak-ozel:{key}")).unwrap().as_deref(), Some("file:///yok/kapak.jpg"), "kalıcı");
    h.state_mut().reset_cover(&ListId::Local(pid));
    assert!(h.state().locals().into_iter().find(|p| p.id == pid).unwrap().covers.iter().all(|c| !c.starts_with("file://")));
    assert_eq!(h.state().engine.db.get(&format!("kapak-ozel:{key}")).unwrap(), None);
}

#[test]
fn pin_playlist_from_menu() {
    let mut h = app();
    let (pid, name, _) = local_playlists(h.state())[0].clone();
    right_click(&mut h, &name);
    click(&mut h, "Sabitle");
    assert_eq!(h.state().pinned, vec![format!("yerel:{pid}")]);
    assert_eq!(h.state().engine.db.get("sabitli").unwrap().as_deref(), Some(format!("[\"yerel:{pid}\"]").as_str()), "kalıcı");
    h.run_steps(30);
    right_click(&mut h, &name);
    click(&mut h, "Sabitlemeyi kaldır");
    assert!(h.state().pinned.is_empty());
}

/// Karede çizilen metinler: (metin, ekrandaki dikdörtgen), kırpma alanında görünenler.
fn drawn_texts(out: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
    fn walk(shape: &egui::Shape, clip: egui::Rect, out: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, clip, out)),
            egui::Shape::Text(t) => {
                let r = t.visual_bounding_rect();
                let raw = t.galley.text().trim();
                // Simgeler (Phosphor, özel kullanım alanı) adıyla görünsün.
                let text = if raw.chars().all(|c| ('\u{E000}'..='\u{F8FF}').contains(&c)) { raw.chars().map(|c| format!("[simge {:X}]", c as u32)).collect() } else { raw.to_string() };
                // Görünmez (tamamen saydam, kırpılmış) ve boş yazılar sayılmaz.
                if !text.is_empty() && t.fallback_color.a() > 8 && clip.intersects(r) && r.width() > 1.0 {
                    out.push((text, r.intersect(clip)));
                }
            }
            _ => {}
        }
    }
    let mut v = Vec::new();
    for c in &out.shapes {
        walk(&c.shape, c.clip_rect, &mut v);
    }
    v
}

/// Farklı iki yazı birbirinin üstüne binmesin (aynı yazının kopyaları — gölge, parıltı,
/// kayan başlığın ikinci kopyası — sayılmaz). Kesişim küçük yazının %25'inden azsa önemsiz.
fn overlaps(texts: &[(String, egui::Rect)], player: egui::Rect) -> Vec<String> {
    let mut bad = Vec::new();
    for (i, (a, ra)) in texts.iter().enumerate() {
        for (b, rb) in &texts[i + 1..] {
            if a == b || a.contains(b.as_str()) || b.contains(a.as_str()) {
                continue;
            }
            // Mat cam oynatıcının altından kayan içerik çakışma sayılmaz (cam onu örter).
            if player.contains_rect(*ra) != player.contains_rect(*rb) && (ra.intersects(player) || rb.intersects(player)) {
                continue;
            }
            let x = ra.intersect(*rb);
            if x.width() <= 0.0 || x.height() <= 0.0 {
                continue;
            }
            let small = ra.area().min(rb.area()).max(1.0);
            if x.area() / small > 0.25 {
                bad.push(format!("“{a}” ↔ “{b}”"));
            }
        }
    }
    bad
}

/// Her sayfa, üç pencere boyunda, iki arayüz ölçeğinde, koyu ve açık temada: yazılar üst üste
/// binmemeli (ölçek değişince bozulan hizalamaların bekçisi).
#[test]
fn pages_keep_text_apart_at_every_size_and_scale() {
    let pages = [
        Route::Home,
        Route::Library,
        Route::Settings,
        Route::List(ListId::LikedAll),
        Route::List(ListId::Recent),
        Route::Albums,
        Route::Artists,
        Route::Queue,
        Route::Radio,
        Route::Podcasts,
        Route::Search,
        Route::Browse,
        Route::MadeForYou,
    ];
    let mut problems = Vec::new();
    for size in [vec2(900.0, 640.0), vec2(1280.0, 800.0), vec2(1920.0, 1080.0)] {
        let mut h = app_with(size, seeded_db());
        // İçerik çubuğun arkasına uzanır (çubuk onu örter): çubuğun bölgesindeki sayfa yazıları sayılmaz.
        h.state_mut().player_glass = false;
        until(&mut h, "kayıtlı playlist yüklensin", |a| local_playlists(a).len() == 1);
        let id = local_playlists(h.state())[0].0;
        for zoom in [1.0f32, 1.3] {
            for light in [false, true] {
                h.state_mut().theme_pref = if light { super::ThemePref::Light } else { super::ThemePref::Dark };
                h.ctx.set_zoom_factor(zoom);
                for page in pages.iter().cloned().chain([Route::List(ListId::Local(id))]) {
                    h.state_mut().go(page.clone());
                    h.run_steps(4);
                    let player = h.state().shell.player;
                    let covered = player.expand2(vec2(0.0, 2.0)).with_min_y(player.top() - 36.0);
                    let texts: Vec<(String, egui::Rect)> = drawn_texts(h.output()).into_iter().filter(|(_, r)| !r.intersects(covered)).collect();
                    for o in overlaps(&texts, player) {
                        problems.push(format!("{page:?} {}×{} ölçek {zoom} {}: {o}", size.x, size.y, if light { "açık" } else { "koyu" }));
                    }
                }
            }
        }
    }
    problems.dedup();
    assert!(problems.is_empty(), "üst üste binen yazılar ({}):\n{}", problems.len(), problems.join("\n"));
}

/// İstatistik sayfası: içe aktarılan geçmişte dönemler arasında gezinilir (önceki/sonraki,
/// bugün, hafta, yıl, tümü, servis süzgeci); üç boyda, iki ölçek ve temada yazılar üst üste binmez.
#[test]
fn stats_page_walks_through_periods() {
    use super::pages::stats::{Sel, Span};
    let db = seeded_db();
    // 14 aylık geçmiş: üç günde bir, farklı saatlerde, birkaç sanatçı.
    let now = chrono::Utc::now();
    let rows: Vec<String> = (0..140i64)
        .map(|i| {
            let ts = now - chrono::Duration::days(i * 3) - chrono::Duration::hours(i % 9);
            format!(
                r#"{{"ts":"{}","ms_played":{},"master_metadata_track_name":"Şarkı {}","master_metadata_album_artist_name":"Sanatçı {}","master_metadata_album_album_name":"Albüm {}","spotify_track_uri":"spotify:track:t{}"}}"#,
                ts.format("%Y-%m-%dT%H:%M:%SZ"),
                60_000 + (i % 7) * 40_000,
                i % 23,
                i % 11,
                i % 5,
                i % 23
            )
        })
        .collect();
    assert!(db.import_history(&crate::history::parse(&format!("[{}]", rows.join(",")))).unwrap() > 100);
    let sel_id = egui::Id::NULL.with("ist-secim");
    let shown = |a: &App| a.stats_cache.as_ref().and_then(|c| c.shown());
    let mut problems = Vec::new();
    for size in [vec2(900.0, 3000.0), vec2(1440.0, 3000.0), vec2(2000.0, 3000.0)] {
        let mut h = app_with(size, db.clone());
        h.state_mut().go(Route::Stats);
        until(&mut h, "istatistikler hesaplansın", |a| shown(a) == Some(Sel::default()));
        // Düğmelerle gezin.
        click(&mut h, "Önceki dönem");
        until(&mut h, "geçen ay", |a| shown(a).is_some_and(|s| s.span == Span::Month && s.offset == -1));
        click(&mut h, "Hafta");
        until(&mut h, "bu hafta", |a| shown(a).is_some_and(|s| s.span == Span::Week && s.offset == 0));
        click(&mut h, "Önceki dönem");
        click(&mut h, "Önceki dönem");
        until(&mut h, "iki hafta önce", |a| shown(a).is_some_and(|s| s.span == Span::Week && s.offset == -2));
        click(&mut h, "Bugün");
        until(&mut h, "bugüne dönüş", |a| shown(a).is_some_and(|s| s.offset == 0));
        // Her dönem türü ve servis: iki ölçek, iki tema.
        for sel in [
            Sel { span: Span::Week, offset: 0, src: 0, artist: 0 },
            Sel { span: Span::Month, offset: -1, src: 0, artist: 0 },
            Sel { span: Span::Year, offset: 0, src: 0, artist: 0 },
            Sel { span: Span::All, offset: 0, src: 0, artist: 0 },
            Sel { span: Span::Year, offset: -1, src: 1, artist: 0 },
            Sel { span: Span::All, offset: 0, src: 2, artist: 0 },
        ] {
            h.ctx.data_mut(|d| d.insert_temp(sel_id, sel));
            until(&mut h, "dönem hesaplansın", |a| shown(a) == Some(sel));
            for (zoom, light) in [(1.0f32, false), (1.3, true)] {
                {
                    h.state_mut().theme_pref = if light { super::ThemePref::Light } else { super::ThemePref::Dark };
                    h.ctx.set_zoom_factor(zoom);
                    h.run_steps(4);
                    // Oynatıcı bu testin konusu değil: altındaki (cam ardındaki) yazılar sayılmaz.
                    let player = h.state().shell.player;
                    let texts: Vec<(String, egui::Rect)> = drawn_texts(h.output()).into_iter().filter(|(_, r)| !r.intersects(player)).collect();
                    for o in overlaps(&texts, player) {
                        problems.push(format!("{sel:?} {}×{} ölçek {zoom} {}: {o}", size.x, size.y, if light { "açık" } else { "koyu" }));
                    }
                }
            }
            h.ctx.set_zoom_factor(1.0);
        }
    }
    problems.dedup();
    assert!(problems.is_empty(), "üst üste binen yazılar ({}):\n{}", problems.len(), problems.join("\n"));
}

/// SoundCloud sözlerinde satıra tıklamak "bu satır şimdi" demek: sözler o ana eşlenir ve
/// parça için kaydedilir; ikinci bir satır hızı da bulur.
#[test]
fn clicking_lyric_line_syncs_soundcloud_lyrics() {
    let mut h = app();
    let lyr = shots::demo_lyrics(false);
    shots::playing(&mut h, track(1), 30_000, Some(lyr.clone()));
    h.state_mut().now_tab = 1;
    h.state_mut().go(Route::NowPlaying);
    h.run_steps(20);
    let line = "Uyanırım yine seninle";
    let at = lyr.lines.iter().find(|l| l.1 == line).unwrap().0;
    click(&mut h, line);
    let pos = h.state().engine.state.lock().unwrap().position_ms();
    let s = h.state().lsync.clone();
    assert!(s.map(pos).abs_diff(at) < 600, "tıklanan satır şimdiye eşlenmeli: {} ≠ {at}", s.map(pos));
    assert_ne!(s.offset, 0);
    let saved = h.state().engine.db.get(&format!("soz_kayma:{}", track(1).id)).unwrap();
    assert_eq!(saved, Some(s.offset.to_string()), "eşitleme parça için kaydedilmeli");
}

/// Sesten eşleme: güvenilir otomatik sonuç kullanıcının ayarı yokken kendiliğinden uygulanır
/// (kaydedilmez: sözler değişince yeniden bulunur) ve hapta görünür. Satıra dokununca hız sese
/// sorulur; o dokunuşun sonucu bir kez uygulanıp kaydedilir, eski bir dokunuşunki uygulanmaz.
#[test]
fn audio_alignment_drives_lyric_sync() {
    use crate::lyralign::{Auto, AutoState, Fit, fingerprint};
    let mut h = app();
    let lyr = shots::demo_lyrics(false);
    let t = track(1);
    let fp = fingerprint(&lyr.lines);
    shots::playing(&mut h, t.clone(), 30_000, Some(lyr.clone()));
    h.state_mut().now_tab = 1;
    h.state_mut().go(Route::NowPlaying);
    let set = |h: &mut Harness<'static, App>, anchor, state| {
        h.state().engine.state.lock().unwrap().lyric_align = Some((t.id.clone(), Auto { fp, anchor, state }));
        h.run_steps(3);
    };
    let fit = |rate, offset_ms| Fit { rate, offset_ms, z: 6.0, margin: 2.0 };
    let saved = |h: &Harness<'static, App>| h.state().engine.db.get(&format!("soz_hiz:{}", t.id)).unwrap();

    // Emin olunmayan sonuç kendiliğinden uygulanmaz.
    set(&mut h, None, AutoState::Unsure(fit(1.05, -900)));
    assert_eq!(h.state().lsync.rate, 1.0);
    set(&mut h, None, AutoState::Done(fit(1.07, -2400)));
    let s = h.state().lsync.clone();
    assert_eq!((s.rate, s.offset, s.manual, s.from_audio), (1.07, -2400, false, Some(fp)), "güvenilir sonuç uygulanmalı");
    assert_eq!(saved(&h), None, "otomatik sonuç kullanıcı ayarı olarak yazılmaz");
    assert!(drawn_texts(h.output()).iter().any(|(x, _)| x.starts_with("Otomatik eşlendi")), "hap otomatik eşlendiğini söylemeli");

    // Dokunuş: kayma oturur, hız sese sorulur.
    click(&mut h, "Uyanırım yine seninle");
    let pending = h.state().lsync.pending.expect("ilk dokunuş hızı sese sormalı");
    assert!(h.state().lsync.manual && h.state().lsync.from_audio.is_none());
    // Başka (eski) bir dokunuşun sonucu uygulanmaz.
    set(&mut h, Some((pending.0 + 5_000, pending.1)), AutoState::Done(fit(0.95, 100)));
    assert_ne!(h.state().lsync.rate, 0.95);
    set(&mut h, Some(pending), AutoState::Done(fit(1.062, -2100)));
    let s = h.state().lsync.clone();
    assert_eq!((s.rate, s.offset, s.from_audio, s.pending), (1.062, -2100, Some(fp), None), "dokunuşun sonucu uygulanmalı");
    assert_eq!(saved(&h), Some("1.062".into()), "dokunuşlu sonuç kaydedilir");
    // Kullanıcı ayarı varken yeni otomatik sonuç ezmez.
    set(&mut h, None, AutoState::Done(fit(1.2, 0)));
    assert_eq!(h.state().lsync.rate, 1.062);
}

/// Sesten söz: sözü bulunamayan SoundCloud parçasında "sesten yaz" önerisi görünür; sesle eşlenmiş
/// sözlerde hap bunu söyler ve eşitleme ayarı o sürüm için ayrıdır (eski sözler için kaydedilmiş
/// kayma yeni zamanlara binmez).
#[test]
fn heard_lyrics_and_transcribe_offer() {
    let mut h = app();
    let t = track(1);
    shots::playing(&mut h, t.clone(), 30_000, None);
    h.state().engine.state.lock().unwrap().lyrics = Some((t.id.clone(), Ok(None)));
    h.state_mut().now_tab = 1;
    h.state_mut().go(Route::NowPlaying);
    h.run_steps(10);
    if crate::transcribe::available() {
        let offer = ["Sözleri sesten yaz", "Sesten söz eklentisini kur"].iter().any(|l| h.query_all_by_label(l).next().is_some());
        assert!(offer, "öneri görünmeli (eklenti kuruluysa yaz, değilse kur)");
    }
    h.state().engine.db.set(&format!("soz_kayma:{}", t.id), "4000").unwrap();
    let mut l = shots::demo_lyrics(false);
    l.heard = true;
    h.state().engine.state.lock().unwrap().lyrics = Some((t.id.clone(), Ok(Some(l))));
    h.run_steps(5);
    assert!(drawn_texts(h.output()).iter().any(|(x, _)| x.starts_with("Sesle eşlendi")), "hap sesle eşlendiğini söylemeli");
    let s = h.state().lsync.clone();
    assert_eq!((s.track.as_str(), s.offset), (format!("{}#ses", t.id).as_str(), 0));
}

/// Hextech mini oynatıcı her boyda: düğmeler birbirine, yazılar düğmelere ve birbirine binmez;
/// hiçbir şey pencereden taşmaz (büyütüp küçültürken hizanın bozulmaması).
#[test]
fn mini_hextech_layout_never_overlaps() {
    let mut h = shots::smooth_app(vec2(400.0, 136.0), 1.0);
    let mut t = track(1);
    t.title = "Sky Fall (feat. Travis Scott)".into();
    t.artist = "Young Thug, Travis Scott".into();
    shots::playing(&mut h, t, 61_000, Some(shots::demo_lyrics(true)));
    let ctx = h.ctx.clone();
    h.state_mut().toggle_mini(&ctx);
    if let Some(m) = h.state_mut().mini.as_mut() {
        m.hex = true;
    }
    // Mini oynatıcı açılırken kendi pencere boyunu ister; o uygulandıktan sonra boyları dene.
    h.run_steps(6);
    let mut problems = Vec::new();
    for w in [300.0f32, 340.0, 400.0, 480.0, 560.0, 680.0, 820.0] {
        for hh in [120.0f32, 150.0, 190.0, 240.0, 300.0, 380.0, 480.0, 640.0] {
            h.set_size(vec2(w, hh));
            h.run_steps(4);
            let win = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(w, hh)).expand(0.5);
            let buttons: Vec<(String, egui::Rect)> = h
                .query_all_by_role(egui::accesskit::Role::Button)
                .filter_map(|n| Some((n.accesskit_node().label()?.to_string(), n.rect())))
                .filter(|(l, _)| l != "Büyük pencereye dön")
                .collect();
            let texts = drawn_texts(h.output());
            for (l, r) in buttons.iter().chain(texts.iter()) {
                if !win.contains_rect(*r) {
                    problems.push(format!("{w}×{hh}: “{l}” pencereden taşıyor {r:?}"));
                }
            }
            for (i, (a, ra)) in buttons.iter().enumerate() {
                for (b, rb) in &buttons[i + 1..] {
                    let x = ra.intersect(*rb);
                    if x.width() > 0.5 && x.height() > 0.5 {
                        problems.push(format!("{w}×{hh}: düğmeler çakışıyor “{a}” ↔ “{b}”"));
                    }
                }
            }
            for (tx, tr) in &texts {
                for (b, br) in &buttons {
                    let x = tr.intersect(*br);
                    if x.width() > 0.5 && x.height() > 0.5 && !br.expand(1.0).contains_rect(*tr) {
                        problems.push(format!("{w}×{hh}: yazı düğmeye biniyor “{tx}” ↔ “{b}”"));
                    }
                }
            }
            for o in overlaps(&texts, egui::Rect::NOTHING) {
                problems.push(format!("{w}×{hh}: {o}"));
            }
        }
    }
    problems.dedup();
    assert!(problems.is_empty(), "mini oynatıcı yerleşim sorunları ({}):\n{}", problems.len(), problems.join("\n"));
}

/// Görsel inceleme: `SOUNDIFY_TEST_SHOTS=<klasör>` verilirse sahneleri GPU'da (wgpu, ekransız)
/// çizip PNG kaydeder. `cargo test --lib shots -- --ignored` ile çalışır; ekran kilitliyken de olur.
pub(super) mod shots {
    use super::*;
    use crate::model::Lyrics;

    fn save(h: &mut Harness<'static, App>, name: &str) {
        let Some(dir) = std::env::var_os("SOUNDIFY_TEST_SHOTS").map(std::path::PathBuf::from) else {
            return;
        };
        let _ = std::fs::create_dir_all(&dir);
        let img = h.render().expect("çizim");
        img.save(dir.join(format!("{name}.png"))).expect("kaydet");
    }

    /// 60 kare/sn adımlı, istenen ölçekte uygulama (canlandırmalar gerçek hızda).
    pub(crate) fn smooth_app(size: egui::Vec2, ppp: f32) -> Harness<'static, App> {
        smooth_app_with(size, ppp, seeded_db())
    }

    pub(crate) fn smooth_app_with(size: egui::Vec2, ppp: f32, db: Arc<Db>) -> Harness<'static, App> {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let (mixer, _output) = crate::audio::master();
        let handle = engine::start_with(&rt, mixer, Box::new(|| {}), engine::Options { online: false, db: Some(db), ..Default::default() });
        crate::i18n::set_thread_lang(Some("tr"));
        // Masaüstünde pencere daraltınca telefon düzenine geçilmez; telefon ekran görüntüleri
        // için düzen burada zorlanır.
        crate::ui::shell::force_compact(size.x < crate::ui::shell::COMPACT_BELOW);
        let mut h = Harness::builder().with_size(size).with_pixels_per_point(ppp).with_step_dt(1.0 / 60.0).with_max_steps(400).build_eframe(move |cc| App::build(&cc.egui_ctx, handle, rt, None));
        h.run_steps(3);
        if h.state().shell.activity.is_some() {
            click(&mut h, "Etkinlik paneli");
            h.run_steps(30);
        }
        h
    }

    pub(super) fn demo_lyrics(words: bool) -> Lyrics {
        let text = [
            "Gece yarısı sokaklar ıssız",
            "Işıklar söner birer birer",
            "",
            "Sesin kalır yalnız kulağımda",
            "Bir şarkı gibi tekrar tekrar, hiç bitmeyen bir nakarat gibi döner",
            "Uyanırım yine seninle",
            "Sabah olur, sen yoksun",
            "Yine de beklerim kapıda",
        ];
        let mut at = 12_000u64;
        let mut lines = Vec::new();
        let mut all_words = Vec::new();
        for l in text {
            lines.push((at, l.to_string()));
            let mut w = Vec::new();
            if words && !l.is_empty() {
                let mut c = 0u16;
                for (k, part) in l.split(' ').enumerate() {
                    w.push((at + k as u64 * 420, c));
                    c += part.chars().count() as u16 + 1;
                }
            }
            all_words.push(w);
            at += if l.is_empty() { 6_000 } else { 4_200 };
        }
        Lyrics { synced: true, lines, words: if words { all_words } else { Vec::new() }, provider: "LRCLIB".into(), ..Default::default() }
    }

    /// Deneme kapağı: canlı renkli degrade ve daireler (diskte, `file://` adresiyle).
    pub(super) fn cover_art() -> String {
        let dir = std::env::temp_dir().join("soundify-test-kapak");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("kapak.png");
        if !path.exists() {
            let img = image::RgbImage::from_fn(600, 600, |x, y| {
                let (fx, fy) = (x as f32 / 600.0, y as f32 / 600.0);
                let d = ((fx - 0.62).powi(2) + (fy - 0.38).powi(2)).sqrt();
                let ring = if (d - 0.22).abs() < 0.03 { 1.0 } else { 0.0 };
                let r = 230.0 * (1.0 - fy) + 40.0 * fx + 200.0 * ring;
                let g = 60.0 + 80.0 * fx * fy + 120.0 * ring;
                let b = 120.0 + 135.0 * fy - 60.0 * (1.0 - d).max(0.0);
                image::Rgb([r.min(255.0) as u8, g.min(255.0) as u8, b.clamp(0.0, 255.0) as u8])
            });
            img.save(&path).unwrap();
        }
        format!("file://{}", path.display())
    }

    pub(super) fn playing(h: &mut Harness<'static, App>, t: Track, pos: u64, lyrics: Option<Lyrics>) {
        let ctx = h.ctx.clone();
        h.state_mut().set_reduce_motion(&ctx, false);
        {
            let mut st = h.state().engine.state.lock().unwrap();
            let id = t.id.clone();
            st.queue.set(vec![t], 0);
            st.playing = true;
            st.set_position(pos);
            if let Some(l) = lyrics {
                st.lyrics = Some((id, Ok(Some(l))));
            }
        }
    }

    #[test]
    #[ignore]
    fn lyrics_screen() {
        // (boyut, ad, konum, kelime zamanlı mı, etkinlik paneli kapalı mı, ölçek)
        let cases = [
            (vec2(1440.0, 900.0), "genis", 27_300u64, true, true, 1.0f32),
            (vec2(1440.0, 900.0), "genis-satir", 27_300, false, true, 1.0),
            (vec2(960.0, 700.0), "dar", 32_200, true, false, 1.0),
            (vec2(1100.0, 720.0), "yakin-2x", 27_300, true, true, 2.0),
        ];
        for (size, name, pos, words, close_panel, ppp) in cases {
            let db = seeded_db();
            let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
            let (mixer, _output) = crate::audio::master();
            let handle = engine::start_with(&rt, mixer, Box::new(|| {}), engine::Options { online: false, db: Some(db), ..Default::default() });
            crate::i18n::set_thread_lang(Some("tr"));
            // Masaüstünde pencere daraltınca telefon düzenine geçilmez; telefon ekran görüntüleri
        // için düzen burada zorlanır.
        crate::ui::shell::force_compact(size.x < crate::ui::shell::COMPACT_BELOW);
        let mut h = Harness::builder().with_size(size).with_pixels_per_point(ppp).with_step_dt(1.0 / 60.0).with_max_steps(400).build_eframe(move |cc| App::build(&cc.egui_ctx, handle, rt, None));
            h.run_steps(3);
            if close_panel && h.query_all_by_label("Etkinlik paneli").next().is_some() && h.state().shell.activity.is_some() {
                click(&mut h, "Etkinlik paneli");
            }
            playing(&mut h, track(1), pos, Some(demo_lyrics(words)));
            h.state_mut().now_tab = 1;
            h.state_mut().go(Route::NowPlaying);
            h.run_steps(90);
            // Çalarken konum ilerlemesin: aynı ana dön (karede kelime ortası görünsün).
            h.state().engine.state.lock().unwrap().set_position(pos);
            h.run_steps(1);
            save(&mut h, &format!("sozler-{name}"));
            // Satırın üzerine gelince: sol boşlukta satırın zamanı (ortalı).
            h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(size.x * 0.5, size.y * 0.42)));
            h.run_steps(20);
            save(&mut h, &format!("sozler-{name}-uzerinde"));
        }
    }

    /// Zamansız sözler: eşitleme menüsünde elle zamanlama; dokunarak işaretlenen satırlar
    /// motora zamanlı söz olarak gider ve kaydedilir.
    #[test]
    fn untimed_lyrics_can_be_tapped_into_time() {
        for (size, name) in [(vec2(1440.0, 900.0), "genis"), (vec2(390.0, 844.0), "telefon")] {
            let mut h = smooth_app(size, 1.0);
            let mut l = demo_lyrics(false);
            l.synced = false;
            for (at, _) in &mut l.lines {
                *at = 0;
            }
            let n = l.lines.len();
            playing(&mut h, track(1), 0, Some(l));
            h.state_mut().now_tab = 1;
            h.state_mut().go(Route::NowPlaying);
            h.run_steps(60);
            save(&mut h, &format!("sozler-zamansiz-{name}"));
            click(&mut h, "Söz eşitleme");
            h.run_steps(20);
            save(&mut h, &format!("sozler-zamansiz-menu-{name}"));
            click(&mut h, "Elle zamanla (satır başlarken dokun)");
            h.run_steps(20);
            assert!(h.state().lv.tap.is_some(), "elle zamanlama açılmalı");
            for (k, pos) in [(0, 4_000u64), (1, 8_000), (2, 12_500)] {
                h.state().engine.state.lock().unwrap().set_position(pos);
                h.run_steps(2);
                click(&mut h, "Şimdi");
                h.run_steps(2);
                let _ = k;
            }
            save(&mut h, &format!("sozler-elle-{name}"));
            // Bitir kaydetmez: gözden geçirme adımına geçer (dinleyerek ince ayar).
            click(&mut h, "Bitir");
            h.run_steps(10);
            assert!(h.state().lv.tap.as_ref().is_some_and(|t| t.review.is_some()), "Bitir gözden geçirmeye geçmeli");
            save(&mut h, &format!("sozler-elle-kontrol-{name}"));
            // Son dokunuşu geri al: dokunma adımına döner, son işaret (4. satır) silinir.
            click(&mut h, "Son dokunuşu geri al");
            h.run_steps(4);
            {
                let tap = h.state().lv.tap.as_ref().expect("zamanlama sürmeli");
                assert!(tap.review.is_none() && tap.next == 3 && tap.times[3].is_none(), "geri alınca son satır yeniden beklenir");
            }
            h.state().engine.state.lock().unwrap().set_position(12_500);
            h.run_steps(2);
            click(&mut h, "Şimdi");
            click(&mut h, "Bitir");
            h.run_steps(4);
            // İki adım "Daha geç": +0,10 sn.
            click(&mut h, "Daha geç");
            click(&mut h, "Daha geç");
            assert_eq!(h.state().lv.tap.as_ref().map(|t| t.shift), Some(100));
            h.run_steps(4);
            save(&mut h, &format!("sozler-elle-kayma-{name}"));
            let delay = h.state().output_delay_ms();
            click(&mut h, "Kaydet");
            until(&mut h, "zamanlı sözler", |a| a.engine.state.lock().unwrap().lyrics.as_ref().is_some_and(|(_, r)| matches!(r, Ok(Some(l)) if l.synced)));
            assert!(h.state().lv.tap.is_none(), "kaydedince zamanlama kapanır");
            let st = h.state().engine.state.lock().unwrap();
            let Some((_, Ok(Some(l)))) = st.lyrics.as_ref() else { panic!() };
            assert_eq!(l.lines.len(), n);
            // İlk satır: basılan an − (ses gecikmesi + tepki) + kayma. Çalma konumu karede duvar
            // saatiyle ilerlediği için üstte biraz pay var.
            let want = crate::lyric_tap::tap_at(4_000, delay) + 100;
            assert!(l.lines[0].0 >= want && l.lines[0].0 <= want + 700, "ilk satır {} (beklenen ≈{want}, gecikme {delay} ms)", l.lines[0].0);
            assert!(l.lines[0].0 < 4_000, "tepki payı düşülmeli: {:?}", l.lines[0]);
            assert!(l.lines.windows(2).all(|w| w[0].0 <= w[1].0), "zamanlar artan");
            drop(st);
            assert!(h.state().engine.db.get("soz_zaman:1").ok().flatten().is_some() || h.state().engine.db.get(&format!("soz_zaman:{}", track(1).id)).ok().flatten().is_some(), "zamanlama kaydedilmeli");
        }
    }

    /// Büyük oynatıcıdaki "Sıradaki" kartının söz satırı: uzun satır kesilmeden okunur
    /// (sığmazsa küçülür, yine sığmazsa söylenen yeri izleyerek kayar), dolma efekti sürer.
    #[test]
    #[ignore]
    fn now_lyric_preview() {
        for (name, pos, words) in [("kisa", 27_500u64, true), ("uzun-bas", 31_200, true), ("uzun-son", 33_900, true), ("uzun-satir", 32_500, false)] {
            let mut h = smooth_app(vec2(1440.0, 900.0), 1.0);
            let mut t = track(1);
            t.artwork = Some(cover_art());
            playing(&mut h, t, pos, Some(demo_lyrics(words)));
            h.state_mut().now_tab = 0;
            h.state_mut().go(Route::NowPlaying);
            h.run_steps(60);
            save(&mut h, &format!("simdi-soz-{name}"));
        }
    }

    /// Coşku modu: patlama anından birkaç kare sonra (halka, kıvılcım, büyüyen kapak).
    #[test]
    #[ignore]
    fn hype_burst() {
        let mut h = smooth_app(vec2(1440.0, 900.0), 1.0);
        let mut t = track(1);
        t.artwork = Some(cover_art());
        playing(&mut h, t, 40_000, None);
        h.state_mut().hype_on = true;
        h.state_mut().now_tab = 0;
        h.state_mut().go(Route::NowPlaying);
        h.run_steps(60);
        save(&mut h, "cosku-0-sakin");
        let now = h.ctx.input(|i| i.time);
        let cover = h.state().np_cover;
        {
            let app = h.state_mut();
            app.hype.update((0, 0.0), 0, 0, 0.016);
            let b = app.hype.update((1, 1.0), 1, 0, 0.016).unwrap();
            app.hype.burst(cover, b, now, false);
            // Ses yok (test): sahnenin sese tepkisi elle beslenir.
            for _ in 0..30 {
                app.hype.feed(0.75, 0.9, 0.016);
            }
        }
        h.run_steps(8);
        save(&mut h, "cosku-1-patlama");
        h.run_steps(14);
        save(&mut h, "cosku-2-sonra");
    }

    /// Kadran: ana sayfanın tepesinde kendi geçmişinden kurulan istasyonlar. Uçtan uca gider —
    /// veritabanındaki dinlemelerden istasyonlara, oradan çizime.
    #[test]
    #[ignore]
    fn kadran() {
        let mut h = app_with(vec2(1440.0, 900.0), dial_db());
        h.state_mut().go(Route::Home);
        h.run_steps(30);
        for _ in 0..40 {
            if h.state().images.values().all(|u| !u.pending) && !h.state().engine.state.lock().unwrap().stations.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
            h.run_steps(1);
        }
        h.run_steps(20);
        let names: Vec<String> = h.state().engine.state.lock().unwrap().stations.iter().map(|s| s.name.clone()).collect();
        assert!(names.len() >= 3, "kadranda istasyonlar: {names:?}");
        save(&mut h, "kadran");
        // İkinci plakaya basınca kadran oraya döner ve o istasyon çalar.
        h.get_by_label_contains(&names[1]).click();
        h.run_steps(12);
        let ctx = h.state().engine.state.lock().unwrap().context.clone();
        assert_eq!(ctx.map(|c| c.name), Some(names[1].clone()), "basılan istasyon çalmalı");
        h.run_steps(30);
        save(&mut h, "kadran-cevrildi");
    }

    /// Coşku sahnesinin müziğe tepkisi: davul vuruşu, trampet yalaması, hi-hat kıvılcımı ve
    /// tonun rengi ayrı ayrı. (Testte ses yok; algı katmanı elle beslenir.)
    #[test]
    #[ignore]
    fn hype_signals() {
        use crate::audio::SPECTRUM;
        let dt = 1.0 / 60.0;
        let quiet = [-70.0f32; SPECTRUM];
        let band = |lo: f32, hi: f32| -> [f32; SPECTRUM] {
            std::array::from_fn(|i| {
                let f = crate::audio::spectrum_freq(i);
                if f >= lo && f < hi { -8.0 } else { -70.0 }
            })
        };
        for (name, lo, hi) in [("davul", 25.0, 120.0), ("trampet", 300.0, 3000.0), ("hihat", 6000.0, 20000.0)] {
            let mut h = smooth_app(vec2(1440.0, 900.0), 1.0);
            h.state_mut().player_glass = false;
            let mut t = track(1);
            t.artwork = Some(cover_art());
            playing(&mut h, t, 40_000, None);
            h.state_mut().hype_on = true;
            h.state_mut().now_tab = 0;
            h.state_mut().go(Route::NowPlaying);
            h.run_steps(60);
            // Kapak yüklensin: sahnenin rengi kapaktan geliyor.
            for _ in 0..40 {
                if h.state().images.values().all(|u| !u.pending) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
                h.run_steps(1);
            }
            h.run_steps(10);
            let now = h.ctx.input(|i| i.time);
            {
                let app = h.state_mut();
                // 120 BPM'lik bir tempo yakalanmış olsun (ızgara kilitlensin).
                for i in 0..8 {
                    app.sense.beat(now - 4.0 + i as f64 * 0.5);
                }
                // La minör akoru: ışığın rengi tona göre kaysın.
                let mut ch = [0.08f32; 12];
                for pc in [9usize, 0, 4] {
                    ch[pc] = 1.0;
                }
                for _ in 0..120 {
                    app.sense.feed_chroma(&ch, dt);
                }
                // Sessizlikten o bandın vuruşuna.
                for _ in 0..90 {
                    app.sense.feed(&quiet, dt);
                }
                for _ in 0..4 {
                    app.sense.feed(&band(lo, hi), dt);
                }
            }
            h.run_steps(3);
            save(&mut h, &format!("cosku-{name}"));
        }
    }

    /// Plak kapak stili: çalarken (kol plakta, plak dönüyor) ve duraklatınca.
    #[test]
    #[ignore]
    fn vinyl_cover() {
        let mut h = smooth_app(vec2(1440.0, 900.0), 1.0);
        let mut t = track(1);
        t.artwork = Some(cover_art());
        playing(&mut h, t, 40_000, None);
        h.state_mut().cover_vinyl = true;
        h.state_mut().now_tab = 0;
        h.state_mut().go(Route::NowPlaying);
        h.run_steps(120);
        save(&mut h, "plak-caliyor");
        h.state().engine.state.lock().unwrap().playing = false;
        h.run_steps(120);
        save(&mut h, "plak-duraklatildi");
    }

    /// Sanatçı sahneleri: Playboi Carti (vamp) ve Young Thug (slime), birkaç anda.
    #[test]
    #[ignore]
    fn artist_scenes() {
        for (artist, name) in [("Playboi Carti, Pi’erre Bourne", "carti"), ("Young Thug", "thug")] {
            let mut h = smooth_app(vec2(1440.0, 900.0), 1.0);
            let mut t = track(1);
            t.artist = artist.into();
            t.artwork = Some(cover_art());
            playing(&mut h, t, 40_000, None);
            h.state_mut().surprises = true;
            h.state_mut().go(Route::NowPlaying);
            for k in 0..2 {
                h.run_steps(if k == 0 { 150 } else { 200 });
                save(&mut h, &format!("sahne-{name}-{k}"));
            }
        }
    }

    /// Bellek ıslatma: bütün sayfalar ve büyük oynatıcının sekmeleri defalarca dolaşılır; ayak izi
    /// her turda yazılır. Sürekli büyüme sızıntı demektir.
    #[test]
    #[ignore]
    fn memory_soak() {
        let mut h = smooth_app(vec2(1440.0, 900.0), 2.0);
        let mut t = track(1);
        t.artwork = Some(cover_art());
        playing(&mut h, t, 30_000, Some(demo_lyrics(true)));
        h.state_mut().hype_on = true;
        let routes = [Route::Home, Route::Browse, Route::Radio, Route::Library, Route::Albums, Route::Artists, Route::Queue, Route::Stats, Route::NowPlaying];
        let mut samples = Vec::new();
        for round in 0..12 {
            for r in &routes {
                h.state_mut().go(r.clone());
                for tab in [0u8, 1] {
                    h.state_mut().now_tab = tab;
                    h.run_steps(20);
                }
            }
            crate::ui::mem::release();
            let mb = crate::memory_footprint().unwrap_or(0) >> 20;
            println!("tur {round}: {mb} MB");
            samples.push(mb);
        }
        let growth = samples.last().unwrap().saturating_sub(samples[2]);
        assert!(growth < 30, "3. turdan sonra {growth} MB büyüdü: {samples:?}");
    }

    /// Hextech mini oynatıcı: küçük, orta, büyük (dikey) ve geniş; 1× ve 2× ölçek.
    #[test]
    #[ignore]
    fn mini_hextech() {
        let name = std::env::var("SOUNDIFY_MINI_AD").unwrap_or_else(|_| "mini".into());
        for (size, tag) in [(vec2(400.0, 136.0), "kucuk"), (vec2(330.0, 120.0), "en-kucuk"), (vec2(560.0, 230.0), "orta"), (vec2(340.0, 520.0), "buyuk"), (vec2(720.0, 160.0), "genis")] {
            for ppp in [2.0f32] {
                let mut h = smooth_app(size, ppp);
                let _ = h.state().engine.db.set("mini_boyut", &format!("{},{}", size.x, size.y));
                let mut t = track(1);
                t.title = "Sky Fall (feat. Travis Scott)".into();
                t.artist = "Young Thug, Travis Scott".into();
                t.artwork = Some(cover_art());
                playing(&mut h, t, 61_000, Some(demo_lyrics(true)));
                let ctx = h.ctx.clone();
                h.state_mut().toggle_mini(&ctx);
                if let Some(m) = h.state_mut().mini.as_mut() {
                    m.hex = true;
                }
                h.run_steps(60);
                // Kapak arka planda çözülür (hata ayıklama derlemesinde yavaş): hazır olana dek bekle.
                for _ in 0..100 {
                    if h.state().images.values().all(|u| !u.pending) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                    h.run_steps(2);
                }
                h.run_steps(30);
                save(&mut h, &format!("{name}-{tag}"));
            }
        }
    }

    /// Sayfalar: ana sayfa, liste, ayarlar; çalan kapakla (oynatıcı çubuğu ve ışığı görünsün).
    /// Sıralama: liste başlığındaki seçici kapalı/açık ve sıralı liste, kitaplık sıralaması.
    #[test]
    #[ignore]
    fn sort_ui() {
        for (size, ppp, tag) in [(vec2(1440.0, 900.0), 1.0, "masa"), (vec2(390.0, 844.0), 2.0, "tel")] {
            let mut h = smooth_app(size, ppp);
            h.state_mut().player_glass = false;
            until(&mut h, "kayıtlı playlist yüklensin", |a| local_playlists(a).len() == 1);
            let id = local_playlists(h.state())[0].0;
            h.state_mut().go(Route::List(ListId::Local(id)));
            h.run_steps(40);
            save(&mut h, &format!("sirala-{tag}-kapali"));
            let found = h.query_all_by_label("Sırala").next().map(|n| n.click()).is_some();
            assert!(found, "Sırala düğmesi görünmeli ({tag})");
            h.run_steps(30);
            save(&mut h, &format!("sirala-{tag}-acik"));
            // Bir ölçüt seç: panel açık kalır, yön seçicisi çıkar.
            click(&mut h, "Sanatçı, Sonra albüm, sonra şarkı");
            h.run_steps(30);
            save(&mut h, &format!("sirala-{tag}-secili"));
            assert_eq!(h.state().sort, Some((crate::ui::kit::track::SortCol::Artist, true)));
            click(&mut h, "Z → A");
            h.run_steps(20);
            assert_eq!(h.state().sort, Some((crate::ui::kit::track::SortCol::Artist, false)));
            h.key_press(egui::Key::Escape);
            h.run_steps(20);
            save(&mut h, &format!("sirala-{tag}-sanatci"));
        }
    }

    #[test]
    #[ignore]
    fn pages() {
        let mut h = smooth_app(vec2(1440.0, 900.0), 1.0);
        h.state_mut().player_glass = false;
        let mut t = track(1);
        t.artwork = Some(cover_art());
        playing(&mut h, t, 40_000, None);
        until(&mut h, "kayıtlı playlist yüklensin", |a| local_playlists(a).len() == 1);
        let id = local_playlists(h.state())[0].0;
        for (r, name) in [(Route::Home, "ana"), (Route::List(ListId::Local(id)), "liste"), (Route::Settings, "ayarlar")] {
            h.state_mut().go(r);
            for k in [6usize, 60] {
                h.run_steps(k);
                for _ in 0..40 {
                    if h.state().images.values().all(|u| !u.pending) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                    h.run_steps(1);
                }
                save(&mut h, &format!("sayfa-{name}-{k}"));
            }
        }
    }

    /// Chill Vibes (üst sekmeler, kapaklı kenar çubuğu, afiş, tam genişlik oynatıcı): referansla
    /// (design/refs/2-chill-vibes.webp) yan yana bakmak için.
    #[test]
    #[ignore]
    fn chill_pages() {
        for (size, tag) in [(vec2(1920.0, 1080.0), "genis"), (vec2(1280.0, 800.0), "dar")] {
            let mut h = smooth_app(size, 1.0);
            let ctx = h.ctx.clone();
            h.state_mut().set_theme_pref(&ctx, crate::ui::ThemePref::Named("chill".into()));
            h.state_mut().set_activity(true);
            let mut t = track(1);
            t.artwork = Some(cover_art());
            playing(&mut h, t, 40_000, None);
            until(&mut h, "kayıtlı playlist yüklensin", |a| local_playlists(a).len() == 1);
            let id = local_playlists(h.state())[0].0;
            for (r, name) in [(Route::List(ListId::Local(id)), "liste"), (Route::Home, "ana"), (Route::Settings, "ayarlar")] {
                h.state_mut().go(r);
                h.run_steps(60);
                for _ in 0..40 {
                    if h.state().images.values().all(|u| !u.pending) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                    h.run_steps(1);
                }
                save(&mut h, &format!("chill-{tag}-{name}"));
            }
        }
    }

    /// Chill Vibes'ta her rota kendi ekranıyla çizilir: hiçbiri çökmez, metinler üst üste binmez.
    #[test]
    fn chill_draws_every_route() {
        let mut h = smooth_app(vec2(1440.0, 900.0), 1.0);
        let ctx = h.ctx.clone();
        h.state_mut().set_theme_pref(&ctx, crate::ui::ThemePref::Named("chill".into()));
        h.run_steps(5);
        assert!(crate::ui::chill::active(), "Chill etkin");
        until(&mut h, "kayıtlı playlist yüklensin", |a| local_playlists(a).len() == 1);
        let id = local_playlists(h.state())[0].0;
        let routes = [
            Route::Home,
            Route::Search,
            Route::Browse,
            Route::Category("spotify:page:yok".into()),
            Route::Radio,
            Route::Podcasts,
            Route::Library,
            Route::List(ListId::Local(id)),
            Route::List(ListId::LikedAll),
            Route::MadeForYou,
            Route::NewReleases,
            Route::Albums,
            Route::Album("yok".into()),
            Route::Artists,
            Route::Artist("ad:Yok".into()),
            Route::Discography("ad:Yok".into()),
            Route::NowPlaying,
            Route::Queue,
            Route::Profile,
            Route::Stats,
            Route::Settings,
        ];
        for r in routes {
            h.state_mut().go(r.clone());
            h.run_steps(8);
            assert_eq!(h.state().nav.cur, r);
        }
    }

    /// Chill afişinde referanstaki gibi yalnız ⋯ ve iğne var; afişten kalkan eylemler (karıştır,
    /// kapak, listede ara) ⋯ menüsünde duruyor ve "Listede ara" tablo başlığında aramayı açıyor.
    #[test]
    fn chill_banner_keeps_actions() {
        let mut h = smooth_app(vec2(1440.0, 900.0), 1.0);
        let ctx = h.ctx.clone();
        h.state_mut().set_theme_pref(&ctx, crate::ui::ThemePref::Named("chill".into()));
        until(&mut h, "kayıtlı playlist yüklensin", |a| local_playlists(a).len() == 1);
        let id = local_playlists(h.state())[0].0;
        h.state_mut().go(Route::List(ListId::Local(id)));
        until(&mut h, "parçalar", |a| !a.tracks_of(&ListId::Local(id)).0.is_empty());
        h.run_steps(40);
        let banner_bottom = h.state().shell.main.top() + crate::ui::chill::spec::BANNER_H;
        assert!(h.query_all_by_label("Karıştır").all(|n| n.rect().top() > banner_bottom), "afişte karıştır düğmesi yok (menüde)");
        h.query_all_by_label("Diğer seçenekler").find(|n| n.rect().top() < banner_bottom).expect("afişte ⋯").click();
        h.run_steps(12);
        for l in ["Karıştırarak çal", "Kapağı değiştir…", "Listede ara"] {
            assert!(h.query_all_by_label(l).next().is_some(), "⋯ menüsünde “{l}” yok");
        }
        click(&mut h, "Listede ara");
        h.run_steps(30);
        assert!(h.query_all_by_label("Listede ara").any(|n| n.rect().top() > banner_bottom && n.rect().top() < banner_bottom + 80.0), "tablo başlığında arama kutusu açılmadı");
    }

    /// Chill ekranları için renkli deneme kapakları (her biri başka renk tonunda).
    pub(super) fn tinted_cover(k: usize) -> String {
        let dir = std::env::temp_dir().join("soundify-test-kapak");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(format!("renk-{k}.png"));
        if !path.exists() {
            let hue = (k as f32 * 0.137).fract();
            let rgb = |h: f32, l: f32| {
                let c = |n: f32| {
                    let k = (n + h * 12.0) % 12.0;
                    l - 0.45 * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
                };
                [c(0.0), c(8.0), c(4.0)]
            };
            let img = image::RgbImage::from_fn(400, 400, |x, y| {
                let (fx, fy) = (x as f32 / 400.0, y as f32 / 400.0);
                let d = ((fx - 0.35 - 0.3 * hue).powi(2) + (fy - 0.4).powi(2)).sqrt();
                let a = rgb(hue, 0.55 - 0.25 * fy);
                let b = rgb((hue + 0.12).fract(), 0.7);
                let t = (1.0 - d * 2.2).clamp(0.0, 1.0);
                image::Rgb([0, 1, 2].map(|i| ((a[i] * (1.0 - t) + b[i] * t) * 255.0).clamp(0.0, 255.0) as u8))
            });
            img.save(&path).unwrap();
        }
        format!("file://{}", path.display())
    }

    /// Kapak: `SOUNDIFY_TEST_PHOTOS=<dizin>` verilirse oradaki gerçek fotoğraflar (`00.jpg`…,
    /// ekran görüntüsünü referansla karşılaştırmak için; depoya girmez), yoksa renkli kapak.
    pub(super) fn test_cover(k: usize) -> String {
        if let Some(dir) = std::env::var_os("SOUNDIFY_TEST_PHOTOS") {
            let n = std::fs::read_dir(&dir).map(|d| d.filter_map(Result::ok).filter(|e| e.path().extension().is_some_and(|x| x == "jpg")).count()).unwrap_or(0);
            if n > 0 {
                return format!("file://{}", std::path::Path::new(&dir).join(format!("{:02}.jpg", k % n)).display());
            }
        }
        tinted_cover(k)
    }

    /// Gerçek fotoğraflarla gelen parça adları (`liste.tsv`: adres, ad, sanatçı, albüm, süre).
    fn test_names() -> Option<Vec<(String, String, String, u64)>> {
        let dir = std::env::var_os("SOUNDIFY_TEST_PHOTOS")?;
        let text = std::fs::read_to_string(std::path::Path::new(&dir).join("liste.tsv")).ok()?;
        let v: Vec<_> = text
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.len() >= 5).then(|| (f[1].to_string(), f[2].to_string(), f[3].to_string(), f[4].parse().unwrap_or(180_000)))
            })
            .collect();
        (v.len() >= 16).then_some(v)
    }

    /// Chill ekranlarının verisi: kapaklı 16 parçalık "Chill Vibes" listesi, birkaç liste daha,
    /// dinleme geçmişi (sık dinlenen sanatçılar dolsun).
    fn chill_db() -> Arc<Db> {
        let db = Db::in_memory().unwrap();
        let names = [
            ("Yaz Akşamı", "Deniz Kıyısı", "Sahil"),
            ("Günaydın", "Kuzey Rüzgârı", "Mezuniyet"),
            ("Yanıyor", "Mavi Saat", "Mavi Saat"),
            ("Kirli Bilgisayar (feat. Bulut)", "Lale Ay, Bulut", "Kirli Bilgisayar"),
            ("Pembe Hayat", "Gece Jones", "Portfolyo"),
            ("Kötü Çocuk", "Ela Bilge", "Uyuyunca Nereye Gideriz"),
            ("Kasırga", "Kuzey Rüzgârı", "Donda"),
            ("Zor Zamanlar", "Roberta Akın", "İlk Çekim"),
            ("Sakin Deniz", "Deniz Kıyısı", "Sahil"),
            ("Yağmur Sesi", "Mavi Saat", "Mavi Saat"),
            ("Eski Plak", "Gece Jones", "Portfolyo"),
            ("Pazar Sabahı", "Ela Bilge", "Uyuyunca Nereye Gideriz"),
            ("Işıklar", "Lale Ay", "Kirli Bilgisayar"),
            ("Son Vapur", "Roberta Akın", "İlk Çekim"),
            ("Kuşlar", "Deniz Kıyısı", "Sahil"),
            ("Yıldız Tozu", "Kuzey Rüzgârı", "Mezuniyet"),
        ];
        let names: Vec<(String, String, String, u64)> = test_names().map(|v| v.into_iter().take(16).collect()).unwrap_or_else(|| names.iter().enumerate().map(|(i, (t, a, al))| (t.to_string(), a.to_string(), al.to_string(), 150_000 + (i as u64 * 37_000) % 200_000)).collect());
        let tracks: Vec<Track> = names
            .iter()
            .enumerate()
            .map(|(i, (t, a, al, d))| Track {
                title: t.clone(),
                artist: a.clone(),
                album: al.clone(),
                duration_ms: *d,
                artist_id: format!("sc-user:{}", a.len()),
                artwork: Some(test_cover(i)),
                ..Track::stub(Source::SoundCloud, format!("{}", 2000 + i))
            })
            .collect();
        db.upsert_tracks(&tracks).unwrap();
        let id = db.create_playlist("Chill Vibes", "Sakin bir akşam için").unwrap();
        db.add_to_playlist(id, &tracks).unwrap();
        for (k, name) in ["Keyif Hitleri", "Odak Modu", "Hafta Sonu", "Sabah Enerjisi", "Rahatla", "Spor"].iter().enumerate() {
            let p = db.create_playlist(name, "").unwrap();
            db.add_to_playlist(p, &tracks[k..k + 3 + k]).unwrap();
        }
        for (i, t) in tracks.iter().enumerate() {
            for _ in 0..(1 + (i * 7) % 5) {
                let play = db.play_started(t, "").unwrap();
                db.play_finished(play, 90_000).unwrap();
            }
        }
        Arc::new(db)
    }

    /// Chill hareketleri kare kare: listeden listeye geçişte afiş fotoğrafının çapraz sönmesi
    /// ve başlığın çıkışı; tablo kaydırılınca afişin daralması. `SOUNDIFY_TEST_SHOTS` ile.
    #[test]
    #[ignore]
    fn chill_motion() {
        let mut h = smooth_app_with(vec2(1920.0, 1080.0), 1.0, chill_db());
        let ctx = h.ctx.clone();
        h.state_mut().set_theme_pref(&ctx, crate::ui::ThemePref::Named("chill".into()));
        h.state_mut().set_activity(true);
        until(&mut h, "listeler yüklensin", |a| local_playlists(a).len() == 7);
        let lists = local_playlists(h.state());
        let a = lists.iter().find(|p| p.1 == "Chill Vibes").unwrap().0;
        let b = lists.iter().find(|p| p.1 == "Odak Modu").unwrap().0;
        let settle = |h: &mut Harness<'static, App>| {
            h.run_steps(30);
            for _ in 0..60 {
                if h.state().images.values().all(|u| !u.pending) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
                h.run_steps(1);
            }
            h.run_steps(60);
        };
        h.state_mut().go(Route::List(ListId::Local(b)));
        until(&mut h, "b parçaları", |app| !app.tracks_of(&ListId::Local(b)).0.is_empty());
        settle(&mut h);
        h.state_mut().go(Route::List(ListId::Local(a)));
        until(&mut h, "a parçaları", |app| app.tracks_of(&ListId::Local(a)).0.len() == 16);
        settle(&mut h);
        // a → b: kareler 2, 8, 16, 40 (60 kare/sn).
        h.state_mut().go(Route::List(ListId::Local(b)));
        let mut at = 0;
        for f in [2, 8, 16, 40] {
            h.run_steps(f - at);
            at = f;
            save(&mut h, &format!("hareket-gecis-{f:02}"));
        }
        settle(&mut h);
        h.state_mut().go(Route::List(ListId::Local(a)));
        settle(&mut h);
        h.hover_at(egui::pos2(900.0, 700.0));
        for (k, steps) in [(1, 2), (2, 3)] {
            for _ in 0..steps {
                h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -40.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
                h.run_steps(2);
            }
            h.run_steps(30);
            save(&mut h, &format!("hareket-daralma-{k}"));
        }
    }

    /// Chill Vibes'ın kendi ekranları (dolu veriyle): referansla yan yana bakmak için.
    /// `SOUNDIFY_CHILL=<ad,ad>` yalnız o ekranları çeker.
    #[test]
    #[ignore]
    fn chill_screens() {
        let only: Option<Vec<String>> = std::env::var("SOUNDIFY_CHILL").ok().map(|v| v.split(',').map(str::to_string).collect());
        for (size, tag) in [(vec2(1920.0, 1080.0), "genis"), (vec2(1280.0, 800.0), "dar")] {
            let mut h = smooth_app_with(size, 1.0, chill_db());
            let ctx = h.ctx.clone();
            h.state_mut().set_theme_pref(&ctx, crate::ui::ThemePref::Named("chill".into()));
            h.state_mut().set_activity(true);
            until(&mut h, "listeler yüklensin", |a| local_playlists(a).len() == 7);
            let id = local_playlists(h.state()).iter().find(|p| p.1 == "Chill Vibes").unwrap().0;
            h.state_mut().go(Route::List(ListId::Local(id)));
            until(&mut h, "liste parçaları gelsin", |a| a.tracks_of(&ListId::Local(id)).0.len() == 16);
            let (tracks, _, _) = h.state().tracks_of(&ListId::Local(id));
            let tracks = tracks.to_vec();
            {
                let mut st = h.state().engine.state.lock().unwrap();
                st.album_pages.insert(
                    "deneme-album".into(),
                    crate::model::AlbumPage {
                        id: "spotify:album:deneme".into(),
                        name: "Mavi Saat".into(),
                        artist: "Mavi Saat".into(),
                        artist_key: "deneme-sanatci".into(),
                        kind: "Albüm",
                        year: Some(2024),
                        date: "14 Temmuz 2024".into(),
                        label: "Deneme Plak".into(),
                        image: Some(test_cover(2)),
                        tracks: tracks[..9].to_vec(),
                        artists: vec![("Mavi Saat".into(), "deneme-sanatci".into())],
                        copyright: vec!["© 2024 Deneme Plak".into(), "℗ 2024 Deneme Plak".into()],
                    },
                );
                st.artist_pages.insert(
                    "deneme-sanatci".into(),
                    crate::model::ArtistPage {
                        key: "deneme-sanatci".into(),
                        name: "Mavi Saat".into(),
                        image: Some(test_cover(5)),
                        top: tracks[2..8].to_vec(),
                        top_plays: vec![48_200_000, 31_000_000, 22_400_000, 9_800_000, 4_100_000, 1_200_000],
                        monthly: Some(12_400_000),
                        followers: Some(3_200_000),
                        verified: true,
                        following: Some(false),
                        bio: "Deneme sanatçısı: sakin akşamlar için şarkılar yapıyor.".into(),
                        latest_release: Some(crate::model::AlbumCard { id: "spotify:album:son".into(), name: "Son Yayın".into(), year: Some(2026), kind: "Single", image: Some(test_cover(9)), date: "11 Eylül 2026".into(), ..Default::default() }),
                        albums: (0..6).map(|k| crate::model::AlbumCard { id: format!("spotify:album:d{k}"), name: format!("Yayın {}", k + 1), year: Some(2018 + k as i32), kind: "Albüm", image: Some(test_cover(k + 3)), ..Default::default() }).collect(),
                        ..Default::default()
                    },
                );
            }
            {
                // Sık dinlenen sanatçılar (motor bunu kütüphaneden kurar; testte elle).
                let mut seen = Vec::new();
                let mut st = h.state().engine.state.lock().unwrap();
                st.top_artists = tracks
                    .iter()
                    .enumerate()
                    .filter_map(|(i, t)| {
                        let name = t.artist.split(',').next().unwrap_or("").trim().to_string();
                        if seen.contains(&name) {
                            return None;
                        }
                        seen.push(name.clone());
                        Some(crate::model::ArtistInfo { key: format!("sc-user:{}", name.len()), name, source: Source::SoundCloud, image: Some(test_cover(i + 16)), tracks: 40u32.saturating_sub(i as u32 * 3).max(1), albums: 9 - (i as u32 % 7) })
                    })
                    .collect();
            }
            // `SOUNDIFY_CHILL_PARCA=<n>`: çalan parça (renkli kapakla bakmak için).
            let pick = std::env::var("SOUNDIFY_CHILL_PARCA").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0).min(tracks.len() - 1);
            let t = tracks[pick].clone();
            playing(&mut h, t, 57_000, None);
            let routes = [
                (Route::List(ListId::Local(id)), "liste"),
                (Route::Album("deneme-album".into()), "album"),
                (Route::Library, "kutuphane"),
                (Route::Albums, "albumler"),
                (Route::Artists, "sanatcilar"),
                (Route::Artist("deneme-sanatci".into()), "sanatci"),
                (Route::Home, "ana"),
                (Route::NowPlaying, "simdi"),
                (Route::Queue, "kuyruk"),
                (Route::Stats, "istatistik"),
                (Route::Settings, "ayarlar"),
                (Route::Profile, "profil"),
                (Route::Search, "arama"),
                (Route::Radio, "radyo"),
            ];
            for (r, name) in routes {
                if only.as_ref().is_some_and(|o| !o.iter().any(|x| x == name)) {
                    continue;
                }
                h.state_mut().go(r);
                h.run_steps(60);
                for _ in 0..60 {
                    if h.state().images.values().all(|u| !u.pending) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                    h.run_steps(1);
                }
                h.run_steps(5);
                save(&mut h, &format!("chill2-{tag}-{name}"));
            }
            // Üst çubuktaki ⋯ menüsü (Chill'in kendi menüsü) ve Görünüm → Chill Vibes.
            if tag == "genis" && only.as_ref().is_none_or(|o| o.iter().any(|x| x == "menu")) {
                h.state_mut().go(Route::Home);
                h.run_steps(30);
                h.get_by_label("Ayarlar ve istatistikler").click();
                h.run_steps(30);
                save(&mut h, "chill2-genis-menu");
                h.key_press(egui::Key::Escape);
                h.run_steps(10);
            }
            if tag == "genis" && only.as_ref().is_none_or(|o| o.iter().any(|x| x == "gorunum")) {
                h.set_size(vec2(1920.0, 2300.0));
                h.state_mut().settings_anchor = Some("arayuz");
                h.state_mut().go(Route::Settings);
                h.run_steps(60);
                save(&mut h, "chill2-genis-gorunum");
                h.set_size(size);
            }
        }
    }

    /// Komut paleti: boş ve yazılmış hali.
    #[test]
    #[ignore]
    fn palette_shot() {
        let mut h = smooth_app(vec2(1440.0, 900.0), 1.0);
        h.state_mut().open_palette();
        h.run_steps(20);
        save(&mut h, "palet-bos");
        h.state_mut().palette.as_mut().unwrap().query = "ayar".into();
        h.run_steps(20);
        save(&mut h, "palet-ayar");
    }

    /// Ayarların bölümleri (masaüstü ve telefon): denetimler satırlara düzgün oturuyor mu.
    #[test]
    #[ignore]
    fn settings_sections() {
        for (size, ppp, tag) in [(vec2(1440.0, 900.0), 1.0, "masa"), (vec2(390.0, 844.0), 2.0, "tel")] {
            let mut h = smooth_app(size, ppp);
            h.state_mut().player_glass = false;
            for cat in ["depolama", "arayuz", "performans", "baslangic", "kisayollar", "calma", "eklentiler", "hakkinda"] {
                h.state_mut().settings_anchor = Some(cat);
                h.state_mut().go(Route::Settings);
                h.run_steps(40);
                // "Hakkında"da lisans listesi açık çizilsin (satırların arasına doğru otursun).
                if cat == "hakkinda" && h.query_all_by_label(t!("ayarlar.goster")).next().is_some() {
                    click(&mut h, t!("ayarlar.goster"));
                    h.run_steps(20);
                }
                save(&mut h, &format!("ayar-{tag}-{cat}"));
            }
        }
    }

    /// Kurulum ekranının adımları, iki pencere boyunda.
    #[test]
    #[ignore]
    fn setup_steps() {
        for (size, tag) in [(vec2(1440.0, 900.0), "buyuk"), (vec2(900.0, 640.0), "kucuk")] {
            let mut h = smooth_app(size, 1.0);
            for step in 0..4usize {
                h.state_mut().setup = Some(crate::ui::pages::setup::Setup::at(step));
                h.run_steps(40);
                save(&mut h, &format!("kurulum-{tag}-{step}"));
            }
        }
    }

    /// SoundCloud yorum şeridi ve yorumlar sekmesi.
    #[test]
    #[ignore]
    fn soundcloud_comments() {
        let mut h = smooth_app(vec2(1440.0, 900.0), 1.0);
        let mut t = track(1);
        t.artwork = Some(cover_art());
        let id = t.id.clone();
        playing(&mut h, t, 41_000, None);
        {
            let mut st = h.state().engine.state.lock().unwrap();
            let c = |user: &str, body: &str, at: u64| crate::model::Comment { user: user.into(), avatar: None, body: body.into(), at_ms: at };
            st.comments = Some((id.clone(), Ok(vec![c("deniz", "bu drop inanılmaz", 12_000), c("melo", "kim 2026'da dinliyor 🔥", 39_500), c("aras", "ses tasarımı çok temiz", 40_200), c("zeyn", "loop", 90_000)])));
            st.waveform = Some((id, (0..180).map(|i| 0.3 + 0.6 * ((i as f32 * 0.21).sin().abs())).collect()));
        }
        h.state_mut().now_tab = 0;
        h.state_mut().go(Route::NowPlaying);
        h.run_steps(30);
        save(&mut h, "yorum-serit-1");
        h.run_steps(120);
        save(&mut h, "yorum-serit-2");
        h.state_mut().now_tab = 2;
        h.run_steps(30);
        save(&mut h, "yorum-liste");
    }

    /// Sanatçı fotoğrafı zemini, fotoğraflar gelmeden (kapak zeminine düşer): köşeler kartın
    /// yuvarlak biçiminde kalmalı.
    #[test]
    #[ignore]
    fn artist_backdrop_loading() {
        let mut h = smooth_app(vec2(1440.0, 900.0), 2.0);
        let mut t = track(1);
        t.artwork = Some(cover_art());
        playing(&mut h, t, 41_000, None);
        let _ = h.state().engine.db.set("simdi_zemin", "sanatci");
        h.state_mut().go(Route::NowPlaying);
        h.run_steps(60);
        for _ in 0..60 {
            if h.state().images.values().all(|u| !u.pending) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
            h.run_steps(2);
        }
        h.run_steps(20);
        save(&mut h, "sanatci-zemin-yukleniyor");
    }

    /// Oynatıcı çubuğu: hap biçimli kart, çevresinde koyu kutu yok (ana sayfa ve liste).
    #[test]
    #[ignore]
    fn player_bar_pill() {
        for (route, name) in [(Route::Home, "cubuk-ana"), (Route::Library, "cubuk-kitaplik")] {
            let mut h = smooth_app(vec2(1440.0, 900.0), 1.0);
            let mut t = track(1);
            t.artwork = Some(cover_art());
            playing(&mut h, t, 41_000, None);
            let _ = h.state().engine.db.set("oynatici_zemin", "duz");
            h.state_mut().player_glass = false;
            h.state_mut().go(route);
            h.run_steps(40);
            for _ in 0..60 {
                if h.state().images.values().all(|u| !u.pending) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
                h.run_steps(2);
            }
            h.run_steps(4);
            save(&mut h, name);
        }
    }

    /// "Temalar" zeminleri: kum tepeleri ve renk ağı (eski kv'ler kum tepelerine düşer).
    #[test]
    #[ignore]
    fn theme_backdrops() {
        for (key, name) in [("kumul", "kumul"), ("aurora", "eski-aurora"), ("renk_agi", "renk-agi")] {
            let mut h = smooth_app(vec2(1440.0, 900.0), 1.0);
            let _ = h.state().engine.db.set("simdi_zemin", key);
            let mut t = track(1);
            t.artwork = Some(cover_art());
            playing(&mut h, t, 40_000, None);
            h.state_mut().go(Route::NowPlaying);
            // Zeminin rengi kapaktan gelir: kapak yüklenmeden çekilen görüntü gerçeği göstermez.
            for _ in 0..200 {
                h.run_steps(2);
                if h.state().images.values().all(|u| !u.pending) {
                    break;
                }
            }
            h.run_steps(90);
            save(&mut h, &format!("zemin-{name}"));
        }
    }

    /// Telefon düzeni (390×844, 2×): ana sayfa, ara, kitaplık, liste, büyük oynatıcı, sözler, ayarlar.
    #[test]
    #[ignore]
    fn mobile_pages() {
        let mut h = smooth_app(vec2(390.0, 844.0), 2.0);
        h.state_mut().player_glass = false;
        let mut t = track(1);
        t.artwork = Some(cover_art());
        playing(&mut h, t, 30_000, Some(demo_lyrics(true)));
        until(&mut h, "kayıtlı playlist yüklensin", |a| local_playlists(a).len() == 1);
        let id = local_playlists(h.state())[0].0;
        let pages = [(Route::Home, "ana", 0u8), (Route::Search, "ara", 0), (Route::Library, "kitaplik", 0), (Route::List(ListId::Local(id)), "liste", 0), (Route::NowPlaying, "oynatici", 0), (Route::NowPlaying, "sozler", 1), (Route::Settings, "ayarlar", 0), (Route::Artist("sc-user:1".into()), "sanatci", 0), (Route::Profile, "profil", 0)];
        for (r, name, tab) in pages {
            h.state_mut().now_tab = tab;
            h.state_mut().go(r);
            h.run_steps(40);
            for _ in 0..40 {
                if h.state().images.values().all(|u| !u.pending) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(40));
                h.run_steps(1);
            }
            h.run_steps(10);
            save(&mut h, &format!("mobil-{name}"));
        }
        // Parça menüsü telefonda alttan açılır.
        h.state_mut().go(Route::List(ListId::Local(id)));
        h.run_steps(20);
        h.query_all_by_label("Parça 2").next().expect("satır").click_secondary();
        h.run_steps(20);
        save(&mut h, "mobil-menu");
        h.state_mut().dialog = None;
        // Ayarlar: kategori listesi ve bir kategori.
        h.state_mut().go(Route::Settings);
        h.state_mut().settings_detail = false;
        h.run_steps(20);
        save(&mut h, "mobil-ayarlar-liste");
        h.state_mut().settings_cat = "arayuz";
        h.state_mut().settings_detail = true;
        h.run_steps(20);
        save(&mut h, "mobil-ayarlar-gorunum");
        // Kurulum adımları.
        for (step, name) in [(0usize, "kurulum-1"), (1, "kurulum-2"), (2, "kurulum-3")] {
            h.state_mut().setup = Some(crate::ui::pages::setup::Setup::at(step));
            h.run_steps(30);
            save(&mut h, &format!("mobil-{name}"));
        }
        h.state_mut().setup = None;
    }

    /// İstatistikler telefon genişliğinde (390 pt): kartlar tek sütun, süzgeçler alt alta,
    /// içe aktarma kartı dokunulabilir. Sayfa boyunca kaydırılıp birkaç kare alınır.
    #[test]
    #[ignore]
    fn stats_on_phone() {
        stats_shots(vec2(390.0, 844.0), "ist-tel", 12);
    }

    #[test]
    #[ignore]
    fn stats_on_desktop() {
        stats_shots(vec2(1440.0, 900.0), "ist-masa", 9);
    }

    #[test]
    #[ignore]
    fn stats_filtered_by_artist() {
        stats_shots_with(vec2(1440.0, 900.0), "ist-suz", 3, Some(("young thug", "Young Thug")));
    }

    fn stats_shots(size: egui::Vec2, name: &str, pages: usize) {
        stats_shots_with(size, name, pages, None);
    }

    fn stats_shots_with(size: egui::Vec2, name: &str, pages: usize, filter: Option<(&str, &str)>) {
        let mut h = smooth_app(size, if size.x < 600.0 { 2.0 } else { 1.0 });
        if let Some((k, d)) = filter {
            crate::ui::pages::stats::dev_filter(&h.ctx, k, d);
        }
        // Biraz geçmiş: son 60 gün, birkaç sanatçı.
        let now = chrono::Utc::now().timestamp_millis();
        let rows: Vec<crate::history::HistoryRow> = (0..400)
            .map(|i| crate::history::HistoryRow { ts: now - (i as i64 % 60) * 86_400_000 - (i as i64 * 7_919 % 80_000_000), ms: if i % 9 == 0 { 12_000 } else { 150_000 + (i as u64 * 37 % 90_000) }, title: format!("Parça {}", i % 23), artist: ["Young Thug", "Playboi Carti", "Lil Durk", "Gunna", "Future"][i % 5].into(), album: format!("Albüm {}", i % 7), uri: format!("spotify:track:t{}", i % 23), extended: false })
            .collect();
        h.state().engine.db.import_history(&rows).unwrap();
        h.state_mut().go(Route::Stats);
        for _ in 0..80 {
            h.run_steps(2);
            std::thread::sleep(Duration::from_millis(10));
        }
        save(&mut h, &format!("{name}-1"));
        for k in 2..=pages {
            h.hover_at(egui::pos2(size.x / 2.0, size.y * 0.6));
            for _ in 0..6 {
                h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -110.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
                h.run_steps(2);
            }
            h.run_steps(40);
            save(&mut h, &format!("{name}-{k}"));
        }
    }

    /// İçe aktarma kartı: kapsanan aralık ve "yalnız son 1 yıl" uyarısı (sayfanın en altı).
    #[test]
    #[ignore]
    fn stats_import_card() {
        for (size, name) in [(vec2(1440.0, 900.0), "aktar-masa"), (vec2(390.0, 844.0), "aktar-tel")] {
            let mut h = smooth_app(size, if size.x < 600.0 { 2.0 } else { 1.0 });
            let now = chrono::Utc::now().timestamp_millis();
            let rows: Vec<crate::history::HistoryRow> = (0..400)
                .map(|i| crate::history::HistoryRow { ts: now - (i as i64 % 300) * 86_400_000, ms: 150_000, title: format!("Parça {}", i % 23), artist: "Young Thug".into(), album: String::new(), uri: format!("spotify:track:t{}", i % 23), extended: false })
                .collect();
            h.state().engine.db.import_history(&rows).unwrap();
            h.state_mut().go(Route::Stats);
            for _ in 0..60 {
                h.run_steps(2);
                std::thread::sleep(Duration::from_millis(10));
            }
            h.hover_at(egui::pos2(size.x / 2.0, size.y * 0.6));
            for _ in 0..200 {
                h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -220.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
                h.run_steps(1);
            }
            h.run_steps(40);
            save(&mut h, name);
        }
    }

    /// "Yenilikler" penceresi: açılırken (konfeti, maddeler sırayla) ve oturmuş hâli; telefon da.
    #[test]
    #[ignore]
    fn whats_new_popup() {
        for (size, name) in [(vec2(1440.0, 900.0), "yenilik-masa"), (vec2(390.0, 844.0), "yenilik-tel")] {
            let mut h = smooth_app(size, if size.x < 600.0 { 2.0 } else { 1.0 });
            h.state_mut().whats_new = Some(crate::ui::whats_new::WhatsNew::recent());
            h.run_steps(14);
            save(&mut h, &format!("{name}-acilis"));
            h.run_steps(90);
            save(&mut h, &format!("{name}-tam"));
        }
    }

    /// Açılış ekranı (SOUNDIFY_ACILIS=dur ile): logo belirirken ve dururken; telefon da.
    #[test]
    #[ignore]
    fn splash_screen() {
        for (size, name) in [(vec2(1440.0, 900.0), "acilis-masa"), (vec2(390.0, 844.0), "acilis-tel")] {
            let mut h = smooth_app(size, if size.x < 600.0 { 2.0 } else { 1.0 });
            h.run_steps(4);
            save(&mut h, name);
        }
    }

    /// Arama "drake": en iyi sonuç kartı (tür hapı), yanında parçalar, altta sanatçılar;
    /// varsayılan, sıkı yoğunluk ve Chill.
    #[test]
    #[ignore]
    fn search_best_result() {
        for (look, size) in [("varsayilan", vec2(1440.0, 900.0)), ("sik", vec2(1440.0, 900.0)), ("chill", vec2(1920.0, 1080.0))] {
            let mut h = smooth_app(size, 1.0);
            let ctx = h.ctx.clone();
            match look {
                "sik" => h.state_mut().set_density_pref(&ctx, Some(crate::ui::theme::Density::Compact)),
                "chill" => h.state_mut().set_theme_pref(&ctx, crate::ui::ThemePref::Named("chill".into())),
                _ => {}
            }
            seed_search(&mut h, "drake");
            h.run_steps(40);
            save(&mut h, &format!("arama-drake-{look}"));
        }
    }

    /// Ayarlar → Parça girişleri: uzun adlı, sanatçısız ve adsız girişler; varsayılan ve Chill.
    #[test]
    #[ignore]
    fn settings_intros() {
        for look in ["varsayilan", "chill"] {
            let mut h = smooth_app_with(vec2(1440.0, 900.0), 1.0, intro_db());
            let ctx = h.ctx.clone();
            if look == "chill" {
                h.state_mut().set_theme_pref(&ctx, crate::ui::ThemePref::Named("chill".into()));
            }
            h.state_mut().player_glass = false;
            open_intros(&mut h);
            save(&mut h, &format!("ayar-girisler-{look}"));
        }
    }

    /// Elle zamanlama: dokunma adımı (şu an / sıradaki / gelecek satırlar) ve gözden geçirme
    /// (kayma ve önizleme); masaüstü ve telefon.
    #[test]
    #[ignore]
    fn lyric_tap_steps() {
        for (size, ppp, name) in [(vec2(1440.0, 900.0), 1.0, "genis"), (vec2(390.0, 844.0), 2.0, "telefon")] {
            let mut h = smooth_app(size, ppp);
            let mut l = demo_lyrics(false);
            l.synced = false;
            for (at, _) in &mut l.lines {
                *at = 0;
            }
            playing(&mut h, track(1), 0, Some(l.clone()));
            h.state_mut().now_tab = 1;
            h.state_mut().go(Route::NowPlaying);
            h.run_steps(30);
            let now = h.state().now();
            h.state_mut().start_tap(&l, &now);
            h.run_steps(30);
            save(&mut h, &format!("elle-1-giris-{name}"));
            for pos in [13_000u64, 17_200] {
                h.state().engine.state.lock().unwrap().set_position(pos);
                h.run_steps(2);
                click(&mut h, "Şimdi");
            }
            h.state().engine.state.lock().unwrap().set_position(18_000);
            h.run_steps(20);
            save(&mut h, &format!("elle-2-dokunma-{name}"));
            click(&mut h, "Bitir");
            click(&mut h, "Daha geç");
            click(&mut h, "Daha geç");
            click(&mut h, "Daha geç");
            h.state().engine.state.lock().unwrap().set_position(17_500);
            h.run_steps(20);
            save(&mut h, &format!("elle-3-kontrol-{name}"));
        }
    }
}

/// Arama sonuçlarını motora koy (çevrimdışı motor aramaz): "Drake" adlı sanatçı en iyi sonuç,
/// uzun adlı altı parça, birkaç sanatçı ve albüm.
fn seed_search(h: &mut Harness<'static, App>, q: &str) {
    use crate::model::{AlbumCard, ArtistRef, SearchResults};
    let tracks: Vec<Track> = (1..=6)
        .map(|i| Track { title: format!("Drake şarkısı {i} (feat. Çok Uzun Adlı Bir Konuk Sanatçı)"), artist: format!("Drake, Konuk {i}"), album: format!("Albüm {i}"), ..track(i) })
        .collect();
    let artists = vec![
        ArtistRef { key: "sc-user:777".into(), name: "Drake".into(), image: None },
        ArtistRef { key: "spotify:artist:dr1".into(), name: "Drake Bell".into(), image: None },
        ArtistRef { key: "spotify:artist:dr2".into(), name: "Drake White".into(), image: None },
    ];
    let albums = (1..=3i32).map(|i| AlbumCard { source: Source::Spotify, id: format!("spotify:album:d{i}"), name: format!("Drake Albümü {i}"), year: Some(2015 + i), kind: "Albüm", ..Default::default() }).collect();
    {
        let mut st = h.state().engine.state.lock().unwrap();
        st.search = SearchResults { query: q.into(), artists, albums, playlists: Vec::new(), partial: None };
        st.search_loading = false;
        st.lists.insert(ListId::Search, engine::ListState { tracks: Arc::new(tracks), loading: false, error: None });
    }
    let app = h.state_mut();
    app.search = q.into();
    // Arama zaten yapılmış sayılsın (motora yeni arama gitmesin, sonuçlar silinmesin).
    app.last_search = q.into();
    app.search_tab = crate::ui::pages::search::Tab::All;
    app.go(Route::Search);
}

#[test]
fn changing_query_never_renders_the_previous_tracks() {
    let mut h = app();
    seed_search(&mut h, "drake");
    h.run_steps(8);
    assert!(visible_texts(&h).0.iter().any(|(s, _)| s.contains("Drake şarkısı")));
    // Yazı güncellendi ama gecikmeli yeni istek henüz gönderilmedi.
    h.state_mut().search = "şam".into();
    h.run_steps(4);
    assert!(!visible_texts(&h).0.iter().any(|(s, _)| s.contains("Drake şarkısı")));
}

#[test]
fn artist_likes_cache_reuses_rows_and_invalidates_equal_length_updates() {
    let h = app();
    let key = "spotify:artist:cached";
    let make_track = |title: &str| {
        let mut t = Track::stub(Source::Spotify, "spotify:track:cached".into());
        t.title = title.into();
        t.artist = "Ana Sanatçı, Konuk Sanatçı".into();
        t.artist_id = "spotify:artist:primary".into();
        t.artists = crate::model::encode_artists([("Ana Sanatçı", t.artist_id.as_str()), ("Konuk Sanatçı", key)]);
        t
    };
    let first_source = Arc::new(vec![make_track("Önceki parça")]);
    let old_source = Arc::downgrade(&first_source);
    {
        let mut st = h.state().engine.state.lock().unwrap();
        st.lists.entry(ListId::LikedAll).or_default().tracks = first_source;
    }
    let first = h.state().artist_tracks_shared(key);
    assert_eq!(first[0].title, "Önceki parça");
    assert!(Arc::ptr_eq(&first, &h.state().artist_tracks_shared(key)));

    {
        let mut st = h.state().engine.state.lock().unwrap();
        st.lists.get_mut(&ListId::LikedAll).unwrap().tracks = Arc::new(vec![make_track("Düzeltilen parça")]);
    }
    assert!(old_source.upgrade().is_none(), "cache must not retain the old whole library");
    let updated = h.state().artist_tracks_shared(key);
    assert_eq!(updated[0].title, "Düzeltilen parça");
    assert!(!Arc::ptr_eq(&first, &updated));
}

// BEGIN SOUNDiFY_SEARCH_BENCH
/// Comparable, offline App fixture: no Spotify account, hardware audio, GPU, or file writes.
/// Run alone with --ignored --exact --nocapture --test-threads=1.
#[test]
#[ignore]
fn search_artist_performance() {
    use crate::engine::Cmd;
    use crate::model::{ArtistRef, SearchResults};
    use std::time::Instant;

    fn report(stage: &str, samples: &mut [f64], rss: &mut [u64]) {
        samples.sort_by(f64::total_cmp);
        rss.sort_unstable();
        let percentile = |p: usize| samples[(samples.len() - 1) * p / 100];
        let footprint = rss[rss.len() / 2] as f64 / (1024.0 * 1024.0);
        println!("BENCH stage={stage} samples={} p50_ms={:.3} p95_ms={:.3} p99_ms={:.3} footprint_p50_mib={footprint:.2}",
                 samples.len(), percentile(50), percentile(95), percentile(99));
    }

    fn render_samples(h: &mut Harness<'static, App>, stage: &str) {
        h.run_steps(24);
        let mut frames = Vec::with_capacity(240);
        let mut rss = Vec::with_capacity(12);
        for i in 0..240 {
            let t = Instant::now();
            h.step();
            frames.push(t.elapsed().as_secs_f64() * 1000.0);
            if i % 20 == 19 {
                rss.push(crate::memory_footprint().expect("process footprint"));
            }
        }
        report(stage, &mut frames, &mut rss);
    }

    let artists = ["Işık Erdem", "Çınar Ada", "Gökçe Fırat", "Mélanie Nord", "Atlas Kaya", "Ada Kent", "Nora Sel", "Deniz Dal"];
    let key = "spotify:artist:fixture0";
    let all: Vec<Track> = (0..12_000).map(|i| {
        let mut t = Track::stub(Source::Spotify, format!("spotify:track:fixture{i:015}"));
        let primary = i % artists.len();
        t.title = format!("Gece Kaydı {i}");
        t.artist = artists[primary].into();
        t.artist_id = format!("spotify:artist:fixture{primary}");
        t.album = format!("Stüdyo Albümü {}", i / 12);
        t.duration_ms = 180_000;
        if i % 9 == 0 && primary != 0 {
            t.artist.push_str(", Işık Erdem");
            t.artists = crate::model::encode_artists([(artists[primary], t.artist_id.as_str()), (artists[0], key)]);
        }
        t
    }).collect();
    let shown: Vec<Track> = all.iter().filter(|t| t.artist_links().iter().any(|(_, id)| *id == key)).take(1024).cloned().collect();
    assert_eq!(shown.len(), 1024);
    let all = Arc::new(all);
    let list = |tracks| engine::ListState { tracks, loading: false, error: None };
    let mut h = shots::smooth_app(vec2(1440.0, 900.0), 2.0);
    {
        let mut st = h.state().engine.state.lock().unwrap();
        st.lists.insert(ListId::Liked(Source::Spotify), list(all.clone()));
        st.lists.insert(ListId::LikedAll, list(all.clone()));
        st.search = SearchResults {
            query: artists[0].into(),
            artists: vec![ArtistRef { key: key.into(), name: artists[0].into(), image: None }],
            ..Default::default()
        };
        st.search_loading = false;
        st.lists.insert(ListId::Search, list(Arc::new(shown)));
    }
    {
        let app = h.state_mut();
        app.search = artists[0].into();
        app.last_search = artists[0].into();
        app.search_tab = crate::ui::pages::search::Tab::Tracks;
        app.go(Route::Search);
    }
    render_samples(&mut h, "search_headless_frame");
    h.state_mut().go(Route::Artist(key.into()));
    render_samples(&mut h, "artist_headless_frame");

    // Time actual engine requests separately. Older builds do not return a library match
    // when no provider is connected, so their workload and result counts are not equivalent.
    let mut search = Vec::with_capacity(24);
    let mut rss = Vec::with_capacity(12);
    let mut last_count = 0;
    for i in 0..24 {
        let q = artists[(i + 1) % artists.len()];
        let started = Instant::now();
        h.state().engine.send(Cmd::Search(q.into()));
        loop {
            let done = {
                let st = h.state().engine.state.lock().unwrap();
                if st.search.query == q && !st.search_loading {
                    last_count = st.lists.get(&ListId::Search).map_or(0, |l| l.tracks.len());
                    true
                } else { false }
            };
            if done { break; }
            assert!(started.elapsed() < Duration::from_secs(5), "offline search for {q} timed out");
            std::thread::sleep(Duration::from_micros(100));
        }
        if i % 2 == 1 {
            rss.push(crate::memory_footprint().expect("process footprint"));
        }
        search.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    report("engine_offline_search", &mut search, &mut rss);
    println!("BENCH engine_last_matches={last_count} fixture_liked={}", all.len());
}
// END SOUNDiFY_SEARCH_BENCH

/// Çubuğun arkasında kalmayan, çizilmiş yazılar (çakışma denetimi için).
fn visible_texts(h: &Harness<'static, App>) -> (Vec<(String, egui::Rect)>, egui::Rect) {
    let player = h.state().shell.player;
    let covered = player.expand2(vec2(0.0, 2.0)).with_min_y(player.top() - 36.0);
    (drawn_texts(h.output()).into_iter().filter(|(_, r)| !r.intersects(covered)).collect(), player)
}

/// Arama "drake" (hata: dikdörtgen kapsüldeki yazı bozuk): yazılar üst üste binmez; en iyi
/// sonuç kartının tür hapı ve sağdaki parça satırları alttaki "Sanatçılar" başlığının üstünde
/// biter. (`overlaps` "Sanatçı" ile "Sanatçılar"ı aynı yazı sayar; o yüzden ayrıca bakılır.)
#[test]
fn search_best_result_stays_in_its_area() {
    let mut problems = Vec::new();
    for look in ["varsayilan", "sik", "chill"] {
        for size in [vec2(1440.0, 900.0), vec2(1920.0, 1080.0)] {
            let mut h = app_with(size, seeded_db());
            h.state_mut().player_glass = false;
            // Etkinlik paneli açıkken ana sütun dar kalır ve arama en iyi sonuç kartını hiç çizmez
            // (geniş düzen 760 pt üstünde); kartın yerleşimi geniş düzende denetlenir.
            if h.state().shell.activity.is_some() {
                click(&mut h, "Etkinlik paneli");
                h.run_steps(30);
            }
            let ctx = h.ctx.clone();
            match look {
                "sik" => h.state_mut().set_density_pref(&ctx, Some(crate::ui::theme::Density::Compact)),
                "chill" => h.state_mut().set_theme_pref(&ctx, crate::ui::ThemePref::Named("chill".into())),
                _ => {}
            }
            seed_search(&mut h, "drake");
            // Sanatçı sonuçları birkaç kare sonra gelir; en iyi sonuç kartı onlarla çizilir.
            for _ in 0..120 {
                h.run_steps(2);
                if visible_texts(&h).0.iter().any(|(s, _)| s == "Drake") {
                    break;
                }
            }
            h.run_steps(4);
            let tag = format!("{look} {}×{}", size.x, size.y);
            let (texts, player) = visible_texts(&h);
            assert!(texts.iter().any(|(s, _)| s == "Drake"), "{tag}: en iyi sonuç çizilmeli: {:?}", texts.iter().map(|t| &t.0).collect::<Vec<_>>());
            for o in overlaps(&texts, player) {
                problems.push(format!("{tag}: {o}"));
            }
            let Some(head) = texts.iter().find(|(s, _)| s == "Sanatçılar").map(|t| t.1) else {
                problems.push(format!("{tag}: “Sanatçılar” başlığı görünmüyor"));
                continue;
            };
            for (s, r) in &texts {
                let mine = s == "Sanatçı" || s.starts_with("Drake şarkısı");
                if mine && r.top() < head.top() && r.bottom() > head.top() - 2.0 {
                    problems.push(format!("{tag}: “{s}” ({:.0}–{:.0}) “Sanatçılar” başlığına ({:.0}) taşıyor", r.top(), r.bottom(), head.top()));
                }
            }
        }
    }
    assert!(problems.is_empty(), "arama sonucu taşıyor:\n{}", problems.join("\n"));
}

/// Dört parça girişi: biri çok uzun adlı, biri sanatçısız, biri adsız.
fn intro_db() -> Arc<Db> {
    let db = Db::in_memory().unwrap();
    let long = "Çok uzun bir parça adı ki satıra hiç sığmaz, kesilmesi gerekir ve yine de devam eder (Extended Club Mix, 2024 Remaster)";
    let cases: [(&str, &str, u64); 4] = [
        (long, "Sanatçı Bir, Konuk Sanatçı İki, Orkestra ve Korosu ile Birlikte Çok Uzun Bir Ad", 65_000),
        ("Kısa Ad", "Kısa Sanatçı", 12_000),
        ("Sanatçısı olmayan çok uzun bir yükleme adı — official audio (HQ) [free download]", "", 154_000),
        ("", "Adı boş gelen yükleme", 3_000),
    ];
    for (i, (title, artist, ms)) in cases.iter().enumerate() {
        let t = Track { title: title.to_string(), artist: artist.to_string(), ..track(50 + i) };
        db.upsert_tracks(std::slice::from_ref(&t)).unwrap();
        db.set_intro_skip(&t, *ms).unwrap();
    }
    Arc::new(db)
}

/// Ayarlar → Çalma; sayfanın sonundaki "Parça girişleri"ne kadar kaydır.
fn open_intros(h: &mut Harness<'static, App>) {
    h.state_mut().settings_anchor = Some("calma");
    h.state_mut().go(Route::Settings);
    h.run_steps(20);
    let main = h.state().shell.main;
    h.hover_at(egui::pos2(main.center().x + 120.0, main.center().y));
    for _ in 0..40 {
        h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -200.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
        h.run_steps(1);
    }
    h.run_steps(40);
}

/// Ayarlar → Parça girişleri (hata: adlar birbirine giriyordu): ad ile sanatçı üst üste binmez,
/// uzun ad kısalır ve sağdaki başlangıç anına ulaşmaz.
#[test]
fn settings_intro_rows_keep_names_apart() {
    let mut problems = Vec::new();
    for look in ["varsayilan", "chill"] {
        for size in [vec2(1440.0, 900.0), vec2(1100.0, 760.0)] {
            let mut h = app_with(size, intro_db());
            h.state_mut().player_glass = false;
            let ctx = h.ctx.clone();
            if look == "chill" {
                h.state_mut().set_theme_pref(&ctx, crate::ui::ThemePref::Named("chill".into()));
            }
            open_intros(&mut h);
            let tag = format!("{look} {}×{}", size.x, size.y);
            let (texts, player) = visible_texts(&h);
            for o in overlaps(&texts, player) {
                problems.push(format!("{tag}: {o}"));
            }
            let find = |p: &str| texts.iter().find(|(s, _)| s.starts_with(p)).map(|t| t.1);
            let Some(long) = find("Çok uzun bir parça") else {
                problems.push(format!("{tag}: giriş listesi görünmüyor: {:?}", texts.iter().map(|t| &t.0).collect::<Vec<_>>()));
                continue;
            };
            // Kısalma çizimde olur (galeri tam metni tutar): uzun adın başlangıç anına ulaşmadığı
            // aşağıda konumdan denetlenir.
            if find(t!("ayarlar.giris_adsiz")).is_none() {
                problems.push(format!("{tag}: adsız giriş yer tutucuyla yazılmalı"));
            }
            match find("1:05") {
                Some(time) if (time.center().y - long.center().y).abs() < 26.0 && long.right() >= time.left() - 4.0 => {
                    problems.push(format!("{tag}: ad ({:.0}) başlangıç anına ({:.0}) dayanıyor", long.right(), time.left()));
                }
                None => problems.push(format!("{tag}: başlangıç anı (1:05) görünmüyor")),
                _ => {}
            }
            if let Some(artist) = find("Sanatçı Bir, Konuk")
                && artist.top() < long.bottom()
            {
                problems.push(format!("{tag}: sanatçı ({:.0}) adın ({:.0}) altında başlamalı", artist.top(), long.bottom()));
            }
        }
    }
    assert!(problems.is_empty(), "parça girişleri:\n{}", problems.join("\n"));
}

/// Uzun yerel playlist ("Parça 1" … "Parça n").
fn long_list_db(n: usize) -> Arc<Db> {
    let db = Db::in_memory().unwrap();
    let tracks: Vec<Track> = (1..=n).map(track).collect();
    db.upsert_tracks(&tracks).unwrap();
    let id = db.create_playlist("Uzun liste", "").unwrap();
    db.add_to_playlist(id, &tracks).unwrap();
    Arc::new(db)
}

/// Ana alanda (çubuğun üstünde) çizilmiş parça adları.
fn shown_rows(h: &Harness<'static, App>) -> Vec<String> {
    let main = h.state().shell.main;
    let (texts, _) = visible_texts(h);
    // Yalnız parça satırları ("Parça 12"): listenin altındaki parça bulucunun "Parça ya da sanatçı
    // ara" ipucu satır sayılmaz.
    texts
        .into_iter()
        .filter(|(s, r)| s.strip_prefix("Parça ").is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit())) && main.intersects(*r))
        .map(|t| t.0)
        .collect()
}

fn wheel(h: &mut Harness<'static, App>, dy: f32, times: usize) {
    let main = h.state().shell.main;
    h.hover_at(egui::pos2(main.center().x, main.top() + main.height() * 0.7));
    for _ in 0..times {
        h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, dy), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
        h.run_steps(2);
    }
    h.run_steps(40);
}

/// Playlist'te "Listede ara" ile süzüp aşağı kaydırınca satırlar kaybolmamalı (hata: liste boş
/// görünüyordu). Aşağıdayken süzme, süzdükten sonra aşağı/yukarı kaydırma; uzun ve kısa sonuç;
/// varsayılan ve Chill (kendi daralan afişli liste sayfası).
#[test]
fn filtered_playlist_keeps_rows_while_scrolling() {
    let mut problems = Vec::new();
    for look in ["varsayilan", "chill"] {
        // (süzgeç, eşleşen satır sayısı)
        for (q, n) in [("Parça 1", 62usize), ("Parça 14", 11)] {
            let mut h = app_with(vec2(1440.0, 900.0), long_list_db(150));
            h.state_mut().player_glass = false;
            let ctx = h.ctx.clone();
            if look == "chill" {
                h.state_mut().set_theme_pref(&ctx, crate::ui::ThemePref::Named("chill".into()));
            }
            until(&mut h, "playlist yüklensin", |a| local_playlists(a).len() == 1);
            let id = ListId::Local(local_playlists(h.state())[0].0);
            h.state_mut().go(Route::List(id.clone()));
            until(&mut h, "parçalar", |a| a.tracks_of(&id).0.len() == 150);
            h.run_steps(20);
            let tag = format!("{look} “{q}”");
            if shown_rows(&h).is_empty() {
                problems.push(format!("{tag}: başta satır yok"));
            }
            // Aşağıdayken süz.
            wheel(&mut h, -300.0, 12);
            h.state_mut().filter = q.into();
            h.run_steps(30);
            let all = h.state().tracks_of(&id).0;
            assert_eq!(h.state_mut().visible_rows_in(&all, None).len(), n, "{tag}: süzgeç");
            let mut check = |h: &Harness<'static, App>, when: &str| {
                let rows = shown_rows(h);
                if rows.is_empty() {
                    problems.push(format!("{tag}: {when} satır görünmüyor"));
                } else if let Some(bad) = rows.iter().find(|s| !s.starts_with(q)) {
                    problems.push(format!("{tag}: {when} süzgece uymayan satır: {bad}"));
                }
            };
            check(&h, "süzünce");
            wheel(&mut h, -300.0, 12);
            check(&h, "süzüp aşağı kaydırınca");
            wheel(&mut h, -900.0, 10);
            check(&h, "en alta kaydırınca");
            wheel(&mut h, 300.0, 6);
            check(&h, "geri yukarı kaydırınca");
        }
    }
    assert!(problems.is_empty(), "süzülmüş liste:\n{}", problems.join("\n"));
}

/// Bellek boşaltma, ekranda açık olan sanatçının sayfasını (diskografi) silmez; başkalarınınkini siler.
#[test]
fn trimming_memory_keeps_the_open_artist_page() {
    let mut h = app();
    let open = "spotify:artist:acik".to_string();
    let other = "spotify:artist:baska".to_string();
    {
        let mut st = h.state().engine.state.lock().unwrap();
        for k in [&open, &other] {
            st.artist_pages.insert(k.clone(), crate::model::ArtistPage { key: k.clone(), name: "Şam".into(), ..Default::default() });
        }
    }
    h.state_mut().go(crate::ui::Route::Artist(open.clone()));
    let ctx = h.ctx.clone();
    h.state_mut().trim_memory(&ctx);
    until(&mut h, "diğer sanatçı boşaltılsın", |a| !a.engine.state.lock().unwrap().artist_pages.contains_key(&other));
    assert!(h.state().engine.state.lock().unwrap().artist_pages.contains_key(&open), "açık sayfa kalmalı");
}

/// Beğenilerde "şam" diye süzüp karıştırınca kuyruk, süzülen bütün Şam parçalarıdır.
#[test]
fn shuffling_a_filtered_liked_list_queues_every_match() {
    let mut h = app();
    let mut tracks: Vec<Track> = (0..200).map(track).collect();
    for (n, t) in tracks.iter_mut().enumerate().filter(|(i, _)| i % 5 == 0) {
        t.artist = if n % 2 == 0 { "Şam".into() } else { "D3, Şam".into() };
    }
    let want = tracks.iter().filter(|t| t.artist.contains("Şam")).count();
    {
        let mut st = h.state().engine.state.lock().unwrap();
        let l = st.lists.entry(ListId::LikedAll).or_default();
        l.tracks = Arc::new(tracks);
        l.loading = false;
    }
    h.state_mut().go(crate::ui::Route::List(ListId::LikedAll));
    h.run_steps(3);
    h.state_mut().filter = "şam".into();
    h.run_steps(3);
    click(&mut h, "Karıştırarak çal");
    until(&mut h, "kuyruk kurulsun", |a| a.engine.state.lock().unwrap().queue.context_len() > 0);
    let st = h.state().engine.state.lock().unwrap();
    assert!(st.queue.shuffle, "karıştırma açık");
    assert_eq!(st.queue.context_len(), want, "kuyruk süzülen parçaların hepsi");
}
