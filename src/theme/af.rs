//! Air Frecuency's Android controls and typography.
use std::sync::LazyLock;

use egui::{Color32, FontFamily, FontId, RichText};

pub const NAME: &str = "Air Frecuency";
pub const ACTIVE: bool = cfg!(target_os = "android");
pub const SIGNAL: Color32 = Color32::from_rgb(255, 212, 0);
pub const COAL: Color32 = Color32::from_rgb(17, 17, 17);
pub const STEEL: Color32 = Color32::from_rgb(45, 45, 45);
pub const BARLOW: &[u8] = include_bytes!("../../assets/fonts/BarlowCondensed-Black.ttf");
pub const FONT: &str = "af-barlow-condensed";

static DISPLAY: LazyLock<FontFamily> = LazyLock::new(|| FontFamily::Name(FONT.into()));

pub fn logo() -> egui::Image<'static> {
    egui::Image::from_bytes("bytes://app-icon/air-frecuency.png", include_bytes!("../../android/app/src/main/res/drawable-nodpi/ic_launcher.png"))
}

pub fn display(size: f32) -> FontId {
    FontId::new(size, DISPLAY.clone())
}

pub fn ink() -> Color32 {
    if super::light() { Color32::from_rgb(109, 86, 0) } else { SIGNAL }
}

pub fn heading(label: &str, normal: FontId) -> RichText {
    if ACTIVE {
        RichText::new(label.to_uppercase()).font(display(normal.size)).color(ink())
    } else {
        RichText::new(label).font(normal).color(super::text())
    }
}
