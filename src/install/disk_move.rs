//! Moving the disk map from its old name (`wiztree`) to `winrust-disk`: the file work only, std only, so it is also a test target.
use std::{fs, path::Path};
use winrust_common::disk;

/// Removes the old copy (`Program Files\wiztree`) of the disk map once the new one is in place. Only its own files go, never the
/// folder as a whole: "WizTree" is another company's product and may be installed under the very same folder name, in which
/// case `old_copy` says it is not ours and nothing is touched. A locked exe (the old window still open) is tried `tries` times,
/// 200 ms apart; an exe that stays locked is an error, so the caller knows it has to try again later.
pub(crate) fn wz_retire_old(pf: &Path, tries: u32) -> Result<(), String> {
    if disk::old_copy(pf).is_none() {
        return Ok(());
    }
    let dir = disk::old_dir(pf);
    let mut last = None;
    for t in 0..tries.max(1) {
        last = None;
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            // the exe and what an interrupted swap of the updater leaves next to it (.old, .old<seconds>, .new)
            if n.starts_with(disk::OLD_EXE) && let Err(err) = fs::remove_file(e.path()) && err.kind() != std::io::ErrorKind::NotFound {
                last = Some(format!("{}: {err}", e.path().display()));
            }
        }
        if last.is_none() {
            break;
        }
        if t + 1 < tries {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
    if last.is_none() {
        let _ = fs::remove_dir(&dir); // empty now; a folder that still holds something of somebody else's stays
    }
    last.map_or(Ok(()), Err)
}

/// What the updater does before it retires the old copy: when the old copy is installed and the new name is not, the new exe is
/// written (from the bytes the updater carries) into its own folder, so the user is never left without the disk map. True when an old
/// copy was found, i.e. when the shortcut and the old folder still need attention.
pub(crate) fn wz_adopt(pf: &Path, bytes: &[u8]) -> Result<bool, String> {
    if disk::old_copy(pf).is_none() {
        return Ok(false);
    }
    let new = disk::new_exe(pf);
    if !new.is_file() {
        let dir = new.parent().unwrap_or(pf);
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        fs::write(&new, bytes).map_err(|e| format!("{}: {e}", new.display()))?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, path::PathBuf};

    fn temp(n: &str) -> PathBuf {
        let d = env::temp_dir().join(format!("winrust-disk-move-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// What our own old exe holds: the WinRust name among other bytes (a real WizTree.exe has none).
    const OURS: &str = "MZ.. WinRustDisk WinRust Disk ..";

    fn put_file(p: &Path, s: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, s).unwrap();
    }

    #[test]
    fn retiring_the_old_copy_removes_its_files_and_its_folder() {
        let pf = temp("retire");
        put_file(&pf.join(r"wiztree\wiztree.exe"), OURS);
        put_file(&pf.join(r"wiztree\wiztree.exe.old"), "older");
        put_file(&pf.join(r"winrust-disk\winrust-disk.exe"), "new");
        assert!(wz_retire_old(&pf, 1).is_ok());
        assert!(!pf.join("wiztree").exists(), "nothing of the old copy is left");
        assert!(pf.join(r"winrust-disk\winrust-disk.exe").is_file(), "the new copy is not touched");
        assert!(wz_retire_old(&pf, 1).is_ok(), "a second time finds nothing and is fine");
        let _ = fs::remove_dir_all(&pf);
    }

    #[test]
    fn the_real_wiztree_is_left_alone() {
        let pf = temp("foreign");
        put_file(&pf.join(r"WizTree\WizTree.exe"), "theirs");
        put_file(&pf.join(r"WizTree\WizTree64.exe"), "theirs");
        assert!(wz_retire_old(&pf, 1).is_ok());
        assert!(pf.join(r"WizTree\WizTree.exe").is_file() && pf.join(r"WizTree\WizTree64.exe").is_file());
        assert_eq!(wz_adopt(&pf, b"x"), Ok(false), "and nothing is put beside it");
        assert!(!disk::new_exe(&pf).exists());
        let _ = fs::remove_dir_all(&pf);
    }

    #[test]
    fn a_lone_real_wiztree_exe_is_left_alone_too() {
        let pf = temp("lone");
        put_file(&pf.join(r"wiztree\wiztree.exe"), "MZ.. WizTree by Antibody Software ..");
        assert!(wz_retire_old(&pf, 1).is_ok());
        assert!(pf.join(r"wiztree\wiztree.exe").is_file(), "no WinRust name in it: not ours to delete");
        assert_eq!(wz_adopt(&pf, b"x"), Ok(false));
        let _ = fs::remove_dir_all(&pf);
    }

    #[test]
    fn a_locked_old_exe_is_an_error_to_try_again_later() {
        use std::os::windows::fs::OpenOptionsExt;
        let pf = temp("locked");
        put_file(&pf.join(r"wiztree\wiztree.exe"), OURS);
        // share mode READ only: what a running exe looks like to the deleter (nobody may delete it while it is open)
        let held = fs::OpenOptions::new().read(true).share_mode(1).open(pf.join(r"wiztree\wiztree.exe")).unwrap();
        assert!(wz_retire_old(&pf, 1).is_err());
        assert!(pf.join(r"wiztree\wiztree.exe").is_file(), "nothing was lost");
        drop(held);
        assert!(wz_retire_old(&pf, 1).is_ok());
        let _ = fs::remove_dir_all(&pf);
    }

    #[test]
    fn the_updater_puts_the_new_exe_in_before_anything_is_taken_away() {
        let pf = temp("adopt");
        assert_eq!(wz_adopt(&pf, b"new"), Ok(false), "nothing installed under the old name: nothing to move");
        assert!(!disk::new_exe(&pf).exists(), "the updater never installs what the user does not have");
        put_file(&pf.join(r"wiztree\wiztree.exe"), OURS);
        assert_eq!(wz_adopt(&pf, b"new"), Ok(true));
        assert_eq!(fs::read(disk::new_exe(&pf)).unwrap(), b"new");
        assert!(pf.join(r"wiztree\wiztree.exe").is_file(), "the old copy stays until the move is done");
        assert_eq!(disk::exe_in(&pf), Some(disk::new_exe(&pf)), "from now on everything starts the new one");
        // a second run (the old one was still running the first time) does not rewrite what is there
        fs::write(disk::new_exe(&pf), "newer").unwrap();
        assert_eq!(wz_adopt(&pf, b"new"), Ok(true));
        assert_eq!(fs::read(disk::new_exe(&pf)).unwrap(), b"newer");
        assert!(wz_retire_old(&pf, 1).is_ok());
        assert_eq!(wz_adopt(&pf, b"new"), Ok(false), "done");
        let _ = fs::remove_dir_all(&pf);
    }
}
