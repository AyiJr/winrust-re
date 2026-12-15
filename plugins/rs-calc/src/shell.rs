//! What the calculator asks of Windows before it has a window: is another one open, and Windows' own calculator when ours cannot start.
//!
//! One window at a time: the history and the memory are one file, and two windows would write over each other's. A second start brings the
//! first window forward and ends; it was started by the user's click, so Windows lets it give the foreground away.
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
use windows_sys::Win32::System::Diagnostics::Debug::{DebugActiveProcessStop, DebugSetProcessKillOnExit};
use windows_sys::Win32::System::Threading::{CreateMutexW, CreateProcessW, DEBUG_ONLY_THIS_PROCESS, PROCESS_INFORMATION, STARTUPINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindowAsync};
use winrust_common::wide;

/// The class of the window.
pub const CLASS: &str = "WinRustCalc";
const MUTEX: &str = "Local\\WinRustCalc.Window";

/// Makes the mutex `name`: true for the first to ask, which keeps it to its end.
fn hold(name: &str) -> bool {
    // SAFETY: a named mutex of ours; `GetLastError` is read straight after the call that sets it. The handle goes with the process.
    unsafe {
        let m = CreateMutexW(std::ptr::null(), 0, wide(name).as_ptr());
        !m.is_null() && GetLastError() != ERROR_ALREADY_EXISTS
    }
}

/// True when another copy has its window open (or is making it: it is waited for a few seconds), which then stands in front.
pub fn another_came_forward() -> bool {
    if hold(MUTEX) {
        return false;
    }
    for _ in 0..50 {
        // SAFETY: a lookup by a class name of ours, and plain calls on the window found.
        unsafe {
            let h = FindWindowW(wide(CLASS).as_ptr(), std::ptr::null());
            if !h.is_null() {
                if IsIconic(h) != 0 {
                    ShowWindowAsync(h, SW_RESTORE);
                }
                return SetForegroundWindow(h) != 0;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// What Windows' calculator was given, when we were started in its place: Windows puts its path in front of its own arguments.
pub fn calc_args(args: &[String]) -> &[String] {
    match args.first() {
        Some(a) if a.trim_matches('"').to_ascii_lowercase().ends_with("calc.exe") => &args[1..],
        _ => &[],
    }
}

/// Starts `exe` past the redirect that starts us in its place (Image File Execution Options): a process begun under a debugger is not
/// looked up there. It is let go at once. True when it runs.
///
/// The same few lines as `spawn_past_ifeo` of plugins/rtaskmgr-win32/src/sys.rs: they belong in `common/`, for every program that stands in for one of
/// Windows'.
fn spawn_past_ifeo(exe: &str, args: &[String]) -> bool {
    let line = std::iter::once(exe).chain(args.iter().map(String::as_str)).map(|a| if a.is_empty() || a.contains([' ', '\t']) { format!("\"{a}\"") } else { a.to_string() }).collect::<Vec<_>>().join(" ");
    // SAFETY: the strings live through the call, the command line is a buffer of ours that may be written to, both handles are closed once.
    unsafe {
        let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..std::mem::zeroed() };
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        if CreateProcessW(wide(exe).as_ptr(), wide(&line).as_mut_ptr(), std::ptr::null(), std::ptr::null(), 0, DEBUG_ONLY_THIS_PROCESS, std::ptr::null(), std::ptr::null(), &si, &mut pi) == 0 {
            return false;
        }
        DebugSetProcessKillOnExit(0); // our end must not take it down
        DebugActiveProcessStop(pi.dwProcessId);
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
    }
    true
}

/// Windows' own calculator, with the arguments it was asked for.
pub fn windows_calculator(args: &[String]) -> bool {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    spawn_past_ifeo(&format!(r"{root}\System32\calc.exe"), args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_argument_of_a_redirected_start_is_not_ours() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(calc_args(&a(&["C:\\Windows\\System32\\calc.exe", "x", "y z"])), a(&["x", "y z"]));
        assert_eq!(calc_args(&a(&["\"C:\\WINDOWS\\system32\\CALC.EXE\""])), a(&[]));
        assert!(calc_args(&a(&["other"])).is_empty() && calc_args(&[]).is_empty());
    }

    #[test]
    fn only_the_first_holds_the_mutex() {
        let name = format!("Local\\WinRustCalc.Test.{}", std::process::id());
        assert!(hold(&name) && !hold(&name));
    }

    #[test]
    fn a_process_started_past_the_redirect_runs_to_its_end() {
        let out = std::env::temp_dir().join(format!("rs-calc-spawn-{}", std::process::id()));
        let _ = std::fs::remove_file(&out);
        let cmd = std::env::var("ComSpec").unwrap();
        assert!(spawn_past_ifeo(&cmd, &["/c".into(), "echo".into(), "ran>".into(), out.to_string_lossy().into_owned()]));
        let end = std::time::Instant::now() + Duration::from_secs(10);
        while !std::fs::read_to_string(&out).is_ok_and(|s| s.contains("ran")) {
            assert!(std::time::Instant::now() < end, "a process we did not let go would hang");
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = std::fs::remove_file(&out);
        assert!(!spawn_past_ifeo("C:\\no such folder\\no.exe", &[]));
    }
}
