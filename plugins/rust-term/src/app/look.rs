//! The terminal's own colours, as the design's CSS writes them (`[data-root]` and `[data-theme=light]`): dark value, light value. The 16
//! colours of a console are the design's output colours (`--red`, `--green`, `--yel`, `--blu`, `--vio`, `--cyn`), so a program's red is the
//! design's red; the rest of the 256 are the xterm cube and ramp, and a true colour is what the program wrote.
use winrust_ui::gfx::Rgba;

use crate::vt::grid::Color;

/// The window and the panes: `--win`, `--pane`.
pub const PANE: Rgba = Rgba::pair(0x15161b, 0xfbfbfc);
/// The caption: `--bar`.
pub const BAR: Rgba = Rgba::pair(0x1d1e24, 0xeff0f3);
/// The output's own colour: `--out` (what a program that sets no colour is written in).
pub const FG: Rgba = Rgba::pair(0xc3c7d1, 0x3a3f4b);
/// The brighter text (`--t1`): a bold default.
pub const FG_BOLD: Rgba = Rgba::pair(0xeceef4, 0x1b1d23);
/// The text of a failed command: `--red` and the plate of its pill.
pub const RED: Rgba = Rgba::pair(0xff8a8f, 0xc8333a);
pub const RED_BAR: Rgba = Rgba::new(0xe5 as f32 / 255.0, 0x48 as f32 / 255.0, 0x4d as f32 / 255.0, 1.0);
/// A warning: `--yel` (the pill and the bar of a block that worked with warnings) and `--amber` (its time, the changed files of a branch).
pub const YEL: Rgba = Rgba::pair(0xf2cc6b, 0x8a5d00);
pub const AMBER: Rgba = Rgba::pair(0xffb877, 0xa95b06);
/// `--blu`: a folder in a completion list.
pub const BLU: Rgba = Rgba::pair(0x7aa9ff, 0x2557c4);
/// The text selection: the accent, as the design's selected block is (`color-mix(accent 35%)`).
pub const SELECTION_ALPHA: f32 = 0.35;

/// A footer chip's plate and its text, per shell kind (`PROF` of the design).
pub struct Chip {
    pub bg: u32,
    pub fg: Rgba,
    pub soft: Rgba,
}

#[must_use]
pub fn chip(kind: super::backend::Kind) -> Chip {
    use super::backend::Kind::*;
    match kind {
        Pwsh => Chip { bg: 0x2b5fc9, fg: Rgba::pair(0xa8c4ff, 0x2a4ea0), soft: Rgba::css(43, 95, 201, 0.2) },
        WindowsPowerShell => Chip { bg: 0x1d3f8a, fg: Rgba::pair(0x8fb0ef, 0x1d3f8a), soft: Rgba::css(29, 63, 138, 0.3) },
        Cmd => Chip { bg: 0x4b5163, fg: Rgba::pair(0xc7ccd8, 0x4b5163), soft: Rgba::css(110, 116, 134, 0.2) },
        Wsl => Chip { bg: 0xc2541f, fg: Rgba::pair(0xffb48a, 0x9c3f10), soft: Rgba::css(194, 84, 31, 0.2) },
    }
}

/// The 16 colours: dark value, light value.
const ANSI: [Rgba; 16] = [
    Rgba::pair(0x2a2c35, 0x1b1d23),
    Rgba::pair(0xff8a8f, 0xc8333a),
    Rgba::pair(0x7fe0ad, 0x18804d),
    Rgba::pair(0xf2cc6b, 0x8a5d00),
    Rgba::pair(0x7aa9ff, 0x2557c4),
    Rgba::pair(0xc0a5f5, 0x6a43c2),
    Rgba::pair(0x6fd3e0, 0x0b7380),
    Rgba::pair(0xc3c7d1, 0x6a7080),
    Rgba::pair(0x5f6474, 0x6a7080),
    Rgba::pair(0xffa8ac, 0xd9454c),
    Rgba::pair(0x9aebc3, 0x1f9a5f),
    Rgba::pair(0xf7dc92, 0xa97100),
    Rgba::pair(0x9cbfff, 0x3b6fe0),
    Rgba::pair(0xd3bef8, 0x8559dc),
    Rgba::pair(0x90e0ea, 0x1296a6),
    Rgba::pair(0xeceef4, 0x2c303a),
];

/// A colour of the design that is the same in both modes (a shell's chip), `0xRRGGBB`.
#[must_use]
pub fn plain(v: u32) -> Rgba {
    rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    Rgba::new(f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0, 1.0)
}

/// The colour of an index of the 256-colour palette.
#[must_use]
pub fn indexed(i: u8) -> Rgba {
    match i {
        0..=15 => ANSI[usize::from(i)],
        16..=231 => {
            let n = i - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
            rgb(level(n / 36), level(n / 6 % 6), level(n % 6))
        }
        _ => {
            let v = 8 + 10 * (i - 232);
            rgb(v, v, v)
        }
    }
}

/// A foreground: the cell's colour, `bold` taking the bright half of the first eight (as consoles do) and the default colour its
/// brighter shade.
#[must_use]
pub fn fg(c: Color, bold: bool) -> Rgba {
    match c {
        Color::Default => {
            if bold {
                FG_BOLD
            } else {
                FG
            }
        }
        Color::Indexed(i) if i < 8 && bold => ANSI[usize::from(i) + 8],
        Color::Indexed(i) => indexed(i),
        Color::Rgb(r, g, b) => rgb(r, g, b),
    }
}

/// A background, `None` for the pane's own.
#[must_use]
pub fn bg(c: Color) -> Option<Rgba> {
    match c {
        Color::Default => None,
        Color::Indexed(i) => Some(indexed(i)),
        Color::Rgb(r, g, b) => Some(rgb(r, g, b)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cube_and_the_ramp_are_xterm_s() {
        assert_eq!(indexed(16), rgb(0, 0, 0));
        assert_eq!(indexed(21), rgb(0, 0, 255));
        assert_eq!(indexed(196), rgb(255, 0, 0));
        assert_eq!(indexed(231), rgb(255, 255, 255));
        assert_eq!(indexed(232), rgb(8, 8, 8));
        assert_eq!(indexed(255), rgb(238, 238, 238));
    }

    #[test]
    fn bold_lifts_the_first_eight() {
        assert_eq!(fg(Color::Indexed(1), true), ANSI[9]);
        assert_eq!(fg(Color::Indexed(1), false), ANSI[1]);
        assert_eq!(fg(Color::Indexed(9), true), ANSI[9]);
        assert_eq!(fg(Color::Default, true), FG_BOLD);
    }

    #[test]
    fn true_colour_is_what_the_program_wrote() {
        assert_eq!(fg(Color::Rgb(1, 2, 3), false), rgb(1, 2, 3));
        assert_eq!(bg(Color::Default), None);
        assert_eq!(bg(Color::Rgb(255, 0, 0)), Some(rgb(255, 0, 0)));
    }
}
