//! Step 2.2. The mini player's chrome: the dim layer, the buttons, the time and the progress line.
//!
//! `draw` paints into `lay.mini` (`None`: not the mini player): the progress line always, the rest while
//! `p.mini_chrome_visible()`; `look::mini` has the numbers. What it does not name as an item drags the window.
use winrust_ui::{
    frame::{Frame, Id},
    gfx::Canvas,
};

use super::{Art, Ev, Layout};
use crate::model::Player;
use crate::types::Cmd;

pub fn draw(_c: &mut Canvas<'_>, _f: &mut Frame<'_>, _lay: &Layout, _p: &Player, _art: &Art) {}

pub fn hit(_id: Id, _ev: Ev, _lay: &Layout, _p: &Player) -> Option<Cmd> {
    None
}
