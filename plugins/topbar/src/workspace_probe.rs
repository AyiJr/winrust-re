//! Where `rcNormalPosition` (workspace coordinates) sits against the screen, on every monitor, with a window of the probe's OWN that
//! is never shown: `cargo test --release --offline -p topbar workspace_probe -- --ignored --nocapture`. The window (a STATIC control
//! made as a top-level, no WS_VISIBLE) is moved to known screen positions on each monitor with SetWindowPos (a hidden window
//! moves without being seen), and GetWindowPlacement is read back; nothing else is enumerated or touched, no input is sent.
//! What it showed on the owner's two monitors (primary with a 48 px top bar, the second beside it) is in `appbar::placement_offset`.
use super::desks_probe::wide;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

unsafe extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> i32 {
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(m, &mut mi) != 0 {
        (*(lp as *mut Vec<MONITORINFO>)).push(mi);
    }
    1
}

#[test]
#[ignore]
fn workspace_probe() {
    unsafe {
        let mut mons: Vec<MONITORINFO> = vec![];
        EnumDisplayMonitors(null_mut(), null(), Some(collect), &mut mons as *mut _ as LPARAM);
        let w = CreateWindowExW(0, wide("STATIC").as_ptr(), wide("workspace probe").as_ptr(), WS_OVERLAPPEDWINDOW, 0, 0, 400, 300, null_mut(), null_mut(), null_mut(), null());
        assert!(!w.is_null());
        assert_eq!(IsWindowVisible(w), 0, "the probe window must stay hidden");
        for (i, mi) in mons.iter().enumerate() {
            let (m, work) = (mi.rcMonitor, mi.rcWork);
            // inside the work area, so that no clamping by the system is in the way
            let (x, y) = (work.left + 120, work.top + 90);
            SetWindowPos(w, null_mut(), x, y, 400, 300, SWP_NOZORDER | SWP_NOACTIVATE);
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(w, &mut r);
            let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
            wp.length = size_of::<WINDOWPLACEMENT>() as u32;
            GetWindowPlacement(w, &mut wp);
            let n = wp.rcNormalPosition;
            println!(
                "monitor {i}{}: rect ({},{} {},{}) work ({},{} {},{})  window at ({},{}) -> placement ({},{}) : offset (screen - placement) = ({}, {})",
                if mi.dwFlags & 1 != 0 { " (primary)" } else { "" },
                m.left, m.top, m.right, m.bottom, work.left, work.top, work.right, work.bottom, r.left, r.top, n.left, n.top, r.left - n.left, r.top - n.top
            );
        }
        DestroyWindow(w);
        // what the bar itself uses (appbar::placement_offset measures the same way, once per layout)
        let prim = mons.iter().find(|m| m.dwFlags & 1 != 0).expect("a primary monitor");
        for (i, mi) in mons.iter().enumerate() {
            println!("monitor {i}: placement_offset = {:?}", super::appbar::placement_offset(mi.rcWork, prim));
        }
    }
}
