//! topbar: virtual desktops, as far as Windows lets a program see them without its private interfaces.
//! (split out of main.rs; shares its items through `super::*`)
//!
//! `IVirtualDesktopManager` (the documented one) says which desktop a window is on; it cannot list, create or switch desktops,
//! and while our bar is the shell it answers "class not registered" (it looks for the task band of the first `Shell_TrayWnd`,
//! which is ours). The list and the current desktop are in the registry where Explorer keeps them (`...\Explorer\VirtualDesktops`:
//! `VirtualDesktopIDs`, `CurrentVirtualDesktop`, and per desktop a `Name` and a `Wallpaper`); the windows of the other desktops
//! are the ones DWM cloaks for the shell; switching is what Explorer's own shortcuts do (Win+Ctrl+Left/Right, Win+Ctrl+D), which
//! we press. Without Explorer (rs-shell) Windows has no virtual desktops at all, so the bar has its own (`desks`, `desks_win`):
//! every function here answers from them then, so the callers (Start, Task view, the keys) have one interface for both.
use super::*;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicU32};
use std::sync::{Mutex, PoisonError};
use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
use windows_sys::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW};

const VD_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";

/// A GUID as the registry and `GetWindowDesktopId` hold it: Data1..3 little endian, then 8 bytes.
pub(crate) type Id = [u8; 16];

pub(crate) struct Desktop {
    pub id: Id,
    pub name: String,
    /// The picture its tile shows: its own, else the main background's.
    pub wallpaper: String,
    /// It has a picture of its own.
    pub own_wall: bool,
}

thread_local! {
    static MGR: RefCell<Option<IVirtualDesktopManager>> = const { RefCell::new(None) };
}

fn manager() -> Option<IVirtualDesktopManager> {
    MGR.with_borrow_mut(|m| {
        if m.is_none() {
            // SAFETY: COM on the thread that initialised it (the bar's); the manager is served by Explorer.
            *m = unsafe { CoCreateInstance::<_, IVirtualDesktopManager>(&VirtualDesktopManager, None, CLSCTX_ALL).ok() };
        }
        m.clone()
    })
}

unsafe fn reg_value(path: &str, name: &str) -> Option<Vec<u8>> {
    let mut key: HKEY = null_mut();
    if RegOpenKeyExW(HKEY_CURRENT_USER, wide(path).as_ptr(), 0, KEY_READ, &mut key) != 0 {
        return None;
    }
    let mut len = 0u32;
    let n = wide(name);
    let mut out = None;
    if RegQueryValueExW(key, n.as_ptr(), null(), null_mut(), null_mut(), &mut len) == 0 && len > 0 {
        let mut buf = vec![0u8; len as usize];
        if RegQueryValueExW(key, n.as_ptr(), null(), null_mut(), buf.as_mut_ptr(), &mut len) == 0 {
            buf.truncate(len as usize);
            out = Some(buf);
        }
    }
    RegCloseKey(key);
    out
}

unsafe fn reg_string(path: &str, name: &str) -> String {
    let Some(b) = reg_value(path, name) else { return String::new() };
    let w: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    wstr_of(&w)
}

fn guid_text(id: &Id) -> String {
    let (d1, d2, d3) = (u32::from_le_bytes([id[0], id[1], id[2], id[3]]), u16::from_le_bytes([id[4], id[5]]), u16::from_le_bytes([id[6], id[7]]));
    format!("{{{d1:08X}-{d2:04X}-{d3:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}", id[8], id[9], id[10], id[11], id[12], id[13], id[14], id[15])
}

/// The bar's own desktops are in use: Explorer, which keeps Windows' desktops, is not running.
pub(crate) fn own() -> bool {
    !EXPLORER_UP.load(Relaxed)
}

/// One of the bar's own desktops as an [`Id`]: its number and a mark no GUID of Windows' could be mistaken for.
pub(crate) fn own_id(n: u32) -> Id {
    let mut id = [0u8; 16];
    id[..4].copy_from_slice(&n.to_le_bytes());
    id[4..8].copy_from_slice(b"WRdk");
    id
}

/// A desktop can be added: as many as the row of tiles has room for, with Windows' desktops or the bar's own.
pub(crate) fn can_add(n: usize) -> bool {
    n < desks::MAX
}

/// Windows can be moved between desktops from the bar: only the bar's own (Windows moves only a program's own windows).
pub(crate) fn can_move() -> bool {
    own()
}

/// "Desktop 2" in the user's language.
pub(crate) fn default_name(n: usize) -> String {
    tf!("Рабочий стол {}", "Desktop {}", ja: "デスクトップ {}", pt: "Área de Trabalho {}", zh: "桌面 {}", n)
}

/// The wallpaper file the system shows (the one a desktop without its own uses).
pub(crate) unsafe fn system_wallpaper() -> String {
    let mut b = [0u16; 520];
    SystemParametersInfoW(SPI_GETDESKWALLPAPER, 520, b.as_mut_ptr().cast(), 0);
    let path = wstr_of(&b);
    if path.is_empty() { reg_string(r"Control Panel\Desktop", "WallPaper") } else { path }
}

/// The desktops in order and the index of the current one. One unnamed desktop when Windows keeps no list.
pub(crate) unsafe fn desktops() -> (Vec<Desktop>, usize) {
    if own() {
        return desks_win::desktops();
    }
    let ids: Vec<Id> = reg_value(VD_KEY, "VirtualDesktopIDs").map(|b| b.as_chunks::<16>().0.to_vec()).unwrap_or_default();
    if ids.is_empty() {
        return (vec![Desktop { id: [0; 16], name: default_name(1), wallpaper: system_wallpaper(), own_wall: false }], 0);
    }
    let cur = reg_value(VD_KEY, "CurrentVirtualDesktop").and_then(|b| <Id>::try_from(b.as_slice()).ok());
    let system = system_wallpaper();
    let list = ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let key = format!(r"{VD_KEY}\Desktops\{}", guid_text(id));
            let name = reg_string(&key, "Name");
            let own = reg_string(&key, "Wallpaper");
            let own_wall = !own.is_empty();
            let wallpaper = if own_wall { own } else { system.clone() };
            Desktop { id: *id, name: if name.is_empty() { default_name(i + 1) } else { name }, wallpaper, own_wall }
        })
        .collect();
    // the desktop the window in front is on is the current one (the registry value follows Explorer's own bookkeeping)
    let by_window = desktop_of(GetForegroundWindow()).and_then(|d| ids.iter().position(|i| *i == d));
    (list, by_window.or_else(|| cur.and_then(|c| ids.iter().position(|i| *i == c))).unwrap_or(0))
}

/// The desktop a window is on (None where Windows cannot say).
pub(crate) unsafe fn desktop_of(w: HWND) -> Option<Id> {
    if own() {
        return desks_win::desk_of(w).and_then(|i| desks_win::with(|m| m.desks.get(i).map(|d| own_id(d.id))));
    }
    let g = manager()?.GetWindowDesktopId(whwnd(w)).ok()?;
    let mut id = [0u8; 16];
    id[..4].copy_from_slice(&g.data1.to_le_bytes());
    id[4..6].copy_from_slice(&g.data2.to_le_bytes());
    id[6..8].copy_from_slice(&g.data3.to_le_bytes());
    id[8..].copy_from_slice(&g.data4);
    Some(id)
}

/// Every window that sits on a desktop's surface, as rectangles in fractions of the monitor at `origin` of size `screen` (the one
/// the panel is on), back to front, one list per desktop (`cur` is the current one): for the miniatures of Task view and Start.
/// The windows DWM cloaks for the shell are on another desktop: Windows names which one when it answers, and with two desktops it
/// can only be the other one. The bar's own desktops draw a hidden window where it was when the bar hid it.
pub(crate) unsafe fn miniatures_on(desks: &[Desktop], cur: usize, origin: (i32, i32), screen: (i32, i32)) -> desks::Tiles {
    if own() {
        let mut v = desks_win::miniatures(origin, screen);
        v.resize(desks.len(), Vec::new());
        return v;
    }
    struct Acc(Vec<HWND>);
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> i32 {
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if IsWindowVisible(h) != 0 && IsIconic(h) == 0 && GetWindow(h, GW_OWNER).is_null() && winrust_common::desktop::listed(GetWindowTextLengthW(h) > 0, ex) && crate::refresh::app_style(ex) {
            (*(lp as *mut Acc)).0.push(h);
        }
        1
    }
    let mut acc = Acc(Vec::new());
    EnumWindows(Some(each), &mut acc as *mut _ as LPARAM);
    let (sw, sh) = (screen.0.max(1) as f32, screen.1.max(1) as f32);
    let mut out = vec![Vec::new(); desks.len()];
    for &h in acc.0.iter().rev() {
        let (l, t, r, b) = ui::live::frame_of(h as isize);
        let (l, t, r, b) = (l - origin.0, t - origin.1, r - origin.0, b - origin.1);
        if r - l < 40 || b - t < 40 {
            continue;
        }
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(h, 14, &mut cloaked as *mut _ as *mut _, 4); // DWMWA_CLOAKED
        let at = if cloaked & 2 == 0 {
            (cloaked == 0).then_some(cur)
        } else {
            desktop_of(h).and_then(|d| desks.iter().position(|x| x.id == d)).or_else(|| (desks.len() == 2).then_some(1 - cur.min(1)))
        };
        if let (Some(i), Some(m)) = (at.filter(|&i| i < out.len()), on_screen((l, t, r, b), sw, sh)) {
            out[i].push((h as isize, m));
        }
    }
    out
}

/// A window's frame as fractions of the primary screen (left, top, width, height), or None when its centre is on another
/// monitor: the tile shows this screen only, and a window of the next monitor would be a zero-width ghost (or, when it spans
/// both, its whole picture squeezed into the part that is here). A window mostly here is cut at the screen's edges.
pub(crate) fn on_screen((l, t, r, b): (i32, i32, i32, i32), sw: f32, sh: f32) -> Option<(f32, f32, f32, f32)> {
    let (cx, cy) = ((l + r) as f32 / 2.0, (t + b) as f32 / 2.0);
    if !(0.0..sw).contains(&cx) || !(0.0..sh).contains(&cy) {
        return None;
    }
    let f = |v: i32, m: f32| (v as f32 / m).clamp(0.0, 1.0);
    let (x0, y0, x1, y1) = (f(l, sw), f(t, sh), f(r, sw), f(b, sh));
    Some((x0, y0, x1 - x0, y1 - y0))
}

// ---------------------------------------------------------------------------------------------------------------------
// One desktop operation at a time. Switching (`go`), adding (`add`) and closing (`close_windows`) all press Explorer's keys, and
// two of them at once would press over each other: a second request is refused while one runs, and a closing that sees another
// request arrive gives up (no F4), since whoever asked is about to move the user.

const OP_SWITCH: u8 = 1;
const OP_ADD: u8 = 2;
const OP_CLOSE: u8 = 3;

/// Who runs a desktop operation now, and whether a closing has been asked to stop. Process-wide: every bar, the launcher and
/// Task view get here through the same functions.
struct Ops {
    running: AtomicU8,
    interrupt: AtomicBool,
}

impl Ops {
    const fn new() -> Self {
        Self { running: AtomicU8::new(0), interrupt: AtomicBool::new(false) }
    }

    /// Takes the guard for `op`. False: another operation holds it (a closing under way is told to stop).
    fn begin(&self, op: u8) -> bool {
        match self.running.compare_exchange(0, op, SeqCst, SeqCst) {
            Ok(_) => {
                self.interrupt.store(false, SeqCst);
                true
            }
            Err(held) => {
                if held == OP_CLOSE {
                    self.interrupt.store(true, SeqCst);
                }
                false
            }
        }
    }

    fn end(&self) {
        self.running.store(0, SeqCst);
    }
}

static OPS: Ops = Ops::new();

/// Win, Ctrl, Alt or Shift is physically down: a key we press now would be taken for another shortcut (Alt+Win+Ctrl+Left is
/// not Explorer's), and our key-ups would let go of a modifier the user still holds.
unsafe fn modifiers_held() -> bool {
    [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(|vk| GetAsyncKeyState(vk as i32) < 0)
}

/// Timer ticks (90 ms) a switch or a closing is waited for before the sequence gives up (a held modifier counts too).
const WAIT_TICKS: u32 = 20;

static STEPS: AtomicI32 = AtomicI32::new(0);
static STEP_BLOCKED: AtomicU32 = AtomicU32::new(0);

/// Switches to desktop `to` from `from`: the bar's own at once; Windows' the way the shortcut does, one press per tick of timer 11.
pub(crate) unsafe fn go(from: usize, to: usize) {
    if own() {
        desks_win::switch(to);
        return;
    }
    if from == to || !OPS.begin(OP_SWITCH) {
        return;
    }
    STEPS.store(to as i32 - from as i32, SeqCst);
    STEP_BLOCKED.store(0, SeqCst);
    SetTimer(BAR.load(Relaxed) as HWND, 11, 90, None);
}

/// Timer 11: the next press of the switch (while a modifier is held it waits, and after the same time as a closing it gives up).
pub(crate) unsafe fn step(bar: HWND) {
    let n = STEPS.load(SeqCst);
    let held = n != 0 && modifiers_held();
    if held && STEP_BLOCKED.fetch_add(1, SeqCst) < WAIT_TICKS {
        return;
    }
    if n == 0 || held {
        STEPS.store(0, SeqCst);
        KillTimer(bar, 11);
        OPS.end();
        return;
    }
    STEP_BLOCKED.store(0, SeqCst);
    STEPS.store(n - n.signum(), SeqCst);
    keys(&[VK_LWIN, 0x11, if n > 0 { 0x27 } else { 0x25 }]); // Win+Ctrl+Right / Left
}

/// A new desktop, and the user goes to it (Windows': Win+Ctrl+D).
pub(crate) unsafe fn add() {
    if own() {
        desks_win::create_and_go();
        return;
    }
    if !OPS.begin(OP_ADD) {
        return;
    }
    if !modifiers_held() {
        keys(&[VK_LWIN, 0x11, 0x44]);
    }
    OPS.end();
}

/// Windows' desktops from the registry, in order, and the current one.
unsafe fn registry_state() -> Option<(Vec<Id>, Id)> {
    let ids: Vec<Id> = reg_value(VD_KEY, "VirtualDesktopIDs")?.as_chunks::<16>().0.to_vec();
    let cur = <Id>::try_from(reg_value(VD_KEY, "CurrentVirtualDesktop")?.as_slice()).ok()?;
    ids.contains(&cur).then_some((ids, cur))
}

// ---------------------------------------------------------------------------------------------------------------------
// Closing one of Windows' own desktops. Explorer closes only the CURRENT desktop (Win+Ctrl+F4; its windows go to the neighbour),
// so the bar goes to the one that is to be closed, presses that, and goes back to where the user was. It never trusts a key to
// have worked or the user to keep still: it names the desktop by its GUID (a list can change under a tile), looks at the registry
// before every step, and sends F4 only after looking AGAIN, in the same tick, and finding the target in front.
// `Closer` is the plan and the waiting as plain data (no keys, no registry); `close_windows` and `close_step` are its driver.

/// What the driver saw this tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Seen {
    /// The desktops in order and the current one (the registry's).
    pub ids: Vec<Id>,
    pub cur: Id,
    /// The desktop a second witness puts the user on (the window in front, which Windows says is on the current desktop), if there
    /// is one to ask.
    pub witness: Option<Id>,
    /// A modifier key is physically down.
    pub mods: bool,
    /// Another desktop operation was asked for meanwhile.
    pub interrupted: bool,
}

/// What closing desktop `target` takes when `cur` is the current one: the presses to get there (+ right, - left) and the desktop
/// the user was on (None: it was that very desktop, and Explorer's choice stays). None when there is nothing to close: the last
/// desktop stays, and a GUID that is not in the list is a stale tile.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ClosePlan {
    pub go: i32,
    pub back: Option<Id>,
}

pub(crate) fn plan_close(ids: &[Id], cur: Id, target: Id) -> Option<ClosePlan> {
    let (c, t) = (ids.iter().position(|i| *i == cur)?, ids.iter().position(|i| *i == target)?);
    (ids.len() >= 2).then_some(ClosePlan { go: t as i32 - c as i32, back: (t != c).then_some(cur) })
}

/// What the driver does on a tick.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum Act {
    Wait,
    Left,
    Right,
    /// Win+Ctrl+F4: only ever returned when a second look, in the same tick, found the target desktop in front.
    Close,
    /// The sequence is over (true: as planned).
    Done(bool),
}

/// One stretch of the way: the desktop to be on at its end, the presses still to send (known at its first tick) and how long
/// the arrival has been waited for.
struct Leg {
    goal: Id,
    left: Option<i32>,
    waited: u32,
}

enum Walk {
    Arrived,
    Do(Act),
    /// A modifier is down: nothing is sent now.
    Held,
    TimedOut,
    /// The goal or the current desktop is not in the list.
    Lost,
}

impl Leg {
    fn new(goal: Id) -> Self {
        Self { goal, left: None, waited: 0 }
    }

    fn walk(&mut self, ids: &[Id], cur: Id, mods: bool) -> Walk {
        let (Some(at), Some(goal)) = (ids.iter().position(|i| *i == cur), ids.iter().position(|i| *i == self.goal)) else { return Walk::Lost };
        let left = *self.left.get_or_insert(goal as i32 - at as i32);
        if left != 0 {
            if mods {
                return Walk::Held;
            }
            self.left = Some(left - left.signum());
            return Walk::Do(if left > 0 { Act::Right } else { Act::Left });
        }
        if cur == self.goal {
            return Walk::Arrived;
        }
        self.waited += 1;
        if self.waited > WAIT_TICKS { Walk::TimedOut } else { Walk::Do(Act::Wait) }
    }
}

enum Phase {
    /// To the desktop that is to go.
    Forward,
    /// Win+Ctrl+F4 is sent: waiting for the list to be one shorter.
    Closing,
    /// Back to where the user was.
    Back,
}

pub(crate) struct Closer {
    /// The list the sequence was made for; a different list (a desktop added, closed or moved by somebody else) stops it.
    start: Vec<Id>,
    /// The list that is expected now.
    expect: Vec<Id>,
    target: Id,
    orig: Id,
    /// The desktops from where we came to the target: the current one is nowhere else while the sequence walks forward.
    path: Vec<Id>,
    back: Option<Id>,
    phase: Phase,
    leg: Leg,
    waited: u32,
    blocked: u32,
    /// The closing happened as planned (false after a give-up).
    ok: bool,
}

impl Closer {
    /// None: nothing to close (see [`plan_close`]).
    pub(crate) fn new(ids: &[Id], cur: Id, target: Id) -> Option<Self> {
        let plan = plan_close(ids, cur, target)?;
        let (c, t) = (ids.iter().position(|i| *i == cur)?, ids.iter().position(|i| *i == target)?);
        let path = ids[c.min(t)..=c.max(t)].to_vec();
        Some(Self { start: ids.to_vec(), expect: ids.to_vec(), target, orig: cur, path, back: plan.back, phase: Phase::Forward, leg: Leg::new(target), waited: 0, blocked: 0, ok: true })
    }

    /// A key is due but a modifier is down: wait, and give up when it takes too long.
    fn held(&mut self) -> Act {
        self.blocked += 1;
        if self.blocked > WAIT_TICKS { Act::Done(false) } else { Act::Wait }
    }

    fn send(&mut self, a: Act) -> Act {
        self.blocked = 0;
        a
    }

    /// The next thing to do, given what was seen this tick. `again` looks once more (it is called, at most once, when the target
    /// desktop is about to be closed): F4 is returned only if that second look agrees, so a switch that happened after the first
    /// look closes nothing.
    pub(crate) fn tick(&mut self, now: &Seen, again: &mut dyn FnMut() -> Option<Seen>) -> Act {
        if now.interrupted {
            return Act::Done(false);
        }
        match self.phase {
            Phase::Forward => {
                // somebody else's switch (or edit of the list) is not ours to go on from
                if now.ids != self.start || !self.path.contains(&now.cur) {
                    return Act::Done(false);
                }
                match self.leg.walk(&now.ids, now.cur, now.mods) {
                    Walk::Do(a) => self.send(a),
                    Walk::Held => self.held(),
                    Walk::Arrived => {
                        let Some(f) = again() else { return Act::Done(false) };
                        if f.interrupted || f.ids != self.start || f.cur != self.target || f.witness.is_some_and(|w| w != self.target) {
                            return Act::Done(false);
                        }
                        if f.mods {
                            return self.held();
                        }
                        self.phase = Phase::Closing;
                        self.send(Act::Close)
                    }
                    // never got there: no F4 (it would close whatever desktop we are on); go back to where the user was
                    Walk::TimedOut => {
                        (self.ok, self.phase, self.leg) = (false, Phase::Back, Leg::new(self.orig));
                        Act::Wait
                    }
                    Walk::Lost => Act::Done(false),
                }
            }
            Phase::Closing => {
                let mut after = self.start.clone();
                after.retain(|i| *i != self.target);
                if now.ids == after {
                    self.expect = after;
                    return match self.back {
                        Some(b) => {
                            (self.phase, self.leg) = (Phase::Back, Leg::new(b));
                            Act::Wait
                        }
                        None => Act::Done(true),
                    };
                }
                self.waited += 1;
                if now.ids != self.start || self.waited > WAIT_TICKS { Act::Done(false) } else { Act::Wait }
            }
            Phase::Back => {
                if now.ids != self.expect {
                    return Act::Done(false);
                }
                match self.leg.walk(&now.ids, now.cur, now.mods) {
                    Walk::Do(a) => self.send(a),
                    Walk::Held => self.held(),
                    Walk::Arrived => Act::Done(self.ok),
                    Walk::TimedOut | Walk::Lost => Act::Done(false),
                }
            }
        }
    }
}

static CLOSER: Mutex<Option<Closer>> = Mutex::new(None);

pub(crate) const CLOSE_TIMER: usize = 15;

/// The desktop the window in front is on, when Windows says that window is on the current desktop and the desktop is in the
/// list: a second witness besides the registry. (The bar's own windows cannot be one: a window is on one desktop, whichever it is
/// now, and the bar's does not follow the user; a window in front that Windows pins to all desktops answers with none of ours.)
unsafe fn witness(ids: &[Id]) -> Option<Id> {
    let w = GetForegroundWindow();
    if w.is_null() || !manager()?.IsWindowOnCurrentVirtualDesktop(whwnd(w)).ok()?.as_bool() {
        return None;
    }
    desktop_of(w).filter(|d| ids.contains(d))
}

unsafe fn seen() -> Option<Seen> {
    let (ids, cur) = registry_state()?;
    Some(Seen { witness: witness(&ids), ids, cur, mods: modifiers_held(), interrupted: OPS.interrupt.load(SeqCst) })
}

/// Starts closing Windows' desktop `target` (a GUID, from the tile that was clicked; false: nothing to do, or another desktop
/// operation is under way). The caller has closed Task view, which does not survive the switching; [`close_step`] opens it again.
pub(crate) unsafe fn close_windows(target: Id) -> bool {
    if own() || !OPS.begin(OP_CLOSE) {
        return false;
    }
    let Some(c) = seen().and_then(|s| Closer::new(&s.ids, s.cur, target)) else {
        OPS.end();
        return false;
    };
    *CLOSER.lock().unwrap_or_else(PoisonError::into_inner) = Some(c);
    SetTimer(BAR.load(Relaxed) as HWND, CLOSE_TIMER, 90, None);
    true
}

/// The close timer: the next key of the sequence, or its end.
pub(crate) unsafe fn close_step(bar: HWND) {
    let act = {
        let mut guard = CLOSER.lock().unwrap_or_else(PoisonError::into_inner);
        guard.as_mut().map(|c| match seen() {
            Some(now) => c.tick(&now, &mut || seen()),
            None => Act::Done(false),
        })
    };
    match act {
        Some(Act::Wait) => {}
        Some(Act::Left) => keys(&[VK_LWIN, 0x11, 0x25]),
        Some(Act::Right) => keys(&[VK_LWIN, 0x11, 0x27]),
        Some(Act::Close) => keys(&[VK_LWIN, 0x11, 0x73]), // Win+Ctrl+F4
        Some(Act::Done(_)) | None => {
            KillTimer(bar, CLOSE_TIMER);
            *CLOSER.lock().unwrap_or_else(PoisonError::into_inner) = None;
            OPS.end();
            wins::taskview_again(); // the tiles as they are now
        }
    }
}

/// Puts window `w` on desktop `i` (the bar's own desktops only, see [`can_move`]).
pub(crate) unsafe fn move_window(w: HWND, i: usize) -> bool {
    own() && desks_win::move_window(w, i)
}

/// Puts window `w` on a new desktop at the end, staying where the user is (the bar's own desktops only).
pub(crate) unsafe fn move_to_new(w: HWND) -> bool {
    own() && desks_win::move_to_new(w)
}

/// Gives desktop `i` a name ("" for the default one; the bar's own desktops only).
pub(crate) unsafe fn rename(i: usize, name: &str) -> bool {
    own() && desks_win::rename(i, name)
}

/// Moves desktop `from` to the place of `to` (the bar's own desktops only).
pub(crate) unsafe fn reorder(from: usize, to: usize) -> bool {
    own() && desks_win::reorder(from, to)
}

/// Deletes desktop `i`; its windows go to its neighbour (the bar's own desktops only).
pub(crate) unsafe fn remove(i: usize) -> bool {
    own() && desks_win::remove(i)
}

#[cfg(test)]
mod tests {
    use super::{Act, Closer, Id, Ops, Seen};

    fn id(n: u8) -> Id {
        let mut i = [0u8; 16];
        i[0] = n;
        i
    }

    fn ids(n: u8) -> Vec<Id> {
        (1..=n).map(id).collect()
    }

    /// What Explorer does, as far as the sequence can tell: the keys move the current desktop (not past the ends), F4 closes it
    /// and lands on its left neighbour (the first desktop: the one that takes its place); the registry answers `lag` ticks late.
        struct Fake {
        list: Vec<Id>,
        cur: usize,
        lag: usize,
        seen: Vec<(Vec<Id>, usize)>,
        closed: Vec<Id>,
        keys: usize,
        mods: bool,
        witness: Option<Id>,
    }

    impl Fake {
        fn new(n: u8, cur: usize, lag: usize) -> Self {
            Self { list: ids(n), cur, lag, seen: Vec::new(), closed: Vec::new(), keys: 0, mods: false, witness: None }
        }

        fn apply(&mut self, a: Act) {
            match a {
                Act::Left => self.cur = self.cur.saturating_sub(1),
                Act::Right => self.cur = (self.cur + 1).min(self.list.len() - 1),
                Act::Close => {
                    self.closed.push(self.list.remove(self.cur));
                    self.cur = self.cur.saturating_sub(1);
                }
                _ => {}
            }
        }

        /// The registry as the bar sees it this tick (with the lag).
        fn registry(&mut self) -> Seen {
            self.seen.push((self.list.clone(), self.cur));
            let (ids, cur) = self.seen[self.seen.len().saturating_sub(1 + self.lag)].clone();
            Seen { cur: *ids.get(cur).unwrap_or(&ids[0]), ids, witness: self.witness, mods: self.mods, interrupted: false }
        }

        /// The second look: the registry as it is right now.
        fn now(&self) -> Seen {
            Seen { ids: self.list.clone(), cur: self.list[self.cur], witness: self.witness, mods: self.mods, interrupted: false }
        }
    }

    /// What a run came to: the desktops closed, where the user is, how it ended, the keys sent.
    struct Run {
        closed: Vec<Id>,
        at: Id,
        ok: bool,
        keys: usize,
    }

    /// Runs the sequence to its end against the fake (`stuck`: Explorer ignores the arrows). `before(tick, fake)` is somebody else
    /// acting before a tick's first look, `between(tick, fake)` after it and before the second.
    fn run_with(x: &mut Fake, target: u8, stuck: bool, before: &mut dyn FnMut(usize, &mut Fake), between: &mut dyn FnMut(usize, &mut Fake)) -> Run {
        let mut c = Closer::new(&x.list.clone(), x.list[x.cur], id(target)).expect("a plan");
        for tick in 0..300 {
            before(tick, x);
            let now = x.registry();
            let act = c.tick(&now, &mut || {
                between(tick, x);
                Some(x.now())
            });
            match act {
                Act::Done(ok) => return Run { closed: x.closed.clone(), at: x.list[x.cur], ok, keys: x.keys },
                Act::Wait => {}
                a => {
                    x.keys += 1;
                    if a == Act::Close {
                        assert_eq!(x.list[x.cur], id(target), "F4 pressed on a desktop that is not the target");
                    }
                    if !stuck || a == Act::Close {
                        x.apply(a);
                    }
                }
            }
        }
        panic!("the sequence never ended");
    }

    fn run(n: u8, cur: usize, target: u8, lag: usize) -> Run {
        run_with(&mut Fake::new(n, cur, lag), target, false, &mut |_, _| {}, &mut |_, _| {})
    }

    #[test]
    fn the_plan_goes_to_the_desktop_and_comes_back() {
        use super::{ClosePlan, plan_close};
        let l = ids(4);
        assert_eq!(plan_close(&l, id(3), id(3)), Some(ClosePlan { go: 0, back: None }), "the current one: Explorer's choice stays");
        assert_eq!(plan_close(&l, id(3), id(2)), Some(ClosePlan { go: -1, back: Some(id(3)) }));
        assert_eq!(plan_close(&l, id(2), id(3)), Some(ClosePlan { go: 1, back: Some(id(2)) }));
        assert_eq!(plan_close(&l, id(4), id(1)), Some(ClosePlan { go: -3, back: Some(id(4)) }), "the first from the last");
        assert_eq!(plan_close(&l, id(1), id(4)), Some(ClosePlan { go: 3, back: Some(id(1)) }), "the last from the first");
        assert_eq!(plan_close(&ids(1), id(1), id(1)), None, "the last desktop stays");
        assert_eq!(plan_close(&l, id(1), id(9)), None, "a tile whose desktop is gone");
        assert_eq!(plan_close(&l, id(9), id(1)), None, "a current one that is not in the list");
    }

    #[test]
    fn closing_the_current_desktop_presses_only_f4() {
        let r = run(3, 1, 2, 0);
        assert_eq!((r.closed, r.ok, r.keys), (vec![id(2)], true, 1));
    }

    #[test]
    fn a_desktop_left_or_right_of_the_current_closes_and_the_user_comes_back() {
        for lag in [0, 3] {
            let r = run(4, 2, 2, lag); // desktop 2 (index 1), left of the user's (3)
            assert_eq!((r.closed, r.at, r.ok), (vec![id(2)], id(3), true), "the user is on the desktop they were on (lag {lag})");
            let r = run(4, 1, 3, lag); // right of it
            assert_eq!((r.closed, r.at, r.ok), (vec![id(3)], id(2), true), "(lag {lag})");
        }
    }

    #[test]
    fn the_first_and_the_last_desktop_close() {
        for (n, cur, target) in [(4u8, 3usize, 1u8), (4, 0, 4), (4, 2, 1), (2, 1, 1), (2, 0, 2)] {
            let start = id(cur as u8 + 1);
            let r = run(n, cur, target, 1);
            assert_eq!((r.closed, r.ok), (vec![id(target)], true), "{n} desktops, on {cur}, closing {target}");
            if start != id(target) {
                assert_eq!(r.at, start, "back where the user was");
            }
        }
    }

    #[test]
    fn the_only_desktop_is_never_closed() {
        assert!(Closer::new(&ids(1), id(1), id(1)).is_none());
        assert!(Closer::new(&ids(3), id(1), id(7)).is_none(), "a GUID that is not in the list");
    }

    #[test]
    fn a_switch_that_never_happens_sends_no_f4() {
        let mut x = Fake::new(4, 2, 0);
        let r = run_with(&mut x, 1, true, &mut |_, _| {}, &mut |_, _| {});
        assert!(r.closed.is_empty(), "F4 would have closed the wrong desktop");
        assert!(!r.ok);
        assert_eq!(r.keys, 2, "it tried the two arrows it needed, and nothing else");
        let mut c = Closer::new(&ids(4), id(3), id(1)).unwrap();
        let mut s = Fake::new(4, 2, 0).now();
        s.cur = id(9); // the registry names a desktop that is not in the list
        assert_eq!(c.tick(&s, &mut || None), Act::Done(false));
    }

    #[test]
    fn a_switch_between_the_look_and_f4_closes_nothing() {
        // the user (or anything) changes desktop after the tick's first look: the second look sees it and F4 is not sent
        let mut x = Fake::new(4, 2, 0);
        let r = run_with(&mut x, 1, false, &mut |_, _| {}, &mut |_, w| w.cur = 3);
        assert!(r.closed.is_empty() && !r.ok, "the visible desktop must not be closed");
    }

    #[test]
    fn a_second_witness_that_disagrees_stops_f4() {
        let mut x = Fake::new(4, 2, 0);
        let r = run_with(&mut x, 1, false, &mut |_, _| {}, &mut |_, w| w.witness = Some(id(4)));
        assert!(r.closed.is_empty() && !r.ok);
        // one that agrees (or has nothing to say) lets it through
        let mut x = Fake::new(4, 2, 0);
        let r = run_with(&mut x, 1, false, &mut |_, _| {}, &mut |_, w| w.witness = Some(id(1)));
        assert_eq!((r.closed, r.ok), (vec![id(1)], true));
    }

    #[test]
    fn somebody_switching_off_the_path_cancels_the_sequence() {
        // on 3 of 4, closing 2: the path is 2..3. The user jumps to 4 after the first press.
        let mut x = Fake::new(4, 2, 0);
        let r = run_with(&mut x, 2, false, &mut |t, f| if t == 1 { f.cur = 3 }, &mut |_, _| {});
        assert!(r.closed.is_empty() && !r.ok);
        assert_eq!(r.keys, 1, "nothing was pressed after the jump");
    }

    #[test]
    fn somebody_switching_along_the_path_never_gets_a_desktop_closed_but_the_target() {
        // a jump to another desktop of the path: the walk may fall short or go on, but only the target is ever closed (the fake's
        // assert checks every F4)
        for jump in 0..3 {
            let mut x = Fake::new(5, 4, 0);
            let r = run_with(&mut x, 1, false, &mut |t, f| if t == 2 { f.cur = jump }, &mut |_, _| {});
            assert!(r.closed.is_empty() || r.closed == vec![id(1)], "jump to {jump}: {:?}", r.closed);
        }
    }

    #[test]
    fn a_list_that_changed_stops_the_sequence() {
        let mut c = Closer::new(&ids(4), id(3), id(1)).unwrap();
        let mut s = Fake::new(4, 2, 0).now();
        assert_eq!(c.tick(&s, &mut || None), Act::Left);
        s.ids.push(id(5)); // a desktop was added meanwhile
        s.cur = id(2);
        assert_eq!(c.tick(&s, &mut || None), Act::Done(false), "nothing is closed");
        // the target itself gone (closed by somebody) or the order changed
        let mut c = Closer::new(&ids(4), id(3), id(1)).unwrap();
        let mut s = Fake::new(4, 2, 0).now();
        s.ids.swap(0, 3);
        assert_eq!(c.tick(&s, &mut || None), Act::Done(false));
        let mut c = Closer::new(&ids(4), id(3), id(1)).unwrap();
        let mut s = Fake::new(4, 2, 0).now();
        s.ids.remove(0);
        assert_eq!(c.tick(&s, &mut || None), Act::Done(false));
    }

    #[test]
    fn a_held_modifier_holds_every_key_and_a_long_hold_gives_up_without_f4() {
        // held for good: nothing is sent, and the sequence ends
        let mut x = Fake::new(4, 2, 0);
        let r = run_with(&mut x, 1, false, &mut |_, f| f.mods = true, &mut |_, _| {});
        assert_eq!((r.keys, r.closed.len(), r.ok), (0, 0, false));
        // held for a few ticks then let go: the same sequence goes through
        let mut x = Fake::new(4, 2, 0);
        let r = run_with(&mut x, 1, false, &mut |t, f| f.mods = t < 5, &mut |_, _| {});
        assert_eq!((r.closed, r.ok), (vec![id(1)], true));
        // pressed just for the second look: F4 waits too
        let mut x = Fake::new(4, 2, 0);
        let r = run_with(&mut x, 1, false, &mut |_, _| {}, &mut |t, f| f.mods = t < 25);
        assert!(r.closed.len() <= 1 && r.keys >= 1);
    }

    #[test]
    fn another_operation_asked_for_meanwhile_cancels_the_closing() {
        let mut c = Closer::new(&ids(3), id(2), id(1)).unwrap();
        let mut s = Fake::new(3, 1, 0).now();
        s.interrupted = true;
        assert_eq!(c.tick(&s, &mut || None), Act::Done(false));
    }

    #[test]
    fn one_desktop_operation_at_a_time() {
        let ops = Ops::new();
        assert!(ops.begin(super::OP_SWITCH));
        assert!(!ops.begin(super::OP_CLOSE), "a second request is refused");
        assert!(!ops.interrupt.load(std::sync::atomic::Ordering::SeqCst), "a switch is not interrupted");
        ops.end();
        assert!(ops.begin(super::OP_CLOSE));
        assert!(!ops.begin(super::OP_ADD));
        assert!(ops.interrupt.load(std::sync::atomic::Ordering::SeqCst), "a closing is told to give up");
        ops.end();
        assert!(ops.begin(super::OP_ADD) && !ops.interrupt.load(std::sync::atomic::Ordering::SeqCst), "a new operation starts clean");
    }

    #[test]
    fn our_own_ids_are_told_apart_from_windows_guids() {
        let a = super::own_id(3);
        assert_eq!(&a[..8], &[3, 0, 0, 0, b'W', b'R', b'd', b'k']);
        assert_ne!(super::own_id(3), super::own_id(4));
    }

    #[test]
    fn windows_of_other_monitors_stay_off_the_tile() {
        let s = |f: (i32, i32, i32, i32)| super::on_screen(f, 1000.0, 500.0);
        assert_eq!(s((100, 50, 500, 250)), Some((0.1, 0.1, 0.4, 0.4)));
        assert_eq!(s((-800, 0, -100, 300)), None); // left of the primary monitor
        assert_eq!(s((1100, 0, 1900, 300)), None); // right of it
        assert_eq!(s((-100, -100, 300, 100)), Some((0.0, 0.0, 0.3, 0.2))); // mostly here: cut at the edge
    }

    #[test]
    fn the_list_has_a_current_desktop_and_windows_have_one() {
        unsafe {
            let _ = super::CoInitializeEx(None, super::COINIT_APARTMENTTHREADED);
            let (list, cur) = super::desktops();
            assert!(!list.is_empty() && cur < list.len());
            println!("{} desktops, current {}: {:?}", list.len(), cur, list.iter().map(|d| (&d.name, &d.wallpaper)).collect::<Vec<_>>());
            let mini = super::miniatures_on(&list, cur, (0, 0), (1920, 1080));
            println!("miniatures per desktop: {:?}", mini.iter().map(Vec::len).collect::<Vec<_>>());
            assert_eq!(mini.len(), list.len());
        }
    }

    #[test]
    fn guids_are_written_the_way_the_registry_names_them() {
        let id = [0x33, 0xD8, 0x47, 0x6D, 0xB8, 0xAD, 0x72, 0x4B, 0xBD, 0x6D, 0xDD, 0x27, 0xCC, 0xE9, 0x81, 0x14];
        assert_eq!(super::guid_text(&id), "{6D47D833-ADB8-4B72-BD6D-DD27CCE98114}");
    }
}
