//! Step 2.2. The title overlay over the picture: the app tile, the file name, "1 of 5", the chips and the round window buttons.
//!
//! `draw` paints into `lay.top` (the gradient, the tile, the title row; `look::top`), faded and slid by `lay.ui`. `draw_buttons` is
//! called last of all, so the buttons stay over the side panel: it draws `lay.win_buttons()` of them at `lay.win_button(i)` and names
//! them `WIN_MIN`, `WIN_MAX`, `WIN_CLOSE` (the host acts on those); the one button of full screen is this part's own item and its
//! `hit` answers `Cmd::ToggleFull`.
use winrust_ui::{
    frame::{Frame, Id},
    gfx::Canvas,
};

use super::{Art, Ev, Layout};
use crate::model::Player;
use crate::types::Cmd;

pub fn draw(_c: &mut Canvas<'_>, _f: &mut Frame<'_>, _lay: &Layout, _p: &Player, _art: &Art) {}

/// The window buttons, over everything.
pub fn draw_buttons(_c: &mut Canvas<'_>, _f: &mut Frame<'_>, _lay: &Layout, _p: &Player, _art: &Art) {}

pub fn hit(_id: Id, _ev: Ev, _lay: &Layout, _p: &Player) -> Option<Cmd> {
    None
}
