//! The made-up machine of the design (Terminal.v2.html): a [`Fake`] backend that starts no process and records what it was told, shells
//! whose output is written by hand (with the marks the shell integration writes, so the blocks come out of the real parser), and the
//! states of the mockup's "Preview states" as windows for `--render`, the benchmark and the tests.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use winrust_ui::core::App;
use winrust_ui::frame::Cx;

use super::backend::{Backend, Kind, Profile, Shell, Spawn, Wake};
use super::events::Hook;
use super::model::Terminal;
use super::select::{Pos, Selection};
use crate::vt::term::Term;

/// The states of the mockup, as `--render-all` goes through them.
pub const STATES: [&str; 15] = [
    "blocks", "empty", "running", "selection", "scrollback", "colors", "tui", "ended", "profiles", "wsl", "cmd", "light", "many-tabs", "failed", "large-text",
];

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
        self.term.lock().unwrap_or_else(|e| e.into_inner()).resize(usize::from(cols), usize::from(rows));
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
}

// ---------------------------------------------------------------------------------------------------------------------
// what the shells write

const BEL: &str = "\x07";

/// A PowerShell prompt as the shell integration writes it: the folder (OSC 9;9), the start of the prompt (A), the text, the start of
/// the input (B).
#[must_use]
pub fn prompt(cwd: &str) -> String {
    format!("\x1b]9;9;\"{cwd}\"{BEL}\x1b]133;A{BEL}PS {cwd}> \x1b]133;B{BEL}")
}

/// What follows the typed line: the end of the input (C), after which the command's output comes.
fn ran(cmd: &str) -> String {
    format!("{cmd}\r\n\x1b]133;C{BEL}")
}

fn done(code: i32) -> String {
    format!("\x1b]133;D;{code}{BEL}")
}

fn red(s: &str) -> String {
    format!("\x1b[91m{s}\x1b[0m")
}
fn green(s: &str) -> String {
    format!("\x1b[1;92m{s}\x1b[0m")
}
fn yellow(s: &str) -> String {
    format!("\x1b[1;93m{s}\x1b[0m")
}
fn violet(s: &str) -> String {
    format!("\x1b[1;95m{s}\x1b[0m")
}
fn cyan(s: &str) -> String {
    format!("\x1b[96m{s}\x1b[0m")
}
fn blue(s: &str) -> String {
    format!("\x1b[94m{s}\x1b[0m")
}
fn grey(s: &str) -> String {
    format!("\x1b[90m{s}\x1b[0m")
}

const REPO: &str = r"C:\Projects\WinRust";

/// A command that has run: where it was typed, what it was, what it wrote, how it ended and how long it took.
struct Ran<'a> {
    cwd: &'a str,
    cmd: &'a str,
    out: &'a str,
    code: i32,
    ms: u64,
}

/// Writes a command into session `i` as the shell integration does: its prompt and input, then (after `ms`) its output and its end.
fn block(t: &mut Terminal, fake: &Fake, i: usize, r: &Ran<'_>) {
    let mut cx = Cx::default();
    fake.feed(i, format!("{}{}", prompt(r.cwd), ran(r.cmd)).as_bytes());
    t.output_all(&mut cx);
    fake.tick(r.ms);
    fake.feed(i, format!("{}{}", r.out, done(r.code)).as_bytes());
    t.output_all(&mut cx);
    fake.tick(1_000);
}

fn git_status() -> String {
    let mut s = String::new();
    s += &format!("On branch {}\r\n", violet("main"));
    s += "Your branch is up to date with 'origin/main'.\r\n\r\nChanges not staged for commit:\r\n";
    s += &format!("        {}\r\n", red("modified:   plugins/topbar/src/settings.rs"));
    s += &format!("        {}\r\n\r\nUntracked files:\r\n", red("modified:   plugins/rtaskmgr-win32/src/draw.rs"));
    s += &format!("        {}\r\n", red("design/"));
    s
}

fn cargo_build() -> String {
    let mut s = String::new();
    s += &format!("   {} common v0.5.9 (C:\\Projects\\WinRust\\common)\r\n", green("Compiling"));
    s += &format!("   {} topbar v0.5.9 (C:\\Projects\\WinRust\\plugins\\topbar)\r\n", green("Compiling"));
    s += &format!("{}: unused variable: {}\r\n", yellow("warning"), yellow("`hover`"));
    s += &format!("   {} plugins\\topbar\\src\\settings.rs:412:13\r\n", blue("-->"));
    s += &format!("    {} `dev` profile [unoptimized + debuginfo] target(s) in 4.21s\r\n", green("Finished"));
    s
}

fn carg_test() -> String {
    format!("{}: The term 'carg' is not recognized as a name of a cmdlet, function, script file, or executable program.\r\n", red("carg"))
}

/// The design's three commands in the first tab, and a prompt waiting after them.
fn history(t: &mut Terminal, fake: &Fake, i: usize) {
    block(t, fake, i, &Ran { cwd: REPO, cmd: "git status", out: &git_status(), code: 0, ms: 120 });
    block(t, fake, i, &Ran { cwd: REPO, cmd: "cargo build -p topbar", out: &cargo_build(), code: 0, ms: 4_210 });
    block(t, fake, i, &Ran { cwd: REPO, cmd: "carg test", out: &carg_test(), code: 1, ms: 40 });
    let mut cx = Cx::default();
    fake.feed(i, prompt(REPO).as_bytes());
    t.output_all(&mut cx);
}

fn bash_prompt(cwd: &str) -> String {
    format!("\x1b]9;9;\"{cwd}\"{BEL}\x1b[1;92malex@pc\x1b[0m:\x1b[1;94m{cwd}\x1b[0m$ ")
}

/// Finds the line (and the column) of the first `needle` in the output, for a selection that starts on a known text.
fn find(t: &Terminal, needle: &str) -> Option<Pos> {
    let tab = t.tab()?;
    let term = tab.term.lock().unwrap_or_else(|e| e.into_inner());
    (term.first_line()..term.end_line()).find_map(|l| {
        let text = term.line_text(l)?;
        text.find(needle).map(|b| Pos { line: l, col: text[..b].chars().count() })
    })
}

fn open_all(t: &mut Terminal, n: usize) {
    let mut cx = Cx::default();
    for i in 0..n {
        t.open_tab(Some(i.min(3)), Some(PathBuf::from(REPO)), &mut cx);
    }
    t.active = 0;
}

/// A made-up window in the state `state` of the design's preview.
#[must_use]
pub fn build(state: &str) -> Terminal {
    let fake = Fake::new();
    let mut t = Terminal::new(fake.clone(), (1160.0, 740.0));
    let mut cx = Cx::default();
    let st = state.to_owned();
    let f = Arc::clone(&fake);
    match state {
        "empty" => {
            t.open_tab(Some(1), Some(PathBuf::from(HOME)), &mut cx);
            t.script = Some(Box::new(move |t| {
                f.feed(0, format!("Windows PowerShell\r\nCopyright (C) Microsoft Corporation. All rights reserved.\r\n\r\n{}", prompt(HOME)).as_bytes());
                t.output_all(&mut Cx::default());
            }));
        }
        "running" => {
            t.open_tab(None, Some(PathBuf::from(REPO)), &mut cx);
            t.open_tab(Some(3), Some(PathBuf::from(r"C:\Projects\atlas")), &mut cx);
            t.active = 0;
            t.script = Some(Box::new(move |t| {
                history_without_prompt(t, &f);
                let mut cx = Cx::default();
                f.feed(0, format!("{}{}", prompt(REPO), ran("cargo build")).as_bytes());
                t.output_all(&mut cx);
                f.tick(2_600);
                let mut s = String::new();
                for c in ["windows-sys v0.59.0", "common v0.5.9", "rust-search v0.5.9", "rust-explorer v0.5.9"] {
                    s += &format!("   {} {c}\r\n", green("Compiling"));
                }
                s += &format!("    {} [{}>        ] 4/6: rtaskmgr-win32", cyan("Building"), "=".repeat(15));
                f.feed(0, s.as_bytes());
                f.feed(1, bash_prompt("/mnt/c/Projects/atlas").as_bytes());
                t.output_all(&mut cx);
            }));
        }
        "scrollback" => {
            t.open_tab(None, Some(PathBuf::from(REPO)), &mut cx);
            t.script = Some(Box::new(move |t| {
                let mut s = String::from("running 120 tests\r\n");
                for i in 1..=120 {
                    s += &format!("test suite::case_{i:03} ... {}\r\n", green("ok"));
                }
                s += &format!("\r\ntest result: {}. 120 passed; 0 failed; 0 ignored; finished in 1.84s\r\n", green("ok"));
                block(t, &f, 0, &Ran { cwd: REPO, cmd: "cargo test", out: &s, code: 0, ms: 1_840 });
                f.feed(0, prompt(REPO).as_bytes());
                t.output_all(&mut Cx::default());
                if let Some(tab) = t.tab_mut() {
                    tab.scroll_by(44);
                }
            }));
        }
        "colors" => {
            t.open_tab(None, Some(PathBuf::from(HOME)), &mut cx);
            t.script = Some(Box::new(move |t| {
                f.feed(0, colors().as_bytes());
                t.output_all(&mut Cx::default());
            }));
        }
        "tui" => {
            t.open_tab(Some(3), Some(PathBuf::from(HOME)), &mut cx);
            t.script = Some(Box::new(move |t| {
                f.feed(0, tui(usize::from(t.geo.cols), usize::from(t.geo.rows)).as_bytes());
                t.output_all(&mut Cx::default());
            }));
        }
        "ended" => {
            t.open_tab(None, Some(PathBuf::from(REPO)), &mut cx);
            t.script = Some(Box::new(move |t| {
                history(t, &f, 0);
                f.feed(0, ran("exit 1").as_bytes());
                f.end(0, 1);
                t.output_all(&mut Cx::default());
            }));
        }
        "wsl" => {
            t.open_tab(Some(3), Some(PathBuf::from(r"C:\Projects\atlas")), &mut cx);
            t.script = Some(Box::new(move |t| {
                let cwd = "/mnt/c/Projects/atlas";
                let mut s = bash_prompt(cwd);
                s += "ls --color\r\n";
                s += &format!("{}  package.json  README.md  {}\r\n", blue("src"), cyan("node_modules"));
                s += &bash_prompt(cwd);
                s += "git log --oneline -3\r\n";
                for (h, m) in [("a3f9c21", "topbar: live preview for bar settings"), ("9e1b04d", "rtaskmgr: confirm before ending trees"), ("77c0d5e", "explorer: drives in the sidebar")] {
                    s += &format!("{} {m}\r\n", yellow(h));
                }
                s += &bash_prompt(cwd);
                f.feed(0, s.as_bytes());
                t.output_all(&mut Cx::default());
            }));
        }
        "cmd" => {
            t.open_tab(Some(2), Some(PathBuf::from(HOME)), &mut cx);
            t.script = Some(Box::new(move |t| {
                let p = |cwd: &str| format!("\x1b]9;9;{cwd}{BEL}{cwd}>");
                let mut s = format!("Microsoft Windows [Version 10.0.26100.2894]\r\n(c) Microsoft Corporation. All rights reserved.\r\n\r\n{} dir\r\n", p(HOME));
                s += " Volume in drive C is Local Disk\r\n\r\n Directory of C:\\Users\\Alex\r\n\r\n";
                for (d, n) in [("26/11/2026  08:13", "Desktop"), ("25/11/2026  18:44", "Documents"), ("26/11/2026  08:15", "Downloads")] {
                    s += &format!("{d}    <DIR>          {n}\r\n");
                }
                s += &format!("{} cd Projects\\WinRust\r\n{} ", p(HOME), p(REPO));
                f.feed(0, s.as_bytes());
                t.output_all(&mut Cx::default());
            }));
        }
        "many-tabs" => {
            open_all(&mut t, 9);
            t.script = Some(Box::new(move |t| {
                for i in 0..9 {
                    f.feed(i, prompt(&format!("C:\\Projects\\project-{}", i + 1)).as_bytes());
                }
                t.output_all(&mut Cx::default());
                t.active = 3;
            }));
        }
        "failed" => {
            *fake.fail.lock().unwrap_or_else(|e| e.into_inner()) = Some("The system cannot find the file specified. (os error 2)".into());
            t.open_tab(Some(0), Some(PathBuf::from(HOME)), &mut cx);
        }
        _ => {
            // "blocks", "selection", "profiles", "light" and "large-text" are the design's tabs with its three commands
            t.open_tab(None, Some(PathBuf::from(REPO)), &mut cx);
            t.open_tab(Some(3), Some(PathBuf::from(r"C:\Projects\atlas")), &mut cx);
            t.active = 0;
            if st == "profiles" {
                t.hook = Hook::Picker;
            }
            if st == "light" {
                winrust_common::style::set_light(true);
            }
            if st == "large-text" {
                t.px = 16.0;
            }
            t.script = Some(Box::new(move |t| {
                history(t, &f, 0);
                f.feed(1, bash_prompt("/mnt/c/Projects/atlas").as_bytes());
                t.output_all(&mut Cx::default());
                if st == "selection"
                    && let Some(a) = find(t, "modified:   plugins/topbar")
                {
                    let mut sel = Selection::start(Pos { line: a.line, col: a.col });
                    sel.head = Pos { line: a.line + 1, col: a.col + 36 };
                    if let Some(tab) = t.tab_mut() {
                        tab.sel = Some(sel);
                    }
                }
            }));
        }
    }
    t
}

/// The first tab's history with no prompt after it (a command is about to be typed).
fn history_without_prompt(t: &mut Terminal, fake: &Fake) {
    block(t, fake, 0, &Ran { cwd: REPO, cmd: "git status", out: &git_status(), code: 0, ms: 120 });
    block(t, fake, 0, &Ran { cwd: REPO, cmd: "cargo build -p topbar", out: &cargo_build(), code: 0, ms: 4_210 });
}

/// The 16 colours, the 256, true colour, the text attributes, wide characters and box drawing.
fn colors() -> String {
    let mut s = prompt(HOME);
    s += &ran("Show-Colors");
    s += "16 colours  ";
    for i in 0..8 {
        s += &format!("\x1b[4{i}m  \x1b[0m");
    }
    s += " ";
    for i in 0..8 {
        s += &format!("\x1b[10{i}m  \x1b[0m");
    }
    s += "\r\ntext        ";
    for i in 0..8 {
        s += &format!("\x1b[3{i}mabc\x1b[0m ");
    }
    for i in 0..8 {
        s += &format!("\x1b[9{i}mabc\x1b[0m ");
    }
    s += "\r\n256 colours ";
    for i in 16..52 {
        s += &format!("\x1b[48;5;{i}m \x1b[0m");
    }
    s += "\r\n            ";
    for i in 196..232 {
        s += &format!("\x1b[48;5;{i}m \x1b[0m");
    }
    s += "\r\n            ";
    for i in 232..256 {
        s += &format!("\x1b[48;5;{i}m  \x1b[0m");
    }
    s += "\r\ntrue colour ";
    for i in 0..72 {
        let (r, g, b) = (255 - i * 3, i * 3 + 20, 140 + i);
        s += &format!("\x1b[48;2;{r};{g};{b}m \x1b[0m");
    }
    s += "\r\nattributes  \x1b[1mbold\x1b[0m \x1b[2mdim\x1b[0m \x1b[3mitalic\x1b[0m \x1b[4munderline\x1b[0m \x1b[9mstrike\x1b[0m \x1b[7minverse\x1b[0m \x1b[1;3;4;31mall of it\x1b[0m\r\n";
    s += "wide        \u{4e2d}\u{6587}\u{5b57}\u{7b26}  \u{65e5}\u{672c}\u{8a9e}  \u{d55c}\u{ad6d}\u{c5b4}  \u{1f680} \u{2728} \u{1f4a1}  caf\u{e9} \u{3b1}\u{3b2}\u{3b3} \u{43f}\u{440}\u{438}\u{432}\u{435}\u{442}\r\n";
    s += "box         \u{250c}\u{2500}\u{2500}\u{2500}\u{252c}\u{2500}\u{2500}\u{2500}\u{2510}  \u{2554}\u{2550}\u{2550}\u{2550}\u{2557}  \u{2591}\u{2592}\u{2593}\u{2588}\r\n            \u{2502} a \u{2502} b \u{2502}  \u{2551} c \u{2551}\r\n            \u{2514}\u{2500}\u{2500}\u{2500}\u{2534}\u{2500}\u{2500}\u{2500}\u{2518}  \u{255a}\u{2550}\u{2550}\u{2550}\u{255d}\r\n";
    s += &format!("link        \x1b]8;;https://winrust.dev\x1b\\winrust.dev\x1b]8;;\x1b\\  {}\r\n", grey("(Ctrl+click opens it)"));
    s += &done(0);
    s += &prompt(HOME);
    s
}

/// A full-screen program on the alternate screen: a frame, a list with a selected row, a status line, a bar cursor.
fn tui(cols: usize, rows: usize) -> String {
    let mut s = String::from("\x1b[?1049h\x1b[2J\x1b[H\x1b[?25l");
    let inner = cols.saturating_sub(2);
    s += &format!("\x1b[1;1H\x1b[1;7m {:<w$}\x1b[0m", "htop - 18 tasks, 42 threads; 3 running", w = cols.saturating_sub(1));
    s += &format!("\x1b[2;1H\u{250c}{}\u{2510}", "\u{2500}".repeat(inner));
    for r in 3..rows.saturating_sub(1) {
        s += &format!("\x1b[{r};1H\u{2502}\x1b[{r};{}H\u{2502}", cols);
    }
    s += &format!("\x1b[{};1H\u{2514}{}\u{2518}", rows.saturating_sub(1), "\u{2500}".repeat(inner));
    let procs = [("topbar.exe", 1.4, 52.1), ("rust-explorer.exe", 0.8, 88.4), ("rs-term.exe", 0.3, 31.0), ("rtaskmgr-win32.exe", 2.9, 64.7), ("rust-search.exe", 0.1, 120.9), ("pwsh.exe", 0.0, 96.3)];
    s += &format!("\x1b[3;3H\x1b[1;30;42m{:<20}{:>8}{:>10}\x1b[0m", "PROCESS", "CPU %", "MEM MB");
    for (i, (n, cpu, mem)) in procs.iter().enumerate() {
        let row = 4 + i;
        if i == 3 {
            s += &format!("\x1b[{row};3H\x1b[7m{n:<20}{cpu:>8.1}{mem:>10.1}\x1b[0m");
        } else {
            let tone = if *cpu > 2.0 { "\x1b[93m" } else { "\x1b[0m" };
            s += &format!("\x1b[{row};3H{tone}{n:<20}{cpu:>8.1}{mem:>10.1}\x1b[0m");
        }
    }
    s += &format!("\x1b[{rows};1H\x1b[30;46m{:<w$}\x1b[0m", " F1 Help  F3 Search  F9 Kill  F10 Quit", w = cols.saturating_sub(1));
    s += "\x1b[5 q\x1b[?25h\x1b[3;3H";
    s
}

/// A made-up window in the state `state`, as `--render` and the benchmark ask for it.
#[must_use]
pub fn demo(state: &str) -> Box<dyn App> {
    Box::new(build(state))
}
