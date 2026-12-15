//! The keys of every mode, in the order the design draws them: what stands on them, what they are called, how they look and what they do.
use crate::expr::{Fun, Op, Tok};
use crate::model::{Mode, Model};
use crate::texts;
use crate::units::TEMP;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    Put(Tok),
    Put2(Tok, Tok),
    Clear,
    Back,
    Negate,
    Reciprocal,
    Equals,
    /// A digit of the converter's value; None is the decimal sign.
    Conv(Option<u8>),
}

/// The classes of the design's `.ky`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Digit,
    /// An operator, in the accent.
    Op,
    /// C, the sign, the percent.
    Tool,
    /// C: a tool in red.
    Clear,
    /// The flat row over the digits.
    Flat,
    /// The outlined block at the left of the scientific and programmer's modes.
    Side,
    Equals,
}

pub struct Key {
    pub label: String,
    /// What it is called (the hint); empty when the label says it.
    pub name: &'static str,
    pub look: Look,
    pub act: Do,
    pub on: bool,
    pub wide: bool,
}

fn key(label: impl Into<String>, name: &'static str, look: Look, act: Do) -> Key {
    Key { label: label.into(), name, look, act, on: true, wide: false }
}

fn op(o: Op, look: Look) -> Key {
    key(o.text(), texts::op(o), look, Do::Put(Tok::Op(o)))
}

fn digit(m: &Model, d: u8, look: Look) -> Key {
    Key { on: u32::from(d) < m.base, ..key(format!("{d:X}"), "", look, Do::Put(Tok::Digit(d))) }
}

/// The row of four over the digits.
pub fn flat(m: &Model) -> Vec<Key> {
    let (open, close) = (key("(", "", Look::Flat, Do::Put(Tok::Open)), key(")", "", Look::Flat, Do::Put(Tok::Close)));
    if m.mode == Mode::Prog {
        vec![open, close, op(Op::Shl, Look::Flat), op(Op::Shr, Look::Flat)]
    } else {
        vec![key("√", texts::root(), Look::Flat, Do::Put(Tok::Root)), Key { label: "xʸ".into(), ..op(Op::Pow, Look::Flat) }, open, close]
    }
}

/// The digits and the operators, four in a row.
pub fn main(m: &Model) -> Vec<Key> {
    let prog = m.mode == Mode::Prog;
    let d = |n| digit(m, n, Look::Digit);
    vec![
        key("C", texts::clear(), Look::Clear, Do::Clear),
        key("±", texts::sign(), Look::Tool, Do::Negate),
        if prog { op(Op::Mod, Look::Tool) } else { key("%", texts::percent(), Look::Tool, Do::Put(Tok::Percent)) },
        op(Op::Div, Look::Op),
        d(7),
        d(8),
        d(9),
        op(Op::Mul, Look::Op),
        d(4),
        d(5),
        d(6),
        op(Op::Sub, Look::Op),
        d(1),
        d(2),
        d(3),
        op(Op::Add, Look::Op),
        Key { wide: true, ..d(0) },
        Key { on: !prog, ..key(m.loc.dec, texts::point(), Look::Digit, Do::Put(Tok::Dot)) },
        key("=", texts::equals(), Look::Equals, Do::Equals),
    ]
}

/// The block at the left, three in a row.
pub fn side(m: &Model) -> Vec<Key> {
    let k = |label: &str, name, act| key(label, name, Look::Side, act);
    let f = |f: Fun| k(f.text(), "", Do::Put(Tok::Fun(f)));
    match m.mode {
        Mode::Sci => vec![
            k("x²", texts::square(), Do::Put2(Tok::Op(Op::Pow), Tok::Digit(2))),
            k("1/x", texts::reciprocal(), Do::Reciprocal),
            k("|x|", texts::absolute(), Do::Put(Tok::Fun(Fun::Abs))),
            f(Fun::Sin),
            f(Fun::Cos),
            f(Fun::Tan),
            f(Fun::Asin),
            f(Fun::Acos),
            f(Fun::Atan),
            f(Fun::Ln),
            f(Fun::Log),
            f(Fun::Exp),
            k("π", "", Do::Put(Tok::Pi)),
            k("e", "", Do::Put(Tok::E)),
            k("n!", texts::factorial(), Do::Put(Tok::Fact)),
        ],
        Mode::Prog => {
            let mut v: Vec<Key> = (10..16).map(|d| digit(m, d, Look::Side)).collect();
            v.extend([Op::And, Op::Or, Op::Xor, Op::Nand, Op::Nor, Op::Xnor].map(|o| op(o, Look::Side)));
            v.push(k("~", texts::not(), Do::Put(Tok::Not)));
            v.push(k("00", "", Do::Put2(Tok::Digit(0), Tok::Digit(0))));
            v.push(Key { on: m.base == 16, ..k("FF", "", Do::Put2(Tok::Digit(15), Tok::Digit(15))) });
            v
        }
        _ => Vec::new(),
    }
}

/// The converter's keys, four in a row; the last place stays empty.
pub fn conv(m: &Model) -> Vec<Key> {
    let d = |n: u8| key(n.to_string(), "", Look::Digit, Do::Conv(Some(n)));
    vec![
        d(7),
        d(8),
        d(9),
        key("⌫", texts::backspace(), Look::Tool, Do::Back),
        d(4),
        d(5),
        d(6),
        key("C", texts::clear(), Look::Clear, Do::Clear),
        d(1),
        d(2),
        d(3),
        Key { on: m.conv.cat == TEMP, ..key("±", texts::sign(), Look::Tool, Do::Negate) },
        Key { wide: true, ..d(0) },
        key(m.loc.dec, texts::point(), Look::Digit, Do::Conv(None)),
    ]
}
