//! The overlays that take the keys while they are open: the command palette, the shell picker and the settings. One is open at a time;
//! it gets every key and every click (a click outside it closes it), and is drawn over the panes and the caption.
use winrust_ui::frame::{Button, Cx, Frame, Id};
use winrust_ui::gfx::{Canvas, Rect};

use super::paint_settings::{ID_SET_CHIP, ID_SET_PANEL, ID_SET_RESET, MAX_CHIPS, Panel};
use super::palette::Palette;
use super::picker::{ID_PICK_ROW, Picker};
use super::model::Terminal;

/// What lies under an open overlay: a click on it closes the overlay.
pub const ID_OVER_BACK: Id = 710;

pub enum Over {
    Palette(Palette),
    Picker(Picker),
    Settings(Panel),
}

impl Terminal {
    /// A key while an overlay is open: it is the overlay's, whatever it is.
    pub fn over_key(&mut self, vk: u32, ctrl: bool, shift: bool, alt: bool, cx: &mut Cx) {
        // Ctrl+Shift+P closes the palette it opened
        if ctrl && shift && !alt && vk == u32::from(b'P') && matches!(self.over, Some(Over::Palette(_))) {
            self.over = None;
            cx.invalidate();
            return;
        }
        match self.over {
            Some(Over::Palette(_)) => self.palette_key(vk, ctrl, shift, alt, cx),
            Some(Over::Picker(_)) => self.picker_key(vk, ctrl, shift, alt, cx),
            Some(Over::Settings(_)) => {
                // the panel is for the pointer: Esc and Ctrl+, close it
                if !alt && ((vk == super::input::VK_ESCAPE && !ctrl && !shift) || (ctrl && !shift && vk == super::input::VK_OEM_COMMA)) {
                    self.over = None;
                    cx.invalidate();
                }
            }
            None => {}
        }
    }

    /// Typed text while an overlay is open: the palette's field takes it, the picker has no use for it.
    pub fn over_text(&mut self, s: &str, cx: &mut Cx) {
        if matches!(self.over, Some(Over::Palette(_))) {
            self.palette_text(s, cx);
        }
    }

    /// The pointer went down while an overlay is open; true when it was the overlay's.
    pub fn over_down(&mut self, id: Id, b: Button, x: f32, y: f32, cx: &mut Cx) -> bool {
        if self.over.is_none() {
            return false;
        }
        let now = winrust_ui::anim::now_ms();
        match &mut self.over {
            _ if id == ID_OVER_BACK => self.over = None,
            Some(Over::Palette(p)) if id == super::paint_palette::ID_PAL_FIELD && b == Button::Left => p.tf.mouse_down(x, cx.mods.shift, now),
            Some(Over::Palette(_)) if (super::paint_palette::ID_PAL_ROW..super::paint_palette::ID_PAL_ROW + 64).contains(&id) && b == Button::Left => {
                let top = self.palette_mut().map_or(0, |p| p.top);
                self.palette_run(top + (id - super::paint_palette::ID_PAL_ROW) as usize, cx);
            }
            Some(Over::Picker(_)) if (ID_PICK_ROW..ID_PICK_ROW + 32).contains(&id) && b == Button::Left => self.picker_run((id - ID_PICK_ROW) as usize, cx),
            Some(Over::Settings(_)) if id == ID_SET_RESET && b == Button::Left => self.reset_settings(cx),
            Some(Over::Settings(_)) if (ID_SET_CHIP..ID_SET_CHIP + MAX_CHIPS as Id).contains(&id) && b == Button::Left => self.choose((id - ID_SET_CHIP) as usize, cx),
            Some(Over::Settings(p)) if id == winrust_ui::widgets::scroll::bar_id(super::paint_settings::ID_SET_BODY) && b == Button::Left => {
                winrust_ui::widgets::scroll::bar_down(&mut p.scroll, y, now);
            }
            _ => {}
        }
        cx.invalidate();
        true
    }

    /// The open overlay, over everything else in the window.
    pub(super) fn paint_over(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, win: Rect) {
        match self.over {
            Some(Over::Palette(_)) => self.paint_palette(c, f, win),
            Some(Over::Picker(_)) => self.paint_picker(c, f, win),
            Some(Over::Settings(_)) => self.paint_settings(c, f, win),
            None => {
                // the overlays come in from nothing each time they open
                f.tween(super::paint_palette::ID_PAL_FIELD - 1, 3, 0.0, 0, winrust_ui::anim::SPRING);
                f.tween(ID_PICK_ROW - 1, 3, 0.0, 0, winrust_ui::anim::SPRING);
                f.tween(ID_SET_PANEL, 3, 0.0, 0, winrust_ui::anim::SPRING);
            }
        }
    }
}
