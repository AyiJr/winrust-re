//! A line of text on the grid of cells, for the places that are not the terminal's cells: a command in a block, the composer's line, the
//! rows of the popup. Each narrow character takes one cell, a wide one (an ideograph, an emoji) two and is drawn alone, so that a glyph
//! of another face cannot push the rest of the line off its columns.
use unicode_width::UnicodeWidthChar;
use winrust_ui::gfx::{Canvas, Rgba};

use super::grid::plain;

/// How many cells the text takes.
#[must_use]
pub fn cells_of(s: &str) -> usize {
    s.chars().map(|c| UnicodeWidthChar::width(c).unwrap_or(0)).sum()
}

/// Draws `s` with its first cell's top left corner at `(x, y)`; returns how many cells it took.
#[allow(clippy::too_many_arguments)] // where, how big, how and in which colour: the call of every run
pub fn mono_line(c: &mut Canvas<'_>, s: &str, x: f32, y: f32, cell: (f32, f32), px: f32, bold: bool, color: Rgba) -> usize {
    let mut col = 0;
    let (mut run, mut run_col) = (String::new(), 0);
    let flush = |c: &mut Canvas<'_>, run: &mut String, at: usize| {
        if !run.is_empty() {
            c.mono_text(run, x + at as f32 * cell.0, y, cell, px, bold, false, color);
            run.clear();
        }
    };
    for ch in s.chars() {
        let w = UnicodeWidthChar::width(ch).unwrap_or(0);
        if w == 0 {
            continue;
        }
        if w == 1 && plain(ch) {
            if run.is_empty() {
                run_col = col;
            }
            run.push(ch);
        } else {
            flush(c, &mut run, run_col);
            let mut one = String::new();
            one.push(ch);
            c.mono_text(&one, x + col as f32 * cell.0, y, cell, px, bold, false, color);
        }
        col += w;
    }
    flush(c, &mut run, run_col);
    col
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_wide_and_combining_characters_take_their_cells() {
        assert_eq!(cells_of("git status"), 10);
        assert_eq!(cells_of("\u{4e2d}\u{6587}"), 4);
        assert_eq!(cells_of("e\u{301}"), 1, "an accent takes no cell of its own");
        assert_eq!(cells_of(""), 0);
    }
}
