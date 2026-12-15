//! What the table needs of an event, taken as values (no XML, no message): the source, the number, the level, the time; and for the
//! event that is open, who wrote it and on which computer.
use std::collections::HashSet;
use std::ptr::null;
use std::sync::Arc;

use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{LookupAccountSidW, PSID};
use windows_sys::Win32::System::EventLog::*;
use winrust_common::from_wide;

use crate::evt::{self, Handle, Res};
use crate::query::AUDIT_FAILURE;
use crate::time::Local;

/// The five levels of the design, worst first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Critical,
    Error,
    Warning,
    Info,
    Verbose,
}

pub const KINDS: usize = 5;

/// The level 0 ("log always") is information, as Windows' own viewer shows it; a failed audit is a warning.
pub fn kind(level: u8, keywords: u64) -> Kind {
    match level {
        1 => Kind::Critical,
        2 => Kind::Error,
        3 => Kind::Warning,
        0 | 4 if keywords & AUDIT_FAILURE != 0 => Kind::Warning,
        0 | 4 => Kind::Info,
        _ => Kind::Verbose,
    }
}

/// An event in the table.
#[derive(Clone)]
pub struct Row {
    /// The publisher's full name.
    pub src: Arc<str>,
    pub id: u16,
    pub kind: Kind,
    /// UTC, 100 ns steps: what rows are sorted by.
    pub time: u64,
    pub at: Local,
    pub record: u64,
    /// The message, once it has been asked for; for an event without one, the data it carries.
    pub text: Option<Box<str>>,
    /// The event itself (none in a demo).
    pub ev: Option<Arc<Handle>>,
}

/// The name as the design shows it: without the prefix half of the sources share.
pub fn short(name: &str) -> &str {
    name.strip_prefix("Microsoft-Windows-").unwrap_or(name)
}

/// Reads the system part of events; keeps its buffer and the names it has seen (a log has thousands of events and few sources).
pub struct System {
    ctx: Handle,
    buf: Vec<u64>,
    names: HashSet<Arc<str>>,
}

const ARRAY: u32 = 128;

impl System {
    pub fn new() -> Res<Self> {
        Ok(Self { ctx: evt::context(EvtRenderContextSystem)?, buf: vec![0; 256], names: HashSet::new() })
    }

    /// The values of `ev`; they point into our buffer, which the borrow keeps alive.
    fn render(&mut self, ev: &Handle) -> Res<&[EVT_VARIANT]> {
        let mut n = 0u32;
        let ctx = self.ctx.raw();
        // SAFETY: the buffer is as long as is said (bytes) and aligned for a variant (8); `n` variants stand at its start.
        unsafe {
            evt::grow(&mut self.buf, 1, |p, size, used| EvtRender(ctx, ev.raw(), EvtRenderEventValues, size, p.cast(), used, &mut n))?;
            Ok(std::slice::from_raw_parts(self.buf.as_ptr().cast(), n as usize))
        }
    }

    /// The level of `ev` alone (counting a whole log).
    pub fn kind(&mut self, ev: &Handle) -> Res<Kind> {
        let v = self.render(ev)?;
        Ok(kind(number(v, EvtSystemLevel) as u8, number(v, EvtSystemKeywords)))
    }

    pub fn row(&mut self, ev: &Handle) -> Res<Row> {
        let r = self.render(ev).map(|v| {
            let time = number(v, EvtSystemTimeCreated);
            (string(v, EvtSystemProviderName), number(v, EvtSystemEventID) as u16, kind(number(v, EvtSystemLevel) as u8, number(v, EvtSystemKeywords)), time, number(v, EvtSystemEventRecordId))
        });
        r.map(|(name, id, kind, time, record)| {
            let src = self.names.get(name.as_str()).cloned().unwrap_or_else(|| {
                let a: Arc<str> = name.into();
                self.names.insert(a.clone());
                a
            });
            Row { src, id, kind, time, at: Local::of(time), record, text: None, ev: None }
        })
    }

    /// Who wrote the event (an account's name, its SID when it has none, empty without one), the computer, and the task's number.
    pub fn who(&mut self, ev: &Handle) -> Res<(String, String, u16)> {
        let v = self.render(ev)?;
        let user = v.get(EvtSystemUserID as usize).filter(|v| v.Type == EvtVarTypeSid as u32).map_or(String::new(), |v| {
            // SAFETY: the variant says it holds a SID, inside our buffer.
            unsafe { account(v.Anonymous.SidVal) }
        });
        Ok((user, string(v, EvtSystemComputer), number(v, EvtSystemTask) as u16))
    }
}

#[allow(non_upper_case_globals)] // windows-sys names its constants as the SDK does
fn number(v: &[EVT_VARIANT], i: i32) -> u64 {
    let Some(v) = v.get(i as usize) else { return 0 };
    // SAFETY: the member read is the one the type names.
    unsafe {
        match v.Type as i32 {
            EvtVarTypeByte => v.Anonymous.ByteVal.into(),
            EvtVarTypeUInt16 => v.Anonymous.UInt16Val.into(),
            EvtVarTypeUInt32 | EvtVarTypeHexInt32 => v.Anonymous.UInt32Val.into(),
            EvtVarTypeUInt64 | EvtVarTypeHexInt64 | EvtVarTypeFileTime => v.Anonymous.UInt64Val,
            _ => 0,
        }
    }
}

fn string(v: &[EVT_VARIANT], i: i32) -> String {
    let Some(v) = v.get(i as usize).filter(|v| v.Type & !ARRAY == EvtVarTypeString as u32 && v.Type & ARRAY == 0) else { return String::new() };
    // SAFETY: a NUL-terminated string inside the rendered buffer.
    unsafe { pwstr(v.Anonymous.StringVal) }
}

/// # Safety
/// `p` is null or a NUL-terminated string.
unsafe fn pwstr(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: as the function's own.
    unsafe {
        let n = (0..).take_while(|&i| *p.add(i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }
}

/// # Safety
/// `sid` is a valid SID.
unsafe fn account(sid: PSID) -> String {
    let (mut name, mut domain) = ([0u16; 257], [0u16; 257]);
    let (mut n, mut d, mut kind) = (257u32, 257u32, 0);
    // SAFETY: the buffers are as long as is said; the string form is the system's to free.
    unsafe {
        if LookupAccountSidW(null(), sid, name.as_mut_ptr(), &mut n, domain.as_mut_ptr(), &mut d, &mut kind) != 0 {
            return from_wide(&name);
        }
        let mut s = std::ptr::null_mut();
        if ConvertSidToStringSidW(sid, &mut s) == 0 {
            return String::new();
        }
        let out = pwstr(s);
        windows_sys::Win32::Foundation::LocalFree(s.cast());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_the_designs_five() {
        assert_eq!([0, 1, 2, 3, 4, 5, 6, 200].map(|l| kind(l, 0)), [Kind::Info, Kind::Critical, Kind::Error, Kind::Warning, Kind::Info, Kind::Verbose, Kind::Verbose, Kind::Verbose]);
        assert_eq!(kind(0, AUDIT_FAILURE | 1 << 63), Kind::Warning, "a failed logon of the Security log");
        assert_eq!(kind(0, 0x8020_0000_0000_0000), Kind::Info, "a successful one");
    }

    #[test]
    fn a_source_loses_only_the_prefix_everybody_has() {
        assert_eq!(short("Microsoft-Windows-Kernel-Power"), "Kernel-Power");
        assert_eq!(short("Service Control Manager"), "Service Control Manager");
    }
}
