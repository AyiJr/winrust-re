//! What is typed is a row of tokens ([`Tok`]), and this module works it out with the usual precedence: `!` and `%` first, then the root, powers (from
//! the right), the sign (so -2^2 is -4), `* / mod`, `+ -`, shifts, and, nand, xor and xnor, or and nor. The last brackets may be left open. The same parser
//! serves the decimal modes ([`Real`]) and the programmer's (`prog::Word`). No window here, and no recursion deeper than `DEPTH`.
use crate::func;
use crate::num::{Err, Num};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Mod,
    Shl,
    Shr,
    And,
    Or,
    Xor,
    Nand,
    Nor,
    Xnor,
}

/// Every operator; the words that begin another word come after it (a pasted text is read from the first that fits).
pub const OPS: [Op; 14] = [Op::Add, Op::Sub, Op::Mul, Op::Div, Op::Pow, Op::Mod, Op::Shl, Op::Shr, Op::Nand, Op::Xnor, Op::Nor, Op::And, Op::Xor, Op::Or];

impl Op {
    pub fn text(self) -> &'static str {
        match self {
            Op::Add => "+",
            Op::Sub => "−",
            Op::Mul => "×",
            Op::Div => "÷",
            Op::Pow => "^",
            Op::Mod => "mod",
            Op::Shl => "<<",
            Op::Shr => ">>",
            Op::And => "and",
            Op::Or => "or",
            Op::Xor => "xor",
            Op::Nand => "nand",
            Op::Nor => "nor",
            Op::Xnor => "xnor",
        }
    }

    /// How tight it holds its operands.
    fn level(self) -> u8 {
        match self {
            Op::Or | Op::Nor => 1,
            Op::Xor | Op::Xnor => 2,
            Op::And | Op::Nand => 3,
            Op::Shl | Op::Shr => 4,
            Op::Add | Op::Sub => 5,
            Op::Mul | Op::Div | Op::Mod => 6,
            Op::Pow => POW,
        }
    }

    /// An operator of the programmer's mode only.
    pub fn bitwise(self) -> bool {
        !matches!(self, Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Pow)
    }
}

const POW: u8 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fun {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Ln,
    Log,
    Exp,
    Abs,
}

/// Every function; `asin` comes before `sin` as above.
pub const FUNS: [Fun; 10] = [Fun::Asin, Fun::Acos, Fun::Atan, Fun::Sin, Fun::Cos, Fun::Tan, Fun::Ln, Fun::Log, Fun::Exp, Fun::Abs];

impl Fun {
    pub fn text(self) -> &'static str {
        match self {
            Fun::Sin => "sin",
            Fun::Cos => "cos",
            Fun::Tan => "tan",
            Fun::Asin => "asin",
            Fun::Acos => "acos",
            Fun::Atan => "atan",
            Fun::Ln => "ln",
            Fun::Log => "log",
            Fun::Exp => "exp",
            Fun::Abs => "abs",
        }
    }
}

/// One piece of what was typed; Backspace takes one away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tok {
    /// A digit, also `A` to `F`.
    Digit(u8),
    Dot,
    /// A value that was not typed (a result, the memory), with all its digits.
    Val(Num),
    /// The same in the programmer's mode.
    Int(i64),
    Op(Op),
    /// A function with its bracket.
    Fun(Fun),
    Open,
    Close,
    Root,
    Pi,
    E,
    Percent,
    Fact,
    Not,
}

impl Tok {
    /// A part of a number.
    pub fn numeric(self) -> bool {
        matches!(self, Tok::Digit(_) | Tok::Dot | Tok::Val(_) | Tok::Int(_))
    }

    /// What follows it begins an operand, so a minus there is a sign.
    pub fn opens(self) -> bool {
        matches!(self, Tok::Op(_) | Tok::Fun(_) | Tok::Open | Tok::Root | Tok::Not)
    }
}

/// The arithmetic the parser works with.
pub trait Arith {
    type V: Copy;
    /// A number: a run of digits with at most one dot, or a single value.
    fn number(&self, t: &[Tok]) -> Result<Self::V, Err>;
    fn bin(&self, op: Op, a: Self::V, b: Self::V) -> Result<Self::V, Err>;
    fn neg(&self, v: Self::V) -> Self::V;
    /// A function, the root, a sign after the operand, or (with no operand) a constant: whatever this arithmetic has of them.
    fn special(&self, t: Tok, v: Option<Self::V>) -> Result<Self::V, Err>;
}

/// How deep brackets and signs may be nested.
const DEPTH: u32 = 100;

struct Parser<'a, A: Arith> {
    a: &'a A,
    t: &'a [Tok],
    i: usize,
    depth: u32,
}

/// The value of `t`.
pub fn eval<A: Arith>(a: &A, t: &[Tok]) -> Result<A::V, Err> {
    let mut p = Parser { a, t, i: 0, depth: 0 };
    let v = p.expr(0)?;
    if p.i == t.len() { Ok(v) } else { Err(Err::Syntax) }
}

impl<A: Arith> Parser<'_, A> {
    fn peek(&self) -> Option<Tok> {
        self.t.get(self.i).copied()
    }

    fn expr(&mut self, min: u8) -> Result<A::V, Err> {
        self.depth += 1;
        if self.depth > DEPTH {
            return Err(Err::Syntax);
        }
        let mut v = if self.peek() == Some(Tok::Op(Op::Sub)) {
            self.i += 1;
            let x = self.expr(POW)?;
            self.a.neg(x)
        } else {
            self.operand()?
        };
        while let Some(Tok::Op(op)) = self.peek().filter(|t| matches!(t, Tok::Op(o) if o.level() >= min)) {
            self.i += 1;
            let r = self.expr(if op == Op::Pow { POW } else { op.level() + 1 })?;
            v = self.a.bin(op, v, r)?;
        }
        self.depth -= 1;
        Ok(v)
    }

    /// What is in brackets just opened; the bracket that closes them may be missing at the end.
    fn inside(&mut self) -> Result<A::V, Err> {
        let v = self.expr(0)?;
        match self.peek() {
            Some(Tok::Close) => self.i += 1,
            Some(_) => return Err(Err::Syntax),
            None => {}
        }
        Ok(v)
    }

    /// A number, a constant, a bracket, a function or a root, with the signs that follow it.
    fn operand(&mut self) -> Result<A::V, Err> {
        self.depth += 1;
        if self.depth > DEPTH {
            return Err(Err::Syntax);
        }
        let t = self.peek().ok_or(Err::Syntax)?;
        let from = self.i;
        self.i += 1;
        let mut v = match t {
            Tok::Open => self.inside()?,
            Tok::Fun(_) => {
                let x = self.inside()?;
                self.a.special(t, Some(x))?
            }
            Tok::Root | Tok::Not => {
                let x = if self.peek() == Some(Tok::Op(Op::Sub)) {
                    self.i += 1;
                    let x = self.operand()?;
                    self.a.neg(x)
                } else {
                    self.operand()?
                };
                self.a.special(t, Some(x))?
            }
            Tok::Pi | Tok::E => self.a.special(t, None)?,
            t if t.numeric() => {
                while self.peek().is_some_and(Tok::numeric) {
                    self.i += 1;
                }
                self.a.number(&self.t[from..self.i])?
            }
            _ => return Err(Err::Syntax),
        };
        while let Some(t) = self.peek().filter(|t| matches!(t, Tok::Percent | Tok::Fact)) {
            self.i += 1;
            v = self.a.special(t, Some(v))?;
        }
        self.depth -= 1;
        Ok(v)
    }
}

/// The digits and the dot of `t` as text (`1280.5`, `FF`); None when there is anything else in it.
pub fn typed(t: &[Tok]) -> Option<String> {
    t.iter()
        .map(|t| match t {
            Tok::Digit(d) => char::from_digit(u32::from(*d), 16).map(|c| c.to_ascii_uppercase()),
            Tok::Dot => Some('.'),
            _ => None,
        })
        .collect()
}

/// The arithmetic of the standard and scientific modes; `deg`: angles are in degrees.
pub struct Real {
    pub deg: bool,
}

impl Arith for Real {
    type V = Num;

    fn number(&self, t: &[Tok]) -> Result<Num, Err> {
        match t {
            [Tok::Val(v)] => Ok(*v),
            _ => typed(t).and_then(|s| Num::parse(&s)).ok_or(Err::Syntax),
        }
    }

    fn bin(&self, op: Op, a: Num, b: Num) -> Result<Num, Err> {
        match op {
            Op::Add => a.add(b),
            Op::Sub => a.sub(b),
            Op::Mul => a.mul(b),
            Op::Div => a.div(b)?,
            Op::Pow => func::pow(a, b)?,
            _ => return Err(Err::Syntax),
        }
        .check()
    }

    fn neg(&self, v: Num) -> Num {
        v.neg()
    }

    fn special(&self, t: Tok, v: Option<Num>) -> Result<Num, Err> {
        let Some(v) = v else { return if t == Tok::Pi { Ok(func::pi()) } else { func::exp(Num::ONE) } };
        match t {
            Tok::Percent => v.scale10(-2),
            Tok::Fact => func::factorial(v)?,
            Tok::Root => func::sqrt(v)?,
            Tok::Fun(f) => match f {
                Fun::Sin => func::sin(v, self.deg)?,
                Fun::Cos => func::cos(v, self.deg)?,
                Fun::Tan => func::tan(v, self.deg)?,
                Fun::Asin => func::asin(v, self.deg)?,
                Fun::Acos => func::acos(v, self.deg)?,
                Fun::Atan => func::atan(v, self.deg)?,
                Fun::Ln => func::ln(v)?,
                Fun::Log => func::log10(v)?,
                Fun::Exp => func::exp(v)?,
                Fun::Abs => v.abs(),
            },
            _ => return Err(Err::Syntax),
        }
        .check()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locale::{Loc, fmt, read};

    /// `src` as it would be pasted, worked out in degrees and shown.
    fn calc(src: &str) -> Result<String, Err> {
        let loc = Loc::plain();
        let t = read(src, &loc, None).ok_or(Err::Syntax)?;
        eval(&Real { deg: true }, &t).map(|v| fmt(v, 15, &loc).replace('−', "-"))
    }

    fn all(cases: &[(&str, &str)]) {
        for (src, want) in cases {
            assert_eq!(calc(src).as_deref(), Ok(*want), "{src}");
        }
    }

    #[test]
    fn precedence() {
        all(&[
            ("2+3*4", "14"),
            ("(2+3)*4", "20"),
            ("2*3^2", "18"),
            ("2^3^2", "512"),
            ("-2^2", "-4"),
            ("(-2)^2", "4"),
            ("2^-1", "0.5"),
            ("2*-3", "-6"),
            ("5--3", "8"),
            ("100/10/2", "5"),
            ("10-4-3", "3"),
            ("2+3!", "8"),
            ("2^3!", "64"),
            ("√9+16", "19"),
            ("√(9+16)", "5"),
            ("√2^2", "2"),
            ("√√16", "2"),
            ("-3!", "-6"),
            ("(1+2)*(3+4)", "21"),
            ("(1+2*(3+4", "15"),
            ("sin(30)+√2", "1.9142135623731"),
            ("abs(3-5)*2", "4"),
        ]);
    }

    #[test]
    fn percent_is_a_hundredth() {
        all(&[("10%", "0.1"), ("200*10%", "20"), ("200+10%", "200.1"), ("50%%", "0.005"), ("5!%", "1.2")]);
    }

    #[test]
    fn what_people_expect_of_decimals() {
        all(&[
            ("0.1+0.2", "0.3"),
            ("0.3-0.1", "0.2"),
            ("1/3*3", "1"),
            ("1/3*3-1", "0"),
            ("1/3", "0.333333333333333"),
            ("2/3", "0.666666666666667"),
            ("1.1*1.1", "1.21"),
            ("√2*√2", "2"),
            ("√2^2-2", "0"),
            ("1e-7*1e7", "1"),
            ("4.35*100", "435"),
            ("1.005*1000", "1005"),
            ("ln(exp(5))", "5"),
            ("exp(ln(7))-7", "0"),
            ("100000000000000000000+1-100000000000000000000", "1"),
            ("sin(3.14159265358979)-sin(3.14159265358979)", "0"),
        ]);
    }

    #[test]
    fn large_numbers_have_no_invented_digits() {
        all(&[
            ("20!", "2432902008176640000"),
            ("25!", "1.5511210043331e+25"),
            ("170!", "7.257415615308e+306"),
            ("3248!", "1.97363425308604e+9997"),
            ("2^10", "1024"),
            ("2^50", "1125899906842624"),
            ("2^64", "18446744073709551616"),
            ("2^64+0.5", "1.84467440737096e+19"),
            ("2^80", "1.20892581961463e+24"),
            ("10^20", "100000000000000000000"),
            ("10^21", "1e+21"),
            ("999999999999999+1", "1000000000000000"),
            ("1/10^6", "0.000001"),
            ("1/10^7", "1e-7"),
        ]);
    }

    #[test]
    fn errors_have_their_reason() {
        for (src, want) in [
            ("48/0", Err::DivZero),
            ("1/(2-2)", Err::DivZero),
            ("0^-1", Err::DivZero),
            ("√-1", Err::Domain),
            ("ln(0)", Err::Domain),
            ("tan(90)", Err::Domain),
            ("asin(2)", Err::Domain),
            ("2.5!", Err::Domain),
            ("10^10000", Err::Overflow),
            ("3249!", Err::Overflow),
            ("2+", Err::Syntax),
            ("*2", Err::Syntax),
            ("()", Err::Syntax),
            ("2)", Err::Syntax),
            ("2(3)", Err::Syntax),
            ("2π", Err::Syntax),
            (".", Err::Syntax),
            ("", Err::Syntax),
        ] {
            assert_eq!(calc(src), Err(want), "{src}");
        }
        assert_eq!(eval(&Real { deg: true }, &[]), Err(Err::Syntax));
    }

    #[test]
    fn hostile_expressions_answer_at_once() {
        let t = std::time::Instant::now();
        for src in ["9999999!", "9^9^9^9", "9^9^9", "9999999999999999999!", "3248!!", "0.5^9^9^9", "1.0000000001^9999999999999", "exp(exp(exp(9)))"] {
            let _ = calc(src);
        }
        assert_eq!((calc("9999999!"), calc("9^9^9^9")), (Err(Err::Overflow), Err(Err::Overflow)));
        // thousands of brackets or signs: an error, not a stack gone
        for s in ["(", "-", "√", "sin("] {
            assert_eq!(eval(&Real { deg: true }, &read(&s.repeat(200), &Loc::plain(), None).unwrap()), Err(Err::Syntax));
        }
        // the longest row there may be, each piece as dear as they come
        let long = "ln(sin(1))^2+".repeat(80) + "1";
        let _ = calc(&long);
        assert!(t.elapsed().as_millis() < 1500, "{:?}", t.elapsed());
    }
}
