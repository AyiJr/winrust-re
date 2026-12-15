//! Finding: every place of a text (no pattern language), with or without the case, a whole word or any part. The places do not overlap:
//! each search goes on after the end of the one before, so "aa" is twice in "aaaa".
use std::sync::OnceLock;

use crate::buffer::Buffer;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub text: String,
    pub case: bool,
    pub word: bool,
}

/// The small letter of every unit, where that is one unit (the length of a text must not change).
fn small() -> &'static [u16] {
    static T: OnceLock<Vec<u16>> = OnceLock::new();
    T.get_or_init(|| {
        (0..=u16::MAX)
            .map(|u| {
                let Some(c) = char::from_u32(u32::from(u)) else { return u };
                let mut l = c.to_lowercase();
                match (l.next(), l.next()) {
                    (Some(a), None) => u16::try_from(u32::from(a)).unwrap_or(u),
                    _ => u,
                }
            })
            .collect()
    })
}

/// The unit is part of a word: a letter, a digit, `_`, a mark over a letter or what joins an emoji, or half of a pair (the scripts beyond the BMP are letters more
/// often than not).
pub fn word_unit(u: u16) -> bool {
    match char::from_u32(u32::from(u)) {
        Some(c) => c.is_alphanumeric() || c == '_' || matches!(u, 0x200D | 0x300..=0x36F | 0xFE00..=0xFE0F),
        None => true,
    }
}

/// Where `q` is in `b`: the start of each place. Every place is as long as the query.
pub fn find_all(b: &Buffer, q: &Query) -> Vec<u32> {
    find_in(b, q, 0..b.len())
}

/// The places that begin in `r`.
pub fn find_in(b: &Buffer, q: &Query, r: std::ops::Range<usize>) -> Vec<u32> {
    let fold = |v: &mut [u16]| {
        if !q.case {
            let t = small();
            v.iter_mut().for_each(|u| *u = t[*u as usize]);
        }
    };
    let mut pat: Vec<u16> = q.text.encode_utf16().collect();
    let mut hits = Vec::new();
    let m = pat.len();
    if m == 0 || m > b.len() {
        return hits;
    }
    let edges = (word_unit(pat[0]), word_unit(pat[m - 1]));
    fold(&mut pat);
    // a window at a time: a unit before it and the query's length after it, so that a place over the edge is seen whole
    const STEP: usize = 32 * 1024;
    let mut win = Vec::with_capacity(STEP + m + 2);
    let (mut at, mut free) = (r.start, r.start);
    while at < r.end {
        let from = at.saturating_sub(1);
        win.clear();
        b.read_into(from..at + STEP + m + 1, &mut win);
        fold(&mut win);
        let stop = (at + STEP).min(r.end);
        let mut i = at.max(free) - from;
        while from + i < stop && i + m <= win.len() {
            let Some(k) = win[i..=win.len() - m].iter().position(|&u| u == pat[0]) else { break };
            i += k;
            if from + i >= stop {
                break;
            }
            let hit = win[i..i + m] == pat[..]
                && (!q.word || ((!edges.0 || i == 0 || !word_unit(win[i - 1])) && (!edges.1 || win.get(i + m).is_none_or(|&u| !word_unit(u)))));
            if hit {
                hits.push((from + i) as u32);
                i += m;
                free = from + i;
            } else {
                i += 1;
            }
        }
        at = stop;
    }
    hits
}

/// The part of `b` from the first of `hits` to the end of the last with every place replaced by `with`: where the part is, and its new text.
pub fn replaced(b: &Buffer, hits: &[u32], len: usize, with: &[u16]) -> Option<(std::ops::Range<usize>, Vec<u16>)> {
    let (first, last) = (*hits.first()? as usize, *hits.last()? as usize + len);
    let mut out = Vec::with_capacity(last - first);
    let mut at = first;
    for &h in hits {
        b.read_into(at..h as usize, &mut out);
        out.extend_from_slice(with);
        at = h as usize + len;
    }
    Some((first..last, out))
}

/// Moves the places after an edit (`old` units at `at` became `new`) and lets go of those it touched, until the text is searched again.
pub fn shift(hits: &mut Vec<u32>, len: usize, at: usize, old: usize, new: usize) {
    hits.retain_mut(|h| {
        let s = *h as usize;
        if s >= at + old {
            *h = (s + new - old) as u32;
            return true;
        }
        s + len <= at
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::tests::Rng;

    fn b(s: &str) -> Buffer {
        Buffer::from_units(&s.encode_utf16().collect::<Vec<_>>())
    }
    fn q(text: &str, case: bool, word: bool) -> Query {
        Query { text: text.into(), case, word }
    }

    #[test]
    fn case_whole_words_and_places_side_by_side() {
        let t = b("Bar bar (bar) rebar bar_x BAR");
        assert_eq!(find_all(&t, &q("bar", false, false)), [0, 4, 9, 16, 20, 26]);
        assert_eq!(find_all(&t, &q("Bar", true, false)), [0]);
        assert_eq!(find_all(&t, &q("bar", false, true)), [0, 4, 9, 26]);
        assert_eq!(find_all(&t, &q("(bar", false, true)), [8], "an edge that is no letter needs none beside it");
        assert_eq!(find_all(&b("aaaaa"), &q("aa", true, false)), [0, 2], "places do not overlap");
        assert_eq!(find_all(&b("ПРИВЕТ, Мир"), &q("мир", false, true)), [8]);
        assert!(find_all(&t, &q("", false, false)).is_empty());
        assert!(find_all(&b("ab"), &q("abc", false, false)).is_empty());
    }

    #[test]
    fn a_long_text_is_searched_as_a_whole() {
        let mut r = Rng(17);
        for round in 0..20 {
            let t: String = (0..70_000 + r.next(9000)).map(|_| if r.next(3) == 0 { 'a' } else { 'b' }).collect();
            for p in ["aa", "aba", "bbbbb"] {
                let want: Vec<u32> = t.match_indices(p).map(|(i, _)| i as u32).collect();
                assert!(find_all(&b(&t), &q(p, true, false)) == want, "round {round} {p}");
            }
        }
    }

    #[test]
    fn replacing_all_is_what_a_string_does() {
        let t = "one bar, two bars\r\nBAR";
        let buf = b(t);
        for (with, case) in [("panel", false), ("", false), ("bar bar", true)] {
            let hits = find_all(&buf, &q("bar", case, false));
            let (r, new) = replaced(&buf, &hits, 3, &with.encode_utf16().collect::<Vec<_>>()).unwrap();
            let mut c = buf.clone();
            c.replace(r, &new);
            let want = if case { t.replace("bar", with) } else { t.replace("bar", with).replace("BAR", with) };
            assert_eq!(String::from_utf16(&c.read(0..c.len())).unwrap(), want);
        }
        assert!(replaced(&buf, &[], 3, &[]).is_none());
    }

    #[test]
    fn places_move_with_an_edit_before_them() {
        let mut h = vec![0, 10, 20];
        shift(&mut h, 3, 11, 1, 4);
        assert_eq!(h, [0, 23], "the one the edit touched is gone until the next search");
    }
}
