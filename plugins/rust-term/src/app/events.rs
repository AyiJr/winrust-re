//! The window's side of the terminal: the events of `winrust-ui` (pointer, wheel, keys, text, messages of the session threads) become what
//! the model does. Nothing here knows of an `HWND`.
use winrust_ui::core::App;
use winrust_ui::frame::{Button, Cx, Frame, Id, Mods};
use winrust_ui::gfx::{Canvas, Rect};
use winrust_ui::widgets::overlay::MenuItem;

use super::actions::Action;
use super::draw::{CAPTION_H, ID_BAR, ID_NEWTAB, ID_PICKER, ID_TAB, ID_TAB_X, ID_VIEW, MAX_TABS};
use super::model::{MSG_OUTPUT, MSG_PROFILES, TAG_PICKER, Terminal};

/// What a render opens before it takes the picture (the shell picker of the design).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hook {
    None,
    Picker,
}

impl Terminal {
    /// The picker of the shells: the design's "New tab with" menu, one row for each profile with the key that opens it.
    fn open_picker(&mut self, cx: &mut Cx) {
        self.refresh_profiles();
        let items: Vec<MenuItem> = self
            .profiles
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let mut it = MenuItem::new(if i == self.default { format!("{} \u{b7} default", p.name) } else { p.name.clone() }).icon("M5 7l5 5-5 5M12 17h7").value(i);
                let hint = Action::NewTab(Some(i)).hint();
                if !hint.is_empty() {
                    it = it.kbd(hint);
                }
                it
            })
            .collect();
        let at = self.geo.picker;
        cx.menu(TAG_PICKER, items, Rect::new(at.x - 30.0, at.y, at.w + 30.0, at.h));
    }
}

fn trace(s: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(r"C:\Users\Alex\AppData\Local\Temp\rsterm\trace.log") {
        let _ = writeln!(f, "{} {s}", winrust_ui::anim::now_ms());
    }
}

impl App for Terminal {
    fn title(&self) -> String {
        "Terminal".to_owned()
    }

    fn caption_height(&self) -> f32 {
        CAPTION_H
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        trace(&format!("paint now={} active_at={}", f.now, self.active_at));
        self.paint(c, f);
        trace(&format!("  due={:?}", f.mo.due));
    }

    fn demo_clicks(&self) -> Vec<Id> {
        if self.hook == Hook::Picker { vec![ID_PICKER] } else { Vec::new() }
    }

    fn down(&mut self, id: Id, b: Button, x: f32, y: f32, cx: &mut Cx) {
        if id == ID_VIEW {
            self.view_down(b, x, y, cx.mods.ctrl, cx.mods.shift, cx);
        } else if id == ID_BAR && b == Button::Left {
            let top = self.geo.bar.y + self.geo.thumb.0;
            let on_thumb = y >= top && y <= top + self.geo.thumb.1;
            self.bar_grab = if on_thumb { y - top } else { self.geo.thumb.1 / 2.0 };
            if let Some(t) = self.tab_mut() {
                t.bar_held = true;
            }
            self.bar_to(y, self.bar_grab);
        }
        cx.invalidate();
    }

    fn drag(&mut self, id: Id, x: f32, y: f32, cx: &mut Cx) {
        if id == ID_VIEW {
            self.view_drag(x, y, cx.mods.ctrl, cx.mods.shift, cx);
        } else if id == ID_BAR {
            self.bar_to(y, self.bar_grab);
            cx.invalidate();
        }
    }

    fn release(&mut self, id: Id, cx: &mut Cx) {
        if id == ID_VIEW {
            let (x, y) = cx.pointer.unwrap_or_default();
            self.view_up(x, y, cx.mods.ctrl, cx.mods.shift, cx);
        } else if id == ID_BAR
            && let Some(t) = self.tab_mut()
        {
            t.bar_held = false;
            cx.invalidate();
        }
    }

    fn click(&mut self, id: Id, b: Button, _x: f32, _y: f32, cx: &mut Cx) {
        if (ID_TAB..ID_TAB + MAX_TABS as Id).contains(&id) {
            let i = (id - ID_TAB) as usize;
            match b {
                Button::Left => self.go_tab(i, cx),
                Button::Middle => self.close_tab(i, cx),
                Button::Right => {}
            }
        } else if (ID_TAB_X..ID_TAB_X + MAX_TABS as Id).contains(&id) && b == Button::Left {
            self.close_tab((id - ID_TAB_X) as usize, cx);
        } else if id == ID_NEWTAB && b == Button::Left {
            self.run(Action::NewTab(None), cx);
        } else if id == ID_PICKER && b == Button::Left {
            self.open_picker(cx);
        }
    }

    fn wheel_at(&mut self, _id: Option<Id>, x: f32, y: f32, _dx: f32, dy: f32, mods: Mods, cx: &mut Cx) {
        if y >= CAPTION_H {
            self.wheel(x, y, dy, mods.ctrl, mods.shift, cx);
        }
    }

    fn key(&mut self, vk: u32, mods: Mods, cx: &mut Cx) -> bool {
        let alt = cx.alt;
        self.press(vk, mods.ctrl, mods.shift, alt, cx)
    }

    fn text(&mut self, s: &str, cx: &mut Cx) {
        self.type_text(s, cx);
    }

    fn command(&mut self, tag: u32, choice: usize, cx: &mut Cx) {
        if tag == TAG_PICKER {
            self.run(Action::NewTab(Some(choice)), cx);
        }
    }

    fn message(&mut self, msg: u32, wp: usize, _lp: isize, cx: &mut Cx) {
        trace(&format!("message {msg:x} {wp}"));
        match msg {
            MSG_OUTPUT => self.output(wp as u32, cx),
            MSG_PROFILES => self.refresh_profiles(),
            _ => {}
        }
    }

    fn start(&mut self, hwnd: isize) {
        self.hwnd.store(hwnd, std::sync::atomic::Ordering::SeqCst);
        self.be.set_window(hwnd);
        // output that came before the window could be told is taken in now
        let mut cx = Cx::default();
        self.output_all(&mut cx);
    }
}
