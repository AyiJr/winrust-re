//! A folder's rows, for the file manager and the desktop alike: the listing, the order (names in natural order, folders
//! first, the date groups), the texts of the columns, and the sizes of folders a worker fills in.

use super::*;

pub(crate) static GEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0); // bumped on every new listing; stale workers' answers are dropped

#[derive(Clone)]
pub(crate) struct Row { pub(crate) name: String, pub(crate) dir: bool, pub(crate) size: u64, pub(crate) time: u64, pub(crate) icon: i32, pub(crate) hdr: bool } // time: FILETIME ticks

pub(crate) static SORT_COL: AtomicUsize = AtomicUsize::new(0); // 0 name, 1 size, 2 modified
pub(crate) static SORT_ASC: AtomicBool = AtomicBool::new(true);
pub(crate) static SHOW_HIDDEN: AtomicBool = AtomicBool::new(false); // Ctrl+H
pub(crate) const WM_DIRSIZE: u32 = WM_APP + 7; // folder-size worker -> UI: wp = Box<(era, folder name, bytes)> (#147)

pub(crate) fn row(name: String, m: Option<&fs::Metadata>) -> Row {
    Row { name, dir: m.is_some_and(|m| m.is_dir()), size: m.map_or(0, |m| m.len()), time: m.map_or(0, |m| m.last_write_time()), icon: -1, hdr: false }
}

/// The row of an entry [`listing::list_dir`] found.
pub(crate) fn row_of(i: listing::Item) -> Row {
    Row { dir: i.is_dir(), size: i.size, time: i.write, name: i.name, icon: -1, hdr: false }
}

/// Folders first (unless "Folders first" is off in the folder's menu, #162); inside each group by the column (0 name, 1 size, 2 modified), ties by name.
pub(crate) fn sort_rows(rows: &mut [Row], col: usize, asc: bool) {
    let group = group_on();
    if group { bucket_refresh(); }
    sort_rows_with(rows, col, asc, !desk() && mixed_marker().exists(), group);
}

/// [`sort_rows`] with its three settings given (the date headings need `bucket_refresh` or `bucket_set` first).
pub(crate) fn sort_rows_with(rows: &mut [Row], col: usize, asc: bool, mixed: bool, group: bool) {
    // names compare in natural order (file2 before file10, as Explorer does) on the slice of the name: no allocation per comparison
    fn key(r: &Row) -> &str { r.name.rsplit('\\').next().unwrap_or("") }
    // the Type column's text is made once per row, not on every comparison
    let types: Vec<String> = if col == 2 { rows.iter().map(|r| type_text(&r.name, r.dir)).collect() } else { Vec::new() };
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by(|&i, &j| {
        let (a, b) = (&rows[i], &rows[j]);
        let o = match col { 1 => a.time.cmp(&b.time), 2 => types[i].cmp(&types[j]), 3 => a.size.cmp(&b.size), _ => natural::natural_cmp(key(a), key(b)) };
        let dirs = if mixed { std::cmp::Ordering::Equal } else { (!a.dir).cmp(&!b.dir) };
        dirs.then(if asc { o } else { o.reverse() }).then_with(|| natural::natural_cmp(key(a), key(b)))
    });
    // the rows move to their places without a clone (a blank row stands in for a moment)
    let blank = || Row { name: String::new(), dir: false, size: 0, time: 0, icon: -1, hdr: false };
    let moved: Vec<Row> = order.into_iter().map(|i| std::mem::replace(&mut rows[i], blank())).collect();
    for (slot, r) in rows.iter_mut().zip(moved) { *slot = r; }
    // grouped by date: the groups are contiguous (the stable sort keeps the order above inside each one)
    if group { rows.sort_by_cached_key(|r| bucket(r.time)); }
}

// ---------- grouping by date ("Group by date" in the folder's menu): Today, Yesterday, Earlier this week, ... ----------

pub(crate) const DAY: i64 = 864_000_000_000; // FILETIME ticks per day
/// The date headings of "Group by date", in bucket order: shown above the rows of each group.
pub(crate) fn bucket_name(i: usize) -> &'static str {
    [
        t!("Сегодня", "Today", ja: "今日", pt: "Hoje", zh: "今天"),
        t!("Вчера", "Yesterday", ja: "昨日", pt: "Ontem", zh: "昨天"),
        t!("Ранее на этой неделе", "Earlier this week", ja: "今週", pt: "No início desta semana", zh: "本周早些时候"),
        t!("На прошлой неделе", "Last week", ja: "先週", pt: "Semana passada", zh: "上周"),
        t!("Ранее в этом месяце", "Earlier this month", ja: "今月", pt: "No início deste mês", zh: "本月早些时候"),
        t!("В прошлом месяце", "Last month", ja: "先月", pt: "Mês passado", zh: "上个月"),
        t!("Ранее в этом году", "Earlier this year", ja: "今年", pt: "No início deste ano", zh: "今年早些时候"),
        t!("Давно", "A long time ago", ja: "ずっと前", pt: "Há muito tempo", zh: "很久以前"),
    ][i]
}

thread_local! {
    pub(crate) static BCTX: std::cell::Cell<(i64, i64)> = const { std::cell::Cell::new((0, 0)) }; // (today's local day number, local - UTC in ticks)
}

pub(crate) fn mixed_marker() -> PathBuf { PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join("rust-explorer").join("folders-mixed") }
pub(crate) fn group_marker() -> PathBuf { PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join(r"rust-explorer\group-by-date") }
pub(crate) static THUMBS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false); // thumbnail view: no headings
// tests list folders as they are: the "Group by date" of whoever runs them would add headings and reorder the rows
pub(crate) fn group_on() -> bool { !cfg!(test) && !desk() && !THUMBS.load(Relaxed) && group_marker().exists() }

/// Sets "now" (FILETIME ticks, UTC) and the local offset by hand: the file manager's renders and tests put the clock where the design has it.
pub(crate) fn bucket_set(now: i64, off: i64) {
    BCTX.set(((now + off) / DAY, off));
}

/// Takes "now" and the time zone offset once, so bucket() is plain arithmetic while a folder is sorted and painted.
pub(crate) fn bucket_refresh() {
    use windows_sys::Win32::{Foundation::FILETIME, Storage::FileSystem::FileTimeToLocalFileTime};
    let now = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() / 100) as i64) + 116_444_736_000_000_000;
    let (utc, mut local) = (FILETIME { dwLowDateTime: now as u32, dwHighDateTime: (now >> 32) as u32 }, FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 });
    let off = if unsafe { FileTimeToLocalFileTime(&utc, &mut local) } != 0 { ((local.dwHighDateTime as i64) << 32 | local.dwLowDateTime as i64) - now } else { 0 };
    BCTX.set(((now + off) / DAY, off));
}

/// Index into BUCKETS of a FILETIME (UTC ticks).
pub(crate) fn bucket(time: u64) -> i32 {
    let (today, off) = BCTX.get();
    match today - (time as i64 + off) / DAY {
        i64::MIN..=0 => 0,
        1 => 1,
        2..=6 => 2,
        7..=13 => 3,
        14..=29 => 4,
        30..=59 => 5,
        60..=364 => 6,
        _ => 7,
    }
}

/// A heading row ("Today", ...) before the first row of each date group. Its name starts with '?', which no file can have.
pub(crate) fn add_headers(rows: &mut Vec<Row>) {
    if !group_on() { return; }
    bucket_refresh();
    add_headers_with(rows, true);
}

/// [`add_headers`] when the clock was set already (`bucket_refresh` / `bucket_set`).
pub(crate) fn add_headers_with(rows: &mut Vec<Row>, group: bool) {
    if !group { return; }
    let mut out = Vec::with_capacity(rows.len() + 8);
    let mut last = -1;
    for r in rows.drain(..) {
        let b = bucket(r.time);
        if b != last {
            last = b;
            out.push(Row { name: format!("?{}", bucket_name(b as usize)), dir: false, size: 0, time: 0, icon: -1, hdr: true });
        }
        out.push(r);
    }
    *rows = out;
}

/// Explorer's "Type" column in short form: "File folder", "TXT file", "File".
pub(crate) fn type_text(name: &str, dir: bool) -> String {
    if dir { return t!("Папка с файлами", "File folder", ja: "ファイル フォルダー", pt: "Pasta de arquivos", zh: "文件夹").into(); }
    let file = name.rsplit('\\').next().unwrap_or(name);
    match file.rsplit_once('.') { Some((stem, e)) if !stem.is_empty() && !e.is_empty() => tf!("Файл {}", "{} file", ja: "{} ファイル", pt: "Arquivo {}", zh: "{} 文件", e.to_uppercase()), _ => t!("Файл", "File", ja: "ファイル", pt: "Arquivo", zh: "文件").into() }
}

/// Explorer shows file sizes in KB; the bigger ones read better in MB / GB.
pub(crate) fn size_text(b: u64) -> String {
    const MB: u64 = 1 << 20;
    if b < MB { format!("{} KB", b.div_ceil(1024)) } else if b < 1 << 30 { format!("{:.1} MB", b as f64 / MB as f64) } else { format!("{:.2} GB", b as f64 / (1u64 << 30) as f64) }
}

pub(crate) fn date_text(ft: u64) -> String {
    use windows_sys::Win32::{Foundation::{FILETIME, SYSTEMTIME}, System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime}};
    if ft == 0 { return String::new(); }
    unsafe {
        let f = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
        let (mut u, mut l): (SYSTEMTIME, SYSTEMTIME) = (std::mem::zeroed(), std::mem::zeroed());
        if FileTimeToSystemTime(&f, &mut u) == 0 || SystemTimeToTzSpecificLocalTime(ptr::null(), &u, &mut l) == 0 { return String::new(); }
        format!("{:04}-{:02}-{:02} {:02}:{:02}", l.wYear, l.wMonth, l.wDay, l.wHour, l.wMinute)
    }
}

pub(crate) fn label(dir: &Path) -> String {
    dir.file_name().map_or_else(|| dir.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned())
}

/// Rows of `dir`, folders first. Desktop mode merges the public desktop (absolute names) and hides hidden files.
/// None = `dir` itself is unreadable.
pub(crate) fn rows_of(dir: &Path) -> Option<Vec<Row>> {
    if !desk() && let Some((arc, inner)) = zipx::split_zip(dir) { // inside a .zip: its entries are the rows
        let mut rows: Vec<Row> = zipx::list_dir(&arc, &inner).ok()?.into_iter().map(|i| Row { name: i.name, dir: i.dir, size: i.size, time: zipx::dos_to_filetime(i.time), icon: -1, hdr: false }).collect();
        sort_rows(&mut rows, SORT_COL.load(Relaxed), SORT_ASC.load(Relaxed));
        add_headers(&mut rows);
        return Some(rows);
    }
    let mut dirs = vec![dir.to_path_buf()];
    if desk() { dirs.extend(desktop::desktop_dirs().into_iter().skip(1)); }
    let mut rows = vec![];
    for (n, d) in dirs.iter().enumerate() {
        let hide = desk() || !SHOW_HIDDEN.load(Relaxed);
        // one pass over the folder gives names, attributes, sizes and times (listing.rs)
        let listed = listing::list_dir(d, |it| {
            if hide && it.hidden() { return; }
            let mut r = row_of(it);
            if n != 0 { r.name = d.join(&r.name).to_string_lossy().into_owned(); } // the public desktop's items carry their whole path
            rows.push(r);
        });
        if listed.is_err() && n == 0 { return None; }
    }
    sort_rows(&mut rows, SORT_COL.load(Relaxed), SORT_ASC.load(Relaxed));
    add_headers(&mut rows);
    if desk() { bin_first(&mut rows); }
    Some(rows)
}

/// The desktop shows the Recycle Bin as Explorer's does, first, whatever the order: a row called by its shell address.
pub(crate) fn bin_first(rows: &mut Vec<Row>) {
    rows.insert(0, Row { name: recycle::NAME.into(), dir: false, size: 0, time: 0, icon: -1, hdr: false });
}

/// Bytes under `p`, not following junctions or symlinks (they point elsewhere, often back up the tree); stops when `stale`.
pub(crate) fn tree_size(p: &std::path::Path, stale: &dyn Fn() -> bool) -> u64 {
    const REPARSE: u32 = 0x400; // FILE_ATTRIBUTE_REPARSE_POINT
    let Ok(rd) = fs::read_dir(p) else { return 0 };
    let mut n = 0;
    for e in rd.flatten() {
        if stale() { return n; }
        let Ok(m) = e.metadata() else { continue };
        if m.file_attributes() & REPARSE != 0 { continue; }
        n += if m.is_dir() { tree_size(&e.path(), stale) } else { m.len() };
    }
    n
}

/// Fills the Size column of the folders in `dir` in the background, one folder at a time; a new listing stops it.
/// shortcut: walks with read_dir (no MFT, no cache); a drive root or a spinning disk is skipped, because walking trees there is the whole
/// disk seeking. One worker for all listings (a walk of an old listing ends at its next step, then the new one's names are taken).
pub(crate) fn folder_sizes(h: HWND, dir: PathBuf, names: Vec<String>) {
    type Job = (u32, usize, PathBuf, Vec<String>);
    static WORKER: std::sync::OnceLock<std::sync::mpsc::Sender<Job>> = std::sync::OnceLock::new();
    if desk() || dir.parent().is_none() || names.is_empty() || jobs::seek_penalty(&dir) { return; }
    let tx = WORKER.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Job>();
        std::thread::spawn(move || {
            for (era, hw, dir, names) in rx {
                let stale = || GEN.load(Relaxed) != era;
                for name in names {
                    if stale() { break; }
                    let n = tree_size(&dir.join(&name), &stale);
                    if stale() { break; }
                    unsafe { PostMessageW(hw as HWND, WM_DIRSIZE, Box::into_raw(Box::new((era, name, n))) as usize, 0) };
                }
            }
        });
        tx
    });
    let _ = tx.send((GEN.load(Relaxed), h as usize, dir, names));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_sort_like_explorer_numbers_by_value_folders_first() {
        let r = |name: &str, dir: bool, size: u64| super::Row { name: name.into(), dir, size, time: 0, icon: -1, hdr: false };
        let mut rows = vec![r("file10.txt", false, 1), r("File2.txt", false, 2), r("zdir", true, 0), r("file1.txt", false, 3), r("adir10", true, 0), r("adir9", true, 0)];
        let names = |rows: &[super::Row]| rows.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
        super::sort_rows_with(&mut rows, 0, true, false, false);
        assert_eq!(names(&rows), ["adir9", "adir10", "zdir", "file1.txt", "File2.txt", "file10.txt"]);
        super::sort_rows_with(&mut rows, 0, false, false, false); // descending: folders still first
        assert_eq!(names(&rows), ["zdir", "adir10", "adir9", "file10.txt", "File2.txt", "file1.txt"]);
        super::sort_rows_with(&mut rows, 0, true, true, false); // mixed
        assert_eq!(names(&rows), ["adir9", "adir10", "file1.txt", "File2.txt", "file10.txt", "zdir"]);
        super::sort_rows_with(&mut rows, 3, true, false, false); // by size, ties by name
        assert_eq!(names(&rows), ["adir9", "adir10", "zdir", "file10.txt", "File2.txt", "file1.txt"]);
        super::sort_rows_with(&mut rows, 2, true, false, false); // by type: all folders alike, then names
        assert_eq!(names(&rows)[..3], ["adir9", "adir10", "zdir"]);
        assert_eq!(names(&rows)[3..], ["file1.txt", "File2.txt", "file10.txt"]);
    }

    fn r(name: &str, dir: bool, size: u64, time: u64) -> Row { Row { name: name.into(), dir, size, time, icon: -1, hdr: false } }
    fn names(v: &[Row]) -> Vec<&str> { v.iter().map(|r| r.name.as_str()).collect() }

    #[test]
    fn folders_first_then_by_the_chosen_column() {
        let mut v = vec![r("b.txt", false, 5, 1), r("A", true, 0, 2), r("a.txt", false, 9, 3)];
        sort_rows(&mut v, 0, true);
        assert_eq!(names(&v), ["A", "a.txt", "b.txt"]);
        sort_rows(&mut v, 3, false); // biggest first, the folder still on top
        assert_eq!(names(&v), ["A", "a.txt", "b.txt"]);
        sort_rows(&mut v, 1, true); // oldest first
        assert_eq!(names(&v), ["A", "b.txt", "a.txt"]);
    }

    #[test]
    fn search_hit_paths_sort_by_file_name() {
        let mut v = vec![r("C:\\z\\b.txt", false, 1, 1), r("D:\\a\\a.txt", false, 1, 1)];
        sort_rows(&mut v, 0, true);
        assert_eq!(names(&v), ["D:\\a\\a.txt", "C:\\z\\b.txt"]);
    }

    #[test]
    fn type_and_size_read_like_explorers() {
        // the tests run in Russian (lang!() in a test build), like Explorer's own Type column
        assert_eq!(type_text("x", true), "Папка с файлами");
        assert_eq!(type_text("a.txt", false), "Файл TXT");
        assert_eq!(type_text("C:\\d\\b.tar.gz", false), "Файл GZ");
        assert_eq!(type_text(".gitignore", false), "Файл"); // a dot file has no extension
        assert_eq!(type_text("Makefile", false), "Файл");
        assert_eq!(size_text(1), "1 KB");
        assert_eq!(size_text(2048), "2 KB");
        assert_eq!(size_text(5 << 20), "5.0 MB");
        assert_eq!(size_text(3 << 30), "3.00 GB");
    }

    #[test]
    fn the_desktops_recycle_bin_is_its_first_row_whatever_the_sort_and_no_file() {
        let mut v = vec![r("1.txt", false, 1, 1), r("A", true, 0, 2)];
        sort_rows(&mut v, 0, true);
        bin_first(&mut v);
        assert_eq!(names(&v), [recycle::NAME, "A", "1.txt"]);
        assert!(!v[0].dir && !v[0].hdr && v[0].size == 0);
    }

    #[test]
    fn dates_are_formatted_and_zero_is_blank() {
        assert_eq!(date_text(0), "");
        let t = date_text(132_000_000_000_000_000); // some day in 2019, local time zone
        assert!(t.len() == 16 && t.starts_with("20"), "{t}");
    }
}
