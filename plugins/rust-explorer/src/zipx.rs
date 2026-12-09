//! Our own ZIP: CRC-32, inflate, deflate (LZ77 + dynamic Huffman) and the container with ZIP64. No crates.
//! shortcuts: encrypted entries and methods other than stored / deflate are refused (upgrade when someone needs them); a sample
//! with random-looking bytes is stored without trying to compress it, so a repeated random block would not be squeezed.
use std::{
    fs,
    io::{self, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

mod deflate; // CRC-32, deflate and the shared tables
mod inflate;
use deflate::*;
use inflate::*;

// ---------- ZIP container: writing ----------

const U32_MAX: u64 = 0xFFFF_FFFF;

/// A file compressed in memory by a worker thread, ready to be written.
pub struct Prepared {
    name: String,
    time: (u16, u16),
    method: u16,
    crc: u32,
    usize: u64,
    data: Vec<u8>,
}

impl Prepared {
    pub fn uncompressed_size(&self) -> u64 {
        self.usize
    }
}

/// Reads and compresses one file (the caller keeps these small: it all sits in memory).
pub fn prepare(name: String, path: &Path) -> io::Result<Prepared> {
    let raw = fs::read(path)?;
    let time = dos_time(path);
    let crc = crc32(0, &raw);
    let data = deflate(&raw);
    if raw.is_empty() || data.len() >= raw.len() {
        return Ok(Prepared { name, time, method: 0, crc, usize: raw.len() as u64, data: raw });
    }
    Ok(Prepared { name, time, method: 8, crc, usize: raw.len() as u64, data })
}

struct Cd {
    name: String,
    time: (u16, u16),
    method: u16,
    crc: u32,
    csize: u64,
    usize: u64,
    offset: u64,
    dir: bool,
}

pub struct Writer<W: Write> {
    w: W,
    pos: u64,
    cd: Vec<Cd>,
    limit: u64, // sizes and offsets from here on need ZIP64 fields
}

fn le16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn le32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn le64(v: &mut Vec<u8>, x: u64) {
    v.extend_from_slice(&x.to_le_bytes());
}

impl<W: Write> Writer<W> {
    pub fn new(w: W) -> Self {
        Writer { w, pos: 0, cd: vec![], limit: U32_MAX }
    }

    /// Tests: ZIP64 fields from a small size on, to exercise them without gigabytes.
    #[cfg(test)]
    fn with_limit(mut self, limit: u64) -> Self {
        self.limit = limit;
        self
    }

    fn put(&mut self, b: &[u8]) -> io::Result<()> {
        self.w.write_all(b)?;
        self.pos += b.len() as u64;
        Ok(())
    }

    pub fn add_dir(&mut self, name: &str, time: (u16, u16)) -> io::Result<()> {
        let name = format!("{}/", name.trim_end_matches('/'));
        let offset = self.pos;
        let mut h = vec![];
        local_header(&mut h, &name, time, 0, 0, 0, 0, false);
        self.put(&h)?;
        self.cd.push(Cd { name, time, method: 0, crc: 0, csize: 0, usize: 0, offset, dir: true });
        Ok(())
    }

    pub fn add_prepared(&mut self, f: Prepared) -> io::Result<()> {
        let offset = self.pos;
        let mut h = vec![];
        local_header(&mut h, &f.name, f.time, f.method, f.crc, f.data.len() as u32, f.usize as u32, false);
        self.put(&h)?;
        self.put(&f.data)?;
        self.cd.push(Cd { name: f.name, time: f.time, method: f.method, crc: f.crc, csize: f.data.len() as u64, usize: f.usize, offset, dir: false });
        Ok(())
    }

    /// A big file streamed from disk (sizes are unknown up front: ZIP64 data descriptor). A reader thread keeps the next chunk
    /// coming while this one is compressed. `done` is told the bytes read in each step; false stops with an Interrupted error.
    pub fn add_stream(&mut self, name: String, path: &Path, mut done: impl FnMut(u64) -> bool) -> io::Result<()> {
        let time = dos_time(path);
        let mut f = fs::File::open(path)?;
        let offset = self.pos;
        let mut h = vec![];
        local_header(&mut h, &name, time, 8, 0, U32_MAX as u32, U32_MAX as u32, true);
        self.put(&h)?;
        let (mut d, mut out) = (Deflater::new(), Vec::new());
        let (mut crc, mut total, mut csize) = (0u32, 0u64, 0u64);
        let (tx, rx) = std::sync::mpsc::sync_channel::<io::Result<Vec<u8>>>(2);
        std::thread::scope(|s| -> io::Result<()> {
            s.spawn(move || loop {
                let mut buf = vec![0u8; CHUNK];
                let mut n = 0;
                let r = loop {
                    if n == CHUNK {
                        break Ok(n);
                    }
                    match f.read(&mut buf[n..]) {
                        Ok(0) => break Ok(n),
                        Ok(k) => n += k,
                        Err(e) => break Err(e),
                    }
                };
                let last = !matches!(r, Ok(n) if n == CHUNK);
                let msg = r.map(|n| { buf.truncate(n); buf });
                if tx.send(msg).is_err() || last {
                    break; // the writer gave up, or the file ended
                }
            });
            for r in rx {
                let buf = r?;
                if buf.is_empty() {
                    break;
                }
                crc = crc32(crc, &buf);
                total += buf.len() as u64;
                out.clear();
                d.chunk(&buf, &mut out);
                csize += out.len() as u64;
                self.put(&out)?;
                if !done(buf.len() as u64) {
                    return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
                }
            }
            Ok(())
        })?;
        out.clear();
        d.finish(&mut out);
        csize += out.len() as u64;
        self.put(&out)?;
        let mut dd = vec![];
        le32(&mut dd, 0x0807_4b50);
        le32(&mut dd, crc);
        le64(&mut dd, csize);
        le64(&mut dd, total);
        self.put(&dd)?;
        self.cd.push(Cd { name, time, method: 8, crc, csize, usize: total, offset, dir: false });
        Ok(())
    }

    pub fn finish(mut self) -> io::Result<W> {
        let start = self.pos;
        let mut v = vec![];
        for e in &self.cd {
            let mut x = vec![]; // zip64 extra: only the fields that do not fit 32 bits, in this order
            let (us, cs, of) = (e.usize >= self.limit, e.csize >= self.limit, e.offset >= self.limit);
            if us {
                le64(&mut x, e.usize);
            }
            if cs {
                le64(&mut x, e.csize);
            }
            if of {
                le64(&mut x, e.offset);
            }
            let big = |b: bool, v: u64| if b { U32_MAX as u32 } else { v as u32 };
            le32(&mut v, 0x0201_4b50);
            le16(&mut v, 45 | 10 << 8); // made by: 4.5, FAT
            le16(&mut v, if x.is_empty() { 20 } else { 45 });
            le16(&mut v, 0x0800); // UTF-8 names
            le16(&mut v, e.method);
            le16(&mut v, e.time.0);
            le16(&mut v, e.time.1);
            le32(&mut v, e.crc);
            le32(&mut v, big(cs, e.csize));
            le32(&mut v, big(us, e.usize));
            le16(&mut v, e.name.len() as u16);
            le16(&mut v, if x.is_empty() { 0 } else { x.len() as u16 + 4 });
            le16(&mut v, 0);
            le16(&mut v, 0);
            le16(&mut v, 0);
            le32(&mut v, if e.dir { 0x10 } else { 0x20 }); // DOS attributes: directory / archive
            le32(&mut v, big(of, e.offset));
            v.extend_from_slice(e.name.as_bytes());
            if !x.is_empty() {
                le16(&mut v, 1);
                le16(&mut v, x.len() as u16);
                v.extend_from_slice(&x);
            }
        }
        let (n, size) = (self.cd.len() as u64, v.len() as u64);
        let z64 = n >= 0xFFFF || start >= self.limit || size >= self.limit;
        if z64 {
            let z = start + size;
            le32(&mut v, 0x0606_4b50); // zip64 end of central directory
            le64(&mut v, 44);
            le16(&mut v, 45);
            le16(&mut v, 45);
            le32(&mut v, 0);
            le32(&mut v, 0);
            le64(&mut v, n);
            le64(&mut v, n);
            le64(&mut v, size);
            le64(&mut v, start);
            le32(&mut v, 0x0706_4b50); // locator
            le32(&mut v, 0);
            le64(&mut v, z);
            le32(&mut v, 1);
        }
        le32(&mut v, 0x0605_4b50);
        le16(&mut v, 0);
        le16(&mut v, 0);
        let sat = |v: u64, m: u64| if z64 { m } else { v }; // with a ZIP64 directory the old fields hold the markers
        le16(&mut v, sat(n, 0xFFFF) as u16);
        le16(&mut v, sat(n, 0xFFFF) as u16);
        le32(&mut v, sat(size, U32_MAX) as u32);
        le32(&mut v, sat(start, U32_MAX) as u32);
        le16(&mut v, 0);
        self.put(&v)?;
        self.w.flush()?;
        Ok(self.w)
    }
}

#[allow(clippy::too_many_arguments)]
fn local_header(h: &mut Vec<u8>, name: &str, time: (u16, u16), method: u16, crc: u32, csize: u32, usize: u32, stream: bool) {
    le32(h, 0x0403_4b50);
    le16(h, if stream { 45 } else { 20 });
    le16(h, 0x0800 | if stream { 8 } else { 0 });
    le16(h, method);
    le16(h, time.0);
    le16(h, time.1);
    le32(h, crc);
    le32(h, csize);
    le32(h, usize);
    le16(h, name.len() as u16);
    le16(h, if stream { 20 } else { 0 });
    h.extend_from_slice(name.as_bytes());
    if stream {
        le16(h, 1); // zip64 extra: the real sizes follow in the data descriptor
        le16(h, 16);
        le64(h, 0);
        le64(h, 0);
    }
}

/// (DOS time, DOS date) of the file's modification, in local time.
pub fn dos_time(p: &Path) -> (u16, u16) {
    use windows_sys::Win32::{Foundation::{FILETIME, SYSTEMTIME}, Storage::FileSystem::FileTimeToLocalFileTime, System::Time::FileTimeToSystemTime};
    let t = fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    let Some(t) = t else { return (0, 0x21) };
    let ft100 = t.as_secs() * 10_000_000 + (t.subsec_nanos() / 100) as u64 + 116_444_736_000_000_000;
    let (ft, mut local, mut st) = (FILETIME { dwLowDateTime: ft100 as u32, dwHighDateTime: (ft100 >> 32) as u32 }, unsafe { std::mem::zeroed::<FILETIME>() }, unsafe { std::mem::zeroed::<SYSTEMTIME>() });
    unsafe {
        if FileTimeToLocalFileTime(&ft, &mut local) == 0 || FileTimeToSystemTime(&local, &mut st) == 0 || st.wYear < 1980 {
            return (0, 0x21);
        }
    }
    ((st.wHour << 11) | (st.wMinute << 5) | (st.wSecond / 2), ((st.wYear - 1980) << 9) | (st.wMonth << 5) | st.wDay)
}

/// The moment a (DOS time, DOS date) pair stands for (local time); None for "no time" (date 0 or the 1980-01-01 placeholder).
fn from_dos(t: (u16, u16)) -> Option<SystemTime> {
    use windows_sys::Win32::{Foundation::{FILETIME, SYSTEMTIME}, Storage::FileSystem::LocalFileTimeToFileTime, System::Time::SystemTimeToFileTime};
    let (tm, dt) = t;
    if dt == 0 || (dt == 0x21 && tm == 0) {
        return None;
    }
    let st = SYSTEMTIME { wYear: (dt >> 9) + 1980, wMonth: (dt >> 5) & 15, wDayOfWeek: 0, wDay: dt & 31, wHour: tm >> 11, wMinute: (tm >> 5) & 63, wSecond: (tm & 31) * 2, wMilliseconds: 0 };
    let (mut local, mut utc) = unsafe { (std::mem::zeroed::<FILETIME>(), std::mem::zeroed::<FILETIME>()) };
    unsafe {
        if SystemTimeToFileTime(&st, &mut local) == 0 || LocalFileTimeToFileTime(&local, &mut utc) == 0 {
            return None;
        }
    }
    let t100 = (utc.dwHighDateTime as u64) << 32 | utc.dwLowDateTime as u64;
    t100.checked_sub(116_444_736_000_000_000).map(|x| UNIX_EPOCH + Duration::from_nanos(x * 100))
}

fn set_mtime(path: &Path, t: SystemTime) {
    use std::os::windows::fs::OpenOptionsExt;
    // FILE_FLAG_BACKUP_SEMANTICS lets a folder be opened too
    if let Ok(f) = fs::OpenOptions::new().write(true).custom_flags(0x0200_0000).open(path) {
        let _ = f.set_modified(t);
    }
}

// ---------- ZIP container: reading ----------

struct Entry {
    name: String,
    time: (u16, u16),
    method: u16,
    flags: u16,
    crc: u32,
    csize: u64,
    usize: u64,
    offset: u64,
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}
fn u64_at(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}

fn read_at<F: Read + Seek>(f: &mut F, pos: u64, n: usize) -> io::Result<Vec<u8>> {
    f.seek(SeekFrom::Start(pos))?;
    let mut v = vec![0; n];
    f.read_exact(&mut v)?;
    Ok(v)
}

fn central_directory<F: Read + Seek>(f: &mut F) -> io::Result<Vec<Entry>> {
    let end = f.seek(SeekFrom::End(0))?;
    let tail_len = end.min(22 + 65535);
    let tail = read_at(f, end - tail_len, tail_len as usize)?;
    let at = (0..tail.len().saturating_sub(21)).rev().find(|&i| u32_at(&tail, i) == 0x0605_4b50).ok_or_else(|| bad("not a ZIP archive"))?;
    let eocd = end - tail_len + at as u64;
    let (mut count, mut size, mut start) = (u16_at(&tail, at + 10) as u64, u32_at(&tail, at + 12) as u64, u32_at(&tail, at + 16) as u64);
    if (count == 0xFFFF || size == U32_MAX || start == U32_MAX) && eocd >= 20 {
        let loc = read_at(f, eocd - 20, 20)?;
        if u32_at(&loc, 0) == 0x0706_4b50 {
            let z = read_at(f, u64_at(&loc, 8), 56)?;
            if u32_at(&z, 0) != 0x0606_4b50 {
                return Err(bad("broken ZIP64 directory"));
            }
            (count, size, start) = (u64_at(&z, 32), u64_at(&z, 40), u64_at(&z, 48));
        }
    }
    if size > 1 << 30 {
        return Err(bad("central directory is too big"));
    }
    let cd = read_at(f, start, size as usize)?;
    let (mut v, mut i) = (vec![], 0usize);
    for _ in 0..count {
        if i + 46 > cd.len() || u32_at(&cd, i) != 0x0201_4b50 {
            return Err(bad("broken central directory"));
        }
        let (flags, method) = (u16_at(&cd, i + 8), u16_at(&cd, i + 10));
        let (nl, el, cl) = (u16_at(&cd, i + 28) as usize, u16_at(&cd, i + 30) as usize, u16_at(&cd, i + 32) as usize);
        if i + 46 + nl + el + cl > cd.len() {
            return Err(bad("broken central directory"));
        }
        let mut e = Entry {
            name: decode_name(&cd[i + 46..i + 46 + nl], flags),
            time: (u16_at(&cd, i + 12), u16_at(&cd, i + 14)),
            method,
            flags,
            crc: u32_at(&cd, i + 16),
            csize: u32_at(&cd, i + 20) as u64,
            usize: u32_at(&cd, i + 24) as u64,
            offset: u32_at(&cd, i + 42) as u64,
        };
        let mut x = &cd[i + 46 + nl..i + 46 + nl + el];
        while x.len() >= 4 {
            let (id, sz) = (u16_at(x, 0), u16_at(x, 2) as usize);
            if x.len() < 4 + sz {
                break;
            }
            if id == 1 {
                let mut f = &x[4..4 + sz];
                for field in [&mut e.usize, &mut e.csize, &mut e.offset] {
                    if *field == U32_MAX && f.len() >= 8 {
                        *field = u64_at(f, 0);
                        f = &f[8..];
                    }
                }
            }
            x = &x[4 + sz..];
        }
        v.push(e);
        i += 46 + nl + el + cl;
    }
    Ok(v)
}

const CP437_HIGH: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}";

/// UTF-8 when the flag says so or the bytes are valid UTF-8; otherwise the old DOS code page 437.
fn decode_name(b: &[u8], flags: u16) -> String {
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) if flags & 0x800 != 0 => String::from_utf8_lossy(b).into_owned(),
        Err(_) => {
            let high: Vec<char> = CP437_HIGH.chars().collect();
            b.iter().map(|&c| if c < 0x80 { c as char } else { high[c as usize - 0x80] }).collect()
        }
    }
}

/// The path of an entry under `out`, or None for one that would land outside it (zip-slip) or has no name.
fn safe_path(out: &Path, name: &str) -> Result<Option<PathBuf>, String> {
    let mut p = out.to_path_buf();
    let mut any = false;
    for c in name.replace('\\', "/").split('/') {
        match c {
            "" | "." => continue,
            ".." => return Err(format!("{name}: the name leads out of the folder")),
            _ if Path::new(c).components().any(|k| !matches!(k, Component::Normal(_))) || c.contains(':') => return Err(format!("{name}: bad name")),
            _ => {
                p.push(c);
                any = true;
            }
        }
    }
    Ok(any.then_some(p))
}

/// One row of an archive browsed like a folder.
pub struct Item {
    pub name: String,
    pub dir: bool,
    pub size: u64,
    pub time: (u16, u16),
}

/// What is directly inside the folder `inner` ('/' separated, "" = the top) of the archive. Folders that exist only as a part
/// of a file's path are listed too.
pub fn list_dir(archive: &Path, inner: &str) -> Result<Vec<Item>, String> {
    let mut f = fs::File::open(archive).map_err(|e| e.to_string())?;
    let entries = central_directory(&mut f).map_err(|e| e.to_string())?;
    let prefix = if inner.is_empty() { String::new() } else { format!("{}/", inner.trim_matches('/')) };
    let mut m: std::collections::BTreeMap<String, Item> = Default::default();
    for e in entries {
        let name = e.name.replace('\\', "/");
        let Some(rest) = name.trim_start_matches('/').strip_prefix(&prefix) else { continue };
        let Some(first) = rest.split('/').next().filter(|f| !f.is_empty()) else { continue };
        let deeper = rest.trim_end_matches('/').len() > first.len() || rest.ends_with('/');
        let item = m.entry(first.to_string()).or_insert(Item { name: first.to_string(), dir: deeper, size: 0, time: (0, 0x21) });
        if deeper {
            item.dir = true;
            if rest.trim_end_matches('/') == first { item.time = e.time; } // the folder's own entry
        } else {
            item.size = e.usize;
            item.time = e.time;
        }
    }
    Ok(m.into_values().collect())
}

/// `C:\a\b.zip\x\y` -> (`C:\a\b.zip`, "x/y"): a path that goes into a .zip FILE (so it is no real folder path). The
/// archive itself gives ("", ...).
pub fn split_zip(p: &Path) -> Option<(PathBuf, String)> {
    let anc: Vec<&Path> = p.ancestors().collect();
    let a = anc.iter().rev().find(|a| a.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) && a.is_file())?;
    let inner = p.strip_prefix(a).ok()?.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
    Some((a.to_path_buf(), inner))
}

/// A DOS time as FILETIME ticks (what the file list sorts and shows); 0 for none.
pub fn dos_to_filetime(t: (u16, u16)) -> u64 {
    from_dos(t).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() * 10_000_000 + 116_444_736_000_000_000)
}

/// Unpacks the archive into `out` (created) and gives files and folders their stored times. Stops at the first bad entry.
/// `total` is told the unpacked size of everything up front; `step` the bytes written in each step (false = stop, "cancelled").
pub fn extract(archive: &Path, out: &Path, total: impl FnOnce(u64), step: impl FnMut(u64) -> bool) -> Result<(), String> {
    extract_where(archive, out, |n| Some(n.to_string()), total, step)
}

/// Only the entries under the given archive paths (files or folders, '/' separated): each lands in `out` under its own name,
/// with the path above it cut off. Used to take a few things out of an archive that is browsed like a folder.
pub fn extract_some(archive: &Path, names: &[String], out: &Path) -> Result<(), String> {
    let pick = |n: &str| {
        let n = n.replace('\\', "/");
        let n = n.trim_start_matches('/');
        names.iter().find_map(|sel| {
            let sel = sel.trim_matches('/');
            let cut = sel.rfind('/').map_or(0, |i| i + 1);
            (n.trim_end_matches('/') == sel || n.starts_with(&format!("{sel}/"))).then(|| n[cut..].to_string())
        })
    };
    extract_where(archive, out, pick, |_| {}, |_| true)
}

/// A writer that takes `left` more bytes and then refuses: inflating into it cannot write more than the entry declares.
struct Capped<'a, W: Write> {
    inner: &'a mut W,
    left: u64,
}

impl<W: Write> Write for Capped<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.len() as u64 > self.left {
            return Err(io::Error::other("the data is longer than the entry says"));
        }
        self.left -= buf.len() as u64;
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn extract_where(archive: &Path, out: &Path, pick: impl Fn(&str) -> Option<String>, total: impl FnOnce(u64), mut step: impl FnMut(u64) -> bool) -> Result<(), String> {
    let mut f = fs::File::open(archive).map_err(|e| e.to_string())?;
    let entries = central_directory(&mut f).map_err(|e| e.to_string())?;
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    total(entries.iter().map(|e| e.usize).sum());
    let mut dirs = vec![];
    for e in entries {
        let Some(rel) = pick(&e.name) else { continue };
        let Some(path) = safe_path(out, &rel)? else { continue };
        if e.name.ends_with('/') || e.name.ends_with('\\') {
            fs::create_dir_all(&path).map_err(|x| format!("{}: {x}", e.name))?;
            dirs.push((path, from_dos(e.time)));
            continue;
        }
        if e.flags & 1 != 0 {
            return Err(format!("{}: encrypted entries are not supported", e.name));
        }
        let ctx = |x: io::Error| if x.kind() == io::ErrorKind::Interrupted { "cancelled".to_string() } else { format!("{}: {x}", e.name) };
        let lh = read_at(&mut f, e.offset, 30).map_err(ctx)?;
        if u32_at(&lh, 0) != 0x0403_4b50 {
            return Err(format!("{}: broken local header", e.name));
        }
        let data = e.offset + 30 + u16_at(&lh, 26) as u64 + u16_at(&lh, 28) as u64;
        f.seek(SeekFrom::Start(data)).map_err(ctx)?;
        if let Some(d) = path.parent() {
            fs::create_dir_all(d).map_err(ctx)?;
        }
        // the file is claimed with create_new: one that is already there (made by another program, or by an earlier entry of the same name)
        // is never truncated, and only a file made here is removed below
        let made = fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|x| {
            if x.kind() == io::ErrorKind::AlreadyExists { format!("{}: {} already exists, it was not overwritten", e.name, path.display()) } else { ctx(x) }
        })?;
        // a file that fails half way (damaged data, more output than the entry declares, cancelled) is not left behind half written
        let wrote = (|| -> Result<(), String> {
        let mut w = BufWriter::with_capacity(1 << 20, made);
        let src =io::BufReader::with_capacity(1 << 16, (&mut f).take(e.csize));
        let (crc, size) = match e.method {
            0 => {
                let mut src = src;
                let (mut crc, mut n, mut buf) = (0u32, 0u64, vec![0u8; 1 << 16]);
                loop {
                    let k = src.read(&mut buf).map_err(ctx)?;
                    if k == 0 {
                        break;
                    }
                    crc = crc32(crc, &buf[..k]);
                    n += k as u64;
                    w.write_all(&buf[..k]).map_err(ctx)?;
                    if !step(k as u64) {
                        return Err("cancelled".into());
                    }
                }
                (crc, n)
            }
            // never more than the entry says it holds: a bomb that lies about its size stops at the declared size
            8 => inflate(src, &mut Capped { inner: &mut w, left: e.usize }, &mut step).map_err(ctx)?,
            m => return Err(format!("{}: compression method {m} is not supported", e.name)),
        };
        let file = w.into_inner().map_err(|x| ctx(x.into_error()))?;
        if let Some(t) = from_dos(e.time) {
            let _ = file.set_modified(t);
        }
        drop(file);
        if crc != e.crc || size != e.usize {
            return Err(format!("{}: the data is damaged (checksum or size differs)", e.name));
        }
        Ok(())
        })();
        if wrote.is_err() {
            let _ = fs::remove_file(&path);
        }
        wrote?;
    }
    for (p, t) in dirs.into_iter().rev().filter_map(|(p, t)| Some((p, t?))) {
        set_mtime(&p, t); // last and deepest first: writing into a folder changes its time
    }
    Ok(())
}

#[cfg(test)]
mod tests;
