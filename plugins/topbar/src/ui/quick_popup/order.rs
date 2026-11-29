//! The order of the tiles: a tile pressed and dragged lifts, follows the pointer and lands where the others made room; Alt and
//! an arrow move the focused one a slot.
use super::*;

impl QuickPanel {
    // ---- the order of the tiles ----

    /// Which tiles the machine shows now.
    pub(super) fn shown(&self) -> [bool; 9] {
        std::array::from_fn(|i| self.st.tiles.get(i).is_some_and(|t| !t.hidden))
    }

    /// How many tiles are shown: the slots a tile can be put into.
    pub(super) fn count(&self) -> usize {
        self.present.iter().filter(|&&p| p).count()
    }

    /// The order as it is drawn: the saved one, or, while a tile is carried, the one a drop would make now.
    pub(super) fn drawn_order(&self) -> Order {
        match self.held.filter(|h| h.live) {
            Some(h) => qs_order::moved(&self.order, &self.present, h.tile, h.to),
            None => self.order,
        }
    }

    /// Sends every tile to its slot of the drawn order (but the carried one, which is with the pointer); `snap` puts them
    /// there at once.
    pub(super) fn arrange(&mut self, snap: bool) {
        let order = self.drawn_order();
        let carried = self.held.filter(|h| h.live).map(|h| h.tile);
        let (dur, delay) = anim::timing(style::anim(), 280, 0);
        for i in 0..9 {
            // a hidden tile is not drawn; it waits where the list has it
            let slot = qs_order::slot_of(&order, &self.present, i).unwrap_or_else(|| order.iter().position(|&o| o == i).unwrap_or(i));
            self.slide.rank[i] = slot.min(8) as u32;
            if carried == Some(i) {
                continue;
            }
            let (col, row) = cell(slot);
            if snap {
                self.pos[i].0.snap(col);
                self.pos[i].1.snap(row);
            } else {
                self.pos[i].0.set(col, self.now, dur, delay, SPRING);
                self.pos[i].1.set(row, self.now, dur, delay, SPRING);
            }
        }
    }

    /// Where the carried tile is, as a column and a row: as far from its slot as the pointer is from where it took the
    /// tile, and never outside the grid (the cards below are not a place for a tile).
    pub(super) fn carried(&self, h: &Held) -> (f32, f32) {
        let (col, row) = cell(h.from);
        let rows = self.count().div_ceil(3).max(1);
        ((col + (h.at.0 - h.press.0) / PITCH.0).clamp(0.0, 2.0), (row + (h.at.1 - h.press.1) / PITCH.1).clamp(0.0, (rows - 1) as f32))
    }

    /// The tiles can be picked up: only while they stand in their grid (in the row of icons over the list of devices
    /// they are too small to carry, and Alt with the arrows still moves them).
    fn grid_at_rest(&self) -> bool {
        self.page == Page::Main && !self.slide.open && !self.slide.running(self.now)
    }

    /// The pointer moved to `(x, y)` with the button down on a tile.
    pub(super) fn carry(&mut self, tile: usize, x: f32, y: f32) {
        let Some(mut h) = self.held.filter(|h| h.tile == tile && !h.over) else { return };
        h.at = (x, y);
        if !h.live && qs_order::is_drag(h.press, h.at) && self.grid_at_rest() {
            // past the threshold: the tile leaves the grid; until here the press could still be a click
            h.live = true;
            self.top = Some(tile);
            self.ghost = h.from;
        }
        self.held = Some(h);
        if !h.live {
            return;
        }
        // the pointer is captured, so it can go beyond the box: that calls the drag off
        if x < 0.0 || y < 0.0 || x > self.size.0 || y > self.size.1 {
            self.cancel();
            return;
        }
        let at = grid_rect(self.carried(&h));
        let to = qs_order::drop_slot((at.cx(), at.cy()), (PAD, PAD), PITCH, 3, self.count());
        if to != h.to {
            h.to = to;
            self.held = Some(h);
            self.ghost = to;
            self.arrange(false); // the others make room where it would land
        }
    }

    /// Calls the drag off: the tile glides home from where it is and the others close up again. The button may still be
    /// down; what it does until it comes up is nothing. True if a tile was in the air.
    pub(super) fn cancel(&mut self) -> bool {
        let Some(mut h) = self.held else { return false };
        let was_live = h.live;
        if was_live {
            let (col, row) = self.carried(&h);
            self.pos[h.tile].0.snap(col);
            self.pos[h.tile].1.snap(row);
        }
        h.live = false;
        h.over = true;
        self.held = Some(h);
        self.arrange(false);
        was_live
    }

    /// The button came up on a held tile: a press that stayed on the spot is a click, a drag puts the tile where the others
    /// made room for it.
    pub(super) fn drop_tile(&mut self, cx: &mut Cx) {
        let Some(h) = self.held else { return };
        if h.live {
            // it glides into the slot from where the pointer let it go
            let (col, row) = self.carried(&h);
            self.pos[h.tile].0.snap(col);
            self.pos[h.tile].1.snap(row);
        }
        self.held = None;
        if h.over {
            return;
        }
        if h.live {
            self.reorder(h.tile, h.to);
        } else if !qs_order::is_drag(h.press, h.at) {
            self.host.tile(h.tile, cx);
        }
    }

    /// Puts `tile` into slot `to`, saves the order if it is a new one and lets every tile glide to where it now belongs.
    pub(super) fn reorder(&mut self, tile: usize, to: usize) {
        let new = qs_order::moved(&self.order, &self.present, tile, to);
        if new != self.order {
            self.order = new;
            self.host.reorder(&new);
        }
        self.top = Some(tile);
        self.arrange(false);
    }
}
