//! Windows' registry behind [`Registry`]. Every key is opened for what one call needs and closed again; nothing is held between calls,
//! so the worker threads can share one `Live`. The permissions are read with RegGetKeySecurity and nothing here writes one.
use std::io;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, LocalFree};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, DACL_SECURITY_INFORMATION, GetAce, GetSecurityDescriptorDacl, LookupAccountSidW, PSID};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_CONFIG, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, HKEY_USERS, KEY_ALL_ACCESS, KEY_CREATE_SUB_KEY, KEY_ENUMERATE_SUB_KEYS, KEY_QUERY_VALUE, KEY_READ, KEY_SET_VALUE,
    REG_CREATED_NEW_KEY, REG_OPTION_NON_VOLATILE, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegEnumKeyExW, RegEnumValueW, RegGetKeySecurity, RegOpenKeyExW, RegQueryInfoKeyW, RegSetValueExW,
};
use winrust_common::{from_wide, wide};

use crate::model::{Value, depth, leaf, parent};
use crate::reg::{Ace, Registry};

const DELETE: u32 = 0x0001_0000;
const READ_CONTROL: u32 = 0x0002_0000;
const GENERIC_ALL: u32 = 0x1000_0000;
const GENERIC_READ: u32 = 0x8000_0000;
const INHERIT_ONLY: u8 = 0x08;

pub struct Live;

/// An open key, closed when dropped.
struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: a handle we opened, closed once.
        unsafe { RegCloseKey(self.0) };
    }
}

fn check(e: u32) -> io::Result<()> {
    if e == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(e as i32)) }
}

fn split(path: &str) -> io::Result<(HKEY, &str)> {
    let (head, rest) = path.split_once('\\').unwrap_or((path, ""));
    let root = match head {
        "HKEY_CLASSES_ROOT" => HKEY_CLASSES_ROOT,
        "HKEY_CURRENT_USER" => HKEY_CURRENT_USER,
        "HKEY_LOCAL_MACHINE" => HKEY_LOCAL_MACHINE,
        "HKEY_USERS" => HKEY_USERS,
        "HKEY_CURRENT_CONFIG" => HKEY_CURRENT_CONFIG,
        _ => return Err(io::Error::from(io::ErrorKind::NotFound)),
    };
    Ok((root, rest))
}

fn open(path: &str, access: u32) -> io::Result<Key> {
    let (root, sub) = split(path)?;
    let mut h: HKEY = null_mut();
    // SAFETY: the name lives through the call; `h` is written on success only.
    check(unsafe { RegOpenKeyExW(root, wide(sub).as_ptr(), 0, access, &mut h) })?;
    Ok(Key(h))
}

/// The number of subkeys and the longest subkey name, values, value name and data.
fn info(k: &Key) -> io::Result<(u32, u32, u32, u32, u32)> {
    let (mut subs, mut sub_len, mut vals, mut name_len, mut data_len) = (0, 0, 0, 0, 0);
    // SAFETY: plain out-parameters; the rest are left null.
    check(unsafe { RegQueryInfoKeyW(k.0, null_mut(), null_mut(), null(), &mut subs, &mut sub_len, null_mut(), &mut vals, &mut name_len, &mut data_len, null_mut(), null_mut()) })?;
    Ok((subs, sub_len, vals, name_len, data_len))
}

impl Registry for Live {
    fn subkeys(&self, path: &str) -> io::Result<Vec<String>> {
        let k = open(path, KEY_ENUMERATE_SUB_KEYS | KEY_QUERY_VALUE)?;
        let (n, longest, ..) = info(&k)?;
        let mut out = Vec::with_capacity(n as usize);
        let mut buf = vec![0u16; longest as usize + 1];
        let mut i = 0;
        loop {
            let mut len = buf.len() as u32;
            // SAFETY: `buf` holds `len` units.
            let e = unsafe { RegEnumKeyExW(k.0, i, buf.as_mut_ptr(), &mut len, null(), null_mut(), null_mut(), null_mut()) };
            match e {
                0 => out.push(String::from_utf16_lossy(&buf[..len as usize])),
                ERROR_MORE_DATA => {
                    buf.resize(buf.len() * 2 + 256, 0); // a key added since the count
                    continue;
                }
                ERROR_NO_MORE_ITEMS => return Ok(out),
                e => return Err(io::Error::from_raw_os_error(e as i32)),
            }
            i += 1;
        }
    }

    fn values(&self, path: &str) -> io::Result<Vec<Value>> {
        let k = open(path, KEY_QUERY_VALUE)?;
        let (_, _, n, name_len, data_len) = info(&k)?;
        let mut out = Vec::with_capacity(n as usize);
        let mut name = vec![0u16; name_len as usize + 1];
        let mut data = vec![0u8; data_len as usize];
        let mut i = 0;
        loop {
            let (mut nl, mut dl, mut kind) = (name.len() as u32, data.len() as u32, 0u32);
            // SAFETY: both buffers hold what their lengths say.
            let e = unsafe { RegEnumValueW(k.0, i, name.as_mut_ptr(), &mut nl, null(), &mut kind, data.as_mut_ptr(), &mut dl) };
            match e {
                0 => out.push(Value { name: String::from_utf16_lossy(&name[..nl as usize]), kind, data: data[..dl as usize].to_vec() }),
                ERROR_MORE_DATA => {
                    // a value grew since the count: room for both, and the same value again
                    name.resize(name.len().max(16384), 0);
                    data.resize((dl as usize).max(data.len() * 2 + 1024), 0);
                    continue;
                }
                ERROR_NO_MORE_ITEMS => return Ok(out),
                e => return Err(io::Error::from_raw_os_error(e as i32)),
            }
            i += 1;
        }
    }

    fn has_subkeys(&self, path: &str) -> bool {
        open(path, KEY_QUERY_VALUE).and_then(|k| info(&k)).is_ok_and(|i| i.0 > 0)
    }

    fn exists(&self, path: &str) -> bool {
        // a key we may not read is there all the same
        open(path, KEY_QUERY_VALUE).map_or_else(|e| e.kind() != io::ErrorKind::NotFound, |_| true)
    }

    fn writable(&self, path: &str) -> bool {
        open(path, KEY_SET_VALUE | KEY_CREATE_SUB_KEY).is_ok()
    }

    fn access(&self, path: &str) -> Vec<Ace> {
        let Ok(k) = open(path, READ_CONTROL) else { return Vec::new() };
        let mut len = 0u32;
        // SAFETY: the first call asks for the size, the second fills a buffer of it.
        unsafe { RegGetKeySecurity(k.0, DACL_SECURITY_INFORMATION, null_mut(), &mut len) };
        let mut sd = vec![0u64; (len as usize).div_ceil(8) + 1];
        if unsafe { RegGetKeySecurity(k.0, DACL_SECURITY_INFORMATION, sd.as_mut_ptr().cast(), &mut len) } != 0 {
            return Vec::new();
        }
        let (mut present, mut defaulted, mut dacl): (i32, i32, *mut ACL) = (0, 0, null_mut());
        // SAFETY: `sd` is the descriptor just read; the DACL points into it.
        if unsafe { GetSecurityDescriptorDacl(sd.as_mut_ptr().cast(), &mut present, &mut dacl, &mut defaulted) } == 0 || present == 0 || dacl.is_null() {
            return Vec::new();
        }
        let mut out: Vec<(String, u32)> = Vec::new();
        // SAFETY: as above; each ACE is read where GetAce says it is, within the ACL.
        unsafe {
            for i in 0..u32::from((*dacl).AceCount) {
                let mut ace: *mut core::ffi::c_void = null_mut();
                if GetAce(dacl, i, &mut ace) == 0 {
                    continue;
                }
                let h = &*(ace as *const ACE_HEADER);
                if h.AceType != 0 || h.AceFlags & INHERIT_ONLY != 0 {
                    continue; // only "allow" entries that apply to this key; a "deny" one is not drawn
                }
                let a = &*(ace as *const ACCESS_ALLOWED_ACE);
                let who = account(&a.SidStart as *const u32 as PSID);
                match out.iter_mut().find(|x| x.0 == who) {
                    Some(x) => x.1 |= a.Mask,
                    None => out.push((who, a.Mask)),
                }
            }
        }
        out.into_iter()
            .map(|(who, m)| {
                let full = m & KEY_ALL_ACCESS == KEY_ALL_ACCESS || m & GENERIC_ALL != 0;
                Ace { who, full, read: full || m & KEY_READ == KEY_READ || m & GENERIC_READ != 0 }
            })
            .collect()
    }

    fn create_key(&self, path: &str) -> io::Result<bool> {
        let (root, sub) = split(path)?;
        let (mut h, mut disp): (HKEY, u32) = (null_mut(), 0);
        // SAFETY: as in `open`.
        check(unsafe { RegCreateKeyExW(root, wide(sub).as_ptr(), 0, null(), REG_OPTION_NON_VOLATILE, KEY_QUERY_VALUE, null(), &mut h, &mut disp) })?;
        drop(Key(h));
        Ok(disp == REG_CREATED_NEW_KEY)
    }

    fn set_value(&self, path: &str, v: &Value) -> io::Result<()> {
        let k = open(path, KEY_SET_VALUE)?;
        let len = u32::try_from(v.data.len()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        // SAFETY: the name and the data live through the call.
        check(unsafe { RegSetValueExW(k.0, wide(&v.name).as_ptr(), 0, v.kind, v.data.as_ptr(), len) })
    }

    fn delete_value(&self, path: &str, name: &str) -> io::Result<()> {
        let k = open(path, KEY_SET_VALUE)?;
        // SAFETY: as above.
        check(unsafe { RegDeleteValueW(k.0, wide(name).as_ptr()) })
    }

    fn delete_tree(&self, path: &str) -> io::Result<()> {
        if depth(path) <= 1 {
            // the rule of `ops::protected`, kept here as well: the one call that can take a whole hive
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        let k = open(parent(path), DELETE | KEY_ENUMERATE_SUB_KEYS | KEY_QUERY_VALUE | KEY_SET_VALUE)?;
        // SAFETY: as above.
        check(unsafe { RegDeleteTreeW(k.0, wide(leaf(path)).as_ptr()) })
    }
}

/// "Administrators (PC\Administrators)", "SYSTEM", or the SID as text.
fn account(sid: PSID) -> String {
    let (mut name, mut dom) = (vec![0u16; 256], vec![0u16; 256]);
    let (mut nl, mut dl, mut use_) = (256u32, 256u32, 0);
    // SAFETY: both buffers hold 256 units; the SID points into a descriptor that lives through the call.
    if unsafe { LookupAccountSidW(null(), sid, name.as_mut_ptr(), &mut nl, dom.as_mut_ptr(), &mut dl, &mut use_) } != 0 {
        let (n, d) = (from_wide(&name[..nl as usize]), from_wide(&dom[..dl as usize]));
        return if d.is_empty() || matches!(d.as_str(), "NT AUTHORITY" | "BUILTIN" | "APPLICATION PACKAGE AUTHORITY" | "NT SERVICE") { n } else { format!("{n} ({d}\\{n})") };
    }
    let mut s: *mut u16 = null_mut();
    // SAFETY: Windows allocates the text; it is read up to its NUL and freed once.
    unsafe {
        if ConvertSidToStringSidW(sid, &mut s) == 0 || s.is_null() {
            return "?".into();
        }
        let n = (0..).take_while(|&i| *s.add(i) != 0).count();
        let t = String::from_utf16_lossy(std::slice::from_raw_parts(s, n));
        LocalFree(s.cast());
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reading only: the keys every Windows has.
    #[test]
    fn the_live_registry_is_read() {
        let r = Live;
        let k = r.subkeys("HKEY_LOCAL_MACHINE").unwrap();
        assert!(k.iter().any(|s| s.eq_ignore_ascii_case("SOFTWARE")));
        assert!(r.exists("HKEY_LOCAL_MACHINE\\SOFTWARE") && !r.exists("HKEY_LOCAL_MACHINE\\SOFTWARE\\No such key of rs-regedit"));
        assert!(r.has_subkeys("HKEY_CURRENT_USER"));
        assert!(r.values("HKEY_CURRENT_USER\\Software").is_ok());
        assert!(!r.access("HKEY_LOCAL_MACHINE\\SOFTWARE").is_empty());
        // a key of the first level is refused before Windows is asked; the name is one that is not there, so even a broken guard deletes nothing
        assert_eq!(r.delete_tree("HKEY_CURRENT_USER\\rs-regedit test, not a key").unwrap_err().kind(), io::ErrorKind::PermissionDenied);
    }
}
