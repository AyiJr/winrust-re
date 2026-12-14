//! The words every module of the player shares: what a file is (`Media`, `Track`, `Chapter`, `Cue`), what the user and the engine
//! can say to the model (`Cmd`, `Event`), what the model asks the window to do about it (`Fx`), and the small enums of the state
//! (`Stand`, `Side`, `Pop`, `Aspect`, ...). Plain data and no behaviour, no window, no Media Foundation: the pure modules of stage 1
//! (`time`, `keys`, `seek`, `queue`, `store`, `subs`, `chapters`, `model`) are written against it in parallel, so a step that wants
//! a field here asks the orchestrator instead of editing this file next to five others.
//!
//! Units: a time is `Secs` (seconds of the file's own timeline, a fraction allowed); a clock reading is `Ms` (milliseconds on the
//! host's clock, the `now` of `App::draw`); a volume is a whole percent 0..=100; a fraction of a bar is 0.0..=1.0; sizes are
//! pixels of the video and bytes of the file.
use std::path::PathBuf;

/// Seconds of media time, from the start of the file.
pub type Secs = f64;
/// Milliseconds on the host's clock (`now` of `App::draw` and `Core::draw`): only differences mean anything.
pub type Ms = u64;

// ---------------------------------------------------------------------------------------------------------------------
// messages a worker thread posts to the window (`WM_APP + 1 ..= WM_APP + 99`, `App::message`)

/// The engine has events to take (`Engine::events`).
pub const MSG_ENGINE: u32 = 0x8000 + 1;
/// The tick thread: a video frame may be due (at most one outstanding).
pub const MSG_TICK: u32 = 0x8000 + 2;
/// The probe thread has a result (facts of the file, a seek preview, chapters, subtitle files).
pub const MSG_PROBE: u32 = 0x8000 + 3;
/// The shelf thread has a queue row's picture or properties.
pub const MSG_SHELF: u32 = 0x8000 + 4;
/// A saved frame's PNG is written, or failed (`Event::Saved`).
pub const MSG_SAVED: u32 = 0x8000 + 5;

/// The numbers of the mockup's appendix (`VP:` lines in PLAN.md) that more than one module needs.
pub mod rule {
    use super::{Ms, Secs};

    /// The speeds of the Speed menu and of `[` `]`, in order (`VP:408`).
    pub const SPEEDS: [f32; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];
    /// The controls hide this long after the pointer last moved, while playing (`VP:392`).
    pub const HIDE_AFTER: Ms = 2600;
    /// How long a HUD pill stays (`VP:338`).
    pub const HUD_FOR: Ms = 900;
    /// How long a toast stays (`VP:337`).
    pub const TOAST_FOR: Ms = 4200;
    /// How long the white flash of "save frame" lasts (`VP:74`).
    pub const FLASH_FOR: Ms = 450;
    /// How long the "Resumed from" chip stays (`VP:361`).
    pub const RESUMED_FOR: Ms = 6000;
    /// The "Up next in" countdown, seconds (`VP:350`).
    pub const UP_NEXT: f32 = 5.0;
    /// A file is resumed only if `RESUME_MARGIN < t < duration - RESUME_MARGIN` (`VP:358`).
    pub const RESUME_MARGIN: Secs = 5.0;
    /// "Previous" restarts the file when the position is past this (`VP:424`).
    pub const PREV_RESTARTS: Secs = 3.0;
    /// An A-B loop's end must be at least this far after its start (`VP:419`).
    pub const AB_MIN: Secs = 1.0;
    /// The frame-rate chip appears from this many frames a second (`VP:485`).
    pub const FPS_CHIP: f32 = 50.0;
    /// The step of the volume keys and the wheel, percent (`VP:434`).
    pub const VOLUME_STEP: u8 = 5;
    /// The step of the subtitle delay buttons (`VP:499`).
    pub const SUB_DELAY_STEP: Secs = 0.1;
    /// The arrows jump this far; with Shift, `JUMP_LONG` (`VP:432`).
    pub const JUMP: Secs = 10.0;
    pub const JUMP_LONG: Secs = 30.0;
}

// ---------------------------------------------------------------------------------------------------------------------
// a file

/// What the probe (and later the engine) found out about the file that is open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    pub path: PathBuf,
    /// The file's name with its extension, as the title and the queue show it.
    pub name: String,
    /// Bytes on disk.
    pub size: u64,
    /// Last write, seconds since 1970 (UTC); 0 when unknown.
    pub modified: i64,
    /// Length of the file, seconds; 0 when unknown (a live stream).
    pub duration: Secs,
    /// The first video stream; `None` for a file that is only sound.
    pub video: Option<VideoInfo>,
    /// Audio tracks in file order. An engine that lists its own (`Caps::lists_tracks`) replaces this with `Event::Tracks`.
    pub audio: Vec<Track>,
    /// Subtitle tracks inside the file, in file order (replaced the same way).
    pub subs: Vec<Track>,
    /// Subtitle files found beside the video (`name.srt`, `name.en.srt`, `.ass`, `.ssa`) and the ones the user added.
    pub sub_files: Vec<SubFile>,
    /// Chapters, ordered by `start`; empty for a file without any (the seek bar is then one segment).
    pub chapters: Vec<Chapter>,
    /// On a share or a URL: buffering and the buffered part of the bar mean something.
    pub network: bool,
}

/// The first video stream's facts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoInfo {
    /// Display name of the codec: "HEVC (H.265)", "H.264", "AV1", "VP9", "Indeo 5".
    pub codec: String,
    /// The stream's four-character code ("hvc1", "av01", "IV50"), or "" when unknown: the error card's table is keyed by it.
    pub fourcc: String,
    /// Frame size in pixels, as shown (rotation already applied).
    pub width: u32,
    pub height: u32,
    /// Frames a second; 0 when unknown.
    pub fps: f32,
    /// Bits a second of the whole file; 0 when unknown.
    pub bitrate: u32,
    /// Bits per colour channel: 8, 10, 12.
    pub bit_depth: u8,
    pub hdr: Option<Hdr>,
}

/// The kind of high dynamic range a stream is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hdr {
    /// PQ with BT.2020: shown as the chip "HDR", written "HDR10" in the details.
    Hdr10,
    /// Hybrid log-gamma.
    Hlg,
    /// Only when the stream says so; otherwise the file is shown as `Hdr10`.
    DolbyVision,
}

/// An audio track, or a subtitle track inside the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    /// The engine's own number for it (a stream index for Media Foundation, a track id for libmpv): opaque to everybody else, given
    /// back in `Fx::Audio` and `SubSource::Embedded`.
    pub id: u32,
    /// What the list shows: the stream's name, else its language written out ("English"), else "Track 2".
    pub label: String,
    /// ISO 639 code ("en", "ru", "jpn"), "" when the file does not say.
    pub lang: String,
    /// The second line: "AAC · 5.1 · 48 kHz" for sound, the format ("SubRip", "ASS") for subtitles, "" when unknown.
    pub detail: String,
    /// The file's own choice (default flag).
    pub default: bool,
}

/// A subtitle file outside the video.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SubFile {
    pub path: PathBuf,
    /// "English" for `name.en.srt`, else the file's name.
    pub label: String,
    /// ISO 639 code taken from the name, "" when none.
    pub lang: String,
}

/// Where the shown subtitles come from.
#[derive(Clone, Debug, PartialEq)]
pub enum SubSource {
    /// A track of the file, by `Track::id`; the engine delivers its cues.
    Embedded(u32),
    /// A file beside the video, parsed by `subs`.
    File(PathBuf),
}

/// One chapter of the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chapter {
    /// Where it starts, seconds; the first is 0.
    pub start: Secs,
    /// Its title in the best language the file has for the interface language; "" when untitled.
    pub title: String,
}

/// One line of subtitles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cue {
    /// The file's own times, seconds, with no delay applied: `start <= t < end`.
    pub start: Secs,
    pub end: Secs,
    /// Plain text; lines are separated by `\n`; no markup (styles, tags and positions are dropped by the parsers).
    pub text: String,
}

/// A file or a link to open.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    File(PathBuf),
    /// A direct http(s) link (later, `PLAN` section "Later").
    Url(String),
}

/// A picture in memory: premultiplied BGRA, one `u32` a pixel (0xAARRGGBB), rows top to bottom, no padding between rows. The shape
/// `Canvas::pixels` takes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u32>,
}

/// A file of the queue, as the folder listing finds it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    /// File name with extension.
    pub name: String,
    /// Bytes.
    pub size: u64,
    /// Last write, seconds since 1970 (UTC).
    pub modified: i64,
}

// ---------------------------------------------------------------------------------------------------------------------
// why a file did not play

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// A stream's codec has no decoder on this machine (the card names it and may offer the Store page).
    NoDecoder,
    /// The container is not one the engine reads.
    Unsupported,
    /// The file is not there any more.
    NotFound,
    /// The file is damaged or ends early.
    Damaged,
    /// A share or link stopped answering.
    Network,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayError {
    pub kind: ErrorKind,
    /// The display name of the codec that cannot be decoded ("Indeo 5"), "" when it is not about one.
    pub codec: String,
    /// The engine's own error number (an HRESULT for Media Foundation), 0 when it has none: for the log and the details.
    pub code: i32,
    /// The engine's own words, English, never translated: for the log, not for the card.
    pub detail: String,
}

/// The Microsoft Store product that adds a decoder for the codec `codec` (the display name `probe` gives: "HEVC (H.265)", "AV1"), or
/// `None` where the Store sells nothing for it (Indeo, DivX) or the page has not been checked. Every id below was read back from the
/// Store's own catalogue (title and price) on 2026-12-14. HEVC is the free "from Device Manufacturer" listing; the paid
/// "HEVC Video Extensions" is 9NMZLZ57R3T7.
pub fn store_product(codec: &str) -> Option<&'static str> {
    const TABLE: [(&str, &str); 4] = [("HEVC", "9N4WGH0Z6VHQ"), ("AV1", "9MVZQVXJBQ9V"), ("VP9", "9N4D0MSMP0PT"), ("MPEG-2", "9N95Q1ZZPMH4")];
    TABLE.iter().find(|(c, _)| codec.starts_with(c)).map(|(_, id)| *id)
}

impl PlayError {
    /// The address that opens the Store page of the decoder this error is missing; only for a codec with no decoder on this machine.
    pub fn store_page(&self) -> Option<String> {
        store_product(&self.codec).filter(|_| self.kind == ErrorKind::NoDecoder).map(|id| format!("ms-windows-store://pdp/?ProductId={id}"))
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// the state's small enums

/// How the window stands (`Stand::Mini` is the 400 x 225 floating one; the host calls it `Float`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stand {
    #[default]
    Normal,
    Full,
    Mini,
}

/// The side panel's page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Queue,
    Details,
}

/// The popover that is open over the controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pop {
    Speed,
    /// Subtitles and audio.
    Subs,
    More,
}

/// How the picture fills the stage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Aspect {
    /// Whole picture, bars where it does not fit.
    #[default]
    Fit,
    /// Covers the stage, the overflow is clipped.
    Fill,
}

/// The size of subtitles: 17, 22 and 28 px.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SubSize {
    Small,
    #[default]
    Medium,
    Large,
}

/// An A-B loop: `a` is set; `b` is set too once the loop is closed (at least `rule::AB_MIN` after `a`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AbLoop {
    pub a: Secs,
    pub b: Option<Secs>,
}

/// What the HUD pill shows beside its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudIcon {
    Play,
    Pause,
    Back,
    Forward,
    VolumeHigh,
    VolumeLow,
    VolumeOff,
    Speed,
    Loop,
    Subs,
    StepBack,
    StepForward,
}

/// The pill in the middle of the picture ("+10 s", "72%", "1.5×"), for `rule::HUD_FOR`.
#[derive(Clone, Debug, PartialEq)]
pub struct Hud {
    pub icon: HudIcon,
    /// Already in the interface language; "" for an icon alone (play, pause).
    pub text: String,
}

/// A line at the bottom of the window, for `rule::TOAST_FOR`, with a button when the line offers something.
#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    /// Already in the interface language.
    pub text: String,
    pub action: Option<ToastAction>,
}

/// The toast's button: its label, and the command a press sends.
#[derive(Clone, Debug, PartialEq)]
pub struct ToastAction {
    pub label: String,
    pub then: Box<Cmd>,
}

// ---------------------------------------------------------------------------------------------------------------------
// what is kept between runs (`store`)

/// `videoview.txt`: what the user set, restored at the next start.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub volume: u8,
    pub mute: bool,
    pub sub_size: SubSize,
    pub ambient: bool,
    pub aspect: Aspect,
    pub autoplay: bool,
    /// The time button shows the time left, not the time played.
    pub remaining: bool,
    /// The side panel's page when the player was closed; `None` closed.
    pub side: Option<Side>,
}

impl Default for Settings {
    /// The mockup's first state (`VP:329`).
    fn default() -> Self {
        Self { volume: 72, mute: false, sub_size: SubSize::Medium, ambient: true, aspect: Aspect::Fit, autoplay: true, remaining: false, side: None }
    }
}

/// One line of `videoview-resume.txt`: where a file was left. `size` and `modified` guard against another file under the same name.
#[derive(Clone, Debug, PartialEq)]
pub struct Resume {
    pub path: PathBuf,
    pub seconds: Secs,
    pub duration: Secs,
    pub size: u64,
    pub modified: i64,
    /// Index into `Media::audio`.
    pub audio: u32,
    /// How `store` writes a `File` path into one tab-separated column is its own business; a path it cannot keep is dropped.
    pub sub: Option<SubSource>,
    pub sub_delay: Secs,
}

// ---------------------------------------------------------------------------------------------------------------------
// the conversation: input -> `Cmd` -> `Player::apply` -> `Fx`

/// Everything that can happen to the player, resolved: the keys, the pointer and the workers all speak this.
/// A value that depends on a modifier is already worked out (`keys` turns Shift+Right into `Jump(30.0)`).
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    // transport
    /// Space, K, a click on the picture. At the end of the file it starts over.
    PlayPause,
    /// The Replay card.
    Replay,
    /// Relative jump, seconds, negative back: the arrows and the ±10 buttons. Always exact.
    Jump(Secs),
    /// Absolute position.
    SeekTo { t: Secs, exact: bool },
    /// A digit key: `n` tenths of the duration (0..=9).
    SeekTenth(u8),
    /// Home.
    SeekStart,
    /// End: one second before the end.
    SeekEnd,
    /// `,` `.`: one frame, -1 or +1; pauses.
    FrameStep(i8),
    Prev,
    Next,
    /// A queue row was chosen (the playing one toggles play).
    PlayIndex(usize),

    // the seek bar; the fraction is of the duration (0.0..=1.0), already mapped from the pointer by `seek`
    BarHover(f32),
    /// The button went down on the bar: seeks by keyframe at once, and the drag begins.
    BarDown(f32),
    BarDrag(f32),
    /// The button went up: the exact seek.
    BarUp,
    /// The pointer left the bar (and ends a drag).
    BarLeave,

    // volume and speed
    /// Up or down by this many percent points (arrows, wheel).
    VolumeStep(i32),
    SetVolume(u8),
    ToggleMute,
    /// `-1` / `+1` along `rule::SPEEDS`.
    SpeedStep(i32),
    SetSpeed(f32),

    // looping and the picture
    ToggleLoop,
    /// The A-B loop's one button: set A, set B, clear.
    AbStep,
    ToggleAspect,
    ToggleAmbient,
    ToggleOnTop,
    SaveFrame,

    // tracks and subtitles
    /// `C`: off, then each track and file in turn.
    CycleSubs,
    SetSub(Option<SubSource>),
    /// Index into `Media::audio`.
    SetAudio(usize),
    SetSubSize(SubSize),
    /// Tenths of a second: -1 or +1 per press.
    SubDelayStep(i32),
    /// "Add file...": ask the shell for a subtitle file.
    AddSubs,
    /// A subtitle file was chosen or dropped.
    AddSubFile(PathBuf),

    // window, panels, buttons
    /// `F`, the full-screen button, a double click on the picture.
    ToggleFull,
    /// `Ctrl+M`, the mini button; also "expand" in the mini player.
    ToggleMini,
    /// Closes a popover, then leaves full screen, then leaves mini.
    Escape,
    /// `Q`, `I`: opens that page, or closes the panel when it is open.
    ToggleSide(Side),
    /// A tab or the close button.
    SetSide(Option<Side>),
    TogglePop(Pop),
    ClosePop,
    /// The time button.
    ToggleRemaining,
    ToggleAutoplay,
    ShowInFolder,
    /// Show this file in its folder: the button of the "Frame saved" toast (an addition of step 1.8: `ShowInFolder` names only the playing
    /// file, and a toast's button can carry nothing but a `Cmd`).
    Reveal(PathBuf),
    /// The error card's "Get extension" button: the Store page of the missing decoder (an addition of step 3.7).
    OpenStore,
    /// "Browse Videos".
    Browse,
    /// "Open link..." (a toast only, until the later step).
    OpenLink,
    /// The up-next card's Cancel.
    CancelUpNext,
    /// The resumed chip's "Start over".
    StartOver,
    /// Files came in: the command line, a drop, a second launch. A folder stands for its first video.
    Open(Vec<PathBuf>),
    /// A drag is over the window (true) or left it (false).
    DropOver(bool),
    /// The pointer moved over the window: the controls show for `rule::HIDE_AFTER`.
    Poke,
    /// The pointer is over the mini player (its dim layer and buttons show).
    MiniHover(bool),
    /// Time passed (a wake-up asked with `Fx::Wake`, or a frame): timers are checked against `now`.
    Tick,

    // from the engine and the workers
    Event(Event),
}

/// What the engine and the worker threads report.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The probe thread finished: the file's facts (a `Fx::Open` started it).
    Media(Box<Media>),
    /// The engine has the file ready to play.
    Opened { duration: Secs },
    /// The playback position, read on a tick and on the engine's own time updates.
    Position(Secs),
    /// The engine really started (true) or stopped (false) producing time: after a seek, a buffer or a command.
    Playing(bool),
    Buffering(bool),
    /// A seek finished.
    Seeked(Secs),
    /// The end of the file, with no loop to go round.
    Ended,
    Error(PlayError),
    /// The engine's own track lists, for an engine that reports them (`Caps::lists_tracks`).
    Tracks { audio: Vec<Track>, subs: Vec<Track> },
    /// The engine's own chapter list (`Caps::lists_chapters`).
    Chapters(Vec<Chapter>),
    /// Cues of a subtitle source, all of them or the next few: they are added to what is held for that source. An engine that only
    /// knows the line on screen now sends it as a cue from now to its end.
    Cues { source: SubSource, cues: Vec<Cue> },
    /// A saved frame's PNG: where it went, or `None` when it could not be written.
    Saved(Option<PathBuf>),
}

/// What the model asks the window to do: `view` runs them in order against the engine, the shell and the host.
#[derive(Clone, Debug, PartialEq)]
pub enum Fx {
    // the engine
    /// Open a file at `start` (and probe it, and list its neighbours); `play` false leaves it paused on its first frame.
    Open { src: Source, start: Secs, play: bool },
    /// Close the current file (the queue ended or was emptied).
    Close,
    Play,
    Pause,
    Seek { t: Secs, exact: bool },
    /// One frame, -1 or +1.
    FrameStep(i8),
    Rate(f32),
    Volume { percent: u8, muted: bool },
    Loop(bool),
    /// `Track::id`.
    Audio(u32),
    Sub(Option<SubSource>),
    /// Subtitle delay, seconds, positive shows the text later; an engine that holds its own cues applies it itself.
    SubDelay(Secs),
    /// Read and parse a subtitle file; the answer is an `Event::Cues`.
    LoadSubs(PathBuf),

    // what the window shows
    Toast(Toast),
    Hud(Hud),
    /// The white flash of a saved frame.
    Flash,
    Stand(Stand),
    OnTop(bool),
    /// The screen must not sleep (while playing).
    KeepAwake(bool),

    // the shell and the disk
    SaveFrame,
    Reveal(PathBuf),
    /// Open this `ms-windows-store://` address (step 3.7).
    OpenStore(String),
    Browse,
    BrowseSubs,
    /// Write the resume line of the current file now.
    SaveResume,
    SaveSettings,

    // the window itself
    /// Send `Cmd::Tick` in this many milliseconds (a timer is running: the controls hiding, a countdown).
    Wake(Ms),
    CloseWindow,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_the_mockups_first_state() {
        let s = Settings::default();
        assert_eq!((s.volume, s.mute, s.sub_size, s.aspect, s.side), (72, false, SubSize::Medium, Aspect::Fit, None));
        assert!(s.ambient && s.autoplay && !s.remaining);
        assert_eq!(Stand::default(), Stand::Normal);
    }

    #[test]
    fn only_a_missing_decoder_of_a_codec_the_store_sells_has_a_page() {
        let err = |kind, codec: &str| PlayError { kind, codec: codec.into(), code: 0, detail: String::new() };
        assert_eq!(err(ErrorKind::NoDecoder, "HEVC (H.265)").store_page().as_deref(), Some("ms-windows-store://pdp/?ProductId=9N4WGH0Z6VHQ"));
        assert_eq!(err(ErrorKind::NoDecoder, "AV1").store_page().as_deref(), Some("ms-windows-store://pdp/?ProductId=9MVZQVXJBQ9V"));
        assert_eq!(err(ErrorKind::NoDecoder, "VP9").store_page().as_deref(), Some("ms-windows-store://pdp/?ProductId=9N4D0MSMP0PT"));
        assert_eq!(err(ErrorKind::NoDecoder, "MPEG-2").store_page().as_deref(), Some("ms-windows-store://pdp/?ProductId=9N95Q1ZZPMH4"));
        // nothing for a codec the Store has nothing for, for a file that merely is not readable, or with no codec named
        for e in [err(ErrorKind::NoDecoder, "Indeo 5"), err(ErrorKind::NoDecoder, ""), err(ErrorKind::Unsupported, "HEVC (H.265)"), err(ErrorKind::Damaged, "AV1")] {
            assert_eq!(e.store_page(), None, "{e:?}");
        }
    }

    #[test]
    fn a_toast_can_carry_a_command() {
        let t = Toast { text: "Saved".into(), action: Some(ToastAction { label: "Show".into(), then: Box::new(Cmd::ShowInFolder) }) };
        assert_eq!(t.clone(), t);
        assert!(rule::SPEEDS.contains(&1.0) && rule::SPEEDS.windows(2).all(|w| w[0] < w[1]));
    }
}
