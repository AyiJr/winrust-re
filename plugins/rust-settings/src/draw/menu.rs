//! The card of the Right-click menu page (the mockup's `g.cx`): at the left what the page says, the File / Folder / Background /
//! Drive switch and "Saved. ..." once a switch was flipped; at the right a small picture of that menu, where a hidden extension's
//! line folds away in 280 ms and one that came back is lit for 1.4 s. While the extensions are read: five bars that pulse.
use super::*;
use crate::menupage::MenuCard;

const PAD: f32 = 18.0;
/// The picture's column, and the gap before it.
const PIC_W: f32 = 236.0;
const PIC_GAP: f32 = 20.0;
/// A line of the menu (`.cxi`).
const ITEM_H: f32 = 28.0;
const SUB_LINE: f32 = 19.5;
/// A line of the picture: + its number in the menu.
const KEY_ITEM: Id = 660;

/// The width of the words in a card `vw` wide: beside the picture, or the whole card when that would leave them a column too
/// narrow to read (a narrow window: the picture then goes under them).
fn text_width(vw: f32) -> (f32, bool) {
    let beside = vw - 2.0 * PAD - PIC_GAP - PIC_W;
    if beside >= 260.0 { (beside, false) } else { (vw - 2.0 * PAD, true) }
}

/// The lines the description takes in a card `vw` wide, about and rather more than fewer (the layout has no canvas to measure with).
fn sub_lines(m: &MenuCard, vw: f32) -> f32 {
    let width: f32 = m.sub.chars().map(|ch| if ch as u32 >= 0x2e80 { 13.4 } else { 7.2 }).sum();
    (width / (text_width(vw).0 * 0.92).max(40.0)).ceil().max(1.0)
}

/// The left column: the title, `lines` of description, the switch, room for "Saved".
fn text_height(m: &MenuCard, lines: f32) -> f32 {
    21.0 + 6.0 + lines * SUB_LINE + 6.0 + 8.0 + 6.0 + if m.tabs { 15.0 + 6.0 + 30.0 + 6.0 } else { 0.0 } + 10.0 + if m.tabs { 6.0 + 15.0 } else { 0.0 }
}

/// The menu itself, with `open` of its extensions' lines showing (a line that folds counts as a part of one).
fn box_height(m: &MenuCard, open: f32) -> f32 {
    10.0 + if m.loading { 20.0 + 5.0 * 8.0 + 4.0 * 12.0 } else { 3.0 * ITEM_H + 9.0 + open * ITEM_H + if m.none.is_empty() { 0.0 } else { ITEM_H } }
}

/// The picture's column: what was clicked, and its menu with the lines that show.
fn pic_height(m: &MenuCard) -> f32 {
    15.0 + 8.0 + box_height(m, m.items.iter().filter(|i| i.on).count() as f32)
}

pub(super) fn menu_card_height(m: &MenuCard, vw: f32) -> f32 {
    let (text, pic) = (text_height(m, sub_lines(m, vw)), pic_height(m));
    2.0 * PAD + if text_width(vw).1 { text + 14.0 + pic } else { text.max(pic) }
}

impl Settings {
    pub(super) fn paint_menu_card(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, ex: Rect, m: &MenuCard) {
        let (x, y) = (ex.x + PAD, ex.y + PAD);
        let (w, stacked) = text_width(ex.w);
        // in a narrow window the picture stands under the words, at the bottom of the card
        let (px, py) = if stacked { (x, ex.y + ex.h - PAD - pic_height(m)) } else { (ex.x + ex.w - PAD - PIC_W, y) };
        // what the page says
        let mut tx = x;
        if m.loading {
            spinner(c, f, (x + 7.5, y + 10.5), 15.0, acc());
            tx += 23.0;
        }
        c.text_fit(&m.title, Rect::new(tx, y, w - (tx - x), 21.0), Font::new(17.0, 600).tracking(-0.01), T1, Align::Start);
        c.text_wrapped(&m.sub, Rect::new(x, y + 27.0, w, ex.h), BODY, T3, SUB_LINE, 0);
        if m.tabs {
            let ty = y + 27.0 + c.lines(&m.sub, BODY, w) as f32 * SUB_LINE + 6.0 + 8.0 + 6.0;
            c.text(t!("Показать меню для", "Preview a right-click on", ja: "右クリックのプレビュー対象", pt: "Visualizar o clique direito em", zh: "预览右键单击的对象"), Rect::new(x, ty, w, 15.0), SMALL, T3, Align::Start);
            let names: Vec<&str> = crate::menu::Target::ALL.iter().map(|t| t.name()).collect();
            let sel = crate::menu::Target::ALL.iter().position(|t| *t == m.tab).unwrap_or(0);
            let sw = segmented_width(c, &names);
            button::segmented(c, f, ID_MENU_TAB, Rect::new(x, ty + 21.0, sw, 30.0), &names, sel);
        }
        if self.menu_dirty && m.tabs {
            let sy = if stacked { py - 14.0 } else { ex.y + ex.h - PAD } - 15.0;
            c.icon(look::CHECK, (x + 7.0, sy + 7.5), 14.0, 2.2, GREEN, 0.0);
            c.text_fit(t!("Сохранено. Изменения видны в новых окнах.", "Saved. You will see it in new windows.", ja: "保存しました。新しいウィンドウから反映されます。", pt: "Salvo. Você verá isso nas novas janelas.", zh: "已保存。新窗口中即可看到。"), Rect::new(x + 22.0, sy, w - 22.0, 15.0), SMALL, T2, Align::Start);
        }
        // the picture: what was clicked, and its menu
        let (glyph, name) = m.tab.sample();
        c.icon(glyph, (px + 4.0 + 7.0, py + 7.5), 14.0, 1.9, T2, 0.0);
        c.text_fit(name, Rect::new(px + 4.0 + 22.0, py, PIC_W - 30.0, 15.0), SMALL, T2, Align::Start);
        // every line folds or unfolds on its own clock; the menu is as high as its lines are now
        let folds: Vec<f32> = m.items.iter().enumerate().map(|(i, it)| f.tween(KEY_ITEM + i as Id, 13, f32::from(it.on), 280, SPRING)).collect();
        let bx = Rect::new(px, py + 23.0, PIC_W, box_height(m, folds.iter().sum()));
        c.outside(bx, 12.0, |c| c.shadow(bx, 12.0, 10.0, 28.0, Rgba::css(0, 0, 0, 0.22)));
        c.fill(bx, 12.0, winrust_ui::widgets::look::MENU);
        c.ring(bx, 12.0, 1.0, ink(0.06));
        let (ix, iw) = (bx.x + 5.0, bx.w - 10.0);
        let mut iy = bx.y + 5.0;
        if m.loading {
            for (k, share) in [0.60, 0.44, 0.72, 0.52, 0.64].into_iter().enumerate() {
                // `cxsk`: down to 45 % and back in 1.2 s, each bar a tenth of a second after the one above
                let t = (f.now + 1200 - 100 * k as u64) % 1200;
                let dip = 0.5 - 0.5 * (t as f32 / 1200.0 * std::f32::consts::TAU).cos();
                c.fill(Rect::new(ix + 8.0, iy + 10.0 + k as f32 * 20.0, (iw - 16.0) * share, 8.0), 4.0, ink(0.1 * (1.0 - 0.55 * dip)));
            }
            f.due(f.now + 16);
            return;
        }
        let font = Font::new(12.0, 400);
        for (label, d) in &m.core {
            c.icon(d, (ix + 8.0 + 8.0, iy + ITEM_H / 2.0), 14.0, 1.9, T3, 0.0);
            c.text_fit(label, Rect::new(ix + 32.0, iy, iw - 40.0, ITEM_H), font, T3, Align::Start);
            iy += ITEM_H;
        }
        c.fill(Rect::new(ix + 8.0, iy + 4.0, iw - 16.0, 1.0), 0.0, ink(0.06));
        iy += 9.0;
        for (it, k) in m.items.iter().zip(folds) {
            let h = ITEM_H * k;
            if h < 0.5 {
                continue;
            }
            let r = Rect::new(ix, iy, iw, h);
            // lit for 1.4 s after it came back, the last 300 ms fading
            let lit = self.menu_new.as_ref().filter(|(id, _)| *id == it.clsid).map_or(0.0, |(_, t0)| ((1400.0 - f.now.saturating_sub(*t0) as f32) / 300.0).clamp(0.0, 1.0));
            if lit > 0.0 {
                f.due(f.now + 16);
            }
            c.faded(k.clamp(0.0, 1.0), |c| {
                c.clipped(r, |c| {
                    c.fill(r, 7.0, acc_at(0.12 * lit));
                    let tile = Rect::new(r.x + 8.0, r.cy() - 8.0, 16.0, 16.0);
                    c.fill(tile, 5.0, look::rgb(it.color));
                    c.icon(it.glyph, (tile.cx(), tile.cy()), 10.0, 2.6, Rgba::pure_white(1.0), 0.0);
                    c.text_fit(&it.label, Rect::new(r.x + 32.0, r.cy() - ITEM_H / 2.0, r.w - 40.0, ITEM_H), font, T1, Align::Start);
                });
            });
            iy += h;
        }
        if !m.none.is_empty() {
            c.text_fit(&m.none, Rect::new(ix + 8.0, iy, iw - 16.0, ITEM_H), font, T4, Align::Start);
        }
    }
}
