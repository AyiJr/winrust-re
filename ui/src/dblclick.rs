//! What makes two clicks a double click: the system's time and rectangle, measured from press to press as Windows measures them,
//! on the time the messages were posted. A window that was busy (a folder being read, a frame being made) handles the second click
//! late; that is no reason to lose the double click.
use crate::frame::{Button, Id};

/// The system's limits: the time between two presses and how far the pointer may wander (DIPs, either way from the first press).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoubleClick {
    pub ms: u64,
    pub dx: f32,
    pub dy: f32,
}

impl DoubleClick {
    /// Windows' defaults (500 ms, a 4 by 4 pixel rectangle around the first press), and never less room than this: a hand is not steadier
    /// on a screen with a smaller rectangle.
    pub const DEFAULT: Self = Self { ms: 500, dx: 4.0, dy: 4.0 };
}

impl Default for DoubleClick {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A completed click: where and when it went down, and when the window got to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Click {
    pub id: Id,
    pub b: Button,
    /// When the press was posted (a message sent by hand, as a test does, carries the time of some older message instead).
    pub at: u64,
    /// When the window handled it.
    pub seen: u64,
    pub x: f32,
    pub y: f32,
}

/// How long a busy window may have kept the clicks waiting for the time they were posted at to count, ms: a stale time on a message
/// sent by hand must not make two clicks a minute apart a double click.
const LATE: u64 = 3_000;

/// Whether `now` is the second click of a double click that began with `prev`: the same item, the same button, near enough and soon
/// enough. Soon enough is the time the presses were posted at, or, as it was before, the time the window handled them: a window that
/// was busy handles both at once, long after the user made them, and a double click is never lost to that.
#[must_use]
pub fn is_double(prev: Option<Click>, now: Click, lim: DoubleClick) -> bool {
    prev.is_some_and(|p| {
        let (posted, seen) = (now.at.saturating_sub(p.at), now.seen.saturating_sub(p.seen));
        p.id == now.id && p.b == now.b && (seen <= lim.ms || (posted <= lim.ms && seen <= lim.ms + LATE)) && (now.x - p.x).abs() <= lim.dx && (now.y - p.y).abs() <= lim.dy
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(id: Id, t: u64, x: f32, y: f32) -> Click {
        Click { id, b: Button::Left, at: t, seen: t, x, y }
    }

    #[test]
    fn two_presses_on_one_item_within_the_time_and_the_rectangle_are_a_double_click() {
        let d = DoubleClick::DEFAULT;
        assert!(is_double(Some(at(7, 1000, 50.0, 50.0)), at(7, 1400, 52.0, 49.0), d));
        assert!(is_double(Some(at(7, 1000, 50.0, 50.0)), at(7, 1500, 54.0, 54.0), d), "the edge of the time and of the rectangle is inside");
    }

    #[test]
    fn too_late_too_far_another_item_another_button_or_nothing_before_is_no_double_click() {
        let d = DoubleClick::DEFAULT;
        let first = Some(at(7, 1000, 50.0, 50.0));
        assert!(!is_double(first, at(7, 1501, 50.0, 50.0), d), "after the time");
        assert!(!is_double(first, at(7, 1100, 54.5, 50.0), d), "outside the rectangle");
        assert!(!is_double(first, at(8, 1100, 50.0, 50.0), d), "another row");
        assert!(!is_double(first, Click { b: Button::Right, ..at(7, 1100, 50.0, 50.0) }, d), "another button");
        assert!(!is_double(Some(Click { b: Button::Right, ..at(7, 1000, 50.0, 50.0) }), at(7, 1100, 50.0, 50.0), d), "a right click before a left one");
        assert!(!is_double(None, at(7, 1100, 50.0, 50.0), d));
    }

    #[test]
    fn a_busy_window_loses_no_double_click_and_a_stale_time_makes_none() {
        let d = DoubleClick::DEFAULT;
        // posted 300 ms apart, handled 1.2 s apart (the window was reading a folder): a double click
        let first = Some(Click { seen: 5000, ..at(7, 1000, 50.0, 50.0) });
        assert!(is_double(first, Click { seen: 6200, ..at(7, 1300, 50.0, 50.0) }, d));
        // the same posted times, handled a minute apart: the times were stale, the clicks were not close
        assert!(!is_double(first, Click { seen: 65_000, ..at(7, 1300, 50.0, 50.0) }, d));
        // posted far apart but handled together (it was the first that waited): as it has always been, a double click
        assert!(is_double(Some(Click { seen: 5000, ..at(7, 100, 50.0, 50.0) }), Click { seen: 5100, ..at(7, 1300, 50.0, 50.0) }, d));
    }

    #[test]
    fn the_systems_own_time_is_used_not_a_fixed_one() {
        let slow = DoubleClick { ms: 900, ..DoubleClick::DEFAULT };
        let fast = DoubleClick { ms: 200, ..DoubleClick::DEFAULT };
        let first = Some(at(7, 1000, 50.0, 50.0));
        assert!(is_double(first, at(7, 1800, 50.0, 50.0), slow), "a user who set 900 ms double clicks in 800");
        assert!(!is_double(first, at(7, 1800, 50.0, 50.0), DoubleClick::DEFAULT));
        assert!(!is_double(first, at(7, 1300, 50.0, 50.0), fast));
    }
}
