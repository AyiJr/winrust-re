//! Colours: a straight-alpha [`Rgba`] that remembers its design token or its light-mode twin.

use super::*;

/// A straight-alpha colour (D2D premultiplies for the target). A colour written as one of the design's dark literals (`css`, `hex`)
/// or as the ink (`white`) also remembers which colour token it is: while light mode is on, it is drawn as the token's light value
/// (`style::TOKENS`), with its own alpha. `r`, `g`, `b` are always the dark-mode value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
    tok: u8,
    /// `0x0100_0000 | 0xRRGGBB`: the light-mode value an app wrote beside the dark one ([`Rgba::pair`]); 0 = none.
    light: u32,
}

impl Rgba {
    pub const TRANSPARENT: Rgba = Rgba::new(0.0, 0.0, 0.0, 0.0);

    #[must_use]
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a, tok: 0, light: 0 }
    }

    /// An app's own colour as the mockup's CSS writes it: the dark value and the light one (`[data-theme=light]{--win:..}`),
    /// `0xRRGGBB` each. It needs no entry in `style::TOKENS`, so apps do not touch the bar's table.
    #[must_use]
    pub const fn pair(dark: u32, light: u32) -> Self {
        let c = Self::hex_plain(dark);
        Self { light: 0x0100_0000 | (light & 0x00ff_ffff), ..c }
    }

    const fn hex_plain(rgb: u32) -> Self {
        Self::new(((rgb >> 16) & 255) as f32 / 255.0, ((rgb >> 8) & 255) as f32 / 255.0, (rgb & 255) as f32 / 255.0, 1.0)
    }

    /// `0xRRGGBB` as written in the design.
    #[must_use]
    pub const fn hex(rgb: u32) -> Self {
        let c = Self::new(((rgb >> 16) & 255) as f32 / 255.0, ((rgb >> 8) & 255) as f32 / 255.0, (rgb & 255) as f32 / 255.0, 1.0);
        Self { tok: style::token((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8), ..c }
    }

    /// CSS `rgba(r, g, b, a)` as written in the design.
    #[must_use]
    pub const fn css(r: u8, g: u8, b: u8, a: f32) -> Self {
        Self { tok: style::token(r, g, b), ..Self::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a) }
    }

    /// A GDI `COLORREF` (`0x00BBGGRR`, what `winrust_common::style::pal()` hands out).
    #[must_use]
    pub const fn colorref(c: u32) -> Self {
        Self::new((c & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, ((c >> 16) & 255) as f32 / 255.0, 1.0)
    }

    /// The ink at `a`: every hover and pressed fill of the design is `rgba(var(--ink),a)`, white in dark mode, near-black in light.
    #[must_use]
    pub const fn white(a: f32) -> Self {
        Self { tok: style::INK_TOKEN, ..Self::new(1.0, 1.0, 1.0, a) }
    }

    /// Selected labels: white in dark mode, `--t1` in light (the design's `#fff` that became a text token).
    #[must_use]
    pub const fn strong(a: f32) -> Self {
        Self { tok: style::STRONG_TOKEN, ..Self::new(1.0, 1.0, 1.0, a) }
    }

    /// White that stays white in both modes (`#fff` on an accent fill, the recording's red): the design's few literal whites.
    #[must_use]
    pub const fn pure_white(a: f32) -> Self {
        Self::new(1.0, 1.0, 1.0, a)
    }

    #[must_use]
    pub const fn alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    /// Opacity applied on top of the colour's own alpha.
    #[must_use]
    pub fn fade(self, k: f32) -> Self {
        Self { a: self.a * k.clamp(0.0, 1.0), ..self }
    }

    /// Linear blend of what is drawn (the mode's values); `t = 0` is `self`.
    #[must_use]
    pub fn mix(self, o: Rgba, t: f32) -> Self {
        let (s, o) = (self.themed(), o.themed());
        let l = |a: f32, b: f32| a + (b - a) * t;
        Self::new(l(s.r, o.r), l(s.g, o.g), l(s.b, o.b), l(s.a, o.a))
    }

    /// The colour as it is drawn now: a token's value in the current mode, the colour itself when it has none; no token left.
    #[must_use]
    pub fn themed(self) -> Self {
        if style::light() { self.in_light() } else { Self { tok: 0, light: 0, ..self } }
    }

    /// The colour in light mode (what `themed` gives while it is on).
    #[must_use]
    pub fn in_light(self) -> Self {
        if self.light != 0 {
            let v = self.light;
            return Self::new(((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, self.a);
        }
        if self.tok == 0 {
            return self;
        }
        let v = style::TOKENS[self.tok as usize - 1].1;
        // the glass surfaces are denser in light mode (`--pAdd`)
        let a = if style::is_surface_token(self.tok) { style::lifted_alpha(self.a) } else { self.a };
        Self::new(((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, a)
    }

    /// The accent (this colour) as a fill, the design's `aF`: itself on the dark style, darkened towards navy on the light one
    /// (`color-mix(in oklab, a 78%, #0c1a3c)`) so that white on it reads.
    #[must_use]
    pub fn accent_fill(self) -> Self {
        self.on_paper(false)
    }

    /// The accent as text or an icon on a surface, the design's `aT` (62 % of it in light mode).
    #[must_use]
    pub fn accent_text(self) -> Self {
        self.on_paper(true)
    }

    fn on_paper(self, text: bool) -> Self {
        if !style::light() {
            return self;
        }
        let [r, g, b] = style::accent_light([self.r, self.g, self.b], text);
        Self { r, g, b, ..self }
    }

    pub(super) fn d2d(self) -> D2D1_COLOR_F {
        let c = self.themed();
        D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a }
    }
}
