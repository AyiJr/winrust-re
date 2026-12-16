//! The Dynamic Island: a small always-on-top pill at the top centre of the primary screen with the clock, the music and the
//! battery. This is the windowless core: which size it has when, the geometry of its two shapes, its motion and its painting.
//! The windows, the timers and the data are in `crate::island`.
//!
//! Everything is in DIPs of a window of a fixed size ([`WIN`]) whose top edge is the top of the screen (or the lower edge of a
//! bar that stands there) and whose middle is the island's; the island grows and shrinks inside it.

use std::sync::Arc;

use winrust_common::style::{self, Anim, pal};

mod paint;
use paint::{COMPACT_ROOM, TITLE, button, compact_text, title_room};

use super::anim::{self, CubicBezier, EASE, SPRING, Transition};
use super::gfx::{Align, Canvas, Font, Gfx, Picture, Rect, Rgba, Sample, Surface, Xf};

/// The curve of everything that changes its size or place (`cubic-bezier(.32,.72,0,1)`).
const GLIDE: CubicBezier = CubicBezier::new(0.32, 0.72, 0.0, 1.0);
const EASE_IN_OUT: CubicBezier = CubicBezier::new(0.42, 0.0, 0.58, 1.0);

/// The painted window: the widest island with room for its shadow (`0 10px 28px`) beside and under it.
pub const WIN: (f32, f32) = (380.0 + 2.0 * 44.0, 152.0 + 58.0);
/// The gap between the edge and the floating shape.
const GAP: f32 = 8.0;
/// What the notch has more: it is that much taller, and its contents stand that much lower.
const NOTCH: f32 = 4.0;
/// The line's margins that still catch the mouse: 6 px are hard to hit.
const LINE_PAD: f32 = 12.0;
/// The line beside a maximized window: its distance from the edge, and the margin under it that catches the mouse.
const MAX_LINE_TOP: f32 = 3.0;
const MAX_LINE_UNDER: f32 = 4.0;
/// How long the pointer rests on it before it opens (on the line beside a maximized window, a little longer), ms; moving more
/// than 3 px starts the wait again.
pub const DWELL_MS: u32 = 360;
pub const DWELL_LINE_MS: u32 = 420;

/// How long the pointer is away before the island closes, and how long a new track keeps it open, ms.
pub const LEAVE_MS: u32 = 220;
pub const PEEK_MS: u32 = 3000;
/// The pauses between frames while only the equalizer moves, and while a long title runs too (30 frames a second at most).
const EQ_MS: u32 = 50;
const RUN_MS: u32 = 33;
/// A long title rests this long before it starts to run, and the gap between its end and its next start.
const RUN_DELAY: u64 = 1600;
const RUN_GAP: f32 = 40.0;

// ---------------------------------------------------------------------------------------------------------------------
// the rules

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Line,
    Compact,
    Open,
}

/// What the pointer and the last track asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Want {
    pub hover: bool,
    /// Clicked open: it stays until the next click.
    pub pin: bool,
    /// A new track opened it for a moment.
    pub peek: bool,
    /// Right-clicked down to the line, until the next click.
    pub folded: bool,
}

/// `thin`: the setting "Fold to a thin line"; `music`: there is something to play (paused counts).
pub fn size_of(want: Want, thin: bool, music: bool) -> Size {
    if want.hover || want.pin || want.peek {
        Size::Open
    } else if want.folded || (thin && !music) {
        Size::Line
    } else {
        Size::Compact
    }
}

/// The island at rest: its box, how far it is from the window's top, its corners, and how much lower its contents stand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Form {
    pub w: f32,
    pub h: f32,
    pub top: f32,
    pub r: f32,
    pub pt: f32,
}

const NOWHERE: Form = Form { w: 0.0, h: 0.0, top: 0.0, r: 0.0, pt: 0.0 };

pub fn form(size: Size, music: bool, notch: bool) -> Form {
    let (w, h) = match (size, music) {
        (Size::Line, _) => (96.0, 6.0),
        (Size::Compact, false) => (150.0, 32.0),
        (Size::Compact, true) => (230.0, 32.0),
        (Size::Open, false) => (300.0, 84.0),
        (Size::Open, true) => (380.0, 148.0),
    };
    let pt = if notch { NOTCH } else { 0.0 };
    Form { w, h: h + pt, top: if notch { 0.0 } else { GAP }, r: f32::min(h, if notch { 52.0 } else { 76.0 }) / 2.0, pt }
}

/// What catches the mouse, in the painted window: the island itself, and around the thin line a margin.
pub fn hit_box(size: Size, music: bool, notch: bool) -> Rect {
    let f = form(size, music, notch);
    let (side, under) = if size == Size::Line { (LINE_PAD, LINE_PAD) } else { (0.0, 0.0) };
    Rect::new(WIN.0 / 2.0 - f.w / 2.0 - side, f.top, f.w + 2.0 * side, f.h + under)
}

/// One pass of a long text of `chars` characters, ms: the compact title and artist, or the open view's title.
fn run_ms(chars: usize, open: bool) -> f32 {
    ((chars as f32 * if open { 0.2 } else { 0.19 } + 3.0).round()) * 1000.0
}

/// How far a text `span` wide (with the gap) has run, `ran` ms after it appeared.
fn run_at(ran: u64, dur: f32, span: f32) -> f32 {
    ran.saturating_sub(RUN_DELAY) as f32 / dur % 1.0 * span
}

/// The height (0..1) of the equalizer's bar `i`: `.25 → 1 → .25` in .9 s, every bar at its own place in it.
fn eq_bar(i: usize, ms: u64) -> f32 {
    let p = ((ms + [0, 350, 600, 150][i]) % 900) as f32 / 900.0;
    let k = if p < 0.5 { EASE_IN_OUT.ease(2.0 * p) } else { 1.0 - EASE_IN_OUT.ease(2.0 * p - 1.0) };
    anim::lerp(0.25, 1.0, k)
}

/// `1:24`, `1:02:03`.
fn clock(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

// ---------------------------------------------------------------------------------------------------------------------
// the data

/// What the machine says: everything but the music.
#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    pub time: String,
    pub date: String,
    /// Percent and whether it is charging; none on a desktop PC.
    pub battery: Option<(u8, bool)>,
    /// Percent and whether it is muted: shown where the battery would be.
    pub volume: Option<(u8, bool)>,
    /// The next reminder: when, and what.
    pub reminder: Option<(String, String)>,
    pub notch: bool,
    pub thin: bool,
    /// Faded out: a full-screen program has the screen.
    pub hidden: bool,
    /// The motion setting, off when Windows' own animations are.
    pub motion: Anim,
    /// The bar's opacity, percent.
    pub opacity: u8,
    /// "Stay open while music plays": a playing track keeps it open as a click would.
    pub keep: bool,
    /// A window is maximized on its monitor and the settings say "Line" for that: it rests as the line, 3 px from the top.
    pub max_line: bool,
}

/// A cover: a square of `side` premultiplied BGRA pixels.
#[derive(PartialEq)]
pub struct Cover {
    pub side: u32,
    pub px: Vec<u32>,
}

/// Where the track is: `at` ms of `len` when the clock ([`anim::now_ms`]) said `stamp`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub at: i64,
    pub len: i64,
    pub stamp: u64,
}

#[derive(Clone, Default)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// None when the player does not say (a live stream).
    pub place: Option<Place>,
    pub cover: Option<Arc<Cover>>,
}

impl Track {
    pub(crate) fn at(&self, now: u64) -> Option<(i64, i64)> {
        let p = self.place?;
        let ran = if self.playing { now.saturating_sub(p.stamp) as i64 } else { 0 };
        Some(((p.at + ran).clamp(0, p.len), p.len))
    }

    fn title(&self) -> &str {
        if self.title.is_empty() { t!("Без названия", "Untitled", ja: "無題", pt: "Sem título", zh: "无标题") } else { &self.title }
    }

    fn artist(&self) -> &str {
        if self.artist.is_empty() { t!("Неизвестный исполнитель", "Unknown artist", ja: "不明なアーティスト", pt: "Artista desconhecido", zh: "未知艺术家") } else { &self.artist }
    }
}

/// What the pointer can be over in the open view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Prev,
    Play,
    Next,
    Pin,
    Volume,
}

impl Zone {
    /// The three buttons: the number [`crate::quick::media`] knows them by.
    pub fn button(self) -> Option<u8> {
        [Zone::Prev, Zone::Play, Zone::Next].iter().position(|&z| z == self).map(|i| i as u8)
    }
}

/// When the next frame is due.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    /// Nothing moves.
    Rest,
    /// After so many ms: the equalizer, a long title.
    Every(u32),
    /// On the next tick of the screen: the island itself changes.
    Screen,
}

// ---------------------------------------------------------------------------------------------------------------------
// the island

/// One of the four contents: its opacity, its scale (0..1: .94 to 1), and the opacity and rise of its four parts.
#[derive(Clone, Copy)]
struct Layer {
    op: Transition,
    grow: Transition,
    part: [(Transition, Transition); 4],
}

const C_CLOCK: usize = 0;
const C_MUSIC: usize = 1;
const X_CLOCK: usize = 2;
const X_MUSIC: usize = 3;

struct Pics {
    cover: Arc<Cover>,
    scale: f32,
    small: Picture,
    big: Picture,
    /// The cover, blurred, for the light behind the open view.
    glow: Picture,
}

/// What a frame showed that does not move by itself: the next one is painted only if this changed.
#[derive(PartialEq)]
struct Shown {
    facts: Facts,
    sec: Option<i64>,
    look: (usize, bool),
}

pub struct Island {
    facts: Facts,
    track: Track,
    /// There is a session; without one `track` is the last there was, for the frames that fade it out.
    music: bool,
    pub want: Want,
    w: Transition,
    h: Transition,
    r: Transition,
    /// The sizes it goes between, and how far it is from the first to the second: its shadow is made of theirs.
    ends: (Form, Form),
    way: Transition,
    /// How far the box has the accent's colour (the line while music plays).
    tint: Transition,
    vis: Transition,
    press: Transition,
    layer: [Layer; 4],
    /// When the track changed.
    swap: Option<u64>,
    /// The clock of the long titles: how long they ran before the last pause, and since when they run again.
    ran: (u64, Option<u64>),
    /// What the shown progress is ahead of the real one after a jump (0..1), on its way to 0.
    jump: Transition,
    hot: Option<Zone>,
    /// The left button is down, on this one of the three buttons.
    down: Option<Option<u8>>,
    glow: [Transition; 3],
    push: [Transition; 3],
    pics: Option<Pics>,
    surf: Surface,
    shown: Option<Shown>,
    dirty: bool,
}

impl Island {
    pub fn new(facts: Facts, now: u64) -> Self {
        let still = Transition::new(0.0);
        let layer = Layer { op: still, grow: still, part: [(still, still); 4] };
        let mut s = Self {
            facts,
            track: Track::default(),
            music: false,
            want: Want::default(),
            w: still,
            h: still,
            r: still,
            ends: (NOWHERE, NOWHERE),
            way: Transition::new(1.0),
            tint: still,
            vis: still,
            press: still,
            layer: [layer; 4],
            swap: None,
            ran: (0, None),
            jump: still,
            hot: None,
            down: None,
            glow: [still; 3],
            push: [still; 3],
            pics: None,
            surf: Surface::composed(),
            shown: None,
            dirty: true,
        };
        // in its place at once; then only the fade in runs
        let (motion, hidden) = (std::mem::replace(&mut s.facts.motion, Anim::Off), std::mem::replace(&mut s.facts.hidden, true));
        s.aim(now);
        (s.facts.motion, s.facts.hidden) = (motion, hidden);
        s.aim(now);
        s
    }

    pub fn size(&self) -> Size {
        let w = self.want;
        if w.hover || w.pin || w.peek {
            Size::Open
        } else if self.facts.max_line {
            Size::Line
        } else if self.facts.keep && self.playing() && !w.folded {
            Size::Open
        } else {
            size_of(w, self.facts.thin, self.music)
        }
    }

    /// [orm] as it stands now: the line beside a maximized window sits higher (3 px from the edge, the notch's too).
    fn form_of(&self, size: Size) -> Form {
        let f = form(size, self.music, self.facts.notch);
        if size == Size::Line && self.facts.max_line { Form { top: MAX_LINE_TOP, h: f.h - f.pt, pt: 0.0, ..f } } else { f }
    }

    pub fn facts(&self) -> &Facts {
        &self.facts
    }

    pub fn hidden(&self) -> bool {
        self.facts.hidden
    }

    /// What catches the mouse now, in the painted window (the size it is on its way to).
    pub fn hit_box(&self) -> Rect {
        let size = self.size();
        if size == Size::Line && self.facts.max_line {
            // little under it: the window's own tabs and title start just below
            let f = self.form_of(size);
            return Rect::new(WIN.0 / 2.0 - f.w / 2.0 - LINE_PAD, f.top, f.w + 2.0 * LINE_PAD, f.h + MAX_LINE_UNDER);
        }
        hit_box(size, self.music, self.facts.notch)
    }

    /// The corner radius of [`Island::hit_box`]; the notch's upper corners are square.
    pub fn hit_radius(&self) -> f32 {
        self.form_of(self.size()).r
    }

    fn full(&self) -> bool {
        self.facts.motion == Anim::Full
    }

    pub fn playing(&self) -> bool {
        self.music && self.track.playing
    }

    pub fn set_facts(&mut self, facts: Facts, now: u64) {
        self.facts = facts;
        self.aim(now);
    }

    /// Something the pointer does: `f` changes what is wanted.
    pub fn wants(&mut self, now: u64, f: impl FnOnce(&mut Want)) {
        f(&mut self.want);
        self.dirty = true; // the pin mark
        self.aim(now);
    }

    /// Another track, another state of it, or none. True when it is another one that plays: the island opens for a moment.
    pub fn set_track(&mut self, t: Option<Track>, now: u64) -> bool {
        self.dirty = true;
        let was = self.music;
        self.music = t.is_some();
        let Some(t) = t else {
            self.hold(now);
            self.aim(now);
            return false;
        };
        let new = !was || t.title != self.track.title || t.artist != self.track.artist;
        let frac = |t: &Track| t.at(now).map(|(at, len)| at as f32 / len.max(1) as f32);
        let (old, next) = (frac(&self.track).map(|f| f + self.jump.value(now)), frac(&t));
        self.track = t;
        if new {
            self.swap = self.full().then_some(now);
            self.ran = (0, None);
        }
        // the knob glides where it has to go further than the time since the last word of the player explains
        if let (Some(a), Some(b)) = (old, next)
            && (a - b).abs() > 0.004
        {
            let (dur, _) = anim::timing(self.facts.motion, 500, 0);
            self.jump = Transition::new(a - b);
            self.jump.set(0.0, now, dur, 0, GLIDE);
        }
        self.hold(now);
        self.aim(now);
        new && self.track.playing && !self.track.title.is_empty()
    }

    /// The play button follows the click at once; the player's own word comes after it.
    pub fn flip(&mut self, now: u64) {
        let mut t = self.track.clone();
        if let Some((at, len)) = t.at(now) {
            t.place = Some(Place { at, len, stamp: now });
        }
        t.playing = !t.playing;
        self.set_track(self.music.then_some(t), now);
    }

    /// Long titles stand still while the music is paused.
    fn hold(&mut self, now: u64) {
        match (self.playing(), self.ran.1) {
            (true, None) => self.ran.1 = Some(now),
            (false, Some(since)) => self.ran = (self.ran.0 + now.saturating_sub(since), None),
            _ => {}
        }
    }

    /// Sends everything on its way to what the state asks for.
    fn aim(&mut self, now: u64) {
        let mut changed = false;
        let (size, m) = (self.size(), self.facts.motion);
        let f = self.form_of(size);
        let t = |dur: u32, delay: u32| anim::timing(m, dur, delay);
        let (dur, _) = t(if size == Size::Open { 520 } else { 400 }, 0);
        let tint = f32::from(size == Size::Line && self.playing());
        for (tr, to) in [(&mut self.w, f.w), (&mut self.h, f.h), (&mut self.r, f.r), (&mut self.tint, tint), (&mut self.vis, f32::from(!self.facts.hidden))] {
            changed |= tr.set(to, now, dur, 0, GLIDE);
        }
        if self.ends.1 != f {
            self.ends = (self.ends.1, f);
            self.way = Transition::new(0.0);
            self.way.set(1.0, now, dur, 0, GLIDE);
        }
        let shown = match (size, self.music) {
            (Size::Line, _) => usize::MAX,
            (Size::Compact, music) => C_CLOCK + usize::from(music),
            (Size::Open, music) => X_CLOCK + usize::from(music),
        };
        for (i, l) in self.layer.iter_mut().enumerate() {
            let on = i == shown;
            let to = f32::from(on);
            let mut set = |tr: &mut Transition, (dur, delay): (u32, u32), ease| changed |= tr.set(to, now, dur, delay, ease);
            set(&mut l.op, if on { t(260, 70) } else { t(120, 0) }, EASE);
            set(&mut l.grow, if on { t(500, 40) } else { t(200, 0) }, GLIDE);
            for (i, (op, rise)) in l.part.iter_mut().enumerate() {
                let delay = 90 + 45 * i as u32;
                set(op, if on { t(300, delay) } else { t(100, 0) }, EASE);
                set(rise, if on { t(460, delay) } else { t(100, 0) }, if on { GLIDE } else { EASE });
            }
        }
        self.dirty |= changed;
        if size != Size::Open || !self.music {
            self.point(None, now);
        }
    }

    // ----------------------------------------------------------------------------------------------------------------
    // the pointer

    /// What is at `(x, y)` of the painted window; the buttons and the marks of the open view.
    pub fn zone(&self, x: f32, y: f32) -> Option<Zone> {
        if self.size() != Size::Open {
            return None;
        }
        let f = form(Size::Open, self.music, self.facts.notch);
        let o = Rect::new(WIN.0 / 2.0 - f.w / 2.0, f.top + f.pt, f.w, f.h - f.pt);
        if !self.music {
            return None;
        }
        let buttons = [Zone::Prev, Zone::Play, Zone::Next];
        if let Some(i) = (0..3).find(|&i| button(o, i).contains(x, y)) {
            return Some(buttons[i]);
        }
        if self.want.pin && Rect::new(o.x + o.w - 64.0, o.y + 20.0, 20.0, 22.0).contains(x, y) {
            return Some(Zone::Pin);
        }
        (self.facts.battery.is_none() && Rect::new(o.x + o.w - 76.0, o.y + 102.0, 60.0, 36.0).contains(x, y)).then_some(Zone::Volume)
    }

    /// The pointer is over `z` now; true when that changed.
    pub fn point(&mut self, z: Option<Zone>, now: u64) -> bool {
        if self.hot == z {
            return false;
        }
        self.hot = z;
        self.dirty = true;
        let (dur, _) = anim::timing(self.facts.motion, 150, 0);
        let hot = z.and_then(Zone::button);
        for (i, g) in self.glow.iter_mut().enumerate() {
            g.set(f32::from(hot == Some(i as u8)), now, dur, 0, SPRING);
        }
        true
    }

    /// The left button went down: on one of the three buttons, or on the island.
    pub fn press(&mut self, now: u64) {
        self.down = Some(self.hot.and_then(Zone::button));
        self.sink(now);
    }

    /// The left button came up, or the pointer left. What was clicked: a button's number, or None for the island; nothing when
    /// it went down elsewhere.
    pub fn release(&mut self, now: u64) -> Option<Option<u8>> {
        let down = self.down.take();
        self.sink(now);
        down.filter(|d| *d == self.hot.and_then(Zone::button))
    }

    fn sink(&mut self, now: u64) {
        self.dirty = true;
        let t = |dur| anim::timing(self.facts.motion, dur, 0).0;
        self.press.set(f32::from(self.down.is_some()), now, t(140), 0, GLIDE);
        for (i, p) in self.push.iter_mut().enumerate() {
            p.set(f32::from(self.down == Some(Some(i as u8))), now, t(120), 0, SPRING);
        }
    }

    // ----------------------------------------------------------------------------------------------------------------
    // the frames

    fn moving(&self, now: u64) -> bool {
        let own = [&self.way, &self.w, &self.h, &self.r, &self.tint, &self.vis, &self.press, &self.jump];
        own.into_iter().chain(&self.glow).chain(&self.push).any(|t| t.running(now))
            || self.layer.iter().any(|l| l.op.running(now) || l.grow.running(now) || l.part.iter().any(|p| p.0.running(now) || p.1.running(now)))
            || self.swap.is_some_and(|t| now < t + 500)
    }

    /// The title does not fit where it is shown now.
    fn long(&self, g: &mut Gfx) -> bool {
        match self.size() {
            Size::Line => false,
            Size::Compact => compact_text(&self.track).iter().map(|(s, f, _)| g.measure(s, *f)).sum::<f32>() > COMPACT_ROOM,
            Size::Open => g.measure(self.track.title(), TITLE) > title_room(self.want.pin),
        }
    }

    /// When the next frame is due. Faded out nothing is, whatever plays.
    pub fn pace(&self, g: &mut Gfx, now: u64) -> Pace {
        if self.moving(now) {
            Pace::Screen
        } else if self.facts.hidden || !self.full() || !self.playing() || self.size() == Size::Line {
            Pace::Rest
        } else if self.long(g) {
            Pace::Every(RUN_MS)
        } else {
            Pace::Every(EQ_MS)
        }
    }

    /// The second of the track that is written out.
    fn second(&self, now: u64) -> Option<i64> {
        (self.music && self.size() == Size::Open).then(|| self.track.at(now).map(|(at, _)| at / 1000))?
    }

    /// Paints the frame of `now` if it is not the one that stands. True when it painted.
    pub fn frame(&mut self, g: &mut Gfx, now: u64) -> bool {
        let shown = Shown { facts: self.facts.clone(), sec: self.second(now), look: (std::ptr::from_ref(pal()) as usize, style::light()) };
        let still = !self.dirty && self.surf.is_current() && self.shown.as_ref() == Some(&shown) && self.pace(g, now) == Pace::Rest;
        if still {
            return false;
        }
        self.shown = Some(shown);
        self.dirty = self.moving(now); // the last frame of a motion is still to come
        let (w, h) = (g.px(WIN.0), g.px(WIN.1));
        let (mut surf, mut pics) = (std::mem::replace(&mut self.surf, Surface::composed()), self.pics.take());
        let _ = g.paint(&mut surf, w, h, |c| self.draw(c, now, &mut pics));
        (self.surf, self.pics) = (surf, pics);
        true
    }

    pub fn surface(&self) -> &Surface {
        &self.surf
    }

    /// The whole island's opacity and how far it is moved up, DIPs: the window's, not repainted.
    pub fn fade(&self, now: u64) -> (f32, f32) {
        let v = self.vis.value(now);
        (v, -10.0 * (1.0 - v))
    }
}

#[cfg(test)]
mod tests;
