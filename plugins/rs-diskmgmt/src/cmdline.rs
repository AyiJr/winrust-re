//! The command line. Windows starts us in place of its own Disk Management with the console and its snap-in first:
//! `rs-diskmgmt.exe "C:\Windows\System32\mmc.exe" "C:\Windows\system32\diskmgmt.msc" [/s]`. Those are dropped, and so is anything
//! after them (the console's `/s`, `/a`, `-32`, `-64`): Disk Management takes no arguments of its own. What is left is ours.

/// The switch the copy started by "Run as administrator" gets: it does not hand itself to the window that is closing.
pub const RELAUNCHED: &str = "--relaunched";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Start {
    pub relaunched: bool,
    /// What was not ours and was dropped.
    pub ignored: Vec<String>,
}

fn ends(a: &str, name: &str) -> bool {
    a.trim().trim_matches('"').to_lowercase().ends_with(name)
}

pub fn parse(args: &[String]) -> Start {
    let mut s = Start::default();
    for a in args {
        let a = a.trim();
        if a == RELAUNCHED {
            s.relaunched = true;
        } else if !a.is_empty() && !ends(a, "mmc.exe") && !ends(a, "diskmgmt.msc") {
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
    fn the_console_and_its_snap_in_are_dropped() {
        assert_eq!(p(&[r"C:\Windows\System32\mmc.exe", r"C:\Windows\system32\diskmgmt.msc"]), Start::default());
        assert_eq!(p(&[r#""C:\WINDOWS\System32\MMC.EXE""#, r#""C:\Windows\System32\DiskMgmt.msc""#, "/s"]), Start { relaunched: false, ignored: vec!["/s".into()] });
        assert_eq!(p(&[r"C:\Windows\system32\diskmgmt.msc"]), Start::default(), "a double click on the snap-in");
        assert_eq!(p(&[]), Start::default());
    }

    #[test]
    fn the_relaunch_is_seen_wherever_it_stands() {
        assert!(p(&[RELAUNCHED]).relaunched);
        let s = p(&[r"C:\Windows\System32\mmc.exe", r"C:\Windows\system32\diskmgmt.msc", "/s", "-64", RELAUNCHED]);
        assert_eq!(s, Start { relaunched: true, ignored: vec!["/s".into(), "-64".into()] });
    }
}
