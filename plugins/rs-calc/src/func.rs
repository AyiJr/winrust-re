//! Roots, powers, exponentials, logarithms, angles and factorials of [`Num`]. Each is worked out with all 64 digits and loses its last limb
//! at the end (`Num::tidy`), so at least 50 digits are right and an answer that is a whole number comes out as one. Three have limits of their own:
//! * the angle of sin, cos and tan must be below 10^18: above, the digits of pi held here would run out and the answer would be noise;
//! * the factorial is of whole numbers from 0 to 3248, the last one that fits below 10^10000, and is right to 60 digits;
//! * a power with a whole exponent up to 2^31 is multiplied out, any other is `exp(y ln x)`, so a negative base needs a whole exponent.
use crate::num::{Err, MAX_E10, Num};

type R = Result<Num, Err>;

const PI: &str = "3.14159265358979323846264338327950288419716939937510582097494459230781640628620899862803482534211706798";
const LN10: &str = "2.302585092994045684017991454684364207601101488628772976033327900967572609677352480235997205089598298342";

/// A constant written above.
fn c(s: &str) -> Num {
    Num::parse(s).expect("a constant of this file")
}

pub fn pi() -> Num {
    c(PI)
}

fn half(x: Num) -> Num {
    x.mul(c("0.5"))
}

pub fn sqrt(x: Num) -> R {
    if x.is_neg() {
        return Err(Err::Domain);
    }
    if x.is_zero() {
        return Ok(x);
    }
    // an even exponent out, so that the guess fits an f64
    let k = x.e10().div_euclid(2);
    let m = x.scale10(-2 * k);
    let mut y = Num::from_f64(m.to_f64().sqrt());
    for _ in 0..4 {
        y = half(y.add(m.div(y)?)); // 16 digits, 32, 64, and one for the last limb
    }
    Ok(y.scale10(k).tidy())
}

/// The series of `exp` after its first term, until a term no longer counts.
fn series(first: Num, mut step: impl FnMut(Num, u32) -> R) -> R {
    let (mut sum, mut term) = (first, first);
    for i in 1..200 {
        term = step(term, i)?;
        if term.is_zero() || term.e10() < sum.e10() - 75 {
            break;
        }
        sum = sum.add(term);
    }
    Ok(sum)
}

fn exp_raw(x: Num) -> R {
    let k = x.div(c(LN10))?.round().to_i64().ok_or(Err::Overflow)?;
    if k.abs() > i64::from(MAX_E10) + 1 {
        return if k > 0 { Err(Err::Overflow) } else { Ok(Num::ZERO) };
    }
    // e^x = 10^k * (e^(r/256))^256
    let r = x.sub(Num::from_i64(k).mul(c(LN10))).mul(c("0.00390625"));
    let mut y = series(Num::ONE, |t, i| t.mul(r).div(Num::small(i)))?;
    for _ in 0..8 {
        y = y.mul(y);
    }
    Ok(y.scale10(k as i32))
}

pub fn exp(x: Num) -> R {
    match exp_raw(x) {
        // a whole part beyond 64 bits is as good as infinite
        Err(Err::Overflow) if x.is_neg() => Ok(Num::ZERO),
        r => r.map(Num::tidy),
    }
}

fn ln_raw(x: Num) -> R {
    if x.is_zero() || x.is_neg() {
        return Err(Err::Domain);
    }
    let k = x.e10();
    let m = x.scale10(-k);
    let mut y = Num::from_f64(m.to_f64().ln());
    for _ in 0..3 {
        y = y.add(m.mul(exp_raw(y.neg())?).sub(Num::ONE));
    }
    Ok(y.add(Num::from_i64(i64::from(k)).mul(c(LN10))))
}

pub fn ln(x: Num) -> R {
    ln_raw(x).map(Num::tidy)
}

pub fn log10(x: Num) -> R {
    if x.is_zero() || x.is_neg() {
        return Err(Err::Domain);
    }
    let k = x.e10();
    Ok(Num::from_i64(i64::from(k)).add(ln_raw(x.scale10(-k))?.div(c(LN10))?).tidy())
}

pub fn pow(x: Num, y: Num) -> R {
    let whole = y.as_int();
    if y.is_zero() || x == Num::ONE {
        return Ok(Num::ONE);
    }
    if x.is_zero() {
        return if y.is_neg() { Err(Err::DivZero) } else { Ok(x) };
    }
    let Some(n) = whole else {
        // a whole number too large for 64 bits is even as far as its digits tell, so only the size of `x` counts
        return if x.is_neg() && y.tidy().trunc() != y.tidy() { Err(Err::Domain) } else { exp(y.mul(ln_raw(x.abs())?)) };
    };
    let odd = n % 2 != 0;
    // how large it will be, before any work: 9^9^9 stops here
    let (d, e) = x.abs().digits(17);
    let lg = n as f64 * (f64::from(e) + (d.parse::<f64>().unwrap_or(1.0) / 10f64.powi(d.len() as i32 - 1)).log10());
    if lg > f64::from(MAX_E10) + 2.0 {
        return Err(Err::Overflow);
    }
    if lg < -f64::from(MAX_E10) - 2.0 {
        return Ok(Num::ZERO);
    }
    if n.unsigned_abs() > 1 << 31 {
        let r = exp(y.mul(ln_raw(x.abs())?))?;
        return Ok(if odd && x.is_neg() { r.neg() } else { r });
    }
    let (mut r, mut b, mut k) = (Num::ONE, x, n.unsigned_abs());
    while k > 0 {
        if k & 1 == 1 {
            r = r.mul(b);
        }
        k >>= 1;
        if k > 0 {
            b = b.mul(b);
        }
    }
    if n < 0 { Num::ONE.div(r) } else { Ok(r) }
}

pub fn factorial(x: Num) -> R {
    let n = match x.as_int() {
        Some(n) if n >= 0 => n,
        None if !x.is_neg() && x.tidy().trunc() == x.tidy() => return Err(Err::Overflow),
        _ => return Err(Err::Domain),
    };
    if n > 3248 {
        return Err(Err::Overflow);
    }
    Ok((2..=n as u32).fold(Num::ONE, |r, k| r.mul(Num::small(k))))
}

// ---------------------------------------------------------------------------------------------------------------------
// angles

/// The sine and the cosine of `x` (degrees or radians): what is left of a quarter turn is at most an eighth of a turn.
fn sin_cos(x: Num, deg: bool) -> Result<(Num, Num), Err> {
    if x.e10() >= 18 {
        return Err(Err::Domain);
    }
    let quarter = if deg { Num::small(90) } else { half(pi()) };
    let q = x.div(quarter)?.round();
    let mut r = x.sub(q.mul(quarter));
    if deg {
        r = r.mul(pi()).div(Num::small(180))?;
    }
    let r2 = r.mul(r).neg();
    let s = series(r, |t, i| t.mul(r2).div(Num::small(2 * i * (2 * i + 1))))?.tidy();
    let c = series(Num::ONE, |t, i| t.mul(r2).div(Num::small(2 * i * (2 * i - 1))))?.tidy();
    Ok(match q.to_i64().ok_or(Err::Domain)?.rem_euclid(4) {
        0 => (s, c),
        1 => (c, s.neg()),
        2 => (s.neg(), c.neg()),
        _ => (c.neg(), s),
    })
}

pub fn sin(x: Num, deg: bool) -> R {
    Ok(sin_cos(x, deg)?.0)
}

pub fn cos(x: Num, deg: bool) -> R {
    Ok(sin_cos(x, deg)?.1)
}

pub fn tan(x: Num, deg: bool) -> R {
    let (s, c) = sin_cos(x, deg)?;
    if c.is_zero() { Err(Err::Domain) } else { Ok(s.div(c)?.tidy()) }
}

fn atan_raw(x: Num) -> R {
    if Num::ONE.lt_abs(x) {
        let r = half(pi()).sub(atan_raw(Num::ONE.div(x.abs())?)?);
        return Ok(if x.is_neg() { r.neg() } else { r });
    }
    // an f64's guess, and the rest of the angle (below 10^-15) by its series
    let y = Num::from_f64(x.to_f64().atan());
    let (s, c) = sin_cos(y, false)?;
    let d = x.mul(c).sub(s).div(c.add(x.mul(s)))?;
    let d2 = d.mul(d);
    let d3 = d.mul(d2);
    Ok(y.add(d).sub(d3.div(Num::small(3))?).add(d3.mul(d2).div(Num::small(5))?))
}

fn turn(x: Num, deg: bool) -> R {
    Ok(if deg { x.mul(Num::small(180)).div(pi())? } else { x }.tidy())
}

pub fn atan(x: Num, deg: bool) -> R {
    turn(atan_raw(x)?, deg)
}

fn asin_raw(x: Num) -> R {
    if Num::ONE.lt_abs(x) {
        return Err(Err::Domain);
    }
    let c = sqrt(Num::ONE.sub(x.mul(x)))?;
    if c.is_zero() {
        return Ok(if x.is_neg() { half(pi()).neg() } else { half(pi()) });
    }
    atan_raw(x.div(c)?)
}

pub fn asin(x: Num, deg: bool) -> R {
    turn(asin_raw(x)?, deg)
}

pub fn acos(x: Num, deg: bool) -> R {
    turn(half(pi()).sub(asin_raw(x)?), deg)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> Num {
        Num::parse(s).unwrap()
    }

    /// The first `k` digits of `r` against a value from a table.
    fn near(r: R, want: &str, k: usize) {
        assert_eq!(r.map(|v| (v.is_neg(), v.digits(k))), Ok((n(want).is_neg(), n(want).digits(k))), "{want}");
    }

    #[test]
    fn tables_to_forty_digits() {
        near(sqrt(n("2")), "1.414213562373095048801688724209698078569671875376948", 48);
        near(exp(Num::ONE), "2.71828182845904523536028747135266249775724709369996", 48);
        near(ln(n("2")), "0.693147180559945309417232121458176568075500134360255", 48);
        near(sin(Num::ONE, false), "0.84147098480789650665250232163029899962256306079837", 45);
        near(cos(Num::ONE, false), "0.54030230586813971740093660744297660373231042061792", 45);
        near(atan(Num::ONE, false), "0.785398163397448309615660845819875721049292349843776", 48);
        near(log10(n("2")), "0.301029995663981195213738894724493026768189881462109", 48);
        // the constant of this file agrees with ln 2 + ln 5, neither of which uses it
        assert!(ln_raw(n("2")).unwrap().add(ln_raw(n("5")).unwrap()).sub(c(LN10)).is_zero());
    }

    #[test]
    fn whole_answers_are_whole() {
        for (r, want) in [
            (sqrt(n("144")), "12"),
            (sqrt(n("0.25")), "0.5"),
            (sqrt(n("152415787532388367501905199875019052100")), "12345678901234567890"),
            (pow(n("27"), n("1").div(n("3")).unwrap()), "3"),
            (pow(n("2"), n("-2")), "0.25"),
            (pow(n("-2"), n("3")), "-8"),
            (pow(n("0"), n("0")), "1"),
            (pow(n("4"), n("0.5")), "2"),
            (log10(n("1000")), "3"),
            (log10(n("0.001")), "-3"),
            (ln(Num::ONE), "0"),
            (exp(Num::ZERO), "1"),
            (factorial(n("0")), "1"),
            (factorial(n("20")), "2432902008176640000"),
            (factorial(n("25")), "15511210043330985984000000"),
        ] {
            assert_eq!(r, Ok(n(want)), "{want}");
        }
    }

    #[test]
    fn the_special_angles() {
        for (x, s, c) in [("0", "0", "1"), ("90", "1", "0"), ("180", "0", "-1"), ("270", "-1", "0"), ("360", "0", "1"), ("-90", "-1", "0"), ("3600000090", "1", "0")] {
            assert_eq!((sin(n(x), true), cos(n(x), true)), (Ok(n(s)), Ok(n(c))), "{x}");
        }
        assert_eq!((sin(n("30"), true), sin(n("150"), true), sin(n("210"), true)), (Ok(n("0.5")), Ok(n("0.5")), Ok(n("-0.5"))));
        assert_eq!((cos(n("60"), true), cos(n("120"), true)), (Ok(n("0.5")), Ok(n("-0.5"))));
        assert_eq!((tan(n("45"), true), tan(n("135"), true), tan(n("180"), true)), (Ok(n("1")), Ok(n("-1")), Ok(Num::ZERO)));
        assert_eq!((tan(n("90"), true), tan(n("-270"), true)), (Err(Err::Domain), Err(Err::Domain)));
        assert_eq!((sin(pi(), false), cos(pi(), false), tan(half(pi()), false)), (Ok(Num::ZERO), Ok(n("-1")), Err(Err::Domain)));
        assert_eq!((asin(n("0.5"), true), acos(n("0.5"), true), atan(n("1"), true)), (Ok(n("30")), Ok(n("60")), Ok(n("45"))));
        assert_eq!((asin(n("-1"), true), acos(n("1"), true), acos(n("-1"), true)), (Ok(n("-90")), Ok(Num::ZERO), Ok(n("180"))));
        assert_eq!((asin(n("1.01"), true), sin(n("1e18"), true)), (Err(Err::Domain), Err(Err::Domain)));
    }

    #[test]
    fn limits() {
        assert_eq!(factorial(n("3248")).unwrap().check().map(Num::e10), Ok(9997));
        assert_eq!((factorial(n("3249")), factorial(n("9999999")), factorial(n("1e300"))), (Err(Err::Overflow), Err(Err::Overflow), Err(Err::Overflow)));
        assert_eq!((factorial(n("-1")), factorial(n("2.5"))), (Err(Err::Domain), Err(Err::Domain)));
        assert_eq!(pow(n("9"), n("387420489")), Err(Err::Overflow));
        assert_eq!(pow(n("0.5"), n("387420489")), Ok(Num::ZERO));
        assert_eq!((pow(n("0"), n("-1")), pow(n("-8"), n("0.5"))), (Err(Err::DivZero), Err(Err::Domain)));
        assert_eq!((exp(n("1e30")), exp(n("-1e30")), exp(n("30000")), exp(n("-30000"))), (Err(Err::Overflow), Ok(Num::ZERO), Err(Err::Overflow), Ok(Num::ZERO)));
        assert_eq!((ln(Num::ZERO), log10(n("-1")), sqrt(n("-1"))), (Err(Err::Domain), Err(Err::Domain), Err(Err::Domain)));
        // a base a hair above 1 to a large power, where a short logarithm would lose every digit: e to 8 places
        assert_eq!(pow(n("1.000000001"), n("1000000000")).unwrap().digits(9).0, "271828183");
    }
}
