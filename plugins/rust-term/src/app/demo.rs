//! The made-up machine of the design (Terminal.v2.html): a [`Fake`] backend that starts no process and records what it was told, with
//! the design's shells, folders, commands and history. Its shells' output is written by hand (`states`, the tests), with the marks the
//! shell integration writes, so the blocks come out of the real parser.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use winrust_ui::core::App;

use super::backend::{Backend, Entry, Kind, Profile, Shell, Spawn, Wake};
use crate::vt::term::Term;

/// What was done to a made-up session.
#[derive(Default)]
pub struct Rec {
    pub written: Mutex<Vec<u8>>,
    pub resizes: Mutex<Vec<(u16, u16)>>,
    pub exit: Mutex<Option<u32>>,
}

pub struct FakeShell {
    term: Arc<Mutex<Term>>,
    pub rec: Arc<Rec>,
}

impl Shell for FakeShell {
    fn term(&self) -> Arc<Mutex<Term>> {
        Arc::clone(&self.term)
    }
    fn write(&self, bytes: &[u8]) {
        self.rec.written.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(bytes);
    }
    fn resize(&self, cols: u16, rows: u16) {
        self.rec.resizes.lock().unwrap_or_else(|e| e.into_inner()).push((cols, rows));
        let mut t = self.term.lock().unwrap_or_else(|e| e.into_inner());
        t.asked(usize::from(cols), usize::from(rows));
        t.resize(usize::from(cols), usize::from(rows));
    }
    fn exited(&self) -> Option<u32> {
        *self.rec.exit.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// A session the fake started: what the tests and the states reach it by.
#[cfg_attr(not(test), allow(dead_code))] // the tests look at where it was started
pub struct Made {
    pub cwd: Option<PathBuf>,
    pub term: Arc<Mutex<Term>>,
    pub rec: Arc<Rec>,
}

pub struct Fake {
    pub profiles: Vec<Profile>,
    pub clip: Mutex<Option<String>>,
    pub made: Mutex<Vec<Made>>,
    pub clock: AtomicU64,
    pub links: Mutex<Vec<String>>,
    /// Starting a shell fails with this.
    pub fail: Mutex<Option<String>>,
    /// What the clipboard held was asked for this many times.
    pub pastes: AtomicU64,
    /// The time of day the blocks are stamped with.
    pub time: Mutex<String>,
    /// The history of earlier sessions (the newest first) and what was run in this one.
    pub history: Mutex<Vec<String>>,
    pub remembered: Mutex<Vec<String>>,
    /// The settings file of the made-up machine.
    pub saved: Mutex<String>,
}

fn profile(kind: Kind, name: &str, short: &str, exe: &str, distro: Option<&str>) -> Profile {
    Profile { kind, name: name.into(), short: short.into(), exe: PathBuf::from(exe), distro: distro.map(str::to_owned) }
}

/// The profiles of the mockup.
#[must_use]
pub fn profiles() -> Vec<Profile> {
    vec![
        profile(Kind::Pwsh, "PowerShell 7", "pwsh", r"C:\Program Files\PowerShell\7\pwsh.exe", None),
        profile(Kind::WindowsPowerShell, "Windows PowerShell", "powershell", r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", None),
        profile(Kind::Cmd, "Command Prompt", "cmd", r"C:\Windows\System32\cmd.exe", None),
        profile(Kind::Wsl, "Ubuntu (WSL)", "Ubuntu", r"C:\Windows\System32\wsl.exe", Some("Ubuntu")),
    ]
}

pub const HOME: &str = r"C:\Users\Alex";

impl Fake {
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            profiles: profiles(),
            clip: Mutex::new(None),
            made: Mutex::new(Vec::new()),
            clock: AtomicU64::new(1_000),
            links: Mutex::new(Vec::new()),
            fail: Mutex::new(None),
            pastes: AtomicU64::new(0),
            time: Mutex::new("17:21".into()),
            history: Mutex::new(["git status", "cargo build", "cargo test", "cd plugins/topbar", "git log --oneline", "z atlas", "rg style", "ls"].iter().map(|s| (*s).to_owned()).collect()),
            remembered: Mutex::new(Vec::new()),
            saved: Mutex::new(String::new()),
        })
    }

    /// Output of session `i`, as its reader would have fed it. The window is told with `Terminal::output`.
    pub fn feed(&self, i: usize, bytes: &[u8]) {
        let made = self.made.lock().unwrap_or_else(|e| e.into_inner());
        made[i].term.lock().unwrap_or_else(|e| e.into_inner()).feed(bytes);
    }

    #[cfg(test)]
    #[must_use]
    pub fn written(&self, i: usize) -> Vec<u8> {
        self.made.lock().unwrap_or_else(|e| e.into_inner())[i].rec.written.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    #[cfg(test)]
    #[must_use]
    pub fn resizes(&self, i: usize) -> Vec<(u16, u16)> {
        self.made.lock().unwrap_or_else(|e| e.into_inner())[i].rec.resizes.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The process of session `i` ended with `code`.
    pub fn end(&self, i: usize, code: u32) {
        *self.made.lock().unwrap_or_else(|e| e.into_inner())[i].rec.exit.lock().unwrap_or_else(|e| e.into_inner()) = Some(code);
    }

    pub fn tick(&self, ms: u64) {
        self.clock.fetch_add(ms, Ordering::SeqCst);
    }

    #[cfg(test)]
    #[must_use]
    pub fn count(&self) -> usize {
        self.made.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
}

impl Backend for Fake {
    fn profiles(&self) -> Vec<Profile> {
        self.profiles.clone()
    }
    fn home(&self) -> PathBuf {
        PathBuf::from(HOME)
    }
    fn spawn(&self, s: &Spawn, _wake: Wake) -> Result<Box<dyn Shell>, String> {
        if let Some(e) = self.fail.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return Err(e);
        }
        let term = Arc::new(Mutex::new(Term::new(usize::from(s.cols), usize::from(s.rows))));
        let rec = Arc::new(Rec::default());
        self.made.lock().unwrap_or_else(|e| e.into_inner()).push(Made { cwd: s.cwd.clone(), term: Arc::clone(&term), rec: Arc::clone(&rec) });
        Ok(Box::new(FakeShell { term, rec }))
    }
    fn clipboard(&self) -> Option<String> {
        self.pastes.fetch_add(1, Ordering::SeqCst);
        self.clip.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn set_clipboard(&self, text: &str) {
        *self.clip.lock().unwrap_or_else(|e| e.into_inner()) = Some(text.to_owned());
    }
    fn branch(&self, dir: &Path) -> Option<String> {
        let d = dir.to_string_lossy();
        if d.contains("WinRust") {
            Some("main".into())
        } else if d.contains("atlas") {
            Some("ui-v2".into())
        } else {
            None
        }
    }
    fn open_link(&self, uri: &str) {
        self.links.lock().unwrap_or_else(|e| e.into_inner()).push(uri.to_owned());
    }
    fn now_ms(&self) -> u64 {
        self.clock.load(Ordering::SeqCst)
    }
    fn list_dir(&self, dir: &Path) -> Vec<Entry> {
        let key = dir.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase();
        fake_disk().into_iter().find(|(p, _)| p.to_lowercase() == key).map(|(_, es)| es.into_iter().map(|(name, dir)| Entry { name: name.into(), dir }).collect()).unwrap_or_default()
    }
    fn commands(&self) -> Vec<String> {
        COMMANDS.iter().map(|s| (*s).to_owned()).collect()
    }
    fn git_dirty(&self, dir: &Path, done: Box<dyn FnOnce(Option<u32>) + Send>) {
        let d = dir.to_string_lossy();
        // the made-up machine answers at once: the real one answers from a thread
        done(if d.contains("WinRust") { Some(3) } else if d.contains("atlas") { Some(0) } else { None });
    }
    fn local_time(&self) -> String {
        self.time.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn history(&self) -> Vec<String> {
        self.history.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn remember(&self, cmd: &str) {
        self.remembered.lock().unwrap_or_else(|e| e.into_inner()).push(cmd.to_owned());
    }
    fn settings(&self) -> String {
        self.saved.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn save_settings(&self, text: &str) {
        *self.saved.lock().unwrap_or_else(|e| e.into_inner()) = text.to_owned();
    }
}

/// The commands of the made-up machine (the design's `KNOWN`).
const COMMANDS: &[&str] = &[
    "ls", "ll", "dir", "cd", "z", "pwd", "cat", "bat", "git", "cargo", "rg", "grep", "ping", "echo", "whoami", "clear", "cls", "help", "exit", "code", "explorer", "mkdir", "winrust", "set",
];

/// The folders of the made-up disk (the design's `fs`), by the path with `/`.
fn fake_disk() -> Vec<(&'static str, Vec<(&'static str, bool)>)> {
    vec![
        ("c:", vec![("Program Files", true), ("Projects", true), ("Users", true), ("Windows", true)]),
        ("c:/users/alex", vec![("Desktop", true), ("Documents", true), ("Downloads", true), ("Pictures", true), (".gitconfig", false)]),
        ("c:/projects", vec![("WinRust", true), ("atlas", true), ("duet", true), ("notes.md", false)]),
        ("c:/projects/winrust", vec![("common", true), ("plugins", true), ("scripts", true), ("src", true), ("Cargo.lock", false), ("Cargo.toml", false), ("README.md", false), ("ROADMAP.md", false)]),
        ("c:/projects/winrust/plugins", vec![("photoview", true), ("rs-shell", true), ("rtaskmgr-win32", true), ("rust-explorer", true), ("rust-search", true), ("topbar", true)]),
        ("c:/projects/atlas", vec![("src", true), ("package.json", false), ("README.md", false)]),
    ]
}

pub use super::states::{STATES, build};

/// A made-up window in the state `state`, as `--render` and the benchmark ask for it.
#[must_use]
pub fn demo(state: &str) -> Box<dyn App> {
    Box::new(build(state))
}
