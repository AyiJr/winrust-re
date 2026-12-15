//! topbar: what hides a bar and brings it back: a fullscreen window on its monitor, the desktop in front (Show desktop and
//! its peek), the dock in the way of a window (split out of main.rs; shares its items through `super::*`).
use super::*;

/// A menu of a tray app is open (the hidden icons panel is a popup of ours already): auto-hide waits (after upstream #345).
unsafe fn menu_open() -> bool {
    IsWindowVisible(FindWindowW(wide("#32768").as_ptr(), null())) != 0
}

/// True when the window in front on the monitor of `bar` covers the whole monitor (game, F11 video, presentation).
/// A maximized window does not: the bar's reserved strip keeps it below the bar. The window in front is the foreground
/// window when it is on this monitor, else the top window there: a video fullscreen on one monitor keeps its bar away
/// while the other monitor is used (a click or scroll there moves the foreground away from the video).
unsafe fn fullscreen_now(bar: &bars::BarCx) -> bool {
    let fg = front_on(bar);
    if fg.is_null() || bars::of(fg).is_some() || IsWindowVisible(fg) == 0 {
        return false;
    }
    let mut cls = [0u16; 64];
    let n = GetClassNameW(fg, cls.as_mut_ptr(), 64).max(0) as usize;
    let class = String::from_utf16_lossy(&cls[..n]);
    if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "RustExplorer" | "topbar_panel") {
        return false; // the desktop itself is full size (rs-shell's desktop is a rust-explorer window; a file manager is never "fullscreen")
    }
    if snip_overlay(&class, "") {
        return false;
    }
    // the bar's own monitor: front_on already chose a window that is there (a window spanning both monitors counts on each)
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(bar.mon.get().id as HMONITOR, &mut mi) == 0 {
        return false;
    }
    // A fullscreen game brought back with Alt+Tab gets the foreground while still minimized and only then switches the screen
    // over: if the bar stayed on top then, the game lost fullscreen again. The window that was fullscreen counts as such
    // while it comes back, and so does any Direct3D game Windows itself reports as fullscreen (#197).
    let key = bar.hwnd as isize;
    let mut quns = 0;
    if fg == GetForegroundWindow() && SHQueryUserNotificationState(&mut quns) >= 0 && quns == QUNS_RUNNING_D3D_FULL_SCREEN {
        fs_wnd_set(key, fg); // so fs_settled never judges a stale window
        return true;
    }
    if IsIconic(fg) != 0 {
        return fg as isize == fs_wnd(key);
    }
    let mut r: RECT = zeroed();
    GetWindowRect(fg, &mut r);
    let caption = GetWindowLongW(fg, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION;
    let fs = covers_monitor(r, mi.rcMonitor, caption, IsZoomed(fg) != 0);
    // (the process asked only for a window that covers the monitor)
    if fs && snip_overlay("", &exe_of(fg)) {
        return false;
    }
    if fs {
        fs_wnd_set(key, fg);
    }
    fs
}

/// A screen snipping overlay: it covers the monitor for a moment, and the bar sliding away under it and back flickered (#224).
/// Ours (`topbar_snip`, its frame, pill and countdown), the clipper of upstream WinRust (`WinRustClip`), and Windows' own
/// (Snipping Tool, and the screen clipping host behind Win+Shift+S under Explorer). `exe` is a full path, any case.
fn snip_overlay(class: &str, exe: &str) -> bool {
    let exe = exe.to_ascii_lowercase();
    let name = exe.rsplit(['\\', '/']).next().unwrap_or("");
    class.starts_with("topbar_snip") || class == "WinRustClip" || name == "snippingtool.exe" || name == "screenclippinghost.exe"
}

/// The window in front on `bar`'s monitor: the foreground window if it is there, else the first window there in z-order
/// that a person looks at. Skipped on the way down: cloaked, minimized, tool and no-activate windows, click-through
/// overlays, bars, windows that only touch the monitor (a maximized window's border on the next monitor) and topmost or
/// owned windows that do not cover it (picture-in-picture, a recorder's frame, a popup): what is under them is in front.
/// Null when nothing is there. The z-order comes from one EnumWindows snapshot, not a GetWindow walk that a window closing
/// meanwhile could send round in a loop.
unsafe fn front_on(bar: &bars::BarCx) -> HWND {
    let mon = bar.mon.get();
    let fg = GetForegroundWindow();
    if !fg.is_null() && MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) as isize == mon.id {
        return fg;
    }
    unsafe extern "system" fn collect(w: HWND, lp: LPARAM) -> windows_sys::core::BOOL {
        let v = &mut *(lp as *mut Vec<HWND>);
        v.push(w);
        (v.len() < 4096) as windows_sys::core::BOOL
    }
    let mut order: Vec<HWND> = Vec::new();
    EnumWindows(Some(collect), &mut order as *mut _ as LPARAM);
    let (l, t, r, b) = mon.rect;
    let m = RECT { left: l, top: t, right: r, bottom: b };
    let min = bar.dp(32.0);
    for w in order {
        if IsWindowVisible(w) == 0 || IsIconic(w) != 0 || bars::of(w).is_some() {
            continue;
        }
        let ex = GetWindowLongW(w, GWL_EXSTYLE) as u32;
        if ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0 || ex & (WS_EX_LAYERED | WS_EX_TRANSPARENT) == WS_EX_LAYERED | WS_EX_TRANSPARENT {
            continue;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(w, 14, (&mut cloaked as *mut u32).cast(), 4); // DWMWA_CLOAKED
        if cloaked != 0 {
            continue;
        }
        let mut wr: RECT = zeroed();
        GetWindowRect(w, &mut wr);
        let (iw, ih) = (wr.right.min(m.right) - wr.left.max(m.left), wr.bottom.min(m.bottom) - wr.top.max(m.top));
        if iw < min || ih < min {
            continue;
        }
        let side = ex & WS_EX_TOPMOST != 0 || !GetWindow(w, GW_OWNER).is_null();
        let caption = GetWindowLongW(w, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION;
        if side && !covers_monitor(wr, m, caption, IsZoomed(w) != 0) {
            continue;
        }
        return w;
    }
    std::ptr::null_mut()
}

/// A framed maximized window overhangs the monitor by its border and is not fullscreen (#88); but a game in "borderless
/// window" mode that keeps its caption style while sized to the monitor (SDL, GLFW, Dota 2 and others) is. Such a window
/// can sit a pixel past the monitor edge (Minecraft: 1921 wide on a 1920 monitor), so it has to "cover", not "equal".
/// A framed window can also have the size of a maximized one without being maximized (a browser seen that way after leaving
/// fullscreen: -8,-8,2568,1448 on a 2560x1440 monitor). It keeps its invisible resize borders, which hang several pixels past the
/// left, right and bottom edges; a borderless game has none, so it is not taken for one and the bar stays.
pub(crate) fn covers_monitor(r: RECT, m: RECT, caption: bool, zoomed: bool) -> bool {
    if caption && zoomed {
        return false; // a framed maximized window: not a game (#88)
    }
    const BORDER: i32 = 3; // the resize border is 7-8 px at 100 % and more above: past 2 px it is no game's rounding
    if caption && m.left - r.left >= BORDER && r.right - m.right >= BORDER && r.bottom - m.bottom >= BORDER {
        return false;
    }
    r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
}

/// True when no app window is on screen of `bar` (none open there, or all minimized: Win+D): the user is looking at the desktop.
unsafe fn desktop_now(bar: &bars::BarCx) -> bool {
    bar.btns.borrow().iter().flat_map(|b| &b.wins).all(|&w| IsIconic(w) != 0)
}

/// The windows are away because of "Show desktop" and nothing has been opened since: the button is "on", the next press brings
/// them back (a window opened since means it minimizes again, like Win+D).
pub(crate) unsafe fn desk_on_for(_bar: &bars::BarCx) -> bool {
    winrust_common::desktop::away() && bars::all().iter().all(|b| desktop_now(b))
}

pub(crate) unsafe fn desk_on() -> bool {
    bars::main_bar().is_some_and(|b| desk_on_for(&b))
}

thread_local! {
    static PEEK: RefCell<peek::Peek> = RefCell::new(peek::Peek::default());
}

/// The pointer is on / came off the show-desktop button of `bar`: the peek is due in 550 ms, or ends.
pub(crate) unsafe fn peek_hover(bar: HWND, over: bool) {
    if over {
        PEEK.with_borrow_mut(|p| p.enter(now_ms(), desk_on()));
        SetTimer(bar, 12, peek::DELAY_MS as u32, None);
    } else {
        KillTimer(bar, 12);
        peek_end();
    }
}

pub(crate) unsafe fn peek_end() {
    if PEEK.with_borrow_mut(|p| p.stop()) {
        peek::end();
    }
}

/// The timer of the peek: the pointer rested on the button.
pub(crate) unsafe fn peek_tick(bar: HWND) {
    KillTimer(bar, 12);
    // the Alt+Tab switcher shows the windows as cards: a peek starting under it would turn them see-through
    let still = bars::of(bar).is_some_and(|b| b.hot.get() == SHOWDESK) && !SWITCHING.load(Relaxed) && !ui::panel::is_open(ui::panel::Id::Switch);
    if still && PEEK.with_borrow_mut(|p| p.tick(now_ms(), desk_on())) && !peek::begin(bar) {
        PEEK.with_borrow_mut(|p| p.stop()); // DWM cannot do it here: the hover look stays, nothing fades
    }
}

/// The click: the peek ends first (the windows are back), then Win+D: minimize what is open, or bring back exactly those.
pub(crate) unsafe fn show_desktop() {
    peek_end();
    winrust_common::desktop::toggle();
}

/// Looks at every bar's monitor: a fullscreen window hides that bar (and only that one), the desktop in front lets it slide away
/// and the pointer at its edge brings it back.
pub(crate) unsafe fn fs_update(_hwnd: HWND) {
    let main = BAR.load(Relaxed) as HWND;
    // the pointer decides about the hot zone at the bar's edge: a fullscreen game keeps the screen, the pointer at the edge
    // does not bring the bar (games park it at the edges all the time); Win opens Start, which brings the bar with it. Over a
    // fullscreen window that is no game (F11, a video) the pointer resting at the edge for half a second does (fs_peek)
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    let now = now_ms();
    let (mut any_fs, mut poll) = (false, i18n::style::autohide() || dock());
    for bar in bars::all() {
        let fs = fs_settled(&bar, fullscreen_now(&bar));
        // desktop in front: the bar leaves 2 s after the pointer does and comes back at the bottom edge (an open flyout keeps it)
        let (m, shown) = (bar.rect(), bar.visible());
        // the hot zone is a 6 dip strip at the edge; while the bar is out, the pointer over it keeps it there
        let (edge, outer) = (bar.dp(6.0), bar.outer());
        let over = bars::pointer_at_edge(m, i18n::style::side(), (pt.x, pt.y), if shown { outer } else { edge });
        let mut peek = bar.fs_peek.get();
        let was_out = peek.out();
        if fs {
            let ok = fs_peek::allowed(fs_wnd(bar.hwnd as isize) as HWND); // the window fullscreen on this monitor
            peek.step(now, ok, over, popup_open());
            // the dwell needs the pointer looked at while it lasts; over a game nothing is watched, as before
            poll |= ok;
        } else {
            peek.reset();
        }
        bar.fs_peek.set(peek);
        if peek.out() != was_out {
            redraw(bar.hwnd);
        }
        // what lets the bar leave: always, or (smart) only a window in its way, when the desktop in front is no reason to
        let hides = match i18n::style::autohide_mode() {
            i18n::style::AutoHide::Always => true,
            i18n::style::AutoHide::Smart => under_window(&bar),
            i18n::style::AutoHide::Off => desktop_now(&bar) || dock_covered(&bar),
        };
        if fs || !hides || popup_open() || menu_open() || over {
            bar.desk_t.set(now);
        }
        let desk = !fs && now.saturating_sub(bar.desk_t.get()) >= 2000;
        if bar.desk_hide.replace(desk) != desk {
            redraw(bar.hwnd);
        }
        if bar.fs.replace(fs) != fs {
            if fs {
                // what is open on this monitor's bar goes; what belongs to another bar stays
                if bars::opener().is_none_or(|h| h == bar.hwnd) {
                    fly::close_now();
                    ui::panel::close_now();
                }
                hide_tip(bar.hwnd);
                hide_preview();
            }
            redraw(bar.hwnd);
        }
        any_fs |= fs;
        // the 250 ms watch is only needed while the pointer decides (auto-hide, dock, desktop, bar away); otherwise
        // the foreground event, ABN_FULLSCREENAPP and the 1 s tick call this
        poll |= desktop_now(&bar) || bar.desk_hide.get() || FS_OFF.with_borrow(|off| off.contains_key(&(bar.hwnd as isize)));
    }
    FULLSCREEN.store(any_fs, Relaxed);
    island::fs_changed();
    if FS_POLL.replace(poll) != poll {
        if poll {
            SetTimer(main, 3, 250, None);
        } else {
            KillTimer(main, 3);
        }
    }
}

thread_local! {
    static FS_POLL: Cell<bool> = const { Cell::new(true) }; // timer 3 runs (set in main)
    static FS_WND: RefCell<HashMap<isize, isize>> = RefCell::new(HashMap::new()); // per bar: the window last seen fullscreen there
    static FS_OFF: RefCell<HashMap<isize, u64>> = RefCell::new(HashMap::new()); // per bar: when a fullscreen window was last missing, ms
}

/// A game switching into fullscreen leaves the screen without any foreground window for a moment, again and again until it
/// settles: the bar must not come back in that moment (it would land on top and knock the game out of fullscreen, which then
/// tries again, in a loop). So a bar returns only once fullscreen has been gone for 1.5 s without a break.
unsafe fn fs_settled(bar: &bars::BarCx, now_fs: bool) -> bool {
    let now = now_ms();
    FS_OFF.with_borrow_mut(|off| {
        if now_fs {
            off.remove(&(bar.hwnd as isize));
            return true;
        }
        if !bar.fs.get() {
            return false;
        }
        // Alt+Tab just picked another window than the one fullscreen here: the user left it, no game is switching (#269)
        if FS_LEFT.with_borrow(|l| left_recently(l.get(&(bar.hwnd as isize)).copied().unwrap_or(0), now)) {
            off.remove(&(bar.hwnd as isize));
            return false;
        }
        // the fullscreen window is gone, or it is the foreground window again with its frame (a video left fullscreen): no game
        // is switching, the bar need not wait (after upstream #269)
        let w = fs_wnd(bar.hwnd as isize) as HWND;
        // (none recorded yet: the normal wait)
        if !w.is_null() && fs_gone(back_state(bar, w)) {
            off.remove(&(bar.hwnd as isize));
            return false;
        }
        let since = *off.entry(bar.hwnd as isize).or_insert(now);
        if now.saturating_sub(since) < 1500 {
            return true;
        }
        off.remove(&(bar.hwnd as isize));
        false
    })
}

thread_local! {
    static FS_LEFT: RefCell<HashMap<isize, u64>> = RefCell::new(HashMap::new()); // per bar: when Alt+Tab last left its fullscreen window, ms
}

/// How long after Alt+Tab left a fullscreen window `fs_settled` gives up its wait for a switching game.
const LEFT_MS: u64 = 1500;

/// `left` (when Alt+Tab left the fullscreen window, 0 = never) is recent enough at `now` to skip the wait.
fn left_recently(left: u64, now: u64) -> bool {
    left != 0 && now.saturating_sub(left) < LEFT_MS
}

/// Alt+Tab switched to `target` (null: the desktop): every bar whose fullscreen window it is not was left by the user, so it comes
/// back without the settling wait. A bar whose fullscreen window stays in front on its monitor is not affected: `fs_settled` asks
/// whether it is still fullscreen first.
pub(crate) unsafe fn alt_tab_left(target: HWND) {
    let now = now_ms();
    for bar in bars::all() {
        let key = bar.hwnd as isize;
        if fs_wnd(key) != target as isize {
            FS_LEFT.with_borrow_mut(|l| l.insert(key, now));
        }
    }
}

fn fs_wnd(bar: isize) -> isize { FS_WND.with_borrow(|m| m.get(&bar).copied().unwrap_or(0)) }
fn fs_wnd_set(bar: isize, w: HWND) { FS_WND.with_borrow_mut(|m| { m.insert(bar, w as isize); }); }

/// What `fs_gone` needs to know about the window that was fullscreen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct FsWnd {
    pub foreground: bool,
    pub minimized: bool,
    pub caption: bool,
}

/// `foreground`: it is the window in front on the bar's monitor (the foreground may be on another monitor).
unsafe fn back_state(bar: &bars::BarCx, w: HWND) -> Option<FsWnd> {
    (IsWindow(w) != 0).then(|| FsWnd {
        foreground: front_on(bar) == w,
        minimized: IsIconic(w) != 0,
        caption: GetWindowLongW(w, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION,
    })
}

/// The 1.5 s wait of `fs_settled` is for a game switching in and out of fullscreen. It is over at once when the window that was
/// fullscreen no longer exists (None), or is the window in front again with its caption and not minimized: it left fullscreen.
pub(crate) fn fs_gone(w: Option<FsWnd>) -> bool {
    w.is_none_or(|w| w.foreground && !w.minimized && w.caption)
}

/// Smart auto-hide's rule (after upstream #465): a window of class `class` at `win` is in the way of the bar that rests at `bar`
/// on the monitor `mon` when it is maximized or reaches under the bar. The desktop never is (Explorer's, and rs-shell's: a file
/// manager window as big as the monitor that is not maximized), nor is a panel of ours or a screen clipper.
pub(crate) fn in_the_way(class: &str, zoomed: bool, win: RECT, bar: RECT, mon: RECT) -> bool {
    if matches!(class, "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "topbar_panel") || snip_overlay(class, "") {
        return false;
    }
    let desktop = class == "RustExplorer" && !zoomed && win.left <= mon.left && win.top <= mon.top && win.right >= mon.right && win.bottom >= mon.bottom;
    !desktop && (zoomed || (win.left < bar.right && win.right > bar.left && win.top < bar.bottom && win.bottom > bar.top))
}

/// Smart auto-hide: the window in front on `bar`'s monitor is in the bar's way.
unsafe fn under_window(bar: &bars::BarCx) -> bool {
    let w = front_on(bar);
    if w.is_null() || bars::of(w).is_some() || IsWindowVisible(w) == 0 || IsIconic(w) != 0 {
        return false;
    }
    let Some((x, y, bw, bh)) = bar.ui.borrow().as_ref().map(|b| b.placement().rest) else { return false };
    let mut cls = [0u16; 64];
    let n = GetClassNameW(w, cls.as_mut_ptr(), 64).max(0) as usize;
    let mut r: RECT = zeroed();
    GetWindowRect(w, &mut r);
    let (l, t, rr, b) = bar.mon.get().rect;
    in_the_way(&String::from_utf16_lossy(&cls[..n]), IsZoomed(w) != 0, r, RECT { left: x, top: y, right: x + bw, bottom: y + bh }, RECT { left: l, top: t, right: rr, bottom: b })
}

/// The dock is in the way of the window in front (one dragged down under it): it hides like over the
/// desktop and comes back when the pointer touches the bottom edge.
unsafe fn dock_covered(bar: &bars::BarCx) -> bool {
    if !dock() {
        return false;
    }
    let fg = GetForegroundWindow();
    // a maximized window never hides the dock (it could stay gone until the window was restored)
    if fg.is_null() || IsIconic(fg) != 0 || IsZoomed(fg) != 0 || bars::of(fg).is_some() || popup_open() {
        return false;
    }
    let mut r: RECT = zeroed();
    GetWindowRect(fg, &mut r);
    let Some((x, y, w, h)) = bar.ui.borrow().as_ref().map(|b| b.placement().rest) else { return false };
    r.bottom > y && r.top < y + h && r.right > x && r.left < x + w
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_snipping_overlay_is_not_a_fullscreen_window() {
        use super::snip_overlay;
        assert!(snip_overlay("topbar_snip", ""));
        assert!(snip_overlay("topbar_snip_frame", ""));
        assert!(snip_overlay("WinRustClip", ""));
        assert!(snip_overlay("", r"C:\Program Files\WindowsApps\Microsoft.ScreenSketch_11.0_x64\SnippingTool\SnippingTool.exe"));
        assert!(snip_overlay("", r"c:\windows\systemapps\microsoftwindows.client.cbs_cw5n1h2txyewy\screenclippinghost.exe"));
        assert!(!snip_overlay("UnityWndClass", r"C:\Games\game.exe"));
        assert!(!snip_overlay("", r"C:\Tools\notsnippingtool.exe"), "the whole name, not its end");
    }

    #[test]
    fn alt_tab_away_from_fullscreen_skips_the_wait_for_a_moment() {
        use super::{LEFT_MS, left_recently};
        assert!(!left_recently(0, 500), "never left");
        assert!(left_recently(10_000, 10_000));
        assert!(left_recently(10_000, 10_000 + LEFT_MS - 1));
        assert!(!left_recently(10_000, 10_000 + LEFT_MS), "over: a game switching later gets its wait again");
    }

    #[test]
    fn the_wait_ends_at_once_when_fullscreen_was_really_left() {
        use super::{FsWnd, fs_gone};
        let w = |foreground, minimized, caption| Some(FsWnd { foreground, minimized, caption });
        assert!(fs_gone(None), "the window was destroyed");
        assert!(fs_gone(w(true, false, true)), "a video back with its frame");
        assert!(!fs_gone(w(true, false, false)), "no caption: a game still switching");
        assert!(!fs_gone(w(false, false, true)), "another window is in front: the short gap of a switch");
        assert!(!fs_gone(w(true, true, true)), "minimized: a game on its way back (Alt+Tab)");
    }

    #[test]
    fn smart_auto_hide_leaves_only_for_a_window_in_the_bars_way() {
        use super::{RECT, in_the_way};
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let (bar, mon) = (r(0, 1026, 1920, 1080), r(0, 0, 1920, 1080));
        assert!(in_the_way("Notepad", true, r(-8, -8, 1928, 1088), bar, mon), "maximized");
        assert!(in_the_way("Notepad", false, r(100, 600, 700, 1050), bar, mon), "reaches under the bar");
        assert!(!in_the_way("Notepad", false, r(100, 100, 700, 900), bar, mon), "clear of the bar");
        assert!(!in_the_way("Notepad", false, r(2000, 600, 2600, 1080), bar, mon), "beside it, on the next monitor");
        // the desktop is never in the way: Explorer's, and rs-shell's, which is a file manager window as big as the monitor
        for class in ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"] {
            assert!(!in_the_way(class, false, mon, bar, mon), "{class}");
        }
        assert!(!in_the_way("RustExplorer", false, mon, bar, mon), "rs-shell's desktop");
        assert!(in_the_way("RustExplorer", true, r(-8, -8, 1928, 1088), bar, mon), "a maximized file manager");
        assert!(in_the_way("RustExplorer", false, r(100, 600, 700, 1050), bar, mon), "a file manager window under the bar");
        // ours: a panel over the bar, the snipping overlay
        assert!(!in_the_way("topbar_panel", false, r(12, 200, 404, 1070), bar, mon));
        assert!(!in_the_way("topbar_snip", false, mon, bar, mon) && !in_the_way("WinRustClip", false, mon, bar, mon));
        // a bar at the left edge: only what reaches into its column
        let left = r(0, 0, 54, 1080);
        assert!(in_the_way("Notepad", false, r(40, 100, 700, 900), left, mon) && !in_the_way("Notepad", false, r(60, 100, 700, 900), left, mon));
    }

    #[test]
    fn borderless_games_count_as_fullscreen() {
        use super::{RECT, covers_monitor};
        let m = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        assert!(covers_monitor(m, m, false, false)); // plain borderless / exclusive fullscreen
        assert!(covers_monitor(m, m, true, false)); // borderless window that kept its caption style
        // Minecraft (SDL_app): caption style, not maximized, sized one pixel past the monitor — still fullscreen
        assert!(covers_monitor(RECT { left: 0, top: 0, right: 1921, bottom: 1080 }, m, true, false));
        assert!(!covers_monitor(RECT { left: -8, top: -8, right: 1928, bottom: 1088 }, m, true, true)); // framed maximized window (#88)
        assert!(!covers_monitor(m, m, true, true)); // a maximized window is never a game
        assert!(!covers_monitor(RECT { left: 0, top: 0, right: 1920, bottom: 1032 }, m, false, false)); // leaves the bar's strip
        // a framed window with a maximized window's size that is not maximized (Brave, seen live): its resize borders hang past
        // the edges, so it is no game and the bar must stay
        assert!(!covers_monitor(RECT { left: -8, top: -8, right: 1928, bottom: 1088 }, m, true, false));
        let qhd = RECT { left: 0, top: 0, right: 2560, bottom: 1440 };
        assert!(!covers_monitor(RECT { left: -8, top: -8, right: 2568, bottom: 1448 }, qhd, true, false));
        // the same rectangle without a caption is a borderless window drawn past the edges: still fullscreen
        assert!(covers_monitor(RECT { left: -8, top: -8, right: 1928, bottom: 1088 }, m, false, false));
    }
}
