//! The calculations done: the last 30, the newest first. A line keeps the text as it was shown (its grouping, its base) and the value with all its digits,
//! so a result taken back is not the rounded one.
use crate::num::Num;

pub const LIMIT: usize = 30;

/// What an expression came to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    Real(Num),
    /// Of the programmer's mode.
    Int(i64),
}

impl Value {
    pub fn real(self) -> Num {
        match self {
            Value::Real(v) => v,
            Value::Int(v) => Num::from_i64(v),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub expr: String,
    pub text: String,
    pub value: Value,
}

pub fn push(list: &mut Vec<Entry>, e: Entry) {
    list.insert(0, e);
    list.truncate(LIMIT);
}

/// The entry as a line of the settings file: tabs between the value, the result's text and the expression.
pub fn format(e: &Entry) -> String {
    let v = match e.value {
        Value::Real(v) => v.full(),
        Value::Int(v) => format!("i{v}"),
    };
    format!("{v}\t{}\t{}", e.text, e.expr)
}

/// A line that cannot be read is no entry.
pub fn parse(s: &str) -> Option<Entry> {
    let mut c = s.splitn(3, '\t');
    let v = c.next()?;
    let value = match v.strip_prefix('i') {
        Some(i) => Value::Int(i.parse().ok()?),
        None => Value::Real(Num::parse(v)?.check().ok()?),
    };
    Some(Entry { value, text: c.next().filter(|t| !t.is_empty())?.into(), expr: c.next()?.into() })
}
