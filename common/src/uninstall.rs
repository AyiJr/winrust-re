//! The programs of the classic uninstall list (HKLM 64/32-bit and HKCU `...\CurrentVersion\Uninstall`): reading them, starting a
//! program's own uninstaller, and finding which entry belongs to an app that is only known by its shortcut. Shared by WinRust
//! Settings (its Apps page) and the bar's Start launcher ("Uninstall" in an app's menu).
//!
//! Who an entry may run as: a machine-wide entry (HKLM) needs administrator rights to write, so its uninstaller runs as the
//! caller does. A per-user entry (HKCU) can be written by any program of the user: it never runs with the caller's elevated
//! token, only with the user's normal one ([`crate::proc::spawn_as_user`]), and not at all when that cannot be had.
use crate::reg;
use std::path::{Path, PathBuf};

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
    /// The entry is in HKCU: the user's own, writable without rights.
    pub per_user: bool,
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

/// Every entry of the classic list, by name, components and updates left out. The same program can be in it twice (machine-wide and
/// the user's own): both are here, with where each came from; a list for the eye drops the second ([`by_name`]).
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
            out.push(Program {
                version: text("DisplayVersion").unwrap_or_default(),
                publisher: text("Publisher").unwrap_or_default(),
                name,
                uninstall: cmd,
                size_kb: u64::from(reg::get_dword(&key, "EstimatedSize").unwrap_or(0)),
                date: text("InstallDate").and_then(|d| install_date(&d)),
                location: text("InstallLocation").unwrap_or_default(),
                icon: text("DisplayIcon").unwrap_or_default(),
                per_user: root == "HKCU",
            });
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase()); // stable: of two with one name the machine-wide entry stays first
    out
}

/// The list for a person to read: the first entry of each name.
#[must_use]
pub fn by_name(all: Vec<Program>) -> Vec<Program> {
    let mut seen = std::collections::HashSet::new();
    all.into_iter().filter(|p| seen.insert(p.name.clone())).collect()
}

// ---- starting an uninstaller ----

fn ends_with_ci(s: &str, tail: &str) -> bool {
    s.len() >= tail.len() && s.as_bytes()[s.len() - tail.len()..].eq_ignore_ascii_case(tail.as_bytes())
}

/// An existing `.exe` that `s` names: a full path, or a bare name that Windows' own folders have (never searched for on PATH or in
/// the current folder).
fn exe_file(s: &str) -> Option<PathBuf> {
    let s = s.trim();
    if !ends_with_ci(s, ".exe") {
        return None;
    }
    if s.contains(['\\', '/']) {
        let p = PathBuf::from(s);
        return (p.is_absolute() && p.is_file()).then_some(p);
    }
    let win = PathBuf::from(std::env::var_os("SystemRoot")?);
    [win.join("System32"), win].into_iter().map(|d| d.join(s)).find(|p| p.is_file())
}

/// The program and the arguments of a registered command line: what stands in quotes, or else the longest start of it that is an
/// existing `.exe` (`C:\Program Files\Vendor\uninstall.exe /S` is that file, never `C:\Program.exe`). None when no file is found.
fn resolve(cmd: &str) -> Option<(PathBuf, String)> {
    let c = cmd.trim();
    if let Some(r) = c.strip_prefix('"') {
        let (exe, tail) = r.split_once('"')?;
        return exe_file(exe).map(|p| (p, tail.trim().to_string()));
    }
    let ends = c.match_indices(' ').map(|m| m.0).chain([c.len()]).collect::<Vec<_>>();
    ends.into_iter().rev().find_map(|e| exe_file(&c[..e]).map(|p| (p, c[e..].trim().to_string())))
}

/// `msiexec /I{product}` installs or repairs; what Windows' own list runs to remove a product is `/X{product}`.
fn msi_remove(tail: &str) -> String {
    let mut b = tail.as_bytes().to_vec();
    for i in 0..b.len().saturating_sub(1) {
        if b[i] == b'/' && b[i + 1].eq_ignore_ascii_case(&b'i') && b[i + 2..].iter().find(|c| **c != b' ') == Some(&b'{') {
            b[i + 1] = b'X';
        }
    }
    String::from_utf8(b).unwrap_or_else(|_| tail.to_string()) // only an ASCII letter changed: never invalid
}

/// What would be started for `p`: its program and its arguments, or None when the command names no existing exe.
fn plan(p: &Program) -> Option<(PathBuf, String)> {
    let (exe, tail) = resolve(&p.uninstall)?;
    let msi = exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case("msiexec.exe"));
    Some((exe, if msi { msi_remove(&tail) } else { tail }))
}

/// Starts `p`'s own uninstaller (the command it registered, as Windows' own list does), as the entry allows: see the module's
/// words. False = nothing was started.
pub fn run(p: &Program) -> bool {
    run_with(p, |exe, args| crate::proc::spawn_as_user(exe, args).is_ok(), start_here)
}

/// [`run`] with the two ways to start a process given: as the user's normal token (program, arguments) and as this process.
fn run_with(p: &Program, as_user: impl Fn(&Path, &[String]) -> bool, here: impl Fn(&Path, &str) -> bool) -> bool {
    let Some((exe, tail)) = plan(p) else { return false };
    if p.per_user {
        // the user's own entry may have been written by anything: never with an elevated token (None without a normal parent)
        as_user(&exe, &split_args(&tail))
    } else {
        here(&exe, &tail)
    }
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\\\""))
}

/// The arguments of a command line as the program will read them.
fn split_args(tail: &str) -> Vec<String> {
    if tail.trim().is_empty() {
        return Vec::new();
    }
    let w = crate::wide(&format!("x {tail}"));
    let mut n = 0i32;
    // SAFETY: the API returns `n` NUL-terminated strings in one block, freed once below.
    unsafe {
        let v = windows_sys::Win32::UI::Shell::CommandLineToArgvW(w.as_ptr(), &mut n);
        if v.is_null() {
            return Vec::new();
        }
        let out = (1..n as usize).map(|i| crate::from_wide(std::slice::from_raw_parts(*v.add(i), wlen(*v.add(i))))).collect();
        windows_sys::Win32::Foundation::LocalFree(v.cast());
        out
    }
}

/// The length of a NUL-terminated UTF-16 string.
unsafe fn wlen(mut p: *const u16) -> usize {
    let mut n = 0;
    while unsafe { *p } != 0 {
        n += 1;
        p = unsafe { p.add(1) };
    }
    n
}

/// A plain start with this process's own token: exactly the file `exe`, its command line quoted.
fn start_here(exe: &Path, tail: &str) -> bool {
    use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*};
    let mut line = crate::wide(&format!("{} {tail}", quote(&exe.to_string_lossy())));
    // SAFETY: NUL-terminated strings; the handles are closed.
    unsafe {
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = size_of::<STARTUPINFOW>() as u32;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        if CreateProcessW(crate::wide_os(exe).as_ptr(), line.as_mut_ptr(), std::ptr::null(), std::ptr::null(), 0, 0, std::ptr::null(), std::ptr::null(), &si, &mut pi) == 0 {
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
    /// Exactly this one (an index into the list), and nothing else could be it.
    One(usize),
    /// Two or more fit, or this one fits but another could own the same place: the user chooses.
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

/// The program a command line names, as written (not looked up): the quoted part, or the start up to the first ".exe" (searched
/// without regard to case in the text as it is), or the first word.
fn command_exe(cmd: &str) -> String {
    let c = cmd.trim();
    if let Some(r) = c.strip_prefix('"') {
        return norm(r.split('"').next().unwrap_or(""));
    }
    match c.as_bytes().windows(4).position(|w| w.eq_ignore_ascii_case(b".exe")) {
        Some(i) => norm(&c[..i + 4]), // the match is ASCII: both ends are character boundaries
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

/// The places an entry stands for, compared: its install folder, its icon's file, its uninstaller's file.
fn anchors(p: &Program) -> [String; 3] {
    [norm(&p.location), icon_file(&p.icon), command_exe(&p.uninstall)]
}

/// Some anchor of the entry is the folder or in it.
fn touches(p: &Program, dir: &str) -> bool {
    anchors(p).iter().any(|a| !a.is_empty() && (a == dir || inside(a, dir)))
}

/// The entry of the uninstall list that surely belongs to the app whose shortcut leads to `target` (an exe's path); the entry is
/// started on this word alone, so it must be sure. In order, and the first step that finds anything decides:
/// 1. the entry's icon is that very exe;
/// 2. the exe is in the entry's install folder (the innermost folder wins), and no other entry has its install folder, icon or
///    uninstaller in or at that folder (a vendor's shared folder belongs to nobody);
/// 3. the entry's icon or uninstaller is in the exe's own folder, and no other entry has anything in that folder.
///
/// Two entries at one step, or a step that is not sure, give [`Found::Several`]. The name of the app is never enough: whatever has
/// only that goes to the user ([`Found::None`]).
#[must_use]
pub fn find(programs: &[Program], target: &str) -> Found {
    let target = norm(target);
    if target.is_empty() {
        return Found::None;
    }
    let verdict = |ids: Vec<usize>| match ids.as_slice() {
        [] => None,
        [i] => Some(Found::One(*i)),
        _ => Some(Found::Several),
    };
    // 1
    let exact: Vec<usize> = (0..programs.len()).filter(|&i| !programs[i].icon.is_empty() && icon_file(&programs[i].icon) == target).collect();
    if let Some(v) = verdict(exact) {
        return v;
    }
    // 2
    let lived: Vec<(usize, String)> = programs
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let dir = norm(&p.location);
            (own_folder(&dir) && inside(&target, &dir)).then_some((i, dir))
        })
        .collect();
    if let Some(deepest) = lived.iter().map(|l| l.1.len()).max() {
        let best: Vec<&(usize, String)> = lived.iter().filter(|l| l.1.len() == deepest).collect();
        if let [(i, dir)] = best.as_slice() {
            let shared = programs.iter().enumerate().any(|(j, p)| j != *i && touches(p, dir));
            return if shared { Found::Several } else { Found::One(*i) };
        }
        return Found::Several;
    }
    // 3
    let dir = folder_of(&target);
    if own_folder(dir) {
        let here = |p: &Program| [icon_file(&p.icon), command_exe(&p.uninstall)].iter().any(|f| folder_of(f) == dir);
        let own: Vec<usize> = (0..programs.len()).filter(|&i| here(&programs[i])).collect();
        if let [i] = own.as_slice() {
            let shared = programs.iter().enumerate().any(|(j, p)| j != *i && touches(p, dir));
            return if shared { Found::Several } else { Found::One(*i) };
        }
        if !own.is_empty() {
            return Found::Several;
        }
    }
    Found::None
}

/// The exes of WinRust itself: the shell's parts are not apps to remove one by one (WinRust has its own uninstaller).
const OWN: [&str; 28] = [
    "topbar.exe", "reshell.exe", "rs-shell.exe", "rust-explorer.exe", "rust-settings.exe", "rs-term.exe", "warp-oss.exe", "photoview.exe", "videoview.exe", "winrust-disk.exe", "wiztree.exe",
    "rs-du.exe", "rs.exe", "rs-launcher.exe", "purge.exe", "debloat.exe", "winrust.exe", "plugin-launcher.exe", "rtaskmgr-win32.exe", "task manager.exe", "reshell-service.exe",
    "rs-notepad.exe", "rs-calc.exe", "rs-events.exe", "rs-devices.exe", "rs-regedit.exe", "rs-diskmgmt.exe", "rs-mmc.exe",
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
    use std::cell::RefCell;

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
        assert_eq!(find(&list(), r"C:\Program Files\Alpha\bin\alpha.exe"), Found::One(0));
        assert_eq!(find(&list(), r"c:\program files\ALPHA\alpha.exe"), Found::One(0), "case does not matter");
    }

    #[test]
    fn a_location_that_holds_many_apps_is_not_a_match() {
        // "Delta" says C:\Program Files: that is nobody's own folder
        assert_eq!(find(&list(), r"C:\Program Files\Other\other.exe"), Found::None);
    }

    #[test]
    fn the_display_icon_names_the_exe_and_its_own_folder_counts_when_nothing_else_is_there() {
        assert_eq!(find(&list(), r"C:\Tools\Beta\player.exe"), Found::One(1));
        assert_eq!(find(&list(), r"C:\Tools\Beta\helper.exe"), Found::One(1), "next to the icon's file");
        assert_eq!(find(&list(), r"C:\Tools\Beta\sub\helper.exe"), Found::None, "a folder below it is not the exe's own");
    }

    #[test]
    fn the_uninstallers_own_folder_finds_the_app_but_not_a_folder_around_it() {
        assert_eq!(find(&list(), r"D:\Apps\Epsilon\bin\epsilon.exe"), Found::One(4));
        assert_eq!(find(&list(), r"D:\Apps\Epsilon\epsilon.exe"), Found::None);
        assert_eq!(find(&list(), r"C:\Windows\System32\notepad.exe"), Found::None, "msiexec's folder is the system's");
    }

    #[test]
    fn the_name_alone_never_finds_an_entry() {
        // "Paint" is not "PaintShop Pro": nothing is run on a name
        let l = vec![prog("PaintShop Pro", "", "", r"C:\PSP\uninst.exe"), prog("Paint", "", "", r"C:\P\u.exe")];
        assert_eq!(find(&l, r"C:\Windows\System32\mspaint.exe"), Found::None);
        assert_eq!(find(&list(), r"C:\Odd\place\app.exe"), Found::None);
        assert_eq!(find(&list(), ""), Found::None);
    }

    #[test]
    fn two_entries_that_fit_equally_are_left_to_the_user_and_a_nearer_folder_beats_a_wider_one() {
        assert_eq!(find(&list(), r"C:\Apps\Zeta\zeta.exe"), Found::Several);
        let mut l = list();
        l.push(prog("Zeta Plugin", r"C:\Apps\Zeta\plugin", "", ""));
        assert_eq!(find(&l, r"C:\Apps\Zeta\plugin\p.exe"), Found::One(7));
    }

    #[test]
    fn a_vendors_shared_folder_belongs_to_nobody() {
        let l = vec![prog("Vendor A", r"C:\Program Files\Vendor", "", ""), prog("Vendor B", r"C:\Program Files\Vendor\B", "", "")];
        assert_eq!(find(&l, r"C:\Program Files\Vendor\B\b.exe"), Found::One(1), "B's own folder is B's");
        assert_eq!(find(&l, r"C:\Program Files\Vendor\a.exe"), Found::Several, "A's folder holds B: a.exe could be B's neighbour");
        // an uninstaller in a folder that another entry also uses
        let l = vec![prog("A", "", "", r"C:\Program Files\Vendor\unins.exe"), prog("B", "", r"C:\Program Files\Vendor\b.exe", "")];
        assert_eq!(find(&l, r"C:\Program Files\Vendor\b.exe"), Found::One(1), "B's icon is that very file");
        assert_eq!(find(&l, r"C:\Program Files\Vendor\c.exe"), Found::Several);
        let l = vec![prog("A", "", "", r"C:\Program Files\Vendor\unins.exe"), prog("B", r"C:\Program Files\Vendor\B", "", "")];
        assert_eq!(find(&l, r"C:\Program Files\Vendor\c.exe"), Found::Several, "B has a place under the folder");
    }

    #[test]
    fn the_same_program_in_the_machines_list_and_the_users_is_ambiguous() {
        let mut user = prog("Same", r"C:\Apps\Same", "", "");
        user.per_user = true;
        let l = vec![prog("Same", r"C:\Apps\Same", "", ""), user];
        assert_eq!(find(&l, r"C:\Apps\Same\s.exe"), Found::Several);
        assert_eq!(by_name(l).len(), 1, "the list for the eye has it once");
    }

    #[test]
    fn the_icon_of_the_exact_exe_beats_a_shared_location() {
        let l = vec![prog("Suite", r"C:\Apps\Suite", "", ""), prog("Suite Tool", r"C:\Apps\Suite", r"C:\Apps\Suite\tool.exe,2", "")];
        assert_eq!(find(&l, r"C:\Apps\Suite\tool.exe"), Found::One(1));
        assert_eq!(find(&l, r"C:\Apps\Suite\main.exe"), Found::Several);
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
    fn text_with_letters_that_change_length_in_lower_case_does_not_trip_the_parser() {
        // "İ" is two bytes and its lower case is three: an offset from the lower-cased copy would cut the original in a letter
        let (a, c) = (command_exe(r"C:\İstanbul\İ.EXE /s"), command_exe("İİİ no exe here"));
        assert!(a.ends_with(".exe") && a.contains("stanbul") && !a.contains(' '), "{a}");
        assert!(!c.contains(' '), "the first word of a text with no .exe: {c}");
        assert_eq!(command_exe(r"C:\Ünï\x.ExE --remove"), r"c:\ünï\x.exe");
        assert!(resolve("İİ.EXE /x").is_none());
    }

    #[test]
    fn winrusts_own_parts_are_known_by_file() {
        assert!(is_own(r"C:\Program Files\WinRust\topbar.exe") && is_own(r"c:\x\Rust-Settings.exe") && is_own("RS-TERM.EXE"));
        assert!(is_own(r"C:\Program Files\videoview\VideoView.exe"), "the player is one of ours, like the photo viewer");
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

    /// A folder of the test with the files the names give.
    fn folder(name: &str, files: &[&str]) -> PathBuf {
        let d = std::env::temp_dir().join(format!("winrust-uninstall-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for f in files {
            let p = d.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"").unwrap();
        }
        d
    }

    #[test]
    fn an_unquoted_command_with_spaces_is_the_longest_existing_exe_never_a_shorter_one() {
        // `C:\Program` ... the trap: a file that a bare CreateProcessW would try first
        let d = folder("unq", &["Program Files/Vendor/uninstall.exe", "Program.exe", "Program Files/Vendor/other.exe"]);
        let exe = d.join("Program Files").join("Vendor").join("uninstall.exe");
        let line = format!("{} /S /D=1", exe.display());
        assert_eq!(resolve(&line), Some((exe.clone(), "/S /D=1".to_string())));
        assert_eq!(resolve(&format!("\"{}\" /S", exe.display())), Some((exe.clone(), "/S".to_string())));
        // a command that names no file is not run at all
        assert_eq!(resolve(&format!("{} /S", d.join("Program Files").join("Vendor").join("gone.exe").display())), None);
        assert_eq!(resolve(r"uninstall.exe /S"), None, "a bare name is looked for in Windows' own folders only");
        assert_eq!(resolve(r"relative\u.exe"), None);
        assert_eq!(resolve(&format!("{}", d.join("Program Files").join("Vendor").join("uninstall.cmd").display())), None);
        assert!(resolve("MsiExec.exe /X{1}").is_some_and(|(p, t)| p.is_absolute() && t == "/X{1}"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn an_msi_products_uninstall_string_removes_instead_of_installing() {
        assert_eq!(msi_remove("/I{AAAA-1}"), "/X{AAAA-1}");
        assert_eq!(msi_remove("/i {AAAA-1}"), "/X {AAAA-1}");
        assert_eq!(msi_remove("/qb /I{AAAA-1} /norestart"), "/qb /X{AAAA-1} /norestart");
        assert_eq!(msi_remove("/X{AAAA-1}"), "/X{AAAA-1}");
        assert_eq!(msi_remove("/install"), "/install", "only a product code");
        assert_eq!(msi_remove("/Ünï"), "/Ünï");
        let p = prog("X", "", "", "MsiExec.exe /I{AAAA-1}");
        assert!(plan(&p).is_some_and(|(_, t)| t == "/X{AAAA-1}"));
        let d = folder("msi", &["a.exe"]);
        let q = prog("Y", "", "", &format!("{} /I{{B}}", d.join("a.exe").display()));
        assert!(plan(&q).is_some_and(|(_, t)| t == "/I{B}"), "only msiexec's arguments are changed");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn the_users_own_entry_starts_only_with_the_users_normal_token_and_the_machines_as_the_caller() {
        let d = folder("who", &["u.exe"]);
        let cmd = format!("\"{}\" /S \"two words\"", d.join("u.exe").display());
        let log = RefCell::new(Vec::new());
        let user = |_: &Path, a: &[String]| {
            log.borrow_mut().push(format!("user {a:?}"));
            true
        };
        let here = |_: &Path, t: &str| {
            log.borrow_mut().push(format!("here {t}"));
            true
        };
        let mut p = prog("Per user", "", "", &cmd);
        p.per_user = true;
        assert!(run_with(&p, user, here));
        p.per_user = false;
        assert!(run_with(&p, user, here));
        assert_eq!(*log.borrow(), [r#"user ["/S", "two words"]"#, r#"here /S "two words""#]);
        // no normal-rights token to be had: the user's entry does not run (the caller then opens Settings); an entry with no file neither
        let mut p = prog("Per user", "", "", &cmd);
        p.per_user = true;
        assert!(!run_with(&p, |_, _| false, here));
        let none = prog("Machine", "", "", r"C:\no\such\u.exe /S");
        assert!(!run_with(&none, user, here) && log.borrow().len() == 2, "nothing was started");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn the_machines_list_reads_with_where_each_entry_came_from() {
        // a key of the user's own, as any program of the user can write one
        use windows_sys::Win32::System::Registry::*;
        let key = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\winrust-test-per-user-77";
        let set = |n: &str, v: &str| unsafe {
            let w = crate::wide(v);
            RegSetKeyValueW(HKEY_CURRENT_USER, crate::wide(key).as_ptr(), crate::wide(n).as_ptr(), REG_SZ, w.as_ptr().cast(), (w.len() * 2) as u32)
        };
        assert_eq!(set("DisplayName", "WinRust per-user test"), 0);
        assert_eq!(set("UninstallString", r"C:\x\u.exe /S"), 0);
        let all = programs();
        reg::delete_key(&format!(r"HKCU\{key}"));
        let mine = all.iter().find(|p| p.name == "WinRust per-user test").expect("the entry is listed");
        assert!(mine.per_user);
        assert!(all.iter().filter(|p| !p.per_user).all(|p| !p.name.is_empty() && !p.uninstall.is_empty()));
    }
}
