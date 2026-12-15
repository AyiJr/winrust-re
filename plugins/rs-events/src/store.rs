//! What the viewer remembers between runs, in `%LOCALAPPDATA%\WinRust\rs-events.txt` as `key=value` lines: the log that was open, the
//! level chip, the order, and how the details were shown. The window's place is the toolkit's own file.
use std::path::{Path, PathBuf};

use crate::evt::LogId;
use crate::query::{LEVELS, Level};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub log: LogId,
    pub level: Level,
    pub oldest_first: bool,
    pub xml: bool,
    pub big: bool,
}

impl Default for Saved {
    fn default() -> Self {
        Self { log: LogId::Channel("System".into()), level: Level::All, oldest_first: false, xml: false, big: false }
    }
}

pub fn path() -> PathBuf {
    winrust_common::local_file("rs-events.txt")
}

impl Saved {
    pub fn parse(s: &str) -> Self {
        let mut v = Self::default();
        for (k, val) in s.lines().filter_map(|l| l.split_once('=')) {
            let on = val.trim() == "1";
            match k.trim() {
                // a saved file is not opened again by itself: it may be gone, and it was opened for a reason that has passed
                "log" if !val.trim().is_empty() => v.log = LogId::Channel(val.trim().to_owned()),
                "level" => v.level = val.trim().parse::<usize>().ok().and_then(|i| LEVELS.get(i).copied()).unwrap_or_default(),
                "oldest" => v.oldest_first = on,
                "xml" => v.xml = on,
                "big" => v.big = on,
                _ => {}
            }
        }
        v
    }

    pub fn text(&self) -> String {
        let log = self.log.channel().unwrap_or("System");
        let level = LEVELS.iter().position(|l| *l == self.level).unwrap_or(0);
        let b = |x: bool| u8::from(x);
        format!("log={log}\nlevel={level}\noldest={}\nxml={}\nbig={}\n", b(self.oldest_first), b(self.xml), b(self.big))
    }

    pub fn load(p: &Path) -> Self {
        std::fs::read_to_string(p).map(|s| Self::parse(&s)).unwrap_or_default()
    }

    pub fn save(&self, p: &Path) {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, self.text());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_come_back_as_they_were_saved() {
        let s = Saved { log: LogId::Channel("Microsoft-Windows-PowerShell/Operational".into()), level: Level::Warnings, oldest_first: true, xml: true, big: false };
        assert_eq!(Saved::parse(&s.text()), s);
        assert_eq!(Saved::parse(""), Saved::default());
        assert_eq!(Saved::parse("level=99\nlog=\njunk\nbig=1"), Saved { big: true, ..Saved::default() }, "what makes no sense is the default");
        let f = Saved { log: LogId::File(r"C:\a.evtx".into()), ..Saved::default() };
        assert_eq!(Saved::parse(&f.text()).log, LogId::Channel("System".into()), "a file is not reopened");
    }
}
