//! The states the design shows ("Preview states" of Calculator.dc.html), for the renders: nothing of the user is read, nothing is written.
use super::*;
use crate::history::{Entry, Value};
use crate::locale::{Loc, read};
use crate::model::Conv;
use crate::num::Num;
use crate::units::TEMP;

pub const STATES: [&str; 21] = [
    "std", "after-equals", "error", "long", "empty", "sci", "prog", "conv", "conv-data", "conv-temp", "conv-units", "conv-categories", "history", "history-empty", "no-history", "memory", "memory-menu",
    // not in the mockup: the ends of what the display can hold
    "longest", "huge", "prog-negative", "display-menu",
];

/// The mode a state is drawn in (and with it the width of its window).
pub fn mode_of(state: &str) -> Mode {
    match state {
        "sci" => Mode::Sci,
        s if s.starts_with("prog") => Mode::Prog,
        s if s.starts_with("conv") => Mode::Conv,
        _ => Mode::Std,
    }
}

fn entry(expr: &str, loc: &Loc) -> Entry {
    let mut m = Model::new(loc.clone());
    m.toks = read(expr, &Loc { dec: '.', ..loc.clone() }, None).unwrap_or_default();
    m.equals();
    m.hist.pop().unwrap_or(Entry { expr: String::new(), text: String::new(), value: Value::Real(Num::ZERO) })
}

pub fn demo(state: &str) -> Box<dyn App> {
    let loc = Loc::mockup();
    let mut m = Model::new(loc.clone());
    m.set_mode(mode_of(state));
    let dot = Loc { dec: '.', ..loc.clone() };
    if !matches!(state, "history-empty" | "no-history") {
        m.hist = ["1280*0.2", "√(2)*100", "(48210-12400)/3"].map(|e| entry(e, &loc)).into();
    }
    let typed = match state {
        "error" => "48/0",
        "long" => "(48210-12400)/3+1280*0.2-99.5",
        "longest" => "(48210-12400)/3+1280*0.2-99.5+sin(30)*(1200300.25-77)/1234567.891+√(2)*100-12",
        "huge" => "170!/3",
        "empty" => "",
        "sci" => "sin(30)+√2",
        "prog" | "prog-negative" => "",
        _ => "1280*0.2",
    };
    for t in read(typed, &dot, None).unwrap_or_default() {
        m.put(t);
    }
    if matches!(state, "after-equals" | "huge") {
        m.equals();
        if state == "after-equals" {
            m.hist.remove(0);
        }
    }
    m.err = state == "error";
    if m.mode == Mode::Prog {
        m.set_base(16);
        m.paste(if state == "prog" { "FF and 3C" } else { "0 - 2" });
    }
    if matches!(state, "memory" | "memory-menu") {
        m.mem = Some(Num::small(128));
    }
    let conv = |cat, from, to, val: &str| Conv { cat, from, to, val: val.into() };
    m.conv = match state {
        "conv-data" => conv(2, 3, 2, "1.5"),
        "conv-temp" => conv(TEMP, 0, 1, "-12"),
        _ => conv(0, 1, 4, "42.195"),
    };
    let mut v = View::new(m, None);
    v.hist_on = matches!(state, "history" | "history-empty");
    v.clicks = match state {
        "memory-menu" => vec![ID_MEM],
        "conv-units" => vec![ID_FROM],
        "conv-categories" => vec![ID_CAT],
        _ => Vec::new(),
    };
    Box::new(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_has_the_window_of_its_mode() {
        for s in STATES {
            assert_eq!(demo(s).fixed_size(), Some((width(mode_of(s)), HEIGHT)), "{s}");
        }
    }
}