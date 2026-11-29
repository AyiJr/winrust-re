use super::*;

/// 7 DIPs a character, wraps on the box's width.
struct Fake;
impl Measure for Fake {
    fn width(&mut self, s: &str, _: Font) -> f32 {
        s.chars().count() as f32 * 7.0
    }
    fn lines(&mut self, s: &str, _: Font, w: f32) -> usize {
        ((s.chars().count() as f32 * 7.0 / w).ceil() as usize).max(1)
    }
}

fn app() -> App {
    App { key: "a".into(), name: "App".into(), icon: AppIcon::Winrust }
}

#[test]
fn a_centre_row_is_as_tall_as_the_mockups() {
    // padding 12 + title 20 + gap 3 + two lines of 18.125 + padding 12
    let n = Note::new(app(), "Title", "x".repeat(60));
    let p = parts(&n, Flavour::Centre, 360.0, false, 0, &mut Fake);
    assert!((p.h - (24.0 + 20.0 + 3.0 + 2.0 * LINE)).abs() < 1e-3, "{}", p.h);
    // a long text is cut at two lines
    let long = Note::new(app(), "T", "x".repeat(500));
    assert_eq!(parts(&long, Flavour::Centre, 360.0, false, 0, &mut Fake).body.map(|b| b.1), Some(2));
    // a picture leaves one line and adds 3 + 8 + 110
    let pic = Note::new(app(), "T", "x".repeat(500)).image("a.png");
    let p = parts(&pic, Flavour::Centre, 360.0, false, 0, &mut Fake);
    assert!((p.h - (24.0 + 20.0 + 3.0 + LINE + 3.0 + 8.0 + 110.0)).abs() < 1e-3);
    // buttons: 3 + 8 + 28
    let acts = Note::new(app(), "T", "b").acts(vec![Act { label: "Open".into(), does: Do::Open("x".into()) }, Act { label: "Show".into(), does: Do::Show("x".into()) }]);
    let p = parts(&acts, Flavour::Centre, 360.0, false, 0, &mut Fake);
    assert!((p.h - (24.0 + 20.0 + 3.0 + LINE + 3.0 + 8.0 + 28.0)).abs() < 1e-3);
    assert_eq!(p.acts.len(), 2);
    assert!(p.acts[1].1.x > p.acts[0].1.x + p.acts[0].1.w, "6 apart, side by side");
}

#[test]
fn mark_as_read_is_a_pop_up_button_only_and_a_reply_field_takes_the_buttons_place() {
    let n = Note::new(app(), "T", "b").acts(vec![Act { label: "Reply".into(), does: Do::Reply }, Act { label: "Mark as read".into(), does: Do::Read }]);
    assert_eq!(parts(&n, Flavour::Centre, 360.0, false, 0, &mut Fake).acts.len(), 1);
    assert_eq!(parts(&n, Flavour::Pop, 368.0, false, 0, &mut Fake).acts.len(), 2);
    let p = parts(&n, Flavour::Centre, 360.0, true, 0, &mut Fake);
    assert!(p.acts.is_empty() && p.reply.is_some());
    let (f, s) = p.reply.unwrap();
    assert!(f.contains(s.cx(), s.cy()) && (f.h - 36.0).abs() < 1e-3 && (s.w - 28.0).abs() < 1e-3);
}

#[test]
fn a_pop_up_is_laid_out_like_the_mockups() {
    // 12 + the app's line 20 + 10 + title 16 + 3 + three lines + 14
    let n = Note::new(app(), "Title", "x".repeat(900));
    let p = parts(&n, Flavour::Pop, 368.0, false, 0, &mut Fake);
    assert!((p.h - (12.0 + 20.0 + 10.0 + 16.0 + 3.0 + 3.0 * LINE + 14.0)).abs() < 1e-3, "{}", p.h);
    let with = Note::new(app(), "T", "b").avatar('A', 0, 0).image("a.png").acts(vec![Act { label: "Open".into(), does: Do::Read }]);
    let q = parts(&with, Flavour::Pop, 368.0, false, 0, &mut Fake);
    // the avatar (40) is taller than the text; the picture is 150 high 10 below; the buttons are 32 high 12 below
    assert!((q.h - (12.0 + 20.0 + 10.0 + 40.0 + 10.0 + 150.0 + 12.0 + 32.0 + 14.0)).abs() < 1e-3, "{}", q.h);
    assert_eq!(q.acts[0].1.w, 368.0 - 28.0);
}

#[test]
fn hits_have_keys_that_do_not_collide() {
    let hs = [Hit::Dnd, Hit::ClearAll, Hit::DndOff, Hit::Undo, Hit::Stack(0), Hit::More(0), Hit::ClearGroup(0), Hit::Item(7), Hit::Dismiss(7), Hit::Act(7, 0), Hit::Act(7, 1), Hit::Send(7), Hit::Field(7), Hit::Item(8)];
    let mut keys: Vec<i32> = hs.iter().map(|h| h.key()).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), hs.len());
}

#[test]
fn the_centre_lays_out_groups_and_scrolls_inside_its_room() {
    notify::with(|s| *s = notify::Store::new());
    notify::with(|s| {
        for i in 0..12 {
            s.push(Note::new(app(), format!("n{i}"), "x".repeat(300)), 0);
        }
        s.toggle_stack("a"); // twelve of one app are a closed stack until it is opened
    });
    let mut c = Centre::new(400.0);
    let h = c.relayout(&mut Fake, 1000);
    assert!((h - 400.0).abs() < 1e-3, "twelve notes fill the room: {h}");
    assert!(c.lay.content > 400.0);
    c.wheel(false);
    c.relayout(&mut Fake, 1000);
    assert!((c.scroll - 60.0).abs() < 1e-3);
    for _ in 0..100 {
        c.wheel(false);
    }
    c.relayout(&mut Fake, 1000);
    assert!((c.scroll - (c.lay.content - c.lay.view.h)).abs() < 1e-3, "scrolled to the end and no further");
    // the list's controls answer only inside its viewport
    let first = c.lay.hits.iter().position(|e| e.scrolls).unwrap();
    let r = c.lay.hits[first].rect;
    let above = Rect::new(r.x, c.lay.view.y - 10.0, r.w, 5.0);
    assert!(c.hit(above.cx(), above.cy()).is_none_or(|i| !c.lay.hits[i as usize].scrolls));
    notify::with(|s| *s = notify::Store::new());
    let h = c.relayout(&mut Fake, 2000);
    assert!((h - (52.0 + 128.0)).abs() < 1e-3, "empty: the header and the picture: {h}");
    assert_eq!(c.scroll, 0.0);
}

#[test]
fn a_long_app_name_leaves_room_for_the_pill_and_the_clear_button() {
    notify::with(|s| *s = notify::Store::new());
    let long = App { key: "l".into(), name: "A very long application name that goes on and on".repeat(3), icon: AppIcon::Winrust };
    notify::with(|s| {
        for t in ["one", "two", "three"] {
            s.push(Note::new(long.clone(), t, "b"), 0);
        }
    });
    let mut c = Centre::new(800.0);
    c.relayout(&mut Fake, 0);
    let g = &c.lay.groups[0];
    assert!(g.can_expand && g.pill.x + g.pill.w <= g.clear.x, "pill {:?}, clear {:?}", g.pill, g.clear);
    notify::with(|s| *s = notify::Store::new());
}

#[test]
fn do_not_disturb_adds_its_strip_and_the_buttons_stand_where_the_mockup_has_them() {
    notify::with(|s| *s = notify::Store::new());
    let mut c = Centre::new(800.0);
    let empty = c.relayout(&mut Fake, 0);
    notify::with(|s| s.set_dnd(true));
    let dnd = c.relayout(&mut Fake, 10);
    assert!((dnd - empty - 48.0).abs() < 1e-3);
    let btn = c.lay.hits.iter().find(|e| e.hit == Hit::Dnd).unwrap().rect;
    assert_eq!((btn.x + btn.w, btn.w, btn.h), (W - 10.0, 32.0, 32.0), "32 square, 10 from the right with nothing beside it");
    notify::with(|s| {
        s.set_dnd(false);
        s.push(Note::new(app(), "t", "b"), 0);
    });
    c.relayout(&mut Fake, 20);
    let dnd = c.lay.hits.iter().find(|e| e.hit == Hit::Dnd).unwrap().rect;
    let clear = c.lay.hits.iter().find(|e| e.hit == Hit::ClearAll).unwrap().rect;
    assert!((clear.x - (dnd.x + dnd.w + 8.0)).abs() < 1e-3 && (clear.x + clear.w - (W - 10.0)).abs() < 1e-3, "Clear all is last, Do not disturb 8 before it");
    notify::with(|s| *s = notify::Store::new());
}
