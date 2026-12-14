//! Step 2.3. The three popovers: speed, subtitles and audio, and "More".
//!
//! `draw` paints the one that is open (`p.pop`) with its bottom right corner at `lay.pop`, as wide as `look::pop` says and as high
//! as its rows; `hit` answers a row with its command.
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
