//! The player's own colours, sizes, timings and icon paths, as the mockup's CSS writes them (`[data-app=vp]` and `[data-theme=light]`,
//! `VP:13-14`): dark value, light value. A skeleton: the colours the empty window needs; the UI steps (2.0 to 2.5) add the rest.
use winrust_ui::gfx::Rgba;

/// The window: `--win`.
pub const WIN: Rgba = Rgba::pair(0x101114, 0xf7f7f9);
/// The side panel: `--bar`.
pub const BAR: Rgba = Rgba::pair(0x17181d, 0xeef0f3);
/// Behind the picture: `--stage`.
pub const STAGE: Rgba = Rgba::pair(0x08090b, 0xe6e8ec);
