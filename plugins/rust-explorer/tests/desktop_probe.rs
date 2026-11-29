//! The desktop (`rust-explorer --desktop`) has no renders, so this starts the real exe on a desktop of its own that is never
//! switched to (CreateDesktop) and looks at what it made there: the "Progman" window titled "rs-desktop", its icon list, the drop
//! target on both, and its own menu (no bar runs on that desktop, so a right click opens the desktop's GDI menu). Run by hand:
//! `cargo test --release --offline -p rust-explorer --test desktop_probe -- --ignored --nocapture`
//! (`RX_PROBE_EXE=<path>` probes another build, `RX_PROBE_PROFILE=1` gives it a copy of the user's settings). The child gets a scratch %APPDATA% and %LOCALAPPDATA%: the icon places, the view
//! and the crash log of the user are never read or written. It is ended with WM_DESTROY (WM_CLOSE would offer to shut down).
use std::{ffi::c_void, path::PathBuf, ptr::{null, null_mut}, time::{Duration, Instant}};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, HWND, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[repr(C)]
struct StartupInfo { cb: u32, reserved: *mut u16, desktop: *mut u16, title: *mut u16, x: u32, y: u32, xs: u32, ys: u32, xc: u32, yc: u32, fill: u32, flags: u32, show: u16, r2: u16, r3: *mut u8, i: HANDLE, o: HANDLE, e: HANDLE }
#[repr(C)]
struct ProcessInfo { process: HANDLE, thread: HANDLE, pid: u32, tid: u32 }

#[link(name = "user32")]
unsafe extern "system" {
    fn CreateDesktopW(name: *const u16, device: *const u16, mode: *const c_void, flags: u32, access: u32, sa: *const c_void) -> HANDLE;
    fn SetThreadDesktop(desk: HANDLE) -> i32;
    fn CloseDesktop(desk: HANDLE) -> i32;
    fn EnumDesktopWindows(desk: HANDLE, f: Option<unsafe extern "system" fn(HWND, LPARAM) -> i32>, l: LPARAM) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateProcessW(app: *const u16, cmd: *mut u16, pa: *const c_void, ta: *const c_void, inherit: i32, flags: u32, env: *const c_void, dir: *const u16, si: *const StartupInfo, pi: *mut ProcessInfo) -> i32;
    fn WaitForSingleObject(h: HANDLE, ms: u32) -> u32;
    fn TerminateProcess(h: HANDLE, code: u32) -> i32;
    fn GetExitCodeProcess(h: HANDLE, code: *mut u32) -> i32;
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

fn class_and_title(h: HWND) -> (String, String) {
    let (mut c, mut t) = ([0u16; 128], [0u16; 128]);
    let (nc, nt) = unsafe { (GetClassNameW(h, c.as_mut_ptr(), 128), GetWindowTextW(h, t.as_mut_ptr(), 128)) };
    (String::from_utf16_lossy(&c[..nc.max(0) as usize]), String::from_utf16_lossy(&t[..nt.max(0) as usize]))
}

unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> i32 {
    unsafe { (*(l as *mut Vec<HWND>)).push(h) };
    1
}

fn wait_for(limit: Duration, mut f: impl FnMut() -> bool) -> bool {
    let t = Instant::now();
    while t.elapsed() < limit {
        if f() { return true; }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

fn threads(pid: u32) -> usize {
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next};
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else { return 0 };
        let mut te = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..Default::default() };
        let mut n = 0;
        let mut ok = Thread32First(snap, &mut te).is_ok();
        while ok {
            if te.th32OwnerProcessID == pid { n += 1; }
            ok = Thread32Next(snap, &mut te).is_ok();
        }
        let _ = windows::Win32::Foundation::CloseHandle(snap);
        n
    }
}

/// The environment block of this process with %APPDATA% and %LOCALAPPDATA% pointing into `scratch`.
fn env_block(scratch: &std::path::Path) -> Vec<u16> {
    let mut out = Vec::new();
    for (k, v) in std::env::vars_os() {
        let k = k.to_string_lossy().into_owned();
        let v = match k.to_ascii_uppercase().as_str() {
            "APPDATA" => scratch.join("Roaming").into_os_string(),
            "LOCALAPPDATA" => scratch.join("Local").into_os_string(),
            _ => v,
        };
        out.extend(format!("{k}={}", v.to_string_lossy()).encode_utf16());
        out.push(0);
    }
    out.push(0);
    out
}

#[test]
#[ignore]
fn the_desktop_makes_its_window_list_menu_and_drop_target() {
    let exe = std::env::var_os("RX_PROBE_EXE").map_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_rust-explorer")), PathBuf::from);
    let name = format!("winrust-rx-desktop-probe-{}", std::process::id());
    let scratch = std::env::temp_dir().join(&name);
    let _ = std::fs::create_dir_all(scratch.join("Roaming"));
    let _ = std::fs::create_dir_all(scratch.join("Local"));
    if std::env::var_os("RX_PROBE_PROFILE").is_some() {
        // a copy of the user's settings the desktop reads (icon places, view, wallpapers): read here, never written
        for (var, sub, to) in [("APPDATA", "rust-explorer", "Roaming"), ("APPDATA", "WinRust", "Roaming"), ("LOCALAPPDATA", "rs-shell", "Local"), ("LOCALAPPDATA", "WinRust", "Local")] {
            let from = PathBuf::from(std::env::var_os(var).unwrap_or_default()).join(sub);
            let _ = std::process::Command::new("robocopy").arg(&from).arg(scratch.join(to).join(sub)).args(["/E", "/NFL", "/NDL", "/NJH", "/NJS", "/XF", "crash.log"]).status();
        }
    }
    println!("probe: {}", exe.display());
    unsafe {
        let desk = CreateDesktopW(wide(&name).as_ptr(), null(), null(), 0, 0x1000_0000, null()); // GENERIC_ALL
        assert!(!desk.is_null(), "CreateDesktop: {}", GetLastError());
        let mut cmd = wide(&format!("\"{}\" --desktop", exe.display()));
        let mut on = wide(&format!("WinSta0\\{name}"));
        let mut si: StartupInfo = std::mem::zeroed();
        si.cb = size_of::<StartupInfo>() as u32;
        si.desktop = on.as_mut_ptr();
        let mut pi: ProcessInfo = std::mem::zeroed();
        let env = env_block(&scratch);
        let ok = CreateProcessW(wide(&exe.to_string_lossy()).as_ptr(), cmd.as_mut_ptr(), null(), null(), 0, 0x0400, env.as_ptr().cast(), null(), &si, &mut pi); // CREATE_UNICODE_ENVIRONMENT
        assert!(ok != 0, "CreateProcess: {}", GetLastError());
        let (process, pid, desk_n) = (pi.process as isize, pi.pid, desk as isize);
        CloseHandle(pi.thread);
        // looked at from a thread attached to the probe desktop (FindWindow and the menu window are per desktop)
        let found = std::thread::spawn(move || {
            assert!(SetThreadDesktop(desk_n as HANDLE) != 0, "SetThreadDesktop: {}", GetLastError());
            let ours = || {
                let mut all: Vec<HWND> = Vec::new();
                EnumDesktopWindows(desk_n as HANDLE, Some(collect), &mut all as *mut _ as LPARAM);
                all.into_iter().filter(|&h| { let mut p = 0; GetWindowThreadProcessId(h, &mut p); p == pid }).collect::<Vec<_>>()
            };
            let mut d: HWND = null_mut();
            let made = wait_for(Duration::from_secs(20), || {
                d = FindWindowW(wide("Progman").as_ptr(), wide("rs-desktop").as_ptr());
                !d.is_null()
            });
            let mut code = 0u32;
            GetExitCodeProcess(process as HANDLE, &mut code);
            println!("probe: the process is {}; its top-level windows on the probe desktop: {:?}", if code == 259 { "running".to_string() } else { format!("gone (exit {code:#x})") }, ours().iter().map(|&h| class_and_title(h)).collect::<Vec<_>>());
            if !made { return (false, false, false, false, false, false); }
            let shown = wait_for(Duration::from_secs(10), || IsWindowVisible(d) != 0);
            let list = FindWindowExW(d, null_mut(), wide("SysListView32").as_ptr(), null());
            let items = if list.is_null() { -1 } else { SendMessageW(list, 0x1004, 0, 0) }; // LVM_GETITEMCOUNT
            let drop = |h: HWND| !h.is_null() && !GetPropW(h, wide("OleDropTargetInterface").as_ptr()).is_null();
            println!("probe: rs-desktop {d:?}, visible {}; icon list {list:?} with {items} icons; drop target on the window {} and on the list {}", IsWindowVisible(d), drop(d), drop(list));
            // its own menu: a right click on the desktop itself (no bar here to draw it), then Esc
            PostMessageW(d, WM_CONTEXTMENU, d as usize, -1);
            let mut menu: HWND = null_mut();
            let opened = wait_for(Duration::from_secs(5), || {
                menu = FindWindowW(wide("#32768").as_ptr(), null());
                !menu.is_null() && IsWindowVisible(menu) != 0
            });
            if opened {
                let n = SendMessageW(menu, 0x01E1, 0, 0); // MN_GETHMENU
                println!("probe: the desktop's menu opened ({} items)", GetMenuItemCount(n as HMENU));
                PostMessageW(d, WM_CANCELMODE, 0, 0);
                wait_for(Duration::from_secs(3), || IsWindowVisible(menu) == 0);
            } else {
                println!("probe: no menu opened");
            }
            std::thread::sleep(Duration::from_secs(2));
            println!("probe: after 2 s the process has {} threads; top-level windows {:?}", threads(pid), ours().iter().map(|&h| class_and_title(h)).collect::<Vec<_>>());
            (true, shown, !list.is_null(), drop(d) && drop(list), opened, IsWindow(d) != 0)
        })
        .join()
        .unwrap();
        // end it as its own WM_DESTROY does (the drop targets and the shell registration are revoked); if that is not enough, for sure
        let end = std::thread::spawn(move || {
            SetThreadDesktop(desk_n as HANDLE);
            let d = FindWindowW(wide("Progman").as_ptr(), wide("rs-desktop").as_ptr());
            if !d.is_null() { PostMessageW(d, WM_DESTROY, 0, 0); }
        });
        let _ = end.join();
        if WaitForSingleObject(process as HANDLE, 5000) != 0 { TerminateProcess(process as HANDLE, 1); }
        CloseHandle(process as HANDLE);
        CloseDesktop(desk);
        let crash = std::fs::read_to_string(scratch.join(r"Local\WinRust\crash.log")).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&scratch);
        assert!(crash.is_empty(), "the desktop crashed: {crash}");
        let (window, shown, list, drops, menu, alive) = found;
        assert!(window, "no \"Progman\" window titled \"rs-desktop\" appeared");
        assert!(shown, "the desktop window was made but never shown");
        assert!(list, "the desktop window has no icon list");
        assert!(drops, "the window and its list take drops");
        assert!(menu, "a right click opens the desktop's own menu");
        assert!(alive, "the window is still there after its menu");
    }
}
