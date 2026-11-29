//! The picker's geometry (rectangles of the virtual desktop, monitors, the selection's handles) and the strip of windows of
//! Window mode, with the pictures on its cards.
use super::*;

// ---------------------------------------------------------------------------------------------------------------------
// geometry

/// A rectangle in device pixels of the virtual desktop: `l`, `t` inside, `r`, `b` outside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IRect {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}

impl IRect {
    #[must_use]
    pub const fn new(l: i32, t: i32, r: i32, b: i32) -> Self {
        Self { l, t, r, b }
    }

    #[must_use]
    pub const fn w(self) -> i32 {
        self.r - self.l
    }

    #[must_use]
    pub const fn h(self) -> i32 {
        self.b - self.t
    }

    #[must_use]
    pub const fn contains(self, p: (i32, i32)) -> bool {
        p.0 >= self.l && p.0 < self.r && p.1 >= self.t && p.1 < self.b
    }

    #[must_use]
    pub fn intersect(self, o: Self) -> Option<Self> {
        let r = Self::new(self.l.max(o.l), self.t.max(o.t), self.r.min(o.r), self.b.min(o.b));
        (r.w() > 0 && r.h() > 0).then_some(r)
    }

    /// The rectangle between two corners, whichever way it was dragged.
    #[must_use]
    pub fn between(a: (i32, i32), b: (i32, i32)) -> Self {
        Self::new(a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
    }

    /// Moved (not resized) to lie inside `m`, as far as it fits.
    #[must_use]
    pub fn moved_into(self, m: Self) -> Self {
        let dx = if self.w() >= m.w() { m.l - self.l } else { (m.l - self.l).max(0) + (m.r - self.r).min(0) };
        let dy = if self.h() >= m.h() { m.t - self.t } else { (m.t - self.t).max(0) + (m.b - self.b).min(0) };
        Self::new(self.l + dx, self.t + dy, self.r + dx, self.b + dy)
    }

    /// The size a recording takes: the video encoder wants even sides, so an odd side loses its last pixel.
    #[must_use]
    pub const fn even(self) -> Self {
        Self::new(self.l, self.t, self.r - (self.w() & 1), self.b - (self.h() & 1))
    }

    /// In DIPs of the monitor `m` (scale `k`), window-local.
    #[must_use]
    pub fn dip(self, m: IRect, k: f32) -> Rect {
        Rect::new((self.l - m.l) as f32 / k, (self.t - m.t) as f32 / k, self.w() as f32 / k, self.h() as f32 / k)
    }
}

/// A monitor: where it is on the virtual desktop (device pixels) and how many device pixels a DIP is there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mon {
    pub rect: IRect,
    pub scale: f32,
}

/// The monitor a point is on (the nearest one for a point outside all of them).
#[must_use]
pub fn mon_at(mons: &[Mon], p: (i32, i32)) -> usize {
    let dist = |m: &Mon| {
        let dx = (m.rect.l - p.0).max(0).max(p.0 - (m.rect.r - 1));
        let dy = (m.rect.t - p.1).max(0).max(p.1 - (m.rect.b - 1));
        i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy)
    };
    (0..mons.len()).min_by_key(|&i| dist(&mons[i])).unwrap_or(0)
}

/// A handle of the selection, or the selection itself (moving it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Grip {
    Move,
    Nw,
    N,
    Ne,
    E,
    Se,
    S,
    Sw,
    W,
}

/// The eight handles with their place on the selection (0..1 across, 0..1 down), in the mockup's order.
pub const HANDLES: [(Grip, f32, f32); 8] =
    [(Grip::Nw, 0.0, 0.0), (Grip::N, 0.5, 0.0), (Grip::Ne, 1.0, 0.0), (Grip::E, 1.0, 0.5), (Grip::Se, 1.0, 1.0), (Grip::S, 0.5, 1.0), (Grip::Sw, 0.0, 1.0), (Grip::W, 0.0, 0.5)];

/// A new selection dragged from `from` to `to`: both ends kept inside the monitor.
#[must_use]
pub fn drag_new(from: (i32, i32), to: (i32, i32), mon: IRect) -> IRect {
    let clamp = |p: (i32, i32)| (p.0.clamp(mon.l, mon.r), p.1.clamp(mon.t, mon.b));
    IRect::between(clamp(from), clamp(to))
}

/// `orig` dragged by `(dx, dy)` at `grip`: moved (kept inside the monitor) or resized (the edges stop at the monitor and may
/// cross each other, which flips the rectangle, like the mockup).
#[must_use]
pub fn drag_grip(orig: IRect, grip: Grip, (dx, dy): (i32, i32), mon: IRect) -> IRect {
    if grip == Grip::Move {
        return IRect::new(orig.l + dx, orig.t + dy, orig.r + dx, orig.b + dy).moved_into(mon);
    }
    let name = format!("{grip:?}").to_lowercase();
    let (mut l, mut t, mut r, mut b) = (orig.l, orig.t, orig.r, orig.b);
    if name.contains('w') {
        l += dx;
    }
    if name.contains('e') {
        r += dx;
    }
    if name.contains('n') {
        t += dy;
    }
    if name.contains('s') {
        b += dy;
    }
    drag_new((l, t), (r, b), mon)
}

/// The topmost window that holds the point.
#[must_use]
pub fn window_at(wins: &[Win], p: (i32, i32)) -> Option<usize> {
    wins.iter().position(|w| w.rect.contains(p))
}

/// A window the picker can take (top of the stack first).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Win {
    pub rect: IRect,
    pub title: String,
    /// The window's handle (0 for the demo's); the strip's card of the same window lights up with it.
    pub hwnd: isize,
}

// ---------------------------------------------------------------------------------------------------------------------
// the strip of windows (`shpick`): Window mode's "Or pick a window"

/// Where a window of the strip is; the tag on its card says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// On this screen with (almost) nothing over it: no tag.
    Visible,
    /// On this screen, mostly hidden behind other windows.
    Covered,
    Minimized,
    /// On another monitor (its index).
    Monitor(usize),
}

impl Where {
    /// The order of the strip: what is in sight, then what is covered, then what has to be brought here first.
    const fn rank(self) -> (u8, usize) {
        match self {
            Self::Visible => (0, 0),
            Self::Covered => (1, 0),
            Self::Minimized => (2, 0),
            Self::Monitor(i) => (3, i),
        }
    }

    /// The tag of the card (`None`: it has none).
    #[must_use]
    pub fn tag(self) -> Option<String> {
        match self {
            Self::Visible => None,
            Self::Covered => Some(t!("Закрыто", "Covered", ja: "隠れています", pt: "Coberta", zh: "被遮挡").into()),
            Self::Minimized => Some(t!("Свёрнуто", "Minimized", ja: "最小化", pt: "Minimizada", zh: "已最小化").into()),
            Self::Monitor(i) => Some(winrust_common::tf!("Монитор {}", "Monitor {}", ja: "モニター {}", pt: "Monitor {}", zh: "显示器 {}", i + 1)),
        }
    }
}

/// A window as the enumeration finds it; the list is topmost first.
#[derive(Clone, Debug)]
pub struct RawWin {
    pub hwnd: isize,
    pub title: String,
    /// Its frame on the virtual desktop; for a minimized window where it would come back to.
    pub rect: IRect,
    pub minimized: bool,
}

/// A card of the strip.
#[derive(Clone, Debug)]
pub struct PickWin {
    pub hwnd: isize,
    pub title: String,
    pub rect: IRect,
    pub at: Where,
    /// The app's icon (an `HICON`, 0 until it is loaded) and the colour the card's gradient comes from (`None`: the accent).
    pub icon: isize,
    pub tint: Option<Rgba>,
}

/// A window with less than this much of it uncovered counts as covered.
const COVERED_BELOW: f32 = 0.85;

/// What is left of `r` when `cut` is taken out of it, as up to four rectangles.
fn minus(r: IRect, cut: IRect) -> Vec<IRect> {
    let Some(c) = r.intersect(cut) else { return vec![r] };
    let mut v = Vec::with_capacity(4);
    if c.t > r.t {
        v.push(IRect::new(r.l, r.t, r.r, c.t));
    }
    if c.b < r.b {
        v.push(IRect::new(r.l, c.b, r.r, r.b));
    }
    if c.l > r.l {
        v.push(IRect::new(r.l, c.t, c.l, c.b));
    }
    if c.r < r.r {
        v.push(IRect::new(c.r, c.t, r.r, c.b));
    }
    v
}

/// The share (0..1) of `r` that none of `above` covers.
fn uncovered(r: IRect, above: &[IRect]) -> f32 {
    let mut left = vec![r];
    for &a in above {
        left = left.iter().flat_map(|&p| minus(p, a)).collect();
    }
    let area = |r: &IRect| i64::from(r.w()) * i64::from(r.h());
    left.iter().map(area).sum::<i64>() as f32 / area(&r).max(1) as f32
}

/// The strip's cards from the windows of the desktop (topmost first), seen from monitor `active`: in sight first, then covered,
/// then minimized, then those of other monitors (each group in z-order, the other monitors one after the other).
#[must_use]
pub fn strip_of(raw: &[RawWin], mons: &[Mon], active: usize) -> Vec<PickWin> {
    let mut above: Vec<IRect> = Vec::new();
    let mut out: Vec<PickWin> = Vec::new();
    for w in raw {
        let mon = mon_at(mons, ((w.rect.l + w.rect.r) / 2, (w.rect.t + w.rect.b) / 2));
        let at = if w.minimized {
            Where::Minimized
        } else if mon != active {
            Where::Monitor(mon)
        } else {
            match mons.get(mon).and_then(|m| w.rect.intersect(m.rect)) {
                Some(on) if uncovered(on, &above) >= COVERED_BELOW => Where::Visible,
                _ => Where::Covered,
            }
        };
        if !w.minimized {
            above.push(w.rect);
        }
        out.push(PickWin { hwnd: w.hwnd, title: w.title.clone(), rect: w.rect, at, icon: 0, tint: None });
    }
    out.sort_by_key(|w| w.at.rank());
    out
}

/// A window's picture as its card shows it.
#[derive(Clone, Debug)]
pub struct Thumb {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

/// The card's picture box, DIPs.
pub(super) const THUMB_W: f32 = 140.0;
pub(super) const THUMB_H: f32 = 84.0;

/// A picture of a window (`sw` x `sh` opaque pixels) cut for a card: scaled to cover the 140 x 84 box, kept to its top left corner
/// (`object-fit: cover; object-position: top left`), at `scale` device pixels per DIP. Averaged: the window is several times the card.
#[must_use]
pub fn thumb_of(src: &[u32], sw: i32, sh: i32, scale: f32) -> Option<Thumb> {
    if sw <= 0 || sh <= 0 || src.len() < (sw as usize) * (sh as usize) {
        return None;
    }
    let (dw, dh) = (((THUMB_W * scale).round() as i32).max(1), ((THUMB_H * scale).round() as i32).max(1));
    let k = (dw as f32 / sw as f32).max(dh as f32 / sh as f32); // destination pixels per source pixel
    let mut px = Vec::with_capacity((dw * dh) as usize);
    for y in 0..dh {
        let y0 = ((y as f32 / k) as i32).min(sh - 1);
        let y1 = (((y + 1) as f32 / k).ceil() as i32).clamp(y0 + 1, sh);
        for x in 0..dw {
            let x0 = ((x as f32 / k) as i32).min(sw - 1);
            let x1 = (((x + 1) as f32 / k).ceil() as i32).clamp(x0 + 1, sw);
            let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
            for sy in y0..y1 {
                for &p in &src[(sy * sw + x0) as usize..(sy * sw + x1) as usize] {
                    r += (p >> 16) & 255;
                    g += (p >> 8) & 255;
                    b += p & 255;
                    n += 1;
                }
            }
            px.push(0xff00_0000 | ((r / n) << 16) | ((g / n) << 8) | (b / n));
        }
    }
    Some(Thumb { w: dw, h: dh, px })
}
