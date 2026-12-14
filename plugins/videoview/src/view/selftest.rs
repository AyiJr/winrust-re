//! `videoview --selftest play <clip> [folder]`: the whole window with the real engine, driven the way a person would, with no window on the
//! desktop. The real `View` stands in a `Core` of the ui crate, drawn through its ordinary path (`Core::draw`, the same as `--render`),
//! and what the host would do is done by hand: the posts of the engine and the tick thread are delivered to `Core::message`, the
//! wake timer is a deadline, the keys are `Core::key`. The window the posts go to is a message-only one (`HWND_MESSAGE`): it has no
//! surface and is never on the desktop. Muted: a self-test makes no noise.
//!
//! The steps: open the clip (it plays at once), play for a while, pause, seek by a digit key, change the speed, play to the end,
//! start over, let the controls hide and bring them back with the pointer. A picture of the whole window is written at each, and a
//! report. The same steps run as a test on the clip of `engine::mf::synth`, which also knows what colour each second is.
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, DispatchMessageW, HWND_MESSAGE, MSG, PM_REMOVE, PeekMessageW, TranslateMessage};
use winrust_common::wide;
use winrust_ui::anim;
use winrust_ui::core::{App, Core, HostReq};
use winrust_ui::frame::{Cursor, Cx, Frame, Mods};
use winrust_ui::gfx::{Canvas, Gfx, Surface};

use super::View;
use crate::types::{AbLoop, Cmd, Secs, Stand};

/// The window of the self-test, in DIPs: the plan's normal size.
const SIZE: (f32, f32) = crate::look::window::SIZE;

// virtual keys
const SPACE: u32 = 0x20;
const END: u32 = 0x23;
const KEY_7: u32 = 0x37;
const OEM_6: u32 = 0xDD;
const KEY_S: u32 = 0x53;

/// Where a picture of the clip is sampled in the window: on the picture, clear of the controls, the top overlay and the HUD.
const PROBE: (u32, u32) = (200, 300);

/// The `View` as an `App` a test can still look into.
struct Shell(Rc<RefCell<View>>);

impl App for Shell {
    fn title(&self) -> String {
        self.0.borrow().title()
    }
    fn min_size(&self) -> (f32, f32) {
        self.0.borrow().min_size()
    }
    fn caption_height(&self) -> f32 {
        self.0.borrow().caption_height()
    }
    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        self.0.borrow_mut().draw(c, f);
    }
    fn key(&mut self, vk: u32, mods: Mods, cx: &mut Cx) -> bool {
        self.0.borrow_mut().key(vk, mods, cx)
    }
    fn command(&mut self, tag: u32, choice: usize, cx: &mut Cx) {
        self.0.borrow_mut().command(tag, choice, cx);
    }
    fn message(&mut self, msg: u32, wp: usize, lp: isize, cx: &mut Cx) {
        self.0.borrow_mut().message(msg, wp, lp, cx);
    }
    fn wake(&mut self, cx: &mut Cx) {
        self.0.borrow_mut().wake(cx);
    }
    fn pointer(&mut self, at: Option<(f32, f32)>, cx: &mut Cx) {
        self.0.borrow_mut().pointer(at, cx);
    }
    fn close(&mut self, cx: &mut Cx) -> bool {
        self.0.borrow_mut().close(cx)
    }
    fn start(&mut self, hwnd: isize) {
        self.0.borrow_mut().start(hwnd);
    }
}

/// What the self-test says, printed as it goes and kept for the report file.
pub(crate) struct Report {
    pub text: String,
    /// Checks that failed.
    pub wrong: u32,
}

impl Report {
    fn new() -> Self {
        Self { text: String::new(), wrong: 0 }
    }

    fn say(&mut self, line: impl AsRef<str>) {
        println!("{}", line.as_ref());
        self.text.push_str(line.as_ref());
        self.text.push_str("\r\n");
    }

    fn check(&mut self, ok: bool, what: impl AsRef<str>) {
        self.say(format!("{} {}", if ok { "ok   " } else { "WRONG" }, what.as_ref()));
        self.wrong += u32::from(!ok);
    }
}

/// The window, driven by hand.
pub(crate) struct Drive {
    pub view: Rc<RefCell<View>>,
    pub core: Core,
    gfx: Gfx,
    surf: Surface,
    hwnd: isize,
    wake: Option<u64>,
    drawn_at: Instant,
    /// What the host was asked for: the titles and the stands, in order.
    pub titles: Vec<String>,
    pub stands: Vec<crate::types::Stand>,
    /// The pictures of the window go here when it is set.
    dir: Option<PathBuf>,
    /// Where "save frame" writes: a folder of the self-test's own, never the user's Screenshots.
    pub(crate) frames: PathBuf,
    started: Instant,
}

fn now() -> u64 {
    anim::now_ms()
}

impl Drive {
    /// The window with `clip` to open as soon as it is there. `Err`: this machine cannot draw.
    pub(crate) fn new(clip: &Path, dir: Option<PathBuf>) -> Result<Drive, String> {
        // SAFETY: COM for WIC and the engine's callbacks on this thread, as the program's own window thread has it.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let gfx = Gfx::new(1.0).map_err(|e| format!("no Direct2D here: {e}"))?;
        // SAFETY: a window of a system class under HWND_MESSAGE: never shown, never on the desktop; destroyed with the drive.
        let hwnd = unsafe { CreateWindowExW(0, wide("STATIC").as_ptr(), wide("videoview self-test").as_ptr(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null()) } as isize;
        if hwnd == 0 {
            return Err("no message window".into());
        }
        let frames = dir.as_ref().map_or_else(|| std::env::temp_dir().join(format!("winrust-vv-frames-{}", std::process::id())), |d| d.join("frames"));
        let mut view = View::new();
        view.frames_to(frames.clone());
        view.boot(vec![clip.to_path_buf()]);
        let view = Rc::new(RefCell::new(view));
        let mut core = Core::new(Box::new(Shell(view.clone())), SIZE, 1.0, now());
        core.hwnd = hwnd;
        core.app.start(hwnd);
        let mut d = Drive { view, core, gfx, surf: Surface::new(), hwnd, wake: None, drawn_at: Instant::now(), titles: Vec::new(), stands: Vec::new(), dir, frames, started: Instant::now() };
        d.draw();
        Ok(d)
    }

    /// One frame of the window, as the host draws it; its pixels.
    pub(crate) fn draw(&mut self) -> &[u32] {
        let (w, h) = (SIZE.0 as i32, SIZE.1 as i32);
        let (core, t) = (&mut self.core, now());
        let _ = self.gfx.paint(&mut self.surf, w, h, |c| core.draw(c, t));
        self.drawn_at = Instant::now();
        self.surf.pixels()
    }

    /// What the host does for what the core asked of it.
    fn host(&mut self) {
        for r in self.core.take_host() {
            match r {
                HostReq::Wake(ms) => self.wake = Some(now() + u64::from(ms)),
                HostReq::Title(t) => self.titles.push(t),
                HostReq::Stand(s) => self.stands.push(match s {
                    winrust_ui::frame::Stand::Normal => Stand::Normal,
                    winrust_ui::frame::Stand::Full => Stand::Full,
                    winrust_ui::frame::Stand::Float { .. } => Stand::Mini,
                }),
                HostReq::Clipboard(_) | HostReq::Close => {}
            }
        }
    }

    /// Delivers what is posted to this thread for `ms`: the engine's, the tick thread's and the probe's messages to the core (the
    /// app's range, as the window's procedure does), the wake timer when it is due, the rest to the system; and draws the window about
    /// every 16 ms if `draw`, as the host does when asked for a frame.
    pub(crate) fn pump(&mut self, ms: u64, draw: bool) {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            // SAFETY: the usual loop of this thread's windows.
            unsafe {
                let mut m: MSG = std::mem::zeroed();
                while PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    if m.hwnd as isize == self.hwnd && (0x8001..=0x8063).contains(&m.message) {
                        self.core.message(m.message, m.wParam, m.lParam, now());
                        self.host();
                    } else {
                        TranslateMessage(&m);
                        DispatchMessageW(&m);
                    }
                }
            }
            if self.wake.is_some_and(|w| now() >= w) {
                self.wake = None;
                self.core.wake(now());
                self.host();
            }
            if draw && self.drawn_at.elapsed() >= Duration::from_millis(16) {
                self.draw();
            }
            if Instant::now() >= end {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Pumps (drawing) until `done` or `ms` have passed.
    pub(crate) fn until(&mut self, ms: u64, mut done: impl FnMut(&View) -> bool) -> bool {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            self.pump(5, true);
            if done(&self.view.borrow()) {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
        }
    }

    pub(crate) fn key(&mut self, vk: u32) {
        self.core.key(vk, Mods::default(), false, now());
        self.host();
    }

    pub(crate) fn pointer(&mut self, x: f32, y: f32) {
        self.core.pointer_move(x, y, now());
        self.host();
    }

    /// The window after `settle` ms of frames (the controls glide, the HUD comes in, the engine gives its frames), as a picture in the
    /// folder when there is one; the window's pixels.
    pub(crate) fn shot(&mut self, name: &str, settle: u64) -> Vec<u32> {
        self.pump(settle, true);
        let px = self.draw().to_vec();
        if let Some(dir) = &self.dir {
            let _ = self.gfx.save_png(&dir.join(format!("{name}.png")).to_string_lossy(), SIZE.0 as u32, SIZE.1 as u32, &px);
        }
        px
    }

    /// The colour of the window at `(x, y)`, r, g, b.
    pub(crate) fn colour(px: &[u32], x: u32, y: u32) -> [u8; 3] {
        let v = px[(y * SIZE.0 as u32 + x) as usize];
        [(v >> 16) as u8, (v >> 8) as u8, v as u8]
    }

    fn t(&self) -> Secs {
        self.view.borrow().player.t
    }
}

impl Drop for Drive {
    fn drop(&mut self) {
        // the core's own close: the position is kept, the engine lets go, the tick thread stops
        let _ = self.core.may_close(now());
        // SAFETY: our own window.
        unsafe { DestroyWindow(self.hwnd as _) };
    }
}

/// The steps. `colour_at` says what colour the clip is at a second of its time, for a clip whose colours are known (the test's);
/// the pictures are taken either way. `Err`: this machine cannot play the clip (the reason): not a failure of the player.
pub(crate) fn sequence(d: &mut Drive, rep: &mut Report, colour_at: Option<&dyn Fn(Secs) -> [u8; 3]>) -> Result<(), String> {
    let alike = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(&x, y)| x.abs_diff(y) <= 28);
    // a frame of the clip on the window, as the colour of the second it is at (not close to a change of second: the frame shown and
    // the position read a moment apart may be on either side of it)
    let on_picture = |rep: &mut Report, d: &Drive, px: &[u32], what: &str| {
        let t = d.t();
        let Some(colour_at) = colour_at else { return };
        if (t.fract() < 0.12) || (t.fract() > 0.88) {
            rep.say(format!("     {what}: at {t:.2} s, too near a change of colour to tell"));
            return;
        }
        let got = Drive::colour(px, PROBE.0, PROBE.1);
        rep.check(alike(got, colour_at(t)), format!("{what}: the picture at {t:.2} s is {got:?}, the clip is {:?} there", colour_at(t)));
    };

    // 1. open: the clip plays at once; the engine, the probe and the first frame come
    let opened = d.until(20_000, |v| v.player.error.is_some() || (v.player.opened && v.player.media.is_some() && v.live.cur.is_some()));
    if let Some(e) = d.view.borrow().player.error.clone() {
        return Err(format!("the clip does not play here: {:?} {} ({})", e.kind, e.codec, e.detail));
    }
    rep.check(opened, format!("1. the clip opens and shows a frame, {} ms after the start", d.started.elapsed().as_millis()));
    {
        let v = d.view.borrow();
        let m = v.player.media.as_ref();
        rep.say(format!(
            "     {}: {:.2} s, {}, engine {}",
            m.map_or("?", |m| m.name.as_str()),
            v.player.duration,
            m.and_then(|m| m.video.as_ref()).map_or("no picture".to_owned(), |v| format!("{}x{} {} {:.1} fps", v.width, v.height, v.codec, v.fps)),
            if v.live.engine.is_some() { "made" } else { "none" }
        ));
        rep.check(v.player.duration > 0.0 && v.player.playing && !v.player.ended, "   the model has the duration and plays");
        rep.check(v.title().contains(m.map_or("?", |m| m.name.as_str())), format!("   the window's title follows the file: \"{}\"", v.title()));
    }
    rep.check(d.titles.last().is_some_and(|t| t.contains(".mp4") || !t.is_empty()), format!("   and the host was told: {:?}", d.titles.last()));
    let px = d.shot("1-opened", 450);
    on_picture(rep, d, &px, "   ");

    // 2. play: the position moves at the speed of the clock, and frames come
    let (t0, f0) = (d.t(), d.view.borrow().live.frames);
    let from = Instant::now();
    d.pump(700, true);
    let (t1, f1) = (d.t(), d.view.borrow().live.frames);
    let secs = from.elapsed().as_secs_f64();
    rep.check((t1 - t0 - secs).abs() < 0.35 && t1 > t0, format!("2. playing: {:.2} s of the clip in {secs:.2} s of the clock", t1 - t0));
    rep.check(f1 - f0 >= 5, format!("   {} frames came, {} ticks answered in all", f1 - f0, d.view.borrow().live.ticks));
    rep.check(d.view.borrow().art.glow.is_some(), "   the ambient glow was made from the picture");
    let px = d.shot("2-playing", 100);
    on_picture(rep, d, &px, "   ");

    // 3. pause: the position stays
    d.key(SPACE);
    d.pump(300, true);
    let (p0, engine0) = (d.t(), d.view.borrow().live.engine.as_ref().map(|e| e.position()));
    d.pump(600, true);
    let p1 = d.t();
    rep.check(!d.view.borrow().player.playing && (p1 - p0).abs() < 0.05, format!("3. paused: the position stays at {p0:.2} s ({p1:.2} s 600 ms later), the engine at {engine0:?}"));
    let px = d.shot("3-paused", 450);
    on_picture(rep, d, &px, "   ");

    // 4. seek: the 7 key goes to seven tenths of the clip; the frame there comes while paused
    let (duration, before) = (d.view.borrow().player.duration, d.view.borrow().live.frames);
    d.key(KEY_7);
    let want = 0.7 * duration;
    let landed = d.until(5_000, |v| (v.player.t - want).abs() < 0.15 && v.live.frames > before);
    rep.check(landed, format!("4. seek to seven tenths: {want:.2} s wanted, the model is at {:.2} s and a frame came", d.t()));
    let px = d.shot("4-seek", 450);
    on_picture(rep, d, &px, "   ");

    // 4b. save frame: S flashes the picture and writes a PNG of the frame at the video's own size into the self-test's folder; the toast
    // says where it went and its button reveals that file (not pressed here: it would start the file manager)
    d.key(KEY_S);
    rep.check(d.view.borrow().player.flashing(now()), "4b. S: the picture flashes");
    let revealed = |v: &View| match v.player.toast(now()).and_then(|t| t.action.as_ref()).map(|a| &*a.then) {
        Some(Cmd::Reveal(p)) => Some(p.clone()),
        _ => None,
    };
    d.until(10_000, |v| revealed(v).is_some());
    let saved = revealed(&d.view.borrow());
    let png = saved.as_ref().and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
    let size = png.get(16..24).map(|b| (u32::from_be_bytes(b[..4].try_into().unwrap()), u32::from_be_bytes(b[4..].try_into().unwrap())));
    let video = d.view.borrow().player.media.as_ref().and_then(|m| m.video.as_ref().map(|v| (v.width, v.height)));
    rep.check(
        saved.as_ref().is_some_and(|p| p.starts_with(&d.frames)) && png.starts_with(b"\x89PNG\r\n\x1a\n") && size.is_some() && size == video,
        format!("   the frame is a PNG of {size:?} (the video is {video:?}) at {saved:?}"),
    );

    // 5. speed: ] is the next speed up; the clip then plays faster than the clock
    d.key(OEM_6);
    let speed = d.view.borrow().player.speed;
    rep.check((speed - 1.25).abs() < 1e-6, format!("5. the next speed up: {speed}x"));
    let px = d.shot("5-speed", 250);
    rep.check(d.view.borrow().player.hud(now()).is_some_and(|h| h.text.contains("1,25") || h.text.contains("1.25")), "   and the HUD says so");
    let _ = px;
    let at = d.t();
    d.key(SPACE);
    let from = Instant::now();
    d.pump(800, true);
    let (moved, secs) = (d.t() - at, from.elapsed().as_secs_f64());
    rep.check(d.view.borrow().player.playing && moved > 0.7 * 1.25 * secs - 0.15 && moved < 1.25 * secs * 1.4 + 0.15, format!("   plays at {speed}x: {moved:.2} s of the clip in {secs:.2} s of the clock"));
    rep.check(d.view.borrow().live.engine.is_some() && d.view.borrow().player.rate.1 >= 2.0, format!("   the engine's range {:?}", d.view.borrow().player.rate));

    // 6. to the end: End goes to one second before it, and the clip ends
    d.key(END);
    let ended = d.until(10_000, |v| v.player.ended);
    let (t, playing) = {
        let v = d.view.borrow();
        (v.player.t, v.player.playing)
    };
    rep.check(ended && !playing && (t - duration).abs() < 0.01, format!("6. the end: ended={ended}, the model at {t:.2} s of {duration:.2} s, stopped"));
    let px = d.shot("6-ended", 600);
    let _ = px;

    // 7. over again: Space at the end starts the clip from its beginning
    d.key(SPACE);
    let again = d.until(5_000, |v| v.player.playing && !v.player.ended && v.player.t < 1.0);
    rep.check(again, format!("7. Space at the end starts over: the model at {:.2} s", d.t()));

    // 7b. A-B: a loop of about half a second near the start (set in the model, as A then B would); the clip passes B, goes back to A
    // and plays on, not ended
    let (a, b) = (0.2, d.t().max(0.2) + 0.6);
    d.view.borrow_mut().player.ab = Some(AbLoop { a, b: Some(b) });
    // the model never shows a position past B (it seeks to A as it reads it), so the wrap is a fall from the highest position seen
    let mut top: Secs = 0.0;
    let wrapped = d.until(5_000, |v| {
        top = top.max(v.player.t);
        top > b - 0.25 && v.player.t < top - 0.3
    });
    {
        let v = d.view.borrow();
        rep.check(wrapped && v.player.playing && !v.player.ended, format!("7b. A-B from {a:.1} s to {b:.1} s: wrapped={wrapped}, the model at {:.2} s and still playing", v.player.t));
    }
    d.view.borrow_mut().player.ab = None;

    // 8. the controls hide while it plays and the pointer brings them back
    d.pointer(500.0, 300.0);
    d.pump(2_900, true);
    let (shown, hidden_cursor) = (d.view.borrow().player.controls_visible(now()), d.core.cursor() == Cursor::Hidden);
    rep.check(!shown && hidden_cursor, format!("8. the pointer rests: the controls are gone ({}) and so is the cursor ({hidden_cursor})", !shown));
    let px = d.shot("8-hidden", 100);
    on_picture(rep, d, &px, "   ");
    d.pointer(560.0, 300.0);
    let (shown, hidden_cursor) = (d.view.borrow().player.controls_visible(now()), d.core.cursor() == Cursor::Hidden);
    rep.check(shown && !hidden_cursor, "   the pointer moves: the controls and the cursor are back");
    let px = d.shot("9-back", 450);
    let _ = px;
    let (frames, ticks) = (d.view.borrow().live.frames, d.view.borrow().live.ticks);
    rep.say(format!("     {frames} frames and {ticks} ticks in {:.1} s", d.started.elapsed().as_secs_f64()));
    Ok(())
}

/// `videoview --selftest play <clip> [folder]`. 0 when nothing went wrong.
pub fn run(args: &[String]) -> i32 {
    let Some(clip) = args.first() else {
        eprintln!("videoview --selftest play <clip> [folder for the pictures]");
        return 2;
    };
    let dir = args.get(1).map_or_else(|| std::env::temp_dir().join("videoview-selftest"), PathBuf::from);
    let _ = std::fs::create_dir_all(&dir);
    let mut rep = Report::new();
    rep.say(format!("clip {}  pictures and report in {}", clip, dir.display()));
    rep.say("the window is a message-only one (never shown); the pictures are of the core's own draw, 1040 x 585");
    let code = match Drive::new(Path::new(clip), Some(dir.clone())) {
        Err(e) => {
            rep.say(format!("FAIL {e}"));
            1
        }
        Ok(mut d) => match sequence(&mut d, &mut rep, None) {
            Err(e) => {
                rep.say(format!("FAIL {e}"));
                1
            }
            Ok(()) => {
                rep.say(if rep.wrong == 0 { "play self-test: all good".to_owned() } else { format!("play self-test: {} things wrong", rep.wrong) });
                i32::from(rep.wrong != 0)
            }
        },
    };
    let _ = std::fs::write(dir.join("play-report.txt"), &rep.text);
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::mf::synth;

    /// The window plays the clip of the engine's tests through every step: its frames are on the screen with the right colours at the
    /// right positions, and the model follows. Skipped where there is no encoder to make the clip, or no engine to play it.
    #[test]
    fn the_window_plays_the_synthesised_clip_from_the_first_frame_to_the_end() {
        let Some(clip) = synth::make(false) else {
            eprintln!("skipped: this machine has no H.264 encoder");
            return;
        };
        let dir = std::env::var_os("VIDEOVIEW_PLAY_PICTURES").map(PathBuf::from);
        if let Some(d) = &dir {
            let _ = std::fs::create_dir_all(d);
        }
        let keep = dir.is_some();
        let Ok(mut d) = Drive::new(&clip.path, dir) else {
            eprintln!("skipped: no Direct2D here");
            return;
        };
        let mut rep = Report::new();
        let colours = |t: Secs| synth::colour_of((t * f64::from(synth::FPS)) as u32);
        let played = sequence(&mut d, &mut rep, Some(&colours));
        if !keep {
            let _ = std::fs::remove_dir_all(&d.frames);
        }
        if let Err(why) = played {
            eprintln!("skipped: {why}");
            return;
        }
        assert_eq!(rep.wrong, 0, "{}", rep.text);
        let v = d.view.borrow();
        assert!((v.player.duration - 4.0).abs() < 0.1 && (v.player.speed - 1.25).abs() < 1e-6, "{}", rep.text);
        assert!(v.live.frames > 20, "frames came: {}", v.live.frames);
    }
}
