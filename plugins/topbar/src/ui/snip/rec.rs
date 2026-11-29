//! The countdown disc and the recording overlay: the frame around the area, the pill with the time, the meter and Stop.
use super::*;

/// A delay or countdown: the number the disc shows, down by one each second until it is gone, and then the action happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Countdown(u32);

impl Countdown {
    #[must_use]
    pub const fn new(secs: u8) -> Self {
        Self(secs as u32)
    }

    /// The number on the disc.
    #[must_use]
    pub const fn shown(self) -> u32 {
        self.0
    }

    /// A second has passed; true once the count has run out.
    pub fn tick(&mut self) -> bool {
        self.0 = self.0.saturating_sub(1);
        self.0 == 0
    }
}

/// The countdown's disc (`shcount`): 120 DIPs, the number in 56 px; it pops in over .4 s from scale .8.
pub fn paint_count(c: &mut Canvas<'_>, size: f32, n: u32, since: u64, now: u64) {
    let t = prog(since, now, 400);
    let e = SPRING.ease(t);
    let k = 0.8 + 0.2 * e;
    let a = (t / 0.2).min(1.0);
    let r = Rect::new((size - 120.0) / 2.0, (size - 120.0) / 2.0, 120.0, 120.0);
    c.faded(a, |c| {
        c.transformed(r.cx(), r.cy(), k, 0.0, 0.0, |c| {
            c.fill(r, 60.0, Rgba::css(12, 13, 18, 0.7));
            c.text(&n.to_string(), r, Font::new(56.0, 600), Rgba::pure_white(1.0), Align::Center);
        });
    });
}

/// How the recording shows: the frame round the area, the floating control.
#[derive(Clone, Debug)]
pub struct RecView {
    pub time: String,
    /// Four bars of the microphone meter, 0..1; `None` without a microphone.
    pub meter: Option<[f32; 4]>,
    /// The Stop button is under the pointer (0..1) and pressed.
    pub hot: f32,
    pub down: bool,
    /// Milliseconds since the frame and the control came up, and (once stopping) since they started to go.
    pub since: u64,
    pub leaving: Option<u64>,
    pub window: bool,
    pub full: bool,
}

/// The frame of a recording (`recframe`): a ring just outside the area and four corner brackets. `area` is the recorded
/// rectangle in DIPs of the frame's canvas.
pub fn paint_rec_frame(c: &mut Canvas<'_>, area: Rect, v: &RecView, now: u64) {
    let (p, out) = (prog(v.since, now, 300), v.leaving.map_or(0.0, |at| EASE.ease(prog(at, now, 160))));
    let k = 1.02 - 0.02 * SPRING.ease(p);
    let op = SPRING.ease(p).min(1.0 - out);
    c.faded(op, |c| {
        c.transformed(area.cx(), area.cy(), k, 0.0, 0.0, |c| {
            let rad = if v.window { 16.0 } else { 2.0 };
            c.ring(area.inset(-2.0), rad, 2.0, RED);
            if !v.full {
                // corner brackets: 18 x 18 boxes at -4,-4 with 3 px borders on two sides
                let (x0, y0, x1, y1) = (area.x - 4.0, area.y - 4.0, area.x + area.w + 4.0, area.y + area.h + 4.0);
                for (cx, cy, sx, sy) in [(x0, y0, 1.0, 1.0), (x1, y0, -1.0, 1.0), (x1, y1, -1.0, -1.0), (x0, y1, 1.0, -1.0)] {
                    c.fill(Rect::new(cx.min(cx + 18.0 * sx), cy.min(cy + 3.0 * sy), 18.0, 3.0), 0.0, RED);
                    c.fill(Rect::new(cx.min(cx + 3.0 * sx), cy.min(cy + 18.0 * sy), 3.0, 18.0), 0.0, RED);
                }
            }
        });
    });
}

/// Where the parts of the recording control are, relative to its box (`ctl`, 44 high): the dot, the time, the meter, Stop.
#[must_use]
pub fn pill_layout(time_w: f32, stop_w: f32, mic: bool) -> (f32, Rect, Option<Rect>, Rect) {
    let dot = 14.0;
    let time = Rect::new(dot + 10.0 + 4.0 + 6.0, 0.0, time_w.max(44.0), 44.0);
    let mut x = time.x + time.w + 4.0;
    let meter = mic.then(|| {
        let r = Rect::new(x + 6.0, 14.0, 18.0, 16.0);
        x = r.x + r.w + 6.0 + 4.0;
        r
    });
    let sep = x + 4.0;
    let stop = Rect::new(sep + 1.0 + 4.0 + 4.0, 6.0, stop_w, 32.0);
    (stop.x + stop.w + 6.0, time, meter, stop)
}

const F_TIME: Font = Font::new(13.0, 600).tabular();

fn stop_label() -> &'static str {
    t!("Стоп", "Stop", ja: "停止", pt: "Parar", zh: "停止")
}

/// The widest the clock of the control can be while it reads `time` ("0:00" on the first minutes, "10:00" and "1:00:00" later): its digits, as zeros.
fn time_shape(time: &str) -> String {
    if time.len() < 4 { "0:00".into() } else { time.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect() }
}

/// The width of the control box (it is 44 high), whatever the language and whether the meter is there; `time` is the clock it shows.
pub fn pill_width(measure: &mut dyn FnMut(&str, Font) -> f32, mic: bool, time: &str) -> f32 {
    let (tw, sw) = (measure(&time_shape(time), F_TIME), 10.0 + 10.0 + 7.0 + measure(stop_label(), F_GO) + 12.0);
    pill_layout(tw, sw, mic).0
}

/// The floating control (`recpill`) with its top left corner at `origin` on the canvas.
pub fn paint_pill(c: &mut Canvas<'_>, origin: (f32, f32), v: &RecView, now: u64) {
    c.transformed(0.0, 0.0, 1.0, origin.0, origin.1, |c| pill(c, v, now));
}

/// The Stop button of a control whose top left corner is the origin.
pub fn stop_rect(measure: &mut dyn FnMut(&str, Font) -> f32, mic: bool, time: &str) -> Rect {
    let (tw, sw) = (measure(&time_shape(time), F_TIME), 10.0 + 10.0 + 7.0 + measure(stop_label(), F_GO) + 12.0);
    pill_layout(tw, sw, mic).3
}

fn pill(c: &mut Canvas<'_>, v: &RecView, now: u64) {
    let (p, out) = (SNAP.ease(prog(v.since, now, 320)), v.leaving.map_or(0.0, |at| EASE.ease(prog(at, now, 160))));
    let (tw, sw) = (c.measure(&time_shape(&v.time), F_TIME), 10.0 + 10.0 + 7.0 + c.measure(stop_label(), F_GO) + 12.0);
    let (width, time, meter, stop) = pill_layout(tw, sw, v.meter.is_some());
    let r = Rect::new(0.0, 0.0, width, 44.0);
    let k = (0.96 + 0.04 * p) * (1.0 - 0.04 * out);
    c.faded(p.min(1.0 - out), |c| {
        c.transformed(r.cx(), r.cy(), k, 0.0, -10.0 * (1.0 - p), |c| {
            Snip::glass(c, r, 22.0, Rgba::css(20, 21, 28, 0.92), (18.0, 44.0, 0.5));
            // `recPulse`: 1.3 s, opacity 1 -> .45 -> 1 and scale 1 -> .82 -> 1, ease-in-out
            let ph = (now.saturating_sub(v.since) % 1300) as f32 / 1300.0;
            let e = anim::CubicBezier::new(0.42, 0.0, 0.58, 1.0).ease(1.0 - (2.0 * ph - 1.0).abs());
            let d = 10.0 * (1.0 - 0.18 * e);
            c.fill(Rect::new(19.0 - d / 2.0, 22.0 - d / 2.0, d, d), d / 2.0, RED.fade(1.0 - 0.55 * e));
            c.text(&v.time, time, F_TIME, INK, Align::Start);
            if let (Some(m), Some(l)) = (meter, v.meter) {
                for (n, lv) in l.iter().enumerate() {
                    let bh = 4.0 + 10.0 * lv.clamp(0.0, 1.0);
                    c.fill(Rect::new(m.x + 5.0 * n as f32, m.cy() - bh / 2.0, 3.0, bh), 2.0, Rgba::hex(0x7fe0ad));
                }
            }
            c.fill(Rect::new(stop.x - 9.0, 12.0, 1.0, 20.0), 0.0, Rgba::white(0.1));
            let s = if v.down { 0.96 } else { 1.0 };
            c.transformed(stop.cx(), stop.cy(), s, 0.0, 0.0, |c| {
                c.fill(stop, 16.0, RED);
                if v.hot > 0.001 {
                    c.fill(stop, 16.0, Rgba::white(0.10 * v.hot));
                }
                c.fill(Rect::new(stop.x + 10.0, stop.cy() - 5.0, 10.0, 10.0), 2.5, Rgba::pure_white(1.0));
                c.text(stop_label(), Rect::new(stop.x + 27.0, stop.y, stop.w, stop.h), F_GO, Rgba::pure_white(1.0), Align::Start);
            });
        });
    });
}

/// The time of a recording as the control writes it: `0:24`, and `1:02:03` after an hour.
#[must_use]
pub fn clock_text(secs: u64) -> String {
    if secs >= 3600 { format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60) } else { format!("{}:{:02}", secs / 60, secs % 60) }
}

/// The bars of the microphone meter for a peak level: each follows the level with its own weight, so they do not move as one.
#[must_use]
pub fn meter_bars(level: f32, phase: f32) -> [f32; 4] {
    let l = level.clamp(0.0, 1.0).powf(0.6);
    let w = [0.8, 1.0, 0.9, 0.7];
    std::array::from_fn(|i| (l * w[i] * (0.75 + 0.25 * (phase * 6.0 + i as f32 * 1.7).sin())).clamp(0.0, 1.0))
}

/// Where the recording control stands: the top middle of the monitor, or under the recorded area when that touches the top
/// (`pillY` of the mockup). DIPs of the monitor; `h` is the monitor's height.
#[must_use]
pub fn pill_top(area: Rect, h: f32, full: bool) -> f32 {
    if area.y > 70.0 {
        16.0
    } else if !full && area.y + area.h < h - 120.0 {
        area.y + area.h + 14.0
    } else {
        16.0
    }
}
