//! Step 3.1. What makes the window live: the `Fx` the model asks for are run against the engine, the shell and the host (PLAN 3.2),
//! and what the engine and the workers say comes back as `Cmd::Event`. A part of `View` that lives in its own file; it reaches the view's
//! fields as the child of its module.
//!
//! The threads (PLAN 3.3): the UI thread owns the model and the engine and does all the work; two helpers only post to it.
//!
//! * The tick thread paces the picture: while a file plays it posts `MSG_TICK` once per compositor frame, while one is open and paused at
//!   a slow rate (a seek or a frame step finishes only when the engine is asked whether a frame is due), and sleeps with no file open.
//!   At most one post is outstanding. The UI thread answers a tick with `frame_due`, `take_frame` and the position, and paints only
//!   when a frame came or the seek bar moved on screen.
//! * A probe thread per opened file reads its facts (`probe::open`) and hands them over as an `Event::Media`; an inbox of commands and
//!   `MSG_PROBE` carry them (and what the command line asked to open) to the UI thread.
//!
//! A window with no handle (`--render`, `--bench`, the tests of the model) does none of this: no engine, no thread, no file, no call
//! to the system. Calls that reach outside the process (the screen kept awake, the window on top, the settings and resume files) also
//! need `system`, which only the program's own window has.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos};
use winrust_ui::{
    anim,
    core::App,
    frame::{Cursor, Cx, Stand as Host},
    gfx::{self, Canvas},
    window,
};

use super::{Art, View, controls, layout, stage};
use crate::engine::{self, Config, Engine, EngineKind, Frame, FrameData};
use crate::look;
use crate::model::{self, Player};
use crate::shell;
use crate::smtc;
use crate::store;
use crate::probe;
use crate::types::{Cmd, Event, Fx, MSG_ENGINE, MSG_PROBE, MSG_SAVED, MSG_TICK, Media, Ms, Pixels, Source, Stand};

/// Where the settings and the resume lines live.
#[derive(Clone, Debug)]
pub struct Paths {
    pub settings: PathBuf,
    pub resume: PathBuf,
}

impl Paths {
    /// `%LOCALAPPDATA%\WinRust\videoview.txt` and `videoview-resume.txt` (PLAN 3.5).
    pub fn user() -> Self {
        Self { settings: winrust_common::local_file("videoview.txt"), resume: winrust_common::local_file("videoview-resume.txt") }
    }
}

/// A change of a setting is written this long after the first one that has not been written yet: a slider dragged for a second is one
/// write, not sixty.
const SETTINGS_DELAY: Ms = 500;
/// How often the engine is asked again while the display device is not settled (the first frames are WARP's; the hardware device takes
/// over some 170 ms later and what the engine shares must be made on that one).
const RETRY_MS: u32 = 30;
/// The tick while a file is open and paused.
const SLOW_MS: u64 = 33;
/// How often the buffered part of a file on the network is asked for.
const BUFFERED_EVERY: Ms = 500;
/// How often the ambient glow's small copy of the picture is read back (a few times a second, not on every frame).
const GLOW_EVERY: Ms = 400;
/// The toasts' buttons that wait for a press: the oldest is forgotten past this many.
const TOASTS_KEPT: usize = 8;

// ---------------------------------------------------------------------------------------------------------------------
// the tick thread

const OFF: u8 = 0;
const SLOW: u8 = 1;
const FAST: u8 = 2;

struct Shared {
    mode: AtomicU8,
    pending: AtomicBool,
    stop: AtomicBool,
}

struct Ticker {
    shared: Arc<Shared>,
    thread: JoinHandle<()>,
}

impl Ticker {
    fn start(hwnd: isize) -> Option<Self> {
        let shared = Arc::new(Shared { mode: AtomicU8::new(OFF), pending: AtomicBool::new(false), stop: AtomicBool::new(false) });
        let s = shared.clone();
        let thread = thread::Builder::new().name("videoview-tick".into()).spawn(move || pace(&s, hwnd)).ok()?;
        Some(Self { shared, thread })
    }

    fn set(&self, mode: u8) {
        if self.shared.mode.swap(mode, Ordering::SeqCst) != mode {
            self.thread.thread().unpark();
        }
    }

    /// The UI thread took the post: the next one may be made.
    fn arrived(&self) {
        self.shared.pending.store(false, Ordering::SeqCst);
    }
}

impl Drop for Ticker {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.thread.thread().unpark();
    }
}

fn pace(s: &Shared, hwnd: isize) {
    while !s.stop.load(Ordering::SeqCst) {
        match s.mode.load(Ordering::SeqCst) {
            OFF => {
                thread::park_timeout(Duration::from_millis(250));
                continue;
            }
            SLOW => thread::sleep(Duration::from_millis(SLOW_MS)),
            _ => {
                let at = Instant::now();
                // SAFETY: DwmFlush takes nothing; it waits for the compositor's next frame.
                let r = unsafe { DwmFlush() };
                // an error, or no wait at all (composition off), would make this spin: the pace is then a short sleep
                if r < 0 || at.elapsed() < Duration::from_millis(2) {
                    thread::sleep(Duration::from_millis(8));
                }
            }
        }
        if s.mode.load(Ordering::SeqCst) != OFF && !s.pending.swap(true, Ordering::SeqCst) {
            window::post(hwnd, MSG_TICK, 0, 0);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// what the view keeps for it

pub(super) struct Live {
    /// The window; 0 where there is none, and then nothing here runs.
    pub(super) hwnd: isize,
    /// This is the program's own window: it may keep the screen awake, stand on top and write files.
    pub(super) system: bool,
    paths: Option<Paths>,
    /// What to open as soon as there is a window (the command line).
    boot: Vec<PathBuf>,
    scale: f32,
    /// The first frame is on the screen: the device is the one the engine's frames are made for, once `hardware_pending` says so.
    drawn: bool,
    pub(super) engine: Option<Box<dyn Engine>>,
    /// A file waits for the engine to be made (the device is not settled yet).
    waiting: Option<Source>,
    /// A file is meant to play: from its `Fx::Open` to its `Fx::Close` or its failure.
    file: bool,
    ticker: Option<Ticker>,
    /// Commands the workers (and the start) leave for the UI thread; `MSG_PROBE` says there are some.
    inbox: Arc<Mutex<Vec<Cmd>>>,
    /// The newest frame the engine gave, and the serial of the one that is a picture now.
    pub(super) cur: Option<Frame>,
    shown: u64,
    /// The pictures of the engine's textures that are not on show, by (handle, width, height); the one on show is in `Art`, under `held`.
    pics: HashMap<(isize, u32, u32), gfx::Picture>,
    held: Option<(isize, u32, u32)>,
    /// The picture was made for a device that is gone: the engine is made anew.
    lost: bool,
    /// The tags of the toasts' buttons and what each sends.
    toasts: Vec<(u32, Cmd)>,
    next_tag: u32,
    settings_due: Option<Ms>,
    awake: bool,
    /// The media keys and the bar's media tile (step 3.2); none where the system gave no controls for the window.
    smtc: Option<smtc::Smtc>,
    buffered_at: Ms,
    /// The whole second of the position as the bar was last drawn at it.
    second: i64,
    title: String,
    /// Frames taken from the engine, and ticks answered: what the self-test reports.
    pub(super) frames: u64,
    pub(super) ticks: u64,
    /// Where a saved frame goes instead of the Screenshots folder (the self-test's); with none, only the program's own window saves.
    shots: Option<PathBuf>,
    /// The ambient glow's small copy of the frame, waiting for a canvas to be blurred on; the serial of the frame it was made from and
    /// when it was made.
    glow_px: Option<Pixels>,
    glow_serial: u64,
    glow_at: Ms,
}

impl Live {
    pub(super) fn new() -> Self {
        Self {
            hwnd: 0,
            system: false,
            paths: None,
            boot: Vec::new(),
            scale: 1.0,
            drawn: false,
            engine: None,
            waiting: None,
            file: false,
            ticker: None,
            inbox: Arc::default(),
            cur: None,
            shown: 0,
            pics: HashMap::new(),
            held: None,
            lost: false,
            toasts: Vec::new(),
            next_tag: 1,
            settings_due: None,
            awake: false,
            smtc: None,
            buffered_at: 0,
            second: -1,
            title: String::new(),
            frames: 0,
            ticks: 0,
            shots: None,
            glow_px: None,
            glow_serial: 0,
            glow_at: 0,
        }
    }

    /// The frame the engine gave last as a picture on this canvas: a shared texture is opened once per (handle, size), pixels are put on
    /// the GPU each time. A picture that the device has since lost is not drawn: the engine is made anew.
    pub(super) fn show(&mut self, c: &mut Canvas<'_>, art: &mut Art) {
        self.drawn = true;
        if self.hwnd == 0 {
            return;
        }
        // the glow is blurred here, where there is a canvas, from the small copy the tick asked the engine for
        if let Some(px) = self.glow_px.take() {
            art.glow = stage::glow(c, &px);
        }
        if art.frame.as_ref().is_some_and(|p| c.picture_stale(p)) {
            self.lost = true;
            self.forget_frame(art);
            return;
        }
        let Live { cur: Some(f), pics, shown, held, .. } = self else { return };
        if *shown == f.serial && art.frame.is_some() {
            return;
        }
        let pic = match &f.data {
            FrameData::Shared(handle) => {
                let key = (*handle, f.w, f.h);
                if *held == Some(key) && art.frame.is_some() {
                    // the picture shows the texture itself: the frame the engine wrote into it is what it draws now
                    *shown = f.serial;
                    return;
                }
                // the picture on show goes back to the pictures kept, and the one for this texture comes out of them
                if let (Some(old), Some(k)) = (art.frame.take(), held.take()) {
                    pics.insert(k, old);
                }
                let pic = pics.remove(&key).or_else(|| c.shared_picture(key.0, f.w, f.h));
                *held = pic.is_some().then_some(key);
                pic
            }
            FrameData::Pixels(px) => {
                *held = None;
                c.pixels(&px.bgra, px.w as i32, px.h as i32)
            }
        };
        if pic.is_some() {
            art.frame = pic;
            *shown = f.serial;
        }
    }

    fn forget_frame(&mut self, art: &mut Art) {
        self.cur = None;
        self.shown = 0;
        self.held = None;
        self.pics.clear();
        art.frame = None;
        (art.glow, self.glow_px, self.glow_serial) = (None, None, 0);
    }

    fn tag(&mut self, then: Cmd) -> u32 {
        let tag = self.next_tag;
        self.next_tag += 1;
        self.toasts.push((tag, then));
        if self.toasts.len() > TOASTS_KEPT {
            self.toasts.remove(0);
        }
        tag
    }

    /// Whether a timer of its own wants the window woken soon, in milliseconds.
    fn wake_in(&self, now: Ms) -> Option<u32> {
        let retry = self.waiting.is_some().then_some(RETRY_MS);
        let save = self.settings_due.map(|d| d.saturating_sub(now).clamp(1, u64::from(u32::MAX)) as u32);
        retry.into_iter().chain(save).min()
    }
}

/// "Track 2" for a track the file does not name.
fn named(media: &mut Media) {
    for (list, n) in [(&mut media.audio, 0), (&mut media.subs, 1)] {
        for (i, t) in list.iter_mut().enumerate() {
            if t.label.is_empty() {
                t.label = if n == 0 { tf!("Дорожка {}", "Track {}", ja: "トラック {}", pt: "Faixa {}", zh: "音轨 {}", i + 1) } else { tf!("Субтитры {}", "Subtitles {}", ja: "字幕 {}", pt: "Legendas {}", zh: "字幕 {}", i + 1) };
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// the view's live half

impl View {
    /// The program's own window: the settings and the resume lines of the last run, written where `paths` say, and `files` opened as
    /// soon as the window exists.
    pub fn live(paths: Paths, files: Vec<PathBuf>) -> Self {
        let player = Player::new(store::load_settings(&paths.settings), store::load_resume(&paths.resume));
        let mut v = Self::with(player, None);
        v.live.system = true;
        v.live.paths = Some(paths);
        v.live.boot = files;
        v
    }

    /// Files to open as soon as the window exists, for a window that is not the program's own (the self-test's).
    pub fn boot(&mut self, files: Vec<PathBuf>) {
        self.live.boot = files;
    }

    /// `App::start`: the window exists, and what was asked for on the command line is queued as a command for the UI thread.
    pub(super) fn start_live(&mut self, hwnd: isize) {
        self.live.hwnd = hwnd;
        if hwnd != 0 && self.live.system {
            // the buttons of the system's media controls come from a thread of its own: they only leave their command for this one
            let inbox = self.live.inbox.clone();
            self.live.smtc = smtc::Smtc::new(hwnd, move |cmd| {
                if let Ok(mut q) = inbox.lock() {
                    q.push(cmd);
                }
                window::post(hwnd, MSG_PROBE, 0, 0);
            })
            .ok();
        }
        if hwnd != 0 && !self.live.boot.is_empty() {
            let files = std::mem::take(&mut self.live.boot);
            self.leave(Cmd::Open(files));
        }
    }

    /// A command for the UI thread to take at `MSG_PROBE`.
    pub(super) fn leave(&self, cmd: Cmd) {
        if let Ok(mut q) = self.live.inbox.lock() {
            q.push(cmd);
        }
        window::post(self.live.hwnd, MSG_PROBE, 0, 0);
    }

    /// Runs what the model asked for, in order. Does not ask for a frame: a caller that changed something on screen does.
    pub(super) fn exec(&mut self, fx: Vec<Fx>, cx: &mut Cx) {
        let mut wake: Option<u32> = None;
        for f in fx {
            match f {
                Fx::Open { src, .. } => self.open_file(src, cx),
                Fx::Close => self.close_file(),
                Fx::Play => self.with_engine(|e| e.play()),
                Fx::Pause => self.with_engine(|e| e.pause()),
                Fx::Seek { t, exact } => self.with_engine(|e| e.seek(t, exact)),
                Fx::FrameStep(d) => self.with_engine(|e| e.frame_step(d < 0)),
                Fx::Rate(r) => self.with_engine(|e| e.set_rate(r)),
                Fx::Volume { percent, muted } => self.with_engine(|e| e.set_volume(percent, muted)),
                Fx::Loop(on) => self.with_engine(|e| e.set_loop(on)),
                // step 3.5: the audio track, the subtitle track and its delay go to the engine, a subtitle file is read and parsed
                Fx::Audio(_) | Fx::Sub(_) | Fx::SubDelay(_) | Fx::LoadSubs(_) | Fx::BrowseSubs => {}
                // the model draws the HUD, the toast and the flash itself (`stage`), from its own state; these two are for a model that
                // would rather the host did
                Fx::Hud(_) | Fx::Flash => {}
                Fx::Toast(t) => match t.action {
                    Some(a) => {
                        let tag = self.live.tag(*a.then);
                        cx.toast_action(t.text, a.label, tag, look::toast::BOTTOM_UI);
                    }
                    None => cx.toast_at(t.text, None, look::toast::BOTTOM_UI),
                },
                Fx::Stand(s) => cx.stand(match s {
                    Stand::Normal => Host::Normal,
                    Stand::Full => Host::Full,
                    Stand::Mini => Host::Float { w: look::window::MINI.0, h: look::window::MINI.1 },
                }),
                Fx::OnTop(on) => self.on_top(on, cx.hwnd()),
                Fx::KeepAwake(on) => self.keep_awake(on),
                // step 3.6: the frame as it is shown goes into a PNG, and "Show" in the toast opens its folder
                Fx::SaveFrame => self.save_frame(),
                Fx::Reveal(path) => {
                    if self.live.system {
                        crate::shell::show_in_folder(&path);
                    }
                }
                // step 3.7: the Store page of the missing decoder (only the program's own window opens the Store)
                Fx::OpenStore(url) => {
                    if self.live.system {
                        crate::shell::open_store(&url);
                    }
                }
                Fx::Browse => self.browse(cx),
                Fx::SaveResume => self.save_resume(),
                Fx::SaveSettings => {
                    if self.live.paths.is_some() {
                        self.live.settings_due.get_or_insert(anim::now_ms() + SETTINGS_DELAY);
                    }
                }
                Fx::Wake(ms) => wake = Some(ms.min(u64::from(u32::MAX)) as u32),
                Fx::CloseWindow => cx.close_window(),
            }
        }
        self.sync_ticker();
        self.sync_media();
        if self.live.hwnd != 0 {
            let title = self.title();
            if title != self.live.title {
                cx.set_title(title.clone());
                self.live.title = title;
            }
        }
        if let Some(ms) = wake.into_iter().chain(self.live.wake_in(anim::now_ms())).min() {
            cx.wake_in(ms);
        }
    }

    fn with_engine(&mut self, f: impl FnOnce(&mut dyn Engine)) {
        if let Some(e) = self.live.engine.as_mut() {
            f(e.as_mut());
        }
    }

    // --- the file ------------------------------------------------------------------------------------------------------

    /// `Fx::Open`: the file is given to the engine as soon as there is one (and probed meanwhile).
    fn open_file(&mut self, src: Source, cx: &mut Cx) {
        let Self { live, art, .. } = self;
        if live.hwnd == 0 {
            return;
        }
        live.forget_frame(art);
        live.file = true;
        live.second = -1;
        if let Source::File(path) = &src {
            self.probe(path.clone());
        }
        self.live.waiting = Some(src);
        self.try_open(cx);
    }

    /// Gives the waiting file to the engine, making the engine first. A device that is not settled yet leaves it waiting; the wake
    /// timer comes back. From where the model stands: it may have moved on since the file was asked for.
    fn try_open(&mut self, cx: &mut Cx) {
        let Some(src) = self.live.waiting.clone() else { return };
        if !self.make_engine(cx) {
            return;
        }
        self.live.waiting = None;
        let p = &self.player;
        let (start, play, volume, speed, looping) = (p.t, p.playing, (p.volume, p.mute), p.speed, p.looping);
        let Some(e) = self.live.engine.as_mut() else { return };
        e.set_volume(volume.0, volume.1);
        if (speed - 1.0).abs() > f32::EPSILON {
            e.set_rate(speed);
        }
        e.set_loop(looping);
        if let Err(err) = e.open(&src, start, play) {
            self.live.file = false;
            self.apply(Cmd::Event(Event::Error(err)), cx);
        }
    }

    /// Makes the engine if there is none. False: not yet (the device is not settled; the retry is the wake timer's) or never (the error is
    /// the model's now).
    fn make_engine(&mut self, cx: &mut Cx) -> bool {
        if self.live.engine.is_some() {
            return true;
        }
        if !self.live.drawn || gfx::hardware_pending() {
            return false;
        }
        let cfg = Config { hwnd: self.live.hwnd, msg: MSG_ENGINE, adapter_luid: gfx::adapter_luid() };
        match engine::create(EngineKind::MediaFoundation, cfg) {
            Ok(e) => {
                self.player.rate = e.caps().rate;
                self.live.engine = Some(e);
                true
            }
            Err(err) => {
                self.live.waiting = None;
                self.live.file = false;
                self.apply(Cmd::Event(Event::Error(err)), cx);
                false
            }
        }
    }

    /// `Fx::Close`: the engine lets go of the file.
    fn close_file(&mut self) {
        let Self { live, art, .. } = self;
        if live.hwnd == 0 {
            return;
        }
        live.file = false;
        live.waiting = None;
        live.forget_frame(art);
        if let Some(e) = live.engine.as_mut() {
            e.close();
        }
    }

    /// Reads the facts of a file on a thread of its own and leaves them for the UI thread as an `Event::Media`.
    fn probe(&self, path: PathBuf) {
        let (inbox, hwnd) = (self.live.inbox.clone(), self.live.hwnd);
        let _ = thread::Builder::new().name("videoview-probe".into()).spawn(move || {
            let event = match probe::open(&path) {
                Ok((_, mut media)) => {
                    named(&mut media);
                    Event::Media(Box::new(media))
                }
                Err(e) => Event::Error(e),
            };
            if let Ok(mut q) = inbox.lock() {
                q.push(Cmd::Event(event));
            }
            window::post(hwnd, MSG_PROBE, 0, 0);
        });
    }

    // --- what reaches outside the process --------------------------------------------------------------------------------

    fn on_top(&self, on: bool, hwnd: isize) {
        if self.live.system && hwnd != 0 {
            // SAFETY: our own window, moved in the z-order and nothing else.
            unsafe { SetWindowPos(hwnd as _, if on { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        }
    }

    /// Where the self-test's saved frames go, so that it never writes into the user's Pictures.
    pub fn frames_to(&mut self, dir: PathBuf) {
        self.live.shots = Some(dir);
    }

    /// `Fx::SaveFrame`: the frame on the screen is read back at the video's own size here (the engine's device is this thread's), and
    /// its PNG is written by a thread of its own that ends with it; the answer comes back as `Event::Saved` with where it really went.
    fn save_frame(&mut self) {
        let Self { live, player, .. } = self;
        let Some(dir) = live.shots.clone().or_else(|| live.system.then(crate::shell::screenshots_dir)).filter(|_| live.hwnd != 0) else { return };
        let (name, t) = (player.media.as_ref().map(|m| m.name.clone()).unwrap_or_default(), player.t);
        let grabbed = live.engine.as_mut().filter(|_| live.file).and_then(|e| e.grab());
        let (inbox, hwnd) = (live.inbox.clone(), live.hwnd);
        let done = move |saved: Option<PathBuf>| {
            if let Ok(mut q) = inbox.lock() {
                q.push(Cmd::Event(Event::Saved(saved)));
            }
            window::post(hwnd, MSG_SAVED, 0, 0);
        };
        match grabbed {
            Some(px) => {
                let spawned = thread::Builder::new().name("videoview-frame".into()).spawn({
                    let done = done.clone();
                    move || done(crate::shell::save_frame(&dir, &name, t, &px))
                });
                if spawned.is_err() {
                    done(None);
                }
            }
            None => done(None),
        }
    }

    /// Reads a small copy of the picture for the glow, when the glow is on, the picture is new and the last copy is old enough.
    fn refresh_glow(&mut self, now: Ms) -> bool {
        let Self { live, player, art, .. } = self;
        let serial = live.cur.as_ref().map_or(0, |f| f.serial);
        let due = player.ambient && serial != 0 && serial != live.glow_serial && (art.glow.is_none() || now.saturating_sub(live.glow_at) >= GLOW_EVERY);
        if !due {
            return false;
        }
        live.glow_at = now;
        live.glow_serial = serial;
        live.glow_px = live.engine.as_mut().and_then(|e| e.grab_scaled((look::stage::GLOW_PX, look::stage::GLOW_PX)));
        live.glow_px.is_some()
    }

    fn keep_awake(&mut self, on: bool) {
        if self.live.system && self.live.awake != on {
            self.live.awake = on;
            shell::keep_awake(on);
        }
    }

    /// What the system's media controls show: the file, the state, the place, which of Previous and Next work. Told after every command
    /// and every tick; `Smtc::update` says nothing to the system unless something changed.
    fn sync_media(&mut self) {
        if let Some(s) = self.live.smtc.as_mut() {
            let _ = s.update(&smtc::Info::of(&self.player), anim::now_ms());
        }
    }

    fn save_resume(&self) {
        if let Some(p) = &self.live.paths {
            // a write that fails (a full disk) is not worth interrupting a film for: the next one tries again
            let _ = store::save_resume(&p.resume, self.player.resume());
        }
    }

    /// Writes the settings if their time has come, or now.
    fn save_settings(&mut self, force: bool) {
        if self.live.settings_due.is_some_and(|d| force || anim::now_ms() >= d) {
            self.live.settings_due = None;
            if let Some(p) = &self.live.paths {
                let _ = store::save_settings(&p.settings, &self.player.settings());
            }
        }
    }

    // --- the ticker --------------------------------------------------------------------------------------------------------

    fn sync_ticker(&mut self) {
        if self.live.hwnd == 0 {
            return;
        }
        let l = &self.live;
        let mode = if l.engine.is_none() || !l.file || self.player.error.is_some() {
            OFF
        } else if self.player.playing && !self.player.ended {
            FAST
        } else {
            SLOW
        };
        if mode != OFF && self.live.ticker.is_none() {
            self.live.ticker = Ticker::start(self.live.hwnd);
        }
        if let Some(t) = &self.live.ticker {
            t.set(mode);
        }
    }

    /// The size the engine is asked to give frames in: the picture as large as it can come in the stage (the covering one, so that
    /// "Fill" has all its pixels), in device pixels.
    fn target(&self) -> (u32, u32) {
        let s = layout(self.size, &self.player, 0).stage;
        let video = self.player.media.as_ref().and_then(|m| m.video.as_ref()).map_or((0, 0), |v| (v.width, v.height));
        let (w, h) = if video.0 > 0 { model::fit_size((s.w, s.h), video, true) } else { (s.w, s.h) };
        (((w * self.live.scale).round() as u32).max(1), ((h * self.live.scale).round() as u32).max(1))
    }

    // --- the messages ----------------------------------------------------------------------------------------------------------

    /// `App::message`.
    pub(super) fn on_message(&mut self, msg: u32, cx: &mut Cx) {
        self.live.scale = cx.scale;
        match msg {
            MSG_ENGINE => {
                let Some(e) = self.live.engine.as_mut() else { return };
                for ev in e.events() {
                    self.apply(Cmd::Event(ev), cx);
                }
            }
            MSG_PROBE | MSG_SAVED => {
                let cmds = self.live.inbox.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
                for c in cmds {
                    self.apply(c, cx);
                }
            }
            MSG_TICK => self.tick(cx),
            _ => {}
        }
    }

    /// A tick: is a frame due (asked on every tick, paused too: a seek and a frame step finish only so), the position, and a repaint
    /// when something on screen moved.
    fn tick(&mut self, cx: &mut Cx) {
        self.live.ticks += 1;
        if let Some(t) = &self.live.ticker {
            t.arrived();
        }
        if self.live.lost {
            self.rebuild(cx);
            return;
        }
        let (target, now) = (self.target(), anim::now_ms());
        let network = self.player.media.as_ref().is_some_and(|m| m.network);
        let ask_buffered = network && now.saturating_sub(self.live.buffered_at) >= BUFFERED_EVERY;
        let Some(e) = self.live.engine.as_mut() else { return };
        let frame = if e.frame_due() { e.take_frame(target) } else { None };
        let position = e.position();
        let buffered = ask_buffered.then(|| e.stats().buffered);
        let mut repaint = false;
        if let Some(f) = frame {
            self.live.cur = Some(f);
            self.live.frames += 1;
            repaint = true;
        }
        if let Some(b) = buffered {
            self.live.buffered_at = now;
            repaint |= self.player.buffered != b;
            self.player.buffered = b;
        }
        repaint |= self.refresh_glow(now);
        if self.player.opened && self.player.playing && !self.player.ended {
            let shows = self.player.controls_visible(now);
            let fx = self.player.apply(Cmd::Event(Event::Position(position)), now);
            self.exec(fx, cx);
            let second = self.player.t as i64;
            repaint |= shows && second != self.live.second;
            self.live.second = second;
        }
        if repaint {
            cx.invalidate();
        }
    }

    /// The device the picture was made for is gone: the engine is made anew, and the file goes on from where the model has it.
    fn rebuild(&mut self, cx: &mut Cx) {
        let Self { live, art, .. } = self;
        live.lost = false;
        live.engine = None;
        live.forget_frame(art);
        if let Some(e) = self.player.queue.current().filter(|_| self.live.file && self.player.has_video()) {
            self.live.waiting = Some(Source::File(e.path.clone()));
        }
        self.try_open(cx);
    }

    /// `App::command`: a toast's button was pressed.
    pub(super) fn on_command(&mut self, tag: u32, cx: &mut Cx) {
        if let Some(i) = self.live.toasts.iter().position(|(t, _)| *t == tag) {
            let (_, cmd) = self.live.toasts.remove(i);
            self.apply(cmd, cx);
        }
    }

    /// `App::pointer`: the controls show while the pointer moves, the seek bar is hovered under it and the mini player's buttons show
    /// while it is over the window.
    pub(super) fn on_pointer(&mut self, at: Option<(f32, f32)>, cx: &mut Cx) {
        let now = anim::now_ms();
        let lay = layout(self.size, &self.player, now);
        let p = &self.player;
        let mut cmds = Vec::new();
        match at {
            Some((x, y)) => {
                cmds.push(Cmd::Poke);
                if !p.dragging {
                    match controls::hover_at(&lay, p, x, y) {
                        Some(c) => cmds.push(c),
                        None if p.hover.is_some() => cmds.push(Cmd::BarLeave),
                        None => {}
                    }
                }
                if lay.stand == Stand::Mini && !p.mini_hover {
                    cmds.push(Cmd::MiniHover(true));
                }
            }
            None => {
                if !p.dragging && p.hover.is_some() {
                    cmds.push(Cmd::BarLeave);
                }
                if p.mini_hover {
                    cmds.push(Cmd::MiniHover(false));
                }
            }
        }
        // a pointer that only keeps the controls up changes nothing on screen; one that brings them back, or a hover, does
        let mut changed = !lay.ui;
        for c in cmds {
            changed |= !matches!(c, Cmd::Poke);
            let fx = self.player.apply(c, now);
            self.exec(fx, cx);
        }
        if changed {
            cx.invalidate();
        }
    }

    /// `App::wake`: the timer of the model (the controls hiding, a countdown, a toast's end), of the settings' write and of a file that
    /// waits for the engine.
    pub(super) fn on_wake(&mut self, cx: &mut Cx) {
        self.live.scale = cx.scale;
        self.try_open(cx);
        self.save_settings(false);
        self.apply(Cmd::Tick, cx);
        // the pointer rests over a picture whose controls have gone: it goes too, until it moves
        let now = anim::now_ms();
        if self.live.hwnd != 0 && cx.pointer.is_some() && self.player.stand != Stand::Mini && !self.player.controls_visible(now) {
            cx.cursor(Cursor::Hidden);
        }
    }

    /// `App::close`: where the file stands and every setting are written, and the engine lets go.
    pub(super) fn on_close(&mut self, cx: &mut Cx) {
        let fx = self.player.checkpoint(anim::now_ms());
        self.exec(fx, cx);
        self.save_settings(true);
        self.keep_awake(false);
        self.live.smtc = None;
        self.live.ticker = None;
        self.live.engine = None;
    }

}
