//! Step 1.6. The `.srt` parser: bytes of text to `Vec<Cue>`; tags and positions dropped.
//!
//! A cue is a timing line (`00:01:02,500 --> 00:01:05,000`, optionally followed by positions) and the lines under it up to a blank line.
//! Files in the wild are loose, so the parser forgives: a missing or odd cue number, a `.` for the `,`, a cue that is not followed by a
//! blank line before the next timing line, `\r` or `\r\n` line breaks. The text loses `<i>`-style tags and `{\an8}`-style overrides, and
//! `&nbsp;`-style entities are written out.
use super::{normalise, parse_time, tidy};
use crate::types::{Cue, Secs};

/// The two times of a timing line: `start --> end`, and whatever follows the end (positions) ignored.
fn timing(line: &str) -> Option<(Secs, Secs)> {
    let (a, b) = line.split_once("-->")?;
    Some((parse_time(a)?, parse_time(b.split_whitespace().next()?)?))
}

/// The text with tags (`<i>`, `</font>`, `<font color="#fff">`) and overrides (`{\an8}`) taken out. A `<` that does not open a tag
/// ("a < b") and a `{` that does not open an override stay as they are.
fn strip_markup(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(['<', '{']) {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let (opens, close) = if let Some(after) = tail.strip_prefix('<') {
            (after.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!'), '>')
        } else {
            (tail[1..].starts_with('\\'), '}')
        };
        match tail.find(close).filter(|_| opens) {
            Some(j) => rest = &tail[j + 1..],
            None => {
                out.push_str(&tail[..1]);
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")
}

/// A cue being read: its times, and the lines of text so far.
type Open = (Secs, Secs, Vec<String>);

fn close(cues: &mut Vec<Cue>, open: Option<Open>, next_follows: bool) {
    let Some((start, end, mut lines)) = open else { return };
    // with no blank line before the next cue, the last line is that cue's number
    if next_follows && lines.last().is_some_and(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_digit())) {
        lines.pop();
    }
    cues.push(Cue { start, end, text: tidy(&strip_markup(&lines.join("\n"))) });
}

/// The cues of a SubRip file's text, in file order; a cue whose text comes out empty is still returned (`Subs::new` drops it).
pub fn parse(text: &str) -> Vec<Cue> {
    let mut cues = Vec::new();
    let mut open: Option<Open> = None;
    for raw in normalise(text).lines() {
        let line = raw.trim();
        if let Some((start, end)) = timing(line) {
            close(&mut cues, open.take(), true);
            open = Some((start, end, Vec::new()));
        } else if line.is_empty() {
            close(&mut cues, open.take(), false);
        } else if let Some(o) = open.as_mut() {
            o.2.push(line.to_owned());
        }
        // otherwise a cue number, or junk before the first cue
    }
    close(&mut cues, open, false);
    cues
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(start: Secs, end: Secs, text: &str) -> Cue {
        Cue { start, end, text: text.into() }
    }

    #[test]
    fn a_plain_file() {
        let text = "1\n00:00:01,000 --> 00:00:02,500\nHello\n\n2\n00:00:03,000 --> 00:01:04,250\nTwo lines\nof text\n\n";
        assert_eq!(parse(text), vec![cue(1.0, 2.5, "Hello"), cue(3.0, 64.25, "Two lines\nof text")]);
    }

    #[test]
    fn windows_and_old_line_breaks_and_a_mark() {
        let crlf = "\u{feff}1\r\n00:00:01,000 --> 00:00:02,000\r\nA\r\nB\r\n\r\n2\r\n00:00:03,000 --> 00:00:04,000\r\nC\r\n";
        assert_eq!(parse(crlf), vec![cue(1.0, 2.0, "A\nB"), cue(3.0, 4.0, "C")]);
        let cr = "1\r00:00:01,000 --> 00:00:02,000\rA\r\r2\r00:00:03,000 --> 00:00:04,000\rB";
        assert_eq!(parse(cr), vec![cue(1.0, 2.0, "A"), cue(3.0, 4.0, "B")]);
    }

    #[test]
    fn tags_overrides_and_entities_are_dropped() {
        let text = "1\n00:00:01,000 --> 00:00:02,000\n<i>Hello</i>, <font color=\"#ff0\">you</font>\n{\\an8}Top &amp; &lt;bottom&gt;&nbsp;line\n\n";
        assert_eq!(parse(text), vec![cue(1.0, 2.0, "Hello, you\nTop & <bottom> line")]);
        // a less-than sign and a brace that are text stay
        let text = "1\n00:00:01,000 --> 00:00:02,000\n2 < 3 and {x} and 5 <\n";
        assert_eq!(parse(text), vec![cue(1.0, 2.0, "2 < 3 and {x} and 5 <")]);
    }

    #[test]
    fn a_loose_file_is_still_read() {
        // no cue numbers, a dot for the comma, positions after the end time, a short time without hours
        let text = "00:00:01.5 --> 00:00:02.5 X1:100 X2:200 Y1:50 Y2:80\nA\n\n01:03,000 --> 01:04,000\nB\n";
        assert_eq!(parse(text), vec![cue(1.5, 2.5, "A"), cue(63.0, 64.0, "B")]);
        // no blank line between cues: the number of the next one is not text of this one
        let text = "1\n00:00:01,000 --> 00:00:02,000\nA\n2\n00:00:03,000 --> 00:00:04,000\nB\n";
        assert_eq!(parse(text), vec![cue(1.0, 2.0, "A"), cue(3.0, 4.0, "B")]);
        // text that is only a number is kept when a blank line follows it
        let text = "1\n00:00:01,000 --> 00:00:02,000\n42\n\n";
        assert_eq!(parse(text), vec![cue(1.0, 2.0, "42")]);
    }

    #[test]
    fn junk_and_broken_timing_lines_are_skipped() {
        assert!(parse("").is_empty());
        assert!(parse("WEBVTT\n\nnot a subtitle file\n").is_empty());
        // a timing line that cannot be read leaves its text without a cue to belong to
        let text = "1\n00:00:xx,000 --> 00:00:02,000\nlost\n\n2\n00:00:03,000 --> 00:00:04,000\nkept\n";
        assert_eq!(parse(text), vec![cue(3.0, 4.0, "kept")]);
        // an empty cue comes out with no text, for Subs to drop
        let text = "1\n00:00:01,000 --> 00:00:02,000\n<i></i>\n\n";
        assert_eq!(parse(text), vec![cue(1.0, 2.0, "")]);
    }
}
