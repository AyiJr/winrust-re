//! The Windows Storage Management API through WMI, namespace `root\Microsoft\Windows\Storage`: what `Get-Disk`, `Get-Partition` and
//! `Resize-Partition` use. It is chosen over `IOCTL_DISK_GET_DRIVE_LAYOUT_EX` because one connection gives the disks, partitions and
//! volumes already joined (with health, bus and the boot and system flags), and because its methods do every change the program
//! makes, `GetSupportedSize` included, so the bounds of a resize are Windows' own answer and not our arithmetic.
//!
//! This file is the plumbing: a connection, a query, the values of an object, a method call with the system's message on failure.
//! Every connection lives on the worker thread that made it, which initialises COM for itself.
use std::mem::ManuallyDrop;

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CoUninitialize, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, SAFEARRAY,
};
use windows::Win32::System::Ole::{SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_ARRAY, VT_BOOL, VT_BSTR, VT_I2, VT_I4, VT_I8, VT_UI1, VT_UI2, VT_UI4, VT_UI8, VT_UNKNOWN, VariantClear};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_FLAG_RETURN_WBEM_COMPLETE, WBEM_GENERIC_FLAG_TYPE, WBEM_INFINITE, WbemLocator,
};
use windows::core::{BSTR, Interface, PCWSTR};

/// COM on this thread for as long as it lives; made before anything COM and so dropped after it.
pub struct Com(bool);

impl Com {
    pub fn init() -> Self {
        // SAFETY: once per thread; a single-threaded apartment, which Windows' own Format dialog also needs.
        Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: paired with the successful `CoInitializeEx` of this thread.
            unsafe { CoUninitialize() };
        }
    }
}

/// The system's message of a COM error, without the code Windows already put in words.
pub fn reason(e: &windows::core::Error) -> String {
    let m = e.message();
    let m = m.trim();
    if m.is_empty() { format!("0x{:08X}", e.code().0) } else { m.to_owned() }
}

fn wz(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// A value of a WMI object, as far as the program reads them.
#[derive(Debug)]
pub enum Val {
    Null,
    Int(i64),
    Text(String),
    Bool(bool),
    Texts(Vec<String>),
    Obj(IWbemClassObject),
}

/// An argument of a method.
pub enum Arg<'a> {
    Text(&'a str),
    /// `uint64`, which WMI takes as a decimal string.
    U64(u64),
    Bool(bool),
    /// `char16`.
    Char(char),
}

fn variant(a: &Arg<'_>) -> VARIANT {
    let (vt, val) = match a {
        Arg::Text(s) => (VT_BSTR, VARIANT_0_0_0 { bstrVal: ManuallyDrop::new(BSTR::from(*s)) }),
        Arg::U64(n) => (VT_BSTR, VARIANT_0_0_0 { bstrVal: ManuallyDrop::new(BSTR::from(n.to_string())) }),
        Arg::Bool(b) => (VT_BOOL, VARIANT_0_0_0 { boolVal: windows::Win32::Foundation::VARIANT_BOOL(if *b { -1 } else { 0 }) }),
        Arg::Char(c) => (VT_I2, VARIANT_0_0_0 { iVal: *c as u16 as i16 }),
    };
    VARIANT { Anonymous: VARIANT_0 { Anonymous: ManuallyDrop::new(VARIANT_0_0 { vt, wReserved1: 0, wReserved2: 0, wReserved3: 0, Anonymous: val }) } }
}

/// The strings of a `VT_ARRAY | VT_BSTR`.
///
/// # Safety
/// `psa` is the array of a live variant of that type.
unsafe fn texts(psa: *const SAFEARRAY) -> Vec<String> {
    let mut out = Vec::new();
    // SAFETY: a one-dimensional array of BSTR; each element is copied out and freed by its `BSTR`.
    unsafe {
        let (Ok(lo), Ok(hi)) = (SafeArrayGetLBound(psa, 1), SafeArrayGetUBound(psa, 1)) else { return out };
        for i in lo..=hi {
            let mut b = BSTR::new();
            if SafeArrayGetElement(psa, &i, (&raw mut b).cast()).is_ok() {
                out.push(b.to_string());
            }
        }
    }
    out
}

/// Property `name` of `o`.
pub fn get(o: &IWbemClassObject, name: &str) -> Val {
    let n = wz(name);
    let mut v = VARIANT::default();
    // SAFETY: `v` is ours and cleared below; the union is read by the type the variant says it holds.
    unsafe {
        if o.Get(PCWSTR(n.as_ptr()), 0, &mut v, None, None).is_err() {
            return Val::Null;
        }
        let inner = &v.Anonymous.Anonymous;
        let u = &inner.Anonymous;
        let vt = inner.vt;
        let out = if vt == VT_BSTR {
            Val::Text(u.bstrVal.to_string())
        } else if vt == VT_I4 || vt == VT_UI4 {
            Val::Int(if vt == VT_I4 { i64::from(u.lVal) } else { i64::from(u.lVal as u32) })
        } else if vt == VT_I2 || vt == VT_UI2 {
            Val::Int(i64::from(u.iVal as u16))
        } else if vt == VT_UI1 {
            Val::Int(i64::from(u.bVal))
        } else if vt == VT_I8 || vt == VT_UI8 {
            Val::Int(u.llVal)
        } else if vt == VT_BOOL {
            Val::Bool(u.boolVal.0 != 0)
        } else if vt.0 == VT_ARRAY.0 | VT_BSTR.0 {
            Val::Texts(texts(u.parray))
        } else if vt == VT_UNKNOWN {
            u.punkVal.as_ref().and_then(|k| k.cast::<IWbemClassObject>().ok()).map_or(Val::Null, Val::Obj)
        } else {
            Val::Null
        };
        let _ = VariantClear(&mut v);
        out
    }
}

pub fn text(o: &IWbemClassObject, name: &str) -> String {
    match get(o, name) {
        Val::Text(s) => s,
        _ => String::new(),
    }
}

/// An integer property; `uint64` comes as a string.
pub fn num(o: &IWbemClassObject, name: &str) -> u64 {
    match get(o, name) {
        Val::Int(n) => n as u64,
        Val::Text(s) => s.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

pub fn flag(o: &IWbemClassObject, name: &str) -> bool {
    matches!(get(o, name), Val::Bool(true))
}

pub fn list(o: &IWbemClassObject, name: &str) -> Vec<String> {
    match get(o, name) {
        Val::Texts(v) => v,
        _ => Vec::new(),
    }
}

/// What Windows says went wrong in a method's out-parameters: the `Message` of its `MSFT_StorageExtendedStatus`, else the return
/// code with its meaning when it is one of the common ones.
fn failure(out: &IWbemClassObject, code: u64) -> String {
    match get(out, "ExtendedStatus") {
        Val::Obj(x) => {
            let m = text(&x, "Message");
            if !m.trim().is_empty() {
                return m.trim().to_owned();
            }
        }
        Val::Text(mof) => {
            // an embedded instance written out as MOF: `Message = "...";`
            if let Some(i) = mof.find("Message = \"") {
                let rest = &mof[i + 11..];
                if let Some(j) = rest.find("\";") {
                    return rest[..j].replace("\\\"", "\"");
                }
            }
        }
        _ => {}
    }
    let known = match code {
        1 => "Not supported",
        2 => "Unspecified error",
        3 => "Timeout",
        4 => "Failed",
        5 => "Invalid parameter",
        40001 => "Access denied",
        40002 => "There are not enough resources to complete the operation",
        _ => "",
    };
    if known.is_empty() { format!("Error {code}") } else { format!("{known} ({code})") }
}

/// A connection to the storage namespace.
pub struct Wmi {
    svc: IWbemServices,
}

impl Wmi {
    /// Connects; COM must be initialised on this thread ([`Com::init`]).
    pub fn connect() -> Result<Self, String> {
        // SAFETY: plain COM calls with owned arguments; the interfaces release themselves.
        unsafe {
            let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).map_err(|e| reason(&e))?;
            let svc = loc.ConnectServer(&BSTR::from(r"ROOT\Microsoft\Windows\Storage"), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None).map_err(|e| reason(&e))?;
            CoSetProxyBlanket(&svc, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, PCWSTR::null(), RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE).map_err(|e| reason(&e))?;
            Ok(Self { svc })
        }
    }

    /// Every object a WQL query finds.
    pub fn query(&self, wql: &str) -> Result<Vec<IWbemClassObject>, String> {
        let mut out = Vec::new();
        // SAFETY: the enumerator hands out objects one at a time; each is ours.
        unsafe {
            let en = self.svc.ExecQuery(&BSTR::from("WQL"), &BSTR::from(wql), WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_FORWARD_ONLY.0 | WBEM_FLAG_RETURN_IMMEDIATELY.0), None).map_err(|e| reason(&e))?;
            loop {
                let mut row = [None];
                let mut n = 0;
                let hr = en.Next(WBEM_INFINITE, &mut row, &mut n);
                if n == 0 {
                    hr.ok().map_err(|e| reason(&e))?;
                    return Ok(out);
                }
                if let Some(o) = row[0].take() {
                    out.push(o);
                }
            }
        }
    }

    /// The `__PATH` of the one object `wql` finds, which a method is called on.
    pub fn path(&self, wql: &str, what: &str) -> Result<String, String> {
        let found = self.query(wql)?;
        found.first().map(|o| text(o, "__PATH")).filter(|p| !p.is_empty()).ok_or_else(|| format!("{what} not found"))
    }

    /// Calls `method` of `class` on the object at `path` and returns its out-parameters, or the system's message when it fails.
    pub fn call(&self, path: &str, class: &str, method: &str, args: &[(&str, Arg<'_>)]) -> Result<IWbemClassObject, String> {
        let m = wz(method);
        // SAFETY: COM calls with owned arguments; every variant put is cleared after the put copied it.
        unsafe {
            let mut cls = None;
            self.svc.GetObject(&BSTR::from(class), WBEM_FLAG_RETURN_WBEM_COMPLETE, None, Some(&mut cls), None).map_err(|e| reason(&e))?;
            let cls = cls.ok_or_else(|| format!("{class} not found"))?;
            let mut sig = None;
            cls.GetMethod(PCWSTR(m.as_ptr()), 0, &mut sig, std::ptr::null_mut()).map_err(|e| reason(&e))?;
            let input = match sig {
                Some(s) => {
                    let i = s.SpawnInstance(0).map_err(|e| reason(&e))?;
                    for (name, a) in args {
                        let n = wz(name);
                        let mut v = variant(a);
                        let r = i.Put(PCWSTR(n.as_ptr()), 0, &v, 0);
                        let _ = VariantClear(&mut v);
                        r.map_err(|e| reason(&e))?;
                    }
                    Some(i)
                }
                None => None,
            };
            let mut out = None;
            let (p, name) = (BSTR::from(path), BSTR::from(method));
            match &input {
                Some(i) => self.svc.ExecMethod(&p, &name, WBEM_FLAG_RETURN_WBEM_COMPLETE, None, i, Some(&mut out), None),
                None => self.svc.ExecMethod(&p, &name, WBEM_FLAG_RETURN_WBEM_COMPLETE, None, None, Some(&mut out), None),
            }
            .map_err(|e| reason(&e))?;
            let out = out.ok_or_else(|| format!("{method}: no answer"))?;
            match num(&out, "ReturnValue") {
                0 => Ok(out),
                code => Err(failure(&out, code)),
            }
        }
    }
}
