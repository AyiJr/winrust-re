//! The state machine of the Bluetooth pairing dialog. It knows nothing of the window or of Windows: the window feeds it what Windows
//! asked (`request`), how the pairing ended (`result`), what the person pressed (`primary`, `cancel`) and the clock (`tick`), and it
//! answers with what the window must do (`Eff`). The one rule it keeps whatever the order of things: a code to compare is accepted
//! only by `primary` on the compare stage, that is by a person who was shown it.
use crate::bt::{PairKind, PairOutcome};

/// The ring of the dialog runs down in this time: Windows' usual pairing time-out.
pub const TIMEOUT_MS: u64 = 30_000;
/// A pairing that has been "connecting" this long is given up (Windows normally answers long before).
pub const CONNECT_LIMIT_MS: u64 = 60_000;
/// "Connected" stays this long, then the dialog closes by itself.
pub const SUCCESS_MS: u64 = 1500;
/// The dialog fades out in this time.
pub const LEAVE_MS: u64 = 160;
/// The longest PIN of Bluetooth Legacy Pairing.
pub const PIN_MAX: usize = 16;
/// The name Windows gives a time-out: shown in small print, and used for ours so that support has one thing to look for.
pub const TIMEOUT_STATUS: &str = "AuthenticationTimeout";

/// Why a pairing failed, as far as the person is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fail {
    /// The device (or Windows) refused.
    Declined,
    TimedOut,
    /// Anything else.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Asked for; Windows has not asked anything yet (no dialog: the row says "Connecting...").
    Starting,
    /// The code to compare with the device's.
    Compare,
    /// The code to type on the device's keyboard.
    TypeOnDevice,
    /// The PIN to type here.
    EnterPin,
    Connecting,
    Connected,
    Failed(Fail),
}

/// What stays on the device's row once the dialog is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    Cancelled,
    Failed(Fail),
    /// The device wants a password or an address: Windows' own settings pair it.
    Unsupported,
    Connected,
}

/// What the window has to do after a call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Eff {
    None,
    /// Accept the request that waits (with this PIN, when it was for one).
    Accept(Option<String>),
    /// Let the request go and cancel the pairing.
    Cancel,
    /// Start the pairing again, as a new attempt, for the same device.
    Restart,
    /// Read the device lists again.
    Refresh,
}

#[derive(Clone, Debug)]
pub struct Dialog {
    pub id: String,
    pub name: String,
    /// The number of the attempt: what the window gave the pairing thread.
    pub session: u32,
    pub stage: Stage,
    /// Counts the changes of `stage` (the window moves the focus when it changed).
    pub stage_no: u32,
    /// The code of `Compare` and `TypeOnDevice`.
    pub code: String,
    /// The name Windows gave to what went wrong.
    pub status: String,
    /// The last PIN was refused (the field says so until something is typed).
    pub wrong_pin: bool,
    /// When the stage began (the ring and the time-outs count from it).
    pub since: u64,
    /// The dialog has been on screen: a pairing that needs no answer shows none unless it fails.
    pub shown: bool,
    /// A request of Windows waits for our answer.
    awaiting: bool,
    /// The PIN went to Windows in this attempt.
    pin_given: bool,
    /// The PIN to hand over when Windows asks for one again (after a wrong one: the person pressed "Connect" again).
    auto_pin: Option<String>,
    /// When the dialog began to fade out, and what it leaves on the row.
    pub leaving: Option<(u64, Left)>,
}

impl Dialog {
    #[must_use]
    pub fn new(id: &str, name: &str, session: u32, now: u64) -> Self {
        Self { id: id.into(), name: name.into(), session, stage: Stage::Starting, stage_no: 0, code: String::new(), status: String::new(), wrong_pin: false, since: now, shown: false, awaiting: false, pin_given: false, auto_pin: None, leaving: None }
    }

    fn go(&mut self, stage: Stage, now: u64) {
        self.stage = stage;
        self.stage_no += 1;
        self.since = now;
    }

    fn leave(&mut self, left: Left, now: u64) {
        if self.leaving.is_none() {
            self.leaving = Some((now, left));
            self.awaiting = false;
        }
    }

    fn fail(&mut self, why: Fail, status: &str, now: u64) {
        self.status = status.to_string();
        self.shown = true;
        self.awaiting = false;
        self.go(Stage::Failed(why), now);
    }

    /// The dialog is on screen (also while it fades out).
    #[must_use]
    pub fn visible(&self, now: u64) -> bool {
        self.shown && !self.over(now)
    }

    /// The fade-out is done: the window drops the dialog.
    #[must_use]
    pub fn over(&self, now: u64) -> bool {
        self.leaving.is_some_and(|(t, _)| now >= t + LEAVE_MS)
    }

    /// What stays on the row, once it is over.
    #[must_use]
    pub fn left(&self) -> Option<Left> {
        self.leaving.map(|(_, l)| l)
    }

    /// Windows asks for something. A code to compare is held until `primary`; only a request that needs no answer is accepted here.
    pub fn request(&mut self, kind: PairKind, pin: &str, now: u64) -> Eff {
        if self.leaving.is_some() || matches!(self.stage, Stage::Failed(_) | Stage::Connected) {
            return Eff::Cancel; // nobody is asking any more
        }
        let code = pin.trim();
        match kind {
            PairKind::ConfirmOnly => {
                self.go(Stage::Connecting, now);
                Eff::Accept(None)
            }
            // a code to show that is empty cannot be compared or typed: better to stop than to ask for a blind "yes"
            PairKind::ConfirmPinMatch | PairKind::DisplayPin if code.is_empty() => {
                self.fail(Fail::Other, "InvalidCeremonyData", now);
                Eff::Cancel
            }
            PairKind::ConfirmPinMatch => {
                self.code = code.to_string();
                self.shown = true;
                self.awaiting = true;
                self.go(Stage::Compare, now);
                Eff::None
            }
            PairKind::DisplayPin => {
                self.code = code.to_string();
                self.shown = true;
                self.go(Stage::TypeOnDevice, now);
                Eff::Accept(None)
            }
            PairKind::ProvidePin => {
                if let Some(pin) = self.auto_pin.take() {
                    self.pin_given = true;
                    self.go(Stage::Connecting, now);
                    return Eff::Accept(Some(pin));
                }
                self.shown = true;
                self.awaiting = true;
                self.go(Stage::EnterPin, now);
                Eff::None
            }
            PairKind::Unsupported => {
                self.leave(Left::Unsupported, now);
                Eff::Cancel
            }
        }
    }

    /// The main button: "Codes match", "Connect" (with the PIN typed so far) or "Try again".
    pub fn primary(&mut self, pin: &str, now: u64) -> Eff {
        if self.leaving.is_some() {
            return Eff::None;
        }
        match self.stage {
            Stage::Compare if self.awaiting => {
                self.awaiting = false;
                self.go(Stage::Connecting, now);
                Eff::Accept(None)
            }
            Stage::EnterPin => {
                let pin = pin.trim();
                if pin.is_empty() {
                    return Eff::None;
                }
                self.wrong_pin = false;
                if self.awaiting {
                    self.awaiting = false;
                    self.pin_given = true;
                    self.go(Stage::Connecting, now);
                    Eff::Accept(Some(pin.to_string()))
                } else {
                    // the attempt that was refused is over: a new one asks again, and gets this PIN
                    self.auto_pin = Some(pin.to_string());
                    self.pin_given = false;
                    self.go(Stage::Connecting, now);
                    Eff::Restart
                }
            }
            Stage::Failed(_) => {
                self.status.clear();
                self.auto_pin = None;
                self.pin_given = false;
                self.go(Stage::Connecting, now);
                Eff::Restart
            }
            _ => Eff::None,
        }
    }

    /// "Cancel" / "Close", Esc, or the window closing.
    pub fn cancel(&mut self, now: u64) -> Eff {
        if self.leaving.is_some() {
            return Eff::None;
        }
        match self.stage {
            Stage::Failed(f) => {
                self.leave(Left::Failed(f), now);
                Eff::None
            }
            Stage::Connected => {
                self.leave(Left::Connected, now);
                Eff::None
            }
            _ => {
                self.leave(Left::Cancelled, now);
                Eff::Cancel
            }
        }
    }

    /// The pairing is over.
    pub fn result(&mut self, outcome: PairOutcome, status: &str, now: u64) -> Eff {
        if self.leaving.is_some() || matches!(self.stage, Stage::Failed(_) | Stage::Connected) {
            return Eff::None; // what we gave up on, or already know
        }
        self.awaiting = false;
        match outcome {
            PairOutcome::Paired => {
                self.go(Stage::Connected, now);
                // the row stays where it is until the dialog closes: then the lists are read again
                Eff::None
            }
            PairOutcome::AuthFailed if self.pin_given => {
                self.pin_given = false;
                self.wrong_pin = true;
                self.shown = true;
                self.go(Stage::EnterPin, now);
                Eff::None
            }
            PairOutcome::AuthFailed | PairOutcome::Declined => {
                self.fail(Fail::Declined, status, now);
                Eff::None
            }
            PairOutcome::TimedOut => {
                self.fail(Fail::TimedOut, status, now);
                Eff::None
            }
            PairOutcome::Other => {
                self.fail(Fail::Other, status, now);
                Eff::None
            }
            PairOutcome::Cancelled => {
                self.leave(Left::Cancelled, now);
                Eff::None
            }
            PairOutcome::Unsupported => {
                self.leave(Left::Unsupported, now);
                Eff::None
            }
        }
    }

    /// The clock: the ring ran out, "Connected" has been seen, or the fade-out is the last thing left.
    pub fn tick(&mut self, now: u64) -> Eff {
        if self.leaving.is_some() {
            return Eff::None;
        }
        let age = now.saturating_sub(self.since);
        match self.stage {
            Stage::Compare | Stage::TypeOnDevice if age >= TIMEOUT_MS => {
                self.fail(Fail::TimedOut, TIMEOUT_STATUS, now);
                Eff::Cancel
            }
            Stage::EnterPin if age >= TIMEOUT_MS => {
                // after a refused PIN no request waits any more, but the person has been at it as long
                let eff = if self.awaiting { Eff::Cancel } else { Eff::None };
                self.fail(Fail::TimedOut, TIMEOUT_STATUS, now);
                eff
            }
            Stage::Starting | Stage::Connecting if age >= CONNECT_LIMIT_MS => {
                self.fail(Fail::TimedOut, "Timeout", now);
                Eff::Cancel
            }
            Stage::Connected if age >= SUCCESS_MS => {
                self.leave(Left::Connected, now);
                Eff::Refresh
            }
            _ => Eff::None,
        }
    }

    /// When `tick` next has something to do (milliseconds on the clock of `now`).
    #[must_use]
    pub fn due(&self) -> Option<u64> {
        if let Some((t, _)) = self.leaving {
            return Some(t + LEAVE_MS);
        }
        match self.stage {
            Stage::Compare | Stage::TypeOnDevice | Stage::EnterPin => Some(self.since + TIMEOUT_MS),
            Stage::Starting | Stage::Connecting => Some(self.since + CONNECT_LIMIT_MS),
            Stage::Connected => Some(self.since + SUCCESS_MS),
            Stage::Failed(_) => None,
        }
    }

    /// The time left of the ring, 1 down to 0 (the stages that wait for a person); None where there is no ring.
    #[must_use]
    pub fn ring(&self, now: u64) -> Option<f32> {
        match self.stage {
            Stage::Compare | Stage::TypeOnDevice | Stage::EnterPin => Some(1.0 - (now.saturating_sub(self.since) as f32 / TIMEOUT_MS as f32).clamp(0.0, 1.0)),
            _ => None,
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    fn dlg() -> Dialog {
        Dialog::new("px", "Pixel 8 Pro", 1, 1000)
    }

    #[test]
    fn a_code_to_compare_is_held_until_the_person_says_it_matches() {
        let mut d = dlg();
        assert_eq!(d.request(PairKind::ConfirmPinMatch, "482915", 1100), Eff::None, "nothing is accepted by the request itself");
        assert_eq!((d.stage, d.code.as_str(), d.shown), (Stage::Compare, "482915", true));
        assert_eq!(d.tick(1200), Eff::None);
        assert_eq!(d.primary("", 1300), Eff::Accept(None));
        assert_eq!(d.stage, Stage::Connecting);
        assert_eq!(d.primary("", 1400), Eff::None, "a second press accepts nothing");
        assert_eq!(d.result(PairOutcome::Paired, "Paired", 2000), Eff::None);
        assert_eq!(d.stage, Stage::Connected);
        assert_eq!(d.tick(2000 + SUCCESS_MS - 1), Eff::None);
        assert_eq!(d.tick(2000 + SUCCESS_MS), Eff::Refresh);
        assert_eq!(d.left(), Some(Left::Connected));
        assert!(d.visible(2000 + SUCCESS_MS + LEAVE_MS - 1));
        assert!(d.over(2000 + SUCCESS_MS + LEAVE_MS));
    }

    #[test]
    fn cancelling_a_comparison_accepts_nothing() {
        let mut d = dlg();
        d.request(PairKind::ConfirmPinMatch, "482915", 1100);
        assert_eq!(d.cancel(1500), Eff::Cancel);
        assert_eq!(d.left(), Some(Left::Cancelled));
        assert_eq!(d.primary("", 1600), Eff::None, "a press during the fade-out does nothing");
        assert_eq!(d.cancel(1600), Eff::None);
        assert_eq!(d.result(PairOutcome::Cancelled, "RejectedByHandler", 1700), Eff::None);
        assert_eq!(d.left(), Some(Left::Cancelled), "the late answer of Windows changes nothing");
    }

    #[test]
    fn a_code_to_type_on_the_device_is_accepted_at_once_and_shown() {
        let mut d = dlg();
        assert_eq!(d.request(PairKind::DisplayPin, "123456", 1100), Eff::Accept(None));
        assert_eq!((d.stage, d.code.as_str(), d.shown), (Stage::TypeOnDevice, "123456", true));
        assert_eq!(d.primary("", 1200), Eff::None);
        assert_eq!(d.result(PairOutcome::Paired, "Paired", 5000), Eff::None);
        assert_eq!(d.stage, Stage::Connected);
    }

    #[test]
    fn a_request_without_a_code_needs_no_dialog_unless_it_fails() {
        let mut d = dlg();
        assert_eq!(d.request(PairKind::ConfirmOnly, "", 1100), Eff::Accept(None));
        assert_eq!(d.stage, Stage::Connecting);
        assert!(!d.visible(1200), "pressing Pair was the consent: there is nothing to ask");
        assert_eq!(d.left(), None);
        let mut f = dlg();
        f.request(PairKind::ConfirmOnly, "", 1100);
        assert_eq!(f.result(PairOutcome::Declined, "ConnectionRejected", 1500), Eff::None);
        assert_eq!(f.stage, Stage::Failed(Fail::Declined));
        assert!(f.visible(1500), "a failure is explained");
        assert_eq!(f.status, "ConnectionRejected");
    }

    #[test]
    fn a_comparison_or_a_display_without_a_code_stops_instead_of_asking_blind() {
        for kind in [PairKind::ConfirmPinMatch, PairKind::DisplayPin] {
            let mut d = dlg();
            assert_eq!(d.request(kind, "  ", 1100), Eff::Cancel);
            assert!(matches!(d.stage, Stage::Failed(Fail::Other)));
        }
    }

    #[test]
    fn a_pin_is_typed_and_handed_over() {
        let mut d = dlg();
        assert_eq!(d.request(PairKind::ProvidePin, "", 1100), Eff::None);
        assert_eq!(d.stage, Stage::EnterPin);
        assert_eq!(d.primary("", 1200), Eff::None, "an empty PIN is not sent");
        assert_eq!(d.primary("  ", 1200), Eff::None);
        assert_eq!(d.stage, Stage::EnterPin);
        assert_eq!(d.primary(" 0000 ", 1300), Eff::Accept(Some("0000".into())));
        assert_eq!(d.stage, Stage::Connecting);
    }

    #[test]
    fn a_wrong_pin_leaves_the_dialog_open_and_the_next_try_answers_the_new_request_by_itself() {
        let mut d = dlg();
        d.request(PairKind::ProvidePin, "", 1100);
        d.primary("0000", 1200);
        assert_eq!(d.result(PairOutcome::AuthFailed, "AuthenticationFailure", 1800), Eff::None);
        assert_eq!((d.stage, d.wrong_pin, d.leaving), (Stage::EnterPin, true, None));
        // the attempt is over: pressing Connect starts another, which will be handed the PIN when Windows asks
        assert_eq!(d.primary("1234", 2000), Eff::Restart);
        assert_eq!(d.stage, Stage::Connecting);
        assert!(!d.wrong_pin);
        assert_eq!(d.request(PairKind::ProvidePin, "", 2100), Eff::Accept(Some("1234".into())));
        assert_eq!(d.result(PairOutcome::Paired, "Paired", 2500), Eff::None);
        assert_eq!(d.stage, Stage::Connected);
    }

    #[test]
    fn a_refusal_without_a_pin_typed_is_a_refusal_not_a_wrong_pin() {
        let mut d = dlg();
        d.request(PairKind::ConfirmPinMatch, "482915", 1100);
        d.primary("", 1200);
        d.result(PairOutcome::AuthFailed, "AuthenticationFailure", 1300);
        assert_eq!(d.stage, Stage::Failed(Fail::Declined));
        assert_eq!(d.status, "AuthenticationFailure");
    }

    #[test]
    fn the_ring_runs_out_and_the_request_is_let_go() {
        for (kind, pin) in [(PairKind::ConfirmPinMatch, "482915"), (PairKind::DisplayPin, "123456"), (PairKind::ProvidePin, "")] {
            let mut d = dlg();
            d.request(kind, pin, 1000);
            assert_eq!(d.ring(1000), Some(1.0));
            assert!(d.ring(1000 + TIMEOUT_MS * 3 / 4 + 1).is_some_and(|r| r < 0.25), "the last quarter is amber");
            assert_eq!(d.due(), Some(1000 + TIMEOUT_MS));
            assert_eq!(d.tick(1000 + TIMEOUT_MS - 1), Eff::None);
            assert_eq!(d.tick(1000 + TIMEOUT_MS), Eff::Cancel, "{kind:?}");
            assert_eq!(d.stage, Stage::Failed(Fail::TimedOut));
            assert_eq!(d.status, TIMEOUT_STATUS);
            assert_eq!(d.due(), None);
            // what Windows says afterwards (it was cancelled) changes nothing
            assert_eq!(d.result(PairOutcome::Cancelled, "PairingCanceled", 1000 + TIMEOUT_MS + 5), Eff::None);
            assert_eq!(d.stage, Stage::Failed(Fail::TimedOut));
        }
    }

    #[test]
    fn windows_own_time_out_is_the_same_failure() {
        let mut d = dlg();
        d.request(PairKind::ConfirmPinMatch, "482915", 1000);
        d.primary("", 1100);
        assert_eq!(d.result(PairOutcome::TimedOut, "AuthenticationTimeout", 1200), Eff::None);
        assert_eq!(d.stage, Stage::Failed(Fail::TimedOut));
    }

    #[test]
    fn a_failure_is_closed_or_tried_again() {
        let mut d = dlg();
        d.request(PairKind::ConfirmOnly, "", 1000);
        d.result(PairOutcome::Other, "HardwareFailure", 1100);
        assert_eq!(d.stage, Stage::Failed(Fail::Other));
        assert_eq!(d.primary("", 1200), Eff::Restart);
        assert_eq!((d.stage, d.status.as_str()), (Stage::Connecting, ""));
        assert!(d.shown, "the dialog stays while it tries again");
        d.result(PairOutcome::Declined, "ConnectionRejected", 1300);
        assert_eq!(d.cancel(1400), Eff::None, "closing a failure cancels nothing: there is nothing running");
        assert_eq!(d.left(), Some(Left::Failed(Fail::Declined)));
    }

    #[test]
    fn closing_while_connecting_cancels_the_pairing_and_leaves_no_error() {
        let mut d = dlg();
        d.request(PairKind::DisplayPin, "123456", 1000);
        assert_eq!(d.cancel(1500), Eff::Cancel);
        assert_eq!(d.left(), Some(Left::Cancelled));
    }

    #[test]
    fn a_cancelled_result_closes_without_an_error() {
        let mut d = dlg();
        d.request(PairKind::ConfirmOnly, "", 1000);
        assert_eq!(d.result(PairOutcome::Cancelled, "PairingCanceled", 1100), Eff::None);
        assert_eq!(d.left(), Some(Left::Cancelled));
    }

    #[test]
    fn what_this_window_does_not_ask_for_is_left_to_windows() {
        let mut d = dlg();
        assert_eq!(d.request(PairKind::Unsupported, "", 1000), Eff::Cancel);
        assert_eq!(d.left(), Some(Left::Unsupported));
        let mut e = dlg();
        e.result(PairOutcome::Unsupported, "RequiredHandlerNotRegistered", 1000);
        assert_eq!(e.left(), Some(Left::Unsupported));
    }

    #[test]
    fn a_pairing_that_never_asks_is_given_up() {
        let mut d = dlg();
        assert_eq!(d.due(), Some(1000 + CONNECT_LIMIT_MS));
        assert_eq!(d.tick(1000 + CONNECT_LIMIT_MS), Eff::Cancel);
        assert_eq!(d.stage, Stage::Failed(Fail::TimedOut));
        assert!(d.visible(1000 + CONNECT_LIMIT_MS), "the failure is shown even though no dialog was");
    }

    #[test]
    fn a_request_that_comes_when_nobody_waits_is_let_go() {
        let mut d = dlg();
        d.request(PairKind::ConfirmOnly, "", 1000);
        d.result(PairOutcome::Paired, "Paired", 1100);
        assert_eq!(d.request(PairKind::ConfirmPinMatch, "111111", 1200), Eff::Cancel, "never accepted unseen");
        let mut c = dlg();
        c.cancel(1000);
        assert_eq!(c.request(PairKind::ConfirmPinMatch, "111111", 1100), Eff::Cancel);
    }

    #[test]
    fn the_window_closing_mid_request_cancels_it_from_every_stage() {
        for stage_setup in 0..4 {
            let mut d = dlg();
            match stage_setup {
                0 => {}
                1 => drop(d.request(PairKind::ConfirmPinMatch, "482915", 1000)),
                2 => drop(d.request(PairKind::ProvidePin, "", 1000)),
                _ => drop(d.request(PairKind::DisplayPin, "123456", 1000)),
            }
            assert_eq!(d.cancel(2000), Eff::Cancel, "stage {stage_setup}");
        }
    }

    #[test]
    fn the_stage_counter_moves_with_each_change() {
        let mut d = dlg();
        let a = d.stage_no;
        d.request(PairKind::ConfirmPinMatch, "482915", 1000);
        assert_ne!(d.stage_no, a);
    }
}
