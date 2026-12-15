//! `--bench logs [report.txt]`: what reading this PC's logs costs, read only (nothing is written to a log or cleared). The report holds
//! numbers only, never what an event says. Every other `--bench` is the toolkit's, on the made-up window.
use std::time::Instant;

use crate::evt::{Cancel, LogId};
use crate::jobs;
use crate::query::{self, Level};
use crate::values::Row;

pub fn cli(args: &[String]) -> Option<u32> {
    let at = args.iter().position(|a| a == "--bench")?;
    if args.get(at + 1).map(String::as_str) != Some("logs") {
        return None;
    }
    let out = args.get(at + 2).cloned().unwrap_or_else(|| std::env::temp_dir().join("rs-events-bench.txt").to_string_lossy().into_owned());
    let report = run();
    let ok = std::fs::write(&out, &report).is_ok();
    Some(u32::from(!ok))
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// The first screen of a log, the whole first page, and the count of its levels.
fn first_rows(log: &str, out: &mut String) {
    let id = LogId::Channel(log.into());
    let cancel = Cancel::default();
    let t = Instant::now();
    let mut first: Option<(f64, usize)> = None;
    let mut n = 0;
    let r = jobs::read_page(&id, "*", Level::All, None, &cancel, &mut |rows| {
        n += rows.len();
        if first.is_none() && !rows.is_empty() {
            first = Some((ms(t), rows.len()));
        }
    });
    let page = ms(t);
    let (fr, fn_) = first.unwrap_or((page, 0));
    out.push_str(&format!("{log}: first {fn_} rows in {fr:.1} ms, page of {n} in {page:.1} ms, more: {}\n", r.as_ref().is_ok_and(Option::is_some)));
    let t = Instant::now();
    let c = jobs::count_levels(&id, "*", &cancel);
    out.push_str(&format!("{log}: levels of the whole log counted in {:.1} ms ({} events)\n", ms(t), c.map_or(0, |c| c.iter().sum::<u64>())));
    let t = Instant::now();
    let e = jobs::errors24(log);
    out.push_str(&format!("{log}: errors of 24 hours in {:.1} ms ({})\n", ms(t), e.unwrap_or(0)));
}

/// The texts of a first screen (what the window asks for once the rows are there).
fn texts(log: &str, out: &mut String) {
    let id = LogId::Channel(log.into());
    let cancel = Cancel::default();
    let mut rows: Vec<Row> = Vec::new();
    let _ = jobs::read_page(&id, "*", Level::All, None, &cancel, &mut |r| rows.extend(r));
    let mut p = crate::publishers::Publishers::default();
    let t = Instant::now();
    let mut chars = 0;
    for r in rows.iter().take(query::FIRST) {
        if let Some(ev) = &r.ev {
            chars += p.text(ev, &r.src, r.id).len();
        }
    }
    out.push_str(&format!("{log}: texts of the first {} rows in {:.1} ms (cold publishers; {chars} characters)\n", rows.len().min(query::FIRST), ms(t)));
    let t = Instant::now();
    for r in rows.iter().take(query::FIRST) {
        if let Some(ev) = &r.ev {
            let _ = p.text(ev, &r.src, r.id);
        }
    }
    out.push_str(&format!("{log}: the same again in {:.1} ms (publishers kept open)\n", ms(t)));
}

/// 10 000 events held as the window holds them: pages one after the other, over the logs that have them.
fn memory(out: &mut String) {
    let before = winrust_ui::selftest::memory_now();
    let mut rows: Vec<Row> = Vec::new();
    let t = Instant::now();
    for log in ["System", "Application", "Microsoft-Windows-PowerShell/Operational", "Setup"] {
        let id = LogId::Channel(log.into());
        let cancel = Cancel::default();
        let mut after: Option<String> = None;
        while rows.len() < 10_000 {
            let r = jobs::read_page(&id, "*", Level::All, after.as_deref(), &cancel, &mut |r| rows.extend(r));
            match r {
                Ok(Some(b)) => after = Some(b),
                _ => break,
            }
        }
        if rows.len() >= 10_000 {
            break;
        }
    }
    let took = ms(t);
    let now = winrust_ui::selftest::memory_now();
    out.push_str(&format!("{} events read in {took:.0} ms; memory {:.1} -> {:.1} MB (working set), {:.1} -> {:.1} MB (private)\n", rows.len(), before.0, now.0, before.1, now.1));
    drop(rows);
}

fn run() -> String {
    let mut out = String::from("rs-events --bench logs (read only)\n");
    let t = Instant::now();
    let (win, others) = jobs::all_logs();
    let shown = crate::logs::find(&others, "").len();
    out.push_str(&format!("list of all logs: {} logs ({} shown, the rest empty or unreadable), {} Windows logs, in {:.0} ms\n", others.len() + win.len(), shown, win.len(), ms(t)));
    for log in ["System", "Application"] {
        first_rows(log, &mut out);
    }
    texts("System", &mut out);
    memory(&mut out);
    let x = query::xpath(Level::Errors, None, None);
    let t = Instant::now();
    let cancel = Cancel::default();
    let mut n = 0;
    let _ = jobs::read_page(&LogId::Channel("System".into()), &x, Level::Errors, None, &cancel, &mut |r| n += r.len());
    out.push_str(&format!("System, errors only (XPath): {n} rows in {:.1} ms\n", ms(t)));
    out
}
