//! The mockup's colours, fonts and icons (`DiskManagement.dc.html`).
use winrust_common::style;
use winrust_ui::gfx::{Font, Rgba};
use winrust_ui::widgets::look as wl;

pub const WIN: Rgba = Rgba::pair(0x1b1c22, 0xfbfbfc);
pub const BAR: Rgba = Rgba::pair(0x141519, 0xeef0f3);
pub const WELL: Rgba = Rgba::pair(0x16171c, 0xf1f2f5);
pub const OK: Rgba = Rgba::pair(0x4cc38a, 0x16a34a);
pub const WARN: Rgba = Rgba::pair(0xf0b35a, 0xb45309);
/// `--redF`: the fill of what cannot be undone.
pub const RED_FILL: Rgba = Rgba::pair(0xe5484d, 0xdc2626);

pub const BODY: Font = Font::new(13.0, 400);
pub const SMALL: Font = Font::new(12.0, 400);
pub const NOTE: Font = Font::new(12.5, 400);
pub const STRONG: Font = Font::new(13.0, 500);

/// `rgba(var(--ink), a)`.
pub fn ink(a: f32) -> Rgba {
    Rgba::white(a)
}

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

/// The hue of a volume by its letter (`hue` of the mockup).
pub fn hue(letter: Option<char>) -> f32 {
    match letter {
        Some('C') => 235.0,
        Some('D') => 160.0,
        Some('E') => 285.0,
        Some('F') => 30.0,
        Some('G') => 100.0,
        Some('H') => 330.0,
        Some(l) => ((l as u32 * 53) % 360) as f32,
        None => 250.0,
    }
}

/// `.ti` and `.bdg.c`: a tinted tile, its ink and its plate.
pub fn tile(h: f32) -> (Rgba, Rgba) {
    if style::light() { (oklch(0.45, 0.13, h, 1.0), oklch(0.6, 0.14, h, 0.14)) } else { (oklch(0.82, 0.1, h, 1.0), oklch(0.7, 0.13, h, 0.2)) }
}

/// `.bdg.c` of a selected row.
pub fn tile_on(h: f32) -> Rgba {
    oklch(0.7, 0.13, h, 0.3)
}

/// `.bar.c i`: the used part of a volume.
pub fn bar_fill(h: f32) -> Rgba {
    if style::light() { oklch(0.58, 0.14, h, 1.0) } else { oklch(0.74, 0.12, h, 1.0) }
}

/// `.seg.vol`: the plate of a volume in the map and its used part, as it stands (`on`) or not.
pub fn seg_vol(h: f32, on: bool, hover: f32) -> (Rgba, Rgba) {
    let light = style::light();
    let plate = match (on, light) {
        (true, _) => oklch(0.7, 0.13, h, 0.16),
        (false, true) => oklch(0.62, 0.14, h, 0.12),
        (false, false) => oklch(0.7, 0.13, h, 0.13 + 0.05 * hover),
    };
    let used = match (on, light) {
        (true, _) => oklch(0.7, 0.13, h, 0.42),
        (false, true) => oklch(0.62, 0.14, h, 0.3),
        (false, false) => oklch(0.7, 0.13, h, 0.34),
    };
    (plate, used)
}

/// The ring of a selected volume in the map.
pub fn seg_ring(h: f32) -> Rgba {
    if style::light() { oklch(0.55, 0.14, h, 1.0) } else { oklch(0.78, 0.12, h, 1.0) }
}

pub fn accent() -> Rgba {
    wl::accent()
}

pub const APP: &str = "M4 7h16v10H4zM4 13h16M16.5 15.5h.01";
pub const USB: &str = "M9 3h6v5H9zM7 8h10v9a4 4 0 0 1-4 4h-2a4 4 0 0 1-4-4zM11 5.5h.01M13 5.5h.01";
pub const LOCK: &str = "M7 11V8a5 5 0 0 1 10 0v3M6 11h12v9H6z";
pub const PLUS: &str = "M12 6v12M6 12h12";
pub const SHIELD: &str = "M12 3l7 3v5.5c0 4.2-2.9 7.6-7 9-4.1-1.4-7-4.8-7-9V6z";
pub const REFRESH: &str = "M20 12a8 8 0 1 1-2.6-5.9M20 4.5V9h-4.5";
pub const CHEVRON: &str = "M9 6l6 6-6 6";
pub const SPIN: &str = "M12 3a9 9 0 1 0 9 9";
