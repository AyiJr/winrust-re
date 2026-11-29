//! Drawing the menu's rows, its head of tiles, the key caps and the scroll bar.
use super::*;

fn tint(t: Tint) -> Rgba {
    match t {
        Tint::Dim => DIM,
        Tint::Blue => BLUE,
        Tint::Red => DANGER,
    }
}

/// A key cap of a row (`kbd`: 10.5 px, weight 500, 1 x 5 padding, radius 4, `--t3` on `rgba(ink,.07)`).
fn kbd_width(c: &mut Canvas<'_>, k: &str) -> f32 {
    c.measure(k, Font::new(10.5, 500)).ceil() + 10.0
}

fn kbd(c: &mut Canvas<'_>, x: f32, cy: f32, k: &str) -> f32 {
    let w = kbd_width(c, k);
    let r = Rect::new(x, cy - 7.5, w, 15.0);
    c.fill(r, 4.0, Rgba::white(0.07));
    c.fill(Rect::new(r.x + 1.5, r.y + r.h - 1.0, r.w - 3.0, 1.0), 0.0, Rgba::white(0.08));
    c.text(k, r, Font::new(10.5, 500), MUTED, Align::Center);
    w
}

fn spinner(c: &mut Canvas<'_>, cx: f32, cy: f32, now: u64) {
    c.ring(Rect::new(cx - 6.0, cy - 6.0, 12.0, 12.0), 6.0, 2.0, Rgba::white(0.15));
    let turn = (now % 800) as f32 / 800.0 * 360.0; // `fc_spin .8s linear infinite`
    c.arc((cx, cy), 6.0, -90.0 + turn, 90.0, 2.0, DIM);
}

impl FileMenu {
    fn bitmap(&self, c: &mut Canvas<'_>, icon: &Rc<Icon>, r: Rect) {
        let key = Rc::as_ptr(icon) as usize;
        let mut pics = self.pics.borrow_mut();
        if pics.get(&key).is_some_and(|p| c.picture_stale(p)) {
            pics.remove(&key);
        }
        if !pics.contains_key(&key) && let Some(p) = c.pixels(&icon.px, i32::from(icon.w), i32::from(icon.h)) {
            pics.insert(key, p);
        }
        if let Some(p) = pics.get(&key) {
            c.picture_in(p, r, 0.0, 1.0, Sample::Linear);
        }
    }

    /// One row at `r` (a menu's or a submenu's): the plate, the icon, the label, the keys, the badge, the arrow or the spinner.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_row(&self, c: &mut Canvas<'_>, f: &mut Frame<'_>, id: i32, row: &Row, r: Rect, lit: bool, open: bool, loading: bool) {
        match row.kind {
            Kind::Sep => {
                c.fill(Rect::new(r.x + 8.0, r.y + 4.0, r.w - 16.0, 1.0), 0.0, Rgba::white(0.08));
                return;
            }
            Kind::Caption => {
                c.text(&row.label, Rect::new(r.x + 10.0, r.y + 6.0, r.w - 20.0, r.h - 6.0), Font::new(11.5, 500), MUTED, Align::Start);
                return;
            }
            Kind::Item => {}
        }
        let on = f.tween(id, 3, f32::from(u8::from(lit || open)), 100, EASE);
        let press = f.tween(id, 4, f32::from(f.press == Some(id) && !row.off), 90, SPRING);
        c.faded(if row.off { 0.4 } else { 1.0 }, |c| {
            c.transformed(r.cx(), r.cy(), 1.0 - 0.01 * press, 0.0, 0.0, |c| {
                if on > 0.001 {
                    c.fill(r, 9.0, foc().fade(on));
                }
                let (ink, icon_ink) = if row.danger { (DANGER, DANGER) } else { (INK, DIM) };
                // the icon: 17 px in an 18 px slot
                let ic = (r.x + 10.0 + 9.0, r.cy());
                match &row.pic {
                    Pic::None => {}
                    Pic::Line(d, t) => c.icon(d, ic, 17.0, 1.8, if row.danger { DANGER } else if *t == Tint::Dim { icon_ink } else { tint(*t) }, 0.0),
                    Pic::Bitmap(b) => self.bitmap(c, b, Rect::new(ic.0 - 8.0, ic.1 - 8.0, 16.0, 16.0)),
                }
                // what stands on the right, from the right edge in
                let mut right = r.x + r.w - 10.0;
                if loading {
                    spinner(c, right - 6.5, r.cy(), f.now);
                    right -= 13.0 + 11.0;
                } else if row.sub.is_some() {
                    c.icon("M9 6l6 6-6 6", (right - 6.5, r.cy()), 13.0, 2.2, MUTED, 0.0);
                    right -= 13.0 + 11.0;
                } else if row.checked {
                    c.icon(CHECK, (right - 6.5, r.cy()), 13.0, 2.2, DIM, 0.0);
                    right -= 13.0 + 11.0;
                } else if !row.keys.is_empty() {
                    let total: f32 = row.keys.iter().map(|k| kbd_width(c, k)).sum::<f32>() + 3.0 * (row.keys.len() as f32 - 1.0);
                    let mut x = right - total;
                    for k in &row.keys {
                        x += kbd(c, x, r.cy(), k) + 3.0;
                    }
                    right -= total + 11.0;
                }
                if !row.badge.is_empty() {
                    let w = c.measure(&row.badge, Font::new(11.5, 400)).ceil() + 2.0;
                    c.text(&row.badge, Rect::new(right - w, r.y, w, r.h), Font::new(11.5, 400), MUTED, Align::End);
                    right -= w + 11.0;
                }
                let x = r.x + 10.0 + 18.0 + 11.0;
                c.text_fit(&row.label, Rect::new(x, r.y, (right + 11.0 - x).max(10.0), r.h), Font::new(13.0, if row.bold { 600 } else { 400 }), ink, Align::Start);
            });
        });
    }

    pub(super) fn draw_head(&self, c: &mut Canvas<'_>, head: &Head, w: f32, meta: &str, meta_lit: bool) {
        let icon = Rect::new(PAD + 6.0, PAD + 8.0, 32.0, 32.0);
        match &head.icon {
            HeadIcon::Shell(i) => c.hicon(i.0, icon, 1.0),
            HeadIcon::Thumb(i) => c.hicon_cover(i.0, icon, 8.0),
            HeadIcon::Plate(d, from, to, ink) => {
                let col = |v: u32| Rgba::new(((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0);
                c.gradient_diagonal(icon, 8.0, col(*from), col(*to));
                c.icon(d, (icon.cx(), icon.cy()), 17.0, 1.9, col(*ink), 0.0);
            }
        }
        let x = PAD + 6.0 + 32.0 + 10.0;
        let tw = (w - x - PAD - 8.0).max(10.0);
        c.text_fit(&head.name, Rect::new(x, PAD + 8.0, tw, 16.0), Font::new(13.0, 600), INK, Align::Start);
        c.text_fit(meta, Rect::new(x, PAD + 8.0 + 17.0, tw, 15.0), Font::new(12.0, 400), if meta_lit { INK } else { MUTED }, Align::Start);
    }

    pub(super) fn quick_rects(&self, g: &Geo, n: usize) -> Vec<Rect> {
        if n == 0 {
            return Vec::new();
        }
        let tw = (g.w - 2.0 * PAD - 4.0 - 4.0 * (n as f32 - 1.0)) / n as f32;
        (0..n).map(|i| Rect::new(PAD + 2.0 + i as f32 * (tw + 4.0), PAD + HEAD_H + 2.0, tw, 40.0)).collect()
    }

    /// The viewport of the list, in the card's own DIPs.
    pub(super) fn view(&self, g: &Geo) -> Rect {
        Rect::new(PAD, g.list_y, g.w - 2.0 * PAD, g.view_h)
    }

    pub(super) fn fade_below(&self, c: &mut Canvas<'_>, r: Rect) {
        let a = glass().alpha(0.92);
        c.gradient(Rect::new(r.x - 2.0, r.y + r.h - 28.0, r.w + 4.0, 28.0), 0.0, a.alpha(0.0), a);
    }

    pub(super) fn scrollbar(&self, c: &mut Canvas<'_>, view: Rect, scroll: f32, content_h: f32) {
        if content_h <= view.h + 0.5 {
            return;
        }
        let th = (view.h * view.h / content_h).max(24.0);
        let y = view.y + (view.h - th) * (scroll / (content_h - view.h)).clamp(0.0, 1.0);
        c.fill(Rect::new(view.x + view.w - 4.0, y, 3.0, th), 1.5, Rgba::white(0.18));
    }
}
