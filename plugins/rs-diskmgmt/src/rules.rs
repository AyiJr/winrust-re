//! What may be done to what. These are the program's hard rules: the window greys out what they refuse, and `ops::run` asks them
//! again, on a layout read again right before it acts, so a button that should not have been there still changes nothing.
//!
//! Never changed, formatted, resized, deleted or given another letter: EFI system, MSR, recovery and OEM partitions and any type
//! Windows does not mount; the system partition (boot files), the Windows volume, the volume this program runs from, and those
//! holding the page file or the hibernation file. Those volumes may still be opened and renamed. Nothing changes without
//! administrator rights, on a read-only or offline disk, or on a volume without a letter where a letter must be typed to confirm.
use crate::layout::{Disk, Kind, Layout, Part};
use crate::size::MIB;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Open,
    Label,
    Letter,
    Resize,
    Format,
    Delete,
    Create,
}

/// Why something is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Efi,
    Msr,
    Recovery,
    Oem,
    Unknown,
    /// The system partition: Windows starts from its files.
    SystemPart,
    Windows,
    ThisProgram,
    PageFile,
    Hibernation,
    NotAdmin,
    DiskReadOnly,
    DiskOffline,
    NoLetter,
    /// Asked of unallocated space, or of a partition without a file system where one is needed.
    NotAVolume,
    NotFree,
    WrongLetter,
    OutOfRange,
    SameSize,
    SameLetter,
    LetterTaken,
    LabelTooLong,
    /// The disk is not laid out as when the dialog opened.
    Changed,
    /// The partition or the disk is not there any more.
    Gone,
}

/// The longest label (NTFS; exFAT and FAT32 take fewer, and Windows says so itself).
pub const LABEL_MAX: usize = 32;

/// Why a partition is locked whatever is asked: the lock in the map, the reason in the panel. The first reason that applies.
pub fn locked(p: &Part) -> Option<Why> {
    let by_kind = match p.kind {
        Kind::Efi => Some(Why::Efi),
        Kind::Msr => Some(Why::Msr),
        Kind::Recovery => Some(Why::Recovery),
        Kind::Oem => Some(Why::Oem),
        Kind::Other => Some(Why::Unknown),
        Kind::Volume | Kind::Free => None,
    };
    let h = p.holds;
    by_kind.or(if h.windows {
        Some(Why::Windows)
    } else if h.system {
        Some(Why::SystemPart)
    } else if h.this_program {
        Some(Why::ThisProgram)
    } else if h.page_file {
        Some(Why::PageFile)
    } else if h.hibernation {
        Some(Why::Hibernation)
    } else {
        None
    })
}

/// May `act` be done to `p` on `d`?
pub fn check(act: Act, p: &Part, d: &Disk, admin: bool) -> Result<(), Why> {
    if act == Act::Open {
        // opening changes nothing; it needs a place to open
        return if p.is_volume() && p.letter.is_some() { Ok(()) } else { Err(Why::NoLetter) };
    }
    if !admin {
        return Err(Why::NotAdmin);
    }
    if d.offline {
        return Err(Why::DiskOffline);
    }
    if d.read_only {
        return Err(Why::DiskReadOnly);
    }
    if act == Act::Create {
        return if p.kind == Kind::Free { Ok(()) } else { Err(Why::NotFree) };
    }
    if p.kind == Kind::Free {
        return Err(Why::NotAVolume);
    }
    if let Some(w) = locked(p) {
        // the system partition is only renamed when it is a volume of its own (MBR); a service partition never
        let renaming = act == Act::Label && p.is_volume();
        if !renaming {
            return Err(w);
        }
    }
    match act {
        Act::Label if p.fs.is_empty() => Err(Why::NotAVolume),
        Act::Label | Act::Format | Act::Resize | Act::Delete if p.letter.is_none() => Err(Why::NoLetter),
        _ => Ok(()),
    }
}

/// Delete and resize are confirmed by typing the volume's drive letter.
pub fn needs_typed_letter(act: Act) -> bool {
    matches!(act, Act::Resize | Act::Delete)
}

/// What was typed is the letter of `p` (one letter, any case, spaces round it allowed).
pub fn typed_ok(typed: &str, p: &Part) -> bool {
    let t = typed.trim();
    let mut c = t.chars();
    match (c.next(), c.next(), p.letter) {
        (Some(a), None, Some(l)) => a.eq_ignore_ascii_case(&l),
        _ => false,
    }
}

/// A new size between what Windows itself answered (`MSFT_Partition.GetSupportedSize`) and not the size it has.
pub fn check_resize(p: &Part, size: u64, min: u64, max: u64) -> Result<(), Why> {
    if size == p.size {
        Err(Why::SameSize)
    } else if size < min || size > max || min > max {
        Err(Why::OutOfRange)
    } else {
        Ok(())
    }
}

/// Where in the unallocated space `free` a new partition of `size` goes: its offset on a 1 MB boundary and its size in whole MB,
/// inside the space.
pub fn placed(free: &Part, size: u64) -> (u64, u64) {
    let off = free.key.offset.div_ceil(MIB) * MIB;
    let room = free.end().saturating_sub(off);
    (off, (size.min(room) / MIB) * MIB)
}

pub fn check_create(free: &Part, size: u64, letter: char, l: &Layout) -> Result<(), Why> {
    let (_, s) = placed(free, size);
    if size > free.size || s < MIB {
        return Err(Why::OutOfRange);
    }
    if !l.free_letters().contains(&letter) {
        return Err(Why::LetterTaken);
    }
    Ok(())
}

pub fn check_letter(p: &Part, to: char, l: &Layout) -> Result<(), Why> {
    if p.letter == Some(to) {
        Err(Why::SameLetter)
    } else if !l.free_letters().contains(&to) {
        Err(Why::LetterTaken)
    } else {
        Ok(())
    }
}

pub fn check_label(s: &str) -> Result<(), Why> {
    if s.trim().chars().count() > LABEL_MAX { Err(Why::LabelTooLong) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::tests::vol;
    use crate::layout::{Health, Holds, Scheme};
    use crate::size::GIB;

    const CHANGES: [Act; 6] = [Act::Label, Act::Letter, Act::Resize, Act::Format, Act::Delete, Act::Create];
    const DESTROY: [Act; 4] = [Act::Letter, Act::Resize, Act::Format, Act::Delete];

    fn disk(parts: Vec<Part>) -> Disk {
        Disk { number: 0, model: "m".into(), bus: "NVMe".into(), external: false, scheme: Scheme::Gpt, size: 100 * GIB, read_only: false, offline: false, health: Health::Healthy, parts }
    }

    fn data() -> Part {
        vol(0, 1, 30, 'D')
    }

    #[test]
    fn an_ordinary_volume_allows_everything_but_create() {
        let d = disk(vec![data()]);
        for a in [Act::Open, Act::Label, Act::Letter, Act::Resize, Act::Format, Act::Delete] {
            assert_eq!(check(a, &data(), &d, true), Ok(()), "{a:?}");
        }
        assert_eq!(check(Act::Create, &data(), &d, true), Err(Why::NotFree));
    }

    #[test]
    fn every_service_partition_is_locked_even_to_its_label() {
        for (kind, why) in [(Kind::Efi, Why::Efi), (Kind::Msr, Why::Msr), (Kind::Recovery, Why::Recovery), (Kind::Oem, Why::Oem), (Kind::Other, Why::Unknown)] {
            let mut p = data();
            p.kind = kind;
            assert_eq!(locked(&p), Some(why));
            for a in CHANGES {
                assert!(check(a, &p, &disk(vec![p.clone()]), true).is_err(), "{kind:?} {a:?}");
            }
            for a in DESTROY.into_iter().chain([Act::Label]) {
                assert_eq!(check(a, &p, &disk(vec![p.clone()]), true), Err(why), "{kind:?} {a:?}");
            }
        }
    }

    #[test]
    fn volumes_windows_or_this_program_need_are_only_opened_and_renamed() {
        type Case = (fn(&mut Holds), Why);
        let cases: [Case; 5] = [
            (|h| h.windows = true, Why::Windows),
            (|h| h.system = true, Why::SystemPart),
            (|h| h.this_program = true, Why::ThisProgram),
            (|h| h.page_file = true, Why::PageFile),
            (|h| h.hibernation = true, Why::Hibernation),
        ];
        for (set, why) in cases {
            let mut p = data();
            set(&mut p.holds);
            let d = disk(vec![p.clone()]);
            assert_eq!(locked(&p), Some(why));
            for a in DESTROY {
                assert_eq!(check(a, &p, &d, true), Err(why), "{why:?} {a:?}");
            }
            assert_eq!(check(Act::Open, &p, &d, true), Ok(()));
            assert_eq!(check(Act::Label, &p, &d, true), Ok(()));
        }
        // the Windows volume is named first whatever else it holds
        let mut c = data();
        c.holds = Holds { system: true, windows: true, this_program: true, page_file: true, hibernation: true };
        assert_eq!(locked(&c), Some(Why::Windows));
    }

    #[test]
    fn nothing_changes_without_rights_or_on_a_disk_that_cannot_be_written() {
        let d = disk(vec![data()]);
        for a in CHANGES {
            assert_eq!(check(a, &data(), &d, false), Err(Why::NotAdmin), "{a:?}");
        }
        assert_eq!(check(Act::Open, &data(), &d, false), Ok(()), "opening is not a change");
        let mut ro = d.clone();
        ro.read_only = true;
        let mut off = d.clone();
        off.offline = true;
        let free = Part::free(0, 50 * GIB, 10 * GIB);
        for a in CHANGES {
            let p = if a == Act::Create { &free } else { &d.parts[0] };
            assert_eq!(check(a, p, &ro, true), Err(Why::DiskReadOnly), "{a:?}");
            assert_eq!(check(a, p, &off, true), Err(Why::DiskOffline), "{a:?}");
        }
    }

    #[test]
    fn unallocated_space_takes_only_a_new_volume() {
        let free = Part::free(0, 50 * GIB, 10 * GIB);
        let d = disk(vec![free.clone()]);
        assert_eq!(check(Act::Create, &free, &d, true), Ok(()));
        for a in [Act::Label, Act::Letter, Act::Resize, Act::Format, Act::Delete] {
            assert_eq!(check(a, &free, &d, true), Err(Why::NotAVolume), "{a:?}");
        }
        assert_eq!(check(Act::Open, &free, &d, true), Err(Why::NoLetter));
    }

    #[test]
    fn a_volume_without_a_letter_can_get_one_but_not_be_deleted_or_resized() {
        let mut p = data();
        p.letter = None;
        let d = disk(vec![p.clone()]);
        assert_eq!(check(Act::Letter, &p, &d, true), Ok(()));
        for a in [Act::Resize, Act::Delete, Act::Format, Act::Label, Act::Open] {
            assert_eq!(check(a, &p, &d, true), Err(Why::NoLetter), "{a:?}");
        }
        assert!(!typed_ok("", &p) && !typed_ok("D", &p));
        let mut raw = data();
        raw.fs.clear();
        assert_eq!(check(Act::Label, &raw, &d, true), Err(Why::NotAVolume));
    }

    #[test]
    fn only_the_volumes_own_letter_confirms() {
        let p = data();
        assert!(typed_ok("D", &p) && typed_ok("d", &p) && typed_ok(" d ", &p));
        for bad in ["", "C", "DD", "D:", "Д", "1"] {
            assert!(!typed_ok(bad, &p), "{bad:?}");
        }
        assert!(needs_typed_letter(Act::Delete) && needs_typed_letter(Act::Resize));
        assert!(!needs_typed_letter(Act::Label) && !needs_typed_letter(Act::Letter));
    }

    #[test]
    fn sizes_and_letters_are_checked() {
        let p = data();
        let l = crate::layout::Layout { disks: vec![disk(vec![p.clone(), vol(0, 40, 10, 'E')])], taken: vec!['K'] };
        assert_eq!(check_resize(&p, p.size, 10 * GIB, 40 * GIB), Err(Why::SameSize));
        assert_eq!(check_resize(&p, 9 * GIB, 10 * GIB, 40 * GIB), Err(Why::OutOfRange));
        assert_eq!(check_resize(&p, 41 * GIB, 10 * GIB, 40 * GIB), Err(Why::OutOfRange));
        assert_eq!(check_resize(&p, 20 * GIB, 30 * GIB, 10 * GIB), Err(Why::OutOfRange), "a nonsense answer refuses");
        assert_eq!(check_resize(&p, 20 * GIB, 10 * GIB, 40 * GIB), Ok(()));
        assert_eq!(check_letter(&p, 'D', &l), Err(Why::SameLetter));
        assert_eq!(check_letter(&p, 'E', &l), Err(Why::LetterTaken));
        assert_eq!(check_letter(&p, 'K', &l), Err(Why::LetterTaken), "a network drive's letter");
        assert_eq!(check_letter(&p, 'C', &l), Err(Why::LetterTaken), "C is never offered");
        assert_eq!(check_letter(&p, 'M', &l), Ok(()));
        assert_eq!(check_label(&"x".repeat(32)), Ok(()));
        assert_eq!(check_label(&"x".repeat(33)), Err(Why::LabelTooLong));
    }

    #[test]
    fn a_new_partition_stays_inside_its_space_on_whole_megabytes() {
        let mut free = Part::free(0, 50 * GIB + 1234, 10 * GIB);
        let (off, size) = placed(&free, 10 * GIB);
        assert_eq!(off % MIB, 0);
        assert!(off >= free.key.offset && off + size <= free.end() && size % MIB == 0);
        let l = crate::layout::Layout { disks: vec![disk(vec![free.clone()])], taken: vec![] };
        assert_eq!(check_create(&free, 10 * GIB, 'G', &l), Ok(()));
        assert_eq!(check_create(&free, 10 * GIB + 1, 'G', &l), Err(Why::OutOfRange));
        assert_eq!(check_create(&free, 1000, 'G', &l), Err(Why::OutOfRange));
        free.size = MIB / 2;
        assert_eq!(check_create(&free, MIB / 2, 'G', &l), Err(Why::OutOfRange));
    }
}
