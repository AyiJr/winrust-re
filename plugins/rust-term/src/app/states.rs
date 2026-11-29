//! The states of the design's "Preview states" as windows for `--render`, the benchmark and the tests. The shells are made up (`demo::Fake`)
//! and write what a real one would, marks of the shell integration included; the commands are not painted into the window: each is typed
//! into the composer and sent with Enter, as a user does, and the made-up shell answers, so what is rendered went through the model.
use std::path::PathBuf;
use std::sync::Arc;

use winrust_ui::frame::Cx;

use super::actions::Action;
use super::demo::{Fake, HOME};
use super::events::Hook;
use super::model::Terminal;

/// The states of the mockup, as `--render-all` goes through them.
pub const STATES: [&str; 31] = [
    "welcome", "blocks", "selected", "running", "completion", "ghost", "search", "long", "interactive", "tui", "colors", "ended", "failed", "profiles", "many-tabs", "light", "large-text", "wsl", "cmd", "menu", "help", "split",
    "split-live", "find", "find-none", "find-live", "palette", "palette-search", "settings", "welcome-wsl", "ssh",
];

const BEL: &str = "\x07";

/// A PowerShell prompt as the shell integration writes it: the folder (OSC 9;9), the start of the prompt (A), the text, the start of
/// the input (B).
#[must_use]
pub fn prompt(cwd: &str) -> String {
    format!("\x1b]9;9;\"{cwd}\"{BEL}\x1b]133;A{BEL}PS {cwd}> \x1b]133;B{BEL}")
}

/// What follows the typed line: the shell echoes it, and the end of the input (C) comes before the command's output.
fn echo(cmd: &str) -> String {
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
const ATLAS: &str = "/mnt/c/Projects/atlas";

/// A command that has run: where it was typed, what it was, what it wrote, how it ended, how long it took and when it started.
struct Ran<'a> {
    cwd: &'a str,
    cmd: &'a str,
    out: &'a str,
    code: i32,
    ms: u64,
    at: &'a str,
}

/// A user types `cmd` into the composer of the first tab and presses Enter; the shell answers.
fn type_and_run(t: &mut Terminal, fake: &Fake, r: &Ran<'_>) {
    let mut cx = Cx::default();
    fake.feed(0, prompt(r.cwd).as_bytes());
    t.output_all(&mut cx);
    *fake.time.lock().unwrap_or_else(|e| e.into_inner()) = r.at.to_owned();
    t.submit(r.cmd, &mut cx);
    fake.feed(0, echo(r.cmd).as_bytes());
    t.output_all(&mut cx);
    fake.tick(r.ms);
    fake.feed(0, format!("{}{}", r.out, done(r.code)).as_bytes());
    t.output_all(&mut cx);
    fake.tick(1_000);
}

/// What a login to an Ubuntu server writes, as the pseudo console passes it on for Windows' `ssh`: lines ended with CR LF, blank lines
/// drawn as jumps of the cursor (`row` is the screen row the first line is on: the jumps go to rows of the screen), the cursor hidden
/// while it draws, the window's title, bracketed paste turned on, and the remote prompt with the cursor after it. Sixteen lines; the
/// host and the addresses are made up.
#[must_use]
pub fn ssh_login(row: usize) -> String {
    let mut s = String::from("Welcome to Ubuntu 24.04.5 LTS (GNU/Linux 6.8.0-49-generic x86_64)\r\n\x1b[?25l\r\n");
    s += " * Documentation:  https://help.ubuntu.com\r\n * Management:     https://landscape.canonical.com\r\n * Support:        https://ubuntu.com/pro";
    s += &format!("\x1b[{};1H System information as of Sat Nov 28 09:14:02 UTC 2026", row + 7);
    s += &format!("\x1b[{};1H  System load:  0.08              Processes:             112\r\n", row + 9);
    s += "  Usage of /:   23.4% of 24.05GB  Users logged in:       0\r\n  Memory usage: 31%               IPv4 address for eth0: 192.0.2.10\r\n";
    s += "  Swap usage:   0%\r\n\r\n*** System restart required ***\r\nLast login: Fri Nov 27 21:40:11 2026 from 198.51.100.7\r\n";
    s += "\x1b[?25h\x1b]0;root@example: ~\x07\x1b[?2004hroot@example:~# ";
    s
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

fn cargo_test(n: usize) -> String {
    let mut s = String::from("running tests\r\n");
    for i in 1..=n {
        s += &format!("test suite::case_{i:03} ... {}\r\n", green("ok"));
    }
    s += &format!("\r\ntest result: {}. {n} passed; 0 failed; 0 ignored; finished in 1.84s\r\n", green("ok"));
    s
}

/// The design's three commands in the first tab, then a prompt that waits.
fn history(t: &mut Terminal, fake: &Fake) {
    type_and_run(t, fake, &Ran { cwd: REPO, cmd: "git status", out: &git_status(), code: 0, ms: 120, at: "17:21" });
    type_and_run(t, fake, &Ran { cwd: REPO, cmd: "cargo build -p topbar", out: &cargo_build(), code: 0, ms: 4_210, at: "17:22" });
    type_and_run(t, fake, &Ran { cwd: REPO, cmd: "carg test", out: &carg_test(), code: 1, ms: 40, at: "17:24" });
    fake.feed(0, prompt(REPO).as_bytes());
    t.output_all(&mut Cx::default());
}

/// The second tab of the design: a Linux shell with its prompt and the same marks.
fn bash_prompt(cwd: &str) -> String {
    format!("\x1b]9;9;\"{cwd}\"{BEL}\x1b]133;A{BEL}\x1b[1;92malex@pc\x1b[0m:\x1b[1;94m{cwd}\x1b[0m$ \x1b]133;B{BEL}")
}

fn open_all(t: &mut Terminal, n: usize) {
    let mut cx = Cx::default();
    for i in 0..n {
        t.open_tab(Some(i.min(3)), Some(PathBuf::from(REPO)), &mut cx);
    }
    t.active = 0;
}

/// Types into the composer of the first tab, without sending.
fn write_in_composer(t: &mut Terminal, text: &str) {
    if let Some(p) = t.tab_mut() {
        p.composer.typed(text, 0);
    }
}

/// A made-up window in the state `state` of the design's preview.
#[must_use]
pub fn build(state: &str) -> Terminal {
    let fake = Fake::new();
    let mut t = Terminal::new(fake.clone(), (1160.0, 740.0));
    let mut cx = Cx::default();
    let st = state.to_owned();
    let f: Arc<Fake> = Arc::clone(&fake);
    match state {
        "welcome" => {
            t.open_tab(Some(0), Some(PathBuf::from(HOME)), &mut cx);
            t.script = Some(Box::new(move |t| {
                f.feed(0, prompt(HOME).as_bytes());
                t.output_all(&mut Cx::default());
            }));
        }
        "welcome-wsl" => {
            // the design's second tab: a work tree without a Cargo.toml, so its chips are git's
            t.open_tab(Some(3), Some(PathBuf::from(r"C:\Projects\atlas")), &mut cx);
            t.script = Some(Box::new(move |t| {
                f.feed(0, bash_prompt(ATLAS).as_bytes());
                t.output_all(&mut Cx::default());
            }));
        }
        "help" => {
            // the welcome's hint taken: `help` typed into the composer
            t.open_tab(Some(0), Some(PathBuf::from(HOME)), &mut cx);
            t.script = Some(Box::new(move |t| {
                f.feed(0, prompt(HOME).as_bytes());
                t.output_all(&mut Cx::default());
                t.submit("help", &mut Cx::default());
            }));
        }
        "running" => {
            t.open_tab(None, Some(PathBuf::from(REPO)), &mut cx);
            t.open_tab(Some(3), Some(PathBuf::from(r"C:\Projects\atlas")), &mut cx);
            t.active = 0;
            t.script = Some(Box::new(move |t| {
                type_and_run(t, &f, &Ran { cwd: REPO, cmd: "git status", out: &git_status(), code: 0, ms: 120, at: "17:21" });
                let mut cx = Cx::default();
                f.feed(0, prompt(REPO).as_bytes());
                t.output_all(&mut cx);
                t.submit("cargo build", &mut cx);
                f.feed(0, echo("cargo build").as_bytes());
                t.output_all(&mut cx);
                f.tick(2_600);
                let mut s = String::new();
                for c in ["windows-sys v0.59.0", "common v0.5.9", "rust-search v0.5.9", "rust-explorer v0.5.9"] {
                    s += &format!("   {} {c}\r\n", green("Compiling"));
                }
                s += &format!("    {} [{}>        ] 4/6: rtaskmgr-win32", cyan("Building"), "=".repeat(15));
                f.feed(0, s.as_bytes());
                f.feed(1, bash_prompt(ATLAS).as_bytes());
                t.output_all(&mut cx);
            }));
        }
        "long" => {
            t.open_tab(None, Some(PathBuf::from(REPO)), &mut cx);
            t.script = Some(Box::new(move |t| {
                type_and_run(t, &f, &Ran { cwd: REPO, cmd: "cargo test", out: &cargo_test(40), code: 0, ms: 1_840, at: "17:26" });
                f.feed(0, prompt(REPO).as_bytes());
                t.output_all(&mut Cx::default());
            }));
        }
        "colors" => {
            t.open_tab(None, Some(PathBuf::from(HOME)), &mut cx);
            t.script = Some(Box::new(move |t| {
                type_and_run(t, &f, &Ran { cwd: HOME, cmd: "Show-Colors", out: &colors(), code: 0, ms: 30, at: "17:30" });
                f.feed(0, prompt(HOME).as_bytes());
                t.output_all(&mut Cx::default());
            }));
        }
        "interactive" => {
            t.open_tab(None, Some(PathBuf::from(REPO)), &mut cx);
            t.script = Some(Box::new(move |t| {
                type_and_run(t, &f, &Ran { cwd: REPO, cmd: "git status", out: &git_status(), code: 0, ms: 120, at: "17:21" });
                let mut cx = Cx::default();
                f.feed(0, prompt(REPO).as_bytes());
                t.output_all(&mut cx);
                t.submit("python", &mut cx);
                f.feed(0, echo("python").as_bytes());
                f.feed(0, "Python 3.12.1 (tags/v3.12.1) [MSC v.1937 64 bit (AMD64)] on win32\r\nType \"help\", \"copyright\", \"credits\" or \"license\" for more information.\r\n>>> print(sum(range(10)))\r\n45\r\n>>> ".as_bytes());
                t.output_all(&mut cx);
            }));
        }
        "ssh" => {
            // an ssh session that waits at its remote prompt: the block ends at the prompt, where the cursor is and what is typed goes
            t.open_tab(None, Some(PathBuf::from(REPO)), &mut cx);
            t.script = Some(Box::new(move |t| {
                type_and_run(t, &f, &Ran { cwd: REPO, cmd: "git status", out: &git_status(), code: 0, ms: 120, at: "17:21" });
                let mut cx = Cx::default();
                f.feed(0, prompt(REPO).as_bytes());
                t.output_all(&mut cx);
                *f.time.lock().unwrap_or_else(|e| e.into_inner()) = "17:23".into();
                t.submit("ssh root@example.com", &mut cx);
                f.feed(0, echo("ssh root@example.com").as_bytes());
                t.output_all(&mut cx);
                let row = t.tab().map_or(0, |p| p.term.lock().unwrap_or_else(|e| e.into_inner()).grid().cursor().0);
                f.feed(0, ssh_login(row).as_bytes());
                f.feed(0, b"uptime\r\n 09:14:31 up 12 days,  3:02,  1 user,  load average: 0.08, 0.05, 0.01\r\nroot@example:~# ");
                t.output_all(&mut cx);
            }));
        }
        "tui" => {
            t.open_tab(Some(0), Some(PathBuf::from(HOME)), &mut cx);
            t.script = Some(Box::new(move |t| {
                let mut cx = Cx::default();
                f.feed(0, prompt(HOME).as_bytes());
                t.output_all(&mut cx);
                t.submit("htop", &mut cx);
                f.feed(0, echo("htop").as_bytes());
                f.feed(0, tui(usize::from(t.geo.cols), usize::from(t.geo.rows)).as_bytes());
                t.output_all(&mut cx);
            }));
        }
        "ended" => {
            t.open_tab(None, Some(PathBuf::from(REPO)), &mut cx);
            t.script = Some(Box::new(move |t| {
                history(t, &f);
                f.feed(0, echo("exit 1").as_bytes());
                f.end(0, 1);
                t.output_all(&mut Cx::default());
            }));
        }
        "wsl" => {
            t.open_tab(Some(3), Some(PathBuf::from(r"C:\Projects\atlas")), &mut cx);
            t.script = Some(Box::new(move |t| {
                let mut cx = Cx::default();
                f.feed(0, bash_prompt(ATLAS).as_bytes());
                t.output_all(&mut cx);
                *f.time.lock().unwrap_or_else(|e| e.into_inner()) = "17:28".into();
                t.submit("ls --color", &mut cx);
                f.feed(0, echo("ls --color").as_bytes());
                f.feed(0, format!("{}  package.json  README.md  {}\r\n{}", blue("src"), cyan("node_modules"), done(0)).as_bytes());
                f.feed(0, bash_prompt(ATLAS).as_bytes());
                t.output_all(&mut cx);
                t.submit("git log --oneline -3", &mut cx);
                f.feed(0, echo("git log --oneline -3").as_bytes());
                let mut s = String::new();
                for (h, m) in [("a3f9c21", "topbar: live preview for bar settings"), ("9e1b04d", "rtaskmgr: confirm before ending trees"), ("77c0d5e", "explorer: drives in the sidebar")] {
                    s += &format!("{} {m}\r\n", yellow(h));
                }
                f.feed(0, format!("{s}{}", done(0)).as_bytes());
                f.feed(0, bash_prompt(ATLAS).as_bytes());
                t.output_all(&mut cx);
            }));
        }
        "cmd" => {
            t.open_tab(Some(2), Some(PathBuf::from(HOME)), &mut cx);
            t.script = Some(Box::new(move |t| {
                let mut cx = Cx::default();
                let p = |cwd: &str| format!("\x1b]133;D{BEL}\x1b]9;9;{cwd}{BEL}\x1b]133;A{BEL}{cwd}>\x1b]133;B{BEL}");
                f.feed(0, p(HOME).as_bytes());
                t.output_all(&mut cx);
                t.submit("dir", &mut cx);
                let mut s = format!("dir\r\n\x1b]133;C{BEL} Volume in drive C is Local Disk\r\n\r\n Directory of C:\\Users\\Alex\r\n\r\n");
                for (d, n) in [("26/11/2026  08:13", "Desktop"), ("25/11/2026  18:44", "Documents"), ("26/11/2026  08:15", "Downloads")] {
                    s += &format!("{d}    <DIR>          {n}\r\n");
                }
                f.feed(0, s.as_bytes());
                f.feed(0, p(HOME).as_bytes());
                t.output_all(&mut cx);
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
        "split" | "split-live" => {
            // the design's "Two panes": the first tab split, its new pane waiting at its prompt where the first one is
            t.open_tab(None, Some(PathBuf::from(REPO)), &mut cx);
            t.open_tab(Some(3), Some(PathBuf::from(r"C:\Projects\atlas")), &mut cx);
            t.active = 0;
            t.script = Some(Box::new(move |t| {
                history(t, &f);
                let mut cx = Cx::default();
                f.feed(1, bash_prompt(ATLAS).as_bytes());
                t.split(None, &mut cx);
                f.feed(2, prompt(REPO).as_bytes());
                t.output_all(&mut cx);
                if st == "split-live" {
                    // a full-screen program in the pane with the keys, the blocks beside it
                    t.submit("htop", &mut cx);
                    f.feed(2, echo("htop").as_bytes());
                    let (cols, rows) = t.tab().map_or((80, 24), |p| p.size);
                    f.feed(2, tui(usize::from(cols), usize::from(rows)).as_bytes());
                    t.output_all(&mut cx);
                }
            }));
        }
        "find-live" => {
            // a shell that writes none of our marks is a classic terminal: the bar looks through its screen and its history
            t.open_tab(Some(2), Some(PathBuf::from(REPO)), &mut cx);
            t.script = Some(Box::new(move |t| {
                let mut s = format!("{REPO}>cargo build\r\n");
                for i in 0..60 {
                    s += &format!("   {} crate-{i:02} v0.1.0\r\n", green("Compiling"));
                    if i % 17 == 5 {
                        s += &format!("{}: unused import: `std::fmt` in crate-{i:02}\r\n", yellow("warning"));
                    }
                }
                s += &format!("    {} `release` profile [optimized] target(s) in 41.20s\r\n{REPO}>", green("Finished"));
                f.feed(0, s.as_bytes());
                f.tick(super::pane::INTEGRATION_WAIT_MS);
                let mut cx = Cx::default();
                t.output_all(&mut cx);
                t.open_find(&mut cx);
                t.find_text("warning", &mut cx);
                t.find_step(1, &mut cx);
            }));
        }
        "failed" => {
            *fake.fail.lock().unwrap_or_else(|e| e.into_inner()) = Some("The system cannot find the file specified. (os error 2)".into());
            t.open_tab(Some(0), Some(PathBuf::from(HOME)), &mut cx);
        }
        _ => {
            // "blocks" and the states that add to it: the design's tabs with its three commands, and what is being written
            t.open_tab(None, Some(PathBuf::from(REPO)), &mut cx);
            t.open_tab(Some(3), Some(PathBuf::from(r"C:\Projects\atlas")), &mut cx);
            t.active = 0;
            match st.as_str() {
                "profiles" => t.hook = Hook::Picker,
                "menu" => t.hook = Hook::BlockMenu,
                "light" => {
                    winrust_common::style::set_light(true);
                }
                "large-text" => t.px = 16.0,
                _ => {}
            }
            t.script = Some(Box::new(move |t| {
                history(t, &f);
                f.feed(1, bash_prompt(ATLAS).as_bytes());
                let mut cx = Cx::default();
                t.output_all(&mut cx);
                // what the design's "Typing" states write: the folders of `cd `, the rest of `git l` from the history, the history of `git`
                match st.as_str() {
                    "completion" => {
                        write_in_composer(t, "cd ");
                        t.compose_key(0x09, false, false, false, &mut cx);
                    }
                    "ghost" => write_in_composer(t, "git l"),
                    "search" => {
                        write_in_composer(t, "git");
                        t.compose_key(0x52, true, false, false, &mut cx);
                    }
                    "selected" => {
                        t.compose_key(0x26, true, false, false, &mut cx);
                        t.compose_key(0x26, true, false, false, &mut cx);
                    }
                    // the settings panel, in the design's sections
                    "settings" => t.run(Action::Settings, &mut cx),
                    // the design's "Command palette", and the same narrowed by what is typed
                    "palette" | "palette-search" => {
                        t.run(Action::Palette, &mut cx);
                        if st == "palette-search" {
                            t.palette_text("tab", &mut cx);
                        }
                    }
                    // the design's "Find in output": `main` found twice in the first block's output
                    "find" | "find-none" => {
                        t.open_find(&mut cx);
                        t.find_text(if st == "find" { "main" } else { "tokio" }, &mut cx);
                    }
                    _ => {}
                }
            }));
        }
    }
    t
}

/// The 16 colours, the 256, true colour, the text attributes, wide characters and box drawing.
fn colors() -> String {
    let mut s = String::from("16 colours  ");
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

