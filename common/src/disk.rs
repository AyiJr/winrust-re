//! Where WinRust Disk lives, and what its old name left behind. The program was called `wiztree` until v0.5.9; "WizTree" is
//! another company's product, so it is `winrust-disk` now (`Program Files\winrust-disk\winrust-disk.exe`). A machine that was
//! installed under the old name keeps working until the next update moves it, so everything that starts the program, and the
//! installer that moves it, goes through these functions.
use std::path::{Path, PathBuf};

/// The program, its folder in Program Files and the name of its window-placement file.
pub const NAME: &str = "winrust-disk";
pub const EXE: &str = "winrust-disk.exe";
/// The names before v0.5.10.
pub const OLD_NAME: &str = "wiztree";
pub const OLD_EXE: &str = "wiztree.exe";

/// The exe of the current name, whether it is installed or not.
pub fn new_exe(pf: &Path) -> PathBuf {
    pf.join(NAME).join(EXE)
}

/// The folder of the old name.
pub fn old_dir(pf: &Path) -> PathBuf {
    pf.join(OLD_NAME)
}

/// Our exe carries the WinRust name in its texts (the window class and title, every version since v0.2.1); the real WizTree's
/// WizTree.exe does not.
fn has_mark(bytes: &[u8]) -> bool {
    bytes.windows(7).any(|w| w == b"WinRust")
}

/// An old copy of this program: `Program Files\wiztree\wiztree.exe`, and only when that folder holds nothing but an exe that is
/// ours. The real WizTree installs into the same (case-insensitive) folder name with `WizTree64.exe` and an uninstaller next to
/// it, and a lone `WizTree.exe` there is still not ours without the WinRust name in it: that one is somebody else's product
/// and is never started, moved or deleted by WinRust.
pub fn old_copy(pf: &Path) -> Option<PathBuf> {
    let dir = old_dir(pf);
    let exe = dir.join(OLD_EXE);
    if !exe.is_file() {
        return None;
    }
    let foreign = std::fs::read_dir(&dir).ok()?.flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_lowercase();
        n.ends_with(".exe") && n != OLD_EXE
    });
    (!foreign && std::fs::read(&exe).is_ok_and(|b| has_mark(&b))).then_some(exe)
}

/// The exe to start: the new one, else the old copy that is still there until the next update.
pub fn exe_in(pf: &Path) -> Option<PathBuf> {
    Some(new_exe(pf)).filter(|p| p.is_file()).or_else(|| old_copy(pf))
}

/// `dir` is `%LOCALAPPDATA%\WinRust`: gives the window the place it had under the old name, so it opens where the user left it.
/// Only a missing new file is replaced (a place saved under the new name is newer); the old file goes away once it has been moved.
pub fn carry_place(dir: &Path) -> bool {
    let (old, new) = (dir.join(format!("{OLD_NAME}.place")), dir.join(format!("{NAME}.place")));
    if !old.is_file() {
        return false;
    }
    if new.exists() {
        let _ = std::fs::remove_file(&old);
        return false;
    }
    std::fs::rename(&old, &new).is_ok()
}

/// [`carry_place`] for the signed-in user's own folder.
pub fn carry_place_here() -> bool {
    std::env::var_os("LOCALAPPDATA").is_some_and(|p| carry_place(&PathBuf::from(p).join("WinRust")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("winrust-disk-names-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// What our own old exe holds: the WinRust name among other bytes.
    const OURS: &str = "MZ.. WinRustDisk WinRust Disk ..";

    fn put(p: &Path, s: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, s).unwrap();
    }

    #[test]
    fn the_new_exe_is_preferred_and_the_old_copy_is_the_fallback() {
        let pf = temp("exe");
        assert_eq!(exe_in(&pf), None);
        put(&pf.join(r"wiztree\wiztree.exe"), OURS);
        assert_eq!(exe_in(&pf), Some(pf.join(r"wiztree\wiztree.exe")));
        put(&pf.join(r"winrust-disk\winrust-disk.exe"), "new");
        assert_eq!(exe_in(&pf), Some(pf.join(r"winrust-disk\winrust-disk.exe")));
        let _ = fs::remove_dir_all(&pf);
    }

    #[test]
    fn a_folder_of_the_other_wiztree_is_not_ours() {
        let pf = temp("foreign");
        put(&pf.join(r"WizTree\WizTree.exe"), "theirs");
        put(&pf.join(r"WizTree\WizTree64.exe"), "theirs");
        assert_eq!(old_copy(&pf), None, "the real WizTree next to it: hands off");
        assert_eq!(exe_in(&pf), None);
        let _ = fs::remove_dir_all(&pf);
        // a lone WizTree.exe (no other exe beside it) without our name in it is the real one as well
        let pf = temp("lone");
        put(&pf.join(r"WizTree\WizTree.exe"), "MZ.. WizTree by Antibody Software ..");
        assert_eq!(old_copy(&pf), None, "no WinRust in it: not ours");
        assert_eq!(exe_in(&pf), None);
        let _ = fs::remove_dir_all(&pf);
        // an interrupted swap of ours leaves .old / .new files: those are still ours
        let pf = temp("leftovers");
        put(&pf.join(r"wiztree\wiztree.exe"), OURS);
        put(&pf.join(r"wiztree\wiztree.exe.old"), "ours");
        assert!(old_copy(&pf).is_some());
        let _ = fs::remove_dir_all(&pf);
    }

    #[test]
    fn the_window_place_moves_to_the_new_name() {
        let d = temp("place");
        assert!(!carry_place(&d), "nothing to carry");
        put(&d.join("wiztree.place"), "10 20 1100 700");
        assert!(carry_place(&d));
        assert_eq!(fs::read_to_string(d.join("winrust-disk.place")).unwrap(), "10 20 1100 700");
        assert!(!d.join("wiztree.place").exists(), "moved, not copied");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_place_saved_under_the_new_name_is_not_overwritten() {
        let d = temp("place-new");
        put(&d.join("wiztree.place"), "old");
        put(&d.join("winrust-disk.place"), "new");
        assert!(!carry_place(&d));
        assert_eq!(fs::read_to_string(d.join("winrust-disk.place")).unwrap(), "new");
        assert!(!d.join("wiztree.place").exists(), "the stale one is cleared away");
        let _ = fs::remove_dir_all(&d);
    }
}
