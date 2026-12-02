//! topbar: something dragged from another window and held over an app button brings that app forward, so the drop can go into it
//! (after upstream #265). An outside drag sends the bar no mouse messages, so the pointer is looked at by a timer: the 1 s tick
//! only notices that the left button is down and starts a fast one, which stops when it comes up. Nothing runs otherwise.
use super::*;

/// How long the pointer must rest on one button.
pub(crate) const HOVER_MS: u64 = 600;
pub(crate) const HOVER_TIMER: usize = 25;
const HOVER_STEP_MS: u32 = 100;

/// The hover of a dragged item over the app buttons: which button the pointer rests on, since when, and whether that button was
/// already brought forward (once per hover).
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub(crate) struct Hover {
    on: Option<(isize, i32)>, // (bar window, button key)
    since: u64,
    fired: bool,
}

impl Hover {
    /// One look at the pointer: `over` is the app button it is on (bar window, key), None when it is on nothing of the kind or no
    /// outside drag is running. True once, when the pointer has rested `HOVER_MS` on the same button; moving to another button or
    /// away starts again.
    pub(crate) fn step(&mut self, now: u64, over: Option<(isize, i32)>) -> bool {
        if self.on != over {
            *self = Hover { on: over, since: now, fired: false };
            return false;
        }
        if self.on.is_some() && !self.fired && now.saturating_sub(self.since) >= HOVER_MS {
            self.fired = true;
            return true;
        }
        false
    }
}

thread_local! {
    static HOVER: Cell<Hover> = const { Cell::new(Hover { on: None, since: 0, fired: false }) };
    static ARMED: Cell<bool> = const { Cell::new(false) }; // HOVER_TIMER runs
    static OWN_PRESS: Cell<bool> = const { Cell::new(false) }; // the left button went down on a bar: not a drag from outside
}

/// The left button went down on a bar (WM_LBUTTONDOWN): this press is the bar's own, whatever it is held over after.
pub(crate) fn own_press() {
    OWN_PRESS.set(true);
}

unsafe fn left_down() -> bool {
    GetAsyncKeyState(VK_LBUTTON as i32) < 0
}

/// From the 1 s tick of the main bar: the left button is down, so a drag may be running; start looking at the pointer.
pub(crate) unsafe fn arm() {
    if !left_down() {
        OWN_PRESS.set(false);
        return;
    }
    if !ARMED.replace(true) {
        SetTimer(BAR.load(Relaxed) as HWND, HOVER_TIMER, HOVER_STEP_MS, None);
    }
}

/// The app button of any bar under the pointer, while an outside drag is on: the left button is down, the press did not start on
/// a bar, no button of ours is being carried, and the bar is what is on top at the pointer.
unsafe fn over_button() -> Option<(isize, i32)> {
    if OWN_PRESS.get() || BUTTON_DRAG.with_borrow(|d| d.is_some()) {
        return None;
    }
    // a window being moved or resized by its title bar is no drag of an item
    let mut gti: GUITHREADINFO = zeroed();
    gti.cbSize = size_of::<GUITHREADINFO>() as u32;
    if GetGUIThreadInfo(0, &mut gti) != 0 && gti.flags & GUI_INMOVESIZE != 0 {
        return None;
    }
    let mut p = POINT { x: 0, y: 0 };
    GetCursorPos(&mut p);
    let top = WindowFromPoint(p);
    let bar = bars::of(top)?;
    ScreenToClient(top, &mut p);
    let key = hit(&bar, p.x, p.y);
    (key >= 1 && bars::serving(top, || btn_at(key)).is_some_and(|b| !b.1.is_empty())).then_some((top as isize, key))
}

/// HOVER_TIMER: one look. Brings the window of the button the pointer has rested on (the group's first, the one in front most
/// recently), unless it is the foreground window already.
pub(crate) unsafe fn tick() {
    if !left_down() {
        KillTimer(BAR.load(Relaxed) as HWND, HOVER_TIMER);
        ARMED.set(false);
        OWN_PRESS.set(false);
        HOVER.set(Hover::default());
        return;
    }
    let mut hover = HOVER.get();
    let fire = hover.step(now_ms(), over_button());
    HOVER.set(hover);
    if let (true, Some((bar, key))) = (fire, hover.on) {
        let w = bars::serving(bar as HWND, || btn_at(key)).and_then(|b| b.1.first().copied());
        if let Some(w) = w.filter(|&w| IsWindow(w) != 0 && GetForegroundWindow() != w) {
            bring(w);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_button_is_brought_forward_once_after_the_pointer_rested_on_it() {
        let mut h = Hover::default();
        let a = Some((1, 3));
        assert!(!h.step(1000, a), "just arrived");
        assert!(!h.step(1100, a));
        assert!(!h.step(1000 + HOVER_MS - 1, a));
        assert!(h.step(1000 + HOVER_MS, a), "rested long enough");
        assert!(!h.step(1000 + HOVER_MS + 100, a), "only once per hover");
        assert!(!h.step(9000, a), "however long it stays");
    }

    #[test]
    fn moving_to_another_button_or_away_starts_again() {
        let mut h = Hover::default();
        assert!(!h.step(0, Some((1, 2))));
        assert!(!h.step(500, Some((1, 3))), "another button: the clock restarts");
        assert!(!h.step(HOVER_MS, Some((1, 3))), "600 ms from the first button does not count");
        assert!(h.step(500 + HOVER_MS, Some((1, 3))));
        assert!(!h.step(2000, None), "away");
        assert!(!h.step(2100, Some((1, 3))), "back on it: a new hover");
        assert!(h.step(2100 + HOVER_MS, Some((1, 3))), "and it brings again");
        assert!(!h.step(5000, Some((2, 3))), "the same key on another bar is another button");
    }

    #[test]
    fn nothing_under_the_pointer_never_fires() {
        let mut h = Hover::default();
        for t in (0..5000).step_by(100) {
            assert!(!h.step(t, None));
        }
    }
}
