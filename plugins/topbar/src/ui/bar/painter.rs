//! The painter: one frame of the bar from its layout and motion state: the plate, the buttons with their hover plates and
//! indicators, the system group, the clock with its badge, the recording button and the show-desktop button.
use super::*;

/// The theme's colours as the painter wants them.
pub(super) struct Palette {
    pub(super) bg: Rgba,
    line: Rgba,
    text: Rgba,
    dim: Rgba,
    accent: Rgba,
}

impl Palette {
    pub(super) fn now() -> Self {
        let p = style::pal();
        Self { bg: Rgba::colorref(p.bg), line: Rgba::colorref(p.line), text: Rgba::colorref(p.text), dim: Rgba::colorref(p.dim), accent: Rgba::colorref(p.accent) }
    }
}

pub(super) struct Look {
    pub(super) bg: Rgba,
    pub(super) radius: f32,
    pub(super) edge: f32,
    pub(super) ring: f32,
}

const RED_HOVER: Rgba = Rgba::css(255, 120, 120, 1.0);
const RED_TEXT: Rgba = Rgba::hex(0xff9a9a);
const BAD: Rgba = Rgba::hex(0xff453a);
const GOOD: Rgba = Rgba::hex(0x30d158);
const WARN: Rgba = Rgba::hex(0xffd60a);

#[allow(clippy::too_many_arguments)]
pub(super) fn paint(c: &mut Canvas<'_>, lay: &Layout, v: &View, live: &Live, m: &Motion, look: &Look, pal: &Palette, dock: bool, vert: bool) {
    let now = live.now;
    let bar = lay.bar;
    c.fill(bar, look.radius, look.bg);
    // the edge facing the windows: a hairline for the flat bar, a ring for the floating ones
    if look.edge > 0.0 {
        let r = match (vert, v.side == Side::Left) {
            (false, _) => Rect::new(bar.x, bar.y, bar.w, 1.0),
            (true, true) => Rect::new(bar.x + bar.w - 1.0, bar.y, 1.0, bar.h),
            (true, false) => Rect::new(bar.x, bar.y, 1.0, bar.h),
        };
        c.fill(r, 0.0, pal.line.fade(look.edge));
    }
    if look.ring > 0.0 {
        c.ring(bar, look.radius, 1.0, pal.line.fade(look.ring));
    }
    for l in &lay.lines {
        let col = Rgba::white(l.alpha);
        if l.edge > 0.0 {
            c.fade_line(l.rect, l.vertical, l.edge, col);
        } else {
            c.fill(l.rect, 0.0, col);
        }
    }
    // A drag has to be seen at once: everything but the carried button steps back (half as bright), and the slot the button
    // would land in is marked, so the eye has the button and its place and nothing else.
    let dim = m.val(BAR_KEY, DIM, now);
    let is_carried = |it: &Item| it.kind == Kind::App && m.val(it.key, CARRY, now) > 0.01;
    let left = v.side == Side::Left;
    // an app button stands where its glide has got to, not always in its slot
    let placed = |it: &Item| {
        let d = app_shift(lay, m, live, it, vert);
        Item { rect: if vert { it.rect.shift(0.0, d) } else { it.rect.shift(d, 0.0) }, ..*it }
    };
    let rest = |c: &mut Canvas<'_>| {
        for it in lay.items.iter().filter(|it| !is_carried(it)) {
            match it.kind {
                Kind::ShowDesk => shd(c, it, bar, v, m, now, look, pal, vert),
                Kind::App => app(c, &placed(it), &v.apps[it.idx], m, now, pal, dock, vert, left),
                _ => button(c, it, lay, v, live, m, pal, dock, vert),
            }
        }
    };
    if dim > 0.001 { c.faded(1.0 - (1.0 - DIMMED) * dim, rest) } else { rest(c) }
    for it in lay.items.iter().filter(|it| it.kind == Kind::App) {
        let mark = m.val(it.key, MARK, now);
        if mark > 0.01 {
            let slot = it.rect.inset(1.0);
            c.fill(slot, 10.0, pal.accent.alpha(0.14 * mark));
            c.ring(slot, 10.0, 1.5, pal.accent.alpha(0.8 * mark));
        }
    }
    // the carried button last, over everything: bigger, on a plate of the bar's own colour with a shadow under it
    for it in lay.items.iter().filter(|it| is_carried(it)) {
        let (lift, at) = (m.val(it.key, CARRY, now), placed(it));
        let r = at.rect;
        c.transformed(r.cx(), r.cy(), 1.0 + 0.1 * lift, 0.0, 0.0, |c| {
            c.shadow(r, 12.0, 4.0, 16.0, Rgba::css(0, 0, 0, 0.5 * lift));
            c.fill(r, 12.0, pal.bg.alpha(0.96 * lift));
            c.fill(r, 12.0, Rgba::white(0.1 * lift));
            c.ring(r, 12.0, 1.0, pal.line.fade(lift));
            app(c, &at, &v.apps[it.idx], m, now, pal, dock, vert, left);
        });
    }
}

/// The show-desktop button (`.shd`): a glow from the outer edge (ink 13 %, or the accent's 24 % while "on") and, in the middle, a
/// pill of 3 x 16 that grows to 26 on hover; "on" it is the accent with a 12 px glow of its own.
#[allow(clippy::too_many_arguments)]
fn shd(c: &mut Canvas<'_>, it: &Item, bar: Rect, v: &View, m: &Motion, now: u64, look: &Look, pal: &Palette, vert: bool) {
    let (glow, hov, on, len) = (m.val(it.key, BG, now), m.val(it.key, SHD_HOV, now), m.val(it.key, SHD_ON, now), m.val(it.key, SHD_PILL, now));
    let r = it.rect;
    if glow > 0.001 {
        let (from, to) = if v.desk_on { (pal.accent.alpha(0.24 * glow), pal.accent.alpha(0.0)) } else { (Rgba::white(0.13 * glow), Rgba::white(0.0)) };
        // the corners at the far end are the bar's own (a vertical bar's: 12), the others are square: the rounded rectangle is drawn
        // longer on the square side and cut to the button, so that the gradient still runs over the button alone; the dock's
        // 2 px that reach past the bar are cut as well
        let (pr, ext, rad, deg) = if vert {
            let pr = Rect::new(r.x, r.y, r.w, (r.y + r.h).min(bar.y + bar.h) - r.y);
            let rad = 12.0f32.min(pr.w / 2.0);
            (pr, Rect::new(pr.x, pr.y - rad, pr.w, pr.h + rad), rad, 0.0)
        } else {
            let pr = Rect::new(r.x, r.y, (r.x + r.w).min(bar.x + bar.w) - r.x, r.h);
            let rad = look.radius.min(pr.h / 2.0);
            (pr, Rect::new(pr.x - rad, pr.y, pr.w + rad, pr.h), rad, 270.0)
        };
        let k = if vert { pr.h / ext.h } else { pr.w / ext.w };
        c.clipped(pr, |c| c.gradient_angle(ext, rad, deg, &[(0.0, from), (k, to), (1.0, to)]));
    }
    let (cx, cy) = (r.cx(), r.cy());
    let pill = if vert { Rect::new(cx - len / 2.0, cy - 1.5, len, 3.0) } else { Rect::new(cx - 1.5, cy - len / 2.0, 3.0, len) };
    if on > 0.01 {
        c.shadow(pill, 1.5, 0.0, 12.0, pal.accent.alpha(0.7 * on));
    }
    c.fill(pill, 1.5, Rgba::white(0.26 + 0.36 * hov).mix(pal.accent, on));
}

#[allow(clippy::too_many_arguments)]
fn button(c: &mut Canvas<'_>, it: &Item, lay: &Layout, v: &View, live: &Live, m: &Motion, pal: &Palette, dock: bool, vert: bool) {
    let (now, r) = (live.now, it.rect);
    let a = m.val(it.key, BG, now);
    let power = it.kind == Kind::Power;
    let hover = if it.kind == Kind::Qs { matches!(live.hot, WIFI_I | VOL_I | BAT_I) } else { live.hot == it.key };
    if a > 0.0 && it.kind != Kind::Rec {
        let base = if power { RED_HOVER } else { Rgba::white(1.0) };
        c.fill(r, 10.0, base.alpha(a));
    }
    let ink = if power && hover { RED_TEXT } else { pal.text };
    let (cx, cy) = (r.cx(), r.cy());
    match it.kind {
        Kind::Gear => c.icon(icons::GEAR, (cx, cy), 19.0, 1.8, ink, m.val(it.key, TURN, now)),
        Kind::Search => c.icon(icons::SEARCH, (cx, cy), 19.0, 1.9, ink, 0.0),
        Kind::TaskView => c.icon(icons::TASK_VIEW, (cx, cy), 19.0, 1.9, ink, 0.0),
        Kind::Start => {
            let k = {
                let t = m.val(it.key, SQ, now);
                if t == 0.0 { 1.0 } else { t }
            };
            c.transformed(cx, cy, k, 0.0, 0.0, |c| {
                let u = 20.0 / 24.0;
                for (x, y) in icons::START_SQUARES {
                    let (sx, sy) = (cx - 10.0 + x * u, cy - 10.0 + y * u);
                    c.fill(Rect::new(sx, sy, icons::START_SQUARE * u, icons::START_SQUARE * u), icons::START_RADIUS * u, pal.accent.accent_text());
                }
            });
        }
        Kind::Chevron => c.icon(icons::CHEVRON, (cx, cy), 15.0, 2.2, ink, m.val(it.key, TURN, now)),
        Kind::Tray => {
            if let Some(&i) = v.tray.get(it.idx) {
                c.hicon(i, Rect::new(cx - 9.0, cy - 9.0, 18.0, 18.0), 1.0);
            }
        }
        Kind::Lang => {
            let t = m.val(LANG, LANG_IN, now);
            let off = (1.0 - t) * 16.0;
            c.clipped(r, |c| {
                let font = if vert { FONT_LANG_V } else { FONT_LANG };
                c.text(&v.lang, Rect::new(r.x, r.y + off, r.w, r.h), font, ink.fade(t), Align::Center);
            });
        }
        Kind::Qs => qs(c, &lay.qs, v, ink),
        Kind::Restart => c.icon(icons::RESTART, (cx, cy), 18.0, 1.9, ink, 0.0),
        Kind::Power => c.icon(icons::POWER, (cx, cy), 18.0, 1.9, ink, 0.0),
        Kind::Clock => clock(c, r, v, pal, dock, vert, (m, now)),
        Kind::Rec => rec_button(c, r, v, a, vert, now),
        Kind::App | Kind::ShowDesk => {}
    }
}

/// The recording button: `rgba(229,72,77,.16)`, the time in `#ff9a9e`, a dot that pulses (`recPulse`, 1.3 s).
fn rec_button(c: &mut Canvas<'_>, r: Rect, v: &View, hover: f32, vert: bool, now: u64) {
    let Some(t) = &v.rec else { return };
    c.fill(r, 15.0, Rgba::css(229, 72, 77, 0.16));
    if hover > 0.0 {
        c.fill(r, 15.0, Rgba::white(hover));
    }
    let ph = (now % 1300) as f32 / 1300.0;
    let e = CubicBezier::new(0.42, 0.0, 0.58, 1.0).ease(1.0 - (2.0 * ph - 1.0).abs());
    let d = 8.0 * (1.0 - 0.18 * e);
    let red = Rgba::css(229, 72, 77, 1.0).fade(1.0 - 0.55 * e);
    let ink = Rgba::css(255, 154, 158, 1.0);
    if vert {
        c.text(t, r, FONT_REC, ink, Align::Center);
        c.fill(Rect::new(r.cx() - d / 2.0, r.y + 4.0 - d / 2.0, d, d), d / 2.0, red);
    } else {
        c.fill(Rect::new(r.x + 9.0 + 4.0 - d / 2.0, r.cy() - d / 2.0, d, d), d / 2.0, red);
        c.text(t, Rect::new(r.x + 9.0 + 8.0 + 7.0, r.y, r.w, r.h), FONT_REC, ink, Align::Start);
    }
}

fn qs(c: &mut Canvas<'_>, centres: &[(i32, f32, f32)], v: &View, ink: Rgba) {
    let at = |k: usize| centres.get(k).map(|q| (q.1, q.2));
    let (Some(w), Some(vol)) = (at(0), at(1)) else { return };
    let bat = at(2);
    // network
    let dim = ink.alpha(0.35);
    match v.net {
        Net::Wifi(q) | Net::NoInternet(q) => {
            let lit = if q >= 67 { 3 } else if q >= 34 { 2 } else { 1 };
            for (i, d) in [icons::WIFI_ARC_1, icons::WIFI_ARC_2, icons::WIFI_ARC_3].into_iter().enumerate() {
                c.icon(d, w, 18.0, 1.9, if i < lit { ink } else { dim }, 0.0);
            }
            c.icon(icons::WIFI_DOT, w, 18.0, 1.9, ink, 0.0);
            if matches!(v.net, Net::NoInternet(_)) {
                c.icon(icons::WIFI_WARN, w, 18.0, 1.9, WARN, 0.0);
            }
        }
        Net::Cable => c.icon(icons::CABLE, w, 18.0, 1.9, ink, 0.0),
        Net::Offline => {
            for d in [icons::WIFI_ARC_1, icons::WIFI_ARC_2, icons::WIFI_ARC_3] {
                c.icon(d, w, 18.0, 1.9, dim, 0.0);
            }
            c.icon(icons::WIFI_OFF, w, 18.0, 1.9, ink, 0.0);
        }
    }
    // volume
    let (level, muted) = v.vol;
    let tone = if muted { BAD } else { ink };
    c.icon(icons::SPEAKER, vol, 18.0, 1.9, tone, 0.0);
    if muted || level == 0 {
        c.icon(icons::VOLUME_MUTED, vol, 18.0, 1.9, tone, 0.0);
    } else {
        c.icon(icons::VOLUME_1, vol, 18.0, 1.9, ink, 0.0);
        if level >= 34 {
            c.icon(icons::VOLUME_2, vol, 18.0, 1.9, ink, 0.0);
        }
    }
    // battery: the outline, then the charge inside it (24-grid x 4.3..15.7, y 9.75..14.25 at 18/24 scale)
    if let (Some((pct, ac)), Some(b)) = (v.battery, bat) {
        let col = if ac { GOOD } else if pct <= 15 { BAD } else { ink };
        c.icon(icons::BATTERY, b, 18.0, 1.9, col, 0.0);
        let k = 18.0 / 24.0;
        let fw = (11.4 * k * pct.clamp(0, 100) as f32 / 100.0).max(1.0);
        c.fill(Rect::new(b.0 + (4.3 - 12.0) * k, b.1 + (9.75 - 12.0) * k, fw, 4.5 * k), 0.8, col);
    }
}

fn clock(c: &mut Canvas<'_>, r: Rect, v: &View, pal: &Palette, dock: bool, vert: bool, (m, now): (&Motion, u64)) {
    let extra = m.val(CLOCK, EXTRA, now);
    if vert {
        // two stacked numbers, hours over minutes
        let digits: Vec<&str> = v.time.split(|ch: char| !ch.is_ascii_digit()).filter(|s| !s.is_empty()).collect();
        let (hh, mm) = (digits.first().copied().unwrap_or(&v.time), digits.get(1).copied().unwrap_or(""));
        let top = r.cy() - 16.0;
        c.text(hh, Rect::new(r.x, top, r.w, 16.0), FONT_STACK, pal.text, Align::Center);
        c.text(mm, Rect::new(r.x, top + 16.0, r.w, 16.0), FONT_STACK, pal.dim, Align::Center);
        badge(c, Rect::new(r.x + r.w - 3.0 - 16.0, r.y + 3.0, 16.0, 16.0), v, pal, m.val(CLOCK, BADGE, now));
        return;
    }
    let inner = Rect::new(r.x + 10.0, r.y, r.w - 20.0 - extra, r.h);
    if dock {
        c.text(&v.time, inner, FONT_TIME_DOCK, pal.text, Align::End); // the date is hidden in the dock
    } else {
        let top = r.cy() - 15.5;
        c.text(&v.time, Rect::new(inner.x, top, inner.w, 15.6), FONT_TIME, pal.text, Align::End);
        c.text(&v.date, Rect::new(inner.x, top + 16.6, inner.w, 14.4), FONT_DATE, pal.dim, Align::End);
    }
    badge(c, Rect::new(r.x + r.w - 8.0 - 18.0, r.y + 13.0, 18.0, 18.0), v, pal, m.val(CLOCK, BADGE, now));
}

/// The count of unread notifications (`.ncbadge`: the accent, 11 px bold, `badgeIn` pops it in), or the moon of Do not disturb.
/// `at` is the 18 px square at the clock's right edge; `t` how far `badgeIn` has run, 0..1.
fn badge(c: &mut Canvas<'_>, at: Rect, v: &View, pal: &Palette, t: f32) {
    if v.dnd {
        c.fill(at, at.w / 2.0, Rgba::white(0.1));
        c.glyph(icons::MOON, (at.cx(), at.cy()), 9.0 * at.w / 18.0, Rgba::css(201, 205, 216, 1.0));
    } else if v.unread > 0 {
        let label = if v.unread > 9 { "9+".to_string() } else { v.unread.to_string() };
        let font = Font::new(11.0 * at.w / 18.0, 700);
        let w = (c.measure(&label, font).ceil() + 10.0).max(at.w);
        // `badgeIn`: 0 -> 1.25 over the first 60 %, back to 1 over the rest, each leg with the spring curve
        let k = if t < 0.6 { SPRING.ease(t / 0.6) * 1.25 } else { 1.25 - 0.25 * SPRING.ease((t - 0.6) / 0.4) };
        let r = Rect::new(at.x + at.w - w, at.y, w, at.h);
        c.transformed(r.cx(), r.cy(), k, 0.0, 0.0, |c| {
            c.fill(r, r.h / 2.0, pal.accent.accent_fill());
            c.text(&label, r, font, Rgba::pair(0x0b1220, 0xffffff), Align::Center); // `aF` and `onA`
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn app(c: &mut Canvas<'_>, it: &Item, a: &AppView, m: &Motion, now: u64, pal: &Palette, dock: bool, vert: bool, left: bool) {
    let r = it.rect;
    let bg = m.val(it.key, BG, now);
    if bg > 0.0 {
        c.fill(r, 10.0, Rgba::white(bg));
    }
    if a.flash {
        c.fill(r, 10.0, pal.accent.alpha(0.4));
    }
    // the hover plate grows out of the middle
    let (plate, pk) = (m.val(it.key, PLATE, now), m.val(it.key, PLATE_K, now));
    if plate > 0.0 {
        let base = if vert {
            r
        } else if dock {
            Rect::new(r.x + 2.0, r.y + 3.0, r.w - 4.0, r.h - 7.0)
        } else {
            r.inset(1.0)
        };
        let p = base.scale(pk);
        c.fill(p, 12.0 * pk, Rgba::white(if vert { 0.09 } else { 0.1 } * plate));
    }
    // the icon: 30 px (dock 40), centred above the indicator strip
    let size = if dock { 40.0 } else { 30.0 };
    let pad_b = if vert { 0.0 } else if dock { 6.0 } else { 4.0 };
    let (cx, cy) = (r.cx(), r.y + (r.h - pad_b) / 2.0);
    let (ty, zoom, drop) = (m.val(it.key, LIFT, now), m.val(it.key, ZOOM, now), m.val(it.key, DROP, now));
    let zoom = if zoom == 0.0 { 1.0 } else { zoom };
    let box_ = Rect::new(cx - size / 2.0, cy - size / 2.0, size, size);
    c.transformed(cx, cy, zoom, 0.0, ty, |c| {
        if a.icon.is_invalid() {
            c.fill(box_.inset(size * 0.08), size * 0.22, a.color.alpha(0.9));
        } else {
            if drop > 0.0 {
                c.faded(drop, |c| c.icon_shadow(a.icon, box_, 4.0, 6.0, Rgba::new(0.0, 0.0, 0.0, 0.35)));
            }
            c.hicon(a.icon, box_, 1.0);
        }
    });
    indicators(c, r, a, vert, left);
}

/// Window indicators: up to three pills, the first one a dash when the app has the focus.
fn indicators(c: &mut Canvas<'_>, r: Rect, a: &AppView, vert: bool, left: bool) {
    let n = a.wins.min(3);
    if n == 0 {
        return;
    }
    let (rad, gap) = (1.75, 2.5);
    let ws: Vec<f32> = (0..n).map(|i| if i == 0 && a.active { 8.0 } else { rad * 2.0 }).collect();
    let total = ws.iter().sum::<f32>() + gap * (n - 1) as f32;
    let mut pos = -total / 2.0;
    // on paper the indicator is the app's colour darkened (`color-mix(in oklab, c 62%, #3a3f4c)`), so it still reads
    let base = if winrust_common::style::light() {
        let [r, g, b] = winrust_common::style::mix_oklab([a.color.r, a.color.g, a.color.b], [58.0 / 255.0, 63.0 / 255.0, 76.0 / 255.0], 0.38);
        Rgba::new(r, g, b, a.color.a)
    } else {
        a.color
    };
    for (i, w) in ws.iter().enumerate() {
        let col = base.fade(if i == 0 { 1.0 } else { 0.35 });
        let pill = if vert {
            // on the edge facing the screen border, running along the bar
            let x = if left { r.x + 4.0 } else { r.x + r.w - 4.0 };
            Rect::new(x - rad, r.cy() + pos, rad * 2.0, *w)
        } else {
            Rect::new(r.cx() + pos, r.y + r.h - 5.75, *w, rad * 2.0)
        };
        c.fill(pill, rad, col);
        pos += w + gap;
    }
}
