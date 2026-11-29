//! topbar: the record of the windows the bar has hidden for its own desktops, so that none is ever lost.
//!
//! A hidden window has no button, no place in Alt+Tab and nothing on the screen: if the bar died with windows hidden, they would
//! still run with no way to reach them. So every window is written down before the bar hides it, in
//! `%LOCALAPPDATA%\WinRust\topbar-hidden-windows.txt` (it means nothing on another machine, so it does not roam), and every
//! window written there is shown again when the bar starts, when it ends, on `topbar --restore` (the installer and the watchdogs
//! of reshell and rs-shell run it when the bar is gone or replaced) and from the bar's panic hook. A line names the session, the
//! window and what tells it apart from a later window with the same handle (its process, thread and the start of its process):
//! after a reboot or a log-off the handles in an old record belong to other windows, which must not be shown.
use crate::desks::WinId;
use std::path::PathBuf;

const HEAD: &str = "# windows WinRust's bar hid for its desktops: session, window, process, thread, process start. Shown again when the bar starts or ends and by `topbar --restore`.";

/// The record as text: `session \t hwnd \t pid \t tid \t born`, one window a line, in the order they are to be shown again.
pub(crate) fn format(lines: &[(u32, WinId)]) -> String {
    let mut s = String::from(HEAD);
    s.push_str("\r\n");
    for (session, w) in lines {
        s.push_str(&format!("{session}\t{}\t{}\t{}\t{}\r\n", w.hwnd, w.pid, w.tid, w.born));
    }
    s
}

/// The lines of a record; anything that is not one (the heading, a line cut short by a crash) is skipped.
pub(crate) fn parse(text: &str) -> Vec<(u32, WinId)> {
    text.lines()
        .filter_map(|l| {
            let mut f = l.trim().split('\t').map(|v| v.trim());
            let session = f.next()?.parse().ok()?;
            let hwnd: isize = f.next()?.parse().ok()?;
            let (pid, tid, born) = (f.next()?.parse().ok()?, f.next()?.parse().ok()?, f.next()?.parse().ok()?);
            (hwnd != 0 && f.next().is_none()).then_some((session, WinId { hwnd, pid, tid, born }))
        })
        .collect()
}

/// The record once this session's windows are `ids`: the lines of other sessions (another sign-in of the same user, with a
/// bar of its own) are kept as they are.
pub(crate) fn merged(old: &[(u32, WinId)], session: u32, ids: &[WinId]) -> Vec<(u32, WinId)> {
    let mut out: Vec<(u32, WinId)> = old.iter().filter(|(s, _)| *s != session).copied().collect();
    for &w in ids {
        if !out.contains(&(session, w)) {
            out.push((session, w));
        }
    }
    out
}

/// Shows again what the record holds for `session`: each window once, in the order written (back to front, an owner before the
/// windows it owns), and only while it is still the window that was hidden (`same`). `show` says whether Windows took the request.
/// What is left to keep: the other sessions' lines, and windows that refused (a window of higher integrity than this process:
/// the elevated bar can show it later); windows that are gone are dropped.
pub(crate) fn restore(lines: &[(u32, WinId)], session: u32, same: impl Fn(&WinId) -> bool, mut show: impl FnMut(&WinId) -> bool) -> Vec<(u32, WinId)> {
    let mut done: Vec<WinId> = Vec::new();
    let mut keep = Vec::new();
    for &(s, w) in lines {
        if s != session {
            keep.push((s, w));
            continue;
        }
        if done.contains(&w) || !same(&w) {
            continue;
        }
        done.push(w);
        if !show(&w) {
            keep.push((s, w));
        }
    }
    keep
}

// ---------------------------------------------------------------------------------------------------------------------
// the file and Windows

use windows_sys::Win32::Foundation::{GetLastError, HWND};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{SW_SHOWNA, ShowWindowAsync};

#[link(name = "kernel32")]
unsafe extern "system" {
    // in windows-sys' RemoteDesktop module, which the bar does not otherwise need
    fn ProcessIdToSessionId(pid: u32, session: *mut u32) -> i32;
}

pub(crate) fn path() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join("WinRust").join("topbar-hidden-windows.txt")
}

/// The session this process runs in (window handles are only meaningful there).
pub(crate) fn session() -> u32 {
    let mut s = 0;
    // SAFETY: a plain query about this process.
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut s) };
    s
}

fn read() -> Vec<(u32, WinId)> {
    std::fs::read_to_string(path()).map(|t| parse(&t)).unwrap_or_default()
}

/// Writes the record as a whole new file that takes the old one's place, so a crash in the middle leaves the old record, not half
/// of one. No lines left: no file.
fn put(lines: &[(u32, WinId)]) -> bool {
    let p = path();
    if lines.is_empty() {
        return std::fs::remove_file(&p).is_ok() || !p.exists();
    }
    let _ = std::fs::create_dir_all(p.parent().unwrap_or(&p));
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, format(lines)).is_ok() && std::fs::rename(&tmp, &p).is_ok()
}

/// The windows this session's bar has hidden now (call it before hiding any more). False when the record could not be written:
/// the caller must not hide then.
pub(crate) fn write(ids: &[WinId]) -> bool {
    put(&merged(&read(), session(), ids))
}

/// Shows every window the record holds for this session that is still the window that was hidden, and keeps in the record only
/// what refused. Safe to call from any process of the user (the bar at start or end, `--restore`, the panic hook). The number of
/// windows asked to show.
pub(crate) fn restore_all() -> usize {
    let lines = read();
    if lines.is_empty() {
        return 0;
    }
    let mut asked = 0;
    // SAFETY: ShowWindowAsync on handles that were just checked to be the windows that were hidden; it never waits for them.
    let keep = restore(&lines, session(), |w| unsafe { crate::desks_win::same(w) }, |w| unsafe {
        asked += 1;
        ShowWindowAsync(w.hwnd as HWND, SW_SHOWNA) != 0 || GetLastError() != 5 // ERROR_ACCESS_DENIED: UIPI, try again later
    });
    put(&keep);
    asked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(h: isize) -> WinId {
        WinId { hwnd: h, pid: 40 + h as u32, tid: 50 + h as u32, born: 133_000_000_000 + h as u64 }
    }

    #[test]
    fn the_record_reads_back_what_was_written_and_skips_what_is_not_a_line() {
        let lines = vec![(1, w(10)), (1, w(-20)), (2, w(30))];
        assert_eq!(parse(&format(&lines)), lines);
        let text = format!("{}\nnot a line\n1\t5\t6\n1\t0\t1\t2\t3\n1\t7\t8\t9\t10\textra\n", format(&lines[..1]));
        assert_eq!(parse(&text), vec![(1, w(10))], "a line cut short, a null window and a line too long are not lines");
    }

    #[test]
    fn writing_replaces_this_sessions_lines_and_keeps_the_others() {
        let old = vec![(1, w(1)), (2, w(2)), (1, w(3))];
        assert_eq!(merged(&old, 1, &[w(4), w(4), w(5)]), vec![(2, w(2)), (1, w(4)), (1, w(5))]);
        assert_eq!(merged(&old, 1, &[]), vec![(2, w(2))], "nothing hidden: only the other session is left");
    }

    #[test]
    fn restoring_shows_each_window_of_this_session_once_in_order_while_it_is_the_same_window() {
        let lines = vec![(1, w(1)), (2, w(2)), (1, w(3)), (1, w(1)), (1, w(4))];
        let mut shown = Vec::new();
        // window 3's handle now belongs to a new window (or nothing): it is left alone
        let keep = restore(&lines, 1, |x| x.hwnd != 3, |x| {
            shown.push(x.hwnd);
            true
        });
        assert_eq!(shown, vec![1, 4]);
        assert_eq!(keep, vec![(2, w(2))], "the other session's window waits for its own bar");
    }

    #[test]
    fn a_window_that_refuses_stays_in_the_record_for_a_later_try() {
        let lines = vec![(1, w(1)), (1, w(2))];
        let keep = restore(&lines, 1, |_| true, |x| x.hwnd != 2);
        assert_eq!(keep, vec![(1, w(2))]);
        // and a record of handles from before a reboot shows nothing at all
        let mut asked = 0;
        assert!(restore(&lines, 1, |_| false, |_| { asked += 1; true }).is_empty());
        assert_eq!(asked, 0);
    }
}
