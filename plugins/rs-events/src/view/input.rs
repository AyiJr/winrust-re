//! What the toolkit hands the window: clicks, presses, keys, the wheel, a menu's choice, the dialog's button, what the threads found,
//! and what a second start hands over.
use winrust_ui::anim::now_ms;
use winrust_ui::core::App;
use winrust_ui::frame::{Button, Frame, Mods};
use winrust_ui::gfx::Canvas;
use winrust_ui::widgets::field::{self};
use winrust_ui::widgets::field_model::Ev;
use winrust_ui::widgets::list::row_of;
use winrust_ui::widgets::list_model::Key;
use winrust_ui::widgets::scroll;

use super::draw::{self, CAPTION, nav_logs};
use super::*;
use crate::jobs::{self, MSG};
use crate::query::LEVELS;

const VK_ENTER: u32 = 0x0D;
const VK_ESC: u32 = 0x1B;
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
const VK_END: u32 = 0x23;
const VK_HOME: u32 = 0x24;
const VK_UP: u32 = 0x26;
const VK_DOWN: u32 = 0x28;
const VK_C: u32 = 0x43;
const VK_F: u32 = 0x46;
const VK_L: u32 = 0x4C;
const VK_F5: u32 = 0x74;

impl Viewer {
    fn field_of(&mut self, id: Id) -> Option<&mut TextField> {
        match id {
            ID_LQ => Some(&mut self.lq),
            ID_Q => Some(&mut self.q),
            _ => None,
        }
    }

    /// A field's text changed.
    fn edited(&mut self, id: Id) {
        if id == ID_Q {
            let s = self.q.text.clone();
            self.set_search(&s);
            self.ask_texts();
        } else {
            self.nav = Default::default();
        }
    }

    /// The `k`-th log of the list at the left.
    fn nav_log(&self, k: usize) -> Option<String> {
        let (win, others) = nav_logs(self);
        win.into_iter().chain(others).nth(k)
    }

    fn rows_per_page(&self) -> usize {
        ((self.list.scroll.view() / 56.0) as usize).max(1)
    }
}

impl App for Viewer {
    fn title(&self) -> String {
        self.title_text()
    }

    fn min_size(&self) -> (f32, f32) {
        (760.0, 440.0)
    }

    fn caption_height(&self) -> f32 {
        CAPTION
    }

    fn start(&mut self, hwnd: isize) {
        let j = jobs::Jobs::new(hwnd);
        j.logs();
        self.jobs = Some(j);
        self.reload();
    }

    fn demo_clicks(&self) -> Vec<Id> {
        self.clicks.clone()
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        draw::paint(self, c, f);
    }

    fn down(&mut self, id: Id, _b: Button, x: f32, y: f32, cx: &mut Cx) {
        let now = now_ms();
        let shift = cx.mods.shift;
        if let Some(tf) = self.field_of(id) {
            tf.mouse_down(x, shift, now);
        } else if id == scroll::bar_id(ID_LIST) {
            scroll::bar_down(&mut self.list.scroll, y, now);
        } else if id == scroll::bar_id(ID_NAV) {
            scroll::bar_down(&mut self.nav, y, now);
        } else if id == scroll::bar_id(ID_DET) {
            scroll::bar_down(&mut self.det, y, now);
        } else if let Some(i) = row_of(ID_LIST, id).filter(|&i| i < self.m.shown.len()) {
            self.select(i);
            cx.focus(ID_LIST);
        }
        cx.invalidate();
    }

    fn drag(&mut self, id: Id, x: f32, y: f32, cx: &mut Cx) {
        let now = now_ms();
        if let Some(tf) = self.field_of(id) {
            tf.mouse_drag(x, now);
        } else if id == scroll::bar_id(ID_LIST) {
            scroll::bar_drag(&mut self.list.scroll, y, now);
        } else if id == scroll::bar_id(ID_NAV) {
            scroll::bar_drag(&mut self.nav, y, now);
        } else if id == scroll::bar_id(ID_DET) {
            scroll::bar_drag(&mut self.det, y, now);
        }
        cx.invalidate();
    }

    fn release(&mut self, id: Id, cx: &mut Cx) {
        if let Some(tf) = self.field_of(id) {
            tf.mouse_up();
        }
        scroll::bar_up(&mut self.list.scroll);
        scroll::bar_up(&mut self.nav);
        scroll::bar_up(&mut self.det);
        self.ask_texts();
        cx.invalidate();
    }

    fn click(&mut self, id: Id, _b: Button, _x: f32, _y: f32, cx: &mut Cx) {
        match id {
            i if i == ID_LQ + 1 || i == ID_Q + 1 => {
                let field = i - 1;
                if let Some(tf) = self.field_of(field) {
                    tf.set_text("");
                }
                self.edited(field);
                cx.focus(field);
            }
            ID_ADM | ID_DENIED_BTN => self.elevate(cx),
            i if (ID_CHIP..ID_CHIP + 5).contains(&i) => self.set_level(LEVELS[(i - ID_CHIP) as usize]),
            ID_REFRESH => self.reload(),
            ID_MORE => cx.menu(TAG_MORE, self.menu_items(), self.more_at),
            ID_DEMO_DIALOG => self.menu(M_CLEAR, cx),
            ID_EXPAND => self.toggle_big(),
            ID_XML => self.toggle_xml(),
            ID_COPY => self.copy(cx),
            ID_OLDER => self.older(),
            ID_EMPTY_BTN => {
                self.q.set_text("");
                self.set_search("");
                self.set_level(Level::All);
            }
            i if (ID_LOG..ID_LIST).contains(&i) => {
                if let Some(p) = self.nav_log((i - ID_LOG) as usize) {
                    self.open_log(LogId::Channel(p));
                }
            }
            _ => {}
        }
        cx.invalidate();
    }

    fn double(&mut self, id: Id, cx: &mut Cx) {
        if row_of(ID_LIST, id).is_some_and(|i| i < self.m.shown.len()) && !self.big {
            self.toggle_big();
        }
        cx.invalidate();
    }

    fn wheel(&mut self, _id: Option<Id>, _dx: f32, dy: f32, _m: Mods, cx: &mut Cx) {
        let now = now_ms();
        let p = cx.pointer;
        let _ = scroll::wheel(&mut self.list.scroll, p, dy, 56.0, now) || scroll::wheel(&mut self.nav, p, dy, 34.0, now) || scroll::wheel(&mut self.det, p, dy, 20.0, now);
        self.ask_texts();
        cx.invalidate();
    }

    fn key(&mut self, vk: u32, m: Mods, cx: &mut Cx) -> bool {
        let now = now_ms();
        let focus = cx.focus;
        // a field has the keys it uses; Esc in the search empties it first
        if let Some(id) = focus.filter(|&f| f == ID_LQ || f == ID_Q) {
            let tf = if id == ID_LQ { &mut self.lq } else { &mut self.q };
            let had = !tf.text.is_empty();
            match field::key(tf, cx, vk, m, now) {
                Ev::Edited => self.edited(id),
                Ev::Esc if had => {
                    tf.set_text("");
                    self.edited(id);
                }
                Ev::Esc => cx.focus(ID_LIST),
                Ev::Enter if id == ID_Q => cx.focus(ID_LIST),
                Ev::Enter => {
                    if let Some(p) = self.nav_log(0) {
                        self.open_log(LogId::Channel(p));
                    }
                }
                Ev::Ignored => {
                    if vk == VK_F5 {
                        self.reload();
                        cx.invalidate();
                        return true;
                    }
                    return false;
                }
                _ => {}
            }
            cx.invalidate();
            return true;
        }
        let on_button = focus.is_some_and(|f| f != ID_LIST && row_of(ID_LIST, f).is_none());
        let used = match vk {
            VK_F5 => {
                self.reload();
                true
            }
            VK_ESC if self.big => {
                self.toggle_big();
                true
            }
            VK_ENTER if !on_button && self.m.selected().is_some() => {
                self.toggle_big();
                true
            }
            VK_C if m.ctrl => {
                self.copy(cx);
                true
            }
            VK_F if m.ctrl => {
                cx.focus(ID_Q);
                true
            }
            VK_L if m.ctrl => {
                cx.focus(ID_LQ);
                true
            }
            VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_HOME | VK_END if !on_button => {
                let key = match vk {
                    VK_UP => Key::Up,
                    VK_DOWN => Key::Down,
                    VK_PRIOR => Key::PageUp,
                    VK_NEXT => Key::PageDown,
                    VK_HOME => Key::Home,
                    _ => Key::End,
                };
                let n = self.m.shown.len();
                let page = self.rows_per_page();
                self.list.key(key, false, false, n, page);
                if let Some(i) = self.list.cursor {
                    self.select(i);
                }
                cx.focus(ID_LIST);
                true
            }
            _ => false,
        };
        if used {
            self.ask_texts();
            cx.invalidate();
        }
        used
    }

    fn text(&mut self, s: &str, cx: &mut Cx) {
        let now = now_ms();
        if let Some(id) = cx.focus.filter(|&f| f == ID_LQ || f == ID_Q) {
            let tf = if id == ID_LQ { &mut self.lq } else { &mut self.q };
            field::text(tf, s, now);
            self.edited(id);
        } else if !s.trim().is_empty() && s.chars().all(|c| !c.is_control()) {
            // typing over the list searches
            field::text(&mut self.q, s, now);
            self.edited(ID_Q);
            cx.focus(ID_Q);
        }
        cx.invalidate();
    }

    fn command(&mut self, tag: u32, choice: usize, cx: &mut Cx) {
        match tag {
            TAG_MORE => self.menu(choice, cx),
            TAG_CLEAR if choice == 1 => self.clear_confirmed(),
            _ => {}
        }
        cx.invalidate();
    }

    fn message(&mut self, msg: u32, _wp: usize, _lp: isize, cx: &mut Cx) {
        if msg == MSG
            && let Some(j) = self.jobs.as_ref()
        {
            let got = j.post.take();
            self.take(got, cx);
            cx.invalidate();
        }
    }

    fn copy_data(&mut self, tag: usize, data: &[u8], cx: &mut Cx) -> bool {
        if tag != system::HANDOVER {
            return false;
        }
        let (log, filter) = system::handover_parse(data);
        self.handover(log, filter);
        cx.invalidate();
        true
    }

    fn close(&mut self, _cx: &mut Cx) -> bool {
        if let Some(j) = self.jobs.as_mut() {
            j.stop();
        }
        true
    }
}
