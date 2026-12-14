//! Step 2.4. The side panel: the queue and the details.
//!
//! `draw` paints into `lay.side` (`None`: closed) the page `p.side` names; `look::side` has the numbers and `art.thumbs` the rows'
//! pictures. `hit` answers a tab, a row, the Autoplay switch and "Show in folder" with their commands.
use winrust_ui::{
    frame::{Frame, Id},
    gfx::{Canvas, Rect},
};

use super::{Art, Ev, Layout};
use crate::look::{self, side as lk};
use crate::model::Player;
use crate::types::Cmd;

pub fn draw(c: &mut Canvas<'_>, _f: &mut Frame<'_>, lay: &Layout, _p: &Player, _art: &Art) {
    let Some(r) = lay.side else { return };
    c.fill(r, 0.0, look::BAR);
    c.fill(Rect::new(r.x, r.y, 1.0, r.h), 0.0, lk::EDGE);
}

pub fn hit(_id: Id, _ev: Ev, _lay: &Layout, _p: &Player) -> Option<Cmd> {
    None
}
