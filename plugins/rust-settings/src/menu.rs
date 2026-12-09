//! The right-click menu: the COM extensions programs add to it (`shellex\ContextMenuHandlers` of the classes every file, folder,
//! folder background and drive belongs to). Windows, and our own file manager, skip an extension whose CLSID is a value of
//! "Shell Extensions\Blocked". Only the list of `HKCU` is written, and only with the data "WinRust": a value some other program or
//! the user put there is never changed, and removing rust-settings removes exactly ours (src/install/tools.rs).
// ponytail: only the COM handlers (7-Zip, antivirus, cloud drives...), not the plain "shell\verb" entries; and the words of an
// extension's menu item are not known here (`Entry::item` stays empty): the registry does not hold them, the extension's DLL would
// have to be loaded and asked. rust-explorer's per-handler workers (shellmenu/more.rs) are the way when that is wanted.

use crate::sys;
use windows_sys::Win32::System::Registry::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

const BLOCKED: &str = r"Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked";
/// The data of the values this page writes.
pub const OURS: &str = "WinRust";

/// What is right-clicked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    File,
    Folder,
    /// The empty space of a folder.
    Bg,
    Drive,
}

impl Target {
    pub const ALL: [Target; 4] = [Target::File, Target::Folder, Target::Bg, Target::Drive];
}

/// Who decides whether an extension shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lock {
    /// The switch of this page.
    Free,
    /// The list of `HKLM`: set for every user of the PC.
    Admin,
    /// A value of the user's list that is not ours.
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub clsid: String,
    /// Empty: the registry has no name for it.
    pub name: String,
    /// The words of its menu item, when they are known.
    pub item: String,
    pub on: bool,
    pub lock: Lock,
    pub targets: Vec<Target>,
    /// Its tile: a 24 x 24 glyph and a colour.
    pub glyph: &'static str,
    pub color: u32,
}

/// The tile of an extension whose own icon is not known.
pub const GLYPH: &str = "M9 4h6v4h4v6h-4v6H9v-6H5V8h4z";
const COLORS: [u32; 8] = [0x2b8a3e, 0x1f7ad1, 0xe8590c, 0x1c7ed6, 0x3b5bdb, 0x5c940d, 0xf08c00, 0x862e9c];

const ROOTS: [(&str, &[Target]); 6] = [
    ("*", &[Target::File]),
    ("AllFilesystemObjects", &[Target::File, Target::Folder, Target::Drive]),
    ("Directory", &[Target::Folder]),
    ("Folder", &[Target::Folder, Target::Drive]),
    (r"Directory\Background", &[Target::Bg]),
    ("Drive", &[Target::Drive]),
];

/// A handler's CLSID: the key's default value, or the key's own name.
fn clsid_of(key: &str, value: Option<&str>) -> Option<String> {
    [value.unwrap_or(""), key].into_iter().map(str::trim).find(|s| s.len() == 38 && s.starts_with('{') && s.ends_with('}')).map(str::to_ascii_uppercase)
}

/// Whether an extension shows and who decides it, from the two Blocked lists: it is in the PC's one; the data of the user's value.
fn state(machine: bool, user: Option<&str>) -> (bool, Lock) {
    match (machine, user) {
        (true, _) => (false, Lock::Admin),
        (false, Some(d)) if d != OURS => (false, Lock::Other),
        (false, d) => (d.is_none(), Lock::Free),
    }
}

/// The data of the user's Blocked value of `clsid` (a value that is not text counts as an empty one: Windows blocks on any).
fn blocked_by_user(clsid: &str) -> Option<String> {
    sys::has_value(HKEY_CURRENT_USER, BLOCKED, clsid).then(|| sys::string_long(HKEY_CURRENT_USER, BLOCKED, clsid).unwrap_or_default())
}

/// Every handler once: by name, the nameless ones last.
pub fn entries() -> Vec<Entry> {
    let mut out: Vec<Entry> = vec![];
    for (root, targets) in ROOTS {
        let base = format!(r"{root}\shellex\ContextMenuHandlers");
        for key in sys::subkeys(HKEY_CLASSES_ROOT, &base) {
            let value = sys::string(HKEY_CLASSES_ROOT, &format!(r"{base}\{key}"), "");
            let Some(clsid) = clsid_of(&key, value.as_deref()) else { continue };
            if let Some(e) = out.iter_mut().find(|e| e.clsid == clsid) {
                e.targets.extend(targets.iter().filter(|t| !e.targets.contains(t)).copied().collect::<Vec<_>>());
                continue;
            }
            // the key name says more than the class name ("7-Zip" vs "7-Zip Shell Extension"); a bare CLSID has only the class name
            let name = if key.trim().starts_with('{') { sys::string(HKEY_CLASSES_ROOT, &format!(r"CLSID\{clsid}"), "").unwrap_or_default() } else { key };
            let (on, lock) = state(sys::has_value(HKEY_LOCAL_MACHINE, BLOCKED, &clsid), blocked_by_user(&clsid).as_deref());
            let color = COLORS[clsid.bytes().map(usize::from).sum::<usize>() % COLORS.len()];
            out.push(Entry { name: name.trim().to_string(), item: String::new(), on, lock, targets: targets.to_vec(), glyph: GLYPH, color, clsid });
        }
    }
    out.sort_by_key(|e| (e.name.is_empty(), e.name.to_lowercase()));
    for e in &mut out {
        e.targets.sort_by_key(|t| Target::ALL.iter().position(|a| a == t));
    }
    out
}

/// Shows or hides an extension for this user. False when nothing was changed: a value that is not ours stays as it is.
pub fn set(clsid: &str, on: bool) -> bool {
    if clsid_of(clsid, None).as_deref() != Some(clsid) {
        return false;
    }
    match (blocked_by_user(clsid).as_deref(), on) {
        (Some(OURS), true) => sys::set_hkcu_string(BLOCKED, clsid, ""),
        (None, false) => sys::set_hkcu_string(BLOCKED, clsid, OURS),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clsid_is_the_value_or_the_key_name() {
        let id = "{23170F69-40C1-278A-1000-000100020000}";
        assert_eq!(clsid_of("7-Zip", Some(id)).as_deref(), Some(id));
        assert_eq!(clsid_of(&id.to_lowercase(), None).as_deref(), Some(id));
        assert_eq!(clsid_of("Broken", Some("not a clsid")), None);
    }

    #[test]
    fn only_a_value_of_ours_is_the_switch_of_this_page() {
        assert_eq!(state(false, None), (true, Lock::Free));
        assert_eq!(state(false, Some(OURS)), (false, Lock::Free));
        assert_eq!(state(false, Some("")), (false, Lock::Other), "blocked by the user or another program: not ours to remove");
        assert_eq!(state(true, Some(OURS)), (false, Lock::Admin), "the PC's list wins");
    }
}
