//! `topbar --selftest <dir> island`: the Dynamic Island's real windows on the stage, with made-up music: what catches the mouse,
//! that nothing takes the focus, how many frames each state paints and what they cost. `island-media` starts the listener of
//! the real players for a few seconds; it only reads, and says what it found without names.
use super::*;
use crate::island::{self, Spot};
use crate::now_playing;
use render::{demo_facts, demo_track};
use ui::island::{Facts, Island};

/// What this process has used of the processor, ms: counted in cycles (the system's own times come in steps of 15.6 ms), at the
/// rate a spin of 50 ms on this thread has.
fn cpu_ms() -> f64 {
    static RATE: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    let cycles = || {
        let mut n = 0u64;
        // SAFETY: a plain query into a local.
        unsafe { windows_sys::Win32::System::WindowsProgramming::QueryProcessCycleTime(windows_sys::Win32::System::Threading::GetCurrentProcess(), &mut n) };
        n as f64
    };
    let rate = RATE.get_or_init(|| {
        let (c, t) = (cycles(), std::time::Instant::now());
        while t.elapsed().as_millis() < 50 {}
        (cycles() - c) / 50.0
    });
    cycles() / rate
}

fn ok(good: bool) -> &'static str {
    if good { "ok" } else { "WRONG" }
}

/// Lets the island stand for `secs` s the way the bar's tick keeps it (the same facts every second); the frames it painted.
unsafe fn stand(st: &Stage, name: &str, secs: u32, f: &Facts) -> u32 {
    pump(900); // the change before it has ended
    let (cpu, (n, ..)) = (cpu_ms(), island::probe(|_, _| ()));
    for _ in 0..secs {
        island::probe(|i, t| i.set_facts(f.clone(), t));
        pump(1000);
    }
    let (cpu, (m, ..)) = (cpu_ms() - cpu, island::probe(|_, _| ()));
    let per = f64::from(secs);
    st.say(&format!("island {name:22} {:5.1} frames/s, {:5.2} ms of one core per second ({:.2} %), video {:.1} MB", f64::from(m - n) / per, cpu / per, cpu / per / 10.0, gfx::gpu_memory().map_or(0.0, |g| g.0)));
    m - n
}

pub(super) unsafe fn run(st: &Stage) {
    let fg = GetForegroundWindow();
    st.say(&format!("island: {}", if gfx::compose_windows() { "composed" } else { "layered" }));
    let spot = Spot { mon: (0, 0, W, H), inset: 0, scale: 1.0 };
    // the stage alone: what the pump itself costs
    let cpu = cpu_ms();
    pump(3000);
    st.say(&format!("island no island, the pump alone          {:5.2} ms of one core per second, video {:.1} MB", (cpu_ms() - cpu) / 3.0, gfx::gpu_memory().map_or(0.0, |g| g.0)));
    let f = demo_facts();
    if !island::open(spot, f.clone()) {
        return st.say("island: no window: WRONG");
    }
    let shot = |name: &str| st.png(&format!("live-island-{name}"), &capture());
    let n = stand(st, "clock at rest", 3, &f);
    st.say(&format!("island at rest paints nothing: {}", ok(n == 0)));
    shot("clock");
    let (_, paint, hit) = island::probe(|_, _| ());
    // the compact clock is 150 x 32 at (425, 8); its shadow and its corners belong to what is under it
    let hits = |pts: &[(i32, i32)], want: &[bool]| st.who(pts).iter().map(|&w| w == hit as isize).eq(want.iter().copied());
    st.say(&format!("island compact: only the pill catches the mouse: {}", ok(hits(&[(500, 24), (428, 24), (420, 24), (500, 44), (500, 3), (426, 9)], &[true, true, false, false, false, false]))));
    let ex = |h: HWND| GetWindowLongW(h, GWL_EXSTYLE) as u32;
    st.say(&format!("island windows are tool windows that never activate: {}", ok([paint, hit].iter().all(|&h| ex(h) & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) == WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE))));
    island::probe(|i, t| i.wants(t, |w| w.folded = true));
    pump(700);
    shot("line");
    st.say(&format!("island line: 12 px around it catch the mouse too: {}", ok(hits(&[(500, 11), (445, 11), (500, 24), (500, 30), (435, 11)], &[true, true, true, false, false]))));
    island::probe(|i, t| i.wants(t, |w| w.folded = false));
    let track = |n: usize, playing| island::play(Some(demo_track(n, playing, ui::anim::now_ms())));
    track(0, true);
    stand(st, "compact, playing", 3, &f);
    shot("compact");
    // another track opens it for 3 s
    track(1, true);
    pump(1000);
    let open = |_: ()| { let mut s = ui::island::Size::Line; island::probe(|i, _| s = i.size()); s == ui::island::Size::Open };
    let (a, _) = (open(()), pump(2600));
    st.say(&format!("island a new track opens it for 3 s: {}", ok(a && !open(()))));
    track(2, true);
    pump(3300);
    stand(st, "compact, long title", 3, &f);
    track(0, true);
    pump(3300);
    island::probe(|i, t| i.wants(t, |w| w.pin = true));
    stand(st, "open, playing", 3, &f);
    shot("open");
    st.say(&format!("island open: the corner and the shadow let clicks through: {}", ok(hits(&[(500, 80), (312, 10), (305, 80), (500, 170)], &[true, false, false, false]))));
    track(2, true);
    stand(st, "open, long title", 3, &f);
    let wts = |lock: bool| SendMessageW(hit, 0x02B1, if lock { 7 } else { 8 }, 0);
    wts(true);
    let n = stand(st, "session locked", 2, &f);
    wts(false);
    st.say(&format!("island locked paints nothing: {}", ok(n == 0)));
    track(2, false);
    let n = stand(st, "open, paused", 3, &f);
    st.say(&format!("island paused paints nothing: {}", ok(n == 0)));
    track(2, true);
    let gone = Facts { hidden: true, ..f.clone() };
    island::probe(|i, t| i.set_facts(gone.clone(), t));
    let n = stand(st, "full screen, playing", 3, &gone);
    st.say(&format!("island under a full-screen program: no frames, no windows: {}", ok(n <= 1 && IsWindowVisible(paint) == 0 && IsWindowVisible(hit) == 0)));
    island::probe(|i: &mut Island, t| i.set_facts(f.clone(), t));
    pump(700);
    // fifty times open and back: what must not grow
    let v0 = (render::memory().1, gfx::gpu_memory().map_or(0.0, |g| g.0));
    for k in 0..50 {
        island::probe(|i, t| i.wants(t, |w| w.pin = k % 2 == 0));
        pump(120);
    }
    let v1 = (render::memory().1, gfx::gpu_memory().map_or(0.0, |g| g.0));
    st.say(&format!("island 50 changes of size: private {:+.1} MB, video {:+.1} MB", v1.0 - v0.0, v1.1 - v0.1));
    island::close();
    st.say(&format!("island switched off: its windows are gone: {}; video {:.1} MB", ok(IsWindow(paint) == 0 && IsWindow(hit) == 0), gfx::gpu_memory().map_or(0.0, |g| g.0)));
    st.say(&format!("island the focus stayed where it was: {}", ok(GetForegroundWindow() == fg && fg != paint && fg != hit)));
}

static READ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

unsafe extern "system" fn count(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_APP + 30 {
        READ.fetch_add(1, Relaxed);
        return 0;
    }
    DefWindowProcW(h, m, w, l)
}

/// A silent player of our own, for a machine where nothing plays: one track with a cover, 60 s into 225.
unsafe fn player(hwnd: HWND, dir: &str) -> windows::core::Result<windows::Media::SystemMediaTransportControls> {
    use windows::Foundation::TimeSpan;
    use windows::Media::{MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls, SystemMediaTransportControlsTimelineProperties};
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference};
    let file = format!("{dir}\\cover.png");
    let _ = Gfx::new(1.0).map(|g| g.save_png(&file, 320, 200, &vec![0xff20_60c0; 320 * 200]));
    let interop: windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop = windows::core::factory::<SystemMediaTransportControls, _>()?;
    let s: SystemMediaTransportControls = interop.GetForWindow(whwnd(hwnd))?;
    s.SetIsEnabled(true)?;
    s.SetIsPlayEnabled(true)?;
    s.SetIsPauseEnabled(true)?;
    let d = s.DisplayUpdater()?;
    d.SetType(MediaPlaybackType::Music)?;
    d.MusicProperties()?.SetTitle(&"WinRust test".into())?;
    d.MusicProperties()?.SetArtist(&"Nobody".into())?;
    let mem = InMemoryRandomAccessStream::new()?;
    let w = DataWriter::CreateDataWriter(&mem)?;
    w.WriteBytes(&std::fs::read(&file).unwrap_or_default())?;
    w.StoreAsync()?.join()?;
    w.DetachStream()?;
    mem.Seek(0)?;
    d.SetThumbnail(&RandomAccessStreamReference::CreateFromStream(&mem)?)?;
    d.Update()?;
    s.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
    let t = SystemMediaTransportControlsTimelineProperties::new()?;
    t.SetEndTime(TimeSpan { Duration: 225 * 10_000_000 })?;
    t.SetMaxSeekTime(TimeSpan { Duration: 225 * 10_000_000 })?;
    t.SetPosition(TimeSpan { Duration: 60 * 10_000_000 })?;
    s.UpdateTimelineProperties(&t)?;
    Ok(s)
}

/// The listener against the machine's own players: reads only. Where nothing plays, against a silent one of our own too.
pub(super) unsafe fn media(st: &Stage) {
    let cls = wide("topbar_selftest_media");
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(count), hInstance: GetModuleHandleW(null()), lpszClassName: cls.as_ptr(), ..zeroed() });
    let w = CreateWindowExW(0, cls.as_ptr(), null(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), GetModuleHandleW(null()), null());
    now_playing::start(w as isize, WM_APP + 30);
    pump(2500);
    let cpu = cpu_ms();
    pump(5000);
    let say = |t: Option<ui::island::Track>| t.map_or("no session".to_string(), |t| format!("a session: playing {}, a title {}, a place {}, a cover {}", t.playing, !t.title.is_empty(), t.place.is_some(), t.cover.map_or(0, |c| c.side)));
    let what = say(now_playing::now());
    st.say(&format!("island-media: {} readings in 7.5 s; {what}; {:.2} ms of one core per second while it listens", READ.load(Relaxed), (cpu_ms() - cpu) / 5.0));
    if now_playing::now().is_none() {
        match player(st.stage, &st.out) {
            Ok(s) => {
                use windows::Media::MediaPlaybackStatus as P;
                pump(1500);
                let t = now_playing::now();
                let at = t.as_ref().and_then(|t| t.place).map_or(0, |p| p.at / 1000);
                st.say(&format!("island-media our own player: {}; at {at} s of 225: {}", say(t.clone()), ok(t.as_ref().is_some_and(|t| t.playing && t.title == "WinRust test" && t.artist == "Nobody" && t.cover.as_ref().is_some_and(|c| c.side == 200)) && (60..64).contains(&at))));
                let _ = s.SetPlaybackStatus(P::Paused);
                pump(700);
                st.say(&format!("island-media paused by the player: {}", ok(now_playing::now().is_some_and(|t| !t.playing && t.cover.is_some()))));
                let _ = s.DisplayUpdater().and_then(|d| d.MusicProperties()?.SetTitle(&"Another".into()).and_then(|()| d.Update()));
                let _ = s.SetPlaybackStatus(P::Playing);
                pump(700);
                st.say(&format!("island-media another track: {}", ok(now_playing::now().is_some_and(|t| t.playing && t.title == "Another"))));
                let _ = s.SetPlaybackStatus(P::Closed);
                let _ = s.SetIsEnabled(false);
                pump(1000);
                st.say(&format!("island-media the player closed: {}", ok(now_playing::now().is_none())));
            }
            Err(e) => st.say(&format!("island-media: no player of our own ({e})")),
        }
    }
    now_playing::stop();
    pump(300);
    let n = READ.load(Relaxed);
    now_playing::refresh();
    pump(500);
    st.say(&format!("island-media stopped: nothing more is read: {}", ok(READ.load(Relaxed) == n && now_playing::now().is_none())));
    DestroyWindow(w);
}
