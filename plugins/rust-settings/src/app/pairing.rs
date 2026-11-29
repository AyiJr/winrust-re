//! The Bluetooth pairing dialog: started, fed by the pairing thread, answered by the person, let go.

use super::*;

impl Settings {
    /// The dialog is on screen: it takes the clicks and the keys.
    #[must_use]
    pub fn pair_shown(&self) -> bool {
        self.pair.as_ref().is_some_and(|d| d.visible(anim::now_ms()))
    }

    /// "Pair" on a device: asks Windows to pair it. The dialog comes once Windows asks the person something.
    pub(super) fn pair_start(&mut self, id: String, name: String, cx: &mut Cx) {
        if self.pair.is_some() {
            return;
        }
        self.pair_seq += 1;
        self.pair_note = None;
        self.fields.pin.set_text("");
        self.pair = Some(Dialog::new(&id, &name, self.pair_seq, anim::now_ms()));
        os().bt_pair(id, self.pair_seq, pair_notify());
        cx.invalidate();
    }

    /// The window goes away or the page is left in the middle of a pairing: the request that waits is let go.
    pub fn pair_abort(&mut self) {
        if let Some(d) = self.pair.take() {
            os().bt_pair_cancel(d.session);
        }
    }

    /// What the pairing thread said: Windows asks, or the pairing ended. What belongs to an attempt that was given up is not listened
    /// to, and a request that nobody waits for is let go unaccepted.
    pub(super) fn pair_read(&mut self, cx: &mut Cx) {
        let now = anim::now_ms();
        let o = os();
        for ev in o.bt_pair_poll() {
            let Some(d) = self.pair.as_mut().filter(|d| d.session == ev.session) else {
                if matches!(ev.what, bt::PairWhat::Request { .. }) {
                    o.bt_pair_cancel(ev.session);
                }
                continue;
            };
            let eff = match ev.what {
                bt::PairWhat::Request { kind, pin } => d.request(kind, &pin, now),
                bt::PairWhat::Result { outcome, status } => d.result(outcome, &status, now),
            };
            self.pair_do(eff, now, cx);
        }
        self.schedule(cx);
    }

    /// Does what the state machine asked, then lets the window follow (the focus, the closing).
    pub(super) fn pair_do(&mut self, eff: Eff, now: u64, cx: &mut Cx) {
        let o = os();
        if let Some(d) = self.pair.as_mut() {
            match eff {
                Eff::None => {}
                Eff::Accept(pin) => o.bt_pair_accept(d.session, pin),
                Eff::Cancel => o.bt_pair_cancel(d.session),
                Eff::Restart => {
                    self.pair_seq += 1;
                    d.session = self.pair_seq;
                    o.bt_pair(d.id.clone(), d.session, pair_notify());
                }
                Eff::Refresh => o.bt_refresh(ping()),
            }
        }
        self.pair_sync(now, cx);
    }

    /// The focus follows the stage; a dialog that has faded out is dropped, and what it leaves goes on the device's row.
    fn pair_sync(&mut self, now: u64, cx: &mut Cx) {
        let Some(d) = self.pair.as_ref() else { return };
        if d.over(now) {
            if let Some(d) = self.pair.take() {
                let left = d.left();
                let key = match left {
                    Some(Left::Connected) => format!("bt:{}", d.id),
                    _ => format!("near:{}", d.id),
                };
                if let Some(l) = left {
                    self.pair_note = Some((d.id, l));
                }
                // the focus goes back to the device's row (to its button, or after a success to the row it moved to)
                if let Some(flat) = self.flat_of(|l| l.key == key) {
                    let part = if key.starts_with("bt:") { P_BODY } else { P_CTL };
                    cx.focus(row_id(flat, part));
                }
                self.read_page();
            }
        } else if d.stage_no != self.pair_seen {
            self.pair_seen = d.stage_no;
            if d.visible(now) {
                let focus = match d.stage {
                    Stage::Compare => ID_PAIR_SEC,
                    Stage::EnterPin => ID_PAIR_PIN,
                    Stage::Failed(_) => ID_PAIR_PRI,
                    _ => ID_PAIR_DLG,
                };
                if d.stage == Stage::EnterPin && d.wrong_pin {
                    self.fields.pin.select_all(); // the refused PIN is replaced by typing
                }
                cx.focus(focus);
            }
        }
        cx.invalidate();
    }

    /// The items Tab walks through, in the order they are on the dialog.
    fn pair_ring(&self) -> Vec<Id> {
        let Some(d) = self.pair.as_ref() else { return Vec::new() };
        match d.stage {
            Stage::Compare | Stage::Failed(_) => vec![ID_PAIR_SEC, ID_PAIR_PRI],
            Stage::EnterPin if self.fields.pin.text.trim().is_empty() => vec![ID_PAIR_PIN, ID_PAIR_SEC],
            Stage::EnterPin => vec![ID_PAIR_PIN, ID_PAIR_SEC, ID_PAIR_PRI],
            Stage::Connected => vec![ID_PAIR_DLG],
            _ => vec![ID_PAIR_DLG, ID_PAIR_SEC],
        }
    }

    /// A click on the dialog: "Cancel"/"Close" or the main button. The scrim and the dialog itself do nothing.
    pub(super) fn pair_click(&mut self, id: Id, cx: &mut Cx) {
        let now = anim::now_ms();
        let eff = match (id, self.pair.as_mut()) {
            (ID_PAIR_SEC, Some(d)) => d.cancel(now),
            (ID_PAIR_PRI, Some(d)) => d.primary(&self.fields.pin.text, now),
            _ => return,
        };
        self.pair_do(eff, now, cx);
    }

    /// A key while the dialog is up (the dialog takes all of them).
    pub(super) fn pair_key(&mut self, vk: u32, m: Mods, cx: &mut Cx) -> bool {
        const TAB: u32 = 0x09;
        const ENTER: u32 = 0x0D;
        const ESC: u32 = 0x1B;
        const SPACE: u32 = 0x20;
        let now = anim::now_ms();
        let focus = cx.focus;
        let pin_focused = focus == Some(ID_PAIR_PIN);
        match vk {
            ESC => self.pair_click(ID_PAIR_SEC, cx),
            TAB => {
                let ring = self.pair_ring();
                let n = ring.len();
                if n > 0 {
                    let at = focus.and_then(|f| ring.iter().position(|&i| i == f));
                    let to = match (at, m.shift) {
                        (None, false) => 0,
                        (None, true) => n - 1,
                        (Some(i), false) => (i + 1) % n,
                        (Some(i), true) => (i + n - 1) % n,
                    };
                    cx.focus(ring[to]);
                }
            }
            ENTER if pin_focused => self.pair_click(ID_PAIR_PRI, cx),
            ENTER | SPACE if matches!(focus, Some(ID_PAIR_SEC | ID_PAIR_PRI)) => self.pair_click(focus.unwrap_or_default(), cx),
            _ if pin_focused => {
                if let Ev::Edited = field::key(&mut self.fields.pin, cx, vk, m, now)
                    && let Some(d) = self.pair.as_mut()
                {
                    d.wrong_pin = false;
                }
            }
            _ => {}
        }
        cx.invalidate();
        self.schedule(cx);
        true
    }
}
