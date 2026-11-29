//! WinRust Terminal: a window of `winrust-ui` in the Obsidian design (Terminal.v2.html) on the terminal core of this crate. A pane is a
//! list of command blocks and a composer under them: a command is written in the composer, sent to the shell, and comes back as a block
//! (the shell's own prompt and echo are never shown). A full-screen program, a shell without our integration, and one that did not start
//! show the live grid instead.
//!
//! * `model`: the state and what a key, a click or a message does to it, with no window; `tab`: a tab's panes (one, or two side by
//!   side); `pane`: one session and what the window keeps for it; `select`: the mouse selection of the live grid; `input`: keys and the
//!   mouse as a program reads them; `actions`: what the shortcuts and the palette ask for;
//! * over the panes: `find` (the find bar and its matches), `over` (the overlay that has the keys), `palette` (the command palette),
//!   `picker` (the shell picker), `settings` (what is set, and its file);
//! * the block view: `flow` (the blocks as they are shown), `layout` (where they go), `compose` (what the keys and clicks do to it),
//!   `pick` (selecting the text of the output),
//!   `composer` (the input line, its history and popup), `complete` (Tab), `suggest` ("Did you mean"), `help` (the terminal's own),
//!   `starters` (the welcome's chips for the folder);
//! * painting: `draw` (the frame, the panes and the caption), `paint_flow`, `paint_composer`, `paint_text`, `paint_find`,
//!   `paint_palette`, `paint_settings`, `grid` (the live grid and the cells of the output), `boxes`; `look`: the colours; `events`: the
//!   window's side (`winrust-ui`'s `App`);
//! * `backend`: what touches the machine; `live`: the real one, `shells`: finding the shells; `demo`: the made-up machine of the design,
//!   `states`: the design's states that `--render` shows, driven through the composer.

pub mod actions;
pub mod backend;
pub mod boxes;
pub mod compose;
pub mod complete;
pub mod composer;
pub mod demo;
pub mod draw;
pub mod events;
pub mod find;
pub mod flow;
pub mod grid;
pub mod help;
pub mod input;
pub mod live;
pub mod layout;
pub mod look;
pub mod model;
pub mod over;
pub mod paint_composer;
pub mod paint_find;
pub mod paint_flow;
pub mod paint_palette;
pub mod paint_settings;
pub mod paint_text;
pub mod palette;
pub mod pane;
pub mod pick;
pub mod picker;
pub mod select;
pub mod settings;
pub mod shells;
pub mod starters;
pub mod states;
pub mod suggest;
pub mod tab;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_find;
#[cfg(test)]
mod tests_over;
#[cfg(test)]
mod tests_panes;
#[cfg(test)]
mod tests_settings;
#[cfg(test)]
mod tests_ssh;

use std::path::PathBuf;
use std::sync::Arc;

use winrust_ui::core::place_path;
use winrust_ui::frame::Cx;
use winrust_ui::window::{Options, run};

use model::Terminal;

/// The command line: `rs-term.exe [-d <folder>] [profile]`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Launch {
    /// The folder the first tab starts in.
    pub dir: Option<PathBuf>,
    /// A shell by the name the picker knows it by: `pwsh`, `powershell`, `cmd`, `wsl` or the name of a distribution.
    pub profile: Option<String>,
}

/// The folder of `-d`. A folder written with a closing backslash inside quotes (`-d "C:\My Files\"`) reaches the program as
/// `C:\My Files"`, because Windows reads `\"` as a quote: a quote at the end is not part of the name.
fn folder_arg(d: &str) -> PathBuf {
    PathBuf::from(d.trim_end_matches('"'))
}

impl Launch {
    #[must_use]
    pub fn parse(args: &[String]) -> Self {
        let mut l = Self::default();
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if a == "-d" || a == "--dir" {
                l.dir = it.next().map(|d| folder_arg(d));
            } else if let Some(d) = a.strip_prefix("--dir=") {
                l.dir = Some(folder_arg(d));
            } else if !a.starts_with('-') && l.profile.is_none() {
                l.profile = Some(a.clone());
            }
        }
        l
    }
}

/// The window: opens the first tab as asked and runs until the window is closed. The device is made while the shell starts.
pub fn open(l: Launch) -> i32 {
    winrust_ui::gfx::fast_start();
    let be = live::Real::new();
    let mut t = Terminal::new(Arc::clone(&be) as Arc<dyn backend::Backend>, (1160.0, 740.0));
    // the settings come first: the default shell and the text size are theirs
    t.load_settings();
    let by_name = |t: &Terminal, w: &str| t.profiles.iter().position(|p| p.matches(w) || (w.eq_ignore_ascii_case("wsl") && p.kind == backend::Kind::Wsl));
    let mut profile = None;
    if let Some(w) = l.profile.as_deref() {
        profile = by_name(&t, w);
        if profile.is_none() {
            // it may be a distribution, which is listed a moment after the start
            be.wait_for_wsl(4_000);
            t.refresh_profiles();
            profile = by_name(&t, w);
        }
    }
    t.open_tab(profile, l.dir, &mut Cx::default());
    run(Box::new(t), Options { class: "WinRustTerminal", size: (1160.0, 740.0), icon: 1, place_file: place_path("rs-term") })
}

#[cfg(test)]
mod launch_tests {
    use super::*;

    fn parse(s: &[&str]) -> Launch {
        Launch::parse(&s.iter().map(|x| x.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn a_folder_and_a_shell() {
        assert_eq!(parse(&[]), Launch::default());
        assert_eq!(parse(&["-d", r"C:\src", "pwsh"]), Launch { dir: Some(PathBuf::from(r"C:\src")), profile: Some("pwsh".into()) });
        assert_eq!(parse(&["wsl", "--dir=D:\\x"]), Launch { dir: Some(PathBuf::from("D:\\x")), profile: Some("wsl".into()) });
        assert_eq!(parse(&["--dir", "E:\\"]).dir, Some(PathBuf::from("E:\\")));
    }

    #[test]
    fn a_folder_with_spaces_is_one_argument() {
        // what the bar's "Open in Terminal" starts: rs-term.exe -d "C:\Users\Some One\Desktop"
        assert_eq!(parse(&["-d", r"C:\Users\Some One\Desktop"]).dir, Some(PathBuf::from(r"C:\Users\Some One\Desktop")));
        assert_eq!(parse(&["-d", r#"C:\Users\Some One\Desktop\""#]).dir, Some(PathBuf::from(r"C:\Users\Some One\Desktop\")));
        assert_eq!(parse(&[]).dir, None, "the bar's Terminal item passes nothing: the home folder");
    }

    #[test]
    fn a_flag_that_is_not_ours_is_not_a_shell() {
        assert_eq!(parse(&["--bogus"]).profile, None);
        assert_eq!(parse(&["-d"]).dir, None);
    }
}
