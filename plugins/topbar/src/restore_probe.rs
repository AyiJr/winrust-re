//! A maximized window that is minimized and brought back by the bar's button, on a window of the probe's OWN (nothing else is
//! enumerated or touched): `cargo test --release --offline -p topbar restore_probe -- --ignored --nocapture --test-threads=1`.
//! The window lives on a thread of its own with a message loop, like another process's window, has a minimum track size (470x310
//! like the Claude app) and, in the slow cases, takes 300 ms over a system command (a busy Electron app). It is maximized on the
//! primary monitor, minimized, left to the bar's stub mover (`refresh::hide_stub`), and restored by `bring`, which the bar's
//! buttons call: it must come back maximized, with the normal rectangle it had.
use super::desks_probe::wide;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static LAG_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_GETMINMAXINFO => {
            (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 470, y: 310 };
            0
        }
        WM_SYSCOMMAND => {
            std::thread::sleep(std::time::Duration::from_millis(LAG_MS.load(std::sync::atomic::Ordering::Relaxed)));
            DefWindowProcW(h, m, w, l)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

fn sleep(ms: u64) {
    std::thread::sleep(std::time::Duration::from_millis(ms));
}

/// The window, on its own thread (WM_CLOSE ends the thread).
unsafe fn make() -> HWND {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let cls = wide("restore_probe");
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(null()), lpszClassName: cls.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&wc);
        let h = CreateWindowExW(0, cls.as_ptr(), wide("restore probe").as_ptr(), WS_OVERLAPPEDWINDOW, 300, 200, 1200, 800, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        tx.send(h as isize).unwrap();
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
    let h = rx.recv().unwrap() as HWND;
    ShowWindow(h, SW_SHOWNORMAL);
    ShowWindow(h, SW_MAXIMIZE);
    sleep(300);
    h
}

type State = (bool, bool, (i32, i32, i32, i32));

unsafe fn state(h: HWND, what: &str) -> State {
    let mut p: WINDOWPLACEMENT = std::mem::zeroed();
    p.length = size_of::<WINDOWPLACEMENT>() as u32;
    GetWindowPlacement(h, &mut p);
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(h, &mut r);
    let n = p.rcNormalPosition;
    println!(
        "  {what}: iconic {} zoomed {} rect ({},{} {}x{}) placement: showCmd {} flags {} normal ({},{} {}x{})",
        IsIconic(h), IsZoomed(h), r.left, r.top, r.right - r.left, r.bottom - r.top, p.showCmd, p.flags, n.left, n.top, n.right - n.left, n.bottom - n.top
    );
    (IsIconic(h) != 0, IsZoomed(h) != 0, (n.left, n.top, n.right, n.bottom))
}

/// `lag`: how long the window takes over a system command (a busy app). The stub mover finds nothing to do here (Windows parks the
/// minimized window at -32000 itself): a stub at the screen's corner cannot be made without changing the session's
/// MINIMIZEDMETRICS, which the probe leaves alone.
unsafe fn case(lag: u64) -> Result<(), String> {
    println!("--- lag {lag} ms");
    LAG_MS.store(0, std::sync::atomic::Ordering::Relaxed);
    let h = make();
    let (_, z0, normal0) = state(h, "maximized");
    assert!(z0);
    ShowWindow(h, SW_MINIMIZE);
    sleep(300);
    state(h, "minimized");
    LAG_MS.store(lag, std::sync::atomic::Ordering::Relaxed);
    crate::refresh::hide_stub(h);
    crate::bring(h);
    sleep(lag * 3 + 500);
    let (iconic, zoomed, normal) = state(h, "restored");
    PostMessageW(h, WM_CLOSE, 0, 0);
    sleep(100);
    if iconic || !zoomed {
        Err(format!("lag {lag}: came back iconic {iconic}, maximized {zoomed}"))
    } else if normal != normal0 {
        Err(format!("lag {lag}: its normal rectangle changed to {normal:?} from {normal0:?}"))
    } else {
        Ok(())
    }
}

#[test]
#[ignore]
fn restore_gives_back_a_maximized_window() {
    unsafe {
        let bad: Vec<String> = [0, 300].into_iter().filter_map(|lag| case(lag).err()).collect();
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
