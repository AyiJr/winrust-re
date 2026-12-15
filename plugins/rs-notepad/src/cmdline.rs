//! The command line, read as Windows' Notepad reads it. Windows may have started us in its place, and then the old program's own name
//! is our first argument: `rs-notepad.exe "C:\Windows\System32\notepad.exe" <what was asked of it>` (or the bare `notepad`, as it was typed).
use crate::encoding::Enc;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Start {
    /// The files, as they were written.
    pub files: Vec<String>,
    /// `/A` and `/W`: ANSI, or UTF-16 LE, whatever the file looks like.
    pub force: Option<Enc>,
    /// `/P`, or `/PT` with the printer's name.
    pub print: Option<Option<String>>,
    /// The start may be waited for, or asks for more than a tab: a window of its own (see `single`).
    pub alone: bool,
    /// Everything after the name of the program we stand in for, to hand on if our window cannot start.
    pub tail: String,
}

/// The first argument of a command line and the rest: in quotes, or up to a blank.
fn token(s: &str) -> (&str, &str) {
    let s = s.trim_start();
    match s.strip_prefix('"') {
        Some(q) => q.split_once('"').unwrap_or((q, "")),
        None => s.split_at(s.find([' ', '\t']).unwrap_or(s.len())),
    }
}

/// `t` names the program we stand in for: `notepad.exe` in any folder, or the bare name as it is typed.
fn notepad(t: &str) -> bool {
    let t = t.to_ascii_lowercase();
    t == "notepad" || t.rsplit(['\\', '/']).next() == Some("notepad.exe")
}

/// Reads a whole command line (`GetCommandLineW`), our own name included.
pub fn parse(line: &str) -> Start {
    let (_, mut rest) = token(line);
    let mut alone = false;
    if let (first, r) = token(rest)
        && notepad(first)
    {
        rest = r;
        alone = true;
    }
    let mut s = Start { alone, tail: rest.trim().to_owned(), ..Start::default() };
    rest = rest.trim();
    let mut to_printer = false;
    loop {
        let (t, r) = token(rest);
        match t.to_ascii_lowercase().as_str() {
            "/a" => s.force = Some(Enc::Ansi),
            "/w" => s.force = Some(Enc::Utf16Le),
            "/p" => s.print = Some(None),
            "/pt" => (s.print, to_printer) = (Some(None), true),
            "--wait" => {}
            _ => break,
        }
        s.alone = true;
        rest = r.trim_start();
    }
    if to_printer {
        // /PT file printer [driver port]
        let (file, r) = token(rest);
        let (printer, _) = token(r);
        s.files.extend((!file.is_empty()).then(|| file.to_owned()));
        s.print = Some((!printer.is_empty()).then(|| printer.to_owned()));
    } else if rest.starts_with('"') {
        // in quotes: one path, and more of them when several files were handed over
        while rest.starts_with('"') {
            let (t, r) = token(rest);
            s.files.extend((!t.is_empty()).then(|| t.to_owned()));
            rest = r.trim_start();
        }
    } else if !rest.is_empty() {
        // without quotes the whole rest is one path, blanks and all
        s.files.push(rest.to_owned());
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const US: &str = r#""C:\Program Files\rs-notepad\rs-notepad.exe""#;

    fn files(tail: &str) -> Vec<String> {
        parse(&format!("{US} {tail}")).files
    }

    #[test]
    fn the_program_we_stand_in_for_is_taken_off_however_it_is_written() {
        for name in [r#""C:\Windows\System32\notepad.exe""#, r"C:\Windows\system32\NOTEPAD.EXE", "notepad", "notepad.exe", r#""notepad""#] {
            let s = parse(&format!(r"{US} {name} C:\a b.txt"));
            assert_eq!((s.files, s.tail.as_str()), (vec![r"C:\a b.txt".to_string()], r"C:\a b.txt"), "{name}");
            assert!(s.alone, "a program may wait for it");
            assert_eq!(parse(&format!("{US} {name}")), Start { alone: true, ..Start::default() }, "{name} alone");
        }
        // a file that is only called so, opened from a folder
        assert_eq!(files(r#""D:\docs\notepad""#), [r"D:\docs\notepad"]);
        assert_eq!(files(r#""D:\docs\my notepad.exe notes.txt""#), [r"D:\docs\my notepad.exe notes.txt"]);
        assert_eq!(parse("rs-notepad.exe"), Start::default());
    }

    #[test]
    fn a_path_without_quotes_is_one_path() {
        assert_eq!(files(r"C:\My Documents\to do  list.txt "), [r"C:\My Documents\to do  list.txt"]);
        assert_eq!(files("C:/repo/.git/COMMIT_EDITMSG"), ["C:/repo/.git/COMMIT_EDITMSG"]);
        assert_eq!(files(r#""C:\a b.txt" "D:\c.txt""#), [r"C:\a b.txt", r"D:\c.txt"]);
        assert_eq!(files(r#""C:\never closed.txt"#), [r"C:\never closed.txt"]);
        assert!(files("  ").is_empty() && files(r#""""#).is_empty());
    }

    #[test]
    fn the_switches_come_first() {
        let s = parse(&format!(r"{US} notepad.exe /A C:\x y.txt"));
        assert_eq!((s.force, s.files), (Some(Enc::Ansi), vec![r"C:\x y.txt".to_string()]));
        assert_eq!(parse(&format!(r"{US} /w a.txt")).force, Some(Enc::Utf16Le));
        assert_eq!(parse(&format!(r#"{US} /p "C:\a b.txt""#)), Start { files: vec![r"C:\a b.txt".into()], print: Some(None), alone: true, tail: r#"/p "C:\a b.txt""#.into(), ..Start::default() });
        let pt = parse(&format!(r#"{US} /PT "C:\a b.txt" "HP Laser" "driver" "LPT1:""#));
        assert_eq!((pt.files, pt.print), (vec![r"C:\a b.txt".to_string()], Some(Some("HP Laser".to_string()))));
        // a double click on a file becomes a tab of the window that is open; with --wait it is a window that is waited for
        let (tab, own) = (parse(&format!("{US} a.txt")), parse(&format!("{US} --wait a.txt")));
        assert!(!tab.alone && own.alone && own.files == tab.files);
        // a name that begins like a switch is a name
        assert_eq!(files("/about.txt"), ["/about.txt"]);
    }
}
