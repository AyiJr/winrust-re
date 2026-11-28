//! Where the blocks go in the scrolled view: the heights of the pieces of a block as the design's CSS gives them (Terminal.v2.html:
//! `.blk` padding 8 14 10, the command row at least 24 tall, the output 4 below it, the button 6, the suggestion 10) and the places
//! of the blocks one under another. It has no drawing, so it is tested; `paint_flow` draws what it places.
use super::flow::Row;

/// The scrolled view's own padding: above the first block, below the last, and at the sides.
pub const PAD_TOP: f32 = 12.0;
pub const PAD_BOTTOM: f32 = 8.0;
pub const PAD_SIDE: f32 = 8.0;
/// Between two items of the view.
pub const GAP: f32 = 2.0;
/// Inside a block: the padding at its sides, above and below, and the column the prompt mark takes with the gap after it.
pub const BLOCK_X: f32 = 14.0;
pub const BLOCK_TOP: f32 = 8.0;
pub const BLOCK_BOTTOM: f32 = 10.0;
pub const MARK_COL: f32 = 24.0;
/// The command row's least height (the buttons are 24 tall).
pub const CMD_MIN: f32 = 24.0;
/// The output's margin above, and its indent (where the command's own text starts too).
pub const OUT_TOP: f32 = 4.0;
/// The folder line over a block: its height and its margin above (the first one has less) and below.
pub const HEAD_H: f32 = 20.0;
pub const HEAD_TOP: f32 = 14.0;
pub const HEAD_TOP_FIRST: f32 = 2.0;
pub const HEAD_BOTTOM: f32 = 2.0;
/// "Show more lines": the margin above it and its height.
pub const MORE_TOP: f32 = 6.0;
pub const MORE_H: f32 = 24.0;
/// "Did you mean": the margin above and the height of the chip.
pub const SUG_TOP: f32 = 10.0;
pub const SUG_H: f32 = 26.0;

/// What the layout needs to know of the text.
#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    /// A line of text, DIPs.
    pub lh: f32,
    /// How many characters of a command fit in a line.
    pub cmd_cols: usize,
}

/// A block, placed. `y` is where the view (starting at its own top) draws things.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// The row of the list it is.
    pub row: usize,
    /// The folder line's top, when the block has one.
    pub head: Option<f32>,
    pub top: f32,
    pub h: f32,
    /// The command cut into lines, and the height they take.
    pub cmd: Vec<String>,
    pub cmd_h: f32,
    /// How many lines of output are drawn.
    pub shown: usize,
    /// There is a button after the output: "Show N more lines" (`hidden > 0`) or "Show less".
    pub button: bool,
    pub hidden: usize,
    pub sug: bool,
    /// A hairline is drawn over the block: the block above is a block too.
    pub sep: bool,
}

impl Item {
    /// Where the output's first line is.
    #[must_use]
    pub fn out_top(&self) -> f32 {
        self.top + BLOCK_TOP + self.cmd_h + OUT_TOP
    }

    /// Where the button after the output is.
    #[must_use]
    pub fn button_top(&self, lh: f32) -> f32 {
        self.out_top() + self.shown as f32 * lh - if self.shown == 0 { OUT_TOP } else { 0.0 } + MORE_TOP
    }

    /// Where the suggestion's chip is.
    #[must_use]
    pub fn sug_top(&self, lh: f32) -> f32 {
        let after = if self.button { self.button_top(lh) + MORE_H } else { self.out_top() + self.shown as f32 * lh - if self.shown == 0 { OUT_TOP } else { 0.0 } };
        after + SUG_TOP
    }
}

/// A command cut into lines of `cols` characters (it wraps anywhere, as the design's `word-break: break-all` does), at its own line breaks too.
#[must_use]
pub fn wrap_command(cmd: &str, cols: usize) -> Vec<String> {
    let cols = cols.max(1);
    let mut out = Vec::new();
    for line in cmd.split('\n') {
        let chars: Vec<char> = line.chars().collect();
        if chars.is_empty() {
            out.push(String::new());
        }
        for part in chars.chunks(cols) {
            out.push(part.iter().collect());
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// Places the blocks one under another. The second value is the height of everything.
#[must_use]
pub fn layout(rows: &[Row], m: &Metrics) -> (Vec<Item>, f32) {
    let mut y = PAD_TOP;
    let mut items = Vec::with_capacity(rows.len());
    for (i, r) in rows.iter().enumerate() {
        let head = r.header.is_some().then(|| {
            y += if i == 0 { HEAD_TOP_FIRST } else { HEAD_TOP };
            let at = y;
            y += HEAD_H + HEAD_BOTTOM + GAP;
            at
        });
        let cmd = wrap_command(&r.command, m.cmd_cols);
        let cmd_h = (cmd.len() as f32 * m.lh).max(CMD_MIN);
        let (shown, hidden) = r.shown();
        let button = r.collapsible();
        let sug = r.sug.is_some();
        let mut h = BLOCK_TOP + cmd_h + BLOCK_BOTTOM;
        if shown > 0 {
            h += OUT_TOP + shown as f32 * m.lh;
        }
        if button {
            h += MORE_TOP + MORE_H;
        }
        if sug {
            h += SUG_TOP + SUG_H;
        }
        items.push(Item { row: i, head, top: y, h, cmd, cmd_h, shown, button, hidden, sug, sep: i > 0 && r.header.is_none() });
        y += h + GAP;
    }
    (items, y - GAP + PAD_BOTTOM)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::flow::State;

    fn row(cmd: &str, lines: u64, header: bool) -> Row {
        Row { key: 0, command: cmd.into(), header: header.then(|| ("C:\\x".into(), None)), state: State::Ok, first: 10, end: 10 + lines, dur_ms: None, at: "17:21".into(), warns: 0, open: false, sug: None, cursor: None, own: None }
    }

    const M: Metrics = Metrics { lh: 20.0, cmd_cols: 20 };

    #[test]
    fn a_command_wraps_anywhere_and_at_its_own_breaks() {
        assert_eq!(wrap_command("abcdef", 4), ["abcd", "ef"]);
        assert_eq!(wrap_command("ab\ncd", 4), ["ab", "cd"]);
        assert_eq!(wrap_command("", 4), [""]);
        assert_eq!(wrap_command("a\n\nb", 4), ["a", "", "b"]);
        assert_eq!(wrap_command("abcd", 4), ["abcd"]);
        assert_eq!(wrap_command("abcde", 0), ["a", "b", "c", "d", "e"], "no room is one character a line, not a loop");
    }

    #[test]
    fn a_block_is_as_tall_as_its_pieces() {
        let (items, total) = layout(&[row("git status", 9, true)], &M);
        let it = &items[0];
        // the header: 2 above, 20, 2 below, the gap; the block: 8 + 24 + 4 + 9 * 20 + 10
        assert_eq!(it.head, Some(PAD_TOP + 2.0));
        assert_eq!(it.top, PAD_TOP + 2.0 + 20.0 + 2.0 + 2.0);
        assert_eq!(it.h, 8.0 + 24.0 + 4.0 + 180.0 + 10.0);
        assert_eq!(total, it.top + it.h + PAD_BOTTOM);
    }

    #[test]
    fn a_block_with_no_output_has_no_gap_for_it() {
        let (items, _) = layout(&[row("cd ..", 0, false)], &M);
        assert_eq!(items[0].h, 8.0 + 24.0 + 10.0);
    }

    #[test]
    fn long_output_is_cut_and_gets_a_button() {
        let (items, _) = layout(&[row("cargo test", 40, false)], &M);
        let it = &items[0];
        assert_eq!((it.shown, it.hidden, it.button), (14, 26, true));
        assert_eq!(it.h, 8.0 + 24.0 + 4.0 + 14.0 * 20.0 + 6.0 + 24.0 + 10.0);
        // an open one has the button ("Show less") and every line
        let mut open = row("cargo test", 40, false);
        open.open = true;
        let (items, _) = layout(&[open], &M);
        assert_eq!((items[0].shown, items[0].hidden, items[0].button), (40, 0, true));
    }

    #[test]
    fn a_suggestion_adds_a_row_under_the_output() {
        let mut r = row("carg test", 1, false);
        let plain = layout(&[r.clone()], &M).0[0].h;
        r.sug = Some("cargo test".into());
        let (items, _) = layout(&[r], &M);
        assert_eq!(items[0].h, plain + 10.0 + 26.0);
        assert_eq!(items[0].sug_top(20.0), items[0].out_top() + 20.0 + 10.0);
    }

    #[test]
    fn a_long_command_takes_more_lines() {
        let (items, _) = layout(&[row(&"x".repeat(45), 0, false)], &M);
        assert_eq!(items[0].cmd.len(), 3);
        assert_eq!(items[0].cmd_h, 60.0);
    }

    #[test]
    fn blocks_follow_each_other_with_the_gap_and_a_hairline_between_neighbours() {
        let rows = [row("a", 1, true), row("b", 1, false), row("c", 1, true)];
        let (items, total) = layout(&rows, &M);
        assert_eq!(items[1].top, items[0].top + items[0].h + GAP);
        assert!(!items[0].sep && items[1].sep && !items[2].sep, "a hairline only between blocks with no header between them");
        // the second header has the larger margin
        assert_eq!(items[2].head, Some(items[1].top + items[1].h + GAP + HEAD_TOP));
        assert_eq!(total, items[2].top + items[2].h + PAD_BOTTOM);
    }

    #[test]
    fn nothing_is_just_the_padding() {
        let (items, total) = layout(&[], &M);
        assert!(items.is_empty());
        assert_eq!(total, PAD_TOP - GAP + PAD_BOTTOM);
    }
}
