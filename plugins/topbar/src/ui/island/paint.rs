//! The island's painter: one frame of it from its data and the state of its motion.

use super::*;

const T3: Rgba = Rgba::hex(0x8a90a2);
const OK: Rgba = Rgba::pair(0x4cc38a, 0x16a34a);
const LOW: Rgba = Rgba::pair(0xe5484d, 0xdc2626);

const NOTE: &str = "M9 17.5V6l10-2v11.5";
const NOTE_BIG: &str = "M9 17.5V6l10-2v11.5M9 17.5a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0zM19 15.5a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0z";
const PIN: &str = "M9 4h6l-1 6 3 3H7l3-3zM12 13v7";
const BELL: &str = "M6 9a6 6 0 0 1 12 0c0 6 2 7 2 8H4c0-1 2-2 2-8zM10 20a2 2 0 0 0 4 0";
const SPEAKER: &str = "M4 9.5v5h3.5L12 18V6L7.5 9.5zM15.5 9.5a3.5 3.5 0 0 1 0 5M18 7a7 7 0 0 1 0 10";
const SPEAKER_OFF: &str = "M4 9.5v5h3.5L12 18V6L7.5 9.5zM16 9.5l5 5M21 9.5l-5 5";
const PREV: &str = "M6 6h2.2v12H6zM19 6.3v11.4L9.6 12z";
const NEXT: &str = "M15.8 6H18v12h-2.2zM5 6.3v11.4l9.4-5.7z";
const PAUSE: &str = "M7 5h3.6v14H7zM13.4 5H17v14h-3.6z";
const PLAY: &str = "M8.5 5.5v13l11-6.5z";
const BOLT: &str = "M12.6 2.2L9.4 7h2.6l-.9 3.8L14.6 6H12z";

impl Island {
    pub(super) fn draw(&self, c: &mut Canvas<'_>, now: u64, pics: &mut Option<Pics>) {
        let notch = self.facts.notch;
        let (cx, top) = (WIN.0 / 2.0, if notch { 0.0 } else { GAP });
        let k = 1.0 - 0.025 * self.press.value(now);
        let (w, h, r) = (self.w.value(now) * k, self.h.value(now) * k, self.r.value(now) * k);
        // the notch is a rounded box whose upper corners are above the screen
        let lift = if notch { r } else { 0.0 };
        let b = Rect::new(cx - w / 2.0, top - lift, w, h + lift);
        let light = style::light();
        let (edge, shade) = if light { (Rgba::new(20.0 / 255.0, 22.0 / 255.0, 30.0 / 255.0, 0.12), Rgba::new(20.0 / 255.0, 22.0 / 255.0, 30.0 / 255.0, 0.14)) } else { (Rgba::new(0.0, 0.0, 0.0, 0.45), Rgba::new(0.0, 0.0, 0.0, 0.32)) };
        let way = self.way.value(now);
        for (f, op) in [(self.ends.0, 1.0 - way), (self.ends.1, way)] {
            c.shadow_of_size(b, (f.w, f.h + if notch { f.r } else { 0.0 }, f.r), 10.0, 28.0, shade, op);
        }
        c.ring(b.inset(-1.0), r + 1.0, 1.0, edge);
        c.erase(b, r);
        let p = pal();
        let bg = Rgba::colorref(p.bg).alpha(f32::from(self.facts.opacity) / 100.0);
        c.fill(b, r, bg.mix(Rgba::colorref(p.accent), self.tint.value(now)));
        if !light {
            c.ring(b, r, 1.0, Rgba::white(0.1));
            if notch {
                c.fill(Rect::new(b.x + 1.0, 0.0, b.w - 2.0, 1.0), 0.0, Rgba::white(0.1));
            }
        }
        let mut inside = |c: &mut Canvas<'_>| {
            for i in 0..4 {
                let l = &self.layer[i];
                let op = l.op.value(now);
                if op <= 0.002 {
                    continue;
                }
                let f = form(if i < X_CLOCK { Size::Compact } else { Size::Open }, i % 2 == 1, notch);
                let o = Rect::new(cx - f.w / 2.0, top + f.pt, f.w, f.h - f.pt);
                let grow = 0.94 + 0.06 * l.grow.value(now);
                c.faded(op, |c| {
                    c.transformed(cx, top, k, 0.0, 0.0, |c| {
                        c.transformed(o.cx(), o.cy(), grow, 0.0, 0.0, |c| match i {
                            C_CLOCK => c.text(&self.facts.time, o, Font::new(14.0, 500).tabular(), ink(), Align::Center),
                            C_MUSIC => self.compact_music(c, o, now, pics),
                            X_CLOCK => self.open_clock(c, o, now),
                            _ => self.open_music(c, o, now, pics),
                        });
                    });
                });
            }
        };
        // at rest only the light behind the open music reaches the corners
        if self.moving(now) || (self.size() == Size::Open && self.music) { c.masked(b, r, Xf::NONE, inside) } else { inside(c) }
    }

    /// The parts of a layer: the opacity and the rise (DIPs down) of part `i`; `tk`: it also comes in anew with another track.
    fn part(&self, layer: usize, i: usize, tk: bool, now: u64) -> (f32, f32) {
        let (op, rise) = &self.layer[layer].part[i];
        let (top, tdy) = if tk { self.fresh(45 * i as u64, now) } else { (1.0, 0.0) };
        (op.value(now) * top, 6.0 * (1.0 - rise.value(now)) + tdy)
    }

    /// What a new track's cover and title do: .36 s from 5 px below.
    fn fresh(&self, delay: u64, now: u64) -> (f32, f32) {
        let Some(t) = self.swap else { return (1.0, 0.0) };
        let k = GLIDE.ease((now.saturating_sub(t + delay) as f32 / 360.0).min(1.0));
        (k, 5.0 * (1.0 - k))
    }

    /// The pictures of the cover at the sizes they are drawn, made once per cover.
    fn pictures<'p>(&self, c: &mut Canvas<'_>, pics: &'p mut Option<Pics>) -> Option<&'p Pics> {
        let cover = self.track.cover.as_ref()?;
        let s = c.scale();
        if pics.as_ref().is_none_or(|p| !Arc::ptr_eq(&p.cover, cover) || p.scale != s || c.picture_stale(&p.big)) {
            let mut square = |dip: f32| {
                let n = (dip * s).ceil() as usize;
                c.pixels(&shrink(cover, n, n, (0.0, 0.0, 1.0, 1.0)), n as i32, n as i32)
            };
            let (small, big) = (square(20.0), square(52.0));
            // `left:-20%; top:-60%; width:140%; height:220%; object-fit:cover; blur(36px)` of 380 x 148, at an eighth of its size
            let (gw, gh) = (GLOW.2 / 8.0, GLOW.3 / 8.0);
            let cut = gh / gw;
            let px = shrink(cover, gw as usize, gh as usize, (0.0, (1.0 - cut) / 2.0, 1.0, (1.0 + cut) / 2.0));
            let glow = c.blurred(&px, gw as i32, gh as i32, 36.0 / 8.0 / s, 1.5);
            *pics = Some(Pics { cover: cover.clone(), scale: s, small: small?, big: big?, glow: glow? });
        }
        pics.as_ref()
    }

    fn compact_music(&self, c: &mut Canvas<'_>, o: Rect, now: u64, pics: &mut Option<Pics>) {
        let art = Rect::new(o.x + 6.0, o.cy() - 10.0, 20.0, 20.0);
        part(c, self.fresh(0, now), |c| {
            c.fill(art, 6.0, Rgba::white(0.1));
            match self.pictures(c, pics) {
                Some(p) => c.picture_cover(&p.small, art, 6.0, 1.0),
                None => c.icon(NOTE, (art.cx(), art.cy()), 11.0, 2.2, dim(), 0.0),
            }
            let room = Rect::new(art.x + 28.0, o.y, COMPACT_ROOM, o.h);
            let text = compact_text(&self.track);
            let chars = self.track.title().chars().count() + self.track.artist().chars().count();
            self.run_text(c, &text, room, run_ms(chars, false), now);
        });
        self.equalizer(c, o.x + o.w - 14.0 - 18.0, o.cy() - 7.0, now);
    }

    fn open_clock(&self, c: &mut Canvas<'_>, o: Rect, now: u64) {
        let big = Font::new(30.0, 500).tabular();
        let (time, date) = (&self.facts.time, &self.facts.date);
        let alone = self.facts.battery.is_none() && self.facts.reminder.is_none();
        let (x, w) = (o.x + 24.0, o.w - 48.0);
        let y = o.cy() - 26.0;
        let time_w = c.measure(time, big);
        part(c, self.part(X_CLOCK, 0, false, now), |c| {
            let date_w = c.measure(date, BODY);
            let pin = if self.want.pin { 6.0 + 11.0 } else { 0.0 };
            let (tx, dx) = if alone { (o.cx() - time_w / 2.0, o.cx() - (date_w + pin) / 2.0) } else { (x, x) };
            c.text(time, Rect::new(tx, y, time_w + 2.0, 32.0), big, ink(), Align::Start);
            c.text(date, Rect::new(dx, y + 36.0, date_w + 2.0, 16.0), BODY, dim(), Align::Start);
            if self.want.pin {
                c.icon(PIN, (dx + date_w + 6.0 + 5.5, y + 44.0), 11.0, 2.2, T3, 0.0);
            }
        });
        part(c, self.part(X_CLOCK, 1, false, now), |c| {
            if let Some(b) = self.facts.battery {
                battery(c, x + w, o.cy(), b, ink());
            } else if let Some((when, what)) = &self.facts.reminder {
                let room = (w - time_w - 16.0).min(150.0);
                let small = Font::new(12.0, 400);
                let right = x + w;
                let when_w = c.measure(when, small).min(room - 18.0);
                c.icon(BELL, (right - when_w - 6.0 - 6.0, o.cy() - 10.0), 12.0, 2.0, T3, 0.0);
                c.text_fit(when, Rect::new(right - when_w - 0.5, o.cy() - 18.0, when_w + 1.0, 16.0), small, T3, Align::End);
                c.text_fit(what, Rect::new(right - room, o.cy() + 2.0, room, 16.0), STRONG, ink(), Align::End);
            }
        });
    }

    fn open_music(&self, c: &mut Canvas<'_>, o: Rect, now: u64, pics: &mut Option<Pics>) {
        let t = &self.track;
        let bg = Rgba::colorref(pal().bg);
        let light = style::light();
        let right = o.x + o.w;
        // the cover's light behind everything, to the notch's upper edge too
        if let Some(p) = self.pictures(c, pics) {
            let up = if self.facts.notch { NOTCH } else { 0.0 };
            c.faded(self.fresh(0, now).0, |c| {
                c.picture_in(&p.glow, Rect::new(o.x + GLOW.0, o.y + GLOW.1, GLOW.2, GLOW.3), 0.0, if light { 0.5 } else { 0.42 }, Sample::Linear);
                let (a, b) = if light { (0.35, 0.8) } else { (0.25, 0.72) };
                c.gradient(Rect::new(o.x, o.y - up, o.w, o.h + up), 0.0, bg.alpha(a), bg.alpha(b));
            });
        }
        let art = Rect::new(o.x + 16.0, o.y + 16.0, 52.0, 52.0);
        part(c, self.part(X_MUSIC, 0, true, now), |c| {
            c.outside(art, 14.0, |c| {
                c.shadow(art, 14.0, 6.0, 16.0, Rgba::new(0.0, 0.0, 0.0, 0.28));
                c.ring(art.inset(-1.0), 15.0, 1.0, Rgba::white(0.12));
            });
            c.fill(art, 14.0, Rgba::white(0.08));
            match self.pictures(c, pics) {
                Some(p) => c.picture_cover(&p.big, art, 14.0, 1.0),
                None => c.icon(NOTE_BIG, (art.cx(), art.cy()), 22.0, 1.8, dim(), 0.0),
            }
        });
        part(c, self.part(X_MUSIC, 1, true, now), |c| {
            let room = title_room(self.want.pin);
            self.run_text(c, &[(t.title(), TITLE, ink())], Rect::new(o.x + 80.0, o.y + 22.0, room, 20.0), run_ms(t.title().chars().count(), true), now);
            cut_text(c, t.artist(), Rect::new(o.x + 80.0, o.y + 46.0, room, 16.0), BODY, dim());
        });
        part(c, self.part(X_MUSIC, 1, false, now), |c| {
            self.equalizer(c, right - 20.0 - 18.0, o.y + 24.0, now);
            if self.want.pin {
                c.icon(PIN, (right - 20.0 - 18.0 - 10.0 - 6.0, o.y + 31.0), 12.0, 2.2, T3, 0.0);
            }
        });
        part(c, self.part(X_MUSIC, 2, false, now), |c| self.progress(c, Rect::new(o.x + 16.0, o.y + 80.0, o.w - 32.0, 16.0), now));
        part(c, self.part(X_MUSIC, 3, false, now), |c| {
            let row = Rect::new(o.x + 16.0, o.y + 102.0, o.w - 32.0, 36.0);
            c.text(&self.facts.time, row, STRONG.tabular(), dim(), Align::Start);
            for (i, icon) in [PREV, if t.playing { PAUSE } else { PLAY }, NEXT].into_iter().enumerate() {
                let (b, hot) = (button(o, i), self.glow[i].value(now));
                c.transformed(b.cx(), b.cy(), 1.0 - 0.03 * self.push[i].value(now), 0.0, 0.0, |c| {
                    let (plate, mark) = if i == 1 { (ink().mix(Rgba::new(0.0, 0.0, 0.0, 1.0), 0.1 * hot), bg) } else { (Rgba::white(0.12 * hot), ink()) };
                    c.circle(b.cx(), b.cy(), b.w / 2.0, plate);
                    c.glyph(icon, (b.cx(), b.cy()), 16.0, mark);
                });
            }
            if let Some(b) = self.facts.battery {
                battery(c, row.x + row.w, row.cy(), b, dim());
            } else if let Some((pct, muted)) = self.facts.volume {
                let text = format!("{pct}%");
                let w = c.measure(&text, STRONG.tabular());
                c.text(&text, row, STRONG.tabular(), dim(), Align::End);
                c.icon(if muted { SPEAKER_OFF } else { SPEAKER }, (row.x + row.w - w - 8.0 - 8.5, row.cy()), 17.0, 1.8, dim(), 0.0);
            }
        });
    }

    /// Elapsed time, the track, what is left. A player that does not say how long it is gets the empty track alone.
    fn progress(&self, c: &mut Canvas<'_>, r: Rect, now: u64) {
        let font = Font::new(11.5, 400).tabular();
        let Some((at, len)) = self.track.at(now) else {
            return c.fill(Rect::new(r.x, r.cy() - 1.5, r.w, 3.0), 1.5, Rgba::white(0.16));
        };
        let (a, b) = (clock(at), format!("\u{2212}{}", clock(len / 1000 * 1000 - at / 1000 * 1000)));
        let side = c.measure(&a, font).max(c.measure(&b, font)).ceil().max(30.0);
        c.text(&a, r, font, dim(), Align::Start);
        c.text(&b, r, font, dim(), Align::End);
        let line = Rect::new(r.x + side + 10.0, r.cy() - 1.5, r.w - 2.0 * (side + 10.0), 3.0);
        c.fill(line, 1.5, Rgba::white(0.16));
        let x = line.w * (at as f32 / len.max(1) as f32 + self.jump.value(now)).clamp(0.0, 1.0);
        c.fill(Rect { w: x, ..line }, 1.5, ink());
        let knob = Rect::new(line.x + x - 4.5, r.cy() - 4.5, 9.0, 9.0);
        c.shadow(knob, 4.5, 1.0, 3.0, Rgba::new(0.0, 0.0, 0.0, 0.35));
        c.circle(knob.cx(), knob.cy(), 4.5, ink());
    }

    /// Four bars, 18 x 14 with their upper left corner at `(x, y)`; low and still while the music is paused.
    fn equalizer(&self, c: &mut Canvas<'_>, x: f32, y: f32, now: u64) {
        let color = Rgba::colorref(pal().accent).accent_text();
        for i in 0..4 {
            // with the motion off the bars stand where they start: uneven still says that it plays
            let v = if self.playing() { eq_bar(i, if self.full() { now } else { 0 }) } else { 0.3 };
            let h = 14.0 * v;
            c.fill(Rect::new(x + 5.0 * i as f32, y + 14.0 - h, 3.0, h), 1.5, color);
        }
    }

    /// One line of `parts`; what does not fit in `room` runs through it, or (without motion) fades out at its end.
    fn run_text(&self, c: &mut Canvas<'_>, parts: &[(&str, Font, Rgba)], room: Rect, dur: f32, now: u64) {
        let widths: Vec<f32> = parts.iter().map(|(s, f, _)| c.measure(s, *f)).collect();
        let all: f32 = widths.iter().sum();
        let line = |c: &mut Canvas<'_>, mut x: f32| {
            for ((s, f, col), w) in parts.iter().zip(&widths) {
                c.text(s, Rect::new(x, room.y, w + 2.0, room.h), *f, *col, Align::Start);
                x += w;
            }
        };
        if all <= room.w {
            line(c, room.x);
        } else if self.full() {
            let ran = self.ran.0 + self.ran.1.map_or(0, |since| now.saturating_sub(since));
            let x = room.x - run_at(ran, dur, all + RUN_GAP);
            c.faded_sides(Rect::new(room.x - 8.0, room.y, room.w + 8.0, room.h), 8.0, 18.0, |c| {
                line(c, x);
                line(c, x + all + RUN_GAP);
            });
        } else {
            c.faded_sides(room, 0.0, 18.0, |c| line(c, room.x));
        }
    }
}

const BODY: Font = Font::new(13.0, 400);
const STRONG: Font = Font::new(13.0, 500);
pub(super) const TITLE: Font = Font::new(15.0, 500);
/// The width the compact view's text has: from the cover's 6 + 20 + 8 to the equalizer's 8 + 18 + 14.
pub(super) const COMPACT_ROOM: f32 = 230.0 - 34.0 - 40.0;
/// The blurred cover's box in the open view.
const GLOW: (f32, f32, f32, f32) = (-76.0, -88.8, 536.0, 328.0);

pub(super) fn title_room(pinned: bool) -> f32 {
    380.0 - 80.0 - if pinned { 72.0 } else { 52.0 }
}

fn ink() -> Rgba {
    Rgba::colorref(pal().text)
}

fn dim() -> Rgba {
    Rgba::colorref(pal().dim)
}

pub(super) fn compact_text(t: &Track) -> [(&str, Font, Rgba); 3] {
    [(t.title(), STRONG, ink()), ("\u{a0}·\u{a0}", BODY, dim()), (t.artist(), BODY, dim())]
}

/// The button `i` (previous, play, next) of the open view `o`: 32, 36 and 32 px, 10 apart.
pub(super) fn button(o: Rect, i: usize) -> Rect {
    let (dx, d) = [(-60.0, 32.0), (-18.0, 36.0), (28.0, 32.0)][i];
    Rect::new(o.cx() + dx, o.y + 120.0 - d / 2.0, d, d)
}

/// Draws a part of a layer at its opacity, moved down by its rise.
fn part(c: &mut Canvas<'_>, (op, dy): (f32, f32), f: impl FnOnce(&mut Canvas<'_>)) {
    c.faded(op, |c| if dy == 0.0 { f(c) } else { c.transformed(0.0, 0.0, 1.0, 0.0, dy, f) });
}

/// One line that fades out at the box's right edge when it does not fit.
fn cut_text(c: &mut Canvas<'_>, s: &str, r: Rect, f: Font, col: Rgba) {
    let w = c.measure(s, f);
    let line = |c: &mut Canvas<'_>| c.text(s, Rect { w: w + 2.0, ..r }, f, col, Align::Start);
    if w <= r.w { line(c) } else { c.faded_sides(r, 0.0, 18.0, line) }
}

/// The battery and its percentage, ending at `right`, centred on `cy`: green on the charger, red at 15 % and less.
fn battery(c: &mut Canvas<'_>, right: f32, cy: f32, (pct, charging): (u8, bool), plain: Rgba) {
    let col = if charging { OK } else if pct <= 15 { LOW } else { plain };
    let (text, font) = (format!("{pct}%"), STRONG.tabular());
    let w = c.measure(&text, font);
    c.text(&text, Rect::new(right - w - 1.0, cy - 8.0, w + 1.0, 16.0), font, col, Align::End);
    let (x, y) = (right - w - 8.0 - 26.0, cy - 6.5);
    let faint = col.themed().fade(0.55);
    c.ring(Rect::new(x, y, 23.0, 13.0), 4.35, 1.5, faint);
    c.fill(Rect::new(x + 2.6, y + 2.6, (17.8 * f32::from(pct) / 100.0).max(2.0), 7.8), 2.0, col);
    c.fill(Rect::new(x + 23.4, y + 3.5, 1.6, 6.0), 0.8, faint);
    if charging {
        c.glyph(BOLT, (x + 12.0, y + 12.0), 24.0, Rgba::pure_white(1.0));
        c.icon(BOLT, (x + 12.0, y + 12.0), 24.0, 0.6, Rgba::new(0.0, 0.0, 0.0, 0.35), 0.0);
    }
}

/// The part `(x0, y0, x1, y1)` (0..1) of a cover at `w` x `h` pixels, each the mean of what it covers.
pub(super) fn shrink(cover: &Cover, w: usize, h: usize, (x0, y0, x1, y1): (f32, f32, f32, f32)) -> Vec<u32> {
    let side = cover.side as usize;
    let span = |i: usize, n: usize, a: f32, b: f32| {
        let at = |i: usize| ((a + (b - a) * i as f32 / n as f32) * side as f32) as usize;
        let lo = at(i).min(side - 1);
        lo..at(i + 1).clamp(lo + 1, side)
    };
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (mut sum, mut n) = ([0u32; 4], 0u32);
            for sy in span(y, h, y0, y1) {
                for &p in &cover.px[sy * side..][span(x, w, x0, x1)] {
                    (0..4).for_each(|k| sum[k] += p >> (8 * k) & 255);
                    n += 1;
                }
            }
            out.push((0..4).fold(0, |p, k| p | (((sum[k] + n / 2) / n) << (8 * k))));
        }
    }
    out
}
