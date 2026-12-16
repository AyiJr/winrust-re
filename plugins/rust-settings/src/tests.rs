//! Tests of the Settings window without a window: the model, the search, and what a click on each kind of line does, through the same
//! `App` calls the host makes, on the demo source (it records every call that would change the machine, and changes nothing).
//! Nothing here reads or writes the real system: `os()` is the demo source on every thread of `cargo test`.
use super::*;
use crate::{
    more::{Cap, Flag, Gauge, Opt, Who},
    wupage,
    app::{ID_ARR, ID_DLG_KEEP, ID_DLG_REVERT, ID_GACT, ID_HIT, ID_IDENTIFY, ID_MENU_TAB, ID_NAV, ID_PAIR_DLG, ID_PAIR_PIN, ID_PAIR_PRI, ID_PAIR_SCRIM, ID_PAIR_SEC, ID_WALL, P_ACT, P_BODY, P_CTL, P_FIELD, P_MUTE, P_SEG, Settings, TAG_PICK, row_id},
    demo::{self, Demo},
};
use std::rc::Rc;
use winrust_ui::{
    anim,
    core::{App, Core},
    frame::{Button, Cx, Id, Mods, Req},
    gfx::{Gfx, Surface},
    widgets::overlay::MenuItem,
};

// ---------------------------------------------------------------------------------------------------------------------
// helpers

/// The window in a state of the demo, its lines numbered (what a frame does first), and the demo that records what it asks for.
fn win(state: &str) -> (Settings, Rc<Demo>) {
    let (mut s, d) = demo::settings(state);
    s.number_lines();
    (s, d)
}

fn id(s: &Settings, pred: impl Fn(&Line) -> bool, part: Id) -> Id {
    row_id(s.flat_of(pred).expect("the line is on the page"), part)
}

fn click(s: &mut Settings, id: Id) -> Cx {
    let mut cx = Cx::default();
    s.click(id, Button::Left, 0.0, 0.0, &mut cx);
    cx
}

/// A click on a part of the line `pred` picks.
fn press(s: &mut Settings, pred: impl Fn(&Line) -> bool, part: Id) -> Cx {
    let at = id(s, pred, part);
    click(s, at)
}

fn menu(cx: &Cx) -> Option<(u32, Vec<MenuItem>)> {
    cx.reqs.iter().find_map(|r| if let Req::Menu { tag, items, .. } = r { Some((*tag, items.clone())) } else { None })
}

fn toasts(cx: &Cx) -> Vec<String> {
    cx.reqs.iter().filter_map(|r| if let Req::Toast { text, .. } = r { Some(text.clone()) } else { None }).collect()
}

fn invalidated(cx: &Cx) -> bool {
    cx.reqs.iter().any(|r| matches!(r, Req::Invalidate))
}

/// What `choose(op, i)` asks of a fresh demo in `state`: the path every list row went through before the redesign.
fn via_choose(state: &str, op: Op, i: usize) -> Vec<String> {
    let d = Rc::new(Demo::for_state(state));
    os::set_os(d.clone());
    choose(op, i);
    d.log()
}

const P_BODY_FOR_TEST: Id = 0;

mod clicks;
mod exclude;
mod find;
mod menu;
mod model;
mod pairing;
mod second_round;
mod update;
mod window;

use window::Rig;
