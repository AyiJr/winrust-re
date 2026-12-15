//! Bringing our own popup (Start, the search card) to the front with the keyboard focus. Windows refuses the foreground to a
//! process that did not get the last input: the popup then shows, but typing goes to the old window (#72). Used by topbar
//! and rs-launcher; call it on the thread that owns `h`.
//!
//! It used to tap Alt with `SendInput`, which makes Windows treat us as the last-input process. That keystroke lands in whichever
//! window is in front at that moment, and Chromium-based apps (Edge, Chrome, web apps) switch into their menu / keyboard-capture
//! state on it: one that was just restored by the bar and not yet ready for input hung (#411). Nothing here injects keys any more:
//! when sharing the input queue is not enough, a window of ours asks for the foreground from inside its own message loop
//! (`WM_FORCE`), which Windows grants without any keystroke.
use windows_sys::Win32::{
    Foundation::HWND,
    System::Threading::{AttachThreadInput, GetCurrentThreadId},
    UI::{
        Input::KeyboardAndMouse::SetFocus,
        WindowsAndMessaging::{BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SMTO_ABORTIFHUNG, SendMessageTimeoutW, SetForegroundWindow},
    },
};

/// Sent to a window of ours by `force`: take the foreground from inside your own message loop (`take_foreground`). Only our own windows
/// understand it, and only `force` on the thread that owns the window sends it.
pub const WM_FORCE: u32 = 0x0400 + 0x51; // WM_APP + 0x51

// HWND is an opaque handle passed to Win32, not dereferenced here.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn force(h: HWND) {
    if h.is_null() {
        return;
    }
    unsafe {
        // a click on our own window already gives us the right; attaching while its button is down would hand it back
        if SetForegroundWindow(h) != 0 && GetForegroundWindow() == h {
            SetFocus(h);
            return;
        }
        let me = GetCurrentThreadId();
        // 1) share the input queue of the foreground thread for a moment: while attached we may set the foreground
        let ft = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
        let attach = ft != 0 && ft != me && AttachThreadInput(me, ft, 1) != 0;
        BringWindowToTop(h);
        SetForegroundWindow(h);
        if attach {
            AttachThreadInput(me, ft, 0);
        }
        if GetForegroundWindow() == h {
            SetFocus(h); // detaching drops this thread's keyboard focus; without it the window gets no typing
            return;
        }
        // 2) still not in front (nothing to attach to, an elevated window in front: UIPI refuses the attach): a window of ours asks
        // for it itself
        if GetWindowThreadProcessId(h, std::ptr::null_mut()) == me {
            let mut r: usize = 0;
            SendMessageTimeoutW(h, WM_FORCE, 0, 0, SMTO_ABORTIFHUNG, 60, &mut r);
        }
        SetFocus(h);
    }
}

/// The receiving side of `WM_FORCE`, for a window proc of ours: take the foreground, then let the caller continue.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn take_foreground(h: HWND) {
    unsafe {
        SetForegroundWindow(h);
        BringWindowToTop(h);
        SetFocus(h);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn wm_force_is_a_private_message() {
        assert_eq!(super::WM_FORCE, 0x0451);
    }
}