//! The window: what the pointer and the keyboard do, the worker threads that read the tree and do the actions, the settings file.
//! `view/draw.rs` draws the caption, the categories and the list, `view/side.rs` the card of a device, `view/demo.rs` has the
//! design's states.
//!
//! Keys: Up, Down, Home and End walk the list; F5 scans for hardware changes; Ctrl+F goes to the search and Esc empties it;
//! Shift+F10 or the menu key open the device's menu; Tab walks every control.
//!
//! At rest nothing runs: a worker thread lives for one reading or one action and ends; a change of the device tree arrives as a
//! message and is read once things have been quiet for a moment.
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use windows_sys::Win32::UI::WindowsAndMessaging::WM_APP;
use winrust_ui::anim::now_ms;
use winrust_ui::core::App;
use winrust_ui::frame::{Button, Cx, Frame, Id, Mods};
use winrust_ui::gfx::{Canvas, Rect};
use winrust_ui::widgets::field;
use winrust_ui::widgets::field_model::TextField;
use winrust_ui::widgets::overlay::{Dialog, MenuItem};
use winrust_ui::widgets::scroll;
use winrust_ui::widgets::scroll_model::Scroll;

use crate::guard::{self, Act, Done, Fail, Verdict};
use crate::model::{self, Cat, Dev, Kind, Pick, St, Stamp};
use crate::store::{self, Saved};
use crate::{shell, sys, texts};

pub mod demo;
mod draw;
mod side;

// the window's items
const ID_SEARCH: Id = 1; // and 2, its clear button
const ID_SCAN: Id = 3;
const ID_VIEW: Id = 4;
const ID_ADMIN: Id = 5;
const ID_MORE: Id = 6;
const ID_EVENTS: Id = 7;
const ID_COPY: Id = 8;
/// An item only a render has: its click opens what a state of the design shows (a menu at a point, a question, the restart toast).
const ID_DEMO: Id = 9;
const ID_HW_ROW: Id = 10;
const ID_NAV_AREA: Id = 20; // 21: its bar
const ID_LIST_AREA: Id = 22;
const ID_SIDE_AREA: Id = 24;
/// The card's buttons.
const ID_ACT: Id = 30;
const ID_NAV: Id = 100;
const ID_HEAD: Id = 1000;
const ID_ROW: Id = 10_000;

const MENU_ACTS: u32 = 1;
const MENU_VIEW: u32 = 2;
const DLG_ASK: u32 = 3;
const DLG_INFO: u32 = 4;
const TOAST_RESTART: u32 = 5;

/// Menu values: an action is its place in `ACTS`.
const ACTS: [Act; 5] = [Act::Enable, Act::Disable, Act::Update, Act::Rollback, Act::Uninstall];
const V_COPY: usize = 10;
const V_GONE: usize = 20;
const V_SCAN: usize = 21;

/// A worker finished: what it found is in the inbox.
const WM_WORK: u32 = WM_APP + 1;
/// How long the tree must be quiet after a change before it is read again.
const SETTLE_MS: u64 = 700;
/// Toasts stand above the status bar (`.toast{bottom:44px}`).
const TOAST_BOTTOM: f32 = 44.0;

/// The window's size (the design's 1060 x 660) and the least it can be.
pub const SIZE: (f32, f32) = (1060.0, 660.0);
const MIN: (f32, f32) = (900.0, 540.0);

enum Msg {
    Tree(Vec<Dev>),
    Did(Act, Result<Done, Fail>),
    Scanned(Result<(), Fail>),
}

/// What a state of the design opens over the window.
#[derive(Clone, Copy, Debug)]
enum Opening {
    Menu(f32, f32),
    Ask(Act),
    Restart,
}

pub struct View {
    devs: Vec<Dev>,
    loaded: bool,
    pick: Pick,
    show_gone: bool,
    q: TextField,
    admin: bool,
    machine: String,
    today: Stamp,
    scanning: bool,
    /// The system is read and changed; false in a render or a test.
    live: bool,
    path: Option<PathBuf>,
    hwnd: isize,
    inbox: Arc<Mutex<Vec<Msg>>>,
    reading: bool,
    read_again: bool,
    /// A change of the tree waits to be read until then.
    change_due: Option<u64>,
    asking: Option<(Act, String)>,
    nav_s: Scroll,
    list_s: Scroll,
    side_s: Scroll,
    // what the last frame drew, for the clicks and the keys
    navs: Vec<Cat>,
    heads: Vec<String>,
    flat: Vec<usize>,
    row_top: Vec<f32>,
    more_r: Rect,
    view_r: Rect,
    side_h: f32,
    opening: Option<Opening>,
    clicks: Vec<Id>,
}

impl View {
    fn new(devs: Vec<Dev>, saved: Saved, admin: bool, machine: String, today: Stamp) -> Self {
        Self {
            loaded: !devs.is_empty(),
            devs,
            pick: saved.pick,
            show_gone: saved.show_gone,
            q: TextField::new(),
            admin,
            machine,
            today,
            scanning: false,
            live: false,
            path: None,
            hwnd: 0,
            inbox: Arc::default(),
            reading: false,
            read_again: false,
            change_due: None,
            asking: None,
            nav_s: Scroll::default(),
            list_s: Scroll::default(),
            side_s: Scroll::default(),
            navs: Vec::new(),
            heads: Vec::new(),
            flat: Vec::new(),
            row_top: Vec::new(),
            more_r: Rect::new(0.0, 0.0, 0.0, 0.0),
            view_r: Rect::new(0.0, 0.0, 0.0, 0.0),
            side_h: 0.0,
            opening: None,
            clicks: Vec::new(),
        }
    }

    /// The window as the user left it; the tree is read once the window is there.
    pub fn live(path: PathBuf) -> Self {
        let machine = std::env::var("COMPUTERNAME").unwrap_or_default();
        let mut v = Self::new(Vec::new(), store::load(&path), shell::is_admin(), machine, sys::now());
        (v.live, v.path) = (true, Some(path));
        v
    }

    fn save(&self) {
        if let Some(p) = &self.path {
            let _ = store::save(&Saved { show_gone: self.show_gone, pick: self.pick.clone() }, p); // a full disk costs the settings only
        }
    }

    fn searching(&self) -> bool {
        !self.q.text.trim().is_empty()
    }

    fn visible(&self) -> Vec<usize> {
        model::visible(&self.devs, self.show_gone, &self.q.text)
    }

    /// The device the card shows: the chosen one, if it is in view.
    fn current(&self) -> Option<usize> {
        let id = self.pick.sel.as_ref()?;
        self.visible().into_iter().find(|&i| &self.devs[i].id == id)
    }

    fn select(&mut self, i: usize) {
        self.pick.sel = Some(self.devs[i].id.clone());
        self.side_s = Scroll::default();
        self.save();
    }

    /// A category from the left (or a heading of the list): its first device is chosen, the search is emptied.
    fn go(&mut self, cat: Cat) {
        self.q.set_text("");
        let vis = self.visible();
        let first = model::listing(&self.devs, &vis, &cat, false).into_iter().find_map(|(_, v)| v.first().copied());
        self.pick.cat = cat;
        self.list_s = Scroll::default();
        match first {
            Some(i) => self.select(i),
            None => self.save(),
        }
    }

    /// Runs `job` on a thread of its own; what it answers comes back as `WM_WORK`.
    fn spawn(&self, job: impl FnOnce() -> Msg + Send + 'static) {
        let (inbox, hwnd) = (Arc::clone(&self.inbox), self.hwnd);
        std::thread::spawn(move || {
            let m = job();
            if let Ok(mut q) = inbox.lock() {
                q.push(m);
            }
            winrust_ui::window::post(hwnd, WM_WORK, 0, 0);
        });
    }

    fn reload(&mut self) {
        if !self.live {
            return;
        }
        if self.reading {
            self.read_again = true;
            return;
        }
        self.reading = true;
        self.spawn(|| Msg::Tree(sys::read_all()));
    }

    fn scan(&mut self, cx: &mut Cx) {
        if self.scanning {
            return;
        }
        self.scanning = true;
        cx.invalidate();
        if self.live {
            let hwnd = self.hwnd;
            self.spawn(move || Msg::Scanned(guard::scan(&mut sys::Real { hwnd })));
        }
    }

    /// The user asked for `a` on the card's device: by the rules, it is done, asked about, refused or needs rights.
    fn ask(&mut self, a: Act, cx: &mut Cx) {
        let Some(i) = self.current() else { return };
        let d = &self.devs[i];
        let dialog = |title: String, text: String, buttons: &[&str], danger: bool| Dialog { width: 440.0, danger, ..Dialog::new(title, text, buttons) };
        match guard::verdict(d, a, self.admin) {
            Verdict::NotNow => {}
            Verdict::NeedsAdmin => cx.toast_at(texts::needs_admin(), None, TOAST_BOTTOM),
            Verdict::Protected => cx.dialog(DLG_INFO, dialog(texts::protected_title().into(), texts::protected_text(&d.name), &[texts::got_it()], false)),
            Verdict::Go => {
                let id = d.id.clone();
                self.start(a, id, cx);
            }
            Verdict::Ask => {
                let (title, text, ok) = match a {
                    Act::Disable => (texts::disable_title(&d.name), texts::disable_text(model::kind(&d.class) == Kind::Net).to_string(), texts::disable_ok()),
                    Act::Rollback => (texts::rollback_title().into(), texts::rollback_text(&d.name, d.driver.as_ref().map_or("", |x| &x.version)), texts::rollback_ok()),
                    _ => (texts::uninstall_title(&d.name), texts::uninstall_text().into(), texts::uninstall_ok()),
                };
                self.asking = Some((a, d.id.clone()));
                cx.dialog(DLG_ASK, dialog(title, text, &[texts::cancel(), ok], a == Act::Uninstall));
            }
        }
    }

    /// Does `a` on a worker thread: `guard::run` asks the rules again of the device as it is now.
    fn start(&mut self, a: Act, id: String, cx: &mut Cx) {
        if !self.live {
            return;
        }
        if a == Act::Update {
            cx.toast_at(texts::wizard_open(), None, TOAST_BOTTOM);
        }
        let hwnd = self.hwnd;
        self.spawn(move || Msg::Did(a, guard::run(&mut sys::Real { hwnd }, a, &id, shell::is_admin())));
    }

    fn copy_hw(&self, cx: &mut Cx) {
        if let Some(i) = self.current()
            && !self.devs[i].hw.is_empty()
        {
            cx.set_clipboard_text(self.devs[i].hw.clone());
            cx.toast_at(texts::copied(), None, TOAST_BOTTOM);
        }
    }

    /// The rows of the device's menu (the right click, and "More actions" which has only what a disconnected device allows).
    fn acts_menu(d: &Dev, more: bool) -> Vec<MenuItem> {
        let row = |a: Act| MenuItem::new(texts::act(a)).disabled(!guard::applies(d, a)).value(ACTS.iter().position(|x| *x == a).unwrap_or(0));
        let first = if d.st == St::Off { Act::Enable } else { Act::Disable };
        let mut v = vec![row(first), row(Act::Update), row(Act::Rollback), MenuItem::sep(), MenuItem::new(texts::copy_hw()).value(V_COPY), MenuItem::sep(), row(Act::Uninstall).danger()];
        if more && d.st == St::Gone {
            v.drain(..4);
        }
        v
    }

    fn open_acts(&self, at: Rect, more: bool, cx: &mut Cx) {
        if let Some(i) = self.current() {
            cx.menu(MENU_ACTS, Self::acts_menu(&self.devs[i], more), at);
        }
    }

    fn open_view(&self, cx: &mut Cx) {
        let items = vec![MenuItem::new(texts::show_gone()).radio(self.show_gone).value(V_GONE), MenuItem::sep(), MenuItem::new(texts::scan()).kbd("F5").value(V_SCAN)];
        cx.menu(MENU_VIEW, items, self.view_r);
    }

    /// Moves the choice `by` rows (or to an end), and the keyboard's focus with it.
    fn step(&mut self, to: impl FnOnce(usize, usize) -> usize, cx: &mut Cx) {
        if self.flat.is_empty() {
            return;
        }
        let at = self.pick.sel.as_ref().and_then(|id| self.flat.iter().position(|&i| &self.devs[i].id == id));
        let n = match at {
            Some(p) => to(p, self.flat.len()),
            None => 0,
        };
        self.select(self.flat[n]);
        if let Some(&top) = self.row_top.get(n) {
            self.list_s.ensure_visible(top, 56.0, now_ms());
        }
        cx.focus(ID_ROW + n as Id);
    }

    fn take_inbox(&mut self, cx: &mut Cx) {
        let msgs = self.inbox.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
        for m in msgs {
            match m {
                Msg::Tree(devs) => {
                    self.reading = false;
                    self.devs = devs;
                    self.loaded = true;
                    self.pick.settle(&self.devs);
                    self.today = sys::now();
                    if std::mem::take(&mut self.read_again) {
                        self.reload();
                    }
                }
                Msg::Did(a, r) => {
                    match r {
                        Ok(Done::Restart) => cx.toast_action(texts::restart_needed(), texts::restart_now(), TOAST_RESTART, TOAST_BOTTOM),
                        Ok(Done::Ok) if a != Act::Update => cx.toast_at(texts::done(a), None, TOAST_BOTTOM),
                        Ok(Done::Ok) | Err(Fail::Api(1223)) => {} // the wizard closed, or the user cancelled Windows' own window
                        Err(f) => cx.toast_at(failure(f), None, TOAST_BOTTOM),
                    }
                    self.reload();
                }
                Msg::Scanned(r) => {
                    self.scanning = false;
                    cx.toast_at(r.map_or_else(failure, |()| texts::scanned().into()), None, TOAST_BOTTOM);
                    self.reload();
                }
            }
        }
        cx.invalidate();
    }

    fn run_opening(&mut self, cx: &mut Cx) {
        match self.opening.take() {
            Some(Opening::Menu(x, y)) => self.open_acts(Rect::new(x, y, 0.0, 0.0), false, cx),
            Some(Opening::Ask(a)) => self.ask(a, cx),
            Some(Opening::Restart) => cx.toast_action(texts::restart_needed(), texts::restart_now(), TOAST_RESTART, TOAST_BOTTOM),
            None => {}
        }
    }
}

fn failure(f: Fail) -> String {
    match f {
        Fail::Refused(Verdict::NeedsAdmin) => texts::needs_admin().into(),
        Fail::Refused(Verdict::Protected) => texts::protected_title().into(),
        Fail::Refused(_) | Fail::NoChange => texts::no_change().into(),
        Fail::Missing => texts::gone_meanwhile().into(),
        Fail::Api(c) => texts::failed(c),
    }
}

impl App for View {
    fn title(&self) -> String {
        texts::app().into()
    }

    fn min_size(&self) -> (f32, f32) {
        MIN
    }

    fn caption_height(&self) -> f32 {
        draw::HEAD
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        self.paint(c, f);
    }

    fn start(&mut self, hwnd: isize) {
        if self.live {
            self.hwnd = hwnd;
            shell::hear_device_changes(hwnd);
            self.reload();
        }
    }

    fn message(&mut self, msg: u32, _wp: usize, _lp: isize, cx: &mut Cx) {
        match msg {
            WM_WORK => self.take_inbox(cx),
            shell::WM_DEVICES_CHANGED if self.live => {
                // a plug-in comes as a burst of changes: one reading once they are over
                self.change_due = Some(now_ms() + SETTLE_MS);
                cx.wake_in(SETTLE_MS as u32);
            }
            _ => {}
        }
    }

    fn wake(&mut self, cx: &mut Cx) {
        match self.change_due {
            Some(t) if now_ms() >= t => {
                self.change_due = None;
                self.reload();
            }
            Some(t) => cx.wake_in((t - now_ms()) as u32),
            None => {}
        }
    }

    fn down(&mut self, id: Id, _b: Button, x: f32, y: f32, cx: &mut Cx) {
        let now = now_ms();
        match id {
            ID_SEARCH => self.q.mouse_down(x, cx.mods.shift, now),
            _ if id == scroll::bar_id(ID_NAV_AREA) => drop(scroll::bar_down(&mut self.nav_s, y, now)),
            _ if id == scroll::bar_id(ID_LIST_AREA) => drop(scroll::bar_down(&mut self.list_s, y, now)),
            _ if id == scroll::bar_id(ID_SIDE_AREA) => drop(scroll::bar_down(&mut self.side_s, y, now)),
            _ => {}
        }
    }

    fn drag(&mut self, id: Id, x: f32, y: f32, _cx: &mut Cx) {
        let now = now_ms();
        match id {
            ID_SEARCH => self.q.mouse_drag(x, now),
            _ if id == scroll::bar_id(ID_NAV_AREA) => scroll::bar_drag(&mut self.nav_s, y, now),
            _ if id == scroll::bar_id(ID_LIST_AREA) => scroll::bar_drag(&mut self.list_s, y, now),
            _ if id == scroll::bar_id(ID_SIDE_AREA) => scroll::bar_drag(&mut self.side_s, y, now),
            _ => {}
        }
    }

    fn release(&mut self, id: Id, _cx: &mut Cx) {
        match id {
            ID_SEARCH => self.q.mouse_up(),
            _ => {
                scroll::bar_up(&mut self.nav_s);
                scroll::bar_up(&mut self.list_s);
                scroll::bar_up(&mut self.side_s);
            }
        }
    }

    fn wheel(&mut self, _id: Option<Id>, _dx: f32, dy: f32, _mods: Mods, cx: &mut Cx) {
        let now = now_ms();
        let _ = scroll::wheel(&mut self.nav_s, cx.pointer, dy, 34.0, now) || scroll::wheel(&mut self.list_s, cx.pointer, dy, 56.0, now) || scroll::wheel(&mut self.side_s, cx.pointer, dy, 40.0, now);
    }

    fn click(&mut self, id: Id, b: Button, x: f32, y: f32, cx: &mut Cx) {
        let row = usize::try_from(id - ID_ROW).ok().filter(|&r| r < self.flat.len());
        if b == Button::Right {
            if let Some(r) = row {
                self.select(self.flat[r]);
                self.open_acts(Rect::new(x, y, 0.0, 0.0), false, cx);
            }
            return;
        }
        if b != Button::Left {
            return;
        }
        match id {
            2 => self.q.set_text(""), // the search's clear button
            ID_SCAN => self.scan(cx),
            ID_VIEW => self.open_view(cx),
            ID_ADMIN => {
                if self.live && shell::relaunch_as_admin() {
                    self.save();
                    cx.close_window();
                }
            }
            ID_MORE => self.open_acts(self.more_r, true, cx),
            ID_EVENTS if self.live => shell::open_event_viewer(),
            ID_COPY => self.copy_hw(cx),
            ID_DEMO => self.run_opening(cx),
            _ => {
                if let Some(r) = row {
                    self.select(self.flat[r]);
                } else if let Some(i) = usize::try_from(id - ID_ACT).ok().filter(|&i| i < 4) {
                    let Some(d) = self.current() else { return };
                    if let Some((a, _, _)) = side::buttons(&self.devs[d]).get(i) {
                        self.ask(*a, cx);
                    }
                } else if let Some(cat) = usize::try_from(id - ID_NAV).ok().and_then(|i| self.navs.get(i).cloned()) {
                    self.go(cat);
                } else if let Some(g) = usize::try_from(id - ID_HEAD).ok().and_then(|i| self.heads.get(i).cloned()) {
                    self.go(Cat::Group(g));
                }
            }
        }
    }

    fn command(&mut self, tag: u32, i: usize, cx: &mut Cx) {
        match tag {
            MENU_ACTS if i == V_COPY => self.copy_hw(cx),
            MENU_ACTS => {
                if let Some(a) = ACTS.get(i) {
                    self.ask(*a, cx);
                }
            }
            MENU_VIEW if i == V_GONE => {
                self.show_gone = !self.show_gone;
                self.save();
            }
            MENU_VIEW if i == V_SCAN => self.scan(cx),
            DLG_ASK => {
                if let Some((a, id)) = self.asking.take()
                    && i == 1
                {
                    self.start(a, id, cx);
                }
            }
            TOAST_RESTART if self.live => shell::restart_pc(),
            _ => {}
        }
    }

    fn key(&mut self, vk: u32, mods: Mods, cx: &mut Cx) -> bool {
        let in_search = cx.focus == Some(ID_SEARCH);
        if in_search && !matches!(vk, 0x26 | 0x28 | 0x74) {
            if vk == 0x1B && !self.q.text.is_empty() {
                self.q.set_text("");
                return true;
            }
            if field::key(&mut self.q, cx, vk, mods, now_ms()).used() {
                return true;
            }
        }
        match vk {
            0x46 if mods.ctrl => cx.focus(ID_SEARCH),
            0x74 => self.scan(cx),
            0x26 => self.step(|p, _| p.saturating_sub(1), cx),
            0x28 => self.step(|p, n| (p + 1).min(n - 1), cx),
            0x24 if !in_search => self.step(|_, _| 0, cx),
            0x23 if !in_search => self.step(|_, n| n - 1, cx),
            0x5D | 0x79 if vk == 0x5D || mods.shift => {
                let at = self.pick.sel.as_ref().and_then(|id| self.flat.iter().position(|&i| &self.devs[i].id == id));
                let r = at.and_then(|p| self.row_top.get(p)).map_or(Rect::new(400.0, 200.0, 0.0, 0.0), |&top| Rect::new(draw::NAV_W + 60.0, draw::HEAD + 52.0 + top - self.list_s.offset(now_ms()) + 40.0, 0.0, 0.0));
                self.open_acts(r, false, cx);
            }
            _ => return false,
        }
        true
    }

    fn text(&mut self, s: &str, cx: &mut Cx) {
        if cx.focus == Some(ID_SEARCH) {
            field::text(&mut self.q, s, now_ms());
        }
    }

    fn close(&mut self, _cx: &mut Cx) -> bool {
        self.save();
        true
    }

    fn demo_clicks(&self) -> Vec<Id> {
        self.clicks.clone()
    }
}
