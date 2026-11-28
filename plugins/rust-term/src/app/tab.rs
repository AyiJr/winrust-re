//! A tab: one shell session, what the view of it shows (how far it is scrolled back, what is selected), and what is known of it from
//! the marks the shell integration writes (the folder, the command that runs).
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::backend::{Profile, Shell};
use super::select::Selection;
use crate::vt::blocks::Blocks;
use crate::vt::term::Term;

pub struct Tab {
    pub id: u32,
    pub profile: Profile,
    /// `None` when the shell could not be started: the tab then shows why.
    pub shell: Option<Box<dyn Shell>>,
    pub term: Arc<Mutex<Term>>,
    pub blocks: Blocks,
    /// How many lines the view is scrolled back from the live screen (0: it follows the output).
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
}

impl Tab {
    #[must_use]
    pub fn new(id: u32, profile: Profile, shell: Option<Box<dyn Shell>>, size: (u16, u16), folder: Option<PathBuf>, awake: Arc<AtomicBool>) -> Self {
        let term = shell.as_ref().map_or_else(|| Arc::new(Mutex::new(Term::new(usize::from(size.0), usize::from(size.1)))), |s| s.term());
        let last_end = term.lock().unwrap_or_else(|e| e.into_inner()).end_line();
        Self {
            id,
            profile,
            shell,
            term,
            blocks: Blocks::default(),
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
        }
    }

    /// The window has read what the session posted.
    pub fn seen(&self) {
        self.awake.store(false, Ordering::SeqCst);
    }

    /// Takes in what the session did since the last time: the marks become blocks, the folder is remembered, the view stays on its text.
    /// `now` is the clock the blocks time their commands with. True when the folder changed (the branch must be asked again).
    pub fn sync(&mut self, now: u64) -> bool {
        let term = Arc::clone(&self.term);
        let mut t = term.lock().unwrap_or_else(|e| e.into_inner());
        let marks = t.take_marks();
        self.blocks.ingest(marks, &t, now);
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
        let changed = cwd != self.cwd;
        if changed {
            self.cwd = cwd;
        }
        if let Some(code) = self.shell.as_ref().and_then(|s| s.exited()) {
            self.exit = Some(code);
        }
        changed
    }

    /// The command that is running, when the shell's integration said one started and has not said it ended.
    #[must_use]
    pub fn running(&self) -> Option<String> {
        if self.exit.is_some() {
            return None;
        }
        self.blocks.last().filter(|b| b.running()).map(|b| b.command.clone())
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
