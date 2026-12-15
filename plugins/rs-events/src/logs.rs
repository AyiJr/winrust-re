//! The list at the left: the four Windows logs first, then the logs of applications and services by name. A PC has over a thousand
//! logs and most have never been written to: the list shows those that hold something, and the box above it finds any of them.
use crate::evt::{self, LogId};
use crate::values::short;

pub const WINDOWS: [&str; 4] = ["System", "Application", "Security", "Setup"];

/// A log as the PC reports it. `count` is none when it could not be asked (no rights, a trace that does not say).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Log {
    pub path: String,
    pub count: Option<u64>,
    pub denied: bool,
}

/// Every log of the PC with what it holds. Takes a while: a worker's job.
pub fn read() -> Vec<Log> {
    let mut v: Vec<Log> = evt::channels().unwrap_or_default().into_iter().filter(|p| !WINDOWS.contains(&p.as_str())).map(|path| {
        let c = evt::count(&LogId::Channel(path.clone()));
        Log { path, denied: c == Err(5), count: c.ok() }
    }).collect();
    sort(&mut v);
    v
}

pub fn sort(v: &mut [Log]) {
    v.sort_by_cached_key(|l| (name(&l.path).to_lowercase(), l.path.to_lowercase()));
}

/// The name in the list ("Kernel-PnP") and the small grey part after it ("Configuration"; nothing for the usual "Operational").
pub fn parts(path: &str) -> (&str, &str) {
    match short(path).split_once('/') {
        Some((n, "Operational")) => (n, ""),
        Some((n, t)) => (n, t),
        None => (short(path), ""),
    }
}

fn name(path: &str) -> &str {
    parts(path).0
}

/// What a log is called in a sentence.
pub fn title(log: &LogId) -> String {
    match log {
        LogId::Channel(c) => match c.as_str() {
            "System" => t!("Система", "System", ja: "システム", pt: "Sistema", zh: "系统").into(),
            "Application" => t!("Приложение", "Application", ja: "アプリケーション", pt: "Aplicativo", zh: "应用程序").into(),
            "Security" => t!("Безопасность", "Security", ja: "セキュリティ", pt: "Segurança", zh: "安全").into(),
            "Setup" => t!("Установка", "Setup", ja: "セットアップ", pt: "Instalação", zh: "安装").into(),
            _ => short(c).into(),
        },
        LogId::File(p) => p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned()),
    }
}

/// The log's name as part of a file name.
pub fn file_stem(log: &LogId) -> String {
    let t = title(log);
    let t = t.strip_suffix(".evtx").unwrap_or(&t);
    t.chars().map(|c| if c.is_control() || "<>:\"/\\|?* ".contains(c) { '-' } else { c }).collect()
}

/// The logs shown for the words in the box (any part of the name, as shown or in full).
pub fn find<'a>(logs: &'a [Log], words: &str) -> Vec<&'a Log> {
    let q = words.trim().to_lowercase();
    logs.iter().filter(|l| if q.is_empty() { l.denied || l.count.is_some_and(|n| n > 0) } else { l.path.to_lowercase().contains(&q) }).collect()
}

/// Whether one of the four is meant by the words.
pub fn windows_match(path: &str, words: &str) -> bool {
    let q = words.trim().to_lowercase();
    q.is_empty() || path.to_lowercase().contains(&q) || title(&LogId::Channel(path.into())).to_lowercase().contains(&q)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log(path: &str, count: Option<u64>) -> Log {
        Log { path: path.into(), count, denied: false }
    }

    #[test]
    fn the_list_is_by_name_shows_what_holds_something_and_finds_everything() {
        let mut v = vec![log("Windows PowerShell", Some(4)), log("Microsoft-Windows-Kernel-PnP/Device", Some(0)), log("Microsoft-Windows-Kernel-PnP/Configuration", Some(7)), log("OpenSSH/Operational", Some(1)), log("Microsoft-Windows-DNS-Client/Operational", Some(0)), log("Some/Trace", None), Log { path: "Locked".into(), count: None, denied: true }];
        sort(&mut v);
        let names = |w: &str| find(&v, w).iter().map(|l| l.path.clone()).collect::<Vec<_>>();
        assert_eq!(names(""), ["Microsoft-Windows-Kernel-PnP/Configuration", "Locked", "OpenSSH/Operational", "Windows PowerShell"]);
        assert_eq!(names(" kernel-pnp "), ["Microsoft-Windows-Kernel-PnP/Configuration", "Microsoft-Windows-Kernel-PnP/Device"], "an empty log is found by its name");
        assert_eq!(names("microsoft-windows-dns"), ["Microsoft-Windows-DNS-Client/Operational"]);
        assert!(names("нет").is_empty());
        assert!(windows_match("System", "сист") && windows_match("System", "SYS") && !windows_match("System", "app"));
    }

    #[test]
    fn a_log_has_a_short_name_and_a_tag() {
        assert_eq!(parts("Microsoft-Windows-Bits-Client/Operational"), ("Bits-Client", ""));
        assert_eq!(parts("Microsoft-Windows-AppModel-Runtime/Admin"), ("AppModel-Runtime", "Admin"));
        assert_eq!(parts("Windows PowerShell"), ("Windows PowerShell", ""));
        assert_eq!(file_stem(&LogId::Channel("Microsoft-Windows-Kernel-PnP/Configuration".into())), "Kernel-PnP-Configuration");
        assert_eq!(file_stem(&LogId::File(r"C:\a b\old log.evtx".into())), "old-log");
    }
}
