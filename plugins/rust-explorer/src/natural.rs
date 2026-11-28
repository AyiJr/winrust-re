// Natural order of names, the way Explorer lists them ("file2" before "file10"), without allocating: the sort calls this
// O(n log n) times, and the old key lowercased both names (up to four Strings) on every single comparison.
use std::cmp::Ordering;

/// Lower case of one character without building a String: ASCII fast, the rest by the first char of its lower-case mapping
/// (enough to make "Ä" meet "ä" and "Я" meet "я"; the few letters that lower to several chars still compare consistently).
fn fold(c: char) -> char {
    if c.is_ascii() { c.to_ascii_lowercase() } else { c.to_lowercase().next().unwrap_or(c) }
}

/// Symbols and spaces list before digits and digits before letters, as in Explorer ("_x" and "(a)" come first, "1" before "a"); by
/// code point "_" would land between the upper and the lower case letters and after the digits.
fn class(c: char) -> u8 {
    if !c.is_alphanumeric() { 0 } else if c.is_ascii_digit() { 1 } else { 2 }
}

/// Length of the run of ASCII digits at the start of `s` (in bytes, which are chars for digits).
fn digits(s: &str) -> usize {
    s.bytes().take_while(u8::is_ascii_digit).count()
}

/// Compares two names like `StrCmpLogicalW`: runs of digits count by their value (any length, so no overflow), everything else
/// character by character without regard to case. "file2" < "file10", "File2" == "file2" in the first pass, "a01" and "a1" are the
/// same number and then the shorter spelling goes first. Names that differ only in case are told apart last (by code point), so
/// the order is total and a sort of them is deterministic.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a, b);
    // the first difference in the spelling of equal numbers ("01" vs "1"), used only when nothing else differs
    let mut zeros = Ordering::Equal;
    loop {
        match (x.chars().next(), y.chars().next()) {
            (None, None) => return zeros.then_with(|| a.cmp(b)),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let (n, m) = (digits(x), digits(y));
                let (run_x, run_y) = (&x[..n], &y[..m]);
                // the value: no leading zeros, then the longer run is the bigger number, equal lengths compare as text
                let (vx, vy) = (run_x.trim_start_matches('0'), run_y.trim_start_matches('0'));
                match vx.len().cmp(&vy.len()).then_with(|| vx.cmp(vy)) {
                    Ordering::Equal => {
                        if zeros == Ordering::Equal {
                            zeros = n.cmp(&m);
                        }
                    }
                    o => return o,
                }
                (x, y) = (&x[n..], &y[m..]);
            }
            (Some(c), Some(d)) => {
                match (class(c), fold(c)).cmp(&(class(d), fold(d))) {
                    Ordering::Equal => {}
                    o => return o,
                }
                (x, y) = (&x[c.len_utf8()..], &y[d.len_utf8()..]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(names: &[&str]) -> Vec<String> {
        let mut v: Vec<String> = names.iter().map(|s| (*s).to_string()).collect();
        v.sort_by(|a, b| natural_cmp(a, b));
        v
    }

    #[test]
    fn numbers_inside_names_count_by_value() {
        assert_eq!(sorted(&["file10", "file2", "file1", "file20", "file3"]), ["file1", "file2", "file3", "file10", "file20"]);
        assert_eq!(sorted(&["img 100.png", "img 9.png", "img 10.png"]), ["img 9.png", "img 10.png", "img 100.png"]);
        // several runs in one name: the first difference decides
        assert_eq!(sorted(&["s2e10", "s2e9", "s10e1", "s1e20"]), ["s1e20", "s2e9", "s2e10", "s10e1"]);
        assert_eq!(natural_cmp("a1b", "a1c"), Ordering::Less);
    }

    #[test]
    fn a_run_of_digits_of_any_length_does_not_overflow() {
        let big = "9".repeat(60);
        let bigger = format!("1{}", "0".repeat(60));
        assert_eq!(natural_cmp(&format!("x{big}"), &format!("x{bigger}")), Ordering::Less);
        assert_eq!(natural_cmp(&format!("x{bigger}"), &format!("x{big}")), Ordering::Greater);
    }

    #[test]
    fn leading_zeros_do_not_change_the_value_but_break_ties() {
        assert_eq!(natural_cmp("a007", "a8"), Ordering::Less); // 7 < 8
        assert_eq!(natural_cmp("a010", "a9"), Ordering::Greater); // 10 > 9
        assert_eq!(natural_cmp("a1", "a01"), Ordering::Less); // same number: the shorter spelling first
        assert_eq!(natural_cmp("a01", "a1"), Ordering::Greater);
        assert_eq!(natural_cmp("a001", "a01"), Ordering::Greater);
        assert_eq!(natural_cmp("a00", "a0"), Ordering::Greater);
        // the tie only counts when nothing later differs
        assert_eq!(natural_cmp("a01b", "a1c"), Ordering::Less);
        assert_eq!(natural_cmp("a1c", "a01b"), Ordering::Greater);
    }

    #[test]
    fn case_does_not_matter_until_nothing_else_differs() {
        assert_eq!(natural_cmp("Apple", "apple2"), Ordering::Less);
        assert_eq!(natural_cmp("BANANA", "apple"), Ordering::Greater);
        assert_eq!(natural_cmp("abc", "ABD"), Ordering::Less);
        assert_ne!(natural_cmp("File", "file"), Ordering::Equal); // told apart last
        assert_eq!(natural_cmp("File", "File"), Ordering::Equal);
        assert_eq!(natural_cmp("File", "file"), natural_cmp("file", "File").reverse());
    }

    #[test]
    fn letters_outside_ascii_fold_too_and_do_not_split_a_character() {
        assert_eq!(natural_cmp("Ärger 2", "ärger 10"), Ordering::Less);
        assert_eq!(natural_cmp("Я2", "я10"), Ordering::Less);
        assert_eq!(natural_cmp("я10", "Я2"), Ordering::Greater);
        assert_eq!(sorted(&["Файл 10", "файл 2", "Файл 1"]), ["Файл 1", "файл 2", "Файл 10"]);
        assert_eq!(natural_cmp("日本2", "日本10"), Ordering::Less);
        assert_eq!(natural_cmp("é1", "é2"), Ordering::Less);
        // a multi-byte character against a digit or an ASCII letter: no slicing in the middle of a char
        assert_eq!(natural_cmp("1", "é"), Ordering::Less);
        assert_eq!(natural_cmp("é", "z"), Ordering::Greater);
    }

    #[test]
    fn empty_and_prefix_names() {
        assert_eq!(natural_cmp("", ""), Ordering::Equal);
        assert_eq!(natural_cmp("", "a"), Ordering::Less);
        assert_eq!(natural_cmp("a", ""), Ordering::Greater);
        assert_eq!(natural_cmp("file", "file1"), Ordering::Less);
        assert_eq!(natural_cmp("file1", "file"), Ordering::Greater);
        assert_eq!(natural_cmp("file1.txt", "file1"), Ordering::Greater);
    }

    #[test]
    fn digits_before_letters_and_symbols_before_digits() {
        assert_eq!(sorted(&["b", "2", "a", "10", "_x", "1"]), ["_x", "1", "2", "10", "a", "b"]);
    }

    #[test]
    fn it_is_a_total_order_on_a_mixed_list() {
        let names = ["a", "A", "a1", "a01", "a2", "a10", "b", "B1", "é", "É", "1", "01", "", "z9z", "z09z"];
        for a in names {
            assert_eq!(natural_cmp(a, a), Ordering::Equal);
            for b in names {
                assert_eq!(natural_cmp(a, b), natural_cmp(b, a).reverse(), "{a:?} vs {b:?}");
                for c in names {
                    if natural_cmp(a, b) != Ordering::Greater && natural_cmp(b, c) != Ordering::Greater {
                        assert_ne!(natural_cmp(a, c), Ordering::Greater, "{a:?} {b:?} {c:?}");
                    }
                }
            }
        }
    }
}
