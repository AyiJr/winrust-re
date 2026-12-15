//! `--bench`: what reading this machine's registry costs, READ ONLY. It opens keys and reads them as the window does (the subkeys of
//! HKEY_CLASSES_ROOT and of HKEY_LOCAL_MACHINE\SOFTWARE, each with whether it has its own), searches all of HKEY_CURRENT_USER for a
//! text, and measures the memory. Nothing is written, renamed or deleted: only the reading half of `Registry` is called. The report
//! holds numbers only, no names of keys or values.
use std::time::Instant;

use crate::find::{self, Query, Search};
use crate::live::Live;
use crate::reg::Registry;
use crate::view::kids_count;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

pub fn run() -> i32 {
    let r = Live;
    let (ws0, pv0) = winrust_ui::selftest::memory_now();
    let mut out = Vec::new();
    for (label, key) in [("HKEY_CLASSES_ROOT", "HKEY_CLASSES_ROOT"), ("HKEY_LOCAL_MACHINE\\SOFTWARE", "HKEY_LOCAL_MACHINE\\SOFTWARE")] {
        // twice: the first time Windows reads the hive from the disk, the second from its cache
        for pass in ["first", "again"] {
            let t = Instant::now();
            let n = kids_count(&r, key);
            out.push(format!("open {label} ({pass}): {n} subkeys in {:.1} ms", ms(t)));
        }
    }
    let t = Instant::now();
    let vals = r.values("HKEY_CURRENT_USER\\Control Panel\\Desktop").map_or(0, |v| v.len());
    out.push(format!("values of one key: {vals} in {:.2} ms", ms(t)));
    let s = Search::default();
    let q = Query { text: "rs-regedit bench: a text no key holds".into(), keys: true, names: true, data: true };
    let t = Instant::now();
    find::run(&r, &["HKEY_CURRENT_USER"], &q, &s);
    out.push(format!("find over HKEY_CURRENT_USER: {} keys in {:.0} ms, {} hits", s.keys.load(std::sync::atomic::Ordering::Relaxed), ms(t), s.hits().len()));
    let (ws, pv) = winrust_ui::selftest::memory_now();
    out.push(format!("memory: working set {ws0:.1} -> {ws:.1} MB, private {pv0:.1} -> {pv:.1} MB"));
    let text = out.join("\n");
    println!("{text}");
    let _ = std::fs::write(winrust_common::local_file("rs-regedit-bench.txt"), &text);
    0
}
