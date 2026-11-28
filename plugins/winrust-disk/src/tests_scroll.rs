//! The details column and the list through the host's core, drawn for real: the wheel over them, the pointer moving over them, and
//! what the frames after it name. The column's scroll offset is read off the items it names (a row's place against where it stands
//! unscrolled), as a user sees it. The clock is the real one: the app reads the wheel's time from it.
use winrust_ui::{
    anim,
    core::Core,
    frame::{Button, Id, Mods},
    gfx::{Gfx, Rect, Surface},
    widgets::scroll::bar_id,
};

use crate::{
    app::*,
    demo::{dense, state_of},
};

/// A window of 1160 x 620 DIPs: the 700-high stage of `--render ... h=700`, where the column is taller than the window.
const SHORT: (f32, f32) = (1160.0, 620.0);

struct Rig {
    core: Core,
    gfx: Gfx,
    surf: Surface,
    size: (f32, f32),
    t: u64,
}

impl Rig {
    fn new(state: &str, size: (f32, f32)) -> Self {
        Self::with(state_of(state), size)
    }

    fn with(disk: Disk, size: (f32, f32)) -> Self {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        // SAFETY: COM for WIC on the test thread.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok() };
        let mut r = Self { core: Core::new(Box::new(disk), size, 1.0, 0), gfx: Gfx::new(1.0).expect("direct2d"), surf: Surface::new(), size, t: anim::now_ms() };
        r.run(600);
        r
    }

    fn frame(&mut self) {
        let (core, t, (w, h)) = (&mut self.core, self.t, self.size);
        self.gfx.paint(&mut self.surf, w as i32, h as i32, |c| core.draw(c, t)).expect("a frame");
    }

    /// One frame, 16 ms of the real clock after the one before.
    fn tick(&mut self) {
        std::thread::sleep(std::time::Duration::from_millis(16));
        self.t = anim::now_ms();
        self.frame();
    }

    /// Frames for `ms` of the clock.
    fn run(&mut self, ms: u64) {
        let end = anim::now_ms() + ms;
        while anim::now_ms() < end {
            self.tick();
        }
    }

    fn rect(&self, id: Id) -> Option<Rect> {
        self.core.hits().get(id).map(|h| h.r)
    }

    fn move_to(&mut self, x: f32, y: f32) {
        self.core.pointer_move(x, y, self.t);
        self.frame();
        self.run(200); // the hover's own ease
    }

    fn move_over(&mut self, id: Id) {
        let r = self.rect(id).unwrap_or_else(|| panic!("item {id} is named"));
        self.move_to(r.x + r.w / 2.0, r.y + r.h / 2.0);
    }

    /// A wheel notch (negative is down) now, and the frames of its glide.
    fn wheel(&mut self, notches: f32) {
        self.t = anim::now_ms();
        self.core.wheel(0.0, notches, Mods::default(), self.t);
        self.frame();
        self.run(260);
    }

    fn click(&mut self, id: Id) {
        self.move_over(id);
        let (x, y) = self.core.pointer.unwrap();
        self.core.down(Button::Left, x, y, self.t);
        self.core.up(Button::Left, x, y, self.t);
        self.core.take_host();
        self.run(100);
    }

    /// Where the column's items stand, by id: what the wheel and the pointer must not change when they do not scroll.
    fn column(&self) -> Vec<(Id, Rect)> {
        let side = self.rect(ID_SIDE).unwrap();
        self.core.hits().all().iter().filter(|h| h.id != ID_SIDE && h.id != bar_id(ID_SIDE) && side.contains(h.r.cx(), h.r.cy())).map(|h| (h.id, h.r)).collect()
    }

    fn side(&self) -> Rect {
        self.rect(ID_SIDE).unwrap()
    }

    /// Where the column is scrolled to: how far the action button has moved up from where it stands at rest.
    fn act_y(&self) -> f32 {
        self.rect(ID_ACT).expect("the button of the drive card is named").y
    }
}

fn same(a: &[(Id, Rect)], b: &[(Id, Rect)]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.0 == q.0 && (p.1.y - q.1.y).abs() < 0.01 && (p.1.h - q.1.h).abs() < 0.01 && (p.1.x - q.1.x).abs() < 0.01)
}

#[test]
fn the_wheel_takes_the_column_to_its_end_and_back_and_never_past_either() {
    let mut r = Rig::new("drive-map", SHORT);
    let side = r.side();
    let rest = r.act_y();
    assert!(r.rect(ID_TOP + 4).is_none(), "at rest the biggest rows are below the window: the column is taller than the window");
    r.move_to(side.x + 100.0, side.y + 60.0);
    for _ in 0..8 {
        r.wheel(-1.0);
    }
    // the end: the last row of "Biggest here" stands 16 DIPs above the bottom of the column, whole
    let last = r.rect(ID_TOP + 4).expect("the last of the five rows is in view at the end");
    assert!((last.y + last.h - (side.y + side.h - 16.0)).abs() < 0.6, "the content's end is at the view's bottom: {last:?} in {side:?}");
    let end = r.act_y();
    r.wheel(-3.0);
    assert_eq!(r.act_y(), end, "a wheel at the end goes nowhere");
    for _ in 0..8 {
        r.wheel(1.0);
    }
    assert!((r.act_y() - rest).abs() < 0.01, "back at the top, exactly where it started: {} against {rest}", r.act_y());
    r.wheel(5.0);
    assert!((r.act_y() - rest).abs() < 0.01, "and never above it");
}

#[test]
fn a_notch_moves_the_column_one_way_in_every_frame_and_a_flick_at_the_end_does_not_jump() {
    let mut r = Rig::new("drive-map", SHORT);
    let side = r.side();
    r.move_to(side.x + 100.0, side.y + 60.0);
    let mut seen = vec![r.act_y()];
    r.t = anim::now_ms();
    r.core.wheel(0.0, -1.0, Mods::default(), r.t);
    for _ in 0..16 {
        r.tick();
        seen.push(r.act_y());
    }
    assert!(seen.windows(2).all(|w| w[1] <= w[0] + 0.001), "down: no frame goes back up: {seen:?}");
    assert!(seen[0] - seen[seen.len() - 1] > 90.0, "a notch is three 32-DIP lines: {seen:?}");
    // two notches at once, then a third while the glide is on: still one way, and no frame past the end
    let end_top = r.rect(ID_ACT).unwrap().y;
    let mut seen = vec![end_top];
    for _ in 0..3 {
        r.t = anim::now_ms();
        r.core.wheel(0.0, -1.0, Mods::default(), r.t);
        for _ in 0..3 {
            r.tick();
            seen.push(r.act_y());
        }
    }
    for _ in 0..20 {
        r.tick();
        seen.push(r.act_y());
    }
    assert!(seen.windows(2).all(|w| w[1] <= w[0] + 0.001), "a notch during a glide does not send it back: {seen:?}");
    let last = r.rect(ID_TOP + 4).expect("at the end");
    assert!(last.y + last.h <= side.y + side.h - 16.0 + 0.6, "never past the end: {last:?}");
    // up again: one way as well
    let mut seen = vec![r.act_y()];
    r.t = anim::now_ms();
    r.core.wheel(0.0, 2.0, Mods::default(), r.t);
    for _ in 0..30 {
        r.tick();
        seen.push(r.act_y());
    }
    assert!(seen.windows(2).all(|w| w[1] >= w[0] - 0.001), "up: {seen:?}");
}

#[test]
fn hovering_the_column_moves_nothing_in_it_and_changes_nothing_else() {
    let mut r = Rig::new("drive-map", SHORT);
    let side = r.side();
    r.move_to(side.x + 100.0, side.y + 60.0);
    // at rest, over the legend and the button
    let rest = r.column();
    for id in [ID_LEGEND, ID_LEGEND + 3, ID_ACT] {
        r.move_over(id);
        assert_eq!(r.core.hover, Some(id));
        assert!(same(&rest, &r.column()), "the pointer over {id} moved something");
    }
    // scrolled to the end, over every row of "Biggest here": the rows stay, in number and in place, and the column's height does not
    // change (the last row is still where the end of the content puts it)
    for _ in 0..8 {
        r.wheel(-1.0);
    }
    let end = r.column();
    assert_eq!(end.iter().filter(|(id, _)| (ID_TOP..ID_TOP + 5).contains(id)).count(), 5);
    for k in 0..5 {
        r.move_over(ID_TOP + k);
        assert_eq!(r.core.hover, Some(ID_TOP + k), "the row under the pointer is the one hovered");
        assert!(same(&end, &r.column()), "the pointer over row {k} of \"Biggest here\" changed the column");
        r.run(300);
        assert!(same(&end, &r.column()), "and it keeps still");
    }
    assert!(r.rect(ID_CRUMB + 1).is_none(), "hovering a row does not go into its folder");
    // a wheel notch over a row at the end goes nowhere, and one up leaves the pointer over what is under it then
    r.wheel(-1.0);
    assert!(same(&end, &r.column()));
}

#[test]
fn the_item_under_a_pointer_that_stands_still_follows_the_content_the_wheel_moves() {
    let mut r = Rig::new("drive-map", SHORT);
    let side = r.side();
    r.move_to(side.x + 100.0, side.y + side.h - 20.0);
    for _ in 0..8 {
        r.wheel(-1.0);
    }
    let (x, y) = r.core.pointer.unwrap();
    let under = r.core.hits().at(x, y).map(|h| h.id);
    assert_eq!(r.core.hover, under, "hover is what a click here would hit, after the content moved and the pointer did not");
    assert!(matches!(under, Some(id) if (ID_TOP..ID_TOP + 5).contains(&id)), "the bottom of the scrolled column is a row of Biggest here: {under:?}");
    r.wheel(8.0);
    let (x, y) = r.core.pointer.unwrap();
    assert_eq!(r.core.hover, r.core.hits().at(x, y).map(|h| h.id), "and back");
}

#[test]
fn biggest_here_goes_where_it_says_on_a_click_and_on_enter_and_nowhere_before() {
    let mut r = Rig::new("drive-map", SHORT);
    let side = r.side();
    r.move_to(side.x + 100.0, side.y + 60.0);
    for _ in 0..8 {
        r.wheel(-1.0);
    }
    r.move_over(ID_TOP);
    r.run(300);
    assert!(r.rect(ID_CRUMB + 1).is_none(), "the pointer on Users (the first row): still the drive");
    r.click(ID_TOP);
    r.run(600);
    assert!(r.rect(ID_CRUMB + 1).is_some(), "the click goes into the biggest folder");
    // the keyboard: Tab lands on a row, Enter is its click
    let mut k = Rig::new("drive-map", SHORT);
    k.core.mo.hits.focus = Some(ID_TOP + 1);
    k.core.mo.hits.focus_visible = true;
    k.core.pointer_leave(k.t);
    k.run(100);
    assert!(k.core.key(0x0D, Mods::default(), false, k.t));
    k.run(600);
    assert!(k.rect(ID_CRUMB + 1).is_some(), "Enter on a focused row of Biggest here goes into it");
}

#[test]
fn a_row_the_keyboard_reaches_is_brought_into_view() {
    let mut r = Rig::new("drive-map", SHORT);
    let side = r.side();
    assert!(r.rect(ID_TOP + 4).is_none());
    r.core.mo.hits.focus = Some(ID_TOP + 4);
    r.core.mo.hits.focus_visible = true;
    r.run(800);
    let row = r.rect(ID_TOP + 4).expect("the focused row scrolled into view");
    assert!(row.y >= side.y && row.y + row.h <= side.y + side.h, "{row:?} in {side:?}");
}

#[test]
fn the_list_scrolls_the_same_way_and_hovering_its_rows_does_not_move_it() {
    let mut disk = dense(300);
    disk.view = ViewMode::List;
    let mut r = Rig::with(disk, SHORT);
    let list = r.rect(ID_LIST).expect("the list is named");
    let first = ID_LIST + 2;
    assert!(r.rect(first).is_some() && r.rect(first + 299).is_none(), "300 rows, the ones in view are named");
    let top = r.rect(first).unwrap().y;
    r.move_to(list.x + 200.0, list.y + list.h / 2.0);
    // the seventh row stays in view through the first notch
    let probe = first + 6;
    let mut ys = vec![r.rect(probe).unwrap().y];
    r.t = anim::now_ms();
    r.core.wheel(0.0, -1.0, Mods::default(), r.t);
    for _ in 0..16 {
        r.tick();
        ys.push(r.rect(probe).expect("still in view").y);
    }
    assert!(ys.windows(2).all(|w| w[1] <= w[0] + 0.001) && ys[0] - ys[ys.len() - 1] > 60.0, "down, one way: {ys:?}");
    // the end and back
    for _ in 0..400 {
        r.core.wheel(0.0, -1.0, Mods::default(), anim::now_ms());
        r.frame();
    }
    r.run(400);
    let ids: Vec<Id> = r.core.hits().all().iter().filter(|h| h.id >= first).map(|h| h.id).collect();
    let last = *ids.iter().max().unwrap();
    assert_eq!(last, first + 299, "the last row of 300 is reached");
    let row = r.rect(last).unwrap();
    assert!(row.y + row.h <= list.y + list.h + 0.01 && row.y + row.h > list.y + list.h - 40.0, "it ends at the bottom of the list: {row:?} in {list:?}");
    // hovering rows at the end moves nothing
    let at_end = r.rect(last).unwrap();
    r.move_over(last - 1);
    r.run(300);
    assert_eq!(r.rect(last).map(|x| x.y), Some(at_end.y));
    for _ in 0..400 {
        r.core.wheel(0.0, 1.0, Mods::default(), anim::now_ms());
        r.frame();
    }
    r.run(400);
    assert!((r.rect(first).unwrap().y - top).abs() < 0.01, "and back to the first row");
}

#[test]
fn what_the_files_cannot_account_for_is_a_legend_entry_of_its_own_and_never_part_of_a_size() {
    // the made-up drive holds exactly what its files add up to: the legend ends with Free
    let r = Rig::new("drive-map", SHORT);
    assert!(r.rect(ID_LEGEND + 8).is_some() && r.rect(ID_LEGEND + 9).is_none(), "eight categories, then Free");
    // Windows says 20 GB more are in use than the files hold (the file table, metadata, shadow copies): one entry more, before Free
    let mut disk = state_of("drive-map");
    disk.drives[0].free -= 20 << 30;
    let r = Rig::with(disk, SHORT);
    assert!(r.rect(ID_LEGEND + 9).is_some(), "Unaccounted, then Free");
    // a sliver of a percent is not worth an entry
    let mut disk = state_of("drive-map");
    disk.drives[0].free -= 1 << 20;
    let r = Rig::with(disk, SHORT);
    assert!(r.rect(ID_LEGEND + 9).is_none());
}
