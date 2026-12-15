//! Find, replace and go to line, in the strip over the text. A text of a few megabytes is searched at once, with every letter; a longer one
//! on a thread of its own, and the marks follow a moment later.
use std::sync::{Arc, Mutex};

use winrust_ui::anim::now_ms;
use winrust_ui::frame::{Cx, Id};
use winrust_ui::gfx::Rect;
use winrust_ui::widgets::field_model::TextField;

use super::files::{TOAST, ru};
use super::{ALL, CASE, CHEVRON, FIND, FIND_X, GO, LINE, M_FOUND, NEXT, ONE, PREV, T_UNDO, TEXT, View, WITH, WORD};
use crate::find::{self, Query};

/// Units a search on the window's own thread may go through.
const AT_ONCE: usize = 4 << 20;

/// A search's number and the places it found.
type Found = (u64, Vec<u32>);

#[derive(Default)]
pub struct Find {
    pub open: bool,
    /// The second row.
    pub replace: bool,
    /// The strip asks for a line's number instead.
    pub goto: bool,
    pub what: TextField,
    pub with: TextField,
    pub line: TextField,
    pub case: bool,
    pub word: bool,
    pub hits: Vec<u32>,
    /// The length of what was found.
    pub len: usize,
    /// What `hits` are the places of; None when the text has changed since.
    key: Option<Query>,
    /// Where the search began: the first place after it is gone to while the words are typed.
    from: usize,
    jump: bool,
    /// The number of the search that is running, and where it leaves its places.
    serial: u64,
    busy: bool,
    asked: Option<Query>,
    done: Arc<Mutex<Option<Found>>>,
    /// Where the text was drawn.
    pub text: Rect,
}

impl Find {
    pub fn query(&self) -> Query {
        Query { text: self.what.text.clone(), case: self.case, word: self.word }
    }
    /// Another text is in front.
    pub fn forget(&mut self) {
        self.hits.clear();
        self.key = None;
        self.serial += 1;
    }
    /// The number typed, if the text has that line.
    pub fn line_no(&self, lines: usize) -> Option<usize> {
        self.line.text.parse().ok().filter(|n| (1..=lines).contains(n))
    }
}

impl View {
    /// Which of the places is selected.
    pub fn hit(&self) -> Option<usize> {
        let s = self.docs[self.cur].ed.selection();
        (s.len() == self.find.len).then(|| self.find.hits.binary_search(&(s.start as u32)).ok()).flatten()
    }

    pub(super) fn open_find(&mut self, replace: bool, cx: &mut Cx) {
        let d = &self.docs[self.cur];
        let s = d.ed.selection();
        self.find.from = s.start;
        // what is selected is what is looked for, if it is a part of one line
        if !s.is_empty() && s.len() <= 200 {
            let t = d.buf.read(s);
            if !t.iter().any(|&u| u == 10 || u == 13) {
                self.find.what.set_text(&String::from_utf16_lossy(&t));
            }
        }
        (self.find.open, self.find.goto) = (true, false);
        self.find.replace |= replace;
        self.find.what.select_all();
        cx.focus(FIND);
        self.search(true, cx);
    }
    pub(super) fn open_goto(&mut self, cx: &mut Cx) {
        (self.find.open, self.find.goto) = (true, true);
        self.find.line.set_text("");
        cx.focus(LINE);
    }
    pub(super) fn close_find(&mut self, cx: &mut Cx) {
        (self.find.open, self.find.replace) = (false, false);
        cx.focus(TEXT);
    }

    /// Searches the text for what the field has, if the places are not those already. `jump`: and goes to the first one from where the
    /// search began.
    fn search(&mut self, jump: bool, cx: &mut Cx) {
        let q = self.find.query();
        self.find.jump |= jump;
        if self.find.key.as_ref() != Some(&q) {
            let b = &self.docs[self.cur].buf;
            if b.len() > AT_ONCE && self.hwnd != 0 {
                if !self.find.busy {
                    self.find.busy = true;
                    self.find.asked = Some(q.clone());
                    self.find.serial += 1;
                    let (b, n, hwnd, done) = (b.clone(), self.find.serial, self.hwnd, Arc::clone(&self.find.done));
                    std::thread::spawn(move || {
                        let hits = find::find_all(&b, &q);
                        if let Ok(mut d) = done.lock() {
                            *d = Some((n, hits));
                        }
                        winrust_ui::window::post(hwnd, M_FOUND, 0, 0);
                    });
                }
                return;
            }
            self.take_hits(find::find_all(b, &q), q);
        }
        self.go_first(cx);
    }
    fn take_hits(&mut self, hits: Vec<u32>, q: Query) {
        self.find.len = q.text.encode_utf16().count();
        self.find.hits = hits;
        self.find.key = Some(q);
    }
    /// The thread has its answer. If the text or the words are others by now, it searches again.
    pub(super) fn found(&mut self, cx: &mut Cx) {
        self.find.busy = false;
        let Some((n, hits)) = self.find.done.lock().ok().and_then(|mut d| d.take()) else { return };
        let q = self.find.query();
        if n == self.find.serial && self.find.asked.as_ref() == Some(&q) {
            self.take_hits(hits, q);
            self.go_first(cx);
        } else if self.find.open {
            self.search(false, cx);
        }
    }
    fn go_first(&mut self, cx: &mut Cx) {
        if std::mem::take(&mut self.find.jump) && !self.find.hits.is_empty() {
            let i = self.find.hits.partition_point(|&h| (h as usize) < self.find.from);
            self.go_hit(i % self.find.hits.len());
        }
        cx.invalidate();
    }
    fn go_hit(&mut self, i: usize) {
        let (a, n) = (self.find.hits[i] as usize, self.find.len);
        let d = self.doc();
        d.hist.seal();
        d.ed.jump(a, a + n);
    }
    /// The places as they are now, whatever it takes: a step and a replacement must not work on old ones.
    fn fresh(&mut self) {
        let q = self.find.query();
        if self.find.key.as_ref() != Some(&q) {
            let hits = find::find_all(&self.docs[self.cur].buf, &q);
            self.take_hits(hits, q);
        }
    }

    /// The next place, or the one before; round at the ends.
    pub(super) fn step_hit(&mut self, fwd: bool, cx: &mut Cx) {
        self.fresh();
        let n = self.find.hits.len();
        if n == 0 {
            return;
        }
        let s = self.docs[self.cur].ed.selection();
        let i = match (self.hit(), fwd) {
            (Some(i), true) => (i + 1) % n,
            (Some(i), false) => (i + n - 1) % n,
            (None, true) => self.find.hits.partition_point(|&h| (h as usize) < s.end) % n,
            (None, false) => (self.find.hits.partition_point(|&h| (h as usize) < s.start) + n - 1) % n,
        };
        self.go_hit(i);
        self.find.from = self.find.hits[i] as usize;
        cx.invalidate();
    }

    fn replace_one(&mut self, cx: &mut Cx) {
        self.fresh();
        if self.hit().is_some() {
            let with: Vec<u16> = self.find.with.text.encode_utf16().collect();
            let now = now_ms();
            self.doc().insert(&with, crate::undo::Kind::Other, now);
            self.find.key = None;
        }
        self.step_hit(true, cx);
    }
    pub(super) fn replace_all(&mut self, cx: &mut Cx) {
        self.fresh();
        let with: Vec<u16> = self.find.with.text.encode_utf16().collect();
        let n = self.find.hits.len();
        let (len, now) = (self.find.len, now_ms());
        let d = &mut self.docs[self.cur];
        let Some((r, new)) = find::replaced(&d.buf, &self.find.hits, len, &with) else { return };
        // the caret stays with its place in the text
        let c = d.ed.caret;
        let before = self.find.hits.partition_point(|&h| h as usize + len <= c);
        let caret = (c + before * with.len()).saturating_sub(before * len).min(d.buf.len() + new.len() - r.len());
        d.replace(r, &new, caret, now);
        self.find.key = None;
        let (k, s) = (n, if n == 1 { "" } else { "es" });
        let said = tf!("Заменено: {k}", "Replaced {k} match{s}", ja: "{k} 件を置換しました", pt: "Substituições: {k}", zh: "已替换 {k} 处");
        cx.toast_at(said, Some(T_UNDO), TOAST);
    }

    /// The text changed: the marks move with it at once, and the changed part is searched again.
    pub(super) fn follow_changes(&mut self, cx: &mut Cx) {
        let changes = std::mem::take(&mut self.docs[self.cur].changes);
        if changes.is_empty() {
            return;
        }
        for (at, old, new) in changes {
            find::shift(&mut self.find.hits, self.find.len, at, old, new);
        }
        self.find.key = None;
        self.find.serial += 1;
        if self.find.open && !self.find.goto {
            self.search(false, cx);
        }
    }

    pub(super) fn field_edited(&mut self, id: Id, cx: &mut Cx) {
        if id == FIND {
            self.search(true, cx);
        }
    }
    pub(super) fn field_enter(&mut self, id: Id, back: bool, cx: &mut Cx) {
        match id {
            FIND => self.step_hit(!back, cx),
            WITH => self.replace_one(cx),
            _ => self.go_line(cx),
        }
    }
    fn go_line(&mut self, cx: &mut Cx) {
        let d = &self.docs[self.cur];
        if let Some(n) = self.find.line_no(d.buf.lines()) {
            let at = d.buf.line_start(n - 1);
            self.doc().ed.jump(at, at);
            self.close_find(cx);
        }
    }

    pub(super) fn panel_click(&mut self, id: Id, cx: &mut Cx) {
        match id {
            CHEVRON => {
                self.find.replace = !self.find.replace;
                cx.focus(if self.find.replace { WITH } else { FIND });
            }
            PREV | NEXT => self.step_hit(id == NEXT, cx),
            CASE | WORD => {
                if id == CASE {
                    self.find.case = !self.find.case;
                } else {
                    self.find.word = !self.find.word;
                }
                self.search(true, cx);
            }
            ONE => self.replace_one(cx),
            ALL => self.replace_all(cx),
            GO => self.go_line(cx),
            FIND_X => self.close_find(cx),
            _ => {}
        }
    }

    /// What the field says of its words: "3 of 17", "17", "No results".
    pub(super) fn count(&self) -> Option<(String, bool)> {
        if self.find.what.text.is_empty() || (self.find.key.is_none() && self.find.hits.is_empty()) {
            return None;
        }
        let n = self.find.hits.len();
        if n == 0 {
            return Some((t!("Не найдено", "No results", ja: "見つかりません", pt: "Nada encontrado", zh: "无结果").to_owned(), true));
        }
        Some((
            match self.hit() {
                Some(i) => {
                    let i = i + 1;
                    tf!("{i} из {n}", "{i} of {n}", ja: "{i}/{n}", pt: "{i} de {n}", zh: "{i}/{n}")
                }
                None => n.to_string(),
            },
            false,
        ))
    }
    pub(super) fn line_error(&self) -> Option<String> {
        let n = self.docs[self.cur].buf.lines();
        (!self.find.line.text.is_empty() && self.find.line_no(n).is_none()).then(|| tf!("Строки с 1 по {n}", "Lines 1 to {n}", ja: "1～{n} 行", pt: "Linhas 1 a {n}", zh: "第 1 到 {n} 行"))
    }
    pub(super) fn chars(&self) -> String {
        let n = self.docs[self.cur].buf.chars();
        let digits = n.to_string();
        let mut k = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                k.push('\u{A0}');
            }
            k.push(c);
        }
        let (w, s) = (ru(n, "знак", "знака", "знаков"), if n == 1 { "" } else { "s" });
        tf!("{k} {w}", "{k} character{s}", ja: "{k} 文字", pt: "{k} caractere{s}", zh: "{k} 个字符")
    }
}
