// Listing a folder with FindFirstFileExW: name, attributes, size and last write time of every entry in one pass. std's `read_dir`
// asks for the short (8.3) name of each entry too and reads the directory in small blocks; this asks for the basic information only
// (FindExInfoBasic) and lets the file system hand over big blocks (FIND_FIRST_EX_LARGE_FETCH), which is what makes a folder of
// thousands of entries (System32) list faster, most of all on a network share where every block is a round trip.
use std::{io, path::Path};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FIND_FIRST_EX_LARGE_FETCH, FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW, WIN32_FIND_DATAW},
};

/// What one entry of a folder tells without being opened.
pub struct Item {
    pub name: String,
    /// FILE_ATTRIBUTE_* bits.
    pub attrs: u32,
    /// Bytes (0 for a folder).
    pub size: u64,
    /// The last write time, FILETIME ticks.
    pub write: u64,
    /// The reparse tag when the entry is a reparse point, else 0.
    reparse: u32,
}

impl Item {
    /// A folder as `std::fs::FileType::is_dir` sees it: not a link. A symbolic link or a junction to a folder is not "a folder" here
    /// (std's rule, which the listing has always followed; the entry is opened through the shell, which resolves it).
    #[must_use]
    pub fn is_dir(&self) -> bool {
        self.attrs & FILE_ATTRIBUTE_DIRECTORY != 0 && !(self.attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 && self.reparse & 0x2000_0000 != 0)
    }

    pub fn hidden(&self) -> bool {
        self.attrs & 2 != 0 // FILE_ATTRIBUTE_HIDDEN
    }
}

fn item(d: &WIN32_FIND_DATAW) -> Item {
    let len = d.cFileName.iter().position(|&c| c == 0).unwrap_or(d.cFileName.len());
    let attrs = d.dwFileAttributes;
    Item {
        name: String::from_utf16_lossy(&d.cFileName[..len]),
        attrs,
        size: u64::from(d.nFileSizeHigh) << 32 | u64::from(d.nFileSizeLow),
        write: u64::from(d.ftLastWriteTime.dwHighDateTime) << 32 | u64::from(d.ftLastWriteTime.dwLowDateTime),
        // dwReserved0 holds the reparse tag only for a reparse point
        reparse: if attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 { d.dwReserved0 } else { 0 },
    }
}

/// Calls `each` with every entry of the folder `dir` (not "." and "..") in the order the file system gives them. Err when the folder
/// cannot be opened (it is not there, is not a folder, access denied); an error while reading on ends the listing quietly, as
/// `read_dir(..).flatten()` did, so what was read is kept.
pub fn list_dir(dir: &Path, mut each: impl FnMut(Item)) -> io::Result<()> {
    let pattern = crate::longpath::wide(&dir.join("*"));
    // SAFETY: a NUL-terminated pattern and a zeroed find-data block the call fills; the handle is closed below.
    unsafe {
        let mut data: WIN32_FIND_DATAW = std::mem::zeroed();
        let h = FindFirstFileExW(pattern.as_ptr(), FindExInfoBasic, (&raw mut data).cast(), FindExSearchNameMatch, std::ptr::null(), FIND_FIRST_EX_LARGE_FETCH);
        if h == INVALID_HANDLE_VALUE {
            let e = io::Error::last_os_error();
            // a folder with nothing in it (not even "." and "..": the root of some devices) is an empty list, not a failure
            return if e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32) { Ok(()) } else { Err(e) };
        }
        loop {
            let dot = |n: &[u16]| n.first() == Some(&u16::from(b'.')) && (n.get(1) == Some(&0) || (n.get(1) == Some(&u16::from(b'.')) && n.get(2) == Some(&0)));
            if !dot(&data.cFileName) {
                each(item(&data));
            }
            if FindNextFileW(h, &mut data) == 0 {
                break;
            }
        }
        FindClose(h);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::windows::fs::MetadataExt, path::PathBuf};

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rx-listing-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn all(dir: &Path) -> Vec<Item> {
        let mut v = vec![];
        list_dir(dir, |i| v.push(i)).unwrap();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }

    #[test]
    fn it_lists_names_sizes_times_and_attributes_like_read_dir() {
        let d = tmp("same");
        fs::write(d.join("a.txt"), "hello").unwrap();
        fs::write(d.join("ünï-日本.bin"), vec![1u8; 70_000]).unwrap();
        fs::write(d.join(".hidden"), "x").unwrap();
        fs::create_dir(d.join("sub")).unwrap();
        fs::write(d.join("sub").join("inner"), "y").unwrap();
        // hide one for real
        let wide = crate::longpath::wide(&d.join(".hidden"));
        // SAFETY: a NUL-terminated path of a file this test made.
        assert!(unsafe { windows_sys::Win32::Storage::FileSystem::SetFileAttributesW(wide.as_ptr(), 2) } != 0);
        let items = all(&d);
        let mut old: Vec<_> = fs::read_dir(&d).unwrap().flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), e.metadata().unwrap())).collect();
        old.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(items.len(), 4, "no . or ..");
        assert_eq!(items.len(), old.len());
        for (i, (name, m)) in items.iter().zip(&old) {
            assert_eq!(&i.name, name);
            assert_eq!(i.attrs, m.file_attributes(), "{name}");
            assert_eq!(i.size, m.len(), "{name}");
            assert_eq!(i.write, m.last_write_time(), "{name}");
            assert_eq!(i.is_dir(), m.is_dir(), "{name}");
        }
        assert!(items.iter().any(|i| i.name == ".hidden" && i.hidden()));
        assert!(items.iter().any(|i| i.name == "sub" && i.is_dir() && i.size == 0));
        assert!(items.iter().any(|i| i.name == "ünï-日本.bin" && !i.is_dir() && i.size == 70_000));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_junction_to_a_folder_is_not_a_folder_to_the_listing_as_before() {
        let d = tmp("junction");
        fs::create_dir(d.join("target")).unwrap();
        // a junction needs no rights (a symbolic link does); mklink is a cmd built-in
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(d.join("link")).arg(d.join("target")).status().is_ok_and(|s| s.success());
        if made {
            let items = all(&d);
            let link = items.iter().find(|i| i.name == "link").unwrap();
            let old = fs::read_dir(&d).unwrap().flatten().find(|e| e.file_name() == "link").unwrap().metadata().unwrap();
            assert_eq!(link.is_dir(), old.is_dir());
            assert_eq!(link.attrs, old.file_attributes());
            assert!(items.iter().any(|i| i.name == "target" && i.is_dir()));
            let _ = fs::remove_dir(d.join("link")); // the junction only, not its target
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn an_empty_folder_a_missing_one_and_a_file_are_told_apart() {
        let d = tmp("errors");
        assert!(all(&d).is_empty());
        assert!(list_dir(&d.join("nothing"), |_| {}).is_err());
        fs::write(d.join("f"), "x").unwrap();
        assert!(list_dir(&d.join("f"), |_| {}).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_folder_deeper_than_max_path_is_listed() {
        let d = tmp("deep");
        let mut deep = d.clone();
        for _ in 0..5 {
            deep.push("a-folder-name-that-is-rather-long-so-that-five-of-them-pass-the-limit");
        }
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("here.txt"), "x").unwrap();
        assert!(deep.as_os_str().len() > 300);
        let items = all(&deep);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "here.txt");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn many_names_in_one_folder_all_arrive() {
        let d = tmp("many");
        for n in 0..1500 {
            fs::write(d.join(format!("file {n}.txt")), "").unwrap();
        }
        assert_eq!(all(&d).len(), 1500);
        let _ = fs::remove_dir_all(&d);
    }

    /// `cargo test --release -p rust-explorer -- --ignored --nocapture listing_bench`: this against read_dir + metadata on System32.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn listing_bench_system32() {
        use std::time::Instant;
        let dir = Path::new(r"C:\Windows\System32");
        let old = || {
            let mut rows = Vec::new();
            for e in fs::read_dir(dir).unwrap().flatten() {
                let m = e.metadata().ok();
                rows.push(crate::row(e.file_name().to_string_lossy().into_owned(), m.as_ref()));
            }
            rows
        };
        let new = || {
            let mut rows = Vec::new();
            list_dir(dir, |i| rows.push(crate::row_of(i))).unwrap();
            rows
        };
        let n = old().len();
        assert_eq!(n, new().len());
        // warm both (the first read of a cold folder is the disk's), then alternate so neither gets the better cache
        let (mut a, mut b) = (vec![], vec![]);
        for _ in 0..3 {
            old();
            new();
        }
        for _ in 0..25 {
            let t = Instant::now();
            std::hint::black_box(old());
            a.push(t.elapsed().as_secs_f64() * 1000.0);
            let t = Instant::now();
            std::hint::black_box(new());
            b.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        let stat = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            (v[0], v[v.len() / 2])
        };
        let (a, b) = (stat(&mut a), stat(&mut b));
        println!("System32: {n} entries; read_dir+metadata min {:.2} ms median {:.2} ms; FindFirstFileExW large fetch min {:.2} ms median {:.2} ms", a.0, a.1, b.0, b.1);
    }
}
