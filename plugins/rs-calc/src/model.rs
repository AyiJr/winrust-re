//! What the calculator holds and what each key does to it: no window, no file, no clipboard. The view draws it, the store keeps it.
use crate::expr::{Op, Real, Tok, eval, typed};
use crate::history::{self, Entry, Value};
use crate::locale::{self, Loc, MAX_DIGITS, Part, fmt, fmt_int, fmt_typed};
use crate::num::{Err, Num};
use crate::prog::{self, Word};
use crate::units::{self, CATEGORIES, TEMP};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Std,
    Sci,
    Prog,
    Conv,
}

pub const MODES: [Mode; 4] = [Mode::Std, Mode::Sci, Mode::Prog, Mode::Conv];

/// The expression may have this many pieces.
const MAX_TOKS: usize = 500;
/// A value to convert may have this many digits.
const CONV_DIGITS: usize = 15;

/// The converter's choice and the number typed there (a dot, a minus in front; what Swap puts in may have an exponent).
#[derive(Clone, Debug, PartialEq)]
pub struct Conv {
    pub cat: usize,
    pub from: usize,
    pub to: usize,
    pub val: String,
}

pub struct Model {
    pub mode: Mode,
    pub toks: Vec<Tok>,
    /// The expression is a result just shown: a digit begins a new one, an operator goes on from it.
    pub fresh: bool,
    /// The last thing asked for could not be done: the display says so until the next key.
    pub err: bool,
    pub deg: bool,
    pub base: u32,
    pub bits: u32,
    pub mem: Option<Num>,
    pub hist: Vec<Entry>,
    pub conv: Conv,
    pub loc: Loc,
    /// What the expression comes to now, if it comes to anything.
    live: Option<Value>,
}

impl Model {
    pub fn new(loc: Loc) -> Self {
        Self {
            mode: Mode::Std,
            toks: Vec::new(),
            fresh: false,
            err: false,
            deg: true,
            base: 10,
            bits: 64,
            mem: None,
            hist: Vec::new(),
            conv: Conv { cat: 0, from: 1, to: 4, val: "1".into() },
            loc,
            live: None,
        }
    }

    fn prog(&self) -> bool {
        self.mode == Mode::Prog
    }

    /// The base and the width while the numbers are the programmer's.
    fn word(&self) -> Option<(u32, u32)> {
        self.prog().then_some((self.base, self.bits))
    }

    fn eval(&self) -> Result<Value, Err> {
        if self.prog() {
            eval(&Word { bits: self.bits, base: self.base }, &self.toks).map(Value::Int)
        } else {
            eval(&Real { deg: self.deg }, &self.toks).map(Value::Real)
        }
    }

    /// Something was changed: the error is gone, the value is worked out anew.
    fn changed(&mut self) {
        self.err = false;
        self.live = if self.toks.is_empty() { None } else { self.eval().ok() };
    }

    /// `v` as the display shows it.
    fn show(&self, v: Value) -> String {
        match (v, self.word()) {
            (Value::Int(i), Some((base, bits))) => fmt_int(i, base, bits, &self.loc),
            _ => fmt(v.real(), 15, &self.loc),
        }
    }

    /// `v` as a piece of an expression of this mode; None when the programmer's word cannot hold it.
    fn token(&self, v: Value) -> Option<Tok> {
        match (v, self.prog()) {
            (_, false) => Some(Tok::Val(v.real())),
            (Value::Int(i), true) => Some(Tok::Int(prog::wrap(i, self.bits))),
            (Value::Real(n), true) => n.to_i64().map(|i| Tok::Int(prog::wrap(i, self.bits))),
        }
    }

    // -----------------------------------------------------------------------------------------------------------------
    // the display

    pub fn parts(&self) -> Vec<Part> {
        if self.toks.is_empty() {
            return vec![Part { text: "0".into(), op: false }];
        }
        locale::parts(&self.toks, &self.loc, self.word())
    }

    /// The line under it: what an unfinished expression comes to so far.
    pub fn sub(&self) -> String {
        match self.live {
            Some(v) if !self.fresh && self.toks.len() > 1 => format!("= {}", self.show(v)),
            _ => String::new(),
        }
    }

    /// The value in the four bases of the programmer's mode.
    pub fn in_base(&self, base: u32) -> String {
        let v = match self.live {
            Some(Value::Int(v)) => v,
            _ => 0,
        };
        fmt_int(v, base, self.bits, &self.loc)
    }

    // -----------------------------------------------------------------------------------------------------------------
    // the keys

    /// How many pieces at the end of the expression are the number being typed.
    fn run(&self) -> usize {
        self.toks.iter().rev().take_while(|t| matches!(t, Tok::Digit(_) | Tok::Dot)).count()
    }

    /// Every typed number fits the word.
    fn all_fit(&self, toks: &[Tok]) -> bool {
        let mut i = 0;
        while i < toks.len() {
            let n = toks[i..].iter().take_while(|t| matches!(t, Tok::Digit(_) | Tok::Dot)).count();
            if n > 0 && !typed(&toks[i..i + n]).is_some_and(|s| prog::fits(&s, self.base, self.bits, i > 0 && toks[i - 1] == Tok::Op(Op::Sub))) {
                return false;
            }
            i += n.max(1);
        }
        true
    }

    pub fn put(&mut self, t: Tok) {
        if self.fresh && !matches!(t, Tok::Op(_) | Tok::Percent | Tok::Fact | Tok::Close) {
            self.toks.clear();
        }
        self.fresh = false;
        if self.toks.len() < MAX_TOKS {
            self.place(t);
        }
        self.changed();
    }

    fn place(&mut self, t: Tok) {
        match t {
            Tok::Digit(_) | Tok::Dot => {
                // a number not typed (a result, the memory) is not gone on with but replaced
                if matches!(self.toks.last(), Some(Tok::Val(_) | Tok::Int(_))) {
                    self.toks.pop();
                }
                let run = self.toks[self.toks.len() - self.run()..].to_vec();
                if t == Tok::Dot && (self.prog() || run.contains(&t)) || !self.prog() && run.len() >= MAX_DIGITS {
                    return;
                }
                if t != Tok::Dot && run == [Tok::Digit(0)] {
                    self.toks.pop(); // no 007
                }
                self.toks.push(t);
                if self.prog() && !self.all_fit(&self.toks) {
                    self.toks.pop();
                }
            }
            Tok::Val(_) | Tok::Int(_) => {
                while self.toks.last().is_some_and(|t| t.numeric()) {
                    self.toks.pop();
                }
                self.toks.push(t);
            }
            Tok::Op(Op::Sub) => {
                // a sign is enough once
                let n = self.toks.len();
                if !(self.toks.last() == Some(&t) && (n == 1 || self.toks[n - 2].opens())) {
                    self.toks.push(t);
                }
            }
            Tok::Op(_) => {
                // another operator takes the place of the last one, and nothing at all before it is a zero
                while matches!(self.toks.last(), Some(Tok::Op(_))) {
                    self.toks.pop();
                }
                if self.toks.is_empty() {
                    self.toks.push(Tok::Digit(0));
                }
                self.toks.push(t);
            }
            _ => self.toks.push(t),
        }
    }

    pub fn back(&mut self) {
        if self.mode == Mode::Conv {
            let v = &mut self.conv.val;
            v.pop();
            if v.is_empty() || v == "-" || v.contains('e') {
                *v = "0".into();
            }
            return;
        }
        if self.fresh {
            self.toks.clear();
        }
        self.fresh = false;
        self.toks.pop();
        self.changed();
    }

    pub fn clear(&mut self) {
        if self.mode == Mode::Conv {
            self.conv.val = "0".into();
            return;
        }
        self.toks.clear();
        self.fresh = false;
        self.changed();
    }

    /// The sign of the whole expression: a number just gets a minus, anything longer a minus and brackets; a second time takes them away.
    pub fn negate(&mut self) {
        let minus = Tok::Op(Op::Sub);
        self.fresh = false;
        self.toks = match &self.toks[..] {
            [] => vec![minus],
            [Tok::Val(v)] => vec![Tok::Val(v.neg())],
            [Tok::Int(v)] => vec![Tok::Int(prog::wrap(v.wrapping_neg(), self.bits))],
            [m, rest @ ..] if *m == minus && rest.iter().all(|t| t.numeric()) => rest.to_vec(),
            [m, Tok::Open, inner @ .., Tok::Close] if *m == minus && balanced(inner) => inner.to_vec(),
            all if all.iter().all(|t| t.numeric()) => [&[minus], all].concat(),
            all => [&[minus, Tok::Open], all, &[Tok::Close]].concat(),
        };
        self.changed();
    }

    pub fn reciprocal(&mut self) {
        let mut t = vec![Tok::Digit(1), Tok::Op(Op::Div), Tok::Open];
        if !self.toks.is_empty() {
            t.append(&mut self.toks);
            t.push(Tok::Close);
        }
        self.toks = t;
        self.fresh = false;
        self.changed();
    }

    /// `=`: true when there is a new line of the history.
    pub fn equals(&mut self) -> bool {
        if self.toks.is_empty() || self.fresh {
            return false;
        }
        let Ok(v) = self.eval() else {
            self.err = true;
            return false;
        };
        let e = Entry { expr: locale::line(&self.parts()), text: self.show(v), value: v };
        history::push(&mut self.hist, e);
        self.result(v);
        true
    }

    fn result(&mut self, v: Value) {
        match self.token(v) {
            Some(t) => {
                self.toks = vec![t];
                self.fresh = true;
                self.changed();
            }
            None => self.err = true,
        }
    }

    /// The result of line `i` of the history comes back into the display.
    pub fn reuse(&mut self, i: usize) {
        if let Some(v) = self.hist.get(i).map(|e| e.value) {
            self.result(v);
        }
    }

    // -----------------------------------------------------------------------------------------------------------------
    // modes, the word, the base

    pub fn set_mode(&mut self, m: Mode) {
        if m != self.mode {
            self.mode = m;
            self.base = 10;
            self.clear_calc();
        }
    }

    fn clear_calc(&mut self) {
        self.toks.clear();
        self.fresh = false;
        self.changed();
    }

    pub fn set_deg(&mut self, deg: bool) {
        self.deg = deg;
        self.changed();
    }

    /// Another base: the expression becomes its value there, as its digits mean something else now.
    pub fn set_base(&mut self, base: u32) {
        if base == self.base {
            return;
        }
        let v = self.live;
        self.clear_calc();
        self.base = base;
        if let Some(v) = v {
            self.result(v);
        }
    }

    /// Another word: an expression whose numbers no longer fit becomes its value, cut to the word.
    pub fn set_bits(&mut self, bits: u32) {
        self.bits = bits;
        if self.all_fit(&self.toks) {
            for t in &mut self.toks {
                if let Tok::Int(v) = t {
                    *v = prog::wrap(*v, bits);
                }
            }
            self.changed();
        } else {
            match self.live {
                Some(v) => self.result(v),
                None => self.clear_calc(),
            }
        }
    }

    // -----------------------------------------------------------------------------------------------------------------
    // the memory

    /// Adds the display to the memory, or takes it away. A display with nothing in it is a zero; one that does not come to anything is an error.
    pub fn mem_add(&mut self, minus: bool) {
        let v = if self.toks.is_empty() { Some(Num::ZERO) } else { self.live.map(Value::real) };
        let m = self.mem.unwrap_or(Num::ZERO);
        match v.and_then(|v| if minus { m.sub(v) } else { m.add(v) }.check().ok()) {
            Some(r) => self.mem = Some(r),
            None => self.err = true,
        }
    }

    pub fn recall(&mut self) {
        let Some(m) = self.mem else { return };
        match self.token(Value::Real(m)) {
            Some(t) => self.put(t),
            None => self.err = true,
        }
    }

    pub fn mem_text(&self) -> Option<String> {
        self.mem.map(|m| fmt(m, 15, &self.loc))
    }

    // -----------------------------------------------------------------------------------------------------------------
    // the clipboard

    /// What Copy puts there: the value shown, without grouping unless asked for; None when there is no value.
    pub fn copy(&self, grouped: bool) -> Option<String> {
        if self.mode == Mode::Conv {
            let v = self.converted(self.conv.to)?;
            let k = units::digits(v);
            return Some(if grouped { fmt(v, k, &self.loc).replace('−', "-") } else { locale::bare(v, k, &self.loc) });
        }
        if self.toks.is_empty() {
            return Some("0".into());
        }
        let v = self.live?;
        Some(match (v, self.word()) {
            _ if grouped => self.show(v).replace('−', "-"),
            (Value::Int(i), Some((base, bits))) => prog::text(i, base, bits),
            _ => locale::bare(v.real(), 15, &self.loc),
        })
    }

    /// A number or a whole expression goes in as if it had been typed; anything else is an error and changes nothing.
    pub fn paste(&mut self, s: &str) {
        let toks = if s.len() > 4096 { None } else { locale::read(s, &self.loc, self.prog().then_some(self.base)) };
        let Some(toks) = toks.filter(|t| !t.is_empty() && t.len() <= MAX_TOKS) else {
            self.err = true;
            return;
        };
        if self.mode == Mode::Conv {
            let (neg, num) = toks.strip_prefix(&[Tok::Op(Op::Sub)]).map_or((false, &toks[..]), |r| (true, r));
            let v = match num {
                [Tok::Val(v)] => Some(locale::bare(*v, CONV_DIGITS, &Loc::mockup()).replace(',', ".")),
                _ => typed(num).filter(|s| Num::parse(s).is_some() && s.len() - usize::from(s.contains('.')) <= CONV_DIGITS),
            };
            if let Some(v) = v.filter(|_| !neg || self.conv.cat == TEMP) {
                self.conv.val = if neg { format!("-{v}") } else { v };
            }
            return;
        }
        let mut all = if self.fresh && !matches!(toks[0], Tok::Op(o) if o != Op::Sub) { Vec::new() } else { self.toks.clone() };
        if toks[0].numeric() {
            while all.last().is_some_and(|t| t.numeric()) {
                all.pop();
            }
        }
        all.extend(toks);
        if all.len() > MAX_TOKS || (self.prog() && !self.all_fit(&all)) {
            self.err = true;
            return;
        }
        self.toks = all;
        self.fresh = false;
        self.changed();
    }

    // -----------------------------------------------------------------------------------------------------------------
    // the converter

    /// A digit, or the decimal sign (None), at the end of the value.
    pub fn conv_put(&mut self, d: Option<u8>) {
        let v = &mut self.conv.val;
        if v.contains('e') {
            *v = "0".into();
        }
        match d {
            None if !v.contains('.') => v.push('.'),
            Some(d) if v.bytes().filter(u8::is_ascii_digit).count() < CONV_DIGITS || v == "0" => {
                if v == "0" || v == "-0" {
                    v.pop();
                }
                v.push(char::from(b'0' + d));
            }
            _ => {}
        }
    }

    pub fn conv_negate(&mut self) {
        let v = &mut self.conv.val;
        match v.strip_prefix('-') {
            Some(r) => *v = r.into(),
            None if self.conv.cat == TEMP => v.insert(0, '-'),
            None => {}
        }
    }

    pub fn set_category(&mut self, cat: usize) {
        if cat == self.conv.cat {
            return;
        }
        self.conv = Conv { cat, from: 0, to: 1, val: std::mem::take(&mut self.conv.val) };
        if cat != TEMP {
            self.conv.val = self.conv.val.trim_start_matches('-').into();
        }
    }

    /// The units change places, and the value is what it was converted to.
    pub fn swap(&mut self) {
        if let Some(v) = self.converted(self.conv.to) {
            let plain = Loc { dec: '.', ..self.loc.clone() };
            self.conv.val = locale::bare(v, units::digits(v), &plain);
        }
        std::mem::swap(&mut self.conv.from, &mut self.conv.to);
    }

    /// The value in unit `to` of the category.
    pub fn converted(&self, to: usize) -> Option<Num> {
        units::convert(Num::parse(&self.conv.val)?, self.conv.cat, self.conv.from, to).ok()
    }

    pub fn conv_text(&self, to: usize) -> String {
        self.converted(to).map_or_else(|| "—".into(), |v| fmt(v, units::digits(v), &self.loc))
    }

    /// The typed value as it is shown.
    pub fn conv_typed(&self) -> String {
        let v = &self.conv.val;
        if v.contains('e') {
            return Num::parse(v).map_or_else(String::new, |n| fmt(n, CONV_DIGITS, &self.loc));
        }
        match v.strip_prefix('-') {
            Some(d) => format!("−{}", fmt_typed(d, 10, &self.loc)),
            None => fmt_typed(v, 10, &self.loc),
        }
    }

    /// Up to three other units of the category, under the two chosen.
    pub fn also(&self) -> Vec<usize> {
        (0..CATEGORIES[self.conv.cat].units.len()).filter(|&u| u != self.conv.from && u != self.conv.to).take(3).collect()
    }
}

/// The brackets in `t` are its own: none of them closes one before it.
fn balanced(t: &[Tok]) -> bool {
    let mut n = 0;
    for t in t {
        match t {
            Tok::Open | Tok::Fun(_) => n += 1,
            Tok::Close => n -= 1,
            _ => {}
        }
        if n < 0 {
            return false;
        }
    }
    n == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> Model {
        Model::new(Loc::of(",", " "))
    }

    /// Types `s` a character at a time; `=` and `<` (Backspace) are keys.
    fn typing(m: &mut Model, s: &str) {
        for c in s.chars() {
            match c {
                '=' => {
                    m.equals();
                }
                '<' => m.back(),
                _ => locale::read(&c.to_string(), &m.loc, m.prog().then_some(m.base)).unwrap().into_iter().for_each(|t| m.put(t)),
            }
        }
    }

    fn shown(m: &Model) -> String {
        locale::line(&m.parts())
    }

    #[test]
    fn typing_shows_the_expression_and_its_value() {
        let mut m = model();
        assert_eq!((shown(&m), m.sub()), ("0".into(), String::new()));
        typing(&mut m, "1280*0.2");
        assert_eq!((shown(&m), m.sub()), ("1 280 × 0,2".into(), "= 256".into()));
        typing(&mut m, "=");
        assert_eq!((shown(&m), m.sub(), m.fresh), ("256".into(), String::new(), true));
        assert_eq!((m.hist[0].expr.as_str(), m.hist[0].text.as_str()), ("1 280 × 0,2", "256"));
        // an operator goes on from the result, a digit begins anew
        typing(&mut m, "+4=");
        assert_eq!(shown(&m), "260");
        typing(&mut m, "7");
        assert_eq!(shown(&m), "7");
        typing(&mut m, "<<<");
        assert_eq!(shown(&m), "0");
    }

    #[test]
    fn a_result_keeps_all_its_digits() {
        let mut m = model();
        typing(&mut m, "1/3=*3=");
        assert_eq!(shown(&m), "1");
        typing(&mut m, "2/3=");
        m.reuse(0);
        typing(&mut m, "*3-2=");
        assert_eq!(shown(&m), "0");
    }

    #[test]
    fn slips_of_the_finger() {
        for (keys, want) in [("5+*3", "5 × 3"), ("5*-3", "5 × −3"), ("5*-+3", "5 + 3"), ("*5", "0 × 5"), ("007", "7"), ("0.50", "0,50"), ("1..5", "1,5"), ("--5", "−5"), ("-*5", "0 × 5"), ("2--3", "2 − −3")] {
            let mut m = model();
            typing(&mut m, keys);
            assert_eq!(shown(&m), want, "{keys}");
        }
        let mut m = model();
        typing(&mut m, &"9".repeat(40));
        assert_eq!(m.toks.len(), 32);
    }

    #[test]
    fn what_cannot_be_worked_out_says_so_until_the_next_key() {
        let mut m = model();
        typing(&mut m, "48/0=");
        assert!(m.err && m.hist.is_empty() && shown(&m) == "48 ÷ 0" && m.sub().is_empty());
        typing(&mut m, "<2");
        assert!(!m.err && m.sub() == "= 24");
    }

    #[test]
    fn the_sign_key_turns_the_whole_expression() {
        let mut m = model();
        typing(&mut m, "5");
        m.negate();
        assert_eq!(shown(&m), "−5");
        typing(&mut m, "+3");
        m.negate();
        assert_eq!((shown(&m), m.sub()), ("−(−5 + 3)".into(), "= 2".into()));
        m.negate();
        assert_eq!(shown(&m), "−5 + 3");
        typing(&mut m, "=");
        m.negate();
        assert_eq!(shown(&m), "2");
        // the first minus belongs to the first bracket only
        m.clear();
        typing(&mut m, "-(1)+(2)");
        m.negate();
        assert_eq!((shown(&m), m.sub()), ("−(−(1) + (2))".into(), "= −1".into()));
        m.clear();
        m.reciprocal();
        typing(&mut m, "8=");
        assert_eq!(shown(&m), "0,125");
    }

    #[test]
    fn the_memory() {
        let mut m = model();
        typing(&mut m, "64");
        m.mem_add(false);
        m.mem_add(false);
        assert_eq!(m.mem_text().as_deref(), Some("128"));
        typing(&mut m, "+1");
        m.recall();
        assert_eq!((shown(&m), m.sub()), ("64 + 128".into(), "= 192".into()), "the number being typed is replaced");
        m.mem_add(true);
        assert_eq!(m.mem_text().as_deref(), Some("−64"));
        typing(&mut m, "/0");
        m.mem_add(false);
        assert!(m.err && m.mem_text().as_deref() == Some("−64"));
    }

    #[test]
    fn the_programmers_mode() {
        let mut m = model();
        m.set_mode(Mode::Prog);
        m.set_base(16);
        m.paste("FF and 3C");
        assert_eq!((shown(&m), m.sub()), ("FF and 3C".into(), "= 3C".into()));
        assert_eq!((m.in_base(16), m.in_base(10), m.in_base(8), m.in_base(2)), ("3C".into(), "60".into(), "74".into(), "11 1100".into()));
        m.set_base(10);
        assert_eq!((shown(&m), m.fresh), ("60".into(), true));
        // a digit that does not fit the word does not go in
        m.set_bits(8);
        m.clear();
        typing(&mut m, "1279");
        assert_eq!(shown(&m), "127");
        m.clear();
        typing(&mut m, "-128");
        assert_eq!((shown(&m), m.in_base(16)), ("−128".into(), "80".into()));
        // the word gets smaller under an expression: it becomes its value
        m.set_bits(64);
        m.clear();
        typing(&mut m, "300+1");
        m.set_bits(8);
        assert_eq!((shown(&m), m.in_base(2)), ("45".into(), "10 1101".into()));
        // a result of the other modes comes in without its fraction, and back exactly
        m.set_mode(Mode::Std);
        typing(&mut m, "7/2=");
        m.set_mode(Mode::Prog);
        m.set_bits(64);
        m.reuse(0);
        assert_eq!(shown(&m), "3");
        m.mem = Some(Num::parse("1e30").unwrap());
        m.recall();
        assert!(m.err);
    }

    #[test]
    fn the_clipboard_both_ways() {
        let mut m = model();
        m.paste("1,234.56");
        assert_eq!((shown(&m), m.copy(false).unwrap(), m.copy(true).unwrap()), ("1 234,56".into(), "1234,56".into(), "1 234,56".into()));
        typing(&mut m, "*-1=");
        assert_eq!(m.copy(false).as_deref(), Some("-1234,56"));
        m.paste("2+2");
        assert_eq!(shown(&m), "2 + 2");
        m.paste("hello");
        assert!(m.err && shown(&m) == "2 + 2");
        typing(&mut m, "+");
        assert_eq!(m.copy(false), None);
        m.set_mode(Mode::Conv);
        m.paste("1 000,5");
        assert_eq!(m.conv_typed(), "1 000,5");
        m.paste("-5");
        assert_eq!(m.conv_typed(), "1 000,5", "no length is below zero");
    }

    #[test]
    fn the_converter() {
        let mut m = model();
        m.set_mode(Mode::Conv);
        m.conv.val = "42.195".into();
        assert_eq!((m.conv_typed(), m.conv_text(4)), ("42,195".into(), "26,21875746".into()));
        assert_eq!(m.also(), [0, 2, 3]);
        m.swap();
        assert_eq!((m.conv.from, m.conv.to, m.conv_typed(), m.conv_text(1)), (4, 1, "26,21875746".into(), "42,19500001".into()));
        m.clear();
        m.conv_put(Some(5));
        m.conv_put(None);
        m.conv_put(None);
        m.conv_put(Some(2));
        assert_eq!(m.conv_typed(), "5,2");
        m.conv_negate();
        assert_eq!(m.conv_typed(), "5,2");
        m.set_category(TEMP);
        m.conv_negate();
        assert_eq!((m.conv_typed(), m.conv_text(1)), ("−5,2".into(), "22,64".into()));
        m.set_category(2);
        assert_eq!((m.conv_typed(), m.conv.from, m.conv.to), ("5,2".into(), 0, 1));
        for _ in 0..4 {
            m.back();
        }
        assert_eq!(m.conv_typed(), "0");
        // a value too small to be written out comes back with its exponent and is replaced by the next digit
        m.conv = Conv { cat: 2, from: 0, to: 4, val: "1".into() };
        m.swap();
        assert_eq!(m.conv_typed(), "9,094947018e-13");
        m.conv_put(Some(3));
        assert_eq!(m.conv_typed(), "3");
    }
}
