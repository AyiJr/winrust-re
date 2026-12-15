//! The events of the open log as the list shows them, with no window and no Windows: what was loaded, what the search keeps, in which
//! order, under which day, and which one is selected.
//!
//! The level chip and `/f:` are part of the query (they cover the whole log); the search covers what is loaded: an event's source,
//! its number and its text, the text once it has been read (the viewer reads the texts of all loaded events while a search is typed).
use crate::query::Level;
use crate::time::Local;
use crate::values::{KINDS, Kind, Row, short};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Loading,
    Ready,
    /// The log needs rights we do not have.
    Denied,
    /// The log could not be read: the system's reason.
    Failed(u32),
}

pub struct Model {
    pub rows: Vec<Row>,
    /// Indices into `rows`: what the search keeps, in the order shown.
    pub shown: Vec<usize>,
    pub level: Level,
    pub search: String,
    pub oldest_first: bool,
    /// The record number of the selected event.
    pub sel: Option<u64>,
    /// Where the next page starts (a bookmark): the log has older events.
    pub more: Option<String>,
    pub phase: Phase,
    /// Events of each level in the whole log (within `/f:`), once counted.
    pub counts: Option<[u64; KINDS]>,
}

impl Default for Model {
    fn default() -> Self {
        Self { rows: Vec::new(), shown: Vec::new(), level: Level::All, search: String::new(), oldest_first: false, sel: None, more: None, phase: Phase::Loading, counts: None }
    }
}

/// The search's words in an event: its source (as shown or in full), its number, its text.
pub fn matches(r: &Row, words: &str) -> bool {
    if words.is_empty() {
        return true;
    }
    let hay = format!("{} {} {}", r.src, r.id, r.text.as_deref().unwrap_or_default()).to_lowercase();
    words.split_whitespace().all(|w| hay.contains(w))
}

impl Model {
    /// A new log or level: nothing loaded yet.
    pub fn reset(&mut self) {
        self.rows.clear();
        self.shown.clear();
        self.sel = None;
        self.more = None;
        self.counts = None;
        self.phase = Phase::Loading;
    }

    /// Takes what a page brought (behind what is there) and shows it.
    pub fn add(&mut self, rows: Vec<Row>) {
        self.rows.extend(rows);
        self.refresh();
    }

    /// Puts the search and the order into `shown`; the selection stays on its event if that is still shown.
    pub fn refresh(&mut self) {
        let words = self.search.trim().to_lowercase();
        self.shown = (0..self.rows.len()).filter(|&i| matches(&self.rows[i], &words)).collect();
        let rows = &self.rows;
        self.shown.sort_by_key(|&i| (rows[i].time, rows[i].record));
        if !self.oldest_first {
            self.shown.reverse();
        }
        if self.sel.is_some_and(|s| !self.shown.iter().any(|&i| self.rows[i].record == s)) {
            self.sel = None;
        }
    }

    pub fn row(&self, at: usize) -> Option<&Row> {
        self.shown.get(at).map(|&i| &self.rows[i])
    }

    pub fn selected(&self) -> Option<&Row> {
        let s = self.sel?;
        self.rows.iter().find(|r| r.record == s)
    }

    /// Where the selected event is among those shown.
    pub fn sel_at(&self) -> Option<usize> {
        let s = self.sel?;
        self.shown.iter().position(|&i| self.rows[i].record == s)
    }

    pub fn select_at(&mut self, at: usize) {
        if let Some(r) = self.row(at) {
            self.sel = Some(r.record);
        }
    }

    /// The headings over the days, as `(the first row under it, its text)`.
    pub fn days(&self, today: &Local) -> Vec<(usize, String)> {
        let mut out: Vec<(usize, String)> = Vec::new();
        let mut last: Option<Local> = None;
        for (at, &i) in self.shown.iter().enumerate() {
            let d = self.rows[i].at;
            if !last.is_some_and(|l| l.same_day(&d)) {
                out.push((at, d.heading(today)));
                last = Some(d);
            }
        }
        out
    }

    /// The numbers on the chips: all, errors (with critical), warnings, information, verbose. None until counted.
    pub fn chip_counts(&self) -> Option<[u64; 5]> {
        let c = self.counts?;
        let k = |x: Kind| c[x as usize];
        Some([c.iter().sum(), k(Kind::Critical) + k(Kind::Error), k(Kind::Warning), k(Kind::Info), k(Kind::Verbose)])
    }

    /// Loaded events without their text yet, in the order shown from `from`, at most `n`.
    pub fn without_text(&self, from: usize, n: usize) -> Vec<usize> {
        self.shown.iter().skip(from).copied().filter(|&i| self.rows[i].text.is_none() && self.rows[i].ev.is_some()).take(n).collect()
    }

    /// Texts that were read, by record number.
    pub fn set_texts(&mut self, texts: Vec<(u64, String)>) {
        for (rec, t) in texts {
            if let Some(r) = self.rows.iter_mut().find(|r| r.record == rec) {
                r.text = Some(t.into());
            }
        }
        if !self.search.trim().is_empty() {
            self.refresh();
        }
    }
}

/// The source as a row shows it.
pub fn source(r: &Row) -> &str {
    short(&r.src)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::Arc;

    pub fn row(record: u64, src: &str, id: u16, kind: Kind, day: u8, h: u8, text: &str) -> Row {
        let at = Local { y: 2026, mo: 12, d: day, h, mi: 0, s: 0 };
        let time = ((u64::from(day) * 24 + u64::from(h)) * 3600) * 10_000_000;
        Row { src: Arc::from(src), id, kind, time, at, record, text: (!text.is_empty()).then(|| text.into()), ev: None }
    }

    fn model() -> Model {
        let mut m = Model::default();
        m.add(vec![
            row(10, "Service Control Manager", 7031, Kind::Error, 15, 16, "The Windows Search service terminated"),
            row(9, "Microsoft-Windows-Kernel-Power", 41, Kind::Critical, 15, 9, "The system has rebooted"),
            // written later than its record number says (a clock that went back): the time decides
            row(8, "disk", 153, Kind::Warning, 15, 12, "The IO operation was retried"),
            row(7, "EventLog", 6005, Kind::Info, 14, 22, ""),
            row(6, "Time-Service", 37, Kind::Info, 13, 10, "NtpClient <ok> & \"good\""),
        ]);
        m
    }

    fn records(m: &Model) -> Vec<u64> {
        m.shown.iter().map(|&i| m.rows[i].record).collect()
    }

    #[test]
    fn rows_are_by_time_newest_first_or_oldest_first() {
        let mut m = model();
        assert_eq!(records(&m), [10, 8, 9, 7, 6]);
        m.oldest_first = true;
        m.refresh();
        assert_eq!(records(&m), [6, 7, 9, 8, 10]);
        // the same time: the record number orders them, so nothing jumps between two refreshes
        m.add(vec![row(11, "x", 1, Kind::Info, 13, 10, "")]);
        assert_eq!(records(&m), [6, 11, 7, 9, 8, 10]);
    }

    #[test]
    fn the_search_covers_source_number_and_text_and_keeps_the_selection_it_can() {
        let mut m = model();
        m.sel = Some(9);
        for (q, want) in [("service", vec![10, 6]), ("KERNEL-power", vec![9]), ("41", vec![9]), ("6005", vec![7]), ("<ok> &", vec![6]), ("search terminated", vec![10]), ("zzz", vec![])] {
            m.search = q.into();
            m.refresh();
            assert_eq!(records(&m), want, "{q}");
        }
        assert_eq!(m.sel, None, "the selected event is no longer shown");
        m.search = "power".into();
        m.sel = Some(9);
        m.refresh();
        assert_eq!((m.sel, m.sel_at()), (Some(9), Some(0)));
    }

    #[test]
    fn a_text_read_later_is_found_by_the_search() {
        let mut m = model();
        m.search = "started".into();
        m.refresh();
        assert!(m.shown.is_empty());
        m.set_texts(vec![(7, "The Event log service was started.".into())]);
        assert_eq!(records(&m), [7]);
    }

    #[test]
    fn days_have_their_headings() {
        let m = model();
        let today = Local { y: 2026, mo: 12, d: 15, h: 18, mi: 0, s: 0 };
        assert_eq!(m.days(&today), [(0, "Сегодня".to_string()), (3, "Вчера".to_string()), (4, "13 дек".to_string())]);
    }

    #[test]
    fn the_chips_count_the_whole_log_once_counted() {
        let mut m = model();
        assert_eq!(m.chip_counts(), None);
        m.counts = Some([1, 3, 4, 10, 2]);
        assert_eq!(m.chip_counts(), Some([20, 4, 4, 10, 2]));
    }
}
