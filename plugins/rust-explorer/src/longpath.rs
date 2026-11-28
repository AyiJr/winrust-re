// Paths past MAX_PATH for the Win32 calls that take a plain path. Rust's std already turns a long absolute path into the `\\?\` form
// for its own file functions (read_dir, create_dir_all, remove_dir_all), but `CopyFileExW` and `FindFirstChangeNotificationW` get the
// path as it is and refuse one of 260 characters or more ("path not found"), so a copy of a deep tree failed on its deepest files.
use std::{os::windows::ffi::OsStrExt, path::Path};

/// A path this long (in UTF-16 units) or longer gets the `\\?\` form. A folder must be shorter than 248, a file than 260; going by
/// the smaller number lets one rule serve both, and a prefix on a path that did not need it does no harm.
const LIMIT: usize = 248;

const BACK: u16 = b'\\' as u16;
const SLASH: u16 = b'/' as u16;

fn is_sep(c: u16) -> bool {
    c == BACK || c == SLASH
}

fn units(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// The `\\?\` form of an absolute path (`\\?\C:\dir\file`, `\\?\UNC\server\share\file`), or None when the path is left as it is:
/// it is short, is already in a device or verbatim form, or is relative (no folder to make it absolute from here: `C:file`, `\file`).
/// The verbatim form is not normalized by Windows, so `/` becomes `\` and `.`, `..` and doubled separators are resolved here.
#[must_use]
pub fn verbatim(path: &[u16]) -> Option<Vec<u16>> {
    if path.len() < LIMIT {
        return None;
    }
    let (prefix, rest, keep): (&[u16], &[u16], usize) = if path.len() >= 3 && path[1] == u16::from(b':') && is_sep(path[2]) && (path[0] < 128 && (path[0] as u8).is_ascii_alphabetic()) {
        // C:\dir: the drive stays, nothing can climb out above it
        (&path[..2], &path[3..], 0)
    } else if path.len() >= 3 && is_sep(path[0]) && is_sep(path[1]) && !is_sep(path[2]) && path[2] != u16::from(b'?') && path[2] != u16::from(b'.') {
        // \\server\share\dir: the server and the share stay
        (&[], &path[2..], 2)
    } else {
        return None;
    };
    let trailing = path.last().copied().is_some_and(is_sep);
    let mut parts: Vec<&[u16]> = Vec::new();
    for seg in rest.split(|&c| is_sep(c)) {
        if seg.is_empty() || seg == [u16::from(b'.')] {
            continue;
        }
        if seg == [u16::from(b'.'), u16::from(b'.')] {
            if parts.len() > keep {
                parts.pop();
            }
            continue;
        }
        parts.push(seg);
    }
    let mut out = if keep == 2 { units(r"\\?\UNC") } else { units(r"\\?") };
    if keep == 0 {
        out.push(BACK);
        out.extend_from_slice(prefix);
    }
    for seg in &parts {
        out.push(BACK);
        out.extend_from_slice(seg);
    }
    if parts.is_empty() || trailing {
        out.push(BACK);
    }
    Some(out)
}

/// The path as the NUL-terminated UTF-16 a Win32 call wants, in the `\\?\` form when it is long (see [`verbatim`]).
#[must_use]
pub fn wide(p: &Path) -> Vec<u16> {
    let plain: Vec<u16> = p.as_os_str().encode_wide().collect();
    let mut w = verbatim(&plain).unwrap_or(plain);
    w.push(0);
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Option<String> {
        verbatim(&units(s)).map(|w| String::from_utf16(&w).unwrap())
    }

    /// A folder name of `n` characters.
    fn pad(n: usize) -> String {
        "d".repeat(n)
    }

    #[test]
    fn a_short_path_is_left_alone() {
        assert_eq!(v(r"C:\Users\me\file.txt"), None);
        assert_eq!(v(r"\\server\share\file.txt"), None);
        assert_eq!(v(""), None);
        // one unit short of the limit
        let p = format!(r"C:\{}", pad(LIMIT - 4));
        assert_eq!(p.len(), LIMIT - 1);
        assert_eq!(v(&p), None);
    }

    #[test]
    fn a_long_drive_path_gets_the_verbatim_prefix() {
        let p = format!(r"C:\{}\{}\file.txt", pad(120), pad(120));
        assert_eq!(v(&p).unwrap(), format!(r"\\?\{p}"));
        // exactly at the limit
        let p = format!(r"C:\{}", pad(LIMIT - 3));
        assert_eq!(p.len(), LIMIT);
        assert_eq!(v(&p).unwrap(), format!(r"\\?\{p}"));
    }

    #[test]
    fn a_long_share_path_gets_the_unc_form() {
        let p = format!(r"\\nas\media\{}\{}\a.bin", pad(120), pad(120));
        assert_eq!(v(&p).unwrap(), format!(r"\\?\UNC\nas\media\{}\{}\a.bin", pad(120), pad(120)));
    }

    #[test]
    fn what_windows_would_have_normalized_is_normalized_here() {
        let long = pad(250);
        assert_eq!(v(&format!("C:/a/{long}/./b//c/../file.txt")).unwrap(), format!(r"\\?\C:\a\{long}\b\file.txt"));
        // .. cannot climb above the drive, or above the share
        assert_eq!(v(&format!(r"C:\..\..\{long}")).unwrap(), format!(r"\\?\C:\{long}"));
        assert_eq!(v(&format!(r"\\nas\media\..\..\{long}")).unwrap(), format!(r"\\?\UNC\nas\media\{long}"));
        // a folder keeps its trailing separator, and a bare drive root stays a root
        assert_eq!(v(&format!(r"C:\{long}\")).unwrap(), format!(r"\\?\C:\{long}\"));
        assert_eq!(v(&format!(r"C:\{long}\..\..\..\")).unwrap(), r"\\?\C:\");
    }

    #[test]
    fn verbatim_device_relative_and_drive_relative_paths_are_not_touched() {
        let long = pad(300);
        assert_eq!(v(&format!(r"\\?\C:\{long}")), None);
        assert_eq!(v(&format!(r"\\?\UNC\nas\media\{long}")), None);
        assert_eq!(v(&format!(r"\\.\C:\{long}")), None);
        assert_eq!(v(&format!(r"sub\{long}\file")), None); // relative: no folder to anchor it
        assert_eq!(v(&format!(r"C:{long}")), None); // relative to the drive's current folder
        assert_eq!(v(&format!(r"\{long}")), None); // relative to the current drive
    }

    #[test]
    fn characters_outside_ascii_survive() {
        let long = "папка-é-日本".repeat(30);
        assert!(long.encode_utf16().count() > LIMIT);
        let p = format!(r"D:\{long}\файл.txt");
        assert_eq!(v(&p).unwrap(), format!(r"\\?\{p}"));
    }

    #[test]
    fn the_wide_form_ends_with_a_nul_and_is_verbatim_only_when_long() {
        let w = wide(Path::new(r"C:\a\b.txt"));
        assert_eq!(String::from_utf16(&w[..w.len() - 1]).unwrap(), r"C:\a\b.txt");
        assert_eq!(w.last(), Some(&0));
        let long = format!(r"C:\{}", pad(300));
        let w = wide(Path::new(&long));
        assert_eq!(String::from_utf16(&w[..w.len() - 1]).unwrap(), format!(r"\\?\{long}"));
        assert_eq!(w.last(), Some(&0));
    }
}
