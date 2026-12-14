//! The player's window: an [`App`] of `winrust-ui`. It never sees a window itself, so `--render`, `--bench` and the tests run it with
//! none. A skeleton: it draws the empty window; step 2.0 gives it the layout and the other `view` files their parts, and step 3.1
//! makes it run the model's `Fx` against the engine (PLAN 3.2).
use winrust_ui::{
    core::App,
    frame::Frame,
    gfx::{Canvas, Rect},
};

use crate::look;

pub mod controls;
pub mod demo;
pub mod mini;
pub mod popovers;
pub mod side;
pub mod stage;
pub mod top;

/// What is open and what is shown. Nothing yet.
pub struct View {}

impl View {
    pub fn new() -> Self {
        Self {}
    }

    /// The window's title and its Alt+Tab card: "<file> — Video player", or just the program's name with nothing open.
    pub fn title_text(&self, file: Option<&str>) -> String {
        let app = t!("Видеоплеер", "Video player", ja: "ビデオプレーヤー", pt: "Reprodutor de vídeo", zh: "视频播放器");
        match file {
            Some(name) => format!("{name} — {app}"),
            None => app.to_string(),
        }
    }
}

impl App for View {
    fn title(&self) -> String {
        self.title_text(None)
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let (w, h) = f.size;
        c.fill(Rect::new(0.0, 0.0, w, h), 0.0, look::WIN);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_names_the_file_before_the_program() {
        // under `cargo test` the texts are Russian
        let v = View::new();
        assert_eq!(v.title(), "Видеоплеер");
        assert_eq!(v.title_text(Some("a.mp4")), "a.mp4 — Видеоплеер");
    }
}
