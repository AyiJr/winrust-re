//! Measurements for fullscreen games on the bar's own desktops (run by hand, on a desktop of the probe's own, never the user's
//! windows): `cargo test --release --offline -p topbar desks_probe_games::games -- --exact --ignored --nocapture`.
//!
//! The host makes three stand-ins of a borderless fullscreen game at the primary monitor's rectangle, the way games make them:
//! a plain WS_POPUP (SDL's fullscreen-desktop style), a window that keeps its caption style but has no frame (WM_NCCALCSIZE: SDL's
//! and GLFW's borderless windows, Source 2), and a maximized WS_POPUP. Each one's rectangle, styles, state, DWM frame and what
//! the bar's fullscreen check (`covers_monitor`) says are compared before and after every way the bar's desktops touch a window.
use super::desks_probe::{dir, on_probe_desktop_with, wait_until, wide};
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::DwmGetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::Sleep;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

unsafe extern "system" fn game_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // a borderless window that keeps its caption style: no frame at all, the client area is the whole window
    if m == WM_NCCALCSIZE && w != 0 && GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION {
        return 0;
    }
    DefWindowProcW(h, m, w, l)
}

unsafe fn primary() -> RECT {
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromWindow(null_mut(), MONITOR_DEFAULTTOPRIMARY), &mut mi);
    mi.rcMonitor
}

/// The host of the game stand-ins (started by `games` on the probe desktop; nothing unless a measurement runs).
#[test]
#[ignore]
fn host_games() {
    let d = dir();
    if !d.join("run").exists() {
        return;
    }
    unsafe {
        let cls = wide("SDL_app");
        let wc = WNDCLASSW { lpfnWndProc: Some(game_proc), hInstance: GetModuleHandleW(null()), lpszClassName: cls.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&wc);
        let m = primary();
        let make = |title: &str, style: u32| CreateWindowExW(0, cls.as_ptr(), wide(title).as_ptr(), style, m.left, m.top, m.right - m.left, m.bottom - m.top, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        let popup = make("game popup", WS_POPUP | WS_VISIBLE);
        let captioned = make("game captioned", WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_VISIBLE);
        SetWindowPos(captioned, null_mut(), m.left, m.top, m.right - m.left, m.bottom - m.top, SWP_NOZORDER | SWP_FRAMECHANGED);
        let maxed = make("game popup maximized", WS_POPUP | WS_VISIBLE);
        ShowWindow(maxed, SW_MAXIMIZE);
        let text = format!("popup {}\ncaptioned {}\nmaximized {}\n", popup as isize, captioned as isize, maxed as isize);
        let _ = std::fs::write(d.join("host.tmp"), text);
        let _ = std::fs::rename(d.join("host.tmp"), d.join("host.txt"));
        SetTimer(null_mut(), 0, 100, None);
        let mut msg: MSG = std::mem::zeroed();
        let start = std::time::Instant::now();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_TIMER && (!d.join("run").exists() || start.elapsed() > Duration::from_secs(90)) {
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// What the bar can see of a window: its rectangle, styles, maximized and minimized state, DWM's frame, and whether the bar's
/// fullscreen check takes it for fullscreen.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
struct State {
    rect: (i32, i32, i32, i32),
    style: u32,
    ex: u32,
    zoomed: bool,
    iconic: bool,
    dwm: (i32, i32, i32, i32),
    fullscreen: bool,
}

/// The rectangle a minimized window comes back to.
unsafe fn placement_rect(h: HWND) -> (i32, i32, i32, i32) {
    let mut p: WINDOWPLACEMENT = std::mem::zeroed();
    p.length = size_of::<WINDOWPLACEMENT>() as u32;
    GetWindowPlacement(h, &mut p);
    let r = p.rcNormalPosition;
    (r.left, r.top, r.right, r.bottom)
}

unsafe fn state(h: HWND) -> State {
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(h, &mut r);
    let mut f: RECT = std::mem::zeroed();
    DwmGetWindowAttribute(h, 9, (&raw mut f).cast(), size_of::<RECT>() as u32); // DWMWA_EXTENDED_FRAME_BOUNDS
    let style = GetWindowLongW(h, GWL_STYLE) as u32;
    let zoomed = IsZoomed(h) != 0;
    State {
        rect: (r.left, r.top, r.right, r.bottom),
        style,
        ex: GetWindowLongW(h, GWL_EXSTYLE) as u32,
        zoomed,
        iconic: IsIconic(h) != 0,
        dwm: (f.left, f.top, f.right, f.bottom),
        fullscreen: crate::covers_monitor(r, primary(), style & WS_CAPTION == WS_CAPTION, zoomed),
    }
}

/// The push on the probe's desktop: the cover and its animation can be made there; the screen's picture cannot (Desktop
/// Duplication only reads the desktop the user sees), so the switch must happen at once, with nothing left behind.
#[test]
#[ignore]
fn push() {
    let scratch = std::env::temp_dir().join("winrust-desks-push");
    let _ = std::fs::create_dir_all(&scratch);
    // SAFETY: set before any other thread of this test reads them; the test runs on its own (`--exact`).
    unsafe {
        std::env::set_var("APPDATA", &scratch);
        std::env::set_var("LOCALAPPDATA", &scratch);
    }
    on_probe_desktop_with("desks_probe_games::host_games", |wins| unsafe {
        let (dev_ms, ms, made) = crate::desks_slide::cover_alone(primary());
        println!("push: the devices, made once at the bar's start: {dev_ms:.1} ms; a cover over the primary monitor with two pictures and the slide committed: {ms:.1} ms, made {made}");
        let (_, again, _) = crate::desks_slide::cover_alone(primary());
        println!("push: the next cover: {again:.1} ms");
        assert!(made);
        crate::EXPLORER_UP.store(false, std::sync::atomic::Ordering::Relaxed);
        crate::desks_win::sync();
        crate::desks_win::with(|m| m.create());
        let t = std::time::Instant::now();
        let pushed = crate::desks_slide::begin(0, 1, false);
        println!("push: on a desktop the user does not see: pushing {pushed} after {:.1} ms (no picture: the switch is at once)", t.elapsed().as_secs_f32() * 1000.0);
        assert!(!pushed);
        // the switch still happens, at once (the games, which fill the monitor, are parked as before)
        assert!(crate::desks_win::switch(1));
        Sleep(200);
        let covers = {
            let c = wide("topbar_desk_push");
            !FindWindowW(c.as_ptr(), null()).is_null()
        };
        println!("push: switched at once: the games parked {}, a cover left behind {covers}", wins.iter().all(|w| IsIconic(w.1 as HWND) != 0));
        assert!(!covers);
        crate::desks_win::show_everything();
    });
    let _ = std::fs::remove_dir_all(&scratch);
}

#[test]
#[ignore]
fn games() {
    let scratch = std::env::temp_dir().join("winrust-desks-games");
    let _ = std::fs::remove_dir_all(&scratch);
    let _ = std::fs::create_dir_all(&scratch);
    // SAFETY: set before any other thread of this test reads them; the test runs on its own (`--exact`).
    unsafe {
        std::env::set_var("APPDATA", &scratch);
        std::env::set_var("LOCALAPPDATA", &scratch);
    }
    on_probe_desktop_with("desks_probe_games::host_games", |wins| unsafe { measure(wins) });
    let _ = std::fs::remove_dir_all(&scratch);
}

unsafe fn measure(wins: &[(String, isize)]) {
    use crate::desks_win;
    let games: Vec<(String, HWND)> = wins.iter().map(|w| (w.0.clone(), w.1 as HWND)).collect();
    let settle = || Sleep(200);
    let report = |step: &str, before: &[State]| {
        for ((name, h), b) in games.iter().zip(before) {
            let now = state(*h);
            let same = now.rect == b.rect && now.style == b.style && now.ex == b.ex && now.zoomed == b.zoomed && now.dwm == b.dwm;
            println!("games: {step:<34} {name:<10} {}", if same && !now.iconic { "unchanged".to_string() } else { format!("{now:?}") });
        }
    };
    let first: Vec<State> = games.iter().map(|g| state(g.1)).collect();
    for ((name, _), s) in games.iter().zip(&first) {
        println!("games: at start {name:<10} {s:?}");
    }
    // hidden and shown again, as a desktop's windows are
    for (_, h) in &games {
        ShowWindowAsync(*h, SW_HIDE);
    }
    wait_until(Duration::from_secs(2), || games.iter().all(|g| IsWindowVisible(g.1) == 0));
    for (_, h) in &games {
        ShowWindowAsync(*h, SW_SHOWNA);
    }
    settle();
    report("SW_HIDE, then SW_SHOWNA", &first);
    // minimized and restored without activation, as a parked window is
    for (_, h) in &games {
        ShowWindowAsync(*h, SW_SHOWMINNOACTIVE);
    }
    wait_until(Duration::from_secs(2), || games.iter().all(|g| IsIconic(g.1) != 0));
    for (_, h) in &games {
        ShowWindowAsync(*h, SW_SHOWNOACTIVATE);
    }
    settle();
    report("SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE", &first);
    // the bar's own paths: the window card dropped on another desktop's tile in Task view (`Pick::MoveTo` -> `vdesk::move_window`)
    crate::EXPLORER_UP.store(false, std::sync::atomic::Ordering::Relaxed);
    desks_win::sync();
    desks_win::with(|m| m.create());
    let how = |h: HWND| desks_win::with(|m| m.wins.iter().find(|w| w.id.hwnd == h as isize).map(|w| (w.hidden.is_some(), w.parked)));
    let listed = |w: HWND| {
        let mut v: Vec<HWND> = Vec::new();
        EnumWindows(Some(crate::collect), &mut v as *mut _ as LPARAM);
        v.contains(&w)
    };
    let popup = games[0].1;
    assert!(crate::vdesk::move_window(popup, 1));
    settle();
    let s = state(popup);
    println!("games: dropped on desktop 2 in Task view: parked (minimized) {} not hidden {} (off the screen, parked) {:?}, in the bar's lists {}, rect kept {}", s.iconic, IsWindowVisible(popup) != 0, how(popup), listed(popup), placement_rect(popup) == first[0].rect);
    assert!(s.iconic && IsWindowVisible(popup) != 0 && !listed(popup), "parked, never hidden");
    // going there: the game is the window to get the focus; it waits minimized for the activation that restores it in one step
    assert!(desks_win::switch(1));
    settle();
    println!("games: went to its desktop: waiting for the focus {} (still minimized {})", desks_win::focus_target().is_some_and(|w| w.hwnd == popup as isize), IsIconic(popup));
    assert!(desks_win::focus_target().is_some_and(|w| w.hwnd == popup as isize) && IsIconic(popup) != 0);
    // what the bar's `bring` does then restores it (here without activating it: the probe never gives the focus)
    ShowWindowAsync(popup, SW_SHOWNOACTIVATE);
    settle();
    desks_win::refit_for_test();
    report("restored on its desktop", &first);
    // the other two were left on desktop 1, which they fill: parked too, not hidden
    println!("games: left on desktop 1: captioned parked {}, maximized parked {}", IsIconic(games[1].1), IsIconic(games[2].1));
    assert!(IsIconic(games[1].1) != 0 && IsIconic(games[2].1) != 0);
    // a game that comes back windowed (as the one in the report did) gets exactly its rectangle again
    assert!(desks_win::switch(0));
    settle();
    let back = games.iter().find(|g| desks_win::focus_target().is_some_and(|w| w.hwnd == g.1 as isize)).map(|g| g.1);
    for (_, h) in &games[1..] {
        if Some(*h) == back {
            ShowWindowAsync(*h, SW_SHOWNOACTIVATE);
        }
    }
    settle();
    let m = primary();
    SetWindowPos(games[1].1, null_mut(), m.left + 4, m.top + 30, m.right - m.left - 8, m.bottom - m.top - 60, SWP_NOZORDER | SWP_NOACTIVATE);
    desks_win::refit_for_test();
    settle();
    report("back on desktop 1 (one came back windowed)", &first);
    // its desktop deleted, the bar restarted, everything shown: nothing changes
    assert!(desks_win::remove(1));
    settle();
    ShowWindowAsync(popup, SW_SHOWNOACTIVATE); // the focus step, if it was the one to get it
    settle();
    desks_win::refit_for_test();
    report("its desktop deleted", &first);
    desks_win::forget();
    desks_win::adopt_at_start();
    desks_win::show_everything();
    settle();
    report("restart, everything shown", &first);
    for (i, (name, h)) in games.iter().enumerate() {
        let s = state(*h);
        assert!(s.rect == first[i].rect && s.style == first[i].style && s.zoomed == first[i].zoomed && !s.iconic, "{name} changed: {s:?}");
    }
}
