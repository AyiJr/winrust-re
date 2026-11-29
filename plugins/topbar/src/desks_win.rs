//! topbar: the bar's own desktops on the screen (the rules are in `desks`, the record that keeps hidden windows from being lost
//! in `desks_safe`). Used only while Explorer is not running (`vdesk::own`); with Explorer, Windows' own desktops are shown.
//!
//! How a desktop's windows leave the screen was measured (`desks_probe`, on a desktop of its own that is never shown):
//! `ShowWindowAsync(SW_HIDE)` and `(SW_SHOWNA)`. They return at once (tens of microseconds) and never wait for the window's
//! thread: the synchronous ShowWindow blocked for the whole 3.8 s a test window's thread hung. A hidden window keeps its
//! minimized or maximized state, and windows shown back to front keep their z-order. DWM's cloak, what Explorer uses, is refused
//! for another process's windows (E_ACCESSDENIED); a window moved off screen stays in every window list, a maximized one stays
//! zoomed at -32000, and the app sees the move (and may save it as its place). Windows a process of higher integrity owns refuse
//! all three (UIPI, error 5): a bar without its elevated task cannot hide an elevated window, which then stays on every desktop.
//!
//! A Store app's frame (ApplicationFrameWindow: ApplicationFrameHost's window with the app's CoreWindow inside, Calculator, Photos,
//! WhatsApp...) is parked instead: minimized without being activated (`SW_SHOWMINNOACTIVE`) and restored the same way
//! (`SW_SHOWNOACTIVATE`, a maximized one comes back maximized; one the user had minimized stays so). Hiding one is what no tiling
//! window manager without cloaking does reliably (the frame and the app's window inside it belong to two processes, and the frame
//! host shows its frames again on its own); minimizing is what every app expects from the user. A parked frame is still in
//! Windows' lists, so the bar's buttons, Alt+Tab and Task view leave out the ones of other desktops (`elsewhere`).
//!
//! Left alone, on every desktop: the bar's own windows, the desktop (Progman / WorkerW, rust-explorer's rs-desktop), tool windows,
//! windows kept on top, windows whose app took them off the taskbar, cloaked ones (a Store app suspended in the background), and
//! windows that refuse. Owned windows (dialogs, palettes) go and come with their owner. Windows of other sessions are never seen
//! (EnumWindows lists this desktop's).
use super::*;
use crate::desks::{Model, Plan, Seen, WinId};

/// Timer on the bar: gives the focus to the window the desktop reached had last, once Windows shows it.
pub(crate) const FOCUS_TIMER: usize = 21;
/// Timer on the bar: Explorer has been running for a while (started for a Settings page and kept): what the bar hid comes back.
pub(crate) const EXPLORER_TIMER: usize = 22;

thread_local! {
    static MODEL: RefCell<Option<Model>> = const { RefCell::new(None) };
    /// Windows that refused to be hidden (a window of higher integrity): on every desktop from then on, like the topmost ones.
    static REFUSED: RefCell<Vec<WinId>> = const { RefCell::new(Vec::new()) };
    /// The window to give the focus to (None: the desktop) and how many more ticks to wait for it to be shown.
    static FOCUS: Cell<(Option<WinId>, u8)> = const { Cell::new((None, 0)) };
    /// Fullscreen windows (games, a video) the bar parked, with the rectangle each had: they come back to exactly that.
    static GAMES: RefCell<Vec<(isize, RECT)>> = const { RefCell::new(Vec::new()) };
    /// Games brought back whose rectangle is still to be checked (restoring is asynchronous), with the ticks left to wait.
    static REFIT: RefCell<Vec<(WinId, RECT, u8)>> = const { RefCell::new(Vec::new()) };
}

/// The classes of windows that are never moved between desktops.
const LEAVE: [&str; 6] = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Windows.UI.Core.CoreWindow", "Ghost"];

/// A Store app's frame (ApplicationFrameHost's, the app's own window inside it): taken off the screen by minimizing, not hiding.
const STORE_FRAME: &str = "ApplicationFrameWindow";

fn file() -> PathBuf {
    appdata_file("topbar-desktops.txt")
}

/// The model, read from its file the first time.
pub(crate) fn with<R>(f: impl FnOnce(&mut Model) -> R) -> R {
    MODEL.with_borrow_mut(|m| f(m.get_or_insert_with(|| Model::load(&std::fs::read_to_string(file()).unwrap_or_default()))))
}

fn save() {
    let text = with(|m| m.save());
    let _ = std::fs::write(file(), text);
}

/// When the process that owns `pid` started (a FILETIME), 0 where Windows will not say. Read afresh every time: a process id
/// is given out again once its process ends, and a stale start would make a window look like another.
unsafe fn born(pid: u32) -> u64 {
    use windows_sys::Win32::System::Threading::GetProcessTimes;
    let p = OpenProcess(0x1000, 0, pid); // PROCESS_QUERY_LIMITED_INFORMATION
    if p.is_null() {
        return 0;
    }
    let (mut c, mut e, mut k, mut u): (FILETIME, FILETIME, FILETIME, FILETIME) = (zeroed(), zeroed(), zeroed(), zeroed());
    let ok = GetProcessTimes(p, &mut c, &mut e, &mut k, &mut u);
    CloseHandle(p);
    if ok == 0 { 0 } else { u64::from(c.dwHighDateTime) << 32 | u64::from(c.dwLowDateTime) }
}

pub(crate) unsafe fn id_of(h: HWND) -> WinId {
    let mut pid = 0;
    let tid = GetWindowThreadProcessId(h, &mut pid);
    WinId { hwnd: h as isize, pid, tid, born: born(pid) }
}

/// The window is there and still belongs to the thread and process that had it: enough within one run of the bar, where a handle
/// is not given out again to the same thread.
unsafe fn alive(w: &WinId) -> bool {
    let h = w.hwnd as HWND;
    let mut pid = 0;
    IsWindow(h) != 0 && GetWindowThreadProcessId(h, &mut pid) == w.tid && pid == w.pid
}

/// The window is still the one that was hidden, also across runs of the bar and reboots (its process started at the same moment).
/// A start that one side could not read (a process this one may not open) is no reason to leave a hidden window hidden.
pub(crate) unsafe fn same(w: &WinId) -> bool {
    alive(w) && {
        let b = born(w.pid);
        b == w.born || b == 0 || w.born == 0
    }
}

unsafe fn class_of(h: HWND) -> String {
    let mut c = [0u16; 64];
    let n = GetClassNameW(h, c.as_mut_ptr(), 64).max(0) as usize;
    String::from_utf16_lossy(&c[..n])
}

/// A window that moves between desktops: one the bar would give a button (see `collect`), and not one of those left alone.
unsafe fn managed(h: HWND) -> bool {
    if IsWindowVisible(h) == 0 || !GetWindow(h, GW_OWNER).is_null() || GetWindowTextLengthW(h) == 0 {
        return false;
    }
    let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    if ex & WS_EX_TOPMOST != 0 || (ex & WS_EX_TOOLWINDOW != 0 && ex & WS_EX_APPWINDOW == 0) {
        return false;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    if pid == std::process::id() || SKIP.with_borrow(|s| s.contains(&h)) {
        return false;
    }
    let mut cloaked = 0u32;
    DwmGetWindowAttribute(h, 14, &mut cloaked as *mut _ as *mut _, 4); // DWMWA_CLOAKED
    if cloaked != 0 || LEAVE.contains(&class_of(h).as_str()) {
        return false;
    }
    !REFUSED.with_borrow(|r| r.iter().any(|w| w.hwnd == h as isize))
}

unsafe extern "system" fn all_windows(h: HWND, lp: LPARAM) -> i32 {
    (*(lp as *mut Vec<HWND>)).push(h);
    1
}

/// Every top-level window of this desktop, front to back.
unsafe fn top_level() -> Vec<HWND> {
    let mut v = Vec::new();
    EnumWindows(Some(all_windows), &mut v as *mut _ as LPARAM);
    v
}

/// Where a window is (a minimized one: where it comes back to), device pixels.
unsafe fn frame(h: HWND) -> (i32, i32, i32, i32) {
    if IsIconic(h) != 0 {
        let mut p: WINDOWPLACEMENT = zeroed();
        p.length = size_of::<WINDOWPLACEMENT>() as u32;
        if GetWindowPlacement(h, &mut p) != 0 {
            let r = p.rcNormalPosition;
            return (r.left, r.top, r.right, r.bottom);
        }
    }
    ui::live::frame_of(h as isize)
}

/// The managed windows on the screen, back to front. A window the model knows keeps its id (its process start is not read again).
unsafe fn on_screen_now() -> Vec<Seen> {
    let known: Vec<WinId> = with(|m| m.wins.iter().map(|w| w.id).collect());
    // a Store app's frame the bar parked (minimized) is still listed: it is off the screen as long as it stays minimized
    let parked: Vec<isize> = with(|m| m.wins.iter().filter(|w| w.hidden.is_some() && w.parked).map(|w| w.id.hwnd).collect());
    top_level()
        .into_iter()
        .rev()
        .filter(|&h| managed(h) && !(parked.contains(&(h as isize)) && IsIconic(h) != 0))
        .map(|h| {
            let mut pid = 0;
            let tid = GetWindowThreadProcessId(h, &mut pid);
            let id = known.iter().copied().find(|k| k.hwnd == h as isize && k.pid == pid && k.tid == tid).unwrap_or_else(|| id_of(h));
            Seen { id, frame: frame(h), iconic: IsIconic(h) != 0 }
        })
        .collect()
}

/// The model learns what is on the screen: new windows are on the current desktop, closed ones are forgotten. On every window
/// refresh of the bar, and before any change.
pub(crate) unsafe fn sync() {
    if !vdesk::own() {
        return;
    }
    let seen = on_screen_now();
    let now = now_ms();
    let before = with(|m| m.record());
    with(|m| m.seen(now, &seen, |w| unsafe { alive(w) }));
    // a hidden window that closed, or that its app showed again: the record follows
    if with(|m| m.record()) != before {
        record(&[]);
    }
}

/// Writes the record: what the bar has hidden now, where it belongs, and the windows the other desktops had in use; `extra`
/// (windows on their way back) are kept in it too until they are on the screen. False when it could not be written.
unsafe fn record(extra: &[(WinId, u32, isize, u8)]) -> bool {
    let mut wins: Vec<desks_safe::Entry> = with(|m| m.record()).into_iter().chain(extra.iter().copied()).map(|(id, desk, owner, how)| desks_safe::Entry { session: 0, id, desk, owner, how }).collect();
    wins.dedup_by_key(|e| e.id);
    desks_safe::write(&wins, &with(|m| m.focus_away()))
}

/// Brings a window back as the bar took it off the screen (`desks::HIDDEN` / `PARKED` / `PARKED_MIN`), without activating it: shown,
/// restored from the minimize that parked it (a maximized one maximized again), or left minimized as the user had it. Never waits for
/// the window's thread. False when Windows refused (`GetLastError` says why).
pub(crate) unsafe fn bring_back(w: WinId, how: u8) -> bool {
    let h = w.hwnd as HWND;
    match how {
        // only while it is still minimized: on a restored maximized window SW_SHOWNOACTIVATE would make it normal again
        crate::desks::PARKED => IsIconic(h) == 0 || ShowWindowAsync(h, SW_SHOWNOACTIVATE) != 0,
        crate::desks::PARKED_MIN => true,
        _ => ShowWindowAsync(h, SW_SHOWNA) != 0,
    }
}

/// Window `h` belongs to another of the bar's desktops while still in Windows' lists (a parked Store frame): the bar's buttons,
/// Alt+Tab and Task view leave it out.
pub(crate) fn elsewhere(h: HWND) -> bool {
    vdesk::own() && MODEL.with(|m| m.try_borrow().ok().is_some_and(|m| m.as_ref().is_some_and(|m| m.elsewhere(h as isize))))
}

/// The window in front changed: the current desktop remembers it.
pub(crate) fn focused(h: HWND) {
    if vdesk::own() && MODEL.with_borrow(Option::is_some) {
        with(|m| m.focused(h as isize));
    }
}

/// The windows on the screen that `owner` owns, directly or through another owned window, front to back.
unsafe fn owned_by(owner: HWND) -> Vec<HWND> {
    top_level()
        .into_iter()
        .filter(|&h| {
            if IsWindowVisible(h) == 0 {
                return false;
            }
            let mut o = GetWindow(h, GW_OWNER);
            for _ in 0..8 {
                if o.is_null() {
                    return false;
                }
                if o == owner {
                    return true;
                }
                o = GetWindow(o, GW_OWNER);
            }
            false
        })
        .collect()
}

/// Carries out a plan: the windows to hide are written down first (with the ones they own, and the ones about to be shown, so a
/// crash at any point leaves nothing out of the record), the windows to show come back back to front over the ones about to
/// go, then those go; a window that refuses stays on the screen and on the current desktop. The focus follows once Windows has
/// shown its window.
unsafe fn carry(plan: Plan) {
    let mut going: Vec<(WinId, Vec<HWND>)> = Vec::new();
    for &w in &plan.hide {
        let owned = owned_by(w.hwnd as HWND);
        with(|m| m.hid_owned(w, owned.iter().map(|&o| unsafe { id_of(o) }).collect()));
        going.push((w, owned));
    }
    // the windows coming back stay in the record until they are back (a bar that starts again shows them: their desktop is the
    // current one)
    let cur = with(|m| m.cur_id());
    let coming: Vec<(WinId, u32, isize, u8)> = plan
        .show
        .iter()
        .flat_map(|&w| {
            let how = with(|m| m.record_of(w));
            std::iter::once((w, cur, 0, how)).chain(with(|m| m.owned_of(w)).into_iter().map(move |o| (o, cur, w.hwnd, crate::desks::HIDDEN)))
        })
        .collect();
    let recorded = record(&coming);
    for &w in &plan.show {
        let owned = with(|m| m.take_owned(w));
        let how = with(|m| m.record_of(w));
        with(|m| m.unpark(w));
        if !same(&w) {
            continue;
        }
        let game = GAMES.with_borrow(|g| g.iter().find(|x| x.0 == w.hwnd).map(|x| x.1));
        if let Some(r) = game {
            REFIT.with_borrow_mut(|f| f.push((w, r, 25)));
        }
        // the game the desktop gives the focus to comes back in one step when it gets it (`focus_tick`: restored and activated
        // together, as Alt+Tab does; restored first and activated after, a game drops out of fullscreen, #197)
        if !(game.is_some() && plan.focus == Some(w) && how == crate::desks::PARKED) {
            bring_back(w, how);
        }
        for o in owned.iter().rev().filter(|o| unsafe { same(o) }) {
            ShowWindowAsync(o.hwnd as HWND, SW_SHOWNA);
        }
    }
    let mut stays = Vec::new();
    for (w, owned) in going {
        let h = w.hwnd as HWND;
        // a hung window would carry the hide out whenever it wakes, after the model has given up waiting for it: it stays
        if !recorded || IsHungAppWindow(h) != 0 {
            stays.push(w);
            continue;
        }
        // a Store app's frame is parked: minimized without being activated (one minimized already needs nothing); so is a window
        // that fills its monitor (a borderless or exclusive fullscreen game, a video): hiding is nothing a game knows from Windows,
        // and one came back from it windowed, framed and short of the screen's edge; minimizing is what Win+D does to games
        let game = fills_monitor(h);
        if game {
            let mut r: RECT = zeroed();
            GetWindowRect(h, &mut r);
            GAMES.with_borrow_mut(|g| {
                g.retain(|x| x.0 != h as isize);
                g.push((h as isize, r));
            });
        }
        let store = game || class_of(h) == STORE_FRAME;
        let taken = if store && IsIconic(h) != 0 { 1 } else { ShowWindowAsync(h, if store { SW_SHOWMINNOACTIVE } else { SW_HIDE }) };
        if taken == 0 {
            if GetLastError() == ERROR_ACCESS_DENIED {
                REFUSED.with_borrow_mut(|r| r.push(w));
            }
            stays.push(w);
            continue;
        }
        if store {
            with(|m| m.park(w));
        }
        for o in owned {
            ShowWindowAsync(o, SW_HIDE);
        }
    }
    with(|m| m.not_hidden(&stays));
    record(&[]);
    FOCUS.set((plan.focus, 15));
    SetTimer(BAR.load(Relaxed) as HWND, FOCUS_TIMER, 20, None);
}

/// `FOCUS_TIMER`: the window the desktop had in use gets the focus once it is on the screen again (the show is asynchronous);
/// a desktop with nothing to give it to gives it to the desktop window, so typing does not go to a window that has just left.
pub(crate) unsafe fn focus_tick(bar: HWND) {
    refit_games();
    let (target, left) = FOCUS.get();
    if left == 0 {
        // the focus was given: the timer only runs on while games are still to be checked
        if REFIT.with_borrow(Vec::is_empty) {
            KillTimer(bar, FOCUS_TIMER);
        }
        return;
    }
    // a parked game that is to have the focus is still minimized: the activation itself brings it back
    let revive = target.is_some_and(|w| unsafe { IsIconic(w.hwnd as HWND) != 0 && GAMES.with_borrow(|g| g.iter().any(|x| x.0 == w.hwnd)) });
    let ready = revive || target.is_none_or(|w| unsafe { IsWindowVisible(w.hwnd as HWND) != 0 && IsIconic(w.hwnd as HWND) == 0 });
    if !ready && left > 1 {
        FOCUS.set((target, left - 1));
        return;
    }
    FOCUS.set((None, 0));
    match target.filter(|w| unsafe { alive(w) && IsWindowVisible(w.hwnd as HWND) != 0 }) {
        Some(w) if revive => crate::bring(w.hwnd as HWND),
        Some(w) => force_fg(w.hwnd as HWND),
        None => {
            let desk = GetShellWindow();
            if !desk.is_null() {
                force_fg(desk);
            }
        }
    }
}

/// The window fills its monitor the way the bar's fullscreen check sees it (`covers_monitor`: a borderless game, an F11 video), or
/// it is the window in front while Windows reports a Direct3D game in exclusive fullscreen.
unsafe fn fills_monitor(h: HWND) -> bool {
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    let mut r: RECT = zeroed();
    if IsIconic(h) != 0 || GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 || GetWindowRect(h, &mut r) == 0 {
        return false;
    }
    let caption = GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION;
    if crate::covers_monitor(r, mi.rcMonitor, caption, IsZoomed(h) != 0) {
        return true;
    }
    let mut quns = 0;
    h == GetForegroundWindow() && SHQueryUserNotificationState(&mut quns) >= 0 && quns == QUNS_RUNNING_D3D_FULL_SCREEN
}

/// The games brought back are checked once they are restored: one that came back with another rectangle (windowed) gets exactly
/// its own again. Posted to the game's thread, never waited for.
unsafe fn refit_games() {
    REFIT.with_borrow_mut(|list| {
        list.retain_mut(|(w, r, tries)| {
            let h = w.hwnd as HWND;
            if IsWindow(h) == 0 || *tries == 0 {
                return false;
            }
            *tries -= 1;
            if IsIconic(h) != 0 || IsWindowVisible(h) == 0 {
                return true; // not back yet
            }
            let mut now: RECT = zeroed();
            GetWindowRect(h, &mut now);
            if (now.left, now.top, now.right, now.bottom) != (r.left, r.top, r.right, r.bottom) {
                SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
            }
            false
        });
    });
}

/// For the live check on the probe's desktop: the window waiting for the focus, and the check of games brought back (the focus
/// itself is never given there: it may press Alt, which would reach the user's own desktop).
#[cfg(test)]
pub(crate) fn focus_target() -> Option<WinId> {
    FOCUS.get().0
}
#[cfg(test)]
pub(crate) unsafe fn refit_for_test() {
    refit_games();
}

/// The window the desktop just gone to gives the focus to fills its monitor (a game): no name over it.
unsafe fn game_in_front(focus: Option<WinId>) -> bool {
    focus.is_some_and(|w| GAMES.with_borrow(|g| g.iter().any(|x| x.0 == w.hwnd)) || fills_monitor(w.hwnd as HWND))
}

/// What a change did: the file of desktops is written, the buttons are looked at again.
unsafe fn changed() {
    save();
    refresh_windows();
    bars::invalidate_all();
}

/// The name of desktop `i` as it is shown.
fn name_of(m: &Model, i: usize) -> String {
    m.desks.get(i).map_or_else(String::new, |d| if d.name.is_empty() { vdesk::default_name(i + 1) } else { d.name.clone() })
}

/// The desktop's name stands over the bar for a moment: the switch is otherwise only the windows changing.
unsafe fn announce_desk() {
    let text = with(|m| name_of(m, m.cur));
    if let Some(a) = anchor_main(NONE) {
        ui::toast::show(&text, a.side, a.bar, (a.origin.0, a.origin.1, a.screen.0, a.screen.1));
    }
}

/// Goes to desktop `to`.
pub(crate) unsafe fn switch(to: usize) -> bool {
    sync();
    go_to(to)
}

/// [`switch`] once the model knows what is on the screen.
unsafe fn go_to(to: usize) -> bool {
    let from = with(|m| m.cur);
    let Some(plan) = with(|m| m.switch(to, now_ms())) else { return false };
    let quiet = game_in_front(plan.focus);
    // the push: the screen's picture covers the monitors while the windows are switched underneath (none with a game on either
    // desktop: a cover over a fullscreen game knocks it out of fullscreen)
    let game = quiet || plan.hide.iter().any(|w| unsafe { fills_monitor(w.hwnd as HWND) }) || plan.show.iter().any(|w| GAMES.with_borrow(|g| g.iter().any(|x| x.0 == w.hwnd)));
    let pushing = desks_slide::begin(from, to, game);
    let shown: Vec<HWND> = plan.show.iter().map(|w| w.hwnd as HWND).collect();
    carry(plan);
    changed();
    desks_wall::apply(); // the desktop window draws this desktop's picture
    // the desktop's name, once the push is over; not over a game: a window over it would knock it out of fullscreen
    let name = move || {
        if !quiet {
            // SAFETY: the bar's own toast window.
            unsafe { announce_desk() };
        }
    };
    if pushing {
        desks_slide::run(&shown, Box::new(name));
    } else {
        name();
    }
    true
}

/// One desktop to the left (-1) or right (+1); none past the ends, as Windows does.
pub(crate) unsafe fn step(dir: i32) -> bool {
    let (cur, n) = with(|m| (m.cur as i32, m.desks.len() as i32));
    let to = cur + dir;
    (0..n).contains(&to) && switch(to as usize)
}

/// A new desktop, and the user is taken to it (Win+Ctrl+D, "New desktop").
pub(crate) unsafe fn create_and_go() -> bool {
    let Some(i) = with(Model::create) else { return false };
    save();
    switch(i)
}

/// Deletes desktop `i`; its windows go to its neighbour.
pub(crate) unsafe fn remove(i: usize) -> bool {
    sync();
    let was = with(|m| m.cur);
    let Some(plan) = with(|m| m.delete(i, now_ms())) else { return false };
    carry(plan);
    changed();
    if was == i {
        desks_wall::apply();
        announce_desk();
    }
    true
}

/// Puts window `w` on desktop `to` (Task view's drag, the app button's menu).
pub(crate) unsafe fn move_window(w: HWND, to: usize) -> bool {
    sync();
    let Some(plan) = with(|m| m.move_to(w as isize, to, now_ms())) else { return false };
    carry(plan);
    changed();
    true
}

/// Gives desktop `i` a name; the default name (or nothing) keeps it unnamed, so it follows its place and the language.
pub(crate) unsafe fn rename(i: usize, name: &str) -> bool {
    let name = name.trim();
    let default = vdesk::default_name(i + 1);
    let ok = with(|m| m.rename(i, if name == default { "" } else { name }));
    if ok {
        save();
    }
    ok
}

/// Gives desktop `id` its own picture ("" for the main background) and keeps it in the file.
pub(crate) fn set_wallpaper(id: u32, path: &str) -> bool {
    let ok = with(|m| m.set_wallpaper(id, path));
    if ok {
        save();
    }
    ok
}

/// Moves desktop `from` to the place of `to`; the current one stays current.
pub(crate) unsafe fn reorder(from: usize, to: usize) -> bool {
    let ok = with(|m| m.reorder(from, to));
    if ok {
        save();
    }
    ok
}

/// Puts window `w` on a new desktop (dropped on Task view's "New desktop"); the user stays where they are.
pub(crate) unsafe fn move_to_new(w: HWND) -> bool {
    let Some(i) = with(Model::create) else { return false };
    move_window(w, i) || {
        save();
        bars::invalidate_all();
        true
    }
}

/// Win+Ctrl+Shift+Left/Right: the window in front goes to the next desktop that way, and the user with it (it stays on the screen
/// the whole time and keeps the focus).
unsafe fn take_along(dir: i32) -> bool {
    take_along_window(GetForegroundWindow(), dir)
}

/// [`take_along`] for window `fg`.
pub(crate) unsafe fn take_along_window(fg: HWND, dir: i32) -> bool {
    sync();
    let (cur, n) = with(|m| (m.cur as i32, m.desks.len() as i32));
    let to = cur + dir;
    if !(0..n).contains(&to) {
        return false;
    }
    let id = with(|m| m.carry_along(fg as isize, to as usize));
    // not `switch`: its look at the screen would see the window on the screen and bring it back to the desktop being left
    if !go_to(to as usize) {
        return false;
    }
    if id.is_some() {
        with(|m| m.focused(fg as isize));
        FOCUS.set((id, 15));
    }
    true
}

/// The keyboard's desktop keys, posted by the hook (only while Explorer is not running; it has its own then).
pub(crate) const KEY_LEFT: WPARAM = 0;
pub(crate) const KEY_RIGHT: WPARAM = 1;
pub(crate) const KEY_NEW: WPARAM = 2;
pub(crate) const KEY_CLOSE: WPARAM = 3;
pub(crate) const KEY_TAKE_LEFT: WPARAM = 4;
pub(crate) const KEY_TAKE_RIGHT: WPARAM = 5;

/// A fullscreen window (a game, a video) is in front: the desktop keys do nothing, a game must not lose its screen to them.
unsafe fn fullscreen_in_front() -> bool {
    let fg = GetForegroundWindow();
    if fg.is_null() || GetWindowLongW(fg, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION {
        return false;
    }
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    let mut r: RECT = zeroed();
    GetMonitorInfoW(MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST), &mut mi) != 0
        && GetWindowRect(fg, &mut r) != 0
        && r.left <= mi.rcMonitor.left
        && r.top <= mi.rcMonitor.top
        && r.right >= mi.rcMonitor.right
        && r.bottom >= mi.rcMonitor.bottom
}

/// `DESK_KEY` from the keyboard hook.
pub(crate) unsafe fn key(wp: WPARAM) {
    if !vdesk::own() || fullscreen_in_front() {
        return;
    }
    let _ = match wp {
        KEY_LEFT => step(-1),
        KEY_RIGHT => step(1),
        KEY_NEW => create_and_go(),
        KEY_CLOSE => remove(with(|m| m.cur)),
        KEY_TAKE_LEFT => take_along(-1),
        KEY_TAKE_RIGHT => take_along(1),
        _ => false,
    };
}

/// The bar starts: the windows a bar before it hid go back onto their desktops, still hidden, and each desktop gets back the
/// window it had in use (see `desks_safe::adopt`); what cannot be placed for sure is shown. With Explorer running, Windows' own
/// desktops are in use: everything is shown.
pub(crate) unsafe fn adopt_at_start() {
    if !find_other("Shell_TrayWnd").is_null() {
        desks_safe::restore_all();
        return;
    }
    let r = desks_safe::read();
    if r.wins.is_empty() {
        return;
    }
    let (desks, cur) = with(|m| (m.desks.iter().map(|d| d.id).collect::<Vec<_>>(), m.cur_id()));
    let a = desks_safe::adopt(&r, desks_safe::session(), &desks, cur, |w| unsafe { same(w) });
    let now = now_ms();
    for (w, desk, owned, how) in a.keep {
        let h = w.hwnd as HWND;
        // shown meanwhile (by its app, or by hand): it is on the screen, so on the current desktop, as the next look will find; a
        // parked frame is off the screen while it is minimized
        let off = if how == crate::desks::HIDDEN { IsWindowVisible(h) == 0 } else { IsIconic(h) != 0 };
        if off {
            with(|m| m.adopt(w, desk, frame(h), how, owned, now));
        }
    }
    for (w, how) in a.show {
        bring_back(w, how);
    }
    for (desk, w) in a.focus {
        with(|m| m.remember_focus(desk, w));
    }
    record(&[]);
}

/// The bar's process ends (for the live check on the probe's desktop): what it knew of the windows is gone, the files stay.
#[cfg(test)]
pub(crate) fn forget() {
    MODEL.set(None);
    REFUSED.with_borrow_mut(Vec::clear);
}

/// The bar restarts (its settings' "Restart", or the installer's update): the windows stay hidden for the bar that comes, and
/// the record says where they belong.
pub(crate) static RESTARTING: AtomicBool = AtomicBool::new(false);

/// The bar's window is going: for good (closed from its menu: the Windows taskbar comes back) every hidden window is shown; for a
/// restart they stay hidden, written down for the next bar.
pub(crate) unsafe fn bar_ends() {
    if RESTARTING.load(Relaxed) {
        if MODEL.with_borrow(Option::is_some) {
            record(&[]);
        }
    } else {
        show_everything();
        desks_wall::release();
    }
    desks_slide::finish_now();
}

/// Every window the bar hid comes back (the bar ends for good, or Explorer is back and keeps its own desktops): from the model,
/// with the windows they own, then whatever else the record holds.
pub(crate) unsafe fn show_everything() {
    if MODEL.with_borrow(Option::is_some) {
        let show: Vec<WinId> = with(|m| m.wins.iter().filter(|w| w.hidden.is_some()).map(|w| w.id).collect());
        for &w in &show {
            let owned = with(|m| m.take_owned(w));
            let how = with(|m| m.record_of(w));
            if same(&w) {
                bring_back(w, how);
            }
            for o in owned.iter().rev().filter(|o| unsafe { same(o) }) {
                ShowWindowAsync(o.hwnd as HWND, SW_SHOWNA);
            }
        }
        with(Model::all_shown);
        record(&[]); // what was just shown leaves the record: shown twice, a restored frame would lose its maximized state
    }
    desks_safe::restore_all();
}

/// Explorer's taskbar came (`up`) or went: while it runs the bar shows Windows' desktops. Explorer is often only lent for a
/// Settings page, so what the bar hid waits a minute before it is shown; Explorer gone again in that time, nothing changes.
pub(crate) unsafe fn explorer(up: bool) {
    let bar = BAR.load(Relaxed) as HWND;
    if up {
        SetTimer(bar, EXPLORER_TIMER, 60_000, None);
        desks_wall::release(); // Explorer draws the user's own wallpaper; the desktop window, if it is still there, too
    } else {
        KillTimer(bar, EXPLORER_TIMER);
        desks_wall::apply();
    }
}

/// `EXPLORER_TIMER`: Explorer stayed.
pub(crate) unsafe fn explorer_stayed(bar: HWND) {
    KillTimer(bar, EXPLORER_TIMER);
    if !vdesk::own() {
        show_everything();
        refresh_windows();
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// what the panels show

/// The desktops in order (as `vdesk` lists them) and the current one.
pub(crate) fn desktops() -> (Vec<vdesk::Desktop>, usize) {
    // SAFETY: the system's wallpaper is a plain query.
    let system = unsafe { vdesk::system_wallpaper() };
    with(|m| {
        let list = (0..m.desks.len())
            .map(|i| {
                let d = &m.desks[i];
                // the tiles draw the pictures' small copies, made ahead of time
                let picture = if d.wallpaper.is_empty() { &system } else { &d.wallpaper };
                vdesk::Desktop { id: vdesk::own_id(d.id), name: name_of(m, i), wallpaper: desks_wall::tile_picture(picture), own_wall: !d.wallpaper.is_empty() }
            })
            .collect();
        (list, m.cur)
    })
}

/// The desktop window `w` is on.
pub(crate) fn desk_of(w: HWND) -> Option<usize> {
    with(|m| m.desk_of(w as isize))
}

/// The windows of each desktop as rectangles in fractions of the monitor at `origin` of size `screen`, back to front: the
/// current desktop's as they are now, the others' where they were when the bar hid them (no live picture of a hidden window).
pub(crate) unsafe fn miniatures(origin: (i32, i32), screen: (i32, i32)) -> crate::desks::Tiles {
    sync();
    with(|m| m.tiles(origin, screen))
}
