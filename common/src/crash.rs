//! A trace for every crash. The release profile aborts on a panic, and the programs have no console, so a bug used to make a window
//! vanish with nothing left behind. [`install`] (one call at the start of `main`) puts a panic hook in that appends what happened
//! to `%LOCALAPPDATA%\WinRust\crash.log`: the time, the program and WinRust version, the thread, the place and the message. The hook
//! runs before the abort. The file is cut at about 256 KB: the old text moves to `crash.log.old` (one generation) and a new file starts.
//!
//! The hook is small on purpose: one String, one append, and every failure is ignored, because a panic inside a panic hook is the
//! end of the process with nothing written. What the previous hook did (the message on stderr for the console programs) still happens.
use std::{
    fmt::Write as _,
    io::Write as _,
    panic::PanicHookInfo,
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

/// The release this program belongs to: the root manifest's version, read at build time (the programs' own crates stay at 0.1.0).
const RELEASE: &str = release(include_str!("../../Cargo.toml"));

/// How big `crash.log` may grow before it becomes `crash.log.old`.
pub const MAX_BYTES: u64 = 256 * 1024;
/// A message longer than this is cut (a panic that prints a whole file would fill the log).
const MAX_MESSAGE: usize = 4000;

/// The `version = "..."` of a manifest's first `[package]`, for the root `Cargo.toml` (a `const fn`: it runs while compiling).
const fn release(manifest: &str) -> &str {
    let b = manifest.as_bytes();
    let key = b"version = \"";
    let mut i = 0;
    while i + key.len() < b.len() {
        let mut k = 0;
        while k < key.len() && b[i + k] == key[k] {
            k += 1;
        }
        // the key must start a line: "rust-version = " is not it
        if k == key.len() && (i == 0 || b[i - 1] == b'\n') {
            let start = i + key.len();
            let mut end = start;
            while end < b.len() && b[end] != b'"' {
                end += 1;
            }
            // the bytes between two ASCII quotes of a UTF-8 file are valid UTF-8; a const fn cannot index a str, so it slices bytes
            let (_, rest) = b.split_at(start);
            let (v, _) = rest.split_at(end - start);
            return match std::str::from_utf8(v) {
                Ok(s) => s,
                Err(_) => "0",
            };
        }
        i += 1;
    }
    "0"
}

type After = Box<dyn Fn(&PanicHookInfo<'_>) + Send + Sync>;

static LOG: OnceLock<PathBuf> = OnceLock::new();
static AFTER: OnceLock<After> = OnceLock::new();
static BUSY: AtomicBool = AtomicBool::new(false);

/// Where the log is: `%LOCALAPPDATA%\WinRust\crash.log` (the temp folder when there is no such variable).
#[must_use]
pub fn log_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join("WinRust").join("crash.log")
}

/// Makes the panic hook of this program: call it first thing in `main`, with the program's name (`"topbar"`). The hook that was
/// there before still runs after the log is written.
pub fn install(app: &'static str) {
    if LOG.set(log_path()).is_err() {
        return; // installed already
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(path) = LOG.get() {
            report(path, app, info);
        }
        if let Some(f) = AFTER.get() {
            f(info);
        }
        previous(info);
    }));
}

/// What a program does as well when it falls, after the log is written (rtaskmgr starts the system's task manager so
/// Ctrl+Shift+Esc is not left without an answer). Only the first call counts.
pub fn on_crash(f: impl Fn(&PanicHookInfo<'_>) + Send + Sync + 'static) {
    let _ = AFTER.set(Box::new(f));
}

/// Writes the report of one panic; never panics itself.
fn report(path: &Path, app: &str, info: &PanicHookInfo<'_>) {
    // two threads falling at once: the first writes, the process ends anyway
    if BUSY.swap(true, Relaxed) {
        return;
    }
    let payload = info.payload();
    let msg = payload.downcast_ref::<&str>().copied().or_else(|| payload.downcast_ref::<String>().map(String::as_str)).unwrap_or("(no message)");
    let mut place = String::new();
    if let Some(l) = info.location() {
        let _ = write!(place, "{}:{}:{}", l.file(), l.line(), l.column());
    }
    let thread = std::thread::current();
    let text = entry(&local_stamp(), app, RELEASE, std::process::id(), thread.name().unwrap_or("<unnamed>"), &place, msg);
    append(path, &text, MAX_BYTES);
    BUSY.store(false, Relaxed);
}

/// One entry of the log: a line saying who, when and where, then the message, then an empty line.
#[must_use]
pub fn entry(stamp: &str, app: &str, version: &str, pid: u32, thread: &str, place: &str, msg: &str) -> String {
    let mut s = String::with_capacity(160 + msg.len().min(MAX_MESSAGE));
    let _ = write!(s, "[{stamp}] {app} {version} pid {pid} thread '{thread}' panicked at {place}\r\n");
    // cut at a character boundary: a slice in the middle of one would panic inside the hook
    let mut end = msg.len().min(MAX_MESSAGE);
    while !msg.is_char_boundary(end) {
        end -= 1;
    }
    s.push_str(&msg[..end]);
    if end < msg.len() {
        s.push_str(" ...");
    }
    s.push_str("\r\n\r\n");
    s
}

/// Adds `text` to the file at `path`; when the file is already `max` bytes or more it becomes `<path>.old` first (an older `.old`
/// is replaced) and the text starts a new file. Errors are ignored: there is nowhere to report them.
pub fn append(path: &Path, text: &str, max: u64) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::metadata(path).is_ok_and(|m| m.len() >= max) {
        let mut old = path.as_os_str().to_owned();
        old.push(".old");
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::rename(path, &old);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(text.as_bytes());
    }
}

/// Local time as `2026-11-28 15:03:22`.
fn local_stamp() -> String {
    use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};
    let mut t = SYSTEMTIME { wYear: 0, wMonth: 0, wDayOfWeek: 0, wDay: 0, wHour: 0, wMinute: 0, wSecond: 0, wMilliseconds: 0 };
    // SAFETY: fills the struct it is given.
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("winrust-crash-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn the_release_is_the_root_manifests_version() {
        assert_eq!(release("[package]\nname = \"x\"\nversion = \"1.2.3\"\nrust-version = \"9\"\n"), "1.2.3");
        // "rust-version" before "version" must not be taken for it
        assert_eq!(release("rust-version = \"9\"\nversion = \"0.5.9\"\n"), "0.5.9");
        assert_eq!(release("nothing here"), "0");
        assert!(RELEASE.split('.').count() == 3 && RELEASE.split('.').all(|p| p.parse::<u32>().is_ok()), "{RELEASE}");
    }

    #[test]
    fn an_entry_says_who_when_where_and_what() {
        let e = entry("2026-11-28 15:03:22", "topbar", "0.5.9", 42, "main", "src/main.rs:10:5", "boom");
        assert_eq!(e, "[2026-11-28 15:03:22] topbar 0.5.9 pid 42 thread 'main' panicked at src/main.rs:10:5\r\nboom\r\n\r\n");
    }

    #[test]
    fn a_long_message_is_cut_on_a_character_boundary() {
        let msg = "é".repeat(MAX_MESSAGE); // 2 bytes each: the limit falls between two characters or on one
        let e = entry("t", "a", "1", 1, "t", "p", &msg);
        assert!(e.ends_with(" ...\r\n\r\n") && e.len() < MAX_MESSAGE + 200);
        let odd = format!("a{}", "é".repeat(MAX_MESSAGE)); // the cut would fall inside a character
        let _ = entry("t", "a", "1", 1, "t", "p", &odd);
        assert!(!entry("t", "a", "1", 1, "t", "p", "short").contains("..."));
    }

    #[test]
    fn the_log_is_rotated_once_and_only_one_old_file_is_kept() {
        let d = temp("rotate");
        let log = d.join("WinRust").join("crash.log"); // the folder does not exist yet
        let old = d.join("WinRust").join("crash.log.old");
        append(&log, "first\r\n", 20);
        append(&log, "second\r\n", 20);
        assert!(!old.exists(), "still under the limit before the second write");
        append(&log, "third\r\n", 20); // 15 bytes before: still under 20
        append(&log, "fourth, long enough\r\n", 20); // 22 bytes before: the old text moves
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "first\r\nsecond\r\nthird\r\n");
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "fourth, long enough\r\n");
        // the next rotation replaces the .old, no .old.old
        append(&log, "fifth\r\n", 20);
        append(&log, "sixth\r\n", 20);
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "fourth, long enough\r\n");
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "fifth\r\nsixth\r\n");
        assert_eq!(std::fs::read_dir(d.join("WinRust")).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_panic_writes_its_message_place_and_thread_to_the_log() {
        let d = temp("hook");
        let log = d.join("crash.log");
        let path = log.clone();
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| report(&path, "unit-test", info)));
        let r = std::thread::Builder::new().name("worker-7".into()).spawn(|| panic!("the {} broke", "disk")).unwrap().join();
        std::panic::set_hook(before);
        assert!(r.is_err());
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(text.contains("unit-test ") && text.contains(&format!(" {RELEASE} ")), "{text}");
        assert!(text.contains("thread 'worker-7' panicked at ") && text.contains("crash.rs:"), "{text}");
        assert!(text.contains("\r\nthe disk broke\r\n\r\n"), "{text}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
