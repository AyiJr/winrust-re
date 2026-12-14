//! Step 1.3. The seek bar's arithmetic: segments from the chapters with 3 px gaps (`VP:36`, `VP:463`), pixel <-> time, the hover bucket
//! of the preview pictures, the preview bubble clamped to the bar (`VP:474`), the tenths keys, the clamp of a seek, and the A-B loop's
//! rules (`VP:419`). Pure numbers, tested without a window.
//!
//! One departure from the mockup, on purpose: the mockup maps the pointer to a fraction of the whole bar and draws the knob at that
//! fraction, while its segments are separated by gaps, so the knob drifts up to `GAP * (segments - 1)` px from the end of the played
//! fill. Here pixels are mapped through the segments themselves (`time_at`, `x_at`), so the knob, the marks and the pointer always agree
//! with what is drawn; with one segment the two are the same.
use crate::types::{AbLoop, Chapter, Secs, rule};

/// The gap between two chapter segments, px (`VP:36`).
pub const GAP: f32 = 3.0;
/// The seek preview's picture is this wide, px; the bubble keeps half of it inside the bar (`VP:177`).
pub const PREVIEW_W: f32 = 176.0;
/// The seek previews are asked for and kept per bucket: the bar is cut into this many (PLAN 1.5).
pub const BUCKETS: u32 = 100;
/// A seek never lands closer than this to the end (`VP:354`), so the last frame stays a frame and does not tip into "ended".
pub const END_MARGIN: Secs = 0.01;
/// The hover fraction is taken as changed only past this much (`VP:471`): a pointer that jitters does not repaint the bar.
const HOVER_EPS: f32 = 0.002;

/// One segment of the bar: a chapter's stretch of time and the pixels it occupies (`x` from the bar's left edge).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg {
    pub start: Secs,
    pub end: Secs,
    pub x: f32,
    pub w: f32,
}

impl Seg {
    /// How much of the segment time `t` has covered, 0.0..=1.0: the played fill, and with a hover time the hover fill (`VP:463`).
    pub fn fill(&self, t: Secs) -> f32 {
        let span = self.end - self.start;
        if span <= 0.0 { 0.0 } else { ((t - self.start) / span).clamp(0.0, 1.0) as f32 }
    }
}

/// The segments of a bar `width` px wide: one per chapter, each as wide as its length (at least a second, so a sliver of a chapter
/// is still a sliver you can hit), `GAP` apart. No chapters (or an unknown duration) is one segment. The first segment starts at 0
/// whatever the first chapter says; chapters that start at or before the one before, or past the end of the file, are dropped.
pub fn segments(chapters: &[Chapter], duration: Secs, width: f32) -> Vec<Seg> {
    let duration = duration.max(0.0);
    let mut starts = vec![0.0];
    if duration > 0.0 {
        for c in chapters.iter().skip(1) {
            if c.start.is_finite() && c.start > starts[starts.len() - 1] && c.start < duration {
                starts.push(c.start);
            }
        }
    }
    let n = starts.len();
    let end = |i: usize| if i + 1 < n { starts[i + 1] } else { duration };
    let flex = |i: usize| (end(i) - starts[i]).max(1.0);
    let total: f64 = (0..n).map(flex).sum();
    let avail = (width - GAP * (n - 1) as f32).max(0.0);
    let mut x = 0.0;
    (0..n)
        .map(|i| {
            let w = (f64::from(avail) * flex(i) / total) as f32;
            let seg = Seg { start: starts[i], end: end(i), x, w };
            x += w + GAP;
            seg
        })
        .collect()
}

/// The time under the pixel `x` (from the bar's left edge): inside a segment by its length, in a gap the time where the two meet,
/// outside the bar the start or the end of the file.
pub fn time_at(segs: &[Seg], x: f32) -> Secs {
    let (Some(first), Some(last)) = (segs.first(), segs.last()) else { return 0.0 };
    if x <= first.x {
        return first.start;
    }
    for s in segs {
        if x <= s.x + s.w {
            let part = if s.w > 0.0 { f64::from(((x - s.x) / s.w).max(0.0)) } else { 0.0 };
            return s.start + (s.end - s.start) * part;
        }
    }
    last.end
}

/// The pointer's place as a fraction of the duration, 0.0..=1.0: what `Cmd::BarHover`, `BarDown` and `BarDrag` carry.
pub fn fraction_at(segs: &[Seg], x: f32) -> f32 {
    let duration = segs.last().map_or(0.0, |s| s.end);
    if duration <= 0.0 { 0.0 } else { (time_at(segs, x) / duration).clamp(0.0, 1.0) as f32 }
}

/// Where time `t` is on the bar, px from its left edge: the knob and the A and B marks. Outside the file it is the nearest end.
pub fn x_at(segs: &[Seg], t: Secs) -> f32 {
    let Some(first) = segs.first() else { return 0.0 };
    let s = segs.iter().rev().find(|s| t >= s.start).unwrap_or(first);
    s.x + s.w * s.fill(t)
}

/// The chapter that time `t` is in: its title, "" when it is untitled or the file has no chapters (`VP:464`).
pub fn chapter_at(chapters: &[Chapter], t: Secs) -> &str {
    chapters.iter().rev().find(|c| t >= c.start).map_or("", |c| c.title.as_str())
}

/// The preview bubble's centre on the bar: the pointer's place kept far enough from both ends that the 176 px picture stays inside
/// (`VP:474`). A bar narrower than the picture puts it at the left limit.
pub fn preview_left(x: f32, bar: f32) -> f32 {
    let half = PREVIEW_W / 2.0;
    x.min(bar - half).max(half)
}

/// Whether a hover fraction differs enough from the last one to be worth a repaint (`None`: nothing was hovered before).
pub fn hover_moved(old: Option<f32>, new: f32) -> bool {
    old.is_none_or(|o| (new - o).abs() > HOVER_EPS)
}

/// Which preview bucket a fraction falls in, 0..`BUCKETS`.
pub fn bucket(fraction: f32) -> u32 {
    ((fraction.clamp(0.0, 1.0) * BUCKETS as f32) as u32).min(BUCKETS - 1)
}

/// The time a bucket's preview is taken at: the middle of its stretch.
pub fn bucket_time(bucket: u32, duration: Secs) -> Secs {
    duration.max(0.0) * (f64::from(bucket.min(BUCKETS - 1)) + 0.5) / f64::from(BUCKETS)
}

/// Where a seek to `t` really goes: not before the start, not within `END_MARGIN` of the end; an unknown duration only keeps it positive.
pub fn clamp_time(t: Secs, duration: Secs) -> Secs {
    if duration <= 0.0 { t.max(0.0) } else { t.min(duration - END_MARGIN).max(0.0) }
}

/// A digit key: `n` tenths of the file (`VP:453`); 0 is the start, 9 is nine tenths.
pub fn tenth(n: u8, duration: Secs) -> Secs {
    duration.max(0.0) * f64::from(n.min(9)) / 10.0
}

/// What the A-B loop's one button does at time `t` (`VP:419`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AbStep {
    /// A is set at `t`; the loop is open.
    Started(AbLoop),
    /// B is set: the loop is closed, and the player goes back to A and plays.
    Closed(AbLoop),
    /// B would be less than `rule::AB_MIN` after A: nothing changes, and the toast says so.
    TooShort,
    /// The loop is cleared.
    Cleared,
}

pub fn ab_step(ab: Option<AbLoop>, t: Secs) -> AbStep {
    match ab {
        None => AbStep::Started(AbLoop { a: t, b: None }),
        Some(AbLoop { a, b: None }) if t - a < rule::AB_MIN => AbStep::TooShort,
        Some(AbLoop { a, b: None }) => AbStep::Closed(AbLoop { a, b: Some(t) }),
        Some(AbLoop { b: Some(_), .. }) => AbStep::Cleared,
    }
}

/// While a closed loop plays, the position that has reached B is sent back to A: `Some(a)` is where to seek (`VP:346`).
pub fn ab_wrap(ab: Option<AbLoop>, t: Secs) -> Option<Secs> {
    match ab {
        Some(AbLoop { a, b: Some(b) }) if t >= b => Some(a),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(start: Secs, title: &str) -> Chapter {
        Chapter { start, title: title.into() }
    }

    fn three() -> Vec<Chapter> {
        vec![ch(0.0, "Intro"), ch(30.0, "Middle"), ch(90.0, "End")]
    }

    #[test]
    fn chapters_become_segments_as_wide_as_their_length() {
        // 306 px less two gaps of 3 is 300 px for 120 s: 30 s, 60 s and 30 s are 75, 150 and 75
        let s = segments(&three(), 120.0, 306.0);
        assert_eq!(
            s,
            vec![
                Seg { start: 0.0, end: 30.0, x: 0.0, w: 75.0 },
                Seg { start: 30.0, end: 90.0, x: 78.0, w: 150.0 },
                Seg { start: 90.0, end: 120.0, x: 231.0, w: 75.0 },
            ]
        );
    }

    #[test]
    fn no_chapters_or_no_duration_is_one_segment() {
        assert_eq!(segments(&[], 60.0, 100.0), vec![Seg { start: 0.0, end: 60.0, x: 0.0, w: 100.0 }]);
        assert_eq!(segments(&three(), 0.0, 100.0), vec![Seg { start: 0.0, end: 0.0, x: 0.0, w: 100.0 }]);
    }

    #[test]
    fn a_chapter_list_that_does_not_fit_the_file_is_trimmed() {
        // the first starts at 0 whatever it says; a chapter past the end, one that repeats a start and one that goes back are dropped
        let odd = vec![ch(5.0, "a"), ch(50.0, "b"), ch(50.0, "c"), ch(40.0, "d"), ch(200.0, "e"), ch(f64::NAN, "f")];
        let s = segments(&odd, 100.0, 103.0);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].start, s[0].end, s[1].start, s[1].end), (0.0, 50.0, 50.0, 100.0));
        assert_eq!((s[0].w, s[1].x, s[1].w), (50.0, 53.0, 50.0));
    }

    #[test]
    fn a_sliver_of_a_chapter_still_has_width() {
        // 0.5 s counts as one second for the width: 100 px share 60.5 "seconds"
        let s = segments(&[ch(0.0, ""), ch(59.5, "")], 60.0, 103.0);
        assert_eq!(s.len(), 2);
        assert!((s[1].w - 100.0 / 60.5).abs() < 1e-4, "{}", s[1].w);
        assert!((s[0].w + s[1].w - 100.0).abs() < 1e-3);
    }

    #[test]
    fn a_bar_narrower_than_its_gaps_does_not_go_negative() {
        let s = segments(&three(), 120.0, 4.0);
        assert!(s.iter().all(|g| g.w == 0.0));
        assert_eq!(time_at(&s, 3.0), 30.0);
    }

    #[test]
    fn the_pointer_is_mapped_through_the_segments() {
        let s = segments(&three(), 120.0, 306.0);
        assert_eq!(time_at(&s, -5.0), 0.0);
        assert_eq!(time_at(&s, 0.0), 0.0);
        assert_eq!(time_at(&s, 37.5), 15.0);
        assert_eq!(time_at(&s, 75.0), 30.0);
        // in the gap the two segments meet
        assert_eq!(time_at(&s, 76.5), 30.0);
        assert_eq!(time_at(&s, 153.0), 60.0);
        assert_eq!(time_at(&s, 306.0), 120.0);
        assert_eq!(time_at(&s, 400.0), 120.0);
        assert_eq!(fraction_at(&s, 153.0), 0.5);
        assert_eq!(fraction_at(&s, -1.0), 0.0);
        assert_eq!(fraction_at(&s, 999.0), 1.0);
        // a file of no length has no fractions
        assert_eq!(fraction_at(&segments(&[], 0.0, 100.0), 50.0), 0.0);
        assert_eq!(fraction_at(&[], 5.0), 0.0);
    }

    #[test]
    fn the_knob_and_the_marks_are_where_the_fill_ends() {
        let s = segments(&three(), 120.0, 306.0);
        assert_eq!(x_at(&s, 0.0), 0.0);
        assert_eq!(x_at(&s, 15.0), 37.5);
        assert_eq!(x_at(&s, 30.0), 78.0);
        assert_eq!(x_at(&s, 60.0), 153.0);
        assert_eq!(x_at(&s, 120.0), 306.0);
        assert_eq!(x_at(&s, 500.0), 306.0);
        assert_eq!(x_at(&s, -3.0), 0.0);
        assert_eq!(x_at(&[], 5.0), 0.0);
        // and it is the inverse of the pointer mapping, inside a segment
        assert!((time_at(&s, x_at(&s, 100.0)) - 100.0).abs() < 1e-3);
    }

    #[test]
    fn the_played_fill_of_each_segment() {
        let s = segments(&three(), 120.0, 306.0);
        assert_eq!(s[0].fill(60.0), 1.0);
        assert_eq!(s[1].fill(60.0), 0.5);
        assert_eq!(s[2].fill(60.0), 0.0);
        assert_eq!(s[1].fill(-10.0), 0.0);
    }

    #[test]
    fn the_chapter_under_a_time() {
        let c = three();
        assert_eq!(chapter_at(&c, 0.0), "Intro");
        assert_eq!(chapter_at(&c, 29.9), "Intro");
        assert_eq!(chapter_at(&c, 30.0), "Middle");
        assert_eq!(chapter_at(&c, 500.0), "End");
        assert_eq!(chapter_at(&[], 5.0), "");
        assert_eq!(chapter_at(&[ch(0.0, "")], 5.0), "");
        assert_eq!(chapter_at(&[ch(10.0, "Late")], 5.0), "");
    }

    #[test]
    fn the_preview_bubble_stays_inside_the_bar() {
        assert_eq!(preview_left(10.0, 500.0), 88.0);
        assert_eq!(preview_left(250.0, 500.0), 250.0);
        assert_eq!(preview_left(490.0, 500.0), 412.0);
        assert_eq!(preview_left(50.0, 100.0), 88.0);
    }

    #[test]
    fn hover_and_buckets() {
        assert!(hover_moved(None, 0.5));
        assert!(!hover_moved(Some(0.5), 0.501));
        assert!(hover_moved(Some(0.5), 0.503));
        assert_eq!(bucket(0.0), 0);
        assert_eq!(bucket(0.5), 50);
        assert_eq!(bucket(0.999), 99);
        assert_eq!(bucket(1.0), 99);
        assert_eq!(bucket(-1.0), 0);
        assert_eq!(bucket_time(0, 200.0), 1.0);
        assert_eq!(bucket_time(50, 200.0), 101.0);
        assert_eq!(bucket_time(99, 200.0), 199.0);
        assert_eq!(bucket_time(500, 200.0), 199.0);
    }

    #[test]
    fn seeks_are_clamped_and_digits_are_tenths() {
        assert_eq!(clamp_time(-4.0, 100.0), 0.0);
        assert_eq!(clamp_time(50.0, 100.0), 50.0);
        assert!((clamp_time(100.0, 100.0) - 99.99).abs() < 1e-9);
        assert_eq!(clamp_time(0.005, 0.0), 0.005);
        assert_eq!(clamp_time(-1.0, 0.0), 0.0);
        assert_eq!(clamp_time(5.0, 0.004), 0.0);
        assert_eq!(tenth(0, 200.0), 0.0);
        assert_eq!(tenth(3, 200.0), 60.0);
        assert_eq!(tenth(9, 200.0), 180.0);
        assert_eq!(tenth(42, 200.0), 180.0);
        assert_eq!(tenth(5, 0.0), 0.0);
    }

    #[test]
    fn the_ab_button_sets_a_then_b_then_clears() {
        let a = AbLoop { a: 20.0, b: None };
        assert_eq!(ab_step(None, 20.0), AbStep::Started(a));
        // B must come a second after A, and exactly a second is enough
        assert_eq!(ab_step(Some(a), 20.5), AbStep::TooShort);
        assert_eq!(ab_step(Some(a), 10.0), AbStep::TooShort);
        assert_eq!(ab_step(Some(a), 21.0), AbStep::Closed(AbLoop { a: 20.0, b: Some(21.0) }));
        assert_eq!(ab_step(Some(a), 95.0), AbStep::Closed(AbLoop { a: 20.0, b: Some(95.0) }));
        assert_eq!(ab_step(Some(AbLoop { a: 20.0, b: Some(95.0) }), 50.0), AbStep::Cleared);
    }

    #[test]
    fn a_closed_loop_sends_the_position_back_to_a() {
        let closed = Some(AbLoop { a: 20.0, b: Some(30.0) });
        assert_eq!(ab_wrap(closed, 29.9), None);
        assert_eq!(ab_wrap(closed, 30.0), Some(20.0));
        assert_eq!(ab_wrap(closed, 31.0), Some(20.0));
        // an open loop and no loop never wrap
        assert_eq!(ab_wrap(Some(AbLoop { a: 20.0, b: None }), 99.0), None);
        assert_eq!(ab_wrap(None, 99.0), None);
    }
}
