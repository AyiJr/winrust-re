//! Step 1.8. `Player`: every piece of state of the mockup's `state` object (`VP:329`) with real types, and `apply(&mut self, Cmd, Ms) ->
//! Vec<Fx>`. Knows nothing of Windows, so tests drive it with no window and no engine (PLAN 3.2, 3.4).
//!
//! How it is used: the view turns input into a `Cmd` (`keys`, `seek`), calls `apply(cmd, now)` and runs the `Fx` that come back against the
//! engine, the shell and the host; what the engine and the workers say comes back as `Cmd::Event`. Everything on the screen is read from
//! the fields (all public: a demo state is a `Player` set by hand) and from the small queries below, which take `now` where a timer is
//! involved. The model never reads a clock: `now` is the host's, handed in with every command, and a timer that is running asks for a
//! `Cmd::Tick` with `Fx::Wake`.
//!
//! Position: the engine's. The model keeps the last position it was told (`Event::Position`), moves it at once for a seek the user asked
//! for (so two quick key presses add up), and ignores the engine's older positions until the seek is confirmed (`Event::Seeked`) or
//! `SEEK_GRACE` has passed.
//!
//! What is left to the view: `Fx::Wake` is one timer (a new one replaces the old), the settings and resume files are written when `Fx::SaveSettings`
//! and `Fx::SaveResume` say (`settings()`, `resume()` hold what to write; volume keys make many of the first, so the view may delay it),
//! and `checkpoint(now)` is called when the window closes. The sound's own state after `Event::Playing` is not mirrored: `playing` is what the
//! user asked for, so a late event cannot undo a click.
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::queue::{self, Prev, Queue};
use crate::seek::{self, AbStep};
use crate::store;
use crate::subs::{self, Subs};
use crate::time;
use crate::types::{
    AbLoop, Aspect, Cmd, ErrorKind, Event, Fx, Hdr, Hud, HudIcon, Ms, Media, PlayError, Pop, Resume, Secs, Settings, Side, Source, Stand, SubFile, SubSize, SubSource, Toast,
    ToastAction, rule,
};

/// After a seek the engine's positions are ignored for this long unless it confirms the seek first.
const SEEK_GRACE: Ms = 1500;
/// The resume line of the file that plays is written this often, so a crash loses little.
const RESUME_EVERY: Ms = 10_000;
/// While the up-next card counts down the window is woken this often (`VP:341`).
const COUNTDOWN_STEP: Ms = 250;
/// The side panel's width in DIPs (`VP:395`).
pub const SIDE_W: f32 = 320.0;
/// The subtitle delay stays within this many seconds either way.
const SUB_DELAY_MAX: Secs = 60.0;

/// What the end of a file shows over the picture (`VP:559-560`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EndCard {
    None,
    /// "Replay" (the last file, Autoplay off, or the countdown cancelled).
    Replay,
    /// "Up next in N s": the seconds still to count.
    UpNext { left: f32 },
}

/// The choices the last session saved for a file, put back once the file's tracks are known.
#[derive(Clone, Debug)]
struct Restore {
    audio: usize,
    sub: Option<SubSource>,
    delay: Secs,
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

/// The size of the picture in a stage (`VP:395-397`): the whole picture, or with `cover` a picture that covers the stage and is clipped.
/// Rounded to whole pixels like the mockup; `(0, 0)` for a video of no size.
pub fn fit_size(stage: (f32, f32), video: (u32, u32), cover: bool) -> (f32, f32) {
    if video.0 == 0 || video.1 == 0 {
        return (0.0, 0.0);
    }
    let (kx, ky) = (f64::from(stage.0) / f64::from(video.0), f64::from(stage.1) / f64::from(video.1));
    let k = if cover { kx.max(ky) } else { kx.min(ky) };
    ((f64::from(video.0) * k).round() as f32, (f64::from(video.1) * k).round() as f32)
}

fn volume_icon(percent: u8) -> HudIcon {
    match percent {
        0 => HudIcon::VolumeOff,
        1..=49 => HudIcon::VolumeLow,
        _ => HudIcon::VolumeHigh,
    }
}

fn file_label(p: &Path) -> String {
    p.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// What the shelf worker found of a file of the queue that is not the open one: its length and the size of its frame (the queue's rows
/// show both, `side::row_facts`). Held in `Player::shelf` by path.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RowFacts {
    pub duration: Secs,
    pub frame: (u32, u32),
}

#[derive(Clone, Debug)]
pub struct Player {
    // the file
    pub queue: Queue,
    /// The queue's rows' own facts by path, from the shelf worker (`view/live.rs` fills it); empty in a render.
    pub shelf: HashMap<PathBuf, RowFacts>,
    /// What is known of the open file: its name and size at once, the probe's facts when they come.
    pub media: Option<Media>,
    pub error: Option<PlayError>,
    /// The engine has the file ready (`Event::Opened`).
    pub opened: bool,
    pub duration: Secs,

    // transport
    pub t: Secs,
    /// What the user asked for: playing, or paused.
    pub playing: bool,
    pub ended: bool,
    pub buffering: bool,
    /// The stretches of the file the engine holds in memory, seconds from the start (`Stats::buffered`); the view sets it. Only a file on
    /// the network shows it on the bar.
    pub buffered: Vec<(Secs, Secs)>,
    pub speed: f32,
    /// The slowest and the fastest speed the engine takes (`Caps::rate`); the view sets it from the engine.
    pub rate: (f32, f32),
    pub volume: u8,
    pub mute: bool,
    pub looping: bool,
    pub ab: Option<AbLoop>,

    // tracks
    /// Index into `Media::audio`.
    pub audio: usize,
    pub sub: Option<SubSource>,
    pub sub_size: SubSize,
    pub sub_delay: Secs,
    /// The cues held for each source (a file parsed by `LoadSubs`, a track the engine sent).
    pub cues: Vec<(SubSource, Subs)>,

    // the view
    pub stand: Stand,
    /// Where leaving full screen goes back to.
    pub before_full: Stand,
    pub side: Option<Side>,
    pub pop: Option<Pop>,
    pub aspect: Aspect,
    pub ambient: bool,
    pub on_top: bool,
    pub remaining: bool,
    pub autoplay: bool,

    // transient
    /// When the pointer last moved or a command last ran (the controls hide `rule::HIDE_AFTER` after).
    pub ui_at: Ms,
    /// `Some(true)` keeps the controls shown, `Some(false)` hides them, whatever else is going on: the demo states use it (`VP:392`).
    pub ui_pin: Option<bool>,
    /// The pointer's place on the seek bar, a fraction of the duration.
    pub hover: Option<f32>,
    pub dragging: bool,
    /// When the up-next card appeared; it counts `rule::UP_NEXT` seconds from there.
    pub up_next: Option<Ms>,
    /// The "Resumed from" chip: the position, and when it appeared.
    pub resumed: Option<(Secs, Ms)>,
    pub hud: Option<(Hud, Ms)>,
    pub toast: Option<(Toast, Ms)>,
    pub flash: Option<Ms>,
    pub drop_on: bool,
    pub mini_hover: bool,

    seeking: Option<Ms>,
    resume: Vec<Resume>,
    saved_at: Ms,
    restore: Option<Restore>,
    /// The engine listed the tracks and the chapters itself: the probe's lists no longer replace them.
    engine_tracks: bool,
    engine_chapters: bool,
}

impl Player {
    /// A player with nothing open, with the settings of the last run and the resume lines it left.
    pub fn new(settings: Settings, resume: Vec<Resume>) -> Self {
        Self {
            queue: Queue::default(),
            shelf: HashMap::new(),
            media: None,
            error: None,
            opened: false,
            duration: 0.0,
            t: 0.0,
            playing: false,
            ended: false,
            buffering: false,
            buffered: Vec::new(),
            speed: 1.0,
            rate: (rule::SPEEDS[0], rule::SPEEDS[rule::SPEEDS.len() - 1]),
            volume: settings.volume.min(100),
            mute: settings.mute,
            looping: false,
            ab: None,
            audio: 0,
            sub: None,
            sub_size: settings.sub_size,
            sub_delay: 0.0,
            cues: Vec::new(),
            stand: Stand::Normal,
            before_full: Stand::Normal,
            side: settings.side,
            pop: None,
            aspect: settings.aspect,
            ambient: settings.ambient,
            on_top: false,
            remaining: settings.remaining,
            autoplay: settings.autoplay,
            ui_at: 0,
            ui_pin: None,
            hover: None,
            dragging: false,
            up_next: None,
            resumed: None,
            hud: None,
            toast: None,
            flash: None,
            drop_on: false,
            mini_hover: false,
            seeking: None,
            resume,
            saved_at: 0,
            restore: None,
            engine_tracks: false,
            engine_chapters: false,
        }
    }

    /// What `videoview.txt` should hold now.
    pub fn settings(&self) -> Settings {
        Settings {
            volume: self.volume,
            mute: self.mute,
            sub_size: self.sub_size,
            ambient: self.ambient,
            aspect: self.aspect,
            autoplay: self.autoplay,
            remaining: self.remaining,
            side: self.side,
        }
    }

    /// What `videoview-resume.txt` should hold now.
    pub fn resume(&self) -> &[Resume] {
        &self.resume
    }

    // -----------------------------------------------------------------------------------------------------------------
    // queries

    /// A file is open and has not failed: the controls work.
    pub fn has_video(&self) -> bool {
        self.queue.current().is_some() && self.error.is_none()
    }

    /// Whether the bar, the title and the buttons show over the picture (`VP:392`): always when nothing plays, while a menu is open, the
    /// bar is hovered or dragged, or the file ended; while playing, for `rule::HIDE_AFTER` after the last movement or command.
    pub fn controls_visible(&self, now: Ms) -> bool {
        match self.ui_pin {
            Some(shown) => shown,
            None => {
                !self.has_video()
                    || !self.playing
                    || self.pop.is_some()
                    || self.dragging
                    || self.hover.is_some()
                    || self.ended
                    || now.saturating_sub(self.ui_at) < rule::HIDE_AFTER
            }
        }
    }

    /// The mini player's dim layer and buttons: while paused, and while the pointer is over it (`VP:556`).
    pub fn mini_chrome_visible(&self) -> bool {
        !self.playing || self.mini_hover
    }

    /// The seconds the up-next card still has to count, `None` when there is no card.
    pub fn up_next_left(&self, now: Ms) -> Option<f32> {
        let since = self.up_next?;
        let used = now.saturating_sub(since) as f32 / 1000.0;
        Some((rule::UP_NEXT - used).max(0.0))
    }

    /// What the end of the file shows (`VP:559-560`): nothing in the mini player, nothing before the end.
    pub fn end_card(&self, now: Ms) -> EndCard {
        if !self.has_video() || !self.ended || self.stand == Stand::Mini {
            EndCard::None
        } else if let Some(left) = self.up_next_left(now).filter(|_| self.queue.has_next()) {
            EndCard::UpNext { left }
        } else {
            EndCard::Replay
        }
    }

    /// The HUD pill while it is due (`rule::HUD_FOR`).
    pub fn hud(&self, now: Ms) -> Option<&Hud> {
        self.hud.as_ref().filter(|(_, at)| now.saturating_sub(*at) < rule::HUD_FOR).map(|(h, _)| h)
    }

    pub fn toast(&self, now: Ms) -> Option<&Toast> {
        self.toast.as_ref().filter(|(_, at)| now.saturating_sub(*at) < rule::TOAST_FOR).map(|(t, _)| t)
    }

    pub fn flashing(&self, now: Ms) -> bool {
        self.flash.is_some_and(|at| now.saturating_sub(at) < rule::FLASH_FOR)
    }

    /// The position of the "Resumed from" chip while it shows; never in the mini player (`VP:561`).
    pub fn resumed_chip(&self, now: Ms) -> Option<Secs> {
        self.resumed.filter(|(_, at)| now.saturating_sub(*at) < rule::RESUMED_FOR && self.stand != Stand::Mini && self.has_video()).map(|(t, _)| t)
    }

    /// The chips beside the title (`VP:484-485`): the resolution ("4K", "1440p", "1080p", "720p"), "HDR" or "Dolby Vision", and the frame
    /// rate from `rule::FPS_CHIP`. Nothing for a file the probe has not read, or a sound only.
    pub fn chips(&self) -> Vec<String> {
        let Some(v) = self.media.as_ref().and_then(|m| m.video.as_ref()).filter(|v| v.width > 0 && v.height > 0) else { return Vec::new() };
        let short = v.width.min(v.height);
        let mut out = vec![match short {
            2160.. => "4K".to_owned(),
            1440.. => "1440p".to_owned(),
            1080.. => "1080p".to_owned(),
            n => format!("{n}p"),
        }];
        match v.hdr {
            Some(Hdr::DolbyVision) => out.push("Dolby Vision".to_owned()),
            Some(Hdr::Hdr10 | Hdr::Hlg) => out.push("HDR".to_owned()),
            None => {}
        }
        if v.fps >= rule::FPS_CHIP {
            out.push(format!("{} fps", v.fps.round()));
        }
        out
    }

    /// The width of the stage in a window of this width: the side panel takes `SIDE_W` of it, except in the mini player (`VP:395`).
    pub fn stage_width(&self, window: f32) -> f32 {
        if self.side.is_some() && self.stand != Stand::Mini { window - SIDE_W } else { window }
    }

    /// The size of the picture in a stage of this size (`VP:395-397`): the whole picture in a normal window, a covering one in the mini
    /// player and with "Fill".
    pub fn picture_size(&self, stage: (f32, f32)) -> (f32, f32) {
        let video = self.media.as_ref().and_then(|m| m.video.as_ref()).map_or((0, 0), |v| (v.width, v.height));
        fit_size(stage, video, self.stand == Stand::Mini || self.aspect == Aspect::Fill)
    }

    /// The subtitle sources of the file: its own tracks, then the files beside it and those added, each with the name the list shows.
    pub fn sub_sources(&self) -> Vec<(SubSource, String)> {
        let Some(m) = &self.media else { return Vec::new() };
        let own = m.subs.iter().map(|t| (SubSource::Embedded(t.id), t.label.clone()));
        own.chain(m.sub_files.iter().map(|f| (SubSource::File(f.path.clone()), f.label.clone()))).collect()
    }

    /// The subtitle text on the picture now: not in the mini player, not at the end, not while the bar is hovered (`VP:481`).
    pub fn subtitle(&self) -> Option<String> {
        if !self.has_video() || self.stand == Stand::Mini || self.ended || self.hover.is_some() {
            return None;
        }
        let src = self.sub.as_ref()?;
        self.cues.iter().find(|(k, _)| k == src)?.1.text_at(self.t, self.sub_delay)
    }

    /// The Previous button is lit (`VP:549`).
    pub fn prev_enabled(&self) -> bool {
        self.queue.prev_enabled(if self.has_video() { self.t } else { 0.0 })
    }

    /// The Next button is lit.
    pub fn next_enabled(&self) -> bool {
        self.queue.has_next()
    }

    // -----------------------------------------------------------------------------------------------------------------
    // commands

    /// Takes one command at host time `now` and says what the window must do about it.
    pub fn apply(&mut self, cmd: Cmd, now: Ms) -> Vec<Fx> {
        let mut fx = Vec::new();
        self.expire(now);
        // a toast's button that was pressed is spent
        if self.toast.as_ref().and_then(|(t, _)| t.action.as_ref()).is_some_and(|a| *a.then == cmd) {
            self.toast = None;
        }
        // anything the user does shows the controls; the clock, the engine and a drag passing over do not
        if !matches!(cmd, Cmd::Tick | Cmd::Event(_) | Cmd::DropOver(_) | Cmd::MiniHover(_)) {
            self.ui_at = now;
        }
        let v = self.has_video();
        match cmd {
            Cmd::PlayPause => {
                if v {
                    self.toggle_play(now, &mut fx);
                }
            }
            Cmd::Replay => {
                if v {
                    self.replay(now, &mut fx);
                }
            }
            Cmd::Jump(d) => {
                if v {
                    self.seek(self.t + d, true, now, &mut fx);
                    self.show_hud(if d < 0.0 { HudIcon::Back } else { HudIcon::Forward }, time::jump(d), now);
                }
            }
            Cmd::SeekTo { t, exact } => {
                if v {
                    self.seek(t, exact, now, &mut fx);
                }
            }
            Cmd::SeekTenth(n) => {
                if v {
                    self.seek(seek::tenth(n, self.duration), true, now, &mut fx);
                }
            }
            Cmd::SeekStart => {
                if v {
                    self.seek(0.0, true, now, &mut fx);
                }
            }
            Cmd::SeekEnd => {
                if v {
                    self.seek(self.duration - 1.0, true, now, &mut fx);
                }
            }
            Cmd::FrameStep(d) => {
                if v {
                    self.frame_step(d, now, &mut fx);
                }
            }
            Cmd::Prev => self.prev(now, &mut fx),
            Cmd::Next => self.next(now, &mut fx),
            Cmd::PlayIndex(i) => self.play_index(i, now, &mut fx),

            Cmd::BarHover(f) => {
                if v {
                    self.hover = Some(f.clamp(0.0, 1.0));
                }
            }
            Cmd::BarDown(f) => {
                if v {
                    self.dragging = true;
                    self.hover = Some(f.clamp(0.0, 1.0));
                    self.seek(f64::from(f.clamp(0.0, 1.0)) * self.duration, false, now, &mut fx);
                }
            }
            Cmd::BarDrag(f) => {
                if v {
                    self.hover = Some(f.clamp(0.0, 1.0));
                    if self.dragging {
                        self.seek(f64::from(f.clamp(0.0, 1.0)) * self.duration, false, now, &mut fx);
                    }
                }
            }
            Cmd::BarUp => self.end_drag(now, &mut fx),
            Cmd::BarLeave => {
                self.end_drag(now, &mut fx);
                self.hover = None;
            }

            Cmd::VolumeStep(d) => {
                self.volume = (i32::from(self.volume) + d).clamp(0, 100) as u8;
                self.mute = false;
                self.show_hud(volume_icon(self.volume), format!("{}%", self.volume), now);
                fx.push(self.volume_fx());
                save(&mut fx);
            }
            Cmd::SetVolume(p) => {
                self.volume = p.min(100);
                self.mute = false;
                fx.push(self.volume_fx());
                save(&mut fx);
            }
            Cmd::ToggleMute => {
                self.mute = !self.mute;
                let (icon, text) = if self.mute {
                    (HudIcon::VolumeOff, t!("Без звука", "Muted", ja: "ミュート", pt: "Sem som", zh: "已静音").to_owned())
                } else {
                    (HudIcon::VolumeHigh, format!("{}%", self.volume))
                };
                self.show_hud(icon, text, now);
                fx.push(self.volume_fx());
                save(&mut fx);
            }
            Cmd::SpeedStep(d) => self.set_speed(self.speed_stepped(d), true, now, &mut fx),
            Cmd::SetSpeed(s) => self.set_speed(s.clamp(self.rate.0, self.rate.1), false, now, &mut fx),

            Cmd::ToggleLoop => {
                self.looping = !self.looping;
                self.pop = None;
                let text = if self.looping {
                    t!("Повтор вкл.", "Loop on", ja: "リピート オン", pt: "Repetição ativada", zh: "循环已开启")
                } else {
                    t!("Повтор выкл.", "Loop off", ja: "リピート オフ", pt: "Repetição desativada", zh: "循环已关闭")
                };
                self.show_hud(HudIcon::Loop, text, now);
                fx.push(Fx::Loop(self.looping));
            }
            Cmd::AbStep => {
                if v {
                    self.ab_step(now, &mut fx);
                }
            }
            Cmd::ToggleAspect => {
                self.aspect = if self.aspect == Aspect::Fill { Aspect::Fit } else { Aspect::Fill };
                self.pop = None;
                save(&mut fx);
            }
            Cmd::ToggleAmbient => {
                self.ambient = !self.ambient;
                self.pop = None;
                save(&mut fx);
            }
            Cmd::ToggleOnTop => {
                self.on_top = !self.on_top;
                self.pop = None;
                fx.push(Fx::OnTop(self.on_top));
            }
            Cmd::SaveFrame => {
                if v {
                    self.pop = None;
                    self.flash = Some(now);
                    fx.push(Fx::SaveFrame);
                    fx.push(Fx::Flash);
                }
            }

            Cmd::CycleSubs => {
                if v {
                    self.cycle_subs(now, &mut fx);
                }
            }
            Cmd::SetSub(src) => self.set_sub(src, &mut fx),
            Cmd::SetAudio(i) => self.set_audio(i, true, now, &mut fx),
            Cmd::SetSubSize(s) => {
                self.sub_size = s;
                save(&mut fx);
            }
            Cmd::SubDelayStep(n) => {
                self.sub_delay = (((self.sub_delay + f64::from(n) * rule::SUB_DELAY_STEP) * 10.0).round() / 10.0).clamp(-SUB_DELAY_MAX, SUB_DELAY_MAX);
                fx.push(Fx::SubDelay(self.sub_delay));
            }
            Cmd::AddSubs => {
                self.pop = None;
                fx.push(Fx::BrowseSubs);
            }
            Cmd::AddSubFile(p) => {
                if v {
                    self.add_sub_file(p, &mut fx);
                }
            }

            Cmd::ToggleFull => {
                if v {
                    let to = if self.stand == Stand::Full {
                        self.before_full
                    } else {
                        self.before_full = self.stand;
                        Stand::Full
                    };
                    self.set_stand(to, &mut fx);
                }
            }
            Cmd::ToggleMini => self.set_stand(if self.stand == Stand::Mini { Stand::Normal } else { Stand::Mini }, &mut fx),
            Cmd::Escape => {
                if self.pop.is_some() {
                    self.pop = None;
                } else if self.stand == Stand::Full {
                    self.set_stand(self.before_full, &mut fx);
                } else if self.stand == Stand::Mini {
                    self.set_stand(Stand::Normal, &mut fx);
                }
            }
            Cmd::ToggleSide(s) => {
                self.side = if self.side == Some(s) { None } else { Some(s) };
                save(&mut fx);
            }
            Cmd::SetSide(s) => {
                self.side = s;
                // the More popover's "File details" row comes here: the row is done with, and so is the popover
                self.pop = None;
                save(&mut fx);
            }
            Cmd::TogglePop(p) => {
                self.pop = if self.pop == Some(p) { None } else { Some(p) };
                self.hover = None;
            }
            Cmd::ClosePop => self.pop = None,
            Cmd::ToggleRemaining => {
                self.remaining = !self.remaining;
                save(&mut fx);
            }
            Cmd::ToggleAutoplay => {
                self.autoplay = !self.autoplay;
                if !self.autoplay {
                    self.up_next = None;
                }
                save(&mut fx);
            }
            Cmd::ShowInFolder => {
                self.pop = None;
                if let Some(e) = self.queue.current() {
                    fx.push(Fx::Reveal(e.path.clone()));
                }
            }
            Cmd::Reveal(p) => fx.push(Fx::Reveal(p)),
            Cmd::OpenStore => fx.extend(self.error.as_ref().and_then(PlayError::store_page).map(Fx::OpenStore)),
            Cmd::Browse => fx.push(Fx::Browse),
            Cmd::OpenLink => {
                let text = t!("Открытие ссылок появится позже", "Opening links is coming later", ja: "リンクを開く機能は後日追加されます", pt: "Abrir links será adicionado mais tarde", zh: "打开链接功能将在稍后推出");
                self.say(text.to_owned(), None, now);
            }
            Cmd::CancelUpNext => self.up_next = None,
            Cmd::StartOver => {
                self.resumed = None;
                if v {
                    self.seek(0.0, true, now, &mut fx);
                }
            }
            Cmd::Open(paths) => self.open_paths(&paths, now, &mut fx),
            Cmd::DropOver(on) => self.drop_on = on,
            Cmd::Poke => {}
            Cmd::MiniHover(on) => self.mini_hover = on,
            Cmd::Tick => self.tick(now, &mut fx),

            Cmd::Event(e) => self.event(e, now, &mut fx),
        }
        if let Some(w) = self.wake(now) {
            fx.push(w);
        }
        fx
    }

    /// Opens `queue` and plays its current file, from where it was left if the resume file says so. What `Cmd::Open` does once it has made
    /// the queue; also the way to start a player in a test with no disk.
    pub fn start(&mut self, queue: Queue, now: Ms) -> Vec<Fx> {
        let mut fx = Vec::new();
        self.note_position(now, &mut fx);
        self.queue = queue;
        self.open_current(now, &mut fx);
        if let Some(w) = self.wake(now) {
            fx.push(w);
        }
        fx
    }

    /// The window is closing (or the program is being stopped): the position of the file that plays goes into the resume lines, and
    /// everything is to be written. The view calls it from `App::close`.
    pub fn checkpoint(&mut self, now: Ms) -> Vec<Fx> {
        let mut fx = Vec::new();
        self.note_position(now, &mut fx);
        save(&mut fx);
        fx.push(Fx::KeepAwake(false));
        fx
    }

    // -----------------------------------------------------------------------------------------------------------------
    // the pieces of a command

    fn show_hud(&mut self, icon: HudIcon, text: impl Into<String>, now: Ms) {
        self.hud = Some((Hud { icon, text: text.into() }, now));
    }

    /// An error about a stream that cannot be decoded names the codec of the file's picture, as the probe read it from the stream: the
    /// engine knows only that "a decoder" is missing. Called when either the error or the facts arrive, whichever is last.
    fn name_the_codec(&mut self) {
        let codec = self.media.as_ref().and_then(|m| m.video.as_ref()).map(|v| v.codec.as_str()).filter(|c| !c.is_empty());
        if let (Some(e), Some(codec)) = (self.error.as_mut(), codec)
            && e.codec.is_empty()
            && matches!(e.kind, ErrorKind::NoDecoder | ErrorKind::Unsupported)
        {
            e.codec = codec.to_owned();
        }
    }

    fn say(&mut self, text: String, action: Option<ToastAction>, now: Ms) {
        self.toast = Some((Toast { text, action }, now));
    }

    fn volume_fx(&self) -> Fx {
        Fx::Volume { percent: self.volume, muted: self.mute }
    }

    /// Timers that ran out are cleared, so the fields never hold what the screen no longer shows.
    fn expire(&mut self, now: Ms) {
        let gone = |at: Ms, span: Ms| now.saturating_sub(at) >= span;
        if self.hud.as_ref().is_some_and(|(_, at)| gone(*at, rule::HUD_FOR)) {
            self.hud = None;
        }
        if self.toast.as_ref().is_some_and(|(_, at)| gone(*at, rule::TOAST_FOR)) {
            self.toast = None;
        }
        if self.flash.is_some_and(|at| gone(at, rule::FLASH_FOR)) {
            self.flash = None;
        }
        if self.resumed.is_some_and(|(_, at)| gone(at, rule::RESUMED_FOR)) {
            self.resumed = None;
        }
    }

    /// When the window must next be woken for a `Tick`, if any timer is running.
    fn wake(&self, now: Ms) -> Option<Fx> {
        let mut due: Option<Ms> = None;
        let mut at = |t: Ms| due = Some(due.map_or(t, |d| d.min(t)));
        if let Some((_, s)) = &self.hud {
            at(s + rule::HUD_FOR);
        }
        if let Some((_, s)) = &self.toast {
            at(s + rule::TOAST_FOR);
        }
        if let Some(s) = self.flash {
            at(s + rule::FLASH_FOR);
        }
        if let Some((_, s)) = self.resumed {
            at(s + rule::RESUMED_FOR);
        }
        if let Some(s) = self.up_next {
            at((now + COUNTDOWN_STEP).min(s + (rule::UP_NEXT * 1000.0) as Ms));
        }
        let hiding = self.ui_pin.is_none() && self.has_video() && self.playing && !self.ended && self.pop.is_none() && !self.dragging && self.hover.is_none();
        if hiding && now.saturating_sub(self.ui_at) < rule::HIDE_AFTER {
            at(self.ui_at + rule::HIDE_AFTER);
        }
        due.map(|d| Fx::Wake(d.saturating_sub(now).max(1)))
    }

    fn tick(&mut self, now: Ms, fx: &mut Vec<Fx>) {
        // the countdown ran out: the next file starts (`VP:343`)
        if self.up_next.is_some() && self.up_next_left(now) == Some(0.0) {
            self.up_next = None;
            if self.queue.has_next() {
                self.open_index(self.queue.index() + 1, now, fx);
            }
        }
    }

    fn set_stand(&mut self, to: Stand, fx: &mut Vec<Fx>) {
        self.stand = to;
        self.pop = None;
        self.hover = None;
        fx.push(Fx::Stand(to));
    }

    // --- transport ---------------------------------------------------------------------------------------------------

    /// A seek the user asked for: the position moves at once (`SEEK_GRACE` shields it from the engine's older ones), the end is no longer
    /// reached, and the countdown to the next file stops (`VP:354`).
    fn seek(&mut self, t: Secs, exact: bool, now: Ms, fx: &mut Vec<Fx>) {
        let t = seek::clamp_time(t, self.duration);
        self.t = t;
        self.ended = false;
        self.up_next = None;
        self.seeking = Some(now + SEEK_GRACE);
        fx.push(Fx::Seek { t, exact });
    }

    fn toggle_play(&mut self, now: Ms, fx: &mut Vec<Fx>) {
        if self.ended {
            self.replay(now, fx);
            return;
        }
        self.playing = !self.playing;
        if self.playing {
            fx.push(Fx::Play);
        } else {
            fx.push(Fx::Pause);
            self.note_position(now, fx);
        }
        fx.push(Fx::KeepAwake(self.playing));
        self.show_hud(if self.playing { HudIcon::Play } else { HudIcon::Pause }, "", now);
    }

    fn replay(&mut self, now: Ms, fx: &mut Vec<Fx>) {
        self.seek(0.0, true, now, fx);
        self.playing = true;
        fx.push(Fx::Play);
        fx.push(Fx::KeepAwake(true));
    }

    fn frame_step(&mut self, d: i8, now: Ms, fx: &mut Vec<Fx>) {
        self.playing = false;
        fx.push(Fx::FrameStep(d));
        fx.push(Fx::KeepAwake(false));
        let step = if d > 0 { "+1" } else { "−1" };
        let text = tf!("Кадр {}", "Frame {}", ja: "フレーム {}", pt: "Quadro {}", zh: "帧 {}", step);
        self.show_hud(if d > 0 { HudIcon::StepForward } else { HudIcon::StepBack }, text, now);
    }

    /// The end of a drag: the button went up, or the pointer left the bar. The drag moved by keyframes; now the exact seek.
    fn end_drag(&mut self, now: Ms, fx: &mut Vec<Fx>) {
        if self.dragging {
            self.dragging = false;
            self.seeking = Some(now + SEEK_GRACE);
            fx.push(Fx::Seek { t: self.t, exact: true });
        }
    }

    /// The speed `d` steps along `rule::SPEEDS` (within what the engine takes) from the one nearest the present speed (`VP:411`).
    fn speed_stepped(&self, d: i32) -> f32 {
        let list: Vec<f32> = rule::SPEEDS.iter().copied().filter(|s| (self.rate.0..=self.rate.1).contains(s)).collect();
        let Some(near) = (0..list.len()).min_by(|&a, &b| (list[a] - self.speed).abs().total_cmp(&(list[b] - self.speed).abs())) else { return self.speed };
        let at = (near as i64 + i64::from(d)).clamp(0, list.len() as i64 - 1) as usize;
        list[at]
    }

    /// `keep_pop`: the keys leave the speed menu open, a pick from it closes it (`VP:410`).
    fn set_speed(&mut self, s: f32, keep_pop: bool, now: Ms, fx: &mut Vec<Fx>) {
        self.speed = s;
        if !keep_pop {
            self.pop = None;
        }
        self.show_hud(HudIcon::Speed, time::speed(s, lang!()), now);
        fx.push(Fx::Rate(s));
    }

    /// The A-B button (`VP:419`).
    fn ab_step(&mut self, now: Ms, fx: &mut Vec<Fx>) {
        match seek::ab_step(self.ab, self.t) {
            AbStep::Started(ab) => {
                self.ab = Some(ab);
                self.pop = None;
                let text = tf!("Начало отрезка: {}", "Loop start: {}", ja: "ループ開始: {}", pt: "Início do trecho: {}", zh: "循环起点：{}", time::time(ab.a));
                self.say(text, None, now);
            }
            AbStep::Closed(ab) => {
                self.ab = Some(ab);
                self.pop = None;
                let (a, b) = (ab.a, ab.b.unwrap_or(ab.a));
                let text = tf!("Повтор отрезка {} – {}", "Looping {} – {}", ja: "{} – {} をループ再生", pt: "Repetindo {} – {}", zh: "正在循环 {} – {}", time::time(a), time::time(b));
                self.say(text, None, now);
                self.replay_from(a, now, fx);
            }
            AbStep::TooShort => {
                let text = t!("Конец должен быть позже начала", "The end must come after the start", ja: "終了は開始より後にしてください", pt: "O fim deve vir depois do início", zh: "终点必须晚于起点");
                self.say(text.to_owned(), None, now);
            }
            AbStep::Cleared => {
                self.ab = None;
                self.pop = None;
                let text = t!("Повтор отрезка выключен", "A–B loop cleared", ja: "A–B ループを解除しました", pt: "Repetição A–B desativada", zh: "已取消 A–B 循环");
                self.say(text.to_owned(), None, now);
            }
        }
    }

    /// Back to `a` and playing: a loop was closed.
    fn replay_from(&mut self, a: Secs, now: Ms, fx: &mut Vec<Fx>) {
        self.seek(a, true, now, fx);
        self.playing = true;
        fx.push(Fx::Play);
        fx.push(Fx::KeepAwake(true));
    }

    // --- tracks and subtitles --------------------------------------------------------------------------------------

    fn set_audio(&mut self, i: usize, say: bool, now: Ms, fx: &mut Vec<Fx>) {
        let Some(track) = self.media.as_ref().and_then(|m| m.audio.get(i)).cloned() else { return };
        self.audio = i;
        fx.push(Fx::Audio(track.id));
        if say {
            let text = tf!("Звуковая дорожка: {}", "Audio track: {}", ja: "音声トラック: {}", pt: "Faixa de áudio: {}", zh: "音轨：{}", track.label);
            self.say(text, None, now);
        }
    }

    /// Chooses a subtitle source (or none). A file is parsed by the shell's thread on its first use; its cues come back as an event.
    fn set_sub(&mut self, src: Option<SubSource>, fx: &mut Vec<Fx>) {
        if let Some(SubSource::File(p)) = &src
            && !self.cues.iter().any(|(k, _)| matches!(k, SubSource::File(q) if same_path(q, p)))
        {
            fx.push(Fx::LoadSubs(p.clone()));
        }
        self.sub = src.clone();
        fx.push(Fx::Sub(src));
    }

    /// `C`: off, then each track and file in turn, and a toast with "Add..." when there is nothing to show (`VP:422`).
    fn cycle_subs(&mut self, now: Ms, fx: &mut Vec<Fx>) {
        let all = self.sub_sources();
        if all.is_empty() {
            let text = t!("В этом файле нет субтитров", "This file has no subtitles", ja: "このファイルには字幕がありません", pt: "Este arquivo não tem legendas", zh: "此文件没有字幕");
            let label = t!("Добавить…", "Add…", ja: "追加…", pt: "Adicionar…", zh: "添加…");
            self.say(text.to_owned(), Some(ToastAction { label: label.to_owned(), then: Box::new(Cmd::AddSubs) }), now);
            return;
        }
        let at = self.sub.as_ref().and_then(|s| all.iter().position(|(k, _)| k == s));
        let next = match at {
            None => Some(0),
            Some(i) if i + 1 < all.len() => Some(i + 1),
            Some(_) => None,
        };
        let (src, label) = match next {
            Some(i) => (Some(all[i].0.clone()), all[i].1.clone()),
            None => (None, t!("Субтитры выкл.", "Subtitles off", ja: "字幕オフ", pt: "Legendas desativadas", zh: "字幕已关闭").to_owned()),
        };
        self.set_sub(src, fx);
        self.show_hud(HudIcon::Subs, label, now);
    }

    /// A subtitle file was chosen or dropped: it joins the list and is shown.
    fn add_sub_file(&mut self, path: PathBuf, fx: &mut Vec<Fx>) {
        let Some(m) = self.media.as_mut() else { return };
        // a file already listed (the same path in another spelling) keeps the listed one, so its cues are found
        let path = match m.sub_files.iter().find(|f| same_path(&f.path, &path)) {
            Some(f) => f.path.clone(),
            None => {
                m.sub_files.push(SubFile { label: file_label(&path), path: path.clone(), lang: String::new() });
                path
            }
        };
        self.set_sub(Some(SubSource::File(path)), fx);
    }

    /// The tracks and the subtitle the last session left on this file, put back once the file's own lists are known.
    fn apply_restore(&mut self, force: bool, now: Ms, fx: &mut Vec<Fx>) {
        let known = self.media.as_ref().is_some_and(|m| !m.audio.is_empty());
        if self.restore.is_none() || !(known || force) {
            return;
        }
        let Some(r) = self.restore.take() else { return };
        if r.audio > 0 {
            self.set_audio(r.audio, false, now, fx);
        }
        let sub_there = |s: &SubSource| match s {
            SubSource::Embedded(id) => self.media.as_ref().is_some_and(|m| m.subs.iter().any(|t| t.id == *id)),
            SubSource::File(p) => p.is_file(),
        };
        if let Some(src) = r.sub.filter(|s| sub_there(s)) {
            if let SubSource::File(p) = &src
                && let Some(m) = self.media.as_mut()
                && !m.sub_files.iter().any(|f| same_path(&f.path, p))
            {
                m.sub_files.push(SubFile { label: file_label(p), path: p.clone(), lang: String::new() });
            }
            self.set_sub(Some(src), fx);
        }
        if r.delay != 0.0 {
            self.sub_delay = r.delay;
            fx.push(Fx::SubDelay(r.delay));
        }
    }

    // --- files -------------------------------------------------------------------------------------------------------

    /// Files came in. Subtitle files go to the file that plays; the rest become the queue and the first plays. Leaves the mini player
    /// (`Main:2263`).
    fn open_paths(&mut self, paths: &[PathBuf], now: Ms, fx: &mut Vec<Fx>) {
        let is_sub = |p: &PathBuf| p.extension().and_then(|e| e.to_str()).is_some_and(|e| subs::EXTS.contains(&e.to_ascii_lowercase().as_str()));
        let (subs, videos): (Vec<PathBuf>, Vec<PathBuf>) = paths.iter().cloned().partition(is_sub);
        if !videos.is_empty() {
            let q = Queue::open(&videos);
            if q.is_empty() {
                let text = t!("Видео не найдено", "No videos found", ja: "動画が見つかりません", pt: "Nenhum vídeo encontrado", zh: "未找到视频");
                self.say(text.to_owned(), None, now);
                return;
            }
            if self.stand == Stand::Mini {
                self.set_stand(Stand::Normal, fx);
            }
            self.note_position(now, fx);
            self.queue = q;
            self.open_current(now, fx);
        }
        for s in subs {
            if self.has_video() {
                self.add_sub_file(s, fx);
            }
        }
    }

    fn open_index(&mut self, i: usize, now: Ms, fx: &mut Vec<Fx>) {
        if i < self.queue.len() {
            self.note_position(now, fx);
            self.queue.go(i);
            self.open_current(now, fx);
        }
    }

    fn play_index(&mut self, i: usize, now: Ms, fx: &mut Vec<Fx>) {
        if i == self.queue.index() && self.has_video() {
            self.toggle_play(now, fx);
        } else {
            self.open_index(i, now, fx);
        }
    }

    fn prev(&mut self, now: Ms, fx: &mut Vec<Fx>) {
        let position = if self.has_video() { self.t } else { 0.0 };
        if position <= rule::PREV_RESTARTS {
            self.note_position(now, fx);
        }
        match self.queue.prev(position) {
            Prev::Restart => self.seek(0.0, true, now, fx),
            Prev::Moved(_) => self.open_current(now, fx),
            Prev::Stay => {}
        }
    }

    fn next(&mut self, now: Ms, fx: &mut Vec<Fx>) {
        if self.queue.has_next() {
            self.note_position(now, fx);
            self.queue.next();
            self.open_current(now, fx);
        }
    }

    /// Starts the queue's current file: a clean state for it, from the remembered place if there is one (`VP:355-362`), and the engine's
    /// own settings given again.
    fn open_current(&mut self, now: Ms, fx: &mut Vec<Fx>) {
        let Some(e) = self.queue.current().cloned() else { return };
        let known = store::resume_point(&self.resume, &e.path, e.size, e.modified).cloned();
        let start = known.as_ref().map_or(0.0, |r| r.seconds);
        self.t = start;
        self.error = None;
        self.opened = false;
        self.duration = 0.0;
        self.playing = true;
        self.ended = false;
        self.buffering = false;
        self.buffered.clear();
        self.up_next = None;
        self.ab = None;
        self.hover = None;
        self.dragging = false;
        self.pop = None;
        self.seeking = None;
        self.audio = 0;
        self.sub = None;
        self.sub_delay = 0.0;
        self.cues.clear();
        self.engine_tracks = false;
        self.engine_chapters = false;
        self.resumed = known.as_ref().map(|r| (r.seconds, now));
        self.restore = known.map(|r| Restore { audio: r.audio as usize, sub: r.sub, delay: r.sub_delay });
        self.media = Some(Media { path: e.path.clone(), name: e.name.clone(), size: e.size, modified: e.modified, ..Media::default() });
        self.ui_at = now;
        self.saved_at = now;
        fx.push(Fx::Open { src: Source::File(e.path), start, play: true });
        fx.push(self.volume_fx());
        if (self.speed - 1.0).abs() > f32::EPSILON {
            fx.push(Fx::Rate(self.speed));
        }
        if self.looping {
            fx.push(Fx::Loop(true));
        }
        fx.push(Fx::KeepAwake(true));
    }

    /// Writes where the file that plays stands into the resume lines (and asks for them to be saved): a file left between five seconds and
    /// five before its end is remembered, one that ended or was left at its edges is forgotten (`VP:350`, `VP:358`).
    fn note_position(&mut self, now: Ms, fx: &mut Vec<Fx>) {
        let Some(e) = self.queue.current() else { return };
        if self.error.is_some() || !self.opened || self.duration <= 0.0 {
            return;
        }
        if !self.ended && store::worth_resuming(self.t, self.duration) {
            let r = Resume {
                path: e.path.clone(),
                seconds: self.t,
                duration: self.duration,
                size: e.size,
                modified: e.modified,
                audio: self.audio as u32,
                sub: self.sub.clone(),
                sub_delay: self.sub_delay,
            };
            store::remember(&mut self.resume, r);
        } else {
            store::forget(&mut self.resume, &e.path);
        }
        self.saved_at = now;
        fx.push(Fx::SaveResume);
    }

    // --- the engine and the workers ----------------------------------------------------------------------------------

    fn event(&mut self, e: Event, now: Ms, fx: &mut Vec<Fx>) {
        match e {
            Event::Media(m) => {
                let m = *m;
                if self.queue.current().is_none_or(|c| !same_path(&c.path, &m.path)) {
                    return; // the facts of a file that is no longer the open one
                }
                let old = self.media.take();
                let mut m = m;
                if let Some(o) = old.filter(|_| self.engine_tracks || self.engine_chapters) {
                    if self.engine_tracks {
                        (m.audio, m.subs) = (o.audio, o.subs);
                    }
                    if self.engine_chapters {
                        m.chapters = o.chapters;
                    }
                }
                if self.duration <= 0.0 {
                    self.duration = m.duration;
                }
                self.media = Some(m);
                self.name_the_codec();
                self.apply_restore(true, now, fx);
            }
            Event::Opened { duration } => {
                self.opened = true;
                self.error = None;
                self.buffering = false;
                if duration > 0.0 {
                    self.duration = duration;
                }
            }
            Event::Position(p) => {
                if self.seeking.is_some_and(|until| now < until) || self.dragging || self.ended {
                    return;
                }
                self.seeking = None;
                self.t = p;
                if let Some(a) = seek::ab_wrap(self.ab, p) {
                    self.seek(a, true, now, fx);
                }
                if self.playing && now.saturating_sub(self.saved_at) >= RESUME_EVERY {
                    self.note_position(now, fx);
                }
            }
            Event::Playing(on) => {
                // `playing` is what was asked for; only the end of a wait is taken from here
                if on {
                    self.buffering = false;
                }
            }
            Event::Buffering(on) => self.buffering = on,
            Event::Seeked(p) => {
                self.seeking = None;
                if !self.dragging {
                    self.t = p;
                }
            }
            Event::Ended => {
                if self.duration > 0.0 {
                    self.t = self.duration;
                }
                self.playing = false;
                self.ended = true;
                self.buffering = false;
                self.seeking = None;
                self.up_next = queue::up_next_start(self.queue.has_next(), self.autoplay).map(|_| now);
                if let Some(e) = self.queue.current() {
                    store::forget(&mut self.resume, &e.path);
                    fx.push(Fx::SaveResume);
                }
                fx.push(Fx::KeepAwake(false));
            }
            Event::Error(err) => {
                // the engine and the probe each say why, in either order: the one that knows more stays (the probe's is `Other` for what
                // it has no word for)
                if !(err.kind == ErrorKind::Other && self.error.is_some()) {
                    self.error = Some(err);
                }
                self.name_the_codec();
                self.playing = false;
                self.buffering = false;
                self.seeking = None;
                fx.push(Fx::KeepAwake(false));
            }
            Event::Tracks { audio, subs } => {
                self.engine_tracks = true;
                if let Some(m) = self.media.as_mut() {
                    m.audio = audio;
                    m.subs = subs;
                }
                if self.media.as_ref().is_some_and(|m| self.audio >= m.audio.len()) {
                    self.audio = 0;
                }
                self.apply_restore(false, now, fx);
            }
            Event::Chapters(c) => {
                self.engine_chapters = true;
                if let Some(m) = self.media.as_mut() {
                    m.chapters = c;
                }
            }
            Event::Cues { source, cues } => match self.cues.iter_mut().find(|(k, _)| *k == source) {
                Some((_, s)) => s.add(cues),
                None => self.cues.push((source, Subs::new(cues))),
            },
            Event::Saved(Some(p)) => {
                let folder = p.parent().map(file_label).unwrap_or_default();
                let text = tf!("Кадр сохранён в «{}» · {}", "Frame saved to {} · {}", ja: "フレームを「{}」に保存しました · {}", pt: "Quadro salvo em {} · {}", zh: "已将帧保存到“{}” · {}", folder, time::time(self.t));
                let label = t!("Показать", "Show", ja: "表示", pt: "Mostrar", zh: "显示");
                self.say(text, Some(ToastAction { label: label.to_owned(), then: Box::new(Cmd::Reveal(p)) }), now);
            }
            Event::Saved(None) => {
                let text = t!("Не удалось сохранить кадр", "Couldn't save the frame", ja: "フレームを保存できませんでした", pt: "Não foi possível salvar o quadro", zh: "无法保存帧");
                self.say(text.to_owned(), None, now);
            }
        }
    }
}

/// `Fx::SaveSettings`, once: a command that changes two settings still asks for one write.
fn save(fx: &mut Vec<Fx>) {
    if !fx.contains(&Fx::SaveSettings) {
        fx.push(Fx::SaveSettings);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Cue, ErrorKind, Track, VideoInfo};

    fn entry(n: usize) -> crate::types::Entry {
        crate::types::Entry { path: PathBuf::from(format!("C:\\v\\a{n}.mp4")), name: format!("a{n}.mp4"), size: 1000 + n as u64, modified: 1_700_000_000 }
    }

    fn queue(n: usize, at: usize) -> Queue {
        Queue::from_entries((0..n).map(entry).collect(), at)
    }

    /// `n` files, the `at`-th open at 0 s, a hundred seconds long, playing.
    fn player(n: usize, at: usize) -> Player {
        let mut p = Player::new(Settings::default(), Vec::new());
        p.start(queue(n, at), 0);
        p.apply(Cmd::Event(Event::Opened { duration: 100.0 }), 0);
        p
    }

    fn resume(n: usize, seconds: Secs) -> Resume {
        let e = entry(n);
        Resume { path: e.path, seconds, duration: 100.0, size: e.size, modified: e.modified, audio: 0, sub: None, sub_delay: 0.0 }
    }

    fn media(w: u32, h: u32, fps: f32, hdr: Option<Hdr>) -> Media {
        let e = entry(0);
        Media {
            path: e.path,
            name: e.name,
            size: e.size,
            modified: e.modified,
            duration: 100.0,
            video: Some(VideoInfo { width: w, height: h, fps, hdr, ..VideoInfo::default() }),
            ..Media::default()
        }
    }

    fn with_media(p: &mut Player, m: Media) {
        p.apply(Cmd::Event(Event::Media(Box::new(m))), 0);
    }

    fn open_of(n: usize, start: Secs) -> Fx {
        Fx::Open { src: Source::File(entry(n).path), start, play: true }
    }

    fn seek_t(fx: &[Fx]) -> Option<Secs> {
        fx.iter().find_map(|f| if let Fx::Seek { t, .. } = f { Some(*t) } else { None })
    }

    #[test]
    fn controls_hide_two_and_a_half_seconds_after_the_last_movement() {
        let mut p = Player::new(Settings::default(), Vec::new());
        assert!(p.controls_visible(999_999), "nothing open");
        p.start(queue(1, 0), 0);
        p.apply(Cmd::Event(Event::Opened { duration: 100.0 }), 0);
        let fx = p.apply(Cmd::Poke, 1000);
        assert_eq!(fx, vec![Fx::Wake(2600)]);
        assert!(p.controls_visible(3599));
        assert!(!p.controls_visible(3600));
        // the pointer on the bar, a menu, a drag keep them
        p.apply(Cmd::BarHover(0.5), 5000);
        assert!(p.controls_visible(50_000));
        p.apply(Cmd::BarLeave, 5000);
        assert!(!p.controls_visible(9000));
        p.apply(Cmd::TogglePop(Pop::Speed), 5000);
        assert!(p.controls_visible(50_000));
        p.apply(Cmd::ClosePop, 5000);
        assert!(!p.controls_visible(9000));
        p.apply(Cmd::BarDown(0.2), 6000);
        assert!(p.controls_visible(50_000));
        p.apply(Cmd::BarUp, 6000);
        assert!(p.controls_visible(50_000), "the pointer is still on the bar");
        p.apply(Cmd::BarLeave, 6000);
        assert!(!p.controls_visible(50_000));
        // paused: always; the pin overrides everything
        p.apply(Cmd::PlayPause, 6000);
        assert!(p.controls_visible(50_000));
        p.ui_pin = Some(false);
        assert!(!p.controls_visible(6000));
        p.ui_pin = Some(true);
        p.apply(Cmd::PlayPause, 6000);
        assert!(p.controls_visible(50_000));
        p.ui_pin = None;
        // the end of the file
        p.apply(Cmd::Event(Event::Ended), 7000);
        assert!(p.controls_visible(50_000));
    }

    #[test]
    fn a_moving_pointer_is_not_a_command_but_the_mini_hover_and_the_clock_do_not_show_controls() {
        let mut p = player(1, 0);
        p.apply(Cmd::Poke, 1000);
        p.apply(Cmd::Tick, 2000);
        p.apply(Cmd::MiniHover(true), 2000);
        p.apply(Cmd::DropOver(true), 2000);
        assert!(!p.controls_visible(3600), "ui_at is still 1000");
    }

    #[test]
    fn the_end_of_a_file_counts_down_to_the_next_one() {
        let mut p = player(2, 0);
        let fx = p.apply(Cmd::Event(Event::Ended), 5000);
        assert!(p.ended && !p.playing);
        assert_eq!(p.t, 100.0);
        assert!(fx.contains(&Fx::KeepAwake(false)));
        assert_eq!(fx.last(), Some(&Fx::Wake(250)));
        assert_eq!(p.end_card(5000), EndCard::UpNext { left: 5.0 });
        assert_eq!(p.end_card(7000), EndCard::UpNext { left: 3.0 });
        assert!(!p.apply(Cmd::Tick, 9999).iter().any(|f| matches!(f, Fx::Open { .. })));
        let fx = p.apply(Cmd::Tick, 10_000);
        assert!(fx.contains(&open_of(1, 0.0)));
        assert_eq!(p.queue.index(), 1);
        assert!(!p.ended && p.playing);
        assert_eq!(p.end_card(10_000), EndCard::None);
        // the engine's last positions after the end do not undo it
        p.apply(Cmd::Event(Event::Opened { duration: 100.0 }), 10_100);
        p.apply(Cmd::Event(Event::Ended), 20_000);
        p.apply(Cmd::Event(Event::Position(99.5)), 20_100);
        assert_eq!(p.t, 100.0);
    }

    #[test]
    fn up_next_needs_a_next_file_and_autoplay_and_can_be_cancelled() {
        // the last file
        let mut p = player(2, 1);
        p.apply(Cmd::Event(Event::Ended), 0);
        assert_eq!(p.end_card(0), EndCard::Replay);
        // autoplay off
        let mut p = player(2, 0);
        p.apply(Cmd::ToggleAutoplay, 0);
        p.apply(Cmd::Event(Event::Ended), 0);
        assert_eq!(p.end_card(0), EndCard::Replay);
        // cancelled
        let mut p = player(2, 0);
        p.apply(Cmd::Event(Event::Ended), 0);
        p.apply(Cmd::CancelUpNext, 1000);
        assert_eq!(p.end_card(1000), EndCard::Replay);
        assert!(!p.apply(Cmd::Tick, 60_000).iter().any(|f| matches!(f, Fx::Open { .. })));
        // never over the mini player
        p.stand = Stand::Mini;
        assert_eq!(p.end_card(1000), EndCard::None);
    }

    #[test]
    fn play_at_the_end_starts_the_file_again_and_a_seek_leaves_the_end() {
        let mut p = player(2, 0);
        p.apply(Cmd::Event(Event::Ended), 5000);
        let fx = p.apply(Cmd::PlayPause, 6000);
        assert_eq!(&fx[..3], &[Fx::Seek { t: 0.0, exact: true }, Fx::Play, Fx::KeepAwake(true)]);
        assert!(!p.ended && p.playing && p.up_next.is_none());
        assert_eq!(p.t, 0.0);
        p.apply(Cmd::Event(Event::Ended), 7000);
        let fx = p.apply(Cmd::SeekTo { t: 40.0, exact: true }, 8000);
        assert_eq!(seek_t(&fx), Some(40.0));
        assert!(!p.ended && p.up_next.is_none());
    }

    #[test]
    fn a_file_left_in_the_middle_resumes_and_says_so() {
        let mut p = Player::new(Settings::default(), vec![resume(0, 40.0)]);
        let fx = p.start(queue(2, 0), 1000);
        assert!(fx.contains(&open_of(0, 40.0)));
        assert_eq!(p.t, 40.0);
        assert_eq!(p.resumed_chip(1000), Some(40.0));
        assert_eq!(p.resumed_chip(6999), Some(40.0));
        assert_eq!(p.resumed_chip(7000), None);
        let fx = p.apply(Cmd::StartOver, 2000);
        assert_eq!(fx[0], Fx::Seek { t: 0.0, exact: true });
        assert_eq!(p.resumed_chip(2000), None);
    }

    #[test]
    fn a_file_left_near_an_edge_or_changed_starts_from_the_beginning() {
        // five seconds from the end of a hundred
        let mut p = Player::new(Settings::default(), vec![resume(0, 97.0)]);
        assert!(p.start(queue(1, 0), 0).contains(&open_of(0, 0.0)));
        assert_eq!(p.resumed_chip(0), None);
        // at the very start
        let mut p = Player::new(Settings::default(), vec![resume(0, 4.0)]);
        assert!(p.start(queue(1, 0), 0).contains(&open_of(0, 0.0)));
        // another file under the same name
        let mut r = resume(0, 40.0);
        r.size += 1;
        let mut p = Player::new(Settings::default(), vec![r]);
        assert!(p.start(queue(1, 0), 0).contains(&open_of(0, 0.0)));
    }

    #[test]
    fn leaving_a_file_remembers_the_place_and_the_end_forgets_it() {
        let mut p = player(3, 0);
        p.apply(Cmd::Event(Event::Position(30.0)), 1000);
        let fx = p.apply(Cmd::Next, 2000);
        assert!(fx.contains(&Fx::SaveResume));
        assert!(fx.contains(&open_of(1, 0.0)));
        assert_eq!(p.resume().len(), 1);
        assert_eq!((p.resume()[0].path.clone(), p.resume()[0].seconds, p.resume()[0].duration), (entry(0).path, 30.0, 100.0));
        // back to it: from where it was left
        let fx = p.apply(Cmd::Prev, 3000);
        assert!(fx.contains(&open_of(0, 30.0)));
        // played to the end: forgotten
        p.apply(Cmd::Event(Event::Opened { duration: 100.0 }), 3100);
        let fx = p.apply(Cmd::Event(Event::Ended), 4000);
        assert!(fx.contains(&Fx::SaveResume));
        assert!(p.resume().is_empty());
    }

    #[test]
    fn a_checkpoint_while_playing_writes_the_resume_lines_and_the_settings() {
        let mut p = player(1, 0);
        p.apply(Cmd::Event(Event::Position(12.0)), 1000);
        let fx = p.checkpoint(2000);
        assert_eq!(fx, vec![Fx::SaveResume, Fx::SaveSettings, Fx::KeepAwake(false)]);
        assert_eq!(p.resume()[0].seconds, 12.0);
        // every ten seconds of playing, too
        let mut p = player(1, 0);
        assert!(!p.apply(Cmd::Event(Event::Position(5.0)), 9999).contains(&Fx::SaveResume));
        assert!(p.apply(Cmd::Event(Event::Position(6.0)), 10_000).contains(&Fx::SaveResume));
        assert_eq!(p.resume()[0].seconds, 6.0);
    }

    fn failure(kind: ErrorKind) -> Event {
        Event::Error(PlayError { kind, codec: String::new(), code: -1, detail: String::new() })
    }

    fn coded(codec: &str) -> Media {
        let mut m = media(1920, 1080, 24.0, None);
        m.video.as_mut().unwrap().codec = codec.into();
        m
    }

    #[test]
    fn a_missing_decoder_is_named_by_the_probes_codec_whichever_comes_last_and_the_store_page_follows() {
        // the engine's error first, the facts after
        let mut p = player(1, 0);
        p.apply(Cmd::Event(failure(ErrorKind::NoDecoder)), 1000);
        assert_eq!(p.error.as_ref().map(|e| e.codec.as_str()), Some(""));
        assert!(p.apply(Cmd::OpenStore, 1000).is_empty(), "no codec, no page");
        with_media(&mut p, coded("HEVC (H.265)"));
        assert_eq!(p.error.as_ref().map(|e| e.codec.as_str()), Some("HEVC (H.265)"));
        let fx = p.apply(Cmd::OpenStore, 1100);
        assert_eq!(fx, vec![Fx::OpenStore("ms-windows-store://pdp/?ProductId=9N4WGH0Z6VHQ".into())]);
        // the facts first, the error after
        let mut p = player(1, 0);
        with_media(&mut p, coded("AV1"));
        p.apply(Cmd::Event(failure(ErrorKind::NoDecoder)), 1000);
        assert_eq!(p.error.as_ref().map(|e| e.codec.as_str()), Some("AV1"));
        assert!(p.apply(Cmd::OpenStore, 1100).contains(&Fx::OpenStore("ms-windows-store://pdp/?ProductId=9MVZQVXJBQ9V".into())));
        assert!(!p.playing && !p.has_video());
        // a codec the Store has nothing for is named but sends nowhere; a damaged file is not blamed on a codec
        let mut p = player(1, 0);
        with_media(&mut p, coded("Indeo 5"));
        p.apply(Cmd::Event(failure(ErrorKind::NoDecoder)), 1000);
        assert_eq!(p.error.as_ref().map(|e| e.codec.as_str()), Some("Indeo 5"));
        assert!(p.apply(Cmd::OpenStore, 1100).is_empty());
        let mut p = player(1, 0);
        with_media(&mut p, coded("HEVC (H.265)"));
        p.apply(Cmd::Event(failure(ErrorKind::Damaged)), 1000);
        assert_eq!(p.error.as_ref().map(|e| e.codec.as_str()), Some(""));
        assert!(p.apply(Cmd::OpenStore, 1100).is_empty());
        // the probe's `Other` does not wipe out what the engine knew
        let mut p = player(1, 0);
        p.apply(Cmd::Event(failure(ErrorKind::NoDecoder)), 1000);
        p.apply(Cmd::Event(failure(ErrorKind::Other)), 1001);
        assert_eq!(p.error.as_ref().map(|e| e.kind), Some(ErrorKind::NoDecoder));
        // a new file starts clean
        p.start(queue(1, 0), 2000);
        assert!(p.error.is_none());
    }

    #[test]
    fn previous_restarts_after_three_seconds_and_goes_back_before_that() {
        let mut p = player(3, 1);
        p.apply(Cmd::Event(Event::Position(10.0)), 1000);
        assert!(p.prev_enabled());
        let fx = p.apply(Cmd::Prev, 2000);
        assert_eq!(fx[0], Fx::Seek { t: 0.0, exact: true });
        assert_eq!(p.queue.index(), 1);
        let fx = p.apply(Cmd::Prev, 2100);
        assert!(fx.contains(&open_of(0, 0.0)));
        assert_eq!(p.queue.index(), 0);
        // the first file at its start: nothing to go back to
        assert!(!p.prev_enabled());
        let fx = p.apply(Cmd::Prev, 2200);
        assert!(!fx.iter().any(|f| matches!(f, Fx::Open { .. } | Fx::Seek { .. })));
        assert_eq!(p.queue.index(), 0);
        // far enough in, it is lit again
        p.apply(Cmd::Event(Event::Position(5.0)), 9000);
        assert!(p.prev_enabled());
    }

    #[test]
    fn next_stops_at_the_last_file_and_a_new_file_starts_clean() {
        let mut p = player(2, 0);
        assert!(p.next_enabled());
        p.apply(Cmd::AbStep, 0);
        p.apply(Cmd::TogglePop(Pop::Speed), 0);
        p.apply(Cmd::SetSpeed(1.5), 0);
        let fx = p.apply(Cmd::Next, 1000);
        assert!(fx.contains(&open_of(1, 0.0)));
        assert!(fx.contains(&Fx::Rate(1.5)), "the speed stays");
        assert!(fx.contains(&Fx::KeepAwake(true)));
        assert!(p.ab.is_none() && p.pop.is_none() && p.audio == 0 && p.sub.is_none());
        assert_eq!(p.t, 0.0);
        assert!(!p.next_enabled());
        let fx = p.apply(Cmd::Next, 2000);
        assert!(!fx.iter().any(|f| matches!(f, Fx::Open { .. })));
        assert_eq!(p.queue.index(), 1);
    }

    #[test]
    fn a_row_of_the_queue_opens_that_file_and_its_own_row_toggles_play() {
        let mut p = player(3, 0);
        let fx = p.apply(Cmd::PlayIndex(2), 1000);
        assert!(fx.contains(&open_of(2, 0.0)));
        let fx = p.apply(Cmd::PlayIndex(2), 2000);
        assert!(fx.contains(&Fx::Pause));
        assert!(!p.playing);
        let fx = p.apply(Cmd::PlayIndex(9), 3000);
        assert!(!fx.iter().any(|f| matches!(f, Fx::Open { .. })));
    }

    #[test]
    fn the_ab_loop_goes_through_its_steps() {
        let mut p = player(1, 0);
        p.apply(Cmd::Event(Event::Position(10.0)), 1000);
        p.apply(Cmd::AbStep, 1000);
        assert_eq!(p.ab, Some(AbLoop { a: 10.0, b: None }));
        assert_eq!(p.toast(1000).map(|t| t.text.as_str()), Some("Начало отрезка: 00:10"));
        // too close to A
        p.apply(Cmd::Event(Event::Position(10.5)), 1100);
        p.apply(Cmd::AbStep, 1100);
        assert_eq!(p.ab, Some(AbLoop { a: 10.0, b: None }));
        assert_eq!(p.toast(1100).map(|t| t.text.as_str()), Some("Конец должен быть позже начала"));
        // closed: playing from A
        p.apply(Cmd::Event(Event::Position(30.0)), 2000);
        let fx = p.apply(Cmd::AbStep, 2000);
        assert_eq!(p.ab, Some(AbLoop { a: 10.0, b: Some(30.0) }));
        assert_eq!(p.toast(2000).map(|t| t.text.as_str()), Some("Повтор отрезка 00:10 – 00:30"));
        assert_eq!(&fx[..2], &[Fx::Seek { t: 10.0, exact: true }, Fx::Play]);
        assert_eq!(p.t, 10.0);
        // the position reaches B: back to A; inside the loop nothing happens
        let fx = p.apply(Cmd::Event(Event::Position(20.0)), 5000);
        assert_eq!(seek_t(&fx), None);
        let fx = p.apply(Cmd::Event(Event::Position(30.2)), 6000);
        assert_eq!(seek_t(&fx), Some(10.0));
        assert_eq!(p.t, 10.0);
        // cleared
        p.apply(Cmd::AbStep, 7000);
        assert_eq!(p.ab, None);
        assert_eq!(p.toast(7000).map(|t| t.text.as_str()), Some("Повтор отрезка выключен"));
    }

    #[test]
    fn the_picture_fits_or_fills_the_stage() {
        // 16:9 in a 4:3 stage
        assert_eq!(fit_size((800.0, 600.0), (1600, 900), false), (800.0, 450.0));
        assert_eq!(fit_size((800.0, 600.0), (1600, 900), true), (1067.0, 600.0));
        // a vertical video
        assert_eq!(fit_size((800.0, 600.0), (1000, 2000), false), (300.0, 600.0));
        assert_eq!(fit_size((800.0, 600.0), (1000, 2000), true), (800.0, 1600.0));
        assert_eq!(fit_size((800.0, 600.0), (0, 0), false), (0.0, 0.0));

        let mut p = player(1, 0);
        with_media(&mut p, media(1600, 900, 24.0, None));
        assert_eq!(p.picture_size((800.0, 600.0)), (800.0, 450.0));
        p.apply(Cmd::ToggleAspect, 0);
        assert_eq!(p.aspect, Aspect::Fill);
        assert_eq!(p.picture_size((800.0, 600.0)), (1067.0, 600.0));
        p.apply(Cmd::ToggleAspect, 0);
        assert_eq!(p.picture_size((800.0, 600.0)), (800.0, 450.0));
        // the mini player always covers
        p.stand = Stand::Mini;
        assert_eq!(p.picture_size((800.0, 600.0)), (1067.0, 600.0));
    }

    #[test]
    fn the_side_panel_takes_320_of_the_stage_except_in_the_mini_player() {
        let mut p = player(1, 0);
        assert_eq!(p.stage_width(1200.0), 1200.0);
        p.apply(Cmd::ToggleSide(Side::Queue), 0);
        assert_eq!(p.stage_width(1200.0), 880.0);
        p.stand = Stand::Mini;
        assert_eq!(p.stage_width(1200.0), 1200.0);
    }

    #[test]
    fn a_side_panel_chosen_from_the_more_popover_closes_the_popover() {
        let mut p = player(1, 0);
        p.apply(Cmd::TogglePop(Pop::More), 0);
        assert_eq!(p.pop, Some(Pop::More));
        p.apply(Cmd::SetSide(Some(Side::Details)), 0);
        assert_eq!((p.side, p.pop), (Some(Side::Details), None));
    }

    #[test]
    fn a_new_file_starts_with_nothing_buffered() {
        let mut p = player(2, 0);
        p.buffered = vec![(0.0, 40.0)];
        p.apply(Cmd::Next, 0);
        assert!(p.buffered.is_empty());
    }

    #[test]
    fn the_chips_name_the_resolution_hdr_and_a_high_frame_rate() {
        let mut p = player(1, 0);
        assert!(p.chips().is_empty(), "the probe has not read the file");
        with_media(&mut p, media(3840, 2160, 24.0, Some(Hdr::Hdr10)));
        assert_eq!(p.chips(), ["4K", "HDR"]);
        with_media(&mut p, media(1920, 1080, 60.0, None));
        assert_eq!(p.chips(), ["1080p", "60 fps"]);
        with_media(&mut p, media(1280, 720, 49.9, Some(Hdr::DolbyVision)));
        assert_eq!(p.chips(), ["720p", "Dolby Vision"]);
        with_media(&mut p, media(2560, 1440, 30.0, Some(Hdr::Hlg)));
        assert_eq!(p.chips(), ["1440p", "HDR"]);
        // the shorter side counts: a vertical 1080 x 1920 is "1080p"
        with_media(&mut p, media(1080, 1920, 30.0, None));
        assert_eq!(p.chips(), ["1080p"]);
        with_media(&mut p, media(640, 480, 50.0, None));
        assert_eq!(p.chips(), ["480p", "50 fps"]);
    }

    #[test]
    fn speed_steps_along_the_list_and_stops_at_its_ends() {
        let mut p = player(1, 0);
        let mut seen = Vec::new();
        for _ in 0..4 {
            let fx = p.apply(Cmd::SpeedStep(1), 0);
            seen.push(fx.iter().find_map(|f| if let Fx::Rate(r) = f { Some(*r) } else { None }));
        }
        assert_eq!(seen, [Some(1.25), Some(1.5), Some(2.0), Some(2.0)]);
        assert_eq!(p.hud(0).map(|h| (h.icon, h.text.as_str())), Some((HudIcon::Speed, "2×")));
        for _ in 0..6 {
            p.apply(Cmd::SpeedStep(-1), 0);
        }
        assert_eq!(p.speed, 0.5);
        p.apply(Cmd::SpeedStep(1), 0);
        assert_eq!(p.hud(0).map(|h| h.text.as_str()), Some("0,75×"));
        // a speed the engine cannot do is not offered or taken
        p.rate = (1.0, 1.5);
        p.apply(Cmd::SetSpeed(2.0), 0);
        assert_eq!(p.speed, 1.5);
        p.apply(Cmd::SpeedStep(1), 0);
        assert_eq!(p.speed, 1.5);
        p.apply(Cmd::SetSpeed(0.5), 0);
        assert_eq!(p.speed, 1.0);
        // the menu closes on a pick, the key leaves it
        p.apply(Cmd::TogglePop(Pop::Speed), 0);
        p.apply(Cmd::SpeedStep(1), 0);
        assert_eq!(p.pop, Some(Pop::Speed));
        p.apply(Cmd::SetSpeed(1.0), 0);
        assert_eq!(p.pop, None);
    }

    #[test]
    fn volume_stays_between_nothing_and_a_hundred() {
        let mut p = player(1, 0);
        assert_eq!(p.volume, 72);
        let fx = p.apply(Cmd::VolumeStep(5), 0);
        assert_eq!(fx[0], Fx::Volume { percent: 77, muted: false });
        assert!(fx.contains(&Fx::SaveSettings));
        assert_eq!(p.hud(0).map(|h| (h.icon, h.text.as_str())), Some((HudIcon::VolumeHigh, "77%")));
        p.apply(Cmd::SetVolume(98), 0);
        p.apply(Cmd::VolumeStep(5), 0);
        assert_eq!(p.volume, 100);
        p.apply(Cmd::SetVolume(250), 0);
        assert_eq!(p.volume, 100);
        p.apply(Cmd::SetVolume(30), 0);
        p.apply(Cmd::VolumeStep(-5), 0);
        assert_eq!((p.volume, p.hud(0).map(|h| h.icon)), (25, Some(HudIcon::VolumeLow)));
        p.apply(Cmd::SetVolume(3), 0);
        p.apply(Cmd::VolumeStep(-5), 0);
        assert_eq!((p.volume, p.hud(0).map(|h| h.icon)), (0, Some(HudIcon::VolumeOff)));
        p.apply(Cmd::VolumeStep(-5), 0);
        assert_eq!(p.volume, 0);
        // mute keeps the number; a step unmutes
        p.apply(Cmd::SetVolume(40), 0);
        let fx = p.apply(Cmd::ToggleMute, 0);
        assert_eq!(fx[0], Fx::Volume { percent: 40, muted: true });
        assert_eq!(p.hud(0).map(|h| h.text.as_str()), Some("Без звука"));
        let fx = p.apply(Cmd::VolumeStep(5), 0);
        assert_eq!(fx[0], Fx::Volume { percent: 45, muted: false });
        assert_eq!(p.settings().volume, 45);
    }

    #[test]
    fn jumps_add_up_and_the_engines_older_positions_wait_for_the_seek() {
        let mut p = player(1, 0);
        let fx = p.apply(Cmd::Jump(10.0), 1000);
        assert_eq!(fx[0], Fx::Seek { t: 10.0, exact: true });
        assert_eq!(p.hud(1000).map(|h| h.text.as_str()), Some("+10 с"));
        p.apply(Cmd::Event(Event::Position(0.5)), 1200);
        assert_eq!(p.t, 10.0);
        let fx = p.apply(Cmd::Jump(10.0), 1300);
        assert_eq!(fx[0], Fx::Seek { t: 20.0, exact: true });
        p.apply(Cmd::Event(Event::Seeked(20.0)), 1400);
        p.apply(Cmd::Event(Event::Position(21.0)), 1500);
        assert_eq!(p.t, 21.0);
        p.apply(Cmd::Jump(-30.0), 1600);
        assert_eq!(p.t, 0.0);
        assert_eq!(p.hud(1600).map(|h| (h.icon, h.text.as_str())), Some((HudIcon::Back, "−30 с")));
        // a seek waits no longer than the grace
        p.apply(Cmd::Event(Event::Position(7.0)), 3200);
        assert_eq!(p.t, 7.0);
    }

    #[test]
    fn seeks_stay_inside_the_file_and_a_drag_seeks_by_keyframes_then_exactly() {
        let mut p = player(1, 0);
        let fx = p.apply(Cmd::SeekTo { t: 500.0, exact: true }, 0);
        assert!((seek_t(&fx).unwrap() - 99.99).abs() < 1e-9);
        assert_eq!(seek_t(&p.apply(Cmd::SeekTo { t: -5.0, exact: true }, 0)), Some(0.0));
        assert_eq!(seek_t(&p.apply(Cmd::SeekTenth(3), 0)), Some(30.0));
        let fx = p.apply(Cmd::BarDown(0.25), 1000);
        assert_eq!(fx[0], Fx::Seek { t: 25.0, exact: false });
        let fx = p.apply(Cmd::BarDrag(0.5), 1010);
        assert_eq!(fx[0], Fx::Seek { t: 50.0, exact: false });
        // the engine's positions do not fight the knob
        p.apply(Cmd::Event(Event::Position(3.0)), 1020);
        assert_eq!(p.t, 50.0);
        let fx = p.apply(Cmd::BarUp, 1030);
        assert_eq!(fx[0], Fx::Seek { t: 50.0, exact: true });
        assert!(!p.dragging);
        assert_eq!(p.hover, Some(0.5));
        // a drag over the bar with no button down only hovers
        let fx = p.apply(Cmd::BarDrag(0.9), 1040);
        assert_eq!(seek_t(&fx), None);
        p.apply(Cmd::BarLeave, 1050);
        assert_eq!(p.hover, None);
    }

    #[test]
    fn a_frame_step_pauses_and_says_which_way() {
        let mut p = player(1, 0);
        let fx = p.apply(Cmd::FrameStep(1), 0);
        assert_eq!(&fx[..2], &[Fx::FrameStep(1), Fx::KeepAwake(false)]);
        assert!(!p.playing);
        assert_eq!(p.hud(0).map(|h| (h.icon, h.text.as_str())), Some((HudIcon::StepForward, "Кадр +1")));
        p.apply(Cmd::FrameStep(-1), 0);
        assert_eq!(p.hud(0).map(|h| (h.icon, h.text.as_str())), Some((HudIcon::StepBack, "Кадр −1")));
    }

    #[test]
    fn escape_closes_the_menu_then_full_screen_then_the_mini_player() {
        let mut p = player(1, 0);
        p.apply(Cmd::ToggleMini, 0);
        assert_eq!(p.stand, Stand::Mini);
        let fx = p.apply(Cmd::Escape, 0);
        assert_eq!(p.stand, Stand::Normal);
        assert!(fx.contains(&Fx::Stand(Stand::Normal)));
        let fx = p.apply(Cmd::ToggleFull, 0);
        assert!(fx.contains(&Fx::Stand(Stand::Full)));
        p.apply(Cmd::TogglePop(Pop::More), 0);
        let fx = p.apply(Cmd::Escape, 0);
        assert!(!fx.iter().any(|f| matches!(f, Fx::Stand(_))));
        assert_eq!((p.pop, p.stand), (None, Stand::Full));
        let fx = p.apply(Cmd::Escape, 0);
        assert!(fx.contains(&Fx::Stand(Stand::Normal)));
        assert!(!p.apply(Cmd::Escape, 0).iter().any(|f| matches!(f, Fx::Stand(_))));
        // full screen goes back to where it came from
        p.apply(Cmd::ToggleSide(Side::Queue), 0);
        p.apply(Cmd::ToggleFull, 0);
        p.apply(Cmd::ToggleFull, 0);
        assert_eq!(p.stand, Stand::Normal);
    }

    #[test]
    fn subtitles_cycle_through_the_tracks_and_files_and_off() {
        let mut p = player(1, 0);
        let mut m = media(1280, 720, 24.0, None);
        m.subs = vec![Track { id: 3, label: "English".to_owned(), ..Track::default() }];
        m.sub_files = vec![SubFile { path: PathBuf::from("C:\\v\\a0.srt"), label: "a0.srt".to_owned(), lang: String::new() }];
        with_media(&mut p, m);
        let fx = p.apply(Cmd::CycleSubs, 0);
        assert!(fx.contains(&Fx::Sub(Some(SubSource::Embedded(3)))));
        assert_eq!(p.hud(0).map(|h| (h.icon, h.text.as_str())), Some((HudIcon::Subs, "English")));
        let file = SubSource::File(PathBuf::from("C:\\v\\a0.srt"));
        let fx = p.apply(Cmd::CycleSubs, 0);
        assert!(fx.contains(&Fx::LoadSubs(PathBuf::from("C:\\v\\a0.srt"))));
        assert!(fx.contains(&Fx::Sub(Some(file))));
        let fx = p.apply(Cmd::CycleSubs, 0);
        assert!(fx.contains(&Fx::Sub(None)));
        assert_eq!(p.hud(0).map(|h| h.text.as_str()), Some("Субтитры выкл."));
        assert_eq!(p.sub, None);
    }

    #[test]
    fn with_no_subtitles_the_key_offers_to_add_some() {
        let mut p = player(1, 0);
        p.apply(Cmd::PlayPause, 0);
        let fx = p.apply(Cmd::CycleSubs, 10_000);
        let toast = p.toast(10_000).unwrap().clone();
        assert_eq!(toast.text, "В этом файле нет субтитров");
        let action = toast.action.unwrap();
        assert_eq!((action.label.as_str(), *action.then), ("Добавить…", Cmd::AddSubs));
        assert_eq!(fx.last(), Some(&Fx::Wake(4200)));
        // pressing the button spends the toast
        let fx = p.apply(Cmd::AddSubs, 11_000);
        assert_eq!(fx[0], Fx::BrowseSubs);
        assert!(p.toast(11_000).is_none());
        // a toast is gone after 4.2 s
        p.apply(Cmd::CycleSubs, 20_000);
        assert!(p.toast(24_199).is_some());
        assert!(p.toast(24_200).is_none());
    }

    #[test]
    fn the_subtitle_on_the_picture_follows_the_position_and_the_delay() {
        let mut p = player(1, 0);
        let mut m = media(1280, 720, 24.0, None);
        m.subs = vec![Track { id: 3, label: "English".to_owned(), ..Track::default() }];
        with_media(&mut p, m);
        p.apply(Cmd::Event(Event::Cues { source: SubSource::Embedded(3), cues: vec![Cue { start: 1.0, end: 3.0, text: "Hi".to_owned() }] }), 0);
        assert_eq!(p.subtitle(), None, "none chosen");
        p.apply(Cmd::SetSub(Some(SubSource::Embedded(3))), 0);
        p.apply(Cmd::Event(Event::Position(2.0)), 0);
        assert_eq!(p.subtitle().as_deref(), Some("Hi"));
        p.apply(Cmd::Event(Event::Position(3.5)), 0);
        assert_eq!(p.subtitle(), None);
        // the delay shifts the lines later by a tenth a step
        for _ in 0..10 {
            p.apply(Cmd::SubDelayStep(1), 0);
        }
        assert_eq!(p.sub_delay, 1.0);
        assert_eq!(p.subtitle().as_deref(), Some("Hi"));
        p.apply(Cmd::Event(Event::Position(4.1)), 0);
        assert_eq!(p.subtitle(), None);
        // hidden while the bar is hovered and in the mini player
        p.apply(Cmd::Event(Event::Position(3.5)), 0);
        p.apply(Cmd::BarHover(0.1), 0);
        assert_eq!(p.subtitle(), None);
        p.apply(Cmd::BarLeave, 0);
        p.stand = Stand::Mini;
        assert_eq!(p.subtitle(), None);
    }

    #[test]
    fn a_subtitle_file_dropped_on_the_player_joins_the_file_that_plays() {
        let mut p = player(1, 0);
        let fx = p.apply(Cmd::Open(vec![PathBuf::from("C:\\x\\movie.ASS")]), 0);
        assert!(fx.contains(&Fx::LoadSubs(PathBuf::from("C:\\x\\movie.ASS"))));
        assert!(fx.contains(&Fx::Sub(Some(SubSource::File(PathBuf::from("C:\\x\\movie.ASS"))))));
        assert_eq!(p.sub_sources(), vec![(SubSource::File(PathBuf::from("C:\\x\\movie.ASS")), "movie.ASS".to_owned())]);
        // the same file again is not listed twice, nor parsed again once its cues are in
        p.apply(Cmd::Event(Event::Cues { source: SubSource::File(PathBuf::from("C:\\x\\movie.ASS")), cues: Vec::new() }), 0);
        let fx = p.apply(Cmd::AddSubFile(PathBuf::from("c:\\x\\MOVIE.ass")), 0);
        assert!(!fx.iter().any(|f| matches!(f, Fx::LoadSubs(_))));
        assert_eq!(p.sub_sources().len(), 1);
    }

    #[test]
    fn the_tracks_of_the_last_session_come_back_when_the_engine_lists_them() {
        let mut r = resume(0, 40.0);
        r.audio = 1;
        r.sub = Some(SubSource::Embedded(7));
        r.sub_delay = -0.5;
        let mut p = Player::new(Settings::default(), vec![r]);
        p.start(queue(1, 0), 0);
        let track = |id, label: &str| Track { id, label: label.to_owned(), ..Track::default() };
        let fx = p.apply(Cmd::Event(Event::Tracks { audio: vec![track(1, "Russian"), track(2, "English")], subs: vec![track(7, "Forced")] }), 0);
        assert_eq!(p.audio, 1);
        assert_eq!(p.sub, Some(SubSource::Embedded(7)));
        assert_eq!(p.sub_delay, -0.5);
        assert!(fx.contains(&Fx::Audio(2)));
        assert!(fx.contains(&Fx::Sub(Some(SubSource::Embedded(7)))));
        assert!(fx.contains(&Fx::SubDelay(-0.5)));
        // the probe's lists, coming later, do not replace the engine's
        let mut m = media(1280, 720, 24.0, None);
        m.audio = vec![track(9, "Probe")];
        with_media(&mut p, m);
        assert_eq!(p.media.as_ref().unwrap().audio[0].label, "Russian");
    }

    #[test]
    fn a_picked_audio_track_is_announced() {
        let mut p = player(1, 0);
        let mut m = media(1280, 720, 24.0, None);
        m.audio = vec![Track { id: 4, label: "Русский".to_owned(), ..Track::default() }, Track { id: 5, label: "English".to_owned(), ..Track::default() }];
        with_media(&mut p, m);
        let fx = p.apply(Cmd::SetAudio(1), 0);
        assert_eq!(fx[0], Fx::Audio(5));
        assert_eq!(p.toast(0).map(|t| t.text.as_str()), Some("Звуковая дорожка: English"));
        assert!(p.apply(Cmd::SetAudio(5), 0).iter().all(|f| !matches!(f, Fx::Audio(_))));
    }

    #[test]
    fn a_saved_frame_offers_to_show_it() {
        let mut p = player(1, 0);
        p.apply(Cmd::Event(Event::Position(10.0)), 0);
        let fx = p.apply(Cmd::SaveFrame, 100);
        assert_eq!(&fx[..2], &[Fx::SaveFrame, Fx::Flash]);
        assert!(p.flashing(100) && !p.flashing(550));
        let path = PathBuf::from("C:\\v\\Screenshots\\a0 00-10.png");
        p.apply(Cmd::Event(Event::Saved(Some(path.clone()))), 200);
        assert_eq!(p.toast(200).map(|t| t.text.as_str()), Some("Кадр сохранён в «Screenshots» · 00:10"));
        let fx = p.apply(Cmd::Reveal(path.clone()), 300);
        assert_eq!(fx[0], Fx::Reveal(path));
        assert!(p.toast(300).is_none());
        p.apply(Cmd::Event(Event::Saved(None)), 400);
        assert_eq!(p.toast(400).map(|t| t.text.as_str()), Some("Не удалось сохранить кадр"));
    }

    #[test]
    fn the_settings_are_saved_once_when_they_change() {
        let mut p = player(1, 0);
        let fx = p.apply(Cmd::ToggleAutoplay, 0);
        assert_eq!(fx.iter().filter(|f| **f == Fx::SaveSettings).count(), 1);
        assert!(!p.settings().autoplay);
        p.apply(Cmd::ToggleSide(Side::Details), 0);
        assert_eq!(p.settings().side, Some(Side::Details));
        p.apply(Cmd::ToggleSide(Side::Details), 0);
        assert_eq!(p.settings().side, None);
        p.apply(Cmd::ToggleRemaining, 0);
        p.apply(Cmd::SetSubSize(SubSize::Large), 0);
        let s = p.settings();
        assert_eq!((s.remaining, s.sub_size), (true, SubSize::Large));
        // what was saved starts the next run
        let q = Player::new(s, Vec::new());
        assert_eq!((q.remaining, q.sub_size, q.autoplay), (true, SubSize::Large, false));
    }

    #[test]
    fn a_file_that_fails_leaves_the_controls_up_and_does_nothing_on_play() {
        let mut p = player(1, 0);
        let err = PlayError { kind: ErrorKind::NoDecoder, codec: "Indeo 5".to_owned(), code: 0, detail: String::new() };
        let fx = p.apply(Cmd::Event(Event::Error(err.clone())), 0);
        assert_eq!(fx, vec![Fx::KeepAwake(false)]);
        assert_eq!(p.error, Some(err));
        assert!(!p.has_video());
        assert!(p.controls_visible(999_999));
        assert!(p.apply(Cmd::PlayPause, 0).is_empty());
        // another file clears it
        let mut p2 = player(2, 0);
        p2.error = p.error.clone();
        p2.apply(Cmd::Next, 0);
        assert!(p2.error.is_none());
    }

    #[test]
    fn the_hud_and_the_countdown_ask_for_a_tick_when_they_are_due() {
        let mut p = player(1, 0);
        p.apply(Cmd::PlayPause, 0);
        let fx = p.apply(Cmd::PlayPause, 100);
        // the pill of the second press is due at 1000, the controls at 2700
        assert_eq!(fx.last(), Some(&Fx::Wake(900)));
        // after the pill is gone only the hiding of the controls is left
        let fx = p.apply(Cmd::Tick, 1000);
        assert_eq!(fx, vec![Fx::Wake(1700)]);
        let fx = p.apply(Cmd::Tick, 2700);
        assert!(fx.is_empty());
    }
}