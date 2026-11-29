//! What the window asks of the machine: the shells to start, a running session, the clipboard, the folder's git branch, links. The model
//! talks to a [`Backend`], so a render, a benchmark, a self-test and a unit test run it on a fake (`demo::Fake`) that starts no process
//! and records what it was told; only [`super::live::Real`] opens a pseudo console.
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::vt::term::Term;

/// What a session calls when it has something to say (new output, the process ended): it must be cheap and may run on any thread.
pub type Wake = crate::pty::Notify;

/// The kinds of shell the picker knows; they differ in how they are started and in what shell integration they take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `pwsh.exe`, PowerShell 7.
    Pwsh,
    /// `powershell.exe`, the one that comes with Windows.
    WindowsPowerShell,
    Cmd,
    /// A distribution of the Windows Subsystem for Linux.
    Wsl,
}

/// A shell the user can open a tab with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub kind: Kind,
    /// "PowerShell 7", "Ubuntu (WSL)": what the picker and the tab's tooltip show.
    pub name: String,
    /// What the command line names it with: `pwsh`, `powershell`, `cmd`, `wsl`, or the distribution's own name.
    pub short: String,
    /// The executable.
    pub exe: PathBuf,
    /// The WSL distribution (`wsl.exe -d <name>`).
    pub distro: Option<String>,
}

impl Profile {
    /// The two letters of the profile's chip (the design's `g`).
    #[must_use]
    pub fn glyph(&self) -> &'static str {
        match self.kind {
            Kind::Pwsh => ">_",
            Kind::WindowsPowerShell => "PS",
            Kind::Cmd => "C:",
            Kind::Wsl => "$",
        }
    }

    /// Whether `word` (a command line argument) names this profile.
    #[must_use]
    pub fn matches(&self, word: &str) -> bool {
        let w = word.to_lowercase();
        let w = w.trim_end_matches(".exe");
        !w.is_empty() && (self.short.eq_ignore_ascii_case(w) || self.name.eq_ignore_ascii_case(w) || self.distro.as_deref().is_some_and(|d| d.eq_ignore_ascii_case(w)))
    }
}

/// How a session is asked for.
#[derive(Clone, Debug)]
pub struct Spawn {
    pub profile: Profile,
    pub cwd: Option<PathBuf>,
    pub cols: u16,
    pub rows: u16,
}

/// A running shell: what the window drives. It is a pseudo console and a reader that keeps the terminal below up to date.
pub trait Shell: Send {
    /// The terminal the output goes into; the window locks it for as long as it takes to copy what it draws.
    fn term(&self) -> Arc<Mutex<Term>>;
    fn write(&self, bytes: &[u8]);
    /// The pseudo console and the terminal both take the new size.
    fn resize(&self, cols: u16, rows: u16);
    /// The exit code once the process has ended.
    fn exited(&self) -> Option<u32>;
}

pub trait Backend: Send + Sync {
    /// The shells found on this machine, the default first. WSL distributions join the list a moment after the start.
    fn profiles(&self) -> Vec<Profile>;
    /// Where a tab starts when no folder was asked for.
    fn home(&self) -> PathBuf;
    fn spawn(&self, s: &Spawn, wake: Wake) -> Result<Box<dyn Shell>, String>;
    fn clipboard(&self) -> Option<String>;
    fn set_clipboard(&self, text: &str);
    /// The branch of the git work tree `dir` is in, read from `.git/HEAD`.
    fn branch(&self, dir: &Path) -> Option<String>;
    /// Opens a link (OSC 8) the way the system does.
    fn open_link(&self, uri: &str);
    /// A clock in milliseconds (clicks that follow each other make a word, then a line).
    fn now_ms(&self) -> u64;
    /// The window exists: this is its handle (the clipboard wants an owner).
    fn set_window(&self, _hwnd: isize) {}
    /// The entries of a folder, for completion (empty when it cannot be read).
    fn list_dir(&self, dir: &Path) -> Vec<Entry>;
    /// The names of the commands this machine has (the shells' own and the programs of the PATH), for completion and for guessing what a
    /// mistyped command was meant to be. They may still be being collected: later calls know more.
    fn commands(&self) -> Vec<String>;
    /// How many files `git status` lists as changed in the work tree `dir` is in. It runs a program, so it never runs on the caller's
    /// thread: `done` is called, from any thread, with the count (`None` when `dir` is no work tree or git is not there).
    fn git_dirty(&self, dir: &Path, done: Box<dyn FnOnce(Option<u32>) + Send>);
    /// The time of day as the blocks write it: `17:22`.
    fn local_time(&self) -> String;
    /// The commands run in earlier sessions, the newest first.
    fn history(&self) -> Vec<String>;
    /// A command was run: it joins the history on disk.
    fn remember(&self, cmd: &str);
    /// The settings as they were written (empty when there are none yet).
    fn settings(&self) -> String;
    /// The settings changed: they are written down.
    fn save_settings(&self, text: &str);
}

/// An entry of a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub dir: bool,
}

/// The commands every shell has, besides the programs of the PATH.
pub const BUILTINS: &[&str] = &[
    "cd", "ls", "dir", "cat", "echo", "pwd", "cls", "clear", "exit", "mkdir", "rmdir", "rm", "mv", "cp", "copy", "move", "del", "type", "help", "history", "where", "set", "start", "which", "touch",
    "Get-ChildItem", "Set-Location", "Get-Content", "Get-Process", "Get-Command", "Get-Help", "Select-String", "Write-Host", "New-Item", "Remove-Item", "Copy-Item", "Move-Item", "Invoke-WebRequest",
    "Test-Path", "Get-Location", "Stop-Process", "Out-File", "Measure-Object", "Sort-Object",
];

/// The folder of a git work tree and its branch, from the `HEAD` file: `ref: refs/heads/main` is `main`, a detached head is its first
/// seven characters. `dir` and the folders above it are tried; a `.git` file (a work tree of a worktree or a submodule) is followed.
#[must_use]
pub fn git_branch(dir: &Path) -> Option<String> {
    for d in dir.ancestors() {
        let dot = d.join(".git");
        let head = if dot.is_dir() {
            dot.join("HEAD")
        } else if dot.is_file() {
            let text = std::fs::read_to_string(&dot).ok()?;
            let at = text.strip_prefix("gitdir:")?.trim();
            let at = Path::new(at);
            if at.is_absolute() { at.join("HEAD") } else { d.join(at).join("HEAD") }
        } else {
            continue;
        };
        let text = std::fs::read_to_string(head).ok()?;
        let text = text.trim();
        return Some(match text.strip_prefix("ref: ") {
            Some(r) => r.strip_prefix("refs/heads/").unwrap_or(r).to_owned(),
            None => text.chars().take(7).collect(),
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prof(kind: Kind, name: &str, short: &str, distro: Option<&str>) -> Profile {
        Profile { kind, name: name.into(), short: short.into(), exe: PathBuf::from("x.exe"), distro: distro.map(str::to_owned) }
    }

    #[test]
    fn a_profile_answers_to_its_short_name_its_name_and_its_distribution() {
        let ubuntu = prof(Kind::Wsl, "Ubuntu (WSL)", "Ubuntu", Some("Ubuntu"));
        assert!(ubuntu.matches("ubuntu") && ubuntu.matches("UBUNTU (WSL)"));
        let pwsh = prof(Kind::Pwsh, "PowerShell 7", "pwsh", None);
        assert!(pwsh.matches("pwsh") && pwsh.matches("PWSH.EXE") && !pwsh.matches("powershell") && !pwsh.matches(""));
    }

    #[test]
    fn the_branch_is_read_from_head() {
        let root = std::env::temp_dir().join(format!("rs-term-git-{}", std::process::id()));
        let sub = root.join("a").join("b");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(root.join(".git").join("HEAD"), "ref: refs/heads/ui-v2\n").unwrap();
        assert_eq!(git_branch(&sub).as_deref(), Some("ui-v2"));
        std::fs::write(root.join(".git").join("HEAD"), "0123456789abcdef\n").unwrap();
        assert_eq!(git_branch(&root).as_deref(), Some("0123456"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
