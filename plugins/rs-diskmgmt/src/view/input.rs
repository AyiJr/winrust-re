//! What the toolkit hands the window: clicks, presses, drags, keys, the wheel, what the threads found and a drive that came or went.
use winrust_ui::anim::now_ms;
use winrust_ui::core::App;
use winrust_ui::frame::{Button, Frame, Mods};
use winrust_ui::gfx::Canvas;
use winrust_ui::widgets::field;
use winrust_ui::widgets::field_model::{Ev, TextField};
use winrust_ui::widgets::scroll;

use super::dialog::*;
use super::draw::{self, CAPTION};
use super::*;
use crate::jobs::{self, MSG};
use crate::ops::Fs;

const VK_ENTER: u32 = 0x0D;
const VK_ESC: u32 = 0x1B;
const VK_END: u32 = 0x23;
const VK_HOME: u32 = 0x24;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_DELETE: u32 = 0x2E;
const VK_F2: u32 = 0x71;
const VK_F5: u32 = 0x74;

impl View {
    fn field_of(&mut self, id: Id) -> Option<&mut TextField> {
        let d = self.dlg.as_mut()?;
        match id {
            ID_D_SIZE => Some(&mut d.size),
            ID_D_CONFIRM => Some(&mut d.confirm),
            ID_D_TEXT => Some(&mut d.text),
            _ => None,
        }
    }

    /// A field of the dialog changed: the size field moves the slider.
    fn edited(&mut self, id: Id) {
        if id == ID_D_SIZE
            && let Some(d) = self.dlg.as_mut()
        {
            d.gb = d.gb_now();
        }
    }

    /// The partition `flat` (in drawing order), selected from the map or a row.
    fn pick(&mut self, flat: usize) {
        if let Some(k) = self.nth(flat) {
            self.select(k);
        }
    }

    /// The arrows walk the partitions (the map and the rows at once).
    fn step(&mut self, by: isize) {
        let keys: Vec<Key> = self.layout.parts().map(|p| p.key).collect();
        if keys.is_empty() {
            return;
        }
        let at = self.sel.and_then(|k| keys.iter().position(|x| *x == k));
        let i = match (at, by) {
            (None, _) => 0,
            (Some(_), isize::MIN) => 0,
            (Some(_), isize::MAX) => keys.len() - 1,
            (Some(i), b) => (i as isize + b).clamp(0, keys.len() as isize - 1) as usize,
        };
        self.select(keys[i]);
    }

    fn dialog_click(&mut self, id: Id, x: f32, cx: &mut Cx) {
        let Some(d) = self.dlg.as_mut() else { return };
        match id {
            ID_D_CANCEL => self.cancel_dialog(cx),
            ID_D_OK => self.confirm(cx),
            ID_D_SLIDER => d.slide_to(x),
            ID_D_MIN => {
                if let Some((lo, _)) = d.gb_range() {
                    d.set_gb(lo);
                }
            }
            ID_D_MAX => {
                if let Some((_, hi)) = d.gb_range() {
                    d.set_gb(hi);
                }
            }
            i if (ID_D_FS..ID_D_FS + Fs::ALL.len() as Id).contains(&i) => d.fs = Fs::ALL[(i - ID_D_FS) as usize],
            i if i >= ID_D_LETTER && ((i - ID_D_LETTER) as usize) < d.letters.len() => d.letter = Some(d.letters[(i - ID_D_LETTER) as usize]),
            _ => {}
        }
    }

    fn dialog_key(&mut self, vk: u32, m: Mods, cx: &mut Cx) -> bool {
        let now = now_ms();
        let focus = cx.focus;
        if let Some(id) = focus.filter(|f| matches!(*f, ID_D_SIZE | ID_D_CONFIRM | ID_D_TEXT)) {
            let tf = self.field_of(id).expect("a field of the dialog");
            match field::key(tf, cx, vk, m, now) {
                Ev::Edited => self.edited(id),
                Ev::Esc => self.cancel_dialog(cx),
                Ev::Enter => self.confirm(cx),
                Ev::Ignored => return vk == VK_ESC || vk == VK_ENTER,
                _ => {}
            }
            return true;
        }
        let Some(d) = self.dlg.as_mut() else { return false };
        match vk {
            VK_ESC => self.cancel_dialog(cx),
            VK_ENTER if focus.is_none_or(|f| f == ID_D_SLIDER) => self.confirm(cx),
            VK_LEFT | VK_RIGHT | VK_HOME | VK_END if focus == Some(ID_D_SLIDER) => {
                if let Some((lo, hi)) = d.gb_range() {
                    let step = if m.shift { 10 } else { 1 };
                    let g = d.gb_now();
                    d.set_gb(match vk {
                        VK_LEFT => g.saturating_sub(step).max(lo),
                        VK_RIGHT => g + step,
                        VK_HOME => lo,
                        _ => hi,
                    });
                }
            }
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN if focus.is_some_and(|f| f >= ID_D_LETTER) && !d.letters.is_empty() => {
                let i = (focus.unwrap_or(ID_D_LETTER) - ID_D_LETTER) as isize;
                let per = 11;
                let by = match vk {
                    VK_LEFT => -1,
                    VK_RIGHT => 1,
                    VK_UP => -per,
                    _ => per,
                };
                let j = (i + by).clamp(0, d.letters.len() as isize - 1) as usize;
                d.letter = Some(d.letters[j]);
                cx.focus(ID_D_LETTER + j as Id);
            }
            VK_LEFT | VK_RIGHT if focus.is_some_and(|f| (ID_D_FS..ID_D_FS + 3).contains(&f)) => {
                let i = Fs::ALL.iter().position(|x| *x == d.fs).unwrap_or(0) as isize;
                let j = (i + if vk == VK_LEFT { -1 } else { 1 }).clamp(0, 2) as usize;
                d.fs = Fs::ALL[j];
                cx.focus(ID_D_FS + j as Id);
            }
            _ => return false,
        }
        true
    }
}

impl App for View {
    fn title(&self) -> String {
        texts::app().to_owned()
    }

    fn min_size(&self) -> (f32, f32) {
        (820.0, 480.0)
    }

    fn caption_height(&self) -> f32 {
        CAPTION
    }

    fn start(&mut self, hwnd: isize) {
        let j = jobs::Jobs::new(hwnd);
        j.read();
        self.jobs = Some(j);
        system::watch_devices(hwnd);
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
        } else if id == ID_D_SLIDER {
            if let Some(d) = self.dlg.as_mut() {
                d.slide_to(x);
            }
        } else if id == scroll::bar_id(ID_LEFT) {
            scroll::bar_down(&mut self.left, y, now);
        } else if id == scroll::bar_id(ID_RIGHT) {
            scroll::bar_down(&mut self.right, y, now);
        }
        cx.invalidate();
    }

    fn drag(&mut self, id: Id, x: f32, y: f32, cx: &mut Cx) {
        let now = now_ms();
        if let Some(tf) = self.field_of(id) {
            tf.mouse_drag(x, now);
        } else if id == ID_D_SLIDER {
            if let Some(d) = self.dlg.as_mut() {
                d.slide_to(x);
            }
        } else if id == scroll::bar_id(ID_LEFT) {
            scroll::bar_drag(&mut self.left, y, now);
        } else if id == scroll::bar_id(ID_RIGHT) {
            scroll::bar_drag(&mut self.right, y, now);
        }
        cx.invalidate();
    }

    fn release(&mut self, id: Id, cx: &mut Cx) {
        if let Some(tf) = self.field_of(id) {
            tf.mouse_up();
        }
        scroll::bar_up(&mut self.left);
        scroll::bar_up(&mut self.right);
        cx.invalidate();
    }

    fn click(&mut self, id: Id, _b: Button, x: f32, _y: f32, cx: &mut Cx) {
        if self.dlg.is_some() {
            self.dialog_click(id, x, cx);
            cx.invalidate();
            return;
        }
        match id {
            ID_ADM => self.elevate(cx),
            ID_REFRESH => self.reload(true),
            ID_ACT => match self.selected().map(|p| p.kind) {
                Some(Kind::Free) => self.open_dialog(DlgKind::New, cx),
                _ => self.open_volume(),
            },
            ID_EXT => self.open_dialog(DlgKind::Resize, cx),
            i if (ID_LIST..ID_LIST + LIST.len() as Id).contains(&i) => {
                let kind = match LIST[(i - ID_LIST) as usize] {
                    Act::Resize => DlgKind::Resize,
                    Act::Letter => DlgKind::Letter,
                    Act::Label => DlgKind::Label,
                    Act::Format => DlgKind::Format,
                    _ => DlgKind::Delete,
                };
                self.open_dialog(kind, cx);
            }
            i if (ID_SEG..ID_ROW).contains(&i) => self.pick((i - ID_SEG) as usize),
            i if (ID_ROW..ID_NEW_IN_ROW).contains(&i) => self.pick((i - ID_ROW) as usize),
            i if (ID_NEW_IN_ROW..ID_SVC).contains(&i) => {
                self.pick((i - ID_NEW_IN_ROW) as usize);
                self.open_dialog(DlgKind::New, cx);
            }
            i if i >= ID_SVC => {
                // the row of service partitions selects the first of them on its disk
                let disk = self.layout.disks.get((i - ID_SVC) as usize);
                if let Some(k) = disk.and_then(|d| d.parts.iter().find(|p| p.is_service())).map(|p| p.key) {
                    self.select(k);
                }
            }
            _ => {}
        }
        cx.invalidate();
    }

    fn double(&mut self, id: Id, cx: &mut Cx) {
        if self.dlg.is_none() && ((ID_SEG..ID_NEW_IN_ROW).contains(&id)) {
            match self.selected().map(|p| p.kind) {
                Some(Kind::Free) => self.open_dialog(DlgKind::New, cx),
                Some(Kind::Volume) => self.open_volume(),
                _ => {}
            }
        }
        cx.invalidate();
    }

    fn wheel(&mut self, _id: Option<Id>, _dx: f32, dy: f32, _m: Mods, cx: &mut Cx) {
        if self.dlg.is_none() {
            let now = now_ms();
            let p = cx.pointer;
            let _ = scroll::wheel(&mut self.left, p, dy, 48.0, now) || scroll::wheel(&mut self.right, p, dy, 40.0, now);
        }
        cx.invalidate();
    }

    fn key(&mut self, vk: u32, m: Mods, cx: &mut Cx) -> bool {
        if self.dlg.is_some() {
            let used = self.dialog_key(vk, m, cx);
            cx.invalidate();
            return used;
        }
        let on_button = cx.focus.is_some_and(|f| !(ID_SEG..ID_SVC + 64).contains(&f) && f != ID_LEFT);
        let used = match vk {
            VK_F5 => {
                self.reload(true);
                true
            }
            VK_UP | VK_LEFT | VK_DOWN | VK_RIGHT | VK_HOME | VK_END if !on_button => {
                self.step(match vk {
                    VK_UP | VK_LEFT => -1,
                    VK_DOWN | VK_RIGHT => 1,
                    VK_HOME => isize::MIN,
                    _ => isize::MAX,
                });
                true
            }
            VK_ENTER if !on_button => {
                match self.selected().map(|p| p.kind) {
                    Some(Kind::Free) => self.open_dialog(DlgKind::New, cx),
                    Some(Kind::Volume) => self.open_volume(),
                    _ => {}
                }
                true
            }
            VK_DELETE if !on_button && self.allowed(Act::Delete).is_ok() => {
                self.open_dialog(DlgKind::Delete, cx);
                true
            }
            VK_F2 if self.allowed(Act::Label).is_ok() => {
                self.open_dialog(DlgKind::Label, cx);
                true
            }
            _ => false,
        };
        if used {
            cx.invalidate();
        }
        used
    }

    fn text(&mut self, s: &str, cx: &mut Cx) {
        let now = now_ms();
        if let Some(id) = cx.focus.filter(|f| matches!(*f, ID_D_SIZE | ID_D_CONFIRM | ID_D_TEXT)) {
            if let Some(tf) = self.field_of(id) {
                field::text(tf, s, now);
            }
            self.edited(id);
            cx.invalidate();
        }
    }

    fn message(&mut self, msg: u32, _wp: usize, _lp: isize, cx: &mut Cx) {
        if msg == MSG
            && let Some(j) = self.jobs.as_ref()
        {
            let got = j.post.take();
            self.take(got, cx);
        } else if msg == system::DEVICE {
            // drives come and go in bursts: read once it has been quiet for a moment
            self.settle_at = now_ms() + u64::from(SETTLE_MS);
            cx.wake_in(SETTLE_MS);
        }
        cx.invalidate();
    }

    fn wake(&mut self, cx: &mut Cx) {
        if self.settle_at != 0 {
            let now = now_ms();
            if now >= self.settle_at {
                self.settle_at = 0;
                self.reload(false);
            } else {
                cx.wake_in((self.settle_at - now) as u32);
            }
        }
    }
}
