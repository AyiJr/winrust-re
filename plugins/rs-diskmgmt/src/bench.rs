//! `--bench layout [report.txt]`: what reading this PC's disks costs, read only (the Storage API is only queried). The report holds
//! times, counts and memory, never a disk's model, serial, label or size. Every other `--bench` is the toolkit's, on the made-up disks.
use std::time::Instant;

use crate::jobs;

pub fn cli(args: &[String]) -> Option<u32> {
    let at = args.iter().position(|a| a == "--bench")?;
    if args.get(at + 1).map(String::as_str) != Some("layout") {
        return None;
    }
    let out = args.get(at + 2).cloned().unwrap_or_else(|| std::env::temp_dir().join("rs-diskmgmt-bench.txt").to_string_lossy().into_owned());
    let ok = std::fs::write(&out, run()).is_ok();
    Some(u32::from(!ok))
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn run() -> String {
    let mut out = String::new();
    let before = winrust_ui::selftest::memory_now();
    // the first reading, as the window does it: a thread of its own, COM, the connection, three queries
    let t = Instant::now();
    let first = std::thread::spawn(jobs::read_layout).join().unwrap_or_else(|_| Err("panicked".into()));
    let cold = ms(t);
    match &first {
        Ok(l) => {
            let parts = l.parts().count();
            let vols = l.parts().filter(|p| p.is_volume()).count();
            out.push_str(&format!("first full layout (thread, COM, connect, read): {cold:.1} ms; {} disks, {parts} partitions, {vols} volumes\n", l.disks.len()));
        }
        Err(e) => out.push_str(&format!("first full layout failed after {cold:.1} ms: {} characters of error\n", e.len())),
    }
    let mut warm = Vec::new();
    for _ in 0..5 {
        let t = Instant::now();
        let _ = std::thread::spawn(jobs::read_layout).join();
        warm.push(ms(t));
    }
    warm.sort_by(f64::total_cmp);
    out.push_str(&format!("again, 5 times: median {:.1} ms, best {:.1} ms, worst {:.1} ms\n", warm[2], warm[0], warm[4]));
    let after = winrust_ui::selftest::memory_now();
    out.push_str(&format!("memory (working set / private, MB): {:.1} / {:.1} before, {:.1} / {:.1} after the readings\n", before.0, before.1, after.0, after.1));
    out
}
