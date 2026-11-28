//! The mouse selection: a span of the output between two cells, kept in absolute lines (so it stays on its text while the output
//! scrolls), grown by cells, by words (a double click) or by lines (a triple click).
use crate::vt::grid::Cell;
use crate::vt::term::Term;

/// A cell of the output: an absolute line (`Term::line`) and a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub line: u64,
    pub col: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Cells,
    Words,
    Lines,
}

/// Characters that end a word: the delimiters of Windows Terminal's default word selection, with `-`, `.`, `/`, `\` and `:` out of the
/// list (a path, a URL and a file name are one word to double click on).
const DELIMITERS: &str = " \t\"'()<>,;|&=[]{}`!@#$%^*+?~\u{2502}";

fn is_word(c: char) -> bool {
    c != '\0' && !DELIMITERS.contains(c)
}

/// The first and the last column of the word under `col` in `cells`: a run of word characters, or of the same kind of non-word ones
/// (a double click on spaces takes the spaces). A wide character's second cell belongs to the first.
#[must_use]
pub fn word_at(cells: &[Cell], col: usize) -> (usize, usize) {
    if cells.is_empty() {
        return (0, 0);
    }
    let mut col = col.min(cells.len() - 1);
    while col > 0 && cells[col].width == 0 {
        col -= 1;
    }
    let kind = |i: usize| -> u8 {
        let c = cells[i].ch;
        if c == ' ' || c == '\0' {
            0
        } else if is_word(c) {
            1
        } else {
            2
        }
    };
    let k = kind(col);
    let (mut a, mut b) = (col, col);
    while a > 0 && (kind(a - 1) == k || cells[a - 1].width == 0) {
        a -= 1;
    }
    while b + 1 < cells.len() && (kind(b + 1) == k || cells[b + 1].width == 0) {
        b += 1;
    }
    (a, b)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    /// Where the button went down.
    pub anchor: Pos,
    /// Where the pointer is now.
    pub head: Pos,
    pub mode: Mode,
    /// The word or the line the button went down on, which the selection always keeps whole while it grows by words or lines.
    pub seed: (Pos, Pos),
}

impl Selection {
    #[must_use]
    pub fn start(at: Pos) -> Self {
        Self { anchor: at, head: at, mode: Mode::Cells, seed: (at, at) }
    }

    /// A double click: the word under `at`.
    #[must_use]
    pub fn word(term: &Term, at: Pos) -> Self {
        let seed = match term.line(at.line) {
            Some(cells) => {
                let (a, b) = word_at(cells, at.col);
                (Pos { line: at.line, col: a }, Pos { line: at.line, col: b })
            }
            None => (at, at),
        };
        Self { anchor: at, head: at, mode: Mode::Words, seed }
    }

    /// A triple click: the whole line under `at`.
    #[must_use]
    pub fn line(at: Pos) -> Self {
        Self { anchor: at, head: at, mode: Mode::Lines, seed: (Pos { line: at.line, col: 0 }, Pos { line: at.line, col: usize::MAX }) }
    }

    /// The pointer moved to `to` with the button held.
    pub fn drag(&mut self, to: Pos) {
        self.head = to;
    }

    /// The selected span, first cell and last cell inclusive.
    #[must_use]
    pub fn span(&self, term: &Term) -> (Pos, Pos) {
        let (lo, hi) = if self.head < self.anchor { (self.head, self.anchor) } else { (self.anchor, self.head) };
        match self.mode {
            Mode::Cells => (lo, hi),
            Mode::Lines => (Pos { line: lo.line, col: 0 }, Pos { line: hi.line, col: usize::MAX }),
            Mode::Words => {
                // the word under each end, and the one the click began on whole
                let grow = |at: Pos| match term.line(at.line) {
                    Some(cells) => {
                        let (a, b) = word_at(cells, at.col);
                        (Pos { line: at.line, col: a }, Pos { line: at.line, col: b })
                    }
                    None => (at, at),
                };
                let (first, last) = (grow(lo).0.min(self.seed.0), grow(hi).1.max(self.seed.1));
                (first, last)
            }
        }
    }

    /// The selected text: a line's trailing spaces go, the lines are joined by line feeds, a wide character's second cell is not text.
    #[must_use]
    pub fn text(&self, term: &Term) -> String {
        let (a, b) = self.span(term);
        let mut out = String::new();
        for line in a.line..=b.line {
            let Some(cells) = term.line(line) else { continue };
            let from = if line == a.line { a.col.min(cells.len()) } else { 0 };
            let to = if line == b.line { (b.col.saturating_add(1)).min(cells.len()) } else { cells.len() };
            let row: String = cells[from.min(to)..to].iter().filter(|c| c.width != 0).map(|c| c.ch).collect();
            if line > a.line {
                out.push('\n');
            }
            out.push_str(row.trim_end_matches([' ', '\0']));
        }
        out
    }

    /// Nothing is selected: a click that did not move.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.mode == Mode::Cells && self.anchor == self.head
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term(text: &str) -> Term {
        let mut t = Term::new(40, 5);
        t.feed(text.as_bytes());
        t
    }

    fn at(line: u64, col: usize) -> Pos {
        Pos { line, col }
    }

    #[test]
    fn a_drag_selects_cells_between_the_two_ends_either_way() {
        let t = term("hello world\r\nsecond line");
        let mut s = Selection::start(at(0, 6));
        s.drag(at(0, 10));
        assert_eq!(s.text(&t), "world");
        let mut s = Selection::start(at(0, 10));
        s.drag(at(0, 6));
        assert_eq!(s.text(&t), "world");
    }

    #[test]
    fn a_selection_over_lines_joins_them_and_trims_each() {
        let t = term("hello world\r\nsecond line");
        let mut s = Selection::start(at(0, 6));
        s.drag(at(1, 5));
        assert_eq!(s.text(&t), "world\nsecond");
    }

    #[test]
    fn a_double_click_takes_the_word_and_a_path_is_one_word() {
        let t = term("cd C:\\Users\\me\\src now");
        let s = Selection::word(&t, at(0, 8));
        assert_eq!(s.text(&t), "C:\\Users\\me\\src");
        let s = Selection::word(&t, at(0, 1));
        assert_eq!(s.text(&t), "cd");
    }

    #[test]
    fn dragging_after_a_double_click_grows_by_words() {
        let t = term("one two three four");
        let mut s = Selection::word(&t, at(0, 5));
        s.drag(at(0, 9));
        assert_eq!(s.text(&t), "two three");
        s.drag(at(0, 1));
        assert_eq!(s.text(&t), "one two");
    }

    #[test]
    fn a_triple_click_takes_the_line_and_a_drag_takes_lines() {
        let t = term("first\r\nsecond\r\nthird");
        let mut s = Selection::line(at(1, 2));
        assert_eq!(s.text(&t), "second");
        s.drag(at(2, 0));
        assert_eq!(s.text(&t), "second\nthird");
        s.drag(at(0, 3));
        assert_eq!(s.text(&t), "first\nsecond");
    }

    #[test]
    fn a_wide_character_is_selected_whole_and_copied_once() {
        let t = term("a\u{4e2d}b");
        let mut s = Selection::start(at(0, 0));
        s.drag(at(0, 3));
        assert_eq!(s.text(&t), "a\u{4e2d}b");
        let w = Selection::word(&t, at(0, 2));
        assert_eq!(w.text(&t), "a\u{4e2d}b");
    }

    #[test]
    fn a_click_that_did_not_move_selects_nothing() {
        let mut s = Selection::start(at(0, 0));
        assert!(s.is_empty());
        s.drag(at(0, 1));
        assert!(!s.is_empty());
    }
}
