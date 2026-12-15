//! The number the calculator counts with: a decimal floating point number of 8 limbs in base 10^9, which is 64 to 72 decimal digits.
//! Being decimal, it holds 0.1 exactly; the screen shows 15 digits, so the rounding of the last digits never reaches it.
//!
//! Precision: `+ - * /` are right to 64 digits. A subtraction that cancels more than 45 digits gives zero: what would be left is the
//! rounding of what came before (1/3*3-1, sin of pi), not a digit of the answer. Numbers go up to 10^10000; above is `Err::Overflow`,
//! below 10^-9999 is zero.
use std::cmp::Ordering;

/// Why there is no answer. The display says the same line for all of them (the design has one); the tests tell them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Err {
    /// The expression is not finished or makes no sense.
    Syntax,
    DivZero,
    /// The function is not defined there (the root of -1, tan 90).
    Domain,
    Overflow,
}

const N: usize = 8;
const BASE: u64 = 1_000_000_000;
/// The largest decimal exponent.
pub const MAX_E10: i32 = 9999;

/// `(-1)^neg * sum(d[i] * BASE^(exp - i))`, `d[0]` is not 0 but in zero itself, which is all zeros: equal numbers are equal field by field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Num {
    neg: bool,
    exp: i32,
    d: [u32; N],
}

/// The number of limbs `v`, the first of which stands for `BASE^exp`, rounded to `keep` limbs.
fn pack(neg: bool, exp: i32, v: &[u32], keep: usize) -> Num {
    let Some(lead) = v.iter().position(|&x| x != 0) else { return Num::ZERO };
    let v = &v[lead..];
    let mut r = Num { neg, exp: exp - lead as i32, d: [0; N] };
    let n = v.len().min(keep);
    r.d[..n].copy_from_slice(&v[..n]);
    if v.get(keep).is_some_and(|&x| u64::from(x) >= BASE / 2) {
        let mut i = keep;
        loop {
            if i == 0 {
                r.d[0] = 1; // all nines: they are zeros now, and a 1 stands before them
                r.exp += 1;
                break;
            }
            i -= 1;
            if u64::from(r.d[i]) + 1 < BASE {
                r.d[i] += 1;
                break;
            }
            r.d[i] = 0;
        }
    }
    r
}

impl Num {
    pub const ZERO: Num = Num { neg: false, exp: 0, d: [0; N] };
    pub const ONE: Num = Num::small(1);

    /// A whole number below 10^9.
    pub const fn small(v: u32) -> Num {
        assert!(v < BASE as u32);
        let mut d = [0; N];
        d[0] = v;
        Num { neg: false, exp: 0, d }
    }

    pub fn from_i64(v: i64) -> Num {
        let m = v.unsigned_abs();
        pack(v < 0, 2, &[(m / BASE / BASE) as u32, (m / BASE % BASE) as u32, (m % BASE) as u32], N)
    }

    pub fn is_zero(self) -> bool {
        self.d[0] == 0
    }

    pub fn is_neg(self) -> bool {
        self.neg
    }

    pub fn neg(self) -> Num {
        Num { neg: !self.neg && !self.is_zero(), ..self }
    }

    pub fn abs(self) -> Num {
        Num { neg: false, ..self }
    }

    /// Compares the sizes, signs aside.
    fn cmp_abs(self, o: Num) -> Ordering {
        match (self.is_zero(), o.is_zero()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            _ => self.exp.cmp(&o.exp).then(self.d.cmp(&o.d)),
        }
    }

    pub fn lt_abs(self, o: Num) -> bool {
        self.cmp_abs(o) == Ordering::Less
    }

    pub fn add(self, o: Num) -> Num {
        let (a, b) = if self.lt_abs(o) { (o, self) } else { (self, o) };
        if b.is_zero() {
            return a;
        }
        let gap = (a.exp - b.exp) as usize;
        if gap > N {
            return a;
        }
        // one limb in front for the carry
        let (mut x, mut y) = ([0i64; 2 * N + 1], [0i64; 2 * N + 1]);
        for i in 0..N {
            x[1 + i] = i64::from(a.d[i]);
            y[1 + gap + i] = i64::from(b.d[i]);
        }
        let same = a.neg == b.neg;
        let (mut out, mut carry) = ([0u32; 2 * N + 1], 0);
        for i in (0..2 * N + 1).rev() {
            let mut s = x[i] + carry + if same { y[i] } else { -y[i] };
            carry = s.div_euclid(BASE as i64);
            s = s.rem_euclid(BASE as i64);
            out[i] = s as u32;
        }
        let r = pack(a.neg, a.exp + 1, &out, N);
        if !same && r.exp <= a.exp - 6 { Num::ZERO } else { r }
    }

    pub fn sub(self, o: Num) -> Num {
        self.add(o.neg())
    }

    pub fn mul(self, o: Num) -> Num {
        if self.is_zero() || o.is_zero() {
            return Num::ZERO;
        }
        // a column holds at most 8 products below 10^18 and a carry: it fits 64 bits
        let mut col = [0u64; 2 * N];
        for i in 0..N {
            for j in 0..N {
                col[i + j + 1] += u64::from(self.d[i]) * u64::from(o.d[j]);
            }
        }
        let (mut out, mut carry) = ([0u32; 2 * N], 0);
        for i in (0..2 * N).rev() {
            let s = col[i] + carry;
            out[i] = (s % BASE) as u32;
            carry = s / BASE;
        }
        pack(self.neg != o.neg, self.exp + o.exp + 1, &out, N)
    }

    /// Long division, a limb of the quotient at a time: an exact quotient comes out exact.
    pub fn div(self, o: Num) -> Result<Num, Err> {
        if o.is_zero() {
            return Err(Err::DivZero);
        }
        const Q: usize = N + 2;
        let b = o.d.map(i64::from);
        let mut r = [0i64; Q + N + 1];
        for i in 0..N {
            r[1 + i] = i64::from(self.d[i]);
        }
        let base = BASE as i64;
        let den = i128::from(b[0]) * i128::from(base) + i128::from(b[1]);
        let mut q = [0u32; Q];
        for j in 0..Q {
            let top = (i128::from(r[j]) * i128::from(base) + i128::from(r[j + 1])) * i128::from(base) + i128::from(r[j + 2]);
            // a guess from the first limbs: never too small, at most a few too large
            let mut g = (top / den).min(i128::from(base - 1)) as i64;
            let mut carry = 0i64;
            for i in (0..N).rev() {
                let s = r[j + 1 + i] - g * b[i] + carry;
                r[j + 1 + i] = s.rem_euclid(base);
                carry = s.div_euclid(base);
            }
            r[j] += carry;
            while r[j] < 0 {
                g -= 1;
                let mut carry = 0;
                for i in (0..N).rev() {
                    let s = r[j + 1 + i] + b[i] + carry;
                    r[j + 1 + i] = s % base;
                    carry = s / base;
                }
                r[j] += carry;
            }
            q[j] = g as u32;
        }
        Ok(pack(self.neg != o.neg, self.exp - o.exp, &q, N))
    }

    /// `self * 10^k`, exact.
    pub fn scale10(self, k: i32) -> Num {
        let r = self.mul(Num::small(10u32.pow(k.rem_euclid(9) as u32)));
        if r.is_zero() { r } else { Num { exp: r.exp + k.div_euclid(9), ..r } }
    }

    /// Without the last limb: what a series or an iteration leaves of 1.9999.. becomes 2.
    pub fn tidy(self) -> Num {
        pack(self.neg, self.exp, &self.d, N - 1)
    }

    /// The whole part, towards zero.
    pub fn trunc(self) -> Num {
        let keep = (self.exp + 1).clamp(0, N as i32) as usize;
        let mut d = self.d;
        d[keep..].fill(0);
        pack(self.neg, self.exp, &d, N)
    }

    /// The nearest whole number (halves away from zero).
    pub fn round(self) -> Num {
        let half = Num { neg: self.neg, exp: -1, d: { let mut d = [0; N]; d[0] = BASE as u32 / 2; d } };
        self.add(half).trunc()
    }

    /// The value as a whole number, if it is one (the rounding of the last digits forgiven) and fits.
    pub fn as_int(self) -> Option<i64> {
        let t = self.tidy();
        if t.trunc() == t { t.to_i64() } else { None }
    }

    /// The whole part, if it fits 64 bits.
    pub fn to_i64(self) -> Option<i64> {
        if self.exp > 2 {
            return None;
        }
        let m = (0..=self.exp.max(-1)).fold(0i128, |m, i| m * i128::from(BASE) + i128::from(self.d[i as usize]));
        i64::try_from(if self.neg { -m } else { m }).ok()
    }

    /// The decimal exponent of the first digit (0 for 1 to 9.99, and for zero).
    pub fn e10(self) -> i32 {
        if self.is_zero() { 0 } else { self.exp * 9 + self.d[0].ilog10() as i32 }
    }

    /// Too large is an error, too small is zero: every operation of an expression ends here.
    pub fn check(self) -> Result<Num, Err> {
        match self.e10() {
            e if e > MAX_E10 => Err(Err::Overflow),
            e if e < -MAX_E10 => Ok(Num::ZERO),
            _ => Ok(self),
        }
    }

    /// The first `k` significant digits, rounded (halves away from zero), without the zeros at their end, and the exponent of the first.
    pub fn digits(self, k: usize) -> (String, i32) {
        if self.is_zero() {
            return ("0".into(), 0);
        }
        let mut s: Vec<u8> = self.d[0].to_string().into_bytes();
        for x in &self.d[1..] {
            s.extend(format!("{x:09}").bytes());
        }
        let mut e = self.e10();
        if s.len() > k {
            let up = s[k] >= b'5';
            s.truncate(k);
            if up {
                while s.last() == Some(&b'9') {
                    s.pop();
                }
                match s.last_mut() {
                    Some(x) => *x += 1,
                    None => {
                        s.push(b'1');
                        e += 1;
                    }
                }
            }
        }
        while s.len() > 1 && s.last() == Some(&b'0') {
            s.pop();
        }
        (s.into_iter().map(char::from).collect(), e)
    }

    pub fn to_f64(self) -> f64 {
        let (d, e) = self.digits(20);
        let v: f64 = format!("{}.{}e{e}", &d[..1], &d[1..]).parse().unwrap_or(f64::NAN);
        if self.neg { -v } else { v }
    }

    /// The decimal digits that name `v` (0.1 is 0.1), for the first guess of an iteration; `v` is finite.
    pub fn from_f64(v: f64) -> Num {
        Num::parse(&format!("{v:e}")).unwrap_or(Num::ZERO)
    }

    /// Every digit, as `parse` reads it: the settings file.
    pub fn full(self) -> String {
        let (d, e) = self.digits(9 * N);
        format!("{}{}.{}e{e}", if self.neg { "-" } else { "" }, &d[..1], &d[1..])
    }

    /// `-12.5`, `.5`, `1.5e-7`: a decimal dot, no grouping.
    pub fn parse(s: &str) -> Option<Num> {
        let (neg, s) = s.strip_prefix('-').map_or((false, s), |r| (true, r));
        let (m, e) = s.split_once(['e', 'E']).map_or(Some((s, 0)), |(m, e)| Some((m, e.parse::<i32>().ok()?)))?;
        let (whole, frac) = m.split_once('.').unwrap_or((m, ""));
        let mut d: Vec<u8> = whole.bytes().chain(frac.bytes()).collect();
        if d.is_empty() || d.len() > 4000 || e.abs() > 2 * MAX_E10 || !d.iter().all(u8::is_ascii_digit) {
            return None;
        }
        // whole limbs: the exponent a multiple of 9, the digits a multiple of 9 long
        let p = e - frac.len() as i32;
        d.extend(std::iter::repeat_n(b'0', p.rem_euclid(9) as usize));
        let pad = d.len().next_multiple_of(9) - d.len();
        d.splice(0..0, std::iter::repeat_n(b'0', pad));
        let v: Vec<u32> = d.chunks(9).map(|c| c.iter().fold(0, |n, &b| n * 10 + u32::from(b - b'0'))).collect();
        Some(pack(neg, p.div_euclid(9) + v.len() as i32 - 1, &v, N))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> Num {
        Num::parse(s).unwrap()
    }

    #[test]
    fn numbers_survive_reading_and_writing() {
        for s in ["0", "1", "-12.5", "0.1", ".5", "123456789012345678901234567890", "1e-40", "9.99e9999", "-0.000000001234567891"] {
            assert_eq!(n(&n(s).full()), n(s), "{s}");
        }
        assert_eq!(n("1200").digits(15), ("12".into(), 3));
        assert_eq!(n("0.00999").digits(2), ("1".into(), -2), "the carry makes a new digit");
        assert_eq!(n("999999999999999999").digits(15), ("1".into(), 18));
        assert!(["", ".", "1.2.3", "1e", "x", "1 2"].iter().all(|s| Num::parse(s).is_none()));
        assert_eq!(n("-0"), Num::ZERO);
    }

    #[test]
    fn decimal_sums_are_exact() {
        assert_eq!(n("0.1").add(n("0.2")), n("0.3"));
        assert_eq!(n("999999999").add(Num::ONE), n("1000000000"));
        assert_eq!(n("1000000000").sub(Num::ONE), n("999999999"));
        assert_eq!(n("1e30").sub(n("1e-9")), n("999999999999999999999999999999.999999999"));
        assert_eq!(n("5").sub(n("7.25")), n("-2.25"));
        assert_eq!(n("123456789123456789").mul(n("987654321987654321")), n("121932631356500531347203169112635269"));
    }

    #[test]
    fn quotients_are_exact_when_they_can_be() {
        for (a, b, q) in [("6", "3", "2"), ("1", "8", "0.125"), ("121932631356500531347203169112635269", "987654321987654321", "123456789123456789"), ("1e18", "1000000001e9", "0.999999999000000000999999999000000000999999999000000000999999999000000001")] {
            assert_eq!(n(a).div(n(b)).unwrap().tidy(), n(q).tidy(), "{a} / {b}");
        }
        assert_eq!(n("999999999999999999999").div(n("999999999999999999999")), Ok(Num::ONE));
        assert_eq!(Num::ONE.div(Num::ZERO), Err(Err::DivZero));
    }

    #[test]
    fn what_cancels_is_zero() {
        let third = Num::ONE.div(n("3")).unwrap();
        assert!(third.mul(n("3")).sub(Num::ONE).is_zero());
        // but a difference that was typed stays
        assert_eq!(n("1.0000000000000000000000000000001").sub(Num::ONE), n("1e-31"));
    }

    #[test]
    fn whole_numbers() {
        assert_eq!(n("9223372036854775807").as_int(), Some(i64::MAX));
        assert_eq!(n("-9223372036854775808").as_int(), Some(i64::MIN));
        assert_eq!(n("9223372036854775808").as_int(), None);
        assert_eq!(n("2.5").as_int(), None);
        assert_eq!((n("-2.5").trunc(), n("-2.5").round(), n("0.4").round()), (n("-2"), n("-3"), Num::ZERO));
        assert_eq!(n("-2.9").to_i64(), Some(-2));
        assert_eq!(n("0.9").to_i64(), Some(0));
        assert_eq!(Num::from_i64(i64::MIN), n("-9223372036854775808"));
    }
}
