//! Step 3.3. One window at a time: a named mutex, finding the window, and `WM_COPYDATA` carrying the paths of a second launch
//! (PLAN 3.6). The packing of the paths is tested.
//!
//! A start asks `hold` first: the copy that makes the mutex is the one that runs, and any later copy (even one that started in the same
//! instant) is the second, so two starts cannot both think they are alone. The second finds the first's window (waiting a few seconds
//! while that one is still making it), hands its paths over, and ends; the window takes them with `App::copy_data`
//! (`View::on_copy_data`), opens them as the queue, and comes forward. If the first does not answer, the second runs on its own.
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

/// The class of the player's window (`Options::class` in `main`).
pub const CLASS: &str = "WinRustVideo";
/// Held by the copy that owns the window, from the start of the program to its end.
const MUTEX: &str = "Local\\WinRustVideo.Window";
/// The `dwData` of the second launch's `WM_COPYDATA` ("WRVV"): the window takes no other.
pub const TAG: usize = 0x5752_5656;
/// How long a second launch waits for the first one's window to appear: this many steps of `STEP`.
const WAIT_STEPS: u32 = 50;
const STEP: Duration = Duration::from_millis(100);
/// How long the first window may take to answer a hand-over before the second runs on its own.
const ANSWER_MS: u32 = 3000;

/// The paths, as one `WM_COPYDATA` payload: each in UTF-16 (a path need not be valid Unicode, so the units are kept as they are),
/// each followed by a NUL. No paths is a single NUL, so that "only come forward" still carries a byte (the host refuses an empty payload).
pub fn pack(paths: &[PathBuf]) -> Vec<u8> {
    let mut units: Vec<u16> = Vec::new();
    for p in paths {
        units.extend(p.as_os_str().encode_wide().filter(|&u| u != 0));
        units.push(0);
    }
    if units.is_empty() {
        units.push(0);
    }
    units.iter().flat_map(|u| u.to_le_bytes()).collect()
}

/// The paths of a payload made by `pack`; an empty one between two NULs is not a path, and a stray last byte is dropped.
pub fn unpack(data: &[u8]) -> Vec<PathBuf> {
    let units: Vec<u16> = data.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
    units.split(|&u| u == 0).filter(|p| !p.is_empty()).map(|p| PathBuf::from(OsString::from_wide(p))).collect()
}

/// The command line's paths made absolute: the first copy runs in another folder, so a relative name means nothing to it.
pub fn absolute(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    paths.into_iter().map(|p| std::path::absolute(&p).unwrap_or(p)).collect()
}

/// Makes the mutex `name`: true when this is the first to (the copy that owns the window). Another copy's mutex, even one out of our
/// reach (an administrator's), says the same as an existing one: false. The handle is never closed; it goes with the process.
fn hold_named(name: &str) -> bool {
    // SAFETY: a named mutex of ours with a NUL-terminated name; `GetLastError` is read straight after the call that sets it.
    unsafe {
        let m = CreateMutexW(std::ptr::null(), 0, wide(name).as_ptr());
        !m.is_null() && GetLastError() != ERROR_ALREADY_EXISTS
    }
}

/// This copy is the one that makes the window (true), or another already has (false: hand the paths over).
pub fn hold() -> bool {
    hold_named(MUTEX)
}

/// The window of the copy that owns it, waiting a few seconds if that copy is still making it.
pub fn running() -> Option<isize> {
    let find = || {
        // SAFETY: a lookup by a class name of ours.
        let h = unsafe { FindWindowW(wide(CLASS).as_ptr(), std::ptr::null()) };
        (!h.is_null()).then_some(h as isize)
    };
    for _ in 0..WAIT_STEPS {
        if let Some(h) = find() {
            return Some(h);
        }
        std::thread::sleep(STEP);
    }
    None
}

/// Sends `paths` to the window `h` and lets it have the foreground, which this copy was given by the click or the key that started it.
/// True when the window took them.
pub fn hand_over(h: isize, paths: &[PathBuf]) -> bool {
    if h == 0 {
        return false;
    }
    let data = pack(paths);
    let cds = COPYDATASTRUCT { dwData: TAG, cbData: data.len() as u32, lpData: data.as_ptr() as *mut _ };
    let mut answer = 0usize;
    // SAFETY: `cds` and the bytes it points to live until the call returns, and the send is synchronous: the window has read them by then.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h as HWND, &mut pid);
        AllowSetForegroundWindow(pid);
        SendMessageTimeoutW(h as HWND, WM_COPYDATA, 0, std::ptr::from_ref(&cds) as isize, SMTO_ABORTIFHUNG, ANSWER_MS, &mut answer) != 0 && answer == 1
    }
}

/// The window comes to the front, out of the taskbar if it was minimized. Windows allows it because the copy that handed the paths over
/// was started by the user and said so (`AllowSetForegroundWindow` in `hand_over`).
pub fn bring_forward(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    // SAFETY: plain calls on our own window.
    unsafe {
        if IsIconic(hwnd as HWND) != 0 {
            ShowWindow(hwnd as HWND, SW_RESTORE);
        }
        SetForegroundWindow(hwnd as HWND);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use windows_sys::Win32::{
        Foundation::{LPARAM, LRESULT, WPARAM},
        UI::WindowsAndMessaging::{CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, WNDCLASSW, WS_POPUP},
    };

    fn paths(list: &[&str]) -> Vec<PathBuf> {
        list.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn paths_survive_the_packing_in_order_with_spaces_and_non_latin_names() {
        let list = paths(&["C:\\Видео\\фильм номер 1.mkv", "D:\\a b\\c.mp4", "E:\\папка", "\\\\server\\share\\日本語.mp4"]);
        assert_eq!(unpack(&pack(&list)), list);
        // a payload is never empty, whatever it carries
        assert_eq!(pack(&[]).len(), 2);
        assert!(unpack(&pack(&[])).is_empty());
    }

    #[test]
    fn a_path_that_is_not_valid_unicode_is_kept_as_it_is() {
        // a lone surrogate is legal in a Windows name
        let odd = PathBuf::from(OsString::from_wide(&[u16::from(b'C'), u16::from(b':'), u16::from(b'\\'), 0xD800, u16::from(b'.')]));
        assert_eq!(unpack(&pack(std::slice::from_ref(&odd))), vec![odd]);
    }

    #[test]
    fn a_damaged_payload_gives_what_it_can() {
        let mut data = pack(&paths(&["C:\\a.mp4", "C:\\b.mp4"]));
        // an odd last byte is dropped, an empty name between two NULs is not a path
        data.push(0x41);
        assert_eq!(unpack(&data), paths(&["C:\\a.mp4", "C:\\b.mp4"]));
        assert_eq!(unpack(&[0, 0, 0, 0, b'x', 0, 0, 0]), paths(&["x"]));
        assert!(unpack(&[]).is_empty());
        // a NUL inside a name cannot be sent: it would split the path in two, so it is left out
        let split = pack(&[PathBuf::from(OsString::from_wide(&[u16::from(b'a'), 0, u16::from(b'b')]))]);
        assert_eq!(unpack(&split), paths(&["ab"]));
    }

    #[test]
    fn a_relative_name_is_made_absolute_from_the_folder_it_was_typed_in() {
        let there = absolute(paths(&["movie.mkv", "C:\\x\\y.mp4"]));
        assert!(there[0].is_absolute() && there[0].ends_with("movie.mkv"));
        assert_eq!(there[1], PathBuf::from("C:\\x\\y.mp4"));
    }

    #[test]
    fn only_the_first_to_make_the_mutex_owns_it() {
        // a name of this test's own: the real mutex is the running player's, never touched here
        let name = format!("Local\\WinRustVideo.Test.{}", std::process::id());
        assert!(hold_named(&name), "the first owns it");
        assert!(!hold_named(&name), "the second is told so");
    }

    static GOT: Mutex<Vec<(usize, Vec<PathBuf>)>> = Mutex::new(Vec::new());

    unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if m == WM_COPYDATA {
            // SAFETY: the sender's COPYDATASTRUCT, valid while the message is answered.
            let (tag, bytes) = unsafe {
                let c = &*(lp as *const COPYDATASTRUCT);
                (c.dwData, std::slice::from_raw_parts(c.lpData.cast::<u8>(), c.cbData as usize))
            };
            GOT.lock().unwrap().push((tag, unpack(bytes)));
            return 1;
        }
        // SAFETY: the default answer to a message of ours.
        unsafe { DefWindowProcW(h, m, wp, lp) }
    }

    /// A window of a class of its own, never shown, stands for the running player: what `hand_over` sends it arrives as it would at the
    /// real one. The player's own class is not looked up, so a player the user has open is neither found nor sent anything.
    #[test]
    fn a_second_launch_hands_its_paths_to_the_window_and_is_told_they_were_taken() {
        let class = wide(&format!("WinRustVideoTest{}", std::process::id()));
        // SAFETY: a class and a window of this test, destroyed at its end.
        unsafe {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: class.as_ptr(), ..std::mem::zeroed() });
            let h = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            assert!(!h.is_null(), "a window to hand over to");
            assert!(hand_over(h as isize, &paths(&["C:\\Видео\\one.mkv", "D:\\two words.mp4"])), "the window said it took them");
            assert!(hand_over(h as isize, &[]), "a hand-over with no paths only asks to come forward");
            DestroyWindow(h);
        }
        let got = GOT.lock().unwrap().clone();
        assert_eq!(got, vec![(TAG, paths(&["C:\\Видео\\one.mkv", "D:\\two words.mp4"])), (TAG, Vec::new())]);
    }

    #[test]
    fn no_window_takes_nothing() {
        assert!(!hand_over(0, &paths(&["a.mp4"])));
    }
}
