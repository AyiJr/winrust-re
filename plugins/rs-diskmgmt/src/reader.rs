//! The layout as Windows reports it: `MSFT_Disk`, `MSFT_Partition` and `MSFT_Volume` (a partition's `AccessPaths` hold its volume's
//! GUID path), with what each partition holds that must not be touched. Read only: nothing here changes a disk.
use crate::layout::{Disk, Health, Holds, Key, Kind, Layout, Part, Scheme, with_free};
use crate::system;
use crate::wmi::{Wmi, flag, list, num, text};

const GPT_EFI: &str = "{c12a7328-f81f-11d2-ba4b-00a0c93ec93b}";
const GPT_MSR: &str = "{e3c9e316-0b5c-4db8-817d-f92df00215ae}";
const GPT_DATA: &str = "{ebd0a0a2-b9e5-4433-87c0-68b6b72699c7}";
const GPT_RECOVERY: &str = "{de94bba4-06d1-4d40-a16a-bfd50179d6ac}";

/// What a partition is by its type. `None` for the container of an MBR disk's logical drives, which are listed on their own.
pub fn kind_of(gpt: &str, mbr: u16, hidden: bool) -> Option<Kind> {
    let gpt = gpt.trim().to_lowercase();
    if !gpt.is_empty() {
        return Some(match gpt.as_str() {
            GPT_EFI => Kind::Efi,
            GPT_MSR => Kind::Msr,
            GPT_RECOVERY => Kind::Recovery,
            GPT_DATA if hidden => Kind::Oem,
            GPT_DATA => Kind::Volume,
            _ => Kind::Other,
        });
    }
    Some(match mbr {
        0x05 | 0x0F | 0x85 => return None,
        // FAT12, FAT16, IFS (NTFS, exFAT, ReFS), FAT32
        0x01 | 0x04 | 0x06 | 0x07 | 0x0B | 0x0C | 0x0E if !hidden => Kind::Volume,
        0x27 => Kind::Recovery,
        0xEF => Kind::Efi,
        0x12 | 0x84 | 0xDE | 0xFE => Kind::Oem,
        0x01 | 0x04 | 0x06 | 0x07 | 0x0B | 0x0C | 0x0E | 0x11 | 0x14 | 0x16 | 0x17 | 0x1B | 0x1C | 0x1E => Kind::Oem,
        _ => Kind::Other,
    })
}

/// `MSFT_Disk.BusType` in words, and whether such a disk is one that is plugged in.
pub fn bus(t: u64) -> (&'static str, bool) {
    match t {
        1 => ("SCSI", false),
        2 => ("ATAPI", false),
        3 => ("ATA", false),
        4 => ("1394", true),
        6 => ("Fibre Channel", false),
        7 => ("USB", true),
        8 => ("RAID", false),
        9 => ("iSCSI", false),
        10 => ("SAS", false),
        11 => ("SATA", false),
        12 => ("SD", true),
        13 => ("MMC", true),
        15 => ("VHD", false),
        16 => ("Storage Spaces", false),
        17 => ("NVMe", false),
        18 => ("SCM", false),
        19 => ("UFS", false),
        _ => ("", false),
    }
}

fn health(n: u64) -> Health {
    match n {
        0 => Health::Healthy,
        1 => Health::Warning,
        2 => Health::Unhealthy,
        _ => Health::Unknown,
    }
}

/// Where Windows and this program live, found once for a reading.
pub struct Here {
    pub windows: String,
    pub this_program: String,
}

impl Here {
    pub fn now() -> Self {
        let (windows, this_program) = system::windows_and_here();
        Self { windows, this_program }
    }
}

struct Vol {
    path: String,
    label: String,
    fs: String,
    size: u64,
    remaining: u64,
    health: Health,
}

/// The layout of every disk Windows sees.
pub fn read(w: &Wmi, here: &Here) -> Result<Layout, String> {
    let vols: Vec<Vol> = w
        .query("SELECT Path, FileSystemLabel, FileSystem, Size, SizeRemaining, HealthStatus FROM MSFT_Volume")?
        .iter()
        .map(|o| Vol { path: text(o, "Path"), label: text(o, "FileSystemLabel"), fs: text(o, "FileSystem"), size: num(o, "Size"), remaining: num(o, "SizeRemaining"), health: health(num(o, "HealthStatus")) })
        .collect();
    let parts = w.query("SELECT DiskNumber, PartitionNumber, Offset, Size, MbrType, GptType, IsSystem, IsBoot, IsHidden, DriveLetter, AccessPaths FROM MSFT_Partition")?;
    let mut disks = Vec::new();
    for o in w.query("SELECT Number, FriendlyName, Model, BusType, PartitionStyle, Size, IsOffline, IsReadOnly, HealthStatus FROM MSFT_Disk")? {
        let number = num(&o, "Number") as u32;
        let size = num(&o, "Size");
        let scheme = match num(&o, "PartitionStyle") {
            1 => Scheme::Mbr,
            2 => Scheme::Gpt,
            _ => Scheme::Raw,
        };
        let (bus_name, external) = bus(num(&o, "BusType"));
        let mut model = text(&o, "FriendlyName");
        if model.trim().is_empty() {
            model = text(&o, "Model");
        }
        let mine: Vec<Part> = parts.iter().filter(|p| num(p, "DiskNumber") as u32 == number).filter_map(|p| part(p, number, &vols, here)).collect();
        // a disk that was never initialised has no table to put a partition in: nothing is offered on it
        let parts = if scheme == Scheme::Raw { mine } else { with_free(number, size, scheme, mine) };
        disks.push(Disk { number, model: model.trim().to_owned(), bus: bus_name.to_owned(), external, scheme, size, read_only: flag(&o, "IsReadOnly"), offline: flag(&o, "IsOffline"), health: health(num(&o, "HealthStatus")), parts });
    }
    disks.sort_by_key(|d| d.number);
    Ok(Layout { disks, taken: system::taken_letters() })
}

fn part(o: &windows::Win32::System::Wmi::IWbemClassObject, disk: u32, vols: &[Vol], here: &Here) -> Option<Part> {
    let kind = kind_of(&text(o, "GptType"), num(o, "MbrType") as u16, flag(o, "IsHidden"))?;
    let size = num(o, "Size");
    let letter = char::from_u32(num(o, "DriveLetter") as u32).filter(char::is_ascii_alphabetic).map(|c| c.to_ascii_uppercase());
    let paths = list(o, "AccessPaths");
    let vol = vols.iter().find(|v| !v.path.is_empty() && paths.iter().any(|p| p.eq_ignore_ascii_case(&v.path)));
    let guid = vol.map(|v| v.path.clone()).unwrap_or_default();
    let same = |g: &str| !g.is_empty() && g.eq_ignore_ascii_case(&guid);
    let holds = Holds {
        system: flag(o, "IsSystem"),
        windows: flag(o, "IsBoot") || same(&here.windows),
        this_program: same(&here.this_program),
        page_file: system::has_file(&guid, "pagefile.sys") || system::has_file(&guid, "swapfile.sys"),
        hibernation: system::has_file(&guid, "hiberfil.sys"),
    };
    let used = vol.filter(|v| v.size > 0).map(|v| size.saturating_sub(v.remaining.min(v.size)));
    Some(Part {
        key: Key { disk, offset: num(o, "Offset") },
        size,
        kind,
        number: num(o, "PartitionNumber") as u32,
        letter,
        label: vol.map(|v| v.label.clone()).unwrap_or_default(),
        fs: vol.map(|v| v.fs.clone()).unwrap_or_default(),
        used,
        guid,
        holds,
        health: vol.map_or(Health::Healthy, |v| v.health),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partition_types_are_told_apart() {
        assert_eq!(kind_of("{C12A7328-F81F-11D2-BA4B-00A0C93EC93B}", 0, false), Some(Kind::Efi), "any case");
        assert_eq!(kind_of(GPT_MSR, 0, false), Some(Kind::Msr));
        assert_eq!(kind_of(GPT_RECOVERY, 0, false), Some(Kind::Recovery));
        assert_eq!(kind_of(GPT_DATA, 0, false), Some(Kind::Volume));
        assert_eq!(kind_of(GPT_DATA, 0, true), Some(Kind::Oem), "a hidden data partition is a maker's");
        assert_eq!(kind_of("{0fc63daf-8483-4772-8e79-3d69d8477de4}", 0, false), Some(Kind::Other), "Linux data is not ours");
        assert_eq!(kind_of("{5808c8aa-7e8f-42e0-85d2-e1e90434cfb3}", 0, false), Some(Kind::Other), "dynamic disk data");
        assert_eq!(kind_of("", 0x07, false), Some(Kind::Volume));
        assert_eq!(kind_of("", 0x0C, false), Some(Kind::Volume));
        assert_eq!(kind_of("", 0x07, true), Some(Kind::Oem));
        assert_eq!(kind_of("", 0x27, false), Some(Kind::Recovery));
        assert_eq!(kind_of("", 0xDE, false), Some(Kind::Oem));
        assert_eq!(kind_of("", 0x42, false), Some(Kind::Other));
        assert_eq!(kind_of("", 0x83, false), Some(Kind::Other));
        assert_eq!(kind_of("", 0x0F, false), None, "the extended container");
    }

    #[test]
    fn buses_have_names_and_plugged_ones_are_external() {
        assert_eq!(bus(17), ("NVMe", false));
        assert_eq!(bus(7), ("USB", true));
        assert_eq!(bus(11), ("SATA", false));
        assert_eq!(bus(99), ("", false));
    }
}
