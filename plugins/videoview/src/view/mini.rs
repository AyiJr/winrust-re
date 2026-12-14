//! Step 2.2. The mini player's chrome: the dim layer, the buttons, the time and the progress line.
//!
//! `draw` paints into `lay.mini` (`None`: not the mini player): the progress line always, the rest while
//! `p.mini_chrome_visible()`; `look::mini` has the numbers. What it does not name as an item drags the window.
//!
//! The buttons are named whether the layer shows or not, as the mockup's take the pointer at any opacity (`VP:242-247`): the
//! pointer over the window is what brings the layer up. Close is the host's `WIN_CLOSE`.
use winrust_ui::{
    frame::{Frame, Id, WIN_CLOSE},
    gfx::{Align, Canvas, Rect},
};

use super::top::{self, Round};
use super::{Art, Ev, Layout, ids};
use crate::look::{self, controls as ck, icon, mini as lk};
use crate::model::Player;
use crate::time;
use crate::types::{Cmd, rule};

/// "Back to full player", at the top left.
const EXPAND: Id = ids::MINI;
const BACK: Id = ids::MINI + 1;
const PLAY: Id = ids::MINI + 2;
const FORWARD: Id = ids::MINI + 3;

// the tweens: of the layer (keyed by `ids::MINI`) and of a button (keyed by its id); slot 1 and 255 are the frame's own
const SLOT_FADE: u8 = 2;
const SLOT_HOVER: u8 = 3;
const SLOT_PRESS: u8 = 4;

// look: the height of the time's one line (12 px Inter at its normal line height)
const TIME_H: f32 = 15.0;

/// Where the three buttons of the middle are in the mini window `m`: back, play, forward (`VP:242-245`).
fn transport(m: Rect) -> [Rect; 3] {
    let w = 2.0 * (ck::BUTTON + lk::GAP) + ck::PLAY;
    let x = m.cx() - w / 2.0;
    let small = |x: f32| Rect::new(x, m.cy() - ck::BUTTON / 2.0, ck::BUTTON, ck::BUTTON);
    [small(x), Rect::new(x + ck::BUTTON + lk::GAP, m.cy() - ck::PLAY / 2.0, ck::PLAY, ck::PLAY), small(x + w - ck::BUTTON)]
}

/// The two corner buttons: expand and close (`VP:246-247`).
fn corners(m: Rect) -> [Rect; 2] {
    let wb = look::top::WB;
    [Rect::new(m.x + lk::CORNER, m.y + lk::CORNER, wb, wb), Rect::new(m.x + m.w - lk::CORNER - wb, m.y + lk::CORNER, wb, wb)]
}

/// "04:37 / 12:48", or the time left before the slash when the time button was set so (`VP:248`, `VP:550`).
fn time_text(p: &Player) -> String {
    let t = p.t.min(p.duration);
    let a = if p.remaining { time::remaining(t, p.duration) } else { time::time(t) };
    format!("{a} / {}", time::time(p.duration))
}

/// How much of the file is played, 0..=1.
fn played(p: &Player) -> f32 {
    if p.duration > 0.0 { (p.t / p.duration).clamp(0.0, 1.0) as f32 } else { 0.0 }
}

/// A `.cb` button with a stroked icon: the 10 s jumps (`VP:21-23`).
fn jump_button(c: &mut Canvas<'_>, f: &mut Frame<'_>, id: Id, r: Rect, d: &'static str) {
    let hot = f.focusable(id, r);
    f.hand();
    let hover = f.tween(id, SLOT_HOVER, f32::from(f.hover == Some(id)), ck::HOVER_MS, look::EASE_CSS);
    let press = f.tween(id, SLOT_PRESS, f32::from(f.press == Some(id)), ck::PRESS_MS, look::EASE);
    c.transformed(r.cx(), r.cy(), 1.0 - (1.0 - ck::PRESS_SCALE) * press, 0.0, 0.0, |c| {
        c.fill(r, ck::BUTTON_RADIUS, ck::BG_HOVER.fade(hover));
        c.icon(d, (r.cx(), r.cy()), ck::JUMP_ICON.0, ck::JUMP_ICON.1, ck::ICON.mix(ck::ICON_HOVER, hover), 0.0);
    });
    top::focus_ring(c, r, ck::BUTTON_RADIUS, hot);
}

/// The `.pp` button: white and round, with play, pause, or at the end of the file the replay arrow (`VP:26-28`, `VP:548`).
fn play_button(c: &mut Canvas<'_>, f: &mut Frame<'_>, r: Rect, p: &Player) {
    let hot = f.focusable(PLAY, r);
    f.hand();
    let hover = f.tween(PLAY, SLOT_HOVER, f32::from(f.hover == Some(PLAY)), ck::PLAY_MS, look::EASE);
    let press = f.tween(PLAY, SLOT_PRESS, f32::from(f.press == Some(PLAY)), ck::PLAY_MS, look::EASE);
    let k = 1.0 + (ck::PLAY_HOVER_SCALE - 1.0) * hover * (1.0 - press) - (1.0 - ck::PLAY_PRESS_SCALE) * press;
    let d = if p.ended {
        icon::REPLAY
    } else if p.playing {
        icon::PAUSE
    } else {
        icon::PLAY
    };
    c.transformed(r.cx(), r.cy(), k, 0.0, 0.0, |c| {
        c.circle(r.cx(), r.cy(), r.w / 2.0, ck::PLAY_BG);
        c.glyph(d, (r.cx(), r.cy()), ck::PLAY_GLYPH, look::ON_WHITE);
    });
    top::focus_ring(c, r, r.w / 2.0, hot);
}

pub fn draw(c: &mut Canvas<'_>, f: &mut Frame<'_>, lay: &Layout, p: &Player, _art: &Art) {
    let Some(m) = lay.mini else { return };
    let video = p.has_video();
    // with no video there is no layer in the mockup (`VP:556`); the two corner buttons stay, or the window could not be left by
    // the pointer
    let shown = f.tween(ids::MINI, SLOT_FADE, f32::from(!video || p.mini_chrome_visible()), lk::FADE_MS, look::EASE_CSS);
    let (corner, mid) = (corners(m), transport(m));
    let expand = t!("Развернуть плеер", "Back to full player", ja: "通常のプレーヤーに戻る", pt: "Voltar ao reprodutor completo", zh: "返回完整播放器");
    if shown <= 0.001 {
        // a hidden layer draws nothing, and its buttons still take the pointer
        for (id, r) in [(BACK, mid[0]), (PLAY, mid[1]), (FORWARD, mid[2]), (EXPAND, corner[0]), (WIN_CLOSE, corner[1])] {
            f.focusable(id, r);
            f.hand();
        }
    }
    c.faded(shown, |c| {
        if video {
            c.fill(m, 0.0, lk::SCRIM);
            jump_button(c, f, BACK, mid[0], icon::BACK);
            play_button(c, f, mid[1], p);
            jump_button(c, f, FORWARD, mid[2], icon::FORWARD);
            let at = Rect::new(m.x + lk::TIME_INSET, m.y + m.h - lk::TIME_INSET - TIME_H, (m.w - 2.0 * lk::TIME_INSET).max(0.0), TIME_H);
            top::shadowed(c, &time_text(p), at, lk::TIME_FONT, look::on(1.0), lk::TIME_SHADOW, Align::Start);
        }
        let kind = if video { Round::Glass } else { Round::Plain };
        top::round_button(c, f, EXPAND, corner[0], icon::EXPAND, expand, kind);
        top::round_button(c, f, WIN_CLOSE, corner[1], icon::WIN_CLOSE, top::close_tip(), kind);
    });
    if video {
        // over the layer, and there whether it shows or not (`VP:250`)
        let line = Rect::new(m.x, m.y + m.h - lk::PROGRESS_H, m.w, lk::PROGRESS_H);
        c.fill(line, 0.0, lk::PROGRESS_BG);
        c.fill(Rect::new(line.x, line.y, line.w * played(p), line.h), 0.0, look::accent());
    }
}

pub fn hit(id: Id, ev: Ev, _lay: &Layout, _p: &Player) -> Option<Cmd> {
    let Ev::Click { .. } = ev else { return None };
    match id {
        EXPAND => Some(Cmd::ToggleMini),
        BACK => Some(Cmd::Jump(-rule::JUMP)),
        PLAY => Some(Cmd::PlayPause),
        FORWARD => Some(Cmd::Jump(rule::JUMP)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{demo, layout};
    use super::*;

    const MINI: (f32, f32) = look::window::MINI;

    #[test]
    fn the_buttons_stand_in_the_middle_and_in_the_two_upper_corners() {
        let m = Rect::new(0.0, 0.0, 400.0, 225.0);
        // 36 + 10 + 48 + 10 + 36 across, about the middle
        assert_eq!(transport(m), [Rect::new(130.0, 94.5, 36.0, 36.0), Rect::new(176.0, 88.5, 48.0, 48.0), Rect::new(234.0, 94.5, 36.0, 36.0)]);
        assert_eq!(corners(m), [Rect::new(10.0, 10.0, 28.0, 28.0), Rect::new(362.0, 10.0, 28.0, 28.0)]);
        // what the frame names is exactly these, paused and playing alike: the pointer over the window brings the layer up
        for state in ["mini", "mini-playing"] {
            let mut all: Vec<(Id, Rect)> = top::items(state, MINI).into_iter().filter(|(id, _)| *id < 0 || *id >= ids::MINI).collect();
            all.sort_by_key(|(id, _)| *id);
            let (c, t) = (corners(m), transport(m));
            assert_eq!(all, [(WIN_CLOSE, c[1]), (EXPAND, c[0]), (BACK, t[0]), (PLAY, t[1]), (FORWARD, t[2])], "{state}");
        }
        // a normal window has none of it
        assert!(top::items("paused", look::window::SOLO).iter().all(|(id, _)| !(ids::MINI..ids::MINI + 1000).contains(id)));
    }

    #[test]
    fn each_button_is_its_command() {
        let (p, lay) = (demo::player("mini"), layout(MINI, &demo::player("mini"), 1_000_000));
        let click = Ev::Click { x: 0.0, y: 0.0 };
        assert_eq!(hit(EXPAND, click, &lay, &p), Some(Cmd::ToggleMini));
        assert_eq!(hit(BACK, click, &lay, &p), Some(Cmd::Jump(-10.0)));
        assert_eq!(hit(PLAY, click, &lay, &p), Some(Cmd::PlayPause));
        assert_eq!(hit(FORWARD, click, &lay, &p), Some(Cmd::Jump(10.0)));
        // only a click, and only a button
        for ev in [Ev::Down { x: 0.0, y: 0.0 }, Ev::Up, Ev::Double, Ev::Wheel { dy: 1.0 }] {
            assert_eq!(hit(PLAY, ev, &lay, &p), None, "{ev:?}");
        }
        assert_eq!(hit(ids::MINI + 4, click, &lay, &p), None);
    }

    #[test]
    fn the_time_and_the_line_follow_the_position() {
        let mut p = demo::player("mini");
        assert_eq!((time_text(&p).as_str(), played(&p)), ("04:37 / 12:48", (277.0_f64 / 768.0) as f32));
        p.remaining = true;
        assert_eq!(time_text(&p), "−08:11 / 12:48");
        // nothing known of the file yet: an empty line, not a division by nothing
        p.duration = 0.0;
        assert_eq!((time_text(&p).as_str(), played(&p)), ("−00:00 / 00:00", 0.0));
    }
}
