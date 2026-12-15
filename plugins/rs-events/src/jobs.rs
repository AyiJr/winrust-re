//! The work that waits on Windows, each piece on a thread of its own that ends with it: at rest nothing runs. What a thread finds goes
//! into an inbox and a message wakes the window ([`MSG`]); the window drops what belongs to an `epoch` that has passed (another log,
//! another level).
//!
//! * a page of a log (and, after the first one, the count of each level in the whole log);
//! * the texts of events (only those on screen, or all loaded ones while a search is typed);
//! * the details of the selected event;
//! * the list of logs; saving a copy; saving and clearing.
//!
//! A newer reading stops the one before it (`EvtCancel` reaches the call waiting inside Windows), and so does closing the window.
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use crate::evt::{self, CANCELLED, Cancel, Handle, LogId, Query, Res};
use crate::export::{self, Fail, Ops, Real};
use crate::logs::{self, Log};
use crate::publishers::{Publishers, no_message_with};
use crate::query::{self, Level, PAGE, Source};
use crate::values::{KINDS, Row, System};
use crate::xml;

/// `WM_APP + 1`: the inbox has something.
pub const MSG: u32 = 0x8001;

pub struct Detail {
    pub record: u64,
    pub text: String,
    pub user: String,
    pub computer: String,
    pub task: String,
    pub xml: String,
}

pub enum Msg {
    Logs { windows: Vec<Log>, others: Vec<Log>, errors24: [Option<u64>; 2] },
    Rows { epoch: u64, rows: Vec<Row> },
    /// A page is read: `more` is where the next one starts; `err` why it stopped.
    Page { epoch: u64, more: Option<String>, err: Option<u32> },
    Counts { epoch: u64, counts: [u64; KINDS] },
    Texts { epoch: u64, texts: Vec<(u64, String)> },
    Detail { epoch: u64, d: Detail },
    Saved(Result<PathBuf, u32>),
    Cleared(Result<PathBuf, Fail>),
}

/// Where the threads put what they found.
#[derive(Clone, Default)]
pub struct Post {
    pub hwnd: isize,
    inbox: Arc<Mutex<Vec<Msg>>>,
}

impl Post {
    pub fn send(&self, m: Msg) {
        self.inbox.lock().unwrap().push(m);
        if self.hwnd != 0 {
            winrust_ui::window::post(self.hwnd, MSG, 0, 0);
        }
    }
    pub fn take(&self) -> Vec<Msg> {
        std::mem::take(&mut *self.inbox.lock().unwrap())
    }
}

#[derive(Default)]
pub struct Jobs {
    pub post: Post,
    pubs: Arc<Mutex<Publishers>>,
    reading: Option<Arc<Cancel>>,
    /// The count of the levels, which a next page does not stop.
    counting: Option<Arc<Cancel>>,
    /// The epoch the window shows: a text or details job of an older one stops.
    epoch: Arc<AtomicU64>,
    texts_busy: Arc<AtomicBool>,
}

impl Drop for Jobs {
    fn drop(&mut self) {
        self.stop();
    }
}

/// An open query that can be opened again after an event (the reader needs it when a batch fails).
struct Live<'a> {
    log: &'a LogId,
    xpath: &'a str,
    cancel: &'a Cancel,
    q: Option<Query<'a>>,
}

impl Source for Live<'_> {
    type Ev = Arc<Handle>;
    fn next(&mut self, max: usize) -> Res<Vec<Arc<Handle>>> {
        let q = self.q.as_ref().ok_or(CANCELLED)?;
        Ok(q.next(max)?.into_iter().map(Arc::new).collect())
    }
    fn reopen(&mut self, last: Option<&Arc<Handle>>) -> Res<bool> {
        let b = last.map(|e| evt::bookmark(e)).transpose()?;
        self.q = None; // the old one lets go of the cancel before the new one takes it
        let q = Query::open(self.log, self.xpath, self.cancel)?;
        let ok = match b {
            Some(b) => q.seek_after(&b)?,
            None => true,
        };
        self.q = Some(q);
        Ok(ok)
    }
}

/// Reads one page of `log` (after `after`, a bookmark) and hands its rows to `sink`, the first screen at once. The bookmark of the
/// page's last event when there is more.
pub fn read_page(log: &LogId, xpath: &str, level: Level, after: Option<&str>, cancel: &Cancel, sink: &mut dyn FnMut(Vec<Row>)) -> Res<Option<String>> {
    let q = Query::open(log, xpath, cancel)?;
    if let Some(b) = after
        && !q.seek_after(b)?
    {
        // the last event shown is gone (the log was cleared or rolled over): so is everything older
        sink(Vec::new());
        return Ok(None);
    }
    let mut src = Live { log, xpath, cancel, q: Some(q) };
    let mut sys = System::new()?;
    let mut keep = |ev: Arc<Handle>| {
        let r = sys.row(&ev).ok().filter(|r| level.takes(r.kind)).map(|mut r| {
            r.ev = Some(ev.clone());
            r
        });
        (r, ev)
    };
    let last = query::read_page(&mut src, PAGE, &mut keep, sink)?;
    last.map(|e| evt::bookmark(&e)).transpose()
}

/// How many events of each level the query finds: a walk over the whole log.
pub fn count_levels(log: &LogId, xpath: &str, cancel: &Cancel) -> Res<[u64; KINDS]> {
    let q = Query::open(log, xpath, cancel)?;
    let mut sys = System::new()?;
    let mut n = [0; KINDS];
    loop {
        let b = q.next(512)?;
        if b.is_empty() {
            return Ok(n);
        }
        for ev in b {
            if let Ok(k) = sys.kind(&ev) {
                n[k as usize] += 1;
            }
        }
    }
}

/// Errors and critical events of the last 24 hours.
pub fn errors24(log: &str) -> Option<u64> {
    let cancel = Cancel::default();
    let q = Query::open(&LogId::Channel(log.into()), &query::xpath(Level::Errors, Some(24), None), &cancel).ok()?;
    let mut n = 0;
    loop {
        match q.next(256) {
            Ok(b) if b.is_empty() => return Some(n),
            Ok(b) => n += b.len() as u64,
            Err(_) => return None,
        }
    }
}

/// The four Windows logs as the PC reports them, and every other one.
pub fn all_logs() -> (Vec<Log>, Vec<Log>) {
    let windows = logs::WINDOWS
        .iter()
        .map(|p| {
            let c = evt::count(&LogId::Channel((*p).into()));
            Log { path: (*p).into(), denied: c == Err(5), count: c.ok() }
        })
        .collect();
    (windows, logs::read())
}

fn detail(row: &Row, ev: &Handle, pubs: &Mutex<Publishers>, file: Option<PathBuf>) -> Detail {
    let (user, computer, task_n) = System::new().and_then(|mut s| s.who(ev)).unwrap_or_default();
    let raw = evt::xml(ev).unwrap_or_default();
    let mut p = pubs.lock().unwrap();
    p.set_file(file);
    let text = p.message(ev, &row.src).unwrap_or_else(|| no_message_with(row.id, &row.src, &xml::data(&raw)));
    let task = p.task(ev, &row.src).unwrap_or_else(|| if task_n == 0 { t!("Нет", "None", ja: "なし", pt: "Nenhuma", zh: "无").into() } else { task_n.to_string() });
    Detail { record: row.record, text, user, computer, task, xml: xml::pretty(&raw) }
}

impl Jobs {
    pub fn new(hwnd: isize) -> Self {
        let mut j = Self::default();
        j.post.hwnd = hwnd;
        j
    }

    /// Stops the reading that runs (a page, a count).
    pub fn stop(&mut self) {
        for c in [self.reading.take(), self.counting.take()].into_iter().flatten() {
            c.stop();
        }
    }

    /// The window now shows `epoch`: what is still read for another one stops.
    pub fn set_epoch(&mut self, epoch: u64) {
        self.epoch.store(epoch, Relaxed);
    }

    /// Reads a page; the first one of a log (`after` is none) is followed by the count of its levels.
    pub fn load(&mut self, epoch: u64, log: LogId, filter: Option<String>, level: Level, after: Option<String>) {
        let first = after.is_none();
        if first {
            self.stop();
        } else if let Some(c) = self.reading.take() {
            c.stop();
        }
        let cancel = Arc::new(Cancel::default());
        self.reading = Some(cancel.clone());
        let count = first.then(|| Arc::new(Cancel::default()));
        self.counting = count.clone().or(self.counting.take());
        let post = self.post.clone();
        std::thread::spawn(move || {
            let xpath = query::xpath(level, None, filter.as_deref());
            let r = read_page(&log, &xpath, level, after.as_deref(), &cancel, &mut |rows| post.send(Msg::Rows { epoch, rows }));
            match r {
                Err(CANCELLED) => return,
                Err(e) => return post.send(Msg::Page { epoch, more: None, err: Some(e) }),
                Ok(more) => post.send(Msg::Page { epoch, more, err: None }),
            }
            if let Some(cc) = count
                && let Ok(counts) = count_levels(&log, &query::xpath(Level::All, None, filter.as_deref()), &cc)
            {
                post.send(Msg::Counts { epoch, counts });
            }
        });
    }

    /// Reads the texts of these events, unless texts are being read already (the window asks again for what is still missing).
    pub fn texts(&self, epoch: u64, file: Option<PathBuf>, items: Vec<(u64, Arc<Handle>, Arc<str>, u16)>) -> bool {
        if items.is_empty() || self.texts_busy.swap(true, Relaxed) {
            return false;
        }
        let (post, pubs, busy, cur) = (self.post.clone(), self.pubs.clone(), self.texts_busy.clone(), self.epoch.clone());
        std::thread::spawn(move || {
            let mut out = Vec::new();
            {
                let mut p = pubs.lock().unwrap();
                p.set_file(file);
                for (rec, ev, src, id) in items {
                    if cur.load(Relaxed) != epoch {
                        break;
                    }
                    out.push((rec, p.text(&ev, &src, id)));
                }
            }
            busy.store(false, Relaxed);
            post.send(Msg::Texts { epoch, texts: out });
        });
        true
    }

    pub fn detail(&self, epoch: u64, file: Option<PathBuf>, row: Row) {
        let Some(ev) = row.ev.clone() else { return };
        let (post, pubs, cur) = (self.post.clone(), self.pubs.clone(), self.epoch.clone());
        std::thread::spawn(move || {
            let d = detail(&row, &ev, &pubs, file);
            if cur.load(Relaxed) == epoch {
                post.send(Msg::Detail { epoch, d });
            }
        });
    }

    pub fn logs(&self) {
        let post = self.post.clone();
        std::thread::spawn(move || {
            let (windows, others) = all_logs();
            let errors24 = [errors24("System"), errors24("Application")];
            post.send(Msg::Logs { windows, others, errors24 });
        });
    }

    /// Saves the whole log to `to` or a free name next to it.
    pub fn export(&self, log: LogId, to: PathBuf) {
        let post = self.post.clone();
        std::thread::spawn(move || {
            let file = export::free_name(&Real, &to);
            post.send(Msg::Saved(Real.export(&log, &file, false).map(|_| file)));
        });
    }

    /// Saves the log, checks the copy, and only then clears it (see `export`).
    pub fn clear(&self, channel: String, to: PathBuf) {
        let post = self.post.clone();
        std::thread::spawn(move || post.send(Msg::Cleared(export::save_and_clear(&Real, &channel, &to))));
    }
}
