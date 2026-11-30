//! One start at a time for a file: a program that takes a moment to appear (the shell checks a downloaded exe, an antivirus looks
//! at it) shows nothing meanwhile, so the next click starts it again, and three clicks were three copies. While a start is under
//! way, and for a moment after the shell's call returned, the same file is not started again; the window shows that it is starting.
use std::path::Path;

/// A start that never reports back (a shell extension that hangs) stops blocking after this long, ms.
const HANG: u64 = 10_000;
/// After the shell's call returned the program may still be coming up: the same file is not started again for this long, ms.
pub const LINGER: u64 = 1_500;
/// The window shows "starting" for at most this long, ms.
pub const PATIENCE: u64 = 5_000;

struct Start {
    key: String,
    at: u64,
    done: Option<u64>,
}

#[derive(Default)]
pub struct Gate {
    cur: Option<Start>,
}

fn key(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

impl Gate {
    /// A start of `p` at `now` (ms, any steady clock). False when the same file is being started already: it is not started again.
    pub fn begin(&mut self, p: &Path, now: u64) -> bool {
        let k = key(p);
        if let Some(s) = &self.cur
            && s.key == k
            && match s.done {
                None => now.saturating_sub(s.at) < HANG,
                Some(d) => now.saturating_sub(d) < LINGER,
            }
        {
            return false;
        }
        self.cur = Some(Start { key: k, at: now, done: None });
        true
    }

    /// The shell's call for `p` returned.
    pub fn done(&mut self, p: &Path, now: u64) {
        let k = key(p);
        if let Some(s) = self.cur.as_mut().filter(|s| s.key == k && s.done.is_none()) {
            s.done = Some(now);
        }
    }

    /// Something is being started and has not come back yet (what the window shows as "starting"), for `PATIENCE`.
    #[must_use]
    pub fn starting(&self, now: u64) -> bool {
        self.cur.as_ref().is_some_and(|s| s.done.is_none() && now.saturating_sub(s.at) < PATIENCE)
    }

    /// Whether `p` is the file that is being started.
    #[must_use]
    pub fn is_starting(&self, p: &Path, now: u64) -> bool {
        self.starting(now) && self.cur.as_ref().is_some_and(|s| s.key == key(p))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn the_same_file_is_started_once_while_it_is_starting_and_a_moment_after() {
        let (mut g, p) = (Gate::default(), PathBuf::from(r"C:\Tools\App.exe"));
        assert!(g.begin(&p, 1000));
        assert!(!g.begin(&p, 1200), "a second click while the shell is checking it");
        assert!(!g.begin(&PathBuf::from(r"c:\tools\app.EXE"), 2500), "the same file, spelled as Windows takes it");
        g.done(&p, 3000);
        assert!(!g.begin(&p, 4400), "it returned, the program may still be coming up");
        assert!(g.begin(&p, 4500), "and a deliberate second copy a moment later is allowed");
    }

    #[test]
    fn another_file_is_not_held_back_and_a_hung_start_lets_go() {
        let (mut g, p, q) = (Gate::default(), PathBuf::from(r"C:\a.exe"), PathBuf::from(r"C:\b.exe"));
        assert!(g.begin(&p, 1000));
        assert!(g.begin(&q, 1100), "a different program");
        assert!(g.begin(&p, 1200), "and the first one may start again: only the latest start is remembered");
        let mut g = Gate::default();
        assert!(g.begin(&p, 1000));
        assert!(!g.begin(&p, 10_999));
        assert!(g.begin(&p, 11_000), "a start that never came back does not block the file for ever");
    }

    #[test]
    fn it_shows_starting_only_until_the_call_returns_or_the_patience_is_out() {
        let (mut g, p, q) = (Gate::default(), PathBuf::from(r"C:\a.exe"), PathBuf::from(r"C:\b.exe"));
        assert!(!g.starting(0));
        g.begin(&p, 1000);
        assert!(g.starting(1100) && g.is_starting(&p, 1100));
        assert!(!g.is_starting(&q, 1100));
        assert!(!g.starting(6000), "five seconds is as long as it says so");
        g.begin(&q, 7000);
        g.done(&q, 7100);
        assert!(!g.starting(7200), "returned: nothing to wait for");
        // a late word about a file that is no longer the one being started changes nothing
        g.begin(&p, 9000);
        g.done(&q, 9100);
        assert!(g.starting(9200));
    }
}
