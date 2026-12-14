//! Step 3.2. `SystemMediaTransportControls` for the window: the media keys and the bar's media tile. Its buttons become `Cmd`s.
//!
//! What is published (PLAN 4.4): the file's name as the title, its folder as the subtitle, the type "video", the state (playing, paused,
//! changing, closed), the timeline (length and place, which the system extrapolates while playing, so it is told again only when the
//! place jumps or the state changes), and which of Previous and Next make sense. What comes back: the keys and the buttons of the
//! system's media flyout (Play, Pause, Next, Previous) and a drag on its seek bar, each as the `Cmd` the window's own button would send.
//!
//! The controls are enabled only while a file is open, so an idle player window does not take the media keys away from whatever else
//! is playing. The object comes from `ISystemMediaTransportControlsInterop::GetForWindow`, which works for a plain Win32 window with
//! no package. Everything the system is told is best effort: a call that fails is not worth interrupting a film for.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    Media::{
        MediaPlaybackStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs, SystemMediaTransportControls, SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
        SystemMediaTransportControlsTimelineProperties,
    },
    Win32::{Foundation::HWND, System::WinRT::ISystemMediaTransportControlsInterop},
    core::{HSTRING, Ref, factory},
};

use crate::model::Player;
use crate::types::{Cmd, Ms, Secs};

/// How far the place may stray from what the system works out for itself before it is told the place again, seconds.
const DRIFT: Secs = 1.5;
/// A `TimeSpan` counts hundreds of nanoseconds.
const TICKS: f64 = 10_000_000.0;

/// What the player is doing, as the system's flyout shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// Nothing is open (or the file failed): the controls are off.
    #[default]
    Closed,
    /// A file is opening, or waiting for data.
    Changing,
    Paused,
    Playing,
}

/// Everything the system is told, taken from the player.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    /// The file's name without its extension.
    pub title: String,
    /// The name of the folder it is in.
    pub folder: String,
    pub status: Status,
    pub position: Secs,
    /// 0 when it is not known: there is then no timeline.
    pub duration: Secs,
    pub rate: f32,
    pub next: bool,
    pub prev: bool,
}

fn status_of(p: &Player) -> Status {
    if !p.has_video() {
        Status::Closed
    } else if !p.opened || p.buffering {
        Status::Changing
    } else if p.playing && !p.ended {
        Status::Playing
    } else {
        Status::Paused
    }
}

fn title_of(name: &str) -> String {
    std::path::Path::new(name).file_stem().map_or_else(|| name.to_owned(), |s| s.to_string_lossy().into_owned())
}

fn folder_of(path: &std::path::Path) -> String {
    let Some(dir) = path.parent() else { return String::new() };
    dir.file_name().unwrap_or(dir.as_os_str()).to_string_lossy().into_owned()
}

impl Info {
    pub fn of(p: &Player) -> Self {
        let status = status_of(p);
        match p.queue.current().filter(|_| status != Status::Closed) {
            Some(e) => Self {
                title: title_of(&e.name),
                folder: folder_of(&e.path),
                status,
                position: p.t,
                duration: p.duration,
                rate: p.speed,
                next: p.queue.has_next(),
                prev: p.queue.prev_enabled(p.t),
            },
            None => Self::default(),
        }
    }
}

/// What was last told to the system, and when the place in it was.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    info: Info,
    at: Ms,
}

/// Which parts of what the system holds are out of date.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub text: bool,
    pub status: bool,
    pub buttons: bool,
    pub timeline: bool,
}

impl Plan {
    pub fn any(self) -> bool {
        self.text || self.status || self.buttons || self.timeline
    }
}

/// What must be told to the system now that the player is as `info` says at `now` and the system was last told `said`.
pub fn plan(said: Option<&Said>, info: &Info, now: Ms) -> Plan {
    let Some(s) = said else { return Plan { text: true, status: true, buttons: true, timeline: info.status != Status::Closed } };
    let (was, open) = (&s.info, info.status != Status::Closed);
    // where the system believes the place is by now: it counts on by itself while playing
    let expected = was.position + if was.status == Status::Playing { now.saturating_sub(s.at) as f64 / 1000.0 * f64::from(was.rate) } else { 0.0 };
    Plan {
        text: was.title != info.title || was.folder != info.folder,
        status: was.status != info.status,
        buttons: (was.status != Status::Closed) != open || (open && (was.next != info.next || was.prev != info.prev)),
        timeline: open && (was.status != info.status || was.duration != info.duration || (was.rate - info.rate).abs() > f32::EPSILON || (info.position - expected).abs() > DRIFT),
    }
}

/// The command the system's button is for, if it is one the player has. Play and Pause are meant as they say, so one that the player is
/// already in (the flyout was a moment behind) changes nothing.
pub fn button_cmd(b: SystemMediaTransportControlsButton, playing: bool) -> Option<Cmd> {
    if (b == SystemMediaTransportControlsButton::Play && !playing) || (b == SystemMediaTransportControlsButton::Pause && playing) {
        Some(Cmd::PlayPause)
    } else if b == SystemMediaTransportControlsButton::Next {
        Some(Cmd::Next)
    } else if b == SystemMediaTransportControlsButton::Previous {
        Some(Cmd::Prev)
    } else {
        None
    }
}

/// A drag on the flyout's seek bar: an exact seek to where it was let go.
pub fn seek_cmd(ticks: i64) -> Cmd {
    Cmd::SeekTo { t: ticks.max(0) as f64 / TICKS, exact: true }
}

fn span(t: Secs) -> TimeSpan {
    TimeSpan { Duration: (t.max(0.0) * TICKS) as i64 }
}

pub struct Smtc {
    ctl: SystemMediaTransportControls,
    pressed: i64,
    seek: i64,
    /// Whether the player plays now, for the thread the buttons arrive on.
    playing: Arc<AtomicBool>,
    said: Option<Said>,
}

impl Smtc {
    /// The controls of `hwnd`, off until a file is open. `send` is called, from a thread of the system's, with the command of each
    /// button pressed; it must only leave the command for the UI thread. `Err` says which call failed and how.
    pub fn new(hwnd: isize, send: impl Fn(Cmd) + Send + Sync + 'static) -> Result<Self, String> {
        let step = |what: &'static str| move |e: windows::core::Error| format!("{what}: {e}");
        let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>().map_err(step("the factory"))?;
        // SAFETY: a window of this process; the interop returns the controls the system keeps for it.
        let ctl: SystemMediaTransportControls = unsafe { interop.GetForWindow(HWND(hwnd as *mut _)) }.map_err(step("GetForWindow"))?;
        ctl.SetIsEnabled(false).map_err(step("SetIsEnabled"))?;
        let (send, playing) = (Arc::new(send), Arc::new(AtomicBool::new(false)));
        let (on_button, on_seek, is_playing) = (send.clone(), send, playing.clone());
        let pressed = ctl
            .ButtonPressed(&TypedEventHandler::new(move |_, args: Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
                if let Some(a) = args.as_ref()
                    && let Ok(b) = a.Button()
                    && let Some(c) = button_cmd(b, is_playing.load(Ordering::Relaxed))
                {
                    on_button(c);
                }
                Ok(())
            }))
            .map_err(step("ButtonPressed"))?;
        let seek = ctl
            .PlaybackPositionChangeRequested(&TypedEventHandler::new(move |_, args: Ref<PlaybackPositionChangeRequestedEventArgs>| {
                if let Some(a) = args.as_ref()
                    && let Ok(t) = a.RequestedPlaybackPosition()
                {
                    on_seek(seek_cmd(t.Duration));
                }
                Ok(())
            }))
            .map_err(step("PlaybackPositionChangeRequested"))?;
        Ok(Self { ctl, pressed, seek, playing, said: None })
    }

    /// Tells the system what has changed since it was last told. Cheap when nothing has: it compares, and calls out only for a change.
    pub fn update(&mut self, info: &Info, now: Ms) -> windows::core::Result<()> {
        self.playing.store(info.status == Status::Playing, Ordering::Relaxed);
        let plan = plan(self.said.as_ref(), info, now);
        if !plan.any() {
            return Ok(());
        }
        // told once, whatever comes of it: a call that fails would fail again at the next tick
        let mut said = self.said.take().unwrap_or_else(|| Said { info: Info::default(), at: now });
        if plan.text {
            (said.info.title, said.info.folder) = (info.title.clone(), info.folder.clone());
        }
        if plan.status {
            said.info.status = info.status;
        }
        if plan.buttons {
            (said.info.next, said.info.prev) = (info.next, info.prev);
        }
        if plan.timeline {
            (said.info.position, said.info.duration, said.info.rate, said.at) = (info.position, info.duration, info.rate, now);
        }
        self.said = Some(said);
        self.publish(plan, info)
    }

    fn publish(&self, plan: Plan, info: &Info) -> windows::core::Result<()> {
        let (c, open) = (&self.ctl, info.status != Status::Closed);
        if plan.buttons {
            c.SetIsEnabled(open)?;
            c.SetIsPlayEnabled(open)?;
            c.SetIsPauseEnabled(open)?;
            c.SetIsNextEnabled(open && info.next)?;
            c.SetIsPreviousEnabled(open && info.prev)?;
        }
        if plan.text {
            let u = c.DisplayUpdater()?;
            if open {
                u.SetType(MediaPlaybackType::Video)?;
                let v = u.VideoProperties()?;
                v.SetTitle(&HSTRING::from(info.title.as_str()))?;
                v.SetSubtitle(&HSTRING::from(info.folder.as_str()))?;
            } else {
                u.ClearAll()?;
            }
            u.Update()?;
        }
        if plan.status {
            c.SetPlaybackStatus(match info.status {
                Status::Closed => MediaPlaybackStatus::Closed,
                Status::Changing => MediaPlaybackStatus::Changing,
                Status::Paused => MediaPlaybackStatus::Paused,
                Status::Playing => MediaPlaybackStatus::Playing,
            })?;
        }
        if plan.timeline && info.duration > 0.0 {
            c.SetPlaybackRate(f64::from(info.rate))?;
            let t = SystemMediaTransportControlsTimelineProperties::new()?;
            t.SetStartTime(span(0.0))?;
            t.SetMinSeekTime(span(0.0))?;
            t.SetEndTime(span(info.duration))?;
            t.SetMaxSeekTime(span(info.duration))?;
            t.SetPosition(span(info.position))?;
            c.UpdateTimelineProperties(&t)?;
        }
        Ok(())
    }
}

impl Drop for Smtc {
    /// The player's window is closing: the system's tile lets go of it, and the media keys go back to whoever had them.
    fn drop(&mut self) {
        let _ = self.ctl.RemoveButtonPressed(self.pressed);
        let _ = self.ctl.RemovePlaybackPositionChangeRequested(self.seek);
        let _ = self.ctl.DisplayUpdater().and_then(|u| u.ClearAll().and_then(|()| u.Update()));
        let _ = self.ctl.SetIsEnabled(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::Queue;
    use crate::types::{Entry, Event, Settings};
    use std::path::PathBuf;

    fn entry(path: &str) -> Entry {
        Entry { path: PathBuf::from(path), name: path.rsplit('\\').next().unwrap().to_owned(), size: 1000, modified: 1_700_000_000 }
    }

    fn started(files: &[&str]) -> Player {
        let mut p = Player::new(Settings::default(), Vec::new());
        p.start(Queue::from_entries(files.iter().map(|f| entry(f)).collect(), 0), 0);
        p
    }

    #[test]
    fn the_tile_shows_the_file_without_its_extension_and_the_folder_it_is_in() {
        assert_eq!(Info::of(&Player::new(Settings::default(), Vec::new())), Info::default(), "nothing open: nothing to say");
        let mut p = started(&["C:\\Видео\\Фильмы\\Aurora night.v2.mp4", "C:\\Видео\\Фильмы\\b.mkv"]);
        p.apply(Cmd::Event(Event::Opened { duration: 125.5 }), 0);
        let i = Info::of(&p);
        assert_eq!((i.title.as_str(), i.folder.as_str(), i.status), ("Aurora night.v2", "Фильмы", Status::Playing));
        assert_eq!((i.duration, i.rate, i.next, i.prev), (125.5, 1.0, true, false));
        // a file in the root of a drive is in that drive
        assert_eq!(folder_of(std::path::Path::new("D:\\a.mp4")), "D:\\");
        assert_eq!(title_of("noext"), "noext");
    }

    #[test]
    fn the_state_follows_the_player() {
        let mut p = started(&["C:\\v\\a.mp4"]);
        assert_eq!(Info::of(&p).status, Status::Changing, "asked for, not yet open");
        p.apply(Cmd::Event(Event::Opened { duration: 60.0 }), 0);
        assert_eq!(Info::of(&p).status, Status::Playing);
        p.apply(Cmd::Event(Event::Buffering(true)), 0);
        assert_eq!(Info::of(&p).status, Status::Changing);
        p.apply(Cmd::Event(Event::Buffering(false)), 0);
        p.apply(Cmd::PlayPause, 0);
        assert_eq!(Info::of(&p).status, Status::Paused);
        p.apply(Cmd::PlayPause, 0);
        p.apply(Cmd::Event(Event::Ended), 0);
        assert_eq!(Info::of(&p).status, Status::Paused, "the end is a stop, the file is still open");
        let i = Info::of(&p);
        assert_eq!((i.position, i.next, i.prev), (60.0, false, true), "at the end of the only file Previous restarts it");
        p.apply(Cmd::Event(Event::Error(crate::types::PlayError { kind: crate::types::ErrorKind::Other, codec: String::new(), code: 0, detail: String::new() })), 0);
        assert_eq!(Info::of(&p), Info::default(), "a file that failed leaves the tile empty and the keys free");
    }

    #[test]
    fn the_system_is_told_a_change_and_only_a_change() {
        let mut i = Info { title: "a".into(), folder: "f".into(), status: Status::Playing, position: 10.0, duration: 100.0, rate: 1.0, next: true, prev: false };
        // the first time: all of it
        assert_eq!(plan(None, &i, 0), Plan { text: true, status: true, buttons: true, timeline: true });
        let said = Said { info: i.clone(), at: 1000 };
        // the place moves on with the clock: the system works that out, nothing to say
        i.position = 12.0;
        assert!(!plan(Some(&said), &i, 3000).any());
        assert!(!plan(Some(&said), &i, 3500).any(), "half a second of drift is within what the system's own clock gives");
        // a seek, forwards or back
        i.position = 50.0;
        assert_eq!(plan(Some(&said), &i, 3000), Plan { timeline: true, ..Plan::default() });
        i.position = 2.0;
        assert_eq!(plan(Some(&said), &i, 3000), Plan { timeline: true, ..Plan::default() });
        // a pause: the state, and the place it stopped at
        i.position = 12.0;
        i.status = Status::Paused;
        assert_eq!(plan(Some(&said), &i, 3000), Plan { status: true, timeline: true, ..Plan::default() });
        // a pause that goes on does not count the clock: the place is where it was
        let paused = Said { info: Info { status: Status::Paused, position: 12.0, ..i.clone() }, at: 3000 };
        assert!(!plan(Some(&paused), &i, 60_000).any());
        // another file; the buttons that depend on the queue; the speed
        let mut j = Info { title: "b".into(), next: false, prev: true, rate: 2.0, position: 10.0, ..said.info.clone() };
        assert_eq!(plan(Some(&said), &j, 1000), Plan { text: true, buttons: true, timeline: true, status: false });
        j = Info { rate: 1.0, title: "a".into(), ..j };
        assert_eq!(plan(Some(&said), &j, 1000), Plan { buttons: true, ..Plan::default() });
        // closing: the tile is cleared and the keys are let go, with no timeline
        assert_eq!(plan(Some(&said), &Info::default(), 1000), Plan { text: true, status: true, buttons: true, timeline: false });
        // and nothing more is said while it stays closed
        let closed = Said { info: Info::default(), at: 1000 };
        assert!(!plan(Some(&closed), &Info::default(), 9000).any());
    }

    #[test]
    fn the_buttons_are_the_players_own_commands_and_play_and_pause_mean_what_they_say() {
        use SystemMediaTransportControlsButton as B;
        assert_eq!(button_cmd(B::Play, false), Some(Cmd::PlayPause));
        assert_eq!(button_cmd(B::Play, true), None, "already playing");
        assert_eq!(button_cmd(B::Pause, true), Some(Cmd::PlayPause));
        assert_eq!(button_cmd(B::Pause, false), None, "already paused");
        assert_eq!((button_cmd(B::Next, true), button_cmd(B::Previous, false)), (Some(Cmd::Next), Some(Cmd::Prev)));
        for other in [B::Stop, B::Record, B::FastForward, B::Rewind, B::ChannelUp, B::ChannelDown] {
            assert_eq!(button_cmd(other, true), None);
        }
    }

    /// The one test that reaches the system: the controls of a window that is never shown, told what a film's life tells them and let go
    /// at once. It answers whether the API works for a plain Win32 window with no package (PLAN S7); whether the keys then arrive is for
    /// the owner to press.
    #[test]
    fn the_controls_can_be_had_for_a_plain_window_and_told_a_films_whole_life_without_an_error() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_POPUP};
        // SAFETY: COM for this thread, as the window thread has it; a window of a system class that is never shown, destroyed below.
        let h = unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            CreateWindowExW(0, winrust_common::wide("STATIC").as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null())
        };
        assert!(!h.is_null(), "a window to ask for the controls of");
        let mut s = Smtc::new(h as isize, |_| {}).unwrap_or_else(|e| panic!("no transport controls for a plain window: {e}"));
        let mut p = started(&["C:\\Видео\\Фильмы\\a.mp4", "C:\\Видео\\Фильмы\\b.mp4"]);
        let mut at = 0;
        let mut tell = |p: &Player, s: &mut Smtc, ms: Ms| {
            at += ms;
            s.update(&Info::of(p), at).unwrap_or_else(|e| panic!("the system refused at {at} ms: {e}"));
        };
        tell(&p, &mut s, 0); // opening
        p.apply(Cmd::Event(Event::Opened { duration: 90.0 }), 0);
        tell(&p, &mut s, 100); // playing
        p.apply(Cmd::Event(Event::Position(5.0)), 10_000);
        tell(&p, &mut s, 5000); // the clock runs on by itself: nothing is said
        p.apply(Cmd::SeekTo { t: 60.0, exact: true }, 0);
        tell(&p, &mut s, 1000); // a jump
        p.apply(Cmd::PlayPause, 0);
        tell(&p, &mut s, 1000); // paused
        p.apply(Cmd::Next, 0);
        tell(&p, &mut s, 100); // the next file
        drop(s);
        // SAFETY: the window made above.
        unsafe { DestroyWindow(h) };
    }

    #[test]
    fn a_drag_on_the_flyouts_seek_bar_is_an_exact_seek() {
        assert_eq!(seek_cmd(754_000_000), Cmd::SeekTo { t: 75.4, exact: true });
        assert_eq!(seek_cmd(-5), Cmd::SeekTo { t: 0.0, exact: true });
        assert_eq!(span(75.4).Duration, 754_000_000);
        assert_eq!(span(-1.0).Duration, 0);
    }
}
