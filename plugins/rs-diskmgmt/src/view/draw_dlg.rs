//! The dialogs as the mockup draws them: a scrim of black at 42 %, a card 440 wide (480 for a resize and a new volume) with 20 of
//! padding and a radius of 16, the title (16/600), the text, what the dialog asks, and its two buttons at the bottom right.
use winrust_ui::frame::{Frame, Motion};
use winrust_ui::gfx::{Align, Canvas, Font, Rect, Rgba};
use winrust_ui::widgets::field;
use winrust_ui::widgets::look::{T1, T2, T3};

use super::dialog::*;
use super::draw::{Btn, btn, btn_width, focus};
use super::look::*;
use super::View;
use crate::layout::Kind;
use crate::ops::Fs;
use crate::{size, texts};

pub fn paint(v: &mut View, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
    let (w, h) = f.size;
    let all = Rect::new(0.0, 0.0, w, h);
    f.item(ID_D_SCRIM, all);
    c.fill(all, 0.0, Rgba::new(0.0, 0.0, 0.0, 0.42));
    let Some(d) = v.dlg.as_mut() else { return };
    let dw = d.width().min(w - 32.0);
    // measured by drawing it nowhere first
    let dh = {
        let mut mo = Motion::default();
        let mut dry = Frame { now: f.now, age: f.age, leaving: 0, hover: None, press: None, size: f.size, opacity: 1.0, mo: &mut mo };
        let mut hh = 0.0;
        let track = d.track;
        c.clipped(Rect::new(0.0, 0.0, 0.0, 0.0), |c| hh = card(d, c, &mut dry, 0.0, 0.0, dw));
        d.track = track;
        hh
    };
    let x = ((w - dw) / 2.0).round();
    let y = ((h - dh) / 2.0).round().max(16.0);
    c.shadow(Rect::new(x, y, dw, dh), 16.0, 16.0, 48.0, Rgba::new(0.0, 0.0, 0.0, 0.35));
    c.fill(Rect::new(x, y, dw, dh), 16.0, MENU_PLATE);
    c.ring(Rect::new(x, y, dw, dh).inset(0.5), 15.5, 1.0, ink(0.08));
    card(d, c, f, x, y, dw);
}

const MENU_PLATE: Rgba = Rgba::pair(0x24252c, 0xffffff);
const PAD: f32 = 20.0;

/// The card's content from `(x, y)`, its height.
fn card(d: &mut Dlg, c: &mut Canvas<'_>, f: &mut Frame<'_>, x: f32, y: f32, w: f32) -> f32 {
    let ix = x + PAD;
    let iw = w - 2.0 * PAD;
    let mut cy = y + PAD;
    let title = d.title();
    let tl = c.lines(&title, Font::new(16.0, 600), iw).max(1) as f32;
    c.text_wrapped(&title, Rect::new(ix, cy, iw, tl * 22.0 + 2.0), Font::new(16.0, 600), T1, 22.0, 0);
    cy += tl * 22.0;
    let text = d.text();
    if !text.is_empty() {
        cy += 8.0;
        let n = c.lines(&text, BODY, iw).max(1) as f32;
        c.text_wrapped(&text, Rect::new(ix, cy, iw, n * 20.0 + 2.0), BODY, T2, 20.0, 0);
        cy += n * 20.0;
    }
    match d.kind {
        DlgKind::Resize => cy = sizes(d, c, f, ix, cy, iw),
        DlgKind::New => {
            cy = sizes(d, c, f, ix, cy, iw);
            cy = letters(d, c, f, ix, cy + 16.0, iw, texts::letter());
            cy = file_systems(d, c, f, ix, cy + 16.0, iw);
            cy += 16.0;
            label_row(c, ix, cy, texts::label());
            cy += 22.0;
            field::field(c, f, ID_D_TEXT, Rect::new(ix, cy, iw, 32.0), &mut d.text, texts::up_to_32());
            cy += 32.0;
        }
        DlgKind::Letter => cy = letters(d, c, f, ix, cy + 16.0, iw, texts::free_letters()),
        DlgKind::Label => {
            cy += 16.0;
            field::field(c, f, ID_D_TEXT, Rect::new(ix, cy, iw, 32.0), &mut d.text, texts::up_to_32());
            cy += 32.0;
        }
        DlgKind::Delete | DlgKind::Format => {}
    }
    if matches!(d.kind, DlgKind::Resize | DlgKind::Delete)
        && d.part.kind == Kind::Volume
        && let Some(l) = d.part.letter
    {
        cy += 16.0;
        let s = texts::confirm_letter(l);
        let n = c.lines(&s, BODY, iw).max(1) as f32;
        c.text_wrapped(&s, Rect::new(ix, cy, iw, n * 20.0 + 2.0), BODY, T2, 20.0, 0);
        cy += n * 20.0 + 8.0;
        field::field(c, f, ID_D_CONFIRM, Rect::new(ix, cy, 64.0, 32.0), &mut d.confirm, "");
        cy += 32.0;
    }
    // the buttons
    cy += 20.0;
    let ok = d.ok_label();
    let kind = if d.danger() {
        Btn::Danger
    } else if d.quiet() {
        Btn::Quiet
    } else {
        Btn::Primary
    };
    let ow = btn_width(c, &ok, kind);
    let cw = btn_width(c, texts::cancel(), Btn::Quiet);
    let right = ix + iw;
    btn(c, f, ID_D_OK, Rect::new(right - ow, cy, ow, 32.0), &ok, kind, !d.ok_enabled());
    btn(c, f, ID_D_CANCEL, Rect::new(right - ow - 8.0 - cw, cy, cw, 32.0), texts::cancel(), Btn::Quiet, false);
    cy += 32.0 + PAD;
    cy - y
}

fn label_row(c: &mut Canvas<'_>, x: f32, y: f32, s: &str) {
    c.text(s, Rect::new(x, y, 300.0, 16.0), SMALL, T3, Align::Start);
}

/// The preview of the new layout, the slider and the size field (resize, new volume), from `y`; where it ends.
fn sizes(d: &mut Dlg, c: &mut Canvas<'_>, f: &mut Frame<'_>, x: f32, y: f32, w: f32) -> f32 {
    let mut y = y + 16.0;
    let range = match &d.bounds {
        None => {
            c.text_wrapped(texts::asking_bounds(), Rect::new(x, y, w, 40.0), NOTE, T3, 18.0, 2);
            return y + 18.0;
        }
        Some(Err(e)) => {
            let s = texts::bounds_failed(e);
            let n = c.lines(&s, NOTE, w).max(1) as f32;
            c.text_wrapped(&s, Rect::new(x, y, w, n * 18.0 + 2.0), NOTE, winrust_ui::widgets::look::RED, 18.0, 0);
            return y + n * 18.0;
        }
        Some(Ok(r)) => *r,
    };
    let (lo, hi) = size::gb_range(range.0, range.1);
    let bytes = d.bytes().unwrap_or(d.part.size);
    let h = hue(if d.kind == DlgKind::New { d.letter } else { d.part.letter });
    // the preview: the volume (or the new one) and what stays unallocated, 28 high
    let whole = if d.kind == DlgKind::New { d.part.size } else { d.part.size + d.after };
    let vol_w = if whole == 0 { w } else { (w * (bytes as f64 / whole as f64) as f32).clamp(4.0, w) };
    let bar = Rect::new(x, y, w, 28.0);
    let (plate, used) = seg_vol(h, false, 0.0);
    c.fill(Rect::new(x, y, vol_w, 28.0), 6.0, plate);
    if let Some(u) = d.part.used.filter(|_| d.kind == DlgKind::Resize && bytes > 0) {
        let uw = vol_w * (u as f64 / bytes as f64).min(1.0) as f32;
        c.clipped(Rect::new(x, y, uw, 28.0), |c| c.fill(Rect::new(x, y, vol_w, 28.0), 6.0, used));
    }
    c.ring(Rect::new(x, y, vol_w, 28.0).inset(0.75), 5.25, 1.5, seg_ring(h));
    if vol_w + 2.0 < w {
        let fr = Rect::new(x + vol_w + 2.0, y, w - vol_w - 2.0, 28.0);
        c.ring(fr.inset(0.5), 5.5, 1.0, ink(0.14));
        c.clipped(fr, |c| {
            let mut sx = fr.x - fr.h;
            while sx < fr.x + fr.w {
                c.line(sx, fr.y + fr.h, sx + fr.h, fr.y, 5.0, ink(0.07));
                sx += 14.0;
            }
        });
    }
    let _ = bar;
    y += 28.0 + 8.0;
    // its legend
    let rest = whole.saturating_sub(bytes);
    let left = match d.kind {
        DlgKind::New => texts::legend_new(d.letter.unwrap_or('?'), &size::text(bytes)),
        _ => format!("{} · {}", View::name(&d.part), size::text(bytes)),
    };
    let right = if d.kind == DlgKind::New { texts::legend_left(&size::text(rest)) } else { texts::legend_free(&size::text(rest)) };
    let rw = c.measure(&right, SMALL.tabular()).ceil();
    c.text_fit(&left, Rect::new(x, y, w - rw - 12.0, 16.0), SMALL.tabular(), T2, Align::Start);
    if rest > 0 {
        c.text(&right, Rect::new(x + w - rw, y, rw, 16.0), SMALL.tabular(), T3, Align::Start);
    }
    y += 16.0 + 16.0;
    // the slider: a track of 4, a thumb of 16
    let tr = Rect::new(x + 8.0, y, w - 16.0, 16.0);
    d.track = (tr.x, tr.w);
    let t = if hi > lo { (d.gb_now() - lo) as f32 / (hi - lo) as f32 } else { 1.0 };
    let hot = f.focusable(ID_D_SLIDER, Rect::new(x, y - 6.0, w, 28.0));
    f.hand();
    c.fill(Rect::new(tr.x, tr.cy() - 2.0, tr.w, 4.0), 2.0, ink(0.14));
    c.fill(Rect::new(tr.x, tr.cy() - 2.0, tr.w * t, 4.0), 2.0, accent());
    let tx = tr.x + tr.w * t;
    c.circle(tx, tr.cy(), 8.0 + hot.press, Rgba::pure_white(1.0));
    c.ring(Rect::new(tx - 8.0, tr.cy() - 8.0, 16.0, 16.0), 8.0, 1.0, Rgba::new(0.0, 0.0, 0.0, 0.18));
    if hot.focus {
        c.ring(Rect::new(tx - 11.0, tr.cy() - 11.0, 22.0, 22.0), 11.0, 2.0, winrust_ui::widgets::look::focus_ring());
    }
    y += 16.0 + 16.0;
    // the field in GB, the ends as links
    field::field(c, f, ID_D_SIZE, Rect::new(x, y, 104.0, 32.0), &mut d.size, "");
    c.text(size::gb_unit(), Rect::new(x + 112.0, y, 40.0, 32.0), BODY, T2, Align::Start);
    let max_s = if d.kind == DlgKind::New { texts::all_of_it(&size::text(range.1)) } else { texts::maximum(&size::text(range.1)) };
    let min_s = texts::minimum(&size::text(range.0));
    let mw = c.measure(&max_s, SMALL.tabular()).ceil();
    let nw = c.measure(&min_s, SMALL.tabular()).ceil();
    let r_max = Rect::new(x + w - mw, y, mw, 32.0);
    link(c, f, ID_D_MAX, r_max, &max_s);
    if d.kind == DlgKind::Resize {
        link(c, f, ID_D_MIN, Rect::new(r_max.x - 16.0 - nw, y, nw, 32.0), &min_s);
    }
    y + 32.0
}

fn link(c: &mut Canvas<'_>, f: &mut Frame<'_>, id: winrust_ui::frame::Id, r: Rect, s: &str) {
    let hot = f.focusable(id, r);
    f.hand();
    c.text(s, r, SMALL.tabular(), accent().mix(T1, 0.25 * hot.hover), Align::Start);
    focus(c, r.inset(-2.0), 4.0, hot.focus);
}

/// The free letters as a grid of 32 × 32, 4 apart.
fn letters(d: &mut Dlg, c: &mut Canvas<'_>, f: &mut Frame<'_>, x: f32, y: f32, w: f32, title: &str) -> f32 {
    label_row(c, x, y, title);
    let y = y + 22.0;
    let per = ((w + 4.0) / 36.0).floor().max(1.0) as usize;
    let cell = c.mono_cell(13.0, 1.0);
    for (i, l) in d.letters.iter().enumerate() {
        let r = Rect::new(x + (i % per) as f32 * 36.0, y + (i / per) as f32 * 36.0, 32.0, 32.0);
        let hot = f.focusable(ID_D_LETTER + i as winrust_ui::frame::Id, r);
        f.hand();
        let on = d.letter == Some(*l);
        c.fill(r, 8.0, if on { accent() } else { ink(0.06 + 0.06 * hot.hover) });
        let s = l.to_string();
        let col = if on { winrust_ui::widgets::look::ON_ACCENT } else { T1 };
        c.mono_text(&s, r.cx() - cell.0 / 2.0, r.cy() - cell.1 / 2.0, cell, 13.0, true, false, col);
        focus(c, r, 8.0, hot.focus);
    }
    let rows = d.letters.len().div_ceil(per).max(1) as f32;
    y + rows * 36.0 - 4.0
}

/// NTFS, exFAT, FAT32 as one segmented control.
fn file_systems(d: &mut Dlg, c: &mut Canvas<'_>, f: &mut Frame<'_>, x: f32, y: f32, w: f32) -> f32 {
    label_row(c, x, y, texts::f_fs());
    let y = y + 22.0;
    let whole = Rect::new(x, y, w, 32.0);
    c.fill(whole, 8.0, ink(0.06));
    let sw = (w - 4.0) / Fs::ALL.len() as f32;
    for (i, fs) in Fs::ALL.iter().enumerate() {
        let r = Rect::new(x + 2.0 + i as f32 * sw, y + 2.0, sw, 28.0);
        let hot = f.focusable(ID_D_FS + i as winrust_ui::frame::Id, r);
        f.hand();
        let on = d.fs == *fs;
        if on {
            c.fill(r, 6.0, MENU_PLATE);
            c.ring(r.inset(0.5), 5.5, 1.0, ink(0.08));
        } else if hot.hover > 0.0 {
            c.fill(r, 6.0, ink(0.04 * hot.hover));
        }
        c.text(fs.name(), r, if on { STRONG } else { BODY }, if on { T1 } else { T2 }, Align::Center);
        focus(c, r, 6.0, hot.focus);
    }
    y + 32.0
}
