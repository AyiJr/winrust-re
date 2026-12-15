//! The Alt+Tab switcher: a row of window cards (and the desktop's) over a scrim, the one chosen lit, with the keys it takes.
use super::*;

/// What the switcher asks its owner: which card is selected now (the keyboard moves it), and "the pointer is on card `i`".
pub struct Switch {
    pub selected: fn() -> usize,
    pub point: fn(usize),
    pub pick: fn(Pick),
    /// The switcher takes the keyboard focus when it opens: a game that confines the pointer lets it go only then (#194).
    pub focus: fn() -> bool,
}

const SCOPE: i32 = 500;
/// `.atp`: the padding (14 14 10), the gap of the cards, `max-width: 1380px`, and the widest card.
const SW_PAD: f32 = 14.0;
const SW_PAD_BOTTOM: f32 = 10.0;
const SW_GAP: f32 = 6.0;
const SW_MAX: f32 = 1380.0;
const SW_CARD: f32 = 228.0;
/// The mockup keeps every card in one row; below this width the cards wrap into more rows instead of shrinking away.
const SW_CARD_MIN: f32 = 140.0;
const SW_BAR: f32 = 26.0;
const MONITOR: &str = "M3 5h18v11H3zM8 20h8M12 16v4";
const MONITORS: &str = "M2 6h12v9H2zM5 19h6M8 15v4M16 9h6v8h-6";
/// `#15161b`, what stands behind a picture.
const THUMB: Rgba = Rgba::css(21, 22, 27, 1.0);
const SUB: Rgba = Rgba::css(201, 205, 216, 1.0);

/// The switcher's last card: the desktop itself, so that a quick Alt+Tab from a lone window goes to the desktop and back.
pub struct DeskCard {
    /// The picture the card shows: the current desktop's wallpaper (its small copy once the bar has made one); empty for none.
    pub wallpaper: String,
}

/// The desktop's glyph, the same monitor the Win+X menu's "Desktop" row draws.
const DESKTOP: &str = "M3 5h18v12H3zM8 21h8M12 17v4";

/// "Desktop", the name of the switcher's last card (the Win+X menu's word for it).
fn desktop_label() -> &'static str {
    t!("Рабочий стол", "Desktop", ja: "デスクトップ", pt: "Área de trabalho", zh: "桌面")
}

pub struct Switcher {
    scale: f32,
    /// The monitor it opens on (left, top, right, bottom), device pixels.
    mon: (i32, i32, i32, i32),
    /// The list holds this monitor's windows only (the label says so, and the button flips it).
    per_monitor: bool,
    cards: Vec<WinCard>,
    /// The desktop's card after the windows' (its index is `cards.len()`), when the owner offers it.
    desk: Option<DeskCard>,
    /// Its wallpaper, decoded when the first frame is drawn (`Some(None)`: there is none, or it cannot be read).
    desk_pic: Option<Option<Picture>>,
    lay: SwLayout,
    sw: Switch,
    holes: Vec<Hole>,
    /// The window card the pointer was on when the last frame was drawn (on its cross too): its cross is shown, so it takes a click.
    hovered: Option<usize>,
}

#[derive(Default)]
struct SwLayout {
    size: (f32, f32),
    at: (i32, i32),
    cells: Vec<Rect>,
    scope: Rect,
    /// Where the hints end.
    hints_right: f32,
    bar_y: f32,
}

/// The keys the bar under the cards names, with what each does.
fn hints() -> [(&'static str, &'static str); 4] {
    [
        ("Tab", t!("вперёд", "next", ja: "次へ", pt: "seguinte", zh: "下一个")),
        ("Shift", t!("назад", "back", ja: "戻る", pt: "voltar", zh: "上一个")),
        ("Q", t!("закрыть", "close", ja: "閉じる", pt: "fechar", zh: "关闭")),
        ("Esc", t!("отмена", "cancel", ja: "キャンセル", pt: "cancelar", zh: "取消")),
    ]
}

/// "This monitor · 3 windows" (the scope of the list and how many windows are in it).
fn scope_label(per_monitor: bool, n: usize) -> String {
    let what = if per_monitor {
        t!("Этот монитор", "This monitor", ja: "このモニター", pt: "Este monitor", zh: "此显示器")
    } else {
        t!("Все мониторы", "All monitors", ja: "すべてのモニター", pt: "Todos os monitores", zh: "所有显示器")
    };
    let windows = match winrust_common::lang!() {
        winrust_common::Lang::Ru => format!("{n} {}", if n % 10 == 1 && n % 100 != 11 { "окно" } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) { "окна" } else { "окон" }),
        winrust_common::Lang::Ja => format!("{n} ウィンドウ"),
        winrust_common::Lang::Pt => format!("{n} {}", if n == 1 { "janela" } else { "janelas" }),
        winrust_common::Lang::Zh => format!("{n} 个窗口"),
        winrust_common::Lang::En => format!("{n} {}", if n == 1 { "window" } else { "windows" }),
    };
    format!("{what} \u{b7} {windows}")
}

impl Switcher {
    /// `screen` (left, top, right, bottom) is the monitor it opens on, in device pixels. `per_monitor`: the cards are that
    /// monitor's windows only.
    #[must_use]
    pub fn new(scale: f32, screen: (i32, i32, i32, i32), cards: Vec<WinCard>, per_monitor: bool, sw: Switch) -> Self {
        Self { scale, mon: screen, per_monitor, cards, desk: None, desk_pic: None, lay: SwLayout::default(), sw, holes: Vec::new(), hovered: None }
    }

    /// Adds the desktop's card after the windows: choosing it sends [`Pick::ShowDesktop`].
    #[must_use]
    pub fn desktop(mut self, d: DeskCard) -> Self {
        self.desk = Some(d);
        self
    }

    /// How many cards there are: the windows' and the desktop's.
    pub(super) fn count(&self) -> usize {
        self.cards.len() + usize::from(self.desk.is_some())
    }

    /// Card `i` is the desktop's.
    pub(super) fn is_desk(&self, i: usize) -> bool {
        self.desk.is_some() && i == self.cards.len()
    }

    /// The box and where the cards stand in it: one row of up to 228 px cards, `.62` as high as wide, shrinking to fit
    /// `max-width: 1380px`; a row that would make them narrower than [`SW_CARD_MIN`] wraps instead.
    fn layout(&mut self, g: &mut Gfx) {
        let s = self.scale;
        let (mw, mh) = ((self.mon.2 - self.mon.0) as f32 / s, (self.mon.3 - self.mon.1) as f32 / s);
        let n = self.count().max(1);
        let inner_max = (SW_MAX.min(mw - 40.0) - 2.0 * SW_PAD).max(SW_CARD_MIN);
        let fit = (((inner_max + SW_GAP) / (SW_CARD_MIN + SW_GAP)).floor() as usize).max(1);
        let rows = n.div_ceil(fit);
        let cols = n.div_ceil(rows);
        let cw = SW_CARD.min(((inner_max - (cols - 1) as f32 * SW_GAP) / cols as f32).floor());
        let th = (cw * 0.62).round();
        let ch = th + 50.0;
        let cards_w = cols as f32 * cw + (cols - 1) as f32 * SW_GAP;
        // the bar under them: the scope button and the hints, 16 apart, with `padding: 0 6px`
        let label = scope_label(self.per_monitor, self.cards.len());
        let scope_w = 9.0 + 14.0 + 7.0 + g.measure(&label, Font::new(12.0, 400)).ceil() + 9.0;
        let hints_w: f32 = hints()
            .iter()
            .map(|(k, v)| g.measure(k, Font::new(11.0, 500)).ceil() + 12.0 + 3.0 + 3.4 + g.measure(v, Font::new(12.0, 400)).ceil())
            .sum::<f32>()
            + 12.0 * 3.0;
        let inner = cards_w.max(scope_w + 22.0 + hints_w);
        let size = ((inner + 2.0 * SW_PAD).ceil(), SW_PAD + rows as f32 * ch + (rows - 1) as f32 * SW_GAP + 10.0 + SW_BAR + SW_PAD_BOTTOM);
        let bar_y = size.1 - SW_PAD_BOTTOM - SW_BAR;
        self.lay = SwLayout {
            size,
            at: (self.mon.0 + ((mw - size.0) / 2.0 * s).round() as i32, self.mon.1 + (((mh * 0.46 - size.1 / 2.0).max(8.0)) * s).round() as i32),
            cells: (0..self.count()).map(|i| Rect::new(SW_PAD + (i % cols) as f32 * (cw + SW_GAP), SW_PAD + (i / cols) as f32 * (ch + SW_GAP), cw, ch)).collect(),
            scope: Rect::new(SW_PAD, bar_y, scope_w, SW_BAR),
            hints_right: SW_PAD + inner - 6.0,
            bar_y,
        };
    }

    /// The frame of a card's picture: `padding 8`, a 24 px header and 8 below it.
    fn thumb_of(cell: Rect) -> Rect {
        Rect::new(cell.x + 8.0, cell.y + 40.0, cell.w - 16.0, cell.h - 50.0)
    }

    fn close_at(&self, i: usize) -> Rect {
        let c = self.lay.cells[i];
        Rect::new(c.x + c.w - 10.0 - 22.0, c.y + 9.0, 22.0, 22.0)
    }

    /// The desktop's card, drawn like a window's: the plate and the accent ring when chosen, the glyph and "Desktop" in the header,
    /// and the wallpaper as its picture. It is no window, so there is nothing live to show through a hole.
    fn draw_desk(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, sel: usize, accent: Rgba) {
        let i = self.cards.len();
        let Some(&cell) = self.lay.cells.get(i) else { return };
        let frame = Self::thumb_of(cell);
        if self.desk_pic.is_none() {
            // decoded once per opening (the bar hands over the wallpaper's small copy when it has one, so this is quick)
            let pic = self.desk.as_ref().filter(|d| !d.wallpaper.is_empty()).and_then(|d| c.image(&d.wallpaper, frame.w, frame.h));
            self.desk_pic = Some(pic);
        }
        let on = f.tween(i as i32, 1, f32::from(i == sel), 160, EASE);
        c.fill(cell, 18.0, Rgba::white(0.1 * on));
        c.ring(cell, 18.0, 2.0, accent.alpha(on));
        let ink = SUB.mix(Rgba::strong(1.0), on);
        c.icon(DESKTOP, (cell.x + 19.0, cell.y + 20.0), 18.0, 1.8, ink, 0.0);
        let name = Rect::new(cell.x + 36.0, cell.y + 8.0, cell.w - 36.0 - 10.0, 24.0);
        c.text_fit(desktop_label(), name, Font::new(12.5, 500), ink, Align::Start);
        c.fill(frame, 11.0, THUMB);
        match self.desk_pic.as_ref().and_then(Option::as_ref) {
            Some(p) => c.picture_cover(p, frame, 11.0, 1.0),
            // no wallpaper to show (a plain colour, or a file that cannot be read): the glyph stands for the desktop
            None => c.icon(DESKTOP, (frame.cx(), frame.cy()), 40.0, 1.6, DIM, 0.0),
        }
        c.ring(frame, 11.0, 1.0, Rgba::white(0.07));
    }
}

impl Content for Switcher {
    fn id(&self) -> Id {
        Id::Switch
    }

    /// `.atp`: `rgba(18,19,26,.74)`, blur 50, radius 26, `0 40px 120px rgba(0,0,0,.6)`, over a scrim of `rgba(5,7,12,.32)`.
    fn look(&self) -> Look {
        let mut look = Look::glass(26.0, 0.74, Shadow { dy: 40.0, blur: 120.0, color: Rgba::css(0, 0, 0, 0.6) });
        look.tint = Rgba::css(18, 19, 26, 0.74);
        look.blur = 50.0;
        look.dimming(Scrim { color: Rgba::css(5, 7, 12, 0.32), fade_in: 160, fade_out: 140 })
    }

    /// `atpIn`: from `opacity 0, scale(.96)` in 220 ms.
    fn entry(&self) -> Entry {
        Entry { from: Pose { opacity: 0.0, dx: 0.0, dy: 0.0, k: 0.96, clip: None }, dur: 220, ease: SNAP, origin: Origin::Frac(0.5, 0.5) }
    }

    /// `atOut`: 140 ms of fading.
    fn exit(&self) -> Exit {
        Exit { to: Pose { opacity: 0.0, dx: 0.0, dy: 0.0, k: 1.0, clip: None }, dur: 140, ease: EASE, origin: Origin::Frac(0.5, 0.5) }
    }

    fn place(&self) -> Place {
        Place { along: Along::Abs(self.lay.at.0, self.lay.at.1), gap: 0.0 }
    }

    fn size(&mut self, g: &mut Gfx) -> (f32, f32) {
        self.layout(g);
        self.lay.size
    }

    fn activates(&self) -> bool {
        (self.sw.focus)()
    }

    fn holes(&self) -> Vec<Hole> {
        self.holes.clone()
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let accent = Rgba::colorref(pal().accent);
        let sel = (self.sw.selected)();
        self.holes.clear();
        let on_card = f.hover.filter(|h| *h < CLOSE_BASE || (CLOSE_BASE..DESK_BASE).contains(h));
        if let Some(h) = on_card {
            (self.sw.point)((h % CLOSE_BASE) as usize);
        }
        self.hovered = on_card.map(|h| (h % CLOSE_BASE) as usize).filter(|&k| k < self.cards.len());
        for i in 0..self.cards.len() {
            let (card, cell) = (&self.cards[i], self.lay.cells[i]);
            let on = f.tween(i as i32, 1, f32::from(i == sel), 160, EASE);
            // the card: a plate and a ring of the accent when it is the chosen one (`.atc`, radius 18)
            c.fill(cell, 18.0, Rgba::white(0.1 * on));
            c.ring(cell, 18.0, 2.0, accent.alpha(on));
            // the header: the icon, the name, the cross
            c.hicon(card.icon.0, Rect::new(cell.x + 10.0, cell.y + 11.0, 18.0, 18.0), 1.0);
            let cross = self.close_at(i);
            let name = Rect::new(cell.x + 36.0, cell.y + 8.0, cross.x - 8.0 - (cell.x + 36.0), 24.0);
            c.text_fit(&card.title, name, Font::new(12.5, 500), SUB.mix(Rgba::strong(1.0), on), Align::Start);
            let shown = on.max(f.tween(i as i32, 2, f32::from(self.hovered == Some(i)), 140, EASE)); // also while the pointer is on the cross
            if shown > 0.01 {
                let hot = f.hover(CLOSE_BASE + i as i32, 140, EASE);
                c.faded(shown, |c| {
                    c.transformed(cross.cx(), cross.cy(), 0.8 + 0.2 * shown, 0.0, 0.0, |c| {
                        c.fill(cross, 11.0, Rgba::white(0.1).mix(Rgba::css(229, 72, 77, 0.85), hot));
                        c.icon(CROSS, (cross.cx(), cross.cy()), 10.0, 3.0, INK, 0.0);
                    });
                });
            }
            // the picture: a frame with a hairline, the live window through a hole in it, or the icon of a minimized one
            let frame = Self::thumb_of(cell);
            c.fill(frame, 11.0, THUMB);
            c.ring(frame, 11.0, 1.0, Rgba::white(0.07));
            if card.minimized {
                if let Some((picture, _, _)) = crate::snapshots::get(card.hwnd) {
                    c.hicon_cover(picture.0, frame, 11.0);
                    c.forget_icon(picture.0);
                } else {
                    let k = 46.0;
                    let at = Rect::new(frame.cx() - k / 2.0, frame.cy() - k / 2.0, k, k);
                    c.icon_shadow(card.icon.0, at, 8.0, 18.0, Rgba::css(0, 0, 0, 0.45));
                    c.hicon(card.icon.0, at, 1.0);
                }
                let word = t!("Свёрнуто", "Minimized", ja: "最小化", pt: "Minimizada", zh: "已最小化");
                let font = Font::new(11.0, 500);
                let w = c.measure(word, font).ceil() + 16.0;
                let pill = Rect::new(frame.x + 8.0, frame.y + frame.h - 8.0 - 20.0, w, 20.0);
                c.fill(pill, 10.0, Rgba::css(10, 11, 16, 0.72));
                c.text(word, pill, font, SUB, Align::Center);
            } else {
                let size = card.size();
                let r = fit((size.0 / self.scale, size.1 / self.scale), frame, 1.0);
                cut(c, r, if r.w >= frame.w - 1.0 && r.h >= frame.h - 1.0 { 11.0 } else { 4.0 });
                self.holes.push(Hole { win: card.hwnd, rect: r, opacity: f.opacity });
            }
        }
        if self.desk.is_some() {
            self.draw_desk(c, f, sel, accent);
        }

        // the bar under the cards: the scope of the list, and the keys
        let lay = &self.lay;
        let hot = f.hover(SCOPE, 140, SPRING);
        c.fill(lay.scope, 8.0, Rgba::white(0.09 * hot));
        c.icon(if self.per_monitor { MONITOR } else { MONITORS }, (lay.scope.x + 9.0 + 7.0, lay.scope.cy()), 14.0, 1.9, DIM, 0.0);
        c.text(&scope_label(self.per_monitor, self.cards.len()), Rect::new(lay.scope.x + 9.0 + 14.0 + 7.0, lay.scope.y, lay.scope.w, lay.scope.h), Font::new(12.0, 400), DIM, Align::Start);
        let widths: Vec<(f32, f32)> = hints().iter().map(|(k, v)| (cap_width(c, k), c.measure(v, Font::new(12.0, 400)).ceil())).collect();
        let total: f32 = widths.iter().map(|(k, v)| k + 3.0 + 3.4 + v).sum::<f32>() + 12.0 * 3.0;
        let (mut x, cy) = (lay.hints_right - total, lay.bar_y + SW_BAR / 2.0);
        for ((key, label), (kw, lw)) in hints().into_iter().zip(widths) {
            cap(c, x, cy, key, SUB, 0.08);
            x += kw + 3.0 + 3.4;
            c.text(label, Rect::new(x, cy - 10.0, lw + 2.0, 20.0), Font::new(12.0, 400), MUTED, Align::Start);
            x += lw + 12.0;
        }
    }

    fn hit(&self, x: f32, y: f32) -> Option<i32> {
        let sel = (self.sw.selected)();
        // the cross is drawn on the selected card and on the one the pointer is on, and it closes either; the desktop's card has no cross
        if let Some(k) = std::iter::once(sel).chain(self.hovered).find(|&k| self.cards.get(k).is_some() && self.close_at(k).contains(x, y)) {
            return Some(CLOSE_BASE + k as i32);
        }
        if self.lay.scope.contains(x, y) {
            return Some(SCOPE);
        }
        self.lay.cells.iter().position(|r| r.contains(x, y)).map(|i| i as i32)
    }

    fn click(&mut self, id: i32, b: Button, cx: &mut Cx) {
        let pick = self.sw.pick;
        if id == SCOPE {
            return cx.run(move || pick(Pick::Scope));
        }
        let i = (id % CLOSE_BASE) as usize;
        if self.is_desk(i) {
            // a middle click closes a window's card; the desktop's has nothing to close, so only the left button chooses it
            if id < CLOSE_BASE && b == Button::Left {
                cx.run(move || pick(Pick::ShowDesktop));
            }
            return;
        }
        let Some(w) = self.cards.get(i).map(|c| c.hwnd) else { return };
        if id >= CLOSE_BASE || b == Button::Middle {
            cx.run(move || pick(Pick::Close(w)));
        } else {
            cx.run(move || pick(Pick::Window(w)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static PICKED: RefCell<Vec<Pick>> = const { RefCell::new(Vec::new()) };
    }

    fn card(hwnd: isize) -> WinCard {
        WinCard { hwnd, title: String::new(), icon: Rc::new(OwnedIcon(HICON::default())), frame: (0, 0, 100, 100), minimized: false }
    }

    #[test]
    fn the_cross_of_the_card_the_pointer_is_on_closes_it_while_another_card_stays_selected() {
        let sw = Switch { selected: || 1, point: |_| {}, pick: |p| PICKED.with_borrow_mut(|v| v.push(p)), focus: || false };
        let mut s = Switcher::new(1.0, (0, 0, 1920, 1080), vec![card(10), card(20)], false, sw);
        s.lay.cells = vec![Rect::new(0.0, 0.0, 228.0, 160.0), Rect::new(234.0, 0.0, 228.0, 160.0)];
        let cross = s.close_at(0);
        assert_eq!(s.hit(cross.cx(), cross.cy()), Some(0), "not hovered, so no cross is shown there: the click picks the card");
        s.hovered = Some(0);
        assert_eq!(s.hit(cross.cx(), cross.cy()), Some(CLOSE_BASE), "the hovered card's cross");
        let selected = s.close_at(1);
        assert_eq!(s.hit(selected.cx(), selected.cy()), Some(CLOSE_BASE + 1), "the selected card keeps its cross");
        let mut cx = Cx::default();
        s.click(CLOSE_BASE, Button::Left, &mut cx);
        cx.run_for_test();
        assert_eq!(PICKED.with_borrow(Clone::clone), vec![Pick::Close(10)]);
    }
}