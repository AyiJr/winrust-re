//! The dialogs of the design: resize (a slider between the bounds Windows answered), delete and format (the letter typed to confirm a
//! delete), a new letter, a label, a new volume. What they hold, when their button may be pressed, and the change they ask for. A
//! dialog keeps the disk as it saw it: `ops::run` refuses if the disk is not so any more.
use winrust_ui::frame::Id;
use winrust_ui::widgets::field_model::TextField;

use crate::layout::{Disk, Part};
use crate::ops::{Fs, Op, Request};
use crate::rules::{self, Act};
use crate::size::{self, GIB, MIB};
use crate::texts;

use super::View;

pub const ID_D_SCRIM: Id = 500;
pub const ID_D_CANCEL: Id = 501;
pub const ID_D_OK: Id = 502;
pub const ID_D_SLIDER: Id = 503;
pub const ID_D_SIZE: Id = 504;
pub const ID_D_MIN: Id = 505;
pub const ID_D_MAX: Id = 506;
pub const ID_D_CONFIRM: Id = 507;
pub const ID_D_TEXT: Id = 508;
pub const ID_D_FS: Id = 510;
pub const ID_D_LETTER: Id = 520;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DlgKind {
    Resize,
    Delete,
    Letter,
    Label,
    Format,
    New,
}

impl DlgKind {
    pub fn act(self) -> Act {
        match self {
            DlgKind::Resize => Act::Resize,
            DlgKind::Delete => Act::Delete,
            DlgKind::Letter => Act::Letter,
            DlgKind::Label => Act::Label,
            DlgKind::Format => Act::Format,
            DlgKind::New => Act::Create,
        }
    }
}

pub struct Dlg {
    pub kind: DlgKind,
    /// The partition (or unallocated space) as the dialog opened on it.
    pub part: Part,
    pub seen: Disk,
    /// Unallocated space right after the volume.
    pub after: u64,
    /// The sizes allowed: Windows' answer for a resize (none until it comes), the space itself for a new volume.
    pub bounds: Option<Result<(u64, u64), String>>,
    /// The slider, in whole GB, and where it started.
    pub gb: u64,
    pub start_gb: u64,
    pub size: TextField,
    pub confirm: TextField,
    /// A label (the label dialog, a new volume).
    pub text: TextField,
    pub letters: Vec<char>,
    pub letter: Option<char>,
    pub fs: Fs,
    /// Where the slider's track was drawn (x, width), for a drag.
    pub track: (f32, f32),
}

fn field(s: &str) -> TextField {
    let mut t = TextField::new();
    t.set_text(s);
    t
}

impl Dlg {
    pub fn new(kind: DlgKind, part: Part, seen: Disk, after: u64, letters: Vec<char>) -> Self {
        let gb = ((part.size as f64) / GIB as f64).round() as u64;
        let mut d = Self {
            kind,
            seen,
            after,
            bounds: None,
            gb,
            start_gb: gb,
            size: field(&gb.to_string()),
            confirm: TextField::new(),
            text: field(if kind == DlgKind::Label { part.label.as_str() } else { "" }),
            letter: None,
            fs: Fs::Ntfs,
            track: (0.0, 0.0),
            letters,
            part,
        };
        if kind == DlgKind::New {
            d.letter = d.letters.first().copied();
            d.set_bounds(Ok((MIB, d.part.size)));
            d.start_gb = u64::MAX;
            d.set_gb(size::gb_range(MIB, d.part.size).1);
        }
        d
    }

    pub fn set_bounds(&mut self, r: Result<(u64, u64), String>) {
        self.bounds = Some(r);
        let g = self.gb;
        if let Some((lo, hi)) = self.gb_range() {
            self.set_gb(g.clamp(lo, hi));
        }
    }

    pub fn range(&self) -> Option<(u64, u64)> {
        self.bounds.as_ref().and_then(|b| b.as_ref().ok()).copied()
    }

    pub fn gb_range(&self) -> Option<(u64, u64)> {
        self.range().map(|(a, b)| size::gb_range(a, b))
    }

    pub fn set_gb(&mut self, gb: u64) {
        let gb = self.gb_range().map_or(gb, |(lo, hi)| gb.clamp(lo, hi));
        self.gb = gb;
        self.size.set_text(&gb.to_string());
    }

    /// The slider pressed or dragged at `x`.
    pub fn slide_to(&mut self, x: f32) {
        let (Some((lo, hi)), (tx, tw)) = (self.gb_range(), self.track) else { return };
        if tw > 0.0 {
            let t = ((x - tx) / tw).clamp(0.0, 1.0);
            self.set_gb(lo + ((hi - lo) as f32 * t).round() as u64);
        }
    }

    /// The size field as typed, held to the slider's ends.
    pub fn gb_now(&self) -> u64 {
        let digits: String = self.size.text.chars().filter(char::is_ascii_digit).take(9).collect();
        let g = digits.parse().unwrap_or(self.gb);
        self.gb_range().map_or(g, |(lo, hi)| g.clamp(lo, hi))
    }

    /// The size asked for in bytes: the partition's own while the slider stands where it started.
    pub fn bytes(&self) -> Option<u64> {
        let (lo, hi) = self.range()?;
        let g = self.gb_now();
        Some(if g == self.start_gb { self.part.size } else { size::bytes_for(g, lo, hi) })
    }

    pub fn ok_enabled(&self) -> bool {
        match self.kind {
            DlgKind::Resize => self.bytes().is_some_and(|b| b != self.part.size) && rules::typed_ok(&self.confirm.text, &self.part),
            DlgKind::Delete => rules::typed_ok(&self.confirm.text, &self.part),
            DlgKind::Letter => self.letter.is_some(),
            DlgKind::Label => rules::check_label(&self.text.text).is_ok(),
            DlgKind::Format => true,
            DlgKind::New => self.letter.is_some() && self.bytes().is_some() && rules::check_label(&self.text.text).is_ok(),
        }
    }

    /// The change the dialog asks for.
    pub fn request(&self, admin: bool) -> Option<Request> {
        let op = match self.kind {
            DlgKind::Resize => Op::Resize { size: self.bytes()? },
            DlgKind::Delete => Op::Delete,
            DlgKind::Letter => Op::Letter { to: self.letter? },
            DlgKind::Label => Op::Label { text: self.text.text.trim().to_owned() },
            DlgKind::Format => Op::Format,
            DlgKind::New => Op::Create { size: self.bytes()?, letter: self.letter?, fs: self.fs, label: self.text.text.trim().to_owned() },
        };
        Some(Request { at: self.part.key, op, seen: self.seen.clone(), typed: self.confirm.text.clone(), admin })
    }

    pub fn first_focus(&self) -> Id {
        match self.kind {
            DlgKind::Resize => ID_D_SLIDER,
            DlgKind::Delete => ID_D_CONFIRM,
            DlgKind::Label | DlgKind::New => ID_D_TEXT,
            DlgKind::Letter => ID_D_LETTER,
            DlgKind::Format => ID_D_CANCEL,
        }
    }

    /// The width of the dialog (`dlg.w`).
    pub fn width(&self) -> f32 {
        if matches!(self.kind, DlgKind::Resize | DlgKind::New) { 480.0 } else { 440.0 }
    }

    pub fn title(&self) -> String {
        let name = View::name(&self.part);
        match self.kind {
            DlgKind::Resize => texts::resize_title(&name),
            DlgKind::Delete => texts::delete_title(&name),
            DlgKind::Letter => texts::letter_title(&name),
            DlgKind::Label => texts::label_title(self.part.letter.unwrap_or('?')),
            DlgKind::Format => texts::format_title(&name),
            DlgKind::New => texts::new_title().to_owned(),
        }
    }

    pub fn text(&self) -> String {
        let used = size::text(self.part.used.unwrap_or(0));
        match self.kind {
            DlgKind::Resize => texts::resize_text().to_owned(),
            DlgKind::Delete => texts::delete_text(&used),
            DlgKind::Letter => texts::letter_text(self.part.letter),
            DlgKind::Label => String::new(),
            DlgKind::Format => texts::format_text(&used),
            DlgKind::New => texts::new_text(self.part.key.disk, &size::text(self.part.size)),
        }
    }

    pub fn ok_label(&self) -> String {
        match self.kind {
            DlgKind::Resize => match self.bytes() {
                Some(b) if b < self.part.size => texts::shrink_by(&size::text(self.part.size - b)),
                Some(b) if b > self.part.size => texts::extend_by(&size::text(b - self.part.size)),
                _ => texts::act_resize().to_owned(),
            },
            DlgKind::Delete => texts::act_delete().to_owned(),
            DlgKind::Letter => self.letter.map_or_else(|| texts::act_letter().to_owned(), texts::change_to),
            DlgKind::Label => texts::save().to_owned(),
            DlgKind::Format => texts::open_windows_dialog().to_owned(),
            DlgKind::New => texts::create_volume(self.letter.unwrap_or('?')),
        }
    }

    /// The main button is red: what it does cannot be undone.
    pub fn danger(&self) -> bool {
        self.kind == DlgKind::Delete
    }

    /// The main button is the quiet one (it only opens Windows' dialog).
    pub fn quiet(&self) -> bool {
        self.kind == DlgKind::Format
    }
}
