//! Which start opens a window and which hands its files to one that is open.
//!
//! A program that starts the notepad with a file may wait for it to end (git with a commit message, a script's `start /wait`): that start
//! must live as long as its text is on the screen. So:
//! * started in the place of Windows' Notepad, with `/A` `/W` `/P` `/PT`, or with `--wait`: a window of its own, that nobody else puts tabs in;
//! * started as `rs-notepad.exe <files>` (a double click on a file): the files become tabs of the shared window if there is one, and this
//!   start ends; otherwise its window is the shared one;
//! * started without a file: a new window.
use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::time::Duration;

use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND},
    System::{DataExchange::COPYDATASTRUCT, Threading::CreateMutexW},
    UI::WindowsAndMessaging::{AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, IsIconic, SMTO_ABORTIFHUNG, SW_RESTORE, SendMessageTimeoutW, SetForegroundWindow, ShowWindow, WM_COPYDATA},
};
use winrust_common::wide;

/// The class of the shared window, and of the others.
pub const SHARED: &str = "WinRustNotepad";
pub const OWN: &str = "WinRustNotepadOwn";
const MUTEX: &str = "Local\\WinRustNotepad.Window";
/// The `dwData` of the hand-over ("WRNP").
pub const TAG: usize = 0x5752_4E50;

/// Each path in UTF-16 as it is, ended by a NUL.
fn pack(paths: &[PathBuf]) -> Vec<u8> {
    paths.iter().flat_map(|p| p.as_os_str().encode_wide().filter(|&u| u != 0).chain([0])).flat_map(u16::to_le_bytes).collect()
}
pub fn unpack(data: &[u8]) -> Vec<PathBuf> {
    let units: Vec<u16> = data.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
    units.split(|&u| u == 0).filter(|p| !p.is_empty()).map(|p| PathBuf::from(OsString::from_wide(p))).collect()
}

/// True for the one process whose window is the shared one; the handle goes with the process.
pub fn hold() -> bool {
    // SAFETY: a named mutex of ours; `GetLastError` is read straight after the call that sets it.
    unsafe {
        let m = CreateMutexW(std::ptr::null(), 0, wide(MUTEX).as_ptr());
        !m.is_null() && GetLastError() != ERROR_ALREADY_EXISTS
    }
}

/// Gives `paths` to the shared window, waiting for it if it is still being made (several files opened at once are several starts). False
/// when it does not answer, or is an administrator's and may not be reached: this start opens its own.
pub fn hand_over(paths: &[PathBuf]) -> bool {
    let data = pack(paths);
    for _ in 0..50 {
        // SAFETY: a lookup by our own class; the data lives until the send returns, which is when the window has read it.
        unsafe {
            let h: HWND = FindWindowW(wide(SHARED).as_ptr(), std::ptr::null());
            if !h.is_null() {
                let cds = COPYDATASTRUCT { dwData: TAG, cbData: data.len() as u32, lpData: data.as_ptr() as *mut _ };
                let (mut pid, mut answer) = (0, 0usize);
                GetWindowThreadProcessId(h, &mut pid);
                AllowSetForegroundWindow(pid);
                return SendMessageTimeoutW(h, WM_COPYDATA, 0, std::ptr::from_ref(&cds) as isize, SMTO_ABORTIFHUNG, 5000, &mut answer) != 0 && answer == 1;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// The window comes to the front, out of the taskbar if it was minimized.
pub fn bring_forward(hwnd: isize) {
    if hwnd != 0 {
        // SAFETY: plain calls on our own window.
        unsafe {
            if IsIconic(hwnd as HWND) != 0 {
                ShowWindow(hwnd as HWND, SW_RESTORE);
            }
            SetForegroundWindow(hwnd as HWND);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_survive_the_hand_over_as_they_are() {
        let odd = PathBuf::from(OsString::from_wide(&[67, 58, 92, 0xD800, 46]));
        let list = vec![PathBuf::from(r"C:\мои файлы\a b.txt"), odd, PathBuf::from(r"\\server\share\日本.md")];
        assert_eq!(unpack(&pack(&list)), list);
        assert!(unpack(&[1]).is_empty());
    }
}
