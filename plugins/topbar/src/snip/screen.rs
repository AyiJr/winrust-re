//! What the capture thread knows of the screen: the monitors, the windows on it and for the strip, the frozen picture, the
//! picture of one window, and where a finished capture goes (the clipboard and a file).
use super::*;

/// The monitors, device pixels of the virtual desktop (this thread is per-monitor DPI aware).
pub(super) unsafe fn monitors() -> Vec<Mon> {
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HMONITOR, MONITORINFO};
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> i32 {
        let out = &mut *(lp as *mut Vec<Mon>);
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(m, &mut mi) != 0 {
            let (mut dx, mut dy) = (96u32, 96u32);
            if GetDpiForMonitor(m, 0, &mut dx, &mut dy) != 0 || dx == 0 {
                dx = 96;
            }
            let r = mi.rcMonitor;
            out.push(Mon { rect: IRect::new(r.left, r.top, r.right, r.bottom), scale: dx as f32 / 96.0 });
        }
        1
    }
    let mut v: Vec<Mon> = Vec::new();
    EnumDisplayMonitors(null_mut(), null(), Some(each), &mut v as *mut _ as LPARAM);
    v.sort_by_key(|m| (m.rect.l, m.rect.t));
    v
}

/// A window of the desktop as the picker lists it.
struct Found {
    win: Win,
    minimized: bool,
    /// It has an owner (a dialog): the screen can point at it, the strip leaves it to its owner.
    owned: bool,
}

/// The windows a picker can take, the topmost first.
pub(super) unsafe fn windows_on_screen() -> Vec<Win> {
    listed(false).into_iter().map(|f| f.win).collect()
}

/// The windows of the strip (a minimized one stands where it would come back to), the topmost first.
pub(super) unsafe fn strip_windows() -> Vec<RawWin> {
    listed(true).into_iter().filter(|f| !f.owned && !f.win.title.is_empty()).map(|f| RawWin { hwnd: f.win.hwnd, title: f.win.title, rect: f.win.rect, minimized: f.minimized }).collect()
}

/// Every window the picker can take, topmost first, with the minimized ones when `minimized` says so.
unsafe fn listed(minimized: bool) -> Vec<Found> {
    struct Ctx {
        out: Vec<Found>,
        minimized: bool,
    }
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> i32 {
        let ctx = &mut *(lp as *mut Ctx);
        let out = &mut ctx.out;
        let iconic = IsIconic(h) != 0;
        if IsWindowVisible(h) == 0 || (iconic && !ctx.minimized) {
            return 1;
        }
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0 && ex & WS_EX_APPWINDOW == 0 {
            return 1;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == windows_sys::Win32::System::Threading::GetCurrentProcessId() {
            return 1; // the bar and its panels
        }
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(h, 14, (&mut cloaked as *mut u32).cast(), 4); // DWMWA_CLOAKED: on another virtual desktop, a hidden store app
        if cloaked != 0 {
            return 1;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(h, class.as_mut_ptr(), 64) as usize;
        if matches!(String::from_utf16_lossy(&class[..n]).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
            return 1;
        }
        let mut rc: RECT = zeroed();
        if iconic {
            // where it comes back to; a window that was maximized comes back as the whole work area of its monitor
            let mut pl: WINDOWPLACEMENT = zeroed();
            pl.length = size_of::<WINDOWPLACEMENT>() as u32;
            if GetWindowPlacement(h, &mut pl) == 0 {
                return 1;
            }
            rc = pl.rcNormalPosition;
            if pl.flags & 2 != 0 {
                // WPF_RESTORETOMAXIMIZED
                use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect};
                let mut mi: MONITORINFO = zeroed();
                mi.cbSize = size_of::<MONITORINFO>() as u32;
                if GetMonitorInfoW(MonitorFromRect(&rc, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 {
                    rc = mi.rcWork;
                }
            }
        } else if DwmGetWindowAttribute(h, 9, (&mut rc as *mut RECT).cast(), size_of::<RECT>() as u32) != 0 && GetWindowRect(h, &mut rc) == 0 {
            return 1; // DWMWA_EXTENDED_FRAME_BOUNDS: the visible frame, without the invisible resize borders
        }
        if rc.right - rc.left < 40 || rc.bottom - rc.top < 30 {
            return 1;
        }
        let mut t = [0u16; 128];
        let n = GetWindowTextW(h, t.as_mut_ptr(), 128).max(0) as usize;
        let win = Win { rect: IRect::new(rc.left, rc.top, rc.right, rc.bottom), title: String::from_utf16_lossy(&t[..n]), hwnd: h as isize };
        out.push(Found { win, minimized: iconic, owned: !GetWindow(h, GW_OWNER).is_null() });
        1
    }
    let mut ctx = Ctx { out: Vec::new(), minimized };
    EnumWindows(Some(each), &mut ctx as *mut _ as LPARAM);
    ctx.out
}

/// The monitors as pictures, before anything of ours is on them.
pub(super) fn freeze(mons: &[Mon]) -> Vec<Vec<u32>> {
    mons.iter()
        .map(|m| {
            let mut s = Surface::new();
            s.grab(m.rect.l, m.rect.t, m.rect.w(), m.rect.h());
            s.pixels().to_vec()
        })
        .collect()
}

/// The rectangle `r` of the picture of the monitor `mon`, as pixels (`w * h`).
pub(super) fn crop(px: &[u32], mon: IRect, r: IRect) -> (Vec<u32>, i32, i32) {
    let w = mon.w() as usize;
    let (cw, ch) = (r.w().max(0) as usize, r.h().max(0) as usize);
    let mut out = Vec::with_capacity(cw * ch);
    for y in 0..ch {
        let row = (r.t - mon.t) as usize + y;
        let from = row * w + (r.l - mon.l) as usize;
        match px.get(from..from + cw) {
            Some(s) => out.extend_from_slice(s),
            None => out.resize(out.len() + cw, 0xff00_0000),
        }
    }
    (out, cw as i32, ch as i32)
}

/// A bitmap of opaque `w * h` pixels (a DIB section; the clipboard or the PNG encoder takes it from here).
pub(super) unsafe fn bitmap_of(px: &[u32], w: i32, h: i32) -> HBITMAP {
    let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..zeroed() }, ..zeroed() };
    let mut bits = null_mut();
    let bmp = CreateDIBSection(null_mut(), &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if !bmp.is_null() && !bits.is_null() {
        std::ptr::copy_nonoverlapping(px.as_ptr(), bits.cast::<u32>(), (w * h) as usize);
    }
    bmp
}

pub(super) fn temp_png(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("winrust-snip");
    let _ = std::fs::create_dir_all(&dir);
    // previews and cover pictures only live as long as the notification that shows them: anything a day old is stale (once per run)
    static SWEPT: std::sync::Once = std::sync::Once::new();
    SWEPT.call_once(|| sweep_old(&dir, Duration::from_secs(24 * 3600)));
    dir.join(format!("{tag}-{}.png", unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() }))
}

/// Deletes the files of `dir` last written more than `age` ago.
fn sweep_old(dir: &std::path::Path, age: Duration) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        if e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t > age) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Saves what was taken and tells the bar (its own thread: the encoder and the clipboard take a moment).
pub(super) fn deliver(px: Vec<u32>, size: (i32, i32), opts: Opts, copy_only: bool) {
    thread::spawn(move || unsafe { deliver_now(px, size, opts, copy_only) });
}

pub(super) unsafe fn deliver_now(px: Vec<u32>, (w, h): (i32, i32), opts: Opts, copy_only: bool) {
    let bmp = bitmap_of(&px, w, h);
    if bmp.is_null() {
        return outcome(Outcome::ShotFailed);
    }
    let (clip, mut save) = (opts.clip || copy_only, opts.save && !copy_only);
    if !clip && !save {
        save = true; // both switched off: it must go somewhere
    }
    // a preview for the notification when no file is saved (the file itself is its own preview)
    let preview = (!save && opts.notify).then(|| temp_png("preview")).filter(|p| shot::write_png(bmp, p));
    match shot::save_bitmap(bmp, clip, save) {
        Some(s) => outcome(Outcome::Shot { name: s.saved.then_some(s.name), copied: s.copied, size: (w as u32, h as u32), preview: preview.map(|p| p.to_string_lossy().into_owned()), notify: opts.notify }),
        None => outcome(Outcome::ShotFailed),
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn PrintWindow(window: HWND, dc: HDC, flags: u32) -> i32;
}

/// The window's own picture, whatever covers it or whichever monitor it is on (`PrintWindow` with `PW_RENDERFULLCONTENT`: the window
/// draws itself), cut to its visible frame (without the invisible resize borders), as opaque pixels. `None` when the window does not
/// answer within 100 ms (a hung program would hold `PrintWindow`), is minimized, or gives a picture with nothing in it (some
/// programs that draw on the GPU). Run it on a thread of its own: a slow window must not hold the picker.
pub(super) unsafe fn print_window(hwnd: isize) -> Option<(Vec<u32>, i32, i32)> {
    let win = hwnd as HWND;
    if IsWindow(win) == 0 || IsIconic(win) != 0 {
        return None;
    }
    let mut answer = 0usize;
    if SendMessageTimeoutW(win, WM_NULL, 0, 0, SMTO_ABORTIFHUNG | SMTO_BLOCK, 100, &mut answer) == 0 {
        return None;
    }
    let mut rc: RECT = zeroed();
    GetWindowRect(win, &mut rc);
    let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
    if w <= 0 || h <= 0 || w > 16384 || h > 16384 {
        return None;
    }
    let f = ui::live::frame_of(hwnd);
    let (fx, fy) = ((f.0 - rc.left).clamp(0, w - 1), (f.1 - rc.top).clamp(0, h - 1));
    let (fw, fh) = ((f.2 - f.0).clamp(1, w - fx), (f.3 - f.1).clamp(1, h - fy));
    let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..zeroed() }, ..zeroed() };
    let dc = CreateCompatibleDC(null_mut());
    let mut bits = null_mut();
    let dib = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    let mut out = None;
    if !dc.is_null() && !dib.is_null() && !bits.is_null() {
        let old = SelectObject(dc, dib);
        // what DWM has of the window first (it has the GPU's content too), then the window's own painting (a window DWM has not
        // composed yet, off the screen, gives an empty picture the first time)
        for flags in [2u32, 0] {
            std::ptr::write_bytes(bits.cast::<u32>(), 0, (w * h) as usize);
            if PrintWindow(win, dc, flags) == 0 {
                continue;
            }
            let all = std::slice::from_raw_parts(bits.cast::<u32>(), (w * h) as usize);
            let mut px = Vec::with_capacity((fw * fh) as usize);
            for y in 0..fh {
                let from = ((fy + y) * w + fx) as usize;
                px.extend(all[from..from + fw as usize].iter().map(|p| p | 0xff00_0000));
            }
            if px.iter().any(|p| p & 0x00ff_ffff != 0) {
                out = Some((px, fw, fh));
                break;
            }
        }
        SelectObject(dc, old);
    }
    if !dib.is_null() {
        DeleteObject(dib);
    }
    if !dc.is_null() {
        DeleteDC(dc);
    }
    out
}

/// What the strip's card says a window looks like: its program's icon (48 px), or the window's own for the hosts that stand for many
/// programs. The caller owns the handle.
unsafe fn strip_icon(w: HWND) -> HICON {
    let exe = exe_of(w);
    let shell = if exe.is_empty() || is_host(&exe) { null_mut() } else { item_icon(&exe, 48) };
    if !shell.is_null() {
        return shell;
    }
    let own = icon_of(w);
    CopyIcon(if own.is_null() { LoadIconW(null_mut(), IDI_APPLICATION) } else { own })
}

/// Whether the overlay thread is still there (a worker that outlives the picker has nobody to tell).
fn alive() -> bool {
    LINK.lock().unwrap_or_else(|e| e.into_inner()).hwnd != 0
}

/// A card to fill in: its window, where it is, and for a window in sight its place on the frozen screen (pixels, width, height).
pub(super) struct Feed {
    pub(super) hwnd: isize,
    pub(super) at: Where,
    pub(super) crop: Option<(Vec<u32>, i32, i32)>,
}

/// Fills in the strip from a thread of its own (the picker opens without waiting for it): each window's icon and colour, and its
/// picture: for a window in sight cut from the frozen screen, for one that is covered or on another monitor the picture the window
/// makes of itself; a minimized window has none and keeps its icon on the gradient.
pub(super) fn feed_strip(feed: Vec<Feed>, scale: f32) {
    let spawned = thread::Builder::new().name("snip-strip".into()).spawn(move || unsafe {
        SetThreadDpiAwarenessContext(-4isize as _);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        for Feed { hwnd, at, crop } in feed {
            if !alive() {
                return;
            }
            let ic = strip_icon(hwnd as HWND);
            let tint = (!ic.is_null()).then(|| icon_color(ic));
            let ic = ic as isize;
            send(Cmd::Run(Box::new(move |h| h.strip_icon(hwnd, ic, tint))));
            let own = || if matches!(at, Where::Covered | Where::Monitor(_)) { print_window(hwnd) } else { None };
            if let Some(t) = crop.or_else(own).and_then(|(px, w, h)| model::thumb_of(&px, w, h, scale)) {
                send(Cmd::Run(Box::new(move |h| h.strip_thumb(hwnd, t))));
            }
        }
    });
    let _ = spawned;
}
