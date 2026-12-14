//! Step 1.4. The queue: the folder listing of a file's neighbours (the file manager's order), `Entry` rows, the previous / next rule
//! (`rule::PREV_RESTARTS`), the up-next countdown (`VP:343-350`, `VP:424-425`). Tested on temporary folders.
//!
//! What the queue is: a file opened alone brings the videos beside it, a folder brings its videos (the first plays), and several files
//! (the command line, a drop, a second launch) are the queue exactly as given. Names are in Explorer's order, `StrCmpLogicalW`, as
//! photoview's folder is.
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::types::{Entry, Secs, rule};

#[link(name = "shlwapi")]
unsafe extern "system" {
    fn StrCmpLogicalW(a: *const u16, b: *const u16) -> i32;
}

/// Explorer's order: digits compare as numbers, case does not matter.
fn natural(a: &str, b: &str) -> Ordering {
    let (a, b) = (winrust_common::wide(a), winrust_common::wide(b));
    // SAFETY: both strings are NUL-terminated and live for the call.
    unsafe { StrCmpLogicalW(a.as_ptr(), b.as_ptr()).cmp(&0) }
}

/// Whether the file's extension is one the player opens (`crate::EXTS`, any case).
pub fn is_video(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| crate::EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

/// The row of one file, as the disk has it; a file that cannot be read still has its name (the player then says why it will not play).
pub fn entry(path: &Path) -> Entry {
    let meta = std::fs::metadata(path).ok();
    Entry {
        path: path.to_path_buf(),
        name: path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        size: meta.as_ref().map_or(0, |m| m.len()),
        modified: meta.and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64),
    }
}

fn by_name(a: &Entry, b: &Entry) -> Ordering {
    natural(&a.name, &b.name).then_with(|| a.name.cmp(&b.name))
}

/// The videos directly in `dir`, in Explorer's order; an unreadable folder has none.
pub fn list_dir(dir: &Path) -> Vec<Entry> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut v: Vec<Entry> = rd.flatten().filter(|e| e.metadata().is_ok_and(|m| m.is_file()) && is_video(&e.path())).map(|e| entry(&e.path())).collect();
    v.sort_by(by_name);
    v
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

/// What "Previous" does (`VP:424`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prev {
    /// Past `rule::PREV_RESTARTS` into the file: it starts over, and the queue stays.
    Restart,
    /// The queue moved to this index.
    Moved(usize),
    /// At the first file and near its start: nothing to do.
    Stay,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Queue {
    entries: Vec<Entry>,
    index: usize,
}

impl Queue {
    /// A queue of given rows, standing at `index` (kept inside the rows).
    pub fn from_entries(entries: Vec<Entry>, index: usize) -> Self {
        let index = index.min(entries.len().saturating_sub(1));
        Self { entries, index }
    }

    /// The queue the given paths make (see the module's comment). Paths are made absolute; an empty list, or folders without a video,
    /// make an empty queue. A named file is kept whatever its extension and even if it is not there, so that the player can say why
    /// it does not play instead of silently dropping it.
    pub fn open(paths: &[PathBuf]) -> Self {
        let paths: Vec<PathBuf> = paths.iter().map(|p| std::path::absolute(p).unwrap_or_else(|_| p.clone())).collect();
        match paths.as_slice() {
            [] => Self::default(),
            [one] if one.is_dir() => Self::from_entries(list_dir(one), 0),
            [one] => {
                let mut entries = one.parent().map_or_else(Vec::new, list_dir);
                if !entries.iter().any(|e| same_path(&e.path, one)) {
                    entries.push(entry(one));
                    entries.sort_by(by_name);
                }
                let at = entries.iter().position(|e| same_path(&e.path, one)).unwrap_or(0);
                Self::from_entries(entries, at)
            }
            many => {
                let mut entries: Vec<Entry> = Vec::new();
                for p in many {
                    let found = if p.is_dir() { list_dir(p) } else { vec![entry(p)] };
                    for e in found {
                        if !entries.iter().any(|x| same_path(&x.path, &e.path)) {
                            entries.push(e);
                        }
                    }
                }
                Self::from_entries(entries, 0)
            }
        }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Where the queue stands; 0 for an empty one.
    pub fn index(&self) -> usize {
        self.index
    }

    pub fn current(&self) -> Option<&Entry> {
        self.entries.get(self.index)
    }

    /// The file after the current one: the up-next card shows it.
    pub fn next_entry(&self) -> Option<&Entry> {
        self.entries.get(self.index + 1)
    }

    pub fn has_next(&self) -> bool {
        self.index + 1 < self.entries.len()
    }

    /// Whether the Previous button is lit: there is an earlier file, or the current one is far enough in to restart (`VP:549`).
    pub fn prev_enabled(&self, position: Secs) -> bool {
        self.index > 0 || position > rule::PREV_RESTARTS
    }

    /// Stands at row `i`; false (and nothing changes) when there is no such row.
    pub fn go(&mut self, i: usize) -> bool {
        let ok = i < self.entries.len();
        if ok {
            self.index = i;
        }
        ok
    }

    /// "Next" (`VP:425`): the index it moved to, or `None` at the last file.
    pub fn next(&mut self) -> Option<usize> {
        self.has_next().then(|| {
            self.index += 1;
            self.index
        })
    }

    /// "Previous" at playback position `position` (`VP:424`): past three seconds it only restarts the file.
    pub fn prev(&mut self, position: Secs) -> Prev {
        if position > rule::PREV_RESTARTS {
            Prev::Restart
        } else if self.index > 0 {
            self.index -= 1;
            Prev::Moved(self.index)
        } else {
            Prev::Stay
        }
    }

    /// The row the same file has after the folder was listed again (a file added or removed beside it), by path.
    pub fn find(&self, path: &Path) -> Option<usize> {
        self.entries.iter().position(|e| same_path(&e.path, path))
    }
}

/// The seconds the "Up next" card counts down from when a file ends: only if there is a next one and Autoplay is on (`VP:350`).
pub fn up_next_start(has_next: bool, autoplay: bool) -> Option<f32> {
    (has_next && autoplay).then_some(rule::UP_NEXT)
}

/// The countdown after `elapsed` seconds more: `None` when it has run out and the next file starts (`VP:343`).
pub fn up_next_left(left: f32, elapsed: f32) -> Option<f32> {
    let n = left - elapsed;
    (n > 0.0).then_some(n)
}

/// The whole seconds the card shows: 5, 4, ... 1 ("Up next in 5 s", `VP:560`).
pub fn up_next_label(left: f32) -> u32 {
    left.max(0.0).ceil() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own under the system's temp, removed at the end.
    struct Tmp(PathBuf);

    impl Tmp {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir().join(format!("videoview-test-queue-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }

        fn file(&self, name: &str, bytes: usize) -> PathBuf {
            let p = self.0.join(name);
            std::fs::write(&p, vec![0u8; bytes]).unwrap();
            p
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn names(q: &Queue) -> Vec<&str> {
        q.entries().iter().map(|e| e.name.as_str()).collect()
    }

    fn three() -> Queue {
        let row = |n: &str| Entry { name: n.into(), path: PathBuf::from(n), ..Entry::default() };
        Queue::from_entries(vec![row("a.mp4"), row("b.mp4"), row("c.mp4")], 0)
    }

    #[test]
    fn a_folder_lists_its_videos_in_explorers_order() {
        let t = Tmp::new("order");
        for n in ["clip10.mp4", "clip2.mp4", "Clip1.MKV", "a.webm", "notes.txt", "song.mp3"] {
            t.file(n, 1);
        }
        // a folder with a video's name is not a video
        std::fs::create_dir(t.0.join("folder.mp4")).unwrap();
        let q = Queue::open(std::slice::from_ref(&t.0));
        assert_eq!(names(&q), ["a.webm", "Clip1.MKV", "clip2.mp4", "clip10.mp4"]);
        assert_eq!(q.index(), 0);
        assert_eq!(q.current().map(|e| e.name.as_str()), Some("a.webm"));
    }

    #[test]
    fn a_file_opened_alone_brings_its_neighbours_and_stands_on_itself() {
        let t = Tmp::new("one");
        t.file("a.mp4", 3);
        let b = t.file("b.mp4", 5);
        t.file("c.mp4", 7);
        t.file("readme.txt", 1);
        let q = Queue::open(&[b]);
        assert_eq!(names(&q), ["a.mp4", "b.mp4", "c.mp4"]);
        assert_eq!(q.index(), 1);
        let cur = q.current().unwrap();
        assert_eq!((cur.size, cur.name.as_str()), (5, "b.mp4"));
        assert!(cur.modified > 1_700_000_000, "the write time is in seconds since 1970: {}", cur.modified);
    }

    #[test]
    fn the_file_is_found_whatever_the_case_of_the_path() {
        let t = Tmp::new("case");
        t.file("a.mp4", 1);
        t.file("b.mp4", 1);
        let q = Queue::open(&[t.0.join("B.MP4")]);
        assert_eq!(names(&q), ["a.mp4", "b.mp4"]);
        assert_eq!(q.index(), 1);
    }

    #[test]
    fn a_named_file_stays_in_the_queue_whatever_it_is() {
        let t = Tmp::new("named");
        t.file("a.mp4", 1);
        let ts = t.file("b.ts", 1);
        let q = Queue::open(&[ts]);
        assert_eq!(names(&q), ["a.mp4", "b.ts"]);
        assert_eq!(q.index(), 1);
        // a file that is not there is kept too, with nothing known about it
        let gone = t.0.join("gone.mp4");
        let q = Queue::open(std::slice::from_ref(&gone));
        assert_eq!(names(&q), ["a.mp4", "gone.mp4"]);
        assert_eq!((q.index(), q.current().unwrap().size, q.current().unwrap().modified), (1, 0, 0));
    }

    #[test]
    fn several_files_are_the_queue_as_given() {
        let t = Tmp::new("many");
        let z = t.file("z.mp4", 1);
        let a = t.file("a.mp4", 1);
        let sub = t.0.join("sub");
        std::fs::create_dir(&sub).unwrap();
        std::fs::write(sub.join("s2.mp4"), [0]).unwrap();
        std::fs::write(sub.join("s10.mkv"), [0]).unwrap();
        let q = Queue::open(&[z.clone(), a, sub, z]);
        assert_eq!(names(&q), ["z.mp4", "a.mp4", "s2.mp4", "s10.mkv"]);
        assert_eq!(q.index(), 0);
    }

    #[test]
    fn nothing_to_play_is_an_empty_queue() {
        let t = Tmp::new("empty");
        t.file("notes.txt", 1);
        assert!(Queue::open(&[]).is_empty());
        let q = Queue::open(std::slice::from_ref(&t.0));
        assert!(q.is_empty());
        assert_eq!((q.index(), q.current(), q.next_entry(), q.has_next()), (0, None, None, false));
        assert_eq!(Queue::open(&[t.0.join("no-such-folder").join("x")]).len(), 1);
    }

    #[test]
    fn next_stops_at_the_last_file() {
        let mut q = three();
        assert!(q.has_next());
        assert_eq!(q.next_entry().map(|e| e.name.as_str()), Some("b.mp4"));
        assert_eq!(q.next(), Some(1));
        assert_eq!(q.next(), Some(2));
        assert!(!q.has_next());
        assert_eq!(q.next(), None);
        assert_eq!(q.index(), 2);
        assert!(q.next_entry().is_none());
    }

    #[test]
    fn previous_restarts_a_file_that_is_past_three_seconds() {
        let mut q = three();
        q.go(1);
        assert_eq!(q.prev(3.1), Prev::Restart);
        assert_eq!(q.index(), 1);
        // exactly three seconds is still near the start: it goes to the earlier file
        assert_eq!(q.prev(3.0), Prev::Moved(0));
        assert_eq!(q.index(), 0);
        // at the first file near its start nothing happens, but past three seconds it restarts
        assert_eq!(q.prev(1.0), Prev::Stay);
        assert_eq!(q.prev(10.0), Prev::Restart);
        assert_eq!(q.index(), 0);
    }

    #[test]
    fn the_buttons_are_lit_where_they_would_do_something() {
        let mut q = three();
        assert!(!q.prev_enabled(2.0));
        assert!(q.prev_enabled(4.0));
        q.go(1);
        assert!(q.prev_enabled(0.0));
        assert!(!q.go(3));
        assert_eq!(q.index(), 1);
        assert!(q.go(2));
        assert_eq!(q.find(Path::new("B.MP4")), Some(1));
        assert_eq!(q.find(Path::new("zzz.mp4")), None);
    }

    #[test]
    fn an_index_past_the_end_is_kept_inside() {
        let row = |n: &str| Entry { name: n.into(), ..Entry::default() };
        assert_eq!(Queue::from_entries(vec![row("a"), row("b")], 9).index(), 1);
        assert_eq!(Queue::from_entries(Vec::new(), 4).index(), 0);
    }

    #[test]
    fn the_up_next_countdown() {
        // it starts only with a next file and Autoplay on
        assert_eq!(up_next_start(true, true), Some(5.0));
        assert_eq!(up_next_start(true, false), None);
        assert_eq!(up_next_start(false, true), None);
        assert_eq!(up_next_left(5.0, 1.5), Some(3.5));
        assert_eq!(up_next_left(0.25, 0.25), None);
        assert_eq!(up_next_left(0.25, 1.0), None);
        // the card shows whole seconds, rounded up
        assert_eq!(up_next_label(5.0), 5);
        assert_eq!(up_next_label(4.01), 5);
        assert_eq!(up_next_label(0.2), 1);
        assert_eq!(up_next_label(0.0), 0);
    }
}
