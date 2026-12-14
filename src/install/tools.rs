//! winrust-disk, photoview, rust-settings, the old rs-term, debloat, purge: small stand-alone tools, one exe each in its own Program Files folder.
use crate::*;
use winrust_common::disk;

// ---------- winrust-disk, photoview, rs-term, debloat: small stand-alone tools, one exe each in its own Program Files folder ----------

pub(crate) fn wz_dir() -> PathBuf {
    program_files().join(disk::NAME)
}

pub(crate) fn pv_dir() -> PathBuf {
    program_files().join("photoview")
}

pub(crate) fn st_dir() -> PathBuf {
    program_files().join("rust-settings")
}

/// The old built-in terminal's folder (`winrust_common::terminal` says which terminal the bar and the file manager start).
pub(crate) fn term_dir() -> PathBuf {
    program_files().join(winrust_common::terminal::OLD_DIR)
}

pub(crate) fn pu_dir() -> PathBuf {
    program_files().join("purge")
}

pub(crate) fn db_dir() -> PathBuf {
    program_files().join("debloat")
}

/// Copies `exe` out of the payload into `dir` (an update: the running copy is killed first) and adds the Start Menu shortcut `lnk`.
pub(crate) fn tool_install(exe: &str, dir: &Path, lnk: Option<&str>) -> Result<(), String> {
    with_payload(&[exe], |d| {
        let _ = run("taskkill", &["/f", "/im", exe]);
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let dst = dir.join(exe);
        put(&d.join(exe), &dst)?;
        if let Some(n) = lnk {
            start_shortcut(n, &dst);
        }
        Ok(())
    })
}

/// The Start menu shortcut `n` to `exe`; a failure is only a warning, the program itself is installed.
fn start_shortcut(n: &str, exe: &Path) {
    soft(&tf!("ярлык «{n}» в меню Пуск не создан, поиск его не увидит", "Start menu shortcut '{n}' was not created, search will not find it", ja: "スタート メニューのショートカット '{n}' を作成できませんでした。検索で見つかりません", pt: "O atalho '{n}' do menu Iniciar não foi criado; a pesquisa não o encontrará", zh: "开始菜单快捷方式「{n}」未创建，搜索将找不到它"), shortcut(&start_lnk(n), exe, ""));
}

/// A folder that cannot be removed (a locked exe) is an error: reporting "removed" would leave the tool installed, and it would show
/// up as installed on the next launch. An already missing folder is fine.
pub(crate) fn tool_remove(exe: &str, dir: &Path, lnk: Option<&str>) -> Result<(), String> {
    if let Some(n) = lnk {
        let _ = fs::remove_file(start_lnk(n));
    }
    let _ = run("taskkill", &["/f", "/im", exe]);
    // taskkill returns before the killed process has let go of its exe: a few short retries, so a tool that was running is not
    // reported as "could not be removed" only because its image was still mapped for a moment
    let mut last = None;
    for _ in 0..10 {
        match fs::remove_dir_all(dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => last = Some(e),
            _ => return Ok(()),
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    Err(format!("{}: {}", dir.display(), last.map_or_else(String::new, |e| e.to_string())))
}

/// The disk map is installed: under its name, or still under the old one (`wiztree`) until the next update moves it.
pub(crate) fn wz_installed() -> bool {
    disk::exe_in(&program_files()).is_some()
}

pub(crate) fn st_install() -> Result<(), String> {
    tool_install("rust-settings.exe", &st_dir(), Some("WinRust Settings"))
}

pub(crate) fn st_uninstall() -> Result<(), String> {
    let removed = tool_remove("rust-settings.exe", &st_dir(), Some("WinRust Settings")); // also ends the night-light helper (same exe)
    // what the night-light switch left for the user: its autostart value and its setting
    let _ = run("reg", &["delete", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "/v", "WinRustNightLight", "/f"]);
    let _ = run("reg", &["delete", r"HKCU\Software\WinRust\NightLight", "/f"]);
    // what the Right-click menu page hid (values with the data "WinRust") comes back; the user's own blocks stay
    const BLOCKED: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked";
    if let Ok(list) = out("reg", &["query", BLOCKED]) {
        for id in blocked_by_us(&list) {
            let _ = run("reg", &["delete", BLOCKED, "/v", id, "/f"]);
        }
    }
    removed
}

/// The CLSIDs of `reg query`'s list of the Blocked values whose data is exactly "WinRust": the ones WinRust Settings wrote.
fn blocked_by_us(list: &str) -> Vec<&str> {
    list.lines().filter_map(|l| l.trim().strip_suffix("WinRust")?.trim_end().strip_suffix("REG_SZ")).map(str::trim).filter(|id| id.len() == 38 && id.starts_with('{') && id.ends_with('}')).collect()
}

/// rust-explorer as an ordinary app next to the Windows taskbar ("rust-explorer · App only"): a copy of the file manager and a Start
/// menu shortcut. Nothing of Windows is replaced and no folder handler is registered; the bar is not needed. The copy has a name of
/// its own, so installing, updating or removing it never ends the rust-explorer that is the shell.
pub(crate) fn files_dir() -> PathBuf {
    program_files().join("winrust-files")
}

pub(crate) const FILES_EXE: &str = "rs-files.exe";
const FILES_LNK: &str = "WinRust Explorer";

pub(crate) fn files_install() -> Result<(), String> {
    with_payload(&["rust-explorer.exe"], |d| {
        let _ = run("taskkill", &["/f", "/im", FILES_EXE]);
        fs::create_dir_all(files_dir()).map_err(|e| e.to_string())?;
        let dst = files_dir().join(FILES_EXE);
        put(&d.join("rust-explorer.exe"), &dst)?;
        start_shortcut(FILES_LNK, &dst);
        Ok(())
    })
}

pub(crate) fn files_uninstall() -> Result<(), String> {
    tool_remove(FILES_EXE, &files_dir(), Some(FILES_LNK))
}

pub(crate) const TERM_EXE: &str = winrust_common::terminal::OLD_EXE;

/// The old built-in terminal, the fallback when WinRust Terminal cannot be downloaded (terminal.rs). A first install copies the exe like the other tools. An update must not end the open terminals, as the other tools' kill would:
/// the shells in them and whatever runs there would go with it. A running exe cannot be overwritten but can be renamed, so the copy
/// in use is moved aside (`rs-term.exe.old`, removed by a later update) and the next window starts the new one.
pub(crate) fn old_term_install() -> Result<(), String> {
    let exe = term_dir().join(TERM_EXE);
    if !exe.is_file() {
        return tool_install(TERM_EXE, &term_dir(), Some(TERM_LNK));
    }
    with_payload(&[TERM_EXE], |d| swap_all(&d.join(TERM_EXE), std::slice::from_ref(&exe)))?;
    start_shortcut(TERM_LNK, &exe); // made again: it may have been deleted since the first install
    Ok(())
}

/// Installing over a copy of the old name (`wiztree`) is the move: the new exe and the shortcut (it has the same name, so it is
/// simply pointed at the new exe) come first, then the old window is ended and the old files removed, so a failure on the way
/// leaves the working old copy in place. A leftover old folder is a warning, not a failure: the new copy is already usable.
pub(crate) fn wz_install() -> Result<(), String> {
    tool_install(disk::EXE, &wz_dir(), Some("WinRust Disk"))?;
    let pf = program_files();
    if disk::old_copy(&pf).is_some() {
        disk::carry_place_here(); // the window opens where it was
        winrust_common::proc::kill_exe(&disk::old_dir(&pf).join(disk::OLD_EXE)); // by path, and only when the exe in that folder is ours: the real WizTree.exe is not touched
        soft(
            t!("старая папка wiztree не удалена", "the old wiztree folder was not removed", ja: "古い wiztree フォルダーを削除できませんでした", pt: "a pasta antiga wiztree não foi removida", zh: "旧的 wiztree 文件夹未能删除"),
            wz_retire_old(&pf, 10),
        );
    }
    Ok(())
}

/// Removes the copy under either name.
pub(crate) fn wz_uninstall() -> Result<(), String> {
    let new = tool_remove(disk::EXE, &wz_dir(), Some("WinRust Disk"));
    let pf = program_files();
    let old = if disk::old_copy(&pf).is_some() {
        winrust_common::proc::kill_exe(&disk::old_dir(&pf).join(disk::OLD_EXE));
        wz_retire_old(&pf, 10)
    } else {
        Ok(())
    };
    new.and(old)
}

pub(crate) const PV_EXTS: [&str; 11] = ["jpg", "jpeg", "jfif", "png", "bmp", "gif", "tif", "tiff", "webp", "heic", "avif"]; // keep in step with photoview's EXTS
pub(crate) const PV_PROG: &str = "WinRustPhoto";
pub(crate) const PV_APP: &str = "WinRust Photo Viewer";

/// "Open with" entry and a Default apps entry; the default itself stays the user's choice (Windows does not allow setting it from code).
pub(crate) fn pv_install() -> Result<(), String> {
    tool_install("photoview.exe", &pv_dir(), Some("Photo viewer"))?;
    let exe = pv_dir().join("photoview.exe").display().to_string().replace('\\', r"\\");
    let mut reg = format!(
        "Windows Registry Editor Version 5.00\r\n\r\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\Classes\\{PV_PROG}]\r\n@=\"Picture\"\r\n\r\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\Classes\\{PV_PROG}\\shell\\open\\command]\r\n@=\"\\\"{exe}\\\" \\\"%1\\\"\"\r\n\r\n\
         [HKEY_LOCAL_MACHINE\\SOFTWARE\\WinRust\\PhotoView\\Capabilities]\r\n\"ApplicationName\"=\"{PV_APP}\"\r\n\"ApplicationDescription\"=\"Fast picture viewer\"\r\n\r\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\WinRust\\PhotoView\\Capabilities\\FileAssociations]\r\n"
    );
    for e in PV_EXTS {
        reg += &format!("\".{e}\"=\"{PV_PROG}\"\r\n");
    }
    reg += &format!("\r\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\RegisteredApplications]\r\n\"{PV_APP}\"=\"SOFTWARE\\\\WinRust\\\\PhotoView\\\\Capabilities\"\r\n");
    for e in PV_EXTS {
        reg += &format!("\r\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\Classes\\.{e}\\OpenWithProgids]\r\n\"{PV_PROG}\"=hex(0):\r\n");
    }
    // the .reg lives in Program Files (admin-only), not %TEMP%
    let f = pv_dir().join("register.reg");
    fs::write(&f, reg).map_err(|e| format!("{}: {e}", f.display()))?;
    let r = run("reg", &["import", &f.display().to_string()]);
    let _ = fs::remove_file(&f);
    r
}

pub(crate) fn pv_uninstall() -> Result<(), String> {
    for e in PV_EXTS {
        let _ = run("reg", &["delete", &format!(r"HKLM\SOFTWARE\Classes\.{e}\OpenWithProgids"), "/v", PV_PROG, "/f"]);
    }
    let _ = run("reg", &["delete", r"HKLM\SOFTWARE\RegisteredApplications", "/v", PV_APP, "/f"]);
    let _ = run("reg", &["delete", &format!(r"HKLM\SOFTWARE\Classes\{PV_PROG}"), "/f"]);
    let _ = run("reg", &["delete", r"HKLM\SOFTWARE\WinRust\PhotoView", "/f"]);
    tool_remove("photoview.exe", &pv_dir(), Some("Photo viewer"))
}

/// Installing = applying: debloat.exe --apply writes an undo file first, uninstalling plays it back.
pub(crate) fn db_install() -> Result<(), String> {
    tool_install("debloat.exe", &db_dir(), None)?;
    out(&db_dir().join("debloat.exe").display().to_string(), &["--apply"]).map(|_| ())
}

pub(crate) fn db_uninstall() -> Result<(), String> {
    let exe = db_dir().join("debloat.exe");
    if exe.is_file() {
        out(&exe.display().to_string(), &["--undo"])?; // on failure the exe and the undo file stay, so it can be repeated
    }
    tool_remove("debloat.exe", &db_dir(), None)
}

/// Installing = removing: purge.exe --apply deletes the bundled apps and telemetry tasks FOR GOOD. Uninstalling only deletes
/// purge.exe itself; there is nothing to put back. OneDrive and Edge are not part of it (`purge.exe --apply --onedrive --edge`).
/// Windows refuses to remove some apps on some builds (#296): that is a warning, not a failed install. What went is gone either way, a
/// rollback would only take purge.exe away again, and purge.exe stays to be run once more.
pub(crate) fn pu_install() -> Result<(), String> {
    tool_install("purge.exe", &pu_dir(), None)?;
    soft(
        t!("не все приложения удалось удалить, часть осталась", "some apps could not be removed and stayed", ja: "一部のアプリを削除できず、残っています", pt: "alguns apps não puderam ser removidos e permaneceram", zh: "部分应用未能移除，仍保留在系统中"),
        out(&pu_dir().join("purge.exe").display().to_string(), &["--apply"]).map(|_| ()),
    );
    Ok(())
}

pub(crate) fn pu_uninstall() -> Result<(), String> {
    tool_remove("purge.exe", &pu_dir(), None)
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_blocks_winrust_wrote_are_taken_back() {
        let list = concat!(
            "\r\n",
            r"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked",
            "\r\n",
            "    {23170F69-40C1-278A-1000-000100020000}    REG_SZ    WinRust\r\n",
            "    {B41DB860-64E4-11D2-9906-E49FADC173CA}    REG_SZ    \r\n",
            "    {09A47860-11B0-4DA5-AFA5-26D86198A780}    REG_SZ    NotWinRust\r\n",
            "    WinRust    REG_SZ    WinRust\r\n",
        );
        assert_eq!(super::blocked_by_us(list), ["{23170F69-40C1-278A-1000-000100020000}"]);
    }
}
