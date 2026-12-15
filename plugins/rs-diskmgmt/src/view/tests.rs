use winrust_ui::frame::Cx;

use super::demo::{self, make};
use super::dialog::DlgKind;
use super::*;
use crate::jobs;
use crate::layout::Kind;
use crate::size::GIB;

#[test]
fn a_new_reading_keeps_the_selection_even_when_partitions_move() {
    let mut cx = Cx::default();
    let mut v = make("data");
    let d = v.selected().unwrap().guid.clone();
    // D: moves 1 GB to the right (as after a shrink of C): its key changes, its guid does not
    let mut l = demo::layout();
    for p in &mut l.disks[0].parts[2..] {
        p.key.offset += GIB;
    }
    v.apply(jobs::Msg::Layout(Ok(l)), &mut cx);
    assert_eq!(v.selected().unwrap().guid, d);
    assert_eq!(v.selected().unwrap().letter, Some('D'));
}

#[test]
fn the_first_reading_selects_the_volume_of_last_time() {
    let mut cx = Cx::default();
    let mut v = View::new();
    v.want = "\\\\?\\Volume{demo-E}\\".into();
    v.apply(jobs::Msg::Layout(Ok(demo::layout())), &mut cx);
    assert_eq!(v.selected().unwrap().letter, Some('E'));
    assert_eq!(v.phase, Phase::Ready);
}

#[test]
fn a_failed_reading_shows_the_reason_only_while_nothing_was_read() {
    let mut cx = Cx::default();
    let mut v = View::new();
    v.apply(jobs::Msg::Layout(Err("access".into())), &mut cx);
    assert_eq!(v.phase, Phase::Failed("access".into()));
    let mut v = make("data");
    v.apply(jobs::Msg::Layout(Err("access".into())), &mut cx);
    assert_eq!(v.phase, Phase::Ready, "the disks stay; a toast says it");
    assert_eq!(cx.reqs.len(), 1);
}

#[test]
fn locked_and_unelevated_partitions_open_no_dialog() {
    let mut cx = Cx::default();
    for (state, kind) in [("system", DlgKind::Delete), ("system", DlgKind::Resize), ("system", DlgKind::Letter), ("efi", DlgKind::Format), ("recovery", DlgKind::Delete), ("not-elevated", DlgKind::Delete), ("not-elevated", DlgKind::Label)] {
        let mut v = make(state);
        v.open_dialog(kind, &mut cx);
        assert!(v.dlg.is_none(), "{state} {kind:?}");
    }
    // the system volume may still be renamed
    let mut v = make("system");
    v.open_dialog(DlgKind::Label, &mut cx);
    assert!(v.dlg.is_some());
    assert!(v.why().is_some(), "and the panel says why the rest is locked");
}

#[test]
fn nothing_opens_while_an_operation_runs() {
    let mut cx = Cx::default();
    let mut v = make("progress");
    v.open_dialog(DlgKind::Label, &mut cx);
    assert!(v.dlg.is_none());
}

#[test]
fn delete_and_resize_ask_for_the_letter_before_their_button_works() {
    let v = make("delete");
    assert!(!v.dlg.as_ref().unwrap().ok_enabled());
    let v = make("delete-confirmed");
    assert!(v.dlg.as_ref().unwrap().ok_enabled());
    let mut v = make("resize-shrink");
    assert!(v.dlg.as_ref().unwrap().ok_enabled());
    v.dlg.as_mut().unwrap().confirm.set_text("C");
    assert!(!v.dlg.as_ref().unwrap().ok_enabled());
    // an unchanged size does nothing, even with the letter typed
    let mut v = make("resize");
    v.dlg.as_mut().unwrap().confirm.set_text("d");
    assert!(!v.dlg.as_ref().unwrap().ok_enabled());
}

#[test]
fn the_slider_stays_between_what_windows_answered() {
    let mut v = make("resize");
    let d = v.dlg.as_mut().unwrap();
    let (lo, hi) = d.range().unwrap();
    d.track = (100.0, 200.0);
    d.slide_to(0.0);
    assert_eq!(d.bytes(), Some(lo), "the far left is Windows' own minimum");
    d.slide_to(1000.0);
    assert_eq!(d.bytes(), Some(hi));
    d.size.set_text("99999");
    assert_eq!(d.bytes(), Some(hi), "a typed size is held to the ends");
    let req = d.request(true).unwrap();
    assert_eq!(req.typed, "");
    assert_eq!(req.seen.number, 0, "the request carries the disk as the dialog saw it");
}

#[test]
fn a_new_volume_starts_on_the_whole_space_and_the_first_free_letter() {
    let mut cx = Cx::default();
    let mut v = make("unallocated");
    v.open_dialog(DlgKind::New, &mut cx);
    let d = v.dlg.as_ref().unwrap();
    assert_eq!(d.letter, Some('G'));
    assert_eq!(d.bytes(), Some(d.part.size));
    assert!(d.ok_enabled());
    match d.request(true).unwrap().op {
        crate::ops::Op::Create { size, letter, .. } => assert_eq!((size, letter), (d.part.size, 'G')),
        _ => panic!(),
    }
}

#[test]
fn every_state_has_a_selection_and_the_status_counts_the_mockups_disks() {
    for s in demo::STATES {
        let v = make(s);
        assert!(v.selected().is_some(), "{s}");
    }
    let v = make("data");
    assert_eq!(v.status_text(), "2 диска · 4 тома · не занято 132 ГБ");
    assert_eq!(v.layout.parts().filter(|p| p.kind == Kind::Free).count(), 1);
}

#[test]
fn an_operation_ends_with_a_toast_and_no_progress() {
    let mut cx = Cx::default();
    let mut v = make("progress");
    v.apply(jobs::Msg::Step(crate::ops::Step::Working), &mut cx);
    assert_eq!(v.op.as_ref().unwrap().pct, 34);
    v.apply(jobs::Msg::Done(Err(crate::ops::Fail::System("Отказано в доступе".into()))), &mut cx);
    assert!(v.op.is_none());
    assert_eq!(cx.reqs.len(), 1, "the system's message is shown");
}
