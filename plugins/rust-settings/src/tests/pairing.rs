//! The Bluetooth pairing dialog: what Windows asks, what the person answers, and what the window does with it.

use super::*;
use crate::{
    bt::{PairKind, PairOutcome, PairWhat},
    pair::{Fail, Left, Stage},
};

const ENTER: u32 = 0x0D;
const ESC: u32 = 0x1B;
const TAB: u32 = 0x09;

/// The nearby list of "bt-searching" has the Pixel 8 Pro ("px"): "Pair" is pressed on it.
fn start() -> (Settings, Rc<Demo>) {
    let (mut s, d) = win("bt-searching");
    press(&mut s, |l| matches!(&l.row, Row::Item(_, _, Cmd::BtPair(id)) if id == "px"), P_CTL);
    assert_eq!(d.log().last().map(String::as_str), Some("bt_pair px #1"));
    (s, d)
}

/// Windows says `what` about attempt `session`, and the window reads it as it does when the thread wakes it.
fn hear(s: &mut Settings, d: &Demo, session: u32, what: PairWhat) {
    d.say(session, what);
    s.message(app::MSG_PAIR, 0, 0, &mut Cx::default());
}

fn ask(kind: PairKind, pin: &str) -> PairWhat {
    PairWhat::Request { kind, pin: pin.into() }
}

fn end(outcome: PairOutcome, status: &str) -> PairWhat {
    PairWhat::Result { outcome, status: status.into() }
}

fn focused(id: Option<Id>) -> Cx {
    Cx { focus: id, ..Cx::default() }
}

fn key(s: &mut Settings, vk: u32, focus: Option<Id>) -> bool {
    s.key(vk, Mods::default(), &mut focused(focus))
}

fn calls(d: &Demo) -> Vec<String> {
    d.log().into_iter().filter(|l| l.starts_with("bt_pair")).collect()
}

fn stage(s: &Settings) -> Stage {
    s.pair.as_ref().map(|d| d.stage).expect("a pairing")
}

fn moved_focus_to(cx: &Cx, to: Id) -> bool {
    cx.reqs.iter().any(|r| matches!(r, Req::Focus(i) if *i == to))
}

#[test]
fn pressing_pair_asks_windows_and_shows_nothing_until_windows_asks() {
    let (s, _d) = start();
    assert_eq!(stage(&s), Stage::Starting);
    assert!(!s.pair_shown());
    let p = s.pair.as_ref().unwrap();
    assert_eq!((p.id.as_str(), p.name.as_str()), ("px", "Pixel 8 Pro"));
}

#[test]
fn a_code_to_compare_is_not_accepted_until_the_person_says_it_matches() {
    let (mut s, d) = start();
    hear(&mut s, &d, 1, ask(PairKind::ConfirmPinMatch, "482915"));
    assert_eq!(stage(&s), Stage::Compare);
    assert!(s.pair_shown());
    assert_eq!(calls(&d), vec!["bt_pair px #1"], "nothing was accepted by the request");
    // Enter with the focus nowhere does nothing
    assert!(key(&mut s, ENTER, None));
    assert_eq!(calls(&d), vec!["bt_pair px #1"]);
    click(&mut s, ID_PAIR_PRI);
    assert_eq!(calls(&d), vec!["bt_pair px #1", "bt_pair_accept #1"]);
    assert_eq!(stage(&s), Stage::Connecting);
    hear(&mut s, &d, 1, end(PairOutcome::Paired, "Paired"));
    assert_eq!(stage(&s), Stage::Connected);
    // "Connected" stays 1.5 s and the dialog closes by itself
    let t = anim::now_ms();
    let mut cx = Cx::default();
    s.tick(t + 1000, &mut cx);
    assert!(s.pair.as_ref().is_some_and(|d| d.leaving.is_none()));
    s.tick(t + 1600, &mut cx);
    assert_eq!(s.pair.as_ref().and_then(|d| d.left()), Some(Left::Connected));
    s.tick(t + 1600 + 200, &mut cx);
    assert!(s.pair.is_none());
    assert_eq!(s.pair_note, Some(("px".into(), Left::Connected)));
}

#[test]
fn enter_on_the_default_button_of_the_comparison_cancels() {
    let (mut s, d) = start();
    hear(&mut s, &d, 1, ask(PairKind::ConfirmPinMatch, "482915"));
    assert!(key(&mut s, ENTER, Some(ID_PAIR_SEC)));
    assert_eq!(calls(&d), vec!["bt_pair px #1", "bt_pair_cancel #1"]);
    assert_eq!(s.pair.as_ref().and_then(|d| d.left()), Some(Left::Cancelled));
    s.tick(anim::now_ms() + 400, &mut Cx::default());
    assert!(s.pair.is_none());
    assert_eq!(s.pair_note, Some(("px".into(), Left::Cancelled)), "the row says \"cancelled\" and offers Pair again");
}

#[test]
fn esc_and_the_cancel_button_accept_nothing() {
    for how in 0..2 {
        let (mut s, d) = start();
        hear(&mut s, &d, 1, ask(PairKind::ConfirmPinMatch, "111111"));
        if how == 0 {
            assert!(key(&mut s, ESC, None));
        } else {
            click(&mut s, ID_PAIR_SEC);
        }
        assert_eq!(calls(&d), vec!["bt_pair px #1", "bt_pair_cancel #1"], "{how}");
    }
}

#[test]
fn a_displayed_code_is_accepted_at_once_and_shown_while_the_person_types_it() {
    let (mut s, d) = start();
    hear(&mut s, &d, 1, ask(PairKind::DisplayPin, "123456"));
    assert_eq!(stage(&s), Stage::TypeOnDevice);
    assert_eq!(calls(&d), vec!["bt_pair px #1", "bt_pair_accept #1"]);
    assert!(s.pair_shown());
    // a stray Enter does nothing
    assert!(key(&mut s, ENTER, Some(ID_PAIR_DLG)));
    assert_eq!(calls(&d).len(), 2);
    assert_eq!(s.pair.as_ref().map(|d| d.code.as_str()), Some("123456"));
    hear(&mut s, &d, 1, end(PairOutcome::Paired, "Paired"));
    assert_eq!(stage(&s), Stage::Connected);
}

#[test]
fn a_request_without_a_code_is_accepted_without_a_dialog() {
    let (mut s, d) = start();
    hear(&mut s, &d, 1, ask(PairKind::ConfirmOnly, ""));
    assert_eq!(calls(&d), vec!["bt_pair px #1", "bt_pair_accept #1"]);
    assert!(!s.pair_shown(), "pressing Pair was the consent");
    assert_eq!(stage(&s), Stage::Connecting);
    hear(&mut s, &d, 1, end(PairOutcome::Declined, "ConnectionRejected"));
    assert!(s.pair_shown(), "a failure is explained");
    assert_eq!(stage(&s), Stage::Failed(Fail::Declined));
}

#[test]
fn a_pin_is_typed_into_the_dialog_and_handed_to_windows() {
    let (mut s, d) = start();
    hear(&mut s, &d, 1, ask(PairKind::ProvidePin, ""));
    assert_eq!(stage(&s), Stage::EnterPin);
    // Connect with nothing typed does nothing
    click(&mut s, ID_PAIR_PRI);
    assert_eq!(calls(&d), vec!["bt_pair px #1"]);
    s.text("12 34", &mut focused(Some(ID_PAIR_PIN)));
    assert_eq!(s.fields.pin.text, "1234", "a PIN has no spaces");
    s.text("56789012345678901234", &mut focused(Some(ID_PAIR_PIN)));
    assert_eq!(s.fields.pin.text.chars().count(), 16, "and at most 16 characters");
    s.fields.pin.set_text("0000");
    assert!(key(&mut s, ENTER, Some(ID_PAIR_PIN)));
    assert_eq!(calls(&d), vec!["bt_pair px #1", "bt_pair_accept #1 pin=0000"]);
    assert_eq!(stage(&s), Stage::Connecting);
}

#[test]
fn a_wrong_pin_keeps_the_dialog_and_the_next_try_is_a_new_attempt_that_answers_by_itself() {
    let (mut s, d) = start();
    hear(&mut s, &d, 1, ask(PairKind::ProvidePin, ""));
    s.fields.pin.set_text("0000");
    click(&mut s, ID_PAIR_PRI);
    hear(&mut s, &d, 1, end(PairOutcome::AuthFailed, "AuthenticationFailure"));
    assert_eq!(stage(&s), Stage::EnterPin);
    assert!(s.pair.as_ref().is_some_and(|d| d.wrong_pin), "the field says so");
    assert!(s.pair_shown());
    // typing takes the message away
    s.text("1", &mut focused(Some(ID_PAIR_PIN)));
    assert!(s.pair.as_ref().is_some_and(|d| !d.wrong_pin));
    s.fields.pin.set_text("1234");
    click(&mut s, ID_PAIR_PRI);
    assert_eq!(calls(&d).last().map(String::as_str), Some("bt_pair px #2"));
    // Windows asks for the PIN again: it is handed over
    hear(&mut s, &d, 2, ask(PairKind::ProvidePin, ""));
    assert_eq!(calls(&d).last().map(String::as_str), Some("bt_pair_accept #2 pin=1234"));
    // a late word of the first attempt changes nothing
    hear(&mut s, &d, 1, end(PairOutcome::Cancelled, "PairingCanceled"));
    assert_eq!(stage(&s), Stage::Connecting);
    hear(&mut s, &d, 2, end(PairOutcome::Paired, "Paired"));
    assert_eq!(stage(&s), Stage::Connected);
}

#[test]
fn the_ring_runs_out_and_the_request_is_let_go_unaccepted() {
    let (mut s, d) = start();
    hear(&mut s, &d, 1, ask(PairKind::ConfirmPinMatch, "482915"));
    let t = anim::now_ms();
    s.tick(t + 29_000, &mut Cx::default());
    assert_eq!(stage(&s), Stage::Compare);
    s.tick(t + 31_000, &mut Cx::default());
    assert_eq!(stage(&s), Stage::Failed(Fail::TimedOut));
    assert_eq!(calls(&d), vec!["bt_pair px #1", "bt_pair_cancel #1"]);
    assert_eq!(s.pair.as_ref().map(|d| d.status.as_str()), Some("AuthenticationTimeout"));
    // "Try again" is a new attempt
    click(&mut s, ID_PAIR_PRI);
    assert_eq!(calls(&d).last().map(String::as_str), Some("bt_pair px #2"));
}

#[test]
fn closing_the_window_in_the_middle_of_a_request_lets_it_go() {
    let (mut s, d) = start();
    hear(&mut s, &d, 1, ask(PairKind::ConfirmPinMatch, "482915"));
    assert!(s.close(&mut Cx::default()));
    assert_eq!(calls(&d), vec!["bt_pair px #1", "bt_pair_cancel #1"]);
    assert!(s.pair.is_none());
    // a word of that attempt that comes after is let go too, never accepted
    hear(&mut s, &d, 1, ask(PairKind::ConfirmPinMatch, "482915"));
    assert_eq!(calls(&d), vec!["bt_pair px #1", "bt_pair_cancel #1", "bt_pair_cancel #1"]);
    // and without a pairing nothing is cancelled when the window closes
    let (mut s, d) = win("bluetooth");
    assert!(s.close(&mut Cx::default()));
    assert!(calls(&d).is_empty());
}

#[test]
fn a_request_nobody_waits_for_is_let_go() {
    let (mut s, d) = win("bluetooth");
    hear(&mut s, &d, 7, ask(PairKind::ConfirmPinMatch, "482915"));
    assert_eq!(calls(&d), vec!["bt_pair_cancel #7"]);
    assert!(s.pair.is_none());
}

#[test]
fn the_dialog_is_modal_and_tab_stays_inside_it() {
    let (mut s, d) = start();
    hear(&mut s, &d, 1, ask(PairKind::ConfirmPinMatch, "482915"));
    // a click on the scrim or the sidebar does nothing
    click(&mut s, ID_PAIR_SCRIM);
    click(&mut s, ID_NAV);
    assert_eq!(s.page, BT_PAGE);
    assert_eq!(calls(&d), vec!["bt_pair px #1"]);
    // every key is the dialog's
    assert!(key(&mut s, 0x28, None));
    assert_eq!(s.page, BT_PAGE);
    // Tab goes round Cancel and Codes match
    let mut cx = focused(Some(ID_PAIR_SEC));
    s.key(TAB, Mods::default(), &mut cx);
    assert!(moved_focus_to(&cx, ID_PAIR_PRI));
    let mut cx = focused(Some(ID_PAIR_PRI));
    s.key(TAB, Mods::default(), &mut cx);
    assert!(moved_focus_to(&cx, ID_PAIR_SEC), "round to the first");
    let mut cx = focused(Some(ID_PAIR_SEC));
    s.key(TAB, Mods { shift: true, ..Mods::default() }, &mut cx);
    assert!(moved_focus_to(&cx, ID_PAIR_PRI), "and back round");
}

#[test]
fn the_focus_follows_the_stage() {
    for (what, to) in [(ask(PairKind::ConfirmPinMatch, "482915"), ID_PAIR_SEC), (ask(PairKind::ProvidePin, ""), ID_PAIR_PIN), (ask(PairKind::DisplayPin, "123456"), ID_PAIR_DLG)] {
        let (mut s, d) = start();
        let mut cx = Cx::default();
        d.say(1, what);
        s.message(app::MSG_PAIR, 0, 0, &mut cx);
        assert!(moved_focus_to(&cx, to), "{to}");
    }
}

#[test]
fn while_a_pairing_runs_nothing_else_starts() {
    let (mut s, d) = start();
    // another Pair button, and "Find devices"
    press(&mut s, |l| matches!(&l.row, Row::Item(_, _, Cmd::BtPair(_))), P_CTL);
    let scan = s.pg.groups.iter().position(|g| g.act.as_ref().is_some_and(|a| matches!(a.what, crate::GAct::Cmd(Cmd::BtScan)))).expect("the nearby group");
    click(&mut s, ID_GACT + scan as Id);
    assert_eq!(d.log().iter().filter(|l| l.starts_with("bt_pair ") || *l == "bt_scan").count(), 1, "{:?}", d.log());
}

#[test]
fn a_device_that_wants_a_password_is_left_to_windows_settings() {
    let (mut s, d) = start();
    hear(&mut s, &d, 1, end(PairOutcome::Unsupported, "RequiredHandlerNotRegistered"));
    s.tick(anim::now_ms() + 500, &mut Cx::default());
    assert_eq!(s.pair_note, Some(("px".into(), Left::Unsupported)));
    // its button now opens Windows' own settings
    press(&mut s, |l| matches!(&l.row, Row::Item(_, _, Cmd::BtPair(id)) if id == "px"), P_CTL);
    assert_eq!(d.log().last().map(String::as_str), Some("open_link ms-settings:bluetooth"));
}

#[test]
fn a_failure_is_closed_and_stays_on_the_row() {
    let (mut s, d) = start();
    hear(&mut s, &d, 1, ask(PairKind::ConfirmPinMatch, "482915"));
    click(&mut s, ID_PAIR_PRI);
    hear(&mut s, &d, 1, end(PairOutcome::Other, "HardwareFailure"));
    assert_eq!(stage(&s), Stage::Failed(Fail::Other));
    click(&mut s, ID_PAIR_SEC);
    s.tick(anim::now_ms() + 500, &mut Cx::default());
    assert!(s.pair.is_none());
    assert_eq!(s.pair_note, Some(("px".into(), Left::Failed(Fail::Other))));
    assert_eq!(calls(&d), vec!["bt_pair px #1", "bt_pair_accept #1"], "closing a failure cancels nothing");
}

#[test]
fn the_demo_states_are_the_stages_they_are_named_for() {
    let stage_of = |name: &str| win(name).0.pair.map(|d| d.stage);
    assert_eq!(stage_of("bt-pair-compare"), Some(Stage::Compare));
    assert_eq!(stage_of("bt-pair-display"), Some(Stage::TypeOnDevice));
    assert_eq!(stage_of("bt-pair-pin"), Some(Stage::EnterPin));
    assert_eq!(stage_of("bt-pair-pin-wrong"), Some(Stage::EnterPin));
    assert_eq!(stage_of("bt-pair-connecting"), Some(Stage::Connecting));
    assert_eq!(stage_of("bt-pair-connected"), Some(Stage::Connected));
    assert_eq!(stage_of("bt-pair-failed"), Some(Stage::Failed(Fail::Declined)));
    assert_eq!(stage_of("bt-pair-timeout"), Some(Stage::Failed(Fail::TimedOut)));
    assert_eq!(stage_of("bt-pair-other"), Some(Stage::Failed(Fail::Other)));
    assert!(win("bt-pairing").0.pair.is_some_and(|d| !d.shown), "the request without a code has no dialog");
    assert_eq!(win("bt-pair-cancelled").0.pair_note, Some(("px".into(), Left::Cancelled)));
}
