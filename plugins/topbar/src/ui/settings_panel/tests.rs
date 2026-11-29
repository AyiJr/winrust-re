use super::*;

fn panel(page: Page, themes: usize) -> SettingsPanel {
    let info = Info { version: "0.5.9".into(), auto: || None, act: |_| {}, system: System::default, wallpaper: String::new };
    let themes = (0..themes).map(|i| Theme { name: format!("T{i}"), style: Style::Classic, colors: [u32::MAX; 7], opacity: 85, accent: Accent::Blue }).collect();
    SettingsPanel::new(info, themes, page)
}

fn gfx() -> Gfx {
    // SAFETY: COM for WIC on this test thread.
    unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED).ok().ok() };
    Gfx::new(1.0).unwrap()
}

#[test]
fn pages_are_as_tall_as_the_mockups() {
    let mut g = gfx();
    // measured from the mockup's DOM: the pages whose height does not depend on a setting or on how a text wraps
    for (page, themes, h) in [(Page::Main, 0, 700.0), (Page::Colors, 0, 532.0), (Page::Templates, 0, 240.0), (Page::Lang, 0, 326.0), (Page::Reset, 0, 230.0), (Page::Rollback, 0, 230.0)] {
        assert_eq!(panel(page, themes).size(&mut g), (392.0, h), "{page:?}");
    }
    // two templates: rows of 48 with a gap replace the empty note (56 + 8), and "delete a template" joins the save row (41)
    assert_eq!(panel(Page::Templates, 2).size(&mut g).1, 240.0 - 64.0 + 97.0 + 41.0);
}

#[test]
fn the_main_page_answers_hits_and_keys() {
    let mut g = gfx();
    let mut p = panel(Page::Main, 0);
    p.size(&mut g);
    assert_eq!(p.hit(100.0, 301.0), Some(GO_COLORS));
    assert_eq!(p.hit(366.0, 672.0), Some(GO_RESET));
    assert_eq!(p.hit(10.0, 344.0), Some(GO_TEMPLATES)); // the row reaches the panel's padding
    assert_eq!(p.hit(100.0, 100.0), Some(THEME)); // the first theme card
    assert_eq!(p.hit(100.0, 274.5), None); // the rule
    // the Appearance row: Light, Dark, Auto in a 232 px control that ends 6 px short of the panel's padding
    assert_eq!([150.0, 226.0, 302.0].map(|x| p.hit(x, 246.0)), [Some(APPEARANCE), Some(APPEARANCE + 1), Some(APPEARANCE + 2)]);
    assert_eq!(p.hit(140.0, 246.0), None);
    assert_eq!(p.nav(None, Dir::Down), Some(THEME));
    assert_eq!(p.nav(Some(GO_RESET), Dir::Down), Some(GO_RESET));
}

#[test]
fn a_page_change_resizes_the_panel_and_keeps_its_bottom_against_the_bar() {
    use crate::ui::panel::{Anchor, Popup};
    let mut g = gfx();
    let anchor = Anchor { side: Side::Bottom, button: (10, 846, 50, 886), bar: (0, 846, 1440, 900), screen: (1440, 900), origin: (0, 0) };
    let mut grab = |_x, _y, w: i32, h: i32| Some(vec![0xff10_1010u32; (w * h) as usize]);
    let mut p = Popup::new(&mut g, Box::new(panel(Page::Main, 0)), anchor, 0, &mut grab);
    let shown = p.frame(&mut g, 0);
    let (x, y, w, h) = p.rect();
    assert_eq!((w, h, y + h), (392, 700, 846 - 12)); // 12 above the bar, as the mockup's `bottom: var(--pb)`
    assert_eq!(x, 12);
    // a click on "Colors and transparency" (client coordinates: the room m around the box is in the window)
    p.button(x - shown.win.0 + 100, y - shown.win.1 + 301, Button::Left);
    p.frame(&mut g, 16);
    let (x2, y2, w2, h2) = p.rect();
    assert_eq!((x2, w2, h2), (12, 392, 532));
    assert_eq!(y2 + h2, 846 - 12);
    p.frame(&mut g, 400);
}

#[test]
fn every_page_has_its_own_ids() {
    let mut g = gfx();
    for page in [Page::Main, Page::Colors, Page::Templates, Page::Lang, Page::Bar, Page::Reset, Page::Adv, Page::Upd, Page::Rollback] {
        let mut p = panel(page, 2);
        p.open = Some(0);
        p.size(&mut g);
        let mut ids: Vec<i32> = p.items.iter().map(|it| it.id).filter(|&i| i != 0).collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "{page:?} reuses an id");
        // the colour chips own a range of their own: the opacity segments and the reset row must not fall into it
        for id in ids.iter().filter(|&&i| (CHIP..CHIP + 140).contains(&i)) {
            assert!(matches!(p.items.iter().find(|it| it.id == *id).map(|it| &it.k), Some(K::Chip { .. } | K::ChipReset(_))), "{page:?}: {id}");
        }
    }
}

#[test]
fn words_wrap_at_the_width() {
    let mut g = gfx();
    let mut m = |s: &str, f: Font| g.measure(s, f);
    let lines = wrap(&mut m, "Each release is checked against the WinRust key before it is installed", SMALL, 302.0);
    assert_eq!(lines.len(), 2);
    assert!(lines.iter().all(|l| m(l, SMALL) <= 302.5));
    assert_eq!(wrap(&mut m, "short", SMALL, 302.0), ["short"]);
    // a text with no spaces breaks between letters
    let cjk = "每个版本在安装之前都会与密钥核对每个版本在安装之前都会与密钥核对每个版本在安装之前都会与密钥核对";
    assert!(wrap(&mut m, cjk, SMALL, 200.0).len() >= 2);
}

#[test]
fn pages_parse_by_name() {
    assert_eq!(Page::parse("rollback"), Some(Page::Rollback));
    assert_eq!(Page::parse("nope"), None);
    assert_eq!(colorref(0x62a0ea), 0xea_a0_62);
}
