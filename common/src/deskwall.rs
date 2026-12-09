//! A picture for each of the bar's own desktops (used while Explorer is not running): what topbar, rust-explorer's desktop window
//! and the photo viewer share.
//!
//! * The bar converts every desktop's picture ahead of time into a BMP of its own (decoding a JPEG takes a second; reading a BMP
//!   a few milliseconds) and, when the user goes to a desktop, writes which BMP to draw into [`file`] (one line; nothing or no
//!   file: the main background, the user's own wallpaper as rs-shell converts it) and posts the registered message [`msg`] to the
//!   desktop window ([`desktop_window`]). No `SPI_SETDESKWALLPAPER` on a switch: that would broadcast to every window and change
//!   the user's wallpaper setting, which stays theirs.
//! * The desktop window reads [`file`] again on that message, at its start and when the main background changes.
//! * The photo viewer's "Set as desktop background" first offers the picture to the bar ([`offer_to_bar`]): with several of the
//!   bar's own desktops it becomes the current desktop's picture; otherwise (a single desktop, Explorer running, no bar) the
//!   viewer sets the user's wallpaper as before.
use std::path::{Path, PathBuf};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{FindWindowExW, FindWindowW, PostMessageW, RegisterWindowMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_COPYDATA},
};

/// The registered message that tells the desktop window to read [`file`] again.
pub const MSG: &str = "WinRustDeskWallpaper";
/// The `dwData` of the photo viewer's WM_COPYDATA to the bar ("WRDW"); the data is the picture's path in UTF-16.
pub const OFFER: usize = 0x5752_4457;
/// The `dwData` of WinRust Settings' WM_COPYDATA to the bar ("WRDM", no data): the user set the main background, so the current
/// desktop shows it (a picture of its own would hide the change).
pub const MAIN: usize = 0x5752_444d;

use crate::wide;

/// The message's number in this session.
#[must_use]
pub fn msg() -> u32 {
    // SAFETY: a NUL-terminated name.
    unsafe { RegisterWindowMessageW(wide(MSG).as_ptr()) }
}

/// `%LOCALAPPDATA%\WinRust\desk-wallpaper.txt`: the BMP the desktop window draws now.
#[must_use]
pub fn file() -> PathBuf {
    crate::local_file("desk-wallpaper.txt")
}

/// The BMP named in a text of [`file`] (its first line), None for the main background.
#[must_use]
pub fn parse(text: &str) -> Option<PathBuf> {
    text.lines().next().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(PathBuf::from)
}

/// The BMP the desktop window is to draw, None for the main background (also when the file names one that is gone).
#[must_use]
pub fn read() -> Option<PathBuf> {
    std::fs::read_to_string(file()).ok().as_deref().and_then(parse).filter(|p| p.is_file())
}

/// Says which BMP to draw (None: the main background). True when it was written.
pub fn write(bmp: Option<&Path>) -> bool {
    let p = file();
    match bmp {
        None => std::fs::remove_file(&p).is_ok() || !p.exists(),
        Some(b) => {
            let _ = std::fs::create_dir_all(p.parent().unwrap_or(&p));
            let tmp = p.with_extension("tmp");
            std::fs::write(&tmp, format!("{}\r\n", b.display())).is_ok() && std::fs::rename(&tmp, &p).is_ok()
        }
    }
}

/// rust-explorer's desktop window ("Progman" titled "rs-desktop"), if it runs on this desktop.
#[must_use]
pub fn desktop_window() -> HWND {
    // SAFETY: plain window lookups with NUL-terminated names.
    unsafe { FindWindowExW(std::ptr::null_mut(), std::ptr::null_mut(), wide("Progman").as_ptr(), wide("rs-desktop").as_ptr()) }
}

/// Tells the desktop window to draw what [`file`] says now.
pub fn notify() {
    let h = desktop_window();
    if !h.is_null() {
        // SAFETY: a posted message without pointers.
        unsafe { PostMessageW(h, msg(), 0, 0) };
    }
}

/// The part of a bw x bh picture that "fill" shows on a cw x ch screen: centred, cropped to the screen's aspect (x, y, w, h).
#[must_use]
pub fn fill_src(bw: i32, bh: i32, cw: i32, ch: i32) -> (i32, i32, i32, i32) {
    let (sw, sh) = if bw as i64 * ch as i64 > bh as i64 * cw as i64 { (bh * cw / ch.max(1), bh) } else { (bw, bw * ch / cw.max(1)) };
    ((bw - sw) / 2, (bh - sh) / 2, sw, sh)
}

/// The path a WM_COPYDATA of the photo viewer carries (UTF-16, a NUL at the end or not).
#[must_use]
pub fn offered_path(data: &[u16]) -> PathBuf {
    let n = data.iter().position(|&c| c == 0).unwrap_or(data.len());
    PathBuf::from(String::from_utf16_lossy(&data[..n]))
}

#[repr(C)]
struct CopyData {
    dw: usize,
    cb: u32,
    p: *const u16,
}

/// Offers `path` to the bar as the current desktop's picture. True when the bar took it (its own desktops are in use, more than
/// one); false when the caller should set the user's wallpaper itself.
#[must_use]
pub fn offer_to_bar(path: &Path) -> bool {
    let data = wide(&path.to_string_lossy());
    // SAFETY: the bar's window is looked up by its class; the data lives for the synchronous call, which gives up on a hung bar.
    unsafe {
        let bar = FindWindowW(wide("topbar").as_ptr(), std::ptr::null());
        if bar.is_null() {
            return false;
        }
        let cds = CopyData { dw: OFFER, cb: (data.len() * 2) as u32, p: data.as_ptr() };
        let mut answer = 0usize;
        let ok = SendMessageTimeoutW(bar, WM_COPYDATA, 0 as WPARAM, &cds as *const _ as LPARAM, SMTO_ABORTIFHUNG, 2000, &mut answer);
        ok != 0 && answer == 1
    }
}

/// Asks the bar to show the main background on the current desktop (WinRust Settings set a new one). True when the bar did.
pub fn main_to_bar() -> bool {
    // SAFETY: as in offer_to_bar; no data travels.
    unsafe {
        let bar = FindWindowW(wide("topbar").as_ptr(), std::ptr::null());
        if bar.is_null() {
            return false;
        }
        let cds = CopyData { dw: MAIN, cb: 0, p: std::ptr::null() };
        let mut answer = 0usize;
        let ok = SendMessageTimeoutW(bar, WM_COPYDATA, 0 as WPARAM, &cds as *const _ as LPARAM, SMTO_ABORTIFHUNG, 2000, &mut answer);
        ok != 0 && answer == 1
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_file_names_one_bmp_or_the_main_background() {
        assert_eq!(super::parse("C:\\w\\a.bmp\r\n"), Some(std::path::PathBuf::from(r"C:\w\a.bmp")));
        assert_eq!(super::parse(""), None);
        assert_eq!(super::parse("\r\n"), None);
        assert_eq!(super::parse("# nothing"), None);
    }

    #[test]
    fn fill_crops_to_the_screen_aspect() {
        assert_eq!(super::fill_src(1920, 1080, 1920, 1080), (0, 0, 1920, 1080));
        assert_eq!(super::fill_src(1920, 1080, 1080, 1080), (420, 0, 1080, 1080)); // square screen: the sides go
        assert_eq!(super::fill_src(1920, 1080, 2560, 1080), (0, 135, 1920, 810)); // ultrawide: top and bottom go
        assert_eq!(super::fill_src(100, 100, 0, 0).2, 100); // no division by zero
    }

    #[test]
    fn the_offered_path_stops_at_its_nul() {
        let w: Vec<u16> = "C:\\p\\x.jpg\0junk".encode_utf16().collect();
        assert_eq!(super::offered_path(&w), std::path::PathBuf::from(r"C:\p\x.jpg"));
        let w: Vec<u16> = "D:\\y.png".encode_utf16().collect();
        assert_eq!(super::offered_path(&w), std::path::PathBuf::from(r"D:\y.png"));
    }
}
