//! topbar: tray (split out of main.rs; shares its items through `super::*`).
use super::*;

/// The window belongs to a process called explorer.exe. `--restore` runs in a second process, where HOST is empty and the live
/// bar's own Shell_TrayWnd host (created topmost, so found first) looks like Explorer's taskbar: restoring that one hid nothing
/// back and deleted the saved state.
unsafe fn of_explorer(h: HWND) -> bool {
    let mut pid = 0u32;
    windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(h, &mut pid);
    winrust_common::proc::exe_name(pid).is_some_and(|n| n.eq_ignore_ascii_case("explorer.exe"))
}

/// First top-level window of the class that is not our own tray host (explorer's real taskbar).
pub(crate) unsafe fn find_other(class: &str) -> HWND {
    let (c, mut h) = (wide(class), null_mut());
    loop {
        h = FindWindowExW(null_mut(), h, c.as_ptr(), null());
        if h.is_null() || (h != HOST.get() && of_explorer(h)) {
            return h;
        }
    }
}

pub(crate) unsafe fn tray() -> [HWND; 2] {
    [find_other("Shell_TrayWnd"), find_other("Shell_SecondaryTrayWnd")]
}

/// The window classes of Explorer's taskbars: the primary monitor's, and one secondary taskbar for each other monitor.
const TASKBAR_CLASSES: [&str; 2] = ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"];

pub(crate) fn is_taskbar_class(class: &str) -> bool {
    TASKBAR_CLASSES.contains(&class)
}

/// Every window of Explorer's taskbars, one per monitor (`tray()` finds the first of each class only, which left the taskbars of a
/// third monitor on screen over its bar).
pub(crate) unsafe fn taskbar_windows() -> Vec<HWND> {
    let mut v = Vec::new();
    for class in TASKBAR_CLASSES {
        let (c, mut h) = (wide(class), null_mut());
        for _ in 0..16 {
            h = FindWindowExW(null_mut(), h, c.as_ptr(), null());
            if h.is_null() {
                break;
            }
            if h != HOST.get() && of_explorer(h) {
                v.push(h);
            }
        }
    }
    v
}

/// The window is one of Explorer's taskbars (a class name, not a button of the bar).
pub(crate) unsafe fn is_taskbar(w: HWND) -> bool {
    let mut cls = [0u16; 32];
    let n = GetClassNameW(w, cls.as_mut_ptr(), 32).max(0) as usize;
    w != HOST.get() && is_taskbar_class(&String::from_utf16_lossy(&cls[..n]))
}

/// Whether Explorer's taskbar mode (the `ABM_GETSTATE` answer) still has to be set to auto-hide. Setting it on every pass told
/// every appbar (`ABN_STATECHANGE`) and made Explorer lay its taskbars out each time, so it is set only when it is not ours yet.
pub(crate) fn autohide_needed(state: usize) -> bool {
    state & ABS_AUTOHIDE as usize == 0
}

/// Tells every app to re-register its tray icon with whichever Shell_TrayWnd is found first.
pub(crate) unsafe fn announce() {
    PostMessageW(HWND_BROADCAST, RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), 0, 0);
}

pub(crate) fn hide_onedrive() -> bool {
    // topbar.cfg sits next to the exe (the launcher writes it); no file or no line = OneDrive hidden
    std::env::current_exe().ok().and_then(|e| std::fs::read_to_string(e.with_file_name("topbar.cfg")).ok()).is_none_or(|c| !c.contains("hide_onedrive=0"))
}

/// Explorer's volume, network and power icons ({7820AE73/74/75-23E3-4229-82C1-E41CB67D5B9C}): the bar draws those itself.
/// Its other icons (printer queue, Safely Remove Hardware, microphone in use) stay (#127).
fn own_icon(guid: &[u8; 16]) -> bool {
    matches!(guid[0], 0x73..=0x75) && guid[1..] == [0xAE, 0x20, 0x78, 0xE3, 0x23, 0x29, 0x42, 0x82, 0xC1, 0xE4, 0x1C, 0xB6, 0x7D, 0x5B, 0x9C]
}

/// The size of a Shell_NotifyIcon payload (it ends with the GUID@944).
const TRAY_DATA: usize = 964;

/// What a WM_COPYDATA carries, when it is at least `min` bytes and points somewhere; None for a null pointer or a short payload.
unsafe fn copy_payload<'a>(c: &Cds, min: usize) -> Option<&'a [u8]> {
    (!c.p.is_null() && c.cb as usize >= min).then(|| std::slice::from_raw_parts(c.p, c.cb as usize))
}

/// WM_COPYDATA (dwData 1) from Shell_NotifyIcon: u32 magic, u32 NIM_*, then the platform-neutral NOTIFYICONDATA
/// (32-bit handles): hWnd@12 uID@16 uFlags@20 callback@24 hIcon@28 dwState@288 mask@292 version@808 guid@944.
/// The bar builds with panic = "abort": one bad slice here would end it, so a short payload is dropped here too.
/// True when what the bar draws changed (an icon added, removed, replaced or shown/hidden, or its tip), so the caller repaints at
/// once: apps flash their icon by toggling NIM_MODIFY, which the one-second tick cannot show (#545).
pub(crate) unsafe fn tray_msg(d: &[u8]) -> bool {
    if d.len() < TRAY_DATA {
        return false;
    }
    let u = |o: usize| u32::from_le_bytes(d[o..o + 4].try_into().unwrap());
    let (op, flags, uid) = (u(4), u(20), u(16));
    let h = u(12) as i32 as isize as HWND;
    let guid: [u8; 16] = if flags & 0x20 != 0 { d[944..960].try_into().unwrap() } else { [0; 16] };
    let mut balloon = None;
    let mut changed = false;
    TAPPS.with_borrow_mut(|t| {
        let pos = t.iter().position(|x| x.hwnd == h && x.uid == uid && x.guid == guid);
        match (op, pos) {
            (2, Some(i)) => {
                destroy_icon(t.remove(i).icon);
                changed = true;
            }
            (4, Some(i)) => t[i].ver = u(808),
            (0 | 1, _) => {
                let i = match pos {
                    Some(i) => i,
                    None if op == 1 => return, // modify of an icon we never saw
                    None => {
                        let exe = exe_of(h);
                        let n = exe.rsplit('\\').next().unwrap_or("");
                        if (n == "explorer.exe" && own_icon(&guid)) || n == "topbar.exe" || (n == "onedrive.exe" && hide_onedrive()) {
                            return; // the system's own icons are drawn by the bar itself
                        }
                        t.push(TIcon { hwnd: h, uid, guid, icon: null_mut(), cb: 0, ver: 0, hidden: false, tip: String::new(), key: n.to_string(), exe: exe.clone(), changed: [0; 3] });
                        changed = true;
                        t.len() - 1
                    }
                };
                let x = &mut t[i];
                if flags & 1 != 0 {
                    x.cb = u(24);
                }
                if flags & 2 != 0 {
                    // hIcon = 0 is the off half of a blink, not a no-op: the icon is cleared (#624)
                    let raw = u(28) as i32 as isize as HICON;
                    let ic = if raw.is_null() { null_mut() } else { CopyIcon(raw) };
                    if raw.is_null() == ic.is_null() && (!ic.is_null() || !x.icon.is_null()) {
                        if !x.icon.is_null() {
                            destroy_icon(x.icon);
                            x.changed = [x.changed[1], x.changed[2], windows_sys::Win32::System::SystemInformation::GetTickCount()];
                        }
                        x.icon = ic;
                        changed = true;
                    }
                }
                if flags & 4 != 0 {
                    let w: Vec<u16> = d[32..288].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
                    let tip = String::from_utf16_lossy(&w);
                    changed |= x.tip != tip;
                    x.tip = tip;
                }
                if flags & 8 != 0 && u(292) & 1 != 0 {
                    let hidden = u(288) & 1 != 0; // NIS_HIDDEN
                    changed |= x.hidden != hidden;
                    x.hidden = hidden;
                }
                // a balloon: it becomes a notification of the app that owns the icon
                balloon = notify::parse_balloon(d).map(|b| (b, x.hwnd, x.uid));
            }
            _ => {}
        }
    });
    if let Some((b, hwnd, uid)) = balloon {
        balloon_note(&b, hwnd, uid);
    }
    changed
}

/// A tray balloon as a note: the app's own face and name; a click on it is a click on the balloon.
unsafe fn balloon_note(b: &notify::Balloon, hwnd: HWND, uid: u32) {
    use notify::{App, AppIcon, Note, Target};
    let exe = exe_of(hwnd);
    let name = if exe.is_empty() { b.title.clone() } else { notify::app_name(&exe) };
    let key = if exe.is_empty() { format!("window:{:x}", hwnd as usize) } else { exe.to_lowercase() };
    let icon = if exe.is_empty() { AppIcon::Winrust } else { AppIcon::Exe(exe) };
    let (title, body) = if b.title.is_empty() { (name.clone(), b.text.clone()) } else { (b.title.clone(), b.text.clone()) };
    notify::post(Note::new(App { key, name, icon }, title, body).target(Target::Balloon { hwnd: hwnd as isize, uid }));
}

/// A click on a balloon's note: the app is told what Explorer tells it, `NIN_BALLOONUSERCLICK`, the way a click on its icon is.
pub(crate) unsafe fn balloon_click(hwnd: isize, uid: u32) {
    let Some((cb, ver)) = TAPPS.with_borrow(|t| t.iter().find(|x| x.hwnd as isize == hwnd && x.uid == uid).map(|x| (x.cb, x.ver))) else { return };
    if cb == 0 {
        return;
    }
    let hwnd = hwnd as HWND;
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    AllowSetForegroundWindow(pid); // so the app can bring its window to the front
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    const NIN_BALLOONUSERCLICK: u32 = 0x405;
    if ver >= 4 {
        PostMessageW(hwnd, cb, ((pt.x as u32 & 0xffff) | (pt.y as u32) << 16) as usize, (NIN_BALLOONUSERCLICK | (uid & 0xffff) << 16) as isize);
    } else {
        PostMessageW(hwnd, cb, uid as usize, NIN_BALLOONUSERCLICK as isize);
    }
}

/// A Shell_NotifyIconGetRect request (WM_COPYDATA, dwData 3): the icon asked about and which corner of its rectangle.
#[derive(Debug, PartialEq)]
pub(crate) struct IconQuery {
    /// 1 = top left corner, 2 = bottom right corner.
    corner: u32,
    hwnd: HWND,
    uid: u32,
    guid: [u8; 16],
}

/// The request Windows sends (32-bit handles for every app): u32 signature 0x34753423, u32 corner, u32 cbSize, u32 padding,
/// u32 hWnd@16, u32 uID@20, GUID@24. None for anything else.
pub(crate) fn parse_icon_query(d: &[u8]) -> Option<IconQuery> {
    let u = |o: usize| u32::from_le_bytes(d[o..o + 4].try_into().unwrap());
    if d.len() < 40 || u(0) != 0x3475_3423 || !matches!(u(4), 1 | 2) {
        return None;
    }
    Some(IconQuery { corner: u(4), hwnd: u(16) as i32 as isize as HWND, uid: u(20), guid: d[24..40].try_into().unwrap() })
}

/// left, top, right, bottom in screen pixels.
type ScreenRect = (i32, i32, i32, i32);

thread_local! {
    /// The icon of the hidden icons panel clicked last, and its cell on the screen: where `Shell_NotifyIconGetRect` puts it.
    static PANEL_CLICK: Cell<(usize, u32, ScreenRect)> = const { Cell::new((0, 0, (0, 0, 0, 0))) };
}

/// Where the icon of the query is on the screen (left, top, right, bottom): its button on the bar, its cell in the panel that
/// was clicked last, else the arrow that opens the panel. None if no such icon is known.
unsafe fn icon_rect(q: &IconQuery) -> Option<(i32, i32, i32, i32)> {
    let (i, hwnd, uid) = TAPPS.with_borrow(|t| {
        let by_guid = q.guid != [0; 16];
        let i = t.iter().position(|x| if by_guid { x.guid == q.guid } else { x.hwnd == q.hwnd && x.uid == q.uid })?;
        Some((i, t[i].hwnd, t[i].uid))
    })?;
    // clicked last in the panel or on another monitor's bar: there
    let (h, u, r) = PANEL_CLICK.get();
    if h == hwnd as usize && u == uid {
        return Some(r);
    }
    let key = match bar_idx().iter().position(|&b| b == i) {
        Some(slot) => TAPP + slot as i32 + 1, // the same key click() works out for the button
        None => TAPP,
    };
    anchor(key).map(|a| a.button)
}

/// The answer to a request for one corner: MAKELONG(x, y) in screen pixels.
fn rect_reply(corner: u32, r: (i32, i32, i32, i32)) -> LRESULT {
    let (x, y) = if corner == 1 { (r.0, r.1) } else { (r.2, r.3) };
    ((x as i16 as u16 as u32) | (y as i16 as u16 as u32) << 16) as LRESULT
}

/// What ITaskbarList asks of the task band, applied to `skip`: DeleteTab (HSHELL_WINDOWDESTROYED for a window that lives
/// on) takes the window's button away, AddTab (HSHELL_WINDOWCREATED) gives it back. Closed windows are forgotten.
/// true = the window's button comes or goes.
fn taskband(skip: &mut Vec<HWND>, code: WPARAM, w: HWND, alive: impl Fn(HWND) -> bool) -> bool {
    skip.retain(|&x| alive(x));
    let had = skip.contains(&w);
    match code {
        2 if !had && alive(w) => skip.push(w),
        1 if had => skip.retain(|&x| x != w),
        _ => return false,
    }
    true
}

pub(crate) unsafe extern "system" fn tray_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == badges::SET_OVERLAY {
        badges::set_overlay(wp as HWND, lp as HICON);
        return 0;
    }
    if msg != 0 && msg == SH_MSG.get() {
        // ITaskbarList on the task band we named in TaskbandHWND. Tauri's skipTaskbar works this way, and Tauri sends it again
        // when the bar announces itself (TaskbarCreated), so a restarted bar learns it too.
        if SKIP.with_borrow_mut(|s| taskband(s, wp, lp as HWND, |x| IsWindow(x) != 0)) {
            let bar = BAR.load(Relaxed) as HWND;
            if !bar.is_null() && !WIN_DIRTY.replace(true) {
                SetTimer(bar, 8, 30, None);
            }
        }
        return 0;
    }
    if msg == WM_COPYDATA {
        // any process may send this (it passes UIPI), so nothing is read before the pointer and the length are known (#423)
        let Some(c) = (lp as *const Cds).as_ref() else { return 0 };
        if c.dw == 1 && let Some(d) = copy_payload(c, TRAY_DATA) {
            if tray_msg(d) {
                crate::bars::invalidate_all();
            }
            return 1;
        }
        if c.dw == 3 && let Some(d) = copy_payload(c, 40) {
            // Shell_NotifyIconGetRect: apps (Tauri tray-icon, Epic Games Launcher) ask where an icon is before they open a menu
            if let Some(q) = parse_icon_query(d)
                && let Some(r) = icon_rect(&q)
            {
                return rect_reply(q.corner, r);
            }
        }
        // SHAppBarMessage (our own bar's work-area reservation, ABM_SETSTATE...) also goes to "Shell_TrayWnd": hand it to explorer's
        // with a timeout: a hung explorer must not freeze the bar
        let mut r = 0usize;
        SendMessageTimeoutW(find_other("Shell_TrayWnd"), msg, wp, lp, SMTO_ABORTIFHUNG, 2000, &mut r);
        return r as LRESULT;
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

thread_local! {
    static LAST_CLICK: Cell<(usize, u32, u32)> = const { Cell::new((0, 0, 0)) }; // (icon window, icon id, tick) of the last left click
}

/// The tray icon of a running program, by its exe (lower-case full path, as pins and `exe_of` have it): what a click on its pin
/// uses when the program has no window open.
pub(crate) fn tray_icon_of(exe: &str) -> Option<(HWND, u32, u32, u32)> {
    if exe.is_empty() {
        return None;
    }
    TAPPS.with_borrow(|t| t.iter().find(|x| x.exe == exe && x.cb != 0).map(|x| (x.hwnd, x.uid, x.cb, x.ver)))
}

/// Posts the same messages explorer would for a click on the icon; the app shows its own window or menu.
pub(crate) unsafe fn tray_click(t: (HWND, u32, u32, u32), left: bool) {
    let (hwnd, uid, cb, ver) = t;
    if cb == 0 {
        return;
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    AllowSetForegroundWindow(pid); // so the app can bring its popup menu to the front
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    let post = |ev: u32| {
        if ver >= 4 {
            PostMessageW(hwnd, cb, ((pt.x as u32 & 0xffff) | (pt.y as u32) << 16) as usize, (ev | (uid & 0xffff) << 16) as isize);
        } else {
            PostMessageW(hwnd, cb, uid as usize, ev as isize);
        }
    };
    // what Explorer sends: the raw button messages always, plus NIN_SELECT / WM_CONTEXTMENU for version 4. Many apps open
    // only on the button-up or the double click (Steam), so NIN_SELECT alone left them dead (#115).
    let now = windows_sys::Win32::System::SystemInformation::GetTickCount();
    let prev = if left { LAST_CLICK.replace((hwnd as usize, uid, now)) } else { (0, 0, 0) };
    let double = left && (prev.0, prev.1) == (hwnd as usize, uid) && now.wrapping_sub(prev.2) <= GetDoubleClickTime();
    if double {
        LAST_CLICK.set((0, 0, 0)); // a third click starts a new pair
    }
    match (left, ver >= 4) {
        (true, v4) => {
            [WM_LBUTTONDOWN, WM_LBUTTONUP].into_iter().for_each(post);
            if v4 { post(0x400); } // NIN_SELECT
            if double { post(WM_LBUTTONDBLCLK); }
        }
        (false, v4) => {
            [WM_RBUTTONDOWN, WM_RBUTTONUP].into_iter().for_each(post);
            if v4 { post(WM_CONTEXTMENU); }
        }
    }
}

/// Indices into TAPPS of the icons kept on the bar; the rest live in the chevron flyout.
pub(crate) fn bar_idx() -> Vec<usize> {
    let shown = SHOWN.with_borrow(|s| s.clone());
    TAPPS.with_borrow(|t| t.iter().enumerate().filter(|(_, x)| !x.hidden && shown.as_ref().is_some_and(|s| s.contains(&x.key))).map(|(i, _)| i).collect())
}
/// Indices into TAPPS of the icons only the flyout shows (everything not kept on the bar).
pub(crate) fn over_idx() -> Vec<usize> {
    let bar = bar_idx();
    TAPPS.with_borrow(|t| (0..t.len()).filter(|i| !t[*i].hidden && !bar.contains(i)).collect())
}

/// Back to the icons a fresh install keeps on the bar: none (every tray icon in the chevron flyout), and the file that says
/// otherwise goes (after upstream #356).
pub(crate) fn reset_shown() {
    forget_shown(&appdata_file("topbar-tray.txt"));
}

fn forget_shown(file: &std::path::Path) {
    let _ = std::fs::remove_file(file);
    SHOWN.set(None);
}
pub(crate) fn toggle_shown(key: &str) {
    let mut cur = SHOWN.with_borrow(|s| s.clone()).unwrap_or_else(|| TAPPS.with_borrow(|t| bar_idx().into_iter().map(|i| t[i].key.clone()).collect()));
    match cur.iter().position(|k| k == key) {
        Some(p) => drop(cur.remove(p)),
        None => cur.push(key.to_string()),
    }
    let _ = std::fs::write(appdata_file("topbar-tray.txt"), cur.join("\n"));
    SHOWN.set(Some(cur));
}

/// What a list says of a tray icon: its own hint (the first line that says something), else `name`.
pub(crate) fn icon_label(tip: &str, name: &str) -> String {
    tip.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or(name).to_string()
}

/// Right click on the arrow: every program with a tray icon as a row, a check mark on those kept on the bar; a click on a row
/// moves the program's icons between the bar and the panel, as a middle click on the icon does (#402, #477).
pub(crate) unsafe fn tray_list() {
    use ui::menu::Item;
    let Some(a) = anchor(TAPP) else { return };
    let shown = SHOWN.with_borrow(|s| s.clone()).unwrap_or_default();
    let (mut keys, mut items): (Vec<String>, Vec<Item>) = (Vec::new(), Vec::new());
    TAPPS.with_borrow(|t| {
        // a program's icons are one choice (they move together), as on the other monitors' list
        for x in t.iter().filter(|x| !x.hidden) {
            if keys.contains(&x.key) {
                continue;
            }
            let name = if x.exe.is_empty() { x.key.clone() } else { notify::app_name(&x.exe) };
            items.push(Item::new("", icon_label(&x.tip, &name)).pic(wicon(x.icon)).check(shown.contains(&x.key)));
            keys.push(x.key.clone());
        }
    });
    if items.is_empty() {
        return;
    }
    menus::tray_menu(items, a, move |i| {
        if let Some(k) = keys.get(i) {
            toggle_shown(k);
            // SAFETY: invalidating our own bar windows.
            unsafe { bars::invalidate_all() };
        }
    });
}

// ---------- the tray on the other monitors: the chosen icons beside an arrow on every lighter bar ----------

thread_local! {
    /// The programs whose icons the lighter bars show (exe name, full path), four at most: one list for all of them, kept in
    /// `%ProgramData%\WinRust\tray-other-monitors-icons.txt` beside the switch that turns the feature on. `None`: not read yet.
    static SHOWN2: RefCell<Option<Vec<(String, String)>>> = const { RefCell::new(None) };
    /// The icons of chosen programs that have closed, by path: read from the file once.
    static AWAY_ICONS: RefCell<HashMap<String, HICON>> = RefCell::new(HashMap::new());
}

/// The list as its file holds it: a line for each program, `exe name<TAB>full path`.
pub(crate) fn parse_picks(text: &str) -> Vec<(String, String)> {
    let line = |l: &str| l.split_once('\t').map_or_else(|| (l.trim().to_string(), String::new()), |(k, p)| (k.trim().to_string(), p.trim().to_string()));
    text.lines().map(line).filter(|p| !p.0.is_empty()).take(ui::tray_pick::MAX).collect()
}

/// Switches a program on the list (`path`: its exe, for when it has closed). false = it is not on it and the list is full.
pub(crate) fn toggle_pick(list: &mut Vec<(String, String)>, key: &str, path: &str) -> bool {
    match list.iter().position(|p| p.0 == key) {
        Some(i) => drop(list.remove(i)),
        None if list.len() < ui::tray_pick::MAX => list.push((key.to_string(), path.to_string())),
        None => return false,
    }
    true
}

/// An icon is blinking: its program has changed its picture three times in a row no more than .8 s apart (a messenger's unread
/// flicker is about half a second), the last time no longer than 1.2 s ago. An icon that redraws itself once a second (a
/// network meter, a clock) is not.
pub(crate) fn blinks(changed: [u32; 3], now: u32) -> bool {
    changed[0] != 0 && now.wrapping_sub(changed[2]) <= 1200 && changed[2].wrapping_sub(changed[1]) <= 800 && changed[1].wrapping_sub(changed[0]) <= 800
}

/// The programs chosen for the lighter bars.
pub(crate) fn picks() -> Vec<(String, String)> {
    SHOWN2.with_borrow_mut(|s| s.get_or_insert_with(|| i18n::data_file("tray-other-monitors-icons.txt").and_then(|f| std::fs::read_to_string(f).ok()).map(|t| parse_picks(&t)).unwrap_or_default()).clone())
}

/// Indices into TAPPS of the icons a lighter bar shows: those of the chosen programs, four at most.
pub(crate) fn tray2_idx() -> Vec<usize> {
    let picks = picks();
    TAPPS.with_borrow(|t| t.iter().enumerate().filter(|(_, x)| !x.hidden && picks.iter().any(|p| p.0 == x.key)).map(|(i, _)| i).take(ui::tray_pick::MAX).collect())
}

/// A row of the menu was clicked: the program's icons come to the lighter bars or leave them.
fn tray2_pick(key: &str) {
    let mut list = picks();
    let path = TAPPS.with_borrow(|t| t.iter().find(|x| x.key == key).map(|x| x.exe.clone())).unwrap_or_default();
    if !toggle_pick(&mut list, key, &path) {
        return;
    }
    if let Some(f) = i18n::data_file("tray-other-monitors-icons.txt") {
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        let _ = std::fs::write(f, list.iter().map(|(k, p)| format!("{k}\t{p}\n")).collect::<String>());
    }
    SHOWN2.set(Some(list));
    // SAFETY: invalidating our own bar windows.
    unsafe { bars::invalidate_all() };
}

/// A fifth icon was asked for.
fn tray2_refuse() {
    let text = t!(
        "Здесь помещается до 4 значков. Сначала выключите один.",
        "Up to 4 icons fit here. Turn one off first.",
        ja: "ここに置けるのは 4 個までです。先に 1 つオフにしてください。",
        pt: "Cabem até 4 ícones aqui. Desative um primeiro.",
        zh: "这里最多放 4 个图标。请先关闭一个。"
    );
    // SAFETY: a toast over the bar the menu came from.
    unsafe { say(text) };
}

/// The menu's rows, read afresh while it is open: every program with a tray icon (its icons are one choice), then the chosen
/// ones that are not running.
fn tray2_rows() -> Vec<ui::tray_pick::Row> {
    use ui::tray_pick::Row;
    let picks = picks();
    let on = |key: &str| picks.iter().any(|p| p.0 == key);
    let mut rows: Vec<Row> = Vec::new();
    TAPPS.with_borrow(|t| {
        for x in t.iter().filter(|x| !x.hidden) {
            if rows.iter().any(|r| r.key == x.key) {
                continue;
            }
            let name = if x.exe.is_empty() { x.key.clone() } else { notify::app_name(&x.exe) };
            let sub = icon_label(&x.tip, &x.key);
            rows.push(Row { key: x.key.clone(), name, sub, icon: wicon(x.icon), on: on(&x.key), away: false });
        }
    });
    for (key, path) in picks.iter().filter(|p| !rows.iter().any(|r| r.key == p.0)).cloned().collect::<Vec<_>>() {
        let name = if path.is_empty() { key.clone() } else { notify::app_name(&path) };
        let sub = t!("Закрыто · вернётся при запуске", "Closed · returns when it starts", ja: "終了 · 起動すると戻ります", pt: "Fechado · volta ao iniciar", zh: "已关闭 · 启动后恢复").to_string();
        // SAFETY: the shell reads the file's icon; the handle lives as long as the bar.
        let icon = AWAY_ICONS.with_borrow_mut(|m| *m.entry(path.clone()).or_insert_with(|| if path.is_empty() { null_mut() } else { unsafe { item_icon(&path, 32) } }));
        rows.push(Row { key, name, sub, icon: wicon(icon), on: true, away: true });
    }
    rows
}

/// The arrow of a lighter bar was clicked: its menu of tray icons opens, or closes.
pub(crate) unsafe fn tray2_toggle() {
    ui::panel::toggle(ui::panel::Id::Tray, || {
        let a = anchor(TAPP2)?;
        let scale = bars::cur().map_or(SCALE.get(), |b| b.scale.get());
        let room = if a.side == Side::Bottom { a.bar.1 - a.origin.1 } else { a.screen.1 } as f32 / scale - 24.0;
        Some((Box::new(ui::tray_pick::TrayPick::new(tray2_rows, tray2_pick, tray2_refuse, room)), a))
    });
}

/// A click on icon `slot` (0..) of a lighter bar: it goes to the program as a click in the main tray does.
pub(crate) unsafe fn tray2_click(slot: usize, left: bool) {
    let Some(t) = tray2_idx().get(slot).and_then(|&i| TAPPS.with_borrow(|t| t.get(i).map(|x| (x.hwnd, x.uid, x.cb, x.ver)))) else { return };
    // before the click: the program asks where its icon is as it opens its menu, and it is here, not on the main bar
    if let Some(a) = anchor(TAPP2 + slot as i32 + 1) {
        PANEL_CLICK.set((t.0 as usize, t.1, a.button));
    }
    tray_click(t, left);
}

/// A click on an icon of the main bar: it is where the program will find it (not where it was clicked last elsewhere).
pub(crate) fn forget_click() {
    PANEL_CLICK.set((0, 0, (0, 0, 0, 0)));
}

// ---------- the hidden icons panel (the chevron): every icon, clicks work as in the real tray ----------

/// The icons the panel shows, read afresh while it is open (programs add and drop their icons any time).
fn panel_cells() -> Vec<ui::tray_popup::Cell> {
    let over = over_idx();
    TAPPS.with_borrow(|t| {
        over.iter()
            .map(|&i| ui::tray_popup::Cell { icon: wicon(t[i].icon), tip: t[i].tip.clone(), token: i })
            .collect()
    })
}

/// Whether a click on a tray icon moves it between the bar and the panel instead of going to its program: the middle button, or
/// Ctrl+left for a touchpad that has none (#402).
pub(crate) fn moves_icon(middle: bool, left: bool, ctrl: bool) -> bool {
    middle || (left && ctrl)
}

/// A click on an icon of the panel (`cell`: its rectangle on the screen): left and right go to its program, middle (or Ctrl+left)
/// moves it onto the bar. The panel is still open (#396).
fn panel_click(token: usize, b: ui::panel::Button, cell: (i32, i32, i32, i32)) {
    use ui::panel::Button;
    let icon = TAPPS.with_borrow(|t| t.get(token).map(|x| ((x.hwnd, x.uid, x.cb, x.ver), x.key.clone())));
    let Some((t, key)) = icon else { return };
    // SAFETY: posts the click to the program's own window; reads the Ctrl key (still down: this runs within the click).
    unsafe {
        if moves_icon(b == Button::Middle, b == Button::Left, GetAsyncKeyState(VK_CONTROL as i32) < 0) {
            toggle_shown(&key);
            bars::invalidate_all(); // the bar has it at once
            return ui::panel::refresh(); // and the panel closes the gap it left
        }
        PANEL_CLICK.set((t.0 as usize, t.1, cell)); // before the click: the program asks where the icon is as it opens its menu
        // the program takes the focus for its menu or window: the panel is lent to it instead of closing on that
        let mut pid = 0u32;
        GetWindowThreadProcessId(t.0, &mut pid);
        ui::panel::lend(pid);
        tray_click(t, b == Button::Left);
    }
}

/// The arrow on the bar was clicked: open the panel of hidden icons, or close it.
pub(crate) unsafe fn tray_toggle() {
    ui::panel::toggle(ui::panel::Id::Tray, || {
        let a = anchor(TAPP)?;
        Some((Box::new(ui::tray_popup::TrayPanel::new(panel_cells, panel_click)), a))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(sig: u32, corner: u32) -> Vec<u8> {
        let mut d = [sig, corner, 40, 0, 0x1234, 7].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        d.extend(0..16u8); // the GUID
        d
    }

    #[test]
    fn reset_brings_the_tray_back_to_no_icon_kept_on_the_bar() {
        let file = std::env::temp_dir().join(format!("winrust-tray-reset-{}.txt", std::process::id()));
        std::fs::write(&file, "a.exe\nb.exe").unwrap();
        SHOWN.set(Some(vec!["a.exe".to_string()]));
        forget_shown(&file);
        assert!(!file.exists(), "the saved choice is gone");
        assert!(SHOWN.with_borrow(Option::is_none), "and so is the one in memory");
    }
    #[test]
    fn get_rect_request_is_parsed_and_answered() {
        for corner in [1, 2] {
            let q = parse_icon_query(&query(0x3475_3423, corner)).unwrap();
            assert_eq!((q.corner, q.hwnd as usize, q.uid, q.guid[15]), (corner, 0x1234, 7, 15));
        }
        assert_eq!(parse_icon_query(&query(0x1111_1111, 1)), None, "somebody else's signature");
        assert_eq!(parse_icon_query(&query(0x3475_3423, 3)), None, "an unknown corner");
        assert_eq!(parse_icon_query(&query(0x3475_3423, 1)[..39]), None, "too short");
        // MAKELONG(x, y), negative coordinates (a monitor on the left) keep their 16 bits
        assert_eq!(rect_reply(1, (100, 200, 300, 400)), 100 | 200 << 16);
        assert_eq!(rect_reply(2, (100, 200, 300, 400)), 300 | 400 << 16);
        assert_eq!(rect_reply(1, (-5, 2, 0, 0)), 0xfffb | 2 << 16);
    }

    #[test]
    fn a_tray_icon_moves_on_a_middle_click_or_ctrl_and_left() {
        assert!(moves_icon(true, false, false) && moves_icon(true, false, true));
        assert!(moves_icon(false, true, true), "a touchpad has no middle button");
        assert!(!moves_icon(false, true, false), "a plain left click goes to the program");
        assert!(!moves_icon(false, false, true), "Ctrl and right click is the program's menu");
    }

    #[test]
    fn a_row_of_the_arrows_list_says_the_icons_hint_or_the_programs_name() {
        assert_eq!(icon_label("Telegram\r\n2 unread chats", "telegram.exe"), "Telegram", "the first line");
        assert_eq!(icon_label("\n  Volume: 40%  \n", "x"), "Volume: 40%", "the first line that says something, trimmed");
        assert_eq!(icon_label("", "Discord"), "Discord");
        assert_eq!(icon_label(" \r\n\t", "discord.exe"), "discord.exe", "a hint of blanks is no hint");
    }

    #[test]
    fn a_null_or_short_copydata_is_dropped_before_anything_is_read() {
        let buf = vec![0u8; TRAY_DATA];
        let cds = |dw: usize, cb: u32, p: *const u8| Cds { dw, cb, p };
        unsafe {
            assert!(copy_payload(&cds(1, TRAY_DATA as u32, std::ptr::null()), TRAY_DATA).is_none(), "null pointer, full length");
            assert!(copy_payload(&cds(1, 0, std::ptr::null()), 40).is_none());
            assert!(copy_payload(&cds(1, TRAY_DATA as u32 - 1, buf.as_ptr()), TRAY_DATA).is_none(), "one byte short");
            assert!(copy_payload(&cds(1, 0, buf.as_ptr()), TRAY_DATA).is_none());
            assert_eq!(copy_payload(&cds(1, TRAY_DATA as u32, buf.as_ptr()), TRAY_DATA).map(<[u8]>::len), Some(TRAY_DATA));
            // a payload that gets past a caller's check but is short still ends in a return, not in an out-of-range slice
            assert!(!tray_msg(&[]) && !tray_msg(&buf[..TRAY_DATA - 1]) && !tray_msg(&buf[..21]));
        }
    }

    #[test]
    fn an_icon_change_is_reported_at_once_and_an_empty_icon_clears_it() {
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{LoadIconW, IDI_APPLICATION};
            let mut d = vec![0u8; TRAY_DATA];
            d[16..20].copy_from_slice(&7u32.to_le_bytes());
            let message = |op: u8, flags: u8, icon: isize| {
                let mut m = d.clone();
                m[4] = op;
                m[20] = flags;
                m[28..32].copy_from_slice(&(icon as i32).to_le_bytes());
                m
            };
            TAPPS.set(vec![TIcon { hwnd: null_mut(), uid: 7, guid: [0; 16], icon: null_mut(), cb: 0, ver: 0, hidden: false,
                tip: String::new(), key: "fixture".into(), exe: String::new(), changed: [0; 3] }]);
            assert!(!tray_msg(&message(1, 1, 0)), "a callback-only modify changes nothing drawn");
            assert!(!tray_msg(&message(1, 2, 0)), "an empty icon over no icon changes nothing");
            let icon = LoadIconW(null_mut(), IDI_APPLICATION) as isize;
            assert!(tray_msg(&message(1, 2, icon)), "a new icon reaches the bar at once (#545)");
            assert!(!TAPPS.with_borrow(|t| t[0].icon).is_null());
            assert!(tray_msg(&message(1, 2, 0)), "the off half of a blink (#624)");
            assert!(TAPPS.with_borrow(|t| t[0].icon).is_null());
            let mut hidden = message(1, 8, 0);
            hidden[288..292].copy_from_slice(&1u32.to_le_bytes()); // NIS_HIDDEN
            hidden[292..296].copy_from_slice(&1u32.to_le_bytes());
            assert!(tray_msg(&hidden) && TAPPS.with_borrow(|t| t[0].hidden));
            assert!(tray_msg(&message(2, 0, 0)) && TAPPS.with_borrow(|t| t.is_empty()));
            assert!(!tray_msg(&message(1, 2, icon)), "modify of an icon we never saw");
        }
    }

    #[test]
    fn every_explorer_taskbar_is_one_and_the_auto_hide_mode_is_set_only_when_it_is_not_ours() {
        assert!(is_taskbar_class("Shell_TrayWnd") && is_taskbar_class("Shell_SecondaryTrayWnd"));
        assert!(!is_taskbar_class("topbar") && !is_taskbar_class("topbar_extra") && !is_taskbar_class("Progman"));
        assert!(autohide_needed(ABS_ALWAYSONTOP as usize), "the user's own mode: ours is to be set");
        assert!(autohide_needed(0));
        assert!(!autohide_needed(ABS_AUTOHIDE as usize) && !autohide_needed((ABS_AUTOHIDE | ABS_ALWAYSONTOP) as usize));
    }

    #[test]
    fn the_other_monitors_list_holds_four_programs_by_exe_and_a_fifth_is_refused() {
        let mut list = parse_picks("telegram.exe\tc:\\apps\\telegram.exe\r\n\r\nonedrive.exe\n");
        assert_eq!(list, [("telegram.exe".to_string(), r"c:\apps\telegram.exe".to_string()), ("onedrive.exe".to_string(), String::new())]);
        assert!(toggle_pick(&mut list, "discord.exe", r"c:\d\discord.exe") && toggle_pick(&mut list, "spotify.exe", ""));
        assert!(!toggle_pick(&mut list, "steam.exe", ""), "the fifth");
        assert_eq!(list.len(), 4);
        assert!(toggle_pick(&mut list, "telegram.exe", ""), "one of the four can always be switched off");
        assert!(toggle_pick(&mut list, "steam.exe", "") && list.last().unwrap().0 == "steam.exe");
        assert_eq!(parse_picks("a\nb\nc\nd\ne\n").len(), 4, "a file with more lines than fit");
        assert!(parse_picks("").is_empty());
    }

    #[test]
    fn an_icon_blinks_when_its_picture_changes_fast_and_not_when_it_is_redrawn_once_a_second() {
        assert!(blinks([1000, 1500, 2000], 2400), "a messenger's flicker");
        assert!(!blinks([1000, 1500, 2000], 3300), "it stopped");
        assert!(!blinks([1000, 2000, 3000], 3100), "a meter that redraws itself every second");
        assert!(!blinks([0, 1500, 2000], 2100) && !blinks([0; 3], 5), "two changes are not a blink yet");
        assert!(blinks([u32::MAX - 600, u32::MAX - 100, 400], 900), "the tick count wraps");
    }

    #[test]
    fn delete_tab_hides_and_add_tab_brings_back() {
        let (a, b, gone) = (1 as HWND, 2 as HWND, 3 as HWND);
        let alive = |x: HWND| x != gone;
        let mut skip = vec![];
        assert!(taskband(&mut skip, 2, a, alive)); // DeleteTab
        assert!(!taskband(&mut skip, 2, a, alive)); // again (Tauri repeats it on TaskbarCreated): nothing new
        assert!(!taskband(&mut skip, 1, b, alive)); // AddTab of a window that kept its button
        assert!(!taskband(&mut skip, 2, gone, alive)); // a closed window
        assert!(!taskband(&mut skip, 4, a, alive)); // ActivateTab and the rest change nothing
        assert_eq!(skip, [a]);
        assert!(taskband(&mut skip, 1, a, alive)); // AddTab
        assert!(skip.is_empty());
        skip.push(gone);
        assert!(!taskband(&mut skip, 1, b, alive));
        assert!(skip.is_empty(), "closed windows are forgotten");
    }
}
