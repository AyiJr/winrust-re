//! The text on the screen: the caret, the selection, scrolling, and drawing. Only the lines in view are laid out, and a line's layout is
//! kept while its text stays the same, so a key lays out one line whatever the size of the file.
//!
//! The scroll position is a place of the text (the first line in view and how far it is scrolled off), not a distance from the top: the
//! height of a wrapped text is not known without laying out all of it. The scroll bar goes by line numbers.
//!
//! A line longer than [`SEG`] units is laid out in pieces of that size, each starting a row of its own, with wrapping off as well: one
//! paragraph of megabytes would stop the window for seconds.
use std::collections::HashMap;
use std::rc::Rc;

use winrust_ui::frame::{Cursor, Frame, Id};
use winrust_ui::gfx::{Canvas, Para, ParaStyle, Rect, Rgba};
use winrust_ui::widgets::field::BLINK_MS;
use winrust_ui::widgets::look;

use crate::buffer::{Buffer, CR, LF};
use crate::find::word_unit;

const SEG: usize = 4096;
/// Above and below the text.
pub const PAD: f32 = 8.0;
/// Word by word steps look this far: a "word" of megabytes is not walked to its end.
const FAR: usize = 4096;

/// A piece of the text that is laid out as one paragraph: a line, or a part of a very long one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seg {
    pub start: usize,
    pub end: usize,
    /// Where the next piece starts.
    next: usize,
    pub first: bool,
    last: bool,
}

impl Seg {
    /// The piece that `pos` is in.
    pub fn at(b: &Buffer, pos: usize) -> Seg {
        let pos = pos.min(b.len());
        let line = b.start_of_line(pos);
        let (end, next) = b.end_of_line(pos);
        if end - line <= SEG {
            return Seg { start: line, end, next, first: true, last: true };
        }
        // a cut does not part what is drawn as one character
        let cut = |k: usize| {
            let p = line + k * SEG;
            let glued = |p: usize| b.unit(p).is_some_and(|u| matches!(u, 0x300..=0x36F | 0x200D | 0x20D0..=0x20FF | 0xDC00..=0xDFFF | 0xFE00..=0xFE0F)) || b.unit(p - 1) == Some(0x200D);
            if k == 0 { p } else if p >= end { end } else { (p..p + 64).find(|&p| p >= end || !glued(p)).unwrap_or(p) }
        };
        let mut k = (pos - line) / SEG;
        while k > 0 && (cut(k) > pos || cut(k) >= end) {
            k -= 1;
        }
        let stop = cut(k + 1);
        let last = stop >= end;
        Seg { start: cut(k), end: if last { end } else { stop }, next: if last { next } else { stop }, first: k == 0, last }
    }
    fn next(self, b: &Buffer) -> Option<Seg> {
        (!self.last || self.next > self.end).then(|| Seg::at(b, self.next))
    }
    fn prev(self, b: &Buffer) -> Option<Seg> {
        let mut e = self.start.checked_sub(1)?;
        if self.first && e > 0 && b.unit(e) == Some(LF) && b.unit(e - 1) == Some(CR) {
            e -= 1;
        }
        Some(Seg::at(b, e))
    }
}

/// How the caret is brought into view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Follow {
    Near,
    /// A jump to another part of the text: in the upper third.
    Jump,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Left,
    Right,
    WordLeft,
    WordRight,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    Top,
    Bottom,
}

pub struct Editor {
    pub caret: usize,
    pub anchor: usize,
    /// The caret is at the end of a row that goes on in the next one, not at the start of that one.
    up: bool,
    /// Where Up and Down aim.
    goal: Option<f32>,
    /// The first piece in view, and how much of it is scrolled off.
    top: usize,
    off: f32,
    /// Scrolled to the right, without wrapping.
    left: f32,
    follow: Option<Follow>,
    /// The size of the text's area at the last frame, and where the text began.
    view: (f32, f32),
    text_x: f32,
    area: Rect,
    /// The widest line seen, for the bar at the bottom.
    widest: f32,
    /// When the caret last moved; None: just now.
    touched: Option<u64>,
    cache: HashMap<Vec<u16>, (Rc<Para>, u32)>,
    epoch: u32,
    style: ParaStyle,
    /// Where the thumb was taken hold of: the pointer's place in it.
    grip: f32,
}

/// What the window adds to the text.
pub struct Paint<'a> {
    pub id: Id,
    /// The gutter's width, or None without line numbers.
    pub gutter: Option<f32>,
    pub pad: f32,
    pub hits: &'a [u32],
    pub hit_len: usize,
    pub hit: Option<usize>,
    pub focused: bool,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            caret: 0,
            anchor: 0,
            up: false,
            goal: None,
            top: 0,
            off: 0.0,
            left: 0.0,
            follow: None,
            view: (800.0, 500.0),
            text_x: 52.0,
            area: Rect::default(),
            widest: 0.0,
            touched: None,
            cache: HashMap::new(),
            epoch: 0,
            style: ParaStyle { family: "Consolas".into(), size: 13.0, weight: 400, italic: false, line: 22.0, wrap: None, tab: 4.0 },
            grip: 0.0,
        }
    }
}

impl Editor {
    /// The face, and whether the text is wrapped to the width the last frame had.
    pub fn set_style(&mut self, st: &ParaStyle, wrap: bool) {
        let st = ParaStyle { wrap: wrap.then_some(self.view.0.max(40.0)), ..st.clone() };
        if st != self.style {
            // the same line stays at the top
            self.off = self.off / self.style.line * st.line;
            if st.wrap.is_some() {
                self.left = 0.0;
            }
            self.style = st;
            self.cache.clear();
            self.widest = 0.0;
        }
    }
    fn para(&mut self, b: &Buffer, s: Seg) -> Rc<Para> {
        self.lay(b.read(s.start..s.end))
    }
    fn lay(&mut self, text: Vec<u16>) -> Rc<Para> {
        if let Some((p, used)) = self.cache.get_mut(&text) {
            *used = self.epoch;
            return p.clone();
        }
        // a face DirectWrite cannot lay out is not one Windows lists; an empty paragraph keeps the window alive all the same
        let p = Rc::new(Para::lay(&text, &self.style).or_else(|| Para::lay(&[], &self.style)).expect("DirectWrite"));
        self.cache.insert(text, (p.clone(), self.epoch));
        p
    }

    pub fn selection(&self) -> std::ops::Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }
    /// Puts the caret at `pos`, with the selection from `anchor`.
    pub fn select(&mut self, anchor: usize, pos: usize) {
        (self.anchor, self.caret, self.up, self.goal, self.touched) = (anchor, pos, false, None, None);
        self.follow.get_or_insert(Follow::Near);
    }
    /// The same for a place that may be far away.
    pub fn jump(&mut self, anchor: usize, pos: usize) {
        self.select(anchor, pos);
        self.follow = Some(Follow::Jump);
    }
    /// The whole text is selected, and stays where it is on the screen.
    pub fn select_all(&mut self, b: &Buffer) {
        let follow = self.follow;
        self.select(0, b.len());
        self.follow = follow;
    }
    /// The text changed: `old` units at `at` became `new`. What is in view stays.
    pub fn edited(&mut self, at: usize, old: usize, new: usize) {
        if self.top >= at + old && self.top > at {
            self.top = self.top + new - old;
        } else if self.top > at {
            (self.top, self.off) = (at, 0.0);
        }
    }

    // -----------------------------------------------------------------------------------------------------------------
    // the caret

    /// The place one character to the side, over the end of a line too.
    pub fn step(&mut self, b: &Buffer, pos: usize, fwd: bool) -> usize {
        let s = Seg::at(b, pos);
        if fwd {
            if pos >= s.end {
                return s.next;
            }
            (s.start + self.para(b, s).step(pos - s.start, true)).min(s.end)
        } else if pos > s.start {
            s.start + self.para(b, s).step(pos - s.start, false)
        } else {
            match s.prev(b) {
                Some(p) if s.first => p.end,
                Some(p) => p.start + self.para(b, p).step(p.end - p.start, false),
                None => 0,
            }
        }
    }

    /// The start of the word before `pos`, or of the one after it.
    pub fn word(&self, b: &Buffer, pos: usize, fwd: bool) -> usize {
        let class = |u: u16| if u == 32 || u == 9 || u == 0xA0 { 0 } else if word_unit(u) { 1 } else { 2 };
        let end = |u: u16| u == CR || u == LF;
        if fwd {
            let v = b.read(pos..pos + FAR);
            let Some(&first) = v.first() else { return pos };
            if end(first) {
                return pos + if first == CR && v.get(1) == Some(&LF) { 2 } else { 1 };
            }
            let mut i = v.iter().take_while(|&&u| !end(u) && class(u) == class(first)).count();
            i += v[i..].iter().take_while(|&&u| class(u) == 0 && !end(u)).count();
            pos + i
        } else {
            let from = pos.saturating_sub(FAR);
            let mut v = b.read(from..pos);
            if v.last().is_some_and(|&u| end(u)) {
                return pos - if v.ends_with(&[CR, LF]) { 2 } else { 1 };
            }
            while v.last().is_some_and(|&u| class(u) == 0) {
                v.pop();
            }
            if let Some(c) = v.last().filter(|&&u| !end(u)).map(|&u| class(u)) {
                while v.last().is_some_and(|&u| !end(u) && class(u) == c) {
                    v.pop();
                }
            }
            from + v.len()
        }
    }

    /// The word at `pos`, or what stands there: a run of blanks, a sign.
    pub fn word_at(&self, b: &Buffer, pos: usize) -> std::ops::Range<usize> {
        let class = |u: u16| if u == CR || u == LF { 3 } else if u == 32 || u == 9 { 0 } else if word_unit(u) { 1 } else { 2 };
        let from = pos.saturating_sub(FAR);
        let v = b.read(from..pos + FAR);
        let mut i = pos - from;
        // at the end of a line: the last word of it
        if v.get(i).is_none_or(|&u| class(u) == 3) {
            if i == 0 || class(v[i - 1]) == 3 {
                return pos..pos;
            }
            i -= 1;
        }
        let c = class(v[i]);
        let a = v[..i].iter().rev().take_while(|&&u| class(u) == c).count();
        let z = v[i..].iter().take_while(|&&u| class(u) == c).count();
        from + i - a..from + i + z
    }

    pub fn go(&mut self, b: &Buffer, m: Move, extend: bool) {
        let sel = self.selection();
        let mut up = false;
        let to = match m {
            Move::Left if !extend && !sel.is_empty() => sel.start,
            Move::Right if !extend && !sel.is_empty() => sel.end,
            Move::Left => self.step(b, self.caret, false),
            Move::Right => self.step(b, self.caret, true),
            Move::WordLeft => self.word(b, self.caret, false),
            Move::WordRight => self.word(b, self.caret, true),
            Move::Top => 0,
            Move::Bottom => b.len(),
            Move::Home | Move::End => {
                let s = Seg::at(b, self.caret);
                let p = self.para(b, s);
                let i = p.row_of(self.caret - s.start, self.up);
                let r = p.rows[i];
                if m == Move::Home {
                    s.start + r.start
                } else {
                    up = i + 1 < p.rows.len();
                    s.start + r.start + r.len
                }
            }
            Move::Up | Move::Down | Move::PageUp | Move::PageDown => {
                let (down, page) = (matches!(m, Move::Down | Move::PageDown), matches!(m, Move::PageUp | Move::PageDown));
                let n = if page { ((self.view.1 / self.style.line) as usize).max(2) - 1 } else { 1 };
                let mut s = Seg::at(b, self.caret);
                let mut p = self.para(b, s);
                let (x, mut row) = p.caret(self.caret - s.start, self.up);
                let x = *self.goal.get_or_insert(x);
                let mut went = 0;
                for _ in 0..n {
                    if down && row + 1 < p.rows.len() {
                        row += 1;
                    } else if !down && row > 0 {
                        row -= 1;
                    } else if let Some(t) = if down { s.next(b) } else { s.prev(b) } {
                        s = t;
                        p = self.para(b, s);
                        row = if down { 0 } else { p.rows.len() - 1 };
                    } else {
                        break;
                    }
                    went += 1;
                }
                if page {
                    self.scroll(b, if down { went as f32 } else { -(went as f32) } * self.style.line);
                }
                if went == 0 {
                    // the first and the last line: to its end, as everywhere
                    if down { b.len() } else { 0 }
                } else {
                    let (i, u) = p.hit(x, row);
                    up = u;
                    s.start + i
                }
            }
        };
        let goal = self.goal.filter(|_| matches!(m, Move::Up | Move::Down | Move::PageUp | Move::PageDown));
        self.select(if extend { self.anchor } else { to }, to);
        self.up = up;
        self.goal = goal;
        if matches!(m, Move::Top | Move::Bottom) {
            self.left = 0.0;
        }
    }

    /// The place of the text under a point of the window.
    pub fn hit(&mut self, b: &Buffer, x: f32, y: f32) -> (usize, bool) {
        let mut s = Seg::at(b, self.top);
        let mut y = y - self.area.y - PAD + self.off;
        while y < 0.0 {
            let Some(p) = s.prev(b) else { return (s.start, false) };
            s = p;
            y += self.para(b, s).height();
        }
        loop {
            let p = self.para(b, s);
            if y < p.height() {
                let (i, up) = p.hit(x - self.text_x + self.left, (y / self.style.line) as usize);
                return (s.start + i, up);
            }
            y -= p.height();
            match s.next(b) {
                Some(n) => s = n,
                // below the text: the last row
                None => {
                    let (i, up) = p.hit(x - self.text_x + self.left, p.rows.len() - 1);
                    return (s.start + i, up);
                }
            }
        }
    }
    /// Puts the caret where the pointer is; `extend` keeps the other end of the selection.
    pub fn point(&mut self, b: &Buffer, x: f32, y: f32, extend: bool) {
        let (pos, up) = self.hit(b, x, y);
        self.select(if extend { self.anchor } else { pos }, pos);
        self.up = up;
    }

    // -----------------------------------------------------------------------------------------------------------------
    // scrolling

    /// Scrolls the text by `dy` (down is positive), not past its ends. How much it went is not told: near an end it is less.
    pub fn scroll(&mut self, b: &Buffer, dy: f32) {
        let mut s = Seg::at(b, self.top);
        self.off += dy;
        while self.off < 0.0 {
            let Some(p) = s.prev(b) else {
                self.off = 0.0;
                break;
            };
            s = p;
            self.off += self.para(b, s).height();
        }
        loop {
            let h = self.para(b, s).height();
            if self.off < h {
                break;
            }
            let Some(n) = s.next(b) else { break };
            self.off -= h;
            s = n;
        }
        self.top = s.start;
        self.rest(b);
    }
    /// The end of the text does not leave the bottom of the window (unless all of it is in view).
    fn rest(&mut self, b: &Buffer) {
        let mut s = Seg::at(b, self.top);
        self.top = s.start;
        let mut y = -self.off;
        loop {
            y += self.para(b, s).height();
            if y >= self.view.1 {
                return;
            }
            let Some(n) = s.next(b) else { break };
            s = n;
        }
        let mut spare = self.view.1 - y;
        s = Seg::at(b, self.top);
        while spare > 0.0 {
            if self.off >= spare {
                self.off -= spare;
                break;
            }
            spare -= self.off;
            self.off = 0.0;
            let Some(p) = s.prev(b) else { break };
            s = p;
            self.top = s.start;
            self.off = self.para(b, s).height();
        }
    }

    /// Brings the caret into view.
    fn show_caret(&mut self, b: &Buffer, how: Follow) {
        let lh = self.style.line;
        let s = Seg::at(b, self.caret);
        let p = self.para(b, s);
        let (x, row) = p.caret(self.caret - s.start, self.up);
        let y = row as f32 * lh;
        // where its row is now, if it is in view
        let mut t = Seg::at(b, self.top);
        let mut at = -self.off;
        let seen = loop {
            if t.start == s.start {
                break Some(at + y);
            }
            if t.start > s.start || at > self.view.1 {
                break None;
            }
            at += self.para(b, t).height();
            match t.next(b) {
                Some(n) => t = n,
                None => break None,
            }
        };
        let room = (self.view.1 - lh).max(0.0);
        match seen {
            Some(at) if at >= 0.0 && at <= room => {}
            _ => {
                let above = match (seen, how) {
                    (None, Follow::Jump) => (room / 3.0 / lh).floor() * lh,
                    (Some(at), _) if at > room => room,
                    (None, Follow::Near) if s.start > self.top => room,
                    _ => 0.0,
                };
                (self.top, self.off) = (s.start, y);
                self.scroll(b, -above);
            }
        }
        if self.style.wrap.is_none() {
            let w = self.view.0;
            if x < self.left + 8.0 {
                self.left = (x - w / 4.0).max(0.0);
            } else if x > self.left + w - 8.0 {
                self.left = x - w * 0.75;
            }
        }
    }

    /// Scrolls to the side by `dx`.
    pub fn slide(&mut self, dx: f32) {
        self.left = (self.left + dx).clamp(0.0, (self.widest + 16.0 - self.view.0).max(0.0));
    }

    /// Where the view is, of what whole, and how much of it is in view: in lines, or in units for a text of very long lines.
    fn extent(&mut self, b: &Buffer) -> (f64, f64, f64) {
        let by_units = b.len() / b.lines() > SEG / 2;
        let mut s = Seg::at(b, self.top);
        let h = self.para(b, s).height();
        let part = f64::from(self.off / h);
        let at = if by_units { s.start as f64 + part * (s.next - s.start) as f64 } else { b.line_of(self.top) as f64 + part };
        // what is in view
        let (mut y, mut n) = (-self.off, -part);
        loop {
            let h = self.para(b, s).height();
            let share = f64::from(((self.view.1 - y) / h).min(1.0));
            n += share * if by_units { (s.next - s.start) as f64 } else { 1.0 };
            y += h;
            match s.next(b) {
                Some(t) if y < self.view.1 => s = t,
                _ => break,
            }
        }
        (at, if by_units { b.len() as f64 } else { b.lines() as f64 }, n)
    }
    fn track(&self) -> Rect {
        Rect::new(self.area.x + self.area.w - 14.0, self.area.y + 2.0, 14.0, (self.area.h - 4.0).max(1.0))
    }
    /// The thumb of the bar at the side: its top and its height on the window.
    fn thumb(&mut self, b: &Buffer) -> Option<(f32, f32)> {
        let (at, all, seen) = self.extent(b);
        if all <= seen + 0.001 {
            return None;
        }
        let t = self.track();
        let h = (f64::from(t.h) * seen / all).max(28.0).min(f64::from(t.h)) as f32;
        Some((t.y + (f64::from(t.h - h) * (at / (all - seen)).clamp(0.0, 1.0)) as f32, h))
    }
    /// The button went down on the bar: it takes the thumb, or brings it under the pointer.
    pub fn bar_down(&mut self, b: &Buffer, y: f32) {
        if let Some((t, h)) = self.thumb(b) {
            self.grip = if (t..t + h).contains(&y) { y - t } else { h / 2.0 };
            self.bar_drag(b, y);
        }
    }
    pub fn bar_drag(&mut self, b: &Buffer, y: f32) {
        let Some((_, h)) = self.thumb(b) else { return };
        let t = self.track();
        let k = f64::from(((y - self.grip - t.y) / (t.h - h).max(1.0)).clamp(0.0, 1.0));
        let (_, all, seen) = self.extent(b);
        let at = k * (all - seen);
        let by_units = all == b.len() as f64 && b.len() != b.lines();
        let s = Seg::at(b, if by_units { at as usize } else { b.line_start(at as usize) });
        self.top = s.start;
        self.off = if by_units { 0.0 } else { (at.fract() * f64::from(self.para(b, s).height())) as f32 };
        self.rest(b);
    }
    pub fn slide_to(&mut self, x: f32) {
        let k = ((x - self.text_x) / self.view.0.max(1.0)).clamp(0.0, 1.0);
        let (w, view) = (self.widest + 16.0, self.view.0);
        self.left = (k * w - view / 2.0).clamp(0.0, (w - view).max(0.0));
    }

    /// The first position in view (a test asks).
    #[cfg(test)]
    pub fn top(&self) -> (usize, f32) {
        (self.top, self.off)
    }

    // -----------------------------------------------------------------------------------------------------------------
    // drawing

    /// Draws the text into `r`. `p.id` is the item of the text, the next two are the bars.
    pub fn paint(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, b: &Buffer, r: Rect, p: &Paint<'_>) {
        let x0 = p.gutter.unwrap_or(p.pad);
        self.area = r;
        self.text_x = r.x + x0;
        let view = ((r.w - x0 - p.pad).max(40.0), (r.h - 2.0 * PAD).max(1.0));
        if view != self.view {
            self.view = view;
            if self.style.wrap.is_some() {
                let st = self.style.clone();
                self.set_style(&st, true);
            }
            self.rest(b);
        }
        if let Some(how) = self.follow.take() {
            self.show_caret(b, how);
        }
        self.epoch = self.epoch.wrapping_add(1);
        let lh = self.style.line;
        let sel = self.selection();
        let half = (Para::cell(&self.style).0 * 0.6).round();

        f.focusable(p.id, r);
        f.cursor(Cursor::IBeam);
        let mut s = Seg::at(b, self.top);
        let mut y = r.y + PAD - self.off;
        let mut line = b.line_of(s.start) + 1;
        let mut caret = None;
        f.clipped(c, r, |c, f| {
            loop {
                let para = self.para(b, s);
                let h = para.height();
                let here = s.start <= self.caret && self.caret <= s.end && (s.last || self.caret < s.end);
                if here {
                    c.fill(Rect::new(r.x, y, r.w, h), 0.0, Rgba::white(0.04));
                }
                if let (true, Some(g)) = (s.first, p.gutter) {
                    let n = self.lay(line.to_string().encode_utf16().collect());
                    c.para(&n, (r.x + g - 16.0 - n.width).round(), y, if here { look::T2 } else { look::T4 });
                }
                let x = self.text_x - self.left;
                let body = Rect::new(self.text_x - 2.0, r.y, r.x + r.w - self.text_x + 2.0, r.h);
                c.clipped(body, |c| {
                    let (a, z) = (sel.start.max(s.start), sel.end.min(s.end));
                    let ink = look::accent().alpha(0.35);
                    if sel.start <= s.end && sel.end > s.start {
                        if a < z {
                            for q in para.boxes(a - s.start, z - a) {
                                c.fill(q.shift(x, y), 0.0, ink);
                            }
                        }
                        // the end of the line is selected too
                        if sel.end > s.end && s.next > s.end {
                            let (ex, row) = para.caret(s.end - s.start, false);
                            c.fill(Rect::new(x + ex, y + row as f32 * lh, half, lh), 0.0, ink);
                        }
                    }
                    let from = p.hits.partition_point(|&h| h as usize + p.hit_len <= s.start);
                    let mut bright = Vec::new();
                    for (i, &at) in p.hits.iter().enumerate().skip(from).take_while(|(_, h)| (**h as usize) < s.end) {
                        let (a, z) = ((at as usize).max(s.start), (at as usize + p.hit_len).min(s.end));
                        for q in para.boxes(a - s.start, z - a) {
                            let on = p.hit == Some(i);
                            c.fill(q.shift(x, y), 3.0, if on { look::accent() } else { Rgba::white(0.16) });
                            if on {
                                bright.push(q.shift(x, y));
                            }
                        }
                    }
                    c.para(&para, x, y, look::T1);
                    for q in bright {
                        c.fill(q, 3.0, look::accent());
                        c.clipped(q, |c| c.para(&para, x, y, look::ON_ACCENT));
                    }
                });
                self.widest = self.widest.max(para.width);
                if here {
                    let (cx, row) = para.caret(self.caret - s.start, self.up);
                    let ch = (lh * 0.8).round();
                    caret = Some(Rect::new((x + cx).round(), y + row as f32 * lh + ((lh - ch) / 2.0).round(), 2.0, ch));
                }
                y += h;
                line += usize::from(s.last);
                match s.next(b) {
                    Some(n) if y < r.y + r.h => s = n,
                    _ => break,
                }
            }
            if let Some(k) = caret.filter(|_| p.focused) {
                let since = f.now.saturating_sub(*self.touched.get_or_insert(f.now));
                if (since / BLINK_MS).is_multiple_of(2) && k.x >= self.text_x - 2.0 {
                    c.fill(k, 0.0, look::accent().accent_text());
                }
                f.due(f.now - since % BLINK_MS + BLINK_MS);
                f.mo.hits.caret = Some(k);
            }
        });
        if self.cache.len() > 400 {
            let epoch = self.epoch;
            self.cache.retain(|_, (_, used)| *used == epoch);
        }

        if let Some((t, h)) = self.thumb(b) {
            let strip = self.track();
            let hot = f.item(p.id + 1, strip);
            let wide = hot.hover.max(hot.press);
            let w = 6.0 + 4.0 * wide;
            c.fill(Rect::new(strip.x + strip.w - 2.0 - w, t, w, h), w / 2.0, Rgba::white(0.14 + 0.14 * wide));
        }
        let all = self.widest + 16.0;
        if self.style.wrap.is_none() && all > self.view.0 {
            let strip = Rect::new(self.text_x, r.y + r.h - 12.0, self.view.0, 12.0);
            let hot = f.item(p.id + 2, strip);
            let w = 6.0 + 2.0 * hot.hover;
            let len = (strip.w * strip.w / all).max(28.0);
            let x = strip.x + (strip.w - len) * (self.left / (all - self.view.0)).clamp(0.0, 1.0);
            c.fill(Rect::new(x, strip.y + strip.h - 2.0 - w, len, w), w / 2.0, Rgba::white(0.14 + 0.14 * hot.hover));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(s: &str) -> Buffer {
        Buffer::from_units(&s.encode_utf16().collect::<Vec<_>>())
    }

    #[test]
    fn the_pieces_of_a_text_cover_it_in_order_both_ways() {
        let long = format!("short\r\n{}e\u{301}{}\n\ntail\r\n", "x".repeat(SEG - 1), "\u{1F600}".repeat(SEG));
        for t in [long.as_str(), "", "\n", "a\r\rb", "one"] {
            let t = b(t);
            let mut fwd = vec![Seg::at(&t, 0)];
            while let Some(n) = fwd[fwd.len() - 1].next(&t) {
                assert_eq!(n.start, fwd[fwd.len() - 1].next);
                assert!(n.start > fwd[fwd.len() - 1].start, "no piece twice");
                assert!(!matches!(t.unit(n.start), Some(0xDC00..=0xDFFF | 0x301)), "no character is cut");
                fwd.push(n);
            }
            assert_eq!(fwd[fwd.len() - 1].next, t.len());
            let mut back = vec![fwd[fwd.len() - 1]];
            while let Some(p) = back[back.len() - 1].prev(&t) {
                back.push(p);
            }
            back.reverse();
            assert_eq!(back, fwd);
            for s in &fwd {
                for p in [s.start, s.start.midpoint(s.end)] {
                    assert_eq!(Seg::at(&t, p), *s);
                }
            }
        }
    }

    #[test]
    fn the_caret_walks_characters_words_and_lines() {
        let t = b("ab e\u{301}\r\n\u{1F468}\u{200D}\u{1F469} x\n");
        let mut e = Editor::default();
        let mut seen = vec![0];
        while e.caret < t.len() {
            e.go(&t, Move::Right, false);
            seen.push(e.caret);
        }
        assert_eq!(seen, [0, 1, 2, 3, 5, 7, 12, 13, 14, 15]);
        for p in seen.iter().rev().skip(1) {
            e.go(&t, Move::Left, false);
            assert_eq!(e.caret, *p);
        }
        e.go(&t, Move::WordRight, false);
        assert_eq!(e.caret, 3);
        e.go(&t, Move::End, true);
        assert_eq!((e.anchor, e.caret), (3, 5));
        e.go(&t, Move::Down, false);
        e.go(&t, Move::Down, false);
        e.go(&t, Move::Home, false);
        assert_eq!(e.caret, 15);
        e.go(&t, Move::WordLeft, false);
        assert_eq!(e.caret, 14);
        e.go(&t, Move::WordLeft, false);
        assert_eq!(e.caret, 13);
        assert_eq!(e.word_at(&t, 1), 0..2);
        assert_eq!(e.word_at(&t, 5), 3..5, "at the end of a line: its last word");
        assert_eq!(e.word_at(&t, 2), 2..3);
    }

    #[test]
    fn up_and_down_keep_their_column_over_a_short_line() {
        let t = b("a long line\nb\nanother line");
        let mut e = Editor::default();
        e.select(8, 8);
        e.go(&t, Move::Down, false);
        assert_eq!(e.caret, 13);
        e.go(&t, Move::Down, false);
        assert_eq!(e.caret, 14 + 8);
        e.go(&t, Move::Up, false);
        e.go(&t, Move::Up, false);
        assert_eq!(e.caret, 8);
    }

    #[test]
    fn scrolling_stops_at_both_ends_and_a_wrapped_text_is_walked_by_rows() {
        let t = b(&"word word word word word word word word word word\n".repeat(200));
        let mut e = Editor { view: (200.0, 220.0), ..Editor::default() };
        for wrap in [false, true] {
            let st = e.style.clone();
            e.set_style(&st, wrap);
            e.scroll(&t, -1e6);
            assert_eq!(e.top(), (0, 0.0));
            e.scroll(&t, 1e6);
            let (top, _) = e.top();
            assert!(top > 8000 && top < t.len(), "{wrap}: {top}");
            e.scroll(&t, -100.0);
            e.scroll(&t, 100.0);
            assert_eq!(e.top().0, top);
            // the caret at the far end comes into view, and the first line when it goes back
            e.jump(0, 0);
            e.show_caret(&t, Follow::Jump);
            assert_eq!(e.top(), (0, 0.0));
            e.jump(t.len(), t.len());
            e.show_caret(&t, Follow::Near);
            assert_eq!(e.top().0, top);
        }
        // Home and End go by rows when the text is wrapped
        e.select(0, 0);
        e.go(&t, Move::End, false);
        assert!(e.caret < 49 && e.up, "{}", e.caret);
        let row = e.caret;
        e.go(&t, Move::End, false);
        assert_eq!(e.caret, row, "it stays at the end of its row");
        e.go(&t, Move::Home, false);
        assert_eq!(e.caret, 0);
    }
}
