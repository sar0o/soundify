//! Büyük oynatıcı: içerik alanını kaplayan, kapağın bulanık renkleriyle canlanan sahne.
//!
//! Sekmeler (kayan vurguyla): **Oynatıcı** · **Sözler** · **Yorumlar** (SoundCloud).
//!
//! - Oynatıcı: duraklayınca hafifçe küçülen büyük kapak (arkasında kendi renginde parıltı;
//!   tıklayınca çal/duraklat), bağlam, başlık, sanatçılar, eylemler (kalp, playlist'e ekle,
//!   radyo, bağlantı, menü), SoundCloud'da yorum işaretli dalga formu, süreler, denetimler,
//!   ses; altta sıradaki parça ve çalan söz satırının önizlemesi.
//! - Sözler: çalan satır ortada; satırlar yaylanarak kayar, çalan satır soldan sağa dolar
//!   (kelime zamanı varsa kelime kelime), enstrümantal aralarda nefes alan noktalar. Satıra
//!   tıklayınca o ana atlanır; elle kaydırınca takip birkaç saniye durur, "Şarkıya dön" ile
//!   hemen döner. Yazı boyu ayarlanır ve hatırlanır.
//! - Yorumlar: SoundCloud'un zaman damgalı yorumları; çalan ana yakın olanlar vurgulu.
//!
//! Esc geri döner. Zemin yalnız bu sayfa açıkken ve çalarken yavaşça dolaşır.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Vec2, pos2, vec2};

use super::lyrics::{self, current_line, line_sweep};

use crate::{
    engine::Cmd,
    icons::{self, Icon},
    model::{Source, Track, fmt_duration},
    queue::{QueueItem, Repeat},
    ui::{
        App, Route,
        data::{Now, context_route},
        ds, images,
        kit::{self, button, button::IconButton, slider, states},
    },
};

pub(super) use crate::ui::anim::cubic_out;

impl App {
    pub(crate) fn now_playing_page(&mut self, ui: &mut egui::Ui) {
        // Büyük oynatıcı her zaman kapağın koyu, bulanık zemininde: açık temada da beyaz yazı.
        let now = self.now();
        // Çalan yoksa kapak zemini de yok: boş durum sayfanın kendi temasında (açık temada
        // beyaz yazı okunmuyordu).
        let Some(t) = now.track.clone() else {
            states::empty(ui, "simdi-bos", Icon::Headphones, t!("simdi.bos_baslik"), t!("simdi.bos_aciklama"), None);
            return;
        };
        let _dark = ds::dark_scope();
        if self.requested_pages.insert(format!("soz:{}", t.id)) {
            self.engine.send(Cmd::LoadLyrics(t.clone()));
        }
        if t.source == Source::SoundCloud {
            self.request_comments(&t.id);
        }
        let lyrics = self.engine.state.lock().unwrap().lyrics.clone().filter(|(id, _)| *id == t.id).map(|(_, r)| r);
        let has_lyrics = matches!(lyrics, Some(Ok(Some(_))));
        let t_now = ui.input(|i| i.time);
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        let stage = Rect::from_min_max(area.min, pos2(area.right(), area.bottom() - ds::S3));

        // ---- sahne: kapağın bulanık hâli, üstünde koyulaştıran degrade ----
        let tint = now.art.as_deref().and_then(images::cover_color).map(ds::ambient).unwrap_or(Color32::from_rgb(70, 70, 84));
        let lyric_tint = match (&lyrics, self.now_tab) {
            (Some(Ok(Some(l))), 1) => l.color.map(|[r, g, b]| ds::ambient(Color32::from_rgb(r, g, b))),
            _ => None,
        };
        ui.painter().rect_filled(stage, ds::r_xl(), ds::mix(ds::bg(), lyric_tint.unwrap_or(tint), 0.35));
        // Canlı zemin sürekli çizim ister: "Hafif" bellek profilinde kapalı.
        // Canlı zemin RAM istemez (yalnız çizim): Hafif profilde de akar, kare hızı orada zaten 30.
        let live = !ds::reduced(ui.ctx()) && now.playing && self.engine.db.get("canli_zemin").ok().flatten().as_deref() != Some("0");
        // Zemin: bulanık kapak (varsayılan), sanatçının bulanık fotoğrafları ya da düz renk.
        let mode = Backdrop::from_kv(self.engine.db.get("simdi_zemin").ok().flatten().as_deref());
        match mode {
            Backdrop::Cover => {
                self.backdrop(ui, now.art.as_deref(), stage, ds::r_xl(), live.then_some(t_now));
            }
            Backdrop::Pixel => {
                self.backdrop_pixel(ui, now.art.as_deref(), stage, live.then_some(t_now));
            }
            Backdrop::Artist => self.artist_backdrop(ui, &t, now.art.as_deref(), stage, live, t_now),
            Backdrop::Fluid => {
                // Kapağın üç renginden akışkan mermer; GPU yoksa yumuşak kapak. Renkler koyu zemine
                // göre yumuşatılır (yazı okunsun); palet yoksa tek rengin ton kaymalarıyla.
                let pal = now.art.as_deref().and_then(images::cover_palette).unwrap_or([tint, hue_shift(tint, 0.11), ds::mix(hue_shift(tint, -0.08), Color32::WHITE, 0.25)]);
                let soft = |c: Color32| ds::mix(ds::ambient(c), c, 0.45);
                let base = ds::mix(Color32::from_rgb(7, 7, 9), tint, 0.16);
                let f = |c: Color32| [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0];
                // Zemin duraklatılmışken de akar (daha ağır): kendi saatiyle ilerler, hız çalınca
                // 1'e, durunca 0,35'e yumuşakça geçer; desen hiç sıçramaz.
                let flow = !ds::reduced(ui.ctx()) && self.engine.db.get("canli_zemin").ok().flatten().as_deref() != Some("0");
                let speed = ui.ctx().animate_value_with_time(egui::Id::NULL.with("akiskan-hiz"), if now.playing { 1.0 } else { 0.35 }, 1.2);
                let id = egui::Id::NULL.with("akiskan-saat");
                let (clock, last) = ui.ctx().data(|d| d.get_temp::<(f64, f64)>(id)).unwrap_or((t_now, t_now));
                let clock = if flow { clock + (t_now - last).clamp(0.0, 0.1) * speed as f64 } else { clock };
                ui.ctx().data_mut(|d| d.insert_temp(id, (clock, t_now)));
                // Kayan nokta hassasiyeti: saat çok büyüyünce gölgelendiricide desen kumlanmasın.
                let t = (clock % 20_000.0) as f32;
                if flow && !now.playing {
                    ds::tick_hz(ui.ctx(), 30.0);
                }
                // Müziğin gücü yarım saniyede yumuşatılır (zemin nefes alır, titremez).
                let level = if live && self.audio.is_some() { self.heard.level.clamp(0.0, 1.0) } else { 0.0 };
                let energy = ui.ctx().animate_value_with_time(egui::Id::NULL.with("akiskan-guc"), level, 0.5);
                if !self.gfx.fluid(ui, stage, ds::r_xl(), t, [f(base), f(soft(pal[0])), f(soft(pal[1])), f(soft(pal[2]))], energy, !self.mem.effects()) {
                    self.backdrop(ui, now.art.as_deref(), stage, ds::r_xl(), live.then_some(t_now));
                }
            }
            Backdrop::Mesh => mesh(ui, stage, tint, if live { t_now } else { 0.0 }),
            Backdrop::Plain => {}
        }
        if let Some(c) = lyric_tint {
            ui.painter().rect_filled(stage, ds::r_xl(), kit::with_alpha(c, 120));
        }
        kit::round_gradient(ui, stage, ds::r_xl(), Color32::from_black_alpha(95), Color32::from_black_alpha(170), true);
        if live {
            crate::ui::ds::tick(ui.ctx());
        }
        let shake = self.now_hype(ui, &t, &now, &lyrics, stage, tint, t_now);
        let reduced = ds::reduced(ui.ctx());

        // ---- sekmeler ----
        let mut tabs: Vec<(u8, &str, Option<Icon>)> = vec![(0, t!("simdi.sekme_oynatici"), Some(Icon::Disc)), (1, t!("simdi.sekme_sozler"), Some(Icon::Lyrics))];
        if t.source == Source::SoundCloud {
            tabs.push((2, t!("simdi.sekme_yorumlar"), Some(Icon::Comment)));
        } else {
            tabs.push((3, t!("simdi.sekme_kunye"), Some(Icon::Users)));
        }
        if !tabs.iter().any(|(i, _, _)| *i == self.now_tab) {
            self.now_tab = 0;
        }
        let bar_y = stage.top() + 34.0;
        // Odak: çalarken fare ve klavye bir süre kıpırdamazsa üst denetimler söner, imleç gizlenir
        // (Apple Music'in tam ekranı gibi); kıpırdayınca hemen geri gelir.
        let active = ui.input(|i| i.pointer.delta() != Vec2::ZERO || i.pointer.any_down() || i.events.iter().any(|e| matches!(e, egui::Event::Key { .. } | egui::Event::MouseWheel { .. })));
        if active || !now.playing || egui::Popup::is_any_open(ui.ctx()) {
            self.np_active_at = t_now;
        }
        let idle = t_now - self.np_active_at > 3.5;
        let chrome = 1.0 - ds::anim(ui.ctx(), egui::Id::NULL.with("simdi-odak"), idle, 0.6);
        if idle && ui.rect_contains_pointer(stage) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
        }
        if !idle && now.playing {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((3.6 - (t_now - self.np_active_at)).max(0.05)));
        }
        let mut bar_ui = ui.new_child(egui::UiBuilder::new().id_salt("simdi-ust").max_rect(stage));
        bar_ui.set_opacity(chrome);
        {
            let ui = &mut bar_ui;
            if let Some(i) = button::segmented(ui, pos2(stage.left() + ds::S6, bar_y), "simdi-sekme", &tabs, self.now_tab) {
                self.now_tab = i;
            }
            let close = Rect::from_center_size(pos2(stage.right() - 34.0, bar_y), Vec2::splat(36.0));
            if IconButton::new(Icon::ChevronDown, t!("simdi.kapat")).tip(t!("simdi.kapat_ipucu")).circle(Color32::from_white_alpha(18)).fg(ds::text()).glyph(20.0).show(ui, close).clicked() {
                self.back();
            }
            let q = Rect::from_center_size(pos2(close.left() - 26.0, bar_y), Vec2::splat(36.0));
            if IconButton::new(Icon::Queue, t!("simdi.kuyruk")).circle(Color32::from_white_alpha(18)).fg(ds::text()).glyph(18.0).show(ui, q).clicked() {
                self.go(Route::Queue);
            }
            // Coşku modu.
            let hb = Rect::from_center_size(pos2(q.left() - 26.0, bar_y), Vec2::splat(36.0));
            let hype_on = self.hype_on;
            // Coşku vuruşu bu cihazda çalan sesten yakalar: başka cihazda çalarken söylenir.
            let elsewhere = self.engine.state.lock().unwrap().connect.remote.as_ref().is_some_and(|r| !r.here);
            // Açıkken düğme dolu yeşil ve vuruşlarda dışa bir halka atar: coşkunun açık olduğu
            // ve sesi yakaladığı düğmeden de belli olur.
            let on_k = ds::anim(ui.ctx(), egui::Id::NULL.with("cosku-dugme"), hype_on, ds::MED);
            if on_k > 0.01 {
                let beat = if now.playing { self.hype.punch() } else { 0.0 };
                let r = 18.0 * on_k;
                if beat > 0.02 && !reduced {
                    ui.painter().circle_stroke(hb.center(), r + 7.0 * beat, egui::Stroke::new(1.5, ds::green().gamma_multiply(0.55 * beat * on_k)));
                }
                ui.painter().circle_filled(hb.center(), r * (1.0 + 0.06 * beat), ds::green().gamma_multiply(on_k));
            }
            if IconButton::new(Icon::Lightning, t!("simdi.cosku"))
                .tip(if elsewhere { t!("simdi.cosku_uzakta") } else { t!("simdi.cosku_ipucu") })
                .circle(Color32::from_white_alpha(if hype_on { 0 } else { 18 }))
                .fg(if hype_on { ds::on_accent() } else { ds::text() })
                .glyph(18.0)
                .id("simdi-cosku")
                .show(ui, hb)
                .clicked()
            {
                self.hype_on = !hype_on;
                let _ = self.engine.db.set("cosku", if self.hype_on { "1" } else { "0" });
                if self.hype_on && elsewhere {
                    self.engine.state.lock().unwrap().notify(crate::engine::ToastKind::Info, t!("simdi.cosku_uzakta"));
                }
            }
            // Zemin seçimi.
            let zb = Rect::from_center_size(pos2(hb.left() - 26.0, bar_y), Vec2::splat(36.0));
            let zresp = IconButton::new(Icon::Image, t!("simdi.zemin")).tip(t!("simdi.zemin_ipucu")).circle(Color32::from_white_alpha(18)).fg(ds::text()).glyph(18.0).id("simdi-zemin").show(ui, zb);
            crate::ui::kit::menu::popup_menu(&zresp, egui::RectAlign::BOTTOM_END, |ui| {
                ui.set_min_width(260.0);
                type Group<'a> = (&'a str, &'a [(Backdrop, Icon, &'a str)]);
                let groups: [Group; 3] = [
                    (
                        t!("simdi.zemin_kapak"),
                        &[(Backdrop::Cover, Icon::Disc, t!("simdi.zemin_bulanik")), (Backdrop::Mesh, Icon::Palette, t!("simdi.zemin_renk_agi")), (Backdrop::Pixel, Icon::Grid, t!("simdi.zemin_pikselli"))],
                    ),
                    (t!("simdi.zemin_sanatci"), &[(Backdrop::Artist, Icon::User, t!("simdi.zemin_fotograflar"))]),
                    (
                        t!("simdi.zemin_temalar"),
                        &[(Backdrop::Fluid, Icon::Drop, t!("simdi.zemin_akiskan")), (Backdrop::Plain, Icon::Minus, t!("simdi.zemin_duz"))],
                    ),
                ];
                for (gi, (head, items)) in groups.iter().enumerate() {
                    if gi > 0 {
                        ui.separator();
                    }
                    crate::ui::kit::menu::heading(ui, head);
                    for (m, icon, label) in items.iter() {
                        let resp = crate::ui::kit::menu::item(ui, if *m == mode { Icon::Check } else { *icon }, label);
                        if resp.clicked() {
                            let _ = self.engine.db.set("simdi_zemin", m.key());
                            ui.close();
                        }
                    }
                }
                // Kapak stili: kare kapak ya da dönen plak.
                ui.separator();
                crate::ui::kit::menu::heading(ui, t!("simdi.kapak_stili"));
                for (vinyl, icon, label) in [(false, Icon::Image, t!("simdi.kapak_kare")), (true, Icon::Vinyl, t!("simdi.kapak_plak"))] {
                    if crate::ui::kit::menu::item(ui, if vinyl == self.cover_vinyl { Icon::Check } else { icon }, label).clicked() {
                        self.cover_vinyl = vinyl;
                        if !vinyl {
                            self.vinyl.release();
                        }
                        let _ = self.engine.db.set("kapak_stili", if vinyl { "plak" } else { "kare" });
                        ui.close();
                    }
                }
            });
        }
        // Mat camda sahne çubuğun altına uzanır (cam onu bulanık gösterir); içerik çubuğun üstünde biter.
        let body = Rect::from_min_max(pos2(stage.left(), bar_y + 30.0), pos2(stage.right(), stage.bottom() - ds::bottom_inset(ui.ctx())));
        // Sayfa açılırken içerik hafifçe yükselir.
        let enter = if ds::reduced(ui.ctx()) { 1.0 } else { cubic_out(((t_now - self.route_changed_at) / 0.5) as f32) };
        if enter < 1.0 {
            crate::ui::ds::tick(ui.ctx());
        }
        let body = body.translate(vec2(0.0, (1.0 - enter) * 18.0) + shake);
        // Coşku kıvılcımlarının çıktığı kapak: her sekme kendi kapağını yazar (yoksa sahne ortası).
        self.np_cover = Rect::NOTHING;
        match self.now_tab {
            1 => self.now_lyrics(ui, body, &t, &now, lyrics, t_now),
            2 => self.now_comments(ui, body.shrink2(vec2(ds::S6, ds::S3)), &t, &now),
            3 => self.now_credits(ui, body.shrink2(vec2(ds::S8, ds::S3)), &t),
            _ => {
                // Söz önizlemesi: çalan satır ve dolma oranı (kart canlı yazar).
                let lp = self.lyric_pos(&t.id, now.pos);
                let preview = match &lyrics {
                    Some(Ok(Some(l))) if l.synced => current_line(l, lp).filter(|i| !l.lines[*i].1.trim().is_empty()).map(|i| (i, l.lines[i].1.clone(), line_sweep(l, i, lp))),
                    _ => None,
                };
                self.now_player(ui, body, &t, &now, preview, has_lyrics, enter, t_now);
            }
        }
    }

    /// Coşku ve sanatçı sahnesi: bu karede duyulan ölçümle müzik algısını besler, vuruşta
    /// kıvılcım/halka çizer ve kapağın sarsıntısını döner. İki büyük oynatıcı da (varsayılan ve
    /// Chill) aynı mantığı kullanır.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn now_hype(&mut self, ui: &mut egui::Ui, t: &Track, now: &Now, lyrics: &Option<Result<Option<crate::model::Lyrics>, String>>, stage: Rect, tint: Color32, t_now: f64) -> Vec2 {
        // Coşku modu: vuruşlarda nabız, kıvılcım, hafif sarsıntı. Sanatçı sürprizi: süzülen simgeler.
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        let energy = if now.playing { self.energy() } else { 0.0 };
        // Ölçüm, sesin duyulacağı ana dek bekletilmiş hâliyle alınır (`App::tick_heard`):
        // efektler sesin önünde gitmesin.
        let heard = self.heard;
        // Vuruşlar ses iş parçacığından (sayaç): kare hızından bağımsız, kaçmaz.
        let (beats, drops, beat_band) = ((heard.beats, heard.strength), heard.drops, heard.beat_band);
        // Anlık ses düzeyi ve bas enerjisi: coşku vuruş aralarında da şarkıyla nefes alır.
        let (level, bass) = (heard.level, heard.bass);
        let beat = if self.hype_on && now.playing {
            // Müzik algısı: spektrum sürekli okunur (`Meter::spectrum` ses iş parçacığını yarım
            // saniyeliğine yetkilendirir; coşku kapanınca FFT kendiliğinden durur).
            if self.sense_track != t.id {
                self.sense_track = t.id.clone();
                self.sense.reset();
                self.beat_delay.clear();
            }
            self.sense.feed(&heard.db, dt);
            // Nota/akor: ışığın rengi şarkının tonuna göre kayar.
            self.sense.feed_chroma(&heard.chroma, dt);
            // Vuruş ızgarası: yakalayıcı gecikse de efektler şarkının nabzıyla yürür.
            self.sense.tick(t_now, dt);
            // Söz akışı: zamanlı sözlerden "vokal var / satır başladı / enstrümantal boşluk".
            let lp = self.lyric_pos(&t.id, now.pos);
            match &lyrics {
                Some(Ok(Some(l))) if l.synced => {
                    let line = current_line(l, lp);
                    let cur = line.map(|i| (i, lp.saturating_sub(l.lines[i].0)));
                    let gap = l.lines.iter().map(|(at, _)| *at).find(|at| *at > lp).map(|at| at - lp);
                    self.sense.lyric_flow(cur, gap, dt);
                    // Kelime zamanlı sözlerde o an söylenen kelime: her kelimede kısa vuruş.
                    let word = line.and_then(|i| {
                        let w = l.words.get(i)?;
                        let n = w.iter().take_while(|(at, _)| *at <= lp).count();
                        (n > 0).then(|| (i, n - 1))
                    });
                    self.sense.word(word, dt);
                }
                _ => {
                    self.sense.lyric_flow(None, None, dt);
                    self.sense.word(None, dt);
                }
            }
            self.hype.feed(level, bass, dt);
            let b = self.hype.update(beats, drops, beat_band, dt);
            if b.is_some() {
                self.sense.beat(t_now);
            }
            b
        } else {
            self.hype.feed(0.0, 0.0, dt);
            self.hype.idle(beats, drops, dt);
            None
        };
        let mut pulse = if self.hype_on && now.playing { self.sense.pulse(t_now) } else { crate::ui::sense::Pulse::default() };
        // Şarkının sonu: son 12 saniyede efektler toparlanır, kapanışta sıcak bir ışık kalır.
        if now.dur > 20_000 {
            let left = now.dur.saturating_sub(now.pos) as f32 / 1000.0;
            pulse.outro = (1.0 - left / 12.0).clamp(0.0, 1.0);
        }
        let reduced = ds::reduced(ui.ctx());
        let stage_painter = ui.painter().with_clip_rect(stage.intersect(ui.clip_rect()));
        if self.surprises
            && !reduced
            // Hafif profil: sahne her kare çizim ister, profili dinlesin.
            && self.mem.effects()
            && let Some(scene) = crate::ui::scenes::scene_for(&t.artist)
        {
            // En çok dinlenen sanatçılara özel ayrıntılı sahne.
            let punch = if self.hype_on { self.hype.punch() } else { 0.0 };
            let cover = self.cover_texture(ui, now.art.as_deref(), 640.0);
            let frame = crate::ui::scenes::Frame { stage, t: t_now, energy, punch, cover, pulse };
            // Oynatıcı çubuğunun altına taşmasın (film çizikleri çubuğun üstünde görünüyordu).
            let above_bar = stage.with_max_y(stage.bottom() - ds::bottom_inset(ui.ctx()));
            self.scenes.draw(ui.ctx(), &ui.painter().with_clip_rect(above_bar.intersect(ui.clip_rect())), scene, &frame);
            crate::ui::ds::tick(ui.ctx());
        }
        if self.hype_on && !reduced {
            if let Some(b) = beat
                && self.np_cover.is_positive()
            {
                self.hype.burst(self.np_cover, b, t_now, pulse.bpm > 0.0 || pulse.kick > 0.0);
            }
            // Efektler yalnız çizim (bellek istemez): Hafif profilde de tam; orada kare hızı 30.
            self.hype.draw(&stage_painter, stage, self.np_cover, tint, t_now, dt, true, &pulse);
            // Duraklatılınca kıvılcımlar sönene dek; sonra çizim durur. Vuruşlar akıcı olsun diye
            // çalarken her kare çizilir.
            if now.playing || self.hype.busy() {
                crate::ui::ds::tick(ui.ctx());
            }
            self.hype.shake()
        } else {
            Vec2::ZERO
        }
    }

    /// Telefonda büyük oynatıcı: sekmeleri ve kart oynatıcıyı da örten tam ekran; düzeni
    /// masaüstündeki büyük oynatıcının dar hali (üstte kapat, sekmeler, kuyruk; altında aynı
    /// oynatıcı, sözler, künye ya da yorumlar). Aşağı çekince kapanır.
    pub(crate) fn phone_now_page(&mut self, ui: &mut egui::Ui, full: Rect, screen: Rect) {
        let now = self.now();
        let Some(t) = now.track.clone() else {
            self.back();
            return;
        };
        let _dark = ds::dark_scope();
        if self.requested_pages.insert(format!("soz:{}", t.id)) {
            self.engine.send(Cmd::LoadLyrics(t.clone()));
        }
        let lyrics = self.engine.state.lock().unwrap().lyrics.clone().filter(|(id, _)| *id == t.id).map(|(_, r)| r);
        let t_now = ui.input(|i| i.time);
        // Aşağı çekince kapanır: çekilen kadar iner, eşiği geçmeden bırakılırsa yerine döner.
        let pull_id = egui::Id::NULL.with("telefon-oynatici-cek");
        let drag = ui.interact(full, pull_id, Sense::drag());
        let mut pull: f32 = ui.data(|d| d.get_temp(pull_id)).unwrap_or(0.0);
        if drag.dragged() {
            pull = (pull + drag.drag_delta().y).max(0.0);
        } else if drag.drag_stopped() && pull > 110.0 {
            pull = 0.0;
            ui.data_mut(|d| d.insert_temp(pull_id, pull));
            self.back();
            return;
        } else if pull > 0.0 {
            pull = if pull < 1.0 || ds::reduced(ui.ctx()) { 0.0 } else { pull * 0.7 };
            crate::ui::ds::tick(ui.ctx());
        }
        ui.data_mut(|d| d.insert_temp(pull_id, pull));
        // Açılış: alttan kayarak gelir.
        // Açılış: kart oynatıcıdan yukarı doğru tam ekran kayarak gelir.
        let enter = if ds::reduced(ui.ctx()) { 1.0 } else { cubic_out(((t_now - self.route_changed_at) / 0.42) as f32) };
        if enter < 1.0 {
            crate::ui::ds::tick(ui.ctx());
        }
        let off = pull + (1.0 - enter) * full.height();
        let stage = full.translate(vec2(0.0, off));
        let area = screen.translate(vec2(0.0, off));

        // ---- zemin: kapağın bulanık hâli ve koyulaştıran degrade ----
        let tint = now.art.as_deref().and_then(images::cover_color).map(ds::ambient).unwrap_or(Color32::from_rgb(70, 70, 84));
        ui.painter().rect_filled(stage, 0.0, ds::mix(Color32::from_rgb(12, 12, 14), tint, 0.5));
        let live = !ds::reduced(ui.ctx()) && now.playing && self.mem.effects();
        self.backdrop(ui, now.art.as_deref(), stage, 0.0, live.then_some(t_now));
        kit::round_gradient(ui, stage, 0.0, Color32::from_black_alpha(95), Color32::from_black_alpha(170), true);
        if live {
            crate::ui::ds::tick(ui.ctx());
        }
        if t.source == Source::SoundCloud {
            self.request_comments(&t.id);
        }
        // ---- üst: kapat, sekmeler (masaüstündeki gibi), kuyruk ----
        let ty = area.top() + 28.0;
        let close = Rect::from_center_size(pos2(area.left() + ds::S4 + 20.0, ty), Vec2::splat(40.0));
        if IconButton::new(Icon::ChevronDown, t!("simdi.kapat")).circle(Color32::from_white_alpha(18)).fg(ds::text()).glyph(20.0).id("telefon-kapat").show(ui, close).clicked() {
            self.back();
        }
        let q = Rect::from_center_size(pos2(area.right() - ds::S4 - 20.0, ty), Vec2::splat(40.0));
        if IconButton::new(Icon::Queue, t!("simdi.kuyruk")).circle(Color32::from_white_alpha(18)).fg(ds::text()).glyph(18.0).id("telefon-kuyruk").show(ui, q).clicked() {
            self.go(Route::Queue);
        }
        let mut tabs: Vec<(u8, &str, Option<Icon>)> = vec![(0, t!("simdi.sekme_oynatici"), None), (1, t!("simdi.sekme_sozler"), None)];
        tabs.push(if t.source == Source::SoundCloud { (2, t!("simdi.sekme_yorumlar"), None) } else { (3, t!("simdi.sekme_kunye"), None) });
        if !tabs.iter().any(|(i, _, _)| *i == self.now_tab) {
            self.now_tab = 0;
        }
        let seg_w: f32 = tabs.iter().map(|(_, l, _)| kit::galley(ui, l, ds::title_bold(), ds::text(), 200.0).size().x + 34.0).sum::<f32>() + 8.0;
        if let Some(i) = button::segmented(ui, pos2(area.center().x - seg_w / 2.0, ty), "telefon-sekme", &tabs, self.now_tab) {
            self.now_tab = i;
        }
        let body = Rect::from_min_max(pos2(area.left(), ty + 30.0), pos2(area.right(), area.bottom() - ds::S2));
        self.np_cover = Rect::NOTHING;
        match self.now_tab {
            1 => self.now_lyrics(ui, body, &t, &now, lyrics, t_now),
            2 => self.now_comments(ui, body.shrink2(vec2(ds::S4, ds::S3)), &t, &now),
            3 => self.now_credits(ui, body.shrink2(vec2(ds::S5, ds::S3)), &t),
            _ => {
                let has_lyrics = matches!(lyrics, Some(Ok(Some(_))));
                let lp = self.lyric_pos(&t.id, now.pos);
                let preview = match &lyrics {
                    Some(Ok(Some(l))) if l.synced => current_line(l, lp).filter(|i| !l.lines[*i].1.trim().is_empty()).map(|i| (i, l.lines[i].1.clone(), line_sweep(l, i, lp))),
                    _ => None,
                };
                self.now_player(ui, body, &t, &now, preview, has_lyrics, enter, t_now);
            }
        }
    }

    // ------------------------------------------------------------------ oynatıcı sekmesi

    #[allow(clippy::too_many_arguments)]
    fn now_player(&mut self, ui: &mut egui::Ui, area: Rect, t: &Track, now: &Now, preview: Option<(usize, String, f32)>, has_lyrics: bool, enter: f32, t_now: f64) {
        let (wave, next, soon) = {
            let st = self.engine.state.lock().unwrap();
            // Başka cihaz ya da telefonun başlattığı bağlam çalarken yerel kuyruğun sıradakisi
            // çalanla ilgisiz: gösterilmez.
            let local = st.connect.remote.as_ref().is_none_or(|r| r.here && !r.foreign);
            let soon: Vec<Track> = if local { st.queue.upcoming(3).map(|(_, t)| t.clone()).collect() } else { Vec::new() };
            (st.waveform.clone().filter(|(id, _)| *id == t.id).map(|(_, w)| w), soon.first().cloned(), soon)
        };
        // Kuyruktaki parçalar çoğu zaman yalnız URI: başlık ve kapak buradan da istenir (eskiden
        // yalnız kuyruk sayfası istediği için "Sıradaki" o sayfa açılana dek boş kalıyordu).
        self.want_meta(soon.iter());
        let wide = area.width() > 920.0 && area.height() > 420.0;
        let col_w = if wide { (area.width() - 2.0 * ds::S8).min(1180.0) * 0.46 } else { (area.width() - 2.0 * ds::S6).min(560.0) };
        // Kapak, altındaki/yanındaki sütun (başlık, eylemler, SoundCloud'da yorum şeridi ve dalga,
        // ilerleme, denetimler) sığacak kadar büyür; sütun hiçbir zaman kartın dışına taşmaz.
        // Yer azaldıkça sırayla: yorum şeridi, sonra dalga formu (düz çubuğa döner) bırakılır,
        // en son kapak gizlenir. Denetimler her zaman görünür kalır.
        let sc_wave = wave.is_some() && t.source == Source::SoundCloud;
        let base = 312.0;
        let room = if wide { area.height() - 2.0 * ds::S4 - 90.0 } else { area.height() - 2.0 * ds::S5 - 110.0 };
        let (show_wave, show_lane) = match () {
            _ if !sc_wave => (false, false),
            _ if room >= base + 116.0 => (true, true),
            _ if room >= base + 60.0 => (true, false),
            _ => (false, false),
        };
        let need = base + if show_wave { 60.0 } else { 0.0 } + if show_lane { 56.0 } else { 0.0 };
        let size = if wide {
            (area.height() - 2.0 * ds::S8).min(area.width() * 0.40).clamp(220.0, 560.0)
        } else {
            let s = (area.height() - 2.0 * ds::S5 - need).min(area.width() - 2.0 * ds::S8).min(340.0);
            if s < 96.0 { 0.0 } else { s }
        };
        let (cover_c, col) = if wide {
            let total = size + 64.0 + col_w;
            let x0 = area.center().x - total / 2.0;
            (pos2(x0 + size / 2.0, area.center().y), Rect::from_min_max(pos2(x0 + size + 64.0, area.top() + ds::S4), pos2(x0 + total, area.bottom() - ds::S4)))
        } else {
            let c = pos2(area.center().x, area.top() + ds::S5 + size / 2.0);
            (c, Rect::from_min_max(pos2(area.center().x - col_w / 2.0, c.y + size / 2.0 + ds::S5), pos2(area.center().x + col_w / 2.0, area.bottom() - ds::S3)))
        };

        // ---- kapak: çalarken tam boy, duraklayınca biraz küçülür; arkasında kendi rengi ----
        let breathe = ds::anim(ui.ctx(), egui::Id::NULL.with("simdi-kapak-nefes"), now.playing, 0.45);
        // Coşku modunda kapak güçlü vuruşta hoparlör zarı gibi bir an büyür.
        let pump = if self.hype_on && !ds::reduced(ui.ctx()) { self.hype.pump() } else { 1.0 };
        // Plak duraklayınca küçülmez (kol kalkar, plak yavaşlar).
        let rest = if self.cover_vinyl { 1.0 } else { 0.86 + 0.14 * breathe };
        let sc = rest * (0.94 + 0.06 * enter) * pump;
        // Kapak yana sürüklenebilir: bırakınca eşiği geçtiyse önceki/sonraki parça, geçmediyse
        // yaylanarak yerine döner.
        let swipe_id = egui::Id::NULL.with("simdi-kapak-kaydir");
        let swipe: f32 = ui.data(|d| d.get_temp(swipe_id)).unwrap_or(0.0);
        let home = Rect::from_center_size(cover_c, Vec2::splat(size * sc));
        let cover = home.translate(vec2(swipe, 0.0));
        self.np_cover = cover;
        if self.cover_vinyl && size > 0.0 {
            // Plak: kapak plağın kılıfı, plak arkasından sağa taşıp döner.
            let dt = ui.input(|i| i.stable_dt).min(0.05);
            if self.vinyl.update(now.playing, dt, ds::reduced(ui.ctx())) {
                crate::ui::ds::tick(ui.ctx());
            }
            let tex = self.cover_texture(ui, now.art.as_deref(), cover.width() * 0.74);
            crate::ui::vinyl::paint(ui.painter(), ui.ctx(), cover, tex, tint_of(now), &mut self.vinyl, !self.mem.effects());
        } else {
            // Kapağın arkasında kendi renginde yumuşak parıltı, altında gölge.
            kit::glow(ui, cover.shrink(size * 0.06), ds::r_l(), kit::with_alpha(tint_of(now), (110.0 * enter) as u8), size * 0.22);
            kit::shadow(ui, cover, ds::r_l(), 48, [0, 22], Color32::from_black_alpha(150));
            let k = ((t_now - self.fx.changed_at) / 0.4) as f32;
            let swapping = (0.0..1.0).contains(&k) && !ds::reduced(ui.ctx());
            match self.fx.prev.clone().filter(|_| swapping) {
                Some((_, old)) => {
                    let e = cubic_out(k);
                    self.image(ui, old.as_deref(), cover, ds::r_l(), ds::well());
                    let mut child = ui.new_child(egui::UiBuilder::new().id_salt("simdi-kapak-yeni").max_rect(cover));
                    child.set_opacity(e);
                    self.image(&child, now.art.as_deref(), Rect::from_center_size(cover.center(), cover.size() * (0.94 + 0.06 * e)), ds::r_l(), ds::well());
                    crate::ui::ds::tick(ui.ctx());
                }
                None => self.image(ui, now.art.as_deref(), cover, ds::r_l(), ds::well()),
            }
        }
        // Kapağa tıklayınca çal/duraklat; ortada kısa bir simge belirir.
        let cr = ui.interact(home, ui.make_persistent_id("simdi-kapak"), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::PointingHand);
        kit::label(&cr, egui::Role::Button, if now.playing { t!("simdi.duraklat") } else { t!("simdi.cal") });
        {
            let mut dx = swipe;
            if cr.dragged() {
                dx += cr.drag_delta().x;
            } else if dx != 0.0 {
                if cr.drag_stopped() && dx.abs() > size * 0.28 {
                    ds::haptic(1);
                    self.engine.send(if dx < 0.0 { Cmd::Next } else { Cmd::Prev });
                }
                dx = if dx.abs() < 0.5 || ds::reduced(ui.ctx()) { 0.0 } else { dx * 0.72 };
                crate::ui::ds::tick(ui.ctx());
            }
            ui.data_mut(|d| d.insert_temp(swipe_id, dx));
        }
        let hover = ds::anim(ui.ctx(), cr.id.with("h"), cr.hovered(), ds::MED);
        let flash_id = cr.id.with("flas");
        if cr.clicked() {
            self.engine.send(Cmd::TogglePlay);
            ui.data_mut(|d| d.insert_temp(flash_id, t_now));
        }
        let flash: f64 = ui.data(|d| d.get_temp(flash_id)).unwrap_or(f64::NEG_INFINITY);
        let fk = ((t_now - flash) / 0.6) as f32;
        let show = if (0.0..1.0).contains(&fk) { 1.0 - fk } else { 0.6 * hover };
        if show > 0.01 {
            let d = 76.0 * (1.0 + 0.25 * fk.clamp(0.0, 1.0));
            ui.painter().circle_filled(cover.center(), d / 2.0, Color32::from_black_alpha((130.0 * show) as u8));
            let icon = if now.playing { Icon::Pause } else { Icon::Play };
            icons::paint_at(ui.painter(), cover.center(), d * 0.42, icon, Color32::from_white_alpha((255.0 * show) as u8));
            if fk < 1.0 {
                crate::ui::ds::tick(ui.ctx());
            }
        }

        // ---- metin ve denetimler ----
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("simdi-sutun").max_rect(col));
        child.set_opacity(enter);
        let ui = &mut child;
        let align = if wide { Align2::LEFT_TOP } else { Align2::CENTER_TOP };
        let x = if wide { col.left() } else { col.center().x };
        let title = if t.is_loaded() { t.title.clone() } else { "…".into() };
        let font = crate::fonts::bold(if wide { 40.0 } else { 26.0 });
        let title_g = wide.then(|| kit::galley_wrapped(ui, &title, font.clone(), ds::text(), col.width(), 2));
        let title_h = title_g.as_ref().map_or(font.size * 1.25, |g| g.size().y);
        // Bloğun gerçek yüksekliği (bağlam, başlık, sanatçılar, eylemler, yorum şeridi, dalga,
        // ilerleme, denetimler, ses, kartlar): kapağın yanında tam ortalanır (eskiden tahmini
        // bir yükseklik ve sabit bir kaydırmayla yukarıda duruyordu).
        let ctx_h = if now.context.is_some() { 26.0 } else { 0.0 };
        let stack = ctx_h + title_h + 6.0 + 38.0 + 52.0 + if show_lane { 56.0 } else { 0.0 } + if show_wave { 60.0 } else { 0.0 } + 40.0 + 84.0 + 44.0;
        let with_cards = stack + 76.0 <= col.height();
        let total = stack + if with_cards { 76.0 } else { 0.0 };
        let mut y = if wide { col.top() + ((col.height() - total) / 2.0).max(0.0) } else { col.top() };
        if let Some(c) = &now.context {
            // Bağlam satırı: yarı kalın, harf aralıklı büyük harf; adı dile göre büyük harfle.
            let from = match t.source {
                Source::Spotify => t!("simdi.caliyor_spotify"),
                Source::SoundCloud => t!("simdi.caliyor_soundcloud"),
                Source::Local => t!("yerel.caliyor"),
            };
            let label = format!("{from}  ·  {}", crate::i18n::upper_content(&c.name));
            let font = crate::fonts::bold(11.0);
            let size = kit::spaced_size(ui, &label, font.clone(), 1.5).min(vec2(col.width(), 20.0));
            let r = align.anchor_size(pos2(x, y), size);
            let resp = kit::click(ui, r.expand(4.0), "simdi-baglam", &c.name);
            let col_c = if resp.hovered() { ds::text() } else { ds::text().gamma_multiply(0.72) };
            kit::text_spaced_font(ui, pos2(x, y), align, &label, font, 1.5, col_c);
            if let Some(route) = context_route(&c.ctx)
                && resp.on_hover_text(t!("simdi.baglama_git")).clicked()
            {
                self.go(route);
            }
        }
        y += ctx_h;
        match title_g {
            Some(g) => {
                ui.painter().galley_with_override_text_color(pos2(x - 1.0, y), g, ds::text());
            }
            None => {
                kit::marquee(ui, egui::Id::NULL.with("simdi-baslik"), pos2(x, y), align, &title, font.clone(), ds::text(), col.width(), Some(self.fx.changed_at.max(0.0)));
            }
        }
        y += title_h + 6.0;
        if let (_, Some(key)) = button::artist_links(ui, pos2(x, y), align, "simdi", t, egui::FontId::proportional(18.0), ds::text().gamma_multiply(0.78), col.width()) {
            self.go(Route::Artist(key));
        }
        y += 38.0;

        // Eylemler: kalp, playlist'e ekle, radyo, (Spotify'da) bağlantı, menü. Var olanlar eşit
        // aralıkla dizilir (SoundCloud'da bağlantı yok: boşluk kalmasın).
        let share = match t.source {
            Source::Spotify => t.id.strip_prefix("spotify:track:").map(|id| format!("https://open.spotify.com/track/{id}")),
            Source::SoundCloud | Source::Local => None,
        };
        let n = if share.is_some() { 5.0 } else { 4.0 };
        let step = 50.0;
        // Geniş ekranda kalbin sol kenarı başlığın sol çizgisinde.
        let ax0 = if wide { col.left() + 13.0 } else { col.center().x - (n - 1.0) * step / 2.0 };
        let r = |i: f32| Rect::from_center_size(pos2(ax0 + i * step, y + 16.0), Vec2::splat(36.0));
        if button::heart(ui, Rect::from_center_size(r(0.0).center(), Vec2::splat(26.0)), "simdi", now.liked).clicked() {
            let at = ui.input(|i| i.time);
            self.toggle_like_ui(t, now.liked, at);
        }
        let add = IconButton::new(Icon::ListPlus, t!("simdi.playliste_ekle")).fg(ds::text()).glyph(24.0).id("simdi-ekle").show(ui, r(1.0));
        crate::ui::kit::menu::animated(egui::Popup::menu(&add).align(egui::RectAlign::BOTTOM_START).gap(ds::S2), &add, |ui| self.add_to_playlist_menu(ui, t));
        if IconButton::new(Icon::Radio, t!("simdi.parca_radyosu")).tip(t!("simdi.radyo_ipucu")).fg(ds::text()).glyph(22.0).id("simdi-radyo").show(ui, r(2.0)).clicked() {
            self.engine.send(Cmd::StartRadio(t.clone()));
        }
        let has_share = share.is_some();
        if let Some(url) = share
            && IconButton::new(Icon::Link, t!("simdi.baglanti_kopyala")).fg(ds::text()).glyph(21.0).id("simdi-baglanti").show(ui, r(3.0)).clicked()
        {
            ui.ctx().copy_text(url);
            self.engine.notify(crate::engine::ToastKind::Success, t!("simdi.baglanti_kopyalandi"));
        }
        let more = IconButton::new(Icon::Dots, t!("simdi.diger")).fg(ds::text()).glyph(24.0).id("simdi-menu").show(ui, r(if has_share { 4.0 } else { 3.0 }));
        crate::ui::kit::menu::animated(egui::Popup::menu(&more).align(egui::RectAlign::BOTTOM_START).gap(ds::S2), &more, |ui| {
            self.track_menu_body(ui, t, &[]);
        });
        y += 52.0;

        // İlerleme: SoundCloud'da dalga formu (yorum işaretli), Spotify'da çubuk.
        let bar_w = col.width().min(620.0);
        let bar_x = if wide { col.left() } else { col.center().x - bar_w / 2.0 };
        if let Some(bars) = wave.filter(|_| show_wave) {
            // Zamanlı yorumlar için dalganın üstünde ayrı şerit (eylemlerin üstüne binmesin).
            if show_lane {
                let lane = Rect::from_min_size(pos2(bar_x, y), vec2(bar_w, 44.0));
                self.comment_lane(ui, lane, now);
                y += 56.0;
            }
            let wr = Rect::from_min_size(pos2(bar_x, y), vec2(bar_w, 52.0));
            self.waveform(ui, wr, &bars, now);
            y += 60.0;
        }
        let bar = Rect::from_min_size(pos2(bar_x, y), vec2(bar_w, 6.0));
        self.seek_bar(ui, bar, "simdi-ilerleme", now, 5.0);
        let pos = self.seek_drag.map(|f| (f as f64 * now.dur as f64) as u64).unwrap_or(now.pos).min(now.dur);
        kit::text(ui, bar.left_bottom() + vec2(0.0, 16.0), Align2::LEFT_CENTER, &fmt_duration(pos), ds::time(), ds::text().gamma_multiply(0.78), 60.0);
        let right = if self.fx.remaining { format!("-{}", fmt_duration(now.dur.saturating_sub(pos))) } else { fmt_duration(now.dur) };
        let g = kit::galley(ui, &right, ds::time(), ds::text().gamma_multiply(0.78), 70.0);
        let rr = Align2::RIGHT_CENTER.anchor_size(bar.right_bottom() + vec2(0.0, 16.0), g.size());
        let rresp = kit::click(ui, rr.expand(4.0), "simdi-kalan", t!("simdi.kalan_sure"));
        ui.painter().galley_with_override_text_color(rr.min, g, if rresp.hovered() { ds::text() } else { ds::text().gamma_multiply(0.78) });
        if rresp.clicked() {
            self.fx.remaining = !self.fx.remaining;
            let _ = self.engine.db.set("kalan_sure", if self.fx.remaining { "1" } else { "0" });
        }
        y += 40.0;

        // Denetimler.
        let cx = bar.center().x;
        let mid = pos2(cx, y + 34.0);
        let small = |dx: f32| Rect::from_center_size(pos2(cx + dx, mid.y), Vec2::splat(44.0));
        if IconButton::new(Icon::Shuffle, t!("simdi.karistir")).active(now.shuffle).fg(ds::text()).glyph(22.0).id("np-karistir").show(ui, small(-138.0)).clicked() {
            self.engine.send(Cmd::ToggleShuffle);
        }
        if IconButton::new(Icon::Prev, t!("simdi.onceki")).fg(ds::text()).glyph(30.0).id("np-onceki").show(ui, small(-74.0)).clicked() {
            self.engine.send(Cmd::Prev);
        }
        if self.play_button(ui, mid, 68.0, "simdi", now, true) {
            self.engine.send(Cmd::TogglePlay);
        }
        if IconButton::new(Icon::Next, t!("simdi.sonraki")).fg(ds::text()).glyph(30.0).id("np-sonraki").show(ui, small(74.0)).clicked() {
            self.engine.send(Cmd::Next);
        }
        let ricon = if now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
        if IconButton::new(ricon, t!("simdi.tekrarla")).active(now.repeat != Repeat::Off).fg(ds::text()).glyph(22.0).id("np-tekrar").show(ui, small(138.0)).clicked() {
            self.engine.send(Cmd::CycleRepeat);
        }
        y += 84.0;
        // Ses (telefonda donanım tuşları var: kaydırıcı yok).
        if !ds::phone() {
            let vol_w = 200.0;
            let vrow = pos2(cx, y + 12.0);
            let vicon = Rect::from_center_size(pos2(vrow.x - vol_w / 2.0 - 24.0, vrow.y), Vec2::splat(30.0));
            if IconButton::new(if now.muted || now.volume <= 0.0 { Icon::Mute } else { Icon::Volume }, if now.muted { t!("simdi.sesi_ac") } else { t!("simdi.sessize_al") })
                .id("np-ses")
                .fg(ds::text())
                .glyph(20.0)
                .show(ui, vicon)
                .clicked()
            {
                self.toggle_mute();
            }
            let pill = Rect::from_center_size(vrow, vec2(vol_w, if self.volume_pill { 24.0 } else { 22.0 }));
            let v = if self.volume_pill { slider::volume_pill(ui, pill, now.volume, now.muted) } else { slider::volume(ui, pill, now.volume, now.muted) };
            if let Some(v) = v {
                self.engine.send(Cmd::SetVolume(v));
            }
            y += 44.0;
        }

        // Altta: sıradaki parça ve söz önizlemesi (yer varsa yan yana).
        let cards_h = 68.0;
        if !with_cards || y + cards_h + ds::S2 > col.bottom() {
            return;
        }
        let cards = Rect::from_min_size(pos2(bar_x, y + ds::S2), vec2(bar_w, cards_h));
        let half = if preview.is_some() && next.is_some() { (cards.width() - ds::S3) / 2.0 } else { cards.width() };
        let mut cx0 = cards.left();
        if let Some(n) = next {
            let r = Rect::from_min_size(pos2(cx0, cards.top()), vec2(half, cards_h));
            let resp = kit::click(ui, r, "np-siradaki", t!("simdi.siradakine_gec"));
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            ui.painter().rect_filled(r, ds::r_l(), Color32::from_white_alpha((14.0 + 14.0 * hv) as u8));
            let c = Rect::from_min_size(r.min + Vec2::splat(10.0), Vec2::splat(48.0));
            self.image(ui, n.artwork.as_deref(), c, ds::r_s(), ds::well());
            let tw = r.right() - c.right() - 24.0;
            kit::text_spaced(ui, pos2(c.right() + 12.0, r.center().y - 12.0), Align2::LEFT_CENTER, t!("simdi.siradaki"), Color32::from_white_alpha(170));
            kit::text(ui, pos2(c.right() + 12.0, r.center().y + 9.0), Align2::LEFT_CENTER, &format!("{} · {}", n.title, n.artist), ds::body(), ds::text(), tw);
            if resp.clicked() {
                let manual = self.engine.state.lock().unwrap().queue.manual_len() > 0;
                self.engine.send(if manual { Cmd::JumpQueue(QueueItem::Manual(0)) } else { Cmd::Next });
            }
            cx0 = r.right() + ds::S3;
        }
        if let Some((idx, line, prog)) = preview {
            let r = Rect::from_min_size(pos2(cx0, cards.top()), vec2(half, cards_h));
            let resp = kit::click(ui, r, "np-soz-onizleme", t!("simdi.sozleri_ac"));
            let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
            ui.painter().rect_filled(r, ds::r_l(), Color32::from_white_alpha((14.0 + 14.0 * hv) as u8));
            icons::paint_at(ui.painter(), pos2(r.left() + 30.0, r.center().y), 22.0, Icon::Lyrics, ds::green());
            // Satır tek sıraya sığmıyorsa (dar kart, uzun cümle) etiket çekilir ve satır iki
            // sıraya sarılır: cümle kesilmeden okunur, dolma efekti sıra sıra ilerler.
            let text_l = r.left() + 54.0;
            let fits = {
                let mut job = egui::text::LayoutJob::single_section(line.clone(), egui::TextFormat::simple(ds::title_bold(), Color32::WHITE));
                job.wrap.max_width = f32::INFINITY;
                ui.fonts_mut(|fo| fo.layout_job(job)).size().x * 0.84 <= r.right() - 16.0 - text_l
            };
            let wrap = ui.ctx().animate_bool_with_time(resp.id.with("sar"), !fits, 0.25);
            if wrap < 1.0 {
                kit::text_spaced(ui, pos2(text_l, r.center().y - 12.0), Align2::LEFT_CENTER, t!("simdi.sozler"), Color32::from_white_alpha((170.0 * (1.0 - wrap)) as u8));
            }
            if fits {
                self.live_lyric(ui, Rect::from_min_max(pos2(text_l, r.center().y - 2.0), pos2(r.right() - 16.0, r.bottom() - 6.0)), idx, &line, prog, t_now, ds::title_bold(), Color32::WHITE);
            } else {
                self.live_lyric_block(ui, Rect::from_min_max(pos2(text_l, r.top() + 7.0), pos2(r.right() - 14.0, r.bottom() - 7.0)), idx, &line, prog, t_now, ds::title_bold(), Color32::WHITE);
            }
            if resp.clicked() {
                self.now_tab = 1;
            }
        } else if has_lyrics && half == cards.width() && cx0 == cards.left() {
            // Zamanlı olmayan sözler: yalnız bağlantı.
            let r = Rect::from_min_size(cards.min, vec2(cards.width(), 44.0));
            if button::link(ui, r.left_center(), Align2::LEFT_CENTER, "np-soz-ac", t!("simdi.sozleri_goster"), ds::title_bold(), ds::text(), 200.0).1 {
                self.now_tab = 1;
            }
        }
    }

    /// Çıkan sesin anlık gücü (bas ağırlıklı, 0..1); ses çıkışı yoksa 0.
    pub(crate) fn energy(&self) -> f32 {
        // Geciktirilmiş ölçümden: canlı zeminler de sesle aynı anda nefes alsın.
        (self.heard.bass * 0.65 + self.heard.level * 0.35).clamp(0.0, 1.0)
    }

    /// Söz önizlemesindeki canlı satır (tek sıra). Satır değişince eskisi yukarı kayarken küçülüp
    /// odak dışına düşer ve söner; yenisi aşağıdan hafif yaylanarak, bulanıktan netleşerek gelir.
    /// Söylenen kısım soldan sağa yumuşak kenarla dolar, çalan kelime hafifçe yükselip parlar
    /// (tam söz sayfasıyla aynı çizim: `lyrics::paint_line`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn live_lyric(&mut self, ui: &egui::Ui, r: Rect, idx: usize, line: &str, prog: f32, t_now: f64, font: egui::FontId, lit: Color32) {
        let key = egui::Id::NULL.with("canli-soz");
        let (k, prev, fresh) = lyric_turn(ui, key, idx, line, t_now);
        let painter = ui.painter().with_clip_rect(r.expand2(vec2(2.0, 14.0)).intersect(ui.clip_rect()));
        let atlas = ui.ctx().fonts(|f| f.font_image_size());
        let y = r.center().y;
        let unbounded = |text: &str, f: &egui::FontId| {
            let mut job = egui::text::LayoutJob::single_section(text.to_owned(), egui::TextFormat::simple(f.clone(), Color32::WHITE));
            job.wrap.max_width = f32::INFINITY;
            ui.fonts_mut(|fo| fo.layout_job(job))
        };
        // Satır sığmıyorsa önce yazı biraz küçülür; yine sığmıyorsa satır kesilmez, söylenen yeri
        // izleyerek kayar (kenarlarda yumuşak solma): cümlenin tamamı söylendikçe okunur.
        let fit = |text: &str| {
            let g = unbounded(text, &font);
            if g.size().x > r.width() {
                let size = (font.size * r.width() / g.size().x).max(font.size * 0.82).max(13.0);
                unbounded(text, &egui::FontId::new(size, font.family.clone()))
            } else {
                g
            }
        };
        let vfade = |p: Pos2| ((r.bottom() + 6.0 - p.y) / 12.0).clamp(0.0, 1.0) * ((p.y - (r.top() - 6.0)) / 12.0).clamp(0.0, 1.0);
        if k < 1.0 && !prev.is_empty() {
            let g = fit(&prev);
            let e = lyric_out(k);
            let fill = lyrics::Fill { color: lit, scale: 1.0 - 0.05 * e, blur: 3.5 * e, ..lyrics::Fill::flat(0.9 * (1.0 - e)) };
            lyrics::paint_line(&painter, &g, pos2(r.left(), y - g.size().y / 2.0 - 18.0 * e), atlas, &fill, &|p| vfade(p) * ((r.right() - p.x) / 22.0).clamp(0.0, 1.0));
        }
        let g = fit(line);
        let total: usize = g.rows.iter().map(|row| row.row.glyphs.len()).sum::<usize>().max(1);
        let overflow = (g.size().x - r.width()).max(0.0);
        let sung_x = g.size().x * prog.clamp(0.0, 1.0);
        let shift_id = key.with("kayma");
        let target = if overflow > 0.0 { (sung_x - r.width() * 0.45).clamp(0.0, overflow) } else { 0.0 };
        // Yeni satır baştan başlar (eski satırın kaymasından süzülmez).
        if fresh {
            ui.ctx().animate_value_with_time(shift_id, 0.0, 0.0);
        }
        let shift = ui.ctx().animate_value_with_time(shift_id, target, 0.35);
        let fade = if overflow > 0.0 { 22.0 } else { 0.0 };
        let (fl, fr) = (if shift > 0.5 { fade } else { 0.0 }, if shift < overflow - 0.5 { fade } else { 0.0 });
        let hfade = |p: Pos2| {
            let l = if fl > 0.0 { ((p.x - r.left()) / fl).clamp(0.0, 1.0) } else { 1.0 };
            let rr = if fr > 0.0 { ((r.right() - p.x) / fr).clamp(0.0, 1.0) } else { 1.0 };
            l * rr * vfade(p)
        };
        let reduced = ds::reduced(ui.ctx());
        let fill = lyrics::Fill {
            chars: prog.clamp(0.0, 1.0) * total as f32,
            soft: if reduced { 0.0 } else { font.size * 0.9 },
            lit: 1.0,
            dim: 0.43,
            lift: if reduced { 0.0 } else { font.size * 0.07 },
            glow: if reduced { 0.0 } else { 0.4 },
            color: lit,
            scale: 1.0,
            blur: 0.0,
            enter: k,
        };
        lyrics::paint_line(&painter, &g, pos2(r.left() - shift, y - g.size().y / 2.0), atlas, &fill, &hfade);
        // Süpürme çalarken ilerler; duraklatılmışken (geçiş bittiyse) yeniden çizmeye gerek yok.
        if k < 1.0 || self.engine.state.lock().unwrap().playing {
            crate::ui::ds::tick(ui.ctx());
        }
    }

    /// Söz önizlemesi, iki sıralık hâli: uzun satır kartın genişliğine sarılır (en fazla iki
    /// sıra; sığmazsa yazı küçülür). Söylenen kısım sıra sıra soldan sağa dolar, çalan kelime
    /// yükselip parlar. Satır değişince eskisi yukarı kayıp küçülerek odak dışında söner; yenisi
    /// sıra sıra (alttaki biraz geriden) aşağıdan yaylanarak ve bulanıktan netleşerek gelir.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn live_lyric_block(&mut self, ui: &egui::Ui, r: Rect, idx: usize, line: &str, prog: f32, t_now: f64, font: egui::FontId, lit: Color32) {
        let key = egui::Id::NULL.with("canli-soz-blok");
        let (k, prev, _) = lyric_turn(ui, key, idx, line, t_now);
        let layout = |text: &str| {
            let mut size = font.size;
            loop {
                let mut job = egui::text::LayoutJob::single_section(text.to_owned(), egui::TextFormat::simple(egui::FontId::new(size, font.family.clone()), Color32::WHITE));
                job.wrap.max_width = r.width();
                job.wrap.max_rows = if size <= 12.5 { 2 } else { usize::MAX };
                let g = ui.fonts_mut(|fo| fo.layout_job(job));
                if g.rows.len() <= 2 && g.size().y <= r.height() + 2.0 || size <= 12.5 {
                    return g;
                }
                size -= 0.5;
            }
        };
        let painter = ui.painter().with_clip_rect(r.expand2(vec2(4.0, 16.0)).intersect(ui.clip_rect()));
        let atlas = ui.ctx().fonts(|f| f.font_image_size());
        let vfade = |p: Pos2| ((r.bottom() + 8.0 - p.y) / 14.0).clamp(0.0, 1.0) * ((p.y - (r.top() - 8.0)) / 14.0).clamp(0.0, 1.0);
        if k < 1.0 && !prev.is_empty() {
            let g = layout(&prev);
            let e = lyric_out(k);
            let fill = lyrics::Fill { color: lit, scale: 1.0 - 0.05 * e, blur: 4.0 * e, ..lyrics::Fill::flat(0.9 * (1.0 - e)) };
            lyrics::paint_line(&painter, &g, pos2(r.left(), r.center().y - g.size().y / 2.0 - 20.0 * e), atlas, &fill, &vfade);
        }
        let g = layout(line);
        let total: usize = g.rows.iter().map(|row| row.row.glyphs.len()).sum::<usize>().max(1);
        let reduced = ds::reduced(ui.ctx());
        let size = g.rows.first().and_then(|row| row.row.glyphs.first()).map_or(font.size, |gl| gl.font_height);
        let fill = lyrics::Fill {
            chars: prog.clamp(0.0, 1.0) * total as f32,
            soft: if reduced { 0.0 } else { size * 0.9 },
            lit: 1.0,
            dim: 0.43,
            lift: if reduced { 0.0 } else { size * 0.07 },
            glow: if reduced { 0.0 } else { 0.4 },
            color: lit,
            scale: 1.0,
            blur: 0.0,
            enter: k,
        };
        lyrics::paint_line(&painter, &g, pos2(r.left(), r.center().y - g.size().y / 2.0), atlas, &fill, &vfade);
        if k < 1.0 || self.engine.state.lock().unwrap().playing {
            crate::ui::ds::tick(ui.ctx());
        }
    }

    // ------------------------------------------------------------------ künye sekmesi

    /// Künye: rol gruplarına göre (sanatçı, söz ve beste, yapım ve mühendislik) kişiler ve
    /// rolleri; Spotify'da sayfası olan kişiye tıklayınca sanatçı sayfası. Altta plak şirketi.
    pub(crate) fn now_credits(&mut self, ui: &mut egui::Ui, area: Rect, t: &Track) {
        // Motor tek parçanın künyesini tutar: yuvada başka parçanınki bitmiş duruyorsa bunun
        // isteği sürmüyor demektir (geri dönülen parçada döner durumda kalıyordu), yeniden istenir.
        let other_done = self.engine.state.lock().unwrap().credits.as_ref().is_some_and(|(id, _)| *id != t.id);
        if other_done || self.requested_pages.insert(format!("kunye:{}", t.id)) {
            self.requested_pages.insert(format!("kunye:{}", t.id));
            self.engine.send(Cmd::LoadCredits(t.id.clone()));
        }
        let credits = self.engine.state.lock().unwrap().credits.clone().filter(|(id, _)| *id == t.id).map(|(_, r)| r);
        let c = match credits {
            None => {
                states::arc_spinner(ui, area.center(), 18.0, ds::text());
                return;
            }
            Some(Err(e)) => {
                kit::text_wrapped_centered(ui, area.center(), &t!("simdi.kunye_alinamadi", hata = e), ds::body(), ds::text(), area.width() - 40.0, 3);
                return;
            }
            Some(Ok(c)) => c,
        };
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(area);
        let mut go = None;
        egui::ScrollArea::vertical().id_salt(("kunye", t.id.as_str())).auto_shrink(false).show(&mut child, |ui| {
            let w = ui.available_width().min(760.0);
            let r = kit::space(ui, vec2(w, 44.0));
            kit::text(ui, r.left_center(), Align2::LEFT_CENTER, &t.title, crate::fonts::bold(24.0), ds::text(), w);
            for (group, people) in &c.groups {
                let label = match group.as_str() {
                    "Artist" => t!("simdi.kunye_sanatcilar"),
                    "Composition & Lyrics" => t!("simdi.kunye_soz_beste"),
                    "Production & Engineering" => t!("simdi.kunye_yapim"),
                    "Performers" => t!("simdi.kunye_icracilar"),
                    _ => group.as_str(),
                };
                ui.add_space(ds::S4);
                let r = kit::space(ui, vec2(w, 24.0));
                kit::text_spaced(ui, r.left_center(), Align2::LEFT_CENTER, &label.to_uppercase(), Color32::from_white_alpha(170));
                for (name, role, uri) in people {
                    let (row, resp) = kit::alloc(ui, vec2(w, 54.0));
                    let link = uri.starts_with("spotify:artist:");
                    let hv = ds::anim(ui.ctx(), resp.id.with("h"), link && resp.hovered(), ds::FAST);
                    if hv > 0.0 {
                        ui.painter().rect_filled(row, ds::r_m(), Color32::from_white_alpha((14.0 * hv) as u8));
                    }
                    kit::text(ui, pos2(row.left() + 12.0, row.center().y - 1.0), Align2::LEFT_BOTTOM, name, ds::title_bold(), ds::text(), w - 24.0);
                    kit::text(ui, pos2(row.left() + 12.0, row.center().y + 2.0), Align2::LEFT_TOP, &credit_role(role), ds::small(), Color32::from_white_alpha(190), w - 24.0);
                    kit::label(&resp, egui::Role::Button, name);
                    if link && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        go = Some(uri.clone());
                    }
                }
            }
            if !c.sources.is_empty() {
                ui.add_space(ds::S5);
                let r = kit::space(ui, vec2(w, 24.0));
                kit::text(ui, r.left_center(), Align2::LEFT_CENTER, &t!("simdi.kunye_kaynak", ad = c.sources.join(", ")), ds::small(), Color32::from_white_alpha(170), w);
            }
            ui.add_space(ds::S8);
        });
        if let Some(k) = go {
            self.go(Route::Artist(k));
        }
    }

    // ------------------------------------------------------------------ yorumlar sekmesi

    pub(crate) fn request_comments(&mut self, id: &str) {
        // Künyedeki gibi: yuvada başka parçanın yorumları bitmişse bunun isteği sürmüyor.
        let other_done = self.engine.state.lock().unwrap().comments.as_ref().is_some_and(|(c, _)| c != id);
        if other_done || self.requested_pages.insert(format!("yorum:{id}")) {
            self.requested_pages.insert(format!("yorum:{id}"));
            self.engine.send(Cmd::LoadComments(id.to_string()));
        }
    }

    /// SoundCloud yorumları, parçadaki zamanına göre; çalan ana yakın olanlar vurgulu.
    pub(crate) fn now_comments(&mut self, ui: &mut egui::Ui, area: Rect, t: &Track, now: &Now) {
        let comments = self.engine.state.lock().unwrap().comments.clone().filter(|(id, _)| *id == t.id).map(|(_, r)| r);
        let list = match comments {
            None => {
                states::arc_spinner(ui, area.center(), 18.0, ds::text());
                return;
            }
            Some(Err(e)) => {
                kit::text_wrapped_centered(ui, area.center(), &t!("simdi.yorumlar_alinamadi", hata = e), ds::body(), ds::text(), area.width() - 40.0, 3);
                return;
            }
            Some(Ok(v)) => v,
        };
        if list.is_empty() {
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
            states::empty(&mut c, "yorum-yok", Icon::Comment, t!("simdi.yorum_yok"), t!("simdi.yorum_yok_aciklama"), None);
            return;
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(area);
        let mut seek = None;
        // Çalan ana en yakın yorum (vurgulu ve kendiliğinden görünür).
        let near = list.iter().enumerate().filter(|(_, c)| c.at_ms <= now.pos).max_by_key(|(_, c)| c.at_ms).map(|(i, _)| i);
        egui::ScrollArea::vertical().id_salt(("yorumlar", t.id.as_str())).auto_shrink(false).show(&mut child, |ui| {
            let w = ui.available_width();
            let r = kit::space(ui, vec2(w, 40.0));
            let head = if list.len() == 1 { t!("simdi.yorum_sayisi_1", n = list.len()) } else { t!("simdi.yorum_sayisi", n = list.len()) };
            kit::text(ui, r.left_center(), Align2::LEFT_CENTER, &head, ds::h3(), ds::text(), w);
            for (i, c) in list.iter().enumerate() {
                // Satır: avatar · ad · yorum; sağda zamanı (tıklayınca oraya atlar). Çalan ana
                // en yakın yorum solda turuncu çizgiyle ve hafif zeminle işaretli.
                let stamp = kit::galley(ui, &fmt_duration(c.at_ms), ds::time(), ds::soundcloud(), 80.0);
                let tx = 58.0;
                let body = kit::galley_wrapped(ui, &c.body, ds::body(), ds::text(), w - tx - stamp.size().x - 44.0, 6);
                let h = (body.size().y + 40.0).max(62.0);
                let (r, resp) = kit::alloc(ui, vec2(w, h));
                kit::label(&resp, egui::Role::Button, &format!("{}: {}", c.user, c.body));
                let is_near = near == Some(i) && now.pos.abs_diff(c.at_ms) < 8000;
                let hv = ds::anim(ui.ctx(), resp.id.with("h"), resp.hovered(), ds::FAST);
                let card = r.shrink2(vec2(0.0, 3.0));
                let bg = if is_near { kit::with_alpha(ds::soundcloud(), 26) } else { ds::veil((4.0 + 8.0 * hv) as u8) };
                ui.painter().rect_filled(card, ds::r_m(), bg);
                if is_near {
                    ui.painter().rect_filled(Rect::from_min_size(card.min + vec2(0.0, 10.0), vec2(3.0, card.height() - 20.0)), 1.5, ds::soundcloud());
                }
                self.person_avatar(ui, c.avatar.as_deref(), pos2(r.left() + 30.0, r.top() + 31.0), 16.0);
                kit::text(ui, pos2(r.left() + tx, r.top() + 14.0), Align2::LEFT_TOP, &c.user, ds::title_bold(), ds::text(), w - tx - stamp.size().x - 44.0);
                ui.painter().galley_with_override_text_color(pos2(r.left() + tx, r.top() + 34.0), body, ds::text2());
                // Zaman hapı.
                let pill = Rect::from_min_size(pos2(r.right() - stamp.size().x - 26.0, r.top() + 12.0), vec2(stamp.size().x + 16.0, 22.0));
                ui.painter().rect_filled(pill, 11.0, kit::with_alpha(ds::soundcloud(), (24.0 + 30.0 * hv) as u8));
                ui.painter().galley_with_override_text_color(pos2(pill.left() + 8.0, pill.center().y - stamp.size().y / 2.0), stamp, ds::soundcloud());
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    seek = Some(c.at_ms);
                }
            }
        });
        if let Some(at) = seek {
            self.engine.send(Cmd::Seek(at));
        }
    }

    /// SoundCloud dalga formu: çalınan kısım yeşil, üzerine gelinen yere kadar açık; tıklayınca
    /// o noktaya atlar. Yorumların zamanı dalganın üstünde küçük işaretler; çalan ana yakın
    /// yorum dalganın üstünde kısa bir balonda belirir.
    fn waveform(&mut self, ui: &egui::Ui, rect: Rect, bars: &[f32], now: &Now) {
        let resp = ui.interact(rect, ui.make_persistent_id("dalga-formu"), Sense::click());
        kit::label(&resp, egui::Role::Slider, t!("simdi.dalga_formu"));
        let frac = self.seek_drag.unwrap_or(now.frac());
        let hover_f = resp.hover_pos().map(|p| ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0));
        let n = bars.len().max(1);
        let bw = rect.width() / n as f32;
        for (i, v) in bars.iter().enumerate() {
            let h = (v.clamp(0.0, 1.0) * rect.height()).max(2.0);
            let x = rect.left() + i as f32 * bw;
            let f = (i as f32 + 0.5) / n as f32;
            let col = if f <= frac {
                ds::green()
            } else if hover_f.is_some_and(|h| f <= h) {
                Color32::from_white_alpha(150)
            } else {
                Color32::from_white_alpha(60)
            };
            ui.painter().rect_filled(Rect::from_min_max(pos2(x, rect.bottom() - h), pos2(x + (bw - 1.0).max(1.0), rect.bottom())), 0.0, col);
        }
        if let Some(h) = hover_f
            && now.dur > 0
        {
            slider::bubble(ui, pos2(rect.left() + rect.width() * h, rect.top() - 4.0), &fmt_duration((h as f64 * now.dur as f64) as u64));
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos()
            && now.dur > 0
        {
            let f = ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            self.engine.send(Cmd::Seek((f as f64 * now.dur as f64) as u64));
        }
        let comments = self.engine.state.lock().unwrap().comments.clone();
        if let (Some((id, Ok(list))), Some(t)) = (comments, now.track.as_ref())
            && id == t.id
            && now.dur > 0
        {
            // Yorumların yeri: dalganın altında ince işaretler (çalınan kısımdakiler soluk).
            let playing_at: Option<u64> = ui.data(|d| d.get_temp(egui::Id::NULL.with("yorum-calan"))).flatten();
            for c in list.iter().take(400) {
                let f = (c.at_ms as f32 / now.dur as f32).clamp(0.0, 1.0);
                let x = rect.left() + rect.width() * f;
                let col = if f <= frac { ds::soundcloud().gamma_multiply(0.45) } else { ds::soundcloud().gamma_multiply(0.9) };
                ui.painter().circle_filled(pos2(x, rect.bottom() + 5.0), 1.8, col);
            }
            // Şeritte görünen yorumun işareti: halkalı, belirgin.
            if let Some(at) = playing_at {
                let x = rect.left() + rect.width() * (at as f32 / now.dur as f32).clamp(0.0, 1.0);
                ui.painter().circle_filled(pos2(x, rect.bottom() + 5.0), 3.2, ds::soundcloud());
                ui.painter().circle_stroke(pos2(x, rect.bottom() + 5.0), 5.5, egui::Stroke::new(1.0, ds::soundcloud().gamma_multiply(0.5)));
            }
        }
    }

    /// Zamanlı yorum şeridi (SoundCloud'daki gibi): çalan ana gelen yorum, dalga formundaki
    /// yerinde tek bir hap olarak belirir: yuvarlak avatar, kullanıcı adı, yorum (tek satır).
    /// Hapın altından ince bir çizgi dalgadaki yerine iner. Art arda gelen yorumlar birbirini
    /// ezmesin diye her biri en az `HOLD` kalır, sonra yenisine yumuşakça geçilir; yorum
    /// zamanından `LINGER` sonra söner. Atlanınca (seek) şerit sıfırlanır.
    fn comment_lane(&mut self, ui: &egui::Ui, lane: Rect, now: &Now) {
        const HOLD: f64 = 1.6;
        const LINGER: u64 = 5000;
        const FADE: f64 = 0.22;
        // Geliştirme: tanıtım kaydında başkalarının adları ve yorumları görünmesin.
        if std::env::var_os("SOUNDIFY_DEMO_YORUMSUZ").is_some() {
            return;
        }
        let comments = self.engine.state.lock().unwrap().comments.clone();
        let Some(t) = now.track.as_ref() else { return };
        let list = match comments {
            Some((id, Ok(list))) if id == t.id && now.dur > 0 => list,
            _ => return,
        };
        let key = egui::Id::NULL.with(("yorum-serit", t.id.as_str()));
        let tnow = ui.input(|i| i.time);
        let reduced = ds::reduced(ui.ctx());
        // (gösterilen: sıra ve belirdiği an), (sönen: sıra, söndüğü an), son konum.
        type Lane = (Option<(usize, f64)>, Option<(usize, f64)>, u64);
        let (mut cur, mut prev, last): Lane = ui.data(|d| d.get_temp(key)).unwrap_or((None, None, now.pos));
        // Atlama: geri ya da çok ileri gidildiyse şerit baştan.
        if (now.pos + 1500 < last || now.pos > last + 4000)
            && let Some((i, _)) = cur.take() {
                prev = Some((i, tnow));
            }
        let due = list.iter().enumerate().filter(|(_, c)| c.at_ms <= now.pos && now.pos - c.at_ms < LINGER).max_by_key(|(_, c)| (c.at_ms, std::cmp::Reverse(c.body.len()))).map(|(i, _)| i);
        match (cur, due) {
            (None, Some(d)) => cur = Some((d, tnow)),
            (Some((c, at)), d) if d != Some(c) && tnow - at >= HOLD => {
                prev = Some((c, tnow));
                cur = d.map(|d| (d, tnow));
            }
            _ => {}
        }
        if prev.is_some_and(|(_, at)| tnow - at > FADE || reduced) {
            prev = None;
        }
        ui.data_mut(|d| d.insert_temp(key, (cur, prev, now.pos)));
        // Dalga formu çalan yorumun işaretini vurgulasın.
        ui.data_mut(|d| d.insert_temp(egui::Id::NULL.with("yorum-calan"), cur.map(|(i, _)| list[i].at_ms)));

        let painter = ui.painter().with_clip_rect(lane.expand2(vec2(6.0, 16.0)).intersect(ui.clip_rect()));
        let wave_top = lane.bottom() + 12.0;
        let draw = |app: &mut App, i: usize, alpha: f32, dx: f32| {
            let c = &list[i];
            let x = lane.left() + lane.width() * (c.at_ms as f32 / now.dur as f32).clamp(0.0, 1.0);
            let h = 30.0;
            let max_w = (lane.width() * 0.72).min(440.0);
            let name = kit::galley(ui, &c.user, crate::fonts::bold(12.5), ds::text(), max_w * 0.4);
            let body = kit::galley(ui, &c.body, ds::small(), ds::text2(), max_w - name.size().x - 52.0);
            let w = (40.0 + name.size().x + 8.0 + body.size().x + 14.0).min(max_w);
            // Hap avatarı yorumun yerine hizalı; sağ kenara yakınsa sağdan yaslanır.
            let left = if x + w - 15.0 <= lane.right() { (x - 15.0).max(lane.left()) } else { (x + 15.0 - w).max(lane.left()) };
            let pill = Rect::from_min_size(pos2(left + dx, lane.center().y - h / 2.0), vec2(w, h));
            let a = |c: Color32| c.gamma_multiply(alpha);
            // Kılavuz çizgi: haptan dalgadaki yerine.
            painter.line_segment([pos2(x, pill.bottom()), pos2(x, wave_top)], egui::Stroke::new(1.0, a(ds::soundcloud().gamma_multiply(0.7))));
            painter.circle_filled(pos2(x, wave_top), 2.5, a(ds::soundcloud()));
            kit::shadow(ui, pill, h / 2.0, 14, [0, 4], Color32::from_black_alpha((80.0 * alpha) as u8));
            painter.rect_filled(pill, h / 2.0, a(ds::mix(ds::surface(), Color32::BLACK, 0.35)));
            painter.rect_stroke(pill, h / 2.0, egui::Stroke::new(1.0, a(ds::veil(22))), egui::StrokeKind::Inside);
            let av = pos2(pill.left() + 15.0, pill.center().y);
            match c.avatar.as_deref().filter(|u| !u.contains("default_avatar")) {
                Some(u) if alpha > 0.05 => app.avatar(ui, Some(u), av, 11.0),
                _ => {
                    painter.circle_filled(av, 11.0, a(ds::soundcloud().gamma_multiply(0.3)));
                    let initial: String = c.user.chars().next().map(|ch| ch.to_uppercase().collect()).unwrap_or_default();
                    painter.text(av, Align2::CENTER_CENTER, initial, crate::fonts::bold(11.0), a(ds::text()));
                }
            }
            let tx = pill.left() + 32.0;
            painter.galley_with_override_text_color(pos2(tx, pill.center().y - name.size().y / 2.0), name.clone(), a(ds::text()));
            painter.galley_with_override_text_color(pos2(tx + name.size().x + 8.0, pill.center().y - body.size().y / 2.0), body, a(ds::text2()));
        };
        let mut animating = false;
        if let Some((i, at)) = prev {
            let k = ((tnow - at) / FADE).clamp(0.0, 1.0) as f32;
            animating = true;
            draw(self, i, 1.0 - k, 0.0);
        }
        if let Some((i, at)) = cur {
            let k = if reduced { 1.0 } else { ((tnow - at) / FADE).clamp(0.0, 1.0) as f32 };
            animating |= k < 1.0;
            let e = 1.0 - (1.0 - k).powi(3);
            draw(self, i, e, 6.0 * (1.0 - e));
        }
        if animating {
            crate::ui::ds::tick(ui.ctx());
        } else if cur.is_some() || list.iter().any(|c| c.at_ms > now.pos) {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
        }
    }
}

/// Künyedeki rol adlarının seçili dildeki karşılığı ("Composer, Lyricist" → "Besteci, Söz yazarı").
fn credit_role(role: &str) -> String {
    role.split(", ")
        .map(|r| match r {
            "Main Artist" => t!("simdi.rol_ana_sanatci"),
            "Featured Artist" => t!("simdi.rol_konuk_sanatci"),
            "Composer" => t!("simdi.rol_besteci"),
            "Lyricist" => t!("simdi.rol_soz_yazari"),
            "Producer" => t!("simdi.rol_yapimci"),
            "Co-Producer" => t!("simdi.rol_ortak_yapimci"),
            "Executive Producer" => t!("simdi.rol_yurutucu_yapimci"),
            "Mixing Engineer" => t!("simdi.rol_miks"),
            "Mastering Engineer" => t!("simdi.rol_mastering"),
            "Recording Engineer" => t!("simdi.rol_kayit"),
            "Engineer" => t!("simdi.rol_muhendis"),
            "Writer" | "Songwriter" => t!("simdi.rol_sarki_yazari"),
            "Arranger" => t!("simdi.rol_duzenleyen"),
            other => other,
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Çalan kapağın ortam rengi (kapak henüz çözülmediyse nötr).
fn tint_of(now: &Now) -> Color32 {
    now.art.as_deref().and_then(images::cover_color).map(ds::ambient).unwrap_or(Color32::from_rgb(90, 90, 104))
}

/// Büyük oynatıcının zemini.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Backdrop {
    /// Kapağın yumuşak bulanık, akan hâli.
    Cover,
    /// Kapağın bilinçli olarak pikselli hâli.
    Pixel,
    /// Sanatçı fotoğrafları (hafif bulanık, yavaş yakınlaşan slayt).
    Artist,
    /// Temalar: akışkan mermer (GPU), düz.
    Fluid,
    /// Kapağın renklerinden akan renk ağı (Apple Music'teki gibi).
    Mesh,
    Plain,
}

impl Backdrop {
    fn from_kv(v: Option<&str>) -> Self {
        match v {
            Some("piksel") => Backdrop::Pixel,
            Some("sanatci") => Backdrop::Artist,
            Some("akiskan") => Backdrop::Fluid,
            Some("renk_agi") => Backdrop::Mesh,
            Some("duz") => Backdrop::Plain,
            // Kaldırılan zeminler (kum tepeleri, kutup ışıkları, yıldızlar) akışkana geçer.
            Some("kumul" | "aurora" | "yildiz") => Backdrop::Fluid,
            _ => Backdrop::Cover,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Backdrop::Cover => "kapak",
            Backdrop::Pixel => "piksel",
            Backdrop::Artist => "sanatci",
            Backdrop::Fluid => "akiskan",
            Backdrop::Mesh => "renk_agi",
            Backdrop::Plain => "duz",
        }
    }
}

/// Rengin tonunu çevir (`dh`: tam tur oranı); koyu zeminde seçilsin diye parlaklık korunur.
fn hue_shift(c: Color32, dh: f32) -> Color32 {
    let mut h = egui::ecolor::Hsva::from(c);
    h.h = (h.h + dh).rem_euclid(1.0);
    Color32::from(h)
}

/// Renk ağı: kapağın renginden türetilen beş büyük, yumuşak renk alanı yavaşça dolaşır ve
/// birbirine karışır; üstte ters yönde dönen ikinci bir katman (Apple Music'in canlı zemini gibi).
fn mesh(ui: &egui::Ui, stage: Rect, tint: Color32, t: f64) {
    let base = ds::mix(Color32::from_rgb(10, 10, 14), tint, 0.22);
    ui.painter().rect_filled(stage, ds::r_xl(), base);
    let painter = ui.painter().with_clip_rect(stage.intersect(ui.clip_rect()));
    let cols = [tint, hue_shift(tint, 0.07), hue_shift(tint, -0.09), ds::mix(tint, Color32::WHITE, 0.25), ds::mix(hue_shift(tint, 0.18), Color32::BLACK, 0.2)];
    let t = t as f32;
    for (i, c) in cols.iter().enumerate() {
        let fi = i as f32;
        let a = t * (0.06 + 0.013 * fi) + fi * 1.7;
        let b = t * (0.045 + 0.011 * fi) + fi * 2.9;
        let center = stage.center() + vec2(a.cos() * stage.width() * 0.32, b.sin() * stage.height() * 0.3);
        let r = stage.width().max(stage.height()) * (0.42 - 0.03 * fi);
        for k in 0..22 {
            let f = 1.0 - k as f32 / 22.0;
            painter.circle_filled(center, r * f, kit::with_alpha(*c, (6.0 + 6.0 * (1.0 - f)) as u8));
        }
    }
}

/// Sanatçı zemininde her fotoğrafın kalma süresi ve geçiş süresi (sn).
const ARTIST_SLIDE: f64 = 12.0;
const ARTIST_FADE: f64 = 1.6;

impl App {
    /// Sanatçının bulanık fotoğrafları (Spotify galerisi, başlık görseli, portre) sırayla,
    /// yumuşak geçişle. Sanatçı sayfası henüz yüklenmediyse istenir; o arada kapak.
    fn artist_backdrop(&mut self, ui: &mut egui::Ui, t: &Track, cover: Option<&str>, stage: Rect, live: bool, t_now: f64) {
        let key = t.artist_key();
        let name = t.artist.split(", ").next().unwrap_or_default().to_string();
        let (page, extra) = {
            let st = self.engine.state.lock().unwrap();
            (st.artist_pages.get(&key).cloned(), st.artist_photos.get(&name).cloned())
        };
        if page.is_none() && !key.starts_with("ad:") && self.requested_pages.insert(format!("zemin:{key}")) {
            self.engine.send(Cmd::LoadArtist(key.clone()));
        }
        if extra.is_none() && !name.is_empty() && self.requested_pages.insert(format!("foto:{name}")) {
            self.engine.send(Cmd::LoadArtistPhotos(name.clone()));
        }
        // Geniş görseller önce (TheAudioDB fanart'ı, Spotify bandı), sonra galeri ve portreler.
        let mut imgs: Vec<String> = Vec::new();
        let page_imgs = page.iter().flat_map(|p| p.banner.iter().chain(p.gallery.iter()).chain(p.image.iter()));
        for u in extra.iter().flatten().chain(page_imgs) {
            if !imgs.contains(u) {
                imgs.push(u.clone());
            }
        }
        if imgs.is_empty() {
            self.backdrop(ui, cover, stage, ds::r_xl(), live.then_some(t_now));
            return;
        }
        // Yavaşça yakınlaşıp kayan fotoğraflar (Ken Burns), yumuşak geçişle.
        let n = imgs.len();
        let still = !live || ds::reduced(ui.ctx());
        let slot = if still { 0.0 } else { (t_now / ARTIST_SLIDE).floor() };
        let i = slot as usize % n;
        let p = if still { 0.5 } else { ((t_now - slot * ARTIST_SLIDE) / ARTIST_SLIDE) as f32 };
        let k = if n > 1 && !still { ((t_now - slot * ARTIST_SLIDE) / ARTIST_FADE).clamp(0.0, 1.0) as f32 } else { 1.0 };
        if !self.ken_burns(ui, &imgs[i], stage, p, i, 1.0) && !self.backdrop(ui, cover, stage, ds::r_xl(), live.then_some(t_now)) {
            return;
        }
        if k < 1.0 {
            // Önceki fotoğraf üstte sönerek çıkar (sürdüğü hareketle).
            let j = (i + n - 1) % n;
            self.ken_burns(ui, &imgs[j], stage, 1.0 + p, j, 1.0 - k);
        }
        if !still {
            crate::ui::ds::tick(ui.ctx());
        }
    }

    /// Hafif bulanık fotoğraf, sahneyi kaplayacak biçimde kırpılıp `p` (0..1) ilerledikçe
    /// yakınlaşarak ve `seed`'e göre bir yöne kayarak. Görsel hazırsa true.
    fn ken_burns(&mut self, ui: &egui::Ui, url: &str, stage: Rect, p: f32, seed: usize, alpha: f32) -> bool {
        let uri = images::soft_uri(&crate::ui::data::art(url, 640.0));
        self.keep_image(ui, &uri);
        let Ok(egui::load::TexturePoll::Ready { texture }) = ui.ctx().try_load_texture(&uri, egui::TextureOptions::LINEAR, egui::SizeHint::default()) else {
            return false;
        };
        let (ai, a_s) = (texture.size.x / texture.size.y.max(1.0), stage.width() / stage.height().max(1.0));
        let (uw, uh) = if ai > a_s { (a_s / ai, 1.0) } else { (1.0, ai / a_s) };
        let z = 1.0 / (1.04 + 0.14 * p.clamp(0.0, 1.4));
        let (uw, uh) = (uw * z, uh * z);
        let dirs = [(1.0, 0.25), (-1.0, 0.15), (0.35, -1.0), (-0.3, 0.8)];
        let (dx, dy) = dirs[seed % dirs.len()];
        let m = p.clamp(0.0, 1.4) - 0.5;
        // Yüzler çoğunlukla üst yarıda: dikey odak biraz yukarıda.
        let cx = (0.5 + dx * (1.0 - uw) * 0.45 * m).clamp(uw / 2.0, 1.0 - uw / 2.0);
        let cy = (0.38 + dy * (1.0 - uh) * 0.45 * m).clamp(uh / 2.0, 1.0 - uh / 2.0);
        let uv = Rect::from_center_size(pos2(cx, cy), vec2(uw, uh));
        egui::Image::new(texture).uv(uv).tint(Color32::WHITE.gamma_multiply(alpha)).corner_radius(egui::CornerRadius::same(ds::r_xl() as u8)).paint_at(ui, stage);
        true
    }
}

/// Söz satırı değişimini izle: (geçişin ilerlemesi 0..1, giden satırın metni, satır bu karede mi
/// değişti). Geçiş 0,62 sn; hareket azaltılmışsa hemen.
fn lyric_turn(ui: &egui::Ui, key: egui::Id, idx: usize, line: &str, t_now: f64) -> (f32, String, bool) {
    let (mut cur, mut prev, mut at): (usize, String, f64) = ui.data(|d| d.get_temp(key)).unwrap_or((idx, String::new(), f64::NEG_INFINITY));
    let shown: String = ui.data(|d| d.get_temp(key.with("metin"))).unwrap_or_default();
    let fresh = cur != idx;
    if fresh {
        prev = shown;
        cur = idx;
        at = t_now;
    }
    ui.data_mut(|d| {
        d.insert_temp(key, (cur, prev.clone(), at));
        d.insert_temp(key.with("metin"), line.to_string());
    });
    let k = if ds::reduced(ui.ctx()) { 1.0 } else { ((t_now - at) / 0.62).clamp(0.0, 1.0) as f32 };
    (k, prev, fresh)
}

/// Giden satırın eğrisi: geçişin ilk %70'inde biter (yenisi gelirken alan boşalmış olur).
fn lyric_out(k: f32) -> f32 {
    let k = (k / 0.7).clamp(0.0, 1.0);
    1.0 - (1.0 - k).powi(3)
}
