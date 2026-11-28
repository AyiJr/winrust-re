//! Box drawing and block elements, drawn by the terminal itself: a face's own glyphs stop short of the cell's edges (and rows of text are a
//! little taller than the face), so a frame made of them is dotted; drawn as filled rectangles that run from edge to edge they join.
//! `parts` is the geometry, with no drawing, so it is tested.

/// A filled rectangle of a cell, DIPs from the cell's top left corner, and how much of the colour it takes (a shade is a quarter, a half or
/// three quarters of it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub alpha: f32,
}

macro_rules! lrud {
    ($($a:literal $b:literal $c:literal $d:literal),* $(,)?) => { [$([$a, $b, $c, $d]),*] };
}

/// The arms of U+2500 ..= U+257F as left, right, up, down: 0 none, 1 light, 2 heavy, 3 double. A dashed line is a plain one, an arc a
/// corner, and the three diagonals (U+2571 ..= U+2573) have no arms: the face draws them.
const TABLE: [[u8; 4]; 0x80] = lrud![
    1 1 0 0, 2 2 0 0, 0 0 1 1, 0 0 2 2, 1 1 0 0, 2 2 0 0, 0 0 1 1, 0 0 2 2, 1 1 0 0, 2 2 0 0, 0 0 1 1, 0 0 2 2,
    0 1 0 1, 0 2 0 1, 0 1 0 2, 0 2 0 2, 1 0 0 1, 2 0 0 1, 1 0 0 2, 2 0 0 2,
    0 1 1 0, 0 2 1 0, 0 1 2 0, 0 2 2 0, 1 0 1 0, 2 0 1 0, 1 0 2 0, 2 0 2 0,
    0 1 1 1, 0 2 1 1, 0 1 2 1, 0 1 1 2, 0 1 2 2, 0 2 2 1, 0 2 1 2, 0 2 2 2,
    1 0 1 1, 2 0 1 1, 1 0 2 1, 1 0 1 2, 1 0 2 2, 2 0 2 1, 2 0 1 2, 2 0 2 2,
    1 1 0 1, 2 1 0 1, 1 2 0 1, 2 2 0 1, 1 1 0 2, 2 1 0 2, 1 2 0 2, 2 2 0 2,
    1 1 1 0, 2 1 1 0, 1 2 1 0, 2 2 1 0, 1 1 2 0, 2 1 2 0, 1 2 2 0, 2 2 2 0,
    1 1 1 1, 2 1 1 1, 1 2 1 1, 2 2 1 1, 1 1 2 1, 1 1 1 2, 1 1 2 2, 2 1 2 1, 1 2 2 1, 2 1 1 2, 1 2 1 2, 2 2 2 1, 2 2 1 2, 2 1 2 2, 1 2 2 2, 2 2 2 2,
    1 1 0 0, 2 2 0 0, 0 0 1 1, 0 0 2 2,
    3 3 0 0, 0 0 3 3,
    0 3 0 1, 0 1 0 3, 0 3 0 3, 3 0 0 1, 1 0 0 3, 3 0 0 3,
    0 3 1 0, 0 1 3 0, 0 3 3 0, 3 0 1 0, 1 0 3 0, 3 0 3 0,
    0 3 1 1, 0 1 3 3, 0 3 3 3, 3 0 1 1, 1 0 3 3, 3 0 3 3,
    3 3 0 1, 1 1 0 3, 3 3 0 3, 3 3 1 0, 1 1 3 0, 3 3 3 0,
    3 3 1 1, 1 1 3 3, 3 3 3 3,
    0 1 0 1, 1 0 0 1, 1 0 1 0, 0 1 1 0,
    0 0 0 0, 0 0 0 0, 0 0 0 0,
    1 0 0 0, 0 0 1 0, 0 1 0 0, 0 0 0 1, 2 0 0 0, 0 0 2 0, 0 2 0 0, 0 0 0 2, 1 2 0 0, 0 0 1 2, 2 1 0 0, 0 0 2 1,
];

/// The arms of a box drawing character (left, right, up, down), `None` when it is not one this draws.
fn arms(ch: char) -> Option<[u8; 4]> {
    let n = ch as u32;
    let a = *TABLE.get(n.checked_sub(0x2500)? as usize)?;
    a.iter().any(|&x| x > 0).then_some(a)
}

/// The strokes of one axis of a cell of `len` DIPs: where each starts and how thick it is. A double line is two light ones.
fn strokes(len: f32, weight: u8, px: f32) -> Vec<(f32, f32)> {
    let snap = |v: f32| (v / px).round() * px;
    let (light, heavy, gap) = (px, 2.0 * px, 2.0 * px);
    match weight {
        0 => Vec::new(),
        2 => vec![(snap(len / 2.0 - heavy / 2.0), heavy)],
        3 => {
            let a = snap(len / 2.0 - gap / 2.0 - light);
            vec![(a, light), (a + light + gap, light)]
        }
        _ => vec![(snap(len / 2.0 - light / 2.0), light)],
    }
}

/// The span the strokes of an axis take, where its arms cross: from the first stroke's start to the last one's end. With no arm on the
/// axis it is the point in the middle of the cell.
fn span(len: f32, a: u8, b: u8, px: f32) -> (f32, f32) {
    let s: Vec<(f32, f32)> = [a, b].into_iter().flat_map(|w| strokes(len, w, px)).collect();
    let lo = s.iter().map(|x| x.0).fold(f32::MAX, f32::min);
    let hi = s.iter().map(|x| x.0 + x.1).fold(f32::MIN, f32::max);
    if s.is_empty() { (len / 2.0, len / 2.0) } else { (lo, hi) }
}

/// The rectangles of `c` in a cell of `cw` × `ch` DIPs on a device with `px` DIPs to the pixel, or `None` when the face draws it.
#[must_use]
pub fn parts(c: char, cw: f32, ch: f32, px: f32) -> Option<Vec<Part>> {
    let n = c as u32;
    if (0x2580..=0x259f).contains(&n) {
        return blocks(n, cw, ch, px);
    }
    let [l, r, u, d] = arms(c)?;
    let mut out: Vec<Part> = Vec::new();
    let mut rect = |x0: f32, y0: f32, x1: f32, y1: f32| {
        if x1 > x0 && y1 > y0 {
            out.push(Part { x: x0, y: y0, w: x1 - x0, h: y1 - y0, alpha: 1.0 });
        }
    };
    let (vx, hy) = (span(cw, u, d, px), span(ch, l, r, px));
    let double_v = u == 3 || d == 3;
    let double_h = l == 3 || r == 3;
    // the arms to the left and to the right: the strokes on their rows, each running to the vertical strokes (the inner or the outer one
    // of a double, depending on which side of the corner it is)
    for (arm, left) in [(l, true), (r, false)] {
        for (k, (y, t)) in strokes(ch, arm, px).into_iter().enumerate() {
            let x = if arm == 3 && double_v {
                let near = if k == 0 { u } else { d } != 0;
                let inner_left = vx.0 + px; // the right edge of the left stroke
                let inner_right = vx.1 - px; // the left edge of the right stroke
                match (left, near) {
                    (true, true) => inner_left,
                    (true, false) => vx.1,
                    (false, true) => inner_right,
                    (false, false) => vx.0,
                }
            } else if left {
                vx.1
            } else {
                vx.0
            };
            if left {
                rect(0.0, y, x, y + t);
            } else {
                rect(x, y, cw, y + t);
            }
        }
    }
    for (arm, up) in [(u, true), (d, false)] {
        for (k, (x, t)) in strokes(cw, arm, px).into_iter().enumerate() {
            let y = if arm == 3 && double_h {
                let near = if k == 0 { l } else { r } != 0;
                let inner_up = hy.0 + px;
                let inner_down = hy.1 - px;
                match (up, near) {
                    (true, true) => inner_up,
                    (true, false) => hy.1,
                    (false, true) => inner_down,
                    (false, false) => hy.0,
                }
            } else if up {
                hy.1
            } else {
                hy.0
            };
            if up {
                rect(x, 0.0, x + t, y);
            } else {
                rect(x, y, x + t, ch);
            }
        }
    }
    Some(out)
}

/// The block elements U+2580 ..= U+259F: halves, eighths, the shades and the quadrants. An edge falls on a whole pixel, so that the blocks
/// that stand on each other meet.
fn blocks(n: u32, cw: f32, ch: f32, px: f32) -> Option<Vec<Part>> {
    let snap = |v: f32| (v / px).round() * px;
    let p = |x: f32, y: f32, w: f32, h: f32, alpha: f32| {
        let (x0, y0, x1, y1) = (snap(x * cw), snap(y * ch), snap((x + w) * cw), snap((y + h) * ch));
        Part { x: x0, y: y0, w: x1 - x0, h: y1 - y0, alpha }
    };
    Some(match n {
        0x2580 => vec![p(0.0, 0.0, 1.0, 0.5, 1.0)],
        0x2581..=0x2587 => {
            let h = (n - 0x2580) as f32 / 8.0;
            vec![p(0.0, 1.0 - h, 1.0, h, 1.0)]
        }
        0x2588 => vec![p(0.0, 0.0, 1.0, 1.0, 1.0)],
        0x2589..=0x258f => vec![p(0.0, 0.0, (0x2590 - n) as f32 / 8.0, 1.0, 1.0)],
        0x2590 => vec![p(0.5, 0.0, 0.5, 1.0, 1.0)],
        0x2591 => vec![p(0.0, 0.0, 1.0, 1.0, 0.25)],
        0x2592 => vec![p(0.0, 0.0, 1.0, 1.0, 0.5)],
        0x2593 => vec![p(0.0, 0.0, 1.0, 1.0, 0.75)],
        0x2594 => vec![p(0.0, 0.0, 1.0, 1.0 / 8.0, 1.0)],
        0x2595 => vec![p(7.0 / 8.0, 0.0, 1.0 / 8.0, 1.0, 1.0)],
        _ => {
            // the quadrants, as bits: upper left 1, upper right 2, lower left 4, lower right 8
            const Q: [u8; 10] = [4, 8, 1, 13, 9, 7, 11, 2, 6, 14];
            let bits = Q[(n - 0x2596) as usize];
            [(0.0, 0.0), (0.5, 0.0), (0.0, 0.5), (0.5, 0.5)].into_iter().enumerate().filter(|(i, _)| bits & (1 << i) != 0).map(|(_, (x, y))| p(x, y, 0.5, 0.5, 1.0)).collect()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CW: f32 = 8.0;
    const CH: f32 = 18.0;

    fn get(c: char) -> Vec<Part> {
        parts(c, CW, CH, 1.0).unwrap()
    }

    /// The cell's area the parts fill, as a fraction.
    fn area(p: &[Part]) -> f32 {
        p.iter().map(|r| r.w * r.h).sum::<f32>() / (CW * CH)
    }

    /// Whether the point (as fractions of the cell) is under one of the parts.
    fn covers(p: &[Part], fx: f32, fy: f32) -> bool {
        let (x, y) = (fx * CW, fy * CH);
        p.iter().any(|r| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)
    }

    #[test]
    fn a_horizontal_line_runs_edge_to_edge_through_the_middle() {
        let p = get('\u{2500}');
        assert!(covers(&p, 0.01, 0.5) && covers(&p, 0.99, 0.5));
        assert!(!covers(&p, 0.5, 0.1) && !covers(&p, 0.5, 0.9));
    }

    #[test]
    fn a_vertical_line_runs_edge_to_edge_so_that_rows_of_it_join() {
        let p = get('\u{2502}');
        assert!(covers(&p, 0.5, 0.001) && covers(&p, 0.5, 0.999));
    }

    #[test]
    fn a_corner_has_two_arms_and_a_cross_four() {
        let p = get('\u{250c}');
        assert!(covers(&p, 0.99, 0.5) && covers(&p, 0.5, 0.99));
        assert!(!covers(&p, 0.01, 0.5) && !covers(&p, 0.5, 0.01));
        let x = get('\u{253c}');
        assert!(covers(&x, 0.01, 0.5) && covers(&x, 0.99, 0.5) && covers(&x, 0.5, 0.01) && covers(&x, 0.5, 0.99));
    }

    #[test]
    fn a_corner_is_closed_where_its_arms_meet() {
        // the pixel at the elbow belongs to both
        let p = get('\u{2510}');
        let (x, y) = ((CW / 2.0).round() / CW + 0.01, 0.5);
        assert!(covers(&p, x, y));
    }

    #[test]
    fn heavy_is_thicker_than_light() {
        assert!(area(&get('\u{2501}')) > area(&get('\u{2500}')) * 1.5);
    }

    #[test]
    fn a_double_line_is_two_lines_with_a_gap() {
        // each arm brings its two strokes, which meet in the middle
        let p = get('\u{2550}');
        assert_eq!(p.len(), 4);
        assert!(!covers(&p, 0.5, 0.5), "the gap between the lines is open");
        let rows: Vec<f32> = p.iter().map(|r| r.y).collect();
        assert!(rows[0] == rows[2] && rows[1] == rows[3] && rows[1] > rows[0]);
        assert!(covers(&p, 0.01, 0.5 - 2.0 / CH) && covers(&p, 0.99, 0.5 - 2.0 / CH));
    }

    #[test]
    fn a_double_corner_has_four_strokes_and_nothing_beyond_its_arms() {
        let p = get('\u{2554}');
        assert_eq!(p.len(), 4);
        assert!(!covers(&p, 0.01, 0.5), "nothing to the left of a corner");
        assert!(!covers(&p, 0.5, 0.01), "nothing above it");
        assert!(covers(&p, 0.99, 0.5 - 2.0 / CH) && covers(&p, 0.5 - 2.0 / CW, 0.99), "the outer strokes run on to the edges");
    }

    #[test]
    fn a_double_cross_leaves_the_middle_open() {
        let p = get('\u{256c}');
        assert!(!covers(&p, 0.5, 0.5));
        assert!(covers(&p, 0.01, 0.5 - 2.0 / CH) && covers(&p, 0.5 - 2.0 / CW, 0.01));
    }

    #[test]
    fn blocks_fill_what_their_name_says() {
        assert_eq!(get('\u{2588}'), [Part { x: 0.0, y: 0.0, w: CW, h: CH, alpha: 1.0 }]);
        for c in ['\u{2580}', '\u{2584}', '\u{258c}', '\u{2590}'] {
            assert!((area(&get(c)) - 0.5).abs() < 1e-6, "{c}");
        }
        assert_eq!(get('\u{2592}')[0].alpha, 0.5);
        assert!((area(&get('\u{2581}')) - 1.0 / 8.0).abs() < 0.03);
    }

    #[test]
    fn quadrants_are_the_corners_they_name() {
        let ul = get('\u{2598}');
        assert!(covers(&ul, 0.1, 0.1) && !covers(&ul, 0.9, 0.9));
        let three = get('\u{259b}');
        assert!((area(&three) - 0.75).abs() < 1e-6 && !covers(&three, 0.9, 0.9));
        let diag = get('\u{259a}');
        assert!(covers(&diag, 0.1, 0.1) && covers(&diag, 0.9, 0.9) && !covers(&diag, 0.9, 0.1));
    }

    #[test]
    fn an_edge_falls_on_a_pixel_at_any_scale() {
        // at 1.5 the pixel is two thirds of a DIP: 12 DIPs of height are 18 pixels, a seventh of them 2.57 pixels
        let px = 1.0 / 1.5;
        let p = parts('\u{2582}', 8.0, 12.0, px).unwrap();
        let top = p[0].y / px;
        assert!((top - top.round()).abs() < 1e-3, "{top}");
    }

    #[test]
    fn what_is_not_a_line_or_a_block_is_left_to_the_face() {
        assert!(parts('a', CW, CH, 1.0).is_none());
        assert!(parts('\u{2571}', CW, CH, 1.0).is_none(), "the diagonals are the face's");
        assert!(parts('\u{25a0}', CW, CH, 1.0).is_none());
    }

    #[test]
    fn the_table_names_the_arms_of_the_characters() {
        assert_eq!(arms('\u{250c}'), Some([0, 1, 0, 1]));
        assert_eq!(arms('\u{2518}'), Some([1, 0, 1, 0]));
        assert_eq!(arms('\u{251c}'), Some([0, 1, 1, 1]));
        assert_eq!(arms('\u{256c}'), Some([3, 3, 3, 3]));
        assert_eq!(arms('\u{2551}'), Some([0, 0, 3, 3]));
        assert_eq!(arms('\u{254b}'), Some([2, 2, 2, 2]));
        assert_eq!(arms('\u{2570}'), Some([0, 1, 1, 0]));
        assert_eq!(arms('\u{2574}'), Some([1, 0, 0, 0]));
        assert_eq!(arms('\u{257f}'), Some([0, 0, 2, 1]));
    }
}
