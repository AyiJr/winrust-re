//! Steps 2.0 and 2.5. The stage: the picture, and (from step 2.5) everything that lies on it and is not a control: subtitles, the
//! buffering spinner, the cards, the HUD pill, the flash, and in `draw_over` the drop overlay and the toast.
//!
//! The picture (`VP:107-112`, `VP:395-398`): on black, whole ("fit") or covering the stage ("fill", and always in the mini player),
//! gliding between the two. Fitted with the glow on, the bars at its sides are lit by a blurred copy of it. The window's corners are
//! the host's to round, so nothing here is.
use winrust_ui::{
    frame::{Frame, Id},
    gfx::{Canvas, Picture, Rect, Sample},
};

use super::{Art, Ev, Layout, ids};
use crate::look::{self, stage as lk};
use crate::model::{Player, fit_size};
use crate::types::{Aspect, Cmd, Pixels, Stand, rule};

/// The tween of the fit-to-fill glide, among the stage item's own.
const SLOT_COVER: u8 = 0;

/// The glow's picture from a small copy of the frame: blurred as the mockup blurs the full-size layer (`blur(70px)` of a layer about
/// 1400 wide), which for a copy this small is a few of its pixels.
pub fn glow(c: &mut Canvas<'_>, px: &Pixels) -> Option<Picture> {
    let dips = px.w as f32 / c.scale();
    c.blurred(&px.bgra, px.w as i32, px.h as i32, lk::GLOW_BLUR * dips / 1400.0, lk::GLOW_SATURATE)
}

/// `size` centred in `r`.
fn centred(r: Rect, size: (f32, f32)) -> Rect {
    Rect::new(r.cx() - size.0 / 2.0, r.cy() - size.1 / 2.0, size.0, size.1)
}

pub fn draw(c: &mut Canvas<'_>, f: &mut Frame<'_>, lay: &Layout, p: &Player, art: &Art) {
    let s = lay.stage;
    if !p.has_video() {
        // step 2.5: the "No video open" and "Can't play" cards stand here
        c.fill(s, 0.0, look::STAGE);
        return;
    }
    c.fill(s, 0.0, lk::BG);
    // a click on the picture plays and pauses; the strip under the top overlay is left to the host, which drags the window by it,
    // and the mini player is dragged by all of it
    if lay.stand != Stand::Mini {
        let under = lay.top.map_or(0.0, |t| t.h).min(s.h);
        f.item(ids::STAGE, Rect::new(s.x, s.y + under, s.w, s.h - under));
    }
    let (Some(pic), Some(v)) = (&art.frame, p.media.as_ref().and_then(|m| m.video.as_ref())) else { return };
    let cover = lay.stand == Stand::Mini || p.aspect == Aspect::Fill;
    let k = f.tween(ids::STAGE, SLOT_COVER, f32::from(cover), lk::ASPECT_MS, look::EASE);
    let (fit, fill) = (fit_size((s.w, s.h), (v.width, v.height), false), fit_size((s.w, s.h), (v.width, v.height), true));
    let at = centred(s, (fit.0 + (fill.0 - fit.0) * k, fit.1 + (fill.1 - fit.1) * k));
    let dim = if p.ended {
        1.0 - lk::DIM_ENDED
    } else if p.buffering {
        1.0 - lk::DIM_BUFFERING
    } else {
        0.0
    };
    c.clipped(s, |c| {
        if let Some(g) = art.glow.as_ref().filter(|_| p.ambient && k < 1.0) {
            let around = s.scale(lk::GLOW_GROW);
            let size = fit_size((around.w, around.h), (v.width, v.height), true);
            c.picture_in(g, centred(around, size), 0.0, lk::GLOW_OPACITY * (1.0 - k), Sample::Linear);
        }
        c.picture_in(pic, at, 0.0, 1.0, Sample::Smooth);
        if dim > 0.0 {
            c.fill(at, 0.0, look::black(dim));
        }
    });
    // step 2.5: subtitles, the buffering spinner, the replay / up-next / resumed cards, the HUD pill and the flash
}

/// What lies over the controls and the popovers: the drop overlay and the toast.
pub fn draw_over(_c: &mut Canvas<'_>, _f: &mut Frame<'_>, _lay: &Layout, _p: &Player, _art: &Art) {
    // step 2.5
}

pub fn hit(id: Id, ev: Ev, _lay: &Layout, p: &Player) -> Option<Cmd> {
    if id != ids::STAGE {
        // step 2.5: the cards' buttons
        return None;
    }
    let step = i32::from(rule::VOLUME_STEP);
    match ev {
        Ev::Click { .. } => Some(if p.pop.is_some() { Cmd::ClosePop } else { Cmd::PlayPause }),
        Ev::Double => Some(Cmd::ToggleFull),
        Ev::Wheel { dy } if dy != 0.0 => Some(Cmd::VolumeStep(if dy > 0.0 { step } else { -step })),
        _ => None,
    }
}
