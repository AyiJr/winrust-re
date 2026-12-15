//! The states of the design's "Preview states" on made-up events (`--render`, `--bench`, `--selftest`): no log of this PC is read.
use std::sync::Arc;

use winrust_ui::core::App;

use super::*;
use crate::jobs::Detail;
use crate::values::{KINDS, Kind, Row};

pub const STATES: [&str; 19] = [
    "system",
    "critical",
    "errors-search",
    "nothing-matches",
    "loading",
    "empty",
    "log-search",
    "xml",
    "expanded",
    "expanded-xml",
    "security-locked",
    "admin",
    "security-admin",
    "menu",
    "menu-admin",
    "clear-dialog",
    "cleared",
    "no-selection",
    "denied-menu",
];

const OTHER: [&str; 9] = [
    "Microsoft-Windows-AppModel-Runtime/Admin",
    "Microsoft-Windows-Bits-Client/Operational",
    "Microsoft-Windows-Diagnostics-Performance/Operational",
    "Microsoft-Windows-Kernel-PnP/Configuration",
    "Microsoft-Windows-PowerShell/Operational",
    "Microsoft-Windows-TaskScheduler/Operational",
    "Microsoft-Windows-WindowsUpdateClient/Operational",
    "OpenSSH/Operational",
    "WinRust/Operational",
];

type E = (Kind, &'static str, &'static str, u16, &'static str, &'static str);

const SYSTEM: [E; 14] = [
    (Kind::Error, "2026-12-15 16:02:41", "Service Control Manager", 7031, "The Windows Search service terminated unexpectedly. It has done this 2 time(s). The following corrective action will be taken in 30000 milliseconds: Restart the service.", "SYSTEM"),
    (Kind::Warning, "2026-12-15 15:48:09", "disk", 153, "The IO operation at logical block address 0x1a2f3c40 for Disk 1 (PDO name: \\Device\\00000041) was retried.", "SYSTEM"),
    (Kind::Info, "2026-12-15 15:30:00", "Microsoft-Windows-Kernel-General", 16, "The access history in hive \\??\\C:\\Users\\User\\ntuser.dat was cleared updating 214 keys and creating 18 modified pages.", "SYSTEM"),
    (Kind::Critical, "2026-12-15 09:12:27", "Microsoft-Windows-Kernel-Power", 41, "The system has rebooted without cleanly shutting down first. This error could be caused if the system stopped responding, crashed, or lost power unexpectedly.", "SYSTEM"),
    (Kind::Info, "2026-12-15 09:12:31", "EventLog", 6005, "The Event log service was started.", "SYSTEM"),
    (Kind::Warning, "2026-12-15 09:13:02", "Microsoft-Windows-DNS Client Events", 1014, "Name resolution for the name wpad timed out after none of the configured DNS servers responded.", "NETWORK SERVICE"),
    (Kind::Info, "2026-12-15 09:13:40", "Service Control Manager", 7036, "The WinRust Bar service entered the running state.", "SYSTEM"),
    (Kind::Error, "2026-12-14 23:51:18", "Microsoft-Windows-DistributedCOM", 10016, "The application-specific permission settings do not grant Local Activation permission for the COM Server application with CLSID {2593F8B9-4EAF-457C-B68A-50F6B8EA6B54}.", "User"),
    (Kind::Info, "2026-12-14 22:40:05", "Microsoft-Windows-Kernel-Power", 506, "The system is entering Modern Standby. Reason: Lid.", "SYSTEM"),
    (Kind::Verbose, "2026-12-14 22:40:04", "Microsoft-Windows-Kernel-Power", 566, "The system session has transitioned from 5 to 6. Reason: PolicyChange.", "SYSTEM"),
    (Kind::Warning, "2026-12-14 19:20:33", "Netwtw14", 6062, "Lso was triggered.", "SYSTEM"),
    (Kind::Info, "2026-12-14 18:02:11", "Microsoft-Windows-WindowsUpdateClient", 19, "Installation Successful: Windows successfully installed the following update: 2026-12 Cumulative Update for Windows 11 (KB5072033).", "SYSTEM"),
    (Kind::Error, "2026-12-14 12:44:50", "volmgr", 161, "Dump file creation failed due to error during dump creation.", "SYSTEM"),
    (Kind::Info, "2026-12-13 10:05:00", "Microsoft-Windows-Time-Service", 37, "The time provider NtpClient is currently receiving valid time data from time.windows.com.", "LOCAL SERVICE"),
];

const APPLICATION: [E; 4] = [
    (Kind::Error, "2026-12-15 14:21:07", "Application Error", 1000, "Faulting application name: SearchHost.exe, version: 2126.3104.0.0. Faulting module name: ntdll.dll. Exception code: 0xc0000005.", "User"),
    (Kind::Info, "2026-12-15 13:02:44", "MsiInstaller", 11707, "Product: WinRust -- Installation completed successfully.", "User"),
    (Kind::Warning, "2026-12-15 11:17:20", "ESENT", 642, "Video.UI (12712,D,35) {4DD6F8C1}: The database format feature version 9120 could not be used.", "User"),
    (Kind::Info, "2026-12-14 20:00:01", "Microsoft-Windows-Security-SPP", 16384, "Successfully scheduled Software Protection service for re-start at 2026-12-21T19:00:01Z. Reason: RulesEngine.", "NETWORK SERVICE"),
];

const SECURITY: [E; 3] = [
    (Kind::Info, "2026-12-15 16:10:02", "Microsoft-Windows-Security-Auditing", 4624, "An account was successfully logged on. Logon Type: 5. Account Name: SYSTEM.", "SYSTEM"),
    (Kind::Info, "2026-12-15 16:10:02", "Microsoft-Windows-Security-Auditing", 4672, "Special privileges assigned to new logon. Account Name: SYSTEM.", "SYSTEM"),
    (Kind::Warning, "2026-12-15 09:14:11", "Microsoft-Windows-Security-Auditing", 4625, "An account failed to log on. Account Name: User. Failure Reason: Unknown user name or bad password.", "SYSTEM"),
];

fn local(s: &str) -> Local {
    let n = |a: usize, b: usize| s[a..b].parse::<u16>().unwrap_or(0);
    Local { y: n(0, 4), mo: n(5, 7) as u8, d: n(8, 10) as u8, h: n(11, 13) as u8, mi: n(14, 16) as u8, s: n(17, 19) as u8 }
}

fn rows(data: &[E]) -> Vec<Row> {
    data.iter()
        .enumerate()
        .map(|(i, &(kind, when, src, id, msg, _))| {
            let at = local(when);
            let time = ((((u64::from(at.d) * 24 + u64::from(at.h)) * 60 + u64::from(at.mi)) * 60) + u64::from(at.s)) * 10_000_000;
            Row { src: Arc::from(src), id, kind, time, at, record: 1000 - i as u64, text: Some(msg.into()), ev: None }
        })
        .collect()
}

fn detail(r: &Row, data: &[E], log: &str) -> Detail {
    let i = (1000 - r.record) as usize;
    let user = data[i].5.to_owned();
    let level = r.kind as usize + 1;
    let xml = format!(
        "<Event xmlns=\"http://schemas.microsoft.com/win/2004/08/events/event\">\n  <System>\n    <Provider Name=\"{}\" />\n    <EventID>{}</EventID>\n    <Level>{level}</Level>\n    <TimeCreated SystemTime=\"{}T{}.000Z\" />\n    <Channel>{log}</Channel>\n    <Computer>LIME-PC</Computer>\n    <Security UserID=\"{user}\" />\n  </System>\n  <EventData>\n    <Data>{}</Data>\n  </EventData>\n</Event>",
        r.src,
        r.id,
        r.at.date(),
        r.at.clock(),
        r.text.as_deref().unwrap_or_default()
    );
    Detail { record: r.record, text: r.text.as_deref().unwrap_or_default().to_owned(), user, computer: "LIME-PC".into(), task: t!("Нет", "None", ja: "なし", pt: "Nenhuma", zh: "无").into(), xml }
}

/// The viewer of the design: LIME-PC, its logs, `log` open with its events.
fn viewer(log: &str, admin: bool) -> Viewer {
    let mut v = Viewer::new(&crate::store::Saved::default());
    v.computer = "LIME-PC".into();
    v.admin = admin;
    v.today = Local { y: 2026, mo: 12, d: 15, h: 16, mi: 30, s: 0 };
    v.errors24 = [Some(3), Some(1)];
    v.windows = logs::WINDOWS.iter().map(|p| Log { path: (*p).into(), count: Some(1), denied: *p == "Security" && !admin }).collect();
    v.others = OTHER.iter().map(|p| Log { path: (*p).into(), count: Some(2), denied: false }).collect();
    v.log = LogId::Channel(log.into());
    fill(&mut v, log);
    v
}

fn data(log: &str) -> &'static [E] {
    match log {
        "System" => &SYSTEM,
        "Application" => &APPLICATION,
        "Security" => &SECURITY,
        _ => &[],
    }
}

fn fill(v: &mut Viewer, log: &str) {
    v.m.reset();
    if log == "Security" && !v.admin {
        v.m.phase = Phase::Denied;
        return;
    }
    let rows = rows(data(log));
    let mut counts = [0u64; KINDS];
    for r in &rows {
        counts[r.kind as usize] += 1;
    }
    v.m.counts = Some(counts);
    v.m.more = (rows.len() >= 14).then(|| "<Bookmark/>".to_owned());
    v.m.phase = Phase::Ready;
    v.m.add(rows);
}

/// Selects the event at `i` of the log's data (the design's `sel`).
fn pick(v: &mut Viewer, log: &str, i: usize) {
    let data = data(log);
    if i >= data.len() {
        return;
    }
    v.m.sel = Some(1000 - i as u64);
    v.sync_list();
    if let Some(r) = v.m.selected().cloned() {
        v.detail = Some(detail(&r, data, log));
    }
}

fn search(v: &mut Viewer, q: &str) {
    v.q.set_text(q);
    v.set_search(q);
}

pub fn make(state: &str) -> Viewer {
    let admin = matches!(state, "admin" | "security-admin" | "menu-admin" | "clear-dialog" | "cleared");
    let log = match state {
        "loading" => "Application",
        "empty" => "Setup",
        "security-locked" | "security-admin" | "denied-menu" => "Security",
        _ => "System",
    };
    let mut v = viewer(log, admin);
    match state {
        "critical" => pick(&mut v, log, 3),
        "errors-search" => {
            v.m.level = Level::Errors;
            let keep: Vec<Row> = v.m.rows.iter().filter(|r| Level::Errors.takes(r.kind)).cloned().collect();
            v.m.rows.clear();
            v.m.add(keep);
            search(&mut v, "service");
            pick(&mut v, log, 0);
        }
        "nothing-matches" => {
            v.m.level = Level::Verbose;
            let keep: Vec<Row> = v.m.rows.iter().filter(|r| Level::Verbose.takes(r.kind)).cloned().collect();
            v.m.rows.clear();
            v.m.add(keep);
            search(&mut v, "disk");
        }
        "loading" => {
            v.m.reset();
            v.reading = true;
        }
        "empty" | "no-selection" => {}
        "log-search" => {
            v.lq.set_text("power");
            pick(&mut v, log, 0);
        }
        "security-admin" => pick(&mut v, log, 2),
        "cleared" => {
            v.cleared = true;
            fill(&mut v, "Setup");
        }
        "security-locked" | "denied-menu" => {}
        _ => pick(&mut v, log, 0),
    }
    v.xml = matches!(state, "xml" | "expanded-xml");
    v.big = matches!(state, "expanded" | "expanded-xml");
    v.clicks = match state {
        "menu" | "menu-admin" | "denied-menu" => vec![ID_MORE],
        "clear-dialog" => vec![ID_DEMO_DIALOG],
        _ => Vec::new(),
    };
    v
}

pub fn demo(state: &str) -> Box<dyn App> {
    Box::new(make(state))
}
