//! Step 2.1. The bottom controls: the seek bar, its preview bubble, the buttons and the volume slider.
//!
//! `draw` paints into `lay.controls` (`None`: no video, or the mini player), faded and slid by `lay.ui`; `look::controls` and
//! `look::seekbar` have the numbers, `seek` the bar's arithmetic, `art.preview` the preview's frame. `hit` maps the pointer on the
//! bar to `Cmd::BarDown` / `BarDrag` / `BarUp` and the buttons to their commands.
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
