//! The desktop (`rust-explorer --desktop`) has no renders, so this starts the real exe on a desktop of its own that is never
//! switched to (CreateDesktop) and looks at what it made there: the "Progman" window titled "rs-desktop", its icon list, the drop
//! target on both, and its own menu (no bar runs on that desktop, so a right click opens the desktop's GDI menu). Run by hand:
//! `cargo test --release --offline -p rust-explorer --test desktop_probe -- --ignored --nocapture`
//! (`RX_PROBE_EXE=<path>` probes another build, `RX_PROBE_PROFILE=1` gives it a copy of the user's settings). The child gets a scratch %APPDATA% and %LOCALAPPDATA%: the icon places, the view
//! and the crash log of the user are never read or written. It is ended with WM_DESTROY (WM_CLOSE would offer to shut down).
//! The tests after the first one list a made-up folder instead of the user's Desktop (`RX_DESKTOP_DIR`) and look at where the icons are
//! drawn on the monitors of this machine (see "where the icons stand" below). Run them one at a time: `-- --ignored --test-threads=1`.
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
fn env_block(scratch: &std::path::Path, extra: &[(&str, &std::path::Path)]) -> Vec<u16> {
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
    for (k, v) in extra {
        out.extend(format!("{k}={}", v.display()).encode_utf16());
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
        let env = env_block(&scratch, &[]);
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

// ---------- where the icons stand ----------
//
// The second part of the probe: the desktop on a made-up folder (`RX_DESKTOP_DIR`, the desktop's own test seam: the user's Desktop is
// never listed, so nothing of it can be added to, renamed or deleted), with icon places seeded into the scratch %APPDATA%, on the monitors
// this machine has. Then the icons' places are read out of the desktop's list (the list's messages carry pointers, so the probe lends
// the desktop's process a buffer of the probe's own: VirtualAllocEx) and checked: every icon wholly inside one monitor's work area, none on
// another's cell, and deleting, adding or renaming a file moves no other icon.
#[link(name = "kernel32")]
unsafe extern "system" {
    fn VirtualAllocEx(p: HANDLE, addr: *const c_void, size: usize, ty: u32, prot: u32) -> *mut c_void;
    fn VirtualFreeEx(p: HANDLE, addr: *mut c_void, size: usize, ty: u32) -> i32;
    fn ReadProcessMemory(p: HANDLE, addr: *const c_void, buf: *mut c_void, n: usize, got: *mut usize) -> i32;
    fn WriteProcessMemory(p: HANDLE, addr: *mut c_void, buf: *const c_void, n: usize, got: *mut usize) -> i32;
}

type R4 = (i32, i32, i32, i32);

/// Every monitor of this machine: (rectangle, work area).
fn monitors() -> Vec<(R4, R4)> {
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO};
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut windows_sys::Win32::Foundation::RECT, lp: LPARAM) -> i32 {
        let mut mi: MONITORINFO = unsafe { std::mem::zeroed() };
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if unsafe { GetMonitorInfoW(m, &mut mi) } != 0 {
            let (r, w) = (mi.rcMonitor, mi.rcWork);
            unsafe { (*(lp as *mut Vec<(R4, R4)>)).push(((r.left, r.top, r.right, r.bottom), (w.left, w.top, w.right, w.bottom))) };
        }
        1
    }
    let mut v: Vec<(R4, R4)> = Vec::new();
    unsafe { EnumDisplayMonitors(null_mut(), null(), Some(each), &mut v as *mut _ as LPARAM) };
    v
}

fn virtual_origin() -> (i32, i32) { unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN)) } }

/// The desktop's window and icon list seen from the probe, with a buffer inside the desktop's own process for the list's messages.
struct Ctx { process: HANDLE, d: HWND, list: HWND, buf: *mut c_void }

impl Ctx {
    fn count(&self) -> usize { unsafe { SendMessageW(self.list, 0x1004, 0, 0) }.max(0) as usize } // LVM_GETITEMCOUNT
    /// The grid's cell (LVM_GETITEMSPACING, large icons).
    fn spacing(&self) -> (i32, i32) { let s = unsafe { SendMessageW(self.list, 0x1033, 0, 0) } as u32; ((s & 0xFFFF) as i32, (s >> 16) as i32) }
    fn ask<T: Copy + Default>(&self, msg: u32, i: usize, init: Option<T>) -> T {
        unsafe {
            let mut v = init.unwrap_or_default();
            WriteProcessMemory(self.process, self.buf, &v as *const T as *const c_void, size_of::<T>(), null_mut());
            SendMessageW(self.list, msg, i, self.buf as isize);
            ReadProcessMemory(self.process, self.buf, &mut v as *mut T as *mut c_void, size_of::<T>(), null_mut());
            v
        }
    }
    /// Item i's position in the list's own coordinates (LVM_GETITEMPOSITION).
    fn point(&self, i: usize) -> (i32, i32) { let p: [i32; 2] = self.ask(0x1010, i, None); (p[0], p[1]) }
    /// Item i's rectangle (LVM_GETITEMRECT): 0 icon and label together, 1 icon, 2 label.
    fn rect(&self, i: usize, code: i32) -> R4 { let r: [i32; 4] = self.ask(0x100E, i, Some([code, 0, 0, 0])); (r[0], r[1], r[2], r[3]) }
    /// How far the list is scrolled (LVM_GETORIGIN): what is drawn is where the items are minus this.
    fn origin(&self) -> (i32, i32) { let p: [i32; 2] = self.ask(0x1029, 0, None); (p[0], p[1]) }
    /// Where every icon is drawn: the top left of its cell, in screen pixels, in list order.
    fn places(&self) -> Vec<(i32, i32)> {
        let (vx, vy) = virtual_origin();
        (0..self.count()).map(|i| { let r = self.rect(i, 0); (r.0 + vx, r.1 + vy) }).collect()
    }
    /// The places once they stop changing (a reload is a few steps: all items out, in, each put on its cell).
    fn settled(&self, n: usize) -> Vec<(i32, i32)> {
        assert!(wait_for(Duration::from_secs(15), || self.count() == n), "the list has {} icons, expected {n}", self.count());
        let mut last = self.places();
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(250));
            let now = self.places();
            if now == last && now.len() == n { return now; }
            last = now;
        }
        last
    }
    /// The desktop reloads its folder (what a file operation of its own ends with).
    fn reload(&self) { unsafe { PostMessageW(self.d, WM_APP, 0, 0) }; }
    /// Every icon's cell wholly inside one monitor's work area, none of the cells shared, the list not scrolled (what is drawn is where
    /// the icon was put).
    fn check(&self, what: &str) {
        let mons = monitors();
        let (cx, cy) = self.spacing();
        let places = self.places();
        assert_eq!(self.origin(), (0, 0), "{what}: the list is scrolled, so what is drawn is not where the icons were put");
        for (i, &a) in places.iter().enumerate() {
            let cell = (a.0, a.1, a.0 + cx, a.1 + cy);
            assert!(mons.iter().any(|&(_, w)| cell.0 >= w.0 && cell.1 >= w.1 && cell.2 <= w.2 && cell.3 <= w.3), "{what}: icon {i}'s cell {cell:?} is not wholly inside one monitor's work area, the monitors being {mons:?}");
            for (j, &b) in places.iter().enumerate().take(i) {
                assert!((a.0 - b.0).abs() >= cx || (a.1 - b.1).abs() >= cy, "{what}: icons {i} and {j} overlap, at {a:?} and {b:?}");
            }
        }
    }
}

fn dump(c: &Ctx, what: &str) {
    let (vx, vy) = virtual_origin();
    println!("probe: {what}: scrolled by {:?}; {} icons, cell {:?}, the virtual screen starts at {:?}, monitors {:?}", c.origin(), c.count(), c.spacing(), (vx, vy), monitors());
    for i in 0..c.count() {
        let p = c.point(i);
        println!("probe:   {i:2}  put at {:?}  drawn (icon and label) {:?}  icon {:?}  label {:?}", (p.0 + vx, p.1 + vy), c.rect(i, 0), c.rect(i, 1), c.rect(i, 2));
    }
}

/// Runs the real desktop on a desktop of its own with `scratch` as %APPDATA% and `folder` as the folder it lists, and calls `f` on a
/// thread that is on that desktop. Everything is ended afterwards; the crash log must be empty.
fn session<R: Send + 'static>(exe: &std::path::Path, tag: &str, scratch: &std::path::Path, folder: &std::path::Path, f: impl FnOnce(&Ctx) -> R + Send + 'static) -> R {
    let name = format!("winrust-rx-desktop-probe-{}-{tag}", std::process::id());
    let result = unsafe {
        let desk = CreateDesktopW(wide(&name).as_ptr(), null(), null(), 0, 0x1000_0000, null());
        assert!(!desk.is_null(), "CreateDesktop: {}", GetLastError());
        let mut cmd = wide(&format!("\"{}\" --desktop", exe.display()));
        let mut on = wide(&format!("WinSta0\\{name}"));
        let mut si: StartupInfo = std::mem::zeroed();
        si.cb = size_of::<StartupInfo>() as u32;
        si.desktop = on.as_mut_ptr();
        let mut pi: ProcessInfo = std::mem::zeroed();
        let env = env_block(scratch, &[("RX_DESKTOP_DIR", folder)]);
        let ok = CreateProcessW(wide(&exe.to_string_lossy()).as_ptr(), cmd.as_mut_ptr(), null(), null(), 0, 0x0400, env.as_ptr().cast(), null(), &si, &mut pi);
        assert!(ok != 0, "CreateProcess: {}", GetLastError());
        let (process, desk_n) = (pi.process as isize, desk as isize);
        CloseHandle(pi.thread);
        let result = std::thread::spawn(move || {
            assert!(SetThreadDesktop(desk_n as HANDLE) != 0, "SetThreadDesktop: {}", GetLastError());
            let mut d: HWND = null_mut();
            assert!(wait_for(Duration::from_secs(20), || { d = FindWindowW(wide("Progman").as_ptr(), wide("rs-desktop").as_ptr()); !d.is_null() }), "no desktop window");
            let mut list: HWND = null_mut();
            assert!(wait_for(Duration::from_secs(10), || { list = FindWindowExW(d, null_mut(), wide("SysListView32").as_ptr(), null()); !list.is_null() }), "no icon list");
            let buf = VirtualAllocEx(process as HANDLE, null(), 4096, 0x3000, 0x04); // MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE
            assert!(!buf.is_null(), "VirtualAllocEx: {}", GetLastError());
            let ctx = Ctx { process: process as HANDLE, d, list, buf };
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&ctx)));
            VirtualFreeEx(process as HANDLE, buf, 0, 0x8000); // MEM_RELEASE
            PostMessageW(d, WM_DESTROY, 0, 0); // as the desktop's own end does (WM_CLOSE would offer to shut down)
            r
        })
        .join()
        .unwrap();
        if WaitForSingleObject(process as HANDLE, 5000) != 0 { TerminateProcess(process as HANDLE, 1); }
        CloseHandle(process as HANDLE);
        CloseDesktop(desk);
        result
    };
    let crash = std::fs::read_to_string(scratch.join(r"Local\WinRust\crash.log")).unwrap_or_default();
    assert!(crash.is_empty(), "the desktop crashed: {crash}");
    match result { Ok(r) => r, Err(e) => std::panic::resume_unwind(e) }
}

fn probe_exe() -> PathBuf { std::env::var_os("RX_PROBE_EXE").map_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_rust-explorer")), PathBuf::from) }

fn scratch_of(tag: &str) -> PathBuf {
    let s = std::env::temp_dir().join(format!("winrust-rx-desktop-probe-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&s);
    std::fs::create_dir_all(s.join("Roaming").join("rust-explorer")).unwrap();
    std::fs::create_dir_all(s.join("Local")).unwrap();
    std::fs::create_dir_all(s.join("Desk")).unwrap();
    s
}


/// The system scale as the desktop takes it (`gdi::sc`).
fn sc(n: i32) -> i32 { (n as f32 * unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForSystem() } as f32 / 96.0).round() as i32 }

/// Where the desktop lets icons stand on each monitor, the primary first: its work area less a margin (`area_of` in src/desktop.rs;
/// no bar runs on the probe's desktop, so the bar-less case of it).
fn icon_areas() -> Vec<R4> {
    let mut v: Vec<(bool, R4)> = monitors().into_iter().map(|(r, w)| {
        let reserved = r.3 - w.3;
        let bottom = if reserved > 0 { reserved + sc(4) } else { sc(8) };
        (r.0 <= 0 && r.2 > 0 && r.1 <= 0 && r.3 > 0, (w.0, w.1 + sc(8), w.2, r.3 - bottom))
    }).collect();
    v.sort_by_key(|&(primary, a)| (!primary, a.0, a.1));
    v.into_iter().map(|(_, a)| a).collect()
}

/// A file of the places the desktop keeps: x, y from the primary's icon area corner, then the name.
fn write_places(scratch: &std::path::Path, origin: (i32, i32), lines: &[(i32, i32, &str)]) {
    let text: String = lines.iter().map(|&(x, y, n)| format!("{}\t{}\t{n}\n", x - origin.0, y - origin.1)).collect();
    std::fs::write(scratch.join(r"Roaming\rust-explorer\desktop-icons.txt"), text).unwrap();
}

fn places_file(scratch: &std::path::Path) -> String { std::fs::read_to_string(scratch.join(r"Roaming\rust-explorer\desktop-icons.txt")).unwrap_or_default() }

/// The list's rows in order: the Recycle Bin first, then the files by name (the probe's files sort the same as they read).
fn rows(files: &[String]) -> Vec<String> { std::iter::once("<bin>".to_string()).chain(files.iter().cloned()).collect() }

fn by_name(c: &Ctx, rows: &[String]) -> std::collections::HashMap<String, (i32, i32)> {
    let p = c.places();
    assert_eq!(p.len(), rows.len(), "the list has {} icons, the folder {}", p.len(), rows.len());
    rows.iter().cloned().zip(p).collect()
}

/// Which monitor (index into `icon_areas`' order) a cell's top left is on.
fn monitor_of(areas: &[R4], p: (i32, i32)) -> Option<usize> { areas.iter().position(|a| p.0 >= a.0 && p.0 < a.2 && p.1 >= a.1 && p.1 < a.3) }

fn files_in(dir: &std::path::Path, n: usize) -> Vec<String> {
    (0..n).map(|i| { let f = format!("f{i:02}.txt"); std::fs::write(dir.join(&f), "x").unwrap(); f }).collect()
}

/// The view file of the scratch profile: the icon size (the cell it gives, before scaling) and whether the desktop arranges itself.
fn write_view(scratch: &std::path::Path, size: &str, auto: bool) {
    let d = scratch.join(r"Roaming\WinRust");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("desktop-view.txt"), format!("sort=name\nsize={size}\nauto={}\n", u8::from(auto))).unwrap();
}

#[test]
#[ignore]
fn deleting_adding_or_renaming_a_file_moves_no_other_icon_and_a_restart_keeps_the_picture() {
    for (size, cell) in [("medium", (88, 96)), ("large", (104, 112)), ("small", (76, 64))] { moves(size, cell); }
}

fn moves(size: &str, cell: (i32, i32)) {
    println!("probe: ---- {size} icons");
    unsafe { SetProcessDPIAware() };
    let areas = icon_areas();
    let s = scratch_of(&format!("moves-{size}"));
    write_view(&s, size, false);
    let desk = s.join("Desk");
    let files = files_in(&desk, 20);
    let (cx, cy) = (sc(cell.0), sc(cell.1));
    let origin = (areas[0].0, areas[0].1);
    // the even ones are saved on the last monitor (the left one here), the odd ones on the primary
    let far = areas.len() - 1;
    let seeds: Vec<(i32, i32, String)> = files.iter().enumerate().map(|(i, n)| {
        let (a, k) = (areas[if i % 2 == 0 { far } else { 0 }], (i / 2) as i32);
        (a.0 + (k % 5) * cx, a.1 + (k / 5) * cy + if i % 2 == 0 { 0 } else { 3 * cy }, n.clone())
    }).collect();
    write_places(&s, origin, &seeds.iter().map(|(x, y, n)| (*x, *y, n.as_str())).collect::<Vec<_>>());
    println!("probe: {} monitor(s); icon areas {areas:?}; seeds on the last one: {:?}", areas.len(), &seeds[..4]);
    let exe = probe_exe();
    let (areas1, files1, seeds1, desk1) = (areas.clone(), files.clone(), seeds.clone(), desk.clone());
    let end = session(&exe, &format!("moves-a-{size}"), &s, &desk, move |c| {
        let (areas, mut files, desk) = (areas1, files1, desk1);
        assert_eq!(c.spacing(), (cx, cy));
        c.settled(21);
        dump(c, "seeded");
        c.check("seeded");
        let before = by_name(c, &rows(&files));
        for (x, y, n) in &seeds1 { assert_eq!(before[n], (*x, *y), "{n} is not on the cell it was saved on"); }
        let on_far = seeds1.iter().filter(|(x, y, _)| monitor_of(&areas, (*x, *y)) == Some(far)).count();
        println!("probe: {on_far} icons on the last monitor");
        // a reload alone changes nothing
        c.reload();
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(by_name(c, &rows(&files)), before, "a reload moved icons");

        // another program renames f10.txt to F10.txt: the same icon, on the same cell (names are the same whatever their case); and back
        let list_before = c.places();
        for to in ["F10.txt", "f10.txt"] {
            let from = if to == "F10.txt" { "f10.txt" } else { "F10.txt" };
            std::fs::rename(desk.join(from), desk.join(to)).unwrap();
            c.settled(files.len() + 1);
            std::thread::sleep(Duration::from_millis(500));
            assert_eq!(c.places(), list_before, "the icon moved when its name changed its letter case ({from} -> {to})");
        }

        // delete one on the far monitor (f04) and one on the primary (f05): nobody else moves
        for gone in ["f04.txt", "f05.txt"] {
            std::fs::remove_file(desk.join(gone)).unwrap();
            files.retain(|f| f != gone);
            c.settled(files.len() + 1);
            let now = by_name(c, &rows(&files));
            for (n, p) in &now { assert_eq!(*p, before[n], "{n} moved when {gone} was deleted"); }
            c.check(&format!("after deleting {gone}"));
        }
        // restored (from the bin, say): the file comes back on the cell it had, on the far monitor
        std::fs::write(desk.join("f04.txt"), "x").unwrap();
        files.push("f04.txt".into());
        files.sort();
        c.settled(files.len() + 1);
        let now = by_name(c, &rows(&files));
        assert_eq!(now["f04.txt"], before["f04.txt"], "f04.txt did not come back on its cell");
        for (n, p) in &now { assert_eq!(*p, before[n], "{n} moved when f04.txt came back"); }
        std::fs::remove_file(desk.join("f04.txt")).unwrap();
        files.retain(|f| f != "f04.txt");
        c.settled(files.len() + 1);
        let before = by_name(c, &rows(&files));

        // a new file: a free cell of the primary (nothing says where it was made), the others stay
        std::fs::write(desk.join("new.txt"), "x").unwrap();
        files.push("new.txt".into());
        c.settled(files.len() + 1);
        let now = by_name(c, &rows(&files));
        for (n, p) in &before { assert_eq!(now[n], *p, "{n} moved when new.txt appeared"); }
        assert_eq!(monitor_of(&areas, now["new.txt"]), Some(0), "the new file is not on the primary: {:?}", now["new.txt"]);
        c.check("after a new file");

        // a rename from outside is a new name for the desktop: it takes a free cell, the others stay
        std::fs::rename(desk.join("f06.txt"), desk.join("g06.txt")).unwrap();
        files.retain(|f| f != "f06.txt");
        files.push("g06.txt".into());
        files.sort();
        c.settled(files.len() + 1);
        let after = by_name(c, &rows(&files));
        for (n, p) in &now { if n != "f06.txt" { assert_eq!(after[n], *p, "{n} moved when f06.txt was renamed"); } }
        c.check("after a rename");
        (files, after)
    });
    // the process is restarted (rs-shell respawns it): the same picture, from the places file alone
    let (files, end) = end;
    let sf = s.clone();
    session(&exe, &format!("moves-b-{size}"), &s, &desk, move |c| {
        c.settled(files.len() + 1);
        c.check("after a restart");
        let now = by_name(c, &rows(&files));
        for (n, p) in &end { assert_eq!(now[n], *p, "{n} is elsewhere after a restart"); }
        let text = places_file(&sf);
        assert!(std::fs::read_dir(sf.join(r"Roaming\rust-explorer")).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")), "a temporary file of the places is left behind");
        for l in text.lines() { assert_eq!(l.splitn(3, '\t').count(), 3, "garbled line {l:?}"); }
    });
    let _ = std::fs::remove_dir_all(&s);
}

#[test]
#[ignore]
fn arranging_automatically_fills_the_primary_down_the_columns_whatever_was_saved() {
    unsafe { SetProcessDPIAware() };
    let areas = icon_areas();
    let s = scratch_of("auto");
    write_view(&s, "medium", true);
    let desk = s.join("Desk");
    let files = files_in(&desk, 30);
    let (cx, cy) = (sc(88), sc(96));
    // places saved on the far monitor: arranging automatically ignores them (and leaves the file as it is for when it is switched off)
    let far = areas.len() - 1;
    let lines: Vec<(i32, i32, String)> = files.iter().enumerate().map(|(i, n)| (areas[far].0 + (i as i32 % 5) * cx, areas[far].1 + (i as i32 / 5) * cy, n.clone())).collect();
    write_places(&s, (areas[0].0, areas[0].1), &lines.iter().map(|(x, y, n)| (*x, *y, n.as_str())).collect::<Vec<_>>());
    let before = places_file(&s);
    let (exe, desk2, sc2) = (probe_exe(), desk.clone(), s.clone());
    let a0 = areas[0];
    session(&exe, "auto", &s, &desk2, move |c| {
        let n = 31;
        c.settled(n);
        c.check("arranged automatically");
        let rows_per_column = (a0.3 - a0.1) / cy;
        for (i, p) in c.places().into_iter().enumerate() {
            assert_eq!(p, (a0.0 + (i as i32 / rows_per_column) * cx, a0.1 + (i as i32 % rows_per_column) * cy), "icon {i} is not where the sort order puts it");
        }
        std::fs::remove_file(desk.join("f10.txt")).unwrap();
        c.settled(n - 1);
        c.check("arranged automatically after a delete");
        assert_eq!(places_file(&sc2), before, "the places were rewritten while arranging automatically");
    });
    let _ = std::fs::remove_dir_all(&s);
}

#[test]
#[ignore]
fn places_off_every_monitor_or_on_one_cell_or_garbled_are_homed_on_free_cells() {
    unsafe { SetProcessDPIAware() };
    let areas = icon_areas();
    let s = scratch_of("homed");
    let desk = s.join("Desk");
    let files = files_in(&desk, 12);
    let (cx, cy) = (sc(88), sc(96));
    let origin = (areas[0].0, areas[0].1);
    let cell = |m: usize, c: i32, r: i32| (areas[m].0 + c * cx, areas[m].1 + r * cy);
    // f00 and f01 on one cell, f02 off to the right of everything, f03 far above, f04 between two cells, f05 on the last cell of the
    // primary's bottom row and f06 below it, f07 with another name's tab in its line, f08 absent from the folder; f09..f11 have nothing
    let mut lines: Vec<(i32, i32, String)> = vec![
        (cell(0, 1, 1).0, cell(0, 1, 1).1, "f00.txt".into()),
        (cell(0, 1, 1).0, cell(0, 1, 1).1, "f01.txt".into()),
        (90_000, 100, "f02.txt".into()),
        (100, -90_000, "f03.txt".into()),
        (cell(0, 2, 2).0 + cx / 2, cell(0, 2, 2).1 + cy / 2 - 1, "f04.txt".into()),
        (areas[0].2 - cx, areas[0].3 - cy, "f05.txt".into()),
        (areas[0].2 - cx, areas[0].3 + 5 * cy, "f06.txt".into()),
        (cell(0, 4, 0).0, cell(0, 4, 0).1, "f07.txt\tx".into()),
        (cell(0, 5, 0).0, cell(0, 5, 0).1, "gone.txt".into()),
    ];
    write_places(&s, origin, &lines.iter().map(|(x, y, n)| (*x, *y, n.as_str())).collect::<Vec<_>>());
    let mut text = places_file(&s);
    text.push_str("not a line\n\t\t\n12\tx\tbad.txt\n99999999999\t5\ttoo-big.txt\n");
    std::fs::write(s.join(r"Roaming\rust-explorer\desktop-icons.txt"), &text).unwrap();
    lines.clear();
    let exe = probe_exe();
    let sc2 = s.clone();
    session(&exe, "homed", &s, &desk, move |c| {
        c.settled(13);
        dump(c, "odd places");
        c.check("odd places");
        let p = by_name(c, &rows(&files));
        let areas = icon_areas();
        // the ones with a good, free cell keep it
        assert_eq!(p["f00.txt"], cell_of(&areas, 0, 1, 1, cx, cy), "f00 lost its cell");
        // and the places file now says where everything stands, with no garbage
        let after = places_file(&sc2);
        for l in after.lines() { assert_eq!(l.splitn(3, '\t').count(), 3, "a line of the places file is garbled: {l:?}"); }
        for f in &files { assert!(after.lines().any(|l| l.ends_with(&format!("\t{f}"))), "{f} is not in the places file"); }
    });
    let _ = std::fs::remove_dir_all(&s);
}

fn cell_of(areas: &[R4], m: usize, c: i32, r: i32, cx: i32, cy: i32) -> (i32, i32) { (areas[m].0 + c * cx, areas[m].1 + r * cy) }

// ---------- hiding the icons from the desktop's own menu ----------

/// Picks the row `id` of the desktop's own menu (a right click with no bar): opens it, finds the row and clicks it as the menu's own
/// messages do (MN_BUTTONDOWN / MN_BUTTONUP take the row's position).
fn pick_own_menu(c: &Ctx, id: u32) {
    unsafe {
        PostMessageW(c.d, WM_CONTEXTMENU, c.d as usize, -1);
        let mut menu: HWND = null_mut();
        assert!(wait_for(Duration::from_secs(5), || { menu = FindWindowW(wide("#32768").as_ptr(), null()); !menu.is_null() && IsWindowVisible(menu) != 0 }), "the desktop's menu did not open");
        let m = SendMessageW(menu, 0x01E1, 0, 0) as HMENU; // MN_GETHMENU
        let pos = (0..GetMenuItemCount(m)).find(|&i| GetMenuItemID(m, i) == id).unwrap_or_else(|| panic!("the desktop's menu has no row {id}"));
        PostMessageW(menu, 0x01ED, pos as usize, 0); // MN_BUTTONDOWN
        PostMessageW(menu, 0x01EF, pos as usize, 0); // MN_BUTTONUP
        assert!(wait_for(Duration::from_secs(3), || IsWindowVisible(menu) == 0), "the menu stayed open");
    }
}

/// A mark on row `i` that the desktop never sets itself (LVIS_CUT): a reload builds the rows anew and drops it.
fn mark(c: &Ctx, i: usize) {
    let mut it = [0u32; 22]; // LVITEMW
    (it[3], it[4]) = (4, 4); // state, stateMask
    let _: [u32; 22] = c.ask(0x102B, i, Some(it)); // LVM_SETITEMSTATE
}

fn marked(c: &Ctx, i: usize) -> bool { (unsafe { SendMessageW(c.list, 0x102C, i, 4) } & 4) != 0 } // LVM_GETITEMSTATE

#[test]
#[ignore]
fn hiding_and_showing_the_icons_from_the_own_menu_keeps_the_list_as_it_is() {
    let s = scratch_of("hide");
    let desk = s.join("Desk");
    files_in(&desk, 4);
    let (exe, sc2) = (probe_exe(), s.clone());
    session(&exe, "hide", &s, &desk, move |c| {
        let n = 5; // and the Recycle Bin
        c.settled(n);
        let hidden_file = sc2.join(r"Roaming\WinRust\desktop-icons-hidden.txt");
        assert!(unsafe { IsWindowVisible(c.list) } != 0, "the icons start shown");
        mark(c, 2);
        assert!(marked(c, 2), "the probe's mark did not take");
        pick_own_menu(c, 7); // Hide desktop icons
        assert!(wait_for(Duration::from_secs(3), || unsafe { IsWindowVisible(c.list) } == 0), "the icons were not hidden");
        std::thread::sleep(Duration::from_millis(500));
        assert!(hidden_file.is_file(), "hiding is not remembered");
        assert_eq!(c.count(), n);
        assert!(marked(c, 2), "hiding the icons listed the folder again (#267)");
        pick_own_menu(c, 7); // Show desktop icons
        assert!(wait_for(Duration::from_secs(3), || unsafe { IsWindowVisible(c.list) } != 0), "the icons did not come back");
        std::thread::sleep(Duration::from_millis(500));
        assert!(!hidden_file.exists(), "showing is not remembered");
        assert_eq!(c.count(), n);
        assert!(marked(c, 2), "showing the icons listed the folder again, they came back only after it (#267)");
    });
    let _ = std::fs::remove_dir_all(&s);
}
