//! The command palette and the shell picker without a window: they open, take every key, narrow, run what is picked and close.
use winrust_ui::core::App;
use winrust_ui::frame::{Button, Cx};

use super::actions::Action;
use super::draw::ID_COMMANDS;
use super::input::*;
use super::over::{ID_OVER_BACK, Over};
use super::paint_palette::ID_PAL_ROW;
use super::picker::ID_PICK_ROW;
use super::tests::{REPO, T, toasts};

fn ready() -> T {
    let mut w = T::blocks();
    w.prompt(REPO);
    w
}

/// The labels the palette shows now, in its order.
fn labels(w: &T) -> Vec<String> {
    let (all, shown) = w.t.palette_rows();
    shown.iter().map(|&(i, _)| all[i].label.clone()).collect()
}

#[test]
fn ctrl_shift_p_opens_the_palette_with_the_designs_commands_first() {
    let mut w = ready();
    assert!(w.key('P' as u32, true, true));
    assert!(matches!(w.t.over, Some(Over::Palette(_))));
    assert_eq!(
        &labels(&w)[..9],
        ["New tab", "Split pane right", "Find in output", "Clear the screen", "Search history", "Bigger text", "Smaller text", "Close pane", "New tab: PowerShell 7"]
    );
    assert!(w.key('P' as u32, true, true), "the same keys close it");
    assert!(w.t.over.is_none());
}

#[test]
fn what_is_typed_narrows_the_list_and_enter_runs_the_first_row() {
    let mut w = ready();
    w.t.run(Action::Palette, &mut Cx::default());
    w.t.type_text("split", &mut Cx::default());
    assert_eq!(labels(&w), ["Split pane right"]);
    assert!(w.t.tabs[0].composer.is_empty(), "the composer does not get what is typed");
    assert!(w.key(VK_RETURN, false, false));
    assert!(w.t.over.is_none());
    assert_eq!(w.t.tabs[0].panes.len(), 2);
}

#[test]
fn the_arrows_wrap_round_and_escape_closes_without_running_anything() {
    let mut w = ready();
    w.t.run(Action::Palette, &mut Cx::default());
    let n = labels(&w).len();
    assert!(w.key(VK_UP, false, false));
    let Some(Over::Palette(p)) = &w.t.over else { panic!() };
    assert_eq!(p.sel, n - 1, "up from the first row is the last");
    assert!(w.key(VK_ESCAPE, false, false));
    assert!(w.t.over.is_none() && w.t.tabs.len() == 1);
    assert!(w.written(0).is_empty(), "no key reached the shell");
}

#[test]
fn find_from_the_palette_gives_the_find_bar_the_keys() {
    let mut w = ready();
    w.t.run(Action::Palette, &mut Cx::default());
    w.t.type_text("find", &mut Cx::default());
    w.key(VK_RETURN, false, false);
    assert!(w.t.over.is_none() && w.t.finding());
}

#[test]
fn a_shell_made_the_default_opens_new_tabs_and_is_not_offered_again() {
    let mut w = ready();
    w.t.run(Action::Palette, &mut Cx::default());
    assert!(!labels(&w).contains(&"Make default: PowerShell 7".to_owned()), "it is the default already");
    w.t.type_text("default: command", &mut Cx::default());
    let mut cx = Cx::default();
    w.t.press(VK_RETURN, false, false, false, &mut cx);
    assert_eq!(toasts(&cx), ["Command Prompt opens in new tabs"]);
    w.t.run(Action::NewTab(None), &mut Cx::default());
    assert_eq!(w.t.tabs[1].profile.short, "cmd");
}

#[test]
fn a_click_on_a_row_runs_it_and_a_click_outside_closes() {
    let mut w = ready();
    let mut cx = Cx::default();
    w.t.click(ID_COMMANDS, Button::Left, 0.0, 0.0, &mut cx);
    assert!(matches!(w.t.over, Some(Over::Palette(_))), "the caption's Commands opens it");
    w.t.down(ID_OVER_BACK, Button::Left, 5.0, 300.0, &mut cx);
    assert!(w.t.over.is_none());
    w.t.run(Action::Palette, &mut cx);
    w.t.down(ID_PAL_ROW + 1, Button::Left, 600.0, 200.0, &mut cx);
    assert!(w.t.over.is_none() && w.t.tabs[0].panes.len() == 2, "the second row splits the pane");
}

#[test]
fn the_list_offers_what_the_window_can_do_now() {
    let mut w = ready();
    w.t.run(Action::Palette, &mut Cx::default());
    let l = labels(&w);
    assert!(!l.iter().any(|s| s == "Next pane" || s == "Start the shell again" || s == "Next tab"));
    w.t.over = None;
    w.t.run(Action::Split, &mut Cx::default());
    w.t.open_tab(None, None, &mut Cx::default());
    w.t.go_tab(0, &mut Cx::default());
    w.t.run(Action::Palette, &mut Cx::default());
    let l = labels(&w);
    assert!(l.iter().any(|s| s == "Next pane") && l.iter().any(|s| s == "Next tab"));
}

#[test]
fn the_picker_opens_a_tab_with_the_shell_picked_and_its_last_row_splits() {
    let mut w = ready();
    let mut cx = Cx::default();
    w.t.open_picker(&mut cx);
    assert!(matches!(w.t.over, Some(Over::Picker(_))));
    // down twice from nothing selected: the second shell
    w.key(VK_DOWN, false, false);
    w.key(VK_DOWN, false, false);
    w.key(VK_RETURN, false, false);
    assert!(w.t.over.is_none());
    assert_eq!((w.t.tabs.len(), w.t.tabs[1].profile.short.as_str()), (2, "powershell"));
    w.t.go_tab(0, &mut cx);
    w.t.open_picker(&mut cx);
    let split_row = w.t.profiles.len();
    w.t.down(ID_PICK_ROW + split_row as i32, Button::Left, 300.0, 280.0, &mut cx);
    assert_eq!(w.t.tabs[0].panes.len(), 2);
    w.t.open_picker(&mut cx);
    w.key(VK_ESCAPE, false, false);
    assert!(w.t.over.is_none());
}
