//! Opens a Settings page (`ms-settings:...`). Settings is a Store app: it opens only while Explorer is the shell (activation
//! fails with 0x80040900 otherwise, also with a shell window of our own registered). So with rust-explorer in place of Explorer:
//! start Explorer for as long as Settings is open, then end it again, which keeps the RAM saving. Done on a background thread:
//! it waits for processes, a hook or UI thread must not. Shared by Win+I (reshell) and the topbar's menus.
use crate::proc;
use std::{os::windows::process::CommandExt, process::{Command, Stdio}, thread::sleep, time::Duration};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM},
    UI::{
        Input::KeyboardAndMouse::keybd_event,
        WindowsAndMessaging::{EnumChildWindows, EnumWindows, FindWindowExW, GA_ROOT, GetAncestor, GetClassNameW, GetDesktopWindow, GetShellWindow, GetWindow, GetWindowThreadProcessId, IsHungAppWindow, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow},
    },
};

const SETTINGS: &str = "SystemSettings.exe";
const ENROLL: &str = "CredentialEnrollmentManager.exe"; // the PIN / Windows Hello setup dialog

use crate::wide as w;

fn pid_of(h: HWND) -> u32 {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(h, &mut p) };
    p
}

fn shell_pid() -> Option<u32> {
    let h = unsafe { GetShellWindow() };
    (!h.is_null()).then(|| pid_of(h))
}

pub fn explorer_shell() -> bool {
    shell_pid().is_some_and(|p| proc::list().iter().any(|(i, n)| *i == p && n.eq_ignore_ascii_case("explorer.exe")))
}

/// The shell's own taskbar comes last (the topbar has a Shell_TrayWnd of its own, so only one that belongs to the shell process counts).
fn explorer_tray() -> bool {
    let Some(sp) = shell_pid() else { return false };
    let cls = w("Shell_TrayWnd");
    let mut t = std::ptr::null_mut();
    loop {
        t = unsafe { FindWindowExW(std::ptr::null_mut(), t, cls.as_ptr(), std::ptr::null()) };
        if t.is_null() {
            return false;
        }
        if pid_of(t) == sp {
            return true;
        }
    }
}

/// A Settings process's CoreWindow and the top-level frame that shows it. Older builds make the CoreWindow a top-level
/// window owned by the ApplicationFrameWindow; newer ones (26300 and up) make it a child of that frame, so a search of the
/// top-level windows finds nothing: Settings opened behind the other windows and the next Win+I ended it as "not showing"
/// (after upstream #387).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Win {
    core: HWND,
    frame: HWND,
    /// The CoreWindow sits inside the frame (the new layout), not beside it.
    child: bool,
}

/// The frame of a CoreWindow: its root when it is a child, else its owner (the old layout), else itself.
fn frame_of(core: HWND, root: HWND, owner: HWND) -> Win {
    if !root.is_null() && root != core {
        Win { core, frame: root, child: true }
    } else {
        Win { core, frame: if owner.is_null() { core } else { owner }, child: false }
    }
}

/// Whether the window is on screen. A child CoreWindow is judged by its frame only: the cloak is on the frame, and asking a
/// child for it fails, which `seen` takes as "not cloaked".
fn shows(w: Win, seen: impl Fn(HWND) -> bool) -> bool {
    if w.frame == w.core {
        seen(w.core)
    } else {
        seen(w.frame) || (!w.child && seen(w.core))
    }
}

/// Every CoreWindow of the process with its frame. A process may hold more than one (a hidden helper beside the page), so
/// none is taken for "the" window by the order of the enumeration: a live page must never be judged by a hidden sibling.
fn settings_windows(pid: u32) -> Vec<Win> {
    unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> i32 {
        let d = unsafe { &mut *(l as *mut (u32, Vec<HWND>)) };
        if pid_of(h) != d.0 {
            return 1;
        }
        let mut buf = [0u16; 64];
        let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) } as usize;
        if String::from_utf16_lossy(&buf[..n]) == "Windows.UI.Core.CoreWindow" {
            d.1.push(h);
        }
        1
    }
    let mut d: (u32, Vec<HWND>) = (pid, Vec::new());
    // from the desktop window down: every top-level window and, recursively, their children
    unsafe { EnumChildWindows(GetDesktopWindow(), Some(cb), &mut d as *mut _ as LPARAM) };
    d.1.into_iter().map(|core| frame_of(core, unsafe { GetAncestor(core, GA_ROOT) }, unsafe { GetWindow(core, 4) /* GW_OWNER */ })).collect()
}

/// The window of the process to bring forward: the one on screen, else the first there is.
fn settings_window(pid: u32) -> Option<Win> {
    let all = settings_windows(pid);
    all.iter().copied().find(|&w| shows(w, seen)).or(all.first().copied())
}

/// A fullscreen game keeps the screen: Settings opens behind it unless it is brought to the front.
fn raise() {
    let Some(Win { frame, .. }) = proc::pids(SETTINGS).into_iter().find_map(settings_window) else { return };
    unsafe {
        keybd_event(0x12, 0, 0, 0); // an Alt tap lets SetForegroundWindow through
        keybd_event(0x12, 0, 2, 0);
        if IsIconic(frame) != 0 {
            ShowWindow(frame, 9); // SW_RESTORE, only when minimized: a maximized window stays maximized
        }
        SetForegroundWindow(frame);
    }
}

unsafe extern "system" fn hung_cb(h: HWND, l: LPARAM) -> i32 {
    let d = unsafe { &mut *(l as *mut (u32, bool)) };
    if pid_of(h) == d.0 && unsafe { IsWindowVisible(h) != 0 && IsHungAppWindow(h) != 0 } {
        d.1 = true;
    }
    1
}

fn hung(pid: u32) -> bool {
    let mut d = (pid, false);
    unsafe { EnumWindows(Some(hung_cb), &mut d as *mut _ as LPARAM) };
    d.1
}

/// A window the user can see: visible and not cloaked by the shell (a minimized frame counts too).
fn seen(h: HWND) -> bool {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    let mut cloaked = 0u32;
    unsafe { IsWindowVisible(h) != 0 && (IsIconic(h) != 0 || DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as _, 4) != 0 || cloaked == 0) }
}

/// Whether a Settings process shows a window: its CoreWindow, or the frame that holds or owns it.
fn showing(pid: u32) -> bool {
    settings_windows(pid).into_iter().any(|w| shows(w, seen))
}

/// A Settings process that is no use: hung (opened before the shell was ready), or closed but kept alive suspended with
/// its window cloaked. Either swallows every later launch, so the page never shows, and a closed one never exits, so the
/// Explorer started for it was never ended.
fn stale(pid: u32) -> bool {
    hung(pid) || !showing(pid)
}

fn any_hung() -> bool {
    proc::pids(SETTINGS).into_iter().any(hung)
}

/// Before a launch: every Settings process that does not show a window. After it: only hung ones (a fresh one has no window yet).
fn kill_stale() {
    proc::pids(SETTINGS).into_iter().filter(|&p| stale(p)).for_each(proc::kill);
}

fn kill_hung() {
    proc::pids(SETTINGS).into_iter().filter(|&p| hung(p)).for_each(proc::kill);
}

fn wait(n: u32, mut done: impl FnMut() -> bool) {
    for _ in 0..n {
        if done() {
            return;
        }
        sleep(Duration::from_millis(100));
    }
}

/// Marks this session's autostart as done, the way Explorer did itself on older builds: an Explorer started as the shell
/// runs the Run keys and the Startup folder again otherwise (a second Chrome window each time Settings opened). The keys
/// are volatile: they go with the session. Also used by the bar's "Close the bar", which starts Explorer as the shell.
pub fn mark_autostart_done() {
    use windows_sys::Win32::System::{Registry::*, RemoteDesktop::ProcessIdToSessionId};
    let mut sid = 0u32;
    unsafe { ProcessIdToSessionId(std::process::id(), &mut sid) };
    for name in ["RunStuffHasBeenRun", "StartupHasBeenRun"] {
        let key = w(&format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\SessionInfo\{sid}\{name}"));
        let mut h: HKEY = std::ptr::null_mut();
        if unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, key.as_ptr(), 0, std::ptr::null(), REG_OPTION_VOLATILE, KEY_WRITE, std::ptr::null(), &mut h, std::ptr::null_mut()) } == 0 {
            unsafe { RegCloseKey(h) };
        }
    }
}

/// After WinRust's shell parts are gone: makes sure Explorer is the shell with its taskbar. An explorer.exe started while
/// our desktop (a Progman window) was up stays a plain folder host, and the user was left with no taskbar (after upstream #324).
/// True when it is up.
pub fn ensure_explorer_shell() -> bool {
    let up = || explorer_shell() && explorer_tray();
    wait(30, up);
    if up() {
        return true;
    }
    proc::kill_shell_explorers();
    mark_autostart_done();
    let _ = proc::start_shell_explorer();
    wait(200, up);
    up()
}

/// Whether a Winlogon `Shell` value starts Explorer (unset or empty means Explorer too).
fn is_explorer_shell_value(shell: Option<&str>) -> bool {
    shell.is_none_or(|s| s.trim().is_empty() || s.to_ascii_lowercase().trim_matches('"').ends_with("explorer.exe"))
}

/// Whether Windows starts Explorer as this user's shell (HKCU Winlogon\Shell overrides HKLM; rs-shell's user mode sets it).
fn explorer_is_configured_shell() -> bool {
    const WL: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon";
    let shell = crate::reg::get_text(&format!(r"HKCU\{WL}"), "Shell").or_else(|| crate::reg::get_text(&format!(r"HKLM\{WL}"), "Shell"));
    is_explorer_shell_value(shell.as_deref())
}

/// At sign-in Explorer and WinRust start together, and Explorer becomes the shell only if no other desktop (Progman) or
/// taskbar (Shell_TrayWnd) is there yet: with the bar or the rust-explorer desktop up first, the session had no shell
/// Explorer at all, and so no Settings (Win+I did nothing or left the desktop black). While Explorer is meant to stay the
/// shell (ReplaceExplorer off), our windows wait for it. Returns at once in every other case, gives up when no explorer.exe
/// has appeared within 10 s (it is not coming) and after `max` in any case. True when Explorer is the shell (after upstream #467).
pub fn wait_for_explorer(max: Duration) -> bool {
    let up = || explorer_shell() && explorer_tray();
    if up() || crate::reg::get_dword(r"HKCU\Software\rs-shell", "ReplaceExplorer") == Some(1) || !explorer_is_configured_shell() {
        return up();
    }
    let t = std::time::Instant::now();
    while !up() {
        let e = t.elapsed();
        if e >= max || (e >= Duration::from_secs(10) && proc::pids("explorer.exe").is_empty()) {
            return false;
        }
        sleep(Duration::from_millis(250));
    }
    true
}

fn has_desktop(p: u32) -> bool {
    proc::cmdline(p).is_some_and(|c| c.contains("--desktop"))
}

const LENT: &str = "Local\\WinRust-ExplorerLent";

/// True while a Settings page holds Explorer as the shell (rs-shell must not raise our desktop then: a desktop raised under it
/// leaves Settings cloaked, and Explorer stays forever waiting for a window that never shows). A named object, set before our
/// desktop is ended, so there is no moment where the desktop is gone and Explorer not yet visible as the shell.
pub fn explorer_lent() -> bool {
    use windows_sys::Win32::{Foundation::{CloseHandle, ERROR_ACCESS_DENIED, GetLastError}, System::Threading::OpenMutexW};
    let h = unsafe { OpenMutexW(0x0010_0000 /* SYNCHRONIZE */, 0, w(LENT).as_ptr()) };
    if h.is_null() {
        return unsafe { GetLastError() } == ERROR_ACCESS_DENIED; // made by the elevated bar: exists, just not ours to open
    }
    unsafe { CloseHandle(h) };
    true
}

/// The registered message the bar gets when Explorer is lent (it gives up the taskman role at once, see `tell_bar`).
pub const LEND_MSG: &str = "WinRust-ExplorerLend";

/// wParam announcing that shell Explorer is about to start.
pub const EXPLORER_STARTING: usize = 1;

/// (runs in progress in this process, the marker handle of the Explorer that was started for them, 0: none). Launches that
/// overlap share the one Explorer, and the last one to finish ends it: one that ended it under another's open page would kill
/// that page. (Another process's launches are not counted: the named marker only tells them Explorer is lent.)
static STATE: std::sync::Mutex<(u32, usize)> = std::sync::Mutex::new((0, 0));

fn run(uri: &str) {
    let started = {
        // under the lock, so a launch that comes while another one is starting Explorer waits for it, and sees it
        let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
        // another process (the bar, reshell) already lends Explorer: its marker exists and is not ours. Not ours to kill or
        // start anything for: only wait for its Explorer and open the page through it
        let other = st.1 == 0 && explorer_lent();
        if st.0 == 0 && !other {
            kill_stale(); // not while another launch's page may still be on its splash
        }
        st.0 += 1;
        if other {
            wait(200, explorer_shell);
        } else if st.1 == 0 && !explorer_shell() {
            // the marker is also the lock of the whole lend, across processes: whoever creates it does the work. One that finds it
            // there (a race between two processes, ERROR_ALREADY_EXISTS) or cannot open it (an elevated owner's, access denied)
            // did not win it
            let (h, err) = unsafe {
                let h = windows_sys::Win32::System::Threading::CreateMutexW(std::ptr::null(), 0, w(LENT).as_ptr());
                (h, windows_sys::Win32::Foundation::GetLastError())
            };
            if h.is_null() || err == windows_sys::Win32::Foundation::ERROR_ALREADY_EXISTS {
                if !h.is_null() {
                    unsafe { windows_sys::Win32::Foundation::CloseHandle(h) };
                }
                wait(200, explorer_shell);
            } else {
                st.1 = h as usize;
                // our desktop is a window of class Progman too: with it up Explorer thinks a shell exists and starts as a plain folder host
                proc::pids("rust-explorer.exe").into_iter().filter(|&p| has_desktop(p)).for_each(proc::kill);
                // a frame host left from an earlier Explorer stays tied to that dead shell: the Settings frame it hosts is cloaked for
                // good. Without a shell its windows are not on screen anyway; COM starts a fresh one for the new Explorer.
                proc::pids("ApplicationFrameHost.exe").into_iter().for_each(proc::kill);
                mark_autostart_done();
                let _ = proc::start_shell_explorer();
                wait(200, explorer_shell);
                // the shell window appears before the immersive shell services behind it are up
                wait(150, explorer_tray);
                sleep(Duration::from_secs(1));
            }
        }
        st.1 != 0 // the Explorer of this process's launches (this one's or an earlier one's): it ends with the last
    };
    // through explorer.exe: the page opens with the user's normal token even when this process is elevated. An Explorer that never
    // became the shell takes the address for a folder and shows a stray file window (#328): then nothing is run, and the log says why
    let shell = explorer_shell();
    if !shell {
        note(&format!("{uri}: Explorer did not become the shell, Windows Settings cannot open this page now"));
    }
    for _ in 0..if shell { 2 } else { 0 } {
        let _ = Command::new(proc::system_explorer()).arg(uri).status();
        wait(80, || !proc::pids(SETTINGS).is_empty());
        // a cold start takes several seconds to make its window: raise it once it is there, not at a fixed moment
        wait(100, || proc::pids(SETTINGS).into_iter().any(showing));
        sleep(Duration::from_millis(300));
        raise();
        sleep(Duration::from_secs(3));
        raise();
        if !any_hung() {
            break;
        }
        kill_hung();
    }
    if started {
        // ends when Settings is closed, or when it hangs for good
        // the PIN / Windows Hello dialog is a process of its own hosted by Explorer's immersive shell, and Settings looks hung
        // while it waits on it: Explorer stays until both are gone (ending it under the dialog left it blank, #110)
        let (mut bad, mut shown, mut waited) = (0, false, 0);
        loop {
            let enrolling = !proc::pids(ENROLL).is_empty();
            // never on screen within a minute: it will not show any more (Explorer must not stay as the shell for good)
            if !enrolling && (bad >= 5 || proc::pids(SETTINGS).is_empty() || (!shown && waited >= 30)) {
                break;
            }
            sleep(Duration::from_secs(2));
            waited += 1;
            // closing Settings leaves its process suspended with the window cloaked: that counts as closed, but only once it
            // was on screen (while the blue splash shows, its window is still cloaked)
            let on_screen = proc::pids(SETTINGS).into_iter().any(showing);
            shown |= on_screen;
            bad = if !enrolling && (any_hung() || (shown && !on_screen)) { bad + 1 } else { 0 };
        }
    }
    let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
    st.0 -= 1;
    if st.0 == 0 && st.1 != 0 {
        kill_stale();
        proc::kill_shell_explorers();
        let rx = std::path::PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_default()).join(r"rust-explorer\rust-explorer.exe");
        // an elevated host (the bar runs elevated) would give the desktop its admin rights, and every app opened from it, and
        // Windows blocks drag and drop between those and normal windows: rs-shell brings it back with normal rights within
        // seconds once the lend is over (overlay_watch). With no rs-shell to do that, it is started here with the user's own
        // token (spawn_as_user); if that cannot be had nothing is started rather than an elevated desktop.
        let rs_shell = !proc::pids("rs-shell.exe").is_empty();
        if rx.is_file() && !(proc::elevated() && rs_shell) && !proc::pids("rust-explorer.exe").into_iter().any(has_desktop) {
            if proc::elevated() {
                let _ = proc::spawn_as_user(&rx, &["--desktop".to_string()]);
            } else {
                let _ = Command::new(rx).arg("--desktop").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
            }
        }
        unsafe { windows_sys::Win32::Foundation::CloseHandle(st.1 as _) };
        st.1 = 0;
    }
}

/// A line in `%LOCALAPPDATA%\WinRust\settings.log`: why a Windows Settings page did not open.
fn note(text: &str) {
    crate::crash::append(&crate::local_file("settings.log"), &format!("[{}] {text}\r\n", crate::crash::local_stamp()), crate::crash::MAX_BYTES);
}

/// The rust-settings page that stands for an exact `ms-settings:` address (a bare `ms-settings:` is Win+I: the first page).
/// Only these: any other address keeps going to Windows' own Settings.
fn own_page(uri: &str) -> Option<&'static str> {
    match uri.trim().to_ascii_lowercase().as_str() {
        "ms-settings:" | "ms-settings:display" | "ms-settings:nightlight" => Some("display"),
        "ms-settings:sound" => Some("sound"),
        "ms-settings:personalization" | "ms-settings:colors" | "ms-settings:personalization-colors" | "ms-settings:themes" | "ms-settings:personalization-background" => Some("personalization"),
        "ms-settings:powersleep" | "ms-settings:storagesense" | "ms-settings:batterysaver" => Some("power"),
        "ms-settings:network-status" | "ms-settings:network-wifi" | "ms-settings:network-wifisettings" | "ms-settings:network-vpn" | "ms-settings:network-proxy" => Some("network"),
        "ms-settings:bluetooth" | "ms-settings:network-airplanemode" => Some("bluetooth"),
        "ms-settings:appsfeatures" => Some("apps"),
        "ms-settings:defaultapps" => Some("defaultapps"),
        "ms-settings:notifications" => Some("notification"),
        "ms-settings:privacy" | "ms-settings:privacy-webcam" | "ms-settings:privacy-microphone" | "ms-settings:privacy-location" => Some("privacy"),
        "ms-settings:keyboard" | "ms-settings:mousetouchpad" | "ms-settings:typing" => Some("keyboard"),
        "ms-settings:dateandtime" | "ms-settings:regionformatting" => Some("dateandtime"),
        "ms-settings:windowsupdate" => Some("update"),
        // the account page: WinRust Settings has none, About shows this PC and its name (Windows' own page needs Explorer lent)
        "ms-settings:about" | "ms-settings:yourinfo" => Some("about"),
        _ => None,
    }
}

/// rust-settings.exe where the installer puts it: Program Files is writable by administrators only (a user-writable
/// folder would let any program swap the exe that Win+I starts).
fn own_exe() -> Option<std::path::PathBuf> {
    crate::installed(r"rust-settings\rust-settings.exe")
}

/// The page of WinRust Settings that `uri` is, opened; false when it has none or is not installed.
pub fn open_own(uri: &str) -> bool {
    matches!((own_page(uri), own_exe()), (Some(page), Some(exe)) if Command::new(&exe).arg(page).stdin(Stdio::null()).creation_flags(0x0800_0000).spawn().is_ok())
}

/// A second call while the first still waits is harmless.
pub fn open(uri: &str) {
    if !open_own(uri) {
        open_windows(uri);
    }
}

/// WinRust Settings on its Apps page with `query` in the page's search box (an app's name: its row is the one left). Windows' own
/// Apps page when WinRust Settings is not installed: that one has no way to be given a query.
pub fn open_apps(query: &str) {
    if let Some(exe) = own_exe()
        && Command::new(exe).args(["apps", query]).stdin(Stdio::null()).creation_flags(0x0800_0000).spawn().is_ok() {
        return;
    }
    open_windows("ms-settings:appsfeatures");
}

/// Windows' own Settings page, never WinRust Settings: for a WinRust Settings page that sends the user on to Windows (Default
/// apps for links and email, Windows Update's advanced options). Explorer is lent for as long as that page is open.
pub fn open_windows(uri: &str) {
    // run() ends the desktop, so the desktop cannot run it itself: it died half way, with a black screen left (after upstream #412)
    if has_desktop(std::process::id())
        && let Ok(me) = std::env::current_exe()
        && Command::new(me).args(["--settings", uri]).stdin(Stdio::null()).creation_flags(0x0800_0000).spawn().is_ok() {
        return;
    }
    let uri = uri.to_string();
    std::thread::spawn(move || run(&uri)); // shortcut: dies with the host process, which is long-lived (reshell, topbar)
}

/// `rust-explorer --settings <address>`: the desktop's helper, lives until Settings is closed.
pub fn open_and_wait(uri: &str) {
    run(uri);
}

#[cfg(test)]
mod tests {
    use super::{Win, frame_of, is_explorer_shell_value, own_page, settings_window, shows, w};
    use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

    fn h(n: usize) -> HWND {
        n as HWND
    }

    #[test]
    fn the_frame_is_the_root_on_new_builds_and_the_owner_on_old_ones() {
        let nul = std::ptr::null_mut();
        // new layout (26300+): the CoreWindow is a child, its root is the frame
        assert_eq!(frame_of(h(1), h(2), nul), Win { core: h(1), frame: h(2), child: true });
        // old layout: top-level CoreWindow (root is itself), owned by the frame
        assert_eq!(frame_of(h(1), h(1), h(3)), Win { core: h(1), frame: h(3), child: false });
        // neither: the CoreWindow stands for itself
        assert_eq!(frame_of(h(1), h(1), nul), Win { core: h(1), frame: h(1), child: false });
    }

    #[test]
    fn a_child_core_window_is_judged_by_its_frame_alone() {
        let new = Win { core: h(1), frame: h(2), child: true };
        assert!(shows(new, |x| x == h(2)));
        assert!(!shows(new, |x| x == h(1)), "the cloak is on the frame: a child that looks fine does not count");
        let old = Win { core: h(1), frame: h(3), child: false };
        assert!(shows(old, |x| x == h(1)) && shows(old, |x| x == h(3)));
        assert!(!shows(old, |_| false));
        assert!(shows(Win { core: h(1), frame: h(1), child: false }, |x| x == h(1)));
    }

    #[test]
    fn explorer_as_the_configured_shell() {
        assert!(is_explorer_shell_value(None));
        assert!(is_explorer_shell_value(Some("  ")));
        assert!(is_explorer_shell_value(Some("explorer.exe")));
        assert!(is_explorer_shell_value(Some("\"C:\\Windows\\Explorer.exe\"")));
        assert!(!is_explorer_shell_value(Some("C:\\Program Files\\rs-shell\\rs-shell.exe")));
    }

    /// The real layouts, made from windows of this process that carry the CoreWindow class (hidden, nothing on screen).
    #[test]
    fn settings_window_finds_a_child_and_a_top_level_core_window() {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        unsafe {
            let inst = GetModuleHandleW(std::ptr::null());
            let cls = w("Windows.UI.Core.CoreWindow");
            let frame_cls = w("WinRustTestFrame");
            for name in [&cls, &frame_cls] {
                RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: inst, lpszClassName: name.as_ptr(), ..std::mem::zeroed() });
            }
            let pid = std::process::id();
            // new layout: frame (top level) with the CoreWindow inside
            let frame = CreateWindowExW(0, frame_cls.as_ptr(), std::ptr::null(), WS_OVERLAPPED, 0, 0, 10, 10, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
            let core = CreateWindowExW(0, cls.as_ptr(), std::ptr::null(), WS_CHILD, 0, 0, 5, 5, frame, std::ptr::null_mut(), inst, std::ptr::null());
            assert!(!frame.is_null() && !core.is_null());
            assert_eq!(settings_window(pid), Some(Win { core, frame, child: true }));
            DestroyWindow(frame);
            assert_eq!(settings_window(pid), None);
            // old layout: top-level CoreWindow owned by the frame
            let frame = CreateWindowExW(0, frame_cls.as_ptr(), std::ptr::null(), WS_OVERLAPPED, 0, 0, 10, 10, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
            let core = CreateWindowExW(0, cls.as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, 5, 5, frame, std::ptr::null_mut(), inst, std::ptr::null());
            assert!(!frame.is_null() && !core.is_null());
            assert_eq!(settings_window(pid), Some(Win { core, frame, child: false }));
            DestroyWindow(core);
            DestroyWindow(frame);
        }
    }

    #[test]
    fn lent_marker_lives_as_long_as_its_handle() {
        use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::CreateMutexW};
        let h = unsafe { CreateMutexW(std::ptr::null(), 0, super::w(super::LENT).as_ptr()) };
        assert!(!h.is_null());
        assert!(super::explorer_lent());
        unsafe { CloseHandle(h) };
        assert!(!super::explorer_lent(), "gone with the last handle (no Settings page is open during the test)");
    }

    #[test]
    fn only_exact_addresses_go_to_rust_settings() {
        assert_eq!(own_page("ms-settings:"), Some("display"));
        assert_eq!(own_page("MS-Settings:Sound"), Some("sound"));
        assert_eq!(own_page("ms-settings:themes"), Some("personalization"));
        assert_eq!(own_page("ms-settings:powersleep"), Some("power"));
        assert_eq!(own_page("ms-settings:network-status"), Some("network"));
        assert_eq!(own_page("ms-settings:personalization-background"), Some("personalization"), "the wallpaper grid is ours now");
        assert_eq!(own_page("ms-settings:network-wifi"), Some("network"));
        assert_eq!(own_page("ms-settings:bluetooth"), Some("bluetooth"));
        assert_eq!(own_page("ms-settings:windowsupdate"), Some("update"));
        assert_eq!(own_page("ms-settings:easeofaccess"), None);
        assert_eq!(own_page("ms-settings:sound; calc"), None);
        // the pages Settings gained, and the account page Start's name button opens
        assert_eq!(own_page("ms-settings:privacy-microphone"), Some("privacy"));
        assert_eq!(own_page("ms-settings:defaultapps"), Some("defaultapps"));
        assert_eq!(own_page("ms-settings:dateandtime"), Some("dateandtime"));
        assert_eq!(own_page("ms-settings:yourinfo"), Some("about"));
        assert_eq!(own_page("ms-settings:defaultapps-browser"), None);
    }
}
