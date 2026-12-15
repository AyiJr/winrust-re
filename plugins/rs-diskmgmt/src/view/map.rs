//! The bar of a disk: each partition as wide as its share of the disk (`flex: <w> 1 0` of the mockup, 2 apart), but never under
//! 3 % of it, and unallocated space never under 13 %, so that a 100 MB EFI partition on a 2 TB disk is still there to click.
use crate::layout::{Disk, Key, Kind, Part};

pub const GAP: f32 = 2.0;
const MIN_SHARE: f32 = 0.03;
const MIN_FREE_SHARE: f32 = 0.13;
/// A partition wider than this share has its name and size written in it.
const WIDE: f32 = 0.12;

pub fn share(p: &Part, d: &Disk) -> f32 {
    if d.size == 0 { 0.0 } else { (p.size as f64 / d.size as f64) as f32 }
}

pub fn weights(d: &Disk) -> Vec<f32> {
    d.parts.iter().map(|p| share(p, d).max(if p.kind == Kind::Free { MIN_FREE_SHARE } else { MIN_SHARE })).collect()
}

/// The widths of the segments in `w` DIPs.
pub fn widths(weights: &[f32], w: f32) -> Vec<f32> {
    let sum: f32 = weights.iter().sum();
    let room = (w - GAP * weights.len().saturating_sub(1) as f32).max(0.0);
    weights.iter().map(|x| if sum > 0.0 { room * x / sum } else { 0.0 }).collect()
}

/// The partition's name and size are written inside its segment.
pub fn wide(p: &Part, d: &Disk) -> bool {
    p.kind == Kind::Free || share(p, d) > WIDE
}

/// Unallocated space right after the partition `k`: what it can grow into.
pub fn free_after(d: &Disk, k: Key) -> Option<u64> {
    let i = d.parts.iter().position(|p| p.key == k)?;
    d.parts.get(i + 1).filter(|p| p.kind == Kind::Free).map(|p| p.size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Health, Scheme};
    use crate::size::{GIB, MIB};
    use crate::view::demo;

    fn disk0() -> Disk {
        demo::layout().disks[0].clone()
    }

    #[test]
    fn tiny_partitions_stay_visible_and_big_ones_keep_their_proportion() {
        let d = disk0();
        let w = widths(&weights(&d), 680.0);
        let total: f32 = w.iter().sum::<f32>() + GAP * (w.len() - 1) as f32;
        assert!((total - 680.0).abs() < 0.01, "the segments fill the bar");
        for (p, x) in d.parts.iter().zip(&w) {
            assert!(*x >= 12.0, "{:?} of {} is {x} wide", p.kind, p.size);
        }
        // C (930 GB) against D (800 GB): their widths keep the ratio of their sizes
        let (c, dd) = (w[1], w[2]);
        assert!((c / dd - 930.0 / 800.0).abs() < 0.01);
        // the 100 MB EFI partition is a sliver beside them, but there
        assert!(w[0] < c / 10.0);
    }

    #[test]
    fn a_disk_of_one_partition_is_one_segment_and_an_empty_one_none() {
        let p = Part::free(0, MIB, 10 * GIB);
        let d = Disk { number: 0, model: String::new(), bus: String::new(), external: false, scheme: Scheme::Gpt, size: 10 * GIB, read_only: false, offline: false, health: Health::Healthy, parts: vec![p] };
        assert_eq!(widths(&weights(&d), 300.0), vec![300.0]);
        assert!(widths(&[], 300.0).is_empty());
        let zero = Disk { size: 0, ..d };
        assert_eq!(share(&zero.parts[0], &zero), 0.0);
    }

    #[test]
    fn names_go_inside_wide_segments_and_free_space_follows_its_volume() {
        let d = disk0();
        let wides: Vec<bool> = d.parts.iter().map(|p| wide(p, &d)).collect();
        assert_eq!(wides, [false, true, true, true, false], "EFI, C, D, unallocated, recovery");
        assert_eq!(free_after(&d, d.parts[2].key), Some(d.parts[3].size), "D can grow into what follows it");
        assert_eq!(free_after(&d, d.parts[1].key), None);
        assert_eq!(free_after(&d, d.parts[4].key), None);
    }
}
