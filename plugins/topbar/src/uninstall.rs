//! "Uninstall" in the Start launcher's menu of an app, as Windows 11's Start has it. Which apps get the row ([`removal`]), and what
//! it does: a Store app is removed for this user through the package manager after the bar's own confirmation
//! (`ui::remove_popup`), a desktop app runs its own uninstaller, which asks for itself (the entry is found among the uninstall
//! entries by `winrust_common::uninstall::find`). Where that cannot say which entry, WinRust Settings opens on the Apps page with
//! the app's name in its search box.
use super::*;
use crate::apps::App;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Mutex,
};
use winrust_common::uninstall::{self as entries, Found, Program};

/// What removing an app means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Removal {
    /// A Store (MSIX) app: the family name of its package.
    Store(String),
    /// A desktop app: the exe its shortcut leads to, lower case ("" when the shortcut does not say).
    Desktop(String),
    /// A Steam game: its app id. Steam's own uninstall window (`steam://uninstall/<id>`) asks for the confirmation.
    Steam(u32),
}

/// What the Start menu may offer for `app`: `None` for the apps that are not removed one by one (WinRust's own parts, Windows'
/// own programs and Store packages, framework packages) and for entries that are no apps (folders, documents, control panel items).
pub fn removal(app: &App) -> Option<Removal> {
    const APPS_FOLDER: &str = r"shell:appsfolder\";
    if let Some(id) = apps::steam_id(&app.path) {
        return Some(Removal::Steam(id)); // always: the game is Steam's to remove, whatever its folder holds
    }
    let path = wstr_of(&app.path);
    let low = path.to_lowercase();
    if low.starts_with(APPS_FOLDER) {
        let id = &path[APPS_FOLDER.len()..];
        // `family!app` is a package's app; any other id of the Apps folder is an exe (a path, or under a known folder) or a shell thing
        return match id.split_once('!') {
            Some((family, _)) => store(family),
            None => desktop(&shell_path(id)?),
        };
    }
    if low.ends_with(".lnk") {
        // SAFETY: reads the shortcut on this thread.
        let target = unsafe { pins::lnk_target(&app.path) };
        return match pins::msix_family(&target) {
            Some((family, _)) => store(&family),
            // the path as the shortcut spells it: it is shown to the user and handed to the file manager
            None => desktop(&apps::link_path(Path::new(&path)).filter(|p| p.to_lowercase() == target).unwrap_or(target)),
        };
    }
    low.ends_with(".exe").then(|| desktop(&path)).flatten()
}

/// Starts Steam's own uninstall of a game: its window names the game and asks. Opened as any address is (with the user's token).
pub fn steam_remove(id: u32) {
    // SAFETY: `open` hands the address to the shell.
    unsafe { open(&wide(&winrust_common::steam::uninstall_uri(id))) };
}

fn store(family: &str) -> Option<Removal> {
    store_removable(family).then(|| Removal::Store(family.to_string()))
}

/// A desktop app's exe (kept as spelled): an exe that is not WinRust's and not Windows' own.
fn desktop(target: &str) -> Option<Removal> {
    let t = target.to_lowercase();
    let windows = std::env::var("windir").unwrap_or_else(|_| r"C:\Windows".into()).to_lowercase();
    let own_dir = |d: &str| t.strip_prefix(d.trim_end_matches('\\')).is_some_and(|r| r.starts_with('\\'));
    (t.ends_with(".exe") && !entries::is_own(&t) && !own_dir(&windows)).then_some(Removal::Desktop(target.to_string()))
}

/// The path an Apps folder id stands for: `C:\x\y.exe`, or `{known folder id}\x\y.exe` with the folder written out. None for ids
/// that are not an exe.
fn shell_path(id: &str) -> Option<String> {
    if !id.to_lowercase().ends_with(".exe") {
        return None;
    }
    let Some(rest) = id.strip_prefix('{') else { return Some(id.to_string()) };
    let (guid, tail) = rest.split_once("}\\")?;
    let var = |n: &str| std::env::var(n).ok();
    let base = match guid.to_ascii_uppercase().as_str() {
        "7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E" => var("ProgramFiles(x86)").or_else(|| var("ProgramFiles")),
        "6D809377-6AF0-444B-8957-A3773F02200E" => var("ProgramW6432").or_else(|| var("ProgramFiles")),
        "F38BF404-1D43-42F2-9305-67DE0B28FC23" => var("windir"),
        "1AC14E77-02E7-4E5D-B744-2EB1AE5198B7" => var("windir").map(|w| format!(r"{w}\System32")),
        _ => None,
    }?;
    Some(format!(r"{base}\{tail}"))
}

// ---- Store apps ----

static VERDICTS: Mutex<Option<HashMap<String, bool>>> = Mutex::new(None);

/// The packages of a family that this user has (the app, its resource packages).
fn packages(family: &str) -> Vec<windows::ApplicationModel::Package> {
    use windows::{Management::Deployment::PackageManager, core::HSTRING};
    (|| {
        let found = PackageManager::new()?.FindPackagesByUserSecurityIdPackageFamilyName(&HSTRING::new(), &HSTRING::from(family))?;
        Ok::<_, windows::core::Error>(found.into_iter().collect())
    })()
    .unwrap_or_default()
}

/// Apps Windows signs like any Store app but does not let go of (Get-AppxPackage says `NonRemovable`; the package manager's API has
/// no such question), by package name, lower case. ponytail: the ones that have a Start entry, to be added to as others turn up.
const INBOX: [&str; 5] = ["microsoft.sechealthui", "microsoft.windowsstore", "microsoft.aad.brokerplugin", "microsoft.xboxgamecallableui", "microsoft.lockapp"];

/// A package family name ("Name_publisherid") is one of [`INBOX`].
fn inbox(family: &str) -> bool {
    INBOX.contains(&family.split('_').next().unwrap_or("").to_lowercase().as_str())
}

/// Whether a package is Windows' own or a framework (the app that others build on): not for the user to remove.
fn protected(p: &windows::ApplicationModel::Package) -> bool {
    use windows::ApplicationModel::PackageSignatureKind;
    p.IsFramework().unwrap_or(true)
        || p.SignatureKind().map_or(true, |k| k == PackageSignatureKind::System)
        || p.Id().and_then(|i| i.FamilyName()).map_or(true, |f| inbox(&f.to_string()))
}

/// The family has an app of its own (not only resource packages) and nothing in it is the system's or a framework. Asked once per
/// family: the package manager takes a moment to answer.
fn store_removable(family: &str) -> bool {
    if let Some(v) = VERDICTS.lock().unwrap().get_or_insert_with(HashMap::new).get(family) {
        return *v;
    }
    let all = packages(family);
    let main: Vec<_> = all.iter().filter(|p| !p.IsResourcePackage().unwrap_or(true)).collect();
    let ok = !main.is_empty() && !main.iter().any(|p| protected(p));
    VERDICTS.lock().unwrap().get_or_insert_with(HashMap::new).insert(family.to_string(), ok);
    ok
}

/// Removes the family's packages for this user (the app first, then its resource packages). Blocks: not on the bar's thread.
/// `Err` is the package manager's own text.
pub fn remove_store(family: &str) -> Result<(), String> {
    use windows::Management::Deployment::PackageManager;
    let pm = PackageManager::new().map_err(|e| e.message())?;
    let mut all = packages(family);
    all.sort_by_key(|p| p.IsResourcePackage().unwrap_or(false)); // false first: the app, then its languages
    if all.iter().any(protected) {
        return Err(t!("Этот пакет принадлежит Windows", "This package belongs to Windows", ja: "このパッケージは Windows のものです", pt: "Este pacote pertence ao Windows", zh: "此程序包属于 Windows").to_string());
    }
    let mut removed = 0;
    for p in &all {
        let full = p.Id().and_then(|i| i.FullName()).map_err(|e| e.message())?;
        match pm.RemovePackageAsync(&full).and_then(|op| op.join()) {
            Ok(_) => removed += 1,
            // a language package that is gone already does not fail the app's removal
            Err(_) if removed > 0 => {}
            Err(e) => return Err(e.message()),
        }
    }
    if removed > 0 { Ok(()) } else { Err(t!("Приложение не найдено", "The app was not found", ja: "アプリが見つかりません", pt: "O app não foi encontrado", zh: "未找到该应用").to_string()) }
}

// ---- desktop apps ----

/// What the card of an app without an uninstaller needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Portable {
    /// The app's exe (the file manager shows it); its folder is where it lives.
    pub exe: PathBuf,
    /// The shortcut of the Start menu that lists it, when that is a file this program may move to the Recycle Bin.
    pub shortcut: Option<PathBuf>,
}

/// The Start menu folders of this user and of everybody: the only places a shortcut is taken off the list from.
fn start_menu_roots() -> Vec<PathBuf> {
    ["APPDATA", "ProgramData"].iter().filter_map(std::env::var_os).map(|b| PathBuf::from(b).join(r"Microsoft\Windows\Start Menu")).collect()
}

const REPARSE_POINT: u32 = 0x400;

fn ends_with_ci(s: &str, tail: &str) -> bool {
    s.len() >= tail.len() && s.as_bytes()[s.len() - tail.len()..].eq_ignore_ascii_case(tail.as_bytes())
}

/// A junction or a symbolic link (or a path that cannot be read: not to be trusted).
fn is_reparse(p: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    std::fs::symlink_metadata(p).map_or(true, |m| m.file_attributes() & REPARSE_POINT != 0)
}

/// `path` as a shortcut that can be taken off the Start menu: an existing `.lnk` that is a plain file, inside one of the Start menu
/// folders `roots` in fact and not only as it is spelled. No folder on the way down from the Start menu folder may be a junction or
/// a link (one could lead the deletion out to a file elsewhere), and the file's own place, resolved, must be under the resolved
/// Start menu folder.
fn start_menu_shortcut(path: &str, roots: &[PathBuf]) -> Option<PathBuf> {
    let path = path.replace('/', "\\");
    if !ends_with_ci(&path, ".lnk") {
        return None;
    }
    roots.iter().find_map(|root| {
        let r = root.to_string_lossy().replace('/', "\\");
        let r = r.trim_end_matches('\\');
        // the spelled path must start with the folder, then a separator (letters of any case)
        path.as_bytes().get(..r.len()).filter(|h| h.eq_ignore_ascii_case(r.as_bytes()))?;
        let rest = path.get(r.len()..)?.strip_prefix('\\')?;
        let mut at = root.clone();
        for part in rest.split('\\') {
            if part.is_empty() || part == "." || part == ".." {
                return None;
            }
            at.push(part);
            if is_reparse(&at) {
                return None; // a junction or link between the folder and the file, or the file is one
            }
        }
        let (real, real_root) = (std::fs::canonicalize(&at).ok()?, std::fs::canonicalize(root).ok()?);
        (at.is_file() && real.starts_with(&real_root)).then_some(at)
    })
}

/// The card's facts for `app`, whose exe is `target`.
pub fn portable(app: &App, target: &str) -> Portable {
    Portable { exe: PathBuf::from(target), shortcut: start_menu_shortcut(&wstr_of(&app.path), &start_menu_roots()) }
}

/// What looking up the uninstall entry of a desktop app came to.
#[derive(Clone, Debug)]
pub enum Outcome {
    /// Exactly this entry owns the app: its uninstaller starts.
    Run(Program),
    /// Several entries might: WinRust Settings lists them by the app's name.
    Settings,
    /// None does (a portable app: no entry, no package, no uninstaller): the bar's card says so.
    Card(Portable),
}

/// The decision for the app whose exe is `target`: the exe's own entry (see `entries::find`; the name alone never is one) runs; when
/// several entries might be it, Settings, which lists them; when none is, there is nothing to open Settings for.
fn decide(list: &[Program], app: &App, target: &str) -> Outcome {
    match entries::find(list, target) {
        Found::One(i) => Outcome::Run(list[i].clone()),
        Found::Several => Outcome::Settings,
        Found::None => Outcome::Card(portable(app, target)),
    }
}

/// Looks the app's uninstall entry up on a thread of its own (the registry and the disk are read: not the bar's business) and sends
/// what it came to. A receiver that is gone (the launcher closed, something else was chosen) just drops the answer.
pub fn lookup(app: &App, target: &str) -> std::sync::mpsc::Receiver<Outcome> {
    let (tx, rx) = std::sync::mpsc::channel();
    let (app, target) = (app.clone(), target.to_string());
    std::thread::spawn(move || {
        let _ = tx.send(decide(&entries::programs(), &app, &target));
        crate::ui::panel::refresh(); // a frame, so the launcher sees the answer
    });
    rx
}

/// Does what a lookup came to, on the bar's thread: starts the uninstaller (Settings opens when it will not start), opens Settings, or
/// shows the card.
pub fn perform(name: &str, out: Outcome) {
    // SAFETY: on the bar's thread, which opens its panels.
    perform_with(name, out, entries::run, winrust_common::settings::open_apps, |n, p| unsafe { crate::remove_portable(n, p) });
}

fn perform_with(name: &str, out: Outcome, run: impl Fn(&Program) -> bool, settings: impl Fn(&str), card: impl FnOnce(&str, Portable)) {
    match out {
        Outcome::Run(p) if run(&p) => {}
        Outcome::Run(_) | Outcome::Settings => settings(name),
        Outcome::Card(p) => card(name, p),
    }
}

// ---- the Recycle Bin ----

/// The `C:\` of a path on a drive letter; None for a network share or a device path.
fn drive_root(path: &Path) -> Option<String> {
    let s = path.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    let b = s.as_bytes();
    (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\').then(|| format!("{}:\\", b[0] as char))
}

/// The Recycle Bin is turned off for the volume ("Don't move files to the Recycle Bin"), or a policy says so, or it cannot be told.
fn volume_has_no_bin(root: &str) -> bool {
    use windows_sys::Win32::Storage::FileSystem::GetVolumeNameForVolumeMountPointW;
    let mut name = [0u16; 64];
    // SAFETY: a NUL-terminated root and a buffer of the length given.
    let ok = unsafe { GetVolumeNameForVolumeMountPointW(wide(root).as_ptr(), name.as_mut_ptr(), name.len() as u32) } != 0;
    let name = wstr_of(&name); // \\?\Volume{guid}\
    let guid = name.find('{').zip(name.find('}')).map(|(a, b)| name[a..=b].to_string());
    let (Some(guid), true) = (guid, ok) else { return true };
    let key = format!(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{guid}");
    let policy = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
    winrust_common::reg::get_dword(&key, "NukeOnDelete") == Some(1)
        || ["HKCU", "HKLM"].iter().any(|h| winrust_common::reg::get_dword(&format!(r"{h}\{policy}"), "NoRecycleFiles") == Some(1))
}

/// The shell can put `path` in the Recycle Bin: a file on a fixed local drive whose bin is on. Where it cannot (a network share, a
/// redirected folder, a removable drive, a bin that is turned off) the shell would ask to delete for good, and nothing here does.
fn recyclable(path: &Path) -> bool {
    recyclable_with(path, volume_has_no_bin)
}

fn recyclable_with(path: &Path, no_bin: impl Fn(&str) -> bool) -> bool {
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    const DRIVE_FIXED: u32 = 3;
    let Some(root) = drive_root(path) else { return false };
    // SAFETY: a NUL-terminated root.
    unsafe { GetDriveTypeW(wide(&root).as_ptr()) == DRIVE_FIXED && !no_bin(&root) }
}

fn not_recycled() -> String {
    t!("Корзина недоступна для этого файла, он не тронут", "The Recycle Bin is not available for this file, so it was left alone", ja: "このファイルにはごみ箱を使えないため、そのままにしました", pt: "A Lixeira não está disponível para este arquivo, então ele foi mantido", zh: "此文件无法使用回收站，已保持原样").to_string()
}

/// Takes a Start menu shortcut off the list: checks it again (the place, the links) and moves it to the Recycle Bin. For the worker
/// that does it, right before the operation.
pub fn recycle_shortcut(path: &Path) -> Result<(), String> {
    let ok = start_menu_shortcut(&path.to_string_lossy(), &start_menu_roots()).is_some_and(|p| p == path);
    if !ok {
        return Err(t!("Это не ярлык меню «Пуск»", "This is not a Start menu shortcut", ja: "スタートメニューのショートカットではありません", pt: "Este não é um atalho do menu Iniciar", zh: "这不是开始菜单的快捷方式").to_string());
    }
    recycle(path)
}

/// Moves a file to the Recycle Bin with the shell's own file operation (with its undo; a place that needs rights asks for them as
/// the file manager does) and in no other way. What guarantees it is not a flag (with `FOF_ALLOWUNDO` the shell falls back to deleting
/// for good where there is no bin, and `FOF_WANTNUKEWARNING` only warns): the volume is checked first (`recyclable`), the operation
/// carries a sink whose `PreDeleteItem` refuses the item again when its volume has no bin, so the shell never reaches the permanent
/// delete, and `PostDeleteItem` reports an item that came out with no place in the bin as an error, never as a success.
pub fn recycle(path: &Path) -> Result<(), String> {
    use std::sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}};
    use windows::{
        Win32::{
            Foundation::E_ABORT,
            System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize},
            UI::Shell::{FOF_ALLOWUNDO, FOFX_RECYCLEONDELETE, FileOperation, IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem, SIGDN_FILESYSPATH, SHCreateItemFromParsingName},
        },
        core::{HRESULT, PCWSTR, Ref, Result as WResult, implement},
    };

    /// Watches the one delete: refuses it where the bin is off, notes a delete that left nothing in the bin.
    #[implement(IFileOperationProgressSink)]
    struct Watch {
        lost: Arc<AtomicBool>,
    }
    #[allow(non_snake_case)]
    impl IFileOperationProgressSink_Impl for Watch_Impl {
        fn StartOperations(&self) -> WResult<()> { Ok(()) }
        fn FinishOperations(&self, _: HRESULT) -> WResult<()> { Ok(()) }
        fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> WResult<()> { Ok(()) }
        fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> WResult<()> { Ok(()) }
        fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> WResult<()> { Ok(()) }
        fn PostMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> WResult<()> { Ok(()) }
        fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> WResult<()> { Ok(()) }
        fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> WResult<()> { Ok(()) }
        fn PreDeleteItem(&self, _: u32, item: Ref<IShellItem>) -> WResult<()> {
            // an item whose place cannot be told, or has no bin, is not deleted: the failure stops this item
            let place = item.as_ref().and_then(|i| unsafe { i.GetDisplayName(SIGDN_FILESYSPATH).ok() }).and_then(|p| unsafe { p.to_string().ok() });
            match place {
                Some(p) if recyclable(Path::new(&p)) => Ok(()),
                _ => {
                    self.lost.store(true, Relaxed);
                    Err(E_ABORT.into())
                }
            }
        }
        fn PostDeleteItem(&self, _: u32, _: Ref<IShellItem>, hr: HRESULT, bin_item: Ref<IShellItem>) -> WResult<()> {
            // deleted, yet with no item made in the bin: it did not go to the bin
            if hr.is_ok() && bin_item.as_ref().is_none() {
                self.lost.store(true, Relaxed);
            }
            Ok(())
        }
        fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> WResult<()> { Ok(()) }
        fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<IShellItem>) -> WResult<()> { Ok(()) }
        fn UpdateProgress(&self, _: u32, _: u32) -> WResult<()> { Ok(()) }
        fn ResetTimer(&self) -> WResult<()> { Ok(()) }
        fn PauseTimer(&self) -> WResult<()> { Ok(()) }
        fn ResumeTimer(&self) -> WResult<()> { Ok(()) }
    }

    if !recyclable(path) {
        return Err(not_recycled());
    }
    let name = winrust_common::wide_os(path);
    let lost = Arc::new(AtomicBool::new(false));
    // SAFETY: the operation and its sink are made, used and released on this thread; the string lives through the calls.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let done = (|| -> WResult<bool> {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            op.SetOperationFlags(FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE)?;
            let sink: IFileOperationProgressSink = Watch { lost: lost.clone() }.into();
            let cookie = op.Advise(&sink)?;
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None)?;
            op.DeleteItem(&item, None)?;
            let performed = op.PerformOperations();
            let _ = op.Unadvise(cookie);
            performed?;
            Ok(!op.GetAnyOperationsAborted()?.as_bool())
        })();
        CoUninitialize();
        match done {
            _ if lost.load(Relaxed) => Err(not_recycled()),
            Ok(true) => Ok(()),
            Ok(false) => Err(t!("Корзина не приняла файл", "The Recycle Bin did not take the file", ja: "ごみ箱に移動できませんでした", pt: "A Lixeira não aceitou o arquivo", zh: "回收站未接受该文件").to_string()),
            Err(e) => Err(e.message()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(path: &str) -> App {
        App { name: "X".into(), path: wide(path) }
    }

    #[test]
    fn exes_of_the_user_are_desktop_apps_and_windows_and_winrust_are_not() {
        assert_eq!(desktop(r"C:\Program Files\Foo\foo.exe"), Some(Removal::Desktop(r"C:\Program Files\Foo\foo.exe".into())));
        assert_eq!(desktop(r"C:\Windows\System32\notepad.exe"), None);
        assert_eq!(desktop(r"C:\Windows\explorer.exe"), None);
        assert_eq!(desktop(r"C:\Program Files\WinRust\topbar.exe"), None);
        assert_eq!(desktop(r"C:\Program Files\rust-settings\rust-settings.exe"), None);
        assert_eq!(desktop(r"C:\Users\me\Documents"), None, "a folder");
        assert_eq!(desktop(r"C:\Users\me\Documents\a.docx"), None, "a document");
        assert_eq!(desktop(""), None);
    }

    #[test]
    fn a_pinned_exe_and_a_shell_id_that_is_an_exe_are_desktop_apps() {
        assert_eq!(removal(&app(r"C:\Tools\Foo\foo.exe")), Some(Removal::Desktop(r"C:\Tools\Foo\foo.exe".into())));
        assert_eq!(removal(&app(r"shell:AppsFolder\D:\Tools\foo.exe")), Some(Removal::Desktop(r"D:\Tools\foo.exe".into())));
        assert_eq!(removal(&app(r"shell:AppsFolder\Microsoft.Windows.ControlPanel")), None, "a shell item");
        assert_eq!(removal(&app(r"C:\Users\me\Desktop\notes.txt")), None);
        assert_eq!(removal(&app(r"C:\Windows\System32\cmd.exe")), None);
    }

    #[test]
    fn a_game_is_always_removed_by_steam_itself() {
        // by its address alone: no registry, no folder, no confirmation card of ours
        assert_eq!(removal(&app("steam://rungameid/730")), Some(Removal::Steam(730)));
        assert_eq!(removal(&app("STEAM://RunGameId/1466860")), Some(Removal::Steam(1466860)));
        assert_eq!(winrust_common::steam::uninstall_uri(730), "steam://uninstall/730");
        // an address of Steam that is no game is no entry to remove
        assert_eq!(removal(&app("steam://open/games")), None);
        assert_eq!(removal(&app("steam://uninstall/730")), None);
    }

    #[test]
    fn known_folder_ids_of_the_apps_folder_are_written_out() {
        let pf = std::env::var("ProgramFiles(x86)").or_else(|_| std::env::var("ProgramFiles")).unwrap();
        assert_eq!(shell_path(r"{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}\Foo\foo.exe"), Some(format!(r"{pf}\Foo\foo.exe")));
        assert_eq!(shell_path(r"{00000000-0000-0000-0000-000000000000}\Foo\foo.exe"), None);
        assert_eq!(shell_path(r"C:\a\b.exe"), Some(r"C:\a\b.exe".into()));
        assert_eq!(shell_path("Microsoft.Windows.ControlPanel"), None);
    }

    /// Only reads what the package manager says (nothing is removed): Settings is Windows' own, the family that holds it is
    /// not offered; a family nobody installed is not either.
    #[test]
    fn windows_own_packages_get_no_row() {
        assert!(!store_removable("windows.immersivecontrolpanel_cw5n1h2txyewy"), "Settings is signed by the system");
        assert!(!store_removable("Microsoft.UI.Xaml.2.8_8wekyb3d8bbwe"), "a framework");
        assert!(!store_removable("No.Such.Package_0000000000000"), "not installed");
        assert!(inbox("Microsoft.SecHealthUI_8wekyb3d8bbwe") && inbox("microsoft.windowsstore_8wekyb3d8bbwe") && !inbox("Microsoft.WindowsCalculator_8wekyb3d8bbwe"));
        assert_eq!(removal(&app(r"shell:AppsFolder\windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel")), None);
    }

    /// `cargo test -p topbar --release live_store -- --ignored --nocapture`: reads (removes nothing) what the Start menu would
    /// offer for each Store app of this machine, and how long the package manager takes to say.
    #[test]
    #[ignore = "reads this machine's packages"]
    fn live_store_verdicts() {
        for (name, id) in crate::apps::apps_folder().into_iter().filter(|a| a.1.contains('!')) {
            let t = std::time::Instant::now();
            let row = removal(&app(&format!(r"shell:AppsFolder\{id}"))).is_some();
            println!("{:>5} ms  {}  {name}  ({id})", t.elapsed().as_millis(), if row { "ROW " } else { "none" });
        }
    }

    /// `cargo test -p topbar --release live_desktop -- --ignored --nocapture`: what the Start menu's "Uninstall" would do for each
    /// desktop app of this machine (nothing is started; the uninstaller is only named).
    #[test]
    #[ignore = "reads this machine's Start menu and registry"]
    fn live_desktop_matches() {
        // SAFETY: COM for this test's thread.
        unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED); }
        crate::apps::load();
        let list = entries::programs();
        println!("{} uninstall entries", list.len());
        for a in crate::apps::all() {
            match removal(&a) {
                Some(Removal::Desktop(t)) => match entries::find(&list, &t) {
                    Found::One(i) => println!("ONE      {:<32} -> {} | {}{}", a.name, list[i].name, list[i].uninstall, if list[i].per_user { "  [per-user]" } else { "" }),
                    Found::Several => println!("SEVERAL  {:<32}    {t}", a.name),
                    Found::None => println!("NONE     {:<32}    {t}", a.name),
                },
                Some(Removal::Store(f)) => println!("STORE    {:<32}    {f}", a.name),
                Some(Removal::Steam(id)) => println!("STEAM    {:<32}    {}", a.name, winrust_common::steam::uninstall_uri(id)),
                None => println!("no row   {}", a.name),
            }
        }
    }

    fn entry(name: &str, location: &str) -> Program {
        Program { name: name.into(), location: location.into(), uninstall: r"C:\x\u.exe".into(), ..Program::default() }
    }

    /// What "Uninstall" did: the programs run, the names Settings was opened with, the cards shown.
    #[derive(Default)]
    struct Did {
        ran: std::cell::RefCell<Vec<String>>,
        settings: std::cell::RefCell<Vec<String>>,
        cards: std::cell::RefCell<Vec<Portable>>,
    }

    fn uninstall(list: &[Program], target: &str, run_ok: bool) -> Did {
        let did = Did::default();
        let a = App { name: "Herdr".into(), path: wide(r"C:\x\Herdr.lnk") };
        perform_with(
            "Herdr",
            decide(list, &a, target),
            |p| {
                did.ran.borrow_mut().push(p.name.clone());
                run_ok
            },
            |n| did.settings.borrow_mut().push(n.to_string()),
            |_, p| did.cards.borrow_mut().push(p),
        );
        did
    }

    #[test]
    fn an_app_that_no_entry_owns_gets_the_card_not_settings_and_several_candidates_still_open_settings() {
        let herdr = r"C:\Users\ennan\AppData\Local\Programs\herdr-app\herdr-app.exe";
        let list = vec![entry("Other", r"C:\Apps\Other")];
        // nothing matches: the bar's own card, and Settings stays shut (its list would only say "No apps match")
        let d = uninstall(&list, herdr, true);
        assert!(d.ran.borrow().is_empty() && d.settings.borrow().is_empty());
        assert_eq!(d.cards.borrow().len(), 1);
        assert_eq!(d.cards.borrow()[0].exe, PathBuf::from(herdr), "the exe as the shortcut spells it");
        // two entries could be it: Settings, which lists them by the name
        let two = vec![entry("A", r"C:\Apps\Same"), entry("B", r"C:\Apps\Same")];
        let d = uninstall(&two, r"C:\Apps\Same\s.exe", true);
        assert_eq!(*d.settings.borrow(), ["Herdr"]);
        assert!(d.ran.borrow().is_empty() && d.cards.borrow().is_empty());
        // one entry owns it: its uninstaller runs, and nothing else opens
        let one = vec![entry("Mine", r"C:\Apps\Mine")];
        let d = uninstall(&one, r"C:\Apps\Mine\m.exe", true);
        assert_eq!(*d.ran.borrow(), ["Mine"]);
        assert!(d.settings.borrow().is_empty() && d.cards.borrow().is_empty());
        // ... and when it cannot be started, Settings has it
        let d = uninstall(&one, r"C:\Apps\Mine\m.exe", false);
        assert_eq!(*d.settings.borrow(), ["Herdr"]);
        assert!(d.cards.borrow().is_empty());
    }

    #[test]
    fn the_lookup_runs_on_its_own_thread_and_answers_through_a_channel() {
        let a = App { name: "Herdr".into(), path: wide(r"C:\x\Herdr.lnk") };
        let rx = lookup(&a, r"C:\no\such\place\herdr.exe");
        // the machine's own list holds nothing at that place: the card
        let out = rx.recv_timeout(std::time::Duration::from_secs(20)).expect("the worker answers");
        assert!(matches!(out, Outcome::Card(_)));
    }

    #[test]
    fn only_a_shortcut_of_the_start_menu_is_offered_to_the_recycle_bin() {
        let d = std::env::temp_dir().join(format!("winrust-start-{}", std::process::id()));
        let programs = d.join(r"Start Menu\Programs");
        std::fs::create_dir_all(&programs).unwrap();
        let (inside, outside) = (programs.join("Herdr.lnk"), d.join("Herdr.lnk"));
        std::fs::write(&inside, b"").unwrap();
        std::fs::write(&outside, b"").unwrap();
        std::fs::write(programs.join("Herdr.txt"), b"").unwrap();
        let roots = [d.join("Start Menu")];
        assert_eq!(start_menu_shortcut(&inside.to_string_lossy(), &roots), Some(inside.clone()));
        assert_eq!(start_menu_shortcut(&outside.to_string_lossy(), &roots), None, "a shortcut elsewhere is the user's file");
        assert_eq!(start_menu_shortcut(&programs.join("Herdr.txt").to_string_lossy(), &roots), None, "not a shortcut");
        assert_eq!(start_menu_shortcut(&programs.join("Gone.lnk").to_string_lossy(), &roots), None, "the file is gone");
        assert_eq!(start_menu_shortcut(r"C:\Users\ennan\herdr-app\herdr-app.exe", &roots), None, "an exe pinned directly");
        assert_eq!(start_menu_shortcut(&format!(r"{}\..\Herdr.lnk", programs.display()), &roots), None, "no way out of the folder");
        let _ = std::fs::remove_dir_all(d);
    }

    /// A junction (no rights needed to make one).
    fn junction(link: &Path, to: &Path) -> bool {
        std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(to).stdout(std::process::Stdio::null()).status().is_ok_and(|s| s.success())
    }

    #[test]
    fn a_junction_between_the_start_menu_and_the_file_leads_nowhere() {
        let d = std::env::temp_dir().join(format!("winrust-junction-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let programs = d.join(r"Start Menu\Programs");
        let elsewhere = d.join("elsewhere");
        std::fs::create_dir_all(&programs).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::write(elsewhere.join("Victim.lnk"), b"").unwrap();
        std::fs::write(programs.join("Real.lnk"), b"").unwrap();
        let link = programs.join("Link");
        assert!(junction(&link, &elsewhere), "the test needs mklink /J");
        let roots = [d.join("Start Menu")];
        // spelled inside the Start menu, but the file is elsewhere
        assert_eq!(start_menu_shortcut(&link.join("Victim.lnk").to_string_lossy(), &roots), None);
        assert_eq!(start_menu_shortcut(&programs.join("Real.lnk").to_string_lossy(), &roots), Some(programs.join("Real.lnk")), "a plain one is fine");
        // the Start menu folder itself reached through a link is the user's choice: resolved, the file is still under it
        let alias = d.join("Alias");
        assert!(junction(&alias, &d.join("Start Menu")));
        assert_eq!(start_menu_shortcut(&alias.join(r"Programs\Real.lnk").to_string_lossy(), std::slice::from_ref(&alias)), Some(alias.join(r"Programs\Real.lnk")));
        // ... and a link that is the file itself (a directory junction named like a shortcut) is no plain file
        assert!(junction(&programs.join("Fake.lnk"), &elsewhere));
        assert_eq!(start_menu_shortcut(&programs.join("Fake.lnk").to_string_lossy(), &roots), None);
        let _ = std::process::Command::new("cmd").args(["/C", "rmdir"]).arg(&link).status();
        let _ = std::process::Command::new("cmd").args(["/C", "rmdir"]).arg(&alias).status();
        let _ = std::process::Command::new("cmd").args(["/C", "rmdir"]).arg(programs.join("Fake.lnk")).status();
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn the_recycle_bin_is_used_only_where_the_shell_has_one() {
        // a fixed local drive with its bin on
        assert!(recyclable_with(Path::new(r"C:\Users\x\a.lnk"), |_| false));
        assert!(recyclable_with(Path::new(r"\\?\C:\Users\x\a.lnk"), |_| false), "a device-spelled path is the same file");
        // its bin turned off, a network share (redirected Start menu), a device path, a relative path
        assert!(!recyclable_with(Path::new(r"C:\Users\x\a.lnk"), |_| true));
        assert!(!recyclable_with(Path::new(r"\\server\share\Start Menu\a.lnk"), |_| false));
        assert!(!recyclable_with(Path::new(r"\\?\UNC\server\share\a.lnk"), |_| false));
        assert!(!recyclable_with(Path::new(r"a.lnk"), |_| false));
        assert_eq!(drive_root(Path::new(r"d:\x")), Some(r"d:\".to_string()));
        // asked of the machine: its own system drive has a bin (read only; nothing is moved)
        let _ = volume_has_no_bin(&drive_root(&std::env::temp_dir()).unwrap());
    }

    #[test]
    fn a_refusal_to_recycle_leaves_the_file_where_it_is() {
        // a path that no bin takes (not on a drive letter): the error, and the file is untouched
        let d = std::env::temp_dir().join(format!("winrust-keep-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("a.lnk");
        std::fs::write(&f, b"").unwrap();
        assert!(recycle_shortcut(&f).is_err(), "not in a Start menu folder: nothing is moved");
        assert!(f.exists());
        let _ = std::fs::remove_dir_all(d);
    }

    /// `cargo test -p topbar --release recycle_really -- --ignored`: a file this test makes goes to the real Recycle Bin (and stays there
    /// until it is emptied: a few bytes), through the real shell operation with its sink.
    #[test]
    #[ignore = "puts a test file in the user's Recycle Bin"]
    fn recycle_really_moves_a_file_to_the_bin() {
        let d = std::env::temp_dir().join(format!("winrust-bin-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("winrust-recycle-test.lnk");
        std::fs::write(&f, b"x").unwrap();
        assert_eq!(recycle(&f), Ok(()));
        assert!(!f.exists(), "it left the folder (to the bin)");
        let _ = std::fs::remove_dir_all(d);
    }
}
