//! The seam between the player and whatever decodes the video. The model and the view speak only to `Box<dyn Engine>`; nothing in this
//! file names Media Foundation or any other engine's types. `mf` is the Media Foundation engine (the first version ships with it
//! alone); a second one on libmpv comes later as an optional module (`src/engine/mpv.rs`, its DLL loaded at run time), and the
//! trait is shaped to take it:
//!
//! * Every call returns at once; what an engine learns later comes back as an [`Event`] (`events`), announced to the window by
//!   one `MSG_ENGINE` post, so nothing blocks the UI thread and no engine type crosses threads.
//! * What an engine cannot do is not guessed: [`Caps`] says it, and a method the engine has no use for has a default body that
//!   does nothing.
//! * Frames reach the window as a [`Frame`]: a GPU texture shared with the UI's device, or plain pixels. An engine that renders
//!   the frames itself (libmpv) fills one of the two; one that hands out decoder surfaces (Media Foundation) copies into one.
//! * An engine that knows its own subtitle tracks, cues and chapters (libmpv does, Media Foundation partly) says so in `Caps` and
//!   reports them as events; the model prefers those over the probe's.
//!
//! Everything is called from the UI thread.
use crate::types::{Event, Pixels, PlayError, Secs, Source};

pub mod mf;

/// Which engine plays. One today; the settings will list the installed ones when there are two.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EngineKind {
    /// The system's own decoders: nothing to install, and the codecs are whatever Windows has.
    MediaFoundation,
}

impl EngineKind {
    /// Every kind this build knows, in the order the settings list them. Which are usable on this machine is for `create` to say.
    pub const ALL: [EngineKind; 1] = [EngineKind::MediaFoundation];

    /// The name written in the settings file.
    pub fn id(self) -> &'static str {
        match self {
            EngineKind::MediaFoundation => "mf",
        }
    }

    /// The name shown in the settings (a product name, not translated).
    pub fn name(self) -> &'static str {
        match self {
            EngineKind::MediaFoundation => "Media Foundation",
        }
    }

    pub fn parse(id: &str) -> Option<EngineKind> {
        Self::ALL.into_iter().find(|k| k.id() == id.trim())
    }
}

/// What the engine is made with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// The window events are posted to (`window::post`).
    pub hwnd: isize,
    /// The message posted: `types::MSG_ENGINE`.
    pub msg: u32,
    /// The LUID of the adapter the UI draws on, so that a shared texture opens on it; `None` when the UI is on the software
    /// renderer (frames then come as pixels).
    pub adapter_luid: Option<i64>,
}

/// What an engine can do. `Default` is the least: nothing optional, speed fixed at 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caps {
    /// A seek may land on a keyframe near the time (`exact: false`) and be quick: used while the bar is dragged.
    pub approximate_seek: bool,
    /// `frame_step(true)` works; otherwise the model seeks by `1 / fps` instead.
    pub step_back: bool,
    /// The slowest and the fastest `set_rate` is good for; the speed menu offers what lies between.
    pub rate: (f32, f32),
    /// The voice pitch can be left alone or followed with the speed (the mockup's "Keep voice pitch"); if not, the switch is not shown.
    pub pitch_switch: bool,
    /// The engine lists the file's audio and subtitle tracks itself (`Event::Tracks`) and `select_audio` / `select_sub` work.
    pub lists_tracks: bool,
    /// The engine delivers the cues of the file's own subtitle tracks (`Event::Cues`), and honours `set_sub_delay`.
    pub embedded_cues: bool,
    /// The engine paints the subtitles into the frames itself: the view draws none.
    pub burns_subs: bool,
    /// The engine lists the file's chapters (`Event::Chapters`).
    pub lists_chapters: bool,
    /// Frames come as shared textures (`FrameData::Shared`) rather than only as pixels.
    pub shared_frames: bool,
    /// `stats().hardware` is known.
    pub reports_hardware: bool,
    /// `stats().buffered` is filled.
    pub reports_buffered: bool,
    /// HDR is passed through to the screen, not tone-mapped to SDR.
    pub hdr_output: bool,
    /// `Source::Url` can be opened.
    pub opens_url: bool,
}

impl Default for Caps {
    fn default() -> Self {
        Self {
            approximate_seek: false,
            step_back: false,
            rate: (1.0, 1.0),
            pitch_switch: false,
            lists_tracks: false,
            embedded_cues: false,
            burns_subs: false,
            lists_chapters: false,
            shared_frames: false,
            reports_hardware: false,
            reports_buffered: false,
            hdr_output: false,
            opens_url: false,
        }
    }
}

/// One video frame, ready to draw. Valid until the next `take_frame`.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Size in device pixels: the `target` asked for, or less when the picture is smaller.
    pub w: u32,
    pub h: u32,
    /// Grows with every new frame, so the view knows whether the picture it holds is still this one.
    pub serial: u64,
    pub data: FrameData,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FrameData {
    /// The handle of a premultiplied-BGRA D3D11 texture shared with the UI's device (`Canvas::shared_picture`). The engine owns the
    /// texture and keeps it alive until the next `take_frame`.
    Shared(isize),
    /// The pixels themselves (a software renderer, or an engine with no shared textures).
    Pixels(Pixels),
}

/// What the engine counts, for the details panel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    /// Frames shown, and frames the engine had to skip, since the file was opened.
    pub rendered: u64,
    pub dropped: u64,
    /// Decoding on the GPU; `None` when the engine cannot tell (`Caps::reports_hardware`).
    pub hardware: Option<bool>,
    /// Stretches of the file held in memory, seconds from the start (`Caps::reports_buffered`).
    pub buffered: Vec<(Secs, Secs)>,
}

/// A playing engine. Everything returns at once; results arrive as events.
pub trait Engine {
    fn kind(&self) -> EngineKind;
    fn caps(&self) -> Caps;

    /// Starts opening `src` at `start` seconds; `play` false stops on the first frame. A refusal that is known at once is the
    /// `Err`; the rest arrives as `Event::Opened` or `Event::Error`.
    fn open(&mut self, src: &Source, start: Secs, play: bool) -> Result<(), PlayError>;
    /// Lets go of the file (and of its frame).
    fn close(&mut self);
    fn play(&mut self);
    fn pause(&mut self);
    /// `exact` false may land on a keyframe (only if `Caps::approximate_seek`; otherwise it means the same as true).
    fn seek(&mut self, t: Secs, exact: bool);
    /// Plays at `rate` times the speed (1.0 normal), within `Caps::rate`.
    fn set_rate(&mut self, rate: f32);
    /// The player's own volume (not the system's): a percent, and whether it is muted.
    fn set_volume(&mut self, percent: u8, muted: bool);
    fn set_loop(&mut self, on: bool);
    /// The position now, seconds; cheap, called on every tick.
    fn position(&self) -> Secs;
    /// Takes what has happened since the last call.
    fn events(&mut self) -> Vec<Event>;

    /// A new video frame is ready (cheap: the tick asks it before it wakes the window).
    fn frame_due(&mut self) -> bool;
    /// The newest frame, scaled to fit `target` (device pixels) when it is bigger, or `None` when nothing is new since the last call.
    fn take_frame(&mut self, target: (u32, u32)) -> Option<Frame>;

    /// One frame forward or back, and the engine pauses. Only back needs `Caps::step_back`.
    fn frame_step(&mut self, _back: bool) {}
    /// A `Track::id` from `Event::Tracks`.
    fn select_audio(&mut self, _track: u32) {}
    /// A subtitle track's id, or `None` for none (`Caps::embedded_cues`).
    fn select_sub(&mut self, _track: Option<u32>) {}
    fn set_sub_delay(&mut self, _delay: Secs) {}
    /// The frame on the screen at its own size, as it was shown (SDR), for "save frame" and the ambient glow's readback.
    fn grab(&mut self) -> Option<Pixels> {
        None
    }
    /// The same frame, scaled down to fit `target` (device pixels): a small copy for the ambient glow, which is asked a few times a
    /// second and must not read back a 4K picture each time.
    fn grab_scaled(&mut self, _target: (u32, u32)) -> Option<Pixels> {
        None
    }
    fn stats(&self) -> Stats {
        Stats::default()
    }
}

/// Makes the engine of `kind`. An `Err` is "this machine cannot": the view then shows the error card instead of a picture.
pub fn create(kind: EngineKind, cfg: Config) -> Result<Box<dyn Engine>, PlayError> {
    match kind {
        EngineKind::MediaFoundation => mf::create(cfg),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_found_by_its_name_and_made_into_an_engine_of_that_kind() {
        for k in EngineKind::ALL {
            assert_eq!(EngineKind::parse(k.id()), Some(k));
            let e = create(k, Config { hwnd: 0, msg: crate::types::MSG_ENGINE, adapter_luid: None }).unwrap();
            assert_eq!(e.kind(), k);
        }
        assert_eq!(EngineKind::parse(" mf "), Some(EngineKind::MediaFoundation));
        assert_eq!(EngineKind::parse("mpv"), None);
        // the least an engine can do keeps the speed at 1
        assert_eq!(Caps::default().rate, (1.0, 1.0));
    }
}
