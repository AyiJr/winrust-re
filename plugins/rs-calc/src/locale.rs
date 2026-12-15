//! Numbers as text: the user's decimal sign and digit grouping (Windows' settings), how a value and a row of tokens are shown, and how a pasted text is read.
//!
//! Showing: 15 significant digits, rounded. A value is written out in full from 0.000001 up to 21 digits, but only while what stands there is true:
//! from 10^15 on a whole number shows every digit it has, and one with a fraction gets an exponent, never zeros in place of digits.
//!
//! Reading `1,234`: with both signs in a number the later one is the decimal sign; a sign that comes more than once, or stands beside spaces, is what
//! the rest says it is; a single sign followed by exactly three digits (and one to three before, not a 0) is ambiguous: it is the
//! user's grouping sign if it is that, else the decimal one. So `1,234` is 1234 on an English Windows and 1.234 on a Russian one.
use crate::expr::{FUNS, OPS, Op, Tok, typed};
use crate::num::Num;
use crate::prog;

/// A number typed by hand may have this many digits.
pub const MAX_DIGITS: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub struct Loc {
    pub dec: char,
    pub sep: String,
    /// The sizes of the groups from the right (`LOCALE_SGROUPING`): 3, or 3 and 2 in India; `repeat`: the last one goes on.
    pub sizes: Vec<usize>,
    pub repeat: bool,
}

impl Loc {
    fn new(dec: &str, sep: &str, grouping: &str) -> Loc {
        let mut sizes: Vec<usize> = grouping.split(';').filter_map(|s| s.trim().parse().ok()).collect();
        let repeat = sizes.last() == Some(&0);
        sizes.retain(|&n| n > 0);
        Loc { dec: dec.chars().next().unwrap_or('.'), sep: sep.into(), sizes, repeat }
    }

    /// What the mockup shows: groups with a space between, a dot (a comma in Russian and Portuguese).
    pub fn mockup() -> Loc {
        Loc::new(if dot!() { "." } else { "," }, " ", "3;0")
    }

    /// A dot and no groups.
    #[cfg(test)]
    pub fn plain() -> Loc {
        Loc::new(".", "", "0")
    }

    #[cfg(test)]
    pub fn of(dec: &str, sep: &str) -> Loc {
        Loc::new(dec, sep, "3;0")
    }

    /// What the user chose in Windows' regional settings.
    pub fn system() -> Loc {
        use windows_sys::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SDECIMAL, LOCALE_SGROUPING, LOCALE_STHOUSAND};
        let ask = |what: u32| {
            let mut b = [0u16; 16];
            // SAFETY: a query for the user's own locale (no name) into a local buffer whose length is told.
            let n = unsafe { GetLocaleInfoEx(std::ptr::null(), what, b.as_mut_ptr(), b.len() as i32) };
            (n > 0).then(|| winrust_common::from_wide(&b))
        };
        match (ask(LOCALE_SDECIMAL), ask(LOCALE_STHOUSAND), ask(LOCALE_SGROUPING)) {
            (Some(d), Some(s), Some(g)) if !d.is_empty() => Loc::new(&d, &s, &g),
            _ => Loc::mockup(),
        }
    }

    fn group(&self, digits: &str) -> String {
        let mut sizes = self.sizes.clone();
        if self.repeat {
            let last = sizes.last().copied().unwrap_or(0);
            sizes.resize(digits.len().max(1), last);
        }
        group(digits, &sizes, &self.sep)
    }
}

/// `digits` cut from the right into groups of `sizes`, `sep` between them; what is left stays whole.
fn group(digits: &str, sizes: &[usize], sep: &str) -> String {
    let mut parts = Vec::new();
    let mut rest = digits;
    for &n in sizes {
        if n == 0 || rest.len() <= n {
            break;
        }
        let (a, b) = rest.split_at(rest.len() - n);
        parts.push(b);
        rest = a;
    }
    parts.push(rest);
    parts.reverse();
    parts.join(sep)
}

/// Digits of `base` in groups: the user's for decimal ones, fours for hexadecimal and binary, threes for octal.
fn group_base(digits: &str, base: u32, loc: &Loc) -> String {
    match base {
        10 => loc.group(digits),
        b => {
            let n = if b == 8 { 3 } else { 4 };
            group(digits, &vec![n; digits.len() / n], " ")
        }
    }
}

/// A value for the screen, `k` significant digits.
pub fn fmt(v: Num, k: usize, loc: &Loc) -> String {
    write(v, k, loc, true).replace('-', "−").replace("e−", "e-")
}

/// A value for the clipboard: no grouping, an ordinary minus.
pub fn bare(v: Num, k: usize, loc: &Loc) -> String {
    write(v, k, loc, false)
}

fn write(v: Num, k: usize, loc: &Loc, grouped: bool) -> String {
    let (mut d, mut e) = v.digits(k);
    if (k as i32..21).contains(&e) && v.trunc() == v {
        (d, e) = v.digits(21);
    }
    let sign = if v.is_neg() { "-" } else { "" };
    let frac = |f: &str| if f.is_empty() { String::new() } else { format!("{}{f}", loc.dec) };
    // whole up to the digits known (the 45th and later ones are the rounding of the arithmetic)
    let exact = v.digits(45) == (d.clone(), e);
    if !(-6..21).contains(&e) || (e >= k as i32 && !exact) {
        return format!("{sign}{}{}e{e:+}", &d[..1], frac(&d[1..]));
    }
    let (whole, rest) = if e < 0 {
        ("0".to_string(), format!("{}{d}", "0".repeat((-e - 1) as usize)))
    } else {
        let n = e as usize + 1;
        (format!("{:0<n$}", &d[..d.len().min(n)]), d[d.len().min(n)..].to_string())
    };
    format!("{sign}{}{}", if grouped { loc.group(&whole) } else { whole }, frac(&rest))
}

/// A whole number of the programmer's mode for the screen.
pub fn fmt_int(v: i64, base: u32, bits: u32, loc: &Loc) -> String {
    let t = prog::text(v, base, bits);
    match t.strip_prefix('-') {
        Some(d) => format!("−{}", group_base(d, base, loc)),
        None => group_base(&t, base, loc),
    }
}

/// Digits as they were typed (`1280.`, `.5`, `FF`), grouped.
pub fn fmt_typed(s: &str, base: u32, loc: &Loc) -> String {
    match s.split_once('.') {
        Some((w, f)) => format!("{}{}{f}", loc.group(w), loc.dec),
        None => group_base(s, base, loc),
    }
}

/// A piece of the expression on the screen: an operator is drawn in the accent, with room round it.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub text: String,
    pub op: bool,
}

/// The expression as it is shown; `word` is the base and the width of the programmer's mode.
pub fn parts(toks: &[Tok], loc: &Loc, word: Option<(u32, u32)>) -> Vec<Part> {
    let (base, bits) = word.unwrap_or((10, 64));
    let mut out: Vec<Part> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        let binary = i > 0 && !toks[i - 1].opens();
        let mut n = 1;
        let text = match toks[i] {
            Tok::Digit(_) | Tok::Dot => {
                n = toks[i..].iter().take_while(|t| matches!(t, Tok::Digit(_) | Tok::Dot)).count();
                fmt_typed(&typed(&toks[i..i + n]).unwrap_or_default(), base, loc)
            }
            Tok::Val(v) => fmt(v, 15, loc),
            Tok::Int(v) => fmt_int(v, base, bits, loc),
            Tok::Op(o) if binary || o != Op::Sub => {
                out.push(Part { text: o.text().into(), op: true });
                i += 1;
                continue;
            }
            Tok::Op(o) => o.text().into(),
            Tok::Fun(f) => format!("{}(", f.text()),
            Tok::Open => "(".into(),
            Tok::Close => ")".into(),
            Tok::Root => "√".into(),
            Tok::Pi => "π".into(),
            Tok::E => "e".into(),
            Tok::Percent => "%".into(),
            Tok::Fact => "!".into(),
            Tok::Not => "~".into(),
        };
        match out.last_mut().filter(|p| !p.op) {
            Some(p) => p.text += &text,
            None => out.push(Part { text, op: false }),
        }
        i += n;
    }
    out
}

/// The same as one text (the history's lines).
pub fn line(parts: &[Part]) -> String {
    parts.iter().map(|p| if p.op { format!(" {} ", p.text) } else { p.text.clone() }).collect::<String>().trim().to_string()
}

// ---------------------------------------------------------------------------------------------------------------------
// reading

/// Whether `s` is digits in groups cut by `sep` (the last of three, the others of two or three).
fn grouped(s: &str, sep: char) -> bool {
    let p: Vec<&str> = s.split(sep).collect();
    !p[0].is_empty() && p[1..].iter().all(|g| matches!(g.len(), 2 | 3)) && p.last().is_some_and(|g| g.len() == 3)
}

/// The number `run` (digits, dots, commas, spaces, apostrophes) with a dot for its decimal sign and no grouping; see the rule at the top.
fn normal(run: &str, loc: &Loc) -> Option<String> {
    let spaced = |c: char| c.is_whitespace() || matches!(c, '\'' | '’');
    let apart = run.trim().contains(spaced);
    let s: String = run.chars().filter(|&c| !spaced(c)).collect();
    let dec = match (s.rfind('.'), s.rfind(',')) {
        (None, None) => return Some(s),
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => {
            let at = a.or(b)?;
            let sign = s[at..].chars().next()?;
            let (before, after) = (&s[..at], &s[at + 1..]);
            let ambiguous = after.len() == 3 && (1..=3).contains(&before.len()) && before != "0";
            if s.matches(sign).count() > 1 || (!apart && ambiguous && loc.sep.contains(sign)) { None } else { Some(at) }
        }
    };
    let (whole, frac) = dec.map_or((&s[..], ""), |at| (&s[..at], &s[at + 1..]));
    for sign in ['.', ','] {
        if whole.contains(sign) && !grouped(whole, sign) {
            return None;
        }
    }
    let whole = whole.replace(['.', ','], "");
    Some(if dec.is_some() { format!("{whole}.{frac}") } else { whole })
}

/// A text (pasted, or typed a character at a time) as tokens; `base`: the programmer's mode. None: there is something in it that is no arithmetic.
pub fn read(src: &str, loc: &Loc, base: Option<u32>) -> Option<Vec<Tok>> {
    let mut out = Vec::new();
    let mut s = src.trim();
    s = s.strip_suffix('=').unwrap_or(s);
    let words: Vec<(&str, Op)> = OPS.iter().filter(|o| o.bitwise() && base.is_some()).map(|o| (o.text(), *o)).collect();
    let word = |s: &str| words.iter().find(|(w, _)| s.get(..w.len()).is_some_and(|h| h.eq_ignore_ascii_case(w))).copied();
    let radix = base.unwrap_or(10);
    while let Some(c) = { s = s.trim_start(); s.chars().next() } {
        if let Some((w, op)) = word(s) {
            out.push(Tok::Op(op));
            s = &s[w.len()..];
            continue;
        }
        if c.is_digit(radix) || matches!(c, '.' | ',') {
            if radix == 16 && let Some(r) = s.strip_prefix("0x").or(s.strip_prefix("0X")) {
                s = r;
            }
            // the run goes on over a space or an apostrophe only to another digit, and never into a word (`and` begins with a digit)
            let mut end = 0;
            for (i, c) in s.char_indices() {
                if word(&s[i..]).is_some() {
                    break;
                }
                if c.is_digit(radix) || matches!(c, '.' | ',') {
                    end = i + 1;
                } else if !(c.is_whitespace() || matches!(c, '\'' | '’')) {
                    break;
                }
            }
            let t = normal(&s[..end], loc)?;
            s = &s[end..];
            if base.is_some() {
                if t.contains('.') || u64::from_str_radix(&t, radix).is_err() {
                    return None;
                }
            } else if let Some((e, rest)) = exponent(s) {
                out.push(Tok::Val(Num::parse(&format!("{t}e{e}"))?));
                s = rest;
                continue;
            } else if t.len() > MAX_DIGITS {
                out.push(Tok::Val(Num::parse(&t)?));
                continue;
            }
            out.extend(t.chars().map(|c| c.to_digit(radix).map_or(Tok::Dot, |d| Tok::Digit(d as u8))));
            continue;
        }
        if base.is_none() {
            let name = |n: &str| s.get(..n.len()).filter(|h| h.eq_ignore_ascii_case(n)).map(|_| &s[n.len()..]);
            let open = |n: &str| name(n).and_then(|r| r.trim_start().strip_prefix('('));
            if let Some((f, r)) = FUNS.iter().find_map(|f| open(f.text()).map(|r| (*f, r))) {
                out.push(Tok::Fun(f));
                s = r;
                continue;
            }
            if let Some(r) = open("sqrt") {
                out.extend([Tok::Root, Tok::Open]);
                s = r;
                continue;
            }
            if let Some(r) = name("pi") {
                out.push(Tok::Pi);
                s = r;
                continue;
            }
        }
        out.push(match (c, base.is_some()) {
            ('+', _) => Tok::Op(Op::Add),
            ('-' | '−' | '–', _) => Tok::Op(Op::Sub),
            ('*' | '×' | '·', _) => Tok::Op(Op::Mul),
            ('/' | '÷', _) => Tok::Op(Op::Div),
            ('(', _) => Tok::Open,
            (')', _) => Tok::Close,
            ('^', false) => Tok::Op(Op::Pow),
            ('%', false) => Tok::Percent,
            ('!', false) => Tok::Fact,
            ('√', false) => Tok::Root,
            ('π', false) => Tok::Pi,
            ('e', false) => Tok::E,
            // the signs of C, as Windows' calculator takes them
            ('%', true) => Tok::Op(Op::Mod),
            ('&', true) => Tok::Op(Op::And),
            ('|', true) => Tok::Op(Op::Or),
            ('^', true) => Tok::Op(Op::Xor),
            ('~', true) => Tok::Not,
            ('<', true) => Tok::Op(Op::Shl),
            ('>', true) => Tok::Op(Op::Shr),
            _ => return None,
        });
        let n = if s.starts_with("<<") || s.starts_with(">>") { 2 } else { c.len_utf8() };
        s = &s[n..];
    }
    Some(out)
}

/// `e+25`, `E-7`, `e3` at the start of `s`: the exponent of the number before it, and what follows.
fn exponent(s: &str) -> Option<(&str, &str)> {
    let r = s.strip_prefix(['e', 'E'])?;
    let sign = usize::from(r.starts_with(['+', '-']));
    let n = r[sign..].bytes().take_while(u8::is_ascii_digit).count();
    (n > 0).then(|| (&r[..sign + n], &r[sign + n..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> Num {
        Num::parse(s).unwrap()
    }

    /// The single number pasted.
    fn one(src: &str, loc: &Loc) -> Option<String> {
        typed(&read(src, loc, None)?)
    }

    #[test]
    fn pasted_numbers_of_either_kind() {
        let (en, ru, de) = (Loc::of(".", ","), Loc::of(",", "\u{a0}"), Loc::of(",", "."));
        for loc in [&en, &ru, &de] {
            for (src, want) in [("1 234,56", "1234.56"), ("1,234.56", "1234.56"), ("1.234,56", "1234.56"), ("1\u{a0}234\u{202f}567", "1234567"), ("1,234,567", "1234567"), ("1'234.5", "1234.5"), ("12,5", "12.5"), ("0,125", "0.125"), ("1234,567", "1234.567"), (",5", ".5"), (" 42 ", "42"), ("1 234,567", "1234.567")] {
                assert_eq!(one(src, loc).as_deref(), Some(want), "{src}");
            }
            for bad in ["1.2.3", "1,23,4", "12 px", "a", "1,2.3,4"] {
                assert_eq!(one(bad, loc), None, "{bad}");
            }
        }
        // one sign and three digits: the user's own settings say what it is
        assert_eq!((one("1,234", &en).unwrap(), one("1,234", &ru).unwrap(), one("1,234", &de).unwrap()), ("1234".into(), "1.234".into(), "1.234".into()));
        assert_eq!((one("1.234", &en).unwrap(), one("1.234", &ru).unwrap(), one("1.234", &de).unwrap()), ("1.234".into(), "1.234".into(), "1234".into()));
    }

    #[test]
    fn a_pasted_expression_is_its_keys() {
        let loc = Loc::plain();
        assert_eq!(line(&parts(&read("2*(3 + 4)/sin(30) =", &loc, None).unwrap(), &loc, None)), "2 × (3 + 4) ÷ sin(30)");
        assert_eq!(read("1.5e+3", &loc, None), Some(vec![Tok::Val(n("1500"))]));
        assert_eq!(line(&parts(&read("-5--3^-2", &loc, None).unwrap(), &loc, None)), "−5 − −3 ^ −2");
        assert_eq!(line(&parts(&read("0xff AND 3c", &loc, Some(16)).unwrap(), &loc, Some((16, 64)))), "FF and 3C");
        assert_eq!(read("1.5", &loc, Some(10)), None);
        assert_eq!(read("18446744073709551616", &loc, Some(10)), None, "more than 64 bits");
        assert_eq!(read("12", &loc, Some(2)), None);
    }

    #[test]
    fn values_on_the_screen() {
        let ru = Loc::of(",", " ");
        for (v, want) in [("1234567.891", "1 234 567,891"), ("-1234", "−1 234"), ("999", "999"), ("0.000001", "0,000001"), ("1.5e-7", "1,5e-7"), ("1234567890123456", "1 234 567 890 123 456"), ("1234567890123456.5", "1,23456789012346e+15"), ("1200000000000000000", "1 200 000 000 000 000 000"), ("1e21", "1e+21"), ("-1.5e300", "−1,5e+300"), ("0", "0")] {
            assert_eq!(fmt(n(v), 15, &ru), want);
        }
        assert_eq!(bare(n("-1234567.5"), 15, &ru), "-1234567,5");
        assert_eq!(fmt(n("26.2187574"), 5, &ru), "26,219");
    }

    #[test]
    fn groups_follow_windows() {
        assert_eq!(Loc::new(".", ",", "3;2;0").group("123456789"), "12,34,56,789");
        assert_eq!(Loc::new(".", ",", "3").group("123456789"), "123456,789");
        assert_eq!(Loc::new(".", ",", "0").group("123456789"), "123456789");
        assert_eq!(Loc::new(".", ",", "3;0").group("100"), "100");
        let loc = Loc::of(",", " ");
        assert_eq!((fmt_typed("1280.", 10, &loc), fmt_typed(".5", 10, &loc), fmt_typed("12345.6789", 10, &loc)), ("1 280,".into(), ",5".into(), "12 345,6789".into()));
        assert_eq!((fmt_int(-1, 16, 32, &loc), fmt_int(-1234, 10, 32, &loc), fmt_int(255, 2, 64, &loc), fmt_int(511, 8, 64, &loc), fmt_int(4096, 8, 64, &loc)), ("FFFF FFFF".into(), "−1 234".into(), "1111 1111".into(), "777".into(), "10 000".into()));
    }
}
