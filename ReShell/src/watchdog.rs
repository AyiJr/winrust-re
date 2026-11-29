//! Safety net for topbar: if the bar process is gone while the real taskbar is still hidden (crash, kill, bad boot),
//! the user would have no taskbar at all. reshell is already running from the Run key, so it watches: first
//! `topbar.exe --restore` (the taskbar is back at once), then it starts the bar again. A bar that keeps dying is given up
//! after `MAX_RESTARTS` tries in a row, so a bar that crashes on start cannot loop forever; but the taskbar is still brought
//! back (once per broken spell) when the budget is spent: a given-up bar must never leave a hidden taskbar behind. A bar
//! that is there but hung counts as down. The tries start over after a stable minute.
use std::{os::windows::process::CommandExt, process::Command, thread, time::Duration};
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, IsWindowVisible};

const MAX_RESTARTS: u32 = 3;
const STABLE_CHECKS: u32 = 12; // ~60 s of a running bar: it was a one-off crash, the tries start over

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Broken = no bar, and a taskbar that exists but is hidden.
fn broken(bar_up: bool, tray_present: bool, tray_visible: bool) -> bool {
    !bar_up && tray_present && !tray_visible
}

#[derive(Debug, PartialEq, Eq)]
enum Act {
    Nothing,
    /// Bring the taskbar back, then start the bar again.
    Recover,
    /// The restart budget is spent: only bring the taskbar back, the bar is not started again.
    RestoreOnly,
}

#[derive(Default)]
struct Guard {
    strikes: u32,
    restarts: u32,
    stable: u32,
}

impl Guard {
    /// One look (every 5 s): what to do now.
    fn step(&mut self, bar_up: bool, broke: bool) -> Act {
        self.stable = if bar_up { self.stable + 1 } else { 0 };
        if self.stable >= STABLE_CHECKS {
            self.restarts = 0;
        }
        self.strikes = if broke { self.strikes + 1 } else { 0 };
        // two checks in a row (~10 s): a bar that is only just starting must not be "restored" under its feet
        if self.strikes == 2 {
            self.strikes = 0;
            if self.restarts < MAX_RESTARTS {
                self.restarts += 1;
                return Act::Recover;
            }
            return Act::RestoreOnly;
        }
        Act::Nothing
    }
}

/// What `topbar.exe` is asked before the bar starts again (`Recover`): the taskbar back, and the windows the bar hid for its
/// own desktops left hidden for the bar that comes, which puts them back on their desktops. When the bar is given up
/// (`RestoreOnly`) they are shown too: no bar will come for them.
fn restore_args(act: &Act) -> &'static [&'static str] {
    if *act == Act::RestoreOnly { &["--restore", "--show-hidden"] } else { &["--restore"] }
}

pub fn run() {
    let mut g = Guard::default();
    loop {
        thread::sleep(Duration::from_secs(5));
        // answers, not just exists: a hung bar has hidden the taskbar and does nothing (two checks in a row are needed, see `step`)
        let up = winrust_common::proc::bar_responsive();
        let tray = unsafe { FindWindowW(wide("Shell_TrayWnd").as_ptr(), std::ptr::null()) };
        let broke = broken(up, !tray.is_null(), !tray.is_null() && unsafe { IsWindowVisible(tray) } != 0);
        let act = g.step(up, broke);
        if act != Act::Nothing && let Ok(exe) = std::env::current_exe() {
            let topbar = exe.with_file_name("topbar.exe");
            let _ = Command::new(&topbar).args(restore_args(&act)).creation_flags(0x0800_0000).status();
            if act == Act::Recover {
                let _ = Command::new(&topbar).creation_flags(0x0800_0000).spawn(); // detached: the bar outlives this call
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_bar_gone_and_taskbar_hidden_is_broken() {
        assert!(broken(false, true, false));
        assert!(!broken(true, true, false)); // bar running: taskbar is meant to be hidden
        assert!(!broken(false, true, true)); // taskbar already back
        assert!(!broken(false, false, false)); // explorer restarting
    }

    #[test]
    fn recovers_after_two_broken_checks() {
        let mut g = Guard::default();
        assert_eq!(g.step(false, true), Act::Nothing);
        assert_eq!(g.step(false, true), Act::Recover);
    }

    #[test]
    fn a_bar_that_keeps_crashing_is_given_up() {
        let mut g = Guard::default();
        let mut recovered = 0;
        for _ in 0..40 {
            // the bar starts, dies at once: broken again
            if g.step(false, true) == Act::Recover {
                recovered += 1;
            }
        }
        assert_eq!(recovered, MAX_RESTARTS);
    }

    #[test]
    fn a_spent_budget_still_restores_the_taskbar() {
        let mut g = Guard::default();
        let acts: Vec<Act> = (0..2 * (MAX_RESTARTS + 1)).map(|_| g.step(false, true)).collect();
        assert_eq!(acts.iter().filter(|a| **a == Act::Recover).count() as u32, MAX_RESTARTS);
        assert_eq!(acts.last(), Some(&Act::RestoreOnly), "the fourth broken spell restores without starting the bar");
        // and a taskbar that is back (no longer broken) asks for nothing more
        assert_eq!(g.step(false, false), Act::Nothing);
    }

    #[test]
    fn the_windows_of_the_bars_desktops_are_shown_only_when_the_bar_is_given_up() {
        assert_eq!(restore_args(&Act::Recover), ["--restore"], "the bar starts again and takes them back");
        assert_eq!(restore_args(&Act::RestoreOnly), ["--restore", "--show-hidden"]);
    }

    #[test]
    fn a_stable_bar_gives_the_tries_back() {
        let mut g = Guard::default();
        for _ in 0..4 {
            g.step(false, true);
        }
        assert_eq!(g.restarts, 2);
        for _ in 0..STABLE_CHECKS {
            g.step(true, false);
        }
        assert_eq!(g.restarts, 0);
    }
}
