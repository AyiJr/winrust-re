//! Unsaved text kept beside the user's files, never in them: `%LOCALAPPDATA%\WinRust\notepad-drafts\<session>\<tab>.draft`. A tab with
//! changes is written there a few seconds after the last one and when the session ends; saving or closing the tab removes it. What is
//! left after a crash, a power cut or a sign-out is brought back by the next start.
//!
//! Each running window has a folder of its own and holds a file in it open, shared with nobody: a folder whose lock can be taken has no
//! owner any more.
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use crate::buffer::Buffer;
use crate::encoding::{Enc, Eol, Format};
use crate::save::Stamp;

/// What is kept of a tab.
#[derive(Clone)]
pub struct Draft {
    pub path: Option<PathBuf>,
    pub text: Buffer,
    pub format: Format,
    pub eol: Eol,
    pub raw: Option<Enc>,
    pub stamp: Option<Stamp>,
    pub caret: usize,
}

const HEAD: &str = "WinRust Notepad draft 1";

fn enc_key(e: Enc) -> usize {
    Enc::ALL.iter().position(|x| *x == e).unwrap_or(0)
}
const EOLS: [Eol; 3] = [Eol::Crlf, Eol::Lf, Eol::Cr];

/// The head is lines of `key value`, the text follows an empty line as UTF-16 LE, unit by unit: whatever the tab holds, it holds.
fn pack(d: &Draft) -> Vec<u8> {
    let hex: String = d.path.iter().flat_map(|p| p.as_os_str().encode_wide()).map(|u| format!("{u:04x}")).collect();
    let stamp = d.stamp.map_or_else(String::new, |s| format!("{} {}", s.size, s.time));
    let head = format!(
        "{HEAD}\npath {hex}\nencoding {} {}\nlines {}\nraw {}\nstamp {stamp}\ncaret {}\nunits {}\n\n",
        enc_key(d.format.enc),
        u8::from(d.format.mark),
        EOLS.iter().position(|e| *e == d.eol).unwrap_or(0),
        d.raw.map_or_else(String::new, |e| enc_key(e).to_string()),
        d.caret,
        d.text.len()
    );
    let mut out = head.into_bytes();
    out.reserve(d.text.len() * 2);
    for c in d.text.chunks() {
        out.extend(c.to_vec().iter().flat_map(|u| u.to_le_bytes()));
    }
    out
}

/// None for a file that is not a whole draft.
fn unpack(b: &[u8]) -> Option<Draft> {
    let cut = b.windows(2).position(|w| w == b"\n\n")?;
    let head = std::str::from_utf8(&b[..cut]).ok()?;
    let mut lines = head.lines();
    if lines.next()? != HEAD {
        return None;
    }
    let get = |k: &str| head.lines().find_map(|l| l.strip_prefix(k)).map(str::trim);
    let nums = |k: &str| -> Vec<u64> { get(k).unwrap_or_default().split(' ').filter_map(|n| n.parse().ok()).collect() };
    let hex = get("path ").unwrap_or_default().as_bytes();
    let wide: Vec<u16> = hex.chunks(4).filter_map(|h| u16::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()).collect();
    let body = &b[cut + 2..];
    let units: Vec<u16> = body.as_chunks::<2>().0.iter().map(|x| u16::from_le_bytes(*x)).collect();
    if units.len() as u64 != *nums("units ").first()? {
        return None;
    }
    let enc = nums("encoding ");
    let stamp = nums("stamp ");
    Some(Draft {
        path: (!wide.is_empty()).then(|| PathBuf::from(std::ffi::OsString::from_wide(&wide))),
        format: Format { enc: *Enc::ALL.get(*enc.first()? as usize)?, mark: enc.get(1) != Some(&0) },
        eol: *EOLS.get(*nums("lines ").first()? as usize)?,
        raw: nums("raw ").first().and_then(|&i| Enc::ALL.get(i as usize)).copied(),
        stamp: (stamp.len() == 2).then(|| Stamp { size: stamp[0], time: stamp[1] }),
        caret: nums("caret ").first().map_or(0, |&c| (c as usize).min(units.len())),
        text: Buffer::from_units(&units),
    })
}

/// The drafts of this window.
pub struct Drafts {
    root: PathBuf,
    dir: PathBuf,
    /// Held open while the window lives.
    lock: Option<File>,
}

const LOCK: &str = "lock";

fn take_lock(dir: &Path) -> Option<File> {
    OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(dir.join(LOCK)).ok()
}

impl Drafts {
    /// Nothing is made on the disk before the first draft is written.
    pub fn new(root: PathBuf) -> Self {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let dir = root.join(format!("{t}-{}", std::process::id()));
        Self { root, dir, lock: None }
    }
    fn file(&self, id: u32) -> PathBuf {
        self.dir.join(format!("{id}.draft"))
    }
    /// Keeps a tab's text: a temporary file first, so that a draft that is there is whole.
    pub fn keep(&mut self, id: u32, d: &Draft) -> io::Result<()> {
        if self.lock.is_none() {
            std::fs::create_dir_all(&self.dir)?;
            self.lock = take_lock(&self.dir);
        }
        let tmp = self.dir.join(format!("{id}.tmp"));
        let mut f = File::create(&tmp)?;
        f.write_all(&pack(d))?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, self.file(id))
    }
    /// The tab was saved or closed.
    pub fn forget(&self, id: u32) {
        if self.lock.is_some() {
            let _ = std::fs::remove_file(self.file(id));
        }
    }
    /// The folders of windows that are gone, with their locks so that only one start takes them.
    fn left(&self) -> Vec<(PathBuf, File)> {
        let dirs = std::fs::read_dir(&self.root).into_iter().flatten().flatten().map(|e| e.path());
        let mut v: Vec<_> = dirs.filter(|p| *p != self.dir && p.is_dir()).filter_map(|p| take_lock(&p).map(|l| (p, l))).collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }
    fn drafts_in(dir: &Path) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "draft")).collect();
        v.sort_by_key(|p| p.file_stem().and_then(|s| s.to_string_lossy().parse::<u32>().ok()).unwrap_or(u32::MAX));
        v
    }
    /// There is something to bring back.
    pub fn waiting(&self) -> bool {
        self.left().iter().any(|(d, _)| !Self::drafts_in(d).is_empty())
    }
    /// Brings back what windows that are gone have left. `take` gives each tab its number here; its draft is in this window's folder
    /// before the old one is removed. A file that is no whole draft stays where it is.
    pub fn restore(&mut self, mut take: impl FnMut(Draft) -> u32) {
        for (dir, lock) in self.left() {
            let mut all = true;
            for p in Self::drafts_in(&dir) {
                let moved = std::fs::read(&p).ok().and_then(|b| unpack(&b)).is_some_and(|d| {
                    let id = take(d.clone());
                    self.keep(id, &d).is_ok()
                });
                if moved {
                    let _ = std::fs::remove_file(&p);
                }
                all &= moved;
            }
            drop(lock);
            if all {
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
    }
}

impl Drop for Drafts {
    /// The window closed as it should: its folder goes when no draft is in it.
    fn drop(&mut self) {
        if self.lock.take().is_some() && Self::drafts_in(&self.dir).is_empty() {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::tests::Tmp;

    fn draft(s: &[u16], path: Option<&str>) -> Draft {
        Draft {
            path: path.map(PathBuf::from),
            text: Buffer::from_units(s),
            format: Format { enc: Enc::Utf16Le, mark: false },
            eol: Eol::Lf,
            raw: Some(Enc::Ansi),
            stamp: Some(Stamp { size: 7, time: 133_000_000_000_000_000 }),
            caret: 2,
        }
    }

    #[test]
    fn a_draft_holds_everything_of_a_tab() {
        // a line end pair, half of a pair, the two line feeds that end the head, and a name out of the Latin letters
        let t = [97, 13, 10, 0xD800, 10, 10, 0];
        for p in [Some(r"C:\мои файлы\日本 a.txt"), None] {
            let d = draft(&t, p);
            let b = pack(&d);
            let u = unpack(&b).unwrap();
            assert_eq!((u.path, u.format, u.eol, u.raw, u.stamp, u.caret), (d.path, d.format, d.eol, d.raw, d.stamp, d.caret));
            assert_eq!(u.text.read(0..9), t);
            assert!(unpack(&b[..b.len() - 1]).is_none(), "one that was cut is not taken");
        }
        assert!(unpack(b"").is_none() && unpack(b"something\n\nelse").is_none());
    }

    #[test]
    fn what_a_window_left_is_brought_back_once_and_never_from_one_that_runs() {
        let t = Tmp::new("drafts");
        let mut a = Drafts::new(t.0.join("d"));
        a.keep(1, &draft(&[97], Some("a.txt"))).unwrap();
        a.keep(2, &draft(&[98], None)).unwrap();
        a.keep(2, &draft(&[98, 99], None)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(3));
        let mut b = Drafts::new(t.0.join("d"));
        assert!(!b.waiting(), "the first still runs");
        // it ends without closing its tabs
        drop(a);
        assert!(b.waiting());
        let mut got = Vec::new();
        b.restore(|d| {
            got.push((d.path.clone(), d.text.read(0..9)));
            10 + got.len() as u32
        });
        assert_eq!(got, [(Some(PathBuf::from("a.txt")), vec![97]), (None, vec![98, 99])]);
        assert!(!b.waiting());
        assert!(b.file(11).exists() && b.file(12).exists(), "they are this window's drafts now");
        b.forget(11);
        b.forget(12);
        let dir = b.dir.clone();
        drop(b);
        assert!(!dir.exists());
        assert_eq!(std::fs::read_dir(t.0.join("d")).unwrap().count(), 0);
    }

    #[test]
    fn a_file_that_is_no_draft_is_left_alone() {
        let t = Tmp::new("drafts-bad");
        let dir = t.0.join("old");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("1.draft"), "half a dra").unwrap();
        let mut b = Drafts::new(t.0.clone());
        b.restore(|_| panic!("nothing to take"));
        assert!(dir.join("1.draft").exists());
    }
}
