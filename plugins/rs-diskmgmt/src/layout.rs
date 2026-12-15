//! What the disks hold, as read from Windows (`wmi`) or made up (`view::demo`): each disk with its partitions in order and the
//! unallocated space between them. A partition is known by its disk and its offset ([`Key`]); a volume also by its GUID path, which
//! survives a change of letter or size and is what a selection follows across a re-read.
use crate::size::MIB;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Key {
    pub disk: u32,
    pub offset: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A partition with a file system Windows mounts (or RAW, waiting for one).
    Volume,
    Free,
    Efi,
    /// Microsoft reserved: no file system, Windows keeps it for itself.
    Msr,
    Recovery,
    /// A maker's hidden partition (diagnostics, factory image).
    Oem,
    /// A type Windows does not mount (another system's, dynamic disk data, Storage Spaces): never ours to touch.
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Health {
    #[default]
    Healthy,
    Warning,
    Unhealthy,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Gpt,
    Mbr,
    Raw,
}

/// What a partition holds that Windows or this program needs: found by the reader, enforced by `rules`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Holds {
    /// The system partition: the files Windows boots from (EFI, or the active one of an MBR disk).
    pub system: bool,
    /// The boot volume: the Windows folder.
    pub windows: bool,
    /// The exe of this program.
    pub this_program: bool,
    pub page_file: bool,
    pub hibernation: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub key: Key,
    pub size: u64,
    pub kind: Kind,
    /// Partition number on its disk (0 for unallocated space).
    pub number: u32,
    pub letter: Option<char>,
    pub label: String,
    /// "NTFS", "exFAT", "FAT32", .. ; empty when there is none (RAW, or not a volume).
    pub fs: String,
    /// Bytes in use, for a mounted volume.
    pub used: Option<u64>,
    /// `\\?\Volume{..}\`, empty when the partition has no volume.
    pub guid: String,
    pub holds: Holds,
    pub health: Health,
}

impl Part {
    pub fn free(disk: u32, offset: u64, size: u64) -> Self {
        Self { key: Key { disk, offset }, size, kind: Kind::Free, number: 0, letter: None, label: String::new(), fs: String::new(), used: None, guid: String::new(), holds: Holds::default(), health: Health::Healthy }
    }

    pub fn end(&self) -> u64 {
        self.key.offset + self.size
    }

    pub fn is_volume(&self) -> bool {
        self.kind == Kind::Volume
    }

    /// EFI, MSR, recovery, OEM and unknown types: the service partitions the design groups in one row.
    pub fn is_service(&self) -> bool {
        matches!(self.kind, Kind::Efi | Kind::Msr | Kind::Recovery | Kind::Oem | Kind::Other)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Disk {
    pub number: u32,
    pub model: String,
    /// "NVMe", "SATA", "USB", ..
    pub bus: String,
    pub external: bool,
    pub scheme: Scheme,
    pub size: u64,
    pub read_only: bool,
    pub offline: bool,
    pub health: Health,
    /// In order of their offsets, the unallocated space between them included.
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub disks: Vec<Disk>,
    /// Letters in use by anything (a network drive, a DVD drive, `subst`): never offered for a new volume or a change.
    pub taken: Vec<char>,
}

/// Space smaller than this between partitions is alignment slack, not something to make a volume in (Windows' own tools hide it too).
pub const MIN_FREE: u64 = 16 * MIB;
/// The first usable byte of a disk: partitions start at 1 MB since Vista, the GPT header and table sit in front.
pub const FIRST: u64 = MIB;
/// The backup GPT at the end of a disk.
pub const GPT_TAIL: u64 = MIB;

/// `parts` sorted, with the unallocated space between them and after the last one.
pub fn with_free(disk: u32, size: u64, scheme: Scheme, mut parts: Vec<Part>) -> Vec<Part> {
    parts.sort_by_key(|p| p.key.offset);
    let tail = if scheme == Scheme::Gpt { GPT_TAIL } else { 0 };
    let end = size.saturating_sub(tail);
    let mut out = Vec::with_capacity(parts.len() * 2 + 1);
    let mut at = FIRST;
    for p in parts {
        if p.key.offset >= at + MIN_FREE {
            out.push(Part::free(disk, at, p.key.offset - at));
        }
        at = at.max(p.end());
        out.push(p);
    }
    if end >= at + MIN_FREE {
        out.push(Part::free(disk, at, end - at));
    }
    out
}

impl Layout {
    pub fn disk(&self, n: u32) -> Option<&Disk> {
        self.disks.iter().find(|d| d.number == n)
    }

    pub fn part(&self, k: Key) -> Option<&Part> {
        self.disk(k.disk)?.parts.iter().find(|p| p.key == k)
    }

    pub fn parts(&self) -> impl Iterator<Item = &Part> {
        self.disks.iter().flat_map(|d| d.parts.iter())
    }

    /// Letters a new volume or a change may take: D to Z, not used by any volume nor by anything else.
    pub fn free_letters(&self) -> Vec<char> {
        ('D'..='Z').filter(|l| !self.taken.contains(l) && !self.parts().any(|p| p.letter == Some(*l))).collect()
    }

    /// What a selection made before a re-read stands on now: the same volume (by GUID), else what lies at its place on its disk
    /// (the space a deleted volume left), else the first volume of the disk, else the first volume at all.
    pub fn find(&self, sel: &Sel) -> Option<Key> {
        if !sel.guid.is_empty()
            && let Some(p) = self.parts().find(|p| p.guid == sel.guid)
        {
            return Some(p.key);
        }
        let disk = self.disk(sel.key.disk);
        let at = disk.and_then(|d| d.parts.iter().find(|p| p.key.offset <= sel.key.offset && sel.key.offset < p.end().max(p.key.offset + 1)));
        at.or_else(|| disk.and_then(|d| d.parts.iter().find(|p| p.is_volume())))
            .or_else(|| self.parts().find(|p| p.is_volume()))
            .or_else(|| self.parts().next())
            .map(|p| p.key)
    }
}

/// What the user selected, as it can be found again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sel {
    pub key: Key,
    pub guid: String,
}

impl Sel {
    pub fn of(p: &Part) -> Self {
        Self { key: p.key, guid: p.guid.clone() }
    }
}

/// The disk is laid out as it was: the same partitions at the same places with the same sizes, kinds and letters. A change made by
/// anyone between a dialog's opening and the action refuses the action.
pub fn same_disk(a: &Disk, b: &Disk) -> bool {
    let shape = |d: &Disk| d.parts.iter().map(|p| (p.key, p.size, p.kind, p.letter, p.guid.clone())).collect::<Vec<_>>();
    a.number == b.number && a.size == b.size && a.scheme == b.scheme && shape(a) == shape(b)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::size::GIB;

    pub fn vol(disk: u32, offset_gb: u64, size_gb: u64, letter: char) -> Part {
        Part {
            key: Key { disk, offset: offset_gb * GIB },
            size: size_gb * GIB,
            kind: Kind::Volume,
            number: 1,
            letter: Some(letter),
            label: String::new(),
            fs: "NTFS".into(),
            used: Some(GIB),
            guid: format!(r"\\?\Volume{{{letter}}}\"),
            holds: Holds::default(),
            health: Health::Healthy,
        }
    }

    #[test]
    fn unallocated_space_is_found_between_and_after_partitions() {
        let parts = vec![vol(0, 10, 10, 'E'), vol(0, 1, 9, 'D')];
        let all = with_free(0, 40 * GIB, Scheme::Gpt, parts);
        let shape: Vec<_> = all.iter().map(|p| (p.kind, p.key.offset / GIB, p.size)).collect();
        // D starts 1 GB in: the 1023 MB before it is a gap; E follows D; after E, 40 GB less the GPT tail
        assert_eq!(shape, vec![(Kind::Free, 0, GIB - MIB), (Kind::Volume, 1, 9 * GIB), (Kind::Volume, 10, 10 * GIB), (Kind::Free, 20, 20 * GIB - GPT_TAIL)]);
        // alignment slack is not space
        let mut d = vol(0, 0, 5, 'D');
        d.key.offset = FIRST;
        let mut e = vol(0, 0, 5, 'E');
        e.key.offset = d.end() + 4 * MIB;
        let all = with_free(0, e.end() + 8 * MIB, Scheme::Mbr, vec![d, e]);
        assert!(all.iter().all(|p| p.kind != Kind::Free));
    }

    fn layout() -> Layout {
        let parts = with_free(0, 100 * GIB, Scheme::Gpt, vec![vol(0, 1, 30, 'C'), vol(0, 31, 30, 'D')]);
        Layout { disks: vec![Disk { number: 0, model: "m".into(), bus: "NVMe".into(), external: false, scheme: Scheme::Gpt, size: 100 * GIB, read_only: false, offline: false, health: Health::Healthy, parts }], taken: vec!['Z'] }
    }

    #[test]
    fn a_selection_follows_its_volume_and_falls_to_what_is_left_at_its_place() {
        let l = layout();
        let d = l.parts().find(|p| p.letter == Some('D')).unwrap().clone();
        // the volume moved (another tool shrank C) and kept its GUID
        let mut moved = l.clone();
        assert_eq!(moved.disks[0].parts[2].letter, Some('D'));
        moved.disks[0].parts[2].key.offset = 40 * GIB;
        assert_eq!(moved.find(&Sel::of(&d)), Some(moved.disks[0].parts[2].key));
        // it was deleted: the unallocated space at its place
        let mut gone = l.clone();
        gone.disks[0].parts = with_free(0, 100 * GIB, Scheme::Gpt, vec![vol(0, 1, 30, 'C')]);
        let k = gone.find(&Sel::of(&d)).unwrap();
        assert_eq!(gone.part(k).unwrap().kind, Kind::Free);
        // the disk is gone: the first volume anywhere
        let lost = Sel { key: Key { disk: 7, offset: 0 }, guid: "x".into() };
        assert_eq!(l.find(&lost), Some(l.disks[0].parts[1].key));
        assert_eq!(l.disks[0].parts[1].letter, Some('C'), "not the gap before it");
        assert_eq!(Layout::default().find(&lost), None);
    }

    #[test]
    fn letters_in_use_anywhere_are_not_offered() {
        let l = layout();
        let free = l.free_letters();
        assert!(!free.contains(&'C') && !free.contains(&'D') && !free.contains(&'Z'));
        assert_eq!(free.first(), Some(&'E'));
        assert!(!free.contains(&'A') && !free.contains(&'B'));
    }

    #[test]
    fn any_change_to_a_disk_is_seen() {
        let a = layout();
        assert!(same_disk(&a.disks[0], &a.clone().disks[0]));
        let mut b = a.clone();
        b.disks[0].parts[1].size -= MIB;
        assert!(!same_disk(&a.disks[0], &b.disks[0]));
        let mut b = a.clone();
        b.disks[0].parts[1].letter = Some('M');
        assert!(!same_disk(&a.disks[0], &b.disks[0]));
        let mut b = a.clone();
        b.disks[0].parts.pop();
        assert!(!same_disk(&a.disks[0], &b.disks[0]));
        // what is in use is not the layout
        let mut b = a.clone();
        b.disks[0].parts[1].used = Some(5 * GIB);
        assert!(same_disk(&a.disks[0], &b.disks[0]));
    }
}
