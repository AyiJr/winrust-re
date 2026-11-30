//! The Recycle Bin, read and changed without Explorer: `$Recycle.Bin\<user SID>` on every local drive holds a `$I<id>` file (what was
//! deleted, from where, when, how big) and the `$R<id>` file or folder itself. Restoring renames the `$R` back, deleting for good
//! removes it, emptying does that to everything. The file manager shows this as a place of its own (`fm`), the desktop's bin icon
//! opens it, and the bar's menu for the bin shells out to the same verbs.
//!
//! Nothing here is the window's: the functions take the bin's folder (`list_in`, `apply`) so the tests run them on a made-up one.
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed},
};

/// What the file manager's bin is called on the command line: Explorer's address and the shell's "known folder" name.
pub const CLSID: &str = "645ff040-5081-101b-9f08-00aa002f954e";

/// Whether `s` (an argument of the command line) is the bin's address: `::{645FF040-...}`, `shell:::{...}`, `shell:RecycleBinFolder`,
/// `/e,::{...}`. The class id is matched by its first four groups, so a mistyped last one still reaches the bin.
#[must_use]
pub fn is_address(s: &str) -> bool {
    let l = s.trim().trim_matches('"').to_lowercase();
    (l.starts_with("::{") || l.starts_with("shell:")) && (l.contains(&CLSID[..28]) || l.trim_end_matches(['\\', '/']).ends_with("recyclebinfolder"))
}

/// The desktop's row of the bin is called by its shell address, which no file can be called.
pub const NAME: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";

/// Whether a path is the desktop's Recycle Bin (its row, or its address).
#[must_use]
pub fn is_bin(p: &Path) -> bool {
    p.file_name().is_some_and(|n| n == NAME)
}

/// Whether the bin holds anything, as the desktop's icon shows it: 0 not asked yet, 1 empty, 2 full. Asked off the UI thread (a big
/// bin is slow to count).
static FULL: AtomicU8 = AtomicU8::new(0);
static ASKING: AtomicBool = AtomicBool::new(false);

/// What the last [`ask_state`] found: 0 not known, 1 empty, 2 full.
#[must_use]
pub fn state() -> u8 {
    FULL.load(Relaxed)
}

/// Asks the shell how many items the bin holds, on a thread of its own (one question at a time), and calls `then` when it has the
/// answer (on that thread: post a message).
pub fn ask_state(then: impl FnOnce() + Send + 'static) {
    if ASKING.swap(true, Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        use windows_sys::Win32::UI::Shell::{SHQUERYRBINFO, SHQueryRecycleBinW};
        let mut q = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, i64Size: 0, i64NumItems: 0 };
        // SAFETY: a plain query into a struct of ours; no root asks for every drive.
        if unsafe { SHQueryRecycleBinW(std::ptr::null(), &mut q) } >= 0 {
            FULL.store(if q.i64NumItems > 0 { 2 } else { 1 }, Relaxed);
        }
        ASKING.store(false, Relaxed);
        then();
    });
}

/// "Empty Recycle Bin" of the desktop's own menu (the bar's menu runs the shell's verb): the shell asks, shows its progress and empties.
pub fn empty_with_ui(owner: *mut std::ffi::c_void) {
    // SAFETY: the shell's own call on our window; no root empties every drive.
    unsafe { windows_sys::Win32::UI::Shell::SHEmptyRecycleBinW(owner, std::ptr::null(), 0) };
}

/// One deleted item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The `$I` file: what the item is known by.
    pub info: PathBuf,
    /// The `$R` file or folder.
    pub data: PathBuf,
    /// Where it was deleted from, with its name.
    pub orig: PathBuf,
    pub size: u64,
    /// FILETIME ticks (UTC).
    pub deleted: u64,
    pub dir: bool,
}

impl Item {
    /// The name it had.
    #[must_use]
    pub fn name(&self) -> String {
        self.orig.file_name().map_or_else(|| self.orig.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned())
    }

    /// The folder it was deleted from.
    #[must_use]
    pub fn from(&self) -> String {
        self.orig.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

/// A `$I` file: u64 version (1 up to Windows 8, 2 since Windows 10), u64 size, u64 FILETIME of the deletion, then the original path:
/// version 1 a fixed 260 chars, version 2 a u32 length (chars with the nul) and the chars.
#[must_use]
pub fn parse_info(b: &[u8]) -> Option<(u64, u64, String)> {
    let u = |o: usize| b.get(o..o + 8).map(|s| u64::from_le_bytes(s.try_into().unwrap_or_default()));
    let (ver, size, time) = (u(0)?, u(8)?, u(16)?);
    let (start, n): (usize, usize) = match ver {
        1 => (24, 260),
        2 => (28, u32::from_le_bytes(b.get(24..28)?.try_into().ok()?) as usize),
        _ => return None,
    };
    let raw = b.get(start..start.checked_add(n.checked_mul(2)?)?)?;
    let chars: Vec<u16> = raw.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|&c| c != 0).collect();
    (!chars.is_empty()).then(|| (size, time, String::from_utf16_lossy(&chars)))
}

/// The SID of the user this runs as: each user's bin is a folder named after it (an elevated window must not show the others').
fn user_sid() -> Option<String> {
    use windows::Win32::{
        Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree},
        Security::{Authorization::ConvertSidToStringSidW, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    // SAFETY: the process's own token, read into a buffer of the size given (a SID is at most 68 bytes); the string Windows allocates
    // is copied out and freed.
    unsafe {
        let mut tok = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok).ok()?;
        let mut buf = [0u64; 64];
        let mut need = 0;
        let ok = GetTokenInformation(tok, TokenUser, Some(buf.as_mut_ptr().cast()), size_of_val(&buf) as u32, &mut need).is_ok();
        let _ = CloseHandle(tok);
        if !ok {
            return None;
        }
        let mut s = windows::core::PWSTR::null();
        ConvertSidToStringSidW((*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut s).ok()?;
        let out = s.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(s.0.cast())));
        out
    }
}

/// Fixed and removable drives: those have a bin (network and optical drives have none).
fn drives() -> Vec<String> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    // SAFETY: plain queries with NUL-terminated names.
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8).filter(|i| mask & (1 << i) != 0).map(|i| format!("{}:\\", (b'A' + i) as char)).filter(|d| matches!(unsafe { GetDriveTypeW(crate::w(d).as_ptr()) }, 2 | 3)).collect()
}

/// Everything in the user's bin, on every drive.
#[must_use]
pub fn list() -> Vec<Item> {
    let Some(sid) = user_sid() else { return Vec::new() };
    drives().into_iter().flat_map(|root| list_in(&PathBuf::from(format!(r"{root}$Recycle.Bin\{sid}")))).collect()
}

/// The items of one bin folder (`$Recycle.Bin\<SID>` of a drive).
#[must_use]
pub fn list_in(dir: &Path) -> Vec<Item> {
    let Ok(rd) = fs::read_dir(dir) else { return Vec::new() };
    rd.flatten().filter_map(|e| item_at(&e.path())).collect()
}

/// The item whose `$I` file is `info` (None: not a `$I` file, one left without its `$R`, or one that cannot be read).
#[must_use]
pub fn item_at(info: &Path) -> Option<Item> {
    let rest = info.file_name()?.to_str()?.strip_prefix("$I")?;
    let data = info.with_file_name(format!("$R{rest}"));
    let m = fs::symlink_metadata(&data).ok()?;
    let (size, deleted, orig) = fs::read(info).ok().as_deref().and_then(parse_info)?;
    Some(Item { info: info.to_path_buf(), data, orig: orig.into(), size, deleted, dir: m.is_dir() })
}

/// Where a restored item goes: its old place, or "name (2).ext", "name (3).ext"... when something is there now.
#[must_use]
pub fn free_name(p: &Path, taken: impl Fn(&Path) -> bool) -> PathBuf {
    if !taken(p) {
        return p.to_path_buf();
    }
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..).map(|n| p.with_file_name(format!("{stem} ({n}){ext}"))).find(|c| !taken(c)).unwrap_or_else(|| p.to_path_buf())
}

/// Puts an item back where it was deleted from (the `$R` file is on the same drive: a rename).
///
/// # Errors
/// What the rename or the creation of the old folder said.
pub fn restore(it: &Item) -> io::Result<PathBuf> {
    let to = free_name(&it.orig, |p| fs::symlink_metadata(p).is_ok());
    if let Some(d) = to.parent() {
        fs::create_dir_all(d)?;
    }
    fs::rename(&it.data, &to)?;
    let _ = fs::remove_file(&it.info);
    Ok(to)
}

/// Deletes an item for good.
///
/// # Errors
/// What removing the `$R` file or folder said; the `$I` stays then, so the item is still in the list.
pub fn purge(it: &Item) -> io::Result<()> {
    remove_all(&it.data)?;
    let _ = fs::remove_file(&it.info);
    Ok(())
}

/// Removes a file or a folder tree, read-only files too. Links and junctions are removed, never followed.
fn remove_all(p: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(p)?;
    if m.permissions().readonly() {
        let mut pm = m.permissions();
        #[allow(clippy::permissions_set_readonly_false)] // Windows only: this clears the read-only attribute, nothing more
        pm.set_readonly(false);
        let _ = fs::set_permissions(p, pm);
    }
    if m.is_dir() && !m.file_type().is_symlink() {
        for e in fs::read_dir(p)? {
            remove_all(&e?.path())?;
        }
        fs::remove_dir(p)
    } else if m.is_dir() {
        fs::remove_dir(p)
    } else {
        fs::remove_file(p)
    }
}

/// What a batch does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BinOp {
    #[default]
    Restore,
    /// Some items removed for good.
    Purge,
    /// Everything removed for good.
    Empty,
}

/// How a batch went: what the toast says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BinDone {
    pub op: BinOp,
    /// Items restored or removed.
    pub done: usize,
    /// Their size (what emptying frees).
    pub bytes: u64,
    /// The name of the first one that was done.
    pub first: String,
    /// (name, why) of the ones that were not.
    pub failed: Vec<(String, String)>,
}

/// Does `op` to `items` one by one. An item that is gone already (another window, Explorer) counts as neither done nor failed.
#[must_use]
pub fn apply(op: BinOp, items: &[Item]) -> BinDone {
    let mut r = BinDone { op, ..BinDone::default() };
    for it in items {
        let res = match op {
            BinOp::Restore => restore(it).map(|_| ()),
            BinOp::Purge | BinOp::Empty => purge(it),
        };
        match res {
            Ok(()) => {
                if r.done == 0 {
                    r.first = it.name();
                }
                r.done += 1;
                r.bytes += it.size;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => r.failed.push((it.name(), e.to_string())),
        }
    }
    r
}

/// [`apply`] to the items called `ids` (their `$I` files), or to the whole bin for [`BinOp::Empty`]. Runs on a worker.
#[must_use]
pub fn run(op: BinOp, ids: &[PathBuf]) -> BinDone {
    let items: Vec<Item> = if op == BinOp::Empty { list() } else { ids.iter().filter_map(|i| item_at(i)).collect() };
    apply(op, &items)
}

/// The search of the bin: every word of `q` somewhere in the item's original path, case ignored.
#[must_use]
pub fn matches(it: &Item, q: &str) -> bool {
    let p = it.orig.to_string_lossy().to_lowercase();
    q.split_whitespace().all(|w| p.contains(&w.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A version 2 `$I` file.
    fn v2(path: &str, size: u64, time: u64) -> Vec<u8> {
        let w: Vec<u16> = path.encode_utf16().chain([0]).collect();
        let mut b = Vec::new();
        for n in [2u64, size, time] {
            b.extend(n.to_le_bytes());
        }
        b.extend((w.len() as u32).to_le_bytes());
        b.extend(w.iter().flat_map(|c| c.to_le_bytes()));
        b
    }

    /// A bin folder in the temp folder with `$I` and `$R` pairs: (id, original path, bytes, is a folder).
    fn bin(tag: &str, items: &[(&str, &str, u64, bool)]) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wr-bin-test-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        for (id, orig, size, dir) in items {
            fs::write(d.join(format!("$I{id}")), v2(orig, *size, 132_000_000_000_000_000)).unwrap();
            if *dir {
                fs::create_dir_all(d.join(format!("$R{id}")).join("inner")).unwrap();
                fs::write(d.join(format!("$R{id}")).join("inner").join("x.txt"), b"x").unwrap();
            } else {
                fs::write(d.join(format!("$R{id}")), vec![b'a'; *size as usize]).unwrap();
            }
        }
        d
    }

    #[test]
    fn reads_info_files() {
        let (size, time, path) = parse_info(&v2(r"C:\a\b.txt", 1234, 99)).unwrap();
        assert_eq!((size, time, path.as_str()), (1234, 99, r"C:\a\b.txt"));
        // version 1: a fixed 260 characters
        let mut v1 = Vec::new();
        for n in [1u64, 7, 8] {
            v1.extend(n.to_le_bytes());
        }
        let mut chars: Vec<u16> = r"D:\old.txt".encode_utf16().collect();
        chars.resize(260, 0);
        v1.extend(chars.iter().flat_map(|c| c.to_le_bytes()));
        assert_eq!(parse_info(&v1), Some((7, 8, r"D:\old.txt".to_string())));
        assert!(parse_info(&v2("", 1, 1)).is_none(), "no path");
        assert!(parse_info(&v2(r"C:\a", 1, 1)[..30]).is_none(), "cut short");
        assert!(parse_info(&[3u8; 40]).is_none(), "unknown version");
        let mut huge = v2(r"C:\a", 1, 1);
        huge[24..28].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse_info(&huge).is_none(), "a length past the end of the file");
    }

    #[test]
    fn the_desktops_row_is_told_by_its_name_alone_or_after_a_folder() {
        assert!(is_bin(Path::new(NAME)));
        assert!(is_bin(Path::new(&format!(r"C:\Users\x\Desktop\{NAME}"))));
        assert!(!is_bin(Path::new(r"C:\Users\x\Desktop\Recycle Bin.lnk")));
        assert!(!is_bin(Path::new("")));
    }

    #[test]
    fn the_address_of_the_bin_is_known_in_every_form() {
        for a in ["::{645FF040-5081-101B-9F08-00AA002F954E}", "shell:::{645ff040-5081-101b-9f08-00aa002f954e}", "shell:RecycleBinFolder", "shell:recyclebinfolder\\", "::{645FF040-5081-101B-9F08-00AA002E3085}", "\"::{645FF040-5081-101B-9F08-00AA002F954E}\""] {
            assert!(is_address(a), "{a}");
        }
        for a in ["::{20D04FE0-3AEA-1069-A2D8-08002B30309D}", "shell:Downloads", r"C:\Recycle", "shell:Personal", r"C:\x\RecycleBinFolder", r"D:\::{645FF040-5081-101B-9F08-00AA002F954E}"] {
            assert!(!is_address(a), "{a}");
        }
    }

    #[test]
    fn lists_a_bin_folder_and_skips_what_is_left_without_its_file() {
        let d = bin("list", &[("AAA.txt", r"C:\Users\x\Desktop\a.txt", 5, false), ("BBB", r"C:\Users\x\Docs\folder", 7, true)]);
        fs::write(d.join("$IORPHAN.txt"), v2(r"C:\gone.txt", 1, 1)).unwrap(); // no $RORPHAN.txt
        fs::write(d.join("desktop.ini"), b"[x]").unwrap();
        let mut v = list_in(&d);
        v.sort_by(|a, b| a.info.cmp(&b.info));
        let _ = fs::remove_dir_all(&d);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].name().as_str(), v[0].from().as_str(), v[0].size, v[0].dir), ("a.txt", r"C:\Users\x\Desktop", 5, false));
        assert_eq!((v[1].name().as_str(), v[1].dir), ("folder", true));
        assert!(list_in(Path::new(r"C:\no\such\bin")).is_empty());
    }

    #[test]
    fn restore_picks_a_free_name() {
        let taken = |s: &[&str]| { let v: Vec<PathBuf> = s.iter().map(PathBuf::from).collect(); move |p: &Path| v.iter().any(|t| t == p) };
        assert_eq!(free_name(Path::new(r"C:\a\b.txt"), taken(&[])), PathBuf::from(r"C:\a\b.txt"));
        assert_eq!(free_name(Path::new(r"C:\a\b.txt"), taken(&[r"C:\a\b.txt"])), PathBuf::from(r"C:\a\b (2).txt"));
        assert_eq!(free_name(Path::new(r"C:\a\b.txt"), taken(&[r"C:\a\b.txt", r"C:\a\b (2).txt"])), PathBuf::from(r"C:\a\b (3).txt"));
        assert_eq!(free_name(Path::new(r"C:\a\dir"), taken(&[r"C:\a\dir"])), PathBuf::from(r"C:\a\dir (2)"));
    }

    #[test]
    fn restoring_puts_the_item_back_makes_the_old_folder_and_never_overwrites() {
        let out = std::env::temp_dir().join(format!("wr-bin-test-{}-out", std::process::id()));
        let _ = fs::remove_dir_all(&out);
        let (a, b) = (out.join("deep").join("a.txt"), out.join("deep").join("fold"));
        let d = bin("restore", &[("AAA.txt", a.to_str().unwrap(), 5, false), ("BBB", b.to_str().unwrap(), 7, true)]);
        let items = list_in(&d);
        let r = apply(BinOp::Restore, &items);
        assert_eq!((r.done, r.failed.len()), (2, 0), "{r:?}");
        assert_eq!(fs::read(&a).unwrap(), b"aaaaa", "the folder was made again");
        assert!(b.join("inner").join("x.txt").exists());
        assert!(list_in(&d).is_empty(), "the pair of files is gone from the bin");
        // a second item with the same place does not overwrite the first
        let d2 = bin("restore2", &[("CCC.txt", a.to_str().unwrap(), 3, false)]);
        let r = apply(BinOp::Restore, &list_in(&d2));
        assert_eq!(r.done, 1);
        assert_eq!(fs::read(out.join("deep").join("a (2).txt")).unwrap(), b"aaa");
        assert_eq!(fs::read(&a).unwrap(), b"aaaaa");
        // one that is gone already is no failure and no restore
        assert_eq!(apply(BinOp::Restore, &items), BinDone { op: BinOp::Restore, ..BinDone::default() });
        let _ = fs::remove_dir_all(&out);
        let _ = fs::remove_dir_all(&d);
        let _ = fs::remove_dir_all(&d2);
    }

    #[test]
    fn deleting_for_good_removes_files_and_trees_read_only_ones_too_and_counts_the_bytes() {
        let d = bin("purge", &[("AAA.txt", r"C:\x\a.txt", 5, false), ("BBB", r"C:\x\fold", 7, true), ("CCC.txt", r"C:\x\ro.txt", 3, false)]);
        let mut perm = fs::metadata(d.join("$RCCC.txt")).unwrap().permissions();
        perm.set_readonly(true);
        fs::set_permissions(d.join("$RCCC.txt"), perm).unwrap();
        let items = list_in(&d);
        assert_eq!(items.len(), 3);
        let r = apply(BinOp::Purge, &items);
        assert_eq!((r.done, r.bytes, r.failed.len()), (3, 15, 0), "{r:?}");
        assert!(r.first.ends_with(".txt") || r.first == "fold");
        let left: Vec<String> = fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(left.is_empty(), "{left:?}");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_search_wants_every_word_somewhere_in_the_original_path() {
        let it = Item { info: PathBuf::new(), data: PathBuf::new(), orig: PathBuf::from(r"C:\Users\x\Desktop\frame_001.png"), size: 0, deleted: 0, dir: false };
        assert!(matches(&it, ""));
        assert!(matches(&it, "FRAME desktop"));
        assert!(matches(&it, "  desktop  "));
        assert!(!matches(&it, "frame jpg"));
    }

    /// Only lists: the real bin of whoever runs this is read and never changed (`cargo test -- --ignored`).
    #[test]
    #[ignore = "reads the real Recycle Bin of this machine"]
    fn the_real_bin_lists() {
        let v = list();
        println!("{} items in the real Recycle Bin", v.len());
        assert!(v.iter().all(|i| i.info.file_name().is_some_and(|n| n.to_string_lossy().starts_with("$I")) && !i.orig.as_os_str().is_empty()));
    }
}
