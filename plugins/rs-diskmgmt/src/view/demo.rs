//! The states of the design's "Preview states" on the mockup's made-up disks (`--render`, `--bench`, `--selftest`): no disk of this PC
//! is read. Dark or light, the language and the maximized window come from the render's own options.
use winrust_ui::core::App;

use super::dialog::{Dlg, DlgKind};
use super::*;
use crate::layout::{Health, Holds, Scheme};
use crate::size::{GIB, MIB};

pub const STATES: [&str; 16] = [
    "data",
    "system",
    "efi",
    "recovery",
    "unallocated",
    "external",
    "resize",
    "resize-shrink",
    "delete",
    "delete-confirmed",
    "letter",
    "label",
    "format",
    "new-volume",
    "progress",
    "not-elevated",
];

fn gb(x: f64) -> u64 {
    ((x * GIB as f64) as u64) / MIB * MIB
}

#[allow(clippy::too_many_arguments)]
fn part(disk: u32, offset: u64, size: u64, kind: Kind, letter: Option<char>, label: &str, fs: &str, used: Option<u64>) -> Part {
    Part {
        key: Key { disk, offset },
        size,
        kind,
        number: 0,
        letter,
        label: label.to_owned(),
        fs: fs.to_owned(),
        used,
        guid: letter.map_or(String::new(), |l| format!("\\\\?\\Volume{{demo-{l}}}\\")),
        holds: Holds::default(),
        health: Health::Healthy,
    }
}

/// A disk whose partitions follow each other from 1 MiB.
/// A partition of the seed: size, kind, letter, label, file system, used.
type Spec<'a> = (u64, Kind, Option<char>, &'a str, &'a str, Option<u64>);

fn disk(number: u32, model: &str, bus: &str, external: bool, scheme: Scheme, size: u64, spec: Vec<Spec>) -> Disk {
    let mut at = MIB;
    let mut parts = Vec::new();
    for (i, (sz, kind, letter, label, fs, used)) in spec.into_iter().enumerate() {
        let mut p = if kind == Kind::Free { Part::free(number, at, sz) } else { part(number, at, sz, kind, letter, label, fs, used) };
        p.number = if kind == Kind::Free { 0 } else { i as u32 + 1 };
        at += sz;
        parts.push(p);
    }
    Disk { number, model: model.to_owned(), bus: bus.to_owned(), external, scheme, size, read_only: false, offline: false, health: Health::Healthy, parts }
}

/// The mockup's two disks.
pub fn layout() -> Layout {
    let v = Kind::Volume;
    let mut d0 = disk(
        0,
        "Samsung SSD 990 PRO 2TB",
        "NVMe",
        false,
        Scheme::Gpt,
        gb(1863.0),
        vec![
            (gb(0.1), Kind::Efi, None, "", "FAT32", Some(gb(0.03))),
            (gb(930.0), v, Some('C'), "Windows", "NTFS", Some(gb(518.0))),
            (gb(800.0), v, Some('D'), "Data", "NTFS", Some(gb(444.0))),
            (gb(132.0), Kind::Free, None, "", "", None),
            (gb(0.9), Kind::Recovery, None, "", "NTFS", None),
        ],
    );
    d0.parts[0].holds.system = true;
    d0.parts[1].holds = Holds { windows: true, this_program: true, page_file: true, hibernation: true, ..Holds::default() };
    let d1 = disk(1, "WD Elements 2621", "USB", true, Scheme::Mbr, gb(931.0), vec![(gb(600.0), v, Some('E'), "Backup", "exFAT", Some(gb(390.0))), (gb(331.0), v, Some('F'), "Media", "NTFS", Some(gb(243.0)))]);
    Layout { disks: vec![d0, d1], taken: vec!['C', 'D', 'E', 'F'] }
}

fn at(v: &View, disk: u32, i: usize) -> Key {
    v.layout.disks[disk as usize].parts[i].key
}

fn dialog(v: &mut View, kind: DlgKind) {
    let p = v.selected().cloned().expect("a selection");
    let d = v.layout.disk(p.key.disk).cloned().expect("its disk");
    let after = map::free_after(&d, p.key).unwrap_or(0);
    let mut dlg = Dlg::new(kind, p, d, after, v.layout.free_letters());
    if kind == DlgKind::Resize {
        // what Windows would answer for D: down to a little over what it holds, up into the space after it
        dlg.set_bounds(Ok((gb(452.6), dlg.part.size + after)));
    }
    v.dlg = Some(dlg);
}

pub fn make(state: &str) -> View {
    let mut v = View::new();
    v.layout = layout();
    v.phase = Phase::Ready;
    v.admin = state != "not-elevated";
    let sel = match state {
        "system" => at(&v, 0, 1),
        "efi" => at(&v, 0, 0),
        "recovery" => at(&v, 0, 4),
        "unallocated" | "new-volume" => at(&v, 0, 3),
        "external" => at(&v, 1, 0),
        _ => at(&v, 0, 2),
    };
    v.sel = Some(sel);
    match state {
        "resize" => dialog(&mut v, DlgKind::Resize),
        "resize-shrink" => {
            dialog(&mut v, DlgKind::Resize);
            let d = v.dlg.as_mut().unwrap();
            d.set_gb(620);
            d.confirm.set_text("D");
        }
        "delete" => dialog(&mut v, DlgKind::Delete),
        "delete-confirmed" => {
            dialog(&mut v, DlgKind::Delete);
            v.dlg.as_mut().unwrap().confirm.set_text("D");
        }
        "letter" => {
            dialog(&mut v, DlgKind::Letter);
            v.dlg.as_mut().unwrap().letter = Some('M');
        }
        "label" => dialog(&mut v, DlgKind::Label),
        "format" => dialog(&mut v, DlgKind::Format),
        "new-volume" => {
            dialog(&mut v, DlgKind::New);
            let d = v.dlg.as_mut().unwrap();
            d.set_gb(100);
            d.letter = Some('G');
            d.text.set_text("Games");
        }
        "progress" => {
            let p = v.selected().cloned().unwrap();
            v.op = Some(Running { text: texts::doing_shrink(&View::name(&p)), pct: 34, at: p.key, op: crate::ops::Op::Resize { size: gb(620.0) } });
        }
        _ => {}
    }
    v
}

pub fn demo(state: &str) -> Box<dyn App> {
    Box::new(make(state))
}
