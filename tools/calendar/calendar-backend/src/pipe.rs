//! One local connection, current-user-only protected DACL; no impersonation.
use std::{ffi::c_void, fs::File, os::windows::io::FromRawHandle, ptr, thread, time::{Duration, Instant}};
type Handle = *mut c_void;
type Res<T> = Result<T, &'static str>;
#[repr(C)]
struct SecurityAttributes { len:u32, descriptor:*mut c_void, inherit:i32 }
#[link(name="kernel32")]
extern "system" {
    fn GetCurrentProcess()->Handle;
    fn CloseHandle(h:Handle)->i32;
    fn LocalFree(p:*mut c_void)->*mut c_void;
    fn GetLastError()->u32;
    fn CreateNamedPipeW(name:*const u16, access:u32, mode:u32, instances:u32, out_size:u32, in_size:u32, timeout:u32, sa:*mut SecurityAttributes)->Handle;
    fn ConnectNamedPipe(h:Handle, overlapped:*mut c_void)->i32;
    fn SetNamedPipeHandleState(h:Handle, mode:*mut u32, count:*mut u32, timeout:*mut u32)->i32;
    fn FlushFileBuffers(h:Handle)->i32;
}
#[link(name="advapi32")]
extern "system" {
    fn OpenProcessToken(process:Handle, access:u32, token:*mut Handle)->i32;
    fn GetTokenInformation(token:Handle, class:u32, info:*mut c_void, len:u32, needed:*mut u32)->i32;
    fn ConvertSidToStringSidW(sid:*mut c_void, text:*mut *mut u16)->i32;
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(text:*const u16, revision:u32, sd:*mut *mut c_void, size:*mut u32)->i32;
}
struct Owned(Handle);
impl Drop for Owned { fn drop(&mut self) {unsafe {CloseHandle(self.0);}} }
struct Local(*mut c_void);
impl Drop for Local {fn drop(&mut self){unsafe{LocalFree(self.0);}}}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain([0]).collect()}
fn token()->Res<Owned>{unsafe{let mut h=ptr::null_mut(); if OpenProcessToken(GetCurrentProcess(),8,&mut h)==0{return Err("Cannot read user token");} Ok(Owned(h))}}
pub fn require_limited()->Res<()> {
    let token=token()?; let mut elevated=0u32; let mut n=0u32;
    unsafe { if GetTokenInformation(token.0,20,(&mut elevated as *mut u32).cast(),4,&mut n)==0 || elevated!=0 {return Err("Run as non-elevated user");} }
    Ok(())
}
fn user_sid()->Res<String>{unsafe{
    let token=token()?; let mut n=0u32;
    GetTokenInformation(token.0,1,ptr::null_mut(),0,&mut n);
    if n==0 || n>65536{return Err("Cannot read current SID");}
    let mut buf=vec![0usize;(n as usize+std::mem::size_of::<usize>()-1)/std::mem::size_of::<usize>()];
    if GetTokenInformation(token.0,1,buf.as_mut_ptr().cast(),n,&mut n)==0{return Err("Cannot read current SID");}
    // TOKEN_USER starts with SID_AND_ATTRIBUTES, whose first member is PSID.
    let sid=*(buf.as_ptr() as *const *mut c_void); let mut text=ptr::null_mut();
    if ConvertSidToStringSidW(sid,&mut text)==0{return Err("Cannot convert current SID");}
    let _guard=Local(text.cast()); let mut len=0usize;
    while *text.add(len)!=0{len+=1;}
    String::from_utf16(std::slice::from_raw_parts(text,len)).map_err(|_|"Invalid SID")
}}
pub fn accept(name:&str)->Res<Option<File>>{unsafe{
    let sid=user_sid()?;
    let sddl=wide(&format!("D:P(A;;GA;;;{sid})")); let mut descriptor=ptr::null_mut();
    if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(),1,&mut descriptor,ptr::null_mut())==0{return Err("Cannot build pipe ACL");}
    let _sd=Local(descriptor);
    let mut sa=SecurityAttributes{len:std::mem::size_of::<SecurityAttributes>() as u32,descriptor,inherit:0};
    // DUPLEX + FIRST_PIPE_INSTANCE; BYTE + NOWAIT + REJECT_REMOTE_CLIENTS.
    let h=CreateNamedPipeW(wide(name).as_ptr(),0x00080003,0x00000009,1,4096,4096,0,&mut sa);
    if h as isize == -1{return Err("Cannot create calendar pipe");}
    let guard=Owned(h); let start=Instant::now();
    loop {
        if ConnectNamedPipe(h,ptr::null_mut())!=0{break;}
        match GetLastError(){535=>break,536=>{},_=>return Err("Calendar pipe connection failed")}
        if start.elapsed()>=Duration::from_secs(12){return Ok(None);}
        thread::sleep(Duration::from_millis(25));
    }
    let mut mode=0u32; // blocking byte reads after connection
    if SetNamedPipeHandleState(h,&mut mode,ptr::null_mut(),ptr::null_mut())==0{return Err("Cannot configure calendar pipe");}
    std::mem::forget(guard);
    Ok(Some(File::from_raw_handle(h)))
}}
pub fn flush(pipe:&File)->Res<()> { use std::os::windows::io::AsRawHandle; if unsafe{FlushFileBuffers(pipe.as_raw_handle())}==0{Err("Pipe response flush failed")}else{Ok(())} }
