//! The terminal's own `help` (the welcome says "Type help to see what works here"): what to try and the keys of the block view. It is
//! a block the terminal writes itself, not the shell's `help` (which is PowerShell's manual and its pager); its lines are made by the
//! terminal's own parser from text with colours, so they are cells as any output is.
use crate::vt::grid::Cell;
use crate::vt::term::Term;

/// The commands to try and the keys, each with what it does.
const TRY: &[(&str, &str)] = &[
    ("ls", "list this folder"),
    ("cd <folder>", "go to a folder (Tab completes it)"),
    ("cat <file>", "show a file"),
    ("git status", "what changed in the repository"),
    ("ping <host>", "check the network (Ctrl+C stops it)"),
    ("clear", "clear the blocks"),
];
const KEYS: &[(&str, &str)] = &[
    ("Tab", "complete a command or a path"),
    ("\u{2191} \u{2193}", "the commands you ran before"),
    ("\u{2192}", "take the grey suggestion"),
    ("Ctrl+R", "search what you ran"),
    ("Ctrl+\u{2191} \u{2193}", "select a block; Enter runs it again"),
    ("Ctrl+Shift+P", "everything the window can do"),
    ("Ctrl+F", "find in the output"),
    ("Ctrl+L", "clear the blocks"),
    ("Ctrl+C", "stop what runs"),
];

/// Whether a line typed in the composer is one the terminal answers itself rather than the shell: `help`, and `clear` / `cls`, which
/// clear the blocks (the shell's own clearing would only clear a screen that is not shown).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Own {
    Help,
    Clear,
}

#[must_use]
pub fn own(cmd: &str) -> Option<Own> {
    match cmd.trim().to_ascii_lowercase().as_str() {
        "help" | "?" => Some(Own::Help),
        "clear" | "cls" => Some(Own::Clear),
        _ => None,
    }
}

/// The text of the help with its colours: a grey heading, the commands in cyan, what they do in grey.
fn text() -> String {
    let mut s = String::new();
    for (title, rows) in [("Try these:", TRY), ("Keys:", KEYS)] {
        s += &format!("\x1b[90m{title}\x1b[0m\r\n");
        for (k, v) in rows {
            let pad = 16usize.saturating_sub(unicode_width::UnicodeWidthStr::width(*k));
            s += &format!("  \x1b[1;36m{k}\x1b[0m{}\x1b[90m{v}\x1b[0m\r\n", " ".repeat(pad));
        }
    }
    s
}

/// The lines of the help as cells, `cols` wide.
#[must_use]
pub fn lines(cols: usize) -> Vec<Vec<Cell>> {
    let n = TRY.len() + KEYS.len() + 2;
    let mut t = Term::new(cols.max(40), n + 1);
    t.feed(text().as_bytes());
    (t.first_line()..t.first_line() + n as u64).filter_map(|l| t.line(l).map(<[Cell]>::to_vec)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line_text(cells: &[Cell]) -> String {
        cells.iter().filter(|c| c.width > 0).map(|c| c.ch).collect::<String>().trim_end().to_owned()
    }

    #[test]
    fn help_and_clear_are_the_terminal_s_own_and_nothing_else_is() {
        assert_eq!(own("help"), Some(Own::Help));
        assert_eq!(own(" HELP "), Some(Own::Help));
        assert_eq!(own("cls"), Some(Own::Clear));
        assert_eq!(own("clear"), Some(Own::Clear));
        assert_eq!(own("help cd"), None, "the shell's help about a command is the shell's");
        assert_eq!(own("Get-Help"), None);
    }

    #[test]
    fn the_help_is_lines_of_coloured_cells() {
        let l = lines(100);
        assert_eq!(l.len(), TRY.len() + KEYS.len() + 2);
        assert_eq!(line_text(&l[0]), "Try these:");
        assert!(line_text(&l[1]).starts_with("  ls") && line_text(&l[1]).ends_with("list this folder"));
        assert_eq!(l[1][2].pen.fg, crate::vt::grid::Color::Indexed(6), "a command is cyan");
        assert!(l.iter().any(|x| line_text(x).contains("Ctrl+R")));
    }
}
