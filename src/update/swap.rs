//! Replaces installed exes with a downloaded one, all targets or none. A running exe cannot be overwritten but can be
//! renamed: the old one becomes `<name>.old` (deleted by the next run). The new file is staged as `<name>.new` first and
//! moved in with one rename, so a power cut never leaves a half-written exe. Also a test target (std only).
use std::{fs, path::{Path, PathBuf}};

fn with_ext(p: &Path, ext: &str) -> PathBuf {
    PathBuf::from(format!("{}.{ext}", p.display()))
}

/// A free name for the old file: a previous `.old` may still belong to a running program.
fn aside(dst: &Path) -> PathBuf {
    let old = with_ext(dst, "old");
    let _ = fs::remove_file(&old);
    if !old.exists() {
        return old;
    }
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    with_ext(dst, &format!("old{t}"))
}

/// Puts the old copy back when a swap was cut short (power loss or a kill between the two renames of `swap_all`) and the exe is
/// missing: the program would be gone for good, and the sweep that deletes `.old` files must never run before this. The
/// `.old` (or `.old<seconds>`) kept aside is preferred, the staged `.new` is the fallback. True when something was put back.
pub(crate) fn restore_missing(t: &Path) -> bool {
    if t.exists() {
        return false;
    }
    let (Some(dir), Some(name)) = (t.parent(), t.file_name().map(|n| n.to_string_lossy().to_lowercase())) else { return false };
    let mut found: Vec<(u8, std::time::SystemTime, PathBuf)> = vec![];
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        let rank = if n.starts_with(&format!("{name}.old")) { 0 } else if n == format!("{name}.new") { 1 } else { continue };
        if let Ok(m) = e.metadata().and_then(|m| m.modified()) {
            found.push((rank, m, e.path()));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1))); // the .old first, the newest of several
    found.into_iter().any(|(_, _, p)| fs::rename(p, t).is_ok())
}

/// Keep recovery copies when the executable is still missing; the next update can retry.
pub(crate) fn sweep_target(t: &Path) -> Result<(), String> {
    let (Some(dir), Some(name)) = (t.parent(), t.file_name().map(|n| n.to_string_lossy().to_lowercase())) else { return Ok(()) };
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if n.starts_with(&format!("{name}.old")) || n == format!("{name}.new") {
            if !t.is_file() {
                return Err(format!("{}: recovery failed; retained update files for retry", t.display()));
            }
            let _ = fs::remove_file(e.path());
        }
    }
    Ok(())
}

pub(crate) fn swap_all(new: &Path, targets: &[PathBuf]) -> Result<(), String> {
    let err = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    for t in targets {
        let stage = with_ext(t, "new");
        if let Err(e) = fs::copy(new, &stage) {
            targets.iter().for_each(|t| drop(fs::remove_file(with_ext(t, "new"))));
            return Err(err(t, e));
        }
    }
    let mut done: Vec<(&PathBuf, PathBuf)> = vec![];
    for t in targets {
        let old = aside(t);
        // Err(message, the exe is gone: only its .old and .new are left)
        let moved = match fs::rename(t, &old) {
            Err(e) => Err((err(t, e), false)),
            Ok(()) => fs::rename(with_ext(t, "new"), t).map_err(|e| match fs::rename(&old, t) {
                Ok(()) => (err(t, e), false),
                Err(back) => (format!("{}; rollback {}: {back}", err(t, e), t.display()), true),
            }),
        };
        match moved {
            Ok(()) => done.push((t, old)),
            Err((e, gone)) => {
                let mut errors = vec![e];
                let mut lost: Vec<&PathBuf> = if gone { vec![t] } else { vec![] };
                for (d, o) in done.iter().rev() {
                    // the new file goes aside first: a rename cannot replace a read-only one, and it stays if the old one cannot come back
                    if let Err(back) = fs::rename(d, with_ext(d, "new")).and_then(|_| fs::rename(o, d)) {
                        errors.push(format!("rollback {}: {back}", d.display()));
                        if !d.exists() {
                            lost.push(d);
                        }
                    }
                }
                // what a missing exe is rebuilt from (the next sweep) is kept
                for t in targets.iter().filter(|t| !lost.contains(t)) {
                    let _ = fs::remove_file(with_ext(t, "new"));
                }
                return Err(errors.join("; "));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("winrust-swap-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn all_targets_get_the_new_file_and_keep_the_old_one_aside() {
        let d = dir("ok");
        let (a, b, n) = (d.join("a.exe"), d.join("b.exe"), d.join("n"));
        fs::write(&a, "old").unwrap();
        fs::write(&b, "old").unwrap();
        fs::write(&n, "new").unwrap();
        swap_all(&n, &[a.clone(), b.clone()]).unwrap();
        assert_eq!((fs::read_to_string(&a).unwrap(), fs::read_to_string(&b).unwrap()), ("new".into(), "new".into()));
        assert_eq!(fs::read_to_string(d.join("a.exe.old")).unwrap(), "old");
        assert!(!d.join("a.exe.new").exists());
    }

    #[test]
    fn a_failure_on_the_second_target_restores_the_first() {
        let d = dir("fail");
        let (a, b, n) = (d.join("a.exe"), d.join("b.exe"), d.join("n")); // b.exe does not exist: its rename fails
        fs::write(&a, "old").unwrap();
        fs::write(&n, "new").unwrap();
        assert!(swap_all(&n, &[a.clone(), b]).is_err());
        assert_eq!(fs::read_to_string(&a).unwrap(), "old");
        assert!(!d.join("a.exe.new").exists() && !d.join("b.exe.new").exists());
    }

    #[test]
    fn a_rollback_gets_the_old_file_back_even_over_a_read_only_new_one() {
        let d = dir("ro");
        let (a, b, n) = (d.join("a.exe"), d.join("b.exe"), d.join("n")); // b.exe does not exist: its rename fails after a.exe was swapped
        fs::write(&a, "old").unwrap();
        fs::write(&n, "new").unwrap();
        let mut p = fs::metadata(&n).unwrap().permissions();
        p.set_readonly(true); // the copies are read-only too: a rename cannot replace those, the new file has to be moved off first
        fs::set_permissions(&n, p).unwrap();
        assert!(swap_all(&n, &[a.clone(), b]).is_err());
        assert_eq!(fs::read_to_string(&a).unwrap(), "old");
        assert!(!d.join("a.exe.old").exists());
        for e in fs::read_dir(&d).unwrap().flatten() {
            let mut p = e.metadata().unwrap().permissions();
            p.set_readonly(false);
            let _ = fs::set_permissions(e.path(), p);
        }
    }

    #[test]
    fn an_interrupted_swap_gets_its_exe_back() {
        let d = dir("cut");
        let a = d.join("a.exe");
        fs::write(d.join("a.exe.old"), "old").unwrap(); // cut between the two renames: only the .old and the staged .new are left
        fs::write(d.join("a.exe.new"), "new").unwrap();
        assert!(restore_missing(&a));
        assert_eq!(fs::read_to_string(&a).unwrap(), "old");
        assert!(!restore_missing(&a), "a live exe is left alone");
        let b = d.join("b.exe");
        fs::write(d.join("b.exe.new"), "new").unwrap();
        assert!(restore_missing(&b) && fs::read_to_string(&b).unwrap() == "new");
        assert!(!restore_missing(&d.join("c.exe")), "nothing to restore");
    }

    #[test]
    fn sweep_keeps_recovery_files_when_target_is_missing() {
        let d = dir("sweep-missing");
        let a = d.join("a.exe");
        let old = d.join("a.exe.old");
        let new = d.join("a.exe.new");
        fs::write(&old, "old").unwrap();
        fs::write(&new, "new").unwrap();
        assert!(sweep_target(&a).is_err());
        assert!(old.exists() && new.exists());
        fs::write(&a, "restored").unwrap();
        sweep_target(&a).unwrap();
        assert!(!old.exists() && !new.exists());
    }

    #[test]
    fn a_failed_copy_touches_nothing() {
        let d = dir("copy");
        let (a, n) = (d.join("a.exe"), d.join("n"));
        fs::write(&a, "old").unwrap();
        fs::write(&n, "new").unwrap();
        assert!(swap_all(&n, &[a.clone(), d.join("no-such-dir").join("b.exe")]).is_err());
        assert_eq!(fs::read_to_string(&a).unwrap(), "old");
        assert!(!d.join("a.exe.new").exists());
    }
}
