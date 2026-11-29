//! The model (the old tests that still apply).

use super::*;

#[test]
fn the_default_source_under_test_is_the_demo_one() {
    assert_eq!(os().computer_name(), "ALEX-PC");
    assert_eq!(os().display_layout().len(), 2);
}

#[test]
fn toggle_state_follows_value_and_default() {
    assert!(is_on(Some(0), 0, 1)); // dark theme: value 0 is "on"
    assert!(!is_on(Some(1), 0, 1));
    assert!(!is_on(None, 0, 1)); // no value: light theme
    assert!(!is_on(None, 1, 0)); // accent on title bars is off by default
}

#[test]
fn every_page_has_its_keys_and_its_title() {
    assert_eq!(pages().len(), PAGE_KEYS.len());
    assert_eq!(page_for("ms-settings:network-status"), 3);
    assert!(pages().iter().all(|p| !p.title.is_empty()));
}

#[test]
fn the_arrangement_picture_maps_both_ways_and_keeps_displays_inside() {
    let mons = [display::Mon { x: 0, y: 0, w: 1920, h: 1080, primary: true }, display::Mon { x: 1920, y: 0, w: 1280, h: 1024, primary: false }];
    let bx = Box4 { left: 100, top: 20, right: 500, bottom: 180 };
    let m = arr_map(&mons, bx);
    let (x0, y0) = m.dev(0, 0);
    let (x1, y1) = m.dev(3200, 1080);
    assert!(x0 >= bx.left && y0 >= bx.top && x1 <= bx.right && y1 <= bx.bottom);
    let (bx2, by2) = m.dev(1920, 500);
    assert!((m.desk(bx2, by2).0 - 1920).abs() <= 8 && (m.desk(bx2, by2).1 - 500).abs() <= 8); // round trip within a few pixels
}

#[test]
fn slider_maps_position_to_whole_percent() {
    assert_eq!(slider_value(100, 100, 300), 0.0);
    assert_eq!(slider_value(200, 100, 300), 0.5);
    assert_eq!(slider_value(900, 100, 300), 1.0); // dragged past the end
    assert_eq!(slider_value(-5, 100, 300), 0.0);
}

#[test]
fn names_and_pages() {
    assert_eq!(os_name("Windows 10 Pro", 26100), "Windows 11 Pro");
    assert_eq!(os_name("Windows 10 Pro", 19045), "Windows 10 Pro");
    assert_eq!(gb(16 << 30), "16.0 GB");
    assert_eq!((page_for("ms-settings:about"), page_for("more"), page_for("ms-settings:display"), page_for("")), (ABOUT_PAGE, 0, 0, 0));
    assert_eq!((page_for("ms-settings:notifications"), page_for("ms-settings:privacy-microphone"), page_for("ms-settings:keyboard"), page_for("ms-settings:dateandtime")), (NOTIFY_PAGE, PRIVACY_PAGE, KEYBOARD_PAGE, TIME_PAGE));
    assert_eq!((page_for("ms-settings:sound"), page_for("ms-settings:personalization-colors")), (1, PERSONAL_PAGE));
    assert_eq!((page_for("bluetooth"), page_for("apps"), page_for("update"), page_for("network")), (BT_PAGE, APPS_PAGE, WU_PAGE, NET_PAGE));
    assert_eq!((page_for("ms-settings:powersleep"), page_for("ms-settings:storagesense")), (2, 2));
}

#[test]
fn the_network_card_says_how_the_pc_is_connected_or_what_to_do() {
    // the demo's adapters: [0] Wi-Fi, [1] Ethernet
    let set = |wifi_up: bool, cable_up: bool| {
        let mut a = os().net_adapters();
        (a[0].up, a[0].internet) = (wifi_up, wifi_up.then_some(true));
        (a[1].up, a[1].internet) = (cable_up, cable_up.then_some(true));
        a
    };
    let h = network_hero(&set(true, true), Some((true, true)), None, Some(false));
    assert_eq!(h.tone, Tone::Good);
    assert!(h.title.contains("Ethernet") || h.title.contains("Ethernet"), "the cable wins over Wi-Fi");
    assert!(h.act.is_none());
    let h = network_hero(&set(false, false), Some((false, true)), None, Some(false));
    assert_eq!((h.tone, h.act.map(|a| a.1)), (Tone::Bad, Some(Op::Radio)), "Wi-Fi is off: the card offers to turn it on");
    let h = network_hero(&set(false, false), Some((false, true)), None, Some(true));
    assert_eq!(h.act.map(|a| a.1), Some(Op::Air), "airplane mode: the card offers to turn that off");
    let h = network_hero(&set(false, false)[1..], None, None, Some(false));
    assert!(h.act.is_none(), "no Wi-Fi adapter: nothing to turn on");
}

#[test]
fn the_battery_card_words() {
    let on = |pct, ac, charging, left| os::Battery { pct, ac, charging, left };
    let (label, sub, low) = draw::battery_words(&on(14, false, false, Some(38 * 60)));
    assert_eq!(label, "14%");
    assert!(low && sub.contains("38"), "{sub}");
    let (_, sub, low) = draw::battery_words(&on(64, false, false, Some(4 * 3600 + 20 * 60)));
    assert!(!low && sub.contains('4') && sub.contains("20"), "{sub}");
    let (_, _, low) = draw::battery_words(&on(14, true, true, None));
    assert!(!low, "plugged in is never low");
}
