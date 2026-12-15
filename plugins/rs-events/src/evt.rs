//! The Windows Event Log (wevtapi) behind a few safe calls: handles that close themselves, a query, its batches, the place in it
//! (a bookmark), and what an event says of itself as values or as XML. Errors are the system's own numbers.
//!
//! A query handle belongs to the thread that made it (the documentation of `EvtQuery`), so nothing here hands one over; an event's
//! handle is a copy of the event and may be read from any thread.
use std::path::PathBuf;
use std::ptr::null;

use windows_sys::Win32::Foundation::{ERROR_CANCELLED, ERROR_INSUFFICIENT_BUFFER, ERROR_NO_MORE_ITEMS, GetLastError};
use windows_sys::Win32::System::EventLog::*;
use winrust_common::{from_wide, wide, wide_os};

pub type Res<T> = Result<T, u32>;

/// Reading was stopped by [`Cancel::stop`].
pub const CANCELLED: u32 = ERROR_CANCELLED;

/// A handle of wevtapi, closed when it goes.
pub struct Handle(EVT_HANDLE);

// SAFETY: wevtapi's objects are reference counted in the process; an event or a publisher's metadata is only read, and the callers
// never use one publisher handle from two threads at once (see `publishers`).
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Handle {
    fn new(h: EVT_HANDLE) -> Res<Self> {
        // SAFETY: reads the error of the call that made `h`.
        if h == 0 { Err(unsafe { GetLastError() }) } else { Ok(Self(h)) }
    }
    pub fn raw(&self) -> EVT_HANDLE {
        self.0
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: our own handle, closed once.
        unsafe { EvtClose(self.0) };
    }
}

/// What is open: a log of this PC, or a file saved from one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogId {
    Channel(String),
    File(PathBuf),
}

impl LogId {
    pub fn channel(&self) -> Option<&str> {
        match self {
            LogId::Channel(c) => Some(c),
            LogId::File(_) => None,
        }
    }
    pub fn wide(&self) -> Vec<u16> {
        match self {
            LogId::Channel(c) => wide(c),
            LogId::File(p) => wide_os(p),
        }
    }
}

/// Stops a reading from another thread: the flag between batches, `EvtCancel` for the call that is waiting inside Windows.
#[derive(Default)]
pub struct Cancel {
    state: std::sync::Mutex<(bool, EVT_HANDLE)>,
}

impl Cancel {
    pub fn stop(&self) {
        let mut s = self.state.lock().unwrap();
        s.0 = true;
        if s.1 != 0 {
            // SAFETY: the handle is live: its owner takes it out of here (under this lock) before closing it.
            unsafe { EvtCancel(s.1) };
        }
    }
    pub fn stopped(&self) -> bool {
        self.state.lock().unwrap().0
    }
    fn watch(&self, h: EVT_HANDLE) {
        self.state.lock().unwrap().1 = h;
    }
}

/// An open query, newest events first.
pub struct Query<'a> {
    h: Handle,
    cancel: &'a Cancel,
}

impl<'a> Query<'a> {
    pub fn open(log: &LogId, xpath: &str, cancel: &'a Cancel) -> Res<Self> {
        let kind = if log.channel().is_some() { EvtQueryChannelPath } else { EvtQueryFilePath };
        // SAFETY: NUL-terminated strings that live for the call.
        let h = Handle::new(unsafe { EvtQuery(0, log.wide().as_ptr(), wide(xpath).as_ptr(), kind | EvtQueryReverseDirection) })?;
        cancel.watch(h.raw());
        Ok(Self { h, cancel })
    }

    /// Goes to the event after the bookmarked one. False when that event is no longer in the log (it was cleared, or the oldest
    /// events made room for new ones): what was older than it is gone too.
    pub fn seek_after(&self, bookmark: &str) -> Res<bool> {
        // SAFETY: the bookmark's text lives for the call; the handles are live.
        unsafe {
            let b = Handle::new(EvtCreateBookmark(wide(bookmark).as_ptr()))?;
            Ok(EvtSeek(self.h.raw(), 1, b.raw(), 0, EvtSeekRelativeToBookmark | EvtSeekStrict) != 0)
        }
    }

    /// The next events, at most `max`; none at the end.
    pub fn next(&self, max: usize) -> Res<Vec<Handle>> {
        if self.cancel.stopped() {
            return Err(CANCELLED);
        }
        let mut raw = vec![0isize; max];
        let mut got = 0u32;
        // SAFETY: `raw` holds `max` handles, `got` says how many were filled in.
        unsafe {
            if EvtNext(self.h.raw(), max as u32, raw.as_mut_ptr(), u32::MAX, 0, &mut got) == 0 {
                let e = GetLastError();
                return if self.cancel.stopped() {
                    Err(CANCELLED)
                } else if e == ERROR_NO_MORE_ITEMS {
                    Ok(Vec::new())
                } else {
                    Err(e)
                };
            }
        }
        raw.truncate(got as usize);
        Ok(raw.into_iter().map(Handle).collect())
    }
}

impl Drop for Query<'_> {
    fn drop(&mut self) {
        self.cancel.watch(0);
    }
}

/// The two-step call of wevtapi: with the buffer there is, then with one as big as it asked for. `used` is in the buffer's own units.
pub fn grow<T: Clone + Default>(buf: &mut Vec<T>, unit: usize, mut call: impl FnMut(*mut T, u32, &mut u32) -> i32) -> Res<u32> {
    loop {
        let mut used = 0u32;
        if call(buf.as_mut_ptr(), (buf.len() * size_of::<T>() / unit) as u32, &mut used) != 0 {
            return Ok(used);
        }
        // SAFETY: reads the error of the call just made.
        let e = unsafe { GetLastError() };
        let want = (used as usize * unit).div_ceil(size_of::<T>());
        if e != ERROR_INSUFFICIENT_BUFFER || want <= buf.len() {
            return Err(e);
        }
        buf.resize(want, T::default());
    }
}

fn render_text(h: &Handle, flags: u32) -> Res<String> {
    let mut buf = vec![0u16; 2048];
    // SAFETY: the buffer is as long as is said (bytes); the counts are locals.
    let used = grow(&mut buf, 1, |p, n, used| unsafe {
        let mut props = 0;
        EvtRender(0, h.raw(), flags, n, p.cast(), used, &mut props)
    })?;
    Ok(from_wide(&buf[..(used as usize / 2).min(buf.len())]))
}

/// The event as XML, on one line as Windows gives it.
pub fn xml(ev: &Handle) -> Res<String> {
    render_text(ev, EvtRenderEventXml)
}

/// The place of an event in its log, for [`Query::seek_after`].
pub fn bookmark(ev: &Handle) -> Res<String> {
    // SAFETY: both handles are live.
    unsafe {
        let b = Handle::new(EvtCreateBookmark(null()))?;
        if EvtUpdateBookmark(b.raw(), ev.raw()) == 0 {
            return Err(GetLastError());
        }
        render_text(&b, EvtRenderBookmark)
    }
}

/// How many events a log holds.
pub fn count(log: &LogId) -> Res<u64> {
    let kind = if log.channel().is_some() { EvtOpenChannelPath } else { EvtOpenFilePath };
    // SAFETY: the path lives for the call; the variant is a local of the size said.
    unsafe {
        let h = Handle::new(EvtOpenLog(0, log.wide().as_ptr(), kind))?;
        let mut v = EVT_VARIANT::default();
        let mut used = 0;
        if EvtGetLogInfo(h.raw(), EvtLogNumberOfLogRecords, size_of::<EVT_VARIANT>() as u32, &mut v, &mut used) == 0 {
            return Err(GetLastError());
        }
        Ok(if v.Type == EvtVarTypeUInt64 as u32 { v.Anonymous.UInt64Val } else { 0 })
    }
}

/// The names of every log of this PC.
pub fn channels() -> Res<Vec<String>> {
    // SAFETY: an enumeration of our own.
    let e = Handle::new(unsafe { EvtOpenChannelEnum(0, 0) })?;
    let (mut out, mut buf) = (Vec::new(), vec![0u16; 512]);
    loop {
        // SAFETY: the buffer is as long as is said (characters).
        match grow(&mut buf, 2, |p, n, used| unsafe { EvtNextChannelPath(e.raw(), n, p, used) }) {
            Ok(_) => out.push(from_wide(&buf)),
            Err(ERROR_NO_MORE_ITEMS) => return Ok(out),
            Err(e) => return Err(e),
        }
    }
}

/// What Windows says of an error number, without Rust's "(os error N)".
pub fn reason(code: u32) -> String {
    let s = std::io::Error::from_raw_os_error(code as i32).to_string();
    s.rsplit_once(" (os error").map_or(s.clone(), |(a, _)| a.to_owned())
}

pub fn context(flags: u32) -> Res<Handle> {
    // SAFETY: no paths are given: the context is one of the two built-in ones.
    Handle::new(unsafe { EvtCreateRenderContext(0, null(), flags) })
}

pub fn publisher(name: &str, file: Option<&std::path::Path>) -> Res<Handle> {
    let file = file.map(wide_os);
    // SAFETY: NUL-terminated strings that live for the call; the language 0 is the user's own.
    Handle::new(unsafe { EvtOpenPublisherMetadata(0, wide(name).as_ptr(), file.as_ref().map_or(null(), |f| f.as_ptr()), 0, 0) })
}
