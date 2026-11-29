//! A pane: one shell session and everything the window keeps for it: the terminal the shell writes to, the blocks its marks make
//! (`flow` keeps the rest of what the block view shows), the composer where the next command is written, how the live grid is scrolled
//! and selected. A tab holds one pane, or two side by side.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use super::backend::{Backend, Profile, Shell, Wake};
use super::composer::Composer;
use super::flow::{self, Changes, Ctx, Flow, Row, State};
use super::model::Geo;
use super::select::Selection;
use crate::vt::blocks::Blocks;
use crate::vt::term::Term;

/// A shell that has said nothing of its prompt for this long has no shell integration (a shell that is not one of ours, a prompt the
/// user's profile replaced): its pane shows the live grid as a classic terminal does.
pub const INTEGRATION_WAIT_MS: u64 = 5_000;
/// A command that has written nothing for this long, with the cursor after a prompt (`Password: `, `[y/N] `, `>>> `), waits for input.
pub const QUIET_MS: u64 = 500;

/// Programs that are used by typing to them, so their block is the live grid from the start.
const INTERACTIVE: &[&str] = &[
    "ssh", "telnet", "ftp", "sftp", "wsl", "bash", "sh", "zsh", "fish", "cmd", "pwsh", "powershell", "mysql", "psql", "redis-cli", "sqlite3", "nslookup", "diskpart", "vim", "nvim", "vi", "nano",
    "emacs", "less", "more", "man", "top", "htop", "btop", "mc", "tmux", "screen", "irb", "ghci", "gdb", "lldb", "claude", "codex",
];
/// Interpreters whose bare name starts a prompt of their own (`python` waits for lines, `python run.py` does not).
const REPLS: &[&str] = &["python", "python3", "py", "node", "deno", "bun", "ruby", "php", "julia", "lua", "scala", "jshell"];

/// The first word of a command without its folder and `.exe`: `C:\Python\python.EXE` is `python`.
fn program(cmd: &str) -> String {
    let w = cmd.split_whitespace().next().unwrap_or("");
    let w = w.trim_matches('"').rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    w.strip_suffix(".exe").map_or(w.clone(), str::to_owned)
}

/// Whether a command line starts a program that is used by typing to it.
#[must_use]
pub fn interactive_by_name(cmd: &str) -> bool {
    let p = program(cmd);
    INTERACTIVE.contains(&p.as_str()) || (REPLS.contains(&p.as_str()) && cmd.split_whitespace().count() == 1)
}

pub struct Pane {
    pub id: u32,
    pub profile: Profile,
    /// `None` when the shell could not be started: the tab then shows why.
    pub shell: Option<Box<dyn Shell>>,
    pub term: Arc<Mutex<Term>>,
    pub blocks: Blocks,
    /// What the block view keeps for the blocks, and how it is scrolled.
    pub flow: Flow,
    /// Where the next command is written.
    pub composer: Composer,
    /// How many files `git status` lists as changed where the shell is, as the last run of it said; -1 when not known or not a work tree.
    pub dirty: Arc<AtomicI64>,
    /// What the session's thread calls to wake the window (a background job calls it too, when it has an answer).
    pub wake: Wake,
    /// The running command is used by typing to it: its block is the live grid and the keys go to the program.
    pub takeover: bool,
    /// When the pane was made, and when the shell last wrote something (the window's clock).
    pub started_ms: u64,
    pub output_ms: u64,
    /// How many lines the live grid is scrolled back from the live screen (0: it follows the output).
    pub scroll: usize,
    /// `Term::end_line` at the last sync: while scrolled back, what arrived since is added to `scroll` so the text stays where it is.
    pub last_end: u64,
    pub sel: Option<Selection>,
    /// The button is down on the view and the pointer drags a selection.
    pub dragging: bool,
    /// The bar's thumb is held.
    pub bar_held: bool,
    /// The size the pseudo console has (columns, rows).
    pub size: (u16, u16),
    /// The process ended, with this code.
    pub exit: Option<u32>,
    /// The folder the shell said it is in (OSC 9;9), as it wrote it.
    pub cwd: Option<String>,
    pub branch: Option<String>,
    /// The folder the tab was started in, and the one the next restart goes to.
    pub folder: Option<PathBuf>,
    /// A message from the session's thread is on its way: it is not posted again until the window has read it.
    pub awake: Arc<AtomicBool>,
    /// The reason the shell did not start.
    pub failed: Option<String>,
    /// Where its things were drawn while it was not the focused pane (the window's `geo` is the focused one's).
    pub geo: Geo,
    /// It was just split off: it slides in the first time it is drawn.
    pub fresh: bool,
    /// How many times output was taken in: what was found in it is looked for again when this changes.
    pub fed: u64,
    /// A mistyped command shows what it was probably meant to be (the setting "Did you mean").
    pub did_you_mean: bool,
    /// The starter chips of the welcome, for the folder the shell is in (`starters`): found when the folder changes, not each frame.
    pub starters: Vec<String>,
}

/// What a sync found out.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Synced {
    pub cwd_changed: bool,
    pub changes: Changes,
}

/// What a pane needs to be made.
pub struct Make {
    pub id: u32,
    pub profile: Profile,
    pub shell: Option<Box<dyn Shell>>,
    pub size: (u16, u16),
    pub folder: Option<PathBuf>,
    pub awake: Arc<AtomicBool>,
    pub wake: Wake,
    pub now: u64,
    pub history: Vec<String>,
}

impl Pane {
    #[must_use]
    pub fn new(m: Make) -> Self {
        let Make { id, profile, shell, size, folder, awake, wake, now, history } = m;
        let term = shell.as_ref().map_or_else(|| Arc::new(Mutex::new(Term::new(usize::from(size.0), usize::from(size.1)))), |s| s.term());
        let last_end = term.lock().unwrap_or_else(|e| e.into_inner()).end_line();
        Self {
            id,
            profile,
            shell,
            term,
            blocks: Blocks::default(),
            flow: Flow::default(),
            composer: Composer::new(history),
            dirty: Arc::new(AtomicI64::new(-1)),
            wake,
            takeover: false,
            started_ms: now,
            output_ms: now,
            scroll: 0,
            last_end,
            sel: None,
            dragging: false,
            bar_held: false,
            size,
            exit: None,
            cwd: None,
            branch: None,
            folder,
            awake,
            failed: None,
            geo: Geo::default(),
            fresh: false,
            fed: 0,
            did_you_mean: true,
            starters: Vec::new(),
        }
    }

    /// The window has read what the session posted.
    pub fn seen(&self) {
        self.awake.store(false, Ordering::SeqCst);
    }

    /// Takes in what the session did since the last time: the marks become blocks, the folder is remembered, the view stays on its text.
    /// `now` is the clock the blocks time their commands with.
    pub fn sync(&mut self, now: u64, be: &dyn Backend) -> Synced {
        self.fed += 1;
        let term = Arc::clone(&self.term);
        let mut t = term.lock().unwrap_or_else(|e| e.into_inner());
        let marks = t.take_marks();
        let had_output = !marks.is_empty() || t.end_line() != self.last_end;
        self.blocks.ingest(marks, &t, now);
        let changes = self.flow.take(&self.blocks, &t, &Ctx { be, history: &self.composer.hist });
        if had_output {
            self.output_ms = now;
        }
        let end = t.end_line();
        if self.scroll > 0 && end > self.last_end {
            self.scroll += (end - self.last_end) as usize;
        }
        self.last_end = end;
        let first = t.first_line();
        let rows = t.grid().rows() as u64;
        // the history is limited: what has gone out of it cannot be scrolled to
        self.scroll = self.scroll.min((end.saturating_sub(rows)).saturating_sub(first) as usize);
        if t.grid().is_alt() {
            self.scroll = 0;
        }
        let cwd = t.cwd().map(str::to_owned);
        let cwd_changed = cwd != self.cwd;
        if cwd_changed {
            self.cwd = cwd;
            self.branch = self.cwd.as_deref().and_then(|d| be.branch(Path::new(&flow::disk_path(d))));
        }
        if let Some(code) = self.shell.as_ref().and_then(|s| s.exited()) {
            self.exit = Some(code);
        }
        drop(t);
        self.check_interactive(now);
        Synced { cwd_changed, changes }
    }

    /// Asks the machine, off this thread, how many files are changed in the work tree the shell is in; the answer comes back through
    /// `dirty` and a wake of the window.
    pub fn ask_dirty(&self, be: &dyn Backend) {
        let Some(dir) = self.cwd.as_deref().map(flow::disk_path) else { return };
        if self.branch.is_none() {
            self.dirty.store(-1, Ordering::SeqCst);
            return;
        }
        let (dirty, wake) = (Arc::clone(&self.dirty), Arc::clone(&self.wake));
        be.git_dirty(
            Path::new(&dir),
            Box::new(move |n| {
                dirty.store(n.map_or(-1, i64::from), Ordering::SeqCst);
                wake();
            }),
        );
    }

    /// The starter chips for where the shell is (the folder it was started in until it says).
    pub fn find_starters(&mut self, be: &dyn Backend) {
        let dir = self.cwd.as_deref().map(flow::disk_path).map(PathBuf::from).or_else(|| self.folder.clone());
        let entries = dir.as_deref().map(|d| be.list_dir(d)).unwrap_or_default();
        let git = self.branch.is_some() || dir.as_deref().is_some_and(|d| be.branch(d).is_some());
        self.starters = super::starters::starters(self.profile.kind, &entries, git, &self.composer.hist);
    }

    /// The changed files of the work tree, when there are any to show.
    #[must_use]
    pub fn dirty_count(&self) -> Option<u32> {
        u32::try_from(self.dirty.load(Ordering::SeqCst)).ok().filter(|n| *n > 0)
    }

    /// The blocks as the block view shows them (`Flow::rows`). A shell that ended took its last command with it: that block got no end
    /// mark, and ends with the shell's code.
    #[must_use]
    pub fn rows(&self, home: &str) -> Vec<Row> {
        let mut rows = {
            let term = self.term.lock().unwrap_or_else(|e| e.into_inner());
            self.flow.rows(&self.blocks, &term, home, self.takeover && self.exit.is_none())
        };
        if let Some(code) = self.exit {
            for r in rows.iter_mut().filter(|r| r.state == State::Running) {
                r.state = if code == 0 { State::Ok } else { State::Failed(i32::try_from(code).unwrap_or(i32::MAX)) };
                r.cursor = None;
            }
        }
        if !self.did_you_mean {
            for r in &mut rows {
                r.sug = None;
            }
        }
        rows
    }

    /// The command that is running, when the shell's integration said one started and has not said it ended.
    #[must_use]
    pub fn running(&self) -> Option<String> {
        if self.exit.is_some() {
            return None;
        }
        let b = self.blocks.last().filter(|b| b.running())?;
        Some(self.flow.meta.get(&b.prompt).map_or_else(|| b.command.clone(), |m| m.command.clone()))
    }

    /// The shell shows its prompt and waits for a command: one can be sent.
    #[must_use]
    pub fn ready(&self) -> bool {
        self.exit.is_none() && self.shell.is_some() && self.blocks.last().is_some_and(|b| b.output.is_none() && b.end.is_none())
    }

    /// The shell has been started and has not shown its first prompt yet.
    #[must_use]
    pub fn starting(&self, now: u64) -> bool {
        self.shell.is_some() && self.exit.is_none() && self.blocks.list().is_empty() && now.saturating_sub(self.started_ms) < INTEGRATION_WAIT_MS
    }

    /// The pane shows the live grid, as a classic terminal does: the shell did not start (the grid says why), or a full-screen program
    /// is up (on the alternate screen, or on the main one: see `screen_now`), or the shell is not one that wrote our marks (once it has
    /// had the time to), or it ended before it wrote any. A program that is used by typing to it line by line (a REPL, ssh) stays in its
    /// block, which shows the cursor and takes the keys.
    #[must_use]
    pub fn live(&self, now: u64) -> bool {
        if self.failed.is_some() || self.screen_now() {
            return true;
        }
        if self.term.lock().unwrap_or_else(|e| e.into_inner()).grid().is_alt() {
            return true;
        }
        let integrated = !self.blocks.list().is_empty();
        if self.exit.is_some() {
            return !integrated;
        }
        self.shell.is_some() && !integrated && now.saturating_sub(self.started_ms) >= INTEGRATION_WAIT_MS
    }

    /// The line the live grid starts at while a command runs: its output, so that the prompt and the echoed command above it are not
    /// shown. A full-screen program, an ended shell and a classic terminal show the whole screen (0).
    #[must_use]
    pub fn live_floor(&self) -> u64 {
        if self.exit.is_some() || self.failed.is_some() || self.screen_now() {
            return 0;
        }
        self.blocks.last().filter(|b| b.running()).and_then(|b| b.output).unwrap_or(0)
    }

    /// The running command draws as a full-screen program does on the main screen (it set a scroll region, or put the cursor above
    /// where its output began: the screen it draws on is not a list of lines any more), so it is shown as the live grid until it ends,
    /// the whole screen of it with its history above, as a program on the alternate screen is.
    #[must_use]
    pub fn screen_now(&self) -> bool {
        self.exit.is_none() && self.blocks.last().is_some_and(|b| b.running() && b.screen.is_some())
    }

    /// The first line the live grid shows: the screen's top, scrolled back by `scroll`, and while a command runs and nothing is scrolled
    /// back no higher than where its output began.
    #[must_use]
    pub fn view_top(&self, t: &Term) -> u64 {
        let top = t.end_line().saturating_sub(t.grid().rows() as u64).saturating_sub(self.scroll as u64);
        if self.scroll == 0 && !t.grid().is_alt() { top.max(self.live_floor()) } else { top }
    }

    /// Decides whether the running command is used by typing to it, and when to look again: `Some(ms)` is the time a quiet command will
    /// have been quiet long enough to tell.
    pub fn check_interactive(&mut self, now: u64) -> Option<u64> {
        let Some(running) = self.running() else {
            self.takeover = false;
            return None;
        };
        if self.takeover {
            return None;
        }
        if interactive_by_name(&running) {
            self.takeover = true;
            return None;
        }
        let quiet_at = self.output_ms + QUIET_MS;
        if now < quiet_at {
            return Some(quiet_at);
        }
        let t = self.term.lock().unwrap_or_else(|e| e.into_inner());
        let (row, col) = t.grid().cursor();
        let cells = t.grid().row(row);
        // the cursor sits right after a word and a blank: a question waits for its answer
        let asks = t.cursor_visible() && col >= 2 && cells.get(col - 1).is_some_and(|c| c.ch == ' ') && cells.get(col - 2).is_some_and(|c| c.ch != ' ' && c.ch != '\0');
        drop(t);
        if asks {
            self.takeover = true;
        }
        None
    }

    /// The text of the tab: the first two words of the command that runs, else the last folder of the working directory (`~` for the
    /// home folder), else the profile's short name.
    #[must_use]
    pub fn label(&self, home: &str) -> String {
        if let Some(cmd) = self.running() {
            let words: Vec<&str> = cmd.split_whitespace().take(2).collect();
            if !words.is_empty() {
                return words.join(" ");
            }
        }
        match self.cwd.as_deref().map(|c| c.trim_end_matches(['\\', '/'])) {
            Some(c) if c.eq_ignore_ascii_case(home.trim_end_matches(['\\', '/'])) => "~".into(),
            Some(c) if !c.is_empty() => c.rsplit(['\\', '/']).next().filter(|s| !s.is_empty()).map_or_else(|| c.to_owned(), str::to_owned),
            Some(_) => "\\".into(),
            None => self.profile.short.clone(),
        }
    }

    /// The most the view can be scrolled back, in lines.
    #[must_use]
    pub fn max_scroll(&self) -> usize {
        let t = self.term.lock().unwrap_or_else(|e| e.into_inner());
        if t.grid().is_alt() { 0 } else { t.end_line().saturating_sub(t.grid().rows() as u64).saturating_sub(t.first_line()) as usize }
    }

    /// Scrolls by `lines` (positive: back into the history), within what there is.
    pub fn scroll_by(&mut self, lines: i64) {
        let max = self.max_scroll() as i64;
        self.scroll = (self.scroll as i64 + lines).clamp(0, max) as usize;
    }

    pub fn write(&self, bytes: &[u8]) {
        if self.exit.is_none()
            && let Some(s) = &self.shell
        {
            s.write(bytes);
        }
    }

    /// What the program reads is the live screen: a key that is typed brings the view back to it and lets go of the selection.
    pub fn typed(&mut self) {
        self.scroll = 0;
        self.sel = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_that_are_used_by_typing_to_them() {
        for c in ["ssh me@host", "vim a.txt", r"C:\Tools\Vim\vim.EXE x", "python", "node", "PYTHON.exe", "less log.txt", "wsl", "psql -U me db"] {
            assert!(interactive_by_name(c), "{c}");
        }
        for c in ["python run.py", "node build.js", "cargo build", "git log", "ls", "echo ssh", ""] {
            assert!(!interactive_by_name(c), "{c}");
        }
    }
}
