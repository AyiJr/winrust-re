//! Every change to a disk goes through [`Storage`], one method per thing Windows is asked to do, and through [`run`], which first
//! reads the layout again, refuses if the disk is not as it was when the dialog opened, asks the rules again on what it read, and
//! only then acts. The real `Storage` is `wmi::Wmi`; the tests run every path on a fake, so no test touches a disk.
use crate::layout::{Disk, Key, Layout, same_disk};
use crate::rules::{self, Act, Why};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fs {
    Ntfs,
    ExFat,
    Fat32,
}

impl Fs {
    pub const ALL: [Fs; 3] = [Fs::Ntfs, Fs::ExFat, Fs::Fat32];

    pub fn name(self) -> &'static str {
        match self {
            Fs::Ntfs => "NTFS",
            Fs::ExFat => "exFAT",
            Fs::Fat32 => "FAT32",
        }
    }
}

/// What Windows is asked to do. An `Err` is the system's own message.
pub trait Storage {
    fn layout(&mut self) -> Result<Layout, String>;
    /// The smallest and largest size the partition can take (`MSFT_Partition.GetSupportedSize`).
    fn supported_size(&mut self, at: Key) -> Result<(u64, u64), String>;
    fn resize(&mut self, at: Key, size: u64) -> Result<(), String>;
    fn delete(&mut self, at: Key) -> Result<(), String>;
    fn create(&mut self, disk: u32, offset: u64, size: u64, letter: char) -> Result<(), String>;
    /// Puts a file system on the new volume at `letter`.
    fn format_new(&mut self, letter: char, fs: Fs, label: &str) -> Result<(), String>;
    /// Windows' own Format dialog for the volume at `letter`: false when it was closed without formatting.
    fn format_dialog(&mut self, letter: char) -> Result<bool, String>;
    fn remove_letter(&mut self, at: Key, letter: char) -> Result<(), String>;
    fn add_letter(&mut self, at: Key, letter: char) -> Result<(), String>;
    fn set_label(&mut self, letter: char, label: &str) -> Result<(), String>;
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Resize { size: u64 },
    Delete,
    Create { size: u64, letter: char, fs: Fs, label: String },
    Letter { to: char },
    Label { text: String },
    Format,
}

impl Op {
    pub fn act(&self) -> Act {
        match self {
            Op::Resize { .. } => Act::Resize,
            Op::Delete => Act::Delete,
            Op::Create { .. } => Act::Create,
            Op::Letter { .. } => Act::Letter,
            Op::Label { .. } => Act::Label,
            Op::Format => Act::Format,
        }
    }
}

/// A change as the dialog asked for it.
#[derive(Clone, Debug)]
pub struct Request {
    pub at: Key,
    pub op: Op,
    /// The disk as it was when the dialog opened.
    pub seen: Disk,
    /// The drive letter typed to confirm (delete, resize).
    pub typed: String,
    pub admin: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fail {
    Refused(Why),
    /// Windows' message.
    System(String),
    /// The partition was made, but putting a file system on it failed.
    Unformatted(String),
    /// The old letter was taken off, the new one could not be given, and neither could the old one again.
    LetterLost(String),
    /// Windows' Format dialog was closed without formatting.
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Checking,
    Working,
    Formatting,
}

impl Step {
    /// The share of the work done when the step starts, for the progress bar.
    pub fn percent(self) -> u32 {
        match self {
            Step::Checking => 7,
            Step::Working => 34,
            Step::Formatting => 70,
        }
    }
}

fn sys<T>(r: Result<T, String>) -> Result<T, Fail> {
    r.map_err(Fail::System)
}

/// Does what `r` asks, if it still may be done, and says each step as it starts.
pub fn run(s: &mut dyn Storage, r: &Request, step: &mut dyn FnMut(Step)) -> Result<(), Fail> {
    step(Step::Checking);
    let now = sys(s.layout())?;
    let disk = now.disk(r.at.disk).ok_or(Fail::Refused(Why::Gone))?;
    if !same_disk(&r.seen, disk) {
        return Err(Fail::Refused(Why::Changed));
    }
    let p = now.part(r.at).ok_or(Fail::Refused(Why::Gone))?;
    let act = r.op.act();
    rules::check(act, p, disk, r.admin).map_err(Fail::Refused)?;
    if rules::needs_typed_letter(act) && !rules::typed_ok(&r.typed, p) {
        return Err(Fail::Refused(Why::WrongLetter));
    }
    // `check` refused every volume-changing act on a volume without a letter but `Letter`
    let letter = p.letter.unwrap_or('?');
    match &r.op {
        Op::Resize { size } => {
            let (min, max) = sys(s.supported_size(r.at))?;
            rules::check_resize(p, *size, min, max).map_err(Fail::Refused)?;
            step(Step::Working);
            sys(s.resize(r.at, *size))
        }
        Op::Delete => {
            step(Step::Working);
            sys(s.delete(r.at))
        }
        Op::Create { size, letter, fs, label } => {
            rules::check_create(p, *size, *letter, &now).map_err(Fail::Refused)?;
            rules::check_label(label).map_err(Fail::Refused)?;
            let (off, size) = rules::placed(p, *size);
            step(Step::Working);
            sys(s.create(r.at.disk, off, size, *letter))?;
            step(Step::Formatting);
            s.format_new(*letter, *fs, label.trim()).map_err(Fail::Unformatted)
        }
        Op::Letter { to } => {
            rules::check_letter(p, *to, &now).map_err(Fail::Refused)?;
            step(Step::Working);
            if let Some(old) = p.letter {
                sys(s.remove_letter(r.at, old))?;
            }
            match s.add_letter(r.at, *to) {
                Ok(()) => Ok(()),
                Err(e) => match p.letter {
                    Some(old) if s.add_letter(r.at, old).is_err() => Err(Fail::LetterLost(e)),
                    _ => Err(Fail::System(e)),
                },
            }
        }
        Op::Label { text } => {
            rules::check_label(text).map_err(Fail::Refused)?;
            step(Step::Working);
            sys(s.set_label(letter, text.trim()))
        }
        Op::Format => {
            step(Step::Working);
            if sys(s.format_dialog(letter))? { Ok(()) } else { Err(Fail::Cancelled) }
        }
    }
}

#[cfg(test)]
pub mod fake {
    //! A disk that exists only in memory: it records what it was asked and fails where it is told to.
    use super::*;

    #[derive(Default)]
    pub struct Fake {
        pub layout: Layout,
        pub bounds: (u64, u64),
        pub calls: Vec<String>,
        /// The method names that fail, with the message.
        pub fail: Vec<(&'static str, &'static str)>,
        pub dialog_formats: bool,
    }

    impl Fake {
        fn did(&mut self, name: &'static str, what: String) -> Result<(), String> {
            self.calls.push(what);
            match self.fail.iter().position(|(n, _)| *n == name) {
                // a failure happens once: what is tried after it (giving a letter back) succeeds
                Some(i) => Err(self.fail.remove(i).1.to_owned()),
                None => Ok(()),
            }
        }
    }

    impl Storage for Fake {
        fn layout(&mut self) -> Result<Layout, String> {
            self.did("layout", "layout".into())?;
            Ok(self.layout.clone())
        }
        fn supported_size(&mut self, at: Key) -> Result<(u64, u64), String> {
            self.did("supported_size", format!("supported_size {}", at.offset))?;
            Ok(self.bounds)
        }
        fn resize(&mut self, at: Key, size: u64) -> Result<(), String> {
            self.did("resize", format!("resize {} {size}", at.offset))
        }
        fn delete(&mut self, at: Key) -> Result<(), String> {
            self.did("delete", format!("delete {}", at.offset))
        }
        fn create(&mut self, disk: u32, offset: u64, size: u64, letter: char) -> Result<(), String> {
            self.did("create", format!("create {disk} {offset} {size} {letter}"))
        }
        fn format_new(&mut self, letter: char, fs: Fs, label: &str) -> Result<(), String> {
            self.did("format_new", format!("format_new {letter} {} {label}", fs.name()))
        }
        fn format_dialog(&mut self, letter: char) -> Result<bool, String> {
            self.did("format_dialog", format!("format_dialog {letter}"))?;
            Ok(self.dialog_formats)
        }
        fn remove_letter(&mut self, _at: Key, letter: char) -> Result<(), String> {
            self.did("remove_letter", format!("remove_letter {letter}"))
        }
        fn add_letter(&mut self, _at: Key, letter: char) -> Result<(), String> {
            self.did("add_letter", format!("add_letter {letter}"))
        }
        fn set_label(&mut self, letter: char, label: &str) -> Result<(), String> {
            self.did("set_label", format!("set_label {letter} {label}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::Fake;
    use super::*;
    use crate::layout::tests::vol;
    use crate::layout::{Health, Kind, Part, Scheme, with_free};
    use crate::size::{GIB, MIB};

    fn layout() -> Layout {
        let mut c = vol(0, 1, 30, 'C');
        c.holds.windows = true;
        let mut efi = vol(0, 0, 0, '?');
        efi.key.offset = MIB;
        efi.size = 100 * MIB;
        (efi.kind, efi.letter, efi.guid) = (Kind::Efi, None, String::new());
        c.key.offset = efi.end();
        let parts = with_free(0, 100 * GIB, Scheme::Gpt, vec![efi, c, vol(0, 40, 30, 'D')]);
        let disk = crate::layout::Disk { number: 0, model: "m".into(), bus: "NVMe".into(), external: false, scheme: Scheme::Gpt, size: 100 * GIB, read_only: false, offline: false, health: Health::Healthy, parts };
        Layout { disks: vec![disk], taken: vec![] }
    }

    fn fake() -> Fake {
        Fake { layout: layout(), bounds: (5 * GIB, 60 * GIB), ..Fake::default() }
    }

    fn part(l: &Layout, f: impl Fn(&Part) -> bool) -> Part {
        l.parts().find(|p| f(p)).unwrap().clone()
    }

    fn req(l: &Layout, p: &Part, op: Op, typed: &str) -> Request {
        Request { at: p.key, op, seen: l.disk(p.key.disk).unwrap().clone(), typed: typed.into(), admin: true }
    }

    /// p changed as op, asked on the layout the fake holds now.
    fn now(s: &mut Fake, p: &Part, op: Op, typed: &str) -> (Result<(), Fail>, Vec<Step>) {
        let r = req(&s.layout.clone(), p, op, typed);
        go(s, &r)
    }

    fn go(s: &mut Fake, r: &Request) -> (Result<(), Fail>, Vec<Step>) {
        let mut steps = Vec::new();
        let res = run(s, r, &mut |st| steps.push(st));
        (res, steps)
    }

    #[test]
    fn a_resize_reads_again_asks_windows_for_the_bounds_and_only_then_acts() {
        let mut s = fake();
        let d = part(&s.layout, |p| p.letter == Some('D'));
        let (r, steps) = now(&mut s, &d, Op::Resize { size: 20 * GIB }, "d");
        assert_eq!(r, Ok(()));
        assert_eq!(s.calls, ["layout".to_owned(), format!("supported_size {}", d.key.offset), format!("resize {} {}", d.key.offset, 20 * GIB)]);
        assert_eq!(steps, [Step::Checking, Step::Working]);
    }

    #[test]
    fn a_size_outside_what_windows_answered_is_refused_before_anything_changes() {
        let mut s = fake();
        let d = part(&s.layout, |p| p.letter == Some('D'));
        for size in [4 * GIB, 61 * GIB, d.size] {
            s.calls.clear();
            let (r, _) = now(&mut s, &d, Op::Resize { size }, "D");
            assert!(matches!(r, Err(Fail::Refused(Why::OutOfRange | Why::SameSize))), "{size}");
            assert!(!s.calls.iter().any(|c| c.starts_with("resize")));
        }
    }

    #[test]
    fn the_wrong_letter_typed_changes_nothing() {
        for op in [Op::Delete, Op::Resize { size: 20 * GIB }] {
            for typed in ["", "C", "E", "DD"] {
                let mut s = fake();
                let d = part(&s.layout, |p| p.letter == Some('D'));
                let (r, _) = now(&mut s, &d, op.clone(), typed);
                assert_eq!(r, Err(Fail::Refused(Why::WrongLetter)), "{op:?} {typed:?}");
                assert_eq!(s.calls, ["layout"], "only read");
            }
        }
    }

    #[test]
    fn a_disk_changed_under_the_dialog_refuses() {
        let mut s = fake();
        let seen = s.layout.clone();
        let d = part(&seen, |p| p.letter == Some('D'));
        // another program shrank D after the dialog opened
        s.layout.disks[0].parts.iter_mut().find(|p| p.letter == Some('D')).unwrap().size -= GIB;
        let (r, _) = go(&mut s, &req(&seen, &d, Op::Delete, "D"));
        assert_eq!(r, Err(Fail::Refused(Why::Changed)));
        assert_eq!(s.calls, ["layout"]);
        // the disk is gone
        let mut s = fake();
        s.layout.disks.clear();
        assert_eq!(go(&mut s, &req(&seen, &d, Op::Delete, "D")).0, Err(Fail::Refused(Why::Gone)));
    }

    #[test]
    fn protected_partitions_are_refused_again_at_the_last_moment() {
        // the window thought it could (an old reading); what is read now says no
        let mut s = fake();
        let seen = s.layout.clone();
        let c = part(&seen, |p| p.letter == Some('C'));
        let efi = part(&seen, |p| p.kind == Kind::Efi);
        for (p, op, typed, why) in [
            (&c, Op::Delete, "C", Why::Windows),
            (&c, Op::Resize { size: 20 * GIB }, "C", Why::Windows),
            (&c, Op::Letter { to: 'M' }, "", Why::Windows),
            (&c, Op::Format, "", Why::Windows),
            (&efi, Op::Delete, "", Why::Efi),
            (&efi, Op::Label { text: "x".into() }, "", Why::Efi),
        ] {
            s.calls.clear();
            let (r, _) = go(&mut s, &req(&seen, p, op.clone(), typed));
            assert_eq!(r, Err(Fail::Refused(why)), "{op:?}");
            assert_eq!(s.calls, ["layout"]);
        }
        // the volume of this program, found only by the fresh reading
        let mut s = fake();
        let d = part(&seen, |p| p.letter == Some('D'));
        s.layout.disks[0].parts.iter_mut().find(|p| p.letter == Some('D')).unwrap().holds.this_program = true;
        assert_eq!(go(&mut s, &req(&seen, &d, Op::Delete, "D")).0, Err(Fail::Refused(Why::ThisProgram)));
        // and the rights
        let mut r = req(&seen, &d, Op::Delete, "D");
        r.admin = false;
        assert_eq!(go(&mut fake(), &r).0, Err(Fail::Refused(Why::NotAdmin)));
    }

    #[test]
    fn a_new_volume_is_made_then_formatted_and_a_format_failure_is_told_apart() {
        let mut s = fake();
        let free = s.layout.parts().filter(|p| p.kind == Kind::Free).last().unwrap().clone();
        let op = Op::Create { size: 10 * GIB, letter: 'G', fs: Fs::ExFat, label: " Games ".into() };
        let (r, steps) = now(&mut s, &free, op.clone(), "");
        assert_eq!(r, Ok(()));
        assert_eq!(s.calls, ["layout".to_owned(), format!("create 0 {} {} G", free.key.offset, 10 * GIB), "format_new G exFAT Games".to_owned()]);
        assert_eq!(steps, [Step::Checking, Step::Working, Step::Formatting]);
        let mut s = fake();
        s.fail = vec![("format_new", "The volume is too big for FAT32.")];
        assert_eq!(now(&mut s, &free, op.clone(), "").0, Err(Fail::Unformatted("The volume is too big for FAT32.".into())));
        let mut s = fake();
        s.fail = vec![("create", "Not enough available capacity.")];
        assert_eq!(now(&mut s, &free, op, "").0, Err(Fail::System("Not enough available capacity.".into())));
        assert!(!s.calls.iter().any(|c| c.starts_with("format")));
        // a letter in use, a size over the space
        let mut s = fake();
        let l = s.layout.clone();
        assert_eq!(go(&mut s, &req(&l, &free, Op::Create { size: 10 * GIB, letter: 'D', fs: Fs::Ntfs, label: String::new() }, "")).0, Err(Fail::Refused(Why::LetterTaken)));
        assert_eq!(go(&mut s, &req(&l, &free, Op::Create { size: free.size + 1, letter: 'G', fs: Fs::Ntfs, label: String::new() }, "")).0, Err(Fail::Refused(Why::OutOfRange)));
    }

    #[test]
    fn a_letter_is_changed_and_given_back_when_the_new_one_fails() {
        let mut s = fake();
        let d = part(&s.layout, |p| p.letter == Some('D'));
        assert_eq!(now(&mut s, &d, Op::Letter { to: 'M' }, "").0, Ok(()));
        assert_eq!(s.calls, ["layout", "remove_letter D", "add_letter M"]);
        let mut s = fake();
        s.fail = vec![("add_letter", "The access path is already in use.")];
        assert_eq!(now(&mut s, &d, Op::Letter { to: 'M' }, "").0, Err(Fail::System("The access path is already in use.".into())));
        assert_eq!(s.calls, ["layout", "remove_letter D", "add_letter M", "add_letter D"], "D is given back");
        let mut s = fake();
        s.fail = vec![("add_letter", "first"), ("add_letter", "second")];
        assert_eq!(now(&mut s, &d, Op::Letter { to: 'M' }, "").0, Err(Fail::LetterLost("first".into())));
        let mut s = fake();
        s.fail = vec![("remove_letter", "Access denied.")];
        assert_eq!(now(&mut s, &d, Op::Letter { to: 'M' }, "").0, Err(Fail::System("Access denied.".into())));
        assert_eq!(s.calls, ["layout", "remove_letter D"], "no new letter when the old one stays");
    }

    #[test]
    fn delete_label_and_format_do_one_thing_each() {
        let mut s = fake();
        let d = part(&s.layout, |p| p.letter == Some('D'));
        let l = s.layout.clone();
        assert_eq!(go(&mut s, &req(&l, &d, Op::Delete, "D")).0, Ok(()));
        assert_eq!(go(&mut s, &req(&l, &d, Op::Label { text: " Data ".into() }, "")).0, Ok(()));
        assert_eq!(go(&mut s, &req(&l, &d, Op::Label { text: "x".repeat(33) }, "")).0, Err(Fail::Refused(Why::LabelTooLong)));
        assert_eq!(go(&mut s, &req(&l, &d, Op::Format, "")).0, Err(Fail::Cancelled));
        s.dialog_formats = true;
        assert_eq!(go(&mut s, &req(&l, &d, Op::Format, "")).0, Ok(()));
        let acts: Vec<&String> = s.calls.iter().filter(|c| *c != "layout").collect();
        assert_eq!(acts, [&format!("delete {}", d.key.offset), &"set_label D Data".to_owned(), &"format_dialog D".to_owned(), &"format_dialog D".to_owned()]);
        let mut s = fake();
        s.fail = vec![("delete", "The partition is in use.")];
        assert_eq!(go(&mut s, &req(&l, &d, Op::Delete, "D")).0, Err(Fail::System("The partition is in use.".into())));
        let mut s = fake();
        s.fail = vec![("layout", "RPC server unavailable.")];
        assert_eq!(go(&mut s, &req(&l, &d, Op::Delete, "D")).0, Err(Fail::System("RPC server unavailable.".into())));
        assert_eq!(s.calls, ["layout"]);
    }
}
