use winrust_ui::frame::Req;

use super::demo::make;
use super::*;
use crate::model::tests::row;
use crate::values::Kind;

fn dialogs(cx: &Cx) -> usize {
    cx.reqs.iter().filter(|r| matches!(r, Req::Dialog { .. })).count()
}

#[test]
fn what_an_older_reading_finds_is_dropped() {
    let mut v = Viewer::new(&Default::default());
    v.epoch = 3;
    let mut cx = Cx::default();
    v.take(vec![Msg::Rows { epoch: 2, rows: vec![row(1, "old", 1, Kind::Info, 15, 1, "")] }, Msg::Rows { epoch: 3, rows: vec![row(9, "new", 2, Kind::Error, 15, 2, "")] }], &mut cx);
    assert_eq!(v.m.rows.len(), 1);
    assert_eq!(v.m.sel, Some(9), "the first event is selected as it comes");
    v.take(vec![Msg::Texts { epoch: 2, texts: vec![(9, "stale".into())] }, Msg::Page { epoch: 2, more: None, err: Some(5) }], &mut cx);
    assert_eq!((v.m.rows[0].text.as_deref(), v.m.phase.clone()), (None, Phase::Ready));
    v.take(vec![Msg::Texts { epoch: 3, texts: vec![(9, "fresh".into())] }, Msg::Page { epoch: 3, more: Some("b".into()), err: None }], &mut cx);
    assert_eq!((v.m.rows[0].text.as_deref(), v.m.more.as_deref()), (Some("fresh"), Some("b")));
}

#[test]
fn a_log_without_rights_is_the_locked_state_and_a_broken_one_says_why() {
    let mut v = Viewer::new(&Default::default());
    let mut cx = Cx::default();
    v.take(vec![Msg::Page { epoch: 0, more: None, err: Some(5) }], &mut cx);
    assert!(v.denied());
    assert!(v.menu_items().iter().any(|i| i.value == Some(M_EXPORT) && i.disabled));
    let mut v = Viewer::new(&Default::default());
    v.take(vec![Msg::Page { epoch: 0, more: None, err: Some(15007) }], &mut cx);
    assert_eq!(v.m.phase, Phase::Failed(15007));
}

#[test]
fn clearing_is_offered_only_as_administrator_and_only_through_the_dialog() {
    let mut cx = Cx::default();
    let mut v = make("system");
    assert!(!v.can_clear());
    assert!(v.menu_items().iter().any(|i| i.value == Some(M_CLEAR) && i.disabled && !i.danger));
    v.menu(M_CLEAR, &mut cx);
    assert_eq!(dialogs(&cx), 0, "no dialog without rights");
    let mut v = make("admin");
    assert!(v.menu_items().iter().any(|i| i.value == Some(M_CLEAR) && !i.disabled && i.danger));
    v.menu(M_CLEAR, &mut cx);
    assert_eq!(dialogs(&cx), 1);
    // a saved file and an empty log are never cleared
    v.log = LogId::File(r"C:\a.evtx".into());
    assert!(!v.can_clear());
    let mut v = make("empty");
    v.admin = true;
    assert!(!v.can_clear());
}

#[test]
fn the_copy_has_the_event_as_drawn_with_odd_characters_intact() {
    let mut v = make("system");
    let rec = v.m.sel.unwrap();
    let d = v.detail.as_mut().unwrap();
    d.text = "a\u{0}b <x> & \"q\" 日本語\nnext\r\nline".into();
    d.user = "NT AUTHORITY\\SYSTEM".into();
    let s = v.copy_text().unwrap();
    assert!(s.contains("Источник: Service Control Manager\r\n"), "{s}");
    assert!(s.contains("Пользователь: NT AUTHORITY\\SYSTEM\r\n"));
    assert!(s.ends_with("ab <x> & \"q\" 日本語\r\nnext\r\nline\r\n"), "{s:?}");
    assert!(!s.contains('\0'));
    v.xml = true;
    let x = v.copy_text().unwrap();
    assert!(x.starts_with("<Event xmlns=") && x.contains("<EventID>7031</EventID>\r\n"), "{x}");
    assert_eq!(v.m.sel, Some(rec));
    // nothing selected: nothing to copy
    assert!(make("no-selection").copy_text().is_none());
}

#[test]
fn every_state_of_the_design_is_made() {
    for s in demo::STATES {
        let v = make(s);
        assert_eq!(v.denied(), matches!(s, "security-locked" | "denied-menu"), "{s}");
    }
    assert_eq!(make("errors-search").m.shown.len(), 1);
    assert!(make("nothing-matches").m.shown.is_empty());
}
