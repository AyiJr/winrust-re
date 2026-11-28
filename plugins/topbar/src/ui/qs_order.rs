//! The order of the quick settings tiles: the user drags them (or moves them with Alt and the arrows) and the panel keeps
//! what they chose.
//!
//! The order is a list of all nine tiles by place, whether this machine shows them or not: a tile that is hidden today (no
//! hotspot, no battery) keeps its place in the list and stands there again the day it comes back. It is saved to
//! `%APPDATA%\topbar-qs-order.txt`, one tile name per line, next to the bar's other user files. Names and not numbers, so
//! that a version that adds or drops a tile reads an older file without putting anything in the wrong place.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// How many tiles there are.
pub const N: usize = 9;

/// The name each tile has in the file, by its number in the panel.
pub const IDS: [&str; N] = ["wifi", "bluetooth", "airplane", "accessibility", "saver", "dark", "hotspot", "night", "project"];

/// The tiles by place: `order[0]` is the number of the tile in the first slot.
pub type Order = [usize; N];

/// The design's order.
pub const DEFAULT: Order = [0, 1, 2, 3, 4, 5, 6, 7, 8];

/// How far (DIPs) the pointer goes from where the button went down before the press is a drag and not a click.
pub const THRESHOLD: f32 = 5.0;

/// The saved order as the panel uses it. A name that is not a tile (a file of a newer version, a typo) and a name said
/// twice are skipped; the tiles the file does not name follow in the design's order, so a new tile appears at the end.
#[must_use]
pub fn parse(s: &str) -> Order {
    let mut v: Vec<usize> = Vec::with_capacity(N);
    let named = s.lines().filter_map(|l| IDS.iter().position(|id| id.eq_ignore_ascii_case(l.trim())));
    for i in named.chain(DEFAULT) {
        if !v.contains(&i) {
            v.push(i);
        }
    }
    std::array::from_fn(|i| v[i])
}

/// What is written to the file.
#[must_use]
pub fn text(o: &Order) -> String {
    o.iter().map(|&i| format!("{}\n", IDS[i])).collect()
}

/// The tiles this machine shows, in their order.
#[must_use]
pub fn visible(o: &Order, present: &[bool; N]) -> Vec<usize> {
    o.iter().copied().filter(|&i| present[i]).collect()
}

/// The slot `tile` stands in, counting only the tiles that are shown.
#[must_use]
pub fn slot_of(o: &Order, present: &[bool; N], tile: usize) -> Option<usize> {
    visible(o, present).iter().position(|&i| i == tile)
}

/// `tile` put into slot `to` of the tiles that are shown: the ones between its old place and the new one move up by one,
/// as a row of books does. A hidden tile stays at the very place of the list it had, so that the order the user made
/// around it is still there when it comes back.
#[must_use]
pub fn moved(o: &Order, present: &[bool; N], tile: usize, to: usize) -> Order {
    let mut shown = visible(o, present);
    let Some(from) = shown.iter().position(|&i| i == tile) else { return *o };
    shown.remove(from);
    shown.insert(to.min(shown.len()), tile);
    let mut next = shown.into_iter();
    // the hidden tiles keep their places, the shown ones fill the rest in their new order
    std::array::from_fn(|k| if present[o[k]] { next.next().unwrap_or(o[k]) } else { o[k] })
}

/// Whether a pointer that went down at `press` and is at `at` now has left the spot: a drag. Under this a press is still a
/// click, so a hand that trembles toggles the tile instead of picking it up.
#[must_use]
pub fn is_drag(press: (f32, f32), at: (f32, f32)) -> bool {
    (at.0 - press.0).abs().max((at.1 - press.1).abs()) > THRESHOLD
}

/// The slot of a grid of `n` tiles in `cols` columns that a point falls into: `origin` is the grid's top left corner, `pitch`
/// the distance from one tile to the next (the tile and its gap). The point is the middle of the dragged tile, so it takes
/// a slot once it is more over that slot than over its neighbour. A point outside the grid means the nearest slot, and the
/// empty cells after the last tile mean the last one.
#[must_use]
pub fn drop_slot(at: (f32, f32), origin: (f32, f32), pitch: (f32, f32), cols: usize, n: usize) -> usize {
    if n == 0 || cols == 0 {
        return 0;
    }
    let rows = n.div_ceil(cols);
    let cell = |v: f32, o: f32, p: f32, max: usize| (((v - o) / p).floor().max(0.0) as usize).min(max - 1);
    let (col, row) = (cell(at.0, origin.0, pitch.0, cols), cell(at.1, origin.1, pitch.1, rows));
    (row * cols + col).min(n - 1)
}

/// The renderer draws the panel into pictures: the user's own file is neither read nor written by it.
static HEADLESS: AtomicBool = AtomicBool::new(false);

/// From now on this process leaves the user's file alone (`topbar --render-panel`, the benchmark).
pub fn headless() {
    HEADLESS.store(true, Relaxed);
}

fn file() -> Option<PathBuf> {
    if cfg!(test) || HEADLESS.load(Relaxed) {
        return None; // a test or a render must never change what the user arranged
    }
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("topbar-qs-order.txt"))
}

/// The user's order; the design's when nothing was saved.
#[must_use]
pub fn load() -> Order {
    file().and_then(|f| std::fs::read_to_string(f).ok()).map_or(DEFAULT, |s| parse(&s))
}

/// Remembers the order for the next time the panel opens and for the next run of the bar.
pub fn save(o: &Order) {
    if let Some(f) = file() {
        let _ = std::fs::write(f, text(o));
    }
}

/// Back to the design's order ("Reset everything to defaults"): no file means the default, so the file goes.
pub fn reset() {
    if let Some(f) = file() {
        let _ = std::fs::remove_file(f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [bool; N] = [true; N];

    #[test]
    fn a_saved_order_comes_back_as_it_was_written() {
        let o: Order = [8, 0, 1, 2, 3, 4, 5, 6, 7];
        assert_eq!(text(&o).lines().next(), Some("project"));
        assert_eq!(text(&o).lines().count(), N);
        assert_eq!(parse(&text(&o)), o);
        assert_eq!(parse(&text(&DEFAULT)), DEFAULT);
    }

    #[test]
    fn a_missing_or_broken_file_means_the_designs_order() {
        assert_eq!(parse(""), DEFAULT);
        assert_eq!(parse("\n\n  \nnonsense\n42\n"), DEFAULT);
        assert_eq!(load(), DEFAULT); // a test never reads the user's file
    }

    #[test]
    fn unknown_and_repeated_names_are_skipped_and_the_tiles_not_named_follow() {
        // an older version's file that knew only three tiles, with a name from a future one and a repeat
        let o = parse("night\r\n  Dark \nteleport\nnight\nwifi\n");
        assert_eq!(o, [7, 5, 0, 1, 2, 3, 4, 6, 8]);
        // every tile is there exactly once, whatever the file said
        let mut sorted = o;
        sorted.sort_unstable();
        assert_eq!(sorted, DEFAULT);
    }

    #[test]
    fn a_moved_tile_takes_the_slot_and_the_ones_between_move_up() {
        assert_eq!(moved(&DEFAULT, &ALL, 0, 2), [1, 2, 0, 3, 4, 5, 6, 7, 8]);
        assert_eq!(moved(&DEFAULT, &ALL, 7, 1), [0, 7, 1, 2, 3, 4, 5, 6, 8]);
        assert_eq!(moved(&DEFAULT, &ALL, 4, 4), DEFAULT);
        assert_eq!(moved(&DEFAULT, &ALL, 0, 99), [1, 2, 3, 4, 5, 6, 7, 8, 0]); // past the end is the end
    }

    #[test]
    fn a_hidden_tile_keeps_its_place_while_the_others_are_moved_around_it() {
        // no hotspot on this machine: eight tiles are shown, and the slots count only them
        let mut present = ALL;
        present[6] = false;
        assert_eq!(visible(&DEFAULT, &present), [0, 1, 2, 3, 4, 5, 7, 8]);
        assert_eq!(slot_of(&DEFAULT, &present, 7), Some(6));
        assert_eq!(slot_of(&DEFAULT, &present, 6), None);
        // Project goes first; the hotspot is still the seventh of the list, where it will stand when it is back
        let o = moved(&DEFAULT, &present, 8, 0);
        assert_eq!(o, [8, 0, 1, 2, 3, 4, 6, 5, 7]);
        assert_eq!(o[6], 6);
        assert_eq!(visible(&o, &present), [8, 0, 1, 2, 3, 4, 5, 7]);
        // a hidden tile cannot be moved: there is nothing to drag
        assert_eq!(moved(&o, &present, 6, 0), o);
    }

    #[test]
    fn the_drop_slot_is_the_cell_under_the_middle_of_the_dragged_tile() {
        // the panel's grid: tiles 113.33 wide and 86 high, 8 apart, from (12, 12)
        let slot = |x: f32, y: f32| drop_slot((x, y), (12.0, 12.0), (121.333, 94.0), 3, 9);
        assert_eq!(slot(68.0, 55.0), 0);
        assert_eq!(slot(190.0, 55.0), 1);
        assert_eq!(slot(310.0, 55.0), 2);
        assert_eq!(slot(68.0, 150.0), 3);
        assert_eq!(slot(310.0, 250.0), 8);
        // the boundary is half way between two tiles' middles
        assert_eq!(slot(12.0 + 121.0, 55.0), 0);
        assert_eq!(slot(12.0 + 122.0, 55.0), 1);
        // outside the grid: the nearest slot
        assert_eq!(slot(-50.0, -50.0), 0);
        assert_eq!(slot(900.0, 55.0), 2);
        assert_eq!(slot(900.0, 900.0), 8);
        // eight tiles: the empty cell at the end means the last tile's slot
        assert_eq!(drop_slot((310.0, 250.0), (12.0, 12.0), (121.333, 94.0), 3, 8), 7);
        assert_eq!(drop_slot((0.0, 0.0), (12.0, 12.0), (121.333, 94.0), 3, 0), 0);
    }

    #[test]
    fn a_press_that_stays_on_the_spot_is_a_click_and_one_that_leaves_it_a_drag() {
        assert!(!is_drag((100.0, 100.0), (100.0, 100.0)));
        assert!(!is_drag((100.0, 100.0), (104.0, 97.0)));
        assert!(!is_drag((100.0, 100.0), (105.0, 100.0)));
        assert!(is_drag((100.0, 100.0), (106.0, 100.0)));
        assert!(is_drag((100.0, 100.0), (100.0, 92.0)));
    }
}
