#![windows_subsystem = "windows"]
//! rs-term [-d <folder>] [profile]   The terminal of WinRust, a window of `winrust-ui` in the Obsidian design on the terminal core of this
//! crate (`lib.rs`): tabs of PowerShell 7, Windows PowerShell, Command Prompt and WSL on a pseudo console.
//!
//! Ctrl+Shift+T: new tab    Ctrl+Shift+1..9: new tab with that shell    Ctrl+Shift+W: close the tab    Ctrl+Tab, Alt+1..9: other tabs
//! Ctrl+Shift+C / V, Ctrl+Insert / Shift+Insert, right click, Enter on a selection: copy and paste    Shift+PgUp / PgDn, wheel: scrollback
//! Ctrl+= / Ctrl+- / Ctrl+0, Ctrl+wheel: text size    Ctrl+click: open a link    Shift+mouse: select in a program that has the mouse
//!
//! rs-term --render <png> state=<name> [light] [scale=1.5]   a state of the design as a picture (no window)
//! rs-term --render-all <dir>                                 every state, dark and light, scale 1 and 1.5
//! rs-term --bench [open|hover|menu|scroll|pan|resize|rest]   what the window costs (windows off the screen)
//! rs-term --selftest window | stage <png> | memory           the host, on windows off the screen
mod app;

// the modules of the app say `crate::vt`, `crate::pty`, `crate::keys` as they would in the library
use rust_term::{keys, pty, vt};
use winrust_ui::window::quit;

fn main() {
    winrust_common::crash::install("rs-term"); // a panic leaves its message in %LOCALAPPDATA%\WinRust\crash.log before the abort
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = winrust_ui::render::cli(&args, app::demo::demo, &app::demo::STATES) {
        quit(code as u32);
    }
    let code = app::open(app::Launch::parse(&args));
    quit(code as u32);
}
