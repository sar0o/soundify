//! Referansın ölçüleri (design/refs/2-chill-vibes.webp; pencere 1900×1068, pencere koordinatı).
//! Chill'in yerleşimi ve nötr renkleri buradan gelir. Pencere farklı boydaysa kenar sütunları
//! sabit kalır, kart esner.

use eframe::egui::Color32;

/// Üst çubuk (beyaz): satır ortası y 37, içerik kartı y 74'te başlar.
pub(crate) const TOP_H: f32 = 74.0;
/// Üst çubuktaki kare düğmeler (⋯, zil, avatar) ve logo.
pub(crate) const TOP_BTN: f32 = 42.0;
pub(crate) const TOP_BTN_R: f32 = 10.0;
/// Sekme hapı.
pub(crate) const TAB_H: f32 = 42.0;
/// Arama kutusu: 475 geniş, 42 yüksek.
pub(crate) const SEARCH_W: f32 = 475.0;

/// Sol sütun 305 geniş; başlık satırı 66, satır 95, kapak 74 (köşe 12), kapak x 21.
pub(crate) const SIDE_W: f32 = 305.0;
pub(crate) const SIDE_HEAD_H: f32 = 66.0;
pub(crate) const SIDE_ROW: f32 = 95.0;
pub(crate) const SIDE_COVER: f32 = 74.0;
pub(crate) const SIDE_COVER_X: f32 = 21.0;

/// Kart ile sütunlar arası 12, sağ sütun 437, sağ kenar 12.
pub(crate) const GAP: f32 = 12.0;
pub(crate) const PANEL_W: f32 = 437.0;
/// Kart ile oynatıcı arası 11, oynatıcı 105 yüksek.
pub(crate) const PLAYER_GAP: f32 = 11.0;
pub(crate) const PLAYER_H: f32 = 105.0;
pub(crate) const CARD_R: f32 = 22.0;

/// Afiş: 265 yüksek; başlık 76 px kartın solundan 32, üstten 40; meta başlığın 36 altında.
pub(crate) const BANNER_H: f32 = 265.0;
/// Daralmış (kaydırılmış) afiş.
pub(crate) const BANNER_MINI: f32 = 76.0;
pub(crate) const BANNER_PAD: f32 = 32.0;
pub(crate) const TITLE_PX: f32 = 76.0;
/// Oynat düğmesi: Ø76, merkezi kartın sağından 130, afişin üstünden 132.
pub(crate) const PLAY_D: f32 = 76.0;
pub(crate) const PLAY_FROM_RIGHT: f32 = 130.0;
pub(crate) const PLAY_Y: f32 = 132.0;

/// Tablo: afişin altında 70'lik başlık bandı (yazılar afişin 42 altında), satır 69, kapak 52
/// (köşe 6). Sütunlar kartın solundan: # 36, Başlık 74, Albüm %44.7, Eklenme tarihi sağdan
/// 247, Süre sağdan 119, ⋯ sağdan 41 (bkz. `kit::track::Cols::chill`).
pub(crate) const HEAD_H: f32 = 70.0;

/// Renkler (referanstan ölçüldü).
pub(crate) const WHITE: Color32 = Color32::from_rgb(255, 255, 255);
/// Tablo, sağ kart ve oynatıcının nötr grisi.
pub(crate) const GRAY: Color32 = Color32::from_rgb(229, 229, 230);
/// Etkin/üzerine gelinen satır bandı.
pub(crate) const ROW_ON: Color32 = Color32::from_rgb(218, 218, 219);
/// Seçili sekme hapı ve kare düğmeler.
pub(crate) const PILL: Color32 = Color32::from_rgb(228, 227, 229);
/// Oynat düğmelerinin siyahı ve üstündeki simge (referans: siyah daire, beyaz üçgen).
pub(crate) const INK: Color32 = Color32::from_rgb(12, 12, 16);
pub(crate) const ON_INK: Color32 = Color32::from_rgb(255, 255, 255);
/// Koyu simge grisi (seçili olmayan kare düğmeler, oda sekmeleri).
pub(crate) const ICON: Color32 = Color32::from_rgb(40, 39, 46);
/// Arama kutusu.
pub(crate) const SEARCH: Color32 = Color32::from_rgb(229, 229, 230);
