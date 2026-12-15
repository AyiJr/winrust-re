//! topbar: while rust-explorer replaces Explorer, the File Explorer pin and the Rust Explorer pin are one button, and the folders
//! and Explorer command lines the bar opens go to it (after upstream #380). A shortcut of Explorer's that names a shell address
//! (Control Panel, a Settings page) stays Windows'. Shares its items through `super::*`.
use super::*;
use winrust_common::files::{Target, windows_explorer};

/// What the one button is called (its tip, its menu).
pub(crate) const NAME: &str = "Rust Explorer";
/// The line of `unpinned.txt` that says the user took that button off the bar.
pub(crate) const UNPINNED: &str = "winrust:file-manager|";
/// The app id of the File Explorer pin Windows makes (a shortcut with no exe of its own).
const EXPLORER_AUMID: &str = "microsoft.windows.explorer";

thread_local! {
    /// rust-explorer while it replaces Explorer, as it was when the pins were read.
    pub(crate) static INSTALLED: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

pub(crate) fn replacement() -> Option<PathBuf> {
    INSTALLED.with_borrow(Clone::clone)
}

/// `exe` is rust-explorer: the installed one, or the copy the launcher or the installer's topbar folder keeps.
fn default_rust_link(exe: &str, installed: &std::path::Path) -> bool {
    let key = |p: &str| p.replace('/', "\\").to_lowercase();
    let exe = key(exe);
    if key(&installed.to_string_lossy()) == exe {
        return true;
    }
    [("LOCALAPPDATA", r"plugin-launcher\bin\rust-explorer.exe"), ("ProgramFiles", r"topbar\rust-explorer.exe")]
        .iter()
        .any(|(base, path)| std::env::var_os(base).is_some_and(|base| key(&PathBuf::from(base).join(path).to_string_lossy()) == exe))
}

/// The file path a shortcut holds ("" when it has none, as the stock File Explorer pin), not what `lnk_target` falls back to.
unsafe fn link_path(lnk: &[u16]) -> Option<String> {
    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    link.cast::<IPersistFile>().ok()?.Load(PCWSTR(lnk.as_ptr()), STGM(0)).ok()?;
    let mut b = [0u16; 520];
    link.GetPath(&mut b, null_mut(), 0).ok()?;
    Some(expand_env(&wstr_of(&b)))
}

/// A pin of `exe` (with `args`, the app id `id`) is the file manager's button: Explorer's own pin or rust-explorer's, with no
/// arguments (a pin that opens a folder is another button). `link` is its shortcut when it has one: an icon that points at explorer.exe
/// is no proof, since some shortcuts that have no exe borrow it, so such a shortcut must name explorer.exe itself or carry its id.
pub(crate) unsafe fn is_alias(link: Option<&[u16]>, exe: &str, args: &str, id: &str, installed: &std::path::Path) -> bool {
    args.trim().is_empty()
        && (default_rust_link(exe, installed)
            || (id.eq_ignore_ascii_case(EXPLORER_AUMID) && (exe.is_empty() || windows_explorer(exe)))
            || (windows_explorer(exe) && link.is_none_or(|lnk| link_path(lnk).is_some_and(|p| windows_explorer(&p)))))
}

/// What opening `path` (a shortcut, a folder, `/select,file`) asks of a file manager, None when it is not for one.
pub(crate) unsafe fn target(path: &str, installed: &std::path::Path) -> Option<Target> {
    if path.to_lowercase().ends_with(".lnk") {
        let lnk = wide(path);
        let direct = link_path(&lnk)?;
        let args = lnk_args(&lnk);
        if windows_explorer(&direct) || default_rust_link(&direct, installed) {
            return Target::explorer_args(&expand_env(&args));
        }
        if direct.is_empty() && args.is_empty() && lnk_aumid(&lnk).eq_ignore_ascii_case(EXPLORER_AUMID) {
            return Some(Target::Default);
        }
        return Target::directory(&direct);
    }
    if path.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("/select,")) {
        return Target::explorer_args(&expand_env(path));
    }
    Target::directory(&expand_env(path))
}

/// `w` (of `exe`) is a window of rust-explorer's file manager, not its desktop.
pub(crate) unsafe fn window(w: HWND, exe: &str) -> bool {
    if !std::path::Path::new(exe).file_name().is_some_and(|name| name.eq_ignore_ascii_case("rust-explorer.exe")) {
        return false;
    }
    let mut class = [0; 32];
    let n = GetClassNameW(w, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
    String::from_utf16_lossy(&class[..n]) == "RustExplorer"
}
