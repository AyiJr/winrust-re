//! Current-user DPAPI compatibility for WinRust's existing ASCII iCal account store.
//! No logging of plaintext or ciphertext. No network access. Windows only.
use std::{ffi::c_void, ptr, slice, sync::atomic::{compiler_fence, Ordering}};

type Res<T> = Result<T, &'static str>;
#[repr(C)]
struct Blob { len: u32, data: *mut u8 }
#[link(name = "Crypt32")]
extern "system" {
    fn CryptProtectData(input: *mut Blob, description: *const u16, entropy: *mut Blob,
        reserved: *mut c_void, prompt: *mut c_void, flags: u32, output: *mut Blob) -> i32;
    fn CryptUnprotectData(input: *mut Blob, description: *mut *mut u16, entropy: *mut Blob,
        reserved: *mut c_void, prompt: *mut c_void, flags: u32, output: *mut Blob) -> i32;
}
#[link(name = "Kernel32")]
extern "system" { fn LocalFree(memory: *mut c_void) -> *mut c_void; }
const NO_UI: u32 = 1;
fn wipe(bytes: &mut [u8]) {
    for b in bytes { unsafe { ptr::write_volatile(b, 0) }; }
    compiler_fence(Ordering::SeqCst);
}
// Best-effort clearing of owned buffers; not a guarantee against memory inspection.
pub struct Secret(Vec<u8>);
impl Secret { pub fn bytes(&self) -> &[u8] { &self.0 } }
impl Drop for Secret { fn drop(&mut self) { wipe(&mut self.0); } }
struct Allocated(Blob);
impl Drop for Allocated {
    fn drop(&mut self) {
        if !self.0.data.is_null() {
            unsafe {
                wipe(slice::from_raw_parts_mut(self.0.data, self.0.len as usize));
                LocalFree(self.0.data.cast());
            }
        }
    }
}
fn crypt(bytes: &mut [u8], encrypt: bool) -> Res<Secret> {
    if bytes.is_empty() || bytes.len() > 65536 { return Err("Invalid DPAPI input size"); }
    let mut input = Blob { len: bytes.len() as u32, data: bytes.as_mut_ptr() };
    let mut output = Allocated(Blob {len: 0, data: ptr::null_mut()});
    let ok = unsafe {
        if encrypt { CryptProtectData(&mut input, ptr::null(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), NO_UI, &mut output.0) }
        else { CryptUnprotectData(&mut input, ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), NO_UI, &mut output.0) }
    };
    if ok == 0 || output.0.data.is_null() || output.0.len == 0 || output.0.len > 65536 {
        return Err("Current-user DPAPI operation failed");
    }
    Ok(Secret(unsafe { slice::from_raw_parts(output.0.data, output.0.len as usize) }.to_vec()))
}
fn hex_decode(text: &str) -> Res<Vec<u8>> {
    let b = text.trim().as_bytes();
    if b.is_empty() || b.len() > 65536 || b.len() % 2 != 0 { return Err("Invalid DPAPI hex length"); }
    fn nibble(b: u8) -> Res<u8> { match b { b'0'..=b'9' => Ok(b-b'0'), b'a'..=b'f' => Ok(b-b'a'+10), b'A'..=b'F' => Ok(b-b'A'+10), _ => Err("Invalid DPAPI hex") } }
    b.chunks_exact(2).map(|p| Ok(nibble(p[0])? * 16 + nibble(p[1])?)).collect()
}
fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len()*2);
    for &b in bytes { s.push(HEX[(b>>4) as usize] as char); s.push(HEX[(b&15) as usize] as char); }
    s
}
// Existing PowerShell broker restricts feed URL input to ASCII graphic characters.
// The old SecureString data format is UTF-16LE (without a terminating NUL).
pub fn protect_ascii(input: &[u8]) -> Res<String> {
    if input.is_empty() || input.len() > 4096 || !input.iter().all(|b| b.is_ascii_graphic()) { return Err("Invalid ASCII account data"); }
    let mut raw = Secret(Vec::with_capacity(input.len()*2));
    for &b in input { raw.0.extend_from_slice(&[b,0]); }
    let encrypted = crypt(&mut raw.0, true)?;
    Ok(hex_encode(encrypted.bytes()))
}
pub fn unprotect_ascii(text: &str) -> Res<Secret> {
    let mut encrypted = hex_decode(text)?;
    let raw = crypt(&mut encrypted, false)?;
    if raw.0.len() % 2 != 0 || raw.0.is_empty() || raw.0.len() > 8192 { return Err("Invalid account data size"); }
    let mut out = Secret(Vec::with_capacity(raw.0.len()/2));
    for pair in raw.0.chunks_exact(2) {
        if pair[1] != 0 || !pair[0].is_ascii_graphic() { return Err("Unsupported account data encoding"); }
        out.0.push(pair[0]);
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn hex_roundtrip() { assert_eq!(hex_decode(" 00aFff\n").unwrap(), vec![0,175,255]); assert_eq!(hex_encode(&[0,175,255]), "00afff"); }
    #[test] fn rejects_bad_input() { for s in ["", "0", "zz", "éé"] { assert!(hex_decode(s).is_err()); } assert!(protect_ascii(b"a b").is_err()); }
    #[test] fn dpapi_roundtrip() { let fixture = b"https://example.invalid/calendar.ics"; let encoded = protect_ascii(fixture).unwrap(); assert!(unprotect_ascii(&encoded).unwrap().bytes() == fixture); }
}
