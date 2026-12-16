//! A paragraph of an editor: text in a system face of the user's choice, wrapped or not, with fixed line boxes (CSS `line-height`), that
//! can say where a character stands and which character is at a point. Laying out needs no canvas, so a key can be answered at once; only
//! drawing does ([`Canvas::para`]).
//!
//! The caller keeps the [`Para`]s (only those it shows): nothing is cached here but the text format of the last style.

use std::cell::RefCell;

use windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory,
    DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_CONTEXTUAL_ALTERNATES, DWRITE_FONT_FEATURE_TAG_CONTEXTUAL_LIGATURES, DWRITE_FONT_FEATURE_TAG_STANDARD_LIGATURES, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_HIT_TEST_METRICS, DWRITE_LINE_METRICS, DWRITE_LINE_SPACING_METHOD_UNIFORM, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP, IDWriteTextFormat, IDWriteTextLayout, IDWriteTypography,
};
use windows::core::{BOOL, HSTRING, w};
use windows_numerics::Vector2;

use super::{Canvas, Rect, Rgba};

/// `D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT`: an emoji is drawn in colour.
const COLOR_FONT: D2D1_DRAW_TEXT_OPTIONS = D2D1_DRAW_TEXT_OPTIONS(4);

/// How a paragraph is set.
#[derive(Clone, Debug, PartialEq)]
pub struct ParaStyle {
    pub family: String,
    /// DIPs.
    pub size: f32,
    pub weight: u16,
    pub italic: bool,
    /// The height of every line, DIPs.
    pub line: f32,
    /// Wrapped to this width, or on one line whatever its length.
    pub wrap: Option<f32>,
    /// A tab stop every so many digits' widths.
    pub tab: f32,
}

/// A line of a paragraph as it was broken: where it starts and how many UTF-16 units it has (the blanks at its end included).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParaRow {
    pub start: usize,
    pub len: usize,
}

pub struct Para {
    lay: IDWriteTextLayout,
    pub rows: Vec<ParaRow>,
    /// The widest line, the blanks at its end included, DIPs.
    pub width: f32,
    line: f32,
    len: usize,
}

struct Fmt {
    style: ParaStyle,
    fmt: IDWriteTextFormat,
    plain: Option<IDWriteTypography>,
    /// The width of a digit and the height of the face's own line, DIPs.
    digit: f32,
    height: f32,
}

thread_local! {
    static FMT: RefCell<Option<Fmt>> = const { RefCell::new(None) };
    /// DirectWrite's shared factory: the one the renderer draws with.
    // SAFETY: plain factory creation.
    static DWRITE: Option<IDWriteFactory> = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }.ok();
}

fn dwrite() -> Option<IDWriteFactory> {
    DWRITE.with(Clone::clone)
}

/// Which of the code points `cps` the system face `family` has a glyph for; every one when the machine has no such face (the
/// system's fallback decides then). The emoji picker leaves out what the emoji face of this Windows cannot draw yet.
#[must_use]
pub fn font_coverage(family: &str, cps: &[u32]) -> Vec<bool> {
    // SAFETY: reads the system font collection into locals.
    let font = unsafe {
        (|| {
            let mut coll = None;
            dwrite()?.GetSystemFontCollection(&mut coll, false).ok()?;
            let coll = coll?;
            let (mut idx, mut hit) = (0u32, BOOL(0));
            coll.FindFamilyName(&HSTRING::from(family), &mut idx, &mut hit).ok()?;
            if !hit.as_bool() {
                return None;
            }
            coll.GetFontFamily(idx).ok()?.GetFirstMatchingFont(DWRITE_FONT_WEIGHT(400), DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).ok()
        })()
    };
    // SAFETY: `font` is live.
    cps.iter().map(|&c| font.as_ref().is_none_or(|f| unsafe { f.HasCharacter(c) }.is_ok_and(|b| b.as_bool()))).collect()
}

impl Para {
    /// The first of `families` this machine has (the last one when it has none).
    #[must_use]
    pub fn first_family<'a>(families: &[&'a str]) -> &'a str {
        let mut coll = None;
        // SAFETY: reads the system font collection into locals.
        let coll = dwrite().and_then(|d| unsafe { d.GetSystemFontCollection(&mut coll, false).ok().and(coll) });
        let has = |name: &str| {
            let (mut idx, mut hit) = (0u32, BOOL(0));
            // SAFETY: `coll` is live; the out-params are locals.
            coll.as_ref().is_some_and(|c| unsafe { c.FindFamilyName(&HSTRING::from(name), &mut idx, &mut hit) }.is_ok() && hit.as_bool())
        };
        families.iter().find(|f| has(f)).or(families.last()).copied().unwrap_or("Consolas")
    }

    /// Runs `f` with the format of `st`, made when the last one was another.
    fn with_format<R>(st: &ParaStyle, f: impl FnOnce(&IDWriteFactory, &Fmt) -> Option<R>) -> Option<R> {
        let d = dwrite()?;
        FMT.with(|slot| {
            let mut slot = slot.borrow_mut();
            let same = |a: &ParaStyle| ParaStyle { wrap: None, ..a.clone() } == ParaStyle { wrap: None, ..st.clone() };
            if !slot.as_ref().is_some_and(|f| same(&f.style)) {
                *slot = None;
                // SAFETY: plain DirectWrite object creation; the metrics go into locals.
                unsafe {
                    let slant = if st.italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL };
                    let fmt = d.CreateTextFormat(&HSTRING::from(st.family.as_str()), None, DWRITE_FONT_WEIGHT(i32::from(st.weight)), slant, DWRITE_FONT_STRETCH_NORMAL, st.size, w!("en-us")).ok()?;
                    // the face's own line: what is centred in the line box, as CSS does
                    let probe: Vec<u16> = "0000000000".encode_utf16().collect();
                    let lay = d.CreateTextLayout(&probe, &fmt, 1e6, 1e6).ok()?;
                    let mut m = DWRITE_TEXT_METRICS::default();
                    lay.GetMetrics(&mut m).ok()?;
                    let (mut lm, mut n) = ([DWRITE_LINE_METRICS::default()], 0);
                    lay.GetLineMetrics(Some(&mut lm), &mut n).ok()?;
                    let digit = m.widthIncludingTrailingWhitespace / 10.0;
                    fmt.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, st.line, (st.line - lm[0].height) / 2.0 + lm[0].baseline).ok()?;
                    fmt.SetIncrementalTabStop((digit * st.tab).max(1.0)).ok()?;
                    // ligatures off: the caret stands between any two characters
                    let plain = d.CreateTypography().ok();
                    if let Some(t) = &plain {
                        for tag in [DWRITE_FONT_FEATURE_TAG_CONTEXTUAL_ALTERNATES, DWRITE_FONT_FEATURE_TAG_STANDARD_LIGATURES, DWRITE_FONT_FEATURE_TAG_CONTEXTUAL_LIGATURES] {
                            let _ = t.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: tag, parameter: 0 });
                        }
                    }
                    *slot = Some(Fmt { style: st.clone(), fmt, plain, digit, height: lm[0].height });
                }
            }
            f(&d, slot.as_ref()?)
        })
    }

    /// The width of a digit and the height of the face's own line in this style, DIPs.
    #[must_use]
    pub fn cell(st: &ParaStyle) -> (f32, f32) {
        Self::with_format(st, |_, f| Some((f.digit, f.height))).unwrap_or((st.size * 0.6, st.size * 1.2))
    }

    /// Lays out `text` (one paragraph: no line ends in it).
    #[must_use]
    pub fn lay(text: &[u16], st: &ParaStyle) -> Option<Para> {
        Self::with_format(st, |d, f| {
            // SAFETY: plain DirectWrite layout creation and queries into locals of the size the first call asked for.
            unsafe {
                let lay = d.CreateTextLayout(text, &f.fmt, st.wrap.unwrap_or(1e7).max(1.0), 1e7).ok()?;
                let _ = lay.SetWordWrapping(if st.wrap.is_some() { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP });
                if let Some(t) = &f.plain {
                    let _ = lay.SetTypography(t, DWRITE_TEXT_RANGE { startPosition: 0, length: text.len() as u32 });
                }
                let mut m = DWRITE_TEXT_METRICS::default();
                lay.GetMetrics(&mut m).ok()?;
                let mut lines = vec![DWRITE_LINE_METRICS::default(); m.lineCount.max(1) as usize];
                let mut n = 0;
                lay.GetLineMetrics(Some(&mut lines), &mut n).ok()?;
                let mut at = 0;
                let rows = lines[..(n as usize).clamp(1, lines.len())].iter().map(|l| {
                    let r = ParaRow { start: at, len: l.length as usize };
                    at += r.len;
                    r
                });
                let rows = rows.collect();
                Some(Para { lay, rows, width: m.widthIncludingTrailingWhitespace, line: st.line, len: text.len() })
            }
        })
    }

    #[must_use]
    pub fn height(&self) -> f32 {
        self.rows.len() as f32 * self.line
    }

    /// The row of position `pos`; `up` is the end of the row before when `pos` is where a row was broken.
    #[must_use]
    pub fn row_of(&self, pos: usize, up: bool) -> usize {
        let i = self.rows.partition_point(|r| r.start <= pos).saturating_sub(1);
        if up && i > 0 && self.rows[i].start == pos { i - 1 } else { i }
    }

    /// Where the caret before `pos` stands: its x and its row (see [`Para::row_of`] for `up`).
    #[must_use]
    pub fn caret(&self, pos: usize, up: bool) -> (f32, usize) {
        let pos = pos.min(self.len);
        let row = self.row_of(pos, up);
        let back = up && pos > 0 && self.row_of(pos, false) != row;
        let (mut x, mut y) = (0.0, 0.0);
        let mut m = DWRITE_HIT_TEST_METRICS::default();
        // SAFETY: the layout is live; the out-params are locals.
        unsafe {
            let _ = if back { self.lay.HitTestTextPosition(pos as u32 - 1, true, &mut x, &mut y, &mut m) } else { self.lay.HitTestTextPosition(pos as u32, false, &mut x, &mut y, &mut m) };
        }
        (x, row)
    }

    /// The position nearest to `x` on row `row`, and whether it is the end of a row that goes on in the next one.
    #[must_use]
    pub fn hit(&self, x: f32, row: usize) -> (usize, bool) {
        let row = row.min(self.rows.len() - 1);
        let (mut trailing, mut inside) = (BOOL(0), BOOL(0));
        let mut m = DWRITE_HIT_TEST_METRICS::default();
        // SAFETY: the layout is live; the out-params are locals.
        unsafe {
            if self.lay.HitTestPoint(x, (row as f32 + 0.5) * self.line, &mut trailing, &mut inside, &mut m).is_err() {
                return (self.rows[row].start, false);
            }
        }
        let r = self.rows[row];
        let pos = (m.textPosition + if trailing.as_bool() { m.length } else { 0 }) as usize;
        let pos = pos.clamp(r.start, r.start + r.len).min(self.len);
        (pos, pos == r.start + r.len && row + 1 < self.rows.len())
    }

    /// The place after (`fwd`) or before the character at `pos`: a letter with its marks, a pair, a joined emoji are one step.
    #[must_use]
    pub fn step(&self, pos: usize, fwd: bool) -> usize {
        let at = if fwd { pos } else { pos.saturating_sub(1) };
        if at >= self.len {
            return self.len;
        }
        let (mut x, mut y) = (0.0, 0.0);
        let mut m = DWRITE_HIT_TEST_METRICS::default();
        // SAFETY: the layout is live; the out-params are locals.
        if unsafe { self.lay.HitTestTextPosition(at as u32, false, &mut x, &mut y, &mut m) }.is_err() {
            return if fwd { pos + 1 } else { at };
        }
        if fwd { (m.textPosition + m.length) as usize } else { m.textPosition as usize }
    }

    /// The boxes of the characters `[start, start + len)`, full lines high, from the paragraph's top left corner.
    #[must_use]
    pub fn boxes(&self, start: usize, len: usize) -> Vec<Rect> {
        let end = (start + len).min(self.len);
        if start >= end {
            return Vec::new();
        }
        let mut v = vec![DWRITE_HIT_TEST_METRICS::default(); self.rows.len() + 4];
        let mut n = 0;
        // SAFETY: the buffer is as long as it is said to be; a second call gets the size the first asked for.
        unsafe {
            if self.lay.HitTestTextRange(start as u32, (end - start) as u32, 0.0, 0.0, Some(&mut v), &mut n).is_err() {
                v = vec![DWRITE_HIT_TEST_METRICS::default(); n as usize];
                if self.lay.HitTestTextRange(start as u32, (end - start) as u32, 0.0, 0.0, Some(&mut v), &mut n).is_err() {
                    return Vec::new();
                }
            }
        }
        v[..(n as usize).min(v.len())].iter().map(|m| Rect::new(m.left, self.row_of(m.textPosition as usize, false) as f32 * self.line, m.width, self.line)).collect()
    }
}

impl Canvas<'_> {
    /// Draws `p` with its top left corner at `(x, y)`.
    pub fn para(&mut self, p: &Para, x: f32, y: f32, c: Rgba) {
        let (rt, b) = (self.rt(), self.brush(c));
        // SAFETY: drawing inside BeginDraw/EndDraw.
        unsafe { rt.DrawTextLayout(Vector2 { X: x, Y: y }, &p.lay, &b, COLOR_FONT) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(wrap: Option<f32>) -> ParaStyle {
        ParaStyle { family: "Consolas".into(), size: 13.0, weight: 400, italic: false, line: 22.0, wrap, tab: 4.0 }
    }

    #[test]
    fn a_wrapped_paragraph_knows_its_rows_and_both_sides_of_a_break() {
        let text: Vec<u16> = "aaaa bbbb cccc".encode_utf16().collect();
        let (digit, _) = Para::cell(&style(None));
        let p = Para::lay(&text, &style(Some(digit * 10.5))).unwrap();
        assert_eq!(p.rows, [ParaRow { start: 0, len: 10 }, ParaRow { start: 10, len: 4 }]);
        assert_eq!(p.height(), 44.0);
        // position 10 is the start of the second row, or the end of the first
        assert_eq!(p.caret(10, false), (0.0, 1));
        let (x, row) = p.caret(10, true);
        assert!(row == 0 && x > digit * 9.0, "{x} {row}");
        assert_eq!(p.hit(500.0, 0), (10, true));
        assert_eq!(p.hit(0.0, 1), (10, false));
        assert_eq!(p.hit(500.0, 1), (14, false));
        assert_eq!(p.boxes(8, 4).len(), 2, "a range over the break is two boxes");
        assert_eq!(Para::lay(&text, &style(None)).unwrap().rows.len(), 1);
        assert_eq!(Para::lay(&[], &style(None)).unwrap().rows, [ParaRow { start: 0, len: 0 }]);
    }

    #[test]
    fn an_emoji_is_one_place_for_the_pointer_and_one_step_for_the_caret() {
        let text: Vec<u16> = "a\u{1F600}b".encode_utf16().collect();
        let p = Para::lay(&text, &style(None)).unwrap();
        // a letter and its mark, a family of three joined
        for (s, n) in [("e\u{301}x", 2), ("\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}x", 8), ("\u{1F600}x", 2)] {
            let q = Para::lay(&s.encode_utf16().collect::<Vec<_>>(), &style(None)).unwrap();
            assert_eq!((q.step(0, true), q.step(n, false)), (n, 0), "{s}");
        }
        for x in 0..60 {
            assert_ne!(p.hit(x as f32, 0).0, 2, "never between the halves");
        }
    }
}
