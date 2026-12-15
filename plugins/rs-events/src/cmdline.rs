//! The command line. Windows starts us in place of its own viewer (the installer's IFEO entry) with that viewer's path first:
//! `rs-events.exe "C:\Windows\System32\eventvwr.exe" <args>`, or through the console, `.. mmc.exe" "..\eventvwr.msc" /s`. Those are
//! dropped; what eventvwr itself takes is read where it is simple:
//!
//! * `/l:<file>` opens a saved `.evtx` (a bare path ending in `.evtx` does too: a double click on one);
//! * `/c:<log>` opens a log of this PC by its name ("System", "Microsoft-Windows-PowerShell/Operational");
//! * `/f:<filter>` is an XPath query (`*[System[EventID=41]]`) or the `<QueryList>` eventvwr saves, of which the first `<Select>` is
//!   used; the level chips are applied within it.
//!
//! Everything else is ignored and named in [`Start::ignored`]: a remote computer (`\\PC`, `/computer:`), `/v:` (a custom view file),
//! `/?`, and what the console passes (`/s`, `/a`, `-32`, `-64`).
use std::path::PathBuf;

use crate::evt::LogId;
use crate::xml::unescape;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Start {
    pub log: Option<LogId>,
    pub filter: Option<String>,
    pub ignored: Vec<String>,
    /// We are the copy "Run as administrator" started: it does not hand itself to the window that is closing.
    pub relaunched: bool,
}

/// The switch the copy started by "Run as administrator" gets.
pub const RELAUNCHED: &str = "--relaunched";

fn ends(a: &str, name: &str) -> bool {
    a.trim_matches('"').to_lowercase().ends_with(name)
}

/// `/x:value` or `-x:value` with a name of `names` (any case): the value, quotes taken off.
fn switch<'a>(a: &'a str, names: &[&str]) -> Option<&'a str> {
    let rest = a.strip_prefix('/').or_else(|| a.strip_prefix('-'))?;
    let (k, v) = rest.split_once(':')?;
    names.iter().any(|n| k.eq_ignore_ascii_case(n)).then(|| v.trim().trim_matches('"'))
}

/// The XPath of a `/f:` value: as it is, or the first `<Select>` of a query list.
pub fn filter_xpath(f: &str) -> Option<String> {
    let f = f.trim();
    if !f.starts_with('<') {
        return (!f.is_empty()).then(|| f.to_owned());
    }
    let lower = f.to_lowercase();
    let open = lower.find("<select")?;
    let body = open + lower[open..].find('>')? + 1;
    let end = body + lower[body..].find("</select>")?;
    let x = unescape(f[body..end].trim());
    (!x.is_empty()).then_some(x)
}

pub fn parse(args: &[String]) -> Start {
    let mut s = Start::default();
    let mut rest: &[String] = args;
    // the viewer we stand in for, or the console with its snap-in
    if rest.first().is_some_and(|a| ends(a, "eventvwr.exe")) {
        rest = &rest[1..];
    } else if rest.first().is_some_and(|a| ends(a, "mmc.exe")) {
        rest = &rest[1..];
        if rest.first().is_some_and(|a| ends(a, "eventvwr.msc")) {
            rest = &rest[1..];
        }
    }
    for a in rest {
        let a = a.trim();
        if a.is_empty() {
            continue;
        }
        if a == RELAUNCHED {
            s.relaunched = true;
        } else if let Some(v) = switch(a, &["l"]) {
            s.log = (!v.is_empty()).then(|| LogId::File(PathBuf::from(v)));
        } else if let Some(v) = switch(a, &["c"]) {
            s.log = (!v.is_empty()).then(|| LogId::Channel(v.to_owned()));
        } else if let Some(v) = switch(a, &["f"]) {
            s.filter = filter_xpath(v);
            if s.filter.is_none() {
                s.ignored.push(a.to_owned());
            }
        } else if !a.starts_with(['/', '-', '\\']) && ends(a, ".evtx") {
            s.log = Some(LogId::File(PathBuf::from(a.trim_matches('"'))));
        } else {
            s.ignored.push(a.to_owned());
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(a: &[&str]) -> Start {
        parse(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn the_viewer_and_the_console_we_stand_in_for_are_dropped() {
        assert_eq!(p(&[r"C:\Windows\System32\eventvwr.exe"]), Start::default());
        assert_eq!(p(&[r#""C:\Windows\System32\EVENTVWR.EXE""#, "/c:Application"]).log, Some(LogId::Channel("Application".into())));
        assert_eq!(p(&[r"C:\Windows\System32\mmc.exe", r"C:\Windows\system32\eventvwr.msc", "/s"]), Start { ignored: vec!["/s".into()], ..Start::default() });
        assert_eq!(p(&[]), Start::default());
    }

    #[test]
    fn a_file_a_log_and_a_filter_are_read() {
        let s = p(&[r"C:\Windows\System32\eventvwr.exe", r"/l:C:\Saved logs\Система 2026.evtx"]);
        assert_eq!(s.log, Some(LogId::File(r"C:\Saved logs\Система 2026.evtx".into())));
        assert_eq!(p(&[r#"/L:"D:\a.evtx""#]).log, Some(LogId::File(r"D:\a.evtx".into())));
        assert_eq!(p(&[r"D:\x\old.EVTX"]).log, Some(LogId::File(r"D:\x\old.EVTX".into())), "a double click on a file");
        assert_eq!(p(&["/c:Microsoft-Windows-PowerShell/Operational"]).log, Some(LogId::Channel("Microsoft-Windows-PowerShell/Operational".into())));
        assert_eq!(p(&["/f:*[System[EventID=41]]"]).filter.as_deref(), Some("*[System[EventID=41]]"));
        let q = r#"/f:<QueryList><Query Id="0" Path="System"><Select Path="System">*[System[(Level=1  or Level=2) and EventID&gt;100]]</Select></Query></QueryList>"#;
        assert_eq!(p(&[q]).filter.as_deref(), Some("*[System[(Level=1  or Level=2) and EventID>100]]"));
    }

    #[test]
    fn what_is_not_understood_is_named_and_not_guessed() {
        let s = p(&[r"\\SERVER", "/v:view.xml", "/?", "/f:<QueryList></QueryList>", "/c:", "--relaunched"]);
        assert_eq!(s.ignored, [r"\\SERVER", "/v:view.xml", "/?", "/f:<QueryList></QueryList>"]);
        assert_eq!((s.log, s.filter, s.relaunched), (None, None, true));
    }
}
