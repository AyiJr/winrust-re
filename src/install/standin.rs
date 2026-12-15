//! The Windows tools that open in place of Windows' own: rs-notepad, rs-calc, rs-regedit, rs-events, rs-devices and rs-diskmgmt, each in
//! a Program Files folder of its own name with a Start menu shortcut, and rs-mmc, mmc.exe's stand-in, which the three consoles share
//! (devmgmt.msc, diskmgmt.msc and eventvwr.msc reach Windows only through mmc.exe). The stand-in is the IFEO `Debugger` value, as for the
//! task manager (taskmgr.rs), written through the plugin's journal (journal.rs): the value that was there before, another program's or
//! none, comes back on uninstall, and no other value of the IFEO key is touched.
//!
//! A mistake here leaves Windows without Notepad, regedit or mmc, so the order is fixed and tested: on install the exe is put in place
//! and started once with `--version` before the Debugger points at it; on uninstall the Debugger goes first and the exe after it; and
//! `repair` (run after every install and uninstall, and by the daily update) takes back a Debugger of ours whose exe is gone.
use crate::*;

const IFEO: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options";

/// One program that stands in for Windows' own.
pub(crate) struct Tool {
    /// Its name in `PLUGINS`, its folder under Program Files and the name of its journal.
    pub plugin: &'static str,
    pub exe: &'static str,
    /// The Start menu shortcut.
    pub lnk: Option<&'static str>,
    /// The Windows programs it is started in place of (the IFEO keys it writes `Debugger` in).
    pub images: &'static [&'static str],
    /// It is reached through mmc.exe too (a console): rs-mmc comes with it.
    pub mmc: bool,
}

pub(crate) const TOOLS: [Tool; 6] = [
    Tool { plugin: "rs-notepad", exe: "rs-notepad.exe", lnk: Some("WinRust Notepad"), images: &["notepad.exe"], mmc: false },
    Tool { plugin: "rs-calc", exe: "rs-calc.exe", lnk: Some("WinRust Calculator"), images: &["calc.exe"], mmc: false },
    Tool { plugin: "rs-regedit", exe: "rs-regedit.exe", lnk: Some("WinRust Registry Editor"), images: &["regedit.exe"], mmc: false },
    Tool { plugin: "rs-events", exe: "rs-events.exe", lnk: Some("WinRust Event Viewer"), images: &["eventvwr.exe"], mmc: true },
    Tool { plugin: "rs-devices", exe: "rs-devices.exe", lnk: Some("WinRust Device Manager"), images: &[], mmc: true },
    Tool { plugin: "rs-diskmgmt", exe: "rs-diskmgmt.exe", lnk: Some("WinRust Disk Management"), images: &[], mmc: true },
];

/// mmc.exe's stand-in: installed with the first of the consoles' programs, removed with the last.
pub(crate) const MMC: Tool = Tool { plugin: "rs-mmc", exe: "rs-mmc.exe", lnk: None, images: &["mmc.exe"], mmc: false };

/// What the steps ask of the machine: the real one below, a fake in the tests.
pub(crate) trait Sys {
    fn program_files(&self) -> PathBuf;
    fn is_file(&self, p: &Path) -> bool;
    /// The `Debugger` value of `image`'s IFEO key.
    fn debugger(&self, image: &str) -> Option<String>;
    /// Writes `value` as `image`'s Debugger, the value before it journaled first in `plugin`'s journal.
    fn set_debugger(&mut self, plugin: &str, image: &str, value: &str) -> Result<(), String>;
    /// Puts back what `plugin`'s journal holds, newest first, and drops the journal.
    fn restore(&mut self, plugin: &str) -> Result<(), String>;
    /// Deletes `image`'s Debugger value (only that value).
    fn delete_debugger(&mut self, image: &str) -> Result<(), String>;
    /// Drops `plugin`'s journal without putting anything back.
    fn forget(&mut self, plugin: &str);
    /// The exe out of the payload into its folder, and the shortcut.
    fn put(&mut self, t: &Tool) -> Result<(), String>;
    /// Starts `exe --version` and waits for it to end well.
    fn smoke(&mut self, exe: &Path) -> Result<(), String>;
    /// The shortcut and the folder go.
    fn remove(&mut self, t: &Tool) -> Result<(), String>;
}

pub(crate) fn exe_of(pf: &Path, t: &Tool) -> PathBuf {
    pf.join(t.plugin).join(t.exe)
}

/// A Debugger value that starts `t`'s exe (ours, wherever Program Files was): another program's is never touched.
fn ours(value: Option<String>, t: &Tool) -> bool {
    value.is_some_and(|v| v.trim().trim_matches('"').to_lowercase().ends_with(&format!(r"\{}", t.exe)))
}

pub(crate) fn tool(plugin: &str) -> &'static Tool {
    TOOLS.iter().find(|t| t.plugin == plugin).expect("a tool of TOOLS")
}

/// Install (also an update): the exe in place, a smoke start, then the Debugger; then rs-mmc the same way when `t` is a console's.
pub(crate) fn install_steps(s: &mut impl Sys, t: &Tool) -> Result<(), String> {
    let exe = exe_of(&s.program_files(), t);
    s.put(t)?;
    s.smoke(&exe)?;
    let value = format!("\"{}\"", exe.display());
    for img in t.images {
        // already ours (an update): written again, the journal would keep our own value as "the one before"
        if !ours(s.debugger(img), t) {
            s.set_debugger(t.plugin, img, &value)?;
        }
    }
    if t.mmc {
        install_steps(s, &MMC)?;
    }
    Ok(())
}

/// What was there before comes back in place of our Debugger values; a journal that knew nothing (or failed to say it) leaves none of
/// ours behind either.
fn take_back(s: &mut impl Sys, t: &Tool) -> Result<(), String> {
    if t.images.iter().any(|i| ours(s.debugger(i), t)) {
        s.restore(t.plugin)?;
        for img in t.images {
            if ours(s.debugger(img), t) {
                s.delete_debugger(img)?;
            }
        }
    } else {
        s.forget(t.plugin); // another program took the value over since: it stays theirs
    }
    Ok(())
}

/// Uninstall: the Debugger first (a Debugger pointing at a missing exe would leave Windows without the program), the files after
/// it; rs-mmc goes with the last console's program. On a failure the exe stays, so uninstalling again retries.
pub(crate) fn uninstall_steps(s: &mut impl Sys, t: &Tool) -> Result<(), String> {
    take_back(s, t)?;
    s.remove(t)?;
    let pf = s.program_files();
    if t.mmc && !TOOLS.iter().any(|o| o.mmc && o.plugin != t.plugin && s.is_file(&exe_of(&pf, o))) {
        take_back(s, &MMC)?;
        s.remove(&MMC)?;
    }
    Ok(())
}

/// A Debugger of ours whose exe is missing (a folder deleted by hand, an update cut off) is taken back. True when something was.
pub(crate) fn repair_steps(s: &mut impl Sys) -> Result<bool, String> {
    let pf = s.program_files();
    let mut fixed = false;
    for t in TOOLS.iter().chain([&MMC]) {
        if !s.is_file(&exe_of(&pf, t)) && t.images.iter().any(|i| ours(s.debugger(i), t)) {
            take_back(s, t)?;
            fixed = true;
        }
    }
    Ok(fixed)
}

/// The machine itself.
struct Real;

fn ifeo_key(image: &str) -> String {
    format!(r"{IFEO}\{image}")
}

impl Sys for Real {
    fn program_files(&self) -> PathBuf {
        program_files()
    }
    fn is_file(&self, p: &Path) -> bool {
        p.is_file()
    }
    fn debugger(&self, image: &str) -> Option<String> {
        reg_str(&ifeo_key(image), "Debugger")
    }
    fn set_debugger(&mut self, plugin: &str, image: &str, value: &str) -> Result<(), String> {
        Journal::open(plugin, Vec::new)?.set_reg(&ifeo_key(image), "Debugger", "REG_SZ", value)
    }
    fn restore(&mut self, plugin: &str) -> Result<(), String> {
        let j = Journal::open(plugin, Vec::new)?;
        j.restore()?;
        j.remove();
        Ok(())
    }
    fn delete_debugger(&mut self, image: &str) -> Result<(), String> {
        run("reg", &["delete", &ifeo_key(image), "/v", "Debugger", "/f"])
    }
    fn forget(&mut self, plugin: &str) {
        if let Ok(j) = Journal::open(plugin, Vec::new) {
            j.remove();
        }
    }
    fn put(&mut self, t: &Tool) -> Result<(), String> {
        tool_install(t.exe, &program_files().join(t.plugin), t.lnk)
    }
    fn smoke(&mut self, exe: &Path) -> Result<(), String> {
        smoke(exe)
    }
    fn remove(&mut self, t: &Tool) -> Result<(), String> {
        tool_remove(t.exe, &program_files().join(t.plugin), t.lnk)
    }
}

/// `exe --version`: it must print its name and end with 0 within 10 s (a program that opened a window instead is ended).
fn smoke(exe: &Path) -> Result<(), String> {
    use std::process::Stdio;
    let fail = |why: String| tf!("{}: пробный запуск не прошёл: {why}", "{}: the trial start failed: {why}", ja: "{}: 試験起動に失敗しました: {why}", pt: "{}: a execução de teste falhou: {why}", zh: "{}：试运行失败：{why}", exe.display());
    let mut c = Command::new(exe).arg("--version").stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x0800_0000).spawn().map_err(|e| fail(e.to_string()))?;
    for _ in 0..100 {
        if c.try_wait().map_err(|e| fail(e.to_string()))?.is_some() {
            let o = c.wait_with_output().map_err(|e| fail(e.to_string()))?;
            let stem = exe.file_stem().map_or(String::new(), |s| s.to_string_lossy().to_lowercase());
            let said = String::from_utf8_lossy(&o.stdout).to_lowercase();
            return if o.status.success() && said.starts_with(&stem) { Ok(()) } else { Err(fail(format!("{} {}", o.status, said.trim()))) };
        }
        thread::sleep(std::time::Duration::from_millis(100));
    }
    let _ = c.kill();
    Err(fail("> 10 s".into()))
}

pub(crate) fn standin_installed(plugin: &str) -> bool {
    exe_of(&program_files(), tool(plugin)).is_file()
}

pub(crate) fn standin_install(plugin: &str) -> Result<(), String> {
    install_steps(&mut Real, tool(plugin))
}

pub(crate) fn standin_uninstall(plugin: &str) -> Result<(), String> {
    uninstall_steps(&mut Real, tool(plugin))
}

/// The check after every install and uninstall (`updater_sync`) and the daily update: a failure is logged, never fatal.
pub(crate) fn standin_repair() {
    match repair_steps(&mut Real) {
        Ok(true) => log("stand-ins: a Debugger of ours whose exe is missing was taken back"),
        Ok(false) => {}
        Err(e) => log(&format!("stand-ins: a Debugger of ours whose exe is missing could not be taken back: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    /// A machine in memory: the IFEO Debugger values, other values of the same keys, the files, a journal per plugin (the
    /// values before ours, as journal.rs keeps them: the first one recorded wins) and every step in order.
    #[derive(Default)]
    struct Fake {
        debugger: BTreeMap<String, String>,
        other_values: BTreeMap<String, String>,
        files: BTreeSet<PathBuf>,
        journal: BTreeMap<String, Vec<(String, Option<String>)>>,
        steps: Vec<String>,
        smoke_fails: bool,
    }

    impl Sys for Fake {
        fn program_files(&self) -> PathBuf {
            PathBuf::from(r"C:\Program Files")
        }
        fn is_file(&self, p: &Path) -> bool {
            self.files.contains(p)
        }
        fn debugger(&self, image: &str) -> Option<String> {
            self.debugger.get(image).cloned()
        }
        fn set_debugger(&mut self, plugin: &str, image: &str, value: &str) -> Result<(), String> {
            let old = self.debugger.get(image).cloned();
            let j = self.journal.entry(plugin.into()).or_default();
            if !j.iter().any(|(i, _)| i == image) {
                j.push((image.into(), old));
            }
            self.debugger.insert(image.into(), value.into());
            self.steps.push(format!("debugger {image}"));
            Ok(())
        }
        fn restore(&mut self, plugin: &str) -> Result<(), String> {
            for (image, old) in self.journal.remove(plugin).unwrap_or_default().into_iter().rev() {
                match old {
                    Some(v) => self.debugger.insert(image.clone(), v),
                    None => self.debugger.remove(&image),
                };
                self.steps.push(format!("restore {image}"));
            }
            Ok(())
        }
        fn delete_debugger(&mut self, image: &str) -> Result<(), String> {
            self.debugger.remove(image);
            self.steps.push(format!("delete {image}"));
            Ok(())
        }
        fn forget(&mut self, plugin: &str) {
            self.journal.remove(plugin);
        }
        fn put(&mut self, t: &Tool) -> Result<(), String> {
            self.files.insert(exe_of(&self.program_files(), t));
            self.steps.push(format!("put {}", t.exe));
            Ok(())
        }
        fn smoke(&mut self, exe: &Path) -> Result<(), String> {
            self.steps.push(format!("smoke {}", exe.file_name().unwrap().to_string_lossy()));
            if self.smoke_fails { Err("no".into()) } else { Ok(()) }
        }
        fn remove(&mut self, t: &Tool) -> Result<(), String> {
            self.files.remove(&exe_of(&self.program_files(), t));
            self.steps.push(format!("remove {}", t.exe));
            Ok(())
        }
    }

    fn steps(f: &mut Fake) -> Vec<String> {
        std::mem::take(&mut f.steps)
    }

    #[test]
    fn the_debugger_is_written_only_after_the_exe_is_in_place_and_started() {
        let mut f = Fake::default();
        install_steps(&mut f, tool("rs-notepad")).unwrap();
        assert_eq!(steps(&mut f), ["put rs-notepad.exe", "smoke rs-notepad.exe", "debugger notepad.exe"]);
        assert_eq!(f.debugger["notepad.exe"], r#""C:\Program Files\rs-notepad\rs-notepad.exe""#);
        // a smoke start that fails writes no Debugger: Windows' own Notepad keeps working
        let mut f = Fake { smoke_fails: true, ..Fake::default() };
        assert!(install_steps(&mut f, tool("rs-regedit")).is_err());
        assert!(f.debugger.is_empty());
    }

    #[test]
    fn the_debugger_goes_before_the_exe_and_another_programs_comes_back() {
        let mut f = Fake::default();
        f.debugger.insert("calc.exe".into(), r"C:\Tools\OtherCalc.exe".into());
        f.other_values.insert("calc.exe".into(), "MitigationOptions".into());
        install_steps(&mut f, tool("rs-calc")).unwrap();
        install_steps(&mut f, tool("rs-calc")).unwrap(); // an update: the journal still holds the other program's value
        steps(&mut f);
        uninstall_steps(&mut f, tool("rs-calc")).unwrap();
        assert_eq!(steps(&mut f), ["restore calc.exe", "remove rs-calc.exe"]);
        assert_eq!(f.debugger["calc.exe"], r"C:\Tools\OtherCalc.exe");
        assert_eq!(f.other_values["calc.exe"], "MitigationOptions", "no other IFEO value is touched");
    }

    #[test]
    fn a_debugger_another_program_wrote_after_ours_stays_theirs() {
        let mut f = Fake::default();
        install_steps(&mut f, tool("rs-regedit")).unwrap();
        f.debugger.insert("regedit.exe".into(), r"C:\Other\regedit-plus.exe".into());
        uninstall_steps(&mut f, tool("rs-regedit")).unwrap();
        assert_eq!(f.debugger["regedit.exe"], r"C:\Other\regedit-plus.exe");
        assert!(f.journal.is_empty());
    }

    #[test]
    fn a_journal_that_lost_the_value_still_leaves_no_debugger_of_ours() {
        let mut f = Fake::default();
        install_steps(&mut f, tool("rs-notepad")).unwrap();
        f.journal.clear();
        steps(&mut f);
        uninstall_steps(&mut f, tool("rs-notepad")).unwrap();
        assert_eq!(steps(&mut f), ["delete notepad.exe", "remove rs-notepad.exe"]);
        assert!(f.debugger.is_empty());
    }

    #[test]
    fn rs_mmc_comes_with_the_first_console_and_goes_with_the_last() {
        let mut f = Fake::default();
        f.debugger.insert("mmc.exe".into(), r"C:\Old\mmc-hook.exe".into());
        install_steps(&mut f, tool("rs-events")).unwrap();
        assert_eq!(steps(&mut f), ["put rs-events.exe", "smoke rs-events.exe", "debugger eventvwr.exe", "put rs-mmc.exe", "smoke rs-mmc.exe", "debugger mmc.exe"]);
        install_steps(&mut f, tool("rs-devices")).unwrap();
        assert_eq!(steps(&mut f), ["put rs-devices.exe", "smoke rs-devices.exe", "put rs-mmc.exe", "smoke rs-mmc.exe"], "mmc's Debugger is ours already");
        install_steps(&mut f, tool("rs-diskmgmt")).unwrap();
        steps(&mut f);
        uninstall_steps(&mut f, tool("rs-events")).unwrap();
        uninstall_steps(&mut f, tool("rs-diskmgmt")).unwrap();
        assert_eq!(steps(&mut f), ["restore eventvwr.exe", "remove rs-events.exe", "remove rs-diskmgmt.exe"], "rs-devices still needs rs-mmc");
        assert!(ours(f.debugger("mmc.exe"), &MMC));
        uninstall_steps(&mut f, tool("rs-devices")).unwrap();
        assert_eq!(steps(&mut f), ["remove rs-devices.exe", "restore mmc.exe", "remove rs-mmc.exe"], "the Debugger before the exe");
        assert_eq!(f.debugger["mmc.exe"], r"C:\Old\mmc-hook.exe", "the one before ours is back");
        assert!(f.files.is_empty());
    }

    #[test]
    fn a_debugger_of_ours_whose_exe_is_missing_is_taken_back() {
        let mut f = Fake::default();
        install_steps(&mut f, tool("rs-notepad")).unwrap();
        install_steps(&mut f, tool("rs-devices")).unwrap();
        f.debugger.insert("calc.exe".into(), r"C:\Tools\OtherCalc.exe".into());
        assert_eq!(repair_steps(&mut f), Ok(false), "all in place: nothing to do");
        let pf = f.program_files();
        f.files.remove(&exe_of(&pf, tool("rs-notepad")));
        f.files.remove(&exe_of(&pf, &MMC));
        steps(&mut f);
        assert_eq!(repair_steps(&mut f), Ok(true));
        assert_eq!(steps(&mut f), ["restore notepad.exe", "restore mmc.exe"]);
        assert!(!f.debugger.contains_key("notepad.exe") && !f.debugger.contains_key("mmc.exe"));
        assert_eq!(f.debugger["calc.exe"], r"C:\Tools\OtherCalc.exe", "another program's is not ours to check");
    }

    #[test]
    fn our_value_is_known_by_its_exe_and_nothing_else() {
        let t = tool("rs-notepad");
        assert!(ours(Some(r#""C:\Program Files\rs-notepad\rs-notepad.exe""#.into()), t));
        assert!(ours(Some(r"D:\PF\RS-NOTEPAD\RS-NOTEPAD.EXE".into()), t));
        assert!(!ours(Some(r"C:\Tools\notepad++.exe -notepadStyleCmdline -z".into()), t));
        assert!(!ours(Some(r"C:\x\not-rs-notepad.exe".into()), t));
        assert!(!ours(None, t));
    }

    #[test]
    fn every_tool_has_its_payload_its_update_target_and_its_plugin() {
        let payload = include_str!("../../payload.txt");
        let main = include_str!("../main.rs");
        for t in TOOLS.iter().chain([&MMC]) {
            assert!(payload.lines().any(|l| l.starts_with(&format!("{} = ", t.exe))), "{} in payload.txt", t.exe);
            assert_eq!(crate::update::targets(t.exe), [exe_of(&program_files(), t)], "{}", t.exe);
        }
        for t in &TOOLS {
            assert!(main.contains(&format!("name: \"{}\"", t.plugin)), "{} in PLUGINS", t.plugin);
        }
    }
}
