//! Measurements behind the way the bar hides the windows of a desktop it leaves (`desks_win`). Run by hand, never against the
//! user's own windows: `cargo test --release --offline -p topbar desks_probe::measure -- --ignored --nocapture`.
//!
//! It makes a desktop of its own that is never switched to (CreateDesktop), starts this test binary on it as the host of a
//! window of every kind the bar meets (plain, maximized, minimized, topmost, tool, owned, and one whose thread hangs), and
//! measures from a thread attached to that desktop: hiding and showing with ShowWindow and ShowWindowAsync, DWM's cloak,
//! moving off screen, the hung window, and a process of low integrity trying the same (UIPI: what a bar without its elevated
//! task meets with an elevated window). The windows and the desktop are gone when it ends.
//!
//! `desks_probe::switch_live` runs the bar's own switching (`desks_win`) against the same windows: switch away and back, a window
//! moved to another desktop, a desktop deleted, the bar restarting (its windows stay hidden on their desktops), a record that does
//! not fit the desktops (shown), and everything shown as `--restore --show-hidden` and Explorer's return do. It works on
//! a scratch `%APPDATA%` and `%LOCALAPPDATA%`, so the user's desktops file and record are never read or written, and it never
//! gives the focus (that path may press Alt, which would reach the user's own desktop).
use std::time::{Duration, Instant};
use std::{path::PathBuf, ptr::{null, null_mut}};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DwmSetWindowAttribute};
use windows_sys::Win32::Security::{
    ACL, AddMandatoryAce, CreateWellKnownSid, DuplicateTokenEx, InitializeAcl, InitializeSecurityDescriptor, SECURITY_DESCRIPTOR, SID_AND_ATTRIBUTES,
    SetKernelObjectSecurity, SetSecurityDescriptorSacl, SetTokenInformation, TOKEN_MANDATORY_LABEL, SecurityImpersonation, TokenIntegrityLevel, TokenPrimary, WinLowLabelSid,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateProcessAsUserW, CreateProcessW, GetCurrentProcess, GetExitCodeProcess, OpenProcessToken, PROCESS_INFORMATION, STARTUPINFOW, Sleep, WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[link(name = "user32")]
unsafe extern "system" {
    fn CreateDesktopW(name: *const u16, device: *const u16, mode: *const core::ffi::c_void, flags: u32, access: u32, sa: *const core::ffi::c_void) -> HANDLE;
    fn SetThreadDesktop(desk: HANDLE) -> i32;
    fn CloseDesktop(desk: HANDLE) -> i32;
}

const DESK: &str = "winrust-desks-probe";
const HANG: u32 = WM_APP + 1;

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub(crate) fn dir() -> PathBuf {
    std::env::temp_dir().join("winrust-desks-probe")
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == winrust_common::deskwall::msg() {
        // the stand-in for rust-explorer's desktop window: what the bar told it to draw, one line per message
        use std::io::Write;
        let shown = winrust_common::deskwall::read().map_or_else(|| "main".to_string(), |p| p.display().to_string());
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir().join("wall-msgs.txt")) {
            let _ = writeln!(f, "{shown}");
        }
        return 0;
    }
    if m == HANG {
        Sleep(4000); // the thread stops answering, as a hung app does
        return 0;
    }
    DefWindowProcW(h, m, w, l)
}

unsafe fn class() -> Vec<u16> {
    let c = wide("winrust-desks-probe");
    let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(null()), lpszClassName: c.as_ptr(), ..std::mem::zeroed() };
    RegisterClassW(&wc);
    c
}

unsafe fn window(c: &[u16], title: &str, ex: u32, style: u32, owner: HWND, at: i32) -> HWND {
    CreateWindowExW(ex, c.as_ptr(), wide(title).as_ptr(), style, 60 + at * 30, 60 + at * 20, 420, 300, owner, null_mut(), GetModuleHandleW(null()), null())
}

unsafe fn pump_until_gone(marker: &std::path::Path, limit: Duration) {
    let start = Instant::now();
    SetTimer(null_mut(), 0, 100, None);
    let mut m: MSG = std::mem::zeroed();
    while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
        if m.message == WM_TIMER && (!marker.exists() || start.elapsed() > limit) {
            break;
        }
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }
}

/// The host: started by `measure` on the probe desktop. Does nothing unless a measurement is running.
#[test]
#[ignore]
fn host() {
    let d = dir();
    if !d.join("run").exists() {
        return;
    }
    unsafe {
        let c = class();
        let plain = WS_OVERLAPPEDWINDOW | WS_VISIBLE;
        let mut out = Vec::new();
        let normal = window(&c, "probe normal", 0, plain, null_mut(), 0);
        out.push(("normal", normal));
        let max = window(&c, "probe maximized", 0, plain, null_mut(), 1);
        ShowWindow(max, SW_MAXIMIZE);
        out.push(("maximized", max));
        let min = window(&c, "probe minimized", 0, plain, null_mut(), 2);
        ShowWindow(min, SW_MINIMIZE);
        out.push(("minimized", min));
        out.push(("topmost", window(&c, "probe topmost", WS_EX_TOPMOST, plain, null_mut(), 3)));
        out.push(("tool", window(&c, "probe tool", WS_EX_TOOLWINDOW, plain, null_mut(), 4)));
        out.push(("owned", window(&c, "probe owned", 0, WS_POPUP | WS_CAPTION | WS_VISIBLE, normal, 5)));
        for i in 0..10 {
            out.push(("more", window(&c, &format!("probe {i}"), 0, plain, null_mut(), 6 + i)));
        }
        // a window on a thread of its own that stops answering when asked to
        let (tx, rx) = std::sync::mpsc::channel::<isize>();
        let marker = d.join("run");
        let m2 = marker.clone();
        std::thread::spawn(move || {
            let c = class();
            let h = window(&c, "probe hung", 0, WS_OVERLAPPEDWINDOW | WS_VISIBLE, null_mut(), 17);
            let _ = tx.send(h as isize);
            pump_until_gone(&m2, Duration::from_secs(90));
        });
        out.push(("hung", rx.recv().unwrap_or(0) as HWND));
        // a stand-in for rust-explorer's desktop window ("Progman" titled "rs-desktop"), on this desktop only
        let pm = wide("Progman");
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(null()), lpszClassName: pm.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&wc);
        CreateWindowExW(WS_EX_TOOLWINDOW, pm.as_ptr(), wide("rs-desktop").as_ptr(), WS_POPUP, 0, 0, 10, 10, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        // a stand-in for a Store app's frame (the class ApplicationFrameHost gives its windows), maximized: the bar parks it
        let af = wide("ApplicationFrameWindow");
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(null()), lpszClassName: af.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&wc);
        let store = CreateWindowExW(0, af.as_ptr(), wide("probe store").as_ptr(), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 200, 150, 500, 400, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        ShowWindow(store, SW_MAXIMIZE);
        out.push(("store", store));
        let text: String = out.iter().map(|(n, h)| format!("{n} {}\n", *h as isize)).collect();
        let _ = std::fs::write(d.join("host.tmp"), text);
        let _ = std::fs::rename(d.join("host.tmp"), d.join("host.txt"));
        pump_until_gone(&marker, Duration::from_secs(90));
    }
}

/// The low-integrity try: hide, show and move the window named on the command line; the answers come back in the exit code.
#[test]
#[ignore]
fn low() {
    if !dir().join("run").exists() {
        return;
    }
    let Some(h) = std::env::args().find_map(|a| a.strip_prefix("hwnd").and_then(|v| v.parse::<isize>().ok())) else { return };
    unsafe {
        let h = h as HWND;
        let r1 = ShowWindowAsync(h, SW_HIDE);
        let e1 = GetLastError();
        Sleep(300);
        let v1 = IsWindowVisible(h);
        let r2 = ShowWindow(h, SW_HIDE);
        let e2 = GetLastError();
        let r3 = SetWindowPos(h, null_mut(), -32000, -32000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        let e3 = GetLastError();
        let code = 0x1 | u32::from(r1 != 0) << 1 | u32::from(v1 != 0) << 2 | u32::from(r2 != 0) << 3 | u32::from(r3 != 0) << 4 | (e1 & 0xff) << 8 | (e2 & 0xff) << 16 | (e3 & 0x7f) << 24;
        std::process::exit(code as i32);
    }
}

unsafe fn spawn(token: HANDLE, args: &str) -> Option<HANDLE> {
    let exe = std::env::current_exe().ok()?;
    let exe_w = wide(&exe.to_string_lossy());
    let mut cmd = wide(&format!("\"{}\" {args}", exe.display()));
    let mut desk = wide(&format!("WinSta0\\{DESK}"));
    let mut si: STARTUPINFOW = std::mem::zeroed();
    si.cb = size_of::<STARTUPINFOW>() as u32;
    si.lpDesktop = desk.as_mut_ptr();
    let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
    let ok = if token.is_null() {
        CreateProcessW(exe_w.as_ptr(), cmd.as_mut_ptr(), null(), null(), 0, CREATE_NO_WINDOW, null(), null(), &si, &mut pi)
    } else {
        CreateProcessAsUserW(token, exe_w.as_ptr(), cmd.as_mut_ptr(), null(), null(), 0, CREATE_NO_WINDOW, null(), null(), &si, &mut pi)
    };
    if ok == 0 {
        println!("  (could not start {args}: error {})", GetLastError());
        return None;
    }
    CloseHandle(pi.hThread);
    Some(pi.hProcess)
}

/// The SID of the low integrity level.
unsafe fn low_sid() -> Vec<u8> {
    let mut sid = vec![0u8; 68];
    let mut n = sid.len() as u32;
    CreateWellKnownSid(WinLowLabelSid, null_mut(), sid.as_mut_ptr().cast(), &mut n);
    sid.truncate(n as usize);
    sid
}

/// Lets a low-integrity process onto the probe desktop (an unlabelled object counts as medium, and no-write-up keeps it out).
unsafe fn label_low(desk: HANDLE) {
    let mut sid = low_sid();
    let mut acl = [0u64; 32];
    let a = acl.as_mut_ptr().cast::<ACL>();
    InitializeAcl(a, 256, 2);
    AddMandatoryAce(a, 2, 0, 1, sid.as_mut_ptr().cast()); // SYSTEM_MANDATORY_LABEL_NO_WRITE_UP
    let mut sd: SECURITY_DESCRIPTOR = std::mem::zeroed();
    InitializeSecurityDescriptor((&raw mut sd).cast(), 1);
    SetSecurityDescriptorSacl((&raw mut sd).cast(), 1, a, 0);
    if SetKernelObjectSecurity(desk, 0x10, (&raw mut sd).cast()) == 0 {
        println!("  (the desktop kept its label: error {})", GetLastError());
    }
}

/// A copy of this process's token at low integrity.
unsafe fn low_token() -> HANDLE {
    let (mut tok, mut low) = (null_mut(), null_mut());
    OpenProcessToken(GetCurrentProcess(), 0x0001 | 0x0002 | 0x0008 | 0x0080, &mut tok); // ASSIGN_PRIMARY | DUPLICATE | QUERY | ADJUST_DEFAULT
    DuplicateTokenEx(tok, 0x0200_0000, null(), SecurityImpersonation, TokenPrimary, &mut low);
    CloseHandle(tok);
    let mut sid = low_sid();
    let tml = TOKEN_MANDATORY_LABEL { Label: SID_AND_ATTRIBUTES { Sid: sid.as_mut_ptr().cast(), Attributes: 0x20 } }; // SE_GROUP_INTEGRITY
    if SetTokenInformation(low, TokenIntegrityLevel, (&raw const tml).cast(), (size_of::<TOKEN_MANDATORY_LABEL>() + sid.len()) as u32) == 0 {
        println!("  (the token kept its level: error {})", GetLastError());
    }
    low
}

/// The probe windows in z-order, front first.
unsafe fn z_order(of: &[HWND]) -> Vec<HWND> {
    let mut v = Vec::new();
    let mut h = GetTopWindow(null_mut());
    while !h.is_null() {
        if of.contains(&h) {
            v.push(h);
        }
        h = GetWindow(h, GW_HWNDNEXT);
    }
    v
}

fn us(d: Duration) -> u128 {
    d.as_micros()
}

fn spread(mut v: Vec<u128>) -> String {
    v.sort_unstable();
    if v.is_empty() {
        return "-".into();
    }
    format!("min {} / median {} / max {} us over {}", v[0], v[v.len() / 2], v[v.len() - 1], v.len())
}

pub(crate) unsafe fn wait_until(limit: Duration, done: impl Fn() -> bool) -> Option<Duration> {
    let t = Instant::now();
    while t.elapsed() < limit {
        if done() {
            return Some(t.elapsed());
        }
        Sleep(1);
    }
    None
}

unsafe fn states(name: &str, h: HWND) -> String {
    format!("{name}: visible {} iconic {} zoomed {}", IsWindowVisible(h), IsIconic(h), IsZoomed(h))
}

/// Makes the probe desktop and its host's windows, runs `f` on a thread attached to that desktop, and takes everything down.
fn on_probe_desktop(f: fn(&[(String, isize)])) {
    on_probe_desktop_with("desks_probe::host", f);
}

/// [`on_probe_desktop`] with another host (a test of this binary that makes the windows and writes `host.txt`).
pub(crate) fn on_probe_desktop_with(host_test: &str, f: fn(&[(String, isize)])) {
    let d = dir();
    let _ = std::fs::create_dir_all(&d);
    let _ = std::fs::remove_file(d.join("host.txt"));
    let _ = std::fs::write(d.join("run"), "");
    unsafe {
        let desk = CreateDesktopW(wide(DESK).as_ptr(), null(), null(), 0, 0x1000_0000, null()); // GENERIC_ALL
        assert!(!desk.is_null(), "CreateDesktop: {}", GetLastError());
        label_low(desk);
        let host = spawn(null_mut(), &format!("{host_test} --exact --ignored --test-threads=1")).expect("host");
        let got = wait_until(Duration::from_secs(20), || d.join("host.txt").exists());
        assert!(got.is_some(), "the host did not report its windows");
        let text = std::fs::read_to_string(d.join("host.txt")).unwrap_or_default();
        let wins: Vec<(String, isize)> = text.lines().filter_map(|l| l.split_once(' ')).map(|(n, h)| (n.to_string(), h.parse().unwrap_or(0))).collect();
        let desk_n = desk as isize;
        let done = std::thread::spawn(move || {
            assert!(SetThreadDesktop(desk_n as HANDLE) != 0, "SetThreadDesktop: {}", GetLastError());
            f(&wins);
        })
        .join();
        let _ = std::fs::remove_file(d.join("run"));
        WaitForSingleObject(host, 10_000);
        CloseHandle(host);
        CloseDesktop(desk);
        let _ = std::fs::remove_dir_all(&d);
        done.unwrap();
    }
}

#[test]
#[ignore]
fn measure() {
    on_probe_desktop(|wins| unsafe { run(wins) });
}

/// The bar's own switching against the host's windows (see the module's text).
#[test]
#[ignore]
fn switch_live() {
    // a scratch profile: the desktops file and the safety record of this run are its own
    let scratch = std::env::temp_dir().join("winrust-desks-live");
    let _ = std::fs::remove_dir_all(&scratch);
    let _ = std::fs::create_dir_all(&scratch);
    // SAFETY: set before any other thread of this test reads them; the test runs on its own (`--exact`).
    unsafe {
        std::env::set_var("APPDATA", &scratch);
        std::env::set_var("LOCALAPPDATA", &scratch);
    }
    on_probe_desktop(|wins| unsafe { live(wins) });
    let _ = std::fs::remove_dir_all(&scratch);
}

unsafe fn live(wins: &[(String, isize)]) {
    use crate::{desks_safe, desks_win};
    let h = |n: &str| wins.iter().find(|w| w.0 == n).map_or(null_mut(), |w| w.1 as HWND);
    let managed: Vec<HWND> = wins.iter().filter(|w| matches!(w.0.as_str(), "normal" | "maximized" | "minimized" | "more" | "hung")).map(|w| w.1 as HWND).collect();
    let visible = |v: &[HWND]| v.iter().filter(|&&w| IsWindowVisible(w) != 0).count();
    let settle = || Sleep(150);
    let record = || desks_safe::read().wins.len();
    crate::EXPLORER_UP.store(false, std::sync::atomic::Ordering::Relaxed);
    desks_win::sync();
    let before = z_order(&managed);
    println!("live: {} managed windows seen on desktop 1: {}", managed.len(), desks_win::with(|m| m.on(0).len()));
    assert_eq!(desks_win::with(|m| m.on(0).len()), managed.len() + 1, "and the Store frame stand-in");

    // a new desktop: everything managed leaves, with the popup its owner owns; the topmost and the tool window stay
    assert!(desks_win::create_and_go());
    settle();
    let (left, owned, kept) = (visible(&managed), IsWindowVisible(h("owned")), IsWindowVisible(h("topmost")) + IsWindowVisible(h("tool")));
    println!("live: after Win+Ctrl+D: {left} managed visible, owned popup visible {owned}, topmost + tool visible {kept}; record holds {}", record());
    assert_eq!((left, owned, kept), (0, 0, 2));
    assert_eq!(record(), managed.len() + 2, "every hidden window, the owned popup and the parked frame too, is in the record");
    let store = h("store");
    let listed = |w: HWND| {
        let mut v: Vec<HWND> = Vec::new();
        EnumWindows(Some(crate::collect), &mut v as *mut _ as LPARAM);
        v.contains(&w)
    };
    println!("live: the Store frame stand-in is parked: minimized {}, still visible to Windows {}, in the bar's lists {}", IsIconic(store), IsWindowVisible(store), listed(store));
    assert!(IsIconic(store) != 0 && IsWindowVisible(store) != 0 && !listed(store));

    // back: all of them, in their z-order, minimized and maximized as they were
    assert!(desks_win::switch(0));
    settle();
    println!("live: the Store frame back: minimized {}, maximized {}, in the bar's lists {}", IsIconic(store), IsZoomed(store), listed(store));
    assert!(IsIconic(store) == 0 && IsZoomed(store) != 0 && listed(store));
    println!(
        "live: back on desktop 1: {} managed visible, owned popup visible {}, z-order kept {}, {} / {}, record holds {}",
        visible(&managed),
        IsWindowVisible(h("owned")),
        before == z_order(&managed),
        states("minimized", h("minimized")),
        states("maximized", h("maximized")),
        record()
    );
    assert_eq!(visible(&managed), managed.len());
    assert!(IsWindowVisible(h("owned")) != 0 && IsIconic(h("minimized")) != 0 && IsZoomed(h("maximized")) != 0);
    assert_eq!(before, z_order(&managed));
    assert_eq!(record(), 0);

    // one window to desktop 2: it goes (with its popup); going there shows it alone
    assert!(desks_win::move_window(h("normal"), 1));
    settle();
    println!("live: 'normal' moved to desktop 2: visible {}, its popup visible {}", IsWindowVisible(h("normal")), IsWindowVisible(h("owned")));
    assert!(IsWindowVisible(h("normal")) == 0 && IsWindowVisible(h("owned")) == 0);
    assert!(desks_win::switch(1));
    settle();
    println!("live: on desktop 2: {} managed visible ('normal' {}, popup {})", visible(&managed), IsWindowVisible(h("normal")), IsWindowVisible(h("owned")));
    assert_eq!(visible(&managed), 1);
    assert!(IsWindowVisible(h("owned")) != 0);

    // Win+Ctrl+Shift+Left with 'normal' in front: it comes along to desktop 1 and never leaves the screen
    assert!(desks_win::take_along_window(h("normal"), -1));
    settle();
    println!("live: 'normal' taken along to desktop 1: visible {}, on desktop {:?}, {} managed visible", IsWindowVisible(h("normal")), desks_win::desk_of(h("normal")), visible(&managed));
    assert_eq!(desks_win::desk_of(h("normal")), Some(0));
    assert_eq!(visible(&managed), managed.len(), "desktop 1's windows are back, 'normal' with them");
    assert!(desks_win::switch(1));
    settle();
    assert_eq!(visible(&managed), 0, "desktop 2 is empty now");

    // the bar is updated or crashes and starts again: the windows stay hidden and go back onto desktop 1, the owned popup with
    // 'normal'; the current desktop is still desktop 2
    desks_win::forget();
    desks_win::adopt_at_start();
    settle();
    let (cur, on_1) = desks_win::with(|m| (m.cur, m.on(0).len()));
    println!("live: restarted bar: {} managed visible, current desktop {}, {on_1} windows taken back onto desktop 1, record holds {}", visible(&managed), cur + 1, record());
    assert_eq!((visible(&managed), cur, on_1), (0, 1, managed.len() + 1), "the parked frame is taken back too");
    assert!(IsIconic(store) != 0 && desks_win::elsewhere(store), "and stays parked");
    assert!(desks_win::switch(0));
    settle();
    assert!(IsIconic(store) == 0 && IsZoomed(store) != 0);
    println!("live: back on desktop 1 after the restart: {} managed visible, owned popup visible {}", visible(&managed), IsWindowVisible(h("owned")));
    assert_eq!(visible(&managed), managed.len());
    assert!(IsWindowVisible(h("owned")) != 0);

    // a record that does not fit the desktops (here: 'maximized' on a desktop that does not exist) is shown, never left hidden
    assert!(desks_win::switch(1));
    settle();
    let mut r = desks_safe::read();
    r.wins.iter_mut().filter(|e| e.id.hwnd == h("maximized") as isize).for_each(|e| e.desk = 99);
    assert!(desks_safe::put(&r));
    desks_win::forget();
    desks_win::adopt_at_start();
    settle();
    println!("live: restarted with a desktop that is gone: 'maximized' visible {} (zoomed {}), the others visible {}", IsWindowVisible(h("maximized")), IsZoomed(h("maximized")), visible(&managed) - 1);
    assert_eq!((IsWindowVisible(h("maximized")), visible(&managed)), (1, 1));

    // Explorer comes back and stays, or the bar is closed from its menu: everything is shown
    desks_win::show_everything();
    settle();
    println!("live: Explorer back / bar closed: {} managed visible, the Store frame minimized {}, record holds {}", visible(&managed), IsIconic(store), record());
    assert_eq!(IsIconic(store), 0);
    assert_eq!((visible(&managed), record()), (managed.len(), 0));

    // uninstalled while windows are hidden: `--restore --show-hidden` (another process: only the record) shows them all
    desks_win::sync();
    assert!(desks_win::switch(0)); // everything is on desktop 2 since it was shown there: going to desktop 1 hides it all
    settle();
    assert_eq!(visible(&managed), 0);
    let shown = desks_safe::restore_all();
    settle();
    println!("live: uninstall (--restore --show-hidden): asked {shown} windows, {} managed visible, the Store frame restored {} maximized {}, record holds {}", visible(&managed), IsIconic(store) == 0, IsZoomed(store), record());
    assert!(IsIconic(store) == 0 && IsZoomed(store) != 0);
    assert_eq!(visible(&managed), managed.len());
    assert_eq!(record(), 0);

    // deleting the current desktop brings its neighbour's windows (the model, which still counts them hidden, is told they are back)
    desks_win::with(|m| m.all_shown());
    desks_win::sync();
    assert!(desks_win::switch(1));
    settle();
    let hidden_now = managed.len() - visible(&managed);
    assert!(desks_win::remove(1));
    settle();
    println!("live: desktop 2 deleted while current ({hidden_now} windows were on desktop 1): {} managed visible, desktops left {}", visible(&managed), desks_win::with(|m| m.desks.len()));
    assert_eq!(visible(&managed), managed.len());
    assert_eq!(desks_win::with(|m| m.desks.len()), 1);
    println!("live: desktops file: {:?}", std::fs::read_to_string(crate::appdata_file("topbar-desktops.txt")).unwrap_or_default().lines().skip(1).collect::<Vec<_>>());

    // a picture for desktop 2 (one drawn by the demo, never a file of the machine): converted ahead of time, then named to the
    // desktop window (the stand-in) when the user goes there; desktop 1 is the main background; Explorer's return gives that back
    use crate::desks_wall;
    use windows_sys::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusStartupInput};
    let (mut tok, mut inp): (usize, GdiplusStartupInput) = (0, std::mem::zeroed());
    inp.GdiplusVersion = 1;
    GdiplusStartup(&mut tok, &inp, null_mut());
    let log = dir().join("wall-msgs.txt");
    let _ = std::fs::remove_file(&log);
    assert!(desks_win::create_and_go());
    let pics = crate::desks_demo::pictures();
    let id2 = desks_win::with(|m| m.desks[1].id);
    assert!(desks_wall::set(id2, Some(std::path::Path::new(&pics[1]))));
    let cache = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"WinRust\desk-walls");
    let converted = wait_until(Duration::from_secs(10), || std::fs::read_dir(&cache).map(|d| d.count() >= 2).unwrap_or(false));
    desks_wall::ready(); // what WALL_READY does on the bar
    settle();
    assert!(desks_win::switch(0));
    settle();
    assert!(desks_win::switch(1));
    settle();
    desks_win::explorer(true);
    settle();
    let lines: Vec<String> = std::fs::read_to_string(&log).unwrap_or_default().lines().map(str::to_string).collect();
    println!("live: picture converted in {converted:?}; the desktop window was told: {:?}", lines.iter().map(|l| if l == "main" { "main" } else { "desktop 2's BMP" }).collect::<Vec<_>>());
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert!(lines[0].ends_with(".bmp") && lines[0].contains("desk-walls"));
    assert_eq!((lines[1].as_str(), lines[3].as_str()), ("main", "main"));
    assert_eq!(lines[2], lines[0]);
    // the photo viewer's offer: with two desktops it is the current desktop's picture; with one the viewer keeps it for itself
    desks_win::explorer(false);
    assert!(desks_wall::offered(std::path::Path::new(&pics[2])));
    assert_eq!(desks_win::with(|m| m.desks[1].wallpaper.clone()), pics[2]);
    assert!(desks_win::remove(0));
    assert!(!desks_wall::offered(std::path::Path::new(&pics[3])), "a single desktop: the user's own wallpaper, set by the viewer"); 
}

unsafe fn run(wins: &[(String, isize)]) {
    let h = |n: &str| wins.iter().find(|w| w.0 == n).map_or(null_mut(), |w| w.1 as HWND);
    let all: Vec<HWND> = wins.iter().filter(|w| w.0 != "hung").map(|w| w.1 as HWND).collect();
    let managed: Vec<HWND> = wins.iter().filter(|w| matches!(w.0.as_str(), "normal" | "maximized" | "minimized" | "more")).map(|w| w.1 as HWND).collect();
    println!("probe: {} windows on the hidden desktop", wins.len());
    for n in ["normal", "maximized", "minimized", "topmost", "tool", "owned"] {
        println!("  {}", states(n, h(n)));
    }

    // 1. ShowWindow, synchronous: what each call costs, and what is left of the windows' states and order afterwards
    let before = z_order(&managed);
    let mut hide_t = Vec::new();
    for &w in &managed {
        let t = Instant::now();
        ShowWindow(w, SW_HIDE);
        hide_t.push(us(t.elapsed()));
    }
    let hidden = managed.iter().all(|&w| IsWindowVisible(w) == 0);
    let owned_after_owner = IsWindowVisible(h("owned"));
    let mut show_t = Vec::new();
    for &w in managed.iter().rev() {
        let t = Instant::now();
        ShowWindow(w, SW_SHOWNA);
        show_t.push(us(t.elapsed()));
    }
    let after = z_order(&managed);
    println!("ShowWindow(SW_HIDE) sync: {}; all hidden: {hidden}; the owned popup of a hidden owner still visible: {owned_after_owner}", spread(hide_t));
    println!("ShowWindow(SW_SHOWNA) sync (shown in reverse order): {}", spread(show_t));
    println!("  {}  |  {}", states("maximized", h("maximized")), states("minimized", h("minimized")));
    println!("  relative z-order kept through hide + show in another order: {}", before == after);
    // the same, shown back to front: each window shown lands on top of the ones shown before it
    let before = z_order(&managed);
    for &w in &before {
        ShowWindow(w, SW_HIDE);
    }
    for &w in before.iter().rev() {
        ShowWindow(w, SW_SHOWNA);
    }
    println!("  relative z-order kept through hide + show back to front: {}", before == z_order(&managed));

    // 2. ShowWindowAsync: the call does not wait for the window's thread; how long until the windows are really hidden
    let mut call_t = Vec::new();
    let t0 = Instant::now();
    for &w in &managed {
        let t = Instant::now();
        ShowWindowAsync(w, SW_HIDE);
        call_t.push(us(t.elapsed()));
    }
    let all_hidden = wait_until(Duration::from_secs(2), || managed.iter().all(|&w| IsWindowVisible(w) == 0)).map(|_| us(t0.elapsed()));
    println!("ShowWindowAsync(SW_HIDE): {} per call; all {} hidden after {:?} us", spread(call_t), managed.len(), all_hidden);
    let t0 = Instant::now();
    for &w in managed.iter().rev() {
        ShowWindowAsync(w, SW_SHOWNA);
    }
    let all_shown = wait_until(Duration::from_secs(2), || managed.iter().all(|&w| IsWindowVisible(w) != 0)).map(|_| us(t0.elapsed()));
    println!("ShowWindowAsync(SW_SHOWNA): all shown after {:?} us; {}  |  {}", all_shown, states("maximized", h("maximized")), states("minimized", h("minimized")));
    println!("  relative z-order kept: {}", before == z_order(&managed));

    // 3. DWM's cloak: on another process's window, and on one of our own
    let on: i32 = 1;
    let hr = DwmSetWindowAttribute(h("normal"), 13, (&raw const on).cast(), 4); // DWMWA_CLOAK
    let c = class();
    let own = window(&c, "probe own", 0, WS_OVERLAPPEDWINDOW | WS_VISIBLE, null_mut(), 0);
    let hr_own = DwmSetWindowAttribute(own, 13, (&raw const on).cast(), 4);
    let mut cloaked = 0u32;
    DwmGetWindowAttribute(own, 14, (&raw mut cloaked).cast(), 4);
    println!("DWMWA_CLOAK on another process's window: hr {:#010x}; on our own: hr {:#010x} (cloaked = {cloaked})", hr as u32, hr_own as u32);
    DestroyWindow(own);

    // 4. off screen: the cost, and what a maximized window does with it
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(h("normal"), &mut r);
    let t = Instant::now();
    SetWindowPos(h("normal"), null_mut(), -32000, -32000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    let move_t = us(t.elapsed());
    SetWindowPos(h("normal"), null_mut(), r.left, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    SetWindowPos(h("maximized"), null_mut(), -32000, -32000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    let mut rm: RECT = std::mem::zeroed();
    GetWindowRect(h("maximized"), &mut rm);
    println!("off screen: SetWindowPos {move_t} us; a maximized window moved there is at ({}, {}), still zoomed {} (visible {}: it stays in every window list)", rm.left, rm.top, IsZoomed(h("maximized")), IsWindowVisible(h("maximized")));
    ShowWindow(h("maximized"), SW_MAXIMIZE);

    // 5. a window whose thread hangs: the synchronous call waits for it, the asynchronous one does not
    let hung = h("hung");
    PostMessageW(hung, HANG, 0, 0);
    Sleep(200);
    let t = Instant::now();
    ShowWindow(hung, SW_HIDE);
    let sync_hung = t.elapsed().as_millis();
    ShowWindow(hung, SW_SHOWNA);
    PostMessageW(hung, HANG, 0, 0);
    Sleep(200);
    let t = Instant::now();
    ShowWindowAsync(hung, SW_HIDE);
    let async_hung = us(t.elapsed());
    let applied = wait_until(Duration::from_secs(6), || IsWindowVisible(hung) == 0).map(|d| d.as_millis());
    let t = Instant::now();
    SetWindowPos(hung, null_mut(), 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS | SWP_SHOWWINDOW);
    println!("hung window: ShowWindow(SW_HIDE) blocked {sync_hung} ms; ShowWindowAsync returned in {async_hung} us and took effect after {applied:?} ms (when the thread came back); SWP_ASYNCWINDOWPOS {} us", us(t.elapsed()));

    // 5b. parking by minimizing (what the bar does with Store app frames, which it does not hide): minimized without being
    // activated, then back in its state (maximized stays maximized) without being activated either
    let (mx, nm) = (h("maximized"), h("normal"));
    let mut before: RECT = std::mem::zeroed();
    GetWindowRect(nm, &mut before);
    let t = Instant::now();
    ShowWindowAsync(mx, SW_SHOWMINNOACTIVE);
    ShowWindowAsync(nm, SW_SHOWMINNOACTIVE);
    let parked = wait_until(Duration::from_secs(2), || IsIconic(mx) != 0 && IsIconic(nm) != 0).map(|_| us(t.elapsed()));
    let still_listed = IsWindowVisible(mx);
    let t = Instant::now();
    ShowWindowAsync(mx, SW_SHOWNOACTIVATE);
    ShowWindowAsync(nm, SW_SHOWNOACTIVATE);
    let back = wait_until(Duration::from_secs(2), || IsIconic(mx) == 0 && IsIconic(nm) == 0).map(|_| us(t.elapsed()));
    let mut after: RECT = std::mem::zeroed();
    GetWindowRect(nm, &mut after);
    println!(
        "minimize to park: SW_SHOWMINNOACTIVE took {parked:?} us (the window stays visible: {still_listed}, in every list); SW_SHOWNOACTIVATE back in {back:?} us: maximized one zoomed {}, normal one at its place {}",
        IsZoomed(mx),
        (before.left, before.top, before.right, before.bottom) == (after.left, after.top, after.right, after.bottom)
    );

    // 6. lower integrity against a window of higher integrity (UIPI)
    let low = low_token();
    let target = h("normal");
    if let Some(p) = spawn(low, &format!("desks_probe::low --exact --ignored --test-threads=1 hwnd{}", target as isize)) {
        WaitForSingleObject(p, 15_000);
        let mut code = 0u32;
        GetExitCodeProcess(p, &mut code);
        CloseHandle(p);
        if code & 1 == 0 {
            println!("low integrity: the child did not run its part (exit {code:#x})");
        } else {
            println!(
                "low integrity against a medium window: ShowWindowAsync -> {} (error {}), window hidden: {}; ShowWindow -> {} (error {}); SetWindowPos -> {} (error {}); seen from medium: visible {}",
                code >> 1 & 1,
                code >> 8 & 0xff,
                u32::from(code >> 2 & 1 == 0),
                code >> 3 & 1,
                code >> 16 & 0xff,
                code >> 4 & 1,
                code >> 24 & 0x7f,
                IsWindowVisible(target)
            );
        }
    }
    CloseHandle(low);
    let _ = all;
}
