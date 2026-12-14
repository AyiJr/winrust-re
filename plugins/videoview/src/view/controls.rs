//! Step 2.1. The bottom controls (`VP:168-205`): the gradient, the seek bar with its preview bubble and A-B marks, and the row of
//! buttons: the time and the chapter at the left, the transport in the middle, and at the right the volume, the speed, subtitles and
//! audio, the queue, the mini player, full screen and More.
//!
//! `draw` paints into `lay.controls` (`None`: no video, or the mini player), faded and slid by `lay.ui`; `look::controls` and
//! `look::seekbar` have the numbers, `seek` the bar's arithmetic, `art.preview` the preview's frame. `hit` maps the pointer on the
//! bar to `Cmd::BarDown` / `BarDrag` / `BarUp` / `BarHover`, on the volume slider to `Cmd::SetVolume`, and a click on a button to
//! its command. Where everything is comes from `bar` and `row`, which both use.
use std::cell::Cell;

use winrust_ui::{
    frame::{Frame, Hot, Id},
    gfx::{Align, Canvas, Font, Rect, Rgba, Sample, Xf},
};

use super::{Art, Ev, Layout, ids};
use crate::look::{self, controls as lk, icon, seekbar as sb};
use crate::model::Player;
use crate::types::{Chapter, Cmd, Pop, Secs, Side, Stand, rule};
use crate::{seek, time};

// The items, as `ids::CONTROLS + n`, in the order they are drawn.
const BAR: Id = 0;
const TIME: Id = 1;
const PREV: Id = 2;
const BACK: Id = 3;
const PLAY: Id = 4;
const FORWARD: Id = 5;
const NEXT: Id = 6;
const MUTE: Id = 7;
const VOLUME: Id = 8;
const SPEED: Id = 9;
const SUBS: Id = 10;
const QUEUE: Id = 11;
const MINI: Id = 12;
const FULL: Id = 13;
const MORE: Id = 14;

// The tweens kept under the bar's id, beside the two `Frame::item` keeps there.
const SLOT_FADE: u8 = 2;
const SLOT_SLIDE: u8 = 3;
const SLOT_GROW: u8 = 4;
const SLOT_KNOB: u8 = 5;

// look: a line of text is this many times its font size high (Inter's `line-height: normal`); the preview's label and the letters
// of the A-B marks are stacked by it.
const LINE: f32 = 1.21;
// look: the middle of a digit is this far above its baseline, in em: the "10" of the jump arrows is placed by its baseline (`VP:188`).
const DIGIT_MID: f32 = 0.364;

thread_local! {
    /// The speed label's width as the last frame drew it. It is text ("1×", "0,75×"), so only `draw` can measure it, and the volume
    /// slider stands to its left: `hit` needs it to know where the slider is.
    static SPEED_W: Cell<f32> = const { Cell::new(lk::TEXT_MIN_W) };
}

/// The seek bar's row: all the width between the paddings, `look::seekbar::ROW_H` high, under the top padding.
fn bar(ctl: Rect) -> Rect {
    Rect::new(ctl.x + lk::PAD_SIDE, ctl.y + lk::PAD_TOP, ctl.w - 2.0 * lk::PAD_SIDE, sb::ROW_H)
}

/// Where the parts of the buttons' row are.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Row {
    /// The room of the time button and the chapter.
    left: Rect,
    /// Previous, back 10 s, play, forward 10 s, next.
    mid: [Rect; 5],
    mute: Rect,
    /// The volume slider's track.
    volume: Rect,
    speed: Rect,
    /// Subtitles and audio, queue, mini player, full screen, More.
    right: [Rect; 5],
}

/// The row of the controls in `ctl` with a speed label `speed_w` wide: the mockup's grid `1fr auto 1fr` (`VP:181`). The transport
/// stands in the middle while the right group fits in its half; in a narrower window the right group keeps its width and the
/// left one gives way.
fn row(ctl: Rect, speed_w: f32) -> Row {
    let y = ctl.y + lk::PAD_TOP + sb::ROW_H + lk::ROW_TOP;
    let cy = y + lk::ROW_H / 2.0;
    let square = |x: f32, d: f32| Rect::new(x, cy - d / 2.0, d, d);
    let (x0, w) = (ctl.x + lk::PAD_SIDE, ctl.w - 2.0 * lk::PAD_SIDE);

    let mut x = x0 + w;
    let mut right = [Rect::default(); 5];
    for r in right.iter_mut().rev() {
        x -= lk::BUTTON;
        *r = square(x, lk::BUTTON);
        x -= lk::RIGHT_GAP;
    }
    x -= speed_w;
    let speed = Rect::new(x, cy - lk::BUTTON / 2.0, speed_w, lk::BUTTON);
    x -= lk::RIGHT_GAP + lk::VOLUME_MARGIN.1 + lk::VOLUME_W;
    let volume = Rect::new(x, cy - lk::VOLUME_H / 2.0, lk::VOLUME_W, lk::VOLUME_H);
    x -= lk::VOLUME_MARGIN.0 + lk::RIGHT_GAP + lk::BUTTON;
    let mute = square(x, lk::BUTTON);
    let right_w = x0 + w - x;

    let mid_w = 4.0 * lk::BUTTON + lk::PLAY + 4.0 * lk::MID_GAP;
    let free = w - mid_w - 2.0 * lk::GROUP_GAP;
    let left_w = if free / 2.0 >= right_w { free / 2.0 } else { (free - right_w).max(0.0) };
    let mut x = x0 + left_w + lk::GROUP_GAP;
    let mut mid = [Rect::default(); 5];
    for (i, r) in mid.iter_mut().enumerate() {
        let d = if i == 2 { lk::PLAY } else { lk::BUTTON };
        *r = square(x, d);
        x += d + lk::MID_GAP;
    }
    Row { left: Rect::new(x0, y, left_w, lk::ROW_H), mid, mute, volume, speed, right }
}

fn chapters(p: &Player) -> &[Chapter] {
    p.media.as_ref().map_or(&[], |m| &m.chapters)
}

/// The position as the controls show it: never past the end of a file whose length is known (`VP:390`).
fn position(p: &Player) -> Secs {
    if p.duration > 0.0 { p.t.min(p.duration) } else { p.t }.max(0.0)
}

/// The time button's two parts: the time played or left, and the file's length after a slash (`VP:183`, `VP:550`).
fn clock(p: &Player) -> (String, String) {
    let t = position(p);
    (if p.remaining { time::remaining(t, p.duration) } else { time::time(t) }, format!("\u{a0}/ {}", time::time(p.duration)))
}

/// How far the file is buffered: the lighter part of the bar ahead of the position. The end of the engine's stretch that holds the
/// position (the stretches come sorted and apart); nothing for a file that is not on the network, and nothing past the file's end.
fn buffered_until(p: &Player) -> Secs {
    if !p.media.as_ref().is_some_and(|m| m.network) {
        return 0.0;
    }
    let t = position(p);
    p.buffered.iter().find(|&&(a, b)| a <= t && t <= b).map_or(0.0, |&(_, b)| if p.duration > 0.0 { b.min(p.duration) } else { b })
}

/// The slider's value under the pointer at `x`: 0 at the track's left end, 100 at its right one.
fn volume_at(x: f32, track: Rect) -> u8 {
    ((x - track.x) / track.w * 100.0).round().clamp(0.0, 100.0) as u8
}

fn line(f: Font) -> f32 {
    (f.size * LINE).round()
}

fn middle(r: Rect) -> (f32, f32) {
    (r.cx(), r.cy())
}

/// Names an item of the controls while they take the pointer (hidden or fading out they take nothing, `VP:542`), with the hand
/// over it and its hint: the text, and the key in brackets when it has one.
fn item(f: &mut Frame<'_>, live: bool, n: Id, r: Rect, tip: (&str, &str)) -> Hot {
    if !live {
        return Hot::default();
    }
    let hot = f.focusable(ids::CONTROLS + n, r);
    f.hand();
    match tip {
        ("", _) => {}
        (text, "") => f.tip(text.to_owned()),
        (text, key) => f.tip(format!("{text} ({key})")),
    }
    hot
}

fn focus_ring(c: &mut Canvas<'_>, hot: Hot, r: Rect, radius: f32) {
    if hot.focus {
        let out = look::FOCUS_OFFSET + look::FOCUS_W;
        c.ring(r.inset(-out), radius + out, look::FOCUS_W, look::focus_ring());
    }
}

/// A `.cb` button of the row (`VP:21-24`).
struct Button {
    n: Id,
    r: Rect,
    /// Pressed in: its menu is open, its panel shows, the sound is off.
    on: bool,
    /// Its opacity: Previous and Next at an end of the queue are dimmed.
    dim: f32,
    tip: (&'static str, &'static str),
}

/// Draws the button's plate and then `body` with the colour of its glyph, all of it a little smaller while it is held.
fn button(c: &mut Canvas<'_>, f: &mut Frame<'_>, live: bool, b: &Button, body: impl FnOnce(&mut Canvas<'_>, Rgba)) {
    let hot = item(f, live, b.n, b.r, b.tip);
    let (bg, ink) = if b.on { (lk::BG_ON, lk::ICON_HOVER) } else { (lk::BG_HOVER.fade(hot.hover), lk::ICON.mix(lk::ICON_HOVER, hot.hover)) };
    let k = 1.0 - (1.0 - lk::PRESS_SCALE) * hot.press;
    c.transformed(b.r.cx(), b.r.cy(), k, 0.0, 0.0, |c| {
        c.fill(b.r, lk::BUTTON_RADIUS, bg.fade(b.dim));
        body(c, ink.fade(b.dim));
    });
    focus_ring(c, hot, b.r, lk::BUTTON_RADIUS);
}

/// A `.gl` plate (`VP:46`), without the blur (PLAN 2.4, item 54).
fn glass(c: &mut Canvas<'_>, r: Rect, radius: f32) {
    use look::glass::{BG, RING, SHADOW};
    c.shadow(r, radius, SHADOW.dy, SHADOW.blur, SHADOW.c);
    c.fill(r, radius, BG);
    c.ring(r.inset(-1.0), radius + 1.0, 1.0, RING);
}

pub fn draw(c: &mut Canvas<'_>, f: &mut Frame<'_>, lay: &Layout, p: &Player, art: &Art) {
    let Some(ctl) = lay.controls else { return };
    let shown = f32::from(lay.ui);
    let opacity = f.tween(ids::CONTROLS + BAR, SLOT_FADE, shown, look::top::FADE_MS, look::EASE_CSS);
    let slide = (1.0 - f.tween(ids::CONTROLS + BAR, SLOT_SLIDE, shown, look::top::SLIDE_MS, look::EASE)) * lk::SLIDE;
    if opacity <= 0.001 {
        return;
    }
    let ctl = ctl.shift(0.0, slide);
    c.faded(opacity, |c| {
        c.gradient_angle(ctl, 0.0, 180.0, &lk::SCRIM);
        draw_bar(c, f, ctl, p, art, lay.ui);
        draw_row(c, f, ctl, p, lay.ui);
    });
}

fn draw_bar(c: &mut Canvas<'_>, f: &mut Frame<'_>, ctl: Rect, p: &Player, art: &Art, live: bool) {
    let bar = bar(ctl);
    let hot = item(f, live, BAR, bar, ("", ""));
    focus_ring(c, hot, bar, sb::RADIUS);
    let id = ids::CONTROLS + BAR;
    // a preview that shows means the pointer is on the bar, whoever put it there
    let held = f.hover == Some(id) || f.press == Some(id) || p.dragging || p.hover.is_some();
    let grow = f.tween(id, SLOT_GROW, f32::from(held), sb::GROW_MS, look::EASE_CSS);
    let knob = f.tween(id, SLOT_KNOB, f32::from(held), sb::GROW_MS, look::EASE);

    let (t, duration) = (position(p), p.duration);
    let segs = seek::segments(chapters(p), duration, bar.w);
    let h = sb::TRACK + (sb::TRACK_HOVER - sb::TRACK) * grow;
    let radius = sb::RADIUS.min(h / 2.0);
    let hover_t = p.hover.map(|h| f64::from(h) * duration);
    let buffered = buffered_until(p);
    for s in &segs {
        let r = Rect::new(bar.x + s.x, bar.cy() - h / 2.0, s.w, h);
        c.fill(r, radius, sb::BG);
        // each layer is the segment's own shape cut at its share, as `overflow: hidden` cuts the mockup's
        let mut part = |until: Secs, colour: Rgba| {
            let w = s.w * s.fill(until);
            if w > 0.0 {
                c.clipped(Rect::new(r.x, r.y, w, r.h), |c| c.fill(r, radius, colour));
            }
        };
        part(buffered, sb::BUFFERED);
        if let Some(ht) = hover_t.filter(|&ht| ht > t) {
            part(ht, sb::HOVER);
        }
        part(t, look::accent());
    }

    if let Some(ab) = p.ab {
        for (at, letter) in [(Some(ab.a), "A"), (ab.b, "B")] {
            let Some(at) = at else { continue };
            let x = bar.x + seek::x_at(&segs, at);
            let mark = Rect::new(x - sb::MARK_SIZE.0 / 2.0, bar.y + sb::MARK_TOP, sb::MARK_SIZE.0, sb::MARK_SIZE.1);
            c.fill(mark, sb::MARK_SIZE.0 / 2.0, sb::MARK);
            c.text(letter, Rect::new(x - 10.0, mark.y - sb::MARK_LABEL_UP, 20.0, line(sb::MARK_FONT)), sb::MARK_FONT, sb::MARK, Align::Center);
        }
    }

    if knob > 0.001 {
        let (x, r) = (bar.x + seek::x_at(&segs, t), sb::KNOB / 2.0 * knob);
        c.shadow(Rect::new(x - r, bar.cy() - r, 2.0 * r, 2.0 * r), r, sb::KNOB_SHADOW.dy, sb::KNOB_SHADOW.blur, sb::KNOB_SHADOW.c);
        c.circle(x, bar.cy(), r, look::on(1.0));
    }

    if let Some(ht) = hover_t {
        draw_preview(c, bar, bar.x + seek::preview_left(seek::x_at(&segs, ht), bar.w), &time::time(ht), seek::chapter_at(chapters(p), ht), art);
    }
}

/// The preview over the bar (`VP:177`), centred at `cx`: the frame, and under it a glass label with the time and the chapter. The
/// label's bottom is `PREVIEW_BOTTOM` over the row's.
fn draw_preview(c: &mut Canvas<'_>, bar: Rect, cx: f32, time: &str, chapter: &str, art: &Art) {
    let (time_w, chapter_w) = (c.measure(time, sb::LABEL_TIME), c.measure(chapter, sb::LABEL_CHAPTER).min(sb::LABEL_CHAPTER_W));
    let w = (time_w.max(chapter_w) + 2.0 * sb::LABEL_PAD.0).min(sb::PREVIEW.0);
    let (time_h, chapter_h) = (line(sb::LABEL_TIME), line(sb::LABEL_CHAPTER));
    let h = 2.0 * sb::LABEL_PAD.1 + time_h + if chapter.is_empty() { 0.0 } else { sb::LABEL_GAP + chapter_h };
    let label = Rect::new(cx - w / 2.0, bar.y + bar.h - sb::PREVIEW_BOTTOM - h, w, h);
    let frame = Rect::new(cx - sb::PREVIEW.0 / 2.0, label.y - sb::PREVIEW_GAP - sb::PREVIEW.1, sb::PREVIEW.0, sb::PREVIEW.1);

    c.shadow(frame, sb::PREVIEW_RADIUS, sb::PREVIEW_SHADOW.dy, sb::PREVIEW_SHADOW.blur, sb::PREVIEW_SHADOW.c);
    let (ring_w, ring) = sb::PREVIEW_RING;
    c.ring(frame.inset(-ring_w), sb::PREVIEW_RADIUS + ring_w, ring_w, ring);
    c.fill(frame, sb::PREVIEW_RADIUS, sb::PREVIEW_BG);
    if let Some(pic) = art.preview.as_ref().filter(|pic| pic.w > 0.0 && pic.h > 0.0) {
        // the whole frame covered, the overflow cut (`object-fit: cover`)
        let k = (frame.w / pic.w).max(frame.h / pic.h);
        let dst = Rect::new(frame.cx() - pic.w * k / 2.0, frame.cy() - pic.h * k / 2.0, pic.w * k, pic.h * k);
        c.masked(frame, sb::PREVIEW_RADIUS, Xf::NONE, |c| c.picture_in(pic, dst, 0.0, 1.0, Sample::Linear));
    }

    glass(c, label, sb::LABEL_RADIUS);
    c.text(time, Rect::new(label.x, label.y + sb::LABEL_PAD.1, w, time_h), sb::LABEL_TIME, look::glass::TEXT, Align::Center);
    if !chapter.is_empty() {
        let r = Rect::new(label.x + sb::LABEL_PAD.0, label.y + sb::LABEL_PAD.1 + time_h + sb::LABEL_GAP, w - 2.0 * sb::LABEL_PAD.0, chapter_h);
        c.text_fit(chapter, r, sb::LABEL_CHAPTER, sb::LABEL_CHAPTER_COLOR, Align::Center);
    }
}

/// "10" inside a jump arrow drawn about `mid`: `x` is the middle of the text in icon units (`VP:188`, `VP:190`).
fn ten(c: &mut Canvas<'_>, mid: (f32, f32), x: f32, ink: Rgba) {
    let k = lk::JUMP_ICON.0 / 24.0;
    let (mx, my) = (mid.0 + (x - 12.0) * k, mid.1 + (lk::JUMP_TEXT_BASELINE - DIGIT_MID * lk::JUMP_TEXT - 12.0) * k);
    c.text("10", Rect::new(mx - 12.0, my - 6.0, 24.0, 12.0), Font::new(lk::JUMP_TEXT * k, 700), ink, Align::Center);
}

fn draw_row(c: &mut Canvas<'_>, f: &mut Frame<'_>, ctl: Rect, p: &Player, live: bool) {
    let speed_text = time::speed(p.speed, lang!());
    let speed_w = (c.measure(&speed_text, lk::TEXT_FONT) + 2.0 * lk::TEXT_PAD).max(lk::TEXT_MIN_W);
    SPEED_W.set(speed_w);
    let row = row(ctl, speed_w);
    let plain = |n: Id, r: Rect, tip: (&'static str, &'static str)| Button { n, r, on: false, dim: 1.0, tip };

    // the time, and the chapter beside it; in a window too narrow for the time button the group is left out
    let (played, total) = clock(p);
    let (played_w, total_w) = (c.measure(&played, lk::TIME_FONT), c.measure(&total, lk::TIME_TOTAL_FONT));
    let time_w = (played_w + total_w + 2.0 * lk::TIME_PAD).max(lk::TEXT_MIN_W);
    if time_w <= row.left.w {
        let r = Rect::new(row.left.x, row.left.cy() - lk::BUTTON / 2.0, time_w, lk::BUTTON);
        let tip = t!(
            "Показывать прошедшее или оставшееся время",
            "Switch between elapsed and remaining time",
            ja: "経過時間と残り時間を切り替え",
            pt: "Alternar entre tempo decorrido e restante",
            zh: "切换已播放时间和剩余时间"
        );
        button(c, f, live, &plain(TIME, r, (tip, "")), |c, ink| {
            let x = r.cx() - (played_w + total_w) / 2.0;
            c.text(&played, Rect::new(x, r.y, played_w + 2.0, r.h), lk::TIME_FONT, ink, Align::Start);
            c.text(&total, Rect::new(x + played_w, r.y, total_w + 2.0, r.h), lk::TIME_TOTAL_FONT, ink.fade(lk::TIME_TOTAL_OPACITY), Align::Start);
        });
        let chapter = seek::chapter_at(chapters(p), position(p));
        let x = r.x + r.w + lk::LEFT_GAP;
        let room = row.left.x + row.left.w - x - lk::CHAPTER_DOT - lk::CHAPTER_GAP;
        if !chapter.is_empty() && room > 0.0 {
            c.circle(x + lk::CHAPTER_DOT / 2.0, r.cy(), lk::CHAPTER_DOT / 2.0, lk::CHAPTER_COLOR);
            c.text_fit(chapter, Rect::new(x + lk::CHAPTER_DOT + lk::CHAPTER_GAP, r.y, room, r.h), lk::CHAPTER_FONT, lk::CHAPTER_COLOR, Align::Start);
        }
    }

    // the transport
    let [prev, back, play, forward, next] = row.mid;
    let dim = |lit: bool| if lit { 1.0 } else { lk::DISABLED };
    let tip = (t!("Предыдущее", "Previous", ja: "前へ", pt: "Anterior", zh: "上一个"), "P");
    button(c, f, live, &Button { dim: dim(p.prev_enabled()), ..plain(PREV, prev, tip) }, |c, ink| c.glyph(icon::PREV, middle(prev), lk::SKIP_GLYPH, ink));
    let tip = (t!("Назад на 10 с", "Back 10 s", ja: "10 秒戻る", pt: "Recuar 10 s", zh: "后退 10 秒"), "←");
    button(c, f, live, &plain(BACK, back, tip), |c, ink| {
        c.icon(icon::BACK, middle(back), lk::JUMP_ICON.0, lk::JUMP_ICON.1, ink, 0.0);
        ten(c, middle(back), lk::JUMP_TEXT_X.0, ink);
    });
    let (glyph, tip) = if p.ended {
        (icon::REPLAY, t!("Смотреть снова", "Replay", ja: "もう一度見る", pt: "Ver de novo", zh: "重新播放"))
    } else if p.playing {
        (icon::PAUSE, t!("Пауза", "Pause", ja: "一時停止", pt: "Pausar", zh: "暂停"))
    } else {
        (icon::PLAY, t!("Смотреть", "Play", ja: "再生", pt: "Reproduzir", zh: "播放"))
    };
    let hot = item(f, live, PLAY, play, (tip, "Space"));
    let hovered = 1.0 + (lk::PLAY_HOVER_SCALE - 1.0) * hot.hover;
    c.transformed(play.cx(), play.cy(), hovered + (lk::PLAY_PRESS_SCALE - hovered) * hot.press, 0.0, 0.0, |c| {
        c.circle(play.cx(), play.cy(), lk::PLAY / 2.0, lk::PLAY_BG);
        c.glyph(glyph, middle(play), lk::PLAY_GLYPH, look::ON_WHITE);
    });
    focus_ring(c, hot, play, lk::PLAY / 2.0);
    let tip = (t!("Вперёд на 10 с", "Forward 10 s", ja: "10 秒進む", pt: "Avançar 10 s", zh: "前进 10 秒"), "→");
    button(c, f, live, &plain(FORWARD, forward, tip), |c, ink| {
        c.icon(icon::FORWARD, middle(forward), lk::JUMP_ICON.0, lk::JUMP_ICON.1, ink, 0.0);
        ten(c, middle(forward), lk::JUMP_TEXT_X.1, ink);
    });
    let tip = (t!("Следующее", "Next", ja: "次へ", pt: "Seguinte", zh: "下一个"), "N");
    button(c, f, live, &Button { dim: dim(p.next_enabled()), ..plain(NEXT, next, tip) }, |c, ink| c.glyph(icon::NEXT, middle(next), lk::SKIP_GLYPH, ink));

    // the volume: the button is pressed in while there is no sound (`VP:552`)
    let loud = !p.mute && p.volume > 0;
    let (glyph, tip) = if loud {
        (if p.volume < 50 { icon::VOLUME_LOW } else { icon::VOLUME_HIGH }, t!("Выключить звук", "Mute", ja: "ミュート", pt: "Silenciar", zh: "静音"))
    } else {
        (icon::VOLUME_OFF, t!("Включить звук", "Unmute", ja: "ミュート解除", pt: "Ativar som", zh: "取消静音"))
    };
    let side_icon = |c: &mut Canvas<'_>, d: &'static str, r: Rect, ink: Rgba| c.icon(d, middle(r), lk::SIDE_ICON.0, lk::SIDE_ICON.1, ink, 0.0);
    button(c, f, live, &Button { on: !loud, ..plain(MUTE, row.mute, (tip, "M")) }, |c, ink| side_icon(c, glyph, row.mute, ink));
    let track = row.volume;
    if live {
        f.item(ids::CONTROLS + VOLUME, Rect::new(track.x, track.y - lk::VOLUME_REACH, track.w, track.h + 2.0 * lk::VOLUME_REACH));
        f.hand();
    }
    let filled = track.w * if loud { f32::from(p.volume) / 100.0 } else { 0.0 };
    c.fill(track, lk::VOLUME_H / 2.0, lk::VOLUME_TRACK);
    c.fill(Rect::new(track.x, track.y, filled, track.h), lk::VOLUME_H / 2.0, lk::VOLUME_FILL);
    let r = lk::VOLUME_KNOB / 2.0;
    c.shadow(Rect::new(track.x + filled - r, track.cy() - r, 2.0 * r, 2.0 * r), r, lk::VOLUME_KNOB_SHADOW.dy, lk::VOLUME_KNOB_SHADOW.blur, lk::VOLUME_KNOB_SHADOW.c);
    c.circle(track.x + filled, track.cy(), r, lk::VOLUME_FILL);

    // the speed, and the rest
    let tip = (t!("Скорость", "Speed", ja: "速度", pt: "Velocidade", zh: "速度"), "");
    button(c, f, live, &Button { on: p.pop == Some(Pop::Speed), ..plain(SPEED, row.speed, tip) }, |c, ink| {
        let ink = if p.speed == 1.0 { ink } else { lk::ICON_HOVER };
        c.text(&speed_text, row.speed, lk::TEXT_FONT, ink, Align::Center);
    });
    let [subs, queue, mini, full, more] = row.right;
    let tip = (t!("Субтитры и звук", "Subtitles and audio", ja: "字幕と音声", pt: "Legendas e áudio", zh: "字幕和音频"), "C");
    button(c, f, live, &Button { on: p.pop == Some(Pop::Subs), ..plain(SUBS, subs, tip) }, |c, ink| {
        side_icon(c, icon::SUBS, subs, ink);
        if p.sub.is_some() {
            let (w, h) = lk::SUBS_MARK;
            c.fill(Rect::new(subs.cx() - w / 2.0, subs.y + subs.h - lk::SUBS_MARK_BOTTOM - h, w, h), h / 2.0, look::accent());
        }
    });
    let tip = (t!("Очередь", "Queue", ja: "キュー", pt: "Fila", zh: "队列"), "Q");
    button(c, f, live, &Button { on: p.side.is_some(), ..plain(QUEUE, queue, tip) }, |c, ink| {
        side_icon(c, icon::QUEUE, queue, ink);
        c.glyph(icon::QUEUE_FILL, middle(queue), lk::SIDE_ICON.0, ink);
    });
    let tip = (t!("Мини-плеер", "Mini player", ja: "ミニプレーヤー", pt: "Mini leitor", zh: "迷你播放器"), "Ctrl+M");
    button(c, f, live, &plain(MINI, mini, tip), |c, ink| {
        side_icon(c, icon::MINI, mini, ink);
        c.glyph(icon::MINI_FILL, middle(mini), lk::SIDE_ICON.0, ink);
    });
    let is_full = p.stand == Stand::Full;
    let (glyph, tip) = if is_full {
        (icon::FULL_EXIT, t!("Выйти из полноэкранного режима", "Exit full screen", ja: "全画面を終了", pt: "Sair do ecrã inteiro", zh: "退出全屏"))
    } else {
        (icon::FULL, t!("Во весь экран", "Full screen", ja: "全画面", pt: "Ecrã inteiro", zh: "全屏"))
    };
    button(c, f, live, &Button { on: is_full, ..plain(FULL, full, (tip, "F")) }, |c, ink| c.icon(glyph, middle(full), lk::FULL_ICON.0, lk::FULL_ICON.1, ink, 0.0));
    let tip = (t!("Ещё", "More", ja: "その他", pt: "Mais", zh: "更多"), "");
    button(c, f, live, &Button { on: p.pop == Some(Pop::More), ..plain(MORE, more, tip) }, |c, ink| {
        let k = lk::MORE_GLYPH / 24.0;
        for x in lk::MORE_DOTS_X {
            c.circle(more.cx() + (x - 12.0) * k, more.cy(), lk::MORE_DOT * k, ink);
        }
    });
}

/// What a pointer at `(x, y)` with no button held means for the seek bar: its hover, when it is over the bar and the bar is there to be
/// taken (the controls show and no popover covers them). The pointer's other moves are `Cmd::Poke` and `Cmd::BarLeave`, which the view
/// sends; only this part knows where the bar is.
pub fn hover_at(lay: &Layout, p: &Player, x: f32, y: f32) -> Option<Cmd> {
    let bar = bar(lay.controls?);
    if !lay.ui || p.pop.is_some() || !bar.contains(x, y) {
        return None;
    }
    hit(ids::CONTROLS + BAR, Ev::Hover { x, y }, lay, p)
}

pub fn hit(id: Id, ev: Ev, lay: &Layout, p: &Player) -> Option<Cmd> {
    let ctl = lay.controls?;
    // the wheel is the volume anywhere over the picture (`VP:545`), the controls included
    if let Ev::Wheel { dy } = ev {
        let step = i32::from(rule::VOLUME_STEP);
        return (dy != 0.0).then_some(Cmd::VolumeStep(if dy > 0.0 { step } else { -step }));
    }
    let n = id - ids::CONTROLS;
    if n == BAR {
        let bar = bar(ctl);
        let at = |x: f32| seek::fraction_at(&seek::segments(chapters(p), p.duration, bar.w), x - bar.x);
        return match ev {
            Ev::Down { x, .. } => Some(Cmd::BarDown(at(x))),
            Ev::Drag { x, .. } => Some(Cmd::BarDrag(at(x))),
            Ev::Hover { x, .. } => Some(Cmd::BarHover(at(x))),
            Ev::Up => Some(Cmd::BarUp),
            _ => None,
        };
    }
    if n == VOLUME {
        let track = row(ctl, SPEED_W.get()).volume;
        return match ev {
            Ev::Down { x, .. } | Ev::Drag { x, .. } => Some(Cmd::SetVolume(volume_at(x, track))),
            _ => None,
        };
    }
    if !matches!(ev, Ev::Click { .. }) {
        return None;
    }
    Some(match n {
        TIME => Cmd::ToggleRemaining,
        PREV => Cmd::Prev,
        BACK => Cmd::Jump(-rule::JUMP),
        PLAY => Cmd::PlayPause,
        FORWARD => Cmd::Jump(rule::JUMP),
        NEXT => Cmd::Next,
        MUTE => Cmd::ToggleMute,
        SPEED => Cmd::TogglePop(Pop::Speed),
        SUBS => Cmd::TogglePop(Pop::Subs),
        // the button closes the panel whichever page it shows, and opens it at the queue (`VP:555`)
        QUEUE => Cmd::SetSide(if p.side.is_some() { None } else { Some(Side::Queue) }),
        MINI => Cmd::ToggleMini,
        FULL => Cmd::ToggleFull,
        MORE => Cmd::TogglePop(Pop::More),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{demo, layout};

    const SOLO: (f32, f32) = look::window::SOLO;
    const CLICK: Ev = Ev::Click { x: 0.0, y: 0.0 };

    fn at(state: &str, size: (f32, f32)) -> (Player, Layout) {
        let p = demo::player(state);
        let lay = layout(size, &p, 1_000_000);
        (p, lay)
    }

    fn send(state: &str, n: Id, ev: Ev) -> Option<Cmd> {
        let (p, lay) = at(state, SOLO);
        hit(ids::CONTROLS + n, ev, &lay, &p)
    }

    #[test]
    fn the_row_is_the_mockups_grid_with_the_transport_in_the_middle() {
        let ctl = Rect::new(0.0, 520.0, 1160.0, 132.0);
        assert_eq!(bar(ctl), Rect::new(20.0, 564.0, 1120.0, 22.0));
        let r = row(ctl, lk::TEXT_MIN_W);
        // the row is 48 high from 592; a 36 px button stands 6 lower, the play button fills it and its middle is the window's
        assert_eq!(r.left, Rect::new(20.0, 592.0, 440.0, 48.0));
        assert_eq!(r.mid.map(|b| b.x), [472.0, 514.0, 556.0, 610.0, 652.0]);
        assert_eq!((r.mid[0], r.mid[2]), (Rect::new(472.0, 598.0, 36.0, 36.0), Rect::new(556.0, 592.0, 48.0, 48.0)));
        assert_eq!(r.mid[2].cx(), 580.0);
        // from the right edge: five buttons 2 apart, the speed label, 10 px, the slider, 4 px, the mute button
        assert_eq!(r.right.map(|b| b.x), [952.0, 990.0, 1028.0, 1066.0, 1104.0]);
        assert_eq!((r.speed, r.volume, r.mute.x), (Rect::new(906.0, 598.0, 44.0, 36.0), Rect::new(826.0, 614.0, 68.0, 4.0), 784.0));
        // a wider speed label ("0,75×") moves only what stands to its left
        let wide = row(ctl, 54.0);
        assert_eq!((wide.right, wide.mid, wide.speed.x, wide.volume.x, wide.mute.x), (r.right, r.mid, 896.0, 816.0, 774.0));
    }

    #[test]
    fn in_a_narrow_window_the_left_group_gives_way_and_nothing_overlaps() {
        // the smallest window: the right group keeps its 356, the transport moves left against it
        let r = row(Rect::new(0.0, 228.0, look::window::MIN.0, 132.0), lk::TEXT_MIN_W);
        assert_eq!((r.left.w, r.mid[0].x, r.mid[4].x + r.mid[4].w, r.mute.x), (4.0, 36.0, 252.0, 264.0));
        // beside the side panel of the solo window half of the room (280) is less than the right group too: the transport is left of
        // the stage's middle (420), as the mockup's grid puts it
        let side = row(Rect::new(0.0, 520.0, 840.0, 132.0), lk::TEXT_MIN_W);
        assert_eq!((side.mid[2].cx(), side.left.w), (344.0, 204.0));
        assert!(side.mid[4].x + side.mid[4].w + lk::GROUP_GAP <= side.mute.x);
    }

    #[test]
    fn the_bar_maps_the_pointer_to_a_share_of_the_file() {
        // a file with no chapters is one segment from 20 to 1140
        let on_bar = |x: f32| send("no-subtitles", BAR, Ev::Down { x, y: 575.0 });
        assert_eq!(on_bar(20.0), Some(Cmd::BarDown(0.0)));
        assert_eq!(on_bar(580.0), Some(Cmd::BarDown(0.5)));
        assert_eq!(on_bar(1140.0), Some(Cmd::BarDown(1.0)));
        assert_eq!((on_bar(-50.0), on_bar(5000.0)), (Some(Cmd::BarDown(0.0)), Some(Cmd::BarDown(1.0))));
        assert_eq!(send("no-subtitles", BAR, Ev::Drag { x: 300.0, y: 0.0 }), Some(Cmd::BarDrag(0.25)));
        assert_eq!(send("no-subtitles", BAR, Ev::Hover { x: 860.0, y: 575.0 }), Some(Cmd::BarHover(0.75)));
        assert_eq!(send("no-subtitles", BAR, Ev::Up), Some(Cmd::BarUp));
        // the click that follows a press on the bar is not a second command
        assert_eq!((send("no-subtitles", BAR, CLICK), send("no-subtitles", BAR, Ev::Double)), (None, None));
        // with chapters the pointer goes through the segments: the start of the second chapter (95 s of 768) is where its segment starts
        let (p, lay) = at("paused", SOLO);
        let segs = seek::segments(chapters(&p), p.duration, 1120.0);
        assert_eq!(segs.len(), 5);
        let Some(Cmd::BarDown(f)) = hit(ids::CONTROLS + BAR, Ev::Down { x: 20.0 + segs[1].x, y: 575.0 }, &lay, &p) else { panic!("no command") };
        assert!((f64::from(f) * 768.0 - 95.0).abs() < 0.01, "{f}");
        // in the stage beside the side panel the bar ends 20 px before the panel
        let (p, lay) = at("queue", SOLO);
        assert_eq!(hit(ids::CONTROLS + BAR, Ev::Down { x: 820.0, y: 575.0 }, &lay, &p), Some(Cmd::BarDown(1.0)));
    }

    #[test]
    fn a_pointer_over_the_bar_hovers_it_and_one_anywhere_else_does_not() {
        let (p, lay) = at("no-subtitles", SOLO);
        assert_eq!(hover_at(&lay, &p, 860.0, 575.0), Some(Cmd::BarHover(0.75)));
        assert_eq!((hover_at(&lay, &p, 860.0, 500.0), hover_at(&lay, &p, 10.0, 575.0)), (None, None), "above the bar, and left of it");
        // controls that are not shown are not there to be hovered, and a popover covers them
        let (hidden, lay) = at("hidden", SOLO);
        assert_eq!(hover_at(&lay, &hidden, 860.0, 575.0), None);
        let (more, lay) = at("more", SOLO);
        assert_eq!(hover_at(&lay, &more, 860.0, 575.0), None);
        let (nothing, lay) = at("nothing-open", SOLO);
        assert_eq!(hover_at(&lay, &nothing, 860.0, 575.0), None);
    }

    #[test]
    fn each_button_sends_its_command() {
        let click = |n: Id| send("paused", n, CLICK);
        assert_eq!(click(TIME), Some(Cmd::ToggleRemaining));
        assert_eq!((click(PREV), click(NEXT)), (Some(Cmd::Prev), Some(Cmd::Next)));
        assert_eq!((click(BACK), click(FORWARD)), (Some(Cmd::Jump(-10.0)), Some(Cmd::Jump(10.0))));
        assert_eq!((click(PLAY), click(MUTE)), (Some(Cmd::PlayPause), Some(Cmd::ToggleMute)));
        assert_eq!(click(SPEED), Some(Cmd::TogglePop(Pop::Speed)));
        assert_eq!(click(SUBS), Some(Cmd::TogglePop(Pop::Subs)));
        assert_eq!(click(MORE), Some(Cmd::TogglePop(Pop::More)));
        assert_eq!((click(MINI), click(FULL)), (Some(Cmd::ToggleMini), Some(Cmd::ToggleFull)));
        // the queue button opens the panel at the queue and closes it whichever page shows
        assert_eq!(click(QUEUE), Some(Cmd::SetSide(Some(Side::Queue))));
        assert_eq!((send("queue", QUEUE, CLICK), send("details", QUEUE, CLICK)), (Some(Cmd::SetSide(None)), Some(Cmd::SetSide(None))));
        // only a click is a press of a button, and an id that is nobody's is nothing
        for ev in [Ev::Down { x: 0.0, y: 0.0 }, Ev::Drag { x: 0.0, y: 0.0 }, Ev::Up, Ev::Double, Ev::Hover { x: 0.0, y: 0.0 }] {
            assert_eq!(send("paused", PLAY, ev), None, "{ev:?}");
        }
        assert_eq!((click(VOLUME), click(MORE + 1)), (None, None));
        // the mini player and a window with no video have no controls
        for (state, size) in [("mini", look::window::MINI), ("nothing-open", SOLO), ("unsupported", SOLO)] {
            let (p, lay) = at(state, size);
            assert_eq!(hit(ids::CONTROLS + PLAY, CLICK, &lay, &p), None, "{state}");
        }
    }

    #[test]
    fn the_slider_sets_the_volume_and_the_wheel_steps_it() {
        let track = Rect::new(826.0, 614.0, 68.0, 4.0);
        assert_eq!([826.0, 843.0, 860.0, 894.0, 700.0, 990.0].map(|x| volume_at(x, track)), [0, 25, 50, 100, 0, 100]);
        // the slider of the solo window, with the speed label as narrow as "1×" is
        SPEED_W.set(lk::TEXT_MIN_W);
        assert_eq!(send("paused", VOLUME, Ev::Down { x: 860.0, y: 616.0 }), Some(Cmd::SetVolume(50)));
        assert_eq!(send("paused", VOLUME, Ev::Drag { x: 2000.0, y: 0.0 }), Some(Cmd::SetVolume(100)));
        assert_eq!(send("paused", VOLUME, Ev::Up), None);
        // a wider label, as `draw` measured it, moves the slider with it
        SPEED_W.set(54.0);
        assert_eq!(send("speed-150", VOLUME, Ev::Down { x: 850.0, y: 616.0 }), Some(Cmd::SetVolume(50)));
        SPEED_W.set(lk::TEXT_MIN_W);
        for n in [BAR, PLAY, VOLUME, MORE] {
            assert_eq!(send("paused", n, Ev::Wheel { dy: 1.0 }), Some(Cmd::VolumeStep(5)));
            assert_eq!(send("paused", n, Ev::Wheel { dy: -3.0 }), Some(Cmd::VolumeStep(-5)));
            assert_eq!(send("paused", n, Ev::Wheel { dy: 0.0 }), None);
        }
    }

    #[test]
    fn the_time_button_shows_the_time_played_or_left() {
        let mut p = demo::player("paused");
        assert_eq!(clock(&p), ("04:37".to_owned(), "\u{a0}/ 12:48".to_owned()));
        p.remaining = true;
        assert_eq!(clock(&p).0, "−08:11");
        // a position the engine reports past the end is shown as the end
        p.t = 900.0;
        assert_eq!((position(&p), clock(&p).0.as_str()), (768.0, "−00:00"));
        // only a file on the network has a buffered part, and it never runs past the end
        assert_eq!(buffered_until(&p), 0.0);
        let mut net = demo::player("buffering");
        assert_eq!(buffered_until(&net), 1914.0, "what the engine holds around the position");
        net.buffered = vec![(0.0, 100.0), (1900.0, 1950.0)];
        assert_eq!(buffered_until(&net), 1950.0, "the stretch that has the position");
        net.buffered = vec![(0.0, 100.0)];
        assert_eq!(buffered_until(&net), 0.0, "none has it");
        net.buffered = vec![(1900.0, 99_999.0)];
        assert_eq!(buffered_until(&net), net.duration, "never past the end");
        net.media = None;
        assert_eq!(buffered_until(&net), 0.0);
        assert_eq!((line(sb::LABEL_TIME), line(sb::LABEL_CHAPTER), line(sb::MARK_FONT)), (16.0, 15.0, 12.0));
    }
}
