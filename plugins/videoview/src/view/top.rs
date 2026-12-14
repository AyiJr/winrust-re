//! Step 2.2. The title overlay over the picture: the app tile, the file name, "1 of 5", the chips and the round window buttons.
//!
//! `draw` paints into `lay.top` (the gradient, the tile, the title row; `look::top`), faded and slid by `lay.ui`. `draw_buttons` is
//! called last of all, so the buttons stay over the side panel: it draws `lay.win_buttons()` of them at `lay.win_button(i)` and names
//! them `WIN_MIN`, `WIN_MAX`, `WIN_CLOSE` (the host acts on those); the one button of full screen is this part's own item and its
//! `hit` answers `Cmd::ToggleFull`.
//!
//! The mini player's two corner buttons are the same round buttons (`round_button`), and its time has the same shadowed text
//! (`shadowed`): both are here for `mini.rs`.
use winrust_ui::{
    frame::{Frame, Hot, Id, WIN_CLOSE, WIN_MAX, WIN_MIN},
    gfx::{Align, Canvas, Font, Rect, Rgba},
};

use super::{Art, Ev, Layout, ids};
use crate::look::{self, icon, tile as tl, top as lk};
use crate::model::Player;
use crate::types::{Cmd, Stand};

/// The one window button of full screen: it leaves it.
const EXIT_FULL: Id = ids::TOP;
/// The overlay itself, in full screen only (a normal window is dragged by it, so there it is nobody's item): a double click on it
/// leaves full screen, as one on the picture does.
const OVERLAY: Id = ids::TOP + 1;

// the tweens: of the overlay (keyed by `ids::TOP`) and of a round button (keyed by its id); slot 1 and 255 are the frame's own
const SLOT_FADE: u8 = 2;
const SLOT_SLIDE: u8 = 3;
const SLOT_BUTTONS: u8 = 4;
const SLOT_HOVER: u8 = 5;
const SLOT_PRESS: u8 = 6;
const SLOT_TURN: u8 = 7;

// look: a plain window button (over the side panel, or with no video) under the pointer. The mockup's inline style (`VP:543`) wins
// over its own `:hover`, so there the button does not answer the pointer at all; this is the step from .12 to .24 of the buttons
// over a video, on the ink.
const WB_BG_PLAIN_HOVER: Rgba = look::ink(0.16);
// look: a `text-shadow` is drawn with no blur, as one copy of the text `dy` lower, at this share of the shadow's alpha (a blurred
// 2 px shadow is about that dark right under the letters).
const TEXT_SHADOW_K: f32 = 0.7;

/// One line of text, cut with an ellipsis, with the CSS `text-shadow` `sh` under it.
pub(super) fn shadowed(c: &mut Canvas<'_>, s: &str, r: Rect, font: Font, colour: Rgba, sh: look::Shadow, align: Align) {
    c.text_fit(s, r.shift(0.0, sh.dy), font, sh.c.fade(TEXT_SHADOW_K * colour.a), align);
    c.text_fit(s, r, font, colour, align);
}

/// The focus ring round an item of radius `radius` (`VP:17`).
pub(super) fn focus_ring(c: &mut Canvas<'_>, r: Rect, radius: f32, hot: Hot) {
    if hot.focus {
        let out = look::FOCUS_OFFSET + look::FOCUS_W;
        c.ring(r.inset(-out), radius + out, look::FOCUS_W, look::focus_ring());
    }
}

/// The app's tile in `r`: the orange square with the three play triangles, the mark `mark` across (`VP:163`).
pub(super) fn tile(c: &mut Canvas<'_>, r: Rect, radius: f32, mark: f32) {
    c.gradient_angle(r, radius, tl::ANGLE, &[(0.0, tl::FROM), (1.0, tl::TO)]);
    c.ring(r, radius, 1.0, tl::RING);
    let at = (r.cx(), r.cy());
    for (d, opacity, stroke) in tl::MARK {
        // the SVG's `opacity` is of the triangle and its outline together, and `stroke-opacity` of the outline once more
        c.faded(opacity, |c| {
            c.glyph(d, at, mark, look::on(1.0));
            c.icon(d, at, mark, stroke, look::on(opacity), 0.0);
        });
    }
}

/// How a round button looks.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Round {
    /// Over the picture: white on a white veil.
    Glass,
    /// Over the side panel or a window with no video: the theme's ink.
    Plain,
}

/// A `.wb` button (`VP:29-34`): round, `look::top::WB` across, with a 12 px glyph, named as item `id` with the hint `tip`. The one
/// that is `WIN_CLOSE` turns red under the pointer and its cross turns a quarter.
pub(super) fn round_button(c: &mut Canvas<'_>, f: &mut Frame<'_>, id: Id, r: Rect, glyph: &'static str, tip: &'static str, kind: Round) {
    let hot = f.focusable(id, r);
    f.hand();
    f.tip(tip);
    let close = id == WIN_CLOSE;
    let over = f32::from(f.hover == Some(id));
    let hover = f.tween(id, SLOT_HOVER, over, lk::WB_HOVER_MS, look::EASE_CSS);
    let press = f.tween(id, SLOT_PRESS, f32::from(f.press == Some(id)), lk::WB_PRESS_MS, look::EASE);
    let turn = if close { f.tween(id, SLOT_TURN, over, lk::WB_TURN_MS, look::EASE) * lk::WB_CLOSE_TURN } else { 0.0 };
    let (bg, ink, bg_over, ink_over) = match kind {
        Round::Glass => (lk::WB_BG, lk::WB_ICON, lk::WB_BG_HOVER, lk::WB_ICON_HOVER),
        Round::Plain => (lk::WB_BG_PLAIN, look::T2, WB_BG_PLAIN_HOVER, look::T1),
    };
    let (bg_over, ink_over) = if close { (lk::WB_CLOSE_HOVER, lk::WB_ICON_HOVER) } else { (bg_over, ink_over) };
    c.transformed(r.cx(), r.cy(), 1.0 - (1.0 - lk::WB_PRESS_SCALE) * press, 0.0, 0.0, |c| {
        c.fill(r, r.w / 2.0, bg.mix(bg_over, hover));
        c.icon(glyph, (r.cx(), r.cy()), lk::WB_GLYPH.0, lk::WB_GLYPH.1, ink.mix(ink_over, hover), turn);
    });
    focus_ring(c, r, r.w / 2.0, hot);
}

/// What the title says: the file's name, or the program's with nothing open (`VP:529`).
fn title(p: &Player) -> String {
    match p.queue.current() {
        Some(e) => e.name.clone(),
        None => t!("Видеоплеер", "Video player", ja: "ビデオプレーヤー", pt: "Reprodutor de vídeo", zh: "视频播放器").to_owned(),
    }
}

/// "1 of 5" beside the title, when the queue has more than one file (`VP:541`).
fn count(p: &Player) -> String {
    if p.queue.len() < 2 {
        return String::new();
    }
    tf!("{} из {}", "{} of {}", ja: "{} / {}", pt: "{} de {}", zh: "{} / {}", p.queue.index() + 1, p.queue.len())
}

/// How wide the file's name is drawn in a row `row` wide: all of it when there is room beside what does not shrink (the count and
/// the chips, `fixed` with their gaps), else what is left, and the name ends in an ellipsis.
fn name_width(row: f32, name: f32, fixed: f32) -> f32 {
    name.min((row - fixed).max(0.0))
}

pub fn draw(c: &mut Canvas<'_>, f: &mut Frame<'_>, lay: &Layout, p: &Player, _art: &Art) {
    let Some(top) = lay.top else { return };
    let shown = f.tween(ids::TOP, SLOT_FADE, f32::from(lay.ui), lk::FADE_MS, look::EASE_CSS);
    let up = (1.0 - f.tween(ids::TOP, SLOT_SLIDE, f32::from(lay.ui), lk::SLIDE_MS, look::EASE)) * lk::SLIDE;
    if lay.ui && lay.stand == Stand::Full {
        f.item(OVERLAY, top);
    }
    if shown <= 0.0 {
        return;
    }
    let video = p.has_video();
    let (name, count) = (title(p), count(p));
    let chips = if video { p.chips() } else { Vec::new() };
    c.faded(shown, |c| {
        c.transformed(0.0, 0.0, 1.0, 0.0, -up, |c| {
            // over a video the overlay is white on a gradient; with none it is the theme's text on the stage
            if video {
                c.gradient_angle(top, 0.0, 180.0, &lk::SCRIM);
            }
            let ink = if video { lk::TEXT } else { look::T1 };
            let mark = Rect::new(top.x + lk::PAD_LEFT, top.y + lk::PAD_TOP, lk::TILE, lk::TILE);
            tile(c, mark, lk::TILE_RADIUS, lk::TILE_MARK);

            let left = mark.x + mark.w + lk::GAP;
            let right = top.x + top.w - if lay.side.is_some() { lk::PAD_RIGHT_SIDE } else { lk::PAD_RIGHT };
            let row = Rect::new(left, mark.y, (right - left).max(0.0), lk::ROW_H);
            let count_w = if count.is_empty() { 0.0 } else { c.measure(&count, lk::COUNT).ceil() };
            let chip_w: Vec<f32> = chips.iter().map(|s| c.measure(s, lk::CHIP_FONT).ceil() + 2.0 * lk::CHIP_PAD).collect();
            let fixed = if count.is_empty() { 0.0 } else { count_w + lk::ROW_GAP } + chip_w.iter().map(|w| w + lk::ROW_GAP).sum::<f32>();
            // a pixel to spare, so a name that fits is never cut by the rounding of its own width
            let name_w = name_width(row.w, c.measure(&name, lk::NAME).ceil() + 1.0, fixed);
            let at = Rect::new(row.x, row.y, name_w, row.h);
            if video {
                shadowed(c, &name, at, lk::NAME, ink, lk::TEXT_SHADOW, Align::Start);
            } else {
                c.text_fit(&name, at, lk::NAME, ink, Align::Start);
            }
            let mut x = row.x + name_w + lk::ROW_GAP;
            if !count.is_empty() {
                c.text(&count, Rect::new(x, row.y, count_w, row.h), lk::COUNT, ink.fade(lk::COUNT_OPACITY), Align::Start);
                x += count_w + lk::ROW_GAP;
            }
            for (s, w) in chips.iter().zip(chip_w) {
                let chip = Rect::new(x, row.cy() - lk::CHIP_H / 2.0, w, lk::CHIP_H);
                c.fill(chip, lk::CHIP_RADIUS, lk::CHIP_BG);
                c.text(s, chip, lk::CHIP_FONT, lk::CHIP_TEXT, Align::Center);
                x += w + lk::ROW_GAP;
            }
        });
    });
}

/// The window buttons, over everything.
pub fn draw_buttons(c: &mut Canvas<'_>, f: &mut Frame<'_>, lay: &Layout, p: &Player, _art: &Art) {
    if lay.win_buttons() == 0 {
        return;
    }
    // they go with the overlays, but stay while the side panel is open: they sit over it (`VP:543`)
    let on = lay.side.is_some() || lay.ui;
    let shown = f.tween(ids::TOP, SLOT_BUTTONS, f32::from(on), lk::FADE_MS, look::EASE_CSS);
    if !on && shown <= 0.0 {
        return;
    }
    let kind = if lay.side.is_some() || !p.has_video() { Round::Plain } else { Round::Glass };
    let max = if f.maximized() {
        (icon::WIN_RESTORE, t!("Восстановить", "Restore", ja: "元に戻す", pt: "Restaurar", zh: "还原"))
    } else {
        (icon::WIN_MAX, t!("Развернуть", "Maximize", ja: "最大化", pt: "Maximizar", zh: "最大化"))
    };
    let buttons = if lay.stand == Stand::Full {
        vec![(EXIT_FULL, icon::FULL_EXIT, t!("Выйти из полноэкранного режима", "Exit full screen", ja: "全画面表示を終了", pt: "Sair da tela cheia", zh: "退出全屏"))]
    } else {
        vec![
            (WIN_MIN, icon::WIN_MIN, t!("Свернуть", "Minimize", ja: "最小化", pt: "Minimizar", zh: "最小化")),
            (WIN_MAX, max.0, max.1),
            (WIN_CLOSE, icon::WIN_CLOSE, close_tip()),
        ]
    };
    c.faded(shown, |c| {
        for (i, (id, glyph, tip)) in buttons.into_iter().enumerate() {
            round_button(c, f, id, lay.win_button(i), glyph, tip, kind);
        }
    });
}

/// The hint of a Close button (the window's, and the mini player's).
pub(super) fn close_tip() -> &'static str {
    t!("Закрыть", "Close", ja: "閉じる", pt: "Fechar", zh: "关闭")
}

pub fn hit(id: Id, ev: Ev, _lay: &Layout, _p: &Player) -> Option<Cmd> {
    match (id, ev) {
        (EXIT_FULL, Ev::Click { .. }) | (OVERLAY, Ev::Double) => Some(Cmd::ToggleFull),
        _ => None,
    }
}

/// The items a demo state's window names in a frame, in drawing order: for the tests of the parts' geometry.
#[cfg(test)]
pub(super) fn items(state: &str, size: (f32, f32)) -> Vec<(Id, Rect)> {
    use winrust_ui::{core::Core, gfx::{Gfx, Surface}};
    let mut g = Gfx::new(1.0).expect("direct2d");
    let mut core = Core::new(Box::new(super::View::with(super::demo::player(state), None)), size, 1.0, 0);
    let mut s = Surface::new();
    g.paint(&mut s, size.0 as i32, size.1 as i32, |c| core.draw(c, 1_000_000)).expect("a frame");
    core.hits().all().iter().map(|h| (h.id, h.r)).collect()
}

#[cfg(test)]
mod tests {
    use super::super::{demo, layout};
    use super::*;

    const SOLO: (f32, f32) = look::window::SOLO;

    fn rect_of(all: &[(Id, Rect)], id: Id) -> Option<Rect> {
        all.iter().rev().find(|(i, _)| *i == id).map(|(_, r)| *r)
    }

    #[test]
    fn the_title_is_the_files_name_with_its_place_in_the_queue() {
        // under `cargo test` the texts are Russian
        let p = demo::player("hdr-chapters");
        assert_eq!((title(&p).as_str(), count(&p).as_str()), ("Iceland — aurora night.mp4", "1 из 5"));
        assert_eq!(p.chips(), ["4K", "HDR", "60 fps"]);
        // one file: no count; a file that does not play still has its name; nothing open: the program's
        assert_eq!(count(&demo::player("buffering")), "");
        assert_eq!((title(&demo::player("unsupported")).as_str(), count(&demo::player("unsupported")).as_str()), ("old_camera.avi", "2 из 3"));
        assert_eq!((title(&demo::player("nothing-open")).as_str(), count(&demo::player("nothing-open")).as_str()), ("Видеоплеер", ""));
    }

    #[test]
    fn a_long_name_gives_way_to_the_count_and_the_chips() {
        assert_eq!(name_width(900.0, 180.0, 200.0), 180.0);
        assert_eq!(name_width(300.0, 180.0, 200.0), 100.0);
        assert_eq!(name_width(150.0, 180.0, 200.0), 0.0);
    }

    #[test]
    fn a_normal_window_names_the_hosts_three_buttons_where_the_layout_puts_them() {
        for state in ["hdr-chapters", "queue", "nothing-open", "unsupported"] {
            let (all, lay) = (items(state, SOLO), layout(SOLO, &demo::player(state), 1_000_000));
            for (i, id) in [WIN_MIN, WIN_MAX, WIN_CLOSE].into_iter().enumerate() {
                assert_eq!(rect_of(&all, id), Some(lay.win_button(i)), "{state}: button {i}");
            }
            // the buttons are the last things drawn: nothing lies over them
            assert_eq!(all.last().map(|(id, _)| *id), Some(WIN_CLOSE), "{state}");
            // the overlay is the window's caption: it is nobody's item
            assert_eq!((rect_of(&all, OVERLAY), rect_of(&all, EXIT_FULL)), (None, None), "{state}");
        }
        // hidden with the controls, the buttons take no pointer; over the open side panel they would stay
        let hidden = items("hidden", SOLO);
        assert!([WIN_MIN, WIN_MAX, WIN_CLOSE].iter().all(|id| rect_of(&hidden, *id).is_none()));
    }

    #[test]
    fn full_screen_has_one_button_that_leaves_it_and_the_mini_player_none_of_these() {
        let size = (1240.0, 820.0);
        let (all, lay, p) = (items("fullscreen", size), layout(size, &demo::player("fullscreen"), 1_000_000), demo::player("fullscreen"));
        assert_eq!(rect_of(&all, EXIT_FULL), Some(Rect::new(1200.0, 12.0, 28.0, 28.0)));
        assert_eq!((rect_of(&all, OVERLAY), rect_of(&all, WIN_CLOSE)), (lay.top, None));
        assert_eq!(hit(EXIT_FULL, Ev::Click { x: 1210.0, y: 20.0 }, &lay, &p), Some(Cmd::ToggleFull));
        assert_eq!(hit(OVERLAY, Ev::Double, &lay, &p), Some(Cmd::ToggleFull));
        // a single click on the overlay, and anything else, is nothing
        assert_eq!(hit(OVERLAY, Ev::Click { x: 300.0, y: 20.0 }, &lay, &p), None);
        assert_eq!(hit(EXIT_FULL, Ev::Double, &lay, &p), None);
        assert_eq!(hit(ids::TOP + 9, Ev::Click { x: 0.0, y: 0.0 }, &lay, &p), None);

        let mini = items("mini", look::window::MINI);
        assert!(mini.iter().all(|(id, _)| ![EXIT_FULL, OVERLAY, WIN_MIN, WIN_MAX].contains(id)));
    }
}
