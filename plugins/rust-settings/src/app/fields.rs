//! The text fields of the lines that unfold: which field a part of a line is, what Enter in one does, and the pointer
//! pressed or dragged in a field or on a slider.

use super::*;

/// The text fields of the lines that unfold.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fid {
    User,
    Pass,
    Ssid,
    Pass2,
    Proxy,
    Pac,
    /// The Keyboard page's "Try it" field (nothing is done with what is typed).
    Try,
    /// The About page's new computer name.
    Pc,
    /// The PIN of the Bluetooth pairing dialog.
    Pin,
    /// The Search page's name to leave out of search.
    Excl,
}

pub struct Fields {
    pub user: TextField,
    pub pass: TextField,
    pub ssid: TextField,
    pub pass2: TextField,
    pub proxy: TextField,
    pub pac: TextField,
    pub tryit: TextField,
    pub pc: TextField,
    pub pin: TextField,
    pub excl: TextField,
}

impl Fields {
    pub(super) fn new() -> Self {
        Self { user: TextField::new(), pass: TextField::password(), ssid: TextField::new(), pass2: TextField::password(), proxy: TextField::new(), pac: TextField::new(), tryit: TextField::new(), pc: TextField::new(), pin: TextField::new(), excl: TextField::new() }
    }

    pub fn get(&mut self, f: Fid) -> &mut TextField {
        match f {
            Fid::User => &mut self.user,
            Fid::Pass => &mut self.pass,
            Fid::Ssid => &mut self.ssid,
            Fid::Pass2 => &mut self.pass2,
            Fid::Proxy => &mut self.proxy,
            Fid::Pac => &mut self.pac,
            Fid::Try => &mut self.tryit,
            Fid::Pc => &mut self.pc,
            Fid::Pin => &mut self.pin,
            Fid::Excl => &mut self.excl,
        }
    }

    /// The Wi-Fi fields are emptied and the passwords wiped (they have gone into a profile, or nowhere).
    pub fn wipe_wifi(&mut self) {
        for f in [&mut self.pass, &mut self.pass2] {
            // SAFETY: zero bytes are valid UTF-8; the string is dropped right after.
            unsafe { f.text.as_bytes_mut().fill(0) };
            *f = TextField::password();
        }
        self.user = TextField::new();
        self.ssid = TextField::new();
    }
}

impl Settings {
    pub(super) fn focus_field(&self, focus: Option<Id>) -> Option<Fid> {
        let id = focus?;
        if id == ID_PAIR_PIN {
            return Some(Fid::Pin);
        }
        if !(ID_ROW..ID_HIT).contains(&id) {
            return None;
        }
        let part = (id - ID_ROW) % 32;
        if !(P_FIELD..P_FIELD + 8).contains(&part) {
            return None;
        }
        self.field_of_part(((id - ID_ROW) / 32) as usize, (part - P_FIELD) as usize)
    }

    /// Which field the k-th field of a line is.
    #[must_use]
    pub fn field_of_part(&self, flat: usize, k: usize) -> Option<Fid> {
        self.fields_of(flat).get(k).copied()
    }

    /// The fields a line shows when it is unfolded, in order.
    #[must_use]
    pub fn fields_of(&self, flat: usize) -> Vec<Fid> {
        let Some(l) = self.line(flat) else { return Vec::new() };
        match &l.row {
            Row::Wifi(n, _) if self.open.as_deref() == Some(l.key.as_str()) && !n.connected && n.profile.is_none() => {
                if n.sec.is_some_and(|s| s.needs_key()) {
                    vec![Fid::Pass]
                } else if n.sec.is_none() && n.eap.is_some() {
                    vec![Fid::User, Fid::Pass]
                } else {
                    Vec::new()
                }
            }
            Row::Cycle(_, _, Op::Hidden) if self.open.as_deref() == Some(l.key.as_str()) => vec![Fid::Ssid, Fid::Pass2],
            Row::Cycle(_, _, Op::Proxy) => vec![Fid::Proxy],
            Row::Cycle(_, _, Op::Pac) => vec![Fid::Pac],
            Row::Cycle(_, _, Op::Try) => vec![Fid::Try],
            Row::Cycle(_, _, Op::ExName) => vec![Fid::Excl],
            Row::Item(_, _, Cmd::Rename) if self.open.as_deref() == Some(l.key.as_str()) => vec![Fid::Pc],
            _ => Vec::new(),
        }
    }

    pub(super) fn submit_field(&mut self, fid: Fid, cx: &mut Cx) {
        match fid {
            Fid::Proxy => self.commit_proxy(false, cx),
            Fid::Pac => self.commit_proxy(true, cx),
            Fid::Ssid | Fid::Pass2 => self.connect_hidden(cx),
            Fid::Try | Fid::Pin => {}
            Fid::Pc => self.save_rename(cx),
            Fid::Excl => self.excl_add_typed(cx),
            Fid::User | Fid::Pass => {
                let n = self.open.as_deref().and_then(|k| self.pg.groups.iter().flat_map(|g| &g.rows).find(|l| l.key == k)).and_then(|l| if let Row::Wifi(n, _) = &l.row { Some(clone_net(n)) } else { None });
                if let Some(n) = n {
                    self.wifi_connect(&n, cx);
                }
            }
        }
    }

    pub(super) fn down_line(&mut self, flat: usize, part: Id, x: f32, cx: &mut Cx) {
        let now = anim::now_ms();
        if (P_FIELD..P_FIELD + 8).contains(&part) {
            if let Some(fid) = self.field_of_part(flat, (part - P_FIELD) as usize) {
                self.fields.get(fid).mouse_down(x, cx.mods.shift, now);
            }
        } else if part == P_CTL {
            self.drag_slider(flat, x, cx);
        }
    }

    pub(super) fn drag_slider(&mut self, flat: usize, x: f32, cx: &mut Cx) {
        let Some((l, r)) = self.slider_track(flat) else { return };
        self.set_slider(flat, x, l + 9.0, r - 9.0, cx);
    }

    pub(super) fn drag_field(&mut self, flat: usize, part: Id, x: f32, now: u64) {
        if (P_FIELD..P_FIELD + 8).contains(&part)
            && let Some(fid) = self.field_of_part(flat, (part - P_FIELD) as usize)
        {
            self.fields.get(fid).mouse_drag(x, now);
        }
    }

    /// The track of the slider of a line in the last frame (x0, x1), if it has one.
    fn slider_track(&self, flat: usize) -> Option<(f32, f32)> {
        self.tracks.iter().find(|t| t.0 == flat).map(|t| (t.1, t.2))
    }
}
