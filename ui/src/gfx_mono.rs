//! Text on a grid of cells, for a terminal: a monospaced system face (the design's mono font where it is installed, Cascadia Mono or
//! Consolas otherwise; no font file is shipped) whose every glyph advances by exactly one cell, so that a run of text drawn at once
//! stays on the grid whatever the text. A child module of `gfx`: it uses the renderer's private parts.
//!
//! A layout is made for each run and dropped after it is drawn. A terminal repaints only when something changed, and a few hundred
//! layouts take a few milliseconds, while a cache of them would keep ~18 KB each for as long as the window lives.

use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_CONTEXTUAL_ALTERNATES, DWRITE_FONT_FEATURE_TAG_CONTEXTUAL_LIGATURES, DWRITE_FONT_FEATURE_TAG_STANDARD_LIGATURES, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE, DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE,
    DWRITE_WORD_WRAPPING_NO_WRAP, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout1, IDWriteTypography,
};
use windows::core::{HSTRING, Interface, w};
use windows_numerics::Vector2;

use super::{Canvas, Gfx, Rgba};

/// The faces tried, the first installed one wins.
const MONO_FACES: [&str; 5] = ["JetBrains Mono", "Cascadia Mono", "Consolas", "Lucida Console", "Courier New"];

/// `D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT`: an emoji is drawn in colour.
const COLOR_FONT: D2D1_DRAW_TEXT_OPTIONS = D2D1_DRAW_TEXT_OPTIONS(4);

thread_local! {
    static FACE: RefCell<Option<&'static str>> = const { RefCell::new(None) };
    static FORMATS: RefCell<HashMap<(u32, bool, bool), IDWriteTextFormat>> = RefCell::new(HashMap::new());
    static PLAIN: RefCell<Option<IDWriteTypography>> = const { RefCell::new(None) };
}

/// Ligatures off (`font-feature-settings: 'calt' 0, 'liga' 0` of the design): `-->` is three characters in three cells, whatever the face.
fn plain_text(dw: &IDWriteFactory) -> Option<IDWriteTypography> {
    if let Some(t) = PLAIN.with(|p| p.borrow().clone()) {
        return Some(t);
    }
    // SAFETY: plain DirectWrite object creation.
    let ty = unsafe {
        let ty = dw.CreateTypography().ok()?;
        for tag in [DWRITE_FONT_FEATURE_TAG_CONTEXTUAL_ALTERNATES, DWRITE_FONT_FEATURE_TAG_STANDARD_LIGATURES, DWRITE_FONT_FEATURE_TAG_CONTEXTUAL_LIGATURES] {
            let _ = ty.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: tag, parameter: 0 });
        }
        ty
    };
    PLAIN.with(|p| *p.borrow_mut() = Some(ty.clone()));
    Some(ty)
}

/// The family of the monospaced face of this machine.
fn face(dw: &IDWriteFactory) -> &'static str {
    if let Some(f) = FACE.with(|f| *f.borrow()) {
        return f;
    }
    let mut coll = None;
    // SAFETY: reads the system font collection into locals.
    let found = unsafe { dw.GetSystemFontCollection(&mut coll, false).ok().and(coll) }.and_then(|coll| {
        MONO_FACES.into_iter().find(|name| {
            let (mut idx, mut hit) = (0u32, windows::core::BOOL(0));
            // SAFETY: `coll` is live; the out-params are locals.
            unsafe { coll.FindFamilyName(&HSTRING::from(*name), &mut idx, &mut hit) }.is_ok() && hit.as_bool()
        })
    });
    let f = found.unwrap_or(MONO_FACES[4]);
    FACE.with(|c| *c.borrow_mut() = Some(f));
    f
}

impl Gfx {
    /// The family a terminal draws with on this machine.
    #[must_use]
    pub fn mono_face(&self) -> &'static str {
        face(&self.dwrite)
    }

    fn mono_format(&mut self, size: f32, bold: bool, italic: bool) -> Option<IDWriteTextFormat> {
        let key = (size.to_bits(), bold, italic);
        if let Some(f) = FORMATS.with(|m| m.borrow().get(&key).cloned()) {
            return Some(f);
        }
        let family = face(&self.dwrite);
        let style: DWRITE_FONT_STYLE = if italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL };
        // SAFETY: plain DirectWrite object creation.
        let t = unsafe {
            self.dwrite
                .CreateTextFormat(&HSTRING::from(family), None, DWRITE_FONT_WEIGHT(if bold { 700 } else { 400 }), style, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us"))
                .ok()?
        };
        // SAFETY: `t` is a live text format.
        unsafe {
            let _ = t.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = t.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        }
        FORMATS.with(|m| m.borrow_mut().insert(key, t.clone()));
        Some(t)
    }

    /// One cell of the grid at `size` px, DIPs: as wide as the face's digits and a whole number of device pixels (so that the rows and
    /// columns of a frame never seam), `line` times the face's own line height tall.
    pub fn mono_cell(&mut self, size: f32, line: f32) -> (f32, f32) {
        let fallback = (size * 0.6, (size * 1.3 * line).round());
        let Some(fmt) = self.mono_format(size, false, false) else { return fallback };
        let wide: Vec<u16> = "0000000000".encode_utf16().collect();
        // SAFETY: a layout of a live format; the metrics go into a local.
        let m = unsafe {
            let Ok(lay) = self.dwrite.CreateTextLayout(&wide, &fmt, 4096.0, size * 4.0) else { return fallback };
            let mut m = DWRITE_TEXT_METRICS::default();
            if lay.GetMetrics(&mut m).is_err() {
                return fallback;
            }
            m
        };
        let s = self.scale;
        let w = ((m.widthIncludingTrailingWhitespace / 10.0 * s) - 0.02).ceil().max(1.0) / s;
        let h = (m.height * line * s).round().max(1.0) / s;
        (w, h)
    }
}

impl Canvas<'_> {
    /// See [`Gfx::mono_cell`].
    pub fn mono_cell(&mut self, size: f32, line: f32) -> (f32, f32) {
        self.g.mono_cell(size, line)
    }

    /// `s` on the grid: its first glyph in the cell whose top left corner is `(x, y)`, each next one a cell to the right. Whatever
    /// the face's own advance is, a glyph takes one cell, so a run may hold any narrow text; a wide character is drawn alone.
    #[allow(clippy::too_many_arguments)] // where, how big, how, in which colour: the call of every run of a row
    pub fn mono_text(&mut self, s: &str, x: f32, y: f32, cell: (f32, f32), size: f32, bold: bool, italic: bool, c: Rgba) {
        if c.a <= 0.0 || s.is_empty() {
            return;
        }
        let Some(fmt) = self.g.mono_format(size, bold, italic) else { return };
        let wide: Vec<u16> = s.encode_utf16().collect();
        // SAFETY: plain DirectWrite layout creation and drawing inside BeginDraw/EndDraw.
        unsafe {
            let w = cell.0 * wide.len() as f32 + cell.0 * 2.0;
            let Ok(lay) = self.g.dwrite.CreateTextLayout(&wide, &fmt, w, cell.1) else { return };
            let Ok(lay) = lay.cast::<IDWriteTextLayout1>() else { return };
            let all = DWRITE_TEXT_RANGE { startPosition: 0, length: wide.len() as u32 };
            let _ = lay.SetCharacterSpacing(0.0, 0.0, cell.0, all);
            if let Some(ty) = plain_text(&self.g.dwrite) {
                let _ = lay.SetTypography(&ty, all);
            }
            let (rt, b) = (self.rt(), self.brush(c));
            rt.DrawTextLayout(Vector2 { X: x, Y: y }, &lay, &b, COLOR_FONT);
        }
    }
}
