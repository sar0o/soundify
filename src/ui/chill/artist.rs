//! Sanatçı: fotoğraf bandı varsa kenardan kenara afiş, yoksa yuvarlak portreli afiş; dev ad,
//! rozet, aylık dinleyici / takipçi, Takip et, radyo, karıştır. Altında servisin düzeni (Spotify:
//! popüler + son yayın, diskografi, listeler, benzerler, hakkında; SoundCloud: sekmeler) Chill
//! bileşenleriyle. Diskografi sayfası da burada.

use eframe::egui::{self, Rect, vec2};

use crate::ui::{App, pages::artist::artist_hero_spec};

impl App {
    pub(crate) fn chill_artist(&mut self, ui: &mut egui::Ui, card: Rect, key: &str) {
        let c = self.artist_view(key);
        let banner = Rect::from_min_size(card.min, vec2(card.width(), super::kit::banner_h(card)));
        let hero = artist_hero_spec(&c);
        let side = hero.banner.is_none();
        let out = self.chill_banner(ui, banner, hero, side);
        self.apply_artist_hero(ui.ctx(), &c, &out);
        if key.starts_with("sc-user:") {
            let tab_id = ui.make_persistent_id(("sc-sekme", key));
            let mut tab: crate::ui::pages::artist::ScTab = ui.data(|d| d.get_temp(tab_id)).unwrap_or_default();
            self.chill_body(ui, card, banner.bottom(), &format!("sanatci-{key}"), |app, ui, vp| {
                app.sc_artist_body(ui, &c, vp, tab_id, &mut tab);
            });
        } else {
            self.chill_body(ui, card, banner.bottom(), &format!("sanatci-{key}"), |app, ui, _| {
                app.sp_artist_body(ui, &c);
            });
        }
    }
}

impl App {
    /// Sanatçının bütün yayınları: kolajlı başlık, tür hapları, yeni/eski, büyük kart ızgarası.
    pub(crate) fn chill_discography(&mut self, ui: &mut egui::Ui, card: Rect, key: &str) {
        use crate::{
            icons::Icon,
            ui::{
                Route, ds,
                kit::{self, states},
                pages::artist::{album_cards, disco_items, disco_labels},
            },
        };
        let (disc, name, totals) = {
            let st = self.engine.state.lock().unwrap();
            let page = st.artist_pages.get(key);
            (st.discographies.get(key).cloned().unwrap_or_default(), page.map(|p| p.name.clone()).unwrap_or_default(), page.map(|p| p.totals).unwrap_or_default())
        };
        let sc = key.starts_with("sc-user:");
        let filter_id = ui.make_persistent_id(("disko-suz", key));
        let order_id = ui.make_persistent_id(("disko-sira", key));
        let mut filter: u8 = ui.data(|d| d.get_temp(filter_id)).unwrap_or(0);
        let mut oldest: bool = ui.data(|d| d.get_temp(order_id)).unwrap_or(false);
        let covers: Vec<Option<String>> = disc.items.iter().map(|a| a.image.clone()).collect();
        let sub = match disc.items.len() {
            0 => String::new(),
            1 => t!("sanatci.yayin_bir").to_string(),
            n => t!("sanatci.yayin_n", n = n),
        };
        let title = if name.is_empty() { t!("sanatci.diskografi").to_string() } else { name.clone() };
        let top = self.chill_head(ui, card, &title, &sub, &covers);
        self.chill_body(ui, card, top, &format!("disko-{key}"), |app, ui, _| {
            let w = ui.available_width();
            let row = kit::space(ui, vec2(w, 40.0));
            let labels = disco_labels(sc, totals);
            let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
            if let (Some(i), _) = super::kit::pills(ui, row.min, &format!("disko-{key}"), &refs, filter as usize) {
                filter = i as u8;
                ui.data_mut(|d| d.insert_temp(filter_id, filter));
            }
            let (br, back) = super::kit::soft_button(ui, row.right_center(), egui::Align2::RIGHT_CENTER, ("disko-sanatci", key), t!("album.sanatci_sayfasi"), Some(Icon::User));
            if back.clicked() {
                app.go(Route::Artist(key.to_string()));
            }
            let (_, resp) = super::kit::soft_button(ui, egui::pos2(br.left() - ds::S2, row.center().y), egui::Align2::RIGHT_CENTER, ("disko-sira", key), if oldest { t!("sanatci.en_eski") } else { t!("sanatci.en_yeni") }, Some(if oldest { Icon::SortUp } else { Icon::SortDown }));
            if resp.on_hover_text(t!("sanatci.sirala_ipucu")).clicked() {
                oldest = !oldest;
                ui.data_mut(|d| d.insert_temp(order_id, oldest));
            }
            ui.add_space(ds::S5);
            if disc.items.is_empty() {
                if let Some(e) = &disc.error {
                    if kit::states::error(ui, "disko-hata", &t!("sanatci.yayinlar_alinamadi", hata = e), true) {
                        app.engine.send(crate::engine::Cmd::LoadDiscography(key.to_string()));
                    }
                } else {
                    states::skeleton_rows(ui, 4);
                }
                return;
            }
            let owned = disco_items(&disc.items, sc, filter, oldest);
            if owned.is_empty() {
                states::empty(ui, "disko-bos", Icon::Disc, t!("sanatci.tur_yok"), t!("sanatci.tur_yok_ipucu"), None);
                return;
            }
            let cards = album_cards(&owned);
            if let Some((i, o)) = app.chill_card_grid(ui, &format!("disko-izgara-{filter}-{oldest}"), &cards, 176.0)
                && (o.open || o.play)
            {
                app.open_release(&owned[i], o.play);
            }
        });
    }
}
