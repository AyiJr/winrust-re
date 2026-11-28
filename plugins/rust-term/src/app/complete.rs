//! What Tab completes: the name of a command when the first word is being written, a file or a folder otherwise. It works on the text of
//! the composer and a [`Disk`] (the folder's entries), so it is tested without a disk; the rows come back as composer [`Item`]s, each with
//! the whole line the composer holds when it is taken.
use std::path::{Path, PathBuf};

use super::backend::Entry;
use super::composer::{Item, Kind};

/// The entries of a folder.
pub trait Disk {
    fn list(&self, dir: &Path) -> Vec<Entry>;
}

/// Where the line is written: the shell's folder and the user's home, and whether the shell is a Linux one (its paths are `/mnt/c/..`
/// and `/`-separated while the disk is read the Windows way).
pub struct Place<'a> {
    pub cwd: &'a str,
    pub home: &'a str,
    pub wsl: bool,
}

/// The commands that take only folders.
fn wants_folder(word: &str) -> bool {
    matches!(word.to_lowercase().as_str(), "cd" | "chdir" | "pushd" | "sl" | "set-location" | "z" | "rd" | "rmdir")
}

/// `/mnt/c/Users/me` as `C:\Users\me`; `None` for a path of the distribution's own disk, which the Windows side cannot read.
fn from_wsl(p: &str) -> Option<PathBuf> {
    let rest = p.strip_prefix("/mnt/")?;
    let (drive, tail) = rest.split_once('/').unwrap_or((rest, ""));
    (drive.len() == 1).then(|| PathBuf::from(format!("{}:\\{}", drive.to_uppercase(), tail.replace('/', "\\"))))
}

/// A path without a separator at its end (the disk is asked for `C:\Users`, not `C:\Users\`), a drive's root excepted.
fn tidy(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    let t = s.trim_end_matches('\\');
    if t.len() == s.len() || t.len() < 3 { p } else { PathBuf::from(t) }
}

/// The folder `dir_part` (the text of the path up to and including its last separator) names, as the disk reads it.
fn resolve(dir_part: &str, at: &Place<'_>) -> Option<PathBuf> {
    resolve_raw(dir_part, at).map(tidy)
}

fn resolve_raw(dir_part: &str, at: &Place<'_>) -> Option<PathBuf> {
    let home = || if at.wsl { from_wsl(at.home).or_else(|| Some(PathBuf::from(at.home))) } else { Some(PathBuf::from(at.home)) };
    let cwd = || if at.wsl { from_wsl(at.cwd) } else { Some(PathBuf::from(at.cwd)) };
    if dir_part.is_empty() {
        return cwd();
    }
    if let Some(rest) = dir_part.strip_prefix('~') {
        return Some(home()?.join(rest.trim_start_matches(['\\', '/']).replace('/', "\\")));
    }
    if at.wsl {
        return if dir_part.starts_with('/') { from_wsl(dir_part) } else { Some(cwd()?.join(dir_part.replace('/', "\\"))) };
    }
    let p = dir_part.replace('/', "\\");
    let absolute = p.starts_with('\\') || p.as_bytes().get(1) == Some(&b':');
    Some(if absolute { PathBuf::from(p) } else { cwd()?.join(p) })
}

/// Where the last word of the line starts: after the last blank that is not inside quotes (a quoted path with spaces is one word).
fn token_start(text: &str) -> usize {
    let (mut start, mut quoted) = (0, false);
    for (i, c) in text.char_indices() {
        if c == '"' {
            quoted = !quoted;
        } else if c.is_whitespace() && !quoted {
            start = i + c.len_utf8();
        }
    }
    start
}

/// The rows for the text of the line: commands for its first word, entries of a folder for the others. `known` are the names of the
/// commands (the order does not matter). Empty when there is nothing to offer.
#[must_use]
pub fn complete(text: &str, known: &[String], disk: &dyn Disk, at: &Place<'_>) -> Vec<Item> {
    let (before, last) = text.split_at(token_start(text));
    let first_word = before.trim().is_empty();
    let sep = if at.wsl { '/' } else { '\\' };
    let typed = last.chars().count();
    if first_word && !last.contains(['\\', '/', '.', '~', '"']) {
        let low = last.to_lowercase();
        let mut names: Vec<&String> = known.iter().filter(|k| k.to_lowercase().starts_with(&low) && !k.eq_ignore_ascii_case(last)).collect();
        names.sort_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.to_lowercase().cmp(&b.to_lowercase())));
        names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        return names.into_iter().map(|k| Item::prefixed(format!("{before}{k} "), k.clone(), typed, Kind::Command)).collect();
    }
    let (quoted, path) = last.strip_prefix('"').map_or((false, last), |p| (true, p));
    let (dir_part, name) = path.rfind(['\\', '/']).map_or(("", path), |i| (&path[..=i], &path[i + 1..]));
    let Some(dir) = resolve(dir_part, at) else { return Vec::new() };
    let only_dirs = text.split_whitespace().next().is_some_and(wants_folder);
    let low = name.to_lowercase();
    let mut entries: Vec<Entry> = disk
        .list(&dir)
        .into_iter()
        .filter(|e| e.name.to_lowercase().starts_with(&low) && (!e.name.starts_with('.') || name.starts_with('.')) && (e.dir || !only_dirs))
        .collect();
    entries.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    entries
        .into_iter()
        .take(200)
        .map(|e| {
            let shown = format!("{}{}", e.name, if e.dir { sep.to_string() } else { String::new() });
            let whole = format!("{dir_part}{shown}");
            let tail = if e.dir { "" } else { " " };
            let value = if quoted || whole.contains(' ') { format!("{before}\"{whole}\"{tail}") } else { format!("{before}{whole}{tail}") };
            Item::prefixed(value, shown, name.chars().count(), if e.dir { Kind::Dir } else { Kind::File })
        })
        .collect()
}

/// The longest text the values of `items` all start with (the line Tab fills in before it opens the popup), ignoring the case.
#[must_use]
pub fn common_prefix(items: &[Item]) -> String {
    let Some(first) = items.first() else { return String::new() };
    let mut len = first.value.len();
    for it in &items[1..] {
        len = len.min(first.value.bytes().zip(it.value.bytes()).take_while(|(a, b)| a.eq_ignore_ascii_case(b)).count());
    }
    while !first.value.is_char_boundary(len) {
        len -= 1;
    }
    first.value[..len].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fs(Vec<(&'static str, Vec<(&'static str, bool)>)>);

    impl Disk for Fs {
        fn list(&self, dir: &Path) -> Vec<Entry> {
            let d = dir.to_string_lossy().to_lowercase();
            self.0.iter().find(|(p, _)| p.to_lowercase() == d).map(|(_, es)| es.iter().map(|(n, dir)| Entry { name: (*n).into(), dir: *dir }).collect()).unwrap_or_default()
        }
    }

    fn fs() -> Fs {
        Fs(vec![
            (r"C:\Projects\WinRust", vec![("common", true), ("plugins", true), ("scripts", true), ("Cargo.toml", false), ("Cargo.lock", false), (".git", true), ("README.md", false)]),
            (r"C:\Projects\WinRust\plugins", vec![("topbar", true), ("rust-explorer", true)]),
            (r"C:\Users\me", vec![("Documents", true), ("My Files", true)]),
            (r"C:\Projects\WinRust\My Files", vec![("a b.txt", false)]),
        ])
    }

    fn here() -> Place<'static> {
        Place { cwd: r"C:\Projects\WinRust", home: r"C:\Users\me", wsl: false }
    }

    fn known() -> Vec<String> {
        ["cargo", "cat", "cd", "clear", "code", "git", "ls"].iter().map(|s| (*s).to_owned()).collect()
    }

    fn values(v: &[Item]) -> Vec<&str> {
        v.iter().map(|i| i.value.as_str()).collect()
    }

    #[test]
    fn the_first_word_completes_to_commands_shortest_first() {
        let v = complete("c", &known(), &fs(), &here());
        assert_eq!(values(&v), ["cd ", "cat ", "code ", "cargo ", "clear "]);
        assert!(v.iter().all(|i| i.kind == Kind::Command && i.hit == 0 && i.len == 1));
    }

    #[test]
    fn a_word_that_is_already_a_command_is_not_offered_again() {
        assert!(complete("git", &known(), &fs(), &here()).is_empty());
        assert_eq!(values(&complete("CAR", &known(), &fs(), &here())), ["cargo "]);
    }

    #[test]
    fn a_later_word_completes_to_the_entries_of_the_folder_folders_first() {
        let v = complete("cat c", &known(), &fs(), &here());
        assert_eq!(values(&v), ["cat common\\", "cat Cargo.lock ", "cat Cargo.toml "]);
        assert_eq!(v[0].kind, Kind::Dir);
        assert_eq!(v[1].kind, Kind::File);
        assert_eq!(v[0].label, "common\\");
    }

    #[test]
    fn a_trailing_space_lists_the_folder_and_hides_what_starts_with_a_dot() {
        let v = complete("ls ", &known(), &fs(), &here());
        assert_eq!(v.len(), 6);
        assert!(!values(&v).iter().any(|x| x.contains(".git")));
        assert!(!complete("ls .g", &known(), &fs(), &here()).is_empty());
    }

    #[test]
    fn cd_takes_only_folders() {
        let v = complete("cd ", &known(), &fs(), &here());
        assert_eq!(values(&v), ["cd common\\", "cd plugins\\", "cd scripts\\"]);
    }

    #[test]
    fn a_path_is_followed_into_its_folder() {
        let v = complete(r"cd plugins\t", &known(), &fs(), &here());
        assert_eq!(values(&v), [r"cd plugins\topbar\"]);
        assert_eq!(complete("cd plugins/r", &known(), &fs(), &here())[0].value, "cd plugins/rust-explorer\\");
    }

    #[test]
    fn home_and_absolute_paths_are_read_from_their_own_folders() {
        assert_eq!(values(&complete("cd ~/Doc", &known(), &fs(), &here())), ["cd ~/Documents\\"]);
        assert_eq!(values(&complete(r"cd C:\Users\me\D", &known(), &fs(), &here())), [r"cd C:\Users\me\Documents\"]);
    }

    #[test]
    fn a_name_with_a_space_is_quoted() {
        let v = complete("cd ~/M", &known(), &fs(), &here());
        assert_eq!(values(&v), ["cd \"~/My Files\\\""]);
        let v = complete("cat \"My Files\\", &known(), &fs(), &here());
        assert_eq!(values(&v), ["cat \"My Files\\a b.txt\" "]);
    }

    #[test]
    fn a_path_that_is_not_there_gives_nothing() {
        assert!(complete(r"cd nowhere\x", &known(), &fs(), &here()).is_empty());
    }

    #[test]
    fn a_linux_shell_reads_the_windows_disk_under_mnt_and_writes_slashes() {
        let at = Place { cwd: "/mnt/c/Projects/WinRust", home: "/home/me", wsl: true };
        let v = complete("cd pl", &known(), &fs(), &at);
        assert_eq!(values(&v), ["cd plugins/"]);
        assert_eq!(values(&complete("ls /mnt/c/Users/me/D", &known(), &fs(), &at)), ["ls /mnt/c/Users/me/Documents/"]);
        let away = Place { cwd: "/home/me", home: "/home/me", wsl: true };
        assert!(complete("ls x", &known(), &fs(), &away).is_empty(), "the distribution's own disk is not readable from here");
    }

    #[test]
    fn the_common_prefix_ignores_case_and_stops_at_a_character() {
        // the prefix is no longer than what was typed (the rows differ right after it), whatever case each row writes it in
        let v = complete("cat C", &known(), &fs(), &here());
        assert!(common_prefix(&v).eq_ignore_ascii_case("cat C"));
        let v = complete("cat Cargo.", &known(), &fs(), &here());
        assert_eq!(common_prefix(&v), "cat Cargo.");
        assert_eq!(common_prefix(&[]), "");
        let one = vec![Item::prefixed("x\u{e9}".into(), "x".into(), 1, Kind::File), Item::prefixed("x\u{e8}".into(), "x".into(), 1, Kind::File)];
        assert_eq!(common_prefix(&one), "x");
    }
}
