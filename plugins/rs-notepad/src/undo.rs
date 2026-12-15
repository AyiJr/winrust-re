//! Undo and redo. A step is what one Ctrl+Z takes back: a run of typing (a word at a time, a pause of a second ends it), a run of
//! Backspace or Delete, or one command. Every state of the text has a number, which is how a document knows it is as it was saved.
use crate::buffer::{Buffer, Units};

/// What an edit was, for joining it with the one before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Type,
    Back,
    Delete,
    /// A step of its own: a paste, a cut, Enter, a replacement.
    Other,
}

/// `old` at `at` became `new`.
#[derive(Clone, Debug)]
pub struct Edit {
    pub at: usize,
    pub old: Units,
    pub new: Units,
}

/// The caret and the other end of the selection.
pub type Sel = (usize, usize);

#[derive(Debug)]
struct Step {
    id: u64,
    edit: Edit,
    before: Sel,
    after: Sel,
    kind: Kind,
    time: u64,
}

/// The oldest steps are let go when what they keep is more than this (units); the last one always stays.
const KEEP: usize = 256 << 20;
const PAUSE_MS: u64 = 1000;

#[derive(Debug, Default)]
pub struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// The number of the state before the oldest step kept.
    base: u64,
    last: u64,
    /// The last step may grow.
    open: bool,
    kept: usize,
}

fn size(e: &Edit) -> usize {
    e.old.len() + e.new.len()
}

fn glued(a: &Units, b: &Units) -> Units {
    let mut v = a.to_vec();
    b.read(0..b.len(), &mut v);
    Units::new(&v)
}

fn blank(u: u16) -> bool {
    u == 32 || u == 9
}

impl History {
    /// The number of the state the text is in.
    pub fn state(&self) -> u64 {
        self.undo.last().map_or(self.base, |s| s.id)
    }
    /// The next edit starts a step of its own (the caret was moved, the file was saved).
    pub fn seal(&mut self) {
        self.open = false;
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Records an edit that has been made.
    pub fn push(&mut self, edit: Edit, kind: Kind, before: Sel, after: Sel, now: u64) {
        self.kept -= self.redo.iter().map(|s| size(&s.edit)).sum::<usize>();
        self.redo.clear();
        self.kept += size(&edit);
        let may = self.open && kind != Kind::Other;
        if let Some(s) = self.undo.last_mut().filter(|s| may && s.kind == kind && now.saturating_sub(s.time) < PAUSE_MS) {
            let joined = match kind {
                // the next word starts a new step: the blank belongs to the word before it
                Kind::Type if edit.old.is_empty() && edit.at == s.edit.at + s.edit.new.len() => {
                    let starts_word = !s.edit.new.is_empty() && !edit.new.is_empty() && blank(s.edit.new.get(s.edit.new.len() - 1)) && !blank(edit.new.get(0));
                    (!starts_word).then(|| Edit { at: s.edit.at, old: s.edit.old.clone(), new: glued(&s.edit.new, &edit.new) })
                }
                Kind::Back if edit.at + edit.old.len() == s.edit.at => Some(Edit { at: edit.at, old: glued(&edit.old, &s.edit.old), new: Units::default() }),
                Kind::Delete if edit.at == s.edit.at => Some(Edit { at: edit.at, old: glued(&s.edit.old, &edit.old), new: Units::default() }),
                _ => None,
            };
            if let Some(e) = joined {
                (s.edit, s.after, s.time) = (e, after, now);
                // the state is another one: what was saved in the middle of the run is not this
                self.last += 1;
                s.id = self.last;
                return;
            }
        }
        self.last += 1;
        self.undo.push(Step { id: self.last, edit, before, after, kind, time: now });
        self.open = kind != Kind::Other;
        let mut drop = 0;
        while self.kept > KEEP && drop + 1 < self.undo.len() {
            self.kept -= size(&self.undo[drop].edit);
            self.base = self.undo[drop].id;
            drop += 1;
        }
        self.undo.drain(..drop);
    }

    /// Takes the last step back: the change made to the text, and where the caret was.
    pub fn undo(&mut self, b: &mut Buffer) -> Option<(Edit, Sel)> {
        let s = self.undo.pop()?;
        self.open = false;
        b.replace(s.edit.at..s.edit.at + s.edit.new.len(), &s.edit.old.to_vec());
        let done = Edit { at: s.edit.at, old: s.edit.new.clone(), new: s.edit.old.clone() };
        let sel = s.before;
        self.redo.push(s);
        Some((done, sel))
    }

    pub fn redo(&mut self, b: &mut Buffer) -> Option<(Edit, Sel)> {
        let s = self.redo.pop()?;
        self.open = false;
        b.replace(s.edit.at..s.edit.at + s.edit.old.len(), &s.edit.new.to_vec());
        let (done, sel) = (s.edit.clone(), s.after);
        self.undo.push(s);
        Some((done, sel))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::tests::Rng;

    fn make(b: &mut Buffer, h: &mut History, at: usize, old: usize, new: &[u16], kind: Kind, now: u64) {
        let o = Units::new(&b.read(at..at + old));
        b.replace(at..at + old, new);
        h.push(Edit { at, old: o, new: Units::new(new) }, kind, (at, at), (at + new.len(), at + new.len()), now);
    }

    #[test]
    fn every_state_comes_back_by_undo_and_redo_in_any_order() {
        for seed in 1..30u64 {
            let mut r = Rng(seed * 104_729);
            let (mut b, mut h) = (Buffer::from_units(&r.text(200)), History::default());
            let mut states = vec![(h.state(), b.read(0..b.len()))];
            for _ in 0..80 {
                if r.next(4) == 0 {
                    for _ in 0..r.next(6) {
                        let done = if r.next(2) == 0 { h.undo(&mut b) } else { h.redo(&mut b) };
                        if done.is_some() {
                            let t = b.read(0..b.len());
                            let known = states.iter().find(|s| s.0 == h.state());
                            assert!(known.is_some_and(|s| s.1 == t), "seed {seed}: a state number means one text");
                        }
                    }
                    continue;
                }
                let at = r.next(b.len() + 1);
                let old = r.next(8).min(b.len() - at);
                let new = r.text(6);
                make(&mut b, &mut h, at, old, &new, Kind::Other, 0);
                states.push((h.state(), b.read(0..b.len())));
            }
            while h.undo(&mut b).is_some() {}
            assert_eq!(b.read(0..b.len()), states[0].1, "seed {seed}: back to the start");
            assert_eq!(h.state(), states[0].0);
        }
    }

    #[test]
    fn typing_is_taken_back_a_word_at_a_time_and_a_pause_ends_a_step() {
        let (mut b, mut h) = (Buffer::default(), History::default());
        let typed = |b: &mut Buffer, h: &mut History, s: &str, t: u64| {
            for u in s.encode_utf16() {
                let at = b.len();
                make(b, h, at, 0, &[u], Kind::Type, t);
            }
        };
        typed(&mut b, &mut h, "one two", 0);
        typed(&mut b, &mut h, "!", 5000);
        let text = |b: &Buffer| String::from_utf16(&b.read(0..b.len())).unwrap();
        let mut seen = Vec::new();
        while h.undo(&mut b).is_some() {
            seen.push(text(&b));
        }
        assert_eq!(seen, ["one two", "one ", ""]);
        while h.redo(&mut b).is_some() {}
        assert_eq!(text(&b), "one two!");
        // Backspace, Backspace is one step
        make(&mut b, &mut h, 7, 1, &[], Kind::Back, 9000);
        make(&mut b, &mut h, 6, 1, &[], Kind::Back, 9100);
        assert_eq!(text(&b), "one tw");
        h.undo(&mut b);
        assert_eq!(text(&b), "one two!");
    }

    #[test]
    fn a_save_in_the_middle_of_a_word_is_not_mistaken_for_its_end() {
        let (mut b, mut h) = (Buffer::default(), History::default());
        make(&mut b, &mut h, 0, 0, &[97], Kind::Type, 0);
        let saved = h.state();
        make(&mut b, &mut h, 1, 0, &[98], Kind::Type, 10);
        assert_ne!(h.state(), saved, "the text grew after the save");
    }
}
