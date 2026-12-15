//! What the program asks of Windows besides the storage API: its rights and the way to more, Windows' own Disk Management when ours
//! cannot draw, Explorer, the window of a copy already running, where Windows and this program live, which volumes hold the page
//! and hibernation files, the letters in use, and the news that a drive came or went.
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Storage::FileSystem::{FindClose, FindFirstFileW, GetLogicalDrives, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW, WIN32_FIND_DATAW};
use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::{CallWindowProcW, FindWindowW, GWLP_WNDPROC, IsIconic, PostMessageW, SW_RESTORE, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, WM_DEVICECHANGE};
use winrust_common::{from_wide, wide};

/// The class of the window.
pub const CLASS: &str = "WinRustDiskMgmt";
/// `WM_APP + 2`: a drive or device came or went.
pub const DEVICE: u32 = 0x8002;

pub fn is_admin() -> bool {
    // SAFETY: no arguments.
    unsafe { IsUserAnAdmin() != 0 }
}

/// Starts this program again with administrator rights (Windows asks the user). True when it started.
pub fn relaunch_as_admin() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    // SAFETY: NUL-terminated strings that live for the call.
    unsafe { ShellExecuteW(null_mut(), wide("runas").as_ptr(), wide(&exe.to_string_lossy()).as_ptr(), wide(crate::cmdline::RELAUNCHED).as_ptr(), null(), 1) as usize > 32 }
}

/// Windows' own Disk Management, past the redirect that sends it to us: what runs when this PC cannot draw our window.
pub fn start_windows_disk_management() -> bool {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let mmc = format!(r"{root}\System32\mmc.exe");
    let line = format!("\"{mmc}\" \"{root}\\System32\\diskmgmt.msc\"");
    match winrust_common::ifeo::spawn_past(&mmc, &line) {
        Ok(h) => {
            // SAFETY: the process handle `spawn_past` handed us, closed once.
            unsafe { windows_sys::Win32::Foundation::CloseHandle(h) };
            true
        }
        Err(_) => false,
    }
}

/// The volume opened in the user's file manager.
pub fn open_in_explorer(letter: char) {
    let root = format!("{letter}:\\");
    // SAFETY: NUL-terminated strings that live for the call.
    unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&root).as_ptr(), null(), null(), 1) };
}

/// A copy is running: it is brought forward. True when there was one.
pub fn bring_forward() -> bool {
    // SAFETY: a lookup by our own class.
    unsafe {
        let h: HWND = FindWindowW(wide(CLASS).as_ptr(), null());
        if h.is_null() {
            return false;
        }
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        }
        SetForegroundWindow(h);
        true
    }
}

/// `\\?\Volume{..}\` of the volume `path` is on; empty when it cannot be told.
pub fn volume_of(path: &str) -> String {
    let mut mount = [0u16; 512];
    let mut guid = [0u16; 64];
    // SAFETY: the buffers are as long as said; the strings are NUL-terminated.
    unsafe {
        if GetVolumePathNameW(wide(path).as_ptr(), mount.as_mut_ptr(), mount.len() as u32) == 0 {
            return String::new();
        }
        if GetVolumeNameForVolumeMountPointW(mount.as_ptr(), guid.as_mut_ptr(), guid.len() as u32) == 0 {
            return String::new();
        }
    }
    from_wide(&guid)
}

/// The volumes of the Windows folder and of this exe.
pub fn windows_and_here() -> (String, String) {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let exe = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    (volume_of(&root), if exe.is_empty() { String::new() } else { volume_of(&exe) })
}

/// The root of the volume `guid` holds a file `name`: a directory lookup, which a file the system holds open (the page file)
/// does not refuse.
pub fn has_file(guid: &str, name: &str) -> bool {
    if guid.is_empty() {
        return false;
    }
    // SAFETY: the find data is ours; the handle is closed.
    unsafe {
        let mut fd: WIN32_FIND_DATAW = std::mem::zeroed();
        let h = FindFirstFileW(wide(&format!("{guid}{name}")).as_ptr(), &mut fd);
        if h.is_null() || h as isize == -1 {
            return false;
        }
        FindClose(h);
        true
    }
}

/// Letters in use by anything: volumes, DVD drives, network drives, `subst`.
pub fn taken_letters() -> Vec<char> {
    // SAFETY: no arguments.
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8).filter(|i| mask & (1 << i) != 0).map(|i| char::from(b'A' + i)).collect()
}

/// The system's message for a Win32 error, without " (os error N)".
pub fn message(code: u32) -> String {
    let s = std::io::Error::from_raw_os_error(code as i32).to_string();
    s.split(" (os error").next().unwrap_or(&s).trim().to_owned()
}

// the window's own procedure, kept to pass every message on
static OLD_PROC: AtomicIsize = AtomicIsize::new(0);

const DBT_DEVNODES_CHANGED: usize = 0x0007;
const DBT_DEVICEARRIVAL: usize = 0x8000;
const DBT_DEVICEREMOVECOMPLETE: usize = 0x8004;

unsafe extern "system" fn watch(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_DEVICECHANGE && matches!(wp, DBT_DEVNODES_CHANGED | DBT_DEVICEARRIVAL | DBT_DEVICEREMOVECOMPLETE) {
        // SAFETY: a post to our own window.
        unsafe { PostMessageW(h, DEVICE, 0, 0) };
    }
    let old = OLD_PROC.load(Relaxed);
    // SAFETY: `old` is the procedure the window had; it gets every message as before.
    unsafe { CallWindowProcW(std::mem::transmute::<isize, windows_sys::Win32::UI::WindowsAndMessaging::WNDPROC>(old), h, msg, wp, lp) }
}

/// Lets `hwnd` tell the program ([`DEVICE`]) when a drive or a device comes or goes: Windows sends `WM_DEVICECHANGE` to every
/// top-level window, and the toolkit's window passes only its own messages on.
pub fn watch_devices(hwnd: isize) {
    if hwnd == 0 || OLD_PROC.load(Relaxed) != 0 {
        return;
    }
    // SAFETY: the window is ours and lives as long as the program; the old procedure is kept before the new one can run.
    unsafe {
        let old = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd as HWND, GWLP_WNDPROC);
        OLD_PROC.store(old, Relaxed);
        SetWindowLongPtrW(hwnd as HWND, GWLP_WNDPROC, watch as *const () as isize);
    }
}
