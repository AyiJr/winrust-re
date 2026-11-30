//! "Uninstall" in the Start launcher's menu of an app, as Windows 11's Start has it. Which apps get the row ([`removal`]), and what
//! it does: a Store app is removed for this user through the package manager after the bar's own confirmation
//! (`ui::remove_popup`), a desktop app runs its own uninstaller, which asks for itself (the entry is found among the uninstall
//! entries by `winrust_common::uninstall::find`). Where that cannot say which entry, WinRust Settings opens on the Apps page with
//! the app's name in its search box.
use super::*;
use crate::apps::App;
use std::{collections::HashMap, sync::Mutex};
use winrust_common::uninstall::{self as entries, Found};

/// What removing an app means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Removal {
    /// A Store (MSIX) app: the family name of its package.
    Store(String),
    /// A desktop app: the exe its shortcut leads to, lower case ("" when the shortcut does not say).
    Desktop(String),
}

/// What the Start menu may offer for `app`: `None` for the apps that are not removed one by one (WinRust's own parts, Windows'
/// own programs and Store packages, framework packages) and for entries that are no apps (folders, documents, control panel items).
pub fn removal(app: &App) -> Option<Removal> {
    const APPS_FOLDER: &str = r"shell:appsfolder\";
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
            None => desktop(&target),
        };
    }
    low.ends_with(".exe").then(|| desktop(&low)).flatten()
}

fn store(family: &str) -> Option<Removal> {
    store_removable(family).then(|| Removal::Store(family.to_string()))
}

/// A desktop app's exe: an exe that is not WinRust's and not Windows' own.
fn desktop(target: &str) -> Option<Removal> {
    let t = target.to_lowercase();
    let windows = std::env::var("windir").unwrap_or_else(|_| r"C:\Windows".into()).to_lowercase();
    let own_dir = |d: &str| t.strip_prefix(d.trim_end_matches('\\')).is_some_and(|r| r.starts_with('\\'));
    (t.ends_with(".exe") && !entries::is_own(&t) && !own_dir(&windows)).then_some(Removal::Desktop(t))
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

/// Runs the app's own uninstaller when the registry surely says which one it is (the exe's own entry: see `entries::find`; the
/// name alone never does) and it can be started the way its entry allows; anything less sure opens WinRust Settings on the Apps
/// page with the app's name in its search box. Reads the registry, so it is a thread's job.
pub fn uninstall_desktop(name: &str, target: &str) {
    let list = entries::programs();
    match entries::find(&list, target) {
        Found::One(i) if entries::run(&list[i]) => {}
        _ => winrust_common::settings::open_apps(name),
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
        assert_eq!(desktop(r"C:\Program Files\Foo\foo.exe"), Some(Removal::Desktop(r"c:\program files\foo\foo.exe".into())));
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
        assert_eq!(removal(&app(r"C:\Tools\Foo\foo.exe")), Some(Removal::Desktop(r"c:\tools\foo\foo.exe".into())));
        assert_eq!(removal(&app(r"shell:AppsFolder\D:\Tools\foo.exe")), Some(Removal::Desktop(r"d:\tools\foo.exe".into())));
        assert_eq!(removal(&app(r"shell:AppsFolder\Microsoft.Windows.ControlPanel")), None, "a shell item");
        assert_eq!(removal(&app(r"C:\Users\me\Desktop\notes.txt")), None);
        assert_eq!(removal(&app(r"C:\Windows\System32\cmd.exe")), None);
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
                None => println!("no row   {}", a.name),
            }
        }
    }
}
