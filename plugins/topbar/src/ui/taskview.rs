//! Task view and the Alt+Tab switcher: the windows of the desktop as live pictures with their names under them.
//!
//! Task view is the whole screen: a scrim (`rgba(5,7,12,.5)`, the screen under it blurred 18 and saturated 1.2) with the
//! desktops in a row at the top (192 × 108 tiles, radius 12, 16 apart, the current one in an accent ring) and the windows
//! below: each flies from where it is to its place in the grid (`transform .5s`), a name and a close cross under and over it.
//! The windows are holes in the scrim: DWM shows each one live through its hole (see [`super::live`]). The switcher puts
//! the same cards in a glass box in the middle of the screen. Neither is shown by this file alone: the owner opens them.

use std::rc::Rc;

use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};
use winrust_common::style::pal;

use super::anim::{EASE, SNAP, SPRING};
use super::gfx::{Align, Canvas, Font, Gfx, Picture, Rect, Rgba};
use super::menu::{DIM, INK, MUTED, cap, cap_width};
use super::panel::{Along, Button, Content, Cx, Dir, Entry, Exit, Frame, Hole, Id, Look, Mods, Origin, Place, Pose, Scrim, Shadow};

/// A Windows icon the panel owns for as long as it lives.
pub struct OwnedIcon(pub HICON);

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        // SAFETY: the icon was created for this panel alone (CopyIcon / the shell's own copy).
        unsafe {
            let _ = DestroyIcon(self.0);
        }
    }
}

/// One window of the desktop.
pub struct WinCard {
    pub hwnd: isize,
    pub title: String,
    pub icon: Rc<OwnedIcon>,
    /// Its visible frame on the screen, device pixels.
    pub frame: (i32, i32, i32, i32),
    /// A minimized window has nothing to show live: its card has the icon.
    pub minimized: bool,
}

impl WinCard {
    fn size(&self) -> (f32, f32) {
        (((self.frame.2 - self.frame.0).max(1)) as f32, ((self.frame.3 - self.frame.1).max(1)) as f32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Window(isize),
    Close(isize),
    Desktop(usize),
    NewDesktop,
    /// A window card dropped on desktop `.1`'s tile (the bar's own desktops).
    MoveTo(isize, usize),
    /// A window card dropped on the "New desktop" tile: a new desktop, with the window on it.
    MoveToNew(isize),
    /// The cross on a desktop's tile (the bar's own desktops): it goes, its windows go to its neighbour.
    RemoveDesktop(usize),
    /// A desktop's tile dragged to another's place (the bar's own desktops).
    ReorderDesktop(usize, usize),
    /// "Choose background…" in a desktop tile's menu (the bar's own desktops).
    ChooseWallpaper(usize),
    /// "Use the main background" in it.
    MainWallpaper(usize),
    /// The switcher's scope button: this monitor's windows or all of them.
    Scope,
    /// The switcher's last card, the desktop: what the bar's "Show desktop" button does.
    ShowDesktop,
}

/// One virtual desktop.
pub struct Desk {
    pub name: String,
    pub current: bool,
    /// The wallpaper file behind its tile.
    pub wallpaper: String,
    /// The windows on it, back to front: the window (0 = none to show live) and its rectangle in fractions of the screen (left,
    /// top, width, height).
    pub wins: Vec<(isize, (f32, f32, f32, f32))>,
    /// The icons of those windows, in the same order (may be shorter): a window that is not shown live (one the bar hid for its
    /// own desktops has no live picture) is its rectangle with its app's icon in the middle.
    pub icons: Vec<Option<Rc<OwnedIcon>>>,
    /// It has a picture of its own (its menu offers the main background back).
    pub own_wall: bool,
}

/// A picture, and a picture going back to the main one: the rows of a desktop tile's menu.
pub const PICTURE: &str = "M4 5h16v14H4zM4 16l5-5 4 4 2-2 5 5M15.5 9.5h.01";
pub const MAIN_PICTURE: &str = "M4 5h16v14H4zM4 16l5-5 4 4 2-2 5 5M9 9h6";

/// "Choose background…", for the menus of a desktop's tile here and in Start.
#[must_use]
pub fn choose_label() -> &'static str {
    winrust_common::t!("Выбрать фон…", "Choose background…", ja: "背景を選ぶ…", pt: "Escolher plano de fundo…", zh: "选择背景…")
}

/// "Use the main background".
#[must_use]
pub fn main_label() -> &'static str {
    winrust_common::t!("Основной фон", "Use the main background", ja: "メインの背景を使う", pt: "Usar o plano de fundo principal", zh: "使用主背景")
}

/// Draws a window's miniature that is not live: a dark plate with a lighter title strip, and its app's icon when it has room.
pub fn draw_mini(c: &mut Canvas<'_>, m: Rect, radius: f32, strip: f32, icon: Option<&Rc<OwnedIcon>>) {
    c.fill(m.inset(-0.5), radius, Rgba::css(0, 0, 0, 0.5));
    c.fill(m, radius, Rgba::css(29, 30, 36, 1.0));
    c.clipped(Rect::new(m.x, m.y, m.w, strip.min(m.h)), |c| c.fill(m, radius, Rgba::css(38, 39, 47, 1.0)));
    if let Some(i) = icon {
        let k = 22.0f32.min(m.h - strip - 4.0).min(m.w - 6.0).floor(); // the design's 22 px, smaller in a small miniature
        if k >= 10.0 {
            c.hicon(i.0, Rect::new((m.cx() - k / 2.0).round(), (m.y + strip + (m.h - strip - k) / 2.0).round(), k, k), 1.0);
        }
    }
}

/// A window's miniature in a desktop's tile.
/// The part of a desktop's tile its windows are drawn in: the design keeps 8 px clear at the sides and the top of a 160 × 90 tile and
/// stops 12 px above its foot (over the bar's strip), so even a maximized window leaves the desktop's picture showing round it.
#[must_use]
pub fn inner(tile: Rect) -> Rect {
    let (x, top, bottom) = (tile.w * 8.0 / 160.0, tile.h * 8.0 / 90.0, tile.h * 12.0 / 90.0);
    Rect::new(tile.x + x, tile.y + top, tile.w - 2.0 * x, tile.h - top - bottom)
}

/// A window's miniature in a desktop's tile, from its rectangle in fractions of the screen.
#[must_use]
pub fn mini(tile: Rect, (x, y, w, h): (f32, f32, f32, f32)) -> Rect {
    let a = inner(tile);
    Rect::new((a.x + x * a.w).round(), (a.y + y * a.h).round(), (w * a.w).max(6.0).round(), (h * a.h).max(4.0).round())
}

// the ids of the controls by kind: a stride of 1000 per kind, so a thousand windows still never meet the next kind
const CLOSE_BASE: i32 = 1000;
const DESK_BASE: i32 = 2000;
const NEW_DESK: i32 = 3000;
const SCRIM: i32 = 4000;
const DESK_CLOSE: i32 = 5000;
const DESK_NAME: i32 = 6000;
/// The rows of a desktop tile's menu, and the rest of the screen while it is open (a click there closes it).
const MENU_ROW: i32 = 7000;
const MENU_OFF: i32 = 7100;
const MENU_W: f32 = 260.0;
/// The longest name a desktop takes.
const NAME_MAX: usize = 40;

const CROSS: &str = "M7 7l10 10M17 7L7 17";
const PLUS: &str = "M12 5v14M5 12h14";

/// `n` cells of `cw` × `ch` in rows that fit `aw` × `ah`: the rows are balanced, a short last row is centred, and the cells
/// shrink (down to a third) when there are too many. The cells from (0, 0), and the total width and height.
#[must_use]
pub fn grid(n: usize, aw: f32, ah: f32, cw: f32, ch: f32, gap: f32) -> (Vec<Rect>, f32, f32) {
    if n == 0 {
        return (Vec::new(), 0.0, 0.0);
    }
    let mut s = 1.0f32;
    let (w, h, rows, cols) = loop {
        let (w, h) = ((cw * s).floor(), (ch * s).floor());
        let fit = (((aw + gap) / (w + gap)).floor() as usize).max(1);
        let rows = n.div_ceil(fit);
        if rows as f32 * (h + gap) - gap <= ah || s < 0.35 {
            break (w, h, rows, n.div_ceil(rows));
        }
        s *= 0.9;
    };
    let (tw, th) = (cols as f32 * (w + gap) - gap, rows as f32 * (h + gap) - gap);
    let mut out = Vec::with_capacity(n);
    for r in 0..rows {
        let count = cols.min(n - r * cols);
        let x0 = ((tw - (count as f32 * (w + gap) - gap)) / 2.0).floor();
        for c in 0..count {
            out.push(Rect::new(x0 + c as f32 * (w + gap), r as f32 * (h + gap), w, h));
        }
    }
    (out, tw, th)
}

/// The largest rectangle of `src`'s shape that fits in `cell` (no more than `cap` times the size of `src`), in its middle.
pub(super) fn fit(src: (f32, f32), cell: Rect, cap: f32) -> Rect {
    let k = (cell.w / src.0).min(cell.h / src.1).min(cap);
    let (w, h) = ((src.0 * k).floor().max(1.0), (src.1 * k).floor().max(1.0));
    Rect::new((cell.cx() - w / 2.0).round(), (cell.cy() - h / 2.0).round(), w, h)
}

/// Pack windows at one scale into centred rows; bottom-align pictures so each row's labels share a baseline.
fn task_grid(sizes: &[(f32, f32)], area: Rect) -> Vec<Rect> {
    if sizes.is_empty() { return Vec::new(); }
    let gap = 40.0;
    let label = 34.0;
    let rows_at = |scale: f32| {
        let mut rows: Vec<(usize, usize, f32, f32)> = Vec::new();
        let (mut start, mut width, mut height) = (0, 0.0f32, 0.0f32);
        for (i, &(w, h)) in sizes.iter().enumerate() {
            let (w, h) = (w.max(1.0) * scale, h.max(1.0) * scale);
            if i > start && width + gap + w > area.w {
                rows.push((start, i, width, height));
                (start, width, height) = (i, 0.0, 0.0);
            }
            width += if i > start { gap + w } else { w };
            height = height.max(h);
        }
        rows.push((start, sizes.len(), width, height));
        rows
    };
    // Greedy wrapping changes at the width thresholds of contiguous runs. Examine each threshold so that a change in
    // row composition cannot fool a binary search over the total block height.
    let mut candidates = vec![0.5f32];
    for start in 0..sizes.len() {
        let mut width = 0.0;
        for (count, &(w, _)) in sizes[start..].iter().enumerate() {
            width += w.max(1.0);
            let s = (area.w - gap * count as f32) / width;
            if s > 0.0 && s < 0.5 {
                candidates.push(s);
                // Allow for rounding at a wrap boundary: the row just below it can be the largest feasible layout.
                candidates.push(s * (1.0 - 1e-6));
            }
        }
    }
    let mut best = 0.0f32;
    for upper in candidates {
        let rows = rows_at(upper);
        let overhead = rows.len() as f32 * label + (rows.len() - 1) as f32 * gap;
        let heights: f32 = rows.iter().map(|r| r.3 / upper).sum();
        let s = upper.min(((area.h - overhead) / heights).max(0.0));
        if s <= best { continue; }
        let actual = rows_at(s);
        let total = actual.iter().map(|r| r.3 + label).sum::<f32>() + (actual.len() - 1) as f32 * gap;
        if total <= area.h + 0.01 && actual.iter().all(|r| r.2 <= area.w + 0.01) { best = s; }
    }
    let rows = rows_at(best);
    let total_h = rows.iter().map(|r| r.3 + label).sum::<f32>() + (rows.len() - 1) as f32 * gap;
    let mut y = area.y + (area.h - total_h) / 2.0;
    let mut out = Vec::with_capacity(sizes.len());
    for (start, end, width, height) in rows {
        let mut x = area.x + (area.w - width) / 2.0;
        for &(w, h) in &sizes[start..end] {
            let (w, h) = (w.max(1.0) * best, h.max(1.0) * best);
            out.push(Rect::new(x, y + height - h, w, h));
            x += w + gap;
        }
        y += height + label + gap;
    }
    out
}

fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    let l = |x: f32, y: f32| x + (y - x) * t;
    Rect::new(l(a.x, b.x), l(a.y, b.y), l(a.w, b.w), l(a.h, b.h))
}

/// The cross a card has: `28 px` circle, `rgba(30,31,38,.95)`, a white ring at .12 and a shadow; red when pointed at.
fn draw_cross(c: &mut Canvas<'_>, at: Rect, hot: f32, opacity: f32) {
    c.faded(opacity, |c| {
        c.shadow(at, 14.0, 4.0, 12.0, Rgba::css(0, 0, 0, 0.5));
        c.fill(at, 14.0, Rgba::css(30, 31, 38, 0.95).mix(Rgba::css(229, 72, 77, 1.0), hot));
        c.ring(at, 14.0, 1.0, Rgba::white(0.12 * (1.0 - hot)));
        c.icon(CROSS, (at.cx(), at.cy()), 12.0, 2.6, INK, 0.0);
    });
}

/// The name of a window under its picture: its icon (20 px) and the title, centred on `cx`.
fn draw_label(c: &mut Canvas<'_>, card: &WinCard, cx: f32, y: f32, max_w: f32, font: Font) {
    let tw = c.measure(&card.title, font).ceil().min((max_w - 28.0).max(20.0));
    let w = 20.0 + 8.0 + tw;
    let x = cx - w / 2.0;
    c.hicon(card.icon.0, Rect::new(x, y, 20.0, 20.0), 1.0);
    c.text_fit(&card.title, Rect::new(x + 28.0, y, tw + 1.0, 20.0), font, INK, Align::Start);
}

/// A card that has no live picture: a plate with the icon.
fn draw_plate(c: &mut Canvas<'_>, card: &WinCard, r: Rect) {
    c.fill(r, 14.0, Rgba::css(29, 30, 36, 1.0));
    c.ring(r, 14.0, 1.0, Rgba::white(0.08));
    if let Some((picture, _, _)) = crate::snapshots::get(card.hwnd) {
        c.hicon_cover(picture.0, r, 14.0);
        c.forget_icon(picture.0);
    } else {
        let k = 48.0f32.min(r.w - 8.0).min(r.h - 8.0).max(16.0);
        c.hicon(card.icon.0, Rect::new(r.cx() - k / 2.0, r.cy() - k / 2.0, k, k), 1.0);
    }
}

/// Cuts the hole a live picture shows through; a hair of alpha keeps the pointer on the panel.
fn cut(c: &mut Canvas<'_>, r: Rect, radius: f32) {
    c.erase(r, radius);
    c.fill(r, radius, Rgba::new(0.0, 0.0, 0.0, 1.0 / 255.0));
}

// ---------------------------------------------------------------------------------------------------------------------
// Task view

pub struct TaskView {
    scale: f32,
    screen: (f32, f32),
    desks: Vec<Desk>,
    can_add: bool,
    cards: Vec<WinCard>,
    /// Where each window rests, DIPs.
    target: Vec<Rect>,
    from: Vec<Rect>,
    pick: Rc<dyn Fn(Pick)>,
    holes: Vec<Hole>,
    calm: bool,
    empty: String,
    /// The wallpapers of the tiles, loaded when the first frame is drawn.
    walls: Option<Vec<Option<Picture>>>,
    /// The desktops are the bar's own: a window card can be dropped on a tile, and a tile has a cross that deletes its desktop.
    movable: bool,
    /// The card held with the left button: which, where the press was and where the pointer is (DIPs), and whether it has moved
    /// far enough to be a drag.
    held: Option<Held>,
    /// The desktop tile held the same way (it can go to another tile's place).
    held_tile: Option<Held>,
    /// A desktop's name being typed: which desktop, the text, and whether all of it is selected (the first key replaces it).
    naming: Option<(usize, String, bool)>,
    rename: Option<Rc<dyn Fn(usize, String)>>,
    /// How far the row of desktops is scrolled sideways (a screen too narrow for all of them); None: as it opened, with the
    /// current desktop's tile in the middle.
    strip_scroll: Option<f32>,
    /// A right click on a tile opens its menu of pictures (the bar's own desktops).
    wall_menu: bool,
    /// That menu, open: the desktop and where the pointer was.
    menu: Option<(usize, (f32, f32))>,
}

#[derive(Clone, Copy)]
struct Held {
    /// The card (or the tile) held.
    card: usize,
    press: (f32, f32),
    at: (f32, f32),
    live: bool,
}

/// Where a dragged card is drawn: shrunk towards the pointer (it is on its way into a tile) and following it.
fn carried(r: Rect, press: (f32, f32), at: (f32, f32)) -> Rect {
    let k = (160.0 / r.w.max(1.0)).min(110.0 / r.h.max(1.0)).min(1.0);
    let (fx, fy) = ((press.0 - r.x) / r.w.max(1.0), (press.1 - r.y) / r.h.max(1.0));
    let (w, h) = (r.w * k, r.h * k);
    Rect::new((at.0 - fx * w).round(), (at.1 - fy * h).round(), w.round(), h.round())
}

impl TaskView {
    /// `screen` in device pixels. `calm`: it appears at once (laid out again after a window was closed).
    #[must_use]
    pub fn new(scale: f32, screen: (i32, i32), desks: Vec<Desk>, can_add: bool, cards: Vec<WinCard>, calm: bool, pick: impl Fn(Pick) + 'static) -> Self {
        let screen = (screen.0 as f32 / scale, screen.1 as f32 / scale);
        let (aw, top, bottom) = (screen.0 - 160.0, 190.0, screen.1 - 150.0);
        let sizes: Vec<(f32, f32)> = cards.iter().map(|c| { let s = c.size(); (s.0 / scale, s.1 / scale) }).collect();
        let target = task_grid(&sizes, Rect::new(80.0, top, aw.max(1.0), (bottom - top).max(1.0)));
        let from = cards
            .iter()
            .map(|c| Rect::new(c.frame.0 as f32 / scale, c.frame.1 as f32 / scale, (c.frame.2 - c.frame.0) as f32 / scale, (c.frame.3 - c.frame.1) as f32 / scale))
            .collect();
        let name = desks.iter().find(|d| d.current).map_or("", |d| d.name.as_str());
        let empty = winrust_common::tf!("Нет окон на {}", "No windows on {}", ja: "{} にウィンドウはありません", pt: "Nenhuma janela em {}", zh: "{} 上没有窗口", name);
        Self { scale, screen, desks, can_add, cards, target, from, pick: Rc::new(pick), holes: Vec::new(), calm, empty, walls: None, movable: false, held: None, held_tile: None, naming: None, rename: None, strip_scroll: None, wall_menu: false, menu: None }
    }

    /// A right click on a tile offers to choose its desktop's picture (the bar's own desktops, which can have one each).
    #[must_use]
    pub fn wallpapers(mut self, on: bool) -> Self {
        self.wall_menu = on;
        self
    }

    /// A picture of desktop `i`'s tile with its menu open (the renders).
    #[must_use]
    pub fn menu_open(mut self, i: usize) -> Self {
        if let Some(r) = self.strip().1.get(i).copied() {
            (self.wall_menu, self.menu) = (true, Some((i, (r.x + 24.0, r.y + r.h - 16.0))));
        }
        self
    }

    /// The rows of the open menu: its icon, its label and what it picks.
    fn menu_rows(&self) -> Vec<(&'static str, &'static str, Pick)> {
        let Some((i, _)) = self.menu else { return Vec::new() };
        let mut v = vec![(PICTURE, choose_label(), Pick::ChooseWallpaper(i))];
        if self.desks.get(i).is_some_and(|d| d.own_wall) {
            v.push((MAIN_PICTURE, main_label(), Pick::MainWallpaper(i)));
        }
        v
    }

    /// The open menu's box, kept on the screen.
    fn menu_box(&self) -> Option<Rect> {
        let (_, at) = self.menu?;
        let h = 12.0 + self.menu_rows().len() as f32 * 38.0;
        Some(Rect::new(at.0.min(self.screen.0 - MENU_W - 8.0).max(8.0).round(), at.1.min(self.screen.1 - h - 8.0).max(8.0).round(), MENU_W, h))
    }

    fn menu_row(&self, k: usize) -> Option<Rect> {
        self.menu_box().map(|b| Rect::new(b.x + 6.0, b.y + 6.0 + k as f32 * 38.0, b.w - 12.0, 38.0))
    }

    /// The name under a tile can be clicked and typed (the bar's own desktops); `f` gets the desktop and its new name.
    #[must_use]
    pub fn on_rename(mut self, f: impl Fn(usize, String) + 'static) -> Self {
        self.rename = Some(Rc::new(f));
        self
    }

    /// Where the name under tile `r` is.
    fn name_at(r: Rect) -> Rect {
        Rect::new(r.x, 40.0 + 108.0 + 6.0, r.w, 19.0)
    }

    /// The name being typed is kept.
    fn commit_name(&mut self, cx: &mut Cx) {
        let Some((i, name, _)) = self.naming.take() else { return };
        if let Some(f) = self.rename.clone() {
            cx.run(move || f(i, name));
        }
    }

    /// The tile a dragged tile would take the place of.
    fn tile_drop(&self) -> Option<(usize, usize)> {
        let h = self.held_tile.filter(|h| h.live)?;
        let (_, tiles, _) = self.strip();
        let to = tiles.iter().position(|r| (r.x - 8.0..r.x + r.w + 8.0).contains(&h.at.0))?;
        Some((h.card, to))
    }

    /// The desktops are the bar's own: windows can be dragged onto them and a desktop can be deleted from its tile.
    #[must_use]
    pub fn movable(mut self, on: bool) -> Self {
        self.movable = on;
        self
    }

    /// A picture of window card `card` carried onto tile `tile` (`desks.len()`: "New desktop"), for the renders.
    #[must_use]
    pub fn carrying(mut self, card: usize, tile: usize) -> Self {
        let (_, tiles, add) = self.strip();
        let over = tiles.get(tile).copied().or(add.filter(|_| tile == self.desks.len()));
        if let (Some(r), Some(t)) = (over, self.target.get(card)) {
            self.held = Some(Held { card, press: (t.cx(), t.cy()), at: (r.cx(), r.cy() + 24.0), live: true });
        }
        self
    }

    /// The cross on tile `r` (only with more than one desktop).
    fn tile_cross(r: Rect) -> Rect {
        Rect::new(r.x + r.w - 26.0, r.y + 6.0, 20.0, 20.0)
    }

    /// The tile (or the "New desktop" one: `desks.len()`) under a point.
    fn tile_at(&self, x: f32, y: f32) -> Option<usize> {
        let (_, tiles, add) = self.strip();
        if !self.strip_row().inset(-8.0).contains(x, y) {
            return None;
        }
        tiles.iter().position(|r| r.inset(-8.0).contains(x, y)).or_else(|| add.filter(|r| r.inset(-8.0).contains(x, y)).map(|_| self.desks.len()))
    }

    /// The card being dragged and the tile under it, if the press has become a drag.
    fn dragging(&self) -> Option<(usize, Option<usize>)> {
        self.held.filter(|h| h.live).map(|h| (h.card, self.tile_at(h.at.0, h.at.1)))
    }

    /// Left edge of the row of tiles, the tiles and the "new desktop" one.
    /// The width of the row of tiles with the "new desktop" one.
    fn strip_w(&self) -> f32 {
        let n = self.desks.len() as f32;
        n * 192.0 + (n - 1.0).max(0.0) * 16.0 + if self.can_add { 16.0 + 108.0 } else { 0.0 }
    }

    /// The part of the screen the row may take (40 from each side), with the names under the tiles.
    fn strip_row(&self) -> Rect {
        Rect::new(40.0, 28.0, self.screen.0 - 80.0, 108.0 + 40.0)
    }

    /// How far the row is scrolled: 0 while it fits; when it does not, as the wheel left it, or at first with the current
    /// desktop's tile in the middle (as far as the ends allow).
    fn strip_offset(&self) -> f32 {
        let room = self.strip_row().w;
        let over = (self.strip_w() - room).max(0.0);
        if over == 0.0 {
            return 0.0;
        }
        let cur = self.desks.iter().position(|d| d.current).unwrap_or(0) as f32;
        self.strip_scroll.unwrap_or(cur * 208.0 + 96.0 - room / 2.0).clamp(0.0, over).round()
    }

    /// The tile is wholly inside the row: only then are its windows live pictures (a hole cut past the row's end would show).
    fn tile_whole(&self, r: Rect) -> bool {
        let row = self.strip_row();
        r.x >= row.x && r.x + r.w <= row.x + row.w
    }

    fn strip(&self) -> (f32, Vec<Rect>, Option<Rect>) {
        let n = self.desks.len() as f32;
        let (total, row) = (self.strip_w(), self.strip_row());
        let x0 = if total <= row.w { ((self.screen.0 - total) / 2.0).floor() } else { row.x - self.strip_offset() };
        let tiles = (0..self.desks.len()).map(|i| Rect::new(x0 + i as f32 * 208.0, 40.0, 192.0, 108.0)).collect();
        (x0, tiles, self.can_add.then(|| Rect::new(x0 + n * 208.0, 40.0, 108.0, 108.0)))
    }

    fn close_at(&self, i: usize) -> Rect {
        let t = self.target[i];
        Rect::new(t.x + t.w - 20.0, t.y - 8.0, 28.0, 28.0)
    }

    fn draw_tile(&self, c: &mut Canvas<'_>, f: &mut Frame<'_>, i: usize, r: Rect, accent: Rgba) {
        let d = &self.desks[i];
        let over = self.dragging().is_some_and(|(_, t)| t == Some(i)) || self.tile_drop().is_some_and(|(from, to)| to == i && from != i);
        let cross_hot = f.hover(DESK_CLOSE + i as i32, 160, EASE);
        let hot = f.hover(DESK_BASE + i as i32, 200, SPRING).max(cross_hot).max(f32::from(u8::from(over)));
        let r = r.shift(0.0, -2.0 * hot);
        if over {
            c.shadow(r, 12.0, 8.0, 24.0, Rgba::css(0, 0, 0, 0.45));
            c.ring(r.inset(-3.0), 15.0, 3.0, accent);
        } else if d.current {
            c.shadow(r, 12.0, 8.0, 24.0, Rgba::css(0, 0, 0, 0.45));
            c.ring(r.inset(-2.0), 14.0, 2.0, accent);
        } else {
            c.shadow(r, 12.0, 8.0, 24.0, Rgba::css(0, 0, 0, 0.35));
            c.ring(r.inset(-1.0), 13.0, 1.0, Rgba::white(0.12));
        }
        c.fill(r, 12.0, Rgba::css(11, 13, 20, 1.0));
        if let Some(Some(p)) = self.walls.as_ref().and_then(|w| w.get(i)) {
            c.picture_cover(p, r, 12.0, 1.0);
        }
        let live = d.current && self.tile_whole(r);
        c.clipped(r, |c| {
            // the current desktop's windows are live pictures (cut in `draw`); the others' are drawn like the mockup's
            for (k, &(_, m)) in d.wins.iter().enumerate().filter(|(_, w)| !(live && w.0 != 0)) {
                let m = mini(r, m);
                draw_mini(c, m, 3.0, (m.h * 0.12).clamp(2.0, 8.0), d.icons.get(k).and_then(Option::as_ref));
            }
        });
        c.clipped(Rect::new(r.x, r.y + r.h - 7.0, r.w, 7.0), |c| c.fill(r, 12.0, Rgba::css(20, 21, 27, 0.9)));
        let ink = if d.current { INK } else { DIM };
        match self.naming.as_ref().filter(|n| n.0 == i) {
            Some((_, name, all)) => {
                // the name's field: the text centred, all of it marked until the first key, the caret after it
                let field = Self::name_at(r).inset(-2.0);
                c.fill(field, 6.0, Rgba::white(0.08));
                c.ring(field, 6.0, 1.0, accent);
                let font = Font::new(12.0, 500);
                let w = c.measure(name, font).min(field.w - 12.0);
                let x = (field.cx() - w / 2.0).round();
                if *all && !name.is_empty() {
                    c.fill(Rect::new(x - 1.0, field.y + 3.0, w + 2.0, field.h - 6.0), 2.0, accent.alpha(0.45));
                }
                c.text_fit(name, Rect::new(x, field.y, w + 1.0, field.h), font, INK, Align::Start);
                if (f.now / 530).is_multiple_of(2) {
                    c.fill(Rect::new(x + w + 1.0, field.y + 3.0, 1.0, field.h - 6.0), 0.0, accent.accent_text());
                }
            }
            None => {
                let named = self.rename.is_some() && f.hover(DESK_NAME + i as i32, 140, EASE) > 0.0;
                c.text_fit(&d.name, Rect::new(r.x, 40.0 + 108.0 + 8.0, r.w, 15.0), Font::new(12.0, 500), if named { INK } else { ink }, Align::Center);
            }
        }
        // the bar's own desktops can be deleted from their tile: a cross over its corner while the pointer is on it
        if self.movable && self.desks.len() > 1 && self.held.is_none() && self.held_tile.is_none() {
            let x = Self::tile_cross(r);
            c.faded(hot, |c| {
                c.fill(x, 10.0, Rgba::css(30, 31, 38, 0.95).mix(Rgba::css(229, 72, 77, 1.0), cross_hot));
                c.ring(x, 10.0, 1.0, Rgba::white(0.12 * (1.0 - cross_hot)));
                c.icon(CROSS, (x.cx(), x.cy()), 9.0, 2.4, INK, 0.0);
            });
        }
    }
}

impl Content for TaskView {
    fn id(&self) -> Id {
        Id::Task
    }

    fn look(&self) -> Look {
        Look {
            radius: 0.0,
            tint: Rgba::css(5, 7, 12, 0.5),
            blur: 18.0,
            saturate: 1.2,
            ring_out: Rgba::TRANSPARENT,
            ring_in: Rgba::TRANSPARENT,
            top_light: Rgba::TRANSPARENT,
            shadow: Shadow { dy: 0.0, blur: 0.0, color: Rgba::TRANSPARENT },
            scrim: None,
        }
    }

    fn entry(&self) -> Entry {
        // `tvIn`: opacity .35 s, `cubic-bezier(.22,1,.36,1)`
        let dur = if self.calm { 0 } else { 350 };
        Entry { from: Pose { opacity: 0.0, dx: 0.0, dy: 0.0, k: 1.0, clip: None }, dur, ease: SPRING, origin: Origin::Frac(0.5, 0.5) }
    }

    fn exit(&self) -> Exit {
        // `tvOut`: opacity .3 s ease
        Exit { to: Pose { opacity: 0.0, dx: 0.0, dy: 0.0, k: 1.0, clip: None }, dur: 300, ease: EASE, origin: Origin::Frac(0.5, 0.5) }
    }

    fn place(&self) -> Place {
        Place { along: Along::Fill, gap: 0.0 }
    }

    fn size(&mut self, _g: &mut Gfx) -> (f32, f32) {
        self.screen
    }

    fn settle(&self) -> u32 {
        900
    }

    fn holes(&self) -> Vec<Hole> {
        self.holes.clone()
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let accent = Rgba::colorref(pal().accent);
        let _ = self.scale;
        // how far the windows have flown from where they were to their places (`.5s` spring); back again on the way out
        let arrive = if self.calm { 1.0 } else { f.rise(0, 500, SPRING, 0.0, 1.0).opacity };
        let back = if f.leaving > 0 { 1.0 - SPRING.ease((f.leaving as f32 / 300.0).min(1.0)) } else { 1.0 };
        let p = arrive * back;
        // `.tvIn .tvs`: .45 s spring after .08 s, from 12 px above
        let strip = if self.calm { f.rise(0, 0, SPRING, 0.0, 1.0) } else { f.rise(80, 450, SPRING, -12.0, 1.0) };
        let cross = if self.calm { 1.0 } else { f.rise(300, 300, EASE, 0.0, 1.0).opacity };
        self.holes.clear();

        if self.walls.is_none() {
            let walls = self.desks.iter().map(|d| c.image(&d.wallpaper, 192.0, 108.0)).collect();
            self.walls = Some(walls);
        }
        let (_, tiles, add) = self.strip();
        let row = self.strip_row();
        c.faded(strip.opacity, |c| {
            // a row wider than the screen is cut at its ends (and scrolls with the wheel)
            c.clipped(Rect::new(row.x - 4.0, 0.0, row.w + 8.0, row.y + row.h + 12.0), |c| c.transformed(self.screen.0 / 2.0, 40.0, 1.0, 0.0, strip.dy, |c| {
                let lifted = self.held_tile.filter(|h| h.live);
                for (i, r) in tiles.iter().enumerate().filter(|(i, _)| lifted.is_none_or(|h| h.card != *i)) {
                    self.draw_tile(c, f, i, *r, accent);
                }
                // a tile on its way to another's place: over the others, under the pointer
                if let Some(h) = lifted {
                    self.draw_tile(c, f, h.card, tiles[h.card].shift(h.at.0 - h.press.0, (h.at.1 - h.press.1) * 0.3), accent);
                }
                if let Some(r) = add {
                    let over = self.dragging().is_some_and(|(_, t)| t == Some(self.desks.len()));
                    let hot = f.hover(NEW_DESK, 200, SPRING).max(f32::from(u8::from(over)));
                    let r = r.shift(0.0, -2.0 * hot);
                    c.fill(r, 12.0, Rgba::white(if over { 0.1 } else { 0.06 }));
                    c.ring(r, 12.0, if over { 2.0 } else { 1.0 }, if over { accent } else { Rgba::white(0.1) });
                    c.icon(PLUS, (r.cx(), r.cy()), 22.0, 2.0, DIM, 0.0);
                    let label = winrust_common::t!("Новый рабочий стол", "New desktop", ja: "新しいデスクトップ", pt: "Nova área de trabalho", zh: "新建桌面");
                    c.text_fit(label, Rect::new(r.x - 20.0, 40.0 + 108.0 + 8.0, r.w + 40.0, 15.0), Font::new(12.0, 500), DIM, Align::Center);
                }
            }));
        });
        // the current desktop's windows show live in its tile, back to front (the later thumbnail is drawn on top), cut out of
        // the tile's round corners and kept under its bottom edge; outside the strip's fade, which a cut could not go through
        for (i, t) in tiles.iter().enumerate().filter(|(i, _)| self.desks[*i].current) {
            let lift = self.held_tile.filter(|h| h.live && h.card == i).map_or((0.0, 0.0), |h| (h.at.0 - h.press.0, (h.at.1 - h.press.1) * 0.3));
            let t = t.shift(lift.0, lift.1 + strip.dy - 2.0 * f.hover(DESK_BASE + i as i32, 200, SPRING));
            if !self.tile_whole(t) {
                continue; // drawn like the other desktops' tiles (draw_tile)
            }
            for &(win, m) in self.desks[i].wins.iter().filter(|w| w.0 != 0) {
                let m = mini(t, m);
                c.clipped(Rect::new(t.x, t.y, t.w, t.h - 7.0), |c| c.erase_within(m, 3.0, t, 12.0, Rgba::new(0.0, 0.0, 0.0, 1.0 / 255.0)));
                self.holes.push(Hole { win, rect: m, opacity: strip.opacity });
            }
        }

        if self.cards.is_empty() {
            c.faded(strip.opacity, |c| c.text_fit(&self.empty, Rect::new(0.0, 430.0 - 10.0, self.screen.0, 20.0), Font::new(15.0, 400), DIM, Align::Center));
        }

        let held = self.held.filter(|h| h.live);
        for (i, (card, &to)) in self.cards.iter().zip(&self.target).enumerate() {
            if let Some(h) = held.filter(|h| h.card == i) {
                // the card on its way to a tile: under the pointer, smaller, its place left empty
                c.ring(to, 14.0, 1.0, Rgba::white(0.12));
                let r = carried(to, h.press, h.at);
                c.shadow(r, 14.0, 12.0, 30.0, Rgba::css(0, 0, 0, 0.55));
                if card.minimized {
                    draw_plate(c, card, r);
                } else {
                    cut(c, r, 10.0);
                    self.holes.push(Hole { win: card.hwnd, rect: r, opacity: 1.0 });
                }
                c.ring(r, 10.0, 2.0, accent);
                continue;
            }
            let r = if card.minimized { to } else { lerp_rect(self.from[i], to, p) };
            let hot = f.hover(i as i32, 200, EASE);
            if card.minimized {
                c.faded(strip.opacity, |c| draw_plate(c, card, to));
            } else {
                cut(c, r, 14.0);
                self.holes.push(Hole { win: card.hwnd, rect: r, opacity: 1.0 });
            }
            // `.tvhit:hover { box-shadow: inset 0 0 0 6px accent }`
            c.ring(r, 14.0, 6.0, accent.alpha(hot));
            let label = strip.opacity;
            c.faded(label, |c| {
                c.transformed(to.cx(), to.y + to.h, 1.0, 0.0, strip.dy, |c| draw_label(c, card, to.cx(), to.y + to.h + 14.0, to.w.max(160.0), Font::new(13.0, 500)));
            });
            draw_cross(c, Rect::new(r.x + r.w - 20.0, r.y - 8.0, 28.0, 28.0), f.hover(CLOSE_BASE + i as i32, 160, EASE), cross * (0.9 + 0.1 * f.hover(CLOSE_BASE + i as i32, 160, EASE)));
        }
    }

    fn overlay(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        // a desktop tile's menu, over everything
        let Some(b) = self.menu_box() else { return };
        c.shadow(b, 14.0, 20.0, 50.0, Rgba::css(0, 0, 0, 0.5));
        c.ring(b.inset(-1.0), 15.0, 1.0, Rgba::css(0, 0, 0, 0.5));
        c.fill(b, 14.0, Rgba::css(16, 17, 24, 0.96));
        c.ring(b, 14.0, 1.0, Rgba::white(0.1));
        for (k, (icon, label, _)) in self.menu_rows().into_iter().enumerate() {
            let Some(r) = self.menu_row(k) else { continue };
            let hot = f.hover(MENU_ROW + k as i32, 120, EASE);
            c.fill(r, 9.0, Rgba::white(0.09 * hot));
            c.icon(icon, (r.x + 10.0 + 8.0, r.cy()), 16.0, 1.9, MUTED, 0.0);
            c.text_fit(label, Rect::new(r.x + 36.0, r.y, r.w - 46.0, r.h), Font::new(13.0, 400), INK, Align::Start);
        }
    }

    fn hit(&self, x: f32, y: f32) -> Option<i32> {
        if self.menu.is_some() {
            return Some((0..self.menu_rows().len()).find(|&k| self.menu_row(k).is_some_and(|r| r.contains(x, y))).map_or(MENU_OFF, |k| MENU_ROW + k as i32));
        }
        for i in 0..self.cards.len() {
            if self.close_at(i).contains(x, y) {
                return Some(CLOSE_BASE + i as i32);
            }
        }
        if let Some(i) = self.target.iter().position(|r| r.contains(x, y)) {
            return Some(i as i32);
        }
        let (_, tiles, add) = self.strip();
        let in_row = self.strip_row().contains(x, y);
        let tiles: Vec<Rect> = if in_row { tiles } else { Vec::new() };
        let add = add.filter(|_| in_row);
        if self.movable && self.desks.len() > 1 && let Some(i) = tiles.iter().position(|r| Self::tile_cross(*r).contains(x, y)) {
            return Some(DESK_CLOSE + i as i32);
        }
        if let Some(i) = tiles.iter().position(|r| r.contains(x, y)) {
            return Some(DESK_BASE + i as i32);
        }
        if self.rename.is_some() && let Some(i) = tiles.iter().position(|r| Self::name_at(*r).contains(x, y)) {
            return Some(DESK_NAME + i as i32);
        }
        if add.is_some_and(|r| r.contains(x, y)) {
            return Some(NEW_DESK);
        }
        Some(SCRIM)
    }

    fn click(&mut self, id: i32, b: Button, cx: &mut Cx) {
        let pick = Rc::clone(&self.pick);
        if self.naming.as_ref().is_some_and(|n| id != DESK_NAME + n.0 as i32) {
            return self.commit_name(cx); // a click away from the field keeps what was typed
        }
        // with a tile's menu open a click chooses from it, or only closes it
        if self.menu.is_some() {
            let chosen = (MENU_ROW..MENU_OFF).contains(&id).then(|| self.menu_rows().get((id - MENU_ROW) as usize).map(|r| r.2)).flatten();
            self.menu = None;
            if let Some(p) = chosen {
                cx.close_then(move || pick(p));
            }
            return;
        }
        if b == Button::Right && self.wall_menu && (DESK_BASE..NEW_DESK).contains(&id) {
            let r = self.strip().1.get((id - DESK_BASE) as usize).copied().unwrap_or_default();
            self.menu = Some(((id - DESK_BASE) as usize, cx.pointer.unwrap_or((r.cx(), r.cy()))));
            return;
        }
        match id {
            SCRIM => cx.close(),
            DESK_NAME.. => {
                let i = (id - DESK_NAME) as usize;
                if self.naming.is_none() && let Some(d) = self.desks.get(i) {
                    self.naming = Some((i, d.name.clone(), true));
                }
            }
            DESK_CLOSE.. => {
                let i = (id - DESK_CLOSE) as usize;
                cx.run(move || pick(Pick::RemoveDesktop(i)));
            }
            NEW_DESK => cx.close_then(move || pick(Pick::NewDesktop)),
            DESK_BASE..NEW_DESK => {
                let i = (id - DESK_BASE) as usize;
                if self.desks.get(i).is_some_and(|d| d.current) {
                    cx.close();
                } else {
                    cx.close_then(move || pick(Pick::Desktop(i)));
                }
            }
            CLOSE_BASE..DESK_BASE => {
                let Some(w) = self.cards.get((id - CLOSE_BASE) as usize).map(|c| c.hwnd) else { return };
                cx.run(move || pick(Pick::Close(w)));
            }
            _ => {
                let Some(w) = self.cards.get(id as usize).map(|c| c.hwnd) else { return };
                if b == Button::Middle {
                    cx.run(move || pick(Pick::Close(w)));
                } else {
                    cx.close_then(move || pick(Pick::Window(w)));
                }
            }
        }
    }

    /// A card is not clicked when the button goes down on it while windows can move between desktops: it may be on its way to
    /// a tile.
    fn grab(&mut self, id: i32, x: f32, y: f32) -> bool {
        if !self.movable || self.naming.is_some() || self.menu.is_some() {
            return false;
        }
        let held = Some(Held { card: 0, press: (x, y), at: (x, y), live: false });
        if (0..CLOSE_BASE).contains(&id) && (id as usize) < self.cards.len() {
            self.held = held.map(|h| Held { card: id as usize, ..h });
            return true;
        }
        if (DESK_BASE..NEW_DESK).contains(&id) && self.desks.len() > 1 {
            self.held_tile = held.map(|h| Held { card: (id - DESK_BASE) as usize, ..h });
            return true;
        }
        false
    }

    fn drag(&mut self, _id: i32, x: f32, y: f32) {
        for h in [&mut self.held, &mut self.held_tile].into_iter().flatten() {
            h.at = (x, y);
            h.live |= (x - h.press.0).hypot(y - h.press.1) > 6.0;
        }
    }

    /// The card comes down: on a tile it goes to that desktop (on "New desktop", to a new one), elsewhere it goes back to its
    /// place; a press that never moved is a click, which brings the window.
    fn released(&mut self, _id: i32, cx: &mut Cx) {
        let drop = self.tile_drop();
        if let Some(t) = self.held_tile.take() {
            // a tile let go where it was taken is a click on it; elsewhere it takes the place it was carried to
            let pick = Rc::clone(&self.pick);
            match drop {
                _ if !t.live => self.click(DESK_BASE + t.card as i32, Button::Left, cx),
                Some((from, to)) if from != to => cx.run(move || pick(Pick::ReorderDesktop(from, to))),
                _ => {}
            }
            return;
        }
        let Some(h) = self.held.take() else { return };
        let Some(w) = self.cards.get(h.card).map(|c| c.hwnd) else { return };
        let pick = Rc::clone(&self.pick);
        if !h.live {
            return cx.close_then(move || pick(Pick::Window(w)));
        }
        match self.tile_at(h.at.0, h.at.1) {
            Some(i) if i == self.desks.len() => cx.run(move || pick(Pick::MoveToNew(w))),
            Some(i) if !self.desks[i].current => cx.run(move || pick(Pick::MoveTo(w, i))),
            _ => {}
        }
    }

    fn typing(&self) -> bool {
        self.naming.is_some()
    }

    /// The wheel over a row of more desktops than the screen is wide for scrolls it sideways.
    fn wheel(&mut self, x: f32, y: f32, up: bool) {
        let over = self.strip_w() - self.strip_row().w;
        if over > 0.0 && self.strip_row().contains(x, y) {
            self.strip_scroll = Some((self.strip_offset() + if up { -160.0 } else { 160.0 }).clamp(0.0, over));
        }
    }

    fn text(&mut self, ch: char, _cx: &mut Cx) {
        if let Some((_, name, all)) = &mut self.naming {
            super::start_panel::edit_text(name, all, ch, NAME_MAX);
        }
    }

    /// Esc leaves the name's field as it was, or closes a tile's menu; without either it closes Task view.
    fn escape(&mut self) -> bool {
        self.naming.take().is_some() || self.menu.take().is_some()
    }

    fn enter(&mut self, hover: Option<i32>, _mods: Mods, cx: &mut Cx) {
        if self.naming.is_some() {
            return self.commit_name(cx);
        }
        if let Some(id) = hover {
            self.click(id, Button::Left, cx);
        }
    }

    /// The caret blinks while a name is typed.
    fn pulse(&self) -> u32 {
        if self.naming.is_some() { 106 } else { 0 }
    }

    fn nav(&self, from: Option<i32>, dir: Dir) -> Option<i32> {
        let n = self.cards.len() as i32;
        let cur = from.filter(|f| *f < CLOSE_BASE);
        let i = match (cur, dir) {
            (_, Dir::First) | (None, Dir::Down | Dir::Right) => 0,
            (_, Dir::Last) | (None, Dir::Up | Dir::Left) => n - 1,
            (Some(i), Dir::Up | Dir::Left) => i - 1,
            (Some(i), Dir::Down | Dir::Right) => i + 1,
        };
        (n > 0).then(|| i.clamp(0, n - 1))
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// the switcher

/// What the switcher asks its owner: which card is selected now (the keyboard moves it), and "the pointer is on card `i`".
pub struct Switch {
    pub selected: fn() -> usize,
    pub point: fn(usize),
    pub pick: fn(Pick),
    /// The switcher takes the keyboard focus when it opens: a game that confines the pointer lets it go only then (#194).
    pub focus: fn() -> bool,
}

const SCOPE: i32 = 500;
/// `.atp`: the padding (14 14 10), the gap of the cards, `max-width: 1380px`, and the widest card.
const SW_PAD: f32 = 14.0;
const SW_PAD_BOTTOM: f32 = 10.0;
const SW_GAP: f32 = 6.0;
const SW_MAX: f32 = 1380.0;
const SW_CARD: f32 = 228.0;
/// The mockup keeps every card in one row; below this width the cards wrap into more rows instead of shrinking away.
const SW_CARD_MIN: f32 = 140.0;
const SW_BAR: f32 = 26.0;
const MONITOR: &str = "M3 5h18v11H3zM8 20h8M12 16v4";
const MONITORS: &str = "M2 6h12v9H2zM5 19h6M8 15v4M16 9h6v8h-6";
/// `#15161b`, what stands behind a picture.
const THUMB: Rgba = Rgba::css(21, 22, 27, 1.0);
const SUB: Rgba = Rgba::css(201, 205, 216, 1.0);

/// The switcher's last card: the desktop itself, so that a quick Alt+Tab from a lone window goes to the desktop and back.
pub struct DeskCard {
    /// The picture the card shows: the current desktop's wallpaper (its small copy once the bar has made one); empty for none.
    pub wallpaper: String,
}

/// The desktop's glyph, the same monitor the Win+X menu's "Desktop" row draws.
const DESKTOP: &str = "M3 5h18v12H3zM8 21h8M12 17v4";

/// "Desktop", the name of the switcher's last card (the Win+X menu's word for it).
fn desktop_label() -> &'static str {
    t!("Рабочий стол", "Desktop", ja: "デスクトップ", pt: "Área de trabalho", zh: "桌面")
}

pub struct Switcher {
    scale: f32,
    /// The monitor it opens on (left, top, right, bottom), device pixels.
    mon: (i32, i32, i32, i32),
    /// The list holds this monitor's windows only (the label says so, and the button flips it).
    per_monitor: bool,
    cards: Vec<WinCard>,
    /// The desktop's card after the windows' (its index is `cards.len()`), when the owner offers it.
    desk: Option<DeskCard>,
    /// Its wallpaper, decoded when the first frame is drawn (`Some(None)`: there is none, or it cannot be read).
    desk_pic: Option<Option<Picture>>,
    lay: SwLayout,
    sw: Switch,
    holes: Vec<Hole>,
}

#[derive(Default)]
struct SwLayout {
    size: (f32, f32),
    at: (i32, i32),
    cells: Vec<Rect>,
    scope: Rect,
    /// Where the hints end.
    hints_right: f32,
    bar_y: f32,
}

/// The keys the bar under the cards names, with what each does.
fn hints() -> [(&'static str, &'static str); 4] {
    [
        ("Tab", t!("вперёд", "next", ja: "次へ", pt: "seguinte", zh: "下一个")),
        ("Shift", t!("назад", "back", ja: "戻る", pt: "voltar", zh: "上一个")),
        ("Q", t!("закрыть", "close", ja: "閉じる", pt: "fechar", zh: "关闭")),
        ("Esc", t!("отмена", "cancel", ja: "キャンセル", pt: "cancelar", zh: "取消")),
    ]
}

/// "This monitor · 3 windows" (the scope of the list and how many windows are in it).
fn scope_label(per_monitor: bool, n: usize) -> String {
    let what = if per_monitor {
        t!("Этот монитор", "This monitor", ja: "このモニター", pt: "Este monitor", zh: "此显示器")
    } else {
        t!("Все мониторы", "All monitors", ja: "すべてのモニター", pt: "Todos os monitores", zh: "所有显示器")
    };
    let windows = match winrust_common::lang!() {
        winrust_common::Lang::Ru => format!("{n} {}", if n % 10 == 1 && n % 100 != 11 { "окно" } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) { "окна" } else { "окон" }),
        winrust_common::Lang::Ja => format!("{n} ウィンドウ"),
        winrust_common::Lang::Pt => format!("{n} {}", if n == 1 { "janela" } else { "janelas" }),
        winrust_common::Lang::Zh => format!("{n} 个窗口"),
        winrust_common::Lang::En => format!("{n} {}", if n == 1 { "window" } else { "windows" }),
    };
    format!("{what} \u{b7} {windows}")
}

impl Switcher {
    /// `screen` (left, top, right, bottom) is the monitor it opens on, in device pixels. `per_monitor`: the cards are that
    /// monitor's windows only.
    #[must_use]
    pub fn new(scale: f32, screen: (i32, i32, i32, i32), cards: Vec<WinCard>, per_monitor: bool, sw: Switch) -> Self {
        Self { scale, mon: screen, per_monitor, cards, desk: None, desk_pic: None, lay: SwLayout::default(), sw, holes: Vec::new() }
    }

    /// Adds the desktop's card after the windows: choosing it sends [`Pick::ShowDesktop`].
    #[must_use]
    pub fn desktop(mut self, d: DeskCard) -> Self {
        self.desk = Some(d);
        self
    }

    /// How many cards there are: the windows' and the desktop's.
    fn count(&self) -> usize {
        self.cards.len() + usize::from(self.desk.is_some())
    }

    /// Card `i` is the desktop's.
    fn is_desk(&self, i: usize) -> bool {
        self.desk.is_some() && i == self.cards.len()
    }

    /// The box and where the cards stand in it: one row of up to 228 px cards, `.62` as high as wide, shrinking to fit
    /// `max-width: 1380px`; a row that would make them narrower than [`SW_CARD_MIN`] wraps instead.
    fn layout(&mut self, g: &mut Gfx) {
        let s = self.scale;
        let (mw, mh) = ((self.mon.2 - self.mon.0) as f32 / s, (self.mon.3 - self.mon.1) as f32 / s);
        let n = self.count().max(1);
        let inner_max = (SW_MAX.min(mw - 40.0) - 2.0 * SW_PAD).max(SW_CARD_MIN);
        let fit = (((inner_max + SW_GAP) / (SW_CARD_MIN + SW_GAP)).floor() as usize).max(1);
        let rows = n.div_ceil(fit);
        let cols = n.div_ceil(rows);
        let cw = SW_CARD.min(((inner_max - (cols - 1) as f32 * SW_GAP) / cols as f32).floor());
        let th = (cw * 0.62).round();
        let ch = th + 50.0;
        let cards_w = cols as f32 * cw + (cols - 1) as f32 * SW_GAP;
        // the bar under them: the scope button and the hints, 16 apart, with `padding: 0 6px`
        let label = scope_label(self.per_monitor, self.cards.len());
        let scope_w = 9.0 + 14.0 + 7.0 + g.measure(&label, Font::new(12.0, 400)).ceil() + 9.0;
        let hints_w: f32 = hints()
            .iter()
            .map(|(k, v)| g.measure(k, Font::new(11.0, 500)).ceil() + 12.0 + 3.0 + 3.4 + g.measure(v, Font::new(12.0, 400)).ceil())
            .sum::<f32>()
            + 12.0 * 3.0;
        let inner = cards_w.max(scope_w + 22.0 + hints_w);
        let size = ((inner + 2.0 * SW_PAD).ceil(), SW_PAD + rows as f32 * ch + (rows - 1) as f32 * SW_GAP + 10.0 + SW_BAR + SW_PAD_BOTTOM);
        let bar_y = size.1 - SW_PAD_BOTTOM - SW_BAR;
        self.lay = SwLayout {
            size,
            at: (self.mon.0 + ((mw - size.0) / 2.0 * s).round() as i32, self.mon.1 + (((mh * 0.46 - size.1 / 2.0).max(8.0)) * s).round() as i32),
            cells: (0..self.count()).map(|i| Rect::new(SW_PAD + (i % cols) as f32 * (cw + SW_GAP), SW_PAD + (i / cols) as f32 * (ch + SW_GAP), cw, ch)).collect(),
            scope: Rect::new(SW_PAD, bar_y, scope_w, SW_BAR),
            hints_right: SW_PAD + inner - 6.0,
            bar_y,
        };
    }

    /// The frame of a card's picture: `padding 8`, a 24 px header and 8 below it.
    fn thumb_of(cell: Rect) -> Rect {
        Rect::new(cell.x + 8.0, cell.y + 40.0, cell.w - 16.0, cell.h - 50.0)
    }

    fn close_at(&self, i: usize) -> Rect {
        let c = self.lay.cells[i];
        Rect::new(c.x + c.w - 10.0 - 22.0, c.y + 9.0, 22.0, 22.0)
    }

    /// The desktop's card, drawn like a window's: the plate and the accent ring when chosen, the glyph and "Desktop" in the header,
    /// and the wallpaper as its picture. It is no window, so there is nothing live to show through a hole.
    fn draw_desk(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, sel: usize, accent: Rgba) {
        let i = self.cards.len();
        let Some(&cell) = self.lay.cells.get(i) else { return };
        let frame = Self::thumb_of(cell);
        if self.desk_pic.is_none() {
            // decoded once per opening (the bar hands over the wallpaper's small copy when it has one, so this is quick)
            let pic = self.desk.as_ref().filter(|d| !d.wallpaper.is_empty()).and_then(|d| c.image(&d.wallpaper, frame.w, frame.h));
            self.desk_pic = Some(pic);
        }
        let on = f.tween(i as i32, 1, f32::from(i == sel), 160, EASE);
        c.fill(cell, 18.0, Rgba::white(0.1 * on));
        c.ring(cell, 18.0, 2.0, accent.alpha(on));
        let ink = SUB.mix(Rgba::strong(1.0), on);
        c.icon(DESKTOP, (cell.x + 19.0, cell.y + 20.0), 18.0, 1.8, ink, 0.0);
        let name = Rect::new(cell.x + 36.0, cell.y + 8.0, cell.w - 36.0 - 10.0, 24.0);
        c.text_fit(desktop_label(), name, Font::new(12.5, 500), ink, Align::Start);
        c.fill(frame, 11.0, THUMB);
        match self.desk_pic.as_ref().and_then(Option::as_ref) {
            Some(p) => c.picture_cover(p, frame, 11.0, 1.0),
            // no wallpaper to show (a plain colour, or a file that cannot be read): the glyph stands for the desktop
            None => c.icon(DESKTOP, (frame.cx(), frame.cy()), 40.0, 1.6, DIM, 0.0),
        }
        c.ring(frame, 11.0, 1.0, Rgba::white(0.07));
    }
}

impl Content for Switcher {
    fn id(&self) -> Id {
        Id::Switch
    }

    /// `.atp`: `rgba(18,19,26,.74)`, blur 50, radius 26, `0 40px 120px rgba(0,0,0,.6)`, over a scrim of `rgba(5,7,12,.32)`.
    fn look(&self) -> Look {
        let mut look = Look::glass(26.0, 0.74, Shadow { dy: 40.0, blur: 120.0, color: Rgba::css(0, 0, 0, 0.6) });
        look.tint = Rgba::css(18, 19, 26, 0.74);
        look.blur = 50.0;
        look.dimming(Scrim { color: Rgba::css(5, 7, 12, 0.32), fade_in: 160, fade_out: 140 })
    }

    /// `atpIn`: from `opacity 0, scale(.96)` in 220 ms.
    fn entry(&self) -> Entry {
        Entry { from: Pose { opacity: 0.0, dx: 0.0, dy: 0.0, k: 0.96, clip: None }, dur: 220, ease: SNAP, origin: Origin::Frac(0.5, 0.5) }
    }

    /// `atOut`: 140 ms of fading.
    fn exit(&self) -> Exit {
        Exit { to: Pose { opacity: 0.0, dx: 0.0, dy: 0.0, k: 1.0, clip: None }, dur: 140, ease: EASE, origin: Origin::Frac(0.5, 0.5) }
    }

    fn place(&self) -> Place {
        Place { along: Along::Abs(self.lay.at.0, self.lay.at.1), gap: 0.0 }
    }

    fn size(&mut self, g: &mut Gfx) -> (f32, f32) {
        self.layout(g);
        self.lay.size
    }

    fn activates(&self) -> bool {
        (self.sw.focus)()
    }

    fn holes(&self) -> Vec<Hole> {
        self.holes.clone()
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let accent = Rgba::colorref(pal().accent);
        let sel = (self.sw.selected)();
        self.holes.clear();
        if let Some(h) = f.hover.filter(|h| *h < CLOSE_BASE || (CLOSE_BASE..DESK_BASE).contains(h)) {
            (self.sw.point)((h % CLOSE_BASE) as usize);
        }
        for i in 0..self.cards.len() {
            let (card, cell) = (&self.cards[i], self.lay.cells[i]);
            let on = f.tween(i as i32, 1, f32::from(i == sel), 160, EASE);
            // the card: a plate and a ring of the accent when it is the chosen one (`.atc`, radius 18)
            c.fill(cell, 18.0, Rgba::white(0.1 * on));
            c.ring(cell, 18.0, 2.0, accent.alpha(on));
            // the header: the icon, the name, the cross
            c.hicon(card.icon.0, Rect::new(cell.x + 10.0, cell.y + 11.0, 18.0, 18.0), 1.0);
            let cross = self.close_at(i);
            let name = Rect::new(cell.x + 36.0, cell.y + 8.0, cross.x - 8.0 - (cell.x + 36.0), 24.0);
            c.text_fit(&card.title, name, Font::new(12.5, 500), SUB.mix(Rgba::strong(1.0), on), Align::Start);
            let shown = on.max(f.hover(i as i32, 140, EASE));
            if shown > 0.01 {
                let hot = f.hover(CLOSE_BASE + i as i32, 140, EASE);
                c.faded(shown, |c| {
                    c.transformed(cross.cx(), cross.cy(), 0.8 + 0.2 * shown, 0.0, 0.0, |c| {
                        c.fill(cross, 11.0, Rgba::white(0.1).mix(Rgba::css(229, 72, 77, 0.85), hot));
                        c.icon(CROSS, (cross.cx(), cross.cy()), 10.0, 3.0, INK, 0.0);
                    });
                });
            }
            // the picture: a frame with a hairline, the live window through a hole in it, or the icon of a minimized one
            let frame = Self::thumb_of(cell);
            c.fill(frame, 11.0, THUMB);
            c.ring(frame, 11.0, 1.0, Rgba::white(0.07));
            if card.minimized {
                if let Some((picture, _, _)) = crate::snapshots::get(card.hwnd) {
                    c.hicon_cover(picture.0, frame, 11.0);
                    c.forget_icon(picture.0);
                } else {
                    let k = 46.0;
                    let at = Rect::new(frame.cx() - k / 2.0, frame.cy() - k / 2.0, k, k);
                    c.icon_shadow(card.icon.0, at, 8.0, 18.0, Rgba::css(0, 0, 0, 0.45));
                    c.hicon(card.icon.0, at, 1.0);
                }
                let word = t!("Свёрнуто", "Minimized", ja: "最小化", pt: "Minimizada", zh: "已最小化");
                let font = Font::new(11.0, 500);
                let w = c.measure(word, font).ceil() + 16.0;
                let pill = Rect::new(frame.x + 8.0, frame.y + frame.h - 8.0 - 20.0, w, 20.0);
                c.fill(pill, 10.0, Rgba::css(10, 11, 16, 0.72));
                c.text(word, pill, font, SUB, Align::Center);
            } else {
                let size = card.size();
                let r = fit((size.0 / self.scale, size.1 / self.scale), frame, 1.0);
                cut(c, r, if r.w >= frame.w - 1.0 && r.h >= frame.h - 1.0 { 11.0 } else { 4.0 });
                self.holes.push(Hole { win: card.hwnd, rect: r, opacity: f.opacity });
            }
        }
        if self.desk.is_some() {
            self.draw_desk(c, f, sel, accent);
        }

        // the bar under the cards: the scope of the list, and the keys
        let lay = &self.lay;
        let hot = f.hover(SCOPE, 140, SPRING);
        c.fill(lay.scope, 8.0, Rgba::white(0.09 * hot));
        c.icon(if self.per_monitor { MONITOR } else { MONITORS }, (lay.scope.x + 9.0 + 7.0, lay.scope.cy()), 14.0, 1.9, DIM, 0.0);
        c.text(&scope_label(self.per_monitor, self.cards.len()), Rect::new(lay.scope.x + 9.0 + 14.0 + 7.0, lay.scope.y, lay.scope.w, lay.scope.h), Font::new(12.0, 400), DIM, Align::Start);
        let widths: Vec<(f32, f32)> = hints().iter().map(|(k, v)| (cap_width(c, k), c.measure(v, Font::new(12.0, 400)).ceil())).collect();
        let total: f32 = widths.iter().map(|(k, v)| k + 3.0 + 3.4 + v).sum::<f32>() + 12.0 * 3.0;
        let (mut x, cy) = (lay.hints_right - total, lay.bar_y + SW_BAR / 2.0);
        for ((key, label), (kw, lw)) in hints().into_iter().zip(widths) {
            cap(c, x, cy, key, SUB, 0.08);
            x += kw + 3.0 + 3.4;
            c.text(label, Rect::new(x, cy - 10.0, lw + 2.0, 20.0), Font::new(12.0, 400), MUTED, Align::Start);
            x += lw + 12.0;
        }
    }

    fn hit(&self, x: f32, y: f32) -> Option<i32> {
        let sel = (self.sw.selected)();
        // the desktop's card has no cross: it cannot be closed
        if self.cards.get(sel).is_some() && self.close_at(sel).contains(x, y) {
            return Some(CLOSE_BASE + sel as i32);
        }
        if self.lay.scope.contains(x, y) {
            return Some(SCOPE);
        }
        self.lay.cells.iter().position(|r| r.contains(x, y)).map(|i| i as i32)
    }

    fn click(&mut self, id: i32, b: Button, cx: &mut Cx) {
        let pick = self.sw.pick;
        if id == SCOPE {
            return cx.run(move || pick(Pick::Scope));
        }
        let i = (id % CLOSE_BASE) as usize;
        if self.is_desk(i) {
            // a middle click closes a window's card; the desktop's has nothing to close, so only the left button chooses it
            if id < CLOSE_BASE && b == Button::Left {
                cx.run(move || pick(Pick::ShowDesktop));
            }
            return;
        }
        let Some(w) = self.cards.get(i).map(|c| c.hwnd) else { return };
        if id >= CLOSE_BASE || b == Button::Middle {
            cx.run(move || pick(Pick::Close(w)));
        } else {
            cx.run(move || pick(Pick::Window(w)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::grid;

    #[test]
    fn grid_balances_rows_and_centers_the_last_one() {
        // 5 cards of 100 in 350: at most 3 fit per row -> 2 rows of 3 + 2, the 2 centred under the 3
        let (r, tw, th) = grid(5, 350.0, 1000.0, 100.0, 50.0, 10.0);
        assert_eq!((tw, th), (320.0, 110.0));
        assert_eq!(r[0].x, 0.0);
        assert_eq!(r[3].x, 55.0);
        assert_eq!(r[4].y, 60.0);
    }

    #[test]
    fn grid_shrinks_cards_when_they_do_not_fit() {
        let (r, _, th) = grid(40, 500.0, 200.0, 100.0, 50.0, 10.0);
        assert_eq!(r.len(), 40);
        assert!(th <= 200.0, "{th}");
        assert!(r[0].w < 100.0);
    }

    #[test]
    fn grid_of_nothing_is_empty() {
        assert!(grid(0, 100.0, 100.0, 10.0, 10.0, 1.0).0.is_empty());
    }
}

#[cfg(test)]
mod fit_tests {
    use super::*;

    thread_local! {
        static PICKED: std::cell::RefCell<Vec<Pick>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    #[test]
    fn the_desktops_card_is_chosen_with_the_left_button_and_has_nothing_to_close() {
        let sw = Switch { selected: || 0, point: |_| {}, pick: |p| PICKED.with_borrow_mut(|v| v.push(p)), focus: || false };
        let mut s = Switcher::new(1.0, (0, 0, 1920, 1080), Vec::new(), false, sw).desktop(DeskCard { wallpaper: String::new() });
        assert_eq!(s.count(), 1, "with no window card the desktop's is the first and only one");
        assert!(s.is_desk(0));
        let mut cx = Cx::default();
        s.click(0, Button::Middle, &mut cx); // a middle click closes a window's card: the desktop's ignores it
        s.click(CLOSE_BASE, Button::Left, &mut cx);
        s.click(0, Button::Left, &mut cx);
        cx.run_for_test();
        assert_eq!(PICKED.with_borrow(Clone::clone), vec![Pick::ShowDesktop]);
    }

    #[test]
    fn a_maximized_window_leaves_the_desktops_picture_round_it_as_the_design_draws() {
        let tile = Rect::new(0.0, 0.0, 160.0, 90.0);
        let m = mini(tile, (0.0, 0.0, 1.0, 1.0));
        assert_eq!((m.x, m.y, m.w, m.h), (8.0, 8.0, 144.0, 70.0), "8 clear at the sides and top, 12 at the foot");
        // the design's Edge on desktop 2 (14, 8, 132 × 68) is a window a little narrower than the screen
        let e = mini(tile, (6.0 / 144.0, 0.0, 132.0 / 144.0, 68.0 / 70.0));
        assert_eq!((e.x, e.y, e.w, e.h), (14.0, 8.0, 132.0, 68.0));
    }

    fn desks(n: usize, cur: usize) -> Vec<Desk> {
        (0..n).map(|i| Desk { name: format!("Desktop {}", i + 1), current: i == cur, wallpaper: String::new(), wins: vec![(7, (0.1, 0.1, 0.5, 0.5))], icons: Vec::new(), own_wall: i == 1 }).collect()
    }

    #[test]
    fn nine_desktops_fit_a_wide_screen_and_scroll_on_a_narrow_one_with_the_current_one_in_view() {
        // 2560 wide at scale 1: nine tiles in a row, centred, nothing to scroll; no "new desktop" at nine
        let tv = TaskView::new(1.0, (2560, 1440), desks(9, 0), false, Vec::new(), true, |_| {});
        let (_, tiles, add) = tv.strip();
        assert!(add.is_none() && tv.strip_offset() == 0.0);
        assert!(tiles.iter().all(|t| tv.tile_whole(*t)));
        // 1440 wide: the row scrolls; the current (ninth) desktop's tile is whole, so its windows are live
        let mut tv = TaskView::new(1.0, (1440, 900), desks(9, 8), false, Vec::new(), true, |_| {});
        let (_, tiles, _) = tv.strip();
        assert!(tv.strip_w() > tv.strip_row().w);
        assert!(tv.tile_whole(tiles[8]) && !tv.tile_whole(tiles[0]));
        assert_eq!(tv.hit(tiles[8].cx(), tiles[8].cy()), Some(DESK_BASE + 8));
        // the wheel brings the first ones in; a tile past the row's end is not hit
        let row = tv.strip_row();
        for _ in 0..20 {
            tv.wheel(row.cx(), row.cy(), true);
        }
        let (_, tiles, _) = tv.strip();
        assert_eq!(tiles[0].x, row.x);
        assert_eq!(tv.hit(tiles[8].cx(), tiles[8].cy()), Some(SCRIM), "beyond the row's end: the scrim");
    }

    #[test]
    fn a_right_click_on_a_tile_offers_its_picture() {
        let picked = Rc::new(std::cell::RefCell::new(Vec::new()));
        let p2 = Rc::clone(&picked);
        let mut tv = TaskView::new(1.0, (2560, 1440), desks(3, 0), true, Vec::new(), true, move |p| p2.borrow_mut().push(p)).wallpapers(true);
        let (_, tiles, _) = tv.strip();
        // desktop 1 has no picture of its own: one row; desktop 2 has one: the main background is offered back too
        let mut cx = Cx::default();
        tv.click(DESK_BASE, Button::Right, &mut cx);
        assert_eq!(tv.menu_rows().len(), 1);
        assert!(tv.escape() && tv.menu.is_none(), "Esc closes the menu, not Task view");
        tv.click(DESK_BASE + 1, Button::Right, &mut cx);
        assert_eq!(tv.menu_rows().iter().map(|r| r.2).collect::<Vec<_>>(), vec![Pick::ChooseWallpaper(1), Pick::MainWallpaper(1)]);
        let r = tv.menu_row(1).unwrap();
        assert_eq!(tv.hit(r.cx(), r.cy()), Some(MENU_ROW + 1));
        assert_eq!(tv.hit(tiles[2].cx(), tiles[2].cy()), Some(MENU_OFF), "while it is open the rest only closes it");
        let mut cx = Cx::default();
        tv.click(MENU_ROW + 1, Button::Left, &mut cx);
        cx.run_for_test();
        assert_eq!(*picked.borrow(), vec![Pick::MainWallpaper(1)]);
        // without the bar's own desktops a right click on a tile is a click
        let mut tv = TaskView::new(1.0, (2560, 1440), desks(3, 0), true, Vec::new(), true, |_| {});
        tv.click(DESK_BASE + 1, Button::Right, &mut Cx::default());
        assert!(tv.menu.is_none());
    }

    #[test]
    fn task_rows_share_a_scale_gaps_and_a_label_baseline() {
        let area = Rect::new(80.0, 190.0, 2400.0, 1100.0);
        let cards = task_grid(&[(850.0, 560.0), (760.0, 300.0), (640.0, 420.0)], area);
        assert_eq!(cards.len(), 3);
        assert!((cards[0].w / 850.0 - 0.5).abs() < 0.001);
        assert!((cards[1].w / 760.0 - cards[0].w / 850.0).abs() < 0.001);
        assert!((cards[2].h / 420.0 - cards[0].h / 560.0).abs() < 0.001);
        assert!((cards[0].y + cards[0].h - cards[2].y - cards[2].h).abs() < 0.01);
        assert!((cards[1].x - cards[0].x - cards[0].w - 40.0).abs() < 0.01);
        assert!((cards[2].x - cards[1].x - cards[1].w - 40.0).abs() < 0.01);
        assert!(((cards[0].x + cards[2].x + cards[2].w) / 2.0 - area.cx()).abs() < 0.01);
    }

    #[test]
    fn task_rows_wrap_and_shrink_to_fit() {
        let area = Rect::new(0.0, 0.0, 400.0, 260.0);
        let sizes = [(600.0, 300.0), (800.0, 500.0), (700.0, 400.0)];
        let cards = task_grid(&sizes, area);
        let scale = cards[0].w / sizes[0].0;
        assert!(scale > 0.0 && scale < 0.5);
        for (card, size) in cards.iter().zip(sizes) {
            assert!((card.w / size.0 - scale).abs() < 0.001);
            assert!(card.x >= area.x - 0.01 && card.x + card.w <= area.x + area.w + 0.01);
            assert!(card.y >= area.y - 0.01 && card.y + card.h + 34.0 <= area.y + area.h + 0.01);
        }
    }

    #[test]
    fn task_grid_considers_the_layout_just_below_a_wrap() {
        let sizes = [(480.0, 772.0), (211.0, 1036.0), (1716.0, 328.0), (925.0, 1130.0), (1574.0, 914.0), (218.0, 632.0), (1250.0, 906.0), (1573.0, 1239.0)];
        let cards = task_grid(&sizes, Rect::new(0.0, 0.0, 1603.0, 463.0));
        assert!(cards[0].w / sizes[0].0 > 0.16);
        assert!((cards[0].y + cards[0].h - cards[7].y - cards[7].h).abs() < 0.01);
    }

    #[test]
    fn a_picture_keeps_its_shape_in_the_middle_of_its_cell() {
        let r = fit((1600.0, 900.0), Rect::new(100.0, 50.0, 400.0, 400.0), 1.0);
        assert_eq!((r.w, r.h), (400.0, 225.0));
        assert_eq!((r.x, r.y), (100.0, 138.0));
        // never more than the cap times the window
        let small = fit((200.0, 100.0), Rect::new(0.0, 0.0, 400.0, 400.0), 0.5);
        assert_eq!((small.w, small.h), (100.0, 50.0));
    }
}
