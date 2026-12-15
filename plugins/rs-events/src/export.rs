//! Saving a log to a file, and the one thing here that cannot be undone: clearing it.
//!
//! The order is the rule. The log is first exported (`EvtExportLog`) and the file opened again and looked into; only then is the log
//! cleared. Events written between the two would be lost if the log were simply emptied, so the clearing uses `EvtClearLog`'s own
//! backup, which Windows makes in the same step: that second file holds everything up to the last event, and takes the place of the
//! first. `EvtClearLog`'s backup alone would not do, because it can only be checked when the log is already empty.
//!
//! What Windows is asked goes through [`Ops`], so that the tests can check the order on a log that does not exist.
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::EventLog::*;
use winrust_common::{wide, wide_os};

use crate::evt::{Cancel, LogId, Query, Res};
use crate::values::System;

pub trait Ops {
    /// The number of the newest event of a log or of a saved file; none when it is empty. For a file this is the proof that it can be
    /// opened and read.
    fn newest(&self, log: &LogId) -> Res<Option<u64>>;
    /// Writes the whole log to a file; `over` replaces one that is there (the user was asked by the save dialog).
    fn export(&self, log: &LogId, to: &Path, over: bool) -> Res<()>;
    /// Empties the log; Windows writes what it held to `backup` in the same step, and clears nothing when it cannot.
    fn clear(&self, channel: &str, backup: &Path) -> Res<()>;
    fn exists(&self, p: &Path) -> bool;
    /// `from` takes the place of `to`.
    fn replace(&self, from: &Path, to: &Path) -> bool;
}

#[derive(Debug, PartialEq, Eq)]
pub enum Fail {
    /// The copy could not be written; nothing was cleared.
    Save(u32),
    /// The copy was written but does not open, or lacks events; nothing was cleared.
    Check,
    /// The copy is there, the log refused to be cleared.
    Clear(u32),
}

/// `want`, or `want (2)`, `(3)`: never a file that is there, nor one whose `.new` companion is.
pub fn free_name(ops: &dyn Ops, want: &Path) -> PathBuf {
    let stem = want.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    (1..).map(|n| if n == 1 { want.to_path_buf() } else { want.with_file_name(format!("{stem} ({n}).evtx")) }).find(|p| !ops.exists(p) && !ops.exists(&companion(p))).unwrap_or_else(|| want.to_path_buf())
}

fn companion(file: &Path) -> PathBuf {
    file.with_extension("rest.evtx")
}

/// The file opens and its newest event is at least `newest`.
fn holds(ops: &dyn Ops, file: &Path, newest: u64) -> bool {
    matches!(ops.newest(&LogId::File(file.to_path_buf())), Ok(Some(n)) if n >= newest)
}

/// Saves `channel` to `file` (or a free name next to it), looks into the copy, and only then clears the log. The file it went to.
pub fn save_and_clear(ops: &dyn Ops, channel: &str, file: &Path) -> Result<PathBuf, Fail> {
    let log = LogId::Channel(channel.to_owned());
    let newest = ops.newest(&log).map_err(Fail::Save)?.ok_or(Fail::Check)?;
    let file = free_name(ops, file);
    ops.export(&log, &file, false).map_err(Fail::Save)?;
    if !holds(ops, &file, newest) {
        return Err(Fail::Check);
    }
    let rest = companion(&file);
    ops.clear(channel, &rest).map_err(Fail::Clear)?;
    // the second copy has the events that came in between, too; when it cannot take the first one's place, both stay
    if holds(ops, &rest, newest) {
        ops.replace(&rest, &file);
    }
    Ok(file)
}

/// The machine.
pub struct Real;

impl Ops for Real {
    fn newest(&self, log: &LogId) -> Res<Option<u64>> {
        let cancel = Cancel::default();
        let q = Query::open(log, "*", &cancel)?;
        let Some(ev) = q.next(1)?.pop() else { return Ok(None) };
        System::new()?.row(&ev).map(|r| Some(r.record))
    }

    fn export(&self, log: &LogId, to: &Path, over: bool) -> Res<()> {
        let kind = if log.channel().is_some() { EvtExportLogChannelPath } else { EvtExportLogFilePath } | if over { EvtExportLogOverwrite } else { 0 };
        // SAFETY: NUL-terminated strings that live for the call.
        unsafe { if EvtExportLog(0, log.wide().as_ptr(), wide("*").as_ptr(), wide_os(to).as_ptr(), kind) == 0 { Err(GetLastError()) } else { Ok(()) } }
    }

    fn clear(&self, channel: &str, backup: &Path) -> Res<()> {
        // SAFETY: NUL-terminated strings that live for the call.
        unsafe { if EvtClearLog(0, wide(channel).as_ptr(), wide_os(backup).as_ptr(), 0) == 0 { Err(GetLastError()) } else { Ok(()) } }
    }

    fn exists(&self, p: &Path) -> bool {
        p.symlink_metadata().is_ok()
    }

    fn replace(&self, from: &Path, to: &Path) -> bool {
        std::fs::rename(from, to).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    /// A PC with one log and a folder, both made up. `did` is what was asked of it, in order.
    #[derive(Default)]
    struct Fake {
        log: RefCell<Vec<u64>>,
        files: RefCell<BTreeMap<String, Vec<u64>>>,
        did: RefCell<Vec<String>>,
        /// An event written right after the export.
        late: Option<u64>,
        no_space: bool,
        /// The export says it worked and the file is cut short, or does not open.
        torn: bool,
        unreadable: bool,
        refuses: bool,
        stuck: bool,
    }

    fn name(p: &Path) -> String {
        p.file_name().unwrap().to_string_lossy().into_owned()
    }

    impl Ops for Fake {
        fn newest(&self, log: &LogId) -> Res<Option<u64>> {
            match log {
                LogId::Channel(_) => Ok(self.log.borrow().last().copied()),
                LogId::File(p) => {
                    self.did.borrow_mut().push(format!("open {}", name(p)));
                    if self.unreadable { Err(1500) } else { self.files.borrow().get(&name(p)).map(|f| f.last().copied()).ok_or(2) }
                }
            }
        }
        fn export(&self, _: &LogId, to: &Path, over: bool) -> Res<()> {
            assert!(!over, "a clearing never writes over a file");
            self.did.borrow_mut().push(format!("export {}", name(to)));
            if self.no_space {
                return Err(112);
            }
            let mut log = self.log.borrow_mut();
            let n = log.len() - usize::from(self.torn);
            self.files.borrow_mut().insert(name(to), log[..n].to_vec());
            log.extend(self.late);
            Ok(())
        }
        fn clear(&self, _: &str, backup: &Path) -> Res<()> {
            self.did.borrow_mut().push(format!("clear {}", name(backup)));
            if self.refuses {
                return Err(5);
            }
            let all = std::mem::take(&mut *self.log.borrow_mut());
            self.files.borrow_mut().insert(name(backup), all);
            Ok(())
        }
        fn exists(&self, p: &Path) -> bool {
            self.files.borrow().contains_key(&name(p))
        }
        fn replace(&self, from: &Path, to: &Path) -> bool {
            self.did.borrow_mut().push(format!("replace {}", name(to)));
            if self.stuck {
                return false;
            }
            let mut f = self.files.borrow_mut();
            let v = f.remove(&name(from)).unwrap();
            f.insert(name(to), v);
            true
        }
    }

    fn fake() -> Fake {
        Fake { log: RefCell::new(vec![7, 8, 9]), ..Fake::default() }
    }

    fn run(f: &Fake) -> Result<String, Fail> {
        save_and_clear(f, "System", Path::new(r"C:\d\System.evtx")).map(|p| name(&p))
    }

    fn cleared(f: &Fake) -> bool {
        f.did.borrow().iter().any(|d| d.starts_with("clear"))
    }

    #[test]
    fn the_copy_is_written_and_opened_before_the_log_is_cleared() {
        let f = fake();
        assert_eq!(run(&f).as_deref(), Ok("System.evtx"));
        assert_eq!(*f.did.borrow(), ["export System.evtx", "open System.evtx", "clear System.rest.evtx", "open System.rest.evtx", "replace System.evtx"]);
        assert!(f.log.borrow().is_empty());
        assert_eq!(*f.files.borrow(), BTreeMap::from([("System.evtx".to_string(), vec![7, 8, 9])]), "one file is left");
    }

    #[test]
    fn an_event_written_in_between_is_in_the_copy_too() {
        let f = Fake { late: Some(10), ..fake() };
        assert!(run(&f).is_ok());
        assert_eq!(f.files.borrow()["System.evtx"], [7, 8, 9, 10]);
        // the second file could not be moved: both are kept, none is lost
        let f = Fake { late: Some(10), stuck: true, ..fake() };
        assert!(run(&f).is_ok());
        assert_eq!(f.files.borrow()["System.evtx"], [7, 8, 9]);
        assert_eq!(f.files.borrow()["System.rest.evtx"], [7, 8, 9, 10]);
    }

    #[test]
    fn nothing_is_cleared_when_the_copy_fails_in_any_way() {
        for (f, want) in [(Fake { no_space: true, ..fake() }, Fail::Save(112)), (Fake { torn: true, ..fake() }, Fail::Check), (Fake { unreadable: true, ..fake() }, Fail::Check), (Fake::default(), Fail::Check)] {
            let n = f.log.borrow().len();
            assert_eq!(run(&f), Err(want));
            assert!(!cleared(&f));
            assert_eq!(f.log.borrow().len(), n);
        }
    }

    #[test]
    fn a_log_that_refuses_keeps_its_events_and_the_copy_stays() {
        let f = Fake { refuses: true, ..fake() };
        assert_eq!(run(&f), Err(Fail::Clear(5)));
        assert_eq!((f.log.borrow().len(), f.files.borrow().len()), (3, 1));
    }

    #[test]
    fn a_file_of_that_name_is_never_written_over() {
        let f = fake();
        f.files.borrow_mut().insert("System.evtx".into(), vec![1]);
        f.files.borrow_mut().insert("System (2).rest.evtx".into(), vec![2]);
        assert_eq!(run(&f).as_deref(), Ok("System (3).evtx"));
        assert_eq!(f.files.borrow()["System.evtx"], [1]);
        assert_eq!(f.files.borrow()["System (2).rest.evtx"], [2]);
    }
}
