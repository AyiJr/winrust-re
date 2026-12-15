//! The window: the disks with their maps and volumes at the left, the selected volume at the right (`DiskManagement.dc.html`). This
//! file holds what the window knows and does; `dialog` the dialogs, `input` answers the toolkit, `draw` paints, `map` lays out the
//! bars, `demo` makes the states of the design.
use std::path::PathBuf;

use winrust_ui::frame::{Cx, Id};
use winrust_ui::widgets::scroll_model::Scroll;

use crate::jobs::{Jobs, Msg};
use crate::layout::{Disk, Key, Kind, Layout, Part, Sel};
use crate::ops::{Fail, Op, Step};
use crate::rules::{self, Act, Why};
use crate::store::Saved;
use crate::{size, system, texts};

pub mod demo;
pub mod dialog;
mod draw;
mod draw_dlg;
mod input;
pub mod look;
pub mod map;
#[cfg(test)]
mod tests;

use dialog::{Dlg, DlgKind};

// the items of the window
pub const ID_ADM: Id = 10;
pub const ID_REFRESH: Id = 11;
/// The two scrolled areas (each takes its id and the next, for its bar).
pub const ID_LEFT: Id = 20;
pub const ID_RIGHT: Id = 30;
/// The aside's buttons: the main action, Extend, and the list (resize, letter, label, format, delete).
pub const ID_ACT: Id = 100;
pub const ID_EXT: Id = 101;
pub const ID_LIST: Id = 110;
pub const ID_SEG: Id = 1000;
pub const ID_ROW: Id = 2000;
pub const ID_NEW_IN_ROW: Id = 3000;
pub const ID_SVC: Id = 4000;

/// The bottom of the toast over the status bar (`.toast{bottom:44px}`).
pub const TOAST_BOTTOM: f32 = 44.0;
/// How long after the last device change the disks are read again.
pub const SETTLE_MS: u32 = 700;

/// The acts of the aside's list, in the design's order.
pub const LIST: [Act; 5] = [Act::Resize, Act::Letter, Act::Label, Act::Format, Act::Delete];

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Reading,
    Ready,
    Failed(String),
}

/// An operation that runs: what the aside's foot and the status bar say.
#[derive(Clone, Debug)]
pub struct Running {
    pub text: String,
    pub pct: u32,
    pub at: Key,
    pub op: Op,
}

pub struct View {
    pub layout: Layout,
    pub sel: Option<Key>,
    pub admin: bool,
    pub phase: Phase,
    pub dlg: Option<Dlg>,
    pub op: Option<Running>,
    /// A reading asked by the user is under way: the refresh icon turns and a toast says when it is done.
    pub refreshing: bool,
    /// The volume to select when the first layout comes (the one of last time).
    pub want: String,
    pub left: Scroll,
    pub right: Scroll,
    /// The threads; none in a render or a test.
    pub jobs: Option<Jobs>,
    /// Where the settings are kept; none in a render or a test.
    pub store: Option<PathBuf>,
    /// When the disks are to be read after the last device change (the clock of `now_ms`).
    pub settle_at: u64,
    /// What a render clicks before it takes the picture.
    pub clicks: Vec<Id>,
}

impl View {
    pub fn new() -> Self {
        Self { layout: Layout::default(), sel: None, admin: false, phase: Phase::Reading, dlg: None, op: None, refreshing: false, want: String::new(), left: Scroll::default(), right: Scroll::default(), jobs: None, store: None, settle_at: 0, clicks: Vec::new() }
    }

    /// The window on this PC: the volume of last time selected once the disks are read.
    pub fn live() -> Self {
        let store = crate::store::path();
        let mut v = Self::new();
        v.want = Saved::load(&store).volume;
        v.store = Some(store);
        v.admin = system::is_admin();
        v
    }

    pub fn selected(&self) -> Option<&Part> {
        self.sel.and_then(|k| self.layout.part(k))
    }

    pub fn disk_of(&self, k: Key) -> Option<&Disk> {
        self.layout.disk(k.disk)
    }

    pub fn busy(&self) -> bool {
        self.op.is_some()
    }

    pub fn select(&mut self, k: Key) {
        self.sel = Some(k);
        if let (Some(p), Some(path)) = (self.selected(), &self.store)
            && !p.guid.is_empty()
        {
            Saved { volume: p.guid.clone() }.save(path);
        }
    }

    /// The `i`-th partition of all disks, in the order they are drawn.
    pub fn nth(&self, i: usize) -> Option<Key> {
        self.layout.parts().nth(i).map(|p| p.key)
    }

    /// Reads the disks again; `asked` when the user asked (F5, the button), which says so when it is done.
    pub fn reload(&mut self, asked: bool) {
        if let Some(j) = &self.jobs {
            j.read();
            self.refreshing |= asked;
        }
    }

    /// May `act` be done to the selected partition? (The window greys out what may not; `ops::run` asks again before acting.)
    pub fn allowed(&self, act: Act) -> Result<(), Why> {
        let p = self.selected().ok_or(Why::Gone)?;
        let d = self.disk_of(p.key).ok_or(Why::Gone)?;
        rules::check(act, p, d, self.admin)
    }

    /// What the aside says under the volume: why it is locked, or that rights are missing.
    pub fn why(&self) -> Option<String> {
        let p = self.selected()?;
        let d = self.disk_of(p.key)?;
        let this_too = p.holds.this_program;
        if let Some(w) = rules::locked(p) {
            return Some(texts::why(w, this_too));
        }
        let w = if !self.admin {
            Why::NotAdmin
        } else if d.offline {
            Why::DiskOffline
        } else if d.read_only {
            Why::DiskReadOnly
        } else if p.is_volume() && p.letter.is_none() {
            Why::NoLetter
        } else {
            return None;
        };
        Some(texts::why(w, this_too))
    }

    /// The name of a partition as the panel and the dialogs write it: "Data (D:)".
    pub fn name(p: &Part) -> String {
        match p.kind {
            Kind::Volume => {
                let label = if p.label.trim().is_empty() { texts::volume() } else { p.label.trim() };
                match p.letter {
                    Some(l) => format!("{label} ({l}:)"),
                    None => label.to_owned(),
                }
            }
            k => texts::kind_name(k).to_owned(),
        }
    }

    /// Opens the dialog of `kind` on the selected partition, when the rules allow it.
    pub fn open_dialog(&mut self, kind: DlgKind, cx: &mut Cx) {
        if self.busy() {
            cx.toast_at(texts::wait_op(), None, TOAST_BOTTOM);
            return;
        }
        if self.allowed(kind.act()).is_err() {
            return;
        }
        let (Some(p), Some(d)) = (self.selected().cloned(), self.sel.and_then(|k| self.disk_of(k)).cloned()) else { return };
        let after = map::free_after(&d, p.key).unwrap_or(0);
        let dlg = Dlg::new(kind, p, d, after, self.layout.free_letters());
        if kind == DlgKind::Resize
            && let Some(j) = &self.jobs
        {
            j.bounds(dlg.part.key);
        }
        cx.focus(dlg.first_focus());
        self.dlg = Some(dlg);
    }

    /// The dialog's main button: the change goes to a worker thread with the disk as the dialog saw it.
    pub fn confirm(&mut self, cx: &mut Cx) {
        let Some(d) = &self.dlg else { return };
        if !d.ok_enabled() {
            return;
        }
        let Some(req) = d.request(self.admin) else { return };
        let name = Self::name(&d.part);
        let text = match &req.op {
            Op::Resize { size } if *size < d.part.size => texts::doing_shrink(&name),
            Op::Resize { .. } => texts::doing_extend(&name),
            Op::Delete => texts::doing_delete(&name),
            Op::Create { letter, .. } => texts::doing_create(*letter),
            Op::Letter { .. } => texts::doing_letter(&name),
            Op::Label { .. } => texts::doing_label(&name),
            Op::Format => texts::doing_format(&name),
        };
        self.op = Some(Running { text, pct: Step::Checking.percent(), at: req.at, op: req.op.clone() });
        self.dlg = None;
        cx.focus(ID_LEFT);
        if let Some(j) = &self.jobs {
            j.run(req);
        }
    }

    pub fn cancel_dialog(&mut self, cx: &mut Cx) {
        if self.dlg.take().is_some() {
            cx.focus(ID_LEFT);
        }
    }

    pub fn elevate(&mut self, cx: &mut Cx) {
        if self.jobs.is_some() && !self.busy() && system::relaunch_as_admin() {
            cx.close_window();
        }
    }

    pub fn open_volume(&mut self) {
        if let (Some(l), true) = (self.selected().and_then(|p| p.letter), self.jobs.is_some()) {
            system::open_in_explorer(l);
        }
    }

    /// What the threads found.
    pub fn take(&mut self, msgs: Vec<Msg>, cx: &mut Cx) {
        for m in msgs {
            self.apply(m, cx);
        }
    }

    pub fn apply(&mut self, m: Msg, cx: &mut Cx) {
        match m {
            Msg::Layout(Ok(l)) => {
                let keep = match self.selected() {
                    Some(p) => Some(Sel::of(p)),
                    None if !self.want.is_empty() => Some(Sel { key: Key::default(), guid: std::mem::take(&mut self.want) }),
                    None => self.sel.map(|key| Sel { key, guid: String::new() }),
                };
                self.layout = l;
                self.sel = keep.and_then(|s| self.layout.find(&s)).or_else(|| self.layout.find(&Sel::default()));
                self.phase = Phase::Ready;
                if std::mem::take(&mut self.refreshing) {
                    cx.toast_at(texts::refreshed(), None, TOAST_BOTTOM);
                }
            }
            Msg::Layout(Err(e)) => {
                self.refreshing = false;
                if self.phase == Phase::Ready {
                    cx.toast_at(texts::read_failed(&e), None, TOAST_BOTTOM);
                } else {
                    self.phase = Phase::Failed(e);
                }
            }
            Msg::Bounds { at, r } => {
                if let Some(d) = self.dlg.as_mut().filter(|d| d.part.key == at && d.kind == DlgKind::Resize) {
                    d.set_bounds(r);
                }
            }
            Msg::Step(s) => {
                if let Some(op) = self.op.as_mut() {
                    op.pct = op.pct.max(s.percent());
                    if s == Step::Formatting
                        && let Op::Create { letter, .. } = op.op
                    {
                        op.text = texts::doing_format(&format!("{letter}:"));
                    }
                }
            }
            Msg::Done(r) => self.finished(r, cx),
        }
    }

    fn finished(&mut self, r: Result<(), Fail>, cx: &mut Cx) {
        let Some(op) = self.op.take() else { return };
        let say = match &r {
            Ok(()) => match &op.op {
                Op::Resize { .. } => texts::done_resize().to_owned(),
                Op::Delete => texts::done_delete().to_owned(),
                Op::Create { letter, .. } | Op::Letter { to: letter } => {
                    // the new volume, or the volume under its new letter, is selected once the disks are read
                    self.want = String::new();
                    if let Op::Create { .. } = op.op {
                        self.sel = Some(op.at);
                    }
                    if let Op::Letter { .. } = op.op { texts::done_letter(*letter) } else { texts::done_create().to_owned() }
                }
                Op::Label { .. } => texts::done_label().to_owned(),
                Op::Format => texts::done_format().to_owned(),
            },
            Err(f) => texts::failed(f),
        };
        if !say.is_empty() {
            cx.toast_at(say, None, TOAST_BOTTOM);
        }
        self.reload(false);
    }

    /// The status bar: what runs, or the disks, volumes and unallocated space.
    pub fn status_text(&self) -> String {
        if let Some(op) = &self.op {
            return format!("{}…", op.text);
        }
        match &self.phase {
            Phase::Reading => texts::reading().to_owned(),
            Phase::Failed(e) => texts::read_failed(e),
            Phase::Ready => {
                let vols = self.layout.parts().filter(|p| p.is_volume()).count();
                let free: u64 = self.layout.parts().filter(|p| p.kind == Kind::Free).map(|p| p.size).sum();
                let mut s = format!("{} · {}", texts::disks_count(self.layout.disks.len()), texts::volumes_count(vols));
                if free > 0 {
                    s += &format!(" · {}", texts::unallocated_total(&size::text(free)));
                }
                s
            }
        }
    }
}
