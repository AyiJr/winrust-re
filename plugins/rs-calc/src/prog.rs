//! The programmer's arithmetic: whole numbers of 8, 16, 32 or 64 bits in two's complement, exact, and wrapped after every operation as Windows'
//! calculator does. A value is kept in an `i64` with its sign extended. The shift to the right keeps the sign; a shift by less than 0 or by the word's width or
//! more has no answer (Windows says the same). Division goes towards zero, and the remainder has the sign of what is divided.
use crate::expr::{Arith, Op, Tok, typed};
use crate::num::Err;

/// The four words, their width in bits.
pub const WORDS: [(&str, u32); 4] = [("QWORD", 64), ("DWORD", 32), ("WORD", 16), ("BYTE", 8)];
/// The four bases.
pub const BASES: [(&str, u32); 4] = [("HEX", 16), ("DEC", 10), ("OCT", 8), ("BIN", 2)];

/// The lowest `bits` of `v`, the top one of them taken for the sign.
pub fn wrap(v: i64, bits: u32) -> i64 {
    v << (64 - bits) >> (64 - bits)
}

/// The same bits without a sign.
pub fn unsigned(v: i64, bits: u32) -> u64 {
    v as u64 & (u64::MAX >> (64 - bits))
}

/// `v` in `base`, digits only: a decimal number has its sign, the other bases show the bits of the word.
pub fn text(v: i64, base: u32, bits: u32) -> String {
    let u = unsigned(v, bits);
    match base {
        16 => format!("{u:X}"),
        8 => format!("{u:o}"),
        2 => format!("{u:b}"),
        _ => v.to_string(),
    }
}

/// Whether the digits `s` still fit the word; a decimal number is signed, and one that follows a minus may be one larger.
pub fn fits(s: &str, base: u32, bits: u32, minus: bool) -> bool {
    let max = if base == 10 { (u64::MAX >> (65 - bits)) + u64::from(minus) } else { u64::MAX >> (64 - bits) };
    u64::from_str_radix(s, base).is_ok_and(|v| v <= max)
}

/// The arithmetic of a word of `bits` bits, its numbers typed in `base`.
pub struct Word {
    pub bits: u32,
    pub base: u32,
}

impl Arith for Word {
    type V = i64;

    fn number(&self, t: &[Tok]) -> Result<i64, Err> {
        match t {
            [Tok::Int(v)] => Ok(wrap(*v, self.bits)),
            _ => typed(t).and_then(|s| u64::from_str_radix(&s, self.base).ok()).map(|v| wrap(v as i64, self.bits)).ok_or(Err::Syntax),
        }
    }

    fn bin(&self, op: Op, a: i64, b: i64) -> Result<i64, Err> {
        let by = || u32::try_from(b).ok().filter(|&n| n < self.bits).ok_or(Err::Domain);
        let v = match op {
            Op::Add => a.wrapping_add(b),
            Op::Sub => a.wrapping_sub(b),
            Op::Mul => a.wrapping_mul(b),
            Op::Div | Op::Mod if b == 0 => return Err(Err::DivZero),
            Op::Div => a.wrapping_div(b),
            Op::Mod => a.wrapping_rem(b),
            Op::Shl => a << by()?,
            Op::Shr => a >> by()?,
            Op::And => a & b,
            Op::Or => a | b,
            Op::Xor => a ^ b,
            Op::Nand => !(a & b),
            Op::Nor => !(a | b),
            Op::Xnor => !(a ^ b),
            Op::Pow => return Err(Err::Syntax),
        };
        Ok(wrap(v, self.bits))
    }

    fn neg(&self, v: i64) -> i64 {
        wrap(v.wrapping_neg(), self.bits)
    }

    fn special(&self, t: Tok, v: Option<i64>) -> Result<i64, Err> {
        match (t, v) {
            (Tok::Not, Some(v)) => Ok(wrap(!v, self.bits)),
            _ => Err(Err::Syntax),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::eval;
    use crate::locale::{Loc, read};

    fn calc(src: &str, base: u32, bits: u32) -> Result<String, Err> {
        let t = read(src, &Loc::plain(), Some(base)).ok_or(Err::Syntax)?;
        eval(&Word { bits, base }, &t).map(|v| text(v, base, bits))
    }

    #[test]
    fn the_edges_of_the_words() {
        for (src, base, bits, want) in [
            ("127+1", 10, 8, "-128"),
            ("-128-1", 10, 8, "127"),
            ("32767+1", 10, 16, "-32768"),
            ("2147483647+1", 10, 32, "-2147483648"),
            ("9223372036854775807+1", 10, 64, "-9223372036854775808"),
            ("-9223372036854775808-1", 10, 64, "9223372036854775807"),
            ("-9223372036854775808/-1", 10, 64, "-9223372036854775808"),
            ("-128/-1", 10, 8, "-128"),
            ("9223372036854775807*2", 10, 64, "-2"),
            ("100*3", 10, 8, "44"),
            ("FF+1", 16, 8, "0"),
            ("FFFFFFFFFFFFFFFF+2", 16, 64, "1"),
            ("7F+1", 16, 8, "80"),
            ("0-1", 16, 16, "FFFF"),
            ("0-1", 2, 8, "11111111"),
            ("0-1", 8, 8, "377"),
            ("-1", 16, 64, "FFFFFFFFFFFFFFFF"),
        ] {
            assert_eq!(calc(src, base, bits).as_deref(), Ok(want), "{src} in base {base}, {bits} bits");
        }
    }

    #[test]
    fn bits_and_shifts() {
        for (src, base, bits, want) in [
            ("FF and 3C", 16, 64, "3C"),
            ("F0 or F", 16, 64, "FF"),
            ("FF xor F", 16, 64, "F0"),
            ("F nand 3", 16, 8, "FC"),
            ("F0 nor F", 16, 8, "0"),
            ("F0 xnor FF", 16, 8, "F0"),
            ("~0", 10, 64, "-1"),
            ("~F", 16, 16, "FFF0"),
            ("1<<7", 10, 8, "-128"),
            ("1<<63", 10, 64, "-9223372036854775808"),
            ("3<<7", 16, 8, "80"),
            ("80>>7", 16, 8, "FF"),
            ("-8>>1", 10, 32, "-4"),
            ("1+1<<2", 10, 32, "8"),
            ("1 or 2 and 3 xor 1", 10, 32, "3"),
            ("-7/2", 10, 32, "-3"),
            ("-7 mod 2", 10, 32, "-1"),
            ("7 mod -2", 10, 32, "1"),
            ("2*(3+4)", 10, 32, "14"),
            ("6^3", 10, 32, "5"),
            ("6^3", 10, 32, "5"),
        ] {
            assert_eq!(calc(src, base, bits).as_deref(), Ok(want), "{src} in base {base}, {bits} bits");
        }
        for (src, bits, want) in [("1<<8", 8, Err::Domain), ("1<<64", 64, Err::Domain), ("1>>-1", 64, Err::Domain), ("1/0", 64, Err::DivZero), ("1 mod 0", 64, Err::DivZero), ("5!", 64, Err::Syntax)] {
            assert_eq!(calc(src, 10, bits), Err(want), "{src}");
        }
    }

    #[test]
    fn digits_stop_at_the_width_of_the_word() {
        assert!(fits("FF", 16, 8, false) && !fits("100", 16, 8, false));
        assert!(fits("127", 10, 8, false) && !fits("128", 10, 8, false) && fits("128", 10, 8, true) && !fits("129", 10, 8, true));
        assert!(fits("9223372036854775807", 10, 64, false) && !fits("9223372036854775808", 10, 64, false) && fits("9223372036854775808", 10, 64, true));
        assert!(fits(&"1".repeat(64), 2, 64, false) && !fits(&"1".repeat(65), 2, 64, false));
        assert!(fits("377", 8, 8, false) && !fits("400", 8, 8, false));
    }
}
