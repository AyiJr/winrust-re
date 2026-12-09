//! The menu of a lighter bar's arrow (the tray on the other monitors): every tray icon as a row with a switch, the chosen ones
//! (four at most) stand beside the arrow on every such bar. 356 wide on the glass, radius 20, in the screen's far corner like
//! quick settings. A program that was chosen and has closed keeps its row, grey and still switched on: its icon comes back when
//! it starts. With four chosen the other rows step back and the footer says why.

use windows::Win32::UI::WindowsAndMessaging::HICON;
use winrust_common::style::pal;

use super::anim::{EASE, SNAP, SPRING};
use super::gfx::{Align, Canvas, Font, Gfx, Rect, Rgba};
use super::panel::{Along, Button, Content, Cx, Dir, Entry, Frame, Id, Look, Origin, Place, Pose, Shadow};

/// How many icons fit beside the arrow.
pub const MAX: usize = 4;
const W: f32 = 356.0;
const PAD: f32 = 8.0;
const ROW: f32 = 48.0;
/// `line-height: 1.45` of the 12 px notes.
const LINE: f32 = 17.4;
const NOTE: Font = Font::new(12.0, 400);
const T1: Rgba = Rgba::css(236, 238, 244, 1.0);
const T2: Rgba = Rgba::css(163, 169, 184, 1.0);
const T3: Rgba = Rgba::css(138, 144, 162, 1.0);
const T4: Rgba = Rgba::css(111, 116, 134, 1.0);
const INFO: &str = "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 11v5M12 8h.01";

/// One program with a tray icon (or one that was chosen and has closed).
#[derive(Clone, Debug)]
pub struct Row {
    /// What the choice is kept under: the program's exe.
    pub key: String,
    pub name: String,
    /// The icon's own hint.
    pub sub: String,
    pub icon: HICON,
    pub on: bool,
    /// Chosen, but the program is not running.
    pub away: bool,
}

pub struct TrayPick {
    rows: Vec<Row>,
    read: fn() -> Vec<Row>,
    /// Switches a program's icon on or off.
    toggle: fn(&str),
    /// A row was clicked that cannot be switched on: four are chosen already.
    refuse: fn(),
    /// The rows the screen has room for.
    fit: usize,
    size: (f32, f32),
    /// Worked out with the size, before every frame: the count's pill, the top of the list, the lines of the footer.
    pill: Rect,
    top: f32,
    foot_lines: f32,
}

impl TrayPick {
    /// `room`: the height the menu may take, DIPs.
    #[must_use]
    pub fn new(read: fn() -> Vec<Row>, toggle: fn(&str), refuse: fn(), room: f32) -> Self {
        // ponytail: the rows that do not fit are left off (the chosen ones come first); a list that scrolls when somebody has
        // more tray icons than the screen is high
        let fit = (((room - 190.0) / (ROW + 1.0)) as usize).max(MAX);
        let mut p = Self { rows: Vec::new(), read, toggle, refuse, fit, size: (W, 0.0), pill: Rect::new(0.0, 0.0, 0.0, 0.0), top: 0.0, foot_lines: 1.0 };
        p.reread();
        p
    }

    fn reread(&mut self) {
        self.rows = (self.read)();
        if self.rows.len() > self.fit {
            self.rows.sort_by_key(|r| !r.on); // stable: the chosen first, each kind in its own order
            self.rows.truncate(self.fit);
        }
    }

    fn chosen(&self) -> usize {
        self.rows.iter().filter(|r| r.on).count()
    }

    fn full(&self) -> bool {
        self.chosen() >= MAX
    }

    fn sub_text(&self) -> &'static str {
        if self.chosen() == 0 {
            t!(
                "Пока ничего не показано. Включите значки, которые нужны рядом со стрелкой.",
                "Nothing is shown here yet. Turn on the icons you want next to the arrow.",
                ja: "まだ何も表示されていません。矢印の横に置きたいアイコンをオンにしてください。",
                pt: "Nada é mostrado aqui ainda. Ative os ícones que você quer ao lado da seta.",
                zh: "这里还没有显示任何内容。请开启要显示在箭头旁的图标。"
            )
        } else {
            t!(
                "Выбранные значки стоят рядом со стрелкой. Клики работают так же, как в главном трее.",
                "Chosen icons sit next to the arrow. Clicks work the same as in the main tray.",
                ja: "選んだアイコンは矢印の横に並びます。クリックの動作はメインのトレイと同じです。",
                pt: "Os ícones escolhidos ficam ao lado da seta. Os cliques funcionam como na bandeja principal.",
                zh: "选中的图标显示在箭头旁边。点击效果与主托盘相同。"
            )
        }
    }

    fn foot_text(&self) -> &'static str {
        if self.full() {
            t!(
                "Это предел для этой панели. Выключите один значок, чтобы добавить другой.",
                "That is the limit for this bar. Turn one off to add another.",
                ja: "このバーの上限です。追加するには 1 つオフにしてください。",
                pt: "Este é o limite desta barra. Desative um para adicionar outro.",
                zh: "已达到此任务栏的上限。关闭一个后才能再添加。"
            )
        } else {
            t!(
                "Запоминается по программе: значок вернётся после её перезапуска. Один список для всех дополнительных мониторов.",
                "Remembered per app, so an icon returns after the app restarts. One list for every secondary monitor.",
                ja: "アプリごとに記憶するため、再起動後もアイコンは戻ります。すべてのサブ モニターで共通のリストです。",
                pt: "Lembrado por aplicativo: o ícone volta quando o aplicativo reinicia. Uma lista para todos os monitores secundários.",
                zh: "按应用记住，应用重启后图标会回来。所有副显示器共用一份列表。"
            )
        }
    }

    fn count_text(&self) -> String {
        let (n, max) = (self.chosen(), MAX);
        tf!("{n} из {max}", "{n} of {max}", ja: "{n} / {max}", pt: "{n} de {max}", zh: "{n} / {max}")
    }

    /// The list's box (`padding: 3px`, the rows 1 px apart); nothing when there is no row.
    fn list_h(&self) -> f32 {
        let n = self.rows.len() as f32;
        if n == 0.0 { 0.0 } else { 6.0 + n * ROW + (n - 1.0) }
    }

    fn row(top: f32, i: usize) -> Rect {
        Rect::new(PAD + 3.0, top + 3.0 + i as f32 * (ROW + 1.0), W - 2.0 * PAD - 6.0, ROW)
    }

    /// The whole box: the head (`padding: 8px 10px 10px`: the title, 3 px, the note, with the count's pill at its right edge, 22
    /// high and 8 px of padding each side), the list, the footer (`padding: 10px 10px 4px`) and the panel's own 8 px.
    fn measure(&mut self, g: &mut Gfx) -> (f32, f32) {
        let w = g.measure(&self.count_text(), Font::new(12.0, 500).tabular()).ceil() + 16.0;
        self.pill = Rect::new(W - PAD - 10.0 - w, PAD + 8.0, w, 22.0);
        self.top = PAD + 8.0 + 18.0 + 3.0 + g.lines(self.sub_text(), NOTE, self.pill.x - 12.0 - (PAD + 10.0)) as f32 * LINE + 10.0;
        self.foot_lines = g.lines(self.foot_text(), NOTE, W - 2.0 * PAD - 20.0 - 24.0) as f32;
        (W, self.top + self.list_h() + 10.0 + self.foot_lines * LINE + 4.0 + PAD)
    }

    /// A row that cannot be switched on: four are chosen and it is not one of them.
    fn refused(&self, r: &Row) -> bool {
        !r.on && self.full()
    }
}

impl Content for TrayPick {
    fn id(&self) -> Id {
        Id::Tray
    }

    fn look(&self) -> Look {
        Look::glass(20.0, 0.88, Shadow { dy: 30.0, blur: 80.0, color: Rgba::css(0, 0, 0, 0.55) })
    }

    fn entry(&self) -> Entry {
        // `popIn`: .26 s from 8 px lower and 97 %, out of the corner by the arrow
        Entry { from: Pose { opacity: 0.0, dx: 0.0, dy: 8.0, k: 0.97, clip: None }, dur: 260, ease: SNAP, origin: Origin::Frac(1.0, 1.0) }
    }

    fn place(&self) -> Place {
        Place { along: Along::ScreenEnd, gap: 12.0 }
    }

    fn size(&mut self, g: &mut Gfx) -> (f32, f32) {
        self.size = self.measure(g);
        self.size
    }

    fn resized(&mut self, g: &mut Gfx, _now: u64) -> Option<(f32, f32)> {
        // programs add and drop their icons while the menu is open, and the notes change with what is chosen
        self.reread();
        let now = self.measure(g);
        (now != self.size).then(|| {
            self.size = now;
            now
        })
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let accent = Rgba::colorref(pal().accent);
        let (full, pill) = (self.full(), self.pill);
        let x = PAD + 10.0;
        c.text(
            t!("Значки трея на этой панели", "Tray icons on this bar", ja: "このバーのトレイ アイコン", pt: "Ícones da bandeja nesta barra", zh: "此任务栏上的托盘图标"),
            Rect::new(x, PAD + 8.0, pill.x - 12.0 - x, 18.0),
            Font::new(15.0, 600),
            T1,
            Align::Start,
        );
        c.text_wrapped(self.sub_text(), Rect::new(x, PAD + 8.0 + 21.0, pill.x - 12.0 - x, 4.0 * LINE), NOTE, T3, LINE, 0);
        c.fill(pill, 11.0, if full { accent.accent_text().fade(0.22) } else { Rgba::white(0.08) });
        c.text(&self.count_text(), pill, Font::new(12.0, 500).tabular(), if full { accent.accent_text() } else { T2 }, Align::Center);

        let top = self.top;
        if !self.rows.is_empty() {
            c.fill(Rect::new(PAD, top, W - 2.0 * PAD, self.list_h()), 14.0, Rgba::white(0.035));
        }
        for (i, row) in self.rows.iter().enumerate() {
            let (r, id) = (Self::row(top, i), i as i32);
            let off = self.refused(row);
            let hot = if off { 0.0 } else { f.hover(id, 140, EASE) };
            let dim = f.tween(id, 3, if off { 0.45 } else { 1.0 }, 200, EASE);
            let (k, slide) = (f.tween(id, 1, f32::from(row.on), 160, EASE), f.tween(id, 2, f32::from(row.on), 180, SPRING));
            c.fill(r, 12.0, Rgba::white(0.07 * hot));
            c.faded(dim, |c| {
                let tile = Rect::new(r.x + 10.0, r.cy() - 16.0, 32.0, 32.0);
                c.fill(tile, 10.0, Rgba::white(0.07));
                c.hicon(row.icon, Rect::new(tile.cx() - 10.0, tile.cy() - 10.0, 20.0, 20.0), if row.away { 0.5 } else { 1.0 });
                let (tx, sw_x) = (tile.x + 32.0 + 12.0, r.x + r.w - 10.0 - 36.0);
                let tw = sw_x - 12.0 - tx;
                c.text_fit(&row.name, Rect::new(tx, r.cy() - 17.0, tw, 16.0), Font::new(13.0, 500), if row.away { T4 } else { T1 }, Align::Start);
                c.text_fit(&row.sub, Rect::new(tx, r.cy() + 1.0, tw, 15.0), NOTE, if row.away { T4 } else { T3 }, Align::Start);
                // the switch: a 36 x 20 track and a 16 px knob
                c.fill(Rect::new(sw_x, r.cy() - 10.0, 36.0, 20.0), 10.0, Rgba::white(0.16).mix(accent, k));
                c.circle(sw_x + 10.0 + 16.0 * slide, r.cy(), 8.0, Rgba::pure_white(1.0));
            });
        }

        let foot = top + self.list_h() + 10.0;
        let lines = self.foot_lines;
        c.icon(INFO, (x + 7.0, foot + lines * LINE / 2.0), 14.0, 2.0, T3, 0.0);
        c.text_wrapped(self.foot_text(), Rect::new(x + 24.0, foot, W - 2.0 * PAD - 20.0 - 24.0, lines * LINE), NOTE, T3, LINE, 0);
    }

    fn hit(&self, x: f32, y: f32) -> Option<i32> {
        (0..self.rows.len()).find(|&i| Self::row(self.top, i).contains(x, y)).map(|i| i as i32)
    }

    fn click(&mut self, id: i32, b: Button, cx: &mut Cx) {
        let Some(row) = self.rows.get(id as usize).filter(|_| b == Button::Left) else { return };
        if self.refused(row) {
            let refuse = self.refuse;
            return cx.run(refuse);
        }
        let (toggle, key) = (self.toggle, row.key.clone());
        cx.run(move || toggle(&key));
    }

    fn nav(&self, from: Option<i32>, dir: Dir) -> Option<i32> {
        let n = self.rows.len() as i32;
        let i = match (from, dir) {
            (_, Dir::First) | (None, Dir::Down | Dir::Right) => 0,
            (_, Dir::Last) | (None, Dir::Up | Dir::Left) => n - 1,
            (Some(i), Dir::Up | Dir::Left) => i - 1,
            (Some(i), Dir::Down | Dir::Right) => i + 1,
        };
        (n > 0).then(|| i.clamp(0, n - 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static ROWS: RefCell<Vec<Row>> = const { RefCell::new(Vec::new()) };
        static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    fn row(key: &str, on: bool, away: bool) -> Row {
        Row { key: key.into(), name: key.to_uppercase(), sub: "hint".into(), icon: HICON(std::ptr::null_mut()), on, away }
    }

    /// A menu over `rows` whose clicks are written down instead of done.
    fn menu(rows: Vec<Row>, room: f32) -> (TrayPick, Gfx) {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        // SAFETY: COM for WIC on the test thread.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok() };
        ROWS.set(rows);
        LOG.set(Vec::new());
        let mut g = Gfx::new(1.0).expect("direct2d");
        let mut m = TrayPick::new(|| ROWS.with_borrow(Clone::clone), |k| LOG.with_borrow_mut(|l| l.push(format!("toggle {k}"))), || LOG.with_borrow_mut(|l| l.push("refused".into())), room);
        m.size(&mut g);
        (m, g)
    }

    fn click(m: &mut TrayPick, i: usize, b: Button) -> Vec<String> {
        let at = TrayPick::row(m.top, i);
        assert_eq!(m.hit(at.cx(), at.cy()), Some(i as i32));
        let mut cx = Cx::default();
        m.click(i as i32, b, &mut cx);
        assert!(!cx.close, "the menu stays open: several icons are chosen in one go");
        cx.run_for_test();
        LOG.take()
    }

    #[test]
    fn a_row_switches_its_program_and_with_four_chosen_the_others_are_refused() {
        let three = vec![row("a", true, false), row("b", true, false), row("c", true, false), row("d", false, false), row("e", false, false)];
        let (mut m, _g) = menu(three.clone(), 900.0);
        assert_eq!((m.chosen(), m.full(), m.count_text().as_str()), (3, false, "3 из 4"));
        assert_eq!(click(&mut m, 3, Button::Left), ["toggle d"]);
        assert_eq!(click(&mut m, 0, Button::Left), ["toggle a"], "and off again");
        assert!(click(&mut m, 3, Button::Right).is_empty(), "only the left button");
        let mut four = three;
        four[3].on = true;
        let (mut m, _g) = menu(four, 900.0);
        assert!(m.full() && m.refused(&m.rows[4]) && !m.refused(&m.rows[0]));
        assert_eq!(click(&mut m, 4, Button::Left), ["refused"], "the fifth: a hint, nothing is switched");
        assert_eq!(click(&mut m, 1, Button::Left), ["toggle b"], "one of the four can be switched off");
        assert_ne!(m.foot_text(), menu(vec![row("a", true, false)], 900.0).0.foot_text(), "the footer says it is the limit");
    }

    #[test]
    fn a_closed_program_keeps_its_row_and_counts_and_nothing_chosen_says_so() {
        let (mut m, _g) = menu(vec![row("a", true, false), row("b", false, false), row("gone", true, true)], 900.0);
        assert_eq!((m.rows.len(), m.chosen()), (3, 2), "the closed one is still chosen");
        assert_eq!(click(&mut m, 2, Button::Left), ["toggle gone"], "and can be switched off while it is closed");
        let (none, _g) = menu(vec![row("a", false, false)], 900.0);
        assert_ne!(none.sub_text(), m.sub_text());
        assert_eq!(none.count_text(), "0 из 4");
        let (empty, _g) = menu(Vec::new(), 900.0);
        assert_eq!((empty.list_h(), empty.hit(100.0, empty.top + 10.0)), (0.0, None), "no tray icon at all: no list");
    }

    #[test]
    fn the_menu_is_356_wide_follows_its_rows_and_never_grows_past_the_screen() {
        let rows = |n: usize, on: usize| (0..n).map(|i| row(&format!("p{i}"), i >= n - on, false)).collect::<Vec<_>>();
        let (mut m, mut g) = menu(rows(3, 0), 900.0);
        let (w, h3) = m.size;
        assert_eq!(w, 356.0);
        ROWS.set(rows(5, 0));
        let h5 = m.resized(&mut g, 0).expect("two programs started: the box grows").1;
        assert!((h5 - h3 - 2.0 * 49.0).abs() < 0.01, "48 px a row and 1 px between");
        assert_eq!(m.resized(&mut g, 16), None, "nothing changed: no new box");
        assert_eq!(TrayPick::row(m.top, 1).y - TrayPick::row(m.top, 0).y, 49.0);
        // forty icons on a 600 px high screen: what fits, the chosen ones first
        let (m, _g) = menu(rows(40, 2), 600.0);
        assert!(m.size.1 <= 600.0 && m.rows.len() < 40, "{:?} {}", m.size, m.rows.len());
        assert!(m.rows[0].on && m.rows[1].on && m.rows[0].key == "p38", "{:?}", m.rows.iter().map(|r| &r.key).collect::<Vec<_>>());
        assert_eq!((m.id(), m.place().along), (Id::Tray, Along::ScreenEnd), "the tray's own panel, in the far corner like quick settings");
    }
}
