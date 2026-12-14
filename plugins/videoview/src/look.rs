//! The player's look, as the mockup's CSS and markup write it (`VideoPlayer.dc.html`; `VP:n` is its line `n`): every colour (dark value
//! and light value), size, radius, font, timing and icon path, by part of the window. The `view` files read this and decide nothing
//! themselves; a number that is not here is not in the mockup.
//!
//! Units: sizes are DIPs (the CSS px), times are milliseconds, opacities and fractions are 0.0..=1.0, a `Font` is CSS size and weight.
//! Icons are SVG path data on a 24 x 24 box: `Canvas::icon` strokes one (the stroke width given beside it is in icon units),
//! `Canvas::glyph` fills one.
//!
//! Three kinds of colour:
//! * what follows the theme is written as its two values (`pair`), or is the ink at an alpha (`ink`: white in the dark theme, `20,22,30`
//!   in the light one);
//! * what lies over the picture is white on dark in both themes (`on`, `black`, `fixed`): `VP:13` changes none of it;
//! * the accent is the user's (`accent`, and `accent_text` for text and icons on a surface, the mockup's `--accT`).
use winrust_common::style;
use winrust_ui::anim::{self, CubicBezier};
use winrust_ui::gfx::{Font, Rgba};
use winrust_ui::widgets::look as ui_look;

// ---------------------------------------------------------------------------------------------------------------------
// the theme (`VP:13-14`)

/// The window: `--win`.
pub const WIN: Rgba = Rgba::pair(0x101114, 0xf7f7f9);
/// The side panel: `--bar`.
pub const BAR: Rgba = Rgba::pair(0x17181d, 0xeef0f3);
/// Behind the cards when no video shows: `--stage`. Behind a video the stage is black in both themes (`stage::BG`).
pub const STAGE: Rgba = Rgba::pair(0x08090b, 0xe6e8ec);
/// Text, from the strongest to the faintest: `--t1` .. `--t4`.
pub const T1: Rgba = Rgba::pair(0xeceef4, 0x1b1d23);
pub const T2: Rgba = Rgba::pair(0xa3a9b8, 0x4a4f5c);
pub const T3: Rgba = Rgba::pair(0x8a90a2, 0x6a7080);
pub const T4: Rgba = Rgba::pair(0x5f6474, 0x9298a6);
/// `--red`.
pub const RED: Rgba = Rgba::pair(0xff8a8f, 0xd0343b);
/// The popovers: `--menu`, `rgba(30,31,38,.98)` and `rgba(252,252,253,.98)`.
pub const MENU: Rgba = Rgba::pair(0x1e1f26, 0xfcfcfd).alpha(0.98);
/// The trough of a segmented control: `--seg`.
pub const SEG: Rgba = ink(0.07);
/// Text on an accent fill (`#0b1220`), in both themes.
pub const ON_ACCENT: Rgba = fixed(0x0b1220, 1.0);
/// The glyph of the white play button and the text of a white button (`#0b0c10`).
pub const ON_WHITE: Rgba = fixed(0x0b0c10, 1.0);

/// `rgba(var(--ink), a)`: the hover fills, hairlines and plain buttons of the themed surfaces.
pub const fn ink(a: f32) -> Rgba {
    Rgba::pair(0xffffff, 0x14161e).alpha(a)
}

/// A colour that is the same in both themes (what lies over the picture).
pub const fn fixed(rgb: u32, a: f32) -> Rgba {
    Rgba::pair(rgb, rgb).alpha(a)
}

/// White over the picture at an alpha: `rgba(255,255,255,a)`.
pub const fn on(a: f32) -> Rgba {
    fixed(0xffffff, a)
}

/// Black over the picture at an alpha: `rgba(0,0,0,a)`.
pub const fn black(a: f32) -> Rgba {
    fixed(0x000000, a)
}

/// The toast's plate: `--toast`, `rgba(30,31,38,.96)` dark and `rgba(252,252,253,.97)` light.
pub fn toast_bg() -> Rgba {
    Rgba::pair(0x1e1f26, 0xfcfcfd).alpha(if style::light() { 0.97 } else { 0.96 })
}

/// The chosen option of a segmented control: `--segOn`, `rgba(255,255,255,.14)` dark and `#fff` light.
pub fn seg_on() -> Rgba {
    on(if style::light() { 1.0 } else { 0.14 })
}

/// `--acc`: the user's accent (`VP:307` offers four, the fork has five).
pub fn accent() -> Rgba {
    ui_look::accent()
}

/// `--accT`: the accent as text or an icon on a themed surface (62 % of it towards navy in the light theme, `VP:13`).
pub fn accent_text() -> Rgba {
    accent().accent_text()
}

/// `color-mix(in oklab, var(--acc) <k>, transparent)`: the playing queue row (`side::ROW_ON`), the drop frame (`card::DROP_BORDER`).
pub fn accent_at(k: f32) -> Rgba {
    accent().alpha(k)
}

/// The focus ring (`VP:17`): `2px solid color-mix(in oklab, var(--acc) 80%, #fff)`, 1 px off the item.
pub fn focus_ring() -> Rgba {
    ui_look::focus_ring()
}
pub const FOCUS_W: f32 = 2.0;
pub const FOCUS_OFFSET: f32 = 1.0;

/// The body text: 13 px Inter (`VP:101`).
pub const BODY: Font = Font::new(13.0, 400);
/// The same, emphasised (file name, selected rows, card names).
pub const BODY_600: Font = Font::new(13.0, 600);
pub const BODY_500: Font = Font::new(13.0, 500);
/// The small second lines and hints: 12 px.
pub const SMALL: Font = Font::new(12.0, 400);

/// `--ease`: `cubic-bezier(.22,1,.36,1)`, the mockup's own curve.
pub const EASE: CubicBezier = anim::SPRING;
/// The CSS keyword `ease`.
pub const EASE_CSS: CubicBezier = anim::EASE;
/// The CSS keyword `ease-out` (the flash).
pub const EASE_OUT: CubicBezier = CubicBezier::new(0.0, 0.0, 0.58, 1.0);
/// The CSS keyword `ease-in-out` (the playing bars of the queue).
pub const EASE_IN_OUT: CubicBezier = CubicBezier::new(0.42, 0.0, 0.58, 1.0);

/// A CSS `box-shadow: 0 <dy>px <blur>px <c>`, as `Canvas::shadow` takes it.
#[derive(Clone, Copy, Debug)]
pub struct Shadow {
    pub dy: f32,
    pub blur: f32,
    pub c: Rgba,
}

const fn shadow(dy: f32, blur: f32, a: f32) -> Shadow {
    Shadow { dy, blur, c: black(a) }
}

/// `.gl`, the glass plates over the picture (`VP:46`): HUD, resumed chip, up-next card, buffering chip, the preview's label.
pub mod glass {
    use super::*;
    /// `rgba(18,19,24,.78)`. The mockup blurs what is behind it; the first version draws the tint alone (PLAN 2.4, item 54).
    pub const BG: Rgba = fixed(0x121318, 0.78);
    /// `0 0 0 1px rgba(255,255,255,.1)`.
    pub const RING: Rgba = on(0.1);
    pub const SHADOW: Shadow = shadow(16.0, 40.0, 0.45);
    pub const TEXT: Rgba = on(1.0);
    /// `backdrop-filter: blur(24px) saturate(1.4)`, for when the ui crate can blur live video.
    pub const BLUR: f32 = 24.0;
    pub const SATURATE: f32 = 1.4;
}

/// `.btn`, the text buttons of the cards, the toast and the panels (`VP:59-61`).
pub mod btn {
    /// `filter: brightness(1.12)` on hover, `scale(.97)` while pressed.
    pub const HOVER_BRIGHTNESS: f32 = 1.12;
    pub const PRESS_SCALE: f32 = 0.97;
    pub const HOVER_MS: u32 = 160;
    pub const PRESS_MS: u32 = 120;
}

// ---------------------------------------------------------------------------------------------------------------------
// the window (`VP:104`, `VP:386`, `VP:535-539`)

pub mod window {
    use super::*;
    /// The window as the plan opens it (`Main:1811`) and the solo mockup's (`VP:386`).
    pub const SIZE: (f32, f32) = (1040.0, 585.0);
    pub const SOLO: (f32, f32) = (1160.0, 652.0);
    /// The mini player, and its distance from the work area's bottom right corner (`VP:538`).
    pub const MINI: (f32, f32) = (400.0, 225.0);
    pub const MINI_MARGIN: f32 = 24.0;
    /// The mockup's corner radius. The host draws every window of the fork with 16 and none when maximized (PLAN 2.1, item 2), so
    /// nothing in the view rounds the window itself.
    pub const RADIUS: f32 = 14.0;
    /// `0 0 0 1px rgba(0,0,0,.6), inset 0 0 0 1px rgba(var(--ink),.08), 0 40px 100px rgba(0,0,0,.55)`: the host's to draw.
    pub const RING_OUT: Rgba = black(0.6);
    pub const RING_IN: Rgba = ink(0.08);
    pub const SHADOW: Shadow = shadow(40.0, 100.0, 0.55);
    /// The morph between window sizes (`VP:19`): not in the first version (PLAN 2.1, item 10).
    pub const MORPH_MS: u32 = 420;
    /// Not in the mockup (decided in step 2.0): the smallest normal window keeps the three groups of the controls row apart, and the
    /// mini player can be made smaller by its edge down to this.
    pub const MIN: (f32, f32) = (640.0, 360.0);
    pub const MINI_MIN: (f32, f32) = (240.0, 135.0);
}

// ---------------------------------------------------------------------------------------------------------------------
// the stage: picture, subtitles, buffering, flash (`VP:107-120`)

pub mod stage {
    use super::*;
    /// Behind a video: `#000` in both themes (`VP:540`); with no video it is `super::STAGE`.
    pub const BG: Rgba = black(1.0);
    /// The ambient glow (`VP:110`): the picture again, 120 % of the stage (10 % out on every side), covering it, blurred by 70 px,
    /// saturated 1.5 times, at half opacity. Only when the picture is fitted and the glow is on.
    pub const GLOW_GROW: f32 = 1.2;
    pub const GLOW_BLUR: f32 = 70.0;
    pub const GLOW_SATURATE: f32 = 1.5;
    pub const GLOW_OPACITY: f32 = 0.5;
    /// Not in the mockup (PLAN 2.2, item 32): the long side, in pixels, of the small copy the glow is blurred from.
    pub const GLOW_PX: u32 = 64;
    /// The picture's frame glides between fit and fill (`VP:112`): `.3s var(--ease)`.
    pub const ASPECT_MS: u32 = 300;
    /// `filter: brightness(.6)` at the end of the file, `brightness(.7)` while buffering (`VP:398`).
    pub const DIM_ENDED: f32 = 0.6;
    pub const DIM_BUFFERING: f32 = 0.7;
    /// The flash of a saved frame (`VP:73-74`, `VP:114`): white from 55 % to nothing, 450 ms, `EASE_OUT`.
    pub const FLASH: Rgba = on(1.0);
    pub const FLASH_FROM: f32 = 0.55;
    pub const FLASH_MS: u32 = 450;

    /// Subtitles (`VP:117`, `VP:481`): a dark pill in the middle 80 % of the stage.
    pub const SUB_SIDE: f32 = 0.10;
    /// Above the stage's bottom edge: with the controls shown, and without.
    pub const SUB_BOTTOM_UI: f32 = 124.0;
    pub const SUB_BOTTOM: f32 = 44.0;
    /// `.sub{transition:bottom .3s var(--ease)}`.
    pub const SUB_MOVE_MS: u32 = 300;
    pub const SUB_PAD: (f32, f32) = (12.0, 4.0);
    pub const SUB_RADIUS: f32 = 6.0;
    pub const SUB_BG: Rgba = black(0.6);
    pub const SUB_TEXT: Rgba = on(1.0);
    /// `text-shadow: 0 1px 2px rgba(0,0,0,.7)`.
    pub const SUB_TEXT_SHADOW: Shadow = shadow(1.0, 2.0, 0.7);
    /// Small, medium, large (`SubSize`); weight 500, line height 1.35.
    pub const SUB_SIZES: [f32; 3] = [17.0, 22.0, 28.0];
    pub const SUB_WEIGHT: u16 = 500;
    pub const SUB_LINE: f32 = 1.35;

    /// Buffering (`VP:120`): a spinner over its label, in the middle of the stage.
    pub const SPIN_SIZE: f32 = 46.0;
    pub const SPIN_RADIUS: f32 = 19.0;
    pub const SPIN_STROKE: f32 = 4.0;
    pub const SPIN_TRACK: Rgba = on(0.2);
    pub const SPIN_ARC: Rgba = on(1.0);
    /// The arc is a quarter of the ring, starting at twelve o'clock.
    pub const SPIN_SWEEP: f32 = 90.0;
    /// One turn, linear (`VP:76`).
    pub const SPIN_MS: u32 = 900;
    pub const SPIN_GAP: f32 = 12.0;
    /// The label is a glass chip.
    pub const BUF_PAD: (f32, f32) = (12.0, 6.0);
    pub const BUF_RADIUS: f32 = 10.0;
    pub const BUF_FONT: Font = Font::new(12.5, 500);
    /// The picture's slow drift in the mockup (`VP:63-64`, 26 s) only stands in for motion; a real video moves by itself.
    pub const KEN_BURNS_MS: u32 = 26_000;
}

// ---------------------------------------------------------------------------------------------------------------------
// the cards over the stage (`VP:121`, `VP:127-158`)

pub mod card {
    use super::*;
    /// `.card`: every card comes up 8 px over 360 ms, `EASE` (`VP:71-72`).
    pub const IN_MS: u32 = 360;
    pub const IN_RISE: f32 = 8.0;

    /// Replay, at the end of the last file (`VP:121`).
    pub const REPLAY_SCRIM: Rgba = black(0.5);
    pub const REPLAY_GAP: f32 = 14.0;
    /// The white round button (`controls::PLAY_*` colours), bigger, with `icon::REPLAY_ARROW` 26 px, stroke 2.2.
    pub const REPLAY_BUTTON: f32 = 64.0;
    pub const REPLAY_ICON: (f32, f32) = (26.0, 2.2);
    pub const REPLAY_TITLE: Font = Font::new(15.0, 600);
    pub const REPLAY_SUB: Rgba = on(0.7);

    /// "Resumed from 02:08" with "Start over" (`VP:127`): a glass pill at the stage's top left.
    pub const RESUMED_AT: (f32, f32) = (20.0, 68.0);
    pub const RESUMED_H: f32 = 40.0;
    pub const RESUMED_RADIUS: f32 = 20.0;
    /// Padding left and right, and the gap between icon, text and button.
    pub const RESUMED_PAD: (f32, f32) = (14.0, 6.0);
    pub const RESUMED_GAP: f32 = 10.0;
    /// `icon::CLOCK`, 15 px, stroke 2.
    pub const RESUMED_ICON: (f32, f32) = (15.0, 2.0);
    /// The pill's button: 28 high, 12 padding, `rgba(255,255,255,.16)`, white 600.
    pub const PILL_BUTTON_H: f32 = 28.0;
    pub const PILL_BUTTON_PAD: f32 = 12.0;
    pub const PILL_BUTTON_RADIUS: f32 = 14.0;
    pub const PILL_BUTTON_BG: Rgba = on(0.16);

    /// "Up next in 5 s" (`VP:130-134`): a glass card at the stage's bottom right.
    pub const UP_RIGHT: f32 = 20.0;
    pub const UP_BOTTOM: f32 = 128.0;
    pub const UP_W: f32 = 340.0;
    pub const UP_PAD: f32 = 12.0;
    pub const UP_RADIUS: f32 = 16.0;
    pub const UP_GAP: f32 = 12.0;
    pub const UP_THUMB: (f32, f32) = (112.0, 63.0);
    pub const UP_THUMB_RADIUS: f32 = 9.0;
    pub const UP_THUMB_BG: Rgba = black(1.0);
    /// The duration in the thumbnail's corner: 5 px in, `1px 5px` padding, radius 5, `rgba(0,0,0,.72)`, 11 px 600 tabular.
    pub const BADGE_INSET: f32 = 5.0;
    pub const BADGE_PAD: (f32, f32) = (5.0, 1.0);
    pub const BADGE_RADIUS: f32 = 5.0;
    pub const BADGE_BG: Rgba = black(0.72);
    pub const BADGE_FONT: Font = Font::new(11.0, 600).tabular();
    /// The text column: "Up next in 5 s" (12 px, white 70 %, tabular), the name (600), 3 px between.
    pub const UP_TEXT_GAP: f32 = 3.0;
    pub const UP_LABEL: Font = Font::new(12.0, 400).tabular();
    pub const UP_LABEL_COLOR: Rgba = on(0.7);
    /// Cancel and Play now share the width, 6 px apart, at the card's bottom.
    pub const UP_BUTTON_H: f32 = 28.0;
    pub const UP_BUTTON_GAP: f32 = 6.0;
    pub const UP_BUTTON_PAD: f32 = 8.0;
    pub const UP_BUTTON_RADIUS: f32 = 9.0;
    /// Cancel: `rgba(255,255,255,.14)`, white 500. Play now: white, `ON_WHITE` 600.
    pub const UP_CANCEL_BG: Rgba = on(0.14);
    pub const UP_GO_BG: Rgba = on(1.0);

    /// "Can't play <name>" (`VP:138-144`): centred, on the themed stage.
    pub const ERR_GAP: f32 = 14.0;
    pub const ERR_SIDE_PAD: f32 = 40.0;
    /// The tile: 72, radius 20, `ink(.05)` with an inset `ink(.08)` line, `icon::NO_VIDEO` 30 px stroke 1.7 in `T3`.
    pub const ERR_TILE: f32 = 72.0;
    pub const ERR_TILE_RADIUS: f32 = 20.0;
    pub const ERR_TILE_BG: Rgba = ink(0.05);
    pub const ERR_TILE_RING: Rgba = ink(0.08);
    pub const ERR_ICON: (f32, f32) = (30.0, 1.7);
    /// Title (16 px 600, `T1`) and the reason (13 px, line height 1.5, `T2`), 6 px apart, at most 440 wide.
    pub const ERR_TEXT_GAP: f32 = 6.0;
    pub const ERR_TEXT_W: f32 = 440.0;
    pub const ERR_TITLE: Font = Font::new(16.0, 600);
    pub const ERR_LINE: f32 = 1.5;
    /// The buttons: 4 px lower than the gap, 8 px apart, 34 high, 14 padding, radius 10.
    pub const ERR_BUTTONS_TOP: f32 = 4.0;
    pub const ERR_BUTTON_GAP: f32 = 8.0;
    pub const ERR_BUTTON_H: f32 = 34.0;
    pub const ERR_BUTTON_PAD: f32 = 14.0;
    pub const BUTTON_RADIUS: f32 = 10.0;
    /// A plain button: `ink(.08)`, weight 500. A main one: the accent, `ON_ACCENT`, weight 600.
    pub const BUTTON_PLAIN: Rgba = ink(0.08);

    /// "No video open" (`VP:145-152`).
    pub const EMPTY_GAP: f32 = 16.0;
    /// The app tile, big: 84, radius 24, `tile::*` colours, the mark 54 px, a shadow under it.
    pub const EMPTY_TILE: f32 = 84.0;
    pub const EMPTY_TILE_RADIUS: f32 = 24.0;
    pub const EMPTY_MARK: f32 = 54.0;
    pub const EMPTY_TILE_SHADOW: Shadow = shadow(14.0, 34.0, 0.35);
    pub const EMPTY_TEXT_GAP: f32 = 6.0;
    pub const EMPTY_TITLE: Font = Font::new(17.0, 600);
    /// The buttons: 8 px apart, 36 high, 16 padding, radius `BUTTON_RADIUS`.
    pub const EMPTY_BUTTON_GAP: f32 = 8.0;
    pub const EMPTY_BUTTON_H: f32 = 36.0;
    pub const EMPTY_BUTTON_PAD: f32 = 16.0;
    /// The formats line: 12 px, `T3`. Not translated.
    pub const EMPTY_FORMATS: &str = "MP4 · MKV · WebM · MOV · AVI";

    /// "Drop to open" (`VP:153-158`): 14 px inside the stage, over everything but the window buttons.
    pub const DROP_INSET: f32 = 14.0;
    pub const DROP_RADIUS: f32 = 18.0;
    /// `border: 2px dashed color-mix(in oklab, var(--acc) 80%, transparent)`.
    pub const DROP_BORDER_W: f32 = 2.0;
    pub const DROP_BORDER_ACCENT: f32 = 0.8;
    /// `color-mix(in oklab, var(--acc) 12%, rgba(8,9,11,.82))`: 12 % of the accent over this.
    pub const DROP_BG: Rgba = fixed(0x08090b, 0.82);
    pub const DROP_BG_ACCENT: f32 = 0.12;
    pub const DROP_GAP: f32 = 10.0;
    /// `icon::DROP`, 34 px, stroke 1.8, in the accent.
    pub const DROP_ICON: (f32, f32) = (34.0, 1.8);
    pub const DROP_TITLE: Font = Font::new(15.0, 600);
    pub const DROP_TITLE_COLOR: Rgba = on(1.0);
    pub const DROP_SUB: Rgba = on(0.7);
    /// It comes in over 200 ms, `EASE`, from 98 % of its size (`VP:87-88`).
    pub const DROP_IN_MS: u32 = 200;
    pub const DROP_IN_SCALE: f32 = 0.98;
}

/// The app's tile: the orange square with three play triangles (`VP:147`, `VP:163`).
pub mod tile {
    use super::*;
    /// `linear-gradient(145deg, #ff8a65, #d6452b)` with `inset 0 0 0 1px rgba(255,255,255,.18)`.
    pub const ANGLE: f32 = 145.0;
    pub const FROM: Rgba = fixed(0xff8a65, 1.0);
    pub const TO: Rgba = fixed(0xd6452b, 1.0);
    pub const RING: Rgba = on(0.18);
    /// The three triangles from the back to the front: path, opacity (of fill and outline both), outline width in icon units.
    pub const MARK: [(&str, f32, f32); 3] = [("M4.6 8.2v7.6l5.6-3.8z", 0.3, 1.6), ("M8.3 7.4v9.2l6.8-4.6z", 0.55, 1.6), ("M12.2 6.4v11.2l8.2-5.6z", 1.0, 1.8)];
}

// ---------------------------------------------------------------------------------------------------------------------
// the HUD pill and the toast (`VP:65-70`, `VP:124`, `VP:253-259`)

pub mod hud {
    use super::*;
    /// A glass pill centred at this share of the stage's height: 42 %, and the middle in the mini player (`VP:562`).
    pub const AT: f32 = 0.42;
    pub const AT_MINI: f32 = 0.5;
    pub const H: f32 = 44.0;
    pub const RADIUS: f32 = 22.0;
    /// Padding left and right, and the gap between the icon and the text.
    pub const PAD: (f32, f32) = (14.0, 16.0);
    pub const GAP: f32 = 9.0;
    pub const FONT: Font = Font::new(15.0, 600).tabular();
    /// The icon: 20 px, stroke 2; play and pause are filled as well (`icon::hud`).
    pub const ICON: (f32, f32) = (20.0, 2.0);
    /// `vp_hud`, 900 ms, `EASE_CSS`: in by 15 % (opacity 0 to 1, scale 0.9 to 1), held to 70 %, then out to opacity 0 and scale 1.04.
    pub const MS: u32 = 900;
    pub const IN_UNTIL: f32 = 0.15;
    pub const HOLD_UNTIL: f32 = 0.70;
    pub const IN_SCALE: f32 = 0.9;
    pub const OUT_SCALE: f32 = 1.04;
}

pub mod toast {
    use super::*;
    /// Centred in the stage, this far above its bottom edge: with the controls shown, and without (`VP:566`).
    pub const BOTTOM_UI: f32 = 124.0;
    pub const BOTTOM: f32 = 28.0;
    pub const H: f32 = 40.0;
    pub const RADIUS: f32 = 20.0;
    /// Padding left and right; with no button the right side gets `NO_ACTION` more (`VP:257`).
    pub const PAD: (f32, f32) = (16.0, 6.0);
    pub const GAP: f32 = 12.0;
    pub const NO_ACTION: f32 = 10.0;
    /// The plate is `toast_bg()`, the text `T1`; `0 0 0 1px rgba(0,0,0,.2), inset 0 0 0 1px rgba(var(--ink),.1), 0 16px 40px rgba(0,0,0,.35)`.
    pub const RING_OUT: Rgba = black(0.2);
    pub const RING_IN: Rgba = ink(0.1);
    pub const SHADOW: Shadow = shadow(16.0, 40.0, 0.35);
    /// The button: 28 high, 12 padding, radius 14, `ink(.1)`, weight 600 in `accent_text()`.
    pub const BUTTON_H: f32 = 28.0;
    pub const BUTTON_PAD: f32 = 12.0;
    pub const BUTTON_RADIUS: f32 = 14.0;
    pub const BUTTON_BG: Rgba = ink(0.1);
    /// `vp_toast`, 4200 ms, `EASE_CSS`: in by 8 % (opacity 0 to 1, up 10 px), held to 90 %, then out.
    pub const MS: u32 = 4200;
    pub const IN_UNTIL: f32 = 0.08;
    pub const HOLD_UNTIL: f32 = 0.90;
    pub const IN_RISE: f32 = 10.0;
}

// ---------------------------------------------------------------------------------------------------------------------
// the top overlay and the window buttons (`VP:29-34`, `VP:45`, `VP:161-166`, `VP:287`, `VP:486-489`)

pub mod top {
    use super::*;
    /// The overlay's height: also the window's caption (PLAN 1.6).
    pub const H: f32 = 96.0;
    /// Padding: top, left, and right (the room of the window buttons; `PAD_RIGHT_SIDE` when the side panel is open and they sit over it).
    pub const PAD_TOP: f32 = 12.0;
    pub const PAD_LEFT: f32 = 16.0;
    pub const PAD_RIGHT: f32 = 120.0;
    pub const PAD_RIGHT_SIDE: f32 = 16.0;
    pub const GAP: f32 = 10.0;
    /// Over a video: `linear-gradient(to bottom, rgba(0,0,0,.7), rgba(0,0,0,.34) 50%, transparent)` and white text with
    /// `text-shadow: 0 1px 2px rgba(0,0,0,.5)`. With no video: no gradient, `T1`, no shadow.
    pub const SCRIM: [(f32, Rgba); 3] = [(0.0, black(0.7)), (0.5, black(0.34)), (1.0, black(0.0))];
    pub const TEXT: Rgba = on(1.0);
    pub const TEXT_SHADOW: Shadow = shadow(1.0, 2.0, 0.5);
    /// The app tile (`tile::*`): 28, radius 8, the mark 18 px.
    pub const TILE: f32 = 28.0;
    pub const TILE_RADIUS: f32 = 8.0;
    pub const TILE_MARK: f32 = 18.0;
    /// The title's row is as high as the tile; name (600), "1 of 5" (12 px tabular at 70 %) and the chips, 8 px apart.
    pub const ROW_H: f32 = 28.0;
    pub const ROW_GAP: f32 = 8.0;
    pub const NAME: Font = BODY_600;
    pub const COUNT: Font = Font::new(12.0, 400).tabular();
    pub const COUNT_OPACITY: f32 = 0.7;
    /// `.chip`: 20 high, 7 padding, radius 6, `rgba(255,255,255,.14)`, 11 px 600 tracked 0.02 em, white 90 %.
    pub const CHIP_H: f32 = 20.0;
    pub const CHIP_PAD: f32 = 7.0;
    pub const CHIP_RADIUS: f32 = 6.0;
    pub const CHIP_BG: Rgba = on(0.14);
    pub const CHIP_FONT: Font = Font::new(11.0, 600).tracking(0.02);
    pub const CHIP_TEXT: Rgba = on(0.9);

    /// `.ov`, both overlays (`VP:20`, `VP:542`): they fade over 280 ms (`EASE_CSS`) and slide over 320 ms (`EASE`), the top one 10 px
    /// up and the bottom one 12 px down.
    pub const FADE_MS: u32 = 280;
    pub const SLIDE_MS: u32 = 320;
    pub const SLIDE: f32 = 10.0;

    /// `.wb`, the round window buttons: 12 px from the window's top right corner, 8 px apart, 28 across.
    pub const WB_INSET: f32 = 12.0;
    pub const WB_GAP: f32 = 8.0;
    pub const WB: f32 = 28.0;
    /// Over a video: `rgba(255,255,255,.12)` and white 86 %; hovered `rgba(255,255,255,.24)` and white.
    pub const WB_BG: Rgba = on(0.12);
    pub const WB_ICON: Rgba = on(0.86);
    pub const WB_BG_HOVER: Rgba = on(0.24);
    pub const WB_ICON_HOVER: Rgba = on(1.0);
    /// Over the side panel or with no video (`VP:543`): `ink(.08)` and `T2`.
    pub const WB_BG_PLAIN: Rgba = ink(0.08);
    /// Close, hovered: `rgba(229,72,77,.85)`, white, and the cross turns a quarter over 280 ms (`EASE`).
    pub const WB_CLOSE_HOVER: Rgba = fixed(0xe5484d, 0.85);
    pub const WB_CLOSE_TURN: f32 = 90.0;
    pub const WB_TURN_MS: u32 = 280;
    pub const WB_PRESS_SCALE: f32 = 0.86;
    /// Background and colour over 180 ms, the press over 160 ms.
    pub const WB_HOVER_MS: u32 = 180;
    pub const WB_PRESS_MS: u32 = 160;
    /// The glyph: 12 px, stroke 2.2 (`icon::WIN_*`).
    pub const WB_GLYPH: (f32, f32) = (12.0, 2.2);
}

// ---------------------------------------------------------------------------------------------------------------------
// the bottom controls (`VP:21-28`, `VP:42-44`, `VP:168-205`)

pub mod controls {
    use super::*;
    /// Padding: 44 above the seek bar, 20 at the sides, 12 under the buttons.
    pub const PAD_TOP: f32 = 44.0;
    pub const PAD_SIDE: f32 = 20.0;
    pub const PAD_BOTTOM: f32 = 12.0;
    /// The buttons' row starts 6 px under the seek bar's row and is as high as the play button.
    pub const ROW_TOP: f32 = 6.0;
    pub const ROW_H: f32 = PLAY;
    /// The whole overlay: 44 + 22 + 6 + 48 + 12.
    pub const H: f32 = PAD_TOP + seekbar::ROW_H + ROW_TOP + ROW_H + PAD_BOTTOM;
    /// `linear-gradient(to top, rgba(0,0,0,.82), rgba(0,0,0,.5) 55%, transparent)`: listed from the top down.
    pub const SCRIM: [(f32, Rgba); 3] = [(0.0, black(0.0)), (0.45, black(0.5)), (1.0, black(0.82))];
    /// It slides 12 px down as it fades (`top::FADE_MS`, `top::SLIDE_MS`).
    pub const SLIDE: f32 = 12.0;
    /// Three groups, `1fr auto 1fr`, 12 px apart: time and chapter (10 px between), transport (6), the rest at the right (2).
    pub const GROUP_GAP: f32 = 12.0;
    pub const LEFT_GAP: f32 = 10.0;
    pub const MID_GAP: f32 = 6.0;
    pub const RIGHT_GAP: f32 = 2.0;

    /// `.cb`: a 36 px button, radius 10, white 86 %; hovered `rgba(255,255,255,.14)` and white; pressed in (a menu open, a panel
    /// shown) `rgba(255,255,255,.18)` and white; 0.9 of its size while held.
    pub const BUTTON: f32 = 36.0;
    pub const BUTTON_RADIUS: f32 = 10.0;
    pub const ICON: Rgba = on(0.86);
    pub const ICON_HOVER: Rgba = on(1.0);
    pub const BG_HOVER: Rgba = on(0.14);
    pub const BG_ON: Rgba = on(0.18);
    pub const PRESS_SCALE: f32 = 0.9;
    pub const HOVER_MS: u32 = 150;
    pub const PRESS_MS: u32 = 120;
    /// Previous and Next at an end of the queue (`VP:549`).
    pub const DISABLED: f32 = 0.4;
    /// `.cb.txt`, the speed label: at least 44 wide, 9 padding, 12.5 px 600 tabular; white when the speed is not 1.
    pub const TEXT_MIN_W: f32 = 44.0;
    pub const TEXT_PAD: f32 = 9.0;
    pub const TEXT_FONT: Font = Font::new(12.5, 600).tabular();
    /// The time button (`VP:183`): 8 padding, 13 px 600 tabular; " / 12:48" after it at 60 %, weight 500.
    pub const TIME_PAD: f32 = 8.0;
    pub const TIME_FONT: Font = Font::new(13.0, 600).tabular();
    pub const TIME_TOTAL_FONT: Font = Font::new(13.0, 500).tabular();
    pub const TIME_TOTAL_OPACITY: f32 = 0.6;
    /// The chapter beside it (`VP:184`): a 3 px dot, 6 px, the name in 12.5 px, all white 72 %.
    pub const CHAPTER_DOT: f32 = 3.0;
    pub const CHAPTER_GAP: f32 = 6.0;
    pub const CHAPTER_FONT: Font = Font::new(12.5, 400);
    pub const CHAPTER_COLOR: Rgba = on(0.72);

    /// `.pp`, the play button: 48, round, white with an `ON_WHITE` glyph of 20 px; 1.06 hovered, 0.94 held, over 160 ms.
    pub const PLAY: f32 = 48.0;
    pub const PLAY_BG: Rgba = on(1.0);
    pub const PLAY_GLYPH: f32 = 20.0;
    pub const PLAY_HOVER_SCALE: f32 = 1.06;
    pub const PLAY_PRESS_SCALE: f32 = 0.94;
    pub const PLAY_MS: u32 = 160;

    /// Icon sizes and stroke widths (`icon::*`): Previous and Next are filled at 18; back and forward 10 s are stroked at 20;
    /// mute, subtitles, queue, mini are stroked at 19; full screen at 19 with stroke 2; More is three filled dots at 18.
    pub const SKIP_GLYPH: f32 = 18.0;
    pub const JUMP_ICON: (f32, f32) = (20.0, 1.9);
    pub const SIDE_ICON: (f32, f32) = (19.0, 1.9);
    pub const FULL_ICON: (f32, f32) = (19.0, 2.0);
    pub const MORE_GLYPH: f32 = 18.0;
    /// The dots of More: radius 1.7 at x 5.5, 12 and 18.5, y 12, in icon units.
    pub const MORE_DOT: f32 = 1.7;
    pub const MORE_DOTS_X: [f32; 3] = [5.5, 12.0, 18.5];
    /// "10" inside the back and forward arrows: 7.2 px 700 in icon units, centred at x 12.2 (back) and 11.8 (forward), baseline 15.6.
    pub const JUMP_TEXT: f32 = 7.2;
    pub const JUMP_TEXT_X: (f32, f32) = (12.2, 11.8);
    pub const JUMP_TEXT_BASELINE: f32 = 15.6;
    /// Under the subtitles button while a track is on: a 14 x 2 accent line, 3 px from the button's bottom.
    pub const SUBS_MARK: (f32, f32) = (14.0, 2.0);
    pub const SUBS_MARK_BOTTOM: f32 = 3.0;

    /// `.vl`, the volume slider: 68 x 4, radius 2, `rgba(255,255,255,.26)`, 4 px from the mute button and 10 from the next one.
    pub const VOLUME_W: f32 = 68.0;
    pub const VOLUME_H: f32 = 4.0;
    pub const VOLUME_TRACK: Rgba = on(0.26);
    pub const VOLUME_FILL: Rgba = on(1.0);
    pub const VOLUME_MARGIN: (f32, f32) = (4.0, 10.0);
    /// Its knob: 12, white, `0 1px 3px rgba(0,0,0,.5)`.
    pub const VOLUME_KNOB: f32 = 12.0;
    pub const VOLUME_KNOB_SHADOW: Shadow = shadow(1.0, 3.0, 0.5);
    /// The pointer takes it within 10 px above and under the track (`VP:195`).
    pub const VOLUME_REACH: f32 = 10.0;
}

pub mod seekbar {
    use super::*;
    /// `.sk`: the row the pointer takes is 22 high; the track in its middle is 4, and 6 while hovered or dragged (140 ms, `EASE_CSS`).
    pub const ROW_H: f32 = 22.0;
    pub const TRACK: f32 = 4.0;
    pub const TRACK_HOVER: f32 = 6.0;
    pub const GROW_MS: u32 = 140;
    /// One segment per chapter, 3 px apart (`seek::GAP`), radius 3.
    pub const GAP: f32 = crate::seek::GAP;
    pub const RADIUS: f32 = 3.0;
    /// From the bottom layer up: the segment, the buffered part, the hovered part (only ahead of the position), the played part.
    pub const BG: Rgba = on(0.26);
    pub const BUFFERED: Rgba = on(0.36);
    pub const HOVER: Rgba = on(0.3);
    // the played part is `accent()`
    /// `.skk`, the knob: 14, white, `0 1px 4px rgba(0,0,0,.5)`; it grows from nothing on hover or drag (140 ms, `EASE`).
    pub const KNOB: f32 = 14.0;
    pub const KNOB_SHADOW: Shadow = shadow(1.0, 4.0, 0.5);
    /// The A and B marks of a loop (`VP:175`): 2 x 20, radius 1, 1 px under the row's top, `#ffd166`; the letter 10 px 700 above it,
    /// its top 15 px over the mark's.
    pub const MARK: Rgba = fixed(0xffd166, 1.0);
    pub const MARK_SIZE: (f32, f32) = (2.0, 20.0);
    pub const MARK_TOP: f32 = 1.0;
    pub const MARK_FONT: Font = Font::new(10.0, 700);
    pub const MARK_LABEL_UP: f32 = 15.0;

    /// The preview (`VP:177`): a 176 x 99 frame, its bottom 26 px over the row's bottom, centred on the pointer and kept inside the
    /// bar (`seek::preview_left`); under the frame, 6 px lower, a glass label with the time and the chapter.
    pub const PREVIEW: (f32, f32) = (crate::seek::PREVIEW_W, 99.0);
    pub const PREVIEW_BOTTOM: f32 = 26.0;
    pub const PREVIEW_RADIUS: f32 = 10.0;
    pub const PREVIEW_BG: Rgba = black(1.0);
    /// `0 0 0 2px rgba(255,255,255,.9), 0 12px 30px rgba(0,0,0,.6)`.
    pub const PREVIEW_RING: (f32, Rgba) = (2.0, on(0.9));
    pub const PREVIEW_SHADOW: Shadow = shadow(12.0, 30.0, 0.6);
    pub const PREVIEW_GAP: f32 = 6.0;
    /// The label: `4px 10px` padding, radius 9, at most as wide as the frame; the time 13 px 600 tabular, 1 px, the chapter 12 px
    /// white 72 % in at most 156.
    pub const LABEL_PAD: (f32, f32) = (10.0, 4.0);
    pub const LABEL_RADIUS: f32 = 9.0;
    pub const LABEL_GAP: f32 = 1.0;
    pub const LABEL_TIME: Font = Font::new(13.0, 600).tabular();
    pub const LABEL_CHAPTER: Font = SMALL;
    pub const LABEL_CHAPTER_COLOR: Rgba = on(0.72);
    pub const LABEL_CHAPTER_W: f32 = 156.0;
}

// ---------------------------------------------------------------------------------------------------------------------
// the popovers (`VP:47-55`, `VP:207-238`, `VP:493-514`)

pub mod pop {
    use super::*;
    /// Their bottom edge is this far above the stage's.
    pub const BOTTOM: f32 = 86.0;
    /// Speed: 200 wide, 150 from the stage's right edge. Subtitles and audio: 420 wide, `subs_right` from it. More: 268 wide, 20 from it.
    pub const SPEED_W: f32 = 200.0;
    pub const SPEED_RIGHT: f32 = 150.0;
    pub const SUBS_W: f32 = 420.0;
    pub const MORE_W: f32 = 268.0;
    pub const MORE_RIGHT: f32 = 20.0;
    /// `max(20, min(60, stage - 440))` (`VP:493`).
    pub fn subs_right(stage_w: f32) -> f32 {
        (stage_w - 440.0).clamp(20.0, 60.0)
    }
    /// Padding and radius: 6 and 14; the subtitles popover 8 and 16.
    pub const PAD: f32 = 6.0;
    pub const RADIUS: f32 = 14.0;
    pub const SUBS_PAD: f32 = 8.0;
    pub const SUBS_RADIUS: f32 = 16.0;
    /// `.pop`: `MENU` with `0 0 0 1px rgba(0,0,0,.5), inset 0 0 0 1px rgba(var(--ink),.09), 0 18px 48px rgba(0,0,0,.55)`, text `T1`.
    pub const RING_OUT: Rgba = black(0.5);
    pub const RING_IN: Rgba = ink(0.09);
    pub const SHADOW: Shadow = shadow(18.0, 48.0, 0.55);
    /// `vp_pop`: 180 ms, `EASE`, from opacity 0, 6 px lower and 97 % of its size, about its bottom right corner.
    pub const IN_MS: u32 = 180;
    pub const IN_RISE: f32 = 6.0;
    pub const IN_SCALE: f32 = 0.97;

    /// `.mib`, a row: 34 high (an audio track with its second line: 44), 10 padding, radius 8, 10 px between its parts; hovered
    /// `ink(.08)` over 120 ms. The chosen row's label is 600, the others 400.
    pub const ROW_H: f32 = 34.0;
    pub const ROW_H_TWO: f32 = 44.0;
    pub const ROW_PAD: f32 = 10.0;
    pub const ROW_RADIUS: f32 = 8.0;
    pub const ROW_GAP: f32 = 10.0;
    pub const ROW_HOVER: Rgba = ink(0.08);
    pub const ROW_HOVER_MS: u32 = 120;
    pub const ROW_FONT: Font = BODY;
    pub const ROW_FONT_ON: Font = BODY_600;
    /// The second line of a row and the hint at its right ("Normal", a key): 12 px, `T3`; the two lines 1 px apart.
    pub const ROW_SUB: Font = SMALL;
    pub const ROW_LINES_GAP: f32 = 1.0;
    /// `.mlb`, a group's label: margin `6px 10px 4px`, 12 px 500, `T3`.
    pub const LABEL_MARGIN: (f32, f32, f32) = (6.0, 10.0, 4.0);
    pub const LABEL_FONT: Font = Font::new(12.0, 500);
    /// The check mark of the chosen row: `icon::CHECK`, 15 px, stroke 2.4, `accent_text()`.
    pub const CHECK: (f32, f32) = (15.0, 2.4);
    /// A separator: 1 px of `ink(.07)`, margin `5px 8px`; in the subtitles popover `8px 6px`.
    pub const SEP: Rgba = ink(0.07);
    pub const SEP_MARGIN: (f32, f32) = (8.0, 5.0);
    pub const SUBS_SEP_MARGIN: (f32, f32) = (6.0, 8.0);

    /// A switch (`VP:215`, `VP:268`, `VP:495`): 32 x 18, radius 9, `ink(.2)` off and the accent on (180 ms, `EASE_CSS`); a white 14 px
    /// knob 2 px in, 14 px further right when on (200 ms, `EASE`).
    pub const SWITCH: (f32, f32) = (32.0, 18.0);
    pub const SWITCH_OFF: Rgba = ink(0.2);
    pub const SWITCH_KNOB: f32 = 14.0;
    pub const SWITCH_KNOB_INSET: f32 = 2.0;
    pub const SWITCH_TRAVEL: f32 = 14.0;
    pub const SWITCH_KNOB_COLOR: Rgba = on(1.0);
    pub const SWITCH_MS: u32 = 180;
    pub const SWITCH_KNOB_MS: u32 = 200;

    /// `.sg`, a segmented control (subtitle size, the side panel's tabs): a `SEG` trough of radius 10 with 3 padding, options 2 px
    /// apart; an option is 28 high, 8 padding, radius 8, 12.5 px 500 in `T2` (`T1` hovered); the chosen one is `seg_on()`, `T1`,
    /// with `0 1px 2px rgba(0,0,0,.18)`; 150 ms.
    pub const SEG_PAD: f32 = 3.0;
    pub const SEG_RADIUS: f32 = 10.0;
    pub const SEG_GAP: f32 = 2.0;
    pub const SEG_H: f32 = 28.0;
    pub const SEG_OPTION_PAD: f32 = 8.0;
    pub const SEG_OPTION_RADIUS: f32 = 8.0;
    pub const SEG_FONT: Font = Font::new(12.5, 500);
    pub const SEG_ON_SHADOW: Shadow = shadow(1.0, 2.0, 0.18);
    pub const SEG_MS: u32 = 150;

    /// Subtitles and audio (`VP:219-228`): two columns 6 px apart, the right one behind a 1 px `SEP` line with 6 padding.
    pub const SUBS_COLUMN_GAP: f32 = 6.0;
    pub const SUBS_COLUMN_PAD: f32 = 6.0;
    /// "Add file...": `icon::PLUS` 15 px stroke 2, the row in `T2`.
    pub const ADD_ICON: (f32, f32) = (15.0, 2.0);
    /// The size and delay rows: padding `2px 8px 4px` and `4px 8px 4px`, the label at the left, a control 216 wide at the right,
    /// 10 px between; both rows at 45 % while no subtitles are on.
    pub const OPTION_PAD_SIDE: f32 = 8.0;
    pub const OPTION_PAD_Y: [(f32, f32); 2] = [(2.0, 4.0), (4.0, 4.0)];
    pub const OPTION_GAP: f32 = 10.0;
    pub const OPTION_CONTROL_W: f32 = 216.0;
    pub const OPTION_OFF: f32 = 0.45;
    /// The delay: a button at each end (32 x 30, radius 9, `ink(.08)`, 600) and the value between them (600 tabular).
    pub const DELAY_BUTTON: (f32, f32) = (32.0, 30.0);
    pub const DELAY_BUTTON_RADIUS: f32 = 9.0;
    pub const DELAY_BUTTON_BG: Rgba = ink(0.08);
    pub const DELAY_GAP: f32 = 4.0;
    pub const DELAY_FONT: Font = Font::new(13.0, 600).tabular();

    /// More (`VP:234`, `VP:501`): an icon of 15 px stroke 1.9 in `T2`, the label, and at the right a key in 12 px `T3`; a row that
    /// is on has its icon in `accent_text()` and "On" there in `accent_text()` 600.
    pub const MORE_ICON: (f32, f32) = (15.0, 1.9);
    pub const MORE_ON_FONT: Font = Font::new(12.0, 600);
}

// ---------------------------------------------------------------------------------------------------------------------
// the side panel (`VP:56-58`, `VP:77-82`, `VP:263-286`)

pub mod side {
    use super::*;
    /// 320 wide at the window's right (`model::SIDE_W`), `BAR`, with a 1 px `ink(.06)` line at its left.
    pub const W: f32 = crate::model::SIDE_W;
    pub const EDGE: Rgba = ink(0.06);
    /// The tabs (a `pop::SEG_*` control): padding 52 above (the window buttons sit there), 12 at the sides, 8 under.
    pub const TABS_PAD: (f32, f32, f32) = (52.0, 12.0, 8.0);

    /// The queue's header (`VP:268`): padding `2px 16px 8px`, 12 px; "Videos · 5 videos" in `T3`, then "Autoplay" in `T2` and a
    /// `pop::SWITCH`, 8 px apart.
    pub const HEAD_PAD: (f32, f32, f32) = (2.0, 16.0, 8.0);
    pub const HEAD_GAP: f32 = 8.0;
    pub const HEAD_FONT: Font = SMALL;
    /// The list: 8 padding at the sides and under, rows 2 px apart.
    pub const LIST_PAD: f32 = 8.0;
    pub const LIST_GAP: f32 = 2.0;
    /// `.qi`, a row: 8 padding, radius 12, thumbnail and text 10 px apart; hovered `ink(.06)` (140 ms); the playing one
    /// `accent_at(ROW_ON)`.
    pub const ROW_PAD: f32 = 8.0;
    pub const ROW_RADIUS: f32 = 12.0;
    pub const ROW_GAP: f32 = 10.0;
    pub const ROW_HOVER: Rgba = ink(0.06);
    pub const ROW_HOVER_MS: u32 = 140;
    pub const ROW_ON: f32 = 0.14;
    /// The thumbnail: 104 x 58, radius 8, `#1c1d22` in both themes until its picture comes.
    pub const THUMB: (f32, f32) = (104.0, 58.0);
    pub const THUMB_RADIUS: f32 = 8.0;
    pub const THUMB_BG: Rgba = fixed(0x1c1d22, 1.0);
    /// A file that does not play: `icon::NO_VIDEO_SMALL` in its middle, 18 px, stroke 1.8, `T3`.
    pub const BAD_ICON: (f32, f32) = (18.0, 1.8);
    /// The duration: a `card::BADGE_*` plate with white text, 4 px from the right and 6 from the bottom.
    pub const BADGE_RIGHT: f32 = 4.0;
    pub const BADGE_BOTTOM: f32 = 6.0;
    pub const BADGE_TEXT: Rgba = on(1.0);
    /// How far the file was watched: a 3 px line along the thumbnail's bottom, `rgba(255,255,255,.3)` filled with the accent; shown
    /// from half a percent (`VP:517`).
    pub const PROGRESS_H: f32 = 3.0;
    pub const PROGRESS_BG: Rgba = on(0.3);
    pub const PROGRESS_FROM: f32 = 0.005;
    /// The text: 1 px lower than the thumbnail's top; the name (500, line height 1.3, two lines; `accent_text()` on the playing row,
    /// else `T1`), 3 px, then a 12 px `T3` line whose parts are 6 px apart.
    pub const TEXT_TOP: f32 = 1.0;
    pub const TEXT_GAP: f32 = 3.0;
    pub const NAME_FONT: Font = BODY_500;
    pub const NAME_LINE: f32 = 1.3;
    pub const NAME_LINES: usize = 2;
    pub const META_FONT: Font = SMALL;
    pub const META_GAP: f32 = 6.0;
    /// `.eq`, the bars of the playing row: three, 2.5 wide and 12 high, 2 px apart, radius 1, `accent_text()`; each swings between
    /// 30 % and its full height from its foot over 800 ms (`EASE_IN_OUT`), the second 300 ms and the third 550 ms ahead; still
    /// while paused or buffering.
    pub const EQ_BARS: usize = 3;
    pub const EQ_BAR_W: f32 = 2.5;
    pub const EQ_H: f32 = 12.0;
    pub const EQ_GAP: f32 = 2.0;
    pub const EQ_RADIUS: f32 = 1.0;
    pub const EQ_LOW: f32 = 0.3;
    pub const EQ_MS: u32 = 800;
    pub const EQ_AHEAD_MS: [u32; 3] = [0, 300, 550];

    /// The details (`VP:279-283`): padding `6px 18px 18px`, blocks 16 px apart.
    pub const INFO_PAD: (f32, f32, f32) = (6.0, 18.0, 18.0);
    pub const INFO_GAP: f32 = 16.0;
    /// The head: the name (15 px 600, line height 1.3, wraps), 4 px, the kind in `T3`.
    pub const INFO_NAME: Font = Font::new(15.0, 600);
    pub const INFO_NAME_LINE: f32 = 1.3;
    pub const INFO_HEAD_GAP: f32 = 4.0;
    /// A group: a 1 px `ink(.06)` line, 14 px, its title (600), then rows 9 px apart.
    pub const GROUP_LINE: Rgba = ink(0.06);
    pub const GROUP_PAD_TOP: f32 = 14.0;
    pub const GROUP_GAP: f32 = 9.0;
    pub const GROUP_TITLE: Font = BODY_600;
    /// A row: the key in a 96 px column (`T3`), 10 px, the value at the right edge (tabular, cut with an ellipsis); 12.5 px.
    pub const FACT_KEY_W: f32 = 96.0;
    pub const FACT_GAP: f32 = 10.0;
    pub const FACT_FONT: Font = Font::new(12.5, 400);
    pub const FACT_VALUE_FONT: Font = Font::new(12.5, 400).tabular();
    /// "Show in folder": 34 high, radius 10, `ink(.08)`, weight 500, `icon::FOLDER` 15 px stroke 1.9 and 8 px before the text.
    pub const INFO_BUTTON_H: f32 = 34.0;
    pub const INFO_BUTTON_RADIUS: f32 = 10.0;
    pub const INFO_BUTTON_BG: Rgba = ink(0.08);
    pub const INFO_BUTTON_GAP: f32 = 8.0;
    pub const INFO_BUTTON_ICON: (f32, f32) = (15.0, 1.9);
    /// `.scroll`: a thin scroll bar of `ink(.2)`.
    pub const SCROLL_THUMB: Rgba = ink(0.2);
}

// ---------------------------------------------------------------------------------------------------------------------
// the mini player's chrome (`VP:83-84`, `VP:241-251`)

pub mod mini {
    use super::*;
    /// `.mc`: a layer of `rgba(0,0,0,.45)` over the picture with the buttons on it, shown while paused or under the pointer
    /// (`Player::mini_chrome_visible`), fading over 200 ms (`EASE_CSS`).
    pub const SCRIM: Rgba = black(0.45);
    pub const FADE_MS: u32 = 200;
    /// In the middle: back 10 s, play, forward 10 s (`controls::BUTTON`, `controls::PLAY`), 10 px apart; the arrows are
    /// `icon::BACK` and `icon::FORWARD` at 20 px stroke 1.9 with no "10" in them.
    pub const GAP: f32 = 10.0;
    /// Expand at the top left and Close at the top right: `top::WB` buttons, 10 px from the corners (`icon::EXPAND`, `icon::WIN_CLOSE`).
    pub const CORNER: f32 = 10.0;
    /// The time at the bottom left, 12 px in: 12 px 600 tabular, white, `text-shadow: 0 1px 2px rgba(0,0,0,.6)`.
    pub const TIME_INSET: f32 = 12.0;
    pub const TIME_FONT: Font = Font::new(12.0, 600).tabular();
    pub const TIME_SHADOW: Shadow = shadow(1.0, 2.0, 0.6);
    /// Always there, under the layer: a 3 px line along the bottom, `rgba(255,255,255,.25)` filled with the accent.
    pub const PROGRESS_H: f32 = 3.0;
    pub const PROGRESS_BG: Rgba = on(0.25);
}

// ---------------------------------------------------------------------------------------------------------------------
// icon paths

pub mod icon {
    use crate::types::HudIcon;

    // transport (`VP:187-191`, `VP:402`, `VP:548`): filled
    pub const PLAY: &str = "M8.5 5.5v13l11-6.5z";
    pub const PAUSE: &str = "M7 5h3.6v14H7zM13.4 5H17v14h-3.6z";
    /// The play button at the end of the file.
    pub const REPLAY: &str = "M12 5a7 7 0 1 1-6.6 4.7l1.9.7A5 5 0 1 0 12 7v3L7.5 6.5 12 3z";
    pub const PREV: &str = "M6 6h2v12H6zM19 6.3v11.4L9.5 12z";
    pub const NEXT: &str = "M16 6h2v12h-2zM5 6.3v11.4L14.5 12z";
    // stroked
    /// The round arrows of "back 10 s" and "forward 10 s" (the "10" is text: `controls::JUMP_TEXT`); also the HUD's and the mini player's.
    pub const BACK: &str = "M4 12.5a8 8 0 1 0 2.6-5.9M4 4.5V9h4.5";
    pub const FORWARD: &str = "M20 12.5a8 8 0 1 1-2.6-5.9M20 4.5V9h-4.5";
    /// The Replay card's arrow (`VP:121`).
    pub const REPLAY_ARROW: &str = "M4 12a8 8 0 1 0 2.6-5.9M4 4v4.5h4.5";

    // the right group (`VP:194-201`, `VP:405`, `VP:555`): stroked
    pub const VOLUME_HIGH: &str = "M4 9.5v5h3.5L12 18V6L7.5 9.5zM15.5 9.5a3.5 3.5 0 0 1 0 5M18 7a7 7 0 0 1 0 10";
    /// Under 50 %.
    pub const VOLUME_LOW: &str = "M4 9.5v5h3.5L12 18V6L7.5 9.5zM15.5 9.5a3.5 3.5 0 0 1 0 5";
    /// Muted, or at 0.
    pub const VOLUME_OFF: &str = "M4 9.5v5h3.5L12 18V6L7.5 9.5zM16 10l5 5M21 10l-5 5";
    pub const SUBS: &str = "M5.5 6h13A1.5 1.5 0 0 1 20 7.5v9a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 16.5v-9A1.5 1.5 0 0 1 5.5 6zM7.5 14h4M14 14h2.5M7.5 11h2M12 11h4.5";
    /// The queue: three lines stroked, and a triangle filled.
    pub const QUEUE: &str = "M4 7h11M4 12h11M4 17h7";
    pub const QUEUE_FILL: &str = "M17 13.5v6l4.5-3z";
    /// The mini player: a frame stroked, and a small picture in it filled.
    pub const MINI: &str = "M5.5 5.5h13A1.5 1.5 0 0 1 20 7v10a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 17V7a1.5 1.5 0 0 1 1.5-1.5z";
    pub const MINI_FILL: &str = "M12.5 12h5v4h-5z";
    pub const FULL: &str = "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5";
    /// Leave full screen: the control button, and the one window button of full screen.
    pub const FULL_EXIT: &str = "M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5";

    // the window buttons (`VP:246-247`, `VP:486-488`): stroked
    pub const WIN_MIN: &str = "M6 12h12";
    pub const WIN_MAX: &str = "M6 6h12v12H6z";
    pub const WIN_RESTORE: &str = "M8 8h8v8H8z";
    pub const WIN_CLOSE: &str = "M6 6l12 12M18 6L6 18";
    /// The mini player's "back to full player".
    pub const EXPAND: &str = "M14 4h6v6M20 4l-7 7M10 20H4v-6M4 20l7-7";

    // popovers (`VP:213`, `VP:223`, `VP:504-513`): stroked
    pub const CHECK: &str = "M5 12.5l4.5 4.5L19 7.5";
    pub const PLUS: &str = "M12 5v14M5 12h14";
    pub const SAVE_FRAME: &str = "M4 8h3l1.5-2h7L17 8h3v11H4zM12 16.5a3 3 0 1 0 0-6 3 3 0 0 0 0 6z";
    pub const LOOP: &str = "M17 3l3 3-3 3M4 11V9a3 3 0 0 1 3-3h13M7 21l-3-3 3-3M20 13v2a3 3 0 0 1-3 3H4";
    pub const AB_LOOP: &str = "M5 7v10M19 7v10M9 12h6M12.5 9.5L15 12l-2.5 2.5";
    pub const ASPECT: &str = "M4 6h16v12H4zM8 10v4M16 10v4";
    pub const AMBIENT: &str = "M12 4v2M12 18v2M4 12h2M18 12h2M6.5 6.5l1.4 1.4M16.1 16.1l1.4 1.4M12 15.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7z";
    pub const ON_TOP: &str = "M12 3v10M8 9l4 4 4-4M5 21h14M9 17h6";
    pub const FOLDER: &str = "M3.5 7.5V18h17V9h-9l-2-2h-6z";
    pub const INFO: &str = "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 11v5M12 8h.01";

    // cards (`VP:127`, `VP:140`, `VP:155`, `VP:272`): stroked
    pub const CLOCK: &str = "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7.5V12l3 2";
    /// The error card's tile.
    pub const NO_VIDEO: &str = "M4 6h16v12H4zM10 9.5v5l4.5-2.5zM3 3l18 18";
    /// A queue row that does not play.
    pub const NO_VIDEO_SMALL: &str = "M4 6h16v12H4zM3 3l18 18";
    pub const DROP: &str = "M12 4v11M7.5 10.5L12 15l4.5-4.5M5 19h14";

    // the HUD only (`VP:410`, `VP:426`)
    pub const SPEED: &str = "M5 17a8 8 0 1 1 14 0M12 13l3.5-4";
    pub const STEP_FORWARD: &str = "M6 6v12l9-6zM17 6v12";
    pub const STEP_BACK: &str = "M18 6v12l-9-6zM7 6v12";
    /// The HUD shows the subtitles button's frame with only its lower row of lines (`VP:422`).
    pub const HUD_SUBS: &str = "M5.5 6h13A1.5 1.5 0 0 1 20 7.5v9a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 16.5v-9A1.5 1.5 0 0 1 5.5 6zM7.5 14h4M14 14h2.5";

    /// The HUD pill's icon: its path, and whether it is filled as well as stroked (play and pause, `VP:403`).
    pub const fn hud(i: HudIcon) -> (&'static str, bool) {
        match i {
            HudIcon::Play => (PLAY, true),
            HudIcon::Pause => (PAUSE, true),
            HudIcon::Back => (BACK, false),
            HudIcon::Forward => (FORWARD, false),
            HudIcon::VolumeHigh => (VOLUME_HIGH, false),
            HudIcon::VolumeLow => (VOLUME_LOW, false),
            HudIcon::VolumeOff => (VOLUME_OFF, false),
            HudIcon::Speed => (SPEED, false),
            HudIcon::Loop => (LOOP, false),
            HudIcon::Subs => (HUD_SUBS, false),
            HudIcon::StepBack => (STEP_BACK, false),
            HudIcon::StepForward => (STEP_FORWARD, false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sums_the_layout_stands_on_are_the_mockups() {
        // 44 + 22 + 6 + 48 + 12: the toast and the subtitles stand 124 up, just clear of the seek bar's row
        assert_eq!(controls::H, 132.0);
        assert_eq!(controls::H - controls::PAD_TOP, 88.0);
        assert_eq!((toast::BOTTOM_UI, stage::SUB_BOTTOM_UI), (124.0, 124.0));
        // the popovers hang just over the buttons' row
        const { assert!(pop::BOTTOM > controls::PAD_BOTTOM + controls::ROW_H && pop::BOTTOM <= controls::H - controls::PAD_TOP) };
        assert_eq!((pop::subs_right(1160.0), pop::subs_right(840.0), pop::subs_right(455.0), pop::subs_right(300.0)), (60.0, 60.0, 20.0, 20.0));
        // three window buttons fit in the room the title leaves them
        const { assert!(top::WB_INSET + 3.0 * top::WB + 2.0 * top::WB_GAP <= top::PAD_RIGHT) };
        assert_eq!((side::W, seekbar::GAP, seekbar::PREVIEW.0), (320.0, 3.0, 176.0));
    }

    #[test]
    fn what_lies_over_the_picture_does_not_follow_the_theme() {
        for c in [on(0.86), black(0.5), glass::BG, seekbar::MARK, tile::FROM, ON_WHITE, side::THUMB_BG] {
            assert_eq!(c.in_light(), Rgba::new(c.r, c.g, c.b, c.a), "{c:?}");
        }
        // and the themed ones do: the ink is white on dark and 20,22,30 on light
        let i = ink(0.08).in_light();
        assert_eq!(((i.r * 255.0).round(), (i.g * 255.0).round(), (i.b * 255.0).round(), i.a), (20.0, 22.0, 30.0, 0.08));
        assert_ne!(WIN.in_light(), Rgba::new(WIN.r, WIN.g, WIN.b, 1.0));
        assert_eq!(icon::hud(HudIcon::Pause), (icon::PAUSE, true));
    }

    use crate::types::HudIcon;
}
