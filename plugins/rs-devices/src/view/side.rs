//! The card on the right (`aside` of the design): the device, its state, what can be done, its driver and what happened to it.
use winrust_ui::gfx::{Align, Font, Rgba};
use winrust_ui::widgets::look::{BODY, T1, T2, T3, accent};

use super::draw::{D_DOTS, D_OFF, D_OK, D_WARN, OK, WARN, WELL, centred, look, ring, tile};
use super::*;

const PAD: f32 = 24.0;
const D_LOCK: &str = "M7 11V8a5 5 0 0 1 10 0v3M6 11h12v9H6z";
const D_COPY: &str = "M9 9h10v11H9zM5 15V4h10";

/// The card's buttons (`det.acts`): the action, its label, whether it is the primary one.
pub(super) fn buttons(d: &Dev) -> Vec<(Act, &'static str, bool)> {
    let b = |a: Act, primary: bool| (a, texts::act(a), primary);
    match d.st {
        St::Gone => vec![b(Act::Uninstall, false)],
        St::Off => vec![b(Act::Enable, true), b(Act::Update, false)],
        St::Ok => vec![b(Act::Update, false), b(Act::Disable, false)],
        St::NoDriver => vec![(Act::Update, texts::install_driver(), true)],
        St::Problem => vec![b(Act::Update, true), if d.prev { b(Act::Rollback, false) } else { b(Act::Disable, false) }],
    }
}

/// "12 Mar 2026" or a dash.
fn driver_day(d: &Dev) -> String {
    d.driver.as_ref().and_then(|x| x.date).map_or_else(|| "—".into(), |s| texts::day(s, true))
}

impl View {
    pub(super) fn side(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, cur: Option<usize>, r: Rect) {
        c.fill(r, 0.0, WELL);
        c.fill(Rect::new(r.x, r.y, 1.0, r.h), 0.0, Rgba::white(0.07));
        let Some(i) = cur else {
            if self.loaded {
                let lines = 2.0;
                centred(c, texts::pick(), Rect::new(r.x + 48.0, r.cy() - 10.0 * lines, r.w - 96.0, 20.0), BODY, T3, 20.0);
            }
            return;
        };
        let mut s = std::mem::take(&mut self.side_s);
        let mut h = self.side_h;
        scroll::scroll(c, f, ID_SIDE_AREA, r, &mut s, self.side_h, |c, f, v| h = self.card(c, f, i, Rect::new(r.x + PAD, v.at(0.0), r.w - 2.0 * PAD, 0.0)));
        if (h - self.side_h).abs() > 0.5 {
            self.side_h = h;
            f.due(f.now); // the bar follows the card's new height at once
        }
        self.side_s = s;
    }

    /// Draws the card of device `i` from `r`'s top, `r.w` wide; answers its height with the padding.
    fn card(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, i: usize, r: Rect) -> f32 {
        let d = &self.devs[i];
        let (x, w) = (r.x, r.w);
        let mut y = r.y + PAD;

        // the device and its class
        let nf = Font::new(17.0, 600);
        let tw = w - 66.0;
        let n = c.lines(&d.name, nf, tw) as f32;
        let text_h = 22.0 * n + 2.0 + 16.0;
        let hh = text_h.max(52.0);
        tile(c, Rect::new(x, y + (hh - 52.0) / 2.0, 52.0, 52.0), 14.0, look(model::kind(&d.class)), 26.0, 1.6);
        let ty = y + (hh - text_h) / 2.0;
        c.text_wrapped(&d.name, Rect::new(x + 66.0, ty, tw, 22.0 * n), nf, T1, 22.0, 0);
        c.text_fit(&d.group, Rect::new(x + 66.0, ty + 22.0 * n + 2.0, tw, 16.0), Font::new(12.5, 400), T3, Align::Start);
        y += hh + 16.0;

        // the state: a pill when it is calm, a box when it needs the user
        let status = texts::state_coded(d.st, d.code);
        let hint = texts::hint(d.st, d.code);
        let (icon, ink) = match d.st {
            St::Ok => (D_OK, OK),
            St::Off => (D_OFF, T2),
            St::Gone => (D_OFF, T3),
            St::NoDriver | St::Problem => (D_WARN, WARN),
        };
        if d.st.bad() {
            let lines = c.lines(hint, BODY, w - 28.0) as f32;
            let bh = 12.0 + 20.0 + 4.0 + 20.0 * lines + 12.0;
            let b = Rect::new(x, y, w, bh);
            c.fill(b, 12.0, WARN.alpha(0.11));
            c.ring(b, 12.0, 1.0, WARN.alpha(0.22));
            c.icon(icon, (x + 14.0 + 7.5, y + 22.0), 15.0, 2.2, WARN, 0.0);
            c.text_fit(&status, Rect::new(x + 37.0, y + 12.0, w - 51.0, 20.0), Font::new(13.0, 500), WARN, Align::Start);
            c.text_wrapped(hint, Rect::new(x + 14.0, y + 36.0, w - 28.0, 20.0 * lines), BODY, T2, 20.0, 0);
            y += bh;
        } else {
            let pf = Font::new(12.5, 400);
            let pw = 8.0 + 13.0 + 6.0 + c.measure(&status, pf).ceil() + 10.0;
            let p = Rect::new(x, y, pw.min(w), 24.0);
            c.fill(p, 12.0, if d.st == St::Ok { OK.alpha(0.14) } else { Rgba::white(0.08) });
            c.icon(icon, (p.x + 14.5, p.cy()), 13.0, 2.4, ink, 0.0);
            c.text_fit(&status, Rect::new(p.x + 27.0, p.y, p.w - 33.0, p.h), pf, ink, Align::Start);
            y += 24.0;
            if !hint.is_empty() {
                let lines = c.lines(hint, BODY, w) as f32;
                c.text_wrapped(hint, Rect::new(x, y + 8.0, w, 20.0 * lines), BODY, T2, 20.0, 0);
                y += 8.0 + 20.0 * lines;
            }
        }

        // what can be done, and "more"
        y += 20.0;
        let mut bx = x;
        for (k, (_, label, primary)) in buttons(d).into_iter().enumerate() {
            let font = Font::new(13.0, if primary { 600 } else { 500 });
            let bw = 28.0 + c.measure(label, font).ceil();
            if bx > x && bx + bw > x + w {
                (bx, y) = (x, y + 40.0);
            }
            let b = Rect::new(bx, y, bw, 32.0);
            let hot = f.focusable(ID_ACT + k as Id, b);
            f.hand();
            c.transformed(b.cx(), b.cy(), 1.0 - 0.03 * hot.press, 0.0, 0.0, |c| {
                if primary {
                    c.fill(b, 8.0, accent());
                    c.fill(b, 8.0, Rgba::pure_white(0.1 * hot.hover));
                    c.text(label, b, font, winrust_ui::widgets::look::ON_ACCENT, Align::Center);
                } else {
                    c.fill(b, 8.0, Rgba::white(0.08 + 0.05 * hot.hover));
                    c.text(label, b, font, T1, Align::Center);
                }
            });
            ring(c, b, 8.0, hot);
            bx += bw + 8.0;
        }
        if bx + 32.0 > x + w {
            (bx, y) = (x, y + 40.0);
        }
        let b = Rect::new(bx, y, 32.0, 32.0);
        self.more_r = b;
        let hot = f.focusable(ID_MORE, b);
        f.hand();
        f.tip(texts::more());
        c.fill(b, 8.0, Rgba::white(0.08 + 0.05 * hot.hover));
        c.icon(D_DOTS, (b.cx(), b.cy()), 14.0, 3.4, T1, 0.0);
        ring(c, b, 8.0, hot);
        y += 32.0;

        // why the buttons will not do it
        let note = if !self.admin {
            texts::note_admin()
        } else if guard::protected(d) {
            texts::note_protected()
        } else {
            ""
        };
        if !note.is_empty() {
            let nf = Font::new(12.5, 400);
            let lines = c.lines(note, nf, w - 21.0) as f32;
            y += 12.0;
            c.icon(D_LOCK, (x + 6.5, y + 8.5), 13.0, 2.0, T3, 0.0);
            c.text_wrapped(note, Rect::new(x + 21.0, y, w - 21.0, 18.0 * lines), nf, T3, 18.0, 0);
            y += 18.0 * lines;
        }

        // the driver
        y = self.section(c, texts::driver(), x, w, y);
        let drv = d.driver.as_ref();
        let facts: [(&str, String, bool); 5] = [
            (texts::version(), drv.map_or_else(|| texts::not_installed().into(), |x| x.version.clone()), false),
            (texts::date(), driver_day(d), false),
            (texts::provider(), drv.map(|x| x.provider.clone()).filter(|p| !p.is_empty()).unwrap_or_else(|| "—".into()), false),
            (texts::manufacturer(), if d.mfr.is_empty() { texts::unknown().into() } else { d.mfr.clone() }, false),
            (texts::hardware_id(), if d.hw.is_empty() { "—".into() } else { d.hw.clone() }, true),
        ];
        let card = Rect::new(x, y, w, 36.0 * facts.len() as f32);
        c.fill(card, 12.0, Rgba::white(0.045));
        c.ring(card, 12.0, 1.0, Rgba::white(0.05));
        for (k, (key, value, mono)) in facts.iter().enumerate() {
            let row = Rect::new(x, y + 36.0 * k as f32, w, 36.0);
            if k + 1 < facts.len() {
                c.fill(Rect::new(row.x, row.y + row.h - 1.0, row.w, 1.0), 0.0, Rgba::white(0.06));
            }
            let kw = c.measure(key, BODY).ceil();
            c.text(key, Rect::new(row.x + 14.0, row.y, kw + 2.0, row.h), BODY, T2, Align::Start);
            let slot = Rect::new(row.x + row.w - 4.0 - 24.0, row.cy() - 12.0, 24.0, 24.0);
            let vx = row.x + 14.0 + kw + 12.0;
            let room = slot.x - 12.0 - vx;
            if *mono {
                f.item(ID_HW_ROW, row);
                mono_end(c, value, slot.x - 12.0, room, row, T1);
                let hot = f.focusable(ID_COPY, slot);
                f.hand();
                f.tip(texts::copy());
                let shown = if f.hover == Some(ID_HW_ROW) || hot.hover > 0.0 || hot.focus { 1.0 } else { 0.0 };
                c.faded(shown, |c| {
                    c.fill(slot, 6.0, Rgba::white(0.08 * hot.hover));
                    c.icon(D_COPY, (slot.cx(), slot.cy()), 13.0, 2.0, T2.mix(T1, hot.hover), 0.0);
                });
                ring(c, slot, 6.0, hot);
            } else {
                c.text_fit(value, Rect::new(vx, row.y, room.max(0.0), row.h), BODY.tabular(), T1, Align::End);
            }
        }
        y += card.h;

        // what happened to it
        if !d.events.is_empty() {
            y = self.section(c, texts::recent(), x, w, y);
            let n = d.events.len();
            for (k, (when, what)) in d.events.iter().enumerate() {
                let msg = texts::happened(*what);
                let lines = c.lines(&msg, BODY, w - 19.0) as f32;
                let time = when.map(|t| texts::when(t, self.today));
                let ih = 20.0 * lines + if time.is_some() { 20.0 } else { 0.0 } + 12.0;
                if k + 1 < n {
                    c.fill(Rect::new(x + 3.0, y + 14.0, 1.0, ih - 10.0), 0.0, Rgba::white(0.12));
                }
                let warn = matches!(what, model::Happened::Problem(_));
                c.circle(x + 3.5, y + 10.5, 3.5, if warn { WARN } else { Rgba::white(0.3) });
                c.text_wrapped(&msg, Rect::new(x + 19.0, y, w - 19.0, 20.0 * lines), BODY, T1, 20.0, 0);
                if let Some(t) = time {
                    c.text(&t, Rect::new(x + 19.0, y + 20.0 * lines, w - 19.0, 20.0), Font::new(12.0, 400).tabular(), T3, Align::Start);
                }
                y += ih;
            }
        }

        // the Event Viewer
        y += 4.0;
        let label = texts::open_events();
        let lw = c.measure(label, BODY).ceil();
        let b = Rect::new(x, y, lw, 20.0);
        let hot = f.focusable(ID_EVENTS, b);
        f.hand();
        let ink = accent().accent_text();
        c.text(label, b, BODY, ink, Align::Start);
        if hot.hover > 0.0 {
            c.fill(Rect::new(b.x, b.y + 16.0, b.w, 1.0), 0.0, ink.fade(hot.hover));
        }
        ring(c, b, 4.0, hot);
        y += 20.0 + PAD;
        y - r.y
    }

    /// A section's heading (`.sec`): 24 above, 8 below.
    fn section(&self, c: &mut Canvas<'_>, title: &str, x: f32, w: f32, y: f32) -> f32 {
        c.text(title, Rect::new(x, y + 24.0, w, 16.0), Font::new(12.0, 400), T3, Align::Start);
        y + 24.0 + 16.0 + 8.0
    }
}

/// `s` in the fixed-pitch face (12 px), its right end at `right`; what does not fit in `room` ends in an ellipsis.
fn mono_end(c: &mut Canvas<'_>, s: &str, right: f32, room: f32, row: Rect, ink: Rgba) {
    let cell = c.mono_cell(12.0, 1.0).0;
    let fit = (room / cell).floor().max(1.0) as usize;
    let chars: Vec<char> = s.chars().collect();
    let shown: String = if chars.len() > fit { chars[..fit - 1].iter().chain(['…'].iter()).collect() } else { s.to_string() };
    let n = shown.chars().count() as f32;
    c.mono_text(&shown, right - n * cell, row.y, (cell, row.h), 12.0, false, false, ink);
}
