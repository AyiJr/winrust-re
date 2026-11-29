//! The search.

use super::*;

#[test]
fn search_finds_lines_by_label_value_and_section_case_insensitively() {
    let pgs = pages();
    // by label
    let f = search::search(&pgs, "BRIGHT"); // only the HDR line says "Brighter highlights"
    assert!(f.is_empty() || f.iter().all(|f| f.page == 0), "{f:?}"); // (the built-in display has no HDR line: nothing, or only Display)
    // by value: the About page holds the computer name as a value
    let f = search::search(&pgs, "alex-pc");
    assert!(f.iter().any(|f| f.page == ABOUT_PAGE), "{f:?}");
    // by section title: every line of "Volume per app"
    let title = pgs[1].groups[2].title.to_lowercase();
    let f = search::search(&pgs, &title);
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].page, 1);
    assert!(f[0].hits.iter().all(|h| h.sub.ends_with(&pgs[1].groups[2].title)), "{:?}", f[0].hits);
    // case does not matter, and neither does the space round the word
    assert_eq!(search::search(&pgs, "  PAGE "), search::search(&pgs, "page"));
}

#[test]
fn search_groups_by_page_in_the_sidebars_order_and_caps_a_page_at_six() {
    let pgs = pages();
    let f = search::search(&pgs, "e");
    let order: Vec<usize> = f.iter().map(|f| f.page).collect();
    let mut sorted = order.clone();
    sorted.sort_unstable();
    assert_eq!(order, sorted, "pages come in the sidebar's order");
    assert!(f.iter().all(|f| f.hits.len() <= search::PER_PAGE), "at most six lines for a page");
    // twelve programs, six shown
    let apps = search::search(&pgs, "1");
    let a = apps.iter().find(|f| f.page == APPS_PAGE).expect("the versions match");
    assert_eq!(a.hits.len(), 6);
    // an empty or blank query finds nothing
    assert!(search::search(&pgs, "").is_empty() && search::search(&pgs, "   ").is_empty());
    assert!(search::search(&[], "e").is_empty());
}

#[test]
fn a_page_whose_title_matches_and_has_no_line_hits_shows_itself_as_a_page() {
    let pgs = pages();
    // the Windows Update page's title is "Центр обновления" under test (Russian): search for its own words
    let title = pgs[WU_PAGE].title.to_lowercase();
    let word = title.split_whitespace().next().unwrap().to_string();
    let f = search::search(&pgs, &word);
    let own = f.iter().find(|f| f.page == WU_PAGE);
    assert!(own.is_some(), "{word}: {f:?}");
    // a page that matches by title only: Personalization (no line says it)
    let t = pgs[PERSONAL_PAGE].title.to_lowercase();
    let f = search::search(&pgs, &t);
    let hit = f.iter().find(|f| f.page == PERSONAL_PAGE).and_then(|f| f.hits.first()).expect("the page itself");
    assert_eq!((hit.key.as_deref(), hit.sub.as_str()), (None, search::page_word()));
    assert!(search::search(&pgs, "zzzq").is_empty(), "nothing matches: no groups");
}

#[test]
fn a_hit_names_the_line_to_flash_and_where_it_is() {
    let pgs = pages();
    let want = pgs[0].groups.iter().flat_map(|g| &g.rows).find(|l| matches!(&l.row, Row::Cycle(_, _, Op::Hz))).unwrap();
    let f = search::search(&pgs, &want.row.label().to_lowercase());
    let h = &f[0].hits[0];
    assert_eq!((h.page, h.key.as_deref()), (0, Some(want.key.as_str())));
    assert!(h.sub.contains('\u{203a}'), "page \u{203a} section: {}", h.sub);
}

#[test]
fn typing_in_the_box_searches_and_a_click_on_a_hit_opens_the_page_and_flashes_the_line() {
    let (mut s, _d) = win("display");
    let mut cx = Cx { focus: Some(app::ID_SEARCH), ..Cx::default() };
    let word = page(0).groups.iter().flat_map(|g| &g.rows).find(|l| matches!(&l.row, Row::Cycle(_, _, Op::Hz))).unwrap().row.label().to_lowercase();
    s.text(&word, &mut cx);
    assert!(!s.found.is_empty(), "the text of the box was searched");
    click(&mut s, ID_NAV + 3); // another page, to see the hit bring us back
    s.text(&word, &mut cx);
    click(&mut s, ID_HIT);
    assert_eq!(s.page, 0);
    assert!(s.q.text.is_empty(), "the box is cleared");
    assert!(s.flash.is_some() && s.reveal.is_some(), "the line flashes and is scrolled to");
    // Esc in the box clears it
    s.text("zzzq", &mut cx);
    assert!(s.found.is_empty() && !s.q.text.is_empty());
    assert!(s.key(0x1B, Mods::default(), &mut cx), "Esc clears the box");
    assert!(s.q.text.is_empty());
}

#[test]
fn enter_in_the_box_opens_the_first_hit() {
    let (mut s, _d) = win("display");
    let mut cx = Cx { focus: Some(app::ID_SEARCH), ..Cx::default() };
    let word = page(BT_PAGE).groups.iter().flat_map(|g| &g.rows).find(|l| matches!(&l.row, Row::Switch(_, _, Op::Air))).unwrap().row.label().to_lowercase();
    s.text(&word, &mut cx);
    assert!(s.key(0x0D, Mods::default(), &mut cx));
    assert_eq!(s.page, BT_PAGE);
}
