//! topbar: the record of the windows the bar has hidden for its own desktops, so that none is ever lost and none loses its desktop.
//!
//! A hidden window has no button, no place in Alt+Tab and nothing on the screen. So every window is written down before the bar
//! hides it, in `%LOCALAPPDATA%\WinRust\topbar-hidden-windows.txt` (it means nothing on another machine, so it does not roam),
//! with the desktop it belongs to, the window that owns it and the window each desktop had in use. When the bar starts again (an
//! update, a crash and the watchdog's restart, a restart from its settings) it takes the windows back onto their desktops, still
//! hidden ([`adopt`]). Everything written there is shown again only when the bar ends for good: uninstalled or removed with every
//! plugin (`topbar --restore --show-hidden`), the watchdogs giving the session back to Explorer (the same), the bar closed from
//! its menu, or Explorer coming back and staying (it keeps Windows' own desktops then). Plain `--restore` (the installer before a
//! new bar starts, the watchdog before it starts the bar again) leaves the windows to the bar that comes.
//!
//! A line names the session, the window and what tells it apart from a later window with the same handle (its process, thread
//! and the start of its process): after a reboot or a log-off the handles in an old record belong to other windows, which must not
//! be shown. The window lines are the ones every version of the bar reads; the desktop and focus lines start with a word, which an
//! older bar skips (it then shows every window, which loses nothing).
use crate::desks::WinId;
use std::path::PathBuf;

const HEAD: &str = "# windows WinRust's bar hid for its desktops: session, window, process, thread, process start; `on`: the desktop and the owner of a window; `focus`: the window a desktop had in use.";

/// The argument of `topbar --restore` that shows every hidden window as well: the bar ends for good.
pub(crate) const SHOW_HIDDEN: &str = "--show-hidden";

/// One hidden window: its desktop (0: not known, shown when the bar starts) and the window that owns it (0: none; an owned
/// window comes back with its owner).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub session: u32,
    pub id: WinId,
    pub desk: u32,
    pub owner: isize,
    /// How it was taken off the screen (`desks::HIDDEN`, `PARKED`, `PARKED_MIN`): what showing it again means.
    pub how: u8,
}

/// The whole record: the windows in the order they are to be shown again (back to front, an owner before the windows it owns),
/// and the window each desktop had in use (session, desktop, window).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Record {
    pub wins: Vec<Entry>,
    pub focus: Vec<(u32, u32, isize)>,
}

pub(crate) fn format(r: &Record) -> String {
    let mut s = String::from(HEAD);
    s.push_str("\r\n");
    for e in &r.wins {
        let w = e.id;
        s.push_str(&format!("{}\t{}\t{}\t{}\t{}\r\n", e.session, w.hwnd, w.pid, w.tid, w.born));
    }
    for e in r.wins.iter().filter(|e| e.desk != 0 || e.owner != 0 || e.how != 0) {
        s.push_str(&format!("on\t{}\t{}\t{}\t{}\t{}\r\n", e.session, e.id.hwnd, e.desk, e.owner, e.how));
    }
    for (session, desk, hwnd) in &r.focus {
        s.push_str(&format!("focus\t{session}\t{desk}\t{hwnd}\r\n"));
    }
    s
}

/// The record in a text; anything that is not a line of it (the heading, a line cut short by a crash) is skipped.
pub(crate) fn parse(text: &str) -> Record {
    let mut r = Record::default();
    let mut on: Vec<(u32, isize, u32, isize, u8)> = Vec::new();
    for l in text.lines() {
        let f: Vec<&str> = l.trim().split('\t').map(str::trim).collect();
        match f.as_slice() {
            // a desktop line, with how the window was taken off the screen (a bar before parking wrote none: hidden)
            ["on", s, h, d, o, rest @ ..] if rest.len() <= 1 => {
                let how = rest.first().map_or(Ok(0), |v| v.parse::<u8>());
                if let (Ok(s), Ok(h), Ok(d), Ok(o), Ok(how)) = (s.parse(), h.parse(), d.parse(), o.parse(), how) {
                    on.push((s, h, d, o, how));
                }
            }
            ["focus", s, d, h] => {
                if let (Ok(s), Ok(d), Ok(h)) = (s.parse(), d.parse(), h.parse()) {
                    r.focus.push((s, d, h));
                }
            }
            [s, h, p, t, b] => {
                if let (Ok(session), Ok(hwnd), Ok(pid), Ok(tid), Ok(born)) = (s.parse(), h.parse::<isize>(), p.parse(), t.parse(), b.parse())
                    && hwnd != 0
                {
                    r.wins.push(Entry { session, id: WinId { hwnd, pid, tid, born }, desk: 0, owner: 0, how: 0 });
                }
            }
            _ => {}
        }
    }
    for e in &mut r.wins {
        if let Some(&(_, _, d, o, how)) = on.iter().find(|x| x.0 == e.session && x.1 == e.id.hwnd) {
            (e.desk, e.owner, e.how) = (d, o, how);
        }
    }
    r
}

/// The record once this session's windows are `wins` and its desktops' windows in use `focus`: the lines of other sessions
/// (another sign-in of the same user, with a bar of its own) are kept as they are.
pub(crate) fn merged(old: &Record, session: u32, wins: &[Entry], focus: &[(u32, isize)]) -> Record {
    let mut out = Record { wins: old.wins.iter().filter(|e| e.session != session).copied().collect(), focus: old.focus.iter().filter(|f| f.0 != session).copied().collect() };
    for e in wins {
        if !out.wins.iter().any(|x| x.session == session && x.id == e.id) {
            out.wins.push(Entry { session, ..*e });
        }
    }
    out.focus.extend(focus.iter().map(|&(d, h)| (session, d, h)));
    out
}

/// Shows again what the record holds for `session`: each window once, in the order written, and only while it is still the
/// window that was hidden (`same`). `show` brings one back as it was taken off (`Entry::how`) and says whether Windows took the
/// request. What is left to keep: the other sessions' lines, and windows that refused (a window of higher integrity than this
/// process: the elevated bar can show it later); windows that are gone are dropped.
pub(crate) fn restore(r: &Record, session: u32, same: impl Fn(&WinId) -> bool, mut show: impl FnMut(&Entry) -> bool) -> Record {
    let mut done: Vec<WinId> = Vec::new();
    let mut keep = Record { wins: Vec::new(), focus: r.focus.iter().filter(|f| f.0 != session).copied().collect() };
    for e in &r.wins {
        if e.session != session {
            keep.wins.push(*e);
            continue;
        }
        if done.contains(&e.id) || !same(&e.id) {
            continue;
        }
        done.push(e.id);
        if !show(e) {
            keep.wins.push(Entry { desk: 0, owner: 0, ..*e });
        }
    }
    keep
}

/// What a bar that starts makes of the record: the windows it takes back, hidden, onto their desktops (each with the windows it
/// owns), the ones it shows, and the window each of those desktops had in use.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Adopted {
    pub keep: Vec<(WinId, u32, Vec<WinId>, u8)>,
    /// With how each was taken off the screen.
    pub show: Vec<(WinId, u8)>,
    pub focus: Vec<(u32, WinId)>,
}

/// Takes this session's windows back onto their desktops: a window that is still the one hidden (`same`) and belongs to a desktop
/// that exists (`desks`) and is not the current one (`cur`) stays hidden there, and the windows it owned come back with it later.
/// Anything the bar cannot place for sure is shown: a window without a desktop (written by an older bar), on a desktop that is
/// gone or that is the current one (it was on its way back when the bar stopped), or owned by a window that is not taken back.
/// A window that is gone, or whose handle now belongs to another window, is dropped: the window hidden is no more, and the one
/// that has its handle now was never the bar's.
pub(crate) fn adopt(r: &Record, session: u32, desks: &[u32], cur: u32, same: impl Fn(&WinId) -> bool) -> Adopted {
    let mut out = Adopted::default();
    let mut seen: Vec<WinId> = Vec::new();
    for e in r.wins.iter().filter(|e| e.session == session) {
        if seen.contains(&e.id) || !same(&e.id) {
            continue;
        }
        seen.push(e.id);
        if e.owner != 0 {
            match out.keep.iter_mut().find(|k| k.0.hwnd == e.owner) {
                Some(k) => k.2.push(e.id),
                None => out.show.push((e.id, e.how)),
            }
        } else if e.desk != 0 && e.desk != cur && desks.contains(&e.desk) {
            out.keep.push((e.id, e.desk, Vec::new(), e.how));
        } else {
            out.show.push((e.id, e.how));
        }
    }
    for &(s, d, h) in &r.focus {
        if s == session && let Some(k) = out.keep.iter().find(|k| k.1 == d && k.0.hwnd == h) {
            out.focus.push((d, k.0));
        }
    }
    out
}

/// What `topbar --restore` was asked: true when the windows are to be shown too (the bar ends for good), false when a bar comes
/// next and takes them back.
pub(crate) fn shows_hidden(args: &[String]) -> bool {
    args.iter().any(|a| a == SHOW_HIDDEN)
}

// ---------------------------------------------------------------------------------------------------------------------
// the file and Windows

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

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

pub(crate) fn read() -> Record {
    std::fs::read_to_string(path()).map(|t| parse(&t)).unwrap_or_default()
}

/// Writes the record as a whole new file that takes the old one's place, so a crash in the middle leaves the old record, not half
/// of one. Nothing left: no file.
pub(crate) fn put(r: &Record) -> bool {
    let p = path();
    if r.wins.is_empty() {
        return std::fs::remove_file(&p).is_ok() || !p.exists();
    }
    let _ = std::fs::create_dir_all(p.parent().unwrap_or(&p));
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, format(r)).is_ok() && std::fs::rename(&tmp, &p).is_ok()
}

/// The windows this session's bar has hidden now, where they belong, and the windows its desktops had in use (call it before
/// hiding any more). False when the record could not be written: the caller must not hide then.
pub(crate) fn write(wins: &[Entry], focus: &[(u32, isize)]) -> bool {
    put(&merged(&read(), session(), wins, focus))
}

/// Shows every window the record holds for this session that is still the window that was hidden, and keeps in the record only
/// what refused. Safe to call from any process of the user (the bar when it ends for good or Explorer stays, `--restore
/// --show-hidden`). The number of windows asked to show.
pub(crate) fn restore_all() -> usize {
    let r = read();
    if r.wins.is_empty() {
        return 0;
    }
    let mut asked = 0;
    // SAFETY: ShowWindowAsync on handles that were just checked to be the windows that were hidden; it never waits for them.
    let keep = restore(&r, session(), |w| unsafe { crate::desks_win::same(w) }, |e| unsafe {
        asked += 1;
        crate::desks_win::bring_back(e.id, e.how) || GetLastError() != 5 // ERROR_ACCESS_DENIED: UIPI, try again later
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

    fn e(session: u32, h: isize, desk: u32, owner: isize) -> Entry {
        Entry { session, id: w(h), desk, owner, how: 0 }
    }

    fn rec(wins: Vec<Entry>) -> Record {
        Record { wins, focus: Vec::new() }
    }

    #[test]
    fn the_record_reads_back_what_was_written_and_skips_what_is_not_a_line() {
        let r = Record { wins: vec![e(1, 10, 2, 0), e(1, 11, 2, 10), e(2, 30, 0, 0)], focus: vec![(1, 2, 10)] };
        assert_eq!(parse(&format(&r)), r);
        let text = format!("{}\nnot a line\n1\t5\t6\n1\t0\t1\t2\t3\n1\t7\t8\t9\t10\textra\non\t1\t10\tx\t0\n", format(&rec(vec![e(1, 10, 0, 0)])));
        assert_eq!(parse(&text), rec(vec![e(1, 10, 0, 0)]), "a line cut short, a null window, a line too long and a broken desktop line are skipped");
    }

    #[test]
    fn an_older_bar_reads_every_window_of_a_newer_record() {
        // the window lines are what the bar before desktops were kept read: exactly five numbers, the rest starts with a word
        let text = format(&Record { wins: vec![e(1, 10, 2, 0), e(1, 11, 2, 10)], focus: vec![(1, 2, 10)] });
        let old: Vec<&str> = text.lines().filter(|l| l.split('\t').count() == 5 && l.split('\t').all(|f| f.parse::<i64>().is_ok())).collect();
        assert_eq!(old.len(), 2);
    }

    #[test]
    fn writing_replaces_this_sessions_lines_and_keeps_the_others() {
        let old = Record { wins: vec![e(1, 1, 2, 0), e(2, 2, 3, 0), e(1, 3, 2, 0)], focus: vec![(1, 2, 1), (2, 3, 2)] };
        let m = merged(&old, 1, &[e(0, 4, 5, 0), e(0, 4, 5, 0), e(0, 5, 5, 4)], &[(5, 4)]);
        assert_eq!(m.wins, vec![e(2, 2, 3, 0), e(1, 4, 5, 0), e(1, 5, 5, 4)]);
        assert_eq!(m.focus, vec![(2, 3, 2), (1, 5, 4)]);
        assert_eq!(merged(&old, 1, &[], &[]).wins, vec![e(2, 2, 3, 0)], "nothing hidden: only the other session is left");
    }

    #[test]
    fn a_restarted_bar_keeps_the_windows_hidden_on_their_desktops() {
        // desktops 1 (current), 2 and 3; window 10 on 2 with its dialog 11, window 12 on 3, the focus of 2 on 10
        let r = Record { wins: vec![e(1, 10, 2, 0), e(1, 11, 2, 10), e(1, 12, 3, 0)], focus: vec![(1, 2, 10), (1, 3, 99)] };
        let a = adopt(&r, 1, &[1, 2, 3], 1, |_| true);
        assert_eq!(a.keep, vec![(w(10), 2, vec![w(11)], 0), (w(12), 3, vec![], 0)]);
        assert!(a.show.is_empty());
        assert_eq!(a.focus, vec![(2, w(10))], "a focus on a window that is not taken back is dropped");
    }

    #[test]
    fn what_a_restarted_bar_cannot_place_for_sure_is_shown_and_what_is_gone_is_dropped() {
        let r = rec(vec![
            e(1, 10, 9, 0),  // its desktop is gone (the desktops file was lost or edited)
            e(1, 11, 1, 0),  // the current desktop's: it was on its way back when the bar stopped
            e(1, 12, 0, 0),  // written by a bar that did not keep desktops
            e(1, 13, 9, 10), // owned by a window that is not taken back
            e(1, 14, 2, 0),  // gone, or its handle belongs to another window now
            e(2, 15, 2, 0),  // another session's
        ]);
        let a = adopt(&r, 1, &[1, 2], 1, |x| x.hwnd != 14);
        assert!(a.keep.is_empty());
        assert_eq!(a.show, vec![(w(10), 0), (w(11), 0), (w(12), 0), (w(13), 0)]);
    }

    #[test]
    fn restoring_shows_each_window_of_this_session_once_in_order_while_it_is_the_same_window() {
        let r = rec(vec![e(1, 1, 2, 0), e(2, 2, 2, 0), e(1, 3, 2, 0), e(1, 1, 2, 0), e(1, 4, 3, 0)]);
        let mut shown = Vec::new();
        // window 3's handle now belongs to a new window (or nothing): it is left alone
        let keep = restore(&r, 1, |x| x.hwnd != 3, |x| {
            shown.push(x.id.hwnd);
            true
        });
        assert_eq!(shown, vec![1, 4]);
        assert_eq!(keep.wins, vec![e(2, 2, 2, 0)], "the other session's window waits for its own bar");
    }

    #[test]
    fn a_window_that_refuses_stays_in_the_record_for_a_later_try() {
        let r = rec(vec![e(1, 1, 2, 0), e(1, 2, 2, 0)]);
        let keep = restore(&r, 1, |_| true, |x| x.id.hwnd != 2);
        assert_eq!(keep.wins, vec![e(1, 2, 0, 0)], "and the bar that finds it shows it, it has no desktop any more");
        // and a record of handles from before a reboot shows nothing at all
        let mut asked = 0;
        assert!(restore(&r, 1, |_| false, |_| { asked += 1; true }).wins.is_empty());
        assert_eq!(asked, 0);
    }

    #[test]
    fn a_parked_store_frame_is_kept_as_parked_and_an_older_record_reads_as_hidden() {
        let r = Record { wins: vec![Entry { how: 1, ..e(1, 10, 2, 0) }, Entry { how: 2, ..e(1, 11, 2, 0) }], focus: vec![] };
        let back = parse(&format(&r));
        assert_eq!(back, r);
        let a = adopt(&back, 1, &[1, 2], 1, |_| true);
        assert_eq!(a.keep.iter().map(|k| k.3).collect::<Vec<_>>(), vec![1, 2], "a restarted bar takes them back parked");
        // shown for good: each as it was taken off
        let mut how = Vec::new();
        restore(&back, 1, |_| true, |x| {
            how.push(x.how);
            true
        });
        assert_eq!(how, vec![1, 2]);
        // a desktop line of the bar before parking (no sixth field) is a hidden window
        assert_eq!(parse("1\t10\t50\t60\t7\non\t1\t10\t2\t0\n").wins[0].how, 0);
    }

    #[test]
    fn only_the_bar_ending_for_good_shows_the_windows() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(!shows_hidden(&args(&["topbar.exe", "--restore"])), "the installer's update and the watchdog's restart: a bar comes next");
        assert!(shows_hidden(&args(&["topbar.exe", "--restore", SHOW_HIDDEN])), "uninstall and the give-back to Explorer");
    }
}
