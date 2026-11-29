//! The Start launcher, as in the "WinRust launcher overview" design: the whole screen above the bar under a blurred veil, with
//! the desktops in a row at the top, a search field, "All apps" and the user's own tabs of apps as chips, the apps in a grid of
//! eight columns on pages (folders among them), the files opened last, and a foot with the account, the keys and the settings
//! and power buttons. Typing lists what the search box finds (apps, commands, files, settings) in place of the grid.
//!
//! The tabs are the user's: "+" makes one and opens the picker ("Choose apps for ..."), an app dragged from the grid onto a chip
//! joins that tab, onto "+" starts a tab with it, onto another app makes a folder. A right click on a chip, an app or a folder
//! opens a menu of the launcher's own (drawn here, so it can stay open while tabs are ticked). A card with three things to try
//! stands in for the recent files until "Got it".
//!
//! The data is the machine's own (`crate::apps`, `crate::tabs`), or made up whole for the previews and the tests ([`Data::apps`]):
//! then nothing of the machine is read, shown or started.

use std::collections::HashMap;
use std::rc::Rc;

use windows::Win32::UI::WindowsAndMessaging::HICON;
use winrust_common::style::{self, Side, pal};

use super::anim::{self, CubicBezier, EASE, EXIT, SNAP, SPRING};
use super::gfx::{Align, Canvas, Font, Gfx, Picture, Rect, Rgba};
use super::icons;
use super::menu::{DANGER, Item as BarItem};
use super::panel::{Along, Button, Content, Cx, Dir, Entry, Exit, Frame, Id, Look, Mods, Origin, Place, Pose, Rise, Shadow};
use super::search_panel as find;
use super::taskview::Desk;
use crate::apps::{self, App, Recent};
use crate::tabs::{self, Item, NAME_MAX, Onto, Tabs};

// the design's measures
const CELL: f32 = 112.0;
const TILE: f32 = 56.0;
/// The width of the recent files, the picker's head and the foot.
const WIDE: f32 = 840.0;
const FIELD_W: f32 = 640.0;
const FIELD_H: f32 = 56.0;
/// The desktops: tiles of 160 × 90 with a name under them, 28 above the field.
const DESK: (f32, f32) = (160.0, 90.0);
const DESKS_H: f32 = 114.0;
const CHIP_H: f32 = 36.0;
const MENU_W: f32 = 236.0;
const ROW: f32 = 48.0;
const CAPTION: f32 = 26.0;

const INK: Rgba = Rgba::css(236, 238, 244, 1.0);
const SOFT: Rgba = Rgba::css(201, 205, 216, 1.0); // --t1b
const MUTED: Rgba = Rgba::css(163, 169, 184, 1.0); // --t2
const DIM: Rgba = Rgba::css(138, 144, 162, 1.0); // --t3
/// Text on an accent fill (`onA`): near black on the dark style, white on the light one.
const ON_ACCENT: Rgba = Rgba::pair(0x0b1220, 0xffffff);

// item ids: the cells of the grid are 0.., the rest by kind
const FIELD: i32 = 10_000;
const CLEAR: i32 = 10_001;
const TAB: i32 = 11_000; // 0 = All apps, 1.. = the user's tabs
const TAB_ADD: i32 = 11_900;
const EDIT: i32 = 11_901; // the chip being typed in
const DOT: i32 = 12_000; // + page
const PICK_DONE: i32 = 12_500;
const CHOOSE: i32 = 12_501;
const GOT_IT: i32 = 12_502;
const SHOW_ALL: i32 = 12_600;
const RECENT: i32 = 12_700; // + n
const USER: i32 = 13_000;
const SETTINGS: i32 = 13_001;
const POWER: i32 = 13_002;
const DESK_ID: i32 = 13_100; // + n
const NEW_DESK: i32 = 13_190;
const RESULT: i32 = 14_000; // + row; the row after the last one runs what was typed
const BACK: i32 = 15_000;
const FILTER: i32 = 15_100; // + k
const R_OPEN: i32 = 20_000; // + file, in the list of all recent files
const R_FOLDER: i32 = 30_000;
const R_REMOVE: i32 = 40_000;
const R_TERM: i32 = 45_000;
const KID: i32 = 50_000; // + n, the apps of the open folder
const F_CLOSE: i32 = 50_900;
const F_TITLE: i32 = 50_901;
const F_DIM: i32 = 50_902;
const F_BOX: i32 = 50_903;
const MENU: i32 = 60_000; // + row
const MENU_DIM: i32 = 60_900;
const UNDO: i32 = 61_000;
/// The veil itself: a click on it closes the launcher.
const VEIL: i32 = 62_000;
// tween keys that are not item ids
const K_PAGE: i32 = 70_000;
const K_FOLDER: i32 = 70_001;
const K_MENU: i32 = 70_002;
const K_VIEW: i32 = 70_003;

const PLUS: &str = "M12 5v14M5 12h14";
const CROSS: &str = "M7 7l10 10M17 7L7 17";
const CHECK: &str = "M5 12.5l4.5 4.5L19 7.5";
const CLOCK: &str = "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 2";
const TERMINAL: &str = "M4 5h16v14H4zM7.5 10l3 2.5-3 2.5M13 15h4";
const G_OPEN: &str = "M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5";
const G_PEN: &str = "M4 20h4L19 9l-4-4L4 16zM13.5 6.5l4 4";
const G_GRID: &str = "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z";
const G_LEFT: &str = "M15 6l-6 6 6 6";
const G_RIGHT: &str = "M9 6l6 6-6 6";
const G_TRASH: &str = "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6";
const G_TAG: &str = "M3.5 12.5V4.5a1 1 0 0 1 1-1h8l8 8-9 9zM8 8h.01";
const G_FOLDER: &str = "M3.5 7.5A1.5 1.5 0 0 1 5 6h4l2 2h8a1.5 1.5 0 0 1 1.5 1.5v8A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5z";
const G_NEW_FOLDER: &str = "M3.5 7.5A1.5 1.5 0 0 1 5 6h4l2 2h8a1.5 1.5 0 0 1 1.5 1.5v8A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5zM12 11v5M9.5 13.5h5";
const G_OUT: &str = "M10 4H5a1 1 0 0 0-1 1v14a1 1 0 0 0 1 1h5M15 8l4 4-4 4M19 12H9";
const G_UNPACK: &str = "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6zM10 7h4M7 10v4M17 10v4M10 17h4";
const G_SHIELD: &str = "M12 3l7 3v5c0 5-3 8.5-7 10-4-1.5-7-5-7-10V6z";
const G_REVEAL: &str = "M3.5 7.5V18h17V9h-9l-2-2h-6z";
const G_PIN: &str = "M9 4h6l-1 6 3 3H7l3-3zM12 13v7";
const G_PICTURE: &str = super::taskview::PICTURE;
const G_MAIN_PICTURE: &str = super::taskview::MAIN_PICTURE;
// the two-tone file pictures of the design: a back and a front shape each
const DIR_ART: (&str, &str) = ("M2.5 6.5a2 2 0 0 1 2-2h4.2l2 2h8.8a2 2 0 0 1 2 2V10h-19z", "M2.5 9.5h19v8a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2z");
const DOC_ART: (&str, &str) = ("M14 3v4.5h4.5z", "M6 3h8l4.5 4.5V21H6z");
const IMG_ART: (&str, &str) = ("M3 5h18v14H3z", "M3 17l5-5 4 4 3-3 6 6v.5H3zM16.5 9.5a1.5 1.5 0 1 0 0-.01z");

/// What an app is drawn as in the grid.
#[derive(Clone, Copy)]
pub enum Art {
    /// The design's line glyph on a tile that runs from the first colour down to the second (a built-in app).
    Tile(&'static str, u32, u32),
    /// The app's own icon.
    Icon(HICON),
    /// Its icon is still being loaded.
    Wait,
}

/// A recent file's picture where the shell has none: its kind (1 a document, 2 an image, 3 a folder), two colours, a tag.
#[derive(Clone, Copy)]
pub struct FileArt {
    pub kind: usize,
    pub back: u32,
    pub front: u32,
    pub tag: &'static str,
}

/// What a click on the row of desktops asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeskPick {
    Go(usize),
    New,
    /// "Choose background…" on a desktop's tile (the bar's own desktops).
    Wallpaper(usize),
    /// "Use the main background" on it.
    MainWallpaper(usize),
}

/// What the launcher shows.
pub struct Data {
    pub tabs: Tabs,
    /// A fixed app list (the previews, the tests): the launcher then reads nothing of the machine and starts nothing. `None`: the
    /// machine's apps and pins.
    pub apps: Option<Vec<App>>,
    pub recent: Vec<Recent>,
    pub user: (String, String),
    pub desks: Vec<Desk>,
    pub can_add_desk: bool,
    pub on_desk: Rc<dyn Fn(DeskPick)>,
}

/// One place of the grid.
#[derive(Clone)]
enum Cell {
    App(App),
    /// A folder: its slot in the list it lives in (see `tabs::Place`), its name and the apps of it that are installed.
    Folder { slot: usize, name: String, apps: Vec<App> },
}

/// The text field the keys go to besides the search field.
#[derive(Clone)]
enum Edit {
    None,
    /// The chip of a tab that is being made, and the app it starts with (one dropped on "+").
    NewTab { name: String, with: Option<App> },
    Rename { tab: usize, name: String },
    Folder { name: String },
}

/// What a dragged app would be dropped on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drop {
    Tab(usize),
    NewTab,
    Cell(usize),
}

struct Drag {
    cell: usize,
    app: App,
    from: Option<(f32, f32)>,
    at: (f32, f32),
    /// The pointer has moved far enough: this is a drag, not a click.
    live: bool,
    over: Option<Drop>,
}

/// A choice of the launcher's own menu.
#[derive(Clone)]
enum Act {
    Open(App),
    Admin(App),
    Reveal(App),
    Pin(App),
    ToggleTab(usize, App),
    MoveToFolder(usize, App),
    NewFolderWith(App),
    NewTabWith(App),
    RemoveFromFolder(usize, App),
    OpenFolder(usize),
    RenameFolder(usize),
    Unpack(usize),
    RenameTab(usize),
    ChooseApps(usize),
    MoveTab(usize, isize),
    DeleteTab(usize),
    NewTab,
    DeskWall(usize),
    DeskMainWall(usize),
}

enum MenuRow {
    Item { icon: &'static str, label: String, act: Act, danger: bool, on: bool },
    Rule,
    Head(String),
}

impl MenuRow {
    fn height(&self) -> f32 {
        match self {
            Self::Item { .. } => 36.0,
            Self::Rule => 11.0,
            Self::Head(_) => 27.0,
        }
    }
}

/// What the menu was opened on: it is built again from this after a tick, with the new ticks in it.
#[derive(Clone)]
enum MenuOf {
    App(App, Option<usize>),
    Folder(usize),
    Tab(usize),
    Tabs,
    /// A desktop's tile (the bar's own desktops): its picture.
    Desk(usize),
}

struct Menu {
    of: MenuOf,
    /// Where the pointer was.
    at: (f32, f32),
    rows: Vec<MenuRow>,
}

struct Toast {
    text: String,
    /// "Undo" puts this tab back at this place.
    undo: Option<(usize, tabs::Tab)>,
    /// When it appeared: stamped by the first frame that draws it.
    t0: Option<u64>,
    /// A preview's toast: it stands as it does once it has come in, and does not go.
    still: bool,
}

/// Where everything stands for a screen, a bar and a number of pages.
#[derive(Clone, Copy, Debug)]
struct Lay {
    /// The screen without the bar, in the box's own DIPs.
    area: Rect,
    cx: f32,
    cols: usize,
    rows: usize,
    desks: bool,
    shelf: bool,
    top: f32,
}

impl Lay {
    /// The design is drawn for 1440 × 844 above a bar of 56. A lower screen gives up, in this order, the desktops, a row of the
    /// grid and the recent files; a narrower one columns; a higher one moves everything down a little.
    fn new(screen: (f32, f32), side: Side, bar: f32, want_desks: bool) -> Self {
        let area = match side {
            Side::Bottom => Rect::new(0.0, 0.0, screen.0, screen.1 - bar),
            Side::Left => Rect::new(bar, 0.0, screen.0 - bar, screen.1),
            Side::Right => Rect::new(0.0, 0.0, screen.0 - bar, screen.1),
        };
        let cols = (((area.w - 48.0) / CELL).floor() as usize).clamp(4, 8);
        let need = |desks: bool, rows: usize, shelf: bool| {
            28.0 + if desks { DESKS_H + 28.0 } else { 0.0 } + FIELD_H + 12.0 + 44.0 + 16.0 + rows as f32 * CELL + 26.0 + if shelf { 12.0 + 94.0 } else { 0.0 } + 12.0 + 48.0 + 16.0
        };
        let (mut desks, mut rows, mut shelf) = (want_desks, 3, true);
        if need(desks, rows, shelf) > area.h {
            desks = false;
        }
        if need(desks, rows, shelf) > area.h {
            rows = 2;
        }
        if need(desks, rows, shelf) > area.h {
            shelf = false;
        }
        let spare = (area.h - need(desks, rows, shelf)).max(0.0);
        Self { area, cx: (area.x + area.w / 2.0).round(), cols, rows, desks, shelf, top: area.y + 28.0 + (spare * 0.3).floor() }
    }

    fn per_page(&self) -> usize {
        self.cols * self.rows
    }

    fn grid_w(&self) -> f32 {
        self.cols as f32 * CELL
    }

    /// The width of the recent files, the picker's head and the foot.
    fn wide(&self) -> f32 {
        WIDE.min(self.grid_w() - 56.0)
    }

    fn field(&self) -> Rect {
        let w = FIELD_W.min(self.area.w - 32.0);
        Rect::new(self.cx - w / 2.0, self.top + if self.desks { DESKS_H + 28.0 } else { 0.0 }, w, FIELD_H)
    }

    /// The row of chips: 12 under the field, 44 high.
    fn tabs_row(&self) -> Rect {
        let f = self.field();
        Rect::new(self.cx - self.grid_w() / 2.0, f.y + f.h + 12.0, self.grid_w(), 44.0)
    }

    fn grid(&self) -> Rect {
        let t = self.tabs_row();
        Rect::new(t.x, t.y + t.h + 16.0, self.grid_w(), self.rows as f32 * CELL)
    }

    /// The box of cell `i` when the pages stand at `page` (a fraction while they slide).
    fn cell(&self, i: usize, page: f32) -> Rect {
        let (g, per) = (self.grid(), self.per_page());
        let (p, k) = (i / per, i % per);
        Rect::new(g.x + (k % self.cols) as f32 * CELL + (p as f32 - page) * g.w, g.y + (k / self.cols) as f32 * CELL, CELL, CELL)
    }

    /// The top of what stands under the grid (the recent files, the card): 12 under the grid, or under its page dots.
    fn under_grid(&self, paged: bool) -> f32 {
        let g = self.grid();
        g.y + g.h + if paged { 26.0 } else { 0.0 } + 12.0
    }

    fn foot(&self) -> Rect {
        Rect::new(self.cx - self.wide() / 2.0, self.area.y + self.area.h - 16.0 - 48.0, self.wide(), 48.0)
    }
}

pub struct StartPanel {
    tabs: Tabs,
    /// The data is made up: nothing of the machine is read, shown or started.
    fixed: bool,
    /// Every app, the pinned ones first: what "All apps" and the picker list.
    base: Vec<App>,
    /// By the app's name in the tabs file, lower case: its place in `base`.
    index: HashMap<String, usize>,
    cells: Vec<Cell>,
    recent: Vec<Recent>,
    user: (String, String),
    desks: Vec<Desk>,
    can_add_desk: bool,
    on_desk: Rc<dyn Fn(DeskPick)>,
    /// `rs-term.exe`, when it is installed: a recent folder can be opened in it.
    term: Option<std::path::PathBuf>,

    query: String,
    /// The field has been used: it shows its focus ring and caret.
    focus: bool,
    /// Ctrl+A in the field that has the keys: the next character replaces the text.
    all: bool,
    /// The user's tab that is shown; `None` is "All apps".
    tab: Option<usize>,
    page: usize,
    /// One page per gesture of the wheel (see `WheelGate`).
    wheel_gate: WheelGate,
    /// The tab whose apps are being chosen: the grid lists every app with a tick.
    picking: Option<usize>,
    edit: Edit,
    menu: Option<Menu>,
    /// The open folder's slot, and the one that is still fading away.
    folder: Option<usize>,
    folder_was: Option<usize>,
    recent_view: bool,
    recent_filter: usize,
    recent_scroll: usize,
    /// What the query found, where its rows stand and which one Enter opens.
    groups: Vec<find::Group>,
    rows: Vec<Rect>,
    captions: Vec<(f32, String)>,
    files_seen: String,
    sel: usize,
    reread_at: u64,
    drag: Option<Drag>,
    toast: Option<Toast>,
    /// The chip that pulses (an app has just joined its tab), and since when.
    pulse: Option<(usize, Option<u64>)>,
    tabs_scroll: f32,
    /// The hover was moved by the keys, not the pointer: the cell under it shows the selection ring.
    keys: std::cell::Cell<bool>,
    last_tab_click: Option<(usize, std::time::Instant)>,

    // geometry
    screen: (f32, f32),
    side: Side,
    bar: f32,
    lay: Lay,
    /// The chips of "All apps" and the tabs in the row's own coordinates (before the scroll), and the "+" chip.
    chips: Vec<Rect>,
    add_chip: Rect,
    chips_w: f32,
    /// Widths measured when drawn, for the hit tests.
    widths: HashMap<String, f32>,
    user_w: f32,
    show_w: f32,
    done_w: f32,
    choose_w: f32,
    got_w: f32,
    back_w: f32,
    undo_rect: Option<Rect>,
    filter_rects: [Rect; 4],

    walls: Option<Vec<Option<Picture>>>,
    /// How far the row of desktops is scrolled sideways (a screen too narrow for all of them); None: as it opened, with the
    /// current desktop's tile in the middle of the row.
    desk_scroll: Option<f32>,
    /// A right click on a desktop's tile offers its picture (the bar's own desktops).
    desk_walls: bool,
    pictures: HashMap<String, Option<Picture>>,
    gen_seen: u32,
    last_hover: Option<i32>,
    /// When the grid last changed what it shows (its apps rise in again); `None`: stamped by the next frame.
    grid_t0: Option<u64>,
    /// No frame has been drawn yet: what is on the launcher then was there when it opened, however late that frame comes.
    fresh: bool,
    busy_until: u64,
}

/// The wheel over the grid turns one page per gesture. A touchpad sends dozens of small events for one swipe (and more while it
/// coasts), a quick spin of a wheel a burst of notches: each used to turn a page, so the pages flew past and the slide was sent
/// elsewhere halfway. After a turn the wheel waits for the slide, and events that keep coming close together belong to the
/// gesture that has already turned its page.
#[derive(Clone, Copy, Debug, Default)]
struct WheelGate {
    last: u64,
    locked_until: u64,
}

impl WheelGate {
    /// How long a turn holds the wheel: most of the page's slide (the `K_PAGE` tween runs 450 ms).
    const TURN_MS: u64 = 320;
    /// Events closer together than this are one gesture.
    const GAP_MS: u64 = 160;

    /// A wheel event at `now` (ms): whether it turns a page.
    fn turn(&mut self, now: u64) -> bool {
        let same = now.saturating_sub(self.last) < Self::GAP_MS;
        self.last = now;
        if now < self.locked_until {
            if same {
                self.locked_until = self.locked_until.max(now + Self::GAP_MS);
            }
            return false;
        }
        self.locked_until = now + Self::TURN_MS;
        true
    }
}

/// Does an app's name match what was typed in the picker? Every word typed has to be in the name, in any order and case
/// ("code vis" finds "Visual Studio Code"); nothing typed matches every app.
fn picks(name: &str, q: &str) -> bool {
    let name = name.to_lowercase();
    q.split_whitespace().all(|w| name.contains(w))
}

/// The name an app goes by in the tabs file.
fn key_of(app: &App) -> String {
    crate::wstr_of(&app.path)
}

/// A colour of the design that is the same on both styles (an app's tile).
fn raw(rgb: u32) -> Rgba {
    Rgba::new(((rgb >> 16) & 255) as f32 / 255.0, ((rgb >> 8) & 255) as f32 / 255.0, (rgb & 255) as f32 / 255.0, 1.0)
}

/// What a key does to the text of a field: a letter joins it (replacing all of it after Ctrl+A), backspace takes one off,
/// Ctrl+Backspace a word; no more than `max` characters.
pub(super) fn edit_text(text: &mut String, all: &mut bool, ch: char, max: usize) {
    let was_all = std::mem::replace(all, false);
    match ch {
        '\u{1}' => *all = !text.is_empty(),
        '\u{7f}' => {
            if was_all {
                text.clear();
            } else {
                let end = text.trim_end().len();
                text.truncate(text[..end].rfind(' ').map_or(0, |i| i + 1));
            }
        }
        '\u{8}' => {
            if was_all {
                text.clear();
            } else {
                text.pop();
            }
        }
        ch => {
            if was_all {
                text.clear();
            }
            if text.chars().count() < max {
                text.push(ch);
            }
        }
    }
}

/// `animation: .. backwards` of something that came in at `t0`, not at the opening (see `Frame::rise`).
fn rise_since(now: u64, t0: u64, delay: u32, dur: u32, ease: CubicBezier, dy: f32, k: f32) -> Rise {
    let (dur, delay) = anim::timing(style::anim(), dur, delay);
    if dur == 0 {
        return Rise { opacity: 1.0, dy: 0.0, k: 1.0 };
    }
    let t = (now.saturating_sub(t0) as f32 - delay as f32) / dur as f32;
    let e = ease.ease(t.clamp(0.0, 1.0));
    Rise { opacity: e, dy: anim::lerp(dy, 0.0, e), k: anim::lerp(k, 1.0, e) }
}

fn recent_kind(it: &Recent) -> usize {
    if it.dir {
        return 3;
    }
    let ext = std::path::Path::new(&it.path).extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    if ["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff"].contains(&ext.as_str()) { 2 } else { 1 }
}

/// The kinds the filters of the recent files stand for, in the design's order: all, folders, images, documents.
const FILTER_KIND: [usize; 4] = [0, 3, 2, 1];

impl StartPanel {
    /// The launcher over the machine's own apps, tabs and recent files. `side` and `bar`: where the bar is and how much of the
    /// screen it takes (DIPs); the launcher keeps clear of it.
    #[must_use]
    pub fn new(side: Side, bar: f32, desks: Vec<Desk>, can_add_desk: bool, on_desk: impl Fn(DeskPick) + 'static) -> Self {
        let data = Data { tabs: Tabs::load(), apps: None, recent: apps::recent(60), user: apps::user(), desks, can_add_desk, on_desk: Rc::new(on_desk) };
        let mut p = Self::with_data(data, side, bar);
        p.term = std::env::var_os("ProgramFiles").map(|pf| std::path::PathBuf::from(pf).join(r"rs-term\rs-term.exe")).filter(|p| p.is_file());
        p
    }

    /// The launcher over the data given (see [`Data::apps`]).
    #[must_use]
    pub fn with_data(data: Data, side: Side, bar: f32) -> Self {
        let screen = (1440.0, 900.0);
        let mut p = Self {
            tabs: data.tabs,
            fixed: data.apps.is_some(),
            base: data.apps.unwrap_or_default(),
            index: HashMap::new(),
            cells: Vec::new(),
            recent: data.recent,
            user: data.user,
            desks: data.desks,
            can_add_desk: data.can_add_desk,
            on_desk: data.on_desk,
            term: None,
            query: String::new(),
            focus: false,
            all: false,
            tab: None,
            page: 0,
            wheel_gate: WheelGate::default(),
            picking: None,
            edit: Edit::None,
            menu: None,
            folder: None,
            folder_was: None,
            recent_view: false,
            recent_filter: 0,
            recent_scroll: 0,
            groups: Vec::new(),
            rows: Vec::new(),
            captions: Vec::new(),
            files_seen: String::new(),
            sel: 0,
            reread_at: 0,
            drag: None,
            toast: None,
            pulse: None,
            tabs_scroll: 0.0,
            keys: std::cell::Cell::new(false),
            last_tab_click: None,
            screen,
            side,
            bar,
            lay: Lay::new(screen, side, bar, true),
            chips: Vec::new(),
            add_chip: Rect::new(0.0, 0.0, 0.0, 0.0),
            chips_w: 0.0,
            widths: HashMap::new(),
            user_w: 150.0,
            show_w: 76.0,
            done_w: 72.0,
            choose_w: 124.0,
            got_w: 62.0,
            back_w: 96.0,
            undo_rect: None,
            filter_rects: [Rect::new(0.0, 0.0, 0.0, 0.0); 4],
            walls: None,
            desk_scroll: None,
            desk_walls: false,
            pictures: HashMap::new(),
            gen_seen: 0,
            last_hover: None,
            grid_t0: None,
            fresh: true,
            busy_until: 0,
        };
        p.relay();
        p.update();
        p
    }

    /// How much of the screen the bar takes on its side, in DIPs: the launcher covers the rest.
    #[must_use]
    pub fn bar_room(a: &super::panel::Anchor, scale: f32) -> f32 {
        let (bar, (ox, oy), (sw, sh)) = (a.bar, a.origin, a.screen);
        let px = match a.side {
            Side::Bottom => oy + sh - bar.1,
            Side::Left => bar.2 - ox,
            Side::Right => ox + sw - bar.0,
        };
        (px.max(0) as f32 / scale).min(sh as f32 / scale / 2.0)
    }

    // ---- what is shown ----

    /// The field searches for something to start; in the picker it only narrows the apps to choose from (see `fill`).
    fn searching(&self) -> bool {
        self.picking.is_none() && !self.query.trim().is_empty()
    }

    fn place(&self) -> tabs::Place {
        self.tab.map_or(tabs::Place::All, tabs::Place::Tab)
    }

    /// The onboarding card stands in for the recent files until it is dismissed.
    fn welcome(&self) -> bool {
        !self.tabs.seen && self.picking.is_none()
    }

    fn relay(&mut self) {
        self.lay = Lay::new(self.screen, self.side, self.bar, !self.desks.is_empty());
        self.lay_chips();
    }

    /// Takes the app list from the machine (unless the data is fixed) and lays the grid out again.
    fn update(&mut self) {
        self.gen_seen = apps::GEN.load(std::sync::atomic::Ordering::Relaxed);
        if !self.fixed {
            // what the user pinned to Start stands first, then every other app A to Z
            let mut base = apps::pinned();
            let pinned: std::collections::HashSet<Vec<u16>> = base.iter().map(|a| a.path.clone()).collect();
            base.extend(apps::all().into_iter().filter(|a| !pinned.contains(&a.path)));
            self.base = base;
        }
        self.index = self.base.iter().enumerate().map(|(i, a)| (key_of(a).to_lowercase(), i)).collect();
        self.fill();
        if self.searching() {
            self.found();
        }
    }

    /// The cells of the grid for the tab that is shown.
    fn fill(&mut self) {
        let by_name = |id: &str| self.index.get(&id.to_lowercase()).copied();
        self.tab = self.tab.filter(|&t| t < self.tabs.tabs.len());
        self.picking = self.picking.filter(|&t| t < self.tabs.tabs.len());
        self.cells = if self.picking.is_some() {
            let q = self.query.trim().to_lowercase();
            self.base.iter().filter(|a| picks(&a.name, &q)).cloned().map(Cell::App).collect()
        } else if let Some(t) = self.tab {
            let app = |id: &String| by_name(id).map(|i| self.base[i].clone());
            self.tabs.tabs[t]
                .items
                .iter()
                .enumerate()
                .filter_map(|(slot, it)| match it {
                    Item::App(a) => app(a).map(Cell::App),
                    Item::Folder(f) => {
                        let apps: Vec<App> = f.apps.iter().filter_map(app).collect();
                        (!apps.is_empty()).then(|| Cell::Folder { slot, name: f.name.clone(), apps })
                    }
                })
                .collect()
        } else {
            // "All apps": every app where the app list has it; a folder stands where the first of its apps would, and they
            // are not listed loose
            let mut folders: Vec<(usize, Cell)> = Vec::new();
            let mut inside = std::collections::HashSet::new();
            for (slot, it) in self.tabs.all.iter().enumerate() {
                let Item::Folder(f) = it else { continue };
                let at: Vec<usize> = f.apps.iter().filter_map(|a| by_name(a)).filter(|i| !inside.contains(i)).collect();
                let Some(&first) = at.iter().min() else { continue };
                inside.extend(at.iter().copied());
                folders.push((first, Cell::Folder { slot, name: f.name.clone(), apps: at.iter().map(|&i| self.base[i].clone()).collect() }));
            }
            let mut out = Vec::with_capacity(self.base.len());
            for (i, a) in self.base.iter().enumerate() {
                out.extend(folders.iter().filter(|(first, _)| *first == i).map(|(_, c)| c.clone()));
                if !inside.contains(&i) {
                    out.push(Cell::App(a.clone()));
                }
            }
            out
        };
        self.page = self.page.min(self.pages() - 1);
        if let Some(slot) = self.folder
            && self.folder_cell(slot).is_none()
        {
            self.folder = None;
        }
        if !self.fixed {
            // every page's icons start loading now, this page first: paging must never wait for the shell
            let paths: Vec<Vec<u16>> = self.cells.iter().flat_map(|c| match c {
                Cell::App(a) => std::slice::from_ref(a),
                Cell::Folder { apps, .. } => apps.as_slice(),
            }).map(|a| a.path.clone()).collect();
            let from = (self.page * self.lay.per_page()).min(paths.len());
            apps::warm_icons(paths[from..].iter().chain(&paths[..from]).cloned());
        }
        self.lay_chips();
    }

    fn pages(&self) -> usize {
        self.cells.len().div_ceil(self.lay.per_page()).max(1)
    }

    fn folder_cell(&self, slot: usize) -> Option<(usize, &str, &[App])> {
        self.cells.iter().enumerate().find_map(|(i, c)| match c {
            Cell::Folder { slot: s, name, apps } if *s == slot => Some((i, name.as_str(), apps.as_slice())),
            _ => None,
        })
    }

    /// Shows another tab (`None`: "All apps"): its apps rise in from the first page.
    fn show_tab(&mut self, tab: Option<usize>) {
        (self.tab, self.page, self.folder, self.grid_t0) = (tab, 0, None, None);
        self.keys.set(false);
        // what was typed belonged to what was shown before: the picker's narrowing must not turn into a search when it closes
        self.query.clear();
        self.all = false;
        self.fill();
    }

    fn set_query(&mut self, q: String) {
        self.query = q;
        self.sel = 0;
        self.folder = None;
        if self.picking.is_some() {
            self.page = 0;
            self.fill();
            return;
        }
        if !self.fixed {
            apps::find_loose_exes(&self.query);
            find::ask_files(&self.query);
        }
        self.found();
    }

    /// Lists what the query finds (the search box's own engine) and lays the rows out under the field.
    fn found(&mut self) {
        self.rows.clear();
        self.captions.clear();
        self.groups.clear();
        let q = self.query.trim().to_lowercase();
        if q.is_empty() {
            return;
        }
        let (field, foot) = (self.lay.field(), self.lay.foot());
        let top = field.y + field.h + 8.0 + 8.0;
        // the room under the field: four captions, the command's own caption and row, the rows
        let room = foot.y - 12.0 - 8.0 - top - 5.0 * CAPTION - ROW;
        let max_rows = ((room / ROW).floor() as usize).clamp(3, 12);
        (self.groups, self.files_seen) = find::find(&q, max_rows);
        let mut y = top;
        for g in &self.groups {
            self.captions.push((y, g.title.to_string()));
            y += CAPTION;
            for _ in &g.rows {
                self.rows.push(Rect::new(field.x + 8.0, y, field.w - 16.0, ROW));
                y += ROW;
            }
        }
        // the last row runs what was typed, found or not
        let title = if self.rows.is_empty() {
            t!("Ничего не найдено", "Nothing found", ja: "見つかりませんでした", pt: "Nada encontrado", zh: "未找到结果")
        } else {
            t!("Команда", "Command", ja: "コマンド", pt: "Comando", zh: "命令")
        };
        self.captions.push((y, title.to_string()));
        self.rows.push(Rect::new(field.x + 8.0, y + CAPTION, field.w - 16.0, ROW));
        self.sel = self.sel.min(self.rows.len() - 1);
    }

    fn row(&self, i: usize) -> Option<&find::Row> {
        self.groups.iter().flat_map(|g| g.rows.iter()).nth(i)
    }

    fn say(&mut self, text: String, undo: Option<(usize, tabs::Tab)>) {
        self.toast = Some(Toast { text, undo, t0: None, still: false });
    }

    // ---- geometry ----

    /// A picture of desktop `i`'s tile with its menu open (the renders).
    #[must_use]
    pub fn desk_menu(mut self, i: usize) -> Self {
        self.desk_walls = true;
        if let Some(r) = self.desk_rects().0.get(i).copied() {
            self.open_menu(MenuOf::Desk(i), (r.x + 20.0, r.y + r.h - 12.0));
        }
        self
    }

    /// A right click on a desktop's tile offers to choose its picture (the bar's own desktops, which can have one each).
    #[must_use]
    pub fn desk_walls(mut self, on: bool) -> Self {
        self.desk_walls = on;
        self
    }

    /// The width of the row of desktops with the "new desktop" tile.
    fn desks_w(&self) -> f32 {
        let n = self.desks.len() as f32;
        n * DESK.0 + (n - 1.0).max(0.0) * 14.0 + if self.can_add_desk { 14.0 + 90.0 } else { 0.0 }
    }

    /// The part of the screen the row of desktops may take (24 from each side), with their names under the tiles.
    fn desk_row(&self) -> Rect {
        Rect::new(self.lay.area.x + 24.0, self.lay.top - 6.0, self.lay.area.w - 48.0, DESK.1 + 34.0)
    }

    /// How far the row is scrolled now: 0 while it fits; when it does not, as the wheel left it, or at first with the current
    /// desktop's tile in the middle (as far as the ends allow).
    fn desk_offset(&self) -> f32 {
        let room = self.desk_row().w;
        let over = (self.desks_w() - room).max(0.0);
        if over == 0.0 {
            return 0.0;
        }
        let cur = self.desks.iter().position(|d| d.current).unwrap_or(0) as f32;
        self.desk_scroll.unwrap_or(cur * (DESK.0 + 14.0) + DESK.0 / 2.0 - room / 2.0).clamp(0.0, over).round()
    }

    /// The tiles of the desktops and the "new desktop" one: centred while they fit, scrolled sideways when they do not.
    fn desk_rects(&self) -> (Vec<Rect>, Option<Rect>) {
        if !self.lay.desks {
            return (Vec::new(), None);
        }
        let (n, total, row) = (self.desks.len() as f32, self.desks_w(), self.desk_row());
        let x0 = if total <= row.w { (self.lay.cx - total / 2.0).floor() } else { row.x - self.desk_offset() };
        let tiles = (0..self.desks.len()).map(|i| Rect::new(x0 + i as f32 * (DESK.0 + 14.0), self.lay.top, DESK.0, DESK.1)).collect();
        (tiles, self.can_add_desk.then(|| Rect::new(x0 + n * (DESK.0 + 14.0), self.lay.top, 90.0, 90.0)))
    }

    fn clear_rect(&self) -> Rect {
        let f = self.lay.field();
        Rect::new(f.x + f.w - 12.0 - 88.0 - 8.0 - 26.0, f.cy() - 13.0, 26.0, 26.0)
    }

    /// The width of a chip's text: as it was measured when drawn, an estimate before that.
    fn text_w(&self, s: &str) -> f32 {
        self.widths.get(s).copied().unwrap_or_else(|| s.chars().count() as f32 * 7.4)
    }

    /// The label of the "+" chip while there is no tab yet ("New tab"); just the plus after that.
    fn add_label(&self) -> Option<&'static str> {
        self.tabs.tabs.is_empty().then(|| t!("Новая вкладка", "New tab", ja: "新しいタブ", pt: "Nova aba", zh: "新建标签页"))
    }

    fn all_label() -> &'static str {
        t!("Все приложения", "All apps", ja: "すべてのアプリ", pt: "Todos os apps", zh: "所有应用")
    }

    /// The text of the chip that is being typed in, or what it shows while it is empty.
    fn edit_shown(name: &str) -> &str {
        if name.is_empty() { t!("Название вкладки", "Tab name", ja: "タブ名", pt: "Nome da aba", zh: "标签页名称") } else { name }
    }

    /// Lays the chips out in the row: "All apps", the tabs, "+" (or the field of a tab that is being named), 6 apart.
    fn lay_chips(&mut self) {
        let mut x = 0.0;
        let mut chips = Vec::with_capacity(self.tabs.tabs.len() + 1);
        let names = std::iter::once(Self::all_label().to_string()).chain(self.tabs.tabs.iter().map(|t| t.name.clone()));
        for (i, name) in names.enumerate() {
            let w = match &self.edit {
                Edit::Rename { tab, name } if tab + 1 == i => self.text_w(Self::edit_shown(name)).max(42.0) + 32.0,
                _ => self.text_w(&name) + 32.0,
            };
            chips.push(Rect::new(x, 4.0, w.round(), CHIP_H));
            x += w.round() + 6.0;
        }
        let w = match (&self.edit, self.add_label()) {
            (Edit::NewTab { name, .. }, _) => self.text_w(Self::edit_shown(name)).max(60.0) + 32.0,
            (_, Some(label)) => 12.0 + 16.0 + 6.0 + self.text_w(label) + 16.0,
            _ => CHIP_H,
        };
        self.add_chip = Rect::new(x, 4.0, w.round(), CHIP_H);
        self.chips = chips;
        self.chips_w = x + w.round();
        let room = self.lay.tabs_row().w - 16.0;
        self.tabs_scroll = self.tabs_scroll.clamp(0.0, (self.chips_w - room).max(0.0));
    }

    /// Where the row's own coordinates start on the screen: the chips are centred while they fit, scrolled when they do not.
    fn chips_origin(&self) -> (f32, f32) {
        let row = self.lay.tabs_row();
        let room = row.w - 16.0;
        let x = if self.chips_w <= room { row.cx() - self.chips_w / 2.0 } else { row.x + 8.0 - self.tabs_scroll };
        (x.round(), row.y)
    }

    fn chip(&self, i: usize) -> Option<Rect> {
        let (x, y) = self.chips_origin();
        self.chips.get(i).map(|r| r.shift(x, y))
    }

    fn add_rect(&self) -> Rect {
        let (x, y) = self.chips_origin();
        self.add_chip.shift(x, y)
    }

    /// The chip under a point: `Some(None)` is "+" (or the field in its place), `Some(Some(i))` chip `i` (0 = "All apps").
    fn chip_at(&self, x: f32, y: f32) -> Option<Option<usize>> {
        if self.picking.is_some() || !self.lay.tabs_row().contains(x, y) {
            return None;
        }
        if self.add_rect().contains(x, y) {
            return Some(None);
        }
        (0..self.chips.len()).find(|&i| self.chip(i).is_some_and(|r| r.contains(x, y))).map(Some)
    }

    /// The page dots and the page each stands for: all of them when they fit, else nine around the current page.
    fn dots(&self) -> Vec<(usize, Rect)> {
        const MAX: usize = 9;
        let n = self.pages();
        if n < 2 {
            return Vec::new();
        }
        let shown = n.min(MAX);
        let first = self.page.saturating_sub(shown / 2).min(n - shown);
        let g = self.lay.grid();
        let x0 = self.lay.cx - (shown as f32 * 26.0 - 2.0) / 2.0;
        (0..shown).map(|i| (first + i, Rect::new(x0 + i as f32 * 26.0, g.y + g.h + 6.0, 24.0, 20.0))).collect()
    }

    fn under_grid(&self) -> f32 {
        let (g, paged) = (self.lay.grid(), self.pages() > 1);
        if paged && self.welcome() {
            // the card is higher than the recent files: under the page dots it stands closer to them, to end above the foot
            return g.y + g.h + 22.0;
        }
        self.lay.under_grid(paged)
    }

    /// The row with a title on the left and a small button on the right, over the recent files or the card.
    fn shelf_head(&self) -> Rect {
        Rect::new(self.lay.cx - self.lay.wide() / 2.0, self.under_grid(), self.lay.wide(), 24.0)
    }

    fn show_all_rect(&self) -> Rect {
        let h = self.shelf_head();
        Rect::new(h.x + h.w + 8.0 - self.show_w, h.y - 2.0, self.show_w, 28.0)
    }

    fn got_it_rect(&self) -> Rect {
        let h = self.shelf_head();
        Rect::new(h.x + h.w + 2.0 - self.got_w, h.y - 2.0, self.got_w, 28.0)
    }

    /// The four cards of the files opened last.
    fn shelf_card(&self, n: usize) -> Rect {
        let h = self.shelf_head();
        let w = (h.w - 36.0) / 4.0;
        Rect::new(h.x + n as f32 * (w + 12.0), h.y + 34.0, w, 60.0)
    }

    fn shelf_shown(&self) -> bool {
        self.lay.shelf && self.picking.is_none() && !self.welcome()
    }

    fn pick_done_rect(&self) -> Rect {
        let row = self.lay.tabs_row();
        Rect::new(self.lay.cx + self.lay.wide() / 2.0 - self.done_w, row.y + 4.0, self.done_w, 36.0)
    }

    /// The tab that is shown is the user's and has nothing in it yet.
    fn empty_tab(&self) -> bool {
        self.picking.is_none() && self.tab.is_some() && self.cells.is_empty()
    }

    /// The top of the "this tab is empty" block (190 high) in the middle of the grid.
    fn empty_top(&self) -> f32 {
        let g = self.lay.grid();
        (g.cy() - 95.0).round()
    }

    fn choose_rect(&self) -> Rect {
        Rect::new(self.lay.cx - self.choose_w / 2.0, self.empty_top() + 154.0, self.choose_w, 36.0)
    }

    fn foot_rects(&self) -> [Rect; 3] {
        let f = self.lay.foot();
        [Rect::new(f.x - 8.0, f.y, self.user_w, 48.0), Rect::new(f.x + f.w + 10.0 - 92.0, f.y + 2.0, 44.0, 44.0), Rect::new(f.x + f.w + 10.0 - 44.0, f.y + 2.0, 44.0, 44.0)]
    }

    // the list of all recent files

    fn back_rect(&self) -> Rect {
        let row = self.lay.tabs_row();
        Rect::new(self.lay.cx - self.lay.wide() / 2.0 - 10.0, row.y + 4.0, self.back_w, 36.0)
    }

    fn list_rect(&self) -> Rect {
        let (row, foot) = (self.lay.tabs_row(), self.lay.foot());
        let y = row.y + row.h + 10.0;
        Rect::new(self.lay.cx - self.lay.wide() / 2.0, y, self.lay.wide(), (foot.y - 12.0 - y).clamp(120.0, 472.0))
    }

    fn recent_indices(&self) -> Vec<usize> {
        let kind = FILTER_KIND[self.recent_filter.min(3)];
        self.recent.iter().enumerate().filter(|(_, r)| kind == 0 || recent_kind(r) == kind).map(|(i, _)| i).collect()
    }

    /// The rows of the list that are in view: the file's number, its box, and the top of the day's caption when the row begins
    /// a day.
    fn recent_rows(&self) -> Vec<(usize, Rect, Option<f32>)> {
        let list = self.list_rect();
        let (mut y, mut day) = (list.y + 6.0, None);
        let mut out = Vec::new();
        for i in self.recent_indices().into_iter().skip(self.recent_scroll) {
            let cap = (day != Some(self.recent[i].day)).then_some(y);
            if cap.is_some() {
                y += 30.0;
                day = Some(self.recent[i].day);
            }
            if y + 52.0 > list.y + list.h - 6.0 {
                break;
            }
            out.push((i, Rect::new(list.x + 8.0, y, list.w - 16.0, 52.0), cap));
            y += 52.0;
        }
        out
    }

    /// How many rows the list can be scrolled by: until the last file stands at its foot.
    fn recent_scroll_max(&self) -> usize {
        let n = self.recent_indices().len();
        let fit = (((self.list_rect().h - 12.0 - 30.0) / 52.0).floor() as usize).max(1);
        n.saturating_sub(fit.saturating_sub(1).max(1))
    }

    /// A row's buttons from its right end: remove, show in its folder, and for a folder open it in the terminal.
    fn row_buttons(&self, i: usize, r: Rect) -> Vec<(i32, Rect)> {
        let b = |n: f32| Rect::new(r.x + r.w - 8.0 - 32.0 - n * 34.0, r.cy() - 16.0, 32.0, 32.0);
        let mut v = vec![(R_REMOVE + i as i32, b(0.0)), (R_FOLDER + i as i32, b(1.0))];
        if self.term.is_some() && self.recent.get(i).is_some_and(|r| r.dir) {
            v.push((R_TERM + i as i32, b(2.0)));
        }
        v
    }

    // the open folder

    /// The folder's box, how many columns its apps stand in, and the middle of its tile in the grid (the box grows out of it).
    fn folder_box(&self, slot: usize) -> Option<(Rect, usize, (f32, f32))> {
        let (i, _, apps) = self.folder_cell(slot)?;
        let n = apps.len();
        let cols = if n == 3 { 3 } else if n <= 4 { 2 } else if n <= 9 { 3 } else { 4 };
        let rows = n.div_ceil(cols).max(1);
        let (w, h) = (cols as f32 * 128.0 + 48.0, 78.0 + rows as f32 * CELL);
        let (g, a) = (self.lay.grid(), self.lay.area);
        let top = (g.cy() - h / 2.0).min(a.y + a.h - h - 24.0).max(a.y + 24.0);
        let cell = self.lay.cell(i, self.page as f32);
        Some((Rect::new((self.lay.cx - w / 2.0).round(), top.round(), w, h), cols, (cell.cx(), cell.y + 45.0)))
    }

    fn kid_rect(b: Rect, cols: usize, k: usize) -> Rect {
        Rect::new(b.x + 24.0 + (k % cols) as f32 * 128.0, b.y + 14.0 + 44.0 + 4.0 + (k / cols) as f32 * CELL, 128.0, CELL)
    }

    // the menu

    fn menu_rect(&self, m: &Menu) -> Rect {
        let h = 12.0 + m.rows.iter().map(MenuRow::height).sum::<f32>();
        let a = self.lay.area;
        let x = m.at.0.min(a.x + a.w - MENU_W - 8.0).max(a.x + 8.0);
        let y = m.at.1.min(a.y + a.h - h - 8.0).max(a.y + 8.0);
        Rect::new(x.round(), y.round(), MENU_W, h)
    }

    /// The rows of the open menu, each with its box.
    fn menu_rows(&self) -> Vec<(usize, Rect)> {
        let Some(m) = &self.menu else { return Vec::new() };
        let b = self.menu_rect(m);
        let mut y = b.y + 6.0;
        m.rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let rect = Rect::new(b.x + 6.0, y, b.w - 12.0, r.height());
                y += r.height();
                (i, rect)
            })
            .collect()
    }

    /// What the pointer would drop the dragged app on.
    fn drop_at(&self, x: f32, y: f32) -> Option<Drop> {
        let from = self.drag.as_ref().map(|d| d.cell);
        match self.chip_at(x, y) {
            Some(None) => return Some(Drop::NewTab),
            // "All apps" takes no drop: every app is in it already
            Some(Some(i)) => return (i > 0).then(|| Drop::Tab(i - 1)),
            None => {}
        }
        if !self.lay.grid().contains(x, y) {
            return None;
        }
        let per = self.lay.per_page();
        (self.page * per..self.cells.len().min((self.page + 1) * per)).find(|&i| Some(i) != from && self.lay.cell(i, self.page as f32).contains(x, y)).map(Drop::Cell)
    }

    // ---- what the clicks do ----

    fn launch(&self, app: App, cx: &mut Cx) {
        if self.fixed {
            return cx.close();
        }
        cx.close_then(move || apps::launch(&app));
    }

    /// A click (or Enter) on a cell: the app starts (in the picker: its tick turns), a folder opens.
    fn activate(&mut self, i: usize, cx: &mut Cx) {
        match self.cells.get(i).cloned() {
            Some(Cell::App(app)) => match self.picking {
                Some(t) => {
                    self.tabs.toggle_app(t, &key_of(&app));
                }
                None => self.launch(app, cx),
            },
            Some(Cell::Folder { slot, .. }) => self.open_folder(slot, false),
            None => {}
        }
    }

    fn open_folder(&mut self, slot: usize, rename: bool) {
        let Some((_, name, _)) = self.folder_cell(slot) else { return };
        let name = name.to_string();
        (self.folder, self.folder_was, self.menu) = (Some(slot), Some(slot), None);
        if rename {
            (self.edit, self.all) = (Edit::Folder { name }, true);
        }
    }

    fn close_folder(&mut self) {
        if matches!(self.edit, Edit::Folder { .. }) {
            self.commit();
        }
        self.folder = None;
    }

    fn new_folder_name() -> &'static str {
        t!("Новая папка", "New folder", ja: "新しいフォルダー", pt: "Nova pasta", zh: "新建文件夹")
    }

    fn start_tab(&mut self, with: Option<App>) {
        (self.edit, self.all, self.menu, self.folder) = (Edit::NewTab { name: String::new(), with }, false, None, None);
        self.lay_chips();
        // the field takes the "+" chip's place at the end of the row: a row that is scrolled shows it
        self.tabs_scroll = (self.chips_w - (self.lay.tabs_row().w - 16.0)).max(0.0);
    }

    /// Enter in a name's field, or a click beside it: the tab is made or renamed, the folder renamed.
    fn commit(&mut self) {
        match std::mem::replace(&mut self.edit, Edit::None) {
            Edit::None => {}
            Edit::NewTab { name, with } => {
                if let Some(t) = self.tabs.add_tab(&name) {
                    let name = self.tabs.tabs[t].name.clone();
                    match with {
                        Some(app) => {
                            self.tabs.add_app(t, &key_of(&app));
                            self.pulse = Some((t, None));
                            self.say(tf!("Вкладка «{}» создана, в ней {}", "Tab “{}” created with {}", ja: "タブ「{}」を {} で作成しました", pt: "Aba “{}” criada com {}", zh: "已创建标签页“{}”，包含 {}", name, app.name), None);
                        }
                        // a tab made with "+" starts in the picker
                        None => self.picking = Some(t),
                    }
                    self.show_tab(Some(t));
                }
            }
            Edit::Rename { tab, name } => {
                self.tabs.rename_tab(tab, &name);
            }
            Edit::Folder { name } => {
                if let Some(slot) = self.folder.or(self.folder_was) {
                    self.tabs.rename_folder(self.place(), slot, &name, t!("Папка", "Folder", ja: "フォルダー", pt: "Pasta", zh: "文件夹"));
                    self.fill();
                }
            }
        }
        self.all = false;
        self.lay_chips();
    }

    /// An app dropped on a chip, on "+" or on another cell.
    fn drop_on(&mut self, app: App, target: Drop) {
        let id = key_of(&app);
        match target {
            Drop::Tab(t) => {
                let Some(tab) = self.tabs.tabs.get(t).map(|t| t.name.clone()) else { return };
                let text = if self.tabs.add_app(t, &id) {
                    tf!("«{}» теперь во вкладке «{}»", "{} added to {}", ja: "{} を「{}」に追加しました", pt: "{} adicionado a {}", zh: "已将 {} 添加到“{}”", app.name, tab)
                } else {
                    tf!("{} уже есть во вкладке «{}»", "{} is already in {}", ja: "{} は既に「{}」にあります", pt: "{} já está em {}", zh: "{} 已在“{}”中", app.name, tab)
                };
                self.pulse = Some((t, None));
                self.say(text, None);
                self.fill();
            }
            Drop::NewTab => self.start_tab(Some(app)),
            Drop::Cell(i) => self.merge_into(i, app),
        }
    }

    /// The app joins the folder in cell `i`, or makes one with the app there (which opens to be named).
    fn merge_into(&mut self, i: usize, app: App) {
        let (id, place) = (key_of(&app), self.place());
        match self.cells.get(i).cloned() {
            Some(Cell::App(target)) => {
                if let Some(slot) = self.tabs.merge(place, Onto::App(&key_of(&target)), &id, Self::new_folder_name()) {
                    self.fill();
                    self.open_folder(slot, true);
                }
            }
            Some(Cell::Folder { slot, name, .. }) if self.tabs.merge(place, Onto::Folder(slot), &id, "").is_some() => {
                self.say(tf!("{} теперь в папке «{}»", "{} moved to {}", ja: "{} を「{}」に移動しました", pt: "{} movido para {}", zh: "已将 {} 移到“{}”", app.name, name), None);
                self.fill();
            }
            _ => {}
        }
    }

    fn open_menu(&mut self, of: MenuOf, at: (f32, f32)) {
        let rows = self.menu_of(&of);
        self.menu = (!rows.is_empty()).then_some(Menu { of, at, rows });
        self.keys.set(false);
    }

    /// The rows of a menu, as the design lists them (the app's keeps what the old Start menu offered: as administrator, the
    /// file's place, the pin).
    fn menu_of(&self, of: &MenuOf) -> Vec<MenuRow> {
        let item = |icon: &'static str, label: &str, act: Act| MenuRow::Item { icon, label: label.to_string(), act, danger: false, on: false };
        let rename = t!("Переименовать", "Rename", ja: "名前の変更", pt: "Renomear", zh: "重命名");
        let open = t!("Открыть", "Open", ja: "開く", pt: "Abrir", zh: "打开");
        match of {
            MenuOf::App(app, in_folder) => {
                let mut v = vec![item(G_OPEN, open, Act::Open(app.clone()))];
                if !self.fixed && apps::is_file(app) {
                    v.push(item(G_SHIELD, t!("Запуск от имени администратора", "Run as administrator", ja: "管理者として実行", pt: "Executar como administrador", zh: "以管理员身份运行"), Act::Admin(app.clone())));
                    v.push(item(G_REVEAL, t!("Расположение файла", "Open file location", ja: "ファイルの場所を開く", pt: "Abrir local do arquivo", zh: "打开文件所在位置"), Act::Reveal(app.clone())));
                }
                if !self.fixed {
                    let pinned = apps::start_pinned(&key_of(app));
                    let label = if pinned {
                        t!("Убрать из Пуска", "Remove from Start", ja: "スタートから削除", pt: "Remover do Iniciar", zh: "从开始菜单移除")
                    } else {
                        t!("Добавить в Пуск", "Add to Start", ja: "スタートに追加", pt: "Adicionar ao Iniciar", zh: "添加到开始菜单")
                    };
                    v.push(item(G_PIN, label, Act::Pin(app.clone())));
                }
                if !self.tabs.tabs.is_empty() {
                    v.push(MenuRow::Rule);
                    v.push(MenuRow::Head(t!("Показывать во вкладках", "Show in tabs", ja: "タブに表示", pt: "Mostrar nas abas", zh: "显示在标签页中").to_string()));
                    for (t, tab) in self.tabs.tabs.iter().enumerate() {
                        v.push(MenuRow::Item { icon: G_TAG, label: tab.name.clone(), act: Act::ToggleTab(t, app.clone()), danger: false, on: self.tabs.has(t, &key_of(app)) });
                    }
                }
                v.push(MenuRow::Rule);
                match in_folder {
                    Some(slot) => v.push(item(G_OUT, t!("Убрать из папки", "Remove from folder", ja: "フォルダーから出す", pt: "Remover da pasta", zh: "移出文件夹"), Act::RemoveFromFolder(*slot, app.clone()))),
                    None => {
                        let folders: Vec<(usize, &str)> = self.cells.iter().filter_map(|c| if let Cell::Folder { slot, name, .. } = c { Some((*slot, name.as_str())) } else { None }).take(4).collect();
                        if !folders.is_empty() {
                            v.push(MenuRow::Head(t!("Переместить в папку", "Move to folder", ja: "フォルダーに移動", pt: "Mover para a pasta", zh: "移到文件夹").to_string()));
                            v.extend(folders.into_iter().map(|(slot, name)| item(G_FOLDER, name, Act::MoveToFolder(slot, app.clone()))));
                        }
                        v.push(item(G_NEW_FOLDER, t!("Новая папка с этим приложением", "New folder with this app", ja: "このアプリで新しいフォルダー", pt: "Nova pasta com este app", zh: "用此应用新建文件夹"), Act::NewFolderWith(app.clone())));
                    }
                }
                v.push(item(PLUS, t!("Новая вкладка с этим приложением", "New tab with this app", ja: "このアプリで新しいタブ", pt: "Nova aba com este app", zh: "用此应用新建标签页"), Act::NewTabWith(app.clone())));
                v
            }
            MenuOf::Folder(slot) => vec![
                item(G_OPEN, open, Act::OpenFolder(*slot)),
                item(G_PEN, rename, Act::RenameFolder(*slot)),
                MenuRow::Rule,
                item(G_UNPACK, t!("Расформировать папку", "Unpack folder", ja: "フォルダーを解除", pt: "Desfazer pasta", zh: "解散文件夹"), Act::Unpack(*slot)),
            ],
            MenuOf::Tab(t) => {
                let mut v = vec![
                    item(G_PEN, rename, Act::RenameTab(*t)),
                    item(G_GRID, t!("Выбрать приложения", "Choose apps", ja: "アプリを選択", pt: "Escolher apps", zh: "选择应用"), Act::ChooseApps(*t)),
                ];
                if *t > 0 {
                    v.push(item(G_LEFT, t!("Сдвинуть влево", "Move left", ja: "左へ移動", pt: "Mover para a esquerda", zh: "左移"), Act::MoveTab(*t, -1)));
                }
                if t + 1 < self.tabs.tabs.len() {
                    v.push(item(G_RIGHT, t!("Сдвинуть вправо", "Move right", ja: "右へ移動", pt: "Mover para a direita", zh: "右移"), Act::MoveTab(*t, 1)));
                }
                v.push(MenuRow::Rule);
                v.push(MenuRow::Item { icon: G_TRASH, label: t!("Удалить вкладку", "Delete tab", ja: "タブを削除", pt: "Excluir aba", zh: "删除标签页").to_string(), act: Act::DeleteTab(*t), danger: true, on: false });
                v
            }
            MenuOf::Tabs => vec![item(PLUS, t!("Новая вкладка", "New tab", ja: "新しいタブ", pt: "Nova aba", zh: "新建标签页"), Act::NewTab)],
            MenuOf::Desk(i) => {
                let mut v = vec![item(G_PICTURE, super::taskview::choose_label(), Act::DeskWall(*i))];
                if self.desks.get(*i).is_some_and(|d| d.own_wall) {
                    v.push(item(G_MAIN_PICTURE, super::taskview::main_label(), Act::DeskMainWall(*i)));
                }
                v
            }
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx) {
        let place = self.place();
        // a tick in "Show in tabs" leaves the menu open, to tick another
        let menu = self.menu.take();
        match act {
            Act::DeskWall(i) => {
                let on = self.on_desk.clone();
                cx.close_then(move || on(DeskPick::Wallpaper(i)));
            }
            Act::DeskMainWall(i) => {
                let on = self.on_desk.clone();
                cx.close_then(move || on(DeskPick::MainWallpaper(i)));
            }
            Act::Open(app) => self.launch(app, cx),
            Act::Admin(app) => cx.close_then(move || apps::launch_admin(&app)),
            Act::Reveal(app) => cx.close_then(move || apps::reveal(&app)),
            Act::Pin(app) => {
                apps::start_toggle(&key_of(&app));
                self.update();
            }
            Act::ToggleTab(t, app) => {
                self.tabs.toggle_app(t, &key_of(&app));
                self.fill();
                if let Some(m) = menu {
                    self.open_menu(m.of, m.at);
                }
            }
            Act::MoveToFolder(slot, app) => {
                if let Some(i) = self.folder_cell(slot).map(|f| f.0) {
                    self.merge_into(i, app);
                }
            }
            Act::NewFolderWith(app) => {
                if let Some(slot) = self.tabs.new_folder_with(place, &key_of(&app), Self::new_folder_name()) {
                    self.fill();
                    self.open_folder(slot, true);
                }
            }
            Act::NewTabWith(app) => self.start_tab(Some(app)),
            Act::RemoveFromFolder(slot, app) => {
                self.tabs.remove_from_folder(place, slot, &key_of(&app));
                self.fill();
            }
            Act::OpenFolder(slot) => self.open_folder(slot, false),
            Act::RenameFolder(slot) => self.open_folder(slot, true),
            Act::Unpack(slot) => {
                self.tabs.unpack(place, slot);
                self.folder = None;
                self.fill();
            }
            Act::RenameTab(t) => self.rename_tab(t),
            Act::ChooseApps(t) => {
                self.picking = Some(t);
                self.show_tab(Some(t));
            }
            Act::MoveTab(t, dir) => {
                if let Some(to) = self.tabs.move_tab(t, dir) {
                    // the tab that is shown stays the one that is shown
                    self.tab = self.tab.map(|cur| if cur == t { to } else if cur == to { t } else { cur });
                    self.lay_chips();
                }
            }
            Act::DeleteTab(t) => self.delete_tab(t),
            Act::NewTab => self.start_tab(None),
        }
    }

    fn rename_tab(&mut self, t: usize) {
        let Some(name) = self.tabs.tabs.get(t).map(|t| t.name.clone()) else { return };
        (self.edit, self.all, self.menu) = (Edit::Rename { tab: t, name }, true, None);
        self.lay_chips();
    }

    fn delete_tab(&mut self, t: usize) {
        let Some(gone) = self.tabs.delete_tab(t) else { return };
        let text = tf!("Вкладка «{}» удалена", "Tab “{}” deleted", ja: "タブ「{}」を削除しました", pt: "Aba “{}” excluída", zh: "已删除标签页“{}”", gone.name);
        self.say(text, Some((t, gone)));
        let shown = match self.tab {
            Some(cur) if cur == t => None,
            Some(cur) if cur > t => Some(cur - 1),
            cur => cur,
        };
        self.picking = None;
        self.show_tab(shown);
    }

    fn undo(&mut self) {
        if let Some((at, tab)) = self.toast.take().and_then(|t| t.undo) {
            let at = self.tabs.restore_tab(at, tab);
            self.pulse = Some((at, None));
            self.show_tab(Some(at));
        }
    }

    // ---- drawing ----

    /// The picture of an app: the design's glyph for a built-in one, else its icon once the icon thread has it.
    fn art(&self, app: &App) -> Art {
        if self.fixed {
            return crate::start_demo::art(&key_of(app));
        }
        match apps::glyph_ready(&app.path) {
            Some(d) => {
                let (a, b) = apps::glyph_tint(d);
                Art::Tile(d, a, b)
            }
            None => apps::icon_ready(&app.path).filter(|ic| !ic.is_invalid()).map_or(Art::Wait, Art::Icon),
        }
    }

    /// An app's picture in a square of `size` around a point: the tile of the design (`.tile`: radius 16 of 56, a lit top edge,
    /// a shadow under it) or the icon.
    fn draw_art(c: &mut Canvas<'_>, art: Art, (cx, cy): (f32, f32), size: f32) {
        let r = Rect::new(cx - size / 2.0, cy - size / 2.0, size, size);
        let k = size / TILE;
        match art {
            Art::Tile(d, a, b) => {
                let dark = a == 0x3d404b;
                if size >= 40.0 {
                    c.shadow(r, 16.0 * k, 6.0, 14.0, Rgba::new(0.0, 0.0, 0.0, 0.28));
                }
                c.gradient_angle(r, 16.0 * k, 160.0, &[(0.0, raw(a)), (1.0, raw(b))]);
                c.inset_edge(r, 16.0 * k, 1.0, Rgba::pure_white(if dark { 0.14 } else { 0.3 }));
                c.ring(r, 16.0 * k, if dark { 1.0 } else { 0.5 }, if dark { Rgba::pure_white(0.07) } else { Rgba::new(0.0, 0.0, 0.0, 0.25) });
                c.icon(d, (cx, cy), 26.0 * k, 1.8, Rgba::pure_white(1.0), 0.0);
            }
            Art::Icon(ic) => c.hicon(ic, r, 1.0),
            Art::Wait => {}
        }
    }

    /// One of the small squares a folder's tile shows for its apps.
    fn draw_mini(c: &mut Canvas<'_>, art: Art, r: Rect) {
        match art {
            Art::Tile(_, a, b) => {
                c.gradient_angle(r, 3.5, 160.0, &[(0.0, raw(a)), (1.0, raw(b))]);
                c.inset_edge(r, 3.5, 0.5, Rgba::pure_white(0.3));
            }
            Art::Icon(ic) => c.hicon(ic, r, 1.0),
            Art::Wait => c.fill(r, 3.5, Rgba::white(0.3)),
        }
    }

    /// `<kbd>` of the design: 11 px, a faint plate with a lit lower edge. Returns its width.
    fn kbd(c: &mut Canvas<'_>, x: f32, cy: f32, key: &str) -> f32 {
        let w = (c.measure(key, Font::new(11.0, 500)) + 12.0).ceil();
        let r = Rect::new(x, cy - 9.0, w, 18.0);
        c.fill(r, 4.0, Rgba::white(0.08));
        c.inset_edge(r, 4.0, -1.0, Rgba::white(0.1));
        c.text(key, r, Font::new(11.0, 500), MUTED, Align::Center);
        w
    }

    /// A card of the design on the veil (`.glass` and its like): the tint, a dark ring outside, a faint one inside.
    fn card(c: &mut Canvas<'_>, r: Rect, radius: f32, alpha: f32, ring: f32) {
        c.ring(r.inset(-1.0), radius + 1.0, 1.0, Rgba::new(0.0, 0.0, 0.0, 0.4));
        c.fill(r, radius, Rgba::css(16, 17, 24, alpha));
        c.ring(r, radius, 1.0, Rgba::white(ring));
    }

    /// The solid button of the design (`.pbtn`): the accent, 36 high, round ends. Returns the width it takes.
    fn solid_button(c: &mut Canvas<'_>, f: &mut Frame<'_>, id: i32, r: Rect, label: &str, accent: Rgba) {
        let hot = f.hover(id, 200, EASE);
        let k = f.tween(id, 2, if f.press == Some(id) { 0.96 } else { 1.0 }, 150, EASE);
        c.transformed(r.cx(), r.cy(), k, 0.0, 0.0, |c| {
            c.fill(r, 18.0, accent.accent_fill());
            c.fill(r, 18.0, Rgba::pure_white(0.1 * hot));
            c.text(label, r, Font::new(13.0, 600), ON_ACCENT, Align::Center);
        });
    }

    fn draw_desks(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, accent: Rgba) {
        let (tiles, add) = self.desk_rects();
        if self.walls.is_none() {
            self.walls = Some(self.desks.iter().map(|d| if d.wallpaper.is_empty() { None } else { c.image(&d.wallpaper, DESK.0, DESK.1) }).collect());
        }
        for (i, &r) in tiles.iter().enumerate() {
            let d = &self.desks[i];
            // `dropIn`: each tile comes down 12 px, 30 ms after the one before it
            let rise = f.rise(i as u32 * 30, 300, SNAP, -12.0, 1.0);
            let hot = f.hover(DESK_ID + i as i32, 300, SPRING);
            let wall = self.walls.as_ref().and_then(|w| w.get(i)).and_then(Option::as_ref);
            rise.draw(c, (r.cx(), r.cy()), |c| {
                let r = r.shift(0.0, -2.0 * hot);
                c.shadow(r, 10.0, 10.0, 26.0, Rgba::new(0.0, 0.0, 0.0, if d.current { 0.45 } else { 0.32 }));
                if d.current {
                    c.ring(r.inset(-2.0), 12.0, 2.0, accent);
                } else {
                    c.ring(r.inset(-1.0), 11.0, 1.0, Rgba::white(0.16));
                }
                c.fill(r, 10.0, Rgba::new(11.0 / 255.0, 13.0 / 255.0, 20.0 / 255.0, 1.0));
                match wall {
                    Some(p) => c.picture_cover(p, r, 10.0, 0.62),
                    // no wallpaper to show: the tile is lit from its corner, like a desktop at night
                    None => c.gradient_angle(r, 10.0, 150.0, &[(0.0, raw(0x233352)), (1.0, raw(0x0b0d14))]),
                }
                c.clipped(r, |c| {
                    for (k, &(_, (x, y, w, h))) in d.wins.iter().enumerate() {
                        let m = Rect::new((r.x + x * r.w).round(), (r.y + y * r.h).round(), (w * r.w).max(8.0).round(), (h * r.h).max(6.0).round());
                        super::taskview::draw_mini(c, m, 4.0, 7.0, d.icons.get(k).and_then(Option::as_ref));
                    }
                });
                // the bar at the tile's foot
                c.clipped(Rect::new(r.x, r.y + r.h - 6.0, r.w, 6.0), |c| c.fill(r, 10.0, Rgba::css(20, 21, 27, 0.9)));
                c.text_fit(&d.name, Rect::new(r.x - 10.0, self.lay.top + DESK.1 + 8.0, r.w + 20.0, 16.0), Font::new(12.0, 500), if d.current { INK } else { MUTED }, Align::Center);
            });
        }
        if let Some(r) = add {
            let rise = f.rise(120, 300, SNAP, -12.0, 1.0);
            let hot = f.hover(NEW_DESK, 300, SPRING);
            rise.draw(c, (r.cx(), r.cy()), |c| {
                let r = r.shift(0.0, -2.0 * hot);
                c.fill(r, 10.0, Rgba::white(0.07 + 0.03 * hot));
                c.ring(r, 10.0, 1.0, Rgba::white(0.12));
                c.icon(PLUS, (r.cx(), r.cy()), 20.0, 2.0, MUTED, 0.0);
                let label = t!("Новый рабочий стол", "New desktop", ja: "新しいデスクトップ", pt: "Nova área de trabalho", zh: "新建桌面");
                c.text_fit(label, Rect::new(r.x - 30.0, self.lay.top + DESK.1 + 8.0, r.w + 60.0, 16.0), Font::new(12.0, 500), MUTED, Align::Center);
            });
        }
    }

    fn draw_field(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, accent: Rgba) {
        let r = self.lay.field();
        let on = f.tween(FIELD, 1, f32::from(self.focus && matches!(self.edit, Edit::None)), 160, EASE);
        c.shadow(r, 18.0, 24.0, 60.0, Rgba::new(0.0, 0.0, 0.0, 0.45));
        c.ring(r.inset(-1.0), 19.0, 1.0, Rgba::new(0.0, 0.0, 0.0, 0.5));
        c.fill(r, 18.0, Rgba::css(16, 17, 24, 0.8 + 0.06 * on));
        c.ring(r, 18.0, 1.0, Rgba::white(0.12 * (1.0 - on)));
        c.inset_edge(r, 18.0, 1.0, Rgba::white(0.08 * (1.0 - on)));
        c.ring(r, 18.0, 1.5, accent.accent_text().fade(on));
        c.icon(icons::SEARCH, (r.x + 20.0 + 10.0, r.cy()), 20.0, 2.0, accent.accent_text(), 0.0);

        // the two keys at the right end: Alt Space (what opens WinRust's own search from anywhere)
        let mut x = r.x + r.w - 12.0;
        for key in ["Space", "Alt"] {
            let w = (c.measure(key, Font::new(11.0, 500)) + 12.0).ceil();
            x -= w;
            Self::kbd(c, x, r.cy(), key);
            x -= 4.0;
        }
        if !self.query.is_empty() {
            let b = self.clear_rect();
            let hot = f.hover(CLEAR, 180, EASE);
            c.circle(b.cx(), b.cy(), 13.0, Rgba::white(0.07 + 0.09 * hot));
            c.icon(CROSS, (b.cx(), b.cy()), 12.0, 2.4, MUTED.mix(INK, hot), 90.0 * hot);
            x = b.x;
        }
        let tx = r.x + 20.0 + 20.0 + 12.0;
        let text = Rect::new(tx, r.cy() - 22.0, x - 8.0 - tx, 44.0);
        let font = Font::new(17.0, 500);
        if self.query.is_empty() {
            let hint = match self.picking.and_then(|t| self.tabs.tabs.get(t)) {
                Some(tab) => tf!("Найти приложения для «{}»", "Find apps for “{}”", ja: "「{}」に追加するアプリを検索", pt: "Encontrar apps para “{}”", zh: "查找要添加到“{}”的应用", tab.name),
                None => t!("Поиск приложений, файлов, параметров", "Type to search apps, files, settings", ja: "アプリ、ファイル、設定を検索", pt: "Digite para pesquisar apps, arquivos, configurações", zh: "输入以搜索应用、文件、设置").to_string(),
            };
            c.text_fit(&hint, text, font, DIM, Align::Start);
        } else {
            if self.all && matches!(self.edit, Edit::None) {
                let w = c.measure(&self.query, font).min(text.w);
                c.fill(Rect::new(tx, r.cy() - 11.0, w, 22.0), 2.0, accent.alpha(0.45));
            }
            c.text_fit(&self.query, text, font, INK, Align::Start);
        }
        // the caret blinks while the field has the keys
        if self.focus && matches!(self.edit, Edit::None) && (f.now / 530).is_multiple_of(2) {
            let w = c.measure(&self.query, font).min(text.w);
            c.fill(Rect::new(tx + w, r.cy() - 10.0, 1.0, 20.0), 0.0, accent.accent_text());
        }
    }

    /// The field a name is typed in, in a chip's place (`.chip-in`) or over a folder's title: its radius, font and whether the
    /// text is centred; the name, whether all of it is selected, and what an empty field says.
    fn draw_input(c: &mut Canvas<'_>, f: &Frame<'_>, r: Rect, (radius, font, centre): (f32, Font, bool), (name, all, placeholder): (&str, bool, &str), accent: Rgba) {
        c.shadow(r, radius, 8.0, 20.0, Rgba::new(0.0, 0.0, 0.0, 0.3));
        c.fill(r, radius, Rgba::css(16, 17, 24, 0.88));
        c.ring(r, radius, 1.5, accent.accent_text());
        let w = c.measure(name, font);
        let tx = if centre { r.cx() - w / 2.0 } else { r.x + 16.0 };
        if name.is_empty() {
            c.text(placeholder, Rect::new(r.x + 16.0, r.y, r.w - 32.0, r.h), font, DIM, if centre { Align::Center } else { Align::Start });
        } else {
            if all {
                c.fill(Rect::new(tx - 1.0, r.cy() - font.size * 0.75, w + 2.0, font.size * 1.5), 2.0, accent.alpha(0.45));
            }
            c.text(name, Rect::new(tx, r.y, w + 2.0, r.h), font, INK, Align::Start);
        }
        if (f.now / 530).is_multiple_of(2) {
            c.fill(Rect::new(tx + if name.is_empty() { 0.0 } else { w }, r.cy() - font.size * 0.7, 1.0, font.size * 1.4), 0.0, accent.accent_text());
        }
    }

    fn draw_tabs(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, accent: Rgba) {
        // the chips' widths as the text really is: the hit tests read them from the next click on
        let font = Font::new(13.0, 500);
        let mut texts: Vec<String> = std::iter::once(Self::all_label().to_string()).chain(self.tabs.tabs.iter().map(|t| t.name.clone())).collect();
        texts.extend(self.add_label().map(str::to_string));
        match &self.edit {
            Edit::NewTab { name, .. } | Edit::Rename { name, .. } => texts.push(Self::edit_shown(name).to_string()),
            _ => {}
        }
        for t in texts {
            let w = c.measure(&t, font);
            self.widths.insert(t, w);
        }
        self.lay_chips();

        let row = self.lay.tabs_row();
        let dragging = self.drag.as_ref().filter(|d| d.live).map(|d| d.over);
        let shown = if self.picking.is_some() { None } else { Some(self.tab.map_or(0, |t| t + 1)) };
        let add = self.add_rect();
        let chips: Vec<Rect> = (0..self.chips.len()).filter_map(|i| self.chip(i)).collect();
        let pulse = self.pulse.and_then(|(t, t0)| t0.map(|t0| (t, f.now.saturating_sub(t0) as f32 / 600.0))).filter(|p| p.1 < 1.0);
        c.clipped(Rect::new(row.x, row.y - 6.0, row.w, row.h + 12.0), |c| {
            for (i, &r) in chips.iter().enumerate() {
                if let Edit::Rename { tab, name } = &self.edit
                    && tab + 1 == i
                {
                    Self::draw_input(c, f, r, (18.0, font, false), (name, self.all, ""), accent);
                    continue;
                }
                let id = TAB + i as i32;
                let on = shown == Some(i);
                let hot = f.hover(id, 200, EASE);
                let over = i > 0 && dragging == Some(Some(Drop::Tab(i - 1)));
                let k_over = f.tween(id, 2, f32::from(over), 200, SPRING);
                // `pulse`: the chip swells to 1.12 and back as an app joins its tab
                let bump = pulse.filter(|p| p.0 + 1 == i).map_or(0.0, |p| (p.1 / 0.35).min(1.0) * (1.0 - ((p.1 - 0.35) / 0.65).clamp(0.0, 1.0)));
                let label = if i == 0 { Self::all_label().to_string() } else { self.tabs.tabs[i - 1].name.clone() };
                c.transformed(r.cx(), r.cy(), 1.0 + 0.07 * k_over + 0.12 * bump, 0.0, 0.0, |c| {
                    if bump > 0.0 {
                        c.ring(r.inset(-6.0 * bump), 18.0 + 6.0 * bump, 6.0 * bump, accent.alpha(0.3 * (1.0 - bump)));
                    }
                    if on {
                        c.fill(r, 18.0, accent.accent_fill());
                    } else {
                        c.fill(r, 18.0, Rgba::white(0.08 + 0.06 * hot));
                        c.ring(r, 18.0, 1.0, Rgba::white(0.07));
                        c.fill(r, 18.0, accent.alpha(0.3 * k_over));
                    }
                    if i > 0 && dragging.is_some() {
                        if over {
                            c.ring(r, 18.0, 1.5, accent);
                        } else {
                            c.dashed_round(r, 18.0, 1.5, 3.0, 2.5, Rgba::white(0.38));
                        }
                    }
                    c.text(&label, r, font, if on { ON_ACCENT } else { SOFT.mix(INK, hot.max(k_over)) }, Align::Center);
                });
            }
            if let Edit::NewTab { name, .. } = &self.edit {
                let placeholder = Self::edit_shown("");
                Self::draw_input(c, f, add, (18.0, font, false), (name, self.all, placeholder), accent);
            } else {
                let hot = f.hover(TAB_ADD, 200, EASE);
                let over = dragging == Some(Some(Drop::NewTab));
                let k_over = f.tween(TAB_ADD, 2, f32::from(over), 200, SPRING);
                c.transformed(add.cx(), add.cy(), 1.0 + 0.07 * k_over, 0.0, 0.0, |c| {
                    c.fill(add, 18.0, Rgba::white(0.08 + 0.06 * hot));
                    c.ring(add, 18.0, 1.0, Rgba::white(0.07));
                    c.fill(add, 18.0, accent.alpha(0.3 * k_over));
                    if dragging.is_some() {
                        if over {
                            c.ring(add, 18.0, 1.5, accent);
                        } else {
                            c.dashed_round(add, 18.0, 1.5, 3.0, 2.5, Rgba::white(0.38));
                        }
                    }
                    match self.add_label() {
                        Some(label) => {
                            c.icon(PLUS, (add.x + 12.0 + 8.0, add.cy()), 16.0, 2.2, SOFT, 0.0);
                            c.text(label, Rect::new(add.x + 34.0, add.y, add.w - 34.0 - 16.0 + 2.0, add.h), font, SOFT.mix(INK, hot), Align::Start);
                        }
                        None => c.icon(PLUS, (add.cx(), add.cy()), 16.0, 2.2, MUTED.mix(INK, hot), 0.0),
                    }
                });
            }
        });
    }

    /// The picker's head in the chips' place: whose apps are being chosen, how many are, and "Done".
    fn draw_pick_head(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, accent: Rgba, t: usize) {
        let row = self.lay.tabs_row();
        let x = self.lay.cx - self.lay.wide() / 2.0;
        let name = self.tabs.tabs.get(t).map_or("", |t| t.name.as_str());
        let title = tf!("Приложения для «{}»", "Choose apps for “{}”", ja: "「{}」のアプリを選択", pt: "Escolha os apps para “{}”", zh: "为“{}”选择应用", name);
        let font = Font::new(15.0, 600);
        let w = c.measure(&title, font);
        c.text(&title, Rect::new(x, row.y, w + 2.0, row.h), font, INK, Align::Start);
        let count = match self.tabs.count(t) {
            0 => t!("Пока ничего не выбрано", "Nothing selected yet", ja: "まだ何も選択されていません", pt: "Nada selecionado ainda", zh: "尚未选择").to_string(),
            1 => t!("Выбрано приложений: 1", "1 app selected", ja: "1 個のアプリを選択", pt: "1 app selecionado", zh: "已选择 1 个应用").to_string(),
            n => tf!("Выбрано приложений: {}", "{} apps selected", ja: "{} 個のアプリを選択", pt: "{} apps selecionados", zh: "已选择 {} 个应用", n),
        };
        c.text_fit(&count, Rect::new(x + w + 10.0, row.y + 1.0, 300.0, row.h), Font::new(13.0, 400), MUTED, Align::Start);
        let label = t!("Готово", "Done", ja: "完了", pt: "Concluir", zh: "完成");
        self.done_w = (c.measure(label, Font::new(13.0, 600)) + 36.0).ceil();
        Self::solid_button(c, f, PICK_DONE, self.pick_done_rect(), label, accent);
    }

    fn draw_grid(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, accent: Rgba) {
        let g = self.lay.grid();
        let page = f.tween(K_PAGE, 0, self.page as f32, 450, SPRING);
        let t0 = self.grid_t0.unwrap_or(f.now); // stamped by `draw`
        if f.now < t0 + 900 {
            self.busy_until = self.busy_until.max(t0 + 900);
        }
        let per = self.lay.per_page();
        // the pages slide inside the grid's box; a tile that lifts or swells under the pointer may reach a little beyond it
        c.clipped(Rect::new(g.x, g.y - 8.0, g.w, g.h + 16.0), |c| {
            for i in 0..self.cells.len() {
                let r = self.lay.cell(i, page);
                if r.x + r.w < g.x || r.x > g.x + g.w {
                    continue;
                }
                // `itA`: each app rises 10 px into place, a row after a row and a column after a column
                let k = i % per;
                let rise = rise_since(f.now, t0, 30 + (k / self.lay.cols) as u32 * 30 + (k % self.lay.cols) as u32 * 8, 300, SNAP, 10.0, 0.94);
                rise.draw(c, (r.cx(), r.cy()), |c| self.draw_cell(c, f, i, r, accent));
            }
        });
    }

    fn draw_cell(&self, c: &mut Canvas<'_>, f: &mut Frame<'_>, i: usize, r: Rect, accent: Rgba) {
        let id = i as i32;
        let drag = self.drag.as_ref().filter(|d| d.live);
        let dragged = drag.is_some_and(|d| d.cell == i);
        let merge = f.tween(id, 3, f32::from(drag.is_some_and(|d| d.over == Some(Drop::Cell(i)))), 200, SPRING);
        let by_keys = self.keys.get() && f.hover == Some(id) && self.menu.is_none();
        let hot = if drag.is_some() { 0.0 } else { f.hover(id, 300, SPRING) };
        let down = f.tween(id, 2, f32::from(f.press == Some(id) && drag.is_none()), 150, SPRING);
        let ticked = self.picking.and_then(|t| match &self.cells[i] {
            Cell::App(a) => Some(self.tabs.has(t, &key_of(a))),
            Cell::Folder { .. } => None,
        });
        if by_keys {
            c.fill(r, 18.0, Rgba::white(0.09));
            c.ring(r, 18.0, 1.5, accent.alpha(0.55));
        }
        if merge > 0.0 {
            c.fill(r, 18.0, accent.alpha(0.2 * merge));
            c.ring(r, 18.0, 1.5, accent.alpha(merge));
        }
        let (cx, cy) = (r.cx(), r.y + 9.0 + 36.0);
        let scale = (1.0 + 0.06 * hot + 0.14 * merge) * (1.0 - 0.06 * down) * if dragged { 0.9 } else { 1.0 };
        let opacity = if dragged { 0.35 } else if ticked == Some(false) { 0.5 + 0.35 * hot } else { 1.0 };
        c.faded(opacity, |c| {
            c.transformed(cx, cy, scale, 0.0, -3.0 * hot, |c| match &self.cells[i] {
                Cell::App(a) => Self::draw_art(c, self.art(a), (cx, cy), TILE),
                Cell::Folder { apps, .. } => self.draw_folder_tile(c, apps, (cx, cy)),
            });
        });
        if let Some(on) = ticked {
            // `.ck`: a round tick at the picture's top right corner
            let (x, y) = (r.cx() + 36.0 - 2.0 - 12.0, r.y + 9.0 + 2.0 + 12.0);
            let k = f.tween(id, 4, f32::from(on), 250, SPRING);
            c.circle(x, y, 12.0, Rgba::new(10.0 / 255.0, 12.0 / 255.0, 18.0 / 255.0, 0.55));
            c.ring(Rect::new(x - 12.0, y - 12.0, 24.0, 24.0), 12.0, 1.5, Rgba::pure_white(0.75 * (1.0 - k)));
            c.circle(x, y, 12.0, accent.accent_fill().fade(k));
            c.transformed(x, y, 0.4 + 0.6 * k, 0.0, 0.0, |c| c.icon(CHECK, (x, y), 12.0, 3.2, ON_ACCENT.fade(k), 0.0));
        }
        let name = match &self.cells[i] {
            Cell::App(a) => a.name.as_str(),
            Cell::Folder { name, .. } => name.as_str(),
        };
        c.text_fit(name, Rect::new(r.x + 3.0, r.y + 9.0 + 72.0 + 6.0, r.w - 6.0, 16.0), Font::new(12.5, 500), INK, Align::Center);
    }

    /// A folder's tile (`.tile.folder`): a pane of ink with up to nine of its apps in three columns.
    fn draw_folder_tile(&self, c: &mut Canvas<'_>, apps: &[App], (cx, cy): (f32, f32)) {
        let r = Rect::new(cx - TILE / 2.0, cy - TILE / 2.0, TILE, TILE);
        c.shadow(r, 16.0, 6.0, 14.0, Rgba::new(0.0, 0.0, 0.0, 0.22));
        c.fill(r, 16.0, Rgba::white(0.13));
        c.ring(r, 16.0, 1.0, Rgba::white(0.13));
        c.inset_edge(r, 16.0, 1.0, Rgba::white(0.12));
        let n = apps.len().min(9);
        let rows = n.div_ceil(3) as f32;
        let top = cy - (rows * 12.0 + (rows - 1.0) * 4.0) / 2.0;
        for (k, a) in apps.iter().take(9).enumerate() {
            Self::draw_mini(c, self.art(a), Rect::new(cx - 22.0 + (k % 3) as f32 * 16.0, top + (k / 3) as f32 * 16.0, 12.0, 12.0));
        }
    }

    fn draw_dots(&self, c: &mut Canvas<'_>, f: &mut Frame<'_>, accent: Rgba) {
        let dots = self.dots();
        let (n, last) = (self.pages(), dots.len().saturating_sub(1));
        for (i, &(p, r)) in dots.iter().enumerate() {
            let on = f32::from(p == self.page);
            let w = f.tween(DOT + p as i32, 1, 6.0 + 12.0 * on, 350, SPRING);
            let k = f.tween(DOT + p as i32, 2, on, 300, EASE);
            // an end dot with more pages beyond it is smaller
            let more = (i == 0 && p > 0) || (i == last && p + 1 < n);
            let ink = Rgba::white(0.3).mix(accent.accent_text(), k);
            if more && on < 0.5 {
                c.circle(r.cx(), r.cy(), 2.0, ink);
            } else {
                c.fill(Rect::new(r.cx() - w / 2.0, r.cy() - 3.0, w, 6.0), 3.0, ink);
            }
        }
    }

    /// A tab with nothing in it yet: what to do about it, in the grid's place.
    /// The picker's field matches no app.
    fn draw_no_match(&self, c: &mut Canvas<'_>) {
        let g = self.lay.grid();
        let text = tf!("Нет приложений по запросу «{}»", "No apps match “{}”", ja: "「{}」に一致するアプリはありません", pt: "Nenhum app corresponde a “{}”", zh: "没有与“{}”匹配的应用", self.query.trim());
        c.text_fit(&text, Rect::new(g.x, g.y + 40.0, g.w, 22.0), Font::new(15.0, 500), MUTED, Align::Center);
    }

    fn draw_empty(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, accent: Rgba) {
        let (cx, top) = (self.lay.cx, self.empty_top());
        let name = self.tab.and_then(|t| self.tabs.tabs.get(t)).map_or("", |t| t.name.as_str());
        let t0 = self.grid_t0.unwrap_or(f.now);
        let rise = rise_since(f.now, t0, 0, 300, SNAP, 8.0, 1.0);
        let title = tf!("Во вкладке «{}» пусто", "“{}” is empty", ja: "「{}」は空です", pt: "“{}” está vazia", zh: "“{}”是空的", name);
        let label = t!("Выбрать приложения", "Choose apps", ja: "アプリを選択", pt: "Escolher apps", zh: "选择应用");
        self.choose_w = (c.measure(label, Font::new(13.0, 600)) + 36.0).ceil();
        let button = self.choose_rect();
        rise.draw(c, (cx, top + 95.0), |c| {
            let tile = Rect::new(cx - 28.0, top, 56.0, 56.0);
            c.dashed_round(tile, 16.0, 1.5, 3.0, 2.5, Rgba::white(0.32));
            c.icon(PLUS, (cx, top + 28.0), 22.0, 2.0, MUTED, 0.0);
            c.text_fit(&title, Rect::new(cx - 300.0, top + 70.0, 600.0, 18.0), Font::new(15.0, 600), INK, Align::Center);
            let lines = [
                t!("Выберите приложения для этой вкладки", "Choose apps for this tab, or drag any app", ja: "このタブのアプリを選ぶか、", pt: "Escolha os apps desta aba ou arraste", zh: "为此标签页选择应用，"),
                t!("или перетащите на неё любое из «Все приложения».", "from All apps onto it.", ja: "「すべてのアプリ」からドラッグしてください。", pt: "qualquer app de Todos os apps para ela.", zh: "或从“所有应用”中拖入任意应用。"),
            ];
            for (n, line) in lines.iter().enumerate() {
                c.text(line, Rect::new(cx - 300.0, top + 98.0 + n as f32 * 19.0, 600.0, 19.0), Font::new(13.0, 400), MUTED, Align::Center);
            }
            Self::solid_button(c, f, CHOOSE, button, label, accent);
        });
    }

    /// The little picture on a tip of the onboarding card: the design animates each; here it stands at its telling moment.
    fn draw_well(c: &mut Canvas<'_>, r: Rect, n: usize, accent: Rgba) {
        c.fill(r, 14.0, Rgba::white(0.035));
        c.radial(r, 14.0, (r.cx(), r.y), (r.w * 0.6, r.h * 0.9), accent.alpha(0.16), 0.7);
        c.ring(r, 14.0, 1.0, Rgba::white(0.08));
        let at = |x: f32, y: f32, w: f32, h: f32| Rect::new(r.x + x, r.y + y, w, h);
        let tones = [(0xff9cba, 0xd6507d), (0xd4bbff, 0x8a60e6), (0x66d8c0, 0x21806c), (0xffc56e, 0xdf861c), (0x88ceff, 0x3a7de0), (0x72e3a3, 0x21925a)];
        let tile = |c: &mut Canvas<'_>, b: Rect, radius: f32, k: usize| c.gradient_angle(b, radius, 160.0, &[(0.0, raw(tones[k % 6].0)), (1.0, raw(tones[k % 6].1))]);
        match n {
            0 => {
                // a row of chips, the new one lit beside the plus, and its apps under it
                c.fill(at(12.0, 11.0, 20.0, 9.0), 4.5, Rgba::white(0.2));
                c.fill(at(35.0, 11.0, 15.0, 9.0), 4.5, Rgba::white(0.2));
                c.fill(at(53.0, 11.0, 17.0, 9.0), 4.5, accent.accent_fill());
                c.ring(at(73.0, 11.0, 9.0, 9.0), 4.5, 1.2, Rgba::white(0.55));
                c.icon(PLUS, (r.x + 77.5, r.y + 15.5), 5.0, 4.0, Rgba::white(0.85), 0.0);
                for k in 0..6 {
                    tile(c, at(26.0 + (k % 4) as f32 * 12.0, 30.0 + (k / 4) as f32 * 12.0, 8.0, 8.0), 2.5, k);
                }
            }
            1 => {
                // one app carried onto another, the folder's pane already around them
                c.fill(at(17.0, 18.0, 28.0, 28.0), 9.0, Rgba::white(0.16));
                c.ring(at(17.0, 18.0, 28.0, 28.0), 9.0, 1.0, Rgba::white(0.18));
                tile(c, at(21.0, 26.0, 10.0, 10.0), 3.0, 0);
                tile(c, at(33.0, 26.0, 10.0, 10.0), 3.0, 1);
                c.fill(at(21.0, 50.0, 20.0, 3.0), 2.0, Rgba::white(0.45));
                c.ring(at(56.0, 23.0, 18.0, 18.0), 5.5, 1.0, Rgba::white(0.22));
            }
            _ => {
                // the field with a word in it, what it found, and the two keys
                c.fill(at(12.0, 8.0, 72.0, 16.0), 8.0, Rgba::css(16, 17, 24, 0.94));
                c.ring(at(12.0, 8.0, 72.0, 16.0), 8.0, 1.5, accent.accent_text());
                c.icon(icons::SEARCH, (r.x + 21.0, r.y + 16.0), 8.0, 3.0, accent.accent_text(), 0.0);
                c.fill(at(29.0, 14.5, 30.0, 3.0), 2.0, Rgba::white(0.65));
                c.fill(at(12.0, 28.0, 72.0, 14.0), 5.0, accent.alpha(0.24));
                tile(c, at(16.0, 31.0, 8.0, 8.0), 2.5, 0);
                c.fill(at(28.0, 33.5, 26.0, 3.0), 2.0, Rgba::white(0.7));
                for (x, w, key) in [(17.0, 20.0, "Alt"), (40.0, 39.0, "Space")] {
                    c.fill(at(x, 46.0, w, 12.0), 3.5, Rgba::white(0.12));
                    c.inset_edge(at(x, 46.0, w, 12.0), 3.5, -1.5, Rgba::white(0.16));
                    c.text(key, at(x, 46.0, w, 11.0), Font::new(6.5, 600), MUTED, Align::Center);
                }
            }
        }
    }

    /// "Make it yours · three things to try": stands where the recent files will, until "Got it".
    fn draw_welcome(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, accent: Rgba) {
        let head = self.shelf_head();
        let rise = f.rise(160, 300, SNAP, 8.0, 1.0);
        let label = t!("Понятно", "Got it", ja: "OK", pt: "Entendi", zh: "知道了");
        self.got_w = (c.measure(label, Font::new(12.0, 600)) + 24.0).ceil();
        let got = self.got_it_rect();
        let hot = f.hover(GOT_IT, 200, EASE);
        let tips = [
            (t!("Группируйте приложения по вкладкам", "Group apps into tabs", ja: "アプリをタブにまとめる", pt: "Agrupe apps em abas", zh: "用标签页给应用分组"), t!("Нажмите + рядом со «Все приложения»", "Press + next to All apps", ja: "「すべてのアプリ」の横の + を押す", pt: "Pressione + ao lado de Todos os apps", zh: "点击“所有应用”旁的 +")),
            (t!("Создайте папку", "Make a folder", ja: "フォルダーを作る", pt: "Crie uma pasta", zh: "创建文件夹"), t!("Перетащите одно приложение на другое", "Drop an app on another", ja: "アプリを別のアプリに重ねる", pt: "Solte um app sobre outro", zh: "把一个应用拖到另一个上")),
            (t!("Поиск откуда угодно", "Search anywhere", ja: "どこからでも検索", pt: "Pesquise de qualquer lugar", zh: "随处搜索"), t!("Нажмите", "Press", ja: "押す:", pt: "Pressione", zh: "按")),
        ];
        rise.draw(c, (head.cx(), head.y + 60.0), |c| {
            let title = t!("Настройте под себя", "Make it yours", ja: "自分好みに", pt: "Deixe do seu jeito", zh: "打造你的专属");
            let w = c.measure(title, Font::new(13.0, 600));
            c.text(title, Rect::new(head.x, head.y, w + 2.0, head.h), Font::new(13.0, 600), INK, Align::Start);
            let rest = t!(" · три вещи, которые стоит попробовать", " · three things to try", ja: " · 試してほしい 3 つのこと", pt: " · três coisas para experimentar", zh: " · 三件值得一试的事");
            c.text_fit(rest, Rect::new(head.x + w, head.y, head.w - w - got.w - 12.0, head.h), Font::new(13.0, 400), MUTED, Align::Start);
            c.fill(got, 14.0, Rgba::white(0.08 + 0.04 * hot));
            c.text(label, got, Font::new(12.0, 600), INK, Align::Center);
            let w = (head.w - 24.0) / 3.0;
            for (n, (title, sub)) in tips.iter().enumerate() {
                let r = Rect::new(head.x + n as f32 * (w + 12.0), head.y + 34.0, w, 84.0);
                Self::card(c, r, 18.0, 0.62, 0.08);
                Self::draw_well(c, Rect::new(r.x + 10.0, r.y + 10.0, 96.0, 64.0), n, accent);
                let tx = r.x + 10.0 + 96.0 + 12.0;
                let tw = r.x + r.w - 12.0 - tx;
                c.text_fit(title, Rect::new(tx, r.cy() - 19.0, tw, 17.0), Font::new(13.0, 600), INK, Align::Start);
                let sw = c.measure(sub, Font::new(12.0, 400)).min(tw);
                c.text_fit(sub, Rect::new(tx, r.cy() + 1.0, tw, 16.0), Font::new(12.0, 400), MUTED, Align::Start);
                if n == 2 {
                    // the keys that open the search, after "Press"
                    let mut x = tx + sw + 4.0;
                    for key in ["Alt", "Space"] {
                        x += Self::kbd(c, x, r.cy() + 9.0, key) + 4.0;
                    }
                }
            }
        });
    }

    /// The picture of a recent file in a 36 px square: an image's own picture, the shell's icon, or the design's two-tone
    /// drawing of its kind with the extension on it.
    fn draw_file(&mut self, c: &mut Canvas<'_>, n: usize, tile: Rect) {
        let Some(it) = self.recent.get(n) else { return };
        let (path, kind) = (it.path.clone(), recent_kind(it));
        c.fill(tile, 9.0, Rgba::white(0.07));
        if kind == 2 {
            self.pictures.entry(path.clone()).or_insert_with(|| c.image(&path, tile.w, tile.h));
        }
        if let Some(Some(p)) = self.pictures.get(&path) {
            return c.picture_cover(p, tile, 9.0, 1.0);
        }
        if !self.fixed
            && let Some(img) = apps::image(&path)
        {
            let s = c.scale();
            let (iw, ih) = (img.w as f32 / s, img.h as f32 / s);
            if img.thumb {
                // a thumbnail fills the tile (`object-fit: cover`)
                let k = (tile.w / iw).max(tile.h / ih);
                let dst = Rect::new(tile.cx() - iw * k / 2.0, tile.cy() - ih * k / 2.0, iw * k, ih * k);
                c.clipped(tile, |c| c.hicon(img.icon, dst, 1.0));
            } else {
                c.hicon(img.icon, Rect::new(tile.cx() - 12.0, tile.cy() - 12.0, 24.0, 24.0), 1.0);
            }
            return;
        }
        let art = if self.fixed { crate::start_demo::file_art(&path) } else { None }.unwrap_or(match kind {
            3 => FileArt { kind, back: 0xd49a2a, front: 0xf6c453, tag: "" },
            2 => FileArt { kind, back: 0x2f5fc8, front: 0x9cc4ff, tag: "" },
            _ => FileArt { kind, back: 0x6f7486, front: 0xc9cdd8, tag: "" },
        });
        let (back, front) = match art.kind {
            3 => DIR_ART,
            2 => IMG_ART,
            _ => DOC_ART,
        };
        c.glyph(back, (tile.cx(), tile.cy()), 22.0, raw(art.back));
        c.glyph(front, (tile.cx(), tile.cy()), 22.0, raw(art.front));
        if !art.tag.is_empty() {
            let font = Font::new(6.5, 700);
            let w = (c.measure(art.tag, font) + 4.0).ceil();
            let r = Rect::new(tile.cx() - w / 2.0, tile.y + tile.h - 5.0 - 9.0, w, 9.0);
            c.fill(r, 2.0, raw(art.back));
            c.text(art.tag, r, font, Rgba::pure_white(1.0), Align::Center);
        }
    }

    /// "Recent": the four files opened last, in a row of cards.
    fn draw_shelf(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let head = self.shelf_head();
        c.text(t!("Недавние", "Recent", ja: "最近", pt: "Recentes", zh: "最近"), head, Font::new(13.0, 600), INK, Align::Start);
        if self.recent.is_empty() {
            let r = Rect::new(head.x, head.y + 34.0, head.w, 60.0);
            c.dashed_round(r, 14.0, 1.5, 3.0, 2.5, Rgba::white(0.18));
            let label = t!("Здесь появятся недавно открытые файлы", "Files you open will show up here", ja: "最近開いたファイルがここに表示されます", pt: "Os arquivos abertos recentemente aparecem aqui", zh: "最近打开的文件会显示在这里");
            let w = c.measure(label, Font::new(13.0, 400));
            c.icon(CLOCK, (r.cx() - w / 2.0 - 5.0 - 9.0 + 14.0, r.cy()), 18.0, 1.8, MUTED, 0.0);
            c.text(label, Rect::new(r.cx() - w / 2.0 + 14.0, r.y, w + 2.0, r.h), Font::new(13.0, 400), MUTED, Align::Start);
            return;
        }
        let label = t!("Показать все", "Show all", ja: "すべて表示", pt: "Mostrar tudo", zh: "显示全部");
        let font = Font::new(12.0, 400);
        self.show_w = (c.measure(label, font) + 10.0 + 4.0 + 12.0 + 6.0).ceil();
        let r = self.show_all_rect();
        let hot = f.hover(SHOW_ALL, 200, EASE);
        c.fill(r, 8.0, Rgba::white(0.1 * hot));
        c.text(label, Rect::new(r.x + 10.0, r.y, r.w, r.h), font, MUTED, Align::Start);
        c.icon(G_RIGHT, (r.x + r.w - 6.0 - 6.0, r.cy()), 12.0, 2.4, MUTED, 0.0);
        for n in 0..self.recent.len().min(4) {
            let r = self.shelf_card(n);
            let id = RECENT + n as i32;
            let hot = f.hover(id, 200, EASE);
            Self::card(c, r, 14.0, 0.62 + 0.16 * hot, 0.08);
            self.draw_file(c, n, Rect::new(r.x + 12.0, r.cy() - 18.0, 36.0, 36.0));
            let it = &self.recent[n];
            let tx = r.x + 12.0 + 36.0 + 12.0;
            let tw = r.x + r.w - 12.0 - tx;
            c.text_fit(&it.name, Rect::new(tx, r.cy() - 17.0, tw, 16.0), Font::new(13.0, 500), INK, Align::Start);
            c.text_fit(&it.when, Rect::new(tx, r.cy() + 1.0, tw, 15.0), Font::new(12.0, 400), DIM, Align::Start);
        }
    }

    /// "Show all": every recent file in a list, by day, with the kinds to keep to on the right of its head.
    fn draw_recent_view(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, accent: Rgba) {
        let label = t!("Недавние", "Recent", ja: "最近", pt: "Recentes", zh: "最近");
        self.back_w = (6.0 + 18.0 + 6.0 + c.measure(label, Font::new(15.0, 600)) + 12.0).ceil();
        let back = self.back_rect();
        c.fill(back, 10.0, Rgba::white(0.1 * f.hover(BACK, 200, EASE)));
        c.icon(G_LEFT, (back.x + 6.0 + 9.0, back.cy()), 18.0, 2.2, INK, 0.0);
        c.text(label, Rect::new(back.x + 30.0, back.y, back.w - 30.0, back.h), Font::new(15.0, 600), INK, Align::Start);
        let labels = [
            t!("Все", "All", ja: "すべて", pt: "Todos", zh: "全部"),
            t!("Папки", "Folders", ja: "フォルダー", pt: "Pastas", zh: "文件夹"),
            t!("Изображения", "Images", ja: "画像", pt: "Imagens", zh: "图片"),
            t!("Документы", "Documents", ja: "文書", pt: "Documentos", zh: "文档"),
        ];
        let font = Font::new(12.5, 500);
        let mut x = self.lay.cx + self.lay.wide() / 2.0;
        for k in (0..4).rev() {
            let count = self.recent.iter().filter(|r| FILTER_KIND[k] == 0 || recent_kind(r) == FILTER_KIND[k]).count().to_string();
            let (lw, nw) = (c.measure(labels[k], font), c.measure(&count, font.tabular()));
            let w = (12.0 + lw + 6.0 + nw + 12.0).ceil();
            x -= w;
            let r = Rect::new(x, back.y + 3.0, w, 30.0);
            self.filter_rects[k] = r;
            let on = self.recent_filter == k;
            let hot = f.hover(FILTER + k as i32, 200, EASE);
            if on {
                c.fill(r, 15.0, accent.accent_fill());
            } else {
                c.fill(r, 15.0, Rgba::white(0.08 + 0.06 * hot));
                c.ring(r, 15.0, 1.0, Rgba::white(0.07));
            }
            c.text(labels[k], Rect::new(r.x + 12.0, r.y, lw + 2.0, r.h), font, if on { ON_ACCENT } else { SOFT }, Align::Start);
            c.text(&count, Rect::new(r.x + 12.0 + lw + 6.0, r.y, nw + 2.0, r.h), font.tabular(), if on { ON_ACCENT.fade(0.7) } else { DIM }, Align::Start);
            x -= 4.0;
        }
        let list = self.list_rect();
        c.shadow(list, 20.0, 24.0, 60.0, Rgba::new(0.0, 0.0, 0.0, 0.35));
        Self::card(c, list, 20.0, 0.72, 0.09);
        let rows = self.recent_rows();
        if rows.is_empty() {
            c.icon(CLOCK, (list.cx(), list.cy() - 26.0), 26.0, 1.7, DIM, 0.0);
            c.text(t!("Здесь пока ничего нет", "Nothing here yet", ja: "ここにはまだ何もありません", pt: "Nada por aqui ainda", zh: "这里还没有内容"), Rect::new(list.x, list.cy() - 4.0, list.w, 18.0), Font::new(13.0, 500), SOFT, Align::Center);
            c.text(t!("Здесь появятся недавно открытые файлы", "Files you open will show up here", ja: "最近開いたファイルがここに表示されます", pt: "Os arquivos abertos recentemente aparecem aqui", zh: "最近打开的文件会显示在这里"), Rect::new(list.x, list.cy() + 18.0, list.w, 16.0), Font::new(12.0, 400), DIM, Align::Center);
        }
        for (i, r, cap) in rows {
            let day = self.recent[i].day;
            if let Some(y) = cap {
                let title = match day {
                    0 => t!("Сегодня", "Today", ja: "今日", pt: "Hoje", zh: "今天"),
                    1 => t!("Вчера", "Yesterday", ja: "昨日", pt: "Ontem", zh: "昨天"),
                    _ => t!("Ранее", "Earlier", ja: "以前", pt: "Anteriormente", zh: "更早"),
                };
                c.text(title, Rect::new(r.x + 12.0, y + 10.0, 300.0, 16.0), Font::new(12.0, 500), DIM, Align::Start);
            }
            let buttons = self.row_buttons(i, r);
            let on = f.hover == Some(R_OPEN + i as i32) || buttons.iter().any(|(id, _)| f.hover == Some(*id));
            let hot = f.tween(R_OPEN + i as i32, 1, f32::from(on), 150, EASE);
            c.fill(r, 12.0, Rgba::white(0.06 * hot));
            self.draw_file(c, i, Rect::new(r.x + 12.0, r.cy() - 18.0, 36.0, 36.0));
            let it = &self.recent[i];
            let tx = r.x + 12.0 + 36.0 + 12.0;
            let tw = r.x + r.w - 8.0 - buttons.len() as f32 * 34.0 - 12.0 - tx;
            c.text_fit(&it.name, Rect::new(tx, r.cy() - 17.0, tw, 16.0), Font::new(13.0, 500), INK, Align::Start);
            let parent = std::path::Path::new(&it.path).parent().map_or_else(String::new, |p| p.to_string_lossy().into_owned());
            c.text_fit(&parent, Rect::new(tx, r.cy() + 1.0, tw, 15.0), Font::new(12.0, 400), DIM, Align::Start);
            if hot > 0.5 {
                for (id, b) in buttons {
                    c.fill(b, 8.0, Rgba::white(0.1 * f.hover(id, 200, EASE)));
                    match id {
                        id if id >= R_TERM => c.icon(TERMINAL, (b.cx(), b.cy()), 15.0, 1.9, SOFT, 0.0),
                        id if id >= R_REMOVE => c.icon(CROSS, (b.cx(), b.cy()), 11.0, 2.6, SOFT, 0.0),
                        _ => c.icon(G_REVEAL, (b.cx(), b.cy()), 15.0, 1.9, SOFT, 0.0),
                    }
                }
            } else {
                let when = it.when.rsplit_once(", ").map_or(it.when.as_str(), |(_, time)| time);
                c.text_fit(when, Rect::new(r.x + r.w - 8.0 - 150.0, r.y, 150.0, r.h), Font::new(12.0, 400).tabular(), DIM, Align::End);
            }
        }
        let n = self.recent_indices().len();
        let max = self.recent_scroll_max();
        if max > 0 && n > 0 {
            let h = (list.h * (n - max) as f32 / n as f32).max(24.0);
            let y = list.y + 8.0 + (list.h - 16.0 - h) * self.recent_scroll as f32 / max as f32;
            c.fill(Rect::new(list.x + list.w - 6.0, y, 3.0, h), 1.5, Rgba::white(0.16));
        }
    }

    /// The tile of a search row, 32 px: an app's picture, a line glyph on the dark tile, a file's icon.
    fn draw_row_tile(&self, c: &mut Canvas<'_>, glyph: &find::Glyph, (cx, cy): (f32, f32)) {
        let dark = |c: &mut Canvas<'_>, d: &'static str| {
            let r = Rect::new(cx - 16.0, cy - 16.0, 32.0, 32.0);
            c.gradient_angle(r, 9.0, 160.0, &[(0.0, raw(0x3d404b)), (1.0, raw(0x17181d))]);
            c.inset_edge(r, 9.0, 1.0, Rgba::pure_white(0.25));
            c.icon(d, (cx, cy), 17.0, 1.9, Rgba::pure_white(1.0), 0.0);
        };
        match glyph {
            find::Glyph::Path(d) => dark(c, d),
            find::Glyph::App(path) => {
                let app = App { name: String::new(), path: path.clone() };
                let art = if self.fixed {
                    self.art(&app)
                } else {
                    // a row is one of a few: its picture is looked up now, not left to the icon thread
                    match apps::glyph(path) {
                        Some(d) => Art::Tile(d, apps::glyph_tint(d).0, apps::glyph_tint(d).1),
                        None => Some(apps::icon(path)).filter(|ic| !ic.is_invalid()).map_or(Art::Wait, Art::Icon),
                    }
                };
                match art {
                    Art::Tile(..) => Self::draw_art(c, art, (cx, cy), 32.0),
                    Art::Icon(_) => Self::draw_art(c, art, (cx, cy), 34.0),
                    Art::Wait => dark(c, G_GRID),
                }
            }
            find::Glyph::Shell(path) => match (!self.fixed).then(|| apps::image(path)).flatten() {
                Some(img) => c.hicon(img.icon, Rect::new(cx - 15.0, cy - 15.0, 30.0, 30.0), 1.0),
                None => {
                    let dir = path.rsplit(['\\', '/']).next().is_some_and(|n| !n.contains('.'));
                    let (art, tones) = if dir { (DIR_ART, (0xd49a2a, 0xf6c453)) } else { (DOC_ART, (0x6f7486, 0xc9cdd8)) };
                    c.glyph(art.0, (cx, cy), 26.0, raw(tones.0));
                    c.glyph(art.1, (cx, cy), 26.0, raw(tones.1));
                }
            },
        }
    }

    /// A row's name with the part that matches what was typed in the strong ink (`.hl`).
    fn draw_match(&self, c: &mut Canvas<'_>, name: &str, r: Rect) {
        let (soft, strong) = (Font::new(13.0, 500), Font::new(13.0, 600));
        let q = self.query.trim().to_lowercase();
        let low = name.to_lowercase();
        // the place of the match in the name itself: only where lower case did not move the bytes
        let at = low.find(&q).filter(|&i| low.len() == name.len() && name.is_char_boundary(i) && name.is_char_boundary(i + q.len()));
        let Some(i) = at.filter(|_| !q.is_empty()) else { return c.text_fit(name, r, soft, SOFT, Align::Start) };
        let (pre, mid, post) = (&name[..i], &name[i..i + q.len()], &name[i + q.len()..]);
        let (pw, mw, qw) = (c.measure(pre, soft), c.measure(mid, strong), c.measure(post, soft));
        if pw + mw + qw > r.w {
            return c.text_fit(name, r, soft, SOFT, Align::Start);
        }
        c.text(pre, Rect::new(r.x, r.y, pw + 2.0, r.h), soft, SOFT, Align::Start);
        c.text(mid, Rect::new(r.x + pw, r.y, mw + 2.0, r.h), strong, INK, Align::Start);
        c.text(post, Rect::new(r.x + pw + mw, r.y, qw + 2.0, r.h), soft, SOFT, Align::Start);
    }

    /// What the query found, in a card under the field; the last row runs what was typed.
    fn draw_results(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, accent: Rgba) {
        let Some(last) = self.rows.last().copied() else { return };
        let field = self.lay.field();
        let b = Rect::new(field.x, field.y + field.h + 8.0, field.w, last.y + last.h + 8.0 - (field.y + field.h + 8.0));
        c.shadow(b, 20.0, 24.0, 60.0, Rgba::new(0.0, 0.0, 0.0, 0.45));
        Self::card(c, b, 20.0, 0.8, 0.1);
        for (y, title) in &self.captions {
            c.text(title, Rect::new(b.x + 8.0 + 12.0, y + 8.0, 300.0, 15.0), Font::new(12.0, 500), DIM, Align::Start);
        }
        let run = t!("Запустить", "Run", ja: "実行", pt: "Executar", zh: "运行");
        for (i, &r) in self.rows.iter().enumerate() {
            let sel = f.tween(RESULT + i as i32, 1, f32::from(i == self.sel), 120, EASE);
            c.fill(r, 12.0, accent.alpha(0.18 * sel));
            let (cx, cy) = (r.x + 12.0 + 16.0, r.cy());
            let tx = r.x + 12.0 + 32.0 + 12.0;
            let tw = r.x + r.w - 12.0 - 110.0 - tx;
            let action = match self.row(i) {
                Some(row) => {
                    self.draw_row_tile(c, &row.glyph, (cx, cy));
                    self.draw_match(c, &row.name, Rect::new(tx, r.cy() - 17.0, tw, 16.0));
                    c.text_fit(&row.sub, Rect::new(tx, r.cy() + 1.0, tw, 15.0), Font::new(12.0, 400), DIM, Align::Start);
                    row.action
                }
                None => {
                    self.draw_row_tile(c, &find::Glyph::Path(TERMINAL), (cx, cy));
                    let name = tf!("Запустить «{}»", "Run “{}”", ja: "「{}」を実行", pt: "Executar “{}”", zh: "运行“{}”", self.query.trim());
                    c.text_fit(&name, Rect::new(tx, r.cy() - 17.0, tw, 16.0), Font::new(13.0, 500), SOFT, Align::Start);
                    c.text(t!("Команда", "Command", ja: "コマンド", pt: "Comando", zh: "命令"), Rect::new(tx, r.cy() + 1.0, tw, 15.0), Font::new(12.0, 400), DIM, Align::Start);
                    run
                }
            };
            if sel > 0.5 {
                // what Enter does with the row, and the key
                let kw = (c.measure("Enter", Font::new(11.0, 500)) + 12.0).ceil();
                let x = r.x + r.w - 12.0 - kw;
                Self::kbd(c, x, r.cy(), "Enter");
                c.text(action, Rect::new(x - 6.0 - 90.0, r.y, 90.0, r.h), Font::new(12.0, 400), MUTED, Align::End);
            }
        }
    }

    /// The foot: the account, what the keys do, the settings and the power button.
    fn draw_foot(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, accent: Rgba) {
        let foot = self.lay.foot();
        let cy = foot.cy();
        let (name, sub) = (&self.user.0, &self.user.1);
        let (nf, sf) = (Font::new(13.0, 500), Font::new(12.0, 400));
        let tw = c.measure(name, nf).max(c.measure(sub, sf)).ceil().min(220.0);
        self.user_w = 8.0 + 32.0 + 10.0 + tw + 12.0;
        let [user, settings, power] = self.foot_rects();
        c.fill(user, 12.0, Rgba::white(0.1 * f.hover(USER, 200, EASE)));
        let (bx, by) = (user.x + 8.0 + 16.0, cy);
        let face = Rect::new(bx - 16.0, by - 16.0, 32.0, 32.0);
        let picture = if self.fixed { HICON::default() } else { apps::avatar() };
        if picture.is_invalid() {
            // the initial on a solid accent fill (`aF`, `onA`)
            c.circle(bx, by, 16.0, accent.accent_fill());
            let initial: String = name.chars().next().into_iter().flat_map(char::to_uppercase).collect();
            c.text(&initial, face, Font::new(13.0, 600), ON_ACCENT, Align::Center);
        } else {
            c.hicon(picture, face, 1.0);
            c.ring(face, 16.0, 1.0, accent.alpha(0.4));
        }
        let tx = user.x + 8.0 + 32.0 + 10.0;
        c.text_fit(name, Rect::new(tx, cy - 16.0, tw + 2.0, 16.0), nf, INK, Align::Start);
        // the foot's own line (a file was pinned) takes the second line for a moment
        match (!self.fixed).then(apps::current_note).flatten() {
            Some(note) => c.text_fit(&note, Rect::new(tx, cy + 1.0, 300.0, 15.0), sf, accent.accent_text(), Align::Start),
            None => c.text_fit(sub, Rect::new(tx, cy + 1.0, tw + 2.0, 15.0), sf, MUTED, Align::Start),
        }

        for (id, r, glyph) in [(SETTINGS, settings, icons::GEAR), (POWER, power, icons::POWER)] {
            c.fill(r, 12.0, Rgba::white(0.1 * f.hover(id, 200, EASE)));
            c.icon(glyph, (r.cx(), r.cy()), 18.0, 1.8, SOFT, 0.0);
        }

        // the keys, in the middle: only where the foot is wide enough for them
        let esc = if self.folder.is_some() {
            t!("закрыть папку", "close folder", ja: "フォルダーを閉じる", pt: "fechar pasta", zh: "关闭文件夹")
        } else if self.recent_view || (self.picking.is_some() && self.query.is_empty()) {
            t!("назад", "back", ja: "戻る", pt: "voltar", zh: "返回")
        } else if !self.query.is_empty() {
            t!("очистить", "clear", ja: "クリア", pt: "limpar", zh: "清除")
        } else {
            t!("закрыть", "close", ja: "閉じる", pt: "fechar", zh: "关闭")
        };
        let hints: [(&[&str], &str); 4] = [
            (&["\u{2191}\u{2193}\u{2190}\u{2192}"], t!("выбор", "move", ja: "移動", pt: "mover", zh: "移动")),
            (&["Enter"], t!("открыть", "open", ja: "開く", pt: "abrir", zh: "打开")),
            (&["Ctrl", "1\u{2013}9"], t!("рабочие столы", "desktops", ja: "デスクトップ", pt: "áreas de trabalho", zh: "桌面")),
            (&["Esc"], esc),
        ];
        let (kf, hf) = (Font::new(11.0, 500), Font::new(12.0, 400));
        let shown: Vec<&(&[&str], &str)> = hints.iter().enumerate().filter(|(i, _)| *i != 2 || (self.lay.desks && self.desks.len() > 1)).map(|(_, h)| h).collect();
        let width = |c: &mut Canvas<'_>, h: &(&[&str], &str)| h.0.iter().map(|k| (c.measure(k, kf) + 12.0).ceil()).sum::<f32>() + (h.0.len() as f32 - 1.0) * 3.0 + 6.0 + c.measure(h.1, hf);
        let total: f32 = shown.iter().map(|h| width(c, h)).sum::<f32>() + (shown.len() as f32 - 1.0) * 16.0;
        if total > settings.x - (user.x + user.w) - 32.0 {
            return;
        }
        let mut x = (foot.cx() - total / 2.0).max(user.x + user.w + 16.0).round();
        for h in shown {
            for (n, key) in h.0.iter().enumerate() {
                x += Self::kbd(c, x, cy, key) + if n + 1 < h.0.len() { 3.0 } else { 6.0 };
            }
            let w = c.measure(h.1, hf);
            c.text(h.1, Rect::new(x, cy - 9.0, w + 2.0, 18.0), hf, MUTED, Align::Start);
            x += w + 16.0;
        }
    }

    /// The open folder: the launcher dims behind it and its apps stand in a box that grew out of its tile.
    fn draw_folder(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, accent: Rgba) {
        let open = f.tween(K_FOLDER, 0, f32::from(self.folder.is_some()), if self.folder.is_some() { 320 } else { 180 }, SNAP);
        if open <= 0.005 {
            self.folder_was = self.folder;
            return;
        }
        let Some(slot) = self.folder.or(self.folder_was) else { return };
        let Some((b, cols, origin)) = self.folder_box(slot) else { return };
        let Some((_, name, apps)) = self.folder_cell(slot).map(|(i, n, a)| (i, n.to_string(), a.to_vec())) else { return };
        let a = self.lay.area;
        c.fill(a, 0.0, Rgba::css(5, 7, 12, 0.42 * open));
        c.faded(open, |c| {
            c.transformed(origin.0, origin.1, 0.16 + 0.84 * open, 0.0, 0.0, |c| {
                c.shadow(b, 28.0, 40.0, 100.0, Rgba::new(0.0, 0.0, 0.0, 0.6));
                c.ring(b.inset(-1.0), 29.0, 1.0, Rgba::new(0.0, 0.0, 0.0, 0.5));
                c.fill(b, 28.0, Rgba::css(16, 17, 24, 0.84));
                c.ring(b, 28.0, 1.0, Rgba::white(0.1));
                c.inset_edge(b, 28.0, 1.0, Rgba::white(0.08));
                let font = Font::new(17.0, 600);
                let title = Rect::new(b.x + 24.0, b.y + 14.0, b.w - 48.0, 44.0);
                if let Edit::Folder { name } = &self.edit {
                    let w = (c.measure(name, font).max(70.0) + 32.0).min(title.w - 40.0);
                    Self::draw_input(c, f, Rect::new(title.cx() - w / 2.0, title.cy() - 18.0, w, 36.0), (10.0, font, true), (name, self.all, ""), accent);
                } else {
                    let w = (c.measure(&name, font) + 24.0).min(title.w - 40.0);
                    let r = Rect::new(title.cx() - w / 2.0, title.cy() - 18.0, w, 36.0);
                    c.fill(r, 10.0, Rgba::white(0.08 * f.hover(F_TITLE, 200, EASE)));
                    c.text_fit(&name, r, font, INK, Align::Center);
                }
                let x = Rect::new(b.x + b.w - 16.0 - 30.0, b.y + 14.0 + 7.0, 30.0, 30.0);
                let hot = f.hover(F_CLOSE, 180, EASE);
                c.circle(x.cx(), x.cy(), 15.0, Rgba::white(0.07 + 0.09 * hot));
                c.icon(CROSS, (x.cx(), x.cy()), 12.0, 2.4, MUTED.mix(INK, hot), 90.0 * hot);
                for (k, app) in apps.iter().enumerate() {
                    let r = Self::kid_rect(b, cols, k);
                    let id = KID + k as i32;
                    let hot = f.hover(id, 300, SPRING);
                    let by_keys = self.keys.get() && f.hover == Some(id);
                    if by_keys {
                        c.fill(r, 18.0, Rgba::white(0.09));
                        c.ring(r, 18.0, 1.5, accent.alpha(0.55));
                    }
                    let (cx, cy) = (r.cx(), r.y + 9.0 + 36.0);
                    c.transformed(cx, cy, 1.0 + 0.06 * hot, 0.0, -3.0 * hot, |c| Self::draw_art(c, self.art(app), (cx, cy), TILE));
                    c.text_fit(&app.name, Rect::new(r.x + 4.0, r.y + 87.0, r.w - 8.0, 16.0), Font::new(12.5, 500), INK, Align::Center);
                }
            });
        });
    }

    /// The launcher's own menu (`.cm`): 236 wide, rows of 36 with an icon, captions and rules between the groups.
    fn draw_menu(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, accent: Rgba) {
        let open = f.tween(K_MENU, 0, f32::from(self.menu.is_some()), 140, SNAP);
        let Some(m) = &self.menu else { return };
        let b = self.menu_rect(m);
        let rows = self.menu_rows();
        c.faded(open, |c| {
            c.transformed(b.x, b.y, 0.95 + 0.05 * open, 0.0, 0.0, |c| {
                c.shadow(b, 14.0, 20.0, 50.0, Rgba::new(0.0, 0.0, 0.0, 0.5));
                c.ring(b.inset(-1.0), 15.0, 1.0, Rgba::new(0.0, 0.0, 0.0, 0.5));
                c.fill(b, 14.0, Rgba::css(16, 17, 24, 0.92));
                c.ring(b, 14.0, 1.0, Rgba::white(0.1));
                for (i, r) in rows {
                    match &m.rows[i] {
                        MenuRow::Rule => c.fill(Rect::new(r.x + 2.0, r.y + 5.0, r.w - 4.0, 1.0), 0.0, Rgba::white(0.08)),
                        MenuRow::Head(text) => c.text_fit(text, Rect::new(r.x + 10.0, r.y + 7.0, r.w - 20.0, 16.0), Font::new(12.0, 500), DIM, Align::Start),
                        MenuRow::Item { icon, label, danger, on, .. } => {
                            let hot = f.hover(MENU + i as i32, 120, EASE);
                            c.fill(r, 9.0, if *danger { Rgba::new(229.0 / 255.0, 72.0 / 255.0, 77.0 / 255.0, 0.14 * hot) } else { Rgba::white(0.09 * hot) });
                            c.icon(icon, (r.x + 10.0 + 8.0, r.cy()), 16.0, 1.9, if *danger { DANGER } else { MUTED }, 0.0);
                            let tw = r.w - 36.0 - 10.0 - if *on { 22.0 } else { 0.0 };
                            c.text_fit(label, Rect::new(r.x + 36.0, r.y, tw, r.h), Font::new(13.0, 400), if *danger { DANGER } else { INK }, Align::Start);
                            if *on {
                                c.icon(CHECK, (r.x + r.w - 10.0 - 7.5, r.cy()), 15.0, 2.6, accent.accent_text(), 0.0);
                            }
                        }
                    }
                }
            });
        });
    }

    /// The line at the foot of the launcher that says what just happened, with Undo for a deleted tab.
    fn draw_toast(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, accent: Rgba) {
        self.undo_rect = None;
        let Some(toast) = &mut self.toast else { return };
        let t0 = toast.t0.unwrap_or(f.now); // stamped by `draw`
        let life = if toast.undo.is_some() { 4200.0 } else { 2200.0 };
        let t = if toast.still { 300.0 } else { f.now.saturating_sub(t0) as f32 };
        if t >= life {
            self.toast = None;
            return;
        }
        if !toast.still {
            self.busy_until = self.busy_until.max(t0 + life as u64 + 20);
        }
        // `t2`/`t4`: it rises 10 px in, stands, and sinks 6 px out at the end
        let (rise, fall) = (SNAP.ease((t / 260.0).min(1.0)), ((t - (life - 330.0)) / 330.0).clamp(0.0, 1.0));
        let (font, undo) = (Font::new(13.0, 500), t!("Отменить", "Undo", ja: "元に戻す", pt: "Desfazer", zh: "撤销"));
        let tw = c.measure(&toast.text, font).min(self.lay.wide() - 140.0);
        let uw = if toast.undo.is_some() { (c.measure(undo, Font::new(13.0, 600)) + 24.0).ceil() } else { 0.0 };
        let w = 16.0 + 16.0 + 10.0 + tw + 10.0 + if uw > 0.0 { uw - 4.0 } else { 0.0 } + 6.0;
        let a = self.lay.area;
        let b = Rect::new((self.lay.cx - w / 2.0).round(), a.y + a.h - 20.0 - 40.0, w, 40.0);
        let u = (uw > 0.0).then(|| Rect::new(b.x + b.w - 6.0 - uw, b.y + 5.0, uw, 30.0));
        self.undo_rect = u.filter(|_| fall <= 0.0);
        let text = toast.text.clone();
        c.faded(rise * (1.0 - fall), |c| {
            c.transformed(b.cx(), b.cy(), 1.0, 0.0, 10.0 * (1.0 - rise) + 6.0 * fall, |c| {
                c.shadow(b, 20.0, 16.0, 40.0, Rgba::new(0.0, 0.0, 0.0, 0.5));
                c.ring(b.inset(-1.0), 21.0, 1.0, Rgba::new(0.0, 0.0, 0.0, 0.5));
                c.fill(b, 20.0, Rgba::css(16, 17, 24, 0.92));
                c.ring(b, 20.0, 1.0, Rgba::white(0.1));
                c.icon(CHECK, (b.x + 16.0 + 8.0, b.cy()), 16.0, 2.4, accent.accent_text(), 0.0);
                c.text_fit(&text, Rect::new(b.x + 42.0, b.y, tw + 2.0, b.h), font, INK, Align::Start);
                if let Some(u) = u {
                    c.fill(u, 15.0, Rgba::white(0.08 + 0.06 * f.hover(UNDO, 200, EASE)));
                    c.text(undo, u, Font::new(13.0, 600), accent.accent_text(), Align::Center);
                }
            });
        });
    }

    /// The app being dragged, under the pointer.
    fn draw_ghost(&self, c: &mut Canvas<'_>) {
        let Some(d) = self.drag.as_ref().filter(|d| d.live) else { return };
        let (x, y) = d.at;
        c.faded(0.92, |c| c.transformed(x, y, 1.08, 0.0, 0.0, |c| Self::draw_art(c, self.art(&d.app), (x, y), TILE)));
    }

    fn draw_body(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, accent: Rgba) {
        if self.lay.desks {
            // a row wider than the screen is cut at the row's ends (and scrolls with the wheel)
            let row = self.desk_row();
            c.clipped(Rect::new(row.x, row.y - 30.0, row.w, row.h + 40.0), |c| self.draw_desks(c, f, accent));
        }
        self.draw_field(c, f, accent);
        if self.searching() {
            self.draw_results(c, f, accent);
        } else {
            // the list of all recent files slides in over the tabs and the grid, which slide away
            let view = f.tween(K_VIEW, 0, f32::from(self.recent_view), 300, SNAP);
            if view > 0.0 {
                c.faded(view, |c| c.transformed(0.0, 0.0, 1.0, 0.0, 8.0 * (1.0 - view), |c| self.draw_recent_view(c, f, accent)));
            }
            if view < 1.0 {
                c.faded(1.0 - view, |c| {
                    match self.picking {
                        Some(t) => self.draw_pick_head(c, f, accent, t),
                        None => self.draw_tabs(c, f, accent),
                    }
                    self.draw_grid(c, f, accent);
                    if self.empty_tab() {
                        self.draw_empty(c, f, accent);
                    }
                    if self.picking.is_some() && self.cells.is_empty() {
                        self.draw_no_match(c);
                    }
                    self.draw_dots(c, f, accent);
                    if self.lay.shelf && self.welcome() {
                        self.draw_welcome(c, f, accent);
                    } else if self.shelf_shown() {
                        self.draw_shelf(c, f);
                    }
                });
            }
        }
        self.draw_foot(c, f, accent);
        self.draw_folder(c, f, accent);
        self.draw_ghost(c);
        self.draw_menu(c, f, accent);
        self.draw_toast(c, f, accent);
    }

    // ---- the states of the previews ----

    /// Puts the launcher in one of the design's states by name, for `--render-panel start state=<name>` (the data is the
    /// renderer's: this only moves the view). An unknown name leaves it as it opened.
    #[must_use]
    pub fn in_state(mut self, state: &str) -> Self {
        let app = |p: &Self, name: &str| p.base.iter().find(|a| a.name == name).cloned();
        let tab = |p: &Self, name: &str| p.tabs.tabs.iter().position(|t| t.name == name);
        let cell = |p: &Self, name: &str| {
            p.cells.iter().position(|c| match c {
                Cell::App(a) => a.name == name,
                Cell::Folder { name: n, .. } => n == name,
            })
        };
        let middle = |p: &Self, i: usize| {
            let r = p.lay.cell(i, p.page as f32);
            (r.cx(), r.y + 45.0)
        };
        match state {
            "tab" => self.show_tab(tab(&self, "Work")),
            "picker" => {
                self.picking = tab(&self, "Craft");
                let t = self.picking;
                self.show_tab(t);
            }
            "empty" => self.show_tab(tab(&self, "Games")),
            "newtab" => {
                self.start_tab(None);
                self.edit = Edit::NewTab { name: "Games".into(), with: None };
                self.lay_chips();
            }
            "rename" => {
                if let Some(t) = tab(&self, "Craft") {
                    self.rename_tab(t);
                    (self.edit, self.all) = (Edit::Rename { tab: t, name: "Design".into() }, false);
                    self.lay_chips();
                }
            }
            "drag-tab" | "drag-app" => {
                if let (Some(i), Some(app)) = (cell(&self, "Paint"), app(&self, "Paint")) {
                    let (over, at) = if state == "drag-tab" {
                        let t = tab(&self, "Work").unwrap_or(0);
                        (Drop::Tab(t), self.chip(t + 1).map_or((0.0, 0.0), |r| (r.cx() + 14.0, r.cy() + 26.0)))
                    } else {
                        let to = cell(&self, "Photos").unwrap_or(0);
                        let m = middle(&self, to);
                        (Drop::Cell(to), (m.0 + 22.0, m.1 + 16.0))
                    };
                    self.drag = Some(Drag { cell: i, app, from: Some(middle(&self, i)), at, live: true, over: Some(over) });
                }
            }
            "folder" => {
                if let Some(Cell::Folder { slot, .. }) = cell(&self, "Craft").map(|i| self.cells[i].clone()) {
                    self.open_folder(slot, false);
                }
            }
            "folder-new" => {
                if let (Some(to), Some(app)) = (cell(&self, "Photos"), app(&self, "Paint")) {
                    self.merge_into(to, app);
                }
            }
            "menu-app" => {
                if let (Some(i), Some(app)) = (cell(&self, "Paint"), app(&self, "Paint")) {
                    let m = middle(&self, i);
                    self.open_menu(MenuOf::App(app, None), (m.0 + 16.0, m.1 + 12.0));
                }
            }
            "menu-folder" => {
                if let Some((i, Cell::Folder { slot, .. })) = cell(&self, "Craft").map(|i| (i, self.cells[i].clone())) {
                    let m = middle(&self, i);
                    self.open_menu(MenuOf::Folder(slot), (m.0 + 16.0, m.1 + 12.0));
                }
            }
            "menu-tab" => {
                if let Some(t) = tab(&self, "Developer") {
                    let at = self.chip(t + 1).map_or((0.0, 0.0), |r| (r.cx(), r.cy() + 8.0));
                    self.open_menu(MenuOf::Tab(t), at);
                }
            }
            "recent" | "recent-img" => {
                self.recent_view = true;
                self.recent_filter = if state == "recent" { 0 } else { 2 };
            }
            "kb" => {
                self.keys.set(true);
            }
            "toast" => {
                if let Some(t) = tab(&self, "Games").or(Some(0)).filter(|&t| t < self.tabs.tabs.len()) {
                    self.delete_tab(t);
                }
                if let Some(t) = &mut self.toast {
                    t.still = true;
                }
            }
            _ => {}
        }
        self
    }

    /// The launcher with `q` typed into its field (the previews).
    #[must_use]
    pub fn typed(mut self, q: &str) -> Self {
        if !q.is_empty() {
            self.focus = true;
            self.set_query(q.to_string());
        }
        self
    }
}

impl Content for StartPanel {
    fn id(&self) -> Id {
        Id::Start
    }

    /// The veil: `rgba(5,7,12,.56)` over the screen blurred 32 and saturated 1.25 (denser on the light style: `--veilA`). The
    /// cards on it have no glass of their own: what is under them is blurred already.
    fn look(&self) -> Look {
        Look {
            radius: 0.0,
            tint: Rgba::css(5, 7, 12, if style::light() { 0.84 } else { 0.56 }),
            blur: 32.0,
            saturate: 1.25,
            ring_out: Rgba::TRANSPARENT,
            ring_in: Rgba::TRANSPARENT,
            top_light: Rgba::TRANSPARENT,
            shadow: Shadow { dy: 0.0, blur: 0.0, color: Rgba::TRANSPARENT },
            scrim: None,
        }
    }

    /// The whole screen: the bar stays above it (and takes its own clicks), the launcher keeps to the rest.
    fn place(&self) -> Place {
        Place { along: Along::Fill, gap: 0.0 }
    }

    fn fit(&mut self, screen: (f32, f32)) {
        self.screen = screen;
        self.relay();
        self.fill();
    }

    /// `veilIn`: the veil fades in over .2 s; what stands on it zooms in by itself (see `draw`).
    fn entry(&self) -> Entry {
        Entry { from: Pose { opacity: 0.0, dx: 0.0, dy: 0.0, k: 1.0, clip: None }, dur: 200, ease: EASE, origin: Origin::Frac(0.5, 0.5) }
    }

    /// `zoomOut`: gone in .16 s.
    fn exit(&self) -> Exit {
        Exit { to: Pose { opacity: 0.0, dx: 0.0, dy: 0.0, k: 1.0, clip: None }, dur: 160, ease: EXIT, origin: Origin::Frac(0.5, 0.5) }
    }

    fn size(&mut self, _g: &mut Gfx) -> (f32, f32) {
        self.screen
    }

    fn settle(&self) -> u32 {
        700 // the last app of a page rises in at 30 + 60 + 56 ms and takes 300
    }

    /// A caret blinks in the field that has the keys: a frame every 106 ms (a fifth of the blink) shows it; a frame on every
    /// tick of the screen would repaint the launcher 360 times a second for it.
    fn pulse(&self) -> u32 {
        if self.focus || !matches!(self.edit, Edit::None) { 106 } else { 0 }
    }

    fn animating(&self, now: u64) -> bool {
        let live = !self.fixed && (apps::just_pinned().is_some() || apps::current_note().is_some() || apps::GEN.load(std::sync::atomic::Ordering::Relaxed) != self.gen_seen);
        live || now < self.busy_until || self.reread_at != 0 || self.toast.as_ref().is_some_and(|t| t.t0.is_none()) || self.grid_t0.is_none() || self.pulse.is_some()
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        if !self.fixed && apps::GEN.load(std::sync::atomic::Ordering::Relaxed) != self.gen_seen {
            self.update();
        }
        // the files the service found since the last frame, a switch that settled
        let settled = self.reread_at != 0 && f.now >= self.reread_at;
        if settled {
            self.reread_at = 0;
        }
        if self.searching() && (settled || (!self.fixed && find::files_changed(&self.files_seen))) {
            self.found();
        }
        // the keys moved the hover to an app on another page, or to another row of what was found: the pages follow, and
        // what Enter opens follows the pointer or the keys when they move, not while they rest
        if f.hover != self.last_hover {
            self.last_hover = f.hover;
            match f.hover {
                Some(h) if self.searching() && (RESULT..RESULT + self.rows.len() as i32).contains(&h) => self.sel = (h - RESULT) as usize,
                Some(h) if (0..self.cells.len() as i32).contains(&h) && self.folder.is_none() => self.page = h as usize / self.lay.per_page(),
                Some(h) if (R_OPEN..R_FOLDER).contains(&h) && self.recent_view => {
                    // a row the keys reached beyond the list's foot: the list scrolls until it is in view
                    let (i, order) = ((h - R_OPEN) as usize, self.recent_indices());
                    if let Some(pos) = order.iter().position(|&x| x == i) {
                        self.recent_scroll = self.recent_scroll.min(pos);
                        while self.recent_scroll < pos && !self.recent_rows().iter().any(|r| r.0 == i) {
                            self.recent_scroll += 1;
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some((_, t0)) = &mut self.pulse {
            let since = *t0.get_or_insert(f.now);
            if f.now >= since + 600 {
                self.pulse = None;
            } else {
                self.busy_until = self.busy_until.max(since + 620);
            }
        }
        // What has just changed is stamped here, not where it is drawn: the first frame of the opening draws nothing yet (the veil
        // is still clear), and what the launcher opens with was there from the opening, however late its first frame comes.
        let since = f.now.saturating_sub(if self.fresh { f.age } else { 0 });
        self.grid_t0.get_or_insert(since);
        if let Some(t) = &mut self.toast {
            t.t0.get_or_insert(f.now);
        }
        self.fresh = false;
        let accent = Rgba::colorref(pal().accent);
        // `zoomIn`: what stands on the veil comes from 1.045 to its size in .28 s; `zoomOut`: it goes to 1.035 in .16 s
        let (dur, _) = anim::timing(style::anim(), 280, 0);
        let e = if dur == 0 { 1.0 } else { SNAP.ease((f.age as f32 / dur as f32).min(1.0)) };
        let out = if f.leaving > 0 { EXIT.ease((f.leaving as f32 / 160.0).min(1.0)) } else { 0.0 };
        let a = self.lay.area;
        c.faded(e * (1.0 - out), |c| c.transformed(a.cx(), a.cy(), 1.045 - 0.045 * e + 0.035 * out, 0.0, 0.0, |c| self.draw_body(c, f, accent)));
    }

    fn hit(&self, x: f32, y: f32) -> Option<i32> {
        self.keys.set(false); // the pointer has the hover again
        let a = self.lay.area;
        if !a.contains(x, y) {
            return None; // the bar's own strip of the screen
        }
        if self.undo_rect.is_some_and(|r| r.contains(x, y)) {
            return Some(UNDO);
        }
        if self.menu.is_some() {
            let row = self.menu_rows().into_iter().find(|(i, r)| r.contains(x, y) && matches!(self.menu.as_ref().map(|m| &m.rows[*i]), Some(MenuRow::Item { .. })));
            return Some(row.map_or(MENU_DIM, |(i, _)| MENU + i as i32));
        }
        if let Some((b, cols, _)) = self.folder.and_then(|s| self.folder_box(s)) {
            let n = self.folder.and_then(|s| self.folder_cell(s)).map_or(0, |f| f.2.len());
            if !b.contains(x, y) {
                return Some(F_DIM);
            }
            if Rect::new(b.x + b.w - 16.0 - 30.0, b.y + 21.0, 30.0, 30.0).contains(x, y) {
                return Some(F_CLOSE);
            }
            if Rect::new(b.x + 64.0, b.y + 18.0, b.w - 128.0, 36.0).contains(x, y) {
                return Some(F_TITLE);
            }
            return Some((0..n).find(|&k| Self::kid_rect(b, cols, k).contains(x, y)).map_or(F_BOX, |k| KID + k as i32));
        }
        let (tiles, add) = self.desk_rects();
        let in_row = self.desk_row().contains(x, y);
        if let Some(i) = tiles.iter().position(|r| r.contains(x, y)).filter(|_| in_row) {
            return Some(DESK_ID + i as i32);
        }
        if add.is_some_and(|r| r.contains(x, y)) && in_row {
            return Some(NEW_DESK);
        }
        if !self.query.is_empty() && self.clear_rect().contains(x, y) {
            return Some(CLEAR);
        }
        if self.lay.field().contains(x, y) {
            return Some(FIELD);
        }
        let foot = [USER, SETTINGS, POWER].into_iter().zip(self.foot_rects()).find(|(_, r)| r.contains(x, y)).map(|(id, _)| id);
        if foot.is_some() {
            return foot;
        }
        if self.searching() {
            return Some(self.rows.iter().position(|r| r.contains(x, y)).map_or(VEIL, |i| RESULT + i as i32));
        }
        if self.recent_view {
            if self.back_rect().contains(x, y) {
                return Some(BACK);
            }
            if let Some(k) = self.filter_rects.iter().position(|r| r.contains(x, y)) {
                return Some(FILTER + k as i32);
            }
            for (i, r, _) in self.recent_rows() {
                if r.contains(x, y) {
                    return Some(self.row_buttons(i, r).into_iter().find(|(_, b)| b.contains(x, y)).map_or(R_OPEN + i as i32, |(id, _)| id));
                }
            }
            // the list's own card is not the veil: a click between its rows does not close the launcher
            return Some(if self.list_rect().contains(x, y) { F_BOX } else { VEIL });
        }
        match (self.picking, self.chip_at(x, y)) {
            (Some(_), _) if self.pick_done_rect().contains(x, y) => return Some(PICK_DONE),
            (None, Some(None)) => return Some(if matches!(self.edit, Edit::NewTab { .. }) { EDIT } else { TAB_ADD }),
            (None, Some(Some(i))) => return Some(if matches!(self.edit, Edit::Rename { tab, .. } if tab + 1 == i) { EDIT } else { TAB + i as i32 }),
            _ => {}
        }
        if self.empty_tab() && self.choose_rect().contains(x, y) {
            return Some(CHOOSE);
        }
        if self.lay.grid().contains(x, y) {
            let per = self.lay.per_page();
            let i = (self.page * per..self.cells.len().min((self.page + 1) * per)).find(|&i| self.lay.cell(i, self.page as f32).contains(x, y));
            return Some(i.map_or(VEIL, |i| i as i32));
        }
        if let Some(&(p, _)) = self.dots().iter().find(|(_, r)| r.contains(x, y)) {
            return Some(DOT + p as i32);
        }
        if self.lay.shelf && self.welcome() {
            if self.got_it_rect().contains(x, y) {
                return Some(GOT_IT);
            }
        } else if self.shelf_shown() && !self.recent.is_empty() {
            if self.show_all_rect().contains(x, y) {
                return Some(SHOW_ALL);
            }
            if let Some(n) = (0..self.recent.len().min(4)).find(|&n| self.shelf_card(n).contains(x, y)) {
                return Some(RECENT + n as i32);
            }
        }
        Some(VEIL)
    }

    fn click(&mut self, id: i32, b: Button, cx: &mut Cx) {
        let at = cx.pointer.unwrap_or_else(|| {
            // a click the keys or the renderer played has no pointer: the menu opens at the item
            let r = if (0..self.cells.len() as i32).contains(&id) { self.lay.cell(id as usize, self.page as f32) } else { self.chip((id - TAB).max(0) as usize).unwrap_or(self.lay.field()) };
            (r.cx(), r.cy())
        });
        // a click beside the name that is being typed takes the name as it is (the design's `blur`)
        if id != EDIT && !matches!(self.edit, Edit::None) && !(id == F_BOX || (id == F_TITLE && matches!(self.edit, Edit::Folder { .. }))) {
            self.commit();
        }
        // with the menu open a click chooses from it, or only closes it
        if self.menu.is_some() {
            if let Some(Some(MenuRow::Item { act, .. })) = (MENU..MENU_DIM).contains(&id).then(|| self.menu.as_ref().and_then(|m| m.rows.get((id - MENU) as usize))) {
                let act = act.clone();
                self.act(act, cx);
            } else if id != UNDO {
                self.menu = None;
            }
            if id != UNDO {
                return;
            }
        }
        match id {
            VEIL => cx.close(),
            UNDO => self.undo(),
            FIELD => self.focus = true,
            CLEAR => {
                self.all = false;
                self.set_query(String::new());
            }
            EDIT | F_BOX => {}
            F_DIM | F_CLOSE => self.close_folder(),
            F_TITLE => {
                if let (Some(slot), Edit::None) = (self.folder, &self.edit) {
                    self.open_folder(slot, true);
                }
            }
            TAB_ADD => match b {
                Button::Right => self.open_menu(MenuOf::Tabs, at),
                _ => self.start_tab(None),
            },
            PICK_DONE => {
                let t = self.picking.take();
                self.show_tab(t);
            }
            CHOOSE => {
                self.picking = self.tab;
                let t = self.tab;
                self.show_tab(t);
            }
            GOT_IT => self.tabs.set_seen(),
            SHOW_ALL => (self.recent_view, self.recent_filter, self.recent_scroll) = (true, 0, 0),
            BACK => self.recent_view = false,
            USER => cx.close_then(|| open_str("ms-settings:yourinfo")),
            SETTINGS => cx.close_then(|| open_str("ms-settings:")),
            POWER => cx.close_then(power_menu),
            NEW_DESK => {
                let on = self.on_desk.clone();
                cx.close_then(move || on(DeskPick::New));
            }
            n if (DESK_ID..NEW_DESK).contains(&n) && b == Button::Right && self.desk_walls => self.open_menu(MenuOf::Desk((n - DESK_ID) as usize), at),
            n if (DESK_ID..NEW_DESK).contains(&n) => self.go_desk((n - DESK_ID) as usize, cx),
            n if (FILTER..FILTER + 4).contains(&n) => (self.recent_filter, self.recent_scroll) = ((n - FILTER) as usize, 0),
            n if (DOT..PICK_DONE).contains(&n) => self.page = ((n - DOT) as usize).min(self.pages() - 1),
            n if (RECENT..RECENT + 4).contains(&n) => self.open_recent((n - RECENT) as usize, cx),
            n if (RESULT..BACK).contains(&n) => {
                self.sel = (n - RESULT) as usize;
                self.run_selected(false, cx);
            }
            n if (R_TERM..KID).contains(&n) => {
                if let (Some(term), Some(dir)) = (self.term.clone(), self.recent.get((n - R_TERM) as usize).map(|r| r.path.clone())) {
                    cx.close_then(move || {
                        let _ = std::process::Command::new(term).arg("-d").arg(dir).spawn();
                    });
                }
            }
            n if (R_REMOVE..R_TERM).contains(&n) => {
                let i = (n - R_REMOVE) as usize;
                if let Some(path) = self.recent.get(i).map(|r| r.path.clone())
                    && (self.fixed || apps::remove_recent(&path))
                {
                    self.recent.remove(i);
                    self.pictures.remove(&path);
                    self.recent_scroll = self.recent_scroll.min(self.recent_scroll_max());
                    self.say(t!("Убрано из недавних", "Removed from Recent", ja: "最近の項目から削除しました", pt: "Removido dos recentes", zh: "已从最近中移除").to_string(), None);
                }
            }
            n if (R_FOLDER..R_REMOVE).contains(&n) => {
                if let Some(path) = self.recent.get((n - R_FOLDER) as usize).map(|r| r.path.clone()).filter(|_| !self.fixed) {
                    cx.close_then(move || winrust_common::reveal(&path));
                }
            }
            n if (R_OPEN..R_FOLDER).contains(&n) => self.open_recent((n - R_OPEN) as usize, cx),
            n if (KID..F_CLOSE).contains(&n) => {
                let app = self.folder.and_then(|s| self.folder_cell(s)).and_then(|f| f.2.get((n - KID) as usize)).cloned();
                match (app, b, self.folder) {
                    (Some(app), Button::Left, _) => self.launch(app, cx),
                    (Some(app), Button::Right, Some(slot)) => self.open_menu(MenuOf::App(app, Some(slot)), at),
                    _ => {}
                }
            }
            n if (TAB..TAB_ADD).contains(&n) => {
                let i = (n - TAB) as usize;
                match b {
                    Button::Right => self.open_menu(if i == 0 { MenuOf::Tabs } else { MenuOf::Tab(i - 1) }, at),
                    Button::Left => {
                        // a second click on a tab of the user's renames it
                        let twice = self.last_tab_click.take().is_some_and(|(t, when)| t == i && when.elapsed().as_millis() < 500);
                        if twice && i > 0 {
                            self.rename_tab(i - 1);
                        } else {
                            self.last_tab_click = Some((i, std::time::Instant::now()));
                            if self.tab != i.checked_sub(1) {
                                self.show_tab(i.checked_sub(1));
                            }
                        }
                    }
                    Button::Middle => {}
                }
            }
            n if (0..self.cells.len() as i32).contains(&n) => {
                let i = n as usize;
                match (b, self.cells[i].clone()) {
                    // the app starts when the button comes up, unless it was dragged away by then (see `released`)
                    (Button::Left, Cell::App(app)) if self.picking.is_none() => self.drag = Some(Drag { cell: i, app, from: None, at, live: false, over: None }),
                    (Button::Left, _) => self.activate(i, cx),
                    (Button::Right, Cell::App(app)) if self.picking.is_none() => self.open_menu(MenuOf::App(app, None), at),
                    (Button::Right, Cell::Folder { slot, .. }) => self.open_menu(MenuOf::Folder(slot), at),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// The pointer moves with the button down on an app: past six pixels it is a drag, and the app follows the pointer over
    /// the chips and the other apps.
    fn drag(&mut self, _id: i32, x: f32, y: f32) {
        let Some(d) = &mut self.drag else { return };
        let from = *d.from.get_or_insert((x, y));
        d.at = (x, y);
        if !d.live && (x - from.0).hypot(y - from.1) > 6.0 {
            d.live = true;
        }
        if d.live {
            let over = self.drop_at(x, y);
            if let Some(d) = &mut self.drag {
                d.over = over;
            }
        }
    }

    fn released(&mut self, _id: i32, cx: &mut Cx) {
        let Some(d) = self.drag.take() else { return };
        if !d.live {
            return self.activate(d.cell, cx);
        }
        if let Some(target) = self.drop_at(d.at.0, d.at.1) {
            self.drop_on(d.app, target);
        }
    }

    fn enter(&mut self, hover: Option<i32>, mods: Mods, cx: &mut Cx) {
        if !matches!(self.edit, Edit::None) {
            return self.commit();
        }
        if self.menu.is_some() {
            if let Some(id) = hover.filter(|h| (MENU..MENU_DIM).contains(h)) {
                self.click(id, Button::Left, cx);
            }
            return;
        }
        if self.searching() {
            return self.run_selected(mods.ctrl && mods.shift, cx);
        }
        match hover {
            Some(h) if (0..self.cells.len() as i32).contains(&h) && self.folder.is_none() && !self.recent_view => self.activate(h as usize, cx),
            Some(h) if h != VEIL => self.click(h, Button::Left, cx),
            _ if self.picking.is_some() && !self.query.trim().is_empty() && !self.cells.is_empty() => self.activate(0, cx),
            _ => {}
        }
    }

    fn nav(&self, from: Option<i32>, dir: Dir) -> Option<i32> {
        if !matches!(self.edit, Edit::None) {
            return None;
        }
        self.keys.set(true);
        // a list: the menu's rows, what was found, the recent files
        let step = |ids: &[i32], at: Option<usize>| {
            let last = ids.len().checked_sub(1)?;
            let i = match (at, dir) {
                (_, Dir::First) | (None, Dir::Down | Dir::Right) => 0,
                (_, Dir::Last) | (None, Dir::Up | Dir::Left) => last,
                (Some(i), Dir::Up | Dir::Left) => i.saturating_sub(1),
                (Some(i), Dir::Down | Dir::Right) => (i + 1).min(last),
            };
            Some(ids[i])
        };
        if let Some(m) = &self.menu {
            let ids: Vec<i32> = m.rows.iter().enumerate().filter(|(_, r)| matches!(r, MenuRow::Item { .. })).map(|(i, _)| MENU + i as i32).collect();
            return step(&ids, from.and_then(|h| ids.iter().position(|&i| i == h)));
        }
        // a grid of `n` things in `cols` columns, from item `at` (the page's first or last when the keys start from nowhere)
        let grid = |n: i32, cols: i32, at: Option<i32>, first: i32, last: i32| {
            let i = match (at, dir) {
                (_, Dir::First) => 0,
                (_, Dir::Last) => n - 1,
                (None, Dir::Down | Dir::Right) => first,
                (None, Dir::Up | Dir::Left) => last,
                (Some(i), Dir::Left) => i - 1,
                (Some(i), Dir::Right) => i + 1,
                (Some(i), Dir::Up) => i - cols,
                (Some(i), Dir::Down) => i + cols,
            };
            (n > 0).then(|| i.clamp(0, n - 1))
        };
        if let Some(slot) = self.folder {
            let (n, cols) = (self.folder_cell(slot).map_or(0, |f| f.2.len()) as i32, self.folder_box(slot).map_or(3, |b| b.1) as i32);
            return grid(n, cols, from.filter(|h| (KID..F_CLOSE).contains(h)).map(|h| h - KID), 0, n - 1).map(|i| KID + i);
        }
        if self.searching() {
            let ids: Vec<i32> = (0..self.rows.len() as i32).map(|i| RESULT + i).collect();
            return step(&ids, Some(self.sel));
        }
        if self.recent_view {
            let ids: Vec<i32> = self.recent_indices().into_iter().map(|i| R_OPEN + i as i32).collect();
            return step(&ids, from.and_then(|h| ids.iter().position(|&i| i == h)));
        }
        let (n, per) = (self.cells.len() as i32, self.lay.per_page() as i32);
        let first = self.page as i32 * per;
        grid(n, self.lay.cols as i32, from.filter(|&h| (0..n).contains(&h)), first, (first + per).min(n) - 1)
    }

    /// Page Up and Page Down turn the pages of the grid; Ctrl+1..9 go to a desktop.
    fn key(&mut self, vk: u32, cx: &mut Cx) -> bool {
        const VK_PRIOR: u32 = 0x21;
        const VK_NEXT: u32 = 0x22;
        if cx.mods.ctrl && (0x31..=0x39).contains(&vk) {
            self.go_desk((vk - 0x31) as usize, cx);
            return true;
        }
        let plain = matches!(self.edit, Edit::None) && self.menu.is_none() && self.folder.is_none() && !self.searching() && !self.recent_view;
        if plain && (vk == VK_PRIOR || vk == VK_NEXT) {
            self.page = if vk == VK_PRIOR { self.page.saturating_sub(1) } else { (self.page + 1).min(self.pages() - 1) };
            return true;
        }
        false
    }

    fn typing(&self) -> bool {
        true
    }

    fn text(&mut self, ch: char, _cx: &mut Cx) {
        if self.menu.is_some() {
            return;
        }
        match &mut self.edit {
            Edit::NewTab { name, .. } | Edit::Rename { name, .. } | Edit::Folder { name } => {
                edit_text(name, &mut self.all, ch, NAME_MAX);
                self.lay_chips();
            }
            Edit::None => {
                self.focus = true;
                let mut q = std::mem::take(&mut self.query);
                edit_text(&mut q, &mut self.all, ch, 200);
                self.set_query(q);
            }
        }
    }

    /// Esc steps back once: out of a name's field, the menu, the folder, the list of recent files, the picker, the search;
    /// with nothing of those left, it closes the launcher.
    fn escape(&mut self) -> bool {
        if !matches!(self.edit, Edit::None) {
            (self.edit, self.all) = (Edit::None, false);
            self.lay_chips();
        } else if self.menu.is_some() {
            self.menu = None;
        } else if self.folder.is_some() {
            self.folder = None;
        } else if !self.query.is_empty() {
            self.all = false;
            self.set_query(String::new());
        } else if self.recent_view {
            self.recent_view = false;
        } else if let Some(t) = self.picking.take() {
            self.show_tab(Some(t));
        } else {
            return false;
        }
        true
    }

    fn wheel(&mut self, x: f32, y: f32, up: bool) {
        if self.menu.is_some() || self.folder.is_some() || self.searching() {
            return;
        }
        if self.recent_view {
            self.recent_scroll = if up { self.recent_scroll.saturating_sub(1) } else { (self.recent_scroll + 1).min(self.recent_scroll_max()) };
        } else if self.lay.desks && self.desk_row().contains(x, y) && self.desks_w() > self.desk_row().w {
            // more desktops than the screen is wide for: the row scrolls sideways
            let over = self.desks_w() - self.desk_row().w;
            self.desk_scroll = Some((self.desk_offset() + if up { -120.0 } else { 120.0 }).clamp(0.0, over));
        } else if self.lay.tabs_row().contains(x, y) && self.picking.is_none() {
            // a row of more chips than fit scrolls sideways
            let room = self.lay.tabs_row().w - 16.0;
            self.tabs_scroll = (self.tabs_scroll + if up { -120.0 } else { 120.0 }).clamp(0.0, (self.chips_w - room).max(0.0));
        } else if self.lay.grid().contains(x, y) && self.wheel_gate.turn(super::anim::now_ms()) {
            self.page = if up { self.page.saturating_sub(1) } else { (self.page + 1).min(self.pages() - 1) };
        }
    }

    fn files(&mut self, paths: Vec<String>, _cx: &mut Cx) {
        if self.fixed {
            return;
        }
        apps::pin_dropped(&paths);
        self.query.clear();
        self.picking = None;
        self.show_tab(None);
        self.update();
        if let Some((path, _)) = apps::just_pinned()
            && let Some(i) = self.cells.iter().position(|c| matches!(c, Cell::App(a) if a.path == path))
        {
            self.page = i / self.lay.per_page();
        }
    }

    fn keeps_open_on_drag(&self) -> bool {
        true
    }
}

impl StartPanel {
    fn go_desk(&mut self, i: usize, cx: &mut Cx) {
        if self.desks.get(i).is_some_and(|d| !d.current) {
            let on = self.on_desk.clone();
            cx.close_then(move || on(DeskPick::Go(i)));
        }
    }

    fn open_recent(&mut self, n: usize, cx: &mut Cx) {
        if self.fixed {
            return cx.close();
        }
        if let Some(path) = self.recent.get(n).map(|r| r.path.clone()) {
            cx.close_then(move || open_str(&path));
        }
    }

    /// Enter on what the query found: the row's own action, or what was typed run as a command.
    fn run_selected(&mut self, admin: bool, cx: &mut Cx) {
        if self.fixed {
            return cx.close();
        }
        match self.row(self.sel).cloned() {
            Some(row) => {
                if find::run_row(row, admin, cx) {
                    self.reread_at = find::reread_time();
                }
            }
            None => find::run_typed(&self.query, admin, cx),
        }
    }
}

fn open_str(what: &str) {
    // SAFETY: `open` hands the path to the shell.
    unsafe { crate::open(&crate::wide(what)) };
}

/// The power button: lock, sleep, restart, shut down (the last two ask first). It is a menu of the bar: the launcher has closed
/// by the time it opens.
fn power_menu() {
    let items = vec![
        BarItem::new(crate::menus::LOCK, t!("Блокировка", "Lock", ja: "ロック", pt: "Bloquear", zh: "锁定")),
        BarItem::new(crate::menus::MOON, t!("Сон", "Sleep", ja: "スリープ", pt: "Suspender", zh: "睡眠")),
        BarItem::new(icons::RESTART, t!("Перезагрузка", "Restart", ja: "再起動", pt: "Reiniciar", zh: "重启")),
        BarItem::new(icons::POWER, t!("Завершение работы", "Shut down", ja: "シャットダウン", pt: "Desligar", zh: "关机")),
    ];
    // SAFETY: the cursor position and the bar's own anchor.
    unsafe {
        let at = crate::cursor();
        if let Some(a) = crate::menus::anchor_at(if crate::vert() { at.1 } else { at.0 }) {
            crate::menus::menu_at(items, 288.0, a, |i| match i {
                0 => apps::lock(),
                1 => apps::sleep(),
                2 => crate::power_click(crate::POW_R),
                _ => crate::power_click(crate::POW_S),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::start_demo as demo;

    fn panel() -> StartPanel {
        let mut p = StartPanel::with_data(demo::data("default", 3), Side::Bottom, 56.0);
        p.fit((1440.0, 900.0));
        p
    }

    fn cell_named(p: &StartPanel, name: &str) -> usize {
        p.cells
            .iter()
            .position(|c| match c {
                Cell::App(a) => a.name == name,
                Cell::Folder { name: n, .. } => n == name,
            })
            .unwrap_or_else(|| panic!("no cell called {name}"))
    }

    fn middle(r: Rect) -> (f32, f32) {
        (r.cx(), r.cy())
    }

    /// Presses the left button at a point the way the frame does: the click, then the first `drag` at the same point.
    fn press(p: &mut StartPanel, (x, y): (f32, f32)) -> Cx {
        let mut cx = Cx { pointer: Some((x, y)), ..Cx::default() };
        let id = p.hit(x, y).expect("something is there");
        p.click(id, Button::Left, &mut cx);
        p.drag(id, x, y);
        cx
    }

    fn click(p: &mut StartPanel, at: (f32, f32)) -> Cx {
        let mut cx = press(p, at);
        p.released(0, &mut cx);
        cx
    }

    fn right_click(p: &mut StartPanel, (x, y): (f32, f32)) {
        let mut cx = Cx { pointer: Some((x, y)), ..Cx::default() };
        let id = p.hit(x, y).expect("something is there");
        p.click(id, Button::Right, &mut cx);
    }

    fn type_in(p: &mut StartPanel, text: &str) {
        let mut cx = Cx::default();
        text.chars().for_each(|ch| p.text(ch, &mut cx));
    }

    /// Chooses the row of the open menu that carries this icon.
    fn choose(p: &mut StartPanel, icon: &str) -> Cx {
        let rows = p.menu_rows();
        let i = p.menu.as_ref().expect("a menu is open").rows.iter().position(|r| matches!(r, MenuRow::Item { icon: d, .. } if *d == icon)).expect("the menu has that row");
        click(p, middle(rows[i].1))
    }

    #[test]
    fn everything_stands_where_the_design_has_it_on_its_own_screen() {
        let l = Lay::new((1440.0, 900.0), Side::Bottom, 56.0, true);
        assert_eq!((l.area.w, l.area.h, l.cx), (1440.0, 844.0, 720.0));
        assert_eq!((l.cols, l.rows, l.desks, l.shelf, l.top), (8, 3, true, true, 28.0));
        let f = l.field();
        assert_eq!((f.x, f.y, f.w, f.h), (400.0, 170.0, 640.0, 56.0)); // 28 + the desktops' 114 + 28
        let t = l.tabs_row();
        assert_eq!((t.x, t.y, t.w, t.h), (272.0, 238.0, 896.0, 44.0));
        let g = l.grid();
        assert_eq!((g.x, g.y, g.w, g.h), (272.0, 298.0, 896.0, 336.0));
        assert_eq!(l.under_grid(false), 646.0); // "Recent": its head of 24, then the cards at 680
        let foot = l.foot();
        assert_eq!((foot.x, foot.y, foot.w, foot.h), (300.0, 780.0, 840.0, 48.0)); // `left: 300px; right: 300px; bottom: 16px`
        let (a, b, c) = (l.cell(0, 0.0), l.cell(1, 0.0), l.cell(8, 0.0));
        assert_eq!((a.x, a.y, a.w, a.h), (272.0, 298.0, 112.0, 112.0));
        assert_eq!((b.x - a.x, c.y - a.y), (112.0, 112.0));
        assert_eq!(l.cell(24, 0.0).x - a.x, 896.0); // the next page is one grid to the right
        assert_eq!(l.cell(24, 1.0).x, a.x);
    }

    #[test]
    fn a_lower_or_narrower_screen_gives_up_what_does_not_fit() {
        let l = Lay::new((1366.0, 768.0), Side::Bottom, 56.0, true);
        assert_eq!((l.desks, l.rows, l.shelf), (false, 3, true), "the desktops go first");
        let l = Lay::new((1280.0, 660.0), Side::Bottom, 56.0, true);
        assert_eq!((l.desks, l.rows, l.shelf), (false, 2, true), "then a row of apps");
        let l = Lay::new((1024.0, 520.0), Side::Bottom, 48.0, true);
        assert_eq!((l.desks, l.rows, l.shelf), (false, 2, false), "then the recent files");
        assert_eq!(l.cols, 8);
        let l = Lay::new((800.0, 1280.0), Side::Bottom, 56.0, true);
        assert_eq!(l.cols, 6, "a narrow screen has fewer columns");
        assert!(l.top > 28.0, "and a high one has everything a little lower");
        assert!(l.foot().x >= 0.0 && l.field().w <= 800.0);
        // a bar at the side: the launcher keeps to the rest of the screen
        let l = Lay::new((1440.0, 900.0), Side::Left, 56.0, true);
        assert_eq!((l.area.x, l.area.w, l.cx), (56.0, 1384.0, 748.0));
        assert_eq!(l.area.h, 900.0);
    }

    #[test]
    fn all_apps_lists_every_app_with_its_folders_where_the_design_has_them() {
        let p = panel();
        let names: Vec<&str> = p.cells.iter().map(|c| match c { Cell::App(a) => a.name.as_str(), Cell::Folder { name, .. } => name.as_str() }).collect();
        assert_eq!(&names[..8], ["Claude", "File manager", "Microsoft Edge", "Spotify", "Task Manager", "Outlook", "Discord", "Telegram"]);
        assert_eq!(&names[8..14], ["Settings", "Terminal", "Photos", "Disk map", "Craft", "Developer"]);
        assert_eq!(names.last(), Some(&"Utilities"));
        assert_eq!((names.len(), p.pages()), (22, 1), "an app in a folder is not listed loose");
        assert!(p.dots().is_empty(), "one page needs no dots");
    }

    #[test]
    fn the_pointer_finds_the_field_the_chips_the_apps_and_the_foot_and_the_veil_between_them() {
        let p = panel();
        assert_eq!(p.hit(720.0, 198.0), Some(FIELD));
        assert_eq!(p.hit(p.chip(0).unwrap().cx(), 260.0), Some(TAB));
        assert_eq!(p.hit(p.chip(2).unwrap().cx(), 260.0), Some(TAB + 2));
        assert_eq!(p.hit(p.add_rect().cx(), 260.0), Some(TAB_ADD));
        assert_eq!(p.hit(272.0 + 56.0, 298.0 + 56.0), Some(0));
        assert_eq!(p.hit(272.0 + 112.0 * 5.0 + 56.0, 298.0 + 112.0 * 2.0 + 56.0), Some(21), "the last app, sixth in the third row");
        assert_eq!(p.hit(272.0 + 112.0 * 6.0 + 56.0, 298.0 + 112.0 * 2.0 + 56.0), Some(VEIL), "no app there: the veil");
        assert_eq!(p.hit(100.0, 400.0), Some(VEIL));
        assert_eq!(p.hit(310.0, 804.0), Some(USER));
        let [_, settings, power] = p.foot_rects();
        assert_eq!((p.hit(settings.cx(), settings.cy()), p.hit(power.cx(), power.cy())), (Some(SETTINGS), Some(POWER)));
        assert_eq!(p.hit(p.shelf_card(1).cx(), p.shelf_card(1).cy()), Some(RECENT + 1));
        assert_eq!(p.hit(p.show_all_rect().cx(), p.show_all_rect().cy()), Some(SHOW_ALL));
        let (tiles, add) = p.desk_rects();
        assert_eq!((tiles.len(), tiles[0].w, tiles[0].y), (3, 160.0, 28.0));
        assert_eq!(p.hit(tiles[1].cx(), tiles[1].cy()), Some(DESK_ID + 1));
        assert_eq!(p.hit(add.unwrap().cx(), 70.0), Some(NEW_DESK));
        assert_eq!(p.hit(720.0, 870.0), None, "the bar's strip of the screen is the bar's");
        // a click on the veil closes the launcher
        let mut p = panel();
        assert!(click(&mut p, (100.0, 400.0)).close_asked());
    }

    #[test]
    fn the_arrows_walk_the_grid_eight_to_a_row_and_the_pages_follow() {
        let mut p = StartPanel::with_data(demo::data("notabs", 1), Side::Bottom, 56.0);
        p.fit((1440.0, 900.0));
        assert_eq!((p.cells.len(), p.pages()), (37, 2));
        assert_eq!(p.nav(None, Dir::Down), Some(0), "the keys start at the page's first app");
        assert_eq!(p.nav(None, Dir::Up), Some(23), "or at its last");
        assert!(p.keys.get(), "and the app they are on shows the ring");
        assert_eq!(p.nav(Some(0), Dir::Right), Some(1));
        assert_eq!(p.nav(Some(1), Dir::Down), Some(9));
        assert_eq!(p.nav(Some(0), Dir::Up), Some(0));
        assert_eq!(p.nav(Some(17), Dir::Down), Some(25), "down from the last row is the next page");
        assert_eq!(p.nav(Some(30), Dir::Down), Some(36));
        assert_eq!((p.nav(Some(5), Dir::First), p.nav(Some(5), Dir::Last)), (Some(0), Some(36)));
        assert_eq!(p.nav(Some(VEIL), Dir::Right), Some(0), "the veil under the pointer is nowhere");
        let _ = p.hit(300.0, 320.0);
        assert!(!p.keys.get(), "the pointer takes the hover back");
        // Page Down and the wheel turn the page; the dots say where it is
        let mut cx = Cx::default();
        assert!(p.key(0x22, &mut cx) && p.page == 1);
        assert_eq!(p.dots().len(), 2);
        p.wheel(720.0, 400.0, true);
        assert_eq!(p.page, 0);
        assert_eq!(p.hit(p.dots()[1].1.cx(), p.dots()[1].1.cy()), Some(DOT + 1));
        // Ctrl+2 goes to the second desktop, were there one
        let mut cx = Cx { mods: Mods { ctrl: true, shift: false }, ..Cx::default() };
        assert!(p.key(0x32, &mut cx) && !cx.close_asked(), "one desktop: nowhere to go");
    }

    #[test]
    fn nine_desktops_fit_a_wide_screen_and_scroll_on_a_narrow_one_with_the_current_one_in_view() {
        let mut desks = demo::desks(9);
        desks[0].current = false;
        desks[7].current = true;
        // 2560 wide: all nine in a row, centred, no "new desktop" at nine
        let mut p = StartPanel::with_data(Data { desks: demo::desks(9), can_add_desk: false, ..demo::data("default", 9) }, Side::Bottom, 56.0);
        p.fit((2560.0, 1440.0));
        let (tiles, add) = p.desk_rects();
        assert!(add.is_none());
        assert!(tiles[0].x >= p.desk_row().x && tiles[8].x + tiles[8].w <= p.desk_row().x + p.desk_row().w);
        assert_eq!(p.desk_offset(), 0.0);
        // 1440 wide: the row scrolls, the current (eighth) desktop's tile stands in view
        let mut p = StartPanel::with_data(Data { desks, can_add_desk: false, ..demo::data("default", 9) }, Side::Bottom, 56.0);
        p.fit((1440.0, 900.0));
        let (row, (tiles, _)) = (p.desk_row(), p.desk_rects());
        assert!(p.desks_w() > row.w);
        assert!(tiles[7].x >= row.x && tiles[7].x + tiles[7].w <= row.x + row.w, "the current desktop is in view");
        assert_eq!(p.hit(tiles[7].cx(), tiles[7].cy()), Some(DESK_ID + 7));
        // the wheel over the row scrolls it to its start; a tile cut off by the row's end is not hit
        for _ in 0..20 {
            p.wheel(row.cx(), row.y + 40.0, true);
        }
        let (tiles, _) = p.desk_rects();
        assert_eq!(tiles[0].x, row.x);
        assert_eq!(p.hit(tiles[8].cx(), tiles[8].cy()).filter(|h| *h == DESK_ID + 8), None);
        // Ctrl+8 goes to the eighth desktop (it is the current one here: nothing to do), Ctrl+9 to the ninth
        let mut cx = Cx { mods: Mods { ctrl: true, shift: false }, ..Cx::default() };
        assert!(p.key(0x39, &mut cx) && cx.close_asked());
    }

    #[test]
    fn a_click_opens_an_app_and_a_drag_onto_a_chip_adds_it_to_that_tab() {
        let mut p = panel();
        let paint = cell_named(&p, "Paint");
        let from = middle(p.lay.cell(paint, 0.0));
        // a press and a release in place: the app is opened, the launcher closes
        assert!(click(&mut p, from).close_asked());
        // a press, a move of a few pixels: still a click; further: a drag
        let mut cx = press(&mut p, from);
        p.drag(paint as i32, from.0 + 3.0, from.1 + 2.0);
        assert!(!p.drag.as_ref().unwrap().live);
        let work = middle(p.chip(1).unwrap());
        p.drag(paint as i32, work.0, work.1);
        assert_eq!(p.drag.as_ref().map(|d| (d.live, d.over)), Some((true, Some(Drop::Tab(0)))));
        assert_eq!(p.drop_at(p.chip(0).unwrap().cx(), work.1), None, "All apps takes no drop");
        assert_eq!(p.drop_at(p.add_rect().cx(), work.1), Some(Drop::NewTab));
        assert_eq!(p.drop_at(from.0, from.1), None, "nor does the app's own place");
        assert_eq!(p.drop_at(from.0 + 112.0, from.1), Some(Drop::Cell(paint + 1)));
        p.released(paint as i32, &mut cx);
        assert!(!cx.close_asked() && p.drag.is_none());
        assert!(p.tabs.has(0, "demo:paint"), "Paint is in Work now");
        assert!(p.toast.as_ref().is_some_and(|t| t.text.contains("Paint") && t.text.contains("Work")));
        assert_eq!(p.pulse.map(|x| x.0), Some(0), "and the chip says so");
        // the same drop again: it is there already, and stays there once
        let n = p.tabs.count(0);
        press(&mut p, from);
        p.drag(paint as i32, work.0, work.1);
        p.released(paint as i32, &mut Cx::default());
        assert_eq!(p.tabs.count(0), n);
        assert!(p.toast.as_ref().is_some_and(|t| t.text.contains("уже")));
    }

    #[test]
    fn an_app_dropped_on_another_makes_a_folder_that_opens_to_be_named() {
        let mut p = panel();
        let (paint, photos) = (cell_named(&p, "Paint"), cell_named(&p, "Photos"));
        let (from, to) = (middle(p.lay.cell(paint, 0.0)), middle(p.lay.cell(photos, 0.0)));
        let mut cx = press(&mut p, from);
        p.drag(paint as i32, to.0, to.1);
        assert_eq!(p.drag.as_ref().and_then(|d| d.over), Some(Drop::Cell(photos)));
        p.released(paint as i32, &mut cx);
        let slot = p.folder.expect("the new folder is open");
        assert!(matches!(&p.edit, Edit::Folder { name } if name == StartPanel::new_folder_name()) && p.all, "its name is selected, to be typed over");
        assert_eq!(p.folder_cell(slot).map(|f| f.2.len()), Some(2));
        assert_eq!(cell_named(&p, StartPanel::new_folder_name()), photos, "it stands where Photos stood");
        assert!(!p.cells.iter().any(|c| matches!(c, Cell::App(a) if a.name == "Paint")), "Paint is not loose any more");
        type_in(&mut p, "Pictures");
        p.enter(None, Mods::default(), &mut cx);
        assert_eq!(p.folder_cell(slot).map(|f| f.1.to_string()), Some("Pictures".into()));
        // inside the open folder: its apps answer the pointer, the rest of the launcher is dimmed
        let (b, cols, _) = p.folder_box(slot).unwrap();
        let kid = middle(StartPanel::kid_rect(b, cols, 1));
        assert_eq!(p.hit(kid.0, kid.1), Some(KID + 1));
        assert_eq!(p.hit(100.0, 400.0), Some(F_DIM));
        assert_eq!(p.nav(None, Dir::Down), Some(KID), "the arrows walk the folder's apps");
        // its menu takes an app out again, and the last one takes the folder with it
        right_click(&mut p, kid);
        choose(&mut p, G_OUT);
        assert_eq!(p.folder_cell(slot).map(|f| f.2.len()), Some(1));
        assert!(p.escape() && p.folder.is_none(), "Esc closes the folder");
        // a drop on a folder joins it
        let (maps, craft) = (cell_named(&p, "Maps"), cell_named(&p, "Craft"));
        let (from, to) = (middle(p.lay.cell(maps, 0.0)), middle(p.lay.cell(craft, 0.0)));
        press(&mut p, from);
        p.drag(maps as i32, to.0, to.1);
        p.released(maps as i32, &mut Cx::default());
        let Cell::Folder { apps, .. } = &p.cells[cell_named(&p, "Craft")] else { panic!("Craft is a folder") };
        assert!(apps.iter().any(|a| a.name == "Maps") && p.folder.is_none(), "it joined, and the folder did not open");
    }

    #[test]
    fn plus_names_a_tab_and_opens_the_picker_for_it() {
        let mut p = panel();
        let n = p.tabs.tabs.len();
        let add = middle(p.add_rect());
        click(&mut p, add);
        assert!(matches!(&p.edit, Edit::NewTab { name, with: None } if name.is_empty()));
        assert_eq!(p.hit(p.add_rect().cx(), p.add_rect().cy()), Some(EDIT), "the field stands in the chip's place");
        assert_eq!(p.nav(None, Dir::Down), None, "the arrows are the field's while it is typed in");
        type_in(&mut p, "Games");
        let mut cx = Cx::default();
        p.enter(None, Mods::default(), &mut cx);
        assert_eq!((p.tabs.tabs.len(), p.tabs.tabs[n].name.as_str()), (n + 1, "Games"));
        assert_eq!((p.tab, p.picking), (Some(n), Some(n)), "the new tab is shown, in the picker");
        assert_eq!(p.cells.len(), 37, "the picker lists every app, the ones in folders too");
        assert_eq!(p.chip_at(p.lay.tabs_row().cx(), 260.0), None, "the chips make room for the picker's head");
        // a click ticks an app, another unticks it; Done shows the tab
        let spotify = middle(p.lay.cell(cell_named(&p, "Spotify"), 0.0));
        assert!(!click(&mut p, spotify).close_asked(), "a click in the picker does not start the app");
        let discord = middle(p.lay.cell(cell_named(&p, "Discord"), 0.0));
        click(&mut p, discord);
        click(&mut p, discord);
        assert_eq!(p.tabs.count(n), 1);
        let done = middle(p.pick_done_rect());
        assert_eq!(p.hit(done.0, done.1), Some(PICK_DONE));
        click(&mut p, done);
        assert_eq!((p.picking, p.tab, p.cells.len()), (None, Some(n), 1));
        // an empty name makes nothing; Esc leaves the field
        let add = middle(p.add_rect());
        click(&mut p, add);
        p.enter(None, Mods::default(), &mut cx);
        assert_eq!(p.tabs.tabs.len(), n + 1);
        click(&mut p, add);
        type_in(&mut p, "x");
        assert!(p.escape() && matches!(p.edit, Edit::None) && p.tabs.tabs.len() == n + 1);
        // an app dropped on "+" starts a tab with it
        p.show_tab(None);
        let paint = cell_named(&p, "Paint");
        let (from, add) = (middle(p.lay.cell(paint, 0.0)), middle(p.add_rect()));
        press(&mut p, from);
        p.drag(paint as i32, add.0, add.1);
        p.released(paint as i32, &mut cx);
        assert!(matches!(&p.edit, Edit::NewTab { with: Some(a), .. } if a.name == "Paint"));
        type_in(&mut p, "Art");
        p.enter(None, Mods::default(), &mut cx);
        assert_eq!((p.tab, p.picking, p.cells.len()), (Some(n + 1), None, 1), "the tab opens with Paint in it, no picker");
    }

    #[test]
    fn typing_in_the_picker_narrows_its_apps_and_runs_no_search() {
        let mut p = panel();
        let craft = p.tabs.tabs.iter().position(|t| t.name == "Craft").unwrap();
        p.picking = Some(craft);
        p.show_tab(Some(craft));
        let all = p.cells.len();
        type_in(&mut p, "pho");
        assert!(!p.searching() && p.rows.is_empty(), "no search results over the picker");
        assert!(!p.cells.is_empty() && p.cells.len() < all, "the grid narrowed");
        assert!(p.cells.iter().all(|c| matches!(c, Cell::App(a) if a.name.to_lowercase().contains("pho"))));
        let before = p.tabs.tabs[craft].clone();
        p.enter(None, Mods::default(), &mut Cx::default());
        assert_ne!(p.tabs.tabs[craft], before, "Enter ticked the first app that matches");
        type_in(&mut p, "zzz");
        assert!(p.cells.is_empty(), "nothing matches: the grid is empty (the panel says so)");
        assert!(p.escape() && p.picking == Some(craft), "Esc clears the field first");
        assert!(p.query.is_empty() && p.cells.len() == all);
        type_in(&mut p, "pho");
        assert!(p.escape() && p.escape() && p.picking.is_none(), "then it leaves the picker");
        assert!(p.query.is_empty() && !p.searching(), "the narrowing did not turn into a search");
    }

    #[test]
    fn the_wheel_turns_one_page_per_gesture() {
        let mut g = super::WheelGate::default();
        assert!(g.turn(10_000), "the first notch turns a page");
        // a touchpad swipe: an event every 16 ms for a second, coasting included
        assert!((1..60).all(|i| !g.turn(10_000 + i * 16)), "the rest of the swipe turns nothing");
        assert!(g.turn(10_000 + 59 * 16 + 200), "the next swipe, after a pause, turns the next page");
        // a wheel turned notch by notch, 400 ms apart: every notch is a page
        let mut g = super::WheelGate::default();
        assert!((0..5).all(|i| g.turn(20_000 + i * 400)));
        // notches 200 ms apart: the slide is let finish, every other one turns
        let mut g = super::WheelGate::default();
        let turned = (0..6).filter(|&i| g.turn(30_000 + i * 200)).count();
        assert_eq!(turned, 3);
    }

    #[test]
    fn the_picker_matches_every_word_typed() {
        assert!(super::picks("Visual Studio Code", "code vis"));
        assert!(super::picks("Paint", ""));
        assert!(!super::picks("Paint", "pain x"));
    }

    #[test]
    fn an_empty_tab_offers_to_choose_its_apps() {
        let mut p = StartPanel::with_data(demo::data("empty", 3), Side::Bottom, 56.0);
        p.fit((1440.0, 900.0));
        let games = p.tabs.tabs.iter().position(|t| t.name == "Games").unwrap();
        let chip = middle(p.chip(games + 1).unwrap());
        click(&mut p, chip);
        assert!(p.tab == Some(games) && p.empty_tab());
        let b = p.choose_rect();
        assert_eq!(p.hit(b.cx(), b.cy()), Some(CHOOSE));
        click(&mut p, middle(b));
        assert_eq!(p.picking, Some(games));
        assert!(p.escape() && p.picking.is_none() && p.tab == Some(games), "Esc leaves the picker for the tab");
    }

    #[test]
    fn a_tabs_menu_renames_moves_and_deletes_it_and_undo_brings_it_back() {
        let mut p = panel();
        let names = |p: &StartPanel| p.tabs.tabs.iter().map(|t| t.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&p), ["Work", "Developer", "Craft", "Internet", "System"]);
        let dev = middle(p.chip(2).unwrap());
        right_click(&mut p, dev);
        assert!(p.menu.is_some() && p.hit(100.0, 400.0) == Some(MENU_DIM), "with a menu open the rest only closes it");
        assert_eq!(p.nav(None, Dir::Down), Some(MENU), "the arrows walk its rows");
        choose(&mut p, G_LEFT);
        assert_eq!(names(&p)[..2], ["Developer", "Work"]);
        // rename: the chip becomes a field with the name selected
        let dev = middle(p.chip(1).unwrap());
        right_click(&mut p, dev);
        choose(&mut p, G_PEN);
        assert!(matches!(&p.edit, Edit::Rename { tab: 0, .. }) && p.all);
        type_in(&mut p, "Code");
        // a click elsewhere takes the name as it is
        let field = middle(p.lay.field());
        click(&mut p, field);
        assert_eq!(names(&p)[0], "Code");
        // a second click on a chip renames too
        let work = middle(p.chip(2).unwrap());
        click(&mut p, work);
        assert_eq!(p.tab, Some(1));
        click(&mut p, work);
        assert!(matches!(&p.edit, Edit::Rename { tab: 1, .. }));
        assert!(p.escape());
        assert_eq!(names(&p)[1], "Work", "Esc leaves the name as it was");
        // delete the tab that is shown: All apps is shown, a toast offers Undo
        right_click(&mut p, work);
        choose(&mut p, G_TRASH);
        assert_eq!((names(&p).len(), p.tab), (4, None));
        assert!(p.toast.as_ref().is_some_and(|t| t.undo.is_some()));
        p.undo();
        assert_eq!((names(&p)[1].as_str(), p.tab, p.tabs.count(1)), ("Work", Some(1), 8));
        // "Choose apps" opens the picker; the menu of All apps offers a new tab
        right_click(&mut p, work);
        choose(&mut p, G_GRID);
        assert_eq!(p.picking, Some(1));
        assert!(p.escape());
        let all = middle(p.chip(0).unwrap());
        right_click(&mut p, all);
        choose(&mut p, PLUS);
        assert!(matches!(p.edit, Edit::NewTab { .. }));
    }

    #[test]
    fn an_apps_menu_ticks_the_tabs_it_shows_in_and_stays_open_for_the_next_tick() {
        let mut p = panel();
        let paint = middle(p.lay.cell(cell_named(&p, "Paint"), 0.0));
        right_click(&mut p, paint);
        let ticked = |p: &StartPanel| p.menu.as_ref().map(|m| m.rows.iter().filter(|r| matches!(r, MenuRow::Item { on: true, .. })).count());
        assert_eq!(ticked(&p), Some(1), "Paint is in Craft");
        let rows = p.menu_rows();
        let internet = p.menu.as_ref().unwrap().rows.iter().position(|r| matches!(r, MenuRow::Item { label, .. } if label == "Internet")).unwrap();
        click(&mut p, middle(rows[internet].1));
        assert_eq!(ticked(&p), Some(2), "the menu stays, with the new tick");
        assert!(p.tabs.has(3, "demo:paint"));
        assert!(p.escape() && p.menu.is_none());
        // "New folder with this app" and "New tab with this app"
        right_click(&mut p, paint);
        choose(&mut p, G_NEW_FOLDER);
        assert!(p.folder.is_some() && matches!(p.edit, Edit::Folder { .. }));
        assert!(p.escape() && p.escape() && p.folder.is_none());
        let folder = middle(p.lay.cell(cell_named(&p, StartPanel::new_folder_name()), 0.0));
        right_click(&mut p, folder);
        choose(&mut p, G_UNPACK);
        assert!(p.cells.iter().any(|c| matches!(c, Cell::App(a) if a.name == "Paint")), "unpacked: Paint is loose again");
    }

    #[test]
    fn the_card_stands_in_for_the_recent_files_until_got_it() {
        let mut p = StartPanel::with_data(demo::data("welcome", 1), Side::Bottom, 56.0);
        p.fit((1440.0, 900.0));
        assert!(p.welcome() && !p.shelf_shown() && !p.tabs.seen);
        assert!(p.add_label().is_some(), "with no tab yet the plus says what it is for");
        let got = p.got_it_rect();
        assert_eq!(p.hit(got.cx(), got.cy()), Some(GOT_IT));
        assert_eq!(p.hit(p.shelf_card(0).cx(), p.shelf_card(0).cy() + 20.0), Some(VEIL), "there are no recent files under the card");
        click(&mut p, middle(got));
        assert!(p.tabs.seen && !p.welcome() && p.shelf_shown());
        assert_ne!(p.hit(got.cx(), got.cy()), Some(GOT_IT), "the card has gone, and stays gone");
    }

    #[test]
    fn typing_searches_and_escape_steps_back_one_thing_at_a_time() {
        let mut p = panel();
        let mut cx = Cx::default();
        type_in(&mut p, "calc");
        assert_eq!(p.query, "calc");
        p.text('\u{8}', &mut cx);
        assert_eq!(p.query, "cal");
        p.text('\u{1}', &mut cx); // Ctrl+A, then a letter replaces everything
        p.text('x', &mut cx);
        assert_eq!(p.query, "x");
        type_in(&mut p, " y");
        p.text('\u{7f}', &mut cx); // Ctrl+Backspace drops the last word
        assert_eq!(p.query, "x ");
        // what was found stands under the field; its last row runs what was typed
        assert!(p.searching() && !p.rows.is_empty());
        let last = p.rows.len() - 1;
        assert_eq!(p.hit(p.rows[last].cx(), p.rows[last].cy()), Some(RESULT + last as i32));
        assert_eq!(p.rows[0].x, 408.0);
        assert!(p.rows[last].y + p.rows[last].h < p.lay.foot().y, "the list ends above the foot");
        assert_eq!(p.nav(None, Dir::Down), Some(RESULT + 1.min(last) as i32));
        assert_eq!(p.hit(p.chip(1).map_or(0.0, |r| r.cx()), 260.0), Some(VEIL), "the chips are not there while searching");
        assert!(p.escape(), "the first Esc clears the field");
        assert!(p.query.is_empty() && p.rows.is_empty());
        // the list of recent files, then the search over it, then back out
        let show = middle(p.show_all_rect());
        click(&mut p, show);
        assert!(p.recent_view);
        let rows = p.recent_rows();
        assert_eq!(p.hit(rows[0].1.x + 100.0, rows[0].1.cy()), Some(R_OPEN + rows[0].0 as i32));
        assert_eq!(p.row_buttons(0, rows[0].1).len(), 2, "no terminal installed here: no button for it");
        assert!(rows[0].2.is_some(), "the first row begins a day");
        let images = p.filter_rects;
        let _ = images;
        p.click(FILTER + 2, Button::Left, &mut cx);
        assert!(p.recent_indices().iter().all(|&i| recent_kind(&p.recent[i]) == 2) && !p.recent_indices().is_empty());
        type_in(&mut p, "a");
        assert!(p.escape() && p.recent_view, "Esc clears the search first");
        assert!(p.escape() && !p.recent_view, "then leaves the list");
        assert!(!p.escape(), "the next one closes the launcher");
    }

    #[test]
    fn a_long_row_of_tabs_scrolls_and_a_removed_recent_file_goes() {
        let mut p = StartPanel::with_data(demo::data("many", 3), Side::Bottom, 56.0);
        p.fit((1440.0, 900.0));
        let room = p.lay.tabs_row().w - 16.0;
        assert!(p.chips_w > room, "eleven tabs do not fit the row");
        assert_eq!(p.chip(0).unwrap().x, 280.0, "the row starts at its left end");
        assert!(!p.lay.tabs_row().contains(p.add_rect().cx(), 260.0), "the plus is off the row's end");
        assert_eq!(p.chip_at(p.add_rect().cx(), 260.0), None, "and takes no click there");
        for _ in 0..12 {
            p.wheel(720.0, 260.0, false);
        }
        assert_eq!(p.tabs_scroll, p.chips_w - room);
        assert_eq!(p.hit(p.add_rect().cx(), 260.0), Some(TAB_ADD), "scrolled to its end, the plus is there");
        // the cross on a row of the recent list takes the file off the list
        let mut cx = Cx::default();
        p.click(SHOW_ALL, Button::Left, &mut cx);
        let n = p.recent.len();
        let first = p.recent[0].name.clone();
        p.click(R_REMOVE, Button::Left, &mut cx);
        assert_eq!(p.recent.len(), n - 1);
        assert!(p.recent[0].name != first && p.toast.is_some());
    }

    #[test]
    fn a_popup_of_the_launcher_covers_the_screen_and_draws_every_state() {
        // SAFETY: COM for WIC on this test thread.
        unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED).ok().ok() };
        use crate::ui::panel::{Anchor, Popup};
        let mut g = Gfx::new(1.0).unwrap();
        let anchor = Anchor { side: Side::Bottom, button: (552, 852, 594, 894), bar: (0, 844, 1440, 900), screen: (1440, 900), origin: (0, 0) };
        assert_eq!(StartPanel::bar_room(&anchor, 1.0), 56.0);
        let mut grab = |_x, _y, w: i32, h: i32| Some(vec![0xff10_1010u32; (w * h) as usize]);
        for state in ["default", "tab", "picker", "newtab", "rename", "drag-tab", "drag-app", "welcome", "empty", "folder", "folder-new", "menu-app", "menu-folder", "menu-tab", "recent", "recent-img", "norecent", "kb", "many", "notabs", "toast"] {
            let panel = StartPanel::with_data(demo::data(state, 3), Side::Bottom, 56.0).in_state(state);
            let mut p = Popup::new(&mut g, Box::new(panel), anchor, 0, &mut grab);
            assert_eq!(p.rect(), (0, 0, 1440, 900), "{state}");
            let shown = p.frame(&mut g, 0);
            assert!(shown.busy && !shown.done, "{state}");
            let shown = p.frame(&mut g, 9000);
            assert!(shown.scrim.is_none() && !shown.busy, "{state}: nothing moves once it has settled");
        }
    }
}
