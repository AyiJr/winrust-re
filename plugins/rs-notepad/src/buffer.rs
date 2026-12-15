//! The text of a document: UTF-16 units (DirectWrite's and the clipboard's) in a list of chunks of a few thousand each. An edit rebuilds
//! the one or two chunks it touches, whatever the size of the file, and a snapshot for another thread is a copy of the list, not of the
//! text. A chunk whose units all fit in a byte keeps bytes: a log of 50 MB takes 50 MB, not 100.
//!
//! The text is the file's, line ends included: nothing is normalized. A line ends with CR LF, LF or CR. No chunk ends between a CR and its
//! LF or between the halves of a surrogate pair, so a chunk can be read and counted alone.
//!
//! ponytail: the list is flat and a lookup walks it. 50 MB is 3,200 chunks, a walk is ~2 us; a tree when files grow to gigabytes.
use std::ops::Range;
use std::sync::Arc;

/// Units a chunk is filled to, and the size below which it is joined with a neighbour.
const FILL: usize = 16 * 1024;
const SMALL: usize = 4 * 1024;

pub const CR: u16 = 13;
pub const LF: u16 = 10;

/// Units, as bytes while every one of them fits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Units {
    Narrow(Vec<u8>),
    Wide(Vec<u16>),
}

impl Default for Units {
    fn default() -> Self {
        Units::Narrow(Vec::new())
    }
}

impl Units {
    pub fn new(u: &[u16]) -> Self {
        if u.iter().all(|&c| c < 256) { Units::Narrow(u.iter().map(|&c| c as u8).collect()) } else { Units::Wide(u.to_vec()) }
    }
    pub fn len(&self) -> usize {
        match self {
            Units::Narrow(v) => v.len(),
            Units::Wide(v) => v.len(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn get(&self, i: usize) -> u16 {
        match self {
            Units::Narrow(v) => u16::from(v[i]),
            Units::Wide(v) => v[i],
        }
    }
    pub fn read(&self, r: Range<usize>, out: &mut Vec<u16>) {
        match self {
            Units::Narrow(v) => out.extend(v[r].iter().map(|&b| u16::from(b))),
            Units::Wide(v) => out.extend_from_slice(&v[r]),
        }
    }
    pub fn to_vec(&self) -> Vec<u16> {
        let mut v = Vec::with_capacity(self.len());
        self.read(0..self.len(), &mut v);
        v
    }
}

/// The line ends of a piece of text, by kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ends {
    pub crlf: usize,
    pub lf: usize,
    pub cr: usize,
}

impl Ends {
    pub fn total(self) -> usize {
        self.crlf + self.lf + self.cr
    }
    fn count(units: &[u16]) -> Self {
        let mut e = Ends::default();
        let mut i = 0;
        while i < units.len() {
            match units[i] {
                LF => e.lf += 1,
                CR if units.get(i + 1) == Some(&LF) => {
                    e.crlf += 1;
                    i += 1;
                }
                CR => e.cr += 1,
                _ => {}
            }
            i += 1;
        }
        e
    }
}

#[derive(Debug)]
pub struct Chunk {
    pub units: Units,
    ends: Ends,
}

#[derive(Clone, Debug)]
struct Slot {
    len: usize,
    breaks: usize,
    chunk: Arc<Chunk>,
}

#[derive(Clone, Debug, Default)]
pub struct Buffer {
    slots: Vec<Slot>,
    len: usize,
    ends: Ends,
}

/// A chunk must not end between these two.
fn joined(a: u16, b: u16) -> bool {
    (a == CR && b == LF) || ((0xD800..0xDC00).contains(&a) && (0xDC00..0xE000).contains(&b))
}

impl Buffer {
    pub fn from_units(u: &[u16]) -> Self {
        let mut b = Buffer::default();
        b.replace(0..0, u);
        b
    }
    /// A whole text of chunks made by a reader (each non-empty, none ending inside a pair).
    pub fn from_chunks(chunks: impl IntoIterator<Item = Units>) -> Self {
        let mut b = Buffer::default();
        let mut scratch = Vec::new();
        for units in chunks {
            if units.is_empty() {
                continue;
            }
            scratch.clear();
            units.read(0..units.len(), &mut scratch);
            let s = Self::slot(units, &scratch);
            debug_assert!(b.slots.last().is_none_or(|p| !joined(p.chunk.units.get(p.len - 1), scratch[0])));
            b.count(&s, true);
            b.slots.push(s);
        }
        b
    }
    fn slot(units: Units, wide: &[u16]) -> Slot {
        let ends = Ends::count(wide);
        Slot { len: units.len(), breaks: ends.total(), chunk: Arc::new(Chunk { units, ends }) }
    }
    fn count(&mut self, s: &Slot, add: bool) {
        let e = s.chunk.ends;
        let f = |a: &mut usize, b: usize| if add { *a += b } else { *a -= b };
        f(&mut self.len, s.len);
        f(&mut self.ends.crlf, e.crlf);
        f(&mut self.ends.lf, e.lf);
        f(&mut self.ends.cr, e.cr);
    }

    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn ends(&self) -> Ends {
        self.ends
    }
    /// Lines of the text: one more than its line ends.
    pub fn lines(&self) -> usize {
        self.ends.total() + 1
    }
    /// What is counted as a character in the status bar: a line end is one, whatever it is made of.
    pub fn chars(&self) -> usize {
        self.len - self.ends.crlf
    }
    pub fn chunks(&self) -> impl Iterator<Item = &Units> + '_ {
        self.slots.iter().map(|s| &s.chunk.units)
    }

    /// The chunk that holds position `at` and where it starts; the last one for the end of the text.
    fn slot_at(&self, at: usize) -> Option<(usize, usize)> {
        let mut base = 0;
        for (i, s) in self.slots.iter().enumerate() {
            if at < base + s.len {
                return Some((i, base));
            }
            base += s.len;
        }
        self.slots.last().map(|s| (self.slots.len() - 1, base - s.len))
    }

    pub fn unit(&self, at: usize) -> Option<u16> {
        if at >= self.len {
            return None;
        }
        self.slot_at(at).map(|(i, base)| self.slots[i].chunk.units.get(at - base))
    }

    pub fn read(&self, r: Range<usize>) -> Vec<u16> {
        let mut out = Vec::with_capacity(r.len());
        self.read_into(r, &mut out);
        out
    }
    /// Appends the units of `r` (cut to the text) to `out`.
    pub fn read_into(&self, r: Range<usize>, out: &mut Vec<u16>) {
        let end = r.end.min(self.len);
        let Some((mut i, mut base)) = self.slot_at(r.start) else { return };
        let mut at = r.start;
        while at < end && i < self.slots.len() {
            let s = &self.slots[i];
            let to = end.min(base + s.len);
            s.chunk.units.read(at - base..to - base, out);
            at = to;
            base += s.len;
            i += 1;
        }
    }

    /// Puts `new` in the place of `r`.
    pub fn replace(&mut self, r: Range<usize>, new: &[u16]) {
        let r = r.start.min(self.len)..r.end.min(self.len);
        if r.is_empty() && new.is_empty() {
            return;
        }
        let mut text = Vec::new();
        let (mut i, mut j) = (0, 0); // the chunks that go: [i, j)
        if let (Some((a, abase)), Some((b, bbase))) = (self.slot_at(r.start), self.slot_at(r.end)) {
            text.reserve(new.len() + 2 * FILL);
            self.slots[a].chunk.units.read(0..r.start - abase, &mut text);
            text.extend_from_slice(new);
            let s = &self.slots[b];
            s.chunk.units.read(r.end - bbase..s.len, &mut text);
            (i, j) = (a, b + 1);
            // a small chunk, or an edge that would cut a pair, takes the neighbour in
            while i > 0 && (text.len() < SMALL || joined(self.last_unit(i - 1), text[0])) {
                i -= 1;
                let mut head = self.slots[i].chunk.units.to_vec();
                head.append(&mut text);
                text = head;
            }
            while j < self.slots.len() && (text.len() < SMALL || joined(text[text.len() - 1], self.slots[j].chunk.units.get(0))) {
                let s = &self.slots[j];
                s.chunk.units.read(0..s.len, &mut text);
                j += 1;
            }
        } else {
            text.extend_from_slice(new);
        }
        let mut made = Vec::with_capacity(text.len() / FILL + 1);
        let mut at = 0;
        while at < text.len() {
            // a remainder that is little more than a chunk stays whole
            let mut to = if text.len() - at <= FILL * 2 { text.len() } else { at + FILL };
            while to < text.len() && joined(text[to - 1], text[to]) {
                to += 1;
            }
            made.push(Self::slot(Units::new(&text[at..to]), &text[at..to]));
            at = to;
        }
        for k in i..j {
            let s = self.slots[k].clone();
            self.count(&s, false);
        }
        for s in &made {
            self.count(s, true);
        }
        self.slots.splice(i..j, made);
    }
    fn last_unit(&self, i: usize) -> u16 {
        let s = &self.slots[i];
        s.chunk.units.get(s.len - 1)
    }

    /// How many line ends stand before `at`: the number of its line, from 0.
    pub fn line_of(&self, at: usize) -> usize {
        let (mut base, mut n) = (0, 0);
        for s in &self.slots {
            if at >= base + s.len {
                base += s.len;
                n += s.breaks;
                continue;
            }
            let mut v = Vec::new();
            s.chunk.units.read(0..at - base, &mut v);
            let k = Ends::count(&v).total();
            // between a CR and its LF: the line has not ended yet
            let inside = v.last() == Some(&CR) && s.chunk.units.get(at - base) == LF;
            return n + k - usize::from(inside);
        }
        n
    }

    /// Where line `n` (from 0) starts; the last line's start for a number past the end.
    pub fn line_start(&self, n: usize) -> usize {
        let mut left = n.min(self.ends.total());
        if left == 0 {
            return 0;
        }
        let mut base = 0;
        for s in &self.slots {
            if left > s.breaks {
                left -= s.breaks;
                base += s.len;
                continue;
            }
            let u = &s.chunk.units;
            let mut i = 0;
            while i < s.len {
                let c = u.get(i);
                i += 1;
                if c == LF || c == CR {
                    if c == CR && i < s.len && u.get(i) == LF {
                        i += 1;
                    }
                    left -= 1;
                    if left == 0 {
                        return base + i;
                    }
                }
            }
        }
        self.len
    }

    /// Where the line that `at` is in starts.
    pub fn start_of_line(&self, at: usize) -> usize {
        let at = at.min(self.len);
        let Some((i, base)) = self.slot_at(at) else { return 0 };
        let mut base = base;
        for k in (0..=i).rev() {
            let s = &self.slots[k];
            if k < i {
                base -= s.len;
            }
            if s.breaks > 0 || k == i {
                let u = &s.chunk.units;
                let mut p = if k == i { at - base } else { s.len };
                while p > 0 {
                    let c = u.get(p - 1);
                    if c == LF || (c == CR && !(p < s.len && u.get(p) == LF)) {
                        return base + p;
                    }
                    p -= 1;
                }
            }
        }
        0
    }

    /// The line that `at` is in: where its text ends, and where the next one starts (the same at the end of the text).
    pub fn end_of_line(&self, at: usize) -> (usize, usize) {
        let Some((i, mut base)) = self.slot_at(at.min(self.len)) else { return (0, 0) };
        let mut from = at.min(self.len) - base;
        for s in &self.slots[i..] {
            if s.breaks > 0 {
                let u = &s.chunk.units;
                for p in from..s.len {
                    let c = u.get(p);
                    if c == CR || c == LF {
                        let two = c == CR && p + 1 < s.len && u.get(p + 1) == LF;
                        return (base + p, base + p + 1 + usize::from(two));
                    }
                }
            }
            base += s.len;
            from = 0;
        }
        (self.len, self.len)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A small generator of numbers, so that a failure can be repeated from its seed.
    pub struct Rng(pub u64);
    impl Rng {
        pub fn next(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n.max(1) as u64) as usize
        }
        pub fn text(&mut self, max: usize) -> Vec<u16> {
            let n = self.next(max + 1);
            let mut v = Vec::new();
            while v.len() < n {
                match self.next(14) {
                    0 => v.extend([CR, LF]),
                    1 => v.push(LF),
                    2 => v.push(CR),
                    3 => v.extend("\u{1F600}".encode_utf16()),
                    4 => v.push(0x416),
                    5 => v.push(0xDC80 + self.next(128) as u16), // a stray half, as a damaged file has
                    k => v.push(b'a' as u16 + k as u16),
                }
            }
            v
        }
    }

    /// Where each line starts, the plain way.
    fn starts(t: &[u16]) -> Vec<usize> {
        let mut v = vec![0];
        for i in 0..t.len() {
            if t[i] == LF || (t[i] == CR && t.get(i + 1) != Some(&LF)) {
                v.push(i + 1);
            }
        }
        v
    }

    fn same(b: &Buffer, t: &[u16], seed: &str) {
        assert_eq!(b.len(), t.len(), "{seed}");
        assert!(b.read(0..t.len()) == t, "{seed}: the text");
        let st = starts(t);
        assert_eq!(b.lines(), st.len(), "{seed}: lines");
        let mut prev = None;
        for s in &b.slots {
            let v = s.chunk.units.to_vec();
            assert!(!v.is_empty() && prev.is_none_or(|p| !joined(p, v[0])), "{seed}: a pair is cut");
            assert_eq!((s.len, s.breaks), (v.len(), Ends::count(&v).total()));
            prev = v.last().copied();
        }
    }

    fn lines_agree(b: &Buffer, t: &[u16], at: usize, seed: &str) {
        let st = starts(t);
        let line = st.partition_point(|&s| s <= at) - 1;
        assert_eq!(b.line_of(at), line, "{seed}: line of {at}");
        assert_eq!(b.line_start(line), st[line], "{seed}: start of {line}");
        assert_eq!(b.start_of_line(at), st[line], "{seed}: start of the line of {at}");
        let next = st.get(line + 1).copied().unwrap_or(t.len());
        let mut end = next;
        if line + 1 < st.len() {
            end -= if next >= 2 && t[next - 2] == CR && t[next - 1] == LF { 2 } else { 1 };
        }
        if at <= end {
            assert_eq!(b.end_of_line(at), (end, next), "{seed}: end of the line of {at}");
        }
        assert_eq!(b.unit(at), t.get(at).copied());
    }

    #[test]
    fn the_buffer_is_a_plain_string_under_random_edits() {
        for seed in 1..40u64 {
            let mut r = Rng(seed * 7919);
            let big = seed % 4 == 0;
            let mut t = r.text(if big { 90_000 } else { 300 });
            let mut b = Buffer::from_units(&t);
            for step in 0..120 {
                let a = r.next(t.len() + 1);
                let z = (a + if r.next(8) == 0 { r.next(t.len() + 1) } else { r.next(12) }).min(t.len());
                let max = if r.next(20) == 0 { 40_000 } else { 9 };
                let new = r.text(max);
                t.splice(a..z, new.iter().copied());
                b.replace(a..z, &new);
                let name = format!("seed {seed} step {step}");
                if !big || step % 10 == 0 {
                    same(&b, &t, &name);
                }
                let at = r.next(t.len() + 1);
                lines_agree(&b, &t, at, &name);
                let (x, y) = (r.next(t.len() + 1), r.next(400));
                assert_eq!(b.read(x..x + y), t[x..(x + y).min(t.len())], "{name}: a part");
            }
        }
    }

    #[test]
    fn small_edits_do_not_leave_thousands_of_small_chunks() {
        let mut b = Buffer::from_units(&vec![b'x' as u16; 200_000]);
        let mut r = Rng(5);
        for _ in 0..3000 {
            let at = r.next(b.len());
            b.replace(at..at + 60, &[b'y' as u16]);
        }
        assert!(b.slots.len() <= 1 + b.len() / SMALL, "{} chunks for {} units", b.slots.len(), b.len());
    }

    #[test]
    fn line_ends_are_counted_by_kind_and_an_empty_text_has_one_line() {
        let b = Buffer::from_units(&"a\r\nb\nc\rd\r\n".encode_utf16().collect::<Vec<_>>());
        assert_eq!(b.ends(), Ends { crlf: 2, lf: 1, cr: 1 });
        assert_eq!((b.lines(), b.chars()), (5, 8));
        let e = Buffer::default();
        assert_eq!((e.lines(), e.line_of(0), e.line_start(3), e.end_of_line(0), e.start_of_line(0)), (1, 0, 0, (0, 0), 0));
    }
}
