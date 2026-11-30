//! topbar: starting things: files, shortcuts and Store apps with the user's normal token, WinRust's own tools, Start and
//! search; keys sent to the system and windows asked to close (split out of main.rs; shares its items through `super::*`).
use super::*;

/// A Run-box command ("cmd", "%appdata%", "control") as a real path the shell can draw an icon for: environment
/// variables expanded, a bare name looked up on PATH like Win+R does. Anything else comes back as it was.
pub(crate) unsafe fn resolve_cmd(s: &str) -> String {
    use windows_sys::Win32::Storage::FileSystem::SearchPathW;
    let e = expand_env(s);
    if e.contains(['\\', '/', ':']) {
        return e;
    }
    let mut b = [0u16; 520];
    let n = SearchPathW(null(), wide(&e).as_ptr(), wide(".exe").as_ptr(), b.len() as u32, b.as_mut_ptr(), null_mut()) as usize;
    if n > 0 && n < b.len() { String::from_utf16_lossy(&b[..n]) } else { e }
}

/// "%windir%\explorer.exe" -> "C:\Windows\explorer.exe" (unknown variables stay as they are).
pub(crate) fn expand_env(s: &str) -> String {
    let parts: Vec<&str> = s.split('%').collect();
    let mut out = String::new();
    for (i, p) in parts.iter().enumerate() {
        match std::env::var(p) {
            // odd pieces sit between two '%': a variable name
            Ok(v) if i % 2 == 1 && i + 1 < parts.len() => out.push_str(&v),
            _ if i % 2 == 1 && i + 1 < parts.len() => out.push_str(&format!("%{p}%")),
            _ if i % 2 == 1 => out.push_str(&format!("%{p}")), // a lone '%' with nothing to close it
            _ => out.push_str(p),
        }
    }
    out
}

/// Presses the keys in order, releases them in reverse (e.g. Win+A).
pub(crate) unsafe fn keys(vks: &[u16]) {
    let send = |vk: u16, up: bool| {
        let mut i: INPUT = zeroed();
        i.r#type = INPUT_KEYBOARD;
        i.Anonymous.ki.wVk = vk;
        i.Anonymous.ki.dwFlags = if up { KEYEVENTF_KEYUP } else { 0 };
        SendInput(1, &i, size_of::<INPUT>() as i32);
    };
    vks.iter().for_each(|&v| send(v, false));
    vks.iter().rev().for_each(|&v| send(v, true));
}

/// Releases `vk` alone: a swallowed key-up handed back to the shell as a synthetic one (see `run::kb_hook`).
pub(crate) unsafe fn key_up(vk: u16) {
    let mut i: INPUT = zeroed();
    i.r#type = INPUT_KEYBOARD;
    i.Anonymous.ki.wVk = vk;
    i.Anonymous.ki.dwFlags = KEYEVENTF_KEYUP;
    SendInput(1, &i, size_of::<INPUT>() as i32);
}

/// WM_CLOSE. A window of an elevated app ignores it from our normal-rights process (UIPI), so then
/// ask for admin once (UAC) and let an elevated taskkill send the close request.
pub(crate) unsafe fn close_window(w: HWND) {
    if PostMessageW(w, WM_CLOSE, 0, 0) == 0 {
        let mut pid = 0u32;
        GetWindowThreadProcessId(w, &mut pid);
        ShellExecuteW(null_mut(), wide("runas").as_ptr(), wide("taskkill.exe").as_ptr(), wide(&format!("/PID {pid}")).as_ptr(), null(), SW_HIDE);
    }
}

/// App id of the Store app a .lnk of a pin points into (its package folder), None for anything else.
unsafe fn msix_app_id(lnk: &str) -> Option<String> {
    let (family, _) = msix_family(&lnk_target(&wide(lnk)))?;
    let prefix = format!("{family}!").to_lowercase();
    apps::apps_folder().into_iter().map(|a| a.1).find(|id| id.to_lowercase().starts_with(&prefix))
}

/// The app id of Windows' own Settings app (ImmersiveControlPanel), whatever its letter case.
fn is_windows_settings(aumid: &str) -> bool {
    aumid.to_lowercase().starts_with("windows.immersivecontrolpanel_")
}

/// Starts a Store app by its app id. false = it did not start (the caller falls back to explorer).
unsafe fn activate_app(aumid: &str) -> bool {
    use windows::Win32::UI::Shell::{ACTIVATEOPTIONS, ApplicationActivationManager, IApplicationActivationManager};
    CoCreateInstance::<_, IApplicationActivationManager>(&ApplicationActivationManager, None, CLSCTX_ALL)
        .and_then(|m| m.ActivateApplication(PCWSTR(wide(aumid).as_ptr()), PCWSTR::null(), ACTIVATEOPTIONS(0)))
        .is_ok()
}

/// Opens a file, shortcut, URI or program with the desktop user's normal token: the bar itself may run elevated (see the
/// launcher), and everything started from it must not inherit that.
pub(crate) unsafe fn open(path: &[u16]) {
    let n = path.iter().position(|&c| c == 0).unwrap_or(path.len());
    let p = String::from_utf16_lossy(&path[..n]);
    if p.to_lowercase().ends_with(".lnk") {
        bump(&p);
    }
    if p.to_lowercase().starts_with("ms-settings:") {
        return winrust_common::settings::open(&p); // needs Explorer as shell: it is started for the time Settings is open
    }
    // Store (MSIX) apps: by app id through the activation manager. A path into the protected package folder ("no app
    // associated") and shell:AppsFolder via explorer ("class not registered" when Explorer is not the shell) both fail.
    let aumid = if p.to_lowercase().starts_with(r"shell:appsfolder\") { Some(p[r"shell:appsfolder\".len()..].to_string()) } else { msix_app_id(&p) };
    if let Some(id) = aumid {
        // Windows' Settings app does not start without Explorer as the shell: the same way as ms-settings: (WinRust
        // Settings when installed, else Explorer lent for the time Settings is open)
        if is_windows_settings(&id) {
            return winrust_common::settings::open("ms-settings:");
        }
        // The activation manager can take seconds to give up on an app that will not start, and the explorer fallback
        // shows its own error: never on the bar's thread (the bar froze until that dialog was closed).
        std::thread::spawn(move || {
            // SAFETY: COM is initialised for this thread alone and released before it ends.
            unsafe {
                let com = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED).is_ok();
                if !activate_app(&id) {
                    let _ = Command::new("explorer.exe").arg(&p).spawn();
                }
                if com {
                    windows::Win32::System::Com::CoUninitialize();
                }
            }
        });
        return;
    }
    // A program is a path to Explorer, and Explorer is not the shell on a WinRust machine: `explorer.exe wt.exe` only
    // opens a folder window, so the Win+X "Terminal" item showed the file manager and a task manager never started.
    if winrust_common::launch::is_program(&p) {
        winrust_common::launch::program(&p);
        return;
    }
    // Everything else through explorer.exe: it hands paths, shortcuts, shell addresses and URIs to the shell with the
    // desktop user's normal token. ShellExecuteW from here would inherit this bar's admin rights, and an elevated app
    // cannot receive files dragged in from normal windows (UIPI), and PrtSc / Win+Shift+S (ms-screenclip:) do not work
    // when started elevated. With an argument and no explorer shell running, explorer.exe hands the target to its COM
    // host and does not become a shell or raise a taskbar.
    //
    // A web link goes to the default browser itself, with the user's token; when the browser cannot be started that way
    // (none found, a packaged one), through explorer.exe like the rest.
    if is_web_link(&p)
        && let Some(browser) = crate::apps::https_handler()
        && winrust_common::proc::spawn_as_user(std::path::Path::new(&browser), std::slice::from_ref(&p)).is_ok()
    {
        return;
    }
    use std::os::windows::process::CommandExt;
    if Command::new("explorer.exe").raw_arg(explorer_arg(&p)).spawn().is_err() {
        ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&p).as_ptr(), null(), null(), SW_SHOWNORMAL);
    }
}

/// An address of the web: the default browser's own business.
fn is_web_link(p: &str) -> bool {
    let p = p.to_ascii_lowercase();
    p.starts_with("https://") || p.starts_with("http://")
}

/// What is handed to explorer.exe as its one argument: always in double quotes. explorer.exe reads its command line by
/// rules of its own, where a comma and an equals sign part the arguments: `explorer.exe https://site/search?q=word` (which is
/// what the standard quoting gives for an argument without spaces) lost everything from the `=` on and opened Documents, and
/// so did a folder with a comma in its name. In quotes it is one target, whatever is in it. A quote cannot be in a path or in
/// an address that is written out properly (`%22`): one that is there is dropped, so nothing can end the quoting early.
fn explorer_arg(target: &str) -> String {
    format!("\"{}\"", target.replace('"', ""))
}

pub(crate) use winrust_common::from_wide as wstr_of;

/// The junk remover (purge, installed on request): lists what it would delete and asks for YES in its own elevated console.
pub(crate) fn purge_installed() -> bool {
    winrust_common::installed(r"purge\purge.exe").is_some()
}

pub(crate) unsafe fn open_purge() {
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        let exe = PathBuf::from(pf).join(r"purge\purge.exe");
        ShellExecuteW(null_mut(), wide("runas").as_ptr(), wide(&exe.to_string_lossy()).as_ptr(), wide("--ask").as_ptr(), null(), SW_SHOWNORMAL);
    }
}

/// WinRust's terminal, once the installer has put it in Program Files: the menus offer it only then.
pub(crate) fn terminal_exe() -> Option<PathBuf> {
    winrust_common::installed(r"rs-term\rs-term.exe")
}

/// WinRust Disk, or the copy still installed under its old name until the next update moves it (`winrust_common::disk`).
pub(crate) fn disk_exe() -> Option<PathBuf> {
    winrust_common::disk::exe_in(&PathBuf::from(std::env::var_os("ProgramFiles")?))
}

/// Opens the terminal, in `dir` when one is given. The bar may run elevated: the terminal gets the user's normal token, and
/// nothing is started rather than a terminal with the bar's admin rights.
pub(crate) fn open_terminal(dir: Option<&std::path::Path>) {
    let Some(exe) = terminal_exe() else { return };
    let args = dir.map(|d| vec!["-d".to_string(), d.display().to_string()]).unwrap_or_default();
    let _ = winrust_common::proc::spawn_as_user(&exe, &args);
}

/// Opens WinRust Disk with the user's normal token (it asks for admin rights itself when it needs them to read the drive).
pub(crate) fn open_disk() {
    if let Some(exe) = disk_exe() {
        let _ = winrust_common::proc::spawn_as_user(&exe, &[]);
    }
}

/// The user's desktop folder (the known folder: it may be redirected, to OneDrive for one).
pub(crate) fn desktop_dir() -> Option<PathBuf> {
    use windows::Win32::{System::Com::CoTaskMemFree, UI::Shell::{FOLDERID_Desktop, KF_FLAG_DEFAULT, SHGetKnownFolderPath}};
    // SAFETY: the shell allocates the string; it is copied and freed here.
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

/// Starts the disk cleaner (rs-du, installed next to the task manager) elevated: it reads the raw volume.
pub(crate) unsafe fn open_cleaner() {
    let Some(pf) = std::env::var_os("ProgramFiles") else { return };
    let exe = PathBuf::from(pf).join(r"rtaskmgr\rs-du.exe");
    if exe.is_file() {
        ShellExecuteW(null_mut(), wide("runas").as_ptr(), wide(&exe.to_string_lossy()).as_ptr(), wide("C: --clean --ask").as_ptr(), null(), SW_SHOWNORMAL);
    }
}

pub(crate) unsafe extern "system" fn find_launcher(h: HWND, lp: LPARAM) -> i32 {
    let mut cls = [0u16; 32];
    let n = GetClassNameW(h, cls.as_mut_ptr(), 32).max(0) as usize;
    if String::from_utf16_lossy(&cls[..n]) == "rs_launcher" {
        *(lp as *mut HWND) = h;
        return 0;
    }
    1
}

/// The Start button and the Win key: opens the Start menu, or closes it when it is open.
pub(crate) unsafe fn start_toggle() {
    ui::panel::toggle(ui::panel::Id::Start, || {
        let a = anchor(0)?;
        apps::pinned_load(); // the search box (rs-launcher) can add to this list from another process
        thread::spawn(apps::load); // apps installed since the last open show up
        // the desktops stand in a row at the launcher's top; a single one that cannot get a neighbour is not worth the row
        let (desks, cur) = vdesk::desktops();
        let can_add = vdesk::can_add(desks.len());
        let list: Vec<ui::taskview::Desk> = if desks.len() < 2 && !can_add {
            Vec::new()
        } else {
            let mini = vdesk::miniatures_on(&desks, cur, a.origin, a.screen);
            wins::desk_tiles(&desks, cur, mini)
        };
        let room = ui::start_panel::StartPanel::bar_room(&a, SCALE.get());
        let panel = ui::start_panel::StartPanel::new(a.side, room, list, can_add, move |p| {
            // SAFETY: keys go to the system, which switches or makes the desktop.
            unsafe {
                match p {
                    ui::start_panel::DeskPick::Go(i) => vdesk::go(cur, i),
                    ui::start_panel::DeskPick::New => vdesk::add(),
                    ui::start_panel::DeskPick::Wallpaper(i) => {
                        if let Some(id) = desks_win::with(|m| m.desks.get(i).map(|d| d.id)) {
                            desks_wall::choose(id);
                        }
                    }
                    ui::start_panel::DeskPick::MainWallpaper(i) => {
                        if let Some(id) = desks_win::with(|m| m.desks.get(i).map(|d| d.id)) {
                            desks_wall::set(id, None);
                        }
                    }
                }
            }
        })
        .desk_walls(vdesk::own()); // the bar's own desktops take a picture each (a right click on a tile)
        Some((Box::new(panel), a))
    });
}

/// "Uninstall" of a Store app in the Start menu: the bar's own question, whose button removes it for this user (on a thread of
/// its own; the app list is read again when it is gone).
pub(crate) unsafe fn remove_confirm(name: String, family: String) {
    ui::panel::toggle(ui::panel::Id::Remove, || {
        let a = anchor(0)?;
        let start = move || {
            let (tx, rx) = std::sync::mpsc::channel();
            let family = family.clone();
            thread::spawn(move || {
                let done = uninstall::remove_store(&family);
                if done.is_ok() {
                    apps::load();
                }
                let _ = tx.send(done);
            });
            rx
        };
        Some((Box::new(ui::remove_popup::RemovePanel::new(&name, start)), a))
    });
}

/// "Uninstall" of a desktop app that has nothing to uninstall: the bar's own card says so, and offers to show the app's folder and, when
/// the Start menu lists it by a shortcut it may move, to take that shortcut off (to the Recycle Bin; the list is read again after).
pub(crate) unsafe fn remove_portable(name: &str, what: uninstall::Portable) {
    ui::panel::toggle(ui::panel::Id::Remove, || {
        let a = anchor(0)?;
        let exe = what.exe.clone();
        let open = move || winrust_common::reveal(&exe.to_string_lossy());
        let recycle = |p: &std::path::Path| {
            let done = uninstall::recycle_shortcut(p); // checked again here, on the worker, right before the operation
            if done.is_ok() {
                apps::load();
            }
            done
        };
        Some((Box::new(ui::remove_popup::RemovePanel::portable(name, &what.exe, what.shortcut, open, recycle)), a))
    });
}

/// The search button.
pub(crate) unsafe fn search_toggle() {
    ui::panel::toggle(ui::panel::Id::Search, || {
        let a = anchor(SEARCH)?;
        let screen_h = a.screen.1 as f32 / SCALE.get();
        Some((Box::new(ui::search_panel::SearchPanel::new(screen_h)), a))
    });
}

/// Right click on Start, and Win+X: the power-user menu (Explorer's own is gone with the bar).
pub(crate) unsafe fn start_menu() {
    if let Some(a) = anchor(0) {
        menus::winx_menu(a);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn explorer_gets_its_target_whole_in_quotes() {
        use super::{explorer_arg, is_web_link};
        // what the search's web chip opens: the `=` must not part the argument
        assert_eq!(explorer_arg("https://www.bing.com/search?q=duet"), r#""https://www.bing.com/search?q=duet""#);
        assert_eq!(explorer_arg("claude://claude.ai/new?q=a%20b%26c"), r#""claude://claude.ai/new?q=a%20b%26c""#);
        assert_eq!(explorer_arg(r"C:\Users\A\Docs, old\a=b.txt"), r#""C:\Users\A\Docs, old\a=b.txt""#);
        assert_eq!(explorer_arg("ms-screenclip:"), r#""ms-screenclip:""#);
        // a quote in it cannot close the quoting and start another argument
        assert_eq!(explorer_arg(r#"https://x/?q=a" /select,C:\"#), r#""https://x/?q=a /select,C:\""#);
        assert!(is_web_link("https://x") && is_web_link("HTTP://x") && !is_web_link("claude://x") && !is_web_link(r"C:\https://x"));
    }

    #[test]
    fn windows_settings_is_told_apart_from_other_store_apps() {
        assert!(super::is_windows_settings("windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel"));
        assert!(super::is_windows_settings("Windows.ImmersiveControlPanel_cw5n1h2txyewy!Microsoft.Windows.ImmersiveControlPanel"));
        assert!(!super::is_windows_settings("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"));
        assert!(!super::is_windows_settings(r"{6D809377-6AF0-444B-8957-A3773F02200E}\rust-settings\rust-settings.exe"));
    }

    #[test]
    fn expands_known_variables_only() {
        let windir = std::env::var("windir").unwrap();
        assert_eq!(super::expand_env(r"%windir%\explorer.exe"), format!(r"{windir}\explorer.exe"));
        assert_eq!(super::expand_env(r"%no_such_var_x%\a.exe"), r"%no_such_var_x%\a.exe");
        assert_eq!(super::expand_env("100% sure"), "100% sure");
    }
}
