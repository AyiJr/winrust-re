//! Painting the output: the cells of the visible lines (backgrounds, runs of text, decorations), the selection, the marks the shell's
//! integration made (the bar along a failed or running command, the pill after it), the cursor and the scroll bar.
use winrust_ui::anim::EASE;
use winrust_ui::frame::{Cursor, Frame};
use winrust_ui::gfx::{Canvas, Rect, Rgba};
use winrust_ui::widgets::look::accent;

use super::draw::{ID_BAR, ID_VIEW};
use super::look;
use super::model::Terminal;
use crate::vt::grid::{Cell, Flags};
use crate::vt::term::Mouse;

/// A cell as it is painted: its colours resolved (inverse applied) and the decorations it carries.
struct Look {
    fg: Rgba,
    bg: Option<Rgba>,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
}

fn look_of(cell: &Cell) -> Look {
    let f = cell.pen.flags;
    let bold = f.contains(Flags::BOLD);
    let (mut fg, mut bg) = (look::fg(cell.pen.fg, bold), look::bg(cell.pen.bg));
    if f.contains(Flags::INVERSE) {
        let was_bg = bg.unwrap_or(look::PANE);
        bg = Some(fg);
        fg = was_bg;
    }
    if f.contains(Flags::DIM) {
        fg = fg.fade(0.6);
    }
    if f.contains(Flags::HIDDEN) {
        fg = fg.alpha(0.0);
    }
    Look { fg, bg, bold, italic: f.contains(Flags::ITALIC), underline: f.contains(Flags::UNDERLINE) || cell.pen.link != 0, strike: f.contains(Flags::STRIKE) }
}

/// Whether a face with a cell of one width has this character at that width: what is outside it (emoji, wide scripts, private use) is
/// drawn alone in its cell, so a glyph from another font cannot push the rest of a run off the grid.
pub(super) fn plain(c: char) -> bool {
    matches!(c, '\u{20}'..='\u{58f}' | '\u{2000}'..='\u{206f}' | '\u{2190}'..='\u{21ff}' | '\u{2500}'..='\u{259f}')
}

/// The backgrounds of a row of cells at `y` (the cells that have one), merged into runs.
pub(super) fn paint_backgrounds(c: &mut Canvas<'_>, cells: &[Cell], x0: f32, y: f32, cell: (f32, f32)) {
    let mut col = 0;
    while col < cells.len() {
        let Some(bg) = look_of(&cells[col]).bg else {
            col += 1;
            continue;
        };
        let mut end = col + 1;
        while end < cells.len() && look_of(&cells[end]).bg == Some(bg) {
            end += 1;
        }
        c.fill(Rect::new(x0 + col as f32 * cell.0, y, (end - col) as f32 * cell.0, cell.1), 0.0, bg);
        col = end;
    }
}

/// The part of line `abs` that the selection `span` covers, `cols` wide, at `at`.
pub(super) fn paint_selection(c: &mut Canvas<'_>, span: Option<(super::select::Pos, super::select::Pos)>, abs: u64, cols: usize, at: (f32, f32), cell: (f32, f32), fill: Rgba) {
    let Some(span) = span.filter(|s| abs >= s.0.line && abs <= s.1.line) else { return };
    let from = if abs == span.0.line { span.0.col } else { 0 };
    let to = if abs == span.1.line { span.1.col.min(cols - 1) } else { cols - 1 };
    if from <= to && from < cols {
        c.fill(Rect::new(at.0 + from as f32 * cell.0, at.1, (to - from + 1) as f32 * cell.0, cell.1), 0.0, fill);
    }
}

/// What decides that two cells are written in one run.
type RunKey = (Rgba, bool, bool, bool, bool);

struct Run {
    col: usize,
    text: String,
    key: RunKey,
}

impl Terminal {
    /// The grid of the focused pane into `view` (whose size is a whole number of cells), in the pane `pane`.
    pub fn paint_grid(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, view: Rect, pane: Rect) {
        let cell = self.geo.cell;
        let Some(tab) = self.tabs.get(self.active) else { return };
        let (cols, rows) = (usize::from(self.geo.cols), usize::from(self.geo.rows));
        // a copy of what is in view, taken under the lock for as short as it takes
        struct Shot {
            lines: Vec<Vec<Cell>>,
            top: u64,
            /// The line the cursor is on (the live screen's, whether it is in view or not).
            cursor: Option<(usize, usize)>,
            shape: u8,
            mouse: bool,
            span: Option<(super::select::Pos, super::select::Pos)>,
        }
        let shot = {
            let t = tab.term.lock().unwrap_or_else(|e| e.into_inner());
            let top = tab.view_top(&t);
            let lines = (0..rows as u64).map(|r| t.line(top + r).map(|l| l[..l.len().min(cols)].to_vec()).unwrap_or_default()).collect();
            let (cr, cc) = t.grid().cursor();
            let last = t.end_line().saturating_sub(t.grid().rows() as u64) + cr as u64;
            // the cursor's row in the view (the view may begin below the top of the screen: see `Pane::view_top`)
            let cr_view = last.checked_sub(top).map_or(usize::MAX, |d| d as usize);
            let cursor = (tab.scroll == 0 && tab.exit.is_none() && t.cursor_visible() && cr_view < rows && cc < cols).then_some((cr_view, cc));
            Shot { lines, top, cursor, shape: t.cursor_shape(), mouse: t.mouse() != Mouse::Off, span: tab.sel.filter(|s| !s.is_empty()).map(|s| s.span(&t)) }
        };
        let item = Rect::new(pane.x, view.y - 8.0, pane.w, view.h + 8.0);
        f.item(ID_VIEW + self.ids, item);
        f.cursor(if shot.mouse { Cursor::Arrow } else { Cursor::IBeam });
        let sel_fill = accent().alpha(look::SELECTION_ALPHA);

        c.clipped(Rect::new(pane.x, view.y, pane.w, view.h), |c| {
            for (r, cells) in shot.lines.iter().enumerate() {
                let y = view.y + r as f32 * cell.1;
                let abs = shot.top + r as u64;
                paint_backgrounds(c, cells, view.x, y, cell);
                paint_selection(c, shot.span, abs, cols, (view.x, y), cell, sel_fill);
                self.paint_found(c, 0, abs, cells, view.x, y, cell, false);
                self.paint_row(c, cells, view.x, y, cell);
                self.paint_found(c, 0, abs, cells, view.x, y, cell, true);
            }
        });

        if let Some((cr, cc)) = shot.cursor {
            let blank = Cell { ch: ' ', width: 1, pen: Default::default() };
            let under = shot.lines.get(cr).and_then(|l| l.get(cc)).copied().unwrap_or(blank);
            let r = Rect::new(view.x + cc as f32 * cell.0, view.y + cr as f32 * cell.1, cell.0 * f32::from(under.width.max(1)), cell.1);
            self.paint_cursor(c, f, r, shot.shape, &under, cell);
        }
        self.paint_bar(c, f, view);
    }

    /// The runs of one row of cells at `y`, and what is drawn under and through them.
    pub(super) fn paint_row(&self, c: &mut Canvas<'_>, cells: &[Cell], x0: f32, y: f32, cell: (f32, f32)) {
        let px = self.px;
        let mut run: Option<Run> = None;
        let flush = |c: &mut Canvas<'_>, run: &mut Option<Run>| {
            let Some(r) = run.take() else { return };
            let text = r.text.trim_end_matches(' ');
            if text.is_empty() {
                return;
            }
            let x = x0 + r.col as f32 * cell.0;
            let (fg, bold, italic, underline, strike) = r.key;
            c.mono_text(text, x, y, cell, px, bold, italic, fg);
            let w = text.chars().count() as f32 * cell.0;
            if underline {
                c.fill(Rect::new(x, y + cell.1 - 3.0, w, 1.0), 0.0, fg);
            }
            if strike {
                c.fill(Rect::new(x, y + cell.1 * 0.5, w, 1.0), 0.0, fg);
            }
        };
        for (col, cl) in cells.iter().enumerate() {
            if cl.width == 0 {
                continue;
            }
            let l = look_of(cl);
            let key: RunKey = (l.fg, l.bold, l.italic, l.underline, l.strike);
            if cl.ch == ' ' || cl.ch == '\0' {
                // a space takes the run it is in; what is underlined or struck through is drawn as a run of its own
                match run.as_mut() {
                    Some(r) if r.key == key || !(l.underline || l.strike) => r.text.push(' '),
                    _ => flush(c, &mut run),
                }
                continue;
            }
            // the lines and blocks are drawn as shapes that meet from cell to cell
            if cl.width == 1
                && let Some(ps) = super::boxes::parts(cl.ch, cell.0, cell.1, 1.0 / c.scale())
            {
                flush(c, &mut run);
                let x = x0 + col as f32 * cell.0;
                for p in ps {
                    c.fill(Rect::new(x + p.x, y + p.y, p.w, p.h), 0.0, l.fg.fade(p.alpha));
                }
                continue;
            }
            if cl.width > 1 || !plain(cl.ch) {
                flush(c, &mut run);
                let mut s = String::new();
                s.push(cl.ch);
                run = Some(Run { col, text: s, key });
                flush(c, &mut run);
                continue;
            }
            match run.as_mut() {
                Some(r) if r.key == key => r.text.push(cl.ch),
                _ => {
                    flush(c, &mut run);
                    run = Some(Run { col, text: cl.ch.to_string(), key });
                }
            }
        }
        flush(c, &mut run);
    }

    /// The cursor in its shape, steady or blinking (it blinks for a while after the last key or output, then stays on: a window left
    /// alone draws no frames at all), hollow while the window is not the active one. `cell` is the grid's the cursor is on (the live
    /// grid's or a block's).
    #[allow(clippy::too_many_arguments)] // where, which shape, over what, on which grid
    pub(super) fn paint_cursor(&self, c: &mut Canvas<'_>, f: &mut Frame<'_>, r: Rect, shape: u8, under: &Cell, cell: (f32, f32)) {
        f.mo.hits.caret = Some(r);
        let acc = accent();
        if !f.active() {
            c.ring(r, 0.0, 1.0, acc);
            return;
        }
        // DECSCUSR: 0 and 1 a blinking block, 2 a steady one; 3 and 4 an underline; 5 and 6 a bar
        let blinks = shape <= 1 || shape == 3 || shape == 5;
        let idle = f.now.saturating_sub(self.active_at);
        const HALF: u64 = 530;
        const FOR: u64 = 10_000;
        let on = if blinks && self.settings.blink && idle < FOR {
            let next = f.now + HALF - idle % HALF;
            f.due(next);
            (idle / HALF).is_multiple_of(2)
        } else {
            true
        };
        if !on {
            return;
        }
        match shape {
            3 | 4 => c.fill(Rect::new(r.x, r.y + r.h - 2.0, r.w, 2.0), 0.0, acc),
            5 | 6 => c.fill(Rect::new(r.x, r.y, 2.0, r.h), 0.0, acc),
            _ => {
                c.fill(r, 0.0, acc);
                if under.ch != ' ' && under.ch != '\0' {
                    let mut s = String::new();
                    s.push(under.ch);
                    c.mono_text(&s, r.x, r.y, cell, self.px, under.pen.flags.contains(Flags::BOLD), false, winrust_ui::widgets::look::ON_ACCENT);
                }
            }
        }
    }

    /// The scroll bar of the scrollback, on the right of the grid: the design's thin bar, wider and brighter under the pointer.
    fn paint_bar(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, view: Rect) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        let (max, total, rows, held) = {
            let t = tab.term.lock().unwrap_or_else(|e| e.into_inner());
            let alt = t.grid().is_alt();
            let rows = t.grid().rows() as f32;
            let total = (t.end_line() - t.first_line()) as f32;
            (if alt { 0.0 } else { (total - rows).max(0.0) }, total, rows, tab.bar_held)
        };
        self.geo.bar = Rect::default();
        if max <= 0.0 {
            return;
        }
        let strip = Rect::new(view.x + view.w + 4.0, view.y, 14.0, view.h);
        let hot = f.item(ID_BAR + self.ids, strip);
        let wide = hot.hover.max(f.tween(ID_BAR + self.ids, 4, f32::from(held), 160, EASE));
        let th = (strip.h * rows / total).clamp(20.0_f32.min(strip.h), strip.h);
        let ty = (strip.h - th) * (1.0 - tab.scroll as f32 / max);
        self.geo.bar = strip;
        self.geo.thumb = (ty, th);
        let w = 6.0 + 4.0 * wide;
        c.fill(Rect::new(strip.x + strip.w - 2.0 - w, strip.y + ty, w, th), w / 2.0, Rgba::white(0.14 + 0.14 * wide));
    }
}
