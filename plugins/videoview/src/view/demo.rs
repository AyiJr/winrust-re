//! The player in the states of the design (`--render state=<name>`, `--bench`, `--selftest`): a model built by hand with the mockup's
//! demo files and a still for the picture, so that no user file is read and no engine runs (PLAN 5.1).
//!
//! A skeleton: every state draws the empty window until the UI steps (2.0 to 2.5) draw their own.
use winrust_ui::core::App;

use super::View;

/// What `--render-all` goes through: the mockup's "Preview states" list (`VP:570-579`) and the two placements of `Main`
/// (PLAN 5.2), in the order of the plan's table. `--render` accepts exactly these names.
pub const STATES: [&str; 29] = [
    // playback
    "paused", "playing", "buffering", "up-next", "finished",
    // controls
    "hidden", "seek-preview", "resumed",
    // menus
    "speed", "subs-audio", "more",
    // side panel
    "queue", "details",
    // file
    "hdr-chapters", "vertical", "no-subtitles", "unsupported", "nothing-open", "drop",
    // picture
    "fit-ambient", "fit-bars", "fill",
    // extras
    "ab-loop", "speed-150", "subs-large", "subs-off",
    // window
    "fullscreen", "mini", "mini-playing",
];

/// The window for `state`; `""` (the host's benchmark and self-tests) and any state not drawn yet give the empty window.
pub fn demo(_state: &str) -> Box<dyn App> {
    Box::new(View::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_states_are_the_plans_and_each_is_made() {
        // 5 playback, 3 controls, 3 menus, 2 side panel, 6 file, 3 picture, 4 extras, 3 window
        assert_eq!(STATES.len(), 29);
        let mut seen = STATES.to_vec();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), STATES.len(), "a name twice");
        assert!(STATES.contains(&"nothing-open"));
        for s in STATES {
            assert!(!demo(s).title().is_empty(), "{s}");
        }
    }
}
