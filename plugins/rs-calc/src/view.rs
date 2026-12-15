//! The window: what the pointer and the keyboard do to the model, and its file. `view/draw.rs` draws it, `view/demo.rs` has the states of the design.
//!
//! Keys: digits, both decimal signs, `+ - * / ( ) ^ % !` (in the programmer's mode `& | ^ ~ < > %` and A-F), Enter or = works it out, Backspace takes the last
//! piece away, Esc or Delete clears, F9 changes the sign, Ctrl+1..4 the mode, Ctrl+H the history, Ctrl+C copies the value (with Shift: with digit grouping),
//! Ctrl+V pastes a number or an expression, Ctrl+P / Q / R / L are M+ / M- / MR / MC as in Windows. Tab walks the buttons, Space presses the one it is at.
use std::path::PathBuf;

use winrust_common::style;
use winrust_ui::anim::{SPRING, lerp, now_ms, timing};
use winrust_ui::core::App;
use winrust_ui::frame::{Button, Cx, Frame, Id, Mods};
use winrust_ui::gfx::{Canvas, Rect};
use winrust_ui::widgets::overlay::MenuItem;
use winrust_ui::widgets::scroll;
use winrust_ui::widgets::scroll_model::Scroll;

use crate::expr::Tok;
use crate::keys::{self, Do};
use crate::locale;
use crate::model::{MODES, Mode, Model};
use crate::prog::{BASES, WORDS};
use crate::units::CATEGORIES;
use crate::{store, texts};

pub mod demo;
mod draw;

// the window's items
const ID_MEM: Id = 1;
const ID_HIST: Id = 2;
const ID_BACK: Id = 3;
const ID_DISPLAY: Id = 4;
const ID_MODE: Id = 10;
const ID_BASE: Id = 20;
/// Degrees and radians, or the four words.
const ID_SEG: Id = 30;
const ID_TAPE: Id = 40;
const ID_CAT: Id = 50;
const ID_FROM: Id = 51;
const ID_TO: Id = 52;
const ID_SWAP: Id = 53;
const ID_SCRIM: Id = 60;
const ID_DRAWER: Id = 61;
const ID_HIST_CLEAR: Id = 62;
const ID_HIST_CLOSE: Id = 63;
/// The history's list and its bar.
const ID_LIST: Id = 64;
const ID_FLAT: Id = 100;
const ID_MAIN: Id = 110;
const ID_SIDE: Id = 130;
const ID_CONV: Id = 150;
const ID_LINE: Id = 200;

// the menus
const MENU_MEM: u32 = 1;
const MENU_CAT: u32 = 2;
const MENU_FROM: u32 = 3;
const MENU_TO: u32 = 4;
const MENU_DISPLAY: u32 = 5;

const HEIGHT: f32 = 568.0;

/// The width of the window in a mode, DIPs.
pub const fn width(m: Mode) -> f32 {
    if matches!(m, Mode::Sci | Mode::Prog) { 616.0 } else { 360.0 }
}

/// The stage of a render: the window and 40 DIPs round it.
pub fn stage(m: Mode) -> (f32, f32) {
    (width(m) + 80.0, HEIGHT + 80.0)
}

pub struct View {
    pub m: Model,
    /// Where the settings are kept; None in a render or a test.
    path: Option<PathBuf>,
    hist_on: bool,
    scroll: Scroll,
    /// The width now, and while it changes: from where, since when.
    w: f32,
    grow: Option<(f32, u64)>,
    /// A render: what is clicked before the picture is taken.
    clicks: Vec<Id>,
}

impl View {
    pub fn new(m: Model, path: Option<PathBuf>) -> Self {
        Self { w: width(m.mode), m, path, hist_on: false, scroll: Scroll::default(), grow: None, clicks: Vec::new() }
    }

    /// The window as the user left it.
    pub fn live(path: PathBuf) -> Self {
        let mut m = Model::new(locale::Loc::system());
        store::load(&mut m, &path);
        Self::new(m, Some(path))
    }

    /// The size the window is made with.
    pub fn size(&self) -> (f32, f32) {
        (self.w, HEIGHT)
    }

    fn save(&self) {
        if let Some(p) = &self.path {
            let _ = store::save(&self.m, p); // a full disk costs the history, not the calculation
        }
    }

    fn drawer(&self) -> bool {
        self.hist_on && self.m.mode != Mode::Conv
    }

    fn set_mode(&mut self, m: Mode, cx: &mut Cx) {
        if m == self.m.mode {
            return;
        }
        self.m.set_mode(m);
        self.save();
        if timing(style::anim(), 400, 0).0 == 0 || cx.hwnd == 0 {
            self.w = width(m);
        } else {
            self.grow = Some((self.w, now_ms()));
            cx.wake_in(8);
        }
        cx.invalidate();
    }

    fn run(&mut self, d: Do) {
        match d {
            Do::Put(t) => self.m.put(t),
            Do::Put2(a, b) => {
                self.m.put(a);
                self.m.put(b);
            }
            Do::Clear => self.m.clear(),
            Do::Back => self.m.back(),
            Do::Negate if self.m.mode == Mode::Conv => self.m.conv_negate(),
            Do::Negate => self.m.negate(),
            Do::Reciprocal => self.m.reciprocal(),
            Do::Equals => {
                if self.m.equals() {
                    self.save();
                }
            }
            Do::Conv(d) => self.m.conv_put(d),
        }
    }

    fn memory(&mut self, what: usize) {
        match what {
            0 => self.m.mem_add(false),
            1 => self.m.mem_add(true),
            2 => self.m.recall(),
            _ => self.m.mem = None,
        }
        self.save();
    }

    fn copy(&self, grouped: bool, cx: &mut Cx) {
        if let Some(t) = self.m.copy(grouped) {
            cx.set_clipboard_text(t);
        }
    }

    fn paste(&mut self, cx: &Cx) {
        if let Some(t) = cx.clipboard_text() {
            self.m.paste(&t);
        }
    }

    fn open_menu(&self, tag: u32, at: Rect, cx: &mut Cx) {
        let conv = &self.m.conv;
        let units = |on: usize| CATEGORIES[conv.cat].units.iter().enumerate().map(|(i, u)| MenuItem::new(u.0).radio(i == on)).collect();
        let items: Vec<MenuItem> = match tag {
            MENU_MEM => {
                let none = self.m.mem.is_none();
                vec![
                    MenuItem::new(texts::mem_add()).kbd("M+"),
                    MenuItem::new(texts::mem_sub()).kbd("M−"),
                    MenuItem::new(texts::mem_recall()).kbd("MR").disabled(none),
                    MenuItem::new(texts::mem_clear()).kbd("MC").disabled(none),
                ]
            }
            MENU_CAT => (0..CATEGORIES.len()).map(|i| MenuItem::new(texts::category(i)).radio(i == conv.cat)).collect(),
            MENU_FROM => units(conv.from),
            MENU_TO => units(conv.to),
            _ => {
                let none = self.m.copy(false).is_none();
                vec![
                    MenuItem::new(texts::copy()).kbd("Ctrl+C").disabled(none),
                    MenuItem::new(texts::copy_grouped()).kbd("Ctrl+Shift+C").disabled(none),
                    MenuItem::new(texts::paste()).kbd("Ctrl+V"),
                ]
            }
        };
        cx.menu(tag, items, at);
    }
}

impl App for View {
    fn title(&self) -> String {
        texts::app().into()
    }

    fn min_size(&self) -> (f32, f32) {
        self.size()
    }

    fn fixed_size(&self) -> Option<(f32, f32)> {
        Some(self.size())
    }

    fn caption_height(&self) -> f32 {
        44.0
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        self.paint(c, f);
    }

    fn down(&mut self, id: Id, _b: Button, _x: f32, y: f32, _cx: &mut Cx) {
        if id == scroll::bar_id(ID_LIST) {
            scroll::bar_down(&mut self.scroll, y, now_ms());
        }
    }

    fn drag(&mut self, id: Id, _x: f32, y: f32, _cx: &mut Cx) {
        if id == scroll::bar_id(ID_LIST) {
            scroll::bar_drag(&mut self.scroll, y, now_ms());
        }
    }

    fn release(&mut self, id: Id, _cx: &mut Cx) {
        if id == scroll::bar_id(ID_LIST) {
            scroll::bar_up(&mut self.scroll);
        }
    }

    fn wheel(&mut self, _id: Option<Id>, _dx: f32, dy: f32, _mods: Mods, cx: &mut Cx) {
        if self.drawer() {
            scroll::wheel(&mut self.scroll, cx.pointer, dy, 59.0, now_ms());
        }
    }

    fn click(&mut self, id: Id, b: Button, x: f32, y: f32, cx: &mut Cx) {
        if b == Button::Right {
            if id == ID_DISPLAY {
                self.open_menu(MENU_DISPLAY, Rect::new(x, y, 0.0, 0.0), cx);
            }
            return;
        }
        if b != Button::Left {
            return;
        }
        // which of a row of items, `n` long, beginning at `first`
        let at = |first: Id, n: usize| usize::try_from(id - first).ok().filter(|&i| i < n);
        let menu = |tag| Some((tag, draw::anchor(tag, self.w)));
        let open = match id {
            ID_MEM => menu(MENU_MEM),
            ID_CAT => menu(MENU_CAT),
            ID_FROM => menu(MENU_FROM),
            ID_TO => menu(MENU_TO),
            _ => None,
        };
        if let Some((tag, r)) = open {
            return self.open_menu(tag, r, cx);
        }
        match id {
            ID_BACK => return self.run(Do::Back),
            ID_HIST | ID_SCRIM | ID_HIST_CLOSE => return self.hist_on = !self.hist_on,
            ID_SWAP => return self.m.swap(),
            ID_HIST_CLEAR => {
                self.m.hist.clear();
                return self.save();
            }
            _ => {}
        }
        if let Some(i) = at(ID_MODE, MODES.len()) {
            self.set_mode(MODES[i], cx);
        } else if let Some(i) = at(ID_BASE, BASES.len()) {
            self.m.set_base(BASES[i].1);
        } else if let Some(i) = at(ID_SEG, WORDS.len()) {
            if self.m.mode == Mode::Prog { self.m.set_bits(WORDS[i].1) } else { self.m.set_deg(i == 0) }
            self.save();
        } else if let Some(i) = at(ID_TAPE, 2) {
            self.m.reuse(i);
        } else if let Some(i) = at(ID_LINE, self.m.hist.len()) {
            self.m.reuse(i);
        } else {
            let hit = [(ID_FLAT, keys::flat(&self.m)), (ID_MAIN, keys::main(&self.m)), (ID_SIDE, keys::side(&self.m)), (ID_CONV, keys::conv(&self.m))]
                .iter()
                .find_map(|(first, k)| at(*first, k.len()).map(|i| k[i].act));
            if let Some(d) = hit {
                self.run(d);
            }
        }
    }

    fn command(&mut self, tag: u32, i: usize, cx: &mut Cx) {
        match tag {
            MENU_MEM => self.memory(i),
            MENU_CAT => self.m.set_category(i),
            MENU_FROM => self.m.conv.from = i,
            MENU_TO => self.m.conv.to = i,
            _ => match i {
                2 => self.paste(cx),
                _ => self.copy(i == 1, cx),
            },
        }
    }

    fn key(&mut self, vk: u32, mods: Mods, cx: &mut Cx) -> bool {
        if cx.alt {
            return false; // AltGr's characters come as text
        }
        if mods.ctrl {
            match vk {
                0x31..=0x34 => self.set_mode(MODES[(vk - 0x31) as usize], cx),
                0x48 if self.m.mode != Mode::Conv => self.hist_on = !self.hist_on,
                0x43 => self.copy(mods.shift, cx),
                0x56 => self.paste(cx),
                0x50 | 0x51 | 0x52 | 0x4C if self.m.mode != Mode::Conv => self.memory([0x50, 0x51, 0x52, 0x4C].iter().position(|&k| k == vk).unwrap_or(0)),
                _ => return false,
            }
            return true;
        }
        match vk {
            0x08 => self.run(Do::Back),
            // in the converter there is nothing to work out, so Enter presses the button Tab is at
            0x0D if self.m.mode != Mode::Conv => self.run(Do::Equals),
            0x1B if self.drawer() => self.hist_on = false,
            0x1B | 0x2E => self.run(Do::Clear),
            0x78 => self.run(Do::Negate),
            // by the key, not the character: a Cyrillic layout has no A to F
            0x41..=0x46 if self.m.mode == Mode::Prog && self.m.base == 16 => self.run(Do::Put(Tok::Digit((vk - 0x41) as u8 + 10))),
            _ => return false,
        }
        true
    }

    fn text(&mut self, s: &str, _cx: &mut Cx) {
        let conv = self.m.mode == Mode::Conv;
        for ch in s.chars() {
            match ch {
                '0'..='9' if conv => self.m.conv_put(Some(ch as u8 - b'0')),
                '.' | ',' => self.run(if conv { Do::Conv(None) } else { Do::Put(Tok::Dot) }),
                '-' | '−' if conv => self.m.conv_negate(),
                _ if conv => {}
                '=' => self.run(Do::Equals),
                // letters are keys (A to F above) or nothing
                c if c.is_alphabetic() && c != 'π' => {}
                c => {
                    let base = (self.m.mode == Mode::Prog).then_some(self.m.base);
                    for t in locale::read(c.encode_utf8(&mut [0; 4]), &self.m.loc, base).unwrap_or_default() {
                        self.m.put(t);
                    }
                }
            }
        }
    }

    fn wake(&mut self, cx: &mut Cx) {
        let Some((from, since)) = self.grow else { return };
        let to = width(self.m.mode);
        let t = now_ms().saturating_sub(since) as f32 / timing(style::anim(), 400, 0).0.max(1) as f32;
        if t >= 1.0 {
            (self.w, self.grow) = (to, None);
        } else {
            self.w = (lerp(from, to, SPRING.ease(t)) / 2.0).round() * 2.0;
            cx.wake_in(8);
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
