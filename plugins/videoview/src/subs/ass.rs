//! Step 1.6. The `.ass` / `.ssa` parser: the Dialogue lines as plain text, with no styling.
//!
//! Only the `[Events]` section is read. Its `Format:` line names the columns (`Start`, `End` and `Text` are the ones that matter, wherever
//! they are; the last column, `Text`, keeps its commas), and each `Dialogue:` line is one cue. Override blocks (`{\an8\b1}`) are dropped,
//! `\N` is a line break, `\h` a space. A line that draws a vector shape (`{\p1}`) is not text and is skipped. Styles, positions and
//! karaoke are not shown: the mockup does not show them either (PLAN 2.3).
use super::{normalise, parse_time, tidy};
use crate::types::Cue;

/// The columns of an ASS `[Events]` section when its `Format:` line is missing.
const DEFAULT_FORMAT: &str = "Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text";

/// Where `Start`, `End` and `Text` are among the columns, and how many columns there are.
struct Columns {
    start: usize,
    end: usize,
    text: usize,
    count: usize,
}

fn columns(format: &str) -> Option<Columns> {
    let names: Vec<String> = format.split(',').map(|c| c.trim().to_ascii_lowercase()).collect();
    let at = |n: &str| names.iter().position(|c| c == n);
    Some(Columns { start: at("start")?, end: at("end")?, text: at("text")?, count: names.len() })
}

/// A Dialogue line's text as plain text, or `None` for a line that draws a shape.
fn plain(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                let mut block = String::new();
                for b in chars.by_ref() {
                    if b == '}' {
                        break;
                    }
                    block.push(b);
                }
                // `\p1` and up turn the drawing mode on; `\pos`, `\pbo` and `\p0` do not
                if block.split('\\').skip(1).any(|o| o.strip_prefix('p').and_then(|d| d.chars().next()).is_some_and(|d| d.is_ascii_digit() && d != '0')) {
                    return None;
                }
            }
            '\\' => match chars.peek() {
                Some('N') => {
                    chars.next();
                    out.push('\n');
                }
                Some('n' | 'h') => {
                    chars.next();
                    out.push(' ');
                }
                _ => out.push('\\'),
            },
            _ => out.push(c),
        }
    }
    Some(tidy(&out))
}

/// The cues of an ASS or SSA file's text, in file order; a cue whose text comes out empty is still returned (`Subs::new` drops it).
pub fn parse(text: &str) -> Vec<Cue> {
    let mut cues = Vec::new();
    let mut in_events = false;
    let mut cols = columns(DEFAULT_FORMAT);
    for raw in normalise(text).lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            in_events = line.eq_ignore_ascii_case("[events]");
            continue;
        }
        if !in_events {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else { continue };
        match key.trim().to_ascii_lowercase().as_str() {
            "format" => cols = columns(value),
            "dialogue" => {
                let Some(c) = &cols else { continue };
                let fields: Vec<&str> = value.trim_start().splitn(c.count, ',').collect();
                if fields.len() < c.count {
                    continue;
                }
                let (Some(start), Some(end)) = (parse_time(fields[c.start]), parse_time(fields[c.end])) else { continue };
                if let Some(text) = plain(fields[c.text]) {
                    cues.push(Cue { start, end, text });
                }
            }
            _ => {}
        }
    }
    cues
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Secs;

    fn cue(start: Secs, end: Secs, text: &str) -> Cue {
        Cue { start, end, text: text.into() }
    }

    const HEAD: &str = "[Script Info]\nTitle: x\n\n[V4+ Styles]\nFormat: Name, Fontname\nStyle: Default,Arial\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";

    #[test]
    fn dialogue_lines_become_plain_cues() {
        let text = format!("{HEAD}Dialogue: 0,0:00:01.00,0:00:02.50,Default,,0,0,0,,Hello\nDialogue: 0,0:01:00.25,0:01:03.00,Default,Bob,0,0,0,,Two\\Nlines\n");
        assert_eq!(parse(&text), vec![cue(1.0, 2.5, "Hello"), cue(60.25, 63.0, "Two\nlines")]);
    }

    #[test]
    fn the_text_column_keeps_its_commas_and_loses_its_overrides() {
        let text = format!("{HEAD}Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{{\\an8\\b1}}Well, {{\\i1}}yes{{\\i0}}, of course\\hnow\\nreally\n");
        assert_eq!(parse(&text), vec![cue(1.0, 2.0, "Well, yes, of course now really")]);
    }

    #[test]
    fn the_columns_are_found_by_name_wherever_they_are() {
        // an SSA file: Marked instead of Layer, the columns in another order
        let text = "[Events]\nFormat: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: Marked=0,0:00:05.00,0:00:06.00,Default,,0,0,0,,ssa\n";
        assert_eq!(parse(text), vec![cue(5.0, 6.0, "ssa")]);
        let text = "[Events]\nFormat: End, Start, Text\nDialogue: 0:00:02.00,0:00:01.00,swapped, with a comma\n";
        assert_eq!(parse(text), vec![cue(1.0, 2.0, "swapped, with a comma")]);
    }

    #[test]
    fn a_file_with_no_format_line_uses_the_usual_columns() {
        let text = "[Events]\nDialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,bare\n";
        assert_eq!(parse(text), vec![cue(1.0, 2.0, "bare")]);
    }

    #[test]
    fn only_dialogue_in_the_events_section_is_a_cue() {
        let text = format!(
            "[Script Info]\nDialogue: 0,0:00:09.00,0:00:10.00,Default,,0,0,0,,not in events\n{HEAD}Comment: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,a comment\nDialogue: 0,0:00:03.00,0:00:04.00,Default,,0,0,0,,real\n[Fonts]\nDialogue: 0,0:00:05.00,0:00:06.00,Default,,0,0,0,,after events\n"
        );
        assert_eq!(parse(&text), vec![cue(3.0, 4.0, "real")]);
    }

    #[test]
    fn drawings_are_not_text_but_positions_are() {
        let text = format!(
            "{HEAD}Dialogue: 0,0:00:01.00,0:00:02.00,Sign,,0,0,0,,{{\\p1}}m 0 0 l 100 0 100 100{{\\p0}}\nDialogue: 0,0:00:03.00,0:00:04.00,Default,,0,0,0,,{{\\pos(10,20)\\an5}}placed\nDialogue: 0,0:00:05.00,0:00:06.00,Default,,0,0,0,,{{\\p0}}flat\n"
        );
        assert_eq!(parse(&text), vec![cue(3.0, 4.0, "placed"), cue(5.0, 6.0, "flat")]);
    }

    #[test]
    fn broken_lines_are_skipped_and_the_rest_is_read() {
        let text = format!("{HEAD}Dialogue: 0,0:00:01.00\nDialogue: 0,bad,0:00:02.00,Default,,0,0,0,,x\nDialogue: 0,0:00:03.00,0:00:04.00,Default,,0,0,0,,ok\r\n");
        assert_eq!(parse(&text), vec![cue(3.0, 4.0, "ok")]);
        assert!(parse("").is_empty());
        // a backslash that is not a code stays
        let text = format!("{HEAD}Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,C:\\temp\n");
        assert_eq!(parse(&text), vec![cue(1.0, 2.0, "C:\\temp")]);
    }
}
