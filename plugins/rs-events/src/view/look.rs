//! The mockup's colours, fonts and icons (`EventViewer.dc.html`).
use winrust_common::style;
use winrust_ui::gfx::{Font, Rgba};
use winrust_ui::widgets::look as wl;

use crate::values::Kind;

pub const WIN: Rgba = Rgba::pair(0x1b1c22, 0xfbfbfc);
pub const BAR: Rgba = Rgba::pair(0x141519, 0xeef0f3);
pub const WELL: Rgba = Rgba::pair(0x16171c, 0xf1f2f5);
pub const WARN: Rgba = Rgba::pair(0xf0b35a, 0xb45309);

pub const BODY: Font = Font::new(13.0, 400);
pub const SMALL: Font = Font::new(12.0, 400);

/// `oklch(l c h / a)` in sRGB.
pub fn oklch(l: f32, c: f32, h: f32, a: f32) -> Rgba {
    let (sa, ca) = h.to_radians().sin_cos();
    let (aa, bb) = (c * ca, c * sa);
    let l_ = (l + 0.396_337_8 * aa + 0.215_803_76 * bb).powi(3);
    let m_ = (l - 0.105_561_35 * aa - 0.063_854_17 * bb).powi(3);
    let s_ = (l - 0.089_484_18 * aa - 1.291_485_5 * bb).powi(3);
    let lin = [4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_93 * s_, -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_4 * s_, -0.004_196_086 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_];
    let g = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        if x <= 0.003_130_8 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
    };
    Rgba::new(g(lin[0]), g(lin[1]), g(lin[2]), a)
}

/// `.ti`: a tinted tile, its ink and its plate.
pub fn tile(h: f32) -> (Rgba, Rgba) {
    if style::light() { (oklch(0.48, 0.13, h, 1.0), oklch(0.6, 0.14, h, 0.13)) } else { (oklch(0.8, 0.1, h, 1.0), oklch(0.7, 0.13, h, 0.2)) }
}

/// `.ni`: the icon of a log in the list.
pub fn nav_ink(h: f32) -> Rgba {
    if style::light() { oklch(0.5, 0.12, h, 1.0) } else { oklch(0.78, 0.09, h, 1.0) }
}

/// The accent as text (`--accT`).
pub fn accent_text() -> Rgba {
    wl::accent().accent_text()
}

pub fn level_color(k: Kind) -> Rgba {
    match k {
        Kind::Critical | Kind::Error => wl::RED,
        Kind::Warning => WARN,
        Kind::Info => accent_text(),
        Kind::Verbose => wl::T3,
    }
}

pub fn level_icon(k: Kind) -> &'static str {
    match k {
        Kind::Critical => "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM8.5 8.5l7 7M15.5 8.5l-7 7",
        Kind::Error => "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7.5v5.5M12 16.5h.01",
        Kind::Warning => "M12 8.5v5M12 16.5h.01M10.3 3.9L2.5 17.5a2 2 0 0 0 1.7 3h15.6a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z",
        Kind::Info => "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 11v5.5M12 7.5h.01",
        Kind::Verbose => "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z",
    }
}

pub fn level_name(k: Kind) -> &'static str {
    match k {
        Kind::Critical => t!("Критическое", "Critical", ja: "重大", pt: "Crítico", zh: "关键"),
        Kind::Error => t!("Ошибка", "Error", ja: "エラー", pt: "Erro", zh: "错误"),
        Kind::Warning => t!("Предупреждение", "Warning", ja: "警告", pt: "Aviso", zh: "警告"),
        Kind::Info => t!("Сведения", "Information", ja: "情報", pt: "Informações", zh: "信息"),
        Kind::Verbose => t!("Подробно", "Verbose", ja: "詳細", pt: "Detalhado", zh: "详细"),
    }
}

pub const PC: &str = "M4 5h16v11H4zM9 20h6M12 16v4";
pub const APP_GLYPH: &str = "M5 7h14M5 12h9M5 17h12";
pub const SHIELD: &str = "M12 3l7 3v5.5c0 4.2-2.9 7.6-7 9-4.1-1.4-7-4.8-7-9V6z";
pub const LOCK: &str = "M7 11V8a5 5 0 0 1 10 0v3M6 11h12v9H6z";
pub const SEARCH: &str = "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4";
pub const REFRESH: &str = "M20 12a8 8 0 1 1-2.6-5.9M20 4.5V9h-4.5";
pub const EXPAND: &str = "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5";
pub const COLLAPSE: &str = "M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5";
pub const TRASH: &str = "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13";

/// The four Windows logs: their icon and hue.
pub fn windows_icon(path: &str) -> (&'static str, f32) {
    match path {
        "System" => (PC, 235.0),
        "Application" => ("M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z", 285.0),
        "Security" => (SHIELD, 25.0),
        _ => ("M12 4v10M8 10l4 4 4-4M5 19h14", 155.0),
    }
}
