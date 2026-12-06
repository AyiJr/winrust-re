//! WinRust's terminal: which one is installed and how it opens a folder. Everything that starts the terminal (the bar's Ctrl+Alt+T
//! and menus, Start's recent folders, "Open in Terminal" in the file manager and on the desktop, Settings' Default apps) goes
//! through here.
//!
//! The terminal is the Warp-based WinRust Terminal (github.com/limeflash/winrust-terminal): the installer downloads its release zip
//! into `Program Files\winrust-terminal`. The old built-in `rs-term` is the fallback when the download could not be made, and stays
//! in use on a machine where it is all there is, until the next update brings the new one.
use std::path::{Path, PathBuf};

/// The new terminal's folder in Program Files and its exe (the name Warp's open-source build gives it).
pub const DIR: &str = "winrust-terminal";
pub const EXE: &str = "warp-oss.exe";
/// The old built-in terminal: `Program Files\rs-term\rs-term.exe`, opened in a folder with `-d <folder>`.
pub const OLD_DIR: &str = "rs-term";
pub const OLD_EXE: &str = "rs-term.exe";

/// The new terminal's exe in `pf`, whether it is installed or not.
pub fn new_exe(pf: &Path) -> PathBuf {
    pf.join(DIR).join(EXE)
}

/// The old terminal's exe in `pf`, whether it is installed or not.
pub fn old_exe(pf: &Path) -> PathBuf {
    pf.join(OLD_DIR).join(OLD_EXE)
}

/// The terminal to start: the new one, else the old one, None when neither is installed.
pub fn exe_in(pf: &Path) -> Option<PathBuf> {
    [new_exe(pf), old_exe(pf)].into_iter().find(|p| p.is_file())
}

/// [`exe_in`] Program Files.
pub fn exe() -> Option<PathBuf> {
    exe_in(&PathBuf::from(std::env::var_os("ProgramFiles")?))
}

/// The arguments that open `dir` in `exe`. The new terminal takes a `file://` URL: it opens a tab there in its window, or a window
/// when it is not running (a second start hands the URL to the running one). The old one takes `-d <folder>`. No folder: none.
pub fn args(exe: &Path, dir: Option<&Path>) -> Vec<String> {
    let Some(dir) = dir else { return vec![] };
    let old = exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case(OLD_EXE));
    if old { vec!["-d".into(), dir.display().to_string()] } else { vec![file_url(dir)] }
}

/// `G:\a b\ü` -> `file:///G:/a%20b/%C3%BC`, `\\server\share\x` -> `file://server/share/x`. Every byte outside the URL's plain
/// characters is percent-encoded, so a folder named with `#`, `?`, `%` or `;` arrives whole.
pub fn file_url(dir: &Path) -> String {
    let s = dir.display().to_string();
    let (head, rest) = match s.strip_prefix(r"\\?\UNC\").or_else(|| s.strip_prefix(r"\\")) {
        Some(unc) if !unc.starts_with(r"?\") => ("file://", unc.to_string()),
        _ => ("file:///", s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()),
    };
    let mut out = String::from(head);
    for b in rest.trim_end_matches('\\').replace('\\', "/").bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/:".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    if out.ends_with(':') {
        out.push('/'); // a drive root: file:///G:/
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(file_url(Path::new(r"G:\projects\winrust")), "file:///G:/projects/winrust");
        assert_eq!(file_url(Path::new(r"C:\")), "file:///C:/");
        assert_eq!(file_url(Path::new(r"C:\Users\Alex\a b#c;d%e")), "file:///C:/Users/Alex/a%20b%23c%3Bd%25e");
        assert_eq!(file_url(Path::new(r"D:\фото")), "file:///D:/%D1%84%D0%BE%D1%82%D0%BE");
        assert_eq!(file_url(Path::new(r"\\atlas\share\x")), "file://atlas/share/x");
        assert_eq!(file_url(Path::new(r"\\?\C:\long")), "file:///C:/long");
        assert_eq!(file_url(Path::new(r"\\?\UNC\atlas\share")), "file://atlas/share");
    }

    #[test]
    fn args_by_terminal() {
        let d = Path::new(r"C:\work");
        assert_eq!(args(Path::new(r"C:\Program Files\winrust-terminal\warp-oss.exe"), Some(d)), ["file:///C:/work"]);
        assert_eq!(args(Path::new(r"C:\Program Files\rs-term\rs-term.exe"), Some(d)), ["-d", r"C:\work"]);
        assert!(args(Path::new("warp-oss.exe"), None).is_empty());
    }

    #[test]
    fn new_one_first() {
        let pf = std::env::temp_dir().join(format!("winrust-term-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pf);
        assert_eq!(exe_in(&pf), None);
        std::fs::create_dir_all(pf.join(OLD_DIR)).unwrap();
        std::fs::write(old_exe(&pf), b"").unwrap();
        assert_eq!(exe_in(&pf), Some(old_exe(&pf)));
        std::fs::create_dir_all(pf.join(DIR)).unwrap();
        std::fs::write(new_exe(&pf), b"").unwrap();
        assert_eq!(exe_in(&pf), Some(new_exe(&pf)));
        let _ = std::fs::remove_dir_all(&pf);
    }
}
