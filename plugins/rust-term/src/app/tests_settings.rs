//! The settings without a window: a chip changes what it says at once and writes the file, the file is read at the start, and each
//! setting does what its chip promises.
use std::path::Path;

use winrust_ui::core::App;
use winrust_ui::frame::{Button, Cx, Req};

use super::actions::Action;
use super::input::*;
use super::over::Over;
use super::paint_settings::{Choice, ID_SET_CHIP, ID_SET_RESET, groups};
use super::settings::{Flag, Settings};
use super::tests::{BEL, REPO, T, closes};

/// The index of the chip that sets `choice`, as its id counts it.
fn chip(w: &T, choice: Choice) -> i32 {
    let gs = groups(&w.t);
    gs.iter().flat_map(|g| g.rows.iter().flatten()).position(|c| c.choice == choice).expect("a chip for it") as i32
}

/// A click on the chip that sets `choice`, in the open panel.
fn click(w: &mut T, choice: Choice) {
    let i = chip(w, choice);
    w.t.down(ID_SET_CHIP + i, Button::Left, 1000.0, 200.0, &mut Cx::default());
}

fn saved(w: &T) -> Settings {
    Settings::parse(&w.fake.saved.lock().unwrap())
}

#[test]
fn ctrl_comma_opens_the_panel_and_a_chip_is_set_at_once_and_written_down() {
    let mut w = T::blocks();
    assert!(w.key(VK_OEM_COMMA, true, false), "Ctrl+,");
    assert!(matches!(w.t.over, Some(Over::Settings(_))));
    click(&mut w, Choice::Size(15.0));
    assert_eq!((w.t.px, saved(&w).px), (15.0, 15.0));
    click(&mut w, Choice::Flag(Flag::Blink));
    assert!(!w.t.settings.blink && !saved(&w).blink);
    assert!(w.key(VK_ESCAPE, false, false));
    assert!(w.t.over.is_none());
}

#[test]
fn the_file_is_read_at_the_start() {
    let w = T::blocks();
    *w.fake.saved.lock().unwrap() = "text-size=16\nshell=cmd\nhistory-suggestions=off\n".to_owned();
    let mut t = super::model::Terminal::new(w.fake.clone(), (1160.0, 740.0));
    t.load_settings();
    assert_eq!((t.px, t.profiles[t.default].short.as_str()), (16.0, "cmd"));
    t.open_tab(None, None, &mut Cx::default());
    assert_eq!(t.tabs[0].profile.short, "cmd", "new tabs open with the shell of the settings");
    assert!(!t.tabs[0].composer.suggest, "a pane takes the settings that are its own");
}

#[test]
fn the_text_size_keys_change_the_setting() {
    let mut w = T::blocks();
    w.t.run(Action::Zoom(1), &mut Cx::default());
    assert_eq!(saved(&w).px, 14.0);
}

#[test]
fn no_suggestions_and_no_did_you_mean_when_they_are_off() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.t.change(|s| s.ghost = false, &mut Cx::default());
    w.t.type_text("git l", &mut Cx::default());
    assert_eq!(w.t.tabs[0].composer.ghost(), None);
    w.t.tabs[0].composer.clear();
    w.t.change(|s| s.did_you_mean = false, &mut Cx::default());
    w.enter("carg test");
    w.answer("carg test", "carg: The term 'carg' is not recognized as a name of a cmdlet, function, script file, or executable program.\r\n", 1);
    assert_eq!(w.t.rows_now()[0].sug, None);
    assert!(w.key(VK_TAB, false, false));
    assert!(w.t.tabs[0].composer.is_empty(), "Tab has no suggestion to take");
}

#[test]
fn new_tabs_open_in_the_home_folder_when_not_here() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.t.change(|s| s.here = false, &mut Cx::default());
    w.t.run(Action::NewTab(None), &mut Cx::default());
    assert_eq!(w.fake.made.lock().unwrap()[1].cwd.as_deref(), Some(Path::new(super::demo::HOME)));
}

#[test]
fn a_shell_that_exits_well_stays_when_exit_does_not_close() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.t.change(|s| s.exit_closes = false, &mut Cx::default());
    w.fake.end(0, 0);
    w.out(0, "");
    assert_eq!((w.t.tabs.len(), w.t.tabs[0].exit), (1, Some(0)));
}

#[test]
fn closing_with_a_command_running_asks_first_unless_told_not_to() {
    let mut w = T::blocks();
    w.prompt(REPO);
    let mut cx = Cx::default();
    assert!(w.t.close(&mut cx), "nothing runs: it closes");
    w.enter("cargo build");
    w.out(0, &format!("cargo build\r\n\x1b]133;C{BEL}   Compiling\r\n"));
    let mut cx = Cx::default();
    assert!(!w.t.close(&mut cx));
    assert!(cx.reqs.iter().any(|r| matches!(r, Req::Dialog { .. })));
    let mut cx = Cx::default();
    w.t.command(super::model::TAG_CLOSE, 1, &mut cx);
    assert!(closes(&cx) && w.t.close(&mut Cx::default()), "Close in the dialog closes, and is not asked again");
    let mut w = T::blocks();
    w.prompt(REPO);
    w.t.change(|s| s.confirm_close = false, &mut Cx::default());
    w.enter("cargo build");
    w.out(0, &format!("cargo build\r\n\x1b]133;C{BEL}"));
    assert!(w.t.close(&mut Cx::default()));
}

#[test]
fn a_shell_chip_and_the_palette_s_make_default_are_the_same_setting() {
    let mut w = T::blocks();
    w.t.run(Action::Settings, &mut Cx::default());
    click(&mut w, Choice::Shell(2));
    assert_eq!((w.t.default, saved(&w).shell.as_deref()), (2, Some("cmd")));
    w.t.run(Action::MakeDefault(3), &mut Cx::default());
    assert_eq!(saved(&w).shell.as_deref(), Some("Ubuntu"));
}

#[test]
fn reset_puts_everything_back() {
    let mut w = T::blocks();
    w.t.run(Action::Settings, &mut Cx::default());
    click(&mut w, Choice::Flag(Flag::Hints));
    click(&mut w, Choice::Size(18.0));
    w.t.down(ID_SET_RESET, Button::Left, 1100.0, 110.0, &mut Cx::default());
    assert_eq!(w.t.settings, Settings { shell: Some("pwsh".into()), ..Settings::default() });
    assert_eq!(w.t.px, super::model::DEFAULT_PX);
}

#[test]
fn find_tells_capitals_apart_when_asked() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("echo x");
    w.answer("echo x", "Main main MAIN\r\n", 0);
    w.t.change(|s| s.find_case = true, &mut Cx::default());
    w.t.run(Action::Find, &mut Cx::default());
    w.t.type_text("main", &mut Cx::default());
    assert_eq!(w.t.find.as_ref().unwrap().hits.len(), 1);
}
