#![windows_subsystem = "windows"]
//! rs-mmc: mmc.exe's stand-in (the installer's IFEO Debugger while rs-devices, rs-diskmgmt or rs-events is installed). Windows starts
//! `rs-mmc.exe <mmc's own command line>`, mmc's path first. A console of ours (devmgmt.msc, diskmgmt.msc, eventvwr.msc, by its bare
//! name or in System32) whose program is installed opens in that program, with mmc's command line as it came; everything else, and
//! every error on the way, starts the real mmc past the redirect with the original command line. Either way rs-mmc waits and ends
//! with the exit code of what it started, as mmc would for a caller that waits (`start /wait devmgmt.msc`).
//!
//! It never refuses mmc: there is no window, no question and no state, and nothing here can stop the fall through to mmc but
//! mmc itself failing to start.
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};

/// The consoles that have a program of ours: the `.msc` name, then the program's folder and exe under Program Files.
pub const OURS: [(&str, &str, &str); 3] = [("devmgmt.msc", "rs-devices", "rs-devices.exe"), ("diskmgmt.msc", "rs-diskmgmt", "rs-diskmgmt.exe"), ("eventvwr.msc", "rs-events", "rs-events.exe")];

/// The switches mmc takes that change nothing for our programs: `/s` (no splash), `-32` / `-64` (which mmc). `/a` (author mode, to
/// edit the console) is not here: only the real mmc can do that.
const PLAIN: [&str; 6] = ["/s", "-s", "-32", "-64", "/32", "/64"];

/// What rs-events reads of eventvwr's own arguments (`plugins/rs-events/src/cmdline.rs`): a log, a saved file, a filter.
const EVENTVWR: [&str; 6] = ["/c:", "/l:", "/f:", "-c:", "-l:", "-f:"];

/// A command line split as Windows' programs read it, enough for paths and switches: blanks outside quotes separate, quotes go.
// ponytail: no backslash-before-quote escapes; mmc's arguments are paths and switches, and an odd line only means the real mmc
fn split(line: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    for c in line.chars() {
        match c {
            '"' => (quoted, any) = (!quoted, true),
            ' ' | '\t' if !quoted => {
                if any {
                    out.push(std::mem::take(&mut cur));
                }
                any = false;
            }
            _ => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(cur);
    }
    out
}

/// `line` without its first argument (our own path): mmc's command line as its caller wrote it.
fn after_first(line: &str) -> &str {
    let l = line.trim_start();
    let end = match l.strip_prefix('"') {
        Some(r) => r.find('"').map_or(l.len(), |i| i + 2),
        None => l.find([' ', '\t']).unwrap_or(l.len()),
    };
    l[end..].trim_start()
}

fn is_mmc(a: &str) -> bool {
    let a = a.to_ascii_lowercase();
    a == "mmc" || a.ends_with("mmc.exe") && (a.len() == 7 || a[..a.len() - 7].ends_with(['\\', '/']))
}

/// Which program of ours opens `mmc_line` (mmc's command line, its path first), or None for the real mmc. `system32` is Windows'
/// System32 folder, `pf` the Program Files folder our programs live in, `exists` asks whether a file is there.
pub fn route(mmc_line: &str, system32: &str, pf: &Path, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let args = split(mmc_line);
    let (first, rest) = args.split_first()?;
    if !is_mmc(first) {
        return None;
    }
    let (mut console, mut extra) = (None, Vec::new());
    for a in rest {
        let l = a.to_ascii_lowercase();
        if PLAIN.contains(&l.as_str()) {
            continue;
        }
        if console.is_none() && !l.starts_with(['/', '-']) {
            console = Some(l);
        } else {
            extra.push(l);
        }
    }
    let console = console?;
    let (dir, name) = match console.rfind(['\\', '/']) {
        Some(i) => (&console[..i], &console[i + 1..]),
        None => ("", console.as_str()),
    };
    // a bare name is looked up in System32 by mmc; a path must be Windows' own copy, any other folder holds someone else's console
    let sys = system32.trim_end_matches('\\').to_ascii_lowercase();
    let windows = sys.rsplit_once('\\').map_or(String::new(), |(w, _)| w.to_string());
    if !dir.is_empty() && ![sys.clone(), format!(r"{windows}\syswow64"), format!(r"{windows}\sysnative")].contains(&dir.replace('/', "\\")) {
        return None;
    }
    let &(_, folder, exe) = OURS.iter().find(|(m, _, _)| *m == name)?;
    // any other switch (a remote `/computer:`, `/a`, ..) is mmc's to honour; eventvwr's own are read by rs-events
    if !extra.iter().all(|x| name == "eventvwr.msc" && EVENTVWR.iter().any(|p| x.starts_with(p))) {
        return None;
    }
    let p = pf.join(folder).join(exe);
    exists(&p).then_some(p)
}

/// The exit code of the process `h` once it ends; the handle is closed.
fn wait(h: windows_sys::Win32::Foundation::HANDLE) -> i32 {
    let mut code = 1u32;
    // SAFETY: a process handle of ours, waited on and closed once.
    unsafe {
        WaitForSingleObject(h, INFINITE);
        GetExitCodeProcess(h, &mut code);
        CloseHandle(h);
    }
    code as i32
}

fn main() {
    // SAFETY: the process's own command line, NUL-terminated and never freed.
    let line = unsafe {
        let p = windows_sys::Win32::System::Environment::GetCommandLineW();
        let n = (0..).take_while(|&i| *p.add(i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    };
    let mmc_line = after_first(&line);
    // the installer's smoke start: Windows' own lines always begin with mmc's path, so this one is never mmc's
    if mmc_line == "--version" {
        println!("rs-mmc {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let system32 = format!(r"{root}\System32");
    let mmc = format!(r"{system32}\mmc.exe");
    let pf = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.parent()?.to_path_buf()));
    if let Some(exe) = pf.and_then(|pf| route(mmc_line, &system32, &pf, Path::is_file))
        && let Ok(mut child) = std::process::Command::new(&exe).raw_arg(mmc_line).spawn()
    {
        std::process::exit(child.wait().ok().and_then(|s| s.code()).unwrap_or(0));
    }
    // started by hand (no mmc path first): mmc's path is put in front, as Windows would have
    let first_is_mmc = split(mmc_line).first().is_some_and(|a| is_mmc(a));
    let real = if first_is_mmc { mmc_line.to_string() } else { format!("\"{mmc}\" {mmc_line}") };
    std::process::exit(winrust_common::ifeo::spawn_past(&mmc, &real).map_or(1, wait));
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYS: &str = r"C:\Windows\System32";
    const PF: &str = r"C:\Program Files";

    /// The program a line goes to when all three are installed: its folder, or "mmc".
    fn to(line: &str) -> String {
        route(line, SYS, Path::new(PF), |_| true).map_or("mmc".into(), |p| p.parent().unwrap().file_name().unwrap().to_string_lossy().into_owned())
    }

    #[test]
    fn our_consoles_by_name_or_in_system32_go_to_our_programs() {
        let ours = [
            (r"C:\Windows\system32\mmc.exe devmgmt.msc", "rs-devices"),
            (r#""C:\Windows\system32\mmc.exe" "C:\Windows\system32\devmgmt.msc""#, "rs-devices"),
            (r#""C:\WINDOWS\SYSTEM32\MMC.EXE" "C:\WINDOWS\System32\DEVMGMT.MSC" /s"#, "rs-devices"),
            (r"mmc devmgmt.msc", "rs-devices"),
            (r"mmc.exe /s diskmgmt.msc", "rs-diskmgmt"),
            (r#""C:\Windows\System32\mmc.exe" -32 "C:\Windows\System32\diskmgmt.msc""#, "rs-diskmgmt"),
            (r"C:\Windows\System32\mmc.exe -64 DiskMgmt.msc /S", "rs-diskmgmt"),
            (r#"C:\Windows\system32\mmc.exe "C:\Windows\system32\eventvwr.msc" /s"#, "rs-events"),
            (r#"mmc.exe eventvwr.msc /s "/c:Microsoft-Windows-Kernel-PnP/Configuration""#, "rs-events"),
            (r"mmc.exe eventvwr.msc /l:C:\logs\saved.evtx", "rs-events"),
            (r"C:\Windows\SysWOW64\mmc.exe C:\Windows\SysWOW64\eventvwr.msc", "rs-events"),
            (r"C:\Windows\System32\mmc.exe C:/Windows/System32/devmgmt.msc", "rs-devices"),
            ("mmc.exe\tdevmgmt.msc", "rs-devices"),
        ];
        for (line, want) in ours {
            assert_eq!(to(line), want, "{line}");
        }
    }

    #[test]
    fn everything_else_goes_to_the_real_mmc() {
        let theirs = [
            r"C:\Windows\system32\mmc.exe services.msc",
            r#""C:\Windows\system32\mmc.exe" "C:\Windows\system32\compmgmt.msc" /s"#,
            r"C:\Windows\system32\mmc.exe",
            r"C:\Windows\system32\mmc.exe /s",
            "",
            // the console given as a file in another folder is someone else's
            r#"mmc.exe "D:\My consoles\devmgmt.msc""#,
            r"mmc.exe .\devmgmt.msc",
            r"mmc.exe C:\Windows\System32\sub\diskmgmt.msc",
            r"mmc.exe \\server\share\eventvwr.msc",
            // author mode and a remote computer are mmc's own
            r"mmc.exe devmgmt.msc /a",
            r"mmc.exe /a diskmgmt.msc",
            r"mmc.exe devmgmt.msc /computer=PC2",
            r"mmc.exe eventvwr.msc /computer:PC2",
            // a second console, or ours only as a part of a name
            r"mmc.exe devmgmt.msc services.msc",
            r"mmc.exe mydevmgmt.msc",
            r"mmc.exe devmgmt.msc.bak",
            // not mmc's line at all
            r"notmmc.exe devmgmt.msc",
            r"devmgmt.msc",
        ];
        for line in theirs {
            assert_eq!(to(line), "mmc", "{line}");
        }
    }

    #[test]
    fn a_program_that_is_not_installed_falls_through_to_mmc() {
        let only_devices = |p: &Path| p.ends_with(r"rs-devices\rs-devices.exe");
        assert_eq!(route("mmc.exe devmgmt.msc", SYS, Path::new(PF), only_devices), Some(PathBuf::from(r"C:\Program Files\rs-devices\rs-devices.exe")));
        assert_eq!(route("mmc.exe diskmgmt.msc", SYS, Path::new(PF), only_devices), None);
        assert_eq!(route("mmc.exe eventvwr.msc", SYS, Path::new(PF), only_devices), None);
        assert_eq!(route("mmc.exe devmgmt.msc", SYS, Path::new(PF), |_| false), None);
    }

    #[test]
    fn our_own_path_is_taken_off_the_line_as_it_came() {
        assert_eq!(after_first(r#""C:\Program Files\rs-mmc\rs-mmc.exe" "C:\Windows\system32\mmc.exe" devmgmt.msc"#), r#""C:\Windows\system32\mmc.exe" devmgmt.msc"#);
        assert_eq!(after_first(r"rs-mmc.exe  mmc.exe /s"), "mmc.exe /s");
        assert_eq!(after_first(r#""C:\Program Files\rs-mmc\rs-mmc.exe""#), "");
        assert_eq!(after_first(""), "");
        assert_eq!(split(r#"a "b c" "" d"#), ["a", "b c", "", "d"]);
    }
}
