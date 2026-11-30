//! The programs of the classic uninstall list (HKLM 64/32-bit and HKCU `...\CurrentVersion\Uninstall`): reading them, starting a
//! program's own uninstaller, and finding which entry belongs to an app that is only known by its shortcut. Shared by WinRust
//! Settings (its Apps page) and the bar's Start launcher ("Uninstall" in an app's menu).
use crate::reg;

#[derive(Clone, Debug, Default)]
pub struct Program {
    pub name: String,
    pub version: String,
    pub publisher: String,
    /// The command line the program registered to remove itself.
    pub uninstall: String,
    /// What the installer says the program takes (`EstimatedSize`, KB; 0: it does not say).
    pub size_kb: u64,
    /// When it was installed (`InstallDate`, "YYYYMMDD"): year, month, day.
    pub date: Option<(u32, u32, u32)>,
    /// `InstallLocation`: the folder it was put in ("" when the installer does not say).
    pub location: String,
    /// `DisplayIcon` as written (a file, maybe in quotes and with `,index`).
    pub icon: String,
}

/// An `InstallDate` ("20260721") as year, month, day.
#[must_use]
pub fn install_date(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.trim();
    if s.len() != 8 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (y, m, d) = (s[..4].parse().ok()?, s[4..6].parse().ok()?, s[6..].parse().ok()?);
    ((1..=12).contains(&m) && (1..=31).contains(&d) && y > 1980).then_some((y, m, d))
}

/// `%NAME%` replaced by the variable's value (a REG_EXPAND_SZ as stored); unknown names stay as they are.
fn expand(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        match tail.find('%').and_then(|j| std::env::var(&tail[..j]).ok().map(|v| (j, v))) {
            Some((j, v)) => {
                out.push_str(&v);
                rest = &tail[j + 1..];
            }
            None => {
                out.push('%');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The programs of the classic list, by name; components and updates are left out.
#[must_use]
pub fn programs() -> Vec<Program> {
    let base = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
    let wow = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
    let mut out: Vec<Program> = vec![];
    for (root, path) in [("HKLM", base), ("HKLM", wow), ("HKCU", base)] {
        for sub in reg::subkeys(&format!(r"{root}\{path}")) {
            let key = format!(r"{root}\{path}\{sub}");
            let text = |n: &str| reg::get_text(&key, n).map(|v| expand(&v));
            let Some(name) = text("DisplayName").filter(|n| !n.trim().is_empty()) else { continue };
            let Some(cmd) = text("UninstallString").filter(|c| !c.trim().is_empty()) else { continue };
            if reg::get_dword(&key, "SystemComponent") == Some(1) || text("ParentKeyName").is_some() {
                continue;
            }
            if !out.iter().any(|a| a.name == name) {
                out.push(Program {
                    version: text("DisplayVersion").unwrap_or_default(),
                    publisher: text("Publisher").unwrap_or_default(),
                    name,
                    uninstall: cmd,
                    size_kb: u64::from(reg::get_dword(&key, "EstimatedSize").unwrap_or(0)),
                    date: text("InstallDate").and_then(|d| install_date(&d)),
                    location: text("InstallLocation").unwrap_or_default(),
                    icon: text("DisplayIcon").unwrap_or_default(),
                });
            }
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

/// Starts a program's own uninstaller (the command line it registered, as Windows' own list does).
pub fn run(cmd: &str) -> bool {
    use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*};
    unsafe {
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = size_of::<STARTUPINFOW>() as u32;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let mut line = crate::wide(cmd);
        if CreateProcessW(std::ptr::null(), line.as_mut_ptr(), std::ptr::null(), std::ptr::null(), 0, 0, std::ptr::null(), std::ptr::null(), &si, &mut pi) == 0 {
            return false;
        }
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
        true
    }
}

// ---- which entry belongs to an app ----

/// What an app's shortcut leads to among the uninstall entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// Exactly this one (an index into the list).
    One(usize),
    /// Two or more fit equally well: the user chooses.
    Several,
    /// None does.
    None,
}

/// A path as it is compared: no quotes, `\` only, no closing `\`, lower case.
fn norm(p: &str) -> String {
    p.trim().trim_matches('"').replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// The file `DisplayIcon` names: without quotes and without `,index`.
fn icon_file(s: &str) -> String {
    let s = s.trim();
    let s = match s.rsplit_once(',') {
        Some((f, i)) if i.trim().trim_start_matches('-').bytes().all(|b| b.is_ascii_digit()) && !i.trim().is_empty() => f,
        _ => s,
    };
    norm(s)
}

/// The program a command line runs: the first word, or what stands in quotes, or up to the first ".exe".
fn command_exe(cmd: &str) -> String {
    let c = cmd.trim();
    if let Some(r) = c.strip_prefix('"') {
        return norm(r.split('"').next().unwrap_or(""));
    }
    match c.to_lowercase().find(".exe") {
        Some(i) => norm(&c[..i + 4]),
        None => norm(c.split_whitespace().next().unwrap_or("")),
    }
}

fn folder_of(file: &str) -> &str {
    file.rsplit_once('\\').map_or("", |f| f.0)
}

/// A folder that is the app's own and not a place that holds many (`C:\`, `C:\Program Files`, Windows' own folders): at least two
/// levels down.
fn own_folder(dir: &str) -> bool {
    dir.split('\\').filter(|c| !c.is_empty()).count() >= 3 && !dir.ends_with(r"\windows") && !dir.contains(r"\windows\")
}

fn inside(file: &str, dir: &str) -> bool {
    file.len() > dir.len() && file.starts_with(dir) && file.as_bytes()[dir.len()] == b'\\'
}

/// Letters and digits (and the signs that tell Notepad from Notepad++) of a name, lower case.
fn name_key(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric() || matches!(c, '+' | '#')).flat_map(char::to_lowercase).collect()
}

/// The entry of the uninstall list that belongs to the app whose shortcut leads to `target` (an exe's path) and which is named
/// `name` in the Start menu. In order: the entry's icon is that exe; the app lies in the entry's install folder; in the folder
/// of the entry's icon or of its uninstaller (the nearest folder wins); the entry's name is the app's. The first step that
/// finds anything decides: one entry is the answer, more than one is [`Found::Several`].
#[must_use]
pub fn find(programs: &[Program], target: &str, name: &str) -> Found {
    let target = norm(target);
    let pick = |hits: Vec<(usize, usize)>| -> Option<Found> {
        let best = hits.iter().map(|h| h.1).max()?;
        let mut ids: Vec<usize> = hits.into_iter().filter(|h| h.1 == best).map(|h| h.0).collect();
        ids.dedup();
        Some(if ids.len() == 1 { Found::One(ids[0]) } else { Found::Several })
    };
    let each = |f: &dyn Fn(&Program) -> Option<usize>| -> Vec<(usize, usize)> { programs.iter().enumerate().filter_map(|(i, p)| f(p).map(|l| (i, l))).collect() };
    if !target.is_empty() {
        let exact = each(&|p| (!p.icon.is_empty() && icon_file(&p.icon) == target).then_some(0));
        let lived = each(&|p| {
            let dir = norm(&p.location);
            (own_folder(&dir) && inside(&target, &dir)).then_some(dir.len())
        });
        let near = each(&|p| {
            [icon_file(&p.icon), command_exe(&p.uninstall)].iter().map(|f| folder_of(f)).filter(|d| own_folder(d) && inside(&target, d)).map(str::len).max()
        });
        for hits in [exact, lived, near] {
            if let Some(f) = pick(hits) {
                return f;
            }
        }
    }
    let key = name_key(name);
    if key.chars().count() >= 3 {
        let same = each(&|p| (name_key(&p.name) == key).then_some(1));
        let longer = each(&|p| (key.chars().count() >= 4 && name_key(&p.name).starts_with(&key)).then_some(0));
        for hits in [same, longer] {
            if let Some(f) = pick(hits) {
                return f;
            }
        }
    }
    Found::None
}

/// The exes of WinRust itself: the shell's parts are not apps to remove one by one (WinRust has its own uninstaller).
const OWN: [&str; 19] = [
    "topbar.exe", "reshell.exe", "rs-shell.exe", "rust-explorer.exe", "rust-settings.exe", "rs-term.exe", "photoview.exe", "winrust-disk.exe", "wiztree.exe",
    "rs-du.exe", "rs.exe", "rs-launcher.exe", "purge.exe", "debloat.exe", "winrust.exe", "plugin-launcher.exe", "rtaskmgr-win32.exe", "task manager.exe", "reshell-service.exe",
];

/// The file is a part of WinRust.
#[must_use]
pub fn is_own(exe: &str) -> bool {
    let n = norm(exe);
    OWN.contains(&n.rsplit('\\').next().unwrap_or(""))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prog(name: &str, location: &str, icon: &str, uninstall: &str) -> Program {
        Program { name: name.into(), location: location.into(), icon: icon.into(), uninstall: uninstall.into(), ..Program::default() }
    }

    fn list() -> Vec<Program> {
        vec![
            prog("Alpha Editor", r"C:\Program Files\Alpha", "", r#""C:\Program Files\Alpha\unins000.exe" /SILENT"#),
            prog("Beta Player", "", r#""C:\Tools\Beta\player.exe",0"#, r"C:\Tools\Beta\uninst.exe"),
            prog("Gamma Suite", "", "", r#"MsiExec.exe /X{11111111-2222-3333-4444-555555555555}"#),
            prog("Delta", r"C:\Program Files", "", r"C:\Windows\System32\msiexec.exe /x {1}"),
            prog("Epsilon Draw", "", "", r#""D:\Apps\Epsilon\bin\setup.exe" /remove"#),
            prog("Zeta Mail", r"C:\Apps\Zeta", "", ""),
            prog("Zeta Mail Beta", r"C:\Apps\Zeta", "", ""),
        ]
    }

    #[test]
    fn the_exact_folder_of_the_install_location_finds_its_entry() {
        assert_eq!(find(&list(), r"C:\Program Files\Alpha\bin\alpha.exe", "Alpha"), Found::One(0));
        assert_eq!(find(&list(), r"c:\program files\ALPHA\alpha.exe", "whatever"), Found::One(0), "case does not matter");
    }

    #[test]
    fn a_location_that_holds_many_apps_is_not_a_match() {
        // "Delta" says C:\Program Files: that is nobody's own folder
        assert_eq!(find(&list(), r"C:\Program Files\Other\other.exe", "Other"), Found::None);
    }

    #[test]
    fn the_display_icon_names_the_exe() {
        assert_eq!(find(&list(), r"C:\Tools\Beta\player.exe", "Anything"), Found::One(1));
        // ... and its folder counts as well
        assert_eq!(find(&list(), r"C:\Tools\Beta\sub\helper.exe", "Anything"), Found::One(1));
    }

    #[test]
    fn the_uninstallers_folder_finds_the_app() {
        assert_eq!(find(&list(), r"D:\Apps\Epsilon\bin\epsilon.exe", "x"), Found::One(4));
        assert_eq!(find(&list(), r"C:\Windows\System32\notepad.exe", "Notepad"), Found::None, "msiexec's folder is the system's");
    }

    #[test]
    fn without_a_path_the_name_decides() {
        assert_eq!(find(&list(), "", "gamma suite"), Found::One(2));
        assert_eq!(find(&list(), r"C:\Odd\place\app.exe", "Gamma  Suite"), Found::One(2), "spaces and case do not matter");
        assert_eq!(find(&list(), "", "Epsilon"), Found::One(4), "a shortcut named for the start of the entry's name");
        assert_eq!(find(&list(), "", "Nothing like it"), Found::None);
        assert_eq!(find(&list(), "", "Ep"), Found::None, "two letters say nothing");
    }

    #[test]
    fn two_entries_that_fit_equally_are_left_to_the_user() {
        assert_eq!(find(&list(), r"C:\Apps\Zeta\zeta.exe", "Zeta Mail"), Found::Several);
        assert_eq!(find(&list(), "", "Zeta"), Found::Several);
        // a nearer folder beats a wider one
        let mut l = list();
        l.push(prog("Zeta Plugin", r"C:\Apps\Zeta\plugin", "", ""));
        assert_eq!(find(&l, r"C:\Apps\Zeta\plugin\p.exe", "p"), Found::One(7));
    }

    #[test]
    fn the_icon_of_the_exact_exe_beats_a_shared_location() {
        let l = vec![prog("Suite", r"C:\Apps\Suite", "", ""), prog("Suite Tool", r"C:\Apps\Suite", r"C:\Apps\Suite\tool.exe,2", "")];
        assert_eq!(find(&l, r"C:\Apps\Suite\tool.exe", "Tool"), Found::One(1));
        assert_eq!(find(&l, r"C:\Apps\Suite\main.exe", "Main"), Found::Several);
    }

    #[test]
    fn command_lines_and_icons_are_read_the_way_windows_writes_them() {
        assert_eq!(command_exe(r#""C:\A B\u.exe" /x"#), r"c:\a b\u.exe");
        assert_eq!(command_exe(r"C:\A B\u.exe /x"), r"c:\a b\u.exe");
        assert_eq!(command_exe("MsiExec.exe /X{1}"), "msiexec.exe");
        assert_eq!(icon_file(r#""C:\a\b.exe",-3"#), r"c:\a\b.exe");
        assert_eq!(icon_file(r"C:\a\b.ico"), r"c:\a\b.ico");
    }

    #[test]
    fn winrusts_own_parts_are_known_by_file() {
        assert!(is_own(r"C:\Program Files\WinRust\topbar.exe") && is_own(r"c:\x\Rust-Settings.exe") && is_own("RS-TERM.EXE"));
        assert!(!is_own(r"C:\Program Files\Other\topbar-clone.exe"));
    }

    #[test]
    fn install_dates() {
        assert_eq!(install_date("20260721"), Some((2026, 7, 21)));
        assert_eq!(install_date("2026-07-21"), None);
        assert_eq!(install_date("20261321"), None);
    }

    #[test]
    fn variables_in_a_value_are_expanded() {
        // SAFETY: the test names its own variable.
        unsafe { std::env::set_var("WINRUST_UNINSTALL_TEST", r"C:\Zed") };
        assert_eq!(expand(r"%WINRUST_UNINSTALL_TEST%\x.exe"), r"C:\Zed\x.exe");
        assert_eq!(expand("100% sure %NO_SUCH_VAR_WINRUST%"), "100% sure %NO_SUCH_VAR_WINRUST%");
    }

    #[test]
    fn the_machines_list_reads() {
        // a read of the registry: a Windows machine has something in it, and every entry has its name and command
        for p in programs() {
            assert!(!p.name.is_empty() && !p.uninstall.is_empty());
        }
    }
}
