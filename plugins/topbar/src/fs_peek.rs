//! The bar over a fullscreen window that is no game: a browser in F11, a video, a presentation. The pointer resting at the bar's
//! edge for half a second brings the bar; it goes again a moment after the pointer has left it (an open panel keeps it). Games
//! keep the screen as before: they park the pointer at the edges all the time (an RTS scrolls the map there), and a bar landing on
//! top could knock one out of fullscreen. `Peek` is the timing (pure, tested); `allowed` asks Windows what is in front.
use std::mem::{size_of, zeroed};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, GetClassNameW, GetClipCursor, GetCursorInfo, GetForegroundWindow, GetSystemMetrics,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

/// How long the pointer rests at the edge before the bar comes (what the owner asked for: half a second).
pub const DWELL_MS: u64 = 500;
/// How long the bar stays after the pointer has left it.
pub const LINGER_MS: u64 = 700;

/// Whether the bar is out over the fullscreen window, and since when the pointer has been at the edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Peek {
    /// The moment the pointer reached the edge (None while it is elsewhere).
    at_edge: Option<u64>,
    /// The last moment something kept the bar out: the pointer over it or an open panel.
    kept: u64,
    on: bool,
}

impl Peek {
    /// One look, on every tick of the fullscreen watch. `allowed`: the window in front is no game; `over`: the pointer is at the
    /// edge (or over the bar while it is out); `keep`: one of the bar's panels is open. Returns whether the bar is out.
    pub fn step(&mut self, now: u64, allowed: bool, over: bool, keep: bool) -> bool {
        if !allowed {
            *self = Self::default();
            return false;
        }
        if self.on {
            if over || keep {
                self.kept = now;
            } else if now.saturating_sub(self.kept) >= LINGER_MS {
                *self = Self::default();
            }
            return self.on;
        }
        if over {
            let since = *self.at_edge.get_or_insert(now);
            if now.saturating_sub(since) >= DWELL_MS {
                (self.on, self.kept) = (true, now);
            }
        } else {
            self.at_edge = None;
        }
        self.on
    }

    /// The fullscreen window is gone: nothing is pending.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The bar is out over the fullscreen window.
    pub fn out(&self) -> bool {
        self.on
    }
}

/// The window classes of common game engines and frameworks (0 A.D. and most indie games are SDL, Minecraft GLFW/LWJGL).
fn game_class(class: &str) -> bool {
    matches!(class, "SDL_app" | "GLFW30" | "LWJGL" | "UnityWndClass" | "UnrealWindow" | "Valve001" | "SFML_Window" | "CryENGINE")
}

/// Does the pointer belong to a game? Hidden (shooters, most games while they play) or held inside a rectangle smaller than the
/// screens (games that keep it in their window).
fn pointer_held(showing: bool, clip: RECT, screens: RECT) -> bool {
    !showing || clip.left > screens.left || clip.top > screens.top || clip.right < screens.right || clip.bottom < screens.bottom
}

/// May the pointer bring the bar over the fullscreen window in front? Not over a game: Windows' own word that a Direct3D game is
/// fullscreen, a pointer a game has hidden or holds, and the window classes of the common engines say so.
pub unsafe fn allowed() -> bool {
    // SAFETY: plain queries about the session, the pointer and the foreground window, each into a buffer of its own size.
    unsafe {
        let mut quns = 0;
        if SHQueryUserNotificationState(&mut quns) >= 0 && quns == QUNS_RUNNING_D3D_FULL_SCREEN {
            return false;
        }
        let mut ci: CURSORINFO = zeroed();
        ci.cbSize = size_of::<CURSORINFO>() as u32;
        let showing = GetCursorInfo(&mut ci) != 0 && ci.flags & CURSOR_SHOWING != 0;
        let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        let screens = RECT { left: x, top: y, right: x + GetSystemMetrics(SM_CXVIRTUALSCREEN), bottom: y + GetSystemMetrics(SM_CYVIRTUALSCREEN) };
        let mut clip = screens;
        if GetClipCursor(&mut clip) == 0 {
            clip = screens;
        }
        if pointer_held(showing, clip, screens) {
            return false;
        }
        let mut cls = [0u16; 64];
        let n = GetClassNameW(GetForegroundWindow(), cls.as_mut_ptr(), 64).max(0) as usize;
        !game_class(&String::from_utf16_lossy(&cls[..n]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_comes_after_half_a_second_at_the_edge() {
        let mut p = Peek::default();
        assert!(!p.step(1000, true, true, false), "the pointer just arrived");
        assert!(!p.step(1250, true, true, false));
        assert!(p.step(1500, true, true, false), "half a second at the edge");
        assert!(p.out());
    }

    #[test]
    fn passing_the_edge_does_not_bring_it() {
        let mut p = Peek::default();
        p.step(1000, true, true, false);
        assert!(!p.step(1250, true, false, false), "the pointer left before the dwell");
        assert!(!p.step(1500, true, true, false), "back at the edge: the dwell starts again");
        assert!(!p.step(1750, true, true, false));
        assert!(p.step(2000, true, true, false));
    }

    #[test]
    fn it_stays_while_the_pointer_is_on_it_or_a_panel_is_open_and_goes_after() {
        let mut p = Peek::default();
        p.step(0, true, true, false);
        assert!(p.step(500, true, true, false));
        assert!(p.step(5000, true, true, false), "the pointer over the bar");
        assert!(p.step(5600, true, false, true), "Start is open");
        assert!(p.step(6200, true, false, false), "the pointer left 600 ms ago");
        assert!(!p.step(6300, true, false, false), "700 ms after: gone");
        assert!(!p.step(6400, true, true, false), "a new dwell is needed");
    }

    #[test]
    fn a_game_in_front_never_brings_it_and_drops_a_bar_that_is_out() {
        let mut p = Peek::default();
        assert!(!p.step(0, false, true, false));
        assert!(!p.step(900, false, true, false), "a game: the pointer at the edge means nothing");
        p.step(1000, true, true, false);
        assert!(p.step(1500, true, true, false));
        assert!(!p.step(1600, false, true, false), "a game took the front: the bar goes at once");
    }

    #[test]
    fn games_are_told_by_their_pointer_and_their_window_class() {
        let screens = RECT { left: -1920, top: 0, right: 2560, bottom: 1440 };
        assert!(!pointer_held(true, screens, screens), "a free, visible pointer: a browser or a video");
        assert!(pointer_held(false, screens, screens), "a hidden pointer");
        assert!(pointer_held(true, RECT { left: 0, top: 0, right: 2560, bottom: 1440 }, screens), "held on one monitor");
        assert!(game_class("SDL_app") && game_class("UnityWndClass") && game_class("UnrealWindow"));
        assert!(!game_class("Chrome_WidgetWin_1") && !game_class("MozillaWindowClass") && !game_class("mpv"));
    }
}
