use super::paint::shrink;
use super::*;

fn facts() -> Facts {
    Facts { time: "03:57".into(), date: "Thu, 26 Nov".into(), battery: Some((98, false)), volume: Some((72, false)), reminder: None, notch: false, thin: false, hidden: false, motion: Anim::Full, opacity: 85, keep: false, max_line: false }
}

fn track(title: &str, playing: bool, stamp: u64) -> Option<Track> {
    Some(Track { title: title.into(), artist: "Queen".into(), playing, place: Some(Place { at: 60_000, len: 225_000, stamp }), cover: None })
}

fn gfx() -> Gfx {
    // SAFETY: COM for WIC on this test thread.
    unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED).ok().ok() };
    Gfx::new(1.0).unwrap()
}

#[test]
fn which_size_when() {
    let w = |hover, pin, peek, folded| Want { hover, pin, peek, folded };
    let none = Want::default();
    // (thin, music): compact at rest; the line only when the setting asks for it and there is no music
    assert_eq!([(false, false), (false, true), (true, true), (true, false)].map(|(t, m)| size_of(none, t, m)), [Size::Compact, Size::Compact, Size::Compact, Size::Line]);
    // the pointer, a click and a new track each open it, whatever else is
    for want in [w(true, false, false, false), w(false, true, false, false), w(false, false, true, false), w(true, false, false, true), w(false, false, true, true)] {
        for (thin, music) in [(false, false), (true, false), (true, true)] {
            assert_eq!(size_of(want, thin, music), Size::Open, "{want:?}");
        }
    }
    // folded by a right click: a line, with music too
    assert_eq!(size_of(w(false, false, false, true), false, true), Size::Line);
}

#[test]
fn both_shapes_have_the_mockups_sizes() {
    let all = [(Size::Line, true), (Size::Compact, false), (Size::Compact, true), (Size::Open, false), (Size::Open, true)];
    let of = |notch| all.map(|(s, m)| form(s, m, notch)).map(|f| (f.w, f.h, f.top, f.r, f.pt));
    assert_eq!(of(false), [(96.0, 6.0, 8.0, 3.0, 0.0), (150.0, 32.0, 8.0, 16.0, 0.0), (230.0, 32.0, 8.0, 16.0, 0.0), (300.0, 84.0, 8.0, 38.0, 0.0), (380.0, 148.0, 8.0, 38.0, 0.0)]);
    assert_eq!(of(true), [(96.0, 10.0, 0.0, 3.0, 4.0), (150.0, 36.0, 0.0, 16.0, 4.0), (230.0, 36.0, 0.0, 16.0, 4.0), (300.0, 88.0, 0.0, 26.0, 4.0), (380.0, 152.0, 0.0, 26.0, 4.0)]);
    // the largest one and its shadow fit the window, in the middle of it
    let b = hit_box(Size::Open, true, true);
    assert!(b.cx() == WIN.0 / 2.0 && b.x >= 42.0 && b.y + b.h + 10.0 + 42.0 <= WIN.1 + 1e-3);
    // what catches the mouse is the island alone, and a margin round the line
    assert_eq!(hit_box(Size::Compact, false, false), Rect::new(159.0, 8.0, 150.0, 32.0));
    assert_eq!(hit_box(Size::Line, false, false), Rect::new(186.0 - 12.0, 8.0, 96.0 + 24.0, 6.0 + 12.0));
    assert_eq!(hit_box(Size::Line, false, true), Rect::new(174.0, 0.0, 120.0, 22.0));
}

#[test]
fn the_buttons_are_where_they_are_drawn() {
    let mut i = Island::new(facts(), 0);
    i.set_track(track("A", true, 0), 0);
    let at = |i: &Island, x: f32, y: f32| i.zone(44.0 + x, y);
    assert_eq!(at(&i, 190.0, 8.0 + 120.0), None, "the compact view has none");
    i.wants(0, |w| w.pin = true);
    assert_eq!([131.0, 161.0, 167.0, 173.0, 207.0, 219.0, 249.0, 255.0].map(|x| at(&i, x, 128.0)), [Some(Zone::Prev), Some(Zone::Prev), None, Some(Zone::Play), Some(Zone::Play), Some(Zone::Next), Some(Zone::Next), None]);
    assert_eq!(at(&i, 380.0 - 54.0, 8.0 + 30.0), Some(Zone::Pin));
    assert_eq!(at(&i, 350.0, 128.0), None, "the battery is there");
    i.set_facts(Facts { battery: None, notch: true, ..facts() }, 0);
    assert_eq!((at(&i, 350.0, 124.0), at(&i, 190.0, 4.0 + 102.5)), (Some(Zone::Volume), Some(Zone::Play)), "the notch's contents stand 4 px lower");
    // a click counts where it began
    i.point(Some(Zone::Play), 0);
    i.press(0);
    assert_eq!(i.release(50), Some(Some(1)));
    i.press(60);
    i.point(None, 70);
    assert_eq!((i.release(80), i.release(90)), (None, None));
    i.press(100);
    assert_eq!(i.release(110), Some(None), "the island itself");
}

#[test]
fn a_title_runs_only_when_it_does_not_fit() {
    let mut g = gfx();
    let mut long = |title: &str, open: bool| {
        let mut i = Island::new(facts(), 0);
        i.set_track(track(title, true, 0), 0);
        i.wants(0, |w| w.pin = open);
        (i.long(&mut g), i.pace(&mut g, 5000))
    };
    let (short, wide) = ("Bohemian", "Several Species of Small Furry Animals Gathered Together in a Cave");
    assert_eq!([long(short, false), long(short, true)], [(false, Pace::Every(EQ_MS)); 2]);
    assert_eq!([long(wide, false), long(wide, true)], [(true, Pace::Every(RUN_MS)); 2]);
    assert_eq!([long("Bohemian Rhapsody Live", false).0, long("Bohemian Rhapsody Live", true).0], [true, false], "the open view has more room");
    // the mockup's speeds: round(25 * .19 + 3) and round(91 * .2 + 3) seconds for one pass, after a rest of 1.6 s
    assert_eq!((run_ms(25, false), run_ms(91, true)), (8000.0, 21000.0));
    assert_eq!([0, 1600, 1600 + 4000, 1600 + 8000].map(|t| run_at(t, 8000.0, 200.0)), [0.0, 0.0, 100.0, 0.0]);
}

#[test]
fn a_paused_title_stands_where_it_was() {
    let mut i = Island::new(facts(), 0);
    i.set_track(track("A", true, 0), 1000);
    i.set_track(track("A", false, 0), 5000);
    assert_eq!(i.ran, (4000, None));
    i.set_track(track("A", true, 0), 9000);
    assert_eq!(i.ran, (4000, Some(9000)));
    i.set_track(track("B", true, 0), 9500);
    assert_eq!(i.ran, (0, Some(9500)), "another title starts anew");
}

#[test]
fn another_track_that_plays_is_worth_a_look() {
    assert_eq!((LEAVE_MS, PEEK_MS), (220, 3000));
    let mut i = Island::new(facts(), 0);
    assert!(i.set_track(track("A", true, 0), 0));
    assert!(!i.set_track(track("A", false, 0), 10) && !i.set_track(track("A", true, 0), 20), "paused and resumed");
    assert!(i.set_track(track("B", true, 0), 30));
    assert!(!i.set_track(track("C", false, 0), 40), "changed while it is paused");
    assert!(!i.set_track(track("", true, 0), 50), "a player between two tracks");
    assert!(!i.set_track(None, 60));
    i.flip(70);
    assert!(!i.music, "no session: nothing to flip");
}

#[test]
fn at_rest_nothing_is_painted() {
    let mut g = gfx();
    let mut i = Island::new(facts(), 0);
    assert_eq!(i.pace(&mut g, 100), Pace::Screen, "it fades in");
    let _ = i.frame(&mut g, 100);
    assert!(i.frame(&mut g, 2000), "the last frame of the motion");
    for s in 0..60 {
        i.set_facts(facts(), 3000 + s * 1000);
        assert!(!i.frame(&mut g, 3000 + s * 1000));
    }
    assert_eq!(i.pace(&mut g, 63_000), Pace::Rest);
    i.set_facts(Facts { time: "03:58".into(), ..facts() }, 63_000);
    assert!(i.frame(&mut g, 63_000) && !i.frame(&mut g, 64_000), "the minute changed: one frame");
}

#[test]
fn music_moves_only_while_it_can_be_seen() {
    let mut g = gfx();
    let mut i = Island::new(facts(), 0);
    i.set_track(track("A", true, 0), 0);
    let mut pace = |i: &Island| i.pace(&mut g, 10_000);
    assert_eq!(pace(&i), Pace::Every(50));
    i.set_facts(Facts { hidden: true, ..facts() }, 0);
    assert_eq!(pace(&i), Pace::Rest, "behind a full-screen program");
    i.set_facts(Facts { motion: Anim::Off, ..facts() }, 0);
    assert_eq!(pace(&i), Pace::Rest, "motion is off");
    i.set_facts(facts(), 0);
    i.wants(0, |w| w.folded = true);
    assert_eq!(pace(&i), Pace::Rest, "the line shows no equalizer");
    i.wants(0, |w| w.folded = false);
    i.set_track(track("A", false, 0), 0);
    assert_eq!(pace(&i), Pace::Rest, "paused");
}

#[test]
fn without_motion_a_change_is_there_at_once_and_the_seconds_still_count() {
    let mut g = gfx();
    let mut i = Island::new(Facts { motion: Anim::Off, ..facts() }, 0);
    i.set_track(track("A", true, 0), 0);
    i.wants(0, |w| w.pin = true);
    assert!((i.w.value(0), i.h.value(0)) == (380.0, 148.0) && !i.moving(0) && i.fade(0) == (1.0, 0.0));
    assert!(i.frame(&mut g, 0) && !i.frame(&mut g, 900) && i.frame(&mut g, 1000), "a frame for each second of the track");
}

#[test]
fn the_progress_jumps_smoothly_only_where_the_player_jumped() {
    let mut i = Island::new(facts(), 0);
    i.set_track(track("A", true, 0), 0);
    let at = |at, stamp| Some(Track { place: Some(Place { at, len: 225_000, stamp }), ..track("A", true, 0).unwrap() });
    i.set_track(at(65_100, 5000), 5000);
    assert!(!i.jump.running(5001), "the player's clock and ours agree");
    i.set_track(at(165_000, 6000), 6000);
    assert!(i.jump.running(6001) && i.jump.value(6000) < -0.4 && i.jump.value(6500) == 0.0);
    assert_eq!([0, 84_900, 3_723_000].map(clock), ["0:00", "1:24", "1:02:03"]);
}

#[test]
fn a_cover_is_made_small_by_its_means() {
    let c = Cover { side: 4, px: (0..16).map(|i| 0xff00_0000 | if i % 4 < 2 { 100 } else { 200 } | (i / 8 * 80) << 8).collect() };
    assert_eq!(shrink(&c, 2, 2, (0.0, 0.0, 1.0, 1.0)), [0xff00_0064, 0xff00_00c8, 0xff00_5064, 0xff00_50c8]);
    assert_eq!(shrink(&c, 1, 1, (0.0, 0.0, 1.0, 1.0)), [0xff00_2896]);
    assert_eq!(shrink(&c, 8, 8, (0.0, 0.25, 1.0, 0.75)).len(), 64, "larger than the cover");
}

#[test]
fn the_equalizer_stays_in_its_box() {
    for ms in (0..1800).step_by(7) {
        assert!((0..4).all(|i| (0.25..=1.0).contains(&eq_bar(i, ms))));
    }
    assert_eq!((eq_bar(0, 0), eq_bar(0, 450), eq_bar(0, 900)), (0.25, 1.0, 0.25));
}

#[test]
fn a_maximized_window_makes_it_the_line_near_the_edge_and_music_may_keep_it_open() {
    let mut isl = Island::new(Facts { max_line: true, ..facts() }, 0);
    isl.set_track(track("Bohemian Rhapsody", true, 0), 0);
    assert_eq!(isl.size(), Size::Line);
    assert_eq!(isl.hit_box().y, MAX_LINE_TOP, "3 px from the edge");
    isl.wants(0, |w| w.hover = true); // the pointer rested on it
    assert_eq!(isl.size(), Size::Open);
    let mut isl = Island::new(Facts { keep: true, ..facts() }, 0);
    isl.set_track(track("Bohemian Rhapsody", true, 0), 0);
    assert_eq!(isl.size(), Size::Open, "it plays: it stays open");
    isl.wants(0, |w| w.folded = true);
    assert_eq!(isl.size(), Size::Line, "folded by hand, it folds");
    isl.wants(0, |w| w.folded = false);
    isl.flip(0);
    assert_eq!(isl.size(), Size::Compact, "paused: it rests again");
}