//! Painting the output: the cells of the visible lines (backgrounds, runs of text, decorations), the selection, the marks the shell's
//! integration made (the bar along a failed or running command, the pill after it), the cursor and the scroll bar.
use winrust_ui::anim::EASE;
use winrust_ui::frame::{Cursor, Frame};
use winrust_ui::gfx::{Align, Canvas, Font, Rect, Rgba};
use winrust_ui::widgets::look::{T4, accent};

use super::draw::{ID_BAR, ID_VIEW};
use super::look;
use super::model::Terminal;
use crate::vt::blocks::Block;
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
fn plain(c: char) -> bool {
    matches!(c, '\u{20}'..='\u{58f}' | '\u{2000}'..='\u{206f}' | '\u{2190}'..='\u{21ff}' | '\u{2500}'..='\u{259f}')
}

/// What decides that two cells are written in one run.
type RunKey = (Rgba, bool, bool, bool, bool);

struct Run {
    col: usize,
    text: String,
    key: RunKey,
}

/// The state of a block as its bar and pill show it.
fn block_tone(b: &Block) -> Option<Rgba> {
    if b.running() {
        return Some(accent());
    }
    match b.exit {
        Some(c) if c != 0 && c != 130 => Some(look::RED_BAR),
        _ => None,
    }
}

impl Terminal {
    /// The grid of the current tab into `view` (whose size is a whole number of cells).
    pub fn paint_grid(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, view: Rect) {
        let cell = self.geo.cell;
        let Some(tab) = self.tabs.get(self.active) else { return };
        let (cols, rows) = (usize::from(self.geo.cols), usize::from(self.geo.rows));
        // a copy of what is in view, taken under the lock for as short as it takes
        struct Shot {
            lines: Vec<Vec<Cell>>,
            top: u64,
            /// The line the cursor is on (the live screen's, whether it is in view or not).
            last: u64,
            cursor: Option<(usize, usize)>,
            shape: u8,
            mouse: bool,
            span: Option<(super::select::Pos, super::select::Pos)>,
        }
        let shot = {
            let t = tab.term.lock().unwrap_or_else(|e| e.into_inner());
            let top = t.end_line().saturating_sub(t.grid().rows() as u64).saturating_sub(tab.scroll as u64);
            let lines = (0..rows as u64).map(|r| t.line(top + r).map(|l| l[..l.len().min(cols)].to_vec()).unwrap_or_default()).collect();
            let (cr, cc) = t.grid().cursor();
            let cursor = (tab.scroll == 0 && tab.exit.is_none() && t.cursor_visible() && cr < rows && cc < cols).then_some((cr, cc));
            let last = t.end_line().saturating_sub(t.grid().rows() as u64) + cr as u64;
            Shot { lines, top, last, cursor, shape: t.cursor_shape(), mouse: t.mouse() != Mouse::Off, span: tab.sel.filter(|s| !s.is_empty()).map(|s| s.span(&t)) }
        };
        let item = Rect::new(0.0, view.y - 8.0, f.size.0, view.h + 8.0);
        f.item(ID_VIEW, item);
        f.cursor(if shot.mouse { Cursor::Arrow } else { Cursor::IBeam });
        let sel_fill = accent().alpha(look::SELECTION_ALPHA);

        c.clipped(Rect::new(0.0, view.y, f.size.0, view.h), |c| {
            for (r, cells) in shot.lines.iter().enumerate() {
                let y = view.y + r as f32 * cell.1;
                let abs = shot.top + r as u64;
                // backgrounds, merged into runs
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
                    c.fill(Rect::new(view.x + col as f32 * cell.0, y, (end - col) as f32 * cell.0, cell.1), 0.0, bg);
                    col = end;
                }
                // the selection
                if let Some(span) = shot.span
                    && abs >= span.0.line
                    && abs <= span.1.line
                {
                    let from = if abs == span.0.line { span.0.col } else { 0 };
                    let to = if abs == span.1.line { span.1.col.min(cols - 1) } else { cols - 1 };
                    if from <= to && from < cols {
                        c.fill(Rect::new(view.x + from as f32 * cell.0, y, (to - from + 1) as f32 * cell.0, cell.1), 0.0, sel_fill);
                    }
                }
                self.paint_row(c, cells, view.x, y, cell);
            }
        });

        self.paint_blocks(c, f, view, shot.top, shot.last);
        if let Some((cr, cc)) = shot.cursor {
            let blank = Cell { ch: ' ', width: 1, pen: Default::default() };
            let under = shot.lines.get(cr).and_then(|l| l.get(cc)).copied().unwrap_or(blank);
            let r = Rect::new(view.x + cc as f32 * cell.0, view.y + cr as f32 * cell.1, cell.0 * f32::from(under.width.max(1)), cell.1);
            self.paint_cursor(c, f, r, shot.shape, &under);
        }
        self.paint_bar(c, f, view);
    }

    /// The runs of one row of cells at `y`, and what is drawn under and through them.
    fn paint_row(&self, c: &mut Canvas<'_>, cells: &[Cell], x0: f32, y: f32, cell: (f32, f32)) {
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

    /// The bar along a command that runs or failed, and after a failed one its pill and its time, as the design's blocks have them.
    fn paint_blocks(&self, c: &mut Canvas<'_>, f: &mut Frame<'_>, view: Rect, top: u64, last: u64) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        let (cell, rows) = (self.geo.cell, usize::from(self.geo.rows));
        let bottom = top + rows as u64;
        for b in tab.blocks.list() {
            // the command of a shell that has ended is not running any more, whatever the last mark said
            let running = b.running() && tab.exit.is_none();
            let Some(tone) = block_tone(b).filter(|_| running || !b.running()) else { continue };
            // a block that runs reaches down to the cursor, not to the bottom of the screen
            let end = if running { (last + 1).min(bottom) } else { b.end.unwrap_or(u64::MAX).min(bottom) };
            let (from, to) = (b.prompt.max(top), end);
            if from >= to {
                continue;
            }
            let y0 = view.y + (from - top) as f32 * cell.1 + if b.prompt >= top { 3.0 } else { 0.0 };
            let y1 = view.y + (to - top) as f32 * cell.1 - if b.end.is_some_and(|e| e <= bottom) { 3.0 } else { 0.0 };
            c.fill(Rect::new(view.x - 10.0, y0, 2.0, (y1 - y0).max(2.0)), 1.0, tone);
            if running {
                f.due(f.now + 120);
            }
            // the pill sits at the right end of the line the command was typed on, when the text there leaves room for it
            let Some((line, _)) = b.input else { continue };
            if running || line < top || line >= bottom || b.exit.is_none_or(|e| e == 0) {
                continue;
            }
            let code = b.exit.unwrap_or(0);
            let label = if code == 130 { "Stopped".to_owned() } else { format!("Exit {code}") };
            let timing = match b.duration_ms() {
                Some(ms) if ms >= 1000 => format!("{:.1} s", ms as f64 / 1000.0),
                _ => String::new(),
            };
            let y = view.y + (line - top) as f32 * cell.1;
            let font = Font::new(12.0, 500);
            let pw = c.measure(&label, font).ceil() + 14.0 + 16.0;
            let tw = if timing.is_empty() { 0.0 } else { c.measure(&timing, Font::new(12.0, 400).tabular()).ceil() + 8.0 };
            let used = {
                let t = tab.term.lock().unwrap_or_else(|e| e.into_inner());
                t.line(line).map_or(0, |l| l.iter().rposition(|x| x.ch != ' ' && x.ch != '\0' && x.width != 0).map_or(0, |i| i + 1))
            };
            let right = view.x + view.w - 6.0;
            let x = right - pw - tw;
            if view.x + used as f32 * cell.0 + 12.0 > x {
                continue;
            }
            let plate = Rect::new(x - 4.0, y + 1.0, right - x + 8.0, cell.1 - 2.0);
            c.fill(plate, 4.0, look::PANE);
            let tone_bg = if code == 130 { Rgba::white(0.08) } else { Rgba::css(229, 72, 77, 0.14) };
            let pill = Rect::new(x, y + (cell.1 - 20.0) / 2.0, pw, 20.0);
            c.fill(pill, 6.0, tone_bg);
            let ink = if code == 130 { winrust_ui::widgets::look::T2 } else { look::RED };
            c.icon(if code == 130 { "M7 5v14M17 5v14" } else { "M7 7l10 10M17 7L7 17" }, (pill.x + 12.0, pill.cy()), 11.0, 2.6, ink, 0.0);
            c.text(&label, Rect::new(pill.x + 22.0, pill.y, pw - 22.0, pill.h), font, ink, Align::Start);
            if tw > 0.0 {
                c.text(&timing, Rect::new(pill.x + pw + 8.0, pill.y, tw, pill.h), Font::new(12.0, 400).tabular(), T4, Align::Start);
            }
        }
    }

    /// The cursor in its shape, steady or blinking (it blinks for a while after the last key or output, then stays on: a window left
    /// alone draws no frames at all), hollow while the window is not the active one.
    fn paint_cursor(&self, c: &mut Canvas<'_>, f: &mut Frame<'_>, r: Rect, shape: u8, under: &Cell) {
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
        let on = if blinks && idle < FOR {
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
                    c.mono_text(&s, r.x, r.y, self.geo.cell, self.px, under.pen.flags.contains(Flags::BOLD), false, winrust_ui::widgets::look::ON_ACCENT);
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
        let hot = f.item(ID_BAR, strip);
        let wide = hot.hover.max(f.tween(ID_BAR, 4, f32::from(held), 160, EASE));
        let th = (strip.h * rows / total).clamp(20.0_f32.min(strip.h), strip.h);
        let ty = (strip.h - th) * (1.0 - tab.scroll as f32 / max);
        self.geo.bar = strip;
        self.geo.thumb = (ty, th);
        let w = 6.0 + 4.0 * wide;
        c.fill(Rect::new(strip.x + strip.w - 2.0 - w, strip.y + ty, w, th), w / 2.0, Rgba::white(0.14 + 0.14 * wide));
    }
}
