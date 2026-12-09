//! WinRust Terminal, the Warp-based terminal built by the CI of github.com/limeflash/winrust-terminal. It is too big to ride
//! inside WinRust.exe (a 150 MB zip, 360 MB unpacked), so the installer downloads its latest release, checks the zip against the
//! release's `.sha256` and unpacks it into `Program Files\winrust-terminal`; the daily update does the same when a newer release is
//! out, and brings it to a machine that still has only the old built-in terminal. When the download cannot be made, the installer
//! puts in the old rs-term from its payload instead, so the Terminal row never ends up empty.
//!
//! The open terminals are never ended by an update: their shells and whatever runs in them would go too. A file in use cannot be
//! overwritten but can be renamed, so each old file is moved aside (`<name>.old`, deleted by a later update) and the new one is
//! moved in; the next window starts the new exe.
//!
//! The zip is trusted as far as HTTPS to github.com and the repository's write access go: the `.sha256` comes from the same
//! release, so it catches a broken download, not a forged release. Signing the zip with the WinRust update key comes later.
use crate::*;
use winrust_common::terminal as wt;

const REPO: &str = "https://github.com/limeflash/winrust-terminal/releases";
const ZIP: &str = "WinRustTerminal-x64.zip";
/// In the terminal's folder: the release tag it was unpacked from.
const VERSION: &str = "version.txt";
/// The terminal's Start menu shortcut, the name search and the bar's Start show it under (the same for the old terminal).
pub(crate) const TERM_LNK: &str = "Terminal";

pub(crate) fn wt_dir() -> PathBuf {
    program_files().join(wt::DIR)
}

/// The new terminal is installed (its exe is in its folder).
pub(crate) fn wt_installed() -> bool {
    wt::new_exe(&program_files()).is_file()
}

/// The release tag the installed copy came from, empty when unknown.
fn installed_tag() -> String {
    fs::read_to_string(wt_dir().join(VERSION)).map(|s| s.trim().to_string()).unwrap_or_default()
}

fn curl() -> String {
    PathBuf::from(env::var("SystemRoot").unwrap_or(r"C:\Windows".into())).join(r"System32\curl.exe").display().to_string()
}

/// The latest release's tag: GitHub redirects `releases/latest` to `releases/tag/<tag>`, and to the release list when there is none.
fn latest_tag() -> Result<String, String> {
    let url = out(&curl(), &["-fsSL", "--retry", "2", "--max-time", "60", "-o", "NUL", "-w", "%{url_effective}", &format!("{REPO}/latest")])?;
    tag_of(&url).ok_or_else(|| t!("в репозитории терминала ещё нет релиза", "the terminal's repository has no release yet", ja: "ターミナルのリポジトリにはまだリリースがありません", pt: "o repositório do terminal ainda não tem versão publicada", zh: "终端的仓库还没有发布版本").to_string())
}

fn tag_of(url: &str) -> Option<String> {
    let tag = url.trim().split("/releases/tag/").nth(1)?.trim_end_matches('/');
    (!tag.is_empty() && !tag.contains('/')).then(|| tag.to_string())
}

/// A newer tag than the installed one. Tags that do not read as versions are compared for equality only.
fn is_newer(latest: &str, installed: &str) -> bool {
    match (update::ver(latest), update::ver(installed)) {
        (Some(l), Some(i)) => l > i,
        _ => latest != installed,
    }
}

/// Downloads release `tag`, checks it, unpacks it next to the terminal's folder and moves it in. The work folders are under Program
/// Files (admin-only), so a normal user cannot swap a file between the check and the move.
fn install_release(tag: &str) -> Result<(), String> {
    let pf = program_files();
    let work = pf.join(format!("{}.download", wt::DIR));
    let stage = pf.join(format!("{}.new", wt::DIR));
    let _ = fs::remove_dir_all(&work);
    let _ = fs::remove_dir_all(&stage);
    let r = (|| {
        fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
        let (zip, sum) = (work.join(ZIP), work.join(format!("{ZIP}.sha256")));
        for (dst, name) in [(&zip, ZIP.to_string()), (&sum, format!("{ZIP}.sha256"))] {
            let url = format!("{REPO}/download/{tag}/{name}");
            run(&curl(), &["-fsSL", "--retry", "2", "--max-time", "1800", "-o", &dst.display().to_string(), &url])?;
        }
        let want = fs::read_to_string(&sum).map_err(|e| e.to_string())?.split_whitespace().next().unwrap_or_default().to_lowercase();
        let got = update::sha256_hex(&fs::read(&zip).map_err(|e| e.to_string())?);
        if want.len() != 64 || got != want {
            return Err(tf!("{ZIP}: хеш не совпадает с {ZIP}.sha256", "{ZIP}: hash does not match {ZIP}.sha256", ja: "{ZIP}: ハッシュが {ZIP}.sha256 と一致しません", pt: "{ZIP}: o hash não corresponde a {ZIP}.sha256", zh: "{ZIP}：哈希与 {ZIP}.sha256 不匹配"));
        }
        fs::create_dir_all(&stage).map_err(|e| format!("{}: {e}", stage.display()))?;
        let tar = PathBuf::from(env::var("SystemRoot").unwrap_or(r"C:\Windows".into())).join(r"System32\tar.exe");
        run(&tar.display().to_string(), &["-xf", &zip.display().to_string(), "-C", &stage.display().to_string()])?;
        if !stage.join(wt::EXE).is_file() {
            return Err(tf!("в {ZIP} нет {}", "{ZIP} has no {}", ja: "{ZIP} に {} がありません", pt: "{ZIP} não contém {}", zh: "{ZIP} 中没有 {}", wt::EXE));
        }
        fs::write(stage.join(VERSION), tag).map_err(|e| e.to_string())?;
        sweep_old(&wt_dir());
        move_in(&stage, &wt_dir())
    })();
    let _ = fs::remove_dir_all(&work);
    let _ = fs::remove_dir_all(&stage);
    r
}

/// Deletes the `.old` files earlier updates moved aside, where their program has exited since (the others stay for next time).
fn sweep_old(dir: &Path) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            sweep_old(&p);
        } else if e.file_name().to_string_lossy().contains(".old") {
            let _ = fs::remove_file(p);
        }
    }
}

/// Every file of `new` into `dir`, the same relative path: a file already there is renamed aside first (it may be in use). All or
/// nothing: on a failure the files moved so far go back. An empty or missing `dir` simply becomes `new`.
pub(crate) fn move_in(new: &Path, dir: &Path) -> Result<(), String> {
    if fs::read_dir(dir).map_or(true, |mut d| d.next().is_none()) {
        let _ = fs::remove_dir(dir);
        return fs::rename(new, dir).map_err(|e| format!("{}: {e}", dir.display()));
    }
    let mut files = vec![];
    list_files(new, Path::new(""), &mut files).map_err(|e| format!("{}: {e}", new.display()))?;
    let mut done: Vec<(PathBuf, Option<PathBuf>)> = vec![]; // (moved in, the old file kept aside)
    let r = files.iter().try_for_each(|rel| {
        let (src, dst) = (new.join(rel), dir.join(rel));
        let err = |e: std::io::Error| format!("{}: {e}", dst.display());
        if let Some(p) = dst.parent() {
            fs::create_dir_all(p).map_err(err)?;
        }
        let old = if dst.exists() {
            let old = aside(&dst);
            fs::rename(&dst, &old).map_err(err)?;
            Some(old)
        } else {
            None
        };
        match fs::rename(&src, &dst) {
            Ok(()) => {
                done.push((dst, old));
                Ok(())
            }
            Err(e) => {
                if let Some(old) = old {
                    let _ = fs::rename(&old, &dst);
                }
                Err(err(e))
            }
        }
    });
    if r.is_err() {
        for (dst, old) in done.into_iter().rev() {
            let _ = fs::remove_file(&dst);
            if let Some(old) = old {
                let _ = fs::rename(old, &dst);
            }
        }
    }
    r
}

fn list_files(root: &Path, rel: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for e in fs::read_dir(root.join(rel))? {
        let e = e?;
        let r = rel.join(e.file_name());
        if e.file_type()?.is_dir() { list_files(root, &r, out)? } else { out.push(r) }
    }
    Ok(())
}

/// A free name to move `dst` aside to: a previous `.old` may still be in use.
fn aside(dst: &Path) -> PathBuf {
    let old = PathBuf::from(format!("{}.old", dst.display()));
    let _ = fs::remove_file(&old);
    if !old.exists() {
        return old;
    }
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    PathBuf::from(format!("{}.old{t}", dst.display()))
}

/// The new terminal is in: the Start menu shortcut points at it, and the old built-in terminal goes when it is not running (an open
/// rs-term window is left alone with its shells; the next update removes it).
fn after_new() {
    soft(&tf!("ярлык «{TERM_LNK}» в меню Пуск не создан", "Start menu shortcut '{TERM_LNK}' was not created", ja: "スタート メニューのショートカット '{TERM_LNK}' を作成できませんでした", pt: "O atalho '{TERM_LNK}' do menu Iniciar não foi criado", zh: "开始菜单快捷方式「{TERM_LNK}」未创建"), shortcut(&start_lnk(TERM_LNK), &wt::new_exe(&program_files()), ""));
    let old = term_dir();
    if old.join(wt::OLD_EXE).is_file() && fs::remove_file(old.join(wt::OLD_EXE)).is_ok() {
        let _ = fs::remove_dir_all(&old);
    }
}

/// The installer's Terminal row: the latest WinRust Terminal, or the old built-in one when it cannot be downloaded.
pub(crate) fn term_install() -> Result<(), String> {
    let got = latest_tag().and_then(|tag| if wt_installed() && !is_newer(&tag, &installed_tag()) { Ok(()) } else { install_release(&tag) });
    match got {
        Ok(()) => {
            after_new();
            Ok(())
        }
        Err(e) => {
            log(&format!("terminal: {e}"));
            if wt_installed() {
                // a copy is already there and works: the update is only put off
                soft(t!("новая версия терминала не скачана", "the terminal's new version was not downloaded", ja: "ターミナルの新しいバージョンをダウンロードできませんでした", pt: "a nova versão do terminal não foi baixada", zh: "终端的新版本未能下载"), Err(e));
                return Ok(());
            }
            soft(t!("WinRust Terminal не скачан, поставлен встроенный rs-term", "WinRust Terminal was not downloaded, the built-in rs-term was installed", ja: "WinRust Terminal をダウンロードできなかったため、内蔵の rs-term をインストールしました", pt: "O WinRust Terminal não foi baixado; o rs-term embutido foi instalado", zh: "WinRust Terminal 未能下载，已改装内置的 rs-term"), Err(e));
            old_term_install()
        }
    }
}

/// Removing it ends the open terminals: the folders cannot go while their exes run.
pub(crate) fn term_uninstall() -> Result<(), String> {
    let new = tool_remove(wt::EXE, &wt_dir(), Some(TERM_LNK));
    let old = tool_remove(TERM_EXE, &term_dir(), None);
    new.and(old)
}

/// Either terminal is installed.
pub(crate) fn term_installed() -> bool {
    wt::exe_in(&program_files()).is_some()
}

/// The daily update's part: a newer release replaces the installed copy, and a machine with only the old built-in terminal gets the
/// new one. A machine where the user did not install a terminal gets none. Empty when there was nothing to do.
pub(crate) fn term_refresh() -> Result<String, String> {
    let (new, old) = (wt_installed(), term_dir().join(TERM_EXE).is_file());
    if !new && !old {
        return Ok(String::new());
    }
    if new && old {
        after_new(); // an rs-term that was running at the last update
    }
    let tag = match latest_tag() {
        Ok(t) => t,
        Err(e) if update::is_not_found(&e) => return Ok(String::new()),
        Err(e) => return Err(format!("terminal: {e}")),
    };
    if new && !is_newer(&tag, &installed_tag()) {
        return Ok(String::new());
    }
    install_release(&tag).map_err(|e| format!("terminal {tag}: {e}"))?;
    let n = WARN.lock().unwrap().len();
    after_new();
    let w: Vec<String> = WARN.lock().unwrap().drain(n..).collect(); // after_new's warnings go to the update log, not to a window
    Ok(if w.is_empty() { format!("WinRust Terminal {tag}") } else { format!("WinRust Terminal {tag} ({})", w.join("; ")) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The real download, into a Program Files of its own: `cargo test --release --test installer-bin -- --ignored downloads`.
    #[test]
    #[ignore = "network: downloads the latest release (150 MB)"]
    fn downloads_the_latest_release() {
        let pf = env::temp_dir().join(format!("winrust-wt-pf-{}", std::process::id()));
        let _ = fs::remove_dir_all(&pf);
        fs::create_dir_all(&pf).unwrap();
        // SAFETY: this test is the only one that reads ProgramFiles while it runs (run it on its own, as above)
        unsafe { env::set_var("ProgramFiles", &pf) };
        let tag = latest_tag().unwrap();
        install_release(&tag).unwrap();
        assert!(wt_installed() && installed_tag() == tag);
        assert!(wt_dir().join(r"resources\settings_schema.json").is_file());
        // a second time over the installed copy: the files move aside and the next update sweeps them
        install_release(&tag).unwrap();
        assert!(wt_dir().join("warp-oss.exe.old").is_file());
        sweep_old(&wt_dir());
        assert!(!wt_dir().join("warp-oss.exe.old").exists());
        assert!(!pf.join("winrust-terminal.new").exists() && !pf.join("winrust-terminal.download").exists());
        let _ = fs::remove_dir_all(&pf);
    }

    #[test]
    fn tags() {
        assert_eq!(tag_of("https://github.com/limeflash/winrust-terminal/releases/tag/v0.1.0").as_deref(), Some("v0.1.0"));
        assert_eq!(tag_of("https://github.com/limeflash/winrust-terminal/releases/tag/v0.1.0/\n").as_deref(), Some("v0.1.0"));
        assert_eq!(tag_of("https://github.com/limeflash/winrust-terminal/releases"), None);
        assert!(is_newer("v0.2.0", "v0.1.9"));
        assert!(is_newer("v0.1.0", ""));
        assert!(!is_newer("v0.1.0", "v0.1.0"));
        assert!(!is_newer("v0.1.0", "v0.2.0")); // never back
    }

    fn tree(root: &Path, files: &[(&str, &str)]) {
        for (p, s) in files {
            let f = root.join(p);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, s).unwrap();
        }
    }

    #[test]
    fn moves_over_an_installed_copy() {
        let base = env::temp_dir().join(format!("winrust-wt-move-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (new, dir) = (base.join("new"), base.join("dir"));
        tree(&dir, &[("warp-oss.exe", "old"), (r"resources\a.txt", "old a"), ("gone.dll", "stays")]);
        tree(&new, &[("warp-oss.exe", "new"), (r"resources\a.txt", "new a"), (r"resources\b\c.txt", "c")]);
        move_in(&new, &dir).unwrap();
        assert_eq!(fs::read_to_string(dir.join("warp-oss.exe")).unwrap(), "new");
        assert_eq!(fs::read_to_string(dir.join(r"resources\a.txt")).unwrap(), "new a");
        assert_eq!(fs::read_to_string(dir.join(r"resources\b\c.txt")).unwrap(), "c");
        assert_eq!(fs::read_to_string(dir.join("warp-oss.exe.old")).unwrap(), "old");
        sweep_old(&dir);
        assert!(!dir.join("warp-oss.exe.old").exists() && !dir.join(r"resources\a.txt.old").exists());
        assert!(dir.join("gone.dll").exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn first_install_is_a_rename() {
        let base = env::temp_dir().join(format!("winrust-wt-first-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (new, dir) = (base.join("new"), base.join("dir"));
        tree(&new, &[("warp-oss.exe", "new")]);
        move_in(&new, &dir).unwrap();
        assert!(!new.exists());
        assert_eq!(fs::read_to_string(dir.join("warp-oss.exe")).unwrap(), "new");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_failure_puts_everything_back() {
        let base = env::temp_dir().join(format!("winrust-wt-back-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (new, dir) = (base.join("new"), base.join("dir"));
        tree(&dir, &[("a.txt", "old a"), ("z", "a file where the new copy has a folder")]);
        tree(&new, &[("a.txt", "new a"), (r"z\inner.txt", "x")]);
        assert!(move_in(&new, &dir).is_err());
        assert_eq!(fs::read_to_string(dir.join("a.txt")).unwrap(), "old a");
        assert!(!dir.join("a.txt.old").exists());
        let _ = fs::remove_dir_all(&base);
    }
}
