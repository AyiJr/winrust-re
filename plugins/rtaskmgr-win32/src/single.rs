//! One Task Manager at a time. A second start (Ctrl+Shift+Esc, which Windows turns into taskmgr.exe and so into us, the Start
//! menu, a shortcut) finds the window of the one already running, hidden in the tray or not, brings it forward and ends. The
//! renders, the benchmark and the self-tests never come here (their windows have a class of their own), and "Restart as
//! administrator" passes [`RELAUNCHED`] so the new copy does not hand itself back to the old one that is about to close.
use std::ptr::{null, null_mut};

use winapi::{
    shared::{minwindef::FALSE, windef::HWND, winerror::ERROR_ACCESS_DENIED},
    um::{
        errhandlingapi::GetLastError,
        handleapi::CloseHandle,
        synchapi::{CreateMutexW, OpenMutexW},
        winnt::SYNCHRONIZE,
        winuser::{AllowSetForegroundWindow, ChangeWindowMessageFilterEx, FindWindowW, GetWindowThreadProcessId, PostMessageW},
    },
};
use winrust_common::wide;

use crate::backend::MSG_TRAY_SHOW;

/// The class of the Task Manager's window (`Options::class` in `main`).
pub const CLASS: &str = "WinRustTaskMgr";
/// Held by the copy that makes the window, from just before the window is made: a start in that moment waits for the window.
const MUTEX: &str = "Local\\WinRustTaskMgr.Window";
/// The argument "Restart as administrator" starts the new copy with.
pub const RELAUNCHED: &str = "--relaunched";
/// `wp` of [`MSG_TRAY_SHOW`] from a second start that asked for the startup page (`taskmgr /0 /startup`, from Settings).
pub const SHOW_STARTUP: usize = 1;
/// The same for the Performance page (`taskmgr /performance`, from the bar's processor and memory widgets).
pub const SHOW_PERFORMANCE: usize = 2;

/// The page a start in place of taskmgr.exe asks for in its arguments: [`SHOW_STARTUP`], [`SHOW_PERFORMANCE`], or 0 for none.
pub fn asked(args: &str) -> usize {
    let a = args.to_lowercase();
    if a.contains("/startup") {
        SHOW_STARTUP
    } else if a.contains("/performance") {
        SHOW_PERFORMANCE
    } else {
        0
    }
}

/// The window of a Task Manager already running. When one is starting (it holds the mutex) but has no window yet, this waits for
/// the window a few seconds.
pub fn running() -> Option<isize> {
    let find = || {
        // SAFETY: a lookup by a class name of ours.
        let h = unsafe { FindWindowW(wide(CLASS).as_ptr(), null()) };
        (!h.is_null()).then_some(h as isize)
    };
    if let Some(h) = find() {
        return Some(h);
    }
    if !starting() {
        return None;
    }
    for _ in 0..50 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if let Some(h) = find() {
            return Some(h);
        }
    }
    None
}

/// Another copy holds the mutex. One with administrator rights made it out of our reach: opening it is refused, but it is there.
fn starting() -> bool {
    // SAFETY: a lookup by name; the handle is closed at once.
    unsafe {
        let m = OpenMutexW(SYNCHRONIZE, FALSE, wide(MUTEX).as_ptr());
        if m.is_null() {
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        CloseHandle(m);
        true
    }
}

/// This copy is the one that makes the window: the mutex is held for as long as it runs.
pub fn hold() {
    // SAFETY: a named mutex of ours, never closed (it goes with the process).
    unsafe { CreateMutexW(null_mut(), FALSE, wide(MUTEX).as_ptr()) };
}

/// Asks the running copy to show its window. We were started by a key or a click, so the foreground is ours to give: it may raise
/// its window. `page`: what [`asked`] found, the page to show it on.
pub fn bring(h: isize, page: usize) {
    // SAFETY: plain calls on a window of the Task Manager.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h as HWND, &mut pid);
        AllowSetForegroundWindow(pid);
        PostMessageW(h as HWND, MSG_TRAY_SHOW, page, 0);
    }
}

/// The window takes [`bring`]'s message from a copy without administrator rights when it has them (UIPI drops it otherwise).
pub fn accept(h: isize) {
    // SAFETY: a call on our own window.
    unsafe { ChangeWindowMessageFilterEx(h as HWND, MSG_TRAY_SHOW, 1 /* MSGFLT_ALLOW */, null_mut()) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    use winapi::{
        shared::minwindef::{LPARAM, LRESULT, UINT, WPARAM},
        um::{
            libloaderapi::GetModuleHandleW,
            winuser::{CloseDesktop, CreateDesktopW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, RegisterClassW, SetThreadDesktop, WNDCLASSW, WS_POPUP},
        },
    };

    static GOT: AtomicUsize = AtomicUsize::new(usize::MAX);
    unsafe extern "system" fn proc(h: HWND, m: UINT, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if m == MSG_TRAY_SHOW {
            GOT.store(wp, Relaxed);
            return 0;
        }
        unsafe { DefWindowProcW(h, m, wp, lp) }
    }

    /// A hidden window of the Task Manager's class on a desktop of its own, never switched to (FindWindow looks only at the calling
    /// thread's desktop, so a Task Manager the user runs is neither found nor sent anything).
    #[test]
    fn a_second_start_finds_the_hidden_window_and_asks_it_to_show() {
        std::thread::spawn(|| unsafe {
            let name = wide(&format!("winrust-tm-single-{}", std::process::id()));
            let desk = CreateDesktopW(name.as_ptr(), null(), null_mut(), 0, 0x1000_0000, null_mut()); // GENERIC_ALL
            assert!(!desk.is_null(), "CreateDesktop");
            assert!(SetThreadDesktop(desk) != 0, "SetThreadDesktop");
            let hi = GetModuleHandleW(null());
            let class = wide(CLASS);
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi, lpszClassName: class.as_ptr(), ..std::mem::zeroed() });
            let h = CreateWindowExW(0, class.as_ptr(), null(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), hi, null_mut());
            assert!(!h.is_null());
            accept(h as isize);
            assert_eq!(running(), Some(h as isize), "the window is found though it is hidden");
            assert_eq!((asked("/0 /Startup"), asked("/performance"), asked("/0"), asked("")), (SHOW_STARTUP, SHOW_PERFORMANCE, 0, 0));
            bring(h as isize, asked("/0 /startup"));
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
            assert_eq!(GOT.load(Relaxed), SHOW_STARTUP, "it was asked to show itself, on the startup page");
            DestroyWindow(h);
            assert_eq!(running(), None, "no window, no Task Manager to hand over to");
            CloseDesktop(desk); // refused while this thread is on it: the handle goes with the test process
        })
        .join()
        .unwrap();
    }
}
