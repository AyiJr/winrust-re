//! WinRust Terminal: the VT core (grid, parser, scrollback), the keys and the pseudo console; the window is the rs-term binary's (`main.rs`, `app/`).
pub mod vt;

pub mod keys;
pub mod pty;
