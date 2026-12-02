//! The clipboard's text for the input field: Ctrl+C / Ctrl+X put it there, Ctrl+V reads it (the edits themselves are edit.rs).

use super::*;
use windows_sys::Win32::System::{
    DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData},
    Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
};

const CF_UNICODETEXT: u32 = 13;

/// The clipboard's text, empty when it holds none (or another program has the clipboard open).
pub(crate) unsafe fn get(h: HWND) -> String {
    if OpenClipboard(h) == 0 {
        return String::new();
    }
    let mem = GetClipboardData(CF_UNICODETEXT);
    let mut text = String::new();
    if !mem.is_null() {
        let p = GlobalLock(mem).cast::<u16>();
        if !p.is_null() {
            // not past the block: another program may put text on the clipboard without its final NUL
            let max = GlobalSize(mem) / 2;
            let len = (0..max).take_while(|&i| *p.add(i) != 0).count();
            text = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
            GlobalUnlock(mem);
        }
    }
    CloseClipboard();
    text
}

/// Puts `s` on the clipboard; false when it could not (the old contents are then left as they were where possible: the block is
/// made before the clipboard is opened and emptied, so a failed allocation costs nothing).
pub(crate) unsafe fn set(h: HWND, s: &str) -> bool {
    let w = wide(s);
    let mem = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
    if mem.is_null() {
        return false;
    }
    let p = GlobalLock(mem).cast::<u16>();
    if p.is_null() {
        GlobalFree(mem);
        return false;
    }
    std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
    GlobalUnlock(mem);
    if OpenClipboard(h) == 0 {
        GlobalFree(mem);
        return false;
    }
    EmptyClipboard();
    let ok = !SetClipboardData(CF_UNICODETEXT, mem).is_null();
    if !ok {
        GlobalFree(mem); // the clipboard owns the block only when it took it
    }
    CloseClipboard();
    ok
}
