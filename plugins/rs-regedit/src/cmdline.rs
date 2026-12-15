//! The command line. Windows starts us in the place of its regedit as `rs-regedit.exe "C:\Windows\regedit.exe" <its arguments>`; that
//! first one is not ours and is dropped. Of regedit's own:
//! * `file.reg`: the window opens with the import's question about that file.
//! * `/s file.reg`: the import without a window or a question; every rule of `ops::import` holds (a protected key in it refuses the whole
//!   file, what it changes is backed up first, a file that is not a registry file changes nothing). The exit code is 0 when it was done.
//! * `/e file.reg [key]` (and `/a`, which is the same here): the key, or with none the whole registry, to the file, no window.
//! * Ignored: `/m` (more windows: ours may always have more), `/a`'s 8-bit text (the file is written as `/e` writes it), `/c`, `/l:` and `/r:`
//!   of Windows 95, and anything else that starts with `/` or `-`.
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    Window { import: Option<PathBuf> },
    Silent(PathBuf),
    Export { file: PathBuf, key: Option<String> },
}

pub fn is_regedit(a: &str) -> bool {
    let a = a.trim_matches('"').to_ascii_lowercase();
    a.ends_with("\\regedit.exe") || a == "regedit.exe" || a.ends_with("\\regedt32.exe")
}

/// What to do, and what was ignored.
pub fn parse(args: &[String]) -> (Start, Vec<String>) {
    let args = match args.first() {
        Some(a) if is_regedit(a) => &args[1..],
        _ => args,
    };
    let (mut silent, mut export, mut ignored, mut rest) = (false, false, Vec::new(), Vec::new());
    for a in args {
        match a.to_ascii_lowercase().as_str() {
            "/s" | "-s" => silent = true,
            "/e" | "-e" | "/a" | "-a" => export = true,
            s if s.starts_with('/') || (s.starts_with('-') && s.len() > 1) => ignored.push(a.clone()),
            _ => rest.push(a.clone()),
        }
    }
    let mut rest = rest.into_iter();
    let start = match rest.next().map(PathBuf::from) {
        Some(file) if export => Start::Export { file, key: rest.next().filter(|k| !k.is_empty()) },
        Some(file) if silent => Start::Silent(file),
        file => Start::Window { import: file },
    };
    ignored.extend(rest);
    (start, ignored)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(v: &[&str]) -> (Start, Vec<String>) {
        parse(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn regedits_arguments_after_its_own_path() {
        assert_eq!(p(&["C:\\Windows\\regedit.exe"]), (Start::Window { import: None }, vec![]));
        assert_eq!(p(&[]), (Start::Window { import: None }, vec![]));
        assert_eq!(p(&["\"C:\\WINDOWS\\REGEDIT.EXE\"", "C:\\a b\\x.reg"]).0, Start::Window { import: Some("C:\\a b\\x.reg".into()) });
        assert_eq!(p(&["C:\\Windows\\regedit.exe", "/s", "x.reg"]).0, Start::Silent("x.reg".into()));
        assert_eq!(p(&["/S", "x.reg"]).0, Start::Silent("x.reg".into()));
        assert_eq!(p(&["/e", "out.reg", "HKEY_CURRENT_USER\\Software\\WinRust"]).0, Start::Export { file: "out.reg".into(), key: Some("HKEY_CURRENT_USER\\Software\\WinRust".into()) });
        assert_eq!(p(&["/a", "out.reg"]).0, Start::Export { file: "out.reg".into(), key: None });
        let (s, ign) = p(&["C:\\Windows\\regedit.exe", "/m", "/l:system", "x.reg", "y.reg"]);
        assert_eq!((s, ign), (Start::Window { import: Some("x.reg".into()) }, vec!["/m".into(), "/l:system".into(), "y.reg".into()]));
        // the path of another program first is an argument like any other
        assert_eq!(p(&["C:\\Windows\\notepad.exe"]).0, Start::Window { import: Some("C:\\Windows\\notepad.exe".into()) });
    }
}
