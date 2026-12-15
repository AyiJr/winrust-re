//! What the program asks of Windows round its window: one window at a time, standing in for `mmc devmgmt.msc`, Windows' own Device
//! Manager when ours cannot start, administrator rights, the Event Viewer, a restart, and the news that devices changed.
//!
//! rs-mmc (mmc.exe's stand-in) decides which console is ours and sends only devmgmt.msc here, with mmc's arguments:
//! `rs-devices.exe "C:\Windows\System32\mmc.exe" "C:\Windows\system32\devmgmt.msc" [/s]`. The window ignores them.
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::{CreateMutexW, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, IsUserAnAdmin, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, SetWindowSubclass, ShellExecuteExW, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::{DBT_DEVNODES_CHANGED, FindWindowW, IsIconic, PostMessageW, SW_RESTORE, SW_SHOWNORMAL, SetForegroundWindow, ShowWindowAsync, WM_APP, WM_DEVICECHANGE};
use winrust_common::wide;

/// The class of the window.
pub const CLASS: &str = "WinRustDevices";
const MUTEX: &str = "Local\\WinRustDevices.Window";
/// Posted to the window when Windows says the device tree changed.
pub const WM_DEVICES_CHANGED: u32 = WM_APP + 2;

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

/// `--after=<pid>`: the copy that asked for administrator rights is closing; wait for it to be gone (it holds the mutex).
pub fn wait_for_predecessor(args: &[String]) {
    let Some(pid) = args.iter().find_map(|a| a.strip_prefix("--after=")).and_then(|p| p.parse::<u32>().ok()) else { return };
    // SAFETY: a handle that may only be waited on, closed once.
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !h.is_null() {
            WaitForSingleObject(h, 10_000);
            CloseHandle(h);
        }
    }
}

fn system32() -> String {
    format!(r"{}\System32", std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()))
}

/// The real mmc with `args`, past the redirect that would start rs-mmc in its place. True when it runs.
pub fn real_mmc(args: &[String]) -> bool {
    let exe = format!(r"{}\mmc.exe", system32());
    let line = std::iter::once(exe.as_str()).chain(args.iter().map(String::as_str)).map(|a| if a.is_empty() || a.contains([' ', '\t']) { format!("\"{}\"", a.trim_matches('"')) } else { a.to_string() }).collect::<Vec<_>>().join(" ");
    // SAFETY: the process handle `spawn_past` handed us, closed once.
    winrust_common::ifeo::spawn_past(&exe, &line).map(|h| unsafe { CloseHandle(h) }).is_ok()
}

/// Windows' own Device Manager.
pub fn windows_device_manager() -> bool {
    let s = system32();
    real_mmc(&[format!(r"{s}\devmgmt.msc")])
}

/// The process runs with administrator rights (elevated).
pub fn is_admin() -> bool {
    // SAFETY: no arguments.
    unsafe { IsUserAnAdmin() != 0 }
}

/// Starts this program again with administrator rights (Windows asks the user); true when the new one runs, and this one must close.
pub fn relaunch_as_admin() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let (verb, file, params) = (wide("runas"), winrust_common::wide_os(&exe), wide(&format!("--after={}", std::process::id())));
    // SAFETY: every string lives through the call; the process handle it returns is closed.
    unsafe {
        let mut sei: SHELLEXECUTEINFOW = std::mem::zeroed();
        sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        sei.fMask = SEE_MASK_NOCLOSEPROCESS;
        sei.lpVerb = verb.as_ptr();
        sei.lpFile = file.as_ptr();
        sei.lpParameters = params.as_ptr();
        sei.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut sei) == 0 {
            return false;
        }
        if !sei.hProcess.is_null() {
            CloseHandle(sei.hProcess);
        }
    }
    true
}

/// The Event Viewer at the Plug and Play log (`Kernel-PnP/Configuration`).
pub fn open_event_viewer() {
    // SAFETY: strings that live through the call.
    unsafe {
        ShellExecuteW(std::ptr::null_mut(), wide("open").as_ptr(), wide("eventvwr.exe").as_ptr(), wide("/c:Microsoft-Windows-Kernel-PnP/Configuration").as_ptr(), std::ptr::null(), SW_SHOWNORMAL);
    }
}

/// Restarts the PC, as the toast's button says (programs may still ask to save).
pub fn restart_pc() {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new(format!(r"{}\shutdown.exe", system32())).args(["/r", "/t", "0"]).creation_flags(0x0800_0000).spawn();
}

unsafe extern "system" fn on_message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    if msg == WM_DEVICECHANGE && wp == DBT_DEVNODES_CHANGED as usize {
        // SAFETY: posting to our own window.
        unsafe { PostMessageW(hwnd, WM_DEVICES_CHANGED, 0, 0) };
    }
    // SAFETY: the rest goes on to the window's own procedure.
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

/// Every top-level window hears `WM_DEVICECHANGE`; the toolkit's window procedure does not pass it on, so a subclass turns it into
/// [`WM_DEVICES_CHANGED`], which reaches `App::message`.
pub fn hear_device_changes(hwnd: isize) {
    // SAFETY: a subclass of our own window, on its thread.
    unsafe { SetWindowSubclass(hwnd as HWND, Some(on_message), 1, 0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_holds_the_mutex() {
        let name = format!("Local\\WinRustDevices.Test.{}", std::process::id());
        assert!(hold(&name) && !hold(&name));
    }
}
