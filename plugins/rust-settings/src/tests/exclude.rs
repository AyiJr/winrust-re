//! The Search page: what its lines do to search-exclude.txt (the demo one: the text is kept in memory, nothing touches the real file).

use super::*;
use crate::{
    excl::{self, Kind},
    os::Os,
};

fn key(k: &'static str) -> impl Fn(&Line) -> bool {
    move |l| l.key == k
}

fn listed(d: &Demo) -> Vec<(Kind, String)> {
    excl::rules(&d.excl_text()).into_iter().map(|r| (r.kind, r.text)).collect()
}

#[test]
fn the_page_stands_right_after_apps_and_before_the_right_click_menu() {
    assert_eq!((SEARCH_PAGE, MENU_PAGE), (APPS_PAGE + 1, APPS_PAGE + 2));
    assert_eq!((page_for("ms-settings:search"), page_for("exclusions")), (SEARCH_PAGE, SEARCH_PAGE));
    let (s, _d) = win("excl");
    assert_eq!(s.page, SEARCH_PAGE);
    // the three ways to add, then the five rules of the design, one line each
    let keys: Vec<&str> = s.pg.groups.iter().flat_map(|g| &g.rows).map(|l| l.key.as_str()).collect();
    assert_eq!(keys[..3], ["ex-add-dir", "ex-add-drive", "ex-add-name"]);
    assert_eq!(keys.len(), 3 + 5);
    assert!(s.pg.groups.iter().any(|g| g.note.ends_with("search-exclude.txt")));
}

#[test]
fn a_name_is_added_by_the_button_or_by_enter_and_the_file_keeps_its_other_lines() {
    let (mut s, d) = win("excl");
    s.fields.excl.set_text("  target ");
    let cx = press(&mut s, key("ex-add-name"), P_ACT);
    assert_eq!(listed(&d).last(), Some(&(Kind::Name, "target".into())));
    assert!(d.excl_text().starts_with("# Left out of search\r\nD:\\Builds\r\n") && d.excl_text().ends_with("target\r\n"), "the comment and the other lines stay");
    assert!(s.fields.excl.text.is_empty() && s.field_err.is_empty());
    assert_eq!(toasts(&cx), vec![excl::added_text("target")]);
    assert!(s.pg.groups.iter().flat_map(|g| &g.rows).any(|l| l.key == "ex:target"), "the page lists it at once");
    // Enter in the field does the same
    s.fields.excl.set_text(".cache");
    let mut cx = Cx::default();
    cx.focus = Some(id(&s, key("ex-add-name"), P_FIELD));
    s.key(0x0D, Mods::default(), &mut cx);
    assert_eq!(listed(&d).last(), Some(&(Kind::Name, ".cache".into())));
}

#[test]
fn a_rule_that_is_there_or_nothing_is_refused_under_the_field() {
    let (mut s, d) = win("excl-dup");
    assert_eq!(s.fields.excl.text, "node_modules");
    assert_eq!((s.field_err.as_str(), s.field_err_key.as_str()), ("«node_modules» уже в списке", "ex-add-name"));
    let before = d.excl_text();
    s.fields.excl.set_text("NODE_MODULES");
    press(&mut s, key("ex-add-name"), P_ACT);
    assert!(s.field_err.contains("NODE_MODULES") && d.excl_text() == before && d.log().is_empty(), "the same name in another case is the same rule");
    s.fields.excl.set_text("   ");
    press(&mut s, key("ex-add-name"), P_ACT);
    assert_eq!(s.field_err, excl::error_text(&excl::AddErr::Empty));
    assert!(d.log().is_empty());
}

#[test]
fn a_drive_comes_from_the_list_of_drives_that_are_not_left_out_yet() {
    let (mut s, d) = win("excl");
    // W: is in the file; C:, D: and E: are offered
    let (names, cur) = choices(Op::ExDrive).expect("drives are left");
    assert_eq!((names.iter().map(String::as_str).collect::<Vec<_>>(), cur), (vec!["C: \u{b7} Local disk", "D: \u{b7} Data", "E: \u{b7} Backup \u{b7} USB"], None));
    let at = id(&s, key("ex-add-drive"), P_CTL);
    let cx = click(&mut s, at);
    assert_eq!(menu(&cx).map(|m| m.1.len()), Some(3));
    let mut cx = Cx::default();
    s.pick_value(Op::ExDrive, 1, &mut cx);
    assert_eq!(listed(&d).last(), Some(&(Kind::Drive, "D:".into())));
    assert_eq!(toasts(&cx), vec![excl::added_text("D:")]);
    assert_eq!(choices(Op::ExDrive).map(|c| c.0.len()), Some(2), "D: is not offered again");
    // every drive added: the line says so and opens nothing
    for i in [0, 0] {
        s.pick_value(Op::ExDrive, i, &mut Cx::default());
    }
    assert!(choices(Op::ExDrive).is_none());
    let l = s.line(s.flat_of(key("ex-add-drive")).unwrap()).unwrap();
    assert_eq!(l.val, "Все добавлены");
    assert!(menu(&press(&mut s, key("ex-add-drive"), P_CTL)).is_none());
}

#[test]
fn the_folder_chooser_adds_the_folder_it_returns() {
    let (mut s, d) = win("excl");
    press(&mut s, key("ex-add-dir"), P_BODY);
    assert_eq!(d.log()[0], "excl_pick_folder");
    assert_eq!(listed(&d).last(), Some(&(Kind::Folder, r"D:\Work\Termoland\renders".into())));
    // the same folder again is refused in the toast (there is no field under that line)
    let cx = press(&mut s, key("ex-add-dir"), P_BODY);
    assert_eq!(toasts(&cx), vec![excl::error_text(&excl::AddErr::Dup(r"D:\Work\Termoland\renders".into()))]);
    assert_eq!(listed(&d).len(), 6);
}

#[test]
fn remove_takes_a_rule_out_and_keeps_the_comment() {
    let (mut s, d) = win("excl");
    let cx = press(&mut s, key("ex:node_modules"), P_CTL);
    assert_eq!(listed(&d).len(), 4);
    assert!(!d.excl_text().contains("node_modules") && d.excl_text().starts_with("# Left out of search"));
    assert_eq!(toasts(&cx), vec![excl::removed_text("node_modules")]);
    assert!(s.flat_of(key("ex:node_modules")).is_none());
}

#[test]
fn the_last_rule_removed_leaves_the_explanation_and_no_list() {
    let (mut s, d) = win("excl-none");
    assert!(listed(&d).is_empty());
    assert_eq!(s.pg.groups.len(), 1, "no group of rules, no warning");
    s.fields.excl.set_text("x");
    press(&mut s, key("ex-add-name"), P_ACT);
    assert_eq!(s.pg.groups.len(), 2);
    s.number_lines(); // what the next frame does
    press(&mut s, key("ex:x"), P_CTL);
    assert_eq!(s.pg.groups.len(), 1);
}

#[test]
fn an_old_search_service_gets_its_warning_and_a_new_one_does_not() {
    let (s, _d) = win("excl-old");
    assert_eq!(s.pg.groups[0].rows[0].key, "ex-old");
    assert_eq!(s.pg.groups[0].rows[0].tone, Tone::Warn);
    let (s, _d) = win("excl");
    assert!(s.pg.groups.iter().flat_map(|g| &g.rows).all(|l| l.key != "ex-old"));
}

#[test]
fn many_rules_are_all_listed_and_the_sidebar_search_finds_them() {
    let (s, _d) = win("excl-many");
    assert_eq!(s.pg.groups.last().unwrap().rows.len(), 34);
    assert!(s.pg.groups.iter().any(|g| g.note.starts_with("34 ")));
    let found = search::search(&pages(), "client-17");
    assert!(found.iter().any(|f| f.page == SEARCH_PAGE && f.hits.iter().any(|h| h.key.as_deref() == Some(r"ex:E:\Projects\client-17\build"))), "{found:?}");
}

#[test]
fn a_long_path_is_cut_in_the_middle_but_removed_by_its_whole_text() {
    let (mut s, d) = win("excl");
    let long = r"C:\Users\Alex\AppData\Local\Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState";
    let l = s.line(s.flat_of(|l| l.key == format!("ex:{long}")).unwrap()).unwrap();
    assert!(l.row.label().contains('\u{2026}') && l.row.label().ends_with("LocalState"));
    press(&mut s, |l| l.key == format!("ex:{long}"), P_CTL);
    assert!(!d.excl_text().contains("Microsoft.WindowsTerminal"));
}

#[test]
fn drawn_for_real_every_button_of_the_page_is_named_and_a_click_reaches_the_file() {
    let mut r = Rig::new("excl");
    // flat numbers: the three lines of adding, then the rules in file order
    for id in [row_id(0, P_BODY), crate::app::ID_FIRST_SELECT, row_id(2, P_FIELD), row_id(2, P_ACT), row_id(3, P_CTL), row_id(7, P_CTL)] {
        r.centre(id);
    }
    r.click(row_id(0, P_BODY));
    let log = r.demo.log();
    assert_eq!(log[0], "excl_pick_folder");
    assert!(log[1].starts_with("excl_save # Left out of search | D:\\Builds | W: | node_modules") && log[1].ends_with("renders | "), "{log:?}");
    r.demo.clear_log();
    r.click(row_id(3, P_CTL)); // the Remove button of D:\Builds
    assert!(r.demo.log()[0].starts_with("excl_save # Left out of search | W: | node_modules"), "{:?}", r.demo.log());
}
