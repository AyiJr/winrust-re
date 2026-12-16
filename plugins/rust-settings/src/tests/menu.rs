//! The Right-click menu page: what its switches ask of the system (the demo one: nothing here reads or writes the registry).

use super::*;
use crate::{
    menu::{Lock, Target},
    menupage::MenuCard,
    os::Os,
};

fn card(s: &Settings) -> &MenuCard {
    match &s.pg.groups[0].extra {
        Extra::Menu(m) => m,
        _ => panic!("the page starts with its card"),
    }
}

fn ext(name: &'static str) -> impl Fn(&Line) -> bool {
    move |l| matches!(&l.row, Row::Ext(n, ..) if n == name)
}

fn exts(s: &Settings) -> Vec<&Line> {
    s.pg.groups.iter().flat_map(|g| &g.rows).filter(|l| matches!(l.row, Row::Ext(..))).collect()
}

#[test]
fn the_page_stands_after_apps_and_search() {
    assert_eq!(MENU_PAGE, SEARCH_PAGE + 1);
    assert_eq!((page_for("contextmenu"), page_for("rightclick"), page_for("apps")), (MENU_PAGE, MENU_PAGE, APPS_PAGE));
    let (s, _d) = win("menu");
    assert_eq!((s.page, exts(&s).len()), (MENU_PAGE, 12));
    assert_eq!(card(&s).items.iter().filter(|i| i.on).count(), 8, "the file menu of the design: WinRAR is hidden");
}

#[test]
fn a_switch_hides_an_extension_and_shows_it_again() {
    let (mut s, d) = win("menu");
    let before = card(&s).title.clone();
    press(&mut s, ext("7-Zip"), P_CTL);
    let id = d.menu_exts().unwrap()[0].clsid.clone();
    assert_eq!(d.log(), vec![format!("menu_set {id} false")]);
    assert!(s.menu_dirty && s.menu_new.is_none(), "saved; nothing came back");
    assert_ne!(card(&s).title, before, "one fewer is shown");
    assert!(card(&s).items.iter().any(|i| i.clsid == id && !i.on), "its line of the picture folds away");
    // the line itself is a switch too
    press(&mut s, ext("7-Zip"), P_BODY);
    assert_eq!(d.log()[1], format!("menu_set {id} true"));
    assert_eq!(s.menu_new.as_ref().map(|n| n.0.as_str()), Some(id.as_str()), "the line that came back is lit");
    assert_eq!(card(&s).title, before);
}

#[test]
fn what_the_organization_manages_is_not_switched() {
    let (mut s, d) = win("menu");
    let l = s.line(s.flat_of(ext("Microsoft Defender")).unwrap()).unwrap();
    assert!(l.dis && l.lock && l.badge.is_some());
    let cx = press(&mut s, ext("Microsoft Defender"), P_CTL);
    assert!(d.log().is_empty());
    assert_eq!(toasts(&cx), vec![crate::menupage::lock_text(Lock::Admin).to_string()]);
    assert!(!s.menu_dirty);
}

#[test]
fn an_extension_without_a_name_shows_its_clsid() {
    let (s, d) = win("menu");
    let anon = d.menu_exts().unwrap().into_iter().find(|e| e.name.is_empty()).unwrap();
    let l = exts(&s).into_iter().find(|l| matches!(&l.row, Row::Ext(_, id, _) if *id == anon.clsid)).unwrap();
    assert!(l.sub.starts_with(&anon.clsid) && l.badge.is_some() && !l.row.label().is_empty());
}

#[test]
fn show_all_brings_back_what_this_page_hid() {
    let (mut s, d) = win("menu");
    let hidden: Vec<String> = d.menu_exts().unwrap().iter().filter(|e| !e.on).map(|e| format!("menu_set {} true", e.clsid)).collect();
    assert_eq!(hidden.len(), 2);
    let g = s.pg.groups.iter().position(|g| matches!(g.act.as_ref().map(|a| &a.what), Some(GAct::MenuShowAll))).expect("something is hidden: the button is there");
    let cx = click(&mut s, ID_GACT + g as Id);
    assert_eq!(d.log(), hidden);
    assert_eq!(toasts(&cx).len(), 1);
    assert!(s.pg.groups.iter().all(|g| g.act.is_none()), "nothing is hidden: the button is gone");
    assert!(d.menu_exts().unwrap().iter().all(|e| e.on));
}

#[test]
fn the_search_looks_at_the_name_and_at_the_words_of_the_item() {
    let (mut s, _d) = win("menu-search");
    assert_eq!(exts(&s).len(), 1, "git");
    assert_eq!(card(&s).tab, Target::Folder);
    s.demo_app_search("playlist");
    s.reread();
    assert!(matches!(&exts(&s)[..], [l] if l.row.label() == "VLC media player"));
    s.demo_app_search("zzzq");
    s.reread();
    assert!(exts(&s).is_empty() && s.pg.groups.iter().any(|g| !g.empty.is_empty()));
}

#[test]
fn the_switch_of_the_picture_changes_only_the_picture() {
    let (mut s, d) = win("menu");
    click(&mut s, ID_MENU_TAB + 3);
    assert_eq!(card(&s).tab, Target::Drive);
    assert_eq!(card(&s).items.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(), ["7-Zip", "Scan with Microsoft Defender", "Turn on BitLocker"]);
    assert_eq!(exts(&s).len(), 12, "the list is always whole");
    assert!(d.log().is_empty());
    click(&mut s, ID_MENU_TAB + 2);
    assert_eq!(card(&s).items.iter().map(|i| i.on).collect::<Vec<_>>(), [true, true, false], "Code and Git show on a folder's background, NVIDIA is hidden");
}

#[test]
fn while_reading_and_with_nothing_to_show_there_is_only_the_card() {
    let (s, _d) = win("menu-loading");
    assert!(card(&s).loading && !card(&s).tabs && s.pg.groups.len() == 1);
    let (s, _d) = win("menu-empty");
    assert!(!card(&s).loading && !card(&s).tabs && !card(&s).none.is_empty() && s.pg.groups.len() == 1);
}

#[test]
fn every_state_of_the_page_draws() {
    for state in ["menu", "menu-saved", "menu-search", "menu-loading", "menu-empty"] {
        let mut r = Rig::new(state);
        r.frame();
    }
}
