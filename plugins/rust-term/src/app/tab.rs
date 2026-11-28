//! A tab: the panes it is divided into and the one that has the keys. A tab holds one pane today (the design's "Split pane right" is the
//! next step); everything a window does to "the tab" it does to the focused pane, which a tab derefs to, so splitting changes this file
//! and the painting, not the model.
use std::ops::{Deref, DerefMut};

use super::pane::Pane;

pub struct Tab {
    pub id: u32,
    pub panes: Vec<Pane>,
    /// The index of the pane that has the keys.
    pub focus: usize,
}

impl Tab {
    #[must_use]
    pub fn new(pane: Pane) -> Self {
        Self { id: pane.id, panes: vec![pane], focus: 0 }
    }

    #[must_use]
    pub fn pane(&self) -> &Pane {
        &self.panes[self.focus.min(self.panes.len() - 1)]
    }

    pub fn pane_mut(&mut self) -> &mut Pane {
        let i = self.focus.min(self.panes.len() - 1);
        &mut self.panes[i]
    }
}

impl Deref for Tab {
    type Target = Pane;
    fn deref(&self) -> &Pane {
        self.pane()
    }
}

impl DerefMut for Tab {
    fn deref_mut(&mut self) -> &mut Pane {
        self.pane_mut()
    }
}
